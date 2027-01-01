use std::cell::RefCell;

use crate::sunbird::plugin::{
   http, settings, storage,
};
use crate::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RuntimeCapabilities {
   pub(crate) docked_sidebar:         bool,
   pub(crate) flex_scroll:            bool,
   pub(crate) enter_submit:           bool,
   pub(crate) clickable_markup_links: bool,
   pub(crate) discord_uri_handoff:    bool,
   pub(crate) clickable_images:       bool,
}

thread_local! {
   static RUNTIME_CAPS: RefCell<RuntimeCapabilities> = RefCell::new(RuntimeCapabilities::default());
   static RUNTIME_CAPS_PROBED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
   pub(crate) static HOVER_VISIBILITY_CACHE: RefCell<Option<(bool, bool, bool)>> = const { RefCell::new(None) };
}

pub(crate) fn runtime_caps() -> RuntimeCapabilities {
   RUNTIME_CAPS.with_borrow(|c| *c)
}

pub(crate) async fn sync_runtime_capabilities() {
   if RUNTIME_CAPS_PROBED.with(std::cell::Cell::get) {
      return;
   }
   let Ok(body) = bridge_request(http::Method::Get, "/health", None).await else {
      return;
   };
   let Ok(val) = serde_json::from_str::<serde_json::Value>(&body) else {
      return;
   };
   let caps_obj = val
      .get("sunbirdRuntime")
      .and_then(|r| r.get("capabilities"));
   let next = match caps_obj {
      Some(c) => RuntimeCapabilities {
         docked_sidebar:         c.get("dockedSidebar").and_then(|v| v.as_bool()).unwrap_or(false),
         flex_scroll:            c.get("flexScroll").and_then(|v| v.as_bool()).unwrap_or(false),
         enter_submit:           c.get("enterSubmit").and_then(|v| v.as_bool()).unwrap_or(false),
         clickable_markup_links: c.get("clickableMarkupLinks").and_then(|v| v.as_bool()).unwrap_or(false),
         discord_uri_handoff:    c.get("discordUriHandoff").and_then(|v| v.as_bool()).unwrap_or(false),
         clickable_images:       c.get("clickableImages").and_then(|v| v.as_bool()).unwrap_or(false),
      },
      None => RuntimeCapabilities::default(),
   };
   RUNTIME_CAPS_PROBED.with(|p| p.set(true));
   let changed = RUNTIME_CAPS.with_borrow_mut(|slot| {
      if *slot != next {
         *slot = next;
         true
      } else {
         false
      }
   });
   if changed {
      workspace::on_runtime_capabilities_changed();
   }
}

pub(crate) const PLUGIN_VERSION: &str = "1.1.0";
pub(crate) const MAX_EVENT_JSON_BYTES: usize = 65_536;

pub(crate) const AI_PROVIDER_OPTIONS: &[(&str, &str)] = &[
   ("auto", "Auto (first installed)"),
   ("antigravity", "Antigravity [CLI]"),
   ("antigravity-desktop", "Antigravity [Desktop]"),
   ("codex", "OpenAI Codex [CLI]"),
   ("codex-desktop", "OpenAI Codex [Desktop]"),
   ("claude", "Claude Code [CLI]"),
   ("claude-desktop", "Claude [Desktop]"),
   ("opencode", "OpenCode [CLI]"),
   ("opencode-desktop", "OpenCode [Desktop]"),
   ("gemini", "Gemini [CLI]"),
   ("ollama", "Ollama [CLI]"),
   ("ollama-desktop", "Ollama [Desktop]"),
   ("orca", "Orca [CLI]"),
   ("orca-desktop", "Orca [Desktop]"),
   ("t3", "T3 Code [CLI]"),
   ("t3-desktop", "T3 Code [Desktop]"),
   ("cursor-cli", "Cursor Agent [CLI]"),
   ("cursor", "Cursor [Desktop]"),
   ("kiro", "Kiro [CLI]"),
   ("kiro-desktop", "Kiro [Desktop]"),
   ("windsurf", "Windsurf [Desktop]"),
   ("vscode", "VS Code [Desktop]"),
   ("custom", "Custom executable / .exe / script"),
];

pub(crate) const EXEC_MODE_OPTIONS: &[(&str, &str)] = &[
   ("auto", "Auto"),
   ("cli", "CLI (prompt as argument)"),
   ("stdin", "Stdin (prompt on stdin)"),
   ("desktop", "Desktop app (launch detached)"),
];

pub(crate) struct Options {
   pub(crate) bridge_url:              String,
   pub(crate) bridge_token:            String,
   pub(crate) ai_provider:             String,
   pub(crate) ai_model:                String,
   pub(crate) ai_custom_bin:           String,
   pub(crate) ai_custom_args:          String,
   pub(crate) ai_exec_mode:            String,
   pub(crate) target_language:         String,
   pub(crate) show_hover_translate:    bool,
   pub(crate) show_hover_summarize:    bool,
   pub(crate) show_hover_ask_ai:       bool,
   pub(crate) forward_events:          bool,
   pub(crate) digest_limit:            usize,
   pub(crate) chat_context_depth:      usize,
   pub(crate) blocked_digest_channels: String,
}

impl Options {
   fn get_text(key: &str, default: &str) -> String {
      match settings::get(key) {
         settings::Value::Text(s) => s,
         _ => default.to_owned(),
      }
   }

   fn get_switch(key: &str, default: bool) -> bool {
      match settings::get(key) {
         settings::Value::Switch(b) => b,
         _ => default,
      }
   }

