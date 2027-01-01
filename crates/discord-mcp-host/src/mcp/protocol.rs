use std::time::Duration;

use serde_json::{json, Value};

use crate::platform::{ensure_token, shared_local_http_client, BRIDGE_VERSION};

use super::catalog::{tool_definitions, tool_definitions_compact, tool_json};
use super::dispatch::run_tool;
use super::resources::{
    prompt_definitions, prompt_messages, read_resource_typed, resource_definitions,
    resource_template_definitions, ResourceReadError,
};
use super::toolsets::{
    active_toolsets_from_env, compact_schemas_enabled, parse_toolsets_csv, tool_matches_toolset,
};
use super::validation::{is_valid_jsonrpc_id, validate_tool_arguments};
use super::{McpOptions, MCP_INSTRUCTIONS};

pub(super) fn handle_logging_set_level(params: &Value) -> Result<Value, String> {
    let level = params.get("level").and_then(Value::as_str).unwrap_or("");
    if matches!(
        level,
        "debug" | "info" | "notice" | "warning" | "error" | "critical" | "alert" | "emergency"
    ) {
        Ok(json!({}))
    } else {
        Err(format!("Unsupported logging level: {level}"))
    }
}

pub(super) fn handle_completion(params: &Value) -> Result<Value, String> {
    let reference = params
        .get("ref")
        .and_then(Value::as_object)
        .ok_or("ref is required")?;
    let ref_type = reference
        .get("type")
        .and_then(Value::as_str)
        .ok_or("ref.type is required")?;
    let argument = params
        .get("argument")
        .and_then(Value::as_object)
        .ok_or("argument is required")?;
    let arg_name = argument
        .get("name")
        .and_then(Value::as_str)
        .ok_or("argument.name is required")?;
    let prefix = argument
        .get("value")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();

    if ref_type == "ref/resource" {
        let uri = reference.get("uri").and_then(Value::as_str).unwrap_or("");
        if !matches!(
            uri,
            "discord://channels/{channel_id}/messages?limit={limit}"
                | "discord://current-place"
                | "discord://health"
                | "discord://phoenix/events"
        ) {
            return Err(format!("Unknown resource ref URI: {uri}"));
        }
    }

    let candidates: &[&str] = match (
        ref_type,
        reference.get("name").and_then(Value::as_str),
        arg_name,
    ) {
        ("ref/prompt", Some("channel_digest"), "language")
        | ("ref/prompt", Some("message_analysis"), "language") => &[
            "English",
            "Spanish",
            "Portuguese",
            "French",
            "German",
            "Italian",
            "Japanese",
            "Korean",
        ],
        ("ref/prompt", Some("channel_digest"), "focus") => {
            &["decisions", "action items", "links", "questions", "summary"]
        }
        ("ref/prompt", Some("channel_digest"), "limit") => &["25", "50", "100"],
        ("ref/prompt", Some("message_analysis"), "instruction") => {
            &["translate", "summarize", "explain", "extract action items"]
        }
        ("ref/resource", _, "limit") => &["15", "25", "50", "100"],
        ("ref/prompt", Some(other), _)
            if !matches!(other, "channel_digest" | "message_analysis") =>
        {
            return Err(format!("Unknown prompt: {other}"));
        }
        ("ref/resource", _, _) => &[],
        ("ref/prompt", _, _) => &[],
        _ => return Err(format!("Unsupported completion ref type: {ref_type}")),
    };

    let values: Vec<&str> = candidates
        .iter()
        .copied()
        .filter(|candidate| candidate.to_ascii_lowercase().starts_with(&prefix))
        .collect();
    let total = values.len();
    Ok(json!({
        "completion": {
            "values": values,
            "total": total,
            "hasMore": false
        }
    }))
}

fn parse_tools_cursor(params: &Value) -> Result<usize, String> {
    match params.get("cursor") {
        None | Some(Value::Null) => Ok(0usize),
        Some(value) => {
            let cursor = value
                .as_str()
                .ok_or_else(|| "Invalid tools/list cursor".to_owned())?;
            if cursor.is_empty() {
                Ok(0usize)
            } else {
                cursor
                    .parse::<usize>()
                    .map_err(|_| "Invalid tools/list cursor".to_owned())
            }
        }
    }
}

