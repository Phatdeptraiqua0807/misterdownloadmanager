#!/usr/bin/env bash
# The same verification as tools/dev/verify.ps1, for Linux and macOS: one command, then a ready
# "Verified:" / "Not verified:" block for the pull request.
#
#   tools/dev/verify.sh [--base origin/main] [--fast] [--only STEP]
#
# STEP: changes fmt clippy test rules catalog addon website smoke. Stops at the first failure.
# Everything listens on 127.0.0.1 only, MDM runs with its own MDM_DATA_DIR, the lab server and the
# temporary folder are removed on exit (also on Ctrl+C). CARGO_BUILD_JOBS defaults to 2 and cargo
# runs at the lowest priority (nice 19). No build-slot locks here: those are one computer's habit.
set -u

base=origin/main
fast=0
only=""
while [ $# -gt 0 ]; do
  case "$1" in
    --base) base=$2; shift 2 ;;
    --fast) fast=1; shift ;;
    --only) only=$2; shift 2 ;;
    *) echo "usage: $0 [--base REF] [--fast] [--only STEP]" >&2; exit 2 ;;
  esac
done

root=$(cd "$(dirname "$0")/../.." && pwd)
run=$(mktemp -d "${TMPDIR:-/tmp}/mdm-verify-XXXXXX")
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
server_pid=""
results=()      # "name|state|seconds|detail"
cargo_scope=""
rust=1
scope_text=""
addon=0
website=0

cleanup() {
  if [ -n "$server_pid" ]; then kill "$server_pid" 2>/dev/null; wait "$server_pid" 2>/dev/null; fi
  case "$run" in */mdm-verify-*) rm -rf -- "$run" ;; esac
}
trap cleanup EXIT
trap 'exit 130' INT TERM

log() { echo "[verify] $*"; }
lowprio() { if command -v nice >/dev/null 2>&1; then nice -n 19 "$@"; else "$@"; fi; }
fail() { # name message [logfile]
  echo "[verify] FAILED ($1): $2"
  [ -n "${3:-}" ] && { echo "--- last lines of the log ---"; tail -n 40 "$3"; }
  results+=("$1|FAILED|0|$2")
  summary 1
  exit 1
}
wanted() { [ -z "$only" ] || [ "$only" = "$1" ]; }

summary() {
  local failed=$1 head r name state secs detail verified="" notv=""
  head=$(git -C "$root" rev-parse --short HEAD 2>/dev/null)
  echo
  echo "### Verification (tools/dev/verify.sh, base $base, commit $head)"
  echo
  echo "| Step | Result | Time | Detail |"
  echo "|---|---|---|---|"
  for r in "${results[@]}"; do
    IFS='|' read -r name state secs detail <<<"$r"
    echo "| $name | $state | $secs s | $detail |"
    case "$state" in
      passed) verified="${verified:+$verified; }$detail" ;;
      skipped) notv="${notv}$name skipped ($detail); " ;;
    esac
  done
  echo
  [ "$failed" = 1 ] && echo "**FAILED: nothing below is fully verified.**" && echo
  echo "Verified: ${verified:-nothing ran}."
  [ "$failed" = 1 ] && notv="${notv}the steps after the failure; "
  echo "Not verified: ${notv}the UI and screenshots; other systems (the other of Linux and macOS, Windows: the VMs and runners); real browsers (tools/extension/e2e.mjs)."
}

step() { # name title function
  wanted "$1" || return 0
  log "== $2"
  local t0=$SECONDS out state=passed
  out=$("$3") || fail "$1" "$out" "$run/$1.log"
  case "$out" in SKIP:*) state=skipped; out=${out#SKIP:} ;; esac
  out=$(echo "$out" | sed 's/^ *//')
  results+=("$1|$state|$((SECONDS - t0))|$out")
  log "   $state in $((SECONDS - t0)) s: $out"
}

# Each step prints its one-line result on stdout (logs go to $run/<step>.log) and returns non-zero to fail.
step_changes() {
  local mb files
  mb=$(git -C "$root" merge-base "$base" HEAD) || { echo "no common commit with $base"; return 1; }
  { git -C "$root" diff --name-only "$mb"; git -C "$root" ls-files --others --exclude-standard; } | sort -u >"$run/changed.txt"
  python3 -I "$root/tools/ci/affected.py" --base "$mb" --event pull_request --files-from "$run/changed.txt" --github-output >"$run/changes.log" 2>&1 || return 1
  eval "$(python3 -I - "$run/changes.log" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
o = d["outputs"]
print("cargo_scope='%s'" % (o["cargo_args"] if o["rust"] == "true" else ""))
print("scope_text='%s'" % ("the whole workspace (%s)" % d["reason"] if d["mode"] == "full" else ("crates " + ", ".join(d["affected_crates"])) if d["affected_crates"] else "no crate"))
PY
)"
  grep -q '^extension/' "$run/changed.txt" && addon=1
  grep -Eq '^(website|docs)/' "$run/changed.txt" && website=1
  echo "$(wc -l <"$run/changed.txt" | tr -d ' ') changed files against $base; scope: $scope_text"
}
ensure_scope() { [ -n "$cargo_scope" ] || [ -n "$scope_text" ] || step_changes >/dev/null 2>&1; }

