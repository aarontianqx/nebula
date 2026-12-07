use crate::{
    audit::now_ms,
    config::{Config, Snapshot},
    proxy::App,
};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    sync::Arc,
};

const HISTORY_LIMIT: usize = 20;

pub struct ConfigStore {
    path: PathBuf,
    history_dir: PathBuf,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConfigVersionMeta {
    pub version: u64,
    pub created_at_ms: i64,
    pub created_by: String,
    pub note: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ConfigVersionSummary {
    pub version: u64,
    pub created_at_ms: i64,
    pub created_by: String,
    pub note: String,
    pub default_provider: String,
    pub provider_count: usize,
    pub route_count: usize,
}

impl ConfigStore {
    pub fn new(path: PathBuf) -> Self {
        let history_dir = path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("history");
        Self { path, history_dir }
    }

    fn lock_path(&self) -> PathBuf {
        let mut lock = self.path.as_os_str().to_os_string();
        lock.push(".edit.lock");
        PathBuf::from(lock)
    }

    fn private_file(path: &Path, write: bool) -> Result<File, String> {
        let mut options = OpenOptions::new();
        options.create(true).write(write).read(!write);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options
            .open(path)
            .map_err(|e| format!("cannot open {}: {e}", path.display()))
    }

    fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let tmp = parent.join(format!(
            ".transit-tmp-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let result = (|| {
            let mut file = Self::private_file(&tmp, true)?;
            use std::io::Write;
            file.write_all(content.as_bytes())
                .map_err(|e| format!("cannot write temporary config: {e}"))?;
            file.sync_all()
                .map_err(|e| format!("cannot sync temporary config: {e}"))?;
            fs::rename(&tmp, path)
                .map_err(|e| format!("cannot replace {}: {e}", path.display()))?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result
    }

    fn version_files(&self, version: u64, ext: &str) -> Vec<PathBuf> {
        let prefix = format!("v{version:04}-");
        let mut matches: Vec<PathBuf> = fs::read_dir(&self.history_dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|e| e == ext)
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with(&prefix))
            })
            .collect();
        matches.sort();
        matches
    }

