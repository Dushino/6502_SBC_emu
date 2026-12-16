#!/usr/bin/env bash
# Rebuilds g3test.bin and g3test.lbl from g3test.s with cc65 (ca65, ld65).
# The results are versioned, so the tests do not need cc65.
set -euo pipefail
cd "$(dirname "$0")"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
ca65 -g -o "$work/g3test.o" g3test.s
ld65 -C g3test.cfg -o g3test.bin -Ln g3test.lbl "$work/g3test.o"
