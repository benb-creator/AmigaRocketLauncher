//! `Panel`: the shell of the side panels (View, Menu, Activity, version list, game chooser, emulator
//! settings) and of Settings' sections: the surface at a screen edge, the Back button and a title, a
//! list of rows that may open sub-lists, focus, scrolling, and the slide in and out (`ux.md` 2.3, 2.8,
//! 2.13; `ux.md` 4, row 10). The overlay that uses it fills the lists and decides what a chosen row
//! does.

use arl_media::Colour;
use arl_media::text::Fit;

use crate::anim::{Animation, Target, Timeline};
use crate::screen::canvas_width;
use crate::text::{Label, Stage};
use crate::widget::back::BackButton;
use crate::widget::button::{Button, Look, add_rect, set_area, set_position};
use crate::widget::row::Row;
use crate::widget::switch::Switch;
use crate::{Action, NodeId, NodeKind, Scene, theme};

/// The screen edge a panel sits at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
}

/// What a panel made of an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PanelEvent {
    /// The panel used the action (moved the focus, went back a level), or ignores it.
    Used,
    /// Accept on the item at this index of the current list.
    Chosen(usize),
    /// The panel wants to close.
    Close,
    /// Not for the panel: the next in the chain gets the action.
    Pass,
}

/// A side panel with a stack of lists; the last one shows.
pub struct Panel {
    side: Side,
    width: f32,
    /// The button that opened the panel closes it too (View, Menu, Home).
    closes_with: Option<Action>,
    /// Over the screen (not a column of one): rows reach farther to the screen's edge.
    overlay: bool,
    root: NodeId,
    lists: Vec<List>,
    /// Left of the title, once added; A on it does what B does.
    back: Option<BackButton>,
    /// The last pointer position, in canvas units.
    pointer: (f32, f32),
}

/// One level of a panel: title, the way back, and the items.
struct List {
    root: NodeId,
    title: Label,
    /// The title of the level above, for the way back; empty at the top level.
    trail: Label,
    /// Holds the items; moves up to scroll inside a group that clips them to the room between title
    /// and hint bar.
    content: NodeId,
    items: Vec<Placed>,
    /// Where the next item goes, in the content.
    bottom: f32,
    focus: Option<usize>,
    scroll: f32,
}

/// An item with its place in the content.
struct Placed {
    item: Item,
    y: f32,
    height: f32,
}

enum Item {
    /// A group heading, with a note at its right end ("3 active").
    Heading(Label, Label),
    Row(Box<Row>),
    Switch(Switch),
    Divider(NodeId),
    /// A sentence under the items.
    Note(Label),
    /// Room the owner fills, such as a progress block.
    Space(NodeId),
    Buttons(Box<ButtonRow>),
}

impl Item {
    fn root(&self) -> NodeId {
        match self {
            Item::Heading(label, _) | Item::Note(label) => label.root(),
            Item::Row(row) => row.root(),
            Item::Switch(switch) => switch.root(),
            Item::Divider(node) | Item::Space(node) => *node,
            Item::Buttons(row) => row.root,
        }
    }

    fn can_focus(&self) -> bool {
        match self {
            Item::Row(row) => row.is_enabled(),
            Item::Switch(_) => true,
            Item::Buttons(row) => !row.buttons.is_empty(),
            Item::Heading(..) | Item::Divider(_) | Item::Note(_) | Item::Space(_) => false,
        }
    }

    fn set_focus(&mut self, stage: &mut impl Stage, focused: bool) {
        match self {
            Item::Row(row) => row.set_focus(stage, focused),
            Item::Switch(switch) => switch.set_focus(stage, focused),
            Item::Buttons(row) => row.set_focus(stage, focused),
            Item::Heading(..) | Item::Divider(_) | Item::Note(_) | Item::Space(_) => {}
        }
    }

