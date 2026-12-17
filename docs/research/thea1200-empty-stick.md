# THEA1200: preparing an empty stick on the PC

Research date: 2026-12-17. Question (`docs/TODO.md` item 1, "Empty stick or Workbench stick"): can ARL prepare an empty stick completely from the user's own files on the PC (Kickstarts and Workbench, e.g. Amiga Forever), so the user no longer needs the THEA1200 to put its Workbench on the stick first? User's rule: nothing the device's own files give may get lost (the 1280×720 RTG screen, drivers, settings, Kickstarts, the user's data).

Builds on `thea1200-route.md` (§3, §9) and `thea1200-route-b.md` (§3, §4, §6). Local analysis used the user's copies (local only, never committed): `/workspace/arl-workbench/thea1200_system.vhd` (the device's System image after `execute DH2:ARL/install`) and `workbench-311.hdf` (Amiga Forever's Workbench 3.1 hard file), read with a small read-only VHD/RDB/FFS reader in the scratch folder. "Manual" is the PDF on RGL's manuals page (listed as "v1.0.3"; its last page says "v1.0.0 – 2026-December-15"); page numbers are the printed ones.

## 0. Answer in brief

| Question | Answer | Kind |
|---|---|---|
| May ARL build the THEA1200's Workbench disks from the user's Amiga Forever? | **No.** Cloanto: the Amiga Forever EULA "does not allow the use of the ROM and OS files on third-party 'Amiga-compatible' devices. That requires an OEM license between the hardware manufacturer and Amiga" (§1.1) | Verified (Cloanto's own statement) |
| Would it work technically without losing anything? | **No.** The device's System disk *is* Amiga Forever's Workbench 3.1, plus a 2026 RTG driver (`Devs/Monitors/RTG`, `Libs/rtg.library` 0.26, © Amiga Corporation) that provides the 1280×720 screen and the `cybergraphics.library` 41.4 that ARL draws through. Amiga Forever's Workbench has Picasso96 instead, and RGL does not publish the driver separately (§2.2, §2.3) | Verified (file comparison, RGL's tools page) |
| Is the device-made disk always needed once? | **Yes.** The driver, the THEA settings and the Work disk (System Manager) exist only in what the device deploys | Verified for the System disk; Work disk not examined |
| Kickstarts on the device | The THEA1200 brings its own licensed set. RGL's public WHDLoad package already contains them (CRC32s match KS 1.2–3.1 and CD32, §3.2). ARL needs none of the user's ROMs on the stick, and per Cloanto may not put Amiga Forever ROMs there | Verified |
| Can `S:AFShared-Startup` start ARL without editing the System disk? | **No.** It runs a host-supplied script (not settable on the THEA1200) or `S/user-startup` of a volume named `AF-Application` (none exists there), and then quits the emulator (§5) | Verified (Cloanto KB 15-126, the script, its tools) |
| So what can ARL do with an empty stick? | Everything except the Workbench images: games, ARL, RGL's package (official download). The user then starts Workbench mode once; the device deploys its Workbench next to ARL's files; the start hook goes in by one double-click on the device, or automatically at the next preparation on the PC (§4) | Recommendation |

## 1. Legal

### 1.1 Amiga Forever (Cloanto)

The EULA text itself is not published on the web (searched cloanto.com, amigaforever.com; Cloanto's legal page says the EULA "accompanies the software", https://cloanto.com/legal/). Cloanto's knowledge base describes it:

| Source | Quote |
|---|---|
| KB 13-122 "Distribution of CBM/Amiga ROM and OS Files", last update 2026-06-06, https://www.amigaforever.com/kb/13-122 | "Use of Amiga ROM and OS Files outside of Amiga Forever: Amiga Forever includes licensed Amiga ROM and OS files. The use of these files outside of Amiga Forever is subject to the applicable license. … The Amiga Forever EULA allows the use of ROM and OS files that are included in Amiga Forever as a backup to restore damaged original components of a Classic Amiga computer. **It does not allow the use of the ROM and OS files on third-party "Amiga-compatible" devices. That requires an OEM license between the hardware manufacturer and Amiga**, similar to the licenses that Cloanto acquired for Amiga Forever." |
| same | "ownership of an Amiga computer does not in itself grant the right to reproduce its ROM or operating system software for use on other computers, including emulated or recreated Amiga systems. Such use requires authorization under the applicable license or law." |
| KB 13-145 "Use of ROM and Operating System Files Provided in Amiga Forever", last update 2026-06-05, https://www.amigaforever.com/kb/13-145 | "The Amiga Forever End User License Agreement (EULA) allows use of the Amiga ROM and OS software not only in the context of Amiga emulation on two systems where the software is installed (check the EULA for details), but also on one "Classic Amiga" computer (i.e. models from the original Amiga 1000 up to the Amiga 4000 series …)." |
| same | "Third-party files other than the Commodore 8-bit and the Amiga ROM and OS files have in part been licensed to us, and are licensed by us to end users, for use only in the context of Amiga emulation." |

Reading (inference, no legal advice): the THEA1200 is a third-party Amiga-compatible device, and Amiga Forever is not installed on it. Putting Amiga Forever's Workbench, OS disks or ROMs onto a THEA1200 stick is outside the EULA as Cloanto describes it, even for personal use on a device the user owns. Use on the user's PC (Amiberry, where Amiga Forever is installed) stays covered by the "two systems" clause, subject to the EULA text.

### 1.2 RGL: the THEA1200's Workbench, Kickstarts and WHDLoad package

| Item | Fact | Source |
|---|---|---|
| Licence of the device's OS | "Product Includes Amiga Forever emulation environment furnished under license from Cloanto IT srl. AmigaOS is © 1985-1994 Amiga Corporation." | Manual, credits page (https://retrogames.biz/support/thea1200/manuals/) |
| Kickstarts | "Amiga ROMs © 1985–1993 Cloanto Corporation. All Rights Reserved. Furnished under license from Cloanto® Corporation." | https://retrogames.biz/legal/ |
| Workbench image's origin | VHD footer creator application `rpaf` (probably RetroPlatform / Amiga Forever; the code is not documented), creator OS `Wi2k` (Windows); RDB disk vendor "Cloanto", product "Amiga Forever"; `S:User-Startup` "Amiga Forever edition © Cloanto 1997-2026"; VHD time stamp 2026-07-21 09:42 UTC, the build date of the RTG driver | User's `thea1200_system.vhd` (verified locally) |
| RTG driver | `$VER: RTG 0.26 (21.07.2026)` and `rtg.library 0.26 (21.07.2026)`, both "© 1985-2026 Amiga Corporation". RGL calls it "THEA1200's built in custom ReTargetable Graphics (RTG) driver" | User's image; https://retrogames.biz/support/thea1200/workbench/ |
| What RGL allows with the images | "This gives a great deal of flexibility, since it allows: the use of multiple Workbench environments on multiple USB sticks; different Workbench versions from the default 3.1; different sized Workbench virtual hard disk images to be created; the Workbench environment to be used with an emulator on a PC or laptop" | https://retrogames.biz/support/thea1200/workbench/ |
| RTG driver outside the device's image | "This tool is provided as a download for convenience, should you also require this feature within a Workbench installation you have provided yourself. Note that THEA1200 RTG driver is also required, which is not provided in this download." | https://retrogames.biz/support/thea1200/thea1200-tools/ |
| WHDLoad package | "To access WHDLoad programs, THEA1200 requires THEA1200 WHDLoad Package to be unzipped and copied to the the USB stick containing the programs to be loaded." v1.0.0, 4.25 MB, Google Drive link, SHA-256 given. **No licence or terms** on the page, in the package (no text file besides `version.txt`) or on the legal page | https://retrogames.biz/support/thea1200/whdload/ ; package listing (§3) |
| End-user licence for the device software | Not found on the web. The device has a menu "Legal notices" (manual p. 26), not read | Not verified |

Summary (inference): the THEA1200's Workbench and Kickstarts are Cloanto/Amiga Corporation material under RGL's OEM licence. RGL publicly invites copying the deployed images to other sticks and using them in an emulator on a PC, and publishes the WHDLoad package (Kickstarts included) as a free download for THEA1200 owners. RGL grants nothing about redistribution, so ARL must not ship any of it.

### 1.3 What ARL may do

| Action | Assessment |
|---|---|
| Build `thea1200_system.vhd` / `thea1200_work.vhd` from the user's Amiga Forever files | **Not allowed** (§1.1) and not needed |
| Put the user's own Kickstart ROMs onto the stick for the THEA1200 | **Not allowed** for Amiga Forever ROMs (§1.1). For ROMs read from the user's own Amiga, Cloanto's position is that ownership alone does not allow use on "emulated or recreated Amiga systems" (same KB). **Today's ARL does this**: `WhdloadKit` (`crates/arl-core/src/whdload_kit.rs`) copies the user's images (and `rom.key`) to `ARL/devs/Kickstarts/` when `THEA1200/Kickstarts/` lacks one. Should stop; use the stick's `THEA1200/Kickstarts/` only |
| Modify the device-made System image (append the start hook to `S:User-Startup`, keep a backup) | Fine (inference): the user's own copy, changed as the user would in the Shell; RGL documents installing tools into it |
| Download RGL's WHDLoad package from RGL's official link, check RGL's SHA-256, unzip it onto the user's stick | Fine as an automated version of RGL's own instructions, like WHDLoad's official download (`decisions.md`). It brings Kickstart files onto the PC for a moment, which `decisions.md` ("never copy them to the PC") does not foresee: **user decision** (§7) |
| Keep a copy of a device-made image on the PC and write it to further sticks ("clone") | RGL allows multiple sticks and use on a PC (§1.2); no licence text. **User decision**; not recommended as default (§2.5) |
| Ship any of these files with ARL | Never |

## 2. Technical

### 2.1 The device's System image (user's copy, verified)

| Item | Value |
|---|---|
| File | `thea1200_system.vhd`, 5,776,896 bytes on the stick |
| Container | Dynamic VHD (type 3), virtual size 262,144,000 bytes (250 MB), CHS 16000/1/32, 512 KiB blocks, 11 of 500 allocated, no parent, creator `rpaf` 1.0 on `Wi2k` |
| RDB | `RDSK` in sector 0, vendor "Cloanto", product "Amiga Forever"; no file system in the RDB (`FSHD` list empty: the Kickstart's FFS mounts it) |
| Partition | `DH0`, cylinders 12–15999, 512-byte blocks, 2 reserved, boot priority 0, DosType `DOS\3` in the RDB, boot block `DOS\1`, MaxTransfer `0x7FFFFFFF`, Mask `0xFFFFFFFE`, 30 buffers |
| Volume | `System`, 687 entries |
| Boot | `S:Startup-Sequence` = Cloanto's `Startup-Sequence_HardDrive 46.1 (20.6.11)`, byte-identical to Amiga Forever's; runs `S:User-Startup`, then `S:AFShared-Startup`, then `LoadWB` |

The Work image (`thea1200_work.vhd`, 13,655,040 bytes on the user's stick) was not available locally; its contents (System Manager, Personal Paint per the manual) are not verified.

### 2.2 Device System disk vs Amiga Forever's Workbench 3.1

Compared file by file (names, sizes, `$VER`, SHA-1) with the user's Amiga Forever `workbench-311.hdf` (volume `Workbench3.1`, 685 entries). All other files are identical.

| Only on the THEA1200 System disk | Only in Amiga Forever's image | Different |
|---|---|---|
| `Devs/Monitors/RTG` (RTG 0.26, 21.07.2026) + `RTG.info` | `Libs/Picasso96API.library` 2.300 | `Classes/DataTypes/picture.datatype`: THEA 40.6 (25.8.93), AF 40.4 |
| `Libs/rtg.library` 0.26 (21.07.2026) | `Libs/Picasso96/rtg.library` 40.3994, `emulation.library`, `fastlayers.library`, `uaegfx.card` | `Prefs/Env-Archive/Sys/wbconfig.prefs` (one flag) |
| `Prefs/Env-Archive/Sys/screenmode.prefs`: display ID `0x508E1000` (RTG), default size, depth 8 | `Storage/Monitors/UAE` (Picasso96 40.42) + `.info` | 12 icons in `Tools/` (`*.info`, same sizes, contents differ; probably icon positions, not checked) |
| `Prefs/Env-Archive/Sys/WBPattern.prefs` + `Prefs/Presets/Backdrops/1280x720/THEA1200-WB-01-64.ilbm` (backdrop, 420,384 bytes) | | |
| `S/User-Startup` (Amiga Forever's 6.1 with the Personal Paint assign for `Work:PPaint`; ARL's hook and `User-Startup.pre-arl` in the user's copy) | | |

So: THEA1200 System = Amiga Forever Workbench 3.1 − Picasso96 + the THEA1200 RTG driver + 720p Workbench settings and backdrop. There are no THEA-specific tools on the System disk; RGL's System Manager is "in the Work drawer" (manual p. 26).

### 2.3 The RTG driver

| Item | Fact | Source |
|---|---|---|
| Files | `Devs/Monitors/RTG` (15,232 bytes), `Libs/rtg.library` (51,156 bytes) | User's image |
| Tool types of `RTG.info` | default tool `sys:System/AddMonitor`; `CARDTYPE=UAEGfx`, `CGXSTUB=YES`, `MODELIST=TVHD`, `(TVSAFE=<YES or NO>)` | same |
| `cybergraphics.library` 41.4 | Not a file on the disk. `rtg.library` contains the name and version string "cybergraphics.library 41.4 (27.7.98)"; with `CGXSTUB=YES` it provides the CyberGraphX API in memory. No `Picasso96API.library`. This matches ARL's device log (cgx 41.4, no Picasso96API) | same; `docs/TODO.md` item 3 |
| Requirements | "RTG requires AmigaOS 3.1."; "Make sure that the RTG graphics card is enabled in the Amiga configuration."; "If conflicting third-party monitors are installed, move them from Devs to Storage." Device config: "Requires kickstart 40068. Driver won't load with older A1200 kickstart."; "Only works with a ZorroIII UAE RTG graphics card"; needs fast memory and 32-bit addressing | strings in the driver; `thea1200_system.uae` from the user's stick |
| Hardware it drives | UAE's own RTG board (`uaegfx`), the same board Amiberry and WinUAE emulate. So the image likely also shows 1280×720 in Amiberry on a PC with a Zorro III RTG board, as RGL says it can be used "with an emulator on a PC" | inference; not tried |
| Available separately | No ("THEA1200 RTG driver is also required, which is not provided in this download") | RGL tools page |

### 2.4 Does the device accept an image it did not make? What does it do with an existing one?

| Question | Finding | Status |
|---|---|---|
| Accepts other images | RGL: "different Workbench versions from the default 3.1" and "different sized Workbench virtual hard disk images" are possible. The device's own image is itself made by Amiga Forever on Windows, not on the device (`rpaf`/`Wi2k`), so "made elsewhere" is normal | RGL statement verified; acceptance of a specific foreign file not tested |
| Names | The user's stick: `thea1200_system.vhd`, `thea1200_work.vhd`, `thea1200_system.uae` at the root. Which of them the device checks to decide "Workbench found" is not documented | Names verified; detection rule not verified |
| Format | Dynamic VHD with RDB (§2.1). Media Access lists hard disks as `hdf, vhd` (manual p. 18). Whether a fixed VHD, a raw HDF under the `.vhd` name, or a non-RDB image works as System disk | Not verified |
| Existing image | "THEA1200 will search for Workbench starting at the USB stick nearest to the HDMI socket. If Workbench is not found, it will transfer Workbench onto the stick nearest the HDMI socket." So a found Workbench is used, not replaced. Evidence: the user's image still holds ARL's `S:User-Startup` change, and ARL then started from it on the device | RGL statement; user's run and image (2026-12-17) |
| Other files on the stick | Deployment adds the images; nothing says it removes other files. The user's stick holds the images next to `THEA1200/`, `ARL/` and games | Inference from the user's stick (order of events not recorded) |
| Firmware updates | Whether a firmware update changes the deployed template, or updates images already on sticks | Not verified |
| Stick format | Workbench page: "insert a FAT32 formatted USB stick"; manual p. 23: "FAT32 or exFAT"; Media Access: "exFAT or FAT32 MBR" | RGL; which applies to the Workbench deployment is not verified |

### 2.5 Ways to get a System disk onto an empty stick

| Way | Keeps everything the device gives? | Legal | Verdict |
|---|---|---|---|
| A. Amiga Forever Workbench only, built by ARL | No: no RTG driver → no 1280×720 screen, no cgx; no 720p prefs, no backdrop; no Work disk with System Manager | Not allowed (§1.1) | Out |
| B. Amiga Forever Workbench + RTG driver, prefs and Work disk copied from a device-made stick | Only as good as the device-made disk it copies from, which already has all of it. Needs VHD+RDB+FFS writing of a whole volume | Not allowed for the AF part (§1.1) | Out: no gain over D |
| C. Clone: byte copy of a device-made image kept on the PC, written to new sticks | Yes at the time of copying; may miss later firmware changes of the template; would carry over anything the first user wrote into it | RGL allows multiple sticks and PC use; no licence text | Optional, user decision |
| D. The device deploys its own images; ARL adds only its hook | Yes: ARL appends 3 lines to `S:User-Startup` (backup kept), nothing else | Fine | **Recommended** |

Answer to "or is the device-made disk always needed once?": yes, at least once per user; for each further stick either the device deploys again (D, one boot) or ARL clones (C).

## 3. RGL's WHDLoad package

### 3.1 Download

| Item | Fact |
|---|---|
| Page | https://retrogames.biz/support/thea1200/whdload/ |
| Link | https://drive.google.com/file/d/1lEfCD88fSUebTS8-Tw7h_skJWRXnkSv7/view?usp=sharing (direct: `https://drive.usercontent.google.com/download?id=1lEfCD88fSUebTS8-Tw7h_skJWRXnkSv7&export=download`) |
| Version, size, checksum | v1.0.0, 4,450,842 bytes, SHA-256 `130a6072a50eb6227064c555e56db44033414f727738fcd454bb4a64033c2af3` (matches RGL's page; downloaded once on 2026-12-17 17:00 UTC for this check and deleted afterwards, since it holds Kickstarts and `decisions.md` keeps the device's Kickstarts off the PC; three attempts on 2026-12-16 hit "Quota exceeded", `thea1200-route-b.md` §6) |
| Short link | `retrogames.biz/links/thea1200/whdload` redirects to the page above |
| Installing and updating | Manual p. 19: unzip so that `THEA1200` is at the top level of the stick. Update: "For safety, rename THEA1200 directory on your USB stick to something else, such as THEA1200_previous", unzip the new one, check `THEA1200/version.txt`. "THEA1200 WHDLoad Package will periodically be updated" |
| Terms | None stated (§1.2) |

### 3.2 Contents (verified)

| Path | Content |
|---|---|
| `Games/`, `Programs/`, `Demos/` | Empty (needed by firmware ≤ 1.0.2 only) |
| `THEA1200/version.txt` | `Version 1.0.0` (13 bytes, no newline) |
| `THEA1200/Kickstarts/` | **Real ROM images**, CRC32 = known dumps: `kick33180.A500` (1.2, `A6CE1636`), `kick34005.A500` (1.3, `C4F0F55F`), `kick37175.A500` (2.04, `C3BDB240`), `kick37350.A600` (2.05, `43B0DF7B`), `kick39106.A1200` (3.0, `6C9B07D2`), `kick40060.CD32` + `CD32_EXT` (`1E62D4A5`, `87746BE2`), `kick40063.A600` (3.1, `FC24AE0D`), `kick40068.A1200` (`1483A091`), `kick40068.A4000` (`D6BAE334`); `.RTB` for 33180, 33192, 34005, 40063, 40068 A1200/A4000 |
| `THEA1200/whdboot/WHDLoad` | WHDLoad 19.1 [build 6907] (02.12.2024) |
| `THEA1200/whdboot/AmiQuit` | 76-byte program: uaelib call 13 (quit emulator) |
| `THEA1200/whdboot/boot-data.zip` | 86 files: Amiberry's older WHDBooter set (`WHDBooter/GameBootLoader`, `Find_AutoStartup`, `SplashScreen`, `WSConfigs/`, `S/startup-sequence` that runs them), C: commands and libraries dated 2016, XPK libraries, `C:WHDLoad`, `C:uae-configuration`, `C:AmiQuit` |
| `THEA1200/whdboot/game-data/whdload_db.xml` | Amiberry XML database, time stamp 2025-03-03, 10,706 entries |
| `THEA1200/whdboot/save-data/` | `Autoboots/`, `Debugs/`, `Savegames/` (empty), `Kickstarts/*.RTB` |

The user's stick listing (`docs/TODO.md` item 3) has the same names, so the device-filled `Kickstarts/` may simply be the package's own files; whether the device overwrites them is not verified. RGL: "When you use Media Access for the first time on THEA1200, the system will copy the Amiga Kickstart ROM's to your USB stick inside the WHDLoad package from internal memory", and "After copying or updating THEA1200 WHDLoad Package on a USB stick, the THEA1200 will need to prepare the contents when you next launch a program stored on it" (https://retrogames.biz/support/thea1200/whdload/).

### 3.3 Is an equivalent package possible?

| Point | Finding |
|---|---|
| Does the firmware check the package? | Yes, for its presence: "On selecting the Media Access carousel card, if you see a warning that the WHDLoad package is not installed, follow the on-screen instructions …" (manual p. 17). Which files it checks (`version.txt` or others) is not documented, not verified. "Prepare the contents … after copying or updating" suggests it also notices a new version (inference). Manual p. 18: "You should regularly check our website for updates to THEA1200 WHDLoad Package." |
| Amiberry 8.5's `whdboot/boot-data.zip` | 27 files, all also in RGL's 86 with the same hashes; it lacks the booter programs (`GameBootLoader` etc.), `WHDLoad` and the startup script, because Amiberry 8.5 builds the startup itself (`src/osdep/amiberry_whdbooter.cpp`). RGL's package therefore follows the older Amiberry layout that RGL's firmware expects (inference) |
| Licence of Amiberry's set | Its C: commands and libraries are AmigaOS binaries (dates 2016); their licence is not stated. Not a clean basis either |
| Verdict | An equivalent cannot be checked without the device and has no legal advantage. For the Carousel use RGL's own package, fetched from RGL's link. ARL's own route (Workbench mode) does not need it, except for its `Kickstarts/` |

## 4. Detection and flows

### 4.1 What ARL reads on the stick (read-only)

| Check | How |
|---|---|
| Device Workbench | `thea1200_system.vhd` at the root: VHD footer `conectix`, type 2 or 3, no parent; `RDSK` in the first 16 sectors; first partition `DOS\0`–`DOS\7` (refuse PFS3/SFS and anything else); volume `System`; `S/Startup-Sequence` calls `S:User-Startup`; `Devs/Monitors/RTG` present. `thea1200_work.vhd` present |
| Own Workbench (not the device's) | Same image checks pass but `Devs/Monitors/RTG` is missing: say "your own Workbench; ARL's screen depends on its RTG driver" |
| ARL's hook | ARL's marker in `S/User-Startup` |
| RGL's package | `THEA1200/version.txt` (read the version), `THEA1200/whdboot/WHDLoad`; Kickstarts: names and sizes under `THEA1200/Kickstarts/` (no reading of contents needed) |
| ARL-prepared | ARL's own files under `ARL/` (version) |
| Empty | None of the above; other files are the user's and stay untouched |

### 4.2 What ARL does, per state

| Stick | ARL on the PC | User afterwards |
|---|---|---|
| Empty (or only user files) | Games, ARL, `ARL/install` with a Workbench icon; RGL's package (official download, SHA-256 checked) if the user wants the Carousel too or the stick lacks Kickstarts | THEA1200: Options › Switch to Workbench mode (or Boot mode = Workbench). The device deploys its Workbench. On the Workbench: open USB Fixed, double-click "Start ARL with Workbench" (installs the hook and starts ARL at once). Alternative: switch off, plug the stick into the PC, ARL adds the hook by itself |
| Device Workbench, no hook | Games, ARL; append the hook to `S:User-Startup` in the image (backup), as `TODO.md` item 1 plans | Boot mode = Workbench once; ARL starts at every boot |
| Device Workbench with hook | Update games and ARL | Nothing |
| Own Workbench (no RTG driver) | As above, with the warning of §4.1 | As above |
| RGL's package only | As "Empty", keeping the package | As "Empty" |
| ARL-prepared, no Workbench yet | Update; repeat the Workbench step in the summary | As "Empty" |

Fewest steps for a new user: one preparation on the PC, Switch to Workbench mode, two double-clicks. No typing, no second trip to the PC, no reboot.

The Carousel needs RGL's package on the stick for WHDLoad games (§3); ARL's route only needs its `Kickstarts/`. On a stick without the package and without Kickstarts, kickemu games cannot start from ARL until the package is there.

## 5. `S:AFShared-Startup` (Cloanto's documentation)

| Item | Fact | Source |
|---|---|---|
| The script | `Amiga_Forever_shared-startup 7.0 (14.11.14)`, byte-identical in the device's image and Amiga Forever's; header "cloanto.com/kb/15-126 … used to invoke Amiga tasks requested by the host" | Both images |
| Documented behaviour | "If the title has one or more Automation actions set (i.e. the RP9 manifest contains a `<startup>` element), then those are executed. Otherwise, if a volume named "AF-Application" is detected, the "S/user-startup" file on that volume is executed … By default, the session is shut down after the execution of "S/user-startup" has completed." | Cloanto KB 15-126, https://www.amigaforever.com/kb/15-126 |
| Automation path | `C:GetHostVar AF-Execute` asks the emulator through `uae.resource` (uaelib call 82, the configuration interface, key prefix `retroplatform.`). The Amiga Forever player supplies the value from an RP9 title. On the THEA1200 the configuration interface does not answer (`host-config get *` failed, `thea1200-route.md` §9), and the device's configuration is not ARL's to change | `C/GetHostVar` 1.4 code (verified locally); behaviour on the device inferred |
| `AF-Application` path | Needs a volume or assign named `AF-Application` before `S:AFShared-Startup` runs. The THEA1200's volumes are `System`, `Work`, `USB Fixed` (`DH2:`) and `USB Removable` (`DH3:`), named by the device; a FAT32/exFAT label cannot hold 14 characters anyway. Only a new partition in the Work image's RDB, or an assign in `S:User-Startup`, could create it: both edit a device image | Volume names from RGL's tools page; RDB idea not verified |
| Shutdown | `C:Shutdown` 1.4 calls uaelib 13 (quit the emulator), like RGL's `AmiQuit`; skipped only if `AF-Application:S/NoShutdown` exists | Code of `C/Shutdown` and the script |

Result: nothing on the stick is run by `S:AFShared-Startup` on the THEA1200. Starting ARL needs the `S:User-Startup` hook in the System image (route B as designed).

## 6. Community reports

Searched 2026-12-17. EAB (bot wall), Reddit (403), AmiBay (403) and Lemon Amiga (Cloudflare) could only be seen through search snippets; a1k.org and AmigaLove had no THEA1200 hits.

| Topic | Report | Source | Status |
|---|---|---|---|
| Replaced or hand-made `thea1200_system.vhd` / `thea1200_work.vhd` | No public report found | — | Not found |
| Own Workbench versions | RGL's July Q&A as summarised: "it can also boot Workbench from a USB flash drive, so users can choose any version of the operating system they like" (amiga-news.de, 2026-07-11); "A USB stick can hold another legally owned Workbench version" (Oasis BBS, 2026-07-14) | http://www.amiga-news.de/en/news/AN-2026-07-00048-EN.html ; video https://www.youtube.com/watch?v=atZFmK9aOCI | Secondary summaries |
| AmigaOS 3.2 | Dan Wood's review shows "Running AmigaOS 3.2" (chapter at 22:01, about 30 s); Amigatronics: "runs AmigaOS 3.2 from Hyperion without a hitch". Neither says how it was installed or whether 1280×720 RTG works. The Retro Hour with RGL's Darren Melbourne and Chris Smith covers "running custom Workbench and AmigaOS 3.2 setups straight from a USB stick" (audio not heard) | https://www.youtube.com/watch?v=pAAitZWtN_c ; https://en.amigatronics.com/2026/12/12/dan-wood-thea1200-review-greaseweazle-floppy/ ; https://theretrohour.com/the-a1200-is-here-behind-the-scenes-with-retro-games-ltd/ | Method not found |
| RTG driver files | No public mention of the file names or of copying the driver into another Workbench. EAB: "custom RTG solution written for it, used for workbench and settlers II" | https://eab.abime.net/showthread.php?p=1822983 | Snippet only |
| Hard files in Media Access | AmiBay (about 2026-12-16): a full CF-card image crashed back to the Carousel; a single-partition, non-RDB HDF made in WinUAE/FS-UAE worked, "many already downloaded HDFs don't". Another post: pressing Menu on `thea1200_system.vhd` "writes a matching .uae file next to it" | https://www.amibay.com/threads/thea1200-rather-disappointing.2463549/ | Snippets only |
| Per-program settings | Per-ADF `.cfg` files beside the `.adf` contain e.g. `kickstart_rom_file=/tmp/mnt/usb0/THEA1200/Kickstarts/kick37175.A500`, `manhattan.amiga_model=A500R130`: the device uses the stick's `THEA1200/Kickstarts/` for user programs. Its README names the device's Amiberry as 5.8.10 (edited several times; uncertain) | GitHub `szkrawcz/thea1200-real-floppy` (2026-12-16/17) | Third-party project |
| Modern WHDLoad installs | "refused to work … stopping at a command line" | https://thec64community.online/thread/1992/initial-thoughts-problems-a1200 (2026-12-17) | One user. RGL's package has WHDLoad 19.1 (§3.2); installs that need WHDLoad 20 would fail with it (inference) |
| Using Amiberry's whdboot or an own WHDLoad instead of RGL's package | No report found | — | Not found |
| Licensing | No RGL mention of Hyperion. Third parties: "genuine Workbench 3.1 properly licensed through Cloanto" (The Boundless Void, 2026-09-11) | https://www.youtube.com/watch?v=sByCHULLhCs | Consistent with §1.2 |
| Firmware | Update download "temporarily disabled"; at least one AmiBay user is on 1.0.0 | https://retrogames.biz/support/thea1200/upgrade/ | Verified (page) |

## 7. Open points

- Exact Amiga Forever EULA text (the user's installation shows it; the KB quotes above are Cloanto's summary).
- The device's "Legal notices" menu text.
- Which file the firmware checks for "Workbench found"; whether a fixed VHD or raw HDF works as `thea1200_system.vhd`.
- Whether deployment ever removes or overwrites files on a stick that already holds ARL and games (the user's stick suggests not).
- Which package files the firmware checks (it warns when the package is missing), and what "prepare the contents" writes.
- Whether RGL's WHDLoad 19.1 limits which installs the Carousel can start (one report of modern installs failing).
- Work image contents (System Manager, Personal Paint): not examined.
- User decisions: (1) may ARL download RGL's package (with Kickstarts) through the PC onto the stick; (2) offer the clone option (§2.5 C) or not.

## 8. Recommendations

1. Do not build Workbench disks from Amiga Forever. The device's own deployment stays the only source of the System and Work images (way D).
2. Stop copying the user's Kickstarts to the stick for the THEA1200 (`WhdloadKit`); use `THEA1200/Kickstarts/` only, and fetch RGL's package when it is missing (after the user's yes, §7).
3. Detect the stick states of §4.1 on every preparation and act as in §4.2: write the hook into a device-made image when it lacks one; otherwise prepare everything else and show the one device step.
4. Ship `ARL/install` with a Workbench icon on the stick ("Start ARL with Workbench") that installs the hook and starts ARL immediately, so the first device run needs no typing and no reboot; keep `execute DH2:ARL/install` as the documented fallback.
5. Do not use `S:AFShared-Startup`.
6. For the Carousel, use RGL's own package from its official link, verified against RGL's published SHA-256; do not assemble an equivalent.
