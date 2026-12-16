# Tech stack: language, runtime and UI technology

Research for the choice between Rust, Go and TypeScript, and the UI technology.
Checked on 2026-12-16. Facts carry their source; "not verified" marks what could not be checked here.
Hardware assumption until the THEA1200 research is in: ARM Linux (aarch64, maybe armv7), maybe an older glibc,
Mali GPU with GL ES, no X11/Wayland (KMSDRM or fbdev). Raspberry Pi 4/5 boot straight into the launcher on KMSDRM.

## 1. What decides the choice

| Requirement | Consequence |
|---|---|
| Smooth 2D animations at 1080p on a Pi 4 (cover grid, focus scaling, fades, slides, blur) | Compositing must run on the GPU (GL ES). Full-frame CPU rendering at 1080p/60 on a Pi 4 is not realistic. |
| No desktop on Pi / THEA1200 (KMSDRM, maybe fbdev) | The UI stack needs a KMSDRM backend. This rules out everything that only runs on X11/Wayland (GLFW, winit, Ebitengine, Gio, Electron without a compositor). |
| Hand the display to Amiberry and take it back | Only one DRM master at a time. The launcher must close its DRM device (and input/audio devices) before starting Amiberry, and reopen them afterwards. |
| Gamepads | SDL's gamepad database gives consistent button mapping, the same one Amiberry uses (it is SDL-based). |
| One self-contained folder per platform on a USB stick | Prebuilt binaries for linux-arm64, linux-x64, win-x64, mac-arm64 (+ maybe linux-armv7); no system packages beyond libc, GPU driver, libdrm/gbm. |
| Code design: classes, GoF patterns, observable objects and collections, logic strictly separated from UI | Language must make "every object is observable" cheap and idiomatic. The user's own pattern (Parula) is TypeScript classes + `Observable` base class + `@notifyChangedProperty` + `svelte-collections`. |

Proven pattern for the display hand-off: EmulationStation (RetroPie) calls `window->deinit()` (which ends in `SDL_DestroyWindow` + `SDL_Quit`),
runs the emulator command, then `window->init()` again.
Source: https://github.com/RetroPie/EmulationStation/blob/master/es-app/src/FileData.cpp (`launchGame`, lines ~279–313),
https://github.com/RetroPie/EmulationStation/blob/master/es-core/src/renderers/Renderer.cpp (`destroyWindow`).

## 2. TypeScript

### 2.1 Runtimes

| | Node.js 26 LTS | Node.js 24 LTS | Bun 1.4.5 | Deno 2.9.9 |
|---|---|---|---|---|
| Status (2026-12) | Active LTS until 2027-10-20, EOL 2029-04-30 | Maintenance, EOL 2028-04-30 | current | current |
| linux-x64 / linux-arm64 | yes / yes | yes / yes | yes / yes (+ musl) | yes / yes |
| linux-armv7 | no official build | no official build ("Downgraded as of Node.js 24", experimental) | no | no |
| win-x64 / mac-arm64 | yes / yes | yes / yes | yes / yes | yes / yes |
| Min. glibc (linux) | 2.28 (x64, arm64) | 2.28 | 2.17 reported (not verified for arm64) | not verified |
| Single executable | SEA (`node:sea`, Stability 1.1); native addons must be written to disk and `process.dlopen`ed | same | `bun build --compile`, can embed `.node` addons (per Bun docs, not re-checked) | `deno compile` (native addons: not verified) |
| N-API addons (koffi, canvas, SDL) | reference platform | reference platform | mostly compatible (not verified for koffi/@kmamal/sdl) | via npm compat (not verified) |
| Legacy decorators (`experimentalDecorators`) | needs a transpile step (type stripping does not do decorators); esbuild/tsc do | same | native from tsconfig | supported via config |

