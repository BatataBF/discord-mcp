use reqwest::Method;
use serde_json::{json, Value};

use super::super::validation::{
    opt_snowflake, phoenix_compat_webhook_path, req_code, req_confirm, req_emoji, req_nonempty,
    req_object, req_snowflake, req_snowflake_list,
};
use super::super::PhoenixDispatch;

pub(super) fn dispatch_user_client(
    name: &str,
    args: &Value,
) -> Option<Result<PhoenixDispatch, String>> {
    let res = match name {
        "phoenix_delete_user_reaction" => (|| {
            if args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("This operation requires confirm=true".into());
            }
            let cid = req_snowflake(args, "channel_id")?;
            let mid = req_snowflake(args, "message_id")?;
            let uid = req_snowflake(args, "user_id")?;
            let emoji = req_emoji(args)?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/channels/{cid}/messages/{mid}/reactions/{emoji}/{uid}"),
                body: None,
            })
        })(),
        "phoenix_create_dm" => {
            req_snowflake(args, "recipient_id").map(|uid| PhoenixDispatch::Rest {
                method: Method::POST,
                path: "/users/@me/channels".into(),
                body: Some(json!({"recipient_id": uid})),
            })
        }
        "phoenix_list_guild_invites" => {
            req_snowflake(args, "guild_id").map(|gid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/invites"),
                body: None,
            })
        }
        "phoenix_get_guild_onboarding" => {
            req_snowflake(args, "guild_id").map(|gid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/onboarding"),
                body: None,
            })
        }
        "phoenix_send_friend_request" => (|| {
            let username = req_nonempty(args, "username", 64)?;
            let discriminator = match args.get("discriminator").and_then(Value::as_u64) {
                Some(0) | None => Value::Null,
                Some(disc) => json!(disc),
            };
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: "/users/@me/relationships".into(),
                body: Some(json!({"username": username, "discriminator": discriminator})),
            })
        })(),
        "phoenix_set_relationship" => (|| {
            let uid = req_snowflake(args, "user_id")?;
            let rel_type = args
                .get("type")
                .and_then(Value::as_u64)
                .filter(|t| matches!(*t, 1 | 2))
                .ok_or("type must be 1 (friend) or 2 (block)")?;
            if rel_type == 2 && args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("Blocking a user requires confirm=true".into());
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::PUT,
                path: format!("/users/@me/relationships/{uid}"),
                body: Some(json!({"type": rel_type})),
            })
        })(),
        "phoenix_remove_relationship" => (|| {
            if args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("This operation requires confirm=true".into());
            }
            let uid = req_snowflake(args, "user_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/users/@me/relationships/{uid}"),
                body: None,
            })
        })(),
        "phoenix_get_user_note" => {
            req_snowflake(args, "user_id").map(|uid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/users/@me/notes/{uid}"),
                body: None,
            })
        }
        "phoenix_set_user_note" => (|| {
            let uid = req_snowflake(args, "user_id")?;
            let note = args
                .get("note")
                .and_then(Value::as_str)
                .filter(|n| n.chars().count() <= 256)
                .ok_or("note must be a string up to 256 characters")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PUT,
                path: format!("/users/@me/notes/{uid}"),
                body: Some(json!({"note": note})),
            })
        })(),
        "phoenix_list_connections" => Ok(PhoenixDispatch::Rest {
            method: Method::GET,
            path: "/users/@me/connections".into(),
            body: None,
        }),
        "phoenix_get_user_affinities" => Ok(PhoenixDispatch::Rest {
            method: Method::GET,
            path: "/users/@me/affinities/users".into(),
            body: None,
        }),
        "phoenix_get_guild_affinities" => Ok(PhoenixDispatch::Rest {
            method: Method::GET,
            path: "/users/@me/affinities/guilds".into(),
            body: None,
        }),
        "phoenix_list_boost_subscriptions" => Ok(PhoenixDispatch::Rest {
            method: Method::GET,
            path: "/users/@me/guilds/premium/subscriptions".into(),
            body: None,
        }),
        "phoenix_ack_message" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let mid = req_snowflake(args, "message_id")?;
            let mut body = json!({"token": Value::Null});
            if let Some(manual) = args.get("manual").and_then(Value::as_bool) {
                body["manual"] = json!(manual);
            }
            if let Some(count) = args.get("mention_count").and_then(Value::as_u64) {
                body["mention_count"] = json!(count.min(1000));
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/channels/{cid}/messages/{mid}/ack"),
                body: Some(body),
            })
        })(),
        "phoenix_update_guild_notification_settings" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let settings = args
                .get("settings")
                .filter(|v| v.is_object())
                .cloned()
                .ok_or("settings must be a JSON object")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/users/@me/guilds/{gid}/settings"),
                body: Some(settings),
            })
        })(),
        "phoenix_close_dm" => (|| {
            req_confirm(args, "This operation requires confirm=true")?;
            let cid = req_snowflake(args, "channel_id")?;
            let suffix = if args.get("silent").and_then(Value::as_bool) == Some(true) {
                "?silent=true"
            } else {
                ""
            };
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/channels/{cid}{suffix}"),
                body: None,
            })
        })(),
        "phoenix_add_group_dm_recipient" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let uid = req_snowflake(args, "user_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PUT,
                path: format!("/channels/{cid}/recipients/{uid}"),
                body: Some(json!({})),
            })
        })(),
        "phoenix_remove_group_dm_recipient" => (|| {
            if args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("This operation requires confirm=true".into());
            }
            let cid = req_snowflake(args, "channel_id")?;
            let uid = req_snowflake(args, "user_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/channels/{cid}/recipients/{uid}"),
                body: None,
            })
        })(),
        "phoenix_ring_dm_call" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let action = req_nonempty(args, "action", 16)?;
            let suffix = match action {
                "ring" => "ring",
                "stop" => "stop-ringing",
                _ => return Err("action must be ring or stop".into()),
            };
            let recipients = match args.get("recipients") {
                None | Some(Value::Null) => Value::Null,
                Some(v) => {
                    let list = v
                        .as_array()
                        .ok_or("recipients must be an array of Discord snowflakes")?;
                    if !list
                        .iter()
                        .all(|id| id.as_str().is_some_and(crate::platform::is_snowflake))
                    {
                        return Err("recipients must contain Discord snowflakes".into());
                    }
                    v.clone()
                }
            };
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/channels/{cid}/call/{suffix}"),
                body: Some(json!({"recipients": recipients})),
            })
        })(),
        // ── 29 Full Guild, Channel, Thread, Role & Moderation Parity Tools ────
        "phoenix_get_invite" => (|| {
            let code = req_nonempty(args, "code", 64)?;
            if !code
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            {
                return Err("Invalid invite code".into());
            }
            let mut qs = Vec::new();
            if let Some(v) = args.get("with_counts").and_then(Value::as_bool) {
                qs.push(format!("with_counts={v}"));
            }
            if let Some(v) = args.get("with_expiration").and_then(Value::as_bool) {
                qs.push(format!("with_expiration={v}"));
            }
            if let Some(eid) = opt_snowflake(args, "guild_scheduled_event_id")? {
                qs.push(format!("guild_scheduled_event_id={eid}"));
            }
            let suffix = if qs.is_empty() {
                String::new()
            } else {
                format!("?{}", qs.join("&"))
            };
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/invites/{code}{suffix}"),
                body: None,
            })
        })(),
        "phoenix_create_invite" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let mut body = json!({});
            for k in ["max_age", "max_uses", "temporary", "unique"] {
                if let Some(v) = args.get(k) {
                    body[k] = v.clone();
                }
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/channels/{cid}/invites"),
                body: Some(body),
            })
        })(),
        "phoenix_delete_invite" => (|| {
            if args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("Deleting an invite requires confirm=true".into());
            }
            let code = req_nonempty(args, "code", 64)?;
            if !code
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            {
                return Err("Invalid invite code".into());
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/invites/{code}"),
                body: None,
            })
        })(),
        "phoenix_modify_guild_onboarding" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PUT,
                path: format!("/guilds/{gid}/onboarding"),
                body: Some(req_object(args, "patch")?),
            })
        })(),
        "phoenix_get_sticker_pack" => {
            req_snowflake(args, "pack_id").map(|pid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/sticker-packs/{pid}"),
                body: None,
            })
        }
        // 19 User-Exclusive Discord Desktop/Web Client Tools
        "phoenix_get_user_profile" => (|| {
            let uid = req_snowflake(args, "user_id")?;
            let mut qs = Vec::new();
            for key in ["with_mutual_guilds", "with_mutual_friends"] {
                if let Some(v) = args.get(key).and_then(Value::as_bool) {
                    qs.push(format!("{key}={v}"));
                }
            }
            if let Some(gid) = opt_snowflake(args, "guild_id")? {
                qs.push(format!("guild_id={gid}"));
            }
            let suffix = if qs.is_empty() {
                String::new()
            } else {
                format!("?{}", qs.join("&"))
            };
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/users/{uid}/profile{suffix}"),
                body: None,
            })
        })(),
        "phoenix_edit_user_profile" => {
            req_object(args, "patch").map(|patch| PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: "/users/@me/profile".into(),
                body: Some(patch),
            })
        }
        "phoenix_set_friend_nickname" => (|| {
            let uid = req_snowflake(args, "user_id")?;
            let nick = args
                .get("nickname")
                .and_then(Value::as_str)
                .filter(|s| s.len() <= 32)
                .ok_or("nickname must be a string up to 32 bytes")?;
            let value = if nick.is_empty() {
                Value::Null
            } else {
                json!(nick)
            };
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/users/@me/relationships/{uid}"),
                body: Some(json!({"nickname": value})),
            })
        })(),
        "phoenix_list_mutual_friends" => {
            req_snowflake(args, "user_id").map(|uid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/users/{uid}/relationships"),
                body: None,
            })
        }
        "phoenix_list_friend_suggestions" => Ok(PhoenixDispatch::Rest {
            method: Method::GET,
            path: "/friend-suggestions".into(),
            body: None,
        }),
        "phoenix_get_user_settings_proto" => (|| {
            let kind = args.get("type").and_then(Value::as_u64).unwrap_or(1);
            if !matches!(kind, 1 | 2) {
                return Err("type must be 1 (preloaded) or 2 (frecency)".into());
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/users/@me/settings-proto/{kind}"),
                body: None,
            })
        })(),
        "phoenix_ack_bulk" => (|| {
            let items = args
                .get("read_states")
                .and_then(Value::as_array)
                .filter(|a| !a.is_empty() && a.len() <= 100)
                .ok_or("read_states must be an array of 1 to 100 items")?;
            let mut clean = Vec::with_capacity(items.len());
            for item in items {
                let cid = req_snowflake(item, "channel_id")?;
                let mid = req_snowflake(item, "message_id")?;
                clean.push(json!({"channel_id": cid, "message_id": mid, "read_state_type": 0}));
            }
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: "/read-states/ack-bulk".into(),
                body: Some(json!({"read_states": clean})),
            })
        })(),
        "phoenix_list_saved_messages" => Ok(PhoenixDispatch::Rest {
            method: Method::GET,
            path: "/users/@me/saved-messages".into(),
            body: None,
        }),
        "phoenix_list_notification_center" => {
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(20)
                .clamp(1, 100);
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/users/@me/notification-center/items?limit={limit}"),
                body: None,
            })
        }
        "phoenix_vote_poll" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let mid = req_snowflake(args, "message_id")?;
            let aid = args
                .get("answer_id")
                .and_then(Value::as_u64)
                .filter(|v| (1..=255).contains(v))
                .ok_or("answer_id must be an integer between 1 and 255")?;
            let method = if args.get("remove").and_then(Value::as_bool) == Some(true) {
                Method::DELETE
            } else {
                Method::PUT
            };
            Ok(PhoenixDispatch::Rest {
                method,
                path: format!("/channels/{cid}/polls/{mid}/answers/{aid}/@me"),
                body: None,
            })
        })(),
        "phoenix_rsvp_scheduled_event" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let eid = req_snowflake(args, "event_id")?;
            let method = if args.get("interested").and_then(Value::as_bool) == Some(false) {
                Method::DELETE
            } else {
                Method::PUT
            };
            Ok(PhoenixDispatch::Rest {
                method,
                path: format!("/guilds/{gid}/scheduled-events/{eid}/users/@me"),
                body: None,
            })
        })(),
        "phoenix_create_group_dm" => (|| {
            let recipients = req_snowflake_list(args, "recipients", 1, 9)?;
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: "/users/@me/channels".into(),
                body: Some(json!({"recipients": recipients})),
            })
        })(),
        "phoenix_accept_invite" => (|| {
            req_confirm(args, "Accepting an invite requires confirm=true")?;
            let code = req_code(args, "code")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/invites/{code}"),
                body: Some(json!({})),
            })
        })(),
        "phoenix_list_guild_commands" => {
            req_snowflake(args, "guild_id").map(|gid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/application-command-index"),
                body: None,
            })
        }
        "phoenix_get_member_verification" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            let suffix = if args.get("with_guild").and_then(Value::as_bool) == Some(true) {
                "?with_guild=true"
            } else {
                ""
            };
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/member-verification{suffix}"),
                body: None,
            })
        })(),
        "phoenix_edit_connection" => (|| {
            let ctype = req_code(args, "connection_type")?;
            let cid = req_code(args, "connection_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/users/@me/connections/{ctype}/{cid}"),
                body: Some(req_object(args, "patch")?),
            })
        })(),
        // 16 Additional Official-Parity Tools for Phoenix
        "phoenix_get_invite_target_users" => {
            req_code(args, "code").map(|code| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/invites/{code}/target-users"),
                body: None,
            })
        }
        "phoenix_get_invite_target_users_job_status" => {
            req_code(args, "code").map(|code| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/invites/{code}/target-users/job-status"),
                body: None,
            })
        }
        "phoenix_add_invite_target_user" => (|| {
            let code = req_code(args, "code")?;
            let uid = req_snowflake(args, "user_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PUT,
                path: format!("/invites/{code}/target-users/{uid}"),
                body: None,
            })
        })(),
        "phoenix_remove_invite_target_user" => (|| {
            req_confirm(args, "Removing an invite target user requires confirm=true")?;
            let code = req_code(args, "code")?;
            let uid = req_snowflake(args, "user_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/invites/{code}/target-users/{uid}"),
                body: None,
            })
        })(),
        "phoenix_execute_slack_webhook" => (|| {
            let path = phoenix_compat_webhook_path(args, "slack")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path,
                body: Some(req_object(args, "payload")?),
            })
        })(),
        "phoenix_ignore_user" => req_snowflake(args, "user_id").map(|uid| PhoenixDispatch::Rest {
            method: Method::PUT,
            path: format!("/users/@me/relationships/{uid}/ignore"),
            body: None,
        }),
        "phoenix_unignore_user" => {
            req_snowflake(args, "user_id").map(|uid| PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/users/@me/relationships/{uid}/ignore"),
                body: None,
            })
        }
        "phoenix_delete_friend_suggestion" => {
            req_snowflake(args, "user_id").map(|uid| PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/friend-suggestions/{uid}"),
                body: None,
            })
        }
        "phoenix_set_primary_guild" => (|| {
            let enabled = args
                .get("identity_enabled")
                .and_then(Value::as_bool)
                .ok_or("identity_enabled must be a boolean")?;
            let gid = match opt_snowflake(args, "identity_guild_id")? {
                Some(id) => json!(id),
                None => Value::Null,
            };
            Ok(PhoenixDispatch::Rest {
                method: Method::PUT,
                path: "/users/@me/clan".into(),
                body: Some(json!({
                    "identity_guild_id": gid,
                    "identity_enabled": enabled,
                })),
            })
        })(),
        "phoenix_list_quests" => Ok(PhoenixDispatch::Rest {
            method: Method::GET,
            path: "/quests/@me".into(),
            body: None,
        }),
        "phoenix_list_claimed_quests" => Ok(PhoenixDispatch::Rest {
            method: Method::GET,
            path: "/quests/@me/claimed".into(),
            body: None,
        }),
        "phoenix_get_quest" => req_snowflake(args, "quest_id").map(|qid| PhoenixDispatch::Rest {
            method: Method::GET,
            path: format!("/quests/{qid}"),
            body: None,
        }),
        "phoenix_submit_onboarding_responses" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/guilds/{gid}/onboarding-responses"),
                body: Some(req_object(args, "payload")?),
            })
        })(),
        "phoenix_get_join_request" => {
            req_snowflake(args, "guild_id").map(|gid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/guilds/{gid}/requests/@me"),
                body: None,
            })
        }
        "phoenix_submit_join_request" => (|| {
            let gid = req_snowflake(args, "guild_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PUT,
                path: format!("/guilds/{gid}/requests/@me"),
                body: Some(req_object(args, "payload")?),
            })
        })(),
        "phoenix_delete_join_request" => (|| {
            req_confirm(args, "Deleting a join request requires confirm=true")?;
            let gid = req_snowflake(args, "guild_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/guilds/{gid}/requests/@me"),
                body: None,
            })
        })(),
        "phoenix_send_voice_channel_effect" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: format!("/channels/{cid}/voice-channel-effects"),
                body: Some(req_object(args, "payload")?),
            })
        })(),
        "phoenix_ack_notification_center_items" => (|| {
            let ids = req_snowflake_list(args, "ids", 1, 100)?;
            Ok(PhoenixDispatch::Rest {
                method: Method::POST,
                path: "/users/@me/notification-center/items/bulk-ack".into(),
                body: Some(json!({"ids": ids})),
            })
        })(),
        "phoenix_delete_notification_center_item" => (|| {
            req_confirm(
                args,
                "Deleting a notification center item requires confirm=true",
            )?;
            let iid = req_snowflake(args, "item_id")?;
            Ok(PhoenixDispatch::Rest {
                method: Method::DELETE,
                path: format!("/users/@me/notification-center/items/{iid}"),
                body: None,
            })
        })(),
        "phoenix_trending_gifs" => {
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(20)
                .clamp(1, 50);
            Ok(PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/gifs/trending?media_format=mp4&limit={limit}"),
                body: None,
            })
        }
        "phoenix_list_user_commands" => Ok(PhoenixDispatch::Rest {
            method: Method::GET,
            path: "/users/@me/application-command-index".into(),
            body: None,
        }),
        "phoenix_get_channel_call" => {
            req_snowflake(args, "channel_id").map(|cid| PhoenixDispatch::Rest {
                method: Method::GET,
                path: format!("/channels/{cid}/call"),
                body: None,
            })
        }
        "phoenix_modify_channel_call" => (|| {
            let cid = req_snowflake(args, "channel_id")?;
            let region = req_nonempty(args, "region", 64)?;
            Ok(PhoenixDispatch::Rest {
                method: Method::PATCH,
                path: format!("/channels/{cid}/call"),
                body: Some(json!({"region": region})),
            })
        })(),
        "phoenix_list_user_notes" => Ok(PhoenixDispatch::Rest {
            method: Method::GET,
            path: "/users/@me/notes".into(),
            body: None,
        }),
        "phoenix_list_discovery_categories" => Ok(PhoenixDispatch::Rest {
            method: Method::GET,
            path: "/discovery/categories".into(),
            body: None,
        }),
        _ => return None,
    };
    Some(res)
}
