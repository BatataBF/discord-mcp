#[cfg(windows)]
use std::env;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::platform::{read_bounded_stream, strip_secret_env};

use super::attachments::display_path;
use super::{AiConfig, MAX_AI_OUTPUT_BYTES, MAX_AI_STDERR_BYTES};

pub(super) fn validate_model_name(model: &str) -> Result<&str, String> {
    let trimmed = model.trim();
    if trimmed.is_empty() {
        return Ok("");
    }
    if trimmed.len() > 128
        || trimmed.starts_with('-')
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("Invalid model name".into());
    }
    Ok(trimmed)
}

pub(super) fn expand_placeholders(token: &str, prompt: &str, model: &str) -> (String, bool) {
    let mut out = String::with_capacity(token.len());
    let mut rest = token;
    let mut used_prompt = false;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("{prompt}") {
            out.push_str(prompt);
            used_prompt = true;
            rest = after;
        } else if let Some(after) = rest.strip_prefix("{model}") {
            out.push_str(model);
            rest = after;
        } else {
            let ch = rest.chars().next().expect("non-empty slice");
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }
    (out, used_prompt)
}

pub fn parse_arg_template(template: &str, prompt: &str, model: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut has_token = false;
    let mut in_single = false;
    let mut in_double = false;
    let mut used_placeholder = false;

    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' if !in_double => {
                in_single = !in_single;
                has_token = true;
            }
            '"' if !in_single => {
                in_double = !in_double;
                has_token = true;
            }
            '\\' if in_double => {
                has_token = true;
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
            }
            c if c.is_whitespace() && !in_single && !in_double => {
                if has_token {
                    let (expanded, used) = expand_placeholders(&cur, prompt, model);
                    used_placeholder |= used;
                    tokens.push(expanded);
                    cur.clear();
                    has_token = false;
                }
            }
            _ => {
                cur.push(c);
                has_token = true;
            }
        }
    }
    if has_token {
        let (expanded, used) = expand_placeholders(&cur, prompt, model);
        used_placeholder |= used;
        tokens.push(expanded);
    }
    if !used_placeholder && !prompt.is_empty() {
        tokens.push(prompt.to_owned());
    }
    tokens
}

#[cfg(any(windows, test))]
pub(super) fn windows_quote(value: &str) -> String {
    let cleaned = value.replace(['\r', '\n'], " ");
    let needs_quote = cleaned.is_empty()
        || cleaned.chars().any(|c| {
            c.is_whitespace()
                || matches!(c, '"' | '&' | '|' | '<' | '>' | '^' | '%' | '!' | '(' | ')')
        });
    if !needs_quote {
        return cleaned;
    }
    let mut out = String::with_capacity(cleaned.len() + 4);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in cleaned.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                for _ in 0..(backslashes * 2 + 1) {
                    out.push('\\');
                }
                out.push('"');
                backslashes = 0;
            }
            '%' => {
                for _ in 0..backslashes {
                    out.push('\\');
                }
                backslashes = 0;
                out.push_str("%%");
            }
            '^' => {
                for _ in 0..backslashes {
                    out.push('\\');
                }
                backslashes = 0;
                out.push_str("^^");
            }
            other => {
                for _ in 0..backslashes {
                    out.push('\\');
                }
                backslashes = 0;
                out.push(other);
            }
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    out
}

#[cfg(any(windows, test))]
pub(super) fn is_windows_script(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("cmd" | "bat" | "ps1")
    )
}

#[cfg(windows)]
pub(super) fn windows_system_tool(name: &str) -> PathBuf {
    env::var_os("SystemRoot")
        .map(PathBuf::from)
        .map(|root| root.join("System32").join(name))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from(name))
}

