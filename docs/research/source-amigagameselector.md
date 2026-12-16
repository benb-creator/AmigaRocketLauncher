# Source evaluation: Amiga Game Selector (amigagameselector.co.uk)

Research date: 2026-12-16. Evaluated with the same criteria as `online-sources.md`. Only list and metadata pages were fetched; no game, disk image or distribution archive was downloaded.

**Short answer: not a usable source.** AGS is not a game catalog. It is one large pre-built Workbench hard-disk image that bundles the whole Retroplay WHDLoad set (mostly commercial games), ROMs and Workbench 3.1, with no rights-holder permission stated. The website has no per-game pages and no metadata.

## What it is

- "Amiga Game Selector | The ultimate Workbench distribution for the Amiga" (title of https://www.amigagameselector.co.uk/). It is a complete hard-disk image (HDF/IMG) with Workbench, a game launcher, emulators, music and docs. Builds exist for THEA500 Mini, THEA1200, Raspberry Pi 4/5, WinUAE, Amiberry, MiSTer, real AGA/ECS hardware and PiStorm.
- Run by **Paul Vince** (UK, "Pauly", GitHub `MrV2K`). ReadMe footer: "Amiga Game Selector v2.7 ©2025 Paul Vince". Sponsored by Retro32.com, which sells "an official AGS USB writing service" (64 GB stick, https://www.retro32.com/product/a500-mini-game-selector-usb-stick-a500-mini-distro-writing-service-64gb-usb). Support goes through a Facebook group (https://www.facebook.com/groups/1144009169831106).
- Current release: v3.0, "Updated 24/12/2025" (https://www.amigagameselector.co.uk/amiga-game-selector-downloads/). The home page announces v3.1 as "Coming Soon!"; a `AGS_v3.1_Beta/` folder exists on the mirror (2026-07-16).
- Scripts and docs (no game data) are on GitHub: https://github.com/MrV2K/Amiga-Game-Selector (no licence file, 51 stars, last push 2026-08-02).

## Size

From the ReadMe (`AGS Docs/ReadMe.txt` in the GitHub repo, v2.7, last changed 2025-01-09), section "Content":

```
5226 WHDload games and demos with screen, title and cover images.
590 hand picked non WHDLoad games including PD, AGA and RTG games.
74 Premium Games
3266 ROM's and Disk/Tape images for the included emulators.
30 Workbench Games
125 Office, Rendering, Art, Design, Fractal, Music, Programming and Web apps.
```

The feature list says "approximately 8,000 games and demos". The v3.0 changelog (https://www.amigagameselector.co.uk/ags-whats-new/) adds about 100 more titles and removes some.

Archive sizes on the HTTP mirror: `AGS_UAE_v30.zip` 32 GB, `AGS_PDSW_v30.zip` 7.8 GB. Each edition is one archive, not one file per game.

## Legal basis

The source of the games is stated plainly in the ReadMe introduction:

> "This collection includes an archive of all the current WHDLoad games and demos in Retroplay's collection which can be run from a convenient launcher. […] The collection also contains an extended set of hand picked games that are not available in the official WHDLoad collection. These extra games include shareware, commercial, emulated and RTG games."
> (https://github.com/MrV2K/Amiga-Game-Selector/blob/main/AGS%20Docs/ReadMe.txt)

The "Legal Stuff" section of the same file:

> "All software included is free to download and distribute for no fee. […] If you are a developer and would like your software removed, please message me on Facebook and I will remove your work."
> "Unauthorised distribution of Amiga Game Selector is strictly forbidden without express permission from the author Paul Vince."

Assessment:

- **AGS contains commercial games without any stated rights-holder permission.** Examples from the v3.0 "WHDLoad Updates" list: Apidya (Kaiko), Batman the Movie, Battle Command, Brat. The Retroplay WHDLoad packs are pre-installed commercial games, the same material that `online-sources.md` excludes for archive.org `softwarelibrary_amiga_games`.
- The legal model is opt-out ("message me on Facebook and I will remove your work"). That is not a licence. The claim "free to download and distribute" is the distributor's claim, not the rights holders'.
- "3266 ROM's and Disk/Tape images for the included emulators" (ROMs for other systems' emulators) and "Classic Workbench 3.1 on real hardware" (copyrighted AmigaOS files) are included. Both are outside our legal rule. Which ROMs exactly: **not verified**.
- Even the "PDSW" edition is mixed. Its `Installation.txt` says: "The collection of software included is based on Aladin's collection of WHDload games that is available on the Turran FTP. This collection contains many PD games and commercial games that don't have official WHDLoad installs." (https://ftp2.grandis.nu/turran/FTP/Misc/A500%20Mini/AGS/AGS_PDSW_v30/Installation.txt)
- The "Premium Games" are PC game engine ports (Doom, Duke Nukem 3D, Diablo, …). The FAQ says they "are not supplied with the retail data files", so the user must supply them. They are not relevant to us.
- No permission statement from any publisher was found, and AGS is not on Cloanto's list of sites with games "with permission of the copyright holders" (https://www.amigaforever.com/games/, as cited in `online-sources.md`).

Conclusion: the downloads are **not legal** for ARL by the project rule. ARL must not download, link to or advertise AGS archives.

## Terms of use, robots.txt

- No terms-of-use or privacy page exists. The WordPress REST API lists exactly 5 pages: home, Downloads, What's New, Guides & Resources, Contact (`/wp-json/wp/v2/pages`, `X-WP-Total: 5`). There are 0 posts and 9 media files (logos and banners only).
- https://www.amigagameselector.co.uk/robots.txt:

```
User-agent: *
Disallow: /wp-admin/
Allow: /wp-admin/admin-ajax.php
Sitemap: https://www.amigagameselector.co.uk/wp-sitemap.xml
```

- The site is behind Cloudflare. robots.txt is served with `cache-control: max-age=14400`. curl with a descriptive User-Agent got 200 (no bot challenge).

## Catalog, listing and metadata

**There is no online catalog.** The website has no per-game pages, search, API or index file. The only game names online are:

| Where | Content | Format |
|-------|---------|--------|
| https://www.amigagameselector.co.uk/ags-whats-new/ (or `/wp-json/wp/v2/pages/43?_fields=content`) | v3.0 changelog: "New Games", "Game Updates", "Games Removed", "WHDLoad Updates" | Divi shortcodes + plain-text lines, names only |
| GitHub `AGS Docs/ExtraGames.txt` (721 lines) | names of the ~590 non-WHDLoad extras, grouped by letter | plain text, e.g. `A-Type AGA`, `Abbaye des Morts`, `Abbey(s) of the Dead (Demo)` |
| GitHub `AGS Docs/PremiumGames.txt`, `WBGames.txt`, `Programs.txt` | name lists | plain text |

Example (REST, text after stripping shortcodes):

```
GET https://www.amigagameselector.co.uk/wp-json/wp/v2/pages/43?_fields=id,slug,modified,content
→ {"id":43,"slug":"ags-whats-new","modified":"2025-12-22T21:23:53",
   "content":{"rendered":"[et_pb_section …] Version v3.0 – Release 24-12-25 … New Games
   ========= A100 Alien Olympics (Demo) … Games Removed ============= Evil's Doom (Official WHDLoad) …"}}
```

Fields per entry: **name only**. There is no year, publisher, genre, description, cover, screenshots, disk count, file format, WHDLoad slave name or any ID that would match other databases.

The real metadata (screen, title and cover images for 5,226 entries, descriptions with developer links, categories, AGA/ECS lists) lives **inside the HDF images**. It is produced by the author's own "AGS Database Manager" (ReadMe, "Development Software Used"). It can only be reached by downloading the 8–32 GB archives, which contain the commercial games. That is ruled out. The images are most likely taken from the Retroplay/IGame sets anyway (**not verified**).

## Download URLs and format

All downloads are off-site; the website itself hosts no files. From https://www.amigagameselector.co.uk/amiga-game-selector-downloads/:

- MEGA folder: `https://mega.nz/folder/iAslBZqI#gaLmRxpNGiy2v7Op89txcA` ("MEGA has a 5gb limit for non subscribers so the torrent is probably a better solution").
- HTTP mirror (Turran FTP): `https://ftp2.grandis.nu/turran/FTP/Misc/A500%20Mini/AGS/`. It is an Apache index with one folder per edition (`AGS_UAE_v30/`, `AGS_Pi5_v30/`, `AGS_PDSW_v30/`, `CD32_Game_Selector_v11/`, …) and `.torrent` files. Each folder has one large `.zip` holding a `.hdf` (emulators, MiSTer) and/or `.img` (to write to SD/CF), plus `Installation.txt`. The mirror shows a quota: "You have downloaded 0 GiB (0 files) of your 100 GiB (500 files) 7 day limit … Exceeding the set limit will result in a temporary ban".
- Torrent mirror at Retro32: https://www.retro32.com/download/amiga-game-selector-torrent-mirror (not fetched).

No login and no click-through on the mirror. Not relevant, because the content is not usable.

## Politeness

Not applicable, since no client is planned. If the changelog page is ever read: it changes about once per release (`modified` field), so fetch it at most weekly and cache it.

## Metadata useful for enriching local games

Practically none:

- Names only, with no IDs or years. Hall of Light, Lemon Amiga, the WHDLoad database and archive.org (see `metadata.md`) are far better for every field.
- The only small use is as **discovery hints**: the "New Games" list in the changelog names recent homebrew and PD releases (e.g. Yoomp!, Sybil, Geo's Quest, "Alien Olympics (Demo)"). A human could check those against itch.io or Aminet, where the author publishes them with a clear legal basis. This is a manual curation aid, not a client feature.
- The images inside AGS must not be extracted, because getting them requires downloading the archives.

## Recommendation

**Do not use, neither for downloads nor for metadata.**

| Use | Verdict | Why |
|-----|---------|-----|
| Downloads | **No** | One multi-GB image per edition, bundling the Retroplay WHDLoad commercial set, emulator ROMs and Workbench 3.1. No rights-holder permission, only an opt-out "message me on Facebook" policy. Not per-game. |
| Metadata | **No** | No online catalog. Name lists only; the real data sits inside the illegal archives. |
| Discovery hints | Optional, manual | Changelog "New Games" list, to find homebrew that is then sourced from itch.io/Aminet |

Priority against the evaluated sources (`online-sources.md`): **below all of them**. Keep the order Amigaland > Aminet > archive.org PD (filtered) > itch.io > Dream17. AGS goes into the "Other sources checked" table as "Exclude: bundles commercial WHDLoad sets and ROMs without permission; no per-game catalog".

Also relevant for product positioning: AGS is the closest existing product to ARL (a ready-made launcher stick for THEA500 Mini/THEA1200 with ~8,000 titles). ARL's difference is that it only fetches legal titles on demand. The project should not suggest AGS to users or import its content.
