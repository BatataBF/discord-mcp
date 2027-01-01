use std::sync::OnceLock;
use std::time::Duration;

use reqwest::Method;
use serde_json::{json, Value};

use super::bridge_tools::bridge_call_with_timeout;
use super::validation::s;

pub(super) fn resource_definitions() -> &'static [Value] {
    static CACHE: OnceLock<Vec<Value>> = OnceLock::new();
    CACHE.get_or_init(|| {
        vec![
            json!({
                "uri": "discord://current-place",
                "name": "Current Discord place",
                "description": "The guild and channel currently open in Discord Phoenix",
                "mimeType": "application/json"
            }),
            json!({
                "uri": "discord://health",
                "name": "Discord bridge health",
                "description": "Bridge, plugin, queue, and runtime health",
                "mimeType": "application/json"
            }),
            json!({
                "uri": crate::resource_subscriptions::PHOENIX_URI,
                "name": "Phoenix Gateway events",
                "description": "Recent events from the connected Phoenix bridge",
                "mimeType": "application/json"
            }),
        ]
    })
}

pub(super) fn resource_template_definitions() -> &'static [Value] {
    static CACHE: OnceLock<Vec<Value>> = OnceLock::new();
    CACHE.get_or_init(|| {
        vec![json!({
            "uriTemplate": "discord://channels/{channel_id}/messages?limit={limit}",
            "name": "Discord channel messages",
            "description": "Formatted recent messages from an accessible Discord channel",
            "mimeType": "application/json"
        })]
    })
}

pub(super) fn prompt_definitions() -> &'static [Value] {
    static CACHE: OnceLock<Vec<Value>> = OnceLock::new();
    CACHE.get_or_init(|| {
    vec![
        json!({
            "name": "channel_digest",
            "description": "Summarize recent messages from a Discord channel",
            "arguments": [
                { "name": "channel_id", "description": "Discord channel ID", "required": true },
                { "name": "limit", "description": "Number of messages, up to 100", "required": false },
                { "name": "focus", "description": "Optional focus such as decisions, tasks, or links", "required": false },
                { "name": "language", "description": "Optional response language (defaults to English)", "required": false }
            ]
        }),
        json!({
            "name": "message_analysis",
            "description": "Analyze a Discord message for translation, explanation, or summary",
            "arguments": [
                { "name": "message", "description": "Message text to analyze", "required": true },
                { "name": "instruction", "description": "Requested operation", "required": true },
                { "name": "language", "description": "Optional response language (defaults to English)", "required": false }
            ]
        }),
    ]
    })
}

pub(super) enum ResourceReadError {
    NotFound(String),
    Upstream(String),
}

pub(crate) async fn read_resource_with_timeout(
    client: &reqwest::Client,
    token: &str,
    uri: &str,
    timeout: Duration,
) -> Result<Value, String> {
    read_resource_typed(client, token, uri, timeout)
        .await
        .map_err(|err| match err {
            ResourceReadError::NotFound(msg) | ResourceReadError::Upstream(msg) => msg,
        })
}

pub(super) async fn read_resource_typed(
    client: &reqwest::Client,
    token: &str,
    uri: &str,
    timeout: Duration,
) -> Result<Value, ResourceReadError> {
    if uri == crate::resource_subscriptions::PHOENIX_URI {
        return bridge_call_with_timeout(
            client,
            token,
            Method::GET,
            "/discord/events?limit=50",
            None,
            timeout,
        )
        .await
        .map_err(ResourceReadError::Upstream);
    }
    if uri == "discord://current-place" {
        return Ok(bridge_call_with_timeout(
            client,
            token,
            Method::GET,
            "/discord/current-place",
            None,
            timeout,
        )
        .await
        .map_err(ResourceReadError::Upstream)?
        .get("result")
        .cloned()
        .unwrap_or(Value::Null));
    }
    if uri == "discord://health" {
        return bridge_call_with_timeout(client, token, Method::GET, "/health", None, timeout)
            .await
            .map_err(ResourceReadError::Upstream);
    }
    let prefix = "discord://channels/";
    let Some(rest) = uri.strip_prefix(prefix) else {
        return Err(ResourceReadError::NotFound(format!(
            "Unknown resource URI: {uri}"
        )));
    };
    let Some((channel_id, tail)) = rest.split_once("/messages") else {
        return Err(ResourceReadError::NotFound(
            "A valid channel message resource URI is required".into(),
        ));
    };
    if !tail.is_empty() && !tail.starts_with('?') {
        return Err(ResourceReadError::NotFound(
            "A valid channel message resource URI is required".into(),
        ));
    }
    let query = tail.strip_prefix('?').unwrap_or("");
    if !crate::platform::is_snowflake(channel_id) {
        return Err(ResourceReadError::NotFound(
            "A valid channel_id snowflake is required".into(),
        ));
    }
    let limit = query
        .split('&')
        .find_map(|part| part.strip_prefix("limit=")?.parse::<u64>().ok())
        .unwrap_or(50)
        .clamp(1, 100);
    bridge_call_with_timeout(
        client,
        token,
        Method::GET,
        &format!("/discord/format-messages/{channel_id}?limit={limit}"),
        None,
        timeout,
    )
    .await
    .map_err(ResourceReadError::Upstream)
}

pub(super) fn prompt_messages(
    name: &str,
    args: &Value,
) -> Result<(&'static str, Vec<Value>), String> {
    let language = s(args, "language").trim();
    let target_lang = if language.is_empty() {
        "English"
    } else {
        language
    };
    match name {
        "channel_digest" => {
            let channel_id = s(args, "channel_id");
            if channel_id.is_empty() {
                return Err("channel_id is required".into());
            }
            let limit = args
                .get("limit")
                .and_then(|v| {
                    v.as_u64()
                        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
                })
                .unwrap_or(50)
                .clamp(1, 100);
            let focus = s(args, "focus").trim();
            let focus_line = if focus.is_empty() {
                String::new()
            } else {
                format!("Focus the digest on: {focus}\n")
            };
            Ok((
                "Summarize recent messages from a Discord channel",
                vec![json!({
                    "role": "user",
                    "content": { "type": "text", "text": format!(
                        "Read the latest {limit} messages from Discord channel {channel_id}, then write a complete, lossless digest in {target_lang}. {focus_line}\
                        Preserve 100% of facts, decisions, action items, dates, numbers, names, caveats, and unresolved questions without omitting details for brevity. \
                        Place every link and media reference inline where it is discussed rather than grouping links at the end. \
                        Organize into clear ## sections and verify every detail against the source without inventing information."
                    ) }
                })],
            ))
        }
        "message_analysis" => {
            let message = s(args, "message");
            let instruction = s(args, "instruction");
            if message.is_empty() || instruction.is_empty() {
                return Err("message and instruction are required".into());
            }
            Ok((
                "Analyze a Discord message for translation, explanation, or summary",
                vec![json!({
                    "role": "user",
                    "content": { "type": "text", "text": format!(
                        "{instruction}\n\nDiscord message:\n{message}\n\n\
                        Answer in {target_lang}. Preserve 100% of original facts, nuances, names, numbers, dates, technical terms, uncertainty, and inline links without omitting or inventing information."
                    ) }
                })],
            ))
        }
        _ => Err(format!("Unknown prompt: {name}")),
    }
}
