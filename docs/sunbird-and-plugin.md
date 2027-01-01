# Discord Phoenix and Sunbird Guide

`discord-mcp` connects directly to your running **Discord Phoenix** desktop session through [Sunbird](https://github.com/sunbird-tools/sunbird) without reading or extracting Discord user tokens.

## Official Sunbird vs Enhanced Fork

`discord-mcp.wasm` targets the standard upstream `sunbird:plugin@0.1.0` ABI (21 verified WIT interfaces) and probes the installed `libphoenix` loader at startup. No manual toggle is required.

| Capability | Official Sunbird (`sunbird-tools/sunbird`) | Enhanced Fork (`Estereg/sunbird`, [PR #1181](https://github.com/sunbird-tools/sunbird/pull/1181)) |
| :--- | :--- | :--- |
| All 299 Phoenix MCP tools, 63 RPC hooks, 60 Gateway events, SQLite cache | Full support | Full support |
| Inline hover actions (`Translate`, `Summarize`, `Ask AI`) and Channel Digest | Full support | Full support |
| AI Assistant panel layout | Floating window (`560x640`, bounded scroll) | Full-height right-docked resizable sidebar (`app-body` displacement) plus Float toggle |
| Composer submission | **Send** button and `Ctrl+Enter` | **Send** button, bare `Enter` submit (`Shift+Enter` for newline), and monotonic `set-input` sync |
| Links and inline media | Clickable link and image pill buttons | Inline clickable Markdown links, native `discord://` handoff, and clickable media viewer images |
| Attachment actions | Choice dialog | Action menu above the composer with keyboard navigation and outside-click dismissal |
| Desktop overlay behavior | Standard upstream Sunbird overlays | GPUI mouse occlusion (`BlockMouse`) and live Discord theme synchronization |

## Setup

### 1. Start the Local Bridge

```bash
discord-mcp bridge
```

The bridge generates a 256-bit Bearer token automatically:

- Linux / macOS: `~/.config/sunbird-orca/bridge.token` (`0600`)
- Windows: `%APPDATA%\sunbird-orca\bridge.token` (owner-only ACL)

### 2. Build and Install `discord-mcp.wasm`

Point the build script at a local checkout of either `sunbird-tools/sunbird` or `Estereg/sunbird`:

```bash
# Linux / macOS
SUNBIRD_REPO=/path/to/sunbird ./scripts/build-plugin.sh --install
```

```powershell
# Windows (PowerShell)
.\scripts\build-plugin.ps1 -SunbirdRepo C:\path\to\sunbird -Install
```

The script compiles the WASM component in release mode and, on Linux/macOS when a local `libphoenix` library is found, verifies all 21 WIT interfaces against the Sunbird runtime before installing.

### 3. Connect Inside Discord Phoenix

1. Open **Settings > Sunbird** and enable **discord-mcp**.
2. Paste your `bridge.token` into **Bridge Token**.
3. Click **Bridge Status** to verify `Connected: Yes`.

## Optional: Installing the Enhanced Fork Loader

Until [PR #1181](https://github.com/sunbird-tools/sunbird/pull/1181) merges upstream, you can build `phoenix-loader` from [`Estereg/sunbird`](https://github.com/Estereg/sunbird) to unlock docked sidebars, bare `Enter` submit, mouse occlusion, and live composer theme sync:

```bash
git clone https://github.com/Estereg/sunbird.git
cd sunbird
```

**Linux (x86-64 / arm64):**

```bash
cargo build --release -p phoenix-loader
install -m 755 target/release/libphoenix.so "$HOME/.local/share/sunbird/libphoenix.so"
```

**Windows (x86-64 / arm64):**

```powershell
cargo build --release -p phoenix-loader -p phoenix-inject
Copy-Item -Force target\release\phoenix.dll "$env:LOCALAPPDATA\Sunbird\phoenix.dll"
```

**macOS (Apple Silicon / Intel):**

```bash
cargo build --release -p phoenix-loader
cp -f target/release/libphoenix.dylib "$HOME/Library/Application Support/Sunbird/libphoenix.dylib"
```

Disable **Auto-Update** under **Settings > Sunbird > Updater** (or set `auto_update=false` in `launcher.conf`) so the launcher keeps your fork build. Once PR #1181 merges, official Sunbird releases will enable these capabilities automatically.

## Plugin Features

- **AI Assistant Panel (`Ctrl+Shift+A` or composer button):** Per-channel and global persistent chat history, 13 bilingual slash commands (`/summarize`, `/translate`, `/explain`, `/reply`, `/search`, `/send`, `/attach`, `/thread`, `/context`, `/chat`, `/global`, `/clear`, `/help`), live `@user`, `@&role`, and `#channel` autocomplete, local file attachments, read-only `discord-query` blocks, and user-confirmed `discord-action` execution.
- **Channel Digest:** Right-click any channel or DM (including read-only channels) to summarize 25, 50, or 100 recent usable messages. Browse results with **Summary**, **Topics**, and **Attachments** tabs, copy the active section, or ask a follow-up question without overwriting your draft.
- **Inline Message Actions:** One-click `Translate`, `Summarize`, and `Ask AI` hover buttons plus a message context menu rendering non-destructive Markdown blockquotes inline below the message.
- **Native Settings & Localization:** 36 UI language packs and separate **Plugin Language** (default English `en`) and **Translation Language** (default Spanish `es`) pickers spanning 178 living languages, plus provider selection, model overrides, excluded channel IDs, and masked secret storage.

## Troubleshooting

- **Bridge shows disconnected:** Run `discord-mcp doctor` to verify the bridge is listening on `127.0.0.1:7842` and that the token in Settings matches `bridge.token`.
- **Non-loopback bridge URL rejected:** The plugin rejects any non-loopback `bridge_url` (including spoofed authorities) and reverts invalid values automatically.
- **Windows / macOS live testing:** Linux is verified live end to end. Windows and macOS host builds and tests run in GitHub Actions CI (`windows-latest`, `macos-latest`), while live desktop Sunbird plugin testing on Windows (`%LOCALAPPDATA%\DiscordPhoenix\sunbird\plugins`) and macOS (`~/Library/Application Support/libdiscord/sunbird/plugins`) has not yet been performed on real hardware. Community reports are welcome via GitHub Issues.
