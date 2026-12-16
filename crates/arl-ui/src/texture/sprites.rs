//! Shapes and icons as textures: rounded rectangles, pills, rings, discs and glows of `arl_media::Shape`,
//! and the icons and hint-bar glyphs of `docs/design/icons` from atlases rendered at build time
//! (`tools/icons.py`). All are white with alpha and tinted when drawn; the scene asks for them while it
//! draws, at the root's scale, so they need no handles and come back by themselves after a release.

use std::collections::HashMap;

use arl_media::{Area, Bitmap, Filter, Image, NinePatch, Shape};

use crate::{Display, NinePatchNode, PixelRect, Sampling, TextureId};

macro_rules! icons {
    ($($icon:ident $name:literal,)*) => {
        /// A UI icon or hint-bar glyph of `docs/design/icons` (`README.md` 2 and 3), in the order of the
        /// atlases (`assets/ui/icons/index.json`).
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Icon {
            $($icon,)*
        }

        impl Icon {
            pub const ALL: &[Icon] = &[$(Icon::$icon,)*];

            /// The file name without `.svg`.
            pub fn name(self) -> &'static str {
                match self {
                    $(Icon::$icon => $name,)*
                }
            }
        }
    };
}

icons! {
    Activity "activity", All "all", ArrowDown "arrow-down", ArrowLeft "arrow-left",
    ArrowRight "arrow-right", ArrowUp "arrow-up", Backspace "backspace", Book "book", Browse "browse",
    Building "building", Calendar "calendar", Cd "cd", CheckCircle "check-circle", Check "check",
    ChevronDown "chevron-down", ChevronLeft "chevron-left", ChevronRight "chevron-right",
    ChevronUp "chevron-up", Chip "chip", Clock "clock", Close "close", CloudOff "cloud-off",
    Cloud "cloud", Computer "computer", Device "device", Disk "disk", Document "document",
    Download "download", Eject "eject", Error "error", Exclamation "exclamation", Exit "exit",
    External "external", Folder "folder", Gamepad "gamepad", Globe "globe", HardDrive "hard-drive",
    Help "help", Image "image", Info "info", Joystick "joystick", Keyboard "keyboard", Layers "layers",
    Minus "minus", More "more", Mouse "mouse", New "new", Pause "pause", PlayOff "play-off",
    Play "play", Player "player",
    Players "players", Plus "plus", Power "power", Qr "qr", Refresh "refresh", Scan "scan",
    Search "search", Settings "settings", Sort "sort", Sound "sound", Space "space", StarFill "star-fill",
    Star "star", Swap "swap", Tag "tag", Trash "trash", Usb "usb", Video "video", View "view",
    Warning "warning", Window "window",
    KeyCap "key-cap", KeyDown "key-down", KeyLeft "key-left", KeyRight "key-right", KeyUp "key-up",
    MouseLeft "mouse-left", MouseRight "mouse-right", PadA "pad-a", PadB "pad-b",
    PadDpadDown "pad-dpad-down", PadDpadH "pad-dpad-h", PadDpadLeft "pad-dpad-left",
    PadDpadRight "pad-dpad-right", PadDpadUp "pad-dpad-up", PadDpadV "pad-dpad-v", PadDpad "pad-dpad",
    PadHome "pad-home", PadL "pad-l", PadLb "pad-lb", PadLt "pad-lt", PadMenu "pad-menu", PadR "pad-r",
    PadRb "pad-rb", PadRt "pad-rt", PadView "pad-view", PadX "pad-x", PadY "pad-y",
}

/// The atlases by pixel size, as `tools/icons.py` made them.
const ATLASES: [(u32, &[u8]); 13] = {
    macro_rules! atlas {
        ($($size:literal)*) => {
            [$(($size, include_bytes!(concat!("../../../../assets/ui/icons/icons-", $size, ".png")))),*]
        };
    }
    atlas!(13 19 20 24 28 32 36 37 48 56 64 72 96)
};
/// Cells a row, and transparent pixels around each icon in its cell.
const COLUMNS: u32 = 10;
const PADDING: u32 = 1;

