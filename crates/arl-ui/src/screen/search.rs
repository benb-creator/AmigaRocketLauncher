//! `SearchScreen` (`ux.md` 2.4): the query field and the on-screen keyboard on the left; on the
//! right chips for matching publishers and years, the games on this device and the sticks, then the
//! online ones. It is typed with the on-screen keyboard, a physical keyboard or the mouse; the
//! results follow 150 ms after the last letter.

use std::cell::Cell;
use std::mem;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use arl_media::text::Fit;
use arl_model::{Browser, Category, Entry, Game, Search, TreeId};
use arl_observable::{List, Mapped, Subscriptions};

use super::details::{DetailsScreen, canvas_area};
use super::first_start::FirstStart;
use super::library::{Captions, LibraryScreen};
use super::{Hint, Screen, Transition};
use crate::anim::{Animation, Target, Timeline};
use crate::bind::Watch;
use crate::text::Label;
use crate::texts::{Texts, Word};
use crate::texture::Icon;
use crate::theme::{GAP_X, HEIGHT, ROW_PITCH, TILE_HEIGHT, TILE_WIDTH};
use crate::widget::back::BackButton;
use crate::widget::badge::Badges;
use crate::widget::button::{Button, Look, add_icon, add_plate, add_rect, set_area, set_position};
use crate::widget::grid::Grid;
use crate::widget::keyboard::{Keyboard, Stroke};
use crate::widget::tile::TileLook;
use crate::widget::{Direction, Handled};
use crate::{Action, NodeId, NodeKind, ShapeNode, Ui, theme};

/// The search over all games: typing on the left, results on the right.
pub struct SearchScreen {
    browser: Rc<Browser>,
    search: Rc<Search>,
    captions: Rc<Captions>,
    texts: Texts,
    root: NodeId,
    back: BackButton,
    /// Field, keyboard and note; they come in from the left.
    left: NodeId,
    field: Label,
    placeholder: Label,
    caret: NodeId,
    keyboard: Keyboard,
    note: Label,
    /// Chips and results; they fade in when the results of a new query arrive.
    found: NodeId,
    chips: Vec<(Button, Rc<Category>)>,
    local: Group,
    online: Group,
    /// "37 online games match – show them", in the online group's place while the switch is on Local.
    show_online: Button,
    /// "No games match".
    nothing: Label,
    focus: Part,
    /// The group of results focused last: the layout scrolls to it.
    group: Part,
    /// Where the local and the online group are, in y; 0 is the place of the first group.
    places: (f32, f32),
    width: f32,
    look: TileLook,
    query: String,
    /// Marked when no letter came for 150 ms.
    typed: Watch,
    /// Counts the edits; the wait of an earlier one does nothing.
    edits: Rc<Cell<u64>>,
    /// The query went to the search: its results come with a fade.
    searched: bool,
    /// Results, their counts or the switch changed.
    changed: Watch,
    /// The matching categories changed.
    categories: Watch,
    /// The last action was a letter of a physical keyboard: Enter then goes to the results.
    typing: bool,
    /// The last pointer position, in canvas units.
    pointer: (f32, f32),
    entered: bool,
    _subscriptions: Subscriptions,
}

/// The part of the screen with the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// The Back button, above the keys.
    Back,
    Keys,
    Chip(usize),
    Local,
    Online,
    ShowOnline,
}

/// The local or the online results: a heading over a grid.
struct Group {
    root: NodeId,
    list: Rc<dyn List<Entry>>,
    heading: Label,
    grid: Grid<Entry>,
    /// On the tiles of online games.
    badges: Badges,
}

impl Group {
    fn new(
        ui: &mut Ui,
        parent: NodeId,
        games: Rc<dyn List<Rc<Game>>>,
        captions: &Rc<Captions>,
        look: TileLook,
    ) -> Group {
        let list: Rc<dyn List<Entry>> = Mapped::new(games, |game| Entry::Game(game.clone()));
        let (width, frames) = (ui.width(), ui.frames().clone());
        let scene = ui.scene();
        let root = scene.add(parent, NodeKind::Group);
        scene.node(root).y = -SearchScreen::RESULTS_Y;
        let mut heading = Label::new(scene, root, theme::LABEL, Fit::default());
        heading.set_colour(scene, theme::TEXT_DIM);
        let (x, y) = (SearchScreen::RESULTS_X, SearchScreen::HEADING_Y);
        set_position(scene, heading.root(), x, y);
        let faces = captions.clone();
        let first = SearchScreen::FIRST_ROW_Y;
        let mut grid = Grid::new(ui, root, list.clone(), faces, &frames, width, first, look);
        grid.set_active(ui, false);
        Group {
            root,
            list,
            heading,
            grid,
            badges: Badges::new(&frames),
        }
    }

    /// Focuses the tile under a point of the canvas, or finds the focused one there. False if no
    /// tile is under it.
    fn point(&mut self, ui: &mut Ui, (x, y): (f32, f32)) -> bool {
        let top = SearchScreen::RESULTS_Y + ui.scene().get(self.root).map_or(0.0, |node| node.y);
        if self.grid.act(&Action::Point(x, y - top), ui) == Handled::Yes {
            return true;
        }
        // Pointing at the focused tile moves nothing in the grid: it is found by its place.
        self.grid.focused_tile().is_some_and(|tile| {
            let [left, top, width, height] = canvas_area(ui.scene(), tile.root());
            (left..left + width).contains(&x) && (top..top + height).contains(&y)
        })
    }
}

