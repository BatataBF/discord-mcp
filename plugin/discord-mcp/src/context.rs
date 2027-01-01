
use crate::sunbird::plugin::{
   discord, host, stores,
   ui::current_place,
};
use crate::*;

#[derive(Clone, Default)]
pub(crate) struct ResolvedEntities {
   pub(crate) users:           Vec<(String, String)>,
   pub(crate) channels:        Vec<(String, String)>,
   pub(crate) roles:           Vec<(String, String)>,
   pub(crate) servers:         Vec<(String, String)>,
   pub(crate) media:           Vec<MediaItem>,
   pub(crate) cached_users:    Vec<String>,
   pub(crate) cached_channels: Vec<String>,
   pub(crate) cached_roles:    Vec<String>,
}

impl ResolvedEntities {
   pub(crate) fn to_json(&self) -> serde_json::Value {
      serde_json::json!({
         "users": self.users,
         "channels": self.channels,
         "roles": self.roles,
         "servers": self.servers,
         "media": self.media.iter().map(MediaItem::to_json).collect::<Vec<_>>(),
         "cached_users": self.cached_users,
         "cached_channels": self.cached_channels,
         "cached_roles": self.cached_roles,
      })
   }

   pub(crate) fn from_json(v: &serde_json::Value) -> Self {
      let pairs = |key: &str| -> Vec<(String, String)> {
         v.get(key)
            .and_then(|a| a.as_array())
            .map(|arr| {
               arr.iter()
                  .filter_map(|p| {
                     let items = p.as_array()?;
                     Some((items.first()?.as_str()?.to_owned(), items.get(1)?.as_str()?.to_owned()))
                  })
                  .collect()
            })
            .unwrap_or_default()
      };
      let strings = |key: &str| -> Vec<String> {
         v.get(key)
            .and_then(|a| a.as_array())
            .map(|arr| {
               arr.iter()
                  .filter_map(|s| s.as_str().map(str::to_owned))
                  .collect()
            })
            .unwrap_or_default()
      };
      let media = v
         .get("media")
         .and_then(|a| a.as_array())
         .map(|arr| arr.iter().filter_map(MediaItem::from_json).collect())
         .unwrap_or_default();
      Self {
         users:           pairs("users"),
         channels:        pairs("channels"),
         roles:           pairs("roles"),
         servers:         pairs("servers"),
         media,
         cached_users:    strings("cached_users"),
         cached_channels: strings("cached_channels"),
         cached_roles:    strings("cached_roles"),
      }
   }
}

pub(crate) fn register_media_item(
   media: &mut Vec<MediaItem>,
   url: &str,
   label_hint: Option<&str>,
   width: u32,
   height: u32,
   is_video: bool,
) -> Option<u32> {
   if !is_discord_media_url(url) {
      return None;
   }
   let key = canonical_media_key(url);
   if let Some(existing) = media.iter_mut().find(|m| canonical_media_key(&m.url) == key) {
      if existing.width == 0 && width > 0 {
         existing.width = width;
         existing.height = height;
      }
      return Some(existing.id);
   }
   let id = (media.len() as u32) + 1;
   let clean_label = label_hint
      .map(str::trim)
      .filter(|s| !s.is_empty())
      .map(|fname| {
         let short = if fname.chars().count() > 36 {
            let prefix: String = fname.chars().take(33).collect();
            format!("{prefix}…")
         } else {
            fname.to_owned()
         };
         if is_video && !short.starts_with('▶') {
            format!("▶ {short}")
         } else {
            short
         }
      })
      .unwrap_or_else(|| friendly_link_label(url));
   media.push(MediaItem {
      id,
      url: url.to_owned(),
      label: clean_label,
      width,
      height,
      is_video,
   });
   Some(id)
}

pub(crate) fn cell_to_text(cell: &stores::Cell) -> Option<String> {
   match cell {
      stores::Cell::Text(s) => Some(s.clone()),
      stores::Cell::Blob(b) => String::from_utf8(b.clone()).ok(),
      _ => None,
   }
}

