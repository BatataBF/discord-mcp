use crate::sunbird::plugin::{discord, discord_write, gateway, stores, types::Snowflake};
use crate::*;

pub(super) async fn dispatch(method: &str, path: &str, item: &serde_json::Value) -> Option<serde_json::Value> {
   let res = match method {
      "MARK_READ" => {
         let guilds: Vec<Snowflake> = item
            .get("body")
            .and_then(|b| b.as_array())
            .map(|arr| {
               arr.iter()
                  .filter_map(|v| v.as_str().and_then(|s| s.parse::<u64>().ok()).or_else(|| v.as_u64()))
                  .collect()
            })
            .unwrap_or_default();
         match discord_write::mark_read(guilds).await {
            Ok(()) => serde_json::json!({ "ok": true }),
            Err(e) => serde_json::json!({ "ok": false, "error": e }),
         }
      },
      "FIND_MESSAGE" => {
         let id_str = item.get("body").and_then(|b| b.as_str()).unwrap_or(path.trim_start_matches('/'));
         match id_str.parse::<u64>() {
            Ok(mid) => match stores::find_message(mid).await {
               Some(m) => serde_json::json!({
                  "ok": true,
                  "found": true,
                  "message": {
                     "id": m.id().map(|s| s.to_string()),
                     "channel_id": m.channel().map(|s| s.to_string()),
                     "guild_id": m.guild().map(|s| s.to_string()),
                     "author_id": m.author().and_then(|u| u.id().map(|s| s.to_string())),
                     "content": m.content(),
                  }
               }),
               None => serde_json::json!({ "ok": true, "found": false }),
            },
            Err(_) => serde_json::json!({ "ok": false, "error": "Invalid message snowflake" }),
         }
      },
      "SQL" => {
         let query = item
            .get("body")
            .and_then(|b| b.get("query").and_then(|q| q.as_str()))
            .unwrap_or(path);
         if query.is_empty() || query == "/sql" {
            return Some(serde_json::json!({ "ok": false, "error": "Missing SQL query" }));
         }
         if !crate::util::is_safe_readonly_sql(query) {
            return Some(serde_json::json!({
               "ok": false,
               "error": "Only a single read-only SELECT query is allowed"
            }));
         }
         let args: Vec<String> = item
            .get("body")
            .and_then(|b| b.get("args").and_then(|a| a.as_array()).or_else(|| b.as_array()))
            .map(|arr| {
               arr.iter()
                  .map(|v| v.as_str().map(String::from).unwrap_or_else(|| v.to_string()))
                  .collect()
            })
            .unwrap_or_default();
         match stores::sql(query.to_string(), args).await {
            Ok(rows) => {
               let mapped_rows: Vec<Vec<serde_json::Value>> = rows
                  .rows
                  .into_iter()
                  .map(|r| {
                     r.into_iter()
                        .map(|c| match c {
                           stores::Cell::Null => serde_json::Value::Null,
                           stores::Cell::Integer(i) => serde_json::json!(i),
                           stores::Cell::Real(f) => serde_json::json!(f),
                           stores::Cell::Text(s) => serde_json::json!(s),
                           stores::Cell::Blob(b) => {
                              let b64 = encode_base64(&b);
                              match std::str::from_utf8(&b) {
                                 Ok(utf8) => serde_json::json!({ "type": "blob", "bytes": b.len(), "base64": b64, "utf8": utf8 }),
                                 Err(_) => serde_json::json!({ "type": "blob", "bytes": b.len(), "base64": b64 }),
                              }
                           },
                        })
                        .collect()
                  })
                  .collect();
               serde_json::json!({ "ok": true, "columns": rows.columns, "rows": mapped_rows })
            },
            Err(e) => serde_json::json!({ "ok": false, "error": e }),
         }
      },
      "ONLINE_FRIENDS" => serde_json::json!({ "ok": true, "online_friends": gateway::online_friends() }),
      "FAVORITE_GIFS" => match discord::favorite_gifs().await {
         Ok(gifs) => {
            let list: Vec<serde_json::Value> = gifs
               .into_iter()
               .map(|g| serde_json::json!({ "url": g.url, "src": g.src, "width": g.width, "height": g.height }))
               .collect();
            serde_json::json!({ "ok": true, "gifs": list })
         },
         Err(e) => serde_json::json!({ "ok": false, "error": format!("{e:?}") }),
      },
      "SIGNED_IN_ACCOUNTS" => {
         let accounts: Vec<String> = discord::signed_in().into_iter().map(|id| id.to_string()).collect();
         serde_json::json!({ "ok": true, "accounts": accounts })
      },
      "SET_ACCOUNT_SWITCH" => {
         let key = item.get("body").and_then(|b| b.get("key")).and_then(|v| v.as_str()).unwrap_or("");
         let on = item.get("body").and_then(|b| b.get("on")).and_then(|v| v.as_bool()).unwrap_or(false);
         if key.is_empty() {
            return Some(serde_json::json!({ "ok": false, "error": "key is required" }));
         }
         match discord_write::set_account_switch(key.to_string(), on).await {
            Ok(()) => serde_json::json!({ "ok": true, "key": key, "on": on }),
            Err(e) => serde_json::json!({ "ok": false, "error": e }),
         }
      },
      "CACHE_HELD_MESSAGES" => {
         let ids: Vec<Snowflake> = item
            .get("body")
            .and_then(|b| b.as_array().or_else(|| b.get("message_ids").and_then(|v| v.as_array())))
            .map(|arr| {
               arr.iter()
                  .filter_map(|v| v.as_str().and_then(|s| s.parse::<u64>().ok()).or_else(|| v.as_u64()))
                  .collect()
            })
            .unwrap_or_default();
         match stores::held(ids).await {
            Ok(found) => serde_json::json!({
               "ok": true,
               "held": found.into_iter().map(|id| id.to_string()).collect::<Vec<_>>(),
            }),
            Err(e) => serde_json::json!({ "ok": false, "error": e }),
         }
      },
      "REQUEST_AS" => {
         let b = item.get("body");
         let user_str = b.and_then(|v| v.get("user_id")).and_then(|v| v.as_str()).unwrap_or("");
         let req_method = b.and_then(|v| v.get("method")).and_then(|v| v.as_str()).unwrap_or("GET").to_uppercase();
         let req_path = b.and_then(|v| v.get("path")).and_then(|v| v.as_str()).unwrap_or("");
         let Ok(uid) = user_str.parse::<u64>() else {
            return Some(serde_json::json!({ "ok": false, "error": "Invalid user_id snowflake" }));
         };
         if req_path.is_empty() {
            return Some(serde_json::json!({ "ok": false, "error": "Missing path" }));
         }
         if req_method == "GET" {
            if !util::is_safe_discord_api_path(req_path) {
               return Some(serde_json::json!({ "ok": false, "error": "Disallowed Discord API path" }));
            }
            match discord::get_as(uid, req_path.to_string()).await {
               Ok(resp) => serde_json::json!({ "ok": true, "status": resp.status, "body": resp.body }),
               Err(e) => serde_json::json!({ "ok": false, "error": format!("{e:?}") }),
            }
         } else {
            if !util::is_safe_discord_write_path(req_path) {
               return Some(serde_json::json!({ "ok": false, "error": "Disallowed Discord write path" }));
            }
            let wm = match req_method.as_str() {
               "POST" => discord_write::WriteMethod::Post,
               "PUT" => discord_write::WriteMethod::Put,
               "PATCH" => discord_write::WriteMethod::Patch,
               "DELETE" => discord_write::WriteMethod::Delete,
               _ => return Some(serde_json::json!({ "ok": false, "error": "Unsupported HTTP method" })),
            };
            let body_str = b.and_then(|v| v.get("body")).and_then(|v| {
               if v.is_null() {
                  None
               } else if let Some(s) = v.as_str() {
                  Some(s.to_owned())
               } else {
                  Some(v.to_string())
               }
            });
            match discord_write::send_as(uid, discord_write::Write { method: wm, path: req_path.to_string(), body: body_str }).await {
               Ok(resp) => serde_json::json!({ "ok": true, "status": resp.status, "body": resp.body }),
               Err(e) => serde_json::json!({ "ok": false, "error": format!("{e:?}") }),
            }
         }
      },
      "USER_SETTINGS_LOCAL" => {
         let rows = stores::sql(
            "SELECT v FROM user_settings_proto WHERE k = 'settings.preloaded' LIMIT 1".to_string(),
            Vec::new(),
         )
         .await;
         match rows {
            Ok(rows) => {
               let bytes = rows.rows.first().and_then(|r| r.first()).and_then(|cell| match cell {
                  stores::Cell::Blob(b) => Some(b.as_slice()),
                  _ => None,
               });
               if let Some(proto) = bytes {
                  let parsed = sunbird_sdk::UserSettings::new(proto);
                  serde_json::json!({
                     "ok": true,
                     "found": true,
                     "bytes": proto.len(),
                     "locale": parsed.locale(),
                     "shows_current_game": parsed.shows_current_game(),
                     "disables_stream_previews": parsed.disables_stream_previews(),
                  })
               } else {
                  serde_json::json!({ "ok": true, "found": false })
               }
            },
            Err(e) => serde_json::json!({ "ok": false, "error": format!("{e:?}") }),
         }
      },
      "GET" => {
         if path.is_empty() || !util::is_safe_discord_api_path(path) {
            return Some(serde_json::json!({ "ok": false, "error": "Invalid or disallowed path" }));
         }
         match discord::get(path.to_string()).await {
            Ok(resp) => serde_json::json!({ "ok": true, "status": resp.status, "body": resp.body }),
            Err(e) => serde_json::json!({ "ok": false, "error": format!("{e:?}") }),
         }
      },
      "POST" | "PUT" | "PATCH" | "DELETE" => {
         if path.is_empty() || !util::is_safe_discord_write_path(path) {
            return Some(serde_json::json!({ "ok": false, "error": "Invalid or disallowed write path" }));
         }
         let write_method = match method {
            "POST" => discord_write::WriteMethod::Post,
            "PUT" => discord_write::WriteMethod::Put,
            "PATCH" => discord_write::WriteMethod::Patch,
            _ => discord_write::WriteMethod::Delete,
         };
         let body_str = item.get("body").and_then(|b| {
            if b.is_null() {
               None
            } else if let Some(s) = b.as_str() {
               Some(s.to_owned())
            } else {
               Some(b.to_string())
            }
         });
         match discord_write::send(discord_write::Write {
            method: write_method,
            path: path.to_string(),
            body: body_str,
         })
         .await
         {
            Ok(resp) => serde_json::json!({ "ok": true, "status": resp.status, "body": resp.body }),
            Err(e) => serde_json::json!({ "ok": false, "error": format!("{e:?}") }),
         }
      },
      _ => return None,
   };
   Some(res)
}
