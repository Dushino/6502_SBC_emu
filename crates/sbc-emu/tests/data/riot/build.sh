#!/usr/bin/env bash
# Rebuilds riot.bin from riot.s with cc65 (ca65, ld65).
# The result is versioned, so the tests do not need cc65.
set -euo pipefail
cd "$(dirname "$0")"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
ca65 -o "$work/riot.o" riot.s
ld65 -C riot.ld.cfg -o riot.bin "$work/riot.o"
