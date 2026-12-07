use crate::config::DashboardAuth;
use axum::{
    Json,
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Sha256;
use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

type HmacSha256 = Hmac<Sha256>;

#[derive(Clone)]
pub struct Authenticator {
    settings: Arc<DashboardAuth>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct TokenResponse {
    pub access_token: String,
    pub token_type: &'static str,
    pub expires_in: u64,
    pub username: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct Claims {
    sub: String,
    iat: u64,
    exp: u64,
}

impl Authenticator {
    pub fn new(settings: DashboardAuth) -> Self {
        Self {
            settings: Arc::new(settings),
        }
    }

    pub fn enabled(&self) -> bool {
        self.settings.enabled
    }

    pub fn allowed_hosts(&self) -> &[String] {
        &self.settings.allowed_hosts
    }

    pub fn login(&self, input: &LoginRequest) -> Result<TokenResponse, (StatusCode, Json<Value>)> {
        if !self.settings.enabled {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(json!({"error":"dashboard authentication is disabled"})),
            ));
        }
        let username_ok = constant_time_eq(
            self.settings.secret.as_bytes(),
            self.settings.username.as_bytes(),
            input.username.as_bytes(),
        );
        let password_ok = constant_time_eq(
            self.settings.secret.as_bytes(),
            self.settings.password.as_bytes(),
            input.password.as_bytes(),
        );
        if !username_ok || !password_ok {
            return Err((
                StatusCode::UNAUTHORIZED,
                Json(json!({"error":"用户名或密码错误"})),
            ));
        }
        let token = self
            .issue(&self.settings.username, self.settings.token_ttl_seconds)
            .ok_or_else(|| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error":"无法签发登录令牌"})),
                )
            })?;
        Ok(TokenResponse {
            access_token: token,
            token_type: "bearer",
            expires_in: self.settings.token_ttl_seconds,
            username: self.settings.username.clone(),
        })
    }

    fn issue(&self, username: &str, ttl_seconds: u64) -> Option<String> {
        let now = unix_now();
        let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
        let claims = Claims {
            sub: username.to_string(),
            iat: now,
            exp: now.saturating_add(ttl_seconds),
        };
        let payload = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims).ok()?);
        let signing_input = format!("{header}.{payload}");
        let signature = self.sign(signing_input.as_bytes())?;
        Some(format!(
            "{signing_input}.{}",
            URL_SAFE_NO_PAD.encode(signature)
        ))
    }

    fn sign(&self, data: &[u8]) -> Option<Vec<u8>> {
        let mut mac = HmacSha256::new_from_slice(self.settings.secret.as_bytes()).ok()?;
        mac.update(data);
        Some(mac.finalize().into_bytes().to_vec())
    }

    pub fn verify(&self, token: &str) -> Option<String> {
        if !self.settings.enabled {
            return Some(self.settings.username.clone());
        }
        let mut parts = token.split('.');
        let header = parts.next()?;
        let payload = parts.next()?;
        let signature = parts.next()?;
        if parts.next().is_some() {
            return None;
        }
        let decoded_sig = URL_SAFE_NO_PAD.decode(signature).ok()?;
        let mut mac = HmacSha256::new_from_slice(self.settings.secret.as_bytes()).ok()?;
        mac.update(format!("{header}.{payload}").as_bytes());
        mac.verify_slice(&decoded_sig).ok()?;
        let header_json: Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(header).ok()?).ok()?;
        if header_json.get("alg")?.as_str()? != "HS256" {
            return None;
        }
        let claims: Claims = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload).ok()?).ok()?;
        let now = unix_now();
        if claims.exp <= now || claims.iat > now.saturating_add(60) {
            return None;
        }
        if !constant_time_eq(
            self.settings.secret.as_bytes(),
            self.settings.username.as_bytes(),
            claims.sub.as_bytes(),
        ) {
            return None;
        }
        Some(claims.sub)
    }
}

fn constant_time_eq(key: &[u8], expected: &[u8], provided: &[u8]) -> bool {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(expected);
    let expected_digest = mac.finalize().into_bytes();
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(provided);
    mac.verify_slice(&expected_digest).is_ok()
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub async fn require_auth(
    State(auth): State<Authenticator>,
    request: Request,
    next: Next,
) -> Response {
    if !auth.enabled() {
        let mut request = request;
        request
            .extensions_mut()
            .insert(AdminSubject("local".into()));
        return next.run(request).await;
    }
    let token = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|value| {
            let (scheme, rest) = value.split_once(' ')?;
            scheme.eq_ignore_ascii_case("bearer").then_some(rest.trim())
        });
    if let Some(subject) = token.and_then(|t| auth.verify(t)) {
        let mut request = request;
        request.extensions_mut().insert(AdminSubject(subject));
        return next.run(request).await;
    }
    (
        StatusCode::UNAUTHORIZED,
        [(header::WWW_AUTHENTICATE, "Bearer")],
        Json(json!({"error":"未登录或登录已过期"})),
    )
        .into_response()
}

#[derive(Clone)]
pub struct AdminSubject(pub String);

#[cfg(test)]
mod tests {
    use super::*;

    fn authenticator() -> Authenticator {
        Authenticator::new(DashboardAuth {
            enabled: true,
            username: "admin".into(),
            password: "transit-secret".into(),
            secret: "0123456789abcdef0123456789abcdef".into(),
            token_ttl_seconds: 3600,
            allowed_hosts: vec![],
        })
    }

    #[test]
    fn login_issues_verifiable_token_and_rejects_bad_credentials() {
        let auth = authenticator();
        assert!(
            auth.login(&LoginRequest {
                username: "admin".into(),
                password: "wrong".into()
            })
            .is_err()
        );
        let response = auth
            .login(&LoginRequest {
                username: "admin".into(),
                password: "transit-secret".into(),
            })
            .unwrap();
        assert_eq!(
            auth.verify(&response.access_token).as_deref(),
            Some("admin")
        );
        let mut tampered = response.access_token;
        tampered.push('x');
        assert_eq!(auth.verify(&tampered), None);
    }

    #[test]
    fn disabled_auth_passes_through_without_login() {
        let auth = Authenticator::new(DashboardAuth::default());
        assert!(!auth.enabled());
        assert!(
            auth.login(&LoginRequest {
                username: "a".into(),
                password: "b".into()
            })
            .is_err()
        );
        assert_eq!(auth.verify("").as_deref(), Some("admin"));
    }
}
