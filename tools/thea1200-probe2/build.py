#!/usr/bin/env python3
"""Builds build/arl-thea1200-probe2.zip (probe2 and ARL-Probe2/ at the root) and copies
Host-Tools-2.10-source.tar.gz next to it (GPL source offer for host-disk).

ARL-Probe2/ holds:
  arl-test.adf  a bootable floppy image (OFS, volume "ARL-Test") whose S/Startup-Sequence
                writes boot.txt into DH2:ARL-Probe2/ and shows two lines of text
  arl-reboot    44 bytes: an AmigaOS executable that calls exec's ColdReboot()
  host-disk     unchanged from Host-Tools 2.10, with GPL-3.0.txt and SOURCE.txt

Usage: build.py [--cache DIR] [--lha PROGRAM]   (needs lhasa or LHa for UNIX)
"""
import argparse
import hashlib
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import urllib.request
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "build")
DOWNLOADS = {
    "Host-Tools-2.10.lha": (
        "https://github.com/BlitterStudio/host-tools/releases/download/v2.10/Host-Tools-2.10.lha",
        "42ab3b145e8ac0d2c8c4cf694709cf9c1ddb614c7d8c01fb354435cc8f54e9ea"),
    # GitHub's archive of the v2.10 tag; recorded on 2026-12-16 (see ../thea1200-probe/build.py).
    "Host-Tools-2.10-source.tar.gz": (
        "https://github.com/BlitterStudio/host-tools/archive/refs/tags/v2.10.tar.gz",
        "096f568e79465960f186626e8c7a294a58f7e92223c2f2a0c02b17d8a5d0ce87"),
}
SOURCE_TXT = f"""host-disk is an unchanged copy from Host-Tools 2.10,
Copyright (C) 2020-2026 Dimitris Panokostas, licensed under the GNU General
Public License version 3 or later (see GPL-3.0.txt).

Taken from Host-Tools-2.10.lha (SHA-256 {DOWNLOADS["Host-Tools-2.10.lha"][1]}),
https://github.com/BlitterStudio/host-tools/releases/tag/v2.10

Corresponding source code:
- https://github.com/BlitterStudio/host-tools/tree/v2.10
- Host-Tools-2.10-source.tar.gz in the release this probe comes from.
"""

# The test disk's S/Startup-Sequence. Echo is built into the Kickstart 3.1 shell, so the
# disk needs no commands of its own.
STARTUP = (
    "; ARL test disk: this runs only when the Amiga starts from this disk in DF0:\n"
    "Echo >>DH2:ARL-Probe2/boot.txt \"The test disk started from DF0:.\"\n"
    "Echo \"ARL test: the test disk has started from DF0:.\"\n"
    "Echo \"Now hold HOME for two seconds and choose Start Workbench.\"\n"
)

# Boot code at bootblock offset 12: FindResident("dos.library") and return its init in A0.
BOOT_CODE = bytes.fromhex(
    "43FA0018"  # lea     dosname(pc),a1
    "4EAEFFA0"  # jsr     -96(a6)          FindResident
    "4A80"      # tst.l   d0
    "670A"      # beq.s   fail
    "2040"      # movea.l d0,a0
    "20680016"  # movea.l 22(a0),a0        rt_Init
    "7000"      # moveq   #0,d0
    "4E75"      # rts
    "70FF"      # fail: moveq #-1,d0
    "4E75"      # rts
) + b"dos.library\0"

# arl-reboot: movea.l 4.w,a6 ; jmp -726(a6) (ColdReboot, exec V36+)
REBOOT_CODE = bytes.fromhex("2C7800044EEEFD2A")

BLOCK, BLOCKS, ROOT, BITMAP = 512, 1760, 880, 881


def put32(buf, offset, value):
    struct.pack_into(">I", buf, offset, value & 0xFFFFFFFF)


def set_checksum(block, offset):
    """Header, data and bitmap blocks: the longs of the block sum to 0."""
    put32(block, offset, 0)
    put32(block, offset, -sum(struct.unpack(">128I", block)))


def name_hash(name):
    value = len(name)
    for c in name.upper().encode("latin-1"):
        value = (value * 13 + c) & 0x7FF
    return value % 72


def set_name(block, name):
    raw = name.encode("latin-1")
    block[0x1B0] = len(raw)
    block[0x1B1:0x1B1 + len(raw)] = raw


