# Game metadata: online sources, matching, local storage

Research date: 2026-12-16. Scope: where game information comes from, how to match a local game to it,
genres, how to store it next to the game files, archive heuristics, and fetch policy.
Download sources (Amigaland, archive.org, Aminet) and Amiberry's WHDLoad database are covered in
other research documents.

How this was checked: requests with `curl` at about 1 request per second, cached in
`/workspace/arl-cache/research-metadata/`. "Not verified" marks statements that could not be checked
in this run (site blocked automated access, or the page needs a key).

Access in this run: Hall of Light (amiga.abime.net) answers every request with an Anubis
proof-of-work bot challenge (v1.28.2); lemonamiga.com and mobygames.com answer HTTP 403 to curl
and to a web-fetch tool; all other sites named below were reachable.

---

## 1. Metadata sources

### 1.1 Overview

| Source | Main fields | Access | Key needed | Data license / terms | Images |
|---|---|---|---|---|---|
| OpenRetro (openretro.org, the FS-UAE game DB; oagd.net answers 403) | name, subtitle, year, publisher, developer, players, tags (genre keywords), languages, long description, cover/back/title/5+ screenshot SHA1s, HOL/Lemon/MobyGames/Wikipedia/WHDLoad/longplay URLs, **per-variant file SHA1s**, **emulator settings** | sync API (binary, incremental), HTML, image endpoint | no (the API worked without login) | contributed data is **public domain** (site footer); `/api/` disallowed for crawlers in robots.txt | copyright stays with owners ("we like to think that's fair use") |
| whdload.de install pages | title, publisher/developer, year (©), HOL IDs, Lemon ID, memory needs, quit key, features/cheats text, author, icon PNG, install archive | HTML, one page per install | no | not stated; `robots.txt` blocks `/games/all.html`, `/whdload/`, `/pic/`, `*.lha` | icon only |
| Wikidata | label, P577 date, P136 genre, P123 publisher, P178 developer, P404 game mode, P1651 YouTube video, **external IDs** (HOL, Lemon, OpenRetro, WHDLoad, MobyGames, IGDB, LaunchBox, TGDB, ScreenScraper) | SPARQL, bulk | no (descriptive User-Agent required) | **CC0** | few, Commons only |
| Wikipedia | article text, infobox | REST/HTML | no | CC BY-SA 4.0 (attribution + share-alike) | covers mostly non-free (fair use on en.wikipedia only) |
| LaunchBox Games DB | name, year/date, overview, max players, cooperative, genres, developer, publisher, community rating + count, ESRB, video URL, Wikipedia URL, images (box front/back, screenshots, …) | **bulk `Metadata.zip`** (112 MB, updated daily) | no | not stated (not verified) | copyright owners |
| libretro-thumbnails `Commodore_-_Amiga` | box art (3,340), snaps (3,517), title screens (3,471), logos (2,517) | git repo / raw files by name | no | no license file in repo | copyright owners |
| Amiga Magazine Rack (amr.abime.net) | magazine reviews: score %, magazine, issue, date, reviewer, pages, page scans, HOL/Lemon links | HTML | no | non-profit, scans "provided in good faith"; content © AMR team | magazine scans © publishers |
| Hall of Light (amiga.abime.net) | most complete Amiga catalogue (details not verified: genre, publisher, developer, year, chipset, disks, box scans, screenshots, reviews) | HTML only, blocked by Anubis | n/a | not verified | n/a |
| Lemon Amiga | (not verified: genre, publisher, year, screenshots, covers, user rating, comments) | HTML only, blocks non-browser clients (403) | n/a | not verified | n/a |
| TheGamesDB | name, overview, release date, players, co-op, genres, developers, publishers, rating (age), YouTube, box art, fan art, banners, screenshots, title screens, clear logos; lookup by ROM hash | REST API v1; JSON dump `cdn.thegamesdb.net/json/database-latest.json` (no key, Last-Modified 2026-07-18, contents not checked) | API: **yes**, key (public or private) | API spec license GPL-3.0 (code); data terms not stated | copyright owners |
| ScreenScraper | names per region, synopsis (multi-language), publisher, developer, players, score, dates, hierarchical genres, box 2D/3D, screenshots, title, wheel, videos, **manuals**; lookup by CRC/MD5/SHA1 + file name + size | REST API v2 (XML/JSON) | **yes**: developer id/password per app + optional user login | API only in **fully free** apps, or with permission | copyright owners |
| MobyGames | very detailed genres, credits, release dates per platform, covers, screenshots, critic/user scores | REST API | **yes**, per account | free API only for not-for-profit use; credit required (search result summary; docs return 403 to tools) | copyright owners |
| IGDB (Twitch) | name, dates, genres, themes, game modes, cover, screenshots, videos, external IDs | REST API v4 | **yes**: Twitch client ID + **client secret** | free for non-commercial use under Twitch Developer Service Agreement | copyright owners |
| archive.org | manuals (280 items for `collection:gamemanuals AND amiga`), magazine scans | advancedsearch API, item downloads | no | per item; most manuals have no license → link, or keep a PDF only if it came with the user's files | copyright owners |
| YouTube | longplays, reviews | links only (from OpenRetro, LaunchBox, Wikidata P1651, TGDB) | Data API would need a key; not needed for links | YouTube ToS: no downloading | n/a |

Image rule for all sources: covers, screenshots and scans are copyrighted. Fetch them at runtime
for the user's own collection and store them on the user's stick; never put them in the repository
or in release packages.

### 1.2 OpenRetro / FS-UAE game database

The richest machine-readable source for Amiga, and the only one with emulator settings.

- Structure: a **game** entry (`_type: "1"`) and many **variant** entries (`_type: "2"`,
  `parent_uuid` → game). Variants come from TOSEC ADF/IPF sets, WHDLoad installs and manual entries.
- Sync API (used by FS-UAE Launcher, source: `fsgs/ogd/GameDatabaseSynchronizer.py` in
  github.com/FrodeSolheim/fs-uae-launcher):
  - `GET https://openretro.org/api/sync` → `{"database": {"version": 17}, "games": {"amiga": {"sync": 730652}, …}}`
  - `GET https://openretro.org/api/sync/amiga/games?v=3&sync=<last id>` → binary pages of 500
    records: `uint32 sync_id | 16 bytes uuid | uint32 size | zlib(JSON)`; size 0 = deleted. One page
    was 216 KB. Repeat with the last `sync_id` until the response is empty (incremental updates).
  - `GET /api/sync/amiga/ratings?from=<time>` → user ratings (JSON).
  - The launcher sends HTTP basic auth if the user has an OpenRetro login; the request above
    worked without it.
- Images: `https://openretro.org/image/<sha1>` with size arguments `?s=1x`, `?s=512&f=jpg`,
  `?w=480&h=640&t=cc&f=jpg` (from `arcade/glui/imageloader.py`). SHA1s come from `front_sha1`,
  `__back_sha1`, `title_sha1`, `screen1_sha1`…`screen5_sha1`, `banner_sha1`.
- Policy: `https://openretro.org/robots.txt` says "Crawlers are welcome to the games, the browser's
  lists and the news" and disallows `/api/`, `/*/edit`, `/*/files`, `/*/docs`, `/search`. A launcher
  that syncs for its user is a client like FS-UAE Launcher, not a crawler, but this is a third-party
  client: **ask the maintainer (support page) before using the sync API**, and identify the client
  in the User-Agent.
- Catalogue size: the A–Z browse pages list **2,974** Amiga games (2026-12-16). For this research
  one sync page was fetched (before reading robots.txt); no further bulk download.
