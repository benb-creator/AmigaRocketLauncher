//! A tile of a grid: a cover (an image file or a generated one) or the face of a category on a flat
//! plate, a slot for the badge, and the focus look of `ux.md` 1.5: scale, ring and a glow in the
//! cover's ambient colour.

use std::sync::Arc;

use arl_media::text::{Face as Font, Fit, TextStyle};
use arl_media::{Colour, NinePatch, Recipe, Shape, ThumbSize};
use arl_model::{CoverKind, Game};

use super::{Direction, Widget};
use crate::anim::{Animation, Target, Timeline};
use crate::screen::library::Captions;
use crate::text::{CrossFade, Label, Picture, Stage};
use crate::texture::{ImagePriority, ImageRequest, ImageSource, ImageState};
use crate::theme::{self, FOCUS_SCALE, GLOW_WIDTH, TILE_HEIGHT, TILE_WIDTH};
use crate::{
    Display, DisplayError, NinePatchNode, NodeId, NodeKind, PixelRect, Sampling, Scene, Ui,
};

/// What a tile shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Face {
    /// A cover: an image file, or one generated from the title and a screenshot.
    Cover(ImageSource),
    /// A category: a 2×2 mosaic of up to four covers of its games (none: the dots of the "All …"
    /// tile) above its name and its number of games.
    Category {
        covers: Vec<ImageSource>,
        name: Arc<str>,
        count: Arc<str>,
    },
}

impl Face {
    /// The cover of a game: its box front or other image, else one generated from its title,
    /// genre, year, publisher and screenshot.
    pub fn game(game: &Game, captions: &Captions) -> Face {
        let cover = game.cover();
        Face::Cover(match cover.image {
            Some(path) if matches!(cover.kind, CoverKind::BoxFront | CoverKind::OtherImage) => {
                ImageSource::File {
                    path,
                    version: cover.version,
                }
            }
            image => ImageSource::Generated {
                cover: captions.cover(game),
                image: image.filter(|_| cover.kind == CoverKind::Screenshot),
            },
        })
    }
}

/// What the tiles of a screen share: the thumbnail size of the device (`Budget::thumb`) and the
/// nine-part textures of plate, ring and glow, made white at the display's scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileLook {
    pub thumb: ThumbSize,
    /// A rounded rectangle with the corners of a cover.
    pub plate: NinePatchNode,
    pub ring: NinePatchNode,
    pub glow: NinePatchNode,
}

impl TileLook {
    /// Makes the textures for `scale` pixels per unit. They go with the display: after it comes back
    /// they are made again and given to the widgets.
    pub fn new(
        display: &mut dyn Display,
        scale: f32,
        thumb: ThumbSize,
    ) -> Result<TileLook, DisplayError> {
        let mut make = |shape: Shape, radius: f32| {
            let NinePatch { bitmap, insets } = shape.nine_patch(radius * scale);
            display
                .create_texture(&bitmap, Sampling::Linear)
                .map(|texture| NinePatchNode {
                    texture,
                    source: PixelRect {
                        x: 0.0,
                        y: 0.0,
                        width: bitmap.width as f32,
                        height: bitmap.height as f32,
                    },
                    insets: insets.map(|inset| inset as f32),
                    tint: Colour::WHITE,
                })
        };
        let ring = theme::RADIUS_COVER + theme::RING_GAP + theme::RING_WIDTH;
        Ok(TileLook {
            thumb,
            plate: make(Shape::Fill, theme::RADIUS_COVER)?,
            ring: make(Shape::Ring(theme::RING_WIDTH * scale), ring)?,
            glow: make(Shape::Glow(GLOW_WIDTH * scale), theme::RADIUS_COVER)?,
        })
    }

    /// Gives the textures back to the display.
    pub fn drop_textures(&self, display: &mut dyn Display) {
        for patch in [self.plate, self.ring, self.glow] {
            display.drop_texture(patch.texture);
        }
    }
}

