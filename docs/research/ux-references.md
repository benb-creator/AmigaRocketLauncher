# UX references for the launcher UI

Input for the UX design. It collects what movie launchers, TV platform guidelines and retro game launchers do, with numbers, so design decisions can be made without further research. Citations in square brackets, e.g. [tvos-layout], refer to the source list at the end. "Not verified" means: commonly described behaviour that could not be checked against a primary source during this research.

**Units.** All sizes are converted to pixels on a 1920×1080 screen ("px@1080"):
Android TV dp and Xbox epx are defined on a 960×540 canvas, so 1 dp = 1 epx = 2 px@1080. tvOS points are 1 pt = 1 px@1080. Kodi skins (Estuary) use a 1920×1080 coordinate system.

## 0. Key numbers at a glance

| Topic | Value | Source |
|---|---|---|
| Safe area (title-safe) | tvOS: 60 px top/bottom, 80 px left/right. Android TV / Xbox: 5 % = 96 px left/right, 54 px top/bottom (Android also says 58/28 dp = 116/56 px) | [tvos-layout], [atv-layouts], [xbox-tv] |
| Backgrounds | Draw backgrounds and scrolling rows edge to edge; only focusable items and text stay inside the safe area; let the next row/column peek out of the screen edge | [atv-layouts], [xbox-tv], [tvos-layout] |
| Minimum text | tvOS: default 29 px, minimum 23 px. Xbox: main text ≥ 30 px, supplemental ≥ 24 px. Leanback card title 28 px, card subtitle 24 px | [tvos-type], [xbox-tv], [lb-dimens] |
| Poster grid (tvOS) | 6 columns: 260 px wide, 40 px horizontal gap, ≥ 100 px vertical gap (5 col: 320 px, 7 col: 217 px, 8 col: 184 px) | [tvos-layout] |
| Focus scale | Android TV: 1.025 / 1.05 / 1.1 (cards 1.1). Leanback: 1.06 / 1.10 / 1.14 / 1.18. Kodi Estuary wall: 1.10. Jellyfin web: 1.07. ES-DE grid default: 1.05 | [atv-focus], [lb-dimens], [estuary-wall], [jf-card], [esde-themes] |
| Focus animation | Leanback 150 ms, accelerate-decelerate. Estuary 200 ms sine in-out. Jellyfin 200 ms ease-out | [lb-focus], [estuary-wall], [jf-card] |
| Scroll animation | Estuary wall: 500 ms cubic ease-out per row scroll | [estuary-wall] |
| Delayed reveals | Leanback card info: 400 ms delay, 150 ms anim. Leanback background crossfade 500 ms. Background change debounced ~300 ms in Leanback sample apps. ES-DE video preview starts after 1.5 s, fades in over 1 s | [lb-integers], [lb-bg], [lb-sample], [esde-themes] |
| Easing (Material 3) | standard `cubic-bezier(0.2,0,0,1)`; emphasized decelerate (enter) `(0.05,0.7,0.1,1)`; emphasized accelerate (exit) `(0.3,0,0.8,0.15)`; durations: short 50–200 ms, medium 250–400 ms, long 450–600 ms | [m3-motion] |
| Remote/gamepad reach | Crossing the screen edge to edge should take ≤ 6 presses | [xbox-tv] |
| Amiga box art aspect | Box fronts: median width/height 0.79 (middle half 0.76–0.83, range 0.65–1.0). CD32: 1.0 (square jewel case) | measured, §3.1 |
| Pi 4 GPU | `GL_MAX_TEXTURE_SIZE` 4096 with Mesa V3D; GPU memory is shared system RAM | [pi-tex] |

## 1. Movie launchers

### 1.1 Layout patterns

