use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};

use super::{audio_dir, download_dir, home_dir, video_dir};

pub(super) fn is_disallowed_root_dir(dir: &Path, home: &Path) -> bool {
    let norm = normalize_lexical(dir);
    norm.as_os_str().is_empty() || norm.parent().is_none() || norm == normalize_lexical(home)
}

pub fn allowed_user_dirs() -> Vec<PathBuf> {
    allowed_user_dirs_with_cwd(env::current_dir().ok())
}

pub(super) fn allowed_user_dirs_with_cwd(cwd: Option<PathBuf>) -> Vec<PathBuf> {
    let home = home_dir();
    let mut dirs = vec![
        audio_dir(),
        video_dir(),
        download_dir(),
        home.join("Downloads"),
        home.join("Pictures"),
        home.join("Documents"),
        home.join("Videos"),
        home.join("Music"),
    ];
    if let Some(cwd) = cwd {
        if !is_disallowed_root_dir(&cwd, &home) {
            dirs.push(cwd);
        }
    }
    #[cfg(target_os = "linux")]
    {
        let xdg = env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
            .join("user-dirs.dirs");
        if let Ok(text) = fs::read_to_string(xdg) {
            for line in text.lines() {
                let line = line.trim();
                for key in [
                    "XDG_DOWNLOAD_DIR=",
                    "XDG_PICTURES_DIR=",
                    "XDG_DOCUMENTS_DIR=",
                    "XDG_VIDEOS_DIR=",
                    "XDG_MUSIC_DIR=",
                ] {
                    if let Some(rest) = line.strip_prefix(key) {
                        let unquoted = rest.trim().trim_matches('"').trim();
                        if unquoted.is_empty() || unquoted == "$HOME" || unquoted == "$HOME/" {
                            continue;
                        }
                        let expanded = if let Some(sub) = unquoted.strip_prefix("$HOME/") {
                            home.join(sub)
                        } else {
                            PathBuf::from(unquoted)
                        };
                        if expanded.is_absolute() && !is_disallowed_root_dir(&expanded, &home) {
                            dirs.push(expanded);
                        }
                    }
                }
            }
        }
    }
    let mut seen = HashSet::new();
    dirs.into_iter()
        .filter(|d| seen.insert(d.clone()))
        .collect()
}

pub(super) fn clean_path_components(path: &Path) -> Vec<String> {
    let raw = path.to_string_lossy();
    #[cfg(windows)]
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    #[cfg(not(windows))]
    let stripped = raw.as_ref();

    let norm = normalize_lexical(Path::new(stripped));
    norm.components()
        .map(|c| {
            let s = c.as_os_str().to_string_lossy();
            #[cfg(windows)]
            {
                s.to_lowercase()
            }
            #[cfg(not(windows))]
            {
                s.into_owned()
            }
        })
        .collect()
}

pub fn is_path_inside(base: &Path, target: &Path) -> bool {
    let b = clean_path_components(base);
    let t = clean_path_components(target);
    !b.is_empty() && t.len() >= b.len() && t[..b.len()] == b[..]
}

pub(super) fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

pub(super) fn resolve_nonexistent(lex: &Path) -> PathBuf {
    let mut ancestor = lex;
    let mut tail = Vec::new();
    while fs::symlink_metadata(ancestor).is_err() {
        match ancestor.parent() {
            Some(p) if !p.as_os_str().is_empty() => {
                tail.extend(ancestor.file_name().map(std::ffi::OsStr::to_os_string));
                ancestor = p;
            }
            _ => break,
        }
    }
    let mut base = match fs::canonicalize(ancestor) {
        Ok(canon) => canon,
        Err(_) => {
            // If `ancestor` is a dangling symlink, resolve its target relative to
            // its parent so containment checks evaluate the real symlink target.
            if let Ok(link_target) = fs::read_link(ancestor) {
                let target_abs = if link_target.is_absolute() {
                    link_target
                } else if let Some(parent) = ancestor.parent() {
                    parent.join(link_target)
                } else {
                    link_target
                };
                normalize_lexical(&target_abs)
            } else {
                ancestor.to_path_buf()
            }
        }
    };
    for seg in tail.into_iter().rev() {
        base.push(seg);
    }
    base
}

pub fn validate_path_inside(allowed: &[PathBuf], raw_path: &str) -> Result<PathBuf, String> {
    validate_path_inside_with(allowed, raw_path, env::current_dir)
}

pub(super) fn validate_path_inside_with(
    allowed: &[PathBuf],
    raw_path: &str,
    cwd_fn: fn() -> std::io::Result<PathBuf>,
) -> Result<PathBuf, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("Missing file path".into());
    }
    let raw = PathBuf::from(trimmed);
    let abs = if raw.is_absolute() {
        raw
    } else {
        cwd_fn()
            .map_err(|e| format!("Failed to get current dir: {e}"))?
            .join(raw)
    };
    let resolved = match fs::canonicalize(&abs) {
        Ok(path) => path,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            resolve_nonexistent(&normalize_lexical(&abs))
        }
        Err(err) => return Err(format!("Failed to resolve path: {err}")),
    };
    let ok = allowed.iter().any(|dir| {
        let base = resolve_nonexistent(&normalize_lexical(dir));
        is_path_inside(&base, &resolved)
    });
    if !ok {
        return Err("File path is outside allowed directories".into());
    }
    Ok(resolved)
}
