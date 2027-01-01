
use crate::languages::{
   DEFAULT_LANG_CODE,
   DEFAULT_TRANSLATE_LANG_CODE,
   build_explain_prompt,
   build_summary_prompt,
   build_translate_prompt,
   resolve_language,
};
use crate::sunbird::plugin::ui::{
      Gesture,
      choose,
      copy,
      current_place,
      insert_composer,
      open_image,
      open_url,
      set_floating_panel,
      start_gesture,
      toast,
   };
use crate::util::{
   TriggerKind,
   apply_autocomplete_pick,
   is_safe_http_url,
   is_safe_jump_url,
   strip_trigger_from_input,
};
use crate::{
   DIGESTS,
   DigestStatus,
   Hook,
   MessageTaskKind,
   MessageTaskRequest,
   RecentChannelMessage,
   cancel_channel_digest,
   ct,
   dismiss_channel_digest,
   dt,
   icon_choice,
   start_channel_digest_with_limit,
   submit_message_task,
   t,
};


use super::*;

pub(crate) async fn handle_ui_event(
   tag: Hook,
   event: crate::UiEvent,
) -> bool {
   use crate::UiEvent;
   match (tag, event) {
      (Hook::ChatToggleBtn, UiEvent::Press) | (Hook::ChatShortcut, UiEvent::Press) => {
         toggle_or_open_workspace().await;
      },
      (Hook::WsPanel, UiEvent::Dismissed) => {
         with_ws(|st| st.ui = None);
      },
      (Hook::WsDockToggle, UiEvent::Press) => {
         if !crate::runtime_caps().docked_sidebar {
            return true;
         }
         with_ws(|st| {
            let next = !st.effective_docked();
            st.docked = next;
            st.user_dock_pref = Some(next);
            let look = st.panel_look();
            if let Some(ui) = &st.ui {
               let _ = set_floating_panel(&ui.mounted, look);
            }
         });
         render_workspace();
      },
      (Hook::WsHeaderAction, UiEvent::Press) => {
         let summary_cid = with_ws(|st| st.view_summary_cid.clone());
         if let Some(cid) = summary_cid {
            with_ws(|st| st.summary_section = "all".into());
            repeat_digest(cid).await;
         } else {
            clear_active_chat().await;
         }
      },
      (Hook::WsInput, UiEvent::Input(val)) => {
         with_ws(|st| {
            let was_ready = can_submit(st);
            st.input_text = val.clone();
            if was_ready != can_submit(st) {
               if let Some(ui) = &st.ui {
                  let _ = ui.send_btn.update(&send_control(st));
               }
            }
         });
         update_autocomplete_for_input(&val).await;
      },
      (Hook::WsInput, UiEvent::Submit(val)) => {
         if with_ws(|st| st.view_summary_cid.is_some() || st.busy()) {
            return true;
         }
         let has_ac = with_ws(|st| !st.ac_items.is_empty());
         if has_ac {
            handle_ws_action(WsActionKind::PickAutocomplete(0)).await;
         } else {
            dispatch_composer_submit(Some(val)).await;
         }
      },
      (Hook::WsSubmitShortcut, UiEvent::Press) => {
         if with_ws(|st| st.ui.is_some() && st.view_summary_cid.is_none() && !st.busy() && can_submit(st)) {
            dispatch_composer_submit(None).await;
         }
      },
      (Hook::WsSend, UiEvent::Press) => {
         if with_ws(|st| st.running.is_some()) {
            cancel_chat_task().await;
         } else if with_ws(|st| !st.busy() && can_submit(st)) {
            dispatch_composer_submit(None).await;
         }
      },
      (Hook::WsAttachBtn, UiEvent::Press) => {
         // Hosts without button popovers deliver the trigger press directly.
         let labels = ct();
         let mut choices = vec![icon_choice(labels.upload_file, "FileUp")];
         if current_place().channel.is_some() {
            choices.push(icon_choice(labels.attach_message, "Quote"));
         }
         match choose(Some(labels.attachments.into()), None, choices).await {
            Some(0) => pick_and_attach_files().await,
            Some(1) => open_message_picker().await,
            _ => {},
         }
      },
      (Hook::WsAttachUpload, UiEvent::Press) => pick_and_attach_files().await,
      (Hook::WsAttachMsg, UiEvent::Press) => open_message_picker().await,
      (Hook::WsContextToggle, UiEvent::Press) => {
         let next = with_ws(|st| !st.include_context);
         let blocked = with_ws(|st| st.scope != "global") && active_channel_blocked();
         if next && blocked {
            with_ws(|st| st.include_context = false);
            toast(t().err_channel_blocked);
         } else {
            with_ws(|st| st.include_context = next);
         }
         with_ws(update_composer_chrome);
      },
      (Hook::WsQuickSummarize, UiEvent::Press) => trigger_quick_summarize().await,
      (Hook::WsQuickTranslate, UiEvent::Press) => trigger_quick_translate().await,
      (Hook::WsQuickExplain, UiEvent::Press) => trigger_quick_explain().await,
      (Hook::WsPickMsgToggle, UiEvent::Press) => {
         if with_ws(|st| st.show_msg_picker) {
            with_ws(|st| st.show_msg_picker = false);
            render_workspace();
         } else {
            open_message_picker().await;
         }
      },
      (Hook::WsCmdToggle, UiEvent::Press) => {
         let already = with_ws(|st| st.ac_kind == Some(TriggerKind::Slash) && !st.ac_items.is_empty());
         if already {
            with_ws(|st| {
               st.ac_kind = None;
               st.ac_items.clear();
            });
            render_workspace();
         } else {
            update_autocomplete_for_input("/").await;
         }
      },
      (Hook::WsClearReply, UiEvent::Press) => {
         with_ws(|st| st.reply_target = None);
         render_workspace();
      },
      (Hook::WsClearMentions, UiEvent::Press) => {
         with_ws(|st| st.composer_mentions.clear());
         render_workspace();
      },
      (Hook::WsSummarySectionSelect, UiEvent::Input(sec)) => {
         if with_ws(|st| st.view_summary_cid.is_some() && st.summary_section != sec) {
            with_ws(|st| st.summary_section = sec);
            render_workspace();
         }
      },
      (Hook::WsLink(idx), UiEvent::Press) => {
         let target = with_ws(|st| st.links.get(usize::from(idx)).cloned());
         if let Some((u, is_image)) = target {
            if is_safe_http_url(&u, false) {
               if is_image {
                  if open_image(&u).is_err() {
                     let _ = open_url(&u);
                  }
               } else {
                  let _ = open_url(&u);
               }
            }
         }
      },
      (Hook::WsAction(idx), UiEvent::Press) => {
         let act = with_ws(|st| st.actions.get(usize::from(idx)).cloned());
         if let Some(action) = act {
            handle_ws_action(action).await;
         }
      },
      _ => return false,
   }
   true
}

