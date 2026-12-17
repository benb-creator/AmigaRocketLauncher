# Stick catalog and stick files, version 2.1

What ARL writes onto a stick prepared for the THEA1200 ("Prepare stick for THEA1200"), for the front end that runs there as an Amiga program (`thea1200-frontend.md`). Everything is made to be read by a 68020 program in C without a parser and without decoding: fixed-size big-endian records, strings by offset, pictures as raw 16-bit pixels, lists already sorted.

Status: `arl-store` writes 2.1 and reads every 2.x (task R01 of `thea1200-frontend.md` 7; 2.1 for "one stick for both"); "Prepare stick for THEA1200" writes it with launch records, pictures and descriptions (R05). No reader of 1.0 was ever released, so 2.0 replaced it.

Writer: `StickCatalog::write` (`crates/arl-store/src/catalog.rs`), called by `StickPrep` (`crates/arl-core/src/stick_prep.rs`). Reference reader: `StickCatalog::read` in the same file. The C reader is `amiga/src/logic/catalog.c`; both are tested with the same sample (section 9).

## 1. Changes

### From 2.0 to 2.1 (one stick for both, 2026-12-17)

The stick holds each game once, in the format of the THEA1200 Carousel (the device's own menu): a WHDLoad game is its `.lha` archive, not a drawer unpacked from it (`docs/decisions.md`, `thea1200-frontend.md` 4). ARL's front end starts it from that archive.

| 2.0 | 2.1 | Why |
|---|---|---|
| Method 1 only: WHDLoad from a drawer on the stick | Method 2: WHDLoad from an LhA archive on the stick, unpacked to `RAM:` at Play (section 5) | No second copy of a game for the Carousel |
| Launch record of 36 bytes | 48 bytes: `archive`, `unpacked size` and `saves` added at the end | Method 2 |
| Floppy games only for the Carousel | Method 3: ARL's generic slave in `ARL/` reads the Carousel's `.adf` or `.m3u` where it is, its folder in the `archive` field | No second copy of a game |
| Games that cannot start are listed, with a reason and the tree "Can't start on THEA1200" | Not written: every game in the catalog has at least one launch record; the PC lists the others with their reasons | User, 2026-12-17: "Please don't add games to the launcher that cannot run." |

A 2.0 reader reads a 2.1 catalog: it steps over the longer records and skips launch records of method 2 (section 3), so a game started from its archive shows as one that cannot start ("needs a newer ARL on the stick").

### From 1.0 to 2.0

| 1.0 | 2.0 | Why |
|---|---|---|
| Covers as ILBM, 256 colours, one file per game | Raw RGB565 pictures in two pack files: tiles 144×180 and detail covers 224×280 | No decoding on the 68020; one open file instead of thousands of name lookups |
| Category tiles drawn by the reader | Category tiles and their "All" tiles are pictures in the tile pack | Mosaic, name and count are drawn once, on the PC |
| `tree` code per category, children found by scanning | `trees.dat`; children and game lists as ranges | The reader only indexes; tabs and their order come from the PC side |
| `path` + `format` + `arguments` per game | `launch.dat`: one or more launch records per game, or a reason why it cannot start | Every game starts through WHDLoad, some in two ways (`thea1200-frontend.md` 3) |
| No description | `texts.dat` and a credit line | Details page |
| Sort title | `section` letter; lists are stored sorted | The reader never sorts |
| – | `publisher`, ambient colour, recent rank | Fact line, glow, "Recently played" |
| – | `ARL/ui/` (fonts, icons, shapes), `ARL/state/state.dat` | Sections 7 and 8 |

## 2. Files

`ARL/catalog/` on the stick:

| File | Content | Read |
|---|---|---|
| `catalog.hdr` | Header, 64 bytes in 2.0 | whole |
| `games.dat` | Game records | whole |
| `launch.dat` | Launch records | whole |
| `trees.dat` | Tree records: the tabs and the Browse by list | whole |
| `cats.dat` | Category records | whole |
| `catgames.dat` | Game lists: game indexes, 4 bytes each | whole |
| `strings.dat` | Short strings | whole |
| `texts.dat` | Descriptions | by offset |
| `tiles.dat` | Tile pictures | by slot |
| `covers.dat` | Detail covers | by slot |
| `tiles.idx`, `covers.idx` | What each slot shows, for ARL on the PC only (7) | not read |
| `failed.txt` | Launch records that did not start on the THEA1200, for ARL on the PC only: per line game id, place (the archive for method 2, else the drawer) and slave, separated by tabs (`thea1200-frontend.md` A, R07) | not read |

A catalog without `catalog.hdr` does not exist. The writer removes the header first and writes it last. The small files are written to `<name>.arl-tmp` and renamed. The two picture packs are changed in place while the header is absent: a slot is written only when its picture changed, and freed slots are used again, so a second preparation writes little. A reader that finds no header shows no catalog.

## 3. Rules

- All integers are unsigned and big-endian; offsets and counts are 4 bytes; indexes into `cats.dat` and `trees.dat` are 2 bytes with `0xFFFF` for none; other indexes and slots are 4 bytes with `0xFFFFFFFF` for none.
- Ranges (a first index and a count): an empty range is written as first 0, count 0; a reader ignores the first index of an empty range.
- Strings: ISO-8859-1, printable codes only (32–126, 160–255), ended by a 0 byte, addressed by their byte offset in `strings.dat`. Offset 0 is the empty string. `strings.dat` ends with a 0 byte. The writer stores each string once. Letters outside ISO-8859-1 lose their accents (`Ł` → `L`, `Œ` → `OE`), typographic quotes and dashes become `'` `"` `-`, `…` becomes `...`, `™` `TM`, other spaces a space, other characters `?`.
- `texts.dat`: descriptions one after the other, in the same codes plus 10 (line feed) between paragraphs, each followed by a 0 byte that its length does not count.
- Paths are relative to the stick root with `/`, in the case they have on the stick. No part of a path has a character that FAT or exFAT refuses, or ends in a dot or a space.
- Names of trees and categories, reasons and credits are in the language ARL had when it prepared the stick.
- Games are in `games.dat` in the order of their sort titles. Every game list in `catgames.dat` is in ascending game index, so it is sorted by title too.
- Categories of one parent are stored one after the other, in the order to show them; parents come before their children. A game is listed in the deepest category of each tree that applies to it.
- No file is 2 GiB or larger: AmigaOS 3.1 seeks with 32 bits, signed. That allows 17,000 detail covers; the writer stops at 16,000 games and says so in the plan.
- Versions: a reader accepts a catalog with its major version and any minor version. A minor version only adds fields at the end of records, adds files, or adds codes. Readers step through records by the record sizes in the header, never by the sizes they know, and read only the first 64 bytes of the header.
- Unknown codes: a game with an unknown `kind` is skipped; a tree with an unknown `kind` too; a launch record with an unknown `method` is skipped, and a game left without one cannot start ("needs a newer ARL on the stick"). A 2.0 reader does not know method 2. An unknown `media`, `chipset` or `model` shows no chip; the writer writes 255 there when ARL does not know the value. An unknown "made from" starts like the others; an unknown "returns" counts as not tested.
- A reader checks every size, offset, index, range and slot against the header and the file sizes before it uses it (`thea1200-frontend.md` 5.6). A bad reference counts as none; a bad header or a file shorter than the header says is a damaged catalog.

## 4. `catalog.hdr`

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | magic `ARLC` |
| 4 | 2 | major version = 2 |
| 6 | 2 | minor version = 1 (0 in 2.0) |
| 8 | 4 | created, seconds since 1978-01-01 (the Amiga's epoch) |
| 12 | 4 | number of games |
| 16 | 4 | number of launch records |
| 20 | 4 | number of trees |
| 24 | 4 | number of categories |
| 28 | 4 | number of entries in `catgames.dat` |
| 32 | 4 | size of `strings.dat` |
| 36 | 4 | size of `texts.dat` |
| 40 | 4 | number of slots in `tiles.dat` |
| 44 | 4 | number of slots in `covers.dat` |
| 48 | 2 | size of a game record = 64 |
| 50 | 2 | size of a launch record = 48 (36 in 2.0) |
| 52 | 2 | size of a tree record = 24 |
| 54 | 2 | size of a category record = 36 |
| 56 | 2 | tile width = 144 |
| 58 | 2 | tile height = 180 |
| 60 | 2 | cover width = 224 |
| 62 | 2 | cover height = 280 |

## 5. Games and how they start

### `games.dat`

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | id: ARL's game id, stable while ARL's database lives |
| 4 | 4 | title (string) |
| 8 | 4 | publisher (string), empty when unknown |
| 12 | 4 | reason (string): one sentence why the game cannot start on the THEA1200; empty when it can. Always empty in 2.1 |
| 16 | 4 | index of its first launch record (a range with `launches`) |
| 20 | 4 | description: offset in `texts.dat` |
| 24 | 4 | credit (string): the line under the description, e.g. "From Wikipedia, CC BY-SA 4.0" |
| 28 | 4 | tile slot |
| 32 | 4 | cover slot |
| 36 | 2 | description length in bytes, 0 for none |
| 38 | 2 | year, 0 when unknown |
| 40 | 2 | primary genre: index into `cats.dat` of its deepest genre category |
| 42 | 2 | ambient colour, RGB565: tints the glow of the focused tile |
| 44 | 2 | flags: bit 0 NTSC, bit 1 favourite, bit 2 CD32 pad, bit 3 mouse |
| 46 | 2 | recent rank: 1 for the game played last in ARL's database, 2 for the one before; 0 never played |
| 48 | 1 | launches: number of launch records, 0 when the game cannot start (never in 2.1) |
| 49 | 1 | kind: 0 game, 1 application, 2 demo, 3 disk magazine |
| 50 | 1 | media, what the user's copy is: 0 floppy disks, 1 CD, 2 WHDLoad install, 3 hard file |
| 51 | 1 | number of game disks (floppies), 1 for a CD, else 0 |
| 52 | 1 | chipset: 0 OCS, 1 ECS, 2 AGA |
| 53 | 1 | model: 0 A500, 1 A500+, 2 A600, 3 A1200, 4 A4000, 5 CD32, 6 CDTV |
| 54 | 1 | players, 0 when unknown; 2 for two at once or in turns, 3 for three or more |
| 55 | 1 | section: the index letter, `A` to `Z`, or `#` for anything else |
| 56 | 8 | reserved, 0 |

A 2.1 writer leaves out every game without a launch record: the catalog holds only games ARL can start on the THEA1200 (`decisions.md`). The Prepare-stick summary on the PC lists the others with their reasons. A 2.0 catalog may still have such games: a reader shows them as "Can't start on THEA1200" with their reason, or leaves them out.

### `launch.dat`

The launch records of a game follow one another, the preferred one first. The front end tries them in this order (`thea1200-frontend.md` 3.3).

| Offset | Size | Field |
|---|---|---|
| 0 | 1 | method: 1 WHDLoad from a drawer on the stick, 2 WHDLoad from an LhA archive on the stick (2.1), 3 ARL's generic slave from its drawer with the game's disk images where they are on the stick (2.1). Other values are free for later methods |
| 1 | 1 | made from: 0 a WHDLoad install as the user has it, 1 a WHDLoad install filled with data from the user's disk images, 2 ARL's generic slave with the disk images as `Disk.1`, `Disk.2`, … |
| 2 | 1 | number of disk images in the drawer, 0 for "made from" 0 |
| 3 | 1 | returns: whether the quit key brings the user back to ARL. 0 not tested, 1 returns, 2 does not return (the game takes over the keyboard) |
| 4 | 4 | drawer (string): method 1, path of the WHDLoad drawer from the stick root; method 2, path of the drawer inside the archive from the archive's root (`Agony`), empty when the slave is at the archive's root |
| 8 | 4 | slave (string): file name of the slave in the drawer |
| 12 | 4 | options (string): all WHDLoad options after the slave name, e.g. `Preload NoWriteInfo SplashDelay=0 Custom1=1` |
| 16 | 4 | quit key (string): the slave's own key (`ws_keyexit`) by name, e.g. `F10`. The front end shows and passes one key for every game instead (`thea1200-frontend.md` A, quit key), so this is for ARL on the PC only |
| 20 | 4 | disk key (string): the key that puts in the next disk, as shown; empty when there is none |
| 24 | 4 | Kickstart (string): the file the slave needs in `DEVS:Kickstarts/`, e.g. `kick34005.A500`; empty for none |
| 28 | 4 | size of that Kickstart file in bytes, 0 when not known |
| 32 | 4 | memory the slave asks for: `ws_BaseMemSize` plus `ws_ExpMem` (an optional one counts 0), in bytes; 0 when not known |
| 36 | 4 | archive (string, 2.1): method 2, path of the `.lha` file from the stick root, e.g. `Games/A/Agony.lha`; method 3, the folder of the game's disk images from the stick root, e.g. `Games/D`; empty for method 1 |
| 40 | 4 | unpacked size (2.1): method 2, the bytes of all files in the archive; 0 for method 1 |
| 44 | 4 | saves (string, 2.1): method 2, the folder for the game's saves, from the stick root: `ARL/saves`; empty for method 1, where the game writes into its drawer |

Method 1: the front end runs `WHDLoad "<slave>" <options> QuitKey=89` with the drawer as current directory: every game ends with F10 (user, 2026-12-17), and a `QuitKey` in the options is left out. It adds no other option, so what a start does can change without a new front end.

Method 2: the archive is the file the THEA1200 Carousel loads; ARL keeps no second copy of the game.

Method 3, ARL's generic slave ("made from" 2; `thea1200-frontend.md` A, B12 and R09): the game's disk images are the Carousel's, read where they are, so they are on the stick once. The drawer is `ARL` with `ARLDisk13.slave` or `ARLDisk31.slave`; the options are `NoWriteInfo SplashDelay=0 Custom="<file>"`, where the file is the game's `.adf`, or its `.m3u` whose lines name the disks (relative to it), in the folder of field 36. The front end runs `WHDLoad "<slave>" <options> QuitKey=89 Data="<stick><folder>"` with the drawer as current directory: checks as for method 1, and the folder must exist. No `Preload`, as the folder holds other games too. With several disks the disk key is `F9`.

1. Checks as for method 1 (`thea1200-frontend.md` 3.3), with the archive in place of the drawer, and: the free memory holds `unpacked size` and `memory` together; else "Did not start: not enough memory" and the next record.
2. Unpack the whole archive into an empty folder in `RAM:` (the front end chooses its name and empties it first).
3. Run `WHDLoad "<slave>" <options> QuitKey=89 SavePath=<stick><saves>/` with `<RAM folder>/<drawer>` as current directory, where `<stick>` is the stick's root as the front end finds it (the parent of its own folder). `SavePath` is added by the front end, as only it knows the stick's name; `QuitKey` as for method 1. WHDLoad's `SavePath/K` redirects every write of the game into a folder of its own below that path and reads from there first next time ([WHDLoad options](http://www.whdload.de/docs/en/opt.html)), so saves outlive the copy in `RAM:`.
4. When WHDLoad returns, delete the folder in `RAM:`.

Not verified: how much `RAM:` takes beyond the unpacked size, and how long unpacking takes on a 68020. WHDLoad can also read a game's data straight from an `.lha` given as `Data/K` through its plugin `WHDLoad.VFS` (WHDLoadArchiveFS, same page); the slave itself still has to be a file.

Made from 1 (R08): whdload.de's install of a floppy game filled with the user's disk images (`thea1200-route-b.md` §1.2), written by ARL as an `.lha` of method 2 whose drawer is the install's name: the slave, its readme and icons, and the data as `Disk.1` … (`disks` is their number) or as the files of the disks (`disks` 0), in the data folder its install script names. The Carousel loads the same `.lha`.

**Games that do not return** (`decisions.md`, the one exception to "no reset"): such a game stays startable. ARL on the PC fills "returns" from its check in Amiberry (the game started, then the quit key gave return code 0: returns) or from known data. For a record with "returns" = 2 the front end shows, on the details page in place of the key line, and on the launch screen for 2 s instead of 500 ms:

> To leave this game, hold HOME on the side of the THEA1200 for 2 s, then restart Workbench.

(Holding the case's HOME button for 2 s ends the Workbench session; its menu restarts Workbench, and the hook starts ARL again: RGL, "Using Workbench on THEA1200".)

"Not tested" shows nothing, like "returns".

## 6. Trees and categories

### `trees.dat`

One record per tree, in the order of the tabs.

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | name (string), as the location line shows it: "Recently played" |
| 4 | 4 | tab label (string), as the tab shows it: "Recent"; empty for a tree without a tab, which is listed under Browse by |
| 8 | 1 | kind: 0 categories, 1 a game list, 2 recently played, 3 favourites, 4 Browse by (the last tab: it opens the list of all trees; no categories, no list) |
| 9 | 1 | reserved, 0 |
| 10 | 2 | index of its first top category (kind 0) |
| 12 | 2 | number of top categories (kind 0) |
| 14 | 2 | reserved, 0 |
| 16 | 4 | index of its first entry in `catgames.dat` (kind 1) |
| 20 | 4 | number of entries (kind 1) |

Kinds 2 and 3 have no stored list: the front end makes them from the flags and recent ranks of the games and from its state file (section 8). The Browse by list of the front end shows every tree but the one of kind 4, in the order of `trees.dat`.

| Tree | Kind | Tab | Written by ARL |
|---|---|---|---|
| Recently played | 2 | "Recent" | – |
| Favourites | 3 | "Favourites" | – |
| Genres | 0 | "Genres" | ARL's genre tree, each level a category ("Shooter" → "Run and gun"); "Genre not known" last |
| Folders | 0 | "Folders" | The folders of the prepared stick ("Games" → "A") |
| All games | 1 | "All" | Every game of kind 0 |
| Browse by | 4 | "Browse by" | – (the front end draws `chevron-down` after the word) |
| Years | 0 | no | Decades, below them the years |
| Publishers | 0 | no | One per publisher, flat |
| Players | 0 | no | 1 player, 2 players, 3 and more |
| Amiga model | 0 | no | A500 (OCS/ECS), A1200 (AGA), CD32, CDTV |
| Apps and demos | 0 | no | Applications, Demos, Disk magazines |
| Can't start on THEA1200 | 1 | no | Not written from 2.1. In 2.0: every game with `launches` = 0; left out when there was none |

Which trees have a tab, their order and their words are those of the Rust UI's tabs when the stick is prepared (user, 2026-12-16: Recent · Favourites · Genres · Folders · All · Browse by ▾); the writer takes them from the list the Rust UI uses for its own tabs. A tree without games is left out, except the six with a tab.

### `cats.dat`

| Offset | Size | Field |
|---|---|---|
| 0 | 2 | parent index, `0xFFFF` for a top category |
| 2 | 2 | tree index |
| 4 | 4 | name (string) |
| 8 | 2 | index of its first child (a range with the next field) |
| 10 | 2 | number of children |
| 12 | 4 | its own games: index of the first entry in `catgames.dat` |
| 16 | 4 | number of its own games |
| 20 | 4 | all games in it and below: index of the first entry in `catgames.dat` |
| 24 | 4 | number of all games in it and below |
| 28 | 4 | tile slot of the category tile |
| 32 | 4 | tile slot of its "All" tile; none for a category without children |

A node shows, in this order: its "All" tile (if it has children), its children, its own games. For a category without children both game ranges are the same.

## 7. Pictures and UI data

### Picture packs

`tiles.dat` and `covers.dat` hold pictures of one size each, one after the other, without header. Slot `n` starts at byte `n × width × height × 2`.

| | `tiles.dat` | `covers.dat` |
|---|---|---|
| Size | 144×180 (51,840 bytes) | 224×280 (125,440 bytes) |
| Holds | Game tiles, category tiles, "All" tiles | The cover of the details page and the launch screen |
| 2,000 games | about 105 MB, and 5 MB per 100 categories | about 250 MB |

- Pixels: 16 bits, big-endian, red in bits 15–11, green in 10–5, blue in 4–0 (Picasso96's `RGBFB_R5G6B5`); rows from the top, no padding.
- The writer reduces to 16 bits with an ordered 4×4 dither; pixels where only `bg` shows get `bg` undithered, 0x1083, the value the front end fills the screen with.
- A game tile is ARL's grid thumbnail (a 4:5 cover fills it, another shape is centred on a blurred copy of itself; a game without cover gets ARL's generated cover). The corners (radius 4) are filled with `bg` (`#111218`): the front end shows pictures only on `bg`.
- A category tile is drawn as in `ux.md` 2.1: mosaic of four covers above, name and count below, with ARL's fonts. An "All" tile has the dot pattern, "All" and the count. Both have the corners of a game tile.
- A game without a cover gets ARL's generated cover (`docs/design/icons/README.md` 5), as in the Library.
- The ambient colour of a game is the one ARL computes for its thumbnail (`ux.md` 1.6).
- The first slots of `tiles.dat` hold the tiles a start reads first, in the order the front end's grid reads them (`grid_want`: the three rows shown, the next, the two above, the one after): the view of the session in `state.dat` around its focus (found in the new catalog by the names of its tree and categories and by game id), then the first five rows of Recently played (by recent rank), Favourites and All; each tile once. The front end reads tiles that follow one another in the pack in one read, so a start opens on one or a few reads. The writer moves tiles into and out of these slots as the views change, without drawing them again; the rest keep their slots.
- `tiles.idx` and `covers.idx` let ARL on the PC keep slots between preparations: `ARLP`, width and height (2 bytes each), then an 8-byte key per slot (what the picture shows, e.g. a hash of its source; 0 for a free slot). Slots of pictures no longer shown are freed in the index before any slot is overwritten. The front end does not read them.

### `ARL/ui/`: fonts, icons, shapes

Made by the writer from ARL's own fonts and icons, at the sizes a 1280×720 screen needs (units of `ux.md` × 2/3). One format for all, `ARLF`: a table of 256 pictures of coverage values, indexed by a byte.

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | magic `ARLF` |
| 4 | 2 | version = 1 |
| 6 | 2 | number of glyph records = 256 |
| 8 | 2 | line height in pixels |
| 10 | 2 | ascent: pixels from the top of the line to the baseline |
| 12 | 4 | size of the pixel data |

Then the glyph records, 12 bytes each, the record of code `c` at `16 + 12 × c`:

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | offset of its pixels in the pixel data |
| 4 | 2 | width |
| 6 | 2 | height; 0 when there is nothing to draw |
| 8 | 1 | left, signed: from the pen position to its left edge |
| 9 | 1 | top, signed: from the baseline up to its top edge |
| 10 | 2 | advance |

Then the pixel data: one byte per pixel, 0 (nothing) to 255 (full), rows from the top. No kerning.

| File | Content | Used for |
|---|---|---|
| `title-xl.fnt` | Barlow Condensed SemiBold, 51 px | Title on the details page |
| `title.fnt` | Barlow Condensed SemiBold, 35 px | Marquee, launch screen, headlines of messages |
| `body.fnt` | Inter Regular, 19 px | Description, Reader, messages |
| `label.fnt` | Inter SemiBold, 17 px | Tabs, path, fact lines, buttons, rows |
| `meta.fnt` | Inter Regular, 16 px | Hints, counts, chips, credit |
| `icons-24.fnt`, `icons-19.fnt` | Icons at 24 and 19 px, by number | Top bar and Back button; text lines, chips, badges, hints |
| `shapes.fnt` | Masks, by number | Focus and rounded shapes |

- Fonts hold the codes 32–126 and 160–255 of ISO-8859-1, and four more for the front end's own texts: 133 `…`, 150 `–`, 155 `›`, 139 `‹` (their Windows-1252 places).
- Icon numbers: 1 `arrow-left`, 2 `chevron-down`, 3 `more`, 4 `star`, 5 `star-fill`, 6 `play`, 7 `play-off` (new: the play triangle struck through, for games that cannot start), 8 `exit`, 9 `info`, 10 `warning`, 11 `error`, 12 `check`. Hint glyphs: 32 pad A, 33 pad B, 34 pad X, 35 pad Y, 36 pad L, 37 pad R, 38 pad MENU, 39 D-pad, 40 left mouse button, 41 right mouse button.
- Shape numbers: 1 glow of the focused tile (208×244: the tile and 32 around it), 2 ring of the focused tile (156×192: 3 thick, 3 away from the tile), 3 to 6 quarter circles of radius 8, 14, 16 and 21 (the top left corner; the others by mirroring).
- Icons and shapes are placed by their top left corner: left and top are 0, advance is the width. The header of an icon file has the icon size as line height and ascent 0; that of `shapes.fnt` has 0 for both.
- Shapes are drawn for a tile of 144×180 with corners of radius 4: the glow fades out quadratically over 32 pixels around it, the ring's corners have radius 10. Font sizes are pixels per em; line heights are those of `ux.md` 1.2 × 2/3, rounded (title-xl 53, title 37, body 27, label 21, meta 21); the ascent is the font's ascent and descent centred in the line, as the Rust UI places text; advances are the rasteriser's, rounded.
- Licences: Inter and Barlow Condensed are under the SIL Open Font License 1.1 (© 2016 The Inter Project Authors; © 2017 The Barlow Project Authors), without Reserved Font Names. The `.fnt` files are Modified Versions in the OFL's sense (a change of format), so they may be distributed under the OFL with its text and the copyright notices: `ARL/ui/` holds `OFL-1.1-Inter.txt` and `OFL-1.1-BarlowCondensed.txt` beside them, and About names the fonts. The icons are ARL's own (`docs/design/icons/`).

## 8. `ARL/state/state.dat`

Written by the front end, never by the PC side: what the user did on the THEA1200. ARL on the PC reads it when it prepares the stick again, takes favourites, starts and failures into its database, and removes the file; the new catalog then carries them (flags, recent rank).

The front end writes the whole file as `state.new`, deletes `state.dat` and renames. A reader takes `state.dat` if it is sound, else `state.new` if that is sound, else starts empty. Sound: magic, major version, size and checksum fit.

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | magic `ARLS` |
| 4 | 2 | major version = 1 |
| 6 | 2 | minor version = 1 (0 before 2026-12-17) |
| 8 | 4 | size of the file |
| 12 | 4 | checksum: sum of all bytes from offset 16, modulo 2³² |
| 16 | 4 | `created` of the catalog it was written with |
| 20 | 4 | number of the last start; every start of a game gets the next number |
| 24 | 2 | size of the session block = 16 |
| 26 | 2 | size of a game record = 16 |
| 28 | 4 | number of game records |

Session block (where the user was; used only when `created` still fits, else only the focused game):

| Offset | Size | Field |
|---|---|---|
| 0 | 2 | tree index |
| 2 | 2 | category index, `0xFFFF` at the top of the tree |
| 4 | 1 | 1 inside the "All" tile of that category |
| 5 | 1 | screen: 0 Library, 1 Details |
| 6 | 2 | focused category, `0xFFFF` when a game has the focus |
| 8 | 4 | id of the focused game, 0 for none |
| 12 | 4 | reserved, 0 |

Game records, one per game the user started or changed, in any order:

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | game id |
| 4 | 4 | number of its last start, 0 when never started here |
| 8 | 2 | times started here |
| 10 | 1 | flags: bit 0 favourite changed here, bit 1 favourite |
| 11 | 1 | result of the last start: 0 fine, else WHDLoad's return code (255 for more). ARL's own codes (minor 1), which WHDLoad never returns: 1 WHDLoad returned 0 within 1.5 s of its start, too early for the game to have run; 2 the game's archive could not be unpacked; 3 the unpacked archive has no such slave. All three are starts that failed |
| 12 | 1 | which of its launch records started last, counted from 0; 255 for none |
| 13 | 2 | the AmigaDOS error WHDLoad's message named for the last start, e.g. 205; 0 for none or not known (minor 1) |
| 15 | 1 | reserved, 0 |

Starts are counted, not dated: the device's clock is not known to be right.

## 9. Sample and tests

- `amiga/tests/fixtures/catalog/` holds a small catalog, written by a test of `arl-store` (`catalog/tests.rs`, `sample`). That test fails when the writer's output differs from the files in the repository (`ARL_WRITE_FIXTURES=1` writes them anew); the C tests read the same files and check the same values. Either side changing the format without the other is caught. `amiga/tests/fixtures/state/state.dat` is a state file written the same way (`stick_state.rs`).

| Sample | Content |
|---|---|
| Header | version 2.1; created 2026-12-16 00:00 UTC; 6 games, 7 launch records of 48 bytes, 8 trees, 17 categories; tiles 4×5, covers 6×8 |
| Games (index, id) | 0 (101) "Agony", Psygnosis, 1992, a description of two paragraphs and a credit, 1 record. 1 (102) "Börje's Quest" (`ö` = 0xF6), no publisher, no year, NTSC, no tile and no cover, 2 records (filled install with Kickstart `kick34005.A500` of 262,144 bytes; generic slave, 2 disks, disk key F9, not tested). 2 (103) "Cannon Fodder", favourite, recent rank 1, mouse, 2 records. 3 (104) "Hard Drivin'", cannot start: "Hard files are not supported yet.", hard file (as a 2.0 catalog may have it; a 2.1 writer leaves such games out). 4 (105) "Lodz Demo", kind demo, AGA A1200, recent rank 2, WHDLoad install; 1 record of method 2: archive `Demos/Lodz Demo.lha`, drawer `LodzDemo`, slave `LodzDemo.slave`, `kick40068.A1200`, unpacked size 1,048,576, saves `ARL/saves`. 5 (106) "Zool", CD32 pad, quit key "Del", does not return |
| Trees | 0 Recently played "Recent" (2), 1 Favourites (3), 2 Genres (0), 3 Folders (0), 4 All games "All" (1: 0, 1, 2, 3, 5), 5 Browse by (4), 6 Years (0, no tab), 7 Can't start on THEA1200 (1: 3, no tab) |
| Categories | Genres: Shooter (Horizontal: 0; Run and gun: 2; no games of its own), Racing (3), Platform (5), Genre not known (1). Folders: Games (own 5; A, B, C, H), Demos (4, no tile). Years: 1980s (1989), 1990s (1992: 0, 5; 1993: 2) |
| Pictures | Tiles: slots 0–4 the games but Börje's Quest, then per category its tile and, with children, its "All" tile; covers: slots 0–4 likewise. Pixel (x, y) of the picture with key k is `k × 256 + y × 16 + x` (tile keys count from 1 in slot order; cover keys are game index + 1) |
- `amiga/tests/fixtures/ui/` holds `meta.fnt` (Inter Regular 16) and `icons-19.fnt`, written by a test of `arl-media` (`arlf.rs`) in the same way, with the OFL text of Inter.
- `arl-store`: written catalog is read back equal; a reader for 2.0 reads a 2.1 sample with longer records and a new file; another major version and damage are refused.

## 10. Reading from C (sketch)

```c
/* After reading catalog.hdr into hdr[64] and checking "ARLC" and major == 2: */
uint32_t games = get32(hdr + 12), gsize = get16(hdr + 48);
for (uint32_t i = 0; i < games; i++) {
    const uint8_t *g = gamesdat + i * gsize;      /* step by the size in the header */
    if (g[49] > 3) continue;                      /* unknown kind: skip */
    const char *title = strings + get32(g + 4);   /* offsets were checked when the catalog was opened */
    uint32_t slot = get32(g + 28);
    if (slot < tiles) {                           /* else: a plate with the title */
        Seek(tilesfile, slot * 144 * 180 * 2, OFFSET_BEGINNING);
        Read(tilesfile, pixels, 144 * 180 * 2);
    }
}
```
