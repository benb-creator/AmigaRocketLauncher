//! `TopBar`: the line at the top of the Library (`ux.md` 2.1, 2.2). Left the tabs of the category
//! trees and "Browse by" for the others; right, from the edge inwards, Menu, Search, View with the
//! number of active filters, the switch "Local | Local + Online", and the activity while something runs.

use arl_media::text::{Face, Fit, TextStyle};
use arl_model::TreeId;

use crate::screen::{Host, canvas_width};
use crate::text::{Label, Stage};
use crate::texts::{Texts, Word};
use crate::texture::Icon;
use crate::widget::button::{Button, Look, add_icon, add_plate, add_rect, set_area, set_position};
use crate::widget::switch::Switch;
use crate::widget::{Direction, FocusMove, Handled, Widget};
use crate::{Action, NodeId, NodeKind, Scene, ShapeNode, Ui, theme};

/// The items of the top bar, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TopItem {
    /// The tab of a tree.
    Tab(TreeId),
    /// The last tab: the trees without a tab on screen, in the View panel.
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
    /// The tabs in the order of `TABS`, each with the amber bar under its label.
    tabs: Vec<(TreeId, Button, NodeId)>,
    /// How many tabs fit; the others gave way to the room and are in Browse by.
    shown: usize,
    /// "Browse by" with its chevron and bar.
    browse: (Button, NodeId, NodeId),
    /// The tree the grid shows.
    tree: TreeId,
    activity: Button,
    /// The activity's words, also while only its ring shows; their width with the ring.
    words: (String, f32),
    /// Where the activity's ring goes, and the ring's size.
    ring: Option<(NodeId, f32)>,
    switch: Switch,
    view: Button,
    /// An amber disc with the number of active filters on the View button; hidden at none.
    count: (NodeId, Label),
    search: Button,
    menu: Button,
    focus: Option<TopItem>,
    /// The last pointer position, in canvas units.
    pointer: (f32, f32),
}

impl TopBar {
    /// The trees with a tab, in the order of use; the last ones give way first in a narrow window.
    pub const TABS: [TreeId; 5] = [
        TreeId::RecentlyPlayed,
        TreeId::Favourites,
        TreeId::Genres,
        TreeId::Folders,
        TreeId::All,
    ];
    /// Between items.
    const GAP: f32 = 8.0;
    /// The count disc on the View button, and the room it takes with its gap.
    const COUNT: f32 = 32.0;
    const TRAIL: f32 = 44.0;
    /// The activity with its ring alone is a disc.
    const RING_ITEM: f32 = Button::HEIGHT;
    /// Free at least between the last tab and the activity.
    const TABS_GAP: f32 = 24.0;
    /// Of the activity's words: the ring's gap to them.
    const RING_GAP: f32 = 12.0;
    /// A tab's label, 20 before and after it; the chevron of Browse by 8 after its label.
    const TAB_PADDING: f32 = 20.0;
    const CHEVRON_GAP: f32 = 8.0;
    /// The bar under the current tab's label, above the pill's lower edge.
    const BAR: f32 = 4.0;
    const BAR_ABOVE: f32 = 8.0;

