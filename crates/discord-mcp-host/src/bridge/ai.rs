use std::sync::Arc;

use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde_json::{json, Value};
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::ai_runner::{
    list_installed_providers, load_ai_config, run_ai_task, run_ai_task_with_attachments,
    save_ai_config, AiAttachment, AiConfig,
};
use crate::platform::{allowed_user_dirs, is_snowflake, validate_path_inside};

use super::state::{
    is_valid_chat_scope, persist_snapshot, serialize_ai_chats, serialize_channel_digests,
    AiChatTurn, AiTaskRecord, AppState, BridgeInner, MAX_CHAT_SCOPES, MAX_CHAT_TURNS_PER_SCOPE,
};
use super::transport::WaitQuery;
use super::{now_ms, MAX_AI_TASKS, MAX_AI_TEXT_BYTES};

pub(super) fn format_ai_note_markdown(label: &str, text: &str) -> String {
    let lines: Vec<String> = text.trim().lines().map(|l| format!("> {l}")).collect();
    if lines.is_empty() {
        format!("> **[{label}]**")
    } else {
        format!("> **[{label}]**\n{}", lines.join("\n"))
    }
}

pub(super) async fn get_ai_providers() -> Json<Value> {
    let (providers, config) =
        tokio::task::spawn_blocking(|| (list_installed_providers(), load_ai_config()))
            .await
            .unwrap_or_else(|_| (Vec::new(), AiConfig::default()));
    Json(json!({
        "ok": true,
        "providers": providers,
        "config": config,
    }))
}

pub(super) async fn get_mcp_tools() -> Json<Value> {
    let tools: Vec<Value> = crate::mcp::tool_definitions()
        .iter()
        .map(|t| {
            json!({
                "name": t.get("name").and_then(Value::as_str).unwrap_or(""),
                "description": t.get("description").and_then(Value::as_str).unwrap_or(""),
            })
        })
        .collect();
    Json(json!({
        "ok": true,
        "count": tools.len(),
        "tools": tools,
    }))
}

pub(super) async fn get_ai_config() -> Json<Value> {
    let config = tokio::task::spawn_blocking(load_ai_config)
        .await
        .unwrap_or_default();
    Json(json!({ "ok": true, "config": config }))
}

pub(super) async fn put_ai_config(Json(cfg): Json<AiConfig>) -> Json<Value> {
    let fallback = cfg.clone();
    let saved = tokio::task::spawn_blocking(move || save_ai_config(&cfg))
        .await
        .unwrap_or(fallback);
    Json(json!({ "ok": true, "config": saved }))
}

pub(super) fn extract_ai_overrides(body: &Value) -> Result<AiConfig, (StatusCode, Json<Value>)> {
    let custom_bin = body
        .get("custom_bin")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    if custom_bin.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Invalid control character in custom_bin" })),
        ));
    }
    Ok(AiConfig {
        provider: body
            .get("provider")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned(),
        custom_bin,
        custom_args: body
            .get("custom_args")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        exec_mode: body
            .get("exec_mode")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned(),
        default_model: body
            .get("default_model")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned(),
        agentic: body
            .get("agentic")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

pub(super) async fn post_ai_run(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let prompt = body
        .get("prompt")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    let content = body
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    validate_ai_text(&prompt, "prompt")?;
    validate_ai_text(&content, "content")?;
    if prompt.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Missing prompt" })),
        ));
    }
    let overrides = extract_ai_overrides(&body)?;
    let _slot = state.ai_slots.acquire().await.map_err(|_| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "ok": false, "error": "AI worker pool is unavailable" })),
        )
    })?;
    match run_ai_task(&prompt, &content, overrides).await {
        Ok((provider, result)) => Ok(Json(
            json!({ "ok": true, "provider": provider, "result": result }),
        )),
        Err(e) => Err((
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": e })),
        )),
    }
}

pub(super) fn validate_ai_text(value: &str, field: &str) -> Result<(), (StatusCode, Json<Value>)> {
    if value.len() > MAX_AI_TEXT_BYTES {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({
                "ok": false,
                "error": format!("{field} exceeds the {} KiB limit", MAX_AI_TEXT_BYTES / 1024),
            })),
        ));
    }
    Ok(())
}

