# API registration and permissions

Research date: 2026-12-16. Decision (`docs/decisions.md`): end users never register anywhere. The
developer gets each key or permission once, and it ships with the app where the terms allow it.
This document says how to get each one and whether it may ship. Fields per source and the fetch
policy are in `metadata.md` and `online-sources.md` and are not repeated here.

How this was checked: provider docs fetched with `curl` (about 1 request/s, cached in
`/workspace/arl-cache/research-apis/`), plus open-source clients' code (Skyscraper, RetroPie
EmulationStation, TheGamesDB's own repository). Not reachable by tools: mobygames.com (403),
lemonamiga.com (403), forums.thegamesdb.net (401), amiga.abime.net and eab.abime.net (Anubis
bot challenge), legal.twitch.com (rendered by JavaScript). Statements about these sites come from
search results or third parties and are marked.

## 0. How to ship credentials (applies to every key below)

- **Never in git.** Store keys as GitHub Actions secrets (e.g. `ARL_SS_DEVID`, `ARL_SS_DEVPASSWORD`,
  `ARL_TGDB_APIKEY`). The release workflow passes them as environment variables to the build.
  In Rust, read them at compile time with `option_env!("ARL_TGDB_APIKEY")`. If a key is
  absent (local builds, forks, pull-request builds: GitHub does not pass secrets to workflows
  triggered from forks), the feature is off and the app uses bulk data only.
- **Light obfuscation**: XOR the value with a constant in `build.rs`, so it is not visible with
  `strings`. Open-source scrapers do the same for ScreenScraper: Skyscraper
  (`src/screenscraper.cpp`, devid `muldjord`, password through `StrTools::unMagic`) and RetroPie
  EmulationStation (`es-app/src/scrapers/ScreenScraper.h`, XOR-encoded `API_DEV_U`/`API_DEV_P`).
  This is not security. Use it only where the service allows the key in clients.
- **One key, all users**: every ARL install shares the quota. So: bulk data first, cache
  everything, one request at a time, at most 1 request/s, no refetch unless the user asks, and
  stop on quota errors (HTTP 401/403/429/430) until the next day/month.
- Identify the app: `User-Agent: AmigaRocketLauncher/<version> (+https://github.com/benb-creator/AmigaRocketLauncher)`.
- If a key is revoked or leaks: new key, new release; old versions fall back to bulk data.

## 1. ScreenScraper (screenscraper.fr)

**ARL gets**: names per region, multi-language synopsis, developer, publisher, players, rating,
dates, genres, box 2D/3D, screenshots, title, wheel, video, manuals; lookup by CRC/MD5/SHA1.

**Registration steps**
1. Create a free member account: https://www.screenscraper.fr/ → "Register" in the login box.
   It is needed to post in the forum. ARL does not use it for requests.