    fn update(&mut self, stage: &mut impl Stage) -> bool {
        match self {
            Item::Heading(label, aside) => label.update(stage) | aside.update(stage),
            Item::Note(label) => label.update(stage),
            Item::Row(row) => row.update(stage),
            Item::Switch(switch) => switch.update(stage),
            Item::Buttons(row) => (row.buttons.iter_mut())
                .fold(row.title.update(stage), |changed, button| {
                    button.update(stage) | changed
                }),
            Item::Divider(_) | Item::Space(_) => false,
        }
    }
}

/// A title with buttons at its right end, one item of a panel: a running job with [Pause] and
/// [Cancel] (`ux.md` 2.12). Left and Right move the focus between the buttons.
pub struct ButtonRow {
    root: NodeId,
    title: Label,
    buttons: Vec<Button>,
    width: f32,
    /// The button that has the focus while the row has it.
    current: usize,
    focused: bool,
}

impl ButtonRow {
    /// Smaller than a dialog's buttons, to sit on a row's line.
    const LOOK: Look = Look {
        style: theme::LABEL,
        padding: 24.0,
        min_width: 0.0,
        ..Look::RAISED
    };

    fn new(
        stage: &mut impl Stage,
        parent: NodeId,
        width: f32,
        title: &str,
        buttons: &[&str],
    ) -> ButtonRow {
        let scene = stage.scene();
        let root = scene.add(parent, NodeKind::Group);
        let fit = Fit {
            lines: 1,
            ..Fit::default()
        };
        let label = Label::new(scene, root, theme::BODY, fit);
        let buttons = (buttons.iter())
            .map(|text| Button::new(stage, root, text, Self::LOOK))
            .collect();
        let mut row = ButtonRow {
            root,
            title: label,
            buttons,
            width,
            current: 0,
            focused: false,
        };
        row.set_texts(stage, title, &[]);
        row
    }

    /// Shows `title`, and `buttons` as the texts of the first buttons; the buttons stay as many.
    pub fn set_texts(&mut self, stage: &mut impl Stage, title: &str, buttons: &[&str]) {
        const GAP: f32 = 12.0;
        for (button, text) in self.buttons.iter_mut().zip(buttons) {
            button.set_text(stage, text);
        }
        // The buttons from the right end; the title in the room left of them.
        let mut x = self.width;
        for button in self.buttons.iter().rev() {
            x -= button.width();
            set_position(stage.scene(), button.root(), x, 0.0);
            x -= GAP;
        }
        let fit = Fit {
            width: x.max(0.0),
            lines: 1,
            ..Fit::default()
        };
        self.title.set_fit(stage, fit);
        self.title.set_text(stage, title, None);
        let y = (Button::HEIGHT - theme::BODY.line) / 2.0;
        set_position(stage.scene(), self.title.root(), 0.0, y);
    }

    /// Moves the focus to the button at `at`.
    pub fn set_current(&mut self, stage: &mut impl Stage, at: usize) {
        if at >= self.buttons.len() || at == self.current {
            return;
        }
        if self.focused {
            self.buttons[self.current].set_focus(stage, false);
            self.buttons[at].set_focus(stage, true);
        }
        self.current = at;
    }

    fn set_focus(&mut self, stage: &mut impl Stage, focused: bool) {
        self.focused = focused;
        if let Some(button) = self.buttons.get_mut(self.current) {
            button.set_focus(stage, focused);
        }
    }

    /// The button at `point`, in the row's units.
    fn button_at(&self, scene: &Scene, point: (f32, f32)) -> Option<usize> {
        (self.buttons.iter()).position(|button| button.contains(scene, point))
    }
}

impl Panel {
    /// The title's top.
    const TITLE_Y: f32 = 108.0;
    /// The way back, above the title.
    const TRAIL_Y: f32 = 72.0;
    /// The items lie between these, above the hint bar.
    const TOP: f32 = 168.0;
    const BOTTOM: f32 = 986.0;
    /// The content keeps this far from the panel's inner edge; at the screen edge, the safe margin.
    const INNER: f32 = 40.0;
    /// Rows reach this far beyond the content on both sides.
    const ROW_OUT: f32 = 16.0;
    /// A sub-list comes in from this far to the right.
    const SHIFT: f32 = 48.0;

