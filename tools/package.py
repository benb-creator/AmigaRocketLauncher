#!/usr/bin/env python3
"""Builds the packages of Amiga Rocket Launcher: the install tree of docs/design/architecture.md 7.4 with
Amiberry, the data snapshots and the licence files, as one of

  deb  --arch arm64|amd64 --dist bookworm|trixie
                              Raspberry Pi OS and Debian: .deb to /opt/amiga-rocket-launcher
  tar  --arch x86_64|aarch64  other Linux: .tar.gz, and the same as a portable folder
  pacman --arch x86_64|aarch64
                              Arch Linux and Manjaro: .pkg.tar.zst to /opt/amiga-rocket-launcher (makepkg)
  zip                         Windows x64: .zip, and the same as a portable folder
  mac                         macOS arm64: Amiga Rocket Launcher.app in a .dmg

and further

  sources                     the source archives of the GPL programs in the packages, for a release
  third-party --target T      THIRD-PARTY.txt of the crates linked for a Rust target, to check licences

Each package holds the THEA1200 front end, built before by make -C amiga dist (--amiga).
Layouts and requirements: packaging/README.md. Standard library only (Python 3.10 or later); every
download is checked against its SHA-256 in packaging/packages.json.
"""

import argparse
import hashlib
import json
import os
import platform
import shutil
import struct
import subprocess
import sys
import tarfile
import urllib.request
import zipfile
from pathlib import Path

REPOSITORY = Path(__file__).resolve().parent.parent
PACKAGING = REPOSITORY / "packaging"
# The app icon as tools/app_icon.py renders it.
ICONS = PACKAGING / "icons"


def run(command, **options):
    """Runs a program; a failure ends the build."""
    print("+", " ".join(str(part) for part in command), flush=True)
    return subprocess.run([str(part) for part in command], check=True, **options)


