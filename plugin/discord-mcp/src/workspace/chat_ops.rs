
use crate::languages::build_chat_assistant_prompt;
use crate::sunbird::plugin::{
   discord,
   discord_write,
   host,
   http,
   stores,
   ui::{
      current_place,
      toast,
   },
};
use crate::util::{
   collect_mention_ids,
   compose_with_attached_mentions,
   is_channel_blocked,
   is_safe_ai_query_path,
   is_safe_discord_write_path,
   is_safe_readonly_sql,
   path_hits_blocked_channel,
   truncate_utf8,
   url_encode,
};
use crate::{
   Options,
   ResolvedEntities,
   active_language,
   bridge_request,
   ct,
   dt,
   fetch_channel_context_rich,
   resolve_channel_context,
   t,
};


use super::*;

pub(super) async fn build_discord_directory_context() -> Option<String> {
   let mut out = String::from("=== Discord Environment Directory ===\n");
   if let Some(me) = host::current_user() {
      out.push_str(&format!("- Signed-in user ID: {me} (<@{me}>)\n"));
   }
   let place = current_place();
   if let Some(gid) = place.guild {
      out.push_str(&format!("- Active guild ID: {gid}\n"));
   }
   if let Some(cid) = place.channel {
      out.push_str(&format!("- Active channel ID: {cid} (<#{cid}>)\n"));
   }
   if let Ok(rows) = stores::sql(
      "SELECT k, json_extract(CAST(v AS TEXT), '$.properties.name'), json_extract(CAST(v AS TEXT), '$.name') FROM guilds LIMIT 120".to_owned(),
      Vec::new(),
   )
   .await
   {
      let mut guilds = Vec::new();
      for row in rows.rows {
         let Some(k) = cell_text(row.first()) else { continue };
         let gid = k.trim_start_matches('0');
         let name = cell_text(row.get(1))
            .filter(|s| !s.trim().is_empty())
            .or_else(|| cell_text(row.get(2)).filter(|s| !s.trim().is_empty()));
         if !gid.is_empty() {
            if let Some(gname) = name {
               guilds.push(format!("  - {gname} (guild_id: {gid})"));
            }
         }
      }
      if !guilds.is_empty() {
         out.push_str("- Accessible servers:\n");
         for g in guilds {
            out.push_str(&g);
            out.push('\n');
         }
      }
   }
   out.push('\n');
   Some(out)
}

/// Compacts verbose Discord REST JSON (guild `/messages/search` or channel
/// `/messages` arrays) into dense, lossless lines so a full 25-50 message page
/// fits comfortably without truncation.
pub(super) fn compact_discord_json(body: &str) -> Option<String> {
   let val: serde_json::Value = serde_json::from_str(body).ok()?;
   fn fmt_msg(m: &serde_json::Value) -> Option<String> {
      let ts = m.get("timestamp").and_then(|v| v.as_str())?;
      let ts_short = truncate_utf8(ts, 19);
      let author = m.get("author")?;
      let uname = author.get("username").and_then(|v| v.as_str()).unwrap_or("?");
      let uid = author.get("id").and_then(|v| v.as_str()).unwrap_or("?");
      let cid = m.get("channel_id").and_then(|v| v.as_str()).unwrap_or("?");
      let content = m.get("content").and_then(|v| v.as_str()).unwrap_or("").replace('\n', " ↵ ");
      let mut line = format!("[{ts_short}] {uname} (<@{uid}>) in <#{cid}>: {content}");
      if let Some(atts) = m.get("attachments").and_then(|v| v.as_array()) {
         if !atts.is_empty() {
            let names: Vec<String> = atts
               .iter()
               .filter_map(|a| {
                  let fn_ = a.get("filename").and_then(|v| v.as_str())?;
                  let w = a.get("width").and_then(|v| v.as_u64());
                  let h = a.get("height").and_then(|v| v.as_u64());
                  Some(match (w, h) {
                     (Some(w), Some(h)) => format!("{fn_} ({w}x{h})"),
                     _ => fn_.to_owned(),
                  })
               })
               .collect();
            if !names.is_empty() {
               line.push_str(&format!(" [atts: {}]", names.join(", ")));
            }
         }
      }
      Some(line)
   }
   // Guild search response: {"total_results": N, "messages": [[...], ...]}
   if let Some(groups) = val.get("messages").and_then(|v| v.as_array()) {
      let total = val.get("total_results").and_then(|v| v.as_u64()).unwrap_or(0);
      let mut out = format!("total_results={total}\n");
      for grp in groups {
         if let Some(arr) = grp.as_array() {
            for m in arr {
               if m.get("hit").and_then(|v| v.as_bool()).unwrap_or(true) {
                  if let Some(line) = fmt_msg(m) {
                     out.push_str(&line);
                     out.push('\n');
                  }
               }
            }
         }
      }
      return Some(out);
   }
   // Channel messages array: [{"id": ..., "author": ..., ...}, ...]
   if let Some(arr) = val.as_array() {
      if arr.first().and_then(|m| m.get("author")).is_some() {
         let mut out = format!("count={}\n", arr.len());
         for m in arr {
            if let Some(line) = fmt_msg(m) {
               out.push_str(&line);
               out.push('\n');
            }
         }
         return Some(out);
      }
   }
   None
}

