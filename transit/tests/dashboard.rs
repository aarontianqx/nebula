mod common;

use rusqlite::{Connection, params};
use serde_json::Value;
use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
struct Service {
    child: Child,
    directory: PathBuf,
}
impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.directory);
    }
}

fn dashboard_started(service: &Service) -> bool {
    // "dashboard_started" is logged only after this child has successfully bound the
    // dashboard listener, preventing false positives when parallel tests reuse ports.
    fs::read_dir(service.directory.join("logs"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl"))
        .any(|entry| {
            fs::read_to_string(entry.path())
                .is_ok_and(|text| text.contains(r#""event":"dashboard_started""#))
        })
}
fn send(
    address: std::net::SocketAddr,
    method: &str,
    path: &str,
    extra: &str,
    body: &str,
) -> (u16, String, String) {
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(2)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(6)))
        .unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{extra}\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    let (headers, body) = response.split_once("\r\n\r\n").unwrap();
    (
        headers.split_whitespace().nth(1).unwrap().parse().unwrap(),
        headers.to_string(),
        body.to_string(),
    )
}
fn request(
    address: std::net::SocketAddr,
    method: &str,
    path: &str,
    body: &str,
) -> (u16, String, String) {
    send(address, method, path, "", body)
}
fn get(address: std::net::SocketAddr, path: &str, extra: &str) -> (u16, String, String) {
    send(address, "GET", path, extra, "")
}
#[test]
fn dashboard_supports_filtered_stats_and_credential_names() {
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy_address = proxy.local_addr().unwrap();
    let dashboard = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = dashboard.local_addr().unwrap();
    let directory =
        std::env::temp_dir().join(format!("transit-dashboard-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&directory).unwrap();
    let config = directory.join("transit.toml");
    let database = directory.join("audit.sqlite3");
    fs::write(
        &config,
        format!(
            r#"version=1
default_provider="fixture"
[server]
listen="{proxy_address}"
[logging]
directory="{}"
[audit]
enabled=true
database="{}"
[dashboard]
enabled=true
listen="{address}"
[admission]
strict=true
[providers.fixture]
origin="http://127.0.0.1:1"
"#,
            directory.join("logs").display(),
            database.display()
        ),
    )
    .unwrap();
    drop(proxy);
    drop(dashboard);
    let child = Command::new(env!("CARGO_BIN_EXE_transit"))
        .args(["serve", "--config"])
        .arg(config)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut service = Service { child, directory };
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(
            service.child.try_wait().unwrap().is_none(),
            "service exited"
        );
        if dashboard_started(&service)
            && TcpStream::connect(address).is_ok()
            && get(address, "/", "").2.contains("Transit · 请求观测")
        {
            break;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(20));
    }
    let c = Connection::open(&database).unwrap();
    c.busy_timeout(Duration::from_secs(1)).unwrap();
    let timestamp = 1_700_000_000_000i64;
    let ids: Vec<String> = (1..=4)
        .map(|n| format!("00000000-0000-4000-8000-{n:012}"))
        .collect();
    for (index, id) in ids.iter().enumerate() {
        let (provider, model, outcome, usage, input, output, total) = match index {
            0 => (
                "primary",
                "fixture-chat",
                "completed",
                "complete",
                Some(100),
                Some(20),
                Some(120),
            ),
            1 => (
                "primary",
                "fixture-chat",
                "failed",
                "partial",
                Some(25),
                None,
                Some(25),
            ),
            2 => (
                "secondary",
                "fixture-other",
                "completed",
                "missing",
                None,
                None,
                None,
            ),
            _ => (
                "primary",
                "fixture-chat",
                "in_progress",
                "missing",
                None,
                None,
                None,
            ),
        };
        c.execute("INSERT INTO requests(request_id,started_at_ms,provider,request_path,requested_model,resolved_model,outcome,usage_status,input_tokens,output_tokens,total_tokens,duration_ms,error_message) VALUES(?1,?2,?3,'/v1/responses',?4,?4,?5,?6,?7,?8,?9,1000,?10)",params![id,timestamp,provider,model,outcome,usage,input,output,total,"<img src=x onerror=alert(1)>"]).unwrap();
    }
    let credential_hash = "a".repeat(64);
    let other_hash = "b".repeat(64);
    c.execute(
        "UPDATE requests SET credential_hash=?1 WHERE request_id=?2",
        params![credential_hash, ids[0]],
    )
    .unwrap();
    c.execute(
        "UPDATE requests SET credential_hash=?1 WHERE request_id=?2",
        params![other_hash, ids[1]],
    )
    .unwrap();
    c.execute(
        "UPDATE requests SET requested_model='alias-chat',resolved_model='upstream-chat',response_model=NULL WHERE request_id=?1",
        [&ids[0]],
    )
    .unwrap();
    let window = format!("from_ms={}&to_ms={}", timestamp - 1000, timestamp + 1000);
    c.execute(
        "UPDATE requests SET upstream_protocol='openai_responses'",
        [],
    )
    .unwrap();
    let (code, headers, body) = get(address, &format!("/api/stats?{window}&limit=2"), "");
    assert_eq!(code, 200, "{body}");
    assert!(headers.to_lowercase().contains("cache-control: no-store"));
    assert!(headers.to_lowercase().contains("content-security-policy:"));
    let value: Value = serde_json::from_str(&body).unwrap();
    let s = &value["summary"];
    assert_eq!(s["requests"], 4);
    assert_eq!(s["pending"], 1);
    assert_eq!(s["completed"], 2);
    assert_eq!(s["unsuccessful"], 1);
    assert_eq!(s["complete_usage"], 1);
    assert_eq!(s["partial_usage"], 1);
    assert_eq!(s["missing_usage"], 1);
    assert_eq!(s["total_tokens"], 120);
    assert_eq!(s["completed_generation_requests"], 2);
    assert_eq!(s["completed_usage_issues"], 1);
    for (outcome, issues) in [
        ("completed", 1),
        ("cancelled", 0),
        ("failed", 0),
        ("incomplete", 0),
        ("interrupted", 0),
        ("in_progress", 0),
    ] {
        c.execute(
            "UPDATE requests SET outcome=?1 WHERE request_id=?2",
            params![outcome, ids[2]],
        )
        .unwrap();
        let (_, _, body) = get(address, &format!("/api/stats?{window}"), "");
        let measured: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(
            measured["summary"]["completed_usage_issues"], issues,
            "{outcome}"
        );
        assert_eq!(
            measured["summary"]["cancelled"],
            i64::from(outcome == "cancelled")
        );
    }
    // Non-generation endpoints legitimately have no model token usage.
    c.execute(
        "UPDATE requests SET outcome='completed',upstream_protocol='models' WHERE request_id=?1",
        [&ids[2]],
    )
    .unwrap();
    let (_, _, body) = get(address, &format!("/api/stats?{window}"), "");
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["summary"]["completed_usage_issues"],
        0
    );
    c.execute(
        "UPDATE requests SET upstream_protocol='openai_responses' WHERE request_id=?1",
        [&ids[2]],
    )
    .unwrap();
    // Missing cache fields stay unknown; a reported zero is a valid miss.
    // Out-of-range counters must not produce a misleading hit ratio.
    for (cached, samples, denominator, hits) in [
        (None, 0, 0, 0),
        (Some(0), 1, 100, 0),
        (Some(80), 1, 100, 80),
        (Some(101), 0, 0, 0),
        (Some(-1), 0, 0, 0),
    ] {
        c.execute(
            "UPDATE requests SET cache_read_tokens=?1 WHERE request_id=?2",
            params![cached, ids[0]],
        )
        .unwrap();
        // A partial response may contain a cache count but is not a complete sample.
        c.execute(
            "UPDATE requests SET cache_read_tokens=20 WHERE request_id=?1",
            [&ids[1]],
        )
        .unwrap();
        let (_, _, body) = get(address, &format!("/api/stats?{window}"), "");
        let measured: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(measured["summary"]["cache_usage"], samples);
        assert_eq!(measured["summary"]["cache_input_tokens"], denominator);
        assert_eq!(measured["summary"]["cache_read_tokens"], hits);
        assert_eq!(measured["summary"]["input_tokens"], 100);
        let request = measured["requests"]
            .as_array()
            .unwrap()
            .iter()
            .find(|request| request["request_id"] == ids[0])
            .unwrap();
        assert_eq!(request["cache_read_tokens"], serde_json::json!(cached));
    }
    assert_eq!(value["requests"].as_array().unwrap().len(), 2);
    let cursor = &value["next_cursor"];
    let (_, _, body) = get(
        address,
        &format!(
            "/api/stats?{window}&limit=2&before_ms={}&before_id={}",
            cursor["before_ms"],
            cursor["before_id"].as_str().unwrap()
        ),
        "",
    );
    let next: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(next["requests"].as_array().unwrap().len(), 2);
    assert!(next["next_cursor"].is_null());
    assert_ne!(
        next["requests"][0]["request_id"],
        value["requests"][0]["request_id"]
    );
    let (_, _, body) = get(
        address,
        &format!("/api/stats?{window}&provider=secondary"),
        "",
    );
    let filtered: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(filtered["summary"]["requests"], 1);
    for (query, expected) in [
        ("model=upstream-chat", 1),
        ("model=alias-chat", 0),
        (&format!("credential_hash={credential_hash}"), 1),
        (&format!("credential_hash={other_hash}"), 1),
        ("credential_hash=unidentified", 2),
    ] {
        let (_, _, body) = get(address, &format!("/api/stats?{window}&{query}"), "");
        let filtered: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(filtered["summary"]["requests"], expected, "{query}");
        assert_eq!(
            filtered["series"]
                .as_array()
                .unwrap()
                .iter()
                .map(|point| point["requests"].as_i64().unwrap())
                .sum::<i64>(),
            expected,
            "series: {query}"
        );
    }
    let (_, _, body) = get(address, &format!("/api/stats?{window}"), "");
    let options: Value = serde_json::from_str(&body).unwrap();
    assert!(
        options["options"]["models"]
            .as_array()
            .unwrap()
            .contains(&Value::String("upstream-chat".into()))
    );
    assert!(
        !options["options"]["models"]
            .as_array()
            .unwrap()
            .contains(&Value::String("alias-chat".into()))
    );
    assert_eq!(
        options["options"]["credentials"].as_array().unwrap().len(),
        2
    );
    assert_eq!(
        get(address, "/api/stats?credential_hash=invalid", "").0,
        400
    );
    let (_, _, body) = get(
        address,
        &format!("/api/stats?{window}&model=%27%20OR%201%3D1--"),
        "",
    );
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["summary"]["requests"],
        0
    );
    c.execute(
        "UPDATE requests SET cache_read_tokens=80,cache_write_tokens=10 WHERE request_id=?1",
        [&ids[0]],
    )
    .unwrap();
    let (code, _, body) = get(address, "/api/credentials", "");
    assert_eq!(code, 200, "{body}");
    let credentials: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(credentials["credentials"].as_array().unwrap().len(), 2);
    assert!(
        credentials["credentials"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| {
                item["credential_hash"] == credential_hash && item["key_name"].is_null()
            })
    );
    assert_eq!(
        request(
            address,
            "PUT",
            "/api/credentials/not-a-hash",
            r#"{"key_name":"fixture"}"#,
        )
        .0,
        400
    );
    assert_eq!(
        request(
            address,
            "PUT",
            &format!("/api/credentials/{credential_hash}"),
            r#"{"key_name":"  "}"#,
        )
        .0,
        400
    );
    let (code, _, body) = request(
        address,
        "PUT",
        &format!("/api/credentials/{credential_hash}"),
        r#"{"key_name":"  aaron-laptop  "}"#,
    );
    assert_eq!(code, 200, "{body}");
    let created_at = c.query_row(
        "SELECT created_at_ms FROM credential_names WHERE credential_hash=?1",
        [&credential_hash],
        |row| row.get::<_, i64>(0),
    );
    let (code, _, body) = request(
        address,
        "PUT",
        &format!("/api/credentials/{credential_hash}"),
        r#"{"key_name":"workstation"}"#,
    );
    assert_eq!(code, 200, "{body}");
    assert_eq!(
        c.query_row(
            "SELECT created_at_ms FROM credential_names WHERE credential_hash=?1",
            [&credential_hash],
            |row| row.get::<_, i64>(0),
        ),
        created_at
    );
    let (_, _, body) = get(address, &format!("/api/stats?{window}"), "");
    let named: Value = serde_json::from_str(&body).unwrap();
    let named_request = named["requests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|request| request["request_id"] == ids[0])
        .unwrap();
    assert_eq!(named_request["credential_hash"], credential_hash);
    assert_eq!(named_request["key_name"], "workstation");
    let (_, _, body) = get(address, &format!("/api/requests/{}", ids[0]), "");
    let detail: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(detail["key_name"], "workstation");
    assert_eq!(detail["credential_hash"], credential_hash);
    assert_eq!(detail["error_message"], "<img src=x onerror=alert(1)>");
    assert_eq!(detail["cache_read_tokens"], 80);
    assert_eq!(detail["cache_write_tokens"], 10);
    assert!(detail.get("cached_input_tokens").is_none());
    assert!(detail.get("cache_write_input_tokens").is_none());
    let (code, _, _) = request(
        address,
        "DELETE",
        &format!("/api/credentials/{credential_hash}"),
        "",
    );
    assert_eq!(code, 200);
    let (_, _, body) = get(address, &format!("/api/requests/{}", ids[0]), "");
    let unnamed: Value = serde_json::from_str(&body).unwrap();
    assert!(unnamed["key_name"].is_null());
    assert_eq!(unnamed["credential_hash"], credential_hash);
    // An aligned chart must not widen the requested statistics window.
    let hour = 3_600_000i64;
    let offset = 330 * 60_000i64;
    let origin = (timestamp + offset) / hour * hour - offset;
    let start = origin + 48 * 60_000;
    let end = start + 24 * hour;
    for (id, time) in ids.iter().zip([start - 1, start, origin + hour, end]) {
        c.execute(
            "UPDATE requests SET started_at_ms=?1 WHERE request_id=?2",
            params![time, id],
        )
        .unwrap();
    }
    let (code, _, body) = get(
        address,
        &format!("/api/stats?from_ms={start}&to_ms={end}&utc_offset_minutes=330"),
        "",
    );
    assert_eq!(code, 200, "{body}");
    let aligned: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(aligned["from_ms"], start);
    assert_eq!(aligned["to_ms"], end);
    assert_eq!(aligned["bucket_ms"], hour);
    assert_eq!(aligned["chart_from_ms"], origin);
    assert_eq!(aligned["chart_to_ms"], origin + 25 * hour);
    assert_eq!(aligned["summary"]["requests"], 2);
    assert_eq!(aligned["series"][0]["time_ms"], origin);
    assert_eq!(aligned["series"][0]["requests"], 1);
    assert_eq!(aligned["series"][1]["time_ms"], origin + hour);
    assert_eq!(aligned["series"][1]["requests"], 1);
    assert_eq!(aligned["series"].as_array().unwrap().len(), 2);
    for path in [
        "/api/stats?from_ms=10&to_ms=1",
        "/api/stats?limit=101",
        "/api/stats?utc_offset_minutes=841",
        "/api/stats?utc_offset_minutes=-841",
        "/api/stats?from_ms=9223372036854775806&to_ms=9223372036854775807",
        "/api/stats?outcome=unknown",
        "/api/stats?from_ms=0&to_ms=99999999999999",
        "/api/requests/invalid",
    ] {
        assert_eq!(get(address, path, "").0, 400, "{path}");
    }
    assert_eq!(
        get(
            address,
            "/api/requests/11111111-1111-4111-8111-111111111111",
            ""
        )
        .0,
        404
    );
    assert_eq!(
        get(address, "/api/stats", "Sec-Fetch-Site: cross-site\r\n").0,
        403
    );
    let (_, _, html) = get(address, "/", "");
    assert!(html.contains("src=\"./static/dashboard.js\""));
    assert!(html.contains("href=\"./static/dashboard.css\""));
    assert!(html.contains("href=\"./\""));
    assert!(html.contains("请求观测"));
    assert!(html.contains("type=\"module\""));
    assert!(html.contains("id=\"language-switch\""));
    // ESM dependencies must ship with the binary and use a JavaScript MIME type.
    for (path, marker) in [
        ("/static/dashboard.js", "./i18n.js"),
        ("/static/i18n.js", "./locales.js"),
        ("/static/locales.js", "export const languages"),
        ("/static/config.js", "setupConfigManager"),
        ("/static/auth.js", "bearerToken"),
    ] {
        let (code, headers, script) = get(address, path, "");
        assert_eq!(code, 200, "{path}");
        assert!(headers.contains("text/javascript"), "{path}");
        assert!(headers.to_lowercase().contains("content-security-policy:"));
        assert!(script.contains(marker), "{path}");
        assert_eq!(get(proxy_address, path, "").0, 404, "{path}");
    }
    let (code, headers, css) = get(address, "/static/dashboard.css", "");
    assert_eq!(code, 200);
    assert!(headers.contains("text/css"));
    assert!(!css.is_empty());
    let (code, headers, icon) = get(address, "/static/favicon.svg", "");
    assert_eq!(code, 200);
    assert!(headers.contains("image/svg+xml"));
    assert!(icon.contains("<svg"));
    for path in [
        "/dashboard.js",
        "/dashboard.css",
        "/i18n.js",
        "/locales.js",
        "/static/missing.js",
        "/static/index.html",
    ] {
        assert_eq!(get(address, path, "").0, 404, "{path}");
    }
    assert_eq!(get(proxy_address, "/api/stats", "").0, 404);
    assert_eq!(
        c.query_row("SELECT COUNT(*) FROM requests", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        4
    );
    #[cfg(unix)]
    {
        common::send_signal(service.child.id(), libc::SIGTERM);
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            if let Some(status) = service.child.try_wait().unwrap() {
                assert!(status.success());
                break;
            }
            assert!(Instant::now() < deadline, "graceful stop timed out");
            thread::sleep(Duration::from_millis(20));
        }
    }
}

fn spawn_service(toml: &str) -> (Service, std::net::SocketAddr, std::net::SocketAddr) {
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy_address = proxy.local_addr().unwrap();
    let dashboard = TcpListener::bind("127.0.0.1:0").unwrap();
    let dashboard_address = dashboard.local_addr().unwrap();
    let directory = std::env::temp_dir().join(format!("transit-console-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&directory).unwrap();
    let rendered = toml
        .replace("{PROXY_ADDR}", &proxy_address.to_string())
        .replace("{DASHBOARD_ADDR}", &dashboard_address.to_string())
        .replace("{DIR}", &directory.display().to_string());
    let config_path = directory.join("transit.toml");
    fs::write(&config_path, rendered).unwrap();
    drop(proxy);
    drop(dashboard);
    let child = Command::new(env!("CARGO_BIN_EXE_transit"))
        .args(["serve", "--config"])
        .arg(&config_path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut service = Service { child, directory };
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(
            service.child.try_wait().unwrap().is_none(),
            "service exited"
        );
        if dashboard_started(&service)
            && TcpStream::connect(dashboard_address).is_ok()
            && get(dashboard_address, "/", "")
                .2
                .contains("Transit · 请求观测")
        {
            return (service, proxy_address, dashboard_address);
        }
        assert!(Instant::now() < deadline, "service did not start");
        thread::sleep(Duration::from_millis(20));
    }
}

fn post_json(
    address: std::net::SocketAddr,
    path: &str,
    extra: &str,
    value: &Value,
) -> (u16, Value) {
    let (code, _, body) = send(address, "POST", path, extra, &value.to_string());
    let parsed = serde_json::from_str(&body).unwrap_or(Value::Null);
    (code, parsed)
}

#[test]
fn console_config_publish_hot_reloads_toml_and_supports_rollback() {
    let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
    let upstream_addr = upstream.local_addr().unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let fixture = thread::spawn(move || {
        for _ in 0..2 {
            let (mut conn, _) = upstream.accept().unwrap();
            conn.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let n = conn.read(&mut chunk).unwrap();
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&buf[..pos]);
                    let len: usize = headers
                        .lines()
                        .find(|l| l.to_ascii_lowercase().starts_with("content-length:"))
                        .and_then(|l| l.split_once(':'))
                        .and_then(|(_, v)| v.trim().parse().ok())
                        .unwrap_or(0);
                    if buf.len() >= pos + 4 + len {
                        let body: Value =
                            serde_json::from_slice(&buf[pos + 4..pos + 4 + len]).unwrap();
                        tx.send(body["model"].as_str().unwrap_or("").to_string())
                            .unwrap();
                        break;
                    }
                }
            }
            write!(conn, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}").unwrap();
        }
    });

    let toml = format!(
        r#"version = 1
default_provider = "fixture"
[server]
listen = "{{PROXY_ADDR}}"
[logging]
directory = "{{DIR}}/logs"
[audit]
enabled = true
database = "{{DIR}}/audit.sqlite3"
[dashboard]
enabled = true
listen = "{{DASHBOARD_ADDR}}"
[providers.fixture]
origin = "http://{upstream_addr}"
[providers.fixture.model_aliases]
fast = "model-a"
"#
    );
    let (service, proxy_addr, dash_addr) = spawn_service(&toml);

    let (code, _, me) = get(dash_addr, "/api/auth/me", "");
    assert_eq!(code, 200);
    assert_eq!(
        serde_json::from_str::<Value>(&me).unwrap()["username"],
        "local"
    );

    let (code, _, active) = get(dash_addr, "/api/config", "");
    assert_eq!(code, 200, "{active}");
    let active: Value = serde_json::from_str(&active).unwrap();
    assert_eq!(active["version"], 1);
    assert_eq!(active["config_edit_enabled"], true);

    let mut updated = active["config"].clone();
    updated["providers"]["fixture"]["model_aliases"]["fast"] = Value::String("model-b".into());
    let (code, published) = post_json(
        dash_addr,
        "/api/config",
        "",
        &serde_json::json!({"config": updated, "note": "switch alias"}),
    );
    assert_eq!(code, 200, "{published}");
    assert_eq!(published["version"], 2);
    let on_disk = fs::read_to_string(service.directory.join("transit.toml")).unwrap();
    assert!(on_disk.contains("model-b"));

    let body = r#"{"model":"fast","messages":[]}"#;
    let mut conn = TcpStream::connect(proxy_addr).unwrap();
    write!(conn, "POST /v1/chat/completions HTTP/1.1\r\nHost: {proxy_addr}\r\nAuthorization: Bearer fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    let mut resp = String::new();
    conn.read_to_string(&mut resp).unwrap();
    assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
    assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), "model-b");

    let mut restart_change = published["config"].clone();
    restart_change["server"]["max_in_flight"] = Value::from(128);
    let (code, err) = post_json(
        dash_addr,
        "/api/config",
        "",
        &serde_json::json!({"config": restart_change, "note": ""}),
    );
    assert_eq!(code, 400, "{err}");
    assert!(err["error"].as_str().unwrap().contains("重启"));

    let (code, rolled) = post_json(
        dash_addr,
        "/api/config/rollback",
        "",
        &serde_json::json!({"version": 1, "note": ""}),
    );
    assert_eq!(code, 200, "{rolled}");
    assert_eq!(rolled["version"], 3);
    let on_disk = fs::read_to_string(service.directory.join("transit.toml")).unwrap();
    assert!(on_disk.contains("model-a") && !on_disk.contains("model-b"));

    let mut conn = TcpStream::connect(proxy_addr).unwrap();
    write!(conn, "POST /v1/chat/completions HTTP/1.1\r\nHost: {proxy_addr}\r\nAuthorization: Bearer fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    let mut resp = String::new();
    conn.read_to_string(&mut resp).unwrap();
    assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
    assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), "model-a");
    fixture.join().unwrap();

    let (_, _, history) = get(dash_addr, "/api/config/versions", "");
    let versions = serde_json::from_str::<Value>(&history).unwrap()["versions"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(versions.len(), 3);
}

