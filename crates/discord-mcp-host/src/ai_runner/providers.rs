use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::platform::home_dir;

use super::load_ai_config;

#[derive(Clone, Debug, Serialize)]
pub struct ProviderStatus {
    pub name: &'static str,
    pub label: &'static str,
    pub kind: &'static str,
    pub installed: bool,
    pub bin: Option<String>,
}

pub(super) struct AdapterSpec {
    pub(super) name: &'static str,
    pub(super) label: &'static str,
    pub(super) kind: &'static str,
}

pub(super) const ADAPTERS: &[AdapterSpec] = &[
    AdapterSpec {
        name: "antigravity",
        label: "Antigravity [CLI]",
        kind: "cli",
    },
    AdapterSpec {
        name: "antigravity-desktop",
        label: "Antigravity [Desktop]",
        kind: "desktop",
    },
    AdapterSpec {
        name: "codex",
        label: "OpenAI Codex [CLI]",
        kind: "cli",
    },
    AdapterSpec {
        name: "codex-desktop",
        label: "OpenAI Codex [Desktop]",
        kind: "desktop",
    },
    AdapterSpec {
        name: "claude",
        label: "Claude Code [CLI]",
        kind: "cli",
    },
    AdapterSpec {
        name: "claude-desktop",
        label: "Claude [Desktop]",
        kind: "desktop",
    },
    AdapterSpec {
        name: "opencode",
        label: "OpenCode [CLI]",
        kind: "cli",
    },
    AdapterSpec {
        name: "opencode-desktop",
        label: "OpenCode [Desktop]",
        kind: "desktop",
    },
    AdapterSpec {
        name: "gemini",
        label: "Gemini [CLI]",
        kind: "cli",
    },
    AdapterSpec {
        name: "ollama",
        label: "Ollama [CLI]",
        kind: "cli",
    },
    AdapterSpec {
        name: "ollama-desktop",
        label: "Ollama [Desktop]",
        kind: "desktop",
    },
    AdapterSpec {
        name: "orca",
        label: "Orca [CLI]",
        kind: "cli",
    },
    AdapterSpec {
        name: "orca-desktop",
        label: "Orca [Desktop]",
        kind: "desktop",
    },
    AdapterSpec {
        name: "t3",
        label: "T3 Code [CLI]",
        kind: "cli",
    },
    AdapterSpec {
        name: "t3-desktop",
        label: "T3 Code [Desktop]",
        kind: "desktop",
    },
    AdapterSpec {
        name: "cursor-cli",
        label: "Cursor Agent [CLI]",
        kind: "cli",
    },
    AdapterSpec {
        name: "kiro",
        label: "Kiro [CLI]",
        kind: "cli",
    },
    AdapterSpec {
        name: "kiro-desktop",
        label: "Kiro [Desktop]",
        kind: "desktop",
    },
    AdapterSpec {
        name: "cursor",
        label: "Cursor [Desktop]",
        kind: "desktop",
    },
    AdapterSpec {
        name: "windsurf",
        label: "Windsurf [Desktop]",
        kind: "desktop",
    },
    AdapterSpec {
        name: "vscode",
        label: "VS Code [Desktop]",
        kind: "desktop",
    },
];

pub(super) fn companion_cli(provider: &str) -> Option<&'static str> {
    match provider {
        "antigravity-desktop" => Some("antigravity"),
        "codex-desktop" => Some("codex"),
        "claude-desktop" => Some("claude"),
        "opencode-desktop" => Some("opencode"),
        "ollama-desktop" => Some("ollama"),
        "t3-desktop" => Some("t3"),
        "cursor" => Some("cursor-cli"),
        "kiro-desktop" => Some("kiro"),
        _ => None,
    }
}

pub(super) fn normalize_alias(name: &str) -> &str {
    match name {
        "agy" => "antigravity",
        "claude-code" => "claude",
        "t3-code" | "t3code" => "t3",
        "t3-code-desktop" | "t3code-desktop" => "t3-desktop",
        "code" => "vscode",
        "orca-ide" => "orca-desktop",
        "cursor-agent" => "cursor-cli",
        "kiro-cli" => "kiro",
        other => other,
    }
}