impl SearchScreen {
    /// The query field and the keyboard below it (`ux.md` 2.4).
    const FIELD: [f32; 4] = [theme::SAFE_X, 132.0, 424.0, 64.0];
    const FIELD_PADDING: f32 = 20.0;
    const KEYS_Y: f32 = 220.0;
    const NOTE_Y: f32 = 744.0;
    /// The left edge of chips and results; the line of the chips.
    const RESULTS_X: f32 = 564.0;
    const CHIPS_Y: f32 = 132.0;
    const CHIP_GAP: f32 = 12.0;
    /// The groups are clipped below the chips.
    const RESULTS_Y: f32 = 198.0;
    /// The heading of a group, above the first row of its grid.
    const HEADING_Y: f32 = 204.0;
    /// The first row of a group's grid; the library's lies lower, below its location line.
    const FIRST_ROW_Y: f32 = 250.0;
    /// From the last row of the local group to the online group.
    const GROUP_GAP: f32 = 36.0;
    /// A row is seen in full above this.
    const BOTTOM: f32 = 985.0;
    /// The fade to `bg` under the hint bar, as in the library.
    const FADE: (f32, f32) = LibraryScreen::FADE;
    /// The results follow this long after the last letter.
    const PAUSE: Duration = Duration::from_millis(150);
    const LONGEST: usize = 40;

    /// The search with `typed` in the field (the letter that opened it, or nothing); the focus is
    /// on the keys.
    pub fn new(ui: &mut Ui, typed: &str) -> SearchScreen {
        let browser = ui.app().browser().clone();
        let search = browser.search().clone();
        let language = ui.texts().language();
        let captions = Rc::new(Captions::new(language, ui.app().library().sources()));
        let texts = Texts::new(language);
        let (width, look, frames) = (ui.width(), ui.tile_look(), ui.frames().clone());
        let scene = ui.scene();
        let parent = scene.root();
        let root = scene.add(parent, NodeKind::Group);
        // As wide as the widest canvas; the root clips it.
        add_rect(scene, root, theme::BG, [0.0, 0.0, theme::MAX_WIDTH, HEIGHT]);
        let left = scene.add(root, NodeKind::Group);
        let [x, y, field_width, field_height] = Self::FIELD;
        add_plate(
            scene,
            left,
            theme::SURFACE_HI,
            Self::FIELD,
            theme::RADIUS_BUTTON,
        );
        let padding = Self::FIELD_PADDING;
        let icon = (x + padding, y + (field_height - theme::ICON_SIZE) / 2.0);
        add_icon(
            scene,
            left,
            Icon::Search,
            theme::TEXT_DIM,
            icon,
            theme::ICON_SIZE,
        );
        // Clips the query to the field after the icon; a long one shows its end.
        let window = scene.add(left, NodeKind::Group);
        let lead = padding + theme::ICON_SIZE + 12.0;
        set_area(
            scene,
            window,
            [x + lead, y, field_width - lead - padding, field_height],
        );
        scene.node(window).clip = true;
        let field = Label::new(scene, window, theme::BUTTON, Fit::default());
        let mut placeholder = Label::new(scene, window, theme::BODY, Fit::default());
        placeholder.set_colour(scene, theme::TEXT_FAINT);
        let caret = add_rect(scene, window, theme::ACCENT, [0.0, 14.0, 3.0, 36.0]);
        let mut note = Label::new(scene, left, theme::META, Fit::default());
        note.set_colour(scene, theme::TEXT_FAINT);
        set_position(scene, note.root(), x, Self::NOTE_Y);
        note.set_text(ui, texts.get(Word::PhysicalKeyboard), None);
        let scene = ui.scene();
        // The placeholder starts after the caret.
        let line = (field_height - theme::BODY.line) / 2.0;
        set_position(scene, field.root(), 0.0, line);
        set_position(scene, placeholder.root(), 8.0, line);
        let keyboard = Keyboard::new(ui, left);
        set_position(ui.scene(), keyboard.root(), x, Self::KEYS_Y);
        let scene = ui.scene();
        let found = scene.add(root, NodeKind::Group);
        let results = scene.add(found, NodeKind::Group);
        let area = [
            0.0,
            Self::RESULTS_Y,
            theme::MAX_WIDTH,
            HEIGHT - Self::RESULTS_Y,
        ];
        set_area(scene, results, area);
        scene.node(results).clip = true;
        let local = Group::new(ui, results, search.local(), &captions, look);
        let online = Group::new(ui, results, search.online(), &captions, look);
        let show_online = Button::new(ui, online.root, "", Look::RAISED);
        let scene = ui.scene();
        set_position(scene, show_online.root(), Self::RESULTS_X, Self::HEADING_Y);
        scene.node(show_online.root()).visible = false;
        let mut nothing = Label::new(scene, results, theme::BODY, Fit::default());
        nothing.set_colour(scene, theme::TEXT_DIM);
        let at = Self::HEADING_Y - Self::RESULTS_Y;
        set_position(scene, nothing.root(), Self::RESULTS_X, at);
        let back = BackButton::new(scene, root, BackButton::PLACE);
        let fade = scene.add(root, NodeKind::Group);
        let (top, solid) = Self::FADE;
        let ramp = scene.add(fade, NodeKind::Fade(theme::BG));
        set_area(scene, ramp, [0.0, top, theme::MAX_WIDTH, solid - top]);
        add_rect(
            scene,
            fade,
            theme::BG,
            [0.0, solid, theme::MAX_WIDTH, HEIGHT - solid],
        );
        let (changed, categories) = (Watch::new(&frames), Watch::new(&frames));
        let mut subscriptions = Subscriptions::default();
        subscriptions.add(changed.on(local.list.changed()));
        subscriptions.add(changed.on(online.list.changed()));
        subscriptions.add(changed.on(search.online_count().changed()));
        subscriptions.add(changed.on(browser.visibility().show_online().changed()));
        subscriptions.add(categories.on(search.categories().changed()));
        changed.mark();
        categories.mark();
        let query: String = typed.chars().take(Self::LONGEST).collect();
        search.query().set(Arc::from(query.as_str()));
        let mut screen = SearchScreen {
            browser,
            search,
            captions,
            texts,
            root,
            back,
            left,
            field,
            placeholder,
            caret,
            keyboard,
            note,
            found,
            chips: Vec::new(),
            local,
            online,
            show_online,
            nothing,
            focus: Part::Keys,
            group: Part::Local,
            places: (0.0, 0.0),
            width: 0.0,
            look,
            query,
            typed: Watch::new(&frames),
            edits: Rc::default(),
            searched: true,
            changed,
            categories,
            typing: false,
            pointer: (-1.0, -1.0),
            entered: false,
            _subscriptions: subscriptions,
        };
        screen.keyboard.set_active(ui, true);
        screen.show_query(ui);
        screen.set_width(ui, width);
        screen
    }

