# Target platforms

Research date: 2026-12-16. Facts carry their source; "not verified" means no reliable public source was found.
Amiberry details beyond what matters for platforms (CLI, config format, WHDBooter) belong to `amiberry.md`.

## Summary

| Platform | Native launcher possible? | Official Amiberry | Display stack for full screen | ROM source | How the launcher starts |
|---|---|---|---|---|---|
| THEA1200 | Not officially; no known hack yet | Built in (modified, version unknown) | Unknown (likely Mali fbdev, as THEA500) | On device; copied to stick as `THEA1200/Kickstarts/kick*.*` | Only via a native-code path that is not verified to exist |
| THEA500 Mini | Only via community hacks | Built in (Amiberry 3.3 fork) | Mali fbdev, SDL 2.0.9 | On device; Pandory copies them out | Hack (WHDLoad "game" running native code) |
| Raspberry Pi 4 / 5 | Yes | arm64 packages for Pi OS Bookworm/Trixie | KMS/DRM (SDL KMSDRM), GLES 3.1, Vulkan 1.3 | USB stick, Amiberry `ROMs` dir, Amiga Forever copy | systemd at boot, from USB stick or SD |
| Other ARM64 SBCs | Yes | arm64 Debian/Ubuntu/Fedora zips, aarch64 AppImage | KMS/DRM if the board has a Mesa driver | as Pi | as Pi |
| Linux AMD64 | Yes | deb/rpm, PPA, COPR, Flatpak, AUR, AppImage | X11/Wayland window or KMSDRM | as Pi, plus Amiga Forever copy | Desktop entry |
| Windows AMD64 | Yes | Installer + portable ZIP (x64, ARM64) | Desktop window | Amiga Forever `Amiga Files\Shared\rom`, Amiberry `ROMs` | Start menu / exe |
| macOS Apple Silicon | Yes | Universal DMG, Homebrew cask | Desktop window | Amiberry `ROMs`, copy from Amiga Forever medium | App bundle |

