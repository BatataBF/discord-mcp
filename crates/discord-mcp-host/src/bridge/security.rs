use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderValue, Method, Request, StatusCode, Uri};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use subtle::ConstantTimeEq;

use crate::platform::is_safe_readonly_sql;

use super::state::AppState;

pub(super) async fn security_headers_middleware(req: Request<Body>, next: Next) -> Response {
    let mut res = next.run(req).await;
    let headers = res.headers_mut();
    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    headers.insert("cache-control", HeaderValue::from_static("no-store"));
    headers.insert("x-frame-options", HeaderValue::from_static("DENY"));
    res
}

pub(super) fn is_loopback_origin(raw: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(raw) else {
        return false;
    };
    matches!(url.scheme(), "http" | "https")
        && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none()
}

pub(super) fn is_loopback_host_header(raw: &str) -> bool {
    let trimmed = raw.trim();
    let host = if let Some(rest) = trimmed.strip_prefix('[') {
        let Some((ipv6, tail)) = rest.split_once(']') else {
            return false;
        };
        if !tail.is_empty()
            && !tail
                .strip_prefix(':')
                .is_some_and(|p| p.parse::<u16>().is_ok_and(|n| n > 0))
        {
            return false;
        }
        ipv6
    } else if let Some((h, p)) = trimmed.rsplit_once(':') {
        if !p.parse::<u16>().is_ok_and(|n| n > 0) {
            return false;
        }
        h
    } else {
        trimmed
    };
    matches!(
        host.to_ascii_lowercase().as_str(),
        "localhost" | "127.0.0.1" | "::1"
    )
}

pub(super) fn has_valid_host_headers(headers: &axum::http::HeaderMap) -> bool {
    let hosts: Vec<_> = headers.get_all("host").iter().collect();
    hosts.len() <= 1
        && hosts
            .iter()
            .all(|host| host.to_str().is_ok_and(is_loopback_host_header))
}

pub(super) async fn auth_middleware(
    State(state): State<Arc<AppState>>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let origins: Vec<_> = req.headers().get_all("origin").iter().collect();
    if origins.len() > 1
        || origins
            .iter()
            .any(|origin| !origin.to_str().is_ok_and(is_loopback_origin))
    {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "ok": false, "error": "Forbidden Origin header" })),
        )
            .into_response();
    }
    if !has_valid_host_headers(req.headers()) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "ok": false, "error": "Forbidden Host header" })),
        )
            .into_response();
    }
    if req.uri().path() == "/health" && req.method() == Method::GET {
        return next.run(req).await;
    }
    let provided = req
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let ok = bool::from(provided.as_bytes().ct_eq(state.expected_auth.as_bytes()));
    if !ok {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "ok": false, "error": "Unauthorized" })),
        )
            .into_response();
    }
    next.run(req).await
}

pub(super) fn is_allowed_rpc_method(method: &str) -> bool {
    crate::phoenix_client::is_allowed_client_action(method)
        || matches!(
            method,
            "CURRENT_PLACE"
                | "TOAST"
                | "SQL"
                | "CACHE_STATS"
                | "SHOW_MESSAGE_NOTE"
                | "ONLINE_FRIENDS"
                | "FAVORITE_GIFS"
                | "CLIPBOARD_COPY"
        )
}

pub(super) fn validate_sql_payload(
    payload: Option<&Value>,
) -> Result<(), (StatusCode, Json<Value>)> {
    let query = payload
        .and_then(|v| {
            v.get("query")
                .and_then(Value::as_str)
                .or_else(|| v.as_str())
        })
        .unwrap_or("");
    if !is_safe_readonly_sql(query) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(
                json!({ "ok": false, "error": "Only a single read-only SELECT query is allowed" }),
            ),
        ));
    }
    Ok(())
}

pub(super) fn validate_client_url_payload(
    action: &str,
    payload: Option<&Value>,
) -> Result<(), (StatusCode, Json<Value>)> {
    let raw = payload
        .and_then(|v| {
            v.as_str()
                .or_else(|| v.get("url").and_then(Value::as_str))
                .or_else(|| v.get("picture").and_then(Value::as_str))
                .or_else(|| v.get("icon").and_then(Value::as_str))
        })
        .map(str::trim)
        .unwrap_or("");
    if raw.len() > 2048 || raw.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": format!("{action} requires a valid URL") })),
        ));
    }
    let Ok(parsed) = reqwest::Url::parse(raw) else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": format!("{action} requires a valid URL") })),
        ));
    };
    let scheme_ok = match action {
        "OPEN_URL" => matches!(parsed.scheme(), "http" | "https" | "discord"),
        _ => matches!(parsed.scheme(), "http" | "https"),
    };
    if !scheme_ok {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "ok": false, "error": format!("Disallowed URL scheme in {action}") })),
        ));
    }
    if matches!(parsed.scheme(), "http" | "https")
        && crate::platform::is_disallowed_remote_host(&parsed)
    {
        return Err((
            StatusCode::FORBIDDEN,
            Json(
                json!({ "ok": false, "error": format!("Disallowed private or loopback host in {action}") }),
            ),
        ));
    }
    Ok(())
}

