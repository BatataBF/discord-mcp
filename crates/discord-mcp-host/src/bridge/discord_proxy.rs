use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::http::{Method, StatusCode, Uri};
use axum::Json;
use serde_json::{json, Value};

use crate::platform::{
    allowed_user_dirs, is_snowflake, pct_encode, shared_external_http_client, validate_path_inside,
};

use super::security::{
    attachment_upload_url, is_safe_discord_request, pct_decode_query, validate_client_url_payload,
    validate_sql_payload,
};
use super::state::AppState;
use super::MAX_UPLOAD_BYTES;

pub(super) fn normalize_snippet_for_dedup(content: &str) -> String {
    let mut out = String::with_capacity(120);
    let mut chars = 0usize;
    let mut need_space = false;
    for word in content.split_whitespace() {
        if need_space {
            if chars >= 120 {
                break;
            }
            out.push(' ');
            chars += 1;
        }
        for ch in word.chars() {
            if chars >= 120 {
                return out;
            }
            out.push(ch.to_ascii_lowercase());
            chars += 1;
        }
        need_space = true;
    }
    out
}

pub(super) async fn post_scan_guilds(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    scan_guilds_with_deadline(state, body, Instant::now() + Duration::from_secs(45)).await
}

pub(super) async fn scan_guilds_with_deadline(
    state: Arc<AppState>,
    body: Value,
    deadline: Instant,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let query = body
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    if query.is_empty() || query.len() > 512 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "query must be 1 to 512 bytes" })),
        ));
    }
    let limit_per_guild = body
        .get("limit_per_guild")
        .and_then(Value::as_u64)
        .unwrap_or(5)
        .clamp(1, 25) as usize;
    let max_guilds = body
        .get("max_guilds")
        .and_then(Value::as_u64)
        .unwrap_or(100)
        .clamp(1, 100) as usize;

    let guilds_rpc = state
        .call_rpc("GET", "/users/@me/guilds", None, 20_000)
        .await
        .map_err(|(c, e)| (c, Json(e)))?;
    let guilds_val: Value = guilds_rpc
        .get("body")
        .and_then(Value::as_str)
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(Value::Null);
    let guilds: Vec<Value> = guilds_val
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .take(max_guilds)
        .collect();

    let encoded_q = pct_encode(&query);
    let mut seen_norm = std::collections::HashSet::new();
    let mut matches_out = Vec::new();
    let mut scanned = 0usize;
    let mut guilds_with_hits = 0usize;
    let total_guilds = guilds.len();

    for (idx, g) in guilds.into_iter().enumerate() {
        if Instant::now() >= deadline {
            break;
        }
        let Some(gid) = g
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| is_snowflake(id))
        else {
            continue;
        };
        let gname = g.get("name").and_then(Value::as_str).unwrap_or(gid);
        scanned += 1;

        let path = format!(
            "/guilds/{gid}/messages/search?content={encoded_q}&sort_by=timestamp&sort_order=desc"
        );
        let mut parsed_body: Option<Value> = None;
        for _ in 0..3 {
            let Ok(res) = state.call_rpc("GET", &path, None, 20_000).await else {
                break;
            };
            let status = res.get("status").and_then(Value::as_u64).unwrap_or(0);
            let parsed: Value = res
                .get("body")
                .and_then(Value::as_str)
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or(Value::Null);
            if status == 202 || status == 429 {
                let wait_s = parsed
                    .get("retry_after")
                    .and_then(Value::as_f64)
                    .unwrap_or(1.5)
                    .clamp(0.5, 4.0);
                tokio::time::sleep(Duration::from_secs_f64(wait_s)).await;
                continue;
            }
            if status == 200 {
                parsed_body = Some(parsed);
            }
            break;
        }

        let Some(pb) = parsed_body else { continue };
        let total = pb.get("total_results").and_then(Value::as_u64).unwrap_or(0);
        let groups = pb
            .get("messages")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let is_last = idx + 1 == total_guilds;
        if total == 0 || groups.is_empty() {
            if !is_last {
                tokio::time::sleep(Duration::from_millis(180)).await;
            }
            continue;
        }
        guilds_with_hits += 1;

        let mut added_for_guild = 0usize;
        for grp in groups {
            if added_for_guild >= limit_per_guild {
                break;
            }
            let Some(arr) = grp.as_array() else { continue };
            let msg = arr
                .iter()
                .find(|m| m.get("hit").and_then(Value::as_bool) == Some(true))
                .or_else(|| arr.first());
            let Some(m) = msg else { continue };
            let content = m.get("content").and_then(Value::as_str).unwrap_or("");
            let norm = normalize_snippet_for_dedup(content);
            if !norm.is_empty() && !seen_norm.insert(norm) {
                continue;
            }
            let cid = m.get("channel_id").and_then(Value::as_str).unwrap_or("");
            let mid = m.get("id").and_then(Value::as_str).unwrap_or("");
            let author = m
                .get("author")
                .and_then(|a| {
                    a.get("global_name")
                        .and_then(Value::as_str)
                        .or_else(|| a.get("username").and_then(Value::as_str))
                })
                .unwrap_or("unknown");
            let ts = m.get("timestamp").and_then(Value::as_str).unwrap_or("");
            matches_out.push(json!({
                "guild_id": gid,
                "guild_name": gname,
                "channel_id": cid,
                "message_id": mid,
                "timestamp": ts,
                "author": author,
                "content": content.chars().take(500).collect::<String>(),
                "jump_url": format!("https://discord.com/channels/{gid}/{cid}/{mid}"),
            }));
            added_for_guild += 1;
        }
        if !is_last {
            tokio::time::sleep(Duration::from_millis(220)).await;
        }
    }

    matches_out.sort_by(|a, b| {
        b.get("timestamp")
            .and_then(Value::as_str)
            .unwrap_or("")
            .cmp(a.get("timestamp").and_then(Value::as_str).unwrap_or(""))
    });

    Ok(Json(json!({
        "ok": true,
        "query": query,
        "scanned_guilds": scanned,
        "guilds_with_hits": guilds_with_hits,
        "deduped_matches": matches_out.len(),
        "matches": matches_out,
    })))
}

