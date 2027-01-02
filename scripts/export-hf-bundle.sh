#!/usr/bin/env bash
# Package deterministic, SHA-256-sealed split Hugging Face bundles:
#   - model/   -> paiml/ruchy-lm      (--repo-type model)
#   - dataset/ -> paiml/ruchy-corpus  (--repo-type dataset)
#
# Unified Spec v3.1 (Phase 1, FALSIFY-RUCHY-08):
# - Excludes benchmarks/vs_rust_hot/**, benches/**, *sealed_test*, *eval*, *synthetic*
# - Supports --target-tag <TAG> via detached read-only git worktree
# - Filters hardcoded gold fallbacks & deduplicates triples under legacy-v0 / v1 labels
# - Dual license (MIT OR Apache-2.0), honest aprender-lm-v1 & host-tuned policy labels
# - Pure curl HF Hub Commit API (zero unpinned uvx, zero broken Python shebangs)
# - Supports --verify-anonymous for clean-tempdir pinned-commit sha256sum -c verification
set -euo pipefail

SELF_TEST=0
OUT_DIR=""
LM_APR=""
POLICY_APR=""
TRIPLES_DIR=""
TARGET_TAG=""
TRIPLES_SCHEMA="legacy-v0"
LM_FORMAT_LABEL="aprender-lm-v1 (legacy ASCII hex baseline)"
MODEL_REPO=""
DATASET_REPO=""
VERIFY_ANON=0
VERIFY_MODEL_SHA=""
VERIFY_DATASET_SHA=""

while [ "$#" -gt 0 ]; do
  case "$1" in
    --self-test) SELF_TEST=1; shift ;;
    --out) [ "$#" -ge 2 ] || { echo "export-hf-bundle: --out needs a value" >&2; exit 2; }; OUT_DIR="$2"; shift 2 ;;
    --lm) [ "$#" -ge 2 ] || { echo "export-hf-bundle: --lm needs a value" >&2; exit 2; }; LM_APR="$2"; shift 2 ;;
    --policy) [ "$#" -ge 2 ] || { echo "export-hf-bundle: --policy needs a value" >&2; exit 2; }; POLICY_APR="$2"; shift 2 ;;
    --triples) [ "$#" -ge 2 ] || { echo "export-hf-bundle: --triples needs a value" >&2; exit 2; }; TRIPLES_DIR="$2"; shift 2 ;;
    --target-tag) [ "$#" -ge 2 ] || { echo "export-hf-bundle: --target-tag needs a value" >&2; exit 2; }; TARGET_TAG="$2"; shift 2 ;;
    --triples-schema) [ "$#" -ge 2 ] || { echo "export-hf-bundle: --triples-schema needs a value" >&2; exit 2; }; TRIPLES_SCHEMA="$2"; shift 2 ;;
    --lm-format) [ "$#" -ge 2 ] || { echo "export-hf-bundle: --lm-format needs a value" >&2; exit 2; }; LM_FORMAT_LABEL="$2"; shift 2 ;;
    --model-repo) [ "$#" -ge 2 ] || { echo "export-hf-bundle: --model-repo needs a value" >&2; exit 2; }; MODEL_REPO="$2"; shift 2 ;;
    --dataset-repo) [ "$#" -ge 2 ] || { echo "export-hf-bundle: --dataset-repo needs a value" >&2; exit 2; }; DATASET_REPO="$2"; shift 2 ;;
    --verify-anonymous) VERIFY_ANON=1; shift ;;
    --model-sha) [ "$#" -ge 2 ] || { echo "export-hf-bundle: --model-sha needs a value" >&2; exit 2; }; VERIFY_MODEL_SHA="$2"; shift 2 ;;
    --dataset-sha) [ "$#" -ge 2 ] || { echo "export-hf-bundle: --dataset-sha needs a value" >&2; exit 2; }; VERIFY_DATASET_SHA="$2"; shift 2 ;;
    -h|--help)
      echo "usage: $0 [--self-test] --out <dir> [--lm <lm.apr>] [--policy <policy.apr>] [--triples <dir>] [--target-tag <tag>] [--triples-schema legacy-v0|five-artifact-v1] [--model-repo <repo>] [--dataset-repo <repo>] [--verify-anonymous --model-sha <sha> --dataset-sha <sha>]"
      exit 0
      ;;
    *) echo "export-hf-bundle: unknown arg $1" >&2; exit 2 ;;
  esac
