use std::net::TcpListener;
use std::process::{Command, Stdio};

#[test]
fn binary_entrypoint_covers_all_subcommands_and_exit_codes() {
    let bin = env!("CARGO_BIN_EXE_discord-mcp");
    let config_dir =
        std::env::temp_dir().join(format!("discord-mcp-cli-bin-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&config_dir);

    let run = |args: &[&str]| {
        Command::new(bin)
            .args(args)
            .env("SUNBIRD_ORCA_CONFIG_DIR", &config_dir)
            .env_remove("MCP_HTTP_BEARER_TOKEN")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .expect("failed to invoke discord-mcp binary")
    };

    for args in [&["--version"][..], &["-V"][..], &["version"][..]] {
        let out = run(args);
        assert!(out.status.success(), "{args:?} failed");
        assert!(String::from_utf8_lossy(&out.stdout).starts_with("discord-mcp "));
    }

    for args in [&["--help"][..], &["-h"][..], &["help"][..]] {
        let out = run(args);
        assert!(out.status.success(), "{args:?} failed");
        assert!(String::from_utf8_lossy(&out.stdout).contains("--toolset"));
    }

    assert!(run(&["cli", "help"]).status.success());
    assert!(run(&["mcp"]).status.success());

    for args in [
        &["mcp", "--toolset=invalid"][..],
        &["mcp-http", "--toolset=invalid"][..],
        &["mcp-http"][..],
        &["unknown-subcommand"][..],
    ] {
        let out = run(args);
        assert!(!out.status.success(), "{args:?} unexpectedly succeeded");
    }

    // Exercise bridge subcommand returning an immediate bind error on an occupied port
    let occupied = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    let port = occupied.local_addr().unwrap().port().to_string();
    let bridge = Command::new(bin)
        .arg("bridge")
        .env("SUNBIRD_ORCA_CONFIG_DIR", &config_dir)
        .env("ORCA_BRIDGE_PORT", port)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("failed to invoke discord-mcp bridge");
    assert!(!bridge.status.success());
    drop(occupied);

    // Exercise graceful SIGINT and SIGTERM shutdown on a live bridge process on Unix
    #[cfg(unix)]
    for sig in ["-INT", "-TERM"] {
        let free = TcpListener::bind("127.0.0.1:0").expect("reserve ephemeral port");
        let free_port = free.local_addr().unwrap().port();
        drop(free);
        let mut child = Command::new(bin)
            .arg("bridge")
            .env("SUNBIRD_ORCA_CONFIG_DIR", &config_dir)
            .env("ORCA_BRIDGE_PORT", free_port.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("failed to spawn discord-mcp bridge");
        let mut ready = false;
        for _ in 0..50 {
            if std::net::TcpStream::connect(("127.0.0.1", free_port)).is_ok() {
                ready = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(ready, "bridge did not start listening");
        let pid = child.id().to_string();
        assert!(Command::new("kill")
            .args([sig, &pid])
            .status()
            .expect("failed to send signal")
            .success());
        let status = child.wait().expect("failed to wait for bridge");
        assert!(status.success(), "bridge did not exit cleanly on {sig}");
    }

    let _ = std::fs::remove_dir_all(&config_dir);
}
