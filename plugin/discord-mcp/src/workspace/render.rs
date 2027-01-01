
use crate::sunbird::plugin::{
   host,
   types::Icon,
   ui::{
      Align,
      Button,
      ButtonStyle,
      Component,
      Image,
      Node,
      Scroll,
      Space,
      Stack,
      Text,
      TextStyle,
      current_place,
   },
};
use crate::util::{
   TriggerKind,
   is_channel_blocked,
   strip_inline_markdown,
   truncate_utf8,
};
use crate::{
   DIGESTS,
   DigestStatus,
   Hook,
   Options,
   active_language,
   active_translate_language,
   ct,
   dt,
   format_elapsed,
   t,
   wt,
};


use super::*;

pub(crate) fn render_workspace() {
   let ds = dt();
   let cs = ct();
   let ws_str = wt();
   let opts = Options::load();
   let lang = active_language();
   let active_cid = current_place().channel.map(|c| c.to_string());

   with_ws(|st| {
      let busy = st.busy();
      let docked = st.effective_docked();
      let viewing_summary = st.view_summary_cid.is_some();
      let Some(ui) = st.ui.as_mut() else {
         return;
      };

      // Update minimalist header controls
      if let Some(b) = &ui.dock_btn {
         let _ = b.update(&Component::Button(Button {
            label: if docked { ws_str.btn_float } else { ws_str.btn_dock }.into(),
            icon: Some(Icon::Mana(
               if docked { "WindowLaunch" } else { "WindowReturn" }.into(),
            )),
            style: ButtonStyle::Icon,
            active: false,
            disabled: false,
         }));
      }
      if let Some(b) = &ui.header_act_btn {
         let (label, icon, disabled) = if let Some(cid) = &st.view_summary_cid {
            let ready = DIGESTS.with_borrow(|list| list.iter().any(|d| {
               d.channel_id == *cid && d.status == DigestStatus::Ready
            }));
            (ds.btn_regenerate, "Refresh", !ready || is_channel_blocked(cid, &opts.blocked_digest_channels))
         } else {
            (cs.btn_clear, "Trash", busy || st.turns.is_empty())
         };
         let _ = b.update(&Component::Button(Button {
            label: label.into(),
            icon: Some(Icon::Mana(icon.into())),
            style: ButtonStyle::Icon,
            active: false,
            disabled,
         }));
      }

      // Clear dynamic nodes
      for child in ui.top_bar_children.drain(..) {
         ui.top_bar.remove(&child);
      }
      for child in ui.body_children.drain(..) {
         ui.body_col.remove(&child);
      }
      for child in ui.summary_footer_children.drain(..) {
         ui.summary_footer_row.remove(&child);
      }
      for child in ui.aux_children.drain(..) {
         ui.composer_aux.remove(&child);
      }
      for child in ui.mentions_children.drain(..) {
         ui.mentions_row.remove(&child);
      }
      st.actions.clear();
      st.links.clear();

      // Top bar: EITHER pinned summary header (Back + channel + meta) OR Scope pills + location label
      if viewing_summary {
         push_action_button(
            &ui.top_bar,
            &mut ui.top_bar_children,
            &mut st.actions,
            ws_str.btn_back_chat,
            Some("ArrowSmallLeft"),
            ButtonStyle::Icon,
            false,
            false,
            WsActionKind::SummaryBack,
         );
         if let Some(ref scid) = st.view_summary_cid {
            let header_meta = DIGESTS.with_borrow(|list| {
               list.iter().find(|d| d.channel_id == *scid).map(|d| {
                  let count = if d.message_count > 0 {
                     match d.provider.as_deref() {
                        Some(p) => format!("{} {} · {p}", d.message_count, cs.messages),
                        None => format!("{} {}", d.message_count, cs.messages),
                     }
                  } else {
                     String::new()
                  };
                  let location = if d.channel_name == d.channel_id {
                     cs.all_sections.to_owned()
                  } else {
                     d.location_label()
                  };
                  (location, count)
               })
            });
            if let Some((loc, meta)) = header_meta {
               push_text(&ui.top_bar, &mut ui.top_bar_children, loc, TextStyle::Heading);
               if !meta.is_empty() {
                  push_text(&ui.top_bar, &mut ui.top_bar_children, meta, TextStyle::Muted);
               }
            }
         }
      } else {
         push_action_button(
            &ui.top_bar,
            &mut ui.top_bar_children,
            &mut st.actions,
            cs.scope_channel,
            Some("Chat"),
            ButtonStyle::Pill,
            st.scope == "channel" && active_cid.is_some(),
            busy || active_cid.is_none(),
            WsActionKind::ChatScope("channel".into()),
         );
         push_action_button(
            &ui.top_bar,
            &mut ui.top_bar_children,
            &mut st.actions,
            cs.scope_global,
            Some("GlobeEarth"),
            ButtonStyle::Pill,
            st.scope == "global" || active_cid.is_none(),
            busy,
            WsActionKind::ChatScope("global".into()),
         );
         if st.scope_key.starts_with("channel:") && st.scope == "channel" {
            push_text(&ui.top_bar, &mut ui.top_bar_children, st.location_label.clone(), TextStyle::Muted);
         }
      }

      if let Some(status) = ui.summary_status.take() {
         ui.body_col.remove(&status);
      }
      if let Some(nav) = ui.summary_nav.take() {
         ui.root.remove(&nav);
      }
      // GPUI stores offsets by scroll node. A different document must open at
      // its start, while a refresh of the same view keeps the reading position.
      let view = st.view_summary_cid.as_ref().map(|id| (id.clone(), st.summary_section.clone()));
      if ui.scroll_view != view {
         if let Ok(scroll) = Node::create(Hook::WsPanel.into(), &Component::Scroll(Scroll {
            max_height: if crate::runtime_caps().flex_scroll { Some(0) } else { Some(380) },
            columns: 1,
         })) {
            ui.scroll_node.remove(&ui.body_col);
            scroll.insert(&ui.body_col, None);
            ui.root.insert(&scroll, Some(&ui.scroll_node));
            ui.root.remove(&ui.scroll_node);
            ui.scroll_node = scroll;
            ui.scroll_view = view;
         }
      }
      let body = &ui.body_col;
      let children = &mut ui.body_children;
      if let Some(ref scid) = st.view_summary_cid {
         render_summary_view(SummaryViewCtx {
            root: body,
            children,
            footer_row: &ui.summary_footer_row,
            footer_children: &mut ui.summary_footer_children,
            actions: &mut st.actions,
            links: &mut st.links,
            cid: scid,
            selected_section: &mut st.summary_section,
            navigation: &mut ui.summary_nav,
            status_node: &mut ui.summary_status,
            opts: &opts,
         });
         if let Some(nav) = &ui.summary_nav {
            ui.root.insert(nav, Some(&ui.scroll_node));
         }
      } else {
         render_chat_body(ChatBodyCtx {
            root: body,
            children,
            actions: &mut st.actions,
            links: &mut st.links,
            active_cid: active_cid.as_deref(),
            profile: st.profile.as_ref().filter(|p| Some(p.id) == host::current_user()),
            turns: &st.turns,
            page_ref: &mut st.page,
            busy,
            search_query: st.search_query.as_deref(),
            search_results: &st.search_results,
            reply_target: st.reply_target.as_ref(),
            active_msg_task_id: st.active_msg_task_id.as_deref(),
         });
      }

      // Pinned bottom composer drawers (mutually exclusive & height-bounded so input NEVER clips!)
      if !viewing_summary {
         let aux = &ui.composer_aux;
         let aux_children = &mut ui.aux_children;

         if let Some(ref target) = st.reply_target {
            if let Ok(row) = Node::create(
               Hook::WsPanel.into(),
               &Component::Row(Stack {
                  gap: Space::Sm,
                  align: Align::Center,
                  wrap: true,
               }),
            ) {
               let plain_target = strip_inline_markdown(&target.display_content);
               let snippet = truncate_utf8(&plain_target, 42);
               if let Ok(lbl) = Node::create(
                  Hook::WsPanel.into(),
                  &Component::Text(Text {
                     value: format!("{} @{}: \"{}\"", ws_str.reply_target_pfx, target.author_name, snippet),
                     style: TextStyle::Label,
                     color: None,
                  }),
               ) {
                  row.insert(&lbl, None);
               }
               if let Ok(clr) = Node::create(
                  Hook::WsClearReply.into(),
                  &Component::Button(Button {
                     label: "×".into(),
                     icon: None,
                     style: ButtonStyle::Pill,
                     active: false,
                     disabled: false,
                  }),
               ) {
                  row.insert(&clr, None);
               }
               push_node(aux, aux_children, row);
            }
         }

         if !st.ac_items.is_empty() {
            let is_es = lang.code.starts_with("es");
            let q = st.ac_query.trim();
            let heading = match st.ac_kind {
               Some(TriggerKind::User) => {
                  if q.is_empty() {
                     ws_str.ac_users.to_owned()
                  } else if is_es {
                     format!("Coincidencias para @{q}")
                  } else {
                     format!("Matches for @{q}")
                  }
               },
               Some(TriggerKind::Role) => {
                  if q.is_empty() {
                     ws_str.ac_roles.to_owned()
                  } else if is_es {
                     format!("Roles para @&{q}")
                  } else {
                     format!("Roles matching @&{q}")
                  }
               },
               Some(TriggerKind::Channel) => {
                  if q.is_empty() {
                     ws_str.ac_channels.to_owned()
                  } else if is_es {
                     format!("Canales y DMs para #{q}")
                  } else {
                     format!("Channels & DMs matching #{q}")
                  }
               },
               Some(TriggerKind::Slash) | None => ws_str.ac_commands.to_owned(),
            };
            push_text(aux, aux_children, heading, TextStyle::Label);
            if let Ok(ac_scroll) = Node::create(
               Hook::WsPanel.into(),
               &Component::Scroll(Scroll {
                  max_height: Some(260),
                  columns: 1,
               }),
            ) {
               let mut sc = Vec::new();
               for (idx, item) in st.ac_items.iter().take(10).enumerate() {
                  push_autocomplete_row(&ac_scroll, &mut sc, &mut st.actions, item, idx);
               }
               push_node(aux, aux_children, ac_scroll);
            }
         } else if st.show_msg_picker {
            push_text(aux, aux_children, ws_str.pick_msg_heading.into(), TextStyle::Label);
            if st.recent_messages.is_empty() {
               push_text(aux, aux_children, ws_str.pick_msg_empty.into(), TextStyle::Muted);
            } else if let Ok(msg_scroll) = Node::create(
               Hook::WsPanel.into(),
               &Component::Scroll(Scroll {
                  max_height: Some(176),
                  columns: 1,
               }),
            ) {
               let mut sc = Vec::new();
               for (idx, m) in st.recent_messages.iter().rev().take(12).enumerate() {
                  let orig_idx = st.recent_messages.len().saturating_sub(1 + idx);
                  let plain_m = strip_inline_markdown(&m.display_content);
                  let single_line: String = plain_m.split_whitespace().collect::<Vec<_>>().join(" ");
                  let snip = truncate_utf8(&single_line, 44);
                  let fallback_label = format!("@{} · {}", m.author_name, snip);
                  let selected = st.reply_target.as_ref().is_some_and(|r| r.id == m.id);
                  if st.actions.len() < 510 {
                     let act_idx = st.actions.len() as u16;
                     st.actions.push(WsActionKind::PickRecentMessage(orig_idx));
                     if let Ok(btn) = Node::create(
                        Hook::WsAction(act_idx).into(),
                        &Component::Button(Button {
                           label:    fallback_label,
                           icon:     None,
                           style:    ButtonStyle::Ghost,
                           active:   selected,
                           disabled: false,
                        }),
                     ) {
                        if let Ok(row) = Node::create(
                           Hook::WsPanel.into(),
                           &Component::Row(Stack {
                              gap:   Space::Sm,
                              align: Align::Center,
                              wrap:  false,
                           }),
                        ) {
                           let avatar_node = m.author_avatar_url.as_ref().and_then(|url| {
                              Node::create(
                                 Hook::WsPanel.into(),
                                 &Component::Image(Image {
                                    url:    url.clone(),
                                    width:  24,
                                    height: 24,
                                 }),
                              )
                              .ok()
                           }).or_else(|| {
                              Node::create(
                                 Hook::WsPanel.into(),
                                 &Component::Icon(Icon::Mana("User".into())),
                              )
                              .ok()
                           });
                           if let Some(av) = avatar_node {
                              row.insert(&av, None);
                           }
                           if let Ok(author_node) = Node::create(
                              Hook::WsPanel.into(),
                              &Component::Text(Text {
                                 value: m.author_name.clone(),
                                 style: TextStyle::Label,
                                 color: None,
                              }),
                           ) {
                              row.insert(&author_node, None);
                           }
                           if !snip.is_empty() {
                              if let Ok(snip_node) = Node::create(
                                 Hook::WsPanel.into(),
                                 &Component::Text(Text {
                                    value: format!("· {snip}"),
                                    style: TextStyle::Muted,
                                    color: None,
                                 }),
                              ) {
                                 row.insert(&snip_node, None);
                              }
                           }
                           btn.insert(&row, None);
                        }
                        push_node(&msg_scroll, &mut sc, btn);
                     }
                  }
               }
               push_node(aux, aux_children, msg_scroll);
            }
         }

         // Attached file chips (removable individually with ×)
         for (idx, att) in st.composer_attachments.iter().enumerate() {
            let icon = if att.kind == "image" { "Image" } else { "FileUp" };
            let chip_lbl = format!(
               "{} ({}) ×",
               truncate_utf8(&att.name, 26),
               format_attach_size(att.size)
            );
            push_action_button(
               &ui.mentions_row,
               &mut ui.mentions_children,
               &mut st.actions,
               &chip_lbl,
               Some(icon),
               ButtonStyle::Pill,
               true,
               false,
               WsActionKind::RemoveAttachment(idx),
            );
         }

         // Attached Discord mention, channel, and role pills, shown once with
         // native Discord pill styling and clickable to open profiles or channels.
         if !st.composer_mentions.is_empty() {
            let wire_line = st
               .composer_mentions
               .iter()
               .map(|(_, w)| w.as_str())
               .collect::<Vec<_>>()
               .join(" ");
            push_markup(&ui.mentions_row, &mut ui.mentions_children, wire_line);
            if let Ok(clr) = Node::create(
               Hook::WsClearMentions.into(),
               &Component::Button(Button {
                  label: "×".into(),
                  icon: None,
                  style: ButtonStyle::Pill,
                  active: false,
                  disabled: false,
               }),
            ) {
               push_node(&ui.mentions_row, &mut ui.mentions_children, clr);
            }
         }
      }

         update_composer_chrome(st);
   });
}

