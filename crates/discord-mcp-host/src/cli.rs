use std::time::Duration;

use reqwest::Method;
use serde_json::{json, Value};

use crate::platform::{
    bridge_base_url, ensure_token, read_bounded_http_body, shared_local_http_client,
    MAX_HTTP_RESPONSE_BYTES,
};

async fn req(
    base_url: &str,
    token: &str,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> Result<Value, String> {
    let url = format!("{base_url}{path}");
    let mut r = shared_local_http_client()
        .request(method, &url)
        .timeout(Duration::from_secs(60))
        .header("Authorization", format!("Bearer {token}"));
    if let Some(b) = body {
        r = r.json(&b);
    }
    let res = r.send().await.map_err(|e| format!("Request failed: {e}"))?;
    let status = res.status();
    let bytes = read_bounded_http_body(res, MAX_HTTP_RESPONSE_BYTES).await?;
    let val: Value = serde_json::from_slice(&bytes).map_err(|e| format!("Invalid JSON: {e}"))?;
    if !status.is_success() {
        return Err(format!("HTTP {status}: {val}"));
    }
    Ok(val)
}

pub async fn run_cli(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    run_cli_with_target(args, &bridge_base_url(), None).await
}

pub async fn run_doctor() -> Result<(), Box<dyn std::error::Error>> {
    let report = build_doctor_report(&bridge_base_url()).await;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

async fn build_doctor_report(base_url: &str) -> Value {
    let config_dir = crate::platform::config_dir();
    let token_path = crate::platform::token_path();
    let has_http_bearer = std::env::var("MCP_HTTP_BEARER_TOKEN")
        .ok()
        .is_some_and(|v| v.trim().len() >= 32);

    let (caps, sunbird_runtime) = tokio::join!(
        crate::platform::platform_capabilities_async(),
        tokio::task::spawn_blocking(crate::platform::detect_sunbird_runtime)
    );
    let sunbird_runtime = sunbird_runtime.unwrap_or_else(|_| crate::platform::SunbirdRuntimeInfo {
        variant: "unknown",
        path: None,
        capabilities: crate::platform::SunbirdRuntimeCapabilities::official(),
    });
    let bridge_health = match shared_local_http_client()
        .get(format!("{base_url}/health"))
        .timeout(Duration::from_secs(3))
        .send()
        .await
    {
        Ok(res) if res.status().is_success() => {
            crate::platform::read_bounded_http_body(res, MAX_HTTP_RESPONSE_BYTES)
                .await
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        }
        _ => None,
    };
    let bridge_reachable = bridge_health.is_some();
    let plugin_connected = bridge_health
        .as_ref()
        .and_then(|v| v.get("pluginConnected"))
        .and_then(Value::as_bool)
        .unwrap_or(false);

    json!({
        "version": crate::platform::BRIDGE_VERSION,
        "platform": caps.platform,
        "arch": caps.arch,
        "configDir": config_dir.to_string_lossy(),
        "bridgeTokenPresent": token_path.exists(),
        "mcpHttpBearerConfigured": has_http_bearer,
        "phoenix": {
            "bridgeUrl": base_url,
            "bridgeReachable": bridge_reachable,
            "pluginConnected": plugin_connected,
            "sunbirdRuntime": sunbird_runtime
        },
        "mediaTools": caps.tools
    })
}

fn require_snowflake<'a>(value: Option<&'a String>, usage: &str) -> Result<&'a str, String> {
    let raw = value.map(String::as_str).ok_or_else(|| usage.to_owned())?;
    if !crate::platform::is_snowflake(raw) {
        return Err(format!("Invalid Discord ID: {raw}"));
    }
    Ok(raw)
}

