
use crate::sunbird::plugin::{
   discord,
   host,
   stores,
   types::Icon,
   ui::{
      Align,
      Button,
      ButtonStyle,
      Component,
      Input,
      InputStyle,
      Node,
      Scroll,
      Shortcut,
      Space,
      Stack,
      Text,
      TextStyle,
      add_shortcut,
      current_place,
      open_floating_panel,
   },
};
use crate::util::is_channel_blocked;
use crate::{
   DIGESTS,
   Hook,
   Options,
   ct,
   refresh_digest_ui,
   wt,
};


use super::*;

pub(super) fn active_channel_blocked() -> bool {
   current_place().channel.is_some_and(|cid| {
      is_channel_blocked(&cid.to_string(), &Options::load().blocked_digest_channels)
   })
}

// ---------------------------------------------------------------------------
// Opening / toggling the minimalist chatbot sidebar
// ---------------------------------------------------------------------------

pub(crate) async fn toggle_or_open_workspace() {
   if is_open() {
      with_ws(|st| st.ui = None);
      return;
   }
   open_workspace(None).await;
}

pub(crate) async fn open_summary_in_workspace(channel_id: String) {
   DIGESTS.with_borrow_mut(|list| {
      if let Some(d) = list.iter_mut().find(|d| d.channel_id == channel_id) {
         d.unseen = false;
      }
   });
   crate::invalidate_channel_decoration(&channel_id);
   refresh_digest_ui();
   open_workspace(Some(channel_id)).await;
}

// Read the account once per opening, never per message or keystroke.
pub(crate) async fn refresh_profile() -> bool {
   let Some(id) = host::current_user() else {
      return with_ws(|st| st.profile.take().is_some());
   };
   let cached = stores::sql(
      "SELECT CAST(v AS TEXT) FROM users WHERE k = ? LIMIT 1".into(),
      vec![format!("{id:020}")],
   ).await.ok()
      .and_then(|rows| cell_text(rows.rows.first()?.first()))
      .and_then(|raw| serde_json::from_str(&raw).ok())
      .and_then(|user| AccountProfile::from_user(id, &user));
   let profile = match cached {
      Some(profile) => Some(profile),
      None if host::current_user() == Some(id) => discord::get(format!("/users/{id}")).await.ok()
         .and_then(|resp| serde_json::from_str(&resp.body).ok())
         .and_then(|user| AccountProfile::from_user(id, &user)),
      None => None,
   };
   if host::current_user() != Some(id) {
      return false;
   }
   with_ws(|st| {
      if st.profile == profile || (profile.is_none() && st.profile.as_ref().is_some_and(|p| p.id == id)) {
         return false;
      }
      st.profile = profile;
      true
   })
}

pub(crate) fn on_user_update(user: &serde_json::Value) {
   let Some(id) = host::current_user() else { return };
   if user.get("id").and_then(|v| v.as_str()) != Some(id.to_string().as_str()) || user.get("avatar").is_none() {
      return;
   }
   let Some(profile) = AccountProfile::from_user(id, user) else { return };
   if with_ws(|st| {
      if st.profile.as_ref() == Some(&profile) {
         return false;
      }
      st.profile = Some(profile);
      st.ui.is_some() && st.view_summary_cid.is_none()
   }) {
      render_workspace();
   }
}

pub(super) async fn open_workspace(summary_cid: Option<String>) {
   let scope = with_ws(|st| {
      if let Some(cid) = summary_cid {
         st.view_summary_cid = Some(cid);
         st.summary_section = "all".to_owned();
      }
      st.scope.clone()
   });

   if !with_ws(|st| st.busy() || (st.ui.is_some() && st.view_summary_cid.is_some())) {
      let (key, label) = resolve_active_chat_scope(&scope).await;
      let needs_load = with_ws(|st| st.scope_key != key || st.turns.is_empty());
      if needs_load {
         if let Some(turns) = load_chat_history(&key).await {
            with_ws(|st| st.switch_chat_scope(key, label, turns));
         } else {
            with_ws(|st| st.location_label = label);
         }
      }
   }

   if !is_open() {
      mount_sidebar_shell();
   }
   render_workspace();
   if refresh_profile().await && with_ws(|st| st.ui.is_some() && st.view_summary_cid.is_none() && !st.turns.is_empty()) {
      render_workspace();
   }
}

