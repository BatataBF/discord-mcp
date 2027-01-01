use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use serde_json::{json, Value};

use super::protocol::{handle_mcp_request_with_options, try_format_tools_list_stdio};
use super::validation::is_valid_jsonrpc_id;
use super::{McpOptions, MAX_STDIO_LINE_BYTES};

pub async fn run_mcp_stdio_with_options(
    options: McpOptions,
) -> Result<(), Box<dyn std::error::Error>> {
    let stdin = tokio::io::stdin();
    let mut stdout = tokio::io::stdout();
    let mut reader = BufReader::new(stdin);
    let monitor = crate::resource_subscriptions::monitor();
    run_mcp_stdio_io(&mut reader, &mut stdout, monitor, options).await
}

#[cfg(test)]
pub(super) async fn read_bounded_line(
    reader: &mut (dyn tokio::io::AsyncBufRead + Unpin + Send),
    max_bytes: usize,
) -> std::io::Result<Option<Result<String, ()>>> {
    read_bounded_line_inner(reader, max_bytes).await
}

async fn read_bounded_line_inner(
    reader: &mut (dyn tokio::io::AsyncBufRead + Unpin + Send),
    max_bytes: usize,
) -> std::io::Result<Option<Result<String, ()>>> {
    let mut buf = Vec::new();
    let mut overflow = false;
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            if buf.is_empty() && !overflow {
                return Ok(None);
            }
            break;
        }
        let newline_pos = available.iter().position(|&b| b == b'\n');
        let consume = match newline_pos {
            Some(pos) => pos + 1,
            None => available.len(),
        };
        if !overflow {
            if buf.len() + consume > max_bytes {
                overflow = true;
                buf.clear();
            } else {
                buf.extend_from_slice(&available[..consume]);
            }
        }
        reader.consume(consume);
        if newline_pos.is_some() {
            break;
        }
    }
    if overflow {
        return Ok(Some(Err(())));
    }
    if buf.ends_with(b"\n") {
        buf.pop();
        if buf.ends_with(b"\r") {
            buf.pop();
        }
    }
    match String::from_utf8(buf) {
        Ok(line) => Ok(Some(Ok(line))),
        Err(_) => Ok(Some(Err(()))),
    }
}

pub(super) async fn run_mcp_stdio_io(
    reader: &mut (dyn tokio::io::AsyncBufRead + Unpin + Send),
    stdout: &mut (dyn tokio::io::AsyncWrite + Unpin + Send),
    monitor: Arc<crate::resource_subscriptions::Monitor>,
    options: impl Into<McpOptions>,
) -> Result<(), Box<dyn std::error::Error>> {
    let options = options.into();
    let updates = monitor.subscribe();
    let subscriptions =
        crate::resource_subscriptions::Subscriptions::with_monitor(Arc::clone(&monitor));
    let res = run_mcp_stdio_with_updates(reader, stdout, subscriptions, updates, options).await;
    drop(monitor);
    res
}

pub(super) async fn run_mcp_stdio_with_updates(
    reader: &mut (dyn tokio::io::AsyncBufRead + Unpin + Send),
    stdout: &mut (dyn tokio::io::AsyncWrite + Unpin + Send),
    subscriptions: crate::resource_subscriptions::Subscriptions,
    mut updates: tokio::sync::broadcast::Receiver<&'static str>,
    options: impl Into<McpOptions>,
) -> Result<(), Box<dyn std::error::Error>> {
    let options = options.into();
    let mut updates_closed = false;
    loop {
        let response = tokio::select! {
            biased;
            update = updates.recv(), if !updates_closed => {
                match update {
                    Ok(uri) => {
                        if !subscriptions.contains(uri).await { continue; }
                        crate::resource_subscriptions::notification(uri)
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        for uri in subscriptions.subscribed_uris().await {
                            let notif = crate::resource_subscriptions::notification(uri);
                            stdout.write_all(format!("{notif}\n").as_bytes()).await?;
                        }
                        stdout.flush().await?;
                        continue;
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        updates_closed = true;
                        continue;
                    }
                }
            }
            line = read_bounded_line_inner(reader, MAX_STDIO_LINE_BYTES) => {
                let Some(line_res) = line? else { break };
                let Ok(line) = line_res else {
                    let err = json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"Request exceeds maximum size or is not valid UTF-8"}});
                    stdout.write_all(format!("{err}\n").as_bytes()).await?;
                    stdout.flush().await?;
                    continue;
                };
                if line.trim().is_empty() { continue; }
                match serde_json::from_str::<Value>(&line) {
                    Ok(request) if request["jsonrpc"] == "2.0" && request.get("id").is_none() && request["method"].is_string() => continue,
                    Ok(request) => {
                        let valid_envelope = request["jsonrpc"] == "2.0"
                            && request["method"].as_str().is_some_and(|m| !m.is_empty())
                            && request.get("id").is_some_and(is_valid_jsonrpc_id);
                        if valid_envelope {
                            if request["method"].as_str() == Some("tools/list") {
                                let params = request.get("params").unwrap_or(&Value::Null);
                                if let Some(raw_json) = try_format_tools_list_stdio(&request["id"], params, Some(&options)) {
                                    stdout.write_all(raw_json.as_bytes()).await?;
                                    stdout.flush().await?;
                                    continue;
                                }
                            }
                            if let Some(response) = crate::resource_subscriptions::dispatch(&request, &subscriptions).await {
                                response
                            } else {
                                handle_mcp_request_with_options(request, Some(&options)).await
                            }
                        } else {
                            json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"Invalid request"}})
                        }
                    }
                    Err(_) => json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}),
                }
            }
        };
        stdout.write_all(format!("{response}\n").as_bytes()).await?;
        stdout.flush().await?;
    }
    Ok(())
}
