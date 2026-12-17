//! `LibraryScreen` (`ux.md` 2.1, 2.2): the top bar with the tabs of the trees, the location line with
//! the Back button and the path, the marquee with the focused entry and the grid of the browser's view.
//! A on a category goes in, B goes back to the tile it came from, at the top level of a tree to the
//! tree's tab; the focus of the last session comes back when its entry arrives.

use std::mem;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use arl_core::{App, Job, JobKind, JobState, Startup};
use arl_media::CoverFacts;
use arl_media::text::{Align, Fit};
use arl_model::{
    AmigaModel, Browser, Category, CategoryName, ControlDevice, Entry, EntryId, Game, GameChange,
    GenreId, Kind, Language, LibraryView, Players, Source, SourceId, SourceKind, SourceState,
    TitleKey, TreeId,
};
use arl_observable::{List, Observable, ObservableVec, Subscriptions};

use super::details::{DetailsScreen, canvas_area};
use super::first_start::FirstStart;
use super::help::HelpScreen;
use super::panels::{ActivityPanel, Filtering, MenuPanel, ViewPanel};
use super::search::SearchScreen;
use super::{Hint, Screen, Transition};
use crate::anim::{Animation, Target, Timeline};
use crate::bind::Watch;
use crate::text::Label;
use crate::texts::{Texts, Word};
use crate::texture::Icon;
use crate::widget::activity::{Activity, JobWords};
use crate::widget::backdrop::Backdrop;
use crate::widget::badge::Badges;
use crate::widget::button::{Button, Look, add_icon, add_rect, set_area, set_position};
use crate::widget::dialog::Dialog;
use crate::widget::download_button::DownloadWords;
use crate::widget::grid::{Faces, Grid};
use crate::widget::index_bar::{IndexBar, JumpRequest};
use crate::widget::location::{LocationLine, Spot, Status};
use crate::widget::marquee::Marquee;
use crate::widget::progress::Moment;
use crate::widget::states::StateWords;
use crate::widget::tile::{Face, TileLook};
use crate::widget::topbar::{TopBar, TopItem};
use crate::widget::{Direction, Handled};
use crate::{Action, NodeId, NodeKind, Ui, theme};

/// The library: browsing the category trees in one grid.
pub struct LibraryScreen {
    app: Rc<App>,
    browser: Rc<Browser>,
    captions: Rc<Captions>,
    root: NodeId,
    backdrop: Backdrop,
    /// Everything but the backdrop: it fades when another screen covers this one.
    content: NodeId,
    /// The grids; one of an earlier view stays below the current one while it leaves.
    grids: NodeId,
    top_bar: TopBar,
    /// The most important background job in the top bar.
    activity: Activity,
    /// The words of a running scan or stick preparation on the location line.
    words: JobWords,
    /// The Back button, the path and the number of games.
    location: LocationLine,
    marquee: Marquee,
    /// The index for L and R; the View panel's "Jump to…" asks through `jump`.
    index: IndexBar,
    jump: JumpRequest,
    filtering: Filtering,
    /// The number of active filters on the View button.
    active: u32,
    view: Rc<LibraryView>,
    /// The tree of the view.
    tree: TreeId,
    grid: Grid<Entry>,
    /// On the tiles of online games.
    badges: Badges,
    /// Grids of earlier views while they play their way out.
    leaving: Vec<Grid<Entry>>,
    empty: Option<Empty>,
    focus: Part,
    width: f32,
    look: TileLook,
    /// The entry the last session had focused; it gets the focus when it arrives, unless the user
    /// moved before.
    wanted: Option<(EntryId, TitleKey)>,
    /// The focused entry as marquee and backdrop show it.
    shown: Option<EntryId>,
    /// The focus moved: marquee and session follow once it rests.
    moved: bool,
    /// The number of games on the location line.
    count: String,
    /// Something shown changed: the browser's view, the switch, the start-up, the sources, the
    /// view's entries and count, the focused entry.
    changed: Watch,
    _subscriptions: Subscriptions,
    /// Of the view's entries and count.
    listed: Subscriptions,
    /// Of the focused entry.
    item: Subscriptions,
    /// False until the screen first entered, at the start of the app.
    entered: bool,
}

/// The part of the screen with the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Grid,
    TopBar,
    Location,
    Empty,
}

/// How a new view comes in (`ux.md` 4, rows 7 to 9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Enter,
    /// To the parent, with the focus on the tile of the category left.
    Back(EntryId),
    /// Another tree or order, or the browser restoring the last session.
    Switch,
}

impl LibraryScreen {
    /// The fade to `bg` under the hint bar: from transparent at the top to solid at the bottom, solid
    /// above the row of hints and toasts so that nothing of the page shows under them.
    pub(crate) const FADE: (f32, f32) = (930.0, 985.0);

    pub fn new(ui: &mut Ui) -> LibraryScreen {
        let app = ui.app().clone();
        let browser = app.browser().clone();
        let language = ui.texts().language();
        let captions = Captions::new(language, app.library().sources())
            .with_states(StateWords::new(&app, language));
        let captions = Rc::new(captions);
        let (width, look, frames) = (ui.width(), ui.tile_look(), ui.frames().clone());
        let scene = ui.scene();
        let parent = scene.root();
        let root = scene.add(parent, NodeKind::Group);
        let backdrop = Backdrop::new(scene, root, width, &frames);
        let content = scene.add(root, NodeKind::Group);
        let grids = scene.add(content, NodeKind::Group);
        // As wide as the widest canvas; the root clips it.
        let fade = scene.add(content, NodeKind::Group);
        let (top, solid) = Self::FADE;
        let ramp = scene.add(fade, NodeKind::Fade(theme::BG));
        set_area(scene, ramp, [0.0, top, theme::MAX_WIDTH, solid - top]);
        add_rect(
            scene,
            fade,
            theme::BG,
            [0.0, solid, theme::MAX_WIDTH, theme::HEIGHT - solid],
        );
        let marquee = Marquee::new(scene, content, width);
        let location = LocationLine::new(scene, content);
        let index = IndexBar::new(scene, content, Texts::new(captions.texts.language()));
        let top_bar = TopBar::new(ui, content);
        let view = browser.view().get();
        let grid = Grid::new(
            ui,
            grids,
            view.entries(),
            captions.clone(),
            &frames,
            width,
            theme::FIRST_ROW_Y,
            look,
        );
        let changed = Watch::new(&frames);
        let mut subscriptions = Subscriptions::default();
        subscriptions.add(changed.on(browser.view().changed()));
        subscriptions.add(changed.on(browser.visibility().show_online().changed()));
        subscriptions.add(changed.on(app.startup().changed()));
        // Tracking: also the sources' states.
        subscriptions.add(changed.on(app.library().sources().changed()));
        let filtering = Filtering::new(&app);
        filtering.watch(&changed, &mut subscriptions);
        changed.mark();
        let activity = Activity::new(&app, captions.texts.language(), &frames);
        let mut screen = LibraryScreen {
            words: JobWords::new(&app, language),
            wanted: app.session().focused(),
            app,
            browser,
            captions,
            root,
            backdrop,
            content,
            grids,
            top_bar,
            activity,
            location,
            marquee,
            index,
            jump: JumpRequest::new(),
            filtering,
            active: 0,
            view,
            tree: TreeId::All,
            grid,
            badges: Badges::new(&frames),
            leaving: Vec::new(),
            empty: None,
            focus: Part::Grid,
            width: 0.0,
            look,
            shown: None,
            moved: false,
            count: String::new(),
            listed: Subscriptions::default(),
            item: Subscriptions::default(),
            changed,
            _subscriptions: subscriptions,
            entered: false,
        };
        screen.watch_view();
        screen.set_width(ui, width);
        screen
    }

    /// Lays the screen out for a canvas `width` units wide.
    fn set_width(&mut self, ui: &mut Ui, width: f32) {
        self.width = width;
        self.backdrop.set_width(ui.scene(), width);
        set_area(ui.scene(), self.content, [0.0, 0.0, width, theme::HEIGHT]);
        self.grid.set_width(ui, width);
        self.marquee.set_width(ui, width);
        self.index.lay_out(ui);
        self.top_bar.lay_out(ui);
        self.location.set_width(ui);
        self.show_path(ui);
        if let Some(empty) = self.empty.take() {
            ui.scene().remove(empty.root);
            self.set_empty(ui);
        }
    }

    /// The path of the current node on the location line, e.g. "Genres › Shooter", and its tree's tab.
    fn show_path(&mut self, ui: &mut Ui) {
        let path = self.browser.path();
        let mut parts: Vec<String> = path
            .iter()
            .map(|node| self.captions.category(node))
            .collect();
        if self.view.is_all() {
            parts.push(self.captions.texts.get(Word::All).into());
        }
        self.location.set_path(ui, &parts);
        if let CategoryName::Tree(tree) = path[0].name() {
            self.tree = tree;
            self.top_bar.set_tree(ui, tree);
        }
    }

    /// Listens to the entries of the view and the count of games below its node.
    fn watch_view(&mut self) {
        self.listed = Subscriptions::default();
        self.listed
            .add(self.changed.on(self.view.entries().changed()));
        let count = self.changed.on(self.view.category().count().changed());
        self.listed.add(count);
    }

    /// Shows a new view of the browser in a new grid; the old one leaves as `step` says.
    fn show_view(&mut self, ui: &mut Ui, view: Rc<LibraryView>, step: Step) {
        // Scale of the old grid as it goes, and of the new one as it starts.
        let (out, coming, scales) = match step {
            Step::Enter => (Animation::CategoryOut, Animation::CategoryIn, (1.08, 0.94)),
            Step::Back(_) => (Animation::ParentOut, Animation::ParentIn, (0.94, 1.08)),
            Step::Switch => (Animation::SwitchOut, Animation::SwitchIn, (1.0, 1.0)),
        };
        let frames = ui.frames().clone();
        let mut grid = Grid::new(
            ui,
            self.grids,
            view.entries(),
            self.captions.clone(),
            &frames,
            self.width,
            theme::FIRST_ROW_Y,
            self.look,
        );
        if let Step::Back(id) = step
            && let Some(at) = view.position(id)
        {
            grid.set_focus(ui, at, false);
        }
        grid.set_active(ui, self.focus == Part::Grid);
        let old = mem::replace(&mut self.grid, grid);
        let (gone, new) = (old.root(), self.grid.root());
        self.leaving.push(old);
        let node = ui.scene().node(new);
        (node.scale, node.opacity) = (scales.1, 0.0);
        if step == Step::Switch {
            node.y = 24.0;
        }
        ui.animator().play(
            Timeline::new()
                .tween(gone, Target::Opacity(0.0), out)
                .tween(gone, Target::Scale(scales.0), out)
                .on_end(move |scene| scene.remove(gone)),
        );
        ui.animator().play(
            Timeline::new()
                .tween(new, Target::Opacity(1.0), coming)
                .tween(new, Target::Scale(1.0), coming)
                .tween(new, Target::Y(0.0), coming),
        );
        self.view = view;
        self.watch_view();
        let tree = self.tree;
        self.show_path(ui);
        // Another tree, chosen in the top bar or the View panel: the focus goes to its first tile.
        if tree != self.tree && matches!(self.focus, Part::TopBar | Part::Location) {
            self.set_part(ui, Part::Grid);
        }
    }

