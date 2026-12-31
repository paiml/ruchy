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
SELF_TEST_TMP_DIR=""

REFUSAL_CODES='AMBIGUOUS_INTENT MISSING_CONTRACT UNTRUSTED_SIDE_EFFECT UNBOUNDED_RESOURCE SCHEMA_VIOLATION'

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
  function is_blank(s) {
    return (s ~ /^[ \t\r\n]*$/)
  }
  function skip_ws(    ch) {
    while (pos <= slen) {
      ch = substr(src, pos, 1)
      if (ch == " " || ch == "\t" || ch == "\r" || ch == "\n") {
        pos++
      } else {
        break
      }
    }
  }
  function parse_string(    ch, esc, val, hex, h) {
    if (substr(src, pos, 1) != "\"") fail("expected string opening quote")
    pos++
    val = ""
    while (pos <= slen) {
      ch = substr(src, pos, 1)
      pos++
      if (ch == "\"") {
        return val
      }
      if (ch == "\\") {
        if (pos > slen) fail("unterminated escape sequence")
        esc = substr(src, pos, 1)
        pos++
        if (esc == "\"" || esc == "\\" || esc == "/" || esc == "b" || esc == "f" || esc == "n" || esc == "r" || esc == "t") {
          val = val "\\" esc
        } else if (esc == "u") {
          if (pos + 3 > slen) fail("truncated \\uXXXX escape")
          hex = substr(src, pos, 4)
          if (hex !~ /^[0-9a-fA-F]{4}$/) fail("invalid \\uXXXX escape: " hex)
          pos += 4
          val = val "\\u" hex
        } else {
          fail("invalid JSON escape sequence: \\" esc)
        }
      } else {
        if (ch ~ /[\x00-\x1f]/) fail("unescaped control character in JSON string")
        val = val ch
      }
    }
    fail("unterminated JSON string")
  }
  function parse_number(    rest, mlen) {
    rest = substr(src, pos)
    if (match(rest, /^-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?/)) {
      mlen = RLENGTH
      pos += mlen
      return
    }
    fail("invalid JSON number")
  }
  function parse_array(collect_assertions, depth,    ch, elem_type, elem_val, count) {
    if (depth > 32) fail("JSON nesting depth exceeded")
    if (substr(src, pos, 1) != "[") fail("expected [")
    pos++
    skip_ws()
    count = 0
    if (pos <= slen && substr(src, pos, 1) == "]") {
      pos++
      if (collect_assertions) {
        top_assertions_n = 0
      }
      return
    }
    while (1) {
      skip_ws()
      if (pos > slen) fail("unterminated JSON array")
      elem_type = parse_value(depth + 1)
      elem_val = last_str
      count++
      if (collect_assertions) {
        if (elem_type != "str") fail("test_assertions elements must be strings")
        if (is_blank(elem_val)) fail("test_assertions element must not be empty or whitespace")
        top_assertions_n++
      }
      skip_ws()
      if (pos > slen) fail("unterminated JSON array")
      ch = substr(src, pos, 1)
      if (ch == ",") {
        pos++
        skip_ws()
        if (pos <= slen && substr(src, pos, 1) == "]") fail("trailing comma in JSON array")
      } else if (ch == "]") {
        pos++
        return
      } else {
        fail("expected , or ] in JSON array, got: " ch)
      }
    }
  }
  function parse_object(is_top, depth,    oid, ch, k, vtype, is_assert_key) {
    if (depth > 32) fail("JSON nesting depth exceeded")
    if (substr(src, pos, 1) != "{") fail("expected {")
    pos++
    obj_seq++
    oid = obj_seq
    skip_ws()
    if (pos <= slen && substr(src, pos, 1) == "}") {
      pos++
      return
    }
    while (1) {
      skip_ws()
      if (pos > slen || substr(src, pos, 1) != "\"") fail("expected object key string")
      k = parse_string()
      if ((oid SUBSEP k) in seen_obj_key) fail("duplicate JSON key: " k)
      seen_obj_key[oid SUBSEP k] = 1
      skip_ws()
      if (pos > slen || substr(src, pos, 1) != ":") fail("expected : after key " k)
      pos++
      skip_ws()
      is_assert_key = (is_top && k == "test_assertions")
      if (is_assert_key) {
        if (pos > slen || substr(src, pos, 1) != "[") fail("test_assertions must be a JSON array")
        parse_array(1, depth + 1)
        vtype = "arr"
      } else {
        vtype = parse_value(depth + 1)
      }
      if (is_top) {
        top_type[k] = vtype
        if (vtype == "str") {
          top_str[k] = last_str
        }
      }
      skip_ws()
      if (pos > slen) fail("unterminated JSON object")
      ch = substr(src, pos, 1)
      if (ch == ",") {
        pos++
        skip_ws()
        if (pos <= slen && substr(src, pos, 1) == "}") fail("trailing comma in JSON object")
      } else if (ch == "}") {
        pos++
        return
      } else {
        fail("expected , or } in JSON object, got: " ch)
      }
    }
  }
  function parse_value(depth,    ch) {
    skip_ws()
    if (pos > slen) fail("unexpected end of JSON value")
    ch = substr(src, pos, 1)
    if (ch == "\"") {
      last_str = parse_string()
      return "str"
    } else if (ch == "{") {
      parse_object(0, depth)
      last_str = ""
      return "obj"
    } else if (ch == "[") {
      parse_array(0, depth)
      last_str = ""
      return "arr"
    } else if (ch == "t" && substr(src, pos, 4) == "true") {
      pos += 4
      last_str = ""
      return "bool"
    } else if (ch == "f" && substr(src, pos, 5) == "false") {
      pos += 5
      last_str = ""
      return "bool"
    } else if (ch == "n" && substr(src, pos, 4) == "null") {
      pos += 4
      last_str = ""
      return "null"
    } else if (ch == "-" || (ch >= "0" && ch <= "9")) {
      parse_number()
      last_str = ""
      return "num"
    } else {
      fail("unexpected token in JSON value: " ch)
    }
  }
  function require_str(key,    v) {
    if (!(key in top_type) || top_type[key] != "str") fail("missing or non-string field: " key)
    v = top_str[key]
    if (is_blank(v)) fail("field must not be empty or whitespace: " key)
    return v
  }
  BEGIN {
    bad = 0
    total = 0
    accept_n = 0
    refuse_n = 0
    prev_id = ""
    obj_seq = 0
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
    if (is_blank($0)) fail("blank line is not allowed in JSONL")
    src = $0
    slen = length(src)
    pos = 1
    delete top_type
    delete top_str
    delete seen_obj_key
    top_assertions_n = 0
    last_str = ""

    skip_ws()
    if (pos > slen || substr(src, pos, 1) != "{") fail("line must be a top-level JSON object")
    parse_object(1, 0)
    skip_ws()
    if (pos <= slen) fail("trailing characters after top-level JSON object")
    total++

    row_id = require_str("id")
    if (row_id !~ /^LN-[0-9][0-9][0-9]$/) fail("invalid id format: " row_id)
    if (row_id in seen_id) fail("duplicate id: " row_id)
    if (prev_id != "" && row_id <= prev_id) fail("ids must be strictly sorted ascending: " prev_id " >= " row_id)
    seen_id[row_id] = 1
    prev_id = row_id

    surface = require_str("surface")
    if (!(surface in valid_surf)) fail("invalid surface: " surface)
    surf_count[surface]++

    verdict = require_str("verdict")
    require_str("intent")

    if (verdict == "ACCEPT") {
      accept_n++
      accept_surf[surface]++
      if ("refusal_code" in top_type) fail("ACCEPT intent must not declare refusal_code")
      require_str("contract_template")
      require_str("expected_rust_behavior")
      if (!("test_assertions" in top_type) || top_type["test_assertions"] != "arr" || top_assertions_n < 1) {
        fail("ACCEPT intent missing non-empty test_assertions string array")
      }
    } else if (verdict == "REFUSE") {
      refuse_n++
      if ("contract_template" in top_type) fail("REFUSE intent must not declare contract_template")
      if ("expected_rust_behavior" in top_type) fail("REFUSE intent must not declare expected_rust_behavior")
      if ("test_assertions" in top_type) fail("REFUSE intent must not declare test_assertions")
      rc = require_str("refusal_code")
      if (!(rc in valid_code)) fail("REFUSE intent has invalid refusal_code: " rc)
      code_count[rc]++
      require_str("rationale")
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
      if (accept_surf[s] < 10) {
        printf("verify-lang-next-corpus: ACCEPT surface %s has %d intents (expected >= 10)\n", s, accept_surf[s] + 0) > "/dev/stderr"
        exit 1
      }
    }
    for (c in valid_code) {
      if (code_count[c] < 1) {
        printf("verify-lang-next-corpus: refusal_code %s has 0 planted intents\n", c) > "/dev/stderr"
        exit 1
      }
    }
    printf("verify-lang-next-corpus: OK (%d total: %d ACCEPT [voice=%d yaml=%d script=%d], %d REFUSE)\n",
      total, accept_n, accept_surf["voice"], accept_surf["yaml"], accept_surf["script"], refuse_n)
  }
  ' "$corpus_file"
}

