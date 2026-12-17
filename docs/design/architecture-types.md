# Architecture appendix: types, tables, file layouts

Belongs to [`architecture.md`](architecture.md). Signatures are binding in meaning, not in spelling: nothing here was compiled. Task T00 turns them into compiling declarations and lists every deviation in the last section of this file. Bodies, private fields and derives are left out. Shared texts are `Arc<str>` and shared value lists `Arc<[T]>` everywhere, so the same values can be sent to workers; lists of objects are `Rc<[Rc<T>]>`.

## A. `arl-observable`

```rust
// notifier.rs
pub struct Notifier<E> { /* weak listeners, event queue, "delivering" flag, attached listeners */ }
impl<E: 'static> Notifier<E> {
    pub fn new() -> Self;
    /// The listener lives as long as the returned Subscription.
    pub fn subscribe(&self, listener: impl Fn(&E) + 'static) -> Subscription;
    /// As subscribe(), for a listener that needs its owner; ends also when the owner is gone.
    pub fn subscribe_weak<O: 'static>(&self, owner: &Rc<O>, listener: impl Fn(&O, &E) + 'static) -> Subscription;
    /// The listener lives as long as this notifier.
    pub fn attach(&self, listener: impl Fn(&E) + 'static);
    /// Queues the event; delivers now unless this notifier is already delivering.
    pub fn emit(&self, event: E);
    pub fn has_listeners(&self) -> bool;
}

#[must_use = "dropping a Subscription ends it"]
pub struct Subscription { /* owns the listener */ }
#[derive(Default)]
pub struct Subscriptions { /* Vec<Subscription> */ }
impl Subscriptions {
    pub fn add(&mut self, subscription: Subscription);
    pub fn clear(&mut self);
}

// value.rs
pub struct Value<T> { /* RefCell<T>, Notifier<T> */ }
impl<T: Clone + PartialEq + 'static> Value<T> {
    pub fn new(value: T) -> Self;
    pub fn get(&self) -> T;
    /// Stores and notifies, unless the value is equal.
    pub fn set(&self, value: T);
    /// The event is the new value.
    pub fn changed(&self) -> &Notifier<T>;
    /// Calls the listener now and after every change.
    pub fn observe(&self, listener: impl Fn(&T) + 'static) -> Subscription;
}

// object.rs
pub trait Observable {
    type Change: Clone + 'static;
    fn changed(&self) -> &Notifier<Self::Change>;
}
/// observable! { pub struct Name: NameChange { fixed: Type, property: Type => Variant, ... } }
/// generates: the struct (one Cell or RefCell per property), enum NameChange { Variant, ... },
/// fn property(&self) -> Type, fn set_property(&self, value: Type), impl Observable.
/// The struct gets further private fields and a constructor in a normal impl block.

// vec.rs
pub enum ListChange<T> {
    Inserted { at: usize, item: T },
    Removed { at: usize, item: T },
    Moved { from: usize, to: usize, item: T },
    /// The item reported a change of its own and kept its place.
    Changed { at: usize, item: T },
    /// The whole content was replaced.
    Reset,
}
pub trait List<T: Clone + 'static> {
    fn len(&self) -> usize;
    fn get(&self, at: usize) -> Option<T>;
    fn snapshot(&self) -> Vec<T>;
    fn changed(&self) -> &Notifier<ListChange<T>>;
}
pub struct ObservableVec<T> { .. }
impl<T: Clone + PartialEq + 'static> ObservableVec<T> {
    pub fn new() -> Rc<Self>;
    /// A collection of observable objects that forwards their changes as ListChange::Changed.
    pub fn tracking() -> Rc<Self> where T: Tracked;
    pub fn insert(&self, at: usize, item: T);
    pub fn push(&self, item: T);
    pub fn remove(&self, item: &T) -> bool;
    pub fn remove_at(&self, at: usize) -> T;
    pub fn move_to(&self, from: usize, to: usize);
    pub fn replace_all(&self, items: Vec<T>);            // emits Reset
    pub fn notify_changed(&self, item: &T);              // emits Changed
    pub fn position(&self, item: &T) -> Option<usize>;
}
/// Implemented for Rc<O> where O: Observable.
pub trait Tracked { fn track(&self, changed: Rc<dyn Fn()>) -> Subscription; }

// map.rs
pub enum MapChange<K, V> { Added { key: K, value: V }, Removed { key: K, value: V }, Replaced { key: K, old: V, new: V }, Reset }
pub struct ObservableMap<K, V> { .. }   // new, get, set, remove, len, keys, values, changed

// view/
pub struct Filtered<T> { .. }           // Filtered::new(source, keep); set_keep(keep)
pub struct Sorted<T> { .. }             // Sorted::new(source, order); set_order(order)
pub struct Mapped<T, U> { .. }          // Mapped::new(source, map)
pub struct Concat<T> { .. }             // Concat::new(vec![list, ...])
pub struct Grouped<K, T> { .. }         // Grouped::new(source, keys); groups() -> &ObservableMap<K, Rc<ObservableVec<T>>>
/// Extension methods on Rc<impl List<T>>: filtered(keep), sorted(order), mapped(map), concat(other), grouped(keys).

// turn.rs
pub struct Turn { .. }
impl Turn {
    pub fn new() -> Rc<Turn>;
    /// Runs `work` once at the next flush(); a second defer with the same key replaces the first.
    pub fn defer(&self, key: TurnKey, work: impl FnOnce() + 'static);
    pub fn flush(&self);
}
pub struct TurnKey(/* address of the owner + a small number */);
```

## B. `arl-model`: values and records

```rust
// value/id.rs
pub struct GameId(pub u32);
pub struct VariantId(pub u32);
pub struct StickId(pub [u8; 16]);
pub struct OnlineKey(pub Arc<str>);                      // "amigaland", "archive.org", "aminet"
pub enum SourceId { Device, Stick(StickId), Online(OnlineKey) }
pub struct CategoryId(pub Arc<str>);                     // "genre:shooter/shmup/horizontal"
pub struct EntryId(pub u64);
pub struct KnownId(pub Arc<str>);                        // "hol:1535", "wd:Q2269628", "av:4711"
pub struct ProviderId(pub Arc<str>);

// value/time.rs
pub struct Timestamp(pub i64);                          // seconds since 1970, UTC
pub struct Year(pub u16);
pub struct PartialDate { pub year: Year, pub month: Option<u8>, pub day: Option<u8> }

// value/title.rs
pub struct TitleKey { pub full: Arc<str>, pub main: Arc<str>, pub compact: Arc<str> }
impl TitleKey { pub fn of(title: &str) -> TitleKey; }
pub enum GameKey { Known(KnownId), Title { key: TitleKey, year: Option<Year>, kind: Kind } }

// value/amiga.rs
pub enum Kind { Game, Application, Demo, DiskMagazine }
pub enum Format { Whdload, Floppy, Cd, HardFile }
pub enum AmigaModel { A500, A500Plus, A600, A1200, A4000, Cd32, Cdtv }
pub enum Chipset { Ocs, Ecs, Aga }
pub struct Kickstart { pub version: KickstartVersion, pub revision: (u16, u16) }
pub enum KickstartVersion { V1_2, V1_3, V2_04, V2_05, V3_0, V3_1, V3_1_4, V3_2 }
pub enum VideoStandard { Pal, Ntsc }
pub enum Cpu { M68000, M68020, M68030, M68040 }
pub enum CpuSpeed { Real, Fastest }
pub enum ControlDevice { Joystick, Mouse, Keyboard, Cd32Pad, LightGun }
pub enum Players { One, TwoTogether, TwoInTurns, ThreeOrMore }
pub struct Language(pub [u8; 2]);                       // ISO 639-1
pub struct GenreId(pub Arc<str>);                        // "shooter/run-and-gun"

// value/path.rs
pub struct RelPath(/* '/'-separated, relative to the source root */);
impl RelPath { pub fn folded(&self) -> &str; pub fn parent(&self) -> RelPath; pub fn name(&self) -> &str; }
pub struct FileRef { pub source: SourceId, pub path: RelPath, pub inner: Vec<String>, pub size: u64, pub mtime: Timestamp }
pub struct Hashes { pub sha1: Option<[u8; 20]>, pub crc32: Option<u32>, pub md5: Option<[u8; 16]> }

// value/media.rs
pub enum Media { Floppies(FloppySet), Whdload(WhdloadPackage), Cd(CdImage), HardFile(HardFile) }
impl Media {
    pub fn format(&self) -> Format;
    pub fn files(&self) -> Vec<&FileRef>;
    pub fn size(&self) -> u64;
    pub fn default_model(&self) -> AmigaModel;
    /// True if Amiberry cannot open the files where they are.
    pub fn needs_extraction(&self) -> bool;
}
pub struct FloppySet { pub disks: Vec<Disk>, pub save_disks: Vec<Disk>, pub total: Option<u8> }
impl FloppySet { pub fn is_complete(&self) -> bool; pub fn loaded_together(&self) -> bool; }
pub struct Disk { pub file: FileRef, pub image: DiskImage, pub index: u8, pub label: Option<String>,
                  pub volume_name: Option<String>, pub bootable: bool, pub hashes: Hashes }
pub enum DiskImage { Adf, ExtendedAdf, Adz, Dms, Ipf, Scp, Fdi }
pub struct WhdloadPackage { pub file: FileRef, pub packed: WhdloadPacking, pub slaves: Vec<SlaveInfo>, pub hashes: Hashes }
pub enum WhdloadPacking { Lha, Lzx, Folder }
pub struct SlaveInfo { pub name: String, pub needs_aga: bool, pub needs_68020: bool, pub title: Option<String> }
pub struct CdImage { pub file: FileRef, pub image: CdFormat, pub system: AmigaModel /* Cd32 or Cdtv */, pub audio_tracks: bool }
pub enum CdFormat { Cue, Iso, Chd }
pub struct HardFile { pub file: FileRef, pub partitioned: bool }

// value/machine.rs
pub struct Machine {
    pub model: AmigaModel, pub chipset: Chipset, pub kickstart: KickstartVersion,
    pub cpu: Cpu, pub speed: CpuSpeed, pub jit: bool,
    pub chip_kb: u32, pub slow_kb: u32, pub fast_mb: u32,
    pub video: VideoStandard, pub fast_floppy: bool,
    pub port0: PortDevice, pub port1: PortDevice, pub compatibility: u8,
}
pub enum PortDevice { Mouse, Joystick, Cd32Pad, Keyboard, Nothing }
pub enum MachineProfile { A500, A500Plus, A600, A1200, A1200Fast, Cd32, Cdtv }
impl MachineProfile { pub fn machine(self) -> Machine; pub fn of(model: AmigaModel, chipset: Chipset) -> MachineProfile; }
pub enum SettingKey { Model, Chipset, Kickstart, Cpu, Speed, Jit, ChipMemory, SlowMemory, FastMemory,
                      Video, FastFloppy, HardDriveUse, Port0, Port1 }
pub enum SettingValue { Model(AmigaModel), Chipset(Chipset), Kickstart(KickstartVersion), Cpu(Cpu), Speed(CpuSpeed),
                        Flag(bool), Kilobytes(u32), Megabytes(u32), Video(VideoStandard), Port(PortDevice),
                        HardDriveUse(HardDriveUse) }
pub enum HardDriveUse { Whdload, Installable, No }
pub enum SettingOrigin { User, GameDatabase(ProviderId), Guessed, Default }

// value/state.rs
pub enum Availability { Local, Online { size: u64 }, Downloading { progress: f32, phase: DownloadPhase },
                        Failed(DownloadFailure), SourceOffline }
pub enum DownloadPhase { Queued, Downloading, Checking, Unpacking, Adding }
pub enum DownloadFailure { NoNetwork, SourceNotAnswering, FileGone, TargetFull { needed: u64, free: u64 },
                           TargetRemoved, FileDamaged, TargetReadOnly }
pub struct Cover { pub image: Option<Arc<Path>>, pub kind: CoverKind, pub version: u32, pub fetch: CoverFetch }
pub enum CoverKind { BoxFront, OtherImage, Screenshot, Nothing }
pub enum CoverFetch { NotNeeded, NotFetched, Fetching, Ready }
pub enum MetadataState { Never, Queued, Fetching, Done, Failed }
pub enum MatchState { Sure { known: KnownId, method: MatchMethod, score: f32 }, Unsure, Unknown }
pub enum MatchMethod { EmbeddedId, Hash, WhdloadName, Title, Fuzzy, User }

// value/metadata.rs
pub struct Sourced<T> { pub value: T, pub provider: ProviderId, pub fetched: Timestamp }
pub struct MetadataRecord {
    pub provider: ProviderId, pub fetched: Timestamp,
    pub title: Option<String>, pub date: Option<PartialDate>, pub publisher: Option<String>, pub developer: Option<String>,
    pub players: Option<Players>, pub languages: Vec<Language>, pub kind: Option<Kind>,
    pub descriptions: Vec<Text>, pub genre_labels: Vec<String>,
    pub cover: Option<ImageRef>, pub images: Vec<(ImageKind, ImageRef)>, pub videos: Vec<Video>,
    pub documents: Vec<Document>, pub reviews: Vec<Review>, pub ratings: Vec<Rating>, pub links: Vec<Link>,
    pub controls: Vec<ControlLine>, pub control_devices: Vec<ControlDevice>, pub instructions: Option<Text>,
    pub settings: Vec<(SettingKey, SettingValue)>, pub ids: Vec<KnownId>,
}
pub struct Text { pub language: Option<Language>, pub text: String, pub licence: Option<String>, pub address: Option<String> }
pub enum ImageRef { File(PathBuf), Remote(String) }
pub enum ImageKind { InGame, TitleScreen, BoxBack, Disk, Map, Other }
pub struct Image { pub path: Arc<Path>, pub width: u32, pub height: u32, pub kind: ImageKind }
pub struct Video { pub title: String, pub source: String, pub address: String, pub preview: Option<ImageRef>, pub seconds: Option<u32> }
pub struct Document { pub kind: DocumentKind, pub title: String, pub body: DocumentBody }
pub enum DocumentKind { Manual, Instructions, Readme }
pub enum DocumentBody { Text(Arc<str>), Pages(Vec<Arc<Path>>), Link(String) }
pub struct Review { pub source: String, pub issue: Option<String>, pub date: Option<PartialDate>, pub score_text: Option<String>,
                    pub score: Option<u8> /* 0–100 */, pub excerpt: Option<String>, pub body: DocumentBody }
pub struct Rating { pub provider: ProviderId, pub score: f32 /* 0–5 */, pub votes: Option<u32> }
pub struct Link { pub name: String, pub address: String }
pub struct ControlLine { pub device: ControlDevice, pub input: String, pub action: String }
pub struct Credit { pub provider: ProviderId, pub name: String, pub licence: Option<String>, pub address: Option<String> }

// value/record.rs — what workers send
pub struct ParsedName { pub title: String, pub year: Option<Year>, pub publisher: Option<String>, pub languages: Vec<Language>,
                        pub chipset: Option<Chipset>, pub video: Option<VideoStandard>, pub version: Option<String>,
                        pub flags: Vec<String>, pub demo: bool }
pub struct ScannedGame { pub media: Media, pub folder: RelPath, pub name: ParsedName, pub kind: Kind,
                         pub texts: Vec<(DocumentKind, FileRef)>, pub images: Vec<(CoverKind, FileRef)>,
                         pub embedded_ids: Vec<KnownId> }
pub enum ScanUpdate { Found(Vec<ScannedGame>), Gone(Vec<RelPath>), Roms(Vec<RomFound>), Fingerprints(Vec<Fingerprint>) }
pub struct Fingerprint { pub path: RelPath, pub size: u64, pub mtime: Timestamp }
pub struct RomFound { pub path: PathBuf, pub identity: RomIdentity, pub encoded: bool }
pub struct RomIdentity { pub kickstart: Kickstart, pub models: Vec<AmigaModel>, pub role: RomRole, pub crc32: u32, pub sha1: [u8; 20] }
pub enum RomRole { Kickstart, Extended, KickstartWithExtended }
pub struct CatalogEntry { pub source: OnlineKey, pub entry: String /* stable id at the source */, pub kind: Kind,
                          pub record: MetadataRecord, pub files: Vec<RemoteFile>, pub machine: Option<MachineProfile>,
                          pub licence: String, pub updated: Option<Timestamp> }
pub struct RemoteFile { pub address: String, pub name: String, pub size: Option<u64>, pub md5: Option<[u8; 16]>, pub format: Option<Format> }
```

## C. `arl-model`: objects

```rust
observable! {
    pub struct Game: GameChange {
        id: GameId,
        key: GameKey                    => Key,
        title: Arc<str>                  => Title,
        sort_title: Arc<str>             => SortTitle,
        kind: Kind                      => Kind,
        year: Option<Year>              => Year,
        genre: Option<GenreId>          => Genre,           // primary
        genres: Arc<[GenreId]>           => Genres,          // secondary
        publisher: Option<Arc<str>>      => Publisher,
        developer: Option<Arc<str>>      => Developer,
        players: Option<Players>        => Players,
        models: Arc<[AmigaModel]>        => Models,
        controls: Arc<[ControlDevice]>   => Controls,
        languages: Arc<[Language]>       => Languages,
        formats: Arc<[Format]>           => Formats,
        rating: Option<f32>             => Rating,          // combined, 0–5
        has_manual: bool                => HasManual,
        cover: Cover                    => Cover,
        availability: Availability      => Availability,
        favourite: bool                 => Favourite,
        last_played: Option<Timestamp>  => LastPlayed,
        play_count: u32                 => PlayCount,
        added: Timestamp                => Added,
        metadata_state: MetadataState   => MetadataState,
        match_state: MatchState         => MatchState,
        chosen: Option<Rc<Variant>>     => Chosen,
    }
}
impl Game {
    pub fn variants(&self) -> &Rc<ObservableVec<Rc<Variant>>>;
    /// Remembers the user's choice of version.
    pub fn choose(&self, variant: &Rc<Variant>);
    pub fn title_key(&self) -> TitleKey;
}

observable! {
    pub struct Variant: VariantChange {
        id: VariantId,
        source: SourceId,
        folder: RelPath,
        media: Media,
        name: ParsedName,
        languages: Arc<[Language]>,
        licence: Option<Arc<str>>,
        availability: Availability      => Availability,
        hashes_known: bool              => Hashes,
    }
}
impl Variant {
    pub fn format(&self) -> Format;
    pub fn size(&self) -> u64;
    pub fn settings(&self) -> &Rc<EmulatorSettings>;
}

pub struct EmulatorSettings { .. }
pub enum EmulatorSettingsChange { Value(SettingKey) }
impl EmulatorSettings {
    pub fn value(&self, key: SettingKey) -> SettingValue;
    pub fn origin(&self, key: SettingKey) -> SettingOrigin;
    pub fn allowed(&self, key: SettingKey) -> Vec<SettingValue>;
    pub fn set_override(&self, key: SettingKey, value: SettingValue);
    pub fn reset(&self, key: SettingKey);
    pub fn reset_all(&self);
    pub fn machine(&self) -> Machine;
    /// Replaces one layer below the user's: the hints of one provider, the guesses, or the defaults.
    pub fn set_layer(&self, origin: SettingOrigin, values: Vec<(SettingKey, SettingValue)>);
}

observable! {
    pub struct Details: DetailsChange {
        game: GameId,
        state: DetailsState             => State,            // Loading, Ready
        description: Option<Sourced<Text>> => Description,
        control_text: Option<Arc<str>>   => ControlText,
    }
}
impl Details {
    pub fn controls(&self) -> &Rc<ObservableVec<ControlLine>>;
    pub fn images(&self) -> &Rc<ObservableVec<Image>>;
    pub fn videos(&self) -> &Rc<ObservableVec<Video>>;
    pub fn documents(&self) -> &Rc<ObservableVec<Document>>;
    pub fn reviews(&self) -> &Rc<ObservableVec<Review>>;
    pub fn ratings(&self) -> &Rc<ObservableVec<Rating>>;
    pub fn links(&self) -> &Rc<ObservableVec<Link>>;
    pub fn credits(&self) -> &Rc<ObservableVec<Credit>>;
    pub fn candidates(&self) -> &Rc<ObservableVec<Candidate>>;
}
pub struct Candidate { pub known: KnownId, pub title: Arc<str>, pub year: Option<Year>, pub publisher: Option<Arc<str>>, pub cover: Cover }

observable! {
    pub struct Source: SourceChange {
        id: SourceId,
        kind: SourceKind,                                    // Device, Stick, Online
        name: Arc<str>                   => Name,
        state: SourceState              => State,
        writable: bool                  => Writable,
        free_space: Option<u64>         => FreeSpace,
        game_count: u32                 => GameCount,
        ticked: bool                    => Ticked,
        download_target: bool           => DownloadTarget,
        licence: Option<Arc<str>>,                            // online
        list_age: Option<Timestamp>     => ListAge,          // online: when the list was fetched
        enabled: bool                   => Enabled,          // online: on or off in the settings
    }
}
impl Source { pub fn can_eject(&self) -> bool; pub fn can_hold_downloads(&self) -> bool; pub fn root(&self) -> Option<Arc<Path>>; }
pub enum SourceState { Connected, Scanning { done: u32, total: Option<u32> }, Ready, Offline, Failed(SourceFailure) }

pub struct KickstartRom { pub identity: RomIdentity, pub source: SourceId, pub path: Arc<Path>, pub encoded: bool, pub from_thea1200: bool }
/// The ROMs known now, and the choice among them.
pub struct RomSet { .. }
impl RomSet {
    pub fn list(&self) -> &Rc<ObservableVec<Rc<KickstartRom>>>;
    pub fn best_for(&self, machine: &Machine) -> Option<Rc<KickstartRom>>;
    /// The Kickstart versions the machine can use, and the versions that are there.
    pub fn needed_and_found(&self, machine: &Machine) -> (Vec<Kickstart>, Vec<Kickstart>);
}

pub struct Library { .. }
impl Library {
    pub fn new(turn: &Rc<Turn>) -> Rc<Library>;
    pub fn games(&self) -> &Rc<ObservableVec<Rc<Game>>>;      // tracking
    pub fn game(&self, id: GameId) -> Option<Rc<Game>>;
    pub fn variant(&self, id: VariantId) -> Option<(Rc<Game>, Rc<Variant>)>;
    /// Adds a copy; creates the game if no game has that key.
    pub fn add(&self, row: VariantRow, key: GameKey, game: Option<GameRow>) -> (Rc<Game>, Rc<Variant>);
    pub fn remove_variant(&self, id: VariantId);
    pub fn remove_source(&self, source: &SourceId);
    /// Moves the variant to the game with that key; merges or splits games.
    pub fn set_key(&self, variant: &Rc<Variant>, key: GameKey);
    pub fn shared(&self, text: &str) -> Arc<str>;
}
pub struct GameRow { /* the stored properties of a Game */ }
pub struct VariantRow { /* the stored properties of a Variant; built from a ScannedGame or a CatalogEntry */ }
```

## D. `arl-model`: browsing

```rust
pub enum TreeId { All, RecentlyPlayed, Favourites, RecentlyAdded, Genres, Folders, Years, Publishers,
                  Players, AmigaModel, Controls, Languages, AppsAndDemos }
pub trait Classifier {
    /// The paths under which the game is listed in this tree; each with the entry to show there.
    fn place(&self, game: &Rc<Game>) -> Vec<(CategoryPath, Entry)>;
    /// True if this change of a game can move it.
    fn affected_by(&self, change: &GameChange) -> bool;
}
pub struct CategoryTree { .. }          // id(), name_key(), icon(), count() -> &Value<u32>, root() -> &Rc<Category>
pub struct Category { .. }
impl Category {
    pub fn id(&self) -> &CategoryId;
    pub fn name(&self) -> CategoryName;                      // a text key, or a text from the data (publisher, folder)
    pub fn path(&self) -> Vec<Rc<Category>>;
    pub fn children(&self) -> Rc<dyn List<Rc<Category>>>;    // with visible games only
    pub fn count(&self) -> &Value<u32>;
    pub fn mosaic(&self) -> &Value<Rc<[Rc<Game>]>>;
    pub fn has_all(&self) -> bool;
}
pub enum Entry { All(Rc<Category>), Category(Rc<Category>), Game(Rc<Game>), Copy(Rc<Game>, Rc<Variant>) }
impl Entry { pub fn id(&self) -> EntryId; pub fn game(&self) -> Option<&Rc<Game>>; }

pub struct Visibility { .. }
impl Visibility {
    pub fn show_online(&self) -> &Value<bool>;
    pub fn allows(&self, game: &Game) -> bool;
    pub fn changed(&self) -> &Notifier<()>;
}

pub enum SortOrder { TitleAz, TitleZa, YearOldest, YearNewest, BestRated, RecentlyAdded, RecentlyPlayed, MostPlayed }
impl SortOrder {
    pub fn all() -> &'static [SortOrder];
    pub fn compare(self, a: &Game, b: &Game) -> Ordering;
    pub fn section_of(self, game: &Game, now: Timestamp) -> Option<SectionLabel>;
}
pub enum SectionLabel { Letter(char), Digits, Year(Year), Stars(u8), Today, ThisWeek, ThisMonth, Earlier }
pub struct Section { pub label: SectionLabel, pub first: usize }

pub struct LibraryView { .. }
impl LibraryView {
    pub fn category(&self) -> Rc<Category>;
    pub fn entries(&self) -> Rc<dyn List<Entry>>;
    pub fn position(&self, id: EntryId) -> Option<usize>;
    pub fn sections(&self) -> &Value<Rc<[Section]>>;
    pub fn game_count(&self) -> &Value<u32>;
    pub fn online_only_count(&self) -> &Value<u32>;
}

pub trait Facet {
    fn id(&self) -> FilterId;
    /// All values this filter offers for the current library.
    fn values(&self, games: &[Rc<Game>]) -> Vec<FacetValue>;
    fn matches(&self, game: &Game, ticked: &[FacetValue]) -> bool;
}
pub struct Filters { .. }               // list() -> Rc<dyn List<Rc<Filter>>>, active_count() -> &Value<u32>, reset()
pub struct Filter { .. }                // id(), values() -> Rc<dyn List<Rc<FilterValue>>>
observable! {
    pub struct FilterValue: FilterValueChange {
        value: FacetValue,
        ticked: bool    => Ticked,
        count: u32      => Count,
    }
}

pub struct Search { .. }
impl Search {
    pub fn query(&self) -> &Value<Arc<str>>;
    pub fn local(&self) -> Rc<dyn List<Rc<Game>>>;
    pub fn online(&self) -> Rc<dyn List<Rc<Game>>>;
    pub fn categories(&self) -> Rc<dyn List<CategoryMatch>>;
    pub fn online_count(&self) -> &Value<u32>;
}
pub struct CategoryMatch { pub tree: TreeId, pub category: Rc<Category>, pub count: u32 }

pub struct Browser { .. }
impl Browser {
    pub fn trees(&self) -> Rc<dyn List<Rc<CategoryTree>>>;   // only trees with visible games
    pub fn visibility(&self) -> &Rc<Visibility>;
    pub fn filters(&self) -> &Rc<Filters>;
    pub fn search(&self) -> &Rc<Search>;
    pub fn view(&self) -> &Value<Rc<LibraryView>>;           // replaced when tree or node changes
    pub fn path(&self) -> Vec<Rc<Category>>;
    pub fn open(&self, tree: TreeId);
    pub fn enter(&self, category: &Rc<Category>);
    pub fn back(&self) -> bool;                              // false at the top of a tree
    pub fn sort(&self) -> &Value<SortOrder>;                 // of the current tree
    pub fn set_sort(&self, order: SortOrder);
    pub fn state(&self) -> BrowserState;                     // for the Session
    pub fn restore(&self, state: &BrowserState);
}
```

## E. Worker-side traits

```rust
// arl-formats
pub enum FileType { Adf, ExtendedAdf, Adz, Dms, Ipf, OtherFloppy, HardFile, Lha, Lzx, Zip, Rp9, SevenZip, Rar, Gzip, Xz, Tar,
                    Iso, Cue, Chd, AmigaProgram, Icon, Picture, Text, Playlist, Rom, Unknown }
impl FileType { pub fn detect(head: &[u8], name: &str, size: u64) -> FileType; pub fn is_container(self) -> bool; }

pub trait ByteSource: Read + Seek + Send { fn len(&self) -> u64; }
pub struct ContainerEntry { pub name: String, pub size: u64, pub is_folder: bool, pub crc32: Option<u32>, pub mtime: Option<Timestamp> }
pub trait Container: Send {
    fn entries(&mut self) -> Result<Vec<ContainerEntry>, ContainerError>;
    /// A reader for one member; random access where the format allows it.
    fn open(&mut self, entry: &ContainerEntry) -> Result<Box<dyn ByteSource>, ContainerError>;
    /// The first `limit` bytes of a member.
    fn read(&mut self, entry: &ContainerEntry, limit: usize) -> Result<Vec<u8>, ContainerError>;
}
pub struct Containers;
impl Containers { pub fn open(file_type: FileType, source: Box<dyn ByteSource>, limits: &Limits) -> Result<Box<dyn Container>, ContainerError>; }
pub enum ContainerError { NotSupported, Damaged(String), TooLarge, TooDeep, UnsafeName(String), Io(std::io::Error) }

pub struct Listing { /* one folder or container: its entries with detected types and small heads */ }
pub trait Recogniser {
    /// Claims entries of the listing and returns the games they form.
    fn recognise(&self, listing: &Listing, claimed: &mut Claims) -> Vec<ScannedGame>;
}
pub struct Recognisers;                  // Recognisers::all() -> Vec<Box<dyn Recogniser>>, in order

// arl-net
pub struct Request { pub address: String, pub headers: Vec<(String, String)>, pub range: Option<(u64, u64)> }
pub struct Response { pub status: u16, pub headers: Vec<(String, String)>, pub body: Vec<u8> }
pub trait Http: Send + Sync {
    fn get(&self, request: &Request) -> Result<Response, HttpError>;
    fn download(&self, request: &Request, into: &Path, progress: &dyn Fn(u64, Option<u64>) -> Proceed) -> Result<u64, HttpError>;
}
pub enum Proceed { Continue, Stop }
pub enum HttpError { Offline, Timeout, Status(u16), HostSuspended, Stopped, Io(String) }
pub struct RateLimited<H: Http> { .. }  // RateLimited::new(inner, clock, waiting: callback)
pub struct Cached<H: Http> { .. }       // Cached::new(inner, folder)
pub trait Clock: Send + Sync { fn now(&self) -> i64 /* seconds since 1970 */; fn monotonic(&self) -> Duration; fn sleep(&self, time: Duration); }
/// What a network task can ask of its job; implemented by TaskContext in arl-core.
pub trait WorkContext { fn http(&self) -> &dyn Http; fn checkpoint(&self) -> Result<(), Cancelled>; fn cache_folder(&self) -> &Path; }
pub struct Cancelled;

// arl-online
pub trait OnlineSource: Send + Sync {
    fn key(&self) -> OnlineKey;
    fn name(&self) -> &str;
    fn licence(&self) -> &str;
    fn refresh_after(&self) -> Duration;
    /// The whole list, or what changed since `previous`.
    fn list(&self, previous: Option<&ListState>, ctx: &dyn WorkContext) -> Result<Catalog, SourceError>;
    /// More about one entry, fetched when the user opens it. Default: nothing more.
    fn details(&self, entry: &CatalogEntry, ctx: &dyn WorkContext) -> Result<Option<MetadataRecord>, SourceError> { Ok(None) }
    /// The files to download for an entry. Default: the files in the entry.
    fn files(&self, entry: &CatalogEntry, ctx: &dyn WorkContext) -> Result<Vec<RemoteFile>, SourceError> { Ok(entry.files.clone()) }
}
pub struct Catalog { pub entries: Vec<CatalogEntry>, pub complete: bool, pub state: ListState }
pub enum SourceError { Http(HttpError), Format(String), Gone }
pub struct OnlineSources;                // OnlineSources::all(http: Arc<dyn Http>) -> Vec<Arc<dyn OnlineSource>>

// arl-metadata
pub trait Provider: Send + Sync {
    fn id(&self) -> ProviderId;
    fn credit(&self) -> Credit;
    /// Loads or refreshes bulk data. Default: none.
    fn refresh(&self, ctx: &dyn WorkContext) -> Result<(), ProviderError> { Ok(()) }
    fn record(&self, known: Option<&KnownGame>, clues: &Clues, ctx: &dyn WorkContext) -> Result<Option<MetadataRecord>, ProviderError>;
    /// Fetches a remote image of a record into a file. Default: plain download.
    fn image(&self, reference: &ImageRef, into: &Path, ctx: &dyn WorkContext) -> Result<(), ProviderError> { /* download */ }
}
pub struct Clues { pub name: ParsedName, pub format: Format, pub slaves: Vec<String>, pub hashes: Vec<Hashes>, pub embedded_ids: Vec<KnownId> }
pub struct KnownGame { pub id: KnownId, pub ids: Vec<KnownId>, pub title: String, pub year: Option<Year>, pub publisher: Option<String> }
pub struct ReferenceIndex { .. }         // by_hash, by_slave, by_title(&TitleKey), get(&KnownId), search(text)
pub struct Matcher { .. }                // Matcher::new(index: Arc<ReferenceIndex>); matches(&Clues) -> (MatchState, Vec<KnownId>)
pub struct MergePolicy { .. }            // order(field) -> &[ProviderId]
pub struct Merger { .. }                 // merge(records: &[MetadataRecord], policy) -> MergedMetadata
pub struct GenreTree { .. }              // all(), parent(), name_key()
pub struct GenreMapper { .. }            // map(labels: &[String]) -> (Option<GenreId>, Vec<GenreId>)
pub struct Providers;                    // Providers::all(http: Arc<dyn Http>, install: &Path) -> Vec<Arc<dyn Provider>>

// arl-platform
pub struct VolumeInfo { pub mount: PathBuf, pub label: String, pub file_system: String, pub serial: Option<String>,
                        pub capacity: u64, pub free: u64, pub read_only: bool, pub removable: bool }
pub struct AppPaths { pub config: PathBuf, pub data: PathBuf, pub cache: PathBuf, pub log: PathBuf }
pub struct Capabilities { pub open_web_address: bool, pub power: bool, pub kiosk: bool, pub eject: bool }
pub trait Platform: Send + Sync {
    fn paths(&self, portable_home: Option<&Path>) -> AppPaths;
    fn capabilities(&self) -> Capabilities;
    fn volumes(&self) -> Vec<VolumeInfo>;
    fn mount_new_volumes(&self) -> Result<(), PlatformError>;   // kiosk systems; default: nothing
    fn eject(&self, mount: &Path) -> Result<(), PlatformError>;
    fn rom_folders(&self) -> Vec<PathBuf>;
    fn open_web_address(&self, address: &str) -> Result<(), PlatformError>;
    fn power(&self, action: PowerAction) -> Result<(), PlatformError>;
    fn memory_mb(&self) -> u32;
}
pub enum VolumeEvent { Added(VolumeInfo), Removed(PathBuf), Changed(VolumeInfo) }
pub struct Platforms;                    // Platforms::native() -> Arc<dyn Platform>

// arl-emulator
pub struct LaunchPlan { pub game: GameId, pub variant: VariantId, pub machine: Machine, pub roms: Vec<PathBuf>, pub rom_folder: PathBuf,
                        pub media: LaunchMedia, pub overrides: Vec<(String, String)>, pub saves: SaveFolders,
                        pub needs_whdload: bool, pub amiga_drawer: Option<PathBuf> }
pub enum LaunchMedia { Whdload(PathBuf), Floppies { drives: Vec<PathBuf>, swapper: Vec<PathBuf> }, Cd { image: PathBuf, system: AmigaModel }, HardFile(PathBuf) }
pub struct CommandLine { pub program: PathBuf, pub arguments: Vec<OsString>, pub environment: Vec<(String, OsString)> }
pub enum RunOutcome { Normal { play_time: Duration }, DidNotStart { reason: StartFailure, log: Vec<String> }, Crashed { log: Vec<String> } }
pub enum WhdloadState { Unknown, Missing, Fetching(Option<f32>), Ready, Failed(WhdloadFailure) }
pub trait Emulator: Send + Sync {
    fn probe(&self) -> Result<EmulatorInfo, EmulatorError>;
    fn whdload_state(&self) -> WhdloadState;
    fn fetch_whdload(&self, progress: &dyn Fn(Option<f32>)) -> Result<(), WhdloadFailure>;
    fn command(&self, plan: &LaunchPlan) -> CommandLine;
    /// Starts the program and waits for its end.
    fn run(&self, command: &CommandLine) -> RunOutcome;
    /// Asks a running emulator to quit.
    fn stop(&self);
}
```

## F. `arl-core`

```rust
pub struct Environment { pub platform: Arc<dyn Platform>, pub paths: AppPaths, pub install: Install, pub http: Arc<dyn Http>,
                         pub emulator: Arc<dyn Emulator>, pub clock: Arc<dyn Clock>, pub database: DatabasePlace, pub device: DeviceProfile }
impl Environment { pub fn native(arguments: &Arguments) -> Environment; pub fn for_tests(home: &Path) -> Environment; }

/// What every service gets. Built once in App::new.
pub struct Context { pub jobs: Rc<Jobs>, pub turn: Rc<Turn>, pub notices: Rc<Notices>, pub settings: Rc<Settings>,
                     pub library: Rc<Library>, pub roms: Rc<RomSet>, pub db: Db, pub environment: Environment }

// jobs/
pub trait Task: Send + 'static {
    type Update: Send + 'static;
    type Done: Send + 'static;
    fn run(self: Box<Self>, ctx: &TaskContext<Self::Update>) -> Self::Done;
}
pub struct TaskContext<U> { .. }
impl<U: Send + 'static> TaskContext<U> {
    pub fn checkpoint(&self) -> Result<(), Cancelled>;       // waits while paused
    pub fn progress(&self, done: u64, total: Option<u64>);
    pub fn send(&self, update: U);
    pub fn waiting(&self, reason: Option<WaitReason>);
}
pub enum Lane { Disk(SourceId), Net(String), Cpu, Db, Emulator }
pub enum Priority { Interactive, Normal, Background }
pub struct JobSpec { pub kind: JobKind, pub subject: JobSubject, pub lane: Lane, pub priority: Priority,
                     pub visible: bool, pub can_pause: bool, pub can_cancel: bool }
pub enum JobKind { Scan, Hash, RomSearch, OnlineList, Metadata, Download, WhdloadFetch, StickPrep, Internal }
pub enum JobEnd<D> { Done(D), Cancelled, Panicked(String) }
observable! {
    pub struct Job: JobChange {
        id: JobId,
        kind: JobKind,
        subject: JobSubject,
        progress: Progress              => Progress,         // done, total or unknown
        state: JobState                 => State,
        can_pause: bool,
        can_cancel: bool,
    }
}
impl Job { pub fn pause(&self); pub fn resume(&self); pub fn cancel(&self); }
pub enum JobState { Queued, Running, Paused, Waiting(WaitReason), Done, Failed(JobFailure), Cancelled }
pub enum WaitReason { Offline, AskingSlowly, Queue }
pub struct Jobs { .. }
impl Jobs {
    pub fn start<T: Task>(&self, spec: JobSpec, task: T,
                          on_update: impl FnMut(T::Update) + 'static,
                          on_done: impl FnOnce(JobEnd<T::Done>) + 'static) -> Rc<Job>;
    pub fn running(&self) -> &Rc<ObservableVec<Rc<Job>>>;
    pub fn history(&self) -> &Rc<ObservableVec<Rc<Job>>>;
    pub fn summary(&self) -> &Value<JobSummary>;             // the most important job, the number of jobs
    pub fn pump(&self, budget: Duration) -> bool;
}
/// Posts closures to the Db lane; `then` runs on the main thread.
pub struct Db { .. }
impl Db {
    pub fn read<R: Send + 'static>(&self, query: impl FnOnce(&CacheDb) -> Result<R, StoreError> + Send + 'static,
                                   then: impl FnOnce(Result<R, StoreError>) + 'static);
    pub fn write(&self, change: impl FnOnce(&mut CacheDb) -> Result<(), StoreError> + Send + 'static);
}

// services: main-thread halves
impl Sources {
    pub fn list(&self) -> &Rc<ObservableVec<Rc<Source>>>;
    pub fn eject(&self, source: &Rc<Source>) -> Result<(), EjectRefusal>;
    pub fn rescan(&self, source: &Rc<Source>);
    pub fn set_download_target(&self, source: &Rc<Source>);
    pub fn download_target(&self) -> Option<Rc<Source>>;
}
pub enum EjectRefusal { Busy(JobKind), NotEjectable, Failed(String) }

impl Roms {
    pub fn set(&self) -> &Rc<RomSet>;
    pub fn scanning(&self) -> &Value<bool>;
    pub fn check_again(&self);
    pub const SHOP_ADDRESS: &'static str;
    pub const FOLDER_NAME: &'static str;                     // "Kickstarts"
}

impl Metadata {
    pub fn details(&self, game: &Rc<Game>) -> Rc<Details>;
    pub fn want_covers(&self, games: &[Rc<Game>]);
    pub fn estimate(&self, scope: &Scope) -> RefetchEstimate;   // games, seconds
    pub fn refetch(&self, scope: Scope) -> Rc<Job>;
    pub fn unsure(&self) -> Rc<dyn List<Rc<Game>>>;
    pub fn candidates_for(&self, game: &Rc<Game>, text: &str, then: impl FnOnce(Vec<Candidate>) + 'static);
    pub fn choose(&self, game: &Rc<Game>, known: &KnownId);
    pub fn none_of_these(&self, game: &Rc<Game>);
}
pub enum Scope { Game(Rc<Game>), View(Rc<LibraryView>), All }

impl Online { pub fn update_lists(&self); pub fn update(&self, source: &Rc<Source>); }

observable! {
    pub struct Download: DownloadChange {
        game: Rc<Game>,
        target: Rc<Source>,
        bytes_total: Option<u64>,
        phase: DownloadPhase            => Phase,
        bytes_done: u64                 => BytesDone,
        failure: Option<DownloadFailure> => Failure,
        technical: Option<Arc<str>>      => Technical,
    }
}
impl Downloads {
    pub fn list(&self) -> &Rc<ObservableVec<Rc<Download>>>;
    pub fn of(&self, game: &Rc<Game>) -> Option<Rc<Download>>;
    pub fn start(&self, game: &Rc<Game>) -> Rc<Download>;
    pub fn cancel(&self, download: &Rc<Download>);
    pub fn retry(&self, download: &Rc<Download>);
    pub fn dismiss(&self, download: &Rc<Download>);
    pub fn delete_files(&self, game: &Rc<Game>);
}

pub enum LaunchCheck { Ok, RomMissing { needed: Vec<Kickstart>, found: Vec<Kickstart> }, FilesUnreachable, NoSpace { needed: u64, free: u64 } }
pub enum LaunchPhase { Preparing(Step, Option<f32>), ReadyForDisplay, Running, Ended(LaunchOutcome) }
pub enum Step { Unpacking, GettingWhdload, Starting }
pub enum LaunchOutcome { Normal { play_time: Duration }, DidNotStart { reason: StartFailure, log: Rc<[String]> }, Crashed { log: Rc<[String]> }, Cancelled }
pub struct Hints { pub quit_chord: (PadButton, PadButton), pub quit_key: &'static str, pub disk_swap: Option<(PadButton, PadButton)> }
impl Launcher {
    pub fn check(&self, game: &Rc<Game>) -> LaunchCheck;
    pub fn play(&self, game: &Rc<Game>) -> Rc<Launch>;
    pub fn current(&self) -> &Value<Option<Rc<Launch>>>;
    pub fn whdload(&self) -> &Value<WhdloadState>;
    pub fn fetch_whdload(&self);
}
impl Launch {
    pub fn game(&self) -> &Rc<Game>;
    pub fn phase(&self) -> &Value<LaunchPhase>;
    pub fn hints(&self) -> Hints;
    pub fn cancel(&self);
    /// The UI has given up the display; the emulator may start.
    pub fn display_released(&self);
}

pub struct Setting<T> { .. }             // key(), value() -> &Value<T>, set(T), allowed() -> Vec<T>
pub trait AnySetting { fn key(&self) -> &'static str; fn get(&self) -> SettingText; fn allowed(&self) -> Vec<SettingText>; fn set(&self, value: &SettingText); }
pub struct Settings { pub library: LibrarySettings, pub online: OnlineSettings, pub emulation: EmulationSettings,
                      pub controllers: ControllerSettings, pub screen: ScreenSettings, pub system: SystemSettings }
impl Settings { pub fn all(&self) -> Vec<&dyn AnySetting>; }

pub struct Session { .. }                // browser() -> BrowserState, focused() -> Option<(EntryId, TitleKey)>, set_focused(..),
                                         // ui_state() -> serde_json::Value, set_ui_state(..)

pub struct Notice { pub kind: NoticeKind, pub technical: Option<Arc<str>>, pub actions: Vec<NoticeAction> }
observable! {
    pub struct Prompt: PromptChange {
        kind: PromptKind,                                    // ChooseDownloadTarget(Vec<Rc<Source>>), RebuildDatabase
        answered: bool                  => Answered,
    }
}
impl Prompt { pub fn answer(&self, choice: PromptChoice); }
impl Notices { pub fn events(&self) -> &Notifier<Notice>; pub fn prompts(&self) -> &Rc<ObservableVec<Rc<Prompt>>>; }

pub struct PrepPlan { pub copy: Vec<Rc<Game>>, pub convert: Vec<Rc<Game>>, pub impossible: Vec<(Rc<Game>, PrepObstacle)>, pub needed: u64, pub free: u64 }
impl StickPrep {
    pub fn plan(&self, target: &Rc<Source>, then: impl FnOnce(PrepPlan) + 'static);
    pub fn start(&self, plan: PrepPlan) -> Rc<Job>;
    pub fn result(&self) -> &Value<Option<Rc<PrepResult>>>;
}
```

## G. `arl-ui`

`Display` and `DisplaySeed` are in `architecture.md` 6.8.

```rust
pub struct Bitmap { pub width: u32, pub height: u32, pub pixels: Vec<u8> }   // RGBA, premultiplied; defined in arl-media
pub struct Quad { pub texture: TextureId, pub source: PixelRect, pub target: PixelRect, pub opacity: f32, pub tint: Colour }
pub enum Sampling { Nearest, Linear }
pub enum InputEvent { Key { key: Key, down: bool, repeat: bool }, Text(String), PadButton { pad: PadId, button: PadButton, down: bool },
                      PadAxis { pad: PadId, axis: PadAxis, value: f32 }, PadAdded(GamepadInfo), PadRemoved(PadId),
                      Pointer { x: f32, y: f32 }, Click { button: MouseButton, down: bool }, Wheel(f32), Resized, Woken, Quit }
pub enum Action { Up, Down, Left, Right, Accept, Back, View, Search, PreviousSection, NextSection, Home, Menu,
                  PageUp, PageDown, First, Last, Favourite, Help, Fullscreen, Quit, Text(char), Point(f32, f32), Click, Wheel(i32) }

pub struct Scene { .. }
impl Scene {
    pub fn add(&mut self, parent: NodeId, kind: NodeKind) -> NodeId;
    pub fn remove(&mut self, node: NodeId);                  // with its children
    pub fn node(&mut self, node: NodeId) -> &mut Node;       // marks the scene dirty
    pub fn draw(&mut self, display: &mut dyn Display);
}
pub enum NodeKind { Group, Image(ImageNode), NinePatch(NinePatchNode), Text(TextNode), Rect(Colour) }
pub enum Property { X, Y, Scale, Opacity, Colour }

pub struct Ui { /* scene, animator, textures, media pool, fonts, input mapper, theme, texts, app */ }
pub trait Widget {
    fn root(&self) -> NodeId;
    fn update(&mut self, ui: &mut Ui) {}
    fn act(&mut self, action: &Action, ui: &mut Ui) -> Handled { Handled::No }
    fn focus(&mut self, direction: Direction, ui: &mut Ui) -> FocusMove { FocusMove::Edge }
}
pub enum Transition { Stay, Push(Box<dyn Screen>), Pop, Replace(Box<dyn Screen>), Open(Box<dyn Overlay>), Close }
pub trait Screen {
    fn enter(&mut self, ui: &mut Ui);
    fn leave(&mut self, ui: &mut Ui);
    fn update(&mut self, ui: &mut Ui);
    fn act(&mut self, action: &Action, ui: &mut Ui) -> Transition;
    fn hints(&self) -> Vec<Hint>;
}

pub struct ImageRequest { pub source: ImageSource, pub recipe: Recipe, pub priority: Priority }
pub enum ImageSource { File { path: Arc<Path>, version: u32 }, Generated { title: Arc<str>, image: Option<Arc<Path>> }, Qr(Arc<str>) }
pub enum Recipe { Thumb(ThumbSize), Backdrop, Fit { width: u32, height: u32 }, Page { width: u32 } }
pub enum ThumbSize { S160, S240, S480 }
/// Dropping the handle cancels a request that has not started.
pub struct ImageHandle { .. }            // state() -> Loading | Ready(TextureId, ambient colour) | Failed
pub enum DeviceClass { Small, Standard, Large }
```

## H. Database tables (`arl-store::db`)

One `schema_version` in table `meta`. A different version, or a failed integrity check, deletes the file and rebuilds.

| Table | Key | Columns (outline) |
|---|---|---|
| `meta` | `key` | `value` |
| `source` | `id` | kind, stick id, label, serial, last seen, ticked, download target, last scan |
| `file` | `source`, `path_folded` | path, size, mtime, file type, sha1, crc32, scanned at |
| `game` | `id` | key (text form of `GameKey`), all stored `Game` properties, cover path and version, metadata state, match (JSON), chosen variant, user data (favourite, last played, play count, added) |
| `variant` | `id` | game, source, folder, format, media (JSON), parsed name (JSON), languages, size, licence, clues (JSON), settings layers (JSON) |
| `variant_file` | `variant`, `source`, `path_folded` | to find the variants a changed or vanished file belongs to |
| `metadata_record` | `game_key`, `provider` | fetched at, record (JSON) |
| `details` | `game` | merged full form (JSON) |
| `online_entry` | `source`, `entry` | catalog entry (JSON), updated at, seen in list |
| `online_list` | `source` | list state (JSON), fetched at |
| `known_game`, `known_alias` | `id`; `kind`, `value` | the reference index: titles, years, external ids; aliases (hash, slave name, title keys) → known game |
| `rom` | `path` | source, crc32, sha1, version, revision, role, encoded |
| `job_history` | `id` | kind, subject, state, ended at |

## I. Files on a stick

```
<stick>/
  .arl/stick.json                  { "format": 1, "id": "<uuid>", "created": <seconds>, "serial": "<fs serial>", "label": "<label>" }
  .arl/tmp/                        downloads in progress
  .arl/cache/                      regenerable: extracted files, media of read-only neighbours
  .arl/saves/whdload/              WHDBOOT_SAVE_DATA
  .arl/saves/states/, screenshots/ Amiberry's save states and screenshots
  .arl/emulator/conf/              per-game .uae files the user saved in Amiberry
  .arl/library.sqlite              only when the device has no writable storage
  Kickstarts/                      the user's ROM files
  Amiga/<Title (Year)>/            downloaded games: files as downloaded, metadata.pegasus.txt, media/
  <any folder>/metadata.pegasus.txt, media/<basename>/     for games the user placed
  ARL/catalog/                     stick catalog for route B
```

Pegasus keys written by ARL beside the standard ones (`game`, `sort-by`, `file`/`files`, `developer`, `publisher`, `genre`, `tag`, `players`, `release`, `rating`, `description`, `assets.*`):

| Key | Content |
|---|---|
| `x-arl-id-<site>` | ids: `hol`, `lemon`, `wikidata`, `whdload`, `amigavision`, `openretro` |
| `x-arl-match` | method and score |
| `x-arl-sha1` | `<file>=<sha1>` per file, taken before the first start |
| `x-arl-genre`, `x-arl-genre-source` | genre id; raw labels per provider |
| `x-arl-emu`, `x-arl-emu-user` | settings from databases and guesses; the user's overrides |
| `x-arl-controls`, `x-arl-review`, `x-arl-video`, `x-arl-link` | one line per item |
| `x-arl-source` | provider per field |
| `x-arl-written` | files ARL wrote for the game, relative to the folder; deleted with the game (K.64) |
| `x-arl-fetched` | date of the metadata fetch |
| `x-arl-favourite`, `x-arl-played`, `x-arl-last-played`, `x-arl-added`, `x-arl-chosen` | user data |
| `x-arl-online` | source key and entry id for downloaded games |

### Stick catalog, version 1

All integers big-endian. Strings: ISO-8859-1, NUL-terminated, in `strings.dat`, addressed by byte offset (offset 0 is the empty string). Characters outside ISO-8859-1 are transliterated or replaced by `?`.

`catalog.hdr` (32 bytes):

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | magic `ARLC` |
| 4 | 2 | major version = 1 |
| 6 | 2 | minor version = 0 |
| 8 | 4 | number of games |
| 12 | 4 | number of categories |
| 16 | 4 | size of `strings.dat` |
| 20 | 4 | created, seconds since 1978-01-01 |
| 24 | 2 | size of one game record = 40 |
| 26 | 2 | size of one category record = 20 |
| 28 | 4 | reserved, 0 |

`games.dat`: game records sorted by sort title.

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | id |
| 4 | 4 | title (string offset) |
| 8 | 4 | sort title |
| 12 | 4 | path, relative to the stick root, `/`-separated: the `.lha`, the `.m3u`, the single image, or the drawer |
| 16 | 4 | launch arguments (slave name and options for WHDLoad drawers; else empty) |
| 20 | 4 | cover file name in `covers/` (empty = none) |
| 24 | 2 | year (0 = unknown) |
| 26 | 1 | kind: 0 game, 1 application, 2 demo, 3 disk magazine |
| 27 | 1 | format: 0 WHDLoad archive, 1 WHDLoad drawer, 2 floppy playlist, 3 single floppy image, 4 CD image, 5 hard file |
| 28 | 1 | chipset: 0 OCS, 1 ECS, 2 AGA |
| 29 | 1 | model: 0 A500, 1 A500+, 2 A600, 3 A1200, 4 A4000, 5 CD32, 6 CDTV |
| 30 | 1 | players (0 = unknown) |
| 31 | 1 | number of disks |
| 32 | 2 | index of the primary genre in `cats.dat` (0xFFFF = none) |
| 34 | 2 | flags: bit 0 NTSC, bit 1 favourite, bit 2 CD32 pad, bit 3 mouse |
| 36 | 4 | reserved, 0 |

`cats.dat`: category records, parents before children.

| Offset | Size | Field |
|---|---|---|
| 0 | 2 | parent index (0xFFFF = top) |
| 2 | 2 | tree: 0 genres, 1 folders, 2 years, 3 publishers |
| 4 | 4 | name (string offset) |
| 8 | 4 | index of the first entry in `catgames.dat` |
| 12 | 4 | number of entries |
| 16 | 4 | reserved, 0 |

`catgames.dat`: 4-byte game indexes (into `games.dat`), grouped by category. `covers/<id>.iff`: ILBM, 144×180, 8 bitplanes with its own palette.

## J. `device.json` (route A)

Read by `arl-app` when the file is next to the executable; every key is optional.

```json
{ "format": 1,
  "display": "sdl2",                      "sdl_library": "/usr/lib/libSDL2-2.0.so.0",
  "emulator": "amiberry-lite",            "emulator_command": "/mnt/ARL/emulator/amiberry",
  "device_class": "small",                "kiosk": true }
```

## K. Deviations found while implementing

(T00 and later tasks list here where the compiled code differs from this appendix, with the reason.)

### K.1 T00: rules of the stubs

| Rule | Detail |
|---|---|
| Bodies | Constructors that only assemble fields work; so do getters that return a field and default methods given in this appendix. Everything else is `todo!()`, also factories whose work is the owning task's logic (`App::new`, `Browser::new`, `Visibility::new`, `Filters::new`, `Search::new`, view constructors, `CacheDb::open`, `Environment::native`/`for_tests`, `Platforms::native`, `OnlineSources::all`, `Providers::all`, `Recognisers::all`, `Containers::open`, `Install::locate`, `Ui::new`) |
| Stub files | Start with `#![allow(unused_variables, dead_code)]` and a comment; the owning task removes both lines when it writes the bodies |
| Types not in this appendix | Files of implementors and helpers that this appendix does not declare (online clients, providers, inspectors, grouping, builders of `arl-testkit`, widgets, screens) hold only a `//!` line naming the task; the task designs the types |
| Modules | Every module is `pub mod`; the appendix types are also re-exported at the crate root (`arl-model` and `arl-observable` by glob), so tasks rarely need to touch a `lib.rs` |
| Cargo lints | `unused_dependencies` and `unused_workspace_dependencies` are `allow` in `[workspace.lints.cargo]` while stubs do not use their dependencies; set them back to `warn` when all crates are implemented |
| Not created | `arl-e2e` (T32), `arl-display-sdl2` (T61). `arl-display-sdl3` has no `sdl3` dependency yet (T17) |

### K.2 T00: deviations and decisions

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `observable!` | `title: Arc<str> => Title` | `title / set_title: Arc<str> => Title`; optional `private { field: Type, .. }` block for fields without accessors | `macro_rules` cannot build `set_title` from `title` (`${concat}` is unstable); `Game::variants`, `Variant::settings`, `Prompt`'s continuation need private fields |
| `observable!` | fixed field getter `-> Type` | fixed fields: `fn id(&self) -> &GameId`; changeable: `fn title(&self) -> Arc<str>` | Fixed fields such as `Media` and `ParsedName` are not cheap to clone |
| `observable!` | – | Changeable fields are `Prop<T>` (new, in `object.rs`); the struct has a field `changed: Notifier<Change>`; the hand-written constructor fills both. Generated: `PartialEq`, `Eq`, `Hash` by identity (equal to "by id": one object per id), `Debug` | Constructors in the object's module stay independent of how `Prop` stores the value |
| `arl-observable` | – | `List::is_empty`; `ObservableMap::new() -> Self` (embedded in `Grouped`), keys in insertion order; trait `ListExt` for `filtered`, `sorted`, `mapped`, `concat`, `grouped` on `Rc<L: List>` and `Rc<dyn List<T>>`; views take `Rc<dyn List<T>>`; `TurnKey::new(owner, part)` | Needed to compile the described API |
| `PadButton` | used by `Hints` and `InputEvent` | `arl-model` `value/input.rs`; `arl-ui` re-exports it | `arl-core` cannot depend on `arl-ui` |
| `GameRow`, `VariantRow` | outline | Fields in `value/record.rs`: the stored `Game` properties with `chosen: Option<VariantId>`; the `Variant` fields with `hashes_known`, `embedded_ids`, `settings` (layers) | T15 needs them before T11 |
| Model objects | – | `Game::new(GameRow)`, `Variant::new(VariantRow)` (crate-private; availability starts `Local`), `Details::new(GameId)`, `DetailsState`, `Source::new(id, kind, name, root, licence)`, `RomSet::new()`, `EmulatorSettings::new(layers)` and `layers()` for storing, `MetadataRecord::new(provider, fetched)`, `RelPath::new`/`as_str` (serde as text; equal and hashed by the folded form) | Constructors |
| `SourceFailure` | not defined | `Unreadable(Arc<str>)`, `ListFailed(Arc<str>)` | Technical text inside the variant |
| `Library` | – | `sources() -> &Rc<ObservableVec<Rc<Source>>>`; `Sources::list()` returns the same list | 3.1: the library holds games and sources; `Visibility` reads the ticks from it |
| `CategoryTree` | `id(), name_key(), icon()` | `id() -> TreeId`; no `name_key`, `icon` | The UI takes name and icon from `TreeId`; the logic has no words |
| Browsing values | not defined | `CategoryName` (Tree, Genre, Decade, Year, Players, Model, Control, Language, Kind, Text), `CategoryPath(Vec<(CategoryId, CategoryName)>)`, `Category::new(id, name, parent, has_all)`, `FilterId` (12 filters; source ticks are `Source::ticked`, not a filter), `FacetValue`, `FilterValue::new`, `BrowserState { tree, path, show_online, filters, sorts }` with `Default` | Types the signatures name. Year "from/to" is left to T49 |
| Browsing objects | – | `Browser::new(library, turn)`, `Visibility::new(sources, filters)`, `Filters::new(library)`, `Search::new(library)`; identity `PartialEq` and `Debug` for `CategoryTree`, `Category`, `LibraryView`, `Filter` | Lists of these need `PartialEq` |
| `arl-formats` | – | `ByteSource::is_empty`; `Limits { depth, entries, entry_size }` (default 3, 100,000, 4 GiB); `Listing { folder, container, entries }`, `ListingEntry { file, file_type, head }`; `Claims::new(len)`, `claim`, `is_claimed` | Types the signatures name |
| `arl-net` | – | `Request::new(address)`; `SystemClock`, `FakeClock::new(now)`, `advance`; `RateLimited::new(inner, clock, waiting: Fn(host, wait))`; `Cached::new(inner, folder)`; `ReplayHttp::new(folder)` | Constructors |
| `arl-net` TLS | `ureq` (rustls, ring) | `ureq` features `rustls-no-provider`, `rustls-webpki-roots`, `gzip`; `rustls` (feature `ring`) is a direct dependency; `UreqHttp::new` sets the ring provider | `ureq`'s `rustls` feature brings `aws-lc-rs`. rustls deprecates its ring provider since 0.23.48 (no post-quantum key exchange): allowed with a comment; T04 may revisit |
| `arl-online` | – | `ListState { fetched, marker: Option<String> }`; `serde` added for its derive | Stored as JSON |
| `arl-metadata` | – | `ProviderError` (Http, Format, Cancelled, Io); `Provider::image` default implemented (download with cancel check, or copy of a local file); `ReferenceIndex` lookups return `Option<&KnownGame>` or `Vec<&KnownGame>`, no constructor yet (T40); `MetadataField`, `MergePolicy::new(orders)`/`standard()`, `Merger::new(Arc<GenreMapper>)`, `MergedMetadata` fields; `GenreTree::from_json`, `GenreMapper::new(Arc<GenreTree>)` | Types the signatures name |
| `arl-store` | – | `StoreError` (in `error.rs`) holds `String`s, is `Clone`, maps `io::Error`, `rusqlite::Error`, `serde_json::Error`; `CacheDb::open(path)`, `open_in_memory()` | Errors cross the database lane |
| `arl-emulator` | – | `EmulatorInfo { name, version, program }`; `StartFailure` (NotLaunched, RomRejected, MediaUnreadable, WhdloadMissing, EndedEarly); `WhdloadFailure` (Offline, DownloadFailed, NotWritable); `SaveFolders { whdload, states, screenshots, configs }`; `Amiberry::new(program, home)`, `FakeEmulator::new()` | Types the signatures name |
| `arl-platform` | – | `PowerAction { ShutDown, Restart }`, `PlatformError { NotSupported, Busy, Failed }`, `AppPaths::portable(home)`, `FakePlatform::new(home)` with `set_volumes`, `set_rom_folders` | Types the signatures name |
| `DeviceClass` | in `arl-ui` | in `arl-core` (`context.rs`); `arl-ui` re-exports it | Core sizes lanes and the extraction cache by it |
| `Environment` | `Arguments`, `Install`, `DatabasePlace`, `DeviceProfile` not defined | In `arl-core`: `Arguments { home, install, device }` (filled by `arl-app`), `DeviceProfile` (`device.json`, with `DisplayBackend`, `EmulatorKind`), `DatabasePlace { File, FirstWritableStick, Memory }`, `Install { root, data }`, `Install::at(root)`, `Install::locate(root: Option<&Path>) -> Install`. `Environment` and `Context` are `Clone`; services keep a clone of the `Context` | `Environment::native` takes them; core cannot depend on `arl-app` |
| `Jobs` | – | `Jobs::new(DeviceClass)`, `wait(timeout)`, `set_waker(waker)` (`App::wait`, `App::set_waker` use them); `JobId(u64)`, `JobSubject` (Source, Game, Games, Nothing), `Progress { done, total }`, `JobFailure` (Offline, StorageFull, ReadOnly, Damaged, Failed, Internal), `JobSummary { top, count }`; `Db::new(&jobs)` | Types the signatures name |
| `Notices` | – | `Notices::new()`; `NoticeKind::Thea1200Roms` added; `NoticeAction` (ShowGame, RetryDownload, ShowActivity, GetRoms); `Prompt::new(kind, then)`; `PromptChoice` (Target, Rebuild, Cancel) | 4.10 asks for the one-time THEA1200 notice |
| `Settings` | groups not detailed | `Setting::new(key, value, allowed)` (empty `allowed` = open range); group fields per `ux.md` 2.9; enums `ListUpdates`, `Picture`, `ConfirmButton`, `Motion`; `SettingText(Arc<str>)`; `Settings::new(&AppPaths)` gives the defaults. `AnySetting` for `Setting<T>` is left to T20 | A text form per value type is T20's design |
| `Session` | – | `Session::new()`, `set_browser(state)` added | Memento needs a setter |
| `App` | – | `Startup` (OpeningDatabase, LoadingLibrary, Ready, DatabaseDamaged), `Network` (Online, Offline) | 5.1 |
| `Launch` | – | Identity `PartialEq` | `Value<Option<Rc<Launch>>>` |
| `StickPrep` | – | `PrepObstacle` (OnlineOnly, UnsupportedImage, EncryptedDms, Unreadable), `PrepResult { copied, converted, failed }` | Types the signatures name |
| Images | `Recipe`, `ThumbSize` in `arl-ui` | in `arl-media` (`thumb.rs`), with `Bitmap` and `Colour`; `arl-ui` re-exports them | `arl-media` composes thumbnails and cannot depend on `arl-ui` |
| `ImageRequest` | `priority: Priority` | `priority: ImagePriority { Visible, Near }`; `ImageState { Loading, Ready(TextureId, Colour), Failed }` | Not the job `Priority` of `arl-core` |
| Display types | not defined | `DisplayInfo`, `DisplayError` (Unavailable, Failed), `TextureId(u32)`, `SoundId(u32)`, `PixelRect` (f32), `Key`, `PadId(u32)`, `PadAxis`, `GamepadInfo`, `MouseButton`; `HeadlessDisplay::new(w, h)`, `add_input`, `drawn`; `HeadlessSeed` | Types the signatures name |
| Scene | – | `Scene::new()`, `root()`, `dirty()`; `Node` with public geometry fields; `ImageNode`, `NinePatchNode`, `TextNode` | 6.2 |
| Screens, widgets | `Overlay`, `Hint`, `Handled`, `Direction`, `FocusMove` not defined | `Overlay` has the methods of `Screen`; `Hint { action, label: &'static str }`; `Handled { Yes, No }`; `FocusMove { Moved, Edge }` | Types the signatures name |
| `Ui` | fields only | Accessors `app()`, `scene()`, `animator()`, `textures()`, `media()`, `fonts()`, `texts()`; `Ui::new(app, display)`, `run()`. `Animator`, `TextureCache`, `MediaPool`, `InputMapper`, `Texts`, `FontSet` are empty placeholders until T07, T08, T18 | Widgets of T25 and T26 can rely on the accessors |

### K.3 T05: `arl-platform`

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `AppPaths` | `portable(home)` | Also `linux(home, var)`, `windows(home, var)`, `macos(home)` (`var` reads an environment variable) and `portable_home(home, program) -> Option<PathBuf>`: `--home`/`ARL_HOME` if given, else the executable's folder when it holds `arl.portable` | The paths of all three OSes are tested on any OS; `Environment::native` (T20) finds the portable home with `portable_home` and passes it to `Platform::paths` |
| `VolumeInfo` | – | `is_same_volume(&other)`: equal but for `free` and `read_only`; `label` is empty when the file system has none | The watcher reports `Changed` for the same volume, `Removed` + `Added` for another stick at the same mount point |
| Watcher | "a watcher thread" | `VolumeList::update(volumes) -> Vec<VolumeEvent>` (removals first; the first list adds all), `VolumeWatcher::start(platform, interval, send: FnMut(VolumeEvent) + Send)` with `VolumeWatcher::INTERVAL` (1.5 s); dropping the watcher ends its thread | The caller (T20 or the sources service) forwards the events to the main thread and wakes it |
| Implementors | – | Unit structs `LinuxPlatform`, `WindowsPlatform`, `MacPlatform`; `linux::Mount::list(table)` (public, for T58's eject) | – |
| `LinuxPlatform` | – | Only block devices mounted below `/media`, `/run/media` or `/mnt`; loop devices and bind mounts (same device again, or a root other than `/`) left out. `removable` = on USB or MMC, or the disk's `removable` flag. `rom_folders`: `rom_path` of Amiberry's `amiberry.conf`, `~/Amiberry/ROMs` and `roms`, those that exist. `capabilities`: only `open_web_address` (`xdg-open`, `http`/`https` only), and only with `DISPLAY` or `WAYLAND_DISPLAY` set; `eject` and `power` give `NotSupported` until T58 | A fixed disk mounted elsewhere (`/data`, `/srv`) must not get a stick marker in its root; eject, power and mounting are T58's |
| `WindowsPlatform`, `MacPlatform` | – | Stubs: real `paths`; no volumes, no ROM folders, no capabilities, `memory_mb` 0, all actions `NotSupported` | T56, T57 |
| `FakePlatform` | `new(home)`, `set_volumes`, `set_rom_folders` | Also `stick(mount, label) -> VolumeInfo` (writable FAT32 stick, serial from the label), `set_capabilities`, `set_memory_mb` (default 4096), records `ejected()`, `web_addresses()`, `power_actions()`; `eject` removes the volume; actions fail with `NotSupported` without their capability (default: all but `kiosk`) | Test double for core and UI tests |

### K.4 T01: observable core

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Notifier` | 2.4: a listener added during a delivery is called from the next event on | Events are numbered; a listener hears the events emitted after it subscribed, also when earlier ones are still queued | What it read when subscribing includes them already; a view built inside a listener would apply them twice |
| `Notifier` | – | `emit_reset(event)`: as `emit`, and each listener skips the events queued before it hears this one. `ObservableVec::replace_all` and `ObservableMap::replace_all` send `Reset` with it; views (T10) must do the same | A listener reads the whole state on `Reset`, which already includes those queued changes |
| `ObservableMap` | `new, get, set, remove, len, keys, values, changed` | `replace_all(entries)` added, emits `Reset` (of a key given twice the later value counts); a replaced key keeps its place | Nothing emitted `MapChange::Reset`; `Grouped` needs it to rebuild |
| `ObservableVec` | – | `replace_all` emits nothing when the items equal the current ones; `move_to(from, to)`: `to` is the item's place afterwards, `from == to` emits nothing, out of bounds panics before anything moves | Fewer rebuilds of views |
| `Turn` | – | A replaced `defer` keeps the place of the first one; work deferred during `flush()` runs in the same flush | The turn ends with all derived data up to date, also when the main loop then waits for input |
| `Notifier` | – | A listener that panics ends the delivery; the remaining queued events go out with the next `emit` | A caught panic does not leave the notifier stuck |

### K.5 T04: HTTP

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `HttpError` | `Offline, Timeout, Status(u16), HostSuspended, Stopped, Io(String)` | adds `Busy { status, retry_after: Option<RetryAfter> }` for 429 and 503; `RetryAfter { Seconds(u64), At(i64) }` with `parse` (seconds or IMF-fixdate) and `wait(now)` | An answer other than 2xx or 304 is an error, and `RateLimited` needs the `Retry-After` of it. `RateLimited` consumes `Busy`; above it callers see the answer, another error or `HostSuspended` |
| `Http` | – | `get` and `download` succeed only on 2xx and 304; `Response::checked` maps the rest (used by `UreqHttp` and `ReplayHttp`); `Request::host`, `Request::header`, `Response::header` (names without case) | Every `Http` behaves alike |
| `download` | – | Writes `<into>.part` and renames it when complete; removes it on any failure or `Stop`; `progress` is asked before each read (first with 0 and the total); `UreqHttp` asks with `Accept-Encoding: identity` | A cancelled or failed download leaves no file; sizes are those of the file |
| `RateLimited` | backs off 2, 4, 8 s … up to 60 min; suspends after three failures | Retries by itself. Failures in a row: 429, 503, other 5xx, timeout; it waits `Retry-After`, else 2 and 4 s; the third failure, or a `Retry-After` beyond 60 min, suspends the host (`HostSuspended`). `Offline` and all other errors are returned at once and are not failures; any other outcome resets the count. One second between the starts of two requests to a host; host names without case and port | With suspension at the third failure, 8 s is never reached. No connection at all is the device's trouble, not the host's, and must not suspend hosts for the session |
| `Cached` | – | `folder` is the cache's own folder (`<cache>/http`), one file per address (FNV-1a name; the file repeats the address); keeps 200 answers that have `ETag` or `Last-Modified`; range requests, requests made conditional by the caller, and downloads pass through | Downloads go to the stick, not the cache |
| `ReplayHttp` | – | `answers.txt` in the folder: `<address> <answer>` per line; the answer is a file (a body, or a whole answer as `curl -i` writes it) or `!offline`, `!timeout`, `!<status>`; matching `If-None-Match`/`If-Modified-Since` give 304, ranges 206; an address not listed is `Io("no recorded answer for …")` | Tests of sources and downloads need failures too; `Cached` over it works |
| `UreqHttp` | – | Timeouts: resolve 15 s, connect 15 s, answer head 30 s, each read 30 s (no limit for a whole body); `get` bodies up to 64 MiB; ureq errors: no host, refused or unreachable, resolve timeout → `Offline`; other timeouts → `Timeout` | Aminet's `INDEX` is 7.3 MB, above ureq's default 10 MB soon |
| TLS | ureq (rustls, ring) | Kept: ring provider with the deprecation allowed | aws-lc-rs needs CMake and NASM per cross target; post-quantum key exchange is not needed for public lists and files. Checked by hand against aminet.net (200, then 304) |

### K.6 T07: text

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `arl-media::text` | `FontSet` placeholder | `FontSet::load(folder) -> Result<FontSet, FontError>` (cheap `Clone`, `Send + Sync`; clones share fonts and glyph cache); `Face { Regular, SemiBold, Title }`; `TextStyle { face, size, line }`, `TextStyle::new`, `scaled(factor)`; `Fit { width, lines, shrink, align }` (default: no wrapping, no line limit); `Align { Start, Centre, End }`; `TextLayout::new(&FontSet, text, style, &Fit)` with `width()`, `height()`, `origin()`, `lines()`, `size()`, `is_cut()`, `rasterise(colour) -> Bitmap`, `draw(&mut Bitmap, x, y, colour)`. Only `FontSet` is re-exported at the crate root | Types the text node of T18 needs |
| Text bitmap | – | Covers the line boxes and all ink; `origin()` is the top-left corner of the first line box in it. Glyphs sit on whole pixels; text is drawn premultiplied in the given colour (white for tinting) | Barlow's ascent plus descent (1.2 em) exceeds the line height of display-xl, -l and -m: descenders would be clipped |
| Memory (6.6) | glyphs and fonts 6 MB | About 20 MB: fontdue keeps every mapped glyph as a flattened outline (9 MB per Inter weight, 1.6 MB for Barlow Condensed); glyph cache 1 MB | fontdue parses all glyphs at load. Not decided: load only Latin, Greek and Cyrillic (45 % of Inter's 2,852 characters) by rewriting the `cmap` at load, or a rasteriser that parses outlines on demand (e.g. `ab_glyph`, not tried) |
| Kerning | – | None | The three fonts have GPOS kerning only; fontdue reads only the `kern` table |
| Font files | – | Inter 4.1 (`extras/ttf/` of the rsms/inter release), Barlow Condensed SemiBold from google/fonts (`ofl/barlowcondensed`, commit cffbc42); licence files `Inter-OFL.txt` and `BarlowCondensed-OFL.txt` beside them | Both SIL OFL 1.1 without Reserved Font Names (checked in the licence files). Each has its own copyright line, so a package ships both files, not one `OFL-1.1.txt` |

### K.7 T02: values and records

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `TitleKey` | derived equality | `PartialEq`, `Eq`, `Hash` by `full` only; `main` and `compact` are lookup forms | "Turrican II - Final Fight" and "Turrican II Final Fight" are one game although their `main` differs |
| `TitleKey::of` | `metadata.md` 2.4 | NFKD is done for Latin letters only (Latin-1 and Latin Extended-A, combining marks dropped); other scripts are only lower-cased. Articles count only as whole words of the text ("LeChuck" keeps "le"). A version token (`v` + digit after a space or `_`) ends the title; trailing disk tokens and the flags `AGA`, `ECS`, `OCS`, `NTSC`, `CDTV`, `CD32` are dropped while words remain | No crate for Unicode normalisation in section 1; "Pinball Fantasies AGA" and "Pinball Fantasies" are versions of one game |
| `GameKey` | – | `Display`: "known:hol:1535", "title:game:1991:turrican 2 final fight" (kind, year or empty, `full`); equal keys give equal text. One-way: restore the key from its JSON | Appendix H stores a text form of the key; JSON of a `TitleKey` also holds `main` and `compact` and is not equal for equal keys |
| `StickId` | `[u8; 16]` | Also `parse(text) -> Option<StickId>` (hyphens optional, any case) and `Display` (lower-case, hyphenated); serde as that text | `stick.json` holds `"id": "<uuid>"` |
| `Language` | `[u8; 2]` | Also `parse(code) -> Option<Language>` (two ASCII letters, any case, stored lower-case) and `Display`; serde as the code ("de") | Readable JSON; codes come from names and files in any case |
| `RelPath::new` | – | Drops leading and trailing `/`; `""` is the root; `parent()` of a top-level name and of the root is the root | One form per path |
| `Media` | – | `files()`: game disks, then save disks. `default_model()`: floppies A500, WHDLoad and hard file A1200, CD its system. `needs_extraction()`: a WHDLoad package, CD or hard file inside any container; a disk inside a container other than one `.zip`, `.7z`, `.lha`, `.lzh` | 4.11; WHDBooter itself falls back to the A1200 when no Kickstart 2.05 is present |
| `FloppySet` | – | `is_complete()`: not empty, disks numbered 0, 1, … without gap up to `total` (or their count); `loaded_together()`: at most 4 disks (DF0–DF3) | – |
| `MachineProfile::machine` | – | Amiberry's `a500:0`, `a500plus:0`, `a600:0`, `a1200:0`, `cd32:0`, `cdtv:0` with compatibility 0, PAL, real floppy speed, mouse and joystick (CD32: CD32 pad in port 1); `A1200Fast` is `a1200:1:4`: 4 MB fast memory, JIT, fastest CPU, compatibility 4. CDTV counts as OCS (it has the ECS Agnus but the OCS Denise) | Checked against Amiberry's `cfgfile.cpp` (`bip_*`, `set_68020_compa`) |
| `MachineProfile::of` | – | CD32 and CDTV keep their profile; A1200 → A1200; A4000 → A1200Fast; any other model with AGA → A1200; A500 with ECS → A500+ | – |
| `arl-model` | `serde` only | Dev-dependency `serde_json` for the JSON round-trip tests | The T02 row asks for JSON round trips |
| Test samples | – | `value/sample.rs` (`#[cfg(test)]`, crate-private): `file`, `disk`, `floppies`, `whdload`, `cd`, `hard_file`, `scanned`, `record` | For the tests of T11 and T22 in this crate |

### K.8 T08: UI base

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `HeadlessDisplay` | `new(w, h)`, `add_input`, `drawn` | `new(w, h)`, `probe() -> HeadlessProbe`; the probe (`Clone`, `Send`) has `add_input(events)`, `drawn() -> Vec<DrawCall>` (since the last `begin`), `quads()`, `frames()`, `polls()`, `textures()` (alive), `played()`, `fullscreen()`, `shown()`, `set_available(bool)` (while false `acquire` fails with `Unavailable`). `DrawCall { Quad, Fill, Clip }`. `poll` blocks like a real display until input, the waker or the wait; `PadAdded`/`PadRemoved` events update `gamepads()`; `release` drops all textures; texture and sound ids stay unique across `acquire` | The display moves into `Ui` as `Box<dyn Display>`; loop tests (T27) add input from other threads and count polls and frames |
| `PixelRect` | – | `intersect(&other)`, `is_empty()` | Nested clips |
| `ImageNode` | `sampling` | No `sampling` | Sampling is chosen at `create_texture`; `Quad` has none |
| `NinePatchNode` | `texture, insets, tint` | Adds `source: PixelRect`; the texture is made at the root's scale, so corners keep their pixel size and grow only with the scales below the root; opposite corners shrink together in a smaller area | The middle parts need the texture's size; atlases |
| `TextNode` | `texture` | `texture, size: (u32, u32)` (texture pixels), `tint`; drawn at its pixel size (times the scales below the root) on whole pixels from the node's position; the node's size serves layout, scale origin and clip | Sharp text; the colour cross-fade of row 17 tints white text (T07 rasterises white for tinting) |
| `Scene` | `add, remove, node, draw` | Also `get(node) -> Option<&Node>` (no dirty mark; `None` after removal), `set_parent(node, parent)` (moves it last among the new siblings; with the same parent it raises the node), `set_background(colour)` (`draw` calls `begin` with it; default black). `add` appends as last child; `remove` of a removed node is ignored; the root's origin is (0, 0) | The focused tile must be raised; widgets read nodes; the root's scale is pixels / 1080 |
| `Node` | public geometry fields | Also `parent()`, `children()`, `colour()`/`set_colour()` (fill of a `Rect`, tint of the others, none for a group). `clip` also clips the node's own content; an empty clip leaves the subtree out, as do `visible == false` and opacity 0 | – |
| `Animator` | `Tween { node, property, from, to, start, duration, curve }`, `Timeline` | `animate(node, Target, Animation)`, `play(Timeline)`, `stop(node)`, `advance(now, &mut Scene)`, `wait(now) -> Option<Duration>` (zero while something moves, else until the next start; none when idle), `set_motion(arl_core::Motion)` (the factory of the profile), `profile()`. `Target { X, Y, Scale, Opacity, Colour }` carries the value. Tweens start at the first `advance` after `play`, so callers need no clock; `from` is read from the node when a tween starts. `Timeline::new().tween(..).then().pause(d).on_end(FnOnce(&mut Scene))`: tweens start at the mark plus their delay; `then` moves the mark to the end so far. A played tween removes the tweens of other timelines on the same node and property, which leave the node at its current value. A timeline ends (and runs its action) after its end time when none of its tweens remains, also when they were replaced. Tweens of removed nodes are dropped | 6.1: `animator.advance(now, scene)`, and the loop's poll wait is the minimum of the timers and `animator.wait(now)` |
| Motion table | 29 rows | `Animation` (68 parts of the rows, e.g. `CategoryOut`, `CategoryIn`) with `timing() -> Timing { delay, duration, curve }`; the delay is the part's start in its row; waits for the user (stays 5 s, after focus rests, 600 ms after the last press) are the widgets'. Parts without a curve in `ux.md` 4: linear for fades, `ENTER`/`EXIT` for movement. Not given there: the path part of row 7 starts with the new grid (120 ms); row 11's close: cover back from 0, grid in from 100 ms; rows 23 and 24 split their time in halves | – |
| `MotionProfile` | Strategy `Full`, `Reduced` | Trait (`timing(animation, property)`, `moves()`) with `FullMotion` (the table) and `ReducedMotion` (opacity and colour: 120 ms linear from 0; position and scale: at once; `moves()` false). "Focus is ring only" is the tile's: it asks `animator.profile().moves()` | – |
| `Curve` | six curves | `Curve` struct with `STANDARD`, `ENTER`, `EXIT`, `OUT_CUBIC`, `OUT_BACK`, `LINEAR` and `Curve::new(x1, y1, x2, y2)`; `at(t)` (Newton, then bisection). Overshoot of `OUT_BACK` is clamped for opacity (0–1) and colour channels | – |
| `arl-ui` root | – | Also re-exports `Animation`, `Animator`, `Curve`, `Target`, `Timeline`, `DrawCall`, `HeadlessProbe` | – |

### K.9 T06: images

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Bitmap` | fields, `new` | Also `filled`, `pixel`, `draw` (source over, clipped), `flatten(under)`, `darken(amount)` (ordered dither), `tint(colour)`, `fade_rows`, `scaled(area, w, h)`, `blur(radius)`, `ambient()`, `round_corners(radius)`, `gradient(height, stops)` (a white strip 1 pixel wide for the fades); `Colour::rgb`, `premultiplied()` | Behaviour of the bitmap; the UI makes its fades and plates with them |
| Decoding | "decode" | `Image::read(bytes)` reads the header only (size after the EXIF rotation; at most 16,384 pixels a side and 192 MiB); `Image::decode(area, width, height, Filter)` decodes and scales in one go in the file's channel layout; `DecodeError` (Unsupported, TooLarge, Damaged); `Area { left, top, width, height }` with `whole` and `centred(w, h, aspect)`; `Filter` (Smooth; Sharp = nearest neighbour when enlarging) | A recipe sees the size before decoding and asks only for the part and size it shows |
| Recipes | `Recipe`, `ThumbSize` | `Recipe::make(image) -> Result<Thumb, DecodeError>`, `Thumb { bitmap, ambient }`; thumbnails and backdrops are opaque (transparency over `surface`); `Recipe::mask(&mut bitmap)` adds the rounded corners of `Thumb` after the file is written or read; `Recipe::VERSION` for the cache key; `CoverFit::of(w, h)` (Fill, Whole); `ThumbSize::width`, `height`, `scale` (pixels per design unit) | 6.6: the file is a JPEG without alpha, the mask comes after decoding |
| Generated covers | `ImageSource::Generated` | `ThumbSize::generated(screenshot: Option<Image>, title, &FontSet)`: plate `#343848` → `surface`, frame 10 units in (radius 3, 1.5 wide, `#70758A` at 60 %), title in display-m `text` centred, 172 units and 4 lines; with a screenshot it fills the upper 60 % (4:3), the title 192 units and 2 lines below | Plate, frame and title box from `library.svg`; one call for the media pool |
| Shapes | rounded mask, glow, gradient | `Shape` (Fill, Ring(width), Glow(spread)) with `draw(w, h, radius) -> Bitmap` and `nine_patch(radius) -> NinePatch { bitmap, insets: [u32; 4] }`; white with alpha, sizes in pixels. Glow falls off as (1 − d/spread)² | One signed distance for all shapes; the UI makes them at the display scale and tints them |
| Thumbnail file | 8-byte header and a JPEG | `Thumb::to_file() -> Vec<u8>`, `Thumb::from_file(bytes)`; header `ARLT`, version 1, ambient as RGB; JPEG quality 88; another version is `Unsupported`. Paths, keys, writing and the size limit stay with T18 | `arl-media` is pixels only |
| Values | – | Whole-cover fill: the 4:5 middle of the fitted cover at 60×75, blur 4, enlarged, 35 % darker (the mockup's black at 35 %). Backdrop: the 16:9 middle at 480×270, blur 18, 65 % darker, rows 0–64 mixed with `bg` from 75 % to 0 (`lg4` of `library.svg`). Ambient: 3 bits per channel, dominant = at least 5 % of the opaque pixels, saturation as chroma (max − min), below 24 the most frequent colour | `ux.md` names no numbers for these |
| JPEG decoding | "decode at display size" | Full decode, then one scaling pass; on a desktop a 2000×2600 JPEG cover takes 35 ms, of which the decoding is most | `image` does not expose the DCT scaling of `zune-jpeg` (1/2, 1/4, 1/8); a direct `zune-jpeg` dependency would cut this to about a quarter (not in section 1, so not added) |

### K.10 T10: views

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| All views | – | Each keeps its own items and answers `len`, `get`, `snapshot` from them; it reads its source only at the start and on the source's `Reset` | A source can be ahead of the events the view has heard (2.5, rule 4) |
| `set_keep`, `set_order` | emit `Reset` | Also subscribe to the source anew | Events still queued for the old subscription are already in what the view reads; when a listener changes the parameter during a delivery they would be applied twice |
| `Filtered` | – | A source `Moved` that keeps the item's place among the kept items emits nothing | – |
| `Sorted` | stable | Equal items keep the source's order. A changed item that moves gives `Moved`, then `Changed` at its new place (left out when a listener of the `Moved` changed the order) | A filter after the sort has to test the item again |
| `Sorted` | – | If it finds neighbours out of order, it sorts itself again and emits `Reset` | Binary search needs the other items in order; it is not when several items changed their order before their events arrived (changes made by listeners) |
| `Mapped` | `U` created once and kept | Kept over moves and changes; a `Reset` of the source maps all items again | Matching old and new items would need `Hash` or a quadratic search |
| `Concat` | – | A `Reset` of one list resets the whole view | – |
| `Grouped` | – | A group exists while it has items: it is added to the map with its first item and removed after its last. Groups are in the order they were made; items keep the source's order; a key given twice counts once; a `Changed` of an item that stays in a group is passed on to that group. A `Reset` of the source resets the lists of the keys that remain (same `Rc`), empties the others, then resets the map | Observers of one group keep working over a reset |
| Cost | linear search | One change is O(n) (finding the item, shifting places, `Vec` insert); keep, keys and map run once per inserted or changed item, the order O(log n) times. Measured (release, 10,000 items, filtered → sorted → grouped and mapped): 17 µs per change, 2 ms per `set_keep` or `set_order` | – |

### K.11 T16: stick files

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `StickMarker` | id, created, serial, label | `StickMarker { id, created, serial: Option<String>, label }`, `PATH`, `new(serial, label, created)` (random UUID version 4), `read(mount) -> Result<Option<_>>` (`Damaged` for bad JSON or id), `write(mount)`. Unknown fields are ignored; a missing `created` reads as 0 | `serial` is optional as in `VolumeInfo` |
| Identity | rules of 4.2 | `MountedSticks::new`, `add(StickVolume, now) -> Result<Mounted, StoreError>`, `remove(mount)`; `StickVolume { mount, label, serial, capacity, read_only }`; `StickIdentity { volume, id, marker }`; `Mounted { stick, displaced }`. A damaged marker is replaced; when no marker can be written the id is derived: FNV-1a 128 of serial, label, capacity and a copy number, as UUID version 8; identical read-only copies get the next copy number. `add` fails only when the marker cannot be read | `arl-store` cannot depend on `arl-platform`; the caller fills `StickVolume` from `VolumeInfo` |
| Clone rule | the one whose serial matches the marker keeps the id | When both or neither match (an imager copy has the serial too), the one mounted first keeps it; a copy mounted alone keeps the marker's id. When the original is mounted after its copy, `Mounted::displaced` is the copy with its new id: `Sources` (T29) must give that source the new id | A serial alone never changes an id: OSes may report the serial of one volume differently |
| `SafeFile` | temp file, flush, rename | `create(path)` (creates the folder), `Write`, `commit()`, `save(path, bytes)`, `save_json(path, value)`. Temporary file `<name>.arl-tmp` beside the target (`TEMP_SUFFIX`; scans should skip it); `commit` syncs the file, renames, then syncs the folder (Unix); dropped without `commit` it removes the temporary file | Streaming for the stick catalog (T60) |
| `PegasusFile` | – | `NAME`, `new()` (comment and collection of `metadata.md` 4.4), `read(path)` (missing → `new()`; not UTF-8 → ISO-8859-1), `parse`, `write`, `Display`, `games`, `games_mut`, `add_game(title) -> &mut Group`. `Group`: `name`, `is_game`, `entries`, `list(key)`, `text(key)` (Pegasus text merging; a "." line is `\n`), `set_list`, `set_text`, `remove`, and typed `known_ids`, `hashes` (`x-arl-sha1`), `user_data`, `fetched` with setters. Keys without case and in Pegasus' other spellings (`files`, `sort_title`, …). Unchanged entries are written back byte for byte (also CRLF); a setter that does not change the value changes nothing; a new key goes after the group's last entry | `x-arl-genre`, `-emu`, `-match`, `-source`, `-controls` … use the generic methods: their text forms need types of T40–T43 |
| Pegasus values | – | `x-arl-id-<site>: 1535, 1536`; site → `KnownId` prefix: `wikidata` → `wd`, `amigavision` → `av`, else the site (`hol`, `lemon`, `whdload`, `openretro`). `x-arl-favourite: yes`, `x-arl-played: <count>`, `x-arl-last-played` and `x-arl-added` as `2026-12-16T18:04:05Z` (UTC), `x-arl-fetched` as the date, `x-arl-chosen` as text | Only `hol`, `wd`, `av` are fixed elsewhere (B); T40 may change the table in `pegasus.rs` |
| Settings, session, user data | `SettingsFile`, `SessionFile`, `UserDataFile` | Each: `NAME`, `read(path)` (missing → empty, not JSON → `Damaged`), `write(path)`; JSON `{ "format": 1, … }`. `SettingsFile`: text per key (`get`, `set`, `remove`), unknown keys kept. `SessionFile { browser, focused, ui }`: a part that cannot be read falls back alone. `UserData { favourite, play_count, last_played, added, chosen }` (also used by `Group`); `UserDataFile` by the text of the `GameKey`: `get` gives empty data when none, `set` with empty data removes | `arl-store` cannot know `Settings` and `Session` of `arl-core` |

### K.12 T15: cache database

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `CacheDb::open` | "deletes and recreates if its schema version differs or it is damaged" | Another version, or a file without `meta`, is deleted and created anew. A failed `PRAGMA quick_check` or a file that is no database gives `Err(Damaged)` and the file stays; `CacheDb::create(path)` deletes it (and its journal) and creates an empty one | `Startup::DatabaseDamaged` and the `RebuildDatabase` prompt ask first. The check reads the whole file: 18 ms for 20 MB (10,500 games) from the page cache here; a Pi's SD card not measured |
| Writes | – | Each write method is one transaction over its slice; nothing of a failed call is stored | Batched writes; `synchronous = FULL` makes each commit cost a few syncs |
| Ids | given by the database | `next_game_id()`, `next_variant_id()`: the first id never used (`AUTOINCREMENT`, also counts deleted rows); `set_games(&[GameRow])` and `set_variants(&[(GameId, VariantRow)])` store rows with the ids they carry, replacing rows with the same id | `Db::write` returns nothing to the main thread: the main thread counts ids from these values, read once at start-up |
| Games, variants | – | `game_by_key(&GameKey) -> Option<GameRow>` (by the key's text, key restored from JSON, K.7); `games_on(source, after: Option<GameId>, limit) -> Vec<(GameRow, Vec<VariantRow>)>`: the next `limit` games by id with variants on the source, with those variants; `remove_games` (with their variants), `remove_variants` (games stay); `variants_using(source, &[RelPath]) -> Vec<VariantId>` (from `variant_file`). A variant's game must be stored first (foreign key) | Start-up loads the games of each connected source in batches |
| Sources | – | `db::SourceRow { id, name, serial, last_seen, ticked, download_target, last_scan }`; `sources()`, `source(id)`, `set_source(row)`, `remove_source(id)` (files, variants, ROMs, and games left without variants) | `Source` is a main-thread object |
| Fingerprints | – | `fingerprints(source) -> db::Fingerprints` with `check(&Fingerprint) -> FileCheck { Unchanged, Shifted(Hashes), Changed, New }` and `paths()`. Same size and time within 2 s: unchanged; same size and a shift within 2 s of a multiple of 15 min up to 14 h: `Shifted` with the stored hashes, for a cheap hash to decide (`formats-and-storage.md` 5.5); paths without case. `set_fingerprints(source, &[Fingerprint])` drops a file's hashes when its size or time differs; `set_hashes(source, &[(RelPath, Hashes)])` keeps the hashes not given; `remove_files` | The scanner runs on a disk lane and gets the stored files as a value. 30- and 45-minute zones exist |
| ROMs | – | `roms(source) -> Vec<KickstartRom>`, `set_roms(source, &[KickstartRom])` replaces the ROMs of a source. Paths are stored as given | Absolute paths: a stick mounted at another place needs a new search |
| Job history | kind, subject, state, ended at | `db::JobRecord { kind, subject, state: String, ended }`; `add_job` keeps the last 20, `jobs()` newest first | The job types are `arl-core`'s; the job service stores its own text forms |
| Tables | appendix H | Sources and enum, list and record columns are JSON; `game` has `key` (text form) and `key_json`, `match_state` (`match` is an SQL keyword); `file` has `md5`, no file type (`arl-formats`' type) and no scan time (nothing reads it); `variant` has no format and size (they come from `media`); sizes are `i64` (rusqlite's `u64` needs a feature). Paths that are not UTF-8 are stored with replacement characters | – |
| Tables of T40, T43, T47 | outlined | Created in `db/schema.sql` as appendix H outlines them; a change there raises `CacheDb::VERSION` in `db/mod.rs` | One schema, one version |

### K.13 T11: model objects

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Library::add` | `add(row, key, game: Option<GameRow>)` | `add(row: VariantRow, game: GameRow)`: the key is `game.key`; the row creates the game when no game of the library has the key, else it is not used. A variant id that is there already is replaced. Added `game_by_key(&GameKey)`, so a caller knows whether it needs a row | A new game needs an id: the stored row (`CacheDb::game_by_key`, which brings back favourite and play data of a game that is on no connected stick) or a new row with an id counted from `next_game_id()` (K.12) |
| `Library::set_key` | `set_key(variant, key)` | `set_key(variant, game: GameRow)`: the row of the key's game, as for `add` | A split creates a game, which needs an id |
| `Library` merge and split | 3.3: "the older id stays" | A copy that shares its game splits off (play data stays). The only copy of a game takes the game along: the game takes the key if no game has it and the row is that game; else the two games become one, the one with the smaller id stays with the key, the metadata of the key's game (`Game` properties but formats, availability, chosen, play data) and the play data of both (favourite or, play counts added, latest last played, earliest added, a choice). The database (T15, T29) must apply the same rule | One rule for memory and database |
| `Library` | – | A game without variants leaves `games` at the end of the turn (`Turn::flush`), not at once; `game(id)` finds it until then. `remove_source` also removes the `Source` from `sources()` | A file rescanned in one turn (gone, then found) keeps its game object and tile |
| `Game` | – | `row() -> GameRow` for storing. The user's choice is kept apart from `chosen` (`row().chosen`) while that copy is away; `choose` notifies `Chosen` also when the chosen copy stays the same. `formats`, `availability` and `chosen` follow the variants (their setters exist, their values are overwritten). Availability: `Local`, else `Downloading`, `Failed`, `Online`, `SourceOffline`. Default choice: local, then WHDLoad, floppy, CD, hard file, then the smallest variant id | The stored choice must survive an unplugged stick; storing needs the row |
| `Game` | 3.3: title from the chosen variant's file name until metadata is merged | Not done: the `GameRow` the database gives carries the title | There is no sort-title rule yet; the row builder (T29) names the game |
| `Variant::new` | availability starts `Local` | `Online { size }` on an online source. The `Guessed` settings layer is made anew from media and name: model from `Media::default_model`, chipset from the name or a slave's AGA flag, video from the name, 68020 from a slave, `HardDriveUse::Whdload` for WHDLoad | Everything the guesses of 4.11 need is in the variant; no other task owns them |
| `EmulatorSettings` | – | A key no layer has takes the value of the preset `MachineProfile::of(model, chipset)`, origin `Default` (no layers: an A500). The model follows the chipset as the presets do (A500 with AGA → A1200, A4000 → A1200), so `value(key)` always equals the field of `machine()`; `HardDriveUse` is `No` unless a layer says otherwise. Values of the wrong kind for their key are dropped (`new`, `set_layer`) or ignored (`set_override`); `new` puts the layers in order; a new provider's layer goes below those already there; an empty layer is removed. `allowed`: no A4000; chip 512 KB–2 MB, slow 0 or 512 KB, fast 0–8 MB (Amiberry's `chipmem_size`, `bogomem_size`, Zorro II) | A complete machine for any variant, also without defaults from the settings |
| `RomSet` | `best_for`, `needed_and_found` | Adds `extended_for(&Machine)`: the extended ROM a CD32 or CDTV needs beside a Kickstart-only ROM. `best_for`: the machine's Kickstart version, a ROM of its model or of the same board family (A500, A500+, A600, CDTV share; A1200, A4000, CD32 each their own); a CD32 or CDTV only with an extended ROM there or a combined ROM; preferred: own model, combined, without `rom.key`, first in the list. `needed_and_found`: needed is the machine's version with its usual revision (`platforms.md` 6; 3.1: 40.63, A1200 and A4000 40.68, CD32 40.60); found are the distinct Kickstarts of the non-extended ROMs in list order | `LaunchPlan::roms` needs the extended file; the UI names "needed 3.1, only 1.3 found" |
| `Source` | – | `can_eject`: sticks. `can_hold_downloads`: not online, writable, not `Offline` or `Failed` | – |
| Test helpers | – | `library::tests::{stick, online, key, game_row, variant_row}` (`#[cfg(test)]`, crate-private) build rows for tests of this crate (T22) | – |

### K.14 T20: core base

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Jobs::new` | `new(DeviceClass)` | `new(&Environment)`: device class, HTTP client and cache folder | `TaskContext` hands out `http()` and `cache_folder()` (`WorkContext`) |
| `Jobs` | – | `feed(on_value) -> Feed<T>`: `Feed::send(value)` from any thread reaches `on_value` in `pump()`, in order, and wakes the loop; `Feed` is `Clone`, the handler ends with the last clone. `shutdown()`: cancels what can be cancelled, resumes paused jobs, waits at most 5 s for the lanes | The volume watcher's callback (K.3) and other threads that are not tasks; `App::shutdown` |
| Lanes | 4.1 | One queue: `Disk` one task per source at a time, any number of sources; `Net` one per host, at most three threads; `Cpu` two threads (one when small); `Db` and `Emulator` one. Order: priority, then age. A thread ends as soon as no task of its kind can run. A paused queued job stays queued and leaves its lane to the next | – |
| `Task` | `run` | Also `failure(&Done) -> Option<JobFailure>` (default none): the job ends as `Failed` with it instead of `Done` | A service maps its error to the job state (5.3 step 2) without holding the job in its closures |
| Jobs, ends | – | A task that returns after its job was cancelled ends as `Cancelled` (its result is dropped); cancelling a queued job ends it without running, with the next `pump()`. On `End` the state is set and the job moves to the history (latest first) before `on_done` runs. `JobSpec::internal(lane)`, `JobState::is_ended()` | – |
| `Environment` | – | `device_class()`: the profile's, else small below 1.5 GB memory, else standard (large only from the profile; the UI decides by the screen). `native`: `AppPaths::portable_home`, `Cached<RateLimited<UreqHttp>>` with `<cache>/http` (the rate limiter's wait callback only logs), `Amiberry` from `emulator_command`, else `<install>/emulator/amiberry` if present, else `amiberry` on the search path, home `<data>/amiberry`; database `<data>/library.sqlite`, `FirstWritableStick` when the data folder cannot be created. `for_tests(home)`: `FakePlatform`, `ReplayHttp` on `<home>/http`, `FakeEmulator`, `FakeClock` at 2026-01-01, `Memory`; the install is the repository with `assets/` as data | `native` needs `Install::locate` (T27) |
| `Context` | built in `App::new` | `Context::new(environment)`: turn, jobs, stored settings, library, notices, ROM set, `Db` (not open) | Service tests need a context without the whole `App` |
| `Db` | `read`, `write` | Also `open(file: Option<PathBuf>, then)` (none: in memory), `rebuild(file, then)` (`CacheDb::create`), `close()`; `read` and `write` without an open database give `StoreError::Io`; a failed `write` is logged | Start-up and shutdown |
| `Settings` | `new(&AppPaths)` | Also `open(paths, turn, jobs) -> Rc<Settings>`: `SettingsFile` (`<config>/settings.json`) over the defaults, written at the end of each turn with a change; it holds only the values that differ from the default; values that are not allowed are skipped, unknown keys kept | A changed default reaches users who never touched the setting |
| `AnySetting` | `key, get, allowed, set` | Also `subscribe(listener) -> Subscription`. Text forms (trait `SettingValue`): `on`/`off`, numbers, language codes, kebab-case words (`weekly`, `by-hand`, `sharp-pixels`, `a500-plus`, `a1200-fast`, `pal`), source `""`/`device`/`stick:<uuid>`/`online:<key>`, paths as text (`""` for none), lists one item per line. `Setting::set` ignores a value outside a non-empty `allowed`; `SettingText: From<&str>` | – |
| `Session` | `new()` | Also `open(paths, turn, jobs)`: the state is a `SessionFile` (`<config>/session.json`), written at the end of each turn with a change; an unreadable file starts an empty session | – |
| Settings and session files | written once per turn | `SettingsFile::write` and `SessionFile::write` run as internal jobs on the lane `Disk(Device)` (`jobs/file.rs`) | The main thread does not wait for the disk |
| `Notices` | `events`, `prompts` | Also `emit(notice)` (logs the technical text) and `add_prompt(prompt)` (the prompt leaves the list when answered); `Prompt::answer`: the first answer counts | 5.3 |
| `App` | – | The `Browser` is built at the first `browser()` call and restored from the session; its state goes to the session when view or order change and at shutdown. Start-up: `OpeningDatabase` → `LoadingLibrary` → `Ready` at once after the database opened (loading the sources goes in between, T29/T32); `FirstWritableStick` starts without a database. Damaged file → `DatabaseDamaged` and `RebuildDatabase` (rebuild, or cancel: in memory); another failure → `Notice` `Other { what: "database" }` and a database in memory; that failing too → `Ready` without one. `network` starts `Online`. `power` does not call `shutdown` (the UI does). `shutdown`: browser state, turn flush, database closed after queued calls, `Jobs::shutdown` | The command line never builds category trees; `Browser::new` is T22's |
| Panics on lanes | 7.1 | Caught around `Task::run`; lane threads are named `lane-disk`, `lane-net`, `lane-cpu`, `lane-db`, `lane-emulator` | The panic hook runs before the panic is caught: the hook of T27 must end the process only for panics on the main thread |

### K.15 T17: SDL3 display

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `arl-display-sdl3` | – | Exports `Sdl3Display::open(Sdl3Options { title, fullscreen, mappings })` and `pixels() -> Bitmap` (the frame read back, for tests and screenshots); seed and session are private | T27 passes `<data>/ui/gamecontrollerdb.txt` and the user's controller file in `<config>` as `mappings` |
| `sdl3` dependency | `sdl3` (`unsafe_textures`) | Crate feature `static` = `sdl3/build-from-source-static` (SDL 3.4.22 built with CMake, linked statically; for packages); without it the SDL3 that pkg-config finds is linked. The build notes per platform are in the crate documentation (`lib.rs`) | `cargo check --workspace` builds no C code and works without CMake or SDL; development machines can use a system SDL3 |
| `release` on a desktop | "hides the window instead and closes pads and audio" (6.8) | Always quits SDL as a whole; window place, size and full screen come back at `acquire` | One path, the one the tests cover; textures are gone after a game anyway (6.6) |
| Sounds | – | Sound ids stay valid across `release` and `acquire` (the samples are kept); texture ids do not, and new ids never repeat old ones | The UI loads its four sounds once |
| Gamepad mappings | 6.5 | The files are read at `open`, filtered to SDL's platform name (`Mac OS X` counts as `macOS`) and given to SDL as the hint `SDL_GAMECONTROLLERCONFIG` before every start, so pads plugged in before the start are mapped too; entries of later files win | SDL does not filter that hint by platform |
| Trigger buttons | `PadButton::LeftTrigger`, `RightTrigger` | SDL has trigger axes only: the display reports `PadAxis` and also `PadButton` (down above 0.5, up below 0.3) | – |
| Waker | – | Works across `release` and `acquire`; calls coalesce into one `Woken`; a wake while released reaches the first `poll` after `acquire` | The UI may keep the waker it got once |
| `poll` | blocks | Events that mean nothing to the UI do not end the wait. On KMSDRM (and offscreen) SDL has no blocking wait and checks every millisecond inside `SDL_WaitEventTimeout`; X11, Wayland, Windows and macOS block | SDL 3.4 `SDL_events.c` |
| `DisplayInfo` | `windowed`, `video_memory_mb` | `windowed` is false only for SDL's `kmsdrm` driver; `video_memory_mb` is always `None` (SDL cannot tell) | – |
| `InputEvent::Key` | – | No modifier state: Ctrl and Alt arrive as `Key::Other`, so `ux.md`'s Ctrl+D, Ctrl+Q and Alt+Enter cannot be told apart yet | Needs a change in `arl-ui` (T08's `display.rs`) |

### K.16 T19: emulator

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `CommandLine` | `program, arguments, environment` | Adds `folders` and `files` (created and written before the start), `prepare()` and `process()` (a `std::process::Command` without input) | `run` writes the host configuration and creates the save folders before every start, on the emulator lane; a failure there is `DidNotStart { NotLaunched }`. `command` stays without I/O |
| `SaveFolders` | `whdload, states, screenshots, configs` | Adds `disks`: Amiberry's save images of write-protected floppies (`saveimage_dir`) and the CD32 and CDTV memory (`nvram_dir`); proposed on the stick: `.arl/saves/disks/` | 4.11: what a game writes goes to save images on the stick; their default folder is in the user's home |
| `AmiberryCommand` | Builder | `new(&LaunchPlan)`, `add_setting(key, value)`, `arguments()`; groups in this order: `--autoload` or `--apply-preset <model>:<config>:<compatibility>`, `-r`/`-K`, media, `-s`, `-G`. `HostConfig::command` puts `-o amiberry_config=<file> --log` first; `--log` gives the log on stdout | Order checked against `parse_cmdline` of 8.5.0 |
| `AmiberryCommand` | – | Preset from `MachineProfile::of` (an A1200 is always `a1200:0`, an A4000 `a1200:1`); compatibility capped at 3, at 4 for A1200 and CD32 (Amiberry refuses the preset otherwise). Machine fields as `-s` only where they differ from the profile's machine; the ports always (`mouse`; `joy0` in port 1, `joy1` in port 0; `kbd1`; `none`; CD32 pad adds `joyportNmode=cd32joy`), for WHDLoad only where they differ; `floppyNtype=0` for DF1–DF3; the plan's overrides last | `--dump-config` of 8.5.0: presets enable only DF0 and leave port 1 empty when no pad is connected |
| `AmiberryCommand` | – | WHDLoad: `--autoload` without `-r` (WHDBooter picks the Kickstarts from `rom_path` and chooses A600 or A1200). CD32: `--autoload` with `-r`/`-K`. CDTV: preset, `-r`/`-K`, `--cdimage` (`,image` added to a path with a comma). Hard file: `-W DH0:<file>`. `-diskswapper=` quotes a path with a comma. `ARL:` drawer: `-s filesystem2=ro,ARL:ARL:<drawer>,-128` | `-M` would mount the drawer as `DH0:`/`DH1:` with boot priority 0, which can boot before a hard file |
| WHDLoad `.lzh`, `.lzx`, folders | `--autoload` from 8.6 | 8.5.0 accepts only `.lha` there and logs "Unknown extension for autoload", which gives `DidNotStart { MediaUnreadable }` | The launcher may check `probe()`'s version before such a start |
| `HostConfig` | writes `amiberry.conf`; `AMIBERRY_HOME_DIR`, `AMIBERRY_CONFIG_DIR`, `AMIBERRY_DATA_DIR` | `new(home)`, `whdboot()`, `controllers()`, `text(plan)`, `environment(plan)`, `command(program, plan, arguments)`; `MENU_KEY` (F12), `QUIT_KEY` (F11). Keys: `update_check=0`, `default_open_gui_key`, `default_quit_key`, `default_fullscreen_mode=2`, `default_whd_quit_on_exit=yes`, `default_whd_showsplash=no`, `whdboot_path`, `controllers_path` (`<home>/controllers`, for T55); for a game also `rom_path`, `config_path`, `savestate_dir`, `screenshot_dir`, `saveimage_dir`, `nvram_dir`. A game start uses `<home>/amiberry.conf`, other runs `<home>/whdboot.conf`. `AMIBERRY_DATA_DIR` is not set; `WHDBOOT_SAVE_DATA` and `<it>/Savegames` are created | Amiberry has no quit key by default; F11 is no Amiga key. `AMIBERRY_DATA_DIR` is Amiberry's bundled data (floppy sounds): a folder of ours would hide it. A fetch that ends during a game start must not replace the game's file. WHDBooter mounts the save folder only if it exists. Paths given as `-o key=value` come too late: Amiberry resolves them before it reads `-o` |
| `rom_path` | the folder of the chosen ROM | As designed | Amiberry 8.5.0 copies `aros-rom.bin`, `aros-ext.bin` and `mt32-roms/dir.txt` into `rom_path` when they are missing: about 1 MB in the user's ROM folder on the stick. A folder of links in `<data>/amiberry/roms` would avoid it (T24) |
| `Amiberry` | – | `host()`; `whdload_state()` is `Ready` when `<home>/whdboot/WHDLoad` exists, else `Missing`; `Fetching` and `Failed` are the launcher's | – |
| `fetch_whdload` | `--download-whdboot` | Progress from the "Downloading <file> ..." lines out of 9 (a first fetch), at most 0.95 until the end. Success: `WHDLoad` exists afterwards (exit code 2 is a partial failure). `Offline` when curl could not resolve or connect, else `DownloadFailed(<curl text>)`; `NotWritable` when the folder or file cannot be made | Checked with 8.5.0: runs without a display and without SDL drivers (open point of section 10); a first fetch took 4 s |
| `run` | `DidNotStart` within 5 s or with a known error line | Known lines, found as they arrive and anywhere in the line (lines during emulation have a time prefix): "WHDLoad is not installed" → `WhdloadMissing`; "WHDBooter - WARNING: No slave file found", "WHDBooter - Auto-detect: failed to open archive", "Unknown extension for autoload" → `MediaUnreadable`; "Failed to open '" between "ROM loader.." and "ROM loader end" → `RomRejected`. Order: known line; ended by `stop` → `Normal`; under 5 s → `EndedEarly { code }`; exit code 0 → `Normal`; else `Crashed`. The tail holds the last 200 lines of stdout and stderr | Checked with 8.5.0 headless (bad archive, missing ROM). An unreadable floppy logs nothing specific |
| `stop` | IPC quit | The socket comes from the log line "IPC: Listening on <path>"; sends `QUIT`, expects `OK`; without a socket or an answer it kills the process (Windows always) | The socket name depends on `XDG_RUNTIME_DIR` and on other running instances (`amiberry_1.sock`) |
| `FakeEmulator` | records command lines, scripted outcomes | `set_whdload`, `set_fetch`, `add_outcome` (in order, then `Normal` with the real duration), `set_hold` (a run lasts until `stop`), `plans()`, `runs()`, `stops()`; default: WHDLoad ready, fetch succeeds | Tests of phases and stop (T24, T31) |

### K.17 T13: containers

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Container` | `entries`, `open`, `read` | Adds `limits() -> &Limits` and the default method `open_container(entry, file_type)`: `Containers::open` on `open(entry)` with `limits.inner()` (depth − 1), `TooDeep` at 0. `FolderContainer` keeps the depth: a container in a folder is the outermost | Nesting is one call and cannot skip the depth limit |
| `Limits` | `depth, entries, entry_size` | Adds `inner()`. `entry_size` limits members unpacked into memory (deflated ZIP, 7z, LHA); ranges (ISO, stored ZIP) and files of a folder have no size limit | A range costs no memory |
| `ContainerError` | six variants | Adds `TooMany` (more members than `limits.entries`). An unknown member is `Io(NotFound)`, a folder `Io(IsADirectory)` | – |
| `Containers::open` | – | `Zip` and `Rp9` → ZIP, `SevenZip`, `Lha`, `Iso`; other types `NotSupported`. Reads the whole listing, so names and counts fail here, before `entries()`. The ZIP, 7z, LHA and ISO types are private | `FileType::is_container` (T12) should be true for exactly these five types |
| `ByteSource` | trait | Also for `Box<dyn ByteSource>` and `Cursor<Vec<u8>>`; `FileSource::open(path)` (buffered; a seek within the buffer keeps it); `RangeSource::new(source)`, `range(start, len)`: readers that share one source, each with its own position (a clone too) | An ISO member or a stored ZIP member is a range of its parent: no copy, no temporary file |
| `FolderContainer` | named | `FolderContainer::new(root, limits)`: the files and folders below `root`, by name per folder; symbolic links and names that are not UTF-8 are left out | Not made from a `ByteSource` |
| Member names | – | `/` between parts, no empty or `.` parts; an absolute name, `..`, `:` or a 0 byte fails the whole container with `UnsafeName`; a later member of the same name replaces the earlier. ZIP: UTF-8, else CP437 when written on DOS or Windows or when a byte is 0x80–0x9F, else ISO-8859-1. LHA, ISO primary and Rock Ridge names: UTF-8, else ISO-8859-1. ISO: Rock Ridge names, else Joliet, else primary, without `;1` | `decode_name` in `container/mod.rs` overlaps T12's `text.rs`; to be merged when both are on `main` |
| `ContainerEntry` | – | `crc32` from ZIP and 7z; `mtime` from ZIP, 7z, LHA and folders, `None` in an ISO (`hadris-iso` does not expose the record date); folders have size 0. Stored ZIP members are read as ranges without a CRC check | – |

### K.18 T14: DMS and ADZ

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `DmsImage`, `AdzImage` | named in 4.3 | `DmsImage::decode(&[u8]) -> Result<DmsImage, DmsError>`, `AdzImage::decode(&[u8]) -> Result<AdzImage, AdzError>`; both `adf() -> &[u8]`, `into_adf() -> Vec<u8>`. In `arl_formats::dms` and `arl_formats::adz`, not re-exported | The caller reads the file; DMS and ADZ files are small |
| `DmsError` | – | `Encrypted` (for `PrepObstacle::EncryptedDms`), `NotDisk` (an FMS archive of files), `Damaged(String)` | Encrypted archives are refused, not decrypted |
| `AdzError` | – | `TooLarge` (more than 8 MiB unpacked), `Damaged(String)` | – |
| DMS tracks | – | Placed by track number in an image of 80 cylinders; tracks outside the header's lowest–highest range stay zero, a missing one inside it is `Damaged`. Banner, FILE_ID.DIZ and fake bootblock tracks are skipped | – |
| Port of xDMS | – | A stage that gives fewer bytes than the next stage needs is `Damaged`; xDMS reads on in its stale buffers. Compared with xDMS on 2,100 corrupted archives: the same ADF wherever both decode | Undefined data in xDMS |

### K.19 T18: UI kit

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `ImageState` | `Ready(TextureId, Colour)` | `Ready(Texture)`; `Texture { id, width, height, ambient }` (white for text) | Image nodes need the texture's size for their source rectangle, the viewer its aspect |
| `ImageHandle` | dropping cancels | `Clone`; the handles of one request share its state. The last one dropped cancels a job that has not started; while one lives, the texture is pinned ("visible" in 6.6 means held by a widget) | Tiles of the visible rows ± 2 hold handles; nothing else has to tell the cache what is visible |
| `TextureCache` | – | `new(budget, &MediaPool, &Frames)`; `request(ImageRequest) -> ImageHandle` (ready at once when cached); `text(text, style, fit) -> (ImageHandle, TextLayout)` (pixels; laid out now, rasterised white at the next upload); `upload(display, limit)` (all texts, at most `limit` images, then eviction; asks for a frame when a texture became ready); `forget_textures()` after `Display::release` (textures still held are made again at the next upload, images from the disk cache); `used()`. Requests go to the cache, the pool only makes bitmaps | One front door, so a cached texture is ready at once; `Ui`'s accessors borrow the whole `Ui`, so a widget cannot hold two of them |
| Eviction | least recently used | Pinned entries count as used at each upload; above the budget the least recently used unpinned textures go; pinned ones stay even above it. Entries without texture, handle or running job are dropped | – |
| `MediaPool` | – | `new(workers, DiskCache, FontSet)`, `set_waker(waker)` (once; T17's waker survives `release`). Order: `Visible` before `Near`, then oldest first; a more urgent request queues the job again, it runs once. Dropping the pool ends the threads after their current image | – |
| Disk cache | key from path, size, mtime, recipe, version | `DiskCache::new(<cache>/thumbs, Budget::disk)`; file name: 16 hex digits of FNV-1a over path, size, mtime (ns), recipe, `Recipe::VERSION` and the cover version (generated covers: title and the screenshot's path, size, mtime). Only `Thumb` and `Backdrop` are kept. Least recently used out down to 90 % of the limit; the order of use survives restarts through the file times, written at most once a day per file; leftover `.part` files are deleted at the first use | Standard hasher has random keys; fewer writes to SD cards |
| `ImageSource` | – | `Generated` with `Thumb`: `ThumbSize::generated`, a screenshot that cannot be read or decoded gives the title alone; with another recipe the image through that recipe, none fails. `Qr` fails until T52 adds it to `texture/pool.rs` | – |
| Sampling | nearest up to 400 px | `Recipe::Fit` results up to 400 pixels wide: `Nearest`; everything else `Linear` | Screenshots come as `Fit` |
| `Budget` | table in 6.6 | `Budget::of(DeviceClass) -> { thumb, textures, disk, workers }` | The table as code |
| Binding | `Watch`, `ListWatch<T>` | `Frames` (new): the loop's flag "another pass before waiting", `request()`, `take()`. `Watch::new(&Frames)`, `mark()`, `take()`, `on(notifier)`, `on_some(notifier, keep)` (both return the `Subscription`). `ListWatch::new(&dyn List<T>, &Frames)` keeps its subscription; `take() -> Vec<ListChange<T>>`; a `Reset` drops the changes before it and swallows those after it until taken; more than 256 changes become a `Reset` | 6.7: "both ask the loop for a frame"; after a reset the widget reads the list, which holds the later changes already |
| Nodes with textures | "image and text nodes with cross-fade" | Trait `Stage` (`scene`, `animator`, `textures`; implemented for `Ui`). `Picture::new(scene, parent, w, h)`, `show(stage, request, fade)`, `update(stage) -> bool`, `state()`, `ambient()`, `set_size`, `clear`. `Label::new(scene, parent, style, fit)` (units; rasterised at the root's scale, placed by `origin()`, `theme::TEXT`), `set_text(stage, text, fade)`, `set_style`, `set_fit`, `set_colour`, `node()` (for colour tweens), `size()` (line boxes in units), `is_cut()`, `update`. `CrossFade { new, old, cached }` with `over` (backdrop), `swap` (titles), `arriving` (covers: a cached one shows at once). Old textures stay below the node until the fade ends | Widgets call `update` from theirs; after `forget_textures` the nodes hide until their textures are back |
| `Action` | – | `Delete` added: Backspace and Delete in text entry | `ux.md` 5: Backspace is B only outside text entry |
| `InputMapper` | – | `new()`, `map(events, now, &mut actions)`, `wait(now)` (next repeat or end of a hold), `set_confirm(ConfirmButton)`, `set_text_entry(bool)`, `set_screen(scale, left, top)` (pointer to units); observable `device() -> &Value<InputDevice>` (`TheGamepad` for vendor 1c59, `Xbox`, `Keyboard`, `Mouse`), `repeating()` (from the first repeat to the release: "only on a new press" of 2.1, row 2 of 4), `pressed()` (confirm button down: the 0.97 scale) | – |
| `InputMap` per device kind | Strategy | One pad mapping: the display names buttons by place in SDL's layout, so THEGAMEPAD and Xbox pads map alike; the kind chooses glyphs only. Start and Guide → `Home`, Back → `Menu` (`ux.md` 5, manual p. 43) | `PadButton`'s doc comments (T02) say Guide is HOME and Start is MENU; `ux.md` 5 says Start is HOME and Back is MENU |
| Input details | – | Confirm acts on release; held 700 ms it gives `Back` at once and the release does nothing. Directions, pages and `Delete` repeat (350, 110, after 10 repeats 70 ms); a late loop gets one repeat, not a burst; a new direction takes over; the display's own key repeats are ignored. Stick: a direction above 0.5, kept down to 0.3 while the stick leans that way, the stronger axis decides. Trigger axes are ignored (T17 reports triggers as buttons too). Mouse: `Click` and right button `Back` on release; wheel notches add up; Quit → `Quit` | – |
| Keyboard | Ctrl+F, Ctrl+D, Ctrl+Q, Alt+Enter, Menu key | Not mapped | `Key` has no modifier or Menu key (see K.15) |
| `texts.rs` | table keyed by an enum | `Word` (declared with its English text in one macro table; `Word::ALL`), `Texts::new(Language)`, `get(word) -> &'static str`, `fill(word, values)` for `{}`; English only. Words of the hints of `ux.md` 5, the trees, counts | Screens add their words here |
| `theme.rs` | constants | Colours, type styles (`TextStyle` in units), layout, tile, grid and focus values of `ux.md` 1 | – |

### K.20 T45: archive.org client

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `ArchiveOrg` | not declared | `arl_online::archive_org::ArchiveOrg::new()` (also `Default`); key and provider `archive.org`; `refresh_after` 7 days; always the whole list (`complete`, no marker); pages of 1,000 items with the scrape API's cursor | The scrape API cannot list changes |
| Licence filter | research: tokens of `description` and identifier | Flags count only as whole TOSEC fields after date and publisher or as whole `[…]` flags. Kept: `(PD)`, `(FW)`, `(SW)`, `(GW)`, `(CW)`, `[giftware]`, `[cardware]`, `[charityware]`, `[mailware]`, `GPL`. Left out: `(LW)`, registered `(SW R)` and the like, `[cr …]`, and also `[v …]` (virus). A name without a date field is not read | Tokens also count "PD" in publishers and library notes ("Virus Free PD", "[PD Soft]", "5D Licenceware Saddletramp PD"). On 2026-12-16: 2,206 items, 1,193 kept (PD 693, SW 362, FW 109, GW 17, charityware 8, mailware 3, CW 1); the token rule keeps 1,225. Without the virus rule 1,213 would be kept; a boot-block virus (Lamer Exterminator, Saddam, Butonic …) spreads to the save disks in the emulator |
| Allow list, lenient mode | research steps 4 and 5 | Not built | No identifier has been checked by hand; the research's example lies outside the collection |
| `CatalogEntry::files` | the files of the entry | Empty in the list. `files()` reads the item's metadata (ADF with size and MD5); `details()` adds `00_coverscreenshot.*` as cover and `screenshot_NN.*` as in-game images. The last 8 items read are kept, so opening and downloading ask once | The ADF's name is only in the metadata; for the 64 identifiers cut at 80 characters it differs from the identifier. The metadata API sends no validators for `Cached` |
| Record of the list | – | Title without version, a trailing article in front ("The Last Tetris"); date and publisher of the TOSEC name; languages from a lower-case language field; cover `services/img/<identifier>` (the item tile); link to the item page; `updated` is the newest `oai_updatedate`. `machine`: `(AGA)`, `[KS3.0]`, `[68020]` → A1200; `(ECS)`, `[KS2.0]`, `[KS2.04]` → A500+; else none | `emulator` is `sae-a500p` for every kept item |
| Errors | – | A failed `checkpoint()` is `Http(Stopped)` (`SourceError` has no cancel); a list without any item is `Format`; a missing or dark item, or one outside the collection, is `Gone` | A failing search index must not make every entry vanish |

### K.21 T12: formats A

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `FileType` | `detect`, `is_container` | Adds `HEAD` (8,192 bytes: every magic but CD images, `RDSK` in 16 blocks) and `CD_HEAD` (0x9320). With a shorter head a CD image is `Unknown`; a large `Unknown` file is detected again with `CD_HEAD` bytes. Raw 2352-byte sectors (BIN) are `Iso`. `is_container`: `Zip`, `Rp9`, `SevenZip`, `Lha`, `Iso`. The extension decides only where magic cannot: `.rp9` for a ZIP, `.adz`/`.hdz` for gzip (else the gzip header name or the inflated start), `.adf` without magic up to HD size, `.hdf`/`.hda`, `.rom` at a ROM size; `Cue`, `Playlist`, `Text` need text content | Heads stay small; the scanner reads more only for unknown large files |
| `Adf` | inspector | `Adf { dos_type, bootable, volume }`; `Adf::fits(size)` (80–84 cylinders, DD or HD), `parse(&[u8])`, `read(&mut impl Read + Seek)` (reads the bootblock and the root block only); `DD_SIZE`, `HD_SIZE`, `MAX_SIZE`. Extended ADFs are not inspected | The volume name lies at block 880, beyond any head |
| `Slave` | inspector | `Slave::parse(&[u8]) -> Option<Slave>` (`WHDLOADS` within 256 bytes; a head is enough for the flags) with `version`, `flags`, `name`, `copy`, `info`, `kickstart: Option<(String, u32)>`; `needs_aga()`, `needs_68020()`, `year()` (from `ws_copy`), `to_info(file) -> SlaveInfo`. With `ws_kickcrc` 0xFFFF the Kickstart table is not read (its layout not verified) | – |
| `RomImage`, `RomTable` | inspector, table | `RomImage::fits(head, size)` (`detect` uses it), `RomImage::new(file, key: Option<&[u8]>) -> Result<RomImage, RomError>` with `size`, `crc32`, `sha1`, `encoded` of the decoded ROM; `RomError::KeyMissing`. `RomTable::standard()`: the 25 rows of `platforms.md` 6 and KS 3.0 A4000 (39.106, CRC-32 `9e6ac152`, WinUAE's entry, checked against Amiga Forever's `amiga-os-300-a4000.rom`); `new(Vec<RomIdentity>)`, `roms()`, `identify(&RomImage) -> Option<&RomIdentity>` by CRC-32 and SHA-1. KS 1.1 has no `KickstartVersion` and stays unknown | The caller reads the ROM file and `rom.key` |
| `ParsedName` | in `arl-model`, no disk field | `FileName::parse(name) -> FileName { name: ParsedName, stem, disk: Option<DiskMarker>, label, save }`; `DiskMarker { number, total, kind }` (number as written, letters from 1); `MarkerKind` from strong to weak: `Word`, `Short`, `Number`, `Letter`, `Glued` (`formats-and-storage.md` 2.1). The title keeps weak markers ("Lotus 3", "Turrican2"); `stem` is the name without marker, media label and save marker, with dump flags (empty for "Disk1.adf"). TOSEC: date and publisher by position, other fields by content; No-Intro fields by content; WHDLoad: tokens after `_v<digit>`. Languages from the language field, else from country or region. `flags`: dump flags, copyright and development status, unknown fields, WHDLoad tokens ("Files", "0960"), `CD32`, `CDTV`. CamelCase is split only in names without spaces and fields ("Turrican2" → "Turrican 2") | T21 groups by `stem` and `disk` |
| Cue, m3u | readers | `CueSheet::parse(bytes)` → `files: Vec<CueFile { name, tracks: Vec<CueTrack { number, mode: TrackMode } > }>`, `is_valid()`, `has_audio()`; `Playlist::parse(bytes)` → `entries` (`\` as `/`, `./` dropped) | – |
| Text | decoding | `Encoding { Utf8, Latin1, Cp437 }`: `of(bytes)` guesses for texts (cut-off UTF-8 allowed; CP437 by C1 letters and box drawing), `of_name(bytes)` (UTF-8, else ISO-8859-1), `decode(bytes)`. T13's `decode_name` now calls `of_name` | One decoder for texts and names |
| `arl-formats` root | – | Re-exports `Adf`, `CueFile`, `CueSheet`, `CueTrack`, `TrackMode`, `Playlist`, `DiskMarker`, `FileName`, `MarkerKind`, `RomError`, `RomImage`, `RomTable`, `Slave`, `Encoding` | – |

### K.22 T44: Amigaland client

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Amigaland` | not declared | `arl_online::amigaland::Amigaland::new()` (also `Default`); key and provider `amigaland`; `refresh_after` 7 days. Lists the game categories (children of category 25, read each time) and the applications (category 54) through `wp-json/wp/v2/posts`, 100 per page, ordered by id; covers and flags through `wp/v2/media` | Download Manager items (PD set, 125, HTML pages only) are not listed |
| Entries | one per title | One per archive of a post's download tab, id `<post id>/<file name>`; the label or flag of the link gives system and languages, the "WinUAE Config" lines give `machine` (CD version → `Cd32`/`Cdtv`, `Format::Cd`). Archives of other tabs and links named save, data, scenario or editor disk are extra files of every entry of the post; PDFs and manual archives are `Document` links; posts without an archive on amigaland.de (links to other sites, RAR only) give no entry | AGA, ECS, CD32 and language versions are separate archives for different machines; a CD32 image can be 500 MB |
| `list` | whole list or changes | First the newest `modified_gmt` and `X-WP-Total`; as `ListState.marker` they decide: equal to `previous` → `Catalog { entries: [], complete: false }` after two small requests; else the whole list, `complete` (about 15 requests, 8 MB). No categories or no posts is `Format`, never an empty complete list | The REST answers carry no `ETag`; a deletion lowers the count, any other change raises the date |
| Record | – | Title, year and genre labels ("Genre / Jahr"), publisher (tab text, else from the logo's file name), developer ("Entwickler"), languages (words or flag titles), German description with the post as address, cover, YouTube videos, document links, a link to the post | – |
| `details`, `files` | – | Both read the post again: `Gone` when it answers 401, 403, 404 or 410 or no longer has the archive. `details` adds the media grid (`InGame`) and the side column's other images (`Other`). `files` asks each file for its first byte and takes the size from `Content-Range`; a missing file is `Gone` | Downloads need the size before they start |
| Errors | – | A failed `checkpoint()` is `Http(Stopped)` (as K.20) | `SourceError` has no cancel |

### K.23 T46: Aminet client

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Aminet` | not declared | `arl_online::aminet::Aminet::new(clock: Arc<dyn Clock>)`, `Default` with `SystemClock`; key and provider `aminet`; `refresh_after` 7 days | The clock decides whether the INDEX is a day old; tests use `FakeClock` |
| `list` | `INDEX`, conditional GET, daily at most | `previous` younger than a day → `Catalog { entries: [], complete: false, state: previous }` without a request. Else a plain GET of `https://aminet.net/INDEX`: `Cached` adds `If-None-Match` and serves its copy on 304 (7 MB kept in `<cache>/http`). `ListState.marker` is the `ETag` (else `Last-Modified`); the same marker as `previous` → no changes; else the whole list, `complete`. A body without the `\| Aminet index` header is `Format`. Lines are read in chunks of 1,000 with a `checkpoint()` between | An error page must not empty the list. On 2026-12-16: 7,809 `game/` packages, 5,116 kept |
| Filter | research: skip `data`, `hint`, `patch`, `edit`; Architecture m68k or generic | Kept: `2play`, `actio`, `board`, `demo`, `gag`, `jump`, `misc`, `race`, `role`, `shoot`, `strat`, `text`, `think`, `wb`, with archive, program or image extensions (`lha`, `lzh`, `lzx`, `zip`, `adf`, `adz`, `dms`, `iso`, `exe`, `run`, `tgz`, `gz`, `bz2`, `xz`, `7z`). Left out: name words `src`, `source(s)`, `doc(s)`, `manual`, `guide`; name words of other systems (`os4`, `aos4`, `amigaos4`, `aros`, `arosx86`, `mos`, `morphos`, `ppc`, `wos`, `warpos`, `warpup`, `i386`, `x86`, `amd64`) unless the name also says `68k`, `m68k`, `020`–`060`, `ocs`, `ecs`, `aga`; blocklist `game/shoot/AB3D2_TKG.lha` | `INDEX` has no architecture; 644 ports carry it in the name. The readme decides the rest lazily (below) |
| Entries | – | Id `<dir>/<file>` (`game/shoot/FatalM2.lha`); kind `Game` (also `game/demo`); title = file name without archive extensions, `_` as space; the short description as `descriptions[0]`; genre label by directory (`actio` Action, `board` Board Game, `jump` Platform, `race` Racing, `role` RPG, `shoot` Shooter, `strat` Strategy, `text` Text Adventure, `think` Puzzle); `2play` → `Players::TwoTogether`; link to the package page; `updated` = INDEX day (`Last-Modified`) minus the age, `None` at 999. One `RemoteFile` `https://aminet.net/<dir>/<file>`: `.adf`/`.adz`/`.dms` (also inner, `x.adf.zip`) → `Floppy`, `.iso` or `.iso.<x>` → `Cd`, else `None` with the setting hint `HardDriveUse::Installable`. `machine`: `Cd` with CD32 in name or short → `Cd32`; AGA → `A1200`; else none | Most packages are Workbench programs, not bootable disks; the hint tells the launcher they need a hard-drive setup |
| `RemoteFile::size` | – | In the list the INDEX's rounded size (`482K` → 493,568); `files()` asks for the first byte and takes the exact size from `Content-Range` | Downloads must check sizes from `files()`, not from the list |
| `details`, `files` | readme lazily | `details` reads `<dir>/<file without last extension>.readme` (also `x.iso.readme` for `x.iso.zip`): `developer` from `Author` without mail addresses, the readme text as description with the readme as address. `files` reads the readme only when the name does not show the classic Amiga (image, or a classic word). A readme whose `Architecture` names neither `m68k-amigaos` nor `generic` → `Gone`, and the package is noted in `<cache>/aminet/other-systems.txt` and left out of later lists. A missing readme or file (404, 410) is `Gone` | `SourceError` has no variant for "not for this machine" |
| Text | – | UTF-8, else ISO-8859-1 (older readmes and INDEX lines); control characters other than line breaks and tabs dropped | Some readmes hold ANSI codes |
| Errors | – | A failed `checkpoint()` is `Http(Stopped)` (as K.20) | – |

### K.24 T27: program

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Ui::new` | `new(app, display)` | `new(app, display, &Environment) -> Result<Ui, FontError>`: `FontSet::load(<data>/fonts)`; `Budget::of(class)` with the profile's class, else the environment's (memory), where a standard device becomes large above 1350 pixels high and small up to 720; `MediaPool::new(workers, DiskCache::new(<cache>/thumbs, disk), fonts)`, `TextureCache::new(textures, &media, &frames)`; app and media pool get the display's waker | `App` does not expose the environment; 6.6: the UI decides "large" by the screen |
| `Ui::run` | `run()` | `run() -> Result<(), DisplayError>`: the error of a display that did not come back within 10 s after a game | `arl` ends with 1; the kiosk service restarts it |
| `Ui` accessors | – | Also `width()` (canvas units, 1440–2520), `budget()`, `frames()`, `input()` (`&mut`) | Grid columns, thumbnail size, binding, text entry |
| Loop | 6.1 | One pass: `app.pump(4 ms)` first (results from before the waker was set), hand-over when `launcher().current()` is `ReadyForDisplay`, settings applied when changed, `animator.advance`, `textures.upload(display, 2)`, draw and present if the scene is dirty, `poll` (zero wait after a pump that did something or a frame request, else the minimum of `animator.wait` and `input.wait`, else none), `Resized` refits, `input.map`; `Action::Quit` returns. Navigator `act` and `update` are T26's | No timers of their own yet (toasts, slideshow, idle dim come with their widgets) |
| Hand-over | 6.1 | `release()`, `textures.forget_textures()`, `display_released()`; pump and `app.wait(None)` until `Ended`; `acquire()` again every 200 ms for 10 s; wakers set again, the screen fitted again | The emulator's hold on the screen may outlast its process |
| Scaling | `ux.md` 1.3 | Root: scale `min(h / 1080, w / 1440) × (1 − fit / 100)`, canvas width `min(w / unit, 2520)` units, centred, clipped to the canvas; `input.set_screen` with the same values. Applied at the start, on `Resized`, after `acquire` and when `screen.fit` changes; `controllers.confirm_with` and `screen.motion` are applied the same way | – |
| `Install` | `locate(root)` | `ARL_INSTALL`: `<root>/data`, else `<root>/assets` (repository). Without it: the executable's folder if it holds `data/`, `Contents/Resources` beside `Contents/MacOS`, in debug builds the repository the binary was built from, else the executable's folder. Also `fonts()`, `gamepad_mappings()`, `emulator()`: `emulator/amiberry[.exe]`, `emulator/Amiberry.app` on macOS, else the last `*.AppImage` by name | `Environment::native` (T20's `context.rs`) still looks only for `emulator/amiberry` itself; it should call `Install::emulator()` |
| `device.json` | J | `DeviceFile::next_to(program).read()` in `arl-app`: no file or a damaged one gives the defaults; a key whose value cannot be read is left out alone (logged); relative paths with a folder count from the file's folder, bare names are looked for on the search path. `display` chooses the backend at run time (`sdl2` fails as "not in this build" until T61); `kiosk` or `screen.fullscreen` opens full screen; `emulator` is read, not used yet | Input from files is parsed with fallbacks |
| Command line | `arl scan`, `list`, `play` | `arl [--home <dir>] [--verbose] [scan \| list \| play <game>]`, `-h`/`--help`, `-V`/`--version`; `ARL_HOME`, `ARL_INSTALL`. Exit codes 0, 1 (failed), 2 (usage), 70 (panic on the main thread). All wait for `Startup::Ready`. `list`: `id`, title, year, tab-separated, by sort title. `scan`: `rescan` of every source that is not online, waits until `jobs().running()` is empty, then name and game count per source. `play`: by id or `TitleKey`, `check`, `play`, `display_released()` at `ReadyForDisplay`, waits for `Ended`. Notices go to standard error (debug form); prompts are answered (`RebuildDatabase` → `Rebuild`, others `Cancel`) | No `clap` (section 1) |
| `Logger` | 7.2 | `Logger::new(verbose).install()`, `set_folder(<log>)` once the environment is known (the lines from before are written then). Info and above; with `--verbose` also Debug of targets `arl*` (not of TLS and HTTP libraries). Standard error: errors always, everything with `--verbose`. Every `scheme://` address loses its `?query`. Times in UTC. `lines()` (last 500) | The UI has no way to the logger yet: Settings › Show log needs one (e.g. a handle passed to `Ui::new`) |
| Panic hook | 7.1 | `Logger::catch_panics()` replaces the default hook: logs thread, message and place (with a backtrace when `RUST_BACKTRACE` asks), and ends the process with 70 only on the thread that installed it | K.14: the hook runs before a lane catches a worker's panic |
| Controller files | `data/ui/gamecontrollerdb.txt` and "the user's file" | `assets/ui/gamecontrollerdb.txt` from `mdqinc/SDL_GameControllerDB` commit `f0e9ec4` (2026-12-16), licence `assets/ui/gamecontrollerdb-Zlib.txt` (zlib, Sam Lantinga); the user's file is `<config>/gamecontrollerdb.txt`, read after it | SDL's format and name |
| `arl-app` dependencies | core, ui, display-sdl3 | Also `arl-model`, `arl-observable` (`List::snapshot`, `TitleKey` for the subcommands) and `thiserror` (`UsageError`) | The command line is a client of `App` like the UI |

### K.25 T23: ROMs

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Roms` | `new(&Context)` | Also `with_table(ctx, RomTable)` (`new` uses `RomTable::standard()`). Searches this device at once, a stick when it joins `Library::sources()` (kind `Stick` with a root), this device again when `emulation.rom_folder` changes. A source that leaves `sources()` (also by `Reset`) takes its ROMs along; its running search is cancelled | Tests with generated ROMs and a test table. `Sources` (T29) need not start ROM searches, and `Roms` does not need `ScanUpdate::Roms` |
| Places | 4.10 | Stick: `Kickstarts/`, the root, `THEA1200/Kickstarts/` (`from_thea1200`), `roms/`; names without case; no folders below them. This device (`SourceId::Device`): `<data>/roms`, `Platform::rom_folders()`, the folder of the settings, each once. Files in name order; a file is read whole only when size and head fit (`RomImage::fits`); `rom.key` only from the same folder. Encoded files without a key and ROMs the table does not know are logged and left out | A stick formatted with ext4 keeps the case of names |
| Search job | `JobKind::RomSearch` | Lane `Cpu`, priority `Interactive`, not visible, can be cancelled; a new search of a source replaces the one that runs. `scanning` is true until the results of all searches are in the set | A scan holds the source's disk lane for minutes |
| `RomSet` list | in the order found | Sticks in the order of `sources()`, then this device; changed step by step, so a search that finds the same ROMs changes nothing | – |
| Notices | `RomFound { version, source }` | New ROMs are those neither in the set nor stored for the source in the database (`CacheDb::roms`, compared by identity). `RomFound` once per search of a stick with new ROMs, with the newest new Kickstart; none for this device. `Thea1200Roms` when new ROMs come from `THEA1200/Kickstarts/`, at most once per run, so once while the database is kept. `check_again` that ends with an empty set emits `Other { what: "Kickstart ROM" }` with `NoticeAction::GetRoms` (not at start; First start shows it). After a search, `set_roms` stores the source's ROMs when they differ | Without the database each insertion of a stick would toast again. A notice kind for "no ROM found" and a list of versions in `RomFound` would be T20's |

### K.26 T24: launcher

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Hints` | `quit_chord, quit_key, disk_swap` | Adds `menu_key` (`HostConfig::MENU_KEY`, F12); `quit_key` is `HostConfig::QUIT_KEY` (F11). Chords in SDL's buttons: quit `(Start, Back)`, next disk `(Start, RightShoulder)`, when the swapper has more disks than the drives | HOME is Start and MENU is Back (`ux.md` 5, as K.19); T55's controller files must use the same |
| `Launch` | identity `PartialEq` | Also `Debug` (game id and phase) | Tests compare `current()` |
| `Launcher::play` | – | While a launch is in progress it returns that launch. A failed check gives a launch that is `Ended(DidNotStart)` at once (`RomRejected`, `MediaUnreadable`, `NotLaunched("… bytes needed, … free")`) and does not become `current`. `current` is `None` again before the phase becomes `Ended`, so a listener can start the game again | One start at a time |
| `Launch` steps | `Unpacking`, `GettingWhdload`, `Starting` | `Unpacking`: a job on the source's disk lane, progress by bytes. `GettingWhdload`: follows `Launcher::whdload()`, fetches when `Missing` or `Failed`; a failed fetch ends with `DidNotStart { WhdloadMissing, log: [reason] }`. `Starting`: the ROM folder links, on `Disk(Device)`; the configuration is written by `Emulator::run` (K.16). `cancel()` works in `Preparing` and `ReadyForDisplay` (job cancelled, `Ended(Cancelled)` at once); `display_released()` only in `ReadyForDisplay` | – |
| `ExtractionCache` | named | `arl_core::launch::ExtractionCache`: `new(root, limit)`, `root`, `limit`, `size`, `key(&[&FileRef])` (16 hex digits of FNV-1a over the files' JSON: a changed size or time gives a new key), `folder(key)`, `contains`, `hold`/`release` (a held entry is never removed), `add(key, size)`, `mark_used`, `load` (at the start), `make_room(needed)`. Entry `<cache>/extract/<key>/<n>/<name>` (n: the file's place in `Media::files`); a file `complete` marks a finished entry, its time is the last use (order after a restart); unfinished entries go at `load`. Limit 2 GiB, 512 MiB on small devices; cleaned at the start, before unpacking (room for the new entry) and after each launch | Unpacking reads the stick on its own lane; the index is shared under a mutex |
| Extraction | rows of 4.11 | `Media::needs_extraction` decides; then every file of the media that is inside a container is unpacked (loose ones stay). A cue sheet brings the `FILE`s it names, from its folder in the container. Container types by `FileType::detect` on `CD_HEAD` bytes; members are unpacked into memory only up to the cache limit. Unpacked floppy images are read-only. A WHDLoad `.lzh` gets a link named `.lha` in the cache (Amiberry 8.5 autoloads only `.lha`); `.lzx` and folders are passed as they are (8.5 then reports `MediaUnreadable`; `probe()` is not asked) | A read error is `DidNotStart { MediaUnreadable, log }`, a write error `NotLaunched` |
| `LaunchCheck::NoSpace` | – | `needed`: the recorded sizes of the files to unpack, 0 when the entry is cached; `free`: the free space of the platform volume that holds the cache plus what the cache holds. Checked only when `Platform::volumes()` lists that volume (on Linux only `/media`, `/run/media`, `/mnt`: portable mode on a stick) | No statvfs in `arl-core` |
| `LaunchCheck` order | – | Chosen copy local (else `FilesUnreachable`), ROM (`best_for`, else `RomMissing` with `needed_and_found`), source connected with a root and every file there (else `FilesUnreachable`), space | `ux.md` 2.7 checks the ROM first |
| `LaunchPlan` | 4.11 | `machine`: `EmulatorSettings::machine()`, video from `Settings.emulation.video` where the origin is `Default`. `roms`: the Kickstart, then `RomSet::extended_for` (K.13), where they were found. `rom_folder`: `<data>/amiberry/roms` with symbolic links to this start's ROMs (a WHDLoad start: all ROMs of the set) and the `rom.key` (any case) from beside the first encoded one; the last start's links are replaced, files Amiberry put there stay; when links cannot be made, the chosen Kickstart's folder. `saves`: `<stick>/.arl/saves/{whdload,states,screenshots,disks}` and `<stick>/.arl/emulator/conf` on a writable stick, else the same below `<data>/sticks/<uuid>/` (read-only stick) or `<data>/` (device). `amiga_drawer`: `<install data>/amiga` when it is a folder, not for WHDLoad. `overrides` stay empty | K.16: Amiberry copies AROS and MT-32 files into `rom_path`. `Settings.emulation.picture` and `machine` are not applied: the plan has no field for the picture, and every variant has a guessed model |
| WHDLoad state | 4.11 | `Unknown` until a job at the start (with `ExtractionCache::load`) reads `Emulator::whdload_state()`. `fetch_whdload()`: a visible `WhdloadFetch` job on `Net("whdload.de")`; `Fetching(progress)`, then `Ready` or `Failed(failure)` (the job fails as `Offline`, `ReadOnly` or `Failed`). Fetched by itself while `Missing` when a game with the WHDLoad format is in the library (added, changed, reset), not again after a failure | "and the network is up" is not checked: the network state is `App`'s; a fetch without network fails as `Offline` |
| Play data | – | `Normal` and `Crashed` set `last_played` (the clock) and add 1 to `play_count`; the game's row goes to the database (`CacheDb::set_games`) | Pegasus `x-arl-played` and `x-arl-last-played` are left to the writer of T29 |

### K.27 T29: sources and sync

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Sources` | `list, eject, rescan, set_download_target, download_target` | Also `set_scanner(Fn(ScanOrder) -> Scan)` and crate-private `load(then)`; `App::load_library` calls `load` and sets `Ready` in `then` | Tests give scripted scans; start-up (5.1) |
| Scan interface | `Scanner` is a `Task` (4.3) | `sync::ScanOrder { source, root, folders, writable, known: Fingerprints }`, `ScanEnd = Result<(), SourceFailure>`, `Scan` (a boxed `Task<Update = ScanUpdate, Done = ScanEnd>`; an `Err` fails the job). Paths found are relative to `root`: a stick's mount point; `/` for this device, whose paths are absolute. A missing folder is empty. Until T28 the default scan (in `LibrarySync::new`) finds nothing: T28 or T32 puts the `Scanner` there | T28 is not on `main` |
| Start-up | 5.1 | `Ready` when the known games of this device and of the volumes mounted at the start are in the library; scans go on after it. A start-up volume that is gone is not waited for | Games restored from the session are there at `Ready` |
| Volume watcher | K.3 | `VolumeWatcher` sends through `Jobs::feed`; `MountedSticks` lives on the watcher's thread, so marker reads and writes stay off the main thread. A displaced copy is removed and connected again with its new id. Polls every 20 ms in `arl-core`'s tests | – |
| This device | one source over the device folders | `Source` with root `/`, writable, name `""`; a change of `device_folders` rescans it | – |
| Scan job | – | Started at once by `rescan` (visible, can pause and cancel, lane `Disk(source)`), so `Jobs::running()` and the source's `Scanning` state show it before its fingerprints are read; its task waits for the `Scan` made when they are | `arl scan` (K.24) waits until `running()` is empty |
| Order | – | Every scan update and the scan's end go through the `Db` lane (lookups, or a read that does nothing) before their writes, so writes keep the order of the updates and the end comes last. Answers for a source no longer listed are dropped (fingerprints too, so those files are read again) | – |
| Found copies | 3.3, K.13 | Key `Title { TitleKey::of(name.title), name.year, kind }`. A copy whose files have a stored variant keeps its id, game and user settings; else it joins the library's game with the key, else the stored game, else a new row: title from its Pegasus block, else the file name; `sort_title` = the title key with numbers padded to 5 digits; year, publisher, languages from the name; `added` now. In a batch the WHDLoad copy comes first, so it names a new game; a game is not renamed when another copy becomes chosen | No metadata yet (T43) |
| Pegasus files | 4.9 | One block per game and folder: `file`/`files` (the game's files there, added to what is listed) and the user data (`x-arl-favourite`, `-played`, `-last-played`, `-added`, `-chosen` = the chosen copy's first file in that folder). Written on `Disk(source)` (after a running scan) for new copies and when favourite, play count, last played or the user's choice change; only on writable sources, never into a folder that does not exist. Read on the `Db` lane for copies new to the database; their data is added as or / larger / earlier | Every copy's block holds the game's data |
| Database merge | K.13 | Loading stores a copy again under the library's game when its stored game has another id. The database side of `Library::set_key` is not done (T43): `CacheDb` cannot move a variant without its whole row, and `Variant` does not keep `embedded_ids` | – |
| `eject` | refused while a job writes | `Busy(kind)` while a job with subject `Source(id)` is in `Jobs::running()` (a scan too); `Busy(Internal)` while Pegasus writes are queued; `NotEjectable` for other sources and `PlatformError::NotSupported`; `Failed(text)` else. Emits `EjectDone` or `EjectRefused` | – |
| `download_target()` | – | The chosen source while it can hold downloads, else the only one that can, else none (ask). Tick and target are stored in the source row | `ux.md` 2.9 |
| `FirstWritableStick` | database on the first writable stick | In memory from the start; the first writable stick's `.arl/library.sqlite` replaces it (ids go on from the larger); when that stick goes, in memory again | Found games need a database |
| Notices | 5.3 | `SourceConnected` for sticks; `ScanFinished` for sticks, and for this device when it found copies new to the database (`new`); `SourceRemoved { hidden }`, or `SourceRemovedWhileWriting` with Pegasus writes pending; `Other { what: "stick" }` for a marker that cannot be read | This device is scanned at every start |
| Not done | 4.2 | `ScanUpdate::Roms` is ignored (`Roms` searches each source itself, K.25); metadata queue for new games (T43); "never while a game runs" for Pegasus writes (`Sources` does not see the `Launcher`); downloads to a stick in the eject check (T48: their subject is the game) | Other tasks' services |

### K.28 T22: browsing

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Visibility::new` | `new(sources, filters)` | `new(sources)`; `set_filter(Fn(&Game) -> bool)` takes the test of the View panel's filters and notifies `changed`; `shows(&Entry)`. A game counts if a copy is on a ticked source that is local, or online with the switch on; a source that `Library::sources` does not list counts as ticked. `Entry::Copy` counts by its own source, ticked or not (`ux.md` 2.3: Folders lists every source) | `Filters::new` (T49) is still `todo!()`; T49 passes its test to `set_filter` |
| `Browser::filters`, `search` | – | Made at the first call, so they panic until T49 writes `Filters::new` and `Search::new`. `state()` reads filters only when they were made; `restore` makes them only for a state with ticked values | The browser works without T49 |
| `Browser` | – | Adds `tree(id)` (also a tree without visible games) and `enter_all(&category)` (the view of an "All" entry). `enter` takes a category of any tree and switches to it (search results). `restore` keeps a path whose categories are not there yet and enters as much of it as appears, until the user moves; meanwhile `state()` gives the wanted place. An "All" view is stored as its node | K.14: the browser is restored before games are loaded |
| `LibraryView` | – | Adds `is_all()`. Entries: "All" while the node has visible children, the visible children, then the node's visible entries; the "All" view has only games (of the node and all nodes below). The entries are sorted before they are filtered, so a change of switch, ticks or filter does not sort again. `game_count` counts games (two copies in one folder are one); sections use the system clock | – |
| `CategoryTree` | `id, count, root` | Adds `node(&CategoryId)`, `contains(&Category)`. Nodes are made when a game needs them and stay while the browser lives (hidden at count 0), so an open or restored category keeps working when a stick is pulled and put back | – |
| `Category` | `has_all` given | `has_all()`: every node of a tree with levels can have "All"; true while it has children with visible games. `count` and `mosaic` are published once per turn; mosaic: games with a cover image first, then by rating, then by id | – |
| `CategoryName` | – | Adds `Source(SourceId)` for the top level of Folders; name and state come from the `Source` | "This device" is a word of the UI |
| `Classifier` | `place`, `affected_by` | Adds `follows_copies()` (Folders: placed by copies and placed again when they change) and `order(a, b)` for children: genres in the order of `metadata.md` 3.3 (ids of 3.4), unknown genres after them by id; decades and years ascending; publishers and folders A–Z without case and accents; sources: this device, sticks, online sources, each by name; players, models, controls and kinds in declared order; languages by code | – |
| Trees | `ux.md` 2.2 | Applications, demos and disk magazines are listed in "Apps and demos", "Recently played", "Favourites", "Recently added" and Folders; All, Genres, Years, Publishers, Players, Amiga model, Controls and Languages list only `Kind::Game`. Without a genre a game is under `other`; without year, publisher, players, models, controls or languages it is not in that tree. "Recently added" lists every game, newest first. Models: A500, A500+, A600 → A500; A1200, A4000 → A1200. CD32 pad → joystick; a light gun has its own node. Publishers that differ only in case are one. `TreeId::all()`, `default_sort()` (date order for the two "Recently" trees, else A–Z), `is_flat()` | – |
| Ids | `CategoryId` "genre:shooter/shmup/horizontal" | `<tree>:<path>` with tree `all`, `played`, `favourites`, `added`, `genre`, `folder`, `year`, `publisher`, `players`, `model`, `controls`, `language`, `kind`; e.g. `folder:stick-<uuid>/games/action` (folded path; `device`, `online-<key>`), `year:1990/1991`, `publisher:<lower case>`. `EntryId`: the kind in the top 4 bits (game 1, copy 2, category 3, all 4), then the game id, the variant id or 60 bits of FNV-1a of the category id; the same in every run | – |
| `SortOrder` | – | Total orders: the section key first, then the title (A–Z), then the id. A–Z: "#" (first letter or digit is a digit or not A–Z) before the letters; leading signs skipped; Latin-1 accents folded. Unknown years, ratings and last-played dates go last in both directions. Stars: the rating rounded down. Date sections by age: under 1, 7, 30 days, then `Earlier` | Each section is one run of entries |
| Folders | `ux.md` 2.1: a multi-game archive is a folder | The tree uses `Variant::folder` | The scanner (T21, T28) must give the copies from a multi-game archive the archive's path as their folder |
| Cost | – | Release, 10,000 generated games: building the 13 trees 0.1 s; a change of a game about 4 µs; a change of switch, ticks or filter tests each game once and counts again only those whose visibility changed (about 10 ms when half of them change) | – |

### K.29 T25: widgets A

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| Types | designed by the task (K.1) | `widget::tile::{Face, TileLook, Tile}`, `widget::grid::{Grid<T>, Faces<T>}`, `widget::marquee::Marquee`, `widget::backdrop::Backdrop`. Each implements `Widget`; the same methods also exist generic over `Stage` (`Grid::update`, `act`, `focus`), so tests run them without a `Ui` | `Ui` needs an `App` |
| `Faces<T>` | "grid of `Browser::view()`" | `Grid<T>` shows any `Rc<dyn List<T>>` through a `Faces<T>`: `id(item) -> EntryId`, `face(item) -> Face`, `watch(item, &Watch) -> Subscriptions` (default: none; `ListChange::Changed` also refreshes a face). `Face::Cover(ImageSource)`; `Face::Category { covers, name, count }`, no covers: the dots of "All …". `Face::game(&Game)`: box front or other image as file, else generated (with the screenshot when the cover is one) | Category names and counts need the screen's texts: T30 implements `Faces<Entry>` |
| `TileLook` | 6.6: rings and glow "made once at start" | `TileLook::new(display, scale, thumb)`: `Budget::thumb` and three white nine-part textures made with `Shape::nine_patch` at the root's scale (plate radius 6; ring 4 wide, 4 away; glow 48); `drop_textures(display)`; `Grid::set_look` and `Tile::set_look` take a new one | The texture cache makes no shapes; the textures go with the display |
| `Grid` | 6.2 | `new(stage, parent, list, faces, &frames, width, look)`, focus on the first item. Columns of `ux.md` 1.4 from `width`, block centred; tiles clipped at y 226; glows in an unclipped layer behind the tiles; both scroll by whole rows (`GridScroll`). Tiles for the top row + 3 visible rows and 2 rows on each side, made visible rows first; images `Visible` there, else `Near`. The focused row is the first or second visible row | – |
| `Grid` actions | – | `focus(direction)`: `Edge` at the borders, Down to a shorter last row goes to its last item; the owner calls `nudge(direction)` for an edge it does not use. `act`: directions, `PageUp`/`PageDown` (2 rows), `First`/`Last`, `Wheel` (a row per notch, positive up), `Point` (the tile under it); else `Handled::No`. `set_focus(index, animate)`: scrolls up to 3 rows, farther fades in at the new place (`JumpIn`; the fade-out of row 16 is left out). `set_active` (focus look only while the grid has the focus), `set_held` (from `InputMapper::repeating`: `FocusHeld`, no new image requests, cached covers still show), `set_width`, `focused()`, `focused_id()`, `focused_index()`, `focused_tile()`, `tiles()`, `position(id)` | – |
| List changes | "focus stays on its entry" | The focus follows its item through insertions, removals, moves (also out and in again in one round) and resets (found by id); when the item is gone, the item now at its index, or the last one. The focused row keeps its place on screen (content moves by whole rows, tiles stay). Added tiles come in (`TileAdded`), removed ones fade out (`TileRemoved`), the others move (`TileMoved`); after a reset they only move | `ux.md` 2.1, changes while browsing |
| `Tile` | – | Plate (`surface-hi` until the cover has faded in, `surface` under a category), cover (`Recipe::Thumb(look.thumb)`, `CrossFade::arriving`), category face (2×2 mosaic of `S160` thumbnails cut to 108×88 with `surface` dividers, or 3×3 dots; name meta SemiBold in 2 lines, count meta `text-dim`, centred below), `badge()` slot (40×40, 8 inside the top-right corner), ring, glow (ambient colour at 50 %, `text-faint` without one). Focus: scale 1.10 and raised, ring, glow; reduced motion: ring only | – |
| `Marquee` | – | `new(scene, parent, width)`, `show(stage, title, facts, colour)` (old lines out with `MarqueeOut`, new ones in from 8 below with `MarqueeIn`; the same item changes nothing), `set_count` (right-aligned; the fact lines end 48 before it), `set_width`. The owner calls `show` when the focus rests. No cloud icon before online facts (no icon atlas yet) | – |
| `Backdrop` | – | `new(scene, parent, width, &frames)`, `show(stage, source)` (now, `CrossFade::over(Backdrop)`), `show_after_rest(stage, source)` (300 ms after the last call; a timeline is the timer and marks a `Watch`), `clear`, `set_width`. `Recipe::Backdrop` stretched over the canvas | – |
| Not built | rows 6 (idle dim) and 14 (press); "Titles under covers" | Not in T25's row; `Tile::root()` is public for a press animation | – |

### K.30 T21: formats D

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Listing` | `{ folder, container: Option<FileRef>, entries }` | `container: Option<ListingEntry>` (the container's own entry, with its type). `entries`: files only; in a container its members at any depth (`FileRef` = the container's path, `inner` + member name), in a folder the files below `folder` (directly, or also in subfolders). `Listing::read(container, folder, outer)` lists an opened container with types and heads (`HEAD`, `CD_HEAD` for a large `Unknown`; an unreadable member is left out). `games()` runs the chain, gives a container with several games the archive's path (+ inner folder) as `folder` (`folder_of`), then `LocalMedia`. `place(file)`: the path inside the listing | The CD and WHDLoad rules need the container's type; one call for the scanner |
| Recognisers | named | `WhdloadRecogniser`, `CdRecogniser`, `HardFileRecogniser`, `FloppyRecogniser` (unit structs, re-exported) | – |
| WHDLoad | 4.3 | One package per folder with slaves (`WHDLOADS` in the head); several slaves are variants. An LHA (or LZX) listing with one package is the package (`packed: Lha`, `file` = the archive; it claims the whole archive). Otherwise `packed: Folder`, `file` = the folder (in a folder listing its path, in a container the container with `inner` + folder); it claims its folder and `<folder>.info`. Name from the archive or folder name; a missing year from `ws_copy`. An unopenable `.lzx` named with a version ("Name_v1.2") is a package without slaves | `formats-and-storage.md` 7.2 |
| CD | 4.3 | An ISO listing with `CD32.TM` or `CDTV.TM` at its root is one CD game (`file` = the ISO) and claims all entries. A cue sheet with all its `FILE`s present (case-insensitive, its folder) is a CD (`Cue`, `audio_tracks` from the sheet), a CHD too; CDTV when "cdtv" is in the path, else CD32. An ISO in a listing is not claimed: the scanner lists it as a container | The trademark file is only in the ISO's own listing |
| `DiskGrouper` | "Strategy" | `DiskGrouper::new(root)`, `add_image(path, bootable)`, `add_playlist(path, Playlist)`, `sets() -> Vec<DiskSet>`, `archive_sets(archive)`; `DiskSet { key, name, disks, saves, total, playlist }`, `SetDisk { image, index, label }`. Groups per folder by stem (case-folded, `_ - .` as spaces; dump flags stay). Strong (`Word`, `Short`) always; weak only as 1..n of one kind with at most one bootable disk; a second disk of one number starts another copy. Saves join the first set of their stem; a bare "Save.adf" the one other set of its folder; a save numbered in a TOSEC total is not counted (game disks renumbered). Names: the folder's (or `root`) when the stem is empty, the stem's for a weak sequence | No regular expressions; names come from T12's `FileName` |
| Archive rule | in `FloppyRecogniser` | In `DiskGrouper::archive_sets`, called by `FloppyRecogniser` for container listings: one set when 1–5 images (8 with "of 8") of one stem, plus single intro/boot (first), data/player (last), save disks, with unique disk numbers, and the stem's compact title key like the archive's (common prefix ≥ 60 % of the shorter, or contained) or the numbering complete. A set named like the archive takes the archive's name, with year, publisher, languages, chipset, video and version from the disks where the archive's name has none | The rule needs the disk markers the grouper holds |
| `LocalMedia` | `LocalFiles` (`metadata.md` 5) | `LocalMedia::new(listing, claims)`, `add_to(games)`, `is_media(entry)` (pictures, texts, `%PDF`; not `metadata.pegasus.txt`, `._*`, `__MACOSX/`). A file goes to the deepest WHDLoad folder it is in, else to the game next to it (several: the one whose compact title key starts its name, longest first), else to the only game of a container. Texts by the head: 100 B–256 KiB; `file_id.diz` and names with bbs, cracktro, greetings, download, www, licen, copying skipped; title (full or main key words, one edit per word of 5+ letters, or up to 4 words joined = compact key) +3, publisher +1, year +1, scene noise −1 each (max −4); score ≥ 3, `.nfo` ≥ 4. Kind: `Manual` by name (manual, anleitung, handbuch, manuel) and for PDFs; `Instructions` over 2 KiB or with keys, controls, load, level, whdload; else `Readme` (the description). Pictures: size from the PNG, GIF, JPEG or ILBM head (unknown when the JPEG frame lies beyond it); under 200 px skipped; back/disk/label/cart → `OtherImage`, screen/shot/snap/title/ingame or landscape or an Amiga screen size → `Screenshot`; of the rest (cover/box/front/folder/scan first) the best by portrait shape, title in the name, size, PNG/JPEG is `BoxFront` and comes first | The heads the scanner reads are enough; no extra reads |
| `ScannedGame` | – | `kind` is always `Game`; `embedded_ids` empty (the scanner reads Pegasus files); `Disk::volume_name` none (the root block lies beyond the head), `bootable` from the ADF bootblock; all `hashes` empty (pass 3) | – |

### K.31 T40: reference index, matcher, AmigaVision, WhdloadDb

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `ReferenceIndex` | no constructor | `ReferenceIndex::new(Vec<Reference>)`; `Reference { ids, archive, install, title, year, publisher, developer, hashes, slaves }` (crate root) with `whdload_name(archive)` ("Turrican2_v2.3_0029.lha" → "Turrican2") and `clean_title(title)`. A game's title is that of its first reference, its year the earliest | Providers deliver their bulk data as references |
| Joining | records that share an id | `av` ids always join; `hol`, `lemon`, `wd`, `demozoo`, `pouet` and other sites only when the titles fit (same main title, one compact key starting the other, or a shared word of 4+ letters that is not a number). Then the archive name, the install (`<WHDLoad name>/<folder>`) and `whdload:` names, from the most exact: each joins all its references when they name at most one game with strong ids, else only those without | AmigaVision has wrong ids now and then ("Discovery & Data Disks" has the hol id of Monkey Island 2); demos and games share WHDLoad names (Odyssey, Rampage) |
| `KnownGame::id` | stable | The game's id by site (`hol`, `lemon`, `wd`, `av`, `openretro`, `demozoo`, `pouet`, `whdload`, others), then the lowest number, among the ids no earlier game has; installs whose name other games share get `install:<name>/<folder>` (22 in the full data). `get` finds a game by any of its ids; an id that two games list belongs to the first | A stored key stays valid when new data brings a better id; T43 can map a stored key to `get(..).id` |
| Titles of bulk data | `TitleKey::of` | Brackets that make a title another product (demo, intro, outro, cracktro, preview, pre-release, beta, editor, utility, story, save, tuneshow) count as words of the keys; other brackets (flags, companies) are dropped as before | Amiberry's "Turrican 2 (Demo)" install would tie with the game |
| `by_slave` | by slave name | By the compact key of the name without folder and `.slave`; indexes the default slave, the install folder and the WHDLoad name | `metadata.md` 2.5 step 3 compares compact keys |
| `Matcher` | – | `Matcher::CANDIDATES` = 5. `EmbeddedId`: ids of one game are sure, an id the index does not know is sure too, ids of several games are candidates. `Hash`: SHA-1 of archives and disk images. `WhdloadName`: the slaves, and the title of a WHDLoad copy; a name of 2–3 games gives candidates, of more says nothing ("GenericKick31"). `ExactTitle`: year (±1) or publisher must agree; the whole title before the title without subtitle. `Fuzzy`: Levenshtein ratio of the sorted words and of the compact keys, the title without subtitle × 0.95; year ±1 +0.03, other year −0.05, publisher +0.03; differing numbers cap the score at 0.8. An unsure result has the candidates of all steps in step order; a sure one none | 4.4 |
| `AmigaVision` | not declared | `AmigaVision::open(snapshot, saved)` reads the newer file (by modification time), `references()` (preferred versions first, titles without brackets first), `ID` "amigavision", `FILE` "amigavision-titles.csv". `refresh` gets the file from the GitHub repository (conditional through `Cached`), saves it to `saved` and keeps the titles on any failure. `record`: the row with the copy's slave, chipset and language, else the preferred version; settings from `hardware` (CD32, CDTV model; ECS, AGA chipset; 020, 030, 040/060 CPU), `ntsc` 1 and 2 (NTSC; 3 is a pixel aspect), `gamepad` 1 (CD32 pad in port 1) and 2 (joystick in port 0); `note` as instructions; `subcategory` as genre labels | `slave_args` is not passed on: neither `SettingKey` nor `MetadataRecord` has a place for it |
| `WhdloadDb` | not declared | `WhdloadDb::open(whdboot_folders)` reads `<folder>/game-data/whdload_db.json` of the first folder that has one (the user's, which Amiberry updates, before the bundled one); `ID` "whdload-db", `FILE`. `record`: the entry of the archive's SHA-1, else the game's newest install with the copy's slave, else its main install. Settings from `chipset`, `cpu`, `clock: max`, `jit`, `ntsc` and ports other than `joy`; `custom_controls` as `ControlLine { Joystick, input: SDL button name ("b", "leftshoulder"), action: as written }` | Joysticks in both ports are WHDBooter's default |
| `Providers::all` | – | Still `todo!()`: `provider/mod.rs` belongs to T00, and the factory needs the cache folder and Amiberry's WHDBooter folders, which its signature lacks | For T43 |
| Pegasus id table | `x-arl-id-<site>` | Unchanged; the new sites `demozoo`, `pouet` and `install` use the site as prefix | – |

### K.32 T26: widgets B and navigation

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Screen`, `Overlay`, `Transition` | take `&mut Ui` | Generic with a default: `Screen<U = Ui>`, `Overlay<U = Ui>`, `Transition<U = Ui>`, `Navigator<U = Ui>`; code for the `Ui` writes `impl Screen for …`, `Transition`, `Box<dyn Screen>` as before. `U: Host`, a `Stage` with `texts()`, implemented for `Ui` (`screen/mod.rs`) | Tests run the navigator and the dialog on a stage of their own, as with T18's `Stage` |
| `Screen`, `Overlay` | `enter, leave, update, act, hints` | Also `root()` (the group of the nodes, valid after the first `enter`); `Overlay::scrim() -> Scrim` (`Panel` by default, `Dialog`) | The navigator puts the roots into its layers and removes closed ones |
| `Transition` | `Stay, Push, Pop, Replace, Open, Close` | Also `Pass`: "not for me", the next in the chain gets the action | Chain of Responsibility needs "not used" apart from "used, nothing changes" |
| `Navigator` | 6.3 | `new(ui, first, global)` (`global: FnMut(&Action, &mut U) -> Transition<U>`, the end of the chain), `act(&action, ui)`, `update(ui, now)`, `wait(now)` (until the next toast goes), `add_toast(ui, text)`, `toasts()`, `set_device(ui, device, confirm)`, `set_hints_shown(scene, on)`, `hints()`, `screens()`, `overlays()`. Layers under the scene root: screens, overlays with one scrim (black, opacity 0.6 or 0.7) right below the top overlay, hint bar, toasts | – |
| Order | – | Push: top `leave`, new `enter`. Pop (ignored on the first screen): top `leave`, the one below `enter`. Replace: top `leave`, new `enter`. Push, Pop and Replace close all overlays first. Open: `enter`; Close: `leave`. An overlay covered by another gets no `leave`. Roots of closed screens and overlays are removed `Navigator::LINGER` (400 ms) later; they stay above the scrim while they leave. A click beside the top overlay reaches it as `Back` | A screen does not know whether it is covered or closed; the longest way out (Details closing) is 300 ms |
| Canvas width | – | Read from the scene root's width (set by `Ui::fit_screen`), at least 1440 | Works the same on a test stage |
| Toasts | `ux.md` 2.12 | Top 134, right edge at the safe margin, 560 wide, body text in up to 2 lines on `surface`, no icon. The newest below the others; with a fourth the oldest goes early; 5 s from the first `update` after they came | – |
| Widgets | 6.2 | `Button` (`Look::RAISED`, `Look::FLAT` for the top bar; `set_insets` for an owner's icon or count, `set_max_width`, `press`, `ink()`), `Row` (value, arrow, tick box, current mark, disabled), `Switch` (two knobs cross-fade; `set_width` stretches the halves in proportion), `Toast`, `HintBar`, `TopBar`. Methods generic over `Stage` (`TopBar::new` over `Host` for its words); `Widget` implemented for those, delegating. Owners set what they show (`TopBar::set_path`, `set_online`, `set_filters`, `set_activity`) and do what a press stands for: `act` returns `Handled::Yes` for Accept, the owner reads `focused()` | Model objects such as `Browser` and `Visibility` are bound by the screens |
| `Panel` | "panel shell" | `new(stage, parent, Side, width, title, closes_with)`, `open`, `close`, `push_list(title)` (way back "View  ›" above the title), `pop_list`, `add_heading(text, aside)`, `add_row`, `add_switch`, `add_divider`, `add_note` (each returns the index), `row(i)`, `switch(i)`, `clear`, `focus`, `set_focus`, `act -> PanelEvent { Used, Chosen(i), Close, Pass }`: Up/Down past headings and disabled rows, L/R and Home/End to the ends, wheel, pointer, Back and the inward direction a level back or close, `closes_with` closes; full screen, quit and help pass. The list scrolls to the focus. The overlay that uses it implements `Overlay` | Browse by, View, Menu, Activity, versions and chooser fill it differently |
| `Dialog` | 2.12 | An `Overlay`: `Dialog::new(title, text).details(technical).width(w).button(label, then).safe().cancel()`; `then: FnMut(&mut U) -> Transition<U>` (`Close` closes it, `Stay` keeps it open). Focus on the safe button, else the cancel one, else the first; "Details" is a button after the choices that shows the technical text; Back and a click beside it choose the cancel button (none: nothing); full screen, quit and help pass | – |
| Hint glyphs | 1.7 | Characters of Inter: Ⓐ Ⓑ (swapped with "Confirm with" right) Ⓧ Ⓨ, on THEGAMEPAD Ⓛ Ⓡ Ⓗ Ⓜ, arrows; framed key names: Xbox `LB`, `RB`, `LT`, `RT`, `Start`, `Back`; keyboard and mouse `Enter`, `Esc`, `F4`, `F3`, `PgUp`, `PgDn`, `Tab`, `F10`, `Home`, `End`, `F1`, `F11`, `⌫`. Actions without a button on the device are left out; neighbours with the same word share it | No icon atlas yet |
| Shapes and icons | radii 12, 24, full; icons | Plates, rings and tick boxes are `Rect` nodes with square corners (`widget/button.rs`: `add_rect`, `set_area`, `set_position`, `Ring`). The top bar shows the words View, Search and Menu and three bars as the Browse-by icon; the View count is an amber square; the activity is text only (its ring is `ProgressRing`'s) | The texture cache makes no shape textures and there is no icon atlas; T25's tiles make their nine-part textures from the display |
| `texts.rs` | – | Added `Local`, `LocalAndOnline` | The switch |

### K.33 T58: Linux kiosk

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `LinuxPlatform` | unit struct (K.3) | `LinuxPlatform { kiosk }` built by `LinuxPlatform::native()` (used by `Platforms::native`); `mount_new_volumes`, `eject` and `power` go to `linux_kiosk::Kiosk`. `capabilities`: `eject` always, `power` and `kiosk` on a kiosk, `open_web_address` as before. Changed in T05's `linux.rs`, `platform.rs` and `watcher.rs` only for this hook-up; the `removable` rule moved into `linux_kiosk::Block::is_removable`, used by both | K.3 hands eject, power and mounting to T58; the kiosk keeps state (partitions seen) |
| Kiosk | `device.json` `kiosk` | `ARL_KIOSK` set: anything but `0` is a kiosk; unset: a kiosk when standard input is a virtual console (`/dev/tty<n>`). Decided once at start. `device.json` is not consulted | `arl-kiosk@.service` sets `ARL_KIOSK=1`; a console autologin that starts `arl` counts; SSH and desktop terminals are pseudo terminals |
| Mounting | "mounts new partitions with `udisksctl mount`" | `VolumeWatcher` calls `mount_new_volumes()` before each `volumes()` (nothing off a kiosk). Mounted: partitions of removable disks (a disk without partition table as a whole) that have a `/dev/disk/by-uuid` link and are not mounted, with `udisksctl mount --block-device <dev> --no-user-interaction`. Each at most once while present (key: name, `diskseq`, UUID), so an ejected, unmounted or failing one stays so until it is plugged in again; only "Error looking up object" (udisks not ready) is tried again. A disk with a mount that is not a volume (`/`, `/boot/firmware`) is skipped | Nothing called it; the watcher's thread may wait for `udisksctl` |
| `eject` | `udisksctl unmount` and `power-off`, else `umount` | Unmounts every mounted volume of the same disk, then `udisksctl power-off` of the disk; a failed power-off is logged and the eject still succeeds. `Busy` for error texts with "busy" and for a disk that also holds a system mount; `Failed` for a point that is not a mounted volume; `NotSupported` when neither program exists. Also off a kiosk | A drive powers off only with all its volumes unmounted; unmounted is safe to pull |
| `power` | – | `systemctl --no-ask-password poweroff` / `reboot`; `NotSupported` off a kiosk | – |
| Packaging | `arl-kiosk.service` | `packaging/linux/arl-kiosk@.service` (instance = user; tty1; `Restart=on-failure`; a getty takes tty1 after Quit or repeated failure), `50-arl-kiosk.rules` (polkit: group `arl-kiosk` may mount, power off drives, shut down, restart), `README.md` (setup and check list for a Pi). No login session (`PAMName`), no udev rule | The Pi's user comes from Raspberry Pi Imager; without a login session polkit needs the rule; processes stay in the service's cgroup, so a crash takes Amiberry along |

### K.34 T47: online service

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Online` | `update_lists`, `update(source)` | Also `sources()` (every online source, on or off; those on are also in `Library::sources()`), `set_enabled(source, on)` (edits `online.sources_off`, which the service follows; `Source::enabled` mirrors it), `client(key)` (for details and downloads, T48), `set_clients` (tests, before `load`), `load(then)`: start-up once the database is open; `then` runs when the known online games are in the library, then the due lists are fetched | Settings › Online lists the sources that are off; `App` must call `load` (T32) |
| Fetching | weekly or by hand | One job per source: `OnlineList`, subject `Source`, lane `Net(<key>)`, can pause and cancel; the source is `Scanning` meanwhile. Due: no list yet, or older than `refresh_after()`; due lists are fetched at `load`, when a source is switched on and when `confirmed` or `list_updates` change, only while `confirmed` is on and updates are weekly. `update`/`update_lists` fetch also before the confirmation. No timer: a program that runs for weeks fetches again only on those occasions | `ux.md` 2.3: online games only after the first confirmation |
| Entries | games with an online variant | Key `Title { TitleKey::of(title), year of record.date, kind }` as for found copies (K.27): the library's game with the key, else the stored one, else a new row (title from the record, else the entry id; sort title by the rule of K.27; publisher, developer, players, languages from the record). Variant: source `Online(key)`, folder `""`, one `FileRef` whose path is the entry id and whose size is the sum of the known file sizes; media by the first file's format (`Whdload` LHA package, `Cd` with `Cd32`, or `Cdtv` by the machine hint, `HardFile`; no format with the hint `HardDriveUse::Installable` a hard file; else one ADF); name, languages, licence and record ids (as embedded ids) from the entry; one settings layer `GameDatabase(record.provider)` with model, chipset and fast memory of `machine` and the record's settings | Online media are shown, not launched; a download (T48) is scanned anew. A copy whose name has a year and one without are two games until matching (T43) |
| Changes | entries that vanished are removed | Entries are compared without `record.fetched`; unchanged ones are not written. A `complete` list removes the copies of entries it lacks (their games stay in the database); `complete: false` only adds and changes (none: unchanged, K.22). A changed title moves the copy (same variant id) to the game of its new key. A second entry with the same id in one list is skipped | – |
| Offline | `Offline`, variants `SourceOffline` | `SourceError::is_unreachable()` (HTTP `Offline`, `Timeout`, `Busy`, `HostSuspended`): source `Offline`, its copies `Online` → `SourceOffline`, `NoticeKind::SourceOffline` with the error as technical text, job `Failed(Offline)`. Any answer brings the copies back; an answer that is no list gives `Failed(ListFailed)`. A cancelled job goes back to `Ready`, `Connected` or `Offline` | – |
| On and off | `Source::enabled` | Switched off: the job is cancelled, the source and its copies leave the library (the database keeps them); on: listed again with its stored games, then fetched if due. Ticks are stored in the source's `SourceRow`. The service sets `game_count` of its sources (the sync counts only when the game list changes) | – |
| Database | `online_entry (source, entry)`: entry JSON, updated, seen; `online_list (source)`: state JSON, fetched | `online_entry (source key, entry, variant, record)` with an index on `variant`, `online_list (source key, state)`; `CacheDb::VERSION` 2. `db::online::OnlineEntry { variant, entry }`; `online_entries(key)` (only entries whose variant is stored: one cut short counts as new and is written again), `online_entry(variant) -> Option<CatalogEntry>`, `set_online_entries`, `remove_online_entries(key, ids)` (with their variants), `online_list::<T>(key)`, `set_online_list(key, &T)`. Order of a list's writes: entries, games, variants, removals, list state | `arl-store` cannot name `ListState`; the variant column links an entry to its copy |
| `arl-online` | `OnlineSources::all(http)`; `SourceError { Http, Format, Gone }` | `all(clock)`: `Amigaland`, `ArchiveOrg`, `Aminet::new(clock)`. `SourceError::Cancelled` (`From<arl_net::Cancelled>`; replaces `Http(Stopped)` of K.20, K.22, K.23), `NotForThisMachine` (Aminet's readme names another system; was `Gone` in K.23), `is_unreachable()` | Clients ask through `WorkContext::http`; Aminet needs the clock |
| Not done | – | The ids of new games and variants: `Online` counts its own from the database's next ids, as `LibrarySync` does, and skips ids already in the library; a scan that finds new copies after `Online` made new games in the same run can give the same ids (a second game with one id). Both must share one counter (`sync.rs`, T29, or the `Context`) before `App` calls `load` (T32). The sort-title rule and the batched loading of stored games repeat code of `sync.rs` (shareable together with the counter). `App::network` does not follow list results (`App`'s) | Files of other tasks |

### K.35 T60: stick preparation and stick catalog

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `StickPrep` | `plan(&source, then)`, `start(plan)`, `result()` | Also `folders() -> &Value<PrepFolders>` (`Letters`, the default, or `Genres`) and `set_cover_encoder(CoverEncoder)`, `CoverEncoder = Arc<dyn Fn(&[u8], u32, u32) -> Option<Vec<u8>> + Send + Sync>` (image file bytes, width, height → ILBM file); without an encoder the catalog has no covers | `arl-core` does not depend on `arl-media`: the program sets `Arc::new(\|bytes: &[u8], width: u32, height: u32\| Some(Ilbm::cover(bytes, width, height).ok()?.encode()))` (`arl-app`, T27) |
| `PrepPlan` | `copy, convert, impossible, needed, free` | Adds `package: bool` (`THEA1200/version.txt` is on the stick; WHDLoad games need the THEA1200 WHDLoad Package) and private fields for `start`. `copy`: files as they are; `convert`: unpacked from an archive or converted from DMS or ADZ. `needed` counts only files not already there with the same size; games fully there are in neither list but in the catalog | `platforms.md` 1 |
| `PrepObstacle` | `OnlineOnly, UnsupportedImage, EncryptedDms, Unreadable` | Adds `UnsupportedWhdload` (LZX archive or drawer: THEA1200 loads only `.lha`, and there is no LHA writer) and `TooLarge` (a file of 4 GiB or more on FAT32 or on a file system the platform does not name) | – |
| Games | "the library" | Every game with a local copy on a connected source, and games only online (`OnlineOnly`); games whose copies are all on absent sticks are left out. The chosen copy is tried first, then the other local copies; the first that can go is used, else the chosen copy's obstacle is reported | The user keeps an ADF copy usable when the chosen one cannot go |
| Formats | 4.12 | WHDLoad `.lha` byte for byte, also out of an archive (`.lzh` named `.lha`); ADF and extended ADF copied or unpacked; DMS (`DmsImage`) and ADZ (`AdzImage`) decoded when planning (`DmsError::Encrypted` → `EncryptedDms`, other errors → `Unreadable`) and again when writing; ISO only with the extension `.iso`, cue sheets with their tracks; hard files as `.hdf` (`.vhd` kept); IPF, SCP, FDI, CHD and raw `.bin` images → `UnsupportedImage`. Members are inflated into memory up to 1 GiB | – |
| Layout | – | `Games/`, `Programs/`, `Demos/` (demos and disk magazines) by kind; then the letter of the sort title (`A`–`Z`, else `0-9`) or the top genre (`Other` without one); a folder of more than 200 games is split into range folders such as `AA-AT`. Names: the title without `" * / : < > ? \ \|` and control characters (`:` → ` - `), at most 100 characters, ` (2)` on a clash without regard to case. One file: `<Title>.lha`/`.adf`/`.iso`/`.hdf`; several floppies: `<Title>.m3u` (LF, one relative path per line, game disks then save disks) and `<Title>/<Title> (Disk 1 of 2).adf`; a cue sheet: `<Title>/<Title>.cue` with its tracks by the names in the sheet. A single file on the target in a loaded format stays where it is | Firmware up to 1.0.2 reads only these three folders; RGL gives no number for its limit of files per folder |
| Jobs | – | `plan`: an internal job on `Disk(target)`; `start`: a visible `StickPrep` job on `Disk(target)` (pause, cancel, progress in bytes), each file written through `SafeFile`. A game that cannot be read goes to `PrepResult::failed`; a write error ends the job as `StorageFull`, `ReadOnly` or `Failed` with the result so far; a cancelled job gives no result. The stick is not rescanned afterwards | `StickPrep` does not hold `Sources` |
| `StickCatalog` | `StickCatalog::write` | `arl_store::catalog`: `StickCatalog { created, games: Vec<CatalogGame>, categories: Vec<CatalogCategory> }`; `CatalogGame` with typed fields (`Kind`, `CatalogFormat`, `Chipset`, `AmigaModel`, `Option<Year>`, the flags as `bool`s); `CatalogCategory { parent, tree: CatalogTree, name, games }`; `FOLDER`, `COVER_SIZE`, `category(tree, parent, name)`, `add_to_category(tree, path, game)`, `write(folder)`, `read(folder)` (the reference reader). Specification in `stick-catalog.md`: a game is listed in the deepest category of each tree; an unknown tree skips the category and its children; an unknown chipset or model reads as AGA or A1200; disks of a CD = 1 | Appendix I leaves these open |
| `Ilbm` | ILBM writer | `arl_media::Ilbm { width, height, palette, pixels }`: `cover(bytes, width, height)` (the grid thumbnail recipe at 160×200, then scaled), `of(&Bitmap)` (median cut to at most 256 colours), `encode()` (`BMHD`, `CMAP` with 256 entries, `BODY` in ByteRun1) | – |
| Container walk | – | `Origin::member` and `Origin::entry` in `stick_prep.rs` repeat `Piece::unpack` and `Piece::entry` of `launch/unpack.rs` (open a file's members, outermost first; a member by name, else without case) | To be merged into `arl-formats` by the owners of T13 and T24 |

### K.36 T49: filters, facets, search

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Facet` | `id`, `values(&[Rc<Game>])` (the values of the library), `matches` | `values(&Game)`: the values of one game (may repeat); `affected_by(&GameChange)`; `order(a, b)` for the list; `matches` has a default. No `id`: the `Filter` has it and makes its facet (Factory) | The values and counts follow the games step by step, from each game's values |
| `FacetValue` | – | Adds `Year(Year)`. The year filter lists each decade followed by its years; "From" / "To" tick the years of the range, which are alternatives to ticked decades like all values of one filter | K.2 left from/to to T49 |
| `FilterId` | – | `all()` in the order of the View panel | – |
| `Filters` | `new(library)`, `list`, `active_count`, `reset` | `pub(crate) new(library, visibility, turn)`: the browser makes it and passes on added, removed and changed games (also changed copies). Adds `ticked()` and `set_ticked(id, &[FacetValue])` (replaces one filter's ticks; makes values that no game has yet, so a session restored before the games are loaded keeps its filters). Each tick or untick gives `Visibility::set_filter` a new test (K.28) | – |
| `FilterValue::count` | "games that would remain" | The games that have the value among those that switch, source ticks and the other filters leave; the filter's own other ticks do not count (as facets in shops). Kept step by step for every change; ticks, switch and source ticks cost one pass over the games at the end of the turn. Published once per turn, also while nobody observes them | Cheap: release, 5,000 generated games: making `Filters` 10 ms, a tick with the browser's recount 13 ms |
| `Filter::values` | – | Values with a count above 0, and the ticked ones, in the facet's order: genres nested in the order of the genre tree (a game has its primary and secondary genres and those above them; "other" without a primary genre), decades and years, players, models, controls and kinds as their trees (models and controls grouped like the trees), 3+ and 4+ stars, WHDLoad, floppy, CD, hard file, languages by code. Favourites only, never played (no last-played date) and has manual have the one value `Yes` | A value without games to count leaves the list |
| Counting scope | – | `Filters` keeps its own `Visibility` without filter and mirrors the switch into it | `Visibility` has no test without the filter; a crate-private `Verdict` accessor in `visibility.rs` (T22) could replace it |
| Model and control groups | – | `ModelFacet` and `ControlsFacet` repeat the grouping of `ModelClassifier::node` and `ControlsClassifier::node` | Those are private in `classify.rs` (T22); making them `pub(crate)` would let the facets share them |
| `Search` | `new(library)` | `pub(crate) new(library, visibility, trees, turn)`; the browser gives it the Publishers and Years trees | – |
| Search matching | 3.4: title keys | Folded words of title, publisher and developer (lower case, Latin accents removed through `TitleKey`, words split at every sign), not `TitleKey`: a query is typed letter by letter, and `TitleKey` turns "x" into "10" and drops a leading "the". Ranks: the title starts with the query, a later title word does, the query is inside the title (from 3 letters and digits on), a word of publisher or developer starts with it; within a rank `SortOrder::TitleAz`. Words of a query match consecutive words ("r t" finds "R-Type"). Years are not searched in titles | `ux.md` 2.4 |
| Search results | – | `local`: games with a copy on this device or a stick (`Availability::Local`), ticked or not; `online`: the other matches, listed only while the switch is on; `online_count` always. A new query runs at the end of the turn (release, 5,000 games: 1.5 ms, 10,000: 3 ms); the results then follow the library step by step | – |
| `categories` | kind, name, count, node | `CategoryMatch { tree, category, count }`: visible publishers with a word that starts with the query, and the visible year equal to the query; in tree order. Found once per query: `count` is the count then, `category.count()` follows | Genre, model and other names are words of the UI, which the logic does not have |
| `Browser` | – | `filters()` and `search()` make them with the signatures above; `add`, `remove` and `update` pass games on to `Filters`; `state` and `restore` use `ticked` and `set_ticked` (`restore` also clears the ticks of filters made before) | – |
| Tests | – | The browser's test `Generator` and `Random` are `pub(crate)`; the filter and search tests use them | – |

### K.37 T28: scanner

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Scanner` | a `Task` (4.3) | `arl_core::Scanner::new(ScanOrder)`, `Task<Update = ScanUpdate, Done = ScanEnd>`; `LibrarySync::new` uses it (`Scan::new(Scanner::new(order))`) | K.27 |
| Walk (pass 1) | path, size, mtime | Opens no file. Passes by names starting with `.` (`.arl/`, `._*`, `.Trashes`, `.Spotlight-V100`, `.fseventsd`, `.Trash-*`), `System Volume Information`, `$RECYCLE.BIN`, `RECYCLER`, `lost+found`, `*.arl-tmp`, `metadata.pegasus.txt`, `ARL/catalog/` (`StickCatalog::FOLDER`), symbolic links and names that are not UTF-8; below the order's folders only. A missing folder is empty; another error of a folder fails the scan (`Unreadable`), so no file is taken for gone | The sync writes Pegasus files after each scan: a change of one must not make the next scan read its folder |
| WHDLoad installs | `formats-and-storage.md` 7.2 | A folder with a `*.slave` (by name) is one install: its subfolders are not walked as folders, and it has one fingerprint, its folder path with the size of all its files and the latest time (the `FileRef` its package gets). When that changed, it is listed as a whole: heads of the files directly in it, the files below as `Unknown` without a head (its data; never covers) | Few rows per install; a deleted install, or one that lost its slave, is gone by the path its variant uses |
| Parts (pass 2) | detect, list, group, recognise new and changed files | Per folder: archives by name (`zip`, `rp9`, `7z`, `lha`, `lzh`) are read alone when new or changed; the other files (also ISO images) are listed together when one of them is new, changed or gone (`Listing::games()`), so disks group and pictures find their games. A time moved by a time zone (`FileCheck::Shifted`) counts as changed: no hash in `arl-core` | One new archive in a folder of 2,000 costs one read; adding one disk reads the heads of the loose files beside it |
| Containers | K.30 | Opened: members of a container type named as an archive or `.iso` (a cue sheet's raw track looks like an ISO), not named by a cue sheet of a game of the listing, not part of a game's file (the container itself, the member, or in its WHDLoad folder); depth by `Limits` (3). A container whose games, with those in containers inside it, are several is a folder (`folder_of`); one game alone is shown where the outermost container is. One that cannot be opened is logged and has no games | – |
| Updates | `Found` in batches of 50, `Gone`, `Roms` | `Gone` first (stored paths not seen), so a set that lost a disk is not taken for the one found again; then per part `Found` (≤ 50 per message), then `Fingerprints` of the files read (new and changed ones), then `Roms`. A cancelled scan sends nothing more: what it did not read is read next time | K.27: every update goes through the `Db` lane |
| Local media | 4.3 | Pictures and texts of games inside containers, up to 16 MiB, become plain files: on a writable source `<archive's folder>/media/<archive name without extension>/<members joined by />` (`SafeFile`; a file of the same size is kept), with its fingerprint, so the next scan does not read it; else, or when writing fails, `<cache>/media/<stick uuid or device>/<archive path>/<members>` as a `FileRef` of `SourceId::Device` with the absolute path (root `/`). One that cannot be copied is left out | A `Cover` is always a plain file |
| ROMs | reported | Loose files of type `Rom` that `RomTable::standard()` knows, `rom.key` from the same folder | K.25: `Roms` searches itself; the sync ignores them |
| Other tasks | – | `Media::needs_extraction` (K.7, T02): a WHDLoad `Folder` package whose file is an archive by name (zip, rp9, 7z, lha, lzh, iso), i.e. an install at an archive's root (K.30), needs extraction. `arl scan` (K.24, T27) waits until no source is `Scanning` (the found games are applied after the job ended) and names this device "This device" | Asked for |
| Not done | pass 3 | The hash job: SHA-1 (and CRC-32, MD5) need `sha1`, `crc32fast`, `md-5`, which section 1 lists for `arl-formats` only; it needs a hashing helper there (or the crates for `arl-core`) and a place that starts it after a scan and stores the results (`CacheDb::set_hashes`, the media's `hashes`, `hashes_known`; T29's sync). Embedded ids (K.30 expects them from the scanner): the sync's `Restored::read` already reads the copy's Pegasus block, whose `Group::known_ids()` could fill `embedded_ids`; `igame.data` is not read | Files and crates of other tasks |

### K.38 T30: splash and library

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Ui` | – | `tile_look() -> TileLook`: made in `fit_screen` at start, on a new root scale and after a game (the old textures are given back); a display that cannot make them is logged, and `tile_look()` then panics | T25's tiles need the textures of the display (K.29) |
| `Ui::run` | 6.1 | The `Splash` is not on the navigator's stack: the loop enters and updates it until `is_done` (600 ms and the database open), lets it leave, then makes `Navigator::new(ui, LibraryScreen, global)` with a global link that passes everything. Each pass `navigator.update(ui, now)`; each action `navigator.act`; the poll wait includes `navigator.wait`; `set_device` and `set_hints_shown` (setting `screen.hints`) when the input device or a setting changes. `Quit` still returns before the chain | `Screen::update` returns no `Transition`, so a screen cannot replace itself without input |
| `Splash` | screen | `new(ui)`, `is_done(&ui)`; implements `Screen`; its timer requests a frame; `leave` fades it out and removes its node itself | – |
| `LibraryScreen` | screen | `new(ui)`; implements `Screen`. A new view of the browser (enter, back, restore, another tree) gets a new `Grid` (rows 7, 8 and 9 of `ux.md` 4); the old one fades out and is dropped when its root is gone. `enter` the first time: the start of row 28 (fade, rows rising); later and `leave`: row 11's grid part on everything but the backdrop | `Grid` has no way to change its list |
| Focus | 2.1 | Up from the first row → top bar (nearest item), Down or B there → grid; Right and Down at an edge nudge; Left at the first column on a new press, B at the top of a tree and actions the screen does not use (View, Search, Home, Menu, L, R) return `Transition::Pass` for the panels (T50) and search (T51); A on a game does nothing yet: `act_on_grid` pushes Details there once T31's screen is on `main`. Accept on the top bar's switch toggles `Visibility::show_online`; its other items do nothing yet. A click acts on the focused tile | Not built before T31, T50, T51 |
| Session | "focused game of the last session" | `Session::focused` is read once; that entry (by id, else a game by `TitleKey` when ids changed) takes the focus when it appears in the view, until the user acts. The session keeps it until then; afterwards it gets the focused entry each time the focus rests (categories with an empty `TitleKey`) | – |
| Marquee, backdrop | 2.1, 1.6 | Marquee: shown when the focus rests (not while `InputMapper::repeating`); game `year · genre › path · publisher`, category `n games · m sub-categories` ("sub-genres" in Genres), "All" `n games`; count right: "2,431 games" at the top of a tree, else "670 games in Shooter". Backdrop: `show_after_rest` with the game's cover, for a category the first game of its mosaic | – |
| Empty states | 2.10 | For local games, once `Startup::Ready`: Favourites tree → "No favourites yet"; no visible game at all and a stick `Ready` → "No games found on GAMES-1" [Rescan, Help]; while a stick is `Connected` or `Scanning`, nothing; else "No games here yet" [Show online games (while the switch is on Local), Where do games go?]. "Where do games go?" and Help open a `Dialog` with a short text; no icon (no icon atlas) | Help (T54) is not built |
| `Captions` | – | `Captions::new(language, sources)`: `tree`, `category` (words for trees, genres of `metadata.md` 3.3, decades, players, models, controls, kinds, 15 languages, "This device", source names; an unknown genre from its id), `genre`, `number` (grouping "2,431"), `games`; implements `Faces<Entry>` (as `Rc<Captions>`) | The browse panel (T50) and search (T51) need the same names |
| `texts.rs` | – | Words for splash, library, empty states, category and genre names added. Its test skips the genre "Point-and-click" when it looks for "click" | – |
| Not built | rows 7, 14, 6 | The path part sliding in (`TopBar` has no way), the press of A on a tile (row 14), idle dim (row 6), the activity indicator, the bottom fade as a gradient texture (eleven `bg` bands of rising opacity instead) | No gradient or icon textures yet |

### K.39 T41: genres, merging, local and catalog providers

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `GenreTree` | `all(), parent(), name_key()` | `from_json` reads the new `assets/db/genres.json` (`data/db/` in a package): `{"format": 1, "genres": [{"id", "name"}]}`, parents first, id parts of `a-z 0-9 -`; the 67 ids of `metadata.md` 3.3 in the order of K.28, with the English words of the UI (K.38). `name_key<'a>(&'a self, &'a GenreId) -> &'a str`: that name, the id for a genre the tree lacks. `GenreTree::OTHER` | The tree needs a file; a stored genre the tree no longer has still has a text |
| `GenreMapper::map` | keyword rules of 3.4 | Keys of a label: its words (lower case, apostrophes dropped, non-ASCII words folded by `TitleKey`), runs of up to 4 words joined ("Shoot-‚em-up" → shootemup), and the parts of German compounds ending in spiel, simulation, simulator, sport, shooter, rennen. Rules in three groups: rows that combine or name a sub-genre (table order, but team sports before football and sports before `management`), the "(rest)" rows, then rows only for labels that matched nothing else (`simulation` → life, `arcade` → single-screen, `action`, `music`, `horror`, `stealth`, `sandbox`, `party` → `other`). A matched rule uses its words up; rules with the same main keys give one leaf. Added: `shooter` alone → `shooter/shmup/other`, `strategy` alone → `strategy/turn-based`, `maze` alone → `puzzle/logic`; `runandgun`, `dungeoncrawl`, `godgame`/`rts`, `4x`, `vehicularcombat` alone; the German words of Amigaland's labels. Secondary genres only in other level-1 genres, never `other`; no rule matched → `None`. A leaf the tree lacks maps to its nearest ancestor | 3.4 leaves these open. Amigaland's 650 game posts (fetched 2026-12-16) have about 95 different labels, mostly German ("Rennspiel", "Jump ´n Run", "Fussball-Manager") |
| Genre labels | – | `GenreMapper::label(genre)` = `"genre:<id>"` maps to that genre and comes first: the user's choice (a record of `MergePolicy::USER`) and `x-arl-genre` | A bare label "Platform" or "racing" is a label, not the genre id `platform` |
| `MergePolicy` | `new(orders)`, `standard()` | `new(orders, language: Option<Language>)`, `standard(language)`, `MergePolicy::USER` = "user". Ids: `LocalFiles::ID` "local", `OnlineCatalog::ID` "catalog", `AmigaVision::ID`, `WhdloadDb::ID`; T42 must use "wikidata", "wikipedia", "whdload-de", "libretro". The orders of 4.5 after "user"; "file name" is `local`, which is also last for the genre (a genre of another tool's Pegasus file); Settings: user, amigavision, whdload-db, catalog, local (4.11) | "A text in the UI language comes first" needs the language |
| `Merger::merge` | – | A single value from the first provider of its field's order that has a non-empty one; providers outside the order give none. Kind follows Title; instructions and the controls (one provider's list) follow Controls. Lists are unions (videos and links by address, ratings by provider, images by reference): images in the order of Images, control devices of Controls, the rest of Title, then providers outside the order; settings per provider in the order of Settings. Genre: the first provider of its order whose labels give a genre other than `other`; its labels and those of the providers after it may narrow it within its level-1 genre (AmigaVision "Shoot'em Up" + Wikidata "vertically scrolling shooter" → `shooter/shmup/vertical`); secondary genres from all of them; none when the merged kind is not `Game` (K.28) | AmigaVision, first for the genre, has no horizontal or vertical |
| `MergedMetadata` | `credits: Vec<Credit>` | `providers: Vec<ProviderId>`: the providers whose data is in the result; T43 adds their `credit()` | Records carry no credits |
| `LocalFiles` | provider | Made per copy: `LocalFiles::new(&LocalCopy { media, pegasus: Option<&dyn PegasusBlock>, folder, images, texts }, now)`. `PegasusBlock { text(key), list(key) }` is what `arl-store`'s `Group` offers: T43 implements it for a wrapper of `Group`. `images` and `texts` are `LocalMedia`'s files as paths on disk (K.37 makes them plain files). From the block: game, developer, publisher, release (`YYYY[-MM[-DD]]`), players (`1-2`: 2 is `TwoTogether`), description or summary, `x-arl-genre` (as genre label), genre and tag (comma lists), `x-arl-controls` (instructions), assets (`box_front`/`boxFront`/`boxart2d` the cover; `titlescreen`, `screenshot(s)`, `box_back`, `cartridge`) inside the folder or http(s). Title: block, slave header, file name. Pictures: the first box front is the cover, screenshots named "title" title screens, other pictures by name (back, disk/label/cart, map). Texts are read in `record` (256 KiB, `Encoding::of`): Readme a description, Instructions the instructions and a document, Manual a document (a PDF: `Pages` with the PDF). Setting hints: AGA and 68020 slaves, the CD's system, chipset and video of the name | `Clues` names no files; `arl-metadata` cannot depend on `arl-store` |
| `OnlineCatalog` | provider | `OnlineCatalog::new()`; `update(source, entries, complete)` adds or replaces entries, `complete` also drops the source's other entries; `known_id(entry)` = "<source>:<entry>". `record`: entries by their own id or a record id among the known game's ids and the embedded ids, then by the full title key of the known title or the file name's with a year at most one off. One record "catalog": single values from the first entry, lists unions, kind from the entry, `machine` as model and chipset | The index changes step by step with each list (K.34) |
| Not done | – | `Providers::all` (K.31) cannot make either provider: `LocalFiles` is made per copy, `OnlineCatalog` must be filled from the database's online entries and kept current by `Online` (T43, T47) | Files of other tasks |

### K.40 T31: details page, launch screen, ROM and did-not-start dialogs, notices

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Screen` (`screen/mod.rs`, T26's) | `enter, leave, update, act, hints` | Adds `next(ui) -> Transition<U>`, default `Stay`: what the top screen asks for by itself; `Navigator::update` applies it right after the screens' `update` | The launch screen closes when the launch has ended and the details page opens the "did not start" dialog without input (K.38 names the same gap for the splash) |
| `arl-core` root | – | Re-exports `StartFailure`, `WhdloadFailure`, `WhdloadState` | `LaunchOutcome` and `Launcher::whdload` hand them out; `arl-ui` does not depend on `arl-emulator` |
| `Player` (`screen/launch.rs`) | – | `trait Player: Host { app, budget, frames, input, hand_over(&Rc<Launch>) }`, implemented for `Ui` and the tests' host; `DetailsScreen` and `LaunchScreen` implement `Screen<U>` for any `U: Player` | The screens need the app and the hand-over; tests run them with `FakeEmulator` and a headless display without `Ui::run` |
| Hand-over | 4.11: the UI finishes the lights-down (at least 1200 ms), fades to black, then releases | `LaunchScreen` calls `ui.hand_over(&launch)` once, when the phase is `ReadyForDisplay`, 1700 ms have passed since it entered (500 ms way in, 1200 ms stay) and the fade to black has ended. `Ui`'s `hand_over` is empty: `Ui::run` still releases by itself as soon as the phase is `ReadyForDisplay`, which cuts the lights-down short | Moving the loop's hand-over into `Player::hand_over` (and returning its display error from `run`) is a change in `ui.rs` |
| `DetailsScreen` | screen | `new(game, Rc<Details>)`, `from_tile(area)` (the cover flies from and back to it), `game()`, `COVER`. First view: backdrop and cover (`Thumb` one size above the grid's), title (2 lines, then 56, then ellipsis), facts `year · publisher · genre › sub-genre` (`Captions::genre`), chips (model · chipset of the chosen copy, players, disks or WHDLoad, CD, hard drive, controls), description (as many lines as fit above the buttons, at most 4), Play (240 wide, focused), source line `USB · GAMES-1 › folder · 3 floppy disks (ADF)`. Leaving under the launch screen hides the cover; closing fades the words and flies the cover back | Rating, the screen of screenshots, the other buttons, sections and L/R are T52's. `Metadata::details` is still `todo!()` (T43): the library passes `Details::new(id)` |
| Play | 2.7 | `Launcher::check`: `RomMissing` → ROM dialog; `FilesUnreachable`, `NoSpace` → a dialog with OK; a launch that ended at once → its dialog; else `Push(LaunchScreen)`. Back on the page: focus on Play; after `DidNotStart`, `next` opens the dialog: title "… did not start" (`WhdloadMissing`: "WHDLoad could not be fetched"), the reason in words, Try again (focused; `next` plays again), Close, and behind Details the technical text and the last 8 log lines. `Normal`, `Crashed`, `Cancelled`: no dialog | The "Emulator settings" button waits for T52's screen |
| `LaunchScreen` | screen | `new(launch, cover request, from)`, `launch()`. A `bg` plate fades in over the page, the cover moves to 384×480 at y 150, then title, status ("Unpacking …", "Getting WHDLoad (once only) · 64 %", "Starting …"), a bar while progress is known, and hints: "Back to the launcher: Ⓗ + Ⓜ · Keyboard: F11, or F12 then Quit" (Xbox and others: Start + Back), "Next disk: Ⓗ + Ⓡ" with `disk_swap`. Back cancels while preparing; full screen and quit pass. `leave` fades the whole screen out in 400 ms (row 13) | – |
| `RomDialog` | 2.11 | `new(texts, model, needed, found)` (the words; `title`, `text`), `dialog(texts, app) -> Dialog<U>`: 1200 wide; text: what is missing, the three steps with `Roms::SHOP_ADDRESS` and `FOLDER_NAME`, "Needed: … Found: none." when nothing was found; Check again (focused): `Roms::check_again()` and close (the result comes as a toast); Open shop in browser where `capabilities().open_web_address`; Close | Uses T26's `Dialog`: no QR code (`ImageSource::Qr` is T52's), the needed line is not dimmed |
| `NoticeView` | 5.3, step 5 | `new(&Notices, &Frames)`, `update(ui, &mut Navigator)`: toasts through `Navigator::add_toast`; `toast(texts, notice)` for `SourceConnected`, `ScanFinished`, `SourceRemoved`, `EjectDone`, `RomFound`, `Thea1200Roms`, `SourceOffline`, `Other` with `GetRoms`; none for the rest. `check_dialog` and `launch_dialog` give the dialogs of Play | `Ui::run` does not call `update` yet (`ui.rs`); downloads, metadata and eject refusals are T53's and T50's |
| Names | – | `screen::details::Named` (`name()` for `AmigaModel`, `Chipset`, `KickstartVersion`: "A500+", "AGA", "3.1"); `canvas_area(scene, node)` (a tile's place on the canvas); words added to `texts.rs` | Not translated |
| `LibraryScreen` (T30's) | – | A on a game or copy pushes `DetailsScreen` from the focused tile | Agreed with the coordinator |

### K.41 T42: libretro thumbnails, Wikidata, Wikipedia, whdload.de

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| Ids | – | `Wikidata::ID` "wikidata", `Wikipedia::ID` "wikipedia", `LibretroThumbnails::ID` "libretro", `WhdloadDe::ID` "whdload-de": the strings of `MergePolicy::standard` (K.39), which can now use the constants. New `KnownId` site `mobygames` | – |
| `Wikidata` | not declared | `Wikidata::open(snapshot, saved)` (the newer file, as `AmigaVision`), `FILE` "wikidata-amiga.json", `references()`, `article(known, language) -> Option<String>`, `address()`. `refresh`: one GET to query.wikidata.org (7–8 s, 725 KB gzipped on 2026-12-16): all items with a Hall of Light id, one row per value (`?item ?field ?value`); the items are saved as our own JSON (1.9 MB for 5,750 items): ids (`wd`, `hol`, `lemon`, `whdload`, `openretro`, `mobygames`), title (English, else the "mul" label), date (the earliest for the Amiga, else without platform; dates of other platforms dropped; precision kept), publishers, developers, genres (English or "mul" labels), YouTube ids, articles of Wikipedias with a two-letter language. `record` by the game's `wd` id, else any of its ids: title, date, companies joined with ", ", genre labels, videos, ids | `GROUP BY` and `UNION` without the named item subquery ran into the 60 s limit; ~2 % of the items have their title only as "mul" (Turrican II) |
| `Wikipedia` | not declared | `Wikipedia::new(Arc<Wikidata>, language)`, `set_language`. `record`: the article in the language from Wikidata's links, else the English one (one request, two when the first has no lead or answers 404); REST summary `…/api/rest_v1/page/summary/<title>`; only `type: standard` with an extract. One `Text` (language, extract, `licence` "CC BY-SA 4.0", `address` the article) and a `Link` "Wikipedia" | `record` has no language parameter |
| `LibretroThumbnails` | not declared | `LibretroThumbnails::open(saved)`, `FILE` "libretro-thumbnails.txt" (for the cache folder; no snapshot is shipped: the repositories have no licence), `name(title)` (": " as " - ", ``&*/:`<>?\|"`` as `_`). `refresh`: one GitHub tree listing per repository (`Commodore_-_Amiga` on master, `Commodore_-_CD32` and `Commodore_-_CDTV` on main; 12,238 thumbnails), saved as lines `<repository>/<folder>/<name>.png`. `record` loads the lists on first need when none were saved; a failure is kept for the session (no request per game) until `refresh` is called. Match: the compact title key of the known title, then of the file name's title, against the names (`_` also as "&"); a title without subtitle also finds names that add one when they all name one game. Per kind the version that fits: machine (CD32/CDTV by flag or tag), AGA, demo, own repository, plain or European, fewer tags. Cover = `Named_Boxarts`, `TitleScreen` = `Named_Titles`, `InGame` = `Named_Snaps`, as raw.githubusercontent.com addresses; the default `image` downloads them | On 2026-12-16 2,323 of the 5,750 Wikidata titles find a cover (83 of them by main title) |
| `WhdloadDe` | not declared | Unit struct. `record` only for WHDLoad copies: the page `https://whdload.de/games/<install>.html` of the game's `whdload:` name that is one of the copy's slaves, else one that is a demo exactly when the copy is (Wikidata's WHDLoad id names the demo install now and then: "Turrican2Demo"), else the copy's first slave; 404 gives `None`, a page without heading `Format`. Gives title, year (after "©"), publisher only when the heading names one company, `hol`/`lemon`/`whdload` ids, the "Features" list as instructions (English, with the page's address; items about quitting left out: ARL sets its own quit key), keyboard controls from "press <key> [or <key>] to <action>" and "<KEY> <verb> …" in the readme's lists (quit and exit left out), a `Link`, and `ChipMemory` 1024 or 2048 KB when the copy's slave (else the install's) needs more than 512 KiB | Less than 512 KiB is no reason to change a machine; the "OtherMem" need is no fast-memory setting, as a lower value would cut WHDLoad's preload space |
| Utilities | – | `provider::wikidata::{encode, timestamp}` (`pub(crate)`): percent-encoding of a path segment or query value, `SystemTime` → `Timestamp`; used by all four | No shared place in the crate (`provider/mod.rs` is T00's); `encode` also exists in `arl-online`, `timestamp` in `AmigaVision`: candidates for `arl-net` and `arl-model` |
| Fixtures | – | `tests/fixtures/http/{libretro,wikidata,wikipedia,whdload.de}`: trimmed answers recorded on 2026-12-16 (three tree listings, 219 rows of the query for 8 games, the en and de summaries of Turrican II, the Turrican2 install page without licence text, history and archive listing) | – |
| Open | – | `Providers::all` is still `todo!()` (K.31): T43 makes the four with `Wikidata::open(<data>/db/wikidata-amiga.json, <cache>/wikidata-amiga.json)`, `LibretroThumbnails::open(<cache>/libretro-thumbnails.txt)`, `Wikipedia::new(wikidata, ui_language)`, `WhdloadDe`. The snapshot `assets/db/wikidata-amiga.json` is not made yet (T42 owns no file there): it is the file `refresh` saves. `MergePolicy` has no `whdload-de` in Settings, so its chip memory hint is dropped by the merge | Files of other tasks |

### K.42 T51: search screen

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `SearchScreen` | screen | `new(ui, typed)` (the letter that opened it, or nothing); implements `Screen`. Field (424×64) and `Keyboard` at x 96; chips at y 132 and the results from x 564: two T25 `Grid<Entry>` over `Mapped` views of `Search::local` and `online` with `Rc<Captions>` as faces, as many columns as fit (5 at 16:9). The online group, or the row that shows it, comes after the last local row; it moves to the top while it has the focus and its focused row would not be seen in full. Results are clipped below the chips and fade under the hint bar | `ux.md` 2.4 |
| `Keyboard` | widget | `widget::keyboard::{Keyboard, Stroke}`: `new(host, parent)`, `root`, `focused() -> Stroke` (`Char`, `Space`, `Delete`, `Clear`), `set_active`, `focus(direction) -> FocusMove` (`Edge` at the borders; Up and Down through the wide keys keep the column), `act` (directions, Accept presses and the owner reads `focused()`, `Point` focuses the key under it), `update`. Keys are `Button`s: plate `surface`, inverted when focused, no growth | As `TopBar` (K.32) |
| Typing | 2.4: results 150 ms after each letter | The field shows each edit at once; the query goes to `Search` once no edit came for 150 ms (a timeline is the timer, as `Backdrop::show_after_rest`). At most 40 characters. On-screen keys type what they show (capitals, as in `search.svg`). Text entry (`InputMapper::set_text_entry`) is on from `enter` to `leave`. Dropping the screen sets the query to "" | Search cost per query (K.36) |
| Input | 5, Search row | A types the key, opens a game's `DetailsScreen` (the cover flies from its tile, as from the library; Back returns to the search), opens a chip, or shows the online games; X and Backspace delete the last letter, Y types a space; L focuses the keys, R the results (the group focused last); B and HOME return to the library; MENU does nothing; Enter right after a letter of a physical keyboard goes to the results instead of typing the focused key. Left at the first column of results → keys; Right at the last key column → results; Up from the first row → chips (from the online group → the last local row); Down from the chips → results. The pointer focuses keys, chips, tiles and the online row; a click accepts what is under it | – |
| Chips | "Publisher: … · 14", opens that node | `Button`s with meta text on `surface-hi`, 64 high (`Button::HEIGHT`), as many as fit in one line; "Publisher: … · n", "Year: … · n" (other trees: "name · n"). A calls `Browser::enter` and closes the search, so the library shows that category | K.36: only publishers and years |
| Online | 2.4 | While the switch is on Local and online games match: a raised button "n online games match – show them" in the online group's place; A turns the switch on and focuses the online games (no first-time dialog, as the library's switch) | – |
| `LibraryScreen` | K.38: `Search` and the top bar's Search return `Pass` | `act` pushes `SearchScreen` on `Search` (Y) and on `Text` (typing on a keyboard, with that letter); Accept on the top bar's Search pushes it too | Approved for T51 |
| Motion | row 27 | Screen fades in (200 ms), the left part comes 24 from the left (250 ms, `enter`); new results fade the chips and results in (120 ms) instead of a cross-fade: `Search` replaces its lists in place, so there is no old grid to fade out. Leaving fades out in 150 ms | – |
| `texts.rs` | – | Words of the search added (Clear, placeholder, note, group headings, the online row, chips, "No games match") | – |
| Not built | – | HOME does not open the Browse-by panel (T50: the search could return `Pop` and the library open the panel, or the navigator pass the action on). Magnifier icon, round chips and the radial glow of `search.svg` (no icon atlas or shape textures). The bottom fade repeats the library's bands; a shared widget could serve both | – |

### K.43 T48: downloads

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Downloads` | `new(&Context)` | Also `set_services(&Rc<Sources>, &Rc<Online>)`: the target (`download_target`, `set_download_target`) and the clients (`Online::client`). `App` must call it after creating the services (T32); until then `start` logs and gives none | `new` keeps its signature, so `App` compiles |
| `start` | `-> Rc<Download>` | `-> Option<Rc<Download>>`: none when the game has no online copy, or while `ChooseDownloadTarget` is open (several sources can hold downloads, none chosen); the answer sets the target and starts the download. The chosen copy if it is online, else the first online copy. A game with a download gets it back (a failed one is retried) | A download has a fixed target; with the question open there is none |
| `Download` | `bytes_total` fixed | `bytes_total` changeable (`BytesTotal`): the online copy's size, then the sum of what `files()` names; `variant` (the online copy) added. Phase and progress show as the online copy's availability (`Downloading`, `Failed`; `Online` or `SourceOffline` again after a cancel, a dismiss or the end) | Sizes come from `files()` (K.22, K.23) |
| Jobs | subject: the game (K.27) | Kind `Download`, subject `Source(target)`, `Interactive`, not pausable: the transfer on `Net(<source key>)` (can cancel), then the scan of the new folder and the Pegasus write on `Disk(target)`. `JobFailure` by failure (`Offline`, `StorageFull`, `ReadOnly`, `Damaged`, else `Failed`) | `Sources::eject` refuses with `Busy(Download)` by the subject until the Pegasus file is written; a paused stream would time out |
| Phases | 4.8 | `Downloading`: the entry from the database, `files()`, the target's checks, the files into `<base>/.arl/tmp/<online copy id>/` with progress and cancel. `Checking`: size and MD5 where `files()` names them. `Unpacking`: only a ZIP or 7z that holds a CD image (ISO, cue, CHD) or a WHDLoad archive (LHA, LZX), in place, then removed. `Adding`: the folder moves to `<base>/Amiga/<Title (Year)>/` (`… 2` when taken) with the game's cover as `media/boxFront.<ext>`, the `Scanner` (K.37) scans it, the copies join the game, a Pegasus block per copy folder is written (`game`, `file(s)`, developer, publisher, release, description, ids, `x-arl-online: <key> <entry>`, `x-arl-added`, `assets.boxFront`). `<base>`: a stick's root, this device's first folder. Names are made safe for FAT | – |
| The game is local afterwards | scan of the new folder | `Scanner::new(ScanOrder { folders: [the folder], known: empty })` as a job of the download. Its copies get ids from `next_variant_id()` past the library's, join the game by its row (`Library::add(row, game.row())`) and are stored with it and with the scan's fingerprints; `added` is now; a user who chose the online copy gets the new one. A stick pulled out meanwhile: stored only, shown when it is back. No game found: an installable online copy (`HardFile`) keeps its first file as a hard file, else `FileDamaged` and the folder is deleted. A later scan finds the files known, or under the stored variant (`variants_using`), and keeps id and game | A scan of the whole source would key the copy by its file name, not as the online game, and `Sources` cannot scan one folder |
| Failures | `DownloadFailure` | `NoNetwork`: HTTP `Offline`. `SourceNotAnswering`: other HTTP errors, `Format`, a broken connection. `FileGone`: `Gone`, `NotForThisMachine`, 401, 403, 404, 410, no stored entry, no client, no files. `TargetFull`: free space before the start and before unpacking, `StorageFull`; on FAT (`vfat`, `msdos` …) a file of 4 GiB or more gives `TargetFull { needed: size, free: 4 GiB − 1 }`. `TargetRemoved`: the volume is gone, also when the source leaves `Library::sources()` while a job runs (the job is cancelled). `FileDamaged`: size, MD5, an unreadable archive, no game in the files, a failed scan, a panic. `TargetReadOnly`: read-only volume or source, `PermissionDenied`. A failed download stays listed (`retry`, `dismiss`) and emits `DownloadFailed` with `RetryDownload`; a cancelled one leaves the list. Whatever the download wrote is removed on any end but success | `DownloadFailure` (`arl-model`) has no case for the FAT limit yet |
| `delete_files` | – | Each local copy in a folder `…/Amiga/<name>`: on `Disk(source)` the folder is deleted when the copy's Pegasus file has `x-arl-online`; the copy leaves library and database (variant, files). The online copy stays | Never a folder of the user's |
| MD5 | `md-5` in `arl-formats` | A small MD5 in `downloads.rs` | Section 1 lists no `md-5` for `arl-core`, and `arl-formats` offers no hasher (K.37 asks for one too) |
| Not done | – | Variant ids are a third counter beside `LibrarySync`'s and `Online`'s (K.34) | Files of other tasks |

### K.44 T50: panels and index bar

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| Types | 6.3: `BrowsePanel`, `ViewPanel`, `MenuPanel`, `ActivityPanel` | `screen::panels::{BrowsePanel::new(ui), ViewPanel::new(ui, JumpRequest), MenuPanel::new(ui, Option<Rc<Game>>), ActivityPanel::new(ui)}`, each an `Overlay` built in `new` (`enter` slides it in); `panels::Filtering` (`new(app)`, `active()`, `reset()`, `watch(watch, subscriptions)`); `widget::index_bar::{IndexBar, JumpRequest}` | – |
| Lists | – | A panel describes its current list as `Item`s (heading, row with value, tick, arrow, current mark and enabled state, switch, divider, note), made again from the model when something it watches changed; `Sheet` (T26's `Panel` with one level per list) changes rows in place while the items fit, else fills the list again with the focus on the same row or the nearest one | Rows that apply follow the model while a panel is open |
| Browse by | 2.2 | `Browser::trees()` in three groups with dividers; counts for the lists of games and Apps and demos (as `browse-panel.svg`); the current tree amber and focused; A opens it at its top and closes; HOME, B and Right close | – |
| View | 2.3 | Show; Sort (sub-list with the current mark); Jump to… (only with sections); Filter with "n active"; Sources ("All" or "n of m"; sub-list: drives, then online sources, disabled while the switch is on Local, with counts or state, and the note); the filters that have values (Genre nested, indented by figure spaces; Year: decades as ticks, From and To pick a year and tick the years of the range, an open end reaching the first or last year with games, K.36); More filters (Format, Language, Kind as rows, Favourites only, Never played, Has manual as ticks); Reset all filters while something is active (it also ticks every source). Active filters count the sources as one while any is unticked, also on the View button | `view-panel.svg` shows 3 active with Sources "5 of 7" |
| Jump to… | – | The chosen section reaches the library through `JumpRequest` (a shared cell) and the panel closes; the library jumps at its next update and shows the bubble | The panel cannot reach the grid |
| Menu | 2.8 | Game rows (heading: the title) only with a focused game: the favourite toggles. Rescan drives (local sources), Update online lists (an online source is on), Prepare stick for THEA1200… (a writable stick): stick → `StickPrep::plan` as notes (to copy, to convert, cannot be converted, needed and free, package missing, no space, up to date), "Cannot be converted ›" with the reasons, Start (disabled when full or nothing to do) → `start`, and the Activity panel opens over the menu. Activity; Eject drive › (sticks, `capabilities.eject`): a refusal opens a dialog (busy: why, Wait; else "can't be ejected" with the technical text); the toast after an eject is the notice's (K.40) | – |
| Disabled | 2.8 | Refetch info for this game, Emulator settings, Wrong game? Change…, Refetch info…, Games to identify (`Metadata` is `todo!()`, T43; screens of T52), Settings, Help (T54), Quit, and on kiosk devices Shut down and Restart (`Ui` has no way to end its loop from a screen). Delete downloaded files is left out | Not built yet |
| Activity | 2.12 | Running jobs: title by kind and subject ("Scanning GAMES-2"), value "62 %", "37 of 412" for metadata, or the state in words; a 3-high bar at the row's foot (set, not eased: no tween of a width); a sub-list with Pause or Resume and Cancel as the job allows. Then "Finished" with `Jobs::history`. Opened from the Menu and the top bar's activity item | – |
| `IndexBar` | 2.3 "Index", 4 row 16 | `new(scene, parent, texts)`, `target(sections, focused, forward)` (R: the next section; L: the one before the focused entry's section), `jump`, `show(at)`, `point`, `click`, `lay_out`, `current`, `name(texts, label)` ("#", "M", "1991", "4★", "This week"). Strip: `bg` at 92 % from the safe margin's inner edge to the screen edge, at least 96 wide, labels centred, the current one amber and SemiBold, every n-th label when they would come closer than 28; slides in (150 ms), fades 1500 ms after the last use. Bubble: 280 high on `surface`, Barlow Condensed 160, scale 0.8 → 1, fades 600 ms after the last jump. The grid's `set_focus(…, true)` scrolls or fades (K.29) | – |
| `LibraryScreen` (T30's) | K.38 | X, HOME, MENU, Left at the first column, B at the top of a tree and the top bar's Browse by, View, Menu and activity open the panels (MENU with the focused game while the grid has the focus); L and R jump in the grid; hints X View, Y Search, L R Jump (with sections), HOME Browse by, MENU Menu; the View button shows `Filtering::active`; when filters or source ticks leave nothing: "No games match" – "n filters are active" [Reset filters]. `Captions::name(CategoryName)` split from `category` for the filter values | Approved |
| `Navigator` (T26's) | – | A screen that returns `Pop` on HOME passes HOME on to the screen below, which may close on it too: HOME on the search returns to the library, which opens Browse by | K.42 |
| Other tasks | – | `DetailsScreen` (T31, T52) returns `Pass` on HOME and MENU: `Pop` on HOME gives Library + Browse by; MENU should open `MenuPanel::new(ui, Some(game))` (game rows first). With T43 the refetch rows need their flow (This view / All games → `estimate` dialog → `refetch`) and Games to identify its list; T54 wires Settings and Help; a quit request in `Ui` (T27) enables Quit, Shut down and Restart. The first switch to Local + Online asks nothing yet (neither does the library's switch) | Files of other tasks |
### K.45 T54: settings, first start, help, empty states, UI sounds

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `SettingsScreen` | screen | `new(ui)`, `section() -> Section` (`Library`, `Online`, `Emulation`, `Controllers`, `Screen`, `System`); implements `Screen`. Two T26 `Panel`s: the sections (left, 520) and the options of one section (right, the rest; made again per section, as its title is the section's name). Rows are bound through `AnySetting` and follow `subscribe`: two allowed values switch on Accept, more (screen fit, Amiga model, language) open a sub-list with the current value marked; values as words from the text forms (K.14). Up and Down move, Right or A go to the options, Left or B back, B again pops; L and R step through the sections; the pointer focuses the column it is over. `LogScreen` (Settings › Show log): the last lines, newest at the bottom, scrolled by line, page, first and last | `ux.md` 2.9, 5 |
| Settings rows | 2.9 | Library: Save downloads to (Ask each time, or a source that can hold downloads; `Sources::set_download_target`), Titles under covers, Fetch game info, Rescan drives (every local source), the device folders as a note. Online: each source of `Online::sources()` on or off with its licence note (`Online::set_enabled`), Update online lists, Update now, the game-info sources on or off (`providers_off`). Emulation: the ROMs found with model and place, Check again, Get ROMs (T31's `RomDialog` for the machine of `emulation.machine`), Picture, Amiga model, Video. Controllers: connected pads, Confirm with. Screen and sound: Full screen (not on a kiosk), Screen fit, Motion, UI sounds, Button hints. System: Language (the languages with a text table: English), storage per drive (games, free space), About (version, Amiberry GPL-3 and source address, fonts, SDL, credits, WHDLoad note), Show log. `online.confirmed`, `library.device_folders` and `emulation.rom_folder` have no row | Paths cannot be typed with a pad; the confirmation is the first-time dialog |
| Game-info sources | – | A table in `settings.rs` of the ids of K.39 and K.41 (`amigavision`, `whdload-db`, `wikidata`, `wikipedia`, `libretro`, `whdload-de`) with their names | `arl-ui` does not depend on `arl-metadata` and `Metadata` lists no providers yet: T43 should offer the providers with their `credit()`, then Settings and About take them from there |
| Not built | Test, Remap buttons | – | T55 (`screen/controllers.rs`) |
| `FirstStart` | screen | `is_needed(&App)`: never shown (`"first_start_seen"` in `Session::ui_state`, which becomes an object), or no ROM in the `RomSet`, or no local source with games. `new(ui)`; implements `Screen`. Cards: ROMs (found: "Kickstart 1.3 and 3.1 found on GAMES-1 and this device"; searching; none: the text and Get ROMs, which opens T31's `RomDialog` with the Amiga Forever shop), games (each stick with its games, "so far, still scanning …" and a bar while a total is known; this device when it has games; none: "Insert a USB stick …"), online games (the source names and a `Switch` bound to `show_online`). Start browsing (focused) and B mark it seen and `Replace` it with the library. State icons are squares with ✓, !, … (no icon atlas, no progress ring before T53) | `ux.md` 2.10 |
| Online confirmation | 2.3 | `FirstStart::show_online(app, texts) -> Transition`: with `online.confirmed` on, `show_online` turns on; else a dialog "Show online games?" with the source names, Turn on (focused: sets `confirmed`, so `Online` fetches lists, and `show_online`) and Not now. Used by the first start, the library's top-bar switch and its empty state, and the View panel's switch | T51's "show them" row in the search still turns the switch on without asking (its file) |
| `HelpScreen` | screen | `new(ui)`, `device()`; implements `Screen`. Tabs THEGAMEPAD ("TheGamepad", as the test of `texts.rs` forbids long words in capitals), Xbox-style pad, keyboard, mouse; it opens on the device used last; Left/Right and L/R switch. Rows per device from `ux.md` 5 (A and B follow "Confirm with"), with the in-game quit and disk chords and keys of K.40 (HOME + MENU, Start + Back, F11 or F12 then Quit; HOME + R, Start + RB) written out | The chords are in `arl-core`'s launch hints only for a launch: if they change, Help's words change too |
| Sounds | `ux.md` 1.7 | New `sound.rs`: `Sound` (`Move`, `Select`, `Back`, `Launch`; `Sound::of(action)`) as tones generated at start (16-bit mono WAV, 30–400 ms, quiet), `Sounds::new(display)` loads them once (the display keeps them across `release`), `play`. `Ui::run` plays the sound of each action and the launch sound when `Launcher::current` becomes a launch, while `screen.sounds` is on | No sound files to license |
| `Ui` (T27's) | – | Also `set_log(Fn() -> Vec<String>)` and `log_lines()` (none by default); `arl-app` passes `Logger::lines`. `gamepads()`. A change of `screen.fullscreen` is applied with `Display::set_fullscreen` on windowed displays. The first screen after the splash is `FirstStart` when `is_needed`, else the library. The navigator's global link: Help (F1) pushes `HelpScreen`; full screen (F11) switches the setting where the device is no kiosk | Approved hooks |
| Panels (T50's) | K.44: Settings and Help disabled | The Menu panel's Settings and Help rows are enabled and push `SettingsScreen` and `HelpScreen`; the View panel's switch goes through `FirstStart::show_online` | Approved |
| `LibraryScreen` (T30's) | K.38, K.44 | Empty state added: "Can't reach the online sources" with Try again (`Online::update_lists`) and Show local only, when online games are shown, nothing is local and an online source is `Offline` ("No games match" is T50's). The empty state's Help pushes `HelpScreen`. The top-bar switch and "Show online games" go through `FirstStart::show_online`. Its tests' `stick` and `add` are `pub(crate)` for the first start's test | Approved hooks |
| `texts.rs` | – | Words of settings, help, first start, the online dialog and the empty state of unreachable sources; `OnlineGamesCard` beside T51's `OnlineGames`, `PreviousNextSection` beside T50's `Jump`; T50's words for filters, sizes and percent are shared | – |

### K.46 T32: first version together

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| New ids | K.27, K.34, K.43 "not done" | `Context::ids` (crate-private `Ids`: `count_from(next)`, `game()`, `variant()`) is the one counter of `LibrarySync`, `Online` and `Downloads`; each counts from the database's next ids when it reads them, never back. `GameRow::new(id, key, title, kind, added)` (`arl-model`) holds the sort-title rule; `Context::load_games(source, after, then)` the batched loading of stored games for local and online sources | Two counters gave a scan and a list the same ids |
| Copies found again | K.27 | A stored copy that uses the found copy's path is it only if it also has one of its members (`path` and `inner`), or is not in the library | A multi-game archive or ISO gave a game another's variant. A game that leaves a changed archive keeps its stored copy until the archive is gone |
| Containers | K.35 "container walk" | `Containers::open_path(file, inner, limits)` (the innermost container; `inner` outermost first) and `Container::entry(name)` (exact, else without case) replace the copies in `stick_prep.rs` and `launch/unpack.rs` | – |
| Launcher | K.26 | A WHDLoad `Folder` package in an archive (or at its root) is unpacked as a folder: every member below it goes to `<entry>/<n>/<folder name>` (the archive's stem for a root install). The ROM folder is `<data>/amiberry/ROMs`: Amiberry renames a folder `roms` in its home at its start, which left `rom_path` empty | Amiberry 8.5 still does not autoload a folder (K.26) |
| `App` | 5.1, K.24, K.34, K.43, K.35 | `Ready` after `Sources::load`, then `Online::load`. `network`: from the visible jobs that end (`OnlineList`, `WhdloadFetch`, `Download`): any answer (done, or a list that is no list) is `Online`; `Failed(Offline)` of two subjects since the last answer is `Offline`; an answer also fetches WHDLoad again when it failed as `Offline`. `downloads.set_services(sources, online)`. A `StickPrep` job that ends rescans its stick. `Environment::native` takes `Install::emulator()` | – |
| `DownloadFailure` | K.43 | Adds `FileTooLarge { size }`: a file of 4 GiB or more for a FAT target (was `TargetFull` with free 4 GiB − 1) | – |
| `Ui` | K.24, K.40 | `Player::hand_over` asks the loop to release the display after the pass's updates (`Ui::set_handing_over`); `run() -> Result<Ending, DisplayError>`; `request_quit(Ending)`, `Ending { Quit, Power(PowerAction) }`: `arl` shuts the app down, then calls `App::power`. The loop shows notices through `NoticeView`; the scan toast names this device. `arl_core::PowerAction` re-exported. The Menu's Quit, Shut down, Restart are enabled (K.44) | The lights-down kept its time; toasts showed nowhere |
| `Display` | 6.8 | Adds `pixels() -> Result<Bitmap, DisplayError>` (default: unavailable; `Sdl3Display`'s method moved there). `Sdl3Options::window: Option<(u32, u32)>` (1280×720 when none). `Bitmap::png()` | Screenshots |
| `arl` | K.24, K.35 | Sets the ILBM cover encoder (depends on `arl-media`). `arl play` waits for the ROM search. `ARL_SCRIPT=<file>` (development): a display wrapper plays `size w h`, `wait ms`, `key name`, `shot name` (the next frame as PNG beside the file), `quit` | A run without a person on `SDL_VIDEODRIVER=offscreen` |
| Dependencies | section 1 | `unused_dependencies` and `unused_workspace_dependencies` warn. Removed until their code comes: `arl-metadata` from `arl-core` (T43), `md-5` (the hash job), `qrcodegen` (T52), `log` from `arl-media`, `quick-xml` (T62); the task adds the workspace line too | – |
| `arl-e2e` | 8 | `cargo test -p arl-e2e -- --ignored` (each test skips itself without what it needs; `ARL_ROMS`, `ARL_AMIBERRY`, `ARL_PD_GAME`): the user's Kickstarts found in place by `Roms`; Aardvarks (PD, Amigaland) started through `Launcher` and `Amiberry` on a `FakePlatform` stick, 10 s, quit through IPC, `Normal`, played once also after a restart; Amiberry reads a linked Kickstart with a linked `rom.key` (without the key link it does not). One Amiberry at a time (`/tmp/amiberry.sock`) | – |
| Not done | – | WHDLoad starts: WHDBooter 8.5 linked only `rom.key` into `whdboot/save-data/Kickstarts` and started a synthetic package with AROS; it finds Kickstarts by Amiberry's ROM list, which no run filled from `rom_path` (T19/T24: name links `kick40068.A1200` etc. there, or have the list scanned). No freeware WHDLoad game with data was found to try. The display hand-over on KMSDRM and the in-game quit chord (T55) need a Pi | – |

### K.47 T43: metadata service, covers, hash job

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Metadata` | `details, want_covers, estimate, refetch, unsure, candidates_for, choose, none_of_these` | Also `load(then)` (`App::load_library` calls it at `Ready`, after `Online::load`: bulk data and reference index on `Cpu`, then it follows the library), `set_genre(game, Option<GenreId>)` (a `user` record with `GenreMapper::label`, K.39), `hash(game, then)` (hashes the game's copies first in line). `candidates_for` with empty text searches the game's title | The launcher must wait for `hash` before a game's first start: a game may write to its disks (not wired: `Launcher` is T24's) |
| `RefetchEstimate` | `games, seconds` | Also `requests`: per game 2, +1 with a WHDLoad copy (article, cover, install page); `All` +5 (AmigaVision, Wikidata, three libretro lists); `seconds` = `requests` | The menu item names requests and time |
| Queue (`covers.rs`) | visible rows first | `Queue` of `(GameId, Mode)`, `Mode { Merge, Fetch, Refetch }`. One game at a time on `Net("metadata")`: one visible `Metadata` job while games wait (pause, cancel; a cancel empties the queue and its games go back to `Never`). `want_covers` replaces the wanted games; the first wanted one that waits goes next, and while it waits for its hashes nothing else starts. Games that left the library leave the queue | One request a second over all sites |
| States | `Never … Failed` | Queued when a game arrives not `Done` and `library.fetch_new` is on (also `Failed`: a site did not answer; tried again at the next start). `Done` is never fetched again but by `refetch`. `Merge` (no request: `none_of_these`, `set_genre`, a writable copy joining a `Done` game whose pictures are in the cache) keeps the state. `Cover::fetch` follows: `NotFetched`, `Fetching`, `Ready`/`NotNeeded` | – |
| Enrichment | match, records, pictures, merge | Match: the user's choice (database, else a block's `x-arl-match: user …`), else the copies' clues (stored media hashes, embedded ids; WHDLoad copy first), the first sure one, else candidates of all. Records: `LocalFiles` (first local copy, with its block and the found pictures and texts) and the offline providers (AmigaVision, Wikidata, catalog, WHDLoad DB) are made anew every time; the online ones (whdload.de, Wikipedia, libretro) only when their record is missing (`Fetch`) or always (`Refetch`); the user's record stays. A block with `x-arl-fetched` turns `Fetch` into `Merge`: a lost database or a new stick costs no request | Spec: once fetched, only local data |
| Key | `Library::set_key` | Sure: `GameKey::Known(known.id)`; the game joins the library's game with that key, else takes the key (several copies: through a game with an id of `Context::ids`, which the last copy merges back, so the game keeps its id and play data). The database follows with `move_variants` and the game row | K.27 left the database side of `set_key` open |
| Game properties | 4.5 | Title (and sort title), year, publisher, developer, players, genre and genres, control devices, languages (when given), rating (mean), `has_manual`, cover, match and metadata state. Not: kind, models | A changed kind would change unmatched keys |
| Pictures | `media/` | `MediaPlace`: `<copy folder>/media/<stem of its first file>/` beside the first copy on a writable source, else `<cache>/media/games/<key>/`. Pegasus asset names (`boxFront`, `titlescreen`, `screenshot2`, `boxBack`, …), extension by address; fetched by the provider whose record names the picture (`.part`, then renamed); 404/410 is no failure; a file already there is used (not by `Refetch`); one only in the old (cache) place is copied. Cover: the box front, else the first title or in-game picture (`CoverKind::Screenshot`). At most 6 pictures beside the cover. `Image` width and height are 0 | `arl-core` has no picture-size reader (`LocalMedia`'s is private) |
| Pegasus | `x-arl-` keys | Into the block of each copy on a writable source (its `Disk` lane; only blocks the sync made): `game`, `developer`, `publisher`, `players` (1, 1-2, 1-4), `release`, `genre` (English name), `description`, `x-arl-controls` (instructions), `x-arl-genre` (the user's genre only), `x-arl-id-*` (merged and known ids), `x-arl-match` ("title 0.97 hol:930", "user hol:1535", "user none"), `x-arl-fetched` (a merge keeps a block's date); `assets.box_front`, `.titlescreen`, `.screenshot`, `.box_back` only in the block beside the pictures. Not written: `x-arl-emu`, `-review`, `-video`, `-link`, `-source`, `-genre-source` | The offline providers give them again |
| `Details` | Proxy | One object per game while it is held; filled from the database (`StoredDetails`: merged form, credits by `Providers::credit`, candidates) and after each enrichment | – |
| Settings layers | 4.11 | The merged settings per provider as `GameDatabase(provider)` layers of every copy (layers of providers that no longer give any removed), stored with the variant | – |
| Catalog | K.39, K.34 | `OnlineCatalog` is filled from `online_entries` of each online source in the library, and again when its `ListAge` changes (read at the end of the turn, after `Online` stored the list) | No change in `online.rs` |
| Database | appendix H | `CacheDb::VERSION` 3: `found_media (variant)` and `match_choice (game)` added. `db::metadata`: `StoredDetails`, `StoredCandidate`, `FoundMedia`, `MatchChoice { Game(KnownId), NoneOfThese }`, `Clues`; `records`, `set_records` (replaces the key's), `set_record`, `details`, `set_details`, `found_media`, `set_found_media`, `clues` (stored media and embedded ids), `set_variant_hashes`, `set_variant_settings`, `move_variants`, `match_choice`, `set_match_choice` | `Variant` keeps neither embedded ids nor the found pictures |
| Hash job | pass 3 (K.37) | `arl_formats::Checksums`: SHA-1, CRC-32, MD5 in one pass, `of_file(path, inner, limits, proceed)`. Per source on `Disk(source)`, `Background` (`hash`: `Interactive`), visible `Hash` job: disks and save disks, WHDLoad archives, a folder install by its first slave; CD images and hard files not. Results: the variant's media hashes and `hashes_known`, the file table (`set_hashes`), and `x-arl-sha1` lines added only for files that have none; the first SHA-1 of a file is the one matching uses. A game waits for its copies' hashes before it is matched | Hashes before a game can change its disks |
| Sync (T29's) | embedded ids | `Restored::read` keeps the block's `known_ids()` as the copy's embedded ids; the pictures and texts a scan found go to `found_media`; `Block`, `names`, `find` crate-visible for `metadata::pegasus` | Agreed with the coordinator |
| `Providers` (K.31, K.41) | `all(http, install) -> Vec<Arc<dyn Provider>>` | A set: `all(data, cache, whdboot, language)` with a field per provider, `offline()`, `online()`, `bulk()`, `references()`, `credit(id)`. Snapshots in `<data>/db/`, refreshed copies in `<cache>/db/`; WHDBooter folders `<data>/amiberry/whdboot`, then `<install>/emulator/whdboot`. `refetch(All)` refreshes the bulk data and rebuilds the index first | The service needs the catalog, Wikipedia and the references by type; `LocalFiles` is made per copy |
| `MergePolicy` (K.39) | – | `whdload-de` in the Settings order after `whdload-db`; the ids by the providers' constants | Its chip-memory hint was dropped |
| Assets | – | `assets/db/amigavision-titles.csv` with `amigavision-MIT.txt`; `wikidata-amiga.json` (5,750 items, saved by the provider's own refresh on 2026-12-16) with `wikidata-CC0.txt` | Shipped snapshots (K.31, K.41) |
| `downloads.rs` (T48's) | – | The MD5 check uses `Checksums`; its own MD5 is gone | Agreed with the coordinator |
| Dependencies | K.46 | `arl-metadata` for `arl-core` and `md-5` for `arl-formats` are back, with their workspace lines; `Checksums::of_file` opens members with `Containers::open_path` and `entry` (K.46) | Their code is here |
| Not done | – | With `fetch_new` off nothing is enriched by itself (no local-only pass, so no local cover either); the pictures go beside one copy only; a game whose copies merge into another game's keeps its `Details` object under the old id | – |

### K.48 T53: online games in the UI

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| Types | designed by the task (K.1) | `widget::progress_ring::ProgressRing`, `widget::badge::{Mark, Badge, Badges}`, `widget::download_button::{DownloadButton, DownloadWords, DownloadChoice}`, `widget::activity::{Activity, JobWords}` | – |
| Shapes | 6.6: rings from textures made at start, icons from an atlas | `ProgressRing` draws `TileLook::ring` at its smallest size (28 units, a circle), scaled; the arc is that ring in amber cut by one clip per quarter (an upright cut near top and bottom, a level one near the sides). Badge discs are `TileLook::plate` at 12 units (a disc), scaled; a line is a row of overlapping discs; the cloud three discs on a bar. The arrow of "Download and play" is Inter's "↓" | No shape textures or icon atlas; a look of its own would need a slot in `Ui` (`ui.rs`) |
| `ProgressRing` | `ux.md` 4, rows 23, 29 | `new(stage, parent, ring patch, size, &frames)`, `set_progress(Option<f32>)`, `update` (each pass), `arc()`, `set_look`. The arc's start and length live in a hidden node's y and x, so the animator eases them (`Progress`, `ActivityTurn`); a turn's end asks for a frame and the next `update` starts another; with reduced motion the quarter stands still | `Target` has no free value |
| `Badges` | 3, row "Tile" | `new(&frames)`, `update(stage, look, tiles with their entries)` after the grid's update, `of(tile)`. A badge per tile slot (`Tile::badge`) whose entry is not local, following `GameChange::Availability` (a copy's tile: the variant's). Download → local: the ring fills, scale 1 → 1.3 → 0 (`BadgeGrow`, `BadgeShrink`), then the nodes go; other ways to local remove it at once. A new `TileLook` makes them again | – |
| `DownloadButton` | 2.6, 3 | `new(ui: impl Player, parent, game, note_y, width)`, `copy_of(game)` (the chosen copy if online, else the first online one, as `Downloads::start`), `is_shown`, `take_finished`, `set_focus`, `update`, `act -> Transition<U>`, `target_dialog(texts, prompt)`. Main button at least 380 wide: "Download and play" (arrow, left-aligned), the phase ("Downloading · 42 %", "Unpacking …") with a 6-high bar whose clipped fill moves in by `X` (`Progress`; `Pulse` while unpacking), "Retry download" in `error` (the button is made again: `Button` has no ink setter), disabled while the source is offline. Second button: Cancel, or Details after a failure (dialog: reason, Retry focused, Close, technical text). Line below: source · licence · size · "will be saved to GAMES-1"; "510 KB of 1.2 MB · from … · to …"; the reason in `error`; "… can't be reached". `start` gives none with the question open: the open `ChooseDownloadTarget` prompt becomes a dialog with a button per drive and Cancel | – |
| `DownloadWords` | 2.6, 3, 2.12 | `size`, `reason(failure)` (also `FileTooLarge`, K.46), `phase`, `facts(entry, sources)` (the marquee's line and colour; none when local), `toast(notice)` ("… is ready", "… could not be downloaded. …") | – |
| `DownloadChoice` | 3, row "Menu" | `of(game, &Downloads)`: `Cancel`, `Remove` (a failed download), `DeleteFiles` (a local game with an online copy and a copy below an `Amiga` folder, the rule of `delete_files`); `word()`, `choose(game, downloads)` | The Menu panel is T50's: it should list it |
| `Activity`, `JobWords` | 2.12 | `Activity::new(app, language, &frames)`, `update(stage, &mut TopBar, look)`: the summary's top job as "title · state", downloads by their game or "Downloading 2 games"; a 30-unit ring left of the words, progress while running with a total, else turning; hidden, it stops. `JobWords` (`title`, `state`, `summary`) holds the words that `ActivityPanel` had (T50's file, now using it) | One copy of the words |
| Hooks | approved | `TopBar::set_activity_lead(stage, width) -> NodeId`. `LibraryScreen`: `Badges` and `Activity` updated each pass, the marquee's facts from `DownloadWords::facts`. `DetailsScreen`: a `DownloadButton` for a game with an online copy, in Play's place; Play and the source line hide while it shows; actions go to it first; `next` plays once `take_finished`. `NoticeView::toast` hands download notices to `DownloadWords`. `SearchScreen`'s row "n online games match" goes through `FirstStart::show_online` (K.45); the focus goes to the online games when the row gives way. Library and search tests no longer assume an empty activity item | – |
| Not done | – | The marquee fades out and in again at every percent of a focused download (`Marquee::show` animates any change; an in-place fact update is T25's file). No cloud icon before online facts. Search results get no badges (`search.rs` would call `Badges` too). The Menu panel does not list `DownloadChoice`. No dialog for `SourceRemovedWhileWriting`, no scan line under the top bar. Details' hint still says "Play"; "… is ready" also shows when the page starts the game | Files of other tasks, or left for the UI polish task |

### K.49 T55: controller files, Workbench drawer, controller test and remap

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `ControllerFiles` (`arl-emulator` `amiberry/controller.rs`) | 4.11: files for the connected pads | `new(folder)` (`HostConfig::controllers()`), `QUIT_CHORD` (Start, Back), `DISK_CHORD` (Start, RightShoulder), `files(pads, plan, controls) -> Vec<(PathBuf, String)>` (one `<pad name>.controller` per pad, for `CommandLine::files`; names with `/`, `\` or NUL skipped), `set_mappings(database, user)` | – |
| Controller file | Amiberry's format | Amiberry 8.5.0 reads `<controllers_path>/<SDL gamepad name>.controller` when it opens a pad (no RetroArch `.cfg` there). Written: `hotkey_button=6` (Start), `quit_button`, `reset_button`, `menu_button` `-1`; `amiberry_custom_hotkey` (26 event numbers in SDL's button order): Back 303 "Quit emulator", right shoulder 394 "Insert next Disk Swapper slot in DF0:" only when the swapper has more disks than the drives (as the hints); `amiberry_custom_none`: Back gets the game's Start mapping, else 71 "Joy2 CD32 Play" with a CD32 pad in port 1, else 184 "P"; the game's other pad lines (`ControlLine`s of WHDLoad's database: SDL button or axis name, Amiberry event name; `hotkey+…` lines skipped) go to the layers without hotkey; `amiberry_custom_axis_*` 6 numbers | Amiberry has no chords: on a gamepad 8.5.0 quits on `quit_button` alone, without the hotkey. The hotkey button itself reaches no game, so Start's defaults (P, CD32 Play) move to MENU. Event numbers are places in `inputevents.def`, the same in 8.3–8.5 and on the main line since; the names (WHDLoad's database writes "Esc" for "ESC") are matched without case |
| Checked | – | Amiberry 8.5.0 headless with a virtual SDL gamepad (an `LD_PRELOAD` library calling `SDL_AttachVirtualJoystick`, outside the repository): the file is read ("Controller cfg file found"); IPC `SETTINGS_CUSTOM_CONTROL_GET 1 hotkey back` gives "Quit emulator", `… rightshoulder` the swapper event, `none back` "P"; Back alone and Start alone do nothing; Start + right shoulder puts disk 2 in DF0; Start + Back ends Amiberry within 0.3 s; F11 (a pushed SDL key event) ends it too. A config line `joyport1_amiberry_custom_none_b=…` from `-s` was not applied by 8.5.0 and left the file's layers in place | WHDLoad starts, where WHDBooter applies the database's lines itself, were not tried (no WHDLoad game here). A real pad and THEGAMEPAD are not tried |
| `set_mappings` | – | Copies ARL's SDL database and the user's mapping file (an empty file without one) to the controllers folder as `gamecontrollerdb.txt` and `gamecontrollerdb_user.txt` | Amiberry names pads by these files and finds a pad's controller file by that name; it seeds its own copies only when `gamecontrollerdb.txt` is missing. Its bundled user file has Competition Pro (another GUID than ARL's), INNEX Genesis and A600GS pads, which ARL's database lacks |
| Drawer `assets/amiga` (`ARL:`) | 4.11 | `Disk.info` (volume), `Back to launcher` (script `ARL:C/host-quit`) with a project icon whose default tool is `C:IconX`, `C/host-quit` of Host-Tools 2.10 unchanged (GPL-3.0-or-later; release archive SHA-256 `42ab3b14…e9ea`), `COPYING` (GPL-3), `README` (source: BlitterStudio/host-tools tag v2.10, commit `db52172b`). Icons are DiskObject version 1 (Workbench 1.3 format) in the Workbench 2+ palette, drawn for ARL; the drawer's test checks their headers | `host-quit` has no Workbench start (it reads its arguments from the registers and replies no WBStartup), so IconX runs it. Checked: Kickstart 1.3 and 3.1 booting a folder whose startup-sequence runs `ARL:C/host-quit`, with the drawer mounted as `AmiberryCommand` does, end Amiberry; a missing command does not. The icon in a Workbench is not checked (no Workbench here). GPL: T59 should ship the Host-Tools source archive beside the package |
| `ControllersScreen` (`arl-ui` `screen/controllers.rs`) | 2.9 Test | `new(ui)`; implements `Screen`. A drawn pad (THEGAMEPAD's names, Xbox names and LT/RT when that pad was used last) whose button lights up on its action, the button pressed last with what it does, the in-game chords and keys. B twice in a row closes (B itself is tested). Settings › Controllers › Test controllers pushes it (row in `settings.rs`) | Screens get actions, not buttons: a button is known by the action it gives, with "Confirm with"; directions come from D-pad, stick and arrow keys alike |
| `RemapScreen`, `MappingFiles` | 2.9 Remap | `RemapScreen::new(ui, &GamepadInfo, MappingFiles { database, user })`: asks A, B, X, Y, L, R, HOME, MENU in turn (directions do not count, a button used twice is refused), then the D-pad chooses Save, Start again or Cancel and any button confirms; Esc or the right mouse button cancels. The pad's mapping lines for this platform (same name; USB vendor and product in the GUID) come from the user's file, else the database; each asked button gets the binding of the button pressed for it; Save replaces the pad's lines in the user's file. A pad without a line cannot be remapped (SDL's own mappings, HIDAPI pads) | Not in Settings yet: the `Ui` does not know the mapping files. Needed: `Ui::set_mapping_files` (or the like) from `arl`, with the two files it gives `Sdl3Options`, then one row per connected pad in `settings.rs`. The launcher reads the user's file at its start, Amiberry before a game through `set_mappings` |
| Not wired | 4.11 | `HostConfig::command` (T19) should add `ControllerFiles::files` and call `set_mappings` before a start; `LaunchPlan` needs the names of the connected pads (`Ui::gamepads`, T27/T24) and the game's controls (`Details::controls`, T24). `Hints` could take its chords from `ControllerFiles::QUIT_CHORD` and `DISK_CHORD` | Files of other tasks |
| `texts.rs` | – | Words of the test and remap screens, `InAGame` | – |

### K.50 T59: packages

| Where | 7.4, 7.5 | Built | Reason |
|---|---|---|---|
| Tree | `amiga/ARL/` at the root | `data/` is `assets/` copied, so the drawer is `data/amiga/`; the snapshots in `data/db/` get the time of their last commit | `Launcher` looks in `<data>/amiga` (K.49); the program prefers the newer of snapshot and refreshed copy by modification time |
| `.deb` | `emulator/` holds Amiberry's package; `cargo zigbuild` against glibc 2.28 | The files of Amiberry's package below `emulator/usr/` and a start script `emulator/amiberry`; one package per Debian release (`<v>+bookworm`, `<v>+trixie`), each built natively in that release (arm64 on GitHub's arm64 runners). Service `/usr/lib/systemd/system/arl-kiosk@.service` installed, not enabled; group `arl-kiosk` created | Amiberry's package depends on the library versions of one release; Amiberry 8.5 finds its data relative to its program; a cross build needs an arm64 sysroot with SDL's headers |
| Other Linux | AppImage and its `.home` | The AppImage unpacked (links as copies) with the start script | Needs no FUSE (no `libfuse2` on Ubuntu 22.04 and later); the tree also unpacks onto exFAT sticks; ARL sets Amiberry's folders itself |
| Arch Linux, Manjaro | – | Package `arl` (`.pkg.tar.zst`, `makepkg` with `packaging/arch/PKGBUILD`): the tar package's tree in `/opt/amiga-rocket-launcher`, `/usr/bin/arl`, desktop entry, icons, `/usr/share/licenses/arl`; dependencies from Arch's repositories; no kiosk service. x86_64 in the workflow | Asked for by the user; Arch's official container image is x86_64 only |
| Windows | Amiberry's portable zip | Without its marker `amiberry.portable` | With it Amiberry ignores `AMIBERRY_HOME_DIR` |
| Licences | `GPL-3.0.txt`, `SOURCE.txt` | Also the source archive of Host-Tools 2.10 in `licences/`; the release attaches Amiberry's source and third-party source archives | GPL-3 section 6 |
| SDL3 on Windows and macOS | 7.4 (static SDL3, `arl` alone in the tree) | SDL's own release build of the version `sdl3-sys` is made for (pinned in `packages.json`): `SDL3.dll` beside `arl.exe`; `SDL3.framework` in `Contents/Frameworks` (feature `framework` of `arl-display-sdl3`). Linux keeps the static build | Building SDL from source took minutes of every CI run; SDL publishes no Linux libraries |
| Portable | `arl.portable` | `-portable` archives of the tar and zip packages | The user's `data/` (K.3: `<home>/data`) is the install's `data/`: an update must keep `library.sqlite`, `user-data.json`, `amiberry/`, `games/`. A separate folder name in `AppPaths::portable` (T05) would make an update a plain replacement |

### K.51 WHDLoad starts with the user's Kickstarts

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| Amiberry 8.5.0 | K.16, K.46 "not done" | Facts from its source (`amiberry_whdbooter.cpp`, `amiberry.cpp`, `amiberry_gui.cpp`, `rommgr.cpp`): WHDBooter links `kick31034.A1000`, `kick33180.A500`, `kick34005.A500`, `kick37175.A500`, `kick39106.A1200`, `kick40063.A600`, `kick40068.A1200`, `kick40068.A4000` and `<rom_path>/rom.key` into `<whdboot>/save-data/Kickstarts` (never into `WHDBOOT_SAVE_DATA`), each from Amiberry's ROM list by ROM id; links point to the ROM files themselves, encoded ones too (WHDLoad decodes them with that `rom.key`). It builds an A1200 with the list's first of 3.0, 3.1, 3.1.4, 3.2, and an A600 only when 2.05 is in the list. The list is `[DetectedROMs]` of `amiberry.ini` in Amiberry's settings folder (`$XDG_CONFIG_HOME/amiberry`; `~/Library/Application Support/Amiberry`; `%LOCALAPPDATA%\Amiberry`), scanned from `rom_path` only when it is missing or with `--rescan-roms`. The scan decodes `AMIROMTYPE1` only with keys loaded before it (`<AMIBERRY_HOME_DIR>/rom.key`, `rom.key` or `roms/rom.key` in the working folder); a `rom.key` inside `rom_path` is skipped. A file given with `-r` is identified by itself | The list in the shared `~/.config/amiberry/amiberry.ini` had no Kickstarts: AROS, and only `rom.key` for WHDLoad |
| `HostConfig` | K.16 | A game start: `-o amiberry_config=<file> --log --rescan-roms`. Every run on Linux: `XDG_CONFIG_HOME=<home>/settings`, created before the start | The ROM folder changes with each start. Our own settings folder keeps the user's Amiberry ROM list; on Windows and macOS a start still replaces it (`HOME` or `LOCALAPPDATA` would be needed; T56, T57) |
| `AmiberryCommand` | K.16 "`--autoload` without `-r`" | WHDLoad: `--autoload <file> -r <the plan's Kickstart>`, except for a CD32 or CDTV machine | Else WHDBooter boots 3.0 before 3.1; `-r` after `--autoload` replaces it (log: "Known ROM 'KS ROM v3.1 (A1200)' loaded") |
| `RomFolder` | K.26, K.46 | `rom.key` is linked into the ROM folder and as `<data>/amiberry/rom.key` (a link there from the last start is removed). A WHDLoad start links every ROM of the set except Kickstart 2.05, unless that is the chosen one | Amiberry reads the key from its home before the scan. With 2.05 WHDBooter builds an A600 (68000), which a 3.x A1200 ROM does not boot |
| `arl-e2e` | K.46 | Dev-dependencies `arl-testkit`, `arl-media`. `ARL_WHDBOOT` (WHDLoad's files of an earlier fetch, copied into the home; default `/workspace/arl-cache/amiberry/whdboot`, else the launcher fetches), `ARL_WHDLOAD_GAME` (default: Trap Runner, `/workspace/arl-cache/fixtures/whdload-free/`, see `SOURCE.txt` there). A generated slave asks for Kickstart 1.3 and, once WHDLoad calls it, writes `SERPER` (Amiberry logs it) and loops: it is called only when WHDLoad loaded the encoded 1.3 through WHDBooter's links (not without the key link in the home, not with a wrong CRC); the machine runs 3.1. Trap Runner reaches its title (more than 16 colours in an IPC `SCREENSHOT`) | – |
| Slave Kickstart name | – | WHDLoad loads `Devs:Kickstarts/kick` + `ws_kickname`: slaves name `34005.A500`. The examples "kick34005.A500" of `SlaveBuilder::kickstart` and `Slave::kickstart` are the file name; their owners may correct them | Seen in Amiberry: "devs:kickstarts/kickkick34005.A500" not found |

### K.52 T52: details page in full, viewer, reader, controls sheet, versions, chooser, link card, emulator settings

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `DetailsScreen` | K.40 | Implements `Screen<U>` for `U: DetailsHost` (new trait in `details.rs`: `game_menu(game)` and `search()`, each `-> Transition<Self>`; `Ui` opens `MenuPanel::new(ui, Some(game))` and pushes `SearchScreen`, the tests' player stays). The first view adds the rating line (`★★★★☆  4.3 · 128 ratings`, votes summed over the sources), the screen of screenshots (1184, 132, 640×480, only on a canvas of 1920 or more; screenshots and title screens, 1.5 s, then 5 s each, cross-fade `Slideshow`, dots, a light in the ambient colour; none: the cover's `Backdrop` recipe), the buttons Version ("WHDLoad · AGA", with several copies), Controls (with control lines or text), Manual (with a manual), Favourite (☆/★), More (…, the Menu), and "Not sure which game this is" with Choose while the match is `Unsure`. The cover and the page lie in a scroller; Down goes description → buttons → Choose → section by section, the page scrolls so that the section's heading is at y 132, and the compact header (48×60 cover, title, Play for the pointer) fades in. HOME `Pop`, MENU `game_menu`, Y `search`, Favourite toggles, L/R `Replace` with the previous or next game of the browser's view (slide out and in, `GameOut`/`GameIn`; not the search's results), the wheel moves by sections, the pointer focuses buttons, Choose and cards. A screen it opens (reader, viewer, controls) covers it without a way out; the launch screen gets the cover's place on the canvas | `ux.md` 2.5, 4 rows 18–20 |
| Download button (T53) | K.48 | While it shows, it is the action row: the other buttons hide and actions reach it only with the focus there | `DownloadButton` keeps Left and Right for its own two buttons |
| `Sections` (`details_sections.rs`) | – | `new(stage, parent)`, `show(stage, &Content)` (made again only when the description of the sections changed; the focus stays on the kind of section and card), `pictures(details)` (in-game, title screen, box back, disks, maps, others), `stars`, `media` (the source line's words), `set_focus`, `step`, `top`, `opens() -> Opens` (`Viewer`, `Link`, `Reader`, `Controls`, `Settings`, `Refetch`, `Change`, `Nothing`), `point`. Sections in order, each only with data: Screenshots and images (320×240), Videos (preview, title, source · 12:32), Controls (a card per device, 6 lines "input → action"; else the text), Disks and settings (always with a copy: media, each disk "Disk 1 · file · DF0", the swapper note; right: Kickstart, model, processor, JIT, memory, display, fast disk loading, runs from hard drive, each "value · origin", the user's in amber), Ratings and reviews (a card per source's rating; review cards with issue, date, score, 3 lines), Manual and instructions, About (always: developer, publisher, year, genres, players, languages, licence of the copy or its online source, "Info from" the credits; cards of the links, Refetch info, Wrong game? Change…). Cards are plates with a ring that shows with the focus (`CLEAR` ↔ `text`), not `Button`s | Plates and rings have square corners (K.19) |
| `ImageViewer` | screen | `new(pictures, at)`, `shown() -> (at, whole pixels)`; `Screen<U: Player>`. `Fit` recipe at the screen's pixels; A switches between fitting and whole multiples of the pixels; Left/Right, L/R and the wheel flip with `ViewerSlide`; counter "2 / 3" | – |
| `Reader` | screen | `text(title, text)`, `pages(title, paths)`, `position() -> (page, scroll)`. Text: blocks of 30 lines laid out once for their height; only blocks within a screen of the visible part have labels (textures). Pages: `Recipe::Page` at the canvas width less the margins; A shows the whole page; L/R turn, counter "Page 1 of 3". Up/Down three lines, LT/RT a screen, Home/End. A PDF (pages that are no pictures) opens the reader with the note and its place: no PDF renderer | `ux.md` 2.5: "If a manual cannot be shown as pages: Link card" needs an address |
| `ControlsSheet` | screen | `new(game, details, device)`, `device()`. Tabs per device of the game or its lines; the joystick and CD32 pad tabs start with "Joystick in port 2: the D-pad moves, A fires"; "No controls known for this game" without lines and text; the control text below | No drawing of the pad: T55's `PadDrawing` (`controllers.rs`) is private and made for `Ui` |
| `LinkCard` | overlay | `new(title, address)`, `address()`; `Overlay<U: Player>`, dialog scrim. QR code 360 units (`ImageSource::Qr` in `Fit` at its pixels), the address in `online`, "Scan the code …", Open in browser (where `open_web_address`) and Close | – |
| `VersionList`, `GameChooser`, `EmulatorSettingsPanel` | overlays | Sheets (T50's `Sheet`), right, 600 wide, `Overlay<U: Player>`. Versions: "Floppy disks · A500 · German" with the place ("GAMES-1 › folder", "Online · Amigaland · 1.2 MB"), the chosen one marked; A `Game::choose` and closes; `VersionList::label` names the Version button. Chooser: "Shown as …", the details' candidates (else `candidates_for(game, "")`, "Looking for games …", "No similar games found"), "None of these"; A `choose` / `none_of_these`; no covers in the rows. Emulator settings: the 14 keys with "value · origin" (the user's in amber), a sub-list of `allowed` values with the current one marked, which `set_override`s; Reset to automatic (`reset_all`) while one is the user's. `SettingNames` gives keys, values, origins | Panel rows; the emulator settings are a panel, not a full screen |
| `Sheet` (T50's `panels/mod.rs`) | K.44 | Its methods take `&mut impl Stage` instead of `&mut Ui` | The overlays above work for any `Player` |
| `MenuPanel` (T50's) | K.44 | Refetch info for this game (`refetch(Scope::Game)`), Emulator settings (opens the panel; disabled without a copy), Wrong game? Change… (the chooser); Refetch info… › "This view (n games)" / "All games" → dialog "Refetch info for n games?" with the time (`estimate`), Refetch / Cancel; Games to identify (only with unsure games, their number) › the games, each opens the chooser | Approved |
| `LibraryScreen`, `SearchScreen` (T30's, T51's) | K.40 | Pass `Metadata::details(&game)` instead of `Details::new` | The page shows nothing of the stored details otherwise |
| `ImageSource::Qr` (T18's `pool.rs`) | 6.6 | Made with `arl_media::Qr` at the largest whole number of pixels per module within the recipe's size; not in the disk cache | Approved |
| `Qr` (`arl-media`) | – | `Qr::new(text) -> Result<Qr, QrError>` (medium error correction), `side()` (modules with the quiet zone of 4), `bitmap(size)` | – |
| `Launcher` (T24's) | K.47 | `new(ctx, &Rc<Metadata>)`; a game that was never played (`play_count` 0) starts after `Metadata::hash`, in the step `Unpacking`; a cancel meanwhile ends it | Approved: a game may write to its disks |
| `Metadata` (T43's) | K.47 | With `library.fetch_new` off, a game not `Done` is queued as `Mode::Local`: a merge (no request) that is skipped when the game's records are stored, so covers and texts beside a game show without fetching and not again at each start. A hash wait whose source or root is gone goes on (it waited for ever) | Approved |
| Words | – | `texts.rs`: the page, sections, settings names and origins, versions, chooser, link card, viewer, reader, controls sheet, refetch dialog | – |
| Not done | – | Overrides of emulator settings are not stored: nothing writes `EmulatorSettings` of the user's layer (T29's `sync.rs` stores the chosen copy only). The candidates' covers and the pad drawing are not shown. `RomDialog` has no QR code yet (T31's file). The cover does not fly back to the new game's tile after L/R | Files of other tasks |

### K.53 wiring: controller files, Remap, stored overrides and leftovers of K.48–K.52

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `LaunchPlan` (T19) | K.49 "Not wired" | New fields `pads: Vec<String>` (SDL's names of the connected pads) and `controls: Vec<ControlLine>` (the game's controls) | – |
| `ControllerFiles` (T55) | K.49 | `files(plan)` instead of `files(pads, plan, controls)`; `set_mappings(bundled: &[PathBuf], user)`: the bundled files go into `gamecontrollerdb.txt` one after the other. Exported as `arl_emulator::ControllerFiles` | Pads and controls are the plan's |
| `HostConfig::command` (T19) | K.49 | A game start also writes the controller files of the plan's pads (`CommandLine::files`) | – |
| `Launch` (T24) | K.49 | `display_released(pads: Vec<String>)`: the plan gets the pads and the controls of `Metadata::details(game)` (held from `play`); the step `Starting` gives Amiberry the mappings (`set_mappings`; a failure is logged, the game starts). `Hints` take `ControllerFiles::QUIT_CHORD` and `DISK_CHORD`. `Ui::hand_over` reads the pads' names before it releases the display; `arl play` passes none | Pads are read where the display is given up; no change in `details.rs` |
| Mapping files | K.49 "Not in Settings" | `Install::gamepad_mappings() -> Vec<PathBuf>` (SDL's database, then `assets/ui/gamecontrollerdb-amiberry.txt`); `Environment::user_mappings()`. `arl` gives SDL the bundled files and the user's; `Ui::new` takes the same from the environment (`Ui::mapping_files`) instead of a setter. `MappingFiles { bundled, user }` (was `database`) | One definition of the files for SDL, Remap and Amiberry |
| Amiberry's pads | K.49 `set_mappings` | Competition Pro, INNEX Genesis and A600GS lines of Amiberry 8.5.0's `gamecontrollerdb_user.txt`, unchanged, in `assets/ui/gamecontrollerdb-amiberry.txt` with a GPL-3.0 note (not in the Zlib database); `packaging/README.md` lists it | Amiberry's lines are GPL; a file of their own keeps the database's licence clean |
| Settings › Controllers (T54) | K.49 | A row "Remap buttons" per name of connected pad (value: the name) pushes `RemapScreen` | Pads of one name share a mapping |
| `Marquee::show` (T25) | K.48 "Not done" | The same title again replaces the fact line in place, without fading | A download's progress changed it at every percent |
| `SearchScreen` (T51) | K.48 | Each result group has `Badges` | – |
| `NoticeView` (T31) | K.48 | `SourceRemovedWhileWriting` opens a dialog ("GAMES-2 was removed while saving", "The last download may be incomplete.", OK) through the new `Navigator::open` | – |
| `DetailsScreen` hint | K.48 | A says "Download and play" while the download button shows | – |
| `EmulatorSettings` (T11) | K.52 "Not done" | `EmulatorSettingsChange::User` when the user's layer changed; `overrides()` | Stored without listening to every layer |
| `LibrarySync` (T29) | K.52 | Watches each copy's settings: on `User` the variant's layers go to the database (`set_variant_settings`) and the game's Pegasus blocks are written. `UserData::settings` (copy's first file → values) is `x-arl-emu-user`, one line per copy: `<file>: <values as JSON>`; a copy the database does not know gets its user layer from there | Appendix I names `x-arl-emu-user`; per copy because one block holds all copies of a folder. JSON keeps the values' kinds without a text form per setting |
| `PadDrawing`, `Part` (T55) | K.52 "Controls sheet" | `pub(crate)`, on any `Stage`; `ControlsSheet` shows it scaled 0.6 right of the table on the joystick and CD32 pad tabs, the default joystick's buttons and those of the game's lines (SDL names) lit | – |
| `Dialog` (T26) | K.52 "RomDialog has no QR code" | `code(address, words)`: a 240-unit QR code at the right with words below; the text takes up to 10 lines then. `RomDialog::dialog` shows the shop's with "Scan to open the shop" | `ux.md` 2.11 |
| Tests | – | `HeadlessProbe::is_asleep()` (poll waits without deadline) and `wakes()`. The idle loop test counts a round only when its worker's result alone woke the sleeping loop with the database open; the jobs waker test waits for the waker's call | Both failed under load |
| Slave Kickstart names | K.51 | The examples of `SlaveBuilder::kickstart` and `Slave::kickstart` name "34005.A500" | – |
| Not done | – | Pads connected while a game runs get no controller file until the next start. The UI's `notices_show_as_toasts` test still waits 1.5 s for the library. A Workbench or WHDLoad start with a real pad and the stored overrides on a second device were not tried | – |

### K.54 polish-covers: generated covers, app icon, Workbench icon

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `ThumbSize::generated` (T06) | K.9 | `generated(screenshot: Option<Image>, cover: &CoverFacts, &FontSet)`. `CoverFacts { title, genre, label, year: Option<u16>, publisher }` (`arl-media`, `Hash`): `genre` the main genre's id (its first part gives the hue), `label` the words above the title. The poster of `docs/design/icons/README.md` 5 at 160, 240 and 480 (grid 240×300 scaled): screenshot (Sharp up to 400 px wide) or motif `h mod 4` mirrored by bit 16, faded over 40 above F; top shade; label, title in the first of the five sizes that is neither cut nor breaks a word (else 26/25, cut), rule and credit; edge. Ambient: art, or with a screenshot the thumbnail's. `CoverFacts::VERSION` (2) for the disk cache | The design's layout; one value the media pool can key and hash |
| Label width | README 5 | The label is one line of at most 160 units (18 to 178), cut with "…" ("BOARD, CARDS AND…") | The badge (x 186–231) only ever covers the picture |
| Title cut | README 5 | The 4th line of 26/25 is cut at any character with "…" (`TextLayout`'s rule), not at a word as in `cover-examples.svg` | – |
| `ImageSource::Generated` (T18) | K.19 | `{ cover: CoverFacts, image }` (was `title`); disk key `("generated", cover, screenshot's path, size, mtime, recipe, CoverFacts::VERSION)` | – |
| `Face::game` (T25) | – | `game(game, &Captions)`; `Captions::cover(game) -> CoverFacts`: the main genre's first part and its name (`Captions::genre`); applications, demos and disk magazines get `Word::Application`, `Demo`, `DiskMagazine` as label. The library's tiles also follow `Kind`, `Genre`, `Year` and `Publisher` changes | Words come from `texts.rs` |
| `TextStyle` (T07) | K.6 | `spacing` (CSS letter-spacing, scaled and shrunk with the size), `spaced(px)`; `TextLayout::baseline()` (the first baseline in the rasterised text) and `is_broken()` (a word was wider than a line) | Covers place text by baselines and try sizes |
| `Bitmap` (T06) | K.9 | `fill_circle(centre, radius, line, colour)` (disc or ring), `fill_rect` (fractions of pixels covered in part), `mask_rows(opacity)`; `Colour::hsl` | Motifs at any scale |
| App icon | README 4 | `tools/app_icon.py` (resvg) writes `packaging/icons/app-icon-<16…1024>.png`, `app-icon.ico` (16–256, PNG images) and `app-icon.icns` (PNG images, tile 824 of 1024 in whole pixels). `.deb`: `hicolor/<n>x<n>/apps` and `scalable` (the design's SVG), `Icon=` in the desktop entry. Windows: `tools/package.py` writes `arl.res` (RT_ICON, RT_GROUP_ICON) from the `.ico` and links it into `arl.exe` (`CARGO_ENCODED_RUSTFLAGS` with `+crt-static` and `link-arg`). macOS: `Contents/Resources/app-icon.icns`, `CFBundleIconFile`. Window: `Sdl3Display` sets the 64 px PNG (compiled in) as window icon | The `.res` was linked into a resource-only DLL with lld-link and read back; MSVC's link.exe, the `.ico` and `.icns` in Windows and macOS are not tried here. The tar package has no desktop entry, so no icon files |
| Workbench icon | K.49 | `tools/workbench_icon.py` writes `assets/amiga/Back to launcher.info` from `workbench-icon.txt`: DiskObject version 1, revision 0, 48×24, 2 planes, project with default tool `C:IconX`, complemented when selected | Read back plane by plane; not shown in a Workbench (none here) |

### K.55 polish-ui: icons, shapes, glyphs, backdrops

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| Icon atlases | 6.6 "icons from an atlas" | `tools/icons.py` renders `docs/design/icons/ui` then `glyphs` (98, name order) with resvg into `assets/ui/icons/icons-<px>.png` (white with alpha; 13, 19, 20, 24, 28, 32, 36, 37, 48, 56, 64, 72, 96: the icon sizes 20, 28, 36, 48, 96 at 720p and 1080p, 28 and 36 also at 1440p and 2160p) and `index.json` (order, 10 cells a row, 1 pixel around each). The atlases are compiled into `arl-ui` (`include_bytes!`); a test checks the index against `texture::Icon` | No SVG renderer and no asset path in the program |
| `Icon`, `Sprites` (`texture/sprites.rs`) | – | `Icon` (one variant per file, `ALL`, `name()`). `Sprites`, held by `TextureCache::sprites()`: shape textures (`Shape::nine_patch`) by shape and size in pixels, an atlas per pixel size (the size asked for, else the next larger, else the largest, scaled), a fade strip; made when first drawn, dropped when the root's scale changes, forgotten with `forget_textures` | Shapes and icons need no handles and come back by themselves after the display was released |
| `Scene` (T08) | K.8 | `draw(display, &mut Sprites)`. New `NodeKind::Shape(ShapeNode { shape: Shape, radius, tint })` (widths and radius in units; `ShapeNode::PILL` = half the shorter side), `NodeKind::Icon(IconNode { icon, tint })` (the node's height picks the atlas), `NodeKind::Fade(colour)` (transparent at the top to the colour at the bottom); `NodeKind::plate`, `ring`, `icon`. Nine-part pieces meet on whole pixels | Seams showed between corner and edge parts on the software renderer |
| `TileLook` (T25) | K.29 | `TileLook::new(thumb)`, only the thumbnail size; plate, ring (outer radius 14) and glow are shape nodes. `Ui::tile_look()` makes no textures. The "All …" tile shows the `all` icon (96) instead of nine discs | – |
| `ProgressRing`, `Badges`, `Activity` (T53) | K.48 | `ProgressRing::new(stage, parent, size, frames)` (no `set_look`): track and arc are circles of `RING_WIDTH`. `Badges::update(stage, tiles)`, `Activity::update(stage, top_bar)` without a look. Badges: disc 40 with `cloud`, `cloud-off`, `exclamation` (on `error`) at 28, the download ring 36 with `arrow-down` 20 | – |
| `Button`, `Look`, `Ring` (T26) | K.32 | `Look { icon_padding, radius, … }` (`RAISED` 12, `FLAT` a pill); `Button::set_icon`, `set_icon_colour` (the favourite's amber star, the download arrow), `icon()`; an icon alone makes a 64 square (a disc on the top bar). `Ring::new(scene, parent, colour, line, radius)` is one shape node | README 6 |
| `Row`, `Panel` (T26) | K.32, K.44 | `Row::set_icon` (icon at 16 in the row, label at 68: 40 and 92 from the panel's edge); the arrow is `chevron-right`, the tick `check` in a box of radius 6. `Line::icon` for sheets; `Panel::set_overlay` (sheets): at the right edge rows reach to 16 from the screen's edge | The Menu's longest words fit as in `usage.svg` |
| `TopBar` (T26) | K.32 | `browse` icon before the path, `view` with label and an amber count disc, `search` and `more` as discs; items from the safe margins | README 6 |
| `HintBar` (T26) | K.32 | Glyphs of the atlas: `pad-a/b/x/y`, THEGAMEPAD `pad-l/r/home/menu`, Xbox `pad-lb/rb/lt/rt`, Start `pad-menu`, Back `pad-view`; D-pad and arrow keys; a pad's left and right (up and down) of one word share `pad-dpad-h` (`-v`, all four `pad-dpad`). Key caps: 30 high, outline 3, radius 6, Inter SemiBold 20 | README 3 |
| `Navigator::add_toast`, `Toast::new` (T26) | K.32 | Take `(Icon, Colour)`; `NoticeView` picks it by notice (`check-circle` ok, `error`, `eject`, `chip`, `cloud-off`, `warning`, else `usb`). Toast radius 12, icon 36 at 24 | – |
| Other screens | – | Details: `play`, `layers`, `gamepad`, `book`, `star`/`star-fill` (amber), `more` on the buttons (`Extra::Favourite(on)`); chips 44 high as pills with icons; the drive's icon before the source line; the screen without screenshots asks for the cover's backdrop (it never asked); its light is a glow; the page fades under the hint bar. Menu, Browse by and Settings sections with icons; empty states with their 96 icon; first-start cards with radius 12 and a 48 state icon (`check-circle`, `warning`, else the card's `chip`, `usb`, `cloud`), the scan bar a pill; dialogs and the index bubble radius 24; query field with `search`; Space, Delete and Clear keys with icons; download button with `download`, `refresh`, `close`, `chevron-down` | `usage.svg` |
| Backdrops of generated covers | K.19 | A `Generated` source without a screenshot makes other recipes from the drawn poster (`S240`) | The library and details showed no backdrop for games without images |
| Library and search fade | K.38 | One `Fade` node and a `bg` rectangle instead of eleven bands | Bands showed as steps |
| Not done | – | No cloud icon before online facts in the marquee; dialogs' buttons, help, viewer, reader, controls sheet and link card keep words without icons. Screenshots by `ARL_SCRIPT` use the keyboard: the pad glyphs are checked by tests only | – |

### K.56 fix-firststart: first start, desktop window, folder names, folders and sticks by choice

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `FirstStart` games card | `ux.md` 2.10 | The status is one line, as wide as the scan bar, so the bar stays under it (the card keeps the design's 136 height). One drive is named ("USB · GAMES-1: 1,204 games so far, still scanning …"); several give a total ("1 game on 3 drives so far · scanning 2 drives", "1,204 games on 3 drives"). Checked for text over a bar: activity panel rows (one line ends at 48, bar at 50), download button (one line ends at 52, bar from 52), top bar activity and Settings storage (no bar) | Two lines ran over the bar |
| `Platforms::native` | – | `ARL_VOLUMES=<folder>` (development): each folder in it is a mounted stick named after it (`FakePlatform::stick`); made or removed while running, it is put in or pulled out | Screenshots with sticks without sticks |
| `Settings::new(paths, kiosk)`, `Settings::open(paths, kiosk, turn, jobs)` | 5.6 | `kiosk` is the platform's (`ARL_KIOSK`): `screen.fullscreen` defaults to it, so a desktop starts in a window. The switch applies at once (as before); `arl --fullscreen` starts full screen for one run; a device profile's `kiosk` still forces it | Decision "Desktop starts as a window" |
| `Kiosk::detect` (T58) | K.50 | Only `ARL_KIOSK` (set, not empty, not "0"); a virtual console on standard input no longer counts | A console login is not a kiosk |
| Keys | `ux.md` 5 | F11 no longer gives `Action::Fullscreen` (no key does; Help lists none) | F11 is Amiberry's quit key |
| `Sdl3Display` window | K.46 | The first window is 1280×720, at most the primary screen's usable area; a script's size is kept | – |
| Device source (`Sources`) | 4.1 | Its name follows `device_folders`: the only folder's name, else empty (the UI says "Your folders"); writable only with a folder, so without folders it takes no downloads (`Downloads` fails such a target as `TargetReadOnly`) | Decision "No This device" |
| `AppPaths::games` | 7.3 | `~/Amiga games` (portable: in the portable folder): `library.device_folders` on a kiosk; a desktop has none by default (was `<data>/games`) | – |
| `Texts::source(&Source)`, `Texts::path(&Path)`, `Captions::place(&SourceId)` | – | The one naming rule of sources (a stick's label, an online source's name, the folder's name or "Your folders"); a path with `~` for the home folder. Details and the versions list show a copy in the user's folders by its path ("~/Amiga games/Lemmings"); ROMs outside sticks are named by their folder ("found in Kickstarts", Settings: the path). `Word::ThisDevice` and `OnThisDevice` are gone; `RomFound` is "{} found {}" with `OnDrive`/`InFolder`. `arl scan` prints "Your folders" for several | – |
| `MountedSticks` (T29) | K.27 | `set_marking(bool)` (new: on): off, a volume without a marker gets the derived id and is not written to. `StickIdentity::mark(now)` writes a marker with the identity's id | A stick the user did not choose stays untouched |
| `Settings` | 5.6 | `library.all_sticks` (default: kiosk), `library.chosen_sticks: Arc<[StickId]>` (one id per line); `LibrarySettings::add_folders(folders)` | – |
| `Sources` | 4.1 | `offered() -> &Rc<ObservableVec<Rc<Source>>>` (sticks not scanned, not in the library), `use_stick(&source)` (marks it when writable, remembers its id, connects it). A new stick is used when it has a marker, `all_sticks` is on or its id is chosen; else it is offered with `NoticeKind::StickOffered { name }` and `NoticeAction::UseStick(source)`. Turning `all_sticks` on uses the offered ones; the watcher marks new sticks only while it is on | Decision "Sticks only by choice" |
| `Display` | 6.8 | `choose_folders(start, many, then: FolderAnswer)` (default: an error, no dialog); `Sdl3Display`: `SDL_ShowOpenFolderDialog` (portal or zenity on Linux), cancel gives none. `Ui::choose_folders` wakes the loop with the answer | – |
| `FolderPicker`, `PathEntry` (`widget/folder_picker.rs`) | – | `ask(ui, title, start, many)`, `take(texts) -> Option<Result<Vec<PathBuf>, PathEntry>>`: the folders, or the overlay to type a path in (physical keyboard, "~" for home, Accept only for a folder that is there). `FirstStart` and `SettingsScreen` take it in `next()` | No dialog on KMSDRM, offscreen or without portal and zenity |
| `FirstStart` | `ux.md` 2.10 | On a desktop, while never seen or without game folder: the folder step (`FolderStep`: game folders, ROM folder, Continue; Back continues) before the cards | – |
| `SettingsScreen` | `ux.md` 2.9 | Library: "Game folders" with a row per folder (path, "Remove"), "Add folder", on a desktop "Look for games on all USB sticks" and a row per offered stick. Emulation: "Folder with Kickstart ROMs" (path or "None"; choosing opens the picker) | T54 had left the folders out |
| `Navigator::add_offer`, `Toast::new(…, action)`, `NoticeView::new(notices, frames, sources)` | K.32 | A toast with an action shows its words in `accent` below the text, stays 10 s, and a click on it does the action (`ToastAction`) | Toasts had no actions |

### K.57 fix-toasts: toasts beside the hints, cards as high as their text

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Toast`, `Navigator` toasts (T26) | K.32, K.56 | One toast at a time, 56 high, in the row of the hint bar (centred on its line), from the right edge leftwards and never past the hints (`HintBar::right(scene)`, 48 apart): `Toast::fit(stage, width)` cuts the text (an offer shows its action alone when fewer than 240 units are left); the toast follows the hints as they change. A new toast takes the place of the last. `Navigator::toast_area()` (for clicks and tests); `Toast::WIDTH` and the stack are gone | Toasts at the top right covered controls and text (first start, folder step) |
| Page fades | K.38 | `LibraryScreen::FADE` (930, 985), also for search and details: solid `bg` from just above the row of hints and toasts; search scrolls a row to end above 985 | Nothing of a page shows under a toast |
| `FirstStart` cards | `ux.md` 2.10 | A card is as high as its text (136 with one line, 168 with two); the cards stack 16 apart, their controls centred, the foot button 31 below the last card, at least at the design's 761. The same in the folder step | The online card's second line touched its bottom edge |

### K.58 merge-firststart: the desktop first start on one page, ROMs found in the game folders

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Roms` (T23) | 4.10 | A ROM folder is looked for when the game folders change and at the start, while `emulation.rom_folder` is none: `RomWalk`, a job on `Lane::Cpu` (subject `Source(Device)`, not visible), breadth first from the game folders, at most 4 levels, 2000 folders, 1.5 s; hidden folders and links to folders are left out, archives are not opened. The first folder with a `RomRole::Kickstart` becomes `rom_folder` if it is still none when the walk ends (the change starts the usual search). `scanning()` is also true while the walk runs. `RomSearch::identify(table, source, files, from_thea1200, ctx)` is the one reading of a folder's ROM files (with `rom.key`), for both | User: "the ROMs are typically in the same folder as the games" |
| `LibrarySync` | K.27 | `ScanUpdate::Roms` of the device's scan (it was dropped): the folder of the first Kickstart becomes `rom_folder` while there is none | The game scan finds ROMs the quick walk missed |
| `FirstStart` | K.56, K.57 | `FolderStep` is gone. A desktop shows one page: Game folders (names, a status line "176 games in 2 folders and 1 stick so far · scanning" over the scan bar, [Choose folder …]), Kickstart ROMs (looking, found with [Change …], none with [Choose folder …] [Get ROMs]), Online games, Start browsing. A kiosk keeps ROMs, drives, online. `Card` has a status line; `Item` is ordered as the desktop page | User: "the next screen is then pointless" |
| `ARL_SCRIPT` | K.46 | Also `text <words>`: typed as a keyboard's text input | Screenshots of the path entry |
| Tests | – | `Bench::kiosk(name)` (`arl-ui` has `arl-platform` as dev-dependency for `FakePlatform`) | – |

### K.59 wikipedia-snapshot: English Wikipedia leads shipped and refreshed in bulk

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Wikipedia` | K.41 | `Wikipedia::open(wikidata, language, snapshot, saved)` (the newer file, as `AmigaVision`) replaces `new`; `FILE` "wikipedia-amiga.json.gz" (one `{"article","title","text"}` per line, gzip), `described() -> usize`. `refresh`: the English articles of Wikidata in batches of 20 (action API, `prop=extracts&exintro&explaintext&redirects`, `maxlag=5`: waits `Retry-After` and asks again, at most 5 times; follows `continue`); an article reached through a redirect, or with a lead under 100 bytes, gets an empty text; long leads keep the whole paragraphs within 1,200 bytes (`Wikipedia::description`, also for online leads). `record`: the lead in the user's language online; else, and when that request is `Offline`, the English lead of the bulk data without a request; online only for an English article the bulk data lacks | Decision "Game descriptions ship with the app" |
| `Wikidata` | K.41 | `articles(language) -> Vec<String>` | Wikipedia's bulk refresh |
| `Providers::bulk` | K.47 | Four: AmigaVision, Wikidata, Wikipedia (after Wikidata), libretro; `refetch(All)` asks Wikipedia about 90 times more. `RefetchEstimate` still counts 5 bulk requests | – |
| Provider utilities (`provider/wikidata.rs`) | – | `newer(snapshot, saved, read)` and `save(path, bytes)`, used by `AmigaVision`, `Wikidata` and `Wikipedia` | The three had the same code |
| Details page (`ux.md` 2.5) | – | Under a description with a licence a META line "From <credit name>, <licence>" (`Word::DescriptionFrom`); the description gets one line less. The reader of the description ends with that line and the text's address | CC BY-SA 4.0 attribution |

### K.60 fix-rom-folder: Kickstarts by their header, the ROM folder's subfolders, Amiga Forever's OS disks

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `KickstartVersion` | B | Also `V1_0`, `V1_1`, `V1_4` (36, the A3000's pre-release of 2.0) and `V3X` (Cloanto's 3.X, 45); `KickstartVersion::of((version, revision)) -> Option<KickstartVersion>` from a ROM header's exec version (none for pre-releases such as the Walker's 43.1). Not offered as a game's Kickstart in the emulator settings | Amiga Forever ships these |
| `RomImage`, `RomTable::identify`, `RomError` (T05) | K (T05) | `RomImage::kickstart: Option<(u16, u16)>`: version and revision from the header of a 256 or 512 KiB Kickstart (start `1111/1114 4EF9`, checksum, exec.library's resident tag, not "AROS" at 24; 1.0 and 1.1 by exec's version at 16). `identify(&RomImage) -> Result<RomIdentity, RomError>` (was `Option<&RomIdentity>`): the table's entry, else one from the header with no model; `RomError::NotKickstart`, `PreRelease(version, revision)`. Callers log the error and skip the file | Kickstarts missing from the table (1.1, A3000, A4000T, 3.X) were not found |
| `Roms` (T23) | K.58 | The ROM folder of the settings is searched like the walk from it: the folder, else the first folder below it with a Kickstart (`RomWalk::first`). The setting keeps the folder the user chose | Choosing Amiga Forever's folder instead of its `rom/` found nothing |
| `Texts::kickstarts(&[Rc<KickstartRom>])`, `Texts::and_list` | – | "Kickstart 1.3 (A500) and 3.1 (A1200)": each version once with its ROMs' models; without models when long, cut with "…" when still long; extended ROMs left out. The ROM card ("… found in ~/Amiga Forever/rom") and Settings (one line per place, "Kickstart 1.1, 1.3, 3.0 and 3.1 · ~/Amiga Forever/rom") use it; an extended ROM alone is no Kickstart found | One line per ROM made Settings long |
| `RomBuilder` (testkit) | – | `exec()` puts exec.library's resident tag in; `aros()` marks the image as AROS's ROM | Tests of identification by header |
| `SystemDiskRecogniser` (`arl-formats`) | 4.3 | First in `Recognisers::all()`: claims the disk images and hard files named like system disks (`amiga-os-…`, `af-boot…`, `aros-…`, `workbench…` with `.adf`, `.adz`, `.dms`, `.ipf`, `.hdf`, `.hda`) and gives no game; `is_system(name)`. The scan's walk (`Scanner::children`) passes such files by, so a library that listed them sees them gone. Volume names are not read: the root block is outside the 8 KiB head | Decision "System disks are not in the library" |

### K.61 fix-genres: genres down to sub-genres, Genre not known apart from Other

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `GenreMapper::map` | K (T13) | `map(&[String]) -> Mapping` (was `(Option<GenreId>, Vec<GenreId>)`): `Mapping { primary, secondary, naming: Naming }`, `Naming` `Weak` (nothing, `other`, "Action" or "Simulation" alone) < `Main` (main genre, default sub-genre) < `Sub`. `narrow(Mapping, &[String]) -> Mapping`: a sub-genre of the same main genre, or any genre for a weak mapping. `HINT` "about:" and `hint(text)`: a label that only narrows or fills in (Aminet descriptions, titles). `GenreTree::ACTION` "arcade/action", a new node "Other action games" in `genres.json` | User: "95% are in Genre Other … we need subgenres, too" |
| `Merger::merge` | K (T13) | The genre comes from the first provider that names one of its own, not the first that names any but `other`; the labels after it and the merged title (as a hint) narrow it. Weak mappings give no secondary genres | "Action" and "Simulation" alone hid the specific genres of Wikidata |
| `GenreClassifier`, `GenreFacet` | 4.7 | `GenreClassifier::UNKNOWN` "unknown": games without a genre are listed there, after Other (`Word::GenreNotKnown`) | No genre information is not "Other" |
| `Metadata` (arl-core) | K.47 | `read_catalog` maps the genre labels of the stored online entries on the database lane; games not enriched yet get that genre, stored with their rows. `Shared::genres: Arc<GenreMapper>` | Enriching thousands of online games takes hours; until then they were all in Other |
| `Aminet` (T46) | – | game/think "Thinking game", game/board "Tabletop game"; the description as hint label; `Package::kind`: game/gag and descriptions of movies, slide shows, music, pictures, tools are demos or applications | Non-games in the game genres |
| `ArchiveOrg` (T47) | – | The TOSEC flag `[SEUCK]` as genre label | The only genre information of the list |
| `AmigaVision` | – | Subcategory "Editor" makes a title an application | Level editors listed as games |
| `Matcher`, `ReferenceIndex` | K (T13) | Titles whose numbers differ do not join (a machine's number such as CD32 does not count); of several games with the title the one with the year, then the publisher, then without a note in brackets; another subtitle of the same main title; the title after a person's name ("Sid Meier's Civilization") | Well-known games were unsure matches |
| `Wikidata` | K.41 | Of several items of a game, the one with its title | Utopia got the item of its add-on |

### K.62 fix-browse-freeze: no long work on the main thread when the library opens or grows

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Browser` (T22) | D | `active_filters() -> &Value<u32>` (the filters' `active_count` once made, 0 before) and `made_filters() -> Option<&Rc<Filters>>`. `Filtering` (View button, empty state) uses them, so the library screen no longer makes the filters; the View panel does | Making them counts every game: 9 ms of the 10 ms of "Start browsing" with 9,400 games |
| `Jobs` (T20) | F | `later(work)`: runs `work` on the main thread in a later `pump()`, as a message of its own after those waiting, so the pump's budget and the frames come between the parts of long work | Long work on the main thread in parts |
| `Online` (T47) | K.34 | A fetched list goes into the library 50 entries per message (`jobs.later`); the database gets it, the list state and the vanished entries after the last part. `update` fetches nothing while a list is being added | Aminet's 5,116 entries took 156 ms in one message with the grid open (release build, desktop CPU) |
| `Metadata` (T43) | K.47 | The games in the library when it loads are followed 100 per message (`jobs.later`); the queue keeps each game's mode in a map, so adding a game no longer searches the queue; the catalog of an online source is indexed and its genres mapped on the database lane, and games without a genre get their entry's 100 per message (`set_genres_part`) | 6,854 games took 109 ms in one message at the start, and queueing is quadratic in the games |
| `LibraryView::refresh(game, change)` (T22) | D | A change of cover, metadata state or match state no longer notifies the view's entries (no order or filter follows them); the tiles hear their game themselves | The metadata service sets two of them for each game it queues; each notification searches the view's three lists (O(n) per change) |
| `Context::load_games` (T29) | K.27 | Batches of 200 games (was 1,000) | A batch is one message: 1,000 online games took 12 to 32 ms, 200 take about 3 ms |

### K.63 fix-setup-scan: only the places the user selected, no warning before online

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Sources` (desktop) | K.56 | A volume that is not removable (`VolumeInfo::removable`: Linux's USB or MMC bus or the kernel's flag) is passed by on a desktop: a fixed drive or host mount under /media, /run/media or /mnt is never a stick. A stick is used only when `library.chosen_sticks` holds it or `all_sticks` is on (which also puts it there); a marker no longer counts and is not even read (`MountedSticks::set_markers(kiosk)`, which replaces `set_marking`; `StickIdentity::mark` is gone: a desktop writes no marker). `drop_stick(&StickId)` takes a stick off the chosen ones: it leaves the library and is offered again | User: "Do *not* use any folders other than those that I explicitly selected." The Linux mount table gave every partition under /media, /run/media and /mnt, and older builds marked each |
| `ChosenStick { id, name }` (`library.chosen_sticks`) | K.56 | One line per stick, "id name", so Settings lists a chosen stick also while it is out | Everything in use is listed and removable |
| `Roms` (desktop) | K.58 | `Places::Device { own, chosen }`: `own` (`<data>/roms` and the platform's ROM folders, Amiberry's) only on a kiosk. The quick walk runs only when the game folders change, not at the start, so a ROM folder the user removed stays removed | Only selected places |
| `SettingsScreen` | K.56 | Library › Game folders lists the chosen sticks ("USB · GAMES-1", Remove) besides the folders; Emulation has "Stop using the ROM folder" while one is set | – |
| `FirstStart` | K.58 | The line beside Start browsing shows only while no Kickstart is found. `FirstStart::show_online(app)` turns online games on at once (no dialog; sets `online.confirmed`, which still gates fetching the lists) and returns nothing; the dialog's words are gone | User: "don't warn before 'online'" |

### K.64 write-audit: ARL writes only into the chosen places; a deleted game leaves nothing of ARL's

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `ScannedGame` | B | `written: Vec<RelPath>`: the pictures and texts the scan copied out of the game's archive beside it (`media/<archive name>/…`) | What ARL wrote must go with the game, and only that |
| Pegasus key `x-arl-written` | I | The files ARL wrote for the game, relative to the folder: pictures it fetched or copied, files copied out of the archive, a download's other files (cover, other files of its archive). `Group::written`, `Group::add_written`; `PegasusFile::remove_game(at)`, `PegasusFile::is_bare()` (no games, nothing but what `new()` writes) | A user's file in `media/<name>/` looks the same as ARL's |
| `LibrarySync` (`ScanUpdate::Gone`) | 4.9 | Files that are gone leave their blocks (`Block::remove`, on the source's disk lane); a block without files goes with its `x-arl-written` files and the folders below the game's folder they leave empty; a Pegasus file left bare goes too. Games without copies leave the database | "If I delete a game, I want all traces gone" (user) |
| `Downloads::delete_files` | 4.8 | Deletes the copy's files, its block with its `x-arl-written` files and the download's folders left empty, no longer the whole folder; files the user put there stay | Never delete what ARL did not write |
| `HostConfig::environment` | K (T19) | `XDG_DATA_HOME` = `<data>/amiberry/settings` as `XDG_CONFIG_HOME` (Linux) | Amiberry made `~/.local/share/amiberry/{InputRecordings,Ripper,Videos}` at each start |
| `MediaPlace::existing` | – | Returns whether the picture was copied from the previous place | A copied picture is ARL's |

### K.65 fix-portable-settings: settings saved at once, also while a scan runs

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Lane` (T20) | F | New `Lane::Files`, one thread: `settings.json` and `session.json` (`DeviceFile`) are written there at the end of the turn of a change. They were written on `Disk(SourceId::Device)`, behind the scan of the game folders that holds it for minutes, so a folder chosen on the first start reached the file only when the scan ended or a clean quit cancelled it; Ctrl+C, a kill or a quit that waited more than 5 s lost it, in every mode (portable or not, all platforms) | User: "arl portable does not remember the folder chosen" |
| `DeviceFile`, `Settings::open(…, notices)`, `Session::open(…, notices)` | F | A failed write is logged as an error and told: `NoticeKind::NotSaved { path }`, a toast "…/settings.json could not be saved. Is its folder writable?" (`Word::NotSaved`) | Failures were only a warning in the log |

### K.66 R01: stick catalog 2.0 and the state file

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `StickCatalog` | K.35 | `arl_store::catalog`, 2.0 of `stick-catalog.md`: `StickCatalog { created, games, trees: Vec<CatalogTree>, categories, tiles: Pictures, covers: Pictures }`, `new(created)` (packs of `TILE` 144×180 and `COVER` 224×280), `add_tree(name, tab, CategoryNode) -> u16` (breadth first: siblings together, parents first), `category_games()` (each category's games and those below), `write(folder)` (header removed first, written last; asserts `MAX_GAMES` 16,000), `read(folder)`. `CatalogGame` without `sort_title`, `path`, `arguments`, `cover` name and `format`; with `publisher`, `reason`, `launches: Vec<CatalogLaunch>`, `description`, `credit`, `tile`/`cover` slots, `ambient` (RGB565), `recent`, `media: Option<CatalogMedia>`, `chipset`/`model` as `Option` (255 on the stick when not known), `section`. `CatalogLaunch { made_from: MadeFrom, disks, returns: Returns, drawer, slave, options, quit_key, disk_key, kickstart, kickstart_size, memory }`; `CatalogTree { name, tab, kind: TreeKind }` (`Categories`, `Games(list)`, `RecentlyPlayed`, `Favourites`, `BrowseBy`); `CatalogCategory { parent, tree: u16, name, games, tile, all_tile }`; `CategoryNode::add(path, game)` replaces `category` and `add_to_category` | Catalog 2.0; a nested builder keeps the stored order without renumbering |
| `PicturePack` | – | `open(folder, name, (width, height), wanted: &HashSet<u64>)` (removes the catalog header; frees slots whose key is not wanted and saves the index at once), `place(key, draw) -> Option<slot>` (draws only a picture not in the pack; reuses free slots, lowest first), `finish() -> Pictures` (cuts free slots off the end). Keys in `tiles.idx`/`covers.idx` | "Slots kept between preparations" (R01 row) |
| Spec additions | `stick-catalog.md` | Tree kind 4 Browse by (the tab's word is catalog data); launch record byte 3 "returns" (0 not tested, 1 returns, 2 does not return) and bytes 32–35 memory; an empty range is first 0, count 0; `texts.dat` has line feeds between paragraphs and a 0 after each description; `*.idx` | User: tab words are catalog data; games that do not return stay startable |
| `StickState` (`arl_store::stick_state`) | – | `read(folder) -> StickState` (`state.dat`, else `state.new`, else empty), `encode()` (as the front end writes it; tests and the C fixture). `StickState { catalog: Option<Timestamp>, last_start, session: Session, games: Vec<StateGame> }` | The format of R07's import |
| `StickPrep` | K.35 | Writes catalog 2.0: tabs Recent, Favourites, Genres, Folders, All, Browse by; Years and Publishers; "Can't start on THEA1200". No launch records, pictures or descriptions until R05: every game has a reason. `CoverEncoder` and `set_cover_encoder` are gone, and so is the ILBM encoder line in `arl-app` (`arl_media::Ilbm` stays for R05 to remove). Tree names in English until R05 takes the UI's words | ILBM covers have no place in 2.0 |

### K.67 navigation: tree tabs, location line, Browse by in View, Back buttons

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `TopBar` (T26) | K.32 | Tabs `TopItem::Tab(TreeId)` of `TopBar::TABS` (Recent, Favourites, Genres, Folders, All) and the last tab `TopItem::BrowseBy` ("Browse by" with `chevron-down`); the current tree's tab amber with a bar. `set_path`/`path` are gone; `set_tree(stage, tree)`, `current_tab() -> TopItem` (Browse by while the tree has no tab on screen), `tabs() -> Vec<TreeId>` (the tabs shown), `lay_out(stage)`, `activity() -> &str`. `set_activity_lead(width)` became `set_activity_ring(stage, size) -> NodeId`: a slot the ring is drawn in at (0, 0). The tabs are laid out as if the ring (a 64 disc) and the count disc were shown; those that do not fit are hidden, the last first. The activity shows its words only where they fit between tabs and switch, else the ring alone | `ux.md` 2.1, 2.2; decisions "Library navigation" |
| `LocationLine` (new, `widget/location.rs`) | – | `new(scene, parent)`, `set_path(stage, &[String])` (the tree's name first), `path()`, `set_count(stage, text)`, `set_width(stage)`, `focused() -> Option<Spot>`, `set_focus`, `spot_above(scene, left, right)` (the first spot over a tile), `focus(direction)`, `act(action, stage) -> Handled`, `update`. `Spot { Back, Level(depth) }`. Middle parts become one "…" (which opens the last level it hides), those nearest the tree first; then the last part is cut | `ux.md` 2.2 |
| `BackButton` (new, `widget/back.rs`) | – | `new(scene, parent, (x, y))`, `PLACE` (96, 64), `TITLE_X` 164, `beside_title(title_y, style)`, `set_shown`, `set_focus`, `contains`, `press`, and for full screens `act(action, stage, at_top) -> BackUse { Back, Used, Pass }` (Up at the top takes the focus, A and a click are Back, Down gives the focus back) | Decision "A visible Back button" |
| `Panel` (T26) | K.32 | `add_back(stage)`: the Back button left of the title, which moves 68 right; Up from the first row focuses it; A or a click on it pops a sub-list (the button keeps the focus) or closes; `back_focused()`. `Sheet::new` adds it to every side panel, `Sheet::hints` says Back or Close for A on it; Settings adds it to its sections (A or a click: `Pop`) | `ux.md` 2.13 |
| `Browser` (T22) | D | `back_to(depth) -> bool`: up to the node at `depth` of `path()` at once, for a part of the path | One view instead of one per level |
| `Grid::new` (T25) | K.29 | Takes `first_row: f32` after `width`: the Library's 294 (`theme::FIRST_ROW_Y`), Search's 250 (`SearchScreen::FIRST_ROW_Y`); the clip lies 24 above it (270 in the Library). `theme::PEEK` 0.6 | Location line |
| `Marquee` (T25) | K.29 | At y 178–272. `set_count` is gone: the location line shows the count, as the visible games below the node (`Category::count`); the view's `game_count` said "0 games" at the top of Genres | – |
| `Button::set_ink(stage, colour)` | – | The label's colour while not focused, animated so that it wins over a focus fade still running | Tabs |
| `ViewPanel` (T50) | K.44 | `BrowsePanel` is gone. View's top level: Arrange (Browse by with the current tree, Sort by, Jump to), Show (switch, Sources), Filter. `ViewPanel::browse_by(ui, jump, tabs)`: the list of the trees without `tabs` as the panel's only level, titled "Browse by"; focus on the current tree, else the first | `ux.md` 2.3 |
| `LibraryScreen` (T30) | K.38, K.44 | Parts Grid, TopBar, Location, Empty. HOME, and B at a tree's top level, focus the current tree's tab; HOME there goes back down. Left at the first column nudges. Up from the first row: the Back button or path part over the tile, else the nearest top-bar item. A tab shows its tree's top level, also the current tree's; another tree, from the top bar or the View panel, moves the focus to its first tile; an empty state without buttons leaves the focus on the tab. The Back button and the path climb (`back`, `back_to`); the focus stays on the Back button while it is there. Hints: B "Back" inside a category | `ux.md` 2.1, 5 |
| `HintBar`, `Navigator` (T26) | K.32, K.57 | `HintBar::action_at(scene, point)` and `point(scene, point)` (the hint under the pointer in `text`); the navigator acts on a click on a hint as on that hint's action | `ux.md` 5 |
| `MouseButton::Back` (`arl-ui`, `arl-display-sdl3`) | – | SDL's X1 button; the input mapper makes it `Action::Back` | `ux.md` 5 |
| Back buttons on screens | – | Details (`Focus::Back`; its compact header starts at x 164), Search (`Part::Back`), Reader, Image viewer, Help, Controls sheet and Log (their titles at x 164), Controllers test and Remap (for the pointer only: they read every pad button). None on the first start and the launch screen | `ux.md` 2.13 |
| Words | – | `Recent`, `Arrange` added; `UpOneLevel`, `OneGameIn`, `GamesIn`, `Sort` removed | – |
| Not built | – | The amber bar does not slide to the new tab (animation 9), the new path part does not slide in, and the Back button does not fade with entering and leaving (7, 8) | – |

### K.68 R02: stick pictures in RGB565 and category tiles

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `StickPicture` (`arl-media`, `rgb565.rs`) | – | `Tile` (144×180) and `Cover` (224×280): `size()`, `of_image(Image) -> Thumb` (the grid thumbnail recipe at 160×200 or 240×300, scaled, corners of radius 4 transparent; ambient from the thumbnail), `generated(screenshot, &CoverFacts, &FontSet) -> Thumb` (the Library's generated cover) | `stick-catalog.md` 7; one recipe for the Library and the stick |
| `Bitmap::rgb565()`, `Colour::rgb565()` | – | Big-endian RGB565 over `bg`, ordered 4×4 dither (unbiased: `value × levels / 255 + (2b + 1) / 32`, rounded down); fully transparent pixels are `bg` undithered, 0x1083. `Colour::rgb565` rounds (the ambient colour) | The corners must match the front end's solid `bg` |
| `CategoryTile { name, count, top: CategoryTop }` | – | `CategoryTop::Covers(&[&Bitmap])` (2×2 mosaic, each cover's middle, dividers of 2 px) or `Dots(&Bitmap)` (the `all` icon at 64 px, tinted `text-dim` at 55 %); name Inter SemiBold 16 (two lines, then "…"), count Inter Regular 16 in `text-dim`, centred together in the lower part; `draw(&FontSet) -> Bitmap` at 144×180, corners transparent. The words come from the caller | `CategoryFace` of `arl-ui` at 2/3 |
| `thumb.rs` | – | `BG`, `SURFACE`, `TEXT`, `TEXT_DIM` are `pub(crate)` there | One place for the colours arl-media draws with |

### K.69 R03: fonts, icons and shapes of the front end as `ARLF`

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Arlf`, `Glyph` (`arl-media`, `arlf.rs`) | – | `Arlf { line, ascent, glyphs: Vec<Glyph> }` (256), `Glyph { width, height, left: i8, top: i8, advance, coverage }`; `Arlf::ui(&FontSet, icons_folder) -> Vec<(file name, Arlf)>` (the eight files of `ARL/ui/`), `font(&FontSet, TextStyle)`, `icons(&IconAtlas)` (numbers in `ICONS`), `shapes()`, `encode()`, `read(bytes)` (reference reader) | `stick-catalog.md` 7 |
| `IconAtlas`, `AtlasError` (`icon_atlas.rs`) | K.55 | `load(folder, pixels)` reads `index.json` and `icons-<pixels>.png` (`assets/ui/icons`, installed as `data/ui/icons`); `icon(name) -> Option<Bitmap>`. `arl-media` depends on `serde_json` | The front end's icons come from the same atlases as the Rust UI's |
| `FontSet` (T07) | K.6 | `font`, `glyph` are `pub(crate)`; `baseline(face, size, line)` is the layout's rule, now shared with `ARLF` | The ascent of a font file matches the Rust UI's text |
| `Bitmap::cropped(left, top, width, height)` | – | A part of a bitmap | Atlas cells and quarter circles |
| `play-off` | README 2 | `docs/design/icons/ui/play-off.svg` (triangle outlined and struck through); the atlases have 99 icons; `Icon::PlayOff` in `arl-ui` | The front end's badge for games that can't start |

### K.70 R04: WHDLoad and the user's Kickstarts for the stick, slave headers

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Slave` (T12) | K.21 | Adds `base_memory` (`ws_BaseMemSize`), `expansion_memory: i32` (`ws_ExpMem`, negative = optional), `quit_key: Option<u8>` (`ws_keyexit`), `memory()` (base and required expansion), `quit_key_name()` ("F10", "Del", "Num *", else "$4B"). `kickstart: Option<(String, u32)>` is replaced by `kickstarts: Vec<KickstartImage>` (`KickstartImage { name, size, crc16 }`, `revision()`), which also reads the table of `ws_kickcrc` = `$FFFF` | Launch records need the quit key, the Kickstart and the memory |
| `SlaveBuilder` (testkit) | – | `quit_key(code)`, `memory(base, expansion)`, `kickstarts(size, &[(name, crc)])` (a table) | Tests with built slaves |
| `RomImage` (T05) | K.60 | Adds `crc16`: WHDLoad's CRC16 of the decoded image, CRC-16/ARC (checked against the user's 1.3 and 3.1 ROMs: $F9E3, $9FF5, the values slaves name) | How WHDLoad and the kit tell Kickstart images |
| `WhdloadKit` (`arl-core`) | – | `new(whdboot, roms: &[PathBuf], stick)` (`whdboot` = `<data>/amiberry/whdboot`, Amiberry's fetch: `WHDLoad`, `save-data/Kickstarts/*.RTB`); `version() -> Option<(u16, u16)>` (`$VER`); `kickstart(&Slave) -> Result<Option<KickstartFile>, KickstartMissing>` (`NotFound`, `Shadowed`, `NoRelocation`); `write(&[KickstartFile]) -> Result<(), KitError>` (`WhdloadMissing`, `Store`): `ARL/WHDLoad` and `ARL/devs/Kickstarts/` (ROM, `.RTB`, `rom.key`), unchanged files not written again, others removed, `ARL/devs` gone when empty. `KickstartFile { name, size }` gives the launch record's Kickstart and size. Encoded ROMs whose `rom.key` differs from the first one, or from one in `THEA1200/Kickstarts/`, are left out | `thea1200-frontend.md` 3.3, 4; never bundled |

### K.71 fix-download-ui: a missing file is named

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `LaunchCheck` (T24) | F | New `FileMissing(PathBuf)`: a file of the chosen copy is not where the library has it, with its path; `FilesUnreachable` stays for a copy that is online or on a drive that is not connected | The launch dialog names the missing file instead of asking to connect a stick that is there |

### K.72 fix-leftovers: cut answers, failed lists, Pegasus writes, toasts

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `UreqHttp` (T04) | K.5 | `new(clock: Arc<dyn Clock>)`; `Default` uses `SystemClock`. `get` and `download` ask again for a body that breaks off or ends before its `Content-Length`: the rest (`Range`, `If-Range`) when the answer had `Accept-Ranges: bytes` and an `ETag` or `Last-Modified`, else all of it; a second later, the wait doubling after each try without new bytes; the third such try in a row ends with `Incomplete` | aminet.net closed the connection of its 7.3 MB `INDEX` after 1 to 5 MB, for curl as well (Dec 2026) |
| `HttpError` (T04) | K.5 | New `Incomplete` (ureq's "Peer disconnected" was `Io`); not `SourceError::is_unreachable`, so the source stays online | A cut list must not empty the library nor mark the source offline |
| `NoticeKind`, `NoticeAction` (`arl-core`) | – | `ListFailed { name }` with `UpdateList(Rc<Source>)`: a list job that failed while the source answered; the toast "Aminet list could not be loaded" offers "Try again" (`Online::update`) | Before, only the sources panel said "error" |
| `NoticeView::new` (`arl-ui`) | – | Takes `Option<Rc<App>>` instead of `Option<Rc<Sources>>` | The offer needs `Online` |
| `PegasusFiles` (`arl-store`, `pegasus.rs`) | – | `update(path, change) -> Result<T, StoreError>`: reads the file (missing: `new()`), lets `change` change it, replaces it atomically when it changed, deletes it when the change left it bare; writers of one path take turns. `Context::pegasus` holds the one instance; `CopyBlock::update`, `Block::write`, `Block::remove`, `HashTask` and the download's write take it | The download's write moved to the CPU lane and could meet a writer on the drive's lane: one change was lost, and both wrote the same `.arl-tmp` |
| `Group::merge` (`arl-store`) | – | Takes the entries of another group but its title, in that group's layout; entries only this group has stay | A download's block goes into the file as it is, keeping a block's user data |
| `OnlineSource::download(file, into, progress, ctx)` (`arl-online`) | – | Writes one file of `files()`; default: `ctx.http().download` of its address. The download job calls it instead of `Http::download` | A client can fall back to other hosts |
| `Aminet` (T46) | – | INDEX, readmes, the size request and downloads go to aminet.net, then to the mirror `https://ftp.fau.de/aminet` (wiki.aminet.net/Mirrors; HTTPS only, so `http://au.aminet.net` is not asked) while a host cuts off or gives no answer (`Incomplete`, `Timeout`, `Busy`, `HostSuspended`, 5xx); a mirror that answered is asked first next time; the error is aminet.net's | aminet.net stops sending after about 4 to 5.5 MB per client (`online-sources.md` 3) |
| `Screen::game`, `Navigator::game` (`arl-ui`) | – | The game a screen is about (default none; the details page and the launch screen give theirs); the navigator gives the top screen's | "X is ready" shows only when neither that game's page nor its launch is on top |
### K.73 R05–R07: stick preparation for ARL on the THEA1200, its UI, the state import

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `StickPrep` (T60) | K.66 | `target() -> &Value<PrepTarget>` (`Arl`, the default; `TheaMenu`, the formats of the device's own menu as before, without a catalog). `plan(target, look: Rc<dyn StickLook>, then)`: for ARL the descriptions and their sources come from the database first, then the worker finds each game's WHDLoad install, its drawer and launch record, or a `StartObstacle`, and reads what the front end recorded (`DeviceState`). `start(plan)` makes the catalog in the user's words on the main thread (`ArlPart`), the worker writes the drawers, pictures, `ARL/` and the catalog, then takes the state; the library gets favourites and starts; `NoticeKind::StickPrepared { name, result }` ends a preparation that did not fail | `thea1200-frontend.md` 6, R05, R07 |
| `PrepPlan`, `PrepResult` | K.35 | Plan: `target`, `cannot_start: Vec<(Rc<Game>, StartObstacle)>`, `whdload` (ARL fetched WHDLoad), `front_end` (the program `arl` is there), `games()`; `needed` counts the pictures not yet in the packs. Result: `target`, `games`, `cannot_start` | Summary and result page (R06) |
| `StartObstacle` (new) | – | `FloppiesWithoutInstall`, `CopyProtected`, `CdWithoutInstall`, `HardFile`, `Lzx`, `FileNames`, `Kickstart(Option<KickstartVersion>)`, `KickstartFiles(…)`, `Unreadable`, `FailedOnDevice`; the UI words them. `PrepObstacle::TooMany`: a game past the 16,000 the catalog holds, by title, stays off the stick (the writer asserts the limit) | `thea1200-frontend.md` 3.5, `stick-catalog.md` 3 |
| `StickLook`, `StickPainter`, `GameArt`, `GamePictures` (new, `stick_prep/arl_target.rs`) | – | The UI gives the catalog's words (trees, tabs, categories by `CategoryName`, counts, reasons, credit, the label of a generated cover) and, with `painter(data)`, what draws the pictures (RGB565 game tile and cover with ambient colour, category and "All" tiles) and the files of `ARL/ui/` on the worker. `version()` is part of every picture's key. `arl-core` gets no dependency on `arl-media`; `arl-ui`'s `PrepareLook` (`screen/panels/prepare.rs`) implements both | Wording is the UI's; pixels are `arl-media`'s |
| `TreeId::TABS`, `TreeId::classifier(sources)` (`arl-model`) | K.67 | `TopBar::TABS` moved to `TreeId::TABS`; `TopBar::tab_word` is `pub(crate)`. The classifier factory left `CategoryTree::new`, so the stick's trees are the Library's | The catalog's tabs and words follow the Rust UI |
| `StickCatalog` (R01) | K.66 | `read` refuses a `catgames.dat` entry past `games.dat` as damage, as the C reader does; `stored(text)` gives a text as the catalog stores it. `PicturePack::keys(folder, name, size)` reads an index's keys | Same result from both readers; the plan's space and the state's title check |
| `StickState` (R01) | K.66 | `remove(folder)` deletes `state.dat` and `state.new` | The import counts once |
| `MenuPanel` (T50) | K.44 | After the stick: "Prepare it for" ARL on the THEA1200 or the THEA1200's own menu; the ARL summary (games, how many can't start, space, missing WHDLoad or program) with "Can't start on THEA1200 (n)" and the reasons. `NoticeView` shows the result as a dialog with the steps that come once | R06 |
| `Dialog` | – | `words()` for tests | – |
| `arl_media::Ilbm` | K.66 | Removed with `ilbm.rs` | Catalog 2.0 has RGB565 pictures |

### K.74 cli-prepare: progress, stick and scan state; `arl prepare-stick`

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Progress` (T20) | F | Moved to `jobs/progress.rs`; adds `stage: Stage`, the step a job is in. `TaskContext::set_stage(stage)` sends it with the progress (rate-limited like progress; a stage of another kind goes at once) | `ux.md` 2.15: the step in words |
| `Stage` (new) | – | `Working` (default), `Listing { files }`, `Reading { done, total }` (scan); `ReadingStick`, `Checking { done, total }` (the look at a stick, i.e. `StickPrep::plan`); `GettingWhdload`, `Copying`, `Converting`, `Drawing { done, total }`, `WritingLists`, `CopyingArl`, `AddingToWorkbench`, `Finishing` (preparation). In a step that works on one thing at a time `done` is the number of the thing in work ("Copying 37 of 212 games"). `GettingWhdload`, `AddingToWorkbench` and `Finishing` are not sent yet | The UI words them (2.15) |
| `Estimate` (new), `Job::elapsed()`, `Job::left()` | – | Each job keeps an `Estimate`: started at the job's start, fed by each progress, stopped at its end. `left()` is unknown until 10 s and 3 % of the total, mixes the speed since the start with the speed of the last minute (exponential, 60 s), changes its value at most every 5 s and raises it only after the estimate was higher for 15 s; zero once ended. `elapsed()` stops at the end | 2.15 "Time left", section 6 |
| Scanner (T28) | K.37 | `Listing { files }` while it walks (no total), `Reading { done, total }` per part of pass 2; progress and the step count the new and changed files read (an install or archive is one, a folder read again for a vanished disk is one) | 2.15 "Reading 1,197 of 1,930 game files" |
| `StickPrep` (T60) | K.73 | `job() -> &Value<Option<Rc<Job>>>`: the job of the last `plan` (the look: `ReadingStick`, then `Checking` with progress per game) or `start` (the preparation: `Copying`/`Converting` per game that gets files, `Drawing` per cover drawn, `CopyingArl`, `WritingLists`). Pictures already on the stick leave the total, so the percentage reaches 100 % on a second preparation. Progress stays in bytes, pictures counted as their RGB565 bytes; steps are not weighted by expected time yet | 2.15 |
| `PreparedFor`, `StickContent` (new, `stick_prep/prepared.rs`) | – | `PreparedFor`: `Nothing`, `Arl`, `Carousel`, `Both`, `NotFinished`. `StickContent { prepared, at, games, started }`: `read(root)` from the stick (the header of `ARL/catalog/catalog.hdr` for ARL, with when and how many; for the Carousel `THEA1200/version.txt` and at least one `.lha`/`.adf`/`.m3u`/`.hdf`/`.vhd`/`.iso`/`.cue` below `Games/`, `Programs/`, `Demos/`, not counting playlist disks, cue tracks or drawers with a slave; `ARL/catalog/` without its header is `NotFinished`; `started`: `ARL/state/log.txt`, ARL has run on the device). `noted(data, stick id)`: ARL's note `<data>/prepare/<stick id>.json`, written by the preparation as `NotFinished` at its start and as read from the stick at its end. `read_noted(root, data, id)`: the stick, unless the note says not finished. "Being prepared" is `StickPrep::job()`; "Left untouched so far" is no note for a stick that may not be read | 2.14 |
| `ScanState` (new, `arl-model`), `Source::last_scan` | – | `ScanState`: `Never`, `Waiting`, `Scanning { done, total }`, `Scanned { at, games }`, `NotFinished { games }`. `Source` gets `last_scan / set_last_scan: Option<Timestamp>` (from the source's stored row, set when a scan ends well). `Sources::scan_state(&Source)` (waiting: its scan job is queued; not finished: the source failed) and `Sources::folder_scan(&Path)` (the game folders' source with the games below that folder). A cancelled scan reads as the scan before it; "Not plugged in" for a chosen stick that is out is not modelled | 2.14 |
| `Texts` (T07, `arl-ui`) | K.6 | The words of `ux.md` 2.14–2.17 in one block of `Word`, and `impl Texts` in `texts/progress.rs`: `number(u64)`, `games(u32)`, `size(bytes)`, `stage(Stage) -> Option<String>`, `clock(Duration)`, `left(Option<Duration>)` (rounded as 2.15), `progress(&Job)` (the one-line form: percentage rounded down and below 100 until done, step, time so far, time left or the waiting state), `when(at, now)` (both local seconds: the caller adds the time zone's offset), `prepared(&StickContent, now, offset)`, `scan_state(&ScanState, now, offset)`, `prep_reason(PrepObstacle)` and `start_reason(StartObstacle)` (the reason rows of 2.16). `PrepareLook` is public (`arl_ui::PrepareLook`) for the terminal tool | The window and the terminal tool say the same |
| `StickCatalog::made(folder)` (`arl-store`, R01) | K.66 | When the catalog was written and its number of games, from the 64-byte header alone; none without a header of major version 2 | The stick's state without reading the catalog |
| `Sources` (T29) | K.63 | `plugged_in()`: the sticks in use and the offered ones, by mount point. `stick_for(mount)`: the stick whose root is `mount` (compared canonically): one in use or offered, else any mounted volume there (a card reader; the user named it), as a `Source` with the id a desktop derives (no marker read or written), not put among the sources; none when no volume has its root there | `ux.md` 2.16, 2.17 |
| `arl prepare-stick` (`arl-app`, T27) | K.24 | `Command::PrepareStick(Option<PathBuf>)`; `--stick <mount point>` is refused with any other command. `Cli::quiet(app)` answers prompts without printing notices. `prepare.rs`: `PrepareStick::new(app, &environment).run(stick, &mut Console) -> End`, `Console { input, out, err, asking, terminal }`, `End::code()` 0 (ready, or nothing chosen), 1 failed, 2 usage or no terminal to ask, 3 no stick or no volume root, 4 not enough space, 5 no games, 130 Ctrl+C. Without `--stick` it lists `plugged_in()` (read-only ones unnumbered; a stick in use is read, others show ARL's note or "Left untouched so far") and asks for a number; then it lists the game folders and sticks in use with their scan state, follows the scans that run at the start and the ROM search, the look (`StickPrep::plan` for `Both`) and the preparation, and prints the result page of 2.16 with the reasons grouped and the steps by `PrepResult::hook`. The titles behind the reasons go to `<data>/prepare/<label>-left-out.txt`. Progress: on a terminal one line per job rewritten with `\r`, at most 4 times a second, cut at the width (`TIOCGWINSZ`); else a line per step and every 10 s. Ctrl+C: SIGINT with `SA_RESETHAND` sets a static flag (a handler can reach nothing else), the job is cancelled. `libc` for unix (signal, width, the time zone's offset by `localtime_r`). Not built: exit 6 (an open ARL); the stick list does not follow sticks that come or go while it asks | 2.17 |
| `Texts` | – | Also `SizeFree` ("{} free"); `CarouselOnlyCount`, `ReasonFilesTooLarge` and `NoGameFolderYet` where the names were taken | – |

### K.75 one-stick: one stick for both, only games that can start (catalog 2.1)

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `PrepTarget` | K.73 | New `Both`, the default: the Carousel's layout and ARL's catalog on the same files. `Arl` puts only the games ARL can start on the stick, in the same places as `Both`; `TheaMenu` as before. `arl()` is true for `Both` and `Arl` | User, 2026-12-17: both by default, no second copy |
| `StickPrep::plan`, `start` | K.73 | Every target takes the Carousel's shape of a game (`.lha`, `.adf`, `.m3u` with its disks, `.iso`, a cue sheet, `.hdf`/`.vhd`); per game the copy is chosen that ARL can start, then one the Carousel loads, then one on the stick already, then the chosen one. For ARL a WHDLoad game starts from its `.lha` (launch method 2: archive, drawer and slave in it, unpacked size, saves `ARL/saves`), or from a WHDLoad drawer already on the stick (method 1). No drawer is unpacked onto the stick any more (`Drawer`, `Install::drawer`, `Entry::install` gone; FAT name checks of installs gone, as `RAM:` takes any name) | `stick-catalog.md` 1, 5; `thea1200-frontend.md` 4 |
| `PrepPlan` | K.73 | `cannot_start`: the games left out of ARL's catalog, with reasons; with `Both` they are on the stick for the Carousel, with `Arl` not. `old_drawers: Vec<OldDrawer>`: WHDLoad drawers below `Games/`, `Programs/`, `Demos/` that the catalog no longer uses (from preparations before 2.1, or the user's own), with their size; never deleted. `startable()`: the games of ARL's catalog. A game past the catalog's 16,000 counts among those ARL can start | Summary (`ux.md` 2.16) |
| `PrepResult` | K.73 | New `startable` (games in ARL's catalog); `cannot_start` counts the games left out of it, also those whose files could not be written | Result page |
| `OldDrawer` (new, `stick_prep/arl_target.rs`) | – | `path` from the stick root, `size` in bytes | Migration of sticks prepared before 2.1 |
| `StartObstacle` | K.73 | `Lzx` and `FileNames` gone: an LZX install is `PrepObstacle::UnsupportedWhdload` (the Carousel cannot load it either), names in an archive are no matter in `RAM:` | – |
| `StickLook` | K.73 | `cannot_start()` gone: the catalog has no "Can't start on THEA1200" tree and no reasons | `decisions.md`: only games that can start |
| `StickCatalog` (R01) | K.66, K.73 | Writes 2.1 and reads 2.0 and 2.1. `CatalogLaunch` gains `archive`, `unpacked`, `saves`; `place()` is the archive, else the drawer (the key of `failed.txt`). `retain_games(keep)` drops games and renumbers the trees' and categories' lists; ARL uses it for games whose files could not be written | `stick-catalog.md` 2.1 |
| `MenuPanel`, `PrepareLook` (`arl-ui`) | K.73 | Targets "ARL and the THEA1200 Carousel" (first), "ARL on the THEA1200", "THEA1200 Carousel". The summary of both names the games for the stick and how many ARL starts, "Carousel only (n)" with the reasons, "Not on the stick (n)", and the drawers ARL no longer uses with their size | Until the summary of `ux.md` 2.16 is built |

### K.76 one-stick: only the THEA1200's own Kickstarts

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `WhdloadKit` (R04) | K.70 | `new(whdboot, stick)`: no user ROMs, no `rom.key`, no `.RTB` of ARL's fetch. `kickstart(slave)` finds the image by name, size and CRC16 among the files of `THEA1200/Kickstarts/` that have their `.RTB` beside them. `KickstartMissing`: `NoKickstarts` (the folder has no Kickstart image) and `NotFound(image)`; `Shadowed`, `NoRelocation` gone. `has_kickstarts()`. `write()` copies WHDLoad and removes the `kick*` files and `rom.key` that earlier preparations put into `ARL/devs/Kickstarts/`, then the folders if empty; it no longer takes the records' Kickstarts. `KickstartFile` is `name` and `size` | `decisions.md`: Amiga Forever's ROMs are not allowed on the THEA1200 |
| `StartObstacle` | K.73 | `KickstartFiles(…)` replaced by `NoKickstarts`; `Kickstart(version)` now means the THEA1200's set lacks it | – |
| `PrepPlan` | K.75 | New `kickstarts`: the stick has the THEA1200's own Kickstarts; the summary says so when not | – |

### K.77 vhd-hook: the start hook written into the stick's Workbench from the PC

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `arl_formats::amiga_disk` (new) | – | `Sectors` (512-byte sectors: `sectors`, `read`, `write`), `DiskError` (`Io`, `NotVhd`, `NoRdb`, `NoBootPartition`, `DosType`, `Unsupported`, `Damaged`, `Unvalidated`, `Full`, `NotAFile`). `Vhd<F: Read + Write + Seek>`: `open` (fixed or dynamic; footer, footer copy and header checksums, block table, blocks inside the file and apart; differencing refused), `Sectors` (an unwritten sector reads as zeros; a write to a missing block adds it where the footer was and moves the footer behind it), `into_inner`. `Rdb::read(&mut dyn Sectors)` (RDSK in the first 16 sectors, PART chain, checksums), `Rdb::boot()` (bootable, mounted, highest boot priority); `Partition { name, first, blocks, block_size, reserved, prealloc, dos_type, bootable, mounted, boot_priority }`. `Volume::open(&mut dyn Sectors, &Partition)`: FFS `DOS\1`/`DOS\3` only, by the partition and the boot block, 512-byte blocks, validated bitmap; `name`, `root`, `list`, `find(path)`, `read_file`, `write_file(dir, name, bytes, protect, when)` (replace or create; dates of the file, of the directory when an entry is added, of the volume's last change), `check() -> Check { dirs, files, links, used, free, lost }` (damage is an error). `Entry { block, name, kind, size, protect }`, `EntryKind` | `TODO.md` 1, no typed step |
| `arl_testkit::HardDiskBuilder`, `RdbPart` (new) | – | A VHD (dynamic by default, blocks of 512 KB; `fixed()`, `vhd_block`, `cylinders` of 32 sectors, `blank()`) with an RDB (`part`, default `DH0` `DOS\3` bootable from cylinder 2) and the first partition formatted as FFS (`boot_type`, default `DOS\1` as on the device) with `dir` and `file`, written independently of the reader | Tests of both crates |
| `StartHook` (new, `stick_prep/start_hook.rs`) | – | `Written`, `Present`, `NoSystemDisk`, `Refused(reason)`; `in_place()`. `SystemDisk::on(root).add_hook()` (crate-private) changes `thea1200_system.vhd` in memory: full check, `S:Startup-Sequence` must run `S:User-Startup`, no `;ARL begin` yet, then `S:User-Startup.pre-arl` and `S:User-Startup` as `amiga/scripts/install` makes them, full check and read-back, a second open of the result; then `SafeFile` saves the disk and, once, the old disk as `ARL/thea1200_system.vhd.pre-arl` | Nothing typed on the device; write nothing when unsure |
| `PrepResult` | K.75 | New `hook: Option<StartHook>`, for ARL targets; the preparation sends `Stage::AddingToWorkbench` for it, after `WritingLists` | Result page |
| `PrepareLook::result` (`arl-ui`) | K.73 | With the hook in place the steps are `Word::StickStepsHooked` (Boot mode only), else `StickSteps` with the typed step | – |

### K.78 gui-prepare: the prepare flow, progress blocks and state lines in the window

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `Capabilities` (`arl-platform`) | – | New `sticks`: the platform notices USB sticks that come and go (Linux desktop and kiosk, the fake platform) | The Menu row's variant "Sticks can be prepared with ARL on Linux or a Raspberry Pi for now" (`ux.md` 2.16) |
| `StickPrep::content(&Source) -> Option<StickContent>` (`arl-core`) | K.74 | What a stick is prepared for, read from the stick where ARL may read it (a stick in use, or the subject of the last look or preparation), else ARL's note; none: "Left untouched so far" | One rule for every list of sticks (2.14) |
| `Frames` (`arl-ui`) | – | `request_at(Instant)` and `wait(now)`: a pass at a time; the main loop waits for the earliest | The clock of a progress block ticks each second, only while it shows (2.15) |
| `Row`, `Panel`, panel `Line`/`Item` (`arl-ui`) | – | `Row::set_lines` (state lines under the label, in their colours; the row grows), `set_faint` (faint, still focusable), `nudge`, `set_value_ink`; `Panel::set_row_lines`, `add_space`/`space` (room an owner fills), `set_note_colour`; `Line::line`, `faint`, `ink`; `Item::Space(height)`, `Item::Alert` (a sentence in `error`) | 2.9, 2.14, 2.16 |
| `ProgressBlock`, `Moment` (new, `widget/progress.rs`) | – | The block of 2.15 (title, bar, percentage with step, time so far and left); `JobWords::moment(&Job)` and `step(&Job)` fill it from a job; the words come from `Texts` (K.74 words commit) | 2.15 |
| `StateWords` (new, `widget/states.rs`) | – | `prepared(&Source, full)`, `scan(&Source, full)`, `folder(&Path)`, `away()`: each a line with the colour of 2.14; a stick is read at most every 5 s. Times in local time by `App::utc_offset` | 2.14 |
| `Platform::utc_offset(at) -> i64` (`arl-platform`), `App::utc_offset` (`arl-core`) | – | The seconds the local time zone is ahead of UTC; Linux by `localtime_r`, others 0 (default). The terminal tool has its own copy in `arl-app` (`Terminal::utc_offset`), which could use this one | "Clock and date follow the system's settings" (2.14) |
| `MenuPanel` (`arl-ui`) | K.75 | The flow of 2.16 in the panel: every plugged-in stick (in use or offered), the look with its block, the summary with the target as first row, the reason lists with counts and their games, the preparing page with Stop, the result page (start hook outcome from `PrepResult::hook`, Boot mode line, Eject, Close) or the failure with Try again. `MenuPanel::preparation(ui)` opens the page of the last preparation (Menu row, Activity panel). The row "Prepare stick for THEA1200…" always shows | 2.8, 2.16 |
| `Ui::seen_preparation`, `set_seen_preparation` (`arl-ui`) | – | The preparation whose result page was shown; the Menu row says `done` / `failed` until then | 2.16 |
| `PrepareLook::result` | K.73 | Gone: the result is the Menu's page; the notice `StickPrepared` is a toast now | 2.16 |
| `NoticeKind::RemovedWhilePreparing { name }` (`arl-core`), `PrepPlan` | – | New notice when a preparation fails and its stick is gone from its mount point; the UI shows the dialog of 2.16. `PrepPlan` keeps the stick's label (private), so both notices name a stick that is not a game source too | 2.16 "The stick is pulled" |
| `Word` (`arl-ui`) | K.74 | The old flow's words are gone (`PrepSummary`, `CannotConvert`, `NotOnStick`, `Obstacle*`, `Planning`, `PrepArlSummary`, `PrepBothSummary`, `CantStartOnThea`, `TargetBoth`, `StickReady*`, `StickSteps*`, `StickNotWritten`); the window's own phrases of 2.9, 2.14 and 2.16 are one block at the end of the table | – |

### K.79 R08: LhA writer, WHDLoad drawers as `.lha`, files of ADFs, installs filled from ADFs

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `arl_formats::LhaWriter`, `LhaAttributes` (new, `container/lha_writer.rs`) | – | `LhaWriter::new(&mut dyn Write)`, `add_file(path, data, attributes)`, `add_folder(path, attributes)`, `finish()` (the end mark), `LhaWriter::size(members)` (the archive's bytes from paths and sizes, a folder with none). Stored members (`-lh0-`), folders as `-lhd-`, level 2 headers with the header CRC, OS id `A`, names in ISO-8859-1. `LhaAttributes { protect, mtime }`: the AmigaDOS protection bits `HSPARWED` in the attribute byte, the time as Unix time | `TODO.md` 1: installs without an `.lha` |
| `Volume::open_read(disk, partition)` (`amiga_disk`) | K.77 | Opens any AmigaDOS volume `DOS\0` to `DOS\5` (OFS data blocks with their 24-byte header, international names, a directory cache ignored) for reading, without the bitmap; `write_file` and `check` refuse it with `Unsupported`. `Partition::floppy(sectors, dos_type)`: a floppy disk as a partition (two reserved blocks). `impl Sectors for Vec<u8>`: a disk image in memory | ADF files for R08 |
| `Adf::files(image) -> Result<Vec<DiskFile>, DiskError>`, `DiskFile { path, data, protect }` (new) | – | The folders (`data` none) and files of an AmigaDOS floppy image, sorted by path so a folder comes before its members; links left out; no file system is `DosType` | WHDLoad installs that copy files from disks |
| `arl_testkit::HardDiskBuilder` | K.77 | `adf()`: an 880 KB ADF formatted like the partition; `volume(name)`; a boot type with bit 0 clear writes OFS data blocks | Tests |
| `whd_install.rs` (new, crate-private) | – | `WhdInstalls::fetch(folder, &TaskContext, now)` (whdload.de's `WHDIGames*.lzh` from archive.whdload.de and `db/refs.txt`, each at most once a week, a one-byte request with `If-None-Match` first, `fetched.txt` keeps time and ETag; without network the files there are used), `read(folder)` (an index file `<archive>.idx` per bulk archive with each install's name, method, data folder and slave, made again when the archive's size or time or the index's form changes), `cache_folder(cache)`, `folder()`, `is_empty()`, `find(&InstallClues { title, publisher, ids })`. `WhdInstall { name, method, … }`, `InstallMethod`: `Images { disks }`, `Files`, `RawDic`, `Other`. `WhdInstall::build(folder, disks) -> Result<Built, FillObstacle>` (the data in the slave's `ws_CurrentDir`, else the script's `#sub-dir`; `OSEmu.*` there too); `Built { members, drawer, slave, header, disks }` with `size()`, `unpacked()`, `write(out)`. `FillObstacle`: `RawDic`, `Method`, `Disks`, `Data`, `Unreadable`. `InstallClues::id_of(address)`: `whdload:`, `hol:`, `lemon:` ids from page addresses | R08 |
| `arl_formats::Slave` (R04) | K.70 | New `current_dir: Option<String>`: `ws_CurrentDir` | Where a filled install's data goes |
| `Stage` | K.74 | New `GettingInstalls { done, total }`: the look at a stick fetches whdload.de's install archives, file `done` of `total` | `ux.md` 2.15 |
| `StartObstacle` | K.76 | `FloppiesWithoutInstall` now means no install found (or none fetched); new `NeedsRawDic`, `InstallMethod`, `TooFewDisks`, `DisksDiffer`, `DisksOnStick` (its disk images are on the target stick already, so a filled install is not put beside them); the UI words them (`StartX`, `ReasonX`) | R08: reasons for floppy games left out |
| `StickPrep::plan`, `start` (R05) | K.75 | For ARL targets with floppy games the look fetches and reads whdload.de's installs on its worker. A floppy copy whose install can be filled goes on the stick as `<Title>.lha` (a conversion, made again when written), launch record method 2 with `made_from` `FilledInstall` and `disks`; otherwise it stays `.adf`/`.m3u` for the Carousel with the reason. A filled install whose slave failed on the THEA1200 is not made again. The game's ids for the match come from its key and the addresses of its stored links | R08 |
| `StickPrep` (R05) | K.75 | A WHDLoad drawer on the PC (`WhdloadPacking::Folder`, not inside an archive) goes on the stick as `<Title>.lha`: the drawer under its name, its folders and files, its icon beside it; counted as a conversion. Its launch record is method 2 with the drawer's name before the slave's folder. `PrepObstacle::UnsupportedWhdload` now means an LZX install or a drawer inside another archive | One stick for both |

### K.80 polish2: tiles a start reads first at the front of `tiles.dat`

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `PicturePack::open` (`arl-store`) | K.66 | New argument `front: &[u64]`: these pictures get the first slots in this order. Pictures of the pack that must move (a front picture elsewhere, another picture in a front slot) are read at open, their slots freed in the index, and `place` writes them to their new slot without `draw`. `covers.dat` passes `&[]` | `TODO.md` 3: the first tiles after preparing took 3 s |
| `Tile`, `StickCatalog::first_tiles(Option<(&StickCatalog, &Session)>)` (`arl-store`, new) | – | The tiles the front end reads first, in `grid_want`'s order: the session's view around its focus (the session written with the old catalog, followed by tree and category names and game id), then the first five rows of Recently played, Favourites and All; each once | Same; `stick-catalog.md` 7 |
| `DeviceState` (`arl-core`, stick_prep) | K.73 | Keeps the old catalog when the state's session was written with it | For `first_tiles` |

### K.81 leftovers3: the start hook foreseen, weighted progress, scan states

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `PrepPlan::hook: Option<StartHook>` (`arl-core`) | K.77 | For ARL targets: what the preparation will find of the start hook, from the look (`StickPrep::plan`, during `Stage::ReadingStick`), which reads `thea1200_system.vhd` and makes the change in memory with the same checks as the preparation (`SystemDisk::look`), writing nothing. `Written` means it will be written; `Present`, `NoSystemDisk`, `Refused(reason)` as in the result. The summary (window and terminal tool) shows `PrepNoWorkbench`, or `PrepNoStartEntry` with the reason as a second note | `ux.md` 2.16 notes; section 6 "what will happen to the start entry" |
| Progress of `StickPrep::start` (`arl-core`) | K.74 | Weighted by the steps' expected time (`ux.md` 2.15): the unit stays the byte that reached the stick, and each step adds its time as the bytes a stick of about 10 MB/s writes meanwhile (`Written::GAME` per game written, `CONVERT` per game unpacked or converted, `DRAW` per game whose tile and cover are drawn, `RECORD` per game of the catalog, `ARL` for ARL's files, the System disk's size three times, `FINISH`); estimates, not measured. A game whose files fail leaves its rest of the total. Copies are stored in portions of 32 MB as they go (`SafeFile::sync`, new in `arl-store`) and counted once stored. `Stage::Finishing` is sent at the end (the stick's root folder stored, ARL's note). `GettingWhdload` is still not sent: the preparation does not fetch WHDLoad (the launcher does, `PrepNoWhdload` says so) | Even bar; "the last step is short" (section 6) |
| `ScanState` (`arl-model`), `Sources::scan_state`, `Sources::away_scan(&StickId)` (`arl-core`) | K.74 | A scan stopped before its end (cancelled, not restarted) is `NotFinished { games }` with the games so far, until a scan ends well (`LibrarySync` keeps the stopped sources). New `NotPluggedIn { at: Option<Timestamp>, games }`: a stick in use that is out, as the library remembers it; `Sources` keeps, per stick, its last scan and games when it goes, and reads them for the chosen sticks from the database at the start (`CacheDb::game_count(source)`, new in `arl-store`). `StateWords::away(&StickId)` (`arl-ui`) words it ("Not plugged in · scanned 3 days ago · 412 games", `Word::NotPluggedInScanned`); the terminal tool lists such sticks under "Game folders" | `ux.md` 2.14 |
| `Job::counts / set_counts: Option<JobCounts>`, `JobCounts { games, new }` (`arl-core`, exported) | K.74 | Set by a scan that ended well, a moment after its end (`LibrarySync::finish`); `Jobs::history()` is a tracking list now, so its rows follow. The Activity panel's finished row says "done · 412 games, 37 new · took 2:10" (`Word::GamesNew`; the games alone when none are new) | `ux.md` 2.15 |
| `Panel::add_buttons(title, buttons)`, `Panel::buttons(index) -> &mut ButtonRow`, `Panel::button_focus(index)`, `ButtonRow` (new, `widget/panel.rs`); panel `Item::Buttons(title, Vec<(K, text)>)` (`arl-ui`) | K.78 | A title with buttons at its right end as one item of a panel: Up and Down reach it as a row, Left and Right move between its buttons (inward from the first goes back as before), the pointer focuses the button under it and a click on a button chooses it; the sheet's chosen key is the focused button's. The Activity panel shows a running job's title with [Pause] (or [Resume]) and [Cancel] as far as the job allows, instead of a sub-list; a stick preparation's row still opens its page | `ux.md` 2.12, 2.15 |
| `arl prepare-stick` (`arl-app`) | K.74 | `Console::input` is `&mut dyn Answers` (new trait: `BufRead` with `ready(time)` and `discard()`; the terminal's stdin by `poll` and `tcflush`). While the question waits, the tool looks every 250 ms whether sticks came or went (`Sources::plugged_in()` after a pump); then it shows the list again with its numbers anew and drops what was typed meanwhile, which may have meant another stick. With no stick left to write, an answer gets "Plug in a USB stick to prepare it for the THEA1200." Exit 6 is still not built: ARL holds no lock that would tell an open window, and making one (a lock file held by the window, on every platform) is more than this task | `ux.md` 2.16, 2.17 |
| `Terminal::utc_offset` (`arl-app`) | K.78 | Gone: the terminal tool takes the time zone's offset from `App::utc_offset` (`Platform::utc_offset`), as the window does; its `now()` is a method of `PrepareStick`. Outside Linux the offset is 0 until those platforms give it. `FakePlatform::set_utc_offset` (`arl-platform`, new) for tests | One source for local times |

### K.82 R09: floppy games under ARL's generic slave

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `PrepFloppies` (new, `stick_prep/generic.rs`, exported), `StickPrep::floppies() -> &Value<PrepFloppies>` | K.75 | Which floppy games get a launch record with ARL's generic slave: `DosDisks` (default: the first disk has an AmigaDOS bootblock and root block) or `All` (any plain DD image, ADF, DMS or ADZ). `plan` reads it; a row in the summary and `--floppies` since K.83 | `decisions.md`; the user may change the default |
| `CatalogLaunch::data` (`arl-store`, new field) | K.79 | The folder of the game's disk images from the stick root, WHDLoad's data folder: a record with it is method 3, written in the archive's field (offset 36); `place()` gives the archive, else `data`, else the drawer | `stick-catalog.md` 5, method 3 |
| `StickPrep::plan`, `start` (R05) | K.79 | A floppy game without a filled install gets a record of `made_from` `GenericSlave`, method 3: drawer `ARL`, `ARLDisk13.slave` or `ARLDisk31.slave`, `data` the folder of the Carousel's `.adf` or `.m3u` of the game, options `NoWriteInfo SplashDelay=0 Custom="<that file>"`, `disks` n, disk key `F9` for several, the Kickstart of the slave among the THEA1200's own, returns not tested; nothing more is written for it. 3.1 for a machine with Kickstart 2 or later, AGA, or an FFS first disk. Without either way the more telling reason: the filled install's, else the generic slave's (`FloppiesWithoutInstall` also for no slave, no DOS disk, other image sizes, a file at the stick root or names the front end refuses). `.lha` files below `ARL/floppies/` (R09's first version) are removed when `ARL/` is written | R09; user: each game once on the stick |
| Launch records (internal) | – | `Candidate::install` gives one install; `Entry::shape` makes the list (`Vec<Install>`), `Work::start` holds `Vec<CatalogLaunch>`; `Install::launch` gives none for a generic record it can't name; a record that failed on the THEA1200 is left out alone, the game when none is left | Several ways per game, as the catalog allows |
| `ArlPart::front_end` | K.75 | Without a dist folder also `amiga/build/slave/ARLDisk13.slave` and `ARLDisk31.slave`; the generic slaves are among the front end's files and go to `ARL/` | `make slave` without `make dist` |
| Tests | – | The stick preparation's fixture uses an install of its own with the repository's scripts only, so a build in the repository changes no test | Tests add the program and slaves |

### K.83 floppy setting: the floppy games for ARL in the summary and the terminal tool

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `StartObstacle::OwnLoader` (new variant) | K.82 | A floppy game whose first disk has no AmigaDOS file system, with `PrepFloppies::DosDisks` and no filled install; before, `FloppiesWithoutInstall`. Words: "Floppy games with their own loader: the Carousel starts them" (`Word::ReasonOwnLoader`), the sentence `Word::StartOwnLoader` | A reason of its own (`TODO.md` 4) |
| Menu panel (`arl-ui`) | K.78 | The summary's second row, for Both and ARL: "Floppy games for ARL" with "AmigaDOS disks" or "All disks"; A opens the two as a pick list with one line each (`Level::Floppies`, `Key::PickFloppies`); a change sets `StickPrep::floppies` and looks again (`look_again`, shared with the target) | `ux.md` 2.16 |
| `Command::PrepareStick(Option<PathBuf>, PrepFloppies)`, `UsageError::WithoutPrepare(&str)` (was `StickWithoutPrepare`), `UsageError::UnknownFloppies`, `Cli::prepare_stick(stick, floppies, environment)`, `PrepareStick::run(stick, floppies, console)` (`arl-app`) | – | `arl prepare-stick --floppies dos\|all`, `dos` by default; the option without the command, or another value, is a usage error | `ux.md` 2.17 |

### K.84 T56/T57: USB sticks on Windows and macOS

| Where | Appendix | Compiled | Reason |
|---|---|---|---|
| `WindowsPlatform::volumes` (`arl-platform`) | K.3 | Drive letters C: to Z: but the system's (`SystemDrive`); A: and B: are floppy drives, which seek when asked for an empty disk. A stick is a removable drive (`GetDriveTypeW`) or a fixed one on USB, SD or MMC (`IOCTL_STORAGE_QUERY_PROPERTY`); fixed disks inside the computer, optical, network and RAM drives are left out, as is a drive without a medium (no error box: `SEM_FAILCRITICALERRORS` during the call). `mount` `E:\`; label, file system (`FAT32`, `exFAT`, `NTFS`) and read-only from `GetVolumeInformationW`; serial its 32 bits as `XXXX-XXXX`, the form in which `vol` and Linux's `by-uuid` give a FAT or exFAT serial; capacity and free space for the user from `GetDiskFreeSpaceExW`; `removable` always true. Read anew at each poll of `VolumeWatcher` | Only removable USB drives count, never fixed disks (user); same rule as Linux (USB, MMC or removable) |
| `WindowsPlatform::eject` | K.3 | Locks the volume (`Busy` while a program has a file open on it), dismounts it, which writes what is cached, allows removal and ejects the medium. Opening a USB disk that calls itself fixed for writing may need administrator rights: then `Failed` with Windows' text | No SetupAPI device eject: the volume is safe to pull once dismounted |
| `WindowsPlatform::capabilities` | K.3 | `eject` and `sticks` | "Prepare stick for THEA1200" and `arl prepare-stick` see sticks |
| `windows-sys` (workspace) | – | 0.101.0 (was 0.61.2), with the platform's features in the workspace entry; also a dev-dependency of `arl-platform`, so that the tests of which drives count as sticks run on every system: the `windows` module is compiled for `cfg(any(windows, test))`, its calls only on Windows (`native`) | Current version; tests on Linux |
| `MacPlatform::volumes` (`arl-platform`) | K.3 | The mounts of `getfsstat` (without waiting, so that a network share that does not answer holds nothing up) on a `/dev/disk…` device below `/Volumes`, each read again with `statfs`: file system (`msdos`, `exfat`, …), capacity, free space for the user, read-only. `diskutil info -plist <device>` once per volume while it stays mounted (by mount point, device and size): a stick has `BusProtocol` `USB` or `Secure Digital`, or `RemovableMedia`, and is not a `Disk Image`; label `VolumeName`, serial `VolumeUUID`. The plist is read by a small parser of its top dictionary (no plist crate). `removable` always true | Same rule as Linux and Windows; `diskutil` once, not at every poll |
| `MacPlatform::eject` | K.3 | `diskutil eject <mount point>`: unmounts every volume of the stick's disk and ejects it; `Failed` with diskutil's text when a volume can't be unmounted | – |
| `MacPlatform` | K.3 | `capabilities`: `eject` and `sticks`. No longer a unit struct: `MacPlatform::default()` (what diskutil told per volume) | – |
| `macos` module | – | Compiled for `cfg(any(target_os = "macos", test))`, its calls only on macOS (`native`), so that the tests of the plist parser run on every system | Tests on Linux |