    /// A closed panel at the `side` edge of the canvas, `width` wide (520 or 600), with an empty list.
    pub fn new(
        stage: &mut impl Stage,
        parent: NodeId,
        side: Side,
        width: f32,
        title: &str,
        closes_with: Option<Action>,
    ) -> Panel {
        let scene = stage.scene();
        let root = scene.add(parent, NodeKind::Group);
        add_rect(
            scene,
            root,
            theme::SURFACE,
            [0.0, 0.0, width, theme::HEIGHT],
        );
        let mut panel = Panel {
            side,
            width,
            closes_with,
            overlay: false,
            root,
            lists: Vec::new(),
            back: None,
            pointer: (-1.0, -1.0),
        };
        let closed = panel.closed_x(scene);
        set_area(scene, root, [closed, 0.0, width, theme::HEIGHT]);
        let list = panel.add_list(stage, title, "");
        panel.lists.push(list);
        panel
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    /// Marks the panel as one over the screen, before its rows are added.
    pub fn set_overlay(&mut self) {
        self.overlay = true;
    }

    /// Adds the Back button left of the title, which moves right; Up from the first row focuses it.
    pub fn add_back(&mut self, stage: &mut impl Stage) {
        let place = (
            self.content_x(),
            Self::TITLE_Y + (theme::HEADING.line - BackButton::SIZE) / 2.0,
        );
        self.back = Some(BackButton::new(stage.scene(), self.root, place));
        let (x, fit) = (self.title_x(), self.title_fit());
        for list in &mut self.lists {
            list.title.set_fit(stage, fit.clone());
            stage.scene().node(list.title.root()).x = x;
        }
    }

    /// Whether the Back button has the focus.
    pub fn back_focused(&self) -> bool {
        self.back.as_ref().is_some_and(BackButton::is_focused)
    }

    /// 1 at the top level, more in sub-lists.
    pub fn depth(&self) -> usize {
        self.lists.len()
    }

    /// The panel slides in from its edge.
    pub fn open(&self, stage: &mut impl Stage) {
        let x = match self.side {
            Side::Left => 0.0,
            Side::Right => canvas_width(stage.scene()) - self.width,
        };
        stage
            .animator()
            .animate(self.root, Target::X(x), Animation::PanelOpen);
    }

    /// The panel slides out to its edge; the navigator removes it afterwards.
    pub fn close(&self, stage: &mut impl Stage) {
        let x = self.closed_x(stage.scene());
        stage
            .animator()
            .animate(self.root, Target::X(x), Animation::PanelClose);
    }

    /// Opens a sub-list with its own title; it slides in over the current one, which fades out.
    pub fn push_list(&mut self, stage: &mut impl Stage, title: &str) {
        let trail = format!("{}  ›", self.top().title.text());
        let list = self.add_list(stage, title, &trail);
        let scene = stage.scene();
        let node = scene.node(list.root);
        (node.x, node.opacity) = (Self::SHIFT, 0.0);
        let previous = self.top().root;
        stage.animator().play(
            Timeline::new()
                .tween(previous, Target::Opacity(0.0), Animation::SubListIn)
                .tween(list.root, Target::X(0.0), Animation::SubListIn)
                .tween(list.root, Target::Opacity(1.0), Animation::SubListIn),
        );
        self.lists.push(list);
    }

    /// Goes back one level; false at the top level.
    pub fn pop_list(&mut self, stage: &mut impl Stage) -> bool {
        let deeper = self.lists.len() > 1;
        let Some(gone) = self.lists.pop_if(|_| deeper).map(|list| list.root) else {
            return false;
        };
        let shown = self.top().root;
        stage.animator().play(
            Timeline::new()
                .tween(gone, Target::X(Self::SHIFT), Animation::SubListIn)
                .tween(gone, Target::Opacity(0.0), Animation::SubListIn)
                .tween(shown, Target::Opacity(1.0), Animation::SubListIn)
                .on_end(move |scene| scene.remove(gone)),
        );
        true
    }

    /// Adds a group heading to the current list, with an optional note at its end ("3 active").
    pub fn add_heading(&mut self, stage: &mut impl Stage, text: &str, aside: &str) -> usize {
        const HEIGHT: f32 = 44.0;
        let (x, width) = (self.content_x(), self.content_width());
        let list = self.lists.last_mut().expect("a panel has a list");
        let scene = stage.scene();
        let mut label = Label::new(scene, list.content, theme::LABEL, Fit::default());
        label.set_colour(scene, theme::TEXT_FAINT);
        let mut note = Label::new(scene, list.content, theme::META, Fit::default());
        note.set_colour(scene, theme::TEXT_DIM);
        label.set_text(stage, text, None);
        note.set_text(stage, aside, None);
        let y = list.bottom + 6.0;
        let scene = stage.scene();
        set_position(scene, label.root(), x, y);
        set_position(scene, note.root(), x + width - note.size().0, y + 2.0);
        list.place(Item::Heading(label, note), HEIGHT)
    }

    /// Adds a row to the current list.
    pub fn add_row(&mut self, stage: &mut impl Stage, text: &str) -> usize {
        // In an overlay at the screen's right edge a row's fill reaches to 16 from it (`icons/README.md` 6).
        let x = self.content_x() - Self::ROW_OUT;
        let width = match (self.side, self.overlay) {
            (Side::Right, true) => self.width - x - Self::ROW_OUT,
            _ => self.content_width() + 2.0 * Self::ROW_OUT,
        };
        let list = self.lists.last_mut().expect("a panel has a list");
        let row = Row::new(stage, list.content, width, text);
        set_position(stage.scene(), row.root(), x, list.bottom);
        let index = list.place(Item::Row(Box::new(row)), Row::HEIGHT);
        self.focus_first(stage);
        index
    }

    /// Adds a switch across the content (the "Show" group of the View panel).
    pub fn add_switch(&mut self, stage: &mut impl Stage, texts: [&str; 2], on: bool) -> usize {
        const MARGIN: f32 = 4.0;
        let (x, width) = (self.content_x(), self.content_width());
        let list = self.lists.last_mut().expect("a panel has a list");
        let mut switch = Switch::new(stage, list.content, texts, on);
        let scene = stage.scene();
        switch.set_width(scene, width);
        set_position(scene, switch.root(), x, list.bottom + MARGIN);
        let index = list.place(Item::Switch(switch), Switch::HEIGHT + 2.0 * MARGIN);
        self.focus_first(stage);
        index
    }

    /// Adds a title with buttons at its right end, across the content.
    pub fn add_buttons(&mut self, stage: &mut impl Stage, title: &str, buttons: &[&str]) -> usize {
        let (x, width) = (self.content_x(), self.content_width());
        let list = self.lists.last_mut().expect("a panel has a list");
        let row = ButtonRow::new(stage, list.content, width, title, buttons);
        set_position(stage.scene(), row.root, x, list.bottom);
        let index = list.place(Item::Buttons(Box::new(row)), Button::HEIGHT);
        self.focus_first(stage);
        index
    }

    /// The title and buttons at `index` of the current list.
    pub fn buttons(&mut self, index: usize) -> &mut ButtonRow {
        match &mut self.top_mut().items[index].item {
            Item::Buttons(row) => row,
            _ => panic!("item {index} of the panel is not a title with buttons"),
        }
    }

    /// The button of the item at `index` that has or last had the focus; 0 for other items.
    pub fn button_focus(&self, index: usize) -> usize {
        match &self.top().items[index].item {
            Item::Buttons(row) => row.current,
            _ => 0,
        }
    }

    /// Adds a line between groups.
    pub fn add_divider(&mut self, stage: &mut impl Stage) -> usize {
        const HEIGHT: f32 = 16.0;
        let (x, width) = (self.content_x(), self.content_width());
        let list = self.lists.last_mut().expect("a panel has a list");
        let line = [x, list.bottom + (HEIGHT - 2.0) / 2.0, width, 2.0];
        let node = add_rect(stage.scene(), list.content, theme::LINE, line);
        list.place(Item::Divider(node), HEIGHT)
    }

    /// Adds a sentence in `text-dim` ("Unticked sources are hidden, except under Folders.").
    pub fn add_note(&mut self, stage: &mut impl Stage, text: &str) -> usize {
        const MARGIN: f32 = 16.0;
        let (x, width) = (self.content_x(), self.content_width());
        let list = self.lists.last_mut().expect("a panel has a list");
        let scene = stage.scene();
        let fit = Fit {
            width,
            ..Fit::default()
        };
        let mut label = Label::new(scene, list.content, theme::META, fit);
        label.set_colour(scene, theme::TEXT_DIM);
        label.set_text(stage, text, None);
        let height = label.size().1;
        set_position(stage.scene(), label.root(), x, list.bottom + MARGIN);
        list.place(Item::Note(label), height + 2.0 * MARGIN)
    }

    /// Adds room `height` high across the content, which the owner fills (`space`).
    pub fn add_space(&mut self, stage: &mut impl Stage, height: f32) -> usize {
        const MARGIN: f32 = 12.0;
        let (x, width) = (self.content_x(), self.content_width());
        let list = self.lists.last_mut().expect("a panel has a list");
        let scene = stage.scene();
        let node = scene.add(list.content, NodeKind::Group);
        set_area(scene, node, [x, list.bottom + MARGIN, width, height]);
        list.place(Item::Space(node), height + 2.0 * MARGIN)
    }

    /// The group of the room at `index` of the current list.
    pub fn space(&self, index: usize) -> NodeId {
        match &self.top().items[index].item {
            Item::Space(node) => *node,
            _ => panic!("item {index} of the panel is not room to fill"),
        }
    }

    /// The width of the content, which rooms and notes take.
    pub fn content_width(&self) -> f32 {
        self.width - theme::SAFE_X - Self::INNER
    }

    /// The colour of the note at `index` of the current list.
    pub fn set_note_colour(&mut self, scene: &mut Scene, index: usize, colour: Colour) {
        if let Item::Note(label) = &mut self.top_mut().items[index].item {
            label.set_colour(scene, colour);
        }
    }

    /// The row at `index` of the current list.
    pub fn row(&mut self, index: usize) -> &mut Row {
        match &mut self.top_mut().items[index].item {
            Item::Row(row) => row,
            _ => panic!("item {index} of the panel is not a row"),
        }
    }

    /// Sets the lines under the row at `index` of the current list; the items below move with its
    /// height.
    pub fn set_row_lines(
        &mut self,
        stage: &mut impl Stage,
        index: usize,
        lines: &[(String, Colour)],
    ) {
        let list = self.top_mut();
        let placed = &mut list.items[index];
        let Item::Row(row) = &mut placed.item else {
            panic!("item {index} of the panel is not a row");
        };
        row.set_lines(stage, lines);
        let shift = row.height() - placed.height;
        if shift == 0.0 {
            return;
        }
        placed.height += shift;
        let scene = stage.scene();
        for placed in &mut list.items[index + 1..] {
            placed.y += shift;
            scene.node(placed.item.root()).y += shift;
        }
        list.bottom += shift;
    }

    /// The switch at `index` of the current list.
    pub fn switch(&mut self, index: usize) -> &mut Switch {
        match &mut self.top_mut().items[index].item {
            Item::Switch(switch) => switch,
            _ => panic!("item {index} of the panel is not a switch"),
        }
    }

    /// Removes the items of the current list, to fill it again.
    pub fn clear(&mut self, stage: &mut impl Stage) {
        let list = self.top_mut();
        let items = std::mem::take(&mut list.items);
        (list.bottom, list.focus, list.scroll) = (0.0, None, 0.0);
        let content = list.content;
        let scene = stage.scene();
        for placed in items {
            scene.remove(placed.item.root());
        }
        scene.node(content).y = 0.0;
    }

    /// The focused item of the current list.
    pub fn focus(&self) -> Option<usize> {
        self.top().focus
    }

    /// Focuses the item at `index` of the current list, if it can take the focus, and scrolls to it.
    pub fn set_focus(&mut self, stage: &mut impl Stage, index: usize) {
        let list = self.top_mut();
        if list.focus == Some(index)
            || !list
                .items
                .get(index)
                .is_some_and(|placed| placed.item.can_focus())
        {
            return;
        }
        if let Some(old) = list.focus {
            list.items[old].item.set_focus(stage, false);
        }
        list.items[index].item.set_focus(stage, true);
        list.focus = Some(index);
        // Scrolls so the item lies fully in the body.
        let placed = &list.items[index];
        let room = Self::BOTTOM - Self::TOP;
        let scroll = if placed.y < list.scroll {
            placed.y
        } else if placed.y + placed.height > list.scroll + room {
            placed.y + placed.height - room
        } else {
            return;
        };
        list.scroll = scroll;
        let content = list.content;
        stage
            .animator()
            .animate(content, Target::Y(-scroll), Animation::GridScroll);
    }

    /// Up and Down move the focus, L and R jump to the first and last row, Accept chooses, Back and the
    /// direction towards the screen's middle go back a level or close, as does the button that opened
    /// the panel. Full screen, quit and help pass on.
    pub fn act(&mut self, action: &Action, stage: &mut impl Stage) -> PanelEvent {
        if self.closes_with.as_ref() == Some(action) {
            return PanelEvent::Close;
        }
        let inward = match self.side {
            Side::Left => Action::Right,
            Side::Right => Action::Left,
        };
        if let Some(event) = self.act_on_back(action, stage) {
            return event;
        }
        // Left and Right go from button to button; inward from the first one goes back.
        if let (Action::Left | Action::Right, Some(at)) = (action, self.focus())
            && let Item::Buttons(row) = &mut self.top_mut().items[at].item
        {
            let to = match action {
                Action::Left => row.current.checked_sub(1),
                _ => Some(row.current + 1).filter(|&to| to < row.buttons.len()),
            };
            match to {
                Some(to) => {
                    row.set_current(stage, to);
                    return PanelEvent::Used;
                }
                None if *action != inward => return PanelEvent::Used,
                None => {}
            }
        }
        match action {
            Action::Up => self.move_focus(stage, -1),
            Action::Down => self.move_focus(stage, 1),
            Action::Wheel(notches) => self.move_focus(stage, -notches),
            Action::PreviousSection | Action::First => self.move_focus(stage, i32::MIN),
            Action::NextSection | Action::Last => self.move_focus(stage, i32::MAX),
            Action::Accept => {
                return self.focus().map_or(PanelEvent::Used, PanelEvent::Chosen);
            }
            Action::Back => return self.back(stage),
            _ if *action == inward => return self.back(stage),
            Action::Point(x, y) => {
                self.pointer = (*x, *y);
                if let Some(index) = self.item_at(stage.scene()) {
                    self.set_focus(stage, index);
                    let point = self.pointer_in(stage.scene(), index);
                    if let Item::Buttons(row) = &mut self.top_mut().items[index].item
                        && let Some(at) = row.button_at(stage.scene(), point)
                    {
                        row.set_current(stage, at);
                    }
                }
            }
            Action::Click => {
                let index = self.item_at(stage.scene());
                if let Some(index) = index.filter(|&index| Some(index) == self.focus()) {
                    // Of a title with buttons, only the buttons are chosen.
                    let point = self.pointer_in(stage.scene(), index);
                    return match &self.top().items[index].item {
                        Item::Buttons(row) if row.button_at(stage.scene(), point).is_none() => {
                            PanelEvent::Used
                        }
                        _ => PanelEvent::Chosen(index),
                    };
                }
            }
            Action::Fullscreen | Action::Quit | Action::Help => return PanelEvent::Pass,
            _ => {}
        }
        PanelEvent::Used
    }

    /// Shows texts whose textures became ready. True if the scene changed.
    pub fn update(&mut self, stage: &mut impl Stage) -> bool {
        let mut changed = false;
        for list in &mut self.lists {
            changed |= list.title.update(stage) | list.trail.update(stage);
            for placed in &mut list.items {
                changed |= placed.item.update(stage);
            }
        }
        changed
    }

    fn back(&mut self, stage: &mut impl Stage) -> PanelEvent {
        if !self.pop_list(stage) {
            return PanelEvent::Close;
        }
        // The Back button keeps the focus: A, A climbs.
        if self.back_focused() {
            self.show_item_focus(stage, false);
        }
        PanelEvent::Used
    }

    /// What the Back button makes of an action: Up from the first row focuses it; while focused, A
    /// goes back and Down leaves it; the pointer focuses it and a click on it goes back. None: the
    /// action is the list's.
    fn act_on_back(&mut self, action: &Action, stage: &mut impl Stage) -> Option<PanelEvent> {
        let back = self.back.as_ref()?;
        let focused = back.is_focused();
        let (x, y) = self.pointer;
        let panel_x = stage.scene().get(self.root).map_or(0.0, |root| root.x);
        let over = |pointer: (f32, f32), scene: &Scene| {
            back.contains(scene, (pointer.0 - panel_x, pointer.1))
        };
        match action {
            Action::Up if !focused => {
                let list = self.top();
                let first = (0..list.items.len()).find(|&at| list.items[at].item.can_focus());
                if list.focus.is_some() && list.focus != first {
                    return None;
                }
                self.set_back_focus(stage, true);
            }
            Action::Up => {}
            Action::Accept if focused => {
                if let Some(back) = &self.back {
                    back.press(stage);
                }
                return Some(self.back(stage));
            }
            Action::Point(px, py) => {
                self.pointer = (*px, *py);
                let on = over(self.pointer, stage.scene());
                if on != focused {
                    self.set_back_focus(stage, on);
                }
                if !on {
                    return None;
                }
            }
            Action::Click if over((x, y), stage.scene()) => return Some(self.back(stage)),
            Action::Back => return None,
            _ if focused => {
                self.set_back_focus(stage, false);
                return match action {
                    Action::Down => Some(PanelEvent::Used),
                    _ => None,
                };
            }
            _ => return None,
        }
        Some(PanelEvent::Used)
    }

    /// Focuses the Back button, the focused row looking unfocused meanwhile, or gives the focus back.
    fn set_back_focus(&mut self, stage: &mut impl Stage, focused: bool) {
        if let Some(back) = &mut self.back {
            back.set_focus(stage, focused);
        }
        self.show_item_focus(stage, !focused);
    }

    fn show_item_focus(&mut self, stage: &mut impl Stage, shown: bool) {
        let list = self.top_mut();
        if let Some(at) = list.focus {
            list.items[at].item.set_focus(stage, shown);
        }
    }

    /// Moves the focus by `steps` focusable items, stopping at the ends.
    fn move_focus(&mut self, stage: &mut impl Stage, steps: i32) {
        let list = self.top();
        let focusable: Vec<usize> = (0..list.items.len())
            .filter(|&i| list.items[i].item.can_focus())
            .collect();
        let Some(last) = focusable.len().checked_sub(1) else {
            return;
        };
        let at = list
            .focus
            .and_then(|focus| focusable.iter().position(|&i| i == focus))
            .unwrap_or(0);
        let to = (at as i64 + i64::from(steps)).clamp(0, last as i64) as usize;
        self.set_focus(stage, focusable[to]);
    }

    /// Focuses the first focusable item while nothing has the focus.
    fn focus_first(&mut self, stage: &mut impl Stage) {
        if self.focus().is_none() {
            self.move_focus(stage, 0);
        }
    }

    /// The pointer in the units of the item at `index` of the current list.
    fn pointer_in(&self, scene: &Scene, index: usize) -> (f32, f32) {
        let panel_x = scene.get(self.root).map_or(0.0, |root| root.x);
        let list = self.top();
        let (x, y) = self.pointer;
        (
            x - panel_x - self.content_x(),
            y - Self::TOP + list.scroll - list.items[index].y,
        )
    }

    /// The focusable item under the pointer.
    fn item_at(&self, scene: &Scene) -> Option<usize> {
        let (x, y) = self.pointer;
        let panel_x = scene.get(self.root)?.x;
        let list = self.top();
        let left = panel_x + self.content_x() - Self::ROW_OUT;
        let inside = x >= left
            && x < left + self.content_width() + 2.0 * Self::ROW_OUT
            && (Self::TOP..Self::BOTTOM).contains(&y);
        if !inside {
            return None;
        }
        let y = y - Self::TOP + list.scroll;
        list.items.iter().position(|placed| {
            placed.item.can_focus() && y >= placed.y && y < placed.y + placed.height
        })
    }

    fn add_list(&self, stage: &mut impl Stage, title: &str, trail: &str) -> List {
        let (x, width) = (self.content_x(), self.content_width());
        let scene = stage.scene();
        let root = scene.add(self.root, NodeKind::Group);
        let fit = Fit {
            width,
            lines: 1,
            ..Fit::default()
        };
        let mut title_label = Label::new(scene, root, theme::HEADING, self.title_fit());
        let mut trail_label = Label::new(scene, root, theme::META, fit);
        trail_label.set_colour(scene, theme::TEXT_DIM);
        let body = scene.add(root, NodeKind::Group);
        let content = scene.add(body, NodeKind::Group);
        let node = scene.node(body);
        (node.y, node.width, node.height, node.clip) =
            (Self::TOP, self.width, Self::BOTTOM - Self::TOP, true);
        title_label.set_text(stage, title, None);
        trail_label.set_text(stage, trail, None);
        let scene = stage.scene();
        set_position(scene, title_label.root(), self.title_x(), Self::TITLE_Y);
        set_position(scene, trail_label.root(), x, Self::TRAIL_Y);
        List {
            root,
            title: title_label,
            trail: trail_label,
            content,
            items: Vec::new(),
            bottom: 0.0,
            focus: None,
            scroll: 0.0,
        }
    }

    fn top(&self) -> &List {
        self.lists.last().expect("a panel has a list")
    }

    fn top_mut(&mut self) -> &mut List {
        self.lists.last_mut().expect("a panel has a list")
    }

    /// Where the content starts in the panel.
    fn content_x(&self) -> f32 {
        match self.side {
            Side::Left => theme::SAFE_X,
            Side::Right => Self::INNER,
        }
    }

    /// One line up to the content's end.
    fn title_fit(&self) -> Fit {
        Fit {
            width: self.content_width() - (self.title_x() - self.content_x()),
            lines: 1,
            ..Fit::default()
        }
    }

    /// The title starts after the Back button, as the Library's path does.
    fn title_x(&self) -> f32 {
        match self.back {
            Some(_) => self.content_x() + BackButton::TITLE_X - theme::SAFE_X,
            None => self.content_x(),
        }
    }

    /// The x of the panel outside the canvas.
    fn closed_x(&self, scene: &Scene) -> f32 {
        match self.side {
            Side::Left => -self.width,
            Side::Right => canvas_width(scene),
        }
    }
}

impl List {
    /// Adds an item at the bottom; its index.
    fn place(&mut self, item: Item, height: f32) -> usize {
        self.items.push(Placed {
            item,
            y: self.bottom,
            height,
        });
        self.bottom += height;
        self.items.len() - 1
    }
}