done

# Anti-leakage exclusion guard (Opus #1, FALSIFY-RUCHY-08)
is_excluded_path() {
  local p="$1"
  case "$p" in
    *benchmarks/vs_rust_hot*|*benches/*|*sealed_test*|*eval_tasks*|*eval-tasks*|*eval/*|*synthetic*) return 0 ;;
    *) return 1 ;;
  esac
}

# Hardcoded gold strings from src/lm/self_play.rs:249-252 (Fix #10)
is_hardcoded_gold_file() {
  local f="$1"
  local sha
  sha=$(sha256sum "$f" | awk '{print $1}')
  local g1 g2 g3
  g1=$(printf 'def main : Int := 2 + 2\n' | sha256sum | awk '{print $1}')
  g2=$(printf 'def f (x : Int) : Int := if x > -1000 && x < 1000 then x + 1 else 0\ndef main : Int := f 41\n' | sha256sum | awk '{print $1}')
  g3=$(printf 'def sq (n : Int) : Int := if n >= 0 && n <= 1000 then n * 7 else 0\ndef main : Int := sq 7\n' | sha256sum | awk '{print $1}')
  [ "$sha" = "$g1" ] || [ "$sha" = "$g2" ] || [ "$sha" = "$g3" ]
}

verify_and_copy_triples() {
  local tdir="$1"
  local out_triples="$2"
  local out_manifest="$3"
  local manifest="$tdir/triples.jsonl"
  [ -f "$manifest" ] || { echo "export-hf-bundle: missing $manifest" >&2; return 1; }
  mkdir -p "$out_triples"
  : > "$out_manifest"

  local total_rows=0
  local kept_unique=0
  local skipped_gold=0
  local seen_hashes=""
  local line parsed pair fname expected status actual row_ruchy_sha row_is_gold

  while IFS= read -r line; do
    [ -z "$line" ] && continue
    total_rows=$((total_rows + 1))
    parsed=$(printf "%s\n" "$line" | awk '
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
            printf("export-hf-bundle: duplicate artifact %s\n", p[1]) > "/dev/stderr"
            exit 1
          }
          seen[p[1]] = 1
          print m
          row_c++
          s = substr(s, RSTART + RLENGTH)
        }
        if (row_c != 5) {
          printf("export-hf-bundle: expected 5 distinct artifacts, got %d\n", row_c) > "/dev/stderr"
          exit 1
        }
      }
    ') || return 1

    row_ruchy_sha=""
    row_is_gold=0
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
        vm-jit-parity|proved-elided|emitted-checked|proved|no-obligations|emitted-unchecked|stub-unchecked|stub-checked|schema-checked|refused|parsed|built-unproved|memory-safe-proved|contract-proved) ;;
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
      case "$fname" in
        *.ruchy)
          row_ruchy_sha="$actual"
          if is_hardcoded_gold_file "$tdir/$fname"; then
            row_is_gold=1
          fi
          ;;
      esac
    done <<< "$parsed"

    if [ "$row_is_gold" -eq 1 ]; then
      skipped_gold=$((skipped_gold + 1))
      continue
    fi
    case " $seen_hashes " in
      *" $row_ruchy_sha "*) continue ;;
    esac
    seen_hashes="$seen_hashes $row_ruchy_sha"

    while IFS= read -r pair; do
      [ -z "$pair" ] && continue
      fname=$(printf "%s\n" "$pair" | awk -F'|' '{print $1}')
      cp -- "$tdir/$fname" "$out_triples/$fname" # bashrs disable-line=SEC010 (fname validated above: no / or .. and not symlink)
    done <<< "$parsed"
    printf "%s\n" "$line" >> "$out_manifest"
    kept_unique=$((kept_unique + 1))
  done < "$manifest"

  if [ "$total_rows" -eq 0 ]; then
    echo "export-hf-bundle: anti-vacuity failure: zero rows in $manifest" >&2
    return 1
  fi
  if [ "$kept_unique" -eq 0 ]; then
    if [ -n "$out_triples" ] && [ "$out_triples" != "/" ]; then
      rm -rf "$out_triples"
    fi
    rm -f "$out_manifest"
  fi
  echo "export-hf-bundle: triples total=$total_rows unique_non_gold=$kept_unique skipped_gold=$skipped_gold schema=$TRIPLES_SCHEMA" >&2
  echo "$kept_unique"
}

export_bundle() {
  local dest="$1"
  local lm_path="$2"
  local pol_path="$3"
  local tdir="$4"
  local src_root="$5"
  shift 5

  if [ -z "$dest" ] || [ "$dest" = "/" ]; then
    echo "export-hf-bundle: invalid destination $dest" >&2
    return 1
  fi
  rm -rf "$dest/dataset" "$dest/model"
  mkdir -p "$dest/dataset" "$dest/model"
  local jsonl="$dest/dataset/ruchy-source-corpus.jsonl"
  : > "$jsonl"

  local count=0
  local rel_dir full_dir every f rel_path sha bytes
  for rel_dir in "$@"; do
    if is_excluded_path "$rel_dir"; then
      echo "export-hf-bundle: REFUSED excluded source directory $rel_dir (FALSIFY-RUCHY-08)" >&2
      return 1
    fi
    full_dir="$src_root/$rel_dir"
    if [ ! -d "$full_dir" ]; then
      echo "export-hf-bundle: missing source directory $full_dir" >&2
      return 1
    fi
    # Such a folder holds one file of each kind. The others are written from its table.
    every=""
    if [ -f "$full_dir/variants.txt" ]; then
      every=$(mktemp -d) || return 1
      local ruchy_bin=""
      if [ -n "${RUCHY:-}" ]; then
        ruchy_bin="$RUCHY"
      elif [ -n "${RUCHY_BIN:-}" ]; then
        ruchy_bin="$RUCHY_BIN"
      elif ruchy_bin=$(command -v ruchy 2>/dev/null); then
        :
      elif [ -x "$src_root/target/release/ruchy" ]; then
        ruchy_bin="$src_root/target/release/ruchy"
      elif [ -x "$src_root/target/debug/ruchy" ]; then
        ruchy_bin="$src_root/target/debug/ruchy"
      else
        rm -rf "${every:?}"
        echo "export-hf-bundle: cannot find ruchy binary (set RUCHY)" >&2
        return 1
      fi
      if ! "$ruchy_bin" run "$src_root/scripts/examples.ruchy" -- "$full_dir" "$every"; then
        rm -rf "${every:?}"
        echo "export-hf-bundle: cannot write the variants of $rel_dir" >&2
        return 1
      fi
      full_dir="$every"
    fi
    for f in "$full_dir"/*.ruchy "$full_dir"/*.yaml; do
      [ -f "$f" ] || continue
      rel_path="$rel_dir/$(basename "$f")"
      if is_excluded_path "$rel_path"; then
        echo "export-hf-bundle: REFUSED excluded source file $rel_path (FALSIFY-RUCHY-08)" >&2
        if [ -n "$every" ]; then rm -rf "$every"; fi
        return 1
      fi
      sha=$(sha256sum "$f" | awk '{print $1}')
      bytes=$(wc -c < "$f" | awk '{print $1}')
      awk -v path="$rel_path" -v sha="$sha" -v bytes="$bytes" '
        BEGIN { ORS=""; gsub(/\\/, "\\\\", path); gsub(/"/, "\\\"", path); printf "{\"path\":\"%s\",\"sha256\":\"%s\",\"bytes\":%s,\"source\":\"", path, sha, bytes }
        {
          gsub(/\\/, "\\\\"); gsub(/"/, "\\\""); gsub(/\t/, "\\t"); gsub(/\r/, ""); gsub(/[[:cntrl:]]/, "")
          printf "%s\\n", $0
        }
        END { printf "\"}\n" }
      ' "$f" >> "$jsonl"
      count=$((count + 1))
    done
    if [ -n "$every" ]; then rm -rf "$every"; fi
  done

  if [ "$count" -eq 0 ]; then
    echo "export-hf-bundle: anti-vacuity failure: zero source files in $*" >&2
    return 1
  fi

  local unique_triples=0
  local triples_file="ruchy-triples-legacy-v0.jsonl"
  if [ "$TRIPLES_SCHEMA" = "five-artifact-v1" ]; then
    triples_file="ruchy-five-artifact-v1.jsonl"
  fi
  if [ -n "$tdir" ]; then
    unique_triples=$(verify_and_copy_triples "$tdir" "$dest/dataset/triples" "$dest/dataset/$triples_file") || return 1
  fi

  if [ -n "$lm_path" ]; then
    [ -f "$lm_path" ] || { echo "export-hf-bundle: missing LM .apr: $lm_path" >&2; return 1; }
    cp "$lm_path" "$dest/model/ruchy-lm.apr"
  fi
  if [ -n "$pol_path" ]; then
    [ -f "$pol_path" ] || { echo "export-hf-bundle: missing policy .apr: $pol_path" >&2; return 1; }
    cp "$pol_path" "$dest/model/ruchy-policy.apr"
  fi

  local tag_note="${TARGET_TAG:-working-tree}"
  cat > "$dest/dataset/README.md" <<CARD
---
license:
  - mit
  - apache-2.0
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
# Ruchy Source Corpus (\`paiml/ruchy-corpus\`)

- **License:** \`MIT OR Apache-2.0\` (matches \`Cargo.toml\`)
- **Provenance:** Exported from git ref \`${tag_note}\`
- **Source files:** ${count} clean repository files (\`corpus/\`, \`examples/vs_rust/\`, \`examples/yaml/\`, \`docs/tutorials/examples/\`).
- **Exclusions (anti-leakage):** \`benchmarks/vs_rust_hot/**\`, \`benches/**\`, \`*sealed_test*\`, \`*eval*\`, and \`*synthetic*\` are strictly excluded.
- **Self-play triples (\`${TRIPLES_SCHEMA}\`):** ${unique_triples} deduplicated non-gold records (hardcoded gold fallbacks excluded).

Verify integrity anonymously:
\`\`\`bash
sha256sum -c MANIFEST.sha256
\`\`\`
CARD

  cat > "$dest/model/README.md" <<MCARD
---
license:
  - mit
  - apache-2.0
tags:
  - ruchy
  - aprender
  - deterministic-transformer
  - rlvr
---
# Ruchy Embedded Deterministic LM & RL Policy (\`paiml/ruchy-lm\`)

- **License:** \`MIT OR Apache-2.0\` (matches \`Cargo.toml\`)
- **Provenance:** Exported from git ref \`${tag_note}\`
- **\`ruchy-lm.apr\` format:** \`${LM_FORMAT_LABEL}\` — trained with zero-FMA \`det_math\` (byte-identical across x86-64 and ARM64).
- **\`ruchy-policy.apr\` note:** **host-tuned (non-cross-arch-deterministic)** from local benchmark timings.

Verify integrity anonymously:
\`\`\`bash
sha256sum -c MANIFEST.sha256
\`\`\`
MCARD

  (cd "$dest/model" && find . -maxdepth 3 -type f ! -name 'MANIFEST.sha256' | sed 's|^\./||' | LC_ALL=C sort | xargs sha256sum > MANIFEST.sha256)
  (cd "$dest/dataset" && find . -maxdepth 4 -type f ! -name 'MANIFEST.sha256' | sed 's|^\./||' | LC_ALL=C sort | xargs sha256sum > MANIFEST.sha256)
  (cd "$dest" && find dataset model -type f ! -name 'MANIFEST.sha256' | LC_ALL=C sort | xargs sha256sum > MANIFEST.sha256)
  echo "export-hf-bundle: ok files=$count unique_triples=$unique_triples tag=$tag_note out=$dest"
}

hf_check_auth() {
  [ -n "${HF_TOKEN:-}" ] || { echo "export-hf-bundle: HF_TOKEN is required for upload" >&2; return 1; }
  local who
  who=$(curl -fsSL -H "Authorization: Bearer ${HF_TOKEN}" "https://huggingface.co/api/whoami-v2" 2>/dev/null) || {
    echo "export-hf-bundle: HF whoami-v2 auth check failed" >&2
    return 1
  }
  case "$who" in
    *'"name":"'*) return 0 ;;
    *) echo "export-hf-bundle: unexpected whoami-v2 payload" >&2; return 1 ;;
  esac
}

hf_ensure_repo() {
  local repo_type="$1"
  local repo_id="$2"
  local org name payload http_code
  org=$(printf "%s\n" "$repo_id" | awk -F'/' '{print $1}')
  name=$(printf "%s\n" "$repo_id" | awk -F'/' '{print $2}')
  payload=$(printf '{"type":"%s","name":"%s","organization":"%s","private":false}' "$repo_type" "$name" "$org")
  http_code=$(curl -sS -o /dev/null -w "%{http_code}" \
    -X POST "https://huggingface.co/api/repos/create" \
    -H "Authorization: Bearer ${HF_TOKEN}" \
    -H "Content-Type: application/json" \
    -d "$payload" 2>/dev/null || echo "000")
  case "$http_code" in
    200|201|409) return 0 ;;
    *) echo "export-hf-bundle: failed to ensure HF ${repo_type} repo ${repo_id} (HTTP ${http_code})" >&2; return 1 ;;
  esac
}

hf_upload_dir() {
  local repo_type="$1"
  local repo_id="$2"
  local dir="$3"
  local summary="$4"
  local api_kind="models"
  [ "$repo_type" = "dataset" ] && api_kind="datasets"

  hf_ensure_repo "$repo_type" "$repo_id" || return 1

  local ndjson resp commit_sha f rel b64
  ndjson=$(mktemp)
  resp=$(mktemp)
  trap 'rm -f "${ndjson:-}" "${resp:-}"' RETURN

  printf '{"key":"header","value":{"summary":"%s"}}\n' "$summary" > "$ndjson"
  while IFS= read -r rel; do
    [ -z "$rel" ] && continue
    f="$dir/$rel"
    b64=$(base64 -w 0 "$f")
    printf '{"key":"file","value":{"content":"%s","path":"%s","encoding":"base64"}}\n' "$b64" "$rel" >> "$ndjson"
  done < <(cd "$dir" && find . -type f | sed 's|^\./||' | LC_ALL=C sort)

  local http_code
  http_code=$(curl -sS -o "$resp" -w "%{http_code}" \
    -X POST "https://huggingface.co/api/${api_kind}/${repo_id}/commit/main" \
    -H "Authorization: Bearer ${HF_TOKEN}" \
    -H "Content-Type: application/x-ndjson" \
    --data-binary "@$ndjson" 2>/dev/null || echo "000")

  if [ "$http_code" != "200" ] && [ "$http_code" != "201" ]; then
    echo "export-hf-bundle: HF commit failed for ${api_kind}/${repo_id} (HTTP ${http_code}): $(head -c 300 "$resp")" >&2
    return 1
  fi
  commit_sha=$(awk '
    match($0, /"commitOid":"[0-9a-f]+"/) {
      s = substr($0, RSTART + 13, RLENGTH - 14)
      print s
      exit
    }
  ' "$resp")
  if [ -z "$commit_sha" ]; then
    commit_sha=$(awk '
      match($0, /commit\/[0-9a-f]{40}/) {
        s = substr($0, RSTART + 7, 40)
        print s
        exit
      }
    ' "$resp")
  fi
  if [ -z "$commit_sha" ]; then
    echo "export-hf-bundle: missing commitOid in HF response: $(head -c 200 "$resp")" >&2
    return 1
  fi
  echo "$commit_sha"
}

verify_repo_anonymous() {
  local repo_type="$1"
  local repo_id="$2"
  local commit_sha="$3"
  local base_url tmp_v rel expected_line
  if [ "$repo_type" = "dataset" ]; then
    base_url="https://huggingface.co/datasets/${repo_id}/resolve/${commit_sha}"
  else
    base_url="https://huggingface.co/${repo_id}/resolve/${commit_sha}"
  fi
  tmp_v=$(mktemp -d)
  if [ -z "$tmp_v" ] || [ "$tmp_v" = "/" ]; then
    echo "export-hf-bundle: invalid temp dir" >&2
    return 1
  fi
  trap 'if [ -n "${tmp_v:-}" ] && [ "$tmp_v" != "/" ]; then rm -rf "$tmp_v"; fi' RETURN

  # Strictly anonymous fetch (env -u HF_TOKEN) with --max-time 30
  env -u HF_TOKEN curl -fsSL --max-time 30 "${base_url}/MANIFEST.sha256" -o "$tmp_v/MANIFEST.sha256" || {
    echo "export-hf-bundle: anonymous fetch failed for ${base_url}/MANIFEST.sha256" >&2
    return 1
  }
  # Full remote tree leakage check (catches files left over from earlier commits, Fable52 P1 #17)
  local tree_url tree_json
  if [ "$repo_type" = "dataset" ]; then
    tree_url="https://huggingface.co/api/datasets/${repo_id}/tree/${commit_sha}?recursive=true"
  else
    tree_url="https://huggingface.co/api/models/${repo_id}/tree/${commit_sha}?recursive=true"
  fi
  tree_json=$(env -u HF_TOKEN curl -fsSL --max-time 30 "$tree_url" 2>/dev/null) || {
    echo "export-hf-bundle: anonymous tree listing failed for ${tree_url}" >&2
    return 1
  }
  while IFS= read -r remote_path; do
    [ -z "$remote_path" ] && continue
    if is_excluded_path "$remote_path"; then
      echo "export-hf-bundle: REMOTE TREE LEAKAGE DETECTED in ${repo_id}@${commit_sha}: ${remote_path}" >&2
      return 1
    fi
  done <<EOF_TREE
$(printf "%s\n" "$tree_json" | awk '{ s=$0; while (match(s, /"path":"[^"]+"/)) { p=substr(s, RSTART+8, RLENGTH-9); print p; s=substr(s, RSTART+RLENGTH) } }')
EOF_TREE

  while IFS= read -r expected_line; do
    [ -z "$expected_line" ] && continue
    rel=$(printf "%s\n" "$expected_line" | awk '{print $2}')
    # Path traversal defense (Fable52 P1 #16): refuse leading / or .. components
    case "$rel" in
      ""|/*|*../*|*/..|..)
        echo "export-hf-bundle: UNSAFE MANIFEST PATH in ${repo_id}@${commit_sha}: ${rel}" >&2
        return 1
        ;;
    esac
    if is_excluded_path "$rel"; then
      echo "export-hf-bundle: LEAKAGE DETECTED in ${repo_id}@${commit_sha}: ${rel}" >&2
      return 1
    fi
    mkdir -p "$tmp_v/$(dirname "$rel")"
    env -u HF_TOKEN curl -fsSL --max-time 30 "${base_url}/${rel}" -o "$tmp_v/$rel" || {
      echo "export-hf-bundle: anonymous fetch failed for ${base_url}/${rel}" >&2
      return 1
    }
  done < "$tmp_v/MANIFEST.sha256"

  (cd "$tmp_v" && sha256sum -c MANIFEST.sha256 >/dev/null) || {
    echo "export-hf-bundle: sha256sum -c MANIFEST.sha256 FAILED for ${repo_id}@${commit_sha}" >&2
    return 1
  }
  if [ ! -f "$tmp_v/README.md" ] || ! grep -Fq "MIT OR Apache-2.0" "$tmp_v/README.md"; then
    echo "export-hf-bundle: missing README.md or license mismatch in ${repo_id}@${commit_sha}" >&2
    return 1
  fi
  echo "PASS verify-anonymous: ${repo_type} ${repo_id}@${commit_sha} (sha256sum -c + full tree 0 leakage + dual license)"
}