fn page_size_from_env() -> Option<usize> {
    std::env::var("MCP_TOOLS_PAGE_SIZE")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|&n| n > 0)
}

fn effective_toolsets(options: Option<&McpOptions>) -> Vec<String> {
    if let Some(ts) = options.and_then(|o| o.toolsets.as_deref()) {
        return parse_toolsets_csv(ts).unwrap_or_default();
    }
    active_toolsets_from_env()
}

fn effective_compact(options: Option<&McpOptions>) -> bool {
    options.is_some_and(|o| o.compact_schemas) || compact_schemas_enabled()
}

pub(super) fn try_format_tools_list_stdio(
    id: &Value,
    params: &Value,
    options: Option<&McpOptions>,
) -> Option<String> {
    let offset = parse_tools_cursor(params).ok()?;
    let page_size = page_size_from_env();
    let toolsets = effective_toolsets(options);
    let filter_toolsets = !toolsets.is_empty() && !toolsets.iter().any(|t| t == "all");
    let compact = effective_compact(options);
    let base_vals = tool_definitions();
    let base_json = tool_json(compact);
    let indices: Vec<usize> = if filter_toolsets {
        base_vals
            .iter()
            .enumerate()
            .filter_map(|(idx, tool)| {
                let name = tool["name"].as_str().unwrap_or("");
                toolsets
                    .iter()
                    .any(|ts| tool_matches_toolset(name, ts))
                    .then_some(idx)
            })
            .collect()
    } else {
        Vec::new()
    };
    let total = if filter_toolsets {
        indices.len()
    } else {
        base_json.len()
    };
    if offset > total {
        return None;
    }
    let end = match page_size {
        Some(size) => offset.saturating_add(size).min(total),
        None => total,
    };
    let id_json = serde_json::to_string(id).ok()?;
    let count = end.saturating_sub(offset);
    let mut out = String::with_capacity(count * 384 + 128);
    out.push_str("{\"id\":");
    out.push_str(&id_json);
    out.push_str(",\"jsonrpc\":\"2.0\",\"result\":{");
    if page_size.is_some() && end < total {
        out.push_str("\"nextCursor\":\"");
        out.push_str(&end.to_string());
        out.push_str("\",");
    }
    out.push_str("\"tools\":[");
    if filter_toolsets {
        for (pos, &idx) in indices[offset..end].iter().enumerate() {
            if pos > 0 {
                out.push(',');
            }
            out.push_str(&base_json[idx]);
        }
    } else {
        for (pos, item) in base_json[offset..end].iter().enumerate() {
            if pos > 0 {
                out.push(',');
            }
            out.push_str(item);
        }
    }
    out.push_str("]}}\n");
    Some(out)
}

pub(super) fn paginate_tools(
    params: &Value,
    options: Option<&McpOptions>,
) -> Result<Value, String> {
    let page_size = page_size_from_env();
    let offset = parse_tools_cursor(params)?;
    let toolsets = effective_toolsets(options);
    let filter_toolsets = !toolsets.is_empty() && !toolsets.iter().any(|t| t == "all");
    let compact = effective_compact(options);
    let base = if compact {
        tool_definitions_compact()
    } else {
        tool_definitions()
    };
    let filtered: Vec<&Value> = base
        .iter()
        .filter(|tool| {
            if !filter_toolsets {
                return true;
            }
            let name = tool["name"].as_str().unwrap_or("");
            toolsets.iter().any(|ts| tool_matches_toolset(name, ts))
        })
        .collect();
    let total = filtered.len();
    if offset > total {
        return Err("tools/list cursor out of range".into());
    }
    let end = match page_size {
        Some(size) => offset.saturating_add(size).min(total),
        None => total,
    };
    let tools_val = Value::Array(filtered[offset..end].iter().map(|v| (*v).clone()).collect());
    if page_size.is_some() && end < total {
        return Ok(json!({ "tools": tools_val, "nextCursor": end.to_string() }));
    }
    Ok(json!({ "tools": tools_val }))
}

#[cfg(test)]
pub async fn handle_mcp_request(req: Value) -> Value {
    handle_mcp_request_with_options(req, None).await
}