| App | Home | Library / browse | Hero | Notes |
|---|---|---|---|---|
| Android TV / Google TV (Leanback, Compose for TV) | "Browse" template: vertical stack of horizontal rows (shelves); up/down = row, left/right = item | "Grid" template for a full collection | "Immersive list": a row of cards plus a large 16:9 background image of the focused card, subject aligned top-right, cinematic scrim behind text | Templates also include left/right/bottom overlays for menus and "Content details" | 
| Kodi Estuary (default skin) | Left main menu; widgets (rows) per section | Selectable views: List, Poster, Wall (grid), InfoWall, Shift, Banner, Fanart | Fanart of the focused item as full-screen background | Wall cell 300×445 px (2:3 poster + label), ~6 columns, 2 rows visible; `preloaditems` = 2 [estuary-wall] |
| Plex | Rows ("hubs") per library: Continue watching, Recently added, etc. | Library grid with filter/sort bar; vertical A–Z bar on the right edge, shown only when sorted by title, listing only letters that occur | Background art of the focused item | A–Z bar missing on some TV clients is a recurring user complaint [plex-az] |
| Jellyfin / Emby | Rows: Continue watching, Next up, Latest per library | Grid of 2:3 portrait cards, other card shapes 16:9 and 1:1; letter filter in library toolbar (not verified) | Backdrop behind detail pages | Cards without image show the title as text; blurhash placeholder while loading [jf-cardbuilder] |
| Apple TV app (tvOS) | Full-bleed hero carousel at top, then rows (mostly 16:9 tiles) | Grids per tvOS grid table (§1.2) | Hero auto-plays a muted preview (not verified) | After inactivity, unfocused content dims and the focused element expands [tvos-images] |
| Netflix TV | Left nav rail (expands when focus moves left), billboard hero with auto-playing trailer, rows of 16:9 tiles | Rows only, no free grid except search results | Billboard | Rows render lazily; DOM nodes recycled while scrolling [nf-2011] |
| Disney+ | Hero carousel, row of brand tiles (Disney, Pixar, Marvel, …) that play a short video on focus, then rows | Collection pages per brand | Yes | Brand tiles are a "category as poster" pattern (not verified) |
| Infuse | Rows (Recently added, Favorites, …) + library grid with sort/filter | Poster grid | Fanart backdrop on details | Users request an alphabet quick bar, which suggests it is missing on some platforms [infuse-az] |

Home/hero descriptions of commercial apps without a source link are from general product knowledge and are not verified.

Observations relevant to the spec ("grid in x and y"):
- Most streaming services use shelves (rows), because they curate. Local-library apps (Kodi, Plex, Jellyfin, Infuse) all add a full grid for "all items", because rows do not scale to thousands of items.
- A common hybrid: a home page with a few shelves (Continue/Recently played, Favorites, New downloads) and a "Library" grid with filters, sort and A–Z jump.
- Hero banners need a 16:9 image. Amiga games rarely have one; a title-screen screenshot or blurred/enlarged box art would have to serve (see §3.3).

### 1.2 Poster sizes, grid and spacing

tvOS grid table (unfocused size; the focused item grows into the gaps) [tvos-layout]:

| Columns | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 |
|---|---|---|---|---|---|---|---|---|
| Content width px | 860 | 560 | 410 | 320 | 260 | 217 | 184 | 160 |

All with 40 px horizontal gap and ≥ 100 px vertical gap. 6 × 260 + 5 × 40 = 1760 = 1920 − 2 × 80 (safe area). Apple: "include additional vertical spacing for titled rows" and "keep partially hidden offscreen content the same width on each side".

Other references:
- Android TV: 12-column grid, 52 dp (104 px) columns, 20 dp (40 px) gutters, 58 dp (116 px) side margins. Card widths for 1–5 cards per row: 844, 412, 268, 196, 124 dp. "Consider the padding between items and the size increase of focused states" [atv-layouts].
- Leanback default `ImageCardView`: 140×188 dp (280×376 px, aspect 0.745, close to Amiga boxes), info area below 52 dp, item spacing 8 dp (16 px) [lb-dimens].
- Estuary wall: 300×445 px cells, focus zoom centred on the poster [estuary-wall].
- Smashing Magazine TV guide: common tile ratios 2:3, 16:9, 1:1; let the last tile peek in from the edge; odd column counts help keep tiles inside margins [smashing-tv].
- Jellyfin portrait card = 2:3 (padding-bottom 150 %), square 1:1, backdrop 16:9 [jf-card].

### 1.3 Focus effects

