use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use arl_core::{
    App, Environment, JobKind, JobSpec, JobSubject, Lane, Priority, Startup, Task, TaskContext,
};
use arl_model::{
    ControlDevice, Cover, Entry, EntryId, FileRef, Game, GameId, GameKey, GameRow, GenreId,
    HardFile, Kind, Library, MatchState, Media, MetadataState, ParsedName, RelPath, SortOrder,
    Source, SourceId, SourceKind, StickId, Timestamp, TitleKey, TreeId, VariantId, VariantRow,
    Year,
};

use arl_observable::List;

use super::*;
use crate::screen::library::LibraryScreen;
use crate::screen::{Navigator, Overlay, Transition};
use crate::texture::tests::Folder;
use crate::widget::index_bar::{IndexBar, JumpRequest};
use crate::{Ending, HeadlessDisplay, Ui};

fn stick() -> SourceId {
    SourceId::Stick(StickId([1; 16]))
}

/// A game on the stick with one copy; `set` fills in what the test needs.
fn add(library: &Library, id: u32, title: &str, set: impl FnOnce(&mut GameRow)) -> Rc<Game> {
    let file = FileRef {
        source: stick(),
        path: RelPath::new(&format!("Games/{title}.hdf")),
        inner: Vec::new(),
        size: 1 << 20,
        mtime: Timestamp(1_700_000_000),
    };
    let variant = VariantRow {
        id: VariantId(id),
        source: stick(),
        folder: file.path.parent(),
        media: Media::HardFile(HardFile {
            file,
            partitioned: false,
        }),
        name: ParsedName::default(),
        languages: Arc::from([]),
        licence: None,
        hashes_known: false,
        embedded_ids: Vec::new(),
        settings: Vec::new(),
    };
    let mut game = GameRow {
        id: GameId(id),
        key: GameKey::Title {
            key: TitleKey::of(title),
            year: None,
            kind: Kind::Game,
        },
        title: title.into(),
        sort_title: title.to_lowercase().into(),
        kind: Kind::Game,
        year: None,
        genre: None,
        genres: Arc::from([]),
        publisher: None,
        developer: None,
        players: None,
        models: Arc::from([]),
        controls: Arc::from([]),
        languages: Arc::from([]),
        formats: Arc::from([]),
        rating: None,
        has_manual: false,
        cover: Cover::default(),
        favourite: false,
        last_played: None,
        play_count: 0,
        added: Timestamp(1_700_000_000),
        metadata_state: MetadataState::Never,
        match_state: MatchState::Unknown,
        chosen: None,
    };
    set(&mut game);
    library.add(variant, game).0
}

/// The entry id of a game: the kind (1) in the top bits, then the game id (K.28).
fn game_entry(id: u32) -> EntryId {
    EntryId(1 << 60 | u64::from(id))
}

/// Six games in four sections of the titles, two with years and genres, one with a joystick.
fn six_games(app: &App) {
    let library = app.library();
    add(library, 1, "Alien Breed", |game| {
        game.year = Some(Year(1991));
        game.genre = Some(GenreId("shooter/top-down".into()));
        game.controls = Arc::from([ControlDevice::Joystick]);
    });
    add(library, 2, "Another World", |game| {
        game.year = Some(Year(1989));
    });
    add(library, 3, "Barbarian", |_| {});
    add(library, 4, "Cannon Fodder", |game| {
        game.year = Some(Year(1993));
        game.genre = Some(GenreId("strategy/tactics".into()));
    });
    add(library, 5, "Chaos Engine", |game| {
        game.year = Some(Year(1993));
    });
    add(library, 6, "Zool", |game| {
        game.year = Some(Year(1992));
    });
}

/// The library on a headless display with the navigator, driven like the main loop drives it.
struct Bench {
    ui: Ui,
    navigator: Navigator,
    _folder: Folder,
}