    /// Shows the browser's view in a new grid if it is another one.
    fn follow_browser(&mut self, ui: &mut Ui, step: Step) {
        let view = self.browser.view().get();
        if !Rc::ptr_eq(&view, &self.view) {
            self.show_view(ui, view, step);
        }
    }

    /// The index of the entry of the last session in the view, once it is there.
    fn wanted_position(&self) -> Option<usize> {
        let (id, key) = self.wanted.as_ref()?;
        self.view.position(*id).or_else(|| {
            // The database was made again: ids changed, the title did not.
            if key.full.is_empty() {
                return None;
            }
            let entries = self.view.entries().snapshot();
            entries
                .iter()
                .position(|entry| entry.game().is_some_and(|game| game.title_key() == *key))
        })
    }

    /// What the grid area shows when the view is empty; none while games may still come.
    fn empty_case(&self) -> Option<Case> {
        if !self.view.entries().is_empty() || self.app.startup().get() != Startup::Ready {
            return None;
        }
        let active = self.filtering.active();
        if active > 0 {
            return Some(Case::Filtered { active });
        }
        let online = self.browser.visibility().show_online().get();
        let tree = self.browser.path()[0].name();
        if tree == CategoryName::Tree(TreeId::Favourites) {
            return Some(Case::Favourites);
        }
        // Games elsewhere: this node lost its games.
        if !self.browser.trees().is_empty() {
            return Some(Case::Library { online });
        }
        let sources = self.app.library().sources().snapshot();
        let unreachable = online
            && sources.iter().any(|source| {
                source.kind() == &SourceKind::Online && source.state() == SourceState::Offline
            });
        let sticks: Vec<&Rc<Source>> = sources
            .iter()
            .filter(|source| source.kind() == &SourceKind::Stick)
            .collect();
        if sticks.iter().any(|stick| {
            matches!(
                stick.state(),
                SourceState::Connected | SourceState::Scanning { .. }
            )
        }) {
            return None;
        }
        Some(
            match sticks
                .iter()
                .find(|stick| stick.state() == SourceState::Ready)
            {
                Some(stick) => Case::Stick(stick.id().clone(), stick.name()),
                None if unreachable => Case::Unreachable,
                None => Case::Library { online },
            },
        )
    }

    /// Shows, changes or hides the empty state; the focus goes to its first button, or to the tree's
    /// tab when it has none, and back to the grid when it goes.
    fn set_empty(&mut self, ui: &mut Ui) {
        let case = self.empty_case();
        if self.empty.as_ref().map(|empty| &empty.case) == case.as_ref() {
            return;
        }
        if let Some(empty) = self.empty.take() {
            ui.scene().remove(empty.root);
        }
        self.empty = case.map(|case| Empty::new(ui, self.content, case, &self.captions.texts));
        match (&mut self.empty, self.focus) {
            (Some(empty), Part::Grid | Part::Empty) if empty.buttons.is_empty() => {
                self.set_part(ui, Part::TopBar);
                self.top_bar.set_focus(ui, Some(self.top_bar.current_tab()));
            }
            (Some(empty), Part::Grid | Part::Empty) => {
                self.grid.set_active(ui, false);
                empty.set_focus(ui, Some(0));
                self.focus = Part::Empty;
            }
            (None, Part::Empty) => {
                self.grid.set_active(ui, true);
                self.focus = Part::Grid;
            }
            _ => {}
        }
    }

    /// A new focused entry: the backdrop follows when the focus rests, and its changes are watched.
    fn follow_focus(&mut self, ui: &mut Ui) {
        self.shown = self.grid.focused_id();
        self.moved = true;
        self.item = Subscriptions::default();
        let Some(entry) = self.grid.focused() else {
            return;
        };
        let game = match &entry {
            Entry::Game(game) | Entry::Copy(game, _) => {
                self.item.add(self.changed.on(game.changed()));
                Some(game.clone())
            }
            Entry::Category(category) | Entry::All(category) => {
                self.item.add(self.changed.on(category.count().changed()));
                category.mosaic().get().first().cloned()
            }
        };
        let cover = game.map(|game| Face::game(&game, &self.captions));
        if let Some(Face::Cover(source)) = cover {
            self.backdrop.show_after_rest(ui, source);
        }
    }

    /// The focus rests: the marquee shows the focused entry and the session keeps it.
    fn rest(&mut self, ui: &mut Ui) {
        self.moved = false;
        let Some(entry) = self.grid.focused() else {
            self.marquee.show(ui, "", "", theme::TEXT_DIM);
            return;
        };
        let (title, facts) = self.captions.lines(&entry);
        // Online games say where they are and how their download goes (`ux.md` 3).
        let sources = self.app.library().sources().snapshot();
        let (facts, colour) = DownloadWords::new(&self.captions.texts)
            .facts(&entry, &sources)
            .unwrap_or((facts, theme::TEXT_DIM));
        self.marquee.show(ui, &title, &facts, colour);
        // Until the last session's entry is found, the session keeps that one.
        if self.wanted.is_none() {
            let key = entry
                .game()
                .map_or_else(|| TitleKey::of(""), |game| game.title_key());
            self.app.session().set_focused(Some((entry.id(), key)));
        }
    }

    /// Moves the focus to another part of the screen; the caller focuses the item of the top bar.
    fn set_part(&mut self, ui: &mut Ui, part: Part) {
        if part == self.focus {
            return;
        }
        match self.focus {
            Part::Grid => self.grid.set_active(ui, false),
            Part::TopBar => self.top_bar.set_focus(ui, None),
            Part::Location => self.location.set_focus(ui, None),
            Part::Empty => {
                if let Some(empty) = &mut self.empty {
                    empty.set_focus(ui, None);
                }
            }
        }
        match part {
            Part::Grid => self.grid.set_active(ui, true),
            Part::Empty => {
                if let Some(empty) = &mut self.empty {
                    empty.set_focus(ui, Some(0));
                }
            }
            Part::TopBar | Part::Location => {}
        }
        self.focus = part;
    }

    /// The grid, or the empty state in its place.
    fn below(&self) -> Part {
        match self.empty {
            Some(_) => Part::Empty,
            None => Part::Grid,
        }
    }

    /// HOME, and B at the top level of a tree: the focus goes to the current tree's tab.
    fn focus_tabs(&mut self, ui: &mut Ui) -> Transition {
        self.set_part(ui, Part::TopBar);
        self.top_bar.set_focus(ui, Some(self.top_bar.current_tab()));
        Transition::Stay
    }

    fn act_on_grid(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        match action {
            Action::Accept | Action::Click => {
                match self.grid.focused() {
                    Some(Entry::Category(category)) => self.browser.enter(&category),
                    Some(Entry::All(category)) => self.browser.enter_all(&category),
                    Some(Entry::Game(game) | Entry::Copy(game, _)) => {
                        let details =
                            DetailsScreen::new(game.clone(), ui.app().metadata().details(&game));
                        let details = match self.grid.focused_tile() {
                            Some(tile) => details.from_tile(canvas_area(ui.scene(), tile.root())),
                            None => details,
                        };
                        return Transition::Push(Box::new(details));
                    }
                    None => {}
                }
                self.follow_browser(ui, Step::Enter);
                Transition::Stay
            }
            Action::Back => match self.back(ui) {
                true => Transition::Stay,
                false => self.focus_tabs(ui),
            },
            _ if self.grid.act(action, ui) == Handled::Yes => Transition::Stay,
            // Up from the first row: the Back button or the part of the path straight above the
            // tile, else the nearest item of the top bar.
            Action::Up => {
                let x = self.grid.focused_tile().map_or(0.0, |tile| tile.at().0);
                let right = x + theme::TILE_WIDTH;
                match self.location.spot_above(ui.scene(), x, right) {
                    Some(spot) => {
                        self.set_part(ui, Part::Location);
                        self.location.set_focus(ui, Some(spot));
                    }
                    None => {
                        self.set_part(ui, Part::TopBar);
                        self.top_bar.set_focus_near(ui, (x + right) / 2.0);
                    }
                }
                Transition::Stay
            }
            Action::Left | Action::Right | Action::Down => {
                let direction = match action {
                    Action::Left => Direction::Left,
                    Action::Right => Direction::Right,
                    _ => Direction::Down,
                };
                self.grid.nudge(ui, direction);
                Transition::Stay
            }
            _ => Transition::Pass,
        }
    }

    fn act_on_top_bar(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        match action {
            Action::Down | Action::Back => {
                let below = self.below();
                self.set_part(ui, below);
                Transition::Stay
            }
            // On the current tree's tab HOME goes back down.
            Action::Home if self.top_bar.focused() == Some(self.top_bar.current_tab()) => {
                let below = self.below();
                self.set_part(ui, below);
                Transition::Stay
            }
            _ if self.top_bar.act(action, ui) == Handled::Yes => {
                if !matches!(action, Action::Accept | Action::Click) {
                    return Transition::Stay;
                }
                match self.top_bar.focused() {
                    Some(TopItem::Switch) => {
                        let online = self.browser.visibility().show_online();
                        match online.get() {
                            true => online.set(false),
                            false => FirstStart::show_online(&self.app),
                        }
                    }
                    // A tab shows the top level of its tree, also of the current one.
                    Some(TopItem::Tab(tree)) => {
                        self.browser.open(tree);
                        self.follow_browser(ui, Step::Switch);
                        let below = self.below();
                        self.set_part(ui, below);
                    }
                    Some(TopItem::BrowseBy) => {
                        let tabs = self.top_bar.tabs();
                        let panel = ViewPanel::browse_by(ui, self.jump.clone(), tabs);
                        return Transition::Open(Box::new(panel));
                    }
                    Some(TopItem::View) => return self.act_on_rest(&Action::View, ui),
                    Some(TopItem::Menu) => return self.act_on_rest(&Action::Menu, ui),
                    Some(TopItem::Activity) => {
                        return Transition::Open(Box::new(ActivityPanel::new(ui)));
                    }
                    Some(TopItem::Search) => {
                        return Transition::Push(Box::new(SearchScreen::new(ui, "")));
                    }
                    None => {}
                }
                Transition::Stay
            }
            Action::Left | Action::Right | Action::Up => Transition::Stay,
            _ => Transition::Pass,
        }
    }

    /// The Back button and the path: A goes up to that level. The focus stays on the Back button
    /// while there is one, so A, A, A climbs; else it goes to the tile the way down went through.
    fn act_on_location(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        match action {
            Action::Up => self.focus_tabs(ui),
            Action::Down => {
                let below = self.below();
                self.set_part(ui, below);
                Transition::Stay
            }
            Action::Back => {
                self.back(ui);
                self.leave_location(ui);
                Transition::Stay
            }
            _ if self.location.act(action, ui) == Handled::Yes => {
                if matches!(action, Action::Accept | Action::Click) {
                    match self.location.focused() {
                        Some(Spot::Back) => {
                            self.back(ui);
                        }
                        Some(Spot::Level(level)) => self.climb(ui, level),
                        None => {}
                    }
                    self.leave_location(ui);
                }
                Transition::Stay
            }
            Action::Left | Action::Right => Transition::Stay,
            _ => Transition::Pass,
        }
    }

    /// After a step up from the location line: the focus goes to the grid once its spot is gone.
    fn leave_location(&mut self, ui: &mut Ui) {
        if self.location.focused().is_none() {
            let below = self.below();
            self.set_part(ui, below);
        }
    }

