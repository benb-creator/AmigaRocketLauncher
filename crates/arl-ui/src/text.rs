//! Image and text nodes: they get their textures through the texture cache and cross-fade to each
//! new one.

use std::sync::Arc;

use arl_media::text::{Fit, TextStyle};
use arl_media::{Colour, Recipe};

use crate::anim::{Animation, Animator, Target, Timeline};
use crate::texture::{ImageHandle, ImageRequest, ImageSource, ImageState, Texture, TextureCache};
use crate::{ImageNode, Node, NodeId, NodeKind, PixelRect, Scene, TextNode, TextureId, Ui, theme};

/// What image and text nodes work with. `Ui` is one; tests have their own.
pub trait Stage {
    fn scene(&mut self) -> &mut Scene;
    fn animator(&mut self) -> &mut Animator;
    fn textures(&mut self) -> &mut TextureCache;
}

impl Stage for Ui {
    fn scene(&mut self) -> &mut Scene {
        Ui::scene(self)
    }

    fn animator(&mut self) -> &mut Animator {
        Ui::animator(self)
    }

    fn textures(&mut self) -> &mut TextureCache {
        Ui::textures(self)
    }
}

/// How a node changes to a new texture: the new one fades in above the old one, which may fade out
/// meanwhile; the old one goes when the fade ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrossFade {
    pub new: Animation,
    /// None: the old texture stays under the new one until the end (opaque images).
    pub old: Option<Animation>,
    /// Also when the texture is ready at once; false: a cached one shows without a fade.
    pub cached: bool,
}

impl CrossFade {
    /// The new texture fades in over the old one (backdrops).
    pub const fn over(new: Animation) -> CrossFade {
        CrossFade {
            new,
            old: None,
            cached: true,
        }
    }

    /// The old texture fades out while the new one fades in (titles).
    pub const fn swap(old: Animation, new: Animation) -> CrossFade {
        CrossFade {
            new,
            old: Some(old),
            cached: true,
        }
    }

    /// The new texture fades in once it is made; a cached one shows at once (covers arriving).
    pub const fn arriving(new: Animation) -> CrossFade {
        CrossFade {
            new,
            old: None,
            cached: false,
        }
    }
}

/// An image node that loads through the texture cache and cross-fades to each new image.
/// The widget places `root()` and sizes it with `set_size`; the image fills it.
pub struct Picture {
    faded: Faded,
    /// The image asked for last; asking for it again changes nothing.
    request: Option<(ImageSource, Recipe)>,
}

impl Picture {
    pub fn new(scene: &mut Scene, parent: NodeId, width: f32, height: f32) -> Picture {
        let image = NodeKind::Image(ImageNode {
            texture: TextureId(0),
            source: PixelRect::default(),
            tint: Colour::WHITE,
        });
        let mut picture = Picture {
            faded: Faded::new(scene, parent, image),
            request: None,
        };
        picture.set_size(scene, width, height);
        picture
    }

    pub fn root(&self) -> NodeId {
        self.faded.root
    }

    pub fn set_size(&mut self, scene: &mut Scene, width: f32, height: f32) {
        let nodes = [self.faded.root, self.faded.node];
        for node in nodes
            .into_iter()
            .chain(self.faded.fading.iter().map(|(node, _)| *node))
        {
            if scene.get(node).is_some() {
                let node = scene.node(node);
                node.width = width;
                node.height = height;
            }
        }
    }

    /// Asks for an image; it shows when it is ready, with `fade` or at once.
    pub fn show(&mut self, stage: &mut impl Stage, request: ImageRequest, fade: Option<CrossFade>) {
        let key = (request.source.clone(), request.recipe);
        if self.request.as_ref() == Some(&key) {
            return;
        }
        self.request = Some(key);
        let handle = stage.textures().request(request);
        self.faded.set(stage, handle, (0.0, 0.0), fade);
    }

    /// Shows nothing.
    pub fn clear(&mut self, scene: &mut Scene) {
        self.request = None;
        self.faded.clear(scene);
    }

    /// Shows the image once it is ready; the widget calls it from its `update()`. True if the scene changed.
    pub fn update(&mut self, stage: &mut impl Stage) -> bool {
        self.faded.update(stage)
    }

    /// The state of the image asked for last; none before the first.
    pub fn state(&self) -> Option<ImageState> {
        self.faded.state()
    }

    /// The ambient colour of the image shown.
    pub fn ambient(&self) -> Option<Colour> {
        match self.faded.shown.as_ref()?.state() {
            ImageState::Ready(texture) => Some(texture.ambient),
            _ => None,
        }
    }
}

