# Amiga Rocket Launcher

A game launcher for Amiga games and apps in the style of a movie launcher: a grid of covers, categories, details pages, and one button to play. It finds games on USB sticks and on legal online sources, enriches them with metadata, and starts them in the Amiberry emulator.

Written in Rust. Licensed under the EUPL 1.2 with additional terms, see [LICENSE](LICENSE).

## Status

| Area | State |
|---|---|
| Linux desktop (x86_64) | Works end to end: scan, browse, details, start a game in Amiberry, quit, come back. End-to-end tests with real Amiberry 8.5.0 and real Kickstart ROMs pass. Packages (`.deb`, Arch, `.tar.gz`) are built in CI. |
| Raspberry Pi 4/5 | Kiosk mode (boots into ARL, mounts sticks, hands the display to Amiberry) built and tested with stand-ins; not yet run on a real Pi. |
| Windows, macOS | Packages (Windows x64 `.zip`, macOS arm64 `.dmg`) are built and started in CI. Windows finds USB sticks and memory cards by drive letter and ejects them, so sticks can be prepared there; not yet tried on a real PC. On macOS USB-stick detection is still a stub (device folders work), so sticks can't be prepared there yet. |
| THEA1200 | ARL runs there as an Amiga program in Workbench mode, started from the USB stick; ARL on a Linux PC or Raspberry Pi prepares the stick (Menu › Prepare stick for THEA1200). WHDLoad games start and come back with F10 in Amiberry; the real device is not tested yet: [first-run checklist](docs/thea1200-first-run.md). ADF games are planned through WHDLoad. ARL also prepares sticks for the THEA1200's own menu (ADF, `.m3u`, WHDLoad, CD). |
| Online sources | Amigaland, archive.org (public-domain collection only), Aminet. |
| Metadata | Shipped with the app: AmigaVision's titles, Wikidata, Amiberry's WHDLoad database (with Amiberry) and Wikipedia descriptions in English. Fetched online once and stored next to the games on the stick: covers and screenshots (libretro-thumbnails), whdload.de's install notes, descriptions in the user's language and the other info. |

## Use

- On a desktop: start `arl`. Games are found on USB sticks and in the folders set in Settings.
- Command line without UI: `arl scan`, `arl list`, `arl play <game>`, `arl --help`.
- Needed besides ARL: your Amiga Kickstart ROMs (for example from Amiga Forever) on the stick or the computer. Amiberry is included; WHDLoad is downloaded on first use.

## Build

Rust stable, and SDL3 (system library via pkg-config, or build it with `--features arl-display-sdl3/static`, which needs CMake):

```
cargo build --release -p arl-app
cargo test --workspace
tools/check.sh
```

Packages for each platform: see [packaging/README.md](packaging/README.md).

## Documents

- [Specification](docs/spec.md) and [decisions](docs/decisions.md)
- [Research](docs/research/): platforms, Amiberry, online sources, metadata, formats, UX references, THEA1200
- [UX design](docs/design/ux.md), [icons and covers](docs/design/icons/), [software architecture](docs/design/architecture.md), [stick catalog](docs/design/stick-catalog.md)
- [Code style](docs/code-style.md)
