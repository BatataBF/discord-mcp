

mod bridge;
mod commands;
mod config;
mod context;
mod dialogs;
mod digest;
mod hooks;
mod i18n;
mod i18n_extra;
mod languages;
mod rpc;
mod settings_ui;
mod state;
mod tasks;
mod util;
mod workspace;

use crate::sunbird::plugin::{
   entities::Message,
   gateway, host, http, settings, storage,
   types::{Icon, Place, Snowflake},
   ui::{
      Button, ButtonStyle, Component, MenuTarget, Node, Piece, Rendered, Select, Shortcut, Text, TextStyle, add_shortcut, add_user_panel, choose,
      current_place, decorate, mount, toast,
   },
};
use sunbird_sdk::{Decoration, Slot};
pub(crate) use crate::exports::sunbird::plugin::ui_handler::Event as UiEvent;

pub(crate) use bridge::{bridge_request, platform_name, resolve_dm_channel, sync_outbox_path};
pub(crate) use config::{
   active_language, active_translate_language, ct, dt, load_plugin_ui_lang,
   load_translate_target_lang, migrate_legacy_connection_settings, runtime_caps,
   save_plugin_ui_lang, save_translate_target_lang, sync_runtime_capabilities, t, wt, Options, AI_PROVIDER_OPTIONS, EXEC_MODE_OPTIONS, HOVER_VISIBILITY_CACHE,
   MAX_EVENT_JSON_BYTES, PLUGIN_VERSION,
};
pub(crate) use context::{
   batch_lookup_users_in_cache, digest_context,
   enrich_entities_for_text, fetch_channel_context_rich, lookup_cached_guild_name, register_media_item, resolve_channel_context, ResolvedEntities,
};
pub(crate) use dialogs::{
   build_select_entries, open_bridge_status_dialog, open_custom_tool_dialog,
   open_language_picker_dialog,
};
pub(crate) use digest::{
   cancel_channel_digest, dismiss_channel_digest, format_elapsed,
   handle_channel_digest_trigger, invalidate_channel_decoration,
   poll_digests_tick, refresh_digest_ui, render_channel_decoration, start_channel_digest,
   start_channel_digest_with_limit,
};
pub(crate) use hooks::Hook;
pub(crate) use languages::{
   build_channel_digest_prompt, build_explain_prompt, build_summary_prompt, build_translate_prompt,
   filter_languages, find_by_code, resolve_language, Language, DEFAULT_LANG_CODE,
   DEFAULT_TRANSLATE_LANG_CODE,
};
pub(crate) use rpc::process_rpc_queue;
pub(crate) use settings_ui::{apply_language_globally, define_settings_page, register_ui_actions};
pub(crate) use state::*;
pub(crate) use tasks::{
   clear_note, icon_choice, is_full_json_event, set_note, submit_message_task, MessageTaskRequest,
};
pub(crate) use util::{
   canonical_media_key, collect_mention_ids, encode_base64, friendly_link_label,
   is_channel_blocked, is_discord_media_url, is_gif_url, is_loopback_url, is_safe_http_url,
   is_safe_theme_filename, resolve_discord_syntax, strip_gif_urls, truncate_utf8, url_encode,
   url_path_ext, MediaItem,
};

struct DiscordMcp;

