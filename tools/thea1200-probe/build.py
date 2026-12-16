#!/usr/bin/env python3
"""Builds arl-thea1200-probe.zip (ARL-Probe/ and its drawer icon at the root) and
Host-Tools-2.10-source.tar.gz, which goes next to it in the release (GPL source offer).

Usage: build.py [--cache DIR] [--out DIR] [--lha PROGRAM]
Needs an LHA extractor (lhasa or LHa for UNIX) for the Host-Tools archive.
"""
import argparse
import hashlib
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import urllib.request
import zipfile

import make_icons

HERE = os.path.dirname(os.path.abspath(__file__))
HOST_TOOLS = {
    "Host-Tools-2.10.lha": (
        "https://github.com/BlitterStudio/host-tools/releases/download/v2.10/Host-Tools-2.10.lha",
        "42ab3b145e8ac0d2c8c4cf694709cf9c1ddb614c7d8c01fb354435cc8f54e9ea"),
    # GitHub's archive of the v2.10 tag; GitHub publishes no checksum, this one was recorded on 2026-12-16.
    "Host-Tools-2.10-source.tar.gz": (
        "https://github.com/BlitterStudio/host-tools/archive/refs/tags/v2.10.tar.gz",
        "096f568e79465960f186626e8c7a294a58f7e92223c2f2a0c02b17d8a5d0ce87"),
}
TOOLS = ("host-run", "host-config", "host-path", "host-info")
RELEASE = "https://github.com/benb-creator/AmigaRocketLauncher/releases/tag/thea1200-probe-1"
SOURCE_NOTE = f"""Host-Tools 2.10, Copyright (C) 2020-2026 Dimitris Panokostas.
Licensed under the GNU General Public License version 3 or later; see LICENSE.

The programs in C/ ({", ".join(TOOLS)}) are unchanged copies from
Host-Tools-2.10.lha (SHA-256 {HOST_TOOLS["Host-Tools-2.10.lha"][1]}),
https://github.com/BlitterStudio/host-tools/releases/tag/v2.10

Corresponding source code:
- https://github.com/BlitterStudio/host-tools/tree/v2.10
- Host-Tools-2.10-source.tar.gz, attached to the release this probe comes from:
  {RELEASE}
"""


def fetch(cache, name):
    url, sha256 = HOST_TOOLS[name]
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


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cache", default=os.path.join(HERE, "build", "cache"))
    parser.add_argument("--out", default=os.path.join(HERE, "build"))
    parser.add_argument("--lha", default=os.environ.get("LHA", "lha"))
    args = parser.parse_args()

    archive = fetch(args.cache, "Host-Tools-2.10.lha")
    source = fetch(args.cache, "Host-Tools-2.10-source.tar.gz")
    stage = os.path.join(args.out, "stage")
    shutil.rmtree(stage, ignore_errors=True)
    probe = os.path.join(stage, "ARL-Probe")
    os.makedirs(os.path.join(probe, "Host-Tools", "C"))
    with tempfile.TemporaryDirectory() as unpacked:
        subprocess.run([args.lha, f"xqw={unpacked}", archive], check=True)
        root = os.path.join(unpacked, "Host-Tools")
        for tool in TOOLS:
            shutil.copy(os.path.join(root, "C", tool), os.path.join(probe, "Host-Tools", "C", tool))
        for name in ("LICENSE", "README"):
            shutil.copy(os.path.join(root, name), os.path.join(probe, "Host-Tools", name))
    with open(os.path.join(probe, "Host-Tools", "SOURCE.txt"), "w", newline="\n") as f:
        f.write(SOURCE_NOTE)
    for name in ("Probe", "probe.sh", "exec-test.sh", "ARL-Probe.id"):
        with open(os.path.join(HERE, "ARL-Probe", name), "rb") as f:
            data = f.read().replace(b"\r\n", b"\n")
        with open(os.path.join(probe, name), "wb") as f:
            f.write(data)
    for name, data in make_icons.icons().items():
        make_icons.parse(data)
        with open(os.path.join(stage, name), "wb") as f:
            f.write(data)

    target = os.path.join(args.out, "arl-thea1200-probe.zip")
    executable = set(TOOLS) | {"probe.sh", "exec-test.sh"}
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as zf:
        for top, dirs, files in os.walk(stage):
            dirs.sort()
            for name in sorted(dirs) + sorted(files):
                path = os.path.join(top, name)
                arcname = os.path.relpath(path, stage).replace(os.sep, "/")
                is_dir = os.path.isdir(path)
                info = zipfile.ZipInfo(arcname + ("/" if is_dir else ""), (2026, 12, 16, 12, 0, 0))
                mode = 0o755 if is_dir or name in executable else 0o644
                info.external_attr = ((stat.S_IFDIR if is_dir else stat.S_IFREG) | mode) << 16
                info.compress_type = zipfile.ZIP_DEFLATED
                if is_dir:
                    info.external_attr |= 0x10
                    zf.writestr(info, b"")
                else:
                    with open(path, "rb") as f:
                        zf.writestr(info, f.read())
    shutil.copy(source, os.path.join(args.out, os.path.basename(source)))
    print(target)
    print(os.path.join(args.out, os.path.basename(source)))


if __name__ == "__main__":
    main()
