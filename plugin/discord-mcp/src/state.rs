use std::cell::RefCell;

use crate::sunbird::plugin::{
   appearance,
   gateway, tweaks,
   types::Snowflake,
   ui::{
      Action, Completions, Decorator, DmList, MessageFold,
      Mounted, Node, UserPanel, VoiceStatus,
   },
};
use crate::*;

pub(crate) struct Held {
   pub(crate) _subs:           Vec<gateway::Subscription>,
   pub(crate) _actions:        Vec<Action>,
   pub(crate) _mounted:        Vec<Mounted>,
   pub(crate) themes:          Vec<appearance::Look>,
   pub(crate) fonts:           Option<appearance::Look>,
   pub(crate) timestamps:      Option<appearance::Look>,
   pub(crate) tweaks:          Vec<(String, tweaks::Held)>,
   pub(crate) silenced_sounds: Vec<(String, tweaks::Held)>,
   pub(crate) imported_sounds: Vec<(String, tweaks::Held)>,
   pub(crate) voice_status:    Option<VoiceStatus>,
   pub(crate) completions:     Option<Completions>,
   pub(crate) message_fold:    Option<MessageFold>,
   pub(crate) folder_icons:    Vec<(u64, Mounted)>,
   pub(crate) image_lens:      Option<Mounted>,
   pub(crate) dm_list:         Option<DmList>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LangPickerTarget {
   PluginUi,
   TranslateTarget,
}

pub(crate) struct TranslateModalState {
   pub(crate) _mounted:    Mounted,
   pub(crate) select_node: Node,
   pub(crate) count_node:  Node,
   pub(crate) selected:    String,
   pub(crate) target:      LangPickerTarget,
}

pub(crate) struct CustomModalState {
   pub(crate) _mounted: Mounted,
   pub(crate) bin:      String,
   pub(crate) args:     String,
   pub(crate) mode:     String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DigestStatus {
   Fetching,
   Running,
   Ready,
   Error,
}

pub(crate) struct ChannelDigest {
   pub(crate) channel_id:    String,
   pub(crate) channel_name:  String,
   pub(crate) guild_id:      Option<String>,
   pub(crate) guild_name:    Option<String>,
   pub(crate) task_id:       Option<String>,
   pub(crate) status:        DigestStatus,
   pub(crate) started_at:    u64,
   pub(crate) updated_at:    u64,
   pub(crate) message_count: usize,
   pub(crate) requested_count: Option<usize>,
   pub(crate) provider:      Option<String>,
   pub(crate) result:        Option<String>,
   pub(crate) error:         Option<String>,
   pub(crate) entities:      ResolvedEntities,
   pub(crate) unseen:        bool,
   pub(crate) reconnecting:  bool,
   pub(crate) offline_since: Option<u64>,
   pub(crate) generation:    u64,
}

impl ChannelDigest {
   pub(crate) fn location_label(&self) -> String {
      let ch = if self.channel_name.starts_with('#')
         || self.channel_name.starts_with('@')
         || self.channel_name.starts_with("DM")
      {
         self.channel_name.clone()
      } else {
         format!("#{}", self.channel_name)
      };
      match self.guild_name.as_deref().filter(|s| !s.is_empty()) {
         Some(g) => format!("{ch} · {g}"),
         None => ch,
      }
   }

   pub(crate) fn is_active(&self) -> bool {
      matches!(self.status, DigestStatus::Fetching | DigestStatus::Running)
   }

