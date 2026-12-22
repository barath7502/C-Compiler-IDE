# Linux Build & Installation Guide

This project (`rust-ide`) is cross-platform and compiles natively on Linux. All Windows-only logic (`winresource`, PowerShell, `winget`, Windows Defender exclusion) is guarded behind `#[cfg(windows)]`.

## 1. Install System Dependencies

### Arch / CachyOS / Manjaro
```bash
sudo pacman -S --needed base-devel gcc git rustup pkgconf libxkbcommon libxkbcommon-x11 wayland gtk3 openssl clang
```

### Ubuntu / Debian / Linux Mint
```bash
sudo apt update
sudo apt install -y build-essential gcc git pkg-config curl \
  libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libgtk-3-dev libssl-dev clang-format
```

### Fedora
```bash
sudo dnf install -y gcc gcc-c++ make git pkgconf-pkg-config \
  libxkbcommon-devel libxkbcommon-x11-devel wayland-devel \
  gtk3-devel openssl-devel clang-tools-extra
```

## 2. Install Rust (if not already installed)
```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
```

## 3. Build & Install the App

Extract this ZIP, open a terminal in the project folder, and run:

```bash
chmod +x build_linux.sh install_linux.sh
./build_linux.sh
```

To install it into `~/.local/bin/c-compiler-ide` and add **C Compiler IDE** to your application menu:

```bash
./install_linux.sh
```

## 4. Run Directly (without installing)
```bash
cargo run --release
```
or after building:
```bash
./target/release/rust-ide
```

## Notes
- Config file on Linux is stored at `~/.config/CCompiler/config.ini`.
- Compiled C binaries are cached under `~/.cache/CCompiler` (or `/tmp`).
- System fonts automatically fall back to `DejaVu Sans Mono`, `Liberation Mono`, and `FreeMono` when Windows fonts aren't present.
