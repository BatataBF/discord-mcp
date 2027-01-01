#!/usr/bin/env bash
set -euo pipefail

REPO="${DISCORD_MCP_REPO:-Estereg/discord-mcp}"
BIN_DIR="${DISCORD_MCP_BIN_DIR:-$HOME/.local/bin}"
TARGET="$BIN_DIR/discord-mcp"
SERVICE_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
SERVICE_FILE="$SERVICE_DIR/sunbird-orca-bridge.service"

FROM_SOURCE=0
INSTALL_SYSTEMD=0
UNINSTALL=0
VERSION="latest"

usage() {
  cat <<'EOF'
Install or uninstall discord-mcp on Linux or macOS.

Usage:
  scripts/install.sh [options]

Options:
  --version <tag>   Install a specific GitHub Release tag (default: latest)
  --from-source     Build locally with cargo instead of downloading a release binary
  --systemd         Install and enable the systemd user bridge service
  --uninstall       Remove the installed binary and systemd user service
  -h, --help        Show this help message
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --from-source) FROM_SOURCE=1; shift ;;
    --systemd) INSTALL_SYSTEMD=1; shift ;;
    --uninstall) UNINSTALL=1; shift ;;
    --version)
      VERSION="${2:?Missing value for --version}"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

if [ "$UNINSTALL" -eq 1 ]; then
  if command -v systemctl >/dev/null 2>&1 && [ -f "$SERVICE_FILE" ]; then
    systemctl --user disable --now sunbird-orca-bridge.service 2>/dev/null || true
    rm -f "$SERVICE_FILE"
    systemctl --user daemon-reload 2>/dev/null || true
    echo "Removed systemd service: $SERVICE_FILE"
  fi
  if [ -f "$TARGET" ]; then
    rm -f "$TARGET"
    echo "Removed binary: $TARGET"
  fi
  echo "Uninstall complete. Local configuration in ~/.config/sunbird-orca was preserved."
  exit 0
fi

mkdir -p "$BIN_DIR"

SCRIPT_PATH="${BASH_SOURCE[0]:-}"
if [ -n "$SCRIPT_PATH" ] && [ -f "$SCRIPT_PATH" ]; then
  SCRIPT_DIR="$(cd "$(dirname "$SCRIPT_PATH")" && pwd)"
  REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
  HOST_CRATE="$REPO_ROOT/crates/discord-mcp-host"
else
  HOST_CRATE=""
fi

install_from_source() {
  if [ -z "$HOST_CRATE" ] || [ ! -f "$HOST_CRATE/Cargo.toml" ]; then
    echo "Local source checkout not found. Clone https://github.com/$REPO and run ./scripts/install.sh --from-source." >&2
    exit 1
  fi
  echo "Building discord-mcp from source..."
  (cd "$HOST_CRATE" && cargo build --release --locked)
  install -m 755 "$HOST_CRATE/target/release/discord-mcp" "$TARGET"
}

install_from_release() {
  local os arch asset
  os="$(uname -s)"
  arch="$(uname -m)"
  if [ "$os" = "Linux" ] && [ "$arch" = "x86_64" ]; then
    asset="discord-mcp-linux-x86_64.tar.gz"
  elif [ "$os" = "Darwin" ] && [ "$arch" = "arm64" ]; then
    asset="discord-mcp-macos-arm64.tar.gz"
  else
    echo "No prebuilt archive for $os/$arch. Falling back to source build." >&2
    return 1
  fi
  if ! command -v curl >/dev/null 2>&1 || ! command -v tar >/dev/null 2>&1; then
    echo "curl and tar are required to download prebuilt releases." >&2
    return 1
  fi

  local base_url
  if [ "$VERSION" = "latest" ]; then
    base_url="https://github.com/$REPO/releases/latest/download"
  else
    base_url="https://github.com/$REPO/releases/download/$VERSION"
  fi

  local tmpdir archive checksums
  tmpdir="$(mktemp -d)"
  trap 'rm -rf "$tmpdir"' RETURN
  archive="$tmpdir/$asset"
  checksums="$tmpdir/SHA256SUMS.txt"

  echo "Downloading discord-mcp ($VERSION) for $os/$arch..."
  curl -fsSL "$base_url/$asset" -o "$archive" || return 1
  curl -fsSL "$base_url/SHA256SUMS.txt" -o "$checksums" || return 1

  local expected_line
  expected_line="$(grep -E "(^|[[:space:]])${asset//./\\.}$" "$checksums" | head -n 1)"
  if [ -z "$expected_line" ]; then
    echo "SHA256SUMS.txt does not contain $asset" >&2
    return 1
  fi
  if command -v sha256sum >/dev/null 2>&1; then
    (cd "$tmpdir" && printf '%s\n' "$expected_line" | sha256sum -c -) || return 1
  elif command -v shasum >/dev/null 2>&1; then
    (cd "$tmpdir" && printf '%s\n' "$expected_line" | shasum -a 256 -c -) || return 1
  else
    echo "sha256sum or shasum is required to verify the downloaded release" >&2
    return 1
  fi

  tar -xzf "$archive" -C "$tmpdir" || return 1
  install -m 755 "$tmpdir/discord-mcp" "$TARGET" || return 1
}

if [ "$FROM_SOURCE" -eq 1 ]; then
  install_from_source
else
  if ! install_from_release; then
    echo "Prebuilt release download unavailable. Building from source..."
    install_from_source
  fi
fi

echo "Installed: $TARGET"
"$TARGET" --version

if [[ ":$PATH:" != *":$BIN_DIR:"* ]]; then
  echo "Add $BIN_DIR to your PATH to run discord-mcp directly."
fi

if [ "$INSTALL_SYSTEMD" -eq 1 ]; then
  if ! command -v systemctl >/dev/null 2>&1; then
    echo "--systemd requires systemd (systemctl not found on this platform)." >&2
    exit 1
  fi
  mkdir -p "$SERVICE_DIR"
  cat > "$SERVICE_FILE" <<EOF
[Unit]
Description=discord-mcp Local Bridge (Rust)
After=graphical-session.target default.target
PartOf=graphical-session.target

[Service]
Type=simple
ExecStart=$TARGET bridge
EnvironmentFile=-%h/.config/sunbird-orca/discord-mcp.env
Restart=on-failure
RestartSec=3

[Install]
WantedBy=graphical-session.target default.target
EOF
  systemctl --user daemon-reload
  systemctl --user enable sunbird-orca-bridge.service
  systemctl --user restart sunbird-orca-bridge.service
  echo "Enabled and restarted sunbird-orca-bridge.service"
fi

echo "Run 'discord-mcp bridge' to start the local bridge or 'discord-mcp mcp' in your MCP client."
