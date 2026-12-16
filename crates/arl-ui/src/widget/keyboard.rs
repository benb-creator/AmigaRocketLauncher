//! The on-screen keyboard of the search (`ux.md` 2.4): six columns of keys 64 units wide and 72 apart,
//! A–Z and 0–9, then Space, Delete and Clear, two columns wide each.

use arl_media::text::{Face, TextStyle};

use crate::screen::Host;
use crate::text::Stage;
use crate::texts::Word;
use crate::texture::Icon;
use crate::widget::button::{Button, Look, set_position};
use crate::widget::{Direction, FocusMove, Handled, Widget};
use crate::{Action, NodeId, NodeKind, Ui, theme};

/// What a key of the on-screen keyboard does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
    Char(char),
    Space,
    /// Deletes the last letter.
    Delete,
    /// Deletes all letters.
    Clear,
}

/// The keys in rows. Its owner places `root()`, moves the focus into it and does what a key stands
/// for when `act` reports Accept: it reads `focused()`.
pub struct Keyboard {
    root: NodeId,
    keys: Vec<Key>,
    /// The focused key; it shows its focus look only while the keyboard has the screen's focus.
    focus: usize,
    active: bool,
    /// The column the focus came from: Up and Down through a wide key keep it.
    column: usize,
}

/// A key and its place: row, first column and the number of columns it covers.
struct Key {
    button: Button,
    stroke: Stroke,
    row: usize,
    column: usize,
    span: usize,
}

impl Keyboard {
    pub const COLUMNS: usize = 6;
    /// The size of a key and the distance between keys.
    const KEY: f32 = 64.0;
    const PITCH: f32 = 72.0;

