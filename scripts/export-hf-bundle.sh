#!/usr/bin/env bash
# Package deterministic, SHA-256-sealed Hugging Face model (.apr) + verified dataset (.jsonl) bundle.
# Uploads to Hugging Face ONLY when HF_TOKEN and HF_REPO are set; 100% offline-safe in CI.
set -euo pipefail

SELF_TEST=0
OUT_DIR=""
LM_APR=""
POLICY_APR=""

while [ "$#" -gt 0 ]; do
  case "$1" in
    --self-test) SELF_TEST=1; shift ;;
    --out) [ "$#" -ge 2 ] || { echo "export-hf-bundle: --out needs a value" >&2; exit 2; }; OUT_DIR="$2"; shift 2 ;;
    --lm) [ "$#" -ge 2 ] || { echo "export-hf-bundle: --lm needs a value" >&2; exit 2; }; LM_APR="$2"; shift 2 ;;
    --policy) [ "$#" -ge 2 ] || { echo "export-hf-bundle: --policy needs a value" >&2; exit 2; }; POLICY_APR="$2"; shift 2 ;;
    -h|--help)
      echo "usage: $0 [--self-test] --out <dir> [--lm <lm.apr>] [--policy <policy.apr>]"
      exit 0
      ;;
    *) echo "export-hf-bundle: unknown arg $1" >&2; exit 2 ;;
  esac
done

