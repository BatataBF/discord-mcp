use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::*;
use std::pin::Pin;
use std::task::{Context, Poll};

struct FailingReader;

impl tokio::io::AsyncRead for FailingReader {
    fn poll_read(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        _buf: &mut tokio::io::ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Poll::Ready(Err(std::io::Error::other("simulated read failure")))
    }
}

#[test]
fn snowflake_and_encoding_validation() {
    assert!(is_snowflake("123456789012345678"));
    assert!(!is_snowflake("1234"));
    assert!(!is_snowflake("123456789012345abc"));
    assert_eq!(hex_encode(&[0x0a, 0xff]), "0aff");
    assert_eq!(pct_encode("a-z_0.9~ /?%"), "a-z_0.9~%20%2F%3F%25");
    assert_ne!(random_u64(), 0);
}

#[test]
fn readonly_sql_validation_blocks_abuse_and_allows_benign_literals() {
    assert!(is_safe_readonly_sql("SELECT id, name FROM guilds LIMIT 10"));
    assert!(is_safe_readonly_sql(
        "SELECT k, v FROM messages WHERE v LIKE '%update%''release%'"
    ));
    assert!(!is_safe_readonly_sql(""));
    assert!(!is_safe_readonly_sql("SELECT 'unterminated"));
    assert!(!is_safe_readonly_sql("SELECT 1; DROP TABLE users"));
    assert!(!is_safe_readonly_sql("SELECT 1 -- comment"));
    assert!(!is_safe_readonly_sql("SELECT /* c */ 1"));
    assert!(!is_safe_readonly_sql("SELECT \x00 1"));
    assert!(!is_safe_readonly_sql("DELETE FROM messages"));
    assert!(!is_safe_readonly_sql("SELECT name FROM sqlite_master"));
    assert!(!is_safe_readonly_sql(
        "SELECT * FROM pragma_table_info('users')"
    ));
    assert!(!is_safe_readonly_sql(
            "SELECT * FROM (WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM c) SELECT x FROM c)"
        ));
    assert!(!is_safe_readonly_sql("SELECT zeroblob(100000000)"));
    assert!(!is_safe_readonly_sql("SELECT randomblob(100000000)"));
}

#[test]
fn bridge_url_rejects_remote_hosts_and_bad_parts() {
    assert!(is_loopback_http_url("http://127.0.0.1:7842"));
    assert!(is_loopback_http_url("http://localhost"));
    assert!(is_loopback_http_url("http://[::1]:7842"));
    assert!(!is_loopback_http_url("not a url"));
    assert!(!is_loopback_http_url("https://127.0.0.1:7842"));
    assert!(!is_loopback_http_url("http://127.0.0.1:0"));
    assert!(!is_loopback_http_url("http://127.0.0.1:7842/extra"));
    assert!(!is_loopback_http_url("http://127.0.0.1:7842/?q=1"));
    assert!(!is_loopback_http_url("http://127.0.0.1:7842/#frag"));
    assert!(!is_loopback_http_url("http://user@127.0.0.1:7842"));
    assert!(!is_loopback_http_url("http://192.168.1.10:7842"));
}

