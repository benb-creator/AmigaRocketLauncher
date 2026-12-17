# UX and UI design

How the launcher looks and behaves. Inputs: `docs/spec.md` (UI, Metadata), `docs/decisions.md`, `docs/research/ux-references.md` (sizes, timings, input mappings, Pi limits), `platforms.md`, `online-sources.md`, `metadata.md` (genre tree, matching, what each info source gives).

All sizes are in **units**: 1 unit = 1 px on a 1920×1080 screen. Mockups (static SVG, 1920×1080) are in `docs/design/ux/`, see [section 9](#9-mockups).

## 0. Decisions at a glance

| Question | Decision | Reason |
|---|---|---|
| Main screen | One poster grid ("Library") for everything; no separate home page with shelves | The spec asks for a grid in x and y; one browsing model is easier to learn. "Recently played" etc. are categories |
| Categories | A tree. Sub-categories are tiles in the same grid, before the games. Tabs in the top bar switch the tree: Recent, Favourites, Genres, Folders, All, and "Browse by ▾" for the rest | "Going into a category" becomes a visible move; folders and nested genres work the same way. The trees are in view, one click away. "More" next to "All" read like "more games" (user) |
| Where am I, and back | A line under the tabs: Back button and the path ("Genres › Shooter › Shoot 'em up"), every part clickable. B, Esc, Backspace, right click and the mouse's back button go to the parent | The mouse needs a visible way up; the path shows the depth in folders and genres |
| Back button | Every screen with a way back shows the same "<" disc at its top left: the location line inside a category, every full screen with a parent, every side panel (2.13) | User: "I would like an on-screen button to go back. Fine to just be '<'. But it should be visible." |
| View | One panel for what the wall shows: Browse by (all trees), Sort, Jump to, the switch, Sources, filters. No separate Browse-by panel | Two panels did overlapping things |
| Tile | Cover only, 4:5, 216×270, 7 columns | Amiga boxes have a median aspect of 0.79; 7 columns keep edge to edge at 6 presses |
| Title text | Not under the tiles. The focused game's title is in a fixed "marquee" line above the grid. Option: titles under all covers (off) | Minimal wall of posters; a fixed line is easier to read than text that moves with the focus |
| Focus | Scale 1.10 + white ring + glow in the cover's colour | Unmistakable from 3 m on any cover |
| Colour rule | White = where you are. Amber = what is on, chosen or in progress | Two meanings, never mixed |
| Online games | Same tile, plus a cloud badge. Details page: "Download and play" instead of "Play" | Spec: shown like local games |
| Several versions of a game | One tile per game. Versions (WHDLoad, floppy, CD32; ECS, AGA; copies on several drives; an online copy) are chosen on the details page | Keeps the wall free of duplicates |
| Local / online | A two-state switch "Local \| Local + Online" in the top bar | Spec; always visible, so the current state is never in doubt |
| Fonts | Inter (text), Barlow Condensed SemiBold (titles); both SIL Open Font License 1.1 | Readable at distance; condensed titles look like film posters and fit long names |
| Videos | Shown as a card with QR code and link (desktop: opens the browser); not played in the app | No video decoder or browser on the Pi |
| Emulator, WHDLoad | Never a setup step. WHDLoad is fetched once in the background; progress shows on the launch screen only if the user gets there first | `decisions.md`: one install |

## 1. Concept and visual language

**A cinema at night.** The Library is the lobby wall of film posters: a dark room, evenly lit posters, one of them under the spotlight, its colours spilling onto the wall. Opening a game walks into the auditorium: the details page has a "screen" on the right that shows the game's screenshots. Play dims the lights; coming back brings them up again. Nothing moves without input, except slow fades of the backdrop and the screenshot slideshow.

### 1.1 Colours

| Token | Hex | Use |
|---|---|---|
| `bg` | `#111218` | Screen base |
| `surface` | `#1C1E28` | Panels, dialogs, cards, category tiles |
| `surface-hi` | `#2A2D3A` | Buttons, chips, switch track, input fields (not focused) |
| `line` | `#3A3E4E` | Dividers, outlines, progress tracks |
| `text` | `#EBEBEB` | Main text; focus ring and focus fill |
| `text-dim` | `#A9ADBA` | Secondary text, hints |
| `text-faint` | `#70758A` | Disabled, placeholders, section labels |
| `accent` | `#EB8A1E` | Chosen state, progress, stars, active filter values (amber, a nod to the Workbench 1.x orange) |
| `online` | `#6CB4EB` | Cloud icon and the word "Online" in text lines |
| `ok` | `#5FBF7F` | Success |
| `error` | `#E5604F` | Errors, failed badge |
| scrim | `#000000` at 60 % (panels), 70 % (dialogs) | Dims what is behind an overlay |

All colours except the scrim stay inside the TV-safe range 16–235. Contrast on `bg`: `text` 15.7:1, `text-dim` 8.3:1, `accent` 7.3:1, `text-faint` 4.1:1 (disabled text only).

### 1.2 Type

Bundled files: `Inter-Regular.ttf`, `Inter-SemiBold.ttf`, `BarlowCondensed-SemiBold.ttf`. Glyphs missing in Barlow Condensed fall back to Inter.

| Style | Font | Size / line | Use |
|---|---|---|---|
| display-xl | Barlow Condensed SemiBold | 76 / 80 | Game title on Details (max 2 lines, then shrink to 56, then ellipsis) |
| display-l | Barlow Condensed SemiBold | 52 / 56 | Marquee title, launch screen, empty-state headline, first start |
| display-m | Barlow Condensed SemiBold | 36 / 42 | Title on generated covers |
| heading | Inter SemiBold | 32 / 40 | Section, panel and dialog titles |
| body | Inter Regular (SemiBold on buttons) | 28 / 40 | Descriptions, rows, buttons |
| label | Inter SemiBold | 26 / 32 | Top bar, group headings |
| meta | Inter Regular | 24 / 32 | Fact lines, hints, counts. **Nothing is smaller than 24** |

### 1.3 Layout and scaling

- The design canvas is 1080 units high. `scale = window height / 1080`; width = window width / scale, limited to 1440–2520 units (4:3 to 21:9), letterboxed outside that. Text is rasterised at the real pixel size.
- At 1280×720 (THEA1200, THEA500 Mini) everything is ×0.667: tile 144×180 px, smallest text 16 px, the same 7 columns. Smallest window: 960×540.
- Safe margins: 96 left and right, 54 top and bottom. Backdrops and the grid's last row bleed to the edges; text and focusable items stay inside. Setting "Screen fit" shrinks the whole UI by 0–5 % for TVs that overscan.
- Spacing steps: 8, 16, 24, 36, 48, 96. Corner radius: 6 (covers, thumbnails), 12 (buttons, rows, cards), 24 (dialogs), full (chips, switch, top-bar items). Every element, the focus ring and the glow: `icons/README.md` 6.

### 1.4 Cover tile and grid

| Item | Value |
|---|---|
| Tile | 216×270 (4:5), radius 6 |
| Gaps | 36 horizontal, 44 vertical; row pitch 314 |
| Columns | `floor((width − 192 + 36) / 252)`, max 9: 7 at 16:9, 6 at 16:10, 5 at 4:3. The grid block is centred |
| Rows | First row at y 294 in the Library. Two full rows, the third peeks (about 60 % visible) under a bottom fade |
| Cover fit | Aspect 0.72–0.89: fill the tile, crop the overflow (≤ 5.5 % per side). Anything else (e.g. square CD32 covers): whole cover centred on a blurred, darkened copy of itself |
| No cover | Fallback chain: box front → other image from the archive → generated cover, laid out like a film poster: the first screenshot or, with no image at all, a drawn motif in the colours of the genre on top, the title below, then year and publisher. Exact layout: `icons/README.md` 5 |
| Thumbnails | Pre-composed once per image, with the corners and the blurred fill baked in, in three sizes: 160×200, 240×300, 480×600. The grid uses the smallest size that covers a focused tile (720p: 160×200; 1080p: 240×300; above 1350 px height: 480×600); Details and launch use the next size up. One texture per tile |
| Online badge | Disc 40, `bg` at 88 %, white cloud; 8 inside the top-right corner (section 3). The only thing ever drawn on a cover |
| Option "Titles under covers" | One line under each tile (meta, centred, ellipsis); row pitch becomes 350 |

### 1.5 Focus

| Element | Focused look |
|---|---|
| Tiles (game, category, screenshot thumbnail) | Scale 1.10, drawn above its neighbours; ring: `text`, 4 thick, 4 away from the cover; glow behind all tiles: soft, 48 wide, tinted with the cover's ambient colour, 50 % |
| Buttons, rows, keys, top-bar items (tabs too), Back button, path parts | Fill `text`, label `bg` (inverted); buttons also scale 1.03 |
| Switch and toggle (their fill shows the state) | Ring only (`text`, 4 thick, 8 away); the fill keeps showing the state |
| Rows with a tick box | Inverted like other rows; the tick box stays amber |
| Pressed (A down) | 0.97 of the focused scale |

There is always exactly one focused element. Focus never moves without input, except when the focused item disappears (then: nearest neighbour). When focus leaves the grid (top bar, location line, panel), the tile returns to normal size; the grid remembers it.

After 20 s without input in the Library, unfocused tiles dim to 55 %; any input restores them.

### 1.6 Background

- **Backdrop:** behind the grid, the focused game's cover, blurred and darkened, pre-rendered once per change as one opaque 480×270 texture (blur + 65 % darkening + top fade baked in) and stretched over the screen. Changes 300 ms after the focus rests, with a 500 ms cross-fade.
- On Details the backdrop comes from the first screenshot, or from the cover if there is none.
- **Ambient colour:** the most saturated of the dominant colours of the thumbnail (computed when the thumbnail is made); used for the glow.
- Panels and dialogs are opaque `surface`; only the scrim is translucent. No live blur anywhere.

### 1.7 Icons, hints, sound

- Icons: one set of outline icons on a 24 grid, drawn 36 high as tinted textures (28 in text lines, chips and badges; 96 in empty states). Files, names and uses: `icons/README.md`.
- **Hint bar:** bottom left, meta size, `text-dim`: button glyph + word for the actions of the focused element. Glyphs follow the device used last (THEGAMEPAD, Xbox-style pad, key caps; `icons/README.md` 3). One hint bar for the whole screen; overlays replace its content.
- Sound: one short, quiet sound when a game starts, off by default (Settings › UI sounds). Moving the focus, selecting, clicking and going back make no sound (`decisions.md`).

## 2. Screens and navigation

```
Start → Splash → [First start, if ROMs or games are missing] → Library
Library (grid of one category node)
 ├ A tree tab in the top bar (click; or HOME, Left / Right, A) → that tree, top level
 │    Browse by ▾ → View panel, list of the trees without a tab
 ├ A on a category tile → Library, one level down
 ├ B, or the Back button → one level up        a part of the path → that level
 │    B at the top level of a tree → focus on the tabs
 ├ A on a game → Details
 │    ├ Play → Launch → emulator → back on Details
 │    ├ Download and play → download → Launch
 │    ├ Version → Version list (only with several versions)
 │    ├ Controls → Controls sheet
 │    ├ Manual, review, description → Reader
 │    ├ Screenshot → Image viewer        Video → Link card (QR code)
 │    └ More → Emulator settings, Refetch info, Change match, Delete download
 ├ X → View panel → Browse by (all trees), Sort, Jump to, switch, Sources, filter lists
 ├ Y → Search → Details
 └ MENU → Menu panel → Activity, Settings, Refetch info, Games to identify, Prepare stick, Eject, Help, Quit
On top of any screen: toasts, dialogs, the index bar.
Every screen and panel with a way back: the Back button at its top left (2.13).
```

### 2.1 Library (browsing grid) – `library.svg`, `category.svg`

```
x 96                                                                                 1824      y
  Recent  Favourites  Genres  Folders  All  Browse by ⌄       ◌  Local | Local + Online  View ②  ⌕  ···      54–118  top bar
  ←  Genres › Shooter › Shoot 'em up                                               62 games    126–170  location line
  Nebula Run                                                                                   178–272  marquee
  1991 · Shooter › Shoot 'em up · publisher
  ▯  ▯  ▯  ▯  ▯  ▯  ▯                                                                          294–     grid
```

| Area | y | Content |
|---|---|---|
| Top bar | 54–118 | Left, from x 96: the tree tabs (2.2). Right, from the edge inwards: Menu, Search, View (with the number of active filters in an amber disc), switch "Local \| Local + Online", activity indicator (only while something runs). Items are 64 high, no fill until focused |
| Location line | 126–170 | Left: Back button (only inside a category), then the path, e.g. "Genres › Shooter › Shoot 'em up" (2.2). Right-aligned: number of games in this view, that is below its node (meta, `text-dim`) |
| Marquee | 178–272 | Focused item: title (display-l), below it one fact line (label, `text-dim`): `year · genre path · publisher`; for online games it starts with a cloud icon and `Online · source · size`. For a category tile: its name and `n games · m sub-categories` |
| Grid | 294– | Tiles of the current node; tiles are clipped at y 270 so scrolled rows vanish completely above. The glow is not clipped; it lies under the marquee text |
| Hint bar | 1002–1034 | Over a fade to `bg` that starts at y 930 |

The location line costs 44: marquee and grid sit 44 lower than before, and the third row peeks about 60 % instead of 75 %. Tiles, gaps, columns and row pitch are unchanged. Search keeps its own grid position.

- **Content of a node:** an "All …" tile (if the node has sub-categories), then sub-category tiles, then the games assigned to this node itself, in one flow.
- **Category tile:** same size as a cover; upper 176: 2×2 mosaic of four covers from the category (best rated first); lower 94 on `surface`: name (meta size, SemiBold, up to 2 lines) and below it the count (meta, `text-dim`). The "All …" tile shows a 3×3 dot pattern instead of the mosaic.
- **One tile per game.** Versions of the same game are merged into one tile (2.5). Only the Folders tree shows every copy where it lies; there an archive or ISO that holds several games is a folder.
- **Scrolling:** by whole rows. The focused row is the first or second visible row.
- **Edges:** Up from the first row → the Back button or the path part straight above the tile, if there is one; else the nearest top-bar item. Left at the first column, Right at the last column and Down at the last row → no move, the tile nudges (animation 15).
- **B** (Esc, Backspace, right click, the Back button): one level up, focus returns to the tile it came from. At the top level of a tree the tabs are the level above: B moves the focus to the current tree's tab; there Left / Right and A choose another tree, B or Down return to the grid. B never quits the app.
- **Hints:** A Details (on a category tile: Open) · B Back (only inside a category) · X View · Y Search · L R Jump · HOME Browse by · MENU Menu.
- **Restored at start:** tree, node, sort, filters, switch state and the focused game of the last session. On the very first start the tree is All games: Recent and Favourites are still empty (user).
- **Changes while browsing** (scan, download, stick removed): new tiles fade in at their sorted place, the focused game stays focused and stays where it is on screen.

**Room in the top bar.** Nothing in the top bar overlaps or is cut at any window size:

| At 16:9 (1920 wide, e.g. 1280×720) | x |
|---|---|
| Tabs: Recent, Favourites, Genres, Folders, All, Browse by ▾ | 96–946 |
| Activity ring | 1016–1080 |
| Switch | 1088–1479 |
| View, with the count disc | 1487–1680 |
| Search, Menu | 1688–1752, 1760–1824 |

- Measured on the built top bar at 1280×720 (items 8 apart, Inter SemiBold 26).
- The tabs are laid out as if the activity ring and the count disc were shown, so no tab moves when a job starts or a filter is set. At least 24 stay free between the last tab and the ring.
- If the tabs do not fit (narrower window, longer words in another language), tabs move into Browse by, the last one first. Browse by always stays. Measured: five tabs at 16:9; Recent, Favourites and Genres at 16:10; Recent alone at 4:3.
- The activity indicator shows its words only where they fit between the tabs and the switch (windows wider than 16:9); else the ring alone. The words are in the Activity panel either way.

### 2.2 Category trees: tabs and location line

The tabs choose the tree. The location line shows where in the tree the grid is, and leads back up. Both are always on screen in the Library.

| Tree | Chosen with | Grid shows | Levels |
|---|---|---|---|
| All games | its tab, "All" | every game | – |
| Recently played | its tab, "Recent" | games by last start | – |
| Favourites | its tab | games marked with the star | – |
| Recently added | Browse by | new on sticks and downloads, newest first | – |
| Genres | its tab | genre tiles (15 main genres, see `metadata.md` 3.3) | genre › sub-genre › third level under large sub-genres. A game is listed under its primary genre only; games without any genre last, under "Genre not known", apart from Other |
| Folders | its tab | one tile per source: your game folders (by folder name, "Your folders" for several), each USB stick, each online source | source › folder › sub-folder … |
| Years | Browse by | decade tiles | decade › year |
| Publishers | Browse by | publisher tiles, A–Z | – |
| Players | Browse by | 1 player, 2 players together, 2 players in turns, 3 and more | – |
| Amiga model | Browse by | A500 (OCS/ECS), A1200 (AGA), CD32, CDTV | – |
| Controls | Browse by | Joystick, Mouse, Keyboard | – |
| Languages | Browse by | one tile per language | – |
| Apps and demos | Browse by | tiles Applications, Demos, Disk magazines (these kinds are kept out of "All games") | – |

Counts always respect switch and filters. Nodes without any game under the current switch and filters are hidden, and so are such trees in the Browse by list (2.3). A tab is never hidden for lack of games.

**Tabs**

- In the top bar from x 96, in this order: Recent · Favourites · Genres · Folders · All · Browse by ▾ (user). The last tab is "Browse by" with a chevron, not "More": next to "All", "More" read like "more games". Tabs that do not fit move into Browse by, the last one first (2.1).
- Text only (label style), no icon. A tab is a pill 64 high, 20 before and after the label; the tabs touch. Browse by has `chevron-down` (28) 8 after its label.
- Current tree's tab: label `accent`, and a bar under the label: 4 thick, as wide as the label, `accent`, 8 above the pill's lower edge. Other tabs: `text-dim`. Focused: fill `text`; label and bar `bg`.
- A or a click on a tab: the grid shows the top level of that tree (animation 9), focus on its first tile. The same on the current tree's tab: back to its top level.
- A tree without games shows its empty state (2.10); the focus goes to the first button of the empty state, or stays on the tab if there is none.
- **Browse by** opens the View panel with the list "Browse by" as its only level (2.3): the trees without a tab on screen, at 16:9 Recently added, Years, Publishers, Players, Amiga model, Controls, Languages, Apps and demos (those with games). While the current tree has no tab on screen (it is none of the five, or its tab gave way in a narrow window), Browse by is marked like a current tab and stands in for it wherever "the current tree's tab" is meant; the location line names the tree.
- **Which tree at the start:** All games on the very first start, because Recent and Favourites are still empty; afterwards the tree of the last session (user).

**Location line**

- **Back button:** disc 44 at x 96, fill `surface-hi`, `arrow-left` (28). Shown inside a category, at any depth. A or a click: one level up, as B. At the top level of a tree there is no Back button: nothing is above but the tabs. Up from the first column of the grid reaches it.
- **Path:** label style. First the tree's full name ("Recently played", not "Recent"), then one part per level, "›" in `text-faint` between the parts with 16 on either side. Inside an "All …" tile the last part is "All". The text starts at x 96 at the top level, at x 164 after the Back button.
- The last part is where the grid is: `text`, not focusable. The parts before it: `text-dim`, focusable; A or a click opens that level, focus on the tile the way down went through. The focus pill is 44 high and reaches 12 beyond the text on both sides.
- Too long (the path's room ends 48 before the count): the parts between the tree and the last part become one "…", those nearest the tree first, until it fits; then the last part is cut with an ellipsis. "…" opens the last level it hides.
- Focus after A on the Back button or on a part: it stays there while that item still exists, so A, A, A climbs. When it is gone (top level reached, or the part is now the last one), the focus goes to the grid, to the tile the way down went through.
- Entering and leaving a category: animations 7 and 8; the Back button fades with them (200 ms).

### 2.3 View panel: browse by, sort, jump, switch, sources, filters – `view-panel.svg`, `view-sources.svg`

Right panel, 600 wide. The one place that sets what the wall shows; the former Browse-by panel is part of it. Arrange: how the wall is grouped and ordered. Show: where games come from. Filter: which games stay. Changes apply at once; the grid behind updates after 150 ms. No "Apply" button. Sub-lists slide in inside the panel; B goes back one level, then closes. The focus starts on the first row.

| Group | Row | Behaviour |
|---|---|---|
| Arrange | Browse by | Shows the current tree's name. Opens the list of all trees (below) |
| | Sort by | Title A–Z (default), Title Z–A, Year oldest first, Year newest first, Best rated, Recently added, Recently played, Most played. Remembered per tree |
| | Jump to… | Opens the index (see below) as a list; the way to jump without L/R |
| Show | Local \| Local + Online | Same switch as in the top bar |
| | Sources | Tick list: your game folders (by folder name, "Your folders" for several), each USB stick (by label), then each online source; with counts and state ("scanning…", "offline"). Online sources are greyed while the switch is on Local |
| Filter | Genre | Tick list, nested like the genre tree; matches primary and secondary genres of a game |
| | Year | Decades as tick rows plus "From" / "To" |
| | Players, Amiga model, Controls, Rating (3+, 4+ stars) | Tick lists |
| | More filters | Format (WHDLoad, floppy, CD), Language, Kind (games, applications, demos, disk magazines), Favourites only, Never played, Has manual |
| | Reset all filters | |

- **Browse by** (sub-list): every tree of 2.2 that has games, in three blocks with a divider between them: All games, Recently played, Favourites, Recently added · Genres, Folders, Years, Publishers, Players, Amiga model, Controls, Languages · Apps and demos. Rows 56 high: icon, name, number of games. The current tree has an amber bar and amber text. A: the grid shows the top level of that tree, the panel closes, focus on the first tile.
- Opened with the Browse by tab, the list holds only the trees without a tab on screen and is the panel's only level, titled "Browse by": B closes the panel and the focus is on the tab again.
- Focus when the Browse by list opens: the current tree, if the list has it; else its first tree.
- Inside one filter the ticked values are alternatives (or); different filters combine (and). Every value shows how many games would remain.
- Switch, sources and filters are global: they apply in every tree and survive a restart. The amber number on the View button is always visible. Exception: in the Folders tree every connected source is listed, ticked or not.
- The switch to "Local + Online" takes effect at once, with no dialog first (user, 2026-12-16: "don't warn before 'online'"). The online lists are fetched only once it was on.

**Index (alphabet jump).** A section list that follows the sort: letters (`#`, A–Z) for titles, years for year sorts, star bands for rating, "Today / This week / This month / Earlier" for date sorts; none for "Most played". Only sections that exist are listed. L / R jump to the previous / next section. While jumping, a transient index bar (96 wide, at the right edge inside the safe area, over a `bg` 92 % strip) shows all sections with the current one in amber, and a bubble in the screen centre shows the target ("M", "1991") in Barlow Condensed 160. With the mouse, the bar appears when the pointer is within 96 of the right edge; clicking a section jumps.

### 2.4 Search – `search.svg`

Full screen, opened with Y, or by typing on a keyboard.

- Left: query field (424×64) and on-screen keyboard: 6 columns of 64 keys (pitch 72), A–Z, 0–9, then Space, Delete, Clear. Focus starts on the key grid.
- Right (from x 564, 5 columns of normal tiles): chips for matching categories ("Publisher: … · 14", opens that node), then "On your drives · n", then "Online · n". Results update 150 ms after each letter.
- Search covers all trees and ignores filters and source ticks; the switch decides whether the online group is shown. With the switch on Local and online matches present, a row "37 online games match – show them" appears instead of the online group.
- Matches: start of title words first, then anywhere in the title, then publisher and developer.

### 2.5 Game details – `details.svg`

First view:

| Element | Place | Content |
|---|---|---|
| Cover | 96, 132; 336×420 | Large thumbnail; shared element with the grid tile |
| Title | x 480–1136, baseline 198 | display-xl |
| Fact line | baseline 246 | `year · publisher · genre path` (label, `text-dim`) |
| Chips | y 270, height 44 | Amiga model and chipset, players, number of disks or "WHDLoad" / "CD", controls |
| Rating | y 352 | 5 stars (amber) + `4.3 · 128 ratings` |
| Description | baselines 424–544 | 4 lines of body text, then "…"; A on it opens the Reader |
| The screen | 1184, 132; 640×480 (4:3) | Screenshots as a slideshow (5 s each, 500 ms cross-fade, starts after 1.5 s), dots below. Images up to 400 px wide are scaled without smoothing. Soft light in the ambient colour around it. No screenshot: the cover, blurred |
| Action row | y 588, height 64 | **Play** (first focus) · Version (only with several versions; label = the chosen one, e.g. "WHDLoad · AGA") · Controls · Manual · Favourite (star) · More (three dots; opens the Menu panel of 2.8, whose first group is this game). Buttons without data are left out |
| Source line | baseline 702 | Where it is: `USB · GAMES-1 › folder · 3 floppy disks (ADF)`, or for online games `cloud · Amigaland · licensed download · 1.2 MB · will be saved to GAMES-1` |

Below, sections one under another; Down moves section by section, the page scrolls so that the section heading sits at y 132. Once scrolled, a compact header (small cover 48×60, title in heading size, Play button) stays at y 54–118. Sections without data are left out.

| Section | Content | A does |
|---|---|---|
| Screenshots and images | Row of thumbnails 320×240 (pitch 344): screenshots, title screen, then other images (box back, disks, maps) | Image viewer |
| Videos | Cards 320×240: preview image, title, source, length | Link card: QR code + address; desktop: opens the browser |
| Controls | Up to 6 lines "input → action" per device (joystick/gamepad, mouse, keyboard) | Controls sheet |
| Disks and settings | Left: each disk or file (label, file name, drive DF0–DF3), format, "Loaded together: disks 1–3". Right: Kickstart version, Amiga model and chipset, CPU and speed, JIT, memory, display (PAL/NTSC), fast disk loading (yes/no), runs from hard drive (WHDLoad / installable / no). Each value names its origin: game database, guessed, or "your setting" | Emulator settings for this game |
| Ratings and reviews | Rating per source (stars, votes); review cards: magazine or site, issue/date, score, and 3 lines of text if the text is stored | Reader if the text is stored, else Link card |
| Manual and instructions | Cards: publisher's manual (pages), instructions from users, readme from the archive | Reader for what is stored on the drive; Link card for a manual that exists only online |
| About | Developer, publisher, year, genres, players, languages; licence note of the online source; where the info came from and when (credit per source); links to the game's pages elsewhere (e.g. Hall of Light, Lemon Amiga); "Refetch info"; "Wrong game? Change…" | Link card for links; the chooser below for "Change…" |

Spec "Kinds of data" → place: name → title; year → fact line; description → text column; cover → cover; disk images → chip + Disks and settings; firmware, graphics, CPU/JIT, no-delay loading, hard-drive install → Disks and settings (+ model chip); mappings → Controls; manual, user instructions → Manual and instructions; other images, screenshots → the screen + first section; ratings → header + Ratings and reviews; reviews → Ratings and reviews; videos → Videos.

Sub-screens:

- **Controls sheet:** full screen; tabs per device; a drawing of the pad with a label per button, and the list. Without game data: the default ("Joystick in port 2: D-pad moves, A fires") and "No controls known for this game".
- **Reader:** full screen, one text column 1000 wide, body size; or page images (manual) fitted to the width, A toggles whole page / width. Page counter top right. If a manual cannot be shown as pages: Link card.
- **Image viewer:** full screen on `bg`; Left/Right flips; A toggles fit / exact pixel multiples.
- **Emulator settings for this game:** list of the settings above, each with a picker and its origin; "Reset to automatic".
- **Version list** (from the Version button): one row per version: format, Amiga model, language, where it is (drive and folder, or online source with cloud icon and size). The chosen one has an amber tick. Default: local before online, hard-drive version before floppy; the user's choice is remembered. Play, the chips, the source line and "Disks and settings" follow the chosen version.
- **Which game is this?** When the info sources give several possible matches, nothing interrupts browsing: the game shows what its files tell, and a line under the source line says "Not sure which game this is" with a button [Choose]. The chooser lists the candidates (cover, title, year, publisher) and "None of these". The same chooser opens from About › "Wrong game? Change…" to correct a wrong match. All open cases are listed under Menu › Games to identify.
- **L / R on Details:** previous / next game of the grid it was opened from.

### 2.6 Downloading an online game – `components.svg`

1. A on an online tile opens Details (never downloads directly: Details shows size, source, licence note and target stick first).
2. **Download and play** (first focus). The button keeps its place and shows the phase: `Downloading · 42 %` with a 6-high amber bar along its bottom edge → `Checking …`, `Unpacking …` (only archives Amiberry can't open) and `Adding …`, with the full bar pulsing, as these have no progress of their own → `Play`, then the game starts by itself. Adding scans only the game's new folder and does not wait for a scan of the drive; it takes well under a second. Below the row, in place of the source line and its icon: `510 KB of 1.2 MB · from Amigaland · to GAMES-1`. A second button "Cancel" appears while it runs. The compact header shows Play only once the game is on a drive.
3. Leaving Details does not stop the download. The tile shows a progress ring, the top bar the activity. When it finishes away from Details, the game does not start; a toast says "Nebula Run is ready" and the tile loses its badge.
4. **Target:** the stick set under Settings › Library › Save downloads to (default: first writable stick, else the first of your game folders). With several writable sticks and no choice made yet, a dialog asks once.
5. **Failure:** the button becomes "Retry download" (label in `error`), with the reason below in plain words: no internet / the source does not answer / the file is no longer there / the stick is full (needs x MB, y MB free) / the stick was removed / the file is damaged / the stick is read-only. "Details" shows the technical message. Partial files are removed. The tile gets a red badge until retried or dismissed (Menu › Remove failed download).

### 2.7 Launching and returning – `launch.svg`

1. Check before launch: ROM present (else 2.11), game files reachable (else error dialog).
2. **Lights down** (animation 12): everything fades out to plain `bg` except the cover, which moves to the centre (384×480 at 768, 150) with its glow. Below: title (display-l), one status line, a 384×6 progress bar when there is something to wait for: "Unpacking …", "Getting WHDLoad (once only) · 64 %". Hints at y 910–962: "Back to the launcher: HOME + MENU · keyboard: F12, then Quit", and for games with more disks than drives "Next disk: HOME + R".
3. The screen stays at least 1200 ms, then fades to black and the emulator takes over the display: full screen on a kiosk or when ARL is full screen, else in its own resizable window (`decisions.md`).
4. **WHDLoad missing and its download fails:** dialog "WHDLoad could not be fetched. It is needed once, for hard-drive games. Check the internet connection." [Try again] [Close]. Other games are not affected.
5. **Return** (any way of leaving the emulator, including closing its window on a desktop and the "Back to launcher" icon on the Amiga's Workbench): black, then Details fades in, focus on Play. "Recently played" is updated.
6. **Did not start** (emulator ended within 5 s or reported an error): dialog "Nebula Run did not start" with the reason, [Try again] [Emulator settings] [Close], "Details" for the log lines.

### 2.8 Menu

Right panel, 520 wide, opened with MENU. Rows that do not apply are left out.

| Group | Rows |
|---|---|
| Focused game | Add to / Remove from favourites · Refetch info for this game · Emulator settings · Wrong game? Change… (2.5) · Delete downloaded files (asks; only for downloaded games) |
| Library | **Refetch info…** (the spec's "refetch metadata"; the only way stored info is fetched again) → "This view (214 games)" / "All games" → confirmation with the number of games and the estimated time ("about 4 minutes; sources are asked slowly on purpose"), [Refetch] [Cancel]; runs as background activity · Games to identify (12) → list, each opens the chooser of 2.5 · Rescan drives · Update online lists |
| | Prepare stick for THEA1200… → choose stick → summary (games to copy or convert, what cannot be converted, space needed) → runs as background activity → result |
| App | Activity · Settings · Eject drive › (each stick) · Help (button overview) · Quit (asks; on a kiosk device also Shut down and Restart) |

### 2.9 Settings

Full screen: sections left (rows 56), options right. No accounts, logins or keys anywhere.

| Section | Options |
|---|---|
| Library | Save downloads to · Titles under covers (off) · Fetch game info for new games (on) · Rescan drives |
| Online | Each online source on/off with its licence note · Game-info sources on/off · Update online lists (weekly / only by hand) |
| Emulation | Kickstart ROMs found (version, where) + "Check again" + "Get ROMs" (2.11) · Picture: sharp pixels / fill screen · Defaults for games without own settings |
| Controllers | Connected controllers · Test · Remap buttons · Confirm with bottom or right button |
| Screen and sound | Full screen / window (desktop) · Screen fit 0–5 % · Motion: full / reduced · UI sounds (off) · Button hints on/off |
| System | Language · Storage used per drive · About: version, licences (Amiberry GPL-3 with source link, fonts, others), credits for the game-info sources, WHDLoad note · Show log |

### 2.10 First start and empty states – `first-start.svg`

**Splash:** word mark on `bg`, at least 600 ms, until the database is open.

**First start** appears once, and again at any start while ROMs or games are missing. Cards have a state icon (tick `ok`, warning `accent`, progress ring) and are as high as their text; [Start browsing] is always enabled. Beside it, only while no Kickstart ROM is found (not while ROMs are looked for, not once they are found): "You can browse now. ROMs are needed to play."

On a desktop (not a kiosk) it is one page, "Where are your Amiga games?":

| Card | States |
|---|---|
| Game folders | The folders' names, or "No folder chosen yet"; [Choose folder …] (the system's folder dialog, several folders; without one, a line to type the path in). Below, live while the page shows: "176 games in 2 folders and 1 stick so far · scanning" with the scan bar (the sticks the user chose count too). Before anything is chosen, no count and no bar: nothing is scanned |
| Kickstart ROMs | Looking: "Looking for ROMs in your game folders …" · Found: tick, "Kickstart 1.3 and 3.1 found in ~/Games/Amiga/ROMs", [Change …] · None: warning, "No Kickstart ROM found", [Choose folder …] [Get ROMs] |
| Online games | Toggle with the source names; it turns at once, no question first |

Right after a game folder is chosen, a quick look through the game folders for Kickstarts: breadth first, at most 4 levels, 2000 folders and 1.5 s, no hidden folders, no archives, Amiga Forever's encoded ROMs with `rom.key`. The first folder with a Kickstart becomes the ROM folder, unless the user has chosen one: a choice always wins. Kickstarts the game scan finds in the game folders do the same later. Nothing waits for the look.

On a kiosk, three cards:

| Card | States |
|---|---|
| Amiga ROMs | Found: "Kickstart 1.3 and 3.1 found on GAMES-1" (or "in Kickstarts", the folder of ROMs found outside sticks) · Missing: "No Kickstart ROM found" + [Get ROMs] (2.11) |
| Games on your drives | One line above the scan bar: one drive by name with its games so far ("USB · GAMES-1: 1,204 games so far, still scanning …"), several as a total ("12 games on 3 drives so far · scanning 2 drives") · None: "Insert a USB stick with Amiga games" |
| Online games | Toggle, off by default, with the source names |

[Start browsing] is focused and always enabled, with the line about ROMs as above.

Local folders are never called "this device": one game folder is shown by its name ("Amiga games"), several as "Your folders"; Settings and the details page show their paths, with `~` for the home folder.

**Empty states** fill the grid area: icon 96, headline (display-l), one sentence (body, `text-dim`), buttons.

| Case | Headline and sentence | Buttons |
|---|---|---|
| No local games, switch on Local | "No games here yet" – Insert a USB stick with Amiga games, or look at the free and licensed games online | Show online games · Where do games go? |
| Stick without games | "No games found on GAMES-1" – Looked for WHDLoad, ADF, DMS, ZIP, 7z, ISO | Rescan · Help |
| Filters leave nothing | "No games match" – 3 filters are active | Reset filters |
| Favourites empty | "No favourites yet" – Mark a game with the star on its page | – |
| Search without result | "Nothing found for 'xyz'" | (online hint row as in 2.4) |
| Online lists not loaded, offline | "Can't reach the online sources" – Your own games are still here | Try again · Show local only |

### 2.11 No Kickstart ROM – `no-rom.svg`

Dialog (1200 wide) when Play is chosen without a suitable ROM, and from [Get ROMs].

- Title: "This game needs a Kickstart ROM".
- Text, no ROM at all: "Amiga games need the Amiga system software (a Kickstart ROM). None was found in your folders or on your USB sticks." Text, wrong version only: "This game needs Kickstart 3.1 (A1200). Only Kickstart 1.3 was found."
- Steps: 1 Buy Amiga Forever (Plus Edition): amigaforever.com · 2 Copy the ROM files to a USB stick, folder `Kickstarts` · 3 Insert the stick and choose Check again.
- Line in `text-dim`: "Needed: Kickstart 1.3 (A500). Found: none."
- Right: QR code of the shop address, "Scan to open the shop".
- Buttons: [Check again] (focused) · [Open shop in browser] (desktop only) · [Close].

Browsing and downloading work without ROMs.

### 2.12 Sticks, errors, background activity

**Sticks**

| Event | UI |
|---|---|
| Inserted, not chosen (desktop) | A USB stick the user has not chosen is not read or written, marker or not: toast "PHOTO is left untouched" with "Look for games on PHOTO" (a click; also a row in Settings › Library). Chosen once, it is used whenever it comes and listed under Settings › Library › Game folders, where it can be removed. Fixed drives and host mounts (other partitions, /mnt, /media) are never offered: only a folder the user adds. Settings › Library › "Look for games on all USB sticks" uses every stick (and lists each) |
| Inserted | Toast "GAMES-2 connected – scanning". Known games appear at once, new ones as they are found; a 3-high amber line under the top bar (y 120–123, above the location line) shows scan progress; toast at the end "GAMES-2: 412 games, 37 new" |
| Removed | Toast "GAMES-2 removed – 412 games hidden"; its tiles fade out, the grid closes up. On Details of such a game: dialog "The stick with this game was removed" [OK] → Library |
| Removed while writing or downloading | Dialog "GAMES-2 was removed while saving. The last download may be incomplete." [OK]; the download is marked failed |
| Eject (Menu) | Toast "GAMES-1 can be removed now", or dialog "GAMES-1 is busy (downloading 1 game)" [Wait] [Cancel download and eject] |
| ROMs appear on a stick | Toast "Kickstart 3.1 found on GAMES-2" |

**Errors:** three levels.

| Level | Used for | Look |
|---|---|---|
| Toast | Information, success, problems that need no decision (source offline, info for 3 games not found) | Bottom right in the row of the hint bar, right of the hints (pages are solid `bg` there, so a toast covers no text or control), `surface`, 56 high, icon + one line (cut to the room; an offer's action words in `accent` after it, alone when the room is short); 5 s, an offer 10 s; one at a time, a new one takes the place of the last |
| In place | Problems of one element: download button, empty state, a source row ("offline") | Text in `error` next to the element |
| Dialog | Needs a decision or blocks the action: game did not start, no ROM, stick full or removed, WHDLoad fetch failed, database damaged ("Rebuild from the files on the stick") | Centred, radius 24, title, one or two sentences, "Details" (technical text, collapsed), 1–3 buttons, the safe one focused |

Wording: what happened, then what to do; no codes in the main text.

**Background activity** never blocks the UI.

- Top-bar indicator: ring (progress or spinning) + the most important job in words ("Scanning GAMES-2 · 62 %", "Fetching game info · 37 of 412", "Downloading 2 games"). The words show only where they fit between the tabs and the switch (2.1); at 16:9 it is the ring alone. It is focusable and opens the Activity panel.
- **Activity panel** (right, 600): running jobs with bar, numbers and [Pause] / [Cancel] where possible; below, the last 20 finished or failed jobs. Waiting states are named: "waiting – offline", "waiting – asking the source slowly".
- Covers of online games arrive slowly (about one per second per source). Tiles show the generated cover at once and cross-fade to the real one.

### 2.13 Back button

Every screen and panel with a way back shows it at its top left, as the visible "<" the user asked for: "I would like an on-screen button to go back. Fine to just be '<'. But it should be visible."

| Where | Place |
|---|---|
| Library inside a category | Location line: x 96, y 126 (2.2). None at a tree's top level: above it are only the tabs |
| Details, Search, Reader, Image viewer (no title at the top) | x 96, y 64: centred on the line of the Library's top bar, above the page. On Details the compact header (small cover, title) starts after it, at x 164 |
| Help, Controls sheet, Settings › Show log, Settings › Controllers test and Remap (title at y 96) | x 96, centred on the title's line; the title moves to x 164 |
| Settings, and the side panels: View, Menu, Activity, Version list, game chooser, emulator settings | In the panel, at the content's left edge, centred on the title's line; the title moves 68 to the right. In a sub-list it goes back one level and keeps the focus, so A, A climbs |

- Look: disc 44, `surface-hi`, `arrow-left` 28 in `text`; focused: fill `text`, arrow `bg` (1.5).
- A or a click does what B does on that screen. Pointing at it focuses it.
- Pad and keys: Up from the topmost item of the screen reaches it (the description or the action row on Details, the top row of keys on Search, the tabs on Help and the Controls sheet, the top of the text on the Reader and the log, any place on the Image viewer, the first row of a panel); Down gives the focus back. The hint reads "A Back" (or "Close") while it has the focus.
- The Controllers test and Remap read every pad button, so there it is for the mouse only; B twice and Esc stay.
- None on the first start (no screen below it) and on the launch screen (B cancels only while preparing; it is not a page to stay on).
- Right click, the mouse's back side button and the clickable hint "Back" remain ways back (5).

## 3. Online-only games compared to local ones

| | Local | Online, not downloaded | Downloading | Failed | Source offline |
|---|---|---|---|---|---|
| Tile | Cover | Same cover, same brightness, cloud badge | Badge becomes a progress ring (amber arc, arrow) | Red badge with "!" | Cloud with a stroke through it |
| Marquee fact line | year · genre · publisher | cloud icon `Online · Amigaland · 1.2 MB` | `Downloading · 42 %` | `Download failed` in `error` | `Online · Amigaland · offline` |
| Details button | Play | Download and play | Phase + bar, and Cancel | Retry download + reason | Download and play, disabled, "Amigaland can't be reached" |
| Details source line | drive, folder, format | source, licence note, size, target stick | bytes done of total | reason | – |
| Menu | Delete downloaded files (if it came from online) | – | Cancel download | Remove failed download | – |

After the download the game is a local game on the target stick: the badge pops and disappears, and the game is listed under "Recently added". A game that exists locally and in an online list appears once, as local; the online copy is one more entry in its version list. Sorting mixes local and online games. Nothing else differs: no dimming, no separate section, no extra text on the tile.

## 4. Motion

All animations are time-based (the display may run at 50 or 60 Hz) and can be re-targeted while running. Exits are shorter than entries.

| Curve | cubic-bezier | Use |
|---|---|---|
| `standard` | 0.2, 0, 0, 1 | Moves and scale changes on screen |
| `enter` | 0.05, 0.7, 0.1, 1 | Things that come in |
| `exit` | 0.3, 0, 0.8, 0.15 | Things that leave |
| `out-cubic` | 0.215, 0.61, 0.355, 1 | Scrolling |
| `out-back` | 0.34, 1.56, 0.64, 1 | Small pops (star, badge) |
| `linear` | – | Opacity cross-fades, progress values |

| # | Event | What changes | ms | Curve |
|---|---|---|---|---|
| 1 | Focus moves to another tile | Old tile scale 1.10→1.00, ring and glow 1→0; new tile 1.00→1.10, ring and glow 0→1; together | 150 | `standard` |
| 2 | D-pad held | First repeat after 350 ms, then every 110 ms, after 10 repeats every 70 ms; animation 1 shortens to 90 ms; marquee and backdrop wait for rest | – | – |
| 3 | Grid scrolls a row | Grid moves by 314 in y | 300 | `out-cubic` |
| 4 | Marquee text changes | Old text opacity 1→0 (80 ms); new text 0→1 and 8 up → 0 (120 ms) | 200 | `linear` / `enter` |
| 5 | Backdrop changes | 300 ms after focus rests: cross-fade old → new | 500 | `linear` |
| 6 | Idle dim | After 20 s: unfocused tiles opacity 1→0.55; on input back to 1 in 150 ms | 1000 | `linear` |
| 7 | Enter a category | Current grid scale 1→1.08 and opacity 1→0 (200 ms, `exit`); new grid, starting at 120 ms, scale 0.94→1 and opacity 0→1 (250 ms, `enter`); the new path part slides in 16 from the right (200 ms); the Back button fades in when the top level is left | 370 | as noted |
| 8 | Back to the parent | Current grid scale 1→0.94, opacity 1→0 (180 ms, `exit`); parent, starting at 100 ms, scale 1.08→1, opacity 0→1 (220 ms, `enter`); the last path part fades out (150 ms), and the Back button with it at the top level | 320 | as noted |
| 9 | Switch tree, sort or filter | Old grid opacity 1→0 (150 ms); new grid 0→1 and 24 up → 0 (200 ms, `enter`). Tree: the amber bar slides to the new tab (200 ms, `standard`), the path cross-fades | 350 | as noted |
| 10 | Panel opens / closes | Panel slides in from its edge by its width; scrim 0→60 %. Open 250 ms `enter`, close 200 ms `exit`. Sub-list inside a panel: slides in by 48 + fade, 200 ms `enter` | 250 / 200 | as noted |
| 11 | Open Details | Cover flies and grows from its tile to 96,132 / 336×420 (350 ms, `standard`); grid opacity 1→0 and scale 1→1.04 (200 ms); Details text, screen and buttons, starting at 150 ms, opacity 0→1 and 24 up → 0 (250 ms, `enter`); backdrop as 5. Close: text out 150 ms, cover flies back 300 ms, grid in 200 ms | 400 / 300 | as noted |
| 12 | Launch | Text, buttons, screen and backdrop opacity → 0, leaving plain `bg` (300 ms, `exit`); cover moves to the centre and grows to 384×480 (400 ms, `standard`); title and hints fade in (200 ms, after 300 ms); stays ≥ 1200 ms; all → black (250 ms, `linear`) | ≈ 1900 | as noted |
| 13 | Return from a game | Black → Details opacity 0→1; backdrop from 0 to full | 400 | `linear` |
| 14 | Press A | Element scale → 0.97 of its focused scale (80 ms), back (120 ms) | 200 | `standard` |
| 15 | Move against an edge | Focused element shifts 8 in that direction (60 ms), back (140 ms) | 200 | `standard` |
| 16 | Index jump (L / R) | Target ≤ 3 rows away: scroll as 3. Further: grid opacity 1→0 (100 ms), jump, 0→1 (150 ms). Bubble: scale 0.8→1 and opacity 0→1 (120 ms, `enter`), stays 600 ms after the last press, fades 200 ms. Index bar slides in 150 ms, leaves 1500 ms after the last use (200 ms fade) | – | as noted |
| 17 | Button, row or key gets focus | Fill and label colours cross-fade; buttons scale 1→1.03 | 120 | `standard` |
| 18 | Details: next section | Page moves in y to the section; compact header fades in/out (200 ms) | 350 | `out-cubic` |
| 19 | Details: previous / next game (L / R) | Whole page slides out by 120 and fades (150 ms, `exit`); the other comes in from the opposite side (220 ms, `enter`) | 370 | as noted |
| 20 | Screenshot slideshow / image viewer | Slideshow: cross-fade 500 ms every 5 s. Viewer: images slide by one screen width, 250 ms `standard` | – | as noted |
| 21 | Cover image arrives | Generated cover → real cover, cross-fade | 200 | `linear` |
| 22 | Tile added / removed | Added: opacity 0→1, scale 0.9→1 (250 ms, `enter`). Removed: opacity → 0 (200 ms). Others move to their new place (300 ms, `standard`) | 300 | as noted |
| 23 | Download progress | Ring arc and button bar follow the value, eased over 200 ms between reports. Done: ring fills, badge scale 1→1.3→0 (400 ms, `out-back` then `exit`). "Checking", "Unpacking", "Adding": bar opacity pulses 1↔0.5 every 800 ms | – | `linear` |
| 24 | Favourite toggled | Star scale 1→1.35→1, colour → `accent` | 300 | `out-back` |
| 25 | Toast | In: 32 from the right + fade (200 ms, `enter`); stays 5 s; out: fade (150 ms, `exit`) | – | as noted |
| 26 | Dialog | Scrim 0→70 % (150 ms); dialog scale 0.94→1 and opacity 0→1 (200 ms, `enter`); close 120 ms `exit` | 200 | as noted |
| 27 | Search opens | Screen opacity 0→1 (200 ms); keyboard 24 from the left (250 ms, `enter`); result changes cross-fade 120 ms | 250 | as noted |
| 28 | App start | Word mark opacity 0→1, scale 0.96→1 (400 ms, `enter`); then cross-fade to the Library (400 ms), rows rising 24 with 40 ms delay per row (250 ms each, `enter`) | – | as noted |
| 29 | Activity ring, scan line | Ring: one turn per 1000 ms when no progress value exists. Scan line follows the value | – | `linear` |

**Reduced motion** (setting): no scale, no movement; focus is ring only; every transition becomes a 120 ms cross-fade.

## 5. Input

Gamepad first. Buttons are named as on THEGAMEPAD; Xbox-style pads map by position.

| THEGAMEPAD | Xbox-style pad | Keyboard | Mouse |
|---|---|---|---|
| D-pad | D-pad or left stick | Arrow keys | Pointing at an item focuses it |
| A | A | Enter (Space outside text entry) | Left click |
| B | B | Esc (Backspace outside text entry) | Right click, the back side button of the mouse, or the Back button (2.13) |
| X | X | F4 | Click on "View" |
| Y | Y | F3, Ctrl+F, or just type | Click on the search icon |
| L / R | LB / RB | Page Up / Page Down | Wheel (see below) |
| HOME | Start (Menu) | Tab | Click on a tab |
| MENU | Back (View) | F10 or the Menu key | Click on the three dots |
| – | LT / RT: one screen up / down | Home / End: first / last item | – |

Global rules:

- **Hold A for 700 ms = B.** With D-pad + one button everything is reachable: every panel and Search have a button in the top bar. A acts on release.
- Keyboard extras: F1 Help · Ctrl+D favourite · Ctrl+Q quit (asks). Full screen only in Settings › Screen (desktop): F11 is Amiberry's quit key.
- Mouse: the pointer appears on movement and hides after 3 s or on any pad or key input. Wheel: one row per notch in grids, one section on Details, lines in the Reader. A click on the scrim closes a panel, or a dialog that has Close or Cancel. The tabs, the Back button and the path parts of the location line are clicked like any item.
- Mouse and hints: a hint in the hint bar is a button for the mouse. Pointing at it turns glyph and word to `text`; a click does what the hint says. So every screen has a way back for the mouse besides the Back button (2.13): the hint "Back". Hints do not take the focus and are not reached with the pad or the keys.
- Pads with swapped A/B positions: setting "Confirm with" (2.9). Glyphs in the hint bar follow the device used last.

Per screen (only what differs or needs saying):

| Screen | D-pad | A | B | X | Y | L / R | HOME | MENU |
|---|---|---|---|---|---|---|---|---|
| Library | Move in the grid; edges see 2.1 | Game: Details. Category: enter | Up one level; at the top level: focus to the current tree's tab | View panel | Search | Previous / next index section | Focus to the current tree's tab | Menu |
| Top bar | Left / Right between items (tabs, Browse by, activity, switch, View, Search, Menu); Down to the grid | Activate. Tab: that tree, focus on its first tile. Browse by: View panel, Browse by list | To the grid | View | Search | – | To the current tree's tab; pressed there: to the grid | Menu |
| Location line | Left / Right between the Back button and the path parts; Up to the current tree's tab; Down to the grid | Back button: up one level. Path part: that level | Up one level | View | Search | – | To the current tree's tab | Menu |
| View panel, Menu, Activity, Version list, game chooser | Up / Down; Left closes (at the top level) | Change, tick, open sub-list. Tree in Browse by: choose, close | Back one level, then close | Close (View) | – | First / last row | – | Close (Menu) |
| Search | Move over keys; Right from the last key column to the results | Type the key; on a result: Details | Close | Delete last letter | Space | Keys ↔ results | Library, focus on the current tree's tab | – |
| Details | Left / Right in a row, Up / Down between rows and sections | Activate button or card | Back to the grid | – | Search | Previous / next game | Library, focus on the current tree's tab | Menu (game rows first) |
| Reader | Up / Down scroll (hold: continuous) | Toggle page fit (manual pages) | Close | – | – | Previous / next page | – | – |
| Image viewer | Left / Right flip | Toggle fit / pixel multiples | Close | – | – | Previous / next | – | – |
| Controls sheet | Left / Right switch device tab | – | Close | – | – | Previous / next tab | – | – |
| Settings | Up / Down; Left / Right between sections and options | Toggle or open picker | Back | – | – | Previous / next section | – | – |
| Dialog | Left / Right between buttons | Activate | Close or Cancel if present | – | – | – | – | – |
| Launch screen | – | – | Cancel while still preparing | – | – | – | – | – |

In the game the emulator has the input. HOME + MENU quits to the launcher, HOME + R inserts the next disk, F12 opens the emulator's own menu with Quit (see section 8).

## 6. What the logic must provide to the UI

Everything is observable: the UI subscribes and never polls. Wording of messages is the UI's job; the logic gives kinds and values.

**App and session**
- Start-up state (opening database, ready) and a place to store and restore the UI session: tree, node path, focused item id, switch, source ticks, filters, sort per tree.
- Capabilities of the platform: can open a web address in a browser, can shut down / restart, kiosk or desktop, can eject drives.
- Network state: online / offline.

**Sources** (observable list)
- Per source: id, kind (your game folders, USB stick, online), name (stick label), state (connected, scanning with progress, ready, offline, error with reason), writable, free space, number of games, ticked by the user, is download target. Online sources also: licence note, age of the list, on/off.
- Events: source added, source removed, ROMs found on a source.
- Commands: tick / untick, eject (result: done or busy with reason), rescan, set download target.
- The switch Local / Local + Online as a settable value, and whether online games were on once (the lists are fetched only then).

**Category trees**
- List of trees (2.2) with id, name, icon id, number of games under the current switch, sources and filters.
- Per node: id, name, path from the root (id and name of every level, so the location line can open any of them), child nodes (observable, each with its game count), number of games below, up to 4 representative games for the mosaic, whether it has an "All" child.
- Outside the Folders tree a game with several versions is one entry; in the Folders tree every copy is an entry.

**The current view** (what the grid shows)
- Input: node, switch, source ticks, filters, sort. Output: one ordered observable list (category entries first, then games) with stable ids, random access by index, total count, and change notices (added, removed, moved, changed) that keep ids stable, for thousands of entries.
- Index sections for the current sort: label and first index of each.
- Counts: games in the view, and how many of them are online-only.
- Filters: for each filter its values with label, ticked state and the count of games that would remain; the number of active filters; reset. Available sort orders.
- Search: for a query, two observable result lists (local, online) and matching categories (kind, name, count), fast enough to follow typing; the count of online matches even when the switch is on Local.

**Game, short form** (for tiles and the marquee)
- Id, title, kind (game, app, demo), year, genre path, publisher.
- Cover: path of the image file or none, plus a version value that changes when the image changes; for online covers also "not fetched yet / fetching / ready", and a way to ask for the covers of the visible rows first and to drop requests for rows scrolled away.
- Availability: local / online-only / downloading (progress 0–1, phase) / failed (reason kind) / source offline; source name; download size.
- Favourite, last played, times played, date added.

**Game, full form** (loaded when Details opens; fields may arrive later while info is fetched)
- Description, developer, publisher, year, genres, players, languages, Amiga model and chipset, format.
- Disks and files: label, file name, source and folder, size, drive assignment; whether all are loaded together.
- Emulator settings: effective value and origin (game database, guessed, user) for Kickstart version, model and chipset, CPU and speed, JIT, memory, PAL/NTSC, fast disk loading, hard-drive use (WHDLoad / installable / no), devices in the two ports; the allowed values per setting; commands to set and reset an override.
- Controls: per device a list of input → action, plus free text.
- Images: screenshots and other images with path, pixel size and kind (in-game, title screen, box back, disk, map, other).
- Videos: title, source, web address, preview image, length.
- Documents: manual (as text, or as pages: page count and a page image on request at a given width, or only a web address); instructions from users; readme texts; reviews (source, issue or date, score as given and as 0–100, excerpt, full text or web address).
- Ratings: per source score and number of votes; one combined value 0–5. Reviews and manuals may be a web address only.
- Origin: licence note of the online source; which info source gave what and when; state of the info fetch (never, queued, fetching, done, failed).
- Versions: list with format, Amiga model, language, source and folder, availability (as in the short form), size; which one is chosen; command to choose. Disks, emulator settings and availability above belong to the chosen version.
- Match state: sure / unsure with candidates (title, year, publisher, cover) / none; commands: choose a candidate, "none of these", change a match. The number of unsure games, and their list.
- Links: the game's pages at other sites (name, web address).
- Commands: play, download (and play), cancel download, delete downloaded files, toggle favourite, refetch info.

**Downloads** (observable list of jobs)
- Game id, phase (queued, downloading, checking, unpacking, adding to library), bytes done and total, target source, reason kind on failure (no network, source not answering, file gone, target full with needed and free space, target removed, file damaged, target read-only), technical message.
- Events: finished (the game is now local), failed. A question to the UI when no download target is set and several are possible.

**Launch**
- Check before launch: ok / ROM missing (versions needed, versions found) / game files not reachable / no space to unpack.
- Phases with progress: unpacking, getting WHDLoad, starting; failure of the WHDLoad fetch with reason.
- What to show as hints: the quit chord and key, whether a disk-swap hint applies.
- The hand-over: a signal to the UI to release the display before the emulator starts, and the result afterwards: normal end with play time / did not start (reason, log lines) / crashed.

**ROMs**
- Kickstart ROMs found (version, model, where), scan state, command "check again", the shop address (Amiga Forever) and the folder name to copy ROMs to.

**Background jobs** (observable list)
- Kind (scan, online list update, info fetch, download, WHDLoad fetch, stick preparation), title values (which stick, which source), progress (done and total, or unknown), state (running, paused, waiting with reason, done, failed with reason), can pause, can cancel; commands pause, resume, cancel.
- One summary value for the top bar: the most important running job and the number of jobs.
- History of the last 20 finished or failed jobs.

**Refetch info**
- For a scope (one game, current view, all games): the number of games and an estimated duration before starting; start command; the run itself is a background job.

**Prepare stick for THEA1200**
- For a chosen stick: what will be copied or converted, what cannot be, space needed and free; start command; background job; result list.

**Settings**
- Every setting of 2.9 as an observable value with its allowed values.

**Events for toasts and dialogs**
- Stick connected (name), scan finished (games found, new), stick removed (name, games hidden), stick removed while writing, download finished or failed (game), info fetch finished (games updated, not found), eject done or refused, ROM found, database damaged (can rebuild), any other error as: kind, values, technical text, possible actions.

## 7. Rules for the renderer (Raspberry Pi 4, THEA1200)

- A frame in the Library draws about 50 textured quads: backdrop (2 while cross-fading), up to 28 tiles, glow, ring, text textures (tabs, path, marquee), hint bar. Only one full-screen translucent layer (scrim) at a time.
- Redraw only while an animation runs or data changed.
- Thumbnails are decoded and composed off the UI thread, at most 2 texture uploads per frame. Keep the visible rows ± 2 rows as textures; cache up to 200 thumbnails (about 58 MB at 240×300; about 26 MB at 160×200 on a 720p device with 512 MB RAM).
- While the D-pad is held, tiles without a ready thumbnail show a flat plate in `surface-hi`; loading starts when the focus rests.
- Grid transitions animate one transform of the whole grid, not each tile. Text is rasterised into textures when it changes, never per frame.
- Rounded corners of covers are part of the thumbnail; ring and glow are stretched 9-part textures (the glow tinted per game); fades to `bg` are a small gradient texture.
- Scaling of screenshots up to 400 px wide: nearest neighbour; everything else linear.

## 8. Open points for the software design

- The quit chord (HOME + MENU), the disk-swap chord (HOME + R) and the keyboard way out (F12, Quit) are proposals; they must be set in the emulator configuration the launcher writes. If they change, only the hint texts change.
- Manual pages: the design assumes the logic can deliver page images. If not, the Reader falls back to the Link card.
- "Prepare stick for THEA1200" follows `decisions.md`; its exact steps depend on the conversion design.
- Font licences (SIL Open Font License 1.1 for Inter and Barlow) are stated from memory, not checked online in this task: confirm with the licence file of each font when the files are added.
- Not in this version: save states on the details page, playing videos inside the app, touch input.

## 9. Mockups

Static SVG, 1920×1080, in `docs/design/ux/`. Game names and covers are invented placeholders. The mockups are older than the icon set: icons, hint glyphs and generated covers follow `docs/design/icons/` (see `icons/usage.svg`). They are also older than the tabs, the location line and the merged View panel: `library.svg`, `category.svg`, `browse-panel.svg` and `view-panel.svg` still show the Browse-by button and panel, no location line, and marquee and grid 44 higher; sections 2.1 to 2.3 apply. The files name the real fonts first; without them installed, a system font is used and titles look wider than designed.

Not verified: the files were checked for layout only with a simplified raster render (flat colours instead of gradients, a substitute font). How gradients, glow and the real fonts look in a browser was not checked.

| File | Shows |
|---|---|
| `library.svg` | Library, "All games": top bar with activity and switch, marquee, grid with a focused tile, online badges, a download ring, a generated cover, a square cover, hint bar |
| `category.svg` | Library inside Genres › Shooter: "All" tile, sub-category tiles (one focused), then games; two filters active |
| `browse-panel.svg` | The former Browse-by panel. Its rows are now the list View › Browse by (2.3) |
| `view-panel.svg` | View panel before the merge: switch, sort, jump, filters with active values; the row Browse by and the new order are missing |
| `view-sources.svg` | View › Sources: your game folders, USB sticks, online sources |
| `details.svg` | Details of a local game, first view |
| `search.svg` | Search with on-screen keyboard, local and online results |
| `launch.svg` | Launch screen with the one-time WHDLoad fetch and the hints |
| `first-start.svg` | First start with a missing ROM and a running scan |
| `no-rom.svg` | Kickstart ROM dialog with the Amiga Forever referral |
| `components.svg` | Tile states, buttons, switch, download button states, colours, type |