#[sunbird_sdk::plugin(
   tags: Hook,
   grants: [http, discord_read, discord_write, gateway],
   description: "MCP, CLI, and inline AI integration for Discord Phoenix.",
   version: "1.1.0",
   author: "estereg",
   min_sunbird: "2026.12.19.2012",
   enabled: true,
)]
impl Plugin for DiscordMcp {
   async fn init() -> Result<(), String> {
      define_settings_page();
      migrate_legacy_connection_settings();

      let mut subs = Vec::new();
      let filter = gateway::Filter {
         channel: None,
         guild: None,
         author: None,
      };
      for ev in [
         "MESSAGE_CREATE",
         "MESSAGE_UPDATE",
         "MESSAGE_DELETE",
         "MESSAGE_DELETE_BULK",
         "MESSAGE_REACTION_ADD",
         "MESSAGE_REACTION_REMOVE",
         "MESSAGE_REACTION_REMOVE_ALL",
         "MESSAGE_REACTION_REMOVE_EMOJI",
         "MESSAGE_POLL_VOTE_ADD",
         "MESSAGE_POLL_VOTE_REMOVE",
         "VOICE_STATE_UPDATE",
         "VOICE_SERVER_UPDATE",
         "VOICE_CHANNEL_STATUS_UPDATE",
         "CALL_CREATE",
         "CALL_UPDATE",
         "CALL_DELETE",
         "STAGE_INSTANCE_CREATE",
         "STAGE_INSTANCE_UPDATE",
         "STAGE_INSTANCE_DELETE",
         "CHANNEL_CREATE",
         "CHANNEL_UPDATE",
         "CHANNEL_DELETE",
         "CHANNEL_PINS_UPDATE",
         "THREAD_CREATE",
         "THREAD_UPDATE",
         "THREAD_DELETE",
         "THREAD_LIST_SYNC",
         "GUILD_CREATE",
         "GUILD_UPDATE",
         "GUILD_DELETE",
         "GUILD_MEMBER_ADD",
         "GUILD_MEMBER_UPDATE",
         "GUILD_MEMBER_REMOVE",
         "GUILD_ROLE_CREATE",
         "GUILD_ROLE_UPDATE",
         "GUILD_ROLE_DELETE",
         "GUILD_BAN_ADD",
         "GUILD_BAN_REMOVE",
         "GUILD_EMOJIS_UPDATE",
         "GUILD_STICKERS_UPDATE",
         "GUILD_SOUNDBOARD_SOUNDS_UPDATE",
         "GUILD_SCHEDULED_EVENT_CREATE",
         "GUILD_SCHEDULED_EVENT_UPDATE",
         "GUILD_SCHEDULED_EVENT_DELETE",
         "READY",
         "READY_SUPPLEMENTAL",
         "SESSIONS_REPLACE",
         "PASSIVE_UPDATE_V2",
         "STREAM_CREATE",
         "STREAM_DELETE",
         "VOICE_STATE_UPDATE_BATCH",
         "RELATIONSHIP_UPDATE",
         "RELATIONSHIP_ADD",
         "RELATIONSHIP_REMOVE",
         "TYPING_START",
         "PRESENCE_UPDATE",
         "USER_UPDATE",
         "USER_NOTE_UPDATE",
         "USER_SETTINGS_PROTO_UPDATE",
         "MESSAGE_ACK",
      ] {
         if let Ok(sub) = gateway::subscribe(Hook::Event.into(), ev.into(), filter.clone()) {
            subs.push(sub);
         }
      }

      let actions = register_ui_actions();

      if let Ok(dec) = decorate(Hook::NoteDecorate.into(), Decoration::MessageContentMarkup.name(), 0) {
         DECORATOR.with_borrow_mut(|slot| *slot = Some(dec));
      }
      if let Ok(ch_dec) = decorate(Hook::ChannelDecorate.into(), Decoration::ChannelEnd.name(), 0) {
         CHANNEL_DECORATOR.with_borrow_mut(|slot| *slot = Some(ch_dec));
      }
      if let Ok(panel) = add_user_panel(None) {
         USER_PANEL.with_borrow_mut(|slot| *slot = Some(panel));
      }
      if let Ok(btn) = Node::create(
         Hook::HeaderDigestBtn.into(),
         &Component::Button(Button {
            label: t().menu_channel_digest.to_owned(),
            icon: Some(Icon::Mana("ListBullets".to_owned())),
            style: ButtonStyle::Icon,
            active: false,
            disabled: false,
         }),
      ) {
         if let Ok(mounted) = mount(Slot::HeaderActions.name(), &btn) {
            HEADER_DIGEST.with_borrow_mut(|slot| {
               *slot = Some(HeaderDigestState {
                  _mounted: mounted,
                  button: btn,
               });
            });
         }
      }

      let mut mounted_handles = Vec::new();
      if let Ok(chat_btn) = Node::create(
         Hook::ChatToggleBtn.into(),
         &Component::Button(Button {
            label: ct().shortcut_tooltip.to_owned(),
            icon: Some(Icon::Mana("Sparkles".to_owned())),
            style: ButtonStyle::Icon,
            active: false,
            disabled: false,
         }),
      ) {
         if let Ok(m) = mount(Slot::ComposerActions.name(), &chat_btn) {
            mounted_handles.push(m);
         }
      }
      if let Ok(sc) = add_shortcut(
         Hook::ChatShortcut.into(),
         &Shortcut {
            key:   "a".to_owned(),
            ctrl:  true,
            shift: true,
            alt:   false,
         },
      ) {
         mounted_handles.push(sc);
      }

      HELD.with(|h| {
         *h.borrow_mut() = Some(Held {
            _subs: subs,
            _actions: actions,
            _mounted: mounted_handles,
            themes: Vec::new(),
            fonts: None,
            timestamps: None,
            tweaks: Vec::new(),
            silenced_sounds: Vec::new(),
            imported_sounds: Vec::new(),
            voice_status: None,
            completions: None,
            message_fold: None,
            folder_icons: Vec::new(),
            image_lens: None,
            dm_list: None,
         });
      });

      host::defer(Hook::Sync.into(), 0);
      host::defer(Hook::Rpc.into(), 0);
      host::defer(Hook::DigestTick.into(), 0);

      Ok(())
   }