/// A cover tile or category tile of 216×270 units; the widget that owns it places it.
///
/// The glow lies in a layer of its own, behind all tiles. `remove` takes the tile's nodes out of
/// the scene; dropping a tile leaves them.
pub struct Tile {
    root: NodeId,
    /// `surface-hi` under a cover until it shows; `surface` under a category.
    plate: NodeId,
    /// Holds the cover or the category face, below badge and ring.
    content: NodeId,
    cover: Picture,
    category: Option<CategoryFace>,
    badge: NodeId,
    ring: NodeId,
    glow: NodeId,
    face: Face,
    look: TileLook,
    /// None while a direction is held: then only cached images show.
    priority: Option<ImagePriority>,
    /// The place of the top-left corner.
    at: (f32, f32),
    focused: bool,
}

impl Tile {
    /// A tile in `parent` with its glow in `glows`, unfocused, at (0, 0).
    pub fn new(
        stage: &mut impl Stage,
        parent: NodeId,
        glows: NodeId,
        look: TileLook,
        face: Face,
        priority: Option<ImagePriority>,
    ) -> Tile {
        let scene = stage.scene();
        let root = scene.add(parent, NodeKind::Group);
        let plate = scene.add(root, NodeKind::NinePatch(look.plate));
        let content = scene.add(root, NodeKind::Group);
        let cover = Picture::new(scene, content, TILE_WIDTH, TILE_HEIGHT);
        let badge = scene.add(root, NodeKind::Group);
        let ring = scene.add(root, NodeKind::NinePatch(look.ring));
        let glow = scene.add(glows, NodeKind::NinePatch(look.glow));
        let (glow_x, glow_y, glow_width, glow_height) = Tile::glow_area();
        let gap = theme::RING_GAP + theme::RING_WIDTH;
        let places = [
            (root, 0.0, 0.0, TILE_WIDTH, TILE_HEIGHT),
            (plate, 0.0, 0.0, TILE_WIDTH, TILE_HEIGHT),
            (content, 0.0, 0.0, TILE_WIDTH, TILE_HEIGHT),
            (
                badge,
                TILE_WIDTH - theme::BADGE_INSET - theme::BADGE_SIZE,
                theme::BADGE_INSET,
                theme::BADGE_SIZE,
                theme::BADGE_SIZE,
            ),
            (
                ring,
                -gap,
                -gap,
                TILE_WIDTH + 2.0 * gap,
                TILE_HEIGHT + 2.0 * gap,
            ),
            (glow, glow_x, glow_y, glow_width, glow_height),
        ];
        for (node, x, y, width, height) in places {
            let node = scene.node(node);
            (node.x, node.y, node.width, node.height) = (x, y, width, height);
        }
        scene.node(plate).set_colour(theme::SURFACE_HI);
        scene.node(ring).set_colour(theme::TEXT);
        scene.node(ring).opacity = 0.0;
        scene.node(glow).opacity = 0.0;
        let mut tile = Tile {
            root,
            plate,
            content,
            cover,
            category: None,
            badge,
            ring,
            glow,
            face: face.clone(),
            look,
            priority,
            at: (0.0, 0.0),
            focused: false,
        };
        tile.show(stage, face);
        tile.cover_shown(stage, false);
        tile
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    /// A group of the badge's size, 8 units inside the top-right corner: for the online badge or
    /// the download ring.
    pub fn badge(&self) -> NodeId {
        self.badge
    }

    pub fn face(&self) -> &Face {
        &self.face
    }

    pub fn is_focused(&self) -> bool {
        self.focused
    }

    /// The place of the top-left corner given last.
    pub fn at(&self) -> (f32, f32) {
        self.at
    }

    /// The ambient colour of the cover shown, or of the first cover of a category.
    pub fn ambient(&self) -> Option<Colour> {
        match &self.category {
            Some(category) => category.cells.first().and_then(Picture::ambient),
            None => self.cover.ambient(),
        }
    }

    /// Shows another face; its images load with the tile's priority.
    pub fn set_face(&mut self, stage: &mut impl Stage, face: Face) {
        if face != self.face {
            self.show(stage, face);
        }
    }

    /// Asks for the images of the face: with a priority, or with none while a direction is held,
    /// when only cached images show and no new work starts (architecture 6.6).
    pub fn load(&mut self, stage: &mut impl Stage, priority: Option<ImagePriority>) {
        self.priority = priority;
        let before = self.cover.state();
        match (&self.face, &mut self.category) {
            (Face::Cover(source), _) => {
                Tile::load_cover(&mut self.cover, stage, source, self.look.thumb, priority);
            }
            (Face::Category { covers, .. }, Some(category)) => {
                // The mosaic's cells are 108 units wide: the smallest thumbnail is enough.
                for (n, cell) in category.cells.iter_mut().enumerate() {
                    match covers.get(n) {
                        Some(source) => {
                            Tile::load_cover(cell, stage, source, ThumbSize::S160, priority);
                        }
                        None => cell.clear(stage.scene()),
                    }
                }
            }
            (Face::Category { .. }, None) => {}
        }
        // A cached cover shows at once; one still fading in keeps the plate below it.
        if self.cover.state() != before {
            self.cover_shown(stage, false);
        }
    }

    /// Takes the look of another display scale or device.
    pub fn set_look(&mut self, stage: &mut impl Stage, look: TileLook) {
        let thumb = self.look.thumb;
        self.look = look;
        let scene = stage.scene();
        let dots = self.category.iter().flat_map(|category| &category.dots);
        let patches = [
            (self.plate, look.plate),
            (self.ring, look.ring),
            (self.glow, look.glow),
        ];
        for (node, patch) in patches
            .into_iter()
            .chain(dots.map(|&dot| (dot, look.plate)))
        {
            let node = scene.node(node);
            let tint = node.colour().unwrap_or(Colour::WHITE);
            node.kind = NodeKind::NinePatch(NinePatchNode { tint, ..patch });
        }
        if look.thumb != thumb {
            self.load(stage, self.priority);
        }
    }

    /// Shows or hides the focus look: scale 1.10 above the neighbours, ring and glow; with reduced
    /// motion the ring only. Without `animation` at once, for a tile that has no animations yet.
    pub fn set_focus(
        &mut self,
        stage: &mut impl Stage,
        focused: bool,
        animation: Option<Animation>,
    ) {
        self.focused = focused;
        let moves = stage.animator().profile().moves();
        let on = if focused { 1.0 } else { 0.0 };
        let scale = self.scale(moves);
        let glow = if moves { on } else { 0.0 };
        let scene = stage.scene();
        if focused {
            self.raise(scene);
        }
        match animation {
            Some(animation) => stage.animator().play(
                Timeline::new()
                    .tween(self.root, Target::Scale(scale), animation)
                    .tween(self.ring, Target::Opacity(on), animation)
                    .tween(self.glow, Target::Opacity(glow), animation),
            ),
            None => {
                scene.node(self.root).scale = scale;
                scene.node(self.ring).opacity = on;
                scene.node(self.glow).opacity = glow;
            }
        }
    }

    /// Draws the tile above its neighbours.
    pub fn raise(&self, scene: &mut Scene) {
        if let Some(parent) = scene.get(self.root).and_then(|node| node.parent()) {
            scene.set_parent(self.root, parent);
        }
    }

    /// Moves the tile to a place, with `animation` or, for a tile that has no animations yet, at once.
    pub fn move_to(
        &mut self,
        stage: &mut impl Stage,
        x: f32,
        y: f32,
        animation: Option<Animation>,
    ) {
        self.at = (x, y);
        let (glow_x, glow_y, ..) = Tile::glow_area();
        let places = [(self.root, x, y), (self.glow, x + glow_x, y + glow_y)];
        match animation {
            Some(animation) => {
                let mut timeline = Timeline::new();
                for (node, x, y) in places {
                    timeline = timeline.tween(node, Target::X(x), animation).tween(
                        node,
                        Target::Y(y),
                        animation,
                    );
                }
                stage.animator().play(timeline);
            }
            None => {
                for (node, x, y) in places {
                    let node = stage.scene().node(node);
                    (node.x, node.y) = (x, y);
                }
            }
        }
    }

    /// Moves the nodes by `dy` without changing the place, so they stay on screen while their
    /// parent moves by `-dy`; a `move_to` afterwards takes them home.
    pub fn shift(&self, scene: &mut Scene, dy: f32) {
        for node in [self.root, self.glow] {
            scene.node(node).y += dy;
        }
    }

    /// An added tile comes in (`ux.md` 4, row 22).
    pub fn appear(&mut self, stage: &mut impl Stage) {
        const START: f32 = 0.9;
        let moves = stage.animator().profile().moves();
        let scale = self.scale(moves);
        let node = stage.scene().node(self.root);
        node.opacity = 0.0;
        if moves {
            node.scale = START * scale;
        }
        stage.animator().play(
            Timeline::new()
                .tween(self.root, Target::Opacity(1.0), Animation::TileAdded)
                .tween(self.root, Target::Scale(scale), Animation::TileAdded),
        );
    }

    /// A removed tile fades out; its nodes go when the fade ends.
    pub fn leave(&self, stage: &mut impl Stage) {
        let (root, glow) = (self.root, self.glow);
        stage.animator().play(
            Timeline::new()
                .tween(root, Target::Opacity(0.0), Animation::TileRemoved)
                .tween(glow, Target::Opacity(0.0), Animation::TileRemoved)
                .on_end(move |scene| {
                    scene.remove(root);
                    scene.remove(glow);
                }),
        );
    }

    /// Takes the tile's nodes out of the scene at once.
    pub fn remove(&self, scene: &mut Scene) {
        scene.remove(self.root);
        scene.remove(self.glow);
    }

    /// Shifts the tile 8 units in `direction` and back: a move against an edge (`ux.md` 4, row 15).
    pub fn nudge(&self, stage: &mut impl Stage, direction: Direction) {
        const SHIFT: f32 = 8.0;
        let (glow_x, glow_y, ..) = Tile::glow_area();
        let (x, y) = self.at;
        let (dx, dy) = match direction {
            Direction::Left => (-SHIFT, 0.0),
            Direction::Right => (SHIFT, 0.0),
            Direction::Up => (0.0, -SHIFT),
            Direction::Down => (0.0, SHIFT),
        };
        let target = |x: f32, y: f32| {
            if dx == 0.0 {
                Target::Y(y)
            } else {
                Target::X(x)
            }
        };
        let places = [(self.root, x, y), (self.glow, x + glow_x, y + glow_y)];
        let mut timeline = Timeline::new();
        for (node, x, y) in places {
            timeline = timeline.tween(node, target(x + dx, y + dy), Animation::EdgeOut);
        }
        timeline = timeline.then();
        for (node, x, y) in places {
            timeline = timeline.tween(node, target(x, y), Animation::EdgeBack);
        }
        stage.animator().play(timeline);
    }

    /// Shows images once they are ready; the owner calls it from its `update()`. True if the scene changed.
    pub fn update(&mut self, stage: &mut impl Stage) -> bool {
        let mut changed = self.cover.update(stage);
        if let Some(category) = &mut self.category {
            changed |= category.update(stage);
        }
        if changed {
            self.cover_shown(stage, true);
        }
        changed
    }

    fn show(&mut self, stage: &mut impl Stage, face: Face) {
        match &face {
            Face::Cover(_) => {
                if let Some(category) = self.category.take() {
                    stage.scene().remove(category.group);
                }
                stage.scene().node(self.plate).set_colour(theme::SURFACE_HI);
            }
            Face::Category {
                covers,
                name,
                count,
            } => {
                let all = covers.is_empty();
                if self
                    .category
                    .as_ref()
                    .is_none_or(|category| category.cells.is_empty() != all)
                {
                    if let Some(old) = self.category.take() {
                        stage.scene().remove(old.group);
                    }
                    let category = CategoryFace::new(stage, self.content, &self.look, all);
                    self.category = Some(category);
                }
                if let Some(category) = &mut self.category {
                    category.set_text(stage, name, count);
                }
                self.cover.clear(stage.scene());
                let plate = stage.scene().node(self.plate);
                plate.set_colour(theme::SURFACE);
                plate.visible = true;
            }
        }
        self.face = face;
        self.load(stage, self.priority);
    }

    /// The scale of the tile with its focus look.
    fn scale(&self, moves: bool) -> f32 {
        if self.focused && moves {
            FOCUS_SCALE
        } else {
            1.0
        }
    }

    /// Asks for the thumbnail of a cover; without a priority only a cached one shows.
    fn load_cover(
        picture: &mut Picture,
        stage: &mut impl Stage,
        source: &ImageSource,
        thumb: ThumbSize,
        priority: Option<ImagePriority>,
    ) {
        let request = ImageRequest {
            source: source.clone(),
            recipe: Recipe::Thumb(thumb),
            priority: priority.unwrap_or(ImagePriority::Near),
        };
        let fade = CrossFade::arriving(Animation::CoverArrives);
        picture.show(stage, request.clone(), Some(fade));
        match priority {
            // Dropping the only handle cancels the job before it starts.
            None if picture.state() == Some(ImageState::Loading) => picture.clear(stage.scene()),
            // A request queued as near is queued again as visible.
            Some(ImagePriority::Visible) => drop(stage.textures().request(request)),
            _ => {}
        }
    }

    /// After the images changed: the glow takes the ambient colour, and the plate hides under a
    /// cover once the cover has faded in.
    fn cover_shown(&mut self, stage: &mut impl Stage, fade: bool) {
        let alpha = (theme::GLOW_OPACITY * 255.0).round() as u8;
        let ambient = self.ambient().unwrap_or(theme::TEXT_FAINT);
        let covered =
            self.category.is_none() && matches!(self.cover.state(), Some(ImageState::Ready(_)));
        let plate = self.plate;
        let scene = stage.scene();
        scene.node(self.glow).set_colour(Colour {
            a: alpha,
            ..ambient
        });
        if covered && fade {
            // A tween that changes nothing, as long as the cover's fade.
            stage.animator().play(
                Timeline::new()
                    .tween(plate, Target::Opacity(1.0), Animation::CoverArrives)
                    .on_end(move |scene| {
                        if scene.get(plate).is_some() {
                            scene.node(plate).visible = false;
                        }
                    }),
            );
        } else {
            scene.node(plate).visible = !covered;
        }
    }

    /// Where the glow lies relative to the tile's corner: around the focused tile by its width.
    fn glow_area() -> (f32, f32, f32, f32) {
        let width = TILE_WIDTH * FOCUS_SCALE + 2.0 * GLOW_WIDTH;
        let height = TILE_HEIGHT * FOCUS_SCALE + 2.0 * GLOW_WIDTH;
        (
            (TILE_WIDTH - width) / 2.0,
            (TILE_HEIGHT - height) / 2.0,
            width,
            height,
        )
    }
}

impl Widget for Tile {
    fn root(&self) -> NodeId {
        self.root
    }