// Use a toolbar button, not a settings switch with its own vertical margins.
// The check conveys selection even when the theme has little fill contrast.
pub(super) fn context_control(label: &str, enabled: bool) -> Component {
   Component::Button(Button {
      label: label.into(),
      icon: Some(Icon::Mana(if enabled { "CircleCheck" } else { "CircleMinus" }.into())),
      style: ButtonStyle::Pill,
      active: enabled,
      disabled: false,
   })
}

pub(super) fn can_submit(st: &WorkspaceState) -> bool {
   !st.input_text.trim().is_empty()
      || !st.composer_mentions.is_empty()
      || match st.composer_mode {
         ComposerMode::Chat => !st.composer_attachments.is_empty(),
         ComposerMode::Translate | ComposerMode::Explain => st.reply_target.is_some(),
      }
}

pub(super) fn send_control(st: &WorkspaceState) -> Component {
   let running = st.running.is_some();
   let enabled = running || (!st.busy() && can_submit(st));
   let label = if running {
      t().btn_cancel.to_owned()
   } else {
      let shortcut = if crate::runtime_caps().enter_submit { "Enter" } else { "Ctrl+Enter" };
      format!("{} ({shortcut})", ct().btn_send)
   };
   Component::Button(Button {
      label,
      icon: Some(Icon::Mana(if running { "Stop" } else { "SendMessage" }.into())),
      style: ButtonStyle::Icon,
      active: enabled,
      disabled: !enabled,
   })
}