impl Bench {
    /// Waits for the database; `prepare` runs before the library screen is made.
    fn new(name: &str, prepare: impl FnOnce(&App)) -> Bench {
        let folder = Folder::new(name);
        let environment = Environment::for_tests(&folder.0);
        let app = App::new(environment.clone());
        let display = Box::new(HeadlessDisplay::new(1920, 1080));
        let mut ui = Ui::new(app.clone(), display, &environment).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.startup().get() != Startup::Ready {
            assert!(Instant::now() < deadline, "the database did not open");
            app.wait(Some(Duration::from_millis(10)));
            app.pump(Duration::from_millis(50));
        }
        prepare(&app);
        app.pump(Duration::from_millis(50));
        let library = LibraryScreen::new(&mut ui);
        let navigator = Navigator::new(&mut ui, Box::new(library), |_, _| Transition::Pass);
        let mut bench = Bench {
            ui,
            navigator,
            _folder: folder,
        };
        bench.pass();
        bench
    }

    /// One pass of the loop: worker results and the end of the turn, then screens and overlays
    /// apply them.
    fn pass(&mut self) {
        self.ui.app().pump(Duration::from_millis(50));
        self.navigator.update(&mut self.ui, Instant::now());
    }

    fn act(&mut self, action: Action) {
        self.navigator.act(&action, &mut self.ui);
        self.pass();
    }

    fn app(&self) -> Rc<App> {
        self.ui.app().clone()
    }

    /// The entry the library has focused, as it tells the session once the focus rests.
    fn focused(&self) -> Option<EntryId> {
        self.ui.app().session().focused().map(|(id, _)| id)
    }

    /// The titles of the games in the grid.
    fn titles(&self) -> Vec<String> {
        let view = self.ui.app().browser().view().get();
        (view.entries().snapshot().iter())
            .filter_map(|entry| match entry {
                Entry::Game(game) => Some(game.title().to_string()),
                _ => None,
            })
            .collect()
    }

    fn hint(&self, action: Action) -> Option<&str> {
        (self.navigator.hints().iter())
            .find(|hint| hint.action == action)
            .map(|hint| hint.label)
    }

    /// Lets a panel used outside the navigator apply what it recorded.
    fn update(&mut self, overlay: &mut dyn Overlay) {
        self.pass();
        overlay.update(&mut self.ui);
    }

    /// Focuses the row with `text` and presses A.
    fn choose(&mut self, overlay: &mut impl Chooses, text: &str) -> Transition {
        overlay.focus_row(&mut self.ui, text);
        let transition = overlay.act(&Action::Accept, &mut self.ui);
        self.update(overlay);
        transition
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        self.ui.app().shutdown();
    }
}

/// A panel whose rows a test can focus by their text.
trait Chooses: Overlay {
    fn focus_row(&mut self, ui: &mut Ui, text: &str);
    fn rows(&self) -> Vec<(String, String, bool)>;

    fn texts(&self) -> Vec<String> {
        self.rows().into_iter().map(|(text, ..)| text).collect()
    }

    fn row(&self, text: &str) -> Option<(String, String, bool)> {
        (self.rows().into_iter()).find(|(row, ..)| row.trim_start_matches('\u{2007}') == text)
    }
}

macro_rules! chooses {
    ($($panel:ty),*) => {$(
        impl Chooses for $panel {
            fn focus_row(&mut self, ui: &mut Ui, text: &str) {
                <$panel>::focus_row(self, ui, text)
            }

            fn rows(&self) -> Vec<(String, String, bool)> {
                <$panel>::rows(self)
            }
        }
    )*};
}

chooses!(ViewPanel, MenuPanel, ActivityPanel);

