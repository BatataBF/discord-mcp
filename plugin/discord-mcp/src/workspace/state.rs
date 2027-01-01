use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::sunbird::plugin::{
   host,
   types::Icon,
   ui::{
      Button,
      ButtonStyle,
      Component,
      FloatingPanel,
      Mounted,
      Node,
      PanelHeight,
      PanelWidth,
      Scroll,
      Text,
      TextStyle,
      current_place,
      set_floating_panel,
   },
};
use crate::util::{
   ProposedAction,
   TriggerKind,
   discord_avatar_url,
};
use crate::{
   DIGESTS,
   DigestStatus,
   Hook,
   MessageTaskKind,
   MessageTaskRecord,
   MessageTaskStatus,
   RecentChannelMessage,
   ResolvedEntities,
   dt,
   format_elapsed,
   wt,
};


use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ComposerMode {
   Chat,
   Translate,
   Explain,
}

#[derive(Clone, Debug)]
pub(crate) enum ChatActionStatus {
   Pending,
   Sending,
   Executed(String),
   Cancelled,
}

#[derive(Clone)]
pub(crate) struct ChatTurn {
   pub(crate) role:     String,
   pub(crate) content:  String,
   pub(crate) provider: Option<String>,
   pub(crate) ts:       u64,
   pub(crate) draft:    Option<String>,
   pub(crate) actions:  Vec<(ProposedAction, ChatActionStatus)>,
   pub(crate) entities: ResolvedEntities,
}

#[derive(Clone)]
pub(super) struct AutocompleteCandidate {
   pub(super) primary:        String,
   pub(super) secondary:      Option<String>,
   pub(super) avatar_url:     Option<String>,
   pub(super) presence_color: Option<u32>,
   pub(super) icon_name:      Option<String>,
   pub(super) badge_color:    Option<u32>,
   pub(super) insert:         String,
   pub(super) wire:           Option<String>,
   pub(super) auto_execute:   bool,
   pub(super) slash_command:  Option<String>,
}

#[derive(Clone)]
pub(super) struct SearchMatch {
   pub(super) guild_name: String,
   pub(super) message_id: String,
   pub(super) author:     String,
   pub(super) timestamp:  String,
   pub(super) content:    String,
   pub(super) jump_url:   String,
}

#[derive(Clone)]
pub(super) enum WsActionKind {
   // Chat actions
   ChatScope(String),
   ChatPage(usize),
   ChatRetry(String),
   Copy(String),
   Insert(String),
   ReplyInDiscord { message_id: String, text: String },
   FollowUpChat(String),
   ConfirmAction(usize, usize),
   CancelAction(usize, usize),
   // Autocomplete & message picker
   PickAutocomplete(usize),
   PickRecentMessage(usize),
   RemoveAttachment(usize),
   // Inline summary view actions
   SummaryBack,
   DigestStart(String, Option<usize>),
   DigestCancel(String),
   DigestRetry(String),
   DigestDismiss(String),
   DigestOpen(String),
   // Inline quick message task retry / dismiss
   RetryMessageTask(String),
   DismissMessageTask,
   // Search result actions
   OpenJumpUrl(String),
   QuoteSearchMatch(usize),
}

pub(super) struct ChatRunningTask {
   pub(super) run_gen:      u64,
   pub(super) task_id:      String,
   pub(super) scope_key:    String,
   pub(super) started_at:   u64,
   pub(super) entities:     ResolvedEntities,
   pub(super) prompt:       String,
   pub(super) context_blob: String,
   pub(super) channel_id:   String,
   pub(super) tool_round:   u8,
}

#[derive(Clone, Debug)]
pub(super) struct ComposerAttachment {
   pub(super) path: String,
   pub(super) name: String,
   pub(super) size: u64,
   pub(super) kind: String,
}

pub(super) fn format_attach_size(bytes: u64) -> String {
   if bytes < 1024 {
      format!("{bytes} B")
   } else if bytes < 1024 * 1024 {
      format!("{:.1} KB", bytes as f64 / 1024.0)
   } else {
      format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
   }
}

