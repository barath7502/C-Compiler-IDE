#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

echo "==> Checking Rust / Cargo..."
if ! command -v cargo >/dev/null 2>&1; then
    echo "Error: cargo not found. Install Rust with:"
    echo "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
    exit 1
fi

echo "==> Checking GCC / C toolchain..."
if ! command -v gcc >/dev/null 2>&1; then
    echo "Warning: gcc not found. Install gcc (or build-essential) to compile C programs inside the IDE."
fi

echo "==> Building C Compiler IDE (release)..."
cargo build --release

BIN="$SCRIPT_DIR/target/release/rust-ide"
if [[ -f "$BIN" ]]; then
    echo "==> Build succeeded: $BIN"
    echo "Run directly with: $BIN"
    echo "Or install to your app menu with: ./install_linux.sh"
else
    echo "Error: Expected binary not found at $BIN"
    exit 1
fi