| System | Scale | Other cues | Timing |
|---|---|---|---|
| Android TV design | 1.025, 1.05, 1.1 (by element size); immersive-list card 1.1 + border | Glow (elevation 2–32 dp, colour from image or brand), outline (width + inset), surface/content colour change; only one focused element at a time | – [atv-focus], [atv-immersive] |
| Leanback library | 1.06 / 1.10 / 1.14 / 1.18, optional dimming of unfocused | Shadow z 10 dp when focused | 150 ms, AccelerateDecelerate [lb-dimens], [lb-focus] |
| tvOS | System focus: lift + scale + shadow + specular highlight; layered images (2–5 layers) sway with parallax | Supply assets at the focused (larger) size; 5 states: unfocused, focused, highlighted (pressed), selected, unavailable | System-defined [tvos-images], [tvos-focus] |
| Kodi Estuary | 1.10 zoom on poster | Focus texture (frame) | 200 ms sine in-out [estuary-wall] |
| Jellyfin web (TV mode) | 1.07 | When animations are off: 0.5 em border instead of scale | 200 ms ease-out [jf-card] |
| ES-DE grid | 1.05 default (0.5–2), optional `unfocusedItemOpacity` / `unfocusedItemDimming` | Optional selector image behind item | Animated or instant [esde-themes] |
| Xbox | "Reveal focus" glowing animated border; light-dismiss "smoke" layer dims everything behind popups | One focus visual always visible; initial focus top-left | – [xbox-input] |

Rules shared by all guidelines: focus must be unmistakable from 3 m (scale alone is weak on small items; combine with border or glow); never move focus without user input (exception: focused item disappears, then move to its neighbour) [tvos-focus]; a focused item must not overlap important information.

### 1.4 Background art and ambient colour

- Kodi, Plex, Jellyfin, Infuse: fanart/backdrop of the focused item fills the screen behind the grid, darkened by a gradient/scrim so text stays readable (Kodi default fanart cache size 1080 px [kodi-adv]).
- Android TV immersive list: 16:9 background, subject top-right, "cinematic scrim" towards the content area, background colour behind [atv-immersive].
- Leanback `BackgroundManager` crossfades backgrounds in 500 ms (FastOutLinearIn) [lb-bg]; sample apps debounce background changes by 300 ms so fast scrolling does not trigger loads [lb-sample].
- Dominant/ambient colour: Android `Palette` downsamples the image to ~112×112 px area and quantises to 16 colours, then offers vibrant/muted swatches [palette]. Glow colour "according to image" is part of the Android TV focus spec [atv-focus].
- tvOS idle behaviour: after inactivity, unfocused content dims and the focused item expands [tvos-images].

### 1.5 Detail pages

Common structure (Plex, Jellyfin, Kodi, Infuse, Android "Content details" template [atv-layouts]):
1. Full-screen backdrop (or blurred cover) with left-side gradient.
2. Title (logo image if available), metadata line: year · genre · duration · rating · age.
3. Primary actions as a button row; initial focus on Play. Secondary: Trailer, Favourite, More.
4. Description (3–4 lines, expandable), then rows: cast/crew, extras/trailers, "More like this", other images.
- Xbox: put the most common action first and avoid non-focusable text between priority buttons ("path of least clicks") [xbox-input].
- Theme music on detail pages (Plex, Emby, Kodi add-ons) adds atmosphere (not verified).

### 1.6 Categories, filters, sort, alphabet jump, search

- Categories as a left rail (Leanback headers, Netflix rail, Estuary main menu) or as tabs on top; Smashing: persistent sidebar works better than a top bar that hides [smashing-tv]. Xbox: View button or pressing left at the edge opens the nav pane [xbox-tv].
- Filters/sort as an overlay panel (Android "left/right overlay" templates [atv-layouts]; ES-DE "gamelist options" opened with the Back/Select button, changes applied on close [esde-guide]).
- Alphabet jump: Plex A–Z bar on the right (only letters that exist; tied to title sort) [plex-az]; ES-DE "Jump to…" quick selector with letters plus a star for favourites and a folder icon [esde-guide]; Attract-Mode previous/next letter with A+Up/Down [am-readme].
- Search: Xbox recommends Y as the search accelerator, full-screen search with the on-screen keyboard already open [xbox-tv]. On-screen typing is slow: about 38 presses for "hey there" vs 9 keystrokes on a phone [smashing-tv], so results should update after each letter.
- Sort fields in ES-DE: name, rating, release date, developer, publisher, genre, players, last played, times played (each ascending/descending, stored per system) [esde-guide].

### 1.7 Motion: durations and easing

| Transition | Reference values |
|---|---|
| Focus change | 150–200 ms (Leanback 150, Estuary 200, Jellyfin 200) |
| Row/grid scroll | 500 ms cubic ease-out (Estuary); ES-DE slides rows unless set to instant |
| Window/page open | Estuary: fade-in 300 ms after 300 ms delay; close fade 200 ms [estuary-incl] |
| Container transform (item to detail) | Material: 300 ms in, 250 ms out, `cubic-bezier(0.4,0,0.2,1)` [m3-motion] |
| Background swap | debounce ~300 ms, crossfade 500 ms |
| Info reveal on dwell | 400 ms delay (Leanback) |
| Video/trailer on dwell | 1.5 s delay, 1 s fade-in (ES-DE defaults) |