   async fn deferred(tag: Hook, _id: Snowflake) {
      match tag {
         Hook::Sync => {
            if sync_outbox_path("/discord/outbox?wait=8000").await.is_err() {
               host::sleep(1000).await;
            }
            host::defer(Hook::Sync.into(), 0);
         },
         Hook::Rpc => {
            if process_rpc_queue().await.is_err() {
               host::sleep(1000).await;
            }
            host::defer(Hook::Rpc.into(), 0);
         },
         Hook::DigestTick => {
            sync_runtime_capabilities().await;
            poll_digests_tick().await;
            let active = DIGESTS.with_borrow(|l| l.iter().any(|d| d.is_active()))
               || workspace::has_active_tasks();
            host::sleep(if active { 600 } else { 1200 }).await;
            host::defer(Hook::DigestTick.into(), 0);
         },
         _ => {},
      }
   }

   async fn gateway_event(_tag: Hook, payload: &gateway::Payload) {
      let name = payload.event();
      if name == "USER_UPDATE" && workspace::is_open() {
         if let Ok(user) = serde_json::from_str(&payload.json().to_text()) {
            workspace::on_user_update(&user);
         }
      }
      // Keep local presence map & channel context cache fresh even if forwarding is off.
      if name == "PRESENCE_UPDATE" {
         let j = payload.json();
         if let (Some(uid), Some(status)) = (
            j.get("user")
               .and_then(|u| u.get("id"))
               .and_then(|v| v.text())
               .or_else(|| payload.author().map(|s| s.to_string())),
            j.get("status").and_then(|v| v.text()),
         ) {
            record_user_presence(&uid, &status);
         }
      } else if matches!(name.as_str(), "MESSAGE_CREATE" | "MESSAGE_UPDATE" | "MESSAGE_DELETE") {
         if let Some(cid) = payload.channel().map(|c| c.to_string()) {
            CHANNEL_CTX_CACHE.with_borrow_mut(|slot| {
               if slot.as_ref().is_some_and(|c| c.channel_id == cid) {
                  *slot = None;
               }
            });
         }
      }

      let opts = Options::load();
      if !opts.forward_events {
         return;
      }

      let mut raw_data = if is_full_json_event(&name) {
         let text = payload.json().to_text();
         if text.len() <= MAX_EVENT_JSON_BYTES {
            serde_json::from_str::<serde_json::Value>(&text).ok()
         } else {
            None
         }
      } else {
         let j = payload.json();
         let status = j.get("status").and_then(|v| v.text());
         Some(serde_json::json!({ "status": status }))
      };
      if name == "VOICE_SERVER_UPDATE" {
         if let Some(object) = raw_data.as_mut().and_then(serde_json::Value::as_object_mut) {
            object.remove("token");
         }
      }

      let ev = serde_json::json!({
         "event": name,
         "id": payload.id().map(|s| s.to_string()),
         "channel": payload.channel().map(|s| s.to_string()),
         "guild": payload.guild().map(|s| s.to_string()),
         "author": payload.author().map(|s| s.to_string()),
         "content": payload.content(),
         "data": raw_data,
      });
      let _ = bridge_request(http::Method::Post, "/discord/events", Some(&ev.to_string())).await;
   }

