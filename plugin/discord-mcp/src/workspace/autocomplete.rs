
use crate::commands::filter_slash_commands;
use crate::sunbird::plugin::{
   discord,
   stores,
   types::Icon,
   ui::{
      Align,
      Badge,
      Button,
      ButtonStyle,
      Component,
      Image,
      Node,
      Space,
      Stack,
      Text,
      TextStyle,
      current_place,
   },
};
use crate::util::{
   TriggerKind,
   discord_avatar_url,
   extract_active_trigger,
   fuzzy_match_score,
   truncate_utf8,
};
use crate::{
   Hook,
   active_language,
   user_presence_color,
};


use super::*;

pub(super) fn push_autocomplete_row(
   parent: &Node,
   children: &mut Vec<Node>,
   actions: &mut Vec<WsActionKind>,
   item: &AutocompleteCandidate,
   idx: usize,
) {
   if actions.len() >= 510 {
      return;
   }
   let act_idx = actions.len() as u16;
   actions.push(WsActionKind::PickAutocomplete(idx));
   let Ok(btn) = Node::create(
      Hook::WsAction(act_idx).into(),
      &Component::Button(Button {
         label:    item.primary.clone(),
         icon:     None,
         style:    ButtonStyle::Ghost,
         active:   false,
         disabled: false,
      }),
   ) else {
      return;
   };

   if let Ok(left) = Node::create(
      Hook::WsPanel.into(),
      &Component::Row(Stack {
         gap: Space::Sm,
         align: Align::Center,
         wrap: false,
      }),
   ) {
      if let Some(ref url) = item.avatar_url {
         if let Ok(img) = Node::create(
            Hook::WsPanel.into(),
            &Component::Image(Image {
               url:    url.clone(),
               width:  24,
               height: 24,
            }),
         ) {
            if let Some(pcol) = item.presence_color {
               if let (Ok(wrap), Ok(dot)) = (
                  Node::create(
                     Hook::WsPanel.into(),
                     &Component::Row(Stack {
                        gap: Space::None,
                        align: Align::Center,
                        wrap: false,
                     }),
                  ),
                  Node::create_badge(
                     Hook::WsPanel.into(),
                     &Badge {
                        text:  String::new(),
                        color: Some(pcol),
                     },
                  ),
               ) {
                  wrap.insert(&img, None);
                  wrap.insert(&dot, None);
                  left.insert(&wrap, None);
               } else {
                  left.insert(&img, None);
               }
            } else {
               left.insert(&img, None);
            }
         }
      } else if let Some(ref icon_name) = item.icon_name {
         if let Ok(ic) = Node::create(
            Hook::WsPanel.into(),
            &Component::Icon(Icon::Mana(icon_name.clone())),
         ) {
            left.insert(&ic, None);
         }
      } else if let Some(col) = item.badge_color {
         if let Ok(dot) = Node::create_badge(
            Hook::WsPanel.into(),
            &Badge {
               text:  " ".to_owned(),
               color: Some(col),
            },
         ) {
            left.insert(&dot, None);
         }
      }
      if let Ok(title) = Node::create(
         Hook::WsPanel.into(),
         &Component::Text(Text {
            value: item.primary.clone(),
            style: TextStyle::Body,
            color: item.badge_color,
         }),
      ) {
         left.insert(&title, None);
      }
      btn.insert(&left, None);
      if let Some(ref sec) = item.secondary {
         if let Ok(right) = Node::create(
            Hook::WsPanel.into(),
            &Component::Text(Text {
               value: truncate_utf8(sec, 36).to_owned(),
               style: TextStyle::Muted,
               color: None,
            }),
         ) {
            btn.insert(&right, None);
         }
      }
   }

   push_node(parent, children, btn);
}