#[test]
fn l_and_r_jump_to_the_sections_of_the_index() {
    let mut bench = Bench::new("panels-jump", six_games);
    assert_eq!(bench.hint(Action::NextSection), Some("Jump"));
    // A, B, C, Z: from the first game to Barbarian, Cannon Fodder, Zool, and no further.
    assert_eq!(bench.focused(), Some(game_entry(1)));
    bench.act(Action::NextSection);
    assert_eq!(bench.focused(), Some(game_entry(3)));
    bench.act(Action::NextSection);
    assert_eq!(bench.focused(), Some(game_entry(4)));
    bench.act(Action::NextSection);
    assert_eq!(bench.focused(), Some(game_entry(6)));
    bench.act(Action::NextSection);
    assert_eq!(bench.focused(), Some(game_entry(6)));
    // L from the middle of a section goes to the section before.
    bench.act(Action::PreviousSection);
    bench.act(Action::Right);
    assert_eq!(bench.focused(), Some(game_entry(5)));
    bench.act(Action::PreviousSection);
    assert_eq!(bench.focused(), Some(game_entry(3)));
    // Without an index for the order, L and R do nothing and have no hint.
    bench.app().browser().set_sort(SortOrder::MostPlayed);
    bench.pass();
    assert_eq!(bench.hint(Action::NextSection), None);
    let focused = bench.focused();
    bench.act(Action::NextSection);
    assert_eq!(bench.focused(), focused);
}

#[test]
fn the_index_finds_the_next_and_the_previous_section() {
    use arl_model::{Section, SectionLabel};
    let sections = [0, 3, 7].map(|first| Section {
        label: SectionLabel::Letter('A'),
        first,
    });
    // Before the first section (category tiles), R goes to the first; L stays.
    assert_eq!(IndexBar::target(&sections, Some(0), true), Some(1));
    assert_eq!(IndexBar::target(&sections[1..], Some(1), true), Some(0));
    assert_eq!(IndexBar::target(&sections[1..], Some(1), false), None);
    assert_eq!(IndexBar::target(&sections, Some(5), false), Some(0));
    assert_eq!(IndexBar::target(&sections, Some(9), true), None);
    assert_eq!(IndexBar::target(&[], Some(0), true), None);
    assert_eq!(IndexBar::target(&sections, None, true), Some(0));
}

#[test]
fn x_and_menu_open_their_panels_and_home_goes_to_the_tabs() {
    let mut bench = Bench::new("panels-open", six_games);
    for (action, hint) in [(Action::View, "View"), (Action::Menu, "Menu")] {
        assert_eq!(bench.hint(action), Some(hint));
        bench.act(action);
        assert_eq!(bench.navigator.overlays(), 1, "{action:?} opens a panel");
        bench.act(action);
        assert_eq!(bench.navigator.overlays(), 0, "{action:?} closes it");
    }
    // Left at the first column opens nothing.
    bench.act(Action::Left);
    assert_eq!(bench.navigator.overlays(), 0);
    // HOME goes to the tab of the current tree, All games; HOME there goes back to the grid.
    assert_eq!(bench.hint(Action::Home), Some("Browse by"));
    bench.act(Action::Home);
    assert_eq!(bench.hint(Action::Back), Some("To the games"));
    bench.act(Action::Home);
    assert_eq!(bench.hint(Action::Accept), Some("Details"));
    // B at the top level of a tree goes to the tabs too. Right of All games is Browse by: the View
    // panel with the trees that have no tab as its only level.
    bench.act(Action::Back);
    bench.act(Action::Right);
    bench.act(Action::Accept);
    assert_eq!(bench.navigator.overlays(), 1);
    assert_eq!(bench.hint(Action::Back), Some("Close"));
    bench.act(Action::Back);
    assert_eq!(bench.navigator.overlays(), 0, "B closes it at once");
    assert_eq!(
        bench.hint(Action::Accept),
        Some("Open"),
        "the focus is on the tab"
    );
    // A tree chosen there shows at its top level with the focus on its first tile.
    bench.act(Action::Accept);
    bench.act(Action::Accept);
    assert_eq!(bench.navigator.overlays(), 0);
    let path = bench.app().browser().path();
    assert_eq!(
        path[0].name(),
        arl_model::CategoryName::Tree(TreeId::RecentlyAdded)
    );
    assert_eq!(bench.hint(Action::Accept), Some("Details"));
}