fn build_command(
    cmd: &str,
    rest: &[String],
) -> Result<Option<(Method, String, Option<Value>)>, String> {
    let spec = match cmd {
        "health" => (Method::GET, "/health".to_owned(), None),
        "capabilities" => (Method::GET, "/platform/capabilities".to_owned(), None),
        "me" => (Method::GET, "/discord/me".to_owned(), None),
        "guilds" => (Method::GET, "/discord/guilds".to_owned(), None),
        "dms" => (Method::GET, "/discord/dms".to_owned(), None),
        "online-friends" => (Method::GET, "/discord/online-friends".to_owned(), None),
        "events" => (Method::GET, "/discord/events?limit=25".to_owned(), None),
        "voice-states" => (Method::GET, "/discord/voice-states".to_owned(), None),
        "ai-providers" => (Method::GET, "/discord/ai-providers".to_owned(), None),
        "ai-tasks" => (Method::GET, "/discord/ai-tasks?limit=20".to_owned(), None),
        "channels" => {
            let gid =
                require_snowflake(rest.first(), "Usage: discord-mcp cli channels <guild_id>")?;
            (Method::GET, format!("/discord/guilds/{gid}/channels"), None)
        }
        "messages" => {
            let cid = require_snowflake(
                rest.first(),
                "Usage: discord-mcp cli messages <channel_id> [limit]",
            )?;
            let limit = match rest.get(1) {
                Some(raw) => raw
                    .parse::<u64>()
                    .map_err(|_| "limit must be a positive integer".to_owned())?
                    .clamp(1, 100),
                None => 15,
            };
            (
                Method::GET,
                format!("/discord/format-messages/{cid}?limit={limit}"),
                None,
            )
        }
        "send" => {
            let cid = require_snowflake(
                rest.first(),
                "Usage: discord-mcp cli send <channel_id> <message...>",
            )?;
            let content = rest[1..].join(" ");
            if content.is_empty() {
                return Err("Message content cannot be empty".into());
            }
            (
                Method::POST,
                format!("/discord/channels/{cid}/messages"),
                Some(json!({ "content": content })),
            )
        }
        "note" => {
            let mid = require_snowflake(
                rest.first(),
                "Usage: discord-mcp cli note <message_id> <text...>",
            )?;
            let text = rest[1..].join(" ");
            (
                Method::POST,
                "/discord/message-note".to_owned(),
                Some(json!({ "message_id": mid, "text": text })),
            )
        }
        "toast" => {
            let text = rest.join(" ");
            if text.trim().is_empty() {
                return Err("Usage: discord-mcp cli toast <text...>".into());
            }
            (
                Method::POST,
                "/discord/ui/toast".to_owned(),
                Some(json!({ "text": text })),
            )
        }
        "screenshot" => {
            let mode = rest.first().map(String::as_str).unwrap_or("fullscreen");
            if !matches!(mode, "fullscreen" | "activewindow" | "windowundercursor") {
                return Err(
                    "Invalid screenshot mode (expected fullscreen|activewindow|windowundercursor)"
                        .into(),
                );
            }
            (
                Method::POST,
                "/video/screenshot".to_owned(),
                Some(json!({ "mode": mode })),
            )
        }
        "audio-devices" => (Method::GET, "/audio/devices".to_owned(), None),
        "video-devices" => (Method::GET, "/video/devices".to_owned(), None),
        "scan" => {
            let query = rest
                .first()
                .ok_or("Usage: discord-mcp cli scan <query> [limit_per_guild]")?;
            let limit = match rest.get(1) {
                Some(raw) => raw
                    .parse::<u64>()
                    .map_err(|_| "limit_per_guild must be a positive integer".to_owned())?
                    .clamp(1, 25),
                None => 5,
            };
            (
                Method::POST,
                "/discord/scan-guilds".to_owned(),
                Some(json!({ "query": query, "limit_per_guild": limit })),
            )
        }
        _ => return Ok(None),
    };
    Ok(Some(spec))
}

