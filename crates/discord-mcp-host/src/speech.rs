//! Text to speech through the program the user configured.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use uuid::Uuid;

use crate::platform::{ensure_private_dir, strip_secret_env};

/// A spoken file that goes away with its playback.
pub struct Spoken(pub PathBuf);

impl Drop for Spoken {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A program and everything it started, which all stop when this is dropped. A
/// script would leave its own programs running, and they would write the file
/// again after it was removed.
struct Group(Option<u32>);

impl Drop for Group {
    fn drop(&mut self) {
        if let Some(id) = self.0.filter(|_| cfg!(unix)) {
            let _ = std::process::Command::new("sh")
                .args(["-c", "kill -s KILL -- \"-$0\"", &id.to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

/// Has the speech command write `text` to a WAV in `dir`.
pub async fn speak(command: &str, text: &str, dir: PathBuf) -> Result<Spoken, String> {
    ensure_private_dir(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let spoken = Spoken(dir.join(format!("speech-{}.wav", Uuid::new_v4())));
    let mut speech = Command::new(command);
    strip_secret_env(&mut speech);
    #[cfg(unix)]
    speech.process_group(0);
    let mut child = speech
        .arg(&spoken.0)
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("speech command: {error}"))?;
    let mut group = Group(child.id());
    let mut stdin = child.stdin.take().expect("stdin piped");
    let work = async {
        // A command that stops reading early says so by its exit status.
        let _ = stdin.write_all(text.as_bytes()).await;
        drop(stdin);
        child.wait().await
    };
    let done = tokio::time::timeout(Duration::from_secs(30), work).await;
    if done.is_ok() {
        group.0 = None;
    }
    match done {
        Ok(Ok(status)) if status.success() && spoken.0.is_file() => Ok(spoken),
        Ok(Ok(status)) => Err(format!("the speech command wrote no audio ({status})")),
        Ok(Err(error)) => Err(format!("speech command: {error}")),
        Err(_) => Err("the speech command took over 30 seconds".into()),
    }
}