#[test]
fn browse_by_lists_the_trees_with_games() {
    let mut bench = Bench::new("panels-browse-by", six_games);
    // In View, Browse by comes first and names the current tree; its list has every tree with
    // games, the current one first in focus.
    let mut view = ViewPanel::new(&mut bench.ui, JumpRequest::new());
    view.enter(&mut bench.ui);
    assert_eq!(view.texts()[0], "Browse by");
    assert_eq!(view.row("Browse by").unwrap().1, "All games");
    let order = view.texts();
    let at = |row: &str| order.iter().position(|text| text == row).unwrap();
    assert!(at("Sort by") < at("Sources") && at("Sources") < at("Genre"));
    bench.choose(&mut view, "Browse by");
    let trees = view.texts();
    for tree in ["All games", "Recently added", "Genres", "Years"] {
        assert!(trees.iter().any(|row| row == tree), "{tree} in {trees:?}");
    }
    for tree in ["Favourites", "Recently played", "Players", "Publishers"] {
        assert!(!trees.iter().any(|row| row == tree), "{tree} in {trees:?}");
    }
    assert!(matches!(
        bench.choose(&mut view, "Genres"),
        Transition::Close
    ));
    let path = bench.app().browser().path();
    assert_eq!(
        path[0].name(),
        arl_model::CategoryName::Tree(TreeId::Genres)
    );
    // From the top bar: only the trees without a tab.
    let tabs = vec![TreeId::All, TreeId::Genres, TreeId::Folders];
    let browse = ViewPanel::browse_by(&mut bench.ui, JumpRequest::new(), tabs);
    let trees = browse.texts();
    assert!(trees.iter().any(|row| row == "Years"), "{trees:?}");
    assert!(
        !trees
            .iter()
            .any(|row| row == "Genres" || row == "All games")
    );
}

#[test]
fn a_tick_changes_the_view() {
    let mut bench = Bench::new("panels-tick", six_games);
    let mut panel = ViewPanel::new(&mut bench.ui, JumpRequest::new());
    panel.enter(&mut bench.ui);
    assert_eq!(panel.row("Controls").unwrap().1, "Any");
    bench.choose(&mut panel, "Controls");
    assert_eq!(panel.texts(), ["Joystick"]);
    assert_eq!(panel.row("Joystick").unwrap().1, "1");
    bench.choose(&mut panel, "Joystick");
    assert_eq!(bench.titles(), ["Alien Breed"]);
    // Back at the top level, the filter shows its value and counts as active.
    panel.act(&Action::Back, &mut bench.ui);
    bench.update(&mut panel);
    assert_eq!(panel.row("Controls").unwrap().1, "Joystick");
    assert!(panel.row("Reset all filters").is_some());
    assert_eq!(Filtering::new(&bench.app()).active(), 1);
    bench.choose(&mut panel, "Reset all filters");
    assert_eq!(bench.titles().len(), 6);
    assert!(panel.row("Reset all filters").is_none());
    // A sort chosen applies at once and goes back to the top level.
    bench.choose(&mut panel, "Sort by");
    assert!(matches!(
        bench.choose(&mut panel, "Title Z–A"),
        Transition::Stay
    ));
    assert_eq!(bench.titles()[0], "Zool");
    assert_eq!(panel.row("Sort by").unwrap().1, "Title Z–A");
}

#[test]
fn the_year_filter_has_decades_and_a_range() {
    let mut bench = Bench::new("panels-years", six_games);
    let mut panel = ViewPanel::new(&mut bench.ui, JumpRequest::new());
    panel.enter(&mut bench.ui);
    bench.choose(&mut panel, "Year");
    assert_eq!(panel.texts(), ["1980s", "1990s", "From", "To"]);
    bench.choose(&mut panel, "From");
    assert_eq!(panel.texts(), ["Any", "1989", "1991", "1992", "1993"]);
    bench.choose(&mut panel, "1991");
    assert_eq!(panel.row("From").unwrap().1, "1991");
    bench.choose(&mut panel, "To");
    bench.choose(&mut panel, "1992");
    assert_eq!(bench.titles(), ["Alien Breed", "Zool"]);
    // A decade is an alternative to the range.
    bench.choose(&mut panel, "1980s");
    assert_eq!(bench.titles(), ["Alien Breed", "Another World", "Zool"]);
    panel.act(&Action::Back, &mut bench.ui);
    bench.update(&mut panel);
    assert_eq!(panel.row("Year").unwrap().1, "1980s +1");
}