pub(super) async fn handle_ws_action(action: WsActionKind) {
   match action {
      WsActionKind::ChatScope(scope) => switch_chat_scope_async(&scope).await,
      WsActionKind::ChatPage(page) => {
         with_ws(|st| st.page = page);
         render_workspace();
      },
      WsActionKind::ChatRetry(prompt) => {
         if !with_ws(|st| st.busy()) {
            send_chat_message(Some(prompt)).await;
         }
      },
      WsActionKind::SummaryBack => {
         with_ws(|st| st.view_summary_cid = None);
         render_workspace();
      },
      WsActionKind::Copy(text) => {
         copy(&text);
         toast(t().btn_copy);
      },
      WsActionKind::Insert(text) => {
         if insert_composer(&text).is_ok() {
            toast(ct().inserted_toast);
         } else {
            copy(&text);
            toast(t().btn_copy);
         }
      },
      WsActionKind::ReplyInDiscord { message_id, text } => {
         if let Ok(mid) = message_id.parse::<u64>() {
            let _ = start_gesture(mid, Gesture::Reply);
         }
         if insert_composer(&text).is_ok() {
            toast(ct().inserted_toast);
         } else {
            copy(&text);
            toast(t().btn_copy);
         }
      },
      WsActionKind::FollowUpChat(seed) => {
         with_ws(|st| {
            st.view_summary_cid = None;
            st.input_text = prepend_context(&seed, &st.input_text);
            st.composer_mode = ComposerMode::Chat;
            st.ac_items.clear();
            st.ac_kind = None;
            st.show_msg_picker = false;
            if let Some(ui) = &st.ui {
               ui.input_node.set_input(&st.input_text);
            }
         });
         render_workspace();
      },
      WsActionKind::ConfirmAction(t_idx, a_idx) => {
         execute_confirmed_action(t_idx, a_idx).await;
      },
      WsActionKind::CancelAction(t_idx, a_idx) => {
         with_ws(|st| {
            if let Some(turn) = st.turns.get_mut(t_idx) {
               if let Some((_, status)) = turn.actions.get_mut(a_idx) {
                  *status = ChatActionStatus::Cancelled;
               }
            }
         });
         render_workspace();
      },
      WsActionKind::PickAutocomplete(idx) => {
         let picked = with_ws(|st| {
            let item = st.ac_items.get(idx)?.clone();
            let trigger_start = st.ac_trigger_start;
            st.ac_kind = None;
            st.ac_query.clear();
            st.ac_items.clear();
            if let Some(wire) = item.wire.clone() {
               // Attach Discord entity ONCE as a clickable pill (never duplicated in text input!)
               if !st.composer_mentions.iter().any(|(_, w)| w == &wire) {
                  st.composer_mentions.push((item.insert.clone(), wire));
               }
               let cleaned = strip_trigger_from_input(&st.input_text, trigger_start);
               st.input_text = cleaned.clone();
               if let Some(ui) = &st.ui {
                  ui.input_node.set_input(&cleaned);
               }
            } else if item.auto_execute {
               st.input_text.clear();
               if let Some(ui) = &st.ui {
                  ui.input_node.set_input("");
               }
            } else {
               let new_text = apply_autocomplete_pick(&st.input_text, trigger_start, &item.insert);
               st.input_text = new_text.clone();
               if let Some(ui) = &st.ui {
                  ui.input_node.set_input(&new_text);
               }
            }
            Some(item)
         });
         if let Some(item) = picked {
            if item.auto_execute {
               if let Some(cmd_str) = item.slash_command {
                  dispatch_composer_submit(Some(cmd_str)).await;
                  return;
               }
            }
         }
         render_workspace();
      },
      WsActionKind::PickRecentMessage(idx) => {
         with_ws(|st| {
            if let Some(m) = st.recent_messages.get(idx).cloned() {
               st.reply_target = Some(m);
            }
            st.show_msg_picker = false;
         });
         render_workspace();
      },
      WsActionKind::RemoveAttachment(idx) => {
         with_ws(|st| {
            if idx < st.composer_attachments.len() {
               st.composer_attachments.remove(idx);
            }
         });
         render_workspace();
      },
      WsActionKind::DigestStart(cid, override_limit) => {
         with_ws(|st| {
            st.view_summary_cid = Some(cid.clone());
            st.summary_section = "all".to_owned();
         });
         start_channel_digest_with_limit(cid, override_limit).await;
         render_workspace();
      },
      WsActionKind::DigestCancel(cid) => {
         cancel_channel_digest(&cid).await;
         render_workspace();
      },
      WsActionKind::DigestRetry(cid) => {
         repeat_digest(cid).await;
         render_workspace();
      },
      WsActionKind::DigestDismiss(cid) => {
         let ready = DIGESTS.with_borrow(|list| list.iter()
            .find(|d| d.channel_id == cid && d.status == DigestStatus::Ready)
            .map(|d| (d.generation, d.location_label())));
         if let Some((generation, label)) = ready {
            let mut dismiss = icon_choice(dt().btn_dismiss, "Trash");
            dismiss.danger = true;
            let choice = choose(Some(ct().dismiss_summary.into()), Some(label),
               vec![icon_choice(t().btn_cancel, "ArrowSmallLeft"), dismiss]).await;
            if choice != Some(1) || !DIGESTS.with_borrow(|list| list.iter()
               .any(|d| d.channel_id == cid && d.generation == generation && d.status == DigestStatus::Ready)) {
               return;
            }
         }
         dismiss_channel_digest(&cid);
         with_ws(|st| {
            if st.view_summary_cid.as_deref() == Some(cid.as_str()) {
               st.view_summary_cid = None;
            }
         });
         render_workspace();
      },
      WsActionKind::DigestOpen(cid) => {
         open_summary_in_workspace(cid).await;
      },
      WsActionKind::RetryMessageTask(id) => {
         let snap = MSG_TASKS.with_borrow(|list| list.iter().find(|t| t.id == id).cloned());
         if let Some(task) = snap {
            let fallback_code = match task.kind {
               MessageTaskKind::Translate => DEFAULT_TRANSLATE_LANG_CODE,
               _ => DEFAULT_LANG_CODE,
            };
            let lang = resolve_language(&task.target_lang, fallback_code);
            let ui_str = t();
            let (prompt, suffix, pending) = match task.kind {
               MessageTaskKind::Translate => (
                  build_translate_prompt(lang),
                  format!("{} ({})", ui_str.label_translation, lang.native),
                  format!("{} {}...", ui_str.pending_translating, lang.native),
               ),
               MessageTaskKind::Summarize => (
                  build_summary_prompt(lang),
                  ui_str.label_summary.to_owned(),
                  ui_str.pending_summarizing.to_owned(),
               ),
               MessageTaskKind::Explain => (
                  build_explain_prompt(lang),
                  ui_str.label_explanation.to_owned(),
                  ui_str.pending_explaining.to_owned(),
               ),
            };
            let mid_snow = task.message_id.as_deref().and_then(|s| s.parse::<u64>().ok());
            if let Some(new_id) = submit_message_task(MessageTaskRequest {
               kind: task.kind,
               mid: mid_snow,
               channel: task.channel_id,
               guild: None,
               author_label: task.author,
               content: task.source_text,
               prompt,
               target_lang: task.target_lang,
               label_suffix: &suffix,
               pending_msg: &pending,
               show_inline_note: task.inline_note_shown,
            })
            .await
            {
               notify_message_task_updated(&new_id, task.kind, true);
            }
         }
      },
      WsActionKind::DismissMessageTask => {
         with_ws(|st| st.active_msg_task_id = None);
         render_workspace();
      },
      WsActionKind::OpenJumpUrl(url) => {
         if is_safe_jump_url(&url) || is_safe_http_url(&url, false) {
            let target = if !crate::runtime_caps().discord_uri_handoff {
               if let Some(rest) = url.strip_prefix("discord://-/") {
                  format!("https://discord.com/{rest}")
               } else {
                  url
               }
            } else {
               url
            };
            let _ = open_url(&target);
         }
      },
      WsActionKind::QuoteSearchMatch(idx) => {
         with_ws(|st| {
            if let Some(m) = st.search_results.get(idx).cloned() {
               st.reply_target = Some(RecentChannelMessage {
                  id:                m.message_id,
                  ts:                m.timestamp,
                  author_id:         String::new(),
                  author_name:       m.author,
                  author_avatar_url: None,
                  raw_content:       m.content.clone(),
                  display_content:   m.content,
                  reply_to_author:   None,
                  reply_to_snippet:  None,
               });
            }
         });
         render_workspace();
      },
   }
}