pub(super) fn tokio_command_for_provider(bin: &Path, args: &[String]) -> Command {
    #[cfg(windows)]
    if is_windows_script(bin) {
        let is_ps1 = bin
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("ps1"));
        let mut cmd = if is_ps1 {
            let ps = env::var_os("SystemRoot")
                .map(PathBuf::from)
                .map(|root| {
                    root.join("System32")
                        .join("WindowsPowerShell")
                        .join("v1.0")
                        .join("powershell.exe")
                })
                .filter(|path| path.is_file())
                .unwrap_or_else(|| PathBuf::from("powershell.exe"));
            let mut c = Command::new(ps);
            c.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-File"]);
            c.arg(bin);
            c.args(args);
            c
        } else {
            let mut c = Command::new(windows_system_tool("cmd.exe"));
            let command_line = std::iter::once(windows_quote(&bin.to_string_lossy()))
                .chain(args.iter().map(|arg| windows_quote(arg)))
                .collect::<Vec<_>>()
                .join(" ");
            c.args(["/D", "/S", "/C"]);
            c.raw_arg(format!("\"{command_line}\""));
            c
        };
        strip_secret_env(&mut cmd);
        return cmd;
    }
    let mut cmd = Command::new(bin);
    cmd.args(args);
    strip_secret_env(&mut cmd);
    cmd
}