#[test]
fn unticked_sources_hide_their_games_and_count_as_a_filter() {
    let mut bench = Bench::new("panels-sources", |app| {
        six_games(app);
        let source = Source::new(
            stick(),
            SourceKind::Stick,
            "GAMES-1".into(),
            Some(Path::new("/media/games").into()),
            None,
        );
        app.library().sources().push(source);
    });
    let mut panel = ViewPanel::new(&mut bench.ui, JumpRequest::new());
    panel.enter(&mut bench.ui);
    assert_eq!(panel.row("Sources").unwrap().1, "All");
    bench.choose(&mut panel, "Sources");
    assert!(panel.row("USB · GAMES-1").is_some());
    bench.choose(&mut panel, "USB · GAMES-1");
    assert!(bench.titles().is_empty());
    // The library shows why: the source ticks are one active filter, which its button resets.
    assert_eq!(Filtering::new(&bench.app()).active(), 1);
    assert_eq!(bench.hint(Action::Accept), Some("Choose"));
    bench.act(Action::Accept);
    assert_eq!(bench.titles().len(), 6);
}

#[test]
fn rows_that_do_not_apply_are_absent() {
    let mut bench = Bench::new("panels-absent", six_games);
    // View: no game has players, a model, a rating; the order "Most played" has no index.
    let mut view = ViewPanel::new(&mut bench.ui, JumpRequest::new());
    for row in ["Genre", "Year", "Controls", "Jump to…"] {
        assert!(view.row(row).is_some(), "{row} in {:?}", view.texts());
    }
    for row in ["Players", "Amiga model", "Rating", "Reset all filters"] {
        assert!(view.row(row).is_none(), "{row} in {:?}", view.texts());
    }
    bench.app().browser().set_sort(SortOrder::MostPlayed);
    bench.update(&mut view);
    assert!(view.row("Jump to…").is_none());
    // Menu: without a focused game no game rows; without sticks none of theirs (the online
    // sources are on by default); without unsure games none to identify.
    let menu = MenuPanel::new(&mut bench.ui, None);
    for row in [
        "Add to favourites",
        "Prepare stick for THEA1200…",
        "Eject drive",
        "Games to identify",
    ] {
        assert!(menu.row(row).is_none(), "{row} in {:?}", menu.texts());
    }
    assert_eq!(menu.row("Refetch info…").map(|row| row.2), Some(true));
    assert_eq!(menu.row("Activity").map(|row| row.2), Some(true));
}

#[test]
fn the_menu_refetches_and_lists_the_games_to_identify() {
    let mut bench = Bench::new("panels-refetch", six_games);
    let game = bench.app().library().game(GameId(4)).unwrap();
    let mut menu = MenuPanel::new(&mut bench.ui, Some(game.clone()));
    menu.enter(&mut bench.ui);
    for row in [
        "Refetch info for this game",
        "Emulator settings",
        "Wrong game? Change…",
    ] {
        assert_eq!(menu.row(row).map(|row| row.2), Some(true), "{row}");
    }
    assert!(matches!(
        bench.choose(&mut menu, "Emulator settings"),
        Transition::Open(_)
    ));
    assert!(matches!(
        bench.choose(&mut menu, "Wrong game? Change…"),
        Transition::Open(_)
    ));

    // Refetch info…: this view or all games, then a dialog with the games and the time.
    bench.choose(&mut menu, "Refetch info…");
    let texts = menu.texts();
    assert!(
        texts
            .iter()
            .any(|row| row.starts_with("This view (6 games")),
        "{texts:?}"
    );
    assert!(texts.iter().any(|row| row == "All games"));
    assert!(matches!(
        bench.choose(&mut menu, "All games"),
        Transition::Open(_)
    ));
    assert!(menu.row("Refetch info…").is_some(), "back at the top");

    // A game whose match is unsure is listed; it opens the chooser.
    assert!(menu.row("Games to identify").is_none());
    game.set_match_state(MatchState::Unsure);
    bench.update(&mut menu);
    assert_eq!(
        menu.row("Games to identify").map(|row| row.1),
        Some("1".to_owned())
    );
    bench.choose(&mut menu, "Games to identify");
    assert_eq!(menu.texts(), ["Cannon Fodder"]);
    assert!(matches!(
        bench.choose(&mut menu, "Cannon Fodder"),
        Transition::Open(_)
    ));
}

