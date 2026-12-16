# THEA1200: how ARL can run on the device

Research date: 2026-12-16 (device shipped 2026-12-15). Builds on `platforms.md` §1, §2, §5 and `rust-option.md`; facts already there are not repeated.
Scope: public, user-facing features and public reports only. Firmware files, debug interfaces (UART/FEL) and exploits are out of scope.
Requirement (clarified): ARL starts from the USB stick and leaves no trace on the device; nothing is written to firmware or internal storage.

## 1. Newest public information

| Item | Fact | Source |
|---|---|---|
| Firmware | v1.0.3. Update download "temporarily disabled" after "a few reports from users having difficulty applying the recent firmware update" | https://retrogames.biz/support/thea1200/upgrade/ |
| New support pages | "How to bypass THEA1200 factory test" (special update file on the stick root, installed by holding power 10 s), "Bonus USB game pack", "ZZAP Amiga – THEA1200 Edition" | https://retrogames.biz/support/thea1200/ |
| Shell access | Documented: Workbench → `System → System → Shell`; `lha x dh2:…` works; `dh2:` = Workbench stick ("USB Fixed"), `dh3:` = second stick ("USB Removable") | https://retrogames.biz/support/thea1200/thea1200-tools/ |
| GPL source | **Not published.** github.com/retro-games-ltd: newest push is `SDL-mirror` (2025-08-29); no THEA1200 repo (checked 2026-12-16). Manual and legal page contain no GPL notice or written offer. For THEA500 RGL published its Amiberry fork on 2022-04-13, a few weeks after launch | https://github.com/retro-games-ltd ; https://retrogames.biz/legal/ |
| A500 Mini hacks on THEA1200 | Amigatronics (2026-12-12), Dan Wood review: "the packs created for the A500 Mini, such as Pandory or Aminimiga, didn't work for Dan on the THEA1200 … he only got as far as an AmigaDOS window." AmigaOS 3.2 "runs … without a hitch" | https://en.amigatronics.com/2026/12/12/dan-wood-thea1200-review-greaseweazle-floppy/ |
| Amiga Game Selector v3.1 for THEA1200 (2026-12-14) | Runs as an `.hdf` chosen in Media Access, with pre-made `.cfg` files on the stick (details in §3). Release notes: AGS changes emulator settings with `uae-configuration`, and "Retrogames … have broken this feature to get their own configuration tool working"; the author is "in contact with the CTO of Retrogames"; "Retrogames completely support homebrew systems". Amiberry's own GUI can be opened with a hotkey set in the config ("Ctrl+F9") | https://ftp2.grandis.nu/turran/FTP/Misc/A500%20Mini/AGS/AGS_A1200/ (`Installation.txt`, `Release Notes.txt`; only these text files were read) |
| Native code, forum | Amigaworld (2026-11-18) quotes an EAB post: the paid Amiberry 3D pack needs Amiberry ≥ 8.4.0 and "Allow native code"; "TheA1200 needs the amiberry lite which is not supported by this package" (claim, not verified) | https://amigaworld.net/modules/newbb/viewtopic.php?topic_id=46006&forum=17 |
| thec64community | THEA1200 threads have no reports on running own native software yet | https://thec64community.online/thread/1863/retro-games-thea1200 |
| Not reachable | EAB (bot block), Reddit (not accessible to our tools); a1k.org gave no relevant result → **not verified** | — |

No public report shows `host-run` or any other native program running on THEA1200.

## 2. Amiberry "Native Code" and Host-Tools