/// The textures of shapes and icons for one display and root scale, made when first drawn.
#[derive(Default)]
pub struct Sprites {
    /// Pixels per unit of the textures; another scale drops them.
    scale: f32,
    shapes: HashMap<ShapeKey, NinePatchNode>,
    /// None: the atlas could not be made.
    atlases: HashMap<u32, Option<TextureId>>,
    /// A strip from transparent to white, top to bottom.
    fade: Option<TextureId>,
}

/// A shape with its sizes in pixels, as bits since `f32` has no `Eq`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct ShapeKey {
    kind: u8,
    width: u32,
    radius: u32,
}

impl Sprites {
    pub fn new() -> Sprites {
        Sprites::default()
    }

    /// Drops the textures made for another scale.
    pub(crate) fn set_scale(&mut self, display: &mut dyn Display, scale: f32) {
        if scale != self.scale {
            let shapes = self.shapes.drain().map(|(_, patch)| patch.texture);
            let atlases = self.atlases.drain().filter_map(|(_, texture)| texture);
            for texture in shapes.chain(atlases).chain(self.fade.take()) {
                display.drop_texture(texture);
            }
            self.scale = scale;
        }
    }

    /// The display was released and took all textures with it.
    pub fn forget_textures(&mut self) {
        self.shapes.clear();
        self.atlases.clear();
        self.fade = None;
    }

    /// The texture of a fade from transparent at the top to white at the bottom, and its pixels.
    pub(crate) fn fade(&mut self, display: &mut dyn Display) -> Option<(TextureId, PixelRect)> {
        const HEIGHT: u32 = 256;
        if self.fade.is_none() {
            let strip = Bitmap::gradient(HEIGHT, &[(0.0, 0.0), (1.0, 1.0)]);
            self.fade = display
                .create_texture(&strip, Sampling::Linear)
                .inspect_err(|error| log::warn!("fade texture: {error}"))
                .ok();
        }
        let source = PixelRect {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: HEIGHT as f32,
        };
        self.fade.map(|texture| (texture, source))
    }

    /// The nine-part texture of `shape` with corners of `radius`, sizes in pixels; none if the display
    /// cannot make it.
    pub(crate) fn shape(
        &mut self,
        display: &mut dyn Display,
        shape: Shape,
        radius: f32,
    ) -> Option<NinePatchNode> {
        let (kind, width) = match shape {
            Shape::Fill => (0, 0.0),
            Shape::Ring(width) => (1, width),
            Shape::Glow(width) => (2, width),
        };
        let key = ShapeKey {
            kind,
            width: width.to_bits(),
            radius: radius.to_bits(),
        };
        if let Some(patch) = self.shapes.get(&key) {
            return Some(*patch);
        }
        let NinePatch { bitmap, insets } = shape.nine_patch(radius);
        let texture = display
            .create_texture(&bitmap, Sampling::Linear)
            .inspect_err(|error| log::warn!("shape texture: {error}"))
            .ok()?;
        let patch = NinePatchNode {
            texture,
            source: PixelRect {
                x: 0.0,
                y: 0.0,
                width: bitmap.width as f32,
                height: bitmap.height as f32,
            },
            insets: insets.map(|inset| inset as f32),
            tint: arl_media::Colour::WHITE,
        };
        self.shapes.insert(key, patch);
        Some(patch)
    }