Material guidance: exits shorter than entries; decelerate when entering, accelerate when leaving [m3-motion].

### 1.8 10-foot guidelines (summary)

- Design on a 960×540 (Android/Xbox) or 1920×1080 (tvOS) canvas; assets aimed at 1080p [atv-layouts], [xbox-tv].
- Safe areas and text sizes: see §0. Xbox: interactive elements ≥ 32 epx (64 px) high [xbox-tv].
- Content density "comparable to a phone, not a desktop" [xbox-tv]; ≤ 6 presses edge to edge.
- Always exactly one visible focus; no screens without a focusable element; initial focus top-left [xbox-input].
- Avoid tooltips on TV; avoid pure white backgrounds; colours in the 16–235 range are TV-safe [xbox-tv], [smashing-tv].
- One axis switches groups, the other moves within a group [smashing-tv], [atv-layouts].
- Long lists: make them a single focus stop ("focus engagement") or place controls above/beside them, never below [xbox-input].
- Avoid a pointer in focus-driven UIs (tvOS) [tvos-focus].

## 2. Retro game launchers

| Launcher | Browsing | Large-collection aids | Not local / missing | Multi-disk | Favourites / recent | Per-game controls |
|---|---|---|---|---|---|---|
| ES-DE | System carousel → gamelist (textlist, grid, carousel per theme) | Shoulders: ±10 games; triggers: first/last; thumbstick click: random game; "Jump to…" letters; sort per system | Grid falls back to `defaultImage`, else game name as text | `.m3u` playlists; a folder named `Game.m3u` is shown as one game | Auto collections "Favorites", "Last played" (last 50), "All games"; Y toggles favourite; custom collections | – [esde-guide], [esde-themes] |
| Pegasus | QML themes | Theme-defined | – | – | Game fields `favorite`, `lastPlayed`, `playCount`, `playTime` | Asset types include `panel` (control panel) [pegasus-api] |
| LaunchBox Big Box | Platform wheel → game views (wheel, wall/grid, list) | Filters by genre, developer, publisher, year, etc. (not verified) | Per-image-type fallback lists ("image priorities"), then placeholder [lb-images] | – | Favourites, recently played (not verified) | – |
| RetroArch | XMB/Ozone: horizontal = playlists, vertical = games; thumbnails box art / title screen / snap | "Explore" view: stacked filters (developer, publisher, year, players, genre, region…), range filters, saved views | Explore only shows content in playlists | `.m3u` + disk control menu | History, Favorites playlists | – [ra-1-9] |
| Attract-Mode | Layouts per "display" | Next/previous letter (A+Up/Down), filter menu (A+Left), next filter (A+Right) | Filters by "file availability" | – | Favourite toggle (A+B), times played filters | – [am-readme] |
| THEA500 Mini | Horizontal carousel of box art with basic info | 25 games only | USB games in a separate "Media select" file list | R adds disks 2–3 to the selection, HOME launches; ≥ 4 disks need `.m3u` | 4 save slots per game (Down on carousel) | Up on carousel shows the game's controls [a500-fw111], [a500-reviews] |
| AmigaVision | Menu of curated lists with screenshots, release date, developer, publisher | >3000 games organised in lists (see §3.4) | – | WHDLoad installs avoid disk swaps | – | Manuals via QR code to the phone [amigavision] |
| iGame | Workbench (MUI) list | Find-as-you-type filter, genres, statistics | Repositories scanned on demand | WHDLoad | Simple statistics | Screenshot per game [igame] |
| Amiberry GUI | Desktop-style settings panels (Dear ImGui, per 2026 release notes); "Play" panel with simple/expert modes detects floppy/WHDLoad/CD/HDF | Not a browser | – | Disk swapper panel, hotkeys | – | WHDLoad per-game settings from `whdload_db.json` [amiberry-rel], [amiberry-play] |
| Pimiga | Amiga desktop on Pi | not verified | – | – | – | – |

