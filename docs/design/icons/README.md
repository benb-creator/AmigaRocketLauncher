# Icons, app icon, generated covers, shapes

Graphics for the UI of `docs/design/ux.md`. Sizes are in units (1 unit = 1 px at 1920×1080), colour names are the tokens of `ux.md` 1.1.

| File | What |
|---|---|
| `ui/*.svg` | 72 UI icons |
| `glyphs/*.svg` | 27 hint-bar glyphs: gamepad buttons, key caps, mouse buttons |
| `overview.svg` | All icons and glyphs with their names |
| `usage.svg` | Icons, glyphs and shapes in place: top bar (drawn before the tree tabs: it still has the Browse-by button), tiles with badges and focus, buttons, chips, toasts, menu rows, hint bars |
| `app-icon.svg`, `app-icon-small.svg` | App icon, 48 px and larger / 16 to 32 px |
| `workbench-icon.txt`, `workbench-icon.svg` | Icon for the Workbench drawer: pixel rows, and a preview |
| `cover-template.svg`, `cover-template-screenshot.svg`, `cover-examples.svg` | Generated cover: the two forms with the layout in comments, and 16 examples |

![All icons](overview.svg)

![In place](usage.svg)

## 1. Icon style

- Grid 24×24, drawing inside 2…22 (glyph shapes 1…23). Lines 2 thick with round ends and corners, no fill. Filled only: `play`, `pause`, `star-fill`, dots, the lit part of a glyph.
- One colour. The files use `currentColor`; the UI takes the coverage as alpha and tints it (`text`, `bg` on a focused item, `text-dim` in hints and chips, `online`, `accent`, `ok`, `error`).
- **Drawn 36 units high** (line 3), not 32: at 720p that is the 24 px grid itself, so lines fall on whole pixels on THEA1200; at 1080p the line is 3 px. Other sizes: 28 in text lines, chips and badges; 48 for the state icon of a first-start card; 96 in empty states (`text-faint`).
- Rasterise from the SVG at the final pixel size (units × window height / 1080); do not scale a bitmap.
- SVG subset: `path` (M L H V A C Q Z, absolute), `circle`, `ellipse`, `rect` with `rx`, `polyline`, `polygon`; own `fill` or `stroke-width` on single elements. No transforms, groups, styles, text, gradients or masks.
- Not verified: rendered with resvg 0.51 only, not in a browser.

## 2. UI icons

