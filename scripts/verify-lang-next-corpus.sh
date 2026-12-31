#!/usr/bin/env bash
# Zero-Python verifier for the lang-next pre-registered intent corpus
# (`corpus/lang-next/intents.jsonl`) and specification (`docs/specifications/lang-next.md`).
#
# Usage:
#   scripts/verify-lang-next-corpus.sh --self-test
#   scripts/verify-lang-next-corpus.sh [CORPUS_JSONL] [SPEC_MD]
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEFAULT_CORPUS="${ROOT_DIR}/corpus/lang-next/intents.jsonl"
DEFAULT_SPEC="${ROOT_DIR}/docs/specifications/lang-next.md"

REFUSAL_CODES="AMBIGUOUS_INTENT MISSING_CONTRACT UNTRUSTED_SIDE_EFFECT UNBOUNDED_RESOURCE SCHEMA_VIOLATION"

verify_corpus() {
  local corpus_file="$1"
  local spec_file="$2"

  if [ ! -f "$corpus_file" ]; then
    printf 'verify-lang-next-corpus: missing corpus file: %s\n' "$corpus_file" >&2
    return 1
  fi
  if [ ! -s "$corpus_file" ]; then
    printf 'verify-lang-next-corpus: empty corpus file (anti-vacuity): %s\n' "$corpus_file" >&2
    return 1
  fi
  if [ ! -f "$spec_file" ]; then
    printf 'verify-lang-next-corpus: missing spec file: %s\n' "$spec_file" >&2
    return 1
  fi

  local code
  for code in $REFUSAL_CODES; do
    if ! grep -Fq "$code" "$spec_file"; then
      printf 'verify-lang-next-corpus: spec %s missing refusal code %s\n' "$spec_file" "$code" >&2
      return 1
    fi
  done

  awk '
  function fail(msg) {
    printf("verify-lang-next-corpus: line %d: %s\n", NR, msg) > "/dev/stderr"
    bad = 1
    exit 1
  }
  function extract_str(line, key,    pat, rest, pos, ch, esc, val) {
    pat = "\"" key "\":\""
    pos = index(line, pat)
    if (pos == 0) return ""
    rest = substr(line, pos + length(pat))
    val = ""
    esc = 0
    for (i = 1; i <= length(rest); i++) {
      ch = substr(rest, i, 1)
      if (esc) {
        val = val "\\" ch
        esc = 0
      } else if (ch == "\\") {
        esc = 1
      } else if (ch == "\"") {
        return val
      } else {
        val = val ch
      }
    }
    fail("unterminated string for key " key)
  }
  function check_json_balance(line,    i, ch, in_str, esc, depth) {
    if (substr(line, 1, 1) != "{" || substr(line, length(line), 1) != "}") {
      fail("line must be a single JSON object starting with { and ending with }")
    }
    in_str = 0
    esc = 0
    depth = 0
    for (i = 1; i <= length(line); i++) {
      ch = substr(line, i, 1)
      if (in_str) {
        if (esc) {
          esc = 0
        } else if (ch == "\\") {
          esc = 1
        } else if (ch == "\"") {
          in_str = 0
        }
      } else {
        if (ch == "\"") {
          in_str = 1
        } else if (ch == "{" || ch == "[") {
          depth++
        } else if (ch == "}" || ch == "]") {
          depth--
          if (depth < 0) fail("unbalanced closing delimiter")
        }
      }
    }
    if (in_str) fail("unterminated JSON string")
    if (depth != 0) fail("unbalanced JSON braces/brackets")
  }
  BEGIN {
    bad = 0
    total = 0
    accept_n = 0
    refuse_n = 0
    prev_id = ""
    valid_surf["voice"] = 1
    valid_surf["yaml"] = 1
    valid_surf["script"] = 1
    valid_code["AMBIGUOUS_INTENT"] = 1
    valid_code["MISSING_CONTRACT"] = 1
    valid_code["UNTRUSTED_SIDE_EFFECT"] = 1
    valid_code["UNBOUNDED_RESOURCE"] = 1
    valid_code["SCHEMA_VIOLATION"] = 1
  }
  {
    if ($0 == "") fail("blank line is not allowed in JSONL")
    check_json_balance($0)
    total++

    id = extract_str($0, "id")
    if (id !~ /^LN-[0-9][0-9][0-9]$/) fail("invalid or missing id: " id)
    if (id in seen_id) fail("duplicate id: " id)
    if (prev_id != "" && id <= prev_id) fail("ids must be strictly sorted ascending: " prev_id " >= " id)
    seen_id[id] = 1
    prev_id = id

    surface = extract_str($0, "surface")
    if (!(surface in valid_surf)) fail("invalid surface: " surface)
    surf_count[surface]++

    verdict = extract_str($0, "verdict")
    intent = extract_str($0, "intent")
    if (intent == "") fail("missing or empty intent")

    if (verdict == "ACCEPT") {
      accept_n++
      ct = extract_str($0, "contract_template")
      if (ct == "") fail("ACCEPT intent missing non-empty contract_template")
      erb = extract_str($0, "expected_rust_behavior")
      if (erb == "") fail("ACCEPT intent missing non-empty expected_rust_behavior")
      if ($0 !~ /"test_assertions":\["[^"]+"/) fail("ACCEPT intent missing non-empty test_assertions array")
    } else if (verdict == "REFUSE") {
      refuse_n++
      rc = extract_str($0, "refusal_code")
      if (!(rc in valid_code)) fail("REFUSE intent missing valid refusal_code: " rc)
      code_count[rc]++
      rat = extract_str($0, "rationale")
      if (rat == "") fail("REFUSE intent missing non-empty rationale")
    } else {
      fail("invalid verdict (expected ACCEPT or REFUSE): " verdict)
    }
  }
  END {
    if (bad) exit 1
    if (total == 0) {
      print "verify-lang-next-corpus: zero intents (anti-vacuity)" > "/dev/stderr"
      exit 1
    }
    if (accept_n < 30) {
      printf("verify-lang-next-corpus: expected >= 30 ACCEPT intents, got %d\n", accept_n) > "/dev/stderr"
      exit 1
    }
    if (refuse_n < 10) {
      printf("verify-lang-next-corpus: expected >= 10 REFUSE intents, got %d\n", refuse_n) > "/dev/stderr"
      exit 1
    }
    for (s in valid_surf) {
      if (surf_count[s] < 1) {
        printf("verify-lang-next-corpus: surface %s has 0 intents\n", s) > "/dev/stderr"
        exit 1
      }
    }
    for (c in valid_code) {
      if (code_count[c] < 1) {
        printf("verify-lang-next-corpus: refusal_code %s has 0 planted intents\n", c) > "/dev/stderr"
        exit 1
      }
    }
    printf("verify-lang-next-corpus: OK (%d total: %d ACCEPT, %d REFUSE; voice=%d yaml=%d script=%d)\n",
      total, accept_n, refuse_n, surf_count["voice"], surf_count["yaml"], surf_count["script"])
  }
  ' "$corpus_file"
}

write_valid_fixture() {
  local out_file="$1"
  : > "$out_file"
  local i id surf code
  for i in $(seq 1 30); do
    id=$(printf 'LN-%03d' "$i")
    if [ "$i" -le 10 ]; then
      surf="voice"
    elif [ "$i" -le 20 ]; then
      surf="yaml"
    else
      surf="script"
    fi
    printf '{"id":"%s","surface":"%s","verdict":"ACCEPT","intent":"intent %d","contract_template":"pv.test.t%d","expected_rust_behavior":"pure","test_assertions":["ok()"]}\n' \
      "$id" "$surf" "$i" "$i" >> "$out_file"
  done
  local codes=(AMBIGUOUS_INTENT AMBIGUOUS_INTENT MISSING_CONTRACT MISSING_CONTRACT UNTRUSTED_SIDE_EFFECT UNTRUSTED_SIDE_EFFECT UNBOUNDED_RESOURCE UNBOUNDED_RESOURCE SCHEMA_VIOLATION SCHEMA_VIOLATION)
  for i in $(seq 0 9); do
    id=$(printf 'LN-%03d' $((31 + i)))
    code="${codes[$i]}"
    printf '{"id":"%s","surface":"voice","verdict":"REFUSE","refusal_code":"%s","intent":"bad %d","rationale":"planted"}\n' \
      "$id" "$code" "$i" >> "$out_file"
  done
}

expect_fail() {
  local label="$1"
  local corpus_file="$2"
  local spec_file="$3"
  if verify_corpus "$corpus_file" "$spec_file" >/dev/null 2>&1; then
    printf 'self-test FAIL (%s): expected failure but succeeded\n' "$label" >&2
    return 1
  fi
}

run_self_test() {
  local tmp_dir
  tmp_dir="$(mktemp -d)"
  # shellcheck disable=SC2064
  trap "rm -rf '${tmp_dir}'" EXIT

  local spec_ok="${tmp_dir}/spec.md"
  printf '%s\n' "$REFUSAL_CODES" > "$spec_ok"

  # (a) missing file -> fail
  expect_fail "missing-file" "${tmp_dir}/does-not-exist.jsonl" "$spec_ok"

  # (b) empty file (anti-vacuity) -> fail
  local empty_f="${tmp_dir}/empty.jsonl"
  : > "$empty_f"
  expect_fail "empty-file" "$empty_f" "$spec_ok"

  # Base valid 40-line fixture
  local valid_f="${tmp_dir}/valid.jsonl"
  write_valid_fixture "$valid_f"

  # (c) duplicate ID -> fail
  local dup_f="${tmp_dir}/dup.jsonl"
  sed 's/"LN-002"/"LN-001"/' "$valid_f" > "$dup_f"
  expect_fail "duplicate-id" "$dup_f" "$spec_ok"

  # (d) invalid surface/verdict -> fail
  local bad_surf="${tmp_dir}/bad-surf.jsonl"
  sed 's/"surface":"voice"/"surface":"telepathy"/' "$valid_f" > "$bad_surf"
  expect_fail "invalid-surface" "$bad_surf" "$spec_ok"

  local bad_verd="${tmp_dir}/bad-verd.jsonl"
  sed 's/"verdict":"ACCEPT"/"verdict":"MAYBE"/' "$valid_f" > "$bad_verd"
  expect_fail "invalid-verdict" "$bad_verd" "$spec_ok"

  # (e) REFUSE missing valid refusal_code -> fail
  local bad_rc="${tmp_dir}/bad-rc.jsonl"
  sed 's/"refusal_code":"AMBIGUOUS_INTENT"/"refusal_code":"UNKNOWN_CODE"/' "$valid_f" > "$bad_rc"
  expect_fail "invalid-refusal-code" "$bad_rc" "$spec_ok"

  # (f) ACCEPT missing contract_template -> fail
  local no_ct="${tmp_dir}/no-ct.jsonl"
  sed 's/"contract_template":"pv.test.t1",//' "$valid_f" > "$no_ct"
  expect_fail "missing-contract-template" "$no_ct" "$spec_ok"

  # (g) valid fixture -> pass
  if ! verify_corpus "$valid_f" "$spec_ok" >/dev/null; then
    printf 'self-test FAIL (valid-fixture): expected pass but failed\n' >&2
    return 1
  fi

  printf 'verify-lang-next-corpus: --self-test PASS (7/7 cases)\n'
}

if [ "${1:-}" = "--self-test" ]; then
  run_self_test
  exit 0
fi

CORPUS_PATH="${1:-$DEFAULT_CORPUS}"
SPEC_PATH="${2:-$DEFAULT_SPEC}"
verify_corpus "$CORPUS_PATH" "$SPEC_PATH"