def fresh(folder: Path) -> Path:
    """The folder, emptied."""
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    return folder


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as file:
        for block in iter(lambda: file.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def download(pin: dict, folder: Path) -> Path:
    """The pinned file (`url`, `sha256`, optional `name`) in the folder; fetched unless a checked copy is there."""
    path = folder / pin.get("name", pin["url"].rsplit("/", 1)[1])
    if path.is_file() and sha256(path) == pin["sha256"]:
        return path
    folder.mkdir(parents=True, exist_ok=True)
    part = path.with_name(path.name + ".part")
    print(f"downloading {pin['url']}", flush=True)
    request = urllib.request.Request(pin["url"], headers={"User-Agent": "arl-packaging"})
    with urllib.request.urlopen(request, timeout=120) as answer, open(part, "wb") as file:
        shutil.copyfileobj(answer, file)
    found = sha256(part)
    if found != pin["sha256"]:
        part.unlink()
        sys.exit(f"{pin['url']}: SHA-256 is {found}, expected {pin['sha256']}")
    part.replace(path)
    return path


class Cargo:
    """The repository's Cargo workspace: version and build folder of the program, and building it."""

    def __init__(self):
        metadata = json.loads(self.output(["metadata", "--format-version", "1", "--no-deps", "--locked"]))
        self.version = next(package["version"] for package in metadata["packages"] if package["name"] == "arl-app")
        self.target_folder = Path(metadata["target_directory"])

    @staticmethod
    def features(target: str) -> list:
        """How the program gets SDL3 (crates/arl-display-sdl3/src/lib.rs). Linux: built from source and linked
        statically, with the back ends whose headers the build host has. Windows and macOS: SDL's own release build
        (`SdlRelease`), shipped beside the program."""
        if "windows" in target:
            return []
        if "apple" in target:
            return ["--features", "arl-display-sdl3/framework"]
        return ["--features", "arl-display-sdl3/static"]

    def output(self, arguments) -> str:
        return run(["cargo", *arguments], cwd=REPOSITORY, capture_output=True, text=True).stdout

    def build(self, target: str, environment: dict) -> Path:
        run(["cargo", "build", "--release", "--locked", "-p", "arl-app", "--target", target, *Cargo.features(target)],
            cwd=REPOSITORY, env={**os.environ, **environment})
        return self.target_folder / target / "release" / ("arl.exe" if "windows" in target else "arl")


class ThirdParty:
    """The crates compiled into `arl` for a Rust target, with the licence texts their packages carry."""

    # Licences of architecture.md 7.5, then permissive ones accepted with the packaging (packaging/README.md).
    # Of "A OR B" the first in this order is used. Any other licence ends the build: it needs a decision.
    ACCEPTED = ["MIT", "Apache-2.0", "Zlib", "BSD-3-Clause", "BSD-2-Clause", "ISC",
                "MIT-0", "0BSD", "Unlicense", "CC0-1.0", "CDLA-Permissive-2.0", "bzip2-1.0.6"]
    # Licence files named after their licence ("LICENSE-MIT", "LICENSES/Apache-2.0.txt", "UNLICENSE"); of
    # these a crate keeps only the files of the licences used.
    NAMED = {"MIT": "MIT", "MIT0": "MIT-0", "APACHE": "Apache-2.0", "APACHE20": "Apache-2.0", "ZLIB": "Zlib",
             "BSD": "BSD", "0BSD": "0BSD", "ISC": "ISC", "CC0": "CC0-1.0", "CC010": "CC0-1.0",
             "UNLICENSE": "Unlicense"}
    MIT = (
        'Permission is hereby granted, free of charge, to any person obtaining a copy of this software and\n'
        'associated documentation files (the "Software"), to deal in the Software without restriction,\n'
        'including without limitation the rights to use, copy, modify, merge, publish, distribute,\n'
        'sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is\n'
        'furnished to do so, subject to the following conditions:\n\n'
        'The above copyright notice and this permission notice shall be included in all copies or\n'
        'substantial portions of the Software.\n\n'
        'THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT\n'
        'NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND\n'
        'NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,\n'
        'DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT\n'
        'OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.')

    def __init__(self, cargo: Cargo, target: str):
        def tree(edges: str) -> set:
            lines = cargo.output(["tree", "--locked", "-p", "arl-app", "--target", target, *Cargo.features(target),
                                  "-e", edges, "--prefix", "none", "--format", "{p}"]).splitlines()
            return {tuple(line.split()[:2]) for line in lines if line.strip() and not line.startswith("[")}

        # Build dependencies named "*-src" hold C sources compiled into the program: SDL in sdl3-src.
        linked = tree("normal,no-proc-macro") | {
            crate for crate in tree("normal,build,no-proc-macro") if crate[0].endswith("-src")}
        metadata = json.loads(cargo.output(["metadata", "--format-version", "1", "--locked",
                                            "--filter-platform", target, *Cargo.features(target)]))
        self.crates = sorted(
            (package for package in metadata["packages"]
             if package["source"] and (package["name"], "v" + package["version"]) in linked),
            key=lambda package: (package["name"], package["version"]))

    def folder(self, name: str) -> Path:
        """Where the crate's package is unpacked."""
        return next(Path(crate["manifest_path"]).parent for crate in self.crates if crate["name"] == name)

    def version(self, name: str) -> str:
        return next(crate["version"] for crate in self.crates if crate["name"] == name)

    def licences(self, crate: dict) -> list:
        """The licences used of the crate's SPDX expression: the first accepted alternative of an OR."""
        expression = crate["license"] or ""
        alternatives = [[part.strip() for part in alternative.split(" AND ")]
                        for alternative in expression.replace("/", " OR ").split(" OR ")]
        accepted = [parts for parts in alternatives if all(part in ThirdParty.ACCEPTED for part in parts)]
        if "(" in expression or not accepted:
            sys.exit(f"{crate['name']} {crate['version']}: licence '{expression}' needs a decision "
                     "(docs/design/architecture.md 7.5)")
        return min(accepted, key=lambda parts: max(ThirdParty.ACCEPTED.index(part) for part in parts))

    @staticmethod
    def named(file: Path):
        """The licence a file is named after, or None for LICENSE, COPYING, NOTICE and the like."""
        stem = file.name.upper().removesuffix(".MD").removesuffix(".TXT")
        stem = stem.translate({ord(character): None for character in "-_. "})
        return ThirdParty.NAMED.get(stem.removeprefix("LICENSE").removeprefix("LICENCE"))

    def texts(self, crate: dict, licences: list) -> list:
        """The licence and notice files of the crate's package, without those of licences not used."""
        folder = Path(crate["manifest_path"]).parent
        used = {"BSD" if licence.startswith("BSD-") else licence for licence in licences}

        def unused(file: Path) -> bool:
            return ThirdParty.named(file) not in (None, *used)

        files = []
        for entry in sorted(folder.iterdir()):
            if not entry.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE")):
                continue
            if entry.is_dir():
                # Files deeper down are the licences of code the crate took in: all of them stay.
                files += [file for file in sorted(entry.rglob("*"))
                          if file.is_file() and not (file.parent == entry and unused(file))]
            elif not unused(entry):
                files.append(entry)
        texts = [file.read_text(encoding="utf-8", errors="replace").strip() for file in files]
        if texts:
            return texts
        note = (f"The crate's package has no licence file. Its manifest names the licence "
                f"{crate['license']}, the authors {', '.join(crate['authors']) or 'not given'} and the "
                f"repository {crate['repository'] or 'not given'}.")
        return [note + ("\n\nThe text of the MIT licence:\n\n" + ThirdParty.MIT if licences == ["MIT"] else "")]

    def text(self, title: str, components: list) -> str:
        """THIRD-PARTY.txt: the other parts of the package (name, place, licence, files), then the crates."""
        rule = "=" * 100
        lines = [f"{title}: third-party software", "",
                 "Amiga Rocket Launcher itself is licensed under the EUPL 1.2 (LICENSE.txt). The package holds",
                 "further parts, each under its own licence; the files named are in this folder (licences/).", ""]
        width = [max((len(component[column]) for component in components), default=0) for column in range(3)]
        lines += ["  " + "  ".join(component[column].ljust(width[column]) for column in range(3)) + "  " + component[3]
                  for component in components]
        lines += ["", f"Rust crates compiled into the program ({len(self.crates)}), with the licence used:", ""]
        groups = {}
        for crate in self.crates:
            label = f"{crate['name']} {crate['version']}"
            licences = self.licences(crate)
            lines.append(f"  {label:<44}  {' AND '.join(licences):<20}  {crate['repository'] or ''}".rstrip())
            for text in self.texts(crate, licences):
                groups.setdefault(text, []).append(label)
        lines += ["", "The licence texts of these crates, as their packages carry them:"]
        for text, labels in groups.items():
            lines += ["", rule, ", ".join(labels), rule, "", text]
        return "\n".join(lines) + "\n"


class SdlRelease:
    """SDL's own release build (packages.json `sdl3`) of the version sdl3-sys is made for, for the packages that ship
    SDL beside the program instead of compiling it in."""

    def __init__(self, package: "Package", kind: str):
        pin = package.pins["sdl3"]
        made_for = package.cargo.output(["pkgid", "--locked", "sdl3-sys"]).strip().rsplit("+SDL-", 1)[-1]
        if pin["version"] != made_for:
            sys.exit(f"packaging/packages.json has SDL {pin['version']}, sdl3-sys is made for SDL {made_for}")
        self.version = pin["version"]
        self.archive = download(pin[kind], package.downloads)
        self.folder = fresh(package.work / f"sdl3-{kind}")


class Package:
    """One kind of package: builds the program, stages the install tree of architecture.md 7.4 below
    `stage` (`root` is the install root, `program` the place of `arl`) and archives it."""

    target = ""
    environment = {}
    # SDL's version, licence file and place in the package when it ships beside the program; else it is compiled in.
    sdl = None

    def __init__(self, arguments, pins: dict, cargo: Cargo, name: str):
        self.arguments = arguments
        self.pins = pins
        self.cargo = cargo
        self.work = arguments.work
        self.downloads = self.work / "downloads"
        self.out = arguments.out
        self.stage = self.work / "stage" / name

    @staticmethod
    def of(arguments, pins: dict, cargo: Cargo) -> "Package":
        kinds = {"deb": (DebPackage, ["arm64", "amd64"]), "tar": (TarPackage, ["x86_64", "aarch64"]),
                 "pacman": (PacmanPackage, ["x86_64", "aarch64"]), "zip": (ZipPackage, ["x64"]),
                 "mac": (MacPackage, ["arm64"])}
        kind, architectures = kinds[arguments.kind]
        arch = arguments.arch or architectures[0]
        if arch not in architectures:
            sys.exit(f"{arguments.kind}: --arch is one of {', '.join(architectures)}")
        return kind(arguments, pins, cargo, arch)

    def build(self) -> list:
        built = self.arguments.program or self.cargo.build(self.target, self.environment)
        fresh(self.stage)
        self.program.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(built, self.program)
        self.program.chmod(0o755)
        self.add_sdl()
        self.add_data(self.root / "data")
        self.add_front_end(self.root / "amiga" / "thea1200" / "ARL")
        description = self.add_emulator(self.root / "emulator")
        self.add_licences(self.root / "licences", description)
        self.out.mkdir(parents=True, exist_ok=True)
        return self.archive()

    def add_sdl(self):
        """Puts SDL's library beside the program, where it is not compiled in."""

    def add_data(self, data: Path):
        """`assets/` of the repository, with the data snapshots in `db/`."""
        shutil.copytree(REPOSITORY / "assets", data, ignore=shutil.ignore_patterns(".gitkeep"))
        # The program takes the newer of a snapshot and its own refreshed copy by modification time, and a checkout
        # sets the time of the checkout: the snapshots get the time of their last commit.
        for snapshot in ("amigavision-titles.csv", "wikidata-amiga.json", "wikipedia-amiga.json.gz"):
            committed = subprocess.run(["git", "log", "-1", "--format=%ct", "--", f"assets/db/{snapshot}"],
                                       cwd=REPOSITORY, capture_output=True, text=True).stdout.strip()
            if committed.isdigit():
                os.utime(data / "db" / snapshot, (int(committed), int(committed)))
            else:
                print(f"warning: assets/db/{snapshot}: no commit time; it keeps the time of the checkout", flush=True)

    def add_front_end(self, folder: Path):
        """The THEA1200 front end as `make -C amiga dist` builds it (`--amiga`), which ARL copies to sticks
        (crates/arl-core/src/stick_prep/arl_target.rs)."""
        built = self.arguments.amiga
        if not (built / "arl").is_file():
            sys.exit(f"{built}: no THEA1200 front end; build it with tools/amiga-toolchain.sh and make -C amiga dist, "
                     "or name its folder with --amiga")
        folder.mkdir(parents=True)
        for file in sorted(built.iterdir()):
            # An AmigaOS program and AmigaDOS scripts: nothing here runs on the package's system.
            shutil.copyfile(file, folder / file.name)
            (folder / file.name).chmod(0o644)

    def add_emulator(self, emulator: Path) -> str:
        """Puts Amiberry's release files into the folder; says which files, for SOURCE.txt."""
        raise NotImplementedError

    def add_licences(self, licences: Path, emulator: str):
        licences.mkdir()
        data = self.root / "data"
        amiberry = self.pins["amiberry"]
        tools = self.pins["host-tools"]
        third_party = ThirdParty(self.cargo, self.target)
        sdl_version, sdl_licence, sdl_place = self.sdl or (
            third_party.version("sdl3-src"), third_party.folder("sdl3-src") / "SDL" / "LICENSE.txt",
            "compiled into the program")
        shutil.copy2(REPOSITORY / "LICENSE", licences / "LICENSE.txt")
        for note in sorted((PACKAGING / "licences").iterdir()):
            shutil.copy2(note, licences / note.name)
        shutil.copy2(sdl_licence, licences / "Zlib-SDL.txt")
        shutil.copy2(data / "ui" / "gamecontrollerdb-Zlib.txt", licences / "Zlib-gamecontrollerdb.txt")
        shutil.copy2(data / "db" / "amigavision-MIT.txt", licences / "MIT-AmigaVision.txt")
        shutil.copy2(data / "db" / "wikidata-CC0.txt", licences / "CC0-Wikidata.txt")
        shutil.copy2(data / "db" / "wikipedia-CC-BY-SA-4.0.txt", licences / "CC-BY-SA-4.0-Wikipedia.txt")
        fonts = [font.name.removesuffix("-OFL.txt") for font in sorted((data / "fonts").glob("*-OFL.txt"))]
        for font in fonts:
            shutil.copy2(data / "fonts" / f"{font}-OFL.txt", licences / f"OFL-1.1-{font}.txt")
        # host-quit is small: its source ships beside it, as GPL-3 section 6 a) has it.
        tools_source = shutil.copy2(download(tools["source-archive"], self.downloads), licences)

        source = [
            "Source code of the GPL programs in this package", "",
            f"Amiberry {amiberry['version']}, in emulator/, under the GNU General Public License version 3",
            "(GPL-3.0.txt). The folder holds, unchanged, " + emulator + " of the official release",
            f"  {amiberry['release']}",
            f"Its source: {amiberry['source']} (commit {amiberry['commit']})",
            f"  {amiberry['source-archive']['url']}",
            "The source of the libraries its release includes:",
            f"  {amiberry['third-party-sources']['url']}",
            f"Copies of both archives are attached to each release of {self.pins['title']}:",
            f"  {self.pins['releases']}",
            "",
            f"host-quit, in data/amiga/C/, from Host-Tools {tools['version']} by Dimitris Panokostas, unchanged,",
            "under the GNU General Public License version 3 or later (GPL-3.0.txt).",
            f"  {tools['release']}",
            f"Its source is in this folder: {Path(tools_source).name}, from",
            f"  {tools['source']} (commit {tools['commit']})"]
        (licences / "SOURCE.txt").write_text("\n".join(source) + "\n", encoding="utf-8")

        components = [
            (f"Amiberry {amiberry['version']}", "emulator/", "GPL-3.0", "GPL-3.0.txt, SOURCE.txt"),
            (f"host-quit (Host-Tools {tools['version']})", "data/amiga/C/", "GPL-3.0-or-later",
             f"GPL-3.0.txt, SOURCE.txt, {Path(tools_source).name}"),
            (f"SDL {sdl_version}", sdl_place, "Zlib", "Zlib-SDL.txt")]
        components += [(f"Font {font}", "data/fonts/", "OFL-1.1", f"OFL-1.1-{font}.txt") for font in fonts]
        components += [
            ("SDL_GameControllerDB", "data/ui/gamecontrollerdb.txt", "Zlib", "Zlib-gamecontrollerdb.txt"),
            ("AmigaVision titles.csv", "data/db/amigavision-titles.csv", "MIT", "MIT-AmigaVision.txt"),
            ("Wikidata", "data/db/wikidata-amiga.json", "CC0-1.0", "CC0-Wikidata.txt"),
            ("Wikipedia leads", "data/db/wikipedia-amiga.json.gz", "CC-BY-SA-4.0", "CC-BY-SA-4.0-Wikipedia.txt"),
            ("libnix", "amiga/thea1200/ARL/arl", "public domain", "THEA1200.txt"),
            ("libgcc of GCC", "amiga/thea1200/ARL/arl", "GPL-3.0 WITH GCC-exception-3.1", "GPL-3.0.txt, THEA1200.txt"),
            ("WHDLoad's Kickstart emulation (kick13.s, kick31.s)", "amiga/thea1200/ARL/ARLDisk*.slave",
             "public domain", "THEA1200.txt"),
            ("WHDLoad", "not included", "-", "WHDLoad.txt")]
        text = third_party.text(f"{self.pins['title']} {self.cargo.version}", components)
        (licences / "THIRD-PARTY.txt").write_text(text, encoding="utf-8")

    def archive(self) -> list:
        """Writes the package files to `out`; returns them."""
        raise NotImplementedError

    def file_name(self, system: str, portable: bool = False) -> str:
        return f"{self.pins['name']}-{self.cargo.version}-{system}" + ("-portable" if portable else "")


class LinuxPackage(Package):
    """The Linux packages: Amiberry's program below emulator/usr/, started through emulator/amiberry."""

    def add_start_script(self, emulator: Path):
        # A script, not a link: exFAT sticks have no links. Amiberry finds its data (usr/share/amiberry) and
        # libraries relative to its own program file, which `exec` keeps.
        script = emulator / "amiberry"
        script.write_text('#!/bin/sh\n# Starts Amiberry, which lies below this folder as its package has it.\n'
                          'exec "$(dirname "$0")/usr/bin/amiberry" "$@"\n')
        script.chmod(0o755)

    def place(self, places: dict):
        """Copies files to their places below the stage."""
        for source, place in places.items():
            (self.stage / place).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(source, self.stage / place)

    def add_menu_entry(self):
        """For the packages that install the tree to /opt: the link /usr/bin/arl, the desktop entry and the app icon."""
        name = self.pins["name"]
        places = {
            PACKAGING / "linux" / "amiga-rocket-launcher.desktop": f"usr/share/applications/{name}.desktop",
            REPOSITORY / "docs/design/icons/app-icon.svg": f"usr/share/icons/hicolor/scalable/apps/{name}.svg",
        }
        for icon in ICONS.glob("app-icon-*.png"):
            size = icon.stem.rsplit("-", 1)[1]
            places[icon] = f"usr/share/icons/hicolor/{size}x{size}/apps/{name}.png"
        self.place(places)
        (self.stage / "usr/bin").mkdir(parents=True)
        (self.stage / "usr/bin/arl").symlink_to(f"/opt/{name}/arl")


class DebPackage(LinuxPackage):
    """Raspberry Pi OS and Debian of one release (bookworm, trixie): the tree in /opt/amiga-rocket-launcher with the
    files of Amiberry's own Debian package for that release, the link /usr/bin/arl, a desktop entry, the kiosk
    service and its polkit rule (packaging/linux/README.md)."""

    TARGETS = {"arm64": "aarch64-unknown-linux-gnu", "amd64": "x86_64-unknown-linux-gnu"}
    # What the program loads at run time: SDL's sound (ALSA) and KMS/DRM screen drivers, udev for pads. Amiberry's
    # own dependencies are added from its package.
    DEPENDS = "libc6, libgcc-s1, libasound2, libudev1, libdrm2, libgbm1, libegl1, libgles2"
    # The kiosk mounts sticks and shuts down through these.
    RECOMMENDS = "udisks2, polkitd"

    def __init__(self, arguments, pins, cargo, arch):
        self.dist = arguments.dist or "bookworm"
        super().__init__(arguments, pins, cargo, f"deb-{self.dist}-{arch}")
        self.arch = arch
        self.target = DebPackage.TARGETS[arch]
        # Amiberry's package depends on the library versions of one release: one package per release, newer wins.
        self.version = f"{cargo.version}+{self.dist}"
        self.root = self.stage / "opt" / pins["name"]
        self.program = self.root / "arl"
        self.amiberry_depends = ""

    def add_emulator(self, emulator: Path) -> str:
        pin = self.pins["amiberry"].get(f"deb-{self.dist}-{self.arch}")
        if not pin:
            sys.exit(f"packaging/packages.json has no Amiberry package for {self.dist} {self.arch}")
        unpack = fresh(self.work / f"amiberry-deb-{self.dist}-{self.arch}")
        with zipfile.ZipFile(download(pin, self.downloads)) as archive:
            deb = Path(archive.extract(next(name for name in archive.namelist() if name.endswith(".deb")), unpack))
        run(["dpkg-deb", "--extract", deb, emulator])
        self.amiberry_depends = run(["dpkg-deb", "--field", deb, "Depends"], capture_output=True, text=True).stdout.strip()
        self.add_start_script(emulator)
        return f"the files of {deb.name}"

    def archive(self) -> list:
        name = self.pins["name"]
        linux = PACKAGING / "linux"
        self.add_menu_entry()
        self.place({
            linux / "arl-kiosk@.service": "usr/lib/systemd/system/arl-kiosk@.service",
            linux / "50-arl-kiosk.rules": "usr/share/polkit-1/rules.d/50-arl-kiosk.rules",
            linux / "README.md": f"usr/share/doc/{name}/README.kiosk.md",
        })
        (self.stage / f"usr/share/doc/{name}/copyright").write_text(
            (REPOSITORY / "LICENSE").read_text(encoding="utf-8")
            + f"\n\nThe parts of other authors and their licences: /opt/{name}/licences/THIRD-PARTY.txt\n",
            encoding="utf-8")

        files = sorted(path for path in self.stage.rglob("*") if path.is_file() and not path.is_symlink())
        control = fresh(self.stage / "DEBIAN")
        for script in ("postinst", "prerm", "postrm"):
            shutil.copy2(linux / "deb" / script, control / script)
            (control / script).chmod(0o755)
        (control / "md5sums").write_text("".join(
            f"{hashlib.md5(path.read_bytes()).hexdigest()}  {path.relative_to(self.stage).as_posix()}\n"
            for path in files))
        amiberry = self.pins["amiberry"]["version"]
        (control / "control").write_text(
            f"Package: {name}\n"
            f"Version: {self.version}\n"
            f"Architecture: {self.arch}\n"
            f"Maintainer: {self.pins['maintainer']}\n"
            f"Installed-Size: {sum(path.stat().st_size for path in files) // 1024 + 1}\n"
            f"Depends: {DebPackage.DEPENDS}, {self.amiberry_depends}\n"
            f"Recommends: {DebPackage.RECOMMENDS}\n"
            "Section: games\n"
            "Priority: optional\n"
            f"Homepage: {self.pins['homepage']}\n"
            f"Description: {self.pins['summary']}\n"
            " Amiga Rocket Launcher lists the Amiga games on USB sticks and on legal online\n"
            f" sources and starts them in Amiberry {amiberry}, which this package contains.\n"
            " On Raspberry Pi OS Lite it runs as a kiosk on the console:\n"
            f" /usr/share/doc/{name}/README.kiosk.md\n")
        deb = self.out / f"{name}_{self.version}_{self.arch}.deb"
        run(["dpkg-deb", "--root-owner-group", "--build", self.stage, deb])
        return [deb]


class TarPackage(LinuxPackage):
    """Other Linux (glibc 2.35 or later, as Amiberry's AppImage): the tree in a .tar.gz with Amiberry's AppImage
    unpacked, so that it needs no FUSE; also as a portable folder (arl.portable)."""

    def __init__(self, arguments, pins, cargo, arch, kind="tar"):
        super().__init__(arguments, pins, cargo, f"{kind}-{arch}")
        self.arch = arch
        self.target = f"{arch}-unknown-linux-gnu"
        self.root = self.stage / pins["name"]
        self.program = self.root / "arl"

    def add_emulator(self, emulator: Path) -> str:
        pin = self.pins["amiberry"][f"appimage-{self.arch}"]
        if platform.machine() != self.arch:
            sys.exit(f"The {self.arch} AppImage unpacks itself: build this package on an {self.arch} machine")
        unpack = fresh(self.work / f"amiberry-appimage-{self.arch}")
        image = unpack / pin["url"].rsplit("/", 1)[1]
        shutil.copy2(download(pin, self.downloads), image)
        image.chmod(0o755)
        run([image, "--appimage-extract"], cwd=unpack, stdout=subprocess.DEVNULL)
        appdir = unpack / "squashfs-root"
        # The image's own entry points, links to the program; ARL starts it through emulator/amiberry.
        for entry in ("AppRun", ".DirIcon"):
            (appdir / entry).unlink(missing_ok=True)
        # Links become copies, so that the tree also unpacks onto exFAT sticks.
        shutil.copytree(appdir, emulator, symlinks=False)
        self.add_start_script(emulator)
        return f"the unpacked {image.name} (without its entry points AppRun and .DirIcon, links as copies)"

    def archive(self) -> list:
        def owned_by_root(info):
            info.uid = info.gid = 0
            info.uname = info.gname = ""
            return info

        archives = []
        for portable in (False, True):
            path = self.out / (self.file_name(f"linux-{self.arch}", portable) + ".tar.gz")
            with tarfile.open(path, "w:gz") as archive:
                archive.add(self.root, arcname=self.root.name, filter=owned_by_root)
                if portable:
                    marker = owned_by_root(tarfile.TarInfo(f"{self.root.name}/arl.portable"))
                    marker.mode = 0o644
                    archive.addfile(marker)
            archives.append(path)
        return archives


class PacmanPackage(TarPackage):
    """Arch Linux and Manjaro: the tree of the tar package (Amiberry's AppImage unpacked) in /opt/amiga-rocket-launcher,
    the link /usr/bin/arl, the desktop entry and the app icon, packed by makepkg with packaging/arch/PKGBUILD. Its
    dependencies are Arch's packages; built on a current Arch, as the distribution is rolling."""

    def __init__(self, arguments, pins, cargo, arch):
        super().__init__(arguments, pins, cargo, arch, "pacman")
        self.root = self.stage / "opt" / pins["name"]
        self.program = self.root / "arl"

    def archive(self) -> list:
        self.add_menu_entry()
        (self.stage / "usr/share/licenses").mkdir(parents=True)
        (self.stage / "usr/share/licenses/arl").symlink_to(f"/opt/{self.pins['name']}/licences")
        build = fresh(self.work / f"makepkg-{self.arch}")
        shutil.copy2(PACKAGING / "arch" / "PKGBUILD", build / "PKGBUILD")
        # pkgver takes no hyphen (0.2.0-beta.1 becomes 0.2.0_beta.1).
        environment = {**os.environ, "ARL_STAGE": str(self.stage), "ARL_VERSION": self.cargo.version.replace("-", "_"),
                       "PKGDEST": str(build), "BUILDDIR": str(build), "SRCDEST": str(build)}
        command = ["makepkg", "--force", "--nodeps", "--noconfirm"]
        if os.geteuid() == 0:
            # makepkg does not run as root (in the workflow's container): as nobody, in a folder of its own.
            shutil.chown(build, "nobody")
            command = ["runuser", "-u", "nobody", "--", *command]
        run(command, cwd=build, env=environment)
        built = next(build.glob(f"arl-*-{self.arch}.pkg.tar.zst"))
        return [Path(shutil.move(built, self.out / built.name))]


class ZipPackage(Package):
    """Windows x64: the tree in a .zip with Amiberry's portable zip in emulator\\; also as a portable folder."""

    target = "x86_64-pc-windows-msvc"

    def __init__(self, arguments, pins, cargo, arch):
        super().__init__(arguments, pins, cargo, "zip-x64")
        self.root = self.stage / "AmigaRocketLauncher"
        self.program = self.root / "arl.exe"

    def build(self) -> list:
        # SDL3.dll of SDL's own build (it needs no C runtime), linked through its import library SDL3.lib; neither
        # pkg-config nor vcpkg may offer another SDL3.
        sdl = SdlRelease(self, "windows-x64")
        top = f"SDL3-{sdl.version}"
        with zipfile.ZipFile(sdl.archive) as files:
            for name in ("lib/x64/SDL3.dll", "lib/x64/SDL3.lib", "LICENSE.txt"):
                files.extract(f"{top}/{name}", sdl.folder)
        self.sdl_library = sdl.folder / top / "lib" / "x64"
        self.sdl = (sdl.version, sdl.folder / top / "LICENSE.txt", "SDL3.dll")
        # The C runtime linked in, so that no Visual C++ runtime needs installing; and the program's icon: link.exe
        # takes a .res file as an input. Encoded flags, as the paths may hold spaces.
        resources = self.work / "arl.res"
        resources.write_bytes(ZipPackage.resources(ICONS / "app-icon.ico"))
        self.environment = {"SDL3_NO_PKG_CONFIG": "1", "SDL3_NO_VCPKG": "1", "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(
            ["-C", "target-feature=+crt-static", "-C", f"link-arg={resources}", "-L", f"native={self.sdl_library}"])}
        return super().build()

    def add_sdl(self):
        shutil.copy2(self.sdl_library / "SDL3.dll", self.root / "SDL3.dll")

    @staticmethod
    def resources(ico: Path) -> bytes:
        """A Windows resource file (.res) with the images of an .ico as the program's icon: one RT_ICON per image
        and an RT_GROUP_ICON that lists them."""
        def resource(kind: int, name: int, data: bytes, flags: int) -> bytes:
            # Sizes of data and header, type and name as numbers, data version, memory flags, language (neutral),
            # version, characteristics; data padded to 4 bytes.
            header = struct.pack("<IIHHHHIHHII", len(data), 32, 0xFFFF, kind, 0xFFFF, name, 0, flags, 0, 0, 0)
            return header + data + bytes(-len(data) % 4)

        icons = ico.read_bytes()
        count = struct.unpack_from("<H", icons, 4)[0]
        # A .res starts with an empty resource.
        result = resource(0, 0, b"", 0)
        group = struct.pack("<HHH", 0, 1, count)
        for n in range(count):
            width, height, colours, _, planes, bits, size, offset = struct.unpack_from("<BBBBHHII", icons, 6 + 16 * n)
            result += resource(3, n + 1, icons[offset:offset + size], 0x1010)
            group += struct.pack("<BBBBHHIH", width, height, colours, 0, planes, bits, size, n + 1)
        return result + resource(14, 1, group, 0x1030)

    def add_emulator(self, emulator: Path) -> str:
        archive = download(self.pins["amiberry"]["windows-x64"], self.downloads)
        unpack = fresh(self.work / "amiberry-windows-x64")
        with zipfile.ZipFile(archive) as files:
            files.extractall(unpack)
        top = list(unpack.iterdir())
        shutil.copytree(top[0] if len(top) == 1 and top[0].is_dir() else unpack, emulator)
        # With this marker Amiberry keeps its files beside its program and ignores AMIBERRY_HOME_DIR, the folder
        # ARL gives it (as on Linux and macOS).
        (emulator / "amiberry.portable").unlink(missing_ok=True)
        return f"the files of {archive.name} (without the marker file amiberry.portable)"

    def archive(self) -> list:
        archives = []
        for portable in (False, True):
            path = self.out / (self.file_name("windows-x64", portable) + ".zip")
            with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as archive:
                for entry in sorted(self.root.rglob("*")):
                    archive.write(entry, entry.relative_to(self.stage).as_posix())
                if portable:
                    archive.writestr(f"{self.root.name}/arl.portable", "")
            archives.append(path)
        return archives