    /// Lays the results out for a canvas `width` units wide: as many columns as fit right of the
    /// keyboard, the first at x 564.
    fn set_width(&mut self, ui: &mut Ui, width: f32) {
        self.width = width;
        let grid_width = width - Self::RESULTS_X + theme::SAFE_X;
        for group in [&mut self.local, &mut self.online] {
            group.grid.set_width(ui, grid_width);
            let block = group.grid.columns() as f32 * (TILE_WIDTH + GAP_X) - GAP_X;
            ui.scene().node(group.grid.root()).x = Self::RESULTS_X - (grid_width - block) / 2.0;
        }
        self.show_chips(ui);
    }

    /// Changes the query; the search follows once no letter came for 150 ms.
    fn edit(&mut self, ui: &mut Ui, stroke: Stroke) {
        let full = self.query.chars().count() >= Self::LONGEST;
        match stroke {
            Stroke::Char(_) | Stroke::Space if full => return,
            Stroke::Char(letter) => self.query.push(letter),
            Stroke::Space => self.query.push(' '),
            Stroke::Delete => {
                self.query.pop();
            }
            Stroke::Clear => self.query.clear(),
        }
        self.show_query(ui);
        let edit = self.edits.get() + 1;
        self.edits.set(edit);
        let (latest, typed) = (self.edits.clone(), self.typed.clone());
        ui.animator()
            .play(Timeline::new().pause(Self::PAUSE).on_end(move |_| {
                if latest.get() == edit {
                    typed.mark();
                }
            }));
    }

    /// The query in the field with the caret after it; the placeholder while it is empty.
    fn show_query(&mut self, ui: &mut Ui) {
        const CARET_GAP: f32 = 2.0;
        self.field.set_text(ui, &self.query, None);
        let shown = if self.query.is_empty() {
            self.texts.get(Word::QueryHint)
        } else {
            ""
        };
        self.placeholder.set_text(ui, shown, None);
        let room = Self::FIELD[2] - 2.0 * Self::FIELD_PADDING - theme::ICON_SIZE - 12.0;
        let text = self.field.size().0;
        // A query longer than the field moves left: its end and the caret stay in view.
        let x = (room - text - 2.0 * CARET_GAP).min(0.0);
        let scene = ui.scene();
        scene.node(self.field.root()).x = x;
        scene.node(self.caret).x = x + text + CARET_GAP;
    }

    /// Shows a chip for each matching category, as many as fit in the line.
    fn show_chips(&mut self, ui: &mut Ui) {
        const CHIP: Look = Look {
            style: theme::META,
            ink: theme::TEXT,
            plate: theme::SURFACE_HI,
            padding: 24.0,
            icon_padding: (16.0, 20.0),
            min_width: 0.0,
            focus_scale: 1.0,
            radius: ShapeNode::PILL,
        };
        for (button, _) in self.chips.drain(..) {
            ui.scene().remove(button.root());
        }
        let end = self.width - theme::SAFE_X;
        let mut x = Self::RESULTS_X;
        for found in self.search.categories().snapshot() {
            let word = match found.tree {
                TreeId::Publishers => Word::PublisherChip,
                TreeId::Years => Word::YearChip,
                _ => Word::CategoryChip,
            };
            let name = self.captions.category(&found.category);
            let text = (self.texts).fill(word, &[&name, &self.captions.number(found.count)]);
            let button = Button::new(ui, self.found, &text, CHIP);
            if x + button.width() > end {
                ui.scene().remove(button.root());
                break;
            }
            set_position(ui.scene(), button.root(), x, Self::CHIPS_Y);
            x += button.width() + Self::CHIP_GAP;
            self.chips.push((button, found.category));
        }
        if let Part::Chip(at) = self.focus
            && let Some((button, _)) = self.chips.get_mut(at)
        {
            button.set_focus(ui, true);
        }
    }

    /// The headings with their counts, the row that shows online games, or that nothing matches.
    fn show_counts(&mut self, ui: &mut Ui) {
        let (local, online) = (self.local.list.len() as u32, self.online.list.len() as u32);
        let hidden = self.hidden_online();
        let headings = [
            (&mut self.local.heading, Word::OnYourDrives, local),
            (&mut self.online.heading, Word::OnlineGames, online),
        ];
        for (heading, word, count) in headings {
            let text = match count {
                0 => String::new(),
                _ => self.texts.fill(word, &[&self.captions.number(count)]),
            };
            heading.set_text(ui, &text, None);
        }
        match hidden {
            0 => {}
            1 => self
                .show_online
                .set_text(ui, self.texts.get(Word::OneOnlineMatch)),
            _ => {
                let count = self.captions.number(hidden);
                let text = self.texts.fill(Word::OnlineMatches, &[&count]);
                self.show_online.set_text(ui, &text);
            }
        }
        ui.scene().node(self.show_online.root()).visible = hidden > 0;
        let none = local + online + hidden == 0 && !self.search.query().get().is_empty();
        let text = if none {
            self.texts.get(Word::NoMatches)
        } else {
            ""
        };
        self.nothing.set_text(ui, text, None);
    }