pub(super) fn update_status(st: &WorkspaceState) {
   let Some(ui) = &st.ui else { return };
   let status = if let Some(run) = &st.running {
      format!(
         "{} {}",
         ct().thinking,
         format_elapsed(host::now().saturating_sub(run.started_at))
      )
   } else if st.submitting {
      ct().thinking.to_owned()
   } else {
      match st.composer_mode {
         ComposerMode::Translate => format!("→ {}", active_translate_language().native),
         ComposerMode::Explain => wt().quick_explain.to_owned(),
         ComposerMode::Chat => String::new(),
      }
   };
   let _ = ui.status_node.update(&Component::Text(Text {
      value: status,
      style: TextStyle::Muted,
      color: None,
   }));
}

pub(super) fn update_composer_chrome(st: &mut WorkspaceState) {
   let cs = ct();
   let ws_str = wt();
   let busy = st.busy();
   update_status(st);
   let send = send_control(st);
   let mode = st.composer_mode;
   let viewing_summary = st.view_summary_cid.is_some();
   let Some(ui) = st.ui.as_mut() else {
      return;
   };

   if let Some(tg) = &ui.context_toggle {
      let blocked = st.scope != "global" && active_channel_blocked();
      let _ = tg.update(&context_control(cs.toggle_context, st.include_context && !blocked));
   }
   if let Some(b) = &ui.quick_sum_btn {
      let _ = b.update(&Component::Button(Button {
         label: ws_str.quick_summarize.into(),
         icon: Some(Icon::Mana("ListBullets".into())),
         style: ButtonStyle::Icon,
         active: false,
         disabled: busy,
      }));
   }
   if let Some(b) = &ui.quick_tr_btn {
      let _ = b.update(&Component::Button(Button {
         label: ws_str.quick_translate.into(),
         icon: Some(Icon::Mana("Language".into())),
         style: ButtonStyle::Icon,
         active: mode == ComposerMode::Translate,
         disabled: busy,
      }));
   }
   if let Some(b) = &ui.quick_exp_btn {
      let _ = b.update(&Component::Button(Button {
         label: ws_str.quick_explain.into(),
         icon: Some(Icon::Mana("Sparkles".into())),
         style: ButtonStyle::Icon,
         active: mode == ComposerMode::Explain,
         disabled: busy,
      }));
   }
   if let Some(b) = &ui.pick_msg_btn {
      let _ = b.update(&Component::Button(Button {
         label: ws_str.btn_pick_message.into(),
         icon: Some(Icon::Mana("Quote".into())),
         style: ButtonStyle::Icon,
         active: st.show_msg_picker || st.reply_target.is_some(),
         disabled: current_place().channel.is_none(),
      }));
   }
   if let Some(b) = &ui.cmd_btn {
      let _ = b.update(&Component::Button(Button {
         label: cs.commands.into(),
         icon: Some(Icon::Mana("SlashBox".into())),
         style: ButtonStyle::Icon,
         active: st.ac_kind == Some(TriggerKind::Slash) && !st.ac_items.is_empty(),
         disabled: false,
      }));
   }

   let [mut file, message] = attachment_actions();
   if let Component::Button(ref mut btn) = file {
      btn.disabled = st.picking_files;
   }
   let _ = ui.attach_file.update(&file);
   let _ = ui.attach_message.update(&message);
   let _ = ui.attach_btn.update(&Component::Button(Button {
      label: cs.attachments.into(),
      icon: Some(Icon::Mana("PlusLarge".into())),
      style: ButtonStyle::Icon,
      active: false,
      disabled: st.picking_files,
   }));
   let _ = ui.send_btn.update(&send);

   let should_show_composer = !viewing_summary;
   if ui.composer_visible != should_show_composer {
      if should_show_composer {
         ui.root.insert(&ui.composer_col, None);
      } else {
         ui.root.remove(&ui.composer_col);
      }
      ui.composer_visible = should_show_composer;
   }
   let should_show_summary_footer = viewing_summary && !ui.summary_footer_children.is_empty();
   if ui.summary_footer_visible != should_show_summary_footer {
      if should_show_summary_footer {
         ui.root.insert(&ui.summary_footer, None);
      } else {
         ui.root.remove(&ui.summary_footer);
      }
      ui.summary_footer_visible = should_show_summary_footer;
   }
}

// ---------------------------------------------------------------------------
// Minimalist Chat Body (Conversation + Inline Quick Tasks + Summary Banner)
// ---------------------------------------------------------------------------

