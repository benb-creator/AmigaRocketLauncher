use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use arl_model::{Language, TreeId};

use super::*;
use crate::anim::Animator;
use crate::texture::tests::Kit;
use crate::texture::{Icon, TextureCache};
use crate::widget::dialog::Dialog;
use crate::widget::panel::{Panel, PanelEvent, Side};
use crate::widget::row::Row;
use crate::widget::topbar::{TopBar, TopItem};
use crate::widget::{Direction, FocusMove, Handled};

/// A stage with texts, on a canvas 1920 units wide.
pub(crate) struct TestHost {
    pub(crate) kit: Kit,
    texts: Texts,
}

impl TestHost {
    pub(crate) fn new(name: &str) -> TestHost {
        let mut kit = Kit::new(name, 1 << 22);
        let root = kit.scene.root();
        kit.scene.node(root).width = 1920.0;
        TestHost {
            kit,
            texts: Texts::new(Language(*b"en")),
        }
    }

    fn node(&self, node: NodeId) -> &crate::Node {
        self.kit.scene.get(node).expect("the node is in the scene")
    }

    fn exists(&self, node: NodeId) -> bool {
        self.kit.scene.get(node).is_some()
    }
}

impl Stage for TestHost {
    fn scene(&mut self) -> &mut Scene {
        &mut self.kit.scene
    }

    fn animator(&mut self) -> &mut Animator {
        &mut self.kit.animator
    }

    fn textures(&mut self) -> &mut TextureCache {
        &mut self.kit.textures
    }
}

impl Host for TestHost {
    fn texts(&self) -> &Texts {
        &self.texts
    }
}

/// Plays the animations to their end.
pub(crate) fn finish(kit: &mut Kit) {
    let start = Instant::now();
    kit.animator.advance(start, &mut kit.scene);
    kit.animator
        .advance(start + Duration::from_secs(2), &mut kit.scene);
}

/// What the probes did, in order.
type Log = Rc<RefCell<Vec<String>>>;

/// What a probe does with an action; `None` passes it on.
type React = Box<dyn FnMut(&Action) -> Option<Transition<TestHost>>>;

/// A screen or overlay that logs what the navigator asks of it.
struct Probe {
    name: &'static str,
    log: Log,
    root: NodeId,
    react: React,
}

impl Probe {
    fn new(
        name: &'static str,
        log: &Log,
        react: impl FnMut(&Action) -> Option<Transition<TestHost>> + 'static,
    ) -> Box<Probe> {
        Box::new(Probe {
            name,
            log: log.clone(),
            root: NodeId::default(),
            react: Box::new(react),
        })
    }

    /// A probe that uses nothing.
    fn idle(name: &'static str, log: &Log) -> Box<Probe> {
        Probe::new(name, log, |_| None)
    }

    fn note(&self, what: &str) {
        self.log.borrow_mut().push(format!("{} {what}", self.name));
    }

    fn build(&mut self, ui: &mut TestHost) {
        if !ui.exists(self.root) {
            let scene = ui.scene();
            let parent = scene.root();
            self.root = add_rect(scene, parent, Colour::WHITE, [100.0, 100.0, 400.0, 300.0]);
        }
    }

    fn react(&mut self, action: &Action) -> Transition<TestHost> {
        self.note(&format!("{action:?}"));
        (self.react)(action).unwrap_or(Transition::Pass)
    }

    fn hint_list(&self) -> Vec<Hint> {
        vec![Hint {
            action: Action::Back,
            label: self.name,
        }]
    }
}

impl Screen<TestHost> for Probe {
    fn root(&self) -> NodeId {
        self.root
    }

    fn enter(&mut self, ui: &mut TestHost) {
        self.build(ui);
        self.note("enter");
    }

    fn leave(&mut self, _ui: &mut TestHost) {
        self.note("leave");
    }

    fn update(&mut self, _ui: &mut TestHost) {}

    fn act(&mut self, action: &Action, _ui: &mut TestHost) -> Transition<TestHost> {
        self.react(action)
    }

    fn hints(&self) -> Vec<Hint> {
        self.hint_list()
    }
}

impl Overlay<TestHost> for Probe {
    fn root(&self) -> NodeId {
        self.root
    }

    fn enter(&mut self, ui: &mut TestHost) {
        self.build(ui);
        self.note("open");
    }

    fn leave(&mut self, _ui: &mut TestHost) {
        self.note("close");
    }

    fn update(&mut self, _ui: &mut TestHost) {}

    fn act(&mut self, action: &Action, _ui: &mut TestHost) -> Transition<TestHost> {
        self.react(action)
    }

    fn hints(&self) -> Vec<Hint> {
        self.hint_list()
    }

    fn scrim(&self) -> Scrim {
        if self.name.starts_with("dialog") {
            Scrim::Dialog
        } else {
            Scrim::Panel
        }
    }
}

