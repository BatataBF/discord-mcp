mod appearance_audio;
mod discord_ops;
mod host_ui;

use crate::sunbird::plugin::http;
use crate::{bridge_request, url_encode};

pub(crate) async fn execute_rpc(item: &serde_json::Value) -> serde_json::Value {
   let method = item.get("method").and_then(|v| v.as_str()).unwrap_or("GET").to_uppercase();
   let path = item.get("path").and_then(|v| v.as_str()).unwrap_or("");

   if let Some(res) = host_ui::dispatch(method.as_str(), path, item).await {
      return res;
   }
   if let Some(res) = appearance_audio::dispatch(method.as_str(), path, item).await {
      return res;
   }
   if let Some(res) = discord_ops::dispatch(method.as_str(), path, item).await {
      return res;
   }
   serde_json::json!({ "ok": false, "error": format!("Unsupported RPC method: {method}") })
}

pub(crate) async fn process_rpc_queue() -> Result<(), String> {
   let raw = bridge_request(http::Method::Get, "/discord/rpc?wait=8000", None).await?;
   let val: serde_json::Value = serde_json::from_str(&raw).map_err(|e| format!("RPC JSON: {e}"))?;
   let items = val.get("items").and_then(|v| v.as_array()).cloned().unwrap_or_default();

   for item in items {
      let id = item.get("id").and_then(|v| v.as_str()).unwrap_or("");
      if id.is_empty() {
         continue;
      }
      let result_payload = execute_rpc(&item).await;
      let _ = bridge_request(
         http::Method::Post,
         &format!("/discord/rpc/{}/result", url_encode(id)),
         Some(&result_payload.to_string()),
      )
      .await;
   }
   Ok(())
}