pub(super) async fn post_ai_task(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let show_note = body
        .get("show_note")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let message_id = body
        .get("message_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let prompt = body
        .get("prompt")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    if (show_note && !is_snowflake(&message_id)) || prompt.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Missing valid message_id or prompt" })),
        ));
    }
    let original_content = body
        .get("original_content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    validate_ai_text(&prompt, "prompt")?;
    validate_ai_text(&original_content, "original_content")?;
    let mut attachments: Vec<AiAttachment> = body
        .get("attachments")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    if !attachments.is_empty() {
        attachments = tokio::task::spawn_blocking(move || {
            let allowed_dirs = allowed_user_dirs();
            for att in &mut attachments {
                let raw_path = att.path.trim();
                if !raw_path.is_empty() {
                    let resolved = validate_path_inside(&allowed_dirs, raw_path)?;
                    att.path = resolved.to_string_lossy().into_owned();
                }
            }
            Ok::<_, String>(attachments)
        })
        .await
        .map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "ok": false,
                    "error": "Attachment validation task failed"
                })),
            )
        })?
        .map_err(|_| {
            (
                StatusCode::FORBIDDEN,
                Json(json!({
                    "ok": false,
                    "error": "Attachment path is outside allowed directories"
                })),
            )
        })?;
    }
    let label_suffix = body
        .get("label_suffix")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();

    let overrides = extract_ai_overrides(&body)?;

    let channel_id = body
        .get("channel_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let kind = body
        .get("kind")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            if !show_note && !channel_id.is_empty() {
                "channel_digest".into()
            } else {
                "message_action".into()
            }
        });
    let channel_name = body
        .get("channel_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let guild_name = body
        .get("guild_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let message_count = body
        .get("message_count")
        .and_then(Value::as_u64)
        .map(|n| n as usize);
    let entities = body.get("entities").cloned().filter(|v| !v.is_null());

    let task_id = Uuid::new_v4().to_string();
    let now = now_ms();
    let rec = AiTaskRecord {
        id: task_id.clone(),
        kind: kind.clone(),
        message_id: message_id.clone(),
        channel_id: channel_id.clone(),
        channel_name,
        guild_id: body
            .get("guild_id")
            .and_then(Value::as_str)
            .map(str::to_owned),
        guild_name,
        author_id: body
            .get("author_id")
            .and_then(Value::as_str)
            .map(str::to_owned),
        message_count,
        entities,
        original_content: original_content.clone(),
        prompt: prompt.clone(),
        label_suffix: label_suffix.clone(),
        status: "running".into(),
        provider: None,
        result: None,
        error: None,
        created_at: now,
        updated_at: now,
    };

    let digest_snapshot = {
        let mut inner = state.inner.lock().await;
        if kind == "channel_digest" && !channel_id.is_empty() {
            if let Some(existing) = inner
                .ai_tasks
                .iter()
                .rev()
                .find(|t| {
                    t.kind == "channel_digest"
                        && t.channel_id == channel_id
                        && t.status == "running"
                })
                .cloned()
            {
                return Ok(Json(
                    json!({ "ok": true, "deduplicated": true, "task": existing }),
                ));
            }
        }
        if inner.ai_abort_handles.len() >= MAX_AI_TASKS {
            return Err((
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({ "ok": false, "error": "Too many running AI tasks" })),
            ));
        }
        inner.ai_tasks.push_back(rec.clone());
        while inner.ai_tasks.len() > MAX_AI_TASKS {
            let Some(evicted) = inner.ai_tasks.pop_front() else {
                break;
            };
            if let Some(handle) = inner.ai_abort_handles.remove(&evicted.id) {
                handle.abort();
            }
        }
        if kind == "channel_digest" {
            serialize_channel_digests(state.digests_path.as_deref(), &inner.ai_tasks)
        } else {
            None
        }
    };
    persist_snapshot(&state.persist_lock, digest_snapshot).await;

    let st = Arc::clone(&state);
    let tid = task_id.clone();
    let ai_slots = Arc::clone(&state.ai_slots);
    let is_digest = kind == "channel_digest";
    let mut overrides = overrides;
    if kind == "ai_chat" {
        overrides.agentic = true;
    }
    let (start_tx, start_rx) = oneshot::channel::<()>();
    let handle = tokio::spawn(async move {
        let _ = start_rx.await;
        let _slot = ai_slots.acquire_owned().await.ok();
        let res =
            run_ai_task_with_attachments(&prompt, &original_content, overrides, &attachments).await;
        let (status, provider_opt, text_opt, err_opt, note_md) = match res {
            Ok((prov, answer)) => {
                let full_label = if label_suffix.is_empty() {
                    prov.clone()
                } else {
                    format!("{prov} · {label_suffix}")
                };
                let md = format_ai_note_markdown(&full_label, &answer);
                ("done".to_owned(), Some(prov), Some(answer), None, md)
            }
            Err(e) => {
                let md = format_ai_note_markdown("AI Error", &e);
                ("error".to_owned(), None, None, Some(e), md)
            }
        };
        let (should_notify_note, digest_snapshot) = {
            let mut inner = st.inner.lock().await;
            inner.ai_abort_handles.remove(&tid);
            let mut notify = false;
            if let Some(t) = inner.ai_tasks.iter_mut().find(|t| t.id == tid) {
                if t.status == "running" {
                    t.status = status;
                    t.provider = provider_opt;
                    t.result = text_opt;
                    t.error = err_opt;
                    t.updated_at = now_ms();
                    if is_digest {
                        t.original_content.clear();
                        t.prompt.clear();
                    }
                    notify = show_note;
                }
            }
            let snap = if is_digest {
                serialize_channel_digests(st.digests_path.as_deref(), &inner.ai_tasks)
            } else {
                None
            };
            (notify, snap)
        };
        persist_snapshot(&st.persist_lock, digest_snapshot).await;
        if should_notify_note {
            let _ = st
                .call_rpc(
                    "SHOW_MESSAGE_NOTE",
                    "/ui/message-note",
                    Some(json!({ "message_id": message_id, "text": note_md })),
                    10_000,
                )
                .await;
        }
    });
    {
        let mut inner = state.inner.lock().await;
        register_running_task(&mut inner, task_id, handle.abort_handle(), start_tx);
    }

    Ok(Json(json!({ "ok": true, "task": rec })))
}