   fn action_visible(tag: Hook, message: &Message) -> bool {
      if matches!(tag, Hook::AiButton | Hook::SummarizeButton | Hook::TranslateButton) {
         let (tr, sum, ai) = HOVER_VISIBILITY_CACHE.with_borrow_mut(|cache| {
            *cache.get_or_insert_with(|| {
               let opts = Options::load();
               (
                  opts.show_hover_translate,
                  opts.show_hover_summarize,
                  opts.show_hover_ask_ai,
               )
            })
         });
         let enabled = match tag {
            Hook::TranslateButton => tr,
            Hook::SummarizeButton => sum,
            Hook::AiButton => ai,
            _ => true,
         };
         if !enabled {
            return false;
         }
         let has_text = message.content().is_some_and(|c| !c.trim().is_empty());
         if !has_text {
            return false;
         }
         let author_id = message.author().and_then(|u| u.id());
         let me = host::current_user();
         return match (author_id, me) {
            (Some(a), Some(m)) => a != m,
            _ => true,
         };
      }
      true
   }

   async fn setting_changed(key: String, value: settings::Value) {
      HOVER_VISIBILITY_CACHE.with_borrow_mut(|c| *c = None);
      if let ("bridge_url", settings::Value::Text(raw)) = (key.as_str(), value) {
         let trimmed = raw.trim();
         if trimmed.is_empty() {
            let _ = settings::set("bridge_url", &settings::Value::Text("http://127.0.0.1:7842".into()));
         } else if !is_loopback_url(trimmed) {
            toast(t().err_loopback_url);
            let _ = settings::set("bridge_url", &settings::Value::Text("http://127.0.0.1:7842".into()));
         }
      }
   }

   async fn setting_pressed(key: String) {
      match key.as_str() {
         "target_language_picker" | "search_language_btn" => {
            open_language_picker_dialog(LangPickerTarget::PluginUi)
         },
         "translate_language_picker" => {
            open_language_picker_dialog(LangPickerTarget::TranslateTarget)
         },
         "custom_tool_btn" => open_custom_tool_dialog(),
         "bridge_status_btn" => open_bridge_status_dialog().await,
         _ => {},
      }
   }