    fn act_on_empty(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        let Some(empty) = &mut self.empty else {
            return Transition::Pass;
        };
        match action {
            Action::Left | Action::Right => {
                empty.move_focus(ui, matches!(action, Action::Right));
                Transition::Stay
            }
            Action::Up => {
                let scene = ui.scene();
                let x = empty
                    .focus
                    .and_then(|at| {
                        let (button, _) = &empty.buttons[at];
                        Some(scene.get(button.root())?.x + button.width() / 2.0)
                    })
                    .unwrap_or(super::canvas_width(scene) / 2.0);
                self.set_part(ui, Part::TopBar);
                self.top_bar.set_focus_near(ui, x);
                Transition::Stay
            }
            Action::Accept | Action::Click => match empty.press(ui) {
                Some(choice) => self.choose(ui, choice),
                None => Transition::Stay,
            },
            Action::Back => match self.back(ui) {
                true => Transition::Stay,
                false => self.focus_tabs(ui),
            },
            Action::Down => Transition::Stay,
            _ => Transition::Pass,
        }
    }

    /// Does what a button of the empty state stands for.
    fn choose(&mut self, ui: &mut Ui, choice: Choice) -> Transition {
        let texts = &self.captions.texts;
        match choice {
            Choice::ShowOnline => FirstStart::show_online(&self.app),
            Choice::ShowLocal => self.browser.visibility().show_online().set(false),
            Choice::ResetFilters => self.filtering.reset(),
            Choice::Retry => self.app.online().update_lists(),
            Choice::Help => return Transition::Push(Box::new(HelpScreen::new(ui))),
            Choice::Rescan => {
                if let Some(Case::Stick(id, _)) = self.empty.as_ref().map(|empty| &empty.case) {
                    let sources = self.app.library().sources().snapshot();
                    if let Some(source) = sources.iter().find(|source| source.id() == id) {
                        self.app.sources().rescan(source);
                    }
                }
            }
            Choice::WhereGamesGo => {
                let dialog = Dialog::new(
                    texts.get(Word::WhereGamesGo),
                    texts.get(Word::WhereGamesGoText),
                )
                .button(texts.get(Word::Ok), |_| Transition::Close)
                .safe()
                .cancel();
                return Transition::Open(Box::new(dialog));
            }
        }
        Transition::Stay
    }

    /// B: one level up, with the focus on the tile it came from; false at the top of a tree.
    fn back(&mut self, ui: &mut Ui) -> bool {
        let view = self.browser.view().get();
        let from = if view.is_all() {
            Entry::All(view.category())
        } else {
            Entry::Category(view.category())
        };
        if !self.browser.back() {
            return false;
        }
        if matches!(self.focus, Part::Empty | Part::TopBar) {
            self.set_part(ui, Part::Grid);
        }
        self.follow_browser(ui, Step::Back(from.id()));
        true
    }

    /// A part of the path: up to the level at `depth` of the path, with the focus on the tile the
    /// way down went through.
    fn climb(&mut self, ui: &mut Ui, depth: usize) {
        let view = self.browser.view().get();
        let from = match self.browser.path().get(depth + 1) {
            Some(child) => Entry::Category(child.clone()),
            None => Entry::All(view.category()),
        };
        if self.browser.back_to(depth) {
            self.follow_browser(ui, Step::Back(from.id()));
        }
    }

    /// The running scan or stick preparation for the location line, once it has run 2 s (`ux.md`
    /// 2.15): "Scanning GAMES-2 · 62 % · about 2 min left", with the scans still to come.
    fn location_status(&self) -> Option<Status> {
        const AFTER: Duration = Duration::from_secs(2);
        let running = self.app.jobs().running().snapshot();
        let shown = |job: &&Rc<Job>| match job.kind() {
            JobKind::Scan => true,
            JobKind::StickPrep => *job.can_cancel(),
            _ => false,
        };
        let jobs: Vec<&Rc<Job>> = running.iter().filter(shown).collect();
        let job =
            (jobs.iter()).find(|job| job.state() == JobState::Running && job.elapsed() >= AFTER)?;
        let texts = &self.captions.texts;
        let moment = self.words.moment(job);
        let short = match job.kind() {
            JobKind::Scan => texts.get(Word::ScanningNow).to_owned(),
            _ => texts.fill(Word::PreparingTitle, &[""]).trim().to_owned(),
        };
        let scans = jobs
            .iter()
            .filter(|job| *job.kind() == JobKind::Scan)
            .count();
        let title = match scans {
            2.. if *job.kind() == JobKind::Scan => {
                let more = texts.fill(Word::MoreToScan, &[&(scans - 1).to_string()]);
                [moment.title, more].join(Texts::DOT)
            }
            _ => moment.title,
        };
        Some(Status {
            title,
            short,
            percent: (moment.share)
                .map(|share| texts.fill(Word::Percent, &[&Moment::percent(share).to_string()])),
            left: moment.left.map(|left| texts.left(Some(left))),
        })
    }

    /// The pointer focuses what is under it: an item of the top bar, a tile or a button.
    fn point(&mut self, ui: &mut Ui, x: f32, y: f32) -> Transition {
        let action = Action::Point(x, y);
        let sections = self.view.sections().get();
        if self.index.point(ui, &sections, x, y) {
            return Transition::Stay;
        }
        if self.top_bar.act(&action, ui) == Handled::Yes {
            self.set_part(ui, Part::TopBar);
        } else if self.location.act(&action, ui) == Handled::Yes {
            if self.focus != Part::Location {
                let spot = self.location.focused();
                self.set_part(ui, Part::Location);
                self.location.set_focus(ui, spot);
            }
        } else if self.grid.act(&action, ui) == Handled::Yes {
            self.set_part(ui, Part::Grid);
        } else if let Some(at) = self.empty.as_ref().and_then(|empty| {
            let scene = ui.scene();
            (empty.buttons.iter()).position(|(button, _)| button.contains(scene, (x, y)))
        }) {
            self.set_part(ui, Part::Empty);
            if let Some(empty) = &mut self.empty {
                empty.set_focus(ui, Some(at));
            }
        }
        Transition::Stay
    }

    /// What the parts of the screen leave to the rest: X opens the View panel, HOME moves the focus to
    /// the current tree's tab, MENU opens the menu with the focused game. L and R jump to the previous
    /// or next section of the index.
    fn act_on_rest(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        match action {
            Action::View => Transition::Open(Box::new(ViewPanel::new(ui, self.jump.clone()))),
            Action::Home => self.focus_tabs(ui),
            Action::Menu => {
                let entry = self.grid.focused().filter(|_| self.focus == Part::Grid);
                let game = entry.and_then(|entry| entry.game().cloned());
                Transition::Open(Box::new(MenuPanel::new(ui, game)))
            }
            Action::PreviousSection | Action::NextSection if self.focus == Part::Grid => {
                let sections = self.view.sections().get();
                let forward = *action == Action::NextSection;
                let focused = self.grid.focused_index();
                if let Some(at) = self.index.jump(ui, &sections, focused, forward) {
                    self.grid.set_focus(ui, at, true);
                }
                Transition::Stay
            }
            _ => Transition::Pass,
        }
    }
}

impl Screen for LibraryScreen {
    fn root(&self) -> NodeId {
        self.root
    }

    /// The first time the app starts: the library fades in and its rows rise (`ux.md` 4, row 28).
    /// Later, when the screen above closes, the grid comes back (row 11).
    fn enter(&mut self, ui: &mut Ui) {
        if self.entered {
            ui.animator().play(
                Timeline::new()
                    .tween(self.content, Target::Opacity(1.0), Animation::DetailsGridIn)
                    .tween(self.content, Target::Scale(1.0), Animation::DetailsGridIn),
            );
            return;
        }
        const RISE: f32 = 24.0;
        const ROW_DELAY: u64 = 40;
        self.entered = true;
        ui.scene().node(self.root).opacity = 0.0;
        ui.animator()
            .animate(self.root, Target::Opacity(1.0), Animation::StartFade);
        let (top, columns) = (self.grid.top(), self.grid.columns());
        let rows: Vec<(NodeId, f32, u64)> = self
            .grid
            .tiles()
            .filter_map(|(at, tile)| {
                let row = (at / columns).checked_sub(top)?;
                Some((tile.root(), tile.at().1, row as u64))
            })
            .collect();
        for (node, y, row) in rows {
            ui.scene().node(node).y = y + RISE;
            ui.animator().play(
                Timeline::new()
                    .pause(Duration::from_millis(ROW_DELAY * row))
                    .tween(node, Target::Y(y), Animation::RowRise),
            );
        }
    }

    /// Another screen covers this one: the grid fades and grows a little (`ux.md` 4, row 11).
    fn leave(&mut self, ui: &mut Ui) {
        const GROWN: f32 = 1.04;
        ui.animator().play(
            Timeline::new()
                .tween(
                    self.content,
                    Target::Opacity(0.0),
                    Animation::DetailsGridOut,
                )
                .tween(
                    self.content,
                    Target::Scale(GROWN),
                    Animation::DetailsGridOut,
                ),
        );
    }

    fn update(&mut self, ui: &mut Ui) {
        let (width, look) = (ui.width(), ui.tile_look());
        if width != self.width {
            self.set_width(ui, width);
        }
        if look != self.look {
            self.look = look;
            self.grid.set_look(ui, look);
        }
        let changed = self.changed.take();
        if changed {
            self.follow_browser(ui, Step::Switch);
            let online = self.browser.visibility().show_online().get();
            if online != self.top_bar.is_online() {
                self.top_bar.set_online(ui, online);
            }
        }
        let held = ui.input().repeating().get();
        self.grid.set_held(ui, held);
        self.grid.update(ui);
        let entries = self.view.entries();
        let tiles = (self.grid.tiles()).filter_map(|(at, tile)| Some((tile, entries.get(at)?)));
        self.badges.update(ui, tiles);
        if changed {
            if let Some(at) = self.wanted_position() {
                self.grid.set_focus(ui, at, false);
                self.wanted = None;
            }
            let count = self.captions.games(self.view.category().count().get());
            if count != self.count {
                self.location.set_count(ui, &count);
                self.location.set_width(ui);
                self.count = count;
            }
            let active = self.filtering.active();
            if active != self.active {
                self.top_bar.set_filters(ui, active as usize);
                self.active = active;
            }
            self.set_empty(ui);
        }
        let sections = self.view.sections().get();
        if let Some(at) = self.jump.take().filter(|&at| at < sections.len()) {
            self.index.show(ui, &sections, at);
            self.set_part(ui, Part::Grid);
            self.grid.set_focus(ui, sections[at].first, true);
        }
        if self.grid.focused_id() != self.shown {
            self.follow_focus(ui);
        }
        if (self.moved || changed) && !held {
            self.rest(ui);
        }
        self.activity.update(ui, &mut self.top_bar);
        self.top_bar.update(ui);
        let status = self.location_status();
        self.location.set_status(ui, status);
        self.location.update(ui);
        self.marquee.update(ui);
        self.index.update(ui);
        self.backdrop.update(ui);
        if let Some(empty) = &mut self.empty {
            empty.update(ui);
        }
        let scene = ui.scene();
        self.leaving.retain(|grid| scene.get(grid.root()).is_some());
    }

