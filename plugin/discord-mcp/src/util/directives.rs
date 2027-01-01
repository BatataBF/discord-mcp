/// A write action proposed by the embedded AI assistant, requiring explicit user confirmation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProposedAction {
   pub action:      String,
   pub channel_id:  String,
   pub message_id:  String,
   pub content:     String,
   pub emoji:       String,
   pub reply_to:    String,
   pub file_path:   String,
   pub thread_name: String,
   pub summary:     String,
   pub method:      String,
   pub path:        String,
   pub body:        String,
}

pub fn is_valid_snowflake(s: &str) -> bool {
   (15..=22).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}

pub(super) fn percent_decode_path(path: &str) -> Option<String> {
   let mut rest = path.as_bytes();
   let mut out = Vec::with_capacity(rest.len());
   while let Some((&head, tail)) = rest.split_first() {
      if head == b'%' {
         let [h1, h2, after @ ..] = tail else {
            return None;
         };
         let hi = (*h1 as char).to_digit(16)?;
         let lo = (*h2 as char).to_digit(16)?;
         out.push(((hi << 4) | lo) as u8);
         rest = after;
      } else {
         out.push(head);
         rest = tail;
      }
   }
   String::from_utf8(out).ok()
}

fn is_safe_discord_path_component(path_only: &str) -> bool {
   if !path_only.starts_with('/') || path_only.len() < 2 || path_only.len() > 512 {
      return false;
   }
   if path_only.contains("..")
      || path_only.contains("//")
      || path_only.contains("://")
      || path_only.contains(['\\', '#', '?'])
      || path_only.split('/').any(|seg| seg == ".")
      || path_only.bytes().any(|b| b <= 0x20 || b == 0x7F)
   {
      return false;
   }
   let lower = path_only.to_ascii_lowercase();
   if lower.contains("/mfa") {
      return false;
   }
   const BLOCKED_PREFIXES: &[&str] = &[
      "/auth",
      "/mfa",
      "/billing",
      "/payments",
      "/store",
      "/applications",
      "/oauth2/token",
      "/oauth2/tokens",
      "/oauth2/authorize",
      "/oauth2/applications",
      "/users/@me/auth",
      "/users/@me/billing",
      "/users/@me/mfa",
      "/users/@me/delete",
      "/users/@me/disable",
      "/users/@me/tokens",
      "/users/@me/phone",
      "/users/@me/email",
      "/users/@me/password",
      "/users/@me/remote-auth",
      "/users/@me/sessions",
      "/users/@me/devices",
      "/users/@me/harvest",
      "/users/@me/settings",
      "/users/@me/settings-proto",
      "/users/@me/connections",
      "/users/@me/agreements",
      "/users/@me/sms-auth",
   ];
   !BLOCKED_PREFIXES.iter().any(|p| {
      lower == *p || lower.starts_with(&format!("{p}/"))
   })
}

/// Validates a Discord REST API path for the universal `discord_api` action.
/// Allows legitimate Discord resource paths while blocking traversal,
/// percent-encoded smuggling, protocol injection, and sensitive endpoints.
pub fn is_safe_discord_api_path(path: &str) -> bool {
   if !path.starts_with('/')
      || path.len() < 2
      || path.len() > 512
      || path.contains('#')
      || path.bytes().any(|b| b <= 0x20 || b == 0x7F)
   {
      return false;
   }
   let path_only = path.split('?').next().unwrap_or(path);
   let Some(decoded) = percent_decode_path(path_only) else {
      return false;
   };
   if decoded.contains('%') {
      return false;
   }
   is_safe_discord_path_component(path_only) && is_safe_discord_path_component(&decoded)
}

pub fn is_safe_discord_write_path(path: &str) -> bool {
   if !is_safe_discord_api_path(path) {
      return false;
   }
   let path_only = path.split('?').next().unwrap_or(path);
   let Some(decoded) = percent_decode_path(path_only) else {
      return false;
   };
   let norm = decoded.trim_end_matches('/').to_ascii_lowercase();
   norm != "/users/@me"
}