pub(super) async fn update_autocomplete_for_input(input: &str) {
   let Some((start, kind, query)) = extract_active_trigger(input) else {
      let had_ac = with_ws(|st| {
         let had = !st.ac_items.is_empty();
         st.ac_kind = None;
         st.ac_query.clear();
         st.ac_items.clear();
         had
      });
      if had_ac {
         render_workspace();
      }
      return;
   };

   let seq = with_ws(|st| {
      st.ac_seq = st.ac_seq.wrapping_add(1);
      st.ac_seq
   });

   let lang_code = active_language().code;
   let candidates = match kind {
      TriggerKind::Slash => filter_slash_commands(&query, 6)
         .into_iter()
         .map(|spec| {
            let cmd = format!("/{}", spec.display_name(lang_code));
            AutocompleteCandidate {
               primary:        spec.usage(lang_code).to_owned(),
               secondary:      Some(spec.description(lang_code).to_owned()),
               avatar_url:     None,
               presence_color: None,
               icon_name:      Some("SlashBox".to_owned()),
               badge_color:    None,
               insert:         cmd.clone(),
               wire:           None,
               auto_execute:   !spec.takes_arg,
               slash_command:  Some(cmd),
            }
         })
         .collect(),
      TriggerKind::User => query_user_candidates(&query).await,
      TriggerKind::Role => query_role_candidates(&query).await,
      TriggerKind::Channel => query_channel_candidates(&query).await,
   };

   let applied = with_ws(|st| {
      if st.ac_seq != seq {
         return false;
      }
      st.ac_trigger_start = start;
      st.ac_kind = Some(kind);
      st.ac_query = query;
      st.ac_items = candidates;
      if !st.ac_items.is_empty() {
         st.show_msg_picker = false;
      }
      true
   });
   if applied {
      render_workspace();
   }
}

fn best_user_score(needle: &str, nick: &str, global: &str, username: &str) -> Option<u32> {
   let mut best: Option<u32> = None;
   for (idx, field) in [nick, global, username].iter().enumerate() {
      if field.is_empty() {
         continue;
      }
      if let Some(score) = fuzzy_match_score(needle, field) {
         // Slightly favor server nickname, then global name, then username
         let weighted = score.saturating_add((idx as u32) * 3);
         best = Some(best.map_or(weighted, |b| b.min(weighted)));
      }
   }
   best
}