/// Batch-resolve up to 40 user IDs in ONE single SQLite round-trip (also
/// honoring active-guild nicknames when `guild_id` is supplied).
pub(crate) async fn batch_lookup_users_in_cache(
   ids: &[String],
   guild_id: Option<&str>,
) -> Vec<(String, String)> {
   if ids.is_empty() {
      return Vec::new();
   }
   let mut nicks: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
   if let Some(gid) = guild_id.filter(|s| !s.is_empty()) {
      let keys: Vec<String> = ids.iter().take(40).map(|id| format!("{gid:0>20}:{id:0>20}")).collect();
      let placeholders = vec!["?"; keys.len()].join(",");
      let sql = format!("SELECT k, CAST(v AS TEXT) FROM members WHERE k IN ({placeholders})");
      if let Ok(rows) = stores::sql(sql, keys).await {
         for row in rows.rows {
            if let (Some(k), Some(v)) = (row.first().and_then(cell_to_text), row.get(1).and_then(cell_to_text)) {
               let uid = k.rsplit(':').next().unwrap_or("").trim_start_matches('0');
               if let Ok(val) = serde_json::from_str::<serde_json::Value>(&v) {
                  if let Some(nick) = val.get("nick").and_then(|x| x.as_str()).filter(|s| !s.trim().is_empty()) {
                     nicks.insert(uid.to_owned(), nick.to_owned());
                  }
               }
            }
         }
      }
   }

   let padded: Vec<String> = ids.iter().take(40).map(|id| format!("{id:0>20}")).collect();
   let placeholders = vec!["?"; padded.len()].join(",");
   let sql = format!("SELECT k, CAST(v AS TEXT) FROM users WHERE k IN ({placeholders})");
   let mut out = Vec::new();
   if let Ok(rows) = stores::sql(sql, padded).await {
      for row in rows.rows {
         if let (Some(k), Some(v)) = (row.first().and_then(cell_to_text), row.get(1).and_then(cell_to_text)) {
            let uid = k.trim_start_matches('0');
            if uid.is_empty() {
               continue;
            }
            if let Some(nick) = nicks.get(uid) {
               out.push((uid.to_owned(), nick.clone()));
               continue;
            }
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&v) {
               for field in ["global_name", "username"] {
                  if let Some(name) = val.get(field).and_then(|x| x.as_str()).filter(|s| !s.trim().is_empty()) {
                     out.push((uid.to_owned(), name.to_owned()));
                     break;
                  }
               }
            }
         }
      }
   }
   out
}

/// Batch-resolve up to 25 channel / DM IDs in ONE single SQLite round-trip.
pub(crate) async fn batch_lookup_channels_in_cache(ids: &[String]) -> Vec<(String, String)> {
   if ids.is_empty() {
      return Vec::new();
   }
   let slice: Vec<&String> = ids.iter().take(25).collect();
   let conds = vec!["k LIKE ?"; slice.len()].join(" OR ");
   let args: Vec<String> = slice.iter().map(|id| format!("%:{id:0>20}")).collect();
   let sql = format!("SELECT k, CAST(v AS TEXT) FROM channels WHERE {conds} LIMIT 40");
   let mut out = Vec::new();
   let mut pending_dm: Vec<(String, u64, Vec<String>)> = Vec::new();
   if let Ok(rows) = stores::sql(sql, args).await {
      for row in rows.rows {
         if let (Some(k), Some(v)) = (row.first().and_then(cell_to_text), row.get(1).and_then(cell_to_text)) {
            let cid = k.rsplit(':').next().unwrap_or("").trim_start_matches('0');
            if cid.is_empty() || out.iter().any(|(existing, _)| existing == cid) {
               continue;
            }
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&v) {
               let ch_type = val.get("type").and_then(|x| x.as_u64()).unwrap_or(0);
               if let Some(name) = val
                  .get("name")
                  .and_then(|x| x.as_str())
                  .filter(|s| !s.trim().is_empty() && !s.eq_ignore_ascii_case("___hidden___"))
               {
                  out.push((cid.to_owned(), name.to_owned()));
               } else if matches!(ch_type, 1 | 3) {
                  let rids: Vec<String> = val
                     .get("recipient_ids")
                     .and_then(|x| x.as_array())
                     .map(|a| a.iter().filter_map(|u| u.as_str().map(str::to_owned)).take(3).collect())
                     .unwrap_or_default();
                  if !rids.is_empty() {
                     pending_dm.push((cid.to_owned(), ch_type, rids));
                  }
               }
            }
         }
      }
   }
   if !pending_dm.is_empty() {
      let mut all_uids = Vec::new();
      for (_, _, rids) in &pending_dm {
         for u in rids {
            if !all_uids.iter().any(|x| x == u) {
               all_uids.push(u.clone());
            }
         }
      }
      let resolved = batch_lookup_users_in_cache(&all_uids, None).await;
      for (cid, ch_type, rids) in pending_dm {
         let names: Vec<String> = rids
            .iter()
            .filter_map(|uid| resolved.iter().find(|(k, _)| k == uid).map(|(_, n)| n.clone()))
            .collect();
         if !names.is_empty() {
            let label = if ch_type == 1 && names.len() == 1 {
               format!("@{}", names[0])
            } else {
               names.join(", ")
            };
            out.push((cid, label));
         }
      }
   }
   out
}

