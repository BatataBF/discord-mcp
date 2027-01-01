
use crate::sunbird::plugin::{
   discord, host, http, storage,
   types::{Icon, Snowflake},
   ui::{
      Button, ButtonStyle, Component, Frames, Glyph,
      GlyphArt, Panel, PanelButton, PanelProgress, Piece, Rendered,
      current_place, notify, toast,
   },
};
use crate::*;

pub(crate) fn next_digest_gen() -> u64 {
   DIGEST_GEN.with_borrow_mut(|g| {
      *g = g.wrapping_add(1).max(1);
      *g
   })
}

pub(crate) fn format_elapsed(ms: u64) -> String {
   let secs = ms / 1000;
   format!("{}:{:02}", secs / 60, secs % 60)
}

pub(crate) fn smooth_digest_progress(elapsed_ms: u64) -> f32 {
   let secs = (elapsed_ms as f32) / 1000.0;
   (0.12 + 0.80 * (secs / (secs + 22.0))).clamp(0.12, 0.92)
}

pub(crate) fn load_dismissed_digest_ids() -> Vec<String> {
   storage::get("dismissed_digest_ids")
      .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
      .unwrap_or_default()
}

pub(crate) fn record_dismissed_digest_id(task_id: &str) {
   if task_id.is_empty() {
      return;
   }
   let mut list = load_dismissed_digest_ids();
   if !list.iter().any(|x| x == task_id) {
      list.push(task_id.to_owned());
      if list.len() > 60 {
         let drop_n = list.len() - 60;
         list.drain(..drop_n);
      }
      if let Ok(json) = serde_json::to_string(&list) {
         let _ = storage::set("dismissed_digest_ids", &json);
      }
   }
}

pub(crate) fn invalidate_channel_decoration(channel_id: &str) {
   if let Ok(cid) = channel_id.parse::<u64>() {
      CHANNEL_DECORATOR.with_borrow(|d| {
         if let Some(dec) = d.as_ref() {
            dec.invalidate(Some(cid));
         }
      });
   }
}

fn spinner_glyph_frames() -> Glyph {
   let mut svgs = Vec::with_capacity(8);
   for step in 0..8 {
      let angle = step * 45;
      svgs.push(format!(
         "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16' width='14' height='14'>\
          <g transform='rotate({angle} 8 8)'>\
          <circle cx='8' cy='8' r='5.5' fill='none' stroke='currentColor' stroke-opacity='0.25' stroke-width='2'/>\
          <path d='M8 2.5 A5.5 5.5 0 0 1 13.5 8' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round'/>\
          </g></svg>"
      ));
   }
   Glyph {
      art: GlyphArt::Frames(Frames { svgs, frame_ms: 110 }),
      color: Some(0xFF5865F2),
      uri: None,
   }
}

fn ready_glyph() -> Glyph {
   Glyph {
      art: GlyphArt::Svg(
         "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16' width='14' height='14'>\
          <circle cx='8' cy='8' r='6.5' fill='currentColor'/>\
          <path d='M5 8.2 L7.1 10.3 L11.2 5.8' fill='none' stroke='#ffffff' stroke-width='1.8' stroke-linecap='round' stroke-linejoin='round'/>\
          </svg>"
            .to_owned(),
      ),
      color: Some(0xFF23A55A),
      uri: None,
   }
}

fn error_glyph() -> Glyph {
   Glyph {
      art: GlyphArt::Svg(
         "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16' width='14' height='14'>\
          <circle cx='8' cy='8' r='6.5' fill='currentColor'/>\
          <path d='M8 4.6 V8.6' fill='none' stroke='#ffffff' stroke-width='1.8' stroke-linecap='round'/>\
          <circle cx='8' cy='11.2' r='1' fill='#ffffff'/>\
          </svg>"
            .to_owned(),
      ),
      color: Some(0xFFF23F43),
      uri: None,
   }
}

pub(crate) fn render_channel_decoration(channel_id: Snowflake) -> Option<Rendered> {
   let cid = channel_id.to_string();
   DIGESTS.with_borrow(|list| {
      let item = list.iter().find(|d| d.channel_id == cid)?;
      let glyph = match item.status {
         DigestStatus::Fetching | DigestStatus::Running => spinner_glyph_frames(),
         DigestStatus::Ready if item.unseen => ready_glyph(),
         DigestStatus::Error => error_glyph(),
         DigestStatus::Ready => return None,
      };
      Some(Rendered {
         pieces: vec![Piece {
            text: String::new(),
            color: None,
            icons: vec![glyph],
         }],
         tint: None,
      })
   })
}