| Icon | Shows | Used for |
|---|---|---|
| `browse` | four tiles | Not used at present. It was the Browse-by button of the top bar, which the tree tabs replaced (`ux.md` 2.2) |
| `more` | three dots | Top bar: Menu. Details: More |
| `search` | magnifier | Top bar: Search; query field; empty state "Nothing found" |
| `view` | sliders | Top bar: View (with label and amber count); empty state "No games match" |
| `sort` | arrows up and down | View panel: Sort by |
| `arrow-left` | arrow | Back button: location line in the Library, full screens with a parent, side panels (`ux.md` 2.2, 2.13) |
| `arrow-right` | arrow | "Show them" rows, next step |
| `arrow-up`, `arrow-down` | arrows | Sort direction; `arrow-down` inside the download ring of a tile badge |
| `chevron-right`, `chevron-left` | angle | Row opens a sub-list; image viewer left / right |
| `chevron-up`, `chevron-down` | angle | Pickers, more above / below, "Details" in dialogs; `chevron-down` after the label of the Browse by tab |
| `close` | cross | Cancel download, Clear (on-screen keyboard), dismiss |
| `check` | tick | Tick boxes, chosen row (amber) |
| `plus`, `minus` | plus, minus | Steppers (Screen fit, Year from / to) |
| `refresh` | round arrow | Refetch info, Retry download, Try again, Check again, Restart |
| `swap` | two arrows | Wrong game? Change… |
| `external` | arrow out of a box | Open in browser (link card, shop) |
| `exit` | arrow out of a door | Quit |
| `power` | power sign | Shut down |
| `trash` | bin | Delete downloaded files, Remove failed download |
| `eject` | eject sign | Eject drive; toast "can be removed now" |
| `scan` | frame with a line | Rescan drives, scanning |
| `play` | triangle, filled | Play; compact header; resume a job |
| `play-off` | triangle, outlined and struck through | THEA1200 front end: badge of a game that can't start there, its disabled Play button |
| `pause` | two bars | Pause a job |
| `download` | arrow into a tray | Download and play; download jobs and toasts |
| `cloud` | cloud | Online: tile badge, marquee and source line, sources, Settings › Online, first-start card |
| `cloud-off` | cloud, struck through | Source offline: tile badge, empty state, "waiting – offline" |
| `error` | ! in a circle | Failed: jobs, toasts, dialogs (`error`) |
| `warning` | ! in a triangle | Missing or unsure: first-start card, toasts, "Not sure which game this is" (`accent`) |
| `info` | i in a circle | Information toasts, About |
| `help` | ? in a circle | Help; Games to identify; "Where do games go?" |
| `check-circle` | tick in a circle | Done: toasts, first-start card, finished jobs (`ok`) |
| `exclamation` | ! alone | Failed badge on a tile, on a disc in `error` |
| `activity` | pulse | Menu: Activity |
| `star`, `star-fill` | star | Favourite off / on (on: `accent`), Favourites, rating (draw 5 `star`, then 5 `star-fill` cut to the value) |
| `disk` | floppy disk | Chip "3 disks", Disks and settings; empty state "No games here yet" |
| `cd` | disc | Chip "CD", CD32 and CDTV |
| `hard-drive` | drive | Chip "WHDLoad", runs from hard drive |
| `usb` | USB stick | Sticks: sources, source line, toasts, Prepare stick, Save downloads to; empty state "No games found on …" |
| `device` | screen on a foot | This device; Settings › Screen and sound |
| `computer` | monitor on a desktop case | Amiga model: tree and chip |
| `chip` | chip | Kickstart ROMs (first-start card, ROM dialog); Emulator settings; Settings › Emulation |
| `folder` | folder | Folders tree, folders in the source line |
| `gamepad` | gamepad | Controls: button, section, tree, sheet tab; Settings › Controllers |
| `joystick`, `mouse`, `keyboard` | the device | Controls chips, sheet tabs, Controls tree |
| `settings` | cog | Menu: Settings; Settings › System |
| `book` | open book | Manual |
| `document` | page | Instructions, readme, review text, Show log |
| `image` | picture | Screenshots and images |
| `video` | screen with triangle | Videos |
| `qr` | QR corners | Link card: "Scan to open" |
| `layers` | stack | Version button and list |
| `sound` | speaker | Settings: UI sounds |
| `space`, `backspace` | key signs | On-screen keyboard: Space, Delete |
| `all` | 3×3 dots | All games; the "All …" tile |
| `clock` | clock | Recently played |
| `new` | four-point star | Recently added |
| `tag` | tag | Genres |
| `calendar` | calendar | Years |
| `building` | building | Publishers |
| `player`, `players` | one / two people | Players tree, players chip |
| `globe` | globe | Languages |
| `window` | window | Apps and demos |

Where icons go: every top-bar item except the tree tabs (text only; Browse by has its chevron), the Back button, every button of the Details action row, every row of the list View › Browse by, of the Menu and of the Settings sections (icon, then label), source rows, chips, toasts, empty states. The other rows of the View panel have no icon.

## 3. Hint-bar glyphs

Drawn 36 high like the icons, in the colour of the hint text.

| Glyph | Button |
|---|---|
| `pad-a`, `pad-b`, `pad-x`, `pad-y` | A, B, X, Y (THEGAMEPAD and Xbox-style pads) |
| `pad-l`, `pad-r` | L, R of THEGAMEPAD |
| `pad-home` | HOME of THEGAMEPAD (house) |
| `pad-menu` | MENU of THEGAMEPAD (three lines); on Xbox-style pads the Menu button (their Start, which acts as HOME) |
| `pad-view` | View button of Xbox-style pads (their Back, which acts as MENU) |
| `pad-lb`, `pad-rb`, `pad-lt`, `pad-rt` | Shoulder buttons and triggers of Xbox-style pads |
| `pad-dpad` | D-pad, any direction |
| `pad-dpad-up`, `-down`, `-left`, `-right`, `-h`, `-v` | One direction; left / right; up / down |
| `key-up`, `key-down`, `key-left`, `key-right` | Arrow keys |
| `key-cap` | The empty key (shape for the caps below) |
| `mouse-left`, `mouse-right` | Mouse buttons (Controls section and sheet) |

