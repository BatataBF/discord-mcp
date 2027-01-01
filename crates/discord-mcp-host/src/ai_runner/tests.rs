#[cfg(unix)]
use std::time::Duration;

use super::*;

#[test]
fn parses_quoted_templates() {
    assert_eq!(
        parse_arg_template("--print \"{prompt}\"", "hello world", ""),
        vec!["--print", "hello world"]
    );
    assert_eq!(
        parse_arg_template("-m {model} -p \"{prompt}\"", "hi", "sonnet"),
        vec!["-m", "sonnet", "-p", "hi"]
    );
    assert_eq!(parse_arg_template("-p", "hello", ""), vec!["-p", "hello"]);
    // Empty quoted arguments are preserved and {model} inside prompt is not re-expanded
    assert_eq!(
        parse_arg_template("--empty \"\" '' --p {prompt}", "literal {model}", "gpt"),
        vec!["--empty", "", "", "--p", "literal {model}"]
    );
}

#[tokio::test]
async fn explicit_missing_provider_does_not_fallback() {
    let _env_lock = crate::platform::ENV_LOCK.lock().await;
    let res = run_ai_task(
        "test",
        "hi",
        AiConfig {
            provider: "custom".into(),
            custom_bin: "/nonexistent/fake-binary-99999".into(),
            ..Default::default()
        },
    )
    .await;
    assert!(res.is_err());
}

#[tokio::test]
async fn rejects_incompatible_execution_modes_before_launch() {
    let _env_lock = crate::platform::ENV_LOCK.lock().await;
    let cfg = AiConfig {
        exec_mode: "stdin".into(),
        ..Default::default()
    };
    let err = run_single("gemini", "prompt", &cfg, &[], &[])
        .await
        .unwrap_err();
    assert!(err.contains("stdin mode"));
}

#[cfg(unix)]
#[tokio::test]
async fn custom_stdin_mode_round_trips_prompt() {
    use std::os::unix::fs::PermissionsExt;
    let _env_lock = crate::platform::ENV_LOCK.lock().await;
    let mut guard = crate::platform::EnvGuard::new();
    guard.set("DISCORD_BOT_TOKEN", "should-never-leak-to-ai");
    let path = std::env::temp_dir().join(format!("discord-mcp-test-{}.sh", uuid::Uuid::new_v4()));
    std::fs::write(&path, "#!/bin/sh\necho \"TOK:$DISCORD_BOT_TOKEN\"\ncat\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    let result = run_ai_task(
        "Reply with the final result",
        "sample message",
        AiConfig {
            provider: "custom".into(),
            custom_bin: path.to_string_lossy().into_owned(),
            exec_mode: "stdin".into(),
            ..Default::default()
        },
    )
    .await;
    let _ = std::fs::remove_file(&path);
    let (_, output) = result.unwrap();
    assert!(output.contains("sample message"));
    assert!(!output.contains("should-never-leak-to-ai"));
}

#[test]
fn builds_verified_cli_invocations_for_all_providers() {
    let cfg = AiConfig {
        default_model: "test-model".into(),
        ..Default::default()
    };

    let (_, agy_args, agy_stdin) =
        build_cli_invocation("antigravity", "hello", &cfg, None).unwrap();
    assert_eq!(
        agy_args,
        vec![
            "--disable-slash-commands",
            "--output-format",
            "text",
            "--model",
            "test-model",
            "--print",
            "hello"
        ]
    );
    assert!(agy_stdin.is_none());

    let (_, agy_default_args, _) =
        build_cli_invocation("antigravity", "hello", &AiConfig::default(), None).unwrap();
    assert_eq!(
        agy_default_args,
        vec![
            "--disable-slash-commands",
            "--output-format",
            "text",
            "--effort",
            "low",
            "--print",
            "hello"
        ]
    );

    let out_path = Path::new("/tmp/codex-out.txt");
    let (_, codex_args, codex_stdin) =
        build_cli_invocation("codex", "hello", &cfg, Some(out_path)).unwrap();
    assert_eq!(
        codex_args,
        vec![
            "exec",
            "--skip-git-repo-check",
            "--ephemeral",
            "--sandbox",
            "read-only",
            "-c",
            "approval_policy=\"never\"",
            "-o",
            "/tmp/codex-out.txt",
            "-m",
            "test-model"
        ]
    );
    assert_eq!(codex_stdin.as_deref(), Some("hello"));

    let (_, claude_args, claude_stdin) =
        build_cli_invocation("claude", "hello", &cfg, None).unwrap();
    assert_eq!(
        claude_args,
        vec![
            "--input-format",
            "text",
            "--output-format",
            "text",
            "--permission-mode",
            "dontAsk",
            "--no-session-persistence",
            "--model",
            "test-model",
            "-p",
        ]
    );
    assert_eq!(claude_stdin.as_deref(), Some("hello"));

    let (_, gemini_args, gemini_stdin) =
        build_cli_invocation("gemini", "hello", &cfg, None).unwrap();
    assert_eq!(gemini_args, vec!["-m", "test-model", "-p", ""]);
    assert_eq!(gemini_stdin.as_deref(), Some("hello"));

    let (_, opencode_args, opencode_stdin) =
        build_cli_invocation("opencode", "hello", &cfg, None).unwrap();
    assert_eq!(
        opencode_args,
        vec!["run", "--archived", "--auto", "-m", "test-model", "hello"]
    );
    assert!(opencode_stdin.is_none());

    let (_, cursor_args, cursor_stdin) =
        build_cli_invocation("cursor-cli", "hello", &cfg, None).unwrap();
    assert_eq!(
        cursor_args,
        vec![
            "-p",
            "--trust",
            "--output-format",
            "text",
            "--model",
            "test-model"
        ]
    );
    assert_eq!(cursor_stdin.as_deref(), Some("hello"));

    let (_, kiro_args, kiro_stdin) = build_cli_invocation("kiro", "hello", &cfg, None).unwrap();
    assert_eq!(
        kiro_args,
        vec!["chat", "--no-interactive", "--model", "test-model"]
    );
    assert_eq!(kiro_stdin.as_deref(), Some("hello"));

    let (ollama_label, ollama_args, ollama_stdin) =
        build_cli_invocation("ollama", "hello", &AiConfig::default(), None).unwrap();
    assert_eq!(ollama_label, "Ollama (llama3.2)");
    assert_eq!(ollama_args, vec!["run", "llama3.2"]);
    assert_eq!(ollama_stdin.as_deref(), Some("hello"));

    let orca_err = build_cli_invocation("orca", "hello", &cfg, None).unwrap_err();
    assert!(orca_err.contains("Orca Desktop"));
}

