use serde_json::Value;

pub const VALID_TOOLSETS: &[&str] = &[
    "all",
    "core",
    "messages",
    "guilds",
    "moderation",
    "threads",
    "voice",
    "social",
    "ai",
    "media",
    "phoenix_ui",
    "webhooks",
    "expressions",
];

pub fn parse_toolsets_csv(raw: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for part in raw.split(',') {
        let name = part.trim().to_ascii_lowercase();
        if name.is_empty() {
            continue;
        }
        if !VALID_TOOLSETS.contains(&name.as_str()) {
            return Err(format!(
                "Invalid MCP toolset '{name}'. Expected one of: {}",
                VALID_TOOLSETS.join(", ")
            ));
        }
        if !out.contains(&name) {
            out.push(name);
        }
    }
    Ok(out)
}

pub(super) fn active_toolsets_from_env() -> Vec<String> {
    std::env::var("MCP_TOOLSETS")
        .ok()
        .and_then(|v| parse_toolsets_csv(&v).ok())
        .unwrap_or_default()
}

pub(super) fn compact_schemas_enabled() -> bool {
    std::env::var("MCP_COMPACT_SCHEMAS")
        .ok()
        .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
}

pub(super) fn tool_matches_toolset(name: &str, toolset: &str) -> bool {
    match toolset {
        "all" => true,
        "core" => matches!(
            name,
            "discord_health"
                | "discord_me"
                | "discord_guilds"
                | "discord_dms"
                | "discord_channels"
                | "discord_messages"
                | "discord_send"
                | "discord_edit"
                | "discord_delete"
                | "discord_react"
                | "discord_upload"
                | "discord_search"
                | "discord_current_place"
                | "discord_events"
                | "discord_mentions"
                | "discord_scan_guilds"
                | "phoenix_search_channel_messages"
                | "phoenix_host_info"
        ),
        "messages" => {
            name.contains("message")
                || name.contains("reaction")
                || name.contains("pin")
                || name.contains("search")
                || name.contains("typing")
                || matches!(
                    name,
                    "discord_send"
                        | "discord_edit"
                        | "discord_delete"
                        | "discord_react"
                        | "discord_upload"
                        | "discord_forward"
                        | "discord_mentions"
                        | "discord_scan_guilds"
                )
        }
        "guilds" => {
            name.contains("guild")
                || name.contains("channel")
                || name.contains("role")
                || name.contains("invite")
                || name.contains("template")
                || name.contains("widget")
                || name.contains("welcome")
                || name.contains("onboarding")
                || name.contains("integration")
                || name.contains("discovery")
                || matches!(
                    name,
                    "discord_guilds" | "discord_channels" | "discord_roles"
                )
        }
        "moderation" => {
            name.contains("ban")
                || name.contains("kick")
                || name.contains("timeout")
                || name.contains("prune")
                || name.contains("automod")
                || name.contains("audit")
                || name.contains("incident")
                || name.contains("mfa")
                || name.contains("member")
        }
        "threads" => {
            name.contains("thread")
                || name.contains("forum")
                || name.contains("poll")
                || name.contains("scheduled_event")
        }
        "voice" => {
            name.contains("voice")
                || name.contains("stage")
                || name.contains("call")
                || name.contains("soundboard")
                || name.contains("share_")
                || name.contains("stream")
        }
        "social" => {
            name.contains("friend")
                || name.contains("relationship")
                || name.contains("ignore")
                || name.contains("note")
                || name.contains("profile")
                || name.contains("affinity")
                || name.contains("affinities")
                || name.contains("quest")
                || name.contains("saved_message")
                || name.contains("save_message")
                || name.contains("notification")
                || name.contains("ack")
                || name.contains("dm")
                || name.contains("boost")
                || name.contains("connection")
                || name.contains("clan")
                || name.contains("primary_guild")
        }
        "ai" => name.contains("_ai_") || name == "discord_message_note",
        "media" => name.starts_with("media_"),
        "phoenix_ui" => {
            name.starts_with("phoenix_")
                && (name.contains("theme")
                    || name.contains("css")
                    || name.contains("font")
                    || name.contains("face")
                    || name.contains("tweak")
                    || name.contains("hide_ui")
                    || name.contains("lens")
                    || name.contains("dm_list")
                    || name.contains("folder_icon")
                    || name.contains("notify")
                    || name.contains("choose")
                    || name.contains("dialog")
                    || name.contains("clipboard")
                    || name.contains("composer")
                    || name.contains("gesture")
                    || name.contains("keys_held")
                    || name.contains("sound")
                    || name.contains("restart")
                    || name.contains("timestamp")
                    || name.contains("completion"))
                || matches!(
                    name,
                    "discord_ui_toast" | "discord_current_place" | "discord_sql"
                )
        }
        "webhooks" => name.contains("webhook"),
        "expressions" => {
            name.contains("emoji")
                || name.contains("sticker")
                || name.contains("gif")
                || name.contains("soundboard")
        }
        _ => false,
    }
}

pub(super) fn compact_tool_schema(tool: &Value) -> Value {
    let mut cloned = tool.clone();
    if let Some(props) = cloned
        .get_mut("inputSchema")
        .and_then(|s| s.get_mut("properties"))
        .and_then(Value::as_object_mut)
    {
        for prop in props.values_mut() {
            if let Some(obj) = prop.as_object_mut() {
                obj.remove("description");
            }
        }
    }
    cloned
}
