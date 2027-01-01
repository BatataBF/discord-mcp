use std::env;
use std::path::Path;

use super::attachments::{agentic_ai_workdir, display_path};
use super::command::{run_exec, validate_model_name};
use super::AiConfig;

pub(super) fn is_t3_server_offline_error(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    [
        "econnrefused",
        "not running",
        "no running",
        "failed to connect",
        "server is not",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

pub(super) fn is_t3_missing_model_error(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    ["no default model", "modelselection"]
        .iter()
        .any(|needle| lower.contains(needle))
}

pub(super) fn format_t3_error(err: String) -> String {
    if is_t3_server_offline_error(&err) {
        "t3: T3 Code server is not running. Start T3 Code Desktop or run 't3 serve' and try again."
            .into()
    } else {
        format!("t3: {err}")
    }
}

pub(super) fn parse_t3_provider_model(
    model_field: &str,
) -> Result<(Option<String>, Option<String>), String> {
    let trimmed = validate_model_name(model_field)?;
    if let Some((prov, model)) = trimmed.split_once(':') {
        if prov.is_empty() || model.is_empty() {
            return Err("Invalid T3 provider:model specification".into());
        }
        let model = validate_model_name(model)?;
        return Ok((Some(prov.to_owned()), Some(model.to_owned())));
    }
    let env_prov = env::var("T3_PROVIDER").unwrap_or_default();
    let prov = validate_model_name(&env_prov)?;
    let env_model = env::var("T3_MODEL").unwrap_or_default();
    let model = if !trimmed.is_empty() {
        trimmed
    } else {
        validate_model_name(&env_model)?
    };
    Ok((
        (!prov.is_empty()).then(|| prov.to_owned()),
        (!model.is_empty()).then(|| model.to_owned()),
    ))
}

pub(super) fn parse_t3_advertised_model(msg: &str) -> Option<String> {
    let (_, tail) = msg.split_once("Advertised models:")?;
    tail.split([',', '\n', '\r'])
        .map(|part| part.trim().trim_end_matches('.'))
        .find(|part| !part.is_empty() && validate_model_name(part).is_ok())
        .map(str::to_owned)
}

pub(super) fn parse_t3_thread_output(raw: &str) -> Result<(Option<String>, String), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("empty output".into());
    }
    let parsed = serde_json::from_str::<serde_json::Value>(trimmed)
        .ok()
        .or_else(|| {
            trimmed
                .lines()
                .rev()
                .map(str::trim)
                .find(|line| line.starts_with('{'))
                .and_then(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        });
    let Some(val) = parsed else {
        return Ok((None, trimmed.to_owned()));
    };
    let thread_id = val["threadId"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if let Some(err) = val["error"].as_str().filter(|s| !s.is_empty()) {
        return Err(err.to_owned());
    }
    let reply = val["reply"].as_str().unwrap_or("").trim();
    if !reply.is_empty() {
        return Ok((thread_id, reply.to_owned()));
    }
    if val["status"].as_str() == Some("waiting") {
        return Err("thread is waiting for interactive input".into());
    }
    Err("empty reply".into())
}

fn push_unique_t3_provider(out: &mut Vec<String>, candidate: &str) {
    let trimmed = candidate.trim();
    if !trimmed.is_empty()
        && validate_model_name(trimmed).is_ok()
        && !out.iter().any(|existing| existing == trimmed)
    {
        out.push(trimmed.to_owned());
    }
}

pub(super) fn parse_t3_provider_candidates(
    tokens_json: Option<&str>,
    limits_json: Option<&str>,
) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(raw) = tokens_json {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) {
            if let Some(buckets) = val["buckets"].as_array() {
                for bucket in buckets {
                    if let Some(provider) = bucket["provider"].as_str() {
                        push_unique_t3_provider(&mut out, provider);
                    }
                }
            }
            if let Some(reqs) = val["accessRequests"].as_array() {
                for req in reqs {
                    if let Some(id) = req["instanceId"].as_str() {
                        push_unique_t3_provider(&mut out, id);
                    }
                    if let Some(driver) = req["driver"].as_str() {
                        push_unique_t3_provider(&mut out, driver);
                    }
                }
            }
        }
    }
    if let Some(raw) = limits_json {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) {
            if let Some(accounts) = val["accounts"].as_array() {
                for acct in accounts {
                    if let Some(driver) = acct["driver"].as_str() {
                        push_unique_t3_provider(&mut out, driver);
                    }
                }
            }
        }
    }
    for fallback in ["antigravity", "codex", "claudeAgent", "opencode", "kiro"] {
        push_unique_t3_provider(&mut out, fallback);
    }
    out
}