    /// Online games that match while the switch is on Local.
    fn hidden_online(&self) -> u32 {
        if self.browser.visibility().show_online().get() {
            0
        } else {
            self.search.online_count().get()
        }
    }

    /// Whether a part is there to take the focus.
    fn has(&self, part: Part) -> bool {
        match part {
            Part::Back | Part::Keys => true,
            Part::Chip(at) => at < self.chips.len(),
            Part::Local => !self.local.list.is_empty(),
            Part::Online => !self.online.list.is_empty(),
            Part::ShowOnline => self.hidden_online() > 0,
        }
    }

    /// Moves the focus to another part of the screen.
    fn set_part(&mut self, ui: &mut Ui, part: Part) {
        if part == self.focus {
            return;
        }
        for (part, active) in [(self.focus, false), (part, true)] {
            match part {
                Part::Back => self.back.set_focus(ui, active),
                Part::Keys => self.keyboard.set_active(ui, active),
                Part::Chip(at) => {
                    if let Some((button, _)) = self.chips.get_mut(at) {
                        button.set_focus(ui, active);
                    }
                }
                Part::Local => self.local.grid.set_active(ui, active),
                Part::Online => self.online.grid.set_active(ui, active),
                Part::ShowOnline => self.show_online.set_focus(ui, active),
            }
        }
        if matches!(part, Part::Local | Part::Online) {
            self.group = part;
        }
        self.focus = part;
    }

    /// The focus goes to the results: the group it was in last, else the first part there is.
    fn focus_results(&mut self, ui: &mut Ui) {
        let parts = [
            self.group,
            Part::Local,
            Part::Online,
            Part::ShowOnline,
            Part::Chip(0),
        ];
        if let Some(part) = parts.into_iter().find(|&part| self.has(part)) {
            self.set_part(ui, part);
        }
    }

    /// The focused part went away with the results: the focus goes to the nearest one left.
    fn settle_focus(&mut self, ui: &mut Ui) {
        if self.has(self.focus) {
            return;
        }
        let chip = Part::Chip(self.chips.len().saturating_sub(1));
        let parts = match self.focus {
            Part::Chip(_) => [chip, Part::Local, Part::Online, Part::ShowOnline],
            // The row gave way to the online games it offered.
            Part::ShowOnline => [Part::Online, Part::Local, Part::ShowOnline, chip],
            _ => [Part::Local, Part::Online, Part::ShowOnline, chip],
        };
        let part = (parts.into_iter())
            .find(|&part| self.has(part))
            .unwrap_or(Part::Keys);
        self.set_part(ui, part);
    }

    /// Focuses the local group at its last row, in `column` or the last tile before it.
    fn focus_last_local_row(&mut self, ui: &mut Ui, column: usize) {
        let (len, columns) = (self.local.list.len(), self.local.grid.columns());
        let at = ((len - 1) / columns * columns + column).min(len - 1);
        self.local.grid.set_focus(ui, at, true);
        self.set_part(ui, Part::Local);
    }

    /// Does what the focused part stands for: types a key, opens a category, shows online games.
    fn accept(&mut self, ui: &mut Ui) -> Transition {
        match self.focus {
            Part::Back => {
                self.back.press(ui);
                return Transition::Pop;
            }
            Part::Keys => {
                self.keyboard.act(&Action::Accept, ui);
                let stroke = self.keyboard.focused();
                self.edit(ui, stroke);
            }
            Part::Chip(at) => {
                let (button, category) = &self.chips[at];
                button.press(ui);
                self.browser.enter(category);
                return Transition::Pop;
            }
            Part::Local | Part::Online => {
                let group = match self.focus {
                    Part::Online => &self.online,
                    _ => &self.local,
                };
                if let Some(Entry::Game(game)) = group.grid.focused() {
                    let details =
                        DetailsScreen::new(game.clone(), ui.app().metadata().details(&game));
                    let details = match group.grid.focused_tile() {
                        Some(tile) => details.from_tile(canvas_area(ui.scene(), tile.root())),
                        None => details,
                    };
                    return Transition::Push(Box::new(details));
                }
            }
            Part::ShowOnline => {
                self.show_online.press(ui);
                // The online games take the focus once they show.
                FirstStart::show_online(ui.app());
            }
        }
        Transition::Stay
    }

    fn act_on_chips(&mut self, action: &Action, ui: &mut Ui, at: usize) {
        match action {
            Action::Left if at > 0 => self.set_part(ui, Part::Chip(at - 1)),
            Action::Left => self.set_part(ui, Part::Keys),
            Action::Right if at + 1 < self.chips.len() => self.set_part(ui, Part::Chip(at + 1)),
            Action::Down => {
                let parts = [Part::Local, Part::Online, Part::ShowOnline];
                if let Some(part) = parts.into_iter().find(|&part| self.has(part)) {
                    self.set_part(ui, part);
                }
            }
            _ => {}
        }
    }

    /// Moves in a grid; at its edges to the keys, the chips or the other group.
    fn act_on_grid(&mut self, action: &Action, ui: &mut Ui) {
        let online = self.focus == Part::Online;
        let group = if online {
            &mut self.online
        } else {
            &mut self.local
        };
        if group.grid.act(action, ui) == Handled::Yes {
            return;
        }
        let columns = group.grid.columns();
        let column = group.grid.focused_index().map_or(0, |at| at % columns);
        match action {
            Action::Left => self.set_part(ui, Part::Keys),
            Action::Up if online && self.has(Part::Local) => self.focus_last_local_row(ui, column),
            Action::Up if self.has(Part::Chip(0)) => self.set_part(ui, Part::Chip(0)),
            Action::Down if !online && self.has(Part::Online) => {
                let last = self.online.list.len() - 1;
                self.online.grid.set_focus(ui, column.min(last), false);
                self.set_part(ui, Part::Online);
            }
            Action::Down if !online && self.has(Part::ShowOnline) => {
                self.set_part(ui, Part::ShowOnline)
            }
            Action::Right | Action::Down => {
                let direction = match action {
                    Action::Right => Direction::Right,
                    _ => Direction::Down,
                };
                let group = if online { &self.online } else { &self.local };
                group.grid.nudge(ui, direction);
            }
            _ => {}
        }
    }

