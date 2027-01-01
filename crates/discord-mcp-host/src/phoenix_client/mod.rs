//! Extended Phoenix (unofficial Discord client) MCP tools:
//! - 57 native Sunbird client RPC actions within `[http, discord_read, discord_write, gateway]`
//!   grants (voice, Go Live, themes, CSS, fonts, font face/import, image lens, custom DM list
//!   layout, tweaks, sounds/imported sounds, composer, clipboard, notifications, interactive
//!   choose/dialog UI, local user settings decode, gestures, multi-account, mark-read, game
//!   activity, account switches, message store, intl strings, client restart).
//! - 167 Phoenix REST parity and user-only Discord client operations (full guild, channel,
//!   permission, thread, role, moderation, AutoMod, scheduled event, stage, template, webhook,
//!   soundboard, and sticker parity, plus user profiles, friend nicknames, mutual friends,
//!   settings proto, bulk ack, saved message bookmarks, notification center, poll voting,
//!   event RSVP, Group DM creation, voice channel status, invite accept, command discovery,
//!   member verification, and external connection updates).

mod dispatch;
mod schemas;
mod validation;

pub use dispatch::dispatch;
pub use schemas::definitions;

use reqwest::Method;
use serde_json::Value;

pub const ALLOWED_CLIENT_ACTIONS: &[&str] = &[
    "HOST_INFO",
    "NOTIFY",
    "COPY",
    "OPEN_URL",
    "OPEN_IMAGE",
    "INSERT_COMPOSER",
    "MARK_READ",
    "GAME_ACTIVITY",
    "SET_ACCOUNT_SWITCH",
    "VOICE_ACTION",
    "SIGNED_IN_ACCOUNTS",
    "SHARE_SOURCES",
    "LAST_SHARE",
    "SHARE_SCREEN",
    "STOP_STREAM",
    "RECORD_VOICE_MESSAGE",
    "START_GESTURE",
    "THEMES",
    "APPLY_THEME",
    "THEME_CSS",
    "CLEAR_THEME",
    "FONTS",
    "SET_FONTS",
    "TWEAK_TAKE",
    "TWEAK_CLEAR",
    "FIND_MESSAGE",
    "CLEAR_MESSAGE_NOTE",
    "SOUNDS_LIST",
    "SOUND_SILENCE",
    "SOUND_CLEAR",
    "TWEAK_HIDE",
    "OPEN_THEMES_FOLDER",
    "SET_TIMESTAMPS",
    "DRAWN_MESSAGE",
    "CACHE_HELD_MESSAGES",
    "KEYS_HELD",
    "NOTIFY_PICTURE",
    "SET_VOICE_STATUS",
    "SET_COMPLETIONS",
    "FOLD_MESSAGES",
    "SET_FOLDER_ICON",
    "CLEAR_FOLDER_ICONS",
    "DISCORD_TEXTS",
    "REQUEST_AS",
    "IMPORT_FONT",
    "SET_FACE",
    "RESTART_DISCORD",
    "CURSOR_SCREEN",
    "SOUND_USE_IMPORTED",
    "SOUND_IMPORT_FILE",
    "SET_IMAGE_LENS",
    "CLEAR_IMAGE_LENS",
    "SET_DM_LIST",
    "CLEAR_DM_LIST",
    "CHOOSE",
    "SHOW_DIALOG",
    "USER_SETTINGS_LOCAL",
];

pub fn is_allowed_client_action(action: &str) -> bool {
    ALLOWED_CLIENT_ACTIONS.contains(&action)
}

pub enum PhoenixDispatch {
    ClientAction {
        action: &'static str,
        body: Value,
    },
    Rest {
        method: Method,
        path: String,
        body: Option<Value>,
    },
}

#[cfg(test)]
mod tests;