#[test]
fn the_menu_marks_the_focused_game_as_a_favourite() {
    let mut bench = Bench::new("panels-menu", six_games);
    let game = bench.app().library().game(GameId(1)).unwrap();
    let mut menu = MenuPanel::new(&mut bench.ui, Some(game.clone()));
    menu.enter(&mut bench.ui);
    bench.choose(&mut menu, "Add to favourites");
    assert!(game.favourite());
    assert!(menu.row("Remove from favourites").is_some());
    // The menu opens the Activity panel over itself, and Settings and Help as screens.
    assert!(matches!(
        bench.choose(&mut menu, "Activity"),
        Transition::Open(_)
    ));
    assert!(matches!(
        bench.choose(&mut menu, "Settings"),
        Transition::Push(_)
    ));
    assert!(matches!(
        bench.choose(&mut menu, "Help"),
        Transition::Push(_)
    ));
}

#[test]
fn the_switch_to_online_games_turns_at_once() {
    let mut bench = Bench::new("panels-online", six_games);
    let mut view = ViewPanel::new(&mut bench.ui, JumpRequest::new());
    view.enter(&mut bench.ui);
    let online = bench.app().browser().visibility().show_online().get();
    assert!(!online);
    // The switch is the first row of Show, after Browse by, Sort by and Jump to; no question comes
    // before.
    for _ in 0..3 {
        view.act(&Action::Down, &mut bench.ui);
    }
    assert!(matches!(
        view.act(&Action::Accept, &mut bench.ui),
        Transition::Stay
    ));
    assert!(bench.app().browser().visibility().show_online().get());
    view.act(&Action::Accept, &mut bench.ui);
    assert!(!bench.app().browser().visibility().show_online().get());
}

#[test]
fn quit_in_the_menu_ends_the_loop() {
    let mut bench = Bench::new("panels-quit", six_games);
    let mut menu = MenuPanel::new(&mut bench.ui, None);
    menu.enter(&mut bench.ui);
    assert_eq!(menu.row("Quit").map(|row| row.2), Some(true));
    bench.choose(&mut menu, "Quit");
    assert_eq!(bench.ui.run().unwrap(), Ending::Quit);
}

