#!/usr/bin/env bash
# Downloads the SingleStepTests used by the CPU tests into test-data/, which
# is ignored by git. Files already present are skipped, so the script is
# cheap to run again; scripts/check.sh calls it before the tests.
#
# Source: https://github.com/SingleStepTests/65x02 (MIT licence), pinned to
# one commit so the tests stay reproducible. Only the files of documented
# opcodes are downloaded (about 4 MB each).
#
# Usage: scripts/fetch-test-data.sh
set -euo pipefail

cd "$(dirname "$0")/.."

COMMIT=2f6980a2d95757486c7bee24355c360e40e2a224
BASE="https://raw.githubusercontent.com/SingleStepTests/65x02/$COMMIT"
ROOT=test-data/65x02

# The 151 documented opcodes of the NMOS 6502 (crates/sbc-core/src/cpu/opcodes.rs).
NMOS_6502_OPCODES=(
    00 01 05 06 08 09 0a 0d 0e 10 11 15 16 18 19 1d 1e 20 21 24 25 26 28 29
    2a 2c 2d 2e 30 31 35 36 38 39 3d 3e 40 41 45 46 48 49 4a 4c 4d 4e 50 51
    55 56 58 59 5d 5e 60 61 65 66 68 69 6a 6c 6d 6e 70 71 75 76 78 79 7d 7e
    81 84 85 86 88 8a 8c 8d 8e 90 91 94 95 96 98 99 9a 9d a0 a1 a2 a4 a5 a6
    a8 a9 aa ac ad ae b0 b1 b4 b5 b6 b8 b9 ba bc bd be c0 c1 c4 c5 c6 c8 c9
    ca cc cd ce d0 d1 d5 d6 d8 d9 dd de e0 e1 e4 e5 e6 e8 e9 ea ec ed ee f0
    f1 f5 f6 f8 f9 fd fe
)

# The documented opcodes of the WDC 65C02 (crates/sbc-core/src/cpu/opcodes.rs),
# without WAI ($cb) and STP ($db): their files are empty, as the
# SingleStepTests cannot test them.
WDC_65C02_OPCODES=(
    00 01 04 05 06 07 08 09 0a 0c 0d 0e 0f 10 11 12 14 15 16 17 18 19 1a 1c
    1d 1e 1f 20 21 24 25 26 27 28 29 2a 2c 2d 2e 2f 30 31 32 34 35 36 37 38
    39 3a 3c 3d 3e 3f 40 41 45 46 47 48 49 4a 4c 4d 4e 4f 50 51 52 55 56 57
    58 59 5a 5d 5e 5f 60 61 64 65 66 67 68 69 6a 6c 6d 6e 6f 70 71 72 74 75
    76 77 78 79 7a 7c 7d 7e 7f 80 81 84 85 86 87 88 89 8a 8c 8d 8e 8f 90 91
    92 94 95 96 97 98 99 9a 9c 9d 9e 9f a0 a1 a2 a4 a5 a6 a7 a8 a9 aa ac ad
    ae af b0 b1 b2 b4 b5 b6 b7 b8 b9 ba bc bd be bf c0 c1 c4 c5 c6 c7 c8 c9
    ca cc cd ce cf d0 d1 d2 d5 d6 d7 d8 d9 da dd de df e0 e1 e4 e5 e6
    e7 e8 e9 ea ec ed ee ef f0 f1 f2 f5 f6 f7 f8 f9 fa fd fe ff
)

# Downloads one file to $2, atomically (a partial download never remains).
download() {
    local url="$1" target="$2"
    curl -sSf --retry 3 -o "$target.part" "$url"
    mv "$target.part" "$target"
}

# fetch_set <cpu directory> <opcode>...
fetch_set() {
    local cpu="$1"
    shift
    local dir="$ROOT/$cpu/v1"
    mkdir -p "$dir"

    local missing=()
    local opcode
    for opcode in "$@"; do
        [ -s "$dir/$opcode.json" ] || missing+=("$opcode")
    done
    if [ ${#missing[@]} -eq 0 ]; then
        echo "SingleStepTests $cpu: all $# files present"
        return
    fi

    echo "SingleStepTests $cpu: downloading ${#missing[@]} files (about 4 MB each)..."
    export -f download
    printf '%s\n' "${missing[@]}" |
        xargs -P 8 -I '{}' bash -c 'download "$1/{}.json" "$2/{}.json"' _ "$BASE/$cpu/v1" "$dir"
    echo "SingleStepTests $cpu: done"
}

mkdir -p "$ROOT"
[ -s "$ROOT/LICENSE" ] || download "$BASE/LICENSE" "$ROOT/LICENSE"

fetch_set 6502 "${NMOS_6502_OPCODES[@]}"
fetch_set wdc65c02 "${WDC_65C02_OPCODES[@]}"