/// Strict read allowlist for autonomous AI `discord-query` GET calls.
pub fn is_safe_ai_query_path(path: &str) -> bool {
   if !is_safe_discord_api_path(path) {
      return false;
   }
   let path_only = path.split('?').next().unwrap_or(path);
   let Some(decoded) = percent_decode_path(path_only) else {
      return false;
   };
   let lower = decoded.to_ascii_lowercase();
   if lower.starts_with("/channels/") || lower.starts_with("/guilds/") || lower.starts_with("/invites/") {
      return true;
   }
   if matches!(
      lower.as_str(),
      "/users/@me/guilds"
         | "/users/@me/channels"
         | "/users/@me/relationships"
         | "/sticker-packs"
         | "/soundboard-default-sounds"
   ) || lower.starts_with("/stickers/")
   {
      return true;
   }
   if let Some(uid) = lower.strip_prefix("/users/") {
      let uid_seg = uid.split('/').next().unwrap_or("");
      return is_valid_snowflake(uid_seg);
   }
   false
}

/// A read-only Discord API or local SQLite query emitted by the AI in a
/// ` ```discord-query ` block so the assistant can autonomously inspect any
/// server, channel, message history, user, or role without hardcoded heuristics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscordQuery {
   pub method: String, // "GET" or "SQL"
   pub path:   String, // Discord REST GET path (when method == "GET")
   pub sql:    String, // Read-only SELECT query (when method == "SQL")
}

/// Validates a read-only SQLite SELECT query against Phoenix's local cache.
pub fn is_safe_readonly_sql(sql: &str) -> bool {
   let trimmed = sql.trim();
   if trimmed.len() < 8
      || trimmed.len() > 1024
      || trimmed
         .bytes()
         .any(|b| (b < 0x20 && !matches!(b, b'\n' | b'\r' | b'\t')) || b == 0x7F)
   {
      return false;
   }
   // Strip single-quoted SQL string literals before inspecting SQL syntax and keywords
   // so benign search values like `'update'` or `'release'` are accepted while comments
   // and forbidden keywords outside literals are blocked.
   let mut stripped = String::with_capacity(trimmed.len());
   let mut rest = trimmed;
   let mut in_single_quote = false;
   while !rest.is_empty() {
      if in_single_quote {
         if let Some(after_escaped) = rest.strip_prefix("''") {
            rest = after_escaped;
            continue;
         }
         if let Some(after_quote) = rest.strip_prefix('\'') {
            in_single_quote = false;
            rest = after_quote;
            continue;
         }
         let Some(ch) = rest.chars().next() else { break };
         rest = &rest[ch.len_utf8()..];
         continue;
      }
      if let Some(after_quote) = rest.strip_prefix('\'') {
         in_single_quote = true;
         stripped.push(' ');
         rest = after_quote;
         continue;
      }
      if rest.starts_with(';')
         || rest.starts_with("--")
         || rest.starts_with("/*")
         || rest.starts_with("*/")
      {
         return false;
      }
      let Some(ch) = rest.chars().next() else { break };
      stripped.push(if ch.is_ascii_whitespace() { ' ' } else { ch.to_ascii_uppercase() });
      rest = &rest[ch.len_utf8()..];
   }
   if in_single_quote || !stripped.starts_with("SELECT ") {
      return false;
   }
   const FORBIDDEN_WORDS: &[&str] = &[
      "WITH",
      "RECURSIVE",
      "INSERT",
      "UPDATE",
      "DELETE",
      "DROP",
      "ALTER",
      "CREATE",
      "REPLACE",
      "ATTACH",
      "DETACH",
      "PRAGMA",
      "VACUUM",
      "REINDEX",
      "BEGIN",
      "COMMIT",
      "ROLLBACK",
      "SAVEPOINT",
      "RELEASE",
      "LOAD_EXTENSION",
      "ZEROBLOB",
      "RANDOMBLOB",
      "PRINTF",
      "FORMAT",
      "CHAR",
   ];
   !stripped
      .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
      .filter(|tok| !tok.is_empty())
      .any(|tok| {
         tok.starts_with("PRAGMA_")
            || tok.starts_with("SQLITE_")
            || FORBIDDEN_WORDS.contains(&tok)
      })
}

fn take_fenced_block<'a>(lines: &mut std::str::Lines<'a>) -> String {
   let mut buf = String::new();
   for line in lines.by_ref() {
      if line.trim().starts_with("```") {
         break;
      }
      if !buf.is_empty() {
         buf.push('\n');
      }
      buf.push_str(line);
   }
   buf
}