/// A text node: laid out at once, rasterised in white through the texture cache and tinted; it can
/// cross-fade to a new text. Style and fit are in scene units; the text is rasterised at the root's scale.
pub struct Label {
    faded: Faded,
    text: Arc<str>,
    style: TextStyle,
    fit: Fit,
    /// Of the line boxes, in units.
    size: (f32, f32),
    cut: bool,
}

impl Label {
    /// An empty label in `theme::TEXT`; the root's (0, 0) is the top-left corner of the first line box.
    pub fn new(scene: &mut Scene, parent: NodeId, style: TextStyle, fit: Fit) -> Label {
        let text = NodeKind::Text(TextNode {
            texture: TextureId(0),
            size: (0, 0),
            tint: theme::TEXT,
        });
        Label {
            faded: Faded::new(scene, parent, text),
            text: "".into(),
            style,
            fit,
            size: (0.0, 0.0),
            cut: false,
        }
    }

    pub fn root(&self) -> NodeId {
        self.faded.root
    }

    /// The node of the current text, for colour animations; other animations go to `root()`.
    pub fn node(&self) -> NodeId {
        self.faded.node
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_text(&mut self, stage: &mut impl Stage, text: &str, fade: Option<CrossFade>) {
        if text != &*self.text {
            self.text = text.into();
            self.lay_out(stage, fade);
        }
    }

    pub fn set_style(&mut self, stage: &mut impl Stage, style: TextStyle) {
        if style != self.style {
            self.style = style;
            self.lay_out(stage, None);
        }
    }

    pub fn set_fit(&mut self, stage: &mut impl Stage, fit: Fit) {
        if fit != self.fit {
            self.fit = fit;
            self.lay_out(stage, None);
        }
    }

    /// The tint of the white text.
    pub fn set_colour(&mut self, scene: &mut Scene, colour: Colour) {
        scene.node(self.faded.node).set_colour(colour);
    }

    /// Shows the text once its texture is ready; the widget calls it from its `update()`. True if the scene changed.
    pub fn update(&mut self, stage: &mut impl Stage) -> bool {
        // A text that cannot be made shows nothing, not the text before it.
        if self.faded.pending.is_some() && self.faded.state() == Some(ImageState::Failed) {
            self.faded.clear(stage.scene());
            return true;
        }
        self.faded.update(stage)
    }

    /// Width and height of the line boxes in units; the width includes ink that reaches out to the right.
    pub fn size(&self) -> (f32, f32) {
        self.size
    }

    /// Whether the text did not fit and ends in an ellipsis.
    pub fn is_cut(&self) -> bool {
        self.cut
    }

    fn lay_out(&mut self, stage: &mut impl Stage, fade: Option<CrossFade>) {
        if self.text.is_empty() {
            self.faded.clear(stage.scene());
            self.size = (0.0, 0.0);
            self.cut = false;
            self.set_root_size(stage.scene());
            return;
        }
        let scale = root_scale(stage.scene());
        let fit = Fit {
            width: self.fit.width * scale,
            lines: self.fit.lines,
            shrink: self.fit.shrink.iter().map(|size| size * scale).collect(),
            align: self.fit.align,
        };
        let (handle, layout) = stage
            .textures()
            .text(&self.text, self.style.scaled(scale), &fit);
        let (left, top) = layout.origin();
        // Shrinking makes the lines closer in proportion.
        let line = self.style.line * layout.size() / (self.style.size * scale);
        self.size = (
            (layout.width() - left) as f32 / scale,
            layout.lines() as f32 * line,
        );
        self.cut = layout.is_cut();
        self.set_root_size(stage.scene());
        let at = (-(left as f32) / scale, -(top as f32) / scale);
        self.faded.set(stage, handle, at, fade);
    }

    fn set_root_size(&self, scene: &mut Scene) {
        let root = scene.node(self.faded.root);
        (root.width, root.height) = self.size;
    }
}

/// The node of a picture or label with its texture, and copies of it with older textures that
/// stay below it until their fade ends.
struct Faded {
    root: NodeId,
    /// Shows the current texture; hidden while there is none.
    node: NodeId,
    shown: Option<ImageHandle>,
    pending: Option<Pending>,
    fading: Vec<(NodeId, ImageHandle)>,
}

/// A texture asked for: where the node goes in the root and how it comes in.
struct Pending {
    handle: ImageHandle,
    at: (f32, f32),
    fade: Option<CrossFade>,
}

impl Faded {
    fn new(scene: &mut Scene, parent: NodeId, kind: NodeKind) -> Faded {
        let root = scene.add(parent, NodeKind::Group);
        let node = scene.add(root, kind);
        let shown = scene.node(node);
        shown.visible = false;
        shown.origin = (0.0, 0.0);
        Faded {
            root,
            node,
            shown: None,
            pending: None,
            fading: Vec::new(),
        }
    }

