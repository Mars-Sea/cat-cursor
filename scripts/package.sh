#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST="$ROOT/dist"
ICON_ICNS="$ROOT/assets/icon/AppIcon.icns"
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

build_macos_app_and_dmg() {
  local bin_path="$1"
  local arch_label="$2"
  local version
  version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -n 1)"
  local bundle_version="${version%%-*}"

  local stage
  stage="$(mktemp -d)"
  local app="$stage/PawCursor.app"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  cp -f "$bin_path" "$app/Contents/MacOS/cat-cursor"
  chmod +x "$app/Contents/MacOS/cat-cursor"
  if [ -f "$ICON_ICNS" ]; then
    cp -f "$ICON_ICNS" "$app/Contents/Resources/AppIcon.icns"
  fi
  cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>PawCursor</string>
  <key>CFBundleDisplayName</key>
  <string>PawCursor</string>
  <key>CFBundleIdentifier</key>
  <string>local.pawcursor</string>
  <key>CFBundleVersion</key>
  <string>${bundle_version}</string>
  <key>CFBundleShortVersionString</key>
  <string>${version}</string>
  <key>CFBundleExecutable</key>
  <string>cat-cursor</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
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
    codesign --force --deep --sign - "$app" >/dev/null 2>&1 || true
  fi

  # Copy .app directly to dist/ for local testing
  rm -rf "$DIST/PawCursor.app"
  cp -R "$app" "$DIST/PawCursor.app"

  # Build compressed .dmg with /Applications symlink for drag-to-install
  ln -s /Applications "$stage/Applications"
  local dmg="$DIST/PawCursor-macos-${arch_label}.dmg"
  rm -f "$dmg"
  hdiutil create -volname "PawCursor" -srcfolder "$stage" -ov -format UDZO "$dmg"
  rm -rf "$stage"
}

if [ "$BUILD_MACOS" = true ]; then
  ARCH="$(uname -m)"
  if [ "$ARCH" = "arm64" ]; then
    MAC_ARCH="arm64"
  else
    MAC_ARCH="x86_64"
  fi
  echo "==> Building macOS ($MAC_ARCH) release + DMG..."
  cargo build --release
  cp -f "$ROOT/target/release/cat-cursor" "$DIST/pawcursor-macos-${MAC_ARCH}"
  chmod +x "$DIST/pawcursor-macos-${MAC_ARCH}"
  build_macos_app_and_dmg "$ROOT/target/release/cat-cursor" "$MAC_ARCH"
fi

if [ "$BUILD_WINDOWS" = true ]; then
  echo "==> Building Windows ($WIN_TARGET) release..."
  SYSROOT="$(rustc --print sysroot)"
  if command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1 && [ -d "$SYSROOT/lib/rustlib/$WIN_TARGET" ]; then
    echo "    Using native mingw-w64 toolchain..."
    cargo build --release --target "$WIN_TARGET"
    cp -f "$ROOT/target/$WIN_TARGET/release/cat-cursor.exe" "$DIST/PawCursor-windows-x86_64.exe"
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
      bash -c "cargo build --release --target $WIN_TARGET && cp -f /cache/target/$WIN_TARGET/release/cat-cursor.exe /work/dist/PawCursor-windows-x86_64.exe"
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