pub(crate) fn refresh_digest_ui() {
   let ui = t();
   let ds = dt();
   let now = host::now();
   let current_ch = current_place().channel.map(|c| c.to_string());

   // 1. Update HeaderActions button for the currently viewed channel
   HEADER_DIGEST.with_borrow(|slot| {
      if let Some(hdr) = slot.as_ref() {
         let (label, icon_name, active) = match current_ch.as_deref() {
            Some(cid) => DIGESTS.with_borrow(|list| {
               match list.iter().find(|d| d.channel_id == cid) {
                  Some(d) if d.is_active() => (ds.generating, "Sparkles", true),
                  Some(d) if d.status == DigestStatus::Ready && d.unseen => (ds.ready, "ListBullets", true),
                  Some(d) if d.status == DigestStatus::Error => (ds.failed, "ListBullets", true),
                  _ => (ui.menu_channel_digest, "ListBullets", false),
               }
            }),
            None => (ui.menu_channel_digest, "ListBullets", false),
         };
         let _ = hdr.button.update(&Component::Button(Button {
            label: label.to_owned(),
            icon: Some(Icon::Mana(icon_name.to_owned())),
            style: ButtonStyle::Icon,
            active,
            disabled: false,
         }));
      }
   });

   // 2. Update persistent UserPanel (visible across all channels/servers)
   let panel_spec: Option<(String, Panel)> = DIGESTS.with_borrow(|list| {
      let visible: Vec<&ChannelDigest> = list.iter().filter(|d| d.is_panel_visible()).collect();
      if visible.is_empty() {
         return None;
      }
      // Prioritize currently viewed channel, then most recent running, then unseen ready, then error.
      let focal = current_ch
         .as_deref()
         .and_then(|cid| visible.iter().copied().find(|d| d.channel_id == cid))
         .or_else(|| {
            visible
               .iter()
               .copied()
               .filter(|d| d.is_active())
               .max_by_key(|d| d.updated_at)
         })
         .or_else(|| {
            visible
               .iter()
               .copied()
               .filter(|d| d.status == DigestStatus::Ready && d.unseen)
               .max_by_key(|d| d.updated_at)
         })
         .or_else(|| visible.iter().copied().max_by_key(|d| d.updated_at))?;

      let other_count = visible.len().saturating_sub(1);
      let title = match focal.status {
         DigestStatus::Fetching => ds.fetching.to_owned(),
         DigestStatus::Running if focal.reconnecting => ds.reconnecting.to_owned(),
         DigestStatus::Running => ds.generating.to_owned(),
         DigestStatus::Ready => ds.ready.to_owned(),
         DigestStatus::Error => ds.failed.to_owned(),
      };
      let mut subtitle = focal.location_label();
      if other_count > 0 {
         subtitle.push_str(&format!(" (+{other_count} {})", ds.more_suffix));
      }
      let elapsed = now.saturating_sub(focal.started_at);
      let progress = match focal.status {
         DigestStatus::Fetching => Some(PanelProgress {
            value: 0.08,
            start: format_elapsed(elapsed),
            end: "...".to_owned(),
         }),
         DigestStatus::Running => Some(PanelProgress {
            value: smooth_digest_progress(elapsed),
            start: format_elapsed(elapsed),
            end: "AI".to_owned(),
         }),
         DigestStatus::Ready => {
            let dur = focal.updated_at.saturating_sub(focal.started_at);
            Some(PanelProgress {
               value: 1.0,
               start: format_elapsed(dur),
               end: "OK".to_owned(),
            })
         },
         DigestStatus::Error => None,
      };

      let mut buttons = Vec::new();
      match focal.status {
         DigestStatus::Fetching | DigestStatus::Running => {
            buttons.push(PanelButton {
               tag: Hook::PanelOpenPrimary.into(),
               label: ds.btn_open.to_owned(),
               icon: None,
               active: false,
            });
            buttons.push(PanelButton {
               tag: Hook::PanelCancelPrimary.into(),
               label: ui.btn_cancel.to_owned(),
               icon: None,
               active: false,
            });
         },
         DigestStatus::Ready => {
            buttons.push(PanelButton {
               tag: Hook::PanelOpenPrimary.into(),
               label: ds.btn_open.to_owned(),
               icon: None,
               active: true,
            });
            buttons.push(PanelButton {
               tag: Hook::PanelDismissPrimary.into(),
               label: ds.btn_dismiss.to_owned(),
               icon: None,
               active: false,
            });
         },
         DigestStatus::Error => {
            buttons.push(PanelButton {
               tag: Hook::PanelRetryPrimary.into(),
               label: ds.btn_retry.to_owned(),
               icon: None,
               active: true,
            });
            buttons.push(PanelButton {
               tag: Hook::PanelDismissPrimary.into(),
               label: ds.btn_dismiss.to_owned(),
               icon: None,
               active: false,
            });
         },
      }
      if other_count > 0 {
         buttons.push(PanelButton {
            tag: Hook::PanelOpenCenter.into(),
            label: format!("{} ({})", ds.btn_all_digests, visible.len()),
            icon: None,
            active: false,
         });
      }

      Some((
         focal.channel_id.clone(),
         Panel {
            image: None,
            title,
            subtitle,
            progress,
            buttons,
         },
      ))
   });

   PANEL_PRIMARY_CHANNEL.with_borrow_mut(|slot| {
      *slot = panel_spec.as_ref().map(|(cid, _)| cid.clone());
   });
   USER_PANEL.with_borrow(|slot| {
      if let Some(up) = slot.as_ref() {
         up.update(panel_spec.as_ref().map(|(_, p)| p));
      }
   });
}