    fn set(
        &mut self,
        stage: &mut impl Stage,
        handle: ImageHandle,
        at: (f32, f32),
        fade: Option<CrossFade>,
    ) {
        let fade = fade.filter(|fade| fade.cached || handle.state() == ImageState::Loading);
        self.pending = Some(Pending { handle, at, fade });
        self.update(stage);
    }

    fn clear(&mut self, scene: &mut Scene) {
        self.pending = None;
        self.shown = None;
        scene.node(self.node).visible = false;
        for (node, _) in self.fading.drain(..) {
            scene.remove(node);
        }
    }

    fn state(&self) -> Option<ImageState> {
        let pending = self.pending.as_ref().map(|pending| &pending.handle);
        pending.or(self.shown.as_ref()).map(ImageHandle::state)
    }

    fn update(&mut self, stage: &mut impl Stage) -> bool {
        let scene = stage.scene();
        let scale = root_scale(scene);
        self.fading.retain(|(node, _)| scene.get(*node).is_some());
        // Textures made again after the display came back, or gone with it.
        let shown = self.shown.iter().map(|handle| (self.node, handle));
        let fading = self.fading.iter().map(|(node, handle)| (*node, handle));
        let mut changed = false;
        for (node, handle) in shown.chain(fading) {
            let Some(current) = scene.get(node) else {
                continue;
            };
            let showing = match current.kind {
                NodeKind::Image(ImageNode { texture, .. })
                | NodeKind::Text(TextNode { texture, .. }) => Some(texture),
                _ => None,
            }
            .filter(|_| current.visible);
            match handle.state() {
                ImageState::Ready(texture) if showing != Some(texture.id) => {
                    let node = scene.node(node);
                    place(node, texture, scale);
                    node.visible = true;
                    changed = true;
                }
                ImageState::Loading | ImageState::Failed if showing.is_some() => {
                    scene.node(node).visible = false;
                    changed = true;
                }
                _ => {}
            }
        }
        let ready = match self.pending.as_ref().map(|pending| pending.handle.state()) {
            Some(ImageState::Ready(texture)) => Some(texture),
            _ => None,
        };
        if let Some(texture) = ready
            && let Some(pending) = self.pending.take()
        {
            self.show(stage, pending, texture);
            changed = true;
        }
        changed
    }