/// The log since the last call.
fn taken(log: &Log) -> Vec<String> {
    log.borrow_mut().drain(..).collect()
}

fn navigator(ui: &mut TestHost, log: &Log, first: Box<Probe>) -> Navigator<TestHost> {
    let global = log.clone();
    Navigator::new(ui, first, move |action, _| {
        global.borrow_mut().push(format!("global {action:?}"));
        Transition::Stay
    })
}

#[test]
fn actions_go_from_the_top_overlay_to_the_screen_to_global() {
    let mut ui = TestHost::new("t26-route");
    let log = Log::default();
    let screen = Probe::new("library", &log, |action| {
        matches!(action, Action::Down).then_some(Transition::Stay)
    });
    let mut navigator = navigator(&mut ui, &log, screen);
    assert_eq!(taken(&log), ["library enter"]);

    navigator.act(&Action::Down, &mut ui);
    assert_eq!(taken(&log), ["library Down"], "the screen used it");
    navigator.act(&Action::Fullscreen, &mut ui);
    assert_eq!(taken(&log), ["library Fullscreen", "global Fullscreen"]);

    let panel = Probe::new("panel", &log, |action| match action {
        Action::Up => Some(Transition::Stay),
        Action::Back => Some(Transition::Close),
        _ => None,
    });
    navigator.apply(&mut ui, Transition::Open(panel));
    assert_eq!(taken(&log), ["panel open"]);
    assert_eq!(navigator.overlays(), 1);
    navigator.act(&Action::Up, &mut ui);
    assert_eq!(taken(&log), ["panel Up"], "the overlay kept it");
    navigator.act(&Action::Down, &mut ui);
    assert_eq!(taken(&log), ["panel Down", "library Down"]);
    navigator.act(&Action::Help, &mut ui);
    assert_eq!(taken(&log), ["panel Help", "library Help", "global Help"]);

    // A click beside the overlay is Back for the overlay; a click on it is a click.
    navigator.act(&Action::Point(200.0, 200.0), &mut ui);
    navigator.act(&Action::Click, &mut ui);
    assert!(taken(&log).ends_with(&[
        "panel Click".to_owned(),
        "library Click".to_owned(),
        "global Click".to_owned()
    ]));
    navigator.act(&Action::Point(1500.0, 900.0), &mut ui);
    taken(&log);
    navigator.act(&Action::Click, &mut ui);
    assert_eq!(taken(&log), ["panel Back", "panel close"]);
    assert_eq!(navigator.overlays(), 0);
}

#[test]
fn push_pop_and_replace_enter_and_leave_screens_in_order() {
    let mut ui = TestHost::new("t26-stack");
    let log = Log::default();
    let details_log = log.clone();
    let library = Probe::new("library", &log, move |action| match action {
        Action::Accept => Some(Transition::Push(Probe::new(
            "details",
            &details_log,
            |action| matches!(action, Action::Back).then_some(Transition::Pop),
        ))),
        Action::Back => Some(Transition::Pop),
        _ => None,
    });
    let mut navigator = navigator(&mut ui, &log, library);
    taken(&log);

    navigator.act(&Action::Accept, &mut ui);
    assert_eq!(
        taken(&log),
        ["library Accept", "library leave", "details enter"]
    );
    assert_eq!(navigator.screens(), 2);
    let layer = navigator.screen_layer;
    let roots = ui.node(layer).children().to_vec();
    assert_eq!(roots.len(), 2, "both screens are in the layer of screens");
    let details = roots[1];
    assert!(
        navigator.hints().is_empty(),
        "hints come with the next update"
    );
    navigator.update(&mut ui, Instant::now());
    assert_eq!(navigator.hints()[0].label, "details");

    navigator.act(&Action::Back, &mut ui);
    assert_eq!(
        taken(&log),
        ["details Back", "details leave", "library enter"]
    );
    assert_eq!(navigator.screens(), 1);
    assert!(ui.exists(details), "the closed screen plays its way out");
    finish(&mut ui.kit);
    assert!(!ui.exists(details), "then its nodes go");
    navigator.update(&mut ui, Instant::now());
    assert_eq!(navigator.hints()[0].label, "library");

    // The first screen never closes.
    navigator.act(&Action::Back, &mut ui);
    assert_eq!(taken(&log), ["library Back"]);
    assert_eq!(navigator.screens(), 1);

    let old = ui.node(layer).children()[0];
    navigator.apply(&mut ui, Transition::Replace(Probe::idle("search", &log)));
    assert_eq!(taken(&log), ["library leave", "search enter"]);
    assert_eq!(navigator.screens(), 1);
    finish(&mut ui.kit);
    assert!(!ui.exists(old));
    assert_eq!(ui.node(layer).children().len(), 1);
}