async fn query_user_candidates(query: &str) -> Vec<AutocompleteCandidate> {
   let needle = query.trim();
   let active_gid = current_place().guild.map(|g| g.to_string());
   let recent_speakers: Vec<String> = with_ws(|st| {
      let mut ids = Vec::new();
      for m in st.recent_messages.iter().rev() {
         if !m.author_id.is_empty() && !ids.iter().any(|x| x == &m.author_id) {
            ids.push(m.author_id.clone());
         }
      }
      ids
   });

   let mut scored: Vec<(u32, String, AutocompleteCandidate)> = Vec::new();
   let mut seen_ids: Vec<String> = Vec::new();

   // 1. Query active guild's real `members` LEFT JOIN `users` in ONE fast SQLite query
   //    (preserves server nicknames, guild avatars, bots, and full Discord fuzzy matching!)
   if let Some(ref gid) = active_gid {
      let sql = "SELECT substr(m.k, 22), CAST(m.v AS TEXT), CAST(u.v AS TEXT) \
                 FROM members m LEFT JOIN users u ON u.k = substr(m.k, 22) \
                 WHERE m.k LIKE ? LIMIT 500"
         .to_owned();
      if let Ok(rows) = stores::sql(sql, vec![format!("{gid:0>20}:%")]).await {
         for row in rows.rows {
            let Some(raw_uid) = cell_text(row.first()) else {
               continue;
            };
            let uid = raw_uid.trim_start_matches('0');
            if uid.is_empty() || seen_ids.iter().any(|x| x == uid) {
               continue;
            }
            let m_val = cell_text(row.get(1))
               .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
            let u_val = cell_text(row.get(2))
               .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());

            let nick = m_val
               .as_ref()
               .and_then(|v| v.get("nick"))
               .and_then(|x| x.as_str())
               .unwrap_or("")
               .trim();
            let guild_avatar = m_val
               .as_ref()
               .and_then(|v| v.get("avatar"))
               .and_then(|x| x.as_str());
            let username = u_val
               .as_ref()
               .and_then(|v| v.get("username"))
               .and_then(|x| x.as_str())
               .unwrap_or("")
               .trim();
            let global = u_val
               .as_ref()
               .and_then(|v| v.get("global_name"))
               .and_then(|x| x.as_str())
               .unwrap_or("")
               .trim();
            let user_avatar = u_val
               .as_ref()
               .and_then(|v| v.get("avatar"))
               .and_then(|x| x.as_str());
            let discrim = u_val
               .as_ref()
               .and_then(|v| v.get("discriminator"))
               .and_then(|x| x.as_str());

            let primary = if !nick.is_empty() {
               nick
            } else if !global.is_empty() {
               global
            } else {
               username
            };
            if primary.is_empty() {
               continue;
            }
            let Some(mut score) = best_user_score(needle, nick, global, username) else {
               continue;
            };
            if let Some(pos) = recent_speakers.iter().position(|id| id == uid) {
               score = score.saturating_sub(25u32.saturating_sub((pos as u32) * 2));
            }
            seen_ids.push(uid.to_owned());
            let secondary = if !username.is_empty() {
               if let Some(d) = discrim.filter(|d| !d.is_empty() && *d != "0") {
                  Some(format!("{username}#{d}"))
               } else {
                  Some(username.to_owned())
               }
            } else {
               None
            };
            let avatar = discord_avatar_url(Some(gid), uid, guild_avatar, user_avatar, discrim);
            scored.push((
               score,
               primary.to_ascii_lowercase(),
               AutocompleteCandidate {
                  primary:        primary.to_owned(),
                  secondary,
                  avatar_url:     Some(avatar),
                  presence_color: user_presence_color(uid),
                  icon_name:      None,
                  badge_color:    None,
                  insert:         format!("@{primary}"),
                  wire:           Some(format!("<@{uid}>")),
                  auto_execute:   false,
                  slash_command:  None,
               },
            ));
         }
      }
   }

   // 2. Supplement from `users` cache (for DMs, bots, or fuzzy hits not yet in guild `members`)
   if scored.len() < 12 {
      let (sql, args) = if needle.is_empty() {
         ("SELECT k, CAST(v AS TEXT) FROM users LIMIT 40".to_owned(), Vec::new())
      } else {
         let first_ch = needle.chars().next().map(|c| c.to_ascii_lowercase()).unwrap_or('a');
         (
            "SELECT k, CAST(v AS TEXT) FROM users WHERE LOWER(CAST(v AS TEXT)) LIKE ? LIMIT 250".to_owned(),
            vec![format!("%{first_ch}%")],
         )
      };
      if let Ok(rows) = stores::sql(sql, args).await {
         for row in rows.rows {
            let (Some(k), Some(v)) = (cell_text(row.first()), cell_text(row.get(1))) else {
               continue;
            };
            let uid = k.trim_start_matches('0');
            if uid.is_empty() || seen_ids.iter().any(|x| x == uid) {
               continue;
            }
            let Ok(val) = serde_json::from_str::<serde_json::Value>(&v) else {
               continue;
            };
            let username = val.get("username").and_then(|x| x.as_str()).unwrap_or("").trim();
            let global = val.get("global_name").and_then(|x| x.as_str()).unwrap_or("").trim();
            let user_avatar = val.get("avatar").and_then(|x| x.as_str());
            let discrim = val.get("discriminator").and_then(|x| x.as_str());
            let primary = if !global.is_empty() { global } else { username };
            if primary.is_empty() {
               continue;
            }
            let Some(base_score) = best_user_score(needle, "", global, username) else {
               continue;
            };
            // Guild members rank slightly ahead of non-member global cache users on ties
            let mut score = base_score.saturating_add(if active_gid.is_some() { 120 } else { 0 });
            if let Some(pos) = recent_speakers.iter().position(|id| id == uid) {
               score = score.saturating_sub(140u32.saturating_sub((pos as u32) * 3));
            }
            seen_ids.push(uid.to_owned());
            let secondary = if !username.is_empty() {
               if let Some(d) = discrim.filter(|d| !d.is_empty() && *d != "0") {
                  Some(format!("{username}#{d}"))
               } else {
                  Some(username.to_owned())
               }
            } else {
               None
            };
            let avatar = discord_avatar_url(None, uid, None, user_avatar, discrim);
            scored.push((
               score,
               primary.to_ascii_lowercase(),
               AutocompleteCandidate {
                  primary:        primary.to_owned(),
                  secondary,
                  avatar_url:     Some(avatar),
                  presence_color: user_presence_color(uid),
                  icon_name:      None,
                  badge_color:    None,
                  insert:         format!("@{primary}"),
                  wire:           Some(format!("<@{uid}>")),
                  auto_execute:   false,
                  slash_command:  None,
               },
            ));
         }
      }
   }

   // 3. Also include matching active-guild Roles (just like Discord's native `@` popup!)
   if let Some(ref gid) = active_gid {
      let roles = query_role_scored(gid, needle).await;
      for (r_score, key, cand) in roles.into_iter().take(4) {
         // Place exact/prefix roles right alongside members cleanly
         scored.push((r_score.saturating_add(15), key, cand));
      }
   }

   // 4. Also include matching DM / Group DM chats when the user typed a query
   if !needle.is_empty() {
      for (dm_score, key, cand) in query_dm_scored(needle).await.into_iter().take(3) {
         scored.push((dm_score.saturating_add(45), key, cand));
      }
   }

   scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
   scored.into_iter().take(6).map(|(_, _, c)| c).collect()
}

