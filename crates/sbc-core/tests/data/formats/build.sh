#!/usr/bin/env bash
# Rebuilds program.com and program.lbl from program.s with cc65 (ca65, ld65).
# The results are versioned, so the tests do not need cc65.
set -euo pipefail
cd "$(dirname "$0")"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
ca65 -o "$work/program.o" program.s
ld65 -C program.cfg -o program.com -Ln program.lbl "$work/program.o"