    fn act(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        self.wanted = None;
        if let Action::Point(x, y) = *action {
            return self.point(ui, x, y);
        }
        // The job on the location line takes no focus; a click on it opens the Activity panel.
        if *action == Action::Click && self.location.on_status(ui.scene()) {
            return Transition::Open(Box::new(ActivityPanel::new(ui)));
        }
        // Y, or a letter typed on a keyboard, opens the search with that letter.
        let typed = match *action {
            Action::Search => Some(String::new()),
            Action::Text(letter) => Some(letter.to_string()),
            _ => None,
        };
        if let Some(typed) = typed {
            return Transition::Push(Box::new(SearchScreen::new(ui, &typed)));
        }
        if *action == Action::Click
            && let Some(at) = self.index.click(ui)
        {
            self.set_part(ui, Part::Grid);
            self.grid.set_focus(ui, at, true);
            return Transition::Stay;
        }
        let transition = match self.focus {
            Part::Grid => self.act_on_grid(action, ui),
            Part::TopBar => self.act_on_top_bar(action, ui),
            Part::Location => self.act_on_location(action, ui),
            Part::Empty => self.act_on_empty(action, ui),
        };
        match transition {
            Transition::Pass => self.act_on_rest(action, ui),
            transition => transition,
        }
    }

    fn hints(&self) -> Vec<Hint> {
        let texts = &self.captions.texts;
        let hint = |action, word| Hint {
            action,
            label: texts.get(word),
        };
        let mut hints = Vec::new();
        match self.focus {
            Part::Grid => match self.grid.focused() {
                Some(Entry::Game(_) | Entry::Copy(..)) => {
                    hints.push(hint(Action::Accept, Word::Details))
                }
                Some(Entry::Category(_) | Entry::All(_)) => {
                    hints.push(hint(Action::Accept, Word::Open))
                }
                None => {}
            },
            Part::Empty => hints.push(hint(Action::Accept, Word::Choose)),
            Part::TopBar => {
                match self.top_bar.focused() {
                    Some(TopItem::Switch) => hints.push(hint(Action::Accept, Word::Switch)),
                    Some(TopItem::Tab(_) | TopItem::BrowseBy) => {
                        hints.push(hint(Action::Accept, Word::Open))
                    }
                    _ => {}
                }
                hints.push(hint(Action::Back, Word::ToGrid));
            }
            Part::Location => match self.location.focused() {
                Some(Spot::Back) => hints.push(hint(Action::Accept, Word::Back)),
                _ => hints.push(hint(Action::Accept, Word::Open)),
            },
        }
        let below_top =
            self.view.is_all() || !matches!(self.view.category().name(), CategoryName::Tree(_));
        if below_top && self.focus != Part::TopBar {
            hints.push(hint(Action::Back, Word::Back));
        }
        hints.push(hint(Action::View, Word::View));
        hints.push(hint(Action::Search, Word::Search));
        if self.focus == Part::Grid && !self.view.sections().get().is_empty() {
            hints.push(hint(Action::PreviousSection, Word::Jump));
            hints.push(hint(Action::NextSection, Word::Jump));
        }
        hints.push(hint(Action::Home, Word::BrowseBy));
        hints.push(hint(Action::Menu, Word::Menu));
        hints
    }
}

/// What the grid area shows instead of tiles (`ux.md` 2.10, the cases for local games).
#[derive(Clone, Debug, PartialEq)]
enum Case {
    /// No games here; while the switch is on Local, a button shows the online games.
    Library { online: bool },
    /// A stick was searched and has no games: its id and name.
    Stick(SourceId, Arc<str>),
    /// No game is marked as a favourite.
    Favourites,
    /// Filters and source ticks leave no game; how many are active.
    Filtered { active: u32 },
    /// Online games are shown, but the online sources cannot be reached.
    Unreachable,
}

/// A button of the empty state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    ShowOnline,
    WhereGamesGo,
    Rescan,
    Help,
    ResetFilters,
    Retry,
    ShowLocal,
}

/// The empty state: headline, one sentence and buttons, centred in the grid area.
struct Empty {
    case: Case,
    root: NodeId,
    labels: [Label; 2],
    buttons: Vec<(Button, Choice)>,
    focus: Option<usize>,
}

impl Empty {
    /// The top of the headline.
    const TOP: f32 = 440.0;
    /// The widest the lines may be.
    const WIDTH: f32 = 1100.0;
    const GAP: f32 = 24.0;
    const BEFORE_BUTTONS: f32 = 48.0;

    fn new(ui: &mut Ui, parent: NodeId, case: Case, texts: &Texts) -> Empty {
        let (icon, headline, sentence, choices) = match &case {
            Case::Library { online } => (
                Icon::Disk,
                texts.get(Word::NoGamesYet).to_string(),
                texts.get(Word::NoGamesYetText).to_string(),
                if *online {
                    vec![Choice::WhereGamesGo]
                } else {
                    vec![Choice::ShowOnline, Choice::WhereGamesGo]
                },
            ),
            Case::Stick(_, name) => (
                Icon::Usb,
                texts.fill(Word::NoGamesOn, &[name.as_ref()]),
                texts.get(Word::LookedFor).to_string(),
                vec![Choice::Rescan, Choice::Help],
            ),
            Case::Favourites => (
                Icon::Star,
                texts.get(Word::NoFavourites).to_string(),
                texts.get(Word::NoFavouritesText).to_string(),
                Vec::new(),
            ),
            Case::Filtered { active } => (
                Icon::View,
                texts.get(Word::NoMatches).to_string(),
                match active {
                    1 => texts.get(Word::OneFilterActive).to_string(),
                    _ => texts.fill(Word::FiltersActive, &[&active.to_string()]),
                },
                vec![Choice::ResetFilters],
            ),
            Case::Unreachable => (
                Icon::CloudOff,
                texts.get(Word::Unreachable).to_string(),
                texts.get(Word::UnreachableText).to_string(),
                vec![Choice::Retry, Choice::ShowLocal],
            ),
        };
        let width = super::canvas_width(ui.scene());
        let scene = ui.scene();
        let root = scene.add(parent, NodeKind::Group);
        let size = theme::ICON_EMPTY;
        let at = ((width - size) / 2.0, Self::TOP - size - Self::GAP);
        add_icon(scene, root, icon, theme::TEXT_FAINT, at, size);
        let fit = Fit {
            width: Self::WIDTH,
            lines: 2,
            align: Align::Centre,
            ..Fit::default()
        };
        let mut y = Self::TOP;
        let labels = [
            (headline.as_str(), theme::DISPLAY_L, theme::TEXT),
            (sentence.as_str(), theme::BODY, theme::TEXT_DIM),
        ]
        .map(|(text, style, colour)| {
            let scene = ui.scene();
            let mut label = Label::new(scene, root, style, fit.clone());
            label.set_colour(scene, colour);
            label.set_text(ui, text, None);
            let (label_width, height) = label.size();
            set_position(ui.scene(), label.root(), (width - label_width) / 2.0, y);
            y += height + Self::GAP;
            label
        });
        let buttons: Vec<(Button, Choice)> = choices
            .into_iter()
            .map(|choice| {
                let (icon, word) = match choice {
                    Choice::ShowOnline => (Icon::Cloud, Word::ShowOnline),
                    Choice::WhereGamesGo => (Icon::Help, Word::WhereGamesGo),
                    Choice::Rescan => (Icon::Scan, Word::Rescan),
                    Choice::Help => (Icon::Help, Word::Help),
                    Choice::ResetFilters => (Icon::Refresh, Word::ResetFilters),
                    Choice::Retry => (Icon::Refresh, Word::Retry),
                    Choice::ShowLocal => (Icon::Device, Word::ShowLocalOnly),
                };
                let mut button = Button::new(ui, root, texts.get(word), Look::RAISED);
                button.set_icon(ui.scene(), Some(icon));
                (button, choice)
            })
            .collect();
        let total = buttons
            .iter()
            .map(|(button, _)| button.width() + Self::GAP)
            .sum::<f32>()
            - Self::GAP;
        let mut x = (width - total) / 2.0;
        y += Self::BEFORE_BUTTONS - Self::GAP;
        for (button, _) in &buttons {
            set_position(ui.scene(), button.root(), x, y);
            x += button.width() + Self::GAP;
        }
        Empty {
            case,
            root,
            labels,
            buttons,
            focus: None,
        }
    }

    /// Focuses a button; none takes the focus away.
    fn set_focus(&mut self, ui: &mut Ui, focus: Option<usize>) {
        let focus = focus.filter(|&at| at < self.buttons.len());
        for (at, (button, _)) in self.buttons.iter_mut().enumerate() {
            button.set_focus(ui, focus == Some(at));
        }
        self.focus = focus;
    }

    /// The next button to the right or to the left; the focus stays at the ends.
    fn move_focus(&mut self, ui: &mut Ui, right: bool) {
        let Some(at) = self.focus else {
            return;
        };
        let next = if right { at + 1 } else { at.wrapping_sub(1) };
        if next < self.buttons.len() {
            self.set_focus(ui, Some(next));
        }
    }

    /// Presses the focused button; returns what it stands for.
    fn press(&mut self, ui: &mut Ui) -> Option<Choice> {
        let (button, choice) = self.buttons.get_mut(self.focus?)?;
        (button.act(&Action::Accept, ui) == Handled::Yes).then_some(*choice)
    }

    fn update(&mut self, ui: &mut Ui) {
        for label in &mut self.labels {
            label.update(ui);
        }
        for (button, _) in &mut self.buttons {
            button.update(ui);
        }
    }
}

/// The words the library shows for categories, entries and counts; also what the grid's tiles show.
pub struct Captions {
    texts: Texts,
    /// For the names of sources at the top of the Folders tree.
    sources: Rc<ObservableVec<Rc<Source>>>,
    /// The state of those sources, where the grid shows them (`ux.md` 2.14).
    states: Option<Box<StateWords>>,
}

impl Captions {
    /// The words of `language`; `sources` gives the names of sticks and online sources.
    pub fn new(language: Language, sources: &Rc<ObservableVec<Rc<Source>>>) -> Captions {
        Captions {
            texts: Texts::new(language),
            sources: sources.clone(),
            states: None,
        }
    }

    /// With the words of the sources' state: the Folders tree's tiles show the scan state as their
    /// count and the marquee what a stick is prepared for.
    pub fn with_states(mut self, states: StateWords) -> Captions {
        self.states = Some(Box::new(states));
        self
    }

    /// The local source at the top of the Folders tree that `category` stands for.
    fn local_source(&self, category: &Category) -> Option<Rc<Source>> {
        let CategoryName::Source(id) = category.name() else {
            return None;
        };
        (self.sources.snapshot().into_iter())
            .find(|source| *source.id() == id && *source.kind() != SourceKind::Online)
    }

    /// The name of a source by its id (`Texts::source`); a stick that is gone is a USB stick.
    pub fn place(&self, id: &SourceId) -> String {
        let sources = self.sources.snapshot();
        match (sources.iter().find(|source| source.id() == id), id) {
            (Some(source), _) => self.texts.source(source),
            (None, SourceId::Online(key)) => key.0.to_string(),
            (None, SourceId::Device) => self.texts.get(Word::YourFolders).into(),
            (None, SourceId::Stick(_)) => self.texts.get(Word::UsbStick).into(),
        }
    }

