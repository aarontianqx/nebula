use axum::http::{Method, Uri};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    net::SocketAddr,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub version: u32,
    pub default_provider: String,
    #[serde(default)]
    pub server: Server,
    #[serde(default)]
    pub logging: Logging,
    #[serde(default)]
    pub audit: Audit,
    #[serde(default)]
    pub admission: Admission,
    #[serde(default)]
    pub capture: Capture,
    #[serde(default)]
    pub dashboard: Dashboard,
    pub providers: BTreeMap<String, Provider>,
    #[serde(default)]
    pub routes: Vec<Route>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Server {
    pub listen: SocketAddr,
    pub shutdown_grace_seconds: u64,
    pub connect_timeout_seconds: u64,
    pub response_headers_timeout_seconds: u64,
    pub stream_idle_timeout_seconds: u64,
    pub max_in_flight: usize,
    pub max_connections: usize,
    pub max_upload_bytes: usize,
    pub max_rewrite_bytes: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Dashboard {
    pub enabled: bool,
    pub listen: SocketAddr,
    pub config_edit: bool,
    pub auth: DashboardAuth,
}
impl Default for Dashboard {
    fn default() -> Self {
        Self {
            enabled: false,
            listen: SocketAddr::from(([127, 0, 0, 1], 8788)),
            config_edit: true,
            auth: DashboardAuth::default(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct DashboardAuth {
    pub enabled: bool,
    pub username: String,
    pub password: String,
    pub secret: String,
    pub token_ttl_seconds: u64,
    pub allowed_hosts: Vec<String>,
}
impl Default for DashboardAuth {
    fn default() -> Self {
        Self {
            enabled: false,
            username: "admin".into(),
            password: String::new(),
            secret: String::new(),
            token_ttl_seconds: 7 * 86400,
            allowed_hosts: Vec::new(),
        }
    }
}
impl Default for Server {
    fn default() -> Self {
        Self {
            listen: SocketAddr::from(([127, 0, 0, 1], 8787)),
            shutdown_grace_seconds: 180,
            connect_timeout_seconds: 15,
            response_headers_timeout_seconds: 300,
            stream_idle_timeout_seconds: 180,
            max_in_flight: 256,
            max_connections: 1024,
            max_upload_bytes: 64 * 1024 * 1024,
            max_rewrite_bytes: 32 * 1024 * 1024,
        }
    }
}
impl Server {
    pub fn idle_timeout(&self) -> Duration {
        Duration::from_secs(self.stream_idle_timeout_seconds)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Logging {
    pub directory: Option<PathBuf>,
    pub level: String,
    pub stderr_level: String,
    pub rotation: String,
    pub retention_days: u32,
    pub cleanup_interval_seconds: u64,
    pub error_preview_bytes: usize,
}
impl Default for Logging {
    fn default() -> Self {
        Self {
            directory: None,
            level: "debug".into(),
            stderr_level: "warn".into(),
            rotation: "daily".into(),
            retention_days: 14,
            cleanup_interval_seconds: 3600,
            error_preview_bytes: 4096,
        }
    }
}
impl Logging {
    pub fn restart_settings(&self) -> (Option<&Path>, &str, u32, u64) {
        (
            self.directory.as_deref(),
            &self.rotation,
            self.retention_days,
            self.cleanup_interval_seconds,
        )
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Audit {
    pub enabled: bool,
    pub database: Option<PathBuf>,
    pub retention_days: u64,
    pub max_response_json_bytes: usize,
    pub max_request_json_bytes: usize,
    pub max_sse_event_bytes: usize,
    pub max_decoded_response_bytes: usize,
    pub max_pending_observations: usize,
    pub observer_queue_bytes: usize,
}
impl Default for Audit {
    fn default() -> Self {
        Self {
            enabled: false,
            database: None,
            retention_days: 90,
            max_response_json_bytes: 8 * 1024 * 1024,
            max_request_json_bytes: 8 * 1024 * 1024,
            max_sse_event_bytes: 1024 * 1024,
            max_decoded_response_bytes: 64 * 1024 * 1024,
            max_pending_observations: 256,
            observer_queue_bytes: 32 * 1024 * 1024,
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Admission {
    pub strict: bool,
    pub require_auth: bool,
    pub expose_health: bool,
    pub requests_per_second: u32,
}
impl Default for Admission {
    fn default() -> Self {
        Self {
            strict: false,
            require_auth: true,
            expose_health: false,
            requests_per_second: 60,
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Capture {
    pub enabled: bool,
    pub directory: Option<PathBuf>,
    pub providers: Vec<String>,
    pub request_body: bool,
    pub response_body: bool,
    pub max_body_bytes: usize,
    pub max_total_bytes: u64,
    pub retention_days: u32,
}
impl Default for Capture {
    fn default() -> Self {
        Self {
            enabled: false,
            directory: None,
            providers: Vec::new(),
            request_body: false,
            response_body: true,
            max_body_bytes: 8 * 1024 * 1024,
            max_total_bytes: 1024 * 1024 * 1024,
            retention_days: 3,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    #[default]
    Raw,
    OpenaiChat,
    OpenaiResponses,
    OpenaiCompletions,
    AnthropicMessages,
    GeminiGenerateContent,
    GeminiCountTokens,
    GeminiModels,
    Models,
}
impl Protocol {
    pub fn infer(method: &Method, path: &str) -> Self {
        // OpenAI and Gemini share this list URL; preserve its existing protocol label.
        if method == Method::GET && path == "/v1/models" {
            return Self::Models;
        }
        if let Some(endpoint) = GeminiPath::parse(path) {
            return match (method.as_str(), endpoint.action) {
                ("POST", Some("generateContent" | "streamGenerateContent")) => {
                    Self::GeminiGenerateContent
                }
                ("POST", Some("countTokens")) => Self::GeminiCountTokens,
                ("GET", None) => Self::GeminiModels,
                _ => Self::Raw,
            };
        }
        match (method.as_str(), path) {
            ("POST", "/v1/chat/completions") => Self::OpenaiChat,
            ("POST", "/v1/responses") => Self::OpenaiResponses,
            ("POST", "/v1/completions") => Self::OpenaiCompletions,
            ("POST", "/v1/messages") => Self::AnthropicMessages,
            _ => Self::Raw,
        }
    }
    pub fn generates(self) -> bool {
        !matches!(
            self,
            Self::Raw | Self::Models | Self::GeminiModels | Self::GeminiCountTokens
        )
    }
    pub fn json_request(self) -> bool {
        self.generates() || self == Self::GeminiCountTokens
    }
    pub fn is_gemini(self) -> bool {
        matches!(
            self,
            Self::GeminiGenerateContent | Self::GeminiCountTokens | Self::GeminiModels
        )
    }
}

/// Native Gemini models API only; arbitrary actions/resources remain raw.
pub struct GeminiPath<'a> {
    pub model: Option<&'a str>,
    pub action: Option<&'a str>,
}
impl<'a> GeminiPath<'a> {
    pub fn parse(path: &'a str) -> Option<Self> {
        let rest = ["/v1/", "/v1beta/", "/v1alpha/"]
            .iter()
            .find_map(|prefix| path.strip_prefix(prefix))?;
        if rest == "models" {
            return Some(Self {
                model: None,
                action: None,
            });
        }
        let resource = rest.strip_prefix("models/")?;
        let (model, action) = resource
            .split_once(':')
            .map_or((resource, None), |(model, action)| (model, Some(action)));
        if !Self::valid_model(model)
            || action.is_some_and(|a| {
                !matches!(
                    a,
                    "generateContent" | "streamGenerateContent" | "countTokens"
                )
            })
        {
            return None;
        }
        Some(Self {
            model: Some(model),
            action,
        })
    }
    pub fn valid_model(model: &str) -> bool {
        !model.is_empty()
            && model.len() <= 256
            && model != "."
            && model != ".."
            && model
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Provider {
    pub origin: String,
    #[serde(default)]
    pub base_path: String,
    #[serde(default)]
    pub model_aliases: BTreeMap<String, String>,
    #[serde(default)]
    pub request_profiles: BTreeMap<String, RequestProfile>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct RequestProfile {
    pub set: BTreeMap<String, serde_json::Value>,
    pub remove: Vec<String>,
}

impl RequestProfile {
    pub fn apply(&self, object: &mut serde_json::Map<String, serde_json::Value>) -> bool {
        let mut changed = false;
        for field in &self.remove {
            changed |= object.remove(field).is_some();
        }
        for (field, value) in &self.set {
            if object.get(field) != Some(value) {
                object.insert(field.clone(), value.clone());
                changed = true;
            }
        }
        changed
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Route {
    pub id: String,
    pub method: Option<String>,
    pub path: Option<String>,
    pub path_prefix: Option<String>,
    #[serde(default)]
    pub strip_prefix: bool,
    pub provider: Option<String>,
    pub upstream_path: Option<String>,
    pub adapter: Option<Adapter>,
    pub prompt_mode: Option<PromptMode>,
    pub request_profile: Option<String>,
    pub protocol: Option<Protocol>,
    pub upstream_protocol: Option<Protocol>,
    #[serde(default = "reject")]
    pub unknown_fields: String,
    #[serde(default = "request_limit")]
    pub max_request_bytes: usize,
    #[serde(default = "response_limit")]
    pub max_json_response_bytes: usize,
    #[serde(default = "event_limit")]
    pub max_sse_event_bytes: usize,
}
fn reject() -> String {
    "reject".into()
}
fn request_limit() -> usize {
    2 * 1024 * 1024
}
fn response_limit() -> usize {
    8 * 1024 * 1024
}
fn event_limit() -> usize {
    1024 * 1024
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Adapter {
    CompletionsToChat,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptMode {
    RawUser,
    FimQwen,
}

#[derive(Clone)]
pub struct Snapshot {
    pub generation: u64,
    pub config: Config,
}
pub struct Plan<'a> {
    pub provider_name: &'a str,
    pub provider: &'a Provider,
    pub route: Option<&'a Route>,
    pub upstream_path: String,
    pub protocol: Protocol,
    pub upstream_protocol: Protocol,
    pub path_models: Option<(String, String)>,
    pub path_streaming: Option<bool>,
}

pub fn apply_auth_env(config: &mut Config) {
    if let Ok(username) = std::env::var("TRANSIT_AUTH_USERNAME")
        && !username.trim().is_empty()
    {
        config.dashboard.auth.username = username;
    }
    if let Ok(password) = std::env::var("TRANSIT_AUTH_PASSWORD")
        && !password.is_empty()
    {
        config.dashboard.auth.password = password;
        config.dashboard.auth.enabled = true;
    }
    if let Ok(secret) = std::env::var("TRANSIT_AUTH_SECRET")
        && !secret.is_empty()
    {
        config.dashboard.auth.secret = secret;
        config.dashboard.auth.enabled = true;
    }
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        let data = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read config {}: {e}", path.display()))?;
        Self::from_toml_str(&data)
    }
    pub fn from_toml_str(data: &str) -> Result<Self, String> {
        // TOML diagnostics may contain source lines, which could contain credentials.
        let value: Self = toml::from_str(data).map_err(|e| {
            let location = e
                .span()
                .map(|s| {
                    let prefix = &data.as_bytes()[..s.start.min(data.len())];
                    let line = prefix.iter().filter(|byte| **byte == b'\n').count() + 1;
                    format!(" at line {line}, byte {}", s.start)
                })
                .unwrap_or_default();
            format!("invalid TOML/config schema{location}; check field names and value types")
        })?;
        value.validate()?;
        Ok(value)
    }
    pub fn from_json_value(value: serde_json::Value) -> Result<Self, String> {
        let config: Self =
            serde_json::from_value(value).map_err(|e| format!("invalid config schema: {e}"))?;
        config.validate()?;
        Ok(config)
    }
    pub fn to_toml(&self) -> Result<String, String> {
        toml::to_string_pretty(self).map_err(|_| "cannot serialize config to TOML".into())
    }
    pub fn reload_compatible(&self, current: &Config) -> Result<(), String> {
        if self.server != current.server {
            return Err("server settings require a service restart".into());
        }
        if self.dashboard != current.dashboard {
            return Err("dashboard settings require a service restart".into());
        }
        if self.audit != current.audit {
            return Err("audit settings require a service restart".into());
        }
        if self.capture.directory != current.capture.directory {
            return Err("capture.directory requires a service restart".into());
        }
        if self.logging.restart_settings() != current.logging.restart_settings() {
            return Err("logging directory, rotation, retention and cleanup interval require a service restart".into());
        }
        Ok(())
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1 {
            return Err("unsupported config version".into());
        }
        if !self.providers.contains_key(&self.default_provider) {
            return Err("default_provider must reference a configured provider".into());
        }
        let server = &self.server;
        if self.dashboard.enabled {
            if !self.audit.enabled {
                return Err("dashboard requires audit.enabled=true".into());
            }
            if self.dashboard.listen.port() == 0
                || self.dashboard.listen.port() == server.listen.port()
            {
                return Err(
                    "dashboard requires a nonzero port different from the proxy port".into(),
                );
            }
            if self.dashboard.auth.enabled {
                let auth = &self.dashboard.auth;
                if auth.username.trim().is_empty() || auth.username.len() > 64 {
                    return Err("dashboard.auth.username must be 1-64 characters".into());
                }
                if auth.password.len() < 6 {
                    return Err("dashboard.auth.password must be at least 6 characters".into());
                }
                if auth.secret.len() < 16 {
                    return Err("dashboard.auth.secret must be at least 16 characters".into());
                }
                if !(60..=30 * 86400).contains(&auth.token_ttl_seconds) {
                    return Err(
                        "dashboard.auth.token_ttl_seconds must be between 60 and 2592000".into(),
                    );
                }
            }
        }
        if server.max_in_flight == 0
            || server.max_in_flight > 65536
            || server.max_connections == 0
            || server.max_connections > 65536
            || server.max_rewrite_bytes == 0
            || server.max_upload_bytes == 0
            || server.connect_timeout_seconds == 0
            || server.response_headers_timeout_seconds == 0
            || server.stream_idle_timeout_seconds == 0
        {
            return Err(
                "server limits and timeouts must be positive; concurrency limits <= 65536".into(),
            );
        }
        if self.logging.rotation != "daily"
            || self.logging.retention_days == 0
            || self.logging.cleanup_interval_seconds == 0
            || self.logging.error_preview_bytes > 65536
        {
            return Err("invalid logging rotation, retention, interval or preview limit".into());
        }
        if self
            .logging
            .directory
            .as_ref()
            .is_some_and(|p| !p.is_absolute())
        {
            return Err("logging.directory must be absolute".into());
        }
        for level in [&self.logging.level, &self.logging.stderr_level] {
            if !["error", "warn", "info", "debug", "trace"].contains(&level.as_str()) {
                return Err("logging levels must be error/warn/info/debug/trace".into());
            }
        }
        if self
            .audit
            .database
            .as_ref()
            .is_some_and(|p| !p.is_absolute())
            || self.audit.retention_days == 0
            || self.audit.retention_days > 36500
            || self.audit.max_request_json_bytes == 0
            || self.audit.max_request_json_bytes > 64 * 1024 * 1024
            || self.audit.max_response_json_bytes == 0
            || self.audit.max_response_json_bytes > 64 * 1024 * 1024
            || self.audit.max_sse_event_bytes == 0
            || self.audit.max_sse_event_bytes > 16 * 1024 * 1024
            || self.audit.max_decoded_response_bytes == 0
            || self.audit.max_decoded_response_bytes > 1024 * 1024 * 1024
            || self.audit.max_pending_observations == 0
            || self.audit.max_pending_observations > 1024
            || self.audit.observer_queue_bytes < 16384
            || self.audit.observer_queue_bytes > 256 * 1024 * 1024
        {
            return Err("invalid audit path, retention or observer limits".into());
        }
        if self.admission.requests_per_second == 0 || self.admission.requests_per_second > 100000 {
            return Err("admission.requests_per_second must be 1-100000".into());
        }
        if self
            .capture
            .directory
            .as_ref()
            .is_some_and(|p| !p.is_absolute())
            || self.capture.max_body_bytes == 0
            || self.capture.max_body_bytes > 64 * 1024 * 1024
            || self.capture.max_total_bytes < 64 * 1024
            || self.capture.retention_days == 0
            || self.capture.retention_days > 36500
            || self
                .capture
                .providers
                .iter()
                .any(|p| !self.providers.contains_key(p))
            || self.capture.providers.iter().collect::<HashSet<_>>().len()
                != self.capture.providers.len()
        {
            return Err(
                "invalid capture directory, limits, retention or provider selection".into(),
            );
        }
        for (name, provider) in &self.providers {
            if !identifier(name) {
                return Err("provider names must be bounded identifiers".into());
            }
            let uri: Uri = provider
                .origin
                .parse()
                .map_err(|_| format!("invalid origin for provider {name}"))?;
            if !matches!(uri.scheme_str(), Some("http" | "https"))
                || uri.authority().is_none()
                || uri.authority().is_some_and(|a| a.as_str().contains('@'))
                || uri.path_and_query().is_some_and(|p| p.as_str() != "/")
            {
                return Err(format!(
                    "provider {name}: origin must contain only http(s) scheme and authority"
                ));
            }
            if !provider.base_path.is_empty()
                && (!valid_path(&provider.base_path) || provider.base_path.ends_with('/'))
            {
                return Err(format!(
                    "provider {name}: base_path must be empty or a path without trailing slash"
                ));
            }
            for (alias, model) in &provider.model_aliases {
                if !model_name(alias) || !model_name(model) {
                    return Err(format!(
                        "provider {name}: model names must be 1-256 ASCII letters/digits or -_.:/@+"
                    ));
                }
            }
            for (profile_name, profile) in &provider.request_profiles {
                let removed: HashSet<_> = profile.remove.iter().collect();
                if !identifier(profile_name)
                    || removed.len() != profile.remove.len()
                    || profile.set.keys().any(|field| removed.contains(field))
                    || profile
                        .set
                        .keys()
                        .chain(profile.remove.iter())
                        .any(|field| !profile_field(field))
                {
                    return Err(format!(
                        "provider {name}: invalid request profile name, field, or conflicting operations"
                    ));
                }
            }
        }
        let mut ids = HashSet::new();
        for route in &self.routes {
            if !identifier(&route.id) || !ids.insert(&route.id) {
                return Err("invalid or duplicate route id".into());
            }
            if route.path.is_some() == route.path_prefix.is_some() {
                return Err(format!(
                    "route {}: specify exactly one path or path_prefix",
                    route.id
                ));
            }
            if route
                .path
                .iter()
                .chain(route.path_prefix.iter())
                .chain(route.upstream_path.iter())
                .any(|p| !valid_path(p))
            {
                return Err(format!("route {}: invalid path", route.id));
            }
            if route
                .path_prefix
                .as_ref()
                .is_some_and(|p| p != "/" && p.ends_with('/'))
                || (route.strip_prefix && route.path_prefix.is_none())
            {
                return Err(format!("route {}: invalid prefix stripping", route.id));
            }
            if route.method.as_ref().is_some_and(|m| {
                Method::from_bytes(m.as_bytes()).is_err() || m != &m.to_ascii_uppercase()
            }) {
                return Err(format!("route {}: invalid method", route.id));
            }
            if route
                .provider
                .as_ref()
                .is_some_and(|p| !self.providers.contains_key(p))
            {
                return Err(format!("route {}: unknown provider", route.id));
            }
            if route.adapter.is_some()
                && (route.method.as_deref() != Some("POST")
                    || route.path.is_none()
                    || route.prompt_mode.is_none())
            {
                return Err(format!(
                    "route {}: adapter requires exact POST path and prompt_mode",
                    route.id
                ));
            }
            if route.adapter.is_none() && route.prompt_mode.is_some() {
                return Err(format!("route {}: prompt_mode requires adapter", route.id));
            }
            if let Some(profile) = &route.request_profile {
                let provider =
                    &self.providers[route.provider.as_deref().unwrap_or(&self.default_provider)];
                if route.method.as_deref() != Some("POST") || route.path.is_none() {
                    return Err(format!(
                        "route {}: request_profile requires an exact POST path",
                        route.id
                    ));
                }
                if !provider.request_profiles.contains_key(profile) {
                    return Err(format!(
                        "route {}: request_profile must exist in the selected provider",
                        route.id
                    ));
                }
            }
            if (route.protocol.is_some() || route.upstream_protocol.is_some())
                && (route.path.is_none() || route.method.is_none())
            {
                return Err(format!(
                    "route {}: protocol overrides require an exact method and path",
                    route.id
                ));
            }
            if route.protocol.is_some_and(|p| p.json_request())
                && route.method.as_deref() != Some("POST")
                || route
                    .protocol
                    .is_some_and(|p| matches!(p, Protocol::Models | Protocol::GeminiModels))
                    && route.method.as_deref() != Some("GET")
            {
                return Err(format!(
                    "route {}: protocol does not match method",
                    route.id
                ));
            }
            if route.adapter.is_some()
                && (route
                    .protocol
                    .is_some_and(|p| p != Protocol::OpenaiCompletions)
                    || route
                        .upstream_protocol
                        .is_some_and(|p| p != Protocol::OpenaiChat))
            {
                return Err(format!(
                    "route {}: adapter requires completions input and chat output",
                    route.id
                ));
            }
            if route.unknown_fields != "reject"
                || route.max_request_bytes == 0
                || route.max_json_response_bytes == 0
                || route.max_sse_event_bytes == 0
            {
                return Err(format!(
                    "route {}: invalid adapter limits or unknown_fields policy",
                    route.id
                ));
            }
        }
        for (index, left) in self.routes.iter().enumerate() {
            for right in &self.routes[index + 1..] {
                if left.path == right.path
                    && left.path_prefix == right.path_prefix
                    && (left.method == right.method
                        || left.method.is_none()
                        || right.method.is_none())
                {
                    return Err("ambiguous route selectors".into());
                }
            }
        }
        Ok(())
    }
    pub fn plan(&self, method: &Method, path: &str) -> Plan<'_> {
        let route = self
            .routes
            .iter()
            .filter(|r| r.method.as_deref().is_none_or(|m| m == method.as_str()))
            .filter(|r| {
                r.path.as_deref() == Some(path)
                    || r.path_prefix
                        .as_deref()
                        .is_some_and(|prefix| prefix_match(prefix, path))
            })
            .max_by_key(|r| {
                (
                    r.path.is_some(),
                    r.path_prefix.as_ref().map_or(0, String::len),
                )
            });
        let provider_name = route
            .and_then(|r| r.provider.as_deref())
            .unwrap_or(&self.default_provider);
        let provider = &self.providers[provider_name];
        let logical_path = route
            .filter(|r| r.strip_prefix)
            .and_then(|r| r.path_prefix.as_ref())
            .map(|p| {
                if p == "/" {
                    path.to_string()
                } else {
                    let suffix = &path[p.len()..];
                    if suffix.is_empty() {
                        "/".into()
                    } else {
                        suffix.into()
                    }
                }
            })
            .unwrap_or_else(|| path.into());
        let mut upstream_path = route
            .and_then(|r| r.upstream_path.clone())
            .unwrap_or_else(|| format!("{}{}", provider.base_path, logical_path));
        let protocol = route.and_then(|r| r.protocol).unwrap_or_else(|| {
            if route.is_some_and(|r| r.adapter.is_some()) {
                Protocol::OpenaiCompletions
            } else {
                Protocol::infer(method, &logical_path)
            }
        });
        let upstream_protocol = route.and_then(|r| r.upstream_protocol).unwrap_or_else(|| {
            if route.is_some_and(|r| r.adapter.is_some()) {
                Protocol::OpenaiChat
            } else {
                protocol
            }
        });
        let endpoint = protocol
            .is_gemini()
            .then(|| GeminiPath::parse(&logical_path))
            .flatten();
        let path_streaming = endpoint
            .as_ref()
            .map(|p| p.action == Some("streamGenerateContent"));
        let path_models = endpoint.and_then(|p| p.model).map(|requested| {
            // base_path may precede the API version; operate only on the final models resource.
            let (prefix, tail) = upstream_path.rsplit_once("/models/").unwrap_or(("", ""));
            let (model, action) = tail
                .split_once(':')
                .map_or((tail, None), |(m, a)| (m, Some(a)));
            let resolved = provider
                .model_aliases
                .get(model)
                .map(String::as_str)
                .unwrap_or(model)
                .to_string();
            if !model.is_empty() && resolved != model {
                let encoded: String =
                    form_urlencoded::byte_serialize(resolved.as_bytes()).collect();
                upstream_path = format!(
                    "{prefix}/models/{encoded}{}",
                    action.map(|a| format!(":{a}")).unwrap_or_default()
                );
            }
            (
                requested.to_string(),
                if resolved.is_empty() {
                    requested.to_string()
                } else {
                    resolved
                },
            )
        });
        Plan {
            protocol,
            upstream_protocol,
            provider_name,
            provider,
            route,
            upstream_path,
            path_models,
            path_streaming,
        }
    }
}
pub fn prefix_match(prefix: &str, path: &str) -> bool {
    prefix == "/"
        || path == prefix
        || path
            .strip_prefix(prefix)
            .is_some_and(|s| s.starts_with('/'))
}
fn valid_path(path: &str) -> bool {
    path.starts_with('/')
        && !path.contains(['?', '#', '\\'])
        && !path.bytes().any(|b| b <= 32 || b >= 127)
        && path.parse::<axum::http::uri::PathAndQuery>().is_ok()
}
fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}
fn profile_field(field: &str) -> bool {
    identifier(field)
        && ![
            "model",
            "messages",
            "prompt",
            "input",
            "system",
            "stream",
            "n",
            "echo",
            "headers",
            "authorization",
            "api_key",
            "api-key",
            "x-api-key",
            "x-goog-api-key",
            "key",
            "password",
            "secret",
        ]
        .contains(&field.to_ascii_lowercase().as_str())
}
pub fn model_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.:/@+".contains(&b))
}
pub fn default_config_path() -> Result<PathBuf, String> {
    #[cfg(target_os = "linux")]
    let root = xdg("XDG_CONFIG_HOME", ".config")?;
    #[cfg(not(target_os = "linux"))]
    let root = home()?.join(".config");
    Ok(root.join("transit/transit.toml"))
}
pub fn default_state_dir() -> Result<PathBuf, String> {
    #[cfg(target_os = "linux")]
    let root = xdg("XDG_STATE_HOME", ".local/state")?;
    #[cfg(not(target_os = "linux"))]
    let root = home()?.join(".local/state");
    Ok(root.join("transit"))
}
pub fn default_log_dir() -> Result<PathBuf, String> {
    #[cfg(target_os = "linux")]
    let root = xdg("XDG_STATE_HOME", ".local/state")?.join("transit/logs");
    #[cfg(target_os = "macos")]
    let root = home()?.join("Library/Logs/transit");
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let root = home()?.join(".local/state/transit/logs");
    Ok(root)
}
fn home() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| "HOME must identify an absolute directory".into())
}
#[cfg(target_os = "linux")]
fn xdg(name: &str, fallback: &str) -> Result<PathBuf, String> {
    match std::env::var_os(name).filter(|s| !s.is_empty()) {
        Some(value) => {
            let path = PathBuf::from(value);
            if path.is_absolute() {
                Ok(path)
            } else {
                Err(format!("{name} must be absolute"))
            }
        }
        None => Ok(home()?.join(fallback)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gemini_resources_are_bounded_and_aliases_rewrite_only_the_path() {
        for version in ["v1", "v1beta", "v1alpha"] {
            for action in ["generateContent", "streamGenerateContent"] {
                assert_eq!(
                    Protocol::infer(
                        &Method::POST,
                        &format!("/{version}/models/fixture-native:{action}")
                    ),
                    Protocol::GeminiGenerateContent
                );
            }
            assert_eq!(
                Protocol::infer(
                    &Method::POST,
                    &format!("/{version}/models/fixture-native:countTokens")
                ),
                Protocol::GeminiCountTokens
            );
            assert_eq!(
                Protocol::infer(&Method::GET, &format!("/{version}/models")),
                if version == "v1" {
                    Protocol::Models
                } else {
                    Protocol::GeminiModels
                }
            );
            assert_eq!(
                Protocol::infer(&Method::GET, &format!("/{version}/models/fixture-native")),
                Protocol::GeminiModels
            );
        }
        for path in [
            "/v2/models/fixture:generateContent",
            "/v1beta/models/:generateContent",
            "/v1beta/models/../secret:generateContent",
            "/v1beta/models/a%2fb:generateContent",
            "/v1beta/models/fixture:delete",
            "/v1beta/models/fixture:generateContent/extra",
        ] {
            assert_eq!(
                Protocol::infer(&Method::POST, path),
                Protocol::Raw,
                "{path}"
            );
        }
        assert_eq!(
            Protocol::infer(&Method::GET, "/v1beta/models/fixture:generateContent"),
            Protocol::Raw
        );
        let mut config = test_config();
        config.providers.get_mut("primary").unwrap().base_path = "/gateway".into();
        config
            .providers
            .get_mut("primary")
            .unwrap()
            .model_aliases
            .insert("native-latest".into(), "fixture-native".into());
        let plan = config.plan(
            &Method::POST,
            "/v1beta/models/native-latest:streamGenerateContent",
        );
        assert_eq!(
            plan.upstream_path,
            "/gateway/v1beta/models/fixture-native:streamGenerateContent"
        );
        assert_eq!(
            plan.path_models,
            Some(("native-latest".into(), "fixture-native".into()))
        );
        assert_eq!(plan.path_streaming, Some(true));
    }
    use serde_json::json;

    fn test_config() -> Config {
        toml::from_str(
            r#"
version = 1
default_provider = "primary"
[providers.primary]
origin = "https://primary.example.com"
[providers.primary.request_profiles.edit]
set = { thinking = { type = "disabled" }, top_p = 0.9 }
remove = ["temperature", "reasoning_effort"]
[providers.secondary]
origin = "https://secondary.example.com"
[providers.secondary.request_profiles.edit]
set = { reasoning_effort = "low" }
[[routes]]
id = "edit"
method = "POST"
path = "/edit"
request_profile = "edit"
"#,
        )
        .unwrap()
    }

    #[test]
    fn admission_protocols_and_audit_settings_are_explicit_and_validated() {
        let mut config = test_config();
        assert!(!config.audit.enabled);
        assert!(!config.admission.strict);
        assert!(!config.capture.enabled);
        assert_eq!(config.server.shutdown_grace_seconds, 180);
        config.capture.providers = vec!["missing".into()];
        assert!(config.validate().is_err());
        config.capture.providers.clear();
        config.routes[0].protocol = Some(Protocol::OpenaiChat);
        config.validate().unwrap();
        assert_eq!(
            config.plan(&Method::POST, "/edit").protocol,
            Protocol::OpenaiChat
        );
        assert_eq!(
            config.plan(&Method::POST, "/v1/messages").protocol,
            Protocol::AnthropicMessages
        );
        assert_eq!(config.plan(&Method::GET, "/.env").protocol, Protocol::Raw);
        config.routes[0].protocol = Some(Protocol::Models);
        assert!(config.validate().is_err());
        config.routes[0].protocol = None;
        config.audit.database = Some(PathBuf::from("relative.sqlite3"));
        assert!(config.validate().is_err());
        config.audit.database = None;
        config.admission.requests_per_second = 0;
        assert!(config.validate().is_err());
    }

    #[test]
    fn profiles_are_resolved_within_the_selected_provider() {
        let mut config = test_config();
        config.validate().unwrap();
        assert_eq!(
            config.providers["primary"].request_profiles["edit"].set["top_p"],
            json!(0.9)
        );
        config.routes[0].provider = Some("secondary".into());
        config.validate().unwrap();
        config
            .providers
            .get_mut("secondary")
            .unwrap()
            .request_profiles
            .clear();
        assert!(config.validate().is_err());
        config.routes[0].provider = None;
        config.validate().unwrap();
        config.default_provider = "secondary".into();
        assert!(config.validate().is_err());
    }

    #[test]
    fn profiles_reject_conflicts_structural_fields_and_credentials() {
        for field in [
            "model",
            "messages",
            "prompt",
            "stream",
            "n",
            "input",
            "system",
            "headers",
            "api_key",
            "Authorization",
            "thinking.type",
        ] {
            let mut config = test_config();
            config
                .providers
                .get_mut("primary")
                .unwrap()
                .request_profiles
                .get_mut("edit")
                .unwrap()
                .set
                .insert(field.into(), json!("invalid"));
            assert!(config.validate().is_err(), "set {field}");
            let mut config = test_config();
            config
                .providers
                .get_mut("primary")
                .unwrap()
                .request_profiles
                .get_mut("edit")
                .unwrap()
                .remove
                .push(field.into());
            assert!(config.validate().is_err(), "remove {field}");
        }
        let mut overlap = test_config();
        overlap
            .providers
            .get_mut("primary")
            .unwrap()
            .request_profiles
            .get_mut("edit")
            .unwrap()
            .set
            .insert("temperature".into(), json!(0.6));
        assert!(overlap.validate().is_err());
        let mut duplicate = test_config();
        duplicate
            .providers
            .get_mut("primary")
            .unwrap()
            .request_profiles
            .get_mut("edit")
            .unwrap()
            .remove
            .push("temperature".into());
        assert!(duplicate.validate().is_err());
    }

    #[test]
    fn profiles_require_explicit_post_paths() {
        let mut config = test_config();
        config.routes[0].method = None;
        assert!(config.validate().is_err());
        config.routes[0].method = Some("POST".into());
        config.routes[0].path = None;
        config.routes[0].path_prefix = Some("/edit".into());
        assert!(config.validate().is_err());
    }

    #[test]
    fn profile_objects_replace_instead_of_recursively_merging() {
        let config = test_config();
        let profile = &config.providers["primary"].request_profiles["edit"];
        let mut value = json!({"thinking":{"type":"enabled","budget_tokens":100},"temperature":0.2,"reasoning_effort":"high","custom":{"keep":true}});
        assert!(profile.apply(value.as_object_mut().unwrap()));
        assert_eq!(
            value,
            json!({"thinking":{"type":"disabled"},"top_p":0.9,"custom":{"keep":true}})
        );
        assert!(!profile.apply(value.as_object_mut().unwrap()));
    }
}