### 2.1 What works for thousands of games
- Several orthogonal jump tools on dedicated buttons: page (±10/±1 screen), first/last, letter, random (ES-DE, Attract-Mode).
- Curated lists beat raw genres: AmigaVision's top lists, hall of fame per genre and "gameographies" (by composer, by developer/publisher) give entry points into 3000+ games [amigavision-lists].
- Stackable filters with live counts (RetroArch Explore) [ra-1-9].
- Fallback chain for art so no tile is empty (ES-DE `imageType` with two types, then default image, then text) [esde-themes].

### 2.2 Games not yet downloaded
- Attract-Mode treats "file is available" as a filter attribute; RetroArch Explore hides non-playlist content [am-readme], [ra-1-9].
- Plex shows items that are not in the user's library (Discover/watchlist) next to owned ones with "where to watch" info (not verified).
- Steam shows uninstalled games in the library, greys them in the list and replaces Play with Install on the detail page (not verified).
- None of the retro launchers researched offers transparent on-demand download from an online catalogue; this pattern must come from streaming/store UIs.

## 3. Amiga-specific

### 3.1 Cover art aspect ratios

Measured from image headers of a random sample of the libretro thumbnail sets (40 Amiga, 15 CD32 box fronts) [lt-amiga], [lt-cd32]:

| Kind | width/height | Notes |
|---|---|---|
| Amiga box front (mixed big/small boxes) | median 0.79; middle half 0.76–0.83; min 0.65, max 1.0 | Between 3:4 (0.75) and 5:6 (0.83); a few nearly square |
| CD32 | 1.0 (14 of 15); one 0.8 cardboard box | Jewel case front 120×120 mm |
| Movie poster (reference) | 0.667 (2:3) | Plex/Jellyfin/Estuary tiles |
| Leanback default card | 0.745 | – |

Consequence: a 2:3 movie tile wastes ~16 % width or crops Amiga covers. A tile around 4:5 (0.8) fits most covers with little letterboxing; square CD32 covers need either a separate tile shape or letterboxing inside the 4:5 tile. ES-DE offers `contain` / `cover` / `fill` per grid [esde-themes].

Typical big box: about 7×9 in (≈ 0.78) per general big-box history; dimensions varied [pi-bigbox].

### 3.2 Screenshots and title screens
- PAL lowres 320×256 shown on 4:3 → pixel aspect 16:15; NTSC 320×200 → 5:6 [amigavision] (AmigaVision applies per-game 5× integer overscale and dynamic pixel aspect).
- Scale pixel art with nearest-neighbour filtering (ES-DE default for unrotated images) [esde-themes]; integer factors keep pixels even.
- Screenshot sets: libretro has `Named_Boxarts`, `Named_Snaps` (in-game), `Named_Titles` (title screen) per game [lt-amiga].

### 3.3 When a game has no cover
Fallback chains in use:
1. Other image type: LaunchBox image priorities (box front → other types) [lb-images]; ES-DE first/second `imageType` [esde-themes]; RetroArch box art / title / snap.
2. Generated tile: Jellyfin renders the title as text inside the card [jf-cardbuilder]; ES-DE renders the game name with the theme font [esde-themes].
3. Placeholder image (LaunchBox, ES-DE `defaultImage`).
For the cinema look: a generated "cover" = title screen in the upper part (integer-scaled, nearest) + title text, year and publisher in a box-like frame, with the colour taken from the screenshot palette.

### 3.4 Useful categories besides genre

| Category | Values / examples | Seen in |
|---|---|---|
| Year / decade | 1985–1999; "decennial" lists | AmigaVision, ES-DE sort, RetroArch range filter |
| Publisher, developer | Psygnosis, Team17, Bitmap Brothers … | AmigaVision "Artists & Publishers", ES-DE, Pegasus |
| Composer | Chris Hülsbeck, Allister Brimble, Tim Follin … | AmigaVision "By Composer" |
| Chipset / machine | OCS/ECS (A500), AGA (A1200), CD32, CDTV | AmigaVision builds ECS vs AGA sets |
| Players and mode | 1–4; competitive, cooperative, taking turns, modem/serial link | AmigaVision "Multiplayer" |
| Special hardware | light gun, Roland MT-32, Arcadia | AmigaVision "Special Hardware" |
| Controls | joystick only / mouse / keyboard (important for gamepad users) | not verified as a filter anywhere |
| Language | En, De, Fr, It, Es …; "Other Languages" | AmigaVision, file names |
| Top lists / awards | Amiga Power Top 100 per year, Lemon Amiga Top 30, Hall of Fame per genre | AmigaVision "Charts", "Hall of Fame" |
| Themes | Amiga exclusives, licensed games, arcade conversions, unreleased, PD | AmigaVision "Focus" |
| Rating, times played, last played, favourites | – | ES-DE, Pegasus |
| Size / disks | number of disks, WHDLoad vs ADF | A500 Mini media select, ES-DE m3u |
| Source | device, each USB stick, each online source; local only / all | spec |

