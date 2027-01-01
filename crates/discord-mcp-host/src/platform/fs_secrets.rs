use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Stdio;

use super::{hex_encode, random_bytes, random_u64};

#[cfg(windows)]
pub fn home_dir() -> PathBuf {
    env::var_os("USERPROFILE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| env::temp_dir().join("sunbird-orca-home"))
}

#[cfg(not(windows))]
pub fn home_dir() -> PathBuf {
    env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| env::temp_dir().join("sunbird-orca-home"))
}

pub fn config_dir() -> PathBuf {
    if let Ok(custom) = env::var("SUNBIRD_ORCA_CONFIG_DIR") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    }
    #[cfg(windows)]
    let base = env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join("AppData").join("Roaming"));
    #[cfg(not(windows))]
    let base = env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"));
    base.join("sunbird-orca")
}

pub fn token_path() -> PathBuf {
    config_dir().join("bridge.token")
}

pub fn ensure_private_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        if let Ok(meta) = fs::metadata(path) {
            if meta.is_dir() {
                let mode = meta.permissions().mode() & 0o7777;
                // Tighten non-sticky directories with group/other access without granting
                // new owner write bits on intentionally read-only directories.
                if mode & 0o1000 == 0 && mode & 0o077 != 0 {
                    let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode & 0o700));
                }
                return Ok(());
            }
        }
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path)
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(path)
    }
}

pub fn temp_subdir(name: &str) -> PathBuf {
    #[cfg(unix)]
    {
        if let Some(runtime) = env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
            return PathBuf::from(runtime).join(name);
        }
    }
    config_dir().join("tmp").join(name)
}

pub fn audio_dir() -> PathBuf {
    temp_subdir("sunbird-orca-audio")
}

pub fn video_dir() -> PathBuf {
    temp_subdir("sunbird-orca-video")
}

pub fn download_dir() -> PathBuf {
    temp_subdir("sunbird-orca-downloads")
}

pub fn protect_secret_file(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(windows)]
    {
        if let Ok(user) = env::var("USERNAME") {
            let icacls = env::var_os("SystemRoot")
                .map(|root| PathBuf::from(root).join("System32").join("icacls.exe"))
                .unwrap_or_else(|| PathBuf::from("icacls.exe"));
            let _ = std::process::Command::new(icacls)
                .args([
                    path.to_string_lossy().as_ref(),
                    "/inheritance:r",
                    "/grant:r",
                    &format!("{user}:(M)"),
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

pub fn write_secret_file(path: &Path, content: &str) {
    if let Err(err) = try_write_secret_file(path, content) {
        eprintln!("Failed to persist {}: {err}", path.display());
    }
}

pub fn try_write_secret_file(path: &Path, content: &str) -> std::io::Result<()> {
    let parent = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    ensure_private_dir(parent)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("secret");
    let temp = parent.join(format!(".{name}.tmp-{}", random_u64()));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temp)?;
    #[cfg(windows)]
    protect_secret_file(&temp);
    let written = file
        .write_all(content.as_bytes())
        .and_then(|_| file.sync_all());
    drop(file);
    let result = written.and_then(|_| {
        #[cfg(windows)]
        {
            if fs::rename(&temp, path).is_err() {
                let _ = fs::remove_file(path);
                fs::rename(&temp, path)?;
            }
        }
        #[cfg(not(windows))]
        {
            fs::rename(&temp, path)?;
        }
        Ok(())
    });
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn is_valid_token(raw: &str) -> bool {
    raw.len() >= 32 && raw.bytes().all(|b| b.is_ascii_graphic())
}

#[derive(Clone)]
struct CachedToken {
    path: PathBuf,
    modified: Option<std::time::SystemTime>,
    len: u64,
    token: String,
}

static TOKEN_CACHE: std::sync::Mutex<Option<CachedToken>> = std::sync::Mutex::new(None);

pub fn ensure_token() -> String {
    if let Ok(tok) = env::var("ORCA_BRIDGE_TOKEN") {
        let trimmed = tok.trim();
        if is_valid_token(trimmed) {
            return trimmed.to_owned();
        }
    }
    let path = token_path();
    if let Ok(meta) = fs::metadata(&path) {
        let modified = meta.modified().ok();
        let len = meta.len();
        if let Ok(guard) = TOKEN_CACHE.lock() {
            if let Some(cached) = guard.as_ref() {
                if cached.path == path && cached.modified == modified && cached.len == len {
                    return cached.token.clone();
                }
            }
        }
        if let Ok(existing) = fs::read_to_string(&path) {
            let trimmed = existing.trim();
            if is_valid_token(trimmed) {
                protect_secret_file(&path);
                let token = trimmed.to_owned();
                if let Ok(mut guard) = TOKEN_CACHE.lock() {
                    *guard = Some(CachedToken {
                        path,
                        modified,
                        len,
                        token: token.clone(),
                    });
                }
                return token;
            }
        }
    }
    let dir = config_dir();
    let _ = ensure_private_dir(&dir);
    let token = hex_encode(&random_bytes::<32>());
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let resolved = finish_token_open(&path, opts.open(&path), token);
    if let Ok(meta) = fs::metadata(&path) {
        if let Ok(mut guard) = TOKEN_CACHE.lock() {
            *guard = Some(CachedToken {
                path,
                modified: meta.modified().ok(),
                len: meta.len(),
                token: resolved.clone(),
            });
        }
    }
    resolved
}

pub(super) fn finish_token_open(
    path: &Path,
    open_res: std::io::Result<fs::File>,
    token: String,
) -> String {
    match open_res {
        Ok(mut file) => {
            #[cfg(windows)]
            protect_secret_file(path);
            let _ = file.write_all(format!("{token}\n").as_bytes());
            let _ = file.sync_all();
            token
        }
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
            if let Ok(existing) = fs::read_to_string(path) {
                let trimmed = existing.trim();
                if is_valid_token(trimmed) {
                    return trimmed.to_owned();
                }
            }
            write_secret_file(path, &format!("{token}\n"));
            token
        }
        Err(_) => {
            write_secret_file(path, &format!("{token}\n"));
            token
        }
    }
}

pub(super) async fn read_bounded_reader(
    reader: &mut (dyn tokio::io::AsyncRead + Unpin + Send),
    max: u64,
    initial_capacity: usize,
) -> std::io::Result<Vec<u8>> {
    use tokio::io::AsyncReadExt;
    let mut data = Vec::with_capacity(initial_capacity);
    reader
        .take(max.saturating_add(1))
        .read_to_end(&mut data)
        .await?;
    if data.is_empty() || data.len() as u64 > max {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("Upload must be a regular file of 1 to {max} bytes"),
        ));
    }
    Ok(data)
}

pub async fn read_bounded_file(path: &Path, max: u64) -> std::io::Result<Vec<u8>> {
    let mut file = tokio::fs::File::open(path).await?;
    let Some(open_meta) = file
        .metadata()
        .await
        .ok()
        .filter(|meta| meta.is_file() && meta.len() <= max)
    else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("Upload must be a regular file of 1 to {max} bytes"),
        ));
    };
    let cap = (open_meta.len().min(max) as usize).min(1024 * 1024);
    read_bounded_reader(&mut file, max, cap).await
}
