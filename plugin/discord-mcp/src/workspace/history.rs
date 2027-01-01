
use crate::sunbird::plugin::{
   http,
   ui::{
      current_place,
      toast,
   },
};
use crate::util::{
   collect_mention_ids,
   parse_assistant_directives,
   truncate_utf8,
   url_encode,
};
use crate::{
   ResolvedEntities,
   bridge_request,
   ct,
   resolve_channel_context,
};


use super::*;

pub(super) async fn resolve_active_chat_scope(scope: &str) -> (String, String) {
   if scope == "global" {
      return ("global".to_owned(), ct().scope_global.to_owned());
   }
   let Some(cid) = current_place().channel.map(|c| c.to_string()) else {
      return ("global".to_owned(), ct().scope_global.to_owned());
   };
   let (ch_name, _gid, g_name) = resolve_channel_context(&cid).await;
   let ch = if ch_name.starts_with('#') || ch_name.starts_with('@') || ch_name.starts_with("DM") {
      ch_name
   } else {
      format!("#{ch_name}")
   };
   let label = match g_name.as_deref().filter(|s| !s.is_empty()) {
      Some(g) => format!("{ch} · {g}"),
      None => ch,
   };
   (format!("channel:{cid}"), label)
}

pub(super) async fn load_chat_history(scope_key: &str) -> Option<Vec<ChatTurn>> {
   let path = format!("/discord/ai-chats/{}", url_encode(scope_key));
   let Ok(raw) = bridge_request(http::Method::Get, &path, None).await else {
      return None;
   };
   let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
      return None;
   };
   let mut turns: Vec<ChatTurn> = val
      .get("messages")
      .and_then(|v| v.as_array())?
      .iter()
      .filter_map(|item| {
         let role = item.get("role")?.as_str()?.to_owned();
         let raw_content = item.get("content")?.as_str()?.to_owned();
         let provider = item.get("provider").and_then(|v| v.as_str()).map(str::to_owned);
         let ts = item.get("ts").and_then(|v| v.as_u64()).unwrap_or(0);
         let entities = item
            .get("entities")
            .map(ResolvedEntities::from_json)
            .unwrap_or_default();
         let (content, draft, actions) = if role == "assistant" {
            let (d, dr, acts) = parse_assistant_directives(&raw_content);
            (
               d,
               dr,
               acts.into_iter().map(|a| (a, ChatActionStatus::Pending)).collect(),
            )
         } else {
            (raw_content, None, Vec::new())
         };
         Some(ChatTurn {
            role,
            content,
            provider,
            ts,
            draft,
            actions,
            entities,
         })
      })
      .collect();

   // Hydrate any historical turns saved without `entities` in ONE batched SQLite pass
   // so `@user-123456` never appears, turning every cached mention into a real Discord pill.
   let mut combined = String::new();
   let mut needs_hydrate = false;
   for turn in &turns {
      let text = match &turn.draft {
         Some(d) => format!("{}\n{d}", turn.content),
         None => turn.content.clone(),
      };
      let unwrapped = crate::util::unwrap_backticked_discord_tokens(&text);
      let (u, c, r) = collect_mention_ids(&unwrapped);
      let missing = u.iter().any(|id| !turn.entities.cached_users.iter().any(|x| x == id))
         || c.iter().any(|id| !turn.entities.cached_channels.iter().any(|x| x == id))
         || r.iter().any(|id| !turn.entities.cached_roles.iter().any(|x| x == id));
      if missing {
         needs_hydrate = true;
         combined.push_str(&unwrapped);
         combined.push('\n');
      }
   }
   if needs_hydrate {
      let mut shared = ResolvedEntities::default();
      crate::enrich_entities_for_text(&combined, &mut shared).await;
      for turn in &mut turns {
         for (k, v) in &shared.users {
            if !turn.entities.users.iter().any(|(ek, _)| ek == k) {
               turn.entities.users.push((k.clone(), v.clone()));
            }
         }
         for id in &shared.cached_users {
            if !turn.entities.cached_users.iter().any(|x| x == id) {
               turn.entities.cached_users.push(id.clone());
            }
         }
         for (k, v) in &shared.channels {
            if !turn.entities.channels.iter().any(|(ek, _)| ek == k) {
               turn.entities.channels.push((k.clone(), v.clone()));
            }
         }
         for id in &shared.cached_channels {
            if !turn.entities.cached_channels.iter().any(|x| x == id) {
               turn.entities.cached_channels.push(id.clone());
            }
         }
         for (k, v) in &shared.roles {
            if !turn.entities.roles.iter().any(|(ek, _)| ek == k) {
               turn.entities.roles.push((k.clone(), v.clone()));
            }
         }
         for id in &shared.cached_roles {
            if !turn.entities.cached_roles.iter().any(|x| x == id) {
               turn.entities.cached_roles.push(id.clone());
            }
         }
      }
   }

   Some(turns)
}

pub(super) async fn save_chat_history(scope_key: &str, turns: &[ChatTurn]) {
   let serialized: Vec<serde_json::Value> = turns
      .iter()
      .map(|t| {
         let mut content = t.content.clone();
         if let Some(ref draft) = t.draft {
            content.push_str("\n```discord-draft\n");
            content.push_str(draft);
            content.push_str("\n```");
         }
         serde_json::json!({
            "role": t.role,
            "content": content,
            "provider": t.provider,
            "ts": t.ts,
            "entities": t.entities.to_json(),
         })
      })
      .collect();
   let payload = serde_json::json!({ "messages": serialized });
   let path = format!("/discord/ai-chats/{}", url_encode(scope_key));
   if let Err(err) = bridge_request(http::Method::Put, &path, Some(&payload.to_string())).await {
      toast(truncate_utf8(&err, 140));
   }
}

