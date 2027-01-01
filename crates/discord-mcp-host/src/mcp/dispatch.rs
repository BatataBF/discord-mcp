use reqwest::Method;
use serde_json::Value;

use super::bridge_tools::{bridge_call, bridge_tool_request, unwrap_discord, BridgeWrap};

pub(super) async fn run_tool(
    client: &reqwest::Client,
    token: &str,
    name: &str,
    a: &Value,
) -> Result<Value, String> {
    if let Some(route) = crate::discord_reads::route(name, a) {
        let (method, path) = route?;
        return Ok(unwrap_discord(
            bridge_call(client, token, method, &format!("/discord{path}"), None).await?,
        ));
    }
    if let Some(request) = crate::expressions::request(name, a).await {
        let request = request?;
        return Ok(unwrap_discord(
            bridge_call(
                client,
                token,
                request.method,
                &format!("/discord{}", request.path),
                request.json,
            )
            .await?,
        ));
    }
    if let Some(dispatch) = crate::phoenix_client::dispatch(name, a) {
        return match dispatch? {
            crate::phoenix_client::PhoenixDispatch::ClientAction { action, body } => {
                Ok(bridge_call(
                    client,
                    token,
                    Method::POST,
                    &format!("/discord/client/{action}"),
                    Some(body),
                )
                .await?
                .get("result")
                .cloned()
                .unwrap_or(Value::Null))
            }
            crate::phoenix_client::PhoenixDispatch::Rest { method, path, body } => {
                Ok(unwrap_discord(
                    bridge_call(client, token, method, &format!("/discord{path}"), body).await?,
                ))
            }
        };
    }
    let (method, endpoint, body, wrap) = bridge_tool_request(name, a)?;
    let response = bridge_call(client, token, method, &endpoint, body).await?;
    Ok(match wrap {
        BridgeWrap::Raw => response,
        BridgeWrap::ResultField => response.get("result").cloned().unwrap_or(Value::Null),
        BridgeWrap::UnwrapDiscord => unwrap_discord(response),
    })
}
