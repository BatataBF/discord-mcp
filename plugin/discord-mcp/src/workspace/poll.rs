
use crate::sunbird::plugin::{
   host,
   http,
   ui::{
      Component,
      Text,
      TextStyle,
      choose,
      current_place,
      notify,
      toast,
   },
};
use crate::util::{
   parse_assistant_directives,
   truncate_utf8,
   url_encode,
};
use crate::{
   DIGEST_HARD_TIMEOUT_MS,
   MessageTaskStatus,
   Options,
   RecentChannelMessage,
   bridge_request,
   clear_note,
   ct,
   dt,
   fetch_channel_context_rich,
   icon_choice,
   t,
};


use super::*;

pub(super) async fn load_recent_messages_for_picker(filter: &str) {
   let Some(cid) = current_place().channel.map(|c| c.to_string()) else {
      return;
   };
   with_ws(|st| {
      if st.recent_channel_id.as_deref() != Some(cid.as_str()) {
         st.recent_messages.clear();
         st.recent_channel_id = None;
      }
   });
   let needle = filter.trim().to_ascii_lowercase();
   if let Ok((msgs, _)) = fetch_channel_context_rich(&cid, 20).await {
      if current_place().channel.map(|channel| channel.to_string()).as_ref() != Some(&cid) {
         return;
      }
      let filtered: Vec<RecentChannelMessage> = if needle.is_empty() {
         msgs
      } else {
         msgs
            .into_iter()
            .filter(|m| {
               m.author_name.to_ascii_lowercase().contains(&needle)
                  || m.display_content.to_ascii_lowercase().contains(&needle)
            })
            .collect()
      };
      with_ws(|st| {
         st.recent_channel_id = Some(cid);
         st.recent_messages = filtered;
      });
   }
}

pub(super) async fn switch_chat_scope_async(new_scope: &str) {
   let new_scope = if new_scope == "global" { "global" } else { "channel" };
   if with_ws(|st| st.busy() || st.scope == new_scope) {
      render_workspace();
      return;
   }
   let (key, label) = resolve_active_chat_scope(new_scope).await;
   if let Some(turns) = load_chat_history(&key).await {
      with_ws(|st| {
         if !st.busy() {
            st.scope = new_scope.to_owned();
            st.switch_chat_scope(key, label, turns);
         }
      });
   } else {
      toast(ct().offline);
   }
   render_workspace();
}

pub(super) async fn clear_active_chat() {
   if with_ws(|st| st.busy() || st.turns.is_empty()) {
      return;
   }
   let (key, label) = with_ws(|st| (st.scope_key.clone(), st.location_label.clone()));
   let choice = choose(
      Some(ct().clear_question.into()),
      Some(label),
      vec![
         icon_choice(t().btn_cancel, "X"),
         icon_choice(ct().btn_clear, "Trash"),
      ],
   )
   .await;
   if choice != Some(1) || with_ws(|st| st.busy() || st.scope_key != key) {
      return;
   }
   with_ws(|st| st.submitting = true);
   let result = bridge_request(
      http::Method::Delete,
      &format!("/discord/ai-chats/{}", url_encode(&key)),
      None,
   )
   .await;
   with_ws(|st| st.submitting = false);
   if let Err(err) = result {
      toast(truncate_utf8(&err, 140));
      return;
   }
   with_ws(|st| {
      st.turns.clear();
      st.search_query = None;
      st.search_results.clear();
   });
   render_workspace();
   toast(ct().cleared_toast);
}

// ---------------------------------------------------------------------------
// Background Polling Tick (Chat, Message Tasks, Channel Switch Sync)
// ---------------------------------------------------------------------------