   pub(crate) fn is_panel_visible(&self) -> bool {
      self.is_active()
         || matches!(self.status, DigestStatus::Error)
         || (self.status == DigestStatus::Ready && self.unseen)
   }
}

#[derive(Clone)]
pub(crate) struct RecentChannelMessage {
   pub(crate) id:                String,
   pub(crate) ts:                String,
   pub(crate) author_id:         String,
   pub(crate) author_name:       String,
   pub(crate) author_avatar_url: Option<String>,
   pub(crate) raw_content:       String,
   pub(crate) display_content:   String,
   pub(crate) reply_to_author:   Option<String>,
   pub(crate) reply_to_snippet:  Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MessageTaskKind {
   Translate,
   Explain,
   Summarize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MessageTaskStatus {
   Running,
   Done,
   Error,
}

#[derive(Clone)]
pub(crate) struct MessageTaskRecord {
   pub(crate) id:                String,
   pub(crate) kind:              MessageTaskKind,
   pub(crate) bridge_task_id:    Option<String>,
   pub(crate) message_id:        Option<String>,
   pub(crate) channel_id:        Option<String>,
   pub(crate) author:            String,
   pub(crate) source_text:       String,
   pub(crate) target_lang:       String,
   pub(crate) status:            MessageTaskStatus,
   pub(crate) started_at:        u64,
   pub(crate) provider:          Option<String>,
   pub(crate) result:            Option<String>,
   pub(crate) error:             Option<String>,
   pub(crate) entities:          ResolvedEntities,
   pub(crate) inline_note_shown: bool,
}

pub(crate) struct HeaderDigestState {
   pub(crate) _mounted: Mounted,
   pub(crate) button:   Node,
}

pub(crate) const MAX_NOTES: usize = 120;
pub(crate) const MAX_DIGESTS: usize = 30;
pub(crate) const MAX_MSG_TASKS: usize = 30;
pub(crate) const CHANNEL_CTX_TTL_MS: u64 = 20_000;
pub(crate) const DIGEST_HARD_TIMEOUT_MS: u64 = 300_000;
pub(crate) const DIGEST_OFFLINE_TIMEOUT_MS: u64 = 90_000;

pub(crate) struct CachedChannelContext {
   pub(crate) channel_id: String,
   pub(crate) limit:      usize,
   pub(crate) fetched_at: u64,
   pub(crate) messages:   Vec<RecentChannelMessage>,
   pub(crate) entities:   ResolvedEntities,
}

thread_local! {
   pub(crate) static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
   pub(crate) static NOTES: RefCell<Vec<(Snowflake, String)>> = const { RefCell::new(Vec::new()) };
   pub(crate) static DECORATOR: RefCell<Option<Decorator>> = const { RefCell::new(None) };
   pub(crate) static CHANNEL_DECORATOR: RefCell<Option<Decorator>> = const { RefCell::new(None) };
   pub(crate) static USER_PANEL: RefCell<Option<UserPanel>> = const { RefCell::new(None) };
   pub(crate) static HEADER_DIGEST: RefCell<Option<HeaderDigestState>> = const { RefCell::new(None) };
   pub(crate) static DIGESTS: RefCell<Vec<ChannelDigest>> = const { RefCell::new(Vec::new()) };
   pub(crate) static DIGEST_GEN: RefCell<u64> = const { RefCell::new(1) };
   pub(crate) static MSG_TASK_SEQ: RefCell<u64> = const { RefCell::new(1) };
   pub(crate) static PANEL_PRIMARY_CHANNEL: RefCell<Option<String>> = const { RefCell::new(None) };
   pub(crate) static LAST_PLACE_CHANNEL: RefCell<Option<Snowflake>> = const { RefCell::new(None) };
   pub(crate) static DIGEST_SYNCED: RefCell<bool> = const { RefCell::new(false) };
   pub(crate) static TRANSLATE_MODAL: RefCell<Option<TranslateModalState>> = const { RefCell::new(None) };
   pub(crate) static CUSTOM_MODAL: RefCell<Option<CustomModalState>> = const { RefCell::new(None) };
   pub(crate) static STATUS_MODAL: RefCell<Option<Mounted>> = const { RefCell::new(None) };
   pub(crate) static CHANNEL_CTX_CACHE: RefCell<Option<CachedChannelContext>> = const { RefCell::new(None) };
   pub(crate) static USER_PRESENCES: RefCell<std::collections::BTreeMap<String, u32>> =
      const { RefCell::new(std::collections::BTreeMap::new()) };
}

pub(crate) fn user_presence_color(uid: &str) -> Option<u32> {
   USER_PRESENCES.with_borrow(|map| map.get(uid).copied())
}

pub(crate) fn record_user_presence(uid: &str, status: &str) {
   let color = match status {
      "online" => Some(0x23A55A),
      "idle" => Some(0xF0B232),
      "dnd" => Some(0xF23F43),
      _ => None,
   };
   USER_PRESENCES.with_borrow_mut(|map| {
      if let Some(c) = color {
         if map.len() > 2000 && !map.contains_key(uid) {
            if let Some(first) = map.keys().next().cloned() {
               map.remove(&first);
            }
         }
         map.insert(uid.to_owned(), c);
      } else {
         map.remove(uid);
      }
   });
}

