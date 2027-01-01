mod bridge_tools;
mod catalog;
mod dispatch;
mod protocol;
mod resources;
mod stdio;
mod toolsets;
mod validation;

pub use catalog::tool_definitions;
pub use protocol::handle_mcp_request_with_options;
pub use stdio::run_mcp_stdio_with_options;
pub use toolsets::parse_toolsets_csv;

pub(crate) use resources::read_resource_with_timeout;
pub(crate) use validation::is_valid_jsonrpc_id;

#[cfg(test)]
use protocol::{
    handle_completion, handle_logging_set_level, handle_mcp_request, negotiated_protocol_version,
};

#[cfg(test)]
use bridge_tools::{bridge_call, bridge_tool_request, check_bridge_response, unwrap_discord};
#[cfg(test)]
use dispatch::run_tool;
#[cfg(test)]
use resources::{
    prompt_definitions, prompt_messages, resource_definitions, resource_template_definitions,
};
#[cfg(test)]
use stdio::{read_bounded_line, run_mcp_stdio_io, run_mcp_stdio_with_updates};
#[cfg(test)]
use validation::{
    channel_history_path, copy_sticker_ids, guild_search_path, validate_tool_arguments,
};

pub(super) const MAX_STDIO_LINE_BYTES: usize = 2 * 1024 * 1024;
pub(super) const MCP_INSTRUCTIONS: &str = "All tools operate through the authenticated local Discord Phoenix + Sunbird bridge (127.0.0.1:7842) without extracting user tokens. Filter exposed tools with MCP_TOOLSETS=all|core|messages|guilds|moderation|threads|voice|social|ai|media|phoenix_ui|webhooks|expressions and MCP_COMPACT_SCHEMAS=1.";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct McpOptions {
    pub toolsets: Option<String>,
    pub compact_schemas: bool,
}

#[cfg(test)]
mod tests;