- Data license (footer of every page): "By submitting information, you disclaim copyright … this
  work is put into the public domain … Works which are copyrightable in themselves, such as images
  … will still retain their copyright."
- Also lists legal download pages per variant (`download_page`), and checked-game lists for
  Amigaland, AmigaFuture, Back to the Roots, AMI Sector One.

Sample game record (decoded from the sync API, description shortened):

```json
{"_type": "1", "game_name": "Nebulus 2", "game_subtitle": "Pogo a Gogo", "year": "1991",
 "publisher": "21st Century", "developer": "Infernal Byte Systems", "players": "1 - 3 (1)",
 "tags": "climber, navigation, reaction, sideways, tower", "languages": "en",
 "__long_description": "This is a sequel to highly rated Nebulus …",
 "front_sha1": "ea0146231fd195a767fee25385ff6449d2a3747f", "title_sha1": "eb1b4ff1…",
 "screen1_sha1": "6900ae80…", "hol_url": "http://hol.abime.net/950",
 "lemon_url": "http://www.lemonamiga.com/?game_id=1279",
 "mobygames_url": "http://www.mobygames.com/game/nebulus-2-pogo-a-gogo",
 "longplay_url": "https://www.youtube.com/watch?v=BiKMLxWopVM", "floppy_drive_count": "1",
 "viewport": "74 * 640 384 = 74 56 640 384, 42 30 694 470 = 42 30 702 446"}
```

Sample variant records:

```json
{"_type": "2", "parent_uuid": "609c31e6-17ab-57e6-9159-a1c47a2f08bf", "variant_name": "ADF, cp manual code",
 "file_list": "[{\"name\": \"Black Crypt (1992)(Electronic Arts)(Disk 1 of 3)[cp manual code].adf\",
   \"sha1\": \"d5bcbc70c3281e26dd3100bc9ad99273b803049b\", \"size\": 901120}, …]",
 "protection": "Manual", "variant_notice": "The download from Back To The Roots includes the necessary manual codes."}
{"_type": "2", "variant_name": "WHDLoad, v1.0, 1539", "amiga_model": "A1200", "kickstart": "2.0+",
 "fast_memory": "8192", "whdload_args": "SierraSoccer.slave PRELOAD",
 "whdload_icon": "SierraSoccer/SierraSoccer.info", "whdload_url": "http://whdload.de/games/SierraSoccer.html",
 "file_list": "[{\"name\": \"DH0/SierraSoccer/SierraSoccer.slave\", \"sha1\": \"9065a464…\", \"size\": 1368}, …]"}
```

In one page (70 games, 353 variants): `wikipedia_url` 64/70, `longplay_url` 39/70,
`__long_description` only 16/70. Emulator keys: `chipset`, `amiga_model`, `kickstart`,
`chip_memory`, `slow_memory`, `fast_memory`, `video_standard`, `floppy_drive_count`, `viewport`,
`joystick_port_0..4_mode`, `whdload_args`, `requirements`, `protection`. Files: 726 IPF, 112 ADF, no DMS.

### 1.3 whdload.de install pages

`https://whdload.de/games/<Name>.html` (`<Name>` = install name, normally the slave name, e.g.
`Turrican2`). One HTML request per install. Excerpt (Turrican2.html):

```html
<tr><td align=right>Hall Of Light</td><td><A HREF="http://hol.abime.net/1535">1535</A> <A HREF="http://hol.abime.net/1536">1536</A></td></tr>
<tr><td align=right>Lemon Amiga</td><td><A HREF="https://www.lemonamiga.com/games/details.php?id=1081">1081</A></td></tr>
```

Text part: "This install is for "Turrican 2" © 1991 Factor 5 / Rainbow Arts", features (save
high scores, quit key, cheats, level select), "The installed program requires 0.5 MB ChipMem and
0.5 MB OtherMem", tooltypes (`QuitKey`, `Custom1`, `NTSC`, …), icon `ico/Turrican2.png`.
Useful for: HOL/Lemon IDs per WHDLoad slave, memory needs, keys/cheats ("instructions" field).

### 1.4 Wikidata (crosswalk of IDs)

Properties (looked up with `wbsearchentities`): P4671 Hall of Light ID, P4846 Lemon Amiga ID,
P7683 OpenRetro Game Database ID (UUID), P12225 WHDLoad database ID (whdload.de page name),
P11688 MobyGames game ID (P1933 = former slug scheme), P5794 IGDB game ID, P7785 LaunchBox game ID,
P7622 TheGamesDB game ID, P7756 ScreenScraper game ID. Amiga platform item: Q100047.

Coverage (SPARQL, 2026-12-16):

| Items with HOL ID | + Lemon ID | + OpenRetro ID | + WHDLoad ID | + MobyGames ID | + en.wikipedia article |
|---|---|---|---|---|---|
| 5,778 | 3,796 | 3,180 | 2,400 | 2,433 | 1,674 |

Only 1,864 items have `P400 = Q100047` and `P31/P279* = video game`, so "has a HOL ID" is the
better marker for "Amiga game". Of those 1,864, only 5 have a LaunchBox ID and 10 a ScreenScraper ID.

Sample query and one result row:

```sparql
SELECT ?g ?hol ?lemon ?ore ?whd ?moby ?date WHERE {
  ?g wdt:P4671 "1535" .
  OPTIONAL { ?g wdt:P4671 ?hol } OPTIONAL { ?g wdt:P4846 ?lemon } OPTIONAL { ?g wdt:P7683 ?ore }
  OPTIONAL { ?g wdt:P12225 ?whd } OPTIONAL { ?g wdt:P11688 ?moby } OPTIONAL { ?g wdt:P577 ?date } }
```
```
g=Q2269628 hol=1535|1536|6522 lemon=1081|4153 ore=e3aa812b-7b9a-5c21-8bdd-bb3881e6f697
whd=Turrican2Demo moby=6468 date=1991-01-01
```

Note the cardinalities: one Wikidata item has several HOL IDs (HOL has one entry per release,
e.g. OCS, AGA, CDTV) and several Lemon IDs; the WHDLoad ID can point to the demo install. All
~5,800 rows fit in one query (60 s limit), so the whole crosswalk is one request. Being CC0, a
snapshot can be shipped with the app.

### 1.5 LaunchBox Games Database

- `https://gamesdb.launchbox-app.com/Metadata.zip`: 111,911,941 bytes, `Last-Modified: Tue, 15 Dec 2026`
  (updated daily, supports conditional GET). Contents (from the zip directory): `Metadata.xml`
  (530 MB unpacked), `Mame.xml`, `Files.xml`, `Platforms.xml`.
- Fields seen in `<Game>`: Name, ReleaseYear, ReleaseDate, Overview, MaxPlayers, ReleaseType,
  Cooperative, VideoURL, DatabaseID, CommunityRating, CommunityRatingCount, Platform, ESRB, Genres
  (`;`-separated), Developer, Publisher, WikipediaURL. Overview present in 92 % of the first 5,881
  games. Images are separate `<GameImage>` records (DatabaseID, FileName, Type, Region, CRC32)
  served from `https://images.launchbox-app.com/<FileName>` (not verified in this run; they are
  after the first 7 MB of the XML). Platform name `Commodore Amiga` (not verified).
- Genre values (all platforms, first 5,881 games): Action, Adventure, Shooter, Platform, Puzzle,
  Sports, Strategy, Racing, Role-Playing, Construction and Management Simulation, Compilation,
  Education, Fighting, Board Game, Flight Simulator, Beat 'em Up, Life Simulation, Casino, Quiz,
  Horror, Vehicle Simulation, Music, Sandbox, Pinball, MMO, Visual Novel, Stealth, Party.