#[test]
fn dashboard_auth_protects_api_and_redacts_config_secrets() {
    let toml = r#"version = 1
default_provider = "fixture"
[server]
listen = "{PROXY_ADDR}"
[logging]
directory = "{DIR}/logs"
[audit]
enabled = true
database = "{DIR}/audit.sqlite3"
[dashboard]
enabled = true
listen = "{DASHBOARD_ADDR}"
[dashboard.auth]
enabled = true
username = "admin"
password = "fixture-password"
secret = "0123456789abcdef0123456789abcdef"
[providers.fixture]
origin = "http://127.0.0.1:1"
"#;
    let (_service, _proxy_addr, dash_addr) = spawn_service(toml);
    assert_eq!(get(dash_addr, "/api/stats", "").0, 401);
    assert_eq!(
        post_json(
            dash_addr,
            "/api/auth/login",
            "",
            &serde_json::json!({"username": "admin", "password": "wrong"}),
        )
        .0,
        401
    );
    let (code, login) = post_json(
        dash_addr,
        "/api/auth/login",
        "",
        &serde_json::json!({"username": "admin", "password": "fixture-password"}),
    );
    assert_eq!(code, 200, "{login}");
    let auth = format!(
        "Authorization: Bearer {}\r\n",
        login["access_token"].as_str().unwrap()
    );
    assert_eq!(get(dash_addr, "/api/stats", &auth).0, 200);
    let (code, _, config) = get(dash_addr, "/api/config", &auth);
    assert_eq!(code, 200, "{config}");
    let config: Value = serde_json::from_str(&config).unwrap();
    assert_eq!(config["auth_enabled"], true);
    assert_eq!(config["config"]["dashboard"]["auth"]["password"], "");
    assert_eq!(config["config"]["dashboard"]["auth"]["secret"], "");
}
