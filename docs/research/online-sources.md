# Legal online sources for Amiga games and apps

Research date: 2026-12-16. All numbers were taken on that date. Every example was fetched live, unless it is marked "not verified".

Rule used throughout: a source or item counts only if its legal basis is clear. That means a licence from the rights holder, freeware/PD/shareware released by the author, or the author uploading it themselves. "Abandonware" is not a legal basis ([ScummVM Copyright FAQ](https://wiki.scummvm.org/index.php/Copyright_FAQ)).

General constraints for every client:

- Download only when the user selects a game, to the user's own stick, for personal use. Never mirror or pre-fetch archives, and never ship them with the app. Several sources allow personal download but forbid passing files on (Amigaland, Amiga Future, Aminet "not necessarily freely distributable").
- Send a descriptive `User-Agent` (app name + version + project URL), at most 1 request/s per host, one connection per host, and cache all list and metadata responses on disk.

## Overview and ranking

| # | Source | Games (playable) | Legal clarity | Automated access |
|---|--------|------------------|---------------|------------------|
| 1 | Amigaland (amigaland.de) | 650 licensed commercial game posts (incl. 56 CD32/CDTV) + 125 PD/freeware/other downloads | High: published licence list | Easy: WordPress REST JSON, direct file URLs |
| 2 | Aminet (aminet.net) | 7,809 packages under `game/`, ~5,870 excluding data/hint/patch/edit (incl. 565 game demos) | High: upload rules require free distribution | Easy: one daily `INDEX` file, `.readme` per package |
| 3 | archive.org `softwarelibrary_amiga_pd` | 2,206 items; 1,225 after the strict filter (1,929 lenient) | Medium-high with the filter below | Easy: official search/scrape/metadata APIs |
| 4 | itch.io (free, tag `amiga`) | 915 listings (only some are Amiga builds) | Mixed: original homebrew is clear, unofficial ports of commercial IP are not | Medium: RSS + CSRF POST per file |
| 5 | Dream17 (dream17.abime.net) | ~35 Team17 titles (66 ADF/IPF zips) + CD32 ISOs | Medium-high (permission reported, secondhand) | Easy: static HTML |
| 6 | Amiga Future (amigafuture.de) | 453 full-version entries + PD/demos | High: magazine with publisher permissions | Hard: phpBB form POST; anonymous download not working |
| – | Games Coffer, WHDLoad, others | see "Other sources checked" | | |

---

## 1. Amigaland (amigaland.de)

**What it is.** A German Amiga news and download site run by Mirko Engelhardt (Halle). Imprint: https://amigaland.de/impressum. Cloanto's Amiga Forever lists it as a site with games downloadable "with permission of the copyright holders" (https://www.amigaforever.com/games/). `amigaland.com` is a different, unrelated site.

**Legal basis.** https://amigaland.de/copyright-info lists the companies from which Amigaland holds a "Lizenz/Berechtigung" to offer downloads. Games: Revolution Software, Neo, Lankhor, Ascaron, Sunflowers, Max Design, Ikarion, Black Legend, Digital Illusions, Microprose, Simulmondo, SSG, Vivid Image, Silmarils, Software 2000, Tiger Media (CDTV), reLINE, Magic Soft, The Bitmap Brothers, Gremlin, FTL, Sierra, Horrorsoft, Dynamix, Coktel Vision, Loriciel, ariolasoft, Westwood and others ("Liste nicht abschließend"). Apps: Bars & Pipes, MakeCD, XiPaint, Directory Opus, X-Copy, Demomaker.

**Terms** (same page). You may download one copy "für Ihren persönlichen, nicht kommerziellen Gebrauch". You may not modify, sell or rent it, or "das Material an andere weitergeben". Rights holders can revoke at any time. Freeware is "frei kopierbar". Consequence: download only on user request. When an entry disappears from the listing, hide it.

**robots.txt** (https://amigaland.de/robots.txt): only `/wp-admin/` is disallowed. The sitemap is `https://amigaland.de/wp-sitemap.xml`. There is no published rate limit. A cookie banner exists, but files download without cookies or login.

### Catalog A: licensed games (WordPress posts)

The categories are children of category 25 "Spiele Downloads". Get them from https://amigaland.de/wp-json/wp/v2/categories?per_page=100:

| id | slug | posts |
|----|------|-------|
| 53 | `spiele` ("Spiele -#-") | 10 |
| 26 | `spiele-a` | 45 |
| 28 … 52 | `spiele-b` … `spiele-z` (consecutive ids; 51 = `spiele-y` is empty) | 3–69 each |
| 65 | `spiele-cd-32` ("Spiele -CD 32/CDTV-") | 56 |

The `/spiele-download-a` … pages are HTML views of the same posts. The app category `anwendung-downloads` has id 54 and 8 posts.

Listing all games in 7 requests:

```
GET https://amigaland.de/wp-json/wp/v2/posts?categories=53,26,28,29,65,30,31,32,33,34,35,36,37,38,39,40,41,42,43,44,45,46,47,48,49,50,51,52&per_page=100&page=1&_fields=id,slug,link,modified,title,featured_media,categories,content
→ headers: X-WP-Total: 650, X-WP-TotalPages: 7
→ [{"id":25894,"modified":"2026-09-24T23:37:49","slug":"star-breaker",
    "link":"https://amigaland.de/star-breaker","title":{"rendered":"Star Breaker"},
    "featured_media":25910,"categories":[45]}, ...]
```

For incremental updates, add `&modified_after=<ISO date of last sync>` (standard WP REST parameter, WP ≥ 5.7, not verified on this site).

**Per-post metadata.** `content.rendered` holds WPBakery shortcodes as text. Parse it with regexes:

| Field | Where in `content.rendered` | Example (post 24749 "Adrenalynn") |
|-------|-----------------------------|-----------------------------------|
| Name | `title.rendered` (HTML entities) | `Adrenalynn` |
| Description (German) | first `[vc_column_text]…[/vc_column_text]`, strip tags | "Adrenalynn ist ein futuristisches…" |
| Cover | `featured_media` → `/wp-json/wp/v2/media?include=<ids>&_fields=id,source_url` | `…/uploads/2025/09/adry.jpg` |
| Screenshots | `[vc_media_grid … include="24755,24754,…"]` → media API | |
| Publisher | `[vc_tab title="Publisher"]` → `<img data-src=".../43010-loriciel-sa.png">` (name only in the file name) | `loriciel-sa` |
| Emulation config | tab "WinUAE Config": `WinUAE &#8211; Config : A500-1.3` | `A500-1.3` |
| Genre, year | tab "Genre / Jahr" | `Actionsport, 1991` |
| Language | tab "Sprache": `[vc_single_image image="22813"]` → media title `flag_en` / `flag_de` | `en` |
| Download | tab "Download": `href="https://amigaland.de/wp-content/uploads/2025/09/Adrenalynn-1991Loricielcr-CPY.zip"` | |
| Manuals | other `href` to `/wp-content/uploads/…\.pdf` | `The-Seven-Gates-of-Jambala-Manual-ENG.pdf` |
| Video | `[vc_video link="https://www.youtube.com/watch?v=…"]` | |

Robust download rule: take every `href` matching `/wp-content/uploads/.*\.(zip|adf|dms|lha|lzx|7z|rar)`. Some posts have several archives (variants). Example: post "the-seven-gates-of-jambala" has `jambala.zip` (ADF) and `Seven-Gates-of-Jambala-The-1993Unique.zip` (CD32 ISO).

**Downloads.** These are plain static files: no login, no cookie, no click-through. They support `ETag`, `Last-Modified` and `Accept-Ranges`.

```
HEAD https://amigaland.de/wp-content/uploads/2025/09/Adrenalynn-1991Loricielcr-CPY.zip
→ 200, Content-Type: application/zip, Content-Length: 427543, ETag: "68617-63f69025ffe18"
```

File format. The zip central directory was read with a 1 KB range request, not by downloading the file:

- `Adrenalynn (1991)(Loriciel)[cr CPY].adf` (901120 bytes). The ADFs use TOSEC naming, and many are cracked releases, which is how the licensed files are distributed.
- `jambala.zip` → `Jambala.adf`.
- CD32 zip → `…(Unique)[!].cue` + `….iso`.

### Catalog B: Download Manager items (PD/freeware games, compilations, install disks, emulators)

There are 125 entries, listed in https://amigaland.de/wp-sitemap-posts-wpdmpro-1.xml (`<loc>https://amigaland.de/download/<slug>`). The categories are in https://amigaland.de/wp-sitemap-taxonomies-wpdmcategory-1.xml: `pd-freeware-spiele`, `pd-komplikationen`, `install`, `emulatoren`. The plugin has no REST route (`/wp-json/wp/v2/wpdmpro` → 404), so parse the HTML.

```
GET https://amigaland.de/download/aardvarks
→ text: "Aardvarks 541.77 KB … Beschreibung Dieses Spiel ähnelt dem Klassiker "Lemmings". …
   Entwickler: Galaxya Software Genre: Strategie Erscheinungsjahr: 1994 Emulation: A500-1.3
   Kategorien & Tags PD/Freeware-Spiele"
→ HTML: data-downloadurl="https://amigaland.de/download/aardvarks?wpdmdl=9807&refresh=…"
GET https://amigaland.de/download/aardvarks?wpdmdl=9807     (the refresh param is not needed)
→ 200, Content-Disposition: attachment; filename="aardvarks.zip"   (sets a __wpdm_client cookie, not required)
   zip contains: aardvarks.adf (901120 bytes)       [one PD file downloaded to check the format]
```

Fields: name, size, description, `Entwickler`, `Genre`, `Erscheinungsjahr`, `Emulation`, category. A cover image is not verified for this catalog.

---

## 2. archive.org

### Which collections are legal

Amiga collections (search `mediatype:collection AND (title:amiga OR subject:amiga)`, 70 hits):

| Collection | Items | Use? | Why |
|------------|-------|------|-----|
| `softwarelibrary_amiga_pd` "Public Domain Games" | 2,206 | **Yes, filtered** | TOSEC "PD" game set, uploader `sketch@cow.net`, curated by Jason Scott; the items carry licence flags in their names |
| `softwarelibrary_amiga_demopacks` / `_musicdisks` | 2,109 / 1,128 | Optional, off by default | Demoscene releases are freely spread by convention but have no explicit licence |
| `softwarelibrary_amiga_games` | 4,585 | **No** | Commercial games, no rights-holder permission |
| `softwarelibrary_amiga_applications`, `_coverdisks`, `_collections` | 1,140 / 615 / 1,402 | **No** | Commercial or mixed; coverdisk licences were for the magazine only |
| `aminetcd` (Aminet CD ISOs) | 155 | No | Use aminet.net directly (per-package licence info, smaller files) |
| TOSEC sets, ROM items | – | **No** | Not legal |

**Do not trust `licenseurl` alone.** Uploaders set it themselves. Querying Amiga software with `licenseurl:*` returned 144 items, including "Amiga OS 3.9 / 3.1" (identifier `amiga-os`, Public Domain Mark), "Amiga Kick Start Clean BIOS" (`amiga4all`, CC BY-NC-SA) and "James Pond Codename Robocod 2" (CC BY-ND). All three are clearly not legal.

### Proposed rule (hardcoded in the client)

1. Only items with `collection:softwarelibrary_amiga_pd` and `mediatype:software`.
2. Build a token string from `description` (TOSEC-style name, e.g. `Deluxe Galaga v1.9 (1994 04 25)(Vigdal, Edgar)(SW)`) plus `identifier`. Replace `()[]_,` with spaces.
3. **Exclude** if a token is `LW` (licenceware: sold through PD libraries, not freely copyable), `SW-R`/`SW R` (registered shareware), or `cr` (cracked).
4. **Strict mode (default):** keep only items that carry an explicit free licence token: `PD`, `FW`, `SW`, `GW`, `CW`, `GPL`, `mailware`, `charityware`, `cardware`, `giftware`. Result: **1,225** (PD 725, SW 363, FW 108, GW 17, charityware 8, mailware 3, CW 1).
   **Lenient mode:** also keep untagged items. Result: **1,929**. Untagged items include text adventures ported from commercial originals, e.g. "Adventures of Buckaroo Banzai (Scott2Zip)", so do not make it the default.
5. Plus a small hardcoded **allowlist of identifiers** uploaded by the rights holder. Each entry needs a short note and should be added only after manual checking. Example: `ClockwiserAmiga`, uploaded by its author Metin Seven, CC BY-NC-SA (not verified beyond the item page).
6. Optional switch "include demoscene" adds `softwarelibrary_amiga_demopacks` and `_musicdisks`, as apps/demos.

The scan used to measure the flags gave: PD 717, `[h]` hacked 499, SW 372, `[a]` alternate 349, LW 136, `[cr]` 112, FW 111, SW-R 45, `[t]` trainer 44. `[h]` usually means PD-library intros. Keep `[h]`, `[t]` and `[a]`, but prefer the variant without flags when several items share a title.

### APIs

**Listing (scrape API, no paging limits, preferred).** `count` takes 100–10000. Above that, pass the `cursor` from the response.

```
GET https://archive.org/services/search/v1/scrape?q=collection%3Asoftwarelibrary_amiga_pd&fields=identifier,title,year,creator,description,emulator_ext,item_size&count=10000
→ {"items":[{"identifier":"0X0_1998_Shad-Art_PD_h_SB-Soft",
             "description":"0X0 (1998)(Shad Art)(PD)[h SB Soft]","emulator_ext":"adf",
             "title":"0X0 (1998)(Shad Art)(PD)[h SB Soft]","item_size":1162541}, ...],
    "count":2206,"total":2206}
```

The alternative is `https://archive.org/advancedsearch.php?q=…&fl[]=identifier&fl[]=title&rows=100&page=N&output=json`, which can be slow. Use `--max-time 60`.

**Item metadata + files:**

```
GET https://archive.org/metadata/Deluxe_Galaga_v1.9_1994-04-25_Vigdal_Edgar_SW
→ {"item_last_updated":1728483843, "files_count":61,
   "metadata":{"identifier":"Deluxe_Galaga_v1.9_1994-04-25_Vigdal_Edgar_SW",
     "title":"Deluxe Galaga v1.9 ","description":" Deluxe Galaga v1.9 (1994 04 25)(Vigdal, Edgar)(SW)",
     "date":"1994-04-25","creator":"Vigdal, Edgar","emulator":"sae-a500p","emulator_ext":"adf",
     "language":"eng","collection":["softwarelibrary_amiga_pd",...]},
   "files":[{"name":"Deluxe_Galaga_v1.9_1994-04-25_Vigdal_Edgar_SW.adf","source":"original",
             "format":"Amiga Disk File","size":"901120","md5":"1db2a1db…"},
            {"name":"00_coverscreenshot.jpg","format":"JPEG",...},
            {"name":"screenshot_00.jpg",...}, {"name":"__ia_thumb.jpg","format":"Item Tile",...}]}
```

| Field to map | Source |
|--------------|--------|
| Name | parse `description` up to the first ` (`; fall back to `title` |
| Year | `year` / `date` |
| Author/publisher | `creator` |
| Licence | token from step 3/4 |
| Disks | files with `format == "Amiga Disk File"`. In this collection every item is a single ADF (`emulator_ext` = adf for all 2,206) |
| Cover | `00_coverscreenshot.jpg` (title screen), else `__ia_thumb.jpg`, or `https://archive.org/services/img/<identifier>` |
| Screenshots | `screenshot_NN.jpg` |
| Description text | none beyond the TOSEC name |
| Genre | not available |
| Emulation hint | `emulator` (`sae-a500p` = A500), plus flags like `[KS2.0]`, `(AGA)`, `[HD]` in the name |

**Download:** `https://archive.org/download/<identifier>/<file name>`. It answers 302 to a data node (e.g. `dn710001.ca.archive.org/0/items/…`), then 200 with `ETag` and `Last-Modified`. No login. Verify the size and `md5` from the metadata.

**Terms / politeness.** robots.txt (https://archive.org/robots.txt) only disallows `/control/` and `/report/`. The site describes its collections as for "scholarship and research purposes" (Terms page https://archive.org/about/terms.php, which renders via JS, so the exact text was not verified). IA asks heavy users not to overload it (https://blog.archive.org/2023/05/29/let-us-serve-you-but-dont-bring-us-down/). There is no published numeric rate limit. Use ≤1 req/s, back off on 429/503, and refresh the listing at most weekly.

---

## 3. Aminet (aminet.net)

**What it is.** The main Amiga software archive since 1992. It holds 86,125 packages, 7,809 of them under `game/`.

**Legal basis.** Uploads must be freely distributable; commercial software is not allowed (https://wiki.aminet.net/Uploading_instructions, https://wiki.aminet.net/Guidelines). The disclaimer says files are "freely downloadable, they are not necessarily freely distributable" (https://wiki.aminet.net/Copyright_status_and_disclaimer), so downloading for the user is fine and redistributing is not. A readme field `Distribution: Aminet` restricts redistribution to Aminet (https://wiki.aminet.net/The_Readme_file). Some former commercial games are on Aminet as full versions, e.g. `game/shoot/FatalM2.lha` (readme: "as the author, I am releasing it…"), `UltimateGloomISO.zip`, `ZombieMassacreISO.zip`. Aminet relies on uploaders and moderators. Example: `AB3D2_TKG.lha` bundles Team17's original game data, uploaded by a third party, and its permission is **not verified**. Keep a small blocklist for doubtful packages.

**robots.txt:** none (404). No published rate limit.

**Listing.** One file holds the whole archive, regenerated daily, 7.3 MB. Conditional GET is verified: `If-Modified-Since` → 304. ETag is supported.

```
GET https://aminet.net/INDEX
|
| Aminet index, created on 16-Dec-2026
|
A2KDeck.lha                    biz/dbase  671K 999 DataBase For AMWAY Distributors done In C
FatalM2.lha                    game/shoot 482K 999 Shoot 'em up style game (full version)
MVT_Chess_AGA-2.adf            game/board 880K   0 MVT AGA Chess
```

Parse with `^(\S+)\s+(\S+)\s+(\S+)\s+(\d+)\s(.*)$` → file, dir, size, age in days (999 = 999 or more), short description. Skip the 3-line header.

Other listing options:

- `https://aminet.net/RECENT` (19 KB, same format, latest uploads).
- RSS `https://aminet.net/feed`, with `<item><title>a-graph.lha (gfx/edit)</title><link>http://aminet.net/package/gfx/edit/a-graph</link><author>…</author><description>…</description>`.
- Directory HTML `https://m68k.aminet.net/game/shoot?page=N`: 50 per page, with architecture icons. The `m68k.` subdomain filter applies only to the HTML pages; `INDEX` is identical on every subdomain.
- `https://aminet.net/info/adt/ADT_AMINET.gz`: the whole archive for the Aminet Download Tool, 2,609,492 bytes gzipped (6.9 MB unpacked), made daily with the INDEX, `Accept-Ranges: bytes` (HEAD, 16 Dec 2026). Format `#adt-v2`, a line per package: `1797299119@game/board@MVT_Chess_AGA-2.adf@901120@4@1808@L@MVT AGA Chess`: upload time (seconds since 1970), directory, file, exact size in bytes, three fields whose meaning is **not verified**, short description. `ADT_RECENT_7`, `_14`, `_60` hold the latest days (14–52 KB). It would save the size request per file and stay below the cut-off below; not used yet (another parser, gzip).

**Fetching the INDEX (Dec 2026).** aminet.net (nginx behind Varnish) closes the connection before the end of a large answer. curl got 4,062,973 of 7,284,707 bytes in 0.2 s, then 1,482,752 more of a ranged request, again cut. About ten minutes later ARL got 1.78 MB, resumed to 4.13 MB, and three further ranged requests (1, 2, 4 s apart) got no byte. The pattern looks like about 4 to 5.5 MB per client within minutes (**not verified**; this was a cloud machine whose address may be shared). The certificate was aminet.net's own (Let's Encrypt), and `ftp5.de.freebsd.org/aminet/INDEX` on the same network sent the whole file in 0.13 s, so the cut is aminet.net's. Since then ARL asks again for the rest (`Range`, `If-Range`) and, when aminet.net still fails, its HTTPS mirror.

**Mirrors.** https://wiki.aminet.net/Mirrors lists eleven active mirrors; only two serve HTTP themselves, the others are "HTTP-Forward". Checked with HEAD on 16 Dec 2026, same INDEX (size, `Last-Modified`) and the same paths as aminet.net (`game/shoot/FatalM2.lha`, 493,258 bytes):

| Mirror | Server | Base address | Note |
|---|---|---|---|
| de.aminet.net | ftp.fau.de | `https://ftp.fau.de/aminet` | `https://de.aminet.net` fails and `http://de.aminet.net/INDEX` is 404; the server's name has HTTPS. `ftp5.de.freebsd.org` is not listed but gives the same `ETag`, so it is likely the same machine |
| au.aminet.net | m68k.vk3heg.net | `http://au.aminet.net` | HTTP only: HTTPS fails. Not used by ARL: over plain HTTP a game archive could be changed on the way |

`game/` subdirectories and counts:

| Playable | Count | Not playable on their own (skip) | Count |
|----------|-------|----------------------------------|-------|
| think 920, misc 846, shoot 796, role 512, wb 431, actio 419, board 313, 2play 305, jump 263, gag 178, text 124, strat 121, race 78 | 5,306 | data 896, hint 502, patch 417, edit 123 | 1,938 |
| demo (demo versions of games) | 565 | | |

**Per-package metadata.** `https://aminet.net/<dir>/<name>.readme` is plain text with headers:

```
Short:        Shoot 'em up style game (full version)
Author:       rburrows@bigfoot.com (Robin Burrows)
Uploader:     rburrows bigfoot com (Robin Burrows)
Type:         game/shoot
Architecture: m68k-amigaos
<free text>
```

Other headers seen: `Version:`, `Replaces:`, `Requires:`, `Distribution:`, `Kurz:`. Use `Architecture:` to drop `ppc-*`, `i386-aros` etc. (keep `m68k-amigaos` and `generic`). The package page `https://aminet.net/package/<dir>/<name>` shows the archive's file list ("Contents of game/shoot/AB3D2_TKG.lha", with LhA columns). Use it to detect ADFs vs. installed programs before downloading. Year: take it from the file date in the contents list or from the readme. A screenshot field exists on some packages (not verified). There is no genre field beyond the directory.

**Download.** `https://aminet.net/<dir>/<file>` is a direct 200 (`FatalM2.lha`: 493258 bytes, `ETag`, `Last-Modified`). No login. Formats: mostly `.lha` (some `.lzx`, `.zip`, `.adf`, `.dms`, `.iso.zip`). Most are Workbench programs, not bootable disks, so the launcher needs a Workbench/HDD setup to run them.

---

## 4. itch.io (free Amiga homebrew)

**What it is.** An indie store where authors upload their own games. 915 free games are tagged `amiga` (https://itch.io/games/free/tag-amiga). Many of those are PC games "in Amiga style"; only some have Amiga builds.

**Legal basis.** The author or publisher uploads and sets the price (Terms: https://itch.io/docs/legal/terms, "a non-exclusive, perpetual license to access the content … as permitted through the functionality of the Service"). **However**, the tag also contains unofficial ports of commercial IP, such as "OutRun: Amiga Edition", "Marble Madness 2" ("Port of Marble Madness 2 for amiga"), "Bomb Jack Beer Edition" and "Altered Beast". These are not clearly legal: exclude ports and remakes of third-party IP unless the rights holder is the uploader.

**robots.txt** (https://itch.io/robots.txt) disallows `/search`, `/game/download/`, `/bundle/download/`, `/checkout/` and others. The browse pages and the `/file/` endpoint used below are not disallowed. The terms have no explicit automation clause, but forbid actions that degrade the service.

**Listing (RSS, 36 per page, 26 pages):**

```
GET https://itch.io/games/free/tag-amiga.xml?page=1
<item><guid>https://theotheoderich.itch.io/settle-the-world</guid>
  <plainTitle>Settle the World (Amiga)</plainTitle>
  <imageurl>https://img.itch.zone/…/315x250%23c/Xecwvt.png</imageurl><price>$0.00</price>
  <description><![CDATA[A turn-based building and trading game … for Amiga computer. …]]></description>
  <pubDate>Wed, 26 Oct 2022 21:57:25 GMT</pubDate><updateDate>Mon, 14 Dec 2026 17:48:38 GMT</updateDate>
  <platforms></platforms></item>
```

The title has `[Free] [Strategy]` appended, which gives the genre. `<platforms>` is empty for Amiga-only builds.

**Per-game data:** `GET <game url>/data.json` returns `{"id":1763808,"title":…,"cover_image":…,"screenshots":[…],"tags":["amiga","strategy",…],"authors":[{"name":…}]}`. The game page HTML has the upload list: `data-upload_id="15254874"` with the file label "(LHA for real Amiga, unpack and play) 8.9 MB", "(64 MB HDF for emulators)". It also has the release date, genre, languages and inputs in the info table.

**Download (no login for free games; click-through emulated):**

1. `GET <game url>` (keep cookies) and read `<meta name="csrf_token" value="…">`.
2. `POST <game url>/file/<upload_id>?source=view_game&as_props=1` with `csrf_token=…` → `{"url":"https://itchio-mirror….r2.cloudflarestorage…","external":false}`. This step was verified; the file itself was not downloaded.
3. `GET` that URL. It is signed and short-lived, so fetch it immediately.

Formats seen: `.lha`, `.adf`, `.hdf`, `.zip`. Pick uploads whose name or label matches `adf|hdf|lha|lzx|dms|amiga|a500|a1200|aga|ocs`.

---

## 5. Dream17 (Team17 fan site)

**What it is.** A Team17 fan site (http://dream17.abime.net/). It offers Team17 Amiga games as ADF and IPF zips, plus CD32 ISOs. Examples: Alien Breed series, Apidya, Assassin, Body Blows, Superfrog, Worms.

**Legal basis.** amiga-news.de (2006) says you can "find all Amiga titles of the game developers for legal download at Dream17" (https://amiga-news.de/en/news/AN-2006-12-00062-EN.html). Amiga Forever lists Dream17 among the sites with games "with permission of the copyright holders" (https://www.amigaforever.com/games/). No permission statement from Team17 itself was found (**not verified**).

**robots.txt:** none. There is an RSS feed for news only (`newsfeed.php`).

**Listing.** `http://dream17.abime.net/downloads.php?cat=1` (Amiga ADFs + IPFs, 66 links) and `cat=2` (CD32 ISOs). Each row has the name, "Disk Images"/"IPF Disk Images", a size, and `download.php?id=N`. Details are at `softography.php?id=<game>&s=downloads#id<N>`; metadata such as year and description is there (not verified).

**Download.** `GET http://dream17.abime.net/download.php?id=78` → 302 `filage/download_airport_adf.zip`. It is a direct file: no login. Prefer the ADF zips; IPF needs the CAPS/SPS plug-in, which Amiberry supports (not verified here).

---

## 6. Amiga Future (amigafuture.de)

**What it is.** A German/English Amiga magazine with a download database (phpBB "dlext" extension), https://www.amigafuture.de/app.php/dlext/index. It holds 4,967 files in total. Games: 453 full versions (`cat=40…68`, by letter), plus CD full versions (`cat=14`), demos (`cat=4`) and PD (`cat=5`). Apps: full versions (`cat=9`).

**Legal basis.** The magazine got permissions and publishes them as "Vollversionen" (full versions). Cloanto lists it as a site with games "with permission of the copyright holders". Each category page states: "Ihr dürft die Software laden und nutzen, jedoch nicht an Dritte weitergeben. / You can download and use the Software, but not spread!"

**robots.txt:** it blocks only SEO crawlers (Ahrefs, Semrush…). curl's default user agent gets 403; a browser-like UA gets 200.

**Listing.** `GET https://www.amigafuture.de/app.php/dlext/index?cat=41` (20 per page, `&start=20`…). Each row has the name, a short German/English description ("Die Vollversion von A320 Airbus…") and the size. Details: `app.php/dlext/details?df_id=5620` → file name `A320Airbus.zip`, date, size, MD5 (`7d02fbcb36dc3bd73c39e3ec13948141`). Some descriptions contain double-encoded UTF-8 (`GrÃ¤mer`), so repair it. There are no year, genre or cover fields.

**Download: not working anonymously.** The details page has a form (`POST /app.php/dlext/details` with `df_id`, `cat_id`, `hotlink_id`, `form_token`, `creation_time`). Test on a PD game (`df_id=722`): POST → 302 `/app.php/dlext/load?…` → 302 back to the details page, with no file. The legend mentions traffic limits and "Free download for registered users". So downloads probably need a (free) forum account and session cookies (**not verified**). Ask Amiga Future for an API or permission before automating.

---

## Other sources checked

| Source | Result | Decision |
|--------|--------|----------|
| WHDLoad (whdload.de) | Install packages only (`/games/<Name>.lha`, ~26 KB). No game data; they need the original disks. The pages link HOL and Lemon Amiga IDs. robots.txt disallows `/games/all.html`, `/pic/`, `/originals/`. News RSS: `https://whdload.de/news.xml` | Not a game source. Useful later for installing ADFs and for cross-reference IDs |
| Games Coffer (gamescoffer.co.uk) | Claims "1631 for Download … either Public Domain/Shareware or FULL COMMERCIAL releases that I have gained permission for". Permissions are documented on `legal.php` (Gremlin, Revolution, Microids, Acid…). Listing `amigames.php?sl=a`, details `configtest.php?gd=<id>` (Kickstart, memory, screenshots). **No download links were found** on the listing or detail pages; last update 2021 | Skip until downloads are confirmed |
| Back to the Roots (back2roots.org) | 403 to curl and fetch; last news found (Dec 2007): "Our main server … is down for a while", fallback server only (https://amiga-news.de/en/news/AN-2007-12-00100-EN.html) | Exclude (unreachable) |
| Ami Sector One mirror (exotica.org.uk) | Browser-verification page, and robots.txt blocks automated agents | Exclude (no automated access) |
| Lemon Amiga | 403 to automated requests; download policy not found | Exclude (not verifiable); maybe a metadata source |
| Hall of Light (amiga.abime.net) | Database, no downloads | Metadata source only |
| Amiga Game Zone | No DNS/HTTP answer for amigagamezone.com; no other site with this name found | Not verified |
| Factor 5 (factor5.com) | Legacy Flash site, "multimedia downloads" only; no Amiga games found | Exclude |
| Team17 / Bitmap Brothers | No own download pages found; covered by Dream17 (Team17) and Amigaland (Bitmap Brothers on its licence list) | Use those |
| Amiga Forever (Cloanto) | Commercial; bundles games in the paid editions | Not a free source |
| AmigaVision, Retroplay WHDLoad packs, TOSEC, IA `softwarelibrary_amiga_games` | Contain commercial games without permission | **Exclude: not legal** |
| AmiKit | AmigaOS environment, no game catalog | Not relevant |

---

## Recommendations

**Implement first, in this order:**

1. **Amigaland:** the largest set of licensed commercial games, clean JSON, direct files.
2. **archive.org PD games (strict filter):** about 1,200 single-ADF games with screenshots.
3. **Aminet `game/`:** the largest free set and the easiest bulk listing. It also covers apps (other dirs) later.
4. **Dream17:** small, but well-known Team17 titles and trivial to implement.
5. **itch.io:** new homebrew. Implement after 1–4, with an allowlist/blocklist for ports.

Postpone Amiga Future (needs an account or permission) and Games Coffer (no download links).

**Common design.** Each source client implements:

- `list() → [Entry]` with `source_id`, `name`, `year`, `publisher`, `description`, `cover_url`, `screenshot_urls`, `genre`, `disk_count?`, `file_url(s)`, `format`, `size`, `checksum?`, `updated_at`, `licence_note`.
- `download(entry) → local path`: write to a temp file, verify the size/MD5, then move into the collection.

Cache raw responses under the app's cache directory keyed by URL, with ETag/Last-Modified. Refresh the catalog on user request or at most weekly. Never prefetch game files.

| Source | Listing endpoint | Map fields | Download steps | Politeness |
|--------|------------------|------------|----------------|------------|
| Amigaland | `wp-json/wp/v2/posts?categories=<28 game cats>&per_page=100&page=N&_fields=…,content` (7 pages); media via `wp/v2/media?include=…&per_page=100`. PD set: `wp-sitemap-posts-wpdmpro-1.xml` + detail HTML | title, Genre/Jahr tab → genre+year, publisher from logo file name, WinUAE Config → emulation preset (`A500-1.3`…), language flag, featured_media → cover, media grid → screenshots, PDFs → manuals | GET the `/wp-content/uploads/…zip` (PD: `/download/<slug>?wpdmdl=<id>`), unzip, use the TOSEC-named ADFs or the ISO/CUE | 1 req/s. Incremental with `modified_after`. HEAD with `If-None-Match` before re-download. Hide entries that vanish |
| archive.org | `services/search/v1/scrape?q=collection:softwarelibrary_amiga_pd&fields=identifier,title,description,year,creator&count=10000` (1 request), then the filter; `metadata/<id>` lazily when the user opens an item | name/year/creator/flags from the TOSEC name; `00_coverscreenshot.jpg` → cover; `screenshot_NN.jpg`; flags `[KS2.0]`, `(AGA)`, `[HD]` → emulation hints | `download/<id>/<file>.adf` (follow 302), check md5 | ≤1 req/s, back off on 429/503, UA with contact. Re-list weekly; `item_last_updated` for per-item refresh |
| Aminet | `INDEX` (conditional GET, daily at most); filter `dir` in the playable list; `.readme` lazily per entry | Short → subtitle, readme body → description, Author, Architecture filter (m68k/generic), dir → genre (think=Puzzle, shoot=Shooter, jump=Platform, role=RPG, …) | GET `/<dir>/<file>`, unpack LHA/LZX, detect ADF vs. WB program (package page contents) | 1 req/s. INDEX with ETag. Readmes cached forever (they change only with `Replaces:`) |
| Dream17 | `downloads.php?cat=1` and `cat=2` HTML (2 requests) | name, IPF/ADF variant, size; details from `softography.php` | `download.php?id=N` → 302 → zip of ADFs (prefer ADF over IPF) | 1 req/s, refresh monthly (static site) |
| itch.io | `games/free/tag-amiga.xml?page=1..26`, plus `data.json` per game | plainTitle, `[Genre]` from title, cover/screenshots from data.json, authors, updateDate | GET page (csrf + cookie) → POST `/file/<upload_id>` → GET the signed URL immediately; choose uploads that match the Amiga file patterns | 1 req/s, refresh weekly; exclude ports via a hardcoded blocklist (and later a reviewed allowlist) |

**Open points:**

- Ask Amiga Future whether an app may download on the user's behalf (and how).
- Confirm with Amigaland that a launcher downloading on the user's request counts as personal use. Their terms suggest yes, but this is not verified.
- Sample-check that archive.org strict-mode items boot in Amiberry with Kickstart 1.3.
