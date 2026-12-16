//! Colours, type styles and sizes of `ux.md` 1. Sizes are in scene units (1080 high).

use std::time::Duration;

use arl_media::Colour;
use arl_media::text::{Face, TextStyle};

// Colours (1.1).

/// Screen base.
pub const BG: Colour = Colour::rgb(0x11, 0x12, 0x18);
/// Panels, dialogs, cards, category tiles.
pub const SURFACE: Colour = Colour::rgb(0x1C, 0x1E, 0x28);
/// Buttons, chips, switch track, input fields (not focused); the flat plate of a tile without its cover.
pub const SURFACE_HI: Colour = Colour::rgb(0x2A, 0x2D, 0x3A);
/// Dividers, outlines, progress tracks.
pub const LINE: Colour = Colour::rgb(0x3A, 0x3E, 0x4E);
/// Main text; focus ring and focus fill.
pub const TEXT: Colour = Colour::rgb(0xEB, 0xEB, 0xEB);
/// Secondary text, hints.
pub const TEXT_DIM: Colour = Colour::rgb(0xA9, 0xAD, 0xBA);
/// Disabled, placeholders, section labels.
pub const TEXT_FAINT: Colour = Colour::rgb(0x70, 0x75, 0x8A);
/// Chosen state, progress, stars, active filter values.
pub const ACCENT: Colour = Colour::rgb(0xEB, 0x8A, 0x1E);
/// Cloud icon and the word "Online" in text lines.
pub const ONLINE: Colour = Colour::rgb(0x6C, 0xB4, 0xEB);
/// Success.
pub const OK: Colour = Colour::rgb(0x5F, 0xBF, 0x7F);
/// Errors, failed badge.
pub const ERROR: Colour = Colour::rgb(0xE5, 0x60, 0x4F);
/// Dims what is behind a panel.
pub const SCRIM_PANEL: Colour = Colour::rgba(0, 0, 0, 153);
/// Dims what is behind a dialog.
pub const SCRIM_DIALOG: Colour = Colour::rgba(0, 0, 0, 179);

// Type (1.2): size and line distance in units. Nothing is smaller than 24.

/// Game title on Details: at most 2 lines, then `DISPLAY_XL_SHRUNK`, then an ellipsis.
pub const DISPLAY_XL: TextStyle = TextStyle::new(Face::Title, 76.0, 80.0);
pub const DISPLAY_XL_SHRUNK: f32 = 56.0;
/// Marquee title, launch screen, empty-state headline, first start.
pub const DISPLAY_L: TextStyle = TextStyle::new(Face::Title, 52.0, 56.0);
/// Title on generated covers.
pub const DISPLAY_M: TextStyle = TextStyle::new(Face::Title, 36.0, 42.0);
/// Section, panel and dialog titles.
pub const HEADING: TextStyle = TextStyle::new(Face::SemiBold, 32.0, 40.0);
/// Descriptions, rows.
pub const BODY: TextStyle = TextStyle::new(Face::Regular, 28.0, 40.0);
/// Button labels: body in SemiBold.
pub const BUTTON: TextStyle = TextStyle::new(Face::SemiBold, 28.0, 40.0);
/// Top bar, group headings.
pub const LABEL: TextStyle = TextStyle::new(Face::SemiBold, 26.0, 32.0);
/// Fact lines, hints, counts.
pub const META: TextStyle = TextStyle::new(Face::Regular, 24.0, 32.0);

// Layout and scaling (1.3).

/// The height of the design canvas; the root's scale is window height / this.
pub const HEIGHT: f32 = 1080.0;
/// The width of the canvas lies between 4:3 and 21:9; outside, the scene is letterboxed.
pub const MIN_WIDTH: f32 = 1440.0;
pub const MAX_WIDTH: f32 = 2520.0;
/// Safe margins: text and focusable items stay inside.
pub const SAFE_X: f32 = 96.0;
pub const SAFE_Y: f32 = 54.0;
/// The setting "Screen fit" shrinks the UI by at most this many percent.
pub const MAX_FIT: u8 = 5;
/// Spacing steps.
pub const SPACE: [f32; 6] = [8.0, 16.0, 24.0, 36.0, 48.0, 96.0];
/// Corner radii (`icons/README.md` 6): covers, thumbnails, key caps and tick boxes; buttons, rows, cards and
/// toasts; dialogs. Chips, the switch, top-bar items and badges are pills (`ShapeNode::PILL`).
pub const RADIUS_COVER: f32 = 6.0;
pub const RADIUS_BUTTON: f32 = 12.0;
pub const RADIUS_DIALOG: f32 = 24.0;

// Cover tile and grid (1.4).

pub const TILE_WIDTH: f32 = 216.0;
pub const TILE_HEIGHT: f32 = 270.0;
pub const GAP_X: f32 = 36.0;
pub const GAP_Y: f32 = 44.0;
/// Rows apart; `ROW_PITCH_TITLED` with the option "Titles under covers".
pub const ROW_PITCH: f32 = 314.0;
pub const ROW_PITCH_TITLED: f32 = 350.0;
/// Columns: (width − 2 × `SAFE_X` + `GAP_X`) / (`TILE_WIDTH` + `GAP_X`), at most this.
pub const MAX_COLUMNS: usize = 9;
/// The top of the first row in the Library, below the location line; Search has its own.
pub const FIRST_ROW_Y: f32 = 294.0;
/// How much of the third row peeks under the bottom fade in the Library.
pub const PEEK: f32 = 0.6;
/// The online badge: a disc in `BG` at 88 %, `BADGE_INSET` inside the top-right corner.
pub const BADGE_SIZE: f32 = 40.0;
pub const BADGE_FILL: Colour = Colour::rgba(0x11, 0x12, 0x18, 224);
pub const BADGE_INSET: f32 = 8.0;

// Focus (1.5).

/// A focused tile, drawn above its neighbours.
pub const FOCUS_SCALE: f32 = 1.10;
/// The focus ring: `TEXT`, this thick, `RING_GAP` away from a cover, `SWITCH_RING_GAP` from a switch.
pub const RING_WIDTH: f32 = 4.0;
pub const RING_GAP: f32 = 4.0;
pub const SWITCH_RING_GAP: f32 = 8.0;
/// The glow behind a focused tile: this wide, in the cover's ambient colour at `GLOW_OPACITY`.
pub const GLOW_WIDTH: f32 = 48.0;
pub const GLOW_OPACITY: f32 = 0.5;
/// A focused button.
pub const BUTTON_FOCUS_SCALE: f32 = 1.03;
/// While the confirm button is down: times the focused scale.
pub const PRESSED_SCALE: f32 = 0.97;
/// After this long without input in the Library, unfocused tiles dim to `IDLE_OPACITY`.
pub const IDLE_AFTER: Duration = Duration::from_secs(20);
pub const IDLE_OPACITY: f32 = 0.55;

// Background (1.6) and icons (1.7).

/// The backdrop changes this long after the focus rests.
pub const BACKDROP_DELAY: Duration = Duration::from_millis(300);
/// Icons are drawn in a box of this size (`icons/README.md` 1: the 24 grid at 720p).
pub const ICON_SIZE: f32 = 36.0;
/// Icons in text lines, chips and badges; the state icon of a first-start card; icons of empty states.
pub const ICON_SMALL: f32 = 28.0;
pub const ICON_CARD: f32 = 48.0;
pub const ICON_EMPTY: f32 = 96.0;
/// The pointer hides after this long without moving (`ux.md` 5).
pub const POINTER_HIDE: Duration = Duration::from_secs(3);
