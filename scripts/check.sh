#!/usr/bin/env bash
# Runs all project checks: formatting, Clippy and all tests.
# Every step of the implementation plan ends with this script passing.
# Any warning printed by cargo (compiler, Clippy, manifest) fails the check.
#
# Usage: scripts/check.sh
set -euo pipefail

# Work from the repository root, wherever the script is started from.
cd "$(dirname "$0")/.."

# Make cargo available even in a shell that has not loaded ~/.cargo/env.
if ! command -v cargo >/dev/null 2>&1 && [ -f "$HOME/.cargo/env" ]; then
    # shellcheck source=/dev/null
    . "$HOME/.cargo/env"
fi

# Output of all steps, searched for warnings at the end.
log="$(mktemp)"
trap 'rm -f "$log"' EXIT

step() {
    echo
    echo "==> $1"
    shift
    "$@" 2>&1 | tee -a "$log"
}

step "Test data (scripts/fetch-test-data.sh)" scripts/fetch-test-data.sh
step "Formatting (cargo fmt --check)" cargo fmt --all -- --check
step "Lints (cargo clippy)" cargo clippy --workspace --all-targets -- -D warnings
step "Tests (cargo test)" cargo test --workspace

if grep -q '^warning' "$log"; then
    echo
    echo "FAILED: cargo printed warnings:"
    grep '^warning' "$log"
    exit 1
fi

echo
echo "All checks passed."