   async fn ui_event(tag: Hook, event: UiEvent, _place: Place) {
      match (tag, event) {
         (Hook::TranslateDialog, UiEvent::Dismissed) | (Hook::TranslateCancel, UiEvent::Press) => {
            TRANSLATE_MODAL.with_borrow_mut(|slot| *slot = None);
         },
         (Hook::TranslateSearch, UiEvent::Input(query)) => {
            TRANSLATE_MODAL.with_borrow_mut(|slot| {
               if let Some(st) = slot.as_mut() {
                  let (entries, effective) = build_select_entries(&query, &st.selected);
                  let count = filter_languages(&query).len();
                  st.selected = effective.clone();
                  let _ = st.select_node.update_select(&Select {
                     entries,
                     selected: Some(effective),
                  });
                  let ui = t();
                  let _ = st.count_node.update(&Component::Text(Text {
                     value: if count == 0 {
                        ui.modal_lang_no_matches.to_owned()
                     } else {
                        format!("{count} {}", ui.modal_lang_count_suffix)
                     },
                     style: TextStyle::Muted,
                     color: None,
                  }));
               }
            });
         },
         (Hook::TranslateSelect, UiEvent::Input(code)) => {
            TRANSLATE_MODAL.with_borrow_mut(|slot| {
               if let Some(st) = slot.as_mut() {
                  st.selected = code;
               }
            });
         },
         (Hook::TranslateConfirm, UiEvent::Press) => {
            let taken = TRANSLATE_MODAL.with_borrow_mut(|slot| slot.take());
            if let Some(st) = taken {
               match st.target {
                  LangPickerTarget::PluginUi => {
                     let lang = resolve_language(&st.selected, DEFAULT_LANG_CODE);
                     save_plugin_ui_lang(lang.code);
                     apply_language_globally();
                     toast(&format!("{} {}", t().toast_lang_updated, lang.display_label()));
                  },
                  LangPickerTarget::TranslateTarget => {
                     let lang = resolve_language(&st.selected, DEFAULT_TRANSLATE_LANG_CODE);
                     save_translate_target_lang(lang.code);
                     apply_language_globally();
                     toast(&format!(
                        "{} {}",
                        t().toast_translate_lang_updated,
                        lang.display_label()
                     ));
                  },
               }
            }
         },
         (Hook::CustomDialog, UiEvent::Dismissed) | (Hook::CustomCancel, UiEvent::Press) => {
            CUSTOM_MODAL.with_borrow_mut(|slot| *slot = None);
         },
         (Hook::CustomBinInput, UiEvent::Input(val)) => {
            CUSTOM_MODAL.with_borrow_mut(|slot| {
               if let Some(st) = slot.as_mut() {
                  st.bin = val;
               }
            });
         },
         (Hook::CustomArgsInput, UiEvent::Input(val)) => {
            CUSTOM_MODAL.with_borrow_mut(|slot| {
               if let Some(st) = slot.as_mut() {
                  st.args = val;
               }
            });
         },
         (Hook::CustomModeSelect, UiEvent::Input(val)) => {
            CUSTOM_MODAL.with_borrow_mut(|slot| {
               if let Some(st) = slot.as_mut() {
                  st.mode = val;
               }
            });
         },
         (Hook::CustomSave, UiEvent::Press) => {
            let taken = CUSTOM_MODAL.with_borrow_mut(|slot| slot.take());
            if let Some(st) = taken {
               if let Ok(j) = serde_json::to_string(st.bin.trim()) {
                  let _ = storage::set("ai_custom_bin", &j);
               }
               if let Ok(j) = serde_json::to_string(&st.args) {
                  let _ = storage::set("ai_custom_args", &j);
               }
               if let Ok(j) = serde_json::to_string(st.mode.trim()) {
                  let _ = storage::set("ai_exec_mode", &j);
               }
               toast(t().toast_custom_saved);
            }
         },
         (Hook::HeaderDigestBtn, UiEvent::Press) => {
            if let Some(cid) = current_place().channel.map(|c| c.to_string()) {
               handle_channel_digest_trigger(cid).await;
            }
         },
         (Hook::PanelOpenPrimary, UiEvent::Press) => {
            let cid = PANEL_PRIMARY_CHANNEL.with_borrow(|s| s.clone());
            if let Some(channel_id) = cid {
               handle_channel_digest_trigger(channel_id).await;
            }
         },
         (Hook::PanelCancelPrimary, UiEvent::Press) => {
            let cid = PANEL_PRIMARY_CHANNEL.with_borrow(|s| s.clone());
            if let Some(channel_id) = cid {
               cancel_channel_digest(&channel_id).await;
            }
         },
         (Hook::PanelRetryPrimary, UiEvent::Press) => {
            let cid = PANEL_PRIMARY_CHANNEL.with_borrow(|s| s.clone());
            if let Some(channel_id) = cid {
               start_channel_digest(channel_id).await;
            }
         },
         (Hook::PanelDismissPrimary, UiEvent::Press) => {
            let cid = PANEL_PRIMARY_CHANNEL.with_borrow(|s| s.clone());
            if let Some(channel_id) = cid {
               dismiss_channel_digest(&channel_id);
            }
         },
         (Hook::StatusDialog, UiEvent::Dismissed) | (Hook::StatusClose, UiEvent::Press) => {
            STATUS_MODAL.with_borrow_mut(|slot| *slot = None);
         },
         (Hook::PanelOpenCenter, UiEvent::Press) => {
            workspace::toggle_or_open_workspace().await;
         },
         (other_tag, other_event) => {
            let _ = workspace::handle_ui_event(other_tag, other_event).await;
         },
      }
   }

