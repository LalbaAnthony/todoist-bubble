#!/usr/bin/env bash
# Build, test and lint loop of the app-dev service (docs/specs.md, section 7.4).
#
# Without arguments: watches /app/crates and runs one pass at start and after every change; a change during a pass cancels it and starts a new one.
# With --once: runs a single pass. Every step runs, except the copy when the build failed, then a summary prints one line per step.

set -uo pipefail

readonly WINDOWS_TARGET="x86_64-pc-windows-gnu"
readonly BUILT_EXE="/app/target/${WINDOWS_TARGET}/debug/todoist-bubble.exe"
readonly OUT_EXE="/out/todoist-bubble.exe"
readonly OUT_TMP="/out/.todoist-bubble.exe.tmp"

if [[ "$#" -eq 0 ]]; then
    exec watchexec \
        --watch /app/crates \
        --project-origin /app \
        --restart \
        --debounce 500ms \
        --shell none \
        -- bash /app/docker/dev-watch.sh --once
fi

if [[ "$1" != "--once" ]]; then
    echo "usage: dev-watch.sh [--once]" >&2
    exit 2
fi

summary=()
failed=0

run_step() {
    local name="$1"
    shift
    echo
    echo "==> ${name}"
    if "$@"; then
        summary+=("OK    ${name}")
        return 0
    fi
    summary+=("FAIL  ${name}")
    failed=1
    return 1
}

skip_step() {
    summary+=("SKIP  $1 ($2)")
}

# Windows locks a running executable: the copy goes to a temporary file, then replaces the target once the application is closed.
copy_exe() {
    cp "${BUILT_EXE}" "${OUT_TMP}" || return 1
    local waiting=0
    until mv -f "${OUT_TMP}" "${OUT_EXE}" 2>/dev/null; do
        if [[ "${waiting}" -eq 0 ]]; then
            echo "dist/dev/todoist-bubble.exe is in use: close the running application, the copy resumes as soon as the file is free."
            waiting=1
        fi
        sleep 2
    done
}

echo "==> Pass started at $(date +%H:%M:%S)"

if run_step "Windows debug build" cargo build --locked -p todoist-bubble --target "${WINDOWS_TARGET}"; then
    run_step "Copy to dist/dev" copy_exe
else
    skip_step "Copy to dist/dev" "build failed"
fi
run_step "Tests" cargo test --locked -p todoist-api -p bubble-core
run_step "Format" cargo fmt --all --check
run_step "Clippy, Linux" cargo clippy --locked --workspace --all-targets -- -D warnings
run_step "Clippy, Windows" cargo clippy --locked --workspace --all-targets --target "${WINDOWS_TARGET}" -- -D warnings

echo
echo "==> Summary, $(date +%H:%M:%S)"
printf '%s\n' "${summary[@]}"

exit "${failed}"
