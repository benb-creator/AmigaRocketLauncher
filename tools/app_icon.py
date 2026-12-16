#!/usr/bin/env python3
"""Renders the app icon of docs/design/icons/README.md 4 for the packages and the window:

  packaging/icons/app-icon-<size>.png   16, 24, 32 from app-icon-small.svg; 48 to 1024 from app-icon.svg
  packaging/icons/app-icon.ico          Windows: 16, 24, 32, 48, 64, 256
  packaging/icons/app-icon.icns         macOS: the tile at 824 of 1024, transparent around it

Needs resvg (https://github.com/linebender/resvg); run it after a change to the SVGs and commit the results:

  tools/app_icon.py [--resvg PATH]

Standard library only.
"""

import argparse
import re
import struct
import subprocess
import tempfile
from pathlib import Path

REPOSITORY = Path(__file__).resolve().parent.parent
DESIGN = REPOSITORY / "docs" / "design" / "icons"
ICONS = REPOSITORY / "packaging" / "icons"

SIZES = [16, 24, 32, 48, 64, 128, 256, 512, 1024]
WINDOWS = [16, 24, 32, 48, 64, 256]
# Types of an .icns by pixel size; the @2x types hold the same pixels as the plain ones of that size.
MACOS = {16: ["icp4"], 32: ["icp5", "ic11"], 64: ["icp6", "ic12"], 128: ["ic07"], 256: ["ic08", "ic13"],
         512: ["ic09", "ic14"], 1024: ["ic10"]}


def source(size: int) -> str:
    """The SVG drawn for a size: the small one has fewer details on the 16 px grid."""
    name = "app-icon-small.svg" if size <= 32 else "app-icon.svg"
    return (DESIGN / name).read_text(encoding="utf-8")


def render(resvg: str, svg: str, size: int, folder: Path) -> bytes:
    path = folder / "icon.svg"
    path.write_text(svg, encoding="utf-8")
    subprocess.run([resvg, "-w", str(size), "-h", str(size), path, folder / "icon.png"], check=True)
    return (folder / "icon.png").read_bytes()


def inset(svg: str, size: int) -> str:
    """The icon with its tile at 824 of 1024 in the middle of a transparent square, in whole pixels."""
    tile = round(size * 824 / 1024 / 2) * 2
    start = re.search(r"<svg\b[^>]*>", svg)
    view = re.search(r'viewBox="([^"]+)"', start.group(0)).group(1)
    inner = f'<svg x="{(size - tile) // 2}" y="{(size - tile) // 2}" width="{tile}" height="{tile}" viewBox="{view}">'
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 {size} {size}">'
            + inner + svg[start.end():] + "</svg>")


def ico(images: dict) -> bytes:
    """An .ico of PNG images (Windows Vista and later read PNG at every size)."""
    head = struct.pack("<HHH", 0, 1, len(images))
    offset = len(head) + 16 * len(images)
    entries, data = b"", b""
    for size, png in images.items():
        # 256 is written as 0.
        entries += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(png), offset + len(data))
        data += png
    return head + entries + data


def icns(images: dict) -> bytes:
    """An .icns of PNG images: each type, then its length with the 8 bytes of its header."""
    body = b"".join(kind.encode("ascii") + struct.pack(">I", 8 + len(png)) + png
                    for size, png in images.items() for kind in MACOS[size])
    return b"icns" + struct.pack(">I", 8 + len(body)) + body


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--resvg", default="resvg", help="the resvg program (default: resvg on the PATH)")
    arguments = parser.parse_args()
    ICONS.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as folder:
        pngs = {size: render(arguments.resvg, source(size), size, Path(folder)) for size in SIZES}
        macos = {size: render(arguments.resvg, inset(source(size), size), size, Path(folder)) for size in MACOS}
    for size, png in pngs.items():
        (ICONS / f"app-icon-{size}.png").write_bytes(png)
    (ICONS / "app-icon.ico").write_bytes(ico({size: pngs[size] for size in WINDOWS}))
    (ICONS / "app-icon.icns").write_bytes(icns(macos))
    for path in sorted(ICONS.iterdir()):
        print(path.relative_to(REPOSITORY), path.stat().st_size)


if __name__ == "__main__":
    main()