    pub fn active_meta(&self, generation: u64) -> ConfigVersionMeta {
        if let Some(path) = self.version_files(generation, "json").last()
            && let Ok(data) = fs::read_to_string(path)
            && let Ok(meta) = serde_json::from_str::<ConfigVersionMeta>(&data)
        {
            return meta;
        }
        let created_at_ms = fs::metadata(&self.path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or_else(now_ms, |d| d.as_millis() as i64);
        ConfigVersionMeta {
            version: generation,
            created_at_ms,
            created_by: "local".into(),
            note: "Active transit.toml".into(),
        }
    }

    pub fn list_versions(&self, current_generation: u64) -> Vec<ConfigVersionSummary> {
        let mut items: Vec<(ConfigVersionMeta, Config)> = fs::read_dir(&self.history_dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .filter_map(|meta_path| {
                let meta: ConfigVersionMeta =
                    serde_json::from_str(&fs::read_to_string(&meta_path).ok()?).ok()?;
                let toml_path = meta_path.with_extension("toml");
                let config = Config::from_toml_str(&fs::read_to_string(toml_path).ok()?).ok()?;
                Some((meta, config))
            })
            .collect();
        items.sort_by_key(|a| std::cmp::Reverse(a.0.version));
        let mut summaries: Vec<ConfigVersionSummary> = items
            .into_iter()
            .map(|(meta, config)| ConfigVersionSummary {
                version: meta.version,
                created_at_ms: meta.created_at_ms,
                created_by: meta.created_by,
                note: meta.note,
                default_provider: config.default_provider,
                provider_count: config.providers.len(),
                route_count: config.routes.len(),
            })
            .collect();
        if !summaries.iter().any(|s| s.version == current_generation) {
            let active = self.active_meta(current_generation);
            summaries.insert(
                0,
                ConfigVersionSummary {
                    version: active.version,
                    created_at_ms: active.created_at_ms,
                    created_by: active.created_by,
                    note: active.note,
                    default_provider: String::new(),
                    provider_count: 0,
                    route_count: 0,
                },
            );
        }
        summaries.truncate(HISTORY_LIMIT + 1);
        summaries
    }

    pub fn load_version(
        &self,
        version: u64,
    ) -> Result<Option<(ConfigVersionMeta, Config)>, String> {
        let mut files = self.version_files(version, "toml");
        let Some(path) = files.pop() else {
            return Ok(None);
        };
        let data = fs::read_to_string(&path)
            .map_err(|e| format!("cannot read config history {}: {e}", path.display()))?;
        let config = Config::from_toml_str(&data)?;
        let meta = self.active_meta(version);
        Ok(Some((meta, config)))
    }

    fn save_history_entry(
        &self,
        version: u64,
        created_at_ms: i64,
        toml_text: &str,
        created_by: &str,
        note: &str,
    ) -> Result<ConfigVersionMeta, String> {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder
            .create(&self.history_dir)
            .map_err(|e| format!("cannot create config history directory: {e}"))?;
        let meta = ConfigVersionMeta {
            version,
            created_at_ms,
            created_by: created_by.to_string(),
            note: note.to_string(),
        };
        let stem = format!("v{version:04}-{created_at_ms}");
        let meta_json = serde_json::to_string_pretty(&meta)
            .map_err(|_| "cannot serialize config history metadata".to_string())?;
        Self::write_atomic(&self.history_dir.join(format!("{stem}.toml")), toml_text)?;
        Self::write_atomic(&self.history_dir.join(format!("{stem}.json")), &meta_json)?;
        Ok(meta)
    }

    fn prune_history(&self, keep_generation: u64) {
        let mut versions: Vec<(u64, PathBuf)> = fs::read_dir(&self.history_dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .filter_map(|p| {
                let version = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .and_then(|n| n.strip_prefix('v'))
                    .and_then(|n| n.get(..4))
                    .and_then(|n| n.parse::<u64>().ok())?;
                Some((version, p))
            })
            .collect();
        versions.sort_by_key(|a| std::cmp::Reverse(a.0));
        let mut kept = 0;
        for (version, meta_path) in versions {
            if version == keep_generation || kept < HISTORY_LIMIT {
                kept += 1;
                continue;
            }
            let _ = fs::remove_file(&meta_path);
            let _ = fs::remove_file(meta_path.with_extension("toml"));
        }
    }

    pub fn publish(
        &self,
        app: &Arc<App>,
        file_config: Config,
        created_by: &str,
        note: &str,
    ) -> Result<(ConfigVersionMeta, Config), String> {
        let lock_file = Self::private_file(&self.lock_path(), true)?;
        lock_file
            .lock_exclusive()
            .map_err(|e| format!("cannot lock config for update: {e}"))?;
        let result = (|| {
            let mut runtime_config = file_config.clone();
            crate::config::apply_auth_env(&mut runtime_config);
            runtime_config.validate()?;
            let next_toml = file_config.to_toml()?;
            let current = app
                .snapshot
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            runtime_config.reload_compatible(&current.config)?;
            let current_generation = current.generation;
            let existing_toml = fs::read_to_string(&self.path)
                .map_err(|e| format!("cannot read existing {}: {e}", self.path.display()))?;
            let next_generation = current_generation + 1;
            let now = now_ms();

            if self.version_files(current_generation, "toml").is_empty() {
                self.save_history_entry(
                    current_generation,
                    self.active_meta(current_generation).created_at_ms,
                    &existing_toml,
                    "local",
                    "Before console update",
                )?;
            }
            let meta =
                self.save_history_entry(next_generation, now, &next_toml, created_by, note)?;
            Self::write_atomic(&self.path, &next_toml)?;
            apply_snapshot(app, runtime_config, next_generation)?;
            self.prune_history(next_generation);
            Ok((meta, file_config))
        })();
        let _ = fs2::FileExt::unlock(&lock_file);
        result
    }
}

pub fn apply_snapshot(app: &Arc<App>, config: Config, generation: u64) -> Result<(), String> {
    let mut current = app.snapshot.write().unwrap_or_else(|e| e.into_inner());
    config.reload_compatible(&current.config)?;
    *app.capture
        .settings
        .write()
        .unwrap_or_else(|e| e.into_inner()) = config.capture.clone();
    *app.logs.settings.write().unwrap_or_else(|e| e.into_inner()) = config.logging.clone();
    *current = Arc::new(Snapshot { generation, config });
    tracing::info!(
        event = "reload_completed",
        config_generation = generation,
        default_provider = %current.config.default_provider
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Dashboard;
    use std::net::SocketAddr;

    fn sample_config(log_dir: &Path, alias_target: &str) -> Config {
        Config::from_toml_str(&format!(
            "version = 1\ndefault_provider = \"fixture\"\n[logging]\ndirectory = \"{}\"\n[providers.fixture]\norigin = \"https://api.example.com\"\n[providers.fixture.model_aliases]\nfast = \"{alias_target}\"\n",
            log_dir.display()
        ))
        .unwrap()
    }

    #[test]
    fn publish_persists_toml_history_and_rollback_versions() {
        let dir = std::env::temp_dir().join(format!("transit-cfg-store-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("transit.toml");
        let log_dir = dir.join("logs");
        let initial = sample_config(&log_dir, "model-a");
        fs::write(&path, initial.to_toml().unwrap()).unwrap();
        let store = ConfigStore::new(path.clone());

        let (logs, _guard) = crate::logging::initialize(&initial.logging).unwrap();
        let (capture, _capture_guard) = crate::capture::initialize(&initial.capture).unwrap();
        let app = App::new(
            Snapshot {
                generation: 1,
                config: initial.clone(),
            },
            logs,
            None,
            None,
            capture,
        );

        let updated = sample_config(&log_dir, "model-b");
        let (meta, _) = store
            .publish(&app, updated, "admin", "switch model")
            .unwrap();
        assert_eq!(meta.version, 2);
        assert_eq!(
            Config::load(&path).unwrap().providers["fixture"].model_aliases["fast"],
            "model-b"
        );
        let (v1_meta, v1) = store.load_version(1).unwrap().unwrap();
        assert_eq!(v1_meta.version, 1);
        let (rolled_meta, _) = store.publish(&app, v1, "admin", "rollback").unwrap();
        assert_eq!(rolled_meta.version, 3);
        assert_eq!(
            Config::load(&path).unwrap().providers["fixture"].model_aliases["fast"],
            "model-a"
        );
        assert_eq!(store.list_versions(3).len(), 3);

        let mut restart_change = sample_config(&log_dir, "model-c");
        restart_change.dashboard = Dashboard {
            enabled: true,
            listen: SocketAddr::from(([127, 0, 0, 1], 8788)),
            ..Dashboard::default()
        };
        assert!(
            store
                .publish(&app, restart_change, "admin", "needs restart")
                .is_err()
        );
        assert_eq!(
            Config::load(&path).unwrap().providers["fixture"].model_aliases["fast"],
            "model-a"
        );

        drop(app);
        fs::remove_dir_all(&dir).unwrap();
    }
}
