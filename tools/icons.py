#!/usr/bin/env python3
"""Renders the UI icons and hint-bar glyphs of docs/design/icons/ (ui/*.svg, then glyphs/*.svg, each
in name order) into atlases for the UI, so that the program needs no SVG renderer:

  assets/ui/icons/icons-<pixels>.png   one atlas per pixel size: white with alpha (the UI tints it)
  assets/ui/icons/index.json           the order of the icons, the sizes and the layout

Icons are drawn at the final pixel size (docs/design/icons/README.md 1). A cell is the icon with
PADDING transparent pixels around it, COLUMNS cells a row; icon n is in row n / COLUMNS, column
n % COLUMNS. The sizes are those of the icon sizes in units at the scales of 720p, 1080p, 1440p and
2160p (pixels = units × height / 1080); the UI takes the size it needs or the next larger one.

Usage: tools/icons.py [--resvg PATH]   (resvg 0.51 or later; standard library only)
"""

import argparse
import json
import subprocess
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path

REPOSITORY = Path(__file__).resolve().parent.parent
SOURCE = REPOSITORY / "docs/design/icons"
TARGET = REPOSITORY / "assets/ui/icons"
SVG = "http://www.w3.org/2000/svg"
COLUMNS = 10
PADDING = 1
# Icon sizes in units (README 1) at the scales of 720p and 1080p; the common ones also at 1440p and 2160p.
SIZES = {
    (20, 28, 36, 48, 96): (2 / 3, 1),
    (28, 36): (4 / 3, 2),
}


def pixel_sizes() -> list[int]:
    return sorted({round(units * scale) for group, scales in SIZES.items() for units in group for scale in scales})


def icons() -> list[tuple[str, ET.Element]]:
    """Name and parsed file of each icon, UI icons first."""
    found = []
    for folder in ("ui", "glyphs"):
        for file in sorted((SOURCE / folder).glob("*.svg")):
            found.append((file.stem, ET.parse(file).getroot()))
    return found


def atlas(found: list[tuple[str, ET.Element]], pixels: int) -> str:
    """An SVG with every icon at `pixels` in its cell; nested <svg> elements keep each file's own view box."""
    cell = pixels + 2 * PADDING
    rows = (len(found) + COLUMNS - 1) // COLUMNS
    root = ET.Element(f"{{{SVG}}}svg", width=str(COLUMNS * cell), height=str(rows * cell))
    for n, (_, icon) in enumerate(found):
        nested = ET.SubElement(root, f"{{{SVG}}}svg", dict(icon.attrib))
        nested.set("x", str(n % COLUMNS * cell + PADDING))
        nested.set("y", str(n // COLUMNS * cell + PADDING))
        nested.set("width", str(pixels))
        nested.set("height", str(pixels))
        nested.set("color", "#FFFFFF")
        nested.extend(list(icon))
    ET.register_namespace("", SVG)
    return ET.tostring(root, encoding="unicode")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--resvg", default="/workspace/arl-cache/resvg/bin/resvg")
    resvg = parser.parse_args().resvg
    found = icons()
    sizes = pixel_sizes()
    TARGET.mkdir(parents=True, exist_ok=True)
    for old in TARGET.glob("icons-*.png"):
        old.unlink()
    with tempfile.TemporaryDirectory() as folder:
        for pixels in sizes:
            source = Path(folder) / f"icons-{pixels}.svg"
            source.write_text(atlas(found, pixels))
            subprocess.run([resvg, source, TARGET / f"icons-{pixels}.png"], check=True)
    index = {
        "source": "docs/design/icons (ui, then glyphs); made by tools/icons.py",
        "columns": COLUMNS,
        "padding": PADDING,
        "sizes": sizes,
        "icons": [name for name, _ in found],
    }
    (TARGET / "index.json").write_text(json.dumps(index, indent=1) + "\n")
    print(f"{len(found)} icons in {len(sizes)} sizes: {sizes}")


if __name__ == "__main__":
    main()