    fn show(&mut self, stage: &mut impl Stage, pending: Pending, texture: Texture) {
        let scene = stage.scene();
        let scale = root_scale(scene);
        let node = scene.node(self.node);
        let old = node.visible.then_some((
            node.kind,
            node.x,
            node.y,
            node.width,
            node.height,
            node.opacity,
        ));
        place(node, texture, scale);
        (node.x, node.y) = pending.at;
        node.visible = true;
        node.opacity = if pending.fade.is_some() { 0.0 } else { 1.0 };
        let previous = self.shown.replace(pending.handle);
        let Some(fade) = pending.fade else {
            return;
        };
        let mut timeline = Timeline::new().tween(self.node, Target::Opacity(1.0), fade.new);
        if let (Some((kind, x, y, width, height, opacity)), Some(previous)) = (old, previous) {
            let copy = scene.add(self.root, kind);
            let node = scene.node(copy);
            (node.x, node.y, node.width, node.height) = (x, y, width, height);
            node.opacity = opacity;
            node.origin = (0.0, 0.0);
            // The new texture above the old one.
            scene.set_parent(self.node, self.root);
            if let Some(old) = fade.old {
                timeline = timeline.tween(copy, Target::Opacity(0.0), old);
            }
            timeline = timeline.on_end(move |scene| scene.remove(copy));
            self.fading.push((copy, previous));
        }
        stage.animator().play(timeline);
    }
}

/// Sets the texture of an image or text node; a text node gets the texture's size in units.
fn place(node: &mut Node, texture: Texture, scale: f32) {
    let (width, height) = (texture.width as f32, texture.height as f32);
    match &mut node.kind {
        NodeKind::Image(image) => {
            image.texture = texture.id;
            image.source = PixelRect {
                x: 0.0,
                y: 0.0,
                width,
                height,
            };
        }
        NodeKind::Text(text) => {
            text.texture = texture.id;
            text.size = (texture.width, texture.height);
            node.width = width / scale;
            node.height = height / scale;
        }
        NodeKind::Group
        | NodeKind::NinePatch(_)
        | NodeKind::Shape(_)
        | NodeKind::Icon(_)
        | NodeKind::Fade(_)
        | NodeKind::Rect(_) => {}
    }
}

/// Pixels per scene unit.
fn root_scale(scene: &Scene) -> f32 {
    scene.get(scene.root()).map_or(1.0, |root| root.scale)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::texture::ImagePriority;
    use crate::texture::tests::Kit;

    fn cover(kit: &Kit, name: &str, colour: Colour) -> ImageRequest {
        ImageRequest {
            source: ImageSource::File {
                path: kit.folder.jpeg(name, 40, 50, colour),
                version: 0,
            },
            recipe: Recipe::Fit {
                width: 40,
                height: 50,
            },
            priority: ImagePriority::Visible,
        }
    }

    /// Plays the animations to their end.
    fn finish(kit: &mut Kit) {
        let start = Instant::now();
        kit.animator.advance(start, &mut kit.scene);
        kit.animator
            .advance(start + Duration::from_secs(2), &mut kit.scene);
    }

    #[test]
    fn picture_shows_its_image_when_ready_and_cross_fades_to_the_next() {
        let mut kit = Kit::new("picture", 1 << 20);
        let root = kit.scene.root();
        let mut picture = Picture::new(&mut kit.scene, root, 216.0, 270.0);
        let first = cover(&kit, "first.jpg", Colour::rgb(220, 30, 30));
        let arriving = CrossFade::arriving(Animation::CoverArrives);
        picture.show(&mut kit, first.clone(), Some(arriving));
        assert_eq!(picture.state(), Some(ImageState::Loading));
        assert!(!picture.update(&mut kit));
        assert!(!kit.scene.get(picture.faded.node).unwrap().visible);
        kit.run();
        assert!(picture.update(&mut kit));
        let node = kit.scene.get(picture.faded.node).unwrap();
        assert!(node.visible && node.opacity == 0.0);
        assert_eq!((node.width, node.height), (216.0, 270.0));
        finish(&mut kit);
        assert_eq!(kit.scene.get(picture.faded.node).unwrap().opacity, 1.0);
        assert!(picture.ambient().is_some_and(|colour| colour.r > 150));
        // The same image again changes nothing.
        picture.show(&mut kit, first, None);
        assert!(!picture.update(&mut kit));
        // The next one fades in on top of the first, which goes when the fade ends.
        let second = cover(&kit, "second.jpg", Colour::rgb(30, 40, 210));
        picture.show(&mut kit, second, Some(CrossFade::over(Animation::Backdrop)));
        kit.run();
        assert!(picture.update(&mut kit));
        let layers = kit.scene.get(picture.root()).unwrap().children().to_vec();
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[1], picture.faded.node, "the new image is on top");
        assert_eq!(kit.scene.get(layers[0]).unwrap().opacity, 1.0);
        finish(&mut kit);
        picture.update(&mut kit);
        assert_eq!(
            kit.scene.get(picture.root()).unwrap().children(),
            [picture.faded.node]
        );
        assert!(
            picture.faded.fading.is_empty(),
            "the old texture is no longer held"
        );
        assert!(picture.ambient().is_some_and(|colour| colour.b > 150));
    }

    #[test]
    fn a_cached_cover_shows_at_once_and_comes_back_after_the_display_was_released() {
        let mut kit = Kit::new("cached", 1 << 20);
        let root = kit.scene.root();
        let request = cover(&kit, "cover.jpg", Colour::WHITE);
        let arriving = Some(CrossFade::arriving(Animation::CoverArrives));
        let mut first = Picture::new(&mut kit.scene, root, 100.0, 125.0);
        first.show(&mut kit, request.clone(), arriving);
        kit.run();
        first.update(&mut kit);
        let mut second = Picture::new(&mut kit.scene, root, 100.0, 125.0);
        second.show(&mut kit, request, arriving);
        let node = kit.scene.get(second.faded.node).unwrap();
        assert!(
            node.visible && node.opacity == 1.0,
            "no fade for a cached cover"
        );

        kit.release();
        assert!(second.update(&mut kit));
        assert!(!kit.scene.get(second.faded.node).unwrap().visible);
        kit.textures.upload(&mut *kit.display, 2);
        kit.run();
        assert!(first.update(&mut kit) && second.update(&mut kit));
        for picture in [&first, &second] {
            let node = kit.scene.get(picture.faded.node).unwrap();
            assert!(node.visible);
            let NodeKind::Image(image) = node.kind else {
                panic!("an image node")
            };
            assert!(matches!(
                picture.state(),
                Some(ImageState::Ready(texture)) if texture.id == image.texture
            ));
        }
    }