pub(super) fn register_running_task(
    inner: &mut BridgeInner,
    task_id: String,
    abort_handle: tokio::task::AbortHandle,
    start_tx: oneshot::Sender<()>,
) {
    let still_running = inner
        .ai_tasks
        .iter()
        .any(|t| t.id == task_id && t.status == "running");
    if still_running {
        inner.ai_abort_handles.insert(task_id, abort_handle);
        let _ = start_tx.send(());
    } else {
        abort_handle.abort();
    }
}

pub(super) async fn cancel_ai_task(
    State(state): State<Arc<AppState>>,
    AxumPath(task_id): AxumPath<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let (updated, digest_snapshot) = {
        let mut inner = state.inner.lock().await;
        if let Some(handle) = inner.ai_abort_handles.remove(&task_id) {
            handle.abort();
        }
        let Some(idx) = inner.ai_tasks.iter().position(|t| t.id == task_id) else {
            return Err((
                StatusCode::NOT_FOUND,
                Json(json!({ "ok": false, "error": "Task not found" })),
            ));
        };
        let is_digest = inner.ai_tasks[idx].kind == "channel_digest";
        if inner.ai_tasks[idx].status == "running" {
            inner.ai_tasks[idx].status = "cancelled".into();
            inner.ai_tasks[idx].error = Some("Cancelled by user".into());
            inner.ai_tasks[idx].updated_at = now_ms();
            if is_digest {
                inner.ai_tasks[idx].original_content.clear();
                inner.ai_tasks[idx].prompt.clear();
            }
        }
        let updated = inner.ai_tasks[idx].clone();
        let snap = if is_digest {
            serialize_channel_digests(state.digests_path.as_deref(), &inner.ai_tasks)
        } else {
            None
        };
        (updated, snap)
    };
    persist_snapshot(&state.persist_lock, digest_snapshot).await;
    Ok(Json(json!({ "ok": true, "task": updated })))
}

pub(super) async fn get_ai_task(
    State(state): State<Arc<AppState>>,
    AxumPath(task_id): AxumPath<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let inner = state.inner.lock().await;
    let Some(task) = inner.ai_tasks.iter().find(|t| t.id == task_id).cloned() else {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Task not found" })),
        ));
    };
    Ok(Json(json!({ "ok": true, "task": task })))
}

pub(super) async fn get_ai_tasks(
    State(state): State<Arc<AppState>>,
    Query(q): Query<WaitQuery>,
) -> Json<Value> {
    let limit = q.limit.unwrap_or(20).min(MAX_AI_TASKS);
    let inner = state.inner.lock().await;
    let tasks: Vec<AiTaskRecord> = inner
        .ai_tasks
        .iter()
        .rev()
        .filter(|t| q.status.as_deref().is_none_or(|s| t.status == s))
        .filter(|t| q.kind.as_deref().is_none_or(|k| t.kind == k))
        .filter(|t| q.channel_id.as_deref().is_none_or(|c| t.channel_id == c))
        .take(limit)
        .cloned()
        .collect();
    Json(json!({ "ok": true, "tasks": tasks }))
}

