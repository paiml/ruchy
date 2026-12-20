#!/usr/bin/env bash
# Package deterministic, SHA-256-sealed Hugging Face model (.apr) + source corpus (.jsonl)
# + 5-artifact self-play bundle. Uploads ONLY when HF_TOKEN and HF_REPO are set.
set -euo pipefail

SELF_TEST=0
OUT_DIR=""
LM_APR=""
POLICY_APR=""
TRIPLES_DIR=""

while [ "$#" -gt 0 ]; do
  case "$1" in
    --self-test) SELF_TEST=1; shift ;;
    --out) [ "$#" -ge 2 ] || { echo "export-hf-bundle: --out needs a value" >&2; exit 2; }; OUT_DIR="$2"; shift 2 ;;
    --lm) [ "$#" -ge 2 ] || { echo "export-hf-bundle: --lm needs a value" >&2; exit 2; }; LM_APR="$2"; shift 2 ;;
    --policy) [ "$#" -ge 2 ] || { echo "export-hf-bundle: --policy needs a value" >&2; exit 2; }; POLICY_APR="$2"; shift 2 ;;
    --triples) [ "$#" -ge 2 ] || { echo "export-hf-bundle: --triples needs a value" >&2; exit 2; }; TRIPLES_DIR="$2"; shift 2 ;;
    -h|--help)
      echo "usage: $0 [--self-test] --out <dir> [--lm <lm.apr>] [--policy <policy.apr>] [--triples <dir>]"
      exit 0
      ;;
    *) echo "export-hf-bundle: unknown arg $1" >&2; exit 2 ;;
  esac
done