async fn query_role_scored(
   gid: &str,
   needle: &str,
) -> Vec<(u32, String, AutocompleteCandidate)> {
   let mut roles: Vec<(String, String, Option<u32>)> = Vec::new();
   let padded = format!("{gid:0>20}");
   if let Ok(rows) = stores::sql(
      "SELECT json_extract(CAST(v AS TEXT), '$.roles') FROM guilds WHERE k = ? LIMIT 1".to_owned(),
      vec![padded],
   )
   .await
   {
      if let Some(json_str) = rows.rows.first().and_then(|r| cell_text(r.first())) {
         if let Ok(val) = serde_json::from_str::<serde_json::Value>(&json_str) {
            let list: Vec<&serde_json::Value> = match &val {
               serde_json::Value::Array(arr) => arr.iter().collect(),
               serde_json::Value::Object(map) => map.values().collect(),
               _ => Vec::new(),
            };
            for r in list {
               if let (Some(id), Some(name)) = (
                  r.get("id").and_then(|x| x.as_str()),
                  r.get("name").and_then(|x| x.as_str()),
               ) {
                  let col = r
                     .get("color")
                     .and_then(|x| x.as_u64())
                     .map(|c| c as u32)
                     .filter(|&c| c != 0);
                  if !name.is_empty() && name != "@everyone" {
                     roles.push((id.to_owned(), name.to_owned(), col));
                  }
               }
            }
         }
      }
   }

   if roles.is_empty() {
      if let Ok(resp) = discord::get(format!("/guilds/{gid}/roles")).await {
         if let Ok(serde_json::Value::Array(arr)) = serde_json::from_str(&resp.body) {
            for r in arr {
               if let (Some(id), Some(name)) = (
                  r.get("id").and_then(|x| x.as_str()),
                  r.get("name").and_then(|x| x.as_str()),
               ) {
                  let col = r
                     .get("color")
                     .and_then(|x| x.as_u64())
                     .map(|c| c as u32)
                     .filter(|&c| c != 0);
                  if !name.is_empty() && name != "@everyone" {
                     roles.push((id.to_owned(), name.to_owned(), col));
                  }
               }
            }
         }
      }
   }

   let mut scored: Vec<(u32, String, AutocompleteCandidate)> = roles
      .into_iter()
      .filter_map(|(id, name, col)| {
         let clean = name.trim_start_matches('@');
         let score = fuzzy_match_score(needle, clean)?;
         let display = format!("@&{clean}");
         Some((
            score,
            clean.to_ascii_lowercase(),
            AutocompleteCandidate {
               primary:        format!("@{clean}"),
               secondary:      Some(
                  if active_language().code.starts_with("es") { "Rol" } else { "Role" }.to_owned(),
               ),
               avatar_url:     None,
               presence_color: None,
               icon_name:      None,
               badge_color:    col,
               insert:         display,
               wire:           Some(format!("<@&{id}>")),
               auto_execute:   false,
               slash_command:  None,
            },
         ))
      })
      .collect();
   scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
   scored
}

async fn query_role_candidates(query: &str) -> Vec<AutocompleteCandidate> {
   let Some(gid) = current_place().guild.map(|g| g.to_string()) else {
      return Vec::new();
   };
   query_role_scored(&gid, query.trim())
      .await
      .into_iter()
      .take(6)
      .map(|(_, _, c)| c)
      .collect()
}

