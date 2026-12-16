# THEA1200 route B: an Amiga front end in Workbench mode

Research date: 2026-12-16. Builds on `thea1200-route.md` (§3, §4, §7, §9), `platforms.md` §1 and `../design/stick-catalog.md`; facts there are not repeated.
Scope: official device features only (Workbench mode, RGL's published downloads, the emulator's standard Amiga-side interfaces). No host code, no firmware, no exploits.
Marks: **verified** = checked in a source, a file or a local run (named); **inference** = my conclusion; **not verified** = open.

Local runs: Amiberry 8.5.0 (`/workspace/arl-cache/amiberry`), the user's Kickstart 3.1 A1200 ROM read in place, a temporary copy of the user's Amiga Forever `workbench-311.hdf`, a host directory as `DH2:` (the stick). Nothing of the ROM or the Workbench image is in the repository.

## 0. Answers in brief

| Question | Answer |
|---|---|
| ADF games from the front end (1) | Possible with official means: the front end asks the emulator to put the ADF into DF0: and restarts the Amiga, which then boots the game as a real A1200 would. RGL's own `floppy` tool (in RGL's THEA1200-tools download) does the insert through RGL's emulator interface; the standard UAE call (trap 5, Host-Tools' `host-disk`) is the alternative. Verified locally on upstream Amiberry; **on the device it needs probe 2** (§7). WHDLoad installs built from the user's ADF are a better experience (quit key returns to ARL) but cover only some games (§1.3). Amiga-side image loaders cannot boot custom trackloaders (§1.4). |
| WHDLoad from Workbench (2) | Works: WHDLoad 20.1 started from a Shell script under Kickstart 3.1 ran Trap Runner and returned to the script with RC 0 after the quit key (F10), verified locally. On the device: RGL's package ships WHDLoad; Kickstart images via `Assign DEVS: DH2:THEA1200 ADD` (resolves locally, §2). Quit returns only by key (F10 or the slave's key); WHDLoad has no pad quit. |
| Screen (3) | The device's RTG is RGL's own driver (`System:Devs/Monitors/RTG`, verified from RGL's `tvsafe` tool); the Workbench is Cloanto's Amiga Forever edition, whose image carries Picasso96 (verified in the user's copy). Open the screen with `BestModeID` + `OpenScreenTags` (OS API, works with any RTG system); 16-bit depth, because every cover has its own 256-colour palette. |
| Boot hook (4) | One AmigaDOS install script run in Workbench (`Echo >> S:User-Startup`), verified locally on the RDB image; PC-side FFS writing only later (§4). The System image is on the stick, so removing the stick removes ARL entirely; only Boot mode stays on the device. |
| Toolchain, local test (5) | See §5. The user's Workbench 3.1 HDF is the right local stand-in: it has the same `Startup-Sequence_HardDrive 46.1 (20.6.11)` as the device. |
| Device test (6) | Yes, one: probe 2 (§7), 10 commands, `execute DH2:probe2`. |
| RGL's WHDLoad package: Linux code? | See §6. |

## 1. ADF games started from the front end

### 1.1 What the device itself offers (verified)

| Fact | Source |
|---|---|
| System Manager (Work drawer), Media tab: "allows virtual floppy drive images (adf files) to be selected from a USB stick and inserted into four virtual floppy drives". Display tab exists "to adjust how an OCS/ECS/AGA mode will look prior to launching an OCS/ECS/AGA game from Workbench" | https://retrogames.biz/support/thea1200/workbench/ |
| Leaving Workbench: hold HOME > 2 s, "close Workbench and end your session (essentially the same as powering off an original Amiga)"; then the options menu offers "Start Workbench: Start a new Workbench session" | same; manual v1.0.3 p. 24–25 |
| RGL publishes `THEA1200-tools.lha` (50 KB, SHA-256 `a1dae2a6…41baf2`, matches the page) for Workbench installations; "THEA1200 RTG driver is also required, which is not provided in this download", i.e. the device's own Workbench has it | https://retrogames.biz/support/thea1200/thea1200-tools/ (downloaded 2026-12-16) |
| The archive holds eight AmigaOS hunk executables (`file`: "AmigaOS loadseg()ble executable") built with VBCC: `floppy`, `media_insert`, `cdrom`, `playlist`, `prefs`, `mount_status`, `umount`, `tvsafe`, and an Installer script `Install-RedquarkTools 1.0 (27.10.2026)` that copies them to `C:` | archive contents |
| `floppy`: `usage: floppy [insert\|list\|eject\|enable] <drive 0-3> <filename>`; messages "Could not insert %s on DF%d", "DF%d: inserted, file not available %s" | strings |
| `playlist <opts> <path>`: `-a <path>` "Path to playlist as an Amiga path", `-c` "Use playlist filename in configuration", "Amiga paths must be visible to the host" | strings |
| `prefs list \| get <pref> \| set <pref> <value>`; prefs include `cpu_speed` (7MHz, 14MHz, 25MHz, max), `cpu_jit` (off, cpuonly, cpufpu), `gfx_*` display settings, sound volumes | strings |
| How they talk to the emulator: through the classic UAE `uaelib` entry `0xF0FF60` (the address is in the tools' data hunk) with **RGL-private call numbers 0x7F–0x8C**. `floppy insert` does `Lock(file)` and calls number 0x7F with the drive and the lock, so it takes an Amiga path on a host-mapped volume such as `DH2:` | disassembly (capstone 5.0.9) of `floppy` |
| `tvsafe` edits `System:Devs/Monitors/RTG.info`: the device's System volume is called `System`, its RTG monitor `RTG` | strings |

Inference: these are the command-line tools behind System Manager's Media and CPU tabs. So inserting an ADF from a program in Workbench mode is a feature RGL built and published, not a side door.

Not verified: whether the device's built-in Workbench already has them in `C:` (probe 2 lists `C:floppy`); RGL's licence for redistributing them (none stated) → ARL must not ship them; the user installs RGL's download, or ARL fetches it from retrogames.biz with the published checksum (as for WHDLoad, `decisions.md`), which needs the user's decision.

### 1.2 Option b: emulator floppy change, then restart

Flow: front end → `floppy insert 0 <adf>` (or the UAE call below) → optionally `prefs set cpu_jit off` → `ColdReboot()` → Kickstart boots DF0: (boot priority 5 beats the hard disk's 0; verified locally, on the device probe 2) → the game runs on the emulated drive hardware, so any loader works that works with that ADF in a real drive.

Standard UAE interface, for comparison:

| Fact | Source |
|---|---|
| uaelib call 5 `InsertDisk(name, drive)` copies a host path into the drive's pending configuration; call 1 `GetUaeConfig` reports drive state and image names | Amiberry `src/uaelib.cpp` (master 2026-12-15): https://github.com/BlitterStudio/amiberry/blob/master/src/uaelib.cpp |
| Only calls 88–95 (except 93) and 97 need "Native Code"; 1, 5 and 85 do not | same, `uaelib_host_trap_requires_native_code` |
| RGL's THEA500 fork kept calls 1, 5 and 85 unchanged | https://github.com/retro-games-ltd/redquark-amiberry-rb/blob/redquark-v3_3/src/uaelib.cpp |
| Host-Tools `host-disk insert <drive> <file>` (GPL-3): Amiga path → host path (call 85), then calls 1 and 5, polls call 1 until the drive holds the disk; needs only `uae.resource`, not Native Code | https://github.com/BlitterStudio/host-tools/blob/v2.10/src/host-disk.c ; README |
| On the THEA1200, call 85 works for `DH2:`: in the user's test `host-run` printed "Failed to run on host: sh", which in its source comes after a successful path translation of `DH2:ARL-Probe/arl-probe.sh` | `thea1200-route.md` §9 + `host-run.c` (inference from source and output) |

Local runs (verified, upstream Amiberry 8.5.0, A1200, KS 3.1, 68020, 2 MB chip + 8 MB Z3, ZorroIII RTG board):

| Run | Result |
|---|---|
| Kickstart only, boot from a host directory; script runs `host-disk insert 0 DH2:…/arl-test.adf`, then `arl-reboot` | `Inserted … in DF0:`, RC 0; after the reset the test disk booted from DF0: and wrote `DH2:…/boot.txt` (so `DH2:` is mounted when booting from a floppy) |
| The user's Workbench 3.1 HDF (RDB, one partition `DH0`, boot priority 0, `DOS\3`), hook in `S:User-Startup`, probe 2 of §7 | info files written, insert RC 0, reboot, test disk booted from DF0: ahead of the hard disk |
| Same with `host-disk` removed (fallback branch) | RGL's `floppy` answers "Could not insert …" and "drive not available": upstream Amiberry lacks RGL's private calls, as expected; the script flow works |

What the reboot route cannot do (inference unless marked):

- Return: a booted game has no way back but a reset. On the device that is HOME (2 s) → Start Workbench, a new session; whether that session starts with empty drives is **not verified** (probe 2, step 4). If DF0: kept the disk, the game would boot again.
- Machine: the Workbench session's model stays (A1200/A4000, Kickstart 3.1, AGA, fast RAM, RTG board). Games that need Kickstart 1.3, OCS/ECS-only behaviour or no fast RAM fail as they would on a real A1200; only CPU speed and JIT can be changed (`prefs`). Media Access, by contrast, picks a per-program model and Kickstart (manual p. 34). Share of affected ADF games: not verified.
- Multi-disk: the front end is gone when the game asks for disk 2. RGL's `playlist` tool loads an `.m3u` into the emulator; in Media Access disk changes are HOME + R (manual p. 20). Whether that hotkey works for a playlist loaded from Workbench: **not verified**. Games that read DF1: can get disk 2 there.
- Writes: the emulator may write to the ADF (save games, high scores); ARL should hand over a copy if the user wants the original untouched (inference).

### 1.3 Option a: WHDLoad installs made from the user's ADF

How a WHDLoad version differs from an ADF: an ADF is the disk as sectors; a WHDLoad install is (1) a slave, 68k code written by hand for specific original releases that patches the game's loader, protection and OS dependencies, (2) the game data in the layout that slave reads, and (3) for 40% of games a Kickstart image. ARL cannot generate (1); it can supply (2) from the user's ADF when the install reads data an ADF can hold, and (3) is on the stick already (RGL's package).

Counts (verified, https://www.whdload.de/download.html, `WHDLoad_usr.readme` 20.1): 2,722 game installs, 884 demos, 104 magazines, 37 cracktros, 4 applications (3,751). `db/refs.txt` links freely downloadable images for 355 games.

Data method, census of all 433 game installs in three of whdload.de's weekly bulk archives (`WHDIGames0-9`, `E-F`, `U-Z`, 14.12.2026; 16% of all games), classified by the install script's `(set #version N)` line (0 RawDIC, 1 Patcher, 2 DIC, 3 Files, 4 CD, 5 SingleFile, 6 Arcadia), `.islave`/`.imager` files and DIC/copy calls; all 119 RawDIC imagers parsed with `RawDIC.i`'s track table:

| Data the slave reads | Installs | Share (95% CI) | From a standard ADF? |
|---|---|---|---|
| Files copied from AmigaDOS disks | 221 | 51% (46–56%) | Yes: extract the files from the ADF's file system |
| DIC images (`Disk.N` = sector dump) | 80 | 18% (15–22%) | Yes: `Disk.N` is the ADF (55 full size, 17 truncated with `SIZE=`, 36 skip a track, 33 of them track 1, the Copylock track) |
| RawDIC, all tracks standard | 21 | 5% | Yes, through `RawDIC INPUT=<adf>` (68k code, runs on the Amiga side) |
| RawDIC with a custom MFM decoder | 71 | 16% (13–20%) | **No**: needs IPF or warp dumps; RawDIC: "Input file format is incompatible with decoder" |
| RawDIC imager not parsed | 3 | 1% | unknown |
| Patcher imager | 7 | 2% | probably no (not verified) |
| Arcadia, CD, SingleFile, data included | 14 | 3% | n/a |
| Several releases with different methods | 16 | 4% | depends on the release |

All methods of an install fed by an ADF: 326/433 = **75%** (CI 71–79%); only for some releases 3%; none 22%. A `.islave` was in 28 of 100 seeded-random info pages (census 24%), Kickstart images in 38/100 (census 40%: 141 × `kick34005.A500`, i.e. Kickstart 1.3). The slave flag `WHDLF_Disk` is obsolete ("starting WHDLoad 0.143 this flag is obsolete and ignored", https://www.whdload.de/docs/autodoc.html) and is no classifier (set in 6 of 79 DIC installs; Trap Runner's DIC slave has flags `$1006`).

How strict (verified): "all installs are written to work with an ORIGINAL, which means that an install will usually not work with versions which have been altered in any way" (https://www.whdload.de/). Of the 226 slaves with source, 112 (50%) compute `resload_CRC16` over loaded data and 157 (69%) can stop with `TDREASON_WRONGVER` (exit code 109), e.g. Wolfchild compares the boot data's CRC with `$6ed9`. Install scripts check nothing (0 of 433). WHDLoad itself does not check disk images (it does check Kickstart images). Readmes name supported releases ("Supports 3 versions (SPS 478, …)", "SPS1134 isn't supported", "will only work with the original version", a few "support famous crack by Unit A"); 71 of 433 cite SPS/IPF ids.

Inference: a standard ADF of a custom-format game cannot be an original dump, so it is a crack or remaster and will usually be rejected; ADFs of standard-format originals (DIC, Files, standard RawDIC) work if they are of a supported release. ARL cannot tell beforehand except by checksums of known dumps (no public table) or by starting the game (exit code 109 = wrong version).

Building the data on the PC (inference): DIC → copy the ADF as `Disk.N` (WHDLoad reads variable-size images, so a full 901,120-byte image also serves a truncated install); Files → copy the files the install script copies from the ADF's file system (Rust FFS/OFS reader, §4); RawDIC standard tracks → needs RawDIC's 68k code, so either on the device (`RawDIC SLAVE=… INPUT=<adf>`) or in Amiberry on the PC. The official install template also accepts ADFs through `diskimage.device` (Aminet `disk/misc/diskimage.lha`).

Licences and downloads (verified): whdload.de has no terms of use; footers "© 1996-2026 Bert Jahn, All Rights Reserved". **`www.whdload.de/robots.txt` disallows `/*.lha$`** (and `/games/all.html`), so ARL must not fetch install archives automatically from there; `archive.whdload.de` (weekly bulk archives) has no robots.txt. Install readmes mostly have only a warranty disclaimer; a few have their own licences (Zeewolf GPLv3; five non-commercial no-derivatives). RawDIC: "freely distributable unless no changes are made to the archive"; Patcher freeware; DIC no licence text (source https://github.com/wepl/wtools); WHDLoad: "All rights reserved. Commercial use is only allowed with an explicit, written permission". No maintained open-source PC tool turns ADFs into WHDLoad installs (checked: `leifo/wim.py`, Python 2, 2013–2019, did this for DIC installs; others are slave sources).

Consequence: option a needs either the user to download each install in the browser (ARL opens the game's whdload.de page and picks the file up from the download folder) or Bert Jahn's permission for automatic downloads (e.g. from `archive.whdload.de`). That is the user's decision; asking is outside this research.

### 1.4 Option c: purely Amiga-side image loaders

Game classes: (a) DOS games loading files through dos.library; (b) loaders using trackdisk.device (the boot IORequest, or opening it themselves); (c) custom hardware loaders that program the disk DMA (`DSKPTH`/`DSKLEN`, CIAs), including NDOS disks with standard sectors; (d) copy-protected disks (an ADF cannot hold protection, so ADFs of such games are cracks and fall into a–c).

Mechanism (verified): Kickstart 2.0+ boots any boot node; floppies by bootblock (code called with A1 = the device's IORequest, A6 = SysBase), DF0: priority 5 (Devices manual, https://discmaster.textfiles.com/file/18/Amiga%20Developer%20CD%20v2.1.iso/Reference/HTML/Devices_Manual_guide/node007C.html?html=true). RAD: (in the ROM) survives a warm reset and can be booted from the boot menu, which a 1993 article reports for "some games… reasonably standard"; ramdrive.device needs MEMF_KICK memory.

Existing tools (verified unless marked):

| Tool | Boots an image? | Licence | Source |
|---|---|---|---|
| RAD:/ramdrive.device + ADFer (writes an ADF to RAD:) | Yes, from the boot menu; automatic by priority not verified | OS / not stated | https://aminet.net/package/disk/misc/ADFer |
| vdisk.device 3.8 (2012) | AUTOBOOT units with BootPri; bootblocks "unused at this time" (so probably DOS boot only, inference) | Freeware, archive must stay unchanged, no commercial bundling | https://aminet.net/package/disk/misc/vdisk38 |
| trackfile.device 2.50 (O. Barthel, 2026-12-09) | No: mounts with BootPri −128 through dos.library; MFM raw reads compiled out by default | **MIT** source; binary only in commercial OS 3.2 | https://github.com/obarthel/trackfile-device |
| diskimage.device (Böckelmann 2006; Wikström 52.35 2015), fmsdisk.device 5.01, adf.device 1.3, MountADF etc. | Mount only (fmsdisk: "all functions, beside Booting") | various, partly unstated | Aminet `disk/misc` |
| WHDLoad kickemu (`kick13.s`, `kick31.s` in the dev package) | **Yes, inside WHDLoad**: `DISKSONBOOT` puts `Disk.1` into DF0:, `_bootblock` hook, trackdisk reads/writes go to `Disk.N`, `TRDCHANGEDISK`; `TD_RAWREAD` aborts | kickemu source public domain; WHDLoad © Bert Jahn | https://whdload.de/whdload/WHDLoad_dev.lha (verified via the dev package) |
| GenericKick 1.8 (JOTD & Wepl) | No: runs a program from `data/`, not an ADF | PD source | https://whdload.de/apps/GenericKick.html |
| VFloppy (2021, pre-alpha) | Claimed, method and source unknown | none | https://github.com/patapik/VFloppy |

No ready "boot an ADF from hard disk" tool was found (Aminet and GitHub searches; EAB not checked). PiStorm/Emu68 have no floppy emulation; MiSTer and Gotek do it in hardware.

| Class | RAM-disk reboot (RAD:, vdisk) | Own reset-resident trackdisk replacement (from trackfile.device) | Generic kickemu slave, `Disk.1` = ADF | Per-game WHDLoad slave | Emulator floppy (option b) |
|---|---|---|---|---|---|
| (a) DOS | Yes | Yes | Yes (KS 1.3 or 3.1) | If the release matches | Yes |
| (b) trackdisk loaders | Partly (IORequest is ramdrive's) | Yes | Yes, except `TD_RAWREAD` | Yes | Yes |
| (c) hardware loaders | No: the emulated drive is empty | No | No | Supported releases only | Yes |

Why (c) cannot work Amiga-side (inference): the loader starts DMA on the drive hardware and waits for `DSKBLK`; trapping that needs an MMU, which the 68020 lacks, or per-game patching, which is what WHDLoad slaves are.

Share of class (c): no public figure. Wikipedia: "most full-price commercial Amiga games had some form of custom disk format and/or copy protection" (https://en.wikipedia.org/wiki/Amiga_Disk_File). A random sample of 60 WHDLoad game installs: 29 (48%) need Kickstart emulation (the game uses the OS), 31 (52%) do not; so roughly 35–52% of WHDLoad-installed games load through the disk hardware (±13 points; inference). So an Amiga-side loader covers about half of the games at best.

Side effects (verified): Kickstart 40.068's Early Startup menu offers boot device, active devices, "Disable CPU Caches", PAL/NTSC and chip type (Original/Enhanced/Best), but no fast-RAM switch (strings of the user's ROM; https://wiki.amigaos.net/wiki/AmigaOS_Manual:_Early_Startup). Degraders exist (BootControl 2.1 shareware, Degrader 1.30, BootCACHE with source).

Assessment: of these, only the **generic kickemu slave** is worth building, as the fallback if probe 2 fails: a small slave from the public-domain `kick13.s`/`kick31.s`, `Disk.1` = the ADF, Kickstart from RGL's package; it gives a clean machine, Kickstart 1.3 and the WHDLoad quit key for OS-friendly ADFs. Not verified with real games; generic slaves lack the per-game fixes.

### 1.5 Other options

| Option | Assessment |
|---|---|
| Hand the ADF to the carousel's Media Access | No documented way from Workbench; rejected |
| Run the game's bootblock in the running session (no reset), disk inserted by the emulator | Same exit problem as a reset, worse compatibility (OS, RTG and fast RAM already set up); rejected (inference) |
| Kickstart's Early Startup Control (both mouse buttons at reset): choose the boot device, switch off CPU caches | Manual fallback for the user if DF0: keeps booting; documented in the A1200 manual, not tried on the device |
| Install the game with WHDLoad's own installer on the device (ADF in DF0: via `floppy`, then DIC/RawDIC) | Turns option b into option a for RawDIC installs; needs Installer 43+/44 scripts to run unattended; later (inference) |

### 1.6 Ranking for ADF games

| Rank | Option | Coverage of real games | Risk | Device test |
|---|---|---|---|---|
| 1 | b: emulator floppy change + reset (RGL `floppy` or UAE call 5) | Every ADF that runs on an A1200 with Kickstart 3.1 and the session's RAM, all loader classes, as with a real drive. Not: Kickstart 1.3-only games; multi-disk depends on `playlist` | Medium: undocumented use of RGL's tools; return by HOME menu (two steps); whether drives empty on a new session is open | **Yes, probe 2** |
| 2 | a: per-game WHDLoad install from the ADF | Up to 75% of the 2,722 installs can take ADF data (DIC, Files, standard RawDIC), minus releases the slaves reject (69% of slaves with source check the version); best quality (quit key, KS 1.3, fixes) | Low technically (verified locally); high effort per game type; install downloads need the user or the author's permission | No (WHDLoad from Workbench verified; first front-end build will show it on the device) |
| 3 | c: generic kickemu slave, `Disk.1` = ADF | OS-friendly ADFs, roughly half of the games (inference); KS 1.3 possible; quit key | Medium: no per-game fixes; not tried | No |
| 4 | c: RAM-disk reboot, own trackdisk replacement, mount tools | DOS games and part of the trackdisk loaders | High effort or low coverage | — |

Combination: b for every ADF; a where an install exists and accepts the ADF (better experience); 3 only if b fails on the device.

## 2. WHDLoad from Workbench

| Item | Finding |
|---|---|
| Start and return | Verified locally: `DH2:whd/WHDLoad TrapRunner.slave PRELOAD` from a Shell script (Kickstart 3.1, no Workbench files needed), F10 (the slave's `ws_keyexit` $59) → WHDLoad restores the OS and the script's next line runs (`WHDLoad returned RC=0`). A front end calls it the same way (`SystemTags`, synchronous) and redraws afterwards |
| Which WHDLoad | `DH2:THEA1200/whdboot/WHDLoad` from RGL's package (already on every Media Access stick; RGL's booter runs it the same way, with `AmiQuit` afterwards instead of returning), or the official download (`decisions.md`). Version in RGL's package: see §6 |
| Kickstart images for kickemu slaves | WHDLoad looks in `DEVS:Kickstarts/`; RGL's package has `THEA1200/Kickstarts/kick40068.A1200` etc. with `.RTB` files. `Assign DEVS: DH2:THEA1200 ADD` makes `DEVS:Kickstarts/…` resolve there without copying. Verified locally as far as possible without a real ROM: with a 6-byte dummy `DH2:THEA1200/Kickstarts/kick34005.A500` and a kickemu slave (1st Division Manager, `ws_kickname` "34005.a500"), WHDLoad 20.1 opened `devs:kickstarts/kick34005.a500` through the multi-assign and failed only on reading it ("DOS-Error #219 (seek failure)"). Started with `NOREQ`, it repeated that error 6,003 times in 60 s and never returned; whether `NOREQ` causes the loop is not verified, but the front end should check the Kickstart files (size) before starting WHDLoad. Docs: WHDLoad looks in `DEVS:Kickstarts/` and since 17.0 also in `WHDCOMMON:`; no option changes the path; image + `.RTB` needed; Cloanto ROMs work renamed, with `rom.key` (https://www.whdload.de/docs/en/need.html) |
| Version, options | WHDLoad 20.1 [build 7190] (13.10.2026) is current (21.0 in the history, not in the packages). Return codes: 0 OK, 5 Preload cancelled, 10 error, 20 out of memory, 100+reason (109 = wrong version). Useful options: `Preload`, `NoWriteInfo` (else it rewrites the icon), `SplashDelay=0`, `SavePath`/`SaveDir`, `Data` (directory, or an lha/zip archive through `WHDLoad.VFS` since 20.0), `NoNetwork`; global ones in `S:WHDLoad.prefs` (https://www.whdload.de/docs/en/opt.html) |
| Quit key | Default `$59` (F10), set per slave in `ws_keyexit` (census: `$59` 283, `$5D` 124, `$46` 9); works when the VBR can be moved (68010+, true here) or the slave supports it. The catalog should carry the key so the front end can show it |
| Quit on the gamepad | WHDLoad has no pad-quit option; only slaves can (12 of 433 readmes: CD32 pad Reverse+Forward+Play). On THEA1200 RGL's per-program mapping can put a key on a pad button (manual p. 38), whether that applies in Workbench mode: not verified |
| Memory | Census slaves: BaseMem (chip) 512 KiB in 74%, max 2 MiB; ExpMem median 256 KiB, 90th percentile 896 KiB (the Kickstart image goes there); BaseMem + ExpMem median 768 KiB, 93% ≤ 2 MiB. Plus preloaded data (≤ 901,120 B per disk image), WHDLoad itself (162,674 B) and a copy of the chip memory it takes over (size not documented). A1200 preset 10 MB (local: 2 MB chip + 8 MB fast) is ample; the 2 MB fast-RAM configuration the user saw is tight for multi-disk games with `Preload` (inference). The front end frees its cover cache and closes its screen before starting WHDLoad |
| RTG Workbench | Manual: when "an AGA game is launched from Workbench, then the image size, position, centring and crop settings will be applied while that program is running" (p. 29), i.e. RGL expects games to be started from the RTG Workbench. WHDLoad docs: works with Picasso96 if `FakeNativeModes` = NO; since 18.6 it disables Picasso96 board interrupts; the game runs on the native chipset (`Docs/en/bugs.html` in the dev package; autodoc). With RGL's own driver: not verified. The front end closes its RTG screen before starting WHDLoad and reopens it afterwards (inference) |

## 3. Screen

| Item | Finding |
|---|---|
| RTG on the device | RGL's own driver ("THEA1200's built in custom ReTargetable Graphics (RTG) driver", Workbench page), monitor `System:Devs/Monitors/RTG` (verified, `tvsafe`). Emulator side: UAE ZorroIII RTG board, 4 MB, hardware sprite, "Requires kickstart 40068", "Requires fastmem" (the device config the user supplied) |
| API | Not verified on the device. Amiga Forever's Workbench 3.1 image (the user's copy) carries Picasso96 (`Storage/Monitors/UAE`: "Picasso96 40.42 (27.05.99)", `BOARDTYPE=uaegfx`): `Libs/Picasso96API.library`, `Libs/Picasso96/rtg.library`, `uaegfx.card`, `emulation.library`; no `cybergraphics.library`; the `UAE` monitor waits in `Storage/Monitors`, i.e. RTG is off in that image until it is copied to `Devs/Monitors`. Probe 2 lists `SYS:Libs` and `SYS:Devs/Monitors` on the device |
| Opening the screen | OS calls only: `BestModeID(BIDTAG_NominalWidth 1280, BIDTAG_NominalHeight 720, BIDTAG_Depth 16)` then `OpenScreenTags(SA_DisplayID, SA_Width 1280, SA_Height 720, SA_Depth 16, SA_Quiet, SA_ShowTitle FALSE, SA_Type CUSTOMSCREEN)`. Every RTG system that Workbench can use registers its modes in the display database, so this works whether the driver is P96 or RGL's own (inference). Pixels: `p96WritePixelArray` when `Picasso96API.library` opens (AF image), `WritePixelArray` of `cybergraphics.library` when that opens (AROS), else `WriteChunkyPixels` (graphics V40, in Kickstart 3.1) on an 8-bit screen. Headers: P96Develop and the CyberGraphX DevKit come with the AmigaPorts toolchain (§5) |
| Depth | 16 bit. Catalog covers are 256-colour ILBMs with their own palettes (`stick-catalog.md`); on an 8-bit screen only one palette can be shown at a time. 1280×720×2 B = 1.8 MB of the 4 MB board memory |
| AGA fallback | 640×512 PAL interlace or 640×256, 8 planes, one shared palette: covers have to be remapped (CPU) or written by ARL with a common palette (a catalog 1.1 addition). Needed only without RTG (e.g. an AGS-style hard file, §4); the Workbench needs A1200/A4000 with RTG (manual p. 34) |
| Speed (inference, not measured) | Grid moves with `BltBitMap`/`BltBitMapRastPort` from off-screen bitmaps; on UAE's RTG board these blits are done by the host, so scrolling does not depend on the 68020 (true for P96 + uaegfx; RGL's driver not verified). Decoding one cover (ByteRun1, 8 planes → chunky → RGB565 via CMAP, 25,920 pixels) is roughly 1–2 M cycles in C: ~0.1 s at 14 MHz without JIT, a few ms with JIT. Keep decoded covers in fast RAM (52 KB each; 10 MB preset → ~100 fit) and decode ahead of scrolling. Measure on the first build (§9) |

## 4. Boot hook

| Option | Assessment |
|---|---|
| Install script run once in Workbench (recommended) | `execute DH2:ARL/install`: if `S:User-Startup` lacks the marker, append three lines (`If EXISTS DH2:ARL/start` / `Execute DH2:ARL/start` / `EndIf`). Uses Workbench's own file system, works for any image format; verified locally (an `Echo >>` into `S:User-Startup` of the RDB image). `DH2:ARL/start` runs the front end; deleting `DH2:ARL` turns the hook into a no-op. Undo: the script keeps `S:User-Startup.pre-arl` |
| Write the image from the PC (Rust) | Needs the image's file name and format on the stick (not verified: the System volume is `System`; RDB or not; FFS variant) and a crate that writes FFS safely. Best candidate: `amiga-ffs` 0.5.0 (2026-12-02, MIT/Apache-2.0, no dependencies, no `unsafe` found; changes existing volumes via `Mutator`, keeps DirCache, `validate()`/`repair()`, 242 unit tests + ~13.5k lines of integration tests; README claims differential tests against xdftool and a real KS 3.1, and fuzzing) with `amiga-rdb` 0.5.0 for RDB images. Risks: three months old, one maintainer, pre-1.0, safety claims from its own README. Others: `fs-amiga` 0.2.3 refuses DirCache volumes; `atlas-affs` alpha; `affs-read` read-only; floppy-only crates (`format198x-commodore-amiga-adf` GPL, `adflib` archived). C ADFlib (LGPL-2.1) calls DirCache writes "not tested" and RDB "experimental"; amitools (GPL-2) only as an outside cross-check. Sources: crates.io, https://github.com/sidick/amiga-ffs-rs , https://github.com/adflib/ADFlib , https://github.com/cnvogelg/amitools. If used: work on a copy, `validate()` before and after, refuse PFS3/SFS, swap in atomically |
| Order at boot (verified in the user's AF image, same version string as the device) | `Startup-Sequence_HardDrive 46.1`: monitors from `DEVS:Monitors`, `AddDataTypes`, `IPrefs`, `ConClip`, `Path`, then `S:User-Startup`, then `S:AFShared-Startup`, then `LoadWB`. So RTG modes exist when the hook runs; a front end started synchronously from the hook holds back `LoadWB` until it quits, which is what we want (Workbench appears only after "Quit to Workbench") |
| Boot mode = Workbench, no stick | Not documented ("To enable Workbench mode you must insert a … USB stick", manual p. 23); not verified |
| AGS-style `.hdf` in Media Access | One selection per start, no Boot-mode change. Without the device's System image there is no RTG driver and no Workbench; ARL may not ship AmigaOS files, so the image would hold only ARL, free tools and WHDLoad (fetched). AGA screens only; whether RGL's `floppy`/`prefs` calls work outside Workbench mode is not verified. Keep as fallback |
| ARL ships no OS files | Both routes add only ARL's own files; RGL's tools and WHDLoad come from their official downloads |

## 5. Toolchain and local testing

### 5.1 Compiler

| Item | Finding | Source |
|---|---|---|
| Newest release | AmigaPorts m68k-amigaos-gcc **v16.2-rc28, 2026-12-11** (release candidates about weekly; final 16.2 tracked in issue #199) | https://github.com/AmigaPorts/m68k-amigaos-gcc/releases/tag/v16.2-rc28 |
| Contents | GCC 16.2.1, binutils 2.47 (hunk output), libnix 3.2, clib2, newlib 4.6.0, vbcc/vasm/vlink; headers: NDK 3.2 R4, P96Develop 3.6.1, CyberGraphX DevKit 4.2, AHI, MUI and more | release notes; `sdk/` in the repo; listing of the Linux tarball |
| Size | x86_64 Linux tarball 69 MB, **about 280 MiB unpacked** (5,181 files) | release assets; listing |
| Build from source | "roughly 5 to 15 minutes" with `-j$(nproc)`; CI for rc28 incl. tests: 23 min; needs make, gcc, g++, flex, bison, gettext, rsync, libreadline-dev | `doc/build.md`; Actions run 48733764781 |
| Docker | `amigadev/crosstools:m68k-amigaos` (GCC 16.2, 331 MB compressed, updated 2026-12-14) | Docker Hub |
| Licences | Toolchain GPL-2 (repo), libgcc with runtime exception, libnix public domain, clib2 BSD-3, newlib BSD-style. vbcc/vasm/vlink: non-commercial only (we do not need them). NDK 3.2: free download from Hyperion, no licence text found; P96Develop: CC-BY | `COPYING-THIRD-PARTY.md`; https://aminet.net/dev/misc/NDK3.2.readme ; https://aminet.net/dev/misc/P96Develop.readme |
| Known issue | rc28: internal compiler errors at -O2/-O3 when tuning for 68040/68060 | release notes |
| Alternatives | bebbo's amiga-gcc moved to https://franke.ms/git/bebbo/amiga-gcc (default still GCC 6.5; AmigaPorts is its continuation). Bartman's vscode-amiga-debug 1.8.2: GCC 15.2 ELF + elf2hunk, no C library, made for demos | https://franke.ms/git/bebbo/amiga-gcc ; https://github.com/BartmanAbyss/vscode-amiga-debug |

Recommendation: the prebuilt rc28 tarball, unpacked under `/workspace/arl-cache/m68k-amigaos-gcc/`, with libnix (`-noixemul`), `-m68020 -O2`. NDK headers stay out of the repository.

### 5.2 Local test setup (verified for this research)

| Part | Setting |
|---|---|
| Emulator | `/workspace/arl-cache/amiberry/amiberry.sh -o amiberry_config=<host conf> -f <machine.uae> -G`, `SDL_VIDEODRIVER=offscreen`, `SDL_AUDIODRIVER=dummy`, own `AMIBERRY_HOME_DIR`/`AMIBERRY_CONFIG_DIR`/`XDG_RUNTIME_DIR` |
| Machine | `chipset=aga`, `cpu_model=68020`, `chipmem_size=4`, `z3mem_size=8`, `gfxcard_type=ZorroIII`, `gfxcard_size=4`, `kickstart_rom_file=/workspace/arl-roms/amiga-os-310-a1200.rom` (read in place; host conf `rom_path=/workspace/arl-roms` for `rom.key`) |
| System image | A temporary copy of `/workspace/arl-workbench/workbench-311.hdf` under `/workspace/arl-cache/`: `hardfile2=rw,DH0:<copy>,0,0,0,512,0,,uae1` (RDB, partition `DH0`, volume `Workbench3.1`, `DOS\3`, boot priority 0) |
| Stick | `filesystem2=rw,DH2:Stick:<folder>,-128` |
| Changing the image | Boot once from a directory with boot priority 10 whose `S:Startup-Sequence` uses the image's own `C:Copy`/`Echo >>`, then `host-quit`; no PC-side FFS code needed |
| Driving it | IPC socket `$XDG_RUNTIME_DIR/amiberry.sock`: `SEND_KEY<TAB>89<TAB>1` / `…0` (F10), `SCREENSHOT`, `QUIT`. Results as text files in the stick folder |
| RTG | Amiberry installs its own `uaegfx.card`; the AF image has Picasso96 with the `UAE` monitor in `Storage/Monitors` (copy it to `Devs/Monitors`). Not tried yet |

### 5.3 AROS or the user's Workbench?

| | AROS m68k | User's Amiga Forever `workbench-311.hdf` |
|---|---|---|
| Availability | Free (AROS Public License 1.1). Amiberry ships `aros-rom.bin`/`aros-ext.bin` (2026-10-13); nightly boot ISO 2026-12-14, 156 MB (https://sourceforge.net/projects/aros/files/nightly2/) | Local only, never in the repository or CI |
| RTG | `p96gfx.hidd` in the ROM drives UAE's board; `cybergraphics.library` on the ISO; **no `Picasso96API.library`** | Picasso96 (`Picasso96API.library`, `rtg.library`, `uaegfx.card`); no `cybergraphics.library` |
| Startup | `S:Startup-Sequence` runs `S:User-Startup` | Same file and version as the device (`Startup-Sequence_HardDrive 46.1 (20.6.11)`, Cloanto) |
| Fidelity | Different OS: a pass proves little about 3.1 (old notes list SetPatch/IPrefs and 3.x datatypes problems: https://en.wikibooks.org/wiki/Aros/Platforms/68k_support) | Same Workbench edition as the device (inference from the identical startup files); only RGL's RTG driver and tools differ |

Conclusion: the user's Workbench image is needed for meaningful local tests and is enough; AROS is optional, for a free CI smoke test later. Both lead to one design rule: draw through a small pixel-writer layer with a Picasso96 back end (device, AF image) and a CyberGraphX back end (AROS, other systems), plus an 8-bit `WriteChunkyPixels` fallback.

## 6. RGL's THEA1200 WHDLoad package: is any of it Linux code?

The user's question: "If that package is executable code, we can run code, so we can build another loader for ADF files. Is it Linux code? If so, we can run ARL."

| Evidence | Status |
|---|---|
| Download from RGL's link (Google Drive id `1lEfCD88…`) at 19:07, 19:15 and 19:26 UTC | Each time "Google Drive - Quota exceeded"; **`file` on RGL's own copy not done** |
| Listing of the same package (v1.0.0) taken earlier today (`platforms.md` §1): `THEA1200/version.txt`; `THEA1200/Kickstarts/kick*.A500 … kick40068.A1200 …` plus `.RTB`; `THEA1200/whdboot/{AmiQuit, WHDLoad, boot-data.zip, keymaps/usa1, game-data/whdload_db.xml, save-data/{Autoboots, Debugs, Kickstarts (*.RTB), Savegames}}`; empty `Demos/ Games/ Programs/` | Verified earlier (names only) |
| It is Amiberry's WHDBooter layout. Amiberry's own set (`--download-whdboot`, local): `WHDLoad` and `host-quit` = "AmigaOS loadseg()ble executable"; `boot-data.zip` = 26 AmigaOS executables/libraries + 1 data file; `game-data` = text database; `save-data/Kickstarts/*.RTB` = data (Kickstart relocation tables) | Verified locally with `file` |
| `WHDLoad` is the Amiga program from whdload.de (20.1 in Amiberry's set); `AmiQuit` plays the part of Amiberry's `host-quit` (asks the emulator to quit, uaelib call 13, `thea1200-route.md` §2); keymaps, ROM images and the XML database are data | Inference from names and the matching layout |
| The emulator itself is on the device, not on the stick: the device's configuration points at `/usr/share/amiberry/kickstarts/kick40068_A1200.rom` | Device config supplied by the user |

Answer: no evidence of Linux code; everything in the package is either 68k AmigaOS code that runs inside the emulated Amiga or data, as in Amiberry's identical set (final `file` check pending a successful download). So "we can run code" holds for Amiga code, which is exactly route B: our own Amiga loader for ADF files is possible, and RGL's own Amiga tool `floppy` (§1.1) shows that the emulator lets Amiga programs change floppies. It does not reopen route A.

## 7. Device test: probe 2

Needed because three answers exist only on the device: does RGL's emulator accept the floppy change from a program, does a reset then boot DF0:, and what does "Start Workbench" do with the disk.

Files (`tools/thea1200-probe2/`; `python3 build.py --lha <lhasa>` builds the ZIP, to be published together with the Host-Tools source archive because of the GPL): `probe2` at the stick root and the folder `ARL-Probe2/` with `arl-test.adf` (our test disk), `arl-reboot` (44 bytes, ours), `host-disk` (Host-Tools 2.10, GPL-3, with licence and source note). Only freely redistributable files; RGL's `floppy` is used only if the device already has it in `C:`.

`probe2`:

```
; ARL probe 2: can a program put an ADF into DF0: and start it? Results: DH2:ARL-Probe2/
FailAt 21                                                 ; go on after an error
CD DH2:ARL-Probe2                                         ; work in the probe folder
Avail >info.txt                                           ; chip and fast memory
List >>info.txt SYS:Devs/Monitors SYS:Libs C:floppy ALL LFORMAT "%p%n" ; RTG driver files; RGL's floppy tool?
host-disk >disk.txt insert 0 DH2:ARL-Probe2/arl-test.adf  ; standard emulator call: test disk into DF0:
If WARN                                                   ; if that did not work,
  floppy >>disk.txt insert 0 DH2:ARL-Probe2/arl-test.adf  ;   try RGL's own floppy tool
EndIf
Wait 2                                                    ; give the drive two seconds
arl-reboot                                                ; restart the Amiga, like Ctrl+Amiga+Amiga
```

`S/Startup-Sequence` on `arl-test.adf` (bootable OFS disk "ARL-Test", nothing else on it; `Echo` is built into the Kickstart 3.1 shell):

```
; ARL test disk: this runs only when the Amiga starts from this disk in DF0:
Echo >>DH2:ARL-Probe2/boot.txt "The test disk started from DF0:."
Echo "ARL test: the test disk has started from DF0:."
Echo "Now hold HOME for two seconds and choose Start Workbench."
```

`arl-reboot`: `000003F3 00000000 00000001 00000000 00000000 00000002 000003E9 00000002 2C780004 4EEEFD2A 000003F2` = `movea.l 4.w,a6` / `jmp -726(a6)` (exec `ColdReboot()`).

Steps for the user:

1. Unpack the ZIP to the top level of the stick that holds the THEA1200's Workbench.
2. Workbench mode → Shell → type `execute DH2:probe2`.
3. The Amiga restarts. Note: the text "ARL test: the test disk has started from DF0:" (A) or Workbench (B; then: is there a disk icon "ARL-Test"?).
4. Hold HOME 2 s → Start Workbench. Note again A or B.
5. Switch off; send `ARL-Probe2/info.txt`, `disk.txt`, `boot.txt` (if any) and the two notes.

Reading the result:

| Observation | Meaning |
|---|---|
| `disk.txt`: `Inserted … in DF0:` | Standard UAE call 5 works on the device: the front end can insert ADFs itself |
| `disk.txt`: a `host-disk` error, and no `Could not insert` from `floppy` | RGL's `floppy` inserted the disk (it prints nothing on success) |
| Both errors | No program-driven insert; ADF games only through option a, the generic kickemu slave (§1.4) or Media Access |
| Step 3 = A, `boot.txt` has one line | A reset boots DF0: ahead of the System image: option b works |
| Step 3 = B with an ARL-Test icon | The disk went in, but the System image boots first (boot priority > 5); the front end would need the Early Startup menu or a lower priority: open question |
| Step 4 = B | "Start Workbench" empties the drives: the return path works |
| Step 4 = A (and `boot.txt` has two lines) | The disk stays in: the front end must eject it differently; hold HOME and choose Switch to Carousel |
| `info.txt` | Memory of the chosen preset; RTG libraries (`Picasso96API.library`?); whether `C:floppy` exists |

Locally (upstream Amiberry 8.5.0, user's WB 3.1 image, `S:User-Startup` running `probe2`): `Inserted … in DF0:`, reboot, `boot.txt` = "The test disk started from DF0:.", `info.txt` with memory, P96 files and `C:floppy` (copied there for the run).

## 8. Recommendation

1. **Send probe 2 to the user now** (§7; 10 commands, one line to type, about 10 minutes). It decides whether option b works on the device.
2. **ADF games: option b as the base, option a on top.**
   - b (emulator floppy change + `ColdReboot()`) is the only route that starts every ADF the way a real A1200 would, with RGL's own mechanism (`floppy`, `playlist`, `prefs set cpu_jit off`) or the standard UAE call. Return: HOME → Start Workbench, which brings the front end back through the hook. Limits: Kickstart 3.1/AGA machine of the session; multi-disk only through `playlist` (to verify).
   - a (WHDLoad from the user's ADF) where an install exists, its data can come from an ADF (75% of installs) and the slave accepts the release: quit key back to the front end, Kickstart 1.3 games through kickemu, WHDLoad's fixes. Needs the install archives: user downloads in the browser, or Bert Jahn's permission for automatic fetching (user's decision). Start with DIC (copy) and Files (extract) installs; RawDIC later.
   - c (Amiga-side image loaders) cannot start hardware loaders; only a generic kickemu slave (`Disk.1` = ADF) is worth building, and only if probe 2 is negative (§1.4).
3. **Build the front end WHDLoad-first** (§9): WHDLoad from Workbench is verified to return to the caller, and RGL's package is on every Media Access stick. Add the ADF launch when probe 2 is positive.
4. **Hook: an install script run once in Workbench** (`S:User-Startup` → `DH2:ARL/start`); PC-side FFS writing with `amiga-ffs` only if the user wants zero manual steps and the image format is known.
5. **Screen: 1280×720×16 through `BestModeID`/`OpenScreenTags`,** Picasso96 or CyberGraphX pixel writer, 8-bit fallback; measure cover decoding on the first build.
6. **Local testing with the user's Workbench 3.1 image** (§5.2), never in the repository; AROS optional for CI.
7. RGL's THEA1200-tools: ARL does not ship them. Whether ARL may fetch them for the user (published URL and SHA-256) is the user's decision.

## 9. Steps to a first working front end, and size

| Step | Content | Size (rough) |
|---|---|---|
| 0 | Probe 2 on the device (§7); toolchain rc28 under `/workspace/arl-cache/`; local setup of §5.2 with P96 switched on | no code |
| 1 | Catalog reader (`stick-catalog.md`): header and version checks, records by header sizes, strings, categories; a CLI mode that lists games (first test on the device without any graphics) | 300 lines C |
| 2 | Display: find mode, open/close the 1280×720×16 screen, pixel writer with P96, CyberGraphX and 8-bit back ends, off-screen bitmaps and blits, text with a bitmap font that ARL converts on the PC | 700 |
| 3 | Covers: ByteRun1 ILBM decoder, planar → chunky → RGB565 through the CMAP, cache in fast RAM, decode ahead | 350 |
| 4 | UI: grid, category tree, details page, focus and scrolling, input (keyboard, mouse, joystick/CD32 pad through `lowlevel.library` `ReadJoyPort`), "Quit to Workbench" | 1,300 |
| 5 | Launch: WHDLoad (drawer from the catalog, Kickstart assign, close screen, `SystemTags`, reopen); ADF (`floppy insert` or own uaelib calls 85/1/5 as in `host-disk`, `prefs set cpu_jit off`, `ColdReboot()`); `.m3u` (`playlist -a`); CD (`cdrom insert`) | 400 |
| 6 | Small state file on the stick (last game, favourites) | 150 |
| 7 | AmigaDOS scripts `ARL/start`, `ARL/install` (hook, backup of `S:User-Startup`) | 40 lines AmigaDOS |
| 8 | Rust side ("Prepare stick for THEA1200"): unpack WHDLoad `.lha` into drawers (catalog format 1) so games start without unpacking and keep their saves; build WHDLoad drawers from ADFs (§1.3); copy the front end and scripts to `ARL/`; fetch RGL's tools only with the user's consent | 800–1,200 lines Rust |

Total: about 3,200 lines of C, in line with the 2–5k of `thea1200-route.md` §4. Milestones: steps 1–2 + 5 (WHDLoad only, titles without covers) is the first version worth a device test; covers and categories follow; ADF launch after probe 2.

Catalog changes this implies (minor versions, `stick-catalog.md` rules): the slave's quit key per game (shown on the details page); WHDLoad options per game (Preload, custom options) if the launch-arguments string is not enough; optionally a shared-palette cover set for the AGA fallback.

## 10. Open questions

1. Probe 2: does RGL's emulator accept the floppy change from a program (UAE call 5 or RGL's `floppy`), does a reset boot DF0:, and does "Start Workbench" empty the drives?
2. Are RGL's THEA1200-tools already in the device's `C:`? (probe 2 lists `C:floppy`.) May ARL fetch `THEA1200-tools.lha` from retrogames.biz for the user, or must the user install it (RGL states no licence)?
3. RGL's RTG driver: does the device's System image have `Picasso96API.library` (probe 2), and are blits done by the host as with uaegfx?
4. File name, format (RDB or not) and size of the System image on the stick: only needed for a PC-side hook (the user can read the stick root on a PC).
5. Boot mode = Workbench without a stick: what does the device do?
6. In Workbench mode, does THEGAMEPAD appear to Amiga programs as a CD32 pad in port 2 (`ReadJoyPort`)? Does HOME + R change disks after `playlist` was used from Workbench?
7. RGL's WHDLoad package: `file` on RGL's own copy and its WHDLoad version (Google Drive quota, §6).
8. ADF games that need Kickstart 1.3 or an A500 cannot run through the reboot route in a 3.1 Workbench session; how many of the user's ADFs are affected is not known.
9. WHDLoad install archives: may ARL fetch them automatically? `www.whdload.de/robots.txt` disallows `*.lha`; the alternatives are the user downloading in the browser or permission from Bert Jahn (user's decision).
10. The generic kickemu slave (fallback): does it start typical OS-friendly ADFs without per-game fixes? Test locally before relying on it.