pub(crate) async fn fetch_channel_media_catalog(channel_id: &str, limit: usize) -> Vec<MediaItem> {
   let Ok(resp) = discord::get(format!("/channels/{channel_id}/messages?limit={limit}")).await else {
      return Vec::new();
   };
   let Ok(list) = serde_json::from_str::<Vec<serde_json::Value>>(&resp.body) else {
      return Vec::new();
   };
   let mut media = Vec::new();
   for m in &list {
      if let Some(embeds) = m.get("embeds").and_then(|v| v.as_array()) {
         for e in embeds {
            if e.get("type").and_then(|v| v.as_str()) == Some("gifv") {
               continue;
            }
            for media_key in ["image", "thumbnail"] {
               if let Some(obj) = e.get(media_key) {
                  if let Some(u) = obj
                     .get("proxy_url")
                     .and_then(|v| v.as_str())
                     .filter(|s| !s.is_empty())
                     .or_else(|| obj.get("url").and_then(|v| v.as_str()).filter(|s| !s.is_empty()))
                  {
                     let w = obj.get("width").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                     let h = obj.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                     let _ = register_media_item(&mut media, u, None, w, h, false);
                  }
               }
            }
         }
      }
      if let Some(atts) = m.get("attachments").and_then(|v| v.as_array()) {
         for att in atts {
            let ct = att.get("content_type").and_then(|v| v.as_str()).unwrap_or("");
            let fname = att.get("filename").and_then(|v| v.as_str()).unwrap_or("");
            let furl = att.get("url").and_then(|v| v.as_str()).unwrap_or("");
            if ct == "image/gif" || fname.to_ascii_lowercase().ends_with(".gif") || furl.is_empty() {
               continue;
            }
            let ext = url_path_ext(furl);
            let is_video = ct.starts_with("video/") || matches!(ext.as_str(), "mp4" | "mov" | "webm" | "mkv");
            let w = att.get("width").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let h = att.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let hint = (!fname.is_empty()).then_some(fname);
            let _ = register_media_item(&mut media, furl, hint, w, h, is_video);
         }
      }
   }
   media
}

pub(crate) async fn open_channel_digest_report(channel_id: &str) {
   let needs_recovery = DIGESTS.with_borrow(|list| {
      list.iter()
         .find(|d| d.channel_id == channel_id && d.status == DigestStatus::Ready)
         .is_some_and(|item| {
            let body = item.result.as_deref().unwrap_or("");
            item.entities.media.is_empty()
               && (body.contains("cdn.discordapp.com")
                  || body.contains("media.discordapp.net")
                  || body.contains("images-ext-"))
         })
   });
   if needs_recovery {
      let recovered = fetch_channel_media_catalog(channel_id, Options::load().digest_limit).await;
      if !recovered.is_empty() {
         DIGESTS.with_borrow_mut(|list| {
            if let Some(item) = list.iter_mut().find(|d| d.channel_id == channel_id) {
               item.entities.media = recovered;
            }
         });
      }
   }
   workspace::open_summary_in_workspace(channel_id.to_owned()).await;
}