- Terms: no license found for the dump (search; GNOME wiki lists it as "unknown"). Use for the
  user's own library; do not redistribute.

```xml
<Game><Name>3D Atlas</Name><ReleaseYear>1994</ReleaseYear><Overview>…</Overview><MaxPlayers>1</MaxPlayers>
<Cooperative>false</Cooperative><VideoURL>https://www.youtube.com/watch?v=RZ-pph55Ui4</VideoURL>
<DatabaseID>219683</DatabaseID><CommunityRating>3.338</CommunityRating><CommunityRatingCount>34</CommunityRatingCount>
<Platform>3DO Interactive Multiplayer</Platform><Genres>Education</Genres><Developer>…</Developer></Game>
```

### 1.6 libretro-thumbnails

- Repo `github.com/libretro-thumbnails/Commodore_-_Amiga` (1.7 GB, last push 2026-11-06, no
  license file). One GitHub tree call lists all 12,846 paths (not truncated).
- Raw file: `https://raw.githubusercontent.com/libretro-thumbnails/Commodore_-_Amiga/master/Named_Boxarts/Turrican%20II%20-%20The%20Final%20Fight.png`
  (200, ETag, 143 KB). `thumbnails.libretro.com` returned 404 for Amiga.
- Names follow libretro playlist names (No-Intro style, e.g. `Turrican II - The Final Fight (Europe) (AGA).png`,
  plus plain titles); characters ``&*/:`<>?\|"`` are replaced by `_` (README).
- The matching DAT `libretro-database/dat/Commodore - Amiga.dat` has 3,142 IPF entries with
  CRC/MD5/SHA1 and No-Intro names; it can map an IPF hash to the thumbnail name.

### 1.7 Amiga Magazine Rack

`https://amr.abime.net/review_<id>` (IDs linked from OpenRetro game pages). Fields: game name,
issue ("Amiga Format 18 (Jan 1991)"), publisher, rating (76 %), price, reviewer, pages,
verification status, HOL and Lemon links, list of other reviews of the same game with scores.
No API; `robots.txt` allows review pages. Use: store magazine name, score and URL (facts + link);
don't copy scans.

### 1.8 Sites to link only

- **Hall of Light**: no API or dump found (web search). Anubis challenge for every request.
  Store the HOL ID (from OpenRetro, whdload.de, Wikidata, igame.data) and show a link
  `https://amiga.abime.net/<id>`. Solving the challenge programmatically would circumvent the
  site's bot protection – don't.
- **Lemon Amiga**: 403 to non-browser clients; terms not verified. Link
  `https://www.lemonamiga.com/games/details.php?id=<id>`.
- **MobyGames**: website and API docs return 403 to tools. From search results: free API key for
  not-for-profit use via account profile; commercial use by request; MobyPro doubles the hourly
  limit; base limit not verified (a forum post says 720/h). Keys are per user → optional,
  user-supplied key only.

### 1.9 APIs that need keys (optional plug-ins)

| API | Example request | Key shipping | Limits |
|---|---|---|---|
| TheGamesDB | `GET https://api.thegamesdb.net/v1/Games/ByGameHash?apikey=…&hash=<md5>&filter[type]=md5`; `GET /v1/Games/Images?apikey=…&games_id=…&filter[type]=boxart,screenshot,titlescreen` | public key per app, limited per IP (forum, not verified); private keys are per user | monthly allowance per key, returned in each response (`remaining_monthly_allowance`, `allowance_refresh_timer: 2592000`) |
| ScreenScraper | `GET https://api.screenscraper.fr/api2/jeuInfos.php?devid=…&devpassword=…&softname=…&ssid=…&sspassword=…&output=json&systemeid=…&romtype=rom&romnom=<file>&romtaille=<size>&crc=…&md5=…&sha1=…` | developer id/password per app, requested on their forum; users add their own login for more quota | per-user threads, requests/minute and requests/day (`maxrequestspermin`, `maxrequestsperday` in `ssuserInfos.php`); quota handling by the client is mandatory |
| IGDB | `POST https://api.igdb.com/v4/games` with `Client-ID` + `Authorization: Bearer`, body `fields name,first_release_date,genres.name,cover.image_id; search "Turrican";` (Amiga platform id 16, not verified) | needs a confidential **client secret** → cannot be shipped in an open-source app; each user would need own Twitch app, or a project-run proxy | 4 requests/s, max 8 open requests, 429 above |
| MobyGames | `GET https://api.mobygames.com/v1/games?title=…&platform=…&api_key=…` (not verified) | per-user key | not verified |

The ScreenScraper Amiga `systemeid` is 64 (not verified; the system list needs dev credentials).
ScreenScraper genres have a `parentid` (two levels) and a "main genre" flag; it also serves manuals
(`mediaManuelJeu.php`) and videos.

### 1.10 Field coverage

Legend: ● good, ○ partial/sparse, – none. "Local" = archive contents and file names.

| Field | OpenRetro | LaunchBox | Wikidata | whdload.de | libretro | AMR | Local |
|---|---|---|---|---|---|---|---|
| Name | ● | ● | ● | ● | ○ (file names) | ● | ○ |
| Year | ● | ● | ● | ● (©) | – | ○ | ○ (TOSEC) |
| Description | ○ (sparse) | ● | – (Wikipedia: ○, CC BY-SA) | ○ (features) | – | – | ○ (txt) |
| Cover | ● | ● | – | – | ● | – | ○ |
| Screenshots / title | ● | ● | – | – | ● | – | ○ |
| Genre | ● (tags) | ● | ○ | – | – | – | – |
| Publisher / developer | ● | ● | ● | ● | – | ○ | ○ (TOSEC) |
| Players | ● | ● (max) | ○ | – | – | – | – |
| Controls / keys | ○ (joystick modes, FAQ) | – | – | ● (keys, cheats) | – | – | ○ (readme) |
| Manual | – (docs pages blocked by robots) | – | – | – | – | – | ○ (pdf/txt) |
| Ratings | ○ (users) | ● (community) | – | – | – | ● (magazines) | – |
| Reviews | ○ (links) | – | – | – | – | ● (links) | – |
| Videos | ○ (longplay) | ○ | ○ (P1651) | – | – | – | – |
| Emulator settings | ● (per variant) | – | – | ○ (memory) | – | – | ○ (.info tooltypes) |
| Disk images ↔ game | ● (SHA1 per file) | – | – | – | ○ (IPF DAT) | – | – |

---

## 2. Matching a local game to an entry

### 2.1 IDs that link sources

| ID | Found in | Notes |
|---|---|---|
| OpenRetro game/variant UUID | OpenRetro, Wikidata P7683 | variant UUID identifies a disk set |
| HOL ID | OpenRetro `hol_url`, whdload.de, Wikidata P4671, AMR, igame.data | one per release → many per game |
| Lemon ID | OpenRetro `lemon_url`, whdload.de, Wikidata P4846, AMR, igame.data | sometimes several per game |
| WHDLoad page name | OpenRetro `whdload_url`, Wikidata P12225 | = install name, usually = slave base name |
| MobyGames | OpenRetro `mobygames_url` (old slug), Wikidata P1933/P11688 | |
| Wikipedia URL | OpenRetro, LaunchBox `WikipediaURL`, Wikidata sitelinks | bridge to LaunchBox entries |
| LaunchBox / TGDB / ScreenScraper / IGDB IDs | Wikidata (rare for Amiga) | match these sources by name + year instead |

