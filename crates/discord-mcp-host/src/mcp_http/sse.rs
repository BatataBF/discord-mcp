use std::collections::VecDeque;
use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::IntoResponse;
use futures_util::stream;

use crate::resource_subscriptions;

use super::auth::accept_includes;
use super::{retain_sessions, HttpState};

pub(super) async fn get_mcp(
    State(state): State<Arc<HttpState>>,
    headers: HeaderMap,
) -> axum::response::Response {
    if let Err(status) = state.authorize(&headers) {
        return status.into_response();
    }
    let session = match state.session(&headers).await {
        Ok(Some(session)) => session,
        Ok(None) => return StatusCode::BAD_REQUEST.into_response(),
        Err(status) => return status.into_response(),
    };
    if !accept_includes(&headers, &["text/event-stream"]) {
        return StatusCode::NOT_ACCEPTABLE.into_response();
    }
    let Ok(slot) = session.stream_slot.clone().try_acquire_owned() else {
        return StatusCode::CONFLICT.into_response();
    };
    let closed = session.closed.subscribe();
    let stream = stream::unfold(
        (
            state.updates.subscribe(),
            closed,
            session,
            slot,
            VecDeque::<&'static str>::new(),
        ),
        |mut state| async move {
            loop {
                if let Some(uri) = state.4.pop_front() {
                    return Some((
                        Ok::<_, std::convert::Infallible>(
                            Event::default()
                                .data(resource_subscriptions::notification(uri).to_string()),
                        ),
                        state,
                    ));
                }
                if *state.1.borrow() {
                    return None;
                }
                tokio::select! {
                    _ = state.1.changed() => return None,
                    event = state.0.recv() => match event {
                        Ok(uri) if state.2.subscriptions.contains(uri).await => {
                            return Some((Ok::<_, std::convert::Infallible>(
                                Event::default().data(resource_subscriptions::notification(uri).to_string())
                            ), state));
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            state.4.extend(state.2.subscriptions.subscribed_uris().await);
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
                        _ => {}
                    }
                }
            }
        },
    );
    let mut response = Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response();
    response
        .headers_mut()
        .insert("cache-control", HeaderValue::from_static("no-store"));
    response
}

pub(super) async fn delete_mcp(
    State(state): State<Arc<HttpState>>,
    headers: HeaderMap,
) -> StatusCode {
    if let Err(status) = state.authorize(&headers) {
        return status;
    }
    let Some(id) = headers
        .get("mcp-session-id")
        .and_then(|value| value.to_str().ok())
    else {
        return StatusCode::BAD_REQUEST;
    };
    let mut sessions = state.sessions.lock().await;
    retain_sessions(&mut sessions);
    let Some((_, session)) = sessions.remove(id) else {
        return StatusCode::NOT_FOUND;
    };
    session.closed.send_replace(true);
    StatusCode::NO_CONTENT
}