pub(crate) async fn lookup_cached_channel(id: &str) -> Option<(Option<String>, Option<String>)> {
   let pattern = format!("%:{id:0>20}");
   let rows = stores::sql(
      "SELECT CAST(v AS TEXT) FROM channels WHERE k LIKE ? LIMIT 1".to_owned(),
      vec![pattern],
   )
   .await
   .ok()?;
   let cell = rows.rows.first()?.first()?;
   let text = match cell {
      stores::Cell::Text(s) => s.as_str(),
      stores::Cell::Blob(b) => std::str::from_utf8(b).ok()?,
      _ => return None,
   };
   let val: serde_json::Value = serde_json::from_str(text).ok()?;
   let name = val
      .get("name")
      .and_then(|v| v.as_str())
      .filter(|s| !s.trim().is_empty() && !s.eq_ignore_ascii_case("___hidden___"))
      .map(str::to_owned);
   let guild_id = val
      .get("guild_id")
      .and_then(|v| v.as_str())
      .filter(|s| !s.trim().is_empty())
      .map(str::to_owned);
   Some((name, guild_id))
}

pub(crate) async fn lookup_cached_guild_roles(guild_id: &str) -> Vec<(String, String)> {
   let padded = format!("{guild_id:0>20}");
   let mut out = Vec::new();
   if let Ok(rows) = stores::sql(
      "SELECT json_extract(CAST(v AS TEXT), '$.roles') FROM guilds WHERE k = ? LIMIT 1".to_owned(),
      vec![padded],
   )
   .await
   {
      if let Some(cell) = rows.rows.first().and_then(|r| r.first()) {
         let text = match cell {
            stores::Cell::Text(s) => Some(s.as_str()),
            stores::Cell::Blob(b) => std::str::from_utf8(b).ok(),
            _ => None,
         };
         if let Some(val) = text.and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()) {
            let list: Vec<&serde_json::Value> = match &val {
               serde_json::Value::Array(arr) => arr.iter().collect(),
               serde_json::Value::Object(map) => map.values().collect(),
               _ => Vec::new(),
            };
            for r in list {
               if let (Some(id), Some(name)) = (
                  r.get("id").and_then(|v| v.as_str()),
                  r.get("name").and_then(|v| v.as_str()),
               ) {
                  out.push((id.to_owned(), name.to_owned()));
               }
            }
         }
      }
   }
   out
}