#[test]
fn a_screen_transition_closes_the_overlays_first() {
    let mut ui = TestHost::new("t26-close-first");
    let log = Log::default();
    let mut navigator = navigator(&mut ui, &log, Probe::idle("library", &log));
    let settings_log = log.clone();
    let menu = Probe::new("menu", &log, move |action| {
        matches!(action, Action::Accept)
            .then(|| Transition::Push(Probe::idle("settings", &settings_log)))
    });
    navigator.apply(&mut ui, Transition::Open(menu));
    navigator.apply(&mut ui, Transition::Open(Probe::idle("dialog", &log)));
    taken(&log);
    navigator.act(&Action::Accept, &mut ui);
    assert_eq!(
        taken(&log),
        ["dialog Accept", "library Accept", "global Accept"],
        "only the top overlay gets the action"
    );
    navigator.apply(&mut ui, Transition::Close);
    taken(&log);
    navigator.act(&Action::Accept, &mut ui);
    assert_eq!(
        taken(&log),
        [
            "menu Accept",
            "menu close",
            "library leave",
            "settings enter"
        ]
    );
    assert_eq!((navigator.screens(), navigator.overlays()), (2, 0));
}

#[test]
fn one_scrim_lies_below_the_top_overlay_at_its_level() {
    let mut ui = TestHost::new("t26-scrim");
    let log = Log::default();
    let mut navigator = navigator(&mut ui, &log, Probe::idle("library", &log));
    let scrim = navigator.scrim;
    let layer = navigator.overlay_layer;
    navigator.apply(&mut ui, Transition::Open(Probe::idle("panel", &log)));
    finish(&mut ui.kit);
    let panel = ui.node(layer).children()[1];
    assert_eq!(ui.node(layer).children(), [scrim, panel]);
    assert!((ui.node(scrim).opacity - 0.6).abs() < 0.01);
    assert_eq!(ui.node(scrim).width, 1920.0);

    navigator.apply(&mut ui, Transition::Open(Probe::idle("dialog", &log)));
    finish(&mut ui.kit);
    let dialog = *ui.node(layer).children().last().unwrap();
    assert_eq!(ui.node(layer).children(), [panel, scrim, dialog]);
    assert!((ui.node(scrim).opacity - 0.7).abs() < 0.01);

    navigator.apply(&mut ui, Transition::Close);
    assert_eq!(
        ui.node(layer).children(),
        [scrim, panel, dialog],
        "the closing dialog stays on top while it leaves"
    );
    finish(&mut ui.kit);
    assert_eq!(ui.node(layer).children(), [scrim, panel]);
    assert!((ui.node(scrim).opacity - 0.6).abs() < 0.01);
    navigator.apply(&mut ui, Transition::Close);
    finish(&mut ui.kit);
    assert_eq!(ui.node(scrim).opacity, 0.0);
    assert_eq!(ui.node(layer).children(), [scrim]);
}

#[test]
fn a_click_on_an_offer_does_its_action() {
    let mut ui = TestHost::new("toast-offer");
    let log = Log::default();
    let mut navigator = navigator(&mut ui, &log, Probe::idle("library", &log));
    let done = Rc::new(Cell::new(false));
    let act: ToastAction = Box::new({
        let done = done.clone();
        move || done.set(true)
    });
    let offer = Some(("Look for games on PHOTO", act));
    navigator.add_offer(
        &mut ui,
        (Icon::Usb, theme::TEXT),
        "PHOTO is connected.",
        offer,
    );
    let start = Instant::now();
    navigator.update(&mut ui, start);
    assert_eq!(
        navigator.wait(start),
        Some(Duration::from_secs(10)),
        "it stays longer"
    );
    finish(&mut ui.kit);
    let [x, y, ..] = navigator.toast_area().unwrap();
    let (x, y) = (x + 20.0, y + 20.0);
    navigator.act(&Action::Point(x, y), &mut ui);
    navigator.act(&Action::Click, &mut ui);
    assert!(done.get());
    assert_eq!(navigator.toasts().count(), 0);
}

#[test]
fn a_toast_takes_the_place_of_the_last_beside_the_hints_and_goes() {
    let mut ui = TestHost::new("t26-toasts");
    let log = Log::default();
    let mut navigator = navigator(&mut ui, &log, Probe::idle("library", &log));
    let start = Instant::now();
    assert_eq!(navigator.wait(start), None);
    for text in ["GAMES-1 connected", "GAMES-2 connected"] {
        navigator.add_toast(&mut ui, (Icon::Usb, theme::TEXT), text);
    }
    assert_eq!(
        navigator.toasts().collect::<Vec<_>>(),
        ["GAMES-2 connected"]
    );
    navigator.update(&mut ui, start);
    assert_eq!(navigator.wait(start), Some(Duration::from_secs(5)));
    finish(&mut ui.kit);
    let [x, y, width, height] = navigator.toast_area().unwrap();
    assert_eq!(x + width, 1920.0 - theme::SAFE_X, "at the right edge");
    let line = HintBar::Y + theme::META.line / 2.0;
    assert_eq!(y + height / 2.0, line, "on the line of the hints");
    assert!(
        x >= navigator.hint_bar.right(ui.scene()),
        "beside the hints"
    );

    // Long words are cut to the room beside the hints.
    navigator.add_toast(&mut ui, (Icon::Usb, theme::TEXT), &"Long ".repeat(80));
    let [x, ..] = navigator.toast_area().unwrap();
    assert!(x >= navigator.hint_bar.right(ui.scene()));

    navigator.update(&mut ui, start + Duration::from_secs(1));
    navigator.update(&mut ui, start + Duration::from_secs(6));
    assert_eq!(navigator.toasts().count(), 0);
    assert_eq!(navigator.wait(start), None);
    finish(&mut ui.kit);
    let layer = navigator.toast_layer;
    assert!(ui.node(layer).children().is_empty(), "their nodes are gone");
}

