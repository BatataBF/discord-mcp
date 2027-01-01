use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use serde_json::{json, Value};

use crate::mcp::is_valid_jsonrpc_id;
use crate::resource_subscriptions;

use super::auth::accept_includes;
use super::HttpState;

pub(super) async fn post_mcp(
    State(state): State<Arc<HttpState>>,
    headers: HeaderMap,
    body: Bytes,
) -> axum::response::Response {
    if let Err(status) = state.authorize(&headers) {
        return status.into_response();
    }
    if headers.contains_key("accept")
        && !accept_includes(&headers, &["application/json", "application/*", "*/*"])
    {
        return StatusCode::NOT_ACCEPTABLE.into_response();
    }
    let session = match state.session(&headers).await {
        Ok(session) => session,
        Err(status) => return status.into_response(),
    };
    let request: Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                [("cache-control", "no-store")],
                Json(json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}})),
            )
                .into_response();
        }
    };
    let request_protocol = headers
        .get("mcp-protocol-version")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
        .or_else(|| session.as_ref().map(|s| s.protocol_version.clone()));
    let is_notification =
        request["jsonrpc"] == "2.0" && request.get("id").is_none() && request["method"].is_string();
    let is_client_response = request["jsonrpc"] == "2.0"
        && request.get("method").is_none()
        && (request.get("result").is_some() || request.get("error").is_some());
    if is_notification || is_client_response {
        let mut resp = StatusCode::ACCEPTED.into_response();
        resp.headers_mut()
            .insert("cache-control", HeaderValue::from_static("no-store"));
        return resp;
    }
    let method = request["method"].as_str().unwrap_or("");
    let valid_id = request.get("id").is_some_and(is_valid_jsonrpc_id);
    let proto_header_val = || -> HeaderValue {
        request_protocol
            .as_deref()
            .unwrap_or("2025-11-25")
            .parse()
            .expect("negotiated protocol version is valid ASCII")
    };
    if request["jsonrpc"] == "2.0"
        && valid_id
        && matches!(method, "resources/subscribe" | "resources/unsubscribe")
    {
        let Some(session) = session else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let result = resource_subscriptions::dispatch(&request, &session.subscriptions)
            .await
            .expect("subscription methods always return a response");
        let mut resp = Json(result).into_response();
        resp.headers_mut()
            .insert("cache-control", HeaderValue::from_static("no-store"));
        resp.headers_mut()
            .insert("mcp-protocol-version", proto_header_val());
        return resp;
    }
    let is_initialize = method == "initialize";
    let response =
        crate::mcp::handle_mcp_request_with_options(request, Some(&state.mcp_options)).await;
    let has_result = response.get("result").is_some();
    let negotiated_version = response
        .get("result")
        .and_then(|r| r.get("protocolVersion"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or(request_protocol)
        .unwrap_or_else(|| "2025-11-25".to_owned());
    let mut response = Json(response).into_response();
    response
        .headers_mut()
        .insert("cache-control", HeaderValue::from_static("no-store"));
    response.headers_mut().insert(
        "mcp-protocol-version",
        negotiated_version
            .parse()
            .expect("negotiated protocol version is valid ASCII"),
    );
    if is_initialize && has_result {
        match state.new_session(negotiated_version).await {
            Ok(session_id) => {
                response.headers_mut().insert(
                    "mcp-session-id",
                    session_id.parse().expect("UUID is a valid header"),
                );
            }
            Err(status) => return status.into_response(),
        }
    }
    response
}
