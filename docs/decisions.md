# Decisions

Decisions by the user, and defaults that the user has not objected to. Design and coding follow these.

## Installation and dependencies

- **One install.** The user installs only the Amiga Rocket Launcher (ARL) build for their platform. Besides that, they only need their Amiga ROMs, and games from online sources or on their USB stick.
- **Open-source dependencies ship with the ARL build**, e.g. Amiberry (GPL-3: include its license and a source link), SDL, fonts, archive tools.
- **Dependencies that are free but not open source and not redistributable** (e.g. WHDLoad: free since 18.2, "all rights reserved") are downloaded automatically from their official source on first use, without user action (Amiberry has `--download-whdboot` for WHDLoad). Never bundle them.

## Platforms

- **THEA1200: ARL must run on the device, started from the USB stick (MUST requirement).** Never write to the device's firmware or internal storage. Insert the stick and the device boots into ARL; remove it and no trace of ARL remains on the device. Candidate route: THEA1200 boots Workbench from the System image on the stick, whose startup starts ARL.
  Details: No official way to run native code is known yet (device shipped 2026-12-15); the route is being researched (e.g. Amiberry's native-code feature, as on THEA500 Mini with Pandory500). ARL must therefore build for a small ARM Linux device whose details are not verified: CPU is likely the Allwinner H6 (64-bit); userland armhf or aarch64, kernel and glibc versions unknown (the THEA500 Mini on the same chip has an armhf userland, Linux 3.10, SDL2 on Mali fbdev, 512 MB, with an Amiberry 3.3 fork; THEA1200 runs a "modified Amiberry" of unknown base version, and current upstream Amiberry is 64-bit only, which points to aarch64 if the base is recent); 512 MB–1 GB RAM; 1280×720. The user's probe test settles this. Preparing sticks for THEA1200's own loader is an additional feature, not a replacement.
- **No online access on THEA1200** (no network): accepted by the user. Online games are downloaded with ARL on a Pi or PC onto the stick.
- **Starting games from ADF is a hard requirement, also on THEA1200** (user, 2026-12-16).
- **"Started from Amiga Workbench"** (default): a Workbench icon inside the emulated Amiga that quits the emulator and returns to ARL on the host (Amiberry's `host-quit`). ARL itself is a host program, not an Amiga program.

- **Desktop starts as a window; kiosk only on request** (user, 2026-12-16). On a desktop ARL opens a window (1280×720, smaller if the screen is) and goes full screen by the Settings switch (applied at once) or `--fullscreen`. F11 stays unbound: it is Amiberry's quit key. Kiosk behaviour (full screen, mounting and ejecting sticks, shut down and restart, scanning every stick) only with `ARL_KIOSK=1`, as `arl-kiosk@.service` sets it; a console login no longer makes a kiosk. A device profile with `"kiosk": true` starts full screen.
- **No "This device"** (user, 2026-12-16). Local games are in the user's game folders (`library.device_folders`), shown by the folder's name ("Amiga games"), several as "Your folders"; Settings and the details page show the paths, with `~` for home. A kiosk starts with the visible `~/Amiga games`; a desktop starts with no folder and the first start asks. Downloads go into the first folder; without folders the user is asked for a stick.
- **Desktop first start asks for game folders; sticks only by choice** (user, 2026-12-16). On a desktop the first start is one page: where the games are (the system's folder dialog, several folders; a typed path where there is none) with the games found so far, live; the Kickstart ROMs, looked for in the game folders at once (shallow folders first, a second or two; a ROM folder the user chose always wins), with Get ROMs when there are none; the online switch (user, 2026-12-16: "the ROMs are typically in the same folder as the games"). Settings › Library and Emulation change the folders later. USB sticks are not scanned or written to by themselves, so photo or document sticks stay untouched: a stick with ARL's marker (`.arl/stick.json`, used with ARL before) is used at once; any other gets a toast "Look for games on <stick>", and once chosen it gets the marker and its id is remembered. "Look for games on all USB sticks" (off on a desktop, on on a kiosk) scans every stick. A kiosk keeps scanning every stick and asks no folder question.

## Sources

- **archive.org**: only clearly legal collections (rights-holder releases, freeware, public domain), never TOSEC or other unlicensed sets.
- **Amigaland** is amigaland.de. It is both a download source and a metadata source (genre, year, config, cover, screenshots, manuals, video links).
- **AmigaVision**: its game files are not a legal source; its metadata (MIT-licensed GitHub repo: titles, categories, top lists, per-game settings) is used, with the MIT notice.
- **Metadata for now: only sources without registration**: AmigaVision titles.csv, Amiberry's WHDLoad database, Wikidata/Wikipedia, Amigaland, libretro-thumbnails, whdload.de, Amiga Magazine Rack links; LaunchBox and TheGamesDB data files once their permission arrives. Weaker descriptions and ratings for lesser-known games are accepted. ScreenScraper (developer key) is optional later; IGDB and MobyGames are out.
- **Game descriptions ship with the app** (user, 2026-12-16), so that a device without Internet (a Pi kiosk) has them, as long as the licences allow it and all shipped data stays well under 20 MB. Shipped: the English Wikipedia leads of the Wikidata games (`data/db/wikipedia-amiga.json.gz`, CC BY-SA 4.0, licence notice in `licences/`). Rule for a lead: plain text, single spaces; under 100 bytes it is left out (it says no more than the facts line, "X is a 1990 video game published by Y."); longer than 1,200 bytes it keeps the whole paragraphs that fit (the first always, cut after its last sentence that fits); an article Wikidata links through a redirect (a broader article or a section) gets none. The details page names the source under the text, "From Wikipedia, CC BY-SA 4.0"; the reader adds the article's address, About has its link card. A lead in the user's language is still fetched online per game; without a network the English one is used. "Refetch info for all games" refreshes the leads with the other bulk data. OpenRetro descriptions wait for its maintainer's answer.
- **No user registration, ever.** API keys and permissions are obtained once by the developer and ship with the app (where the service's terms allow it).

## Language

- **Rust** (decided 2026-12-16): it is clearly the better choice for THEA1200 and THEA500 Mini (32-bit ARM, old kernel/glibc, little RAM), where Node.js can't run. See `docs/research/rust-option.md`.

- The code-design rules (OOP, Gang-of-Four patterns, observables, UI/logic separation) adapt to the chosen language's idioms; they don't decide the language.
