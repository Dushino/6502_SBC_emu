#!/usr/bin/env bash
# Rebuilds prog.bin, prog.lbl and prog.dbg from prog.s with cc65 (ca65,
# ld65). The results are versioned, so the tests do not need cc65.
set -euo pipefail
cd "$(dirname "$0")"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
ca65 -g -o "$work/prog.o" prog.s
ld65 -C prog.ld.cfg -o prog.bin -Ln prog.lbl --dbgfile prog.dbg "$work/prog.o"