All AmigaVision names from [amigavision-lists].

## 4. Input

### 4.1 How launchers map buttons

| Action | Xbox guideline | ES-DE (gamepad / keyboard) | Attract-Mode | THEA500 Mini |
|---|---|---|---|---|
| Move | D-pad / left stick | D-pad / arrows | D-pad | D-pad / cursor keys |
| Select | A | A / Enter | A / Enter | A |
| Back | B (no on-screen back button needed) | B / Back key | B / Escape | – |
| Context menu | Menu | Back button: gamelist options / F1 | – | MENU |
| Main menu | View: nav pane | Start / Escape | – | – |
| Search | Y | – | – | – |
| Favourite | – | Y / Insert | A+B | – |
| Page up/down | LT/RT | Shoulders: ±10 / PgUp, PgDn | – | – |
| Page left/right | LB/RB | – | – | – |
| First/last | – | Triggers / Home, End | – | – |
| Letter jump | – | quick selector | A+Up/Down | – |
| Random | – | thumbstick click / F2, F3 | – | – |
| Launch | – | A | A | HOME (A selects file) |

Sources: [xbox-input], [esde-guide], [am-readme], [a500-fw111].

### 4.2 THEA500 Mini / THEA1200 / CD32 button sets
- THEGAMEPAD (A500 Mini): D-pad, A, B, X, Y, L, R, HOME, MENU = 8 buttons. Keyboard equivalents: keys A, B, X, Y, L, R, H (HOME), M (MENU) [a500-fw111].
- HOME is a modifier: HOME+R next disk, HOME+Y crop/zoom, HOME+MENU virtual keyboard, HOME+X swap controller [a500-fw111].
- THEJoystick default: A left fire, B right fire, X left triangle, Y right triangle [a500-fw111]. Joysticks with fewer than 8 buttons may lack HOME; the workaround is starting with THEGAMEPAD [a500-joy].
- THEA1200 (product page: "available from Tuesday 15th December", i.e. 2026): ships with THEGAMEPAD 8-button controller (CD32-inspired) and a 2-button mouse; has a carousel for its 25 games, Workbench and USB WHDLoad side-loading [thea1200]. Button names assumed identical to the A500 Mini pad (not verified).
- CD32 pad: red, blue, green, yellow face buttons, two shoulders, play/pause; red = fire 1, blue = fire 2 (not verified against a primary source).
- Classic Amiga joysticks: 1 fire button (some 2). A UI used with only a joystick needs: move + fire = select, and some long-press or edge action for back (not verified as a pattern in any launcher).

### 4.3 Keyboard and mouse in the same UI
- Xbox: gamepad/remote behaviour comes "for free" if the app works well with the keyboard; arrows = D-pad, Enter/Space = A, Escape = B [xbox-input].
- Mouse in focus UIs: Xbox "mouse mode" is discouraged except for free-form content; tvOS says avoid a pointer [xbox-input], [tvos-focus].
- Pattern (recommendation, not a cited behaviour): mouse hover moves focus, click selects, right click = back or context, wheel scrolls rows; hide the pointer after the first gamepad/keyboard input and show it again on mouse movement.

## 5. Performance on low-end GPUs (Raspberry Pi 4 class)