// Share the byte budget across all messages. Short entries release space
// for longer ones, so the newest messages are never dropped at the cap.
pub(crate) fn digest_transcript(msgs: &[RecentChannelMessage], entities: &ResolvedEntities) -> String {
   let mut transcript = String::new();
   if !entities.users.is_empty() {
      transcript.push_str("=== Users (mention directly as <@id> without backticks or @name) ===\n");
      for (uid, uname) in entities.users.iter().take(40) {
         transcript.push_str(&format!("- @{} = <@{}>\n", truncate_utf8(uname, 128), truncate_utf8(uid, 20)));
      }
      transcript.push('\n');
   }
   let prefixes: Vec<_> = msgs.iter().map(|m| {
      let reply = match (&m.reply_to_author, &m.reply_to_snippet) {
         (Some(ra), Some(rs)) => format!(" (replying to @{}: \"{}\")", truncate_utf8(ra, 128), truncate_utf8(rs, 60)),
         _ => String::new(),
      };
      format!("[{}] @{}{reply}: ", m.ts, truncate_utf8(&m.author_name, 128))
   }).collect();
   let overhead = prefixes.iter().map(|p| p.len() + 1).sum::<usize>();
   let mut remaining = 120_000usize.saturating_sub(transcript.len() + overhead);
   let mut sizes: Vec<_> = msgs.iter().map(|m| m.display_content.trim().len().min(2_000)).collect();
   sizes.sort_unstable();
   let mut cap = 2_000;
   for (index, size) in sizes.iter().enumerate() {
      let share = remaining / (sizes.len() - index);
      if *size > share {
         cap = share;
         break;
      }
      remaining -= size;
   }
   for (m, prefix) in msgs.iter().zip(prefixes) {
      transcript.push_str(&prefix);
      transcript.push_str(truncate_utf8(m.display_content.trim(), cap));
      transcript.push('\n');
   }
   transcript
}

