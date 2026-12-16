# Research: file formats, archives and USB sticks

Scope: how the launcher detects game files on a stick, which formats Amiberry opens itself,
how multi-disk sets are grouped, which libraries read the containers (TypeScript/Node, Rust,
Go), how extraction is done, how USB sticks are found per OS, and where the database lives.

Main sources (more are given inline):

- Amiberry source, commit `774889b0` (2026-12-15), cited as `amiberry:<file>`:
  https://github.com/BlitterStudio/amiberry/tree/774889b0782fe165fcaca028e8645e902a02c002/src
- ADF FAQ (Laurent Clévy): http://lclevy.free.fr/adflib/adf_info.html
- TOSEC naming convention: https://www.tosecdev.org/tosec-naming-convention
- Library data: npm registry, crates.io and GitHub APIs, queried 2026-12-16.

## 1. Formats

### 1.1 Overview

Offsets are in bytes; "BE" means big endian. "Amiberry direct" means Amiberry opens the
file as it is, without the launcher extracting anything.

| Format | Ext. | Detection | Amiberry direct | Notes |
|---|---|---|---|---|
| ADF | .adf | size 901 120 (DD) or 1 802 240 (HD); 80–84 cylinders = multiple of 11 264 (DD); block 0 starts with `DOS` + flag byte 0–7 if it is an AmigaDOS disk | yes | Non-DOS bootblocks are normal for trackloader games; size is the reliable signal |
| Extended ADF | .adf | `UAE-1ADF` or `UAE--ADF` at 0 | yes | Per-track headers, can hold raw MFM tracks (copy protection) |
| ADZ | .adz, .adf.gz | gzip `1F 8B` at 0; inner data is an ADF | yes | Amiberry gunzips any `1F 8B` file (`amiberry:zfile.cpp`) |
| DMS | .dms | `DMS!` at 0; 56-byte header; tracks start with `TR` | yes (built-in xDMS) | May contain a banner (track 0xFFFF) and FILE_ID.DIZ (track 80) as text |
| IPF | .ipf | `CAPS` at 0 | yes, only with the `capsimg` plugin | Without the plugin: "capsimg.so not found" (`amiberry:osdep/amiberry_gui.cpp`) |
| SCP, FDI, DSQ, WRP | .scp .fdi .dsq .wrp | `SCP` / `Formatted Disk Image file` / `PKD` at 0 | yes | Rare; treat like floppy images |
| HDF | .hdf .hdz .hda | `RDSK` in one of the first 16 blocks (full disk with RDB), or `DOS\0`–`DOS\7`, `PFS\1`, `SFS\0` at 0 (single partition) | yes, as hard file | Amiberry suggests an expanded A1200 for these |
| WHDLoad package | .lha .lzh (.lzx) | LHA (see below), contains a `*.slave` with `WHDLOADS` id | yes: `--autoload x.lha` | WHDBooter mounts the archive itself as DH1, read-only content, saves go to Amiberry's `save-data` |
| LHA/LZH | .lha .lzh | bytes 2–6 are `-lh?-` or `-lz?-` (header levels 0–2) | yes | Amiga LhA mostly writes `-lh5-`; names are raw bytes (Amiga = ISO-8859-1) |
| LZX | .lzx | `LZX` at 0 | yes | Amiga-only archiver, older WHDLoad installs |
| ZIP | .zip | `PK\3\4` at 0 (`PK\5\6` empty) | yes for floppy images inside | Names are CP437 unless flag bit 11 (UTF-8) is set |
| RP9 | .rp9 | ZIP containing `rp9-manifest.xml` | yes (`--autoload`) | Amiga Forever package format |
| 7z | .7z | `37 7A BC AF 27 1C` at 0 | yes for floppy images inside | Solid archives: no cheap random access |
| RAR | .rar | `Rar!\x1A\x07\x00` (v4), `Rar!\x1A\x07\x01\x00` (v5) | **no** on Linux/macOS (`A_RAR` is off in `amiberry:osdep/sysconfig.h`; Windows WinUAE code uses unrar.dll) | Uncommon for Amiga material; extract |
| gzip | .gz | `1F 8B` | yes | Single file; look at the inner data |
| xz | .xz | `FD 37 7A 58 5A 00` | yes | Single file |
| tar | .tar | `ustar` at 257 | yes (archive browsing) | Rare for games |
| ISO 9660 | .iso | `CD001` at 0x8001 (2048-byte sectors) | only as a **CD image** (`--autoload`/`--cdimage`) | A game-collection ISO must be read by the launcher, never handed to Amiberry |
| CUE/BIN | .cue + .bin | text with `FILE` and `TRACK` lines; BIN raw: `CD001` at 0x9311 (MODE1/2352) or 0x9319 (MODE2/2352) | yes (CD image) | CD32/CDTV games with CD audio tracks |
| CHD | .chd | `MComprHD` at 0 | yes (CD; Amiberry asks CD or hard file) | MAME compressed disc image |
| Amiga executable | (none) | `00 00 03 F3` (HUNK_HEADER) at 0 | yes (as floppy "exe") | Used to detect slaves and programs |
| Workbench icon | .info | `E3 10 00 01` at 0 | n/a | Icon image + tool types; usable as fallback cover |

Sources: magic bytes and Amiberry handling from `amiberry:zfile.cpp` (functions `iszip`,
`zfile_is_diskimage`, archive table), `amiberry:main.cpp` (`--autoload` accepts `.rp9`,
`.lha/.lzh/.lzx`, `.cue/.iso/.chd`), `amiberry:osdep/imgui/play_content_detection.cpp`
(extension classes). 7z/RAR/ISO/xz/tar magic numbers are the published format signatures.
The `RDSK` 16-block limit is the RDB rule from the AmigaOS docs (not re-verified here).