    /// The name of a tree.
    pub fn tree(&self, tree: TreeId) -> &'static str {
        self.texts.get(match tree {
            TreeId::All => Word::AllGames,
            TreeId::RecentlyPlayed => Word::RecentlyPlayed,
            TreeId::Favourites => Word::Favourites,
            TreeId::RecentlyAdded => Word::RecentlyAdded,
            TreeId::Genres => Word::Genres,
            TreeId::Folders => Word::Folders,
            TreeId::Years => Word::Years,
            TreeId::Publishers => Word::Publishers,
            TreeId::Players => Word::Players,
            TreeId::AmigaModel => Word::AmigaModel,
            TreeId::Controls => Word::Controls,
            TreeId::Languages => Word::Languages,
            TreeId::AppsAndDemos => Word::AppsAndDemos,
        })
    }

    /// The name of a category: words, a year, or a text of the data such as a publisher or folder.
    pub fn category(&self, category: &Category) -> String {
        self.name(category.name())
    }

    /// The words for a category name; also for the values of the View panel's filters.
    pub fn name(&self, name: CategoryName) -> String {
        let texts = &self.texts;
        let word = match name {
            CategoryName::Tree(tree) => return self.tree(tree).into(),
            CategoryName::Genre(genre) => return self.genre(&genre),
            CategoryName::Decade(year) => return texts.fill(Word::Decade, &[&year.to_string()]),
            CategoryName::Year(year) => return year.0.to_string(),
            CategoryName::Text(text) => return text.to_string(),
            CategoryName::Language(language) => match &language.0 {
                b"cs" => Word::LanguageCs,
                b"da" => Word::LanguageDa,
                b"de" => Word::LanguageDe,
                b"el" => Word::LanguageEl,
                b"en" => Word::LanguageEn,
                b"es" => Word::LanguageEs,
                b"fi" => Word::LanguageFi,
                b"fr" => Word::LanguageFr,
                b"hu" => Word::LanguageHu,
                b"it" => Word::LanguageIt,
                b"nl" => Word::LanguageNl,
                b"no" => Word::LanguageNo,
                b"pl" => Word::LanguagePl,
                b"pt" => Word::LanguagePt,
                b"sv" => Word::LanguageSv,
                _ => return language.to_string().to_uppercase(),
            },
            CategoryName::Source(id) => return self.place(&id),
            CategoryName::Players(players) => match players {
                Players::One => Word::OnePlayer,
                Players::TwoTogether => Word::TwoPlayersTogether,
                Players::TwoInTurns => Word::TwoPlayersInTurns,
                Players::ThreeOrMore => Word::ThreeOrMorePlayers,
            },
            CategoryName::Model(model) => match model {
                AmigaModel::A500 => Word::ModelA500,
                AmigaModel::A500Plus => Word::ModelA500Plus,
                AmigaModel::A600 => Word::ModelA600,
                AmigaModel::A1200 => Word::ModelA1200,
                AmigaModel::A4000 => Word::ModelA4000,
                AmigaModel::Cd32 => Word::ModelCd32,
                AmigaModel::Cdtv => Word::ModelCdtv,
            },
            CategoryName::Control(control) => match control {
                ControlDevice::Joystick => Word::Joystick,
                ControlDevice::Mouse => Word::Mouse,
                ControlDevice::Keyboard => Word::Keyboard,
                ControlDevice::Cd32Pad => Word::Cd32Pad,
                ControlDevice::LightGun => Word::LightGun,
            },
            CategoryName::Kind(kind) => match kind {
                Kind::Game => Word::KindGames,
                Kind::Application => Word::Applications,
                Kind::Demo => Word::Demos,
                Kind::DiskMagazine => Word::DiskMagazines,
            },
        };
        texts.get(word).into()
    }

    /// The name of one genre of the tree of `metadata.md` 3.3; for one it does not know, the last
    /// part of its id ("run-and-gun" → "Run and gun").
    pub fn genre(&self, genre: &GenreId) -> String {
        const GENRES: [(&str, Word); 69] = [
            ("platform", Word::Platform),
            ("platform/jump-and-run", Word::JumpAndRun),
            ("platform/action", Word::ActionPlatform),
            ("platform/puzzle", Word::PuzzlePlatform),
            ("platform/single-screen", Word::SingleScreenPlatform),
            ("platform/cinematic", Word::CinematicPlatform),
            ("shooter", Word::Shooter),
            ("shooter/shmup", Word::ShootEmUp),
            ("shooter/shmup/horizontal", Word::Horizontal),
            ("shooter/shmup/vertical", Word::Vertical),
            ("shooter/shmup/other", Word::OtherShootEmUps),
            ("shooter/run-and-gun", Word::RunAndGun),
            ("shooter/top-down", Word::TopDownShooter),
            ("shooter/first-person", Word::FirstPersonShooter),
            ("shooter/gallery", Word::GalleryShooter),
            ("fighting", Word::Fighting),
            ("fighting/beat-em-up", Word::BeatEmUp),
            ("fighting/one-on-one", Word::OneOnOne),
            ("arcade", Word::Arcade),
            ("arcade/bat-and-ball", Word::BatAndBall),
            ("arcade/maze", Word::Maze),
            ("arcade/single-screen", Word::SingleScreenArcade),
            ("arcade/pinball", Word::Pinball),
            ("arcade/action", Word::OtherAction),
            ("action-adventure", Word::ActionAdventure),
            ("adventure", Word::Adventure),
            ("adventure/point-and-click", Word::PointAndClick),
            ("adventure/text", Word::TextAdventure),
            ("adventure/other", Word::OtherAdventure),
            ("rpg", Word::RolePlaying),
            ("rpg/dungeon", Word::Dungeon),
            ("rpg/party", Word::PartyRpg),
            ("rpg/action", Word::ActionRpg),
            ("strategy", Word::Strategy),
            ("strategy/real-time", Word::RealTime),
            ("strategy/turn-based", Word::TurnBased),
            ("strategy/wargames", Word::Wargames),
            ("strategy/economy", Word::Economy),
            ("strategy/tactics", Word::Tactics),
            ("simulation", Word::Simulation),
            ("simulation/flight", Word::Flight),
            ("simulation/vehicles", Word::Vehicles),
            ("simulation/life", Word::LifeSimulation),
            ("racing", Word::Racing),
            ("racing/behind-view", Word::BehindView),
            ("racing/top-down", Word::TopDownRacing),
            ("racing/motorbikes", Word::Motorbikes),
            ("racing/vehicular-combat", Word::VehicularCombat),
            ("sports", Word::Sports),
            ("sports/football", Word::Football),
            ("sports/football/action", Word::FootballAction),
            ("sports/football/management", Word::FootballManagement),
            ("sports/team", Word::TeamSports),
            ("sports/golf-cue-target", Word::GolfCueTarget),
            ("sports/racket", Word::Racket),
            ("sports/combat", Word::CombatSports),
            ("sports/multi-event", Word::MultiEvent),
            ("sports/other", Word::OtherSports),
            ("puzzle", Word::Puzzle),
            ("puzzle/falling-blocks", Word::FallingBlocks),
            ("puzzle/action", Word::ActionPuzzle),
            ("puzzle/logic", Word::LogicPuzzle),
            ("puzzle/word-quiz", Word::WordQuiz),
            ("board", Word::Board),
            ("board/board", Word::BoardGames),
            ("board/cards-casino", Word::CardsCasino),
            ("educational", Word::Educational),
            ("other", Word::Other),
            ("unknown", Word::GenreNotKnown),
        ];
        if let Some((_, word)) = GENRES.iter().find(|(id, _)| **id == *genre.0) {
            return self.texts.get(*word).into();
        }
        let last = genre
            .0
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .replace('-', " ");
        let mut chars = last.chars();
        chars
            .next()
            .map(|first| first.to_uppercase().chain(chars).collect())
            .unwrap_or_default()
    }

    /// What the generated cover of `game` says; above the title the name of its main genre, or
    /// its kind when it is not a game.
    pub fn cover(&self, game: &Game) -> CoverFacts {
        let genre = game
            .genre()
            .and_then(|genre| genre.0.split('/').next().map(Arc::<str>::from))
            .filter(|genre| !genre.is_empty());
        let label = match game.kind() {
            Kind::Game => genre
                .as_ref()
                .map(|genre| self.genre(&GenreId(genre.clone()))),
            Kind::Application => Some(self.texts.get(Word::Application).into()),
            Kind::Demo => Some(self.texts.get(Word::Demo).into()),
            Kind::DiskMagazine => Some(self.texts.get(Word::DiskMagazine).into()),
        };
        CoverFacts {
            title: game.title(),
            genre,
            label: label.map(Arc::from),
            year: game.year().map(|year| year.0),
            publisher: game.publisher(),
        }
    }

    /// A number with its digits grouped: "2,431".
    pub fn number(&self, number: u32) -> String {
        let digits = number.to_string();
        let mut text = String::with_capacity(digits.len() + digits.len() / 3);
        for (at, digit) in digits.chars().enumerate() {
            if at > 0 && (digits.len() - at).is_multiple_of(3) {
                text.push(',');
            }
            text.push(digit);
        }
        text
    }

    /// "1 game", "2,431 games".
    pub fn games(&self, count: u32) -> String {
        match count {
            1 => self.texts.get(Word::OneGame).into(),
            _ => self.texts.fill(Word::Games, &[&self.number(count)]),
        }
    }

    /// The name of an "All" tile: "All games" at the top of a tree, else "All Shooter".
    fn all(&self, category: &Category) -> String {
        match category.name() {
            CategoryName::Tree(_) => self.texts.get(Word::AllGames).into(),
            _ => self.texts.fill(Word::AllOf, &[&self.category(category)]),
        }
    }

    /// The marquee's title and fact line for an entry: `year · genre path · publisher` for a game,
    /// `n games · m sub-categories` for a category.
    fn lines(&self, entry: &Entry) -> (String, String) {
        const DOT: &str = " · ";
        const PATH: &str = " › ";
        match entry {
            Entry::Game(game) | Entry::Copy(game, _) => {
                let genre = game.genre().map(|genre| {
                    let id = &genre.0;
                    id.match_indices('/')
                        .map(|(end, _)| &id[..end])
                        .chain([&**id])
                        .map(|part| self.genre(&GenreId(part.into())))
                        .collect::<Vec<_>>()
                        .join(PATH)
                });
                let facts = [
                    game.year().map(|year| year.0.to_string()),
                    genre,
                    game.publisher().map(|publisher| publisher.to_string()),
                ];
                let facts: Vec<String> = facts.into_iter().flatten().collect();
                (game.title().to_string(), facts.join(DOT))
            }
            Entry::Category(category) => {
                let mut facts = self.games(category.count().get());
                let below = category.children().len();
                if below > 0 {
                    let genres = matches!(
                        category.name(),
                        CategoryName::Genre(_) | CategoryName::Tree(TreeId::Genres)
                    );
                    let (one, more) = if genres {
                        (Word::OneSubGenre, Word::SubGenres)
                    } else {
                        (Word::OneSubCategory, Word::SubCategories)
                    };
                    facts.push_str(DOT);
                    facts.push_str(&match below {
                        1 => self.texts.get(one).into(),
                        _ => self.texts.fill(more, &[&self.number(below as u32)]),
                    });
                }
                // "412 games · 3 sub-categories · Prepared for the THEA1200: ARL and Carousel".
                let stick = self
                    .local_source(category)
                    .filter(|source| *source.kind() == SourceKind::Stick);
                if let (Some(stick), Some(states)) = (stick, &self.states) {
                    facts.push_str(DOT);
                    facts.push_str(&states.prepared(&stick, false).0);
                }
                (self.category(category), facts)
            }
            Entry::All(category) => (self.all(category), self.games(category.count().get())),
        }
    }
}