pub(crate) async fn start_channel_digest_with_limit(
   channel_id: String,
   override_limit: Option<usize>,
) {
   let ui = t();
   let ds = dt();
   let lang = active_language();
   let opts = Options::load();
   let limit = override_limit.unwrap_or(opts.digest_limit);
   if is_channel_blocked(&channel_id, &opts.blocked_digest_channels) {
      toast(ui.err_channel_blocked);
      return;
   }

   // Synchronous duplicate-prevention guard BEFORE any `.await`.
   let already_active = DIGESTS.with_borrow(|list| {
      list.iter()
         .any(|d| d.channel_id == channel_id && d.is_active())
   });
   if already_active {
      toast(ds.already_running);
      workspace::open_summary_in_workspace(channel_id).await;
      return;
   }

   let now = host::now();
   let seq = next_digest_gen();
   DIGESTS.with_borrow_mut(|list| {
      list.retain(|d| d.channel_id != channel_id);
      list.push(ChannelDigest {
         channel_id: channel_id.clone(),
         channel_name: channel_id.clone(),
         guild_id: None,
         guild_name: None,
         task_id: None,
         status: DigestStatus::Fetching,
         started_at: now,
         updated_at: now,
         message_count: 0,
         requested_count: Some(limit),
         provider: None,
         result: None,
         error: None,
         entities: ResolvedEntities::default(),
         unseen: false,
         reconnecting: false,
         offline_since: None,
         generation: seq,
      });
      if list.len() > MAX_DIGESTS {
         if let Some(pos) = list.iter().position(|d| !d.is_active()) {
            list.remove(pos);
         }
      }
   });
   invalidate_channel_decoration(&channel_id);
   refresh_digest_ui();
   workspace::notify_digest_updated(&channel_id);

   let (channel_name, guild_id, guild_name) = resolve_channel_context(&channel_id).await;
   let still_valid = DIGESTS.with_borrow_mut(|list| {
      let Some(item) = list.iter_mut().find(|d| d.channel_id == channel_id && d.generation == seq) else {
         return false;
      };
      item.channel_name = channel_name.clone();
      item.guild_id = guild_id.clone();
      item.guild_name = guild_name.clone();
      item.updated_at = host::now();
      true
   });
   if !still_valid {
      return;
   }
   refresh_digest_ui();
   workspace::notify_digest_updated(&channel_id);

   let fetched = digest_context(&channel_id, limit, seq).await;
   let (msgs, entities) = match fetched {
      Ok(pair) => pair,
      Err(err) => {
         DIGESTS.with_borrow_mut(|list| {
            if let Some(item) = list.iter_mut().find(|d| d.channel_id == channel_id && d.generation == seq) {
               item.status = DigestStatus::Error;
               item.error = Some(err.clone());
               item.updated_at = host::now();
            }
         });
         invalidate_channel_decoration(&channel_id);
         refresh_digest_ui();
         workspace::notify_digest_updated(&channel_id);
         return;
      },
   };

   let transcript = digest_transcript(&msgs, &entities);
   let kept = msgs.len();
   let still_valid = DIGESTS.with_borrow(|list| {
      list.iter()
         .any(|d| d.channel_id == channel_id && d.generation == seq)
   });
   if !still_valid {
      return;
   }

   let prompt = build_channel_digest_prompt(lang);
   let payload = serde_json::json!({
      "kind": "channel_digest",
      "show_note": false,
      "message_id": "",
      "channel_id": channel_id,
      "channel_name": channel_name,
      "guild_id": guild_id,
      "guild_name": guild_name,
      "message_count": kept,
      "entities": entities.to_json(),
      "prompt": prompt,
      "original_content": transcript,
      "provider": opts.ai_provider.trim(),
      "default_model": opts.ai_model.trim(),
      "custom_bin": opts.ai_custom_bin.trim(),
      "custom_args": opts.ai_custom_args,
      "exec_mode": opts.ai_exec_mode.trim(),
   });

   match bridge_request(http::Method::Post, "/discord/ai-tasks", Some(&payload.to_string())).await {
      Ok(raw) => {
         let parsed = serde_json::from_str::<serde_json::Value>(&raw).ok();
         let task_id = parsed
            .as_ref()
            .and_then(|v| v.get("task"))
            .and_then(|t| t.get("id"))
            .and_then(|v| v.as_str())
            .map(str::to_owned);
         let Some(tid) = task_id else {
            DIGESTS.with_borrow_mut(|list| {
               if let Some(item) = list.iter_mut().find(|d| d.channel_id == channel_id && d.generation == seq) {
                  item.status = DigestStatus::Error;
                  item.error = Some("Missing task id from bridge".to_owned());
                  item.updated_at = host::now();
               }
            });
            invalidate_channel_decoration(&channel_id);
            refresh_digest_ui();
            workspace::notify_digest_updated(&channel_id);
            return;
         };

         let still_valid = DIGESTS.with_borrow_mut(|list| {
            let Some(item) = list.iter_mut().find(|d| d.channel_id == channel_id && d.generation == seq) else {
               return false;
            };
            item.task_id = Some(tid.clone());
            item.status = DigestStatus::Running;
            item.message_count = kept;
            item.entities = entities;
            item.updated_at = host::now();
            true
         });
         if !still_valid {
            let _ = bridge_request(
               http::Method::Post,
               &format!("/discord/ai-tasks/{}/cancel", url_encode(&tid)),
               None,
            )
            .await;
            return;
         }
         invalidate_channel_decoration(&channel_id);
         refresh_digest_ui();
         workspace::notify_digest_updated(&channel_id);
      },
      Err(err) => {
         DIGESTS.with_borrow_mut(|list| {
            if let Some(item) = list.iter_mut().find(|d| d.channel_id == channel_id && d.generation == seq) {
               item.status = DigestStatus::Error;
               item.error = Some(err.clone());
               item.updated_at = host::now();
            }
         });
         invalidate_channel_decoration(&channel_id);
         refresh_digest_ui();
         workspace::notify_digest_updated(&channel_id);
         toast(truncate_utf8(&format!("{}: {err}", ds.failed), 140));
      },
   }
}

pub(crate) async fn start_channel_digest(channel_id: String) {
   start_channel_digest_with_limit(channel_id, None).await;
}