    /// The keyboard in `parent` with the focus on A; it shows the focus once it is active.
    pub fn new(host: &mut impl Host, parent: NodeId) -> Keyboard {
        const LETTER: Look = Look {
            style: theme::BUTTON,
            ink: theme::TEXT,
            plate: theme::SURFACE,
            padding: 0.0,
            icon_padding: (0.0, 0.0),
            min_width: Keyboard::KEY,
            focus_scale: 1.0,
            radius: theme::RADIUS_BUTTON,
        };
        const WIDE: Look = Look {
            style: TextStyle::new(Face::SemiBold, 24.0, 32.0),
            min_width: 2.0 * Keyboard::KEY + Keyboard::PITCH - Keyboard::KEY,
            ..LETTER
        };
        let texts = host.texts();
        let wide = [
            (Stroke::Space, texts.get(Word::Space)),
            (Stroke::Delete, texts.get(Word::Delete)),
            (Stroke::Clear, texts.get(Word::Clear)),
        ];
        let root = host.scene().add(parent, NodeKind::Group);
        let mut keys = Vec::new();
        for (at, letter) in ('A'..='Z').chain('0'..='9').enumerate() {
            let button = Button::new(host, root, &letter.to_string(), LETTER);
            let (row, column) = (at / Self::COLUMNS, at % Self::COLUMNS);
            keys.push(Key {
                button,
                stroke: Stroke::Char(letter),
                row,
                column,
                span: 1,
            });
        }
        let row = keys.len() / Self::COLUMNS;
        for (at, (stroke, word)) in wide.into_iter().enumerate() {
            let mut button = Button::new(host, root, word, WIDE);
            let icon = match stroke {
                Stroke::Space => Icon::Space,
                Stroke::Delete => Icon::Backspace,
                Stroke::Clear | Stroke::Char(_) => Icon::Close,
            };
            button.set_icon(host.scene(), Some(icon));
            keys.push(Key {
                button,
                stroke,
                row,
                column: 2 * at,
                span: 2,
            });
        }
        let scene = host.scene();
        for key in &keys {
            let (x, y) = (key.column as f32, key.row as f32);
            set_position(scene, key.button.root(), x * Self::PITCH, y * Self::PITCH);
        }
        let node = scene.node(root);
        node.width = Self::COLUMNS as f32 * Self::PITCH - (Self::PITCH - Self::KEY);
        node.height = (row + 1) as f32 * Self::PITCH - (Self::PITCH - Self::KEY);
        Keyboard {
            root,
            keys,
            focus: 0,
            active: false,
            column: 0,
        }
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    /// What the focused key does.
    pub fn focused(&self) -> Stroke {
        self.keys[self.focus].stroke
    }

    /// Whether the keyboard has the screen's focus; without it the focused key looks like the others
    /// and the keyboard remembers it.
    pub fn set_active(&mut self, stage: &mut impl Stage, active: bool) {
        if active != self.active {
            self.active = active;
            self.keys[self.focus].button.set_focus(stage, active);
        }
    }

    /// Moves the focus one key; at the edges nothing moves and the owner decides.
    pub fn focus(&mut self, direction: Direction, stage: &mut impl Stage) -> FocusMove {
        let key = &self.keys[self.focus];
        let (row, column) = match direction {
            Direction::Left if key.column > 0 => (key.row, key.column - 1),
            Direction::Right if key.column + key.span < Self::COLUMNS => {
                (key.row, key.column + key.span)
            }
            Direction::Up if key.row > 0 => (key.row - 1, self.column),
            Direction::Down => (key.row + 1, self.column),
            _ => return FocusMove::Edge,
        };
        let Some(at) = self.keys.iter().position(|key| {
            key.row == row && (key.column..key.column + key.span).contains(&column)
        }) else {
            return FocusMove::Edge;
        };
        if matches!(direction, Direction::Left | Direction::Right) {
            self.column = self.keys[at].column;
        }
        self.set_focus(stage, at);
        FocusMove::Moved
    }

    /// Directions move the focus, Accept presses the focused key (the owner then reads `focused()`),
    /// the pointer focuses the key under it. Other actions are the owner's.
    pub fn act(&mut self, action: &Action, stage: &mut impl Stage) -> Handled {
        let direction = match *action {
            Action::Up => Direction::Up,
            Action::Down => Direction::Down,
            Action::Left => Direction::Left,
            Action::Right => Direction::Right,
            Action::Accept => {
                self.keys[self.focus].button.press(stage);
                return Handled::Yes;
            }
            Action::Point(x, y) => return self.point(stage, x, y),
            _ => return Handled::No,
        };
        match self.focus(direction, stage) {
            FocusMove::Moved => Handled::Yes,
            FocusMove::Edge => Handled::No,
        }
    }

    /// Shows the labels once their textures are ready. True if the scene changed.
    pub fn update(&mut self, stage: &mut impl Stage) -> bool {
        let mut changed = false;
        for key in &mut self.keys {
            changed |= key.button.update(stage);
        }
        changed
    }

    /// Focuses the key under a point in the units of the keyboard's parent.
    fn point(&mut self, stage: &mut impl Stage, x: f32, y: f32) -> Handled {
        let scene = stage.scene();
        let Some((left, top)) = scene.get(self.root).map(|root| (root.x, root.y)) else {
            return Handled::No;
        };
        let place = (x - left, y - top);
        let Some(at) = (self.keys.iter()).position(|key| key.button.contains(scene, place)) else {
            return Handled::No;
        };
        self.column = self.keys[at].column;
        self.set_focus(stage, at);
        Handled::Yes
    }

    fn set_focus(&mut self, stage: &mut impl Stage, at: usize) {
        if self.active {
            self.keys[self.focus].button.set_focus(stage, false);
            self.keys[at].button.set_focus(stage, true);
        }
        self.focus = at;
    }
}

impl Widget for Keyboard {
    fn root(&self) -> NodeId {
        self.root
    }

    fn update(&mut self, ui: &mut Ui) {
        Keyboard::update(self, ui);
    }

    fn act(&mut self, action: &Action, ui: &mut Ui) -> Handled {
        Keyboard::act(self, action, ui)
    }

