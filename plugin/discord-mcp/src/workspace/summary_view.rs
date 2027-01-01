
use crate::sunbird::plugin::ui::{
      Align,
      ButtonStyle,
      Component,
      Node,
      Space,
      Stack,
      TextStyle,
      Select,
      SelectEntry,
   };
use crate::util::{
   canonical_media_key,
   is_channel_blocked,
   sanitize_report_text,
   split_report_sections,
   truncate_utf8,
};
use crate::{
   DIGESTS,
   DigestStatus,
   Hook,
   Options,
   ResolvedEntities,
   ct,
   dt,
   t,
   wt,
};


use super::*;

pub(super) fn summary_topics(sections: &[(String, String)]) -> Vec<SelectEntry> {
   if sections.len() < 2 {
      return Vec::new();
   }
   sections.iter().enumerate()
      .filter(|(_, (title, _))| !title.is_empty())
      .map(|(index, (title, _))| SelectEntry {
         value: index.to_string(),
         label: title.clone(),
      })
      .collect()
}

pub(super) fn summary_selection(request: &str, topics: &[SelectEntry], media_count: usize) -> String {
   if (request == "media" && media_count > 0) || topics.iter().any(|entry| entry.value == request) {
      request.to_owned()
   } else {
      "all".to_owned()
   }
}

pub(super) fn summary_prompt(prefix: &str, payload: &str) -> String {
   let excerpt = truncate_utf8(payload, 1200);
   let suffix = if excerpt.len() < payload.len() { "…" } else { "" };
   format!("{prefix}\n{excerpt}{suffix}\n\n")
}

pub(super) fn prepend_context(seed: &str, draft: &str) -> String {
   if draft.starts_with(seed) { draft.to_owned() } else { format!("{seed}{draft}") }
}

pub(super) fn render_summary_sections(
   root: &Node,
   children: &mut Vec<Node>,
   sections: &[(String, String)],
   entities: &ResolvedEntities,
   links: &mut Vec<(String, bool)>,
   seen_media: &mut Vec<String>,
) {
   let Ok(report) = Node::create(
      Hook::WsPanel.into(),
      &Component::Column(Stack { gap: Space::Lg, align: Align::Stretch, wrap: false }),
   ) else { return };
   for (title, text) in sections {
      let Ok(section) = Node::create(
         Hook::WsPanel.into(),
         &Component::Column(Stack { gap: Space::Xs, align: Align::Stretch, wrap: false }),
      ) else { continue };
      let mut parts = Vec::new();
      if !title.is_empty() {
         // Markup wraps at the available width, including in a narrow dock.
         push_markup(&section, &mut parts, format!("### {title}"));
      }
      render_rich_markdown(&section, &mut parts, text, entities, links, seen_media, false);
      report.insert(&section, None);
   }
   push_node(root, children, report);
}

pub(super) struct SummaryViewCtx<'a> {
   pub root: &'a Node,
   pub children: &'a mut Vec<Node>,
   pub footer_row: &'a Node,
   pub footer_children: &'a mut Vec<Node>,
   pub actions: &'a mut Vec<WsActionKind>,
   pub links: &'a mut Vec<(String, bool)>,
   pub cid: &'a str,
   pub selected_section: &'a mut String,
   pub navigation: &'a mut Option<Node>,
   pub status_node: &'a mut Option<Node>,
   pub opts: &'a Options,
}

