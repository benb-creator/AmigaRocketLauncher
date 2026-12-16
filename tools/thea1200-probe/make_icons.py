#!/usr/bin/env python3
"""Writes the Workbench icons of the probe (Amiga DiskObject format, icon.library V40)
and checks them by parsing them back.

Usage: make_icons.py <out dir>   writes <out dir>/ARL-Probe.info and <out dir>/ARL-Probe/Probe.info
"""
import os
import struct
import sys

WBDRAWER = 2
WBPROJECT = 4
NO_ICON_POSITION = 0x80000000
# Colours of the Workbench 3.1 palette: 0 grey (background), 1 black, 2 white, 3 blue.
GREY, BLACK, WHITE, BLUE = 0, 1, 2, 3
DEPTH = 2


def canvas(width, height):
    return [[GREY] * width for _ in range(height)]


def rect(pixels, x0, y0, x1, y1, fill, border=BLACK):
    for y in range(y0, y1 + 1):
        for x in range(x0, x1 + 1):
            edge = x in (x0, x1) or y in (y0, y1)
            pixels[y][x] = border if edge else fill


def probe_pixels():
    """A page with text lines under a magnifying glass."""
    pixels = canvas(40, 26)
    rect(pixels, 4, 0, 25, 23, WHITE)
    for y in range(0, 6):
        for x in range(20, 26):
            if x - 20 > y:
                pixels[y][x] = GREY
            elif x - 20 == y or x == 20 or y == 5:
                pixels[y][x] = BLACK
            else:
                pixels[y][x] = BLUE
    for y, x1 in ((8, 22), (11, 19), (14, 22), (17, 16), (20, 18)):
        for x in range(7, x1 + 1):
            pixels[y][x] = BLUE
    cx, cy = 27, 16
    for y in range(26):
        for x in range(40):
            d = (x - cx) ** 2 + (y - cy) ** 2
            if d <= 16:
                pixels[y][x] = WHITE if (x - cx, y - cy) in ((-2, -2), (-1, -2), (-2, -1)) else BLUE
            elif d <= 40:
                pixels[y][x] = BLACK
    for i in range(6):
        for x, y in ((31 + i, 20 + i), (32 + i, 20 + i), (31 + i, 21 + i)):
            if x < 40 and y < 26:
                pixels[y][x] = BLACK
    return pixels


def drawer_pixels():
    """A drawer seen from the front, slightly from above."""
    pixels = canvas(44, 22)
    for y in range(1, 22):
        left, right = 38 + max(0, 5 - y), 42 - max(0, y - 17)
        for x in range(left, right + 1):
            pixels[y][x] = BLACK if x in (left, right) or y == 21 else BLUE
    for y in range(1, 6):
        shift = 5 - y
        for x in range(2 + shift, 38 + shift + 1):
            edge = y in (1, 5) or x in (2 + shift, 38 + shift)
            pixels[y][x] = BLACK if edge else BLUE
    rect(pixels, 2, 5, 38, 21, WHITE)
    rect(pixels, 14, 10, 26, 14, BLUE)
    return pixels


def bitplanes(pixels):
    height, width = len(pixels), len(pixels[0])
    words = (width + 15) // 16
    data = bytearray()
    for plane in range(DEPTH):
        for row in pixels:
            for word in range(words):
                value = 0
                for bit in range(16):
                    x = word * 16 + bit
                    if x < width and row[x] >> plane & 1:
                        value |= 0x8000 >> bit
                data += struct.pack(">H", value)
    return bytes(data)


def text(value):
    raw = value.encode("latin-1") + b"\0"
    return struct.pack(">I", len(raw)) + raw