pub(super) fn parse_t3_usage_selection(tokens_json: &str) -> Option<(String, String)> {
    let val: serde_json::Value = serde_json::from_str(tokens_json).ok()?;
    let buckets = val["buckets"].as_array()?;
    let mut best: Option<(&str, String, String)> = None;
    for bucket in buckets {
        let prov = bucket["provider"].as_str().unwrap_or("").trim();
        let model = bucket["model"].as_str().unwrap_or("").trim();
        let day = bucket["day"].as_str().unwrap_or("").trim();
        if !prov.is_empty()
            && !model.is_empty()
            && validate_model_name(prov).is_ok()
            && validate_model_name(model).is_ok()
            && best
                .as_ref()
                .is_none_or(|(best_day, _, _)| day >= *best_day)
        {
            best = Some((day, prov.to_owned(), model.to_owned()));
        }
    }
    best.map(|(_, prov, model)| (prov, model))
}

pub(super) fn parse_t3_recent_selection(raw: &str) -> Option<(String, String)> {
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    let items = val.as_array().or_else(|| val["threads"].as_array())?;
    for item in items {
        let prov = item["providerInstanceId"]
            .as_str()
            .or_else(|| item["provider"].as_str())
            .unwrap_or("")
            .trim();
        let model = item["model"].as_str().unwrap_or("").trim();
        if !prov.is_empty()
            && !model.is_empty()
            && validate_model_name(prov).is_ok()
            && validate_model_name(model).is_ok()
        {
            return Some((prov.to_owned(), model.to_owned()));
        }
    }
    None
}

pub(super) fn build_t3_thread_start_args(
    project: &str,
    selection: Option<(&str, &str)>,
) -> Vec<String> {
    let mut args = vec![
        "thread".into(),
        "start".into(),
        "--log-level".into(),
        "error".into(),
        "--local".into(),
        "--wait".into(),
        "--json".into(),
        "--title".into(),
        "Discord MCP".into(),
    ];
    if let Some((provider, model)) = selection {
        args.push("--provider".into());
        args.push(provider.to_owned());
        args.push("--model".into());
        args.push(model.to_owned());
    }
    args.push(project.to_owned());
    args.push("-".into());
    args
}

async fn run_t3_thread_start(
    bin: &Path,
    project: &str,
    prompt: &str,
    selection: Option<(&str, &str)>,
    timeout_secs: u64,
    workdir: &Path,
) -> Result<(Option<String>, String), String> {
    let args = build_t3_thread_start_args(project, selection);
    let raw = run_exec(bin, &args, Some(prompt), timeout_secs, workdir).await?;
    parse_t3_thread_output(&raw)
}

async fn run_t3_with_provider(
    bin: &Path,
    project: &str,
    prompt: &str,
    provider: &str,
    preferred_model: Option<&str>,
    timeout_secs: u64,
    workdir: &Path,
) -> Result<(Option<String>, String), String> {
    let initial_model = preferred_model.unwrap_or("default");
    match run_t3_thread_start(
        bin,
        project,
        prompt,
        Some((provider, initial_model)),
        timeout_secs,
        workdir,
    )
    .await
    {
        Ok(res) => Ok(res),
        Err(err) if preferred_model.is_none() => {
            if let Some(advertised) = parse_t3_advertised_model(&err) {
                run_t3_thread_start(
                    bin,
                    project,
                    prompt,
                    Some((provider, &advertised)),
                    timeout_secs,
                    workdir,
                )
                .await
            } else {
                Err(err)
            }
        }
        Err(err) => Err(err),
    }
}

async fn discover_t3_providers(bin: &Path, workdir: &Path) -> Vec<String> {
    let tokens_args = vec![
        "usage".into(),
        "tokens".into(),
        "--log-level".into(),
        "error".into(),
    ];
    let limits_args = vec![
        "usage".into(),
        "limits".into(),
        "--log-level".into(),
        "error".into(),
    ];
    let (tokens_res, limits_res) = tokio::join!(
        run_exec(bin, &tokens_args, None, 10, workdir),
        run_exec(bin, &limits_args, None, 10, workdir),
    );
    parse_t3_provider_candidates(tokens_res.ok().as_deref(), limits_res.ok().as_deref())
}

