use std::env;
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;

use super::{audio_dir, config_dir, download_dir, strip_secret_env, video_dir, BRIDGE_VERSION};

#[derive(Serialize)]
pub struct PlatformCapabilities {
    pub platform: &'static str,
    pub arch: &'static str,
    pub bridge_version: &'static str,
    pub config_dir: String,
    pub audio_dir: String,
    pub video_dir: String,
    pub download_dir: String,
    pub tools: serde_json::Value,
}

pub(super) async fn check_tool_async(bin: &str, args: &[&str]) -> bool {
    let mut cmd = tokio::process::Command::new(bin);
    strip_secret_env(&mut cmd);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    matches!(
        tokio::time::timeout(Duration::from_secs(3), cmd.status()).await,
        Ok(Ok(status)) if status.success()
    )
}

pub async fn platform_capabilities_async() -> PlatformCapabilities {
    #[cfg(target_os = "linux")]
    let tools = {
        let (ffmpeg, ffprobe, pactl, pw_record, pw_play, gst, spectacle) = tokio::join!(
            check_tool_async("ffmpeg", &["-version"]),
            check_tool_async("ffprobe", &["-version"]),
            check_tool_async("pactl", &["--version"]),
            check_tool_async("pw-record", &["--version"]),
            check_tool_async("pw-play", &["--version"]),
            check_tool_async("gst-launch-1.0", &["--version"]),
            check_tool_async("spectacle", &["--version"]),
        );
        serde_json::json!({
            "ffmpeg": ffmpeg,
            "ffprobe": ffprobe,
            "pactl": pactl,
            "pw-record": pw_record,
            "pw-play": pw_play,
            "gst-launch-1.0": gst,
            "spectacle": spectacle,
        })
    };
    #[cfg(windows)]
    let tools = {
        let (ffmpeg, ffprobe, powershell) = tokio::join!(
            check_tool_async("ffmpeg", &["-version"]),
            check_tool_async("ffprobe", &["-version"]),
            check_tool_async("powershell.exe", &["-NoProfile", "-Command", "exit 0"]),
        );
        serde_json::json!({
            "ffmpeg": ffmpeg,
            "ffprobe": ffprobe,
            "powershell": powershell,
        })
    };
    #[cfg(not(any(target_os = "linux", windows)))]
    let tools = {
        let (ffmpeg, ffprobe, osascript, screencapture, system_profiler) = tokio::join!(
            check_tool_async("ffmpeg", &["-version"]),
            check_tool_async("ffprobe", &["-version"]),
            check_tool_async("osascript", &["-e", "return 0"]),
            check_tool_async("screencapture", &["-h"]),
            check_tool_async("system_profiler", &["-listDataTypes"]),
        );
        serde_json::json!({
            "ffmpeg": ffmpeg,
            "ffprobe": ffprobe,
            "osascript": osascript,
            "screencapture": screencapture,
            "system_profiler": system_profiler,
        })
    };
    PlatformCapabilities {
        platform: env::consts::OS,
        arch: env::consts::ARCH,
        bridge_version: BRIDGE_VERSION,
        config_dir: config_dir().to_string_lossy().into_owned(),
        audio_dir: audio_dir().to_string_lossy().into_owned(),
        video_dir: video_dir().to_string_lossy().into_owned(),
        download_dir: download_dir().to_string_lossy().into_owned(),
        tools,
    }
}