pub(super) fn render_summary_view(ctx: SummaryViewCtx<'_>) {
   let SummaryViewCtx {
      root,
      children,
      footer_row,
      footer_children,
      actions,
      links,
      cid,
      selected_section,
      navigation,
      status_node,
      opts,
   } = ctx;
   let ui_str = t();
   let ds = dt();
   let cs = ct();
   let ws_str = wt();

   if is_channel_blocked(cid, &opts.blocked_digest_channels) {
      push_text(root, children, ui_str.err_channel_blocked.into(), TextStyle::Heading);
      return;
   }

   let digest_snap = DIGESTS.with_borrow(|list| {
      list.iter().find(|d| d.channel_id == cid).map(|d| {
         let entities = if d.status == DigestStatus::Ready { d.entities.clone() } else { ResolvedEntities::default() };
         (d.status, d.started_at, d.reconnecting, d.result.clone(), d.error.clone(), entities)
      })
   });

   let Some((status, started_at, reconnecting, result, error, entities)) = digest_snap else {
      push_text(root, children, ws_str.summary_empty.into(), TextStyle::Heading);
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
            &format!("{} ({})", ws_str.btn_generate, opts.digest_limit),
            Some("ListBullets"),
            ButtonStyle::Primary,
            false,
            false,
            WsActionKind::DigestStart(cid.to_owned(), None),
         );
         for depth in [25usize, 50, 100] {
            if depth != opts.digest_limit {
               push_action_button(
                  &row,
                  &mut rc,
                  actions,
                  &format!("{depth} {}", cs.messages),
                  None,
                  ButtonStyle::Secondary,
                  false,
                  false,
                  WsActionKind::DigestStart(cid.to_owned(), Some(depth)),
               );
            }
         }
         push_node(root, children, row);
      }
      return;
   };

   match status {
      DigestStatus::Fetching | DigestStatus::Running => {
         let label = digest_status_label(status, reconnecting, started_at);
         if let Ok(node) = Node::create(Hook::WsPanel.into(), &label) {
            root.insert(&node, None);
            *status_node = Some(node);
         }
         push_text(root, children, ds.status_running_hint.into(), TextStyle::Muted);
         push_action_button(
            footer_row,
            footer_children,
            actions,
            ui_str.btn_cancel,
            Some("Stop"),
            ButtonStyle::Secondary,
            false,
            false,
            WsActionKind::DigestCancel(cid.to_owned()),
         );
      },
      DigestStatus::Error => {
         push_text(root, children, ds.failed.into(), TextStyle::Heading);
         if let Some(message) = error.filter(|msg| !msg.trim().is_empty() && msg != ds.failed) {
            push_text(root, children, message, TextStyle::Body);
         }
         push_action_button(
            footer_row, footer_children, actions, ds.btn_retry, Some("Refresh"),
            ButtonStyle::Primary, false, false, WsActionKind::DigestRetry(cid.to_owned()),
         );
         push_action_button(
            footer_row, footer_children, actions, ds.btn_dismiss, None,
            ButtonStyle::Secondary, false, false, WsActionKind::DigestDismiss(cid.to_owned()),
         );
      },
      DigestStatus::Ready => {
         let body = result.unwrap_or_default();
         let sections = split_report_sections(&sanitize_report_text(&body));
         let mut media_keys = std::collections::BTreeSet::new();
         let media: Vec<_> = entities.media.iter()
            .filter(|m| media_keys.insert(canonical_media_key(&m.url)))
            .cloned().collect();
         let topics = summary_topics(&sections);
         let selected = summary_selection(selected_section, &topics, media.len());
         *selected_section = selected.clone();
         let mut tabs = vec![SelectEntry { value: "all".into(), label: cs.all_sections.into() }];
         if let Some(first) = topics.first() {
            tabs.push(SelectEntry {
               value: if selected.parse::<usize>().is_ok() { selected.clone() } else { first.value.clone() },
               label: cs.topics.into(),
            });
         }
         if !media.is_empty() {
            tabs.push(SelectEntry {
               value: "media".into(),
               label: format!("{} ({})", cs.attachments, media.len()),
            });
         }
         let tag = Hook::WsSummarySectionSelect.into();
         if tabs.len() > 1 {
            let nav = Select { entries: tabs, selected: Some(selected.clone()) };
            *navigation = Node::create_tabs(tag, &nav).or_else(|_| Node::create_select(tag, &nav)).ok();
         }

         let mut seen_media = Vec::new();
         let payload = if selected == "media" {
            push_media_gallery(root, children, links, &mut seen_media, &media, false);
            media.iter().map(|m| m.url.as_str()).collect::<Vec<_>>().join("\n")
         } else if let Some(idx) = selected.parse::<usize>().ok() {
            let (title, text) = &sections[idx];
            let picker = Select { entries: topics, selected: Some(selected.clone()) };
            if let Ok(menu) = Node::create_select(tag, &picker) {
               push_node(root, children, menu);
            } else {
               push_text(root, children, title.clone(), TextStyle::Heading);
            }
            render_rich_markdown(root, children, text, &entities, links, &mut seen_media, false);
            format_for_portable_copy(&format!("## {title}\n{text}"), &entities)
         } else {
            if sections.is_empty() {
               push_text(root, children, ws_str.summary_empty.into(), TextStyle::Body);
            }
            render_summary_sections(root, children, &sections, &entities, links, &mut seen_media);
            format_for_portable_copy(&body, &entities)
         };

         let disabled = payload.trim().is_empty();
         let seed = summary_prompt(cs.follow_context, &payload);
         push_action_button(
            footer_row, footer_children, actions, ws_str.btn_followup_chat, Some("ChatArrowRight"),
            ButtonStyle::Primary, false, disabled, WsActionKind::FollowUpChat(seed),
         );
         push_action_button(
            footer_row, footer_children, actions, ui_str.btn_copy, Some("Copy"),
            ButtonStyle::Secondary, false, disabled, WsActionKind::Copy(payload),
         );
         push_action_button(
            footer_row,
            footer_children,
            actions,
            ds.btn_dismiss,
            Some("Trash"),
            ButtonStyle::Icon,
            false,
            false,
            WsActionKind::DigestDismiss(cid.to_owned()),
         );
      },
   }
}

// ---------------------------------------------------------------------------
// Inline Quick-Action Result Card (Translate / Explain / Summarize Message)
// ---------------------------------------------------------------------------