/// Covers for games; a mosaic of covers, the name and the count for categories; the dots, the name
/// and the count for "All".
impl Faces<Entry> for Rc<Captions> {
    fn id(&self, entry: &Entry) -> EntryId {
        entry.id()
    }

    fn face(&self, entry: &Entry) -> Face {
        match entry {
            Entry::Game(game) | Entry::Copy(game, _) => Face::game(game, self),
            Entry::Category(category) => Face::Category {
                covers: category
                    .mosaic()
                    .get()
                    .iter()
                    .filter_map(|game| match Face::game(game, self) {
                        Face::Cover(source) => Some(source),
                        Face::Category { .. } => None,
                    })
                    .collect(),
                name: self.category(category).into(),
                // A game folder's or stick's tile counts with its scan state: "412 games",
                // "scanning · 62 %", "never scanned".
                count: match (self.local_source(category), &self.states) {
                    (Some(source), Some(states)) => states.scan(&source, false).0.into(),
                    _ => self.games(category.count().get()).into(),
                },
            },
            Entry::All(category) => Face::Category {
                covers: Vec::new(),
                name: self.all(category).into(),
                count: self.games(category.count().get()).into(),
            },
        }
    }

    fn watch(&self, entry: &Entry, watch: &Watch) -> Subscriptions {
        let mut subscriptions = Subscriptions::default();
        match entry {
            Entry::Game(game) | Entry::Copy(game, _) => {
                // What the cover shows, also a generated one.
                subscriptions.add(watch.on_some(game.changed(), |change| {
                    matches!(
                        change,
                        GameChange::Cover
                            | GameChange::Title
                            | GameChange::Kind
                            | GameChange::Genre
                            | GameChange::Year
                            | GameChange::Publisher
                    )
                }))
            }
            Entry::Category(category) => {
                subscriptions.add(watch.on(category.count().changed()));
                subscriptions.add(watch.on(category.mosaic().changed()));
                if let Some(source) = self.local_source(category) {
                    subscriptions.add(watch.on(source.changed()));
                }
            }
            Entry::All(category) => subscriptions.add(watch.on(category.count().changed())),
        }
        subscriptions
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::Instant;

    use arl_core::Environment;
    use arl_model::{
        Availability, Cover, DownloadPhase, FileRef, Game, GameId, GameKey, GameRow, HardFile,
        Library, MatchState, Media, MetadataState, ParsedName, RelPath, StickId, Timestamp,
        VariantId, VariantRow, Year,
    };
    use arl_observable::Turn;

    use super::*;
    use crate::HeadlessDisplay;
    use crate::texture::tests::Folder;

    pub(crate) fn stick() -> SourceId {
        SourceId::Stick(StickId([1; 16]))
    }

    /// A game on the stick with one copy; `genre` as in "shooter/run-and-gun".
    pub(crate) fn add(library: &Library, id: u32, title: &str, genre: Option<&str>) -> Rc<Game> {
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
        let game = GameRow {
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
            genre: genre.map(|genre| GenreId(genre.into())),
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
        library.add(variant, game).0
    }

    /// The entry id of a game: the kind (1) in the top bits, then the game id (K.28).
    fn game_entry(id: u32) -> EntryId {
        EntryId(1 << 60 | u64::from(id))
    }

    /// The library screen on a headless display, driven like the main loop drives it.
    struct Bench {
        ui: Ui,
        screen: LibraryScreen,
        _folder: Folder,
    }

    impl Bench {
        /// Waits for the database; `prepare` runs before the screen is made.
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
            let mut screen = LibraryScreen::new(&mut ui);
            screen.enter(&mut ui);
            let mut bench = Bench {
                ui,
                screen,
                _folder: folder,
            };
            bench.pass();
            bench
        }

        /// One pass of the loop: worker results and the end of the turn, then the screen applies them.
        fn pass(&mut self) {
            self.ui.app().pump(Duration::from_millis(50));
            self.screen.update(&mut self.ui);
        }

        fn act(&mut self, action: Action) -> Transition {
            let transition = self.screen.act(&action, &mut self.ui);
            self.pass();
            transition
        }

        fn app(&self) -> Rc<App> {
            self.ui.app().clone()
        }

        fn focused(&self) -> Option<EntryId> {
            self.screen.grid.focused_id()
        }

        /// The path of the view: the ids of the categories below the tree's root.
        fn path(&self) -> Vec<String> {
            let path = self.screen.browser.path();
            path[1..]
                .iter()
                .map(|node| node.id().0.to_string())
                .collect()
        }

        /// Moves the focus to the entry whose marquee title is `title`.
        fn focus_on(&mut self, title: &str) {
            let entries = self.screen.view.entries().snapshot();
            let at = entries
                .iter()
                .position(|entry| self.screen.captions.lines(entry).0 == title)
                .unwrap_or_else(|| panic!("{title} is in the view"));
            self.screen.grid.set_focus(&mut self.ui, at, false);
            self.pass();
        }
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            self.ui.app().shutdown();
        }
    }

    #[test]
    fn the_location_line_says_a_running_scan_and_gives_way_to_the_path() {
        let mut bench = Bench::new("library-location-status", |_| {});
        let status = |title: &str| Status {
            title: title.into(),
            short: "Scanning".into(),
            percent: Some("62 %".into()),
            left: Some("about 2 min left".into()),
        };
        let location = &mut bench.screen.location;
        location.set_status(&mut bench.ui, Some(status("Scanning GAMES-2")));
        assert_eq!(
            location.status(),
            "Scanning GAMES-2 · 62 % · about 2 min left"
        );
        // Too long for the room the path keeps: the time left goes, then the name.
        let long = format!("Scanning {}", "GAMES-2 ".repeat(8));
        location.set_status(&mut bench.ui, Some(status(&long)));
        assert_eq!(location.status(), "Scanning · 62 %");
        // The pointer over it: a click opens the Activity panel.
        location.set_status(&mut bench.ui, Some(status("Scanning GAMES-22")));
        let width = crate::screen::canvas_width(bench.ui.scene());
        let point = Action::Point(width - theme::SAFE_X - 300.0, LocationLine::Y + 20.0);
        location.act(&point, &mut bench.ui);
        assert!(location.on_status(bench.ui.scene()));
        bench.screen.location.set_status(&mut bench.ui, None);
        assert_eq!(bench.screen.location.status(), "");
    }

    #[test]
    fn a_stick_in_the_folders_tree_tells_its_scan_and_what_it_is_prepared_for() {
        let folder = Folder::new("library-folders-states");
        let root = folder.0.join("stick");
        std::fs::create_dir_all(&root).unwrap();
        let mut bench = Bench::new("library-folders-states", |app| {
            let source = Source::new(
                stick(),
                SourceKind::Stick,
                "GAMES-1".into(),
                Some(root.as_path().into()),
                None,
            );
            app.library().sources().push(source);
            add(app.library(), 1, "Alpha", None);
        });
        bench.app().browser().open(TreeId::Folders);
        bench.pass();
        bench.focus_on("GAMES-1");
        let facts = bench.screen.marquee.facts().to_owned();
        assert!(facts.starts_with("1 game"), "{facts}");
        assert!(
            facts.ends_with("· Not prepared for the THEA1200"),
            "{facts}"
        );
        // The tile counts with the scan state: never scanned yet.
        let entries = bench.screen.view.entries().snapshot();
        let tile = (entries.iter())
            .map(|entry| bench.screen.captions.face(entry))
            .find_map(|face| match face {
                Face::Category { name, count, .. } if &*name == "GAMES-1" => Some(count),
                _ => None,
            });
        assert_eq!(tile.as_deref(), Some("never scanned"));
    }

    #[test]
    fn a_enters_a_category_and_b_returns_to_its_tile() {
        let mut bench = Bench::new("library-enter", |app| {
            let library = app.library();
            add(library, 1, "Turrican", Some("shooter/run-and-gun"));
            add(library, 2, "Alien Breed", Some("shooter/top-down"));
            add(library, 3, "Chaos Engine", Some("shooter/top-down"));
            add(library, 4, "Zool", Some("platform/jump-and-run"));
            add(library, 5, "Lemmings", Some("puzzle/action"));
            app.browser().open(TreeId::Genres);
        });
        // All games, Platform, Shooter, Puzzle.
        assert_eq!(bench.screen.view.entries().len(), 4);
        assert_eq!(bench.screen.location.path(), "Genres");
        assert_eq!(
            bench.screen.top_bar.current_tab(),
            TopItem::Tab(TreeId::Genres)
        );
        bench.focus_on("Shooter");
        let shooter = bench.focused();
        assert!(matches!(bench.act(Action::Accept), Transition::Stay));
        assert_eq!(bench.path(), ["genre:shooter"]);
        assert_eq!(bench.screen.location.path(), "Genres › Shooter");
        // All Shooter, Run and gun, Top-down and isometric.
        assert_eq!(bench.screen.view.entries().len(), 3);
        assert_eq!(bench.screen.grid.focused_index(), Some(0));
        assert!(bench.screen.marquee.title().contains("Shooter"));
        assert!(bench.screen.marquee.facts().contains("3 games"));
        bench.focus_on("Top-down and isometric");
        let top_down = bench.focused();
        bench.act(Action::Accept);
        assert_eq!(bench.path(), ["genre:shooter", "genre:shooter/top-down"]);
        assert_eq!(bench.screen.view.entries().len(), 2);
        assert_eq!(bench.screen.count, "2 games");
        // A on a game opens its page.
        bench.focus_on("Chaos Engine");
        assert!(matches!(bench.act(Action::Accept), Transition::Push(_)));
        // B goes up level by level, each time to the tile it came from.
        assert!(matches!(bench.act(Action::Back), Transition::Stay));
        assert_eq!(bench.path(), ["genre:shooter"]);
        assert_eq!(bench.focused(), top_down);
        bench.act(Action::Back);
        assert!(bench.path().is_empty());
        assert_eq!(bench.focused(), shooter);
        assert!(bench.screen.marquee.title().contains("Shooter"));
        // The "All" tile shows the games below; B comes back to it.
        bench.focus_on("All games");
        let all = bench.focused();
        bench.act(Action::Accept);
        assert!(bench.screen.view.is_all());
        assert_eq!(bench.screen.view.entries().len(), 5);
        bench.act(Action::Back);
        assert!(!bench.screen.view.is_all());
        assert_eq!(bench.focused(), all);
        // At the top of the tree, B goes to the tree's tab; the grid keeps its focus.
        assert!(matches!(bench.act(Action::Back), Transition::Stay));
        assert_eq!(bench.screen.focus, Part::TopBar);
        assert_eq!(
            bench.screen.top_bar.focused(),
            Some(TopItem::Tab(TreeId::Genres))
        );
        assert_eq!(bench.focused(), all);
        // The old grids are gone once they have played their way out.
        let mut scene = mem::take(bench.ui.scene());
        let start = Instant::now();
        bench.ui.animator().advance(start, &mut scene);
        bench
            .ui
            .animator()
            .advance(start + Duration::from_secs(1), &mut scene);
        *bench.ui.scene() = scene;
        bench.pass();
        assert!(bench.screen.leaving.is_empty());
        let grids = bench.ui.scene().get(bench.screen.grids).unwrap();
        assert_eq!(grids.children(), [bench.screen.grid.root()]);
    }