Latest Amiberry: **v8.5.0, 2026-10-27** (https://github.com/BlitterStudio/amiberry/releases/tag/v8.5.0).
Amiberry is 64-bit only: "32-bit host builds are not supported" (https://github.com/BlitterStudio/amiberry/blob/master/README.md).

---

## 1. THEA1200

### Status

| Item | Fact | Source |
|---|---|---|
| Maker | Retro Games Ltd (RGL), UK | https://retrogames.biz/products/thea1200/ |
| What | Full-size A1200 replica with working keyboard; emulates A1200 (AGA), A500 (OCS/ECS), CD32 games; HDMI, USB | same |
| Release | "Available from Tuesday 15th December" (2026). Planned June 2026, delayed (chip shortages, OS not ready) | product page; https://www.generationamiga.com/2026/05/06/inside-thea1200-the-os-question-behind-retro-games-ltds-amiga-delay/ |
| In the box | THEA1200, THEMOUSE (2-button USB), THEGAMEPAD (8-button USB), USB-C cable, HDMI cable; 5 V/3 A adapter not included | product page |
| Price | £149.99 / $189.99 | https://www.tomshardware.com/video-games/retro-gaming/full-size-amiga-a1200-retro-gaming-system-comes-armed-with-modern-hdmi-port-25-classic-games-pre-orders-and-launch-date-announced |
| Firmware | v1.0.3 current; firmware update download temporarily withdrawn on 2026-12-16 after failed updates | https://retrogames.biz/support/thea1200/upgrade/ |
| Manual | THEA1200 User Manual v1.0.3 (PDF on Google Drive, linked from) | https://retrogames.biz/support/thea1200/manuals/ |
| ROM licence | Manual: "Product includes Amiga Forever emulation environment furnished under license from Cloanto IT srl"; RGL: "Amiga ROMs © 1985–1993 Cloanto … furnished under license" | manual p. i; https://retrogames.biz/legal/ |

### Hardware

| Item | Value | Source / status |
|---|---|---|
| SoC | Same chip as THEA500 Mini, now with heatsink, "further optimized" per RGL → Allwinner H6 | teardown in https://en.amigatronics.com/2026/12/12/dan-wood-thea1200-review-greaseweazle-floppy/ ; H6 named by https://elchapuzasinformatico.com/2026/12/thea1200-amiga-1200-regresa-con-hdmi-usb/ . Not officially confirmed |
| CPU | 4× Cortex-A53 (ARMv8-A, aarch64-capable), up to 1.8 GHz, if H6 | https://www.allwinnertech.com/uploads/pdf/20210204193642c5.pdf |
| Userland arch | armhf or aarch64: not verified (THEA500 Mini: aarch64 kernel, armhf userland) | — |
| RAM | not verified (press guesses 512 MB–1 GB) | — |
| Storage | not verified | — |
| GPU | Mali-T720 MP2, GLES 3.1 hardware, if H6 | Allwinner PDF above |
| Video out | HDMI, 720p, 50 or 60 Hz; "compressed HDMI signal … intended to be used with a 720p HD television"; no DVI audio | https://retrogames.biz/support/thea1200/faq/ ; manual pp. 4, 15, 44 |
| Workbench resolution | 1280×720 via RGL's own RTG driver | https://retrogames.biz/support/thea1200/workbench/ |
| Power | 5 V/3 A USB-C | FAQ |
| USB | Several ports (manual refers to "stick nearest to the HDMI socket"); powered hub supported | manual p. 23; FAQ |
| Floppy | None; a Greaseweazle with a PC floppy drive works (System Manager offers a physical drive) | amigatronics review |

### Operating system and emulator

| Item | Value | Source / status |
|---|---|---|
| OS | ARM Linux | GenerationAmiga article above; kernel version not verified |
| libc | not verified | — |
| Display stack | not verified. THEA500 used Mali fbdev; RGL's SDL fork got a merge of SDL 2.0.10 in Aug 2025 (branch `feature/malifb-retropie-2.0.10-merge`), possibly for THEA1200 (inference) | https://github.com/retro-games-ltd/SDL-mirror/branches |
| SDL | SDL2 very likely: controller overrides use SDL's `gamecontrollerdb.txt` format, Linux entries only | https://retrogames.biz/support/thea1200/controller-configuration/ |
| Emulator | "modified version of Amiberry" (press); evidence: the WHDLoad package has Amiberry's `whdboot/` layout (`AmiQuit`, `boot-data.zip`, `game-data/whdload_db.xml`, `save-data/…`). Amiberry version not verified. No THEA1200 source published yet on https://github.com/retro-games-ltd (checked 2026-12-16) | GenerationAmiga; amigatronics; package listing below |
| Workbench | Workbench 3.1 built in, plus "System Manager" and Personal Paint | https://retrogames.biz/support/thea1200/workbench/ |
| Boot modes | Carousel (25 games + "Media Access" card) or Workbench; set in Options → Device options → Boot mode | manual pp. 13–14 |
| Model presets | A500: 68000 7 MHz 4 MB; A1200: 68020 14 MHz 10 MB; CD32: 68020 14 MHz 10 MB; A4000: 68040 25 MHz 10 MB; per-program Kickstart/memory/CPU/JIT/crop saved to the stick | manual p. 34; amigatronics review |
| Third-party OS | AmigaOS 3.2 (user supplied) runs | amigatronics review |
| 3D (MiniGL/Warp3D) | forum claims only | not verified |

### Workbench on THEA1200

- Needs a FAT32 (MBR) or exFAT stick. On first use the device writes two Workbench disk images ("System" and "Work") to the stick. Several sticks can hold different Workbench setups, other Workbench versions, larger images, and "the Workbench environment [can] be used with an emulator on a PC or laptop". File names and image format: not verified. (https://retrogames.biz/support/thea1200/workbench/)
- Two sticks at once: `DH2:` "USB Fixed" (holds Workbench, not removable while running) and `DH3:` "USB Removable" (eject in System Manager). (https://retrogames.biz/support/thea1200/thea1200-tools/)
- System Manager tabs: Media (insert ADFs into 4 floppy drives, ISO/CUE into CD drive, from the stick), CPU (speed, JIT), Display.
- Exit: hold the HOME button on the case for >2 s → RGL options menu (restart Workbench, switch to Carousel). There is no documented way for Amiga software to switch to the carousel or start other host software.

### USB stick: what THEA1200 accepts

| Item | Value | Source |
|---|---|---|
| File system | exFAT (preferred) or FAT32 with MBR; FAT32 partitions ≤32 GB; "at least one partition" | https://retrogames.biz/support/thea1200/faq/using-usb-sticks/ |
| Which partition is used if there are several | not verified | — |
| Required | THEA1200 WHDLoad Package v1.0.0 unzipped to the stick root | https://retrogames.biz/support/thea1200/whdload/ |
| File types in Media Access | `.lha` (WHDLoad), `.adf`, `.hdf` `.vhd` (web page says `.vhf`), `.iso` `.cue`, `.m3u` (playlist) | same; manual p. 18 |
| Folders | Firmware ≤1.0.2: files must be in `Games/`, `Programs/`, `Demos/`; from 1.0.3 any folder | whdload page |
| Folder size | Upper limit of files per directory (number not given); RGL suggests `A`, `B` or `AA-AH`… subfolders | https://retrogames.biz/support/thea1200/faq/file-limit/ |
| Multi-disk | Select disks manually, or `.m3u` with relative paths, e.g. `Game A.m3u` → `ADF Files/Game A Disk 1 of 2.adf` | manual pp. 20–21 |
| Package version | `THEA1200/version.txt` ("Version 1.0.0") | manual p. 19; package |
| Controller overrides | `gamecontrollerdb.txt` on the stick, Linux entries only | controller-configuration page |
| Firmware update | Update file in the stick root, installed via the options menu | manual p. 41 |

Not supported: ZIP/7z archives, DMS (not in the list). Cover images, descriptions or metadata on the stick: the carousel shows a description for USB items, its source is not verified.

Package v1.0.0 layout (downloaded from RGL's official link on 2026-12-16, listing only, then deleted):

```
Demos/  Games/  Programs/
THEA1200/version.txt
THEA1200/Kickstarts/kick33180.A500 kick34005.A500 kick37175.A500 kick37350.A600
                    kick39106.A1200 kick40060.CD32 kick40060.CD32_EXT kick40063.A600
                    kick40068.A1200 kick40068.A4000  (+ *.RTB relocation tables)
THEA1200/whdboot/{AmiQuit, WHDLoad, boot-data.zip, keymaps/usa1,
                  game-data/whdload_db.xml (8.3 MB),
                  save-data/{Autoboots,Debugs,Kickstarts(*.RTB only),Savegames}}
```

### Kickstart ROMs on THEA1200

- Internal ROMs are in the device firmware; there is no official way to read internal storage.
- RGL FAQ: on first Media Access launch, "the system will copy the Amiga Kickstart ROM's to your USB stick inside the WHDLoad package from internal memory" (https://retrogames.biz/support/thea1200/whdload/).
- The v1.0.0 package ZIP itself already contains 10 plain (not `rom.key`-encoded) ROM images in `THEA1200/Kickstarts/`. Their CRC32 values match the table in section 6: KS 1.2 (33.180), 1.3 (34.005), 2.04 (37.175), 2.05 (37.350), 3.0 A1200 (39.106), 3.1 A600 (40.063), 3.1 A1200 (40.068), 3.1 A4000 (40.068), CD32 40.060 + extended ROM.
- Names follow WHDLoad's `kick<revision>.<model>` convention.
- So any program that reads a prepared THEA1200 stick finds the ROMs at `THEA1200/Kickstarts/` (and probably `THEA1200/whdboot/save-data/Kickstarts/` after first use, not verified).
- Licence: whether these ROMs may be used outside THEA1200 (e.g. by Amiberry on a Pi from the same stick) is **not verified**. Cloanto: "The use of Amiga ROM and OS files outside of Amiga Forever is subject to the applicable license" (https://www.amigaforever.com/kb/15-110). The user should decide; the launcher must never copy them anywhere else or upload them.

### Running own software

| Path | Status |
|---|---|
| Official: Media Access (WHDLoad/ADF/HDF/ISO/M3U) and Workbench | Yes. Only Amiga software, inside RGL's emulator |
| Native Linux programs from USB at boot | No official way. No community hack known as of 2026-12-16 (device shipped 2026-12-15) |
| Amiberry `native_code` + host-run (worked on THEA500, see below) | not verified on THEA1200. Test: run Host-Tools' `host-run` in Workbench; it returns 2 when `uae.resource`/Native Code is unavailable |
| Firmware-update or UART/FEL routes (as on THEA500) | not verified; voids warranty |

Does Amiberry (upstream) run on THEA1200? Not without a native-code path. If the userland is armhf like THEA500, current Amiberry (64-bit only) would not run; Amiberry-Lite has armhf builds (https://github.com/BlitterStudio/amiberry-lite/releases).

### Input devices

| Device | USB ID | Linux | Source |
|---|---|---|---|
| THEGAMEPAD (8 buttons: A B X Y, L R, M (menu), H (home)) | 1c59:0026 ("Retro Games LTD THEGamepad THECXStick") | USB HID joystick (evdev); RGL's default SDL mapping uses `leftx:a0,lefty:a1` for the d-pad | https://retrogames.biz/support/thea1200/controller-configuration/ |
| THEJOYSTICK | 1c59:0023 (original), 1c59:0024 (micro switch) | USB HID joystick | same |
| THEMOUSE | standard 2-button USB mouse (ID not verified) | evdev mouse | manual |
| Built-in keyboard | how it is attached (USB HID or other) not verified | — | — |
| Third-party pads | Xbox/PlayStation/Nintendo layouts mapped by position; overrides via `gamecontrollerdb.txt` | manual p. 43 |

Button table (manual p. 43): Xbox A/B/X/Y/LB/RB/Back/Start → THEGAMEPAD A/B/X/Y/L/R/M/H. THEJOYSTICK Select→M, Start→H.

---

## 2. THEA500 Mini

| Item | Value | Source |
|---|---|---|
| Released | 2022 | https://www.gamedeveloper.com/press-release/thea500-mini-is-out-now |
| SoC | Allwinner H6 (SUN50IW6P1), 4× Cortex-A53 | https://thec64community.online/thread/1220/thea500-mini-hacking-development |
| RAM / storage | 512 MB DDR3 / 256 MB NAND, no eMMC | same |
| Kernel | Linux 3.10.65 aarch64 (Allwinner BSP, Linaro GCC 4.9) | same |
| Userland | 32-bit armhf | same |
| libc | not verified (RGL's build container cross-compiles with Debian Buster armhf toolchain, gcc 8) | https://github.com/retro-games-ltd/docker-amiberry-redquark |
| Display | Mali blob with fbdev ("malifb"); SDL built with `--enable-video-mali --disable-video-kmsdrm --disable-video-x11 --disable-video-wayland`, GLES only | `bootstrap.sh` in the repo above |
| SDL | 2.0.9 (RGL fork of RetroPie's Mali SDL, branch `feature/malifb`) + SDL2_image 2.0.5, SDL2_ttf 2.0.15 | https://github.com/retro-games-ltd/SDL-mirror |
| Emulator | RGL fork of **Amiberry 3.3** ("redquark"), GPL source published | https://github.com/retro-games-ltd/redquark-amiberry-rb |
| Video | HDMI 720p 50/60 Hz | not verified beyond press |
| Firmware | v1.2.1 latest; ADF + M3U since 1.1.1; custom controller configs since 1.2.1 | https://retrogames.biz/support/thea500-mini/upgrade/ |
| USB formats | `.lha` WHDLoad (THEA500 WHDLoad Package v1.0.1, folder `THEA500/`), `.adf`, `.m3u`; FAT32 MBR | https://retrogames.biz/support/thea500-mini/whdload/ |
| Workbench | not shipped; community setups boot Workbench from a USB image | thec64community thread |
| Kickstarts | in firmware; Pandory copies the embedded ROMs to the stick on first start | https://github.com/TeamPandory/pandory500 |

Running own native code (community):

- **Pandory500**: a WHDLoad package that "exploits a hidden-feature of the A500 amiberry emulator to run native code", runs fully from a FAT32 stick, mounts an ext2 image from the stick at `/tmp/pandory`, stick at `/mnt`; provides RetroArch, root terminal. (https://github.com/TeamPandory/pandory500)
- The hidden feature is very likely Amiberry's `native_code` option: the RGL fork contains the `native_code` config key and uaelib trap 88 "execute on host" (`src/uaelib.cpp`, `src/cfgfile.cpp` in redquark-amiberry-rb). Community reports running `host-run` after enabling it in a `.uae` config. (thec64community thread)
- RGL itself documents a UART + U-Boot route to a root shell and to replacing `amiberry` ("Expert developers only", voids warranty). (https://github.com/retro-games-ltd/docker-amiberry-redquark/blob/main/thea500-filesystem-access.md)
- Pandory bypasses SDL input and reads Linux udev/evdev directly to support more controllers.

Current Amiberry (64-bit only) does not fit the armhf userland; a launcher for THEA500 would have to be armhf (or ship its own aarch64 userland, not verified).

---

## 3. Raspberry Pi 4 and 5

| Item | Pi 4 | Pi 5 | Source |
|---|---|---|---|
| CPU | 4× Cortex-A72 1.5 GHz (later boards 1.8 GHz, not verified) | 4× Cortex-A76 2.4 GHz; 2–3× Pi 4 | https://github.com/raspberrypi/documentation/blob/master/documentation/asciidoc/computers/processors/bcm2711.adoc , …/bcm2712.adoc |
| RAM | up to 8 GB | 1, 2, 4, 8, 16 GB | bcm2711.adoc; https://www.raspberrypi.com/products/raspberry-pi-5/ |
| GPU | VideoCore VI (V3D 4.2) | VideoCore VII (V3D 7.1) | https://docs.mesa3d.org/drivers/v3d.html |
| OpenGL ES | 3.1 (Mesa V3D, conformant) | 3.1 | Mesa doc; Pi 5 product page |
| Vulkan | 1.3 (Mesa 24.3 V3DV) | 1.3 | https://www.phoronix.com/news/Mesa-24.3-V3DV-Vulkan-1.3 ; Pi 5 product page |
| USB current (all ports) | 1.2 A | 1.6 A, only 600 mA with a 3 A supply | https://github.com/raspberrypi/documentation/blob/master/documentation/asciidoc/computers/raspberry-pi/power-supplies.adoc |

### Booting from a USB stick

- Pi 4/5 have an EEPROM bootloader that can boot from USB mass storage. Default `BOOT_ORDER` `0xf41` = "Try SD first, followed by USB-MSD then repeat"; `0xf14` = USB first. So without an SD card, a Pi boots from the stick. (https://github.com/raspberrypi/documentation/blob/master/documentation/asciidoc/computers/raspberry-pi/eeprom-bootloader.adoc)
- A bootable stick needs Pi OS's FAT32 boot partition plus an ext4 root partition. A games partition (exFAT) can be added; whether THEA1200 reads a third partition is not verified.
- Pi 5 with a 3 A supply limits USB to 600 mA total: fine for sticks, not for 2.5" disks; `PSU_MAX_CURRENT=5000` skips USB-PD negotiation. (eeprom-bootloader.adoc)

### Straight into a full-screen app

- Raspberry Pi OS Lite boots to a text console (raspi-config `1 System Options > S5 Boot > B1 Console`). (https://github.com/raspberrypi/documentation/blob/master/documentation/asciidoc/computers/configuration/boot-behaviour.adoc)
- Pi OS uses the KMS driver (`dtoverlay=vc4-kms-v3d` in `config.txt`), so SDL's KMSDRM backend can drive the screen without X11/Wayland. (https://github.com/raspberrypi/documentation/blob/master/documentation/asciidoc/computers/config_txt/video.adoc)
- Amiberry supports KMSDRM: its GL context ladder prefers GLES 3.0 on KMSDRM, then desktop GL 2.1 for older Pis. (https://github.com/BlitterStudio/amiberry/blob/master/src/osdep/gl_context_ladder.cpp)
- Only one process can be DRM master. The launcher must close its own window/GL context (or quit SDL video) before starting Amiberry and recreate it afterwards.
- Autostart options: a systemd service on `tty1` (own unit, `Conflicts=getty@tty1.service`), or console autologin plus a shell profile hook. On Pi OS Desktop (Wayland/labwc) a kiosk autostart entry also works, but costs RAM and adds a compositor. Silent boot: remove `console=tty1`, add `vt.global_cursor_default=0` and a custom splash (boot-behaviour.adoc). These are standard Linux techniques; nothing Pi-specific to verify.
- Pi OS Lite has no desktop automounter (not verified): the launcher must mount sticks itself (udisks2 over D-Bus, or a udev/systemd rule).

### Amiberry packages for Pi

- Raspberry Pi OS Bookworm and Trixie, arm64, via `packages.amiberry.com` APT repo or release zips (`amiberry-v8.5.0-debian-bookworm-arm64.zip`, `…-trixie-arm64.zip`), plus `Amiberry-8.5.0-aarch64.AppImage`. (https://github.com/BlitterStudio/amiberry/blob/master/docs/linux-packages.md ; release v8.5.0)
- 32-bit Pi OS: no Amiberry 8.x; Amiberry-Lite v5.9.7 has armhf builds (Bookworm/Bullseye/Trixie) and targets "RPI3-level devices".
- Amiberry 8.x uses SDL3, OpenGL (or GLES with `USE_GLES`), optional experimental Vulkan. (https://github.com/BlitterStudio/amiberry/blob/master/CMakeLists.txt)

### Headroom

- Amiberry runs the 68k CPU on its own thread only for 68020+ at "fastest possible"; otherwise emulation is single-threaded. So it uses 1–2 of the 4 cores. (https://github.com/BlitterStudio/amiberry/blob/master/docs/cpu-threading.md)
- Memory use of Amiberry and of a launcher on Pi: not measured. With ≥2 GB on Pi 4/5 RAM is not a constraint; on 1 GB boards the launcher should free textures while a game runs.

---

## 4. Other platforms

Amiberry v8.5.0 release assets (https://github.com/BlitterStudio/amiberry/releases/tag/v8.5.0):

| Platform | Packages |
|---|---|
| ARM64 Linux SBCs | `debian-bookworm-arm64`, `debian-trixie-arm64`, `ubuntu-25.10/26.04/26.10-arm64`, `fedora-aarch64` zips; `aarch64.AppImage` (needs glibc ≥2.35); libretro core `.so` |
| Linux AMD64 | Debian/Ubuntu/Fedora zips, `x86_64.AppImage`, APT repo, PPA `midwan-a/amiberry`, COPR, Flathub `com.blitterstudio.amiberry`, AUR |
| Windows | `amiberry-8.5.0-win64.exe` installer, `windows-x64-portable.zip`, ARM64 installer and portable zip; signed. Portable ZIP keeps data next to `Amiberry.exe` (`amiberry.portable` marker) |
| macOS | `Amiberry-8.5.0-macOS-universal.dmg`; `brew install --cask amiberry` |
| Also | FreeBSD 14/15, Haiku, Android (closed testing) |

- ARM64 SBCs: Amiberry has an ARM64 JIT; graphics depend on the board's Mesa driver (Panfrost/Panthor for Mali, etc.). Vendor kernels with Mali blobs and no DRM driver: KMSDRM may not work (not verified per board).
- Windows: Amiberry has official Windows builds, so WinUAE (latest 6.1.0, https://www.winuae.net/download/) is not needed. Amiberry's `.uae` config format comes from WinUAE, so WinUAE stays a possible fallback without changing how the launcher writes configs (CLI differs, not covered here).
- macOS: Mac App Store builds disable the IPC socket; normal builds have it. (CMakeLists.txt)

Amiberry default data folders (where `ROMs/`, `Configurations/`, `Whdboot/` etc. live; https://github.com/BlitterStudio/amiberry/blob/master/src/osdep/amiberry.cpp):

| OS | Default | Override |
|---|---|---|
| Linux/BSD | `$HOME/Amiberry` (configs under XDG dirs) | `$AMIBERRY_HOME_DIR`; portable mode = executable dir |
| Windows | `%USERPROFILE%\Amiberry` | `AMIBERRY_HOME_DIR`; portable ZIP = exe dir |
| macOS | `~/Documents/Amiberry` | `AMIBERRY_HOME_DIR` |

The ROM folder is `<home>/ROMs` unless `rom_path` is set in `amiberry.conf`.

---

## 5. "Started from Amiga Workbench"

### Mechanisms that exist

| Mechanism | What it does | Needs | Source |
|---|---|---|---|
| Host-Tools `host-run <cmd>` | Runs a host command from the Amiga CLI; on Linux/macOS starts it in the background via `system("… &")` and returns at once | Amiberry ≥6.0, **Native Code** enabled (`native_code=true` in the config) | https://github.com/BlitterStudio/host-tools (v2.10, 2026-11-20); `target_execute` in amiberry.cpp |
| Host-Tools `host-quit` | "Closes Amiberry, as quitting from its menu does"; used by the WHDLoad booter when a game exits | only `uae.resource`, no Native Code | Host-Tools wiki `Command-Tools.md` |
| `AmiQuit` (in Amiberry's and RGL's `whdboot/`) | 76-byte Amiga program calling the UAE trap (`jsr $F0FF60`, function 13 = `emulib_ExitEmu`) | uaelib | package listing; https://github.com/BlitterStudio/amiberry/blob/master/src/uaelib.cpp |
| Host-Tools `host-config`, `host-disk` | Read/change Amiberry config, insert/eject floppies from inside the Amiga; refuses `shellexec` | `uae.resource` | Host-Tools wiki |
| Amiberry GUI / hotkey | F12 opens settings; Quit ends Amiberry | — | Amiberry README |
| Amiberry IPC socket | Host-side control: `$XDG_RUNTIME_DIR/amiberry.sock` or `\\.\pipe\amiberry`; on by default | host program, not Amiga side | https://github.com/BlitterStudio/amiberry/blob/master/docs/ipc.md |
| THEA1200 HOME button | Ends Workbench, shows RGL menu (Carousel/Workbench) | — | THEA1200 workbench page |

Uaelib traps 88–92, 94, 95 and 97 (host execution, host files, pipes) are refused unless `native_code` is set; trap 13 (quit) is always allowed. (amiberry `src/uaelib.cpp`)

### What the spec most likely means

THEA1200 can boot straight into Workbench (its "computer" mode). The user wants to start the launcher from there with an icon, as a way to leave Workbench for the game browser. On other hosts the same applies to Workbench running in Amiberry.

### Options

| # | Option | Pi / Linux / Windows / macOS | THEA1200 |
|---|---|---|---|
| A | Launcher spawns Amiberry and waits. A Workbench icon "Rocket Launcher" runs `host-quit` (or `AmiQuit`); Amiberry exits and the launcher takes the screen back | Feasible, no Native Code needed. Recommended | Feasible only if our launcher runs natively there (it does not) |
| B | Amiberry runs Workbench on its own (not started by the launcher). Icon runs `host-run rocket-launcher --from-workbench`, then `host-quit` | Feasible with Native Code enabled; the launcher should start only after Amiberry released the display (KMSDRM) or wait for it | Not verified: needs `native_code` in RGL's build; THEA500's build had it |
| C | Launcher as a 68k Amiga program inside Workbench (like iGame), starting WHDLoad in-emulation | Works anywhere, but a separate program; not possible in Rust/Go/TypeScript in practice; no online sources without a TCP stack | Officially possible (any Amiga software) |
| D | Prepare the stick for THEA1200's own Media Access (folders, `.m3u` playlists, WHDLoad package) | — | Fully official; THEA1200 then runs our games without our UI |

On THEA1200 today only C and D are officially feasible. B is the only route to "our launcher on THEA1200" and is unverified.

---

## 6. Kickstart ROMs

### Amiga Forever

| Item | Fact | Source |
|---|---|---|
| Windows path | `%AMIGAFOREVERDATA%\Shared\rom\`, e.g. `C:\Users\Public\Documents\Amiga Files\Shared\rom\amiga-os-130.rom` (AF 2005+) | https://www.amigaforever.com/kb/15-110 |
| Env variable | `AMIGAFOREVERDATA` points to the "Amiga Files" folder | same |
| On the medium/ISO | `Amiga Files/Shared/rom/` at the root (AF 2008+); older: `Emulation/` | same |
| WHDLoad ROMs | `Amiga Files/Shared/dir/System/Devs/kickstarts` | same |
| AF ≤6.0 | `C:\Program Files\Cloanto\Amiga Forever\Emulation\…` | same |
| Linux / macOS | No installer path; users copy ROMs from the ISO or a Windows installation (FS-UAE docs). Amiga Forever Essentials (Android): not verified | https://fs-uae.net/docs/amiga-forever/ |
| File names | `amiga-os-<ver>[-<machine>][-ext].rom`, e.g. `amiga-os-310-a4000.rom`, `amiga-os-310-cd32.rom`, `amiga-os-310-cd32-ext.rom` | https://www.amigaforever.com/kb/15-101 |
| Editions | Plus/Premium: ROMs 0.7–3.X; Value: only KS 1.1–1.3 | https://www.amigaforever.com/kb/13-114 |
| Not included | KS 3.1.4 and 3.2.x (Hyperion) | — |

`rom.key` encoding (https://www.amigaforever.com/kb/16-128):

- Plus Edition ROMs "are not encoded, and thus do not need a rom.key file"; the free Express edition uses encoded ROMs (decoded after registration).
- Encoding is a simple XOR; encoded files start with the header `AMIROMTYPE1`; `rom.key` is in the same folder as the ROMs.
- Amiberry decodes them: it detects `AMIROMTYPE1` and looks for `rom.key` next to the ROM, in the configured ROM path, `roms/rom.key`, `<home>/rom.key`, `<home>/../shared/rom/rom.key`. It knows three key files by checksum (Amiga Forever, AF 2006, AF 2010). (https://github.com/BlitterStudio/amiberry/blob/master/src/rommgr.cpp)

### Amiberry detection

- Amiberry scans its ROM folder and identifies ROMs by checksum against its built-in table, then caches the result ("DetectedROMs"); a rescan can be forced. (`read_rom_list` in amiberry.cpp)
- It does not look for `AMIGAFOREVERDATA` (no match in the source), so the launcher must point it to ROMs: copy/link into `<home>/ROMs`, set `rom_path`, or set `kickstart_rom_file=` per game.
- WHDLoad inside Amiberry needs ROMs under WHDLoad names (`kick40068.A1200` …) in `whdboot/save-data/Kickstarts` (see `amiberry.md`).

### Checksums

From WinUAE `rommgr.cpp` (https://github.com/tonioni/WinUAE/blob/master/rommgr.cpp); Amiberry's table is identical for these entries. CRC32 and SHA-1 of the whole, decoded ROM file.

| ROM | Ver.rev | Size | CRC32 | SHA-1 |
|---|---|---|---|---|
| KS 1.2 (A500/A1000/A2000) | 33.180 | 256K | a6ce1636 | 11f9e62cf299f72184835b7b2a70a16333fc0d88 |
| KS 1.3 (A500/A1000/A2000) | 34.5 | 256K | c4f0f55f | 891e9a547772fe0c6c19b610baf8bc4ea7fcb785 |
| KS 2.04 (A500+) | 37.175 | 512K | c3bdb240 | c5839f5cb98a7a8947065c3ed2f14f5f42e334a1 |
| KS 2.05 (A600) | 37.299 | 512K | 83028fb5 | 87508de834dc7eb47359cede72d2e3c8a2e5d8db |
| KS 2.05 (A600HD) | 37.300 | 512K | 64466c2a | f72d89148dac39c696e30b10859ebc859226637b |
| KS 2.05 (A600HD) | 37.350 | 512K | 43b0df7b | 02843c4253bbd29aba535b0aa3bd9a85034ecde4 |
| KS 3.0 (A1200) | 39.106 | 512K | 6c9b07d2 | 70033828182fffc7ed106e5373a8b89dda76faa5 |
| KS 3.1 (A500/A600/A2000) | 40.63 | 512K | fc24ae0d | 3b7f1493b27e212830f989f26ca76c02049f09ca |
| KS 3.1 (A1200) | 40.68 | 512K | 1483a091 | e21545723fe8374e91342617604f1b3d703094f1 |
| KS 3.1 (A4000) | 40.68 | 512K | d6bae334 | 5fe04842d04a489720f0f4bb0e46948199406f49 |
| CD32 KS 3.1 | 40.60 | 512K | 1e62d4a5 | 3525be8887f79b5929e017b42380a79edfee542d |
| CD32 extended ROM | 40.60 | 512K | 87746be2 | 5bef3d628ce59cc02a66e6e4ae0da48f60e78f7f |
| CD32 KS + ext (one file) | 40.60 | 1M | f5d4f3c8 | 9fa14825c40a2475a2eba5cf325bd483c447e7c1 |
| KS 3.1.4-1 (A500/A600/A2000) | 46.143 | 512K | d52b52fd | 8a2405087ce182225656dd0b93069c45743f9e34 |
| KS 3.1.4-1 (A1200) | 46.143 | 512K | f17fa97f | 6355a9ed5dc840422f9b73308a91be0d0bb506bd |
| KS 3.1.4-2 (A500/A600/A2000) | 46.143 | 512K | 568f8786 | d81cd6f131040895843d9dfa95a45bc95edd9704 |
| KS 3.1.4-2 (A1200) | 46.143 | 512K | b87506a7 | ef36c4638ee45de6bb93701761216c958cd0d57b |
| KS 3.2 (A500/A600/A2000/A1000/CDTV) | 47.96 | 512K | 8173d7b6 | b88e364daf23c9c9920e548b0d3d944e65b1031d |
| KS 3.2 (A1200) | 47.96 | 512K | bd1ff75e | 5b2982876fec2166673be447643881262c84090e |
| KS 3.2.1 (A500/…) | 47.102 | 512K | 4f078456 | 8f64ada68a7f128ba782e8dc9fa583344171590a |
| KS 3.2.1 (A1200) | 47.102 | 512K | 2b653371 | 0984fc0df07dc0585db0923d580629f70fca420d |
| KS 3.2.2 (A500/…) | 47.111 | 512K | e4458462 | 7d5ebe686b69d59a863cc77a36b2cd60359a9ed2 |
| KS 3.2.2 (A1200) | 47.111 | 512K | 5c40328a | d9622547d84741b52c5472607f9aca75565cbba3 |
| KS 3.2.3 (A500/…) | 47.115 | 512K | e1f50b0b | a9d51491d4b1356673621b61f789aed979bd01be |
| KS 3.2.3 (A1200) | 47.115 | 512K | b18d3b67 | 3f48ef0eca607855d7872796ba886d7889451fad |

Notes:

- There is no separate A600 ROM for 3.1.4/3.2.x; the A500 variant covers A500/A600/A2000.
- Quick sanity check before hashing: 256K ROMs start with `11 11 4E F9`, 512K with `11 14 4E F9`; encoded ROMs start with `AMIROMTYPE1`.
- The tables also contain A3000/A4000/A4000T, A1000, CDTV and many more entries; the launcher can generate its table from WinUAE's file at build time (facts, not code; do not copy GPL code).

---

## 7. Controllers

| Item | Fact | Source |
|---|---|---|
| RGL's own SDL mappings (Linux) | THEJoystick original `03000000591c00002300000010010000`, micro switch `…2400…`, THEGamepad/THECXStick `03000000591c00002600000010010000` | https://retrogames.biz/support/thea1200/controller-configuration/ |
| Community SDL_GameControllerDB | Has THEGamepad (`…2600…`) and "THEC64 Joystick" (`…2400…`) for Linux, Windows, macOS; no entry for PID 0x0023 | https://github.com/mdqinc/SDL_GameControllerDB/blob/master/gamecontrollerdb.txt |
| SDL3 built-in DB | No entries for VID 0x1c59 | https://github.com/libsdl-org/SDL/blob/main/src/joystick/SDL_gamepad_db.h |
| Amiberry | Ships `controllers/gamecontrollerdb.txt` (community DB) and `controllers/gamecontrollerdb_user.txt` for own mappings | Amiberry repo tree |
| D-pad | THEGamepad's d-pad is reported as axes 0/1 on Linux and Windows (`leftx`/`lefty`), on macOS as `dpup:-a4` etc. | DB entries above |
| THEA1200 new 8-button pad | RGL lists PID 0x0026 for it; that the new pad really reports 0x0026 is not verified | controller-configuration page |
| CD32 pad | THEGAMEPAD has A/B/X/Y/L/R + M/H (CD32 pad: 7 buttons); how Amiberry maps it: see `amiberry.md` | manual p. 43 |

---

## 8. Open questions (verify on a real THEA1200)

1. Is `native_code`/host-run available in RGL's THEA1200 Amiberry, and can a stick-side config enable it?
2. Userland bitness, kernel, libc, SDL version, display stack (fbdev/Mali or DRM).
3. Workbench image file names/format on the stick; can Amiberry on a PC boot them directly?
4. Which partition THEA1200 uses on a multi-partition stick (matters for a Pi-bootable stick).
5. Where per-program settings and save states are written on the stick, and in which format.
6. Whether ROMs end up in `THEA1200/whdboot/save-data/Kickstarts/` after first use.
7. Licence for using THEA1200-supplied ROMs outside the device.
8. RGL's GPL source release for the THEA1200 Amiberry (check https://github.com/retro-games-ltd later).

---

## Implications for the launcher

### Per platform

| Platform | Display handover | Where to look for ROMs | How it gets started | What it can't do |
|---|---|---|---|---|
| THEA1200 | — (does not run there today) | — | — | Run natively; replace or extend RGL's carousel; read internal ROMs |
| THEA1200 stick used elsewhere | — | `THEA1200/Kickstarts/kick*.*` on the stick (licence question open) | — | — |
| THEA500 Mini | Mali fbdev: release the framebuffer before starting the emulator | stick (copied by Pandory) | Only via community hacks | Use current Amiberry (armhf userland) |
| Raspberry Pi 4/5 | KMSDRM: tear down own SDL window/GL context (drop DRM master) before spawning Amiberry, recreate after exit | stick root/`Kickstarts`/`THEA1200/Kickstarts`, `~/Amiberry/ROMs` | systemd unit on tty1 from SD or USB-booted Pi OS Lite; also from Amiberry Workbench via `host-quit`/`host-run` | Rely on a desktop automounter |
| ARM64 SBC | as Pi where KMS/Mesa exists; else windowed under X11/Wayland | as Pi | as Pi or desktop entry | Guarantee GPU acceleration on vendor-blob boards |
| Linux AMD64 | Desktop: hide/minimise own window, Amiberry opens its own full-screen window; console: as Pi | as Pi + user-chosen Amiga Forever copy | Desktop entry / CLI | — |
| Windows | Hide own window while Amiberry runs | `%AMIGAFOREVERDATA%\Shared\rom`, `C:\Users\Public\Documents\Amiga Files\Shared\rom`, `%USERPROFILE%\Amiberry\ROMs`, sticks | Start menu, exe | — |
| macOS | Hide own window | `~/Documents/Amiberry/ROMs`, sticks, user-chosen folder | App bundle | IPC socket in Mac App Store builds |

### Recommendations

1. **Treat THEA1200 as a stick target, not a runtime target (for now).** The launcher (running on Pi/PC) should write sticks that THEA1200 can use as-is: exFAT or FAT32-MBR, THEA1200 WHDLoad Package present, games as `.lha`/`.adf`/`.hdf`/`.iso`, multi-disk games as `.m3u` with relative paths, folders split to stay under the per-directory limit. DMS/ZIP/7z must be converted or unpacked for THEA1200 (format work belongs to the archive research).
2. **Keep the native-code route open.** Design the launcher so it can run on a small armhf/aarch64 Linux with SDL2 + GLES and little RAM (no browser engine), so a THEA1200/THEA500 port is possible if a host-run path is confirmed. This argues for Rust or Go with SDL rather than an Electron-style TypeScript app.
3. **Launcher owns the emulator process.** Spawn Amiberry with a generated config, wait for exit, then reclaim the display. For "return to launcher" from inside the Amiga, ship a Workbench drawer with an icon that runs `host-quit` (no Native Code needed). Offer "start launcher from Workbench" via `host-run` only where the user enabled Native Code.
4. **ROM discovery order:** stick(s) → `THEA1200/Kickstarts` (with a one-time licence notice) → Amiberry ROM folder → Amiga Forever (Windows env var/path, or a folder the user picks) → otherwise show the Amiga Forever shop link (spec). Identify by CRC32/SHA-1 (section 6), decode `AMIROMTYPE1` with `rom.key` or simply pass the encoded file plus `rom.key` to Amiberry.
5. **Pi image:** default to "launcher on SD/OS stick, games on any stick" with udisks2 mounting; offer an all-in-one USB image later once the THEA1200 partition question is answered.
6. **Controllers:** use SDL's gamepad API with the community DB plus a user DB; accept left-stick axes as d-pad, because THEGamepad reports its d-pad as axes on Linux/Windows.