   fn get_stored_str(key: &str, fallback: &str) -> String {
      storage::get(key)
         .and_then(|raw| serde_json::from_str::<String>(&raw).ok().or(Some(raw)))
         .unwrap_or_else(|| fallback.to_owned())
   }

   pub(crate) fn load() -> Self {
      let target = Self::get_text("target_language", DEFAULT_LANG_CODE);
      let valid_target = if find_by_code(&target).is_some() {
         target
      } else {
         DEFAULT_LANG_CODE.to_owned()
      };
      let ai_custom_bin = Self::get_stored_str("ai_custom_bin", &Self::get_text("ai_custom_bin", ""));
      let ai_custom_args = Self::get_stored_str("ai_custom_args", &Self::get_text("ai_custom_args", ""));
      let ai_exec_mode = Self::get_stored_str("ai_exec_mode", &Self::get_text("ai_exec_mode", "auto"));
      let settings_url = Self::get_text("bridge_url", "");
      let bridge_url = if !settings_url.trim().is_empty() {
         settings_url.trim().to_owned()
      } else {
         let stored = Self::get_stored_str("bridge_url", "http://127.0.0.1:7842");
         if stored.trim().is_empty() {
            "http://127.0.0.1:7842".to_owned()
         } else {
            stored.trim().to_owned()
         }
      };
      let settings_token = Self::get_text("bridge_token", "");
      let bridge_token = if !settings_token.trim().is_empty() {
         settings_token.trim().to_owned()
      } else {
         Self::get_stored_str("bridge_token", "").trim().to_owned()
      };
      let digest_limit = Self::get_text("digest_limit", "100")
         .parse::<usize>()
         .ok()
         .filter(|n| matches!(n, 25 | 50 | 100))
         .unwrap_or(100);
      let chat_context_depth = Self::get_text("chat_context_depth", "35")
         .parse::<usize>()
         .ok()
         .filter(|n| matches!(n, 15 | 35 | 50 | 100))
         .unwrap_or(35);

      Self {
         bridge_url,
         bridge_token,
         ai_provider:             Self::get_text("ai_provider", "auto"),
         ai_model:                Self::get_text("ai_model", ""),
         ai_custom_bin,
         ai_custom_args,
         ai_exec_mode,
         target_language:         valid_target,
         show_hover_translate:    Self::get_switch("show_hover_translate", true),
         show_hover_summarize:    Self::get_switch("show_hover_summarize", true),
         show_hover_ask_ai:       Self::get_switch("show_hover_ask_ai", true),
         forward_events:          Self::get_switch("forward_events", true),
         digest_limit,
         chat_context_depth,
         blocked_digest_channels: Self::get_text("blocked_digest_channels", ""),
      }
   }
}

pub(crate) fn active_language() -> &'static Language {
   let code = load_plugin_ui_lang();
   resolve_language(&code, DEFAULT_LANG_CODE)
}

pub(crate) fn active_translate_language() -> &'static Language {
   let code = load_translate_target_lang();
   resolve_language(&code, DEFAULT_TRANSLATE_LANG_CODE)
}

pub(crate) fn t() -> &'static i18n::UiStrings {
   i18n::strings(active_language().code)
}

pub(crate) fn dt() -> &'static i18n::DigestStrings {
   i18n::digest_strings(active_language().code)
}

pub(crate) fn ct() -> &'static i18n::ChatStrings {
   i18n::chat_strings(active_language().code)
}

pub(crate) fn wt() -> &'static i18n::WorkspaceStrings {
   i18n::workspace_strings(active_language().code)
}


pub(crate) fn migrate_legacy_connection_settings() {
   if Options::get_text("bridge_token", "").trim().is_empty() {
      let legacy = Options::get_stored_str("bridge_token", "");
      if !legacy.trim().is_empty() {
         let _ = settings::set("bridge_token", &settings::Value::Text(legacy.trim().to_owned()));
      }
   }
   let current_url = Options::get_text("bridge_url", "");
   if current_url.trim().is_empty() {
      let legacy_url = Options::get_stored_str("bridge_url", "");
      if !legacy_url.trim().is_empty() && is_loopback_url(legacy_url.trim()) {
         let _ = settings::set("bridge_url", &settings::Value::Text(legacy_url.trim().to_owned()));
      }
   }
}

pub(crate) fn load_plugin_ui_lang() -> String {
   if let Some(code) = storage::get("plugin_ui_lang")
      .and_then(|raw| serde_json::from_str::<String>(&raw).ok().or(Some(raw)))
      .map(|s| s.trim().to_owned())
      .filter(|c| find_by_code(c).is_some())
   {
      return code;
   }
   DEFAULT_LANG_CODE.to_owned()
}

pub(crate) fn save_plugin_ui_lang(code: &str) {
   if let Ok(json) = serde_json::to_string(code) {
      let _ = storage::set("plugin_ui_lang", &json);
   }
}

pub(crate) fn load_translate_target_lang() -> String {
   for key in ["translate_target_lang", "last_target_lang"] {
      if let Some(code) = storage::get(key)
         .and_then(|raw| serde_json::from_str::<String>(&raw).ok().or(Some(raw)))
         .map(|s| s.trim().to_owned())
         .filter(|c| find_by_code(c).is_some())
      {
         return code;
      }
   }
   let from_settings = Options::load().target_language;
   if from_settings != DEFAULT_LANG_CODE && find_by_code(&from_settings).is_some() {
      return from_settings;
   }
   DEFAULT_TRANSLATE_LANG_CODE.to_owned()
}

pub(crate) fn save_translate_target_lang(code: &str) {
   if let Ok(json) = serde_json::to_string(code) {
      let _ = storage::set("translate_target_lang", &json);
   }
}