Join path: local file → (hash or name) → OpenRetro variant → game → HOL/Lemon/Moby/Wikipedia →
Wikidata item → other IDs. LaunchBox is joined by Wikipedia URL, else by normalized name + year.

### 2.2 Checksums

| Local file | What to hash | Matches |
|---|---|---|
| `.adf` | SHA1 (and CRC32, MD5 – cheap) of the whole file | OpenRetro ADF variants, TOSEC DATs |
| `.adz` (gzip) | the unpacked ADF | FS-UAE does this (`GzipHandler` renames to `.adf`) |
| `.dms` | **both** the `.dms` file (TOSEC DMS sets, archive listings) and the unpacked ADF (OpenRetro ADF variants) | DMS may hold fewer than 80 tracks; also try the unpacked image padded to 901,120 bytes (not verified) |
| `.ipf` | whole file | OpenRetro IPF variants (most variants), libretro DAT (No-Intro names) |
| WHDLoad `.lha`/`.lzx`/`.zip` | each entry (path relative to the install dir), especially `*.slave` | OpenRetro `file_list` (`DH0/<Dir>/<File>`); archive hash only for Amiberry's DB (other document) |
| `.zip`/`.7z`/ISO with disk images | each disk image inside, not the container | container hashes change with compression |

Hash before the first launch and store the hashes in the game's metadata file: games that save
high scores to disk change the ADF and later hashes no longer match.

### 2.3 Names

- **TOSEC** (`https://www.tosecdev.org/tosec-naming-convention`):
  `Title version (demo) (date)(publisher)(system)(video)(country)(language)(copyright)(devstatus)(media type)(media label)[cr][f][h][m][p][t][tr][o][u][v][b][a][!][more info]`
  e.g. `Black Crypt (1992)(Electronic Arts)(Disk 1 of 3)[cp manual code].adf`. Gives title, year,
  publisher, disk number, language (ISO 639-1), country (ISO 3166-1). Strip `[...]` dump flags for
  matching; keep them to pick the variant.
- **No-Intro** (libretro DAT and thumbnails): `Turrican II - The Final Fight (Europe) (AGA) (Disk 2).ipf`.
- **WHDLoad archives** (Retroplay-style, no published spec found): `<Name>_v<version>[_<flags>][_<4 digits>].lha`,
  e.g. `Agony_v2.1_0960.lha`, `Apprentice_v1.3_2288.lha` (forum examples). `<Name>` is CamelCase
  without spaces (`Turrican2`), flags like `AGA`, `CD32`, `NTSC`, language codes (`De`, `Fr`,
  `It`, …), `Files`, `Image`, `Demo` (meaning of every flag not verified). The 4-digit number is
  not the HOL or Lemon ID (checked for Agony, Apprentice, SierraSoccer); OpenRetro WHDLoad variant
  names carry a number in the same position (`WHDLoad, v1.0, 1539`), so keep it as a match hint.
- **whdload.de install package**: `<Name>.lha` (e.g. `Turrican2.lha`), `<Name>` = page name.

### 2.4 Normalization

1. Unicode NFKD, drop accents, lower case; `&` → `and`; `'` and `’` removed.
2. Split CamelCase and letter/digit borders (`Turrican2` → `turrican 2`, `SWIV` stays).
3. Roman numerals I–XX as separate words → digits (`ii` → `2`).
4. Remove leading articles (`the`, `a`, `an`, `der`, `die`, `das`, `le`, `la`, `les`) and
   trailing `, The`.
5. Remove TOSEC/No-Intro parentheses and brackets, WHDLoad version/flag/number suffixes, disk tokens
   (`disk 1 of 3`, `disk1`, `side a`, `-1`/`_d1` at the end).
6. Punctuation → space, collapse spaces.
7. Keys per title: `full` ("turrican 2 final fight"), `main` (before ` - ` or `:` → "turrican 2"),
   `compact` (`full` without spaces → compare with WHDLoad names), plus flags (AGA, CD32, language).

Fuzzy score: token-set similarity (normalized Levenshtein on sorted tokens, or Jaro-Winkler),
plus bonuses: year equal (±1), publisher token match, same chipset flag. Penalty when a number
differs (`turrican 2` vs `turrican 3` must never match automatically).

### 2.5 Matching algorithm

Per local game (a set of files), stop at the first confident result:

1. **Embedded IDs**: `igame.data` (`hol=`, `lemon=`), an existing metadata file written by this
   launcher, or an OpenRetro UUID in a `.fs-uae` config → exact.
2. **Hash**: SHA1 of each disk image / of the `.slave` → OpenRetro variant (`file_list`). All disks
   of a set match the same variant → exact; some match → exact game, variant uncertain.
3. **WHDLoad name**: slave base name / archive `<Name>` → Wikidata P12225 / OpenRetro `whdload_url`
   → game. Compare `compact` keys.
4. **Title + year + publisher** from TOSEC/No-Intro/archive name → exact `full` key match in the
   local index (OpenRetro names + Wikidata labels + LaunchBox names) → confident if year or
   publisher agrees.
5. **Fuzzy**: score ≥ 0.92 and clear gap (≥ 0.05) to the second candidate → accept; 0.75–0.92 →
   show candidates to the user ("Is this …?"); below → unmatched (local data only).
6. Store result, method and score (`x-arl-match: sha1|whdload|title|fuzzy|user`) so later runs
   don't redo it and the user can fix wrong matches.

All candidate lookups run against local indexes built from bulk data (OpenRetro sync, Wikidata
crosswalk, LaunchBox subset, libretro file list); no per-game search requests.

---

## 3. Genres

### 3.1 Source taxonomies

- **OpenRetro**: no fixed genres, free keyword tags (`https://openretro.org/tags-and-keywords`, a
  draft): main genres (Adventure, Cards, Platform, Puzzle, Racing, Reaction, RPG, Shooter, Sport,
  Strategy), sub-genres (Action, Bat and Ball, JumpOnThings, Run-and-gun), themes (Fantasy, Sci-Fi,
  Medieval, WW2, Football/Soccer, Golf, Cars, Airplanes, …), viewpoint (Isometric, Behind,
  Cockpit, First Person, Sideways, Top Down), scrolling (Horizontal, Vertical, Multi-Directional,
  Flip-Screen, Autoscroll), multiplayer (competitive, cooperative, solitaire), misc. Defined
  combinations: `shootemup` (+`vertical`/`horizontal`) only for Xenon-2/Project-X-style games,
  `beatemup` vs `fighting`, `racing` + `topdown`/`behind`/`cockpit`.
- **LaunchBox / TheGamesDB**: flat list (see 1.5), several per game.
- **ScreenScraper**: two levels (`parentid`), multi-language names (list not fetched; needs key).
- **MobyGames**: several facets – basic genres (Action, Adventure, Racing/Driving, Role-Playing,
  Simulation, Sports, Strategy/Tactics, Puzzle, Educational, Compilation, …), plus perspective,
  gameplay (Arcade, Platform, Shooter, Beat 'em up, …), setting, sports/vehicular themes (facet
  names from search results; full list not verified, site returns 403).
- **Hall of Light, Lemon Amiga**: genre labels like "Shoot'em Up", "Platform", "Beat'em Up",
  "Sport", "Puzzle" (exact lists not verified; sites blocked).

Because two taxonomies could not be read, the mapping below works on **keywords in any source
label** (normalized), not on exact label lists.

### 3.2 Measured sizes (OpenRetro tag pages, 2,974 published Amiga games)

