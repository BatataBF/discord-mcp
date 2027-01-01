
use crate::sunbird::plugin::{
   host, http,
   types::{Icon, Snowflake},
   ui::{
      Choice, toast,
   },
};
use crate::*;

pub(crate) struct MessageTaskRequest<'a> {
   pub kind: MessageTaskKind,
   pub mid: Option<Snowflake>,
   pub channel: Option<String>,
   pub guild: Option<String>,
   pub author_label: String,
   pub content: String,
   pub prompt: String,
   pub target_lang: String,
   pub label_suffix: &'a str,
   pub pending_msg: &'a str,
   pub show_inline_note: bool,
}

pub(crate) async fn submit_message_task(req: MessageTaskRequest<'_>) -> Option<String> {
   let MessageTaskRequest {
      kind,
      mid,
      channel,
      guild,
      author_label,
      content,
      prompt,
      target_lang,
      label_suffix,
      pending_msg,
      show_inline_note,
   } = req;
   let opts = Options::load();
   if channel
      .as_deref()
      .is_some_and(|cid| is_channel_blocked(cid, &opts.blocked_digest_channels))
   {
      toast(t().err_channel_blocked);
      return None;
   }
   let mut entities = ResolvedEntities::default();
   enrich_entities_for_text(&content, &mut entities).await;

   let show_note = show_inline_note && mid.is_some();
   let task = serde_json::json!({
      "kind": match kind {
         MessageTaskKind::Translate => "message_translate",
         MessageTaskKind::Explain => "message_explain",
         MessageTaskKind::Summarize => "message_summarize",
      },
      "show_note": show_note,
      "message_id": mid.map(|m| m.to_string()).unwrap_or_default(),
      "channel_id": channel,
      "guild_id": guild,
      "author_id": Option::<String>::None,
      "original_content": content,
      "prompt": prompt,
      "label_suffix": label_suffix,
      "provider": opts.ai_provider.trim(),
      "default_model": opts.ai_model.trim(),
      "custom_bin": opts.ai_custom_bin.trim(),
      "custom_args": opts.ai_custom_args,
      "exec_mode": opts.ai_exec_mode.trim(),
   });
   match bridge_request(http::Method::Post, "/discord/ai-tasks", Some(&task.to_string())).await {
      Ok(raw) => {
         let btid = serde_json::from_str::<serde_json::Value>(&raw)
            .ok()
            .and_then(|v| v.get("task")?.get("id")?.as_str().map(str::to_owned));
         let Some(btid) = btid else {
            toast(t().err_ai_bridge);
            return None;
         };
         let local_id = MSG_TASK_SEQ.with_borrow_mut(|s| {
            *s = s.wrapping_add(1).max(1);
            format!("mt-{}", *s)
         });
         workspace::MSG_TASKS.with_borrow_mut(|list| {
            list.push(MessageTaskRecord {
               id:                local_id.clone(),
               kind,
               bridge_task_id:    Some(btid),
               message_id:        mid.map(|m| m.to_string()),
               channel_id:        channel,
               author:            author_label,
               source_text:       content,
               target_lang,
               status:            MessageTaskStatus::Running,
               started_at:        host::now(),
               provider:          None,
               result:            None,
               error:             None,
               entities,
               inline_note_shown: show_note,
            });
            if list.len() > MAX_MSG_TASKS {
               list.remove(0);
            }
         });
         if let Some(m) = mid.filter(|_| show_note) {
            set_note(m, format!("> *{pending_msg}*"));
         }
         toast(pending_msg);
         Some(local_id)
      },
      Err(e) => {
         toast(truncate_utf8(&format!("{} {e}", t().err_ai_bridge), 120));
         None
      },
   }
}

pub(crate) fn set_note(id: Snowflake, text: String) {
   NOTES.with_borrow_mut(|notes| {
      notes.retain(|(k, _)| *k != id);
      notes.push((id, text));
      if notes.len() > MAX_NOTES {
         notes.remove(0);
      }
   });
   DECORATOR.with_borrow(|d| {
      if let Some(dec) = d.as_ref() {
         dec.invalidate(Some(id));
      }
   });
}

pub(crate) fn clear_note(id: Snowflake) {
   NOTES.with_borrow_mut(|notes| notes.retain(|(k, _)| *k != id));
   DECORATOR.with_borrow(|d| {
      if let Some(dec) = d.as_ref() {
         dec.invalidate(Some(id));
      }
   });
}

pub(crate) fn icon_choice(label: &str, mana_icon: &str) -> Choice {
   Choice {
      label: label.to_owned(),
      icon: Some(Icon::Mana(mana_icon.to_owned())),
      danger: false,
   }
}

pub(crate) fn is_full_json_event(name: &str) -> bool {
   !matches!(name, "PRESENCE_UPDATE" | "SESSIONS_REPLACE")
}