**The option.** Amiberry GUI → Misc → "Allow native code"; config key `native_code=true` (`src/cfgfile.cpp`). Wiki: "Permits execution of native host code … Several host integration features … are gated behind this option" (https://github.com/BlitterStudio/amiberry/wiki/GUI-Misc). In current Amiberry, uaelib traps 88–92, 94, 95 and 97 (host execution, pipe and terminal sessions) return "denied" when it is off; traps 0–15 (incl. 13 quit), 81/82 (config), 85 (Amiga→host path) and 96 (host platform) are not gated (`src/uaelib.cpp`). Since Amiberry 5.0 the key is `native_code`; RGL's THEA500 fork (Amiberry 3.3) used `amiberry.allow_host_run` (checked in tags v5.0, v5.3, v5.5 and `redquark-v3_3`).

**Host-Tools** v2.10 (2026-11-20, GPL-3): https://github.com/BlitterStudio/host-tools/releases/tag/v2.10 (`Host-Tools-2.10.lha`, SHA-256 `42ab3b14…54e9ea`). Archive layout: `Host-Tools/C/host-run`, `host-quit`, `host-config`, `host-path`, … plus `Install`.

| Command | Needs | Behaviour (from source, `src/host-run.c`, `src/host_launch.h`) |
|---|---|---|
| `host-run <cmd> [args]` | Native Code | Amiga paths in args (e.g. `DH2:x.sh`) become host paths via trap 85. Tries a pipe session (checks the command exists, starts it detached, output discarded); falls back to trap 88 (`system("… &")`). |
| `host-quit` | `uae.resource` only | Quits the emulator (trap 13), like RGL's own `AmiQuit` |
| `host-config get/set` | `uae.resource` only | Reads/changes running options via traps 81/82 (the mechanism `uae-configuration` uses, which AGS reports as broken on THEA1200) |

Correction to `platforms.md`: `host-run` returns **2 only if `uae.resource` is missing**. With Native Code off it still finds `uae.resource`, the fallback trap 88 returns 0, and it prints `Failed to run on host: <cmd>` with return code **10**.

**Can a stick-side config set it?** In upstream Amiberry any `.uae` can set `native_code=true`, and the WHDLoad booter loads `<conf dir>/<GameName>.uae` instead of the database defaults (wiki WHDLoad-Auto-booting). The conf dir is Amiberry's own config folder, not the stick. On THEA1200 the per-program settings are `.cfg` files on the stick (AGS), but their format, location and whether RGL's build honours `native_code` are **not verified**. No public report says THEA1200 honours it.

**THEA500 Mini precedent (one paragraph).** RGL's published THEA500 source shows the documented option never worked there: commit `c800f21` (2022-05-16, "Adds ADF disk swapping and m3u playlist support", the firmware 1.1.1 feature set) wraps both the host-run trap and `system()` in `#if !defined REDQUARK`, and `ExecuteNativeCode` is `#if 0` (https://github.com/retro-games-ltd/redquark-amiberry-rb/commit/c800f21f101bcc657642317e90afc15d6ae997b6). Pandory500 therefore did not use it: its README says it "exploits a hidden-feature of the A500 amiberry emulator" via a closed-source `host-rum` binary, to be released "if/when the firmware exploit is closed" (https://github.com/TeamPandory/pandory500). Community `host-run` use came only after replacing the emulator (Pandory ships Amiberry 5.3/5.6.1). So `platforms.md`'s inference ("very likely Amiberry's `native_code`") is wrong, and the THEA500 route is an exploit, out of scope for ARL.

## 3. Starting from the stick: what the device does

| Question | Answer | Source |
|---|---|---|
| Boot mode | Device setting `Options → Device options → Boot mode` (Carousel or Workbench), stored on the device. No documented way to choose it from the stick. Without changing it: `Options → Switch to Workbench mode` each time | https://retrogames.biz/support/thea1200/workbench/ ; manual p. 13–14 |
| Workbench images | Two images ("System" and "Work") deployed to the stick on first Workbench start; RGL explicitly allows "multiple Workbench environments on multiple USB sticks", "different Workbench versions", "different sized … images", use "with an emulator on a PC". Device looks for Workbench on the stick nearest the HDMI socket first, else deploys there. File names and format **not verified** (likely FFS hardfiles) | same |
| Stick root inside Workbench | `DH2:` shows the stick's files (RGL installs `THEA1200-tools.lha` from it), so it is a directory mount, not an image | thea1200-tools page |
| What stays on the device | Boot mode (only if changed). Per-program settings and save slots of user programs live on the stick (manual p. 16: factory reset does not touch them). Where "Workbench settings" (model/CPU/RAM) are stored, and whether a recent-items list is kept: **not verified** | manual p. 15–16 |
| Precedent: AGS v3.1 for THEA1200 | Stick (exFAT) holds `AGS/` (the `.hdf`) and `THEA1200/` (RGL's package), plus pre-made `.cfg` config files (location not stated; backups in `.Backup`). User opens the `AGS` folder in Media Access, selects the `.hdf` and presses Home. Not automatic, no Boot-mode change, no native code mentioned. Pressing Menu on the entry "will break the config and all you will see is a Workbench 1.3 kickstart screen" | AGS `Installation.txt` above |
| Startup inside the image | AGS's image boots via its own `S:Startup-Sequence` → `S:User-Startup` → `S:AGS-Stuff`, toggled by `ENVARC:BOOT` (`setenv BOOT AGS`). Pure AmigaDOS | https://github.com/MrV2K/Amiga-Game-Selector (`Workbench/S/`, `AGS/Scripts/Boot_AGS`) |

A user-supplied, licensed OS image also works (AmigaOS 3.2 runs, §1). So "insert stick → launcher" works today only as: (a) Boot mode = Workbench + a hook in the stick's System image, or (b) one selection in Media Access (AGS style). Both are official mechanisms. ARL must never ship Workbench/AmigaOS files: it modifies the image the device deployed (one Installer run inside Workbench, like RGL's THEA1200-tools, or from the PC with an FFS crate such as `amiga-ffs`/`fs-amiga`, quality not verified). An AGS-style `.hdf` without Workbench boots only with Kickstart ROM contents: no RTG driver, no datatypes, AGA screens only.

## 4. Workbench route: ARL as an Amiga program

Environment: Workbench 3.1, A1200 preset 68020 14 MHz / 10 MB (A4000 preset 68040 25 MHz), JIT switch in System Manager, RTG 1280×720 via RGL's own driver (API: P96 or CGX, **not verified**).

| Toolchain | State (2026-12) | Link |
|---|---|---|
| C/C++: `m68k-amigaos-gcc` | Active (push 2026-12-16), continuation of bebbo's amiga-gcc; hunk binutils, libnix/newlib/clib2, NDK, vbcc/vasm/vlink, zlib/libpng/freetype | https://github.com/AmigaPorts/m68k-amigaos-gcc |
| C/C++: Bartman's toolchain | GCC 15.2 + elf2hunk, VS Code debugging/profiling in WinUAE | https://github.com/BartmanAbyss/vscode-amiga-debug |
| Rust (rustc/LLVM) | Only tier-3 `m68k-unknown-none-elf` / `m68k-unknown-linux-gnu`; no AmigaOS target; nightly + `build-std` (core/alloc, no std). `amiga-sys` 0.0.3 (2026-07): NDK bindings, "likely … crash or simply refuse to compile" because of LLVM m68k bugs; `grahambates/amiga-rust`: example via custom target JSON + Bartman's linker | https://doc.rust-lang.org/rustc/platform-support.html ; https://github.com/retrokp/amiga-sys ; https://github.com/grahambates/amiga-rust |
| Rust (other) | gccrs in m68k-amigaos-gcc: "cannot build core or std yet". LLVM fork `clang-retro/llvm` merged an `m68k-unknown-amigaos` triple with hunk output (PR #19, 2026-11-02), C only | `examples/rust/hello.rs` in AmigaPorts repo; https://github.com/clang-retro/llvm/pull/19 |
| Free Pascal | m68k-amiga supported again since FPC 3.0; cross-compiling recommended | https://wiki.freepascal.org/Amiga |

What such a program could do:

- **Files:** read the stick through `DH2:`/`DH3:` (catalog, covers, games prepared by Rust ARL on a PC/Pi).
- **Covers:** WB 3.1's datatypes (V40) load ILBM and remap to ≤ 8-bit; PNG/JPEG need third-party datatypes and are slow on a 68020. Better: ARL on the PC pre-converts covers (e.g. to ILBM; Rust crate `format198x-commodore-amiga-ilbm` encodes it) and the front end only blits them.
- **Network:** none. THEA1200 lists no Wi-Fi/Ethernet; Amiberry's `bsdsocket.library` emulation needs a host network. Online sources only work on the PC/Pi side (**not verified** whether USB network adapters work at all).
- **Starting games:** WHDLoad from Workbench (RGL's package already has `THEA1200/whdboot/WHDLoad`; `lha` is present to unpack to `RAM:`; quit key returns to the front end). THEA1200 applies its own display/crop settings while an AGA game started from Workbench runs (manual p. 29). Whether RGL's WHDLoad copy runs outside its booter: **not verified**.
- **Speed:** a C list/grid UI with pre-scaled images is fine on a 68020 with JIT (not measured).
- **Shared Rust logic:** practically none as code today (no std, buggy LLVM m68k backend). Share data instead: `arl-core` defines a small stick catalog format (titles, paths, cover files, launch lines) that both the Rust ARL and a ~2–5k-line C front end read.

## 5. Consequences for ARL's build if the native route works

| Topic | Consequence |
|---|---|
| Target | armhf userland (as THEA500) → `armv7-unknown-linux-gnueabihf`; aarch64 → `aarch64-unknown-linux-gnu`. Decide from the probe (`getconf LONG_BIT`, `/lib/ld-linux*`), not from `uname -m` (THEA500: aarch64 kernel, armhf userland) |
| glibc | `cargo zigbuild --target <triple>.<probed glibc>` (default 2.17 until known) |
| Display | SDL2 via `dlopen` of the device's own `libSDL2` (Mali fbdev; RGL's SDL fork has a 2.0.10 Mali branch). SDL3 has no Mali-fbdev driver → not usable there. RGL's front end holds the framebuffer; how to hand it over: **not verified**, no documented interface |
| Stick-only | Binary, libs and all writable state (DB, cache, config: set `HOME`/`XDG_*`) on the stick; nothing in `/`, `/home`, `/etc`. exFAT has no exec bits; start via `sh`/the loader (noexec mount: **not verified**) |
| Starting games | (a) RGL's emulator binary: name and command line undocumented (**not verified**). (b) Amiberry-Lite v5.9.7 (2026-11-28) ships armhf zips for Debian bullseye/bookworm/trixie, linked against Debian's SDL2 (no Mali fbdev, inference); a Mali-fbdev build would be our own, run from the stick (**not verified**) |
| Start/return | Stick's `User-Startup` → `host-run sh DH2:ARL/start.sh`, then `host-quit` to free the display; what RGL's supervisor does after the emulator quits: **not verified** |

## 6. Test for the user: do Host-Tools work on THEA1200?

Read-only on the device. Writes go only to `RAM:` (gone at power-off) and three text files on the stick root.

**Preparation on a PC**
1. Use the stick that already holds THEA1200's Workbench (start Workbench mode once if not).
2. Download `Host-Tools-2.10.lha` and `.sha256` from https://github.com/BlitterStudio/host-tools/releases/tag/v2.10, check the hash, copy the `.lha` to the stick root.
3. Create `arl-probe.sh` in the stick root with this content (every line ends in ` #` so Windows line endings do no harm):

```sh
o="$(dirname "$0")/arl-probe.txt" #
r() { echo "===== $*"; sh -c "$*" 2>&1; } #
{ #
echo "script: $0" #
r uname -a #
r cat /proc/cpuinfo #
r getconf LONG_BIT #
r getconf GNU_LIBC_VERSION #
r ls -l /lib/ld-linux* #
r head -n 3 /proc/meminfo #
r ls -l /usr/lib/libSDL* /usr/lib/*/libSDL* #
r ls -l /dev/fb0 /dev/mali /dev/mali0 /dev/dri #
r ls /sys/class/net #
r cat /proc/mounts #
r ps #
} > "$o" 2>&1 #
sync #
```

**On the THEA1200** (Workbench mode → `System → System → Shell`; type each line, `Echo "RC=$RC"` shows the last return code):

```
cd RAM:
lha x DH2:Host-Tools-2.10.lha
cd RAM:Host-Tools/C
host-config >DH2:arl-config.txt get *
Echo "RC=$RC"
host-run sh DH2:arl-probe.sh
Echo "RC=$RC"
Wait 5
Type DH2:arl-probe.txt
Type >DH2:arl-wb.txt S:Startup-Sequence
```

**Reading the result** (`host-run`):

| Output | RC | Meaning |
|---|---|---|
| `UAEResource not found!` | 2 | No `uae.resource`: no Host-Tools at all |
| `native path translation failed: DH2:arl-probe.sh` | 10 | `DH2:` is not host-visible; repeat with the files on a second stick (`DH3:`) |
| `Failed to run on host: sh` | 10 | Host execution refused (Native Code off or removed, as on THEA500) → route closed |
| `Command not found on host` | 10 | Pipe sessions work but there is no `sh` |
| nothing | 0 | Started. Proof is `arl-probe.txt` on the stick; without it the result is negative |

`arl-config.txt` shows whether `host-config` works (AGS says RGL changed this path) and the value of `native_code`. `arl-wb.txt` shows whether RGL's Workbench runs `S:User-Startup` (needed for §3). Then hold HOME, shut down, read the files on the PC and send them back.
If the result is negative, stop there. Whether to try `native_code=true` in a stick-side `.cfg` (AGS-style) is the user's decision; it uses an Amiberry option RGL does not document. Asking RGL support directly (as the AGS author did) is the cleaner way.

## 7. Recommendation (ranked)

1. **Run the test in §6 now** (15 minutes, no risk). It decides between Route A and Route B.
2. **Route A: native ARL via Workbench boot (only if `host-run` works).** Stick carries ARL (Rust, armhf/aarch64) and a one-line hook in the device-deployed System image's `S:User-Startup`. With Boot mode = Workbench (one device setting, the only thing left after removing the stick) power-on starts ARL; otherwise one menu step. This is the only route to the real Rust ARL on the device without exploits. Open: display hand-over, emulator for games (§5).
3. **Route B: Amiga-side ARL front end (fallback, fully official).** Same hook starts a small C program from `DH2:ARL/` that reads a catalog written by Rust ARL on a PC/Pi and starts games with WHDLoad. Satisfies "stick only, boots into a launcher" today, but is a second program with no network. Prefer the Workbench image over an AGS-style `.hdf` (RTG 1280×720, datatypes, stick access).
4. **Route C: AGS-style `.hdf` in Media Access.** No Boot-mode change, but one selection each time, AGA screens only, and per-program `.cfg` handling is fragile (Menu button overwrites it).
5. **Always: stick preparation** for RGL's Media Access (`platforms.md` route D). Useful in every case.

Do not pursue: Pandory-style exploits, firmware-update files, UART/FEL (out of scope; Pandory packs fail on THEA1200 anyway).

## 8. Open questions

1. Does `host-run` work, and does RGL's build honour `native_code` from a stick-side `.cfg`? (test §6)
2. Userland arch, glibc, SDL version, display devices, network interfaces (`arl-probe.txt`).
3. File names/format of the "System"/"Work" images; does RGL's Startup-Sequence run `S:User-Startup`?
4. Location and format of per-program `.cfg` files and of "Workbench settings"; does the device keep any recent-items list?
5. Boot mode = Workbench with no stick inserted: what happens?
6. RGL's RTG driver API and depth; `Version picture.datatype` on the device.
7. Does RGL's WHDLoad copy run from Workbench outside its booter?
8. Will RGL publish the GPL source and fix `uae-configuration` (AGS contact)? Re-check https://github.com/retro-games-ltd.

## 9. Result of the user's test (2026-12-16)

The user ran `execute DH2:probe` (tools/thea1200-probe) on their THEA1200 in Workbench mode:

| Command | RC | Output |
|---|---|---|
| `host-config get *` | 10 | `Amiberry could not read its configuration (code 0)` |
| `host-run sh DH2:ARL-Probe/arl-probe.sh` | 10 | `Failed to run on host: sh` |

- `uae.resource` exists (otherwise RC 2), but host execution is refused: Native Code is off or compiled out, as on THEA500 Mini. **Route A (native Linux program started from Workbench via Host-Tools) is closed** with the device's default settings. `arl-probe.txt` was not written.
- `host-config` cannot read the emulator configuration either, which matches AGS's note that RGL changed this interface.
- `S:Startup-Sequence` on the THEA1200's Workbench is Cloanto's Amiga Forever edition (`Startup-Sequence_HardDrive 46.1 (20.6.11)`). It runs `S:User-Startup` if present, then `S:AFShared-Startup`, then `LoadWB`. So **an `S:User-Startup` hook in the stick's System image starts a program at boot (route B works as designed).**
