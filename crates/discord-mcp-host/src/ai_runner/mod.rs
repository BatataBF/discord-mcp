mod attachments;
mod command;
mod providers;
mod t3;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;

use crate::platform::{config_dir, temp_subdir, try_write_secret_file, write_secret_file};

pub use attachments::{classify_file_kind_and_mime, split_content_chunks, AiAttachment};
pub use command::parse_arg_template;
pub use providers::{list_installed_providers, resolve_provider_bin};

use attachments::{
    agentic_ai_workdir, build_task_prompt_with_attachments, empty_ai_workdir, prepare_attachments,
    CHUNK_THRESHOLD_BYTES,
};
use command::{
    build_cli_invocation_with_files, run_exec, tokio_command_for_provider, validate_model_name,
};
use providers::{companion_cli, normalize_alias, ADAPTERS};
use t3::run_t3_cli;

#[cfg(all(test, unix))]
use attachments::read_prefix;
#[cfg(test)]
use attachments::{
    display_path, format_file_size, markdown_fence, push_parent_dir, sanitize_attachment_name,
    utf8_prefix_str,
};
#[cfg(test)]
use command::{build_cli_invocation, is_windows_script, windows_quote};
#[cfg(all(test, unix))]
use command::{interpret_exec_output, run_exec_with_timeout};
#[cfg(test)]
use providers::{candidates_for, find_in_path, is_executable_file};
#[cfg(test)]
use t3::{
    build_t3_thread_start_args, format_t3_error, is_t3_missing_model_error,
    is_t3_server_offline_error, parse_t3_advertised_model, parse_t3_provider_candidates,
    parse_t3_provider_model, parse_t3_recent_selection, parse_t3_thread_output,
    parse_t3_usage_selection,
};

pub(super) const MAX_AI_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
pub(super) const MAX_AI_STDERR_BYTES: usize = 64 * 1024;
const MAX_CHUNK_CONCURRENCY: usize = 4;

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AiConfig {
    #[serde(default = "default_auto")]
    pub provider: String,
    #[serde(default)]
    pub custom_bin: String,
    #[serde(default)]
    pub custom_args: String,
    #[serde(default = "default_auto")]
    pub exec_mode: String,
    #[serde(default)]
    pub default_model: String,
    #[serde(default)]
    pub agentic: bool,
}

fn default_auto() -> String {
    "auto".into()
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider: env::var("AI_PROVIDER").unwrap_or_else(|_| "auto".into()),
            custom_bin: String::new(),
            custom_args: String::new(),
            exec_mode: "auto".into(),
            default_model: String::new(),
            agentic: false,
        }
    }
}