write_valid_fixture() {
  local out_file="$1"
  : >"$out_file"
  local i id surf code
  for i in $(seq 1 30); do
    id=$(printf 'LN-%03d' "$i")
    if [ "$i" -le 10 ]; then
      surf='voice'
    elif [ "$i" -le 20 ]; then
      surf='yaml'
    else
      surf='script'
    fi
    printf '{"id": "%s", "surface": "%s", "verdict": "ACCEPT", "intent": "intent %d", "contract_template": "pv.test.t%d", "expected_rust_behavior": "pure", "test_assertions": ["ok(\\"a\\")"]}\n' \
      "$id" "$surf" "$i" "$i" >>"$out_file"
  done
  local codes=(AMBIGUOUS_INTENT AMBIGUOUS_INTENT MISSING_CONTRACT MISSING_CONTRACT UNTRUSTED_SIDE_EFFECT UNTRUSTED_SIDE_EFFECT UNBOUNDED_RESOURCE UNBOUNDED_RESOURCE SCHEMA_VIOLATION SCHEMA_VIOLATION)
  for i in $(seq 0 9); do
    id=$(printf 'LN-%03d' $((31 + i)))
    code="${codes[i]}"
    printf '{"id":"%s","surface":"voice","verdict":"REFUSE","refusal_code":"%s","intent":"bad %d","rationale":"planted"}\n' \
      "$id" "$code" "$i" >>"$out_file"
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
  SELF_TEST_PASS=$((SELF_TEST_PASS + 1))
}