class MacPackage(Package):
    """macOS arm64: Amiga Rocket Launcher.app with the tree in Contents/Resources and Amiberry.app of Amiberry's
    disk image in it, in a disk image. Signed with MACOS_SIGN_IDENTITY (else ad hoc), notarised with the
    notarytool keychain profile MACOS_NOTARY_PROFILE when given."""

    target = "aarch64-apple-darwin"

    def __init__(self, arguments, pins, cargo, arch):
        super().__init__(arguments, pins, cargo, "mac-arm64")
        self.app = self.stage / f"{pins['title']}.app"
        self.root = self.app / "Contents" / "Resources"
        self.program = self.app / "Contents" / "MacOS" / "arl"
        self.identity = os.environ.get("MACOS_SIGN_IDENTITY", "-")

    def sign(self, bundle: Path):
        hardened = ["--options", "runtime", "--timestamp"] if self.identity != "-" else []
        run(["codesign", "--force", "--sign", self.identity, *hardened, bundle])

    def build(self) -> list:
        # SDL3.framework of SDL's disk image (the macOS part of its SDL3.xcframework), found by the program in
        # Contents/Frameworks through its run path.
        sdl = SdlRelease(self, "macos")
        mount = fresh(self.work / "sdl3-dmg")
        run(["hdiutil", "attach", "-nobrowse", "-readonly", "-mountpoint", mount, sdl.archive])
        try:
            run(["ditto", mount / "SDL3.xcframework" / "macos-arm64_x86_64" / "SDL3.framework",
                 sdl.folder / "SDL3.framework"])
            shutil.copy2(mount / "LICENSE.txt", sdl.folder / "LICENSE.txt")
        finally:
            run(["hdiutil", "detach", mount])
        self.sdl_framework = sdl.folder / "SDL3.framework"
        self.sdl = (sdl.version, sdl.folder / "LICENSE.txt", "Contents/Frameworks/SDL3.framework")
        self.environment = {"MACOSX_DEPLOYMENT_TARGET": "11.0", "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(
            ["-L", f"framework={sdl.folder}", "-C", "link-arg=-Wl,-rpath,@executable_path/../Frameworks"])}
        return super().build()

    def add_sdl(self):
        # Signed as part of this app (with a Developer ID, the hardened runtime loads only libraries of its team).
        framework = self.app / "Contents" / "Frameworks" / "SDL3.framework"
        framework.parent.mkdir(parents=True)
        run(["ditto", self.sdl_framework, framework])
        self.sign(framework)

    def add_emulator(self, emulator: Path) -> str:
        image = download(self.pins["amiberry"]["macos"], self.downloads)
        mount = fresh(self.work / "amiberry-dmg")
        run(["hdiutil", "attach", "-nobrowse", "-readonly", "-mountpoint", mount, image])
        try:
            emulator.mkdir()
            run(["ditto", next(mount.glob("*.app")), emulator / "Amiberry.app"])
        finally:
            run(["hdiutil", "detach", mount])
        amiberry = emulator / "Amiberry.app"
        if not (amiberry / "Contents" / "MacOS" / "Amiberry").is_file():
            sys.exit(f"{image.name}: no Amiberry.app/Contents/MacOS/Amiberry, where the program looks for it")
        # The outer signature needs a valid one inside; only a broken one is replaced.
        if subprocess.run(["codesign", "--verify", "--deep", "--strict", amiberry]).returncode != 0:
            self.sign(amiberry)
        return f"Amiberry.app of {image.name}"

    def archive(self) -> list:
        plist = (PACKAGING / "macos" / "Info.plist").read_text(encoding="utf-8")
        plist = plist.replace("@ID@", self.pins["macos_id"]).replace("@VERSION@", self.cargo.version)
        (self.app / "Contents" / "Info.plist").write_text(plist, encoding="utf-8")
        shutil.copy2(ICONS / "app-icon.icns", self.root / "app-icon.icns")
        self.sign(self.app)
        (self.stage / "Applications").symlink_to("/Applications")
        image = self.out / (self.file_name("macos-arm64") + ".dmg")
        run(["hdiutil", "create", "-volname", self.pins["title"], "-srcfolder", self.stage, "-ov", "-format", "UDZO", image])
        profile = os.environ.get("MACOS_NOTARY_PROFILE")
        if profile:
            run(["xcrun", "notarytool", "submit", image, "--keychain-profile", profile, "--wait"])
            run(["xcrun", "stapler", "staple", image])
        return [image]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("kind", choices=["deb", "tar", "pacman", "zip", "mac", "sources", "third-party"])
    parser.add_argument("--arch", help="deb: arm64 (default) or amd64; tar, pacman: x86_64 (default) or aarch64")
    parser.add_argument("--dist", help="deb: the Debian release, bookworm (default) or trixie")
    parser.add_argument("--target", help="third-party: the Rust target")
    parser.add_argument("--program", type=Path, help="this arl instead of a new build")
    parser.add_argument("--amiga", type=Path, default=REPOSITORY / "amiga" / "dist" / "ARL",
                        help="the THEA1200 front end as make -C amiga dist builds it; default amiga/dist/ARL")
    parser.add_argument("--work", type=Path, help="downloads and staging; default <cargo target folder>/packages")
    parser.add_argument("--out", type=Path, help="where the results go; default the work folder")
    arguments = parser.parse_args()
    pins = json.loads((PACKAGING / "packages.json").read_text(encoding="utf-8"))
    cargo = Cargo()
    arguments.work = (arguments.work or cargo.target_folder / "packages").resolve()
    arguments.out = (arguments.out or arguments.work).resolve()

    if arguments.kind == "sources":
        archives = [pin["source-archive"] for pin in (pins["amiberry"], pins["host-tools"])]
        results = [download(pin, arguments.out) for pin in [*archives, pins["amiberry"]["third-party-sources"]]]
    elif arguments.kind == "third-party":
        if not arguments.target:
            parser.error("third-party needs --target")
        results = [arguments.out / f"THIRD-PARTY-{arguments.target}.txt"]
        arguments.out.mkdir(parents=True, exist_ok=True)
        text = ThirdParty(cargo, arguments.target).text(f"{pins['title']} {cargo.version}", [])
        results[0].write_text(text, encoding="utf-8")
    else:
        results = Package.of(arguments, pins, cargo).build()
    for result in results:
        print(result)


if __name__ == "__main__":
    main()
