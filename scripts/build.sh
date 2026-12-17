#!/usr/bin/env bash
# Builds the emulator as one executable file, optimised, with SDL3 linked in
# (it needs no SDL3 library of the system), and copies it into a directory.
#
# Usage: scripts/build.sh [directory]
#   directory  where to put sbc-emu (created if missing);
#              default: dist/ in the repository
#
# Example: scripts/build.sh ~/.local/bin
#   then `sbc-emu <config-file>` works in any directory
#   (docs/development-setup.md, section 10).
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
# A relative directory is taken from where the script is started.
destination="$(realpath -m "${1:-$root/dist}")"

# Make cargo available even in a shell that has not loaded ~/.cargo/env.
if ! command -v cargo >/dev/null 2>&1 && [ -f "$HOME/.cargo/env" ]; then
    # shellcheck source=/dev/null
    . "$HOME/.cargo/env"
fi

cd "$root"
echo "==> Building (cargo build --release -p sbc-emu)"
cargo build --release -p sbc-emu

mkdir -p "$destination"
install -m 755 target/release/sbc-emu "$destination/sbc-emu"

echo "==> Checking $destination/sbc-emu"
"$destination/sbc-emu" --version
if ldd "$destination/sbc-emu" | grep -q 'libSDL3'; then
    echo "error: sbc-emu needs a separate SDL3 library; SDL3 should be linked in" >&2
    exit 1
fi

echo
echo "Built: $destination/sbc-emu"
case ":$PATH:" in
    *":$destination:"*)
        echo "The directory is in PATH: run it as  sbc-emu <config-file>"
        ;;
    *)
        echo "Run it as  $destination/sbc-emu <config-file>"
        echo "(to run it as just  sbc-emu, see docs/development-setup.md, section 10)"
        ;;
esac

cp $destination/sbc-emu ~/local/bin