run_self_test() {
  SELF_TEST_TMP_DIR="$(mktemp -d)"
  trap 'if [ -n "${SELF_TEST_TMP_DIR:-}" ]; then rm -rf "${SELF_TEST_TMP_DIR}"; fi' EXIT
  SELF_TEST_PASS=0

  local spec_ok="${SELF_TEST_TMP_DIR}/spec.md"
  printf '%s\n' "$REFUSAL_CODES" >"$spec_ok"

  # 1. missing file -> fail
  expect_fail "missing-file" "${SELF_TEST_TMP_DIR}/does-not-exist.jsonl" "$spec_ok"

  # 2. empty file (anti-vacuity) -> fail
  local empty_f="${SELF_TEST_TMP_DIR}/empty.jsonl"
  : >"$empty_f"
  expect_fail "empty-file" "$empty_f" "$spec_ok"

  # Base valid 40-line fixture (uses RFC 8259 spaces and escaped quotes)
  local valid_f="${SELF_TEST_TMP_DIR}/valid.jsonl"
  write_valid_fixture "$valid_f"

  # 3. duplicate ID -> fail
  sed 's/"LN-002"/"LN-001"/' "$valid_f" >"${SELF_TEST_TMP_DIR}/dup.jsonl"
  expect_fail "duplicate-id" "${SELF_TEST_TMP_DIR}/dup.jsonl" "$spec_ok"

  # 4. unsorted ID -> fail
  awk 'NR==1{a=$0;next} NR==2{print $0; print a; next} {print}' "$valid_f" >"${SELF_TEST_TMP_DIR}/unsorted.jsonl"
  expect_fail "unsorted-id" "${SELF_TEST_TMP_DIR}/unsorted.jsonl" "$spec_ok"

  # 5-11. malformed JSON cases -> fail
  sed '1s/, "surface"/ "surface"/' "$valid_f" >"${SELF_TEST_TMP_DIR}/no-comma.jsonl"
  expect_fail "missing-comma" "${SELF_TEST_TMP_DIR}/no-comma.jsonl" "$spec_ok"

  sed '1s/\]}/}}/' "$valid_f" >"${SELF_TEST_TMP_DIR}/mismatch-delim.jsonl"
  expect_fail "mismatched-delimiter" "${SELF_TEST_TMP_DIR}/mismatch-delim.jsonl" "$spec_ok"

  sed '1s/\]}/,]}/' "$valid_f" >"${SELF_TEST_TMP_DIR}/trailing-comma.jsonl"
  expect_fail "trailing-comma" "${SELF_TEST_TMP_DIR}/trailing-comma.jsonl" "$spec_ok"

  sed '1s/$/ GARBAGE {"x":1}/' "$valid_f" >"${SELF_TEST_TMP_DIR}/trailing-garbage.jsonl"
  expect_fail "trailing-garbage" "${SELF_TEST_TMP_DIR}/trailing-garbage.jsonl" "$spec_ok"

  sed '1s/intent 1/intent \\q 1/' "$valid_f" >"${SELF_TEST_TMP_DIR}/bad-escape.jsonl"
  expect_fail "invalid-escape" "${SELF_TEST_TMP_DIR}/bad-escape.jsonl" "$spec_ok"

  sed '1s/"verdict": "ACCEPT"/"verdict": "ACCEPT", "verdict": "REFUSE"/' "$valid_f" >"${SELF_TEST_TMP_DIR}/dup-key.jsonl"
  expect_fail "duplicate-key" "${SELF_TEST_TMP_DIR}/dup-key.jsonl" "$spec_ok"

  sed '1s/"contract_template": "pv.test.t1", /"nested": {"contract_template": "pv.test.t1"}, /' "$valid_f" >"${SELF_TEST_TMP_DIR}/nested-spoof.jsonl"
  expect_fail "nested-object-spoof" "${SELF_TEST_TMP_DIR}/nested-spoof.jsonl" "$spec_ok"

  # 12-13. invalid surface / verdict -> fail
  sed '1s/"surface": "voice"/"surface": "telepathy"/' "$valid_f" >"${SELF_TEST_TMP_DIR}/bad-surf.jsonl"
  expect_fail "invalid-surface" "${SELF_TEST_TMP_DIR}/bad-surf.jsonl" "$spec_ok"

  sed '1s/"verdict": "ACCEPT"/"verdict": "MAYBE"/' "$valid_f" >"${SELF_TEST_TMP_DIR}/bad-verd.jsonl"
  expect_fail "invalid-verdict" "${SELF_TEST_TMP_DIR}/bad-verd.jsonl" "$spec_ok"

  # 14. whitespace-only field -> fail
  sed '31s/"rationale":"planted"/"rationale":"   "/' "$valid_f" >"${SELF_TEST_TMP_DIR}/ws-field.jsonl"
  expect_fail "whitespace-only-field" "${SELF_TEST_TMP_DIR}/ws-field.jsonl" "$spec_ok"

  # 15. REFUSE invalid refusal_code -> fail
  sed 's/"refusal_code":"AMBIGUOUS_INTENT"/"refusal_code":"UNKNOWN_CODE"/' "$valid_f" >"${SELF_TEST_TMP_DIR}/bad-rc.jsonl"
  expect_fail "invalid-refusal-code" "${SELF_TEST_TMP_DIR}/bad-rc.jsonl" "$spec_ok"

  # 16-18. ACCEPT missing contract_template / expected_rust_behavior / non-string test_assertions -> fail
  sed '1s/"contract_template": "pv.test.t1", //' "$valid_f" >"${SELF_TEST_TMP_DIR}/no-ct.jsonl"
  expect_fail "missing-contract-template" "${SELF_TEST_TMP_DIR}/no-ct.jsonl" "$spec_ok"

  sed '1s/"expected_rust_behavior": "pure", //' "$valid_f" >"${SELF_TEST_TMP_DIR}/no-erb.jsonl"
  expect_fail "missing-expected-rust-behavior" "${SELF_TEST_TMP_DIR}/no-erb.jsonl" "$spec_ok"

  sed '1s/\["ok(\\"a\\")"\]/["ok()", 123]/' "$valid_f" >"${SELF_TEST_TMP_DIR}/non-str-assert.jsonl"
  expect_fail "non-string-test-assertion" "${SELF_TEST_TMP_DIR}/non-str-assert.jsonl" "$spec_ok"

  # 19. cross-verdict field leak -> fail
  sed '1s/"verdict": "ACCEPT"/"verdict": "ACCEPT", "refusal_code": "AMBIGUOUS_INTENT"/' "$valid_f" >"${SELF_TEST_TMP_DIR}/cross-verdict.jsonl"
  expect_fail "cross-verdict-leak" "${SELF_TEST_TMP_DIR}/cross-verdict.jsonl" "$spec_ok"

  # 20. missing refusal code in spec file -> fail
  local spec_bad="${SELF_TEST_TMP_DIR}/spec-bad.md"
  printf 'AMBIGUOUS_INTENT MISSING_CONTRACT\n' >"$spec_bad"
  expect_fail "spec-missing-refusal-code" "$valid_f" "$spec_bad"

  # 21. valid fixture -> pass
  if ! verify_corpus "$valid_f" "$spec_ok" >/dev/null; then
    printf 'self-test FAIL (valid-fixture): expected pass but failed\n' >&2
    return 1
  fi
  SELF_TEST_PASS=$((SELF_TEST_PASS + 1))

  printf 'verify-lang-next-corpus: --self-test PASS (%d/%d cases)\n' "$SELF_TEST_PASS" "$SELF_TEST_PASS"
}

if [ "${1:-}" = "--self-test" ]; then
  run_self_test
  exit 0
fi

CORPUS_PATH="${1:-$DEFAULT_CORPUS}"
SPEC_PATH="${2:-$DEFAULT_SPEC}"
verify_corpus "$CORPUS_PATH" "$SPEC_PATH"
