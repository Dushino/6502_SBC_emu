#!/usr/bin/env bash
# Rebuilds esp32test.bin and esp32test.lbl from esp32test.s with cc65 (ca65,
# ld65). The results are versioned, so the tests do not need cc65.
set -euo pipefail
cd "$(dirname "$0")"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
ca65 -g -o "$work/esp32test.o" esp32test.s
ld65 -C esp32test.cfg -o esp32test.bin -Ln esp32test.lbl "$work/esp32test.o"