def adf(volume, directory, file_name, data):
    """A bootable OFS floppy with one file in one directory of the root."""
    image = bytearray(BLOCK * BLOCKS)
    blocks = {}  # block number: content
    root, folder, header = bytearray(BLOCK), bytearray(BLOCK), bytearray(BLOCK)
    chunks = [data[i:i + 488] for i in range(0, len(data), 488)]
    assert 0 < len(chunks) <= 72
    data_blocks = list(range(884, 884 + len(chunks)))

    put32(root, 0x000, 2)            # T_HEADER
    put32(root, 0x00C, 72)           # hash table size
    put32(root, 0x138, 0xFFFFFFFF)   # bitmap valid
    put32(root, 0x13C, BITMAP)
    set_name(root, volume)
    put32(root, 0x1FC, 1)            # ST_ROOT
    put32(root, 0x18 + 4 * name_hash(directory), 882)

    put32(folder, 0x000, 2)
    put32(folder, 0x004, 882)
    set_name(folder, directory)
    put32(folder, 0x1F4, ROOT)
    put32(folder, 0x1FC, 2)          # ST_USERDIR
    put32(folder, 0x18 + 4 * name_hash(file_name), 883)

    put32(header, 0x000, 2)
    put32(header, 0x004, 883)
    put32(header, 0x008, len(chunks))
    put32(header, 0x010, data_blocks[0])
    for i, number in enumerate(data_blocks):
        put32(header, 0x18 + 4 * (71 - i), number)
    put32(header, 0x144, len(data))
    set_name(header, file_name)
    put32(header, 0x1F4, 882)
    put32(header, 0x1FC, 0xFFFFFFFD)  # ST_FILE

    for i, (number, chunk) in enumerate(zip(data_blocks, chunks)):
        block = bytearray(BLOCK)
        put32(block, 0x00, 8)        # T_DATA
        put32(block, 0x04, 883)
        put32(block, 0x08, i + 1)
        put32(block, 0x0C, len(chunk))
        put32(block, 0x10, data_blocks[i + 1] if i + 1 < len(chunks) else 0)
        block[0x18:0x18 + len(chunk)] = chunk
        set_checksum(block, 0x14)
        blocks[number] = block
    for number, block in ((ROOT, root), (882, folder), (883, header)):
        set_checksum(block, 0x14)
        blocks[number] = block

    bitmap = bytearray(BLOCK)
    for number in range(2, BLOCKS):
        if number not in blocks and number != BITMAP:
            i = number - 2
            offset = 4 + 4 * (i // 32)
            put32(bitmap, offset, struct.unpack_from(">I", bitmap, offset)[0] | 1 << (i % 32))
    set_checksum(bitmap, 0)
    blocks[BITMAP] = bitmap

    for number, block in blocks.items():
        image[number * BLOCK:(number + 1) * BLOCK] = block
    image[0:4] = b"DOS\0"
    put32(image, 8, ROOT)
    image[12:12 + len(BOOT_CODE)] = BOOT_CODE
    total = 0  # bootblock checksum: sum with end-around carry, inverted
    for (value,) in struct.iter_unpack(">I", bytes(image[:1024])):
        total += value
        if total > 0xFFFFFFFF:
            total = (total & 0xFFFFFFFF) + 1
    put32(image, 4, ~total)
    return bytes(image)


def reboot_program():
    """HUNK_HEADER, one HUNK_CODE with the two instructions, HUNK_END."""
    size = len(REBOOT_CODE) // 4
    return struct.pack(">8I", 0x3F3, 0, 1, 0, 0, size, 0x3E9, size) + REBOOT_CODE + \
        struct.pack(">I", 0x3F2)


def fetch(cache, name):
    url, sha256 = DOWNLOADS[name]
    path = os.path.join(cache, name)
    if not os.path.exists(path):
        os.makedirs(cache, exist_ok=True)
        with urllib.request.urlopen(url, timeout=60) as response, open(path + ".part", "wb") as f:
            shutil.copyfileobj(response, f)
        os.replace(path + ".part", path)
    with open(path, "rb") as f:
        digest = hashlib.sha256(f.read()).hexdigest()
    if digest != sha256:
        sys.exit(f"{path}: SHA-256 {digest} does not match {sha256}")
    return path


def read(path):
    with open(path, "rb") as f:
        return f.read()


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cache", default=os.path.join(OUT, "cache"))
    parser.add_argument("--lha", default=os.environ.get("LHA", "lha"))
    args = parser.parse_args()

    archive = fetch(args.cache, "Host-Tools-2.10.lha")
    source = fetch(args.cache, "Host-Tools-2.10-source.tar.gz")
    files = {  # path in the ZIP: (contents, executable)
        "probe2": (read(os.path.join(HERE, "probe2")), False),
        "ARL-Probe2/arl-test.adf": (adf("ARL-Test", "S", "Startup-Sequence",
                                        STARTUP.encode("latin-1")), False),
        "ARL-Probe2/arl-reboot": (reboot_program(), True),
        "ARL-Probe2/SOURCE.txt": (SOURCE_TXT.encode("ascii"), False),
    }
    with tempfile.TemporaryDirectory() as unpacked:
        subprocess.run([args.lha, f"xqw={unpacked}", archive], check=True)
        files["ARL-Probe2/host-disk"] = (read(os.path.join(unpacked, "Host-Tools", "C", "host-disk")), True)
        files["ARL-Probe2/GPL-3.0.txt"] = (read(os.path.join(unpacked, "Host-Tools", "LICENSE")), False)

    os.makedirs(OUT, exist_ok=True)
    target = os.path.join(OUT, "arl-thea1200-probe2.zip")
    stamp = (2026, 12, 16, 12, 0, 0)
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as zf:
        folder = zipfile.ZipInfo("ARL-Probe2/", stamp)
        folder.external_attr = 0o40755 << 16 | 0x10
        zf.writestr(folder, b"")
        for name in sorted(files):
            data, executable = files[name]
            info = zipfile.ZipInfo(name, stamp)
            info.external_attr = (0o100755 if executable else 0o100644) << 16
            zf.writestr(info, data, zipfile.ZIP_DEFLATED)
    shutil.copy(source, OUT)
    print(target)
    print(os.path.join(OUT, os.path.basename(source)))


if __name__ == "__main__":
    main()