- **Key caps with a word** (Enter, Esc, Tab, F4, PgUp …) are drawn by the UI: 30 high, at least 30 wide, outline 3 thick inside, corner radius 6, label Inter SemiBold 20 centred, 8 between label and outline.
- Two glyphs of one hint: glyph boxes touch, key caps are 6 apart. The word starts 8 after the glyph.
- Chords (launch screen): `pad-home` `pad-menu`, `pad-home` `pad-r`, side by side.
- Not verified: what is printed on the HOME and MENU buttons of THEGAMEPAD. If it is words, the glyphs still read as home and menu.

## 4. App icon

A rocket lifting off in a dark room; its exhaust is a beam of light cut into raster bars. White, orange, blue and near-black are the Workbench 1.x colours. No mark, logo or product shape of Commodore, Amiga or Retro Games is used: no chequered ball, no tick mark.

| Size | Source | Notes |
|---|---|---|
| 16, 24, 32 | `app-icon-small.svg` | Larger rocket, three bars; the bars lie on the 16 px grid |
| 48, 64, 128, 256, 512, 1024 | `app-icon.svg` | The dark tile is part of the icon (corner radius 22 % of the width) |

- Linux: PNGs of all sizes in `hicolor`, plus `app-icon.svg` as `scalable`. Windows: one `.ico` with 16, 24, 32, 48, 64, 256. macOS: `.icns`; scale the tile to 80 % of the canvas (824 of 1024, the usual macOS icon grid; not verified here), transparent around it. Window icon: 64.
- Splash (`ux.md` 2.10): the icon 160 high, centred, the name below in display-l.
- **Workbench** (drawer `ARL:`, "Back to launcher"): `workbench-icon.txt`, 48×24 pixels in 2 bitplanes, one digit per pixel = colour number. Made for the usual 640×256 screen, where a pixel is twice as high as wide. Workbench 2 and 3: grey background, black outline, white rocket, blue fins and exhaust. Workbench 1.x: the same numbers give a black rocket with white outline and orange fins on blue. No second image; Workbench highlights it itself.

## 5. Generated cover

For a game without a cover image. One layout: a picture in the upper part (the first screenshot, or else a drawn motif), the title below it, then year and publisher. Grid 240×300 (the 240×300 thumbnail; ×⅔ and ×2 for the other sizes). The label and the credit line are small on purpose, like the small print of a poster; the marquee shows the same facts.

![Examples](cover-examples.svg)

**Colours.** `h` = FNV-1a (32 bit) of the lower-case title in UTF-8.

- Hue `H` = hue of the main genre + ((h >> 8) mod 5 − 2) × 6°, `k` = 1. Genre unknown: `H` = (h >> 20) mod 360, `k` = 0.8.
- Genre hues (ids of `assets/db/genres.json`): shooter 0 · action-adventure 18 · racing 36 · educational 54 · strategy 84 · sports 125 · adventure 158 · puzzle 178 · platform 198 · simulation 218 · other 238 · rpg 262 · arcade 286 · board 312 · fighting 338.
- top = hsl(H, 50 % × k, 34 %) · bottom = hsl(H − 24, 50 % × k, 13 %) · art = hsl(H + 28, 72 % × k, 60 %) · shade = hsl(H − 40, 60 % × k, 30 %).

**Layers, from the back.**

| # | Layer | Exact |
|---|---|---|
| 1 | Background | Gradient from top (y 0) to bottom (y 300) |
| 2 | Picture | Screenshot: scaled to cover 240×204 at the top, centred; up to 400 px wide without smoothing. No screenshot: motif number h mod 4, mirrored left to right if bit 16 of h is set. The picture is opaque down to y = F − 40 and fades evenly to nothing at F = the top of the title's capitals − 10, at most 204 |
| 3 | Top shade | Black, 40 % at y 0 to 0 % at y 60 |
| 4 | Label | Name of the main genre (for other kinds: Application, Demo, Disk magazine); none if unknown. Inter SemiBold 12, upper case, letter-spacing 1.2, `text` 80 %, left 18, baseline 32 |
| 5 | Title | Barlow Condensed SemiBold, upper case, `text`, left 18, width 204, broken at spaces. The first that fits of size / line: 52 / 47 in 2 lines · 44 / 40 in 2 · 36 / 33 in 3 · 30 / 28 in 3 · 26 / 25 in 4, then "…". Last baseline 250; 276 if there is no credit line. Top of the capitals = first baseline − 0.70 × size |
| 6 | Credit | Rule 24×2 in art at 18, 262. Below it `1991 · PUBLISHER`: Inter SemiBold 13, upper case, letter-spacing 0.8, `text` 80 %, baseline 284, cut with "…" at 204. Year or publisher alone is fine; with neither, no rule and no line |
| 7 | Edge | Line 1 wide inside the edge, white 10 %; corners as every cover |

