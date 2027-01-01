use reqwest::Method;
use serde_json::{json, Value};

use super::super::validation::{
    opt_snowflake, opt_str_max, phoenix_compat_webhook_path, phoenix_webhook_msg_path, req_code,
    req_confirm, req_emoji, req_nonempty, req_object, req_snowflake, req_snowflake_list,
    req_user_or_me, req_webhook_token,
};
use super::super::PhoenixDispatch;

pub(super) fn dispatch_rest_parity(
    name: &str,
    args: &Value,
) -> Option<Result<PhoenixDispatch, String>> {
    let res = match name {
        "phoenix_list_reactions" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let mid = req_snowflake(args, "message_id")?;
            let emoji = req_emoji(args)?;
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(25)
                .clamp(1, 100);
            let mut path =
                format!("/channels/{cid}/messages/{mid}/reactions/{emoji}?limit={limit}");
            if let Some(after) = opt_snowflake(args, "after")? {
                path.push_str(&format!("&after={after}"));
            }
            if let Some(kind) = args.get("type").filter(|v| !v.is_null()) {
                let kind = kind
                    .as_u64()
                    .filter(|v| *v <= 1)
                    .ok_or("type must be 0 (normal) or 1 (burst)")?;
                path.push_str(&format!("&type={kind}"));
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path,
                body: None,
            })
        })(),
        "phoenix_delete_own_reaction" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let mid = req_snowflake(args, "message_id")?;
            let emoji = req_emoji(args)?;
            let suffix = match args.get("type").filter(|v| !v.is_null()) {
                Some(v) => {
                    let kind = v
                        .as_u64()
                        .filter(|k| *k <= 1)
                        .ok_or("type must be 0 (normal) or 1 (burst)")?;
                    format!("?type={kind}")
                }
                None => String::new(),
            };
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/channels/{cid}/messages/{mid}/reactions/{emoji}/@me{suffix}"),
                body: None,
            })
        })(),
        "phoenix_pin_message" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let mid = req_snowflake(args, "message_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PUT,
                path: format!("/channels/{cid}/messages/pins/{mid}"),
                body: None,
            })
        })(),
        "phoenix_unpin_message" => (|| {
            if args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("This operation requires confirm=true".into());
            }
            let cid = req_snowflake(args, "channel_id")?;
            let mid = req_snowflake(args, "message_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/channels/{cid}/messages/pins/{mid}"),
                body: None,
            })
        })(),
        "phoenix_get_channel" => {
            req_snowflake(args, "channel_id").map(|cid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/channels/{cid}"),
                body: None,
            })
        }
        "phoenix_get_guild" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let suffix = if args.get("with_counts").and_then(Value::as_bool) == Some(true) {
                "?with_counts=true"
            } else {
                ""
            };
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}{suffix}"),
                body: None,
            })
        })(),
        "phoenix_list_guild_webhooks" => {
            req_snowflake(args, "guild_id").map(|gid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/webhooks"),
                body: None,
            })
        }
        "phoenix_list_scheduled_events" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let suffix = match args.get("with_user_count").and_then(Value::as_bool) {
                Some(flag) => format!("?with_user_count={flag}"),
                None => String::new(),
            };
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/scheduled-events{suffix}"),
                body: None,
            })
        })(),
        "phoenix_list_active_threads" => {
            req_snowflake(args, "guild_id").map(|gid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/threads/active"),
                body: None,
            })
        }
        // ── 14 Additional Native Sunbird Client Tools ─────────────────────────
        "phoenix_search_guild_members" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let q = req_nonempty(args, "query", 100)?;
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(25)
                .clamp(1, 1000);
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/guilds/{gid}/members-search"),
                body: Some(json!({
                    "and_query": { "usernames": { "or_query": [q] } },
                    "limit": limit
                })),
            })
        })(),
        "phoenix_list_bans" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(1000)
                .clamp(1, 1000);
            let mut path = format!("/guilds/{gid}/bans?limit={limit}");
            for key in ["before", "after"] {
                if let Some(id) = opt_snowflake(args, key)? {
                    path.push_str(&format!("&{key}={id}"));
                }
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path,
                body: None,
            })
        })(),
        "phoenix_list_automod_rules" => {
            req_snowflake(args, "guild_id").map(|gid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/auto-moderation/rules"),
                body: None,
            })
        }
        "phoenix_list_guild_emojis" => {
            req_snowflake(args, "guild_id").map(|gid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/emojis"),
                body: None,
            })
        }
        "phoenix_list_guild_soundboard_sounds" => {
            req_snowflake(args, "guild_id").map(|gid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/soundboard-sounds"),
                body: None,
            })
        }
        "phoenix_get_guild_vanity_url" => {
            req_snowflake(args, "guild_id").map(|gid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/vanity-url"),
                body: None,
            })
        }
        "phoenix_get_welcome_screen" => {
            req_snowflake(args, "guild_id").map(|gid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/welcome-screen"),
                body: None,
            })
        }
        "phoenix_get_widget" => req_snowflake(args, "guild_id").map(|gid| PhoenixDispatch::Rest {
            method: Method::GET,
            path: format!("/guilds/{gid}/widget.json"),
            body: None,
        }),
        "phoenix_get_scheduled_event_users" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let eid = req_snowflake(args, "event_id")?;
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(100)
                .clamp(1, 100);
            let mut path = format!("/guilds/{gid}/scheduled-events/{eid}/users?limit={limit}");
            if let Some(flag) = args.get("with_member").and_then(Value::as_bool) {
                path.push_str(&format!("&with_member={flag}"));
            }
            for key in ["before", "after"] {
                if let Some(id) = opt_snowflake(args, key)? {
                    path.push_str(&format!("&{key}={id}"));
                }
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path,
                body: None,
            })
        })(),
        "phoenix_list_audit_logs" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let mut query = Vec::new();
            for key in ["user_id", "before", "after"] {
                if let Some(id) = opt_snowflake(args, key)? {
                    query.push(format!("{key}={id}"));
                }
            }
            if let Some(action_type) = args.get("action_type").and_then(Value::as_u64) {
                query.push(format!("action_type={action_type}"));
            }
            if let Some(limit) = args.get("limit").and_then(Value::as_u64) {
                query.push(format!("limit={}", limit.clamp(1, 100)));
            }
            let suffix = if query.is_empty() {
                String::new()
            } else {
                format!("?{}", query.join("&"))
            };
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/audit-logs{suffix}"),
                body: None,
            })
        })(),
        "phoenix_follow_announcement_channel" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let target = req_snowflake(args, "webhook_channel_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/channels/{cid}/followers"),
                body: Some(json!({"webhook_channel_id": target})),
            })
        })(),
        "phoenix_delete_all_reactions" => (|| {
            if args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("This operation requires confirm=true".into());
            }
            let cid = req_snowflake(args, "channel_id")?;
            let mid = req_snowflake(args, "message_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/channels/{cid}/messages/{mid}/reactions"),
                body: None,
            })
        })(),
        "phoenix_send_soundboard_sound" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let sid = req_snowflake(args, "sound_id")?;
            let mut body = json!({"sound_id": sid});
            if let Some(sgid) = opt_snowflake(args, "source_guild_id")? {
                body["source_guild_id"] = json!(sgid);
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/channels/{cid}/send-soundboard-sound"),
                body: Some(body),
            })
        })(),
        // ── 10 Final Native Sunbird ABI Client Tools ──────────────────────────
        "phoenix_dismiss_mention" => {
            req_snowflake(args, "message_id").map(|mid| PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/users/@me/mentions/{mid}"),
                body: None,
            })
        }
        "phoenix_modify_own_guild_member" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let patch = args
                .get("patch")
                .filter(|v| v.is_object())
                .cloned()
                .ok_or("patch must be a JSON object")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/guilds/{gid}/members/@me"),
                body: Some(patch),
            })
        })(),
        "phoenix_leave_guild" => (|| {
            if args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("Leaving a guild requires confirm=true".into());
            }
            let gid = req_snowflake(args, "guild_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/users/@me/guilds/{gid}"),
                body: None,
            })
        })(),
        // ── 5 DM, Group DM, DM Search & Call Ringing Tools ────────────────────
        "phoenix_search_channel_messages" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let q = crate::platform::pct_encode(req_nonempty(args, "content", 512)?);
            let mut query = format!("content={q}");
            for key in ["author_id", "mentions", "min_id", "max_id"] {
                if let Some(id) = opt_snowflake(args, key)? {
                    query.push_str(&format!("&{key}={id}"));
                }
            }
            if let Some(has) = args.get("has").and_then(Value::as_str) {
                if matches!(
                    has,
                    "link"
                        | "embed"
                        | "file"
                        | "video"
                        | "image"
                        | "sound"
                        | "sticker"
                        | "poll"
                        | "forward"
                ) {
                    query.push_str(&format!("&has={has}"));
                }
            }
            for key in ["pinned", "include_nsfw"] {
                if let Some(flag) = args.get(key).and_then(Value::as_bool) {
                    query.push_str(&format!("&{key}={flag}"));
                }
            }
            if let Some(sort_by) = args.get("sort_by").and_then(Value::as_str) {
                if matches!(sort_by, "timestamp" | "relevance") {
                    query.push_str(&format!("&sort_by={sort_by}"));
                }
            }
            if let Some(sort_order) = args.get("sort_order").and_then(Value::as_str) {
                if matches!(sort_order, "desc" | "asc") {
                    query.push_str(&format!("&sort_order={sort_order}"));
                }
            }
            if let Some(limit) = args.get("limit").and_then(Value::as_u64) {
                query.push_str(&format!("&limit={}", limit.clamp(1, 25)));
            }
            if let Some(off) = args.get("offset").and_then(Value::as_u64) {
                query.push_str(&format!("&offset={}", off.min(9975)));
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/channels/{cid}/messages/search?{query}"),
                body: None,
            })
        })(),
        "phoenix_get_member" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let uid = req_snowflake(args, "user_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/members/{uid}"),
                body: None,
            })
        })(),
        "phoenix_create_guild_channel" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let name = req_nonempty(args, "name", 100)?;
            let mut body = json!({"name": name});
            for k in ["type", "topic"] {
                if let Some(v) = args.get(k).filter(|v| !v.is_null()) {
                    body[k] = v.clone();
                }
            }
            if let Some(pid) = opt_snowflake(args, "parent_id")? {
                body["parent_id"] = json!(pid);
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/guilds/{gid}/channels"),
                body: Some(body),
            })
        })(),
        "phoenix_edit_channel" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let patch = args
                .get("patch")
                .filter(|v| v.is_object())
                .cloned()
                .ok_or("patch must be a JSON object")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/channels/{cid}"),
                body: Some(patch),
            })
        })(),
        "phoenix_delete_channel" => (|| {
            if args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("Deleting a channel requires confirm=true".into());
            }
            let cid = req_snowflake(args, "channel_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/channels/{cid}"),
                body: None,
            })
        })(),
        "phoenix_create_thread" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let name = req_nonempty(args, "name", 100)?;
            let mut body = json!({"name": name});
            for k in [
                "auto_archive_duration",
                "type",
                "invitable",
                "rate_limit_per_user",
                "message",
            ] {
                if let Some(v) = args.get(k).filter(|v| !v.is_null()) {
                    body[k] = v.clone();
                }
            }
            if let Some(tags) = args.get("applied_tags").filter(|v| !v.is_null()) {
                let list = tags
                    .as_array()
                    .ok_or("applied_tags must be an array of tag snowflakes")?;
                if !list
                    .iter()
                    .all(|id| id.as_str().is_some_and(crate::platform::is_snowflake))
                {
                    return Err("applied_tags must contain Discord snowflakes".into());
                }
                body["applied_tags"] = tags.clone();
            }
            let path = if let Some(mid) = opt_snowflake(args, "message_id")? {
                format!("/channels/{cid}/messages/{mid}/threads")
            } else {
                format!("/channels/{cid}/threads")
            };
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path,
                body: Some(body),
            })
        })(),
        "phoenix_list_channel_webhooks" => {
            req_snowflake(args, "channel_id").map(|cid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/channels/{cid}/webhooks"),
                body: None,
            })
        }
        "phoenix_create_webhook" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let name = req_nonempty(args, "name", 80)?;
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/channels/{cid}/webhooks"),
                body: Some(json!({"name": name})),
            })
        })(),
        "phoenix_delete_webhook" => (|| {
            if args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("Deleting a webhook requires confirm=true".into());
            }
            let wid = req_snowflake(args, "webhook_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/webhooks/{wid}"),
                body: None,
            })
        })(),
        "phoenix_create_role" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let name = req_nonempty(args, "name", 100)?;
            let mut body = json!({"name": name});
            for k in ["color", "hoist", "mentionable", "permissions"] {
                if let Some(v) = args.get(k) {
                    body[k] = v.clone();
                }
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/guilds/{gid}/roles"),
                body: Some(body),
            })
        })(),
        "phoenix_edit_role" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let rid = req_snowflake(args, "role_id")?;
            let patch = args
                .get("patch")
                .filter(|v| v.is_object())
                .cloned()
                .ok_or("patch must be a JSON object")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/guilds/{gid}/roles/{rid}"),
                body: Some(patch),
            })
        })(),
        "phoenix_delete_role" => (|| {
            if args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("Deleting a role requires confirm=true".into());
            }
            let gid = req_snowflake(args, "guild_id")?;
            let rid = req_snowflake(args, "role_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/guilds/{gid}/roles/{rid}"),
                body: None,
            })
        })(),
        "phoenix_kick_member" => (|| {
            if args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("Kicking a member requires confirm=true".into());
            }
            let gid = req_snowflake(args, "guild_id")?;
            let uid = req_snowflake(args, "user_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/guilds/{gid}/members/{uid}"),
                body: None,
            })
        })(),
        "phoenix_ban_member" => (|| {
            if args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("Banning a member requires confirm=true".into());
            }
            let gid = req_snowflake(args, "guild_id")?;
            let uid = req_snowflake(args, "user_id")?;
            let mut body = json!({});
            if let Some(secs) = args.get("delete_message_seconds").and_then(Value::as_u64) {
                body["delete_message_seconds"] = json!(secs.min(604_800));
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::PUT,
                path: format!("/guilds/{gid}/bans/{uid}"),
                body: Some(body),
            })
        })(),
        "phoenix_unban_member" => (|| {
            if args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("Unbanning a member requires confirm=true".into());
            }
            let gid = req_snowflake(args, "guild_id")?;
            let uid = req_snowflake(args, "user_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/guilds/{gid}/bans/{uid}"),
                body: None,
            })
        })(),
        "phoenix_bulk_delete_messages" => (|| {
            if args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("Bulk deleting messages requires confirm=true".into());
            }
            let cid = req_snowflake(args, "channel_id")?;
            let msgs = args
                .get("messages")
                .and_then(Value::as_array)
                .filter(|a| (2..=100).contains(&a.len()))
                .ok_or("messages must be an array of 2 to 100 snowflakes")?;
            let mut ids = Vec::with_capacity(msgs.len());
            for item in msgs {
                let s = item
                    .as_str()
                    .filter(|v| crate::platform::is_snowflake(v))
                    .ok_or("messages must contain Discord snowflakes")?;
                ids.push(s.to_owned());
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/channels/{cid}/messages/bulk-delete"),
                body: Some(json!({"messages": ids})),
            })
        })(),
        "phoenix_delete_emoji_reactions" => (|| {
            if args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("This operation requires confirm=true".into());
            }
            let cid = req_snowflake(args, "channel_id")?;
            let mid = req_snowflake(args, "message_id")?;
            let enc = req_emoji(args)?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/channels/{cid}/messages/{mid}/reactions/{enc}"),
                body: None,
            })
        })(),
        "phoenix_list_default_soundboard_sounds" => Ok(PhoenixDispatch::Rest {
            method: Method::GET,
            path: "/soundboard-default-sounds".into(),
            body: None,
        }),
        "phoenix_list_voice_regions" => Ok(PhoenixDispatch::Rest {
            method: Method::GET,
            path: "/voice/regions".into(),
            body: None,
        }),
        "phoenix_get_stage_instance" => {
            req_snowflake(args, "channel_id").map(|cid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/stage-instances/{cid}"),
                body: None,
            })
        }
        "phoenix_list_guild_templates" => {
            req_snowflake(args, "guild_id").map(|gid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/templates"),
                body: None,
            })
        }
        "phoenix_list_integrations" => {
            req_snowflake(args, "guild_id").map(|gid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/integrations"),
                body: None,
            })
        }
        "phoenix_get_guild_prune_count" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let days = args
                .get("days")
                .and_then(Value::as_u64)
                .unwrap_or(7)
                .clamp(1, 30);
            let mut path = format!("/guilds/{gid}/prune?days={days}");
            if args.get("include_roles").is_some() {
                let ids = req_snowflake_list(args, "include_roles", 1, 100)?;
                let joined: Vec<&str> = ids.iter().filter_map(Value::as_str).collect();
                path.push_str(&format!("&include_roles={}", joined.join(",")));
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path,
                body: None,
            })
        })(),
        "phoenix_create_scheduled_event" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let payload = args
                .get("payload")
                .filter(|v| v.is_object())
                .cloned()
                .ok_or("payload must be a JSON object")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/guilds/{gid}/scheduled-events"),
                body: Some(payload),
            })
        })(),
        "phoenix_delete_scheduled_event" => (|| {
            if args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("Deleting a scheduled event requires confirm=true".into());
            }
            let gid = req_snowflake(args, "guild_id")?;
            let eid = req_snowflake(args, "event_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/guilds/{gid}/scheduled-events/{eid}"),
                body: None,
            })
        })(),
        "phoenix_create_automod_rule" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let payload = args
                .get("payload")
                .filter(|v| v.is_object())
                .cloned()
                .ok_or("payload must be a JSON object")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/guilds/{gid}/auto-moderation/rules"),
                body: Some(payload),
            })
        })(),
        "phoenix_delete_automod_rule" => (|| {
            req_confirm(args, "Deleting an AutoMod rule requires confirm=true")?;
            let gid = req_snowflake(args, "guild_id")?;
            let rid = req_snowflake(args, "rule_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/guilds/{gid}/auto-moderation/rules/{rid}"),
                body: None,
            })
        })(),
        // 3 Native Sunbird Interactive & Local Settings Tools
        "phoenix_modify_guild" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/guilds/{gid}"),
                body: Some(req_object(args, "patch")?),
            })
        })(),
        "phoenix_get_widget_settings" => {
            req_snowflake(args, "guild_id").map(|gid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/widget"),
                body: None,
            })
        }
        "phoenix_edit_widget" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/guilds/{gid}/widget"),
                body: Some(req_object(args, "patch")?),
            })
        })(),
        "phoenix_edit_welcome_screen" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/guilds/{gid}/welcome-screen"),
                body: Some(req_object(args, "patch")?),
            })
        })(),
        "phoenix_modify_guild_incident_actions" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PUT,
                path: format!("/guilds/{gid}/incident-actions"),
                body: Some(req_object(args, "patch")?),
            })
        })(),
        "phoenix_delete_integration" => (|| {
            req_confirm(args, "Deleting an integration requires confirm=true")?;
            let gid = req_snowflake(args, "guild_id")?;
            let iid = req_snowflake(args, "integration_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/guilds/{gid}/integrations/{iid}"),
                body: None,
            })
        })(),
        "phoenix_prune_guild" => (|| {
            req_confirm(args, "Pruning guild members requires confirm=true")?;
            let gid = req_snowflake(args, "guild_id")?;
            let mut body = json!({
                "days": args.get("days").and_then(Value::as_u64).unwrap_or(7).clamp(1, 30),
                "compute_prune_count": args.get("compute_prune_count").and_then(Value::as_bool).unwrap_or(true),
            });
            if args.get("include_roles").is_some() {
                body["include_roles"] =
                    Value::Array(req_snowflake_list(args, "include_roles", 1, 100)?);
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/guilds/{gid}/prune"),
                body: Some(body),
            })
        })(),
        "phoenix_bulk_ban_members" => (|| {
            req_confirm(args, "Bulk banning members requires confirm=true")?;
            let gid = req_snowflake(args, "guild_id")?;
            let user_ids = req_snowflake_list(args, "user_ids", 1, 200)?;
            let secs = args
                .get("delete_message_seconds")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .min(604_800);
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/guilds/{gid}/bulk-ban"),
                body: Some(json!({"user_ids": user_ids, "delete_message_seconds": secs})),
            })
        })(),
        "phoenix_list_guild_voice_regions" => {
            req_snowflake(args, "guild_id").map(|gid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/regions"),
                body: None,
            })
        }
        "phoenix_get_guild_role_member_counts" => {
            req_snowflake(args, "guild_id").map(|gid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/roles/member-counts"),
                body: None,
            })
        }
        "phoenix_modify_channel_positions" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let positions = args
                .get("positions")
                .and_then(Value::as_array)
                .filter(|a| !a.is_empty() && a.iter().all(Value::is_object))
                .cloned()
                .ok_or("positions must be a non-empty array of JSON objects")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/guilds/{gid}/channels"),
                body: Some(Value::Array(positions)),
            })
        })(),
        "phoenix_edit_channel_permission" => (|| {
            req_confirm(args, "Editing channel permissions requires confirm=true")?;
            let cid = req_snowflake(args, "channel_id")?;
            let oid = req_snowflake(args, "overwrite_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PUT,
                path: format!("/channels/{cid}/permissions/{oid}"),
                body: Some(req_object(args, "patch")?),
            })
        })(),
        "phoenix_delete_channel_permission" => (|| {
            req_confirm(args, "Deleting channel permissions requires confirm=true")?;
            let cid = req_snowflake(args, "channel_id")?;
            let oid = req_snowflake(args, "overwrite_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/channels/{cid}/permissions/{oid}"),
                body: None,
            })
        })(),
        "phoenix_modify_role_positions" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let positions = args
                .get("positions")
                .and_then(Value::as_array)
                .filter(|a| !a.is_empty() && a.iter().all(Value::is_object))
                .cloned()
                .ok_or("positions must be a non-empty array of JSON objects")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/guilds/{gid}/roles"),
                body: Some(Value::Array(positions)),
            })
        })(),
        "phoenix_list_members" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(100)
                .clamp(1, 1000);
            let after = if args.get("after").and_then(Value::as_str) == Some("0") {
                "0"
            } else {
                opt_snowflake(args, "after")?.unwrap_or("0")
            };
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/members?limit={limit}&after={after}"),
                body: None,
            })
        })(),
        "phoenix_list_joined_private_archived_threads" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(50)
                .clamp(1, 100);
            let mut path =
                format!("/channels/{cid}/users/@me/threads/archived/private?limit={limit}");
            if let Some(before) = opt_snowflake(args, "before")? {
                path.push_str(&format!("&before={before}"));
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path,
                body: None,
            })
        })(),
        "phoenix_edit_automod_rule" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let rid = req_snowflake(args, "rule_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/guilds/{gid}/auto-moderation/rules/{rid}"),
                body: Some(req_object(args, "patch")?),
            })
        })(),
        "phoenix_edit_scheduled_event" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let eid = req_snowflake(args, "event_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/guilds/{gid}/scheduled-events/{eid}"),
                body: Some(req_object(args, "patch")?),
            })
        })(),
        "phoenix_create_stage_instance" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let topic = req_nonempty(args, "topic", 120)?;
            let mut body = json!({"channel_id": cid, "topic": topic});
            if let Some(privacy) = args.get("privacy_level").and_then(Value::as_u64) {
                body["privacy_level"] = json!(privacy);
            }
            if let Some(notify) = args.get("send_start_notification").and_then(Value::as_bool) {
                body["send_start_notification"] = json!(notify);
            }
            if let Some(eid) = opt_snowflake(args, "guild_scheduled_event_id")? {
                body["guild_scheduled_event_id"] = json!(eid);
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: "/stage-instances".into(),
                body: Some(body),
            })
        })(),
        "phoenix_edit_stage_instance" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/stage-instances/{cid}"),
                body: Some(req_object(args, "patch")?),
            })
        })(),
        "phoenix_delete_stage_instance" => (|| {
            req_confirm(args, "Ending a Stage instance requires confirm=true")?;
            let cid = req_snowflake(args, "channel_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/stage-instances/{cid}"),
                body: None,
            })
        })(),
        "phoenix_edit_voice_state" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let uid = req_user_or_me(args, "user_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/guilds/{gid}/voice-states/{uid}"),
                body: Some(req_object(args, "patch")?),
            })
        })(),
        "phoenix_get_guild_template" => req_code(args, "code").map(|code| PhoenixDispatch::Rest {
            method: Method::GET,
            path: format!("/guilds/templates/{code}"),
            body: None,
        }),
        "phoenix_create_guild_template" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let name = req_nonempty(args, "name", 100)?;
            let mut body = json!({"name": name});
            if let Some(desc) = opt_str_max(args, "description", 120)? {
                body["description"] = json!(desc);
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/guilds/{gid}/templates"),
                body: Some(body),
            })
        })(),
        "phoenix_edit_guild_template" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let code = req_code(args, "code")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/guilds/{gid}/templates/{code}"),
                body: Some(req_object(args, "patch")?),
            })
        })(),
        "phoenix_sync_guild_template" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let code = req_code(args, "code")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PUT,
                path: format!("/guilds/{gid}/templates/{code}"),
                body: None,
            })
        })(),
        "phoenix_delete_guild_template" => (|| {
            req_confirm(args, "Deleting a guild template requires confirm=true")?;
            let gid = req_snowflake(args, "guild_id")?;
            let code = req_code(args, "code")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/guilds/{gid}/templates/{code}"),
                body: None,
            })
        })(),
        "phoenix_get_webhook" => {
            req_snowflake(args, "webhook_id").map(|wid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/webhooks/{wid}"),
                body: None,
            })
        }
        "phoenix_edit_webhook" => (|| {
            let wid = req_snowflake(args, "webhook_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/webhooks/{wid}"),
                body: Some(req_object(args, "patch")?),
            })
        })(),
        "phoenix_get_guild_soundboard_sound" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let sid = req_snowflake(args, "sound_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/soundboard-sounds/{sid}"),
                body: None,
            })
        })(),
        "phoenix_create_guild_soundboard_sound" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let name = req_nonempty(args, "name", 32)?;
            if name.chars().count() < 2 {
                return Err("name must be 2 to 32 characters".into());
            }
            let sound = req_nonempty(args, "sound", 750_000)?;
            if !sound.starts_with("data:audio/ogg;base64,")
                && !sound.starts_with("data:audio/mpeg;base64,")
            {
                return Err("sound must be a data:audio/ogg or data:audio/mpeg base64 URI".into());
            }
            let mut body = json!({"name": name, "sound": sound});
            if let Some(vol) = args.get("volume").and_then(Value::as_f64) {
                body["volume"] = json!(vol.clamp(0.0, 1.0));
            }
            if let Some(eid) = opt_snowflake(args, "emoji_id")? {
                body["emoji_id"] = json!(eid);
            }
            if let Some(ename) = opt_str_max(args, "emoji_name", 64)? {
                body["emoji_name"] = json!(ename);
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/guilds/{gid}/soundboard-sounds"),
                body: Some(body),
            })
        })(),
        "phoenix_edit_guild_soundboard_sound" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let sid = req_snowflake(args, "sound_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/guilds/{gid}/soundboard-sounds/{sid}"),
                body: Some(req_object(args, "patch")?),
            })
        })(),
        "phoenix_delete_guild_soundboard_sound" => (|| {
            req_confirm(args, "Deleting a soundboard sound requires confirm=true")?;
            let gid = req_snowflake(args, "guild_id")?;
            let sid = req_snowflake(args, "sound_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/guilds/{gid}/soundboard-sounds/{sid}"),
                body: None,
            })
        })(),
        "phoenix_get_sticker" => {
            req_snowflake(args, "sticker_id").map(|sid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/stickers/{sid}"),
                body: None,
            })
        }
        "phoenix_save_message" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let mid = req_snowflake(args, "message_id")?;
            let mut body = json!({});
            if let Some(due_at) = opt_str_max(args, "due_at", 64)? {
                body["due_at"] = json!(due_at);
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::PUT,
                path: format!("/users/@me/saved-messages/{cid}/{mid}"),
                body: Some(body),
            })
        })(),
        "phoenix_unsave_message" => (|| {
            req_confirm(args, "Removing a saved message requires confirm=true")?;
            let cid = req_snowflake(args, "channel_id")?;
            let mid = req_snowflake(args, "message_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/users/@me/saved-messages/{cid}/{mid}"),
                body: None,
            })
        })(),
        "phoenix_set_channel_voice_status" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let status = opt_str_max(args, "status", 500)?.unwrap_or("");
            Ok(PhoenixDispatch::Rest {
                method: Method::PUT,
                path: format!("/channels/{cid}/voice-status"),
                body: Some(json!({"status": status})),
            })
        })(),
        "phoenix_timeout_member" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let uid = req_snowflake(args, "user_id")?;
            let until = match args.get("communication_disabled_until") {
                None | Some(Value::Null) => Value::Null,
                Some(Value::String(s)) if !s.trim().is_empty() && s.len() <= 64 => json!(s.trim()),
                _ => {
                    return Err(
                        "communication_disabled_until must be an ISO-8601 timestamp or null".into(),
                    );
                }
            };
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/guilds/{gid}/members/{uid}"),
                body: Some(json!({"communication_disabled_until": until})),
            })
        })(),
        "phoenix_get_gateway" => Ok(PhoenixDispatch::Rest {
            method: Method::GET,
            path: "/gateway".into(),
            body: None,
        }),
        "phoenix_execute_webhook" => (|| {
            let wid = req_snowflake(args, "webhook_id")?;
            let tok = req_webhook_token(args, "token")?;
            let mut query = vec![format!(
                "wait={}",
                args.get("wait").and_then(Value::as_bool).unwrap_or(false)
            )];
            if let Some(tid) = opt_snowflake(args, "thread_id")? {
                query.push(format!("thread_id={tid}"));
            }
            if let Some(wc) = args.get("with_components").and_then(Value::as_bool) {
                query.push(format!("with_components={wc}"));
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/webhooks/{wid}/{tok}?{}", query.join("&")),
                body: Some(webhook_execute_body(args)?),
            })
        })(),
        "phoenix_execute_github_webhook" => (|| {
            let path = phoenix_compat_webhook_path(args, "github")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path,
                body: Some(req_object(args, "payload")?),
            })
        })(),
        "phoenix_get_webhook_with_token" => (|| {
            let wid = req_snowflake(args, "webhook_id")?;
            let tok = req_webhook_token(args, "webhook_token")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/webhooks/{wid}/{tok}"),
                body: None,
            })
        })(),
        "phoenix_edit_webhook_with_token" => (|| {
            let wid = req_snowflake(args, "webhook_id")?;
            let tok = req_webhook_token(args, "webhook_token")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/webhooks/{wid}/{tok}"),
                body: Some(req_object(args, "patch")?),
            })
        })(),
        "phoenix_delete_webhook_with_token" => (|| {
            req_confirm(args, "Deleting a webhook requires confirm=true")?;
            let wid = req_snowflake(args, "webhook_id")?;
            let tok = req_webhook_token(args, "webhook_token")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/webhooks/{wid}/{tok}"),
                body: None,
            })
        })(),
        "phoenix_get_webhook_message" => {
            phoenix_webhook_msg_path(args, true).map(|path| PhoenixDispatch::Rest {
                method: Method::GET,
                path,
                body: None,
            })
        }
        "phoenix_edit_webhook_message" => (|| {
            let path = phoenix_webhook_msg_path(args, true)?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path,
                body: Some(req_object(args, "patch")?),
            })
        })(),
        "phoenix_delete_webhook_message" => (|| {
            req_confirm(args, "Deleting a webhook message requires confirm=true")?;
            let path = phoenix_webhook_msg_path(args, false)?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path,
                body: None,
            })
        })(),
        // 16 Additional Discord User-Client Tools for Phoenix
        "phoenix_list_channel_messages" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(50)
                .clamp(1, 100);
            let mut query = format!("?limit={limit}");
            let mut cursors = 0usize;
            for key in ["around", "before", "after"] {
                if let Some(id) = opt_snowflake(args, key)? {
                    cursors += 1;
                    query.push_str(&format!("&{key}={id}"));
                }
            }
            if cursors > 1 {
                return Err("around, before, and after are mutually exclusive".into());
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/channels/{cid}/messages{query}"),
                body: None,
            })
        })(),
        "phoenix_get_own_guild_member" => {
            req_snowflake(args, "guild_id").map(|gid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/users/@me/guilds/{gid}/member"),
                body: None,
            })
        }
        _ => return None,
    };
    Some(res)
}

