# THEA1200 front end: ARL as an Amiga program

How ARL looks, behaves and is built on the THEA1200, where the Rust ARL cannot run (`thea1200-route.md` §9). Insert the ARL stick, switch on, and ARL's cover grid appears instead of the device's carousel.

Inputs: `docs/research/thea1200-route-b.md` (cited as B §n), `thea1200-route.md` (A §n), `ux.md`, `stick-catalog.md`, `decisions.md`, `code-style.md`, `architecture.md`.

Nothing here was built or measured: times and sizes are targets and estimates. Facts about the device keep the marks of the research; where it says "not verified", this design names a fallback (3.6) or an open point (section 8).

Words: **front end** = the Amiga program `arl` on the stick. **ARL on the PC** = the Rust ARL on a PC or Raspberry Pi, which prepares the stick.

## 0. Decisions at a glance

| Question | Decision | Reason |
|---|---|---|
| What it is | A second program, in C, for a 68020 with AmigaOS 3.1. The hook in `S:User-Startup` starts it before Workbench loads (B §4). It reads what ARL on the PC wrote and writes one small state file | Host execution is refused on the device; the device has no network |
| Reset | Never. Starting a game and leaving it do not reset the Amiga. One exception: a game that takes over the keyboard stays startable, with a note that leaving it is HOME › Start Workbench, a restart (`stick-catalog.md` 5) | User, 2026-12-16 (`decisions.md`) |
| Games | Every game starts through WHDLoad: its own install, or ARL's generic slave with the game's disk images. The quit key ends in ARL. Games without such a way are listed as "Can't start on THEA1200", with the reason | Same decision; WHDLoad returns to its caller (B §2, verified locally) |
| During a game | The front end stays in memory, without screen, pictures and buffers, and waits for WHDLoad | Fastest way back; no second start-up path |
| Screen | 1280×720, 16 bit. One back buffer in RAM; changed rectangles are copied to the screen. 8-bit screen through a colour table as fallback | Works the same with Picasso96, CyberGraphX and neither; the board has 4 MB (B §3) |
| Look | Library and Details of `ux.md` at 2/3 size: same colours, fonts, positions. Focus is ring and glow. No backdrop, no scaling of tiles | Each of the left-out effects redraws large areas per frame |
| Motion | Cuts. Only the row scroll slides, and becomes a cut by itself when a frame is late | Input never waits for an animation |
| Pictures, text | Made on the PC: tiles, category tiles and covers as raw 16-bit pixels, fonts and icons as coverage tables. The front end decodes and sorts nothing | 68020; one code path for drawing |
| Trees and tabs | In the catalog, with their order and words | A change of `ux.md` 2.2 needs no new front end |
| Input | Keyboard, mouse, pad through `lowlevel.library`; the roles of `ux.md` 5. The "<" Back button is on every page that has a way back | User wants it on screen |
| Code | Folder `amiga/`. Logic apart from UI, both apart from AmigaOS calls; logic and widgets are tested on Linux | `code-style.md`, `architecture.md` 5 |
| Catalog | Version 2.0 (`stick-catalog.md`) | Section 4 |

## 1. Version 1

### 1.1 Screens

| Screen | Shows | `ux.md` |
|---|---|---|
| Library | Top bar: tree tabs, Menu. Location line: Back button, path, number of games. Marquee. Grid of 7 columns: "All" tile, category tiles, game tiles. Hint bar | 2.1, 2.2 |
| View panel | Its list "Browse by" only: every tree of the catalog | 2.3 |
| Details | Back button and path. Cover, title, fact line, chips, description, Play, Favourite, key line, source line | 2.5, first view |
| Reader | The whole description | 2.5 |
| Launch | Cover, title, "Back to ARL: F10" | 2.7 |
| Menu panel | Add to / Remove from favourites (focused game) · About · Quit to Workbench (asks) | 2.8 |
| Messages | A full page with headline, one sentence and buttons: no game list, stick can't be read, not enough memory. Dialogs: quit, WHDLoad missing | 2.10, 2.12 |

```
Hook → arl → [Message, if something is missing] → Library, as the user left it
Library
 ├ a tab (click; Tab key; Up from the grid; B at the top level, then Left / Right, A) → that tree
 │    last tab ("More" in ux.md 2.2) or X → View panel: Browse by
 ├ A on a category tile → one level down          B, or the Back button → one level up
 ├ A on a game → Details
 │    ├ Play → Launch → WHDLoad → back on Details, focus on Play
 │    ├ A on a cut description → Reader
 │    └ B, or the Back button → Library
 └ MENU → Menu panel → Quit to Workbench
```

- B never quits. "Quit to Workbench" ends the program; the Workbench then loads as usual.
- About: version of the front end, date and number of games of the catalog, and the notes the licences ask for: WHDLoad by Bert Jahn; fonts Inter and Barlow Condensed (SIL Open Font License); descriptions from Wikipedia (CC BY-SA 4.0).
- Empty lists: Favourites "No favourites yet – Mark a game with the star on its page"; Recently played "Nothing played yet".

### 1.2 Layout at 1280×720

Pixels = units of `ux.md` × 2/3, rounded. Safe margins 64 left and right, 36 top and bottom.

| Area | y in pixels | Content |
|---|---|---|
| Top bar | 36–79 | Tabs from x 64, as `ux.md` 2.2. Menu (three dots) at x 1173–1216. On Details and in the Reader this row holds the Back button and the path instead |
| Location line | 84–113 | Back button: disc 29 at x 64, `arrow-left`; only inside a category. Path, as `ux.md` 2.2. Right: "214 games" |
| Marquee | 119–181 | Title (35 px), fact line (17 px): `year · genre path · publisher`. Category: name and `n games · m sub-categories` |
| Grid | 196–660, clipped at 180 | Tile 144×180, gaps 24 and 29, row pitch 209, 7 columns from x 64. Two rows and the top 46 of a third |
| Hint bar | 668–689 | Glyph and word per action, for the device used last |

Details: cover 224×280 at 64, 88. Right of it from x 320: title (51 px, two lines, then "…"), fact line `year · publisher · genre path`, chips (29 high), description (19 px, column 640 wide, 6 lines, then "…"), credit line ("From Wikipedia, CC BY-SA 4.0"), action row (43 high): Play (first focus) · Favourite. Under it the key line "Back to ARL: F10" (and "· Next disk: …" when the launch record has a disk key), the source line, and in `error` the reason of a start that failed. The place of the screenshots stays empty in version 1.

Sizes that fall between pixels may move by one in the build; order, sizes and colours hold.

### 1.3 What differs from the look in `ux.md`

