
use crate::sunbird::plugin::{
   host,
   ui::{
      Align,
      ButtonStyle,
      Component,
      Node,
      Space,
      Stack,
      TextStyle,
   },
};
use crate::util::truncate_utf8;
use crate::{
   Hook,
   MessageTaskKind,
   MessageTaskRecord,
   MessageTaskStatus,
   ct,
   dt,
   format_elapsed,
   t,
   wt,
};


use super::*;

pub(super) fn render_inline_msg_task(
   root: &Node,
   children: &mut Vec<Node>,
   actions: &mut Vec<WsActionKind>,
   links: &mut Vec<(String, bool)>,
   task: &MessageTaskRecord,
) {
   let ui_str = t();
   let cs = ct();
   let ds = dt();
   let ws_str = wt();
   let now = host::now();

   let kind_lbl = match task.kind {
      MessageTaskKind::Translate => ui_str.label_translation,
      MessageTaskKind::Explain => ui_str.label_explanation,
      MessageTaskKind::Summarize => ui_str.label_summary,
   };
   let heading = if task.author.is_empty() {
      kind_lbl.to_owned()
   } else {
      format!("{kind_lbl} · @{}", task.author)
   };

   if let Ok(hdr) = Node::create(
      Hook::WsPanel.into(),
      &Component::Row(Stack {
         gap: Space::Sm,
         align: Align::Center,
         wrap: true,
      }),
   ) {
      let mut hc = Vec::new();
      push_text(&hdr, &mut hc, heading, TextStyle::Heading);
      push_action_button(
         &hdr,
         &mut hc,
         actions,
         "×",
         None,
         ButtonStyle::Pill,
         false,
         false,
         WsActionKind::DismissMessageTask,
      );
      push_node(root, children, hdr);
   }

   push_markup(
      root,
      children,
      format!("> {}", format_for_display(&task.source_text, &task.entities).replace('\n', "\n> ")),
   );

   match task.status {
      MessageTaskStatus::Running => {
         let elapsed = format_elapsed(now.saturating_sub(task.started_at));
         push_text(root, children, format!("{} · {elapsed}", cs.thinking), TextStyle::Muted);
      },
      MessageTaskStatus::Error => {
         push_text(
            root,
            children,
            task.error.clone().unwrap_or_else(|| ds.failed.to_owned()),
            TextStyle::Body,
         );
         push_action_button(
            root,
            children,
            actions,
            ds.btn_retry,
            None,
            ButtonStyle::Primary,
            false,
            false,
            WsActionKind::RetryMessageTask(task.id.clone()),
         );
      },
      MessageTaskStatus::Done => {
         let result_text = task.result.as_deref().unwrap_or("");
         let mut seen = Vec::new();
         render_rich_markdown(root, children, result_text, &task.entities, links, &mut seen, false);
         if !result_text.is_empty() {
            let portable = format_for_portable_copy(result_text, &task.entities);
            if let Ok(row) = Node::create(
               Hook::WsPanel.into(),
               &Component::Row(Stack {
                  gap: Space::Xs,
                  align: Align::Center,
                  wrap: true,
               }),
            ) {
               let mut rc = Vec::new();
               push_action_button(
                  &row,
                  &mut rc,
                  actions,
                  ui_str.btn_copy,
                  None,
                  ButtonStyle::Pill,
                  false,
                  false,
                  WsActionKind::Copy(portable.clone()),
               );
               push_action_button(
                  &row,
                  &mut rc,
                  actions,
                  cs.btn_insert,
                  None,
                  ButtonStyle::Pill,
                  false,
                  false,
                  WsActionKind::Insert(result_text.to_owned()),
               );
               if let Some(ref mid) = task.message_id {
                  push_action_button(
                     &row,
                     &mut rc,
                     actions,
                     ws_str.btn_reply_in_dc,
                     None,
                     ButtonStyle::Pill,
                     false,
                     false,
                     WsActionKind::ReplyInDiscord {
                        message_id: mid.clone(),
                        text:       result_text.to_owned(),
                     },
                  );
               }
               push_action_button(
                  &row,
                  &mut rc,
                  actions,
                  ws_str.btn_followup_chat,
                  None,
                  ButtonStyle::Pill,
                  false,
                  false,
                  WsActionKind::FollowUpChat(format!("{}\n\n", truncate_utf8(&portable, 500))),
               );
               push_node(root, children, row);
            }
         }
      },
   }
}

// ---------------------------------------------------------------------------
// Live `@`, `@&`, `#`, `/` Autocomplete Engine (Native Discord Parity)
// ---------------------------------------------------------------------------