    /// A top bar in `parent` (at the canvas origin) on the tree "All games", the switch off.
    pub fn new(host: &mut impl Host, parent: NodeId) -> TopBar {
        const COUNT_STYLE: TextStyle = TextStyle::new(Face::SemiBold, 24.0, 32.0);
        let tab_look = Look {
            ink: theme::TEXT_DIM,
            padding: Self::TAB_PADDING,
            ..Look::FLAT
        };
        let texts = Texts::new(host.texts().language());
        let root = host.scene().add(parent, NodeKind::Group);
        let tabs: Vec<(TreeId, Button, NodeId)> = (Self::TABS.iter())
            .map(|&tree| {
                let button = Button::new(host, root, Self::tab_word(&texts, tree), tab_look);
                let bar = Self::add_bar(host.scene(), &button);
                (tree, button, bar)
            })
            .collect();
        let mut browse = Button::new(host, root, texts.get(Word::BrowseBy), tab_look);
        let scene = host.scene();
        browse.set_insets(scene, 0.0, Self::CHEVRON_GAP + theme::ICON_SMALL);
        let chevron = add_icon(
            scene,
            browse.root(),
            Icon::ChevronDown,
            theme::TEXT_DIM,
            (0.0, (Button::HEIGHT - theme::ICON_SMALL) / 2.0),
            theme::ICON_SMALL,
        );
        let chevron_x = browse.width() - Self::TAB_PADDING - theme::ICON_SMALL;
        scene.node(chevron).x = chevron_x;
        let bar = Self::add_bar(scene, &browse);
        let activity_look = Look {
            style: theme::META,
            ink: theme::TEXT_DIM,
            ..Look::FLAT
        };
        let activity = Button::new(host, root, "", activity_look);
        host.scene().node(activity.root()).visible = false;
        let [view, local, both] =
            [Word::View, Word::Local, Word::LocalAndOnline].map(|word| texts.get(word));
        let switch = Switch::new(host, root, [local, both], false);
        let mut view = Button::new(host, root, view, Look::FLAT);
        let scene = host.scene();
        view.set_icon(scene, Some(Icon::View));
        let plate = add_plate(scene, view.root(), theme::ACCENT, [0.0; 4], ShapeNode::PILL);
        let mut number = Label::new(scene, plate, COUNT_STYLE, Fit::default());
        number.set_colour(scene, theme::BG);
        scene.node(plate).visible = false;
        let mut search = Button::new(host, root, "", Look::FLAT);
        search.set_icon(host.scene(), Some(Icon::Search));
        let mut menu = Button::new(host, root, "", Look::FLAT);
        menu.set_icon(host.scene(), Some(Icon::More));
        let mut bar = TopBar {
            root,
            shown: tabs.len(),
            tabs,
            browse: (browse, chevron, bar),
            tree: TreeId::All,
            activity,
            words: (String::new(), 0.0),
            ring: None,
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

    /// The tree the grid shows: its tab is marked, or Browse by while it has no tab on screen.
    pub fn set_tree(&mut self, stage: &mut impl Stage, tree: TreeId) {
        self.tree = tree;
        self.paint(stage);
    }

    /// The tab that stands for the current tree: its own, or Browse by.
    pub fn current_tab(&self) -> TopItem {
        match self.tabs[..self.shown]
            .iter()
            .any(|(tree, ..)| *tree == self.tree)
        {
            true => TopItem::Tab(self.tree),
            false => TopItem::BrowseBy,
        }
    }

    /// The trees with a tab on screen, left to right.
    pub fn tabs(&self) -> Vec<TreeId> {
        self.tabs[..self.shown]
            .iter()
            .map(|(tree, ..)| *tree)
            .collect()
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

    /// The most important background job in words ("Scanning GAMES-2 · 62 %"); empty hides it. The
    /// words show where they fit between the tabs and the switch, else the ring alone.
    pub fn set_activity(&mut self, stage: &mut impl Stage, text: &str) {
        if text != self.words.0 {
            self.activity.set_text(stage, text);
            self.activity
                .set_insets(stage.scene(), self.ring_lead(true), 0.0);
            self.words = (text.into(), self.activity.width());
        }
        stage.scene().node(self.activity.root()).visible = !text.is_empty();
        if text.is_empty() && self.focus == Some(TopItem::Activity) {
            self.set_focus(stage, Some(TopItem::Switch));
        }
        self.lay_out(stage);
    }

    /// The words of the activity, also while only its ring shows.
    pub fn activity(&self) -> &str {
        &self.words.0
    }

    /// Makes room for the activity's ring of `size`; the group to draw it in, whose (0, 0) is the
    /// ring's top-left corner.
    pub fn set_activity_ring(&mut self, stage: &mut impl Stage, size: f32) -> NodeId {
        let slot = stage.scene().add(self.activity.root(), NodeKind::Group);
        self.ring = Some((slot, size));
        let text = std::mem::take(&mut self.words.0);
        self.set_activity(stage, &text);
        slot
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
        self.focus = item;
        self.paint(stage);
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
        for (_, button, _) in &mut self.tabs {
            changed |= button.update(stage);
        }
        for button in [
            &mut self.browse.0,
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
        let mut items: Vec<TopItem> = self.tabs[..self.shown]
            .iter()
            .map(|(tree, ..)| TopItem::Tab(*tree))
            .collect();
        items.push(TopItem::BrowseBy);
        if !self.words.0.is_empty() {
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
            TopItem::Tab(tree) => {
                let at = Self::TABS.iter().position(|&tab| tab == tree);
                &mut self.tabs[at.expect("a tree with a tab")].1
            }
            TopItem::BrowseBy => &mut self.browse.0,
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
            TopItem::Tab(tree) => {
                let (_, button, _) = (self.tabs.iter())
                    .find(|(tab, ..)| *tab == tree)
                    .expect("a tree with a tab");
                (button.root(), button.width())
            }
            TopItem::BrowseBy => (self.browse.0.root(), self.browse.0.width()),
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

    /// The label of a tree's tab: short words for the long names.
    fn tab_word(texts: &Texts, tree: TreeId) -> &'static str {
        texts.get(match tree {
            TreeId::RecentlyPlayed => Word::Recent,
            TreeId::All => Word::All,
            TreeId::Favourites => Word::Favourites,
            TreeId::Genres => Word::Genres,
            _ => Word::Folders,
        })
    }

    /// The bar under a tab's label, hidden until its tree is the current one.
    fn add_bar(scene: &mut Scene, tab: &Button) -> NodeId {
        let y = Button::HEIGHT - Self::BAR_ABOVE - Self::BAR;
        let label = tab.width() - 2.0 * Self::TAB_PADDING;
        let area = [Self::TAB_PADDING, y, label, Self::BAR];
        let bar = add_rect(scene, tab.root(), theme::ACCENT, area);
        scene.node(bar).visible = false;
        bar
    }

    /// The current tab amber with its bar, the others dim; on a focused tab label and bar are `bg`.
    fn paint(&mut self, stage: &mut impl Stage) {
        let current = self.current_tab();
        let focus = self.focus;
        let tabs = (self.tabs.iter_mut())
            .map(|(tree, button, bar)| (TopItem::Tab(*tree), button, *bar, None))
            .chain([(
                TopItem::BrowseBy,
                &mut self.browse.0,
                self.browse.2,
                Some(self.browse.1),
            )]);
        for (item, button, bar, chevron) in tabs {
            let ink = match item == current {
                true => theme::ACCENT,
                false => theme::TEXT_DIM,
            };
            button.set_ink(stage, ink);
            let mark = match focus == Some(item) {
                true => theme::BG,
                false => theme::ACCENT,
            };
            let scene = stage.scene();
            let node = scene.node(bar);
            node.visible = item == current;
            node.set_colour(mark);
            if let Some(chevron) = chevron {
                scene.node(chevron).set_colour(button.ink());
            }
        }
    }

    /// Before the ring: room for it with its gap to the words, or the room that makes the item a disc.
    fn ring_lead(&self, words: bool) -> f32 {
        let padding = Look::FLAT.padding;
        match (self.ring, words) {
            (Some((_, size)), true) => size + Self::RING_GAP,
            _ => Self::RING_ITEM - 2.0 * padding,
        }
    }

    /// Right items from the safe margin inwards. The tabs from the left one, as many as fit with
    /// room for the activity's ring and the count disc, shown or not, so no tab moves when a job
    /// starts or a filter is set. The activity's words show where they fit between tabs and switch.
    pub fn lay_out(&mut self, stage: &mut impl Stage) {
        let (_, after) = Look::FLAT.icon_padding;
        let scene = stage.scene();
        let top = theme::SAFE_Y;
        let mut right = canvas_width(scene) - theme::SAFE_X;
        for button in [&self.menu, &self.search, &self.view] {
            right -= button.width();
            set_position(scene, button.root(), right, top);
            right -= Self::GAP;
        }
        let count = [
            self.view.width() - after - Self::COUNT,
            (Button::HEIGHT - Self::COUNT) / 2.0,
            Self::COUNT,
            Self::COUNT,
        ];
        set_area(scene, self.count.0, count);
        right -= self.switch.width();
        let switch_top = top + (Button::HEIGHT - Switch::HEIGHT) / 2.0;
        set_position(scene, self.switch.root(), right, switch_top);
        let counted = match scene.get(self.count.0).is_some_and(|plate| plate.visible) {
            true => 0.0,
            false => Self::TRAIL,
        };
        let end = right - counted - Self::GAP - Self::RING_ITEM - Self::TABS_GAP;
        let browse = self.browse.0.width();
        let widths: Vec<f32> = self.tabs.iter().map(|(_, tab, _)| tab.width()).collect();
        let mut shown = widths.len();
        while shown > 0 && theme::SAFE_X + widths[..shown].iter().sum::<f32>() + browse > end {
            shown -= 1;
        }
        self.shown = shown;
        let mut x = theme::SAFE_X;
        for (at, (_, tab, _)) in self.tabs.iter().enumerate() {
            let node = scene.node(tab.root());
            node.visible = at < shown;
            (node.x, node.y) = (x, top);
            if at < shown {
                x += tab.width();
            }
        }
        set_position(scene, self.browse.0.root(), x, top);
        let tabs_end = x + browse;
        if !self.words.0.is_empty() {
            let words = right - Self::GAP - self.words.1 >= tabs_end + Self::TABS_GAP;
            let shows_words = !self.activity.text().is_empty();
            if words != shows_words {
                let text = if words {
                    self.words.0.clone()
                } else {
                    String::new()
                };
                self.activity.set_text(stage, &text);
            }
            let lead = self.ring_lead(words);
            self.activity.set_insets(stage.scene(), lead, 0.0);
            let scene = stage.scene();
            if let Some((slot, size)) = self.ring {
                let x = match words {
                    true => Look::FLAT.padding,
                    false => (Self::RING_ITEM - size) / 2.0,
                };
                set_position(scene, slot, x, (Button::HEIGHT - size) / 2.0);
            }
            right -= Self::GAP + self.activity.width();
            set_position(scene, self.activity.root(), right, top);
        }
        if let Some(TopItem::Tab(tree)) = self.focus
            && !self.tabs().contains(&tree)
        {
            self.set_focus(stage, Some(TopItem::BrowseBy));
        }
        self.paint(stage);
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
