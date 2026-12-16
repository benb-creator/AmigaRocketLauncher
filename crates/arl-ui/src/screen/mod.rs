//! Screens and overlays (State), and the `Navigator` that holds them, plays their transitions and routes
//! actions: top overlay → screen → global (Chain of Responsibility).

use std::rc::Rc;
use std::time::{Duration, Instant};

use arl_core::ConfirmButton;
use arl_media::Colour;
use arl_model::Game;

use crate::anim::{Animation, Target, Timeline};
use crate::text::Stage;
use crate::texts::Texts;
use crate::texture::Icon;
use crate::widget::button::{add_rect, set_area};
use crate::widget::hintbar::HintBar;
use crate::widget::toast::Toast;
use crate::{Action, InputDevice, NodeId, NodeKind, Scene, Ui, theme};

pub mod chooser;
pub mod controllers;
pub mod controls;
pub mod details;
pub mod details_sections;
pub mod emulator_settings;
pub mod first_start;
pub mod help;
pub mod launch;
pub mod library;
pub mod link_card;
pub mod panels;
pub mod reader;
pub mod search;
pub mod settings;
pub mod splash;
pub mod versions;
pub mod viewer;

/// What screens, overlays and the navigator work with: the `Ui`, or a stage of the tests.
pub trait Host: Stage {
    fn texts(&self) -> &Texts;
}

impl Host for Ui {
    fn texts(&self) -> &Texts {
        Ui::texts(self)
    }
}

/// A full screen of the UI.
///
/// A screen keeps its nodes in one group, `root()`; the navigator moves it into its layer of screens.
pub trait Screen<U = Ui> {
    /// The group with the screen's nodes; valid once the screen has entered.
    fn root(&self) -> NodeId;
    /// The screen shows: the first time, or again when the screen above it closed. It plays its way in.
    fn enter(&mut self, ui: &mut U);
    /// Another screen covers this one, or this one closes: it plays its way out within
    /// `Navigator::LINGER`. The root of a closed screen is removed after that.
    fn leave(&mut self, ui: &mut U);
    /// Applies what the screen's observers recorded.
    fn update(&mut self, ui: &mut U);
    fn act(&mut self, action: &Action, ui: &mut U) -> Transition<U>;
    fn hints(&self) -> Vec<Hint>;
    /// What the screen asks for by itself when the model changed under it (a game ended, a stick
    /// went): the navigator asks the top screen after `update`.
    fn next(&mut self, _ui: &mut U) -> Transition<U> {
        Transition::Stay
    }
    /// The game the screen is about: its page or its launch.
    fn game(&self) -> Option<&Rc<Game>> {
        None
    }
}

/// A panel, dialog or list over a screen. It gets the actions first and keeps those it does not pass on.
pub trait Overlay<U = Ui> {
    /// The group with the overlay's nodes; valid once the overlay has entered.
    fn root(&self) -> NodeId;
    /// The overlay opens: it builds its nodes, if not done yet, and plays its way in.
    fn enter(&mut self, ui: &mut U);
    /// The overlay closes and plays its way out; its root is removed after `Navigator::LINGER`.
    fn leave(&mut self, ui: &mut U);
    fn update(&mut self, ui: &mut U);
    fn act(&mut self, action: &Action, ui: &mut U) -> Transition<U>;
    fn hints(&self) -> Vec<Hint>;
    /// How much the overlay dims what is behind it.
    fn scrim(&self) -> Scrim {
        Scrim::Panel
    }
}

/// What the navigator does after an action.
pub enum Transition<U = Ui> {
    /// The action was used, or is ignored; nothing changes.
    Stay,
    /// The action is not for this one: the next in the chain (screen, then global) gets it.
    Pass,
    /// Opens a screen over the current one. Push, Pop and Replace close the overlays first.
    Push(Box<dyn Screen<U>>),
    /// Back to the screen below; the first screen never closes.
    Pop,
    Replace(Box<dyn Screen<U>>),
    Open(Box<dyn Overlay<U>>),
    /// Closes the top overlay.
    Close,
}

/// How much an overlay dims what is behind it (`ux.md` 1.1), and how fast (`ux.md` 4, rows 10 and 26).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scrim {
    Panel,
    Dialog,
}

impl Scrim {
    fn opacity(self) -> f32 {
        let colour = match self {
            Scrim::Panel => theme::SCRIM_PANEL,
            Scrim::Dialog => theme::SCRIM_DIALOG,
        };
        f32::from(colour.a) / 255.0
    }

    fn opening(self) -> Animation {
        match self {
            Scrim::Panel => Animation::PanelOpen,
            Scrim::Dialog => Animation::DialogScrim,
        }
    }

