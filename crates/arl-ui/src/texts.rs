//! All words of the UI in one table keyed by an enum; English first.
//!
//! UI text is in sentence case, never all caps (abbreviations such as AGA or ROM stay as they are),
//! and says what is, not what to click.

use std::path::Path;
use std::rc::Rc;

use arl_model::{
    AmigaModel, KickstartRom, KickstartVersion, Language, RomRole, Source, SourceKind,
};

use crate::screen::details::Named;

mod progress;

/// Declares `Word` with its English text, in one table.
macro_rules! words {
    ($($(#[$doc:meta])* $word:ident => $english:literal,)*) => {
        /// A word or phrase of the UI. `{}` in a text is filled by `Texts::fill`.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Word {
            $($(#[$doc])* $word,)*
        }

        impl Word {
            pub const ALL: &[Word] = &[$(Word::$word,)*];

            fn english(self) -> &'static str {
                match self {
                    $(Word::$word => $english,)*
                }
            }
        }
    };
}

words! {
    // Hints and buttons (`ux.md` 5, per screen).
    Back => "Back",
    Close => "Close",
    Cancel => "Cancel",
    Ok => "OK",
    Retry => "Try again",
    Open => "Open",
    Choose => "Choose",
    Change => "Change",
    Details => "Details",
    Play => "Play",
    BrowseBy => "Browse by",
    View => "View",
    Search => "Search",
    Menu => "Menu",
    Sections => "Sections",
    PreviousSection => "Previous section",
    NextSection => "Next section",
    ToGrid => "To the games",
    Type => "Type",
    Delete => "Delete",
    Space => "Space",
    Results => "Results",
    Keys => "Keys",
    PreviousGame => "Previous game",
    NextGame => "Next game",
    Scroll => "Scroll",
    PageFit => "Page fit",
    PreviousPage => "Previous page",
    NextPage => "Next page",
    Flip => "Flip",
    Fit => "Fit",
    Switch => "Switch",
    Help => "Help",
    Favourite => "Favourite",
    Quit => "Quit",
    // Category trees (`TreeId`).
    AllGames => "All games",
    RecentlyPlayed => "Recently played",
    Favourites => "Favourites",
    RecentlyAdded => "Recently added",
    Genres => "Genres",
    Folders => "Folders",
    Years => "Years",
    Publishers => "Publishers",
    Players => "Players",
    AmigaModel => "Amiga model",
    Controls => "Controls",
    Languages => "Languages",
    AppsAndDemos => "Apps and demos",
    /// The tab of Recently played; the tab of All games is "All".
    Recent => "Recent",
    // Counts and states.
    /// One game.
    OneGame => "1 game",
    /// A number of games other than one.
    Games => "{} games",
    Online => "Online",
    Loading => "Loading",
    // The switch of the top bar and the View panel (`ux.md` 2.1, 2.3).
    Local => "Local",
    LocalAndOnline => "Local + Online",
    // Splash and Library (`ux.md` 2.1, 2.10).
    AppName => "Amiga Rocket Launcher",
    /// The "All" tile of a category.
    AllOf => "All {}",
    /// The last part of the path in the view of an "All" tile.
    All => "All",
    OneSubCategory => "1 sub-category",
    SubCategories => "{} sub-categories",
    OneSubGenre => "1 sub-genre",
    SubGenres => "{} sub-genres",
    NoGamesYet => "No games here yet",
    NoGamesYetText => "Insert a USB stick with Amiga games, or look at the free and licensed games online",
    ShowOnline => "Show online games",
    WhereGamesGo => "Where do games go?",
    WhereGamesGoText => "Copy the games to a USB stick, into any folder: WHDLoad folders and archives, ADF, DMS, ZIP, 7z and ISO files. When the stick is in, its games appear here.",
    /// A stick without games.
    NoGamesOn => "No games found on {}",
    LookedFor => "Looked for WHDLoad, ADF, DMS, ZIP, 7z, ISO",
    Rescan => "Rescan",
    NoFavourites => "No favourites yet",
    NoFavouritesText => "Mark a game with the star on its page",
    // Category names (`ux.md` 2.2).
    /// The user's game folders when there are several (one is named after itself).
    YourFolders => "Your folders",
    UsbStick => "USB stick",
    /// A decade: "1990s".
    Decade => "{}s",
    OnePlayer => "1 player",
    TwoPlayersTogether => "2 players together",
    TwoPlayersInTurns => "2 players in turns",
    ThreeOrMorePlayers => "3 and more players",
    ModelA500 => "A500 (OCS, ECS)",
    ModelA500Plus => "A500+",
    ModelA600 => "A600",
    ModelA1200 => "A1200 (AGA)",
    ModelA4000 => "A4000",
    ModelCd32 => "CD32",
    ModelCdtv => "CDTV",
    Joystick => "Joystick",
    Mouse => "Mouse",
    Keyboard => "Keyboard",
    Cd32Pad => "CD32 pad",
    LightGun => "Light gun",
    KindGames => "Games",
    Applications => "Applications",
    Demos => "Demos",
    DiskMagazines => "Disk magazines",
    // Above the title of a generated cover.
    Application => "Application",
    Demo => "Demo",
    DiskMagazine => "Disk magazine",
    LanguageCs => "Czech",
    LanguageDa => "Danish",
    LanguageDe => "German",
    LanguageEl => "Greek",
    LanguageEn => "English",
    LanguageEs => "Spanish",
    LanguageFi => "Finnish",
    LanguageFr => "French",
    LanguageHu => "Hungarian",
    LanguageIt => "Italian",
    LanguageNl => "Dutch",
    LanguageNo => "Norwegian",
    LanguagePl => "Polish",
    LanguagePt => "Portuguese",
    LanguageSv => "Swedish",
    // Genres (`metadata.md` 3.3).
    Platform => "Platform",
    JumpAndRun => "Jump and run",
    ActionPlatform => "Action platform",
    PuzzlePlatform => "Puzzle platform",
    SingleScreenPlatform => "Single-screen and flip-screen",
    CinematicPlatform => "Cinematic and climbing",
    Shooter => "Shooter",
    ShootEmUp => "Shoot 'em up",
    Horizontal => "Horizontal",
    Vertical => "Vertical",
    OtherShootEmUps => "Other shoot 'em ups",
    RunAndGun => "Run and gun",
    TopDownShooter => "Top-down and isometric",
    FirstPersonShooter => "First-person and 3D",
    GalleryShooter => "Gallery and target",
    Fighting => "Fighting",
    BeatEmUp => "Beat 'em up",
    OneOnOne => "One-on-one fighting",
    Arcade => "Arcade",
    BatAndBall => "Bat and ball",
    Maze => "Maze",
    SingleScreenArcade => "Single-screen arcade",
    Pinball => "Pinball",
    OtherAction => "Other action games",
    ActionAdventure => "Action-adventure",
    Adventure => "Adventure",
    PointAndClick => "Point-and-click",
    TextAdventure => "Text and illustrated text",
    OtherAdventure => "Other graphic adventures",
    RolePlaying => "Role-playing",
    Dungeon => "First-person dungeon",
    PartyRpg => "Party and overhead",
    ActionRpg => "Action RPG",
    Strategy => "Strategy",
    RealTime => "Real-time and god games",
    TurnBased => "Turn-based and 4X",
    Wargames => "Wargames",
    Economy => "Economy, trading and management",
    Tactics => "Tactics and squad",
    Simulation => "Simulation",
    Flight => "Flight and space combat",
    Vehicles => "Vehicles, naval and tanks",
    LifeSimulation => "Life and other",
    Racing => "Racing",
    BehindView => "Behind-view",
    TopDownRacing => "Top-down",
    Motorbikes => "Motorbikes and other vehicles",
    VehicularCombat => "Vehicular combat",
    Sports => "Sports",
    Football => "Football",
    FootballAction => "Action",
    FootballManagement => "Management",
    TeamSports => "Team ball sports",
    GolfCueTarget => "Golf, cue and target",
    Racket => "Racket",
    CombatSports => "Combat sports",
    MultiEvent => "Multi-event, winter and extreme",
    OtherSports => "Other sports",
    Puzzle => "Puzzle",
    FallingBlocks => "Falling blocks and matching",
    ActionPuzzle => "Action puzzle",
    LogicPuzzle => "Logic, tile and maze",
    WordQuiz => "Word, quiz and trivia",
    Board => "Board, cards and casino",
    BoardGames => "Chess and board games",
    CardsCasino => "Cards and casino",
    Educational => "Educational and kids",
    Other => "Other",
    /// The node of games without a genre.
    GenreNotKnown => "Genre not known",
    // Details: chips and the source line (`ux.md` 2.5).
    OneDisk => "1 disk",
    /// A number of disks other than one.
    Disks => "{} disks",
    Whdload => "WHDLoad",
    Cd => "CD",
    HardDrive => "Hard drive",
    Usb => "USB",
    /// One floppy disk and its image format.
    OneFloppy => "1 floppy disk ({})",
    /// A number of floppy disks other than one, and their image format.
    Floppies => "{} floppy disks ({})",
    WhdloadArchive => "WHDLoad archive ({})",
    WhdloadFolder => "WHDLoad folder",
    CdImage => "CD image ({})",
    HardFile => "Hard disk image",
    // The launch screen (`ux.md` 2.7).
    Unpacking => "Unpacking …",
    GettingWhdload => "Getting WHDLoad (once only)",
    Starting => "Starting …",
    /// A status and its progress in percent.
    Progress => "{} · {} %",
    /// The two pad buttons that end the emulator.
    QuitHint => "Back to the launcher: {} + {}",
    /// The quit key, and the key of the emulator's menu.
    QuitKeys => "Keyboard: {}, or {} then Quit",
    NextDiskHint => "Next disk: {} + {}",
    // The ROM dialog (`ux.md` 2.11).
    RomTitle => "This game needs a Kickstart ROM",
    RomNone => "Amiga games need the Amiga system software (a Kickstart ROM). None was found in your folders or on your USB sticks.",
    /// The Kickstart needed; those found.
    RomWrong => "This game needs {}. Only {} was found.",
    RomWrongMany => "This game needs {}. Only {} were found.",
    /// The shop's address; the folder name on the stick.
    RomSteps => "1  Buy Amiga Forever (Plus Edition): {}\n2  Copy the ROM files to a USB stick, folder {}\n3  Insert the stick and choose Check again",
    RomNeeded => "Needed: {}. Found: {}.",
    /// The Kickstart needed; then why the ROMs found don't serve.
    RomNeeds => "This game needs {}.",
    /// A version; the models its ROMs are for.
    RomOnlyFor => "Kickstart {} was found, but only for the {}.",
    /// A version; the model whose extended ROM is missing.
    RomNoExtended => "Kickstart {} was found, but not the extended ROM of the {}.",
    /// A ROM file's name in Amiga Forever.
    RomForeverFile => "In Amiga Forever, this is the file {}.",
    RomOtherSetting => "Another Kickstart can be chosen in this game's emulator settings.",
    Nothing => "none",
    /// A Kickstart version and the model it is for.
    KickstartFor => "Kickstart {} ({})",
    Kickstart => "Kickstart {}",
    /// A Kickstart version in a list and the models of its ROMs: "3.1 (A1200, CD32)".
    VersionFor => "{} ({})",
    /// The last two items of a list.
    Both => "{} and {}",
    CheckAgain => "Check again",
    OpenShop => "Open shop in browser",
    ScanForShop => "Scan to open the shop",
    // Dialogs when a game does not start (`ux.md` 2.7).
    DidNotStart => "{} did not start",
    RomRejected => "The emulator could not use the Kickstart ROM. Copy the ROM files to the stick again.",
    MediaUnreadable => "The game files could not be read. They may be damaged.",
    EndedEarly => "The emulator ended right after it started.",
    NotLaunched => "The emulator could not be started.",
    WhdloadFailed => "WHDLoad could not be fetched",
    WhdloadNeeded => "It is needed once, for hard-drive games. Check the internet connection.",
    FilesMissing => "The files of {} can't be found",
    ConnectStick => "Connect the stick with the game, then try again.",
    FileMissing => "{} is missing.",
    NoSpace => "Not enough space to start {}",
    /// Megabytes needed and free.
    SpaceNeeded => "Unpacking needs {} MB; {} MB are free.",
    // Toasts about sticks and ROMs (`ux.md` 2.12).
    SourceConnected => "{} connected – scanning",
    /// A stick and its number of games.
    ScanFinished => "{}: {}",
    /// A stick, its number of games and how many are new.
    ScanFinishedNew => "{}: {}, {} new",
    /// A finished scan's games and how many are new, in its row of the Activity panel.
    GamesNew => "{}, {} new",
    SourceRemoved => "{} removed",
    /// A stick and the number of games no longer shown.
    SourceRemovedHidden => "{} removed – {} hidden",
    /// A stick pulled out while ARL wrote to it.
    RemovedWhileSaving => "{} was removed while saving",
    LastDownloadIncomplete => "The last download may be incomplete.",
    EjectDone => "{} can be removed now",
    /// A Kickstart and the stick it is on.
    /// A Kickstart and where: "Kickstart 3.1 found on GAMES-2".
    RomFound => "{} found {}",
    Thea1200Roms => "ROMs from THEA1200 found; their licence may allow them only there",
    SourceOffline => "{} can't be reached",
    ListFailed => "{} list could not be loaded",
    NoRomFound => "No Kickstart ROM found",
    // Search (`ux.md` 2.4).
    Clear => "Clear",
    /// The empty query field.
    QueryHint => "Title or publisher",
    PhysicalKeyboard => "A physical keyboard types directly.",
    OnYourDrives => "On your drives · {}",
    OnlineGames => "Online · {}",
    OneOnlineMatch => "1 online game matches – show it",
    OnlineMatches => "{} online games match – show them",
    NoMatches => "No games match",
    /// Chips of matching categories: name and number of games.
    PublisherChip => "Publisher: {} · {}",
    YearChip => "Year: {} · {}",
    CategoryChip => "{} · {}",
    // Panels and the index (`ux.md` 2.2, 2.3, 2.8, 2.12).
    Tick => "Tick",
    Jump => "Jump",
    /// The View panel's group of Browse by, Sort by and Jump to.
    Arrange => "Arrange",
    Show => "Show",
    SortBy => "Sort by",
    JumpTo => "Jump to…",
    Filter => "Filter",
    /// The number of active filters at the filter heading.
    FiltersActiveShort => "{} active",
    Sources => "Sources",
    Genre => "Genre",
    Year => "Year",
    Rating => "Rating",
    MoreFilters => "More filters",
    Format => "Format",
    Language => "Language",
    Kind => "Kind",
    FavouritesOnly => "Favourites only",
    NeverPlayed => "Never played",
    HasManual => "Has manual",
    ResetAllFilters => "Reset all filters",
    Any => "Any",
    From => "From",
    To => "To",
    /// A range of years: "1989–1992".
    YearRange => "{}–{}",
    /// The first of several ticked values and how many more: "Joystick +1".
    AndMore => "{} +{}",
    /// "5 of 7" sources.
    CountOf => "{} of {}",
    TitleAz => "Title A–Z",
    TitleZa => "Title Z–A",
    YearOldest => "Year, oldest first",
    YearNewest => "Year, newest first",
    BestRated => "Best rated",
    MostPlayed => "Most played",
    DrivesHeading => "On your drives",
    ShownWithOnline => "shown with Local + Online",
    UntickedSources => "Unticked sources are hidden, except under Folders.",
    /// A USB stick by its label.
    UsbNamed => "USB · {}",
    ScanningState => "scanning…",
    OfflineState => "offline",
    ErrorState => "not readable",
    /// A rating filter value: "3+ stars".
    StarsAtLeast => "{}+ stars",
    /// A rating section of the index: "4★".
    StarsSection => "{}★",
    FormatFloppy => "Floppy disks",
    FormatHardFile => "Hard disk files",
    Today => "Today",
    ThisWeek => "This week",
    ThisMonth => "This month",
    Earlier => "Earlier",
    OneFilterActive => "1 filter is active",
    FiltersActive => "{} filters are active",
    ResetFilters => "Reset filters",
    // The Menu (`ux.md` 2.8).
    AddFavourite => "Add to favourites",
    RemoveFavourite => "Remove from favourites",
    RefetchGame => "Refetch info for this game",
    EmulatorSettings => "Emulator settings",
    ChangeMatch => "Wrong game? Change…",
    RefetchInfo => "Refetch info…",
    GamesToIdentify => "Games to identify",
    RescanDrives => "Rescan drives",
    UpdateOnlineLists => "Update online lists",
    PrepareStick => "Prepare stick for THEA1200…",
    PrepareTitle => "Prepare for THEA1200",
    Activity => "Activity",
    Settings => "Settings",
    EjectDrive => "Eject drive",
    ShutDown => "Shut down",
    /// A stick that cannot be ejected now.
    EjectBusy => "{} is busy",
    BusyScanning => "It is being scanned. Wait until the scan ends, then eject it.",
    BusyDownloading => "A game is being downloaded to it. Wait until the download ends, then eject it.",
    BusyPreparing => "It is being prepared for THEA1200. Wait until that ends, then eject it.",
    BusyWriting => "Files are being written to it. Wait a moment, then eject it.",
    EjectFailed => "{} can't be ejected",
    EjectFailedText => "Close what uses it, then try again.",
    Wait => "Wait",
    Restart => "Restart",
    /// Space a preparation needs and the free space of the stick.
    PrepSpace => "{} needed, {} free.",
    PrepNoPackage => "The THEA1200 WHDLoad package is not on the stick; WHDLoad games need it.",
    PrepUpToDate => "The stick is up to date.",
    PrepNoSpace => "There is not enough free space on the stick.",
    Start => "Start",
    Gigabytes => "{} GB",
    Megabytes => "{} MB",
    // Prepare stick for ARL on the THEA1200 (`thea1200-frontend.md` 3.5, 4).
    PrepTargetTitle => "Prepare it for",
    TargetArl => "ARL on the THEA1200",
    TargetMenu => "THEA1200 Carousel",
    /// WHDLoad drawers on the stick that ARL's catalog no longer uses: their number and size.
    PrepOldDrawers => "WHDLoad drawers on the stick that ARL no longer uses: {} ({}). They stay, with any saves in them; delete them yourself once you don't need them.",
    CarouselOnly => "Carousel only",
    PrepNoWhdload => "ARL has not fetched WHDLoad yet; games start only with it. ARL fetches it when it is online.",
    PrepNoProgram => "This ARL has no THEA1200 program. The stick gets the games without it.",
    PrepNoKickstarts => "The THEA1200's own Kickstarts are not on the stick, so ARL leaves out the games that need one. The THEA1200 puts them into THEA1200/Kickstarts when RGL's WHDLoad package is on the stick.",
    StartFloppies => "No WHDLoad install from whdload.de was found for it.",
    StartOwnLoader => "Its disks have a loader of their own, which ARL starts only when all floppy games are chosen; the Carousel starts it.",
    StartRawDic => "Its WHDLoad install needs a RawDIC image of the original disks.",
    StartInstallMethod => "Its WHDLoad install takes its data in a way ARL can't make from disk images.",
    StartTooFewDisks => "Its WHDLoad install takes more disks than this copy has.",
    StartDisksDiffer => "Its disk images are not what its WHDLoad install takes.",
    StartDisksOnStick => "Its disk images are on the stick already. For ARL to start it, delete them there and prepare the stick again.",
    StartCopyProtected => "Its disks have a copy protection that only an original disk drive or a WHDLoad install can handle.",
    StartCd => "CD games need a WHDLoad install.",
    StartHardFile => "Hard files are not supported yet.",
    StartKickstart => "It needs Kickstart {}, which is not among the THEA1200's own Kickstarts on the stick.",
    StartAnyKickstart => "It needs a Kickstart that is not among the THEA1200's own Kickstarts on the stick.",
    StartNoKickstarts => "It needs a Kickstart, and the THEA1200's own Kickstarts are not on the stick.",
    StartUnreadable => "Its files can't be read.",
    StartFailed => "It did not start on the THEA1200.",
    /// The result of a preparation.
    StickReady => "{} is ready for the THEA1200",
    // The Activity panel (`ux.md` 2.12).
    NothingRunning => "Nothing is running.",
    Finished => "Finished",
    JobScan => "Scanning {}",
    JobHash => "Checking files on {}",
    JobRoms => "Looking for Kickstart ROMs",
    JobOnlineList => "Updating {}",
    JobMetadata => "Fetching game info",
    JobDownload => "Downloading {}",
    JobWhdload => "Getting WHDLoad",
    JobStickPrep => "Preparing {} for THEA1200",
    JobOther => "Working",
    Percent => "{} %",
    Queued => "waiting",
    Paused => "paused",
    WaitingOffline => "waiting – offline",
    WaitingSlowly => "waiting – asking the source slowly",
    Done => "done",
    Failed => "failed",
    FailedOffline => "failed – offline",
    FailedFull => "failed – drive full",
    FailedReadOnly => "failed – read-only",
    Cancelled => "cancelled",
    Pause => "Pause",
    Resume => "Resume",
    // Settings (`ux.md` 2.9).
    Library => "Library",
    Emulation => "Emulation",
    Controllers => "Controllers",
    ScreenAndSound => "Screen and sound",
    System => "System",
    On => "On",
    Off => "Off",
    SaveDownloadsTo => "Save downloads to",
    AskEachTime => "Ask each time",
    TitlesUnderCovers => "Titles under covers",
    FetchNew => "Fetch game info for new games",
    OnlineSources => "Online sources",
    NoOnlineSources => "The online sources are not loaded yet",
    GameInfoSources => "Game-info sources",
    UpdateLists => "Update online lists",
    Weekly => "Weekly",
    ByHand => "Only by hand",
    UpdateListsNow => "Update online lists now",
    KickstartRoms => "Kickstart ROMs",
    LookingForRoms => "Looking for Kickstart ROMs …",
    /// A Kickstart and where it is.
    RomAt => "{} · {}",
    GetRoms => "Get ROMs",
    Picture => "Picture",
    SharpPixels => "Sharp pixels",
    FillScreen => "Fill screen",
    GameDefaults => "Defaults for games without own settings",
    Video => "Video",
    /// An Amiga model with fast memory added.
    WithFastMemory => "{} with fast memory",
    ConnectedControllers => "Connected controllers",
    NoController => "No controller connected",
    ConfirmWith => "Confirm with",
    // Controller test and remapping (`ux.md` 2.9).
    TestControllers => "Test controllers",
    PressEachButton => "Press each button to see what it does",
    InAGame => "In a game",
    /// The button to press again.
    PressAgainToClose => "press {} again to close",
    TwiceToClose => "Twice to close",
    RemapButtons => "Remap buttons",
    /// The pad's name.
    RemapPad => "Remap {}",
    /// A button of THEGAMEPAD.
    PressButtonFor => "Press the button for {}",
    /// The button pressed and the one it was chosen for.
    AlreadyUsedFor => "{} is already used for {}",
    SaveLayout => "Save this layout? The arrows choose, any button confirms.",
    Save => "Save",
    StartAgain => "Start again",
    LayoutSaved => "Saved. Games use it from the next one on, the launcher from its next start.",
    LayoutNotSaved => "The layout could not be saved; the log has the reason.",
    NotRemappable => "This controller is not in the controller database, so its buttons cannot be changed here.",
    BottomButton => "Bottom button",
    RightButton => "Right button",
    FullScreen => "Full screen",
    ScreenFit => "Screen fit",
    Motion => "Motion",
    FullMotion => "Full",
    ReducedMotion => "Reduced",
    UiSounds => "UI sounds",
    ButtonHints => "Button hints",
    English => "English",
    Storage => "Storage",
    /// A drive, its games and its free space.
    DriveStorage => "{}: {}, {} free",
    /// A drive and its games, free space unknown.
    DriveGames => "{}: {}",
    About => "About",
    /// The program's version.
    Version => "Version {}",
    AboutText => "Amiberry, the emulator that runs the games, is a separate program under the GNU General Public License 3; its source is at github.com/BlitterStudio/amiberry.\nFonts: Inter and Barlow Condensed, SIL Open Font License 1.1. SDL and its controller database: zlib licence.",
    /// The game-info sources by name.
    AboutCredits => "Game info comes from {}. AmigaVision's titles list is under the MIT licence, Wikidata under CC0, Wikipedia's texts under CC BY-SA 4.0.",
    AboutWhdload => "WHDLoad by Bert Jahn is free to use and not part of this program; it is fetched from whdload.de when a game needs it.",
    ShowLog => "Show log",
    Log => "Log",
    LogEmpty => "The log is empty",
    // Help: the buttons of each device (`ux.md` 5).
    TheGamepad => "TheGamepad",
    XboxPad => "Xbox-style pad",
    Device => "Device",
    Move => "Move",
    Select => "Select",
    ViewPanel => "View panel",
    PreviousNextSection => "Previous or next section",
    ScreenUpDown => "One screen up or down",
    FirstLast => "First or last item",
    QuitGame => "In a game: back to the launcher",
    NextDisk => "In a game: next disk",
    DPad => "D-pad",
    DPadOrStick => "D-pad or left stick",
    ArrowKeys => "Arrow keys",
    Pointing => "Pointing at an item",
    /// A button, and the button held instead.
    OrHold => "{}, or hold {}",
    EnterOrSpace => "Enter, or Space outside text entry",
    EscOrBackspace => "Esc, or Backspace outside text entry",
    SearchKeys => "F3, or just type",
    LeftButton => "Left mouse button",
    /// The ways back with the mouse; the Back button is the arrow at the top left (`ux.md` 2.13).
    MouseBack => "Right mouse button, the mouse's back button, or the arrow at the top left",
    Wheel => "Wheel",
    /// An item of the top bar.
    InTopBar => "{} in the top bar",
    /// The quit key, and the key of the emulator's menu.
    QuitKeysHelp => "{}, or {} then Quit",
    // First start (`ux.md` 2.10).
    Welcome => "Welcome to {}",
    TwoThings => "Two things are needed: Amiga ROMs and games.",
    AmigaRoms => "Amiga ROMs",
    RomsMissing => "No Kickstart ROM found in your folders or on a USB stick.",
    /// Where ROMs were found: a drive, after "found".
    OnDrive => "on {}",
    /// Where ROMs were found: a folder, after "found".
    InFolder => "in {}",
    GamesOnDrives => "Games on your drives",
    /// A drive and the games found so far.
    StillScanning => "{}: {} so far, still scanning …",
    OneDrive => "1 drive",
    Drives => "{} drives",
    /// Games, drives and drives being scanned: "12 games on 3 drives so far · scanning 2 drives".
    DrivesScanning => "{} on {} so far · scanning {}",
    /// "1,204 games on 3 drives".
    GamesOn => "{} on {}",
    InsertStick => "Insert a USB stick with Amiga games",
    // Folders and sticks on a desktop (`ux.md` 2.10).
    WhereGames => "Where are your Amiga games?",
    WhereGamesText => "Games are looked for only in the folders and on the USB sticks you choose.",
    GameFoldersCard => "Game folders",
    NoGameFolder => "No folder chosen yet",
    WhereRoms => "Where are your Kickstart ROMs?",
    ChooseFolder => "Choose folder …",
    AddFolder => "Add folder",
    /// The ROM folder, once ROMs were found.
    ChangeFolder => "Change …",
    /// The look for ROMs below the game folders.
    LookingInFolders => "Looking for ROMs in your game folders …",
    OneFolder => "1 folder",
    FolderCount => "{} folders",
    OneStick => "1 stick",
    Sticks => "{} sticks",
    /// Games in folders and sticks: "176 games in 2 folders and 1 stick".
    FoundIn => "{} in {}",
    FoundInSoFar => "{} in {} so far · scanning",
    /// The path entry when the system has no folder dialog.
    TypeFolder => "The folder's path, typed on the keyboard; ~ is your home folder.",
    /// A typed path.
    FolderMissing => "There is no folder at {}",
    /// A stick without ARL's marker on a desktop.
    StickOffered => "{} is left untouched",
    /// ARL's settings or session file.
    NotSaved => "{} could not be saved. Is its folder writable?",
    /// The toast's action, and the row in Settings.
    LookForGames => "Look for games on {}",
    AllSticks => "Look for games on all USB sticks",
    RomFolder => "Folder with Kickstart ROMs",
    RemoveRomFolder => "Stop using the ROM folder",
    NoFolder => "None",
    Remove => "Remove",
    OnlineGamesCard => "Online games",
    /// The online sources by name.
    OnlineGamesFrom => "Free and licensed games from {} …",
    OnlineSites => "Free and licensed games from sites that allow it",
    StartBrowsing => "Start browsing",
    BrowseNow => "You can browse now. ROMs are needed to play.",
    // The first time online games are shown (`ux.md` 2.3).
    // Empty states (`ux.md` 2.10).
    Unreachable => "Can't reach the online sources",
    UnreachableText => "Your own games are still here",
    ShowLocalOnly => "Show local only",
    // Online games and downloads (`ux.md` 2.6 and 3).
    DownloadAndPlay => "Download and play",
    RetryDownload => "Retry download",
    /// With the percent done.
    DownloadingAt => "Downloading · {}",
    DownloadQueued => "Waiting to download …",
    DownloadChecking => "Checking …",
    DownloadAdding => "Adding …",
    DownloadFailed => "Download failed",
    /// The source and the size, or "offline".
    OnlineFacts => "Online · {} · {}",
    /// An online copy whose size its source does not name.
    OnlineFrom => "Online · {}",
    Kilobytes => "{} KB",
    SavedTo => "will be saved to {}",
    BytesOf => "{} of {}",
    FromSource => "from {}",
    ToTarget => "to {}",
    ReasonNoNetwork => "There is no internet connection.",
    ReasonNotAnswering => "The source does not answer.",
    ReasonFileGone => "The file is no longer there.",
    /// The size needed and the free space.
    ReasonTargetFull => "The stick is full: it needs {}, {} are free.",
    /// The size of the file; FAT holds files under 4 GB.
    ReasonTooLarge => "A file of {} is too large for the stick's file system.",
    ReasonTargetRemoved => "The stick was removed.",
    ReasonFileDamaged => "The file is damaged.",
    ReasonReadOnly => "The stick is read-only.",
    DownloadReady => "{} is ready",
    DownloadFailedTitle => "{} could not be downloaded",
    /// The title and the reason.
    DownloadFailedToast => "{} could not be downloaded. {}",
    ChooseTargetTitle => "Where should downloads go?",
    ChooseTargetText => "Downloaded games are saved on the drive chosen here. Settings › Library › Save downloads to changes it.",
    DeleteDownloadedFiles => "Delete downloaded files",
    CancelDownload => "Cancel download",
    RemoveFailedDownload => "Remove failed download",
    // The details page in full (`ux.md` 2.5).
    PreviousNextGame => "Previous / next game",
    /// The rating and one vote.
    OneRating => "{} · 1 rating",
    /// The rating and the votes.
    Ratings => "{} · {} ratings",
    Manual => "Manual",
    NotSure => "Not sure which game this is",
    ScreenshotsAndImages => "Screenshots and images",
    Videos => "Videos",
    DisksAndSettings => "Disks and settings",
    RatingsAndReviews => "Ratings and reviews",
    ManualAndInstructions => "Manual and instructions",
    /// A rating of one source and its votes.
    Votes => "{} · {} votes",
    ManualKind => "Manual",
    InstructionsKind => "Instructions",
    ReadmeKind => "Readme",
    OnePage => "1 page",
    PageCount => "{} pages",
    OnThisDrive => "Text on the drive",
    OnTheWeb => "On the web",
    /// The number of a disk and its file.
    DiskLine => "Disk {} · {}",
    DiskSwap => "The other disks wait in the disk swapper",
    AboutDeveloper => "Developer: {}",
    AboutPublisher => "Publisher: {}",
    AboutYear => "Year: {}",
    AboutGenres => "Genres: {}",
    AboutPlayers => "Players: {}",
    AboutLanguages => "Languages: {}",
    AboutLicence => "Licence: {}",
    /// The sources of the game's info.
    InfoFrom => "Info from {}",
    /// Under a description with a licence: its source and the licence.
    DescriptionFrom => "From {}, {}",
    RefetchShort => "Refetch info",
    PdfManual => "This manual is a PDF file, which can't be shown here. It is on the drive:",
    // Emulator settings of a game (`ux.md` 2.5).
    Chipset => "Chipset",
    KickstartSetting => "Kickstart",
    Processor => "Processor",
    ProcessorSpeed => "Processor speed",
    Jit => "JIT",
    ChipMemory => "Chip memory",
    SlowMemory => "Slow memory",
    FastMemory => "Fast memory",
    Memory => "Memory",
    Display => "Display",
    FastFloppy => "Fast disk loading",
    RunsFromHardDrive => "Runs from hard drive",
    Port1 => "Port 1",
    Port2 => "Port 2",
    RealSpeed => "Real speed",
    Fastest => "As fast as possible",
    Yes => "Yes",
    No => "No",
    NoDevice => "Nothing",
    Installable => "Installable",
    /// Memory of a kind, as part of a line.
    ChipPart => "{} chip",
    SlowPart => "{} slow",
    FastPart => "{} fast",
    OriginUser => "your setting",
    OriginDatabase => "game database",
    OriginGuessed => "guessed",
    OriginDefault => "default",
    ResetToAutomatic => "Reset to automatic",
    // Versions, the game chooser, link cards, viewer, reader, controls (`ux.md` 2.5).
    Versions => "Versions",
    WhichGame => "Which game is this?",
    /// The title the game has now.
    ShownAs => "Shown as {}",
    LookingForGames => "Looking for games …",
    NoSimilarGames => "No similar games found",
    NoneOfThese => "None of these",
    ScanToOpen => "Scan the code with a phone to open the page.",
    OpenInBrowser => "Open in browser",
    PixelExact => "Pixel exact",
    /// The page shown and the pages.
    PageOf => "Page {} of {}",
    ControlsDefault => "Joystick in port 2: the D-pad moves, A fires",
    NoControlsKnown => "No controls known for this game",
    // Refetching info from the Menu (`ux.md` 2.8).
    /// The games of the view.
    ThisView => "This view ({})",
    /// The games.
    RefetchTitle => "Refetch info for {}?",
    /// The time it takes.
    RefetchText => "This takes about {}; the sources are asked slowly on purpose.",
    OneMinute => "1 minute",
    Minutes => "{} minutes",
    Seconds => "{} seconds",
    Refetch => "Refetch",
    // What a stick is prepared for, whether a place was scanned (`ux.md` 2.14).
    PreparedBoth => "Prepared for the THEA1200: ARL and Carousel",
    PreparedArl => "Prepared for the THEA1200: ARL",
    PreparedCarousel => "Prepared for the THEA1200: Carousel",
    NotPrepared => "Not prepared for the THEA1200",
    PreparationNotFinished => "Preparation not finished",
    BeingPrepared => "Being prepared · {}",
    LeftUntouched => "Left untouched so far",
    CantBePrepared => "Read-only: can't be prepared",
    NeverScanned => "Never scanned",
    WaitingToBeScanned => "Waiting to be scanned",
    ScanningNow => "Scanning",
    /// When, then the games.
    ScannedAt => "Scanned {}",
    /// The games found so far.
    ScanNotFinished => "Scan not finished · {} so far",
    JustNow => "just now",
    MinutesAgo => "{} min ago",
    TodayAt => "today {}",
    YesterdayAt => "yesterday {}",
    DaysAgo => "{} days ago",
    // Progress (`ux.md` 2.15).
    JobLook => "Looking at {}",
    StageListing => "Listing files · {} so far",
    StageReading => "Reading {} of {} game files",
    StageReadingStick => "Reading the stick",
    StageChecking => "Checking {} of {} games",
    StageWhdload => "Getting WHDLoad",
    StageInstalls => "Getting WHDLoad installs, file {} of {}",
    StageCopying => "Copying {} of {} games",
    StageConverting => "Converting {} of {} games",
    StageDrawing => "Drawing {} of {} covers",
    StageLists => "Writing the game lists",
    StageArl => "Copying ARL to the stick",
    StageWorkbench => "Adding ARL to the Workbench's start",
    StageFinishing => "Finishing: the stick stores the last files",
    SoFar => "{} so far",
    WorkingOutLeft => "working out the time left",
    UnderAMinuteLeft => "less than a minute left",
    MinutesLeft => "about {} min left",
    HoursLeft => "about {} h left",
    HoursMinutesLeft => "about {} h {} min left",
    Took => "took {}",
    // The summary and result of a preparation (`ux.md` 2.16).
    /// Games for the stick: to copy, to convert, already there.
    GamesForStick => "{} for the stick: {} to copy, {} to convert, {} already there.",
    /// Copied, converted, already there.
    CopiedConverted => "{} copied, {} converted, {} were already there.",
    PerTarget => "ARL on the THEA1200: {}. THEA1200 Carousel: {}.",
    CarouselOnlyCount => "Carousel only: {} ARL can't start yet",
    LeftOut => "Left out: {} can't start on the THEA1200",
    StartsByItself => "ARL starts by itself when the THEA1200 starts in Workbench mode.",
    BootModeBoth => "Workbench mode shows ARL, Carousel mode the THEA1200 Carousel: Options › Device options › Boot mode on the THEA1200.",
    BootModeArl => "ARL shows in Workbench mode: Options › Device options › Boot mode on the THEA1200.",
    BootModeCarousel => "The THEA1200 Carousel lists the games in Carousel mode.",
    OneStepLeft => "One step is left, once:",
    StepSwitchToWorkbench => "1. Put the stick into the THEA1200 and choose Options › Switch to Workbench mode. The THEA1200 puts its Workbench onto the stick.",
    StepPrepareAgain => "2. Bring the stick back and prepare it again. That is quick, and from then on ARL starts by itself.",
    OneStepLeftOnThea => "One step is left, once, on the THEA1200:",
    StepStartWorkbench => "1. Start it in Workbench mode with the stick in.",
    StepTypeInstall => "2. Open the Shell (System › System › Shell), type  execute DH2:ARL/install  and press Return.",
    NotReady => "{} is not ready",
    /// The stick, then why.
    NotReadyBecause => "{} is not ready: {}",
    StickRemoved => "the stick was removed",
    StickReadOnly => "the stick is read-only",
    FileNotWritten => "a file could not be written",
    ReasonFloppies => "Floppy games without a WHDLoad install",
    ReasonOwnLoader => "Floppy games with their own loader: the Carousel starts them",
    ReasonRawDic => "Floppy games whose WHDLoad install needs a RawDIC image",
    ReasonInstallMethod => "Floppy games whose WHDLoad install takes its data another way",
    ReasonTooFewDisks => "Floppy games with fewer disks than their WHDLoad install",
    ReasonDisksDiffer => "Floppy games whose disk images don't fit their WHDLoad install",
    ReasonDisksOnStick => "Floppy games whose disk images are on the stick already",
    ReasonCopyProtected => "Copy-protected disk images without a WHDLoad install",
    ReasonCd => "CD games without a WHDLoad install",
    ReasonHardFile => "Hard files",
    ReasonWhdloadPacking => "WHDLoad installs packed as LZX, or as a drawer inside another archive",
    ReasonKickstart => "Kickstart {} is not among the THEA1200's own Kickstarts",
    ReasonAnyKickstart => "Their Kickstart is not among the THEA1200's own Kickstarts",
    ReasonNoKickstarts => "The THEA1200's own Kickstarts are not on the stick",
    ReasonFailed => "Did not start on the THEA1200 last time",
    ReasonOnline => "Online games that are not downloaded",
    ReasonImage => "Disk image formats the THEA1200 can't load",
    ReasonEncrypted => "Encrypted DMS files",
    ReasonFilesTooLarge => "Files that are too large",
    ReasonUnreadable => "Files that can't be read",
    ReasonTooMany => "Past the 16,000 games a stick holds",
    // The terminal tool `arl prepare-stick` (`ux.md` 2.17).
    UsbSticks => "USB sticks",
    /// Free space of a stick.
    SizeFree => "{} free",
    GameFolders => "Game folders",
    WhichStick => "Prepare which stick? Type its number and press Enter (Enter alone quits):",
    TypeNumber => "Type a number from 1 to {}.",
    NothingPrepared => "Nothing prepared.",
    GiveStick => "Give the stick with --stick <mount point>.",
    NoStickFound => "No USB stick found.",
    PlugInOrGive => "Plug in a USB stick and run this again, or give its folder: arl prepare-stick --stick <mount point>",
    NoStickDetection => "ARL can't find USB sticks on this system yet.",
    GiveFolder => "Give its folder: arl prepare-stick --stick <mount point>",
    NotStickRoot => "{} is not the root folder of a plugged-in stick.",
    /// A scan's source, its games and how many are new.
    ScanResult => "{}: {}, {} new",
    NoGameFolderYet => "No game folder is chosen yet. Start ARL and choose where your games are.",
    NoGameStarts => "None of your games can start on the THEA1200.",
    StoppedNotReady => "Stopped. {} is not ready for the THEA1200: prepare it again.",
    GamesBehindReasons => "The games behind each reason: {}",
    EjectBefore => "Eject {} before you pull it out.",
    // The window's prepare flow (`ux.md` 2.9, 2.14, 2.16).
    /// Settings › Library › Game folders: sticks the user has not chosen.
    UnusedSticks => "USB sticks plugged in, not used",
    PlugInStick => "Plug in a USB stick to prepare it for the THEA1200",
    /// The only sticks are read-only; the first by name.
    OnlyReadOnlySticks => "{} is read-only. Plug in a USB stick to prepare it for the THEA1200",
    PrepareElsewhere => "Sticks can be prepared with ARL on Linux or a Raspberry Pi for now",
    /// The free space of a stick.
    FreeSpace => "{} free",
    OnlyThisStick => "ARL reads and writes only the stick you choose here. Its games are not added to your library.",
    TargetBothShort => "Both",
    TargetBothLine => "ARL in Workbench mode, the Carousel in Carousel mode. Every game is on the stick once.",
    TargetArlLine => "ARL starts with the Workbench and shows your games with their covers.",
    TargetCarouselLine => "The THEA1200's own menu lists the games.",
    FloppiesTitle => "Floppy games for ARL",
    FloppiesDos => "AmigaDOS disks",
    FloppiesDosLine => "Disks with an AmigaDOS file system. They come back to ARL with F10 more often.",
    FloppiesAll => "All disks",
    FloppiesAllLine => "Also disks with their own loader. More start, fewer come back with F10.",
    PrepNoCarouselPackage => "The THEA1200 WHDLoad package is not on the stick; the Carousel needs it for WHDLoad games.",
    PrepNoWorkbench => "This stick has no THEA1200 Workbench yet. One step on the THEA1200 will be left.",
    PrepNoStartEntry => "ARL can't add itself to this stick's Workbench. One step on the THEA1200 will be left.",
    PreparingTitle => "Preparing {}",
    GoOnUsing => "You can go on using ARL. Leave the stick in.",
    Stop => "Stop",
    StopTitle => "Stop preparing {}?",
    StopText => "It will not be ready for the THEA1200 until it is prepared again. Games already copied stay on it.",
    KeepGoing => "Keep going",
    PulledTitle => "{} was removed while it was being prepared",
    PulledText => "It is not ready for the THEA1200. Plug it in and prepare it again.",
    EjectNamed => "Eject {}",
    LeftOutTitle => "Left out",
    // Short forms of the scan state (`ux.md` 2.14).
    NeverScannedShort => "never scanned",
    /// With the percentage.
    ScanningShort => "scanning · {}",
    /// The games so far.
    ScanNotFinishedShort => "{} · scan not finished",
    NotPluggedIn => "Not plugged in",
    /// A stick in use that is out, and when it was last scanned: "Not plugged in · scanned 3 days ago".
    NotPluggedInScanned => "Not plugged in · scanned {}",
    /// More scans after the one named.
    MoreToScan => "{} more to scan",
    /// A preparation waits for the scan of its stick.
    WaitingForScan => "waiting – {} is being scanned",
}

/// The text table of the chosen language.
pub struct Texts {
    language: Language,
}

impl Texts {
    /// The table for `language`; words it lacks are in English.
    pub fn new(language: Language) -> Texts {
        Texts { language }
    }

    pub fn language(&self) -> Language {
        self.language
    }

    /// The text of a word. English is the only table so far.
    pub fn get(&self, word: Word) -> &'static str {
        word.english()
    }

    /// The name of a source: a stick's label, an online source's name, the user's game folder by
    /// its own name, or "Your folders" for several.
    pub fn source(&self, source: &Source) -> String {
        match (source.kind(), &*source.name()) {
            (SourceKind::Device, "") => self.get(Word::YourFolders).into(),
            (_, name) => name.into(),
        }
    }

    /// A folder as the UI shows it, inside the home folder as "~/…".
    pub fn path(path: &Path) -> String {
        let home = std::env::home_dir().filter(|home| home.parent().is_some());
        match home.and_then(|home| path.strip_prefix(home).ok()) {
            Some(inside) if inside.as_os_str().is_empty() => "~".into(),
            Some(inside) => Path::new("~").join(inside).display().to_string(),
            None => path.display().to_string(),
        }
    }

    /// "a", "a and b", "a, b and c".
    pub fn and_list(&self, items: &[String]) -> String {
        match items.split_last() {
            Some((last, rest)) if !rest.is_empty() => {
                self.fill(Word::Both, &[&rest.join(", "), last])
            }
            _ => items.concat(),
        }
    }

    /// The Kickstart ROMs as one short text, each version once with the models of its ROMs:
    /// "Kickstart 1.3 (A500) and 3.1 (A1200)"; without the models when that is long, and cut off
    /// when it is still long. Extended ROMs are left out.
    pub fn kickstarts(&self, roms: &[Rc<KickstartRom>]) -> String {
        const LONG: usize = 48;
        let mut versions: Vec<(KickstartVersion, Vec<AmigaModel>)> = Vec::new();
        for rom in roms
            .iter()
            .filter(|rom| rom.identity.role != RomRole::Extended)
        {
            let (version, model) = (rom.identity.kickstart.version, rom.identity.models.first());
            match versions.iter_mut().find(|(known, _)| *known == version) {
                Some((_, models)) => models.extend(model.filter(|model| !models.contains(model))),
                None => versions.push((version, model.into_iter().copied().collect())),
            }
        }
        versions.sort_by_key(|(version, _)| *version);
        for (_, models) in &mut versions {
            models.sort_by_key(|model| *model as u8);
        }
        let items = |with_models: bool| -> Vec<String> {
            (versions.iter())
                .map(|(version, models)| match (with_models, models.as_slice()) {
                    (true, [_, ..]) => {
                        let names: Vec<&str> = models.iter().map(|model| model.name()).collect();
                        self.fill(Word::VersionFor, &[version.name(), &names.join(", ")])
                    }
                    _ => version.name().to_string(),
                })
                .collect()
        };
        let mut list = self.and_list(&items(true));
        if list.chars().count() > LONG {
            list = self.and_list(&items(false));
        }
        if list.chars().count() > LONG {
            let mut items = items(false);
            while items.len() > 1 && items.join(", ").chars().count() > LONG - 2 {
                items.pop();
            }
            list = format!("{} …", items.join(", "));
        }
        self.fill(Word::Kickstart, &[&list])
    }

    /// The text of a word with its `{}` filled by `values` in order.
    pub fn fill(&self, word: Word, values: &[&str]) -> String {
        let mut text = String::new();
        let mut values = values.iter();
        let mut parts = self.get(word).split("{}");
        text.push_str(parts.next().unwrap_or_default());
        for part in parts {
            text.push_str(values.next().copied().unwrap_or_default());
            text.push_str(part);
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use arl_model::SourceId;

    use super::*;

    #[test]
    fn the_users_folders_are_named_by_folder_and_path() {
        let texts = Texts::new(Language(*b"en"));
        let device = Source::new(SourceId::Device, SourceKind::Device, "".into(), None, None);
        assert_eq!(texts.source(&device), "Your folders");
        device.set_name("Amiga games".into());
        assert_eq!(texts.source(&device), "Amiga games");
        if let Some(home) = std::env::home_dir().filter(|home| home.parent().is_some()) {
            let folder = home.join("Games").join("Amiga");
            assert_eq!(
                Texts::path(&folder),
                format!("~{}Games{0}Amiga", std::path::MAIN_SEPARATOR)
            );
        }
        assert_eq!(Texts::path(Path::new("/media/GAMES-1")), "/media/GAMES-1");
    }

    #[test]
    fn kickstarts_are_named_by_version_and_model_and_kept_short() {
        use std::sync::Arc;

        use arl_model::{Kickstart, RomIdentity};
        let rom = |version, models: &[AmigaModel], role| {
            Rc::new(KickstartRom {
                identity: RomIdentity {
                    kickstart: Kickstart {
                        version,
                        revision: (0, 0),
                    },
                    models: models.to_vec(),
                    role,
                    crc32: 0,
                    sha1: [0; 20],
                },
                source: SourceId::Device,
                path: Arc::from(Path::new("/roms/kick.rom")),
                encoded: false,
                from_thea1200: false,
            })
        };
        use AmigaModel::{A500, A1200, Cd32};
        use KickstartVersion::*;
        let texts = Texts::new(Language(*b"en"));
        let few = [
            rom(V3_1, &[A1200], RomRole::Kickstart),
            rom(V1_3, &[A500], RomRole::Kickstart),
            rom(V3_1, &[Cd32], RomRole::Extended),
        ];
        assert_eq!(
            texts.kickstarts(&few),
            "Kickstart 1.3 (A500) and 3.1 (A1200)"
        );
        let many: Vec<_> = [V1_0, V1_1, V1_2, V1_3, V1_4, V2_04, V2_05, V3_0, V3_1, V3X]
            .into_iter()
            .chain([V3_1_4, V3_2, V3_2, V3_1_4])
            .map(|version| rom(version, &[A1200], RomRole::Kickstart))
            .collect();
        let text = texts.kickstarts(&many);
        assert!(
            text.starts_with("Kickstart 1.0, 1.1, ") && text.ends_with(" …"),
            "{text}"
        );
        assert!(
            !text.contains("A1200") && text.chars().count() < 70,
            "{text}"
        );
    }

    #[test]
    fn no_text_is_all_caps_or_asks_to_click() {
        let texts = Texts::new(Language(*b"en"));
        for &word in Word::ALL {
            let text = texts.get(word);
            assert!(!text.is_empty(), "{word:?}");
            // The genre "Point-and-click" names a kind of game, not something to click.
            let text = text.replace("Point-and-click", "");
            assert!(!text.to_lowercase().contains("click"), "{word:?}: {text}");
            // Abbreviations (OK, ROM, AGA) are short; anything longer has lower-case letters.
            for part in text.split_whitespace() {
                let letters = part.chars().filter(|c| c.is_alphabetic()).count();
                assert!(
                    letters <= 4 || part.chars().any(char::is_lowercase),
                    "{word:?}: {text}"
                );
            }
        }
    }

    #[test]
    fn fill_puts_values_in_order() {
        let texts = Texts::new(Language(*b"de"));
        assert_eq!(texts.fill(Word::Games, &["1,204"]), "1,204 games");
        assert!(texts.fill(Word::Games, &[]).contains("games"));
        assert_eq!(texts.fill(Word::Play, &["x"]), "Play");
    }
}
