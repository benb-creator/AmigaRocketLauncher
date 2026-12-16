//! `TopBar`: the line at the top of the Library (`ux.md` 2.1). Left the Browse-by button with the path;
//! right, from the edge inwards, Menu, Search, View with the number of active filters, the switch
//! "Local | Local + Online", and the activity while something runs.

use arl_media::text::{Face, Fit, TextStyle};

use crate::anim::{Animation, Target, Timeline};
use crate::screen::{Host, canvas_width};
use crate::text::{Label, Stage};
use crate::texts::Word;
use crate::widget::button::{Button, Look, add_rect, set_area, set_position};
use crate::widget::switch::Switch;
use crate::widget::{Direction, FocusMove, Handled, Widget};
use crate::{Action, NodeId, NodeKind, Scene, Ui, theme};

/// The items of the top bar, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TopItem {
    BrowseBy,
    Activity,
    Switch,
    View,
    Search,
    Menu,
}

/// The top bar. Its owner sets what it shows, moves the focus into it and does what an item stands
/// for when `act` reports Accept on it.
pub struct TopBar {
    root: NodeId,
    browse: Button,
    /// The menu icon of the Browse-by button: three lines.
    bars: [NodeId; 3],
    activity: Button,
    switch: Switch,
    view: Button,
    /// An amber plate with the number of active filters on the View button; hidden at none.
    count: (NodeId, Label),
    search: Button,
    menu: Button,
    focus: Option<TopItem>,
    /// The last pointer position, in canvas units.
    pointer: (f32, f32),
}

impl TopBar {
    /// Between items.
    const GAP: f32 = 8.0;
    /// The icon left of the path, and the room it takes with its gap.
    const ICON: f32 = 28.0;
    const LEAD: f32 = 48.0;
    /// The count plate on the View button, and the room it takes with its gap.
    const COUNT: f32 = 32.0;
    const TRAIL: f32 = 44.0;