    fn act_on_show_online(&mut self, action: &Action, ui: &mut Ui) {
        match action {
            Action::Left => self.set_part(ui, Part::Keys),
            Action::Up if self.has(Part::Local) => self.focus_last_local_row(ui, 0),
            Action::Up if self.has(Part::Chip(0)) => self.set_part(ui, Part::Chip(0)),
            _ => {}
        }
    }

    /// Focuses what is under the pointer: a key, a chip, a tile or the row that shows online
    /// games. False if nothing is there.
    fn point(&mut self, ui: &mut Ui) -> bool {
        let (x, y) = self.pointer;
        let left = ui.scene().get(self.left).map_or(0.0, |node| node.x);
        let part = if self.back.contains(ui.scene(), (x, y)) {
            Some(Part::Back)
        } else if self.keyboard.act(&Action::Point(x - left, y), ui) == Handled::Yes {
            Some(Part::Keys)
        } else if let Some(at) =
            (self.chips.iter()).position(|(button, _)| button.contains(ui.scene(), (x, y)))
        {
            Some(Part::Chip(at))
        } else if y < Self::RESULTS_Y {
            None
        } else if self.has(Part::Local) && self.local.point(ui, (x, y)) {
            Some(Part::Local)
        } else if self.has(Part::Online) && self.online.point(ui, (x, y)) {
            Some(Part::Online)
        } else {
            let scene = ui.scene();
            let top = Self::RESULTS_Y + scene.get(self.online.root).map_or(0.0, |node| node.y);
            (self.has(Part::ShowOnline) && self.show_online.contains(scene, (x, y - top)))
                .then_some(Part::ShowOnline)
        };
        if let Some(part) = part {
            self.set_part(ui, part);
        }
        part.is_some()
    }

    /// Puts the groups under each other: the local games, then the online ones or the row that
    /// shows them. The online group moves to the top while it has the focus and its focused row
    /// would not be seen in full below the local one.
    fn place_groups(&mut self, ui: &mut Ui) {
        let local = &self.local.grid;
        let below = match self.local.list.len() {
            0 => 0.0,
            len => {
                let rows = ((len - 1) / local.columns() + 1).saturating_sub(local.top());
                rows as f32 * ROW_PITCH + Self::GROUP_GAP
            }
        };
        let online = &self.online.grid;
        let shift = match online.focused_index() {
            Some(at) if self.group == Part::Online => {
                let row = (at / online.columns()).saturating_sub(online.top());
                let bottom = below + Self::FIRST_ROW_Y + row as f32 * ROW_PITCH + TILE_HEIGHT;
                if online.top() > 0 || bottom > Self::BOTTOM {
                    below
                } else {
                    0.0
                }
            }
            _ => 0.0,
        };
        let places = (-shift, below - shift);
        if places == self.places {
            return;
        }
        self.places = places;
        ui.animator().play(
            Timeline::new()
                .tween(
                    self.local.root,
                    Target::Y(places.0 - Self::RESULTS_Y),
                    Animation::GridScroll,
                )
                .tween(
                    self.online.root,
                    Target::Y(places.1 - Self::RESULTS_Y),
                    Animation::GridScroll,
                ),
        );
    }
}

impl Screen for SearchScreen {
    fn root(&self) -> NodeId {
        self.root
    }

    /// The screen fades in and the keyboard comes from the left (`ux.md` 4, row 27); text entry
    /// is on while the search shows.
    fn enter(&mut self, ui: &mut Ui) {
        const FROM: f32 = -24.0;
        ui.input().set_text_entry(true);
        if !self.entered {
            self.entered = true;
            let scene = ui.scene();
            scene.node(self.root).opacity = 0.0;
            scene.node(self.left).x = FROM;
            ui.animator()
                .animate(self.left, Target::X(0.0), Animation::KeyboardIn);
        }
        ui.animator()
            .animate(self.root, Target::Opacity(1.0), Animation::SearchIn);
    }

    fn leave(&mut self, ui: &mut Ui) {
        ui.input().set_text_entry(false);
        ui.animator()
            .animate(self.root, Target::Opacity(0.0), Animation::SwitchOut);
    }

    fn update(&mut self, ui: &mut Ui) {
        let (width, look) = (ui.width(), ui.tile_look());
        if width != self.width {
            self.set_width(ui, width);
        }
        if look != self.look {
            self.look = look;
            self.local.grid.set_look(ui, look);
            self.online.grid.set_look(ui, look);
        }
        // The query handed over in the last pass has its results now, if they changed.
        let fade = mem::take(&mut self.searched);
        if self.typed.take() {
            self.search.query().set(Arc::from(self.query.as_str()));
            self.searched = true;
            ui.frames().request();
        }
        if self.categories.take() {
            self.show_chips(ui);
        }
        let changed = self.changed.take();
        let held = ui.input().repeating().get();
        for group in [&mut self.local, &mut self.online] {
            group.grid.set_held(ui, held);
            group.grid.update(ui);
            let tiles =
                (group.grid.tiles()).filter_map(|(at, tile)| Some((tile, group.list.get(at)?)));
            group.badges.update(ui, tiles);
        }
        if changed {
            if fade {
                ui.scene().node(self.found).opacity = 0.0;
                (ui.animator()).animate(self.found, Target::Opacity(1.0), Animation::ResultFade);
            }
            self.show_counts(ui);
        }
        self.settle_focus(ui);
        self.place_groups(ui);
        let labels = [
            &mut self.field,
            &mut self.placeholder,
            &mut self.note,
            &mut self.nothing,
            &mut self.local.heading,
            &mut self.online.heading,
        ];
        for label in labels {
            label.update(ui);
        }
        self.keyboard.update(ui);
        self.show_online.update(ui);
        for (button, _) in &mut self.chips {
            button.update(ui);
        }
    }

