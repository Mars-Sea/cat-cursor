#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="$ROOT/web/public/wasm"
OUT_FILE="$OUT_DIR/cat_cursor_wasm.wasm"
WASM_TARGET="wasm32-unknown-unknown"
WASM_IMAGE="cat-cursor-wasm-builder:latest"
WASM_CACHE_VOL="cat-cursor-wasm-cache"

mkdir -p "$OUT_DIR"

SYSROOT="$(rustc --print sysroot 2>/dev/null || true)"
if [ -n "$SYSROOT" ] && [ -d "$SYSROOT/lib/rustlib/$WASM_TARGET" ]; then
  echo "==> Building WASM natively ($WASM_TARGET)..."
  cargo build --manifest-path "$ROOT/wasm/Cargo.toml" --release --target "$WASM_TARGET"
  cp -f "$ROOT/wasm/target/$WASM_TARGET/release/cat_cursor_wasm.wasm" "$OUT_FILE"
elif command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1; then
  echo "==> Building WASM via Docker ($WASM_IMAGE)..."
  if ! docker image inspect "$WASM_IMAGE" >/dev/null 2>&1; then
    docker build -f "$ROOT/scripts/Dockerfile.wasm" -t "$WASM_IMAGE" "$ROOT/scripts"
  fi
  docker run --rm \
    -v "$ROOT:/work" \
    -v "$WASM_CACHE_VOL:/cache" \
    -e CARGO_HOME=/cache/cargo \
    -e CARGO_TARGET_DIR=/cache/target \
    "$WASM_IMAGE" \
    bash -c "cargo build --manifest-path /work/wasm/Cargo.toml --release --target $WASM_TARGET && cp -f /cache/target/$WASM_TARGET/release/cat_cursor_wasm.wasm /work/web/public/wasm/cat_cursor_wasm.wasm"
else
  echo "ERROR: Building WASM requires either rustup target wasm32-unknown-unknown or Docker/OrbStack." >&2
  exit 1
fi

ls -lh "$OUT_FILE"
