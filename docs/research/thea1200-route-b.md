# THEA1200 route B: an Amiga front end in Workbench mode

Research date: 2026-12-16. Builds on `thea1200-route.md` (§3, §4, §7, §9), `platforms.md` §1 and `../design/stick-catalog.md`; facts there are not repeated.
Scope: official device features only (Workbench mode, RGL's published downloads, the emulator's standard Amiga-side interfaces). No host code, no firmware, no exploits.
Marks: **verified** = checked in a source, a file or a local run (named); **measured** = a local run with numbers; **inference** = my conclusion; **not verified** = open.

Local runs: Amiberry 8.5.0 (`/workspace/arl-cache/amiberry`), the user's Kickstart ROMs (3.1 A1200, 1.3) read in place, a temporary copy of the user's Amiga Forever `workbench-311.hdf`, a host directory as the stick. Nothing of the ROMs or the Workbench image is in the repository.

**User decision (2026-12-16): no restart.** A game must start, and return to ARL with a key, without resetting the emulated Amiga. That leaves WHDLoad as the only way to start ADF games (§1); the floppy-change-plus-reset route and probe 2 of the first version of this document are dropped (§1.6).

## 0. Answers in brief

| Question | Answer |
|---|---|
| ADF games without a restart | Only through WHDLoad: its quit key ends the game and gives the machine back to the program that started it. Two parts: (1) the per-game install from whdload.de, fed with data built from the user's ADF; (2) a generic slave built from WHDLoad's public-domain kickemu that boots the ADF as `Disk.1` under Kickstart 1.3 or 3.1, for games that load through the OS |
| Coverage, TOSEC as a stand-in for "real ADF collections" (§1.4) | 7,995 game titles. 1,908 (24%) match a WHDLoad install by name; for 35% of those (census subset) the install takes ADF data **and** TOSEC has an unmodified dump → per-game route ≈ 8–11% of all titles, ≈ 35–45% of the titles that have an install. Generic slave: in a measured sample of 16 free ADFs it started 13 and returned on the quit key in 6 (38%). Combined estimate for a TOSEC-like collection: **about 30% of titles start and return to ARL**; about 15–20% more start but cannot be quit without a restart; the rest (about half) cannot be started from ARL |
| Quit back to ARL | Verified: per-game install (Trap Runner) and the generic slave on OS-friendly games return with F10 and RC 0 (generic: 1.05 s measured, emulation at full speed). Not for games that take over the keyboard under the generic slave (7 of 13 started games) |
| Install archives | Single `*.lha` from www.whdload.de: disallowed for robots. Official weekly bulk archives at http://archive.whdload.de/ (about 139 MB for all game installs; no robots.txt); old snapshots on Aminet. No licence beyond "All Rights Reserved"; automatic use should get Bert Jahn's permission (user's decision) |
| WHDLoad from Workbench (2) | Verified locally: started from a Shell script it returns after the quit key; Kickstart images through `Assign DEVS: DH2:THEA1200 ADD` |
| Screen, hook, toolchain (3–5) | Unchanged: 1280×720×16 via `BestModeID`; `S:User-Startup` hook by an install script; AmigaPorts GCC 16.2-rc28 (now installed under `/workspace/arl-cache/m68k-amigaos-gcc/` and used for the slaves); local tests with the user's Workbench 3.1 image |
| Device test | Not needed for this path now; the first front-end build is the device test |

## 1. ADF games through WHDLoad

### 1.1 Why WHDLoad, and what "quit" means

| Fact | Status |
|---|---|
| WHDLoad, on its quit key, "re-enables the OS … returns to the OS" (https://www.whdload.de/docs/en/howto.html); `QuitKey` "works only if the VBR is moved by WHDLoad (…68010…) or the Slave itself supports it" (https://www.whdload.de/docs/en/opt.html) | Verified (docs) |
| Trap Runner's per-game install (`TrapRunner.slave` + `disk.1` = the authors' free ADF) started from a Shell script under Kickstart 3.1; F10 → the script's next line runs with `WHDLoad returned RC=0` | Measured locally |
| The generic slave (§1.3) with the PD game Aardvarks: F10 → RC 0, back in about 1.05 s (host time, emulation at full speed) | Measured locally |
| On the device, WHDLoad is in RGL's package (`DH2:THEA1200/whdboot/WHDLoad`), the Kickstarts too, including `kick34005.A500` (1.3) and `kick40068.A1200` with `.RTB` files (`platforms.md` §1) | Verified earlier (listing) |