pub(crate) async fn enrich_entities_for_text(text: &str, entities: &mut ResolvedEntities) {
   let unwrapped = util::unwrap_backticked_discord_tokens(text);
   let (uids, cids, rids) = collect_mention_ids(&unwrapped);
   let active_gid = current_place().guild.map(|g| g.to_string());

   let pending_uids: Vec<String> = uids
      .into_iter()
      .filter(|uid| {
         !(entities.cached_users.iter().any(|x| x == uid)
            && entities.users.iter().any(|(k, _)| k == uid))
      })
      .take(40)
      .collect();
   if !pending_uids.is_empty() {
      let cached = batch_lookup_users_in_cache(&pending_uids, active_gid.as_deref()).await;
      for (uid, name) in cached {
         if !entities.cached_users.iter().any(|x| x == &uid) {
            entities.cached_users.push(uid.clone());
         }
         if let Some((_, existing)) = entities.users.iter_mut().find(|(k, _)| k == &uid) {
            *existing = name;
         } else {
            entities.users.push((uid, name));
         }
      }
      // REST fallback only for truly unnamed IDs (capped at 5 to stay instant)
      let missing_uids: Vec<String> = pending_uids
         .into_iter()
         .filter(|id| !entities.users.iter().any(|(k, _)| k == id))
         .take(5)
         .collect();
      for uid in missing_uids {
         if let Ok(resp) = discord::get(format!("/users/{uid}")).await {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&resp.body) {
               for k in ["global_name", "username"] {
                  if let Some(name) = val.get(k).and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
                     entities.users.push((uid, name.to_owned()));
                     break;
                  }
               }
            }
         }
      }
   }

   let pending_cids: Vec<String> = cids
      .into_iter()
      .filter(|cid| {
         !(entities.cached_channels.iter().any(|x| x == cid)
            && entities.channels.iter().any(|(k, _)| k == cid))
      })
      .take(25)
      .collect();
   if !pending_cids.is_empty() {
      for (cid, name) in batch_lookup_channels_in_cache(&pending_cids).await {
         if !entities.cached_channels.iter().any(|x| x == &cid) {
            entities.cached_channels.push(cid.clone());
         }
         if !entities.channels.iter().any(|(k, _)| k == &cid) {
            entities.channels.push((cid, name));
         }
      }
      // A channel can be valid and visible while absent from Phoenix's local
      // channel cache, especially for recently opened or thread channels. Use
      // Discord's read endpoint as a bounded fallback so native channel pills
      // do not remain as raw <#snowflake> text.
      let missing_cids: Vec<String> = pending_cids
         .iter()
         .filter(|id| !entities.channels.iter().any(|(known, _)| known == *id))
         .take(10)
         .cloned()
         .collect();
      for cid in missing_cids {
         if let Ok(resp) = discord::get(format!("/channels/{cid}")).await {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&resp.body) {
               if let Some(name) = value
                  .get("name")
                  .and_then(serde_json::Value::as_str)
                  .filter(|name| !name.trim().is_empty())
               {
                  entities.channels.push((cid.clone(), name.to_owned()));
                  entities.cached_channels.push(cid);
               }
            }
         }
      }
   }
   if !rids.is_empty() {
      if let Some(gid) = active_gid {
         let cached = lookup_cached_guild_roles(&gid).await;
         for (rid, rname) in &cached {
            if !entities.cached_roles.iter().any(|x| x == rid) {
               entities.cached_roles.push(rid.clone());
            }
            if !entities.roles.iter().any(|(k, _)| k == rid) {
               entities.roles.push((rid.clone(), rname.clone()));
            }
         }
         if rids.iter().any(|id| !entities.roles.iter().any(|(k, _)| k == id)) {
            if let Ok(r_resp) = discord::get(format!("/guilds/{gid}/roles")).await {
               if let Ok(serde_json::Value::Array(roles_list)) = serde_json::from_str(&r_resp.body) {
                  for r in roles_list {
                     if let (Some(id), Some(name)) = (
                        r.get("id").and_then(|v| v.as_str()),
                        r.get("name").and_then(|v| v.as_str()),
                     ) {
                        if !entities.roles.iter().any(|(k, _)| k == id) {
                           entities.roles.push((id.to_owned(), name.to_owned()));
                        }
                     }
                  }
               }
            }
         }
      }
   }
}