    /// The atlas and the place in it of `icon` for drawing it `pixels` high: the atlas of that size, else
    /// the next larger one, else the largest. None if the atlas cannot be made.
    pub(crate) fn icon(
        &mut self,
        display: &mut dyn Display,
        icon: Icon,
        pixels: f32,
    ) -> Option<(TextureId, PixelRect)> {
        let wanted = pixels.round() as u32;
        let (size, file) = ATLASES
            .iter()
            .find(|(size, _)| *size >= wanted)
            .unwrap_or(&ATLASES[ATLASES.len() - 1]);
        let atlas = self.atlases.entry(*size).or_insert_with(|| {
            Sprites::decode(file)
                .and_then(|bitmap| {
                    display
                        .create_texture(&bitmap, Sampling::Linear)
                        .map_err(|error| error.to_string())
                })
                .inspect_err(|error| log::error!("icons of {size} pixels: {error}"))
                .ok()
        });
        let texture = (*atlas)?;
        let cell = size + 2 * PADDING;
        let n = icon as u32;
        let source = PixelRect {
            x: (n % COLUMNS * cell + PADDING) as f32,
            y: (n / COLUMNS * cell + PADDING) as f32,
            width: *size as f32,
            height: *size as f32,
        };
        Some((texture, source))
    }

    fn decode(file: &[u8]) -> Result<Bitmap, String> {
        let image = Image::read(file).map_err(|error| error.to_string())?;
        let (width, height) = (image.width(), image.height());
        image
            .decode(Area::whole(width, height), width, height, Filter::Smooth)
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HeadlessDisplay;

    #[test]
    fn the_icons_are_those_of_the_atlases() {
        let index: serde_json::Value =
            serde_json::from_str(include_str!("../../../../assets/ui/icons/index.json")).unwrap();
        let names: Vec<&str> = index["icons"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|name| name.as_str())
            .collect();
        let ours: Vec<&str> = Icon::ALL.iter().map(|icon| icon.name()).collect();
        assert_eq!(ours, names);
        let sizes: Vec<u64> = ATLASES.iter().map(|(size, _)| u64::from(*size)).collect();
        assert_eq!(index["sizes"], serde_json::json!(sizes));
        assert_eq!(index["columns"], COLUMNS);
        assert_eq!(index["padding"], PADDING);
        for (size, file) in ATLASES {
            let bitmap = Sprites::decode(file).unwrap();
            let rows = (Icon::ALL.len() as u32).div_ceil(COLUMNS);
            assert_eq!(
                (bitmap.width, bitmap.height),
                (COLUMNS * (size + 2), rows * (size + 2))
            );
        }
    }

    #[test]
    fn icons_come_from_the_atlas_of_their_size_or_the_next_larger() {
        let mut display = HeadlessDisplay::new(1920, 1080);
        let probe = display.probe();
        let mut sprites = Sprites::new();
        sprites.set_scale(&mut display, 1.0);
        let (atlas, source) = sprites.icon(&mut display, Icon::Search, 36.0).unwrap();
        let n = Icon::Search as u32;
        assert_eq!(
            (source.x, source.y, source.width),
            ((n % 10 * 38 + 1) as f32, (n / 10 * 38 + 1) as f32, 36.0)
        );
        let (again, _) = sprites.icon(&mut display, Icon::PadA, 36.2).unwrap();
        assert_eq!(again, atlas, "one texture per size");
        let (_, larger) = sprites.icon(&mut display, Icon::Cloud, 40.0).unwrap();
        assert_eq!(larger.width, 48.0);
        let (_, largest) = sprites.icon(&mut display, Icon::Cloud, 500.0).unwrap();
        assert_eq!(largest.width, 96.0);
        assert_eq!(probe.textures(), 3);
        // A shape is made once per size; another scale drops everything.
        let ring = sprites.shape(&mut display, Shape::Ring(4.0), 14.0).unwrap();
        assert_eq!(
            sprites.shape(&mut display, Shape::Ring(4.0), 14.0),
            Some(ring)
        );
        assert_eq!(ring.insets, [14.0; 4]);
        assert_eq!(probe.textures(), 4);
        sprites.set_scale(&mut display, 2.0 / 3.0);
        assert_eq!(probe.textures(), 0);
    }
}
