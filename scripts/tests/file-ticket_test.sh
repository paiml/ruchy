#!/bin/bash
# Tests for scripts/file-ticket.ruchy against a stub `gh` (no network). ruchy#310.
set -uo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SCRIPT="$HERE/../file-ticket.ruchy"
RUCHY_CMD="${RUCHY:-ruchy}"
WORK="$(mktemp -d)"
trap 'rm -rf "${WORK:?}"' EXIT
BODY="$WORK/body.md"; echo "body" > "$BODY"
PASS=0; FAIL=0

# Stub gh: canned GraphQL answers chosen by env, logs every call.
mkdir -p "$WORK/bin"
export DEFAULT_PARENT='{"id":"PARENT_ID","state":"OPEN","milestone":{"title":"v4.2"}}'
cat > "$WORK/bin/gh" <<'STUB'
#!/bin/bash
echo "$*" >> "$STUB_LOG"
case "$1 $2" in
  "api graphql")
    q="$*"
    if [[ "$q" == *addSubIssue* ]]; then
      echo "{\"data\":{\"addSubIssue\":{\"issue\":{\"number\":${STUB_LINK_NUM:-310}}}}}"
    elif [[ "$q" == *"issue(number:"*"){id}"* ]]; then
      echo '{"data":{"repository":{"issue":{"id":"CHILD_ID"}}}}'
    else
      parent="${STUB_PARENT:-$DEFAULT_PARENT}"
      echo "{\"data\":{\"repository\":{\"open\":{\"totalCount\":${STUB_OPEN:-32}},\"parent\":$parent}}}"
    fi ;;
  "issue create")
    echo "https://github.com/paiml/ruchy/issues/999" ;;
esac
STUB
chmod +x "$WORK/bin/gh"

run() { # run <expect-exit> <name> <args...> ; env set by caller
  local want="$1" name="$2"; shift 2
  STUB_LOG="$WORK/log" PATH="$WORK/bin:$PATH" "$RUCHY_CMD" run "$SCRIPT" -- "$@" >"$WORK/out" 2>&1
  local got=$?
  if [ "$got" = "$want" ]; then PASS=$((PASS+1)); echo "ok   $name"
  else FAIL=$((FAIL+1)); echo "FAIL $name (exit $got, want $want)"; cat "$WORK/out"; fi
}
has() {
  if grep -q -- "$1" "$WORK/out"; then PASS=$((PASS+1)); echo "ok   $2"
  else FAIL=$((FAIL+1)); echo "FAIL $2"; cat "$WORK/out"; fi
}

rm -f "$WORK/log"
run 2 "refuses with no --parent" --title t --body-file "$BODY"
has "--parent N is required" "refusal names the parent rule"
run 2 "refuses non-numeric parent" --parent abc --title t --body-file "$BODY"
run 2 "refuses without title" --parent 300 --body-file "$BODY"
run 2 "refuses unreadable body" --parent 300 --title t --body-file "$WORK/nope"
STUB_PARENT='null' run 2 "refuses unknown parent" --parent 300 --title t --body-file "$BODY"
STUB_PARENT='{"id":"P","state":"CLOSED","milestone":{"title":"v4.2"}}' run 2 "refuses closed parent" --parent 300 --title t --body-file "$BODY"
STUB_PARENT='{"id":"P","state":"OPEN","milestone":null}' run 2 "refuses parent without milestone" --parent 300 --title t --body-file "$BODY"
STUB_OPEN=50 run 2 "refuses at the 50-ticket cap" --parent 300 --title t --body-file "$BODY"
has "cap is 50" "cap refusal explains the rule"

rm -f "$WORK/log"
run 0 "dry-run prints the plan, creates nothing" --parent 300 --title t --body-file "$BODY" --dry-run
has "would create" "dry-run shows create"
if grep -q "issue create" "$WORK/log" 2>/dev/null; then FAIL=$((FAIL+1)); echo "FAIL dry-run called gh issue create"; else PASS=$((PASS+1)); echo "ok   dry-run makes no create call"; fi

rm -f "$WORK/log"
run 0 "happy path creates and links" --parent 310 --title "t" --body-file "$BODY"
if grep -q "issue create .*--label triaged --milestone v4.2" "$WORK/log"; then PASS=$((PASS+1)); echo "ok   create carries triaged + parent milestone"; else FAIL=$((FAIL+1)); echo "FAIL create args"; fi
if grep -q "addSubIssue" "$WORK/log"; then PASS=$((PASS+1)); echo "ok   sub-issue link called"; else FAIL=$((FAIL+1)); echo "FAIL no link"; fi

rm -f "$WORK/log"
STUB_LINK_NUM=77 run 2 "fails loudly when link not confirmed" --parent 310 --title t --body-file "$BODY"
has "link to #310 not confirmed" "unconfirmed link is reported"

echo "passed $PASS failed $FAIL"
[ "$FAIL" = 0 ]