| Tag | Games | Tag | Games | Tag | Games |
|---|---|---|---|---|---|
| shooter | 508 | puzzle | 249 | text | 100 |
| platform | 431 | action | 200 | pointandclick | 90 |
| adventure | 338 | racing | 175 | maze | 77 |
| sports | 304 | rpg | 124 | wargame | 63 |
| strategy | 266 | beatemup | 114 | turnbased | 49 |
| shootemup | 112 | reaction | 112 | educational | 39 |
| football | 110 | simulation | 106 | batandball / flight | 27 / 27 |
| cards / board | 25 / 25 | golf | 23 | pinball / tennis | 17 / 17 |
| fighting | 15 | management | 13 | boxing | 11 |

Overlaps: shooter∩topdown 137, shooter∩platform 67, shooter∩shootemup 87, shootemup∩horizontal 64,
shootemup∩vertical 49, adventure∩text 100, adventure∩pointandclick 90, strategy∩wargame 56,
sports∩football 105, racing∩topdown 41, platform∩puzzle 37, beatemup∩horizontal 47,
simulation∩flight 22. The main-genre tags cover nearly all games (sum ≈ 2,800 with overlaps).
Scaling to ~5,000 games: factor ≈ 1.7. Flat top-level genres would give ~850 shooters and ~730
platformers – too many, hence the tree.

### 3.3 Proposed genre tree

Stable IDs (`shooter/shmup/horizontal`) are stored; display names are translatable. Estimated
counts for 5,000 games (from 3.2 × 1.7, rough). Max three levels; level 3 only where a level-2
node would exceed ~200.

Format: **Level 1** (≈ total): level 2 ≈ count; level 3 in brackets.

- **Platform** (605): jump and run (mascot/cute) 180 · action platform (melee/weapons) 200 ·
  puzzle platform 65 · single-screen and flip-screen 100 · cinematic and climbing (Prince of
  Persia, Flashback, Nebulus) 60
- **Shooter** (670): shoot 'em up 235 [horizontal 110 · vertical 85 · other: into-screen, fixed,
  multi-directional 40] · run and gun (platform shooter) 115 · top-down and isometric 230 ·
  first-person and 3D 60 · gallery and target 30
- **Fighting** (220): scrolling beat 'em up 110 · one-on-one fighting 110
- **Arcade** (235): bat and ball 45 · maze 60 · single-screen arcade 100 · pinball 30 · other
  action games (games whose sources say only "Action": 625 AmigaVision titles, Aminet's
  game/actio, 161 Amigaland posts)
- **Action-adventure** (100): no split
- **Adventure** (445): point-and-click 150 · text and illustrated text 170 · other graphic
  adventure (icon/parser, interactive movie) 125
- **Role-playing** (210): first-person dungeon 90 · party and overhead 80 · action RPG 40
- **Strategy** (425): real-time and god games 80 · turn-based and 4X 100 · wargames 95 ·
  economy, trading and management 120 · tactics and squad 30
- **Simulation** (180): flight and space combat 90 · vehicles, naval and tanks 50 · life and other 40
- **Racing** (300): behind-view 150 · top-down 70 · motorbikes and other vehicles 50 · vehicular combat 30
- **Sports** (510): football (soccer) 180 [action 95 · management 85] · team ball sports (US
  football, basketball, hockey, rugby, cricket, baseball) 80 · golf, cue and target (snooker,
  pool, darts, bowling) 70 · racket 30 · combat sports (boxing, wrestling) 30 · multi-event,
  winter and extreme 70 · other sports and sports management 50
- **Puzzle** (370): falling blocks and matching 100 · action puzzle (Lemmings, Pipe Mania) 100 ·
  logic, tile and maze 120 · word, quiz and trivia 50
- **Board, cards and casino** (95): chess and board games 45 · cards and casino 50
- **Educational and kids** (70): no split
- **Other**: compilations and labels that name no genre (Music, Horror, Party alone)

Games of which no source names a genre are not in Other: the Genres tree lists them last, under
"Genre not known" (`GenreClassifier::UNKNOWN`), so that Other stays small.

Each game gets one **primary** leaf (shown in genre browsing) and may get secondary leaves (shown
in filters). Demos, disk magazines and applications are not genres; they are a separate
"Kind" category (Game / Demo / Application / Disk magazine).

### 3.4 Mapping rules

Normalize a source label (lower case, remove `'`, `-`, spaces → `shootemup`, `beatemup`,
`pointandclick`) and apply the first matching rule. Combine with other tags of the same game
(e.g. viewpoint) where the rule says so.

| Source labels / tags (any source) | Leaf |
|---|---|
| `shootemup` + `horizontal` / + `vertical` / alone | shooter/shmup/horizontal, …/vertical, …/other |
| `shooter`/`shooting` + `platform` or `runandgun` | shooter/run-and-gun |
| `shooter` + (`topdown` or `isometric`) | shooter/top-down |
| `shooter` + (`firstperson` or `3d`); MobyGames 1st-person + Shooter | shooter/first-person |
| `lightgun`, `gallery`, `target` | shooter/gallery |
| `beatemup` (LaunchBox "Beat 'em Up") | fighting/beat-em-up |
| `fighting` (LaunchBox "Fighting") | fighting/one-on-one |
| `batandball`, `breakout`; `pinball` | arcade/bat-and-ball; arcade/pinball |
| `maze` + (`reaction` or `action`) | arcade/maze |
| `reaction` (OpenRetro), MobyGames "Arcade" with no other genre | arcade/single-screen |
| `platform` + `puzzle` | platform/puzzle |
| `platform` + `flipscreen` | platform/single-screen |
| `platform` + (`climber` or `cinematic` or `rotoscoped`) | platform/cinematic |
| `platform` + `cute`/`jumponthings` | platform/jump-and-run |
| `platform` (rest) | platform/action |
| `actionadventure`, `adventure` + `action` | action-adventure |
| `pointandclick`; `text`, `textadventure`, `interactivefiction` | adventure/point-and-click; adventure/text |
| `adventure` (rest), "Visual Novel" | adventure/other |
| `rpg`/`roleplaying` + (`firstperson` or `dungeon`) | rpg/dungeon |
| `rpg` + `action` | rpg/action |
| `rpg` (rest) | rpg/party |
| `wargame` | strategy/wargames |
| `strategy` + (`realtime` or `godgame`) | strategy/real-time |
| `strategy` + `turnbased`, "4X" | strategy/turn-based |
| `management`, `trading`, `economy`, LaunchBox "Construction and Management Simulation" | strategy/economy (sports management → sports, below) |
| `tactical`, `squad` | strategy/tactics |
| `flight`, `space` + `simulation`, LaunchBox "Flight Simulator" | simulation/flight |
| `simulation` + (`tank`, `submarine`, `boats`), "Vehicle Simulation" | simulation/vehicles |
| "Life Simulation", `simulation` (rest) | simulation/life |
| `racing` + `topdown` | racing/top-down |
| `racing` + `motorbikes`/boats; `racing` + `combat` (MobyGames "Vehicular combat") | racing/motorbikes; racing/vehicular-combat |
| `racing`, "Racing / Driving" (rest) | racing/behind-view |
| `football`/`soccer` + `management` | sports/football/management |
| `football`/`soccer` | sports/football/action |
| `americanfootball`, `basketball`, `icehockey`, `rugby`, `cricket`, `baseball` | sports/team |
| `golf`/`snooker`/`pool`/`darts`/`bowling`; `tennis`/`squash`; `boxing`/`wrestling`; `olympics`/`winter`/`skiing`/`athletics` | sports/golf-cue-target; sports/racket; sports/combat; sports/multi-event |
| `sports`/`sport` (rest) | sports/other |
| `tetris`, `fallingblocks`, `match3`, `columns` | puzzle/falling-blocks |
| `puzzle` + (`action` or `reaction` or `realtime`) | puzzle/action |
| `quiz`, `trivia`, `word`, LaunchBox "Quiz" | puzzle/word-quiz |
| `puzzle` (rest) | puzzle/logic |
| `chess`, `board`, "Board Game"; `cards`, `casino`, `gambling` | board/board; board/cards-casino |
| `educational`, `education`, `kids` | educational |
| `compilation` | other (and mark as compilation) |
| `action` alone | use the next source; else arcade/action (other action games) |
| `music`, `horror`, `stealth`, `sandbox`, `party` | use the next tag; else other |