   fn render(tag: Hook, id: Snowflake) -> Option<Rendered> {
      if tag == Hook::ChannelDecorate {
         return render_channel_decoration(id);
      }
      NOTES.with_borrow(|notes| {
         notes.iter().find(|(k, _)| *k == id).map(|(_, text)| Rendered {
            pieces: vec![Piece {
               text: text.clone(),
               color: None,
               icons: vec![],
            }],
            tint: None,
         })
      })
   }

   async fn message_action(tag: Hook, child: Option<u32>, message: &Message) {
      let id_num = message.id();
      let channel = message.channel().map(|s| s.to_string());
      let guild = message.guild().map(|s| s.to_string());
      let author_name = message
         .author()
         .and_then(|u| u.id().map(|id| id.to_string()))
         .unwrap_or_default();
      let author_resolved = if !author_name.is_empty() {
         batch_lookup_users_in_cache(&[author_name.clone()], guild.as_deref())
            .await
            .into_iter()
            .next()
            .map(|(_, n)| n)
            .unwrap_or(author_name)
      } else {
         String::new()
      };
      let content = message.content().unwrap_or_default();

      let ui = t();
      let lang = active_language();
      let tr_lang = active_translate_language();

      if tag == Hook::SummarizeButton {
         let Some(mid) = id_num else {
            return;
         };
         let prompt = build_summary_prompt(lang);
         if let Some(tid) = submit_message_task(MessageTaskRequest {
            kind: MessageTaskKind::Summarize,
            mid: Some(mid),
            channel,
            guild,
            author_label: author_resolved,
            content,
            prompt,
            target_lang: lang.code.to_owned(),
            label_suffix: ui.label_summary,
            pending_msg: ui.pending_summarizing,
            show_inline_note: true,
         })
         .await
         {
            workspace::notify_message_task_updated(&tid, MessageTaskKind::Summarize, true);
         }
         return;
      }

      if tag == Hook::TranslateButton {
         let Some(mid) = id_num else {
            return;
         };
         let prompt = build_translate_prompt(tr_lang);
         let label_suffix = format!("{} ({})", ui.label_translation, tr_lang.native);
         let pending_msg = format!("{} {}...", ui.pending_translating, tr_lang.native);
         if let Some(tid) = submit_message_task(MessageTaskRequest {
            kind: MessageTaskKind::Translate,
            mid: Some(mid),
            channel,
            guild,
            author_label: author_resolved,
            content,
            prompt,
            target_lang: tr_lang.code.to_owned(),
            label_suffix: &label_suffix,
            pending_msg: &pending_msg,
            show_inline_note: true,
         })
         .await
         {
            workspace::notify_message_task_updated(&tid, MessageTaskKind::Translate, true);
         }
         return;
      }

      if tag == Hook::AiButton || tag == Hook::MsgAction {
         let Some(mid) = id_num else {
            return;
         };
         let idx = if tag == Hook::MsgAction {
            let Some(c) = child else {
               return;
            };
            c
         } else {
            let picked = choose(
               Some(ui.ask_title.into()),
               Some(ui.ask_sub.into()),
               vec![
                  icon_choice(&format!("{} {}", ui.ask_opt_translate_prefix, tr_lang.native), "Language"),
                  icon_choice(ui.ask_opt_summarize, "ListBullets"),
                  icon_choice(ui.ask_opt_explain, "Book"),
               ],
            )
            .await;
            let Some(i) = picked else {
               return;
            };
            i
         };
         let (kind, target_code, prompt, suffix, pending) = match idx {
            0 => (
               MessageTaskKind::Translate,
               tr_lang.code,
               build_translate_prompt(tr_lang),
               format!("{} ({})", ui.label_translation, tr_lang.native),
               format!("{} {}...", ui.pending_translating, tr_lang.native),
            ),
            1 => (
               MessageTaskKind::Summarize,
               lang.code,
               build_summary_prompt(lang),
               ui.label_summary.to_owned(),
               ui.pending_summarizing.to_owned(),
            ),
            _ => (
               MessageTaskKind::Explain,
               lang.code,
               build_explain_prompt(lang),
               ui.label_explanation.to_owned(),
               ui.pending_explaining.to_owned(),
            ),
         };
         if let Some(tid) = submit_message_task(MessageTaskRequest {
            kind,
            mid: Some(mid),
            channel,
            guild,
            author_label: author_resolved,
            content,
            prompt,
            target_lang: target_code.to_owned(),
            label_suffix: &suffix,
            pending_msg: &pending,
            show_inline_note: true,
         })
         .await
         {
            workspace::notify_message_task_updated(&tid, kind, true);
         }
      }
   }

