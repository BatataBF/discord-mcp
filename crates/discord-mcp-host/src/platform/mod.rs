mod capabilities;
mod crypto;
mod fs_secrets;
mod http;
mod net;
mod paths;
mod sql;
mod sunbird;

pub use capabilities::platform_capabilities_async;
pub use crypto::{hex_encode, pct_encode, random_bytes, random_u64};
pub use fs_secrets::{
    audio_dir, config_dir, download_dir, ensure_private_dir, ensure_token, home_dir,
    read_bounded_file, temp_subdir, token_path, try_write_secret_file, video_dir,
    write_secret_file,
};
pub use http::{read_bounded_http_body, shared_external_http_client, shared_local_http_client};
pub use net::{
    bridge_base_url, bridge_port, is_disallowed_remote_host, read_bounded_stream, strip_secret_env,
};
pub use paths::{allowed_user_dirs, validate_path_inside};
pub use sql::is_safe_readonly_sql;
pub use sunbird::{detect_sunbird_runtime, SunbirdRuntimeCapabilities, SunbirdRuntimeInfo};

#[cfg(test)]
use std::env;

#[cfg(all(test, unix))]
use capabilities::check_tool_async;
#[cfg(test)]
use fs_secrets::{finish_token_open, read_bounded_reader};
#[cfg(test)]
use net::is_loopback_http_url;
#[cfg(test)]
use paths::{
    allowed_user_dirs_with_cwd, is_disallowed_root_dir, is_path_inside, normalize_lexical,
    resolve_nonexistent, validate_path_inside_with,
};

pub const BRIDGE_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const HOST: &str = "127.0.0.1";
pub const MAX_HTTP_RESPONSE_BYTES: usize = 16 * 1024 * 1024;

pub const SECRET_ENV_VARS: &[&str] = &[
    "DISCORD_BOT_TOKEN",
    "DISCORD_BOT_TOKENS_JSON",
    "DISCORD_CLIENT_SECRET",
    "DISCORD_APPLICATION_PUBLIC_KEY",
    "ORCA_BRIDGE_TOKEN",
    "MCP_HTTP_BEARER_TOKEN",
    "SUNBIRD_ORCA_BRIDGE_TOKEN",
];

pub fn unix_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn is_snowflake(val: &str) -> bool {
    (15..=22).contains(&val.len()) && val.bytes().all(|b| b.is_ascii_digit())
}

pub(crate) async fn wait_shutdown_signal() {
    #[cfg(unix)]
    {
        let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("SIGTERM handler must be available on Unix");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = sigterm.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

#[cfg(test)]
pub(crate) static ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[cfg(test)]
pub(crate) struct EnvGuard {
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
}

#[cfg(test)]
impl EnvGuard {
    pub(crate) fn new() -> Self {
        Self { saved: Vec::new() }
    }

    pub(crate) fn set(&mut self, key: &'static str, value: impl AsRef<std::ffi::OsStr>) {
        self.saved.push((key, env::var_os(key)));
        env::set_var(key, value);
    }

    pub(crate) fn remove(&mut self, key: &'static str) {
        self.saved.push((key, env::var_os(key)));
        env::remove_var(key);
    }
}

#[cfg(test)]
impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (key, previous) in self.saved.drain(..).rev() {
            match previous {
                Some(value) => env::set_var(key, value),
                None => env::remove_var(key),
            }
        }
    }
}

#[cfg(test)]
pub(crate) struct TestServer {
    pub(crate) base_url: String,
    shutdown: tokio::sync::oneshot::Sender<()>,
    handle: tokio::task::JoinHandle<()>,
}

#[cfg(test)]
impl TestServer {
    pub(crate) async fn spawn(app: axum::Router) -> Self {
        let app = app.layer(axum::middleware::map_response(
            |mut res: axum::response::Response| async move {
                res.headers_mut().insert(
                    axum::http::header::CONNECTION,
                    axum::http::HeaderValue::from_static("close"),
                );
                res
            },
        ));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let (tx, rx) = tokio::sync::oneshot::channel();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = rx.await;
                })
                .await;
        });
        Self {
            base_url,
            shutdown: tx,
            handle,
        }
    }

    pub(crate) async fn shutdown(self) {
        let _ = self.shutdown.send(());
        let _ = self.handle.await;
    }
}

#[cfg(test)]
mod tests;