- Frame budget: 16.7 ms at 60 Hz, 20 ms at 50 Hz. Make animations time-based, as the output may run at 50 Hz for PAL games.
- Pi 4 (Mesa V3D): max texture 4096×4096; textures live in shared system RAM [pi-tex]. One 1920×1080 RGBA texture = 8.3 MB; a 300×380 cover = 0.46 MB, so 200 covers in memory ≈ 90 MB.
- Pre-scaled images: Kodi caches thumbnails at ≤ 720 px and fanart at ≤ 1080 px [kodi-adv]; Qt/QML: set `sourceSize` and `asynchronous` so images are decoded at display size off the UI thread [qt-images]; tvOS: ship assets at the focused size, not larger [tvos-focus].
- Texture atlases: Kodi packs skin graphics into `.xbt` files with TexturePacker [kodi-tp].
- Dirty-region rendering: Kodi redraws only changed regions by default (`algorithmdirtyregions` = 3) [kodi-adv].
- Memory budget: ES-DE default VRAM limit 512 MiB (128–2048), too low causes stutter and texture pop-in [esde-guide].
- Lazy loading: Kodi wall view loads images beyond the visible area ahead of time (`preloaditems` = 2) [estuary-wall]; Hotstar renders only visible rows + 1 above + 1 below, splits rendering into small tasks, cancels superseded work (e.g. trailer fetch) when focus moves; latency fell from ~400 ms to ~100 ms per move [hotstar]; Jellyfin shows a blurhash placeholder and lazy-loads images [jf-cardbuilder]; ES-DE `scrollFadeIn` fades images in when scrolling stops [esde-themes].
- Debounce expensive work behind dwell: background swap ~300 ms, info 400 ms, video 1.5 s (see §1.7).
- Blur and shadows: real-time full-screen blur and many overlapping translucent layers cost fill rate; pre-blur backgrounds at low resolution (blur hides upscaling) and use pre-rendered shadow textures (general practice, not measured on Pi).
- Video previews: Pi 5 hardware-decodes only HEVC (no H.264); Pi 4 decodes H.264 and HEVC [pi5].

## 6. Patterns worth adopting

1. Home shelves (Recently played, Favourites, New on stick, Online picks) + full "Library" grid with A–Z jump, filters and sort.
2. Cover tile ~4:5 with letterboxing for square CD32 covers; one consistent tile size per grid.
3. Focus: scale 1.08–1.10 plus a glow/border in a colour sampled from the cover; 150–200 ms; standard easing.
4. Backdrop of the focused game (blurred cover or title screen), debounced ~300 ms, crossfade ~500 ms, under a dark scrim.
5. Delayed reveals on dwell: title/metadata after ~400 ms, title music or attract video after ~1.5 s.
6. Fallback chain: box front → title screen → generated cover with title text.
7. Dedicated jump buttons: shoulders = page/letter, triggers = category, Y = search, X = favourite (or as the design chooses), consistent across screens and shown in a help bar.
8. Online-only games in the same grid with a small cloud badge and "Download & play" as the primary action on details.
9. Curated Amiga categories (top lists, composers, multiplayer modes, chipset, controls needed) next to nested genres.
10. Per-game controls screen reachable with one press from the details page (A500 Mini: Up on carousel).
11. Safe area 80–96 px sides, 54–60 px top/bottom; body text ≥ 28 px, nothing below 24 px at 1080p.
12. Pre-scaled covers at focused size, async decode, preload ±2 rows, cancel loads for items scrolled past.

## 7. Pitfalls

- Using a 2:3 movie tile for Amiga covers (crops or wastes space).
- A–Z jump that only works in title sort, or lists letters with no games (Plex complaints) [plex-az].
- Focus scale without spacing: focused tiles overlapping neighbours or text [tvos-layout], [atv-layouts].
- Loading full-resolution images in the grid; decoding on the UI thread; starting trailers or downloads on every focus change.
- Full-screen real-time blur and stacked translucent layers on a Pi.
- Long lists with buttons below them; focus traps in sliders/lists [xbox-input].
- Text under 24 px, thin fonts, pure white backgrounds [xbox-tv], [smashing-tv].
- Moving focus programmatically (e.g. after a background refresh) [tvos-focus].
- Relying on HOME/MENU or many buttons: some joysticks have 1–2 buttons [a500-joy].
- Frame-based animation that changes speed at 50 Hz.

## Sources