#[test]
fn the_dialog_focuses_the_safe_button_and_back_chooses_cancel() {
    let mut ui = TestHost::new("t26-dialog");
    let log = Log::default();
    let mut navigator = navigator(&mut ui, &log, Probe::idle("details", &log));
    taken(&log);
    let chosen = Log::default();
    let (retry, settings, close) = (chosen.clone(), chosen.clone(), chosen.clone());
    let dialog: Dialog<TestHost> =
        Dialog::new("Nebula Run did not start", "The emulator ended at once.")
            .details("amiberry: cannot open kick.rom")
            .button("Try again", move |_| {
                retry.borrow_mut().push("retry".into());
                Transition::Close
            })
            .safe()
            .button("Emulator settings", move |_| {
                settings.borrow_mut().push("settings".into());
                Transition::Stay
            })
            .button("Close", move |_| {
                close.borrow_mut().push("close".into());
                Transition::Close
            })
            .cancel();
    navigator.apply(&mut ui, Transition::Open(Box::new(dialog)));
    assert_eq!(navigator.overlays(), 1);
    navigator.update(&mut ui, Instant::now());
    let hints: Vec<Action> = navigator.hints().iter().map(|hint| hint.action).collect();
    assert_eq!(hints, [Action::Accept, Action::Back]);
    // In the middle of the canvas, with the focus on the safe button.
    let root = *ui.node(navigator.overlay_layer).children().last().unwrap();
    finish(&mut ui.kit);
    let node = ui.node(root);
    assert_eq!(node.x + node.width / 2.0, 960.0);
    assert!((node.y + node.height / 2.0 - 540.0).abs() < 1.0);
    assert_eq!(node.opacity, 1.0);

    navigator.act(&Action::Right, &mut ui);
    navigator.act(&Action::Accept, &mut ui);
    assert_eq!(taken(&chosen), ["settings"]);
    assert_eq!(navigator.overlays(), 1, "Stay keeps the dialog open");
    // Up and Down stay with the dialog.
    navigator.act(&Action::Down, &mut ui);
    assert!(taken(&log).is_empty());
    navigator.act(&Action::Back, &mut ui);
    assert_eq!(taken(&chosen), ["close"]);
    assert_eq!(navigator.overlays(), 0);
}

#[test]
fn dialog_buttons_and_details() {
    let mut ui = TestHost::new("t26-dialog-details");
    let mut dialog: Dialog<TestHost> = Dialog::new("GAMES-1 is busy", "Downloading 1 game.")
        .details("write in progress")
        .button("Wait", |_| Transition::Close)
        .button("Cancel download and eject", |_| Transition::Pop);
    dialog.enter(&mut ui);
    assert_eq!(dialog.focused(), 0, "without a safe button, the first");
    assert!(
        !dialog
            .hints()
            .iter()
            .any(|hint| hint.action == Action::Back)
    );
    assert!(
        matches!(dialog.act(&Action::Back, &mut ui), Transition::Stay),
        "no cancel: Back does nothing"
    );
    assert!(matches!(
        dialog.act(&Action::Fullscreen, &mut ui),
        Transition::Pass
    ));
    let height = ui.node(dialog.root()).height;
    for _ in 0..5 {
        dialog.act(&Action::Right, &mut ui);
    }
    assert_eq!(dialog.focused(), 2, "the last is Details");
    assert!(matches!(
        dialog.act(&Action::Accept, &mut ui),
        Transition::Stay
    ));
    assert!(dialog.shows_details());
    assert!(
        ui.node(dialog.root()).height > height,
        "the technical text makes room"
    );
    dialog.act(&Action::Left, &mut ui);
    assert!(matches!(
        dialog.act(&Action::Accept, &mut ui),
        Transition::Pop
    ));
}