Order of sources for the genre: OpenRetro tags → LaunchBox genres → Wikidata P136 labels →
user. Keep the source labels in the metadata file so the mapping can be re-run when the tree changes.

### 3.5 As built (fix-genres, 2026-12-16)

The code is `GenreMapper` (`crates/arl-metadata/src/genre.rs`); its rule tables are the reference,
this is a summary.

- **Naming**: rows that name a sub-genre ("puzzle-platform game") name it fully (`Sub`); the
  "(rest)" rows and plain "Shoot 'em up" or "Football" name the main genre and take its largest
  sub-genre as a default (`Main`); "Action", "Simulation", "Arcade" alone and `other` name no
  genre of their own (`Weak`).
- **Sources merged**: user, AmigaVision, online catalog, Wikidata, local files. The first source
  whose labels name a genre of their own (`Main` or `Sub`) gives the genre; where it names only the
  main genre, the labels of the sources after it and the game's title may name a sub-genre of the
  same main genre ("Sports" with "association football video game", "RPG" with the title
  "Dungeon Master"). When no source names one of its own, any of them or the title may.
- **Hints**: a label `about:<text>` (Aminet's one-line descriptions, the title in the merge) only
  narrows or fills in, never changes the main genre that labels name. Titles placed the main
  genre the same way as the sources' labels for 89 % of the games that have labels (survey below).
- **Vocabulary**: every genre of the Wikidata snapshot but themes and settings (science fiction,
  cyberpunk, Christmas, …: 33 labels) maps to the tree (test `every_wikidata_genre_is_mapped_or_a_theme`);
  Amigaland's German labels with their misspellings ("Adventrue", "Stretegie", "Jum´n Run",
  "Politsimulation"); AmigaVision's subcategories ("Editor" makes the title an application);
  names of games that gave a style its name ("Tetris clone", "Boulderdash clone", "R-Type").
- **Aminet directories**: actio "Action", board "Tabletop game" (board, card and table games,
  `Main`), jump "Platform", race "Racing", role "RPG", shoot "Shooter", strat "Strategy", text
  "Text Adventure", think "Thinking game" (puzzle unless the description says chess, cards …,
  `Weak`); 2play, demo, misc and wb name no genre, their descriptions may. game/gag and packages
  whose description says movie, slide show, music, pictures, editor, tools … are demos or
  applications, not games.
- **archive.org**: the TOSEC list has no subjects; the flag `[SEUCK]` (Shoot-'Em-Up Construction
  Kit) gives shooter/shmup/vertical.
- **Online games** get the genre of their entry when the catalog is read, before the metadata
  service enriches them (thousands of online games take hours).

Survey of 281 TOSEC-style names of well-known games, 144 WHDLoad archives of well-known games and
120 random WHDLoad archives, through matcher, providers and merge (Amiberry's WHDLoad database,
archive hashes as the hash job finds them), and of the lists of Amigaland (689 entries), archive.org
(1,193) and Aminet (5,116), fetched once on 2026-12-16:

| Set | Before: Other | Before: no genre | After: Other | After: Genre not known | After: sub-genre named, not the default |
|---|---|---|---|---|---|
| TOSEC names, well-known | 3 % | 8 % | 0 % | 3 % | 52 % |
| WHDLoad archives, well-known | 3 % | 1 % | 0 % | 1 % | 52 % |
| WHDLoad archives, random | 6 % | 44 % | 0 % | 42 % | 21 % |
| Amigaland | 11 % | 1 % | 0 % | 0 % | 42 % |
| archive.org | 4 % | 75 % | 0 % | 56 % | 21 % |
| Aminet | 6 % | 40 % | 0 % | 21 % (and 5 % applications, 1 % demos) | 27 % |

Before, "no genre" was listed under Other too, and so was every online game until the metadata
service had enriched it. What is left without a genre has no genre in any source we have:
AmigaVision leaves 1,358 games without subcategory, the Wikidata snapshot has no P136 for 3,792 of
5,750 items, archive.org's public-domain list has only TOSEC names. LaunchBox or TheGamesDB data
(decision: once their permission arrives) or OpenRetro's tags would fill most of it.

---

## 4. Local storage next to the game files

### 4.1 Existing conventions

| Convention | Where | Format | Media | Fit |
|---|---|---|---|---|
| Pegasus `metadata.pegasus.txt` (pegasus-frontend.org/docs/user-guide/meta-files) | next to the games ("a metadata file is expected to be next to the games") | text, `key: value`, multi-line values indented, `.` = paragraph break, `x-` keys for other software | `assets.<type>: <relative path>` or automatic `<dir>/media/<gamename>/` | multi-file games (`files:` list), `game`, `sort-by`, `developer`, `publisher`, `genre`, `tag`, `players`, `release` (YYYY[-MM[-DD]]), `rating` (%), `summary`, `description`, `launch` |
| ES-DE `gamelist.xml` (ES-DE INSTALL.md) | ES-DE 2.x reads only `~/ES-DE/gamelists/<system>/gamelist.xml`; ROM-folder gamelists only with `LegacyGamelistFileLocation` | XML `<game><path><name><desc><rating>0.7<releasedate>19860101T000000<developer><publisher><genre><players>` | separate `~/ES-DE/downloaded_media/<system>/<covers|screenshots|…>/` | not next to the games by default |
| Classic EmulationStation / RetroPie / Batocera `gamelist.xml` | in the ROM folder, `./images/…` paths (not verified in this run) | same XML family | `images/`, `videos/`, `manuals/` | widely read by scrapers (Skyscraper, Skraper) |
| LaunchBox | `Data/Platforms/<Platform>.xml`, `Images/<Platform>/Box - Front/<Title>-01.jpg` (not verified) | XML | central folder | not next to games |
| Kodi `.nfo` | – | Kodi has no game-library NFO in common use (not verified) | – | no |
| iGame `igame.data` (iGame.guide) | **in the WHDLoad game folder** next to the slave | `key=value`: `title`, `year`, `by`, `chipset`, `genre`, `players`, `exe`, `arguments`, `lemon`, `hol`, `pouet` | `igame.iff` screenshot in the same folder | Amiga-native, read on real Amigas; few fields |
| AGS2 (Arcade Game Selector, github.com/Optiroc/ArcadeGameSelector) | menu folder | `<Entry>.run` (script), `<Entry>.txt` (info), `<Entry>.iff` or `<Entry>-<n>.iff` (screenshots) | IFF | Amiga menu system; AmigaVision is built on it (not verified) |
| WHDLoad | install dir: `<Name>.slave`, `<Name>.info` (icon + tooltypes `Slave=`, `PreLoad`, `Custom1=`, `QuitKey=`), `ReadMe`, `data/` | no metadata file of its own | icon only | read tooltypes for settings; don't write into `.info` |
| OpenRetro / FS-UAE | `.fs-uae` config files (`key = value`) with variant UUID | config, not metadata | – | read UUIDs if found |

### 4.2 Recommended format