"Quit" in this design = the slave's quit key (`ws_keyexit`, F10 in 283 of 433 census slaves, `$5D` Num-* in 124). WHDLoad has no pad quit (only some slaves: CD32 pad Reverse+Forward+Play in 12 of 433). The device's HOME menu ends the Workbench session, so it is no "quit" in this sense.

### 1.2 Per-game installs fed from the user's ADF

**What an install is.** An ADF is the disk as sectors. A WHDLoad install is a slave (68k code written by hand for specific original releases: it patches loader, protection and OS dependencies) plus the game data in the layout the slave reads, and for 40% of games a Kickstart image. ARL cannot make the slave; it can make the data from the ADF in three of the methods below.

**How ARL finds the install for an ADF** (proposed pipeline; the parts marked verified were run in this research):

| Step | How | Status |
|---|---|---|
| 1. Identify the ADF | SHA-1/CRC against the TOSEC DAT (libretro's `metadat/tosec/Commodore - Amiga.dat`, 40,160 ADF entries, version 2026.11.14): title, publisher, year, "Disk n of m", flags (`[cr]` crack, `[t]` trainer, `[h]` hack, `[a]` alternate, `[!]` verified). Fallback: the file name | Verified (DAT parsed) |
| 2. Title → install | whdload.de's text database `db/refs.txt`: install name, full names (alternatives separated by `*`), vendor, Hall of Light and Lemon Amiga ids. Normalised name matching found an install for 1,908 TOSEC titles, covering 1,855 of the 2,722 game installs | Verified (matching run) |
| 3. Read the install | `install` script: `(set #version N)` (0 RawDIC, 1 Patcher, 2 DIC, 3 Files, 4 CD, 5 SingleFile, 6 Arcadia), DIC `SIZE=`/`SKIPTRACK`, copy lists; `.islave` track tables (`RawDIC.i` `TLENTRY`); the slave header (`ws_CurrentDir`, `ws_keyexit`, `ws_kickname`, memory) | Verified (433-install census, all 119 imagers parsed) |
| 4. Build the data | DIC: `Disk.N` = the ADF (WHDLoad reads variable-size images, so a full image also serves a truncated install). Files: copy the files from the ADF's OFS/FFS file system (Rust reader; `amiga-ffs`, §4). RawDIC with only standard tracks: the image is the listed tracks of the ADF when the imager has no custom save code, else RawDIC in Amiberry on the PC (`RawDIC INPUT=<adf>`) | Inference (formats from the census; not built yet) |
| 5. Check it on the PC | Start it in Amiberry headless with the user's Kickstarts (as in this research): WHDLoad ending by itself with RC 109 = wrong version, other RC = error; still running after ~20 s, then F10 → RC 0 = good. Try the other dumps of the same title in the user's collection if one is rejected | Method verified (Trap Runner, generic slave runs) |
| 6. Put it on the stick | WHDLoad drawer (catalog format 1) with launch arguments and the quit key in the catalog | Design |

**Which data a plain ADF can give** (census of all 433 game installs in whdload.de's bulk archives `WHDIGames0-9`, `E-F`, `U-Z` of 2026-12-14; 16% of all games):

| Install method | Installs | Share | From a plain ADF |
|---|---|---|---|
| Files from AmigaDOS disks | 221 | 51% | Yes (file system copy) |
| DIC images | 80 | 18% | Yes (the ADF bytes) |
| RawDIC, standard tracks only | 21 | 5% | Yes (tracks; or RawDIC with `INPUT=`) |
| RawDIC with custom MFM decoders | 71 | 16% | No: needs IPF or warp dumps of the original |
| Patcher imager | 7 | 2% | Probably no |
| Mixed, Arcadia, CD, other | 33 | 8% | Depends |

All methods ADF-feedable: 326 of 433 = **75%**.

**How strict are the slaves.** whdload.de: "all installs are written to work with an ORIGINAL, which means that an install will usually not work with versions which have been altered in any way" (https://www.whdload.de/). Of the 226 census slaves that ship source, 112 (50%) compute `resload_CRC16` over loaded data and 157 (69%) can stop with `TDREASON_WRONGVER` (exit 109); install scripts check nothing; WHDLoad does not check disk images. Fallbacks for a rejected dump:

1. Another dump of the same title in the user's collection (TOSEC lists 5 ADF entries per title on average, disks × variants; ARL tries them in step 5).
2. Slaves that support several releases (readmes: "Supports 3 versions (SPS 478, 'Sports Masters' compilation …)") or well-known cracks ("adapted to support famous crack by Unit A"); 71 of 433 readmes name SPS/IPF ids. There is no public table of accepted ADF checksums; the readme lists are prose, so step 5 (try it) is the reliable check.
3. The generic slave (§1.3), which checks no version, if the game loads through the OS.

### 1.3 Generic slave: the ADF as `Disk.1` under WHDLoad's Kickstart emulation

**What exists.** WHDLoad's developer package (`WHDLoad_dev.lha`, 20.1) ships `Src/slave-examples/kick13.asm` and `kick31.asm` ("kickstart 1.3 booter example", `:Copyright. Public Domain`, Wepl and JOTD) and the kickemu sources `Src/sources/whdload/kick13.s`/`kick31.s`. Its options include `DISKSONBOOT` ("DF0: will contain 'Disk.1', DF1: 'Disk.2' …"), `BOOTBLOCK`, `TRDCHANGEDISK`; trackdisk reads go to the image files, `TD_RAWREAD` aborts (`kick.readme` in the package). JOTD's GenericKick 1.8 (PD) runs a program from `data/`, not a disk image (https://whdload.de/apps/GenericKick.html). No ready generic ADF booter was found (Aminet, GitHub).

**What it took** (verified): the example with `DISKSONBOOT` on and the hard-disk options off is the whole slave. Assembled with `vasmm68k_mot -Fhunkexe -nosym` from the AmigaPorts toolchain against the dev package includes and the NDK 3.2 LVO files (four one-line `lvo/<lib>.i` wrappers), it gives a 2,024-byte slave (`ws_kickname` "34005.a500", BaseMem 512 KB, ExpMem 768 KB); the Kickstart 3.1 variant (`kick31.s`, 2 MB chip, "40068.a1200") is 2,148 bytes. WHDLoad 20.1 accepted the user's Cloanto-encoded Kickstart through `rom.key` (as its docs say). Source of the 1.3 variant:

```
	INCLUDE	whdload.i
	INCLUDE	whdmacros.i
CHIPMEMSIZE	= $80000	;512 KB chip, as an Amiga 500
FASTMEMSIZE	= $80000	;512 KB expansion memory
NUMDRIVES	= 1		;DF0: only
WPDRIVES	= %0000		;write protected
DISKSONBOOT			;Disk.1 is in DF0: when the system boots
POINTERTICKS	= 1
SETPATCH			;patches from SetPatch 1.38
slv_Version	= 16
slv_Flags	= WHDLF_NoError
slv_keyexit	= $59		;F10
	INCLUDE	whdload/kick13.s
slv_CurrentDir	dc.b	0
slv_name	dc.b	"Floppy image booter for Kickstart 34.005",0
slv_copy	dc.b	"1987 Amiga Inc.",0
slv_info	dc.b	"boots Disk.1, quit with F10",0
	EVEN
```

**Measured sample** (16 freely distributable ADFs: 14 Aminet game ADFs (2019–2026 homebrew and 1990s freeware), Aardvarks (PD) and Trap Runner (freeware); Amiberry 8.5.0, A1200, WHDLoad 20.1 started from a Kickstart 3.1 boot; started = game picture after 20 s; return = F10 gives RC 0):

| ADF | Disk | KS 1.3 slave | KS 3.1 slave |
|---|---|---|---|
| Aardvarks, cyberTRON, caveman, GoGoGo, ESCAPE_FROM_HELL | DOS, standard bootblock | starts, F10 returns | (Aardvarks: same) |
| Oracle-ADF | DOS | "oracle failed returncode 20" | starts, F10 returns |
| Copperzoid, Tetris4P, harrierreloaded | DOS | starts, F10 does **not** return | — |
| dtb (Dodge These Balls) | DOS | empty Workbench screen | starts, F10 does not return |
| Nightshade | FFS | no boot (no FFS in 1.3) | WHDLoad "DOS-Error #219 (seek failure) on reading Disk.1" |
| Paint_All | DOS, own bootblock | no boot | no boot |
| FASTER, ManicCrossings, c0man | no file system, own loader | starts, F10 does not return | — |
| Trap Runner | no file system, own loader | hangs (striped screen) | hangs |

Totals: **started 13/16** (11 with 1.3, 2 more with 3.1); **started and returned 6/16 (38%)**, all on DOS disks (6 of 11 DOS disks with standard bootblocks); 7 started but kept the keyboard to themselves (F10 also failed with three 1 s presses); 3 did not start. Bias: modern homebrew often takes over the hardware like a demo; commercial games from the OS era are probably closer to the DOS-disk row (inference).

**The quit gap.** Per-game slaves patch each game's keyboard routine to check the quit key; the generic slave cannot. A try to poll the key in a chained vertical-blank vector (reading CIA-A SDR, installed from `_bootearly` via WHDLoad's VBR) did not run at all (a counter at `$F0` never moved), so WHDLoad does not route level 3 through the table entry patched. Fixing this needs WHDLoad know-how (or a WHDLoad feature); open.

**Work if ARL ships it:** the slave source above (Public Domain base; ours can be EUPL or PD), two variants (1.3; 3.1 for FFS and AGA disks), multi-disk by `NUMDRIVES`/`Disk.2…` and a disk-change key via `TRDCHANGEDISK` (~50 more lines), built with vasm (vasm's licence allows non-commercial use; it is in the AmigaPorts toolchain). Choosing 1.3 or 3.1 and validating per ADF is ARL's PC-side step 5.

### 1.4 Combined coverage

Data: libretro's TOSEC-derived `Commodore - Amiga.dat` (2026.11.14) as the stand-in for "a real ADF collection": 40,160 ADF entries, 8,034 titles, 7,995 without "demo" in the name; 51% of the entries are flagged `[cr]` (crack), 26% `[h]`, 13% `[t]`. "Clean" below = a dump without `[cr]`, `[t]`, `[h]`, `[f]`, `[b]`, `[m]`, `[o]`, `[p]` (5,022 titles have one). Script: name matching against `refs.txt`, joined with the 433-install census.

| Step | Count | Share |
|---|---|---|
| Titles | 7,995 | 100% |
| … with a WHDLoad install (name match; a lower bound, names differ) | 1,908 | 24% |
| … with a clean dump | 851 | 45% of matched |
| Census subset of the matched titles (method known) | 306 | |
| … install takes ADF data (Files, DIC, standard RawDIC) | 226 | 74% of 306 |
| … and a clean dump exists | 108 | **35% of 306** |

Estimates (inference, from the counts above and the sample of §1.3):

| Route | Starts and returns to ARL | Starts, no return | Basis |
|---|---|---|---|
| Per-game install | 35–45% of titles that have an install; ≈ 8–11% of all TOSEC titles | — | 35% (ADF data + clean dump, assuming most clean dumps are supported releases) up to ~45% with crack-supporting slaves and alternates |
| Generic slave, on the rest | ≈ 20–25% of all titles | ≈ 15–20% | OS-loading games are 40–48% of WHDLoad-installed games (census 40% use Kickstart emulation; 29 of 60 in a second sample); 6 of 11 DOS disks returned in §1.3 |
| **Together** | **≈ 30% of titles** | ≈ 15–20% | |
| Neither | ≈ 50% | | Hardware-loader games whose ADF is a crack or an unsupported release, and FFS/AGA/odd disks the generic slave fails on |

For the games a user knows best the picture is better: 1,855 of the 2,722 installs have TOSEC titles, and for those the per-game route reaches 35–45% before the generic slave.

The rest: ARL lists them but marks them as not startable on THEA1200 from ARL (the device's own Media Access starts any ADF, outside ARL; ARL on a Pi or PC starts them in Amiberry). Raising the share later: better title matching (Hall of Light/Lemon ids in `refs.txt`), solving the generic quit gap (§1.3), IPF dumps of originals for RawDIC installs (TOSEC lists 3,783 IPF entries; the install template accepts IPF through `capsimage.device`), each needing its own research.

### 1.5 Where ARL gets install archives

| Channel | What | Terms / robots | Source |
|---|---|---|---|
| www.whdload.de `games/<Name>.lha` | One install per file, current | robots.txt: `Disallow: /*.lha$` (and `/whdload/`, `/games/all.html`) | https://www.whdload.de/robots.txt |
| archive.whdload.de | Weekly snapshots of all installs: `WHDIGames0-9 … U-Z.lzh` (≈139 MB for games, 2026-12-14), `WHDIDemos` 22 MB, `WHDLoad_usr`/`_dev`; linked from the official download page ("weekly updated archives of all installs") | No robots.txt (404). Readme: warranty disclaimer only | http://archive.whdload.de/ ; https://www.whdload.de/download.html |
| Aminet `game/patch/WHDIGames*.lzh` | Same kind of bulk archives, uploaded by Bert Jahn, but old (A–B: 2003-04-28) | Aminet: free distribution | https://aminet.net/package/game/patch/WHDIGamesA-B |
| GitHub `wepl/winstalls`, `jotd666/whdload_slaves` | Slave sources | No LICENSE file | GitHub |
| Packs with game data (Retroplay etc.) | Not a legal source | Excluded (`decisions.md`) | — |

Terms: whdload.de has no terms of use, only "© 1996-2026 Bert Jahn, All Rights Reserved"; install readmes mostly have only a warranty disclaimer (a few: GPLv3, non-commercial-no-derivatives, LGPL data). Inference: a user downloading installs for personal use is fine; ARL fetching the weekly bulk archive is technically allowed by robots rules, but redistribution and automated use are not granted anywhere. Recommendation: ask Bert Jahn for permission for ARL to fetch `archive.whdload.de` (one bulk archive per letter range, cached, weekly at most); until then the user downloads in the browser and ARL picks the files up. Both are the user's decision; nobody was contacted.

### 1.6 Dropped: methods that need a restart, and image loaders

The first version of this document recommended an emulator floppy change plus `ColdReboot()`; the user rejected any restart. For the record, what was found and is no longer pursued:

- RGL's THEA1200-tools (verified): `floppy insert <0-3> <file>`, `playlist`, `cdrom` and `prefs set cpu_jit|cpu_speed` work through RGL-private uaelib calls 0x7F–0x8C at `0xF0FF60`; the standard UAE call 5 (`host-disk`) is the open alternative. Locally, insert + `ColdReboot()` booted the test disk from DF0: ahead of the hard disk. `prefs set cpu_jit off` stays useful before starting WHDLoad (JIT breaks many games; inference).
- A bootblock runner (start the inserted disk's bootblock in the running system) cannot return either.
- Amiga-side image loaders (RAD:, vdisk, trackfile.device, diskimage.device) start only DOS and trackdisk games and need a reset; WHDLoad's kickemu (§1.3) is the better form of the same idea.
- Probe 2 (`tools/thea1200-probe2/`) tested the dropped route; it is withdrawn and not to be sent.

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

Recommendation: the prebuilt rc28 tarball (installed for this research under `/workspace/arl-cache/m68k-amigaos-gcc/m68k-amigaos-gcc-16.2`, SHA-256 checked against the release's digest `2aebb27d…2003ea`; its `vasmm68k_mot` built the slaves of §1.3), with libnix (`-noixemul`), `-m68020 -O2`. NDK headers stay out of the repository.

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

Answer: no evidence of Linux code; everything in the package is either 68k AmigaOS code that runs inside the emulated Amiga or data, as in Amiberry's identical set (final `file` check pending a successful download). So "we can run code" holds for Amiga code, which is exactly route B: an Amiga-side ADF starter of our own is possible (the generic WHDLoad slave, §1.3), and RGL's own Amiga tool `floppy` (§1.6) shows that the emulator lets Amiga programs change floppies. It does not reopen route A.

## 7. Device test

None is needed for the WHDLoad path before the first front-end build: WHDLoad from a Shell, its return, the Kickstart assign and the generic slave are verified in Amiberry, and RGL's package already ships WHDLoad and the Kickstarts. The first build on the device is the test (WHDLoad version in RGL's package, RTG → native display switch, return to the front end's screen). Probe 2 is withdrawn with the restart route (§1.6).

## 8. Recommendation

1. **Start ADF games only through WHDLoad** (user decision: no restart):
   - per-game installs fed from the user's ADF (DIC copy, Files extraction, standard-track RawDIC), each checked on the PC in Amiberry before it goes on the stick;
   - the generic kickemu slave (§1.3) for titles without an accepted install, offered only where the PC check shows the game starts **and** returns on F10;
   - everything else is listed as "not startable here", with Media Access as the device's own way.
   Expect about 30% of a TOSEC-like collection to start and return (§1.4), more for well-known titles.
2. **Install archives:** until Bert Jahn agrees to automatic use, the user downloads installs in the browser and ARL picks them up; with permission, ARL fetches the weekly bulk archive from archive.whdload.de. User's decision.
3. **Validation on the PC is part of the design**, not an extra: it is the only reliable answer to "does this slave accept this dump" and "does the generic slave return".
4. **Front end:** WHDLoad launch with `prefs set cpu_jit off` before (if RGL's tools are present) and the per-game quit key on the details page; screen, hook and toolchain as in §2–§5.
5. **Open research worth doing next:** the generic quit gap (a quit key for games that take over the keyboard under kickemu), and better install matching (HOL/Lemon ids).

## 9. Steps to a first working front end, and size

| Step | Content | Size (rough) |
|---|---|---|
| 0 | Toolchain (installed), local setup of §5.2 with P96 switched on | — |
| 1 | Catalog reader (`stick-catalog.md`), CLI listing mode | 300 lines C |
| 2 | Display: mode, 1280×720×16 screen, pixel writer (P96, CyberGraphX, 8-bit), blits, bitmap font | 700 |
| 3 | Covers: ILBM decoder, RGB565 via CMAP, cache | 350 |
| 4 | UI: grid, categories, details, input, "Quit to Workbench" | 1,300 |
| 5 | Launch: WHDLoad drawer, Kickstart assign, `prefs set cpu_jit off`, close screen, `SystemTags`, reopen; show the quit key | 250 |
| 6 | State file (last game, favourites) | 150 |
| 7 | AmigaDOS `ARL/start`, `ARL/install` | 40 lines AmigaDOS |
| 8 | Generic slave: 1.3 and 3.1 variants, multi-disk key | 100 lines asm |
| 9 | Rust, "Prepare stick for THEA1200": ADF identification (TOSEC DAT), install matching (`refs.txt`), install parsing, data building (DIC, Files with `amiga-ffs`, standard RawDIC), validation in Amiberry (start, wait, RC, F10), WHDLoad drawers on the stick, archive fetching per the user's decision | 2,000–3,000 lines Rust |

Total: about 3,050 lines of C, 100 of assembler, 2,000–3,000 of Rust. Milestone 1: steps 1, 2, 5 with WHDLoad `.lha` games already on the stick (titles only); then covers and categories; then the ADF pipeline (step 9) and the generic slave.

Catalog changes (minor versions): the slave's quit key per game; WHDLoad options per game if the launch-arguments string is not enough; a "not startable here" kind for ADFs that failed validation.

## 10. Open questions

1. Generic slave: a quit key for games that take over the keyboard (7 of 13 started games in §1.3). Needs WHDLoad expertise or a WHDLoad feature.
2. Permission for automatic install downloads from archive.whdload.de (user's decision; Bert Jahn).
3. How many of the user's own ADFs are clean dumps of supported releases (the 35–45% assumes TOSEC-like data).
4. WHDLoad version in RGL's package (`file`/`Version` not done: Google Drive quota, §6); RTG → native switch with RGL's driver.
5. Does THEGAMEPAD reach Amiga programs as a CD32 pad in Workbench mode, and can RGL's per-program key mapping put the quit key on a pad button there?
6. Boot mode = Workbench without a stick; System image name and format on the stick (only for a PC-side hook).
7. May ARL use RGL's THEA1200-tools (`prefs set cpu_jit off`) when the device's Workbench has them, or fetch them for the user?

## 11. A way out when a game takes over the keyboard or hangs (2026-12-17)

On the device, the user could not leave Cybernetix and Donkey Kong: F10 did nothing, the pad is broken, so the THEA1200 was switched off (`docs/TODO.md` 3). The front end now gives every game `QuitKey=89` (F10). This section asks how a keyboard way out can still work when a game takes over the keyboard or hangs. Research only; nothing of it is built. Marks as at the top.

### 11.1 How WHDLoad's quit key works

| Fact | Mark, source |
|---|---|
| `QuitKey` overwrites the slave's `ws_keyexit`; "WHDLoad itself also checks for this key code on each interrupt if the VBR is moved (requires 68010+ and that NoVBRMove/S is not set)" | Verified: `whdload.doc` (WHDLoad 20.1 developer package), `ws_keyexit`; [opt.html](https://www.whdload.de/docs/en/opt.html) `QuitKey/K/N` |
| On each interrupt WHDLoad looks whether a key was pressed, compares it with QuitKey, DebugKey and FreezeKey, else hands it to the program's PORTS interrupt or acknowledges it. Slave flag `NoKbd`: no acknowledge, for programs that read the keyboard in the vertical blank | Verified: `whdload.doc`, `WHDLF_NoKbd` |
| WHDLoad reacts on key-up, not key-down, since 17.0 | Verified: [History](https://www.whdload.de/docs/History.html) |
| Buttons as QuitKey: rawkeys `$100`–`$11a` (mouse, joystick, CD32 pad, Play+Reverse+Forward from 18.4), from 16.8; they need the program's vertical blank interrupt; a pad button as QuitKey stops the program from reading the pad. There is one QuitKey, so F10 and a button exclude each other | Verified: [rawkey.html](https://www.whdload.de/docs/en/rawkey.html) |
| So the key does nothing when no interrupt reaches WHDLoad's handler (the program turned interrupts off or loops at interrupt level 7 after a crash), when it polls the keyboard with the CIA interrupt off, when the options carry `NoVBRMove`, or when the emulated CPU stands still | Inference from the conditions above |
| Cybernetix: its slave quits with `*` on the keypad, not F10. F10 doing nothing is explained by that alone; the one quit key now covers it | Verified: [whdload.de/games/Cybernetix.html](https://www.whdload.de/games/Cybernetix.html); "covers it": inference, the slave's own handler may compare a fixed key, WHDLoad's check still runs |
| Donkey Kong: Amiberry's WHDLoad database has two: Bignonia's (JOTD 2002, flags `NoKbd`, "WHDLoad QUITKEY works", F10) and JOTD's later `DonkeyKong` v1.0–1.2. Which one the user has is not known. With F10 as its own key and declared QuitKey support, a hang with interrupts off is the likely cause | Verified: [whdload.de/games/DonkeyKong.html](https://www.whdload.de/games/DonkeyKong.html), `whdboot/game-data/whdload_db.json` in Amiberry (commit `774889b`, 2026-12-15); cause: inference |

### 11.2 NMI: the interrupt a game cannot switch off

| Fact | Mark, source |
|---|---|
| `NoAutoVec/S`: "If selected WHDLoad will not quit if an unexpected autovector interrupt or NMI occurs (vectors #25-31 / $64-$7c)". Without it, an NMI makes WHDLoad quit | Verified: [opt.html](https://www.whdload.de/docs/en/opt.html) |
| With a supported freezer in memory (HRTmon, ThrillKill, or any freezer with the generic `ACAF` signature before its NMI handler) WHDLoad forwards NMIs to it instead | Verified: [freezer.html](https://www.whdload.de/docs/en/freezer.html) |
| WHDLoad's exception table lives at its moved VBR, outside the game's memory, and level 7 cannot be masked by the CPU's interrupt level, so an NMI reaches WHDLoad while a game loops with interrupts off | Inference (68020 interrupt model; WHDLoad moves the VBR, docs above) |
| What WHDLoad shows on such a quit (a requester or nothing) and its return code | Not verified |
| AmigaOS outside WHDLoad: exec runs the NMI server chain on level 7; without servers nothing happens, so an NMI while ARL runs would be harmless | Inference, not tried |

### 11.3 Raising an NMI, or another way out, on the THEA1200

| Way | Mark, source |
|---|---|
| Amiberry has the input event `SPC_IRQ7` ("Level 7 interrupt", `IRQ_forced(7, -1)`). Its default keyboard table binds it to End (Amiberry's "special" qualifier) + Shift + Pause | Verified: Amiberry source, `src/inputevents.def`, `src/inputdevice.cpp` (`AKS_IRQ7`), `src/osdep/keyboard.cpp` (`keytrans_amiga`), commit `774889b` |
| The THEA1200's own keyboard is an A1200 layout without End and Pause. Whether a USB PC keyboard on the device sends them to Amiberry, and whether RGL's build keeps Amiberry's default table | Not verified |
| Any key can carry events in a UAE configuration: `input.config=N` and `input.N.keyboard.D.button.<code>=<event>[,<event>]` (written by `write_kbr_config` in `inputdevice.cpp`). The device reads `thea1200_system.uae` from the stick (its own lines such as `amiberry.ignore_gui=yes`); whether it keeps input lines added there | Format verified in the source; the device: not verified |
| The HOME button on the side of the case: "To exit Workbench mode, hold down the HOME button on the side of THEA1200 case for more than two seconds. This will close Workbench and end your session", then an options menu offers "restart Workbench" (then ARL starts again through the hook) or the Carousel. No pad and no switching off needed; it ends the session like a reset | Verified: [RGL, Using Workbench on THEA1200](https://retrogames.biz/support/thea1200/workbench/) (firmware 1.0.3); that it works while a game hangs: inference (the device handles it outside the emulated Amiga) |
| A keyboard key for the device's HOME menu: none documented on RGL's support pages and FAQ; the user manual (Google Drive) was not read | Not verified |
| RGL's `AmiQuit` and Amiga Forever's `C:Shutdown` quit the emulator (uaelib call 13): the session ends, ARL does not come back | Verified: `thea1200-empty-stick.md` (code of `C/Shutdown`) |

### 11.4 The JIT

| Fact | Mark, source |
|---|---|
| The device's Workbench configuration on the user's stick (`thea1200_system.uae`) has no `cachesize` line; Amiberry's default is 0, JIT off | Verified: the user's file (local copy in `/workspace/arl-cache/thea1200/`), `src/cfgfile.cpp` `default_prefs` (`p->cachesize = 0`); that the device adds nothing: not verified |
| In Workbench mode the System Manager (Work drawer) switches CPU speed and JIT; RGL's THEA1200-tools do the same from a Shell: `prefs set cpu_jit off\|cpuonly\|cpufpu`, `prefs get cpu_jit` (RGL-private uaelib calls) | Verified: [RGL, Using Workbench](https://retrogames.biz/support/thea1200/workbench/) ("CPU tab"); §6 and the strings of `prefs` ("Invalid JIT setting", "Choices for cpu_jit:" off, cpuonly, cpufpu; "operations are: list, set <pref> <value>, get <pref>"); what `get` prints: not verified |
| Amiberry's WHDLoad database sets JIT for 2 of 11,397 entries and never switches it off: its WHDLoad booter starts games without JIT | Verified: `whdload_db.json` (hardware keys counted); conclusion: inference |
| Locally, Amiberry with JIT stalled once in B06 | Measured (thea1200-frontend.md A, B06) |
| If the user's Workbench mode runs with JIT on, hangs of hardware-banging games are plausible from it | Inference |

### 11.5 Proposal

1. **Now, text only:** the note of a game that does not return names the way that works without pad and power switch: hold HOME on the side of the THEA1200 for 2 s, then restart Workbench; ARL starts again. (Changed in the front end with this research.)
2. **JIT off for games** (small): if `C:prefs` from THEA1200-tools is on the Workbench, ARL logs `prefs get cpu_jit` at start and runs `prefs set cpu_jit off` before WHDLoad and the old value after. Device test first: do Donkey Kong and Cybernetix return with F10 when JIT is off in the System Manager? ARL does not ship THEA1200-tools (RGL states no licence); the user installs them.
3. **An NMI key** (needs a device probe before any build): (a) with a USB PC keyboard, End+Shift+Pause in a game under WHDLoad; (b) add `input.config=1` and a line mapping a free key (or F10 as F10 plus `SPC_IRQ7`) to `thea1200_system.uae`, start Workbench mode and check the mapping in a game. If (b) works, the stick preparation writes the line and Details names the key: it ends any game under WHDLoad that the emulator still runs, also one that hangs with interrupts off. Before that, check locally in Amiberry (when emulator runs are allowed) what WHDLoad shows on an NMI and which code it returns.
4. **Not worth it:** a freezer of ARL's own through the `ACAF` interface (WHDLoad already quits on an NMI without one), a pad button as QuitKey (one QuitKey only; the user wants the keyboard), `TimeOut/K/N` (quits after a fixed time).