pub(crate) fn message_body(m: &serde_json::Value, media: &mut Vec<MediaItem>) -> (String, String) {
   let raw_content = m
      .get("content")
      .and_then(|v| v.as_str())
      .unwrap_or("")
      .to_owned();
   let mut text = strip_gif_urls(&raw_content);

   // Embeds (skip GIF embeds, keep title, description, url, static image/thumbnail as [media:N], and fields)
   if let Some(embeds) = m.get("embeds").and_then(|v| v.as_array()) {
      for e in embeds.iter().take(2) {
         if e.get("type").and_then(|v| v.as_str()) == Some("gifv") {
            continue;
         }
         for k in ["title", "description", "url"] {
            if let Some(s) = e.get(k).and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
               if k == "url" && is_gif_url(s) {
                  continue;
               }
               text.push(' ');
               text.push_str(s);
            }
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
                  if let Some(media_id) = register_media_item(media, u, None, w, h, false) {
                     text.push_str(&format!(" [media:{media_id}]"));
                  }
               }
            }
         }
         if let Some(fields) = e.get("fields").and_then(|v| v.as_array()) {
            for f in fields.iter().take(5) {
               let fnm = f.get("name").and_then(|v| v.as_str()).unwrap_or("");
               let fval = f.get("value").and_then(|v| v.as_str()).unwrap_or("");
               if !fnm.is_empty() || !fval.is_empty() {
                  text.push_str(&format!(" {fnm}: {fval}"));
               }
            }
         }
      }
   }

   // Attachments (images and videos as compact [media:N] tokens, skipping GIFs)
   if let Some(atts) = m.get("attachments").and_then(|v| v.as_array()) {
      for att in atts.iter().take(4) {
         let ct = att.get("content_type").and_then(|v| v.as_str()).unwrap_or("");
         let fname = att.get("filename").and_then(|v| v.as_str()).unwrap_or("");
         let furl = att.get("url").and_then(|v| v.as_str()).unwrap_or("");
         if ct == "image/gif" || fname.to_ascii_lowercase().ends_with(".gif") || is_gif_url(furl) {
            continue;
         }
         if !furl.is_empty() {
            let ext = url_path_ext(furl);
            let is_video = ct.starts_with("video/") || matches!(ext.as_str(), "mp4" | "mov" | "webm" | "mkv");
            let w = att.get("width").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let h = att.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let hint = (!fname.is_empty()).then_some(fname);
            if let Some(media_id) = register_media_item(media, furl, hint, w, h, is_video) {
               text.push_str(&format!(" [media:{media_id}]"));
            } else if !fname.is_empty() {
               text.push_str(&format!(" [{fname}]({furl})"));
            }
         }
      }
   }

   // Polls
   if let Some(poll) = m.get("poll") {
      if let Some(q) = poll.get("question").and_then(|q| q.get("text")).and_then(|v| v.as_str()) {
         text.push_str(&format!(" [Poll: {q}]"));
      }
      if let Some(answers) = poll.get("answers").and_then(|v| v.as_array()) {
         let opts: Vec<&str> = answers
            .iter()
            .filter_map(|a| a.get("poll_media")?.get("text")?.as_str())
            .take(6)
            .collect();
         if !opts.is_empty() {
            text.push_str(&format!(" ({})", opts.join(" / ")));
         }
      }
   }

   // Forwarded messages
   if let Some(snaps) = m.get("message_snapshots").and_then(|v| v.as_array()) {
      for snap in snaps.iter().take(2) {
         if let Some(fc) = snap
            .get("message")
            .and_then(|inner| inner.get("content"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
         {
            text.push_str(&format!(" [Forwarded: {fc}]"));
         }
      }
   }
   (raw_content, text)
}

pub(crate) async fn message_page(channel_id: &str, limit: usize, before: Option<u64>) -> Result<Vec<serde_json::Value>, String> {
   let mut path = format!("/channels/{channel_id}/messages?limit={limit}");
   if let Some(id) = before {
      path.push_str(&format!("&before={id}"));
   }
   let resp = discord::get(path).await.map_err(|e| format!("Discord read error: {e:?}"))?;
   serde_json::from_str(&resp.body).map_err(|e| format!("JSON parse error: {e}"))
}

// Discord paginates raw messages. Only count entries that produce content
// under the same rules as the transcript, including embeds and attachments.
pub(crate) fn digest_page(mut page: Vec<serde_json::Value>, before: Option<u64>, selected: &mut Vec<serde_json::Value>, limit: usize) -> Option<u64> {
   let id = |m: &serde_json::Value| m.get("id")?.as_str()?.parse::<u64>().ok();
   page.retain(|m| id(m).is_some_and(|n| n > 0 && before.is_none_or(|cursor| n < cursor)));
   page.sort_unstable_by_key(|m| std::cmp::Reverse(id(m)));
   page.dedup_by_key(|m| id(m));
   let oldest = page.last().and_then(id)?;
   for m in page {
      if !message_body(&m, &mut Vec::new()).1.trim().is_empty() {
         selected.push(m);
         if selected.len() == limit { break; }
      }
   }
   Some(oldest)
}

pub(crate) async fn digest_context(channel_id: &str, limit: usize, seq: u64) -> Result<(Vec<RecentChannelMessage>, ResolvedEntities), String> {
   let mut list = Vec::with_capacity(limit);
   let mut before = None;
   while list.len() < limit {
      if !DIGESTS.with_borrow(|items| items.iter().any(|d| d.generation == seq && d.is_active())) {
         return Err(dt().failed.into());
      }
      let page = message_page(channel_id, limit, before).await?;
      before = digest_page(page, before, &mut list, limit);
      if before.is_none() { break; }
   }
   let (msgs, entities) = resolve_context(channel_id, &list).await;
   let count = msgs.iter().filter(|m| !m.display_content.trim().is_empty()).count();
   if count == 0 {
      let code = active_language().code;
      return Err(if code.starts_with("es") {
         "No hay mensajes con contenido disponible en este canal.".to_owned()
      } else if code.starts_with("pt") {
         "Não há mensagens com conteúdo disponível neste canal.".to_owned()
      } else {
         "No messages with content are available in this channel.".to_owned()
      });
   }
   Ok((msgs, entities))
}

pub(crate) async fn fetch_channel_context_rich(
   channel_id: &str,
   limit: usize,
) -> Result<(Vec<RecentChannelMessage>, ResolvedEntities), String> {
   let now = host::now();
   if let Some(hit) = CHANNEL_CTX_CACHE.with_borrow(|slot| {
      let c = slot.as_ref()?;
      if c.channel_id == channel_id
         && c.limit >= limit
         && now.saturating_sub(c.fetched_at) <= CHANNEL_CTX_TTL_MS
      {
         let start = c.messages.len().saturating_sub(limit);
         Some((c.messages[start..].to_vec(), c.entities.clone()))
      } else {
         None
      }
   }) {
      return Ok(hit);
   }

   let list = message_page(channel_id, limit, None).await?;
   let (out, entities) = resolve_context(channel_id, &list).await;
   CHANNEL_CTX_CACHE.with_borrow_mut(|slot| {
      *slot = Some(CachedChannelContext {
         channel_id: channel_id.to_owned(),
         limit,
         fetched_at: host::now(),
         messages: out.clone(),
         entities: entities.clone(),
      });
   });
   Ok((out, entities))
}

pub(crate) async fn resolve_context(channel_id: &str, list: &[serde_json::Value]) -> (Vec<RecentChannelMessage>, ResolvedEntities) {
   let mut entities = ResolvedEntities::default();
   fn push_user(users: &mut Vec<(String, String)>, u: &serde_json::Value) {
      if let Some(id) = u.get("id").and_then(|v| v.as_str()) {
         if let Some(name) = u
            .get("global_name")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| u.get("username").and_then(|v| v.as_str()).filter(|s| !s.is_empty()))
         {
            if !users.iter().any(|(k, _)| k == id) {
               users.push((id.to_owned(), name.to_owned()));
            }
         }
      }
   }

   let mut raw_msgs = Vec::with_capacity(list.len());
   let mut needed_users = Vec::new();
   let mut needed_channels = Vec::new();
   let mut needed_roles = Vec::new();

   // Iterate chronologically (oldest -> newest)
   for m in list.iter().rev() {
      if let Some(a) = m.get("author") {
         push_user(&mut entities.users, a);
      }
      if let Some(mentions) = m.get("mentions").and_then(|v| v.as_array()) {
         for u in mentions {
            push_user(&mut entities.users, u);
         }
      }
      let mid = m.get("id").and_then(|v| v.as_str()).unwrap_or("").to_owned();
      let ts = m
         .get("timestamp")
         .and_then(|v| v.as_str())
         .unwrap_or("")
         .chars()
         .take(16)
         .collect::<String>();
      let author_id = m
         .get("author")
         .and_then(|a| a.get("id"))
         .and_then(|v| v.as_str())
         .unwrap_or("")
         .to_owned();
      let author_name = m
         .get("author")
         .and_then(|a| {
            a.get("global_name")
               .and_then(|v| v.as_str())
               .filter(|s| !s.is_empty())
               .or_else(|| a.get("username").and_then(|v| v.as_str()))
         })
         .unwrap_or("user")
         .to_owned();
      let author_avatar_hash = m
         .get("author")
         .and_then(|a| a.get("avatar"))
         .and_then(|v| v.as_str())
         .map(str::to_owned);
      let author_disc = m
         .get("author")
         .and_then(|a| a.get("discriminator"))
         .and_then(|v| v.as_str())
         .map(str::to_owned);
      let member_avatar_hash = m
         .get("member")
         .and_then(|mb| mb.get("avatar"))
         .and_then(|v| v.as_str())
         .map(str::to_owned);
      if !author_id.is_empty() && !needed_users.iter().any(|k| k == &author_id) {
         needed_users.push(author_id.clone());
      }

      let (reply_to_author, reply_to_snippet) = m
         .get("referenced_message")
         .filter(|r| r.is_object())
         .map(|r| {
            let ra = r
               .get("author")
               .and_then(|a| {
                  a.get("global_name")
                     .and_then(|v| v.as_str())
                     .filter(|s| !s.is_empty())
                     .or_else(|| a.get("username").and_then(|v| v.as_str()))
               })
               .map(str::to_owned);
            let rs = r
               .get("content")
               .and_then(|v| v.as_str())
               .filter(|s| !s.trim().is_empty())
               .map(str::to_owned);
            (ra, rs)
         })
         .unwrap_or((None, None));

      let (raw_content, text) = message_body(m, &mut entities.media);
      if !text.trim().is_empty() {
         let (uids, cids, rids) = collect_mention_ids(&text);
         for id in uids {
            if !needed_users.iter().any(|k| k == &id) {
               needed_users.push(id);
            }
         }
         for id in cids {
            if !needed_channels.iter().any(|k| k == &id) {
               needed_channels.push(id);
            }
         }
         for id in rids {
            if !needed_roles.iter().any(|k| k == &id) {
               needed_roles.push(id);
            }
         }
         raw_msgs.push((
            mid,
            ts,
            author_id,
            author_name,
            member_avatar_hash,
            author_avatar_hash,
            author_disc,
            raw_content,
            text,
            reply_to_author,
            reply_to_snippet,
         ));
      }
   }

   let active_gid = current_place().guild.map(|g| g.to_string());
   // Single batched SQLite query for all users (+ guild nicknames) instead of 40 sequential round-trips!
   if !needed_users.is_empty() {
      let cached = batch_lookup_users_in_cache(&needed_users, active_gid.as_deref()).await;
      for (uid, name) in cached {
         if !entities.cached_users.iter().any(|x| x == &uid) {
            entities.cached_users.push(uid.clone());
         }
         if let Some((_, existing)) = entities.users.iter_mut().find(|(k, _)| k == &uid) {
            *existing = name;
         } else {
            entities.users.push((uid, name));
         }
      }
      // REST fallback ONLY for IDs not already resolved by message payload or SQLite (max 5)
      let missing_uids: Vec<String> = needed_users
         .into_iter()
         .filter(|id| !entities.users.iter().any(|(k, _)| k == id))
         .take(5)
         .collect();
      for uid in missing_uids {
         if let Ok(resp) = discord::get(format!("/users/{uid}")).await {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&resp.body) {
               for k in ["global_name", "username"] {
                  if let Some(name) = val.get(k).and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
                     entities.users.push((uid, name.to_owned()));
                     break;
                  }
               }
            }
         }
      }
   }
   // Single batched SQLite query for all channels!
   if !needed_channels.is_empty() {
      for (cid, name) in batch_lookup_channels_in_cache(&needed_channels).await {
         if !entities.cached_channels.iter().any(|x| x == &cid) {
            entities.cached_channels.push(cid.clone());
         }
         if !entities.channels.iter().any(|(k, _)| k == &cid) {
            entities.channels.push((cid, name));
         }
      }
   }
   if !needed_roles.is_empty() {
      let guild_id = match active_gid {
         Some(ref g) => Some(g.clone()),
         None => lookup_cached_channel(channel_id).await.and_then(|(_, g)| g),
      };
      if let Some(gid) = guild_id {
         for (rid, rname) in lookup_cached_guild_roles(&gid).await {
            if !entities.cached_roles.iter().any(|x| x == &rid) {
               entities.cached_roles.push(rid.clone());
            }
            if !entities.roles.iter().any(|(k, _)| k == &rid) {
               entities.roles.push((rid, rname));
            }
         }
         if needed_roles.iter().any(|id| !entities.roles.iter().any(|(k, _)| k == id)) {
            if let Ok(r_resp) = discord::get(format!("/guilds/{gid}/roles")).await {
               if let Ok(serde_json::Value::Array(roles_list)) = serde_json::from_str(&r_resp.body) {
                  for r in roles_list {
                     if let (Some(id), Some(name)) = (
                        r.get("id").and_then(|v| v.as_str()),
                        r.get("name").and_then(|v| v.as_str()),
                     ) {
                        if !entities.roles.iter().any(|(k, _)| k == id) {
                           entities.roles.push((id.to_owned(), name.to_owned()));
                        }
                     }
                  }
               }
            }
         }
      }
   }

   let now_ms = host::now();
   let now_secs = (now_ms / 1000) as i64;
   let offset_secs = i64::from(host::local_offset(now_ms).unwrap_or(0));
   let out: Vec<RecentChannelMessage> = raw_msgs
      .into_iter()
      .map(|(
         id,
         ts,
         author_id,
         author_name,
         member_avatar_hash,
         author_avatar_hash,
         author_disc,
         raw_content,
         text,
         reply_to_author,
         reply_to_snippet,
      )| {
         let resolved_author = entities
            .users
            .iter()
            .find(|(k, _)| k == &author_id)
            .map(|(_, n)| n.clone())
            .unwrap_or(author_name);
         let author_avatar_url = if author_id.is_empty() {
            None
         } else {
            Some(crate::util::discord_avatar_url(
               active_gid.as_deref(),
               &author_id,
               member_avatar_hash.as_deref(),
               author_avatar_hash.as_deref(),
               author_disc.as_deref(),
            ))
         };
         let display_content = resolve_discord_syntax(
            &text,
            &entities.users,
            &entities.channels,
            &entities.roles,
            offset_secs,
            now_secs,
         );
         RecentChannelMessage {
            id,
            ts,
            author_id,
            author_name: resolved_author,
            author_avatar_url,
            raw_content,
            display_content,
            reply_to_author,
            reply_to_snippet,
         }
      })
      .collect();
   (out, entities)
}