/// Executes autonomous read-only `discord-query` blocks emitted by the AI
/// against live Discord REST GET endpoints or Phoenix's local SQLite cache.
pub(super) async fn execute_discord_queries(queries: &[crate::util::DiscordQuery]) -> String {
   let blocked_csv = Options::load().blocked_digest_channels;
   let blocked_ids: Vec<String> = blocked_csv
      .split(|c: char| c == ',' || c.is_whitespace())
      .map(str::trim)
      .filter(|s| !s.is_empty())
      .map(str::to_owned)
      .collect();
   let mut out = String::new();
   for (idx, q) in queries.iter().take(10).enumerate() {
      if out.len() > 48_000 {
         break;
      }
      match q.method.as_str() {
         "GET" => {
            out.push_str(&format!("--- Query #{} GET {} ---\n", idx + 1, q.path));
            if !is_safe_ai_query_path(&q.path) {
               out.push_str("Blocked: unsafe or unsupported Discord API read path\n\n");
               continue;
            }
            if path_hits_blocked_channel(&q.path, &blocked_csv) {
               out.push_str("Blocked: channel is excluded in plugin settings\n\n");
               continue;
            }
            match discord::get(q.path.clone()).await {
               Ok(resp) => {
                  let compact = compact_discord_json(&resp.body);
                  let payload = compact.as_deref().unwrap_or(&resp.body);
                  let snippet = truncate_utf8(payload, 14_000);
                  out.push_str(&format!("HTTP {}\n{}\n\n", resp.status, snippet));
               },
               Err(e) => out.push_str(&format!("Error: {e:?}\n\n")),
            }
         },
         "SQL" => {
            out.push_str(&format!("--- Query #{} SQL ---\n", idx + 1));
            if !is_safe_readonly_sql(&q.sql) {
               out.push_str("Blocked: only a single read-only SELECT query is allowed\n\n");
               continue;
            }
            if blocked_ids.iter().any(|id| {
               let padded = format!("{id:0>20}");
               q.sql.contains(id.as_str()) || q.sql.contains(padded.as_str())
            }) {
               out.push_str("Blocked: query references an excluded channel\n\n");
               continue;
            }
            match stores::sql(q.sql.clone(), Vec::new()).await {
               Ok(rows) => {
                  let mut lines = Vec::new();
                  for row in rows.rows.iter().take(80) {
                     let cols: Vec<String> = row
                        .iter()
                        .map(|c| cell_text(Some(c)).unwrap_or_default())
                        .collect();
                     lines.push(cols.join(" | "));
                  }
                  let body = lines.join("\n");
                  out.push_str(&format!(
                     "Rows: {}\n{}\n\n",
                     rows.rows.len(),
                     truncate_utf8(&body, 14_000)
                  ));
               },
               Err(e) => out.push_str(&format!("SQL Error: {e}\n\n")),
            }
         },
         _ => {},
      }
   }
   out
}
pub(super) async fn send_chat_message(explicit_text: Option<String>) {
   if with_ws(|st| st.busy()) {
      return;
   }
   let active_cid = current_place().channel.map(|c| c.to_string());
   let active_key = active_cid
      .as_ref()
      .map(|id| format!("channel:{id}"))
      .unwrap_or_else(|| "global".into());
   if with_ws(|st| st.scope == "channel" && st.scope_key != active_key) {
      let (key, label) = resolve_active_chat_scope("channel").await;
      let turns = load_chat_history(&key).await.unwrap_or_default();
      with_ws(|st| st.switch_chat_scope(key, label, turns));
   }

   let chat_depth = Options::load().chat_context_depth;
   let (user_text_raw, attachments, scope, include_context, scope_key, location_label, prior_turns, reply_target) =
      with_ws(|st| {
         let text = explicit_text.unwrap_or_else(|| {
            compose_with_attached_mentions(&st.input_text, &st.composer_mentions)
         });
         (
            text.trim().to_owned(),
            st.composer_attachments.clone(),
            st.scope.clone(),
            st.include_context,
            st.scope_key.clone(),
            st.location_label.clone(),
            st.turns.clone(),
            st.reply_target.clone(),
         )
      });

   if user_text_raw.is_empty() && attachments.is_empty() {
      return;
   }
   let lang = active_language();
   let user_text = if user_text_raw.is_empty() {
      if lang.code.starts_with("es") {
         "Analiza los archivos adjuntos.".to_owned()
      } else {
         "Analyze the attached files.".to_owned()
      }
   } else {
      user_text_raw.clone()
   };
   let display_user_turn = if attachments.is_empty() {
      user_text.clone()
   } else {
      let files_line = attachments
         .iter()
         .map(|a| format!("`{}` ({})", a.name, format_attach_size(a.size)))
         .collect::<Vec<_>>()
         .join(" · ");
      if user_text_raw.is_empty() {
         format!("📎 {files_line}")
      } else {
         format!("{user_text}\n📎 {files_line}")
      }
   };

   let retry = prior_turns
      .last()
      .is_some_and(|turn| turn.role == "user" && turn.content == user_text);
   let prior_turns = &prior_turns[..prior_turns.len() - usize::from(retry)];
   let now = host::now();

   let mut user_entities = ResolvedEntities::default();
   crate::enrich_entities_for_text(&user_text, &mut user_entities).await;
   let (u_ids, c_ids, r_ids) = collect_mention_ids(&user_text);
   for u in &u_ids {
      if !user_entities.cached_users.iter().any(|x| x == u) {
         user_entities.cached_users.push(u.clone());
      }
   }
   for c in &c_ids {
      if !user_entities.cached_channels.iter().any(|x| x == c) {
         user_entities.cached_channels.push(c.clone());
      }
   }
   for r in &r_ids {
      if !user_entities.cached_roles.iter().any(|x| x == r) {
         user_entities.cached_roles.push(r.clone());
      }
   }

   let updated_turns = with_ws(|st| {
      st.submitting = true;
      st.page = 0;
      st.ac_kind = None;
      st.ac_items.clear();
      st.show_msg_picker = false;
      st.composer_attachments.clear();
      if !retry || st.input_text.trim() == user_text_raw {
         st.input_text.clear();
         st.composer_mentions.clear();
         if let Some(ui) = &st.ui {
            ui.input_node.set_input("");
         }
      }
      if retry {
         st.turns.pop();
      }
      st.turns.push(ChatTurn {
         role:     "user".to_owned(),
         content:  display_user_turn.clone(),
         provider: None,
         ts:       now,
         draft:    None,
         actions:  Vec::new(),
         entities: user_entities,
      });
      if st.turns.len() > 40 {
         let drop_n = st.turns.len() - 40;
         st.turns.drain(..drop_n);
      }
      st.turns.clone()
   });
   render_workspace();
   save_chat_history(&scope_key, &updated_turns).await;

   let opts = Options::load();

   // Fetch rich channel context plus any explicitly referenced channels or DMs.
   let mut context_blob = String::new();
   let mut has_channel_context = false;
   let mut turn_entities = ResolvedEntities::default();

   if include_context {
      // If user explicitly tagged other channels or DM chats (`<#cid>`), pull their messages too!
      let extra_channels: Vec<String> = c_ids
         .iter()
         .filter(|cid| {
            active_cid.as_deref() != Some(cid.as_str())
               && !is_channel_blocked(cid, &opts.blocked_digest_channels)
         })
         .take(2)
         .cloned()
         .collect();
      for ecid in extra_channels {
         if let Ok((emsgs, eent)) = fetch_channel_context_rich(&ecid, 20).await {
            if !emsgs.is_empty() {
               has_channel_context = true;
               let (cname, _, gname) = resolve_channel_context(&ecid).await;
               let hdr = match gname {
                  Some(g) => format!("#{cname} · {g}"),
                  None => cname,
               };
               context_blob.push_str(&format!("=== Referenced Discord chat {hdr} (<#{ecid}>) ===\n"));
               for m in &emsgs {
                  let line = format!(
                     "[{} | id:{}] @{}: {}\n",
                     m.ts,
                     m.id,
                     m.author_name,
                     truncate_utf8(&m.display_content, 800)
                  );
                  if context_blob.len() + line.len() > 20_000 {
                     break;
                  }
                  context_blob.push_str(&line);
               }
               context_blob.push('\n');
               for p in eent.users {
                  if !turn_entities.users.iter().any(|(k, _)| k == &p.0) {
                     turn_entities.users.push(p);
                  }
               }
               for id in eent.cached_users {
                  if !turn_entities.cached_users.iter().any(|x| x == &id) {
                     turn_entities.cached_users.push(id);
                  }
               }
               for p in eent.channels {
                  if !turn_entities.channels.iter().any(|(k, _)| k == &p.0) {
                     turn_entities.channels.push(p);
                  }
               }
               for id in eent.cached_channels {
                  if !turn_entities.cached_channels.iter().any(|x| x == &id) {
                     turn_entities.cached_channels.push(id);
                  }
               }
               for m in eent.media {
                  if !turn_entities.media.iter().any(|x| x.url == m.url) {
                     turn_entities.media.push(m);
                  }
               }
            }
         }
      }

      // Always provide pure, language-agnostic Discord metadata (signed-in user,
      // active place, accessible servers) so the AI can understand ANY intent in
      // ANY language and autonomously query Discord via `discord-query` blocks.
      if let Some(dir_blob) = build_discord_directory_context().await {
         has_channel_context = true;
         context_blob.push_str(&dir_blob);
      }
      if scope != "global" {
         if let Some(ref cid) = active_cid {
            if !is_channel_blocked(cid, &opts.blocked_digest_channels) {
               if let Ok((msgs, entities)) = fetch_channel_context_rich(cid, chat_depth).await {
                  if !msgs.is_empty() {
                     has_channel_context = true;
                     with_ws(|st| {
                        st.recent_channel_id = Some(cid.clone());
                        st.recent_messages = msgs.clone();
                     });
                     if !entities.users.is_empty() {
                        context_blob.push_str("=== Users (use <@id> without backticks or @name) ===\n");
                        for (uid, uname) in entities.users.iter().take(40) {
                           context_blob.push_str(&format!("- @{uname} = <@{uid}>\n"));
                        }
                        context_blob.push('\n');
                     }
                     if !entities.channels.is_empty() {
                        context_blob.push_str("=== Channels ===\n");
                        for (ch_id, cname) in entities.channels.iter().take(20) {
                           context_blob.push_str(&format!("- #{cname} = <#{ch_id}>\n"));
                        }
                        context_blob.push('\n');
                     }
                     if !entities.roles.is_empty() {
                        context_blob.push_str("=== Roles ===\n");
                        for (rid, rname) in entities.roles.iter().take(20) {
                           context_blob.push_str(&format!("- @{rname} = <@&{rid}>\n"));
                        }
                        context_blob.push('\n');
                     }
                     context_blob.push_str("=== Recent Discord messages in active chat ===\n");
                     for m in &msgs {
                        let reply_prefix = match (&m.reply_to_author, &m.reply_to_snippet) {
                           (Some(ra), Some(rs)) => format!(" (replying to @{ra}: \"{}\")", truncate_utf8(rs, 60)),
                           _ => String::new(),
                        };
                        let line = format!(
                           "[{} | id:{}] @{}{}: {}\n",
                           m.ts,
                           m.id,
                           m.author_name,
                           reply_prefix,
                           truncate_utf8(&m.display_content, 1_000)
                        );
                        if context_blob.len() + line.len() > 42_000 {
                           break;
                        }
                        context_blob.push_str(&line);
                     }
                     context_blob.push('\n');
                     for p in entities.users {
                        if !turn_entities.users.iter().any(|(k, _)| k == &p.0) {
                           turn_entities.users.push(p);
                        }
                     }
                     for id in entities.cached_users {
                        if !turn_entities.cached_users.iter().any(|x| x == &id) {
                           turn_entities.cached_users.push(id);
                        }
                     }
                     for p in entities.channels {
                        if !turn_entities.channels.iter().any(|(k, _)| k == &p.0) {
                           turn_entities.channels.push(p);
                        }
                     }
                     for id in entities.cached_channels {
                        if !turn_entities.cached_channels.iter().any(|x| x == &id) {
                           turn_entities.cached_channels.push(id);
                        }
                     }
                     for p in entities.roles {
                        if !turn_entities.roles.iter().any(|(k, _)| k == &p.0) {
                           turn_entities.roles.push(p);
                        }
                     }
                     for id in entities.cached_roles {
                        if !turn_entities.cached_roles.iter().any(|x| x == &id) {
                           turn_entities.cached_roles.push(id);
                        }
                     }
                     for m in entities.media {
                        if !turn_entities.media.iter().any(|x| x.url == m.url) {
                           turn_entities.media.push(m);
                        }
                     }
                  }
               }
            }
         }
      }
   }

   if let Some(ref target) = reply_target {
      let active_blocked = active_cid
         .as_deref()
         .is_some_and(|cid| is_channel_blocked(cid, &opts.blocked_digest_channels));
      if !active_blocked {
         context_blob.push_str("=== Highlighted Discord message selected by user ===\n");
         context_blob.push_str(&format!(
            "[{} | id:{}] @{}: {}\n\n",
            target.ts, target.id, target.author_name, target.display_content
         ));
      }
   }

   if !prior_turns.is_empty() {
      context_blob.push_str("=== Previous conversation with user ===\n");
      let start = prior_turns.len().saturating_sub(10);
      for turn in &prior_turns[start..] {
         let who = if turn.role == "user" { "User" } else { "Assistant" };
         let snippet = truncate_utf8(&turn.content, 1_500);
         context_blob.push_str(&format!("{who}: {snippet}\n\n"));
      }
   }
   context_blob.push_str("=== Latest user message ===\n");
   context_blob.push_str(&user_text);

   let prompt = build_chat_assistant_prompt(
      lang,
      &location_label,
      active_cid.as_deref(),
      has_channel_context,
   );
   let active_cid_str = active_cid.unwrap_or_default();
   let attachments_json: Vec<serde_json::Value> = attachments
      .iter()
      .map(|a| {
         serde_json::json!({
            "path": a.path,
            "name": a.name,
            "kind": a.kind,
         })
      })
      .collect();
   let payload = serde_json::json!({
      "kind": "ai_chat",
      "show_note": false,
      "message_id": "",
      "channel_id": active_cid_str,
      "prompt": prompt,
      "original_content": context_blob,
      "attachments": attachments_json,
      "provider": opts.ai_provider.trim(),
      "default_model": opts.ai_model.trim(),
      "custom_bin": opts.ai_custom_bin.trim(),
      "custom_args": opts.ai_custom_args,
      "exec_mode": opts.ai_exec_mode.trim(),
   });

   let response = bridge_request(http::Method::Post, "/discord/ai-tasks", Some(&payload.to_string())).await;
   with_ws(|st| st.submitting = false);
   match response {
      Ok(raw) => {
         let tid = serde_json::from_str::<serde_json::Value>(&raw)
            .ok()
            .and_then(|v| v.get("task")?.get("id")?.as_str().map(str::to_owned));
         if let Some(task_id) = tid {
            with_ws(|st| {
               st.run_gen = st.run_gen.wrapping_add(1).max(1);
               let run_gen = st.run_gen;
               st.running = Some(ChatRunningTask {
                  run_gen,
                  task_id,
                  scope_key: scope_key.clone(),
                  started_at: host::now(),
                  entities: turn_entities,
                  prompt,
                  context_blob,
                  channel_id: active_cid_str,
                  tool_round: 0,
               });
            });
         } else {
            toast(dt().failed);
         }
         render_workspace();
      },
      Err(err) => {
         let clean = err
            .find('{')
            .and_then(|pos| serde_json::from_str::<serde_json::Value>(&err[pos..]).ok())
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_owned))
            .unwrap_or(err);
         toast(truncate_utf8(&clean, 140));
         render_workspace();
      },
   }
}