#[test]
fn a_dialog_shows_a_code_at_the_right_above_the_buttons() {
    let mut ui = TestHost::new("t26-dialog-code");
    let mut dialog: Dialog<TestHost> = Dialog::new("This game needs a Kickstart ROM", "Buy it.")
        .width(1200.0)
        .code("https://www.amigaforever.com/", "Scan to open the shop")
        .button("Close", |_| Transition::Close);
    dialog.enter(&mut ui);
    let root = ui.node(dialog.root());
    let code = (root.children().iter())
        .map(|child| ui.node(*child))
        .find(|node| (node.width, node.height) == (240.0, 240.0))
        .expect("the code's picture");
    assert!(code.x > 600.0, "at the right");
    // After plate, title, text and details.
    let button = ui.node(root.children()[4]);
    assert_eq!(button.height, crate::widget::button::Button::HEIGHT);
    assert!(
        button.y > code.y + code.height,
        "the buttons below the code"
    );
}

#[test]
fn panel_moves_the_focus_opens_sub_lists_and_closes() {
    let mut ui = TestHost::new("t26-panel");
    let root = ui.scene().root();
    let mut panel = Panel::new(
        &mut ui,
        root,
        Side::Right,
        600.0,
        "View",
        Some(Action::View),
    );
    assert_eq!(ui.node(panel.root()).x, 1920.0, "closed outside the canvas");
    panel.open(&mut ui);
    finish(&mut ui.kit);
    assert_eq!(ui.node(panel.root()).x, 1320.0);

    panel.add_heading(&mut ui, "Show", "");
    let switch = panel.add_switch(&mut ui, ["Local", "Local + Online"], false);
    assert_eq!(
        panel.focus(),
        Some(switch),
        "the first item that takes the focus"
    );
    panel.add_heading(&mut ui, "Filter", "3 active");
    let sources = panel.add_row(&mut ui, "Sources");
    panel.row(sources).set_more(&mut ui, true);
    let genre = panel.add_row(&mut ui, "Genre");
    let off = panel.add_row(&mut ui, "Rating");
    panel.row(off).set_enabled(&mut ui.kit.scene, false);
    let reset = panel.add_row(&mut ui, "Reset all filters");

    assert_eq!(panel.act(&Action::Down, &mut ui), PanelEvent::Used);
    assert_eq!(panel.focus(), Some(sources), "headings are passed over");
    assert!(panel.row(sources).is_focused());
    panel.act(&Action::Down, &mut ui);
    panel.act(&Action::Down, &mut ui);
    assert_eq!(panel.focus(), Some(reset), "a disabled row is passed over");
    panel.act(&Action::Down, &mut ui);
    assert_eq!(panel.focus(), Some(reset), "the focus stops at the end");
    panel.act(&Action::PreviousSection, &mut ui);
    assert_eq!(panel.focus(), Some(switch));
    assert_eq!(
        panel.act(&Action::Accept, &mut ui),
        PanelEvent::Chosen(switch)
    );
    panel.act(&Action::Down, &mut ui);
    assert_eq!(
        panel.act(&Action::Accept, &mut ui),
        PanelEvent::Chosen(sources)
    );
    assert_eq!(panel.act(&Action::Search, &mut ui), PanelEvent::Used);
    assert_eq!(panel.act(&Action::Quit, &mut ui), PanelEvent::Pass);

    panel.push_list(&mut ui, "Sources");
    assert_eq!(panel.depth(), 2);
    let device = panel.add_row(&mut ui, "Amiga games");
    panel.row(device).set_tick(&mut ui, Some(true));
    assert!(panel.row(device).is_ticked());
    panel.add_note(
        &mut ui,
        "Unticked sources are hidden, except under Folders.",
    );
    assert_eq!(panel.focus(), Some(device));
    // Left goes back a level in a right panel, then closes it.
    assert_eq!(panel.act(&Action::Left, &mut ui), PanelEvent::Used);
    assert_eq!(panel.depth(), 1);
    assert_eq!(
        panel.focus(),
        Some(sources),
        "the level above keeps its focus"
    );
    assert_eq!(panel.act(&Action::Left, &mut ui), PanelEvent::Close);
    assert_eq!(
        panel.act(&Action::View, &mut ui),
        PanelEvent::Close,
        "the button that opened it"
    );
    let _ = genre;
    panel.close(&mut ui);
    finish(&mut ui.kit);
    assert_eq!(ui.node(panel.root()).x, 1920.0);
}