/// Extract ` ```discord-query ` fenced JSON blocks from an assistant reply.
pub fn parse_discord_queries(raw: &str) -> Vec<DiscordQuery> {
   let mut lines = raw.lines();
   let mut queries = Vec::new();
   while let Some(line) = lines.next() {
      if !line.trim().eq_ignore_ascii_case("```discord-query") {
         continue;
      }
      let json_str = take_fenced_block(&mut lines);
      if let Ok(v) = serde_json::from_str::<serde_json::Value>(&json_str) {
         let method = v
            .get("method")
            .and_then(|x| x.as_str())
            .unwrap_or("GET")
            .trim()
            .to_ascii_uppercase();
         match method.as_str() {
            "GET" => {
               let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("").trim();
               if is_safe_ai_query_path(path) {
                  queries.push(DiscordQuery {
                     method: "GET".to_owned(),
                     path:   path.to_owned(),
                     sql:    String::new(),
                  });
               }
            },
            "SQL" => {
               let sql = v.get("sql").and_then(|x| x.as_str()).unwrap_or("").trim();
               if is_safe_readonly_sql(sql) {
                  queries.push(DiscordQuery {
                     method: "SQL".to_owned(),
                     path:   String::new(),
                     sql:    sql.to_owned(),
                  });
               }
            },
            _ => {},
         }
      }
   }
   queries
}