#[test]
fn windows_script_detection_and_quoting() {
    assert!(is_windows_script(Path::new("C:\\tools\\codex.cmd")));
    assert!(is_windows_script(Path::new("C:\\tools\\run.BAT")));
    assert!(is_windows_script(Path::new("C:\\tools\\script.ps1")));
    assert!(!is_windows_script(Path::new("C:\\tools\\codex.exe")));
    assert_eq!(windows_quote("plain"), "plain");
    assert_eq!(
        windows_quote("C:\\Program Files\\tool.cmd"),
        "\"C:\\Program Files\\tool.cmd\""
    );
    assert_eq!(windows_quote("say \"hi\""), "\"say \\\"hi\\\"\"");
    assert_eq!(windows_quote("a&b%c^d\ne"), "\"a&b%%c^^d e\"");
    assert_eq!(
        windows_quote("dir\\sub\\%var\\^x\\\""),
        "\"dir\\sub\\%%var\\^^x\\\\\\\"\""
    );
    assert_eq!(windows_quote("has space\\"), "\"has space\\\\\"");
    assert!(validate_model_name("").is_ok());
    assert!(validate_model_name("gpt-5").is_ok());
    assert!(validate_model_name("--evil").is_err());
    assert!(validate_model_name("bad model").is_err());
    assert!(validate_model_name(&"a".repeat(129)).is_err());
    assert_eq!(sanitize_attachment_name("`bad\nname`"), "badname");
    assert_eq!(sanitize_attachment_name("`\n`"), "file");
    assert_eq!(markdown_fence("plain"), "```");
    assert_eq!(markdown_fence("contains ``` fence"), "````");
    assert_eq!(display_path(Path::new(r"\\?\C:\test")), r"C:\test");
}

#[test]
fn splits_long_content_on_line_boundaries_without_loss() {
    let mut text = String::new();
    for i in 0..40 {
        text.push_str(&format!("[2026-12-25] user{i}: message payload line {i}\n"));
    }
    let chunks = split_content_chunks(&text, 300);
    assert!(chunks.len() > 2);
    for chunk in &chunks {
        assert!(chunk.len() <= 300);
    }
    assert_eq!(chunks.concat(), text);
}