pub fn load_ai_config() -> AiConfig {
    let p = config_dir().join("ai-config.json");
    fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_ai_config(cfg: &AiConfig) -> AiConfig {
    let dir = config_dir();
    let _ = fs::create_dir_all(&dir);
    let p = dir.join("ai-config.json");
    let json = serde_json::to_string_pretty(cfg).expect("AiConfig serialization is infallible");
    write_secret_file(&p, &format!("{json}\n"));
    cfg.clone()
}

async fn run_single(
    provider: &str,
    prompt: &str,
    cfg: &AiConfig,
    image_paths: &[PathBuf],
    extra_dirs: &[PathBuf],
) -> Result<(String, String), String> {
    if provider == "orca" {
        return Err(
            "orca: the CLI controls an Orca workspace and does not expose a documented text-completion command. Select Orca Desktop or configure a supported CLI provider."
                .into(),
        );
    }
    let mode = cfg.exec_mode.as_str();
    if !matches!(mode, "auto" | "cli" | "stdin" | "desktop") {
        return Err(format!("{provider}: unsupported execution mode '{mode}'"));
    }
    if mode == "stdin" && provider != "custom" {
        return Err(format!(
            "{provider}: stdin mode is only supported for custom executables"
        ));
    }
    let spec = ADAPTERS.iter().find(|s| s.name == provider);
    if mode == "desktop" && spec.is_some_and(|s| s.kind == "cli") {
        return Err(format!(
            "{provider}: desktop mode requires a desktop provider"
        ));
    }
    if mode == "auto" {
        if let Some(cli_provider) = companion_cli(provider) {
            if let Some(cli_bin) = resolve_provider_bin(cli_provider, &cfg.custom_bin) {
                return Box::pin(run_single_with_bin(
                    cli_provider,
                    &cli_bin,
                    prompt,
                    cfg,
                    image_paths,
                    extra_dirs,
                ))
                .await;
            }
        }
    }
    let bin = resolve_provider_bin(provider, &cfg.custom_bin)
        .ok_or_else(|| format!("{provider}: executable not found"))?;
    Box::pin(run_single_with_bin(
        provider,
        &bin,
        prompt,
        cfg,
        image_paths,
        extra_dirs,
    ))
    .await
}

async fn run_single_with_bin(
    provider: &str,
    bin: &Path,
    prompt: &str,
    cfg: &AiConfig,
    image_paths: &[PathBuf],
    extra_dirs: &[PathBuf],
) -> Result<(String, String), String> {
    let spec = ADAPTERS.iter().find(|s| s.name == provider);
    let mode = cfg.exec_mode.as_str();

    if !matches!(mode, "auto" | "cli" | "stdin" | "desktop") {
        return Err(format!("{provider}: unsupported execution mode '{mode}'"));
    }
    if mode == "stdin" && provider != "custom" {
        return Err(format!(
            "{provider}: stdin mode is only supported for custom executables"
        ));
    }
    if mode == "desktop" && spec.is_some_and(|s| s.kind == "cli") {
        return Err(format!(
            "{provider}: desktop mode requires a desktop provider"
        ));
    }
    let model = validate_model_name(&cfg.default_model)?;

    if mode == "desktop" || (mode == "auto" && spec.is_some_and(|s| s.kind == "desktop")) {
        let args = if cfg.custom_args.is_empty() {
            Vec::new()
        } else {
            parse_arg_template(&cfg.custom_args, prompt, model)
        };
        let mut cmd = tokio_command_for_provider(bin, &args);
        cmd.kill_on_drop(false)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = cmd.spawn().map_err(|e| format!("{provider}: {e}"))?;
        let pid = child.id().unwrap_or(0);
        // Reap the detached GUI process asynchronously so it never becomes a zombie.
        tokio::spawn(async move {
            let _ = child.wait().await;
        });
        let label = spec.map(|s| s.label.to_owned()).unwrap_or_else(|| {
            bin.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        });
        return Ok((
            label.clone(),
            format!("Launched {label} (PID {pid}). Prompt queued for MCP review."),
        ));
    }

    let workdir = if cfg.agentic {
        agentic_ai_workdir()
    } else {
        empty_ai_workdir()
    };
    let timeout_secs = if cfg.agentic { 420 } else { 240 };

    if provider == "custom" {
        let label = bin
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if mode == "stdin" {
            let args = parse_arg_template(&cfg.custom_args, "", model);
            let out = run_exec(bin, &args, Some(prompt), timeout_secs, &workdir).await?;
            if out.is_empty() {
                return Err("custom(stdin): empty output".into());
            }
            return Ok((label, out));
        }
        let args = parse_arg_template(&cfg.custom_args, prompt, model);
        let out = run_exec(bin, &args, None, timeout_secs, &workdir).await?;
        if out.is_empty() {
            return Err("custom: empty output".into());
        }
        return Ok((label, out));
    }

    if provider == "codex" {
        let tmp = temp_subdir("codex").join(format!("out-{}.txt", uuid::Uuid::new_v4()));
        let _ = try_write_secret_file(&tmp, "");
        let _guard = TempFileGuard(tmp.clone());
        let (label, args, stdin_text) = build_cli_invocation_with_files(
            "codex",
            prompt,
            cfg,
            Some(&tmp),
            image_paths,
            extra_dirs,
        )
        .expect("codex invocation uses already-validated model");
        let mut res = run_exec(bin, &args, stdin_text.as_deref(), timeout_secs, &workdir).await;
        let mut text = fs::read_to_string(&tmp)
            .ok()
            .map(|s| s.trim().to_owned())
            .unwrap_or_default();
        if !cfg.agentic
            && res
                .as_ref()
                .is_ok_and(|stdout| text.is_empty() && stdout.trim().is_empty())
        {
            // Non-agentic Codex runs can occasionally finish without flushing the
            // response file. Retry once only when no autonomous tool side effects exist.
            res = run_exec(bin, &args, stdin_text.as_deref(), timeout_secs, &workdir).await;
            text = fs::read_to_string(&tmp)
                .ok()
                .map(|s| s.trim().to_owned())
                .unwrap_or_default();
        }
        return match res {
            Ok(stdout) => {
                let final_text = if !text.is_empty() { text } else { stdout };
                if final_text.is_empty() {
                    Err("codex: empty output".into())
                } else {
                    Ok((label, final_text))
                }
            }
            Err(e) => Err(format!("codex: {e}")),
        };
    }

    if provider == "t3" {
        return Box::pin(run_t3_cli(bin, prompt, cfg, timeout_secs, &workdir)).await;
    }

    let (label, args, stdin_text) =
        build_cli_invocation_with_files(provider, prompt, cfg, None, image_paths, extra_dirs)?;
    let out = run_exec(bin, &args, stdin_text.as_deref(), timeout_secs, &workdir).await?;
    if out.is_empty() {
        return Err(format!("{provider}: empty output"));
    }
    Ok((label, out))
}

async fn dispatch_prompt_in_order(
    prompt: &str,
    cfg: &AiConfig,
    image_paths: &[PathBuf],
    extra_dirs: &[PathBuf],
    order: &[&str],
) -> Result<(String, String), String> {
    let mut errs = Vec::new();
    for p in order {
        let Some(bin) = resolve_provider_bin(p, &cfg.custom_bin) else {
            continue;
        };
        match run_single_with_bin(p, &bin, prompt, cfg, image_paths, extra_dirs).await {
            Ok(res) => return Ok(res),
            Err(e) => errs.push(e),
        }
    }
    Err(if errs.is_empty() {
        "No AI provider executable found".into()
    } else {
        errs.join(" | ")
    })
}

const AUTO_CLI_ORDER: &[&str] = &[
    "antigravity",
    "codex",
    "claude",
    "t3",
    "cursor-cli",
    "kiro",
    "gemini",
    "opencode",
    "ollama",
];

async fn dispatch_prompt(
    prompt: &str,
    cfg: &AiConfig,
    image_paths: &[PathBuf],
    extra_dirs: &[PathBuf],
) -> Result<(String, String), String> {
    let preferred = normalize_alias(cfg.provider.trim());

    if preferred != "auto" {
        return run_single(preferred, prompt, cfg, image_paths, extra_dirs).await;
    }

    let mut order: Vec<&str> = Vec::new();
    if !cfg.custom_bin.is_empty() {
        order.push("custom");
    }
    order.extend_from_slice(AUTO_CLI_ORDER);

    dispatch_prompt_in_order(prompt, cfg, image_paths, extra_dirs, &order).await
}

pub async fn run_ai_task(
    instruction: &str,
    original_content: &str,
    overrides: AiConfig,
) -> Result<(String, String), String> {
    run_ai_task_with_attachments(instruction, original_content, overrides, &[]).await
}

pub async fn run_ai_task_with_attachments(
    instruction: &str,
    original_content: &str,
    overrides: AiConfig,
    attachments: &[AiAttachment],
) -> Result<(String, String), String> {
    let saved = load_ai_config();
    let cfg = AiConfig {
        provider: if !overrides.provider.is_empty() {
            overrides.provider.to_lowercase()
        } else {
            saved.provider.to_lowercase()
        },
        custom_bin: if !overrides.custom_bin.is_empty() {
            overrides.custom_bin
        } else {
            saved.custom_bin
        },
        custom_args: if !overrides.custom_args.is_empty() {
            overrides.custom_args
        } else {
            saved.custom_args
        },
        exec_mode: if !overrides.exec_mode.is_empty() {
            overrides.exec_mode.to_lowercase()
        } else {
            saved.exec_mode.to_lowercase()
        },
        default_model: if !overrides.default_model.is_empty() {
            overrides.default_model
        } else {
            saved.default_model
        },
        agentic: overrides.agentic || saved.agentic,
    };

    let (attachment_blob, image_paths, extra_dirs) = prepare_attachments(attachments).await;
    let allow_files = !image_paths.is_empty() || !extra_dirs.is_empty();

    let chunks = split_content_chunks(original_content, CHUNK_THRESHOLD_BYTES);
    if chunks.len() <= 1 {
        let prompt = build_task_prompt_with_attachments(
            instruction,
            original_content,
            &attachment_blob,
            allow_files,
            cfg.agentic,
        );
        return dispatch_prompt(&prompt, &cfg, &image_paths, &extra_dirs).await;
    }

    let total = chunks.len();
    let limiter = Arc::new(Semaphore::new(MAX_CHUNK_CONCURRENCY));
    let futs = chunks.into_iter().enumerate().map(|(idx, chunk)| {
        let cfg_ref = &cfg;
        let att_ref = &attachment_blob;
        let imgs_ref = &image_paths;
        let dirs_ref = &extra_dirs;
        let limiter = Arc::clone(&limiter);
        async move {
            let _permit = limiter.acquire_owned().await.expect("semaphore open");
            let chunk_instruction = format!(
                "Part {} of {} of a Discord source. Apply the instruction below to this segment preserving 100% of facts, numbers, dates, names, caveats, and inline URLs.\n\nInstruction:\n{instruction}",
                idx + 1,
                total
            );
            let prompt = build_task_prompt_with_attachments(
                &chunk_instruction,
                &chunk,
                att_ref,
                allow_files,
                cfg_ref.agentic,
            );
            let (prov, out) = dispatch_prompt(&prompt, cfg_ref, imgs_ref, dirs_ref).await?;
            Ok::<(String, String), String>((
                prov,
                format!("=== Part {} of {} ===\n{}", idx + 1, total, out),
            ))
        }
    });
    let results = futures_util::future::try_join_all(futs).await?;
    let partials: Vec<String> = results.into_iter().map(|(_, o)| o).collect();

    let merged_source = partials.join("\n\n");
    let merge_instruction = format!(
        "Combine the following {total} sequential lossless parts into one cohesive, well-structured final response that strictly follows the main instruction below. Preserve 100% of facts, dates, names, numbers, caveats, and inline URLs across all parts without omitting details or duplicating identical points. Keep every link and media reference inline where discussed.\n\nMain instruction:\n{instruction}"
    );
    let final_prompt = build_task_prompt_with_attachments(
        &merge_instruction,
        &merged_source,
        &attachment_blob,
        allow_files,
        cfg.agentic,
    );
    dispatch_prompt(&final_prompt, &cfg, &image_paths, &extra_dirs).await
}

#[cfg(test)]
mod tests;
