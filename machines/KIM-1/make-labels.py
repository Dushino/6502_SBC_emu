#!/usr/bin/env python3
"""Makes kim1.lbl, the labels of the KIM-1 monitor, from the listing in
doc/userman.txt (appendix "KIM-1 program listings", typed in by hand).

The listing is converted for ca65, corrected where it was typed wrong (see
FIXES) and assembled; the result must equal the original ROMs byte for byte
(6530-003 at $1800, 6530-002 at $1C00), otherwise nothing is written.
Needs cc65 (ca65, ld65), as described in docs/development-setup.md.

    python3 machines/KIM-1/make-labels.py
"""

import pathlib
import re
import subprocess
import sys
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
LISTING = HERE / "doc" / "userman.txt"
ROMS = [HERE / "6530-003 fillerbyte00.bin", HERE / "6530-002 fillerbyte00.bin"]
LABELS = HERE / "kim1.lbl"

# Corrections of the typed listing, found by comparing with the ROMs.
FIXES = [
    # The count of the timer is read at $1746 (A0 = 0), the flag at $1747.
    ("CLKRDT := SAD+7", "CLKRDT := SAD+6"),
    # LOADT: "/" ends a record: go and compare the checksum.
    ("        cmp  #$2F\n        beq  LOADT5", "        cmp  #$2F\n        beq  LOADT8"),
    # DUMP: the high byte of the checksum is printed as a byte.
    ("        lda  CHKHI\n        jsr  PRTPNT", "        lda  CHKHI\n        jsr  PRTBYT"),
    # DUMP: no `jsr CHK` after the checksum of the last record.
    ("        jsr  PRTBYT\n        jsr  CHK\n        jmp  CLEAR", "        jsr  PRTBYT\n        jmp  CLEAR"),
    # SCAND: X (21) selects no output of the 74145: all digits off.
    ("        bne  SCAND1\n        sty  SBD", "        bne  SCAND1\n        stx  SBD"),
    # GETBYT: a typing error.
    ("        lsr  GETCH", "        jsr  GETCH"),
    # The vectors are at $1FFA; the ROM has three bytes $00 before them.
    ("NMIENT:", ".res $1FFA - *, 0\nNMIENT:"),
]

LINK = """MEMORY { ROM: start = $1800, size = $800, file = %O, fill = yes, fillval = $00; }
SEGMENTS { CODE: load = ROM, type = ro; }
"""


def convert(text):
    """The listing as a ca65 source."""
    lines = text.split("\n")
    start = next(i for i, l in enumerate(lines) if l.startswith("; Source code of the KIM-1"))
    end = next(i for i, l in enumerate(lines) if l.strip() == ".en")
    out = []
    for line in lines[start:end]:
        code = line.split(";", 1)[0].rstrip()
        if not code.strip():
            continue
        equate = re.match(r"^\.eq\s+(\w+)\s*=\s*(.*)$", code.strip())
        if equate:
            # `:=` makes it a label, so that it goes into the label file.
            out.append(f"{equate.group(1)} := {equate.group(2)}")
            continue
        base = re.match(r"^\.ba\s+(\S+)", code.strip())
        if base:
            if any(l.startswith(".org") for l in out):
                out.append(f".res {base.group(1)} - *, 0")
            else:
                out.append(f".org {base.group(1)}")
            continue
        label = None
        if not code[0].isspace():
            parts = code.split(None, 1)
            label = parts[0]
            code = parts[1] if len(parts) > 1 else ""
        code = code.strip()
        code = re.sub(r'#"(.)"', r"#'\1'", code)
        code = re.sub(r"^\.(by|tx)\b", ".byte", code)
        code = re.sub(r"^\.wo\b", ".word", code)
        if label:
            out.append(f"{label}:")
        if code:
            out.append(f"        {code}")
    source = "\n".join(out) + "\n"
    for old, new in FIXES:
        if source.count(old) != 1:
            sys.exit(f"the correction `{old}` does not fit the listing")
        source = source.replace(old, new)
    return source


def main():
    source = convert(LISTING.read_text(encoding="latin-1"))
    with tempfile.TemporaryDirectory() as work:
        work = pathlib.Path(work)
        (work / "kim.s").write_text(source)
        (work / "kim.cfg").write_text(LINK)
        subprocess.run(["ca65", "-g", "-o", work / "kim.o", work / "kim.s"], check=True)
        subprocess.run(
            ["ld65", "-C", work / "kim.cfg", "-o", work / "kim.bin", "-Ln", work / "kim.lbl",
             work / "kim.o"],
            check=True,
        )
        built = (work / "kim.bin").read_bytes()
        original = b"".join(rom.read_bytes() for rom in ROMS)
        if built != original:
            first = next(i for i in range(len(original)) if built[i] != original[i])
            sys.exit(f"the listing differs from the ROMs at ${0x1800 + first:04X}")
        labels = sorted((work / "kim.lbl").read_text().splitlines(), key=lambda l: l.split()[1:])
        LABELS.write_text("\n".join(labels) + "\n")
    print(f"{LABELS.name}: {len(labels)} labels; the listing equals the ROMs")


if __name__ == "__main__":
    main()