pub(crate) async fn handle_channel_digest_trigger(channel_id: String) {
   let existing = DIGESTS.with_borrow(|list| {
      list.iter()
         .find(|d| d.channel_id == channel_id)
         .map(|d| d.status)
   });
   match existing {
      Some(DigestStatus::Ready) => {
         open_channel_digest_report(&channel_id).await;
      },
      Some(DigestStatus::Fetching | DigestStatus::Running | DigestStatus::Error) => {
         workspace::open_summary_in_workspace(channel_id).await;
      },
      None => {
         workspace::open_summary_in_workspace(channel_id.clone()).await;
         start_channel_digest(channel_id).await;
      },
   }
}

pub(crate) async fn cancel_channel_digest(channel_id: &str) {
   let task_id = DIGESTS.with_borrow_mut(|list| {
      let pos = list.iter().position(|d| d.channel_id == channel_id)?;
      let removed = list.remove(pos);
      removed.task_id
   });
   invalidate_channel_decoration(channel_id);
   refresh_digest_ui();
   workspace::notify_digest_updated(channel_id);
   if let Some(tid) = task_id {
      record_dismissed_digest_id(&tid);
      let _ = bridge_request(
         http::Method::Post,
         &format!("/discord/ai-tasks/{}/cancel", url_encode(&tid)),
         None,
      )
      .await;
   }
   toast(dt().cancelled);
}

pub(crate) fn dismiss_channel_digest(channel_id: &str) {
   let task_id = DIGESTS.with_borrow_mut(|list| {
      let pos = list.iter().position(|d| d.channel_id == channel_id)?;
      let removed = list.remove(pos);
      removed.task_id
   });
   if let Some(tid) = task_id {
      record_dismissed_digest_id(&tid);
   }
   invalidate_channel_decoration(channel_id);
   refresh_digest_ui();
   workspace::notify_digest_updated(channel_id);
}

pub(crate) async fn sync_digests_from_bridge() -> bool {
   let Ok(raw) = bridge_request(
      http::Method::Get,
      "/discord/ai-tasks?kind=channel_digest&limit=30",
      None,
   )
   .await
   else {
      return false;
   };
   let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
      return false;
   };
   let Some(tasks) = val.get("tasks").and_then(|v| v.as_array()) else {
      return true;
   };

   let dismissed = load_dismissed_digest_ids();
   let mut invalidated = Vec::new();

   // Tasks come newest-first from the bridge. Keep the latest non-dismissed task per channel.
   for task in tasks {
      let tid = task.get("id").and_then(|v| v.as_str()).unwrap_or("");
      let cid = task.get("channel_id").and_then(|v| v.as_str()).unwrap_or("");
      let status_str = task.get("status").and_then(|v| v.as_str()).unwrap_or("");
      if tid.is_empty() || cid.is_empty() || status_str == "cancelled" {
         continue;
      }
      if dismissed.iter().any(|x| x == tid) {
         continue;
      }
      let already_has_channel = DIGESTS.with_borrow(|list| list.iter().any(|d| d.channel_id == cid));
      if already_has_channel {
         continue;
      }
      let status = match status_str {
         "running" => DigestStatus::Running,
         "done" => DigestStatus::Ready,
         "error" => DigestStatus::Error,
         _ => continue,
      };
      let cname = task
         .get("channel_name")
         .and_then(|v| v.as_str())
         .filter(|s| !s.is_empty())
         .unwrap_or(cid)
         .to_owned();
      let gid = task.get("guild_id").and_then(|v| v.as_str()).map(str::to_owned);
      let gname = task.get("guild_name").and_then(|v| v.as_str()).map(str::to_owned);
      let created_at = task.get("created_at").and_then(|v| v.as_u64()).unwrap_or_else(host::now);
      let updated_at = task.get("updated_at").and_then(|v| v.as_u64()).unwrap_or(created_at);
      let msg_count = task.get("message_count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
      let provider = task.get("provider").and_then(|v| v.as_str()).map(str::to_owned);
      let result = task.get("result").and_then(|v| v.as_str()).map(str::to_owned);
      let error = task.get("error").and_then(|v| v.as_str()).map(str::to_owned);
      let entities = task
         .get("entities")
         .map(ResolvedEntities::from_json)
         .unwrap_or_default();

      let seq = next_digest_gen();
      DIGESTS.with_borrow_mut(|list| {
         list.push(ChannelDigest {
            channel_id: cid.to_owned(),
            channel_name: cname,
            guild_id: gid,
            guild_name: gname,
            task_id: Some(tid.to_owned()),
            status,
            started_at: created_at,
            updated_at,
            message_count: msg_count,
            requested_count: matches!(msg_count, 25 | 50 | 100).then_some(msg_count),
            provider,
            result,
            error,
            entities,
            unseen: status == DigestStatus::Ready,
            reconnecting: false,
            offline_since: None,
            generation: seq,
         });
      });
      invalidated.push(cid.to_owned());
   }

   for cid in invalidated {
      invalidate_channel_decoration(&cid);
   }
   refresh_digest_ui();
   true
}