pub(super) fn interpret_exec_output(
    bin: &Path,
    result: std::io::Result<std::process::Output>,
) -> Result<String, String> {
    let out = result.map_err(|e| format!("Process error: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    if out.status.success() {
        Ok(stdout)
    } else {
        if !stderr.is_empty() {
            eprintln!(
                "[ai_runner] {} exited {:?}: {}",
                bin.display(),
                out.status.code(),
                stderr.chars().take(600).collect::<String>()
            );
        }
        Err(format!(
            "Exit code {:?}: {}",
            out.status.code(),
            stderr.chars().take(280).collect::<String>()
        ))
    }
}

pub(super) async fn run_exec_with_timeout(
    bin: &Path,
    args: &[String],
    stdin_text: Option<&str>,
    timeout: Duration,
    workdir: &Path,
) -> Result<String, String> {
    let mut cmd = tokio_command_for_provider(bin, args);
    cmd.current_dir(workdir)
        .kill_on_drop(true)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(if stdin_text.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn {}: {e}", bin.display()))?;
    let stdout_pipe = child.stdout.take().expect("stdout was configured as piped");
    let stderr_pipe = child.stderr.take().expect("stderr was configured as piped");
    let stdin_pipe = child.stdin.take();

    let result = tokio::time::timeout(timeout, async {
        let write_stdin = async move {
            if let (Some(mut stdin), Some(input)) = (stdin_pipe, stdin_text) {
                let _ = stdin.write_all(input.as_bytes()).await;
                let _ = stdin.shutdown().await;
            }
        };
        let (_, stdout, stderr) = tokio::join!(
            write_stdin,
            read_bounded_stream(stdout_pipe, MAX_AI_OUTPUT_BYTES),
            read_bounded_stream(stderr_pipe, MAX_AI_STDERR_BYTES),
        );
        child.wait().await.map(|status| std::process::Output {
            status,
            stdout,
            stderr,
        })
    })
    .await
    .map_err(|_| format!("Timed out after {}s", timeout.as_secs()))?;
    interpret_exec_output(bin, result)
}

pub(super) async fn run_exec(
    bin: &Path,
    args: &[String],
    stdin_text: Option<&str>,
    timeout_secs: u64,
    workdir: &Path,
) -> Result<String, String> {
    run_exec_with_timeout(
        bin,
        args,
        stdin_text,
        Duration::from_secs(timeout_secs),
        workdir,
    )
    .await
}

#[cfg(test)]
pub(super) fn build_cli_invocation(
    provider: &str,
    prompt: &str,
    cfg: &AiConfig,
    codex_out: Option<&Path>,
) -> Result<(String, Vec<String>, Option<String>), String> {
    build_cli_invocation_with_files(provider, prompt, cfg, codex_out, &[], &[])
}

pub(super) fn build_cli_invocation_with_files(
    provider: &str,
    prompt: &str,
    cfg: &AiConfig,
    codex_out: Option<&Path>,
    image_paths: &[PathBuf],
    extra_dirs: &[PathBuf],
) -> Result<(String, Vec<String>, Option<String>), String> {
    let model = validate_model_name(&cfg.default_model)?;
    match provider {
        "antigravity" => {
            let mut args = vec![
                "--disable-slash-commands".into(),
                "--output-format".into(),
                "text".into(),
            ];
            for dir in extra_dirs {
                args.push("--add-dir".into());
                args.push(display_path(dir));
            }
            if !model.is_empty() {
                args.push("--model".into());
                args.push(model.to_owned());
            } else {
                // Default to low reasoning effort for responsive one-shot tasks,
                // and medium for autonomous agentic chat investigations.
                args.push("--effort".into());
                args.push(if cfg.agentic { "medium" } else { "low" }.into());
            }
            args.push("--print".into());
            args.push(prompt.to_owned());
            Ok(("Antigravity".into(), args, None))
        }
        "codex" => {
            let mut args = vec![
                "exec".into(),
                "--skip-git-repo-check".into(),
                "--ephemeral".into(),
                "--sandbox".into(),
                "read-only".into(),
                "-c".into(),
                "approval_policy=\"never\"".into(),
            ];
            for img in image_paths {
                args.push("-i".into());
                args.push(display_path(img));
            }
            for dir in extra_dirs {
                args.push("--add-dir".into());
                args.push(display_path(dir));
            }
            if let Some(out_path) = codex_out {
                args.push("-o".into());
                args.push(display_path(out_path));
            }
            if !model.is_empty() {
                args.push("-m".into());
                args.push(model.to_owned());
            }
            Ok(("Codex".into(), args, Some(prompt.to_owned())))
        }
        "claude" => {
            let mut args = vec![
                "--input-format".into(),
                "text".into(),
                "--output-format".into(),
                "text".into(),
                "--permission-mode".into(),
                "dontAsk".into(),
                "--no-session-persistence".into(),
            ];
            for dir in extra_dirs {
                args.push("--add-dir".into());
                args.push(display_path(dir));
            }
            if !model.is_empty() {
                args.push("--model".into());
                args.push(model.to_owned());
            }
            args.push("-p".into());
            Ok(("Claude Code".into(), args, Some(prompt.to_owned())))
        }
        "cursor-cli" => {
            let mut args = vec![
                "-p".into(),
                "--trust".into(),
                "--output-format".into(),
                "text".into(),
            ];
            if !model.is_empty() {
                args.push("--model".into());
                args.push(model.to_owned());
            }
            Ok(("Cursor Agent".into(), args, Some(prompt.to_owned())))
        }
        "kiro" => {
            let mut args = vec!["chat".into(), "--no-interactive".into()];
            if !model.is_empty() {
                args.push("--model".into());
                args.push(model.to_owned());
            }
            Ok(("Kiro CLI".into(), args, Some(prompt.to_owned())))
        }
        "opencode" => {
            let mut args = vec!["run".into(), "--archived".into(), "--auto".into()];
            for img in image_paths {
                args.push("-f".into());
                args.push(display_path(img));
            }
            if !model.is_empty() {
                args.push("-m".into());
                args.push(model.to_owned());
            }
            args.push(prompt.to_owned());
            Ok(("OpenCode".into(), args, None))
        }
        "gemini" => {
            let mut args = Vec::new();
            if !model.is_empty() {
                args.push("-m".into());
                args.push(model.to_owned());
            }
            args.push("-p".into());
            args.push(String::new());
            Ok(("Gemini CLI".into(), args, Some(prompt.to_owned())))
        }
        "ollama" => {
            let effective = if model.is_empty() { "llama3.2" } else { model };
            Ok((
                format!("Ollama ({effective})"),
                vec!["run".into(), effective.to_owned()],
                Some(prompt.to_owned()),
            ))
        }
        "orca" => Err(
            "orca: the CLI controls an Orca workspace and does not expose a documented text-completion command. Select Orca Desktop or configure a supported CLI provider."
                .into(),
        ),
        _ => Err(format!("Unsupported provider: {provider}")),
    }
}