pub(super) async fn cancel_chat_task() {
   let tid = with_ws(|st| st.running.take().map(|r| r.task_id));
   render_workspace();
   if let Some(task_id) = tid {
      let _ = bridge_request(
         http::Method::Post,
         &format!("/discord/ai-tasks/{}/cancel", url_encode(&task_id)),
         None,
      )
      .await;
   }
}

pub(super) async fn open_message_picker() {
   if current_place().channel.is_none() { return; }
   with_ws(|st| {
      st.show_msg_picker = true;
      st.ac_kind = None;
      st.ac_query.clear();
      st.ac_items.clear();
   });
   load_recent_messages_for_picker("").await;
   render_workspace();
}

pub(super) async fn pick_and_attach_files() {
   if with_ws(|st| st.picking_files) {
      return;
   }
   with_ws(|st| {
      st.picking_files = true;
   });
   render_workspace();

   let title = ct().upload_file;
   let body = serde_json::json!({
      "title": title,
      "multiple": true,
   });
   let res = bridge_request(http::Method::Post, "/files/pick", Some(&body.to_string())).await;
   with_ws(|st| st.picking_files = false);
   match res {
      Ok(raw) => {
         if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(arr) = v.get("files").and_then(|x| x.as_array()) {
               let mut added = 0usize;
               with_ws(|st| {
                  for item in arr {
                     let Some(path) = item.get("path").and_then(|x| x.as_str()) else {
                        continue;
                     };
                     if st.composer_attachments.iter().any(|a| a.path == path) {
                        continue;
                     }
                     let name = item
                        .get("name")
                        .and_then(|x| x.as_str())
                        .unwrap_or("file")
                        .to_owned();
                     let size = item.get("size").and_then(|x| x.as_u64()).unwrap_or(0);
                     let kind = item
                        .get("kind")
                        .and_then(|x| x.as_str())
                        .unwrap_or("file")
                        .to_owned();
                     if st.composer_attachments.len() < 8 {
                        st.composer_attachments.push(ComposerAttachment {
                           path: path.to_owned(),
                           name,
                           size,
                           kind,
                        });
                        added += 1;
                     }
                  }
               });
               if added > 0 {
                  render_workspace();
                  return;
               }
            }
         }
         render_workspace();
      },
      Err(err) => {
         let clean = err
            .find('{')
            .and_then(|pos| serde_json::from_str::<serde_json::Value>(&err[pos..]).ok())
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_owned))
            .unwrap_or(err);
         toast(truncate_utf8(&clean, 140));
         render_workspace();
      },
   }
}