**Primary: Pegasus `metadata.pegasus.txt`**, written by the launcher, UTF-8, LF line endings.
Reasons: it is meant to sit next to the games, is plain text (survives anything, editable by
hand, diff-friendly), has a list of files per game (multi-disk sets), relative asset paths, and an
official extension mechanism (`x-` keys) for IDs, hashes and emulator settings. Pegasus itself can
then show the same stick.

**Secondary (optional): `igame.data`** in extracted WHDLoad folders, only when none exists, so
iGame on a real or emulated Amiga gets title, year, genre, players and HOL/Lemon IDs.

**Export only**: ES-DE/Batocera `gamelist.xml` as a menu action, not kept in sync.

Rules:
- The metadata files are the source of truth for per-game metadata; the database is an index
  rebuilt from them (on a new stick, or when the database is lost).
- One `metadata.pegasus.txt` per directory, with one `game:` block per game in that directory.
- Atomic writes (write `metadata.pegasus.txt.tmp`, flush, rename) – sticks get unplugged.
- Never modify the user's game files or archives; never rename them.
- FAT32/exFAT-safe names for files the launcher creates: replace ``&*/:`<>?\|"`` with `_`
  (libretro rule), max 120 characters, no trailing dot or space.
- Unknown keys (from the user or other tools) are kept when the file is rewritten.

### 4.3 Folder layout on the stick

Games the launcher downloads, or games the user puts in a folder of their own: one folder per game.

```
<stick>/
  .arl/stick.json                         stick UUID + label (identifies "which USB stick")
  .arl/cache/                             thumbnails etc., regenerable, may be deleted
  Amiga/
    Turrican II - The Final Fight (1991)/
      Turrican2_v1.4.lha                  game files, unchanged (example name)
      metadata.pegasus.txt                one game block
      media/
        box_front.jpg                     cover (original resolution, not recompressed)
        box_back.jpg
        titlescreen.png
        screenshot-01.png … screenshot-05.png
        logo.png
        manual.pdf                        only if the user's files contained it
        instructions.txt                  readme/keys text taken from the archive or whdload.de
```

Flat folders the user already has (e.g. 2,000 `.lha` files in one directory) are not reorganized:
one `metadata.pegasus.txt` in that directory with one block per game, media in
`media/<file basename>/box_front.jpg` (Pegasus' own media layout).

### 4.4 Example file

IDs are real; rating, settings, archive name and texts are illustrative.

```
# Written by Amiga Rocket Launcher. Format: Pegasus Frontend metadata file.
# Keys starting with x-arl- are specific to this launcher; other keys are standard Pegasus keys.
collection: Amiga
shortname: amiga
extensions: adf, adz, dms, ipf, lha, zip, 7z

game: Turrican II: The Final Fight
sort-by: Turrican 2
file: Turrican2_v1.4.lha
developer: Factor 5
publisher: Rainbow Arts
genre: Run and gun
tag: shooter, platform, horizontal
players: 1
release: 1991
rating: 88%
description: First paragraph …
  .
  Second paragraph …
