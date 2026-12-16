#!/usr/bin/env bash
# Rebuilds nmos6502.bin and wdc65c02.bin from their sources with cc65 (ca65,
# ld65). The results are versioned, so the tests do not need cc65.
set -euo pipefail
cd "$(dirname "$0")"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
for name in nmos6502 wdc65c02; do
    ca65 -o "$work/$name.o" "$name.s"
    ld65 -C disasm.cfg -o "$name.bin" "$work/$name.o"
done
