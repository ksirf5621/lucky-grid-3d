#!/usr/bin/env bash
# Builds dist/lucky-grid-3d-<arch>.AppImage from the release binary.
#
# The desktop binary only links against glibc / libm / libgcc_s; Wayland, X11,
# Vulkan and OpenGL are all loaded at runtime from the host system, so the
# AppDir contains nothing but the executable, the desktop entry and the icon.
# Build on the oldest distro you want to support: glibc is never bundled.
#
# Environment overrides (used by CI for the arm64 build):
#   TARGET   Rust target triple to build (default: host)
#   ARCH     artifact architecture suffix (default: x86_64)
#   SKIP_BUILD=1  skip cargo build and package an existing binary
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

HOST_ARCH="$(uname -m)"
ARCH="${ARCH:-x86_64}"
TARGET="${TARGET:-}"
if [ -n "$TARGET" ]; then
  BIN="$ROOT/target/$TARGET/release/lucky-grid-3d"
else
  BIN="$ROOT/target/release/lucky-grid-3d"
fi

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
DIST="$ROOT/dist"
TOOLS="$ROOT/target/appimage-tools"
APPDIR="$DIST/lucky-grid-3d.AppDir"
OUT="$DIST/lucky-grid-3d-$ARCH.AppImage"
# appimagetool is downloaded per host architecture (it runs natively on the
# build runner and is told the target ARCH via the ARCH env var at the end).
APPIMAGETOOL_ARCH="$HOST_ARCH"
APPIMAGETOOL="${APPIMAGETOOL:-$TOOLS/appimagetool-$APPIMAGETOOL_ARCH.AppImage}"
APPIMAGETOOL_URL="https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$APPIMAGETOOL_ARCH.AppImage"

if [ "${SKIP_BUILD:-0}" != "1" ]; then
  if [ -n "$TARGET" ]; then
    cargo build --release --locked --target "$TARGET"
  else
    cargo build --release --locked
  fi
fi

rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" \
         "$APPDIR/usr/share/applications" \
         "$APPDIR/usr/share/icons/hicolor/256x256/apps"

install -m 0755 "$BIN" "$APPDIR/usr/bin/lucky-grid-3d"
install -m 0755 packaging/linux/AppRun "$APPDIR/AppRun"
install -m 0644 packaging/linux/lucky-grid-3d.desktop "$APPDIR/lucky-grid-3d.desktop"
install -m 0644 packaging/linux/lucky-grid-3d.desktop "$APPDIR/usr/share/applications/lucky-grid-3d.desktop"
install -m 0644 packaging/linux/lucky-grid-3d.png "$APPDIR/lucky-grid-3d.png"
install -m 0644 packaging/linux/lucky-grid-3d.png "$APPDIR/usr/share/icons/hicolor/256x256/apps/lucky-grid-3d.png"
sed -i "s/^X-AppImage-Version=.*/X-AppImage-Version=$VERSION/" \
  "$APPDIR/lucky-grid-3d.desktop" "$APPDIR/usr/share/applications/lucky-grid-3d.desktop"

if [ ! -x "$APPIMAGETOOL" ]; then
  echo "Downloading appimagetool into $TOOLS ..."
  mkdir -p "$TOOLS"
  curl -fsSL -o "$APPIMAGETOOL" "$APPIMAGETOOL_URL"
  chmod +x "$APPIMAGETOOL"
fi

mkdir -p "$DIST"
rm -f "$OUT"
# Hosts without libfuse2 can still run appimagetool via extract-and-run.
ARCH="$ARCH" APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGETOOL" "$APPDIR" "$OUT"
echo "Built $OUT ($(du -h "$OUT" | cut -f1))"