#[test]
fn the_menu_prepares_a_stick_for_thea1200() {
    let folder = Folder::new("panels-prepare-stick");
    let root: Arc<Path> = folder.0.join("stick").into();
    std::fs::create_dir_all(&root).unwrap();
    let mut bench = Bench::new("panels-prepare", |app| {
        let source = Source::new(
            stick(),
            SourceKind::Stick,
            "GAMES-1".into(),
            Some(root),
            None,
        );
        source.set_writable(true);
        source.set_free_space(Some(16 << 30));
        app.library().sources().push(source);
        add(app.library(), 1, "Hard Drivin'", |_| {});
    });
    let mut menu = MenuPanel::new(&mut bench.ui, None);
    menu.enter(&mut bench.ui);
    bench.choose(&mut menu, "Prepare stick for THEA1200…");
    assert_eq!(menu.texts(), ["GAMES-1"]);
    bench.choose(&mut menu, "GAMES-1");
    assert_eq!(
        menu.texts(),
        [
            "ARL and the THEA1200 Carousel",
            "ARL on the THEA1200",
            "THEA1200 Carousel"
        ]
    );
    bench.choose(&mut menu, "ARL and the THEA1200 Carousel");
    let deadline = Instant::now() + Duration::from_secs(5);
    while menu.row("Start").is_none() {
        assert!(Instant::now() < deadline, "no plan");
        bench.ui.app().wait(Some(Duration::from_millis(10)));
        bench.update(&mut menu);
    }
    // The game goes on the stick for the Carousel; ARL's catalog leaves it out, with the reason.
    let notes = menu.notes();
    assert!(notes[0].starts_with("1 game for the stick"), "{notes:?}");
    assert!(notes[0].contains("starts 0 of them"), "{notes:?}");
    assert_eq!(
        menu.row("Carousel only").map(|row| row.1),
        Some("1".to_string())
    );
    assert_eq!(menu.row("Start").map(|row| row.2), Some(true));
    bench.choose(&mut menu, "Carousel only");
    assert_eq!(menu.texts(), ["Hard Drivin'"]);
    assert!(menu.notes()[0].contains("Hard files"));
}

#[test]
fn the_result_of_a_preparation_shows_the_steps_on_the_thea1200() {
    let bench = Bench::new("panels-prepared", |_| {});
    let result = arl_core::PrepResult {
        target: arl_core::PrepTarget::Arl,
        copied: 2,
        converted: 1,
        failed: Vec::new(),
        games: 12,
        startable: 8,
        cannot_start: 4,
        hook: Some(arl_core::StartHook::NoSystemDisk),
    };
    let dialog = super::prepare::PrepareLook::result::<Ui>(bench.ui.texts(), "THEA", &result);
    let (title, text) = dialog.words();
    assert!(title.contains("THEA"));
    assert!(text.contains("12 games") && text.contains("8"));
    assert!(text.contains("Boot mode to Workbench") && text.contains("execute DH2:ARL/install"));

    // The stick's Workbench starts ARL already: nothing is typed.
    for hook in [arl_core::StartHook::Written, arl_core::StartHook::Present] {
        let result = arl_core::PrepResult {
            hook: Some(hook),
            ..result.clone()
        };
        let dialog = super::prepare::PrepareLook::result::<Ui>(bench.ui.texts(), "THEA", &result);
        let (_, text) = dialog.words();
        assert!(text.contains("Boot mode to Workbench") && !text.contains("execute"));
    }
}

/// A job that counts up until it is cancelled.
struct Counting;

impl Task for Counting {
    type Update = ();
    type Done = ();

