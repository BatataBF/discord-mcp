mod auth;
mod rpc;
mod sse;

use std::collections::HashMap;
use std::env;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderMap, HeaderValue, Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::post;
use axum::Router;
use subtle::ConstantTimeEq;
use tokio::sync::{watch, Mutex, Semaphore};

use crate::resource_subscriptions::{self, Monitor, Subscriptions};

use auth::{is_loopback_host_header, is_loopback_origin};
use rpc::post_mcp;
use sse::{delete_mcp, get_mcp};

const SESSION_LIMIT: usize = 128;
const SESSION_IDLE: Duration = Duration::from_secs(3600);

pub(super) struct HttpSession {
    pub(super) subscriptions: Subscriptions,
    pub(super) protocol_version: String,
    pub(super) stream_slot: Arc<Semaphore>,
    pub(super) closed: watch::Sender<bool>,
}

pub(super) struct HttpState {
    pub(super) bearer: String,
    pub(super) mcp_options: crate::mcp::McpOptions,
    pub(super) sessions: Mutex<HashMap<String, (Instant, Arc<HttpSession>)>>,
    pub(super) updates: Arc<Monitor>,
}

impl HttpState {
    pub(super) fn authorize(&self, headers: &HeaderMap) -> Result<(), StatusCode> {
        let hosts: Vec<_> = headers.get_all("host").iter().collect();
        if hosts.len() > 1 {
            return Err(StatusCode::FORBIDDEN);
        }
        if let Some(host) = hosts.first() {
            if !host.to_str().ok().is_some_and(is_loopback_host_header) {
                return Err(StatusCode::FORBIDDEN);
            }
        }
        let origins: Vec<_> = headers.get_all("origin").iter().collect();
        if origins.len() > 1 {
            return Err(StatusCode::FORBIDDEN);
        }
        if let Some(origin) = origins.first() {
            if !origin.to_str().ok().is_some_and(is_loopback_origin) {
                return Err(StatusCode::FORBIDDEN);
            }
        }
        let expected = self.bearer.as_str();
        {
            let provided = headers
                .get("authorization")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.strip_prefix("Bearer "))
                .unwrap_or("");
            if !bool::from(provided.as_bytes().ct_eq(expected.as_bytes())) {
                return Err(StatusCode::UNAUTHORIZED);
            }
        }
        if let Some(version) = headers.get("mcp-protocol-version") {
            if !matches!(
                version.to_str(),
                Ok("2025-11-25" | "2025-06-18" | "2025-03-26" | "2024-11-05")
            ) {
                return Err(StatusCode::BAD_REQUEST);
            }
        }
        Ok(())
    }

    pub(super) async fn session(
        &self,
        headers: &HeaderMap,
    ) -> Result<Option<Arc<HttpSession>>, StatusCode> {
        let Some(id) = headers.get("mcp-session-id") else {
            return Ok(None);
        };
        let id = id.to_str().map_err(|_| StatusCode::BAD_REQUEST)?;
        let mut sessions = self.sessions.lock().await;
        retain_sessions(&mut sessions);
        let (used, session) = sessions.get_mut(id).ok_or(StatusCode::NOT_FOUND)?;
        *used = Instant::now();
        Ok(Some(session.clone()))
    }

    pub(super) async fn new_session(&self, protocol_version: String) -> Result<String, StatusCode> {
        let mut sessions = self.sessions.lock().await;
        retain_sessions(&mut sessions);
        if sessions.len() >= SESSION_LIMIT {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
        let id = uuid::Uuid::new_v4().to_string();
        sessions.insert(
            id.clone(),
            (
                Instant::now(),
                Arc::new(HttpSession {
                    subscriptions: Subscriptions::with_monitor(Arc::clone(&self.updates)),
                    protocol_version,
                    stream_slot: Arc::new(Semaphore::new(1)),
                    closed: watch::channel(false).0,
                }),
            ),
        );
        Ok(id)
    }
}

pub(super) fn retain_sessions(sessions: &mut HashMap<String, (Instant, Arc<HttpSession>)>) {
    sessions.retain(|_, (last, session)| {
        if last.elapsed() < SESSION_IDLE || session.stream_slot.available_permits() == 0 {
            true
        } else {
            session.closed.send_replace(true);
            false
        }
    });
}

pub async fn run_mcp_http_with_options(
    options: crate::mcp::McpOptions,
) -> Result<(), Box<dyn std::error::Error>> {
    run_mcp_http_until_options(crate::platform::wait_shutdown_signal(), options).await
}

async fn run_mcp_http_until_options<F: std::future::Future<Output = ()> + Send + 'static>(
    shutdown_signal: F,
    options: crate::mcp::McpOptions,
) -> Result<(), Box<dyn std::error::Error>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let signal_task = tokio::spawn(async move {
        shutdown_signal.await;
        let _ = tx.send(());
    });
    let res = serve_mcp_http(rx, options).await;
    signal_task.abort();
    res
}

fn is_loopback_bind_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

async fn add_security_headers(req: Request<axum::body::Body>, next: Next) -> Response {
    let mut res = next.run(req).await;
    let headers = res.headers_mut();
    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    headers.insert("x-frame-options", HeaderValue::from_static("DENY"));
    res
}

async fn serve_mcp_http(
    shutdown: tokio::sync::oneshot::Receiver<()>,
    options: crate::mcp::McpOptions,
) -> Result<(), Box<dyn std::error::Error>> {
    let host = env::var("MCP_HTTP_HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
    let port = env::var("MCP_HTTP_PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(7843);
    if !is_loopback_bind_host(&host) {
        return Err("MCP_HTTP_HOST must be loopback-only".into());
    }
    let bearer = env::var("MCP_HTTP_BEARER_TOKEN")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .ok_or("MCP_HTTP_BEARER_TOKEN is required for Streamable HTTP")?;
    if bearer.len() < 32 {
        return Err("MCP_HTTP_BEARER_TOKEN must have at least 32 characters".into());
    }
    let state = Arc::new(HttpState {
        bearer,
        mcp_options: options,
        sessions: Mutex::default(),
        updates: resource_subscriptions::monitor(),
    });
    let reaper_state = Arc::clone(&state);
    let reaper = tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tick.tick().await;
            let mut sessions = reaper_state.sessions.lock().await;
            retain_sessions(&mut sessions);
        }
    });
    let app = Router::new()
        .route("/mcp", post(post_mcp).get(get_mcp).delete(delete_mcp))
        .layer(DefaultBodyLimit::max(4 * 1024 * 1024))
        .layer(middleware::from_fn(add_security_headers))
        .with_state(Arc::clone(&state));
    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    eprintln!("MCP Streamable HTTP listening on http://{host}:{port}/mcp");
    let serve_result = axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let _ = shutdown.await;
            let mut sessions = state.sessions.lock().await;
            for (_, (_, session)) in sessions.drain() {
                session.closed.send_replace(true);
            }
        })
        .await;
    reaper.abort();
    serve_result.map_err(Into::into)
}

#[cfg(test)]
mod tests;
