
mod composer;
mod directives;
mod discord_syntax;
mod markdown;
mod matching;
mod media;
mod security;

pub use composer::{
    apply_autocomplete_pick, compose_with_attached_mentions,
    extract_active_trigger, strip_trigger_from_input, TriggerKind,
};
pub use directives::{
    is_safe_ai_query_path, is_safe_discord_api_path, is_safe_discord_write_path,
    is_safe_readonly_sql, parse_assistant_directives, parse_discord_queries,
    DiscordQuery, ProposedAction,
};
pub use discord_syntax::{
    collect_mention_ids, resolve_discord_syntax,
    resolve_discord_syntax_for_markup, unwrap_backticked_discord_tokens, DiscordMarkupEntities,
};
pub use markdown::{
    format_compact_ascii_table, is_table_separator_line, parse_markdown_table,
    sanitize_report_text, split_report_sections, strip_inline_markdown,
};
pub use matching::{conversation_starts, discord_avatar_url, fuzzy_match_score};
pub use media::{
    canonical_media_key, expand_media_tokens, extract_links, extract_media_tokens, friendly_link_label, is_discord_media_url, is_gif_url,
    media_preview_spec, strip_gif_urls, url_path_ext, MediaItem,
};
pub use security::{
    encode_base64, is_channel_blocked, is_loopback_url, is_safe_http_url, is_safe_jump_url,
    is_safe_theme_filename, path_hits_blocked_channel, truncate_utf8, url_encode,
};

#[cfg(test)]
mod tests;