pub(super) fn validate_request_as_payload(
    payload: Option<&Value>,
) -> Result<(), (StatusCode, Json<Value>)> {
    let Some(obj) = payload.and_then(Value::as_object) else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "REQUEST_AS requires a JSON object payload" })),
        ));
    };
    let method_str = obj
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("GET")
        .to_ascii_uppercase();
    let req_path = obj.get("path").and_then(Value::as_str).unwrap_or("");
    let parsed_method = Method::from_bytes(method_str.as_bytes()).unwrap_or(Method::TRACE);
    if !is_safe_discord_request(&parsed_method, req_path) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "ok": false, "error": "Blocked Discord route in REQUEST_AS" })),
        ));
    }
    Ok(())
}

pub(super) fn validate_rpc_action_payload(
    method: &str,
    payload: Option<&Value>,
) -> Result<(), (StatusCode, Json<Value>)> {
    match method {
        "REQUEST_AS" => validate_request_as_payload(payload),
        "SQL" => validate_sql_payload(payload),
        "OPEN_URL" | "OPEN_IMAGE" | "NOTIFY_PICTURE" | "SET_FOLDER_ICON" => {
            validate_client_url_payload(method, payload)
        }
        _ => Ok(()),
    }
}

pub(super) fn pct_decode(input: &str, plus_as_space: bool) -> String {
    let mut rest = input.as_bytes();
    let mut out = Vec::with_capacity(rest.len());
    while let Some((&head, tail)) = rest.split_first() {
        match (head, tail) {
            (b'%', [h1, h2, after @ ..]) => {
                if let (Some(hi), Some(lo)) =
                    ((*h1 as char).to_digit(16), (*h2 as char).to_digit(16))
                {
                    out.push(((hi << 4) | lo) as u8);
                    rest = after;
                    continue;
                }
                out.push(b'%');
                rest = tail;
            }
            (b'+', _) if plus_as_space => {
                out.push(b' ');
                rest = tail;
            }
            _ => {
                out.push(head);
                rest = tail;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(super) fn pct_decode_query(input: &str) -> String {
    pct_decode(input, true)
}

pub(super) fn is_safe_discord_request(verb: &Method, target: &str) -> bool {
    if target.len() > 2048 || target.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return false;
    }
    let Ok(uri) = target.parse::<Uri>() else {
        return false;
    };
    if uri.scheme().is_some() || uri.authority().is_some() || target.contains('#') {
        return false;
    }
    let path = uri.path();
    let decoded = pct_decode(path, false);
    is_safe_discord_passthrough(verb, path)
        && is_safe_discord_passthrough(verb, &decoded)
        && !decoded.contains(['%', '\\', '?', '#'])
}

pub(super) fn is_safe_discord_passthrough(method: &Method, path: &str) -> bool {
    if !matches!(
        method,
        &Method::GET | &Method::POST | &Method::PUT | &Method::PATCH | &Method::DELETE
    ) || !path.starts_with('/')
        || path.len() > 512
        || path.contains("..")
        || path.contains("//")
        || path.split('/').any(|seg| seg == ".")
        || path.bytes().any(|b| b <= 0x20 || b == 0x7f)
    {
        return false;
    }
    let lower = path.to_ascii_lowercase();
    let trimmed_slash = lower.trim_end_matches('/');
    if lower.contains("/mfa") {
        return false;
    }
    // Never allow mutating the active user account root (`/users/@me`).
    if method != Method::GET && trimmed_slash == "/users/@me" {
        return false;
    }
    const BLOCKED_PREFIXES: &[&str] = &[
        "/auth",
        "/mfa",
        "/billing",
        "/payments",
        "/store",
        "/applications",
        "/oauth2/token",
        "/oauth2/tokens",
        "/oauth2/authorize",
        "/oauth2/applications",
        "/users/@me/auth",
        "/users/@me/billing",
        "/users/@me/mfa",
        "/users/@me/delete",
        "/users/@me/disable",
        "/users/@me/tokens",
        "/users/@me/phone",
        "/users/@me/email",
        "/users/@me/password",
        "/users/@me/remote-auth",
        "/users/@me/sessions",
        "/users/@me/devices",
        "/users/@me/harvest",
        "/users/@me/agreements",
        "/users/@me/sms-auth",
    ];
    !BLOCKED_PREFIXES.iter().any(|prefix| {
        lower
            .strip_prefix(*prefix)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

pub(super) fn attachment_upload_url(raw: &str) -> Option<reqwest::Url> {
    if raw.len() > 8192 {
        return None;
    }
    let url = reqwest::Url::parse(raw).ok()?;
    (url.scheme() == "https"
        && url.host_str() == Some("discord-attachments-uploads-prd.storage.googleapis.com")
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none())
    .then_some(url)
}