step_fmt() { cd "$root" && lowprio cargo fmt --all --check >"$run/fmt.log" 2>&1 && echo "cargo fmt --all --check is clean"; }
step_clippy() {
  ensure_scope; [ -n "$cargo_scope" ] || { echo "SKIP: no Rust crate is affected"; return 0; }
  # shellcheck disable=SC2086
  cd "$root" && lowprio cargo clippy $cargo_scope --all-targets -- -D warnings >"$run/clippy.log" 2>&1 && echo "clippy -D warnings is clean ($scope_text)"
}
step_test() {
  [ "$fast" = 1 ] && { echo "SKIP: --fast"; return 0; }
  ensure_scope; [ -n "$cargo_scope" ] || { echo "SKIP: no Rust crate is affected"; return 0; }
  # shellcheck disable=SC2086
  cd "$root" && lowprio cargo test $cargo_scope >"$run/test.log" 2>&1 || { echo "cargo test failed: never rerun a failing test until it passes, find why"; return 1; }
  echo "$(grep -Eo 'test result: [a-z]+\. [0-9]+ passed' "$run/test.log" | awk '{n+=$4} END{print n+0}') tests passed ($scope_text)"
}
step_rules() {
  [ -f "$root/tools/ci/lint_rules.py" ] || { echo "SKIP: tools/ci/lint_rules.py is not on this base yet"; return 0; }
  python3 -I "$root/tools/ci/lint_rules.py" --base "$base" >"$run/rules.log" 2>&1 && echo "lint_rules.py --base $base is clean"
}
tree_state() { { git -C "$root" status --porcelain=v1 -- "$@"; git -C "$root" diff HEAD -- "$@"; } | cksum; }
step_catalog() {
  local before after
  before=$(tree_state i18n/en.tsv)
  python3 -I "$root/tools/i18n/extract.py" >"$run/catalog.log" 2>&1 || return 1
  after=$(tree_state i18n/en.tsv)
  [ "$before" = "$after" ] || { echo "extract.py changed i18n/en.tsv: commit the regenerated catalog"; return 1; }
  echo "extract.py leaves i18n/en.tsv unchanged"
}
step_addon() {
  ensure_scope; [ "$addon" = 1 ] || [ "$only" = addon ] || { echo "SKIP: extension/ did not change"; return 0; }
  local before; before=$(tree_state extension/_locales)
  python3 -I "$root/tools/extension/locales.py" >"$run/addon.log" 2>&1 || return 1
  [ "$before" = "$(tree_state extension/_locales)" ] || { echo "locales.py changed extension/_locales: commit it"; return 1; }
  node "$root/tools/extension/test.mjs" >>"$run/addon.log" 2>&1 || return 1
  echo "add-on catalogs unchanged, tools/extension/test.mjs passed"
}
step_website() {
  ensure_scope; [ "$website" = 1 ] || [ "$only" = website ] || { echo "SKIP: website/ and docs/ did not change"; return 0; }
  MDM_SITE_PREVIEW=1 python3 -I "$root/tools/website/build.py" >"$run/website.log" 2>&1 && echo "the website builds (MDM_SITE_PREVIEW=1, English preview)"
}
step_smoke() {
  [ "$fast" = 1 ] && { echo "SKIP: --fast"; return 0; }
  cd "$root" && lowprio cargo build -p mdm-labserver -p mdm-app >"$run/smoke.log" 2>&1 || return 1
  local target debug port url size=3145728 got
  target=$(cargo metadata --no-deps --format-version 1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')
  debug="$target/debug"
  "$debug/labserver" --help 2>&1 | grep -q -- '--bind' || { echo "labserver --help did not list --bind"; return 1; }
  port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1]); s.close()')
  "$debug/labserver" --bind "127.0.0.1:$port" >"$run/lab.log" 2>&1 &
  server_pid=$!
  local i=0
  until curl -fsS "http://127.0.0.1:$port/" >"$run/root.html" 2>/dev/null; do
    i=$((i + 1)); [ $i -gt 60 ] && { echo "the lab server did not answer on 127.0.0.1:$port"; return 1; }
    sleep 0.5
  done
  grep -q FILES "$run/root.html" || { echo "GET / of the lab server does not list its faults"; return 1; }
  url="http://127.0.0.1:$port/gen/$size/verify-smoke.bin?seed=7"
  mkdir -p "$run/data" "$run/download"
  MDM_DATA_DIR="$run/data" MDM_OFFSCREEN=1 timeout 180 "$debug/misterdownloadmanager" --cli get "$url" -o "$run/download" >>"$run/smoke.log" 2>&1 \
    || { echo "mdm-app --cli get failed"; return 1; }
  got=$(find "$run/download" -type f ! -name '*.part' | head -n 1)
  [ -n "$got" ] || { echo "no file arrived"; return 1; }
  [ "$(wc -c <"$got" | tr -d ' ')" = "$size" ] || { echo "wrong size: expected $size"; return 1; }
  curl -fsS "$url" -o "$run/reference.bin" || return 1
  cmp -s "$got" "$run/reference.bin" || { echo "the file differs from the lab server's bytes"; return 1; }
  kill "$server_pid" 2>/dev/null; wait "$server_pid" 2>/dev/null; server_pid=""
  echo "real download through the real program: $(basename "$got"), $size bytes, identical to the lab server's bytes"
}

log "repo $root, base $base, CARGO_BUILD_JOBS=$CARGO_BUILD_JOBS, work folder $run"
step changes "What changed" step_changes
step fmt "Format" step_fmt
step clippy "Lint (clippy)" step_clippy
step test "Tests" step_test
step rules "Review catches" step_rules
step catalog "Translation catalog" step_catalog
step addon "Browser add-on" step_addon
step website "Website" step_website
step smoke "Smoke test" step_smoke
summary 0