fn server_capabilities() -> Value {
    json!({
        "tools": { "listChanged": false },
        "resources": { "subscribe": true, "listChanged": false },
        "prompts": { "listChanged": false },
        "logging": {},
        "completions": {}
    })
}

pub async fn handle_mcp_request_with_options(
    mut req: Value,
    options: Option<&McpOptions>,
) -> Value {
    let Some(obj) = req.as_object_mut() else {
        return json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"Invalid request"}});
    };
    let is_v2 = obj.get("jsonrpc").and_then(Value::as_str) == Some("2.0");
    let id = obj.remove("id").unwrap_or(Value::Null);
    let method = obj
        .remove("method")
        .and_then(|v| match v {
            Value::String(s) => Some(s),
            _ => None,
        })
        .unwrap_or_default();
    if !is_v2 || method.is_empty() || !is_valid_jsonrpc_id(&id) {
        return json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"Invalid request"}});
    }
    let params = obj.remove("params").unwrap_or_else(|| json!({}));
    match method.as_str() {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": negotiated_protocol_version(&params),
                "capabilities": server_capabilities(),
                "serverInfo": { "name": "discord-mcp", "version": BRIDGE_VERSION },
                "instructions": MCP_INSTRUCTIONS,
            }
        }),
        "server/discover" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "supportedVersions": ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"],
                "capabilities": server_capabilities(),
                "serverInfo": { "name": "discord-mcp", "version": BRIDGE_VERSION },
                "instructions": MCP_INSTRUCTIONS
            }
        }),
        "ping" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        }),
        "logging/setLevel" => match handle_logging_set_level(&params) {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(message) => {
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32602, "message": message } })
            }
        },
        "completion/complete" => match handle_completion(&params) {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(message) => {
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32602, "message": message } })
            }
        },
        "tools/list" => match paginate_tools(&params, options) {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(message) => {
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32602, "message": message } })
            }
        },
        "resources/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": { "resources": resource_definitions() }
        }),
        "resources/templates/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": { "resourceTemplates": resource_template_definitions() }
        }),
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
            let client = shared_local_http_client();
            let token = ensure_token();
            match read_resource_typed(client, &token, uri, Duration::from_secs(60)).await {
                Ok(res) => json!({
                    "jsonrpc": "2.0", "id": id,
                    "result": { "contents": [{ "uri": uri, "mimeType": "application/json", "text": serde_json::to_string_pretty(&res).unwrap_or_default() }] }
                }),
                Err(ResourceReadError::NotFound(e)) => {
                    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32002, "message": e } })
                }
                Err(ResourceReadError::Upstream(e)) => {
                    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32603, "message": e } })
                }
            }
        }
        "prompts/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": { "prompts": prompt_definitions() }
        }),
        "prompts/get" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match prompt_messages(name, &args) {
                Ok((description, messages)) => {
                    json!({ "jsonrpc": "2.0", "id": id, "result": { "description": description, "messages": messages } })
                }
                Err(e) => {
                    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32602, "message": e } })
                }
            }
        }
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match validate_tool_arguments(name, &args) {
                Err(e) => json!({
                    "jsonrpc": "2.0", "id": id,
                    "result": { "content": [{ "type": "text", "text": format!("Invalid arguments: {e}") }], "isError": true }
                }),
                Ok(()) => {
                    let client = shared_local_http_client();
                    let token = ensure_token();
                    match run_tool(client, &token, name, &args).await {
                        Ok(res) => json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "content": [{ "type": "text", "text": serde_json::to_string_pretty(&res).unwrap_or_default() }]
                            }
                        }),
                        Err(e) => json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "content": [{ "type": "text", "text": format!("Error: {e}") }],
                                "isError": true
                            }
                        }),
                    }
                }
            }
        }
        _ => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("Method not found: {method}") }
        }),
    }
}

pub(super) fn negotiated_protocol_version(params: &Value) -> &'static str {
    match params.get("protocolVersion").and_then(Value::as_str) {
        Some("2025-11-25") => "2025-11-25",
        Some("2025-06-18") => "2025-06-18",
        Some("2025-03-26") => "2025-03-26",
        Some("2024-11-05") => "2024-11-05",
        _ => "2025-11-25",
    }
}