async fn query_dm_scored(needle: &str) -> Vec<(u32, String, AutocompleteCandidate)> {
   let mut raw_dms: Vec<(String, u64, String, Vec<String>)> = Vec::new();
   if let Ok(rows) = stores::sql(
      "SELECT k, CAST(v AS TEXT) FROM channels WHERE k LIKE '00000000000000000000:%' LIMIT 150".to_owned(),
      Vec::new(),
   )
   .await
   {
      for row in rows.rows {
         let (Some(k), Some(v)) = (cell_text(row.first()), cell_text(row.get(1))) else {
            continue;
         };
         let cid = k.rsplit(':').next().unwrap_or("").trim_start_matches('0');
         if cid.is_empty() {
            continue;
         }
         let Ok(val) = serde_json::from_str::<serde_json::Value>(&v) else {
            continue;
         };
         let ch_type = val.get("type").and_then(|x| x.as_u64()).unwrap_or(0);
         if !matches!(ch_type, 1 | 3) {
            continue;
         }
         let explicit_name = val
            .get("name")
            .and_then(|x| x.as_str())
            .filter(|s| !s.trim().is_empty() && !s.eq_ignore_ascii_case("___hidden___"))
            .unwrap_or("")
            .to_owned();
         let rids: Vec<String> = val
            .get("recipient_ids")
            .and_then(|x| x.as_array())
            .map(|a| a.iter().filter_map(|u| u.as_str().map(str::to_owned)).take(3).collect())
            .unwrap_or_default();
         raw_dms.push((cid.to_owned(), ch_type, explicit_name, rids));
      }
   }

   // Batch-resolve recipient usernames & avatars in ONE SQL query
   let mut uids = Vec::new();
   for (_, _, _, rids) in &raw_dms {
      for u in rids {
         if !uids.iter().any(|x| x == u) && uids.len() < 120 {
            uids.push(u.clone());
         }
      }
   }
   let mut user_info: std::collections::BTreeMap<String, (String, String, Option<String>, Option<String>)> =
      std::collections::BTreeMap::new();
   if !uids.is_empty() {
      let keys: Vec<String> = uids.iter().map(|id| format!("{id:0>20}")).collect();
      let placeholders = vec!["?"; keys.len()].join(",");
      let sql = format!("SELECT k, CAST(v AS TEXT) FROM users WHERE k IN ({placeholders})");
      if let Ok(rows) = stores::sql(sql, keys).await {
         for row in rows.rows {
            let (Some(k), Some(v)) = (cell_text(row.first()), cell_text(row.get(1))) else {
               continue;
            };
            let uid = k.trim_start_matches('0');
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&v) {
               let username = val.get("username").and_then(|x| x.as_str()).unwrap_or("").to_owned();
               let global = val.get("global_name").and_then(|x| x.as_str()).unwrap_or("").to_owned();
               let disp = if !global.trim().is_empty() { global } else { username.clone() };
               let avatar = val.get("avatar").and_then(|x| x.as_str()).map(str::to_owned);
               let discrim = val.get("discriminator").and_then(|x| x.as_str()).map(str::to_owned);
               if !uid.is_empty() && !disp.is_empty() {
                  user_info.insert(uid.to_owned(), (disp, username, avatar, discrim));
               }
            }
         }
      }
   }

   let mut scored = Vec::new();
   for (cid, ch_type, explicit_name, rids) in raw_dms {
      let (primary, avatar_url, presence_color, kind_lbl, alt_search) = if ch_type == 1 {
         let Some(uid) = rids.first() else { continue };
         let Some((disp, uname, av, disc)) = user_info.get(uid) else { continue };
         let dm_lbl = if active_language().code.starts_with("es") {
            "Mensaje directo"
         } else {
            "Direct Message"
         };
         (
            disp.clone(),
            Some(discord_avatar_url(None, uid, None, av.as_deref(), disc.as_deref())),
            user_presence_color(uid),
            dm_lbl,
            uname.clone(),
         )
      } else {
         let joined: String = rids
            .iter()
            .filter_map(|u| user_info.get(u).map(|(d, _, _, _)| d.as_str()))
            .collect::<Vec<_>>()
            .join(", ");
         let title = if !explicit_name.is_empty() {
            explicit_name
         } else if !joined.is_empty() {
            joined.clone()
         } else {
            continue;
         };
         let dm_group_lbl = if active_language().code.starts_with("es") {
            "Grupo DM"
         } else {
            "Group DM"
         };
         (title, None, None, dm_group_lbl, joined)
      };
      let score = fuzzy_match_score(needle, &primary).or_else(|| fuzzy_match_score(needle, &alt_search));
      let Some(score) = score else { continue };
      let insert = if ch_type == 1 {
         format!("#@{primary}")
      } else {
         format!("#{primary}")
      };
      scored.push((
         score,
         primary.to_ascii_lowercase(),
         AutocompleteCandidate {
            primary:        primary.clone(),
            secondary:      Some(kind_lbl.to_owned()),
            avatar_url,
            presence_color,
            icon_name:      Some("Chat".to_owned()),
            badge_color:    None,
            insert,
            wire:           Some(format!("<#{cid}>")),
            auto_execute:   false,
            slash_command:  None,
         },
      ));
   }
   scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
   scored
}