#[test]
fn path_boundary_rejects_empty_base_and_dangling_symlinks() {
    let base = env::temp_dir().join(format!("discord-mcp-boundary-{}", random_u64()));
    fs::create_dir_all(&base).unwrap();
    assert!(is_path_inside(&base, &base));
    assert!(is_path_inside(&base, &base.join("a.txt")));
    assert!(!is_path_inside(Path::new(""), &base));
    assert!(!is_path_inside(&base, &env::temp_dir().join("outside.txt")));
    assert_eq!(
        normalize_lexical(Path::new("./alpha/../beta")),
        PathBuf::from("beta")
    );
    assert_eq!(
        resolve_nonexistent(Path::new("no-such-rel-dir/leaf.txt")),
        PathBuf::from("no-such-rel-dir/leaf.txt")
    );
    let escape = base.join("..").join("..").join("etc").join("passwd");
    assert!(validate_path_inside(std::slice::from_ref(&base), &escape.to_string_lossy()).is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let dangling_abs = base.join("dangling-abs");
        symlink("/nonexistent-outside-target/secret", &dangling_abs).unwrap();
        assert!(
            validate_path_inside(std::slice::from_ref(&base), &dangling_abs.to_string_lossy())
                .is_err()
        );

        let dangling_rel = base.join("dangling-rel");
        symlink("../../nonexistent-outside-rel", &dangling_rel).unwrap();
        assert!(
            validate_path_inside(std::slice::from_ref(&base), &dangling_rel.to_string_lossy())
                .is_err()
        );
    }
    fn failing_cwd() -> std::io::Result<PathBuf> {
        Err(std::io::Error::other("cwd unavailable"))
    }
    assert!(
        validate_path_inside_with(std::slice::from_ref(&base), "relative.txt", failing_cwd)
            .is_err()
    );
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn write_secret_file_creates_replaces_and_handles_errors() {
    let dir = env::temp_dir().join(format!("discord-mcp-secret-{}", random_u64()));
    let path = dir.join("bridge.token");
    write_secret_file(&path, "first-secret\n");
    assert_eq!(fs::read_to_string(&path).unwrap(), "first-secret\n");
    write_secret_file(&path, "second-secret\n");
    assert_eq!(fs::read_to_string(&path).unwrap(), "second-secret\n");

    // Root path has no parent directory
    assert!(try_write_secret_file(Path::new("/"), "x").is_err());
    write_secret_file(Path::new("/"), "x");
    // Creating parent under a regular file fails
    assert!(try_write_secret_file(&path.join("nested").join("tok"), "x").is_err());
    // Renaming a file over an existing directory fails and removes the temp file
    let target_dir = dir.join("existing-dir");
    fs::create_dir_all(&target_dir).unwrap();
    assert!(try_write_secret_file(&target_dir, "x").is_err());

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn covers_platform_capabilities_dirs_token_http_and_bounded_reads() {
    let _env_lock = ENV_LOCK.lock().await;
    let mut guard = EnvGuard::new();

    let caps = platform_capabilities_async().await;
    assert_eq!(caps.bridge_version, BRIDGE_VERSION);
    assert!(!caps.config_dir.is_empty());
    assert!(!caps.audio_dir.is_empty());
    assert!(!caps.video_dir.is_empty());
    assert!(!caps.download_dir.is_empty());

    let tmp = env::temp_dir().join(format!("discord-mcp-plat-{}", random_u64()));
    fs::create_dir_all(&tmp).unwrap();

    // Exercise XDG user-dirs.dirs with empty, $HOME, relative, and valid entries
    let xdg_with_file = tmp.join("xdg-present");
    fs::create_dir_all(&xdg_with_file).unwrap();
    fs::write(
            xdg_with_file.join("user-dirs.dirs"),
            "XDG_DOWNLOAD_DIR=\"$HOME/Downloads\"\nXDG_PICTURES_DIR=\"/tmp/custom-pics\"\nXDG_MUSIC_DIR=\"\"\nXDG_VIDEOS_DIR=\"$HOME\"\nXDG_DOCUMENTS_DIR=\"relative/path\"\n",
        )
        .unwrap();
    guard.set("XDG_CONFIG_HOME", &xdg_with_file);
    #[cfg(unix)]
    guard.set("XDG_RUNTIME_DIR", &tmp);
    let dirs = allowed_user_dirs();
    assert!(dirs.contains(&audio_dir()));
    assert!(dirs.contains(&video_dir()));
    assert!(dirs.contains(&download_dir()));
    assert!(!dirs.contains(&PathBuf::from("")));
    assert!(!dirs.contains(&PathBuf::from("/")));
    #[cfg(target_os = "linux")]
    assert!(dirs.contains(&PathBuf::from("/tmp/custom-pics")));

    let xdg_empty = tmp.join("xdg-missing");
    fs::create_dir_all(&xdg_empty).unwrap();
    guard.set("XDG_CONFIG_HOME", &xdg_empty);
    #[cfg(unix)]
    guard.remove("XDG_RUNTIME_DIR");
    assert!(allowed_user_dirs().contains(&audio_dir()));

    // Exercise default home_dir fallback when the platform home variable is unset
    #[cfg(unix)]
    {
        guard.remove("HOME");
        assert!(home_dir().ends_with("sunbird-orca-home"));
    }
    #[cfg(windows)]
    {
        guard.remove("USERPROFILE");
        assert!(home_dir().ends_with("sunbird-orca-home"));
    }
    guard.remove("XDG_CONFIG_HOME");
    guard.set("SUNBIRD_ORCA_CONFIG_DIR", "   ");
    assert!(config_dir().ends_with("sunbird-orca"));

    let file = tmp.join("sample.bin");
    fs::write(&file, b"hello world").unwrap();
    assert_eq!(
        validate_path_inside(std::slice::from_ref(&tmp), &file.to_string_lossy()).unwrap(),
        fs::canonicalize(&file).unwrap()
    );
    let missing = tmp.join("sub").join("new.txt");
    assert!(validate_path_inside(std::slice::from_ref(&tmp), &missing.to_string_lossy()).is_ok());
    assert!(validate_path_inside(std::slice::from_ref(&tmp), "   ").is_err());
    #[cfg(unix)]
    assert!(validate_path_inside(
        std::slice::from_ref(&tmp),
        &file.join("child").to_string_lossy()
    )
    .is_err());

    // Bounded file reads
    assert_eq!(read_bounded_file(&file, 64).await.unwrap(), b"hello world");
    assert!(read_bounded_file(&tmp.join("missing.bin"), 64)
        .await
        .is_err());
    assert!(read_bounded_file(&file, 5).await.is_err());
    let empty = tmp.join("empty.bin");
    fs::write(&empty, b"").unwrap();
    assert!(read_bounded_file(&empty, 64).await.is_err());
    assert!(read_bounded_file(&tmp, 64).await.is_err());
    let mut oversized: &[u8] = b"abcdef";
    assert!(read_bounded_reader(&mut oversized, 3, 4).await.is_err());
    let mut failing = FailingReader;
    assert!(read_bounded_reader(&mut failing, 64, 4).await.is_err());

    // Bounded HTTP response body reads
    let app = axum::Router::new()
        .route("/ok", axum::routing::get(|| async { "small-body" }))
        .route("/big", axum::routing::get(|| async { "0123456789abcdef" }));
    let server = TestServer::spawn(app).await;
    let ok_res = shared_local_http_client()
        .get(format!("{}/ok", server.base_url))
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .unwrap();
    assert_eq!(
        read_bounded_http_body(ok_res, 64).await.unwrap(),
        b"small-body"
    );
    let big_res = shared_external_http_client()
        .get(format!("{}/big", server.base_url))
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .unwrap();
    assert!(read_bounded_http_body(big_res, 8).await.is_err());
    server.shutdown().await;

    // ensure_token ignores short/whitespace tokens, creates and reuses valid tokens
    guard.set("SUNBIRD_ORCA_CONFIG_DIR", &tmp);
    guard.set("ORCA_BRIDGE_TOKEN", "too-short");
    fs::write(token_path(), "also-too-short\n").unwrap();
    let t1 = ensure_token();
    assert!(t1.len() >= 64);
    let t2 = ensure_token();
    assert_eq!(t1, t2);
    // Token containing whitespace is rejected
    guard.set(
        "ORCA_BRIDGE_TOKEN",
        format!("{} {}", "a".repeat(20), "b".repeat(20)),
    );
    assert_eq!(ensure_token(), t1);
    let env_tok = "a".repeat(40);
    guard.set("ORCA_BRIDGE_TOKEN", &env_tok);
    assert_eq!(ensure_token(), env_tok);

    // Fresh token file creation via create_new path
    let fresh_dir = tmp.join("fresh-token-dir");
    guard.set("SUNBIRD_ORCA_CONFIG_DIR", &fresh_dir);
    guard.remove("ORCA_BRIDGE_TOKEN");
    let fresh_tok = ensure_token();
    assert_eq!(fresh_tok.len(), 64);
    assert_eq!(ensure_token(), fresh_tok);

    // bridge_port and bridge_base_url edge cases
    guard.set("ORCA_BRIDGE_PORT", "8123");
    assert_eq!(bridge_port(), 8123);
    guard.set("SUNBIRD_ORCA_BRIDGE", "http://localhost:9999/");
    assert_eq!(bridge_base_url(), "http://localhost:9999");
    guard.set("SUNBIRD_ORCA_BRIDGE", "http://evil.example:9999");
    assert_eq!(bridge_base_url(), "http://127.0.0.1:8123");
    guard.remove("SUNBIRD_ORCA_BRIDGE");
    guard.remove("ORCA_BRIDGE_PORT");
    assert_eq!(bridge_base_url(), "http://127.0.0.1:7842");

    let non_exist_base = tmp.join("does-not-exist-yet");
    let inside_non_exist = non_exist_base
        .join(".")
        .join("sub")
        .join("..")
        .join("f.txt");
    assert!(validate_path_inside(
        std::slice::from_ref(&non_exist_base),
        &inside_non_exist.to_string_lossy()
    )
    .is_ok());
    let cwd = env::current_dir().unwrap();
    assert!(validate_path_inside(std::slice::from_ref(&cwd), "Cargo.toml").is_ok());

    // Additional SQL, loopback URL, root-dir, XDG user-dirs, token-race, and tool-exit branches
    assert!(!is_safe_readonly_sql(&format!(
        "SELECT {}",
        "a".repeat(2050)
    )));
    assert!(!is_safe_readonly_sql("SELECT \x7f FROM users"));
    assert!(is_safe_readonly_sql("SELECT 'ok'\t\n\rFROM users"));
    assert!(!is_safe_readonly_sql("SELECT */ FROM users"));
    assert!(!is_loopback_http_url("http://:pass@127.0.0.1:7842"));

    let fake_home = tmp.join("home");
    assert!(is_disallowed_root_dir(Path::new(""), &fake_home));
    assert!(is_disallowed_root_dir(Path::new("/"), &fake_home));
    assert!(is_disallowed_root_dir(&fake_home, &fake_home));
    guard.set("HOME", &fake_home);
    guard.set("USERPROFILE", &fake_home);
    #[cfg(target_os = "linux")]
    {
        let xdg_cfg = tmp.join("xdg-edge");
        fs::create_dir_all(&xdg_cfg).unwrap();
        fs::write(
                xdg_cfg.join("user-dirs.dirs"),
                "XDG_DOWNLOAD_DIR=\"$HOME/\"\nXDG_PICTURES_DIR=\"/\"\nXDG_DOCUMENTS_DIR=\"$HOME/Docs\"\n",
            )
            .unwrap();
        guard.set("XDG_CONFIG_HOME", &xdg_cfg);
        let dirs_no_cwd = allowed_user_dirs_with_cwd(None);
        assert!(dirs_no_cwd.contains(&fake_home.join("Docs")));
    }
    let dirs_home_cwd = allowed_user_dirs_with_cwd(Some(fake_home.clone()));
    assert!(!dirs_home_cwd.contains(&fake_home));

    // Token race recovery: AlreadyExists with valid disk token vs missing file vs other IO error
    let race_tok_path = tmp.join("race.token");
    let existing_tok = "b".repeat(64);
    fs::write(&race_tok_path, format!("{existing_tok}\n")).unwrap();
    assert_eq!(
        finish_token_open(
            &race_tok_path,
            Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "exists"
            )),
            "c".repeat(64)
        ),
        existing_tok
    );
    let missing_race = tmp.join("race-missing.token");
    assert_eq!(
        finish_token_open(
            &missing_race,
            Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "raced"
            )),
            "d".repeat(64)
        ),
        "d".repeat(64)
    );
    let other_err_path = tmp.join("race-other.token");
    assert_eq!(
        finish_token_open(
            &other_err_path,
            Err(std::io::Error::other("other")),
            "e".repeat(64)
        ),
        "e".repeat(64)
    );
    #[cfg(unix)]
    assert!(!check_tool_async("false", &[]).await);

    drop(guard);
    let _ = fs::remove_dir_all(&tmp);
}
