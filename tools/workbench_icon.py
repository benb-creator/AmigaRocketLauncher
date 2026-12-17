#!/usr/bin/env python3
"""Writes the Workbench icons of "Back to launcher" (assets/amiga/Back to launcher.info) and of the THEA1200's
install script (amiga/scripts/install.info, which goes to ARL/ on the stick) from the pixel rows of
docs/design/icons/workbench-icon.txt: one digit per pixel, the colour number of 2 bitplanes.

The icon is a DiskObject of Workbench 1.3 (version 1, revision 0), which Workbench 2 and 3 read too: a project
whose default tool is C:IconX, which runs the script of the same name; no second image (Workbench complements
the image when it is selected), no position, no tool types.

  tools/workbench_icon.py

Standard library only.
"""

import struct
from pathlib import Path

REPOSITORY = Path(__file__).resolve().parent.parent
PIXELS = REPOSITORY / "docs" / "design" / "icons" / "workbench-icon.txt"
ICONS = [
    REPOSITORY / "assets" / "amiga" / "Back to launcher.info",
    REPOSITORY / "amiga" / "scripts" / "install.info",
]


def planes(rows: list) -> bytes:
    """The bitplanes one after the other, each row padded to 16 bits, the leftmost pixel in the highest bit."""
    width = len(rows[0])
    data = b""
    for plane in range(2):
        for row in rows:
            line = bytearray((width + 15) // 16 * 2)
            for x, colour in enumerate(row):
                if colour >> plane & 1:
                    line[x // 8] |= 0x80 >> x % 8
            data += bytes(line)
    return data


def info(rows: list, tool: str) -> bytes:
    width, height = len(rows[0]), len(rows)
    no_position = -0x80000000
    # struct Gadget: next, left, top, width, height; flags GADGIMAGE | GADGBACKFILL (complemented inside its
    # outline when selected), activation RELVERIFY | GADGIMMEDIATE, BOOLGADGET; render (present), select render,
    # text, mutual exclude, special info, id, user data (revision 0).
    gadget = struct.pack(">IhhhhHHHIIIiIHI", 0, 0, 0, width, height, 0x0005, 0x0003, 0x0001, 1, 0, 0, 0, 0, 0, 0)
    # struct DiskObject: magic, version, gadget, type WBPROJECT, default tool and tool types (present or not),
    # position, drawer data, tool window, stack size.
    head = struct.pack(">HH", 0xE310, 1) + gadget + struct.pack(">BBIIiiIIi", 4, 0, 1, 0, no_position, no_position,
                                                                 0, 0, 4096)
    # struct Image: left, top, width, height, depth, data (present), plane pick, plane on/off, next.
    image = struct.pack(">hhhhhIBBI", 0, 0, width, height, 2, 1, 3, 0, 0) + planes(rows)
    text = tool.encode("latin-1") + b"\0"
    return head + image + struct.pack(">I", len(text)) + text


def main():
    rows = [[int(c) for c in line.strip()] for line in PIXELS.read_text(encoding="ascii").splitlines() if line.strip()]
    if len(rows) != 24 or any(len(row) != 48 or max(row) > 3 for row in rows):
        raise SystemExit(f"{PIXELS}: expected 24 rows of 48 digits 0 to 3")
    for icon in ICONS:
        icon.write_bytes(info(rows, "C:IconX"))
        print(icon.relative_to(REPOSITORY), icon.stat().st_size)


if __name__ == "__main__":
    main()