    fn act(&mut self, action: &Action, ui: &mut Ui) -> Transition {
        let typing = mem::replace(&mut self.typing, matches!(action, Action::Text(_)));
        match *action {
            Action::Text(letter) => self.edit(ui, Stroke::Char(letter)),
            Action::Delete | Action::View => self.edit(ui, Stroke::Delete),
            Action::Search => self.edit(ui, Stroke::Space),
            // Back to the library; on HOME the library moves its focus to the current tree's tab.
            Action::Back | Action::Home => return Transition::Pop,
            Action::PreviousSection => self.set_part(ui, Part::Keys),
            Action::NextSection => self.focus_results(ui),
            Action::Point(x, y) => {
                self.pointer = (x, y);
                self.point(ui);
            }
            Action::Click if self.point(ui) => return self.accept(ui),
            // Enter right after typing on a keyboard: to the results, not the focused key.
            Action::Accept if typing && self.focus == Part::Keys => self.focus_results(ui),
            Action::Accept => return self.accept(ui),
            Action::Favourite | Action::Help | Action::Fullscreen | Action::Quit => {
                return Transition::Pass;
            }
            _ => match self.focus {
                Part::Back if matches!(action, Action::Down | Action::Right) => {
                    self.set_part(ui, Part::Keys)
                }
                Part::Back => {}
                Part::Keys => match self.keyboard.act(action, ui) {
                    Handled::No if *action == Action::Right => self.focus_results(ui),
                    // Nothing is above the keys but the Back button.
                    Handled::No if *action == Action::Up => self.set_part(ui, Part::Back),
                    _ => {}
                },
                Part::Chip(at) => self.act_on_chips(action, ui, at),
                Part::Local | Part::Online => self.act_on_grid(action, ui),
                Part::ShowOnline => self.act_on_show_online(action, ui),
            },
        }
        Transition::Stay
    }

    fn hints(&self) -> Vec<Hint> {
        let hint = |action, word| Hint {
            action,
            label: self.texts.get(word),
        };
        let accept = match self.focus {
            Part::Back => Word::Close,
            Part::Keys => Word::Type,
            Part::Chip(_) => Word::Open,
            Part::Local | Part::Online => Word::Details,
            Part::ShowOnline => Word::ShowOnline,
        };
        let mut hints = vec![
            hint(Action::Accept, accept),
            hint(Action::View, Word::Delete),
            hint(Action::Delete, Word::Delete),
            hint(Action::Search, Word::Space),
        ];
        if !matches!(self.focus, Part::Keys | Part::Back) {
            hints.push(hint(Action::PreviousSection, Word::Keys));
        } else if self.has(Part::Local) || self.has(Part::Online) {
            hints.push(hint(Action::NextSection, Word::Results));
        }
        hints.push(hint(Action::Back, Word::Close));
        hints
    }
}

