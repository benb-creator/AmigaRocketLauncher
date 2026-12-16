# Amiberry: how the launcher drives it

Research date: 2026-12-16. Sources were read at Amiberry release tag `v8.5.0` and at
`master` commit `774889b0` (2026-12-15), plus the project wiki (2026-12-13).

Source abbreviations used below:

- `src:<path>` = https://github.com/BlitterStudio/amiberry/blob/master/<path>
- `wiki:<Page>` = https://github.com/BlitterStudio/amiberry/wiki/<Page>
- `rel:<tag>` = https://github.com/BlitterStudio/amiberry/releases/tag/<tag>

"8.6.0" below means: merged on `master`, documented as "8.6.0" or "after 8.5.0" in
the wiki, but **not released** on 2026-12-16.

## 1. Version, packaging, licence

| Item | Fact | Source |
|---|---|---|
| Latest release | **v8.5.0**, 2026-10-27 (8.4.2 on 2026-10-19, 8.4.0 2026-10-11, 8.0.0 2026-03-16) | `gh release list -R BlitterStudio/amiberry`, rel:v8.5.0 |
| Next | 8.6.0 in development (README already shows `v8.6.0` package names) | src:README.md |
| Licence | GPL-3.0 (plus an App Store permission under GPLv3 §7). Commercial bundlers are asked (not required) to sponsor | src:LICENSE, src:README.md |
| Host CPUs | 64-bit only (x86-64, ARM64, RISC-V, LoongArch64). **32-bit hosts are not supported** | src:README.md, wiki:Quick-start-guide |
| Lite variant | **Amiberry-Lite** v5.9.7 (2026-11-28), separate repo, older WinUAE core, fewer features, for Pi 3-class hardware; ships **armhf**, arm64, amd64 Debian zips and a macOS zip; X11/Wayland/KMSDRM | https://github.com/BlitterStudio/amiberry-lite |

Release assets of v8.5.0 (rel:v8.5.0):

| Platform | Package |
|---|---|
| Linux x86-64 / aarch64 | `Amiberry-8.5.0-x86_64.AppImage`, `…-aarch64.AppImage` (+ zsync), needs glibc ≥ 2.35 |
| Debian/Ubuntu/Raspberry Pi OS | zipped `.deb` per distro: Debian bookworm/trixie amd64+arm64, Ubuntu 22.04–26.10; APT repo `packages.amiberry.com` (Raspberry Pi OS bookworm/trixie **arm64**), PPA `ppa:midwan-a/amiberry` |
| Fedora | zipped `.rpm` x86_64/aarch64, COPR `midwan/amiberry` |
| Flatpak | Flathub `com.blitterstudio.amiberry` (finish-args include `--filesystem=host`, `--device=all`; src:packaging/flatpak/com.blitterstudio.amiberry.yml) |
| macOS | `Amiberry-8.5.0-macOS-universal.dmg`, Homebrew cask `amiberry` |
| Windows | installer `amiberry-8.5.0-win64.exe` / `-arm64.exe`, portable zips (x64, arm64) with `amiberry.portable` marker |
| Others | FreeBSD 14/15 `.pkg`, Haiku `.hpkg`, libretro cores (`.so/.dylib/.dll`), third-party sources tarball |
| Pi | No separate Pi build: use the arm64 `.deb` (APT repo) or the aarch64 AppImage on 64-bit Raspberry Pi OS (src:docs/linux-packages.md) |

Changes that matter for a launcher:

- **8.5.0**: WHDLoad, JST and the Kickstart `.RTB` files are **no longer bundled**. They are
  downloaded on request from whdload.de / Aminet (`--download-whdboot` or "Update WHDBooter
  files"). If WHDLoad is missing, Amiberry shows a message and downloads nothing. Quit-on-exit
  uses `host-quit` (GPL-3) instead of AmiQuit. LhA reading via Lhasa (`-lh2-`/`-lh3-` no
  longer decoded), new LZX decoder. New `--apply-preset`, `--settings-schema`; DBus removed,
  IPC socket extended (rel:v8.5.0).
- **8.4.0**: relative media paths ("Use relative paths", for Amiberry on a USB stick),
  `--dump-config`, Pi 4 zero-copy dma-buf video, KMSDRM GLES-first (rel:v8.4.0).
- **8.0.0**: SDL3, Dear ImGui GUI, ARM64 JIT, OpenGL renderer + shaders, libretro core,
  built-in update checker (rel:v8.0.0).
- **8.6.0 (unreleased)**: `--autoload` accepts `.lzh`/`.lzx` WHDLoad archives (8.5.0: `.lha`
  only, src:main.cpp at both refs), WHDLoad `CUSTOM1-5` from the game icon's tooltypes,
  `EXPCHIP` from the database, screenshots named after the WHDLoad game, headless screenshots
  no longer black (wiki:WHDLoad-Booter-FAQ, wiki:Command-line-reference, `git log v8.5.0..master`).

## 2. Command line

Executable: `amiberry` (Linux), `Amiberry.exe` (Windows), app bundle on macOS. Full help:
`amiberry --help` (src:main.cpp `usage()`), reference: wiki:Command-line-reference.

| Option | Meaning |
|---|---|
| `-f <file>` / `--config <file>` | Load a `.uae` configuration |
| `-s <key>=<value>` (repeatable), `-cfgparam <k>=<v>` | Set one `.uae` option |
| `-o <key>=<value>` | Set one `amiberry.conf` (host) option for this run; `-o amiberry_config=<path>` selects a different `amiberry.conf` |
| `--model <M>` | Quickstart model: `A1000 A500 A500P A600 A2000 A3000 A1200 A4000 CD32 CDTV` |
| `--apply-preset <p>[:<cfg>[:<compat>]]` | (≥8.5.0) Quickstart preset, e.g. `a500:0:1`, `a1200:1:1`; compat `0`=cycle-exact … `4`=JIT (max 4 for a1200/cd32, 3 for most others) |
| `-G` | Start emulation without GUI (= `use_gui=no`) |
| `--autoload <file>` | WHDLoad archive (8.5.0: `.lha`; 8.6.0: `.lha/.lzh/.lzx`), CD image (`.cue/.iso/.chd`) or `.rp9` |
| `amiberry <file>` (positional) | Auto-detect: `.uae`, `.lha` (WHDLoad), `.cue/.iso/.chd`, `.adf/.adz/.dms/.ipf/.zip/.7z` (→ DF0), `.uss` (state), `.rp9` |
| `-0 … -3 <image>` | Insert image into DF0–DF3 |
| `-diskswapper=a.adf,b.adf` | Pre-load the disk swapper list (up to 20 slots, wiki:GUI-DiskSwapper) |
| `--cdimage <file>` | Mount a CD image (`cdimage0`) |
| `--statefile <file>` | Restore a save state (also looked up in the savestate folder) |
| `-r <rom>` / `-K <rom>` | Kickstart / extended ROM |
| `-m VOL:/path`, `-M` (read-only) | Mount a host directory as Amiga volume |
| `-W DH0:/path/file.hdf` | Attach a hardfile (geometry/RDB detected automatically, src:cfgfile.cpp `parse_hardfile_spec`) |
| `-C`, `-v`, `-c`, `-b`, `-F`, `-Z`, `-w` | CPU, chipset (0 OCS…4 AGA), chip (512 KB units), slow (256 KB), fast (MB), Z3 (MB), speed (0 cycle-exact, -1 max) |
| `--log` | Log to stdout; `--dump-config` print resolved `.uae` and exit; `--version`; `--download-whdboot` |
| `-s headless=true` | No window (chipset still rendered; screenshots work from 8.6.0) |

Behaviour details (src:main.cpp `parse_cmdline`):

- Options are processed **left to right**. `--autoload` (WHDLoad/CD) and `--model` rebuild the
  machine from a preset, so `-s` overrides and `-G` must come **after** them.
- A positional floppy image looks for `<config_path>/<image basename>.uae` and loads it if it
  exists; otherwise it uses the default configuration (`conf/default.uae` if present). The
  launcher should therefore always pass the machine explicitly.
- A positional `.lha` is WHDLoad; a positional `.lzx`/`.lzh` is treated as a packed **floppy**.
  Use `--autoload` for WHDLoad.
- Presets normally enable DF0 and DF1 only (`a500:3` and `a500:4` only DF0; a drive count of 1
  from a previously loaded default config is kept; src:cfgfile.cpp `buildin_default_prefs`,
  `bip_a500`). Set every drive that is used explicitly: `-s floppy1type=0 -s floppy2type=0 …`
  (`0` = 3.5" DD, `-1` = none; src:include/disk.h).
- Disk swapping during play: GUI (F12 → Floppy / Disk Swapper), input events
  "Insert next Disk Swapper slot in DF0:" etc. bindable in Custom Controls
  (src:inputevents.def `SPC_DISKSWAPPER_*`), or IPC `DISKSWAP <slot> <drive>`.
  Standalone Amiberry has **no `.m3u`** support (no match in src/).

**Exit codes.** A normal quit returns `0` (src:main.cpp `main()`, src:osdep/amiberry.cpp
`amiberry_main`). `--help` and an *unknown option* also exit `0` (via `usage()`).
`--download-whdboot`: `0` ok, `2` partial failure, `130` cancelled, `1` failed.
`--dump-config`: `1` if the config cannot be loaded. A crash shows as a signal / non-zero.
There is no exit code for "game failed to boot"; use `--log` output (e.g.
`WHDBooter - WARNING: No slave file found`) for diagnostics.

**Archives and image formats** (src:osdep/sysconfig.h, src:zfile.cpp, src:zfile_archive.cpp):

| Format | Amiberry opens directly? |
|---|---|
| ZIP, 7z, LHA/LZH, LZX, TAR | Yes (as archive volume) |
| gz, xz (single file, e.g. `game.adf.gz`) | Yes |
| ADF, ADZ, DMS, IPF, SCP, FDI, WRP, DSQ | Yes (IPF via bundled CAPSImage plugin, KryoFlux non-commercial licence) |
| HDF, CHD, ISO/CUE/CCD | Yes (HDF as hard drive, CD images for CD32/CDTV) |
| RAR | **No** (`A_RAR` disabled) |
| ISO containing ADFs / an ISO9660 file system as a container | **No** – launcher must extract |
| Nested (ZIP inside 7z etc.) | not verified – launcher should extract |

Inside an archive Amiberry picks the **first** disk image; the others only go to the recent
list (src:zfile_archive.cpp `archive_access_select`). A specific member is addressed as
`/path/game.zip/Disk2.adf` (path split after a `.zip/.7z/.lha/.lzh/.lzx/.tar/...` component,
src:zfile.cpp `openzip`). So a multi-disk ZIP can be used without extracting:
`-0 game.zip/Disk1.adf -1 game.zip/Disk2.adf`.

**Paths and environment** (wiki:Amiberry-directories):

- Linux defaults: `amiberry.conf` in `~/.config/amiberry/`; `conf`, `roms`, `floppies`, `lha`,
  `savestates`, `screenshots` in `~/Amiberry/`; `whdboot`, `controllers` in
  `~/.local/share/amiberry/`. Windows `%USERPROFILE%\Amiberry`, macOS `~/Documents/Amiberry`.
- Env overrides: Linux `AMIBERRY_HOME_DIR`, `AMIBERRY_CONFIG_DIR`, `AMIBERRY_DATA_DIR`,
  `AMIBERRY_PLUGINS_DIR`; macOS/Windows only `AMIBERRY_HOME_DIR`. `WHDBOOT_SAVE_DATA` moves
  WHDLoad saves (§4). Portable mode: empty `amiberry.portable` next to the executable
  (Windows/Linux). AppImage: directory `<image>.home` beside it becomes `$HOME`.
- `amiberry.conf` path keys: `rom_path`, `whdboot_path`, `config_path`, `savestate_dir`,
  `screenshot_dir`, `controllers_path`, `retroarch_config`, `base_content_path`,
  `relative_paths` (wiki:Amiberry.conf-options).

**IPC** (src:docs/ipc.md, wiki:IPC-Socket-support): built by default (`USE_IPC_SOCKET=ON`,
not on Android/App Store). Unix socket `$XDG_RUNTIME_DIR/amiberry.sock` (or
`/tmp/amiberry.sock`, then `amiberry_1..9.sock`), Windows pipe `\\.\pipe\amiberry`.
Tab-separated lines, replies `OK`/`ERROR`. Useful commands: `QUIT`, `PAUSE`, `RESUME`,
`RESET`, `INSERTFLOPPY <path> <drive>`, `DISKSWAP`, `SET_FLOPPY_SPEED`, `INSERTCD`,
`LOAD_WHDLOAD <lha-or-directory>`, `SAVESTATE <uss> <uae>`, `LOADSTATE`, `QUICKSAVE [slot]`,
`SCREENSHOT <png>`, `GET_STATUS`, `LOAD_CONFIG`. The docs call raw commands "controller
primitives, not a public automation API"; the stable interface is the separate MCP server.

## 3. `.uae` keys the launcher needs

Verified against src:cfgfile.cpp (writer/parser) and src:osdep/amiberry.cpp
(`amiberry.*` host keys). Easiest way to get a valid full file: build it once with
`amiberry --apply-preset a1200:1:1 -s … --dump-config > a1200.uae`.

| Area | Key = value | Meaning |
|---|---|---|
| ROM | `kickstart_rom_file=<path>` | Kickstart; presets pick it automatically from `rom_path` by CRC |
| ROM | `kickstart_ext_rom_file=<path>` | Extended ROM (CD32 `ext40060`, CDTV) |
| Chipset | `chipset=ocs\|ecs_agnus\|ecs_denise\|ecs\|aga` | |
| Chipset | `chipset_compatible=A500\|A500+\|A600\|A1200\|CD32\|CDTV\|…` | Board-level quirks |
| Video norm | `ntsc=true\|false` | 60 Hz NTSC / 50 Hz PAL |
| CPU | `cpu_model=68000…68060`, `cpu_24bit_addressing=true\|false`, `fpu_model=0\|68881\|68882\|68040` | |
| CPU speed | `cpu_speed=real\|max`, `cpu_multiplier=2\|4\|8` | `real` + multiplier 2 = 7 MHz A500, 4 = 14 MHz A1200 |
| Accuracy | `cycle_exact=true\|false` (shortcut), `cpu_cycle_exact`, `cpu_memory_cycle_exact`, `blitter_cycle_exact`, `cpu_compatible` | Cycle-exact needs `cpu_compatible=true` |
| Blitter | `immediate_blits=true`, `waiting_blits=disabled\|automatic` | "Wait for blitter" fixes some too-fast games (wiki:FAQ) |
| JIT | `cachesize=0` (off) or `16384` (16 MB), `comp_fpu=true` | Needs 68020+, not with cycle-exact or MMU (src:main.cpp `fixup_prefs`) |
| Memory | `chipmem_size=1\|2\|4` (512 KB units: 512 KB, 1 MB, 2 MB), `bogomem_size=2` (256 KB units, 512 KB slow), `fastmem_size=<MB>` (Z2, ≤8), `z3mem_size=<MB>` | |
| Floppy | `floppy0=<path>`…`floppy3`, `floppy0type=0` (3.5" DD, `-1` off), `nr_floppies`, `diskimage0=`…`diskimage19=` (swapper) | |
| Floppy speed | `floppy_speed=0\|100\|200\|400\|800` | `0` = turbo, "may break copy-protected software" (wiki:GUI-Floppy) |
| Screen | `gfx_fullscreen_amiga=false\|true\|fullwindow`, `gfx_width`, `gfx_height` | Full-window recommended (wiki:Amiberry.conf-options) |
| Centering | `gfx_center_horizontal=none\|simple\|smart`, `gfx_center_vertical=…` | |
| Crop | `amiberry.gfx_auto_crop=true`, `amiberry.gfx_manual_crop=true`, `amiberry.gfx_manual_crop_width/height`, `amiberry.gfx_horizontal_offset/vertical_offset` | WHDLoad DB fills these |
| Aspect/scaling | `amiberry.gfx_correct_aspect=1`, `amiberry.scaling_method=-1\|0\|1\|2` (auto, nearest, linear, integer), `gfx_linemode=none\|double\|scanlines…` | |
| Shader | `amiberry.shader=none` or a GLSL/`.glslp` path (e.g. `crt/crt-easymode-halation.glslp` in AmigaVision's config) | |
| Sound | `sound_output=none\|interrupts\|normal\|exact`, `sound_channels=stereo`, `sound_stereo_separation=0..10`, `sound_filter=off\|emulated\|on`, `sound_filter_type=standard\|enhanced` (A500/A1200), `sound_frequency=44100` | |
| Ports | `joyport0=mouse`, `joyport1=joy0`, `kbd1..kbd9` (keyboard layouts), `none`; `joyport1mode=` `""\|mouse\|djoy\|gamepad\|cd32joy\|…`; `joyport1autofire=none` | `joyN` = Nth joystick device in Amiberry's list (exact index order not verified; check with `--dump-config`) |
| Fallback | `joyportdefault0=kbd2` | Device used when the assigned controller is unplugged (wiki:GUI-Input) |
| Custom mapping | `joyport1_amiberry_custom_none_<button>=<event>`, `…_hotkey_<button>=…` | e.g. `joyport1_amiberry_custom_none_b=Joy2 Up`, `…_start=P` (from whdload_db) |
| Hotkeys | `amiberry.open_gui=F12`, `amiberry.quit_amiberry=<key>`, `amiberry.screenshot=<key>`, `amiberry.use_retroarch_quit/menu/reset=true` | Letters in upper case (wiki:GUI-Misc) |
| Hard drives | `filesystem2=rw,DH1:Games:/path,0` + `uaehf1=dir,rw,DH1:Games:/path,0` | Directory volume (access, device:volume:path, boot priority); WHDBooter writes both |
| Hardfile | `hardfile2=…`, `uaehf0=hdf,…` | Use `-W DH0:file.hdf` and copy the `--dump-config` result instead of hand-writing |
| CD32 | `cd32cd=true`, `cd32c2p=true`, `cd32nvram=true`, `cdimage0=<path>,image`, `joyport1mode=cd32joy` | |
| GUI | `use_gui=no` | |
| WHDLoad | `whdload_filename`, `whdload_slave`, `whdload_custom1..5`, `whdload_custom`, `whdload_exp_chip`, `whdload_quit_on_exit`, `whdload_showsplash`, `whdload_buttonwait`, `whdload_writecache` | Saved in per-game configs |

## 4. WHDLoad booting ("WHDBooter")

How it works (src:osdep/amiberry_whdbooter.cpp `whdload_auto_prefs`, wiki:WHDLoad-Auto-booting):

1. SHA1 of the archive is looked up in `<whdboot>/game-data/whdload_db.json`; fallback: archive
   file name without extension (last match wins from 8.4.2). No match → slaves are searched in
   the archive (or directory) and the A1200 preset is used.
2. If `<config_path>/<archive basename>.uae` exists, it is loaded **instead of** all automatic
   hardware setup (it must already contain the drive mounts; it is what "Save" in the GUI
   produces after a WHDLoad boot).
3. Machine: `AGA`/`CD32` in the file name or `chipset: aga` in the DB → A1200 preset (68020,
   KS 3.1, 2 MB chip) **+ 8 MB Fast**; otherwise, if a Kickstart 2.05 (A600) ROM is present →
   A600 preset with 8 MB Fast ("to make it likely that WHDLoad preload will cache everything");
   without A600 ROM → A1200 preset for everything. Presets are fully cycle-exact. `MT32` in the
   name enables Munt MIDI if MT-32 ROMs exist.
4. Drives: `DH0:` = `<whdboot>/tmp` (generated `S/startup-sequence`, links to `C/WHDLoad`,
   `C/host-quit`, `Devs/Kickstarts`), `DH1:Games` = **the archive itself, mounted read-only
   without extraction**, `DH2:Saves` = save-data folder, `DH3:` = `boot-data.zip`,
   `DH4:Libs` = downloaded libraries.
5. The startup-sequence runs
   `WHDLoad SLAVE="Games:<sub>/<slave>" PRELOAD NOREQ [NOWRITECACHE] [EXPCHIP] [CUSTOMn=v]
   [BUTTONWAIT] [SPLASHDELAY=0 CONFIGDELAY=0] SAVEPATH=Saves:Savegames/ SAVEDIR="<sub>"
   [DATA=…]`, then `host-quit` if "Quit on Exit" is on (closes Amiberry when the game is quit
   with WHDLoad's quit key, which is defined by the slave).
6. DB `hardware` values and `custom_controls` lines are applied; then `-s` options from the
   command line (if given after `--autoload`).

Folder layout `<whdboot>/` (default Linux `~/.local/share/amiberry/whdboot`):
`game-data/whdload_db.json` (+ `.bak`), `boot-data.zip`, `WHDLoad`, `JST` (optional),
`host-quit`, `Libs/`, `tmp/` (recreated per boot), `save-data/{Kickstarts,Savegames,Autoboots,Debugs}`.

**Writable storage.** Every boot deletes and recreates `<whdboot>/tmp` and links/copies the
Kickstarts into `save-data/Kickstarts`, so `<whdboot>` must be writable. Saves go to
`<save-data>/Savegames/<sub-path>/`; the environment variable **`WHDBOOT_SAVE_DATA`** moves
the save-data root (e.g. onto the USB stick); Kickstart links always stay in the internal
`<whdboot>/save-data` (src:osdep/amiberry.cpp `get_savedatapath`). Saves are written through a
host directory mount, so a FAT/exFAT stick works (Amiga attributes go to `.uaem` sidecars,
rel:v8.1.0).

**Game database** (wiki:Structure-of-the-whdload_db.json-file):

| Item | Fact |
|---|---|
| File | `whdload_db.json`, schema 2: `schema_version`, `source`, `generated`, `game_count`, `games[]`; legacy `whdload_db.xml` only used if JSON missing |
| Size | 11 397 entries on master (2026-12-15); 11 220 in 8.5.0 |
| Game fields | `filename`, `sha1`, `name`, `subpath`, `variant_uuid` (OpenRetro variant UUID), `slave_count`, `slave_default`, `slave_libraries`, `slaves[{filename, datapath, custom_fields[]}]`, `hardware{}`, `custom_controls[]`, `exp_chip` |
| `hardware` keys | `primary_control` (joystick/mouse), `port0/port1` (joy/mouse/cd32), `chipset` (aga), `cpu`, `clock` (7/14/25/28/max), `blitter`, `jit`, `cpu_24bitaddressing`, `cpu_compatible`, `cpu_exact`, `fast_ram`, `z3_ram`, `ntsc`, `screen_autoheight/width/height/centerh/centerv/offseth/offsetv`, `sprites` |
| Content stats (master) | AGA 949, NTSC 438, mouse games 1 154, CD32 pad 846–893, custom_controls 411, JIT **2** (Blobz, T-Zer0), cpu set 15, immediate blitter 101 |
| Origin | Base: HoraceAndTheSpider's Amiberry-XML-Builder (scans RetroPlay LHA packs, https://github.com/HoraceAndTheSpider/Amiberry-XML-Builder); overrides/snippets: https://github.com/BlitterStudio/amiberry-game-db, rebuilt daily 08:00 UTC |
| Updates | "Update WHDBooter files" / `--download-whdboot` fetch `https://raw.githubusercontent.com/BlitterStudio/amiberry-game-db/main/whdload_db.json` (fallback XML); also `https://db.amiberry.com/whdload_db.json`; a newer bundled copy replaces the user copy at startup (after 8.4.1) |
| Licence | amiberry-game-db repo: GPL-3.0 `LICENSE` file, but its README says "Database content: community-contributed … Tooling: MIT". XML-Builder has no licence file. **Unclear for redistribution** – read it from the Amiberry install or download it at runtime instead of shipping a copy |

**WHDLoad itself**: copyright Bert Jahn, "All rights reserved. Commercial use is only allowed with
an explicit, written permission by the author" (https://whdload.de/docs/en/copy.html). Since
**18.2 (2015-12-23)** WHDLoad no longer requests a key file and cannot be registered, i.e. it is
free to use (https://whdload.de/docs/History.html). Current package: WHDLoad 20.1 usr, 2026-10-13
(https://whdload.de/); the history page already lists 21.0 (2026-11-11). Amiberry downloads
`https://whdload.de/whdload/WHDLoad_usr.lha`.

What Amiberry ships vs downloads (8.5.0, rel:v8.5.0, src:packaging/licences/catalogue.json):

| Bundled | Downloaded on request (`--download-whdboot`) |
|---|---|
| `boot-data.zip` (AROS m68k C: commands and libraries, APL-1.1), `host-quit` (GPL-3), `kick31034.A1000.RTB`, `whdload_db.json`, folder skeleton | WHDLoad (whdload.de), SKick 3.46 `.RTB` files (Aminet, SHA-256 pinned), JST (Aminet, optional), XPK libraries, MMULib, `explode.library`, `medplayer.library` (Aminet) |

Kickstart ROMs needed for WHDLoad: 1.3 (`kick34005.A500`), 3.1 (`kick40068.A1200`), optional
2.05 (`kick37350.A600`); Amiberry identifies ROMs by CRC32 in `rom_path`, including Amiga Forever
`rom.key`-encrypted ones (wiki:Kickstart-ROMs-(BIOS), rel:v8.5.0).

## 5. Running Amiberry from a launcher

**Child process.** Start Amiberry, wait for exit, then reload state (save files, screenshots).
Amiberry is a full-screen SDL3 app; on Linux it may run on KMSDRM, X11 or Wayland
(`SDL_VIDEO_DRIVER=kmsdrm,wayland,x11` per wiki:FAQ). Under KMSDRM or X11 without a window
manager it uses one shared window for GUI and emulation (src:osdep/amiberry_gfx.cpp
`detect_no_wm`, override `AMIBERRY_NO_WM`).

**Quitting back to the launcher** (none of these is on by default except F12 → GUI → Quit):

| Way | Setting |
|---|---|
| Keyboard quit key | `default_quit_key` in `amiberry.conf` (**empty by default**) or `amiberry.quit_amiberry` per config |
| Gamepad | Amiberry controller file `<controllers_path>/<SDL device name>.controller` with `hotkey_button=` and `quit_button=` (SDL3 button numbers; default none), or RetroArch autoconfig `.cfg` with `input_enable_hotkey_btn` + `input_exit_emulator_btn` (`default_retroarch_quit=yes` by default) (src:osdep/amiberry.cpp `save_controller_mapping_to_file`, wiki:RetroArch-Commands) |
| GUI | F12 (`default_open_gui_key`) → Quit button |
| WHDLoad | `default_whd_quit_on_exit=yes`: quitting the game with WHDLoad's quit key closes Amiberry via `host-quit` |
| From the launcher | IPC `QUIT`, or SIGTERM (not verified how gracefully) |

**Raspberry Pi KMSDRM.** Only one process can be DRM master of a card, so the launcher must give
up the display before spawning Amiberry and take it back afterwards. RetroPie's EmulationStation
does exactly that: before `runSystemCommand` it deinitialises audio, input and the window
(`SDL_DestroyWindow` + `SDL_Quit`) and re-inits all after the emulator exits
(https://github.com/RetroPie/EmulationStation/blob/master/es-app/src/FileData.cpp,
`es-core/src/renderers/Renderer.cpp`). Amiberry has no code to steal or share DRM master
(no `drmSetMaster` in src/). Under a Wayland/X11 desktop (Raspberry Pi OS default) both are
normal clients; the launcher can keep its window.

**Other front-ends:**

| Front-end | How it starts Amiberry |
|---|---|
| RetroPie | Pins old Amiberry v5.7.x. Wrapper: `.lha/.cue/.chd` → `--autoload`; archives are extracted by RetroPie itself for `.adf .adz .dms .ipf`, up to 4 disks → `-0..-3`, sibling `…Disk*` files found by name; per-game `<rom>.uae` next to the ROM or in `conf/`; else `--model A500/A500P/A1200/CD32/CDTV` guessed from `ECS/AGA/CD32/CDTV` in the name; always `-G` (https://github.com/RetroPie/RetroPie-Setup/blob/master/scriptmodules/emulators/amiberry.sh, `uae4arm/uae4arm.sh`) |
| ES-DE | `%EMULATOR_AMIBERRY% %INJECT%=%BASENAME%.commands %ROM%` (positional file; optional `<game>.commands` file injects extra args); CD32: `--model CD32 --autoload %ROM%`; finds `amiberry` or the Flatpak (https://gitlab.com/es-de/emulationstation-de/-/raw/master/resources/systems/linux/es_systems.xml, `es_find_rules.xml`) |
| AmigaVision (MIT) | One `.uae` + big HDF; the game menu runs **inside** the emulated Amiga; launched once, auto-starts via `default.uae` (https://github.com/amigavision/AmigaVision `content/distro_emulators/Amiberry/`) |
| Pimiga | Raspberry Pi OS image that boots straight into Amiberry with a Workbench environment (https://www.linux-magazine.com/Issues/2026/307/Pimiga-5); details not verified |
| Amiberry GUI | Quickstart / WHDLoad panel / Configurations with categories; drag & drop |

**Do not duplicate** (Amiberry already does it): WHDLoad boot (startup-sequence, mounts,
Kickstart links, slave selection, DB lookup, CUSTOM options, PRELOAD), ROM detection by CRC and
preset ROM choice, reading ZIP/7z/LHA/LZX/gz/xz and DMS/ADZ/IPF, disk swapper, CD32/CDTV
detection for CD images, controller mapping (SDL GameControllerDB, RetroArch cfgs), save
states, screenshots, `.rp9` packages, WHDLoad/DB download. The launcher must still: extract
from ISO and RAR, pick and order disk images, choose the machine for floppy games, provide
quit hotkeys, and keep its own per-game overrides.

## 6. Per-game settings

Typical setting sets (Quickstart presets, src:osdep/settings/settings_presets.cpp,
src:cfgfile.cpp `bip_*`, `set_68000_compa`, `set_68020_compa`):

| Set | Preset | Use for |
|---|---|---|
| A500: KS 1.3, OCS, 68000 7 MHz, 512 KB chip + 512 KB slow | `a500:0:<c>` ("most common") | Default for OCS floppy games |
| A500+ KS 2.04 ECS / A600 KS 2.05 ECS | `a500plus:0`, `a600:0` (`a600:3` = +8 MB fast) | ECS games, games needing KS 2.x, WHDLoad non-AGA |
| A1200: KS 3.1, AGA, 68020 14 MHz, 2 MB chip | `a1200:0` (none), `a1200:1` (+4 MB fast), WHDBooter uses +8 MB | AGA games |
| A1200 fast | `a1200:<cfg>:4` (JIT) or `:3` (fastest interpreter) | 3D/CPU-heavy AGA games |
| CD32 | `cd32:0`; CD autoload uses config 3 = CD32 + 8 MB fast | CD32 discs |
| CDTV | `cdtv:0` | CDTV discs (name contains `CDTV`) |

Compatibility levels: `0` cycle-exact CPU+memory+blitter, `1` approximate ("Good", Amiberry's
GUI recommends it "on slow systems (e.g. Raspberry Pi 4)", src:osdep/imgui/quickstart.cpp),
`2` less compatible, `3` fastest CPU (`cpu_speed=max`, 32-bit addressing), `4` JIT. Default
`default_quickstart_compatibility=0`.

**JIT** breaks or is unavailable when: CPU is 68000/68010; cycle-exact or memory cycle-exact is
on; MMU is used (src:main.cpp `fixup_prefs`). WHDBooter turns JIT on only if the DB says so (2 of
11 397 games), which signals that typical games, including AGA games, should run **without** JIT.
Use JIT for CPU-bound titles (3D games, Workbench/RTG). Which specific games break with JIT:
not verified; keep JIT as a per-game opt-in.

**Choosing automatically:**

1. WHDLoad archive: let Amiberry decide (SHA1/name lookup). The launcher can read the same
   `whdload_db.json` for display (name, AGA, NTSC, mouse vs joystick, CD32 pad, custom controls).
2. File-name tags: Amiberry itself checks `AGA`, `CD32`, `MT32` (WHDLoad) and `CDTV`, `CD32`, `MT32`
   (CD images). RetroPlay WHDLoad names use `_AGA`, `_CD32`, `_NTSC`, `_<lang>` suffixes; TOSEC
   floppy names use flags like `(AGA)`, `(ECS)`, `(NTSC)`. RetroPie maps `ECS`→A500+, `AGA`→A1200.
3. Metadata (OpenRetro via `variant_uuid`, Hall of Light etc.: chipset, Kickstart requirement):
   use when present.
4. Fallback ladder for floppy games: A500 KS 1.3 → A600 KS 2.05 → A1200 KS 3.1; store the one
   that worked as a per-game override.

**"Can the floppy be loaded without delay / installed on hard drive?"**

- **HD install possible** = a WHDLoad install exists: match the title in `whdload_db.json`
  (RetroPlay packs) or the install list on whdload.de (`https://whdload.de/games/<Name>.html`).
  If the user has the `.lha`, prefer it over ADFs (no disk swapping, saves via SAVEPATH).
- **Load without delay** = turbo floppy (`floppy_speed=0`) works. Amiberry only warns that turbo
  "may break copy-protected software" (wiki:GUI-Floppy); there is no per-game data. IPF images
  are usually copy-protected originals. A game-by-game answer can only come from testing; record
  it as a per-game flag. WHDLoad games always load "without delay" (PRELOAD into 8 MB fast RAM).

## 7. Save states and screenshots

| Item | Fact |
|---|---|
| Save state file | `<savestate_dir>/<name>.uss` (slot 0) or `<name>-<n>.uss` (slots 1–14); `<name>` = DF0 image name, else CD image, else WHDLoad archive, else config name (src:osdep/amiberry_gui.cpp `gui_update`, src:osdep/amiberry.cpp `current_content_name`) |
| Thumbnail | Saved with each state as `<screenshot_dir>/<name>[-<n>].png` |
| Default dirs | Linux `~/Amiberry/savestates`, `~/Amiberry/screenshots` (wiki:Amiberry-directories); set via `savestate_dir`, `screenshot_dir` |
| Restore | `--statefile <file>` or positional `<file>.uss`; companion config via IPC `SAVESTATE <uss> <uae>` |
| Save/load during play | GUI Savestates panel; IPC `QUICKSAVE/QUICKLOAD`; gamepad `save_state_button/load_state_button` in `.controller` files |
| Screenshot key | `default_screenshot_key` / `amiberry.screenshot` (**empty by default**). PNG in screenshot dir, named like the state name, `_1`, `_2` on collision (wiki:GUI-Misc) |
| Programmatic | IPC `SCREENSHOT <path>`; `-s headless=true -G` renders without window (pictures from 8.6.0) |

Screenshots taken by the user (or a state thumbnail) can serve as "own screenshots" of a game;
they are captured at native Amiga resolution after crop, not as box art.

## 8. Performance (Pi 4 / Pi 5) and THEA1200

- Raspberry Pi needs a **64-bit OS** for Amiberry 8.x; Pi 3 or 32-bit OS → Amiberry-Lite.
- Pi 4 (and older) is detected as "slow SBC" via device tree model; on first run Amiberry
  enables resolution autoswitch (lossless lores output) but keeps cycle-exact accuracy. **Pi 5 is
  deliberately not in the slow list** (src:osdep/host_detect.cpp, rel:v8.2.0).
- Builds are tuned `-mtune=cortex-a72` (Pi 4) on generic ARMv8-A (src:cmake/StandardProjectSettings.cmake).
- Pi 4: zero-copy dma-buf frames, faster line drawing (rel:v8.4.0); `master` adds faster
  cycle-exact AGA rendering (#2874, unreleased).
- 68020+ at "fastest" speed (incl. JIT) runs the CPU on its own thread when ≥2 cores; 68000 and
  cycle-exact stay single-threaded (src:docs/cpu-threading.md). Denise rendering is
  multi-threaded by default (`default_multithreaded_denise=yes`).
- A 4K TV can make the Pi output 4K@30 Hz → half speed; force 1080p60 (wiki:FAQ).
- Heavy CRT shaders are allow-listed for Pi 5 V3D 7.x, not Pi 4 (src:osdep/crt_gpu_allowlist.h);
  use `amiberry.shader=none` on Pi 4.
- Measured FPS/CPU usage for AGA with/without JIT on Pi 4/5: **not verified** (no current
  benchmark found).
- **THEA1200**: Retro Games Ltd's A1200 replica runs "a modified version of the Amiberry emulator"
  on an Arm64 Linux SoC (The Register, 2025-11-14,
  https://www.theregister.com/2025/11/14/thea1200_fullsize_amiga_replica/). Its own Media Access
  loads `.lha .adf .hdf .vhf .iso .cue .m3u` from an exFAT/FAT32 (MBR) stick prepared with the
  "THEA1200 WHDLoad Package"; Workbench 3.1 is included
  (https://retrogames.biz/support/thea1200/whdload/). Whether third-party Linux programs can run
  there or can start its Amiberry: **not verified** (no documentation found). On THEA1200 the
  launcher can only (a) prepare a stick layout Media Access understands, or (b) run inside the
  emulated Workbench.

## Recommendations for the launcher

**Amiberry installation and environment**

1. Require Amiberry **≥ 8.5.0**; check `amiberry --version`. Pi OS 64-bit: APT repo
   `packages.amiberry.com`; other Linux: AppImage (with `.home` dir for portability) or distro
   package; Windows: portable zip; macOS: DMG/Homebrew. Never link Amiberry code into the
   launcher (GPL); talk to it via command line and IPC only.
2. Give Amiberry a **launcher-owned host config**: `-o amiberry_config=<launcher dir>/amiberry.conf`
   containing at least `update_check=0`, `default_quit_key=<key>`, `default_fullscreen_mode=2`,
   `default_whd_quit_on_exit=yes`, `default_whd_showsplash=no`, `rom_path=<ROM folder>`,
   `whdboot_path=<writable dir>`, `savestate_dir`/`screenshot_dir`/`config_path` pointing to
   the launcher's per-stick data folder. (Amiberry rewrites this file on exit; keep it
   launcher-owned so the user's own Amiberry setup is untouched.)
3. Set `WHDBOOT_SAVE_DATA=<stick>/…/whdload-saves` so WHDLoad saves live on the stick.
4. On first use (with user consent, needs network): run `amiberry -o amiberry_config=… --download-whdboot`
   and check exit code 0/2/1. Don't ship WHDLoad or the game DB ourselves.
5. Write a `.controller` file (or RetroArch cfg) for the user's gamepad with `hotkey_button`
   + `quit_button` (e.g. Select+Start) so a gamepad-only user can always get back.
6. On KMSDRM: destroy the launcher's window, quit SDL video/audio and release input grabs
   before spawning; re-init after the child exits (EmulationStation pattern).

**Command line per game type** (overrides last, `-G` last):

| Game type | Command |
|---|---|
| WHDLoad `.lha` | `amiberry -o amiberry_config=C --autoload Game.lha [-s k=v …] -G` |
| WHDLoad `.lzh/.lzx` | 8.6.0+: same as `.lha`; 8.5.0: unsupported on the command line (only GUI/IPC) |
| WHDLoad inside ZIP/7z/ISO | extract the `.lha` to the cache, then as above |
| ADF/ADZ/DMS/IPF (1–4 disks) | `amiberry -o amiberry_config=C --apply-preset a500:0:1 -0 d1.adf [-s floppy1type=0 -1 d2.adf] -diskswapper=d1.adf,d2.adf,… -s floppy_speed=<n> [-s k=v …] -G` (DF0 only plus swapper is the safest default; extra drives only for games that use them) |
| Disks inside ZIP/7z | same, with member paths `game.zip/Disk1.adf` |
| Disks inside RAR/ISO | extract to cache, then as above |
| AGA floppy game | `--apply-preset a1200:1:1` instead of `a500:0:1` |
| HDF | `--apply-preset a1200:1:1 -W DH0:game.hdf -G` (A500 HDF: `a600:3:1`) |
| CD32 `.cue/.iso/.chd` | `amiberry -o amiberry_config=C --autoload game.cue -G` (CD32 + 8 MB) |
| CDTV | as CD32; file name must contain `CDTV`, or `--apply-preset cdtv:0 --cdimage x.iso -G` |
| Resume | add `--statefile <name>.uss` |

**Default config per machine type** (launcher passes preset + overrides; values from §3/§6):

```
# OCS/ECS floppy game (A500)
--apply-preset a500:0:1          # KS1.3 OCS 68000, 512K chip + 512K slow, "Good" compatibility
-s floppy_speed=800              # 0 (turbo) after the game is known to work; 100 for IPF
-s gfx_fullscreen_amiga=fullwindow -s amiberry.gfx_auto_crop=true -s amiberry.gfx_correct_aspect=1
-s joyport0=mouse -s joyport1=joy0
-s sound_filter=emulated -s sound_filter_type=standard -s sound_stereo_separation=7
# ECS / KS 2.x game:      --apply-preset a600:0:1   (A600 KS2.05 ECS)
# AGA game (A1200):       --apply-preset a1200:1:1 -s fastmem_size=8 -s sound_filter_type=enhanced
# AGA CPU-heavy (opt-in): --apply-preset a1200:1:4  (JIT, 32-bit addressing)
# NTSC game:              -s ntsc=true
# CD32 pad game:          -s joyport1mode=cd32joy
```

On Pi 4 use compatibility `1`; on Pi 5 and desktop `0` (cycle-exact) is the more accurate
default. Verify each template once with `--dump-config` at install time (it also shows which ROM
was picked) and show a clear "Kickstart missing → Amiga Forever" message when no ROM matches.

**Per-game data to keep next to the game** (on the stick, survives database loss):

- The original files unchanged (`.lha`, ADF set, archive) – Amiberry reads them in place.
- `<game>.arl.json` (launcher metadata): machine preset, list of `-s key=value` overrides,
  disk order, flags `turbo_ok`, `jit_ok`, controls description.
- Optional `<game>.uae` for users who tuned a game in Amiberry's GUI (load with `-f`; for
  WHDLoad copy it to `config_path` under the archive's base name, because only that name is
  picked up).
- `savestates/`, `screenshots/` per stick (point `savestate_dir`/`screenshot_dir` there) and
  WHDLoad saves via `WHDBOOT_SAVE_DATA`.
- Don't copy Kickstarts next to games; keep one ROM folder (`rom_path`).