    #[test]
    fn label_places_its_text_by_the_first_line_box_at_the_root_scale() {
        let mut kit = Kit::new("label", 1 << 20);
        let root = kit.scene.root();
        kit.scene.node(root).scale = 0.5;
        let fit = Fit {
            width: 400.0,
            lines: 2,
            ..Fit::default()
        };
        let mut label = Label::new(&mut kit.scene, root, theme::BODY, fit);
        label.set_text(&mut kit, "Lotus Esprit Turbo Challenge", None);
        let (width, height) = label.size();
        assert!(width > 100.0 && width < 410.0, "{width}");
        assert!(height == 40.0 || height == 80.0, "{height}");
        assert!(!label.is_cut());
        kit.run();
        assert!(label.update(&mut kit));
        let node = kit.scene.get(label.node()).unwrap();
        let NodeKind::Text(text) = node.kind else {
            panic!("a text node")
        };
        // Rasterised at the root's scale: half a pixel per unit.
        assert!((text.size.0 as f32 - node.width * 0.5).abs() < 1.0);
        assert!(node.visible && node.x <= 0.0 && node.y <= 0.0);
        assert_eq!(text.tint, theme::TEXT);
        assert_eq!(kit.scene.get(label.root()).unwrap().width, width);
        // The same text changes nothing; a narrow fit cuts it.
        label.set_text(&mut kit, "Lotus Esprit Turbo Challenge", None);
        assert!(!label.update(&mut kit));
        label.set_fit(
            &mut kit,
            Fit {
                width: 100.0,
                lines: 1,
                ..Fit::default()
            },
        );
        assert!(label.is_cut());
        label.set_text(&mut kit, "", None);
        assert_eq!(label.size(), (0.0, 0.0));
        assert!(!kit.scene.get(label.node()).unwrap().visible);
    }

    #[test]
    fn a_text_that_cannot_be_made_leaves_no_old_text_behind() {
        let mut kit = Kit::new("failed-text", 1 << 20);
        let root = kit.scene.root();
        let mut label = Label::new(&mut kit.scene, root, theme::BODY, Fit::default());
        label.set_text(&mut kit, "252 KB of 252 KB", None);
        kit.run();
        assert!(label.update(&mut kit));
        // Nothing to draw: its texture fails.
        label.set_text(&mut kit, "\u{200b}", None);
        kit.run();
        assert_eq!(label.faded.state(), Some(ImageState::Failed));
        assert!(label.update(&mut kit));
        assert!(
            !kit.scene.get(label.node()).unwrap().visible,
            "the old text is gone"
        );
        assert_eq!(kit.scene.overlapping_texts(), []);
    }

    #[test]
    fn label_swaps_its_text_with_a_cross_fade_and_keeps_its_tint() {
        let mut kit = Kit::new("swap", 1 << 20);
        let root = kit.scene.root();
        let mut label = Label::new(&mut kit.scene, root, theme::DISPLAY_L, Fit::default());
        label.set_colour(&mut kit.scene, theme::ACCENT);
        label.set_text(&mut kit, "Zool", None);
        kit.run();
        label.update(&mut kit);
        let swap = CrossFade::swap(Animation::MarqueeOut, Animation::MarqueeIn);
        label.set_text(&mut kit, "Zool 2", Some(swap));
        kit.run();
        assert!(label.update(&mut kit));
        let nodes = kit.scene.get(label.root()).unwrap().children().to_vec();
        assert_eq!(nodes.len(), 2);
        let old = nodes[0];
        assert_eq!(kit.scene.get(old).unwrap().colour(), Some(theme::ACCENT));
        assert_eq!(kit.scene.get(label.node()).unwrap().opacity, 0.0);
        let start = Instant::now();
        kit.animator.advance(start, &mut kit.scene);
        kit.animator
            .advance(start + Duration::from_millis(80), &mut kit.scene);
        assert_eq!(
            kit.scene.get(old).unwrap().opacity,
            0.0,
            "the old text is out"
        );
        finish(&mut kit);
        assert!(kit.scene.get(old).is_none());
        assert_eq!(kit.scene.get(label.node()).unwrap().opacity, 1.0);
        assert_eq!(
            kit.scene.get(label.node()).unwrap().colour(),
            Some(theme::ACCENT)
        );
    }
}