    fn focus(&mut self, direction: Direction, ui: &mut Ui) -> FocusMove {
        Keyboard::focus(self, direction, ui)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::tests::{TestHost, finish};

    fn keyboard(name: &str) -> (TestHost, Keyboard) {
        let mut host = TestHost::new(name);
        let root = host.kit.scene.root();
        let mut keyboard = Keyboard::new(&mut host, root);
        keyboard.set_active(&mut host, true);
        (host, keyboard)
    }

    fn go(keyboard: &mut Keyboard, host: &mut TestHost, directions: &[Direction]) -> FocusMove {
        let mut moved = FocusMove::Moved;
        for &direction in directions {
            moved = keyboard.focus(direction, host);
        }
        moved
    }

    #[test]
    fn keys_are_letters_and_digits_then_space_delete_and_clear() {
        let (host, keyboard) = keyboard("t51-keys");
        let strokes: Vec<Stroke> = keyboard.keys.iter().map(|key| key.stroke).collect();
        assert_eq!(strokes.len(), 26 + 10 + 3);
        assert_eq!(strokes[0], Stroke::Char('A'));
        assert_eq!(strokes[26], Stroke::Char('0'));
        assert_eq!(
            strokes[36..],
            [Stroke::Space, Stroke::Delete, Stroke::Clear]
        );
        // Six columns 72 apart; the wide keys cover two columns and the gap between them.
        let node = |at: usize| host.kit.scene.get(keyboard.keys[at].button.root()).unwrap();
        assert_eq!((node(7).x, node(7).y), (72.0, 72.0));
        assert_eq!((node(37).x, node(37).y), (144.0, 432.0));
        assert_eq!(keyboard.keys[0].button.width(), 64.0);
        assert_eq!(keyboard.keys[37].button.width(), 136.0);
        assert!(keyboard.keys[37].button.text().contains("Delete"));
    }

    #[test]
    fn the_focus_moves_over_the_keys_and_reports_the_edges() {
        use Direction::{Down, Left, Right, Up};
        let (mut host, mut keyboard) = keyboard("t51-keys-focus");
        assert_eq!(keyboard.focused(), Stroke::Char('A'));
        assert_eq!(go(&mut keyboard, &mut host, &[Left]), FocusMove::Edge);
        assert_eq!(go(&mut keyboard, &mut host, &[Up]), FocusMove::Edge);
        go(&mut keyboard, &mut host, &[Right; 5]);
        assert_eq!(keyboard.focused(), Stroke::Char('F'));
        assert_eq!(go(&mut keyboard, &mut host, &[Right]), FocusMove::Edge);
        // Down through the digits to the wide keys and up again to the same column.
        go(
            &mut keyboard,
            &mut host,
            &[Left, Left, Down, Down, Down, Down, Down],
        );
        assert_eq!(keyboard.focused(), Stroke::Char('7'));
        go(&mut keyboard, &mut host, &[Down]);
        assert_eq!(keyboard.focused(), Stroke::Delete);
        assert_eq!(go(&mut keyboard, &mut host, &[Down]), FocusMove::Edge);
        go(&mut keyboard, &mut host, &[Up]);
        assert_eq!(keyboard.focused(), Stroke::Char('7'));
        go(&mut keyboard, &mut host, &[Down, Right]);
        assert_eq!(keyboard.focused(), Stroke::Clear);
        assert_eq!(go(&mut keyboard, &mut host, &[Right]), FocusMove::Edge);
        go(&mut keyboard, &mut host, &[Up]);
        assert_eq!(keyboard.focused(), Stroke::Char('8'));
        // Only the focused key shows the focus, and none while the keyboard is not active.
        finish(&mut host.kit);
        let focused = |keyboard: &Keyboard| {
            (keyboard.keys.iter())
                .filter(|key| key.button.is_focused())
                .count()
        };
        assert_eq!(focused(&keyboard), 1);
        keyboard.set_active(&mut host, false);
        assert_eq!(focused(&keyboard), 0);
        go(&mut keyboard, &mut host, &[Left]);
        assert_eq!(focused(&keyboard), 0);
        keyboard.set_active(&mut host, true);
        assert!(keyboard.keys[keyboard.focus].button.is_focused());
        assert_eq!(keyboard.focused(), Stroke::Char('7'));
    }

    #[test]
    fn the_pointer_focuses_a_key_and_accept_presses_it() {
        let (mut host, mut keyboard) = keyboard("t51-keys-pointer");
        set_position(&mut host.kit.scene, keyboard.root(), 96.0, 220.0);
        // Between keys nothing changes.
        let gap = Action::Point(96.0 + 66.0, 230.0);
        assert_eq!(keyboard.act(&gap, &mut host), Handled::No);
        let clear = Action::Point(96.0 + 4.0 * 72.0 + 100.0, 220.0 + 6.0 * 72.0 + 10.0);
        assert_eq!(keyboard.act(&clear, &mut host), Handled::Yes);
        assert_eq!(keyboard.focused(), Stroke::Clear);
        assert_eq!(keyboard.act(&Action::Accept, &mut host), Handled::Yes);
        assert_eq!(keyboard.act(&Action::Back, &mut host), Handled::No);
        // The column of the pointed key counts for Up.
        keyboard.act(&Action::Up, &mut host);
        assert_eq!(keyboard.focused(), Stroke::Char('8'));
    }
}