pub(super) async fn execute_confirmed_action(turn_idx: usize, act_idx: usize) {
   let Some((act, ts)) = with_ws(|st| {
      if st.busy() {
         return None;
      }
      let turn = st.turns.get_mut(turn_idx)?;
      let (act, status) = turn.actions.get_mut(act_idx)?;
      if !matches!(status, ChatActionStatus::Pending) {
         return None;
      }
      *status = ChatActionStatus::Sending;
      Some((act.clone(), turn.ts))
   }) else {
      return;
   };
   render_workspace();

   let blocked_csv = Options::load().blocked_digest_channels;
   let action_blocked = (!act.channel_id.is_empty()
      && is_channel_blocked(&act.channel_id, &blocked_csv))
      || (!act.path.is_empty() && path_hits_blocked_channel(&act.path, &blocked_csv));
   let (success, status_msg) = if action_blocked {
      (false, t().err_channel_blocked.to_owned())
   } else {
      match act.action.as_str() {
      "send_message" => {
         let mut body = serde_json::json!({ "content": act.content });
         if !act.reply_to.is_empty() {
            body["message_reference"] = serde_json::json!({ "message_id": act.reply_to });
         }
         match discord_write::send(discord_write::Write {
            method: discord_write::WriteMethod::Post,
            path:   format!("/channels/{}/messages", act.channel_id),
            body:   Some(body.to_string()),
         })
         .await
         {
            Ok(r) if (200..300).contains(&r.status) => (true, ct().action_done.to_owned()),
            Ok(r) => (false, format!("HTTP {}", r.status)),
            Err(e) => (false, format!("Error · {e:?}")),
         }
      },
      "react" => match discord_write::send(discord_write::Write {
         method: discord_write::WriteMethod::Put,
         path:   format!(
            "/channels/{}/messages/{}/reactions/{}/@me",
            act.channel_id,
            act.message_id,
            url_encode(&act.emoji)
         ),
         body:   None,
      })
      .await
      {
         Ok(r) if (200..300).contains(&r.status) => (true, ct().action_done.to_owned()),
         Ok(r) => (false, format!("HTTP {}", r.status)),
         Err(e) => (false, format!("Error · {e:?}")),
      },
      "edit_message" => match discord_write::send(discord_write::Write {
         method: discord_write::WriteMethod::Patch,
         path:   format!("/channels/{}/messages/{}", act.channel_id, act.message_id),
         body:   Some(serde_json::json!({ "content": act.content }).to_string()),
      })
      .await
      {
         Ok(r) if (200..300).contains(&r.status) => (true, ct().action_done.to_owned()),
         Ok(r) => (false, format!("HTTP {}", r.status)),
         Err(e) => (false, format!("Error · {e:?}")),
      },
      "delete_message" => match discord_write::send(discord_write::Write {
         method: discord_write::WriteMethod::Delete,
         path:   format!("/channels/{}/messages/{}", act.channel_id, act.message_id),
         body:   None,
      })
      .await
      {
         Ok(r) if (200..300).contains(&r.status) => (true, ct().action_done.to_owned()),
         Ok(r) => (false, format!("HTTP {}", r.status)),
         Err(e) => (false, format!("Error · {e:?}")),
      },
      "pin_message" => match discord_write::send(discord_write::Write {
         method: discord_write::WriteMethod::Put,
         path:   format!("/channels/{}/pins/{}", act.channel_id, act.message_id),
         body:   None,
      })
      .await
      {
         Ok(r) if (200..300).contains(&r.status) => (true, ct().action_done.to_owned()),
         Ok(r) => (false, format!("HTTP {}", r.status)),
         Err(e) => (false, format!("Error · {e:?}")),
      },
      "upload_file" => {
         let payload = serde_json::json!({
            "file": act.file_path,
            "content": act.content,
         });
         match bridge_request(
            http::Method::Post,
            &format!("/discord/channels/{}/upload", url_encode(&act.channel_id)),
            Some(&payload.to_string()),
         )
         .await
         {
            Ok(_) => (true, ct().action_done.to_owned()),
            Err(e) => (false, truncate_utf8(&e, 100).to_owned()),
         }
      },
      "create_thread" => {
         let path = if !act.message_id.is_empty() {
            format!("/channels/{}/messages/{}/threads", act.channel_id, act.message_id)
         } else {
            format!("/channels/{}/threads", act.channel_id)
         };
         let mut body = serde_json::json!({
            "name": act.thread_name,
            "type": 11,
         });
         if act.message_id.is_empty() && !act.content.is_empty() {
            body["message"] = serde_json::json!({ "content": act.content });
         }
         match discord_write::send(discord_write::Write {
            method: discord_write::WriteMethod::Post,
            path,
            body:   Some(body.to_string()),
         })
         .await
         {
            Ok(r) if (200..300).contains(&r.status) => (true, ct().action_done.to_owned()),
            Ok(r) => (false, format!("HTTP {}", r.status)),
            Err(e) => (false, format!("Error · {e:?}")),
         }
      },
      "remove_reaction" => match discord_write::send(discord_write::Write {
         method: discord_write::WriteMethod::Delete,
         path:   format!(
            "/channels/{}/messages/{}/reactions/{}/@me",
            act.channel_id,
            act.message_id,
            url_encode(&act.emoji)
         ),
         body:   None,
      })
      .await
      {
         Ok(r) if (200..300).contains(&r.status) => (true, ct().action_done.to_owned()),
         Ok(r) => (false, format!("HTTP {}", r.status)),
         Err(e) => (false, format!("Error · {e:?}")),
      },
      "unpin_message" => match discord_write::send(discord_write::Write {
         method: discord_write::WriteMethod::Delete,
         path:   format!("/channels/{}/pins/{}", act.channel_id, act.message_id),
         body:   None,
      })
      .await
      {
         Ok(r) if (200..300).contains(&r.status) => (true, ct().action_done.to_owned()),
         Ok(r) => (false, format!("HTTP {}", r.status)),
         Err(e) => (false, format!("Error · {e:?}")),
      },
      "discord_api" | "create_poll" | "forward_message" | "create_dm" => {
         if !is_safe_discord_write_path(&act.path) {
            (false, "Blocked API path".to_owned())
         } else {
            let write_method = match act.method.as_str() {
               "POST" => Some(discord_write::WriteMethod::Post),
               "PUT" => Some(discord_write::WriteMethod::Put),
               "PATCH" => Some(discord_write::WriteMethod::Patch),
               "DELETE" => Some(discord_write::WriteMethod::Delete),
               _ => None,
            };
            match write_method {
               Some(method) => {
                  let body = (!act.body.is_empty()).then(|| act.body.clone());
                  match discord_write::send(discord_write::Write {
                     method,
                     path: act.path.clone(),
                     body,
                  })
                  .await
                  {
                     Ok(r) if (200..300).contains(&r.status) => (true, ct().action_done.to_owned()),
                     Ok(r) => (false, format!("HTTP {}", r.status)),
                     Err(e) => (false, format!("Error · {e:?}")),
                  }
               },
               None => (false, format!("Unsupported method: {}", act.method)),
            }
         }
      },
      other => (false, format!("Unsupported action: {other}")),
      }
   };

   with_ws(|st| {
      if let Some(turn) = st.turns.get_mut(turn_idx).filter(|turn| turn.ts == ts) {
         if let Some((_, status)) = turn.actions.get_mut(act_idx) {
            *status = if success {
               ChatActionStatus::Executed(status_msg.clone())
            } else {
               ChatActionStatus::Pending
            };
         }
      }
   });
   toast(&status_msg);
   render_workspace();
}

// ---------------------------------------------------------------------------
// Helpers: recent messages picker, scope switch, clear chat
// ---------------------------------------------------------------------------