Sources: Node platform table https://github.com/nodejs/node/blob/v26.x/BUILDING.md (glibc ≥ 2.28 for x64/arm64; armv7 experimental),
release files https://nodejs.org/dist/index.json (v24.24.0 and v26.15.0 have no `linux-armv7l`; v22.24.0 still has it),
unofficial builds https://unofficial-builds.nodejs.org/download/release/index.json (only `linux-x64-glibc-217`, musl, riscv64, loong64 – no armv7),
schedule https://github.com/nodejs/Release/blob/main/schedule.json,
SEA https://nodejs.org/docs/latest-v24.x/api/single-executable-applications.html,
TS stripping https://nodejs.org/docs/latest-v24.x/api/typescript.html,
Bun assets https://github.com/oven-sh/bun/releases/tag/bun-v1.4.5, Bun glibc 2.17 https://kt3k.github.io/changelog/oven-sh/bun/2026-04-19 (changelog mirror),
Deno assets https://github.com/denoland/deno/releases/tag/v2.9.9.

Other runtime notes:
- `node:sqlite` is "Stability 1.2 – Release candidate" in Node 24 (https://nodejs.org/docs/latest-v24.x/api/sqlite.html). `better-sqlite3` 13.2.0 is the proven alternative.
- Node 26 has an experimental built-in `node:ffi` (added v26.1.0, Stability 1, https://nodejs.org/docs/latest-v26.x/api/ffi.html). Not ready to depend on; koffi is.
- Node 22 LTS still ships `linux-armv7l` (EOL 2027-04-30) – the only official route to armv7.
- Memory (estimate, not measured): Node baseline RSS ~40–60 MB; app with logic + DB ~80–150 MB plus texture memory. Startup of Node itself ~0.1 s on desktop; on Pi 4 from USB stick estimated < 1 s with a single bundled JS file and the compile cache (`module.enableCompileCache()`), not measured.

### 2.2 UI without a browser

| Option | What it is | Prebuilt platforms (checked) | KMSDRM | Fit |
|---|---|---|---|---|
| **koffi + SDL3** (own thin binding) | Call SDL3 C API directly from TS: window, `SDL_Renderer` (GPU: GL ES 2 on Pi, D3D/Metal on Win/Mac), textures, events, gamepads | koffi 3.5.0: linux-x64/arm64/**arm**/ia32/riscv64, win32-x64/arm64/ia32, darwin-x64/arm64, freebsd, … (npm `optionalDependencies`). SDL3: from kmamal/build-sdl (below) or own build | yes (SDL3) | **best**: full control over init/quit (display hand-off), can load the device's own `libSDL3.so` |
| `@kmamal/sdl` | High-level N-API SDL3 binding (windows, events, gamepads, audio) | `latest` 0.11.13 (SDL2 era) and `next` 1.0.0-12 (SDL3 3.4.18, 2026-12-09): linux-x64, linux-arm64, win32-x64/arm64, darwin-x64/arm64. No armv7. | **yes**: `libSDL3.so` in the arm64 prebuilt contains the KMSDRM driver (strings `KMSDRM_VideoInit`, GBM surface code); API docs list `kmsdrm` in `sdl.video.drivers` | Good for window + input, but drawing is only `window.render(buffer)` (CPU buffer upload), WebGL or WebGPU. 1.0 is still prerelease. |
| `@kmamal/gl` | headless-gl fork (ANGLE) that draws WebGL into `@kmamal/sdl` windows | 10.0.0-9: linux-x64/arm64, win32-x64, darwin-x64 (no darwin-arm64 asset in the latest release) | "should work on Linux (X11 and Wayland)" – **KMSDRM not claimed, not verified** | GPU path with shaders (blur), but ANGLE-on-GBM is the riskiest piece |
| `@napi-rs/canvas` 1.2.1 | Skia (CPU raster): decode PNG/JPEG/WebP, high-quality scaling, blur filter, TrueType text | linux-x64-gnu/musl, linux-arm64-gnu/musl, **linux-arm-gnueabihf**, darwin-x64/arm64, win32-x64/arm64, riscv64, android-arm64 | n/a (CPU) | Ideal as the **image/text rasterizer** that produces textures; too slow as the full-frame compositor at 1080p/60 on a Pi |
| raylib via koffi | raylib 6.2 C library: textures, shaders, TTF, gamepad, PNG/JPEG | raylib release assets: linux_amd64, linux_arm64, linux_i386, macos, win32/64, winarm64 – DRM build would be our own | raylib has a native DRM platform (also selectable at runtime in raylib-go) | Viable alternative to SDL3; gamepad mapping on DRM is rawer than SDL's |
| Slint via `slint-ui` (npm) | Declarative `.slint` UI + TS logic; renderer femtovg/Skia on GL ES | 1.19.1: linux-x64-gnu/musl, linux-arm64-gnu/musl, win32-x64/arm64, darwin-arm64. No armv7. | **yes**: default features of the Node binary include `backend-linuxkms-libinput` | See 2.3 |

Sources: https://github.com/kmamal/node-sdl/releases, https://github.com/kmamal/node-sdl/blob/master/docs/api-reference.md,
https://github.com/kmamal/build-sdl (release v3.4.18; CI builds on `ubuntu-22.04-arm`, installs `libdrm-dev libgbm-dev libegl1-mesa-dev libgles2-mesa-dev`),
https://github.com/kmamal/headless-gl, https://koffi.dev, https://github.com/Brooooooklyn/canvas,
https://github.com/raysan5/raylib/releases (6.2), https://github.com/slint-ui/slint/blob/master/api/node/Cargo.toml.

**glibc / libstdc++ needs of the arm64 prebuilts** (checked with `strings`/`readelf` on the downloaded packages):

| Binary | max GLIBC | max GLIBCXX | other NEEDED |
|---|---|---|---|
| `@kmamal/sdl` 1.0.0-12 `sdl.node` + `libSDL3.so` | 2.34 | 3.4.30 (GCC 12) | `libSDL3.so.0` via `$ORIGIN` |
| `@napi-rs/canvas-linux-arm64-gnu` 1.2.1 (30 MB, Skia static) | 2.17 | – (static) | only libc/libm/libdl/libpthread |
| `@koromix/koffi-linux-arm64` 3.5.0 (1.5 MB) | 2.25 | 3.4.22 | – |
| `@slint-ui/slint-ui-binary-linux-arm64-gnu` 1.19.1 (35 MB) | 2.35 | 3.4.29 | `libfontconfig`, `libfreetype` |
| Node 24/26 linux-arm64 | 2.28 (BUILDING.md) | not verified | – |

So on an old-glibc device the floor is Node (2.28); koffi + canvas are below it; SDL3 we can build ourselves against an old sysroot.
`@kmamal/sdl` (2.34) and Slint (2.35) would need rebuilding from source on a device older than Debian 12 / Ubuntu 22.04.

### 2.3 Slint from TypeScript (`slint-ui`)

- Pros: real GPU UI toolkit with KMSDRM (`linuxkms` backend renders with GL ES via DRM/GBM, input via libinput; https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backend_linuxkms/),
  built-in property animations, states and transitions, image decoding, TrueType text. UI lives in `.slint` markup, logic in TS – separation is enforced by construction.
  Models (`ArrayModel` / own `Model` subclass) are observable, an adapter from `svelte-collections` is small.
- Cons: Node API is marked **"Beta"** (https://github.com/slint-ui/slint/blob/master/api/node/README.md).
  License: triple GPLv3 / Royalty-free / Commercial – the Royalty-free license **excludes embedded systems**; a Pi/THEA1200 appliance is embedded → GPLv3 (fine only if the launcher is GPL-compatible open source) or commercial (https://github.com/slint-ui/slint/blob/master/LICENSE.md).
  No gamepad API found (not verified) – gamepads would need a second input path. No documented way to release DRM master while the process keeps running (not verified) → hand-off may need a process restart.
  arm64 prebuilt needs glibc 2.35, fontconfig, freetype. No blur effect found (not verified).

### 2.4 UI with a browser engine

| Option | Finding |
|---|---|
| Electron 45.7.0 | Assets: linux-x64, linux-arm64, win32-x64/arm64, darwin-x64/arm64; **no linux-armv7l any more** (https://github.com/electron/electron/releases/tag/v45.7.0). Needs X11 or Wayland on Linux; Chromium's DRM/GBM Ozone platform is only documented for ChromeOS and `content_shell` (https://chromium.googlesource.com/chromium/src/+/main/docs/ozone_overview.md). Also needs GTK3, NSS etc. from the system. |
| Chromium/Electron kiosk under `cage` (Wayland kiosk compositor, https://github.com/cage-kiosk/cage) | Works on Pi 4/5 with the Mesa V3D driver (common kiosk setup). Display hand-off: Amiberry would have to run as a Wayland client inside cage (extra compositor frame of latency) or cage+browser must exit and restart after every game (several seconds on a Pi, estimate). On a Mali device with only fbdev/vendor EGL, cage likely cannot run (not verified). |
| System webview (WebKitGTK/WPE, webview bindings) | WebKitGTK needs a desktop; WPE WebKit with the DRM backend (`cog`) is a kiosk option but must be built per device; no prebuilt self-contained packaging. Not pursued further. |
| Footprint | Chromium-based: ~250–400 MB RAM, 150–250 MB on disk per platform, multi-second cold start on a Pi (estimates, not measured). |

Big plus of this route: the UI could be written in Svelte exactly like Parula, with CSS transitions, `backdrop-filter: blur()` and the GPU compositor for free.
Big minus: the target devices without a desktop are exactly where it is weakest.

## 3. Rust

| Library | Version (crates.io) | KMSDRM | Notes |
|---|---|---|---|
| `sdl2` / `sdl3` | 0.39.0 / 0.23.0 | yes (SDL) | Mature (`sdl2`) / active (`sdl3`). `bundled` + `static-link` features build SDL from source. Same capabilities as the TS SDL3 route. |
| `slint` | 1.19.1 | yes (`backend-linuxkms`) | Best-in-class for this target in Rust; same license and gamepad caveats as 2.3. |
| `egui` (+ eframe) | 0.38.1 | no (eframe uses winit; winit has no KMS backend) | Immediate mode; could run on SDL+glow, but cinematic animations are not its strength. |
| `iced` | 0.14.0 (2025-12) | no (winit/wgpu) | Elm architecture, little fit with observable OOP. |
| `macroquad` / miniquad | 0.4.16 | no KMS backend documented (not verified) | Simple game-style 2D. |
| `raylib` (raylib-rs) | 6.0.0 | raylib has DRM; feature flag in raylib-rs not verified | |
| `skia-safe` / `femtovg` | 0.159.0 / 0.29.1 | GL backends; window/KMS glue is DIY (femtovg is what Slint uses) | |

Other libraries: `rusqlite` (bundled SQLite), `reqwest`/`ureq`, `zip`, `sevenz-rust2` 0.28, `delharc` 0.8 (LHA/LZH), `cdfs` 0.2.3 (ISO 9660, last update 2023), `notify` (fs watching). DMS: no crate found.
Source: crates.io API, checked 2026-12-16.

OOP with observers in Rust:
- No classes and no inheritance; behaviour via traits; shared mutable objects need `Rc<RefCell<T>>` (or `Arc<Mutex<T>>`), observers must hold `Weak` references to avoid cycles; re-entrant notifications (an observer changing the observed object) hit `RefCell` borrow panics at runtime.
- "Every object observable, observable collections with filter/sort/map views" has no standard crate; options are signal crates (e.g. `futures-signals`, Slint's own `Property`/`Model`) or hand-written. Decorator-style `@notifyChangedProperty` would be macros.
- Result: doable, but the code would not look like Parula and fights the borrow checker exactly where the user wants patterns (observer, composite, mediator).

Builds: Slint or Skia-based apps compile in minutes from scratch and use a lot of RAM (estimate: 3–8 min, 2–4 GB, not measured); incremental builds tens of seconds incl. linking.
Cross-compiling to aarch64/armv7 with a pinned glibc is easy with `cargo-zigbuild` (e.g. target `aarch64-unknown-linux-gnu.2.28`); C deps (SDL, Skia) make it harder. Output: one small static-ish binary (~10–30 MB), RAM ~20–60 MB, startup ~instant – Rust's strengths.

## 4. Go

| Library | KMSDRM | Notes |
|---|---|---|
| Ebitengine v2.10 | **no** – Linux backend needs a running X server (loads libX11 + libGL) (https://ebitengine.org/en/documents/install.html?os=linux) | Otherwise excellent 2D engine, but out for Pi-without-desktop. |
| raylib-go (gen2brain) | **yes**: build tag `drm` (PLATFORM_DRM, incl. Raspberry Pi); on Linux the default platform picks Wayland/X11/DRM at runtime; `purego` mode without cgo with embedded raylib (https://github.com/gen2brain/raylib-go) | Most practical Go option; purego avoids cgo cross-compiling. |
| go-sdl2 (veandco) | yes (SDL2) | cgo; last push 2025-02-20. SDL3: `Zyko0/go-sdl3` (purego, active 2026-12), `jupiterrider/purego-sdl3`. |
| Gio | **no** – Linux needs Wayland or X11 (https://gioui.org/doc/install/linux) | Immediate-mode, own style. |

Other libraries: `modernc.org/sqlite` (pure Go, no cgo), `archive/zip` (stdlib), `bodgit/sevenzip`, `kdomanski/iso9660` (last push 2024-01), `fsnotify`; LHA and DMS: no maintained library found (not verified exhaustively).
cgo cross-compiling: `CC="zig cc -target aarch64-linux-gnu.2.28"` works for C deps; purego-based bindings avoid cgo entirely.
OOP in Go: no classes, no inheritance (struct embedding), no decorators, no operator overloading; generics exist (Go 1.18+) so `ObservableList[T]` is possible, but "every object observable" means hand-written setters with notify calls on every property. Go is fast to build and simple to ship, but the code would look nothing like Parula.

## 5. Shared concerns

### 5.1 Reusing Parula's observable layer

- `svelte-collections` 1.2.14 (MIT, by the user): **zero runtime dependencies** (only `jest` as devDependency), pure ES modules (`"type": "module"`), no `window`/`document` use except an optional `DOMColl` wrapper that is never needed.
  Provides `ArrayColl`, `MapColl`, `SetColl`, operators `filter`, `sort`, `map`, `merge`, `concat`, `subtract`, `inCommon`, `unique`, and `CollectionObserver` with `added(items, coll)` / `removed(items, coll)`.
  The "Svelte" part is only the `subscribe(fn)` store contract, which any non-Svelte UI can call too. **Usable unchanged in Node/Bun/Deno.** (inspected the npm tarball)
- Parula's `Observable` base class with `@notifyChangedProperty`, `@notifyChangedAccessor`, `@notifyChangedObservable` lives in Parula's `lib/util/Observable.ts` (not an npm package). No imports; uses **legacy TS decorators** (`experimentalDecorators: true` in Parula's tsconfig). Copy it into this project (same author) or publish it as a small package.
  Needs a transpile step (esbuild or tsc) because Node's type stripping does not handle decorators.
- Note: `CollectionObserver.added()` reports items, not indices, so a grid view re-derives positions from the sorted view.

### 5.2 Archives and other services per language

| Need | TypeScript | Rust | Go |
|---|---|---|---|
| ZIP | `fflate` 0.8.4 / `yauzl` 3.4.0 / `@zip.js/zip.js` 2.27.0 (pure JS) | `zip` | stdlib |
| 7z, ISO, LHA | `7z-wasm` 1.2.0 (7-Zip compiled to WASM; 7-Zip unpacks 7z, ZIP, ISO, LZH/LHA among others, https://www.7-zip.org/) – one portable dependency; license 7-Zip (LGPL + unRAR restriction) | `sevenz-rust2`, `cdfs`, `delharc` | `bodgit/sevenzip`, `kdomanski/iso9660`, LHA: none found |
| DMS | none in any language → port xDMS (public domain C) or let Amiberry open DMS directly (UAE-family emulators read DMS; for Amiberry not verified here). For listing we never need to decode a DMS. | same | same |
| SQLite | `better-sqlite3` 13.2.0 or `node:sqlite` (RC) | `rusqlite` | `modernc.org/sqlite` |
| HTTP | built-in `fetch` | `reqwest` | stdlib |
| FS watching | `fs.watch` (recursive also on Linux in current Node) / `chokidar` 6.0.1 | `notify` | `fsnotify` |
| Image decode/scale/blur | `@napi-rs/canvas` (Skia) or `sharp` 0.35.6 (libvips) | `image`, `fast_image_resize` | `image/*` stdlib + `x/image/draw` |

USB sticks are often FAT32/exFAT: inotify works there, but recursive watching of large trees is costly – watch only mount points and top-level game folders (applies to all languages).

### 5.3 Display hand-off (all SDL-based options)

1. Stop the render loop; destroy textures, renderer, window.
2. `SDL_QuitSubSystem(SDL_INIT_VIDEO | SDL_INIT_GAMEPAD | SDL_INIT_AUDIO)` (or `SDL_Quit`) → closes the DRM fd, evdev devices and the ALSA device.
3. Spawn Amiberry as a child process, wait for exit.
4. `SDL_InitSubSystem(...)`, recreate window and renderer; the texture cache re-uploads visible textures (keep decoded covers in RAM or re-decode). Logic state is untouched because the process lives on.
5. Verify in the spike with `ls -l /proc/<pid>/fd` that no `/dev/dri/card*` stays open.

Fallback: a tiny supervisor (shell script or the same binary in "supervisor" mode) – the launcher writes "start game X" + UI state to a file and exits; the supervisor runs Amiberry and restarts the launcher. Requires fast launcher startup (< 1–2 s).

## 6. Comparison

Scores 1 (poor) – 5 (excellent).

| Criterion | TS + Node + SDL3 (koffi) | TS + Slint | TS + Electron/cage | Rust + SDL3 or Slint | Go + raylib-go |
|---|---|---|---|---|---|
| Fit to user's code design (classes, GoF, observers, Parula style) | 5 | 4 | 5 | 2 | 2 |
| Reuse `svelte-collections` + `Observable` | 5 | 5 | 5 | 1 | 1 |
| KMSDRM on Pi without desktop | 5 | 5 | 2 | 5 | 4 |
| Display hand-off to Amiberry | 5 | 2 (unknown) | 2 | 5 | 3 (not verified) |
| Gamepads | 5 | 2 | 4 | 5 | 3 |
| Animation / effects effort | 3 (own scene graph + tweens) | 4 | 5 | 3–4 | 3 |
| Prebuilt coverage incl. armv7 | 4 (armv7 needs Node 22 or own Node build) | 3 (no armv7) | 2 (no armv7, needs GTK etc.) | 5 (cross-compile anything) | 5 |
| Old glibc tolerance | 3 (Node 2.28; or bundle glibc) | 2 (2.35) | 2 | 5 | 5 |
| Footprint RAM / disk / startup | 3 / 3 / 4 | 3 / 3 / 4 | 1 / 1 / 2 | 5 / 5 / 5 | 5 / 5 / 5 |
| Build cost on this shared machine | 5 (no native build; esbuild < 1 s) | 5 | 4 | 2 | 4 |

## 7. Recommendation

### Ranked

1. **TypeScript on Node.js 26 LTS, with a GPU 2D renderer on SDL3 through koffi** – recommended.
2. TypeScript on Node.js 26 LTS with Slint (`slint-ui`) – if writing our own scene graph turns out too costly; only after the spike confirms DRM release and the license (GPLv3) is acceptable.
3. Rust + SDL3 (or Slint) – if TypeScript fails on the device (glibc/armv7/performance). Best runtime properties, worst fit to the requested code style.
4. Go + raylib-go (`drm` tag, purego) – same trade-off as Rust, weaker OOP.
5. Electron or Chromium under cage – only for desktop-only builds; not for Pi/THEA1200 without a desktop.

### The recommended stack in detail

| Part | Choice |
|---|---|
| Language | TypeScript (strict), classes + legacy decorators like Parula |
| Runtime | Node.js 26 LTS (`linux-arm64`, `linux-x64`, `win-x64`, `darwin-arm64`). armv7 only if THEA1200 needs it: Node 22 LTS (official armv7l until 2027-04-30) or a self-built Node 26. |
| Build | `esbuild` bundles all TS into one ESM file (decorators via `experimentalDecorators`); `tsc --noEmit` for type checks. No native compilation in day-to-day work. |
| Observables | `svelte-collections` (as is) + Parula's `Observable` / `@notifyChangedProperty` (copied into `src/util/`) |
| Display/input/audio | SDL3 via `koffi` (own thin binding, ~100 functions: init/quit, window, `SDL_Renderer`, textures, events, gamepads). SDL picks KMSDRM on Pi, X11/Wayland/Win/Mac on desktops. Ship `libSDL3` per platform (prebuilt from `kmamal/build-sdl` to start; own build against an older sysroot if glibc requires it). On a device with its own SDL3, the binding can load the system library instead. |
| Rendering | Own retained-mode scene graph in the UI layer (Composite pattern: `Scene`, `Node`, `ImageNode`, `TextNode`, `CoverGrid`, `Tween`/`Timeline`), drawn with `SDL_RenderTexture` (scaling, alpha, rotation on the GPU). Redraw only while something animates. |
| Images and text | `@napi-rs/canvas` (Skia) in `worker_threads`: decode PNG/JPEG, scale to cover size, pre-compute blurred backgrounds (blur once per focus change, then cross-fade – no live blur shader needed), rasterize TrueType text into textures. |
| Storage, net, archives | `better-sqlite3` (switch to `node:sqlite` when stable), built-in `fetch`, `fflate`/`yauzl` for ZIP, `7z-wasm` for 7z/ISO/LHA, own DMS header reader (no decode needed for listing), `fs.watch`/`chokidar`. |
| UI separation | `logic/` imports nothing from `ui/`; `ui/` observes logic objects and collections. A `Display` interface in the UI layer (Bridge) keeps SDL replaceable, e.g. by a later web UI that reuses the same logic. |

### Packaging per platform

| Platform | Package |
|---|---|
| Pi 4/5, THEA1200, ARM64 SBCs | Folder `linux-arm64/`: `node` binary, `app.mjs`, `node_modules` with only the native prebuilts (koffi, canvas, better-sqlite3), `libSDL3.so`, start script `arl.sh` (sets `SDL_VIDEO_DRIVER=kmsdrm` when no `DISPLAY`/`WAYLAND_DISPLAY`). Boot: systemd unit or autostart entry on the stick calls `arl.sh`. Estimated size ~150–200 MB unpacked. |
| Linux x64 | Same layout, `linux-x64/`. |
| Windows x64 | Folder `win-x64/` with `node.exe`, `ARL.cmd`; optional Node SEA `.exe` later (addons extracted to a cache dir on first start). |
| macOS arm64 | `.app` bundle containing the same folder; needs code signing/notarization for a smooth start (or right-click → Open). |
| USB stick | All platform folders side by side; game data, database and metadata shared next to them. |

### First step: a 1-day spike before the design work locks in

On a Pi 4 (and later THEA1200), with SDL3 via koffi: open a KMSDRM window at 1080p, animate a grid of ~60 cover textures with focus scaling and cross-fades, measure frame time; run Amiberry in between and verify the display, gamepad and audio come back; check RSS and startup time from a USB stick.

### Main risks and fallbacks

| Risk | Fallback |
|---|---|
| THEA1200 has glibc < 2.28 (Node will not start) | Ship our own glibc + loader in the folder and start `node` through `lib/ld-linux-aarch64.so.1 --library-path lib` (system GPU libs stay loadable; not verified on the device). If that fails: Rust (rank 3) with `cargo-zigbuild` targeting the device glibc. |
| THEA1200 is armv7 | Node 22 LTS armv7l now, self-built Node 26 later; koffi and `@napi-rs/canvas` have armv7 prebuilts; build SDL3 ourselves. |
| THEA1200 has no KMS, only Mali fbdev | Load the device's own SDL (whatever Amiberry uses there) through koffi; if that is SDL2, keep the binding's surface small so an SDL2 variant is cheap (the API overlap for renderer/textures/events is large). |
| `SDL_Renderer` too limited (e.g. a live blur or fancy transitions) | Pre-render effects with Skia in workers (as planned); for real shaders use SDL3's GPU API or switch the scene graph backend to raw GL ES through the same koffi route. |
| Display does not come back cleanly after Amiberry | Supervisor/restart model (5.3); keeps logic state in SQLite + a small state file. |
| JS main thread too slow on Pi for 60 fps | Keep per-frame work tiny (retained scene graph, dirty flag); move decoding, scanning, SQLite and network to workers; profile in the spike. Last resort: rank 2 (Slint, rendering in native code) or rank 3 (Rust). |
| koffi or `@kmamal/build-sdl` stops being maintained | Both are small and replaceable: Node 26's `node:ffi` (once stable) or Bun's FFI; SDL3 builds with plain CMake. |