pub(super) fn candidates_for(name: &str) -> Vec<String> {
    let h = home_dir();
    let j = |parts: &[&str]| {
        let mut p = h.clone();
        for part in parts {
            p.push(part);
        }
        p.to_string_lossy().into_owned()
    };
    let mut out = Vec::new();
    let push_env = |out: &mut Vec<String>, k: &str| {
        if let Ok(v) = env::var(k) {
            if !v.trim().is_empty() {
                out.push(v);
            }
        }
    };
    match name {
        "antigravity" => {
            push_env(&mut out, "AGY_BIN");
            out.extend([
                j(&["AppData", "Local", "agy", "bin", "agy.exe"]),
                j(&[".local", "bin", "agy"]),
                j(&["AppData", "Local", "Programs", "Antigravity", "agy.exe"]),
                "agy".into(),
                "agy.exe".into(),
            ]);
        }
        "antigravity-desktop" => {
            push_env(&mut out, "ANTIGRAVITY_DESKTOP_BIN");
            out.extend([
                "/usr/bin/antigravity".into(),
                "/opt/antigravity/antigravity".into(),
                j(&[
                    "AppData",
                    "Local",
                    "Programs",
                    "Antigravity",
                    "Antigravity.exe",
                ]),
                "antigravity".into(),
            ]);
        }
        "codex" => {
            push_env(&mut out, "CODEX_BIN");
            out.extend([
                j(&[".local", "bin", "codex"]),
                j(&[
                    ".codex",
                    "packages",
                    "standalone",
                    "current",
                    "bin",
                    "codex",
                ]),
                "codex".into(),
                "codex.exe".into(),
                "codex.cmd".into(),
            ]);
        }
        "codex-desktop" => {
            push_env(&mut out, "CODEX_DESKTOP_BIN");
            out.extend([
                "/usr/bin/codex-desktop".into(),
                j(&["AppData", "Local", "Programs", "Codex", "Codex.exe"]),
                "codex-desktop".into(),
            ]);
        }
        "claude" => {
            push_env(&mut out, "CLAUDE_BIN");
            out.extend([
                j(&[".local", "bin", "claude"]),
                j(&[".claude", "local", "claude"]),
                "claude".into(),
                "claude.exe".into(),
                "claude.cmd".into(),
            ]);
        }
        "claude-desktop" => {
            push_env(&mut out, "CLAUDE_DESKTOP_BIN");
            out.extend([
                "/usr/bin/claude-desktop".into(),
                j(&["AppData", "Local", "AnthropicClaude", "claude.exe"]),
                "claude-desktop".into(),
            ]);
        }
        "opencode" => {
            push_env(&mut out, "OPENCODE_BIN");
            out.extend([
                j(&[".opencode", "bin", "opencode"]),
                j(&[".opencode", "bin", "opencode.exe"]),
                j(&[".local", "bin", "opencode"]),
                "opencode".into(),
                "opencode.exe".into(),
            ]);
        }
        "opencode-desktop" => {
            push_env(&mut out, "OPENCODE_DESKTOP_BIN");
            out.extend([
                "/usr/bin/opencode-desktop".into(),
                j(&["AppData", "Local", "Programs", "OpenCode", "OpenCode.exe"]),
                "opencode-desktop".into(),
            ]);
        }
        "gemini" => {
            push_env(&mut out, "GEMINI_BIN");
            out.extend([
                j(&[".local", "bin", "gemini"]),
                "gemini".into(),
                "gemini.cmd".into(),
                "gemini.exe".into(),
            ]);
        }
        "ollama" => {
            push_env(&mut out, "OLLAMA_BIN");
            out.extend([
                "/usr/local/bin/ollama".into(),
                "/usr/bin/ollama".into(),
                j(&["AppData", "Local", "Programs", "Ollama", "ollama.exe"]),
                "ollama".into(),
                "ollama.exe".into(),
            ]);
        }
        "ollama-desktop" => {
            push_env(&mut out, "OLLAMA_DESKTOP_BIN");
            out.extend([
                j(&["AppData", "Local", "Programs", "Ollama", "ollama app.exe"]),
                "ollama-app".into(),
            ]);
        }
        "orca" => {
            push_env(&mut out, "ORCA_BIN");
            out.extend([
                j(&[".config", "orca", "linux-orca-cli-shim", "orca"]),
                j(&[".local", "bin", "orca"]),
                j(&["AppData", "Local", "orca", "orca.exe"]),
                "orca".into(),
                "orca.exe".into(),
                "orca.cmd".into(),
            ]);
        }
        "orca-desktop" => {
            push_env(&mut out, "ORCA_DESKTOP_BIN");
            out.extend([
                "/opt/stably-orca/orca-ide".into(),
                "/usr/bin/orca-ide".into(),
                j(&["AppData", "Local", "Programs", "Orca", "Orca.exe"]),
                "orca-ide".into(),
            ]);
        }
        "t3" => {
            push_env(&mut out, "T3_BIN");
            out.extend([
                j(&[".t3", "bin", "t3"]),
                j(&[".t3", "bin", "t3.exe"]),
                j(&[".local", "bin", "t3"]),
                j(&[".local", "bin", "t3.exe"]),
                "/usr/local/bin/t3".into(),
                "/usr/bin/t3".into(),
                "t3".into(),
                "t3.exe".into(),
                "t3.cmd".into(),
            ]);
        }
        "t3-desktop" => {
            push_env(&mut out, "T3_DESKTOP_BIN");
            out.extend([
                "/opt/t3code-nightly-bin/t3code".into(),
                "/opt/t3code/t3code".into(),
                "/usr/bin/t3code".into(),
                j(&["AppData", "Local", "Programs", "T3 Code", "T3 Code.exe"]),
                "t3code".into(),
            ]);
        }
        "cursor-cli" => {
            push_env(&mut out, "CURSOR_AGENT_BIN");
            out.extend([
                j(&[".local", "bin", "cursor-agent"]),
                j(&[".local", "bin", "cursor-agent.exe"]),
                j(&[".local", "bin", "agent"]),
                j(&[".local", "bin", "agent.exe"]),
                "cursor-agent".into(),
                "cursor-agent.exe".into(),
            ]);
        }
        "cursor" => {
            push_env(&mut out, "CURSOR_BIN");
            out.extend([
                "/usr/bin/cursor".into(),
                "/usr/local/bin/cursor".into(),
                j(&["AppData", "Local", "Programs", "cursor", "Cursor.exe"]),
                "cursor".into(),
            ]);
        }
        "windsurf" => {
            push_env(&mut out, "WINDSURF_BIN");
            out.extend([
                "/usr/bin/windsurf".into(),
                j(&["AppData", "Local", "Programs", "Windsurf", "Windsurf.exe"]),
                "windsurf".into(),
            ]);
        }
        "vscode" => {
            push_env(&mut out, "VSCODE_BIN");
            out.extend([
                "/usr/bin/code".into(),
                "/usr/local/bin/code".into(),
                j(&[
                    "AppData",
                    "Local",
                    "Programs",
                    "Microsoft VS Code",
                    "Code.exe",
                ]),
                "code".into(),
                "code.cmd".into(),
            ]);
        }
        "kiro" => {
            push_env(&mut out, "KIRO_CLI_BIN");
            out.extend([
                j(&[".local", "bin", "kiro-cli"]),
                j(&[
                    "AppData",
                    "Local",
                    "Programs",
                    "Kiro",
                    "bin",
                    "kiro-cli.exe",
                ]),
                "kiro-cli".into(),
                "kiro-cli.exe".into(),
            ]);
        }
        "kiro-desktop" => {
            push_env(&mut out, "KIRO_DESKTOP_BIN");
            out.extend([
                "/usr/bin/kiro".into(),
                j(&["AppData", "Local", "Programs", "Kiro", "Kiro.exe"]),
                "kiro".into(),
                "kiro.exe".into(),
            ]);
        }
        _ => {}
    }
    #[cfg(target_os = "macos")]
    match name {
        "antigravity" => out.extend(["/opt/homebrew/bin/agy".into(), "/usr/local/bin/agy".into()]),
        "antigravity-desktop" => {
            out.push("/Applications/Antigravity.app/Contents/MacOS/Antigravity".into())
        }
        "codex" => out.extend([
            "/opt/homebrew/bin/codex".into(),
            "/usr/local/bin/codex".into(),
        ]),
        "codex-desktop" => out.push("/Applications/Codex.app/Contents/MacOS/Codex".into()),
        "claude" => out.extend([
            "/opt/homebrew/bin/claude".into(),
            "/usr/local/bin/claude".into(),
        ]),
        "claude-desktop" => out.push("/Applications/Claude.app/Contents/MacOS/Claude".into()),
        "opencode" => out.extend([
            "/opt/homebrew/bin/opencode".into(),
            "/usr/local/bin/opencode".into(),
        ]),
        "opencode-desktop" => out.push("/Applications/OpenCode.app/Contents/MacOS/OpenCode".into()),
        "gemini" => out.extend([
            "/opt/homebrew/bin/gemini".into(),
            "/usr/local/bin/gemini".into(),
        ]),
        "ollama" => out.push("/opt/homebrew/bin/ollama".into()),
        "ollama-desktop" => out.push("/Applications/Ollama.app/Contents/MacOS/Ollama".into()),
        "orca-desktop" => out.push("/Applications/Orca.app/Contents/MacOS/Orca".into()),
        "t3" => out.push("/opt/homebrew/bin/t3".into()),
        "t3-desktop" => out.push("/Applications/T3 Code.app/Contents/MacOS/T3 Code".into()),
        "cursor-cli" => out.extend([
            "/opt/homebrew/bin/cursor-agent".into(),
            "/usr/local/bin/cursor-agent".into(),
            "/opt/homebrew/bin/agent".into(),
            "/usr/local/bin/agent".into(),
        ]),
        "kiro" => out.extend([
            "/opt/homebrew/bin/kiro-cli".into(),
            "/usr/local/bin/kiro-cli".into(),
        ]),
        "kiro-desktop" => out.push("/Applications/Kiro.app/Contents/MacOS/Kiro".into()),
        "cursor" => out.push("/Applications/Cursor.app/Contents/MacOS/Cursor".into()),
        "windsurf" => out.push("/Applications/Windsurf.app/Contents/MacOS/Windsurf".into()),
        "vscode" => {
            out.push("/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code".into())
        }
        _ => {}
    }
    out
}

