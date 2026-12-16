#!/usr/bin/env python3
"""Builds build/arl-thea1200-probe.zip (probe and ARL-Probe/ at the root) and copies
Host-Tools-2.10-source.tar.gz next to it for the release (GPL source offer).

Usage: build.py [--cache DIR] [--lha PROGRAM]   (needs lhasa or LHa for UNIX)
"""
import argparse
import hashlib
import os
import shutil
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
    # GitHub's archive of the v2.10 tag; GitHub publishes no checksum, this one was recorded on 2026-12-16.
    "Host-Tools-2.10-source.tar.gz": (
        "https://github.com/BlitterStudio/host-tools/archive/refs/tags/v2.10.tar.gz",
        "096f568e79465960f186626e8c7a294a58f7e92223c2f2a0c02b17d8a5d0ce87"),
}
TOOLS = ("host-config", "host-run")
SOURCE_TXT = f"""host-config and host-run are unchanged copies from Host-Tools 2.10,
Copyright (C) 2020-2026 Dimitris Panokostas, licensed under the GNU General
Public License version 3 or later (see GPL-3.0.txt).

Taken from Host-Tools-2.10.lha (SHA-256 {DOWNLOADS["Host-Tools-2.10.lha"][1]}),
https://github.com/BlitterStudio/host-tools/releases/tag/v2.10

Corresponding source code:
- https://github.com/BlitterStudio/host-tools/tree/v2.10
- Host-Tools-2.10-source.tar.gz in the release this probe comes from:
  https://github.com/benb-creator/AmigaRocketLauncher/releases/tag/thea1200-probe-1
"""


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
        "probe": (read(os.path.join(HERE, "probe")), False),
        "ARL-Probe/arl-probe.sh": (read(os.path.join(HERE, "ARL-Probe", "arl-probe.sh")), True),
        "ARL-Probe/SOURCE.txt": (SOURCE_TXT.encode("ascii"), False),
    }
    with tempfile.TemporaryDirectory() as unpacked:
        subprocess.run([args.lha, f"xqw={unpacked}", archive], check=True)
        for tool in TOOLS:
            files[f"ARL-Probe/{tool}"] = (read(os.path.join(unpacked, "Host-Tools", "C", tool)), True)
        files["ARL-Probe/GPL-3.0.txt"] = (read(os.path.join(unpacked, "Host-Tools", "LICENSE")), False)

    os.makedirs(OUT, exist_ok=True)
    target = os.path.join(OUT, "arl-thea1200-probe.zip")
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as zf:
        folder = zipfile.ZipInfo("ARL-Probe/", (2026, 12, 16, 12, 0, 0))
        folder.external_attr = 0o40755 << 16 | 0x10
        zf.writestr(folder, b"")
        for name in sorted(files):
            data, executable = files[name]
            info = zipfile.ZipInfo(name, (2026, 12, 16, 12, 0, 0))
            info.external_attr = (0o100755 if executable else 0o100644) << 16
            zf.writestr(info, data, zipfile.ZIP_DEFLATED)
    shutil.copy(source, OUT)
    print(target)
    print(os.path.join(OUT, os.path.basename(source)))


if __name__ == "__main__":
    main()