   async fn menu_action(tag: Hook, _child: Option<u32>, _target: MenuTarget, id: Snowflake) {
      if tag == Hook::ChannelMenu {
         handle_channel_digest_trigger(id.to_string()).await;
      } else if tag == Hook::UserMenu {
         match resolve_dm_channel(&id.to_string()).await {
            Ok(cid) => handle_channel_digest_trigger(cid).await,
            Err(e) => toast(truncate_utf8(&e, 140)),
         }
      }
   }

   async fn account_switched(user: Snowflake) {
      if workspace::is_open() {
         workspace::refresh_profile().await;
         workspace::render_workspace();
      }
      if !Options::load().forward_events {
         return;
      }
      let ev = serde_json::json!({
         "event": "SUNBIRD_ACCOUNT_SWITCHED",
         "author": user.to_string(),
         "data": { "user_id": user.to_string() },
      });
      let _ = bridge_request(http::Method::Post, "/discord/events", Some(&ev.to_string())).await;
   }
}


#[cfg(test)]
mod digest_count_tests {
   use super::*;
   use serde_json::json;

   #[test]
   fn fills_filtered_pages_without_repeats_or_overshoot() {
      for (limit, missing) in [(25, 2), (50, 4), (100, 10), (100, 7)] {
         let mut selected = Vec::new();
         let first = (0..limit).map(|i| json!({
            "id": (200 - i).to_string(),
            "content": if i < missing { "https://example.com/a.gif" } else { "hello" }
         })).collect();
         let cursor = digest_page(first, None, &mut selected, limit);
         assert_eq!(selected.len(), limit - missing);
         let oldest = cursor.unwrap();
         let mut second: Vec<_> = (oldest-20..=oldest).map(|i| json!({"id":i.to_string(),"content":"more"})).collect();
         second.push(second[19].clone());
         digest_page(second, cursor, &mut selected, limit);
         assert_eq!(selected.len(), limit);
         for (index, m) in selected.iter().enumerate() {
            assert_eq!(m["id"], (200 - missing - index).to_string());
         }
      }
   }

   #[test]
   fn cursor_advances_through_empty_content_but_stops_on_replayed_pages() {
      let mut selected = Vec::new();
      let page = vec![json!({"id":"4","content":" "}), json!({"id":"3","embeds":[{"type":"gifv"}]})];
      let cursor = digest_page(page.clone(), None, &mut selected, 25);
      assert_eq!(cursor, Some(3));
      assert_eq!(digest_page(page, cursor, &mut selected, 25), None);
      assert!(selected.is_empty());
      digest_page(vec![json!({"id":"2","poll":{"question":{"text":"Vote?"}}})], cursor, &mut selected, 25);
      assert_eq!(selected.len(), 1);
   }

   #[test]
   fn large_unicode_digest_keeps_every_message_in_order() {
      let msgs: Vec<_> = (0..100).map(|i| RecentChannelMessage {
         id: i.to_string(), ts: String::new(), author_id: String::new(),
         author_name: format!("user{i}"), author_avatar_url: None, raw_content: String::new(),
         display_content: "🔥".repeat(1000),
         reply_to_author: Some("ana".into()), reply_to_snippet: Some("test".into()),
      }).collect();
      let transcript = digest_transcript(&msgs, &ResolvedEntities::default());
      assert!(transcript.len() <= 120_000);
      assert_eq!(transcript.lines().count(), 100);
      for (i, line) in transcript.lines().enumerate() {
         assert!(line.starts_with(&format!("[] @user{i} ")));
         assert!(line.ends_with('🔥'));
      }
   }
}