- [a500-fw111] https://retrogames.biz/support/thea500-mini/manuals/update-1-1-1/
- [a500-joy] https://retrogames.biz/support/thea500-mini/faq/button-limited-joysticks/
- [a500-reviews] https://www.makeuseof.com/amiga-a500-mini-review/
- [am-readme] https://github.com/mickelson/attract/blob/master/Readme.md
- [amiberry-play] https://github.com/BlitterStudio/amiberry/pull/2146
- [amiberry-rel] https://github.com/BlitterStudio/amiberry/releases
- [amigavision] https://amiga.vision/
- [amigavision-lists] https://github.com/amigavision/AmigaVision/tree/main/configs/Lists
- [atv-focus] https://developer.android.com/design/ui/tv/guides/styles/focus-system
- [atv-immersive] https://developer.android.com/design/ui/tv/guides/components/immersive-list
- [atv-layouts] https://developer.android.com/design/ui/tv/guides/styles/layouts
- [esde-guide] https://gitlab.com/es-de/emulationstation-de/-/blob/master/USERGUIDE.md
- [esde-themes] https://gitlab.com/es-de/emulationstation-de/-/blob/master/THEMES.md
- [estuary-incl] https://github.com/xbmc/xbmc/blob/master/addons/skin.estuary/xml/Includes.xml
- [estuary-wall] https://github.com/xbmc/xbmc/blob/master/addons/skin.estuary/xml/View_500_Wall.xml
- [hotstar] https://web.dev/case-studies/hotstar-inp
- [igame] https://github.com/MrZammler/iGame/blob/master/aminet.readme
- [infuse-az] https://community.firecore.com/t/feature-requests-extras-add-sort-by-resolution-in-macos-version-alphabet-quick-bar-in-library-view/47211
- [jf-card] https://github.com/jellyfin/jellyfin-web/blob/master/src/components/cardbuilder/card.scss
- [jf-cardbuilder] https://github.com/jellyfin/jellyfin-web/blob/master/src/components/cardbuilder/cardBuilder.js
- [kodi-adv] https://github.com/xbmc/xbmc/blob/master/xbmc/settings/AdvancedSettings.cpp
- [kodi-tp] https://github.com/xbmc/xbmc/tree/master/tools/depends/native/TexturePacker
- [lb-bg] https://github.com/androidx/androidx/blob/androidx-main/leanback/leanback/src/main/java/androidx/leanback/app/BackgroundManager.java
- [lb-dimens] https://github.com/androidx/androidx/blob/androidx-main/leanback/leanback/src/main/res/values/dimens.xml
- [lb-focus] https://github.com/androidx/androidx/blob/androidx-main/leanback/leanback/src/main/java/androidx/leanback/widget/FocusHighlightHelper.java
- [lb-images] https://feedback.launchbox-app.com/help/articles/7963348-customizing-launchbox-desktop-themes-layouts-game-details-and-image-types
- [lb-integers] https://github.com/androidx/androidx/blob/androidx-main/leanback/leanback/src/main/res/values/integers.xml
- [lb-sample] https://github.com/fasteque/leanback-extensions/blob/master/app/src/main/java/com/fasteque/leanback/sample/MainFragment.java
- [lt-amiga] https://github.com/libretro-thumbnails/Commodore_-_Amiga
- [lt-cd32] https://github.com/libretro-thumbnails/Commodore_-_CD32
- [m3-motion] https://github.com/material-components/material-components-android/blob/master/docs/theming/Motion.md
- [nf-2011] https://www.slideshare.net/slideshow/netflix-webkitbased-ui-for-tv-devices-9168822/9168822
- [palette] https://github.com/androidx/androidx/blob/androidx-main/palette/palette/src/main/java/androidx/palette/graphics/Palette.java
- [pegasus-api] https://pegasus-frontend.org/docs/themes/api/
- [pi-bigbox] https://www.raspberrypi.com/news/big-box-games-the-history-of-pc-gamings-iconic-packaging/
- [pi-tex] https://lists.freedesktop.org/archives/mesa-commit/2019-April/089424.html
- [pi5] https://www.raspberrypi.com/products/raspberry-pi-5/
- [plex-az] https://forums.plex.tv/t/no-alphabet-sidebar-on-lg-smart-tv-or-app-plex-tv/550209
- [qt-images] https://wiki.qt.io/Performance_tip_Images
- [ra-1-9] https://www.libretro.com/index.php/retroarch-1-9-0-released/
- [smashing-tv] https://smashingmagazine.com/2025/09/designing-tv-principles-patterns-practical-guidance/
- [thea1200] https://retrogames.biz/products/thea1200/
- [tvos-focus] https://developer.apple.com/design/human-interface-guidelines/focus-and-selection
- [tvos-images] https://developer.apple.com/design/human-interface-guidelines/images
- [tvos-layout] https://developer.apple.com/design/human-interface-guidelines/layout
- [tvos-type] https://developer.apple.com/design/human-interface-guidelines/typography
- [xbox-input] https://learn.microsoft.com/en-us/windows/apps/design/input/gamepad-and-remote-interactions
- [xbox-tv] https://learn.microsoft.com/en-us/windows/apps/design/devices/designing-for-tv
