use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::SystemTime;

use serde::Serialize;

use super::home_dir;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SunbirdRuntimeCapabilities {
    pub docked_sidebar: bool,
    pub flex_scroll: bool,
    pub enter_submit: bool,
    pub set_input_revision_sync: bool,
    pub mouse_occlusion: bool,
    pub clickable_markup_links: bool,
    pub discord_uri_handoff: bool,
    pub clickable_images: bool,
    pub composer_theme_sync: bool,
}

impl SunbirdRuntimeCapabilities {
    pub const fn official() -> Self {
        Self {
            docked_sidebar: false,
            flex_scroll: false,
            enter_submit: false,
            set_input_revision_sync: false,
            mouse_occlusion: false,
            clickable_markup_links: false,
            discord_uri_handoff: false,
            clickable_images: false,
            composer_theme_sync: false,
        }
    }

    pub const fn enhanced() -> Self {
        Self {
            docked_sidebar: true,
            flex_scroll: true,
            enter_submit: true,
            set_input_revision_sync: true,
            mouse_occlusion: true,
            clickable_markup_links: true,
            discord_uri_handoff: true,
            clickable_images: true,
            composer_theme_sync: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SunbirdRuntimeInfo {
    pub variant: &'static str,
    pub path: Option<String>,
    pub capabilities: SunbirdRuntimeCapabilities,
}

fn sunbird_loader_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(explicit) = env::var("SUNBIRD_HOST_LIB") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            out.push(PathBuf::from(trimmed));
        }
    }
    #[cfg(target_os = "linux")]
    {
        out.push(home_dir().join(".local/share/sunbird/libphoenix.so"));
    }
    #[cfg(windows)]
    {
        let local_app_data = env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join("AppData").join("Local"));
        out.push(local_app_data.join("Sunbird").join("phoenix.dll"));
    }
    #[cfg(target_os = "macos")]
    {
        out.push(home_dir().join("Library/Application Support/Sunbird/libphoenix.dylib"));
    }
    out
}

pub fn probe_sunbird_loader_bytes(bytes: &[u8]) -> SunbirdRuntimeCapabilities {
    const MARKER: &[u8] = b"gpui::hitbox_behavior";
    if bytes.windows(MARKER.len()).any(|window| window == MARKER) {
        SunbirdRuntimeCapabilities::enhanced()
    } else {
        SunbirdRuntimeCapabilities::official()
    }
}

#[derive(Clone)]
struct CachedSunbirdProbe {
    path: PathBuf,
    modified: Option<SystemTime>,
    len: u64,
    info: SunbirdRuntimeInfo,
}

static SUNBIRD_PROBE_CACHE: Mutex<Option<CachedSunbirdProbe>> = Mutex::new(None);

pub fn detect_sunbird_runtime() -> SunbirdRuntimeInfo {
    for candidate in sunbird_loader_candidates() {
        let Ok(meta) = fs::metadata(&candidate) else {
            continue;
        };
        let modified = meta.modified().ok();
        let len = meta.len();
        if let Ok(guard) = SUNBIRD_PROBE_CACHE.lock() {
            if let Some(cached) = guard.as_ref() {
                if cached.path == candidate && cached.modified == modified && cached.len == len {
                    return cached.info.clone();
                }
            }
        }
        if let Ok(bytes) = fs::read(&candidate) {
            let capabilities = probe_sunbird_loader_bytes(&bytes);
            let variant = if capabilities.docked_sidebar {
                "fork"
            } else {
                "official"
            };
            let info = SunbirdRuntimeInfo {
                variant,
                path: Some(candidate.to_string_lossy().into_owned()),
                capabilities,
            };
            if let Ok(mut guard) = SUNBIRD_PROBE_CACHE.lock() {
                *guard = Some(CachedSunbirdProbe {
                    path: candidate,
                    modified,
                    len,
                    info: info.clone(),
                });
            }
            return info;
        }
    }
    SunbirdRuntimeInfo {
        variant: "unknown",
        path: None,
        capabilities: SunbirdRuntimeCapabilities::official(),
    }
}