async fn run_cli_with_target(
    args: &[String],
    base_url: &str,
    token: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    let rest = if args.len() > 1 { &args[1..] } else { &[] };

    let Some((method, path, body)) = build_command(cmd, rest)? else {
        println!("Usage: discord-mcp cli <command> [args]\n");
        println!("Commands:");
        println!("  health | capabilities | me | guilds | dms | online-friends");
        println!("  channels <guild_id> | messages <channel_id> [limit]");
        println!("  send <channel_id> <text...> | note <message_id> <text...> | toast <text...>");
        println!("  events | voice-states | ai-providers | ai-tasks | scan <query> [limit]");
        println!("  screenshot [fullscreen|activewindow|windowundercursor] | audio-devices | video-devices");
        return Ok(());
    };

    let resolved_token = token.map(str::to_owned).unwrap_or_else(ensure_token);
    let out = req(base_url, &resolved_token, method, &path, body).await?;
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::Request;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use axum::{Json, Router};
    use std::sync::Arc;

    #[tokio::test]
    async fn exercises_all_cli_subcommands_and_error_paths() {
        let seen = Arc::new(tokio::sync::Mutex::new(Vec::<(String, String)>::new()));
        let app = Router::new().fallback({
            let seen = Arc::clone(&seen);
            move |request: Request| {
                let seen = Arc::clone(&seen);
                async move {
                    let auth = request
                        .headers()
                        .get("authorization")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("");
                    if auth == "Bearer bad-json-token" {
                        return (StatusCode::OK, "not-valid-json").into_response();
                    }
                    if auth == "Bearer oversized-token" {
                        return (StatusCode::OK, vec![b'x'; MAX_HTTP_RESPONSE_BYTES + 16])
                            .into_response();
                    }
                    if auth != "Bearer cli-test-token" {
                        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "bad auth"})))
                            .into_response();
                    }
                    seen.lock()
                        .await
                        .push((request.method().to_string(), request.uri().to_string()));
                    Json(json!({"ok": true})).into_response()
                }
            }
        });
        let server = crate::platform::TestServer::spawn(app).await;

        let s = |items: &[&str]| items.iter().map(|v| (*v).to_owned()).collect::<Vec<_>>();
        for cmd in [
            s(&["health"]),
            s(&["capabilities"]),
            s(&["me"]),
            s(&["guilds"]),
            s(&["dms"]),
            s(&["online-friends"]),
            s(&["events"]),
            s(&["voice-states"]),
            s(&["ai-providers"]),
            s(&["ai-tasks"]),
            s(&["channels", "123456789012345678"]),
            s(&["messages", "123456789012345678"]),
            s(&["messages", "123456789012345678", "20"]),
            s(&["send", "123456789012345678", "hello", "world"]),
            s(&["note", "123456789012345678", "inline note"]),
            s(&["toast", "hi"]),
            s(&["screenshot", "activewindow"]),
            s(&["audio-devices"]),
            s(&["video-devices"]),
            s(&["scan", "release"]),
            s(&["scan", "release", "3"]),
            s(&["help"]),
        ] {
            run_cli_with_target(&cmd, &server.base_url, Some("cli-test-token"))
                .await
                .unwrap();
        }
        assert_eq!(seen.lock().await.len(), 21);

        // Missing or invalid args, invalid JSON, network failure, and HTTP error handling
        for bad_cmd in [
            s(&["channels"]),
            s(&["channels", "../bad"]),
            s(&["messages"]),
            s(&["messages", "123456789012345678", "not-a-number"]),
            s(&["send"]),
            s(&["send", "123456789012345678"]),
            s(&["note"]),
            s(&["toast"]),
            s(&["screenshot", "bogus"]),
            s(&["scan"]),
            s(&["scan", "release", "not-a-number"]),
        ] {
            assert!(
                run_cli_with_target(&bad_cmd, &server.base_url, Some("cli-test-token"))
                    .await
                    .is_err()
            );
        }
        assert!(
            run_cli_with_target(&s(&["health"]), &server.base_url, Some("wrong-token"))
                .await
                .is_err()
        );
        assert!(
            run_cli_with_target(&s(&["health"]), &server.base_url, Some("bad-json-token"))
                .await
                .is_err()
        );
        assert!(
            run_cli_with_target(&s(&["health"]), &server.base_url, Some("oversized-token"))
                .await
                .is_err()
        );
        // Immediate-close local TCP listener for deterministic fast transport error on all OSes
        let closed = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed_addr = closed.local_addr().unwrap();
        let accept_drop = tokio::spawn(async move {
            let _ = closed.accept().await;
        });
        assert!(run_cli_with_target(
            &s(&["health"]),
            &format!("http://{closed_addr}"),
            Some("cli-test-token")
        )
        .await
        .is_err());
        let _ = accept_drop.await;

        {
            let _env_lock = crate::platform::ENV_LOCK.lock().await;
            let mut guard = crate::platform::EnvGuard::new();
            let dir = std::env::temp_dir().join(format!(
                "discord-mcp-cli-test-{}",
                crate::platform::random_u64()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            guard.set("SUNBIRD_ORCA_CONFIG_DIR", &dir);
            guard.set("SUNBIRD_ORCA_BRIDGE", &server.base_url);
            guard.remove("ORCA_BRIDGE_TOKEN");
            // Help must not create bridge.token
            run_cli(&s(&["help"])).await.unwrap();
            assert!(!dir.join("bridge.token").exists());
            // Authenticated command resolves token via ensure_token()
            guard.set(
                "ORCA_BRIDGE_TOKEN",
                "cli-test-token-with-sufficient-length-32",
            );
            let _ = run_cli(&s(&["health"])).await;
            drop(guard);
            let _ = std::fs::remove_dir_all(&dir);
        }

        server.shutdown().await;
    }
}