    fn run(self: Box<Self>, ctx: &TaskContext<()>) {
        let mut done = 0;
        while ctx.checkpoint().is_ok() {
            done = (done + 1).min(99);
            ctx.progress(done, Some(100));
            thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn the_activity_panel_shows_jobs_with_progress_and_cancels_them() {
    let mut bench = Bench::new("panels-activity", |_| {});
    let spec = JobSpec {
        kind: JobKind::Scan,
        subject: JobSubject::Source(SourceId::Device),
        lane: Lane::Cpu,
        priority: Priority::Normal,
        visible: true,
        can_pause: true,
        can_cancel: true,
    };
    let job = bench.app().jobs().start(spec, Counting, |()| {}, |_| {});
    let mut panel = ActivityPanel::new(&mut bench.ui);
    panel.enter(&mut bench.ui);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !(panel.progress().first()).is_some_and(|label| label.contains('%')) {
        assert!(Instant::now() < deadline, "no progress: {:?}", panel.rows());
        thread::sleep(Duration::from_millis(20));
        bench.update(&mut panel);
    }
    bench.choose(&mut panel, "Scanning Your folders");
    assert_eq!(panel.texts(), ["Pause", "Cancel"]);
    bench.choose(&mut panel, "Cancel");
    while job.state() != arl_core::JobState::Cancelled {
        assert!(Instant::now() < deadline, "not cancelled");
        bench.ui.app().wait(Some(Duration::from_millis(10)));
        bench.update(&mut panel);
    }
    bench.update(&mut panel);
    let ended = panel.row("Scanning Your folders").map(|row| row.1);
    assert!(ended.is_some_and(|state| state.starts_with("cancelled · took 0:")));
    assert!(panel.progress().is_empty());
}

/// Texts that change while they show leave nothing behind and lie over no other text or icon:
/// the activity in the top bar, the marquee, the rows of the Activity panel as the job counts up.
#[test]
fn texts_that_change_lie_over_nothing() {
    let mut bench = Bench::new("panels-overlaps", six_games);
    let spec = JobSpec {
        kind: JobKind::Scan,
        subject: JobSubject::Source(SourceId::Device),
        lane: Lane::Cpu,
        priority: Priority::Normal,
        visible: true,
        can_pause: true,
        can_cancel: true,
    };
    let job = bench.app().jobs().start(spec, Counting, |()| {}, |_| {});
    let mut panel = ActivityPanel::new(&mut bench.ui);
    let mut seen = Vec::new();
    for open in [false, true] {
        if open {
            panel.enter(&mut bench.ui);
        }
        // A few different counts, each drawn after the one before.
        let deadline = Instant::now() + Duration::from_secs(5);
        while seen.len() < 3 * (1 + usize::from(open)) {
            assert!(Instant::now() < deadline, "no progress: {seen:?}");
            thread::sleep(Duration::from_millis(20));
            bench.update(&mut panel);
            let done = job.progress().done;
            if seen.last() == Some(&done) {
                continue;
            }
            seen.push(done);
            for _ in 0..2 {
                bench.ui.settle();
                bench.update(&mut panel);
            }
            assert_eq!(bench.ui.scene().overlapping_texts(), [], "at {done}");
        }
    }
    job.cancel();
}

#[test]
fn home_on_the_search_goes_back_to_the_library_and_its_tabs() {
    let mut bench = Bench::new("panels-home", six_games);
    bench.act(Action::Search);
    assert_eq!(bench.navigator.screens(), 2);
    bench.act(Action::Home);
    assert_eq!(bench.navigator.screens(), 1);
    assert_eq!(bench.navigator.overlays(), 0);
    assert_eq!(bench.hint(Action::Back), Some("To the games"));
    // B on the search only goes back.
    bench.act(Action::Home);
    bench.act(Action::Search);
    bench.act(Action::Back);
    assert_eq!(
        (bench.navigator.screens(), bench.navigator.overlays()),
        (1, 0)
    );
    assert_eq!(bench.hint(Action::Accept), Some("Details"));
}

#[test]
fn a_busy_stick_is_not_ejected_and_the_menu_says_why() {
    let mut bench = Bench::new("panels-eject", |app| {
        let root = Path::new("/media/games").into();
        let source = Source::new(
            stick(),
            SourceKind::Stick,
            "GAMES-1".into(),
            Some(root),
            None,
        );
        app.library().sources().push(source);
    });
    let spec = JobSpec {
        kind: JobKind::Scan,
        subject: JobSubject::Source(stick()),
        lane: Lane::Cpu,
        priority: Priority::Normal,
        visible: true,
        can_pause: false,
        can_cancel: true,
    };
    let job = bench.app().jobs().start(spec, Counting, |()| {}, |_| {});
    let mut menu = MenuPanel::new(&mut bench.ui, None);
    menu.enter(&mut bench.ui);
    bench.choose(&mut menu, "Eject drive");
    assert_eq!(menu.texts(), ["GAMES-1"]);
    assert!(matches!(
        bench.choose(&mut menu, "GAMES-1"),
        Transition::Open(_)
    ));
    let sources = bench.app().library().sources().snapshot();
    assert!(sources.iter().any(|source| *source.id() == stick()));
    job.cancel();
}
