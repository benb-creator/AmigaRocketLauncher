# Rust option: building the launcher in Rust

Evaluates Rust on its own merits and compares it with the TypeScript plan in `tech-stack.md`.
Takes the platform facts from `platforms.md` and the archive crates from `formats-and-storage.md` into account.
Checked on 2026-12-16. Crate versions, release dates and licences come from the crates.io API (`https://crates.io/crates/<name>`) unless another source is named.
There is no Rust toolchain on this machine: the code sketches below were **not compiled** and all build figures are **estimates, not measured**.

## 1. What changed since `tech-stack.md`

| Fact (from `platforms.md`) | Effect on the language choice |
|---|---|
| THEA1200 (must-run target) is very likely an Allwinner H6 like THEA500 Mini; its userland, kernel, libc and display stack are not verified; a native-code path (Amiberry `native_code` + `host-run`) is not verified yet | The launcher can only ever run there if it is a small native binary that fits whatever the device has |
| THEA500 Mini (nice-to-have target): **32-bit armhf userland, Linux 3.10, old glibc, SDL 2.0.9 on Mali fbdev (no DRM), 512 MB RAM** | Node 24/26: no armv7 builds, needs kernel 4.18+ and glibc 2.28 → **cannot run**. Node 22 still has armv7l (EOL 2027-04-30), with the same kernel/glibc floor per Node's BUILDING.md (not re-checked for v22). Rust's `armv7-unknown-linux-gnueabihf` needs only kernel 3.2+ and glibc 2.17 |
| Amiberry 8.x is 64-bit only; RGL's devices run their own Amiberry fork | On THEA-class devices the launcher starts the device's emulator binary, so it must not depend on Amiberry 8 features there |
| `platforms.md` recommendation 2: "run on a small armhf/aarch64 Linux with SDL2 + GLES and little RAM" | Favours a native language with an SDL backend that can use the device's own SDL2 |