#[test]
fn panel_scrolls_to_the_focus_and_follows_the_pointer() {
    let mut ui = TestHost::new("t26-panel-scroll");
    let root = ui.scene().root();
    let mut panel = Panel::new(
        &mut ui,
        root,
        Side::Left,
        520.0,
        "Browse by",
        Some(Action::Home),
    );
    panel.open(&mut ui);
    finish(&mut ui.kit);
    let mut rows: Vec<usize> = (0..30)
        .map(|n| panel.add_row(&mut ui, &format!("Tree {n}")))
        .collect();
    panel.add_divider(&mut ui);
    rows.push(panel.add_row(&mut ui, "Apps and demos"));
    panel.act(&Action::NextSection, &mut ui);
    assert_eq!(panel.focus(), rows.last().copied());
    finish(&mut ui.kit);
    let last_row = panel.row(rows[30]).root();
    let last = ui.node(last_row).y;
    let content = ui.node(ui.node(last_row).parent().unwrap()).y;
    assert!(content < 0.0, "scrolled up");
    assert!(
        168.0 + last + content + Row::HEIGHT <= 986.0 + 0.5,
        "the focused row is inside"
    );
    // Right closes a left panel.
    assert_eq!(panel.act(&Action::Right, &mut ui), PanelEvent::Close);
    // The pointer focuses the row under it; a click chooses it.
    panel.act(&Action::First, &mut ui);
    finish(&mut ui.kit);
    panel.act(&Action::Point(200.0, 168.0 + Row::HEIGHT * 2.5), &mut ui);
    assert_eq!(panel.focus(), Some(rows[2]));
    assert_eq!(
        panel.act(&Action::Click, &mut ui),
        PanelEvent::Chosen(rows[2])
    );
    panel.act(&Action::Point(700.0, 300.0), &mut ui);
    assert_eq!(panel.act(&Action::Click, &mut ui), PanelEvent::Used);
    // Filled again from the top.
    panel.clear(&mut ui);
    assert_eq!(panel.focus(), None);
    assert_eq!(panel.add_row(&mut ui, "All games"), 0);
    assert_eq!(panel.focus(), Some(0));
}

#[test]
fn top_bar_moves_between_items_and_reports_the_chosen_one() {
    let mut ui = TestHost::new("t26-topbar");
    let root = ui.scene().root();
    let mut bar = TopBar::new(&mut ui, root);
    assert_eq!(bar.focused(), None);
    assert_eq!(bar.current_tab(), TopItem::Tab(TreeId::All));
    bar.set_focus(&mut ui, Some(TopItem::Tab(TreeId::RecentlyPlayed)));
    assert_eq!(bar.focus(Direction::Left, &mut ui), FocusMove::Edge);
    for _ in 0..5 {
        assert_eq!(bar.focus(Direction::Right, &mut ui), FocusMove::Moved);
    }
    assert_eq!(bar.focused(), Some(TopItem::BrowseBy));
    assert_eq!(bar.focus(Direction::Right, &mut ui), FocusMove::Moved);
    assert_eq!(
        bar.focused(),
        Some(TopItem::Switch),
        "no activity: no item for it"
    );
    bar.set_activity(&mut ui, "Scanning GAMES-2 · 62 %");
    assert_eq!(bar.focus(Direction::Left, &mut ui), FocusMove::Moved);
    assert_eq!(bar.focused(), Some(TopItem::Activity));
    assert_eq!(bar.act(&Action::Accept, &mut ui), Handled::Yes);
    bar.set_activity(&mut ui, "");
    assert_eq!(
        bar.focused(),
        Some(TopItem::Switch),
        "the focus leaves a hidden item"
    );
    for _ in 0..5 {
        bar.act(&Action::Right, &mut ui);
    }
    assert_eq!(bar.focused(), Some(TopItem::Menu));
    assert_eq!(
        bar.act(&Action::Right, &mut ui),
        Handled::No,
        "the edge is the owner's"
    );
    assert_eq!(bar.act(&Action::Down, &mut ui), Handled::No);

    // The items keep inside the safe margins, right to left without overlap.
    bar.set_filters(&mut ui, 3);
    let place = |item| bar.place(&ui.kit.scene, item);
    let (menu, menu_width) = place(TopItem::Menu);
    assert_eq!(menu + menu_width, 1920.0 - theme::SAFE_X);
    let (view, view_width) = place(TopItem::View);
    let (search, _) = place(TopItem::Search);
    assert!(view + view_width < search);
    let (switch, switch_width) = place(TopItem::Switch);
    assert!(switch + switch_width < view);

    bar.set_focus_near(&mut ui, view + 10.0);
    assert_eq!(bar.focused(), Some(TopItem::View));
    bar.act(&Action::Point(switch + 20.0, 80.0), &mut ui);
    assert_eq!(bar.focused(), Some(TopItem::Switch));
    assert_eq!(bar.act(&Action::Click, &mut ui), Handled::Yes);
    bar.set_online(&mut ui, true);
    assert!(bar.is_online());
    let (genres, _) = bar.place(&ui.kit.scene, TopItem::Tab(TreeId::Genres));
    bar.act(&Action::Point(genres + 10.0, 80.0), &mut ui);
    assert_eq!(bar.focused(), Some(TopItem::Tab(TreeId::Genres)));
}

/// The places of the tabs shown and of the activity, and the left edge of the switch.
fn tabs_of(ui: &TestHost, bar: &TopBar) -> (Vec<(TopItem, f32, f32)>, f32) {
    let scene = &ui.kit.scene;
    let tabs = (bar.tabs().into_iter().map(TopItem::Tab))
        .chain([TopItem::BrowseBy])
        .map(|item| {
            let (x, width) = bar.place(scene, item);
            (item, x, width)
        })
        .collect();
    (tabs, bar.place(scene, TopItem::Switch).0)
}