pub(crate) async fn lookup_cached_guild_name(id: &str) -> Option<String> {
   let padded = format!("{id:0>20}");
   let rows = stores::sql(
      "SELECT CAST(v AS TEXT) FROM guilds WHERE k = ? LIMIT 1".to_owned(),
      vec![padded],
   )
   .await
   .ok()?;
   let cell = rows.rows.first()?.first()?;
   let text = match cell {
      stores::Cell::Text(s) => s.as_str(),
      stores::Cell::Blob(b) => std::str::from_utf8(b).ok()?,
      _ => return None,
   };
   let val: serde_json::Value = serde_json::from_str(text).ok()?;
   val.get("properties")
      .and_then(|p| p.get("name"))
      .and_then(|v| v.as_str())
      .or_else(|| val.get("name").and_then(|v| v.as_str()))
      .filter(|s| !s.trim().is_empty())
      .map(str::to_owned)
}

pub(crate) async fn resolve_dm_label(channel_id: &str) -> Option<String> {
   let resp = discord::get(format!("/channels/{channel_id}")).await.ok()?;
   let val: serde_json::Value = serde_json::from_str(&resp.body).ok()?;
   if let Some(name) = val
      .get("name")
      .and_then(|v| v.as_str())
      .filter(|s| !s.trim().is_empty())
   {
      return Some(name.to_owned());
   }
   let names: Vec<String> = val
      .get("recipients")
      .and_then(|v| v.as_array())
      .map(|arr| {
         arr.iter()
            .filter_map(|u| {
               u.get("global_name")
                  .and_then(|v| v.as_str())
                  .filter(|s| !s.trim().is_empty())
                  .or_else(|| u.get("username").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()))
                  .map(str::to_owned)
            })
            .collect()
      })
      .unwrap_or_default();
   if names.len() == 1 {
      Some(format!("@{}", names[0]))
   } else if !names.is_empty() {
      Some(format!("DM · {}", names.join(", ")))
   } else {
      None
   }
}

pub(crate) async fn resolve_channel_context(channel_id: &str) -> (String, Option<String>, Option<String>) {
   let (cached_name, cached_guild) = lookup_cached_channel(channel_id).await.unwrap_or((None, None));
   let guild_id = cached_guild.or_else(|| {
      let place = current_place();
      if place.channel.map(|c| c.to_string()).as_deref() == Some(channel_id) {
         place.guild.map(|g| g.to_string())
      } else {
         None
      }
   });
   let guild_name = match guild_id.as_deref() {
      Some(gid) => lookup_cached_guild_name(gid).await,
      None => None,
   };
   let channel_name = match cached_name {
      Some(n) => n,
      None if guild_id.is_none() => resolve_dm_label(channel_id)
         .await
         .unwrap_or_else(|| format!("DM {channel_id}")),
      None => channel_id.to_owned(),
   };
   (channel_name, guild_id, guild_name)
}