Rust minimums (https://doc.rust-lang.org/nightly/rustc/platform-support.html):

| Target | Tier | Floor |
|---|---|---|
| `aarch64-unknown-linux-gnu` | 2 (host tools) | kernel 4.1+, glibc 2.17+ |
| `armv7-unknown-linux-gnueabihf` | 2 (host tools) | kernel 3.2+, glibc 2.17 |
| `aarch64-/armv7-unknown-linux-musl(eabihf)` | 2 | musl 1.2.5, fully static possible |
| `x86_64-unknown-linux-gnu` | 1 | kernel 3.2+, glibc 2.17+ |
| `x86_64-pc-windows-msvc` / `-gnu` | 1 | Windows 10+ |
| `aarch64-apple-darwin` | 1 | macOS 11+ |

## 2. Code design in Rust

### 2.1 The user's rules, translated

| Rule (TS/Parula form) | Idiomatic Rust form |
|---|---|
| Classes express semantic concepts | `struct` + `impl` per concept (`Game`, `DiskSet`, `UsbStick`, `Library`); newtypes for semantic values (`GameId`, `Year`, `KickstartVersion`); `enum` for closed sets (`Chipset`, `ArchiveKind`, `DownloadState`); `trait` for open sets (`GameSource`, `MetadataProvider`, `ArchiveReader`) |
| Inheritance | Composition plus traits with default methods; a shared part as an embedded struct (`SourceBase`). Closed hierarchies as `enum` |
| No globals | Natural in Rust: `static mut` is unsafe, so services live in an `App` struct and are passed in constructors (dependency injection). Only `OnceLock` constants (e.g. the ROM checksum table) stay global |
| Every object observable (`Observable` + `@notifyChangedProperty`) | A `Notifier<Event>` field per object; per-field `Cell`/`RefCell`; setters that notify after releasing the borrow. A small `macro_rules!` generates getter/setter pairs (the counterpart of the decorator) |
| Observable collections with filter/sort views (`svelte-collections`) | Own `ObservableVec`/`ObservableMap` emitting index diffs, plus view types (`SortedFilter`, `Mapped`, `Merged`) that are themselves observable |
| UI strictly separated from logic | **Enforced by the compiler**: the logic crate does not depend on any UI crate, so it cannot name a UI type. Stronger than an import convention in TS |
| Several UIs possible | UI crates depend on the logic crate; a remote UI (web, phone) gets a thin adapter that serialises the same diffs/commands with `serde` |

### 2.2 GoF patterns

| Pattern | Fit | Rust shape |
|---|---|---|
| Strategy | good | `Box<dyn SortOrder>` or a closure field (sort orders, filters, scrapers) |
| Factory / Abstract Factory | good | `ArchiveRegistry::reader_for(path) -> Option<Box<dyn ArchiveReader>>`, one factory per format |
| Adapter | good | One struct per online site implementing `GameSource` over a shared `HttpClient` |
| Decorator | very good | Generic wrappers implementing the same trait: `RateLimited<H: HttpClient>`, `Cached<S: MetadataProvider>` |
| Template Method | good | Trait default methods calling required methods |
| Command | good, different shape | `enum Action { Launch(GameId), Download(GameId), SetFilter(..) }` sent from UI to logic; serialisable, so a remote UI is cheap |
| State | good, different shape | `enum` + `match` (UI screens, download/launch state machines); exhaustiveness checked by the compiler |
| Composite | needs care | Category tree as `enum`/`Vec<Node>`; the scene graph as an **arena** (`slotmap` 1.1.1, Zlib) with ids instead of parent pointers, because `Rc` parent/child links create cycles |
| Observer | needs care | `Rc` + `Weak` listeners + RAII subscriptions (2.3); the most borrow-checker-sensitive part |
| Mediator | ok | The `App`/controller that owns services and routes `Action`s |
| Singleton | avoid | Not idiomatic and against the user's "no globals" rule anyway |
| Visitor | rarely needed | `match` on enums replaces it |

### 2.3 Observable objects and collections: options

| Option | Version, licence | What it gives | Verdict |
|---|---|---|---|
| `futures-signals` | 0.3.34, MIT, **last release 2024-07-26** | `Mutable<T>`, `MutableVec<T>` with `VecDiff` (InsertAt, RemoveAt, UpdateAt, Move, Replace, Clear…) and `filter`/`sort_by`/`map` views, `MutableBTreeMap` with map diffs; thread-safe, pull-based (signals are futures, polled by an executor) | Closest to `svelte-collections` feature-wise; single maintainer, quiet for 2.5 years; every observer is an async stream that the UI loop must poll |
| `reactive_graph` (Leptos) | 0.2.16, MIT, active | Fine-grained signals, memos, effects; effects are scheduled through an async executor | Good for scalar properties; collections are plain `Signal<Vec<T>>` without diffs, so the grid would have to diff itself |
| Slint `VecModel` + `FilterModel`/`SortModel`/`MapModel`, `ModelNotify` | slint 1.19.1, GPLv3 / royalty-free (not embedded) / commercial | Row-level diffs (`row_added`, `row_removed`, `row_changed`, `reset`) | Only useful as the UI-side adapter if the UI is Slint; putting it in the logic crate would tie logic to the UI toolkit and its licence |
| `rxrust` | 0.15.0, last stable release 2021 | Rx operators | No |
| Channel / event-bus (`crossbeam-channel` 0.5.17, `flume` 0.12) | MIT/Apache | Logic thread owns all state, publishes `ModelEvent`s, UI keeps a mirror and sends `Action`s | Most robust under threads, most boilerplate (mirror state); good for a future out-of-process UI |
| **Own small crate `arl-observable`** | — | `Notifier<E>`, field macro, `ObservableVec`/`ObservableMap`, views `SortedFilter`/`Mapped`/`Merged`, mirroring `svelte-collections` names | **Recommended.** Estimated 600–1,000 lines with tests, zero dependencies, behaviour fully under our control (re-entrancy, deferral, thread rules) |

Architecture that fits the rules best (mirrors the JS event loop of Parula):

- The **model lives on the main thread** (`Rc`, `Cell`, `RefCell`): `Library`, `Game`, collections, views. UI observers are called synchronously there.
- **Heavy work runs on worker threads** (scanning sticks, archives, HTTP, image decoding, SQLite writes). Workers never touch model objects; they send plain data (`ScanResult`, `DownloadProgress`, `DecodedCover`) through a channel. The main loop drains the channel once per frame and applies the results to the model, which fires the observers.
- **No async runtime in the model.** Observers and `.await` mix badly (`Rc` is `!Send`, borrows cannot be held across `.await`).

### 2.4 Sketch: observable `Game`

```rust
pub struct Subscription(Box<dyn Any>);                       // dropping it unsubscribes

pub struct Notifier<E> { listeners: RefCell<Vec<Weak<dyn Fn(&E)>>> }
impl<E: 'static> Notifier<E> {
    pub fn subscribe(&self, f: impl Fn(&E) + 'static) -> Subscription {
        let f: Rc<dyn Fn(&E)> = Rc::new(f);
        self.listeners.borrow_mut().push(Rc::downgrade(&f));
        Subscription(Box::new(f))
    }
    pub fn emit(&self, event: &E) {
        // Collect live listeners and release the borrow before calling them,
        // so a listener may subscribe, read the object or trigger another emit.
        let live: Vec<_> = self.listeners.borrow().iter().filter_map(Weak::upgrade).collect();
        for f in live { f(event) }
        self.listeners.borrow_mut().retain(|w| w.strong_count() > 0);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GameField { Title, Year, Cover, LocalFiles }

pub struct Game {
    id: GameId,
    title: RefCell<String>,
    year: Cell<Option<Year>>,
    pub changed: Notifier<GameField>,
}
impl Game {
    pub fn title(&self) -> String { self.title.borrow().clone() }
    pub fn set_title(&self, value: String) {
        if *self.title.borrow() == value { return }
        self.title.replace(value);                    // borrow ends here ...
        self.changed.emit(&GameField::Title);         // ... before observers run
    }
    pub fn year(&self) -> Option<Year> { self.year.get() }
    pub fn set_year(&self, v: Option<Year>) {
        if self.year.replace(v) != v { self.changed.emit(&GameField::Year) }
    }
}
// Generated by a macro in practice: observable_fields!(Game { title: String => Title, year: Option<Year> => Year });
```

### 2.5 Sketch: filtered and sorted collection the UI watches

```rust
pub enum VecDiff<T> { Inserted { at: usize, item: T }, Removed { at: usize, item: T }, Reset }

pub struct ObservableVec<T> { items: RefCell<Vec<T>>, pub changed: Notifier<VecDiff<T>> }
// insert/remove: mutate inside a short borrow, then emit (as in Game::set_title)

/// Live view: the items of `source` that pass `keep`, ordered by `order`.
pub struct SortedFilter<T> {
    pub items: ObservableVec<T>,                      // what the UI observes
    keep: Box<dyn Fn(&T) -> bool>,                    // Strategy
    order: Box<dyn Fn(&T, &T) -> Ordering>,           // Strategy
    source_sub: Cell<Option<Subscription>>,
}
impl<T: Clone + PartialEq + 'static> SortedFilter<T> {
    pub fn new(source: &ObservableVec<T>, keep: Box<dyn Fn(&T) -> bool>,
               order: Box<dyn Fn(&T, &T) -> Ordering>) -> Rc<Self> {
        let view = Rc::new(Self { items: ObservableVec::new(), keep, order, source_sub: Cell::new(None) });
        for item in source.to_vec() { view.add(item) }
        let weak = Rc::downgrade(&view);               // the view must not keep itself alive
        view.source_sub.set(Some(source.changed.subscribe(move |diff| {
            let Some(view) = weak.upgrade() else { return };
            match diff {
                VecDiff::Inserted { item, .. } => view.add(item.clone()),
                VecDiff::Removed { item, .. } => view.items.remove_first(|x| x == item),
                VecDiff::Reset => view.rebuild_from_source(),   // keeps a Weak to the source; not shown
            }
        })));
        view
    }
    fn add(&self, item: T) {
        if !(self.keep)(&item) { return }
        let at = self.items.items.borrow().partition_point(|x| (self.order)(x, &item) != Ordering::Greater);
        self.items.insert(at, item);
    }
}
// UI side: view.items.changed.subscribe(move |d| match d {
//     VecDiff::Inserted { at, item } => grid.insert_tile(*at, item.clone()),   // animates in
//     VecDiff::Removed { at, .. } => grid.remove_tile(*at), VecDiff::Reset => grid.reload() });
```

Not shown: when a game's title or year changes, the view must re-check `keep` and move the item. The view keeps one `Subscription` per item (`HashMap<GameId, Subscription>`) on `Game::changed` and turns a field change into Removed + Inserted (or a `Moved` diff the grid can animate).

### 2.6 Sketch: game-source trait with two implementations

```rust
/// One place games come from. `list`/`fetch` run on worker threads, so sources are Send + Sync
/// and work on plain data (GameListing), never on model objects.
pub trait GameSource: Send + Sync {
    fn id(&self) -> SourceId;
    fn display_name(&self) -> String;
    fn list(&self, progress: &dyn Fn(ListProgress)) -> Result<Vec<GameListing>, SourceError>;
    fn fetch(&self, listing: &GameListing, into: &Path) -> Result<LocalFiles, SourceError>;
}

pub struct UsbStickSource { root: PathBuf, label: String, archives: Arc<ArchiveRegistry> }
impl GameSource for UsbStickSource {
    fn id(&self) -> SourceId { SourceId::Usb(self.label.clone()) }
    fn display_name(&self) -> String { format!("USB {}", self.label) }
    fn list(&self, progress: &dyn Fn(ListProgress)) -> Result<Vec<GameListing>, SourceError> {
        let mut found = Vec::new();
        for path in walk_files(&self.root)? {
            progress(ListProgress::Visited(path.clone()));
            if let Some(reader) = self.archives.reader_for(&path) {          // Factory
                found.extend(reader.games_in(&path)?);
            }
        }
        Ok(found)
    }
    fn fetch(&self, l: &GameListing, _into: &Path) -> Result<LocalFiles, SourceError> {
        Ok(LocalFiles::in_place(&l.files))                                    // already local
    }
}

pub struct ArchiveOrgSource { http: Arc<dyn HttpClient>, collection: String } // Adapter
impl GameSource for ArchiveOrgSource {
    fn id(&self) -> SourceId { SourceId::ArchiveOrg(self.collection.clone()) }
    fn display_name(&self) -> String { "archive.org".into() }
    fn list(&self, _p: &dyn Fn(ListProgress)) -> Result<Vec<GameListing>, SourceError> {
        let json = self.http.get_json(&search_url(&self.collection))?;     // http = RateLimited<Ureq>
        parse_search_results(&json)
    }
    fn fetch(&self, l: &GameListing, into: &Path) -> Result<LocalFiles, SourceError> {
        self.http.download_all(&l.download_urls, into).map(LocalFiles::downloaded)
    }
}
```

### 2.7 Pitfalls and the established ways around them

| Pitfall | What happens | Way around |
|---|---|---|
| Ownership cycles | Subject holds observer, observer holds subject → `Rc` leak | Listener lists hold `Weak`; observers capture `Weak` to themselves; `Subscription` guards unsubscribe on drop (RAII) |
| `RefCell` re-entrancy | A listener mutates or reads an object that is still mutably borrowed → `BorrowMutError` **panic at runtime** | Never emit while holding a borrow (sketch 2.4); one cell per field instead of one `RefCell<Game>`; if needed, a deferred queue: emits are queued and flushed after the outer change (like Svelte's tick) |
| Threads | `Rc`/`RefCell` are `!Send`; the compiler refuses to move model objects to workers | Model on the main thread; workers exchange plain data over channels (2.3). This is the compiler enforcing what JS does by convention |
| Async + observers | Borrows across `.await`, `!Send` futures, executor needed for effects | No async in the model; blocking I/O on worker threads (`ureq`), results via channel |
| Self-referential views | A view subscribes to its source with a closure that refers back to the view | `Weak` captured in the closure (sketch 2.5) or `Rc::new_cyclic` |
| Scene graph parents | `Rc<RefCell<Node>>` trees with parent links leak and fight the borrow checker | Arena (`slotmap`) + `NodeId`; the Composite pattern stays, ownership moves to the arena |
| SDL texture lifetimes | The `sdl3` crate ties `Texture<'a>` to its `TextureCreator` | Feature `unsafe_textures` (no lifetimes) and one `DisplaySession` struct that owns window, renderer and textures and is dropped as a whole |

Assessment: the user's design reads naturally in Rust if (a) the observable layer is our own small crate and (b) the model is single-threaded with worker threads around it. The code will look like Parula in structure (classes → structs with notifying setters, observable collections, views), not in syntax. Borrow errors will cluster in the observable crate and the scene graph; both are written once.

## 3. UI stack

Requirements: GPU-accelerated animated 10-foot UI at 1080p on Pi 4/5 (KMSDRM, no desktop), 720p on THEA-class devices (SDL2 on Mali fbdev, no DRM), Linux/Windows/macOS windows, gamepads, display hand-off to the emulator.

| Option | Version, licence | KMSDRM (Pi) | Mali fbdev (THEA-class) | Assessment |
|---|---|---|---|---|
| **`sdl3` + SDL_Renderer** | 0.23.0, MIT (`sdl3-sys` 0.7.4+SDL-3.4.22, Zlib) | yes | no SDL3 Mali-fbdev driver known (not verified) | GPU textured quads with alpha, scale, rotation (GLES2 on Pi, D3D11/Metal on desktop). Features `build-from-source-static`, `static-link`, `unsafe_textures`, `raw-window-handle` (https://docs.rs/crate/sdl3/latest/features). Same gamepad mapping format and community DB file as Amiberry. Full control of init/quit for the hand-off |
| `sdl2` + SDL_Renderer | 0.39.0, MIT | yes (SDL2 KMSDRM) | **yes, via the device's own libSDL2** | Same renderer model as SDL3. README: "SDL2 >= 2.0.26 is recommended … below 2.0.26, you may experience link-time errors" (https://github.com/Rust-SDL2/rust-sdl2/blob/master/README.md); for SDL 2.0.9 an own `dlopen` binding (`libloading`) of the ~60 functions we use is safer (estimate 500–800 lines) |
| SDL3 GPU API | in `sdl3` | Vulkan on Pi (V3DV 1.3) | no (needs Vulkan/Metal/D3D12) | For real shaders later on Pi/desktop only |
| Raw GLES2 via `glow` 0.18 on SDL's GL context | MIT/Apache/Zlib | yes | yes | Escape hatch for custom shaders (live blur) on both SDL2 and SDL3 |
| Slint (Rust) | 1.19.1, GPLv3 / royalty-free (excludes embedded) / commercial | yes (`linuxkms`, femtovg/Skia on GLES2) | only legacy `/dev/fbX` with the **CPU** renderer (`SLINT_BACKEND_LINUXFB=1`); a Mali-fbdev EGL path is not documented (not verified) | Best developer experience (declarative UI, property animations, states, models). Royalty-free licence "does not cover embedded systems" → GPLv3 or paid (https://github.com/slint-ui/slint/blob/master/LICENSE.md). No gamepad API (feed `gilrs` events in yourself). Releasing DRM while the process lives is not documented (https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backend_linuxkms/). MSRV 1.95, heavy build |
| `femtovg` | 0.29.1, MIT/Apache | on SDL's GL context | on SDL's GL context | GLES2 vector renderer (Slint uses it): rounded rects, gradients, text. Optional add-on to SDL, not needed for a cover grid |
| `skia-safe` | 0.159.0, MIT | GL backend, window glue DIY | not verified | Very capable but heavy C++ build (prebuilt Skia binaries only for some targets; armv7 not verified). Avoid |
| `tiny-skia` | 0.12.0, BSD-3 | CPU only | CPU only | Good for **pre-rendering** effects into textures on workers (rounded masks, shadows, gradients) |
| `vello` / `wgpu` | 0.12.1 / 31.0.1 | wgpu presenting without a window system: not verified; vello needs compute shaders | no | Not for these targets |
| `macroquad` / `miniquad` | 0.4.16 / 0.4.11 | no KMSDRM backend documented (not verified) | no | Also global-state API (against the no-globals rule) |
| `raylib` (raylib-rs) | 6.0.0, Zlib | `raylib-sys` has a `drm` feature | not verified | Small binding community (0.35 M downloads); gamepad mapping weaker than SDL's |

**Gamepads:** SDL's gamepad API (`SDL_Gamepad` in SDL3, `SDL_GameController` in SDL2) with the community `gamecontrollerdb.txt` plus a user DB, the same format Amiberry and RGL use (`platforms.md` §7). `gilrs` 0.11.2 (Apache/MIT) reads SDL-format mappings too and is the choice only for a non-SDL UI (e.g. Slint).

**Text:** `fontdue` 0.9.5 (MIT/Apache/Zlib, fast rasteriser, no shaping) or `ab_glyph` 0.2.33 (Apache-2.0) into a glyph atlas texture; titles are Latin text. `cosmic-text` 0.19 (shaping, bidi, fallback) only if non-Latin text becomes a requirement. `SDL_ttf` (feature `ttf`) would add FreeType/HarfBuzz C builds.

**Images:** `image` 0.25.10 (MIT/Apache; JPEG via `zune-jpeg` 0.5.17) with only `png`/`jpeg`/`webp`/`gif` features; `fast_image_resize` 6.2.0 (MIT/Apache; SIMD incl. NEON) for cover scaling. Cheap "blur" for backgrounds: downscale to 1/16 on a worker, upscale bilinear on the GPU, cross-fade.

**Display hand-off** (same sequence as `tech-stack.md` §5.3): drop the `DisplaySession` (textures, renderer, window, video/gamepad/audio subsystems) → SDL quits the subsystems and closes the DRM/fbdev fds → `std::process::Command::new(amiberry).status()` → create a new `DisplaySession`; the texture cache re-uploads from decoded images kept in RAM. RAII makes "nothing left open" a type-level property, but whether the `sdl3` crate calls `SDL_QuitSubSystem` when the last handle drops is **not verified** → check `/proc/<pid>/fd` in the spike.

**Recommended UI stack:** SDL (`sdl3` crate on Pi/desktop, an SDL2 backend for THEA-class devices) + SDL_Renderer + own retained scene graph (Composite in a `slotmap` arena, tweens/timelines) + effects pre-rendered on workers (`tiny-skia`, `fast_image_resize`) + `fontdue`. A `Display` trait in the UI crate (Bridge) keeps SDL3/SDL2/GLES backends interchangeable. This is the same architecture as the TS plan, minus koffi and Node. Simpler alternative: SDL2 everywhere (SDL2 has KMSDRM too) → one backend; but SDL2 is in maintenance mode and Amiberry 8 moved to SDL3, so SDL3 stays primary and SDL2 is added only when a THEA-class device is actually reachable.

## 4. Libraries for the rest

| Need | Crate | Version, licence | Maturity / notes |
|---|---|---|---|
| HTTP | **`ureq`** | 3.6.0, MIT/Apache | Blocking, small, rustls; fits worker threads. Pick rustls' `ring` provider (cross-compiles with `zig cc`); avoid `aws-lc-rs` (needs CMake per target) – default provider not verified |
| HTTP (alt.) | `reqwest` | 0.13.5, MIT/Apache | Needs `tokio` + `hyper`: roughly 100 more crates (estimate), bigger binary, async |
| Async runtime | none (`std::thread` + `crossbeam-channel` 0.5.17) | MIT/Apache | `tokio` 1.54.2 only if many concurrent downloads appear; servers must not be strained anyway (spec), so downloads are sequential per host |
| SQLite | `rusqlite` `bundled` | 0.44.0, MIT | Very mature; compiles the SQLite amalgamation with the C compiler (cross-compiles with `zig cc`) |
| ZIP | `zip` | 9.9.0, MIT | Use `default-features = false, features = ["deflate"]` (+ `bzip2`/`lzma` only if needed) to cut build time |
| 7z | `sevenz-rust2` | 0.28.0, Apache-2.0 | Pure Rust, active (MSRV 1.93) |
| LHA/LZH | `delharc` | 0.8.0, MIT/Apache | Pure Rust; lh5–7 by default (`formats-and-storage.md`) |
| ISO 9660 | **`hadris-iso`** | 2.5.0, MIT | Reads ISO 9660 levels 1–3, Joliet, Rock Ridge, El Torito; `Read + Seek` streaming (https://docs.rs/crate/hadris-iso/latest). `cdfs` 0.2.3 and `iso9660` 0.1.1 are unmaintained since 2023 |
| DMS | `xdms` 0.2.0 / `unarc-rs` 0.8.1 (MIT/Apache) | very young | Or own port of xDMS 1.3 (public domain): Amiberry's copy is 1,543 lines C++ incl. headers (`src/archivers/dms/`, counted in a local clone) → estimate 800–1,200 lines Rust, 1–2 days with tests. Needed anyway: THEA1200 sticks do not accept DMS, so the launcher must convert DMS to ADF there |
| XML / JSON | `quick-xml` 0.42.0 (MIT) + `serde`; `serde_json` 1.0.157 | MIT/Apache | Standard; `whdload_db.xml` (8.3 MB) parses in well under a second (estimate) |
| File watching | `notify` | 9.0.0, CC0 | Standard; watch mount points and top-level game folders only |
| USB sticks | Linux: poll `/proc/self/mountinfo` (works on kernel 3.10, no deps) or `udev` 0.9.3 (needs libudev); mounting on Pi OS Lite via udisks2 over D-Bus (`zbus`, not checked). Windows/macOS: `sysinfo` 0.40.5 `Disks` (`is_removable`) | MIT | — |
| Images, text | see §3 | | |

Coverage is complete except DMS, where Rust is the only one of the three languages with ready-made (if young) crates.

## 5. Deployment

| Platform | Rust target | Build | SDL | Folder size (estimate) |
|---|---|---|---|---|
| Pi 4/5, ARM64 SBCs | `aarch64-unknown-linux-gnu` | `cargo zigbuild --target aarch64-unknown-linux-gnu.2.28` | SDL3 static (`build-from-source-static`); SDL normally loads libdrm/gbm/EGL at runtime (not verified for the crate's build) | 10–20 MB |
| THEA-class (armhf, kernel 3.10, SDL2 2.0.9 Mali fbdev) | `armv7-unknown-linux-gnueabihf` | `cargo zigbuild --target armv7-unknown-linux-gnueabihf.2.17` (or the device's glibc once known) | the device's `libSDL2-2.0.so.0` via `dlopen` | 8–15 MB |
| Linux x64 | `x86_64-unknown-linux-gnu` | zigbuild `.2.28` | SDL3 static | 10–20 MB |
| Windows x64 | `x86_64-pc-windows-msvc` | GitHub Actions Windows runner (or `-gnu` cross from Linux) | SDL3 static | 10–15 MB |
| macOS arm64 | `aarch64-apple-darwin` | GitHub Actions macOS runner (needs the SDK; codesign/notarise) | SDL3 static | 10–15 MB |

- **musl**: fully static binaries, but they cannot `dlopen` the glibc-linked GPU/Mali/SDL libraries of the device. Use glibc targets with a pinned version for the GUI; musl only for headless helper tools.
- **Cross-compiling**: `cargo-zigbuild` pins any glibc version and needs no Docker. `cross` needs Docker/Podman images (GBs of disk on this machine). C dependencies that complicate it: SDL3 from source (CMake + a sysroot with libdrm/gbm/EGL **headers**), `ring` (fine with `zig cc`), SQLite (fine). Skia would be the hard one (avoided). Windows/macOS are simplest on CI runners.
- **Footprint vs. the Node plan** (estimates, not measured): one 8–15 MB release binary (LTO, stripped) vs. ~150–200 MB per platform folder; RSS ~20–40 MB + textures vs. ~80–150 MB + textures; first frame < 0.3 s on a Pi 4 vs. < 1 s. All platforms on one stick: ~60 MB vs. ~700 MB.
- **THEA1200**: if a native-code route appears and the device is like THEA500 (armhf, old kernel/glibc, SDL2 fbdev, 512 MB), a Rust build can run there with the device's SDL2 and fits in RAM with a strict texture budget (60 covers at 200×280 RGBA ≈ 13 MB). The Node plan cannot run there at all (no armv7 in Node 24/26; kernel 4.18 and glibc 2.28 floor). The launcher would start RGL's emulator binary there instead of Amiberry 8.

## 6. Development cost on this shared machine

Machine (measured 2026-12-16): 12 cores, 62 GB RAM, `/workspace` 40 GB with 27 GB free.

| Item | Estimate (not measured) |
|---|---|
| Project | 20–40k lines in ~6 crates; ~200–300 dependency crates with the stack above (no tokio/reqwest/Slint/Skia) |
| Toolchain | rustup + stable + 4 targets: ~1.5–2 GB in a shared `RUSTUP_HOME`/`CARGO_HOME` |
| Clean debug build | 1.5–3 min at `-j6`; SDL3 from source adds 1–2 min once (cached afterwards). With Slint +2–4 min; Skia from source 20+ min |
| Routine `cargo check` after editing one crate | 2–10 s |
| Incremental `cargo build` + link | 5–20 s (LLD is the default linker on x86_64 Linux since Rust 1.90, https://blog.rust-lang.org/2025/09/18/Rust-1.90.0/; `debug = "line-tables-only"` shortens links) |
| Unit tests | seconds per crate once built; each crate's test binary is a separate link |
| Peak RAM | 3–6 GB at `-j6` (rustc ~0.3–1.5 GB per heavy crate) – no problem here |
| Disk per target dir | debug 2–5 GB, release ~1 GB. **Disk is the real constraint**: 4 worktrees with their own target dirs = 8–20 GB of the 27 GB free |
| TypeScript plan, for comparison | esbuild < 1 s, `tsc --noEmit` a few seconds, no native compilation, `node_modules` a few hundred MB per worktree |

Mitigations:

1. **One shared target dir** for all worktrees: `CARGO_TARGET_DIR=/workspace/arl-cache/cargo-target`. Registry dependencies are compiled once and shared; each worktree's own crates get separate artefacts (different path → different hash), only the final binaries in `target/debug/` overwrite each other (run them via `cargo run`, not by path). Cargo locks the whole build dir per invocation, so parallel builds from different worktrees **queue** ("Blocking waiting for file lock") – which matches the rule "one heavy process at a time". Fine-grained locking is still unstable (`-Zfine-grain-locking`); the separate `build-dir` setting is stable since Cargo 1.91 (https://blog.rust-lang.org/inside-rust/2025/11/24/this-development-cycle-in-cargo-1.92/, https://doc.rust-lang.org/cargo/reference/unstable.html).
2. `cargo check` for routine work, `cargo test -p <crate>` for the crate at hand; full builds only before commits.
3. `nice -n 10`, `CARGO_BUILD_JOBS=6`.
4. Workspace split so that the big leaf (`arl-ui-sdl`, SDL build) is rarely rebuilt by logic work: `arl-observable`, `arl-core`, `arl-media`, `arl-ui-sdl`, `arl-app`.
5. Few heavy deps: no tokio/reqwest, `zip` with minimal features, no Skia, no Slint; `[profile.dev] debug = "line-tables-only"`; `[profile.dev.package."*"] opt-level = 2` so image decoding is usable in debug runs.
6. `sccache` is an alternative when worktrees must build truly in parallel (separate target dirs, shared compiler cache), but costs the disk that option 1 saves; not recommended here.
7. Periodic cleanup of the shared target dir (`cargo clean` weekly or `cargo-sweep`).

Productivity: compile errors appear early and precisely (type, borrow, exhaustive `match`), which suits generated and reviewed code alike; each fix cycle costs seconds instead of sub-seconds; the observable crate and scene graph need one careful author. Net: slower than TypeScript, estimated 1.3–1.6× the coding time for the same feature set (estimate), with fewer runtime bugs afterwards.

## 7. Comparison

Scores 1 (poor) – 5 (excellent). TS plan = `tech-stack.md` §7 (Node 26 + koffi + SDL3).

| Criterion | TypeScript plan | Rust (§8) | Why |
|---|---|---|---|
| Fit to the code-design rules (adapted to the language) | 5 | 4 | TS reuses Parula's `Observable` + `svelte-collections` unchanged. Rust needs an own ~1k-line observable crate and model-on-main-thread discipline; in exchange the compiler enforces the logic/UI split and the thread rules |
| UI quality and performance on Pi 4/5 | 4 | 5 | Same GPU path (SDL_Renderer). Rust has no GC pauses, no JS↔native call overhead per draw call, native image decoding on worker threads |
| Runtime footprint | 3 | 5 | 150–200 MB folder, 80–150 MB RSS vs. 10–20 MB, 20–40 MB (estimates) |
| Portability incl. THEA1200 / THEA500-class | **1** | **5** | Node cannot run on armhf + kernel 3.10 + old glibc; Rust targets kernel 3.2/glibc 2.17 and can use the device's SDL2 |
| Old glibc / old kernel tolerance | 2 | 5 | Node floor glibc 2.28 + kernel 4.18 vs. pinned glibc via zigbuild |
| Robustness (crashes, memory) | 4 | 5 | No null/undefined, exhaustive `match`, no GC. Residual risk: `RefCell` borrow panics in observer code (caught by the design rules in §2.7) |
| Library coverage | 4 | 4 | Both cover HTTP/SQLite/ZIP/7z/LHA/ISO; TS leans on `7z-wasm`; Rust has native crates for all, plus young DMS crates |
| Development speed | 5 | 3 | Sub-second TS builds vs. seconds-to-minutes; more design effort for observers |
| Machine load (CPU/RAM/disk) | 5 | 2 | Rust needs a shared target dir and queued builds; disk is the bottleneck |
| Risk | 3 | 4 | TS: low coding risk, high platform risk (THEA-class impossible, Pi perf of a JS main thread unproven). Rust: moderate coding risk (observer layer, build load), low platform risk |

## 8. Recommendation

**Build the launcher in Rust.**

Deciding reasons:

1. **The must-run device.** The spec lists THEA1200 first. Everything known about this device family (armhf userland, Linux 3.10, old glibc, SDL2 on Mali fbdev, 512 MB) rules out Node, while a Rust binary for `armv7-unknown-linux-gnueabihf` with a pinned glibc and the device's own SDL2 fits. Whether THEA1200 ever allows native code is open, but TypeScript closes that door for good; Rust keeps it open at no extra cost on Pi and desktops.
2. **The design rules survive the translation.** Observable objects, observable collections with filtered/sorted views, GoF patterns and strict logic/UI separation all have idiomatic Rust forms (§2). The logic/UI split becomes a compiler-checked crate boundary. The cost is one small observable crate written once and a clear threading rule.
3. **Runtime quality on the Pi.** Native code, no GC, ~10× smaller footprint and near-instant start; the "restart the launcher after each game" fallback becomes cheap.

Accepted costs: slower edit-compile cycles and more disk use (mitigated by a shared target dir, `cargo check`, few heavy deps), and more care in the observer layer. If the user prefers Parula-identical code over THEA-class portability, the TypeScript plan remains sound for Pi and desktops only.

### Concrete Rust stack

| Part | Choice |
|---|---|
| Toolchain | Rust stable ≥ 1.95 (MSRV of `delharc` 0.8, `sysinfo` 0.40, `parking_lot` 0.13), edition 2024, `cargo-zigbuild` for Linux targets, GitHub Actions for Windows/macOS |
| Workspace | `arl-observable` (Notifier, field macro, ObservableVec/Map, views; no deps) · `arl-core` (domain, library, sources, metadata, archives, ROM detection, emulator launch; no UI deps) · `arl-media` (image decode/scale/effects on workers) · `arl-ui-sdl` (scene graph, tweens, screens, `Display` trait + SDL3 backend, later SDL2 `dlopen` backend) · `arl-app` (binary, wiring, CLI) |
| Threading | Model on the main thread (`Rc`/`Cell`/`RefCell`); worker threads + `crossbeam-channel` for scan, archives, HTTP, decoding, SQLite writes; no async runtime |
| UI | `sdl3` 0.23 (`build-from-source-static`, `unsafe_textures`), SDL_Renderer, own scene graph in `slotmap` arena, tweens; `glow` only if live shaders become necessary |
| Gamepad | SDL gamepad API + community `gamecontrollerdb.txt` + user DB |
| Text / images | `fontdue` glyph atlas; `image` 0.25 (png/jpeg/webp/gif) + `fast_image_resize` 6; `tiny-skia` for pre-rendered effects |
| Network | `ureq` 3 (rustls + `ring`), own `RateLimited` decorator per host |
| Storage | `rusqlite` 0.44 `bundled`; `serde` + `serde_json`; `quick-xml` 0.42 |
| Archives | `zip` 9 (deflate), `sevenz-rust2` 0.28, `delharc` 0.8, `hadris-iso` 2.5, DMS: evaluate `xdms`/`unarc-rs`, else port xDMS 1.3 (public domain) |
| Files / sticks | `notify` 9; `/proc/self/mountinfo` polling + udisks2 (Linux), `sysinfo` `Disks` (Windows/macOS) |
| Build hygiene | shared `CARGO_TARGET_DIR=/workspace/arl-cache/cargo-target`, `nice -n 10`, `CARGO_BUILD_JOBS=6`, `debug = "line-tables-only"`, deps at `opt-level = 2` |

### First step: 1–2 day spike (replaces the TS spike)

1. On a Pi 4 (KMSDRM): `sdl3` window at 1080p, grid of ~60 cover textures with focus scaling and cross-fades; measure frame time, RSS, start time from a USB stick.
2. Display hand-off: drop the `DisplaySession`, run Amiberry, recreate; check `/proc/<pid>/fd` for leftover `/dev/dri/card*`, gamepad and audio.
3. Cross-build the same spike with `cargo zigbuild --target armv7-unknown-linux-gnueabihf.2.17` against an SDL2 `dlopen` shim; run it on a THEA500 Mini if one is available (Pandory route), else under `qemu-arm` for start-up only.
4. Write `arl-observable` with the sketches of §2.4–2.5 and its tests first; it fixes the design idiom for all later work.
5. Measure the real build times and target-dir size on this machine and adjust §6.
