#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_SRC="$SCRIPT_DIR/target/release/rust-ide"
ICON_SRC="$SCRIPT_DIR/assets/icon.png"
BIN_DIR="$HOME/.local/bin"
BIN_DEST="$BIN_DIR/c-compiler-ide"
ICON_DIR="$HOME/.local/share/icons/hicolor/256x256/apps"
ICON_DEST="$ICON_DIR/c-compiler-ide.png"
PIXMAP_DIR="$HOME/.local/share/pixmaps"
APPS_DIR="$HOME/.local/share/applications"
DESKTOP_DEST="$APPS_DIR/c-compiler-ide.desktop"

if [[ ! -f "$BIN_SRC" ]]; then
    echo "==> Release binary not found, building first..."
    "$SCRIPT_DIR/build_linux.sh"
fi

mkdir -p "$BIN_DIR" "$ICON_DIR" "$PIXMAP_DIR" "$APPS_DIR"
install -m 755 "$BIN_SRC" "$BIN_DEST"

if [[ -f "$ICON_SRC" ]]; then
    install -m 644 "$ICON_SRC" "$ICON_DEST"
    install -m 644 "$ICON_SRC" "$PIXMAP_DIR/c-compiler-ide.png"
    echo "==> Installed icon to: $ICON_DEST"
fi

cat > "$DESKTOP_DEST" <<DESKTOP_EOF
[Desktop Entry]
Type=Application
Name=C Compiler IDE
GenericName=C IDE
Comment=Lightweight native Rust C Compiler IDE
Exec=$BIN_DEST
Icon=$ICON_DEST
Terminal=false
Categories=Development;IDE;TextEditor;
StartupWMClass=c-compiler-ide
DESKTOP_EOF

chmod 644 "$DESKTOP_DEST"

if [[ -d "$HOME/Desktop" ]]; then
    install -m 755 "$DESKTOP_DEST" "$HOME/Desktop/c-compiler-ide.desktop"
    echo "==> Created Desktop shortcut: $HOME/Desktop/c-compiler-ide.desktop"
fi

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APPS_DIR" >/dev/null 2>&1 || true
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
    kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
elif command -v kbuildsycoca5 >/dev/null 2>&1; then
    kbuildsycoca5 --noincremental >/dev/null 2>&1 || true
fi

echo "==> Installed binary to: $BIN_DEST"
echo "==> Installed launcher to: $DESKTOP_DEST"
echo "Launch 'C Compiler IDE' from your app menu, Desktop, or run: c-compiler-ide"