#[test]
fn tabs_keep_their_order_and_give_way_to_browse_by_in_narrow_windows() {
    let mut ui = TestHost::new("navigation-tabs");
    let root = ui.scene().root();
    let mut bar = TopBar::new(&mut ui, root);
    // 16:9, the canvas of 1280×720: all five tabs, then Browse by, touching from the safe margin.
    let (tabs, switch) = tabs_of(&ui, &bar);
    let items: Vec<TopItem> = tabs.iter().map(|(item, ..)| *item).collect();
    let order = TreeId::TABS.map(TopItem::Tab);
    assert_eq!(items[..5], order);
    assert_eq!(items[5], TopItem::BrowseBy);
    assert_eq!(tabs[0].1, theme::SAFE_X);
    for pair in tabs.windows(2) {
        assert_eq!(pair[0].1 + pair[0].2, pair[1].1, "{pair:?}");
    }
    let (_, x, width) = tabs[5];
    assert!(x + width + 24.0 + 64.0 + 8.0 <= switch, "room for the ring");
    // A job and filters move no tab; the activity is its ring alone, between tabs and switch.
    bar.set_activity(&mut ui, "Fetching game info · 37 of 412");
    bar.set_filters(&mut ui, 2);
    let (moved, switch) = tabs_of(&ui, &bar);
    assert_eq!(moved, tabs);
    let (activity, activity_width) = bar.place(&ui.kit.scene, TopItem::Activity);
    assert_eq!(activity_width, 64.0, "the ring alone");
    assert!(activity >= x + width + 24.0 && activity + activity_width <= switch);
    assert_eq!(bar.activity(), "Fetching game info · 37 of 412");
    // 21:9: the words fit.
    ui.kit.scene.node(root).width = theme::MAX_WIDTH;
    bar.lay_out(&mut ui);
    let (tabs, switch) = tabs_of(&ui, &bar);
    assert_eq!(tabs.len(), 6);
    let (activity, activity_width) = bar.place(&ui.kit.scene, TopItem::Activity);
    assert!(activity_width > 200.0, "the words with the ring");
    let (_, x, width) = tabs[5];
    assert!(activity >= x + width + 24.0 && activity + activity_width <= switch);
    // Narrower than 16:9 the last tabs give way, All first; the current tree's tab is then Browse by.
    let mut counts = Vec::new();
    for width in [1728.0, theme::MIN_WIDTH] {
        ui.kit.scene.node(root).width = width;
        bar.lay_out(&mut ui);
        let (tabs, switch) = tabs_of(&ui, &bar);
        let shown = bar.tabs();
        assert_eq!(shown, TreeId::TABS[..shown.len()], "the first tabs stay");
        assert_eq!(tabs.last().unwrap().0, TopItem::BrowseBy);
        let (_, x, width) = *tabs.last().unwrap();
        assert!(x + width + 24.0 + 64.0 + 8.0 <= switch);
        counts.push(shown.len());
    }
    assert!(
        counts[0] < 5 && counts[1] < counts[0] && counts[1] >= 1,
        "{counts:?}"
    );
    assert_eq!(bar.current_tab(), TopItem::BrowseBy, "All gave way");
    bar.set_tree(&mut ui, TreeId::RecentlyPlayed);
    assert_eq!(bar.current_tab(), TopItem::Tab(TreeId::RecentlyPlayed));
}

#[test]
fn a_click_on_a_hint_does_what_it_says() {
    let mut ui = TestHost::new("navigation-hint-click");
    let log = Log::default();
    let screen = Probe::new("library", &log, |action| {
        matches!(action, Action::Back).then_some(Transition::Stay)
    });
    let mut navigator = navigator(&mut ui, &log, screen);
    navigator.update(&mut ui, Instant::now());
    taken(&log);
    let y = HintBar::Y + 10.0;
    navigator.act(&Action::Point(theme::SAFE_X + 10.0, y), &mut ui);
    taken(&log);
    navigator.act(&Action::Click, &mut ui);
    assert_eq!(taken(&log), ["library Back"]);
    // Beside the hints a click is a click.
    navigator.act(&Action::Point(1500.0, y), &mut ui);
    taken(&log);
    navigator.act(&Action::Click, &mut ui);
    assert_eq!(taken(&log), ["library Click", "global Click"]);
}

