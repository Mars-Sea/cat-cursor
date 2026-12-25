#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST="$ROOT/dist"
WIN_TARGET="x86_64-pc-windows-gnu"
WIN_IMAGE="cat-cursor-win-builder:latest"
WIN_CACHE_VOL="cat-cursor-win-cache"

BUILD_MACOS=true
BUILD_WINDOWS=true
case "${1:-all}" in
  --macos) BUILD_WINDOWS=false ;;
  --windows) BUILD_MACOS=false ;;
  all|--all) ;;
  *)
    echo "Usage: $0 [--macos | --windows | --all]" >&2
    exit 1
    ;;
esac

cd "$ROOT"
mkdir -p "$DIST"

if [ "$BUILD_MACOS" = true ]; then
  echo "==> Building macOS release..."
  cargo build --release
  cp -f "$ROOT/target/release/cat-cursor" "$DIST/cat-cursor-macos"
  chmod +x "$DIST/cat-cursor-macos"

  # Package double-clickable macOS .app bundle (menu-bar app, no Dock icon).
  APP="$DIST/Cat Cursor.app"
  VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -n 1)"
  mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
  cp -f "$ROOT/target/release/cat-cursor" "$APP/Contents/MacOS/cat-cursor"
  chmod +x "$APP/Contents/MacOS/cat-cursor"
  cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>Cat Cursor</string>
  <key>CFBundleDisplayName</key>
  <string>Cat Cursor</string>
  <key>CFBundleIdentifier</key>
  <string>local.cat-cursor</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleExecutable</key>
  <string>cat-cursor</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>LSUIElement</key>
  <true/>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF
  if command -v codesign >/dev/null 2>&1; then
    codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true
  fi
fi

if [ "$BUILD_WINDOWS" = true ]; then
  echo "==> Building Windows ($WIN_TARGET) release..."
  SYSROOT="$(rustc --print sysroot)"
  if command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1 && [ -d "$SYSROOT/lib/rustlib/$WIN_TARGET" ]; then
    echo "    Using native mingw-w64 toolchain..."
    cargo build --release --target "$WIN_TARGET"
    cp -f "$ROOT/target/$WIN_TARGET/release/cat-cursor.exe" "$DIST/cat-cursor.exe"
  elif command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1; then
    echo "    Using Docker builder ($WIN_IMAGE)..."
    if ! docker image inspect "$WIN_IMAGE" >/dev/null 2>&1; then
      echo "    First-time build of $WIN_IMAGE (cached for future runs)..."
      docker build -f "$ROOT/scripts/Dockerfile.windows" -t "$WIN_IMAGE" "$ROOT/scripts"
    fi
    docker run --rm \
      -v "$ROOT:/work" \
      -v "$WIN_CACHE_VOL:/cache" \
      -e CARGO_HOME=/cache/cargo \
      -e CARGO_TARGET_DIR=/cache/target \
      "$WIN_IMAGE" \
      bash -c "cargo build --release --target $WIN_TARGET && cp -f /cache/target/$WIN_TARGET/release/cat-cursor.exe /work/dist/cat-cursor.exe"
  else
    echo "ERROR: Windows cross-compilation requires either:" >&2
    echo "  1. Native toolchain: rustup target add $WIN_TARGET + mingw-w64" >&2
    echo "  2. Running Docker / OrbStack daemon" >&2
    exit 1
  fi
fi

echo ""
echo "==> Packaged outputs in dist/:"
ls -lh "$DIST"