    fn closing(self) -> Animation {
        match self {
            Scrim::Panel => Animation::PanelClose,
            Scrim::Dialog => Animation::DialogClose,
        }
    }
}

/// One entry of the hint bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hint {
    pub action: Action,
    /// The words, from the text table.
    pub label: &'static str,
}

/// The width of the canvas in units (1440–2520): the width of the scene's root, which the `Ui` sets.
pub(crate) fn canvas_width(scene: &Scene) -> f32 {
    scene
        .get(scene.root())
        .map_or(0.0, |root| root.width)
        .max(theme::MIN_WIDTH)
}

/// The last link of the chain: what no overlay or screen used (full screen, help, quit).
type Global<U> = Box<dyn FnMut(&Action, &mut U) -> Transition<U>>;

/// The screen stack, the overlay stack over it, the hint bar and the toasts (`architecture.md` 6.3).
///
/// Layers from the bottom: screens; the overlays with one scrim below the top one; the hint bar; toasts.
pub struct Navigator<U: 'static = Ui> {
    screens: Vec<Box<dyn Screen<U>>>,
    overlays: Vec<Box<dyn Overlay<U>>>,
    global: Global<U>,
    screen_layer: NodeId,
    overlay_layer: NodeId,
    toast_layer: NodeId,
    scrim: NodeId,
    hint_bar: HintBar,
    /// The toast shown, right of the hints; a new one takes its place.
    toast: Option<Shown>,
    /// Roots of closed screens and overlays while they play their way out.
    leaving: Vec<NodeId>,
    /// The last pointer position, in canvas units.
    pointer: (f32, f32),
}

/// A toast, where it is and when it goes; the time starts at the first update after it came. A
/// click on it does its action, if it has one.
struct Shown {
    toast: Toast,
    x: f32,
    until: Option<Instant>,
    action: Option<ToastAction>,
}

/// What a click on a toast does.
pub type ToastAction = Box<dyn FnOnce()>;