fn mana_icon_for_channel_type(ch_type: u64) -> (&'static str, &'static str) {
   let is_es = active_language().code.starts_with("es");
   match ch_type {
      2 | 13 => ("VoiceNormal", if is_es { "Voz" } else { "Voice" }),
      5 => ("Announcements", if is_es { "Anuncios" } else { "Announcements" }),
      15 | 16 => ("Forum", if is_es { "Foro" } else { "Forum" }),
      10 | 11 | 12 => ("Thread", if is_es { "Hilo" } else { "Thread" }),
      _ => ("Text", if is_es { "Texto" } else { "Text" }),
   }
}

async fn query_channel_candidates(query: &str) -> Vec<AutocompleteCandidate> {
   let needle = query.trim();
   let active_gid = current_place().guild.map(|g| g.to_string());
   let mut scored: Vec<(u32, String, AutocompleteCandidate)> = Vec::new();
   let mut seen_cids: Vec<String> = Vec::new();

   // 1. Active guild visible channels & threads (STRICTLY excluding `___hidden___`,
   //    categories, and inaccessible channels via `channel_access`!)
   if let Some(ref gid) = active_gid {
      let sql = "SELECT c.k, CAST(c.v AS TEXT), CAST(a.v AS TEXT) \
                 FROM channels c LEFT JOIN channel_access a ON a.k = c.k \
                 WHERE c.k LIKE ? \
                   AND json_extract(CAST(c.v AS TEXT), '$.name') IS NOT NULL \
                   AND LOWER(json_extract(CAST(c.v AS TEXT), '$.name')) != '___hidden___' \
                 LIMIT 300"
         .to_owned();
      if let Ok(rows) = stores::sql(sql, vec![format!("{gid:0>20}:%")]).await {
         for row in rows.rows {
            let (Some(k), Some(v)) = (cell_text(row.first()), cell_text(row.get(1))) else {
               continue;
            };
            if let Some(acc) = cell_text(row.get(2)) {
               if acc.ends_with(",false]") {
                  continue;
               }
            }
            let cid = k.rsplit(':').next().unwrap_or("").trim_start_matches('0');
            if cid.is_empty() || seen_cids.iter().any(|x| x == cid) {
               continue;
            }
            let Ok(val) = serde_json::from_str::<serde_json::Value>(&v) else {
               continue;
            };
            let ch_type = val.get("type").and_then(|x| x.as_u64()).unwrap_or(0);
            if ch_type == 4 {
               continue;
            }
            let Some(name) = val
               .get("name")
               .and_then(|x| x.as_str())
               .map(str::trim)
               .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("___hidden___"))
            else {
               continue;
            };
            let Some(score) = fuzzy_match_score(needle, name) else {
               continue;
            };
            seen_cids.push(cid.to_owned());
            let (icon_name, kind_label) = mana_icon_for_channel_type(ch_type);
            scored.push((
               score,
               name.to_ascii_lowercase(),
               AutocompleteCandidate {
                  primary:        name.to_owned(),
                  secondary:      Some(kind_label.to_owned()),
                  avatar_url:     None,
                  presence_color: None,
                  icon_name:      Some(icon_name.to_owned()),
                  badge_color:    None,
                  insert:         format!("#{name}"),
                  wire:           Some(format!("<#{cid}>")),
                  auto_execute:   false,
                  slash_command:  None,
               },
            ));
         }
      }
   }

   // 2. Matching DM / Group DM chats (so `#` can also pick any private chat!)
   for (dm_score, key, cand) in query_dm_scored(needle).await.into_iter().take(4) {
      let penalty = if active_gid.is_some() { 40 } else { 0 };
      scored.push((dm_score.saturating_add(penalty), key, cand));
   }

   // 3. Matching visible channels from OTHER servers when a query is typed (showing Server name!)
   if !needle.is_empty() && scored.len() < 12 {
      let mut guild_names: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
      if let Ok(grows) = stores::sql(
         "SELECT k, json_extract(CAST(v AS TEXT), '$.properties.name'), json_extract(CAST(v AS TEXT), '$.name') FROM guilds LIMIT 200".to_owned(),
         Vec::new(),
      )
      .await
      {
         for r in grows.rows {
            if let Some(k) = cell_text(r.first()) {
               let gid = k.trim_start_matches('0');
               let gn = cell_text(r.get(1))
                  .filter(|s| !s.trim().is_empty())
                  .or_else(|| cell_text(r.get(2)).filter(|s| !s.trim().is_empty()));
               if let Some(gn) = gn {
                  guild_names.insert(gid.to_owned(), gn);
               }
            }
         }
      }
      let sql = "SELECT c.k, CAST(c.v AS TEXT), CAST(a.v AS TEXT) \
                 FROM channels c LEFT JOIN channel_access a ON a.k = c.k \
                 WHERE c.k NOT LIKE '00000000000000000000:%' \
                   AND json_extract(CAST(c.v AS TEXT), '$.name') IS NOT NULL \
                   AND LOWER(json_extract(CAST(c.v AS TEXT), '$.name')) != '___hidden___' \
                   AND LOWER(json_extract(CAST(c.v AS TEXT), '$.name')) LIKE ? \
                 LIMIT 80"
         .to_owned();
      if let Ok(rows) = stores::sql(sql, vec![format!("%{}%", needle.to_ascii_lowercase())]).await {
         for row in rows.rows {
            let (Some(k), Some(v)) = (cell_text(row.first()), cell_text(row.get(1))) else {
               continue;
            };
            if let Some(acc) = cell_text(row.get(2)) {
               if acc.ends_with(",false]") {
                  continue;
               }
            }
            let (raw_g, raw_c) = k.split_once(':').unwrap_or(("", &k));
            let gid = raw_g.trim_start_matches('0');
            let cid = raw_c.trim_start_matches('0');
            if cid.is_empty() || seen_cids.iter().any(|x| x == cid) {
               continue;
            }
            let Ok(val) = serde_json::from_str::<serde_json::Value>(&v) else {
               continue;
            };
            let ch_type = val.get("type").and_then(|x| x.as_u64()).unwrap_or(0);
            if ch_type == 4 {
               continue;
            }
            let Some(name) = val
               .get("name")
               .and_then(|x| x.as_str())
               .map(str::trim)
               .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("___hidden___"))
            else {
               continue;
            };
            let Some(score) = fuzzy_match_score(needle, name) else {
               continue;
            };
            seen_cids.push(cid.to_owned());
            let (icon_name, kind_label) = mana_icon_for_channel_type(ch_type);
            let sec = match guild_names.get(gid) {
               Some(gn) => format!("{} · {kind_label}", truncate_utf8(gn, 20)),
               None => kind_label.to_owned(),
            };
            scored.push((
               score.saturating_add(90),
               name.to_ascii_lowercase(),
               AutocompleteCandidate {
                  primary:        name.to_owned(),
                  secondary:      Some(sec),
                  avatar_url:     None,
                  presence_color: None,
                  icon_name:      Some(icon_name.to_owned()),
                  badge_color:    None,
                  insert:         format!("#{name}"),
                  wire:           Some(format!("<#{cid}>")),
                  auto_execute:   false,
                  slash_command:  None,
               },
            ));
         }
      }
   }

   scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
   scored.into_iter().take(6).map(|(_, _, c)| c).collect()
}

pub(super) fn cell_text(cell: Option<&stores::Cell>) -> Option<String> {
   cell.and_then(crate::context::cell_to_text)
}