**Motifs** (colour art unless noted):

| # | Motif | Shapes |
|---|---|---|
| 0 | Sun | Disc at 120, 104, radius 76, without the rows 112–116, 126–132, 142–150, 160–170 |
| 1 | Planet | Disc at 104, 100, radius 78 · disc at 84, 82, radius 78, shade 40 % · disc at 204, 140, radius 9, `text` 85 % · disc at 214, 90, radius 3.5, `text` 70 % |
| 2 | Rings | Centre 72, 150; rings of radius 44, 84, 124 (middle of the line), 12 thick, at 90, 60, 35 % |
| 3 | Bars | Centred on x 120: y 40, 60×12 · y 62, 108×14 · y 86, 160×16 · y 112, 216×18, at 100, 80, 60, 40 % |

- The badge (top right, x 186–231, y 9–53 on this grid) only ever covers the picture.
- Ambient colour for the glow: art; with a screenshot, computed from the thumbnail as usual.
- Needs only discs, rings, rectangles, a vertical gradient and text.

## 6. Shapes

| Element | Corner radius |
|---|---|
| Covers, category tiles, screenshot thumbnails, key caps, tick boxes | 6 |
| Buttons, focused rows, on-screen keys, query field, cards, toasts | 12 |
| Dialogs, index bubble | 24 |
| Chips, switch, toggles, top-bar items (tabs too), Back button, focused path parts, count disc, badges, progress bars | half the height |
| Panels, index bar, compact header | 0 (they touch the screen edge) |

- **Top bar:** items 64 high, pills; icon-only items (Search, Menu) are 64 wide, so focused they are a disc.
- **Tree tabs** (`ux.md` 2.2): pills 64 high, label only, 20 before and after it; the tabs touch. Browse by: label, 8, `chevron-down` 28, 20. Current tab: a bar under the label, 4 thick, as wide as the label, 8 above the pill's lower edge, square ends.
- **Location line** (`ux.md` 2.2): Back button a disc 44 in `surface-hi` with `arrow-left` 28; the focus pill of a path part 44 high, 12 beyond the text on both sides.
- **Buttons:** 64 high; 24 before the icon, 12 between icon and label, 28 after the label; icon-only 64×64.
- **Rows** (56 high): icon at 40 from the panel edge, label at 92; the focus fill is inset 16 from the panel edges.
- **Chips:** 44 high; 16 before the icon (28), 8 to the label, 20 after.
- **Tile badge:** disc 40, 8 inside the top-right corner; icon 28. Downloading: ring of radius 16 (middle of the line), 4 thick, track `line`, arc `accent`, `arrow-down` 20 in the middle.
- **Dividers:** 2 thick, `line`. No shadows anywhere; depth comes from the scrim and the surface colours.
- **Focus ring:** `text`, 4 thick. Tiles: 4 away from the scaled cover, so inner radius 10, outer 14. Switch and toggles: 8 away, a pill.
- **Glow:** behind the focused tile, in the cover's ambient colour, around a rectangle of the scaled cover with radius 6. Opacity at distance d outside the cover's edge: 0.5 × (1 − d / 48)², nothing beyond 48. As a 9-part texture the corner parts are 54 (6 + 48).

## 7. Changes to `ux.md`, and open points

- **No three-line icon on screen; the Menu keeps the three dots.** A pad's three-line button does not do the same on every pad: MENU of THEGAMEPAD opens the Menu, the three-line button of Xbox-style pads acts as HOME. With no three-line icon on screen, no pad has a button that seems to belong to the wrong item. The Browse-by button that `browse` was drawn for is gone: tree tabs took its place (`ux.md` 2.2), and HOME moves the focus to them.
- **Icon size 36 instead of 32**, outline icons instead of filled ones (`ux.md` 1.7), for whole pixels at 720p.
- **Generated cover:** section 5 replaces "title on a plate with a thin frame" and "screenshot in the upper 60 %" (`ux.md` 1.4).
- Not included: the drawing of the pad for the Controls sheet and Help.