pub(super) async fn rpc_proxy(
    state: &Arc<AppState>,
    method: &str,
    discord_path: &str,
    body: Option<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    match state.call_rpc(method, discord_path, body, 20_000).await {
        Ok(res) => Ok(Json(json!({ "ok": true, "result": res }))),
        Err((c, e)) => Err((c, Json(e))),
    }
}

pub(super) async fn discord_fallback(
    State(state): State<Arc<AppState>>,
    method: Method,
    uri: Uri,
    body_bytes: axum::body::Bytes,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let path = uri.path();
    let query = uri.query().map(|q| format!("?{q}")).unwrap_or_default();
    let body: Option<Value> = if body_bytes.is_empty() {
        None
    } else {
        Some(serde_json::from_slice(&body_bytes).map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": "Request body must be valid JSON" })),
            )
        })?)
    };

    // High-level shortcuts
    match (method.as_str(), path) {
        ("GET", "/discord/me") => return rpc_proxy(&state, "GET", "/users/@me", None).await,
        ("GET", "/discord/guilds") => {
            return rpc_proxy(&state, "GET", "/users/@me/guilds", None).await
        }
        ("GET", "/discord/dms") => {
            return rpc_proxy(&state, "GET", "/users/@me/channels", None).await
        }
        ("GET", "/discord/relationships") => {
            return rpc_proxy(&state, "GET", "/users/@me/relationships", None).await
        }
        ("GET", "/discord/online-friends") => {
            return rpc_proxy(&state, "ONLINE_FRIENDS", "/online-friends", None).await
        }
        ("GET", "/discord/favorite-gifs") => {
            return rpc_proxy(&state, "FAVORITE_GIFS", "/favorite-gifs", None).await
        }
        ("GET", "/discord/current-place") => {
            return rpc_proxy(&state, "CURRENT_PLACE", "/current-place", None).await
        }
        ("GET", "/discord/host-info") => {
            return rpc_proxy(&state, "HOST_INFO", "/host-info", None).await
        }
        ("GET", "/discord/mentions") => {
            return rpc_proxy(&state, "GET", &format!("/users/@me/mentions{query}"), None).await;
        }
        ("GET", "/discord/sticker-packs") => {
            return rpc_proxy(&state, "GET", "/sticker-packs", None).await;
        }
        ("GET", "/discord/soundboard-default-sounds") => {
            return rpc_proxy(&state, "GET", "/soundboard-default-sounds", None).await;
        }
        ("GET", "/discord/gifs/search") => {
            return rpc_proxy(&state, "GET", &format!("/gifs/search{query}"), None).await;
        }
        ("POST", "/discord/sql") => {
            validate_sql_payload(body.as_ref())?;
            return rpc_proxy(&state, "SQL", "/sql", body).await;
        }
        ("POST", "/discord/ui/toast") => {
            return rpc_proxy(&state, "TOAST", "/ui/toast", body).await
        }
        ("POST", "/discord/ui/notify") => {
            return rpc_proxy(&state, "NOTIFY", "/ui/notify", body).await
        }
        ("POST", "/discord/ui/copy") => return rpc_proxy(&state, "COPY", "/ui/copy", body).await,
        ("POST", "/discord/ui/open-url") => {
            validate_client_url_payload("OPEN_URL", body.as_ref())?;
            return rpc_proxy(&state, "OPEN_URL", "/ui/open-url", body).await;
        }
        ("GET", "/discord/cache/stats") => {
            return rpc_proxy(&state, "CACHE_STATS", "/cache/stats", None).await;
        }
        ("GET", "/discord/cache/users") => {
            let raw_q = uri
                .query()
                .and_then(|qs| qs.split('&').find_map(|p| p.strip_prefix("q=")))
                .unwrap_or("");
            let limit = uri
                .query()
                .and_then(|qs| qs.split('&').find_map(|p| p.strip_prefix("limit=")))
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(25)
                .clamp(1, 100);
            let q = pct_decode_query(raw_q)
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            let sql = format!(
                "SELECT k, v FROM users WHERE CAST(v AS TEXT) LIKE ? ESCAPE '\\' LIMIT {limit}"
            );
            return rpc_proxy(
                &state,
                "SQL",
                "/sql",
                Some(json!({ "query": sql, "args": [format!("%{q}%")] })),
            )
            .await;
        }
        _ => {}
    }

    // Format messages shortcut
    if method == Method::GET {
        if let Some(cid) = path.strip_prefix("/discord/format-messages/") {
            if !is_snowflake(cid) {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "error": "Invalid channel_id" })),
                ));
            }
            let res = state
                .call_rpc(
                    "GET",
                    &format!("/channels/{cid}/messages{query}"),
                    None,
                    20_000,
                )
                .await
                .map_err(|(c, e)| (c, Json(e)))?;
            return Ok(Json(
                json!({ "ok": true, "channel_id": cid, "result": res }),
            ));
        }
    }

    // Upload / voice-message using Discord's 2-step signed attachment flow
    if method == Method::POST && (path.ends_with("/upload") || path.ends_with("/voice-message")) {
        let is_voice = path.ends_with("/voice-message");
        let suffix = if is_voice {
            "/voice-message"
        } else {
            "/upload"
        };
        let cid = path
            .strip_prefix("/discord/channels/")
            .and_then(|s| s.strip_suffix(suffix))
            .filter(|s| !s.contains('/'))
            .unwrap_or("");
        return handle_discord_upload(&state, cid, is_voice, body, attachment_upload_url).await;
    }

    // Forum post shortcut
    if method == Method::POST {
        if let Some(rest) = path.strip_prefix("/discord/forums/") {
            if let Some(cid) = rest.strip_suffix("/post") {
                if !is_snowflake(cid) {
                    return Err((
                        StatusCode::BAD_REQUEST,
                        Json(json!({ "ok": false, "error": "Invalid forum channel_id" })),
                    ));
                }
                let b = body.unwrap_or_else(|| json!({}));
                let payload = json!({
                    "name": b.get("name").and_then(Value::as_str).unwrap_or("New post"),
                    "message": { "content": b.get("content").and_then(Value::as_str).unwrap_or("") },
                });
                return rpc_proxy(
                    &state,
                    "POST",
                    &format!("/channels/{cid}/threads"),
                    Some(payload),
                )
                .await;
            }
        }
    }

    // Generic Discord REST passthrough (enforces blocked prefixes, MFA guard, and path checks)
    if let Some(discord_rest_path) = path.strip_prefix("/discord") {
        let full_path = format!("{discord_rest_path}{query}");
        if !is_safe_discord_request(&method, &full_path) {
            return Err((
                StatusCode::FORBIDDEN,
                Json(
                    json!({ "ok": false, "error": "Discord passthrough path or method is blocked by the local safety policy" }),
                ),
            ));
        }
        return rpc_proxy(&state, method.as_str(), &full_path, body).await;
    }

    Err((
        StatusCode::NOT_FOUND,
        Json(json!({ "ok": false, "error": "Not found", "path": path })),
    ))
}