    #[test]
    fn the_focus_of_the_last_session_comes_back_when_its_game_arrives() {
        let mut bench = Bench::new("library-session", |app| {
            add(app.library(), 1, "Agony", None);
            add(app.library(), 2, "Brat", None);
            app.session()
                .set_focused(Some((game_entry(7), TitleKey::of("Zool"))));
        });
        assert_eq!(bench.focused(), Some(game_entry(1)));
        assert!(bench.screen.marquee.title().contains("Agony"));
        // The session keeps the wish while the game is not there.
        let wanted = bench.app().session().focused().map(|(id, _)| id);
        assert_eq!(wanted, Some(game_entry(7)));
        for id in 10..20 {
            add(bench.app().library(), id, &format!("Game {id}"), None);
        }
        bench.pass();
        assert_eq!(bench.focused(), Some(game_entry(1)));
        add(bench.app().library(), 7, "Zool", None);
        bench.pass();
        assert_eq!(bench.focused(), Some(game_entry(7)));
        assert!(bench.screen.marquee.title().contains("Zool"));
        // From now on the session follows the focus.
        bench.act(Action::Left);
        let focused = bench.app().session().focused().map(|(id, _)| id);
        assert_eq!(focused, bench.focused());
        assert_ne!(focused, Some(game_entry(7)));
    }

    #[test]
    fn a_game_found_by_its_title_takes_the_focus_but_not_after_the_user_moved() {
        // A rebuilt database gave the game another id; the title finds it.
        let mut bench = Bench::new("library-title", |app| {
            add(app.library(), 1, "Agony", None);
            add(app.library(), 2, "Brat", None);
            app.session()
                .set_focused(Some((game_entry(99), TitleKey::of("Zool"))));
        });
        add(bench.app().library(), 3, "Zool", None);
        bench.pass();
        assert_eq!(bench.focused(), Some(game_entry(3)));
        // Once the user moved, a game arriving later does not take the focus.
        let mut bench = Bench::new("library-moved", |app| {
            add(app.library(), 1, "Agony", None);
            add(app.library(), 2, "Brat", None);
            app.session()
                .set_focused(Some((game_entry(7), TitleKey::of("Zool"))));
        });
        bench.act(Action::Right);
        assert_eq!(bench.focused(), Some(game_entry(2)));
        add(bench.app().library(), 7, "Zool", None);
        bench.pass();
        assert_eq!(bench.focused(), Some(game_entry(2)));
    }

    #[test]
    fn added_tiles_do_not_move_the_focus() {
        let mut bench = Bench::new("library-added", |app| {
            for (id, title) in [(1, "Agony"), (2, "Brat"), (3, "Cadaver"), (4, "Dune")] {
                add(app.library(), id, title, None);
            }
        });
        bench.focus_on("Cadaver");
        let library = bench.app().library().clone();
        add(&library, 5, "Alien Breed", None);
        add(&library, 6, "Bubba 'n' Stix", None);
        add(&library, 7, "Elite", None);
        bench.pass();
        assert_eq!(bench.focused(), Some(game_entry(3)));
        assert_eq!(bench.screen.grid.focused_index(), Some(4));
        assert!(bench.screen.marquee.title().contains("Cadaver"));
        assert!(bench.screen.count.contains('7'));
        // When the focused game goes, its neighbour takes the focus.
        library.remove_variant(VariantId(3));
        bench.pass();
        assert_eq!(bench.focused(), Some(game_entry(4)));
        assert!(bench.screen.marquee.title().contains("Dune"));
    }

    #[test]
    fn edges_lead_to_the_top_bar_or_nudge() {
        // Seven columns: a row of seven and one of three.
        let mut bench = Bench::new("library-edges", |app| {
            for id in 1..=10 {
                add(app.library(), id, &format!("Game {id:02}"), None);
            }
        });
        assert_eq!(bench.screen.grid.columns(), 7);
        // Left at the first column only nudges; Up goes to the top bar, nothing on the location line
        // of a tree's top level can take the focus.
        assert!(matches!(bench.act(Action::Left), Transition::Stay));
        assert_eq!(bench.screen.focus, Part::Grid);
        bench.act(Action::Up);
        assert_eq!(bench.screen.focus, Part::TopBar);
        assert!(matches!(
            bench.screen.top_bar.focused(),
            Some(TopItem::Tab(_))
        ));
        assert!(
            bench
                .screen
                .hints()
                .iter()
                .any(|hint| hint.action == Action::Back)
        );
        bench.act(Action::Down);
        assert_eq!(bench.screen.focus, Part::Grid);
        assert_eq!(bench.screen.top_bar.focused(), None);
        assert_eq!(bench.focused(), Some(game_entry(1)));
        // Right at the last column and Down at the last row stay.
        bench.screen.grid.set_focus(&mut bench.ui, 6, false);
        assert!(matches!(bench.act(Action::Right), Transition::Stay));
        assert_eq!(bench.screen.grid.focused_index(), Some(6));
        bench.act(Action::Down);
        assert_eq!(bench.screen.grid.focused_index(), Some(9));
        assert!(matches!(bench.act(Action::Down), Transition::Stay));
        assert_eq!(bench.screen.grid.focused_index(), Some(9));
        // A game is not a category: A keeps the view.
        bench.act(Action::Accept);
        assert!(bench.path().is_empty());
        assert_eq!(bench.screen.view.entries().len(), 10);
    }

    #[test]
    fn online_games_have_a_badge_and_their_state_in_the_marquee() {
        use crate::widget::badge::Mark;
        use crate::widget::download_button::tests::{amigaland, online_game};
        let mut bench = Bench::new("t53-library", |app| {
            add(app.library(), 1, "Agony", None);
            online_game(app.library());
            let site = Source::new(
                amigaland(),
                SourceKind::Online,
                "Amigaland".into(),
                None,
                None,
            );
            app.library().sources().push(site);
            app.browser().visibility().show_online().set(true);
        });
        bench.pass();
        let entries = bench.screen.view.entries().snapshot();
        let marks: Vec<(String, Option<Mark>)> = (bench.screen.grid.tiles())
            .map(|(at, tile)| {
                let title = bench.screen.captions.lines(&entries[at]).0;
                let mark = bench.screen.badges.of(tile).and_then(|badge| badge.mark());
                (title, mark)
            })
            .collect();
        assert!(marks.contains(&("Agony".into(), None)), "{marks:?}");
        assert!(
            marks.contains(&("Nebula Run".into(), Some(Mark::Cloud))),
            "{marks:?}"
        );
        bench.focus_on("Nebula Run");
        assert_eq!(bench.screen.marquee.facts(), "Online · Amigaland · 1.2 MB");
        // The fact line follows the download; drawn, it lies over no other text or icon.
        let entries = bench.screen.view.entries().snapshot();
        let copy = entries.iter().find_map(|entry| match entry {
            Entry::Game(game) if &*game.title() == "Nebula Run" => game.variants().get(0),
            _ => None,
        });
        // A source that names no size: no "0 KB".
        let unknown = Availability::Online { size: 0 };
        copy.as_ref().unwrap().set_availability(unknown);
        for _ in 0..3 {
            bench.ui.settle();
            bench.pass();
        }
        let facts = bench.screen.marquee.facts();
        assert!(
            facts.contains("Amigaland") && !facts.contains("KB"),
            "{facts}"
        );
        for phase in [DownloadPhase::Downloading, DownloadPhase::Adding] {
            let downloading = Availability::Downloading {
                progress: 0.42,
                phase,
            };
            copy.as_ref().unwrap().set_availability(downloading);
            for _ in 0..3 {
                bench.ui.settle();
                bench.pass();
            }
            assert!(!bench.screen.marquee.facts().starts_with("Online"));
            assert_eq!(bench.ui.scene().overlapping_texts(), [], "{phase:?}");
        }
        // Once the jobs of the start have ended, the top bar shows no activity.
        let deadline = Instant::now() + Duration::from_secs(5);
        while !bench.app().jobs().running().is_empty() {
            assert!(Instant::now() < deadline, "the start-up jobs did not end");
            bench.app().wait(Some(Duration::from_millis(5)));
            bench.pass();
        }
        bench.pass();
        assert_eq!(bench.screen.activity.text(), "");
    }

    #[test]
    fn the_switch_in_the_top_bar_shows_online_games() {
        let mut bench = Bench::new("library-switch", |app| {
            add(app.library(), 1, "Agony", None);
        });
        bench.act(Action::Up);
        bench
            .screen
            .top_bar
            .set_focus(&mut bench.ui, Some(TopItem::Switch));
        // The switch turns at once, with no question first.
        assert!(matches!(bench.act(Action::Accept), Transition::Stay));
        assert!(bench.app().browser().visibility().show_online().get());
        assert!(bench.screen.top_bar.is_online());
        bench.act(Action::Accept);
        assert!(!bench.app().browser().visibility().show_online().get());
        bench.act(Action::Back);
        assert_eq!(bench.screen.focus, Part::Grid);
    }

    #[test]
    fn empty_states_for_local_games() {
        let mut bench = Bench::new("library-empty", |app| {
            app.settings().online.confirmed.set(true);
        });
        let case = |bench: &Bench| bench.screen.empty.as_ref().map(|empty| empty.case.clone());
        assert_eq!(case(&bench), Some(Case::Library { online: false }));
        assert_eq!(bench.screen.focus, Part::Empty);
        // "Show online games" turns the switch on; the button goes.
        bench.act(Action::Accept);
        assert!(bench.app().browser().visibility().show_online().get());
        assert_eq!(case(&bench), Some(Case::Library { online: true }));
        assert_eq!(bench.screen.empty.as_ref().unwrap().buttons.len(), 1);
        assert!(matches!(bench.act(Action::Accept), Transition::Open(_)));
        // A stick that was searched without finding games.
        let source = Source::new(stick(), SourceKind::Stick, "GAMES-1".into(), None, None);
        source.set_state(SourceState::Scanning {
            done: 0,
            total: None,
        });
        bench.app().library().sources().push(source.clone());
        bench.pass();
        assert_eq!(case(&bench), None, "games may still come");
        source.set_state(SourceState::Ready);
        bench.pass();
        assert_eq!(case(&bench), Some(Case::Stick(stick(), "GAMES-1".into())));
        assert_eq!(bench.screen.focus, Part::Empty);
        // A game arrives: the grid takes the place and the focus.
        add(bench.app().library(), 1, "Agony", None);
        bench.pass();
        assert_eq!(case(&bench), None);
        assert_eq!(bench.screen.focus, Part::Grid);
        assert_eq!(bench.focused(), Some(game_entry(1)));
        // Favourites without favourites.
        bench.app().browser().open(TreeId::Favourites);
        bench.pass();
        assert_eq!(case(&bench), Some(Case::Favourites));
        assert!(bench.screen.empty.as_ref().unwrap().buttons.is_empty());
        assert_eq!(bench.screen.location.path(), "Favourites");
        // Without a button the focus is on the tree's tab.
        assert_eq!(bench.screen.focus, Part::TopBar);
        assert_eq!(
            bench.screen.top_bar.focused(),
            Some(TopItem::Tab(TreeId::Favourites))
        );
    }

