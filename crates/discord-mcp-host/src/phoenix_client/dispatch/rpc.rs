use serde_json::{json, Value};

use super::super::validation::{
    opt_str_max, req_http_url, req_https_url, req_nonempty, req_open_url, req_snowflake,
};
use super::super::PhoenixDispatch;

pub(super) fn dispatch_rpc(name: &str, args: &Value) -> Option<Result<PhoenixDispatch, String>> {
    let res = match name {
        "phoenix_host_info" => Ok(PhoenixDispatch::ClientAction {
            action: "HOST_INFO",
            body: Value::Null,
        }),
        "phoenix_notify" => (|| {
            let title = req_nonempty(args, "title", 200)?;
            let body = opt_str_max(args, "body", 500)?;
            Ok(PhoenixDispatch::ClientAction {
                action: "NOTIFY",
                body: json!({
                    "title": title,
                    "body": body,
                    "sticky": args.get("sticky").and_then(Value::as_bool).unwrap_or(false),
                }),
            })
        })(),
        "phoenix_clipboard_copy" => req_nonempty(args, "text", 65536).map(|text| {
            PhoenixDispatch::ClientAction {
                action: "COPY",
                body: json!(text),
            }
        }),
        "phoenix_open_url" => req_open_url(args, "url").map(|url| PhoenixDispatch::ClientAction {
            action: "OPEN_URL",
            body: json!(url),
        }),
        "phoenix_open_image" => {
            req_http_url(args, "url").map(|url| PhoenixDispatch::ClientAction {
                action: "OPEN_IMAGE",
                body: json!(url),
            })
        }
        "phoenix_insert_composer" => req_nonempty(args, "text", 4000).map(|text| {
            PhoenixDispatch::ClientAction {
                action: "INSERT_COMPOSER",
                body: json!(text),
            }
        }),
        "phoenix_mark_read" => (|| {
            let ids = args
                .get("guild_ids")
                .and_then(Value::as_array)
                .filter(|arr| !arr.is_empty() && arr.len() <= 200)
                .ok_or("guild_ids must be an array of 1 to 200 guild snowflakes")?;
            if !ids
                .iter()
                .all(|id| id.as_str().is_some_and(crate::platform::is_snowflake))
            {
                return Err("guild_ids must contain Discord snowflakes".into());
            }
            Ok(PhoenixDispatch::ClientAction {
                action: "MARK_READ",
                body: Value::Array(ids.clone()),
            })
        })(),
        "phoenix_set_game_activity" => args
            .get("shown")
            .and_then(Value::as_bool)
            .ok_or_else(|| "shown must be a boolean".into())
            .map(|shown| PhoenixDispatch::ClientAction {
                action: "GAME_ACTIVITY",
                body: json!(shown),
            }),
        "phoenix_set_account_switch" => (|| {
            let key = req_nonempty(args, "key", 128)?;
            let on = args
                .get("on")
                .and_then(Value::as_bool)
                .ok_or("on must be a boolean")?;
            Ok(PhoenixDispatch::ClientAction {
                action: "SET_ACCOUNT_SWITCH",
                body: json!({"key": key, "on": on}),
            })
        })(),
        "phoenix_voice_action" => (|| {
            let action = args
                .get("action")
                .and_then(Value::as_str)
                .filter(|v| matches!(*v, "toggle_mute" | "toggle_deafen" | "leave"))
                .ok_or("action must be toggle_mute, toggle_deafen, or leave")?;
            Ok(PhoenixDispatch::ClientAction {
                action: "VOICE_ACTION",
                body: json!({"action": action}),
            })
        })(),
        "phoenix_signed_in_accounts" => Ok(PhoenixDispatch::ClientAction {
            action: "SIGNED_IN_ACCOUNTS",
            body: Value::Null,
        }),
        "phoenix_share_sources" => Ok(PhoenixDispatch::ClientAction {
            action: "SHARE_SOURCES",
            body: Value::Null,
        }),
        "phoenix_last_share" => Ok(PhoenixDispatch::ClientAction {
            action: "LAST_SHARE",
            body: Value::Null,
        }),
        "phoenix_share_screen" => req_nonempty(args, "source", 256).map(|source| {
            PhoenixDispatch::ClientAction {
                action: "SHARE_SCREEN",
                body: json!({"source": source, "sound": args.get("sound").and_then(Value::as_bool)}),
            }
        }),
        "phoenix_stop_stream" => req_nonempty(args, "key", 256).map(|key| {
            PhoenixDispatch::ClientAction {
                action: "STOP_STREAM",
                body: json!({"key": key}),
            }
        }),
        "phoenix_record_voice_message" => req_snowflake(args, "channel_id").map(|cid| {
            PhoenixDispatch::ClientAction {
                action: "RECORD_VOICE_MESSAGE",
                body: json!({"channel_id": cid}),
            }
        }),
        "phoenix_start_gesture" => (|| {
            let mid = req_snowflake(args, "message_id")?;
            let gesture = args
                .get("gesture")
                .and_then(Value::as_str)
                .filter(|v| matches!(*v, "reply" | "edit"))
                .ok_or("gesture must be reply or edit")?;
            Ok(PhoenixDispatch::ClientAction {
                action: "START_GESTURE",
                body: json!({"message_id": mid, "gesture": gesture}),
            })
        })(),
        "phoenix_list_themes" => Ok(PhoenixDispatch::ClientAction {
            action: "THEMES",
            body: Value::Null,
        }),
        "phoenix_apply_theme" => (|| {
            let file = req_nonempty(args, "file", 256)?.trim();
            if file == "."
                || file.contains("..")
                || file.contains(['/', '\\'])
                || file.bytes().any(|b| b.is_ascii_control())
            {
                return Err("file must be a clean theme filename".into());
            }
            Ok(PhoenixDispatch::ClientAction {
                action: "APPLY_THEME",
                body: json!(file),
            })
        })(),
        "phoenix_apply_css" => req_nonempty(args, "css", 65536).map(|css| {
            PhoenixDispatch::ClientAction {
                action: "THEME_CSS",
                body: json!(css),
            }
        }),
        "phoenix_clear_theme" => Ok(PhoenixDispatch::ClientAction {
            action: "CLEAR_THEME",
            body: Value::Null,
        }),
        "phoenix_list_fonts" => Ok(PhoenixDispatch::ClientAction {
            action: "FONTS",
            body: Value::Null,
        }),
        "phoenix_set_fonts" => (|| {
            let main = args
                .get("main")
                .and_then(Value::as_str)
                .filter(|v| v.len() <= 128)
                .ok_or("main must be a string (max 128 bytes)")?;
            let mono = args
                .get("mono")
                .and_then(Value::as_str)
                .filter(|v| v.len() <= 128)
                .ok_or("mono must be a string (max 128 bytes)")?;
            Ok(PhoenixDispatch::ClientAction {
                action: "SET_FONTS",
                body: json!({"main": main, "mono": mono}),
            })
        })(),
        "phoenix_enable_tweak" => req_nonempty(args, "name", 128).map(|name| {
            PhoenixDispatch::ClientAction {
                action: "TWEAK_TAKE",
                body: json!(name),
            }
        }),
        "phoenix_clear_tweaks" => (|| {
            let body = match args.get("name") {
                None | Some(Value::Null) => Value::Null,
                Some(_) => json!(req_nonempty(args, "name", 128)?),
            };
            Ok(PhoenixDispatch::ClientAction {
                action: "TWEAK_CLEAR",
                body,
            })
        })(),
        "phoenix_find_message" => req_snowflake(args, "message_id").map(|mid| {
            PhoenixDispatch::ClientAction {
                action: "FIND_MESSAGE",
                body: json!(mid),
            }
        }),
        "phoenix_clear_message_note" => req_snowflake(args, "message_id").map(|mid| {
            PhoenixDispatch::ClientAction {
                action: "CLEAR_MESSAGE_NOTE",
                body: json!({"message_id": mid}),
            }
        }),
        "phoenix_list_sounds" => Ok(PhoenixDispatch::ClientAction {
            action: "SOUNDS_LIST",
            body: Value::Null,
        }),
        "phoenix_silence_sound" => req_nonempty(args, "name", 128).map(|name| {
            PhoenixDispatch::ClientAction {
                action: "SOUND_SILENCE",
                body: json!({"name": name}),
            }
        }),
        "phoenix_clear_silenced_sounds" => (|| {
            let body = match args.get("name") {
                None | Some(Value::Null) => Value::Null,
                Some(_) => json!({"name": req_nonempty(args, "name", 128)?}),
            };
            Ok(PhoenixDispatch::ClientAction {
                action: "SOUND_CLEAR",
                body,
            })
        })(),
        // ── 12 Phoenix REST Parity Tools ──────────────────────────────────────
        "phoenix_hide_ui_element" => req_nonempty(args, "id", 128).map(|id| {
            PhoenixDispatch::ClientAction {
                action: "TWEAK_HIDE",
                body: json!({"id": id}),
            }
        }),
        "phoenix_open_themes_folder" => Ok(PhoenixDispatch::ClientAction {
            action: "OPEN_THEMES_FOLDER",
            body: Value::Null,
        }),
        "phoenix_set_timestamps" => (|| {
            let mut body = serde_json::Map::new();
            for key in ["same_day", "last_day", "older", "tooltip"] {
                if let Some(v) = opt_str_max(args, key, 128)? {
                    body.insert(key.into(), json!(v));
                }
            }
            Ok(PhoenixDispatch::ClientAction {
                action: "SET_TIMESTAMPS",
                body: Value::Object(body),
            })
        })(),
        "phoenix_drawn_message" => req_snowflake(args, "message_id").map(|mid| {
            PhoenixDispatch::ClientAction {
                action: "DRAWN_MESSAGE",
                body: json!({"message_id": mid}),
            }
        }),
        "phoenix_cache_held_messages" => (|| {
            let ids = args
                .get("message_ids")
                .and_then(Value::as_array)
                .filter(|a| !a.is_empty() && a.len() <= 500)
                .ok_or("message_ids must contain 1 to 500 Discord snowflakes")?;
            if !ids
                .iter()
                .all(|id| id.as_str().is_some_and(crate::platform::is_snowflake))
            {
                return Err("message_ids must contain Discord snowflakes".into());
            }
            Ok(PhoenixDispatch::ClientAction {
                action: "CACHE_HELD_MESSAGES",
                body: json!({"message_ids": ids}),
            })
        })(),
        "phoenix_keys_held" => Ok(PhoenixDispatch::ClientAction {
            action: "KEYS_HELD",
            body: Value::Null,
        }),
        "phoenix_notify_picture" => (|| {
            let title = req_nonempty(args, "title", 200)?;
            let body = opt_str_max(args, "body", 500)?;
            let url = req_https_url(args, "url")?;
            let shape = args
                .get("shape")
                .and_then(Value::as_str)
                .unwrap_or("circle");
            if !matches!(shape, "circle" | "square") {
                return Err("shape must be circle or square".into());
            }
            Ok(PhoenixDispatch::ClientAction {
                action: "NOTIFY_PICTURE",
                body: json!({
                    "title": title,
                    "body": body,
                    "sticky": args.get("sticky").and_then(Value::as_bool).unwrap_or(false),
                    "url": url,
                    "shape": shape,
                }),
            })
        })(),
        "phoenix_set_voice_status" => (|| {
            let text = opt_str_max(args, "text", 64)?.unwrap_or("");
            Ok(PhoenixDispatch::ClientAction {
                action: "SET_VOICE_STATUS",
                body: json!({ "text": text }),
            })
        })(),
        "phoenix_set_completions" => (|| {
            let rows = args
                .get("rows")
                .and_then(Value::as_array)
                .filter(|a| a.len() <= 1024)
                .ok_or("rows must be an array of at most 1024 entries")?;
            for row in rows {
                let _ = req_nonempty(row, "name", 256)?;
                let _ = req_nonempty(row, "insert", 2048)?;
            }
            Ok(PhoenixDispatch::ClientAction {
                action: "SET_COMPLETIONS",
                body: json!({"rows": rows}),
            })
        })(),
        "phoenix_fold_messages" => (|| {
            let ids = args
                .get("message_ids")
                .and_then(Value::as_array)
                .filter(|a| a.len() <= 1000)
                .ok_or("message_ids must be an array of at most 1000 snowflakes")?;
            if !ids
                .iter()
                .all(|id| id.as_str().is_some_and(crate::platform::is_snowflake))
            {
                return Err("message_ids must contain Discord snowflakes".into());
            }
            let one = opt_str_max(args, "one", 128)?.unwrap_or("1 folded message");
            let other = opt_str_max(args, "other", 128)?.unwrap_or("{count} folded messages");
            Ok(PhoenixDispatch::ClientAction {
                action: "FOLD_MESSAGES",
                body: json!({
                    "message_ids": ids,
                    "one": one,
                    "other": other,
                }),
            })
        })(),
        "phoenix_set_folder_icon" => (|| {
            let folder = args
                .get("folder")
                .and_then(Value::as_u64)
                .filter(|&f| f > 0)
                .ok_or("folder must be a positive integer")?;
            let url = req_http_url(args, "url")?;
            Ok(PhoenixDispatch::ClientAction {
                action: "SET_FOLDER_ICON",
                body: json!({"folder": folder, "url": url}),
            })
        })(),
        "phoenix_clear_folder_icons" => (|| {
            let body = match args.get("folder") {
                None | Some(Value::Null) => Value::Null,
                Some(v) => {
                    let folder = v
                        .as_u64()
                        .filter(|&f| f > 0)
                        .ok_or("folder must be a positive integer")?;
                    json!({"folder": folder})
                }
            };
            Ok(PhoenixDispatch::ClientAction {
                action: "CLEAR_FOLDER_ICONS",
                body,
            })
        })(),
        "phoenix_discord_texts" => (|| {
            let keys = args
                .get("keys")
                .and_then(Value::as_array)
                .filter(|a| !a.is_empty() && a.len() <= 100)
                .ok_or("keys must be an array of 1 to 100 strings")?;
            if !keys
                .iter()
                .all(|k| k.as_str().is_some_and(|s| !s.is_empty() && s.len() <= 128))
            {
                return Err("keys must contain non-empty strings (max 128 bytes)".into());
            }
            Ok(PhoenixDispatch::ClientAction {
                action: "DISCORD_TEXTS",
                body: json!({"keys": keys}),
            })
        })(),
        "phoenix_request_as" => (|| {
            let uid = req_snowflake(args, "user_id")?;
            let method = args
                .get("method")
                .and_then(Value::as_str)
                .map(str::to_ascii_uppercase)
                .filter(|m| matches!(m.as_str(), "GET" | "POST" | "PUT" | "PATCH" | "DELETE"))
                .ok_or("method must be GET, POST, PUT, PATCH, or DELETE")?;
            if method != "GET" && args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("Mutating phoenix_request_as calls require confirm=true".into());
            }
            let path = req_nonempty(args, "path", 512)?;
            let lower = path.to_ascii_lowercase();
            let base = path.split('?').next().unwrap_or(path);
            if !path.starts_with('/')
                || path.contains("..")
                || path.contains("//")
                || path.contains(['\\', '#'])
                || lower.contains("%2e")
                || lower.contains("%2f")
                || lower.contains("%5c")
                || base.split('/').any(|seg| seg == ".")
                || path
                    .bytes()
                    .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
            {
                return Err("path must be a clean absolute Discord API path".into());
            }
            Ok(PhoenixDispatch::ClientAction {
                action: "REQUEST_AS",
                body: json!({
                    "user_id": uid,
                    "method": method,
                    "path": path,
                    "body": args.get("body").cloned().unwrap_or(Value::Null),
                }),
            })
        })(),
        // ── 14 Additional Phoenix REST Parity Tools ───────────────────────────
        "phoenix_import_font" => Ok(PhoenixDispatch::ClientAction {
            action: "IMPORT_FONT",
            body: Value::Null,
        }),
        "phoenix_set_face" => (|| {
            let face = req_nonempty(args, "face", 16)?;
            if !matches!(face, "discord" | "system" | "imported") {
                return Err("face must be discord, system, or imported".into());
            }
            Ok(PhoenixDispatch::ClientAction {
                action: "SET_FACE",
                body: json!({"face": face}),
            })
        })(),
        "phoenix_restart_client" => (|| {
            if args.get("confirm").and_then(Value::as_bool) != Some(true) {
                return Err("Restarting Discord Phoenix requires confirm=true".into());
            }
            Ok(PhoenixDispatch::ClientAction {
                action: "RESTART_DISCORD",
                body: Value::Null,
            })
        })(),
        "phoenix_cursor_screen" => Ok(PhoenixDispatch::ClientAction {
            action: "CURSOR_SCREEN",
            body: Value::Null,
        }),
        "phoenix_use_imported_sound" => req_nonempty(args, "name", 128).map(|name| {
            PhoenixDispatch::ClientAction {
                action: "SOUND_USE_IMPORTED",
                body: json!({"name": name}),
            }
        }),
        "phoenix_import_sound_file" => req_nonempty(args, "name", 128).map(|name| {
            PhoenixDispatch::ClientAction {
                action: "SOUND_IMPORT_FILE",
                body: json!({"name": name}),
            }
        }),
        "phoenix_set_image_lens" => Ok(PhoenixDispatch::ClientAction {
            action: "SET_IMAGE_LENS",
            body: json!({
                "zoom": args.get("zoom").and_then(Value::as_f64).unwrap_or(2.0).clamp(1.0, 50.0),
                "size": args.get("size").and_then(Value::as_f64).unwrap_or(250.0).clamp(50.0, 1000.0),
                "speed": args.get("speed").and_then(Value::as_f64).unwrap_or(0.5).clamp(0.1, 5.0),
                "inverted": args.get("inverted").and_then(Value::as_bool).unwrap_or(false),
                "square": args.get("square").and_then(Value::as_bool).unwrap_or(false),
                "nearest": args.get("nearest").and_then(Value::as_bool).unwrap_or(false),
            }),
        }),
        "phoenix_clear_image_lens" => Ok(PhoenixDispatch::ClientAction {
            action: "CLEAR_IMAGE_LENS",
            body: Value::Null,
        }),
        "phoenix_set_dm_list" => (|| {
            let sections = args
                .get("sections")
                .and_then(Value::as_array)
                .filter(|a| a.len() <= 64)
                .ok_or("sections must be an array (max 64)")?;
            for section in sections {
                let _ = req_nonempty(section, "id", 64)?;
                let _ = req_nonempty(section, "name", 128)?;
                if let Some(channels) = section.get("channels").filter(|v| !v.is_null()) {
                    let list = channels
                        .as_array()
                        .ok_or("section channels must be an array of Discord snowflakes")?;
                    if !list
                        .iter()
                        .all(|id| id.as_str().is_some_and(crate::platform::is_snowflake))
                    {
                        return Err("section channels must contain Discord snowflakes".into());
                    }
                }
                if let Some(order) = section.get("order").filter(|v| !v.is_null()) {
                    if !order
                        .as_str()
                        .is_some_and(|v| matches!(v, "recent" | "custom"))
                    {
                        return Err("section order must be recent or custom".into());
                    }
                }
            }
            Ok(PhoenixDispatch::ClientAction {
                action: "SET_DM_LIST",
                body: json!({
                    "sections": sections,
                    "dm_section_collapsible": args.get("dm_section_collapsible").and_then(Value::as_bool).unwrap_or(true),
                    "dm_section_collapsed": args.get("dm_section_collapsed").and_then(Value::as_bool).unwrap_or(false),
                }),
            })
        })(),
        "phoenix_clear_dm_list" => Ok(PhoenixDispatch::ClientAction {
            action: "CLEAR_DM_LIST",
            body: Value::Null,
        }),
        // ── 14 User-Only Discord Client Social, Settings & Inbox Tools ────────
        "phoenix_choose" => (|| {
            let title = req_nonempty(args, "title", 128)?;
            let message = opt_str_max(args, "message", 512)?.unwrap_or("");
            let options = args
                .get("options")
                .and_then(Value::as_array)
                .filter(|arr| !arr.is_empty() && arr.len() <= 16)
                .ok_or("options must be an array of 1 to 16 strings")?;
            let mut clean = Vec::with_capacity(options.len());
            for item in options {
                let s = item
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && s.len() <= 128)
                    .ok_or("Each option must be a non-empty string up to 128 bytes")?;
                clean.push(json!(s));
            }
            Ok(PhoenixDispatch::ClientAction {
                action: "CHOOSE",
                body: json!({"title": title, "message": message, "options": clean}),
            })
        })(),
        "phoenix_show_dialog" => (|| {
            let title = req_nonempty(args, "title", 128)?;
            let markdown = req_nonempty(args, "markdown", 16_000)?;
            Ok(PhoenixDispatch::ClientAction {
                action: "SHOW_DIALOG",
                body: json!({"title": title, "markdown": markdown}),
            })
        })(),
        "phoenix_local_user_settings" => Ok(PhoenixDispatch::ClientAction {
            action: "USER_SETTINGS_LOCAL",
            body: Value::Null,
        }),
        // 36 Official-Parity REST Tools for Phoenix
        _ => return None,
    };
    Some(res)
}