pub(super) struct SidebarUi {
   pub(super) mounted:           Mounted,
   pub(super) _submit_shortcut:  Option<Mounted>,
   pub(super) root:              Node,
   pub(super) header_node:       Option<Node>,
   pub(super) dock_btn:          Option<Node>,
   pub(super) header_act_btn:    Option<Node>,
   pub(super) top_bar:           Node,
   pub(super) top_bar_children:  Vec<Node>,
   pub(super) scroll_node:       Node,
   pub(super) body_col:          Node,
   pub(super) body_children:     Vec<Node>,
   pub(super) summary_nav:       Option<Node>,
   pub(super) summary_status:    Option<Node>,
   pub(super) scroll_view:       Option<(String, String)>,
   pub(super) summary_footer:    Node,
   pub(super) summary_footer_row: Node,
   pub(super) summary_footer_children: Vec<Node>,
   pub(super) summary_footer_visible:  bool,
   pub(super) composer_col:      Node,
   pub(super) composer_aux:      Node,
   pub(super) aux_children:      Vec<Node>,
   pub(super) context_toggle:    Option<Node>,
   pub(super) quick_sum_btn:     Option<Node>,
   pub(super) quick_tr_btn:      Option<Node>,
   pub(super) quick_exp_btn:     Option<Node>,
   pub(super) pick_msg_btn:      Option<Node>,
   pub(super) cmd_btn:           Option<Node>,
   pub(super) status_node:       Node,
   pub(super) mentions_row:      Node,
   pub(super) mentions_children: Vec<Node>,
   pub(super) _input_row:        Node,
   pub(super) attach_btn:        Node,
   pub(super) attach_file:       Node,
   pub(super) attach_message:    Node,
   pub(super) input_node:        Node,
   pub(super) send_btn:          Node,
   pub(super) composer_visible:  bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct AccountProfile {
   pub(super) id: u64,
   pub(super) name: String,
   pub(super) avatar: String,
}

impl AccountProfile {
   pub(super) fn from_user(id: u64, user: &serde_json::Value) -> Option<Self> {
      let field = |key: &str| user.get(key)?.as_str().map(str::trim).filter(|s| !s.is_empty());
      let name = field("global_name").or_else(|| field("username"))?;
      let avatar = discord_avatar_url(None, &id.to_string(), None, field("avatar"), field("discriminator"));
      Some(Self { id, name: name.to_owned(), avatar })
   }
}

pub(super) struct WorkspaceState {
   pub(super) profile:              Option<AccountProfile>,
   pub(super) ui:                   Option<SidebarUi>,
   pub(super) docked:               bool,
   pub(super) user_dock_pref:       Option<bool>,
   // Chat state
   pub(super) scope:                String,
   pub(super) scope_key:            String,
   pub(super) location_label:       String,
   pub(super) include_context:      bool,
   pub(super) composer_mode:        ComposerMode,
   pub(super) drafts:               BTreeMap<String, String>,
   pub(super) input_text:           String,
   pub(super) composer_mentions:    Vec<(String, String)>,
   pub(super) composer_attachments: Vec<ComposerAttachment>,
   pub(super) picking_files:        bool,
   pub(super) turns:                Vec<ChatTurn>,
   pub(super) page:                usize,
   pub(super) submitting:          bool,
   pub(super) run_gen:             u64,
   pub(super) running:             Option<ChatRunningTask>,
   // Autocomplete & message picker (mutually exclusive!)
   pub(super) ac_trigger_start:    usize,
   pub(super) ac_kind:             Option<TriggerKind>,
   pub(super) ac_query:            String,
   pub(super) ac_items:            Vec<AutocompleteCandidate>,
   pub(super) ac_seq:              u64,
   pub(super) show_msg_picker:     bool,
   pub(super) recent_channel_id:   Option<String>,
   pub(super) recent_messages:     Vec<RecentChannelMessage>,
   pub(super) reply_target:        Option<RecentChannelMessage>,
   // Inline summary view (when viewing a generated channel digest)
   pub(super) view_summary_cid:    Option<String>,
   pub(super) summary_section:     String,
   // Latest quick translate/explain task displayed inline
   pub(super) active_msg_task_id:  Option<String>,
   // Search results shown inline in Chat
   pub(super) search_query:        Option<String>,
   pub(super) search_results:      Vec<SearchMatch>,
   // Dynamic action & link tables for current frame
   pub(super) actions:             Vec<WsActionKind>,
   pub(super) links:               Vec<(String, bool)>,
}

impl Default for WorkspaceState {
   fn default() -> Self {
      Self {
         ui:                  None,
         profile:             None,
         docked:              false,
         user_dock_pref:      None,
         scope:               "channel".to_owned(),
         scope_key:           "global".to_owned(),
         location_label:      "Global".to_owned(),
         include_context:     true,
         composer_mode:       ComposerMode::Chat,
         drafts:              BTreeMap::new(),
         input_text:           String::new(),
         composer_mentions:    Vec::new(),
         composer_attachments: Vec::new(),
         picking_files:        false,
         turns:                Vec::new(),
         page:                0,
         submitting:          false,
         run_gen:             0,
         running:             None,
         ac_trigger_start:    0,
         ac_kind:             None,
         ac_query:            String::new(),
         ac_items:            Vec::new(),
         ac_seq:              0,
         show_msg_picker:     false,
         recent_channel_id:   None,
         recent_messages:     Vec::new(),
         reply_target:        None,
         view_summary_cid:    None,
         summary_section:     "all".to_owned(),
         active_msg_task_id:  None,
         search_query:        None,
         search_results:      Vec::new(),
         actions:             Vec::new(),
         links:               Vec::new(),
      }
   }
}

impl WorkspaceState {
   pub(super) fn busy(&self) -> bool {
      self.submitting
         || self.running.is_some()
         || self.turns.iter().any(|turn| {
            turn
               .actions
               .iter()
               .any(|(_, status)| matches!(status, ChatActionStatus::Sending))
         })
   }