verify_and_copy_triples() {
  local tdir="$1"
  local out_triples="$2"
  local manifest="$tdir/triples.jsonl"
  [ -f "$manifest" ] || { echo "export-hf-bundle: missing $manifest" >&2; return 1; }
  mkdir -p "$out_triples"
  local entries=0
  local parsed pair fname expected status actual
  parsed=$(awk '
    {
      s = $0; row_c = 0; delete seen
      while (match(s, /"file":"[^"]+","sha256":"[0-9a-f]+","status":"[^"]+"/)) {
        m = substr(s, RSTART, RLENGTH)
        sub(/^"file":"/, "", m)
        sub(/","sha256":"/, "|", m)
        sub(/","status":"/, "|", m)
        sub(/"$/, "", m)
        split(m, p, "|")
        if (p[1] in seen) {
          printf("export-hf-bundle: duplicate artifact %s on line %d\n", p[1], NR) > "/dev/stderr"
          exit 1
        }
        seen[p[1]] = 1
        print m
        row_c++
        s = substr(s, RSTART + RLENGTH)
      }
      if (NF > 0 && row_c != 5) {
        printf("export-hf-bundle: expected 5 distinct artifacts on line %d, got %d\n", NR, row_c) > "/dev/stderr"
        exit 1
      }
    }
  ' "$manifest") || return 1
  while IFS= read -r pair; do
    [ -z "$pair" ] && continue
    fname=$(printf "%s\n" "$pair" | awk -F'|' '{print $1}')
    expected=$(printf "%s\n" "$pair" | awk -F'|' '{print $2}')
    status=$(printf "%s\n" "$pair" | awk -F'|' '{print $3}')
    case "$fname" in
      */*|*..*|"") echo "export-hf-bundle: unsafe triple path $fname" >&2; return 1 ;;
    esac
    if [ "${#expected}" -ne 64 ]; then
      echo "export-hf-bundle: non-64-hex sha256 on $fname" >&2
      return 1
    fi
    case "$status" in
      vm-jit-parity|proved-elided|emitted-checked|proved|no-obligations|emitted-unchecked|stub-unchecked|stub-checked|schema-checked) ;;
      *) echo "export-hf-bundle: invalid triple status $status on $fname" >&2; return 1 ;;
    esac
    if [ -L "$tdir/$fname" ] || [ ! -f "$tdir/$fname" ]; then
      echo "export-hf-bundle: missing or symlink triple file $tdir/$fname" >&2
      return 1
    fi
    actual=$(sha256sum "$tdir/$fname" | awk '{print $1}')
    if [ "$actual" != "$expected" ]; then
      echo "export-hf-bundle: sha256 mismatch on $tdir/$fname (expected $expected, got $actual)" >&2
      return 1
    fi
    cp -- "$tdir/$fname" "$out_triples/$fname" # bashrs disable-line=SEC010 (fname validated above: no / or .. and not symlink)
    entries=$((entries + 1))
  done <<< "$parsed"
  if [ "$entries" -eq 0 ]; then
    echo "export-hf-bundle: anti-vacuity failure: zero verified triple entries in $manifest" >&2
    return 1
  fi
}

export_bundle() {
  local dest="$1"
  local lm_path="$2"
  local pol_path="$3"
  local tdir="$4"
  shift 4

  if [ -z "$dest" ] || [ "$dest" = "/" ]; then
    echo "export-hf-bundle: invalid destination $dest" >&2
    return 1
  fi
  rm -rf "$dest/dataset" "$dest/model"
  mkdir -p "$dest/dataset" "$dest/model"
  local jsonl="$dest/dataset/ruchy-source-corpus.jsonl"
  : > "$jsonl"

  local count=0
  local src_dir f sha bytes
  for src_dir in "$@"; do
    if [ ! -d "$src_dir" ]; then
      echo "export-hf-bundle: missing source directory $src_dir" >&2
      return 1
    fi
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
    echo "export-hf-bundle: anti-vacuity failure: zero source files in $*" >&2
    return 1
  fi

  if [ -n "$tdir" ]; then
    verify_and_copy_triples "$tdir" "$dest/dataset/triples" || return 1
    cp "$tdir/triples.jsonl" "$dest/dataset/ruchy-self-play-5tuples.jsonl"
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
# Ruchy Source Corpus & 5-Artifact Self-Play Bundle
Deterministically exported ($count repository source files across corpus, vs_rust, pure-YAML showcases, hot-loop benchmarks, and tutorials; plus optional 5-tuple self-play artifacts and manifest covering .ruchy, .rs, .lean, .rt, and .contract.yaml with explicit per-artifact status).
Reproduce with: \`bash scripts/export-hf-bundle.sh --out dist/hf\`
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
  if [ -z "$tmp_out" ] || [ "$tmp_out" = "/" ] || [ -z "$tmp_empty" ] || [ "$tmp_empty" = "/" ]; then
    echo "self-test FAIL: invalid temp dir" >&2
    exit 1
  fi
  trap 'if [ -n "${tmp_out:-}" ] && [ "$tmp_out" != "/" ]; then rm -rf "$tmp_out"; fi; if [ -n "${tmp_empty:-}" ] && [ "$tmp_empty" != "/" ]; then rm -rf "$tmp_empty"; fi' EXIT
  if export_bundle "$tmp_out/empty" "" "" "" "$tmp_empty" 2>/dev/null; then
    echo "self-test FAIL: empty source dir was accepted" >&2
    exit 1
  fi
  if export_bundle "$tmp_out/badlm" "$tmp_empty/nope.apr" "" "" corpus 2>/dev/null; then
    echo "self-test FAIL: missing .apr was accepted" >&2
    exit 1
  fi
  mkdir -p "$tmp_empty/bad_triples"
  printf 'def main : Int := 1\n' > "$tmp_empty/bad_triples/round_1.ruchy"
  good_sha=$(sha256sum "$tmp_empty/bad_triples/round_1.ruchy" | awk '{print $1}')
  printf '{"round":1,"ruchy":{"file":"round_1.ruchy","sha256":"%s","status":"vm-jit-parity"}}\n' "$good_sha" > "$tmp_empty/bad_triples/triples.jsonl"
  if export_bundle "$tmp_out/badt" "" "" "$tmp_empty/bad_triples" corpus 2>/dev/null; then
    echo "self-test FAIL: valid-hash <5-artifact triples row was accepted" >&2
    exit 1
  fi
  printf '{"round":1,"a":{"file":"round_1.ruchy","sha256":"%s","status":"vm-jit-parity"},"b":{"file":"round_1.ruchy","sha256":"%s","status":"emitted-checked"},"c":{"file":"round_1.ruchy","sha256":"%s","status":"no-obligations"},"d":{"file":"round_1.ruchy","sha256":"%s","status":"stub-unchecked"},"e":{"file":"round_1.ruchy","sha256":"%s","status":"schema-checked"}}\n' "$good_sha" "$good_sha" "$good_sha" "$good_sha" "$good_sha" > "$tmp_empty/bad_triples/triples.jsonl"
  if export_bundle "$tmp_out/dup" "" "" "$tmp_empty/bad_triples" corpus 2>/dev/null; then
    echo "self-test FAIL: duplicate-file 5-seat triples row was accepted" >&2
    exit 1
  fi
  export_bundle "$tmp_out/ok" "" "" "" corpus >/dev/null
  [ -f "$tmp_out/ok/MANIFEST.sha256" ] || { echo "self-test FAIL: missing MANIFEST.sha256" >&2; exit 1; }
  (cd "$tmp_out/ok" && sha256sum -c MANIFEST.sha256 >/dev/null)
  echo "export-hf-bundle: --self-test PASS"
  exit 0
fi

[ -n "$OUT_DIR" ] || { echo "export-hf-bundle: --out <dir> is required" >&2; exit 2; }
export_bundle "$OUT_DIR" "$LM_APR" "$POLICY_APR" "$TRIPLES_DIR" corpus examples/vs_rust examples/yaml benchmarks/vs_rust_hot docs/tutorials/examples

if [ -n "${HF_TOKEN:-}" ] && [ -n "${HF_REPO:-}" ]; then
  if command -v hf >/dev/null 2>&1; then
    hf upload "$HF_REPO" "$OUT_DIR" --repo-type dataset
  else
    echo "export-hf-bundle: HF_TOKEN set but 'hf' CLI not installed; skipping upload" >&2
    exit 1
  fi
fi