/// Extract optional `discord-draft` and `discord-action` fenced blocks from an assistant reply,
/// returning `(display_markdown, optional_draft, proposed_actions)`.
pub fn parse_assistant_directives(raw: &str) -> (String, Option<String>, Vec<ProposedAction>) {
   let mut lines = raw.lines();
   let mut display_lines: Vec<&str> = Vec::new();
   let mut draft: Option<String> = None;
   let mut actions: Vec<ProposedAction> = Vec::new();

   while let Some(line) = lines.next() {
      let trimmed = line.trim();
      if trimmed.eq_ignore_ascii_case("```discord-query") {
         let _ = take_fenced_block(&mut lines);
         continue;
      }
      if trimmed.eq_ignore_ascii_case("```discord-draft") {
         let text = take_fenced_block(&mut lines).trim().to_owned();
         if !text.is_empty() {
            draft = Some(text);
         }
         continue;
      }
      if trimmed.eq_ignore_ascii_case("```discord-action") {
         let json_str = take_fenced_block(&mut lines);
         if let Ok(v) = serde_json::from_str::<serde_json::Value>(&json_str) {
            let act = v.get("action").and_then(|x| x.as_str()).unwrap_or("").trim();
            let cid = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("").trim();
            let mid = v.get("message_id").and_then(|x| x.as_str()).unwrap_or("").trim();
            let content = v.get("content").and_then(|x| x.as_str()).unwrap_or("").trim();
            let emoji = v.get("emoji").and_then(|x| x.as_str()).unwrap_or("").trim();
            let reply_to = v.get("reply_to").and_then(|x| x.as_str()).unwrap_or("").trim();
            let file_path = v
               .get("file")
               .or_else(|| v.get("file_path"))
               .and_then(|x| x.as_str())
               .unwrap_or("")
               .trim();
            let thread_name = v
               .get("name")
               .or_else(|| v.get("thread_name"))
               .and_then(|x| x.as_str())
               .unwrap_or("")
               .trim();
            let summary = v.get("summary").and_then(|x| x.as_str()).unwrap_or("").trim();
            let method = v
               .get("method")
               .and_then(|x| x.as_str())
               .unwrap_or("")
               .trim()
               .to_ascii_uppercase();
            let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("").trim();
            let mut body_str = v
               .get("body")
               .and_then(|b| {
                  if b.is_null() {
                     None
                  } else if let Some(s) = b.as_str() {
                     Some(s.to_owned())
                  } else {
                     Some(b.to_string())
                  }
               })
               .unwrap_or_default();
            let mut resolved_method = method;
            let mut resolved_path = path.to_owned();
            let valid = match act {
               "send_message" => is_valid_snowflake(cid) && !content.is_empty(),
               "react" | "remove_reaction" => {
                  is_valid_snowflake(cid) && is_valid_snowflake(mid) && !emoji.is_empty()
               },
               "edit_message" => {
                  is_valid_snowflake(cid) && is_valid_snowflake(mid) && !content.is_empty()
               },
               "delete_message" | "pin_message" | "unpin_message" => {
                  is_valid_snowflake(cid) && is_valid_snowflake(mid)
               },
               "upload_file" => is_valid_snowflake(cid) && !file_path.is_empty(),
               "create_thread" => is_valid_snowflake(cid) && !thread_name.is_empty(),
               "create_poll" => {
                  let question = v
                     .get("question")
                     .and_then(|x| x.as_str())
                     .unwrap_or(content)
                     .trim();
                  let opts: Vec<String> = v
                     .get("options")
                     .and_then(|x| x.as_array())
                     .map(|arr| {
                        arr.iter()
                           .filter_map(|o| o.as_str().map(str::trim))
                           .filter(|s| !s.is_empty())
                           .map(str::to_owned)
                           .collect()
                     })
                     .unwrap_or_default();
                  if is_valid_snowflake(cid) && !question.is_empty() && opts.len() >= 2 {
                     let hours = v.get("hours").and_then(|x| x.as_u64()).unwrap_or(24).clamp(1, 768);
                     let answers: Vec<serde_json::Value> = opts
                        .iter()
                        .take(10)
                        .enumerate()
                        .map(|(idx, text)| {
                           serde_json::json!({
                              "answer_id": idx + 1,
                              "poll_media": { "text": text }
                           })
                        })
                        .collect();
                     let payload = serde_json::json!({
                        "poll": {
                           "question": { "text": question },
                           "answers": answers,
                           "duration": hours,
                           "allow_multiselect": v.get("allow_multiselect").and_then(|x| x.as_bool()).unwrap_or(false),
                           "layout_type": 1
                        }
                     });
                     resolved_method = "POST".to_owned();
                     resolved_path = format!("/channels/{cid}/messages");
                     body_str = payload.to_string();
                     true
                  } else {
                     false
                  }
               },
               "forward_message" => {
                  let src_cid = v
                     .get("source_channel_id")
                     .and_then(|x| x.as_str())
                     .unwrap_or("")
                     .trim();
                  if is_valid_snowflake(cid) && is_valid_snowflake(src_cid) && is_valid_snowflake(mid)
                  {
                     let mut msg_ref = serde_json::json!({
                        "type": 1,
                        "channel_id": src_cid,
                        "message_id": mid,
                     });
                     if let Some(gid) = v
                        .get("source_guild_id")
                        .and_then(|x| x.as_str())
                        .map(str::trim)
                        .filter(|g| is_valid_snowflake(g))
                     {
                        msg_ref["guild_id"] = serde_json::json!(gid);
                     }
                     resolved_method = "POST".to_owned();
                     resolved_path = format!("/channels/{cid}/messages");
                     body_str = serde_json::json!({ "message_reference": msg_ref }).to_string();
                     true
                  } else {
                     false
                  }
               },
               "create_dm" => {
                  let uid = v
                     .get("recipient_id")
                     .or_else(|| v.get("user_id"))
                     .and_then(|x| x.as_str())
                     .unwrap_or("")
                     .trim();
                  if is_valid_snowflake(uid) {
                     resolved_method = "POST".to_owned();
                     resolved_path = "/users/@me/channels".to_owned();
                     body_str = serde_json::json!({ "recipient_id": uid }).to_string();
                     true
                  } else {
                     false
                  }
               },
               "discord_api" => {
                  matches!(resolved_method.as_str(), "POST" | "PUT" | "PATCH" | "DELETE")
                     && is_safe_discord_write_path(&resolved_path)
               },
               _ => false,
            };
            if valid {
               let default_summary = if !resolved_path.is_empty() {
                  format!("{act} ({resolved_method} {resolved_path})")
               } else {
                  format!("{act} ({cid})")
               };
               actions.push(ProposedAction {
                  action:      act.to_owned(),
                  channel_id:  if is_valid_snowflake(cid) { cid.to_owned() } else { String::new() },
                  message_id:  if is_valid_snowflake(mid) { mid.to_owned() } else { String::new() },
                  content:     content.to_owned(),
                  emoji:       emoji.to_owned(),
                  reply_to:    if is_valid_snowflake(reply_to) { reply_to.to_owned() } else { String::new() },
                  file_path:   file_path.to_owned(),
                  thread_name: thread_name.to_owned(),
                  summary:     if summary.is_empty() { default_summary } else { summary.to_owned() },
                  method:      resolved_method,
                  path:        resolved_path,
                  body:        body_str,
               });
            }
         }
         continue;
      }
      display_lines.push(line);
   }

   let display = display_lines.join("\n").trim().to_owned();
   (display, draft, actions)
}