if [ "$SELF_TEST" -eq 1 ]; then
  tmp_empty=$(mktemp -d)
  tmp_out=$(mktemp -d)
  if [ -z "$tmp_out" ] || [ "$tmp_out" = "/" ] || [ -z "$tmp_empty" ] || [ "$tmp_empty" = "/" ]; then
    echo "self-test FAIL: invalid temp dir" >&2
    exit 1
  fi
  trap 'if [ -n "${tmp_out:-}" ] && [ "$tmp_out" != "/" ]; then rm -rf "$tmp_out"; fi; if [ -n "${tmp_empty:-}" ] && [ "$tmp_empty" != "/" ]; then rm -rf "$tmp_empty"; fi' EXIT

  if export_bundle "$tmp_out/empty" "" "" "" "$tmp_empty" "." 2>/dev/null; then
    echo "self-test FAIL: empty source dir was accepted" >&2
    exit 1
  fi
  if export_bundle "$tmp_out/badlm" "$tmp_empty/nope.apr" "" "" "." corpus 2>/dev/null; then
    echo "self-test FAIL: missing .apr was accepted" >&2
    exit 1
  fi
  # FALSIFY-RUCHY-08 canary: benchmarks/vs_rust_hot MUST be refused
  mkdir -p "$tmp_empty/benchmarks/vs_rust_hot"
  printf 'def main : Int := 7\n' > "$tmp_empty/benchmarks/vs_rust_hot/canary.ruchy"
  if export_bundle "$tmp_out/leak" "" "" "" "$tmp_empty" "benchmarks/vs_rust_hot" 2>/dev/null; then
    echo "self-test FAIL: benchmarks/vs_rust_hot canary was NOT refused" >&2
    exit 1
  fi
  # Hardcoded gold fallback filter test
  mkdir -p "$tmp_empty/gold_triples"
  printf 'def main : Int := 2 + 2\n' > "$tmp_empty/gold_triples/round_1.ruchy"
  printf 'pub fn main() {}\n' > "$tmp_empty/gold_triples/round_1.rs"
  printf -- '-- ok\n' > "$tmp_empty/gold_triples/round_1.lean"
  printf 'fn main() -> u8 { 0 }\n' > "$tmp_empty/gold_triples/round_1.rt"
  printf 'contract: ok\n' > "$tmp_empty/gold_triples/round_1.contract.yaml"
  s1=$(sha256sum "$tmp_empty/gold_triples/round_1.ruchy" | awk '{print $1}')
  s2=$(sha256sum "$tmp_empty/gold_triples/round_1.rs" | awk '{print $1}')
  s3=$(sha256sum "$tmp_empty/gold_triples/round_1.lean" | awk '{print $1}')
  s4=$(sha256sum "$tmp_empty/gold_triples/round_1.rt" | awk '{print $1}')
  s5=$(sha256sum "$tmp_empty/gold_triples/round_1.contract.yaml" | awk '{print $1}')
  printf '{"round":1,"ruchy":{"file":"round_1.ruchy","sha256":"%s","status":"vm-jit-parity"},"rust":{"file":"round_1.rs","sha256":"%s","status":"emitted-checked"},"lean":{"file":"round_1.lean","sha256":"%s","status":"no-obligations"},"rattle":{"file":"round_1.rt","sha256":"%s","status":"stub-unchecked"},"pv":{"file":"round_1.contract.yaml","sha256":"%s","status":"schema-checked"}}\n' "$s1" "$s2" "$s3" "$s4" "$s5" > "$tmp_empty/gold_triples/triples.jsonl"
  export_bundle "$tmp_out/gold_ok" "" "" "$tmp_empty/gold_triples" "." corpus >/dev/null
  if [ -f "$tmp_out/gold_ok/dataset/ruchy-triples-legacy-v0.jsonl" ]; then
    echo "self-test FAIL: hardcoded gold fallback was not filtered out" >&2
    exit 1
  fi
  # Clean corpus export + split MANIFEST verification + dual license check
  export_bundle "$tmp_out/ok" "" "" "" "." corpus >/dev/null
  (cd "$tmp_out/ok" && sha256sum -c MANIFEST.sha256 >/dev/null)
  (cd "$tmp_out/ok/model" && sha256sum -c MANIFEST.sha256 >/dev/null)
  (cd "$tmp_out/ok/dataset" && sha256sum -c MANIFEST.sha256 >/dev/null)
  grep -Fq "MIT OR Apache-2.0" "$tmp_out/ok/model/README.md" || { echo "self-test FAIL: model license" >&2; exit 1; }
  grep -Fq "host-tuned" "$tmp_out/ok/model/README.md" || { echo "self-test FAIL: host-tuned label" >&2; exit 1; }
  echo "export-hf-bundle: --self-test PASS (7/7)"
  exit 0
