#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ARTIFACTS_DIR="$ROOT_DIR/artifacts"
BLOOD_DIR="$ROOT_DIR/blood"

if [[ -n "${BLOOD_BIN:-}" && -x "${BLOOD_BIN}" ]]; then
  BLOOD="$BLOOD_BIN"
elif command -v blood >/dev/null 2>&1; then
  BLOOD="$(command -v blood)"
elif [[ -x "$HOME/.blood/bin/blood" ]]; then
  BLOOD="$HOME/.blood/bin/blood"
elif [[ -x "$HOME/.local/blood/blood" ]]; then
  BLOOD="$HOME/.local/blood/blood"
else
  echo "error: 'blood' compiler not found (install via https://blood-lang.org/install.sh)" >&2
  exit 1
fi

mkdir -p "$ARTIFACTS_DIR"

echo "==> [1/4] Binding & checking Blood workspace ($("$BLOOD" --version))"
"$BLOOD" load "$BLOOD_DIR"
(cd "$BLOOD_DIR" && "$BLOOD" check)

echo "==> [2/4] Building Blood native shared library (cdylib + C header)"
(
  cd "$BLOOD_DIR"
  "$BLOOD" build ferroheme_blood \
    --release \
    --emit cdylib \
    --emit-header "$ARTIFACTS_DIR/ferroheme_blood.h" \
    -o "$ARTIFACTS_DIR/libferroheme_blood.so"
)

echo "==> [3/4] Building Blood WebAssembly module (wasm32-unknown-unknown)"
(
  cd "$BLOOD_DIR"
  if [[ -n "${BLOOD_CPU:-}" ]]; then
    BLOOD_CPU="$BLOOD_CPU" "$BLOOD" build ferroheme_blood \
      --release \
      --target wasm32-unknown-unknown \
      --emit cdylib \
      -o "$ARTIFACTS_DIR/ferroheme_blood.wasm"
  else
    "$BLOOD" build ferroheme_blood \
      --release \
      --target wasm32-unknown-unknown \
      --emit cdylib \
      -o "$ARTIFACTS_DIR/ferroheme_blood.wasm"
  fi
)

echo "==> [4/4] Building Rust WebAssembly module (wasm32-unknown-unknown)"
cargo build \
  --manifest-path "$ROOT_DIR/Cargo.toml" \
  -p ferroheme-kernels \
  --release \
  --target wasm32-unknown-unknown

cp "$ROOT_DIR/target/wasm32-unknown-unknown/release/ferroheme_kernels.wasm" \
   "$ARTIFACTS_DIR/ferroheme_rust.wasm"

echo "==> Artifacts ready in $ARTIFACTS_DIR:"
ls -lh "$ARTIFACTS_DIR"
