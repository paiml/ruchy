#!/usr/bin/env bash
# PAIML 0.8X+ Version-Equality Gate (with --self-test and anti-vacuity).
set -euo pipefail

cleanup_dir() {
  local target="$1"
  if [[ -n "$target" && "$target" != "/" && -d "$target" ]]; then
    rm -rf "${target:?}"
  fi
}

check_cargo_toml() {
  local cargo_file="$1"
  local strict_cli="${2:-0}"
  if [[ ! -f "$cargo_file" ]]; then
    echo "FAIL: missing Cargo.toml at $cargo_file" >&2
    return 1
  fi
  local versions
  versions=$(awk -F'"' '/^aprender-(fft|rand|solve|sparse|tensor) = /{gsub(/^=/,"",$2); print $2}' "$cargo_file")
  if [[ -z "$versions" ]]; then
    echo "FAIL: vacuity check — zero aprender-* crates found in $cargo_file" >&2
    return 1
  fi
  local count
  count=$(printf '%s\n' "$versions" | wc -l)
  if [[ "$count" -ne 5 ]]; then
    echo "FAIL: expected 5 aprender-* leaf crates in $cargo_file, found $count" >&2
    return 1
  fi
  local unique
  unique=$(printf '%s\n' "$versions" | sort -u)
  local ucount
  ucount=$(printf '%s\n' "$unique" | wc -l)
  if [[ "$ucount" -ne 1 ]]; then
    echo "FAIL: mismatched aprender-* versions in $cargo_file: $unique" >&2
    return 1
  fi
  local built
  built=$(awk '/^\[/{dev = ($0 ~ /dev-dependencies/)} !dev && /^(\[.*dependencies\.)?aprender-/' "$cargo_file")
  if [[ -n "$built" ]]; then
    echo "FAIL: aprender-* crates are for the tests of ruchy ([dev-dependencies]), not for its build: $built" >&2
    return 1
  fi
  case "$unique" in
    0.8[0-9].*|0.9[0-9].*|[1-9].*) ;;
    *)
      echo "FAIL: aprender-* version $unique is below 0.8X+ floor" >&2
      return 1
      ;;
  esac
  if [[ "$strict_cli" == "1" ]]; then
    if ! command -v pv >/dev/null 2>&1; then
      echo "FAIL: --strict-cli requires pv on PATH" >&2
      return 1
    fi
    local pv_ver
    pv_ver=$(pv --version | awk 'NR==1{print $2}')
    if [[ "$pv_ver" != "$unique" ]]; then
      echo "FAIL: pv version ($pv_ver) != Cargo.toml aprender-* pin ($unique)" >&2
      return 1
    fi
  fi
  echo "OK: 5 aprender-* leaf crates pinned equally at $unique (0.8X+)"
}

self_test() {
  local tmp
  tmp=$(mktemp -d)

  : > "$tmp/empty.toml"
  if check_cargo_toml "$tmp/empty.toml" 0 >/dev/null 2>&1; then
    cleanup_dir "$tmp"
    echo "SELF-TEST FAIL: empty Cargo.toml was accepted" >&2
    return 1
  fi

  cat > "$tmp/mismatch.toml" <<'EOF'
[dev-dependencies]
aprender-fft = "=0.81.0"
aprender-rand = "=0.81.0"
aprender-solve = "=0.80.0"
aprender-sparse = "=0.81.0"
aprender-tensor = "=0.81.0"
EOF
  if check_cargo_toml "$tmp/mismatch.toml" 0 >/dev/null 2>&1; then
    cleanup_dir "$tmp"
    echo "SELF-TEST FAIL: mismatched aprender versions were accepted" >&2
    return 1
  fi

  cat > "$tmp/stale.toml" <<'EOF'
[dev-dependencies]
aprender-fft = "=0.77.0"
aprender-rand = "=0.77.0"
aprender-solve = "=0.77.0"
aprender-sparse = "=0.77.0"
aprender-tensor = "=0.77.0"
EOF
  if check_cargo_toml "$tmp/stale.toml" 0 >/dev/null 2>&1; then
    cleanup_dir "$tmp"
    echo "SELF-TEST FAIL: stale 0.77.0 version was accepted" >&2
    return 1
  fi

  cat > "$tmp/good.toml" <<'EOF'
[dev-dependencies]
aprender-fft = "=0.81.0"
aprender-rand = "=0.81.0"
aprender-solve = "=0.81.0"
aprender-sparse = "=0.81.0"
aprender-tensor = "=0.81.0"
EOF
  check_cargo_toml "$tmp/good.toml" 0 >/dev/null

  sed 's/^\[dev-dependencies\]/[dependencies]/' "$tmp/good.toml" > "$tmp/built.toml"
  if check_cargo_toml "$tmp/built.toml" 0 >/dev/null 2>&1; then
    cleanup_dir "$tmp"
    echo "SELF-TEST FAIL: aprender crates in [dependencies] were accepted" >&2
    return 1
  fi
  cleanup_dir "$tmp"
  echo "SELF-TEST OK: all 5 assertions passed"
}

if [[ "${1:-}" == "--self-test" ]]; then
  self_test
elif [[ "${1:-}" == "--strict-cli" ]]; then
  check_cargo_toml "Cargo.toml" 1
else
  check_cargo_toml "${1:-Cargo.toml}" 0
fi
