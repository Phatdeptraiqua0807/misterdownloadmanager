#!/usr/bin/env bash
# The app's programs a pull request's CI run already built, gathered for its artifact (ci.yml):
# a reviewer's test machine downloads and runs them instead of building the pull request itself.
# Nothing is compiled here. A program is taken only when the run built its crate for this pull
# request (CARGO_ARGS has `--workspace` or `-p <crate>`): a copy restored from main's cache would
# otherwise pass for the pull request's.
#
#   tools/ci/pr-programs.sh <system> <build> <folder>
#     system  e.g. windows7-x64 (the artifact's name), or `runner` for the runner's own:
#             linux-x86_64, windows-x64, macos-arm64
#     build   debug or release-win7 (the artifact's name, and the summary says what it means)
#     folder  where cargo left the programs (target/debug, target/<triple>/release)
#
# Environment: CARGO_ARGS, PR (its number), HEAD_SHA (the pull request's head commit), and
# GitHub's RUNNER_TEMP, GITHUB_SHA (the merge commit built), GITHUB_OUTPUT, GITHUB_STEP_SUMMARY.
# Outputs: `name` (empty when there is nothing to upload) and `dir`.
set -euo pipefail

system=$1 build=$2 folder=$3
: "${CARGO_ARGS:?}" "${PR:?}" "${HEAD_SHA:?}" "${RUNNER_TEMP:?}" "${GITHUB_OUTPUT:?}"
summary=${GITHUB_STEP_SUMMARY:-/dev/null}

if [ "$system" = runner ]; then
  case "$RUNNER_OS-$RUNNER_ARCH" in
    Linux-X64) system=linux-x86_64 ;;
    Windows-X64) system=windows-x64 ;;
    *) system=$(echo "$RUNNER_OS-$RUNNER_ARCH" | tr '[:upper:]' '[:lower:]') ;;
  esac
fi
case "$system" in windows*) ext=.exe ;; *) ext= ;; esac
if command -v sha256sum > /dev/null; then sha256_of() { sha256sum "$1" | cut -d' ' -f1; }
else sha256_of() { shasum -a 256 "$1" | cut -d' ' -f1; }; fi
# Git Bash on Windows: its own form of the runner's folder here, Windows' for the upload step.
temp=$RUNNER_TEMP
if command -v cygpath > /dev/null; then temp=$(cygpath -u "$RUNNER_TEMP"); fi

# Linux: the artifact's copies lose their debug information (most of a debug build's size; the
# symbol table stays, so a backtrace still names its functions). The tests' build keeps it.
strip_debug=
case "$system" in linux*) if command -v strip > /dev/null; then strip_debug=1; fi ;; esac
size_of() { awk -v b="$(wc -c < "$1" | tr -d ' ')" 'BEGIN { printf "%.1f MB", b / 1048576 }'; }

built() { [[ " $CARGO_ARGS " == *" --workspace "* || " $CARGO_ARGS " == *" -p $1 "* ]]; }

name="mdm-pr$PR-$system-$build-$HEAD_SHA"
out="$temp/pr-programs/$name"
mkdir -p "$out"

rows=() found=0
# The app's program, and the command line's launcher (the app's program runs the commands itself,
# `misterdownloadmanager --cli ...`; the launcher is there when its crate was built too).
for pair in mdm-app:misterdownloadmanager mdm-cli:misterdownloadmanager-cli; do
  crate=${pair%%:*} program=${pair#*:}$ext
  if ! built "$crate"; then
    rows+=("| \`$program\` | not built by this run (the pull request doesn't affect $crate) | |")
    continue
  fi
  if [ ! -f "$folder/$program" ]; then
    rows+=("| \`$program\` | not found in $folder | |")
    continue
  fi
  cp "$folder/$program" "$out/$program"
  found=$((found + 1))
  size=$(size_of "$out/$program")
  if [ -n "$strip_debug" ]; then
    strip --strip-debug "$out/$program"
    size="$(size_of "$out/$program") (stripped; $size before)"
  fi
  rows+=("| \`$program\` | $size | \`$(sha256_of "$out/$program")\` |")
done

{
  echo "## The app's programs, for review in a test VM"
  echo
  if [ "$found" = 0 ]; then
    echo "None this run: nothing uploaded."
  else
    echo "Artifact \`$name\`, kept 3 days. Built from pull request #$PR's head \`$HEAD_SHA\` merged into its base (merge commit \`${GITHUB_SHA:-?}\`), as every job of this run."
    case "$build" in
      debug) echo "A debug build (the tests' own), not optimised: fine for a functional review, slower than a release." ;;
      release-win7) echo "Windows 7's build (Rust's win7 target, release without link-time optimisation and without default features, so without the browser-like connection); it runs on Windows 7 SP1 to 11." ;;
    esac
    # Linux: built on the runner's system, it needs that system's C library or a newer one.
    case "$system" in linux*)
      glibc=$(objdump -T "$out/misterdownloadmanager" 2>/dev/null | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1 || true)
      if [ -n "$glibc" ]; then
        echo "It needs glibc ${glibc#GLIBC_} or newer (the runner's system): an older distribution can't start it."
      fi ;;
    esac
    if [ -n "$strip_debug" ]; then
      echo "Stripped of its debug information (\`strip --strip-debug\`: function names kept) to keep the download small; the tests' build keeps it."
    fi
    echo "It is the pull request's code: run it only inside a test VM, with \`MDM_DATA_DIR\` set to a folder of its own."
  fi
  echo
  echo "| program | size | SHA-256 |"
  echo "|---|---|---|"
  printf '%s\n' "${rows[@]}"
} >> "$summary"

if [ "$found" = 0 ]; then
  echo "name=" >> "$GITHUB_OUTPUT"
  exit 0
fi
# What the download checks: the pull request's head commit and each program's SHA-256.
{
  echo "pr: $PR"
  echo "head: $HEAD_SHA"
  echo "merge: ${GITHUB_SHA:-}"
  echo "system: $system"
  echo "build: $build"
  echo "run: ${GITHUB_RUN_ID:-}"
} > "$out/BUILD.txt"
# (No `case` inside `$(...)`: macOS's bash 3.2 can't parse its patterns' parentheses there.)
for f in "$out"/*; do
  f=${f##*/}
  if [ "$f" != BUILD.txt ] && [ "$f" != SHA256SUMS ]; then
    echo "$(sha256_of "$out/$f")  $f"
  fi
done > "$out/SHA256SUMS"
ls -l "$out"
echo "name=$name" >> "$GITHUB_OUTPUT"
if command -v cygpath > /dev/null; then echo "dir=$(cygpath -w "$out")" >> "$GITHUB_OUTPUT"
else echo "dir=$out" >> "$GITHUB_OUTPUT"; fi