| `ux.md` | Front end |
|---|---|
| Focused tile: scale 1.10, ring, glow (1.5) | Ring (3 thick, 3 away) and glow (32 wide, in the game's ambient colour); no scale |
| Backdrop from the focused cover (1.6) | Plain `bg` |
| Bottom fade over the third row | The grid ends at y 660 |
| Scrim 60 % under a panel | The page is darkened once when the panel opens |
| Animations 1–29 (4) | Only 3, the row scroll: 120 ms, by time. A frame later than 40 ms ends it at once; while the D-pad is held it is a cut. Everything else is a cut |
| Index bar and bubble on a jump | The bubble only |
| Idle dim, sounds, toasts | None |
| Buttons, tabs, rows, chips, colours, type | As `ux.md` 1.1, 1.2, 1.5 |

A game that cannot start has the badge `play-off` in the top right corner of its tile (disc 27, `bg` at 88 %), and its fact line begins with "Can't start on THEA1200 ·".

### 1.4 Left out in version 1

| Area | Not there |
|---|---|
| Online | Switch Local / Online, online games, downloads, cloud badges, activity indicator and panel |
| Finding | Search and the on-screen keyboard; sort orders; filters; sources. Instead: L / R and letter keys jump by first letter. Titles are always A–Z, "Recently played" by last start |
| Trees | Recently added, Controls, Languages |
| Details | Screenshots and the slideshow, image viewer, videos, controls sheet, manual and reviews, ratings, version list, emulator settings, "Wrong game?", About section, previous / next game with L / R |
| Menu | Refetch info, games to identify, rescan, prepare stick, eject, activity, help |
| Settings | All of them, the first start page, the ROM dialog, language choice. Texts of the front end are English; names from the catalog have the language of ARL on the PC |
| Devices | A second stick; shut down and restart (the device's own HOME menu does that) |
| Screens | Any size but 1280×720; AGA screens |

Screenshots on Details are the first addition after version 1 (a catalog 2.1 with a third picture pack).

### 1.5 Budgets

Targets on the device with the A1200 preset (68020, 10 MB) and JIT on. Not measured; B04 measures locally, B11 on the device, and `log.txt` records them at every start. Without JIT the front end works, slower, and the slide falls away by its own rule.

| What | Target |
|---|---|
| `arl` starts → Library with plates | 1.0 s |
| … → first 21 tiles shown | 1.5 s |
| Reading a tile (51,840 bytes at an offset) | 5 ms; 3 per pass of the loop |
| Input → changed pixels on screen | 40 ms |
| Focus moves in a row (two tiles, marquee) | 20 ms |
| Row scroll | 120 ms as slide, 60 ms as cut |
| Open a category, change the tree | 100 ms with plates, tiles within 300 ms more |
| Open Details | 200 ms |
| **Play → WHDLoad runs** | 1 s, of it 0.5 s launch screen. WHDLoad's own loading comes on top |
| **Quit key → Details complete** | 1 s after WHDLoad hands back; aim 0.5 s. The grid is one press of B away, its tiles read again within 300 ms |
| Idle | No drawing, no reads; 2 wake-ups per second, 50 with a pad |

| Memory | 2,000 games | 5,000 games |
|---|---|---|
| Program | 0.2 MB | 0.2 MB |
| Catalog (all but texts and pictures) | 0.6 MB | 1.5 MB |
| Fonts, icons, shapes | 0.5 MB | 0.5 MB |
| Back buffer | 1.8 MB | 1.8 MB |
| Tiles: 64 at most, 28 at least | 3.3 MB | 3.3 MB |
| Detail cover | 0.1 MB | 0.1 MB |
| While browsing | 6.5 MB | 7.4 MB |
| While a game runs (program and catalog) | 0.8 MB | 1.7 MB |

- The tile cache takes what is free after everything else, less 1 MB that stays free. Under 28 tiles, or under 4 MB free at start: the message "Not enough memory" (3.6).
- How the preset's 10 MB are split and how much is free when the hook runs is not verified (B §2: 2 MB chip + 8 MB fast locally; the user saw a setting with 2 MB fast).
- The catalog's limit is 16,000 games (`stick-catalog.md` 3).

## 2. Input

Roles as in `ux.md` 5. Every function is reachable with directions and one button.

| Role | Keyboard | Mouse | Pad (`lowlevel.library`, port 2, CD32 pad) | Joystick |
|---|---|---|---|---|
| Move | Cursor keys | Pointing at an item focuses it | D-pad | Stick |
| A: open, activate | Return, Enter, Space | Left click | Red | Fire |
| B: back | Esc, Backspace | Right click; the Back button; the hint "Back" | Blue | Second button; hold fire 700 ms |
| X: View panel (Browse by) | F4 | The last tab | Green | – |
| Y: Search | – (not in version 1) | – | Yellow, no function | – |
| L / R: previous / next letter | Shift + cursor up / down; a letter key jumps to that letter | Wheel: one row per notch, if the system reports one | Reverse / Forward | – |
| HOME: focus to the current tree's tab | Tab | Click on a tab | – (the device keeps HOME) | – |
| MENU | F10 | Click on the three dots | Play | – |
| Favourite | Ctrl+D | The star on Details | – | – |
| Quit to Workbench | Ctrl+Q (asks) | Menu | Menu | Menu |

- An Amiga keyboard has no Page Up, Page Down, Home, End or F12; hence Shift + cursor and no F12.
- **Hold A for 700 ms = B**; A acts on release. D-pad repeat: after 350 ms, then every 110 ms, after 10 repeats every 70 ms (`ux.md` 4, row 2).
- **Back is visible.** The Back button ("<", `arrow-left` in a disc) is at x 64 in the Library inside a category (location line), on Details and in the Reader (top row). It takes the focus like any item (Up from the grid), and a click works. On Details and in the Reader the path after it names where Back leads. At the top level of a tree there is none: nothing is above but the tabs, as in `ux.md` 2.2.
- Hints are buttons for the mouse (`ux.md` 5). The pointer hides after 3 s and on any key or pad input.
- Library hints: A Details (on a category: Open) · B Back · X Browse by · L R Jump · MENU Menu. Glyphs follow the device used last: pad glyphs, key names in a box, mouse buttons.
- The pad is read once per pass of the loop while one is connected. Port 1 is read only when `lowlevel.library` reports a game controller there, so the mouse stays untouched.
- Not verified (B §10.6): whether THEGAMEPAD reaches Amiga programs in Workbench mode as a CD32 pad, which of its buttons arrive as which, whether MENU arrives at all, and whether the device's Workbench has `lowlevel.library`. The button table is one array; B11 checks it on the device. Until then keyboard and mouse are the sure way.
- In a game WHDLoad has the input. The quit key is on the keyboard; WHDLoad has no quit on the pad (B §2), see open point 9.

## 3. Starting games and coming back

### 3.1 The rule for every launch method

1. No reset: neither the start nor the end of a game resets the Amiga or ends the Workbench session.
2. One key ends the game, and the user is in ARL, on the game's page.
3. Times: Play → the game's loader runs within 1 s of ARL's own time; quit key → ARL's page within 1 s after the loader hands back.

A method that cannot keep this is not used. So there is no floppy change with restart and no way back through the device's HOME menu, and B §1.2 (option b) and probe 2's questions about it are closed. The one exception (user, 2026-12-16): a game that starts but takes over the keyboard, so that the quit key does nothing, stays startable; its launch record says "does not return", and Details and the launch screen say that leaving it restarts the THEA1200 (`stick-catalog.md` 5).

### 3.2 Two ways, both WHDLoad

| | Way 1: the game's WHDLoad install | Way 2: ARL's generic slave |
|---|---|---|
| What starts | The slave written for this game | One slave for all games, made from WHDLoad's public-domain Kickstart emulation (`kick13.s`, `kick31.s`, B §1.4); it boots `Disk.1` as a real Amiga boots DF0: |
| Game data | As the user has it (a WHDLoad archive or drawer), or filled in on the PC from the user's disk images when the install's data are files or plain disk images (B §1.3) | The user's disk images as the Carousel has them on the stick (`.adf`, or `.m3u` with its disks), read where they are (B12, R09) |
| Kickstart | Some installs need a Kickstart file (40 % in B §1.3's census) | Always: 1.3 or 3.1, by the game's model |
| Works for | Games with an install the user has; with disk images, only releases the slave accepts (69 % of slaves check, B §1.3) | Games that load through the system; not games with their own disk loader (B §1.4: about half at best, an inference, not tried) |
| On the stick | A drawer with the slave and its data | The slave once in `ARL/`; the game's disk images once, for both |

- For the front end both are the same thing: a drawer, a slave name, options. It has one launch method, WHDLoad, behind a table of methods by code (5.1), so a later method needs no change to the screens or the catalog.
- ARL on the PC decides per game which launch records it writes, in this order: 1. a complete install the user has; 2. an install the user has, filled from the user's disk images; 3. the generic slave with the disk images; 4. none, with the reason. A floppy game can have records of 2 and 3.
- Several disks: an install handles its disks itself. The generic slave gets all of them through the Carousel's `.m3u`; F9 puts the next one into DF0: (B12).
- Install archives are not fetched from whdload.de by ARL: its `robots.txt` forbids automatic downloads of `.lha` (B §1.3). ARL uses installs it finds in the user's folders.
- How well way 2 works is being researched: the generic slave is not built or tried, and the numbers above are the research's. Open points 5–8.

### 3.3 The start

1. **Play.** The front end takes the game's launch records in the catalog's order, the one that started last time first (state file).
2. **Checks**, per record, cheap first: WHDLoad is on the stick; the drawer and the slave exist; the Kickstart file exists in `DEVS:Kickstarts/` with the size the catalog names, and its `.RTB` beside it. A record that fails is passed over. The Kickstart check is not optional: in B §2 WHDLoad, given an unreadable Kickstart file and `NoReq`, repeated its error without end.
3. **State is written** before the start: the game gets the next start number, the session is "Details of this game". A game that crashes the Amiga still is the last one played.
4. **Launch screen**, 500 ms: cover in the centre, title, "Back to ARL: F10" with the record's quit key, "Next disk: …" when it has a disk key.
5. **Give back**: tiles, cover, fonts, back buffer, the screen and its window, the pad. Kept: program, catalog, state.
6. **Run and wait**: `WHDLoad "<slave>" <options>` with the drawer as current directory, input and output to `NIL:`. The options are the catalog's, complete (`stick-catalog.md` 5).
7. **WHDLoad returns**: screen, buffers, fonts and pad again; Details of the game, focus on Play; the result goes into the state file. Keys still held (the quit key F10 is also ARL's Menu key) count only after they were released.

Which WHDLoad: `ARL/WHDLoad` (the copy ARL on the PC fetched from whdload.de), else `THEA1200/whdboot/WHDLoad` (RGL's package), else `C:WHDLoad`; looked for once at start. Kickstart files: `ARL/start` adds the stick's folders to `DEVS:` (section 4).

### 3.4 Coming back

| WHDLoad's return code (B §2) | Meaning | Front end |
|---|---|---|
| 0, 5 | Ended with the quit key | Details, focus on Play |
| 109 | Not a release this install supports | The next launch record starts at once; the launch screen says "Trying the disk version". Without one: Details, "Did not start: this is not a release its WHDLoad install supports" |
| 20 | Out of memory | Details, "Did not start: not enough memory". No further record |
| 10 or more, other | Error | Next record; without one: Details, "Did not start: WHDLoad reported error n" |
| WHDLoad could not be run | – | Dialog "WHDLoad could not be started" |

- The record that ran last without error is tried first next time.
- WHDLoad's own requesters (a missing file, a damaged install) appear on the Workbench screen and take a key or a click. The option `NoReq` is not used: whether it caused the endless error of B §2 is not verified.
- A game that hangs still ends with the quit key (the vector base can be moved on a 68020, B §2); the front end then sees code 0.

### 3.5 Games that cannot start

From catalog 2.1 such games are not in the catalog at all (user, 2026-12-17); the PC's summary lists them with their reasons. What follows holds for 2.0 catalogs. A game without a launch record is in every list like the others, with the `play-off` badge. Details shows, in place of Play, the disabled button "Can't start on THEA1200" and under it the reason from the catalog. ARL on the PC writes the reason as one sentence, such as:

| Case | Reason |
|---|---|
| Disk image with copy protection (IPF, SCP) and no WHDLoad install | "Its disks have a copy protection that only an original disk drive or a WHDLoad install can handle." |
| CD32 or CDTV game without install | "CD games need a WHDLoad install." |
| Hard file | "Hard files are not supported yet." |
| The Kickstart it needs is not among the user's ROMs | "It needs Kickstart 1.3, which ARL did not find among your ROMs." |
| Tried on the device, every record failed | "It did not start on the THEA1200." |

The tree "Can't start on THEA1200" under Browse by lists them all. The preparation's summary on the PC lists them before anything is written.

### 3.6 When something is missing on the device

| Missing | What happens |
|---|---|
| `Picasso96API.library` and `cybergraphics.library` | 8-bit screen, 1280×720, 252 fixed colours; pictures go through a table |
| No screen mode of 1280×720 | One line on the console; the Workbench loads |
| `lowlevel.library`, or no CD32 pad | Keyboard and mouse; a joystick with one button works through hold |
| Catalog absent, incomplete or of another major version | Message "No game list on this stick": "Prepare the stick with ARL on a PC or Raspberry Pi." [Quit to Workbench] |
| Catalog damaged | Message "The game list on this stick is damaged": "Prepare the stick again." [Quit to Workbench], with the file and the fault under "Details" |
| Fonts absent (`ARL/ui/`) | The message "No game list on this stick", in the system's font |
| A picture can't be read | A plate with the title; nothing else |
| The stick can't be read while browsing | Message "The stick can't be read": "Put the ARL stick back in. If nothing changes, switch the THEA1200 off and on." [Try again] [Quit to Workbench]. AmigaOS's own "insert volume" requester is switched off |
| State can't be written (stick full or read-only) | Favourites and "Recently played" work until power-off; the Menu panel says "Can't save to the stick" |
| WHDLoad | Play opens the dialog "WHDLoad is not on this stick. Prepare the stick again with ARL on a PC that is online." |
| A Kickstart file | That launch record is passed over; without another: "Did not start: the Kickstart file kick34005.A500 is not on this stick" |
| Under 4 MB free | Message "Not enough memory": "ARL needs 4 MB of free memory, 2.1 MB are free. Choose more memory in the THEA1200's Workbench settings." [Quit to Workbench] |

### 3.7 What is remembered

`ARL/state/state.dat` (`stick-catalog.md` 8), written by the front end only:

- Per game: favourite, number of its last start, times started, result of the last start, the launch record that worked.
- The session: tree, category, focused tile, Library or Details. Written before a start, at Quit to Workbench, and when the focus has rested 5 s on another tile than the saved one. Restored at start (`ux.md` 2.1).
- "Recently played" = games started on the device, newest first, then the catalog's recent ranks.
- ARL on the PC takes the file into its database at the next preparation and removes it (R07).

`ARL/state/log.txt` is written anew at each start: version, free memory, screen mode and backend, pixel format, libraries found, pad type, WHDLoad found, and the measured times of 1.5. It answers most open points of section 8 from one run on the device.

## 4. The stick

```
ARL/arl               the front end
ARL/start             run by the hook
ARL/install           adds the hook to S:User-Startup
ARL/uninstall         takes it out again
ARL/README            what this folder is; licences of the fonts and of the texts
ARL/WHDLoad           WHDLoad, as ARL on the PC fetched it from whdload.de
ARL/ui/               fonts, icons, shapes
ARL/catalog/          the catalog
ARL/state/            state.dat, log.txt; written on the THEA1200
ARL/saves/            saves of games started from their archive (WHDLoad SavePath)
ARL/ARLDisk13.slave, ARLDisk31.slave   the generic slave (B12)
Games/ Programs/ Demos/   the games in the THEA1200 Carousel's formats, by letter or genre
```

**One stick for both** (user, 2026-12-17). A prepared stick works for ARL in Workbench mode and for the THEA1200 Carousel, by default. Each game is on it once, in the Carousel's format, below `Games/`, `Programs/` and `Demos/` by letter or genre (split into ranges such as `AA-AL` above 200 games): a WHDLoad game as its `.lha`, a floppy game as `.adf`, several disks as `<Title>.m3u` with the disks in `<Title>/`, a CD as `.iso` or a cue sheet with its tracks in `<Title>/`, a hard file as `.hdf` or `.vhd`. ARL's catalog points at the same files: a WHDLoad game starts from its `.lha`, unpacked to `RAM:` at Play (method 2, `stick-catalog.md` 5). Games already on the stick stay where they are. A WHDLoad drawer already on the stick (the user's own) is started where it is (method 1). ARL's own files stay under `ARL/`. An ADF game whose whdload.de install ARL can fill with its disk images goes as that install's `.lha` instead, which both start (R08); other ADF, CD and hard-file games are on the stick for the Carousel only, until ARL can start them (R09).

The targets "ARL on the THEA1200 only" (the startable games alone, in the same layout) and "THEA1200 Carousel only" (no `ARL/`, no catalog) stay. Sticks prepared before 2.1 had a drawer unpacked from each archive (`Games/A/Agony/`). A new preparation writes the archive beside it and no longer uses the drawer; it never deletes such drawers, as saves made on the THEA1200 are in them. The summary names them with their size.

`ARL/start`:

```
; Amiga Rocket Launcher: run by S:User-Startup on the THEA1200
If EXISTS DH2:THEA1200/Kickstarts
  Assign DEVS: DH2:THEA1200 ADD      ; WHDLoad looks for Kickstarts in DEVS:Kickstarts/
EndIf
Stack 32000
DH2:ARL/arl
```

`ARL/install` appends to `S:User-Startup`, once, after copying it to `S:User-Startup.pre-arl` (B §4):

```
;ARL begin
If EXISTS DH2:ARL/start
  Execute DH2:ARL/start
EndIf
;ARL end
```

- Only the scripts name `DH2:` (the stick with the Workbench, A §1). The program finds the stick as the parent of its own folder.
- The user's steps, once: prepare the stick on the PC (the stick that holds the THEA1200's Workbench); on the THEA1200 open the Shell (System › System › Shell, A §1) and type `execute DH2:ARL/install`; set Options › Device options › Boot mode to Workbench. From then on: switch on, ARL appears.
- Without the `ARL` folder the hook does nothing. Removing the stick removes ARL; on the device only the Boot mode stays (A §3). If the front end ever blocks the start, deleting `ARL/start` on a PC brings the Workbench back.
- Writing the hook from the PC (B §4) is left for later.

Catalog changes: all in `stick-catalog.md`, section 1. In short: raw RGB565 tiles and covers in two pack files, category tiles as pictures, trees with tabs and ranges, launch records with the reason for games without one, descriptions with credit, fonts and icons, the state file.

## 5. Software design of the C program

### 5.1 Layers and modules

Files are under `amiga/src/`. "Linux" = also compiled and tested with the host compiler.

| Layer | Files | Type and responsibility | Linux |
|---|---|---|---|
| base | `base/types.h`, `base/be.h` | Fixed-size integers; big-endian reads from bytes | yes |
| | `base/mem.c` | Allocation with a count of the bytes in use; the only place that allocates | yes |
| | `base/file.h`, `sys/file_amiga.c`, `host/file_posix.c` | `File`: size, read at an offset, exists; write a new file and swap it in | both |
| | `base/log.c`, `base/clock.h` | Log lines; milliseconds since start | yes |
| logic | `logic/catalog.c` | `Catalog`: opens and checks the catalog; games, launch records, trees, categories, lists; reads a description; names the slot of a picture | yes |
| | `logic/state.c` | `State`: favourites, starts, results, session; reads and writes `state.dat` | yes |
| | `logic/library.c` | `Library`: trees, the node the user is in, its path, and the `View` (what the grid shows: "All" tile, categories, games); "Recently played" and Favourites; index letters. Notifies listeners | yes |
| | `logic/launcher.c` | `Launcher`: a game's launch records in the order to try, the checks, the command line, what a return code means, the next record. `LaunchMethod`: a table by method code with one entry, WHDLoad | yes |
| | `sys/run_amiga.c`, `host/run_fake.c` | `Runner`: runs a command line in a drawer and waits for its return code; the fake records the line and returns a scripted code | both |
| UI | `ui/display.c`, `sys/display_p96.c`, `sys/display_cgx.c`, `sys/display_chunky8.c`, `host/display_memory.c` | `Display`: the screen, its back buffer, copying rectangles to the screen. `display_open` picks the backend | memory |
| | `ui/canvas.c` | `Canvas`: draws into the back buffer (fill, picture, coverage mask in a colour, text, darken), clips, keeps the list of changed rectangles | yes |
| | `ui/font.c` | `Font`: an `ARLF` file; measures, wraps, cuts with "…" | yes |
| | `ui/cache.c` | `PictureCache`: tiles by slot within a byte budget; wanted list; loads in steps. Notifies listeners | yes |
| | `ui/input.c`, `sys/input_amiga.c` | `Input`: turns keys, mouse and pad into `InputEvent`s by role; repeat, hold, device used last | yes, with scripted devices |
| | `ui/widget/*.c` | Grid, Tabs, LocationLine, Marquee, HintBar, Buttons, TextBlock, Panel, Dialog: one file each | yes |
| | `ui/screen/*.c` | Library, Details, Reader, Launch, Message; panels View and Menu: one file each | yes |
| | `ui/app.c` | `App`: owns logic and UI objects, the stack of screens, the main loop | yes |
| | `main.c` | Arguments, opens the libraries, makes the `App` | no |

Arguments: none starts the UI; `arl list` prints the catalog's games (a first check on the device without any graphics); `arl bench` measures the times of 1.5; `arl version`.

About 4,000 lines of C and 1,500 of tests (estimate; B §9 counted 3,200 with an ILBM decoder and a floppy launcher that are gone, and without text drawing, panels, Reader and state).

### 5.2 Logic, UI and system apart

- `base/` and `logic/` include no header of `ui/` and none of AmigaOS. `ui/` includes none of AmigaOS. Only `sys/` and `main.c` do. The host build compiles `base/`, `logic/`, `ui/` and `host/` with the Linux compiler, so a wrong include fails `make test`.
- The UI observes the logic; the logic never calls the UI. Scaled down to C: an object that changes keeps a short list of `Listener { void (*call)(void *observer, int what, uint32_t index); void *observer; }`. `Library` tells "view replaced" and "entry changed" (favourite), `PictureCache` "slot loaded", `Launcher` its phase. Listeners are called after the change is complete, never from inside another call to a listener.
- Wording is the UI's job, except the sentences the catalog brings (reasons, credits, names).

`code-style.md` in C:

| Rule | In C |
|---|---|
| Types express concepts; behaviour lives in the type | One struct per concept, one file per struct; its functions carry its name and take it first: `catalog_title(const Catalog *, GameIndex)` |
| No free functions for domain logic | Functions without a struct only in `base/` |
| No global mutable state | Everything hangs off `App`. Exception: the library bases that AmigaOS's call stubs need (`SysBase`, `DOSBase`, `GfxBase`, `IntuitionBase` and the optional ones), set once in `main.c` and `sys/` |
| More specific kinds by trait and factory | A struct of function pointers and a function that picks: `Display` backends, `Screen`s, `LaunchMethod`s, `File`, `Runner` |
| Specific errors | One enum per module, returned by the function (`CatalogError`: missing, other version, damaged, no memory); no error stored for later, no error codes passed through layers as numbers |
| Sanitize input from files | `Catalog` and `State` check everything once when they open (5.6); after that their functions cannot return a bad index or pointer |
| Usable return values | A missing string is the empty string, a missing picture is a plate; callers have no null checks |
| No small functions with one caller | `static` helpers only when used twice or long |

C99, `-Wall -Wextra -Werror`, no `sprintf`, no allocation outside `base/mem.c`.

### 5.3 Main loop

One task, no threads. It sleeps until there is something to do and never polls in a loop: `input_wait` is exec's `Wait` on the signals of the window, of a `timer.device` request and of Ctrl-C (`sys/input_amiga.c`; the host version is scripted).

```c
for (;;) {
    input_wait(input, app_busy(app) ? 20 : 500);  /* ms until the next tick; busy: a pad is connected, a slide runs (20 less the last pass's work), tiles are wanted */
    while (input_next(input, &event))             /* messages of the window; on a tick: pad, repeats, holds */
        screen_input(app_top(app), &event);       /* changes logic; listeners mark rectangles as changed */
    screen_tick(app_top(app), clock_ms());        /* a running slide, pointer hiding, session save after 5 s */
    cache_step(cache, 3);                         /* reads at most 3 wanted tiles; none while a slide runs */
    canvas_redraw(canvas, app_top(app));          /* draws the changed rectangles into the back buffer */
    display_flush(display, canvas_changed(canvas)); /* copies them to the screen */
}
```

- With nothing to do the loop wakes twice a second (to notice a pad, to save the session); it draws and reads nothing.
- Loading never blocks input: at most 3 tiles per pass, visible rows first, then the row in the direction of the last move, then two rows either way. A tile not yet read is a plate in `surface-hi` (`ux.md` 7).
- The slide is computed from the clock, not from frame counts.

### 5.4 Screen and drawing

- Screen: `BestModeID` for 1280×720 and depth 16, `OpenScreenTags` (own screen, no title bar), one borderless window over it for input (B §3). Depth, in this order: 16; 15, 24 or 32 with a row converter; 8.
- Backend, picked by what opens: `Picasso96API.library` → `p96` (lock the bitmap and copy rows, or its pixel-array call, whichever `arl bench` finds faster); `cybergraphics.library` → `cgx` (the same through its lock); else `chunky8` (rows through a 65,536-entry table into a line buffer, then `WriteChunkyPixels`). The host has `memory`, which can save the back buffer as a picture file.
- The back buffer (1280×720, 16 bit, in RAM) is the only thing widgets draw into. A changed rectangle is filled with `bg`, then every widget of the top screen that touches it draws its part; a page under a panel is drawn first and darkened.
- Nothing is kept on the graphics board but the screen itself: no second buffer, no off-screen bitmaps (4 MB, B §3).
- Rounded shapes are straight fills plus the quarter circles of `shapes.fnt`; ring and glow are its masks in white and in the ambient colour. Text is glyph coverage blended into the buffer. No geometry is computed.
- Pixels in memory are 16-bit values in the processor's byte order; the picture reader swaps on a little-endian host.
- If copying RAM to the screen proves too slow for the slide (`arl bench`), the slide moves the rows on the screen with one `BltBitMap` and copies only the new strip. Built only on that evidence.

### 5.5 Pictures and memory

- `PictureCache` holds tiles only; Details has one buffer for its cover. Budget: 1.5.
- When the budget is full, the tile farthest from the focused row (in rows) goes.
- Before a game: everything of 3.3 step 5 is freed, in one function of `App`; after it, made again in one function. Start-up uses the same function.

### 5.6 Errors

- **Damaged catalog.** `catalog_open` reads the header, checks magic, major version, record sizes (at least those of 2.0) and every file's size against the header. Then one pass over all records: each string offset, index, range and slot is compared with its limit. A bad reference becomes "none" (empty string, no category, no picture, empty list) and is counted in the log; a bad header, a short file or a list that points outside `catgames.dat` as a whole is `damaged`. After `catalog_open` succeeded no function of `Catalog` can read outside its buffers.
- **State file**: never an error for the user. Unsound → the other copy → empty (`stick-catalog.md` 8).
- **Stick.** The process switches off AmigaOS's "insert volume" requesters; a read that fails after start leads to the message of 3.6. [Try again] opens the catalog anew.
- **Memory.** One place allocates; a failed allocation of a tile shrinks the cache, any other leads to the "Not enough memory" message, which needs no allocation.
- **Leaving.** Every way out (Quit, Ctrl-C, no screen) goes through one function that closes what was opened, in reverse order. Return code 0 after Quit, 10 when no screen could be opened, 20 otherwise.

### 5.7 Build

| Item | Decision |
|---|---|
| Compiler | AmigaPorts `m68k-amigaos-gcc`, the prebuilt Linux tarball of its newest release (v16.2-rc28 on 2026-12-11, B §5.1; B01 looks up the newest), checked by its checksum, under `/workspace/arl-cache/m68k-amigaos-gcc/` |
| Flags | `-noixemul -m68020 -O2 -std=c99 -Wall -Wextra -Werror`, libnix. No tuning for 68040 or 68060 (compiler errors in rc28, B §5.1) |
| Headers | NDK, P96 and CyberGraphX headers come with the toolchain; none goes into the repository |
| Folder | `amiga/`: `Makefile`, `src/` (5.1), `scripts/` (`start`, `install`, `uninstall`, `README`), `slave/` (the generic slave, B12), `tests/unit/`, `tests/fixtures/`, `tests/e2e/` |
| `make arl` | `amiga/build/arl`, the AmigaOS program |
| `make test` | Host build with `-fsanitize=address,undefined`, runs the unit tests |
| `make shots` | Host build draws each screen from the fixture catalog into `amiga/build/shots/*.ppm`, to look at without an emulator |
| `make dist` | `amiga/dist/ARL/`: `arl`, the scripts, `README` |
| `make e2e` | The run in Amiberry (5.8); says what is missing and stops when the Workbench image or the ROM is not there |
| `make slave` | The generic slave: `build/slave/ARLDisk13.slave` and `ARLDisk31.slave` (B12, `amiga/slave/README`); `make dist` puts both into `dist/ARL/` |
| Rust side | `tools/check.sh` runs `make -C amiga test`. Packaging copies `amiga/dist/ARL/` into the package as `amiga/thea1200/ARL/` (R10); ARL on the PC copies it to the stick. A build of ARL without it prepares sticks without the front end and says so |

No built program is committed.

### 5.8 Tests

| Level | What | How |
|---|---|---|
| Unit, Linux | `Catalog`: the sample of `stick-catalog.md` 9 gives the expected values; each kind of damage gives its error; 1,000 seeded random corruptions of the sample never crash under the sanitizers; a 2.1 sample with longer records reads | `make test`, seconds |
| | `State`: round trip; a torn `state.dat` falls back to `state.new`; a bad checksum gives an empty state | |
| | `Library`: order of a node (All, categories, games); "Recently played" and Favourites from catalog and state; index letters; the path | |
| | `Launcher`: the command line; order of records; each check with a scripted file system; what follows each return code | With `run_fake` |
| | `Font`: wrap and "…" at given widths. Grid: focus moves, the window of rows, edges. `Input`: repeat and hold with a scripted clock | `display_memory`; no tests of pixel positions or wording |
| Both sides | The sample catalog and font are written by Rust tests and read by the C tests (`stick-catalog.md` 9) | |
| By eye | `make shots` after each UI task; the pictures go to `/workspace/arl-cache/screens/` | |
| End to end, local | Amiberry 8.5.0 with a temporary copy of the user's Workbench 3.1.1 image (`/workspace/arl-workbench/`, never committed, never copied into the repository), Picasso96 switched on, a folder as `DH2:` (B §5.2). The hook starts `arl`; keys through Amiberry's socket; screenshots. Checks: the grid appears; moves and Details work; Play starts a freely distributable WHDLoad game kept under `/workspace/arl-cache/fixtures/`; the quit key leads back to Details; `state.dat` has the start; Quit loads the Workbench | `make e2e`, only when a task asks (shared machine) |
| Smoke test, optional | AROS m68k (ships with Amiberry) with `cybergraphics.library`: the program starts and draws through the `cgx` backend. Says little about Workbench 3.1 (B §5.3), but needs no private files | B13 |
| Device | The checklist of B11, run by the user; `log.txt` comes back | |

## 6. Work for ARL on the PC

Each row is a task of section 7.

| # | Change | Notes |
|---|---|---|
| R01 | Catalog 2.0: writer, reference reader, the sample for the C tests | `stick-catalog.md` 2–6, 9. Category order and ranges, launch records, texts, picture packs with slots kept between preparations |
| R02 | Stick pictures: tile and cover as RGB565 with dither and corners on `bg`; category and "All" tiles with mosaic, name and count; ambient colour | `stick-catalog.md` 7; `arl-media` already makes thumbnails and generated covers |
| R03 | UI data: the five fonts, the two icon files and the shapes as `ARLF`; the new icon `play-off` | From `assets/fonts/` and the icon set; sample font for the C tests |
| R04 | WHDLoad for the stick: WHDLoad itself from ARL's fetched copy; quit key, Kickstart name and size from the slave's header (`arl-formats` reads slaves already); the Kickstart a record names is one of the THEA1200's own in `THEA1200/Kickstarts/` with its `.RTB` (from 2026-12-17: the user's ROMs never go on the stick, `decisions.md`) | WHDLoad never bundled with ARL (`decisions.md`); copied only to the user's stick |
| R05 | Preparation for ARL on the THEA1200: a choice of target in `StickPrep` (ARL, or the THEA1200's own menu as now); WHDLoad archives unpacked into drawers; names FAT and exFAT can hold, else the game cannot start with that reason; trees and tabs from the list of the Rust UI; launch records and reasons; descriptions and credits; favourites and recent ranks; `ARL/` with program, scripts, UI data, WHDLoad, Kickstarts. The ILBM encoder and its use in `arl-app` go | Existing drawers and their save games stay. Options written per record: `Preload NoWriteInfo SplashDelay=0` plus the game's own from the WHDLoad database |
| R06 | "Prepare stick for THEA1200" in the UI: target, summary with "Can't start on THEA1200 (n)" and the reasons, result page with the one-time steps of section 4 | `ux.md` 2.8 |
| R07 | State import: `state.dat` into the database at preparation (favourites; starts as plays; failed starts), then removed | Idempotent because the file goes; a failed launch record is not written again |
| R08 | Way 1 from disk images: find WHDLoad installs without data in the user's folders, match them to games, fill them from the user's disk images when the install copies files from AmigaDOS disks or takes plain disk images (51 % and 18 % of installs, B §1.3) | Installs that need RawDIC: later (needs 68k code, run in Amiberry on the PC) |
| R09 | Way 2: drawers with the generic slave and `Disk.1`…; Kickstart 1.3 or 3.1 by the game's model; disk key | After B12 |
| R10 | Packaging: the front end is built and put into ARL's packages; licence notes | After B10 |

The scripts `start`, `install` and `uninstall` (the hook and the `DEVS:` assigns for the Kickstarts, section 4) are files of `amiga/scripts/`, written and tried in B02; R05 copies them to the stick unchanged.

## 7. Work breakdown

Rules as in `architecture.md` 9: a task owns its files and changes no others; tests are part of it; it starts when its "Needs" are on `main`. B tasks are the Amiga side (C, in `amiga/`), R tasks the Rust side. Coding agents read `agents.md`, `code-style.md`, this document's sections named in their row, and `stick-catalog.md`.

**Version 1** = B01–B11, R01–R07 and R10: WHDLoad games the user has as installs. Floppy games come with R08 (installs filled from disks) and with B12 + R09 (generic slave); until then they are listed as "Can't start on THEA1200".

| # | Goal | Owns | Needs | Done when |
|---|---|---|---|---|
| B01 | Toolchain under `/workspace/arl-cache/`; `amiga/Makefile` with all targets; `base/`, `host/file_posix.c`, `sys/file_amiga.c`; `main.c` with arguments and `arl version`; test runner; the line in `tools/check.sh` | `amiga/Makefile`, `src/base/`, `src/main.c`, the two `file_*.c`, `tests/unit/base*` | – | `make arl` gives an AmigaOS program; `make test` passes with sanitizers; file swap-in is tested |
| B02 | Local run in Amiberry: temporary copy of the Workbench image with Picasso96 on, a stick folder, the scripts `start`, `install`, `uninstall`, keys and screenshots through the socket | `amiga/scripts/`, `amiga/tests/e2e/` | B01 | The hook starts `arl version` and its output is in the stick folder; a screenshot shows a 1280×720 Workbench in 16 bit; `uninstall` restores `S:User-Startup`; nothing private is in the repository |
| B03 | `Catalog` and `arl list` (5.1, 5.6) | `src/logic/catalog.c`, its tests | B01, R01 | Tests of 5.8 for `Catalog`; `arl list` prints the sample |
| B04 | `Display` with its four backends, `Canvas`, `Font`, `arl bench` (5.4) | `src/ui/display.c`, `canvas.c`, `font.c`, `src/sys/display_*.c`, `host/display_memory.c` | B01, R03; B02 for the run | Host: text and pictures drawn into the buffer, saved as a picture. In Amiberry: a test page in 16 bit and in 8 bit; `arl bench` logs copy and read times |
| B05 | `State` and `Library` (5.1, 3.7) | `src/logic/state.c`, `library.c`, tests | B03 | Tests of 5.8 for both |
| B06 | `Launcher`, `LaunchMethod`, `Runner` (3.3, 3.4) | `src/logic/launcher.c`, `src/sys/run_amiga.c`, `host/run_fake.c`, tests | B05 | Tests of 5.8 for `Launcher` |
| B07 | `Input`, `App` and the main loop, the stack of screens, widgets Panel, Dialog, Buttons, HintBar, the Message screen (2, 5.3) | `src/ui/input.c`, `app.c`, `src/sys/input_amiga.c`, `widget/{panel,dialog,buttons,hints}.c`, `screen/message.c` | B04 | Host: repeat and hold tests; `make shots` shows each message of 3.6. In Amiberry: a message page reacts to keys and mouse; idle, the task sleeps |
| B08 | `PictureCache`; Grid, Tabs, LocationLine with the Back button, Marquee; Library screen; View panel (1.1–1.3, 5.5) | `src/ui/cache.c`, `widget/{grid,tabs,location,marquee}.c`, `screen/{library,view}.c` | B05, B07, R02 | Host: grid tests; shots of top level, category, "All", a game that cannot start. Session is restored |
| B09 | TextBlock; Details, Reader, Menu panel, About, quit dialog (1.1, 1.2) | `widget/text.c`, `screen/{details,reader,menu,about}.c` | B05, B07 | Shots of Details for a game that starts, one that cannot, one whose last start failed; favourite changes state and star |
| B10 | Launch screen; giving back and taking back; results and failures in Details; state writes; the end-to-end test (3.3, 3.4, 5.8) | `screen/launch.c`, the launch parts of `app.c`, `tests/e2e/` cases | B02, B06, B08, B09 | `make e2e` passes all checks of 5.8; Play → WHDLoad and quit key → Details are within the budgets locally, numbers in the report |
| B11 | First run on the device: the user prepares the stick with a packaged ARL; the steps for the user, and a checklist for every "not verified" of sections 2 and 8 | `docs/research/thea1200-device-test.md` (the checklist and, later, the result) | B10, R06, R10 | The user has the steps; after the run, `log.txt` and the answers are in the document and section 8 is updated |
| B12 | The generic slave (3.2, way 2) | `amiga/slave/` | Research result (open points 5–7); B02 | A freely distributable disk image boots under it in Amiberry and the quit key returns |
| B13 | Optional: AROS smoke test | `amiga/tests/aros/` | B10 | The grid is drawn under AROS through `cgx` |

| # | Goal | Owns | Needs | Done when |
|---|---|---|---|---|
| R01 | Row R01 of section 6 | `arl-store/src/catalog.rs`, `amiga/tests/fixtures/catalog/` | – | Tests of `stick-catalog.md` 9 |
| R02 | Row R02 | `arl-media/src/rgb565.rs`, `category_tile.rs` | – | Tests: sizes, byte order, corners are `bg`, a category tile has four covers |
| R03 | Row R03 | `arl-media/src/arlf.rs`, `docs/design/icons/ui/play-off.svg`, `amiga/tests/fixtures/ui/` | – | Tests: a written font is read back; advances equal the rasteriser's; every icon number is filled |
| R04 | Row R04 | `arl-core/src/whdload_kit.rs`, additions to `arl-formats/src/slave.rs` | – | Tests with built slaves: quit key and Kickstart read; file names as WHDLoad expects. By hand in Amiberry: a Kickstart-emulation slave starts with the files as placed |
| R05 | Row R05 | `arl-core/src/stick_prep.rs` and a new `stick_prep/arl_target.rs`; the encoder line in `arl-app/src/main.rs`; removes `arl-media/src/ilbm.rs` | R01–R04 | Tests: the plan lists games that cannot start with reasons; a prepared folder reads back; a second preparation rewrites no unchanged picture; drawers with saves stay |
| R06 | Row R06 | Prepare-stick files of `arl-ui` | R05 | Headless tests: summary rows; result page shows the steps |
| R07 | Row R07 | `arl-store/src/stick_state.rs`, the import in `stick_prep` | R01 | Tests: favourites and starts arrive; a torn file is read as `stick-catalog.md` 8 says |
| R08 | Row R08 | `arl-core/src/whd_install.rs` | R04, R05 | Tests with built installs and disk images of both kinds; an install that needs RawDIC is passed over |
| R09 | Row R09 | Additions to `arl_target.rs` | B12, R05 | Tests: drawer content; by hand: starts on the local setup |
| R10 | Row R10 | `tools/package.py`, `packaging/` | B10 | A package holds `amiga/thea1200/ARL/arl`; a stick prepared from the package starts locally |

Order and what runs side by side:

```
Start      B01   R01  R02  R03  R04          (5 in parallel)
then       B02  B03  B04   R07               B03 needs R01, B04 needs R03
then       B05  B07        R05               B05 after B03, B07 after B04, R05 after R01–R04
then       B06  B08  B09   R06  R08          B08 and B09 need B05 and B07; B08 also R02
then       B10                               needs B02, B06, B08, B09
then       R10                               the package with the front end
then       B11                               also needs R06
when the research on floppy games through WHDLoad is in:   B12 → R09
any time after B10:                                        B13
```

The longest chain is B01 → B04 → B07 → B08 → B10 → R10 → B11. A first test on the device without graphics is possible after B03 (`arl list` on a stick with a catalog).

## 8. Open points

Probe 2 (B §7) asked whether a floppy change with a restart works on the device. That way is closed (3.1), so nothing waits for it; its `info.txt` (memory, libraries, monitor files) still answers points 1 to 3.

| # | Point | Settled by | Until then |
|---|---|---|---|
| 1 | Does the device's Workbench have `Picasso96API.library` or `cybergraphics.library`, and how fast are copies to its screen? (B §3: RGL's own driver, API not verified) | `log.txt` of the first run; probe 2's `info.txt` if the user has run it | All three backends are built; the slide adapts |
| 2 | Free memory when the hook runs, and the split of the preset's 10 MB | The same | The tile cache sizes itself; message under 4 MB |
| 3 | THEGAMEPAD in Workbench mode: CD32 pad through `lowlevel.library`? Which buttons? Is the library there? | B11 | Keyboard and mouse are complete; the pad table is one array |
| 4 | Does WHDLoad 20.1 start and return under RGL's RTG driver, and is closing ARL's screen before it enough? (B §2: not verified with RGL's driver) | B11 | Verified locally with Picasso96 only |
| 5 | The generic slave: which assembler builds it, which Kickstarts it supports, how disks are changed, whether it can add a quit on the pad | Settled by B12 (appendix A): vasm, Kickstart 1.3 and 3.1, F9 changes DF0:'s disk; no quit on the pad | – |
| 6 | How many of the user's floppy games each way covers | The same research | The numbers of 3.2 are from B §1.3 and §1.4 |
| 7 | Games with their own disk loader under the generic slave: do they end cleanly with the quit key, or hang before WHDLoad can catch it? | B12 | – |
| 8 | Automatic fetching of install archives needs Bert Jahn's permission; else the user downloads them in the browser | User | ARL uses installs in the user's folders (R08) |
| 9 | Leaving a game without the keyboard: WHDLoad has no quit on the pad. Candidates: a chord in ARL's generic slave; RGL's button mapping, if it applies in Workbench mode (B §2) | Research; B11 | The quit key on the THEA1200's keyboard |
| 10 | One quit key for all games through WHDLoad's `QuitKey` option (not checked in this design) instead of each slave's own (F10 for 283 of 416 in B §2's census) | R05, from WHDLoad's documentation | Details and the launch screen name the slave's key |
| 11 | WHDLoad's requesters on the Workbench screen with a pad only | B11 | Checks before the start keep them rare |
| 12 | Does `DH2:` come back when the stick is pulled and put in again? | B11 | The message offers Try again and names switching off and on |
| 13 | File names of WHDLoad installs through the device's folder mount: characters FAT refuses, upper and lower case | R05 by rule; B11 on the device | Such an install cannot start, with that reason |
| 14 | Does the Boot mode setting last, and how long does the device take from power-on to the hook? | B11 | Not ARL's time; 1.5 counts from the start of `arl` |
| 15 | RGL's WHDLoad package: its WHDLoad version, and whether its copy runs outside RGL's booter (A §8.7, B §10.7) | Not needed: ARL brings WHDLoad and Kickstarts | RGL's package is used for Kickstarts when it is on the stick |
| 16 | Tabs: settled by the user, Recent · Favourites · Genres · Folders · All · Browse by ▾; `trees.dat` carries order and words, Browse by as kind 4 (`stick-catalog.md` 6) | – | The front end shows what the catalog lists |

## Appendix A. Changes made while building

What the tasks of section 7 did differently from this design, or added to it.

| Task | Change | Why |
|---|---|---|
| B01 | The toolchain is in `/workspace/arl-cache/amiga-gcc/` (`current` → `16.2-rc28`), installed by `tools/amiga-toolchain.sh`. v16.2-rc28 is still the newest release on 2026-12-16; tarball SHA-256 `2aebb27d…6b36348`, as published on the release | One script for this machine, other machines and a later CI |
| B01 | The release's Linux programs need glibc 2.38; this machine has 2.36. The script points them at Debian 13's glibc in a folder of its own (patchelf) when the compiler does not run as it is | No system-wide install; building the toolchain takes 15–25 minutes |
| B01 | `src/cli.c` holds the commands without graphics (`version`, later `list`, `bench`); `main.c` only hands over to it | So the commands are tested on Linux; `main.c` is AmigaOS only (5.1) |
| B01 | `File` and the clock are picked when linking (`sys/` or `host/`), not through a table of functions | A build has exactly one of each; tests use real folders |
| B01 | `Mem` is an object, handed to whatever allocates, with a limit | No global state (5.2); tests make allocations fail on purpose |
| B01 | `base/clock.h` has `clock_open`/`clock_close`: the AmigaOS clock reads timer.device's E-clock | `clock_ms` needs the device base |
| B01 | The host build adds `-no-pie` | GCC 12's sanitizers otherwise loop on SEGV in about one start of three on this kernel |
| B01 | A unit test is any `void test_<name>(void)` at the start of a line in `tests/unit/*.c`; the Makefile lists them | No list to edit when a task adds tests |
| B02 | `make e2e` runs `tools/amiga-run.sh` (about 25 s): a preparation boot from a host folder with a higher boot priority switches Picasso96 on in the copy of the image (`Storage/Monitors/UAE` to `Devs/Monitors`), sets the Workbench to 1280×720 in 16 bit and runs `install`/`uninstall`; then the image boots as on the device. The test stick's `start` runs `arl version` into `DH2:e2e/version.txt` | Each run starts from the user's untouched image |
| B02 | Amiberry offers its RTG board only the host's screen modes, and headless SDL reports none: `tools/amiga-run-modes.c`, loaded with `LD_PRELOAD`, offers 1920×1080, 1280×720 and 1024×768 | Without it there is no 1280×720 mode in Amiberry |
| B02 | **For B04:** `BestModeID` of the image's Picasso96 40.42 answers 640×400 in 16 bit when asked for 1280×720 (with `BIDTAG_Nominal…` and with `BIDTAG_Desired…`). The front end should look the mode up itself (`NextDisplayInfo`, `DTAG_DIMS`: nominal 1280×720, depth in the order of 5.4), as `amiga/tests/e2e/wbmode.c` does. Not verified with RGL's driver | 5.4 names `BestModeID` |
| B02 | The scripts use no `Quit`: in a script started with `Execute` from another one, it ended the calling scripts too, which ended the Startup-Sequence before `LoadWB`. `start` ends with a command of return code 0, so lines after the hook in `S:User-Startup` still run | Found in the first run |
| B02 | `install` makes an empty `S:User-Startup` when there is none, so the backup `S:User-Startup.pre-arl` always exists; `uninstall` keeps the file as it was with ARL as `S:User-Startup.with-arl`, in case something else added lines after the install | Nothing the user or an installer added is lost |
| B03 | `Catalog` converts the records into C structs when it opens (`Game`, `Launch`, `Tree`, `Category`, game lists as native integers), with strings as pointers into `strings.dat` | Callers read fields, not bytes; one place checks |
| B03 | Order of the checks: header; every file at least as long as the header says (before anything is allocated by the header's counts); then the records | A damaged header is "damaged", not "not enough memory" |
| B03 | Damaged, beyond 5.6: a game index in `catgames.dat` beyond `games.dat`; a header with 65,535 or more trees or categories (2-byte indexes, `0xFFFF` is none); records shorter than 2.0's; picture packs of 2 GiB or more | `stick-catalog.md` does not say; these lists are what every view reads |
| B03 | Made none and counted (`bad_references`), beyond 5.6: a children range that does not follow its parent or holds a category that names another parent; a top range of a tree that holds a category with a parent or of another tree; a parent that does not come before its child; a category's tree index. So every walk down or up ends and visits a category once | Rule "parents come before their children" of `stick-catalog.md` 3, made checkable |
| B03 | Sanitized: bytes of `strings.dat` and of descriptions outside the printable ISO-8859-1 codes (and line feed, in descriptions) become `?`; a `section` outside `A`–`Z` becomes `#`; an unknown "returns" is "not tested" | The Amiga console reads 0x9B as a control sequence |
| B03 | Accepted: picture packs and `texts.dat` longer than the header says; files the header gives size 0 may be missing; the header file longer than 64 bytes | `stick-catalog.md` 3 allows growth by minor versions |
| B03 | `arl list [folder]` prints header, games with their launch records (including "returns"), trees with their categories as text; default folder `PROGDIR:catalog`. The output is the same on Linux and on the emulated 68020 (checked once by hand); `make e2e` runs it on the sample | Done-when of B03 |
| R01 | `trees.dat` has a kind 4 for the Browse by tab, so its word and place are catalog data too; launch records say whether the game returns to ARL (`decisions.md`) and how much memory the slave asks for; an empty range is first 0, count 0 (`stick-catalog.md` 3, 5, 6) | User: the tabs' order and words are catalog data; games that do not return stay startable |
| R02 | Pixels where only `bg` shows are `bg` undithered, 0x1083 | Corners match the screen's `bg` |
| R04 | Kickstarts are matched to slaves by size and WHDLoad's CRC16 (CRC-16/ARC of the decoded image), not by names. A file of `THEA1200/Kickstarts/` is used when it is the image; another image of that name there makes the record fail ("hidden"), as WHDLoad finds it first. ARL's files go to `ARL/devs/Kickstarts/` as the user has them (Amiga Forever's encoded with their `rom.key`), with the `.RTB` of ARL's fetch | Verified locally (Amiberry 8.5.0, the user's Workbench 3.1.1, WHDLoad 20.1): with `Assign DEVS: DH2:ARL/devs ADD`, a slave asking for Kickstart 1.3 (CRC16 $F9E3) got the encoded `kick34005.A500` with `rom.key` and `.RTB`, and WHDLoad returned 0; without the files it did not return (requester) |
| B04 | The screen and its window are opened in `sys/display_amiga.c` (`sys/display.h`), shared by the three backends. The mode is looked up in the display database (`NextDisplayInfo`): nominal 1280×720, available, depth in the order of 5.4; `BestModeID` is not used (B02) | One place for the screen; B02's finding |
| B04 | `p96` and `cgx` each have two ways of copying, lock and convert rows, or the system's pixel-array call (`cgx`: rows as 24-bit RGB through `WritePixelArray`, which takes no 16-bit source), and pick the faster at every open by copying a quarter of the buffer once each way (`display_pick_copy`; the whole buffer at first, which made the screen take 1.7 s to come back without the JIT, B06); `arl bench` times both | 5.4 left the choice to `arl bench`; a choice at open also fits RGL's driver, whose format is not known. In the user's image the 16-bit mode is `R5G6B5PC`, so locking means swapping bytes: the pixel array is about 3 times faster there |
| B04 | The user's Workbench image opens `cybergraphics.library` 41.4 (beside `Picasso96API.library` 2.300), so the `cgx` backend was tried there too (`arl bench cgx`) | B §3 said it has none |
| B04 | 8-bit colours: the 4 UI colours `bg`, `surface`, `surface-hi`, `line` exactly, then a cube of 6 × 7 × 6 (the 252 of 3.6); no dither. Greys get a slight tint from the 7 green levels | Fallback only |
| B04 | Masks blend with 5-bit alpha in one multiplication (at most 1 off per channel). Darkening is one rounded multiplication too: 13/32 of the page stays under a panel, 10/32 under a dialog (scrims of 59 % and 69 %). Darkening by shifts (B04 at first) tinted greys green | No division per pixel on a 68020 |
| B04 | Fill and picture rows are copied by loops of 32-bit moves: libnix's `memcpy` calls exec's `CopyMem`, which `arl bench` found several times slower for rows of this size under the JIT | Measured |
| B04 | `arl bench [p96\|cgx\|chunky8]` names a backend to use alone. It prints each line as it is measured, writes `log.txt` through `log_save` (`base/log.c`) and then shows a test page (colours, ramps, tiles with glow and ring, the five fonts with Latin-1 letters, both icon sizes, buttons, discs, corners) for 5 s. `tests/e2e/bench.sh` runs it with each backend and saves the test pages of 16 and 8 bit; `make e2e` runs every script of `tests/e2e/` | Done-when of B04 |
| B04 | The colours of `ux.md` 1.1, the margins and the numbers of icons and shapes are in `ui/look.h` | Shared by every file that draws |
| B04 | `Fonts` (eight files) are about 25 KB of glyph records: objects that hold them (`Bench`, later `App`) are allocated, never on the stack, which `ARL/start` sets to 32,000 bytes | A first run crashed with them on the stack |
| B04 | Amiberry runs the JIT only with cycle-exact off: `tests/e2e/bench.sh` passes `cachesize=16384 cycle_exact=false cpu_cycle_exact=false cpu_memory_cycle_exact=false` through the new `--conf` of `tools/amiga-run.sh` | Without them Amiberry logs "JIT and cycle-exact can't be enabled simultaneously" and runs without JIT |
| B05 | `Listener` (5.2) is in `base/listener.h`, with `Listeners`, the up to four observers of one object | Library, Launcher and the UI's objects share it |
| B05 | `State` keeps its game records by id (binary search); a record with id 0, or a second one with the same id, is dropped when the file is read. `state_open` takes the catalog's `created` and says whether the session fits; `unwritable` says that the last save failed, for "Can't save to the stick" (3.6) | Per-game lookups while lists are made; nothing else needs the file's `created` |
| B05 | Favourites and starts are changed through `Library` (`library_set_favourite`, `library_add_start`), which changes `State` and makes Favourites or "Recently played" anew when it shows them | The lists follow at once; a listener of `State` would call the Library's listeners from inside a listener call (5.2) |
| B05 | The focus is part of `Library`: the UI sets it, Back and the parts of the path put it on the tile the way down went through, found through the categories' parents (no stack). The top of a tree of categories has no "All" tile: the catalog has no slot for one | `ux.md` 2.1, 2.2 |
| B05 | Index letters: the sections of the view's games, none in "Recently played"; L / R go to the previous or next section, a letter key to its section or the next one | 1.4: titles A–Z, "Recently played" by last start |
| B05 | The session stores a focused "All" tile as the focused category = the category itself | `stick-catalog.md` 8 has no field for it |
| B05 | The Browse by list holds every tree but the one of kind 4 (`stick-catalog.md` 6), not only those without a tab (`ux.md` 2.3) | The catalog's rule |
| B05 | The front end makes no folders: `ARL/state/` must be on the stick (R05), else no state is saved | `base/file.h` has no call for it |
| R05 | `StickPrep` has a target: ARL on the THEA1200 (the default) or the THEA1200's own menu (the formats of `platforms.md` 1, as before). Only the ARL target writes the catalog and `ARL/`: a catalog where every game of the menu's files cannot start would hide the drawers of an earlier ARL preparation | Each target leaves the other's files alone |
| R05 | Reasons besides 3.5's table: "Floppy games need a WHDLoad install for now." (R08, R09 come later), an LZX install ("which ARL can't unpack"), install file names FAT or exFAT can't hold, WHDLoad's files for the Kickstart not fetched yet, files that can't be read. Games that are only online are not on the stick | Every game without a launch record stays listed with its reason (`decisions.md`) |
| R05 | Options are `Preload NoWriteInfo SplashDelay=0` alone: Amiberry's WHDLoad database names no option values per game (its `custom_fields` describe `Custom1`… without values). The slave is the first one the scan found in the install; the database's `slave_default` is not used yet | Open: options and slave choice per game from the database |
| R05 | A drawer's files that are on the stick stay as they are, also when the install has another version of the file; only missing files are written. An install that changed needs its drawer removed by hand | Saves a game wrote into its files must not be lost |
| R05 | The catalog's words and pictures come from the UI through `StickLook` (`architecture-types.md` K.73): `arl-core` does not depend on `arl-media`, so `arl-app` needs no encoder line. Trees: the tabs of `TreeId::TABS`, Browse by, then Years, Publishers, Players, Amiga model, Apps and demos as the Library's classifiers make them, then "Can't start on THEA1200". A category tile's mosaic shows its four best rated games | The Library's trees, words and order |
| R05 | The front end's files come from the package's `amiga/thea1200/ARL/` (R10), else from a build in the repository: `amiga/dist/ARL/`, else `amiga/build/arl` with `amiga/scripts/`. Without the program the summary says so and the stick gets the scripts alone. `ARL/state/` is made on the stick | B05: the front end makes no folders |
| R05 | "Returns" is "not tested" in every launch record; `Drawer::returns` in `stick_prep/arl_target.rs` is where R08's check in Amiberry (research step 5) plugs in | Step 5 belongs to R08 |
| R06 | Menu › Prepare stick for THEA1200 › the stick › "Prepare it for": ARL on the THEA1200, or the THEA1200's own menu › summary: games on the stick and how many can't start there, space needed and free, a note when WHDLoad or the program is missing, "Can't start on THEA1200 (n)" › each game with its reason; Start. The result is a dialog when the preparation ends: what the stick got and the steps that come once (Boot mode, `execute DH2:ARL/install`) | `ux.md` 2.8 |
| R07 | The import runs when the stick is prepared again, on the PC or Pi: the plan reads `state.dat` (else `state.new`) and the catalog it was written with; a game whose title there differs is left out (ids of a database built anew). After the new catalog is written the state files are removed and the library gets favourites and starts; starts are counted, not dated, so the last start is placed at the preparation's time and each one before it a second earlier | Once, also when the preparation is planned twice |
| R07 | A launch record that did not start on the device (result neither 0 nor 5) is remembered on the stick in `ARL/catalog/failed.txt` (game id, drawer, slave; for ARL on the PC only) and not written again; a game left without one gets "It did not start on the THEA1200." | The cache database is rebuilt on a schema change; the result belongs to this stick's drawer |
| B06 | The UI's part in a start is a listener of `Launcher` plus one call per pass of the main loop: `launcher_tick(launcher, clock_ms())`, and `launcher->due` keeps the loop at 20 ms while the launch screen stands. The listener hears `LAUNCH_SHOW` (push the launch screen), `LAUNCH_GIVE_BACK` (free everything of 3.3 step 5; WHDLoad runs once the listener returns) and `LAUNCH_TAKE_BACK` (take it all back, Details of the game with `launcher->result`) (`logic/launcher.h`) | One task, no threads (5.3); the logic does not call the UI (5.2); App (B07, B10) implements the listener |
| B06 | After a failed record the next one starts at once, without taking the screen back in between; the launch screen does not say "Trying the disk version" | A return and a new give-back would cost about as long as the budget of 1.5 |
| B06 | For a slave of structure version below 4, which has no `ws_keyexit`, the front end adds `QuitKey=89` (F10) to the catalog's options, unless they name a `QuitKey`; it reads the slave's header in its check anyway | User; the only option the front end adds (`stick-catalog.md` 5 says none) |
| B06 | A record whose slave name or options hold a character the Shell acts on (`` ` `` `;` `<` `>` `\|` `*`, and `"` in the slave name) fails its check like a missing file (`LAUNCH_BAD_RECORD`); a slave file without the id `WHDLOADS` counts as missing | WHDLoad runs through `SystemTags` and the Shell; catalog data is not trusted (5.2) |
| B06 | `Runner` is picked when linking, as `File` (B01): `runner_run(runner, drawer, program, arguments, &code)`. The AmigaOS one gives the Shell WHDLoad's full name (`NameFromLock`: the Shell has no `PROGDIR:`), sets the drawer as current directory and `NIL:` as input and output. The fake of the tests notes each run and answers with scripted codes (`host/run_fake.h`) | No table of functions for one implementation per build |
| B06 | Every start is counted and saved before WHDLoad runs, with result 0; after a failed record the state names the next one before it runs, and after the last return the result is saved. When WHDLoad cannot be run at all (`LAUNCH_NOT_RUN`) the result stays 0: the record is not at fault | 3.3 step 3; R07 does not write a record again that failed |
| B06 | `arl play <game id> [stick]` starts a game as Play does, without the launch screen, and prints the log with its times: `cli_play` (`cli.c`), which `main.c` gives a stand-in for App on AmigaOS: after the game it opens the screen again (B04's `display_open`) and copies a page to it. `make e2e` runs `tests/e2e/launch.sh` with it | An end-to-end check of the launcher, the screen included, before App exists (B10 then drives Play through the screens) |
| B06 | Verified locally (Amiberry 8.5.0, the user's Workbench 3.1.1, Kickstart 3.1, 68020, WHDLoad 20.1, Trap Runner): for a release its slave refuses, WHDLoad first shows its requester "The data/disk-files are damaged or it is an unsupported version" [Quit] [Make CoreDump] on the Workbench screen, and returns 109 only after Quit; the next record then started 16 ms later. So "at once" (3.4) follows the user's answer: keyboard (Left Amiga + V) or mouse; with a pad only it is open point 11. With Amiberry's JIT on, Trap Runner's splash stood about 30 s and the damaged release reached no requester within minutes; without the JIT all of it worked | `NoReq` stays unused (3.4). Whether the device's JIT does the same: B11 |
| B06 | Measured locally with `arl play`, JIT on (the A1200 preset of 1.5): Play → WHDLoad started 25 ms + 500 ms launch screen; WHDLoad's return → back 162 ms, of it 159 ms for the p96 screen. Without the JIT the screen took 1,734 ms, most of it in `display_open`, which copies the page twice to pick its way of copying: App could keep the way picked at start-up (B07, B10) | 1.5; on a host with a load average of 50 to 80 |
| B06 | `tools/amiga-run.sh` has key chords (`--key 66+34`) and `--until-screen rtg\|native`, which waits until the display shows the RTG screen (the Workbench's: WHDLoad's splash and requesters) or the native chipset's (the game) | Fixed waits failed on the busy machine, where the boot alone took over 60 s |
| B07 | `Input` reads the pad as numbers in the layout of `lowlevel.library`'s `ReadJoyPort`, so the button table (`pad_roles` in `ui/input.c`, one array) and the rules are tested on Linux. Port 1 is read on every pass; port 0 once at start and then only when it had a pad or joystick. A port of unknown type (Amiberry's joystick port reports 4) counts as none | 2: "the button table is one array" |
| B07 | A joystick can't be told from an empty port: the loop wakes 50 times a second only for 30 s after the joystick was used, else twice; a short push may wait up to 0.5 s for the next wake-up. A game controller keeps it at 50 | 1.5: idle 2 wake-ups a second |
| B07 | Hold A 700 ms = B for the keys of A, the pad's A and a joystick's fire; a mouse click acts on release where the pointer is, right click is B, without the hold rule. Letters and Ctrl+D / Ctrl+Q go by `keymap.library`'s character without qualifiers, so they follow the layout; the other keys by raw code. AmigaOS's key repeat is ignored; a key whose press was not seen does nothing (`input_reset` after a game: F10 still down) | 2 |
| B07 | Hints: pad glyphs for pad and joystick; key caps for the keyboard (Return, Esc, F4, Tab, F10, and "A–Z" for L / R, as letter keys jump); for the mouse its buttons for A and B, key caps for the rest. A click on a hint goes to the screen as that role | `ux.md` 5 |
| B07 | `ScreenKind`: input, draw, hints, tick, answer, darken; the struct's tag is `ArlScreen`, as AmigaOS has a `struct Screen`. A changed rectangle inside the top overlay draws the overlay alone; else the page, darkened, then the overlays | 5.4 |
| B07 | One dialog at a time, owned by `App`: `app_ask(app, asker, question, text)`, the answer goes to the asker's `answer` (or to App). "Details" is a last button that opens the technical text. The quit dialog ("Quit to Workbench?", Cancel focused) is `app_ask_quit` in App, for Ctrl+Q on every screen; the Menu panel (B09) calls it | B09's row named the quit dialog; Ctrl+Q is global |
| B07 | Panel: at the right, 400 wide, `surface`; Back button at the content's left (x 912) on the title line, title 45 to the right, rows of 43 from y 95, a note line under them ("Can't save to the stick"). Rows can be disabled (skipped), ticked, or open a list of their own | `ux.md` 2.13 |
| B07 | Message pages of 3.6 with the icon at 24 px (the ui/ files have no larger one, `ux.md` 2.10 asks 64). Until the Library page exists (B08), the first page after a sound catalog is `MESSAGE_GAMES` ("6 games on this stick."), set in `app_open_catalog`; B08 puts the Library there | B07 before B08 |
| B07 | `App` opens `Catalog`, `State` and `Library` (B05) and saves the session at Quit to Workbench. When ARL's fonts are missing it shows the message in a system requester (`EasyRequest`) and returns 20; without a mode of 1280×720 one line on the console and 10 | 3.6, 5.6 |
| B07 | `sys/system_amiga.c` (`sys/system.h`): the optional libraries, the requester, `Delay`, the free memory, out of `main.c`, whose includes of `proto/dos.h` and `intuition` clash with `Input` and the screens of `ui/` | Name clashes |
| B07 | The waits are a `timer.device` request (`UNIT_MICROHZ`) in `Wait` with the window's signal and Ctrl-C. After `AbortIO`/`WaitIO` the port's signal is cleared: left set, the next `Wait` returned at once and the loop spun (147,000 passes in 12 s in the first e2e run) | Found in Amiberry |
| B07 | `log.txt` gets the pad types and, at exit, "loop: n passes in t ms, i with nothing to do". `tests/e2e/ui.sh`: a damaged catalog's page in Amiberry; Right and Return change it, Esc does not; the pointer focuses "Quit to Workbench", a click quits; idle, the loop slept: 37 wake-ups with nothing to do in 12.1 s of emulated time, key releases, clicks and the pointer hiding included (the check allows 2 a second and 20 for those; the busy machine runs the emulation slower than real time). `tools/amiga-run.sh` has `--point X,Y,B` (Amiberry's absolute mouse, which needs `absolute_mouse=mousehack`): relative moves got lost on the busy machine | Done-when of B07 |
| B07 | `make shots UI=<folder>` draws each page of 3.6, the quit dialog, the two WHDLoad dialogs, and a panel with keyboard, pad and mouse hints into `build/shots/*.ppm` (`tests/shots/shots.c`); `UI` defaults to `/workspace/arl-cache/thea-ui`, ARL's ui files, as `tests/fixtures/ui` has one font only | 5.7 |
| B09 | Details, the Reader, About and the launch screen are full-screen screens pushed over the Library page, not pages in its place: `app_show_details(app, game)` (A on a game), Back pops; HOME pops and hands HOME to the page below (the Library puts the focus on the tab). The Menu panel is `app_open_menu(app, game)` (MENU on any page; `NONE32` without a game), the star `app_toggle_favourite(app, game)` (Ctrl+D, Details, Menu). These three are the Library's way in (B08) | The page below keeps its state; no screen knows another |
| B09 | Details' column: title in one or two lines, fact line, chips (model · chipset, players, disks or WHDLoad / CD / Hard file, NTSC, CD32 pad, Mouse), the description in the room of 6 lines whether it fills them or not, its credit right under the text, the action row, then the key line, the source line (the drawer's parts with "›", and "WHDLoad install", "… with your disk images" or "n disk images through ARL's WHDLoad slave") and the failure line with `error`. A two-line title moves all of it down by a line. Without a description there is no credit and the room stays empty | Play keeps its place from game to game (`ux.md` 2.5 places by fixed lines) |
| B09 | A description cut with "…" takes the focus (Up from the action row; a ring 3 thick, as a toggle in `ux.md` 1.5); A or a click on it opens the Reader. Up from it, or from the action row when nothing is cut, reaches the Back button | `ux.md` 2.13 |
| B09 | The key line and the "does not return" note follow the record that starts first: the one that ran last without error, else the first. A record without a quit key reads "Back to ARL: F10", the key B06 gives such slaves. A game that can't start has Favourite focused first, its reason under the disabled button, and neither key nor source line | B06's `QuitKey=89` |
| B09 | The favourite is saved at once (`state_save`); 3.7 names no time for it | The THEA1200 is switched off, not quit |
| B09 | Failure line: "Did not start: …" for the results of 3.4 and for what fails before WHDLoad runs: "the Kickstart file kick34005.A500 is not on this stick", "its slave Games/…/x.slave is not on this stick", "the game list names its files with characters ARL can't pass on", "it needs a newer ARL on the stick". Details shows the last start's failure whenever it opens (`launcher_last_result`). WHDLoad missing and WHDLoad not run are dialogs ("Prepare the stick again with ARL on a PC that is online."; the latter with "AmigaDOS error n when starting <WHDLoad>" under Details) | 3.4, 3.6 |
| B09 | A cover of another size than 224×280 or one that can't be read is a plate in `surface-hi` with the title, also on the launch screen. The sample's covers are 6×8 and its tiles 4×5, so `make shots` writes a copy of it with gradients of the real sizes and a long made-up description for Agony (`shots_catalog` in `tests/shots/shots.c`), which `tests/e2e/details.sh` uses too | The sample is the format's test, not a picture |
| B09 | Menu panel: title the game's (its first row is about it), "Menu" without a game; the favourite row stays open and changes its words and star; About is a page over the panel, Back returns to the panel; Quit to Workbench is App's dialog over the panel, Cancel returns to it; MENU closes the panel | `ux.md` 2.8, 2.13 |
| B09 | About: name, version and date of the front end, date and number of games of the game list, then the licences: ARL under the EUPL 1.2; WHDLoad by Bert Jahn (whdload.de), not part of ARL; Inter and Barlow Condensed with their copyright lines under the SIL OFL 1.1, its text in `ARL/ui`; descriptions from Wikipedia under CC BY-SA 4.0 with the licence's address, each naming its source under it | 1.1, `stick-catalog.md` 7, `amiga/scripts/README` |
| B09 | Reader: the column of 1000 units (667 px) centred, 20 lines; an empty line between paragraphs and the credit at the end; Up / Down by a line (held: repeat), L / R by 20 lines, the wheel by 3; "Page n of m" at the top right; Up at the top reaches the Back button | `ux.md` 2.5 |
| B09 | The launch hooks of B06 (B10's row, done here): `LAUNCH_SHOW` pushes the launch screen (cover, title, key line or the note, 0.5 s or 2 s); `LAUNCH_GIVE_BACK` saves the log, then `app_give_back` frees Details' cover, the screen with its window and back buffer, and the fonts; `LAUNCH_TAKE_BACK` calls `app_take_back` (the same function opens fonts and screen at start, 5.5), pops the launch screen, forgets held keys, reads the cover again, shows the result, draws and copies the whole screen, then logs "Details complete n ms after WHDLoad returned" and saves the log. If fonts or screen can't be opened again, ARL ends and the Workbench loads. Ctrl+Q does not ask while the launch screen stands. The tile cache (B08) belongs in the same two functions | 3.3 steps 4–7 |
| B09 | Session: when ARL quits with Details open, the session says Details of that game; at start a session on Details (also the one `launcher_play` writes before a game, so after a crash) opens Details over the first page | 3.7; 3.3 step 3 |
| B09 | `base/date.c`: the date of the Amiga's clock, out of `cli.c`, for About too | One copy |
| B09 | Not run: `tests/e2e/details.sh` (Details of Agony from the session, Up, Reader, Esc; with Trap Runner as Agony's install Play, F10, back on Details; Ctrl+Q) was written while the machine was not to be loaded, and has not run. "Quit key → Details complete" is an estimate: B06 measured 162 ms from WHDLoad's return to the p96 screen in Amiberry with the JIT; on top come the fonts (about 385 KB) and the cover (125 KB) read again and one full page drawn and copied (B04: page 10 ms, copy 3.4 ms), so about 0.2 s in Amiberry and, at an assumed 2–5 MB/s from the stick, 0.3–0.45 s on the device. Without the JIT the screen alone took 1.7 s (B06), because `display_open` picks its way of copying anew; keeping the one picked at start would remove most of it | User, 2026-12-16: no emulator runs on the shared machine |
| B08 | `PictureCache` (`ui/cache.c`): `cache_open` opens `tiles.dat`; `cache_take_back` allocates the tiles one by one (no 3.3 MB block), as many as fit into the free memory at start less what ARL uses and 1 MB, at most 64; `cache_give_back` frees them. Both are in `app_take_back` and `app_give_back`; the wanted slots stay wanted and are read again after a game. Under 28 tiles at start: "Not enough memory"; after a game: plates, and a line in the log | 1.5, 5.5 |
| B08 | Which tile goes: the grid gives the slots in the order to read them (rows shown, the row in the direction of the last move, then two rows either way: 49 at most); a tile no longer wanted goes first, the one wanted longest ago, else the one wanted last in the list; a slot is read only while a tile held is wanted less. This is 5.5's "farthest from the focused row", kept as a place in a list | No rows in the cache |
| B08 | A slot beyond the pack, a read that fails and a game or category without a slot: a plate with the title. A read that fails while `catalog.hdr` is gone: the message "The stick can't be read". A pack of another size than 144×180 (the sample's 4×5) is drawn centred on the plate | 3.6; the sample |
| B08 | Plates have corners of radius 8 (`shapes.fnt` has no 4); the `play-off` badge is a disc 28 (shape 14) in `bg`, not `bg` at 88 %. The glow has the game's ambient colour; categories, "All" tiles and ambient 0: `text-faint` | 1.3 |
| B08 | Grid: a view that opens on a tile of row r shows from row r − 1 (the focused row second). Down into a shorter last row: its last tile. Pointing at the row that peeks does nothing, a click on it focuses it (it scrolls in) without opening. The wheel moves the focus a row per notch | ux.md 2.1 |
| B08 | Slide: `out-cubic` over 120 ms on the input clock; a scroll during a slide goes on from where the rows are (at most two rows away); a frame more than 40 ms after the last, or a held direction, is a cut. While it runs or tiles are wanted, `app_busy` keeps the loop at 20 ms (`App.animating`, `cache_busy`) | 1.3, 5.3 |
| B08 | Top bar: one widget for the tabs and Menu (three dots at x 1173). Tabs that don't fit 16 before Menu go, the last first; Browse by stays. Up from the first row: the leftmost item of the location line over the tile, else the top bar item whose middle is nearest | ux.md 2.1 |
| B08 | Location line: at most 10 parts; levels above those go into the "…". The View panel lists the tree names alone, the current one ticked: B07's panel rows have no counts, and there are no tree icons | ux.md 2.3 |
| B08 | Marquee: an "All" tile shows "All" and "n games"; a category without sub-categories "n games". It marks only the width of its old and new text: marked across the screen, it was joined with the glow of a first-row tile into a band, 370,000 pixels copied per focus move instead of 108,000 | Measured on the host |
| B08 | Empty views: Favourites and Recently played with the texts of 1.1, others "No games here"; the focus goes to the tree's tab. Ctrl+D in the Library is `app_toggle_favourite` of the focused game | 1.1 |
| B08 | The session is also written when the focus has rested 5 s elsewhere (the Library's tick), besides at Quit. App draws the first page in `app_open`, not after the loop's first wait. `log.txt`: "first page shown", "library: tiles shown" (start), and at exit per kind "time: focus moves / row scrolls as a cut / slide frames / pages opened: count, average and most from input to pixels copied", "tiles after opening", and "tiles: n read, average, most; slides, frames, cut" | 1.5, 3.7 |
| B08 | `display_reopen` (`ui/display.c`): after a game the screen opens with the kind and the way of copying it had, without measuring them again (B06: 1.7 s without the JIT); `app_take_back` uses it after the first open | B06, B09 |
| B08 | The placeholder page "6 games on this stick" (`MESSAGE_GAMES`) is gone. `make shots CATALOG=<folder>` draws the Library (top level, a game that can't start, a slide half way, scrolled, a tree of categories, a category, its "All", the location line and the tabs with the focus, Browse by); a catalog whose tiles are 144×180 is used as it is | 5.7 |
| B08 | Not run: `tests/e2e/library.sh` (boots to the Library from the sample, or `$ARL_CATALOG`; Tab, Left, Return to Genres; Return into a genre; Esc back to the same picture; F4, Years; Ctrl+Q; `state.dat` names Years) was written while the machine was not to be loaded. The shots were checked from a catalog of 61 games with ARL's generated covers and category tiles (written with `arl-store` and `arl-media`). Measured on the host, pixels copied: focus move 108,664; row scroll 692,480 (a cut, and each slide frame 634,880); a page opened 735,233 plus 3 tiles read; first page 921,600. B04's `arl bench` in Amiberry with the JIT took 2.0 ms for a focus move of 172,000 pixels, 6.4 ms for a row scroll of 635,000, 9.6 ms for a page of 921,600 and 0.2 ms per tile read, so these are estimates, far under 20, 60 and 100 ms; start-up to the first page about 0.2 s (B07: screen open after 196 ms), tiles 7 passes later. Not measured on the device or without the JIT | User, 2026-12-16: no emulator runs on the shared machine |
| R10 | Every package holds the front end in `amiga/thea1200/ARL/` of its tree, where R05 looks first (`ArlPart::front_end` with `Install::root`; on macOS `Contents/Resources`). `tools/package.py` does not build it: it copies the files of `make -C amiga dist` (`amiga/dist/ARL/`, or `--amiga <folder>`) with mode 644 and stops when `arl` is missing. In the workflow one job on Ubuntu 24.04 (glibc 2.39, no private glibc) builds it, with the unpacked toolchain cached by its release (`actions/cache`); each package job waits for it and downloads its artifact into `amiga/dist/ARL/` | The toolchain is installed once instead of seven times; the AmigaOS program is the same for every package |
| R10 | Licences: a link map of one build shows libnix's start-up code (`ncrt0.o`), C library and library stubs (`libnix`, `libnix20`, `libnixmain`, `libstubs`) and two division routines of libgcc; no `libamiga.a` member, no `libm`. libnix is public domain (its README at the toolchain's commit `6bf33dd`; the linked sources carry no other notice); libgcc is GPL-3.0 with the GCC Runtime Library Exception 3.1, which sets no condition for a program compiled by GCC. So neither asks for anything; `licences/THEA1200.txt` names both and `THIRD-PARTY.txt` lists them. libnix's `libm` (fdlibm, with Sun's notice) would need its notice if the front end ever links it | R10 row: licence notes |
| R10 | `make shots` and the e2e scripts take ARL's ui files from `build/ui` (`UI`, `ARL_UI` still name another folder): `make build/ui` writes them with `cargo run -p arl-media --example stick_ui`, from `assets/` through `Arlf::ui` as stick preparation does, byte for byte the files of the earlier helper | The shots are made from the repository alone; before, a helper outside it wrote `/workspace/arl-cache/thea-ui` (B07) |
| R10 | Not run: "a stick prepared from the package starts locally" (Done-when), and the workflow; the tree was staged here with the front end and the licence files | User, 2026-12-16: no emulator runs on the shared machine; the user starts the workflow |
| B11 | `log.txt` is no longer simply written anew: at start `log_keep_previous` (`base/log.c`) first renames the last run's `log.txt` to `log-previous.txt`, replacing an older one (or a `log.new` left without `log.txt` by a cut-off save). `file_rename` in `base/file.h`: `Rename` on AmigaOS, after deleting the target | A user who restarts the THEA1200, e.g. after a game that doesn't return, keeps the log of the run to report; two files at most, so the stick never fills |
| Quit key | Every start gets `QuitKey=89` (F10), for slaves of every structure version; a `QuitKey` in the catalog's options (`QuitKey=n` or `QuitKey n`) is left out. Details and the launch screen say "Back to ARL: F10" for every game; the catalog's quit key is no longer shown. Replaces B06's rule and settles open point 10 | User, 2026-12-17: "One button for all games". WHDLoad writes the option over `ws_keyexit` and checks it on each interrupt when the VBR is moved (`whdload.doc`); Cybernetix's slave quits with `*` on the keypad, so F10 did nothing on the device |
| Failed starts | WHDLoad's return code 0 within 1.5 s of its start (`LAUNCH_AT_ONCE_MS`) is a start that failed (`LAUNCH_AT_ONCE`): the next record runs, as after an error, and the state stores result 1 (`stick-catalog.md` 8, state 1.1), which R07 counts as failed. Code 5 (Esc in the splash window) stays fine however soon | User, 2026-12-17: Cannon Soccer and Chrome came back with 0 after 795 and 697 ms on the device |
| Failed starts | WHDLoad's output goes to `T:arl-whdload.txt` instead of `NIL:`; after each run the launcher keeps its last line (`said`, sanitized) and the number after a `#` in it as the AmigaDOS error ("DOS-Error #219 (seek failure)", B §2), logs both and stores the error in state.dat (bytes 13–14). Whether WHDLoad writes anything there without `NoReq` is not verified: its requesters write nothing. `NoReq` stays off (B §2's endless loop) | Das Boot's "DOS error" number was not known after the device run |
| Failed starts | Details shows the failure directly below Play and Favourite, then the key line or the note of a game that does not return, then the source line; before, the failure came last. Reasons by code: 100 + WHDLoad's `TDREASON` (`whdload.i` of the developer package: 101 a file could not be read, 102 written, 106 a folder, 107 a disk image, 110 Kickstart emulation, 111 68020, 112 AGA, 113 NTSC, 114 PAL, 127 delete, 143 the install's own message), 10 "WHDLoad stopped before the game ran", 20 memory, 109 version; with the AmigaDOS error and its meaning when known ("(AmigaDOS error 205: not found)") | User, 2026-12-17: start information directly below the [Play] button |
| Failed starts | `Runner` gives how long the run took (`took`) and writes the program's output to a file; the fake runner takes scripted times (default a minute) and output | The rule above needs the time; tests need both |
| Kickstarts | The front end uses only the THEA1200's own Kickstarts: `ARL/start` adds `DH2:THEA1200` to `DEVS:` (WHDLoad looks in `DEVS:Kickstarts/`; verified locally through the multi-assign, B §2) and no longer `DH2:ARL/devs`. A missing Kickstart has its own reason below Play: no `THEA1200/Kickstarts` on the stick at all (`LAUNCH_NO_KICKSTARTS`), the file not there, there with another size (`LAUNCH_OTHER_KICKSTART`), or no `.RTB` beside it (`LAUNCH_NO_RTB`); the log names whether `THEA1200/Kickstarts` was found | Amiga Forever's licence does not allow its ROMs on the THEA1200 (Cloanto KB 13-122, `docs/research/thea1200-empty-stick.md`); the device fills `THEA1200/Kickstarts` itself |
| Method 2 | `METHOD_ARCHIVE` (`stick-catalog.md` 5, 2.1): the C reader takes `archive`, `unpacked` and `saves` from records of 48 bytes or more. Checks at Play, before anything is counted: WHDLoad, `C:LhA` (looked for once; Amiga Forever's Workbench 3.1, which the THEA1200's System disk is, has LhA 2.15 in `C/`, seen in the user's `workbench-311.hdf`), Shell characters in archive, drawer, slave, saves and options, the archive on the stick, the Kickstart as for method 1, and memory: free memory plus what the UI gives back before the game (`launcher->spare`, the bytes App's take-back allocated: fonts, screen, tiles) must hold `unpacked` + 1/16 for RAM:'s own blocks + `memory` + 256 KB for WHDLoad (`LAUNCH_NO_ROOM`, "it needs 3.4 MB of memory, 2.1 MB are free"; the 1/16 and 256 KB are assumptions) | Spec steps 1–4 |
| Method 2 | Unpacking runs beside ARL, while the launch screen stands: on `LAUNCH_SHOW` App gives back its tiles, then the launcher writes the script `T:arl-unpack` (`FailAt 21`; `Delete "RAM:ARL-Game" ALL QUIET FORCE`; `C:LhA -m -n x "<stick>/<archive>" "RAM:ARL-Game/"`; `Echo >"T:arl-unpack.done" $RC`) and starts `C:Execute` on it with `SystemTags(SYS_Asynch)` (`runner_start`). Each pass of the loop looks for the done file; meanwhile the memory RAM: took (`AvailMem` at the start less now, at most `unpacked`) is the progress (`LAUNCH_PROGRESS`), shown as "Unpacking 0.6 of 1.2 MB" and a bar under the key line. The game starts once the launch screen has stood its 500 ms and LhA is done; ARL stops waiting after 20 s + 1 s per 100 KB. Then the slave is checked in `RAM:ARL-Game/<drawer>`; WHDLoad runs there with `QuitKey=89 SavePath="<stick>/ARL/saves/"`, the stick by its full name (`file_full_name`, as `PROGDIR:` means WHDLoad's folder in its own process); afterwards `C:Delete "RAM:ARL-Game" ALL QUIET FORCE`. A failed unpack (LhA's code not 0, `LAUNCH_NOT_UNPACKED`) or a missing slave (`LAUNCH_NO_SLAVE`) is a failed start (state results 2 and 3) and the next record runs; a later record's archive is unpacked while ARL waits, without a screen | User: progress on the launch screen; `C:LhA` as the user asked. WHDLoad's `Data/K` with `WHDLoad.VFS` was not used: the slave must be a file, and an archive's root is the install's drawer, not its data folder (opt.html, `Data/K`) |
| Method 2 | Not verified (no emulator runs): `$RC` in an `Execute` script after LhA, `SystemTags` with `SYS_Asynch` (the NDK's `dos/dostags.h`: "run asynch, close input/output on exit", which `runner_start` follows), LhA 2.15's options `-m` (no queries) and `-n` (no byte progress) as its guide describes them, how much RAM: takes beyond the files, and the time LhA takes on the device | Machine rule of 2026-12-17 |
| Device timings | Fonts (eight files, about 385 KB) are opened once at start and Details' cover (125 KB) stays while a game runs: the way back reads nothing from the stick (before: both read again on every return). About 0.5 MB more is held during a game; a game from an archive does not count on it (`launcher->spare` is what App's take-back allocated: screen and tiles) | Device log: the first return took 1,022 ms (budget 1 s) |
| Device timings | `PictureCache` reads up to `CACHE_RUN` (3) slots that follow one another in the pack and in the wanted list with one read into a run buffer of 3 tiles (allocated when the budget has room for it), then copies them into their tiles. On a first preparation the pack's slots follow the catalog's title order, so rows of All, of a letter folder and of a category's own games in title order come in a third of the requests; "Recently played" and Favourites, whose slots lie anywhere in the pack, do not gain | Device log: the first tiles after preparing took 3,056 ms (budget 1.5 s), 674 ms the next time |
| Device timings | The PC writes the tiles a start reads first at the front of `tiles.dat`, in the order `grid_want` reads them: the session's view around its focus, then the first five rows of Recently played, Favourites and All (`stick-catalog.md` 7). Without `state.dat`, as after every preparation, the front end opens All games, whose first rows now come in runs of 3; so do Recently played and Favourites. The format is unchanged | Device log: the first tiles after preparing took 3,056 ms; C agent's proposal above |
| Device timings | `log.txt`: "library: tiles shown" now gives the tiles read, the reads of the file, their milliseconds and the longest; "Details complete" splits into the screen with the tiles' memory and the page; the summary at exit counts reads besides tiles | So the next device run shows which part is cold |
| Way out | The note of a game that does not return reads "To leave this game, hold HOME on the side of the THEA1200 for 2 s, then restart Workbench." (`LAUNCH_NOTE`, `stick-catalog.md` 5): the case's button ends the Workbench session without pad or power switch, and the hook starts ARL again | RGL's page "Using Workbench on THEA1200"; `thea1200-route-b.md` 11.3. The user switched off after two games because F10 did nothing and the pad is broken |
| JIT | With `C:prefs` of RGL's THEA1200-tools (the user installs them; ARL does not ship them) the JIT is off while a game runs: before the first game of a run `prefs get cpu_jit` (the last word of its answer, one of `off`, `cpuonly`, `cpufpu`, the choices its usage text names), then per Play `prefs set cpu_jit off` after the screen is given back and the old value once WHDLoad returned, both skipped when it was off already. An answer not understood: off for the game and left off, the device's default as far as known. Without `C:prefs` nothing changes; `log.txt` says which at start and logs each call with its code and time (`launcher_set_jit`). Always off, not per game: a per-game choice would need a field in the launch record, so a new catalog version. Unit test `test_launcher_switches_the_jit_off_for_games` | `thea1200-route-b.md` 11.4: the JIT is a likely cause of the hangs on the device; Amiberry's own WHDLoad starts run without it |
| B12 | `amiga/slave/ARLDisk.asm`, one source for both variants (`KICK31` defined for 3.1): WHDLoad's `kick13.s` or `kick31.s` with `DISKSONBOOT`, one write-protected drive, `slv_keyexit` F10, plus the Amiga 1200's AGA modes (`INITAGA`) in the 3.1 variant. `ws_kickname` 34005.a500, or the 3.1 table (A600 40.063, A1200 and A4000 40.068) | The research's slaves (`thea1200-route-b.md` 1.3) with one source; `INITAGA` because an A1200's Kickstart starts with AGA on (not tried) |
| B12 | Several disks: F9 (`$58`) puts the next image into DF0:, after the last the first again (`_cb_keyboard` calls the emulation's `_trd_changedisk`). The images are those named by WHDLoad's option `Custom`, read in `_bootearly` through `resload_GetCustom`: a disk image, or an `.m3u` playlist (one name per line, relative to it; up to 32) loaded with `resload_LoadFile`. F9 works while the game lets the system's keyboard interrupt run | One drive as on most Amigas; games that use a second drive ask for the disk in DF0: too |
| B12 | The emulation reads disk n through `resload_DiskLoad`, which knows only `Disk.<n>`: `make slave` copies `kick13.s`/`kick31.s` with that one call replaced by `bsr _arl_diskload` (sed, checked to match once), which reads image n by its name with `resload_LoadFileOffset`; without `Custom` it calls `resload_DiskLoad` as before. 4,852 and 5,016 bytes with the buffers | The user: no second copy of a game on the stick, so the slave reads the Carousel's `.adf`/`.m3u` where they are (WHDLoad's `Data`) |
| B12 | Quit: F10 from the slave and `QuitKey=89` from the front end; an NMI also ends WHDLoad (no `NoAutoVec`). No quit of its own in the vertical blank: the research's try did not run (`thea1200-route-b.md` 1.3) | WHDLoad's defaults |
| B12 | WHDLoad's developer package is not in the repository: `make slave` fetches `WHDLoad_dev.lha` (20.1) from `http://archive.whdload.de/` once into `build/whdload/` and checks its SHA-256; it needs `lha` (lhasa, installed in the workflow's THEA1200 job) and the toolchain's `vasmm68k_mot`. `kick13.s`/`kick31.s` are public domain, `whdload.i`/`whdmacros.i` name no licence (`amiga/slave/README`) | Only what is freely redistributable goes into the repository; that server has no https |
| B12 | Not run: "a freely distributable disk image boots under it in Amiberry and the quit key returns" (Done-when), and the F9 disk change. The research ran the same configuration without the F9 code and `INITAGA` (6 of 16 returned) | User, 2026-12-17: no emulator runs on the shared machine |
| Pointer | A key without a role hides the pointer too (`input_raw`), as 2 says: "on any key or pad input" | Leftover of B07 (`TODO.md` 6) |
| `arl bench` | Writes `ARL/state/bench.txt` (`log_save_as`, `base/log.c`) instead of `log.txt`, so the last run's log stays for the user to send; `tests/e2e/bench.sh` waits for and renames `bench.txt` | Leftover of B04 |
| Slides | No tiles are read while a slide runs (`app_step`: not while `animating`); the rows ahead were read before. Between a slide's frames the loop waits 20 ms less the last pass's work (`app_run`), so frames come every 20 ms unless the work takes longer | The final emulator run: slides always became cuts (a frame more than 40 ms after the last), partly because a frame also read up to 3 tiles. Not measured since (no emulator runs) |
| R09 | A floppy game without an install filled with its disks (R08) gets a launch record of method 3 (`stick-catalog.md` 5): `ARL/ARLDisk13.slave` or `ARLDisk31.slave`, WHDLoad's data folder at the folder of the Carousel's `.adf` or `.m3u`, `Custom="<that file>"`, "made from" 2, the disks' number, disk key F9 for several, the Kickstart among the THEA1200's own, returns not tested. A game with a filled install has that alone: its disks are in the install's archive, nowhere else. A file at the stick root, or names with a character the front end refuses, give no record. Archives of the slave with the disks that R09's first version wrote below `ARL/floppies/` are removed (its `.lha` files and the folders left empty) | User, 2026-12-17: each game once on the stick |
| Method 3 | The front end knows `METHOD_DISKS`: the checks of method 1 for drawer and slave, the Kickstart, and the folder of field 36 (no Shell characters, must exist); it adds `Data="<stick><folder>"` after the quit key, as it adds `SavePath` for an archive; nothing is unpacked. Unit test `test_launcher_starts_disk_images_with_the_generic_slave` | Small: one method in the table |
| R09 | The 3.1 variant for a machine with Kickstart 2 or later or AGA, and for a first disk with FFS or a later DOS type, which Kickstart 1.3 can't boot; else 1.3. Plain double-density images only (ADF, DMS, ADZ; 80–84 cylinders) | Nightshade (FFS) did not boot under 1.3 in the research |
| R09 | Which floppy games: by default those whose first disk has an AmigaDOS bootblock and root block (`PrepFloppies::DosDisks`), all with `PrepFloppies::All` (`StickPrep::floppies`: the summary's row "Floppy games for ARL" and `arl prepare-stick --floppies dos|all`, K.83; `decisions.md`). Without either way the reason is the filled install's, else "Floppy games with their own loader: the Carousel starts them" for a disk without AmigaDOS file system, else "Floppy games without a WHDLoad install" | R09 added no UI words; the row, the option and the reason followed (`TODO.md` 4) |
| R09 | Not run: "by hand: starts on the local setup" (Done-when) | User, 2026-12-17: no emulator runs on the shared machine |

