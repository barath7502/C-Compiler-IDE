#!/usr/bin/env bash
set -Eeuo pipefail

# ==========================================
# C COMPILER IDE - LINUX RELEASE BUILDER
# CachyOS / Arch / Debian / AppImage
# ==========================================

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DIST="$ROOT/dist/linux"
BIN="$ROOT/target/release/rust-ide"
APP="c-compiler-ide"
APP_NAME="C Compiler IDE"
ARCH="x86_64"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

echo
echo "=========================================="
echo "       C COMPILER IDE LINUX BUILDER"
echo "=========================================="
echo

if [[ -z "$VERSION" ]]; then
    echo "ERROR: Could not read version from Cargo.toml"
    exit 1
fi

mkdir -p "$DIST"

# ==========================================
# CHECK DEPENDENCIES
# ==========================================

echo "==> Checking dependencies..."

for CMD in cargo makepkg dpkg-deb file; do
    if ! command -v "$CMD" >/dev/null 2>&1; then
        echo "ERROR: Missing dependency: $CMD"
        exit 1
    fi
done

if [[ ! -f "$ROOT/assets/icon.png" ]]; then
    echo "ERROR: assets/icon.png not found."
    exit 1
fi

LINUXDEPLOY="${LINUXDEPLOY:-$(command -v linuxdeploy || true)}"

if [[ -z "$LINUXDEPLOY" || ! -x "$LINUXDEPLOY" ]]; then
    echo "ERROR: linuxdeploy not found or not executable: ${LINUXDEPLOY:-<unset>}"
    echo "Run: chmod +x /path/to/linuxdeploy-x86_64.AppImage"
    exit 1
fi

# ==========================================
# BUILD RUST APPLICATION
# ==========================================

echo
echo "==> Building Rust application..."

cd "$ROOT"
cargo build --release

if [[ ! -f "$BIN" ]]; then
    echo "ERROR: Release binary not found: $BIN"
    exit 1
fi

echo "Build successful."

# ==========================================
# PREPARE COMMON LINUX FILES
# ==========================================

echo
echo "==> Preparing application files..."

COMMON="$WORK/common"

mkdir -p "$COMMON/usr/bin"
mkdir -p "$COMMON/usr/share/applications"
mkdir -p "$COMMON/usr/share/icons/hicolor/256x256/apps"

install -m755 "$BIN" "$COMMON/usr/bin/$APP"
install -m644 "$ROOT/assets/icon.png" \
    "$COMMON/usr/share/icons/hicolor/256x256/apps/$APP.png"

cat > "$COMMON/usr/share/applications/$APP.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=$APP_NAME
GenericName=C IDE
Comment=Lightweight native Rust C Compiler IDE
Exec=$APP
Icon=$APP
Terminal=false
Categories=Development;IDE;TextEditor;
StartupWMClass=$APP
EOF

# ==========================================
# 1. DEBIAN PACKAGE
# ==========================================

echo
echo "==> Creating DEB package..."

DEB="$WORK/deb"
mkdir -p "$DEB/DEBIAN"
cp -a "$COMMON/usr" "$DEB/"

cat > "$DEB/DEBIAN/control" <<EOF
Package: $APP
Version: $VERSION
Section: devel
Priority: optional
Architecture: amd64
Depends: libc6, libgcc-s1, gcc, clang, git, curl, libgtk-3-0, libxkbcommon0
Maintainer: C Compiler IDE <dev@example.com>
Description: Lightweight native C Compiler IDE
 A desktop C programming IDE built using Rust.
EOF

dpkg-deb --root-owner-group --build "$DEB" "$DIST/C_Compiler.deb"
echo "DEB package created."

# ==========================================
# 2. ARCH / CACHYOS PACKAGE
# ==========================================

echo
echo "==> Creating Arch / CachyOS package..."

ARCH_DIR="$WORK/arch"
mkdir -p "$ARCH_DIR"
cp -a "$COMMON/usr" "$ARCH_DIR/"

cat > "$ARCH_DIR/PKGBUILD" <<EOF
pkgname=$APP
pkgver=$VERSION
pkgrel=1
pkgdesc="Lightweight native C Compiler IDE"
arch=('$ARCH')
url="https://github.com/barath7502/C-Compiler-IDE"
license=('MIT')
depends=('gcc' 'clang' 'git' 'curl' 'gtk3' 'libxkbcommon')
options=('!debug')

package() {
    install -d "\$pkgdir/usr"
    cp -a "\$startdir/usr/bin" "\$pkgdir/usr/"
    cp -a "\$startdir/usr/share" "\$pkgdir/usr/"
}
EOF

(
    cd "$ARCH_DIR"
    makepkg -f --nodeps --noconfirm
)

ARCH_PACKAGE="$(find "$ARCH_DIR" -maxdepth 1 -name "$APP-$VERSION-*.pkg.tar.zst" -print -quit)"

if [[ -z "$ARCH_PACKAGE" ]]; then
    echo "ERROR: Arch package was not generated."
    exit 1
fi

cp "$ARCH_PACKAGE" "$DIST/"
echo "Arch package created."

# ==========================================
# 3. APPIMAGE PACKAGE
# ==========================================

echo
echo "==> Creating AppImage..."

APPDIR="$WORK/C_Compiler.AppDir"
APPIMAGE_OUT="$WORK/appimage-out"
mkdir -p "$APPDIR" "$APPIMAGE_OUT"

(
    cd "$APPIMAGE_OUT"
    ARCH="$ARCH" APPIMAGE_EXTRACT_AND_RUN=1 NO_STRIP=1 \
    "$LINUXDEPLOY" --appdir "$APPDIR" \
        --executable "$COMMON/usr/bin/$APP" \
        --desktop-file "$COMMON/usr/share/applications/$APP.desktop" \
        --icon-file "$COMMON/usr/share/icons/hicolor/256x256/apps/$APP.png" \
        --output appimage
)

GENERATED_APPIMAGE="$(find "$APPIMAGE_OUT" -maxdepth 1 -type f -name '*.AppImage' -print -quit)"

if [[ -z "$GENERATED_APPIMAGE" ]]; then
    echo "ERROR: AppImage generation failed."
    exit 1
fi

mv "$GENERATED_APPIMAGE" "$DIST/C_Compiler.AppImage"
chmod +x "$DIST/C_Compiler.AppImage"
echo "AppImage created."

# ==========================================
# FINAL RESULTS
# ==========================================

echo
echo "=========================================="
echo "       LINUX PACKAGING COMPLETED"
echo "=========================================="
echo
ls -lh "$DIST"
echo
echo "Install on CachyOS:"
echo "  sudo pacman -U $DIST/$(basename "$ARCH_PACKAGE")"
echo
echo "Install on Ubuntu / Debian:"
echo "  sudo apt install $DIST/C_Compiler.deb"
echo
echo "Run AppImage:"
echo "  $DIST/C_Compiler.AppImage"