fn webhook_execute_body(args: &Value) -> Result<Value, String> {
    let mut body = json!({});
    if let Some(content) = args.get("content").filter(|v| !v.is_null()) {
        let content = content
            .as_str()
            .filter(|value| value.chars().count() <= 2000)
            .ok_or("content must be a string of up to 2000 characters")?;
        body["content"] = json!(content);
    }
    if let Some(embeds) = args.get("embeds").filter(|v| !v.is_null()) {
        let embeds = embeds
            .as_array()
            .filter(|embeds| {
                (1..=10).contains(&embeds.len()) && embeds.iter().all(Value::is_object)
            })
            .ok_or("embeds must contain 1 to 10 objects")?;
        body["embeds"] = json!(embeds);
    }
    if let Some(components) = args.get("components").filter(|v| !v.is_null()) {
        let list = components
            .as_array()
            .filter(|items| !items.is_empty() && items.iter().all(Value::is_object))
            .ok_or("components must be a non-empty array of objects")?;
        body["components"] = json!(list);
    }
    if let Some(poll) = args.get("poll").filter(|v| !v.is_null()) {
        if !poll.is_object() {
            return Err("poll must be an object".into());
        }
        body["poll"] = poll.clone();
    }
    if body["content"]
        .as_str()
        .is_none_or(|value| value.trim().is_empty())
        && body.get("embeds").is_none()
        && body.get("components").is_none()
        && body.get("poll").is_none()
    {
        return Err("Supply non-empty content, embeds, components, or poll".into());
    }
    for key in ["username", "avatar_url", "thread_name"] {
        if let Some(value) = args.get(key).filter(|v| !v.is_null()) {
            let text = value
                .as_str()
                .ok_or_else(|| format!("{key} must be a string"))?;
            body[key] = json!(text);
        }
    }
    if let Some(tts) = args.get("tts").filter(|v| !v.is_null()) {
        let tts = tts.as_bool().ok_or("tts must be a boolean")?;
        body["tts"] = json!(tts);
    }
    if let Some(flags) = args.get("flags").filter(|v| !v.is_null()) {
        let flags = flags
            .as_u64()
            .ok_or("flags must be a non-negative integer")?;
        body["flags"] = json!(flags);
    }
    if let Some(allowed) = args.get("allowed_mentions").filter(|v| !v.is_null()) {
        if !allowed.is_object() {
            return Err("allowed_mentions must be an object".into());
        }
        body["allowed_mentions"] = allowed.clone();
    }
    if let Some(tags) = args.get("applied_tags").filter(|v| !v.is_null()) {
        let list = tags
            .as_array()
            .ok_or("applied_tags must be an array of tag snowflakes")?;
        if !list
            .iter()
            .all(|id| id.as_str().is_some_and(crate::platform::is_snowflake))
        {
            return Err("applied_tags must contain Discord snowflakes".into());
        }
        body["applied_tags"] = tags.clone();
    }
    Ok(body)
}