impl Drop for SearchScreen {
    /// The search stops following the library while nobody looks at it.
    fn drop(&mut self) {
        self.search.query().set(Arc::from(""));
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use arl_core::{App, Environment, Startup};
    use arl_model::{
        Cover, FileRef, GameId, GameKey, GameRow, HardFile, Kind, Library, MatchState, Media,
        MetadataState, OnlineKey, ParsedName, RelPath, SourceId, StickId, Timestamp, TitleKey,
        VariantId, VariantRow, Year,
    };

    use super::*;
    use crate::HeadlessDisplay;
    use crate::screen::library::LibraryScreen;
    use crate::texture::tests::Folder;
    use crate::widget::badge::Mark;

    fn stick() -> SourceId {
        SourceId::Stick(StickId([1; 16]))
    }

    fn online() -> SourceId {
        SourceId::Online(OnlineKey("aminet".into()))
    }

    /// A game with one copy on `source`.
    fn add(library: &Library, id: u32, title: &str, source: SourceId) -> Rc<Game> {
        let file = FileRef {
            source: source.clone(),
            path: RelPath::new(&format!("Games/{title}.hdf")),
            inner: Vec::new(),
            size: 1 << 20,
            mtime: Timestamp(1_700_000_000),
        };
        let variant = VariantRow {
            id: VariantId(id),
            source,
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
        library.add(variant, game).0
    }

    /// The search screen on a headless display, driven like the main loop drives it.
    struct Bench {
        ui: Ui,
        screen: SearchScreen,
        _folder: Folder,
    }

    impl Bench {
        /// Waits for the database; `prepare` fills the library before the screen is made.
        fn new(name: &str, prepare: impl FnOnce(&Library)) -> Bench {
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
            prepare(app.library());
            app.pump(Duration::from_millis(50));
            let mut screen = SearchScreen::new(&mut ui, "");
            screen.enter(&mut ui);
            let mut bench = Bench {
                ui,
                screen,
                _folder: folder,
            };
            bench.rest();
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

        fn type_text(&mut self, text: &str) {
            for letter in text.chars() {
                self.act(Action::Text(letter));
            }
        }

        /// Plays the animations to their end, so the wait after the last letter is over, and lets
        /// the results arrive.
        fn rest(&mut self) {
            self.finish();
            self.pass();
            self.pass();
            self.finish();
        }

        fn finish(&mut self) {
            let mut scene = mem::take(self.ui.scene());
            let start = Instant::now();
            self.ui.animator().advance(start, &mut scene);
            (self.ui.animator()).advance(start + Duration::from_secs(1), &mut scene);
            *self.ui.scene() = scene;
        }

        fn query(&self) -> Arc<str> {
            self.screen.search.query().get()
        }

        fn titles(group: &Group) -> Vec<String> {
            let entries = group.list.snapshot();
            (entries.iter())
                .filter_map(|entry| Some(entry.game()?.title().to_string()))
                .collect()
        }

        fn local(&self) -> Vec<String> {
            Bench::titles(&self.screen.local)
        }

        fn has_hint(&self, action: Action) -> bool {
            self.screen.hints().iter().any(|hint| hint.action == action)
        }
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            self.ui.app().shutdown();
        }
    }

    #[test]
    fn typing_updates_the_results() {
        let mut bench = Bench::new("search-typing", |library| {
            for (id, title) in [
                (1, "Turrican"),
                (2, "Turrican II"),
                (3, "Lotus Turbo Challenge"),
                (4, "Zool"),
                (5, "Agony"),
            ] {
                add(library, id, title, stick());
            }
        });
        assert!(bench.local().is_empty());
        assert!(bench.screen.placeholder.text().contains("Title"));
        // A physical keyboard types; the search waits for a pause.
        bench.type_text("Tu");
        assert_eq!(bench.screen.field.text(), "Tu");
        assert_eq!(bench.screen.placeholder.text(), "");
        assert_eq!(&*bench.query(), "");
        bench.rest();
        assert_eq!(&*bench.query(), "Tu");
        assert_eq!(
            bench.local(),
            ["Turrican", "Turrican II", "Lotus Turbo Challenge"]
        );
        assert!(bench.screen.local.heading.text().contains('3'));
        // Backspace and X take letters away.
        bench.act(Action::Delete);
        bench.act(Action::View);
        bench.rest();
        assert!(bench.local().is_empty());
        assert_eq!(bench.screen.nothing.text(), "", "nothing was asked");
        // The on-screen keys type, Clear empties the field.
        assert_eq!(bench.screen.focus, Part::Keys);
        bench.act(Action::Accept);
        bench.rest();
        assert_eq!(bench.screen.query, "A");
        assert_eq!(bench.local(), ["Agony"]);
        for action in [[Action::Down; 6].as_slice(), &[Action::Right; 2]].concat() {
            bench.act(action);
        }
        assert_eq!(bench.screen.keyboard.focused(), Stroke::Clear);
        bench.act(Action::Accept);
        bench.rest();
        assert_eq!(&*bench.query(), "");
        // The mouse types too: Z is in the fifth row, second column.
        let z = Action::Point(96.0 + 72.0 + 10.0, 220.0 + 4.0 * 72.0 + 10.0);
        bench.act(z);
        assert_eq!(bench.screen.keyboard.focused(), Stroke::Char('Z'));
        bench.act(Action::Click);
        bench.act(Action::Text('o'));
        bench.rest();
        assert_eq!(bench.local(), ["Zool"]);
        bench.act(Action::Text('q'));
        bench.rest();
        assert!(bench.local().is_empty());
        assert!(bench.screen.nothing.text().contains("No games"));
    }

    #[test]
    fn the_focus_moves_between_keys_and_results() {
        let mut bench = Bench::new("search-focus", |library| {
            for id in 1..=7 {
                add(library, id, &format!("Alpha {id}"), stick());
            }
        });
        bench.type_text("alpha");
        bench.rest();
        assert_eq!(bench.local().len(), 7);
        assert_eq!(bench.screen.local.grid.columns(), 5);
        assert_eq!(bench.screen.focus, Part::Keys);
        assert!(bench.has_hint(Action::NextSection));
        // Right from the last column of keys goes to the results.
        for _ in 0..5 {
            bench.act(Action::Right);
        }
        assert_eq!(bench.screen.keyboard.focused(), Stroke::Char('F'));
        bench.act(Action::Right);
        assert_eq!(bench.screen.focus, Part::Local);
        assert_eq!(bench.screen.local.grid.focused_index(), Some(0));
        assert!(bench.has_hint(Action::PreviousSection));
        // Down to the shorter last row, then Left back to the key it came from.
        bench.act(Action::Right);
        bench.act(Action::Down);
        assert_eq!(bench.screen.local.grid.focused_index(), Some(6));
        bench.act(Action::Left);
        bench.act(Action::Left);
        assert_eq!(bench.screen.focus, Part::Keys);
        assert_eq!(bench.screen.keyboard.focused(), Stroke::Char('F'));
        // R and L switch between results and keys; the grid keeps its place.
        bench.act(Action::NextSection);
        assert_eq!(bench.screen.focus, Part::Local);
        assert_eq!(bench.screen.local.grid.focused_index(), Some(5));
        bench.act(Action::PreviousSection);
        assert_eq!(bench.screen.focus, Part::Keys);
        // Enter right after typing on a keyboard goes to the results instead of typing a key.
        bench.act(Action::Text(' '));
        bench.act(Action::Accept);
        assert_eq!(bench.screen.focus, Part::Local);
        assert_eq!(bench.screen.query, "alpha ");
        // A on a result opens its page.
        assert!(matches!(bench.act(Action::Accept), Transition::Push(_)));
        // The pointer focuses a tile: the third of the first row is at x 1068, y 250; pointing at
        // the focused tile of a grid without the focus focuses the grid.
        bench.rest();
        bench.act(Action::Point(1100.0, 300.0));
        assert_eq!(bench.screen.local.grid.focused_index(), Some(2));
        bench.act(Action::PreviousSection);
        bench.act(Action::Point(1101.0, 301.0));
        assert_eq!(bench.screen.focus, Part::Local);
        assert_eq!(bench.screen.local.grid.focused_index(), Some(2));
        // Results that go away take the focus back to the keys.
        bench.act(Action::Text('z'));
        bench.rest();
        assert!(bench.local().is_empty());
        assert_eq!(bench.screen.focus, Part::Keys);
        assert!(!bench.has_hint(Action::NextSection));
    }

    #[test]
    fn chips_offer_publishers_and_years_and_open_them() {
        let mut bench = Bench::new("search-chips", |library| {
            let rainbow = add(library, 1, "Rainbow Islands", stick());
            let robocop = add(library, 2, "Robocop", stick());
            let zool = add(library, 3, "Zool", stick());
            for game in [&rainbow, &robocop] {
                game.set_publisher(Some("Ocean".into()));
            }
            zool.set_publisher(Some("Gremlin".into()));
            rainbow.set_year(Some(Year(1990)));
            zool.set_year(Some(Year(1992)));
        });
        bench.type_text("1992");
        bench.rest();
        assert_eq!(bench.screen.chips.len(), 1);
        assert!(bench.screen.chips[0].0.text().contains("Year: 1992"));
        bench.act(Action::Accept);
        for _ in 0..6 {
            bench.act(Action::Delete);
        }
        bench.type_text("ocean");
        bench.rest();
        assert_eq!(bench.local(), ["Rainbow Islands", "Robocop"]);
        assert_eq!(bench.screen.chips.len(), 1);
        let chip = bench.screen.chips[0].0.text().to_string();
        assert!(
            chip.contains("Publisher: Ocean") && chip.ends_with('2'),
            "{chip}"
        );
        // Up from the first row of results to the chip; A opens its category in the library.
        bench.act(Action::NextSection);
        bench.act(Action::Up);
        assert_eq!(bench.screen.focus, Part::Chip(0));
        assert!(bench.screen.hints().iter().any(|hint| hint.label == "Open"));
        assert!(matches!(bench.act(Action::Accept), Transition::Pop));
        let path = bench.ui.app().browser().path();
        assert_eq!(&*path.last().unwrap().id().0, "publisher:ocean");
        // Down goes back to the results, Left to the keys.
        bench.act(Action::Down);
        assert_eq!(bench.screen.focus, Part::Local);
        bench.act(Action::Up);
        bench.act(Action::Left);
        assert_eq!(bench.screen.focus, Part::Keys);
    }

    #[test]
    fn online_games_come_after_the_local_ones_or_a_row_shows_them() {
        let mut bench = Bench::new("search-online", |library| {
            add(library, 1, "Nebula Dash", stick());
            add(library, 2, "Nebula Run", online());
            add(library, 3, "Nebula Prime", online());
        });
        bench.type_text("nebula");
        bench.rest();
        assert_eq!(bench.local(), ["Nebula Dash"]);
        assert!(
            bench.screen.online.list.is_empty(),
            "the switch is on Local"
        );
        let offer = bench.screen.show_online.text().to_string();
        assert!(offer.contains("2 online games"), "{offer}");
        // Down from the local results to the row; A turns the switch on at once and the online
        // games take the focus.
        bench.act(Action::NextSection);
        bench.act(Action::Down);
        assert_eq!(bench.screen.focus, Part::ShowOnline);
        assert!(matches!(bench.act(Action::Accept), Transition::Stay));
        let visibility = bench.ui.app().browser().visibility().clone();
        bench.pass();
        assert!(visibility.show_online().get());
        assert!(bench.ui.app().settings().online.confirmed.value().get());
        assert_eq!(bench.screen.focus, Part::Online);
        assert_eq!(
            Bench::titles(&bench.screen.online),
            ["Nebula Prime", "Nebula Run"]
        );
        assert!(bench.screen.online.heading.text().contains('2'));
        // Online games carry their badge, local ones none.
        let marks = |group: &Group| -> Vec<Option<Mark>> {
            (group.grid.tiles())
                .map(|(_, tile)| group.badges.of(tile).and_then(|badge| badge.mark()))
                .collect()
        };
        assert_eq!(marks(&bench.screen.online), [Some(Mark::Cloud); 2]);
        assert_eq!(marks(&bench.screen.local), [None]);
        let shown = bench.ui.scene().get(bench.screen.show_online.root());
        assert!(!shown.unwrap().visible);
        // The online group is right below the one row of local games.
        assert_eq!(
            bench.screen.places,
            (0.0, ROW_PITCH + SearchScreen::GROUP_GAP)
        );
        bench.act(Action::Up);
        assert_eq!(bench.screen.focus, Part::Local);
        bench.act(Action::Down);
        assert_eq!(bench.screen.focus, Part::Online);
    }

    #[test]
    fn the_library_opens_the_search_with_y_with_a_letter_and_from_its_top_bar() {
        let mut bench = Bench::new("search-library", |library| {
            add(library, 1, "Zool", stick());
        });
        let ui = &mut bench.ui;
        let mut library = LibraryScreen::new(ui);
        library.enter(ui);
        library.update(ui);
        let opened = library.act(&Action::Text('z'), ui);
        assert!(matches!(opened, Transition::Push(_)));
        assert_eq!(&*ui.app().browser().search().query().get(), "z");
        drop(opened);
        assert!(matches!(
            library.act(&Action::Search, ui),
            Transition::Push(_)
        ));
        // The top bar's Search: up from the grid to the tabs, right to Menu at the end (past the
        // activity of a job of the start, if one runs), and one back.
        library.act(&Action::Up, ui);
        for _ in 0..12 {
            library.act(&Action::Right, ui);
        }
        library.act(&Action::Left, ui);
        assert!(matches!(
            library.act(&Action::Accept, ui),
            Transition::Push(_)
        ));
    }
}