pub(super) async fn post_ai_task_result(
    State(state): State<Arc<AppState>>,
    AxumPath(task_id): AxumPath<String>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let result_text = body
        .get("result")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    let label = body
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or("AI")
        .trim()
        .to_owned();
    validate_ai_text(&result_text, "result")?;
    if result_text.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Missing result" })),
        ));
    }
    let (message_id, digest_snapshot) = {
        let mut inner = state.inner.lock().await;
        if let Some(handle) = inner.ai_abort_handles.remove(&task_id) {
            handle.abort();
        }
        let Some(idx) = inner.ai_tasks.iter().position(|t| t.id == task_id) else {
            return Err((
                StatusCode::NOT_FOUND,
                Json(json!({ "ok": false, "error": "Task not found" })),
            ));
        };
        let is_digest = inner.ai_tasks[idx].kind == "channel_digest";
        inner.ai_tasks[idx].status = "done".into();
        inner.ai_tasks[idx].provider = Some(label.clone());
        inner.ai_tasks[idx].result = Some(result_text.clone());
        inner.ai_tasks[idx].error = None;
        inner.ai_tasks[idx].updated_at = now_ms();
        let mid = inner.ai_tasks[idx].message_id.clone();
        let snap = if is_digest {
            serialize_channel_digests(state.digests_path.as_deref(), &inner.ai_tasks)
        } else {
            None
        };
        (mid, snap)
    };
    persist_snapshot(&state.persist_lock, digest_snapshot).await;
    if is_snowflake(&message_id) {
        let md = format_ai_note_markdown(&label, &result_text);
        let _ = state
            .call_rpc(
                "SHOW_MESSAGE_NOTE",
                "/ui/message-note",
                Some(json!({ "message_id": message_id, "text": md })),
                10_000,
            )
            .await;
    }
    Ok(Json(
        json!({ "ok": true, "task_id": task_id, "message_id": message_id }),
    ))
}

pub(super) async fn get_ai_chat(
    State(state): State<Arc<AppState>>,
    AxumPath(scope): AxumPath<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !is_valid_chat_scope(&scope) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Invalid chat scope" })),
        ));
    }
    let inner = state.inner.lock().await;
    let messages = inner.ai_chats.get(&scope).cloned().unwrap_or_default();
    Ok(Json(
        json!({ "ok": true, "scope": scope, "messages": messages }),
    ))
}

pub(super) async fn put_ai_chat(
    State(state): State<Arc<AppState>>,
    AxumPath(scope): AxumPath<String>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !is_valid_chat_scope(&scope) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Invalid chat scope" })),
        ));
    }
    let Some(raw_messages) = body.get("messages") else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Missing messages array" })),
        ));
    };
    let mut turns: Vec<AiChatTurn> =
        serde_json::from_value(raw_messages.clone()).map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": "Invalid messages array" })),
            )
        })?;
    if turns.len() > MAX_CHAT_TURNS_PER_SCOPE {
        let drop_n = turns.len() - MAX_CHAT_TURNS_PER_SCOPE;
        turns.drain(..drop_n);
    }
    let count = turns.len();
    let snapshot = {
        let mut inner = state.inner.lock().await;
        if turns.is_empty() {
            inner.ai_chats.remove(&scope);
        } else {
            if !inner.ai_chats.contains_key(&scope) && inner.ai_chats.len() >= MAX_CHAT_SCOPES {
                if let Some(oldest_key) = inner
                    .ai_chats
                    .iter()
                    .min_by_key(|(_, v)| v.last().map(|t| t.ts).unwrap_or(0))
                    .map(|(k, _)| k.clone())
                {
                    inner.ai_chats.remove(&oldest_key);
                }
            }
            inner.ai_chats.insert(scope.clone(), turns);
        }
        serialize_ai_chats(state.chats_path.as_deref(), &inner.ai_chats)
    };
    persist_snapshot(&state.persist_lock, snapshot).await;
    Ok(Json(json!({ "ok": true, "scope": scope, "count": count })))
}

pub(super) async fn delete_ai_chat(
    State(state): State<Arc<AppState>>,
    AxumPath(scope): AxumPath<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !is_valid_chat_scope(&scope) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Invalid chat scope" })),
        ));
    }
    let snapshot = {
        let mut inner = state.inner.lock().await;
        inner.ai_chats.remove(&scope);
        serialize_ai_chats(state.chats_path.as_deref(), &inner.ai_chats)
    };
    persist_snapshot(&state.persist_lock, snapshot).await;
    Ok(Json(json!({ "ok": true, "scope": scope })))
}