### 1.2 ADF details

- Geometry: DD = 80 cyl x 2 heads x 11 sectors x 512 = 901 120 bytes; HD = 22 sectors =
  1 802 240 bytes (ADF FAQ).
- Bootblock = first 1024 bytes: `0x00` "DOS" + flags (0 OFS, 1 FFS, 2 OFS-INTL, 3 FFS-INTL,
  4 OFS-DC, 5 FFS-DC), `0x04` checksum, `0x08` root block (880), `0x0C` boot code (ADF FAQ §4.1, §5.2).
- Checksum (ADF FAQ §4.1): add the 256 BE longwords, with the checksum longword set to 0;
  on carry add 1; then invert. Short form: the sum with end-around carry over all 256
  longwords, stored checksum included, is `0xFFFFFFFF` for a valid bootblock.
- **Bootable** = starts with `DOS` and has a valid checksum. A bootable disk can still carry
  only the standard boot code (an AmigaDOS disk that runs `s/startup-sequence`) or custom
  code (trackloader). A disk without `DOS` or with a bad checksum does not boot; in a multi-disk
  set that is the normal case for disks 2..n.
- Volume name: root block at block 880 (byte 450 560); name length at block offset 432,
  name (max 30 chars) at 433 (ADF FAQ, root block table). Useful for grouping and for
  spotting save disks ("Save", "SaveDisk", "Saves").
- Extended ADF (`amiberry:disk.cpp` comment): `UAE-1ADF`, u16 reserved, u16 track count
  (default 160), then per track: u16 reserved, u16 type (0 = AmigaDOS, 1 = raw MFM),
  u32 available bytes, u32 track length in bits; track data follows.

### 1.3 Recognising a WHDLoad game

