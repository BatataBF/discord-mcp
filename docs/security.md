# Security Model

`discord-mcp` is designed around strict process, network, and credential isolation for local **Discord Phoenix + Sunbird** integration.

## Credential Isolation

- **Zero Discord token extraction:** The host and WASM plugin never read Discord desktop storage, browser cookies, LevelDB files, or user authentication tokens from disk.
- **Private secret storage:** Bridge tokens (`bridge.token`) and AI config files are written atomically using temporary file replacement with `0600` permissions on Linux/macOS (`0700` directories) and owner-only `icacls` ACLs on Windows.
- **Plugin secret scrubbing:** The Sunbird plugin stores `bridge_token` using `settings::Kind::Secret` so values remain masked in UI and scrubbed from logs.

## Loopback Network Isolation

- **Loopback-only binding:** `discord-mcp bridge` (`127.0.0.1:7842`) and `discord-mcp mcp-http` (`127.0.0.1:7843`) bind strictly to loopback addresses. Lack of TLS on `127.0.0.1` is intentional for single-user local IPC.
- **Constant-time Bearer authentication:** Every authenticated HTTP request is checked with `subtle::ConstantTimeEq` against a 256-bit CSPRNG bridge token (`ring::rand::SystemRandom`) or an `MCP_HTTP_BEARER_TOKEN` of at least 32 characters.
- **DNS rebinding and CSRF protection:** Requests validate `Host` and `Origin` headers against loopback allowlists and return `X-Content-Type-Options: nosniff`, `Cache-Control: no-store`, and `X-Frame-Options: DENY`.

## Input, Route, SSRF, and SQL Guardrails

- **Discord route filtering:** Passthrough endpoints, raw `/discord/rpc`, `REQUEST_AS`, and plugin `discord_api` actions reject path traversal, percent-encoded smuggling, `/auth`, `/mfa`, `/billing`, `/oauth2/tokens`, `/oauth2/authorize`, and sensitive `/users/@me/*` paths.
- **SSRF protection:** Client URL actions (`OPEN_URL`, `OPEN_IMAGE`, `NOTIFY_PICTURE`, `SET_FOLDER_ICON`) block loopback, private, link-local, unspecified, and IPv4-mapped IPv6 addresses (`::ffff:127.0.0.1`, `::ffff:169.254.169.254`) as well as URLs with embedded credentials (`user@host`).
- **Read-only SQLite policy:** `discord_sql` enforces a single read-only `SELECT` statement and blocks comments, multi-statement queries, `WITH`/`PRAGMA`/`ATTACH`, and SQLite internal tables.
- **Bounded I/O:** HTTP response streams, stdio JSON-RPC lines, file uploads, and subprocess stdout/stderr pipes enforce hard byte limits without unbounded draining.

## Subprocess and Action Safety

- **Secret environment stripping:** All child processes (`ai_runner`, media capture commands, tool probes, and OS file pickers) have bridge and Discord secret environment variables stripped before launch.
- **Explicit destructive confirmation:** Destructive MCP tools (including `discord_delete`, mutating `discord_rpc`, mutating `phoenix_request_as`, and `phoenix_delete_*` / `phoenix_ban_*` / `phoenix_kick_*`) require `confirm: true` in their arguments and declare `destructiveHint: true` in their MCP annotations.
- **Release integrity:** Release installers verify `SHA256SUMS.txt` before installing binaries.

## Policy Notice

`discord-mcp` is an unofficial client bridge for Discord Phoenix. Automating regular user accounts may violate [Discord's policy on automated user accounts](https://support.discord.com/hc/en-us/articles/115002192352-Automated-User-Accounts-Self-Bots). Use only where permitted.

## Reporting Security Issues

If you discover a security vulnerability, please open a private security advisory on GitHub or contact the maintainer before public disclosure.