pub(crate) async fn poll_digests_tick() {
   let synced = DIGEST_SYNCED.with_borrow(|b| *b);
   if !synced {
      if sync_digests_from_bridge().await {
         DIGEST_SYNCED.with_borrow_mut(|b| *b = true);
      }
   }

   let now = host::now();
   let cur_ch = current_place().channel;
   let place_changed = LAST_PLACE_CHANNEL.with_borrow_mut(|slot| {
      if *slot != cur_ch {
         *slot = cur_ch;
         true
      } else {
         false
      }
   });

   let running: Vec<(String, String, u64, u64)> = DIGESTS.with_borrow(|list| {
      list.iter()
         .filter(|d| d.status == DigestStatus::Running)
         .filter_map(|d| Some((d.channel_id.clone(), d.task_id.clone()?, d.generation, d.started_at)))
         .collect()
   });

   let ds = dt();
   let visible = workspace::visible_digest();
   let refresh_channel = visible.filter(|id| running.iter().any(|(cid, ..)| cid == id));
   let mut needs_ui_refresh = place_changed || !running.is_empty();
   let mut auto_open_channel: Option<String> = None;

   for (cid, tid, seq, started_at) in running {
      if now.saturating_sub(started_at) > DIGEST_HARD_TIMEOUT_MS {
         let _ = bridge_request(
            http::Method::Post,
            &format!("/discord/ai-tasks/{}/cancel", url_encode(&tid)),
            None,
         )
         .await;
         DIGESTS.with_borrow_mut(|list| {
            if let Some(d) = list.iter_mut().find(|x| x.channel_id == cid && x.generation == seq) {
               d.status = DigestStatus::Error;
               d.error = Some(ds.status_timeout.to_owned());
               d.reconnecting = false;
               d.updated_at = host::now();
            }
         });
         invalidate_channel_decoration(&cid);
         needs_ui_refresh = true;
         continue;
      }

      let poll_path = format!("/discord/ai-tasks/{}", url_encode(&tid));
      match bridge_request(http::Method::Get, &poll_path, None).await {
         Ok(raw) => {
            let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
               continue;
            };
            let task = val.get("task").unwrap_or(&val);
            let status = task.get("status").and_then(|v| v.as_str()).unwrap_or("");
            match status {
               "done" => {
                  let prov = task.get("provider").and_then(|v| v.as_str()).unwrap_or("AI").to_owned();
                  let text = task.get("result").and_then(|v| v.as_str()).unwrap_or("").to_owned();
                  let mut loc_label = None;
                  DIGESTS.with_borrow_mut(|list| {
                     if let Some(d) = list.iter_mut().find(|x| x.channel_id == cid && x.generation == seq) {
                        d.status = DigestStatus::Ready;
                        d.provider = Some(prov);
                        d.result = Some(text);
                        d.error = None;
                        d.reconnecting = false;
                        d.offline_since = None;
                        d.unseen = true;
                        d.updated_at = host::now();
                        loc_label = Some(d.location_label());
                     }
                  });
                  if let Some(loc) = loc_label {
                     let mut entities_copy = DIGESTS.with_borrow(|list| {
                        list.iter()
                           .find(|x| x.channel_id == cid && x.generation == seq)
                           .map(|d| d.entities.clone())
                           .unwrap_or_default()
                     });
                     let text_copy = DIGESTS.with_borrow(|list| {
                        list.iter()
                           .find(|x| x.channel_id == cid && x.generation == seq)
                           .and_then(|d| d.result.clone())
                           .unwrap_or_default()
                     });
                     enrich_entities_for_text(&text_copy, &mut entities_copy).await;
                     DIGESTS.with_borrow_mut(|list| {
                        if let Some(d) = list.iter_mut().find(|x| x.channel_id == cid && x.generation == seq) {
                           d.entities = entities_copy;
                        }
                     });
                     let reading = workspace::reading_summary(&cid);
                     if reading {
                        DIGESTS.with_borrow_mut(|list| {
                           if let Some(d) = list.iter_mut().find(|d| d.channel_id == cid && d.generation == seq) {
                              d.unseen = false;
                           }
                        });
                     }
                     invalidate_channel_decoration(&cid);
                     needs_ui_refresh = true;
                     let no_modal_open = TRANSLATE_MODAL.with_borrow(|s| s.is_none())
                        && CUSTOM_MODAL.with_borrow(|s| s.is_none())
                        && STATUS_MODAL.with_borrow(|s| s.is_none());
                     let on_same_channel = current_place().channel.map(|c| c.to_string()).as_deref() == Some(cid.as_str());
                     if on_same_channel && no_modal_open && !workspace::is_open() {
                        auto_open_channel = Some(cid.clone());
                     } else if !reading {
                        notify(
                           &format!("{} · {loc}", ds.notify_ready_title),
                           Some(ds.notify_ready_body),
                           true,
                        );
                     }
                  }
               },
               "error" => {
                  let err = task
                     .get("error")
                     .and_then(|v| v.as_str())
                     .unwrap_or("AI task failed")
                     .to_owned();
                  let mut loc_label = None;
                  DIGESTS.with_borrow_mut(|list| {
                     if let Some(d) = list.iter_mut().find(|x| x.channel_id == cid && x.generation == seq) {
                        d.status = DigestStatus::Error;
                        d.error = Some(err.clone());
                        d.reconnecting = false;
                        d.offline_since = None;
                        d.updated_at = host::now();
                        loc_label = Some(d.location_label());
                     }
                  });
                  if let Some(loc) = loc_label {
                     invalidate_channel_decoration(&cid);
                     needs_ui_refresh = true;
                     notify(
                        &format!("{} · {loc}", ds.notify_error_title),
                        Some(truncate_utf8(&err, 120)),
                        false,
                     );
                  }
               },
               "cancelled" => {
                  DIGESTS.with_borrow_mut(|list| {
                     list.retain(|x| !(x.channel_id == cid && x.generation == seq));
                  });
                  invalidate_channel_decoration(&cid);
                  needs_ui_refresh = true;
               },
               _ => {
                  DIGESTS.with_borrow_mut(|list| {
                     if let Some(d) = list.iter_mut().find(|x| x.channel_id == cid && x.generation == seq) {
                        if d.reconnecting {
                           d.reconnecting = false;
                           d.offline_since = None;
                           needs_ui_refresh = true;
                        }
                     }
                  });
               },
            }
         },
         Err(err) => {
            if err.contains("HTTP 404") {
               DIGESTS.with_borrow_mut(|list| {
                  if let Some(d) = list.iter_mut().find(|x| x.channel_id == cid && x.generation == seq) {
                     d.status = DigestStatus::Error;
                     d.error = Some(ds.status_conn_lost.to_owned());
                     d.reconnecting = false;
                     d.updated_at = host::now();
                  }
               });
               invalidate_channel_decoration(&cid);
               needs_ui_refresh = true;
            } else {
               let mut timed_out_offline = false;
               DIGESTS.with_borrow_mut(|list| {
                  if let Some(d) = list.iter_mut().find(|x| x.channel_id == cid && x.generation == seq) {
                     let since = *d.offline_since.get_or_insert(now);
                     d.reconnecting = true;
                     if now.saturating_sub(since) > DIGEST_OFFLINE_TIMEOUT_MS {
                        d.status = DigestStatus::Error;
                        d.error = Some(ds.status_conn_lost.to_owned());
                        d.reconnecting = false;
                        d.updated_at = host::now();
                        timed_out_offline = true;
                     }
                  }
               });
               if timed_out_offline {
                  invalidate_channel_decoration(&cid);
               }
               needs_ui_refresh = true;
            }
         },
      }
   }

   if needs_ui_refresh {
      refresh_digest_ui();
      if let Some(cid) = refresh_channel.filter(|_| !place_changed) {
         workspace::refresh_digest_tick(&cid);
      }
   }
   if let Some(cid) = auto_open_channel {
      open_channel_digest_report(&cid).await;
   }
   workspace::poll_workspace_tick(place_changed).await;
}

