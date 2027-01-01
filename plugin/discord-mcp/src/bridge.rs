
use crate::sunbird::plugin::{
   discord, discord_write, http,
   types::Platform,
};
use crate::*;

pub(crate) async fn bridge_request(method: http::Method, path: &str, body: Option<&str>) -> Result<String, String> {
   let opts = Options::load();
   let base = opts.bridge_url.trim().trim_end_matches('/');
   if !is_loopback_url(base) {
      return Err("Bridge URL must be loopback (127.0.0.1 or localhost)".into());
   }
   let url = format!("{base}{path}");
   let mut headers = vec![
      ("Accept".into(), "application/json".into()),
      ("X-Plugin-Version".into(), PLUGIN_VERSION.into()),
   ];
   if !opts.bridge_token.is_empty() {
      headers.push(("Authorization".into(), format!("Bearer {}", opts.bridge_token)));
   }
   if body.is_some() {
      headers.push(("Content-Type".into(), "application/json".into()));
   }
   let req = http::Request {
      method,
      url,
      headers,
      body: body.map(|b| b.as_bytes().to_vec()),
   };
   let resp = http::fetch(req).await.map_err(|e| format!("HTTP error: {e:?}"))?;
   let text = String::from_utf8_lossy(&resp.body).into_owned();
   if resp.status >= 400 {
      return Err(format!("Bridge HTTP {}: {}", resp.status, truncate_utf8(&text, 300)));
   }
   Ok(text)
}

pub(crate) async fn resolve_dm_channel(recipient: &str) -> Result<String, String> {
   if recipient.chars().all(|c| c.is_ascii_digit()) && recipient.len() >= 15 {
      // Open/get DM with user ID
      let body = serde_json::json!({ "recipient_id": recipient }).to_string();
      let dm_resp = discord_write::send(discord_write::Write {
         method: discord_write::WriteMethod::Post,
         path: "/users/@me/channels".into(),
         body: Some(body),
      })
      .await
      .map_err(|e| format!("DM open error: {e:?}"))?;
      let v: serde_json::Value = serde_json::from_str(&dm_resp.body).map_err(|e| e.to_string())?;
      if let Some(cid) = v.get("id").and_then(|x| x.as_str()) {
         return Ok(cid.to_owned());
      }
      return Err(format!("Could not open DM for user {recipient}"));
   }

   let needle = recipient.to_lowercase();
   if let Ok(rel_resp) = discord::get("/users/@me/relationships".into()).await {
      if let Ok(serde_json::Value::Array(list)) = serde_json::from_str(&rel_resp.body) {
         if let Some(uid) = list.iter().find_map(|r| {
            let user = r.get("user")?;
            let matches = [
               user.get("username").and_then(|v| v.as_str()),
               user.get("global_name").and_then(|v| v.as_str()),
               r.get("nickname").and_then(|v| v.as_str()),
            ]
            .into_iter()
            .flatten()
            .any(|s| s.to_lowercase() == needle || s.to_lowercase().contains(&needle));
            if matches {
               user.get("id").and_then(|v| v.as_str()).map(String::from)
            } else {
               None
            }
         }) {
            return Box::pin(resolve_dm_channel(&uid)).await;
         }
      }
   }

   if let Ok(dm_list_resp) = discord::get("/users/@me/channels".into()).await {
      if let Ok(serde_json::Value::Array(channels)) = serde_json::from_str(&dm_list_resp.body) {
         if let Some(cid) = channels.iter().find_map(|c| {
            let recips = c.get("recipients")?.as_array()?;
            let ok = recips.iter().any(|u| {
               [
                  u.get("username").and_then(|v| v.as_str()),
                  u.get("global_name").and_then(|v| v.as_str()),
               ]
               .into_iter()
               .flatten()
               .any(|s| s.to_lowercase() == needle || s.to_lowercase().contains(&needle))
            });
            if ok {
               c.get("id").and_then(|v| v.as_str()).map(String::from)
            } else {
               None
            }
         }) {
            return Ok(cid);
         }
      }
   }

   Err(format!("Recipient not found: {recipient}"))
}

pub(crate) async fn sync_outbox_path(path: &str) -> Result<String, String> {
   let raw = bridge_request(http::Method::Get, path, None).await?;
   let val: serde_json::Value = serde_json::from_str(&raw).map_err(|e| format!("JSON error: {e}"))?;
   let items = val.get("items").and_then(|v| v.as_array()).cloned().unwrap_or_default();
   if items.is_empty() {
      return Ok("No queued messages.".into());
   }

   let mut sent = 0usize;
   for item in items {
      let content = item.get("content").and_then(|v| v.as_str()).unwrap_or("");
      if content.is_empty() {
         continue;
      }
      let channel_id = if let Some(cid) = item.get("channel_id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
         Ok(cid.to_owned())
      } else {
         let recipient = item.get("recipient").and_then(|v| v.as_str()).unwrap_or("");
         if recipient.is_empty() {
            continue;
         }
         resolve_dm_channel(recipient).await
      };

      if let Ok(cid) = channel_id {
         let payload = serde_json::json!({ "content": content }).to_string();
         if discord_write::send(discord_write::Write {
            method: discord_write::WriteMethod::Post,
            path: format!("/channels/{cid}/messages"),
            body: Some(payload),
         })
         .await
            .is_ok_and(|response| (200..300).contains(&response.status))
         {
            sent += 1;
         }
      }
   }
   Ok(format!("Sent {sent} queued message(s) to Discord."))
}

pub(crate) fn platform_name(p: Platform) -> &'static str {
   match p {
      Platform::Android => "android",
      Platform::Ios => "ios",
      Platform::Windows => "windows",
      Platform::Linux => "linux",
      Platform::Macos => "macos",
   }
}