    fn update(&mut self, ui: &mut Ui) {
        Tile::update(self, ui);
    }
}

/// The face of a category tile (`ux.md` 2.1): in the upper 176 units a 2×2 mosaic of covers, or the
/// 3×3 dots of the "All …" tile; below them the name and the count.
struct CategoryFace {
    group: NodeId,
    cells: Vec<Picture>,
    dots: Vec<NodeId>,
    name: Label,
    count: Label,
}

impl CategoryFace {
    const MOSAIC: f32 = 176.0;
    /// Left and right of the texts.
    const PADDING: f32 = 14.0;

    fn new(stage: &mut impl Stage, parent: NodeId, look: &TileLook, all: bool) -> CategoryFace {
        const DOT: f32 = 36.0;
        const DOT_PITCH: f32 = 48.0;
        const DOT_TOP: f32 = 22.0;
        const DOT_OPACITY: f32 = 0.55;
        const DIVIDER: f32 = 3.0;
        let name_style = TextStyle::new(Font::SemiBold, theme::META.size, theme::META.line);
        let fit = |lines| Fit {
            width: TILE_WIDTH - 2.0 * Self::PADDING,
            lines,
            ..Fit::default()
        };
        let scene = stage.scene();
        let group = scene.add(parent, NodeKind::Group);
        let (half_width, half_height) = (TILE_WIDTH / 2.0, Self::MOSAIC / 2.0);
        let mut cells = Vec::new();
        let mut dots = Vec::new();
        if all {
            let left = (TILE_WIDTH - 2.0 * DOT_PITCH - DOT) / 2.0;
            for n in 0..9 {
                let dot = scene.add(group, NodeKind::NinePatch(look.plate));
                let node = scene.node(dot);
                node.x = left + (n % 3) as f32 * DOT_PITCH;
                node.y = DOT_TOP + (n / 3) as f32 * DOT_PITCH;
                (node.width, node.height) = (DOT, DOT);
                node.set_colour(Colour {
                    a: (DOT_OPACITY * 255.0).round() as u8,
                    ..theme::TEXT_DIM
                });
                dots.push(dot);
            }
        } else {
            for n in 0..4 {
                let cell = scene.add(group, NodeKind::Group);
                let node = scene.node(cell);
                node.x = (n % 2) as f32 * half_width;
                node.y = (n / 2) as f32 * half_height;
                (node.width, node.height) = (half_width, half_height);
                node.clip = true;
                // A cover as wide as the cell shows its middle.
                let height = half_width * TILE_HEIGHT / TILE_WIDTH;
                let picture = Picture::new(scene, cell, half_width, height);
                scene.node(picture.root()).y = (half_height - height) / 2.0;
                cells.push(picture);
            }
            let dividers = [
                (half_width - DIVIDER / 2.0, 0.0, DIVIDER, Self::MOSAIC),
                (0.0, half_height - DIVIDER / 2.0, TILE_WIDTH, DIVIDER),
            ];
            for (x, y, width, height) in dividers {
                let divider = scene.add(group, NodeKind::Rect(theme::SURFACE));
                let node = scene.node(divider);
                (node.x, node.y, node.width, node.height) = (x, y, width, height);
            }
        }
        let name = Label::new(scene, group, name_style, fit(2));
        let mut count = Label::new(scene, group, theme::META, fit(1));
        count.set_colour(scene, theme::TEXT_DIM);
        CategoryFace {
            group,
            cells,
            dots,
            name,
            count,
        }
    }

