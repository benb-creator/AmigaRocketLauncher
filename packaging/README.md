# Packages

ARL is one install: the program, its data, Amiberry, the THEA1200 front end and the licences in one
tree. Only WHDLoad is not in it (not redistributable): Amiberry downloads it from whdload.de when a
game first needs it.

`tools/package.py` builds every package; `.github/workflows/packages.yml` builds all of them on
each system's own runner and publishes them for a tag `v*`.

| Package | File | Amiberry 8.5.0 inside | Runs on |
|---|---|---|---|
| Raspberry Pi OS and Debian, arm64 | `amiga-rocket-launcher_<v>+bookworm_arm64.deb`, `…+trixie_arm64.deb` | the files of Amiberry's Debian package for the same release | Raspberry Pi 4 and 5 with Pi OS 64-bit (Lite or desktop), other arm64 boards with Debian 12 or 13 |
| Debian, amd64 | `amiga-rocket-launcher_<v>+bookworm_amd64.deb`, `…+trixie_amd64.deb` | as above | Debian 12 or 13 |
| Arch Linux and Manjaro, x86_64 | `arl-<v>-1-x86_64.pkg.tar.zst` | the AppImage, unpacked (as the tar package) | Arch Linux, current (rolling); Manjaro, whose stable branch follows Arch by some weeks (not verified) |
| Other Linux, x86_64 | `amiga-rocket-launcher-<v>-linux-x86_64.tar.gz` | the AppImage, unpacked | glibc 2.35 or later (as Amiberry's AppImage) and libOpenGL (`libopengl0`); desktop libraries ALSA, D-Bus, Wayland client |
| Windows x64 | `amiga-rocket-launcher-<v>-windows-x64.zip` | the portable zip | Windows 10 and 11, x64 |
| macOS arm64 | `amiga-rocket-launcher-<v>-macos-arm64.dmg` | `Amiberry.app` of the disk image | macOS 11 or later on Apple silicon (Amiberry's own minimum not verified) |
| Portable folder | `…-linux-x86_64-portable.tar.gz`, `…-windows-x64-portable.zip` | as above | a USB stick (below) |

## The install tree

The same on every system (`docs/design/architecture.md` 7.4); `Install::locate` finds it from the
program's own path (on Linux through the link `/usr/bin/arl`).

```
<install>/
  arl[.exe]        the program; on Linux with SDL3 compiled in (static, with the video and sound back ends of the
                   build host); on Windows and macOS with SDL's own release build beside it (below)
  data/            assets/ of the repository:
    fonts/         Inter, Barlow Condensed, with their OFL files
    ui/            gamecontrollerdb.txt (with its Zlib file), gamecontrollerdb-amiberry.txt (Amiberry's pads), sounds/
    db/            genres.json, amigavision-titles.csv, wikidata-amiga.json, wikipedia-amiga.json.gz (snapshots,
                   with their licence notes)
    amiga/         Workbench drawer "Back to launcher" with C/host-quit, mounted as ARL: in games
  amiga/thea1200/ARL/   the THEA1200 front end (amiga/ of the repository, `make -C amiga dist`): the AmigaOS
                   program arl and its scripts start, install, uninstall, README, which stick preparation copies
                   to a stick's ARL/ (docs/design/thea1200-frontend.md 4)
  emulator/        Amiberry, unchanged (per system below)
  licences/        LICENSE.txt               ARL (EUPL 1.2)
                   THIRD-PARTY.txt           every other part, and all crates compiled into arl with their licence texts
                   GPL-3.0.txt, SOURCE.txt   Amiberry and host-quit, and where their source is
                   host-tools-2.10-source.tar.gz   the source of host-quit
                   Zlib-SDL.txt, Zlib-gamecontrollerdb.txt, OFL-1.1-Inter.txt, OFL-1.1-BarlowCondensed.txt,
                   MIT-AmigaVision.txt, CC0-Wikidata.txt, CC-BY-SA-4.0-Wikipedia.txt, WHDLoad.txt,
                   THEA1200.txt (the libraries linked into the front end)
```

The snapshots in `data/db/` carry the time of their last commit: the program uses the newer of a
snapshot and its own refreshed copy in the cache.

### Raspberry Pi OS and Debian (`.deb`)

| Path | What |
|---|---|
| `/opt/amiga-rocket-launcher/` | the tree |
| `/opt/amiga-rocket-launcher/emulator/usr/…` | the files of `amiberry_8.5.0+<release>_<arch>.deb`, as `dpkg-deb -x` gives them. Amiberry 8.5 finds its data (`usr/share/amiberry`) and libraries relative to its own program file (its `--dump-paths` shows `install_prefix`, `data_dir`) |
| `/opt/amiga-rocket-launcher/emulator/amiberry` | start script: `exec <folder>/usr/bin/amiberry "$@"` (`Install::emulator` looks for `emulator/amiberry`) |
| `/usr/bin/arl` | link to `/opt/amiga-rocket-launcher/arl` |
| `/usr/share/applications/amiga-rocket-launcher.desktop` | menu entry |
| `/usr/share/icons/hicolor/<n>x<n>/apps/amiga-rocket-launcher.png`, `…/scalable/apps/amiga-rocket-launcher.svg` | the app icon (`packaging/icons/`), 16 to 1024 |
| `/usr/lib/systemd/system/arl-kiosk@.service`, `/usr/share/polkit-1/rules.d/50-arl-kiosk.rules` | the kiosk: `linux/README.md` |
| `/usr/share/doc/amiga-rocket-launcher/` | `copyright` (ARL's licence), `README.kiosk.md` |

- `Depends`: what ARL's SDL loads at run time (`libasound2 libudev1 libdrm2 libgbm1 libegl1 libgles2`)
  and Amiberry's own `Depends`, copied from its package. `Recommends: udisks2, polkitd` for the kiosk.
- The scripts (`linux/deb/`) create the system group `arl-kiosk` and reload systemd. The service is
  not enabled: it needs the user it runs as (`sudo usermod -aG arl-kiosk pi; sudo systemctl enable
  arl-kiosk@pi`). Removal stops and disables it for every user; the group stays.
- Version `<v>+<release>`: Amiberry's package depends on the library versions of one Debian release,
  so there is one package per release (Pi OS Bookworm: `+bookworm`; Trixie: `+trixie`).

### Arch Linux and Manjaro (`.pkg.tar.zst`)

Package `arl`, made by `makepkg` with `arch/PKGBUILD` from the tree that `tools/package.py` stages:

| Path | What |
|---|---|
| `/opt/amiga-rocket-launcher/` | the tree, with `emulator/` as in the tar package (below) |
| `/usr/bin/arl` | link to `/opt/amiga-rocket-launcher/arl` |
| `/usr/share/applications/amiga-rocket-launcher.desktop`, `/usr/share/icons/hicolor/…` | menu entry and app icon, as in the `.deb` (pacman's hooks update the caches) |
| `/usr/share/licenses/arl` | link to the tree's `licences/` |

- `depends`: Arch's packages of what ARL's SDL loads at run time (`alsa-lib systemd-libs libdrm mesa
  libglvnd`) and of what Amiberry's AppImage takes from the system (`libglvnd dbus wayland alsa-lib`);
  `optdepends`: `libpulse`, `pipewire`, `libdecor`. `pacman -U` installs them from the repositories.
- No kiosk service (that is the `.deb`'s, for Raspberry Pi OS).
- Built on a current Arch Linux: the program needs that system's glibc or a later one.
- aarch64 (Arch Linux ARM, Manjaro ARM): `tools/package.py pacman --arch aarch64` on such a machine;
  not built by the workflow (Arch's official container image is x86_64 only) and not verified.

### Other Linux (`.tar.gz`)

`amiga-rocket-launcher/` with the tree. `emulator/` holds the AppImage unpacked (`--appimage-extract`)
without its entry points `AppRun` and `.DirIcon`, and its library links as copies; `emulator/amiberry`
is the start script as above. Unpack anywhere and start `amiga-rocket-launcher/arl`.

### Windows (`.zip`)

`AmigaRocketLauncher\` with `arl.exe` and the tree; `emulator\` holds Amiberry's portable zip without
its marker `amiberry.portable` (with it Amiberry ignores `AMIBERRY_HOME_DIR` and writes beside its own
program). Beside `arl.exe` lies `SDL3.dll`, unchanged from SDL's `SDL3-devel-<v>-VC.zip` (the version
`sdl3-sys` is made for); it imports only Windows' own DLLs. The C runtime is linked statically (`+crt-static`),
so no Visual C++ runtime is needed.
The app icon is linked into `arl.exe`: `tools/package.py` writes a resource file `arl.res` from
`packaging/icons/app-icon.ico` and gives it to the linker. Unpack anywhere and start `arl.exe`.

### macOS (`.dmg`)

`Amiga Rocket Launcher.app` and a link to `/Applications`:

```
Amiga Rocket Launcher.app/Contents/
  Info.plist                     packaging/macos/Info.plist
  MacOS/arl                      finds SDL through its run path @executable_path/../Frameworks
  Frameworks/SDL3.framework      the macOS part of SDL3.xcframework in SDL's disk image SDL3-<v>.dmg
  Resources/                     the tree without the program
    app-icon.icns                packaging/icons/app-icon.icns
    emulator/Amiberry.app        as Amiberry's disk image has it
```

Signed ad hoc unless `MACOS_SIGN_IDENTITY` names a Developer ID in the keychain (then with the
hardened runtime); notarised and stapled when `MACOS_NOTARY_PROFILE` names a `notarytool`
keychain profile. `SDL3.framework` is signed with the app's identity (the hardened runtime loads only
libraries of the app's team). `Amiberry.app` keeps its own signature; only an invalid one is replaced.

### Portable folder (USB stick)

The `-portable` archives are the tar and zip packages with an empty file `arl.portable` beside the
program: ARL then keeps settings, library, cache and log in its own folder (`architecture-types.md`
K.3) and writes nothing to the computer. Unpack onto the stick:

```
<stick>/amiga-rocket-launcher/        (Windows: AmigaRocketLauncher\)
  arl, arl.portable, emulator/, licences/
  data/         the program's data, and also the user's: library.sqlite, user-data.json, amiberry/ (Amiberry's
                home, ROM folder, WHDLoad), games/
  config/ cache/ log/                  made at the first start
```

- To update, replace `arl`, `amiga/`, `emulator/`, `licences/` and `data/fonts`, `data/ui`, `data/db`, `data/amiga`;
  keep the rest of `data/`, and `config/`, `cache/`, `log/`.
- Linux: an exFAT or ext4 stick. udisks mounts FAT32 with `showexec`, where `arl` and Amiberry are not
  executable. The archive has no links, so exFAT takes it.
- Windows: any stick (FAT32, exFAT, NTFS).

## Building

```sh
tools/amiga-toolchain.sh && make -C amiga dist      # first: the THEA1200 front end, which every package holds
tools/package.py deb --arch arm64 --dist bookworm   # also: --arch amd64, --dist trixie
tools/package.py tar --arch x86_64                  # writes the normal and the -portable archive
tools/package.py pacman --arch x86_64               # Arch Linux, Manjaro
tools/package.py zip                                # Windows; normal and -portable
tools/package.py mac
tools/package.py sources                            # the GPL source archives, for a release
tools/package.py third-party --target aarch64-unknown-linux-gnu   # only THIRD-PARTY.txt, to check licences
```

The app icon in `packaging/icons/` and the Workbench icon `assets/amiga/Back to launcher.info` are
made from the designs in `docs/design/icons/` and committed: `tools/app_icon.py` (needs
[resvg](https://github.com/linebender/resvg); PNGs, `.ico`, `.icns`) and `tools/workbench_icon.py`.
The window shows the 64 px PNG, compiled into the program.

Each builds `arl-app` with `cargo build --release --locked` for its target (`--program <file>` uses a
built one instead), downloads Amiberry (checked against `packages.json`), stages the tree in
`<work>/stage/` and writes the package to `--out` (default: the work folder `--work`, by default
`<cargo target folder>/packages/`). The THEA1200 front end is not built there: it takes the files of
`amiga/dist/ARL/` (`--amiga <folder>` names another) and stops when the program `arl` is missing. Its
compiler, AmigaPorts' `m68k-amigaos-gcc` (`tools/amiga-toolchain.sh`), runs on Linux x86_64 with glibc 2.38
or later (on an older glibc the script points it at a glibc of its own); the program is the same for every
package. Python 3.10 or later, standard library only. SDL3:

- Linux: `--features arl-display-sdl3/static`, SDL built from source and linked statically.
- Windows: no features; `SDL3.lib` and `SDL3.dll` of SDL's `SDL3-devel-<v>-VC.zip` (`-L native=…`;
  `SDL3_NO_PKG_CONFIG` and `SDL3_NO_VCPKG` keep other SDL3 installs out).
- macOS: `--features arl-display-sdl3/framework`; `SDL3.framework` of SDL's `SDL3-<v>.dmg`
  (`-L framework=…`, run path `@executable_path/../Frameworks`).
- SDL's downloads are pinned in `packages.json` (`sdl3`) with the version `sdl3-sys` is made for
  (`cargo pkgid sdl3-sys`: `…+SDL-<v>`); the build stops if the two differ.

| Package | Build host | Needs |
|---|---|---|
| `deb` | Debian of the same release and architecture (its glibc is the package's floor) | Rust, CMake, a C compiler, `dpkg-deb`, SDL's build dependencies (in the workflow); KMSDRM needs `libdrm-dev libgbm-dev libegl-dev libgles-dev` |
| `tar` | the same architecture with glibc 2.35 (Ubuntu 22.04); the AppImage unpacks itself by running | as `deb` |
| `pacman` | a current Arch Linux of the same architecture | as `deb` (Arch's packages: the workflow's list), `base-devel` (`makepkg`, `fakeroot`). Run as root (the workflow's container), it runs `makepkg` as `nobody` through `runuser` |
| `zip` | Windows x64 with Visual Studio (MSVC) | – |
| `mac` | macOS on Apple silicon with Xcode | `hdiutil`, `ditto`, `codesign` |

On Linux SDL3 is compiled from source with the back ends whose headers CMake finds; check the line
`Video drivers:` of `cargo build -vv` for `kmsdrm offscreen wayland x11` (notes in
`crates/arl-display-sdl3/src/lib.rs`). On a host without desktop headers (like the shared
development machine) `CMAKE_TOOLCHAIN_FILE` must turn X11 and Wayland off; such a package has only
SDL's `offscreen` driver and is good for tests only.

Cross builds are not set up: the arm64 packages are built natively on GitHub's `ubuntu-24.04-arm`
runners. A cross build with `cargo zigbuild` would need an arm64 sysroot with SDL's headers
(`CMAKE_TOOLCHAIN_FILE`, `PKG_CONFIG_SYSROOT_DIR`), and the AppImage of a `tar` package can only be
unpacked on its own architecture.

### Workflow

`.github/workflows/packages.yml`, on tags `v*`, by hand, and on pull requests that change packaging:

| Job | Runner | Result | Check |
|---|---|---|---|
| THEA1200 front end | `ubuntu-24.04` (glibc 2.39) | artifact `thea1200-front-end`: `amiga/dist/ARL/` | `make -C amiga dist` |
| Linux deb bookworm/trixie × arm64/amd64 | `ubuntu-24.04-arm`, `ubuntu-24.04`, in `debian:bookworm` / `debian:trixie` | `.deb` | `apt-get install` of the package, `arl --version`, `arl list` on an empty home, the front end's program, Amiberry's `data_dir` below `emulator/` |
| Linux tar x86_64 | `ubuntu-24.04` in `ubuntu:22.04` | `.tar.gz` ×2 | unpacked: the same |
| Linux pacman x86_64 | `ubuntu-24.04` in `archlinux:base-devel` | `.pkg.tar.zst` | `pacman -U` of the package (with its dependencies), `arl --version`, `--help`, `list` on an empty home, Amiberry's `data_dir` |
| Windows x64 | `windows-2025` | `.zip` ×2 | unpacked: `arl --version`, `arl list` |
| macOS arm64 | `macos-15` | `.dmg` | mounted: `arl --version`, `arl list` |
| Release (tags) | `ubuntu-24.04` | GitHub release with all packages, the source archives and `SHA256SUMS` | – |

Every package job waits for the THEA1200 job and puts its artifact into `amiga/dist/ARL/`, where
`tools/package.py` takes it; each check also looks for `amiga/thea1200/ARL/arl` in the package. The front
end is built once: its toolchain is installed by one job only and cached with `actions/cache`, keyed by the
release that `tools/amiga-toolchain.sh` names (the unpacked release, about 290 MB, under `~/arl-cache/`).

Each build job caches its compiled crates with `Swatinem/rust-cache` (Cargo's registry and `target/`;
on Linux also SDL, which `sdl3-sys` builds inside its build output), keyed by the job (Linux: container
image and architecture; for the rolling Arch image the key stays the same), the Rust version and
`Cargo.lock`. Only runs on `main` save a cache; runs on tags and pull requests restore `main`'s (GitHub
lets a run read caches of its own ref and of the default branch). So after a Rust release or a change of
`Cargo.lock`, run the workflow on `main` by hand once before tagging. The packages' work folder is
`$RUNNER_TEMP/packages`, outside the cache.

## Pinned downloads (`packages.json`)

Every download has its address and SHA-256; a mismatch stops the build. When `sdl3-sys` moves to a new
SDL: `sdl3` gets that version, the release and the addresses and SHA-256 of `SDL3-devel-<v>-VC.zip` and
`SDL3-<v>.dmg` (the `digest` of `gh api repos/libsdl-org/SDL/releases/tags/release-<v>`).

To move to a new Amiberry:
the version, `release`, `source` and `commit` of the tag (`gh api repos/BlitterStudio/amiberry/git/ref/tags/<tag>`,
then the tag object's commit), each file's address and SHA-256 (the release's `SHA256SUMS`, or the
`digest` of `gh api repos/BlitterStudio/amiberry/releases/tags/<tag>`), and the source archive's
SHA-256 (download it once). Then check that `Install::emulator` still finds the program and that
`emulator/amiberry --dump-paths` shows `data_dir` inside the package.

The data snapshots live in the repository (`assets/db/`). Before a release,
`cargo run --release --manifest-path tools/snapshots/Cargo.toml -- assets/db` refreshes
`amigavision-titles.csv`, `wikidata-amiga.json` and `wikipedia-amiga.json.gz` (the English leads
of Wikidata's articles, about 90 requests at one a second) with the program's own providers;
names after the folder (`amigavision`, `wikidata`, `wikipedia`) refresh only those. Update the date in
the licence notes beside them and commit the result.

## Licences

| Part | Licence | How the package complies |
|---|---|---|
| ARL | EUPL 1.2 | `LICENSE.txt` |
| Amiberry 8.5.0 | GPL-3.0 | A separate program, unchanged (on Windows without its marker file, in the tar package unpacked from its AppImage). `GPL-3.0.txt`; `SOURCE.txt` names the release, tag, commit, source archive and the archive of the sources of the libraries its release includes; the release job attaches both archives to every ARL release |
| Amiberry's gamepad mappings (3 lines) | GPL-3.0 | Unchanged in `data/ui/gamecontrollerdb-amiberry.txt`, whose header names Amiberry and `GPL-3.0.txt`; Amiberry's source as above |
| host-quit (Host-Tools 2.10) | GPL-3.0-or-later | Unchanged in `data/amiga/C/`; its source archive in `licences/`, named in `SOURCE.txt` |
| SDL 3.4 (compiled in on Linux; Windows `SDL3.dll`, macOS `SDL3.framework`, SDL's release builds, unchanged), SDL_GameControllerDB | Zlib | `Zlib-SDL.txt` (SDL's `LICENSE.txt` of that build), `Zlib-gamecontrollerdb.txt`; `THIRD-PARTY.txt` names SDL's version and place |
| Inter, Barlow Condensed | OFL-1.1 | `OFL-1.1-*.txt` (also beside the fonts) |
| AmigaVision `titles.csv` | MIT | `MIT-AmigaVision.txt` |
| Wikidata snapshot | CC0-1.0 | `CC0-Wikidata.txt` |
| Wikipedia leads (`wikipedia-amiga.json.gz`) | CC-BY-SA-4.0 | `CC-BY-SA-4.0-Wikipedia.txt` names the source, the changes and the licence; the details page shows "From Wikipedia, CC BY-SA 4.0" with each text, the reader the article's address |
| THEA1200 front end (`amiga/thea1200/ARL/`) | EUPL 1.2 (ARL's own) | `LICENSE.txt` |
| libnix, linked into the front end (start-up code, C library, library stubs) | public domain (its README) | named in `THEA1200.txt`; no conditions |
| libgcc of GCC, linked into the front end (64-bit division) | GPL-3.0 with the GCC Runtime Library Exception 3.1 | named in `THEA1200.txt`; the exception lets a program compiled by GCC be distributed under its own licence |
| WHDLoad | free, not redistributable | not included; `WHDLoad.txt` says so |
| Rust crates | see below | `THIRD-PARTY.txt`: every crate compiled into `arl` for the package's target (`cargo tree -e normal,no-proc-macro`, plus `sdl3-src` whose C code is compiled in) with the licence used and the licence files of its package |

`tools/package.py` accepts the crate licences of `architecture.md` 7.5 (MIT, Apache-2.0, BSD-2/3-Clause,
Zlib, ISC) and, as permissive licences that the user should confirm, `CDLA-Permissive-2.0`
(`webpki-roots`: Mozilla's root certificates), `bzip2-1.0.6` (`libbz2-rs-sys`), `MIT-0` (`ppmd-rust`);
`0BSD`, `Unlicense` and `CC0-1.0` only occur as alternatives. Of "A OR B" it uses the first of its list.
Any other licence stops the build. The `hadris-*` crates (MIT) carry no licence file; `THIRD-PARTY.txt`
names their authors and repository with the MIT text.

## Not verified

The THEA1200 job and the front end in the packages have not run in the workflow yet; here the tree was
staged with the front end and the licence files (without Amiberry and the program). Which parts of libnix
and libgcc the program holds was read from a link map of one build (`-Wl,-Map`); a later change of the
front end can pull in others, all from the same two libraries unless it adds `-lm` or another library.

Built and started here: the Linux x86_64 tar (`arl --version`, `--help`, `list` on a new home;
`emulator/amiberry --dump-paths`; ARL's end-to-end test started and quit a game in the packaged
Amiberry) and the Debian amd64 bookworm package (built and inspected, not installed). The Arch package's
tree was staged and packed here by a stand-in for `makepkg` that runs the `PKGBUILD`'s `package()`; the
real `makepkg`, `pacman -U` and Manjaro were not tried. Not run here:
the workflow and its caches, the arm64, trixie, Windows and macOS builds, installing a `.deb`, the
kiosk on a Pi, the signature of the macOS app with `Amiberry.app` inside `Contents/Resources`
(notarisation may want it in `Contents/Helpers`), whether Amiberry's disk image attaches without a
licence prompt, and linking SDL's release builds on Windows and macOS (their files were checked
here: `SDL3.dll` imports only Windows' own DLLs, the framework's install name is
`@rpath/SDL3.framework/Versions/A/SDL3`). The icon resources were
linked into a resource-only DLL with lld-link and read back; link.exe and how Windows and macOS show
the `.ico` and `.icns` were not tried.