    /// A top bar in `parent` (at the canvas origin) with the path "All games" and the switch off.
    pub fn new(host: &mut impl Host, parent: NodeId) -> TopBar {
        const COUNT_STYLE: TextStyle = TextStyle::new(Face::SemiBold, 24.0, 32.0);
        let texts = host.texts();
        let [all, view, search, menu, local, both] = [
            Word::AllGames,
            Word::View,
            Word::Search,
            Word::Menu,
            Word::Local,
            Word::LocalAndOnline,
        ]
        .map(|word| texts.get(word));
        let root = host.scene().add(parent, NodeKind::Group);
        let mut browse = Button::new(host, root, all, Look::FLAT);
        let scene = host.scene();
        browse.set_insets(scene, Self::LEAD, 0.0);
        let bars = [0.0, 1.0, 2.0].map(|i| {
            let area = [Look::FLAT.padding, 21.0 + 9.0 * i, Self::ICON, 4.0];
            add_rect(scene, browse.root(), theme::TEXT, area)
        });
        let activity_look = Look {
            style: theme::META,
            ink: theme::TEXT_DIM,
            ..Look::FLAT
        };
        let activity = Button::new(host, root, "", activity_look);
        host.scene().node(activity.root()).visible = false;
        let switch = Switch::new(host, root, [local, both], false);
        let view = Button::new(host, root, view, Look::FLAT);
        let scene = host.scene();
        let plate = add_rect(scene, view.root(), theme::ACCENT, [0.0; 4]);
        let mut number = Label::new(scene, plate, COUNT_STYLE, Fit::default());
        number.set_colour(scene, theme::BG);
        scene.node(plate).visible = false;
        let search = Button::new(host, root, search, Look::FLAT);
        let menu = Button::new(host, root, menu, Look::FLAT);
        let mut bar = TopBar {
            root,
            browse,
            bars,
            activity,
            switch,
            view,
            count: (plate, number),
            search,
            menu,
            focus: None,
            pointer: (-1.0, -1.0),
        };
        bar.lay_out(host);
        bar
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    /// The node path of the Browse-by button, e.g. ["Genres", "Shooter"].
    pub fn set_path(&mut self, stage: &mut impl Stage, parts: &[&str]) {
        self.browse.set_text(stage, &parts.join(" › "));
        self.lay_out(stage);
    }

    pub fn path(&self) -> &str {
        self.browse.text()
    }

    /// The switch "Local | Local + Online".
    pub fn set_online(&mut self, stage: &mut impl Stage, on: bool) {
        self.switch.set_on(stage, on);
    }

    pub fn is_online(&self) -> bool {
        self.switch.is_on()
    }

    /// The number of active filters on the View button; none hides it.
    pub fn set_filters(&mut self, stage: &mut impl Stage, count: usize) {
        let (plate, number) = &mut self.count;
        let shown = count > 0;
        number.set_text(stage, &count.to_string(), None);
        let (width, height) = number.size();
        let scene = stage.scene();
        scene.node(*plate).visible = shown;
        let (x, y) = ((Self::COUNT - width) / 2.0, (Self::COUNT - height) / 2.0);
        set_position(scene, number.root(), x, y);
        let trail = if shown { Self::TRAIL } else { 0.0 };
        self.view.set_insets(scene, 0.0, trail);
        self.lay_out(stage);
    }

    /// The most important background job in words ("Scanning GAMES-2 · 62 %"); empty hides it.
    pub fn set_activity(&mut self, stage: &mut impl Stage, text: &str) {
        self.activity.set_text(stage, text);
        stage.scene().node(self.activity.root()).visible = !text.is_empty();
        if text.is_empty() && self.focus == Some(TopItem::Activity) {
            self.set_focus(stage, Some(TopItem::Switch));
        }
        self.lay_out(stage);
    }

    /// Makes room of `width` left of the activity's words for its ring; the group to draw it in, whose
    /// (0, 0) is the item's top-left corner.
    pub fn set_activity_lead(&mut self, stage: &mut impl Stage, width: f32) -> NodeId {
        self.activity.set_insets(stage.scene(), width, 0.0);
        self.lay_out(stage);
        self.activity.root()
    }

    /// The focused item; none while the focus is elsewhere on the screen.
    pub fn focused(&self) -> Option<TopItem> {
        self.focus
    }

    pub fn set_focus(&mut self, stage: &mut impl Stage, item: Option<TopItem>) {
        if item == self.focus {
            return;
        }
        for (item, focused) in [(self.focus, false), (item, true)] {
            match item {
                Some(TopItem::Switch) => self.switch.set_focus(stage, focused),
                Some(item) => self.button(item).set_focus(stage, focused),
                None => {}
            }
        }
        if [self.focus, item].contains(&Some(TopItem::BrowseBy)) {
            let ink = self.browse.ink();
            let timeline = self.bars.iter().fold(Timeline::new(), |timeline, &bar| {
                timeline.tween(bar, Target::Colour(ink), Animation::ControlFocus)
            });
            stage.animator().play(timeline);
        }
        self.focus = item;
    }

    /// Focuses the item nearest to `x`, for the focus coming up from the grid.
    pub fn set_focus_near(&mut self, stage: &mut impl Stage, x: f32) {
        let scene = stage.scene();
        let nearest = self.items().into_iter().min_by(|a, b| {
            let distance = |item| {
                let (left, width) = self.place(scene, item);
                (left + width / 2.0 - x).abs()
            };
            distance(*a).total_cmp(&distance(*b))
        });
        self.set_focus(stage, nearest);
    }

    /// Left and Right move between the items; at the ends the focus stays and the move is the owner's.
    pub fn focus(&mut self, direction: Direction, stage: &mut impl Stage) -> FocusMove {
        let items = self.items();
        let at = self
            .focus
            .and_then(|focus| items.iter().position(|&item| item == focus));
        let next = match (direction, at) {
            (Direction::Left, Some(at)) if at > 0 => items[at - 1],
            (Direction::Right, Some(at)) if at + 1 < items.len() => items[at + 1],
            _ => return FocusMove::Edge,
        };
        self.set_focus(stage, Some(next));
        FocusMove::Moved
    }

    /// Accept on the focused item (the owner then reads `focused()`), Left and Right between items,
    /// the pointer focuses and a click accepts.
    pub fn act(&mut self, action: &Action, stage: &mut impl Stage) -> Handled {
        let moved = |movement| {
            if movement == FocusMove::Moved {
                Handled::Yes
            } else {
                Handled::No
            }
        };
        match action {
            Action::Left => moved(self.focus(Direction::Left, stage)),
            Action::Right => moved(self.focus(Direction::Right, stage)),
            Action::Accept => self.accept(stage),
            Action::Point(x, y) => {
                self.pointer = (*x, *y);
                let item = self.item_at(stage.scene());
                if item.is_some() {
                    self.set_focus(stage, item);
                    Handled::Yes
                } else {
                    Handled::No
                }
            }
            Action::Click if self.focus.is_some() && self.item_at(stage.scene()) == self.focus => {
                self.accept(stage)
            }
            _ => Handled::No,
        }
    }

    /// Shows texts whose textures became ready. True if the scene changed.
    pub fn update(&mut self, stage: &mut impl Stage) -> bool {
        let mut changed = self.switch.update(stage) | self.count.1.update(stage);
        for button in [
            &mut self.browse,
            &mut self.activity,
            &mut self.view,
            &mut self.search,
            &mut self.menu,
        ] {
            changed |= button.update(stage);
        }
        changed
    }

    fn accept(&mut self, stage: &mut impl Stage) -> Handled {
        match self.focus {
            Some(TopItem::Switch) => Handled::Yes,
            Some(item) => self.button(item).act(&Action::Accept, stage),
            None => Handled::No,
        }
    }

    /// The items shown, left to right.
    fn items(&self) -> Vec<TopItem> {
        let mut items = vec![TopItem::BrowseBy];
        if !self.activity.text().is_empty() {
            items.push(TopItem::Activity);
        }
        items.extend([
            TopItem::Switch,
            TopItem::View,
            TopItem::Search,
            TopItem::Menu,
        ]);
        items
    }

    fn button(&mut self, item: TopItem) -> &mut Button {
        match item {
            TopItem::BrowseBy => &mut self.browse,
            TopItem::Activity => &mut self.activity,
            TopItem::View => &mut self.view,
            TopItem::Search => &mut self.search,
            TopItem::Menu => &mut self.menu,
            TopItem::Switch => unreachable!("the switch is not a button"),
        }
    }

    /// The left edge and width of an item.
    pub(crate) fn place(&self, scene: &Scene, item: TopItem) -> (f32, f32) {
        let (root, width) = match item {
            TopItem::BrowseBy => (self.browse.root(), self.browse.width()),
            TopItem::Activity => (self.activity.root(), self.activity.width()),
            TopItem::Switch => (self.switch.root(), self.switch.width()),
            TopItem::View => (self.view.root(), self.view.width()),
            TopItem::Search => (self.search.root(), self.search.width()),
            TopItem::Menu => (self.menu.root(), self.menu.width()),
        };
        (scene.get(root).map_or(0.0, |node| node.x), width)
    }

    /// The item under the pointer.
    fn item_at(&self, scene: &Scene) -> Option<TopItem> {
        let (x, y) = self.pointer;
        if !(theme::SAFE_Y..theme::SAFE_Y + Button::HEIGHT).contains(&y) {
            return None;
        }
        self.items().into_iter().find(|&item| {
            let (left, width) = self.place(scene, item);
            x >= left && x < left + width
        })
    }

    /// Right items from the safe margin inwards, the Browse-by button from the left one; the path is
    /// cut where the items on the right begin.
    fn lay_out(&mut self, stage: &mut impl Stage) {
        let padding = Look::FLAT.padding;
        let scene = stage.scene();
        let top = theme::SAFE_Y;
        let mut right = canvas_width(scene) - theme::SAFE_X + padding;
        for button in [&self.menu, &self.search, &self.view] {
            right -= button.width();
            set_position(scene, button.root(), right, top);
            right -= Self::GAP;
        }
        let count = [
            self.view.width() - padding - Self::COUNT,
            (Button::HEIGHT - Self::COUNT) / 2.0,
            Self::COUNT,
            Self::COUNT,
        ];
        set_area(scene, self.count.0, count);
        right -= self.switch.width();
        let switch_top = top + (Button::HEIGHT - Switch::HEIGHT) / 2.0;
        set_position(scene, self.switch.root(), right, switch_top);
        if !self.activity.text().is_empty() {
            right -= Self::GAP + self.activity.width();
            set_position(scene, self.activity.root(), right, top);
        }
        let left = theme::SAFE_X - padding;
        let room = right - 3.0 * Self::GAP - left - 2.0 * padding - Self::LEAD;
        self.browse.set_max_width(stage, room);
        set_position(stage.scene(), self.browse.root(), left, top);
    }
}

impl Widget for TopBar {
    fn root(&self) -> NodeId {
        self.root
    }

    fn update(&mut self, ui: &mut Ui) {
        TopBar::update(self, ui);
    }

    fn act(&mut self, action: &Action, ui: &mut Ui) -> Handled {
        TopBar::act(self, action, ui)
    }

    fn focus(&mut self, direction: Direction, ui: &mut Ui) -> FocusMove {
        TopBar::focus(self, direction, ui)
    }
}