pub fn is_executable_file(p: &Path) -> bool {
    let Ok(meta) = fs::metadata(p) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && (meta.permissions().mode() & 0o111) != 0
    }
    #[cfg(windows)]
    {
        if !meta.is_file() {
            return false;
        }
        let Some(ext) = p.extension().and_then(|e| e.to_str()) else {
            return false;
        };
        let pathext = env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD;.PS1".to_owned());
        pathext
            .split(';')
            .map(|entry| entry.trim().trim_start_matches('.'))
            .filter(|entry| !entry.is_empty())
            .any(|entry| entry.eq_ignore_ascii_case(ext))
            || ext.eq_ignore_ascii_case("ps1")
    }
}

pub(super) fn find_in_path(name: &str) -> Option<PathBuf> {
    if name.is_empty() || Path::new(name).is_absolute() {
        return None;
    }
    let path_env = env::var_os("PATH")?;
    for dir in env::split_paths(&path_env) {
        let cand = dir.join(name);
        if is_executable_file(&cand) {
            return Some(cand);
        }
    }
    None
}

pub fn resolve_provider_bin(provider: &str, custom_bin: &str) -> Option<PathBuf> {
    if provider == "custom" {
        if custom_bin.trim().is_empty() {
            return None;
        }
        let p = PathBuf::from(custom_bin.trim());
        return if p.is_absolute() && is_executable_file(&p) {
            Some(p)
        } else {
            find_in_path(custom_bin.trim())
        };
    }
    for cand in candidates_for(provider) {
        let p = PathBuf::from(&cand);
        if p.is_absolute() && is_executable_file(&p) {
            return Some(p);
        }
        if let Some(found) = find_in_path(&cand) {
            return Some(found);
        }
    }
    None
}

pub fn list_installed_providers() -> Vec<ProviderStatus> {
    let cfg = load_ai_config();
    let mut out: Vec<ProviderStatus> = ADAPTERS
        .iter()
        .map(|spec| {
            let bin = resolve_provider_bin(spec.name, "");
            ProviderStatus {
                name: spec.name,
                label: spec.label,
                kind: spec.kind,
                installed: bin.is_some(),
                bin: bin.map(|p| p.to_string_lossy().into_owned()),
            }
        })
        .collect();
    let custom_resolved = resolve_provider_bin("custom", &cfg.custom_bin);
    out.push(ProviderStatus {
        name: "custom",
        label: "Custom executable / .exe / script",
        kind: "custom",
        installed: custom_resolved.is_some(),
        bin: if cfg.custom_bin.is_empty() {
            None
        } else {
            Some(cfg.custom_bin)
        },
    });
    out
}
