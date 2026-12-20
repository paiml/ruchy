#!/usr/bin/env bash
# Out-of-band probador Direct-WASM browser smoke gate (zero Cargo.lock impact).
set -euo pipefail

cleanup_dir() {
  local target="$1"
  if [[ -n "$target" && "$target" != "/" && -d "$target" ]]; then
    rm -rf "${target:?}"
  fi
}

check_wasm() {
  local wasm_file="$1"
  if [[ ! -f "$wasm_file" ]]; then
    echo "FAIL: missing wasm artifact $wasm_file" >&2
    return 1
  fi
  local sz
  sz=$(wc -c < "$wasm_file")
  if [[ "$sz" -eq 0 || "$sz" -ge 8192 ]]; then
    echo "FAIL: $wasm_file size $sz bytes outside (0, 8192)" >&2
    return 1
  fi
  if grep -a -q "wasi_snapshot_preview1" "$wasm_file"; then
    echo "FAIL: $wasm_file imports WASI (violates zero-WASI Direct WASM)" >&2
    return 1
  fi
  echo "OK: $wasm_file ($sz bytes, 0 WASI imports)"
}

self_test() {
  local tmp
  tmp=$(mktemp -d)
  if check_wasm "$tmp/nonexistent.wasm" >/dev/null 2>&1; then
    cleanup_dir "$tmp"
    echo "SELF-TEST FAIL: missing wasm was accepted" >&2
    return 1
  fi
  : > "$tmp/empty.wasm"
  if check_wasm "$tmp/empty.wasm" >/dev/null 2>&1; then
    cleanup_dir "$tmp"
    echo "SELF-TEST FAIL: empty wasm was accepted" >&2
    return 1
  fi
  printf 'wasi_snapshot_preview1' > "$tmp/wasi.wasm"
  if check_wasm "$tmp/wasi.wasm" >/dev/null 2>&1; then
    cleanup_dir "$tmp"
    echo "SELF-TEST FAIL: WASI-importing wasm was accepted" >&2
    return 1
  fi
  printf '\0asm\001\000\000\000' > "$tmp/min.wasm"
  check_wasm "$tmp/min.wasm" >/dev/null
  cleanup_dir "$tmp"
  echo "SELF-TEST OK: probar-wasm-smoke assertions passed"
}

if [[ "${1:-}" == "--self-test" ]]; then
  self_test
  exit 0
fi

RUCHY_BIN="${RUCHY_BIN:-./target/debug/ruchy}"
if [[ ! -x "$RUCHY_BIN" ]]; then
  echo "FAIL: ruchy binary not found at $RUCHY_BIN" >&2
  exit 1
fi

OUT_DIR=$(mktemp -d)
for pair in "breakout_game:examples/yaml/breakout_game.yaml" "kernel_matmul:examples/yaml/kernel_matmul.yaml"; do
  stem="${pair%%:*}"
  src="${pair#*:}"
  "$RUCHY_BIN" bake --out "$OUT_DIR/$stem" "$src"
  "$RUCHY_BIN" bake --verify "$OUT_DIR/$stem"
  check_wasm "$OUT_DIR/$stem/$stem.wasm"
done
cleanup_dir "$OUT_DIR"

if command -v probador >/dev/null 2>&1; then
  probador --version
fi
echo "OK: Direct WASM browser-ready artifacts baked and verified"