2. Post a request in the forum section that the API page links to ("contactez-nous via le
   forum"): https://www.screenscraper.fr/forumsujets.php?frub=12&numpage=0. Draft: §12.1.
3. Content of the post: software name (= the `softname` parameter, suggest `AmigaRocketLauncher`),
   free and open source (name the licence once the repository has one), no ads, no paid tier,
   repository link, systems (Amiga, CD32, CDTV), lookup by SHA1/CRC + file name + size.
   Answer time: not verified (handled by hand in the forum).
4. After you get the credentials:
   `https://api.screenscraper.fr/api2/ssuserInfos.php?devid=…&devpassword=…&softname=AmigaRocketLauncher&output=json`
   without `ssid` shows the limits for non-registered users (`maxthreads`, `maxrequestspermin`,
   `maxrequestsperday`). `ssinfraInfos.php` shows `closefornomember`.

**Cost**: free. More threads come from database contributions or donations (Tipee/Patreon), per
*user* account, not per app (https://www.screenscraper.fr/webapi2.php).

**Credentials**: `devid` + `devpassword` (per application), plus `softname`. Optional user login
`ssid`/`sspassword` (ARL won't use it).

**Limits**: per user and per day/minute, by user level. Registered users get 20,000 requests/day
and 1+ threads (Skyscraper docs, https://github.com/Gemba/skyscraper/blob/master/docs/SCRAPINGMODULES.md).
Requests without a user login go into a shared "non-member" pool: on 2026-12-16 the site showed
"guest threads open: 30 / 256" (members: 133 / 4096). If server CPU is above 60 % the API answers
401 "API fermé pour les non membres ou les membres inactifs". Other errors: 426 = client
blacklisted, 429 = too many threads, 430 = daily quota used up, 431 = too many not-found
requests. Daily quota for non-members, and whether it is per IP: not verified. Quota handling is
required: "Cette gestion de « Quota » par logiciel est désormais obligatoire".

**Embeddable in open-source app?** **Yes.** https://www.screenscraper.fr/webapi2.php: "L'API
ScreenScraper ne peut être intégré que dans les applications entièrement gratuites et
distribuées, ou, dans le cas contraire, avec l'autorisation préalable et les conditions dictées
par l'équipe de ScreenScraper." (= only in fully free, distributed apps, or else with prior
permission.) Nothing says the dev password must stay secret. The open-source precedents in §0
ship it obfuscated. Data: site footer "licensed under the terms of Creative Commons
Attribution-NonCommercial-ShareAlike 4.0 International" → credit ScreenScraper in ARL's About
screen and keep ARL non-commercial.

**Recommendation**: request credentials; inject them at build time with XOR obfuscation. Without
user logins ARL only gets the guest pool, so use ScreenScraper as a fallback (manuals, videos,
games missing elsewhere) and treat 401/429/430 as "try later". In the request, ask whether an
app-level quota is possible because users don't log in.

## 2. TheGamesDB (thegamesdb.net)

**ARL gets**: name, overview, date, players, co-op, genres, developers, publishers, age rating,
YouTube, box art, clear logo, fan art, banners, screenshots, title screens.

**Keyless JSON dump** (checked 2026-12-16): `https://cdn.thegamesdb.net/json/database-latest.json`,
146 MB JSON (31 MB gzip transfer), Last-Modified 2026-07-18, 121,242 games. Amiga (platform
4911): 1,911 games (1,627 with overview, 1,863 with genre IDs, 1,910 with date, 0 with hashes);
CD32 (4947): 173. Fields: `game_title`, `release_date`, `overview`, `youtube`, `players`, `coop`,
`rating`, and `developers`/`publishers`/`genres` as IDs only. `include.boxart` lists box-art and
clear-logo file names per game (base `https://cdn.thegamesdb.net/images/original/`). The name lists
for genre/developer/publisher IDs need the API (`/v1/Genres`, `/v1/Developers`, `/v1/Publishers`,
a few requests). Data licence: not stated.

**Registration steps**
1. Create a forum account at https://forums.thegamesdb.net/ (phpBB). The site uses this login.
2. Request API access in the API forum: https://forums.thegamesdb.net/viewforum.php?f=10.
   TheGamesDB's own code says "You must request access to the api via the forum"
   (`API/key.php` in https://github.com/TheGamesDB/TheGamesDBv2). Draft: §12.2.
3. After approval, log in and open https://api.thegamesdb.net/key.php: it shows the public key
   (and a private key, if granted). Answer time: not verified.

**Cost**: free. Patreon supporters get higher limits on their own key (Skyscraper issue
https://github.com/Gemba/skyscraper/issues/222).

**Credentials and limits**: public key (64 hex chars) with a monthly allowance **per IP**. Since
2026-02-17 this is 1,000 requests per IP per month (before: 3,000; Skyscraper commit 038984d8).
Private key: one-time 6,000 requests, shared by everyone who uses it (`extra_allowance`). Every
response reports `remaining_monthly_allowance`.

**Embeddable?** Public key **yes**, private key **no**. `API/key.php` (GitHub source, last
changed 2020; the live page's wording was not visible without login): public key: "This key has a limit per IP." "This
key should be used in your application." Private key: "the key must not be made available to
the general public, as it has a shared limit and not an IP based one." … "this key should only
be used server side."

**Recommendation**: bulk metadata from the dump; the public key (build-time, obfuscated) only for
the ID name lists and for `/v1/Games/Images` (takes several game IDs per call) for screenshots.
The dump has no licence, so ask (draft §12.2) whether ARL may ship a CI-built Amiga subset
(about 2,100 entries). Without permission, the app downloads the dump itself when the user asks
(31 MB, conditional GET). No private key needed.

## 3. IGDB (Twitch)

**ARL gets**: name, dates, genres, themes, game modes, cover, screenshots, videos, external IDs.

**Registration steps** (https://api-docs.igdb.com/#account-creation,
https://dev.twitch.tv/docs/authentication/register-app/)
1. Twitch account: https://www.twitch.tv/signup (free), confirm the email.
2. Turn on two-factor authentication: https://www.twitch.tv/settings/security (required).
3. https://dev.twitch.tv/console/apps/create: Name "Amiga Rocket Launcher" (must be unique on
   Twitch), OAuth Redirect URL `http://localhost` (IGDB doesn't use it), Category: the closest
   one (list not verified, e.g. "Application Integration"), **Client Type: Confidential**
   (needed for a secret), captcha, Create.
4. Manage → copy the Client ID → "New Secret" → copy the secret.
5. Token: `POST https://id.twitch.tv/oauth2/token?client_id=…&client_secret=…&grant_type=client_credentials`
   → app access token (`expires_in` about 64 days).

**Cost / approval**: free for non-commercial use ("The IGDB.com API is free for non-commercial
usage under the terms of the Twitch Developer Service Agreement"); approval is immediate.
**Limits**: 4 requests/s, at most 8 open requests, per app (all users together). CSV dumps:
"exclusively available to our Data Partners" (commercial partnership, partner@igdb.com).

**Embeddable?** Client ID yes ("Client IDs are considered public and can be embedded in a web
page's source"). **Secret no**: "Treat client secrets as you would your password. You must keep it
confidential and never expose it to users, even in an obscured form." (register-app page). Access
tokens too: "Treat access tokens, refresh tokens, and client secrets like a password and
safeguard them." (https://dev.twitch.tv/docs/authentication/). Obfuscation is explicitly not
enough.

**Alternatives**: (a) a proxy that holds the secret: IGDB's own AWS template (API Gateway +
Lambda + Secrets Manager, "Proxy" section of the docs; free tier for new AWS accounts, then
pay-per-use), or a Cloudflare Worker (free plan: 100,000 requests/day,
https://developers.cloudflare.com/workers/platform/limits/). It is a server the developer must
run, protect against misuse, and keep under 4 requests/s for all users. (b) Partner dumps:
commercial only. (c) Skip IGDB.
**Recommendation**: skip IGDB for now. OpenRetro, LaunchBox, TheGamesDB and Wikidata cover Amiga
games; IGDB's Amiga coverage was not verified. Add it later via a cached Worker only if gaps show.

## 4. MobyGames

**ARL gets**: detailed genres, credits, release dates per platform, covers, screenshots, scores.

**Status**: since September 2024 the API is part of the paid MobyPro subscription
(https://github.com/mProjectsCode/obsidian-media-db-plugin/issues/164). Plans (search-result
summaries of https://www.mobygames.com/api/subscribe/, site answers 403 → **not verified**):
"Hobbyist", non-commercial, $9.99/month, 0.2 requests/s (Skyscraper docs: "1 request per 5
seconds"). It returns only the first release date; age rating, rating, players, video and
per-platform dates need "Bronze" or higher. Free subscriptions for researchers and not-for-profits
by application form (not verified).
**Steps**: MobyGames account → subscribe (or apply for the free not-for-profit plan) → key
(prefix `moby_`) on the MobyPro API page; sent as `api_key`.
**Embeddable?** Not verified (terms unreadable). The docs call it "your private API key". A
0.2 requests/s limit shared by all ARL users would be useless anyway.
**Recommendation**: don't integrate. Link to MobyGames pages via the IDs from OpenRetro/Wikidata.

## 5. LaunchBox Games Database

**ARL gets**: overview, genres, community rating + count, max players, co-op, video URL,
Wikipedia URL, developer, publisher, image list (`Metadata.zip`, 112 MB, daily).
**Registration**: none (no key). The open question is the licence.
**Terms**: no licence published. No official API: the feature request has no staff reply
(https://feedback.launchbox-app.com/submissions/6805429ae5576641a06e5ae6). Jason Carr (LaunchBox
developer) wrote in June 2016: "the data for the LaunchBox Games Database will all be freely
available for any application to use". The source is
https://forums.launchbox-app.com/topic/30123-launchbox-games-db-external-scraper, which now answers
404; the text comes from search results, **not verified**.
**Whom to ask**: Unbroken Software, LLC (Jason Carr): support@unbrokensoftware.com (address
from forum posts; official contact page not verified), or the forum
https://forums.launchbox-app.com/. Draft: §12.6.
**Recommendation**: ask whether ARL may ship a CI-built Amiga subset (a few MB) and load images
from `images.launchbox-app.com`. A subset also matters for THEA1200: the unpacked XML is 530 MB.
Until then: download `Metadata.zip` only when the user asks, with conditional GET.

## 6. OpenRetro (openretro.org)

**ARL gets**: game and variant records with file SHA1s, emulator settings, tags, links to
HOL/Lemon/MobyGames/WHDLoad, images by SHA1. Data is public domain (footer).
**Situation**: `robots.txt` disallows `/api/`. Skyscraper's `openretro` module uses only HTML
pages that robots.txt allows (`/browse?q=…`, `/game/<uuid>`). AmigaVision credits "Frode Solheim
— screenshots used with kind permission", so he grants permission when asked.
**Whom to ask**: Frode Solheim, who runs openretro.org and fs-uae.net. Email frode@openretro.org
(the only address published, https://openretro.org/privacy-policy, 2026-12-11). Public
alternatives: a comment on https://openretro.org/apps ("If you know about an application which
integrates with this database but isn't listed here, please leave a comment!") or on
https://openretro.org/support (comments need a free OpenRetro account); IRC `#FS-UAE` on
irc.abime.net. Draft: §12.3.
**Ask**: use of `/api/sync/amiga/games` (incremental) and `/image/<sha1>`; preferred
identification (User-Agent, token); acceptable rate; OK to ship a CI-built snapshot so that
clients only sync increments; listing on `/apps`.
**Recommendation**: ask first. This is ARL's main source, so do it before anything else.

## 7. Hall of Light (amiga.abime.net)

**ARL gets** (not verified, site blocked): genre, publisher, developer, year, chipset, disks, box
scans, screenshots, manuals.
**Situation**: amiga.abime.net and eab.abime.net answer every tool request with an Anubis
proof-of-work challenge (checked 2026-12-16). Don't solve it in code. No API or dump found.
**Whom to ask**: the HOL team. The abime.net sites use the English Amiga Board (EAB) as their contact
channel. The sister site AMR says: "you may contact us on the English Amiga Board forums"
(https://amr.abime.net/, link to https://eab.abime.net/forumdisplay.php?f=80). HOL's own
contact/team page and an HOL sub-forum could not be read (Anubis): open https://amiga.abime.net/ in
a browser and use its contact link, or post on EAB (free account). Draft: §12.4.
**Ask**: a data export (CSV/JSON/SQL) or read-only API, or an allow-listed User-Agent for
low-rate access; licence and attribution; whether images may be shown.
**Recommendation**: link only (`https://amiga.abime.net/<id>`) until they answer. HOL IDs come
from OpenRetro, whdload.de, Wikidata and AmigaVision (§10).

## 8. Lemon Amiga (lemonamiga.com)

**ARL gets** (not verified, site blocked): genre, publisher, year, screenshots, covers, user
ratings.
**Who**: founded and run by Kim Lemon, Sweden ("Lemon Amiga is a hobby project founded and created
by me, Kim Lemon", https://alternativeto.net/software/lemon-amiga/about; also
https://exotica.org.uk/wiki/Lemon_Amiga). The site answers 403 to non-browser clients. Contact
route: the contact page or forum on lemonamiga.com in a browser (exact URL not verified). Draft: §12.5.
**Recommendation**: link only (`https://www.lemonamiga.com/games/details.php?id=<id>`); ask.

## 9. Amigaland (amigaland.de)

**ARL gets**: licensed game downloads plus genre, year, publisher, WinUAE config, cover,
screenshots, manuals.
**Registration**: none. **Terms** (https://amigaland.de/copyright-info): "Sie dürfen eine Kopie
der Software („Dateien“) für Ihren persönlichen, nicht kommerziellen Gebrauch von der
„amigaland.de“ Webseite auf Ihren Rechner laden." (= you may download a copy for your personal,
non-commercial use to your computer), and you may not "das Material an andere weitergeben" (pass
it on). A download that the user starts in ARL, to the user's own computer, matches this wording.
The terms don't mention apps or automated clients, so this is **not confirmed** without asking.
**Whom to ask**: Mirko Engelhardt, support@amigaland.de (site header) or m.engelhardt@vivaline.com
(https://amigaland.de/impressum). Draft: §12.7.
**Recommendation**: ask before the first release. Until then, download only on an explicit
per-game click and never prefetch.

## 10. AmigaVision

**What it is**: "a carefully curated collection of game and demo configurations for the Amiga
computer platform, as well as a minimal Workbench setup with useful utilities and apps, wrapped
in a user-friendly launcher" (https://github.com/amigavision/AmigaVision), for MiSTer, Analogue
Pocket, Raspberry Pi/emulators and A1200/A4000/CD32. It uses the AGS launcher. By David
Lindecrantz and Alex Limi.

**Game files: not legal.** The team: "The AmigaVision team does not distribute Amiga software, we
only maintain an open source script that builds a setup if you supply your own demos and games.
We can point you to the search page of the software preservation section of archive.org, but note
that anything available there is not built by—nor distributed by—the team"
(https://amiga.vision/download/). The ready-made image is a third-party archive.org upload with
about 4,400 commercial games and no licence from the rights holders. This confirms
`online-sources.md`.

**Metadata: published separately, MIT licence.** The repository has `LICENSE` = MIT, "Copyright ©
2019-2024 David Lindecrantz & Alex Limi".
- `data/db/titles.csv` (`;`-separated): 5,732 rows = 4,375 games + 1,351 demos. Columns:
  `id, title, title_short, redundant, preferred_version, hardware, aga, ntsc, scale, vshift,
  hshift, killaga, gamepad, lightgun, note, issues, hack, release_date, country, language,
  developer, publisher, players, slave_args, slave_version, slave_path, archive_path, category,
  subcategory, hol_id, lemon_id, demozoo_id, pouet_id`. Games with HOL ID: 3,975; with Lemon ID:
  4,005. Game subcategories: Action 625, Sports 385, Adventure 380, Platform 328, Shoot'em Up 304,
  Racing 239, RPG 189, Strategy 187, Puzzle 135, Simulation 100, NSFW 30, none 1,358.
  Example: Turrican II (CDTV): `scale=5, vshift=6, gamepad=1, slave_args=CUSTOM2=3, hol_id=1536,
  lemon_id=4153`.
- `configs/Lists/*.yaml`: top lists and collections: `Games-Charts`, `Games-Curated`,
  `Games-HallOfFame`, `Games-Multiplayer`, `Games-Gameographies`, `Games-Decennial`,
  `Games-Focus`, `Games-SpecialHardware`, demo lists.

**May ARL use it?** Yes under MIT: keep the copyright and permission notice in ARL's third-party
notices. The MIT text speaks of "software and associated documentation files"; whether the team
sees `titles.csv` as covered is a courtesy question (draft §12.8). The per-game video and WHDLoad
settings are the most valuable part, keyed by WHDLoad slave path/archive name. Don't take
screenshots from the repo: they are OpenRetro's, used with permission.

## 11. Other sources

- **No other large, legal Amiga metadata source with a free key was found.** The biggest find is
  AmigaVision's `titles.csv` (§10), which needs no key. IGDB dumps are for paying partners only.
- RAWG (rawg.io): free key, "API is free for commercial use for projects and/or services within
  20.000 requests per month", attribution and "an active hyperlink from every page where the data
  of RAWG is used" required (https://rawg.io/tos_api §8.2.1, 2021-03-01). Key embedding is not
  addressed; §4.3(5) forbids use "for the purposes of further distribution in any way". One key
  with 20,000/month for all users; Amiga coverage not verified. Not recommended.

## 12. Message drafts

Common facts (all drafts): ARL = free, open-source game launcher for Amiga games (PC, Raspberry Pi,
THEA1200), https://github.com/benb-creator/AmigaRocketLauncher. Replace `[Your name]`.

### 12.1 ScreenScraper (forum post, frub=12)
> Subject: Developer credentials for Amiga Rocket Launcher (free, open source)
>
> Hello ScreenScraper team, I develop Amiga Rocket Launcher, a free and open-source launcher for
> Amiga, CD32 and CDTV games: https://github.com/benb-creator/AmigaRocketLauncher. No ads, no paid
> version. It would look up the user's own games by SHA1/CRC, file name and size (jeuInfos.php) and
> fetch the game text, genres, box art, screenshots and manuals. Our users have no ScreenScraper
> accounts, so we would use only the developer credentials. Each result is cached locally and
> never fetched again unless the user asks. One request at a time, at most 1 per second. We read
> your quota fields and stop on 429/430. We use other databases first, so ScreenScraper is a
> fallback. Could you give us a devid/devpassword for softname "AmigaRocketLauncher"? The source
> is public, so the credentials would be obfuscated in our release builds and never stored in
> the repository. Is that acceptable to you? And is an app-level quota possible, given that our
> users don't log in? We credit ScreenScraper in the app. Thank you! [Your name]

### 12.2 TheGamesDB (forum post, f=10)
> Subject: API key request: Amiga Rocket Launcher (open source)
>
> Hello, I develop Amiga Rocket Launcher, a free and open-source launcher for Amiga games:
> https://github.com/benb-creator/AmigaRocketLauncher. I would like a public API key for it. We
> plan to take the bulk data from your JSON dump (database-latest.json) and use the API only
> for the genre/developer/publisher lists and for screenshots (Games/Images, several IDs per
> call). Everything is cached locally, at most 1 request per second, no refetch unless the user
> asks. Two questions: (1) May we build a small Amiga/CD32 subset of the dump (about 2,100
> games) and ship it with the app, with credit and a link to TheGamesDB, so that users don't
> each download the full 146 MB file? (2) Is a public key embedded in an open-source app fine,
> as key.php says? Thank you! [Your name]

### 12.3 OpenRetro (email to frode@openretro.org, or comment on /apps)
> Subject: Amiga Rocket Launcher and the OpenRetro sync API
>
> Hi Frode, thank you for OpenRetro and FS-UAE. I develop Amiga Rocket Launcher, a free and
> open-source launcher for Amiga games: https://github.com/benb-creator/AmigaRocketLauncher. Your
> database is the best match for us (variant SHA1s, WHDLoad and emulator settings). robots.txt
> excludes /api/, so I'm asking first: may ARL use /api/sync/amiga/games (incremental, like FS-UAE
> Launcher) and /image/<sha1> for covers and screenshots? Our plan: a snapshot built once in our CI
> ships with the app, and clients only sync new records, at most 1 request per second, with a
> User-Agent that names ARL. Images are fetched only for games the user has, cached, and never
> refetched unless the user asks. Would you prefer a token, a different rate, or another
> endpoint? We would credit OpenRetro and link each game to its page. May we be listed on
> /apps? Thank you! [Your name]

### 12.4 Hall of Light (contact link on amiga.abime.net, or EAB)
> Subject: Data access for Amiga Rocket Launcher (open source)
>
> Hello HOL team, I develop Amiga Rocket Launcher, a free and open-source launcher for Amiga games:
> https://github.com/benb-creator/AmigaRocketLauncher. We link every game to its HOL page. We would
> also like to show HOL's basic data (title, year, publisher, developer, genre, chipset) and
> possibly images. Your bot protection blocks our app, and we won't try to get around it. Do you
> offer a data export (CSV/JSON/SQL) or an API? We would fetch it once in bulk, cache it, and
> update rarely, at most 1 request per second. If not, may an identified User-Agent fetch game
> pages for the user's own games only, never refetching unless the user asks? Please tell us
> your licence/attribution wishes, or if you prefer link-only. Thank you! [Your name]

### 12.5 Lemon Amiga (contact page)
> Subject: Amiga Rocket Launcher: may we use Lemon Amiga data?
>
> Hello Kim, I develop Amiga Rocket Launcher, a free and open-source launcher for Amiga games:
> https://github.com/benb-creator/AmigaRocketLauncher. We link games to their Lemon Amiga pages.
> We'd also like to show basic data (genre, year, publisher, rating) and a screenshot for the
> user's own games, with credit and a link. Our client gets a 403, which we respect. Is there an
> export or API we may use (bulk once, cached, at most 1 request per second, no refetch unless
> the user asks)? Or would you prefer link-only? Thank you! [Your name]

### 12.6 LaunchBox (support@unbrokensoftware.com)
> Subject: Use of the LaunchBox Games Database Metadata.zip in an open-source launcher
>
> Hello, I develop Amiga Rocket Launcher, a free and open-source launcher for Amiga games:
> https://github.com/benb-creator/AmigaRocketLauncher. We'd like to use game descriptions,
> genres, ratings and images from your Games Database for Amiga games, with credit and a link. I
> found Jason's 2016 forum note that the data is free for any application, but no licence text.
> May we (1) download Metadata.zip in our CI and ship a small Amiga-only extract with the app,
> so that users don't each download 112 MB, and (2) load images from images.launchbox-app.com
> for the user's own games (cached, at most 1 request per second, no refetch unless the user
> asks)? Thank you! [Your name]

### 12.7 Amigaland (support@amigaland.de)
> Subject: Amiga Rocket Launcher: downloads on the user's request
>
> Hallo Mirko, (English is fine too) I develop Amiga Rocket Launcher, a free and open-source launcher
> for Amiga games: https://github.com/benb-creator/AmigaRocketLauncher. We'd like to list the
> licensed games and freeware from Amigaland, with the title, year, genre, cover and screenshots
> from your WordPress API and a link to each page. A game is downloaded only when the user clicks
> "download" for that game, straight from amigaland.de to the user's own computer, for personal
> use. We never mirror, prefetch or pass on files. The list is fetched rarely and cached, at most
> 1 request per second. Does that count as personal use under your copyright terms? Is the
> listing OK, and do you want a credit or a different rate? Thank you! [Your name]

### 12.8 AmigaVision (GitHub issue in amigavision/AmigaVision)
> Title: Reusing titles.csv and lists in another open-source launcher
>
> Hi David and Alex, I develop Amiga Rocket Launcher, a free and open-source launcher for Amiga games:
> https://github.com/benb-creator/AmigaRocketLauncher. Your titles.csv (per-game video and WHDLoad
> settings, categories, HOL/Lemon IDs) and the lists in configs/Lists would help our users a lot
> with their own, legally obtained games. We'd ship a copy with our app and update it from your
> repository, with your MIT notice and a credit. Is MIT meant to cover the data files too, and
> are you fine with this use? We don't distribute any game files. Thank you! [Your name]

## Recommendations

1. Send first: OpenRetro (§12.3, main source), AmigaVision (§12.8, use is already allowed by MIT),
   TheGamesDB (§12.2), ScreenScraper (§12.1). Then LaunchBox, Amigaland, HOL, Lemon Amiga.
2. Ship as build-time CI secrets with XOR obfuscation: ScreenScraper dev credentials and the
   TheGamesDB public key. Nothing else needs a key.
3. Don't integrate IGDB (secret can't ship; proxy = a server to run) or MobyGames (paid, private
   key, 0.2 requests/s).
4. Until a site answers: HOL and Lemon Amiga link only; LaunchBox and the TheGamesDB dump
   downloaded by the app on user request only; Amigaland downloads only on an explicit click.

## Summary

| Service | Register where | Credential | Embeddable in open-source app? | Recommendation |
|---|---|---|---|---|
| ScreenScraper | screenscraper.fr account + forum `frub=12` | devid + devpassword (+ softname) | Yes (free apps only; obfuscate) | Request; fallback source, guest quota |
| TheGamesDB | forums.thegamesdb.net, f=10 → api.thegamesdb.net/key.php | public key (per-IP 1,000/month); private key | Public yes; private no | Public key + keyless dump; ask to ship Amiga subset |
| IGDB | Twitch account + 2FA → dev.twitch.tv/console/apps | client ID + secret → token | ID yes; secret no (not even obscured) | Skip; later only via proxy (Worker/AWS) |
| MobyGames | mobygames.com/api/subscribe (paid) | private `api_key` | Not verified; impractical | Skip; link only |
| LaunchBox | none | none (Metadata.zip) | n/a; licence unclear | Ask Unbroken Software to ship a subset |
| OpenRetro | none (ask frode@openretro.org) | none (maybe a token) | n/a; data public domain | Ask for sync API use, ship snapshot |
| Hall of Light | none (ask HOL team via EAB/contact) | none | n/a | Link only; ask for export |
| Lemon Amiga | none (ask Kim Lemon) | none | n/a | Link only; ask |
| Amigaland | none (ask support@amigaland.de) | none | n/a | Ask to confirm personal-use downloads |
| AmigaVision | none (GitHub issue, courtesy) | none | n/a; MIT | Use titles.csv + lists with MIT notice |
