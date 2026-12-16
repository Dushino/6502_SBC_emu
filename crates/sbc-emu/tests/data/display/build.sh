#!/usr/bin/env bash
# Rebuilds scan.bin from scan.s with cc65 (ca65, ld65).
# The result is versioned, so the tests do not need cc65.
set -euo pipefail
cd "$(dirname "$0")"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
ca65 -o "$work/scan.o" scan.s
ld65 -C scan.cfg -o scan.bin "$work/scan.o"