#[test]
fn full_screens_with_a_parent_have_a_back_button() {
    use crate::screen::controllers::ControllersScreen;
    use crate::screen::help::HelpScreen;
    use crate::screen::reader::Reader;
    use crate::screen::search::SearchScreen;
    use crate::screen::settings::tests::Bench;
    use crate::screen::settings::{LogScreen, SettingsScreen};
    use crate::screen::viewer::ImageViewer;
    use crate::widget::back::BackButton;
    let mut bench = Bench::new("navigation-back-buttons");
    let ui = &mut bench.ui;
    let titled = BackButton::beside_title(96.0, theme::DISPLAY_L);
    let picture: std::sync::Arc<std::path::Path> = std::path::Path::new("/nowhere/a.png").into();
    let check = |ui: &mut Ui, name: &str, mut screen: Box<dyn Screen>, (x, y): (f32, f32)| {
        screen.enter(ui);
        // Settings' sections slide in.
        let mut scene = std::mem::take(ui.scene());
        let start = Instant::now();
        ui.animator().advance(start, &mut scene);
        ui.animator()
            .advance(start + Duration::from_secs(1), &mut scene);
        *ui.scene() = scene;
        screen.act(&Action::Point(x + 10.0, y + 10.0), ui);
        let clicked = screen.act(&Action::Click, ui);
        assert!(matches!(clicked, Transition::Pop), "{name}");
    };
    let screen = Box::new(SearchScreen::new(ui, ""));
    check(ui, "search", screen, BackButton::PLACE);
    let screen = Box::new(Reader::text("Manual", "Fire to jump."));
    check(ui, "reader", screen, BackButton::PLACE);
    let screen = Box::new(ImageViewer::new(vec![picture], 0));
    check(ui, "viewer", screen, BackButton::PLACE);
    let screen = Box::new(HelpScreen::new(ui));
    check(ui, "help", screen, titled);
    let screen = Box::new(LogScreen::new(ui));
    check(ui, "log", screen, titled);
    let screen = Box::new(ControllersScreen::new(ui));
    check(ui, "controllers", screen, titled);
    let screen = Box::new(SettingsScreen::new(ui));
    check(ui, "settings", screen, (theme::SAFE_X, 106.0));
}

#[test]
fn a_panel_has_a_back_button_above_its_first_row() {
    let mut ui = TestHost::new("navigation-panel-back");
    let root = ui.scene().root();
    let mut panel = Panel::new(&mut ui, root, Side::Right, 600.0, "View", None);
    panel.add_back(&mut ui);
    panel.open(&mut ui);
    finish(&mut ui.kit);
    let first = panel.add_row(&mut ui, "Browse by");
    panel.add_row(&mut ui, "Sort by");
    panel.push_list(&mut ui, "Browse by");
    panel.add_row(&mut ui, "Genres");
    // Up from the first row: the Back button; A on it goes back a level and keeps the focus.
    assert_eq!(panel.act(&Action::Up, &mut ui), PanelEvent::Used);
    assert!(panel.back_focused());
    assert_eq!(panel.act(&Action::Accept, &mut ui), PanelEvent::Used);
    assert_eq!(panel.depth(), 1);
    assert!(panel.back_focused());
    // Down gives the focus back to the row; at the top level A on the button closes.
    panel.act(&Action::Down, &mut ui);
    assert!(!panel.back_focused());
    assert_eq!(panel.focus(), Some(first));
    panel.act(&Action::Up, &mut ui);
    assert_eq!(panel.act(&Action::Accept, &mut ui), PanelEvent::Close);
    // A click on it closes too.
    finish(&mut ui.kit);
    let x = ui.node(panel.root()).x + 40.0 + 10.0;
    panel.act(&Action::Point(x, 120.0), &mut ui);
    assert!(panel.back_focused());
    assert_eq!(panel.act(&Action::Click, &mut ui), PanelEvent::Close);
}

#[test]
fn a_long_path_folds_its_middle_parts_next_to_the_tree() {
    use crate::widget::location::{LocationLine, Spot};
    let mut ui = TestHost::new("navigation-path");
    let root = ui.scene().root();
    let mut line = LocationLine::new(ui.scene(), root);
    line.set_count(&mut ui, "214 games");
    line.set_path(&mut ui, &["Genres".to_string()]);
    assert_eq!(line.path(), "Genres");
    assert_eq!(
        line.spot_above(&ui.kit.scene, 96.0, 312.0),
        None,
        "nothing to focus"
    );
    let long = "A folder with a rather long name";
    let names: Vec<String> = ["Folders", "GAMES-1", long, long, long, "Shooters"]
        .map(String::from)
        .to_vec();
    line.set_path(&mut ui, &names);
    let path = line.path();
    assert!(path.starts_with("Folders › … › "), "{path}");
    assert!(path.ends_with("Shooters"), "{path}");
    // The Back button first, then the tree; "…" opens the last level it hides.
    assert_eq!(
        line.spot_above(&ui.kit.scene, 96.0, 312.0),
        Some(Spot::Back)
    );
    line.set_focus(&mut ui, Some(Spot::Back));
    line.focus(Direction::Right, &mut ui);
    assert_eq!(line.focused(), Some(Spot::Level(0)));
    line.focus(Direction::Right, &mut ui);
    assert!(matches!(line.focused(), Some(Spot::Level(level)) if level > 1));
}