def disk_object(kind, pixels, default_tool=None, tool_types=(), stack=0, drawer=None):
    """drawer: (left, top, width, height) of the drawer window."""
    height, width = len(pixels), len(pixels[0])
    gadget = struct.pack(
        ">IhhhhHHHIIIiIHI",
        0, 0, 0, width, height,
        0x0005,  # GFLG_GADGIMAGE | GFLG_GADGBACKFILL
        0x0001,  # GACT_RELVERIFY
        0x0001,  # GTYP_BOOLGADGET
        1, 0, 0, 0, 0, 0,  # GadgetRender set: one image follows
        1,  # UserData: icon revision 1 (OS 2.x and later), adds DrawerData2
    )
    data = struct.pack(">HH", 0xE310, 1) + gadget + struct.pack(
        ">BBIIIIIII", kind, 0, int(bool(default_tool)), int(bool(tool_types)),
        NO_ICON_POSITION, NO_ICON_POSITION, int(bool(drawer)), 0, stack)
    if drawer:
        left, top, w, h = drawer
        new_window = struct.pack(">hhhhBBIIIIIIIhhHHH", left, top, w, h, 255, 255,
                                 0, 0, 0, 0, 0, 0, 0, 90, 40, 0xFFFF, 0xFFFF, 1)
        data += new_window + struct.pack(">II", 0, 0)
    data += struct.pack(">hhhhhIBBI", 0, 0, width, height, DEPTH, 1, (1 << DEPTH) - 1, 0, 0)
    data += bitplanes(pixels)
    if default_tool:
        data += text(default_tool)
    if tool_types:
        data += struct.pack(">I", (len(tool_types) + 1) * 4)
        for entry in tool_types:
            data += text(entry)
    if drawer:
        data += struct.pack(">IH", 1, 1)  # DDFLAGS_SHOWICONS, DDVM_BYICON
    return data


def parse(data):
    """Reads a DiskObject the way icon.library does; fails on any inconsistency."""
    def u16(at): return struct.unpack_from(">H", data, at)[0]
    def u32(at): return struct.unpack_from(">I", data, at)[0]

    def string(at):
        size = u32(at)
        raw = data[at + 4:at + 4 + size]
        if size == 0 or len(raw) != size or raw[-1] != 0:
            raise ValueError(f"bad string at {at}")
        return raw[:-1].decode("latin-1"), at + 4 + size

    if u16(0) != 0xE310 or u16(2) != 1:
        raise ValueError("not a DiskObject")
    icon = {
        "width": u16(12), "height": u16(14), "flags": u16(16), "revision": u32(44) & 0xFF,
        "type": data[48], "current": (u32(58), u32(62)), "stack": u32(74),
    }
    has_render, has_select = u32(22), u32(26)
    has_tool, has_types, has_drawer, has_window = u32(50), u32(54), u32(66), u32(70)
    at = 78
    if has_drawer:
        icon["window"] = struct.unpack_from(">hhhh", data, at)
        at += 56
    images = []
    for present in (has_render, has_select):
        if not present:
            continue
        width, height, depth = struct.unpack_from(">hhh", data, at + 4)
        pick = data[at + 14]
        planes = bin(pick & ((1 << depth) - 1)).count("1")
        size = (width + 15) // 16 * 2 * height * planes
        raw = data[at + 20:at + 20 + size]
        if len(raw) != size:
            raise ValueError("image data truncated")
        rows = [[0] * width for _ in range(height)]
        words = (width + 15) // 16
        for plane in range(planes):
            for y in range(height):
                for x in range(width):
                    offset = ((plane * height + y) * words + x // 16) * 2
                    if u16(at + 20 + offset) & (0x8000 >> (x % 16)):
                        rows[y][x] |= 1 << plane
        images.append({"width": width, "height": height, "depth": depth, "pixels": rows})
        at += 20 + size
    icon["images"] = images
    if has_tool:
        icon["default_tool"], at = string(at)
    icon["tool_types"] = []
    if has_types:
        count = u32(at) // 4 - 1
        at += 4
        for _ in range(count):
            entry, at = string(at)
            icon["tool_types"].append(entry)
    if has_window:
        _, at = string(at)
    if has_drawer and icon["revision"] >= 1:
        icon["drawer_flags"], icon["view_modes"] = struct.unpack_from(">IH", data, at)
        at += 6
    if at != len(data):
        raise ValueError(f"{len(data) - at} bytes left over")
    return icon


def icons():
    """File name (relative to the ZIP root) and contents of each icon."""
    return {
        "ARL-Probe.info": disk_object(WBDRAWER, drawer_pixels(), drawer=(60, 40, 340, 140)),
        "ARL-Probe/Probe.info": disk_object(
            WBPROJECT, probe_pixels(), default_tool="C:IconX", stack=16384,
            tool_types=("WINDOW=CON:20/30/620/220/ARL-Probe/AUTO/WAIT/CLOSE", "STACK=16384")),
    }


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    for name, data in icons().items():
        path = os.path.join(sys.argv[1], name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(data)
        with open(path, "rb") as f:
            icon = parse(f.read())
        print(f"{name}: type {icon['type']}, {icon['width']}x{icon['height']}, "
              f"tool {icon.get('default_tool')}, tool types {icon['tool_types']}")
        for row in icon["images"][0]["pixels"]:
            print("  " + "".join(".#o+"[c] for c in row))


if __name__ == "__main__":
    main()