pub(super) async fn handle_discord_upload(
    state: &Arc<AppState>,
    cid: &str,
    is_voice: bool,
    body: Option<Value>,
    validate_upload_url: fn(&str) -> Option<reqwest::Url>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !is_snowflake(cid) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Invalid channel_id" })),
        ));
    }
    let b = body.unwrap_or_else(|| json!({}));
    let raw_file = b.get("file").and_then(Value::as_str).unwrap_or("");
    let raw_file_owned = raw_file.to_owned();
    let resolved = tokio::task::spawn_blocking(move || {
        validate_path_inside(&allowed_user_dirs(), &raw_file_owned)
    })
    .await
    .map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": "file path validation task failed" })),
        )
    })?
    .map_err(|e| {
        (
            StatusCode::FORBIDDEN,
            Json(json!({ "ok": false, "error": e })),
        )
    })?;
    let data = crate::platform::read_bounded_file(&resolved, MAX_UPLOAD_BYTES)
        .await
        .map_err(|error| {
            let status = if error.kind() == std::io::ErrorKind::InvalidData {
                StatusCode::PAYLOAD_TOO_LARGE
            } else {
                StatusCode::BAD_REQUEST
            };
            (
                status,
                Json(json!({ "ok":false,"error":error.to_string() })),
            )
        })?;
    let filename = resolved
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(if is_voice {
            "voice-message.ogg"
        } else {
            "upload.bin"
        })
        .to_owned();

    // Step 1: request signed storage upload URL from Discord via the active session
    let attach_req = json!({
        "files": [{ "filename": filename, "file_size": data.len(), "id": "0" }]
    });
    let attach_rpc = state
        .call_rpc(
            "POST",
            &format!("/channels/{cid}/attachments"),
            Some(attach_req),
            20_000,
        )
        .await
        .map_err(|(c, e)| (c, Json(e)))?;
    let attach_body: Value = attach_rpc
        .get("body")
        .and_then(Value::as_str)
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(Value::Null);
    let slot = attach_body
        .get("attachments")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .ok_or_else(|| {
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "ok": false, "error": "Discord did not return an attachment upload slot" })),
            )
        })?;
    let upload_url = slot.get("upload_url").and_then(Value::as_str).unwrap_or("");
    let uploaded_filename = slot
        .get("upload_filename")
        .and_then(Value::as_str)
        .unwrap_or("");
    let upload_url = validate_upload_url(upload_url).ok_or_else(|| (
        StatusCode::BAD_GATEWAY,
        Json(json!({"ok":false,"error":"Discord did not return an approved attachment storage URL"})),
    ))?;
    if uploaded_filename.is_empty() {
        return Err((
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": "Invalid attachment upload slot from Discord" })),
        ));
    }

    // Steps 2 and 3: PUT raw bytes to the signed upload URL and post the message
    upload_to_storage_and_post(
        state,
        StorageUpload {
            cid,
            is_voice,
            filename,
            uploaded_filename: uploaded_filename.to_owned(),
            upload_url,
            data,
            body: &b,
        },
    )
    .await
}