    /// Sets name and count, together centred in the lower part.
    fn set_text(&mut self, stage: &mut impl Stage, name: &str, count: &str) {
        self.name.set_text(stage, name, None);
        self.count.set_text(stage, count, None);
        let name_height = self.name.size().1;
        let lower = TILE_HEIGHT - Self::MOSAIC;
        let top = Self::MOSAIC + (lower - name_height - self.count.size().1) / 2.0;
        let scene = stage.scene();
        for (label, y) in [(&self.name, top), (&self.count, top + name_height)] {
            let node = scene.node(label.root());
            (node.x, node.y) = (Self::PADDING, y);
        }
    }

    fn update(&mut self, stage: &mut impl Stage) -> bool {
        let mut changed = self.name.update(stage);
        changed |= self.count.update(stage);
        for cell in &mut self.cells {
            changed |= cell.update(stage);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use arl_core::Motion;
    use arl_media::CoverFacts;

    use super::*;
    use crate::texture::tests::Kit;

    fn look(kit: &mut Kit) -> TileLook {
        TileLook::new(&mut *kit.display, 1.0, ThumbSize::S160).unwrap()
    }

    fn cover(kit: &Kit, name: &str, colour: Colour) -> ImageSource {
        ImageSource::File {
            path: kit.folder.jpeg(name, 40, 50, colour),
            version: 0,
        }
    }

    fn tile(kit: &mut Kit, face: Face, priority: Option<ImagePriority>) -> Tile {
        let (root, look) = (kit.scene.root(), look(kit));
        Tile::new(kit, root, root, look, face, priority)
    }

    /// Plays all animations to their end.
    fn finish(kit: &mut Kit) {
        let start = Instant::now();
        kit.animator.advance(start, &mut kit.scene);
        kit.animator
            .advance(start + Duration::from_secs(2), &mut kit.scene);
    }

    fn node(kit: &Kit, node: NodeId) -> &crate::Node {
        kit.scene.get(node).unwrap()
    }

    #[test]
    fn cover_comes_over_the_plate_and_the_focus_glows_in_its_colour() {
        let mut kit = Kit::new("tile-cover", 1 << 22);
        let red = Colour::rgb(200, 30, 40);
        let source = cover(&kit, "red.jpg", red);
        let mut tile = tile(&mut kit, Face::Cover(source), Some(ImagePriority::Visible));
        assert_eq!(tile.cover.state(), Some(ImageState::Loading));
        assert!(node(&kit, tile.plate).visible);
        assert_eq!(node(&kit, tile.plate).colour(), Some(theme::SURFACE_HI));
        kit.run();
        assert!(tile.update(&mut kit));
        assert!(
            node(&kit, tile.plate).visible,
            "under the cover while it fades in"
        );
        finish(&mut kit);
        assert!(!node(&kit, tile.plate).visible);
        let glow = node(&kit, tile.glow).colour().unwrap();
        assert!(glow.r > 150 && glow.g < 80 && glow.a == 128, "{glow:?}");

        tile.set_focus(&mut kit, true, Some(Animation::Focus));
        finish(&mut kit);
        assert_eq!(node(&kit, tile.root).scale, FOCUS_SCALE);
        assert_eq!(node(&kit, tile.ring).opacity, 1.0);
        assert_eq!(node(&kit, tile.glow).opacity, 1.0);
        let ring = node(&kit, tile.ring);
        assert_eq!((ring.x, ring.width), (-8.0, TILE_WIDTH + 16.0));
        tile.set_focus(&mut kit, false, Some(Animation::Focus));
        finish(&mut kit);
        assert_eq!(node(&kit, tile.root).scale, 1.0);
        assert_eq!(node(&kit, tile.ring).opacity, 0.0);
        assert_eq!(node(&kit, tile.glow).opacity, 0.0);

        // Reduced motion: the ring only.
        kit.animator.set_motion(Motion::Reduced);
        tile.set_focus(&mut kit, true, Some(Animation::Focus));
        finish(&mut kit);
        assert_eq!(node(&kit, tile.root).scale, 1.0);
        assert_eq!(node(&kit, tile.ring).opacity, 1.0);
        assert_eq!(node(&kit, tile.glow).opacity, 0.0);

        // A generated cover gives way to the real one.
        let mut tile = super::Tile::new(
            &mut kit,
            tile.root,
            tile.glow,
            tile.look,
            Face::Cover(ImageSource::Generated {
                cover: CoverFacts {
                    title: "Solar Sails".into(),
                    ..CoverFacts::default()
                },
                image: None,
            }),
            Some(ImagePriority::Visible),
        );
        kit.run();
        assert!(tile.update(&mut kit));
        assert!(tile.ambient().is_some());
        let blue = cover(&kit, "blue.jpg", Colour::rgb(30, 40, 210));
        tile.set_face(&mut kit, Face::Cover(blue));
        kit.run();
        assert!(tile.update(&mut kit));
        finish(&mut kit);
        assert!(tile.ambient().is_some_and(|colour| colour.b > 150));
    }

    #[test]
    fn while_a_direction_is_held_only_cached_covers_show() {
        let mut kit = Kit::new("tile-held", 1 << 22);
        let (root, look) = (kit.scene.root(), look(&mut kit));
        let cached = cover(&kit, "cached.jpg", Colour::WHITE);
        let face = Face::Cover(cached.clone());
        let mut first = Tile::new(&mut kit, root, root, look, face, Some(ImagePriority::Near));
        kit.run();
        first.update(&mut kit);
        let textures = kit.probe.textures();
        // A cover that is not made yet is not asked for: no work starts, the plate shows.
        let face = Face::Cover(cover(&kit, "other.jpg", Colour::BLACK));
        let mut held = Tile::new(&mut kit, root, root, look, face, None);
        assert_eq!(held.cover.state(), None);
        kit.run();
        assert!(!held.update(&mut kit));
        assert_eq!(kit.probe.textures(), textures);
        assert!(node(&kit, held.plate).visible);
        // A cached one shows at once.
        let second = Tile::new(&mut kit, root, root, look, Face::Cover(cached), None);
        assert!(matches!(second.cover.state(), Some(ImageState::Ready(_))));
        assert!(!node(&kit, second.plate).visible);
        // When the focus rests, the cover loads.
        held.load(&mut kit, Some(ImagePriority::Visible));
        kit.run();
        assert!(held.update(&mut kit));
        assert_eq!(kit.probe.textures(), textures + 1);
    }

    #[test]
    fn category_tile_shows_a_mosaic_or_the_dots_with_name_and_count() {
        let mut kit = Kit::new("tile-category", 1 << 22);
        let colours = [(220, 40, 40), (40, 220, 40), (40, 40, 220)];
        let covers: Vec<ImageSource> = colours
            .iter()
            .enumerate()
            .map(|(n, &(r, g, b))| cover(&kit, &format!("{n}.jpg"), Colour::rgb(r, g, b)))
            .collect();
        let face = Face::Category {
            covers,
            name: "Run and gun".into(),
            count: "115 games".into(),
        };
        let mut tile = tile(&mut kit, face, Some(ImagePriority::Visible));
        assert_eq!(node(&kit, tile.plate).colour(), Some(theme::SURFACE));
        let category = tile.category.as_ref().unwrap();
        assert_eq!((category.cells.len(), category.dots.len()), (4, 0));
        let name = node(&kit, category.name.root());
        let count = node(&kit, category.count.root());
        assert!(name.y >= CategoryFace::MOSAIC && count.y > name.y);
        assert!(count.y + category.count.size().1 <= TILE_HEIGHT);
        assert_eq!(
            category.cells[3].state(),
            None,
            "three covers for four cells"
        );
        kit.run();
        assert!(tile.update(&mut kit));
        assert!(tile.ambient().is_some_and(|colour| colour.r > 150));
        assert!(node(&kit, tile.plate).visible, "the plate is the tile");

        // The "All …" tile has dots instead.
        let all = Face::Category {
            covers: Vec::new(),
            name: "All shooter".into(),
            count: "670 games".into(),
        };
        tile.set_face(&mut kit, all);
        let category = tile.category.as_ref().unwrap();
        assert_eq!((category.cells.len(), category.dots.len()), (0, 9));
        assert_eq!(category.name.text(), "All shooter");
        let group = category.group;
        let game = cover(&kit, "game.jpg", Colour::WHITE);
        tile.set_face(&mut kit, Face::Cover(game));
        assert!(tile.category.is_none() && kit.scene.get(group).is_none());
        assert_eq!(node(&kit, tile.plate).colour(), Some(theme::SURFACE_HI));
    }

    #[test]
    fn tile_moves_comes_in_and_leaves() {
        let mut kit = Kit::new("tile-moves", 1 << 22);
        let source = cover(&kit, "cover.jpg", Colour::WHITE);
        let mut tile = tile(&mut kit, Face::Cover(source), Some(ImagePriority::Visible));
        tile.move_to(&mut kit, 100.0, 50.0, None);
        let glow = node(&kit, tile.glow);
        assert_eq!(
            glow.x + glow.width / 2.0,
            100.0 + TILE_WIDTH / 2.0,
            "centred"
        );
        assert_eq!(glow.width, TILE_WIDTH * FOCUS_SCALE + 2.0 * GLOW_WIDTH);
        tile.appear(&mut kit);
        assert_eq!(node(&kit, tile.root).opacity, 0.0);
        tile.move_to(&mut kit, 352.0, 50.0, Some(Animation::TileMoved));
        finish(&mut kit);
        let root = node(&kit, tile.root);
        assert_eq!((root.x, root.opacity, root.scale), (352.0, 1.0, 1.0));
        assert_eq!(
            node(&kit, tile.glow).x + node(&kit, tile.glow).width / 2.0,
            460.0
        );
        let badge = node(&kit, tile.badge());
        assert_eq!(badge.x + badge.width, TILE_WIDTH - theme::BADGE_INSET);
        tile.leave(&mut kit);
        finish(&mut kit);
        assert!(kit.scene.get(tile.root).is_none() && kit.scene.get(tile.glow).is_none());
    }
}