   pub(super) fn switch_chat_scope(&mut self, key: String, label: String, turns: Vec<ChatTurn>) {
      if self.scope_key != key {
         if !self.input_text.is_empty() {
            if self.drafts.len() >= 20 {
               if let Some(oldest) = self.drafts.keys().next().cloned() {
                  self.drafts.remove(&oldest);
               }
            }
            self.drafts
               .insert(self.scope_key.clone(), std::mem::take(&mut self.input_text));
         }
         self.input_text = self.drafts.remove(&key).unwrap_or_default();
         self.composer_mentions.clear();
         self.ac_kind = None;
         self.ac_query.clear();
         self.ac_items.clear();
         self.show_msg_picker = false;
         if let Some(ui) = &self.ui {
            ui.input_node.set_input(&self.input_text);
         }
      }
      self.scope_key = key;
      self.location_label = label;
      self.turns = turns;
      self.page = 0;
   }

   pub(super) fn effective_docked(&self) -> bool {
      let caps = crate::runtime_caps();
      if !caps.docked_sidebar {
         return false;
      }
      self.user_dock_pref.unwrap_or(true)
   }

   pub(super) fn panel_look(&self) -> FloatingPanel {
      if self.effective_docked() {
         FloatingPanel {
            at:            Some(DOCK_AT),
            minimized:     false,
            drag_anywhere: false,
            minimizable:   true,
            closable:      true,
            max_height:    PanelHeight::Fit,
            width:         PanelWidth::Fixed(WIDTH_DOCK_DEFAULT),
            min_width:     Some(320.0),
            max_width:     Some(960.0),
         }
      } else {
         FloatingPanel {
            at:            Some(FLOAT_AT),
            minimized:     false,
            drag_anywhere: false,
            minimizable:   true,
            closable:      true,
            max_height:    PanelHeight::Fixed(640.0),
            width:         PanelWidth::Fixed(WIDTH_FLOAT_DEFAULT),
            min_width:     Some(400.0),
            max_width:     Some(960.0),
         }
      }
   }
}

thread_local! {
   pub(super) static WS: RefCell<Option<WorkspaceState>> = const { RefCell::new(None) };
   pub(crate) static MSG_TASKS: RefCell<Vec<MessageTaskRecord>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn with_ws<R>(f: impl FnOnce(&mut WorkspaceState) -> R) -> R {
   WS.with_borrow_mut(|slot| {
      let st = slot.get_or_insert_with(WorkspaceState::default);
      f(st)
   })
}

pub(crate) fn is_open() -> bool {
   WS.with_borrow(|slot| slot.as_ref().is_some_and(|st| st.ui.is_some()))
}

pub(crate) fn on_runtime_capabilities_changed() {
   let caps = crate::runtime_caps();
   let should_redraw = with_ws(|st| {
      st.docked = st.effective_docked();
      let docked = st.docked;
      let look = st.panel_look();
      let Some(ui) = st.ui.as_mut() else {
         return false;
      };
      if caps.docked_sidebar && ui.dock_btn.is_none() {
         if let Some(ref hdr) = ui.header_node {
            let ws_str = wt();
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
               hdr.insert(&b, ui.header_act_btn.as_ref());
               ui.dock_btn = Some(b);
            }
         }
      }
      let _ = set_floating_panel(&ui.mounted, look);
      let _ = ui.scroll_node.update(&Component::Scroll(Scroll {
         max_height: if caps.flex_scroll { Some(0) } else { Some(380) },
         columns: 1,
      }));
      true
   });
   if should_redraw {
      render_workspace();
   }
}

pub(crate) fn has_active_tasks() -> bool {
   let chat_active = WS.with_borrow(|slot| {
      slot.as_ref()
         .is_some_and(|st| st.submitting || st.running.is_some())
   });
   if chat_active {
      return true;
   }
   MSG_TASKS.with_borrow(|list| list.iter().any(|t| t.status == MessageTaskStatus::Running))
}

pub(crate) fn notify_message_task_updated(task_id: &str, _kind: MessageTaskKind, focus_if_open: bool) {
   let open = is_open();
   with_ws(|st| {
      if focus_if_open || (st.view_summary_cid.is_none() && st.active_msg_task_id.as_deref() == Some(task_id)) {
         st.active_msg_task_id = Some(task_id.to_owned());
         st.view_summary_cid = None;
      }
   });
   if open {
      render_workspace();
   }
}

pub(crate) fn reading_summary(cid: &str) -> bool {
   is_open() && with_ws(|st| st.view_summary_cid.as_deref() == Some(cid))
}

pub(super) fn digest_status_label(status: DigestStatus, reconnecting: bool, started_at: u64) -> Component {
   let ds = dt();
   let stage = if status == DigestStatus::Fetching {
      ds.fetching
   } else if reconnecting {
      ds.reconnecting
   } else {
      ds.generating
   };
   let elapsed = format_elapsed(host::now().saturating_sub(started_at));
   Component::Text(Text {
      value: format!("{stage} · {elapsed}"),
      style: TextStyle::Body,
      color: None,
   })
}

// Keep the cancel button mounted while the timer and connection status change.
pub(crate) fn refresh_digest_tick(cid: &str) {
   let status = DIGESTS.with_borrow(|list| {
      list.iter().find(|d| d.channel_id == cid && d.is_active())
         .map(|d| digest_status_label(d.status, d.reconnecting, d.started_at))
   });
   if let Some(label) = status.filter(|_| reading_summary(cid)) {
      let updated = with_ws(|st| st.ui.as_ref().and_then(|ui| ui.summary_status.as_ref())
         .is_some_and(|node| node.update(&label).is_ok()));
      if updated {
         return;
      }
   }
   notify_digest_updated(cid);
}

pub(crate) fn visible_digest() -> Option<String> {
   if !is_open() {
      return None;
   }
   with_ws(|st| st.view_summary_cid.clone())
      .or_else(|| current_place().channel.map(|id| id.to_string()))
}

pub(crate) fn notify_digest_updated(channel_id: &str) {
   if visible_digest().as_deref() == Some(channel_id) {
      render_workspace();
   }
}

// ---------------------------------------------------------------------------
// Shared rich markdown and entity rendering
// ---------------------------------------------------------------------------