fi

if [ "$VERIFY_ANON" -eq 1 ]; then
  [ -n "$MODEL_REPO" ] && [ -n "$VERIFY_MODEL_SHA" ] || { echo "export-hf-bundle: --verify-anonymous needs --model-repo and --model-sha" >&2; exit 2; }
  [ -n "$DATASET_REPO" ] && [ -n "$VERIFY_DATASET_SHA" ] || { echo "export-hf-bundle: --verify-anonymous needs --dataset-repo and --dataset-sha" >&2; exit 2; }
  verify_repo_anonymous "model" "$MODEL_REPO" "$VERIFY_MODEL_SHA"
  verify_repo_anonymous "dataset" "$DATASET_REPO" "$VERIFY_DATASET_SHA"
  exit 0
fi

[ -n "$OUT_DIR" ] || { echo "export-hf-bundle: --out <dir> is required" >&2; exit 2; }

SRC_ROOT="."
WORKTREE_TMP=""
cleanup_wt() {
  if [ -n "$WORKTREE_TMP" ] && [ "$WORKTREE_TMP" != "/" ] && [ -d "$WORKTREE_TMP" ]; then
    git worktree remove --force "$WORKTREE_TMP" >/dev/null 2>&1 || true
    if [ -n "$WORKTREE_TMP" ] && [ "$WORKTREE_TMP" != "/" ]; then
      rm -rf "$WORKTREE_TMP"
    fi
  fi
}
trap cleanup_wt EXIT