async fn run_t3_with_discovered_providers(
    bin: &Path,
    project: &str,
    prompt: &str,
    preferred_model: Option<&str>,
    timeout_secs: u64,
    workdir: &Path,
) -> Result<(Option<String>, String), String> {
    let providers = discover_t3_providers(bin, workdir).await;
    let mut last_err = String::from("no configured T3 provider accepted the prompt");
    for prov in providers {
        match run_t3_with_provider(
            bin,
            project,
            prompt,
            &prov,
            preferred_model,
            timeout_secs,
            workdir,
        )
        .await
        {
            Ok(res) => return Ok(res),
            Err(err) => {
                if is_t3_server_offline_error(&err) {
                    return Err(err);
                }
                last_err = err;
            }
        }
    }
    Err(last_err)
}

async fn run_t3_fallback_selection(
    bin: &Path,
    project: &str,
    prompt: &str,
    timeout_secs: u64,
    workdir: &Path,
) -> Result<(Option<String>, String), String> {
    let list_args = vec![
        "thread".into(),
        "list".into(),
        "--log-level".into(),
        "error".into(),
        "--project".into(),
        project.to_owned(),
        "--json".into(),
    ];
    if let Some((prov, model)) = run_exec(bin, &list_args, None, 10, workdir)
        .await
        .ok()
        .and_then(|raw| parse_t3_recent_selection(&raw))
    {
        if let Ok(res) = run_t3_with_provider(
            bin,
            project,
            prompt,
            &prov,
            Some(&model),
            timeout_secs,
            workdir,
        )
        .await
        {
            return Ok(res);
        }
    }
    let tokens_args = vec![
        "usage".into(),
        "tokens".into(),
        "--log-level".into(),
        "error".into(),
    ];
    if let Some((prov, model)) = run_exec(bin, &tokens_args, None, 10, workdir)
        .await
        .ok()
        .and_then(|raw| parse_t3_usage_selection(&raw))
    {
        if let Ok(res) = run_t3_with_provider(
            bin,
            project,
            prompt,
            &prov,
            Some(&model),
            timeout_secs,
            workdir,
        )
        .await
        {
            return Ok(res);
        }
    }
    run_t3_with_discovered_providers(bin, project, prompt, None, timeout_secs, workdir).await
}

async fn ensure_t3_project(bin: &Path, workdir: &Path) -> Result<String, String> {
    if let Ok(explicit) = env::var("T3_PROJECT") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_owned());
        }
    }
    let project_dir = agentic_ai_workdir();
    let project = display_path(&project_dir);
    let args = vec![
        "project".into(),
        "add".into(),
        "--log-level".into(),
        "error".into(),
        "--title".into(),
        "Discord MCP".into(),
        project.clone(),
    ];
    if let Err(err) = run_exec(bin, &args, None, 15, workdir).await {
        if !err.to_ascii_lowercase().contains("already exists") {
            return Err(err);
        }
    }
    Ok(project)
}

pub(super) async fn run_t3_cli(
    bin: &Path,
    prompt: &str,
    cfg: &AiConfig,
    timeout_secs: u64,
    workdir: &Path,
) -> Result<(String, String), String> {
    let (explicit_prov, explicit_model) = parse_t3_provider_model(&cfg.default_model)?;
    let project = ensure_t3_project(bin, workdir)
        .await
        .map_err(format_t3_error)?;

    let result = if let Some(prov) = explicit_prov {
        run_t3_with_provider(
            bin,
            &project,
            prompt,
            &prov,
            explicit_model.as_deref(),
            timeout_secs,
            workdir,
        )
        .await
    } else if let Some(model) = explicit_model {
        run_t3_with_discovered_providers(bin, &project, prompt, Some(&model), timeout_secs, workdir)
            .await
    } else {
        match run_t3_thread_start(bin, &project, prompt, None, timeout_secs, workdir).await {
            Ok(res) => Ok(res),
            Err(err) if is_t3_missing_model_error(&err) => {
                run_t3_fallback_selection(bin, &project, prompt, timeout_secs, workdir).await
            }
            Err(err) => Err(err),
        }
    };

    let (thread_id, reply) = result.map_err(format_t3_error)?;
    if let Some(tid) = thread_id {
        let bin_owned = bin.to_path_buf();
        let workdir_owned = workdir.to_path_buf();
        tokio::spawn(async move {
            let settle_args = vec![
                "thread".into(),
                "settle".into(),
                "--log-level".into(),
                "error".into(),
                tid,
            ];
            let _ = run_exec(&bin_owned, &settle_args, None, 15, &workdir_owned).await;
        });
    }
    Ok(("T3 Code".into(), reply))
}
