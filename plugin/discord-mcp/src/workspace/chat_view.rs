
use crate::sunbird::plugin::{
   host,
   types::Icon,
   ui::{
      Align,
      ButtonStyle,
      Component,
      Image,
      Node,
      Space,
      Stack,
      TextStyle,
   },
};
use crate::util::{
   conversation_starts,
   sanitize_report_text,
   truncate_utf8,
};
use crate::{
   DIGESTS,
   DigestStatus,
   Hook,
   RecentChannelMessage,
   ct,
   dt,
   format_elapsed,
   t,
   wt,
};


use super::*;

pub(super) struct ChatBodyCtx<'a> {
   pub root: &'a Node,
   pub children: &'a mut Vec<Node>,
   pub actions: &'a mut Vec<WsActionKind>,
   pub links: &'a mut Vec<(String, bool)>,
   pub active_cid: Option<&'a str>,
   pub profile: Option<&'a AccountProfile>,
   pub turns: &'a [ChatTurn],
   pub page_ref: &'a mut usize,
   pub busy: bool,
   pub search_query: Option<&'a str>,
   pub search_results: &'a [SearchMatch],
   pub reply_target: Option<&'a RecentChannelMessage>,
   pub active_msg_task_id: Option<&'a str>,
}

pub(super) fn render_chat_body(ctx: ChatBodyCtx<'_>) {
   let ChatBodyCtx {
      root,
      children,
      actions,
      links,
      active_cid,
      profile,
      turns,
      page_ref,
      busy,
      search_query,
      search_results,
      reply_target,
      active_msg_task_id,
   } = ctx;
   let ui_str = t();
   let cs = ct();
   let ds = dt();
   let ws_str = wt();

   // Subtle inline banner ONLY if active channel already has a running or ready summary
   if let Some(cid) = active_cid {
      let digest_status = DIGESTS.with_borrow(|list| {
         list.iter().find(|d| d.channel_id == cid).map(|d| (d.status, d.started_at))
      });
      if let Some((status, started_at)) = digest_status {
         if let Ok(banner) = Node::create(
            Hook::WsPanel.into(),
            &Component::Row(Stack {
               gap: Space::Sm,
               align: Align::Center,
               wrap: true,
            }),
         ) {
            let mut bc = Vec::new();
            let text = match status {
               DigestStatus::Fetching | DigestStatus::Running => format!(
                  "{} · {}",
                  ds.generating,
                  format_elapsed(host::now().saturating_sub(started_at))
               ),
               DigestStatus::Ready => ds.ready.to_owned(),
               DigestStatus::Error => ds.failed.to_owned(),
            };
            push_text(&banner, &mut bc, text, TextStyle::Muted);
            push_action_button(
               &banner,
               &mut bc,
               actions,
               ds.btn_open,
               None,
               ButtonStyle::Pill,
               false,
               false,
               WsActionKind::DigestOpen(cid.to_owned()),
            );
            push_node(root, children, banner);
            push_divider(root, children);
         }
      }
   }

   // Optional inline quick-action Translate / Explain / Message-Summary result card
   if let Some(tid) = active_msg_task_id {
      let task_opt = MSG_TASKS.with_borrow(|list| list.iter().find(|t| t.id == tid).cloned());
      if let Some(task) = task_opt {
         render_inline_msg_task(root, children, actions, links, &task);
         push_divider(root, children);
      }
   }

   // Optional inline `/search` results block
   if let Some(q) = search_query {
      push_text(
         root,
         children,
         format!("{} · \"{q}\"", ws_str.search_heading),
         TextStyle::Heading,
      );
      if search_results.is_empty() {
         push_text(root, children, ws_str.search_empty.into(), TextStyle::Muted);
      } else {
         for (idx, m) in search_results.iter().take(8).enumerate() {
            let meta = format!(
               "{} · {} ({})",
               m.author,
               m.guild_name,
               truncate_utf8(&m.timestamp, 16)
            );
            push_text(root, children, meta, TextStyle::Label);
            let clean_match = sanitize_report_text(truncate_utf8(&m.content, 280));
            push_markup(root, children, clean_match);
            if let Ok(r) = Node::create(
               Hook::WsPanel.into(),
               &Component::Row(Stack {
                  gap: Space::Xs,
                  align: Align::Center,
                  wrap: true,
               }),
            ) {
               let mut row_btns = Vec::new();
               push_action_button(
                  &r,
                  &mut row_btns,
                  actions,
                  ws_str.btn_followup_chat,
                  None,
                  ButtonStyle::Pill,
                  false,
                  false,
                  WsActionKind::QuoteSearchMatch(idx),
               );
               if !m.jump_url.is_empty() {
                  push_action_button(
                     &r,
                     &mut row_btns,
                     actions,
                     "Discord",
                     Some("BrowserLink"),
                     ButtonStyle::Pill,
                     false,
                     false,
                     WsActionKind::OpenJumpUrl(m.jump_url.clone()),
                  );
               }
               push_node(root, children, r);
            }
         }
      }
      push_divider(root, children);
   }

   if turns.is_empty() {
      if active_msg_task_id.is_none() && search_query.is_none() {
         push_text(root, children, cs.empty_hint.into(), TextStyle::Heading);
         push_text(root, children, ws_str.composer_hint.into(), TextStyle::Muted);
      }
      return;
   }

   let starts = conversation_starts(turns.iter().map(|turn| turn.role.as_str()));
   let per_page = 3usize;
   let total_pages = starts.len().div_ceil(per_page).max(1);
   *page_ref = (*page_ref).min(total_pages - 1);
   let cur_page_from_end = *page_ref;
   let end_conv = starts.len().saturating_sub(cur_page_from_end * per_page);
   let start_conv = end_conv.saturating_sub(per_page);

   if total_pages > 1 {
      if let Ok(nav) = Node::create(
         Hook::WsPanel.into(),
         &Component::Row(Stack {
            gap: Space::Sm,
            align: Align::Center,
            wrap: true,
         }),
      ) {
         let mut nav_c = Vec::new();
         if start_conv > 0 {
            push_action_button(
               &nav,
               &mut nav_c,
               actions,
               cs.older,
               None,
               ButtonStyle::Pill,
               false,
               false,
               WsActionKind::ChatPage(cur_page_from_end + 1),
            );
         }
         push_text(
            &nav,
            &mut nav_c,
            format!("{}-{} / {}", start_conv + 1, end_conv, starts.len()),
            TextStyle::Muted,
         );
         if cur_page_from_end > 0 {
            push_action_button(
               &nav,
               &mut nav_c,
               actions,
               cs.newer,
               None,
               ButtonStyle::Pill,
               false,
               false,
               WsActionKind::ChatPage(cur_page_from_end - 1),
            );
         }
         push_node(root, children, nav);
      }
   }

   let turn_start = starts.get(start_conv).copied().unwrap_or(0);
   let turn_end = starts.get(end_conv).copied().unwrap_or(turns.len());

   // Keep the wider rhythm local to the transcript so search, digests and
   // task controls retain their compact spacing.
   let Ok(transcript) = Node::create(
      Hook::WsPanel.into(),
      &Component::Column(Stack { gap: Space::Lg, align: Align::Stretch, wrap: false }),
   ) else {
      return;
   };
   let mut seen_media = Vec::new();
   for turn_idx in turn_start..turn_end {
      let turn = &turns[turn_idx];
      // Keep each author, message and its actions together. Only the outer
      // column controls the space between turns.
      let Ok(message) = Node::create(
         Hook::WsPanel.into(),
         &Component::Column(Stack { gap: Space::Xs, align: Align::Stretch, wrap: false }),
      ) else {
         break;
      };
      transcript.insert(&message, None);
      let root = &message;
      let mut parts = Vec::new();
      let children = &mut parts;
      let user = turn.role == "user";
      let name = if user {
         profile.map_or(cs.you_label, |p| p.name.as_str())
      } else {
         turn.provider.as_deref().unwrap_or(cs.title)
      };
      if let Ok(header) = Node::create(
         Hook::WsPanel.into(),
         &Component::Row(Stack { gap: Space::Xs, align: Align::Center, wrap: true }),
      ) {
         let mut items = Vec::new();
         let avatar = profile.filter(|_| user).and_then(|p| {
            Node::create(
               Hook::WsPanel.into(),
               &Component::Image(Image { url: p.avatar.clone(), width: 24, height: 24 }),
            ).ok()
         });
         if let Some(icon) = avatar.or_else(|| {
            let glyph = if user { "User" } else { "Sparkles" };
            Node::create(Hook::WsPanel.into(), &Component::Icon(Icon::Mana(glyph.into()))).ok()
         }) {
            push_node(&header, &mut items, icon);
         }
         push_text(&header, &mut items, name.to_owned(), TextStyle::Heading);
         let payload = turn.draft.as_ref().unwrap_or(&turn.content);
         if !user && !payload.is_empty() {
            push_action_button(
               &header, &mut items, actions, ui_str.btn_copy, Some("Copy"), ButtonStyle::Icon,
               false, false, WsActionKind::Copy(format_for_portable_copy(payload, &turn.entities)),
            );
            push_action_button(
               &header, &mut items, actions, cs.btn_insert, Some("Pencil"), ButtonStyle::Icon,
               false, false, WsActionKind::Insert(payload.clone()),
            );
            if let Some(target) = reply_target {
               push_action_button(
                  &header, &mut items, actions, ws_str.btn_reply_in_dc, Some("Quote"), ButtonStyle::Icon,
                  false, false, WsActionKind::ReplyInDiscord {
                     message_id: target.id.clone(),
                     text: payload.clone(),
                  },
               );
            }
         }
         push_node(root, children, header);
      }

      if user {
         let formatted_user = format_for_display(&turn.content, &turn.entities);
         push_markup(root, children, formatted_user);
      } else {
         render_rich_markdown(
            root,
            children,
            &turn.content,
            &turn.entities,
            links,
            &mut seen_media,
            false,
         );

         if let Some(draft) = turn.draft.as_ref() {
            push_text(root, children, cs.draft.into(), TextStyle::Label);
            push_markup(root, children, format_for_display(draft, &turn.entities));
         }

         for (act_idx, (act, status)) in turn.actions.iter().enumerate() {
            push_text(
               root,
               children,
               format!("{} · {}", cs.action_title, act.summary),
               TextStyle::Heading,
            );
            let mut details = vec![act.action.as_str()];
            if !act.method.is_empty() && !act.path.is_empty() {
               details.push(act.method.as_str());
               details.push(act.path.as_str());
            }
            if !act.channel_id.is_empty() {
               details.push(act.channel_id.as_str());
            }
            if !act.message_id.is_empty() {
               details.push(act.message_id.as_str());
            }
            if !act.reply_to.is_empty() {
               details.push(act.reply_to.as_str());
            }
            if !act.emoji.is_empty() {
               details.push(act.emoji.as_str());
            }
            if !act.file_path.is_empty() {
               details.push(act.file_path.as_str());
            }
            if !act.thread_name.is_empty() {
               details.push(act.thread_name.as_str());
            }
            push_text(root, children, details.join(" · "), TextStyle::Muted);
            if !act.content.is_empty() {
               push_markup(root, children, format_for_display(&act.content, &turn.entities));
            }
            if !act.body.trim().is_empty() {
               push_text(
                  root,
                  children,
                  sanitize_report_text(truncate_utf8(act.body.trim(), 1_200)),
                  TextStyle::Code,
               );
            }
            match status {
               ChatActionStatus::Pending => {
                  if let Ok(arow) = Node::create(
                     Hook::WsPanel.into(),
                     &Component::Row(Stack {
                        gap: Space::Xs,
                        align: Align::Center,
                        wrap: true,
                     }),
                  ) {
                     let mut ab = Vec::new();
                     let style = if act.action == "delete_message"
                        || act.method == "DELETE"
                        || act.path.contains("/bans/")
                     {
                        ButtonStyle::Danger
                     } else {
                        ButtonStyle::Primary
                     };
                     push_action_button(
                        &arow,
                        &mut ab,
                        actions,
                        cs.btn_confirm,
                        None,
                        style,
                        false,
                        false,
                        WsActionKind::ConfirmAction(turn_idx, act_idx),
                     );
                     push_action_button(
                        &arow,
                        &mut ab,
                        actions,
                        ui_str.btn_cancel,
                        None,
                        ButtonStyle::Secondary,
                        false,
                        false,
                        WsActionKind::CancelAction(turn_idx, act_idx),
                     );
                     push_node(root, children, arow);
                  }
               },
               ChatActionStatus::Sending => push_text(root, children, cs.thinking.into(), TextStyle::Muted),
               ChatActionStatus::Executed(msg) => {
                  push_text(root, children, msg.clone(), TextStyle::Muted);
               },
               ChatActionStatus::Cancelled => {
                  push_text(root, children, cs.action_cancelled.into(), TextStyle::Muted);
               },
            }
         }

      }
   }

   push_node(root, children, transcript);

   if cur_page_from_end == 0 && !busy {
      if let Some(last) = turns.last().filter(|turn| turn.role == "user") {
         push_text(root, children, cs.no_response.into(), TextStyle::Muted);
         push_action_button(
            root,
            children,
            actions,
            ds.btn_retry,
            None,
            ButtonStyle::Secondary,
            false,
            false,
            WsActionKind::ChatRetry(last.content.clone()),
         );
      }
   }
}

// ---------------------------------------------------------------------------
// Inline Summary View (Channel / DM Digest with sections & attachments)
// ---------------------------------------------------------------------------

