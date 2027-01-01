# AI Provider Compatibility

This document lists the exact commands assembled by `discord-mcp` for the providers exposed in Settings. The host never sends a Discord token to any AI provider. Prompts are passed to the configured local CLI or custom executable.

## CLI Providers

| Provider | Mode | Command assembled | Official reference | Verification status |
| --- | --- | --- | --- | --- |
| OpenAI Codex | CLI | `codex exec --skip-git-repo-check --ephemeral --sandbox read-only -c approval_policy="never" [-i IMG]... [--add-dir DIR]... [-o <tmp>] [-m MODEL]` (prompt via stdin) | [Codex CLI docs](https://developers.openai.com/codex/) | Verified live against `codex-cli 0.180.0` (`--help` and non-interactive `approval: never`), argument construction, MCP tool execution, and process lifecycle tested locally. Live account is not tested in CI. |
| Claude Code | CLI | `claude --input-format text --output-format text --permission-mode dontAsk --no-session-persistence [--add-dir DIR]... [--model MODEL] -p` (prompt via stdin) | [Claude Code CLI reference](https://code.claude.com/docs/en/cli-reference) | Official non-interactive flags verified and argument construction tested. Live account not tested in CI. |
| Gemini CLI | CLI | `gemini [-m MODEL] -p ""` (prompt via stdin) | [Gemini CLI reference](https://github.com/google-gemini/gemini-cli/blob/main/docs/cli/cli-reference.md) | Official flags verified and argument construction tested. Stdin avoids Windows command-line length limits. |
| Ollama | CLI | `ollama run <MODEL or llama3.2>` (prompt via stdin) | [Ollama CLI reference](https://docs.ollama.com/cli) | Official stdin mode verified and argument construction tested. Requires a running local Ollama daemon for live use. |
| OpenCode | CLI | `opencode run --archived --auto [-f IMG]... [-m MODEL] <PROMPT>` | [OpenCode CLI docs](https://opencode.ai/docs/cli/) | Verified live against `opencode v2.5.1` (`run --help` and headless run) and argument construction tests. Live account not tested in CI. |
| Cursor Agent | CLI | `cursor-agent` (or `~/.local/bin/agent`) `-p --trust --output-format text [--model MODEL]` (prompt via stdin) | [Cursor CLI docs](https://cursor.com/en-US/cli) | Official headless flags (`--trust` + stdin) and `agent` binary fallback verified, argument construction tested. Binary and account not tested live in CI. |
| Kiro | CLI | `kiro-cli chat --no-interactive [--model MODEL]` (prompt via stdin) | [Kiro CLI docs](https://kiro.dev/docs/cli/) | Official headless flags verified (`--no-interactive` + stdin) and argument construction tested. |
| Antigravity | CLI | `agy --disable-slash-commands --output-format text [--add-dir DIR]... [--model MODEL \| --effort low\|medium] --print <PROMPT>` | [Antigravity CLI reference](https://antigravity.google/docs/cli/reference/) | Verified live against `agy 1.6.6` (`--help`) and argument construction tests. Live account not tested in CI. |
| T3 Code | CLI | `t3 thread start --log-level error --local --wait --json --title "Discord MCP" [--provider PROV --model MODEL] <PROJECT> -` (prompt via stdin, with automatic project registration, dynamic provider and model discovery, and background thread settlement) | Installed `t3` CLI (`t3 thread start --help`) | Verified live against installed `t3` CLI (`v0.1.19-nightly`), end-to-end mocked CLI lifecycle, and argument tests. Requires a running local T3 Code server (`t3 serve` or T3 Code Desktop). |
| Orca | CLI / Desktop | `orca-desktop` launches Orca Desktop detached (also supported as an MCP client); `orca` CLI is explicitly rejected for one-shot text completion | Local `orca` CLI (`stably-orca` v1.4.326) | `orca` CLI orchestrates persistent workspaces and agent tabs (`orca agent launch`/`send`/`wait`/`read`) rather than stateless one-shot completions, so `discord-mcp` rejects `orca` for direct completion and directs users to `orca-desktop`, `t3`, or a standalone CLI (`codex`, `claude`, `antigravity`, `opencode`). |

All built-in CLI runs strip Discord and bridge secret environment variables from child processes, execute with an isolated working directory, enforce a 240-second timeout (420 seconds in agentic mode), cap buffered output while draining pipes safely, kill the child process on timeout or drop, decode output as lossy UTF-8, and reject empty responses.

## Execution Modes

- `auto`: selects only CLI completion providers (and `custom` when configured) and never falls back to launch-only desktop GUI applications. When a desktop provider is chosen explicitly, `auto` routes through its companion CLI if installed, or launches it detached for GUI-only apps (`orca-desktop`, `windsurf`, `vscode`).
- `cli`: runs a CLI provider or custom executable with argument expansion.
- `stdin`: supported only for `custom` executables (rejected before launch for built-in providers).
- `desktop`: supported only for desktop providers and `custom` executables (rejected before launch for built-in CLI providers).

When a specific provider is selected, errors are surfaced directly instead of silently falling back to another tool.

## Desktop Launchers

When `exec_mode` is `auto` (the default), desktop providers that ship a companion headless CLI (`antigravity-desktop`, `codex-desktop`, `claude-desktop`, `opencode-desktop`, `ollama-desktop`, `t3-desktop`, `cursor`, `kiro-desktop`) automatically route prompts through their installed CLI so Discord receives the reply directly with zero manual interaction.

When `exec_mode` is explicitly set to `desktop`, or when no companion headless CLI exists (`orca-desktop`, `windsurf`, `vscode`), `discord-mcp` spawns the installed application detached and returns its process ID without claiming prompt delivery into the desktop UI.

## Custom Executable

Custom executables support `argv` mode (default) and `stdin` mode:

- Arguments use shell-like quoting and replace `{prompt}` and `{model}` placeholders.
- In `stdin` mode, the prompt is written to standard input while optional arguments are still expanded.
- Executables are resolved from an absolute path or the system `PATH`.
- On Windows, `.cmd`, `.bat`, and `.ps1` targets are launched through `cmd.exe` or `powershell.exe` automatically.

## Platform Matrix

| Component | Linux | Windows 10 / 11 | macOS |
| --- | --- | --- | --- |
| Rust host (`bridge`, `mcp`, `mcp-http`, `cli`, `doctor`) | Built, tested, and verified live | Built, linted, and tested in GitHub Actions CI | Built, linted, and tested in GitHub Actions CI (`macos-latest`) |
| Plugin WASM (`discord-mcp.wasm`) | Built, ABI-verified, and installed locally | PowerShell build script (`%LOCALAPPDATA%\DiscordPhoenix\sunbird\plugins`), requires local Sunbird checkout for live verification | Shell build script (`~/Library/Application Support/libdiscord/sunbird/plugins`), requires local Sunbird checkout for live verification |
| Binary discovery | Env var overrides, `$HOME/.local/bin`, standard paths, `PATH` | Env var overrides, `%USERPROFILE%\AppData\Local\...`, `PATH`, `.exe` / `.cmd` candidates | Env var overrides, `/opt/homebrew/bin`, `/usr/local/bin`, `/Applications/*.app`, `PATH` |
| Windows script execution | Not applicable | Wraps `.cmd` / `.bat` with `cmd.exe /D /S /C` and `.ps1` with `powershell.exe -File` | Not applicable |
| Secret files | Temporary file replacement with `0600` permissions | Temporary file replacement with owner-only `icacls` permissions | Temporary file replacement with `0600` permissions |

## Scope and Limits

Provider versions, local authentication state, model entitlements, and desktop installations vary per machine. Automated tests validate argument parsing, execution-mode validation, process lifecycle, error handling, secret file writes, and path boundaries. Live authenticated provider calls and live Windows/macOS desktop sessions require real workstations and user credentials.