assets.box_front: media/box_front.jpg
assets.titlescreen: media/titlescreen.png
assets.screenshot: media/screenshot-01.png
x-arl-genre: shooter/run-and-gun
x-arl-genre-source: openretro=platform,shooter,horizontal; launchbox=Shooter;Platform
x-arl-id-openretro: e3aa812b-7b9a-5c21-8bdd-bb3881e6f697
x-arl-id-hol: 1535, 1536
x-arl-id-lemon: 1081
x-arl-id-wikidata: Q2269628
x-arl-id-whdload: Turrican2
x-arl-sha1: Turrican2_v1.4.lha=<sha1>
x-arl-match: whdload 1.00
x-arl-emu: model=A500 chipset=OCS chip=512 slow=512 kickstart=1.3
x-arl-controls: F10 quits (WHDLoad). Space in title screen: music menu.
x-arl-review: Amiga Format 18 (Jan 1991), 76%, https://amr.abime.net/review_845
x-arl-source: name=openretro; year=openretro; description=launchbox; box_front=openretro
x-arl-fetched: 2026-12-16
```

---

## 5. Archive contents heuristics

### 5.1 One game or several?

1. List entries without extracting. Ignore `__MACOSX/`, `.DS_Store`, `Thumbs.db`, `desktop.ini`,
   `*.url`, empty dirs.
2. Classify: disk images (`.adf .adz .dms .ipf .hdf`, nested `.zip/.lha` with those), WHDLoad
   (`*.slave`, + `*.info`), texts (`.txt .doc .nfo .diz .guide readme*`), images (`.jpg .jpeg
   .png .gif .iff .ilbm .bmp`), PDFs, other.
3. Any `*.slave`: one WHDLoad game per directory that contains a slave (several slaves in the
   same directory = one game with variants, e.g. AGA/ECS).
4. Disk images: compute a **stem** per file (normalized name minus disk tokens: `(Disk 1 of 3)`,
   `Disk1`, `_d1`, `-1`, `Side A`, `a/b`, and minus TOSEC flags). One game if:
   - 1–5 images (allow up to 8 when names say "Disk n of 8"), and
   - all stems equal (or one stem + images named `save`, `data`, `boot`, `intro`, `player`), and
   - the stem matches the archive name: normalized similarity ≥ 0.8, or one contains the other,
     or disk numbering is complete (1..n of n).
   Different stems → collection: show the archive as a folder, each stem as a game.
5. Order the disks by disk number, else by name.

### 5.2 Is a text file about the game?

- Decode: UTF-8 if valid, else ISO-8859-1 (Amiga), CP437 for `.nfo`/`.diz` (box-drawing
  characters). Skip if > 256 KB or < 100 bytes.
- Skip by name: `file_id.diz`, `*.nfo` unless the title test below passes strongly, and files
  whose name contains `bbs`, `cracktro`, `greetings`, `download`, `www`; skip license texts of the
  packer or download site.
- Title test: any title key (full, main, compact, title with roman/arabic numeral swapped) appears
  in the text as a token sequence (edit distance ≤ 1 per word ≥ 5 letters). Score +3; publisher or
  year found +1 each.
- Scene/noise penalties: > 30 % lines of ASCII art (non-alphanumeric), keywords `sysop`, `node`,
  `call`, `courier`, `supplied by`, `cracked by`, `greets`, `members` (−1 each, max −4).
- Accept with score ≥ 3. Use as **instructions** (`media/instructions.txt`) when long (> 2 KB) or
  with words like `keys`, `controls`, `load`, `level`; as **description** only when short (≤ 2 KB)
  and no online description exists.

### 5.3 Picking a cover from the archive

- Candidates: images ≥ 200 px on the short side; skip `.info` icons.
- Route by name: `cover|box|front|folder|scan` → cover; `back` → box back; `disk|label|cart` →
  disk label; `screen|shot|snap|title|ingame` → screenshots.
- Images with exact Amiga screen sizes (320×200, 320×256, 640×200, 640×256, 640×512, and 2×) →
  screenshots, not covers.
- Score the rest: portrait aspect (height/width 1.1–1.5; Amiga boxes roughly 1.25–1.35, not
  measured) +2, name contains the game title +1, largest pixel count +1, JPEG/PNG over IFF/GIF +0.5.
- Only one image and it is landscape → screenshot, no cover. No cover → online cover, else a
  generated title card.

---

## 6. Fetch policy

- **Bulk before per-game**: OpenRetro sync (incremental by sync id), Wikidata crosswalk (one
  SPARQL query), LaunchBox `Metadata.zip` (one daily file; keep only the Amiga subset), libretro
  file list (one GitHub tree call). Matching then runs offline; per-game requests are only for the
  images and pages of matched games.
- **One request per second per host**, one connection per host, at most three hosts in parallel.
  Lower if a site asks (`Crawl-delay`).
- **Descriptive User-Agent** with version and project URL (required by the Wikimedia User-Agent
  policy; also lets OpenRetro identify the client).
- **Conditional requests**: store `ETag`/`Last-Modified`; send `If-None-Match`/`If-Modified-Since`
  on refresh (LaunchBox zip, GitHub raw files and the sync endpoint support it or are incremental).
- **Backoff**: on 429/503 honor `Retry-After`, else 2, 4, 8 … up to 60 min; after 3 failures stop
  that source for the session and tell the user.
- **Respect blocks**: no automated access to Hall of Light (Anubis), Lemon Amiga, MobyGames web
  pages; no PoW solving, no browser emulation. Link only.
- **robots.txt**: follow it for HTML pages. For OpenRetro's `/api/`, get the maintainer's
  permission first (see 1.2).
- **Fetch once**: per spec, after a game is enriched only local data is used; refetch only on the
  user's "Refresh metadata" action (then with conditional requests).
- **Keys**: services that need a personal key (ScreenScraper user, MobyGames, IGDB) are off until
  the user enters credentials; respect the quotas the API reports.
- **Cache**: raw responses in the app cache (not on the stick), keyed by URL, so a crash or a new
  stick doesn't refetch.

---

## Recommendations

1. **Sources, in implementation order**
   1. Local: archive contents, TOSEC/No-Intro/WHDLoad name parsing, `igame.data`, `.info`
      tooltypes, checksums (offline, always).
   2. **OpenRetro** sync API – after asking the maintainer for permission (robots.txt excludes
      `/api/` for crawlers). Best data for matching (SHA1 per file) and the only source of emulator
      settings; data is public domain. Images from `/image/<sha1>`. Without permission: no
      hash matching from OpenRetro; game pages (allowed by robots.txt) only for links and tags.
   3. **Wikidata** crosswalk (CC0, one query; ship a snapshot with the app and refresh it).
   4. **libretro-thumbnails** (covers, title screens, snaps) by name.
   5. **LaunchBox** `Metadata.zip` for descriptions, ratings, video links and images (one bulk
      download on user request; license unclear → user's local use only).
   6. **whdload.de** install pages for WHDLoad games (HOL/Lemon IDs, memory needs, keys, cheats).
   7. **Amiga Magazine Rack** review pages for magazine scores (only games with known review links).
   8. Optional, user-supplied credentials: ScreenScraper (also manuals, videos), TheGamesDB API,
      MobyGames, IGDB. Check the keyless TheGamesDB JSON dump first (contents not checked).
   9. Link only: Hall of Light, Lemon Amiga, Wikipedia, YouTube, archive.org manuals.
2. **Order per field** (first source that has it wins; keep the source per field)
   - Name, year, publisher, developer, players: OpenRetro → Wikidata → LaunchBox → whdload.de →
     file name.
   - Description: OpenRetro → LaunchBox → archive text → Wikipedia lead (with attribution).
   - Cover: archive image → OpenRetro front → libretro Named_Boxarts → LaunchBox Box - Front.
   - Screenshots/title: OpenRetro → libretro Named_Snaps/Named_Titles → LaunchBox.
   - Genre: OpenRetro tags → LaunchBox genres → Wikidata P136 (mapped by 3.4).
   - Controls/instructions: whdload.de text → archive readme → OpenRetro FAQ/joystick modes.
   - Ratings: LaunchBox community rating (with count) and AMR magazine scores, shown separately.
   - Videos: OpenRetro longplay → LaunchBox VideoURL → Wikidata P1651.
   - Emulator settings: OpenRetro variant → Amiberry WHDLoad DB (see that document) → whdload.de
     memory text.
3. **Matching**: embedded IDs → SHA1 of disk images / slave against OpenRetro → WHDLoad name via
   Wikidata P12225 → exact normalized title + year/publisher → fuzzy (auto ≥ 0.92 with clear gap,
   ask the user 0.75–0.92). Hash before first launch; store method and score.
4. **Genres**: the 15-node level-1 tree of 3.3 with level 2/3 under large nodes (no leaf above
   ~230 for 5,000 games); one primary leaf per game; keyword-based mapping (3.4); store source
   labels to allow re-mapping.
5. **Local format**: Pegasus `metadata.pegasus.txt` per directory with `x-arl-*` keys, media in
   `media/` (per-game folder) or `media/<basename>/` (flat folder); `igame.data` in extracted
   WHDLoad folders when missing; database = rebuildable index.
6. **Open questions**: OpenRetro maintainer's consent for the sync API and the expected request
   volume; LaunchBox data license; ScreenScraper developer credentials for an open-source app;
   meaning of the 4-digit number in WHDLoad archive names; HOL and Lemon genre lists (sites
   blocked).

## Sources

- OpenRetro: https://openretro.org/ (home, `robots.txt`, `tags-and-keywords`, `/game/4a6b3888-2833-5f3f-8379-0567ea68eee5`,
  `/api/sync`, `/browse/amiga/<letter|tag>`); FS-UAE Launcher source https://github.com/FrodeSolheim/fs-uae-launcher
  (`fsgs/ogd/GameDatabaseSynchronizer.py`, `arcade/glui/imageloader.py`, `fsgs/network.py`, `launcher/filescanner.py`, `fsgs/archive.py`)
- whdload.de: https://whdload.de/games/Turrican2.html , https://whdload.de/robots.txt
- Wikidata: https://query.wikidata.org/sparql , https://www.wikidata.org/wiki/Wikidata:Licensing , https://meta.wikimedia.org/wiki/User-Agent_policy
- LaunchBox: https://gamesdb.launchbox-app.com/Metadata.zip ,
  https://forums.launchbox-app.com/topic/54163-is-there-a-public-way-to-get-images-from-the-launchbox-games-database/ ,
  https://wiki.gnome.org/Design/Playground/Games/Metadata
- libretro: https://github.com/libretro-thumbnails/Commodore_-_Amiga , https://github.com/libretro-thumbnails/libretro-thumbnails ,
  https://github.com/libretro/libretro-database/blob/master/dat/Commodore%20-%20Amiga.dat
- Amiga Magazine Rack: https://amr.abime.net/review_845 , https://amr.abime.net/copyright_disclaimer ; Hall of Light: https://amiga.abime.net/robots.txt
- TheGamesDB: https://api.thegamesdb.net/spec.yaml , https://cdn.thegamesdb.net/json/database-latest.json ,
  https://www.rubydoc.info/gems/thegamesdb/1.1.0 , https://forums.thegamesdb.net/viewtopic.php?p=1639
- ScreenScraper: https://www.screenscraper.fr/webapi2.php ; IGDB: https://api-docs.igdb.com/
- MobyGames (403 to tools; via search results): https://mobygames.com/info/api , https://Mobygames.com/mobypro/ , https://Mobygames.com/info/faq6
- archive.org: https://archive.org/advancedsearch.php ; TOSEC: https://www.tosecdev.org/tosec-naming-convention
- WHDLoad archive names: https://retropie.org.uk/forum/topic/21688/amiberry-lha-problem-with-naming/11
- Pegasus: https://pegasus-frontend.org/docs/user-guide/meta-files/ , https://pegasus-frontend.org/docs/user-guide/meta-assets/
- ES-DE: https://gitlab.com/es-de/emulationstation-de/-/blob/master/INSTALL.md
- iGame: https://github.com/walkero-gr/iGame (`required_files/iGame.guide`); AGS2: https://github.com/Optiroc/ArcadeGameSelector
