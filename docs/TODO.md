# TODO

Open work, most important first. Paused on 2026-12-17; resumed on 2026-12-17 at 17:00 UTC with a hard stop at 23:54 UTC.

## 1. Command line: prepare a THEA1200 stick (top priority)

A command the user can run in a terminal, e.g. `arl prepare-stick [--stick <mount point>]`:

- With `--stick <mount point>` (the stick's root): prepare everything for ARL on the THEA1200 at once, the same as the UI's "Prepare stick for THEA1200 › ARL on the THEA1200", with progress and the result printed.
- Without it: a small terminal app lists the USB sticks it detects and lets the user pick one, then prepares it.
- No stick found: say so, tell the user to plug in a stick or to give `--stick <mount point>`, and quit.
- It uses the library, game folders and ROM folder the user chose in ARL's settings.
- It shows the same stick state, scan state and real progress as the GUI (see item 2: percentage, current step, time elapsed and time left).

**Done (2026-12-17).** `arl prepare-stick [--stick <mount point>]` follows `ux.md` 2.17: the list of plugged-in sticks with what each is prepared for and its scan state, a number to pick one (`--stick` prepares at once, also a card reader the system does not report as USB), the scans of the game folders and sticks in use, the look and the preparation for Both with a progress line (percentage, step, time so far, time left; rewritten in place on a terminal), then the result page of 2.16 with the reasons grouped, the left-out titles in `<data>/prepare/<label>-left-out.txt` and the steps on the THEA1200 from `PrepResult::hook`. Ctrl+C stops (exit 130); exit codes 0–5 as in 2.17. The progress and state model it shows is in `arl-core` for the window too (item 2; `architecture-types.md` K.74): `Stage` with `Job::elapsed()`/`left()`, `StickContent`/`PreparedFor` with ARL's note per stick, `ScanState` by `Sources::scan_state`/`folder_scan`. Left:
- Exit code 6 (ARL is open) is not built: the tool and an open ARL would share the database without knowing of each other.
- The percentage counts bytes (pictures as their bytes), not the steps weighted by their expected time; `GettingWhdload` and `Finishing` are never sent (WHDLoad is not fetched by the preparation; writes are not flushed to the stick in portions).
- A scan that was cancelled shows as the scan before it, not as "Scan not finished"; "Not plugged in" for a chosen stick that is out is not modelled.
- Tried on a fake stick (`ARL_VOLUMES`) with synthetic floppy games, also in a pseudo-terminal and with Ctrl+C; not yet on a real stick.

**One stick for both (user's question, 2026-12-17).** Done on the PC side (2026-12-17, catalog 2.1): "Both" is the default target, in the GUI and for the terminal tool (`PrepTarget::default()`). Each game is on the stick once, in the Carousel's format (`.lha`, `.adf`, `.m3u` with its disks, `.iso`, cue sheet, `.hdf`) in `Games/`, `Programs/`, `Demos/` by letter or genre; ARL's catalog points at the same files, a WHDLoad game as launch method 2 (its `.lha`, the drawer and slave in it, unpacked to `RAM:` at Play, saves via WHDLoad's `SavePath` in `ARL/saves`). Games already on the stick stay where they are; ARL's files stay under `ARL/`. "ARL on the THEA1200" alone and "THEA1200 Carousel" alone remain. Sticks prepared before keep their unpacked drawers: ARL never deletes them, and the summary says "WHDLoad drawers on the stick that ARL no longer uses: n (size). They stay, with any saves in them; delete them yourself once you don't need them." Left:
- The front end's method 2 (unpacking to `RAM:`, `SavePath`): done (2026-12-17). It unpacks the `.lha` with the Workbench's `C:LhA` into `RAM:ARL-Game` while the launch screen shows "Unpacking 0.6 of 1.2 MB" with a bar, checks the memory first (reason below Play when it won't fit), runs WHDLoad there with `SavePath` on the stick and deletes the folder afterwards (`thea1200-frontend.md` A, method 2). The device must show the unpacking time on its 68020 and that LhA, the script and the asynchronous start work as their docs say.
- WHDLoad installs the user has as folders or LZX archives on the PC can't go on the stick (the Carousel loads only `.lha`, and ARL writes no LhA archives); they are listed as left out.
- Not verified: whether the Carousel ignores or lists the `ARL/` folder at the stick's root.
- The summary of `ux.md` 2.16 (target as its first row, reasons grouped) is not built yet; the Menu still has the "Prepare it for" page, now with the three targets.

**Only games that can start (user decision, 2026-12-17).** Done on the PC side (2026-12-17): the catalog holds only games ARL can start; the plan's `cannot_start` lists the others with their reasons (with Both they are on the stick for the Carousel only, "Carousel only (n)" in the summary), `impossible` the games that stay off the stick. No "Can't start" tree or reasons are written any more; the front end's badge and tree are unused (C side). Games that failed on the device (a WHDLoad error, or an early return the front end records as failed) are left out at the next preparation.

**No typed install step (done 2026-12-17).** When the stick holds the THEA1200's System disk (`thea1200_system.vhd`), preparing it for ARL now writes the start hook from the PC: `arl_formats::amiga_disk` reads and changes the dynamic VHD, its Rigid Disk Block and the FFS partition (`DOS\1` in the boot block, `DOS\3` in the RDB, no directory cache) and appends the block of `amiga/scripts/install` to `S:User-Startup`, keeping `S:User-Startup.pre-arl` as the script does and, once, the whole disk as it was in `ARL/thea1200_system.vhd.pre-arl`. If anything looks unexpected nothing is written and the summary keeps the typed step. Checked on a copy of the user's disk (local only): the full check passes before and after (93 directories, 594 files, every header, extension and bitmap checksum, every block in use marked used, nothing lost), also with an independent reader. The user's disk already has the hook from the typed step, so preparation leaves it as it is; with `S:User-Startup` set back to its `.pre-arl` contents on a copy, the hook written from the PC is byte for byte the file the typed step made on the device, and the VHD did not grow. Still open:
- Try it on the device: a stick whose `S:User-Startup` has no hook yet (e.g. after `execute DH2:ARL/uninstall`), prepared on the PC, then started in Workbench mode. Whether the THEA1200 accepts a System VHD that another program changed is not verified (the file's footer, layout and size stay the same).
- Fallback for sticks where the write is refused or there is no System disk yet: `ARL/install.info` (a project icon with `C:IconX` as default tool, the image of "Back to launcher", made by `tools/workbench_icon.py`) runs `install` on a double-click (`docs/research/thea1200-empty-stick.md` §8.4). Not yet checked in a Workbench. The `ARL` drawer has no icon of its own, so in USB Fixed it shows only with Window › Show › All Files; a drawer icon `ARL.info` at the stick's root would show it, but is a file the device's Workbench reads whenever USB Fixed opens, so it should first be checked in a Workbench. The summary on the PC still names the typed step only.
- Done: the terminal tool (`arl prepare-stick`) prints the steps by `PrepResult::hook` like the window.

**Empty stick or Workbench stick: support both, detected automatically (user's question, 2026-12-17).** Today the stick needs the THEA1200's own files first: `THEA1200/` (RGL's WHDLoad package) and `thea1200_system.vhd` / `thea1200_work.vhd` (the Workbench the device deploys). Goal: the user can also start with an empty stick, with their Kickstarts and Workbench (e.g. Amiga Forever) on the PC. To research before building:
- Legal: may ARL build the THEA1200's Workbench disks from the user's own Amiga Forever Workbench (Cloanto's licence terms for use on another device)? ARL never ships these files; it only uses the user's copies on the user's PC. Kickstarts: the THEA1200 brings its own licensed set (it fills `THEA1200/Kickstarts`), so the user's ROMs may not be needed on the device at all.
- Technical: the device's System disk carries RGL's own RTG driver (`System:Devs/Monitors/RTG`) and `cybergraphics` 41.4, which ARL draws through. An Amiga Forever Workbench has Picasso96 for UAE instead. A System disk built on the PC may lack the device's driver, leaving ARL without its 1280×720 screen. The user: the high-resolution driver is important, and more generally nothing the device's own files give may get lost. So files built on the PC are only acceptable if they keep everything the THEA1200's own files give: the 1280×720 RTG screen, drivers, settings, Kickstarts, the user's data. Otherwise the device-made files stay the way. Also: does the device accept a System VHD it didn't make itself (name, dynamic VHD, RDB)?
- RGL's WHDLoad package: RGL states no licence, so ARL can't ship it; it could fetch it from RGL's official link (Google Drive, which hit its quota during research). The ARL route doesn't need it, since ARL brings WHDLoad and uses the Kickstarts; the Carousel route does.
- Detection: `thea1200_system.vhd` present → write the start hook into it (see above) and add ARL; absent → prepare games and ARL, then either build the disks (if allowed and working) or tell the user to start Workbench mode once with the stick, after which a second, short preparation adds the hook. Same for `THEA1200/version.txt`.
- Answered: Cloanto's `S:AFShared-Startup` (run at every boot, after `S:User-Startup`) runs only a script the Amiga Forever host passes (`GetHostVar AF-Execute`) or `AF-Application:S/user-startup` (and then shuts down unless `S/NoShutdown` exists). Neither exists on the device, so it cannot start ARL; the hook stays in `S:User-Startup`, now written from the PC.

**WHDLoad installs without an .lha (from the one-stick work, 2026-12-17).** Installs the user has as folders or LZX archives can't go on the stick today, because ARL can't write `.lha`, and are listed as left out. Option: write LhA archives with the "-lh0-" (stored, uncompressed) method, which is simple to produce. Check that the Carousel and WHDLoad's tools accept -lh0- archives before relying on it.

## 2. Preparing a stick for the THEA1200 must be easy to find in the UI

The user could not find how to prepare a stick. "Prepare stick for THEA1200…" shows in the Menu only after the stick was picked as a game source. On a desktop, the only way to pick it is a short-lived toast ("<stick> is left untouched · Look for games on <stick>"), which works with the mouse only (`crates/arl-ui/src/screen/panels/menu.rs`, the `Word::PrepareStick` row).

Fix:

- Show "Prepare stick for THEA1200…" in the Menu whenever a writable USB stick is plugged in, picked or not. Choosing the stick in that flow is the user's explicit selection (`decisions.md`: use only what the user selected), and it must not make the stick a game source.
- With no stick plugged in, show the row anyway with "Plug in a USB stick to prepare it for the THEA1200".
- List plugged-in sticks that were not picked under Settings › Game folders, with "Look for games on <stick>", so the offer does not vanish with the toast and works with keyboard and pad.
- Update `ux.md` and `docs/thea1200-first-run.md` (section 1, step 1).

Also from the user (2026-12-17). These apply to both the GUI and the terminal tool of item 1:

- **Show what a stick is prepared for.** For each stick, wherever sticks are listed (Prepare-stick flow, Settings › Game folders, the source lists), show whether it is (a) prepared for ARL on the THEA1200, (b) prepared for the THEA1200 Carousel, or (c) not prepared. Rename the target label "the device's own menu" to "THEA1200 Carousel" (the user wrote "Karoussel"; Carousel is the device's own name for its menu).
- **Show whether the games were scanned.** For each game folder and stick: never scanned, scanning, or scanned (when, how many games).
- **Real progress while scanning and preparing.** Today only "Prepare for …" and "Looking at the games …" show for a long time while the stick's light flashes. Show a percentage, what is being done (e.g. "Copying 37 of 212 games", "Drawing covers"), the time elapsed and an estimate of the time left. This applies to the scan of game folders and sticks and to stick preparation.

## 3. THEA1200: after the first run on the real device

Done on 2026-12-17: ARL runs on the user's THEA1200 in Workbench mode ("runs fine"). From the two logs:

- The device has cybergraphics 41.4 and no Picasso96API, so the cgx backend runs: 1280×720, 16 bit, R5G6B5PC, copied by lock. lowlevel 40.35; pad port 1 type 4. Free 9.9 MB (chip 2.0 MB); 4,345 games in the catalog; 6.0 MB in use.
- Within budget: first page 433–442 ms (1 s); Play → WHDLoad 562–607 ms (1 s); quit → Details 226–265 ms (1 s).
- Over budget: tiles shown after 3,056 ms on the first start after preparing (1.5 s), 674 ms on the next start; quit → Details 1,022 ms on the first return of a run (later ones about 0.25 s). Find what is cold the first time (stick reads, fonts, cover) and fix it. Looked at from the code (2026-12-17; not measured, no device here):
  - Start: between "first page shown" and "tiles shown" the front end only reads tiles, 3 per pass of the loop, each 51,840 bytes at an offset in `tiles.dat` (about 225 MB for 4,345 games). Nothing else in the code differs between the two starts but the view: without `state.dat` (the first start after preparing) the Library opens on the first tab, "Recently played" by the PC's recent ranks, whose tiles lie anywhere in the pack; the second start opens the view the user left. So about 120 ms per read when the device's stick path is cold and the reads are scattered, against about 10 ms warm (inference). The front end keeps no cache across starts; what was warm the second time is most likely the device's own file cache under its folder mount (not verified).
  - Way back: it read the fonts (about 385 KB) and the cover (125 KB at an offset in `covers.dat`) from the stick again, reopened the screen, took the tiles' memory and drew the page. Both files had been read before (at start, and when Details opened), so they were probably warm the first time too; what else is cold on the first return only is not visible in the code. Candidates: the JIT translating ARL's drawing code again after a game ran, and the device switching its output back from the chipset to the RTG screen the first time (both inference).
  - Done: fonts and the cover now stay in memory across a game (0.5 MB more held while it runs), so the way back reads nothing from the stick; slots that follow one another in the pack come in one read of up to 3 tiles. Estimates: the way back saves about 0.5 MB of stick reads, a few tens of ms when warm and up to about 1 s at the cold rate seen at start; title-ordered views (All, letter folders, a category's games) need a third of the reads, so about 3x faster if the cold cost is per request, no gain if it is per byte; "Recently played" and Favourites gain nothing.
  - Proposal for the PC side: write the tiles of the views a start can open on ("Recently played", Favourites, the tops of the trees) next to each other at the front of `tiles.dat`, so the first view is one or two reads.
  - The log now says how many tiles came in how many reads and how long they took, and splits the way back into screen and page: the next device run shows which part is cold.
- To find out:
  - Das Boot returned 101 twice. WHDLoad showed a "DOS error", maybe 203 (AmigaDOS: object already exists), but the user isn't sure of the number. Reproduce it with Das Boot's install on a FAT/exFAT folder; one suspect is the stick's case-insensitive file system. 101 is 100 + `TDREASON_DOSREAD`: the install's `resload_ReadFile` failed, the DOS error is the requester's number (`whdload.i`); so a file of the game could not be read, most likely 205 (not found) rather than 203. Das Boot's install uses KickEmu with `kick34005.A500` (whdload.de/games/DasBoot.html). Done (2026-12-17): Details shows the reason by code below Play ("a file of the game could not be read"), and ARL logs WHDLoad's output and stores the error number when WHDLoad writes one. The device must show whether WHDLoad writes its message to the output without `NoReq`; if not, the number stays only in WHDLoad's requester.
  - Cannon Soccer (795 ms) and Chrome (697 ms) returned 0 almost at once. That is probably a failed start counted as a success. Done (2026-12-17): a return with 0 within 1.5 s now counts as a failed start ("WHDLoad came back at once, without an error"), the next record is tried, and the state marks it so the next preparation leaves the record out. What WHDLoad did is still unknown: both are old installs (Chrome supports only the CU Amiga coverdisk 35 release, Cannon Soccer the Amiga Format cover disk 54B; whdload.de/games/Chrome.html, CannonSoccer.html), so a release the slave doesn't know is one suspect, though that usually gives 109.
  - Cybernetix and Donkey Kong: the user could not get out. F10 did nothing, neither mouse nor keyboard worked, and the pad (broken) couldn't be tried, so they had to switch off. See "A way out of every game" below.
  - "catalog: open" has an empty field in the log. Done (2026-12-17): a sound catalog logs "catalog: version 2.1", a faulty one its error with file and fault only when known.
- Still to check with the user: the pad's buttons, and mouse pointing and clicks.

**A way out of every game (user requirement, 2026-12-17, high priority).** "Please make sure that I have a way to get out of the games. One button for all games." On the device the user was stuck in two games and had to switch off.

- Done (2026-12-17): every game gets `QuitKey=89` (F10) from the front end, in place of the slave's own key and of a `QuitKey` in the catalog's options; Details and the launch screen say "Back to ARL: F10" for every game. The two games: Cybernetix's slave quits with `*` on the keypad, not F10 (its install page, whdload.de/games/Cybernetix.html), which explains why F10 did nothing there; Donkey Kong's quits with F10 and claims "WHDLoad QUITKEY works" (NoKbd flag), so it likely hung (see the research). Das Boot's quits with `*` too.
  - Which slaves can't take the one key (WHDLoad docs: `whdload.doc` on `ws_keyexit`, `opt.html` on `QuitKey`): WHDLoad writes the option over `ws_keyexit` and itself checks the key on every interrupt when it moved the VBR (68010 or better, `NoVBRMove` not set; the THEA1200 emulates a 68020). So every slave takes it, also those of structure version below 4, unless (a) the options carry `NoVBRMove` (then only a slave's own handler, which may compare a fixed key), or (b) the game runs with interrupts off or hangs, as WHDLoad's check runs in the interrupt. Not verified on the device.
  - A game that uses F10 itself now ends on it. ARL on the PC knows the slave's own key (`launch.dat` quit key); the Prepare-stick summary could list games whose slave chose another key, if that turns out to matter.
- The way out must work from the keyboard (user: "Remember that my gamepad does not work. There should also be a keyboard key."). Preferably a single key, the same for every game; if a combination is needed, use Alt+F4. A pad combination may come in addition, never instead. Research how that key can still work when a game takes over the keyboard or hangs: keyboard interrupt or CIA hooks under WHDLoad, an NMI that WHDLoad catches, other WHDLoad options, a keyboard way into the device's HOME menu, and the THEA1200 JIT as a cause of hangs (B06 saw a stall with Amiberry's JIT).
- Games that start but didn't come back when tested stay on the stick (user decision). Their Details screen says so directly below the [Play] button, with what to do (e.g. the way out that works for them, or that switching off is the only way). The same place shows other start information, such as an error the game had last time.

**RGL's WHDLoad package on the user's stick (listing, 2026-12-17).** `THEA1200/` holds:
- `version.txt`;
- `whdboot/` with `WHDLoad`, `AmiQuit`, `boot-data.zip`, `game-data/whdload_db.xml` (XML, older than Amiberry 8.5's JSON), `keymaps/usa1`, and `save-data/` with `Autoboots`, `Debugs`, `Kickstarts/*.RTB` and `Savegames`;
- `Kickstarts/`, which the device filled from its own memory, unencrypted: kick33180.A500 (1.2), kick34005.A500 (1.3), kick37175.A500 (2.04), kick37350.A600 (2.05), kick39106.A1200 (3.0), kick40060.CD32 + CD32_EXT, kick40063.A600 (3.1), kick40068.A1200 and .A4000 (3.1), most with `.RTB` files; kick33192 has only an `.RTB`.

Consequences:
- On the device, WHDLoad can use these Kickstarts, which may make more games startable (2.04, 2.05, 3.0, CD32). Their licence covers the device; use them there, never copy them to the PC (`decisions.md`). Done (2026-12-17): they are the only Kickstarts ARL uses on the THEA1200; the user's ROMs and `rom.key` no longer go on the stick, and those earlier preparations put into `ARL/devs/Kickstarts/` are removed.
- Check whether ARL should use RGL's `WHDLoad` and its `whdload_db.xml` (per-game options, quit keys) on the device.
- Check what `AmiQuit` does on the device, for the way-out research.

## 4. THEA1200: ADF games through WHDLoad

See `docs/design/thea1200-frontend.md` and `docs/research/thea1200-route-b.md`.

- R08: build WHDLoad installs from the user's disk images. Fetch the official weekly WHDLoad bulk archive from archive.whdload.de (the user approved this); check on the PC in Amiberry whether a game returns to ARL, which fills the "returns" field.
- B12 + R09: the generic kickemu slave, which boots an ADF as `Disk.1`.
- Optional research: a quit key for games that take over the keyboard under the generic slave (about 15–20 % of ADF games).

## 5. Questions waiting for the user

- Downloads into a game folder named "Amiga" land in `Amiga/Amiga/<Title (Year)>/`. Should they go into the chosen folder directly?
- Should a game's save games be deleted together with the game?
- Should we spend effort on the quit-key research above?

## 6. Later

- T56/T57: USB-stick detection on Windows and macOS. Until then, sticks can only be prepared on Linux.
- T63: LaunchBox, TheGamesDB and OpenRetro data once their owners give permission. An email draft for OpenRetro is in `docs/research/api-registration.md` §12.3.
- T62: online clients for Dream17 and itch.io.
- Navigation leftovers: the tab bar's slide animation, a count on every row of the "Browse by" list, and the Help page's mouse line.
- THEA1200 leftovers: `arl bench` still overwrites `log.txt`; slide frames over 40 ms fall back to cuts; a key without a role does not hide the pointer.