export_bundle() {
  local dest="$1"
  local lm_path="$2"
  local pol_path="$3"
  shift 3

  mkdir -p "$dest/dataset" "$dest/model"
  local jsonl="$dest/dataset/ruchy-verified-corpus.jsonl"
  : > "$jsonl"

  local count=0
  local src_dir f sha bytes
  for src_dir in "$@"; do
    [ -d "$src_dir" ] || continue
    for f in "$src_dir"/*.ruchy "$src_dir"/*.yaml; do
      [ -f "$f" ] || continue
      sha=$(sha256sum "$f" | awk '{print $1}')
      bytes=$(wc -c < "$f" | awk '{print $1}')
      awk -v path="$f" -v sha="$sha" -v bytes="$bytes" '
        BEGIN { ORS=""; gsub(/\\/, "\\\\", path); gsub(/"/, "\\\"", path); printf "{\"path\":\"%s\",\"sha256\":\"%s\",\"bytes\":%s,\"source\":\"", path, sha, bytes }
        {
          gsub(/\\/, "\\\\"); gsub(/"/, "\\\""); gsub(/\t/, "\\t"); gsub(/\r/, ""); gsub(/[[:cntrl:]]/, "")
          printf "%s\\n", $0
        }
        END { printf "\"}\n" }
      ' "$f" >> "$jsonl"
      count=$((count + 1))
    done
  done

  if [ "$count" -eq 0 ]; then
    echo "export-hf-bundle: anti-vacuity failure: zero verified source files in $*" >&2
    return 1
  fi

  if [ -n "$lm_path" ]; then
    [ -f "$lm_path" ] || { echo "export-hf-bundle: missing LM .apr: $lm_path" >&2; return 1; }
    cp "$lm_path" "$dest/model/ruchy-lm.apr"
  fi
  if [ -n "$pol_path" ]; then
    [ -f "$pol_path" ] || { echo "export-hf-bundle: missing policy .apr: $pol_path" >&2; return 1; }
    cp "$pol_path" "$dest/model/ruchy-policy.apr"
  fi

  cat > "$dest/dataset/README.md" <<CARD
---
license: mit
task_categories:
  - text-generation
language:
  - code
tags:
  - ruchy
  - formal-verification
  - lean4
  - deterministic
---
# Ruchy Verified Code Corpus
Deterministically exported ($count verified source files across corpus, vs_rust, pure-YAML showcases, hot-loop benchmarks, and tutorials). Reproduce with:
\`bash scripts/export-hf-bundle.sh --out dist/hf\`
CARD

  cat > "$dest/model/README.md" <<MCARD
---
license: mit
tags:
  - ruchy
  - aprender
  - deterministic-transformer
  - rlvr
---
# Ruchy Embedded Deterministic LM & RL Policy (.apr)
SHA-256-sealed \`.apr\` weights: \`ruchy-lm.apr\` is trained with zero-FMA \`det_math\` (byte-identical across x86-64 and ARM64); \`ruchy-policy.apr\` is host-tuned from local benchmark timings.
Reproduce with \`ruchy lm --pretrain\` and \`ruchy lm --self-play\`.
MCARD

  (cd "$dest" && find dataset model -type f | LC_ALL=C sort | xargs sha256sum > MANIFEST.sha256)
  echo "export-hf-bundle: ok files=$count out=$dest"
}

if [ "$SELF_TEST" -eq 1 ]; then
  tmp_empty=$(mktemp -d)
  tmp_out=$(mktemp -d)
  # 1. Anti-vacuity: empty source dir MUST fail
  if export_bundle "$tmp_out/empty" "" "" "$tmp_empty" 2>/dev/null; then
    echo "self-test FAIL: empty source dir was accepted" >&2
    rm -f "$tmp_out/empty/dataset/ruchy-verified-corpus.jsonl" 2>/dev/null || true
    exit 1
  fi
  # 2. Missing LM .apr MUST fail
  if export_bundle "$tmp_out/badlm" "/nonexistent/missing.apr" "" "corpus" 2>/dev/null; then
    echo "self-test FAIL: missing LM .apr was accepted" >&2
    exit 1
  fi
  # 3. Valid multi-dir corpus export MUST succeed and seal MANIFEST.sha256
  export_bundle "$tmp_out/ok" "" "" "corpus" "examples/vs_rust" "examples/yaml" >/dev/null
  [ -s "$tmp_out/ok/MANIFEST.sha256" ] || { echo "self-test FAIL: empty MANIFEST.sha256" >&2; exit 1; }
  (cd "$tmp_out/ok" && sha256sum -c MANIFEST.sha256 >/dev/null)
  rm -f "$tmp_out/ok/MANIFEST.sha256" "$tmp_out/ok/dataset/ruchy-verified-corpus.jsonl" "$tmp_out/ok/dataset/README.md" "$tmp_out/ok/model/README.md"
  rmdir "$tmp_out/ok/dataset" "$tmp_out/ok/model" "$tmp_out/ok" 2>/dev/null || true
  rm -f "$tmp_out/empty/dataset/ruchy-verified-corpus.jsonl" "$tmp_out/badlm/dataset/ruchy-verified-corpus.jsonl" 2>/dev/null || true
  rmdir "$tmp_out/empty/dataset" "$tmp_out/empty/model" "$tmp_out/empty" "$tmp_out/badlm/dataset" "$tmp_out/badlm/model" "$tmp_out/badlm" "$tmp_out" "$tmp_empty" 2>/dev/null || true
  echo "export-hf-bundle: --self-test PASS"
  exit 0
fi

if [ -z "$OUT_DIR" ]; then
  echo "export-hf-bundle: --out <dir> required" >&2
  exit 2
fi

export_bundle "$OUT_DIR" "$LM_APR" "$POLICY_APR" "corpus" "examples/vs_rust" "examples/yaml" "benchmarks/vs_rust_hot" "docs/tutorials/examples"

if [ -n "${HF_TOKEN:-}" ] && [ -n "${HF_REPO:-}" ]; then
  if command -v hf >/dev/null 2>&1; then
    hf upload "$HF_REPO" "$OUT_DIR" --repo-type model
  elif command -v huggingface-cli >/dev/null 2>&1; then
    huggingface-cli upload "$HF_REPO" "$OUT_DIR" --repo-type model
  else
    echo "export-hf-bundle: HF_TOKEN set but neither hf nor huggingface-cli found" >&2
    exit 1
  fi
fi