pub(crate) async fn poll_workspace_tick(place_changed: bool) {
   let active_cid = current_place().channel.map(|c| c.to_string());
   let active_key = active_cid
      .as_ref()
      .map(|id| format!("channel:{id}"))
      .unwrap_or_else(|| "global".into());

   // The channel picker is local to the visible channel even in global chat.
   if place_changed {
      with_ws(|st| {
         if st.recent_channel_id != active_cid {
            st.reply_target = None;
            st.recent_messages.clear();
            st.recent_channel_id = None;
            st.show_msg_picker = false;
         }
      });
   }

   // Reading a digest never depends on chat history. A failed history request
   // must not reset the chosen topic or remount controls on every timer tick.
   if with_ws(|st| st.ui.is_some() && st.scope == "channel" && !st.busy()
      && (place_changed || (st.view_summary_cid.is_none() && st.scope_key != active_key)))
   {
      let (key, label) = resolve_active_chat_scope("channel").await;
      let turns = load_chat_history(&key).await;
      let redraw = with_ws(|st| {
         if st.ui.is_none() || st.scope != "channel" || st.busy()
            || current_place().channel.map(|id| id.to_string()) != active_cid
         {
            return false;
         }
         let loaded = turns.is_some();
         if let Some(turns) = turns {
            st.switch_chat_scope(key, label, turns);
         }
         if place_changed && st.view_summary_cid.is_some() && st.view_summary_cid != active_cid {
            st.view_summary_cid = active_cid.clone();
            st.summary_section = "all".to_owned();
         }
         place_changed || (loaded && st.view_summary_cid.is_none())
      });
      if redraw {
         render_workspace();
      }
   } else if place_changed && is_open() {
      render_workspace();
   }

   // Poll active Translate / Explain / SummarizeMsg tasks so sidebar updates live!
   let running_msg_tasks: Vec<(String, String, u64)> = MSG_TASKS.with_borrow(|list| {
      list.iter()
         .filter(|t| t.status == MessageTaskStatus::Running)
         .filter_map(|t| Some((t.id.clone(), t.bridge_task_id.clone()?, t.started_at)))
         .collect()
   });
   let mut msg_task_changed = false;
   let now = host::now();
   for (local_id, btid, started_at) in running_msg_tasks {
      if now.saturating_sub(started_at) > DIGEST_HARD_TIMEOUT_MS {
         let cancel_path = format!("/discord/ai-tasks/{}/cancel", url_encode(&btid));
         let _ = bridge_request(http::Method::Post, &cancel_path, None).await;
         let clear_mid = MSG_TASKS.with_borrow_mut(|list| {
            let t = list.iter_mut().find(|x| x.id == local_id)?;
            t.status = MessageTaskStatus::Error;
            t.error = Some(dt().status_timeout.to_owned());
            if t.inline_note_shown {
               t.inline_note_shown = false;
               t.message_id
                  .as_deref()
                  .and_then(|s| s.parse::<u64>().ok())
            } else {
               None
            }
         });
         if let Some(mid) = clear_mid {
            let _ = clear_note(mid);
         }
         msg_task_changed = true;
         continue;
      }
      let poll_path = format!("/discord/ai-tasks/{}", url_encode(&btid));
      if let Ok(raw) = bridge_request(http::Method::Get, &poll_path, None).await {
         if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            let task = val.get("task").unwrap_or(&val);
            match task.get("status").and_then(|v| v.as_str()).unwrap_or("") {
               "done" => {
                  let prov = task.get("provider").and_then(|v| v.as_str()).map(str::to_owned);
                  let res = task.get("result").and_then(|v| v.as_str()).unwrap_or("").to_owned();
                  let mut enriched = MSG_TASKS
                     .with_borrow(|list| {
                        list.iter()
                           .find(|x| x.id == local_id)
                           .map(|t| t.entities.clone())
                     })
                     .unwrap_or_default();
                  crate::enrich_entities_for_text(&res, &mut enriched).await;
                  MSG_TASKS.with_borrow_mut(|list| {
                     if let Some(t) = list.iter_mut().find(|x| x.id == local_id) {
                        t.status = MessageTaskStatus::Done;
                        t.provider = prov;
                        t.result = Some(res);
                        t.entities = enriched;
                        t.error = None;
                     }
                  });
                  msg_task_changed = true;
               },
               "error" => {
                  let err = task
                     .get("error")
                     .and_then(|v| v.as_str())
                     .unwrap_or("AI error")
                     .to_owned();
                  MSG_TASKS.with_borrow_mut(|list| {
                     if let Some(t) = list.iter_mut().find(|x| x.id == local_id) {
                        t.status = MessageTaskStatus::Error;
                        t.error = Some(err);
                     }
                  });
                  msg_task_changed = true;
               },
               _ => {
                  if is_open() && with_ws(|st| st.active_msg_task_id.as_deref() == Some(local_id.as_str())) {
                     msg_task_changed = true;
                  }
               },
            }
         }
      }
   }
   if msg_task_changed && is_open() && with_ws(|st| st.view_summary_cid.is_none()) {
      render_workspace();
   }

   // Poll active Chat task (only copy lightweight identifiers each tick; heavy
   // fields like entities/prompt/context_blob are read only when the task completes).
   let running = with_ws(|st| {
      st.running
         .as_ref()
         .map(|r| (r.run_gen, r.task_id.clone(), r.started_at))
   });
   let Some((run_gen, tid, started_at)) = running else {
      return;
   };

   if now.saturating_sub(started_at) > DIGEST_HARD_TIMEOUT_MS {
      cancel_chat_task().await;
      toast(dt().status_timeout);
      return;
   }

   let poll_path = format!("/discord/ai-tasks/{}", url_encode(&tid));
   let response = bridge_request(http::Method::Get, &poll_path, None).await;
   if !with_ws(|st| {
      st.running
         .as_ref()
         .is_some_and(|run| run.run_gen == run_gen && run.task_id == tid)
   }) {
      return;
   }
   match response {
      Ok(raw) => {
         let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
            return;
         };
         let task = val.get("task").unwrap_or(&val);
         match task.get("status").and_then(|v| v.as_str()).unwrap_or("") {
            "done" => {
               let Some((scope_key, mut entities, run_prompt, mut run_ctx, run_cid, tool_round)) =
                  with_ws(|st| {
                     st.running.as_ref().map(|r| {
                        (
                           r.scope_key.clone(),
                           r.entities.clone(),
                           r.prompt.clone(),
                           r.context_blob.clone(),
                           r.channel_id.clone(),
                           r.tool_round,
                        )
                     })
                  })
               else {
                  return;
               };
               let prov = task.get("provider").and_then(|v| v.as_str()).unwrap_or("AI").to_owned();
               let raw_reply = task.get("result").and_then(|v| v.as_str()).unwrap_or("").to_owned();
               // Autonomous AI tool-calling loop: if the AI emitted `discord-query`
               // blocks, execute them locally against live Discord / SQLite cache and
               // feed the results back to the AI (up to 6 rounds) with zero hardcoded
               // keyword or phrase heuristics.
               let queries = crate::util::parse_discord_queries(&raw_reply);
               if !queries.is_empty() && tool_round < 6 {
                  let results_blob = execute_discord_queries(&queries).await;
                  if !with_ws(|st| {
                     st.running
                        .as_ref()
                        .is_some_and(|run| run.run_gen == run_gen && run.task_id == tid)
                  }) {
                     return;
                  }
                  run_ctx.push_str(&format!(
                     "\n\n=== Autonomous Discord Query Results (round {}) ===\n{}\n\
                     Now use these real Discord results to answer the user (or emit more `discord-query` blocks if you still need more data).\n",
                     tool_round + 1,
                     results_blob
                  ));
                  let opts = Options::load();
                  let next_payload = serde_json::json!({
                     "kind": "ai_chat",
                     "show_note": false,
                     "message_id": "",
                     "channel_id": run_cid,
                     "prompt": run_prompt,
                     "original_content": run_ctx,
                     "provider": opts.ai_provider.trim(),
                     "default_model": opts.ai_model.trim(),
                     "custom_bin": opts.ai_custom_bin.trim(),
                     "custom_args": opts.ai_custom_args,
                     "exec_mode": opts.ai_exec_mode.trim(),
                  });
                  if let Ok(next_raw) = bridge_request(
                     http::Method::Post,
                     "/discord/ai-tasks",
                     Some(&next_payload.to_string()),
                  )
                  .await
                  {
                     if let Some(next_tid) = serde_json::from_str::<serde_json::Value>(&next_raw)
                        .ok()
                        .and_then(|v| v.get("task")?.get("id")?.as_str().map(str::to_owned))
                     {
                        let updated = with_ws(|st| {
                           if !st
                              .running
                              .as_ref()
                              .is_some_and(|run| run.run_gen == run_gen && run.task_id == tid)
                           {
                              return false;
                           }
                           st.running = Some(ChatRunningTask {
                              run_gen,
                              task_id:      next_tid.clone(),
                              scope_key:    scope_key.clone(),
                              started_at:   host::now(),
                              entities,
                              prompt:       run_prompt,
                              context_blob: run_ctx,
                              channel_id:   run_cid,
                              tool_round:   tool_round + 1,
                           });
                           true
                        });
                        if !updated {
                           let _ = bridge_request(
                              http::Method::Post,
                              &format!("/discord/ai-tasks/{}/cancel", url_encode(&next_tid)),
                              None,
                           )
                           .await;
                           return;
                        }
                        render_workspace();
                        return;
                     }
                  }
               }
               // Resolve any extra mention IDs emitted in the reply that weren't in context yet
               crate::enrich_entities_for_text(&raw_reply, &mut entities).await;
               let (display, draft, actions) = parse_assistant_directives(&raw_reply);
               let mapped_actions = actions
                  .into_iter()
                  .map(|a| (a, ChatActionStatus::Pending))
                  .collect();
               let committed = with_ws(|st| {
                  if !st
                     .running
                     .as_ref()
                     .is_some_and(|run| run.run_gen == run_gen && run.task_id == tid)
                  {
                     return None;
                  }
                  st.running = None;
                  st.submitting = true;
                  if st.scope_key == scope_key {
                     st.turns.push(ChatTurn {
                        role:     "assistant".to_owned(),
                        content:  display,
                        provider: Some(prov.clone()),
                        ts:       host::now(),
                        draft,
                        actions:  mapped_actions,
                        entities,
                     });
                  }
                  Some((st.ui.is_some(), st.turns.clone()))
               });
               let Some((panel_open, turns_to_save)) = committed else {
                  return;
               };
               save_chat_history(&scope_key, &turns_to_save).await;
               with_ws(|st| st.submitting = false);
               render_workspace();
               if !panel_open {
                  notify(ct().title, Some(truncate_utf8(&raw_reply, 120)), false);
               }
            },
            "error" => {
               let err = task
                  .get("error")
                  .and_then(|v| v.as_str())
                  .unwrap_or("AI error")
                  .to_owned();
               with_ws(|st| st.running = None);
               render_workspace();
               toast(truncate_utf8(&err, 140));
            },
            "cancelled" => {
               with_ws(|st| st.running = None);
               render_workspace();
            },
            // Preserve hover and focus while the elapsed time changes.
            _ => with_ws(|st| update_status(st)),
         }
      },
      Err(_) => with_ws(|st| {
         if let Some(ui) = &st.ui {
            let _ = ui.status_node.update(&Component::Text(Text {
               value: dt().reconnecting.into(),
               style: TextStyle::Muted,
               color: None,
            }));
         }
      }),
   }
}

// ---------------------------------------------------------------------------
// Unified UI Event Handler for ALL Sidebar Hooks
// ---------------------------------------------------------------------------