pub(super) fn attachment_actions() -> [Component; 2] {
   let labels = ct();
   let row = |label: &str, icon: &str, disabled| Component::Button(Button {
      label: label.into(),
      icon: Some(Icon::Mana(icon.into())),
      style: ButtonStyle::Ghost,
      active: false,
      disabled,
   });
   [
      row(labels.upload_file, "FileUp", false),
      row(labels.attach_message, "Quote", current_place().channel.is_none()),
   ]
}

pub(super) fn mount_sidebar_shell() {
   let cs = ct();
   let ws_str = wt();
   let (include_context, input_initial, look, docked, composer_visible) = with_ws(|st| {
      (
         st.include_context,
         st.input_text.clone(),
         st.panel_look(),
         st.effective_docked(),
         st.view_summary_cid.is_none(),
      )
   });

   let Ok(root) = Node::create(
      Hook::WsPanel.into(),
      &Component::Column(Stack {
         gap: Space::Sm,
         align: Align::Stretch,
         wrap: false,
      }),
   ) else {
      return;
   };

   // Minimalist header utility controls: Float/Dock + Clear
   let header_node = Node::create(
      Hook::WsPanel.into(),
      &Component::Row(Stack {
         gap: Space::None,
         align: Align::Center,
         wrap: false,
      }),
   )
   .ok();
   let caps = crate::runtime_caps();
   let mut dock_btn = None;
   let mut header_act_btn = None;
   if let Some(ref hdr) = header_node {
      if caps.docked_sidebar {
         if let Ok(b) = Node::create(
            Hook::WsDockToggle.into(),
            &Component::Button(Button {
               label: if docked { ws_str.btn_float } else { ws_str.btn_dock }.to_owned(),
               icon: Some(Icon::Mana(
                  if docked { "WindowLaunch" } else { "WindowReturn" }.to_owned(),
               )),
               style: ButtonStyle::Icon,
               active: false,
               disabled: false,
            }),
         ) {
            hdr.insert(&b, None);
            dock_btn = Some(b);
         }
      }
      if let Ok(b) = Node::create(
         Hook::WsHeaderAction.into(),
         &Component::Button(Button {
            label: cs.btn_clear.to_owned(),
            icon: Some(Icon::Mana("Trash".to_owned())),
            style: ButtonStyle::Icon,
            active: false,
            disabled: false,
         }),
      ) {
         hdr.insert(&b, None);
         header_act_btn = Some(b);
      }
   }

   // The digest uses the same navigation row for its back button and metadata.
   let Ok(top_bar) = Node::create(
      Hook::WsPanel.into(),
      &Component::Row(Stack {
         gap: Space::Xs,
         align: Align::Center,
         wrap: true,
      }),
   ) else {
      return;
   };
   root.insert(&top_bar, None);

   // Full-height flexible scroll area on fork (`Some(0)`), fixed bounded height on official Sunbird (`Some(380)`)
   let Ok(scroll) = Node::create(
      Hook::WsPanel.into(),
      &Component::Scroll(Scroll {
         max_height: if caps.flex_scroll { Some(0) } else { Some(380) },
         columns: 1,
      }),
   ) else {
      return;
   };
   let Ok(body_col) = Node::create(
      Hook::WsPanel.into(),
      &Component::Column(Stack {
         gap: Space::Sm,
         align: Align::Stretch,
         wrap: false,
      }),
   ) else {
      return;
   };
   scroll.insert(&body_col, None);
   root.insert(&scroll, None);

   // Pinned bottom summary action footer (shown only in summary view)
   let Ok(summary_footer) = Node::create(
      Hook::WsPanel.into(),
      &Component::Column(Stack {
         gap: Space::Xs,
         align: Align::Stretch,
         wrap: false,
      }),
   ) else {
      return;
   };
   if let Ok(div) = Node::create(Hook::WsPanel.into(), &Component::Divider) {
      summary_footer.insert(&div, None);
   }
   let Ok(summary_footer_row) = Node::create(
      Hook::WsPanel.into(),
      &Component::Row(Stack {
         gap: Space::Xs,
         align: Align::Center,
         wrap: true,
      }),
   ) else {
      return;
   };
   summary_footer.insert(&summary_footer_row, None);

   // Pinned bottom composer dock
   let Ok(composer_col) = Node::create(
      Hook::WsPanel.into(),
      &Component::Column(Stack {
         gap: Space::Xs,
         align: Align::Stretch,
         wrap: false,
      }),
   ) else {
      return;
   };
   if let Ok(div) = Node::create(Hook::WsPanel.into(), &Component::Divider) {
      composer_col.insert(&div, None);
   }
   let Ok(composer_aux) = Node::create(
      Hook::WsPanel.into(),
      &Component::Column(Stack {
         gap: Space::Xs,
         align: Align::Stretch,
         wrap: false,
      }),
   ) else {
      return;
   };
   composer_col.insert(&composer_aux, None);

   // Context and quick actions stay above the input at narrow widths.
   let Ok(tools_row) = Node::create(
      Hook::WsPanel.into(),
      &Component::Row(Stack {
         gap: Space::Md,
         align: Align::Center,
         wrap: true,
      }),
   ) else {
      return;
   };
   let context_toggle = Node::create(
      Hook::WsContextToggle.into(),
      &context_control(cs.toggle_context, include_context),
   )
   .ok();
   if let Some(ref tg) = context_toggle {
      tools_row.insert(tg, None);
   }
   // Keep the five related actions together when the toolbar wraps.
   let Ok(quick_actions) = Node::create(
      Hook::WsPanel.into(),
      &Component::Row(Stack {
         gap: Space::Xs,
         align: Align::Center,
         wrap: true,
      }),
   ) else {
      return;
   };
   tools_row.insert(&quick_actions, None);
   let quick_sum_btn = Node::create(
      Hook::WsQuickSummarize.into(),
      &Component::Button(Button {
         label: ws_str.quick_summarize.into(),
         icon: Some(Icon::Mana("ListBullets".into())),
         style: ButtonStyle::Icon,
         active: false,
         disabled: false,
      }),
   )
   .ok();
   if let Some(ref b) = quick_sum_btn {
      quick_actions.insert(b, None);
   }
   let quick_tr_btn = Node::create(
      Hook::WsQuickTranslate.into(),
      &Component::Button(Button {
         label: ws_str.quick_translate.into(),
         icon: Some(Icon::Mana("Language".into())),
         style: ButtonStyle::Icon,
         active: false,
         disabled: false,
      }),
   )
   .ok();
   if let Some(ref b) = quick_tr_btn {
      quick_actions.insert(b, None);
   }
   let quick_exp_btn = Node::create(
      Hook::WsQuickExplain.into(),
      &Component::Button(Button {
         label: ws_str.quick_explain.into(),
         icon: Some(Icon::Mana("Sparkles".into())),
         style: ButtonStyle::Icon,
         active: false,
         disabled: false,
      }),
   )
   .ok();
   if let Some(ref b) = quick_exp_btn {
      quick_actions.insert(b, None);
   }
   let pick_msg_btn = Node::create(
      Hook::WsPickMsgToggle.into(),
      &Component::Button(Button {
         label: ws_str.btn_pick_message.into(),
         icon: Some(Icon::Mana("Quote".into())),
         style: ButtonStyle::Icon,
         active: false,
         disabled: false,
      }),
   )
   .ok();
   if let Some(ref b) = pick_msg_btn {
      quick_actions.insert(b, None);
   }
   let cmd_btn = Node::create(
      Hook::WsCmdToggle.into(),
      &Component::Button(Button {
         label: cs.commands.into(),
         icon: Some(Icon::Mana("SlashBox".into())),
         style: ButtonStyle::Icon,
         active: false,
         disabled: false,
      }),
   )
   .ok();
   if let Some(ref b) = cmd_btn {
      quick_actions.insert(b, None);
   }
   let Ok(status_node) = Node::create(
      Hook::WsPanel.into(),
      &Component::Text(Text {
         value: String::new(),
         style: TextStyle::Muted,
         color: None,
      }),
   ) else {
      return;
   };
   tools_row.insert(&status_node, None);
   composer_col.insert(&tools_row, None);

   // Attached clickable Discord entity pills (shown ONCE right above the input box,
   // NEVER duplicated as plain text inside the input!)
   let Ok(mentions_row) = Node::create(
      Hook::WsPanel.into(),
      &Component::Row(Stack {
         gap: Space::Xs,
         align: Align::Center,
         wrap: true,
      }),
   ) else {
      return;
   };
   composer_col.insert(&mentions_row, None);

   let Ok(input_row) = Node::create(
      Hook::WsPanel.into(),
      &Component::Row(Stack {
         gap: Space::Xs,
         align: Align::Center,
         wrap: false,
      }),
   ) else {
      return;
   };
   let Ok(attach_btn) = Node::create(
      Hook::WsAttachBtn.into(),
      &Component::Button(Button {
         label: cs.attachments.into(),
         icon: Some(Icon::Mana("PlusLarge".into())),
         style: ButtonStyle::Icon,
         active: false,
         disabled: false,
      }),
   ) else {
      return;
   };
   let [file, message] = attachment_actions();
   let Ok(attach_file) = Node::create(Hook::WsAttachUpload.into(), &file) else { return };
   let Ok(attach_message) = Node::create(Hook::WsAttachMsg.into(), &message) else { return };
   attach_btn.insert(&attach_file, None);
   attach_btn.insert(&attach_message, None);
   let Ok(input_node) = Node::create(
      Hook::WsInput.into(),
      &Component::Input(Input {
         initial: input_initial,
         placeholder: cs.input_placeholder.to_owned(),
         style: InputStyle::Plain,
         multiline: true,
      }),
   ) else {
      return;
   };
   let Ok(send_btn) = Node::create(Hook::WsSend.into(), &with_ws(|st| send_control(st))) else {
      return;
   };
   input_row.insert(&attach_btn, None);
   input_row.insert(&input_node, None);
   input_row.insert(&send_btn, None);
   composer_col.insert(&input_row, None);

   let summary_footer_visible = !composer_visible;
   if composer_visible {
      root.insert(&composer_col, None);
   } else {
      root.insert(&summary_footer, None);
   }

   let submit_shortcut = add_shortcut(
      Hook::WsSubmitShortcut.into(),
      &Shortcut {
         key:   "enter".to_owned(),
         ctrl:  true,
         shift: false,
         alt:   false,
      },
   )
   .ok();

   if let Ok(mounted) = open_floating_panel(cs.title, look, &root, header_node.as_ref()) {
      with_ws(|st| {
         st.ui = Some(SidebarUi {
            mounted,
            _submit_shortcut: submit_shortcut,
            root,
            header_node,
            dock_btn,
            header_act_btn,
            top_bar,
            top_bar_children: Vec::new(),
            scroll_node: scroll,
            body_col,
            body_children: Vec::new(),
            summary_nav: None,
            summary_status: None,
            scroll_view: None,
            summary_footer,
            summary_footer_row,
            summary_footer_children: Vec::new(),
            summary_footer_visible,
            composer_col,
            composer_aux,
            aux_children: Vec::new(),
            context_toggle,
            quick_sum_btn,
            quick_tr_btn,
            quick_exp_btn,
            pick_msg_btn,
            cmd_btn,
            status_node,
            mentions_row,
            mentions_children: Vec::new(),
            _input_row: input_row,
            attach_btn,
            attach_file,
            attach_message,
            input_node,
            send_btn,
            composer_visible,
         });
      });
   }
}

// ---------------------------------------------------------------------------
// Main render pipeline for the minimalist Chatbot sidebar
// ---------------------------------------------------------------------------