    #[test]
    fn back_from_a_sub_genre_or_a_sub_folder_goes_to_the_parent() {
        let mut bench = Bench::new("navigation-back", |app| {
            let library = app.library();
            add(library, 1, "Turrican", Some("shooter/run-and-gun"));
            add(library, 2, "Shooters/Alien Breed", Some("shooter/top-down"));
            add(
                library,
                3,
                "Shooters/Chaos Engine",
                Some("shooter/top-down"),
            );
            add(library, 4, "Zool", Some("platform/jump-and-run"));
            app.browser().open(TreeId::Genres);
        });
        // No Back button at the top level: Up from the grid goes to the top bar.
        bench.act(Action::Up);
        assert_eq!(bench.screen.focus, Part::TopBar);
        bench.act(Action::Down);
        bench.focus_on("Shooter");
        let shooter = bench.focused();
        bench.act(Action::Accept);
        bench.focus_on("Top-down and isometric");
        let top_down = bench.focused();
        bench.act(Action::Accept);
        assert_eq!(bench.path(), ["genre:shooter", "genre:shooter/top-down"]);
        // Up from the first tile: the Back button above it. A climbs one level and keeps the focus
        // on the Back button; at the top level it is gone and the grid has the focus again.
        bench.screen.grid.set_focus(&mut bench.ui, 0, false);
        bench.act(Action::Up);
        assert_eq!(bench.screen.focus, Part::Location);
        assert_eq!(bench.screen.location.focused(), Some(Spot::Back));
        assert_eq!(bench.screen.hints()[0].label, "Back");
        bench.act(Action::Accept);
        assert_eq!(bench.path(), ["genre:shooter"]);
        assert_eq!(bench.focused(), top_down);
        assert_eq!(bench.screen.location.focused(), Some(Spot::Back));
        bench.act(Action::Accept);
        assert!(bench.path().is_empty());
        assert_eq!(bench.screen.focus, Part::Grid);
        assert_eq!(bench.focused(), shooter);
        // A part of the path opens its level at once, with the focus on the way down.
        bench.act(Action::Accept);
        bench.focus_on("Top-down and isometric");
        bench.act(Action::Accept);
        bench.act(Action::Up);
        bench.act(Action::Right);
        assert_eq!(bench.screen.location.focused(), Some(Spot::Level(0)));
        bench.act(Action::Accept);
        assert!(bench.path().is_empty());
        assert_eq!(bench.focused(), shooter);
        assert_eq!(bench.screen.focus, Part::Grid);

        // Folders: the stick › Games › Shooters; B and the Back button go to the parent folder.
        bench.screen.top_bar.set_focus(&mut bench.ui, None);
        bench.app().browser().open(TreeId::Folders);
        bench.pass();
        assert_eq!(
            bench.screen.top_bar.current_tab(),
            TopItem::Tab(TreeId::Folders)
        );
        for folder in ["USB stick", "Games"] {
            bench.focus_on(folder);
            bench.act(Action::Accept);
        }
        let games = bench.path();
        assert_eq!(games.len(), 2, "{games:?}");
        bench.focus_on("Shooters");
        let shooters = bench.focused();
        bench.act(Action::Accept);
        assert_eq!(bench.path().len(), 3);
        assert!(bench.screen.location.path().ends_with("Games › Shooters"));
        bench.act(Action::Back);
        assert_eq!(bench.path(), games);
        assert_eq!(bench.focused(), shooters);
        bench.act(Action::Accept);
        bench.act(Action::Point(theme::SAFE_X + 10.0, LocationLine::Y + 10.0));
        assert_eq!(bench.screen.location.focused(), Some(Spot::Back));
        bench.act(Action::Click);
        assert_eq!(bench.path(), games);
        assert_eq!(bench.focused(), shooters);
    }

    #[test]
    fn home_goes_to_the_tabs_and_a_tab_to_the_top_of_its_tree() {
        let mut bench = Bench::new("navigation-home", |app| {
            add(app.library(), 1, "Turrican", Some("shooter/run-and-gun"));
            add(app.library(), 2, "Zool", Some("platform/jump-and-run"));
        });
        // The first start shows All games.
        assert_eq!(bench.app().browser().state().tree, TreeId::All);
        bench.act(Action::Home);
        assert_eq!(bench.screen.focus, Part::TopBar);
        assert_eq!(
            bench.screen.top_bar.focused(),
            Some(TopItem::Tab(TreeId::All))
        );
        // HOME on the current tree's tab goes back to the grid.
        bench.act(Action::Home);
        assert_eq!(bench.screen.focus, Part::Grid);
        bench.act(Action::Home);
        bench
            .screen
            .top_bar
            .set_focus(&mut bench.ui, Some(TopItem::Tab(TreeId::Genres)));
        bench.act(Action::Accept);
        assert_eq!(bench.screen.focus, Part::Grid);
        assert_eq!(
            bench.screen.top_bar.current_tab(),
            TopItem::Tab(TreeId::Genres)
        );
        assert_eq!(bench.screen.grid.focused_index(), Some(0));
        bench.focus_on("Shooter");
        bench.act(Action::Accept);
        // The current tree's tab: back to its top level.
        bench.act(Action::Home);
        assert_eq!(
            bench.screen.top_bar.focused(),
            Some(TopItem::Tab(TreeId::Genres))
        );
        bench.act(Action::Accept);
        assert!(bench.path().is_empty());
        assert_eq!(bench.screen.focus, Part::Grid);
        // The tabs are clicked like any item.
        let (x, _) = bench
            .screen
            .top_bar
            .place(bench.ui.scene(), TopItem::Tab(TreeId::All));
        bench.act(Action::Point(x + 10.0, theme::SAFE_Y + 10.0));
        bench.act(Action::Click);
        assert_eq!(
            bench.screen.top_bar.current_tab(),
            TopItem::Tab(TreeId::All)
        );
    }

    fn captions() -> Captions {
        Captions::new(Language(*b"en"), &ObservableVec::new())
    }

    #[test]
    fn numbers_and_counts_read_well() {
        let captions = captions();
        let cases = [
            (0, "0"),
            (7, "7"),
            (999, "999"),
            (1000, "1,000"),
            (2431, "2,431"),
            (1_234_567, "1,234,567"),
        ];
        for (number, text) in cases {
            assert_eq!(captions.number(number), text);
        }
        assert_eq!(captions.games(1), "1 game");
        assert!(captions.games(2431).contains("2,431"));
    }

    #[test]
    fn a_generated_cover_names_the_main_genre_year_and_publisher() {
        let library = Library::new(&Turn::new());
        let game = add(&library, 1, "Solar Sails", Some("platform/jump-and-run"));
        game.set_year(Some(Year(1991)));
        game.set_publisher(Some("Orbit Works".into()));
        let cover = captions().cover(&game);
        assert_eq!(&*cover.title, "Solar Sails");
        assert_eq!(cover.genre.as_deref(), Some("platform"));
        assert_eq!(cover.label.as_deref(), Some("Platform"));
        assert_eq!(
            (cover.year, cover.publisher.as_deref()),
            (Some(1991), Some("Orbit Works"))
        );
        // Other kinds say what they are; without a genre there is no label.
        game.set_kind(Kind::DiskMagazine);
        assert_eq!(
            captions().cover(&game).label.as_deref(),
            Some("Disk magazine")
        );
        game.set_kind(Kind::Game);
        game.set_genre(None);
        let cover = captions().cover(&game);
        assert_eq!((cover.genre, cover.label), (None, None));
    }

    #[test]
    fn genres_have_names_also_unknown_ones() {
        let captions = captions();
        let name = |id: &str| captions.genre(&GenreId(id.into()));
        assert_eq!(name("shooter/shmup"), "Shoot 'em up");
        assert_eq!(name("rpg"), "Role-playing");
        assert_eq!(name("sports/curling-on-ice"), "Curling on ice");
        assert_eq!(name(""), "");
    }

    #[test]
    fn the_fact_line_of_a_game_gives_year_genre_path_and_publisher() {
        let library = Library::new(&Turn::new());
        let game = add(&library, 1, "Solar Sails", Some("platform/jump-and-run"));
        game.set_year(Some(Year(1991)));
        game.set_publisher(Some("Orbit Works".into()));
        let (title, facts) = captions().lines(&Entry::Game(game.clone()));
        assert_eq!(title, "Solar Sails");
        let at = |part: &str| {
            facts
                .find(part)
                .unwrap_or_else(|| panic!("{part} in {facts}"))
        };
        assert!(at("1991") < at("Platform › Jump and run"));
        assert!(at("Platform › Jump and run") < at("Orbit Works"));
        // Without facts the line is empty.
        game.set_year(None);
        game.set_publisher(None);
        game.set_genre(None);
        assert_eq!(captions().lines(&Entry::Game(game)).1, "");
    }

    #[test]
    fn empty_states_for_filters_and_unreachable_sources() {
        let mut bench = Bench::new("library-empty-more", |app| {
            add(app.library(), 1, "Agony", None);
        });
        let case = |bench: &Bench| bench.screen.empty.as_ref().map(|empty| empty.case.clone());
        assert_eq!(case(&bench), None);
        // The filters count every game: the grid opens without them.
        assert!(bench.app().browser().made_filters().is_none());
        // A filter that leaves nothing: Reset filters brings the games back.
        let filters = bench.app().browser().filters().clone();
        filters.set_ticked(
            arl_model::FilterId::Favourite,
            &[arl_model::FacetValue::Yes],
        );
        bench.pass();
        assert_eq!(case(&bench), Some(Case::Filtered { active: 1 }));
        assert_eq!(bench.screen.focus, Part::Empty);
        bench.act(Action::Accept);
        assert_eq!(filters.active_count().get(), 0);
        assert_eq!(case(&bench), None);
        // No local games, online games on, and the online source does not answer.
        bench.app().library().remove_variant(VariantId(1));
        let source = Source::new(
            SourceId::Online(arl_model::OnlineKey("aminet".into())),
            SourceKind::Online,
            "Aminet".into(),
            None,
            None,
        );
        source.set_state(SourceState::Offline);
        bench.app().library().sources().push(source);
        bench.app().browser().visibility().show_online().set(true);
        bench.pass();
        assert_eq!(case(&bench), Some(Case::Unreachable));
        // Show local only turns the switch off.
        bench.act(Action::Right);
        bench.act(Action::Accept);
        assert!(!bench.app().browser().visibility().show_online().get());
        assert_eq!(case(&bench), Some(Case::Library { online: false }));
        // "Show online games" turns them on at once.
        assert!(matches!(bench.act(Action::Accept), Transition::Stay));
        assert!(bench.app().browser().visibility().show_online().get());
        bench.app().browser().visibility().show_online().set(false);
        // Help on a stick without games opens the button overview.
        let games = Source::new(stick(), SourceKind::Stick, "GAMES-1".into(), None, None);
        games.set_state(SourceState::Ready);
        bench.app().library().sources().push(games);
        bench.pass();
        assert_eq!(case(&bench), Some(Case::Stick(stick(), "GAMES-1".into())));
        bench.act(Action::Right);
        assert!(matches!(bench.act(Action::Accept), Transition::Push(_)));
    }
}
