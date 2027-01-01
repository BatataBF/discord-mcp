#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT/crates/discord-mcp-host"
cargo fmt -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked --verbose
cargo build --release --locked
python3 "$ROOT/scripts/test-discord-contract.py" target/release/discord-mcp