#[tokio::test]
async fn covers_provider_discovery_aliases_config_and_file_classification() {
    let _env_guard = crate::platform::ENV_LOCK.lock().await;
    let providers = list_installed_providers();
    assert_eq!(providers.len(), ADAPTERS.len() + 1);
    for spec in ADAPTERS {
        assert!(!candidates_for(spec.name).is_empty());
    }
    assert_eq!(normalize_alias("agy"), "antigravity");
    assert_eq!(normalize_alias("claude-code"), "claude");
    assert_eq!(normalize_alias("t3-code"), "t3");
    assert_eq!(normalize_alias("t3code-desktop"), "t3-desktop");
    assert_eq!(normalize_alias("code"), "vscode");
    assert_eq!(normalize_alias("orca-ide"), "orca-desktop");
    assert_eq!(normalize_alias("cursor-agent"), "cursor-cli");

    assert_eq!(format_file_size(512), "512 B");
    assert_eq!(format_file_size(2048), "2.0 KB");
    assert_eq!(format_file_size(2 * 1024 * 1024), "2.0 MB");

    assert_eq!(
        classify_file_kind_and_mime(Path::new("a.png")),
        ("image", "image/png")
    );
    assert_eq!(
        classify_file_kind_and_mime(Path::new("a.jpg")),
        ("image", "image/jpeg")
    );
    assert_eq!(
        classify_file_kind_and_mime(Path::new("a.webp")),
        ("image", "image/webp")
    );
    assert_eq!(
        classify_file_kind_and_mime(Path::new("a.gif")),
        ("image", "image/gif")
    );
    assert_eq!(
        classify_file_kind_and_mime(Path::new("a.bmp")),
        ("image", "image/bmp")
    );
    assert_eq!(
        classify_file_kind_and_mime(Path::new("a.svg")),
        ("text", "image/svg+xml")
    );
    assert_eq!(
        classify_file_kind_and_mime(Path::new("a.pdf")),
        ("pdf", "application/pdf")
    );
    assert_eq!(
        classify_file_kind_and_mime(Path::new("a.rs")),
        ("text", "text/plain")
    );
    assert_eq!(
        classify_file_kind_and_mime(Path::new("a.bin")),
        ("file", "application/octet-stream")
    );

    let dir = env::temp_dir().join(format!("discord-mcp-aicfg-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&dir).unwrap();
    let mut env_guard = crate::platform::EnvGuard::new();
    env_guard.set("SUNBIRD_ORCA_CONFIG_DIR", &dir);
    let self_bin = env::current_exe().unwrap().to_string_lossy().into_owned();
    let cfg = AiConfig {
        provider: "claude".into(),
        custom_bin: self_bin.clone(),
        default_model: "sonnet".into(),
        agentic: true,
        ..Default::default()
    };
    save_ai_config(&cfg);
    let loaded = load_ai_config();
    assert_eq!(loaded.provider, "claude");
    assert_eq!(loaded.default_model, "sonnet");
    assert!(loaded.agentic);
    let with_custom = list_installed_providers();
    assert_eq!(
        with_custom
            .iter()
            .find(|p| p.name == "custom")
            .and_then(|p| p.bin.as_deref()),
        Some(self_bin.as_str())
    );

    // Additional alias, candidate, path, template, quoting, and chunking edge cases
    assert_eq!(normalize_alias("kiro-cli"), "kiro");
    assert!(candidates_for("unknown-provider").is_empty());
    env_guard.set("AGY_BIN", "   ");
    assert!(!candidates_for("antigravity").iter().any(|c| c == "   "));
    env_guard.remove("AGY_BIN");

    let non_exec = dir.join("plain.txt");
    fs::write(&non_exec, "hello").unwrap();
    assert!(!is_executable_file(&dir));
    #[cfg(unix)]
    assert!(!is_executable_file(&non_exec));
    assert!(find_in_path("").is_none());
    assert!(find_in_path(&self_bin).is_none());
    env_guard.remove("PATH");
    assert!(find_in_path("sh").is_none());
    assert!(resolve_provider_bin("custom", "sh").is_none());

    assert_eq!(
        parse_arg_template("\"don't\" 'say \"hi\"'  a\\b {prompt} \"trail\\", "p", "m"),
        vec!["don't", "say \"hi\"", "a\\b", "p", "trail"]
    );
    assert_eq!(
        parse_arg_template("--flag {model}", "p", "m1"),
        vec!["--flag", "m1", "p"]
    );
    assert_eq!(windows_quote(""), "\"\"");
    assert_eq!(utf8_prefix_str(&[0x80, 0x80, 0x80], 1), None);
    assert_eq!(utf8_prefix_str(b"", 1), Some(""));
    assert_eq!(split_content_chunks("hello", 0), vec!["hello"]);
    assert_eq!(split_content_chunks("🦀", 2), vec!["🦀"]);

    // CLI invocation variants for agentic, default codex, empty defaults, custom ollama, and unknown provider
    let (_, agy_agentic, _) = build_cli_invocation(
        "antigravity",
        "hello",
        &AiConfig {
            agentic: true,
            ..Default::default()
        },
        None,
    )
    .unwrap();
    assert!(agy_agentic.contains(&"medium".to_owned()));
    let (_, codex_default, codex_default_stdin) =
        build_cli_invocation("codex", "hello", &AiConfig::default(), None).unwrap();
    assert!(codex_default.contains(&"read-only".to_owned()));
    assert!(!codex_default.contains(&"-m".to_owned()));
    assert_eq!(codex_default_stdin.as_deref(), Some("hello"));
    let (_, cursor_empty, cursor_empty_stdin) =
        build_cli_invocation("cursor-cli", "hello", &AiConfig::default(), None).unwrap();
    assert_eq!(
        cursor_empty,
        vec!["-p", "--trust", "--output-format", "text"]
    );
    assert_eq!(cursor_empty_stdin.as_deref(), Some("hello"));
    assert_eq!(companion_cli("t3-desktop"), Some("t3"));
    assert_eq!(companion_cli("codex-desktop"), Some("codex"));
    assert_eq!(companion_cli("vscode"), None);
    assert_eq!(
        parse_t3_usage_selection(
            r#"{"buckets":[{"day":"2026-12-30","provider":"codex","model":"gpt-5"},{"day":"2026-12-31","provider":"antigravity","model":"gemini-4-neon"}]}"#
        ),
        Some(("antigravity".into(), "gemini-4-neon".into()))
    );
    let (_, gemini_empty, _) =
        build_cli_invocation("gemini", "hello", &AiConfig::default(), None).unwrap();
    assert_eq!(gemini_empty, vec!["-p", ""]);
    let (ollama_custom_label, ollama_custom_args, ollama_custom_stdin) = build_cli_invocation(
        "ollama",
        "hello",
        &AiConfig {
            default_model: "mistral".into(),
            ..Default::default()
        },
        None,
    )
    .unwrap();
    assert_eq!(ollama_custom_label, "Ollama (mistral)");
    assert_eq!(ollama_custom_args, vec!["run", "mistral"]);
    assert_eq!(ollama_custom_stdin.as_deref(), Some("hello"));
    assert!(build_cli_invocation("unknown", "hello", &AiConfig::default(), None).is_err());
    assert!(build_cli_invocation(
        "codex",
        "hello",
        &AiConfig {
            default_model: "--bad".into(),
            ..Default::default()
        },
        None,
    )
    .is_err());

    let mut dirs = Vec::new();
    push_parent_dir(&mut dirs, Path::new("/"));
    assert!(dirs.is_empty());

    drop(env_guard);
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[tokio::test]
async fn covers_attachments_prompt_modes_and_chunked_execution() {
    use std::os::unix::fs::PermissionsExt;
    let _env_lock = crate::platform::ENV_LOCK.lock().await;
    let mut env_guard = crate::platform::EnvGuard::new();
    let dir = env::temp_dir().join(format!("discord-mcp-aiatt-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&dir).unwrap();
    env_guard.set("SUNBIRD_ORCA_CONFIG_DIR", &dir);
    let allowed_base = crate::platform::download_dir();
    fs::create_dir_all(&allowed_base).unwrap();
    let txt = allowed_base.join("note.txt");
    let img = allowed_base.join("pic.png");
    let bin = allowed_base.join("raw.bin");
    fs::write(&txt, "hello text attachment").unwrap();
    fs::write(&img, b"\x89PNG\r\n\x1a\n").unwrap();
    fs::write(&bin, b"\x00\x01\x02\x03").unwrap();

    let (blob, imgs, dirs) = prepare_attachments(&[
        AiAttachment {
            path: txt.to_string_lossy().into(),
            name: "note.txt".into(),
            kind: String::new(),
        },
        AiAttachment {
            path: img.to_string_lossy().into(),
            name: "pic.png".into(),
            kind: String::new(),
        },
        AiAttachment {
            path: bin.to_string_lossy().into(),
            name: "raw.bin".into(),
            kind: String::new(),
        },
        AiAttachment {
            path: "/etc/passwd".into(),
            name: "outside.txt".into(),
            kind: String::new(),
        },
        AiAttachment {
            path: allowed_base.join("missing.txt").to_string_lossy().into(),
            name: String::new(),
            kind: String::new(),
        },
    ])
    .await;
    assert!(blob.contains("hello text attachment"));
    assert!(!blob.contains("outside.txt"));
    assert!(blob.contains("Attached image: pic.png"));
    assert!(blob.contains("Attached binary file: raw.bin"));
    assert_eq!(imgs.len(), 1);
    assert!(!dirs.is_empty());

    assert!(build_task_prompt_with_attachments("do x", "", "", false, true).contains("autonomous"));
    assert!(
        build_task_prompt_with_attachments("do x", "src", &blob, true, false)
            .contains("User-attached files")
    );

    // Chunked execution (> CHUNK_THRESHOLD_BYTES) with fast custom stdin script
    let script = dir.join("echo.sh");
    fs::write(&script, "#!/bin/sh\necho OK_CHUNK\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    let big = "line of discord chat content for chunking\n".repeat(3000);
    let (_, out) = run_ai_task_with_attachments(
        "Summarize",
        &big,
        AiConfig {
            provider: "custom".into(),
            custom_bin: script.to_string_lossy().into(),
            exec_mode: "stdin".into(),
            ..Default::default()
        },
        &[],
    )
    .await
    .unwrap();
    assert_eq!(out.trim(), "OK_CHUNK");

    // Custom argv mode, empty output error, non-zero exit error, invalid mode, desktop launch, fake codex
    let argv_script = dir.join("argv.sh");
    fs::write(&argv_script, "#!/bin/sh\necho \"ARG:$1\"\n").unwrap();
    fs::set_permissions(&argv_script, fs::Permissions::from_mode(0o700)).unwrap();
    let (_, argv_out) = run_single(
        "custom",
        "hello",
        &AiConfig {
            provider: "custom".into(),
            custom_bin: argv_script.to_string_lossy().into(),
            exec_mode: "cli".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .unwrap();
    assert_eq!(argv_out, "ARG:hello");

    let empty_script = dir.join("empty.sh");
    fs::write(&empty_script, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&empty_script, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(run_single(
        "custom",
        "hello",
        &AiConfig {
            provider: "custom".into(),
            custom_bin: empty_script.to_string_lossy().into(),
            exec_mode: "cli".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .is_err());

    let fail_script = dir.join("fail.sh");
    fs::write(&fail_script, "#!/bin/sh\necho boom >&2\nexit 2\n").unwrap();
    fs::set_permissions(&fail_script, fs::Permissions::from_mode(0o700)).unwrap();
    let fail_err = run_single(
        "custom",
        "hello",
        &AiConfig {
            provider: "custom".into(),
            custom_bin: fail_script.to_string_lossy().into(),
            exec_mode: "cli".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .unwrap_err();
    assert!(fail_err.contains("boom"));

    // Invalid exec_mode & desktop on cli provider
    assert!(run_single(
        "codex",
        "hi",
        &AiConfig {
            exec_mode: "bogus".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .is_err());
    assert!(run_single(
        "codex",
        "hi",
        &AiConfig {
            exec_mode: "desktop".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .is_err());
    let orca_single_err = run_single("orca", "hi", &AiConfig::default(), &[], &[])
        .await
        .unwrap_err();
    assert!(orca_single_err.contains("Orca Desktop"));

    // Desktop launch mode via custom script
    let (_, desk_msg) = run_single(
        "custom",
        "hi",
        &AiConfig {
            provider: "custom".into(),
            custom_bin: empty_script.to_string_lossy().into(),
            exec_mode: "desktop".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .unwrap();
    assert!(desk_msg.contains("Launched"));

    // Codex output-file flow via fake CODEX_BIN
    let fake_codex = dir.join("fake-codex.sh");
    fs::write(
            &fake_codex,
            "#!/bin/sh\nout=\"\"\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = \"-o\" ]; then out=\"$2\"; shift 2; continue; fi\n  shift\ndone\n[ -n \"$out\" ] && echo \"CODEX_FILE_OK\" > \"$out\"\n",
        )
        .unwrap();
    fs::set_permissions(&fake_codex, fs::Permissions::from_mode(0o700)).unwrap();
    env_guard.set("CODEX_BIN", &fake_codex);
    let (_, codex_res) = run_single("codex", "hi", &AiConfig::default(), &[], &[])
        .await
        .unwrap();
    assert_eq!(codex_res, "CODEX_FILE_OK");

    // Codex stdout fallback, empty output error, and exit failure
    let stdout_codex = dir.join("stdout-codex.sh");
    fs::write(&stdout_codex, "#!/bin/sh\necho CODEX_STDOUT_OK\n").unwrap();
    fs::set_permissions(&stdout_codex, fs::Permissions::from_mode(0o700)).unwrap();
    env_guard.set("CODEX_BIN", &stdout_codex);
    let (_, codex_stdout) = run_single("codex", "hi", &AiConfig::default(), &[], &[])
        .await
        .unwrap();
    assert_eq!(codex_stdout, "CODEX_STDOUT_OK");

    env_guard.set("CODEX_BIN", &empty_script);
    assert!(run_single("codex", "hi", &AiConfig::default(), &[], &[])
        .await
        .unwrap_err()
        .contains("empty output"));

    env_guard.set("CODEX_BIN", &fail_script);
    assert!(run_single("codex", "hi", &AiConfig::default(), &[], &[])
        .await
        .unwrap_err()
        .contains("codex:"));

    // Desktop auto mode with spec label, custom_args, and spawn failure (uses orca-desktop which has no headless CLI)
    env_guard.set("ORCA_DESKTOP_BIN", &empty_script);
    let (desk_label, desk_msg) = run_single(
        "orca-desktop",
        "hello",
        &AiConfig {
            exec_mode: "auto".into(),
            custom_args: "--prompt {prompt}".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .unwrap();
    assert_eq!(desk_label, "Orca [Desktop]");
    assert!(desk_msg.contains("Launched"));

    let broken_exec = dir.join("broken-exec.sh");
    fs::write(&broken_exec, "#!/nonexistent/interpreter-99999\n").unwrap();
    fs::set_permissions(&broken_exec, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(run_single(
        "custom",
        "hi",
        &AiConfig {
            provider: "custom".into(),
            custom_bin: broken_exec.to_string_lossy().into(),
            exec_mode: "desktop".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .is_err());

    // Custom stdin error and empty output, silent non-zero exit, spawn failure, timeout, and process error
    assert!(run_single(
        "custom",
        "hi",
        &AiConfig {
            provider: "custom".into(),
            custom_bin: fail_script.to_string_lossy().into(),
            exec_mode: "stdin".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .is_err());
    assert!(run_single(
        "custom",
        "hi",
        &AiConfig {
            provider: "custom".into(),
            custom_bin: empty_script.to_string_lossy().into(),
            exec_mode: "stdin".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .unwrap_err()
    .contains("custom(stdin): empty output"));

    let silent_fail = dir.join("silent-fail.sh");
    fs::write(&silent_fail, "#!/bin/sh\nexit 1\n").unwrap();
    fs::set_permissions(&silent_fail, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(run_exec(&silent_fail, &[], None, 10, &dir).await.is_err());
    assert!(
        run_exec(Path::new("/nonexistent/bin-99999"), &[], None, 10, &dir)
            .await
            .is_err()
    );
    let slow_script = dir.join("slow.sh");
    fs::write(&slow_script, "#!/bin/sh\nsleep 5\n").unwrap();
    fs::set_permissions(&slow_script, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        run_exec_with_timeout(&slow_script, &[], None, Duration::from_millis(50), &dir)
            .await
            .unwrap_err()
            .contains("Timed out")
    );
    assert!(
        interpret_exec_output(Path::new("x"), Err(std::io::Error::other("wait failed")))
            .unwrap_err()
            .contains("Process error:")
    );

    // Single-line multi-byte UTF-8 chunk splitting and escaped double quotes in argv templates
    let utf8_line = "🦀".repeat(12);
    let utf8_chunks = split_content_chunks(&utf8_line, 10);
    assert!(utf8_chunks.len() >= 4);
    assert_eq!(utf8_chunks.concat(), utf8_line);
    assert_eq!(
        parse_arg_template("--msg \"say \\\"hi\\\"\" {prompt}", "ok", ""),
        vec!["--msg", "say \"hi\"", "ok"]
    );

    // Agentic workdir (both XDG_CACHE_HOME set and fallback to HOME/.cache) and attachments
    env_guard.set("HOME", &dir);
    env_guard.remove("XDG_CACHE_HOME");
    env_guard.remove("LOCALAPPDATA");
    assert!(agentic_ai_workdir().starts_with(dir.join(".cache")));
    env_guard.set("XDG_CACHE_HOME", dir.join("cache"));
    let _ = agentic_ai_workdir();
    let att_root = crate::platform::download_dir();
    let sub_dir = att_root.join("sub");
    fs::create_dir_all(&sub_dir).unwrap();
    let img_file = att_root.join("pic.png");
    let img_file2 = att_root.join("pic2.png");
    fs::write(&img_file, b"\x89PNG\r\n\x1a\n1234").unwrap();
    fs::write(&img_file2, b"\x89PNG\r\n\x1a\n5678").unwrap();
    let bin_file = sub_dir.join("raw.bin");
    fs::write(&bin_file, b"abc\0def").unwrap();
    let bad_utf8 = sub_dir.join("bad-utf8.dat");
    fs::write(&bad_utf8, [0xffu8, 0xfe, 0xfd]).unwrap();
    let unreadable = att_root.join("unreadable.txt");
    fs::write(&unreadable, "secret").unwrap();
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o000)).unwrap();
    let big_txt = att_root.join("big.txt");
    // Put a multi-byte UTF-8 character across the 64 KiB boundary to cover boundary alignment
    let mut big_content = "a".repeat(64 * 1024 - 1);
    big_content.push_str("🦀extra");
    fs::write(&big_txt, big_content).unwrap();
    let pdf_file = att_root.join("doc.pdf");
    fs::write(&pdf_file, b"%PDF-1.4\n").unwrap();

    struct FailingAsyncRead;
    impl tokio::io::AsyncRead for FailingAsyncRead {
        fn poll_read(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
            _buf: &mut tokio::io::ReadBuf<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::task::Poll::Ready(Err(std::io::Error::other("read failed")))
        }
    }
    assert!(read_prefix(&mut FailingAsyncRead, 16).await.is_none());

    let orig_path = env::var_os("PATH")
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let shim_dir = dir.join("shims");
    fs::create_dir_all(&shim_dir).unwrap();
    let fake_pdf = shim_dir.join("pdftotext");
    fs::write(&fake_pdf, "#!/bin/sh\necho \"Extracted PDF Content\"\n").unwrap();
    fs::set_permissions(&fake_pdf, fs::Permissions::from_mode(0o700)).unwrap();
    env_guard.set("PATH", format!("{}:{}", shim_dir.display(), orig_path));

    let (att_sec, imgs, dirs_out) = prepare_attachments(&[
        AiAttachment {
            path: "".into(),
            name: "".into(),
            kind: "".into(),
        },
        AiAttachment {
            path: att_root.join("missing.txt").to_string_lossy().into(),
            name: "".into(),
            kind: "".into(),
        },
        AiAttachment {
            path: att_root.to_string_lossy().into(),
            name: "".into(),
            kind: "".into(),
        },
        AiAttachment {
            path: img_file.to_string_lossy().into(),
            name: "".into(),
            kind: "".into(),
        },
        AiAttachment {
            path: img_file2.to_string_lossy().into(),
            name: "".into(),
            kind: "".into(),
        },
        AiAttachment {
            path: pdf_file.to_string_lossy().into(),
            name: "".into(),
            kind: "".into(),
        },
        AiAttachment {
            path: bin_file.to_string_lossy().into(),
            name: "".into(),
            kind: "".into(),
        },
        AiAttachment {
            path: big_txt.to_string_lossy().into(),
            name: "".into(),
            kind: "".into(),
        },
    ])
    .await;
    assert!(att_sec.contains("Attached image: pic.png"));
    assert!(att_sec.contains("Extracted PDF Content"));
    assert!(att_sec.contains("truncated"));
    assert_eq!(imgs.len(), 2);
    assert_eq!(dirs_out.len(), 2);

    // Exec mode "cli" with an installed desktop provider returns an error instead of panicking
    let fake_desktop = dir.join("fake-vscode.sh");
    fs::write(&fake_desktop, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&fake_desktop, fs::Permissions::from_mode(0o700)).unwrap();
    env_guard.set("VSCODE_BIN", &fake_desktop);
    assert!(run_single(
        "vscode",
        "hi",
        &AiConfig {
            exec_mode: "cli".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .is_err());

    // Invalid UTF-8 and unreadable file fallback to binary attachment
    let (fallback_sec, _, _) = prepare_attachments(&[
        AiAttachment {
            path: bad_utf8.to_string_lossy().into(),
            name: "".into(),
            kind: "".into(),
        },
        AiAttachment {
            path: unreadable.to_string_lossy().into(),
            name: "".into(),
            kind: "".into(),
        },
    ])
    .await;
    assert!(fallback_sec.contains("Attached binary file: bad-utf8.dat"));
    assert!(fallback_sec.contains("Attached binary file: unreadable.txt"));
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o600)).unwrap();

    // Large PDF text output triggers truncation
    let big_pdf_text = dir.join("big-pdf.txt");
    fs::write(&big_pdf_text, "x".repeat(70 * 1024)).unwrap();
    fs::write(
        &fake_pdf,
        format!("#!/bin/sh\ncat \"{}\"\n", big_pdf_text.display()),
    )
    .unwrap();
    let (pdf_trunc_sec, _, _) = prepare_attachments(&[AiAttachment {
        path: pdf_file.to_string_lossy().into(),
        name: "doc.pdf".into(),
        kind: "pdf".into(),
    }])
    .await;
    assert!(pdf_trunc_sec.contains("truncated"));

    // PDF with whitespace-only output and failed extraction both fall back cleanly
    fs::write(&fake_pdf, "#!/bin/sh\necho '   '\n").unwrap();
    let (pdf_blank_sec, _, _) = prepare_attachments(&[AiAttachment {
        path: pdf_file.to_string_lossy().into(),
        name: "doc.pdf".into(),
        kind: "pdf".into(),
    }])
    .await;
    assert!(pdf_blank_sec.contains("Attached PDF: doc.pdf"));

    fs::write(&fake_pdf, "#!/bin/sh\nexit 1\n").unwrap();
    let (pdf_empty_sec, _, _) = prepare_attachments(&[AiAttachment {
        path: pdf_file.to_string_lossy().into(),
        name: "doc.pdf".into(),
        kind: "pdf".into(),
    }])
    .await;
    assert!(pdf_empty_sec.contains("Attached PDF: doc.pdf"));

    // Missing pdftotext executable in PATH falls back cleanly
    env_guard.set("PATH", "");
    let (pdf_missing_sec, _, _) = prepare_attachments(&[AiAttachment {
        path: pdf_file.to_string_lossy().into(),
        name: "doc.pdf".into(),
        kind: "pdf".into(),
    }])
    .await;
    assert!(pdf_missing_sec.contains("Attached PDF: doc.pdf"));
    env_guard.set("PATH", &orig_path);

    // Codex transient empty first turn retries once when non-agentic, and does not retry when agentic
    let marker = dir.join("codex-retry-marker");
    let retry_codex = dir.join("retry-codex.sh");
    fs::write(
            &retry_codex,
            format!(
                "#!/bin/sh\nout=\"\"\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = \"-o\" ]; then out=\"$2\"; shift 2; continue; fi\n  shift\ndone\nif [ ! -f \"{}\" ]; then\n  touch \"{}\"\n  exit 0\nfi\n[ -n \"$out\" ] && echo \"CODEX_RETRY_OK\" > \"$out\"\n",
                marker.display(),
                marker.display()
            ),
        )
        .unwrap();
    fs::set_permissions(&retry_codex, fs::Permissions::from_mode(0o700)).unwrap();
    env_guard.set("CODEX_BIN", &retry_codex);
    let (_, retry_res) = run_single("codex", "hi", &AiConfig::default(), &[], &[])
        .await
        .unwrap();
    assert_eq!(retry_res, "CODEX_RETRY_OK");
    // Agentic mode skips blind empty-output retry to avoid duplicating side effects
    let _ = fs::remove_file(&marker);
    assert!(run_single(
        "codex",
        "hi",
        &AiConfig {
            agentic: true,
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .unwrap_err()
    .contains("empty output"));
    // Invalid model rejected before invoking codex or custom
    assert!(run_single(
        "codex",
        "hi",
        &AiConfig {
            default_model: "--bad".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .is_err());
    // Direct run_single_with_bin mode checks and large-output draining
    assert!(run_single_with_bin(
        "codex",
        &empty_script,
        "hi",
        &AiConfig {
            exec_mode: "bogus".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .is_err());
    assert!(run_single_with_bin(
        "codex",
        &empty_script,
        "hi",
        &AiConfig {
            exec_mode: "stdin".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .is_err());
    assert!(run_single_with_bin(
        "codex",
        &empty_script,
        "hi",
        &AiConfig {
            exec_mode: "desktop".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .is_err());
    let loud_script = dir.join("loud.sh");
    fs::write(
        &loud_script,
        "#!/bin/sh\nhead -c 70000 /dev/zero | tr '\\0' 'x' >&2\necho OK\n",
    )
    .unwrap();
    fs::set_permissions(&loud_script, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(
        run_exec(&loud_script, &[], None, 10, &dir).await.unwrap(),
        "OK"
    );

    // Standard non-codex CLI execution via fake KIRO_CLI_BIN (success, failure, empty)
    let fake_kiro = dir.join("fake-kiro.sh");
    fs::write(&fake_kiro, "#!/bin/sh\ncat\n").unwrap();
    fs::set_permissions(&fake_kiro, fs::Permissions::from_mode(0o700)).unwrap();
    env_guard.set("KIRO_CLI_BIN", &fake_kiro);
    let (kiro_label, kiro_out) = run_single("kiro", "hello kiro", &AiConfig::default(), &[], &[])
        .await
        .unwrap();
    assert_eq!(kiro_label, "Kiro CLI");
    assert_eq!(kiro_out, "hello kiro");

    env_guard.set("KIRO_CLI_BIN", &fail_script);
    assert!(run_single("kiro", "hello", &AiConfig::default(), &[], &[])
        .await
        .is_err());
    env_guard.set("KIRO_CLI_BIN", &empty_script);
    assert!(run_single("kiro", "hello", &AiConfig::default(), &[], &[])
        .await
        .unwrap_err()
        .contains("kiro: empty output"));

    // dispatch_prompt in auto mode with and without custom_bin, plus deterministic missing/error aggregation
    let (auto_label, auto_out) = dispatch_prompt(
        "auto hello",
        &AiConfig {
            provider: "auto".into(),
            custom_bin: fake_kiro.to_string_lossy().into(),
            exec_mode: "stdin".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .unwrap();
    assert_eq!(auto_label, "fake-kiro.sh");
    assert_eq!(auto_out, "auto hello");

    let fake_agy = dir.join("fake-agy.sh");
    fs::write(&fake_agy, "#!/bin/sh\necho \"AGY_FALLBACK_OK\"\n").unwrap();
    fs::set_permissions(&fake_agy, fs::Permissions::from_mode(0o700)).unwrap();
    env_guard.set("AGY_BIN", &fake_agy);
    let (no_custom_label, _) = dispatch_prompt(
        "hi",
        &AiConfig {
            provider: "auto".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .unwrap();
    assert_eq!(no_custom_label, "Antigravity");

    assert!(dispatch_prompt_in_order(
        "hi",
        &AiConfig::default(),
        &[],
        &[],
        &["custom", "unknown-none"],
    )
    .await
    .unwrap_err()
    .contains("No AI provider executable found"));

    assert!(dispatch_prompt_in_order(
        "hi",
        &AiConfig {
            custom_bin: fail_script.to_string_lossy().into(),
            exec_mode: "cli".into(),
            ..Default::default()
        },
        &[],
        &[],
        &["unknown-none", "custom"],
    )
    .await
    .unwrap_err()
    .contains("boom"));

    // run_ai_task_with_attachments override branches, image attachment, chunk error, and merge error
    env_guard.set("SUNBIRD_ORCA_CONFIG_DIR", &dir);
    save_ai_config(&AiConfig {
        provider: "antigravity".into(),
        ..Default::default()
    });
    let (_, saved_prov_out) = run_ai_task_with_attachments(
        "Explain",
        "short",
        AiConfig {
            provider: String::new(),
            custom_args: "--flag".into(),
            default_model: "m1".into(),
            agentic: true,
            ..Default::default()
        },
        &[AiAttachment {
            path: img_file.to_string_lossy().into(),
            name: "pic.png".into(),
            kind: String::new(),
        }],
    )
    .await
    .unwrap();
    assert_eq!(saved_prov_out, "AGY_FALLBACK_OK");

    let (_, bin_att_out) = run_ai_task_with_attachments(
        "Inspect",
        "short",
        AiConfig {
            provider: "antigravity".into(),
            ..Default::default()
        },
        &[AiAttachment {
            path: bin_file.to_string_lossy().into(),
            name: "raw.bin".into(),
            kind: String::new(),
        }],
    )
    .await
    .unwrap();
    assert_eq!(bin_att_out, "AGY_FALLBACK_OK");

    // Chunk failure in run_ai_task_with_attachments
    assert!(run_ai_task_with_attachments(
        "Summarize",
        &big,
        AiConfig {
            provider: "custom".into(),
            custom_bin: fail_script.to_string_lossy().into(),
            exec_mode: "stdin".into(),
            ..Default::default()
        },
        &[],
    )
    .await
    .is_err());

    // Merge failure after chunks succeed
    let merge_fail_script = dir.join("merge-fail.sh");
    fs::write(
            &merge_fail_script,
            "#!/bin/sh\ninp=$(cat)\ncase \"$inp\" in\n  *\"Combine the following\"*) echo merge-boom >&2; exit 1 ;;\n  *) echo PART_OK ;;\nesac\n",
        )
        .unwrap();
    fs::set_permissions(&merge_fail_script, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(run_ai_task_with_attachments(
        "Summarize",
        &big,
        AiConfig {
            provider: "custom".into(),
            custom_bin: merge_fail_script.to_string_lossy().into(),
            exec_mode: "stdin".into(),
            ..Default::default()
        },
        &[],
    )
    .await
    .unwrap_err()
    .contains("merge-boom"));

    // Serde default_auto, single quotes and {model} in parse_arg_template, image/extra_dirs CLI flags, auto fallback
    let deserialized: AiConfig = serde_json::from_str("{}").unwrap();
    assert_eq!(deserialized.provider, "auto");
    assert_eq!(
        parse_arg_template("--m '{model}' 'say {prompt}'", "hi", "m1"),
        vec!["--m", "m1", "say hi"]
    );
    let imgs_slice = vec![img_file.clone()];
    let dirs_slice = vec![dir.clone()];
    for prov in ["antigravity", "codex", "claude", "opencode"] {
        let (_, args, _) = build_cli_invocation_with_files(
            prov,
            "prompt",
            &AiConfig::default(),
            None,
            &imgs_slice,
            &dirs_slice,
        )
        .unwrap();
        assert!(!args.is_empty());
    }
    let (fb_label, fb_out) = dispatch_prompt(
        "hi",
        &AiConfig {
            provider: "auto".into(),
            custom_bin: fail_script.to_string_lossy().into(),
            exec_mode: "cli".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .unwrap();
    assert_eq!(fb_label, "Antigravity");
    assert_eq!(fb_out, "AGY_FALLBACK_OK");

    drop(env_guard);
    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn covers_t3_cli_helpers_and_parsing() {
    let _env_lock = crate::platform::ENV_LOCK.lock().await;
    let mut env_guard = crate::platform::EnvGuard::new();
    env_guard.remove("T3_PROVIDER");
    env_guard.remove("T3_MODEL");

    assert!(is_t3_server_offline_error("Error: ECONNREFUSED 127.0.0.1"));
    assert!(!is_t3_server_offline_error("model rejected"));
    assert!(is_t3_missing_model_error(
        "Pass modelSelection: the project has no default model."
    ));
    assert!(!is_t3_missing_model_error("quota exceeded"));
    assert!(format_t3_error("server is not running".into()).contains("t3 serve"));
    assert_eq!(format_t3_error("boom".into()), "t3: boom");

    assert_eq!(parse_t3_provider_model("").unwrap(), (None, None));
    assert_eq!(
        parse_t3_provider_model("codex:gpt-5").unwrap(),
        (Some("codex".into()), Some("gpt-5".into()))
    );
    assert!(parse_t3_provider_model(":gpt-5").is_err());
    assert!(parse_t3_provider_model("codex:").is_err());
    assert!(parse_t3_provider_model("--bad:gpt-5").is_err());
    assert!(parse_t3_provider_model("codex:--bad").is_err());
    assert!(parse_t3_provider_model("--bad").is_err());
    assert_eq!(
        parse_t3_provider_model("gpt-5").unwrap(),
        (None, Some("gpt-5".into()))
    );
    env_guard.set("T3_PROVIDER", "antigravity");
    env_guard.set("T3_MODEL", "gemini-flash");
    assert_eq!(
        parse_t3_provider_model("").unwrap(),
        (Some("antigravity".into()), Some("gemini-flash".into()))
    );
    assert_eq!(
        parse_t3_provider_model("custom-m").unwrap(),
        (Some("antigravity".into()), Some("custom-m".into()))
    );
    env_guard.set("T3_PROVIDER", "--bad");
    assert!(parse_t3_provider_model("").is_err());
    env_guard.set("T3_PROVIDER", "");
    env_guard.set("T3_MODEL", "--bad");
    assert!(parse_t3_provider_model("").is_err());
    env_guard.remove("T3_PROVIDER");
    env_guard.remove("T3_MODEL");

    assert_eq!(
        parse_t3_advertised_model("Model default not found. Advertised models: m1, m2."),
        Some("m1".into())
    );
    assert_eq!(
        parse_t3_advertised_model("Advertised models: --bad, good-model."),
        Some("good-model".into())
    );
    assert_eq!(parse_t3_advertised_model("unrelated error"), None);
    assert_eq!(parse_t3_advertised_model("Advertised models:   "), None);

    assert!(parse_t3_thread_output("   ").is_err());
    assert_eq!(
        parse_t3_thread_output("plain reply text").unwrap(),
        (None, "plain reply text".into())
    );
    assert_eq!(
            parse_t3_thread_output(
                "[INFO] boot\n{\"threadId\":\"th-1\",\"status\":\"completed\",\"reply\":\"Hello!\",\"error\":null}"
            )
            .unwrap(),
            (Some("th-1".into()), "Hello!".into())
        );
    assert_eq!(
        parse_t3_thread_output("{\"threadId\":\"\",\"reply\":\"NoId\"}").unwrap(),
        (None, "NoId".into())
    );
    assert_eq!(
        parse_t3_thread_output("{\"threadId\":\"th-2\",\"error\":\"bad key\"}").unwrap_err(),
        "bad key"
    );
    assert!(
        parse_t3_thread_output("{\"status\":\"waiting\",\"reply\":\"\"}")
            .unwrap_err()
            .contains("waiting")
    );
    assert!(
        parse_t3_thread_output("{\"status\":\"completed\",\"reply\":\"\"}")
            .unwrap_err()
            .contains("empty reply")
    );

    let cands = parse_t3_provider_candidates(
        Some(
            r#"{"accessRequests":[{"instanceId":"antigravity_2","driver":"antigravity"},{"instanceId":"--bad","driver":""},{}]}"#,
        ),
        Some(r#"{"accounts":[{"driver":"codex"},{}]}"#),
    );
    assert_eq!(cands[0], "antigravity_2");
    assert_eq!(cands[1], "antigravity");
    assert_eq!(cands[2], "codex");
    let fallback_only = parse_t3_provider_candidates(Some("not-json"), Some("{}"));
    assert_eq!(fallback_only[0], "antigravity");
    assert_eq!(parse_t3_provider_candidates(None, None)[0], "antigravity");
    assert_eq!(
        parse_t3_provider_candidates(Some("{}"), Some("bad"))[0],
        "antigravity"
    );

    assert_eq!(
        parse_t3_recent_selection(
            r#"[{"providerInstanceId":"","model":""},{"provider":"codex","model":""},{"providerInstanceId":"--bad","model":"m"},{"provider":"codex","model":"gpt-5"}]"#
        ),
        Some(("codex".into(), "gpt-5".into()))
    );
    assert_eq!(
        parse_t3_recent_selection(
            r#"{"threads":[{"providerInstanceId":"antigravity","model":"g3"}]}"#
        ),
        Some(("antigravity".into(), "g3".into()))
    );
    assert_eq!(parse_t3_recent_selection("not-json"), None);
    assert_eq!(parse_t3_recent_selection("{}"), None);
    assert_eq!(
        parse_t3_recent_selection(r#"[{"provider":"codex","model":"--bad"}]"#),
        None
    );

    let base_args = build_t3_thread_start_args("proj-1", None);
    assert!(base_args.contains(&"--wait".to_owned()));
    assert!(!base_args.contains(&"--provider".to_owned()));
    let sel_args = build_t3_thread_start_args("proj-1", Some(("codex", "gpt-5")));
    assert!(sel_args.contains(&"--provider".to_owned()));
    assert!(sel_args.contains(&"gpt-5".to_owned()));
}

#[cfg(unix)]
#[tokio::test]
async fn covers_t3_cli_end_to_end_flows() {
    use std::os::unix::fs::PermissionsExt;
    let _env_lock = crate::platform::ENV_LOCK.lock().await;
    let mut env_guard = crate::platform::EnvGuard::new();
    let dir = env::temp_dir().join(format!("discord-mcp-t3cli-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&dir).unwrap();
    env_guard.set("SUNBIRD_ORCA_CONFIG_DIR", &dir);
    env_guard.set("XDG_CACHE_HOME", dir.join("cache"));
    env_guard.remove("T3_PROVIDER");
    env_guard.remove("T3_MODEL");
    env_guard.remove("T3_PROJECT");

    let settled_marker = dir.join("settled.txt");
    let mode_file = dir.join("mode.txt");
    let fake_t3 = dir.join("fake-t3.sh");
    fs::write(
            &fake_t3,
            format!(
                r#"#!/bin/sh
mode=$(cat "{mode}" 2>/dev/null || echo "direct")
cmd="$1 $2"
case "$cmd" in
  "project add")
    if [ "$mode" = "already" ]; then
      echo "An active project already exists for this path." >&2
      exit 1
    elif [ "$mode" = "proj_offline" ]; then
      echo "Error: ECONNREFUSED" >&2
      exit 1
    fi
    echo "Added project p1"
    exit 0
    ;;
  "usage tokens")
    echo '{{"accessRequests":[{{"instanceId":"provA","driver":"provA"}}]}}'
    exit 0
    ;;
  "usage limits")
    echo '{{"accounts":[{{"driver":"provB"}}]}}'
    exit 0
    ;;
  "thread list")
    if [ "$mode" = "recent_ok" ]; then
      echo '[{{"providerInstanceId":"recentP","model":"recentM"}}]'
    elif [ "$mode" = "recent_fail" ]; then
      echo '[{{"providerInstanceId":"badRecent","model":"badM"}}]'
    else
      echo '[]'
    fi
    exit 0
    ;;
  "thread settle")
    echo "$5" > "{settled}"
    exit 0
    ;;
  "thread start")
    cat >/dev/null
    prov=""
    model=""
    while [ $# -gt 0 ]; do
      case "$1" in
        --provider) prov="$2"; shift 2 ;;
        --model) model="$2"; shift 2 ;;
        *) shift ;;
      esac
    done
    if [ "$mode" = "direct" ] || [ "$mode" = "already" ]; then
      echo '{{"threadId":"th-ok","status":"completed","reply":"T3_DIRECT_OK","error":null}}'
      exit 0
    elif [ "$mode" = "direct_err" ]; then
      echo "fatal run failure" >&2
      exit 1
    elif [ "$mode" = "offline_discover" ]; then
      if [ -z "$prov" ]; then
        echo "Pass modelSelection: the project has no default model." >&2
        exit 1
      fi
      echo "Error: server is not running" >&2
      exit 1
    elif [ "$mode" = "all_fail" ]; then
      if [ -z "$prov" ]; then
        echo "Pass modelSelection: the project has no default model." >&2
        exit 1
      fi
      echo "quota exhausted for $prov" >&2
      exit 1
    elif [ "$mode" = "recent_ok" ]; then
      if [ "$prov" = "recentP" ] && [ "$model" = "recentM" ]; then
        echo '{{"threadId":"","status":"completed","reply":"T3_RECENT_OK","error":null}}'
        exit 0
      fi
      echo "Pass modelSelection: the project has no default model." >&2
      exit 1
    elif [ "$mode" = "recent_fail" ] || [ "$mode" = "discover" ]; then
      if [ -z "$prov" ]; then
        echo "Pass modelSelection: the project has no default model." >&2
        exit 1
      fi
      if [ "$prov" = "badRecent" ]; then
        echo "stale provider" >&2
        exit 1
      fi
      if [ "$prov" = "provA" ] && [ "$model" = "default" ]; then
        echo "Model default is not advertised by provider provA. Advertised models: auto-m1, auto-m2." >&2
        exit 1
      fi
      if [ "$prov" = "provA" ] && [ "$model" = "auto-m1" ]; then
        echo '{{"threadId":"th-disc","status":"completed","reply":"T3_DISCOVERED_OK","error":null}}'
        exit 0
      fi
      if [ "$prov" = "provA" ] && [ "$model" = "picked-m" ]; then
        echo '{{"threadId":"th-pick","status":"completed","reply":"T3_MODEL_OK","error":null}}'
        exit 0
      fi
      echo "unsupported combo $prov:$model" >&2
      exit 1
    fi
    exit 1
    ;;
esac
exit 1
"#,
                mode = mode_file.display(),
                settled = settled_marker.display()
            ),
        )
        .unwrap();
    fs::set_permissions(&fake_t3, fs::Permissions::from_mode(0o700)).unwrap();
    env_guard.set("T3_BIN", &fake_t3);

    // 1. Direct project-default success + async thread settle verification
    fs::write(&mode_file, "direct").unwrap();
    let (label, reply) = run_single("t3", "hello", &AiConfig::default(), &[], &[])
        .await
        .unwrap();
    assert_eq!(label, "T3 Code");
    assert_eq!(reply, "T3_DIRECT_OK");
    for _ in 0..20 {
        if settled_marker.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(fs::read_to_string(&settled_marker).unwrap().trim(), "th-ok");

    // 2. Project already exists is treated as success
    fs::write(&mode_file, "already").unwrap();
    let (_, reply2) = run_single("t3", "hello", &AiConfig::default(), &[], &[])
        .await
        .unwrap();
    assert_eq!(reply2, "T3_DIRECT_OK");

    // 3. Project add failure (offline server) returns actionable message
    fs::write(&mode_file, "proj_offline").unwrap();
    assert!(run_single("t3", "hello", &AiConfig::default(), &[], &[])
        .await
        .unwrap_err()
        .contains("t3 serve"));

    // 4. Explicit T3_PROJECT skips project add and covers direct non-model error
    env_guard.set("T3_PROJECT", "explicit-proj-id");
    fs::write(&mode_file, "direct_err").unwrap();
    assert!(run_single("t3", "hello", &AiConfig::default(), &[], &[])
        .await
        .unwrap_err()
        .contains("fatal run failure"));

    // 5. Missing default model -> recent thread selection succeeds
    fs::write(&mode_file, "recent_ok").unwrap();
    let (_, recent_reply) = run_single("t3", "hello", &AiConfig::default(), &[], &[])
        .await
        .unwrap();
    assert_eq!(recent_reply, "T3_RECENT_OK");

    // 6. Missing default model -> stale recent fails -> discovers provA -> advertised auto-m1
    fs::write(&mode_file, "recent_fail").unwrap();
    let (_, disc_reply) = run_single("t3", "hello", &AiConfig::default(), &[], &[])
        .await
        .unwrap();
    assert_eq!(disc_reply, "T3_DISCOVERED_OK");

    // 7. Missing default model with empty thread list -> discovers provA
    fs::write(&mode_file, "discover").unwrap();
    let (_, disc2) = run_single("t3", "hello", &AiConfig::default(), &[], &[])
        .await
        .unwrap();
    assert_eq!(disc2, "T3_DISCOVERED_OK");

    // 8. Explicit provider:model and model-only discovery
    let (_, explicit_pm) = run_single(
        "t3",
        "hello",
        &AiConfig {
            default_model: "provA:picked-m".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .unwrap();
    assert_eq!(explicit_pm, "T3_MODEL_OK");
    let (_, model_only) = run_single(
        "t3",
        "hello",
        &AiConfig {
            default_model: "picked-m".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .unwrap();
    assert_eq!(model_only, "T3_MODEL_OK");
    // Explicit provider:model fails directly without re-probing advertised models
    assert!(run_single(
        "t3",
        "hello",
        &AiConfig {
            default_model: "provA:wrong-m".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .is_err());
    // Invalid provider:model rejected before launch
    assert!(run_single(
        "t3",
        "hello",
        &AiConfig {
            default_model: ":bad".into(),
            ..Default::default()
        },
        &[],
        &[],
    )
    .await
    .is_err());

    // 9. Discovery aborts early on offline error and aggregates failure when all fail
    fs::write(&mode_file, "offline_discover").unwrap();
    assert!(run_single("t3", "hello", &AiConfig::default(), &[], &[])
        .await
        .unwrap_err()
        .contains("t3 serve"));
    fs::write(&mode_file, "all_fail").unwrap();
    assert!(run_single("t3", "hello", &AiConfig::default(), &[], &[])
        .await
        .unwrap_err()
        .contains("quota exhausted"));

    // 10. Whitespace-only T3_PROJECT falls back to default managed project dir
    env_guard.set("T3_PROJECT", "   ");
    fs::write(&mode_file, "already").unwrap();
    let (_, blank_proj_reply) = run_single("t3", "hello", &AiConfig::default(), &[], &[])
        .await
        .unwrap();
    assert_eq!(blank_proj_reply, "T3_DIRECT_OK");
    env_guard.remove("T3_PROJECT");
    drop(env_guard);
    let _ = fs::remove_dir_all(&dir);
}