if [ -n "$TARGET_TAG" ]; then
  WORKTREE_TMP=$(mktemp -d)
  if [ -z "$WORKTREE_TMP" ] || [ "$WORKTREE_TMP" = "/" ]; then
    echo "export-hf-bundle: invalid worktree temp dir" >&2
    exit 1
  fi
  git worktree add --detach "$WORKTREE_TMP" "refs/tags/${TARGET_TAG}^{commit}" >/dev/null 2>&1 || {
    echo "export-hf-bundle: cannot checkout tag ${TARGET_TAG}" >&2
    exit 1
  }
  SRC_ROOT="$WORKTREE_TMP"
fi

# Note: benchmarks/vs_rust_hot is intentionally EXCLUDED (Opus #1, FALSIFY-RUCHY-08)
export_bundle "$OUT_DIR" "$LM_APR" "$POLICY_APR" "$TRIPLES_DIR" "$SRC_ROOT" corpus examples/vs_rust examples/yaml docs/tutorials/examples

if [ -n "$MODEL_REPO" ] || [ -n "$DATASET_REPO" ]; then
  hf_check_auth || exit 1
  tag_desc="${TARGET_TAG:-snapshot}"
  if [ -n "$MODEL_REPO" ]; then
    m_sha=$(hf_upload_dir "model" "$MODEL_REPO" "$OUT_DIR/model" "ruchy ${tag_desc}: sealed model bundle")
    echo "model_commit_sha=${m_sha}"
    verify_repo_anonymous "model" "$MODEL_REPO" "$m_sha"
  fi
  if [ -n "$DATASET_REPO" ]; then
    d_sha=$(hf_upload_dir "dataset" "$DATASET_REPO" "$OUT_DIR/dataset" "ruchy ${tag_desc}: clean corpus bundle")
    echo "dataset_commit_sha=${d_sha}"
    verify_repo_anonymous "dataset" "$DATASET_REPO" "$d_sha"
  fi
fi