impl<U: Host + 'static> Navigator<U> {
    /// Closed screens and overlays keep their nodes this long for their way out; the longest of
    /// `ux.md` 4 is the cover flying back when Details closes, 300 ms.
    pub const LINGER: Duration = Duration::from_millis(400);
    /// Toasts stay this long.
    const TOAST_STAYS: Duration = Duration::from_secs(5);
    /// A toast is centred on the line of the hints, at least this far from them.
    const TOAST_Y: f32 = HintBar::Y + (theme::META.line - Toast::HEIGHT) / 2.0;
    const TOAST_GAP: f32 = 48.0;

    /// Shows `first`; `global` gets the actions that no overlay or screen used.
    pub fn new(
        ui: &mut U,
        first: Box<dyn Screen<U>>,
        global: impl FnMut(&Action, &mut U) -> Transition<U> + 'static,
    ) -> Navigator<U> {
        let scene = ui.scene();
        let root = scene.root();
        let screen_layer = scene.add(root, NodeKind::Group);
        let overlay_layer = scene.add(root, NodeKind::Group);
        let scrim = add_rect(scene, overlay_layer, Colour::BLACK, [0.0; 4]);
        scene.node(scrim).opacity = 0.0;
        let hint_bar = HintBar::new(scene, root);
        let toast_layer = scene.add(root, NodeKind::Group);
        let mut navigator = Navigator {
            screens: Vec::new(),
            overlays: Vec::new(),
            global: Box::new(global),
            screen_layer,
            overlay_layer,
            toast_layer,
            scrim,
            hint_bar,
            toast: None,
            leaving: Vec::new(),
            pointer: (-1.0, -1.0),
        };
        navigator.show(ui, first);
        navigator
    }

    /// Passes an action down the chain: top overlay, top screen, global; then applies the transition.
    /// A click on a toast with an action does it; a click on a hint does what the hint says.
    pub fn act(&mut self, action: &Action, ui: &mut U) {
        if let Action::Point(x, y) = *action {
            self.pointer = (x, y);
            self.hint_bar.point(ui.scene(), self.pointer);
        }
        if *action == Action::Click
            && let Some(hinted) = self.hint_bar.action_at(ui.scene(), self.pointer)
        {
            self.act(&hinted, ui);
            return;
        }
        if *action == Action::Click
            && let Some(shown) = &self.toast
            && shown.action.is_some()
            && self.toast_area().is_some_and(|[x, y, width, height]| {
                let (px, py) = self.pointer;
                px >= x && px < x + width && py >= y && py < y + height
            })
            && let Some(shown) = self.toast.take()
        {
            shown.toast.hide(ui);
            if let Some(act) = shown.action {
                act();
            }
            return;
        }
        let mut transition = Transition::Pass;
        if let Some(overlay) = self.overlays.last_mut() {
            // A click on the scrim is Back: it closes a panel, or a dialog that has Close or Cancel.
            let beside = matches!(action, Action::Click)
                && !contains(ui.scene(), overlay.root(), self.pointer);
            transition = overlay.act(if beside { &Action::Back } else { action }, ui);
        }
        if let Transition::Pass = transition {
            transition = self.top().act(action, ui);
        }
        if let Transition::Pass = transition {
            transition = (self.global)(action, ui);
        }
        // A screen that closes on HOME passes it on to the one below: HOME on Search and Details is
        // the Library with the focus on the current tree's tab (`ux.md` 5).
        while *action == Action::Home
            && matches!(transition, Transition::Pop)
            && self.screens.len() > 1
        {
            self.apply(ui, transition);
            transition = self.top().act(action, ui);
        }
        self.apply(ui, transition);
    }

    /// Lets screens and overlays apply what they recorded, applies what the top screen asks for by
    /// itself, shows the hints of the top one, and lets toasts go when their time is up.
    pub fn update(&mut self, ui: &mut U, now: Instant) {
        for screen in &mut self.screens {
            screen.update(ui);
        }
        let transition = self.top().next(ui);
        self.apply(ui, transition);
        for overlay in &mut self.overlays {
            overlay.update(ui);
        }
        let hints = match self.overlays.last() {
            Some(overlay) => overlay.hints(),
            None => self.top().hints(),
        };
        self.hint_bar.set_hints(ui, &hints);
        self.hint_bar.update(ui);
        let Some(shown) = &mut self.toast else {
            return;
        };
        // An offer stays longer: there is something to do with it.
        let stays = match shown.action {
            Some(_) => 2 * Self::TOAST_STAYS,
            None => Self::TOAST_STAYS,
        };
        let until = *shown.until.get_or_insert(now + stays);
        shown.toast.update(ui);
        if until <= now {
            if let Some(shown) = self.toast.take() {
                shown.toast.hide(ui);
            }
            return;
        }
        // The hints changed: the toast keeps beside them.
        let x = self.fit_toast(ui);
        if let Some(shown) = &mut self.toast
            && x != shown.x
        {
            shown.toast.move_to(ui, x);
            shown.x = x;
        }
    }

    /// How long the loop may wait for the toast to go; none without one.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        self.toast.as_ref().map(|shown| {
            (shown.until).map_or(Duration::ZERO, |until| until.saturating_duration_since(now))
        })
    }

    /// Opens an overlay above the others, as a screen's `Transition::Open` does.
    pub fn open(&mut self, ui: &mut U, overlay: Box<dyn Overlay<U>>) {
        self.apply(ui, Transition::Open(overlay));
    }

    /// Shows a toast with an icon in its colour, in place of the one shown.
    pub fn add_toast(&mut self, ui: &mut U, icon: (Icon, Colour), text: &str) {
        self.add_offer(ui, icon, text, None);
    }

    /// A toast with an action: its words, and what a click on the toast does.
    pub fn add_offer(
        &mut self,
        ui: &mut U,
        icon: (Icon, Colour),
        text: &str,
        action: Option<(&str, ToastAction)>,
    ) {
        if let Some(old) = self.toast.take() {
            old.toast.hide(ui);
        }
        let (words, action) = action.unzip();
        let toast = Toast::new(ui, self.toast_layer, icon, text, words);
        self.toast = Some(Shown {
            toast,
            x: 0.0,
            until: None,
            action,
        });
        let x = self.fit_toast(ui);
        if let Some(shown) = &mut self.toast {
            shown.toast.show(ui, x, Self::TOAST_Y);
            shown.x = x;
        }
    }

    /// The text of the toast shown.
    pub fn toasts(&self) -> impl Iterator<Item = &str> {
        self.toast.iter().map(|shown| shown.toast.text())
    }

    /// Where the toast shown is (once it has moved in), in canvas units.
    pub fn toast_area(&self) -> Option<[f32; 4]> {
        let shown = self.toast.as_ref()?;
        Some([shown.x, Self::TOAST_Y, shown.toast.width(), Toast::HEIGHT])
    }

    /// Fits the toast between the hints and the right edge; its place.
    fn fit_toast(&mut self, ui: &mut U) -> f32 {
        let right = canvas_width(ui.scene()) - theme::SAFE_X;
        let room = right - self.hint_bar.right(ui.scene()) - Self::TOAST_GAP;
        let width = match &mut self.toast {
            Some(shown) => shown.toast.fit(ui, room),
            None => 0.0,
        };
        right - width
    }

    /// Glyphs of the device used last, with the "Confirm with" setting.
    pub fn set_device(&mut self, ui: &mut U, device: InputDevice, confirm: ConfirmButton) {
        self.hint_bar.set_device(ui, device, confirm);
    }

    /// The setting "Button hints".
    pub fn set_hints_shown(&self, scene: &mut Scene, shown: bool) {
        self.hint_bar.set_shown(scene, shown);
    }

    /// The hints shown.
    pub fn hints(&self) -> &[Hint] {
        self.hint_bar.hints()
    }

    /// Screens on the stack, at least one.
    pub fn screens(&self) -> usize {
        self.screens.len()
    }

    /// Overlays open.
    pub fn overlays(&self) -> usize {
        self.overlays.len()
    }

    /// The game the top screen is about.
    pub fn game(&self) -> Option<&Rc<Game>> {
        self.screens.last()?.game()
    }

    fn top(&mut self) -> &mut dyn Screen<U> {
        self.screens
            .last_mut()
            .expect("the navigator has a screen")
            .as_mut()
    }

    fn apply(&mut self, ui: &mut U, transition: Transition<U>) {
        match transition {
            Transition::Stay | Transition::Pass => {}
            Transition::Push(screen) => {
                self.close_overlays(ui);
                self.top().leave(ui);
                self.show(ui, screen);
            }
            Transition::Pop if self.screens.len() > 1 => {
                self.close_overlays(ui);
                self.drop_top(ui);
                self.top().enter(ui);
            }
            Transition::Pop => {}
            Transition::Replace(screen) => {
                self.close_overlays(ui);
                self.drop_top(ui);
                self.show(ui, screen);
            }
            Transition::Open(mut overlay) => {
                overlay.enter(ui);
                let opening = overlay.scrim().opening();
                self.overlays.push(overlay);
                self.place_scrim(ui, opening);
            }
            Transition::Close => self.close(ui),
        }
    }

    /// Enters a new screen and puts it on top.
    fn show(&mut self, ui: &mut U, mut screen: Box<dyn Screen<U>>) {
        screen.enter(ui);
        ui.scene().set_parent(screen.root(), self.screen_layer);
        self.screens.push(screen);
    }

    /// The top screen leaves and goes once its way out has played.
    fn drop_top(&mut self, ui: &mut U) {
        if let Some(mut screen) = self.screens.pop() {
            screen.leave(ui);
            self.linger(ui, screen.root());
        }
    }

    fn close(&mut self, ui: &mut U) {
        if let Some(mut overlay) = self.overlays.pop() {
            overlay.leave(ui);
            self.linger(ui, overlay.root());
            self.place_scrim(ui, overlay.scrim().closing());
        }
    }

    fn close_overlays(&mut self, ui: &mut U) {
        while !self.overlays.is_empty() {
            self.close(ui);
        }
    }

    /// Removes the root of a closed screen or overlay after `LINGER`.
    fn linger(&mut self, ui: &mut U, root: NodeId) {
        self.leaving.push(root);
        ui.animator().play(
            Timeline::new()
                .pause(Self::LINGER)
                .on_end(move |scene| scene.remove(root)),
        );
    }

    /// Puts the scrim right below the top overlay and fades it to that overlay's level, or out
    /// without overlays. Closing overlays stay above it while they leave.
    fn place_scrim(&mut self, ui: &mut U, animation: Animation) {
        let layer = self.overlay_layer;
        let scene = ui.scene();
        let width = canvas_width(scene);
        set_area(scene, self.scrim, [0.0, 0.0, width, theme::HEIGHT]);
        let opacity = match self.overlays.last() {
            Some(top) => {
                scene.set_parent(self.scrim, layer);
                scene.set_parent(top.root(), layer);
                top.scrim().opacity()
            }
            None => 0.0,
        };
        self.leaving.retain(|&root| scene.get(root).is_some());
        for &root in &self.leaving {
            if scene.get(root).and_then(|node| node.parent()) == Some(layer) {
                scene.set_parent(root, layer);
            }
        }
        ui.animator()
            .animate(self.scrim, Target::Opacity(opacity), animation);
    }
}

/// Whether a point in canvas units lies on a node of a layer at the canvas origin.
fn contains(scene: &Scene, node: NodeId, (x, y): (f32, f32)) -> bool {
    scene.get(node).is_some_and(|node| {
        x >= node.x && x < node.x + node.width && y >= node.y && y < node.y + node.height
    })
}

#[cfg(test)]
pub(crate) mod tests;