pub(super) struct StorageUpload<'a> {
    pub(super) cid: &'a str,
    pub(super) is_voice: bool,
    pub(super) filename: String,
    pub(super) uploaded_filename: String,
    pub(super) upload_url: reqwest::Url,
    pub(super) data: Vec<u8>,
    pub(super) body: &'a Value,
}

pub(super) async fn upload_to_storage_and_post(
    state: &Arc<AppState>,
    upload: StorageUpload<'_>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let StorageUpload {
        cid,
        is_voice,
        filename,
        uploaded_filename,
        upload_url,
        data,
        body: b,
    } = upload;
    let put_res = shared_external_http_client()
        .put(upload_url)
        .timeout(Duration::from_secs(60))
        .header(
            "Content-Type",
            if is_voice {
                "audio/ogg"
            } else {
                "application/octet-stream"
            },
        )
        .body(data)
        .send()
        .await
        .map_err(|e| {
            (
                StatusCode::BAD_GATEWAY,
                Json(
                    json!({ "ok": false, "error": format!("Upload PUT failed: {}", e.without_url()) }),
                ),
            )
        })?;
    if !put_res.status().is_success() {
        return Err((
            StatusCode::BAD_GATEWAY,
            Json(
                json!({ "ok": false, "error": format!("Attachment upload returned HTTP {}", put_res.status()) }),
            ),
        ));
    }

    let mut att = json!({
        "id": "0",
        "filename": filename,
        "uploaded_filename": uploaded_filename,
    });
    if let Some(desc) = b
        .get("description")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        att["description"] = json!(desc);
    }
    let msg_payload = if is_voice {
        json!({
            "flags": 8192,
            "attachments": [{
                "id": "0",
                "filename": filename,
                "uploaded_filename": uploaded_filename,
                "duration_secs": b.get("duration_secs").and_then(Value::as_f64).unwrap_or(5.0),
                "waveform": b.get("waveform").and_then(Value::as_str).unwrap_or("AAAAAAAA"),
            }]
        })
    } else {
        json!({
            "content": b.get("content").and_then(Value::as_str).unwrap_or(""),
            "attachments": [att],
        })
    };
    rpc_proxy(
        state,
        "POST",
        &format!("/channels/{cid}/messages"),
        Some(msg_payload),
    )
    .await
}