- Slave = AmigaDOS hunk executable: starts `00 00 03 F3`; for the usual one-hunk slave the
  code starts at file offset 0x20 with `70 FF 4E 75` (moveq #-1,d0; rts) and the id
  `WHDLOADS` at 0x24. Robust check, as Amiberry does it: search `WHDLOADS` in the first
  256 bytes, then read `ws_Version` (u16 BE) and `ws_Flags` (u16 BE) directly after it;
  flag bit 4 = needs 68020, bit 5 = needs AGA (`amiberry:osdep/amiberry_whdbooter.cpp`,
  `detect_slave_hardware_from_header`).
- Newer slaves also carry relative pointers to name, copyright/year and info strings and the
  needed Kickstart (`ws_name`, `ws_copy`, `ws_info`, `ws_kickname`). Exact offsets: see
  `whdload.i` in the WHDLoad developer package (not verified here). Reading them at scan time
  gives a name and year without any online lookup.
- Typical package layout (one top folder, name may differ from the archive name):
  ```
  Turrican2_v1.3_0001.lha        archive name: <Name>_v<slave version>[_<variant>]...
    Turrican2.info               drawer icon (top level)
    Turrican2/
      Turrican2.slave            1..n slaves (variants: AGA, CD32, NTSC, Files, Image, ...)
      Turrican2.info             start icon; tool types like SLAVE=..., PRELOAD
      ReadMe(.info), Manual(.info)
      disk.1, disk.2 ...         disk images ("Image" installs) or data/ (files installs)
  ```
- Amiberry matches packages against `whdload_db.json` by **SHA-1 of the archive file**, and
  otherwise scans for `.slave` files (`amiberry:osdep/amiberry_whdbooter.cpp`). The launcher
  should therefore never repack WHDLoad archives.
- An unpacked WHDLoad folder (a directory with a slave) is a game too; Amiberry's GUI accepts
  folders, `--autoload` only accepts `.lha/.lzh/.lzx` (`amiberry:main.cpp`). Launching a
  folder from the command line: not verified.

### 1.4 ISO: game container vs. CD32/CDTV game

| Check | CD32/CDTV game | Container of games |
|---|---|---|
| Root has `CD32.TM` / `CDTV.TM` | yes (trademark file the console checks; sources below) | no |
| Joliet / Rock Ridge | not used (CD32 discs are ISO 9660 level 2, mode 1) | usually Joliet (Windows tools) and/or Rock Ridge (mkisofs `-J -R`) |
| Typical contents | `S/startup-sequence`, `C/`, `Libs/`, data | many `.adf/.lha/.zip/.dms` files, folders per letter or genre |
| Delivery | often CUE/BIN with audio tracks, or CHD | plain `.iso`, sometimes UDF on DVDs |

Sources: CD32.TM/CDTV.TM and "ISO 9660 level2 mode1, Rock Ridge and Joliet not compatible":
https://www.sites.google.com/site/jamesskingdom/Home/computers-exposed/amiga-cd32 and
https://aminet.net/disk/misc/isocd-win.readme.

Rule: `*.TM` present, or a CUE with audio tracks -> CD game, give it to Amiberry as CD image.
Otherwise, if the tree contains game files -> container, browse it as a folder. A bootable
Amiga data CD without `.TM` (rare) is shown as a container and can still be offered as "start
as CD" by the user.

ISO 9660 details for an own reader: volume descriptors start at sector 16 (type byte + `CD001`);
type 1 = primary (8.3 upper-case names), type 2 = supplementary; Joliet = type 2 with
escape sequence `%/@`, `%/C` or `%/E` at descriptor offset 88 (UCS-2 BE names, max 64 chars);
Rock Ridge = SUSP `SP` entry in the root directory record and `NM` (name) entries; UDF
bridge discs have `BEA01`/`NSR02|03` descriptors after the ISO ones. Files are contiguous
extents (only files over 4 GiB use several extents), so a member can be read as a byte range.

### 1.5 Other relevant conventions

- `.m3u` playlists list the disks of a multi-disk game, one relative path per line with `/`;
  THEA500 Mini requires them for 4+ disks
  (https://retrogames.biz/support/thea500-mini/manuals/update-1-1-1). RetroArch and similar
  front ends use the same idea.
- Amiberry writes floppy changes of read-only or archived images to `<name>_save.adf` /
  `<name>.save_adf` either next to the image or in its save-images folder
  (`amiberry:disk.cpp`, `DISK_get_saveimagepath`). When this is used exactly depends on
  config (not verified in detail).
- Amiga file names may contain characters FAT cannot store (`? * " < > |`). UAE keeps such
  names and Amiga attributes in `_UAEFSDB.___` files when mounting host folders. Avoid
  extracting WHDLoad archives to FAT; let Amiberry mount the archive.

## 2. Multi-disk games

### 2.1 Naming patterns seen

| Pattern | Example | Strength |
|---|---|---|
| TOSEC media | `Lemmings (1991)(Psygnosis)(Disk 1 of 2).adf`, `(Disk 06 of 13)`, `(Side A)` | strong (has total) |
| TOSEC media label | `... (Disk 2 of 2)(Save Disk)`, `(Program)`, `(Data)`, `(Disk B)` | label, last `( )` field |
| Word + number | `Game Disk1.adf`, `Game_Disk_2.adf`, `Game-disk3.adf`, `Game (Disk 1).adf`, `Game [Disk 1].adf` | strong |
| Short marker | `Game_d1.adf`, `Game-D2.adf`, `Game dsk1.adf` | medium |
| Bare number | `Game-1.adf`, `Game_2.adf`, `Game 3.adf` | weak |
| Letter | `Game_a.adf`, `Game-b.adf`, `GameA.adf` | weak |
| Glued digit | `Game1.adf`, `Game2.adf` | very weak (`Turrican2.adf`, `Lemmings2.adf` are single games) |
| WHDLoad image install | `disk.1`, `disk.2` inside the package | not grouped by the launcher (WHDLoad handles it) |
| Playlist | `Game.m3u` listing the files | authoritative |

TOSEC field order: title, version, demo, date, publisher, system, video, country, language,
copyright, development status, media type, media label, then dump flags `[cr][f][h][m][p][t][tr][o][u][v][b][a][!]`
(TOSEC naming convention). Different dumps (`[a]`, `[a2]`, `[cr X]` vs `[cr Y]`) of the same
title are **different sets** and must not be mixed.

Save disks: TOSEC label `(Save Disk)`/`(Save)`; names like `Game_save.adf`, `Game-SaveDisk.adf`;
ADF volume name containing "save"; a formatted, nearly empty DOS disk next to a set. A save
disk belongs to the set but is not "disk n" and is inserted only on request (or into DF1).

### 2.2 Grouping algorithm (sketch)

Input: the floppy-image files of one directory, or of one archive (all directories inside
it treated separately). Output: game sets with ordered disks plus optional save disks.

```
for each file f:
  stem = name without extensions (.adf .adz .dms .ipf .adf.gz), Unicode NFC
  key  = casefold(stem), "_" "." "-" runs -> " ", spaces collapsed
  try marker regexes in order of strength (first match wins):
    T1  \((?:disk|disc) (\d+|[a-z]) of (\d+)\)                 -> index, total
    T2  \(side ([a-z])\)                                       -> index
    W   [\s([]*(?:disk|disc)\s*(\d{1,2}|[a-h])[\s)\]]*$        -> index
    S   \s(?:d|dsk)\s?(\d{1,2})$                               -> index
    N   \s(\d{1,2})$ ;  L  \s([a-h])$ ;  G  ([^\d\s])(\d)$     -> weak index
  label = last "(...)" before "[" flags if it is a known media label (save, data, program, boot, ...)
  base  = key with only the matched marker (and the label) removed; dump flags stay
group files by (directory, base)
for each group:
  weak-only groups (N, L, G) are accepted only if >= 2 members, indexes are 1..n
    (or a..n) without gaps and the images have a plausible size; otherwise split
    the group back into single-disk games
  letters -> numbers (a=1); sort by index; save-labelled files -> saveDisks
  if total known: mark incomplete (missing index) or extra disks
  duplicates of one index (e.g. two "Disk 1") -> split by remaining name difference
  sanity: disk 1 should be bootable (DOS + checksum); if not, but exactly one other
    disk is, warn and keep the name order (do not reorder silently)
files with no marker -> single-disk game, unless an .m3u in the folder lists them
.m3u files override everything for the files they list
```

Archive rule from the spec: an archive whose images (1–5, extended to "one set") all share
a name prefix with the archive name is one game; images, `.txt` and pictures in the same
archive are its description and cover. Prefix check: normalised archive name and normalised
set base share a common prefix of at least ~60 % of the shorter one, or one contains the
other (threshold to be tuned with real data). An archive with several unrelated sets is a
collection: each set becomes its own game.

Persist the result (game id -> ordered file list) in the DB and in the stick's sidecar data
so the user's manual fixes survive rescans. Writing an `.m3u` next to loose ADFs also helps
other devices, but changes the user's folders: make it optional.

## 3. Libraries

Legend: **pure** = no native code (JS/WASM, Rust without C, Go without cgo);
**RA** = random access (reads one member without reading the whole archive).

### 3.1 TypeScript / Node.js

| Need | Library | Version, licence | Pure | RA / streaming | Notes |
|---|---|---|---|---|---|
| ZIP | `yauzl` | 3.4.0, MIT | yes | RA from fd, per-entry streams | 77 M downloads/week; good for big zips on a stick |
| ZIP | `@zip.js/zip.js` | 2.27.0, BSD-3 | yes | RA via readers, streams | Zip64, also browsers |
| ZIP/gzip | `fflate` | 0.8.4, MIT | yes | in memory / streaming | Small, fast; fine for in-memory nested zips |
| 7z, RAR, LZH, ISO, UDF, gz, xz, tar | `7z-wasm` | 1.2.0 (7-Zip 24.09), 7-Zip licence (LGPL-2.1 + unRAR restriction) | WASM | RA on real files via Emscripten NODEFS | One module covers almost every container; CLI-style API (`callMain`) |
| 7z | `7z-iterator` | 2.2.16, MIT | yes | streaming iterator | LZMA1 folders must fit in one buffer |
| zip/7z/rar/tar (libarchive) | `libarchive-wasm` | 1.2.0, MIT | WASM | whole archive in memory | README lists only ZIP, 7z, RAR4/5, TAR (no LHA/ISO) |
| full libarchive | `archive-wasm` | 2.1.0, **GPL-3.0** | WASM | in memory | Has LHA and ISO, licence probably unsuitable |
| LHA | `@kirinsaninc/lhats` | 0.1.0 (2026-08), MIT | yes | in memory | lh0/1/4/5/6/7, filename decoder hook (Latin-1 fallback); very new, ~1 k downloads/week |
| ISO 9660 | `@gcu/iso9660` | 0.1.0, MIT | yes | whole ISO as ArrayBuffer | Joliet; pre-1.0; unusable for multi-GB ISOs |
| RAR | `node-unrar-js` | 2.0.2, MIT wrapper of unRAR | WASM | in memory / file | Only if RAR is wanted |
| gzip | `node:zlib` | built in | yes | streaming | |
| xz | `xz-decompress` | 0.2.3, MIT | WASM (xz-embedded) | streaming | `@napi-rs/lzma` (MIT) is native/prebuilt |
| tar | `tar-stream` | 3.3.0, MIT | yes | streaming | |
| DMS | none on npm | | | | gap |

### 3.2 Rust

| Need | Crate | Version, licence | Pure | RA / streaming | Notes |
|---|---|---|---|---|---|
| ZIP | `zip` | 9.9.0, MIT | yes (default features) | RA (`Read + Seek`) | Standard choice; `rawzip` (MIT) is a lean alternative |
| 7z | `sevenz-rust2` | 0.28.0, Apache-2.0 | yes | per-block | Active fork of `sevenz-rust` |
| LHA | `delharc` | 0.8.0, MIT/Apache-2.0 | yes | streaming | lh5–7 by default, lh1/lz/pm as features; README mentions Aminet |
| ISO 9660 | `hadris-iso` | 2.5.0, MIT | yes | RA, allocation-free reads | Joliet, Rock Ridge, El Torito |
| DMS | `xdms` | 0.2.0 (2026-05), MIT/Apache-2.0 | yes | in memory | Very new, few downloads |
| retro all-in-one | `unarc-rs` | 0.8.1, MIT/Apache-2.0 | mostly (not verified for RAR) | lib API | DMS (all modes, DIZ, banner), ADF/HDF file systems, LHA, ZIP, 7z, RAR, LZX...; 22 GitHub stars |
| RAR | `unrar` | 0.5.8, MIT/Apache (+ unRAR licence) | no (C++) | file based | optional |
| gzip | `flate2` | 1.1.11, MIT/Apache-2.0 | yes (miniz_oxide) | streaming | |
| xz | `lzma-rust2` | 0.26.1 | yes | streaming | `liblzma` crate = native |
| tar | `tar` | 0.4.47 | yes | streaming | |
| libarchive | `compress-tools` | 0.16.2 | no (libarchive) | streaming | Covers LHA + ISO in one, but needs libarchive on every target |

### 3.3 Go

| Need | Package | Licence | Pure | RA / streaming | Notes |
|---|---|---|---|---|---|
| ZIP | `archive/zip` (stdlib) | BSD-3 | yes | RA via `io.ReaderAt` | |
| 7z | `github.com/bodgit/sevenzip` | BSD-3 | yes | `io/fs` | active (pushed 2026-12) |
| RAR | `github.com/nwaples/rardecode/v2` | BSD-2 | yes | streaming | |
| multi-format | `github.com/mholt/archives` | MIT | yes | `io/fs` | zip, tar, rar, 7z + gz/xz/bz2/zstd/...; format identification; **no LHA, no ISO** |
| gzip, tar | `compress/gzip`, `archive/tar` | stdlib | yes | streaming | |
| xz | `github.com/ulikunitz/xz` | BSD-3 style | yes | streaming | |
| ISO 9660 | `github.com/kdomanski/iso9660` | BSD-2 | yes | RA | **no Joliet**, Rock Ridge experimental |
| ISO 9660 | `github.com/diskfs/go-diskfs` | MIT | yes | RA | Rock Ridge, El Torito; Joliet code exists, completeness not verified |
| LHA | `github.com/winebarrel/golzh` | CC0 | yes | ? | brand new (Dec 2026, 0 stars); `koron-go/lha` is WIP |
| DMS | none found | | | | gap |

### 3.4 Gaps and how to fill them

| Gap | Fill |
|---|---|
| DMS in TS and Go (Rust only very young crates) | Port **xDMS 1.3** (Andre Rodrigues de la Rocha, *public domain*; ~1 400 lines C, see `amiberry:archivers/dms/`). Port from the original public-domain sources, not from Amiberry's GPL tree. Modes: NOCOMP, SIMPLE, QUICK, MEDIUM, DEEP, HEAVY1/2; encrypted DMS can be rejected. |
| LHA in Go (and TS, if `lhats` is not trusted) | Own decoder for `-lh0-`, `-lh5-/-lh6-/-lh7-` (static Huffman + LZSS, ~500–700 lines) and header levels 0–2. References with permissive licences: Lhasa (ISC, https://github.com/fragglet/lhasa), libarchive `archive_read_support_format_lha.c` (BSD; supports only lh0, lh5, lh6, lh7). |
| ISO with Joliet + Rock Ridge and random access (TS, Go) | Own reader (~300–500 lines): volume descriptors, path through directory records, Joliet SVD, `NM` entries. Gives byte ranges that nested readers use directly. |
| "Everything" fallback | `7z-wasm` in Node; external tools on Linux (`7zz`, `bsdtar`, `lhasa`, `xdms` exist as distro packages). External tools mean bundling per OS/arch; prefer in-process code. |

7-Zip itself unpacks LZH and ISO but not DMS or ADF (https://www.7-zip.org/, "Unpacking only"
list). libarchive reads LHA (lh0/5/6/7) and ISO 9660 with Joliet and Rock Ridge but not DMS.

## 4. Extraction strategy

### 4.1 Scan time (metadata only, no full extraction)

- Read archive directories only: ZIP central directory (names, sizes, CRC-32), 7z header,
  LHA headers (walk header to header, skipping packed data), ISO directory records.
- Read small members into memory: images (cover), `.txt`/ReadMe/FILE_ID.DIZ (description),
  `.info`, the first 256 bytes of `*.slave`, the bootblock + root block of ADFs (an ADF
  inside a ZIP needs inflating 880 KB; acceptable).
- Nested containers: an ISO member is a contiguous byte range, so "ZIP in ISO" is read through
  a range reader on the ISO file with no copy; "ADF in ZIP in ISO" = range reader -> ZIP
  reader -> inflate the ADF into memory. Limit nesting depth (3) and sizes (see 4.4).
- 7z solid blocks and RAR solid archives need decompression from the block start; cache what
  was decoded (metadata files) instead of decoding twice.
- CRC-32 from ZIP/7z headers can identify known dumps (TOSEC DATs list CRC-32/MD5/SHA-1)
  without decompression.

### 4.2 Launch time: what to hand to Amiberry

| Source | Action |
|---|---|
| Loose ADF/ADZ/DMS/IPF/HDF on the stick | pass the path directly |
| WHDLoad `.lha/.lzh/.lzx` on the stick | `--autoload <file>` directly (keeps the SHA-1 match with `whdload_db.json`) |
| CD image (`.iso` with `.TM`, `.cue`, `.chd`) | pass directly as CD image |
| ZIP/7z/LHA with one disk image | pass directly (Amiberry picks the first disk image, `amiberry:zfile_archive.cpp`) or extract; both work |
| ZIP/7z with a multi-disk set | extract to cache and pass each disk explicitly (`-0`..`-3`, `-diskswapper=`); Amiberry can also fill the swapper from an archive (`-diskswapper=x.zip`, `amiberry:main.cpp`), but the order is then Amiberry's |
| WHDLoad `.lha` inside ZIP/7z/ISO | extract the `.lha` file unchanged to cache, then `--autoload` |
| Anything inside an ISO container, RAR, nesting > 1 | extract to cache |

### 4.3 Where to, cleanup, read-only media

- Default cache: on the device (`$XDG_CACHE_HOME/amiga-rocket-launcher/extract/` on Linux,
  `%LOCALAPPDATA%\...\cache` on Windows, `~/Library/Caches/...` on macOS), one folder per
  source content hash. Reasons: device storage is faster than a USB 2 stick, writes do not
  wear the stick, works with read-only media and ISOs.
- Fallback: `/.arl/cache/` on the stick if the device has no writable space (appliance);
  last fallback: temp dir (RAM) for one run.
- Cleanup: size-limited LRU (e.g. 2 GB), run at launcher start and after a game exits, never
  while Amiberry runs. Extracted files that Amiberry modified (game wrote to the disk: high
  scores, saves) must not be deleted silently: either start floppies write-protected so writes
  go to Amiberry's save images, or move the changed image to the stick's save folder for that
  game after exit.
- Read-only detection: mount flags (`statvfs` `ST_RDONLY`; Windows `FILE_READ_ONLY_VOLUME`)
  plus a test write of the marker file. ISOs and archives are always treated as read-only;
  the launcher never rewrites user archives.
- Safety: reject absolute paths and `..` in member names (zip slip), cap per-entry and total
  extracted size (floppy images are < 2 MB, WHDLoad archives rarely > 200 MB), cap entry count.

## 5. USB sticks

### 5.1 Linux

- **Detection** (any of):
  - udev netlink events (`SUBSYSTEM=block`, `DEVTYPE=partition`, properties `ID_FS_UUID`,
    `ID_FS_TYPE`, `ID_FS_LABEL`, `ID_BUS=usb`). Rust `udev` (libudev binding), Go
    `jochenvg/go-udev` (cgo, Apache-2.0) or `pilebones/go-udev` (pure, **GPL-3.0**); Node:
    no maintained pure library, spawn `udevadm monitor --udev --subsystem-match=block --property`.
  - UDisks2 over D-Bus (`org.freedesktop.UDisks2`, ObjectManager `InterfacesAdded/Removed`,
    `Filesystem.Mount()`, `MountPoints`): Node `dbus-next` (MIT, last release 2022), Rust
    `zbus` (pure), Go `godbus/dbus` (pure). Present on desktop images only.
  - Mount table: `/proc/self/mountinfo`; `poll()` on it reports mount changes (proc(5)).
    Re-reading it every 1–2 s is cheap and works everywhere, including appliances.
- **Mount point**: desktop Raspberry Pi OS auto-mounts FAT/NTFS/HFS+ at `/media/<user>/<label>`;
  "Raspberry Pi OS Lite does not implement automounting"; exFAT may need `exfat-fuse`, NTFS
  is read-only without `ntfs-3g` per the docs
  (https://www.raspberrypi.com/documentation/computers/configuration.html#external-storage).
  Current kernels also have in-kernel exFAT (since 5.7) and `ntfs3` (since 5.15).
  On Lite/kiosk images the launcher must mount itself: install `udisks2` and call
  `udisksctl mount -b /dev/sdX1` (unprivileged access depends on polkit rules, not verified
  for an auto-login console), or ship a udev rule that runs `systemd-mount --no-block
  /dev/%k /media/arl/<uuid>`. Suggested vfat options: `uid=<user>,gid=<user>,utf8,flush,noatime`.
- Stable device paths: `/dev/disk/by-uuid/<UUID>`, `/dev/disk/by-label/<LABEL>`;
  `lsblk -J -o NAME,UUID,LABEL,FSTYPE,MOUNTPOINTS,RM,HOTPLUG,TRAN` gives everything in one call.
- **THEA1200**: confirmed that games are copied to a USB stick and opened from the carousel,
  and that the stick can be opened in Workbench; OS, mounting and file-system rules are not
  public (https://www.generationamiga.com/2026/07/10/thea1200-features-revealed-workbench-3-1-usb-loading-and-rtg-support/).
  Sibling products require FAT32 with MBR (THEA500 firmware updates:
  https://retrogames.biz/support/thea500-mini/upgrade/; THE400 Mini: first partition only,
  max 32 GB, FAT32: https://retrogames.biz/support/the400-mini/faq/using-usb-sticks/).
  A third-party seller states a 256-games-per-folder limit for A500 Mini/THEA1200 (not
  verified). Whether third-party software can run on THEA1200 at all: not verified.

### 5.2 Windows

- Detection: `WM_DEVICECHANGE` with `DBT_DEVICEARRIVAL` / `DBT_DEVICEREMOVECOMPLETE` and
  `DEV_BROADCAST_VOLUME.dbcv_unitmask` (bit per drive letter). Volume events are broadcast to
  top-level windows; message-only windows (`HWND_MESSAGE`) get no broadcasts, so use a hidden
  top-level window, `RegisterDeviceNotification` with `GUID_DEVINTERFACE_VOLUME`, or
  `CM_Register_Notification` (Windows 8+, callback, no window).
  (https://learn.microsoft.com/en-us/windows/win32/devio/wm-devicechange,
  https://learn.microsoft.com/en-us/windows/win32/winmsg/window-features#message-only-windows)
- Simple fallback: poll `GetLogicalDrives()` every 1–2 s. `GetDriveTypeW` returns
  `DRIVE_REMOVABLE` for most sticks, but USB disks and some sticks report `DRIVE_FIXED`: do not
  filter strictly.
- Identity: `GetVolumeInformationW` -> 32-bit volume serial, label, file-system name. Volume
  GUID paths (`\\?\Volume{...}`) are per machine, not portable.
- Eject: `FSCTL_LOCK_VOLUME`, `FSCTL_DISMOUNT_VOLUME`, `IOCTL_STORAGE_EJECT_MEDIA`, or
  `CM_Request_Device_EjectW` on the device. Since Windows 10 1809 the default removal
  policy is "quick removal" (no write cache) (not re-verified here).
- Node has no drive enumeration: use an FFI (`koffi`, prebuilt native) for the Win32 calls or
  spawn PowerShell (slow). Rust: `windows` crate. Go: `golang.org/x/sys/windows`.

### 5.3 macOS

- Volumes mount at `/Volumes/<label>` (a second stick with the same label gets a suffix, e.g.
  `NAME 1`).
- Detection: DiskArbitration (`DARegisterDiskAppearedCallback`, `...DisappearedCallback`,
  `...DescriptionChangedCallback` with `kDADiskDescriptionVolumePathKey`) or
  `NSWorkspace.didMountNotification`; simplest portable approach: poll `/Volumes` + `statfs`
  every 1–2 s. Identity: `diskutil info -plist <mount>` (`VolumeUUID`; for FAT it is derived
  from the serial, not verified). Eject: `diskutil eject` or `DADiskUnmount` + `DADiskEject`.
- Since 10.15 the user is asked once before an app may read removable volumes (privacy prompt).
- macOS writes `._*` AppleDouble files, `.Spotlight-V100`, `.fseventsd`, `.Trashes` on FAT sticks;
  Windows writes `System Volume Information`; Linux `.Trash-<uid>`. The scanner ignores these.

### 5.4 Stick identity

| Source | Portable | Problem |
|---|---|---|
| FS serial (FAT/exFAT 32-bit `XXXX-XXXX`, NTFS 64-bit) | yes | Equal on sticks cloned with `dd`/imagers; changes on reformat |
| Label | yes | not unique |
| Marker file written by the launcher (random UUID) | yes | needs a writable stick; is copied when the user copies the whole stick |
| Volume GUID (Windows), `/dev/sdX` (Linux), disk id (macOS) | no | per machine / per plug-in |

Use: marker file `/.arl/stick.json` with `{ "id": <UUIDv4>, "created": ..., "fsSerial": ... }`.
On mount: marker present -> id; else, if writable, create it; if read-only, derived id =
hash(fsSerial, label, capacity). If two mounted volumes show the same marker id (cloned stick),
keep the id for the one whose `fsSerial` matches the stored one and give the other a new id.
Each partition is its own volume with its own marker. Store all paths relative to the volume
root: mount points differ per OS and per plug-in.

### 5.5 File systems

| | FAT32 | exFAT | NTFS | ext4 |
|---|---|---|---|---|
| Max file size | 4 GiB − 1 (DVD ISOs do not fit) | no practical limit | no practical limit | no practical limit |
| Names | LFN up to 255 UTF-16; forbidden `" * / : < > ? \|` and 0x00–0x1F; Windows strips trailing dots/spaces | same forbidden set | same on Windows | anything but `/` and NUL |
| Case | insensitive, preserving | insensitive, preserving | insensitive (normally) | sensitive |
| mtime | **2 s resolution, local time, no zone**, 1980–2107 | 10 ms, with UTC offset | 100 ns, UTC | ns, UTC |
| Linux | r/w | r/w (kernel ≥ 5.7 or FUSE) | r/w (`ntfs3`/`ntfs-3g`) | r/w |
| Windows | r/w | r/w | r/w | no |
| macOS | r/w | r/w | read-only | no |
| Retro Games devices | documented (FAT32 + MBR) | not verified | not verified | no |

Consequences: compare names case-insensitively (casefolded key in the DB); detect case-only
collisions when extracting; treat FAT mtimes as equal within 2 s; the same stick read on
Windows (local time) and on a UTC Linux device shows mtimes shifted by whole hours, so a
size-equal file whose mtime moved by a multiple of 15 min (max 14 h) is re-checked with a
cheap hash instead of being treated as new. Recommend FAT32 for compatibility and exFAT for
sticks with files over 4 GiB.

### 5.6 Safe writing and ejecting

- Write small files as: temp file -> `fsync` -> rename -> `fsync` of the directory (Linux);
  Windows `FlushFileBuffers` + `MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)`;
  macOS `fcntl(F_FULLFSYNC)` (plain `fsync` does not flush the device cache).
- FAT has no journal: a stick pulled during a write can lose the file or need a repair. Keep
  writes rare and batched (after scans, after metadata fetch), never during gameplay.
- Offer "Eject stick": close DB handles, flush, unmount (`udisksctl unmount` +
  `udisksctl power-off`, Windows eject IOCTLs, `diskutil eject`).

### 5.7 Scanning speed and rescans

Estimates (not measured): a USB 2 stick reads 20–35 MB/s sequentially and much less for small
random reads. Listing 5 000 files with metadata takes seconds; sniffing headers of 5 000 files
(1–2 small reads each) takes ~5–25 s; hashing 5 000 WHDLoad archives of ~0.5 MB (2.5 GB) takes
~1.5–2 min. So:

1. Pass 1 (fast, blocking UI only briefly): walk directories, collect name, size, mtime; show
   entries immediately from DB rows that are unchanged.
2. Pass 2 (background): sniff headers of new/changed files, read archive directories, group
   disks.
3. Pass 3 (background, lowest priority): hashes (SHA-1 for WHDLoad/`whdload_db.json`, CRC-32
   from archive headers, full hash for ADFs only when needed for identification).

- One I/O worker per stick; parallel random reads on flash rarely help (not measured).
- On Windows, `FindNextFileW` already returns size and mtime (Rust `DirEntry::metadata`, Go
  `DirEntry.Info` use it); Node needs an extra `fs.stat` per file.
- Do not rely on directory mtimes to skip folders on FAT (behaviour differs per OS, not verified).
- Fingerprint per file = (relative path, size, mtime) with the FAT tolerances above. An ADF
  that a game wrote to (high scores, saves) keeps its size but gets a new mtime and hash: keep
  its identity by path and do not re-identify it as a new game.
- Watching: inotify (Linux, per directory, works on vfat for changes made on this device),
  `ReadDirectoryChangesW` (Windows), FSEvents (macOS). Libraries: `chokidar` 6 or
  `fs.watch(..., {recursive: true})` (Node), `notify` 9 (Rust, CC0), `fsnotify` (Go, no
  recursive mode). Watching only sees changes made while mounted here; changes made on a PC
  are found by the fingerprint check at mount. Recommendation: rescan on mount and on user
  request; optional watching while the launcher runs.

## 6. Local database

| Language | Option | Notes |
|---|---|---|
| TS | `node:sqlite` (built in) | Stability 1.2 "release candidate" since v25.7.0; no flag since v22.13/23.4; Node 26 is the current LTS (https://nodejs.org/api/sqlite.html). No native addon to build for ARM. |
| TS | `better-sqlite3` 13.2.0, MIT | native addon (prebuilt for common targets), fastest, mature |
| TS | `sql.js` 1.17.0, MIT | WASM, DB lives in memory and must be exported as a whole; bad for large DBs |
| Rust | `rusqlite` 0.44.0, MIT | `bundled` feature compiles SQLite (C compiler needed when cross-compiling) |
| Rust | `redb` 5.0.1 | pure-Rust key/value store, if SQL is not needed |
| Go | `modernc.org/sqlite` | pure Go (transpiled SQLite), easy cross-compile, slower than cgo |
| Go | `github.com/ncruces/go-sqlite3` | MIT, pure Go (wasm2go), active |
| Go | `github.com/mattn/go-sqlite3` | cgo, most used |

Placement options:

| | DB on device | DB on stick (one per stick) |
|---|---|---|
| Speed | fast (SD/SSD) | slow, writes wear the stick |
| Robustness | safe | risk when pulled during write; impossible on read-only media |
| Multi-stick view | one DB holds all sticks (keyed by stick id) | must open and merge several DBs |
| Moving the stick to another device | data must be rebuilt there | travels with the stick |
| Appliance without writable storage | not possible | works |

SQLite on a stick, if used: `journal_mode=DELETE` (or `TRUNCATE`) and `synchronous=FULL`
rather than WAL (WAL adds `-wal`/`-shm` files and needs shared memory; behaviour after a pull
is not verified), write in few large transactions.

## 7. Recommendations

### 7.1 Library set per language

| Need | TypeScript (Node) | Rust | Go |
|---|---|---|---|
| ZIP | `yauzl` (RA) + `fflate` (in-memory nested) | `zip` | `archive/zip` |
| 7z | `7z-wasm` (NODEFS) | `sevenz-rust2` | `bodgit/sevenzip` |
| LHA | own lh0/5/6/7 decoder, or `lhats` after testing with Amiga archives | `delharc` | own decoder (evaluate `winebarrel/golzh`) |
| ISO 9660 + Joliet + RR | own range-based reader (`7z-wasm` as fallback) | `hadris-iso` | own reader (or `go-diskfs` after a Joliet test) |
| DMS | own port of xDMS (public domain) | `xdms` or `unarc-rs` (test first), else own port | own port of xDMS |
| gzip / xz / tar | `node:zlib` / `xz-decompress` / `tar-stream` | `flate2` / `lzma-rust2` / `tar` | stdlib / `ulikunitz/xz` / stdlib |
| RAR (low priority) | `7z-wasm` | `unrar` (native, optional) | `nwaples/rardecode/v2` |
| SQLite | `node:sqlite` | `rusqlite` (bundled) | `modernc.org/sqlite` |
| File watching | `chokidar` | `notify` | `fsnotify` |
| Stick detection | mountinfo poll + `udisksctl`/`udevadm` (Linux), `koffi` + Win32 (Windows), `/Volumes` poll (macOS) | mountinfo poll + `zbus`/`udev` (Linux), `windows` crate, DiskArbitration FFI or poll (macOS) | mountinfo poll + `godbus/dbus` (Linux), `x/sys/windows`, `/Volumes` poll (macOS) |

Go and TS need three own readers (DMS, LHA, ISO), Rust needs at most a DMS fallback. All three
readers are small, well documented, and have permissive or public-domain references. Every
reader works on a `ReadAt(offset, length)` source so containers can be nested without temp files.

### 7.2 Detection order for a file system entry

1. Skip: hidden OS folders (`System Volume Information`, `.Trashes`, `.Spotlight-V100`,
   `.fseventsd`, `.Trash-*`), `._*` files, the launcher's own `/.arl/`.
2. Directory containing a `*.slave` with `WHDLOADS` id -> WHDLoad game (folder). Otherwise
   recurse (directories are also browse categories).
3. File: read the first 64 bytes (and 0x8000–0x8800 / 0x9300–0x9400 when needed) and decide by
   magic, extension only as tie-breaker:
   `PK` (ZIP; RP9 if `rp9-manifest.xml`) -> `7z` -> `Rar!` -> LHA `-lh?-` -> `LZX` ->
   `1F 8B` (look at inner data: ADF -> ADZ) -> `xz` -> `ustar` -> `DMS!` -> `CAPS` ->
   `UAE-1ADF`/`UAE--ADF` -> SCP/FDI -> `MComprHD` -> `CD001` (ISO, raw BIN offsets) -> `.cue`
   text -> `RDSK`/DOS-at-0 with hard-disk size (HDF) -> ADF by size -> hunk executable
   `00 00 03 F3` -> `.info` `E3 10` -> pictures (PNG, JPEG, GIF, IFF ILBM) -> text.
4. Containers (ZIP/7z/LHA/LZX/RAR/tar/ISO): list entries and apply steps 2–3 inside, depth
   limit 3. LHA/LZX with a slave = WHDLoad game (do not look further). ISO with `CD32.TM` or
   `CDTV.TM` = CD game; otherwise container.
5. Classify the result: WHDLoad > CD game > HDF > floppy set (grouping, section 2.2) > other
   (programs, documents, pictures).

### 7.3 Grouping

Use the algorithm in 2.2: strong markers (TOSEC `(Disk x of y)`, "Disk n", "Side A") always
group; weak markers (`-1`, `_a`, glued digits) group only with a gap-free sibling sequence;
dump flags stay part of the base name so different dumps never mix; save disks are attached
but not numbered; `.m3u` playlists override; archives follow the spec's "same prefix as the
archive name" rule. Persist results and user corrections.

### 7.4 Stick identity and DB placement

- Identity: marker file `/.arl/stick.json` with a random UUID; fallback for read-only sticks:
  hash of FS serial + label + capacity; clone detection by FS serial. All paths relative to the
  volume root, compared casefolded.
- DB: one SQLite DB **on the device** for all sticks, keyed by stick id. It is a rebuildable
  cache. The durable data (fetched metadata, covers, groupings, user fixes, game saves) is
  written as sidecar files on the stick under `/.arl/` and next to the games (format owned by
  the metadata research). A new device or lost DB rebuilds from those files.
- If the device has no writable storage (possible on appliances such as THEA1200, not
  verified), keep the same DB schema in `/.arl/library.sqlite` on the stick with
  `journal_mode=DELETE`, `synchronous=FULL`.
- Extraction cache on the device, LRU-limited; on the stick only as fallback.
- Linux appliances (Pi OS Lite, kiosk): the launcher must mount sticks itself (udisks2 or a
  udev/systemd-mount rule) and detect them by polling `/proc/self/mountinfo`.
