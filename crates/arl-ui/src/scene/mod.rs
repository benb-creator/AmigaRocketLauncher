//! The retained scene graph (Composite): nodes in an arena, drawn depth-first when something changed.

use arl_media::{Colour, Shape};
use slotmap::SlotMap;

use crate::texture::{Icon, Sprites};
use crate::{Display, PixelRect, Quad, TextureId};

slotmap::new_key_type! {
    /// A node of the scene.
    pub struct NodeId;
}

/// All nodes; units are those of `ux.md` 1.3 (1080 high).
///
/// The UI sets the root's scale to pixels / 1080 (and its position for letterboxing); textures made
/// for the screen, such as text and nine-part rings, are made at that scale.
pub struct Scene {
    nodes: SlotMap<NodeId, Node>,
    root: NodeId,
    background: Colour,
    dirty: bool,
}

impl Scene {
    /// A scene with an empty root group.
    pub fn new() -> Scene {
        let mut nodes = SlotMap::with_key();
        let mut root = Node::new(None, NodeKind::Group);
        root.origin = (0.0, 0.0);
        let root = nodes.insert(root);
        Scene {
            nodes,
            root,
            background: Colour::BLACK,
            dirty: true,
        }
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    /// True if a node changed since the last `draw()`.
    pub fn dirty(&self) -> bool {
        self.dirty
    }

    /// The colour behind all nodes.
    pub fn set_background(&mut self, colour: Colour) {
        self.background = colour;
        self.dirty = true;
    }

    /// Adds a node as the last child of `parent`, so it is drawn above its siblings.
    pub fn add(&mut self, parent: NodeId, kind: NodeKind) -> NodeId {
        let node = self.nodes.insert(Node::new(Some(parent), kind));
        self.nodes[parent].children.push(node);
        self.dirty = true;
        node
    }

    /// Removes the node with its children; a removed node is ignored.
    pub fn remove(&mut self, node: NodeId) {
        assert_ne!(node, self.root, "the root cannot be removed");
        let Some(removed) = self.nodes.remove(node) else {
            return;
        };
        if let Some(parent) = removed.parent.and_then(|parent| self.nodes.get_mut(parent)) {
            parent.children.retain(|&child| child != node);
        }
        let mut below = removed.children;
        while let Some(child) = below.pop() {
            if let Some(child) = self.nodes.remove(child) {
                below.extend(child.children);
            }
        }
        self.dirty = true;
    }

    /// Moves the node with its children to the end of `parent`'s children, above its new siblings;
    /// with the same parent this raises it above its siblings.
    pub fn set_parent(&mut self, node: NodeId, parent: NodeId) {
        let mut above = Some(parent);
        while let Some(ancestor) = above {
            assert_ne!(ancestor, node, "a node cannot move below itself");
            above = self.nodes[ancestor].parent;
        }
        if let Some(old) = self.nodes[node].parent {
            self.nodes[old].children.retain(|&child| child != node);
        }
        self.nodes[parent].children.push(node);
        self.nodes[node].parent = Some(parent);
        self.dirty = true;
    }

    /// Marks the scene dirty.
    pub fn node(&mut self, node: NodeId) -> &mut Node {
        self.dirty = true;
        &mut self.nodes[node]
    }

    /// The node, unless it was removed.
    pub fn get(&self, node: NodeId) -> Option<&Node> {
        self.nodes.get(node)
    }

    /// Draws the whole scene, parents before children and children in order; shapes and icons get their
    /// textures from `sprites`, made at the root's scale.
    pub fn draw(&mut self, display: &mut dyn Display, sprites: &mut Sprites) {
        let unit = self.nodes[self.root].scale;
        sprites.set_scale(display, unit);
        display.begin(self.background);
        let screen = Frame {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            opacity: 1.0,
            clip: None,
        };
        self.draw_node(self.root, &screen, unit, display, sprites);
        self.dirty = false;
    }

    /// Draws a node and its children inside the frame of its parent; `unit` is the root's scale.
    fn draw_node(
        &self,
        id: NodeId,
        parent: &Frame,
        unit: f32,
        display: &mut dyn Display,
        sprites: &mut Sprites,
    ) {
        let node = &self.nodes[id];
        let Some((area, frame)) = parent.place(node) else {
            return;
        };
        if node.clip {
            display.clip(frame.clip);
        }
        let (x, y, scale, opacity) = (frame.x, frame.y, frame.scale, frame.opacity);
        match node.kind {
            NodeKind::Group => {}
            NodeKind::Rect(colour) => {
                let alpha = (f32::from(colour.a) * opacity).round() as u8;
                if alpha > 0 {
                    display.fill(area, Colour { a: alpha, ..colour });
                }
            }
            NodeKind::Image(image) => display.draw(&Quad {
                texture: image.texture,
                source: image.source,
                target: area,
                opacity,
                tint: image.tint,
            }),
            NodeKind::Text(text) => {
                // Rasterised at the root's scale: at that size and on whole pixels it stays sharp.
                let (width, height) = (text.size.0 as f32, text.size.1 as f32);
                let relative = scale / unit;
                display.draw(&Quad {
                    texture: text.texture,
                    source: PixelRect {
                        x: 0.0,
                        y: 0.0,
                        width,
                        height,
                    },
                    target: PixelRect {
                        x: x.round(),
                        y: y.round(),
                        width: width * relative,
                        height: height * relative,
                    },
                    opacity,
                    tint: text.tint,
                });
            }
            NodeKind::NinePatch(patch) => patch.draw(area, scale / unit, opacity, display),
            NodeKind::Shape(shape) => {
                let radius = match shape.radius {
                    ShapeNode::PILL => node.width.min(node.height) / 2.0,
                    radius => radius,
                };
                let pixels = match shape.shape {
                    Shape::Fill => Shape::Fill,
                    Shape::Ring(width) => Shape::Ring(width * unit),
                    Shape::Glow(width) => Shape::Glow(width * unit),
                };
                let alpha = (f32::from(shape.tint.a) * opacity).round() as u8;
                if pixels == Shape::Fill && radius <= 0.0 {
                    if alpha > 0 {
                        display.fill(
                            area,
                            Colour {
                                a: alpha,
                                ..shape.tint
                            },
                        );
                    }
                } else if alpha > 0
                    && let Some(patch) = sprites.shape(display, pixels, radius * unit)
                {
                    let patch = NinePatchNode {
                        tint: shape.tint,
                        ..patch
                    };
                    patch.draw(area, scale / unit, opacity, display);
                }
            }
            NodeKind::Fade(colour) => {
                if let Some((texture, source)) = sprites.fade(display) {
                    display.draw(&Quad {
                        texture,
                        source,
                        target: area,
                        opacity,
                        tint: colour,
                    });
                }
            }
            NodeKind::Icon(icon) => {
                if let Some((texture, source)) =
                    sprites.icon(display, icon.icon, node.height * unit)
                {
                    display.draw(&Quad {
                        texture,
                        source,
                        target: PixelRect {
                            x: x.round(),
                            y: y.round(),
                            ..area
                        },
                        opacity,
                        tint: icon.tint,
                    });
                }
            }
        }
        for &child in &node.children {
            self.draw_node(child, &frame, unit, display, sprites);
        }
        if node.clip {
            display.clip(parent.clip);
        }
    }
}

#[cfg(test)]
impl Scene {
    /// Pairs of nodes where words are drawn over other words or an icon, by the areas `draw` gives
    /// them: two labels in one place, an old text left over, an icon under a line. What an opaque
    /// surface drawn later covers (a panel, a dialog) does not count.
    pub(crate) fn overlapping_texts(&self) -> Vec<(NodeId, NodeId)> {
        // Glyph boxes may touch; a real overlap covers more.
        const SLACK: f32 = 2.0;
        let mut inked = Vec::new();
        let screen = Frame {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            opacity: 1.0,
            clip: None,
        };
        self.ink(self.root, &screen, &mut inked);
        let mut shown: Vec<(NodeId, Ink, PixelRect)> = Vec::new();
        for (node, ink, area) in inked {
            if ink == Ink::Cover {
                shown.retain(|(_, _, below)| below.intersect(&area) != *below);
            } else {
                shown.push((node, ink, area));
            }
        }
        let mut pairs = Vec::new();
        for (at, (node, ink, area)) in shown.iter().enumerate() {
            for (other, other_ink, other_area) in &shown[at + 1..] {
                let shared = area.intersect(other_area);
                let words = *ink == Ink::Words || *other_ink == Ink::Words;
                if words && shared.width > SLACK && shared.height > SLACK {
                    pairs.push((*node, *other));
                }
            }
        }
        pairs
    }

    /// Collects in drawing order the texts, icons and opaque surfaces below `id` with their areas.
    fn ink(&self, id: NodeId, parent: &Frame, inked: &mut Vec<(NodeId, Ink, PixelRect)>) {
        let node = &self.nodes[id];
        let Some((area, frame)) = parent.place(node) else {
            return;
        };
        let relative = frame.scale / self.nodes[self.root].scale;
        let opaque = |colour: Colour| colour.a == 255 && frame.opacity >= 1.0;
        let drawn = match node.kind {
            NodeKind::Text(text) => Some((
                Ink::Words,
                PixelRect {
                    x: area.x.round(),
                    y: area.y.round(),
                    width: text.size.0 as f32 * relative,
                    height: text.size.1 as f32 * relative,
                },
            )),
            NodeKind::Icon(_) => Some((Ink::Icon, area)),
            NodeKind::Rect(colour) if opaque(colour) => Some((Ink::Cover, area)),
            NodeKind::Shape(ShapeNode {
                shape: Shape::Fill,
                tint,
                ..
            }) if opaque(tint) => Some((Ink::Cover, area)),
            _ => None,
        };
        if let Some((ink, area)) = drawn {
            let area = frame.clip.map_or(area, |clip| clip.intersect(&area));
            if !area.is_empty() {
                inked.push((id, ink, area));
            }
        }
        for &child in &node.children {
            self.ink(child, &frame, inked);
        }
    }
}

/// What `Scene::ink` finds.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ink {
    Words,
    Icon,
    Cover,
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}

/// Where a node lands on the screen: position and scale in pixels, opacity and clip from its parents.
struct Frame {
    x: f32,
    y: f32,
    scale: f32,
    opacity: f32,
    clip: Option<PixelRect>,
}

impl Frame {
    /// The area of `node` in this frame, in pixels, and the frame of the node and its children;
    /// none when it is hidden, transparent or clipped away.
    fn place(&self, node: &Node) -> Option<(PixelRect, Frame)> {
        let opacity = self.opacity * node.opacity;
        if !node.visible || opacity <= 0.0 {
            return None;
        }
        let scale = self.scale * node.scale;
        // Scaling keeps the origin point in place.
        let x = self.x + self.scale * (node.x + node.origin.0 * node.width * (1.0 - node.scale));
        let y = self.y + self.scale * (node.y + node.origin.1 * node.height * (1.0 - node.scale));
        let area = PixelRect {
            x,
            y,
            width: node.width * scale,
            height: node.height * scale,
        };
        let clip = match node.clip {
            true => Some(self.clip.map_or(area, |clip| clip.intersect(&area))),
            false => self.clip,
        };
        if clip.is_some_and(|clip| clip.is_empty()) {
            return None;
        }
        let frame = Frame {
            x,
            y,
            scale,
            opacity,
            clip,
        };
        Some((area, frame))
    }
}

/// One node: position relative to the parent, size, scale, opacity, clip, and what it shows.
pub struct Node {
    parent: Option<NodeId>,
    children: Vec<NodeId>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Also scales the children.
    pub scale: f32,
    /// The point that scaling keeps in place, as a fraction of the size: (0.5, 0.5) is the centre.
    pub origin: (f32, f32),
    pub opacity: f32,
    /// Nothing of the node and its children shows outside its rectangle.
    pub clip: bool,
    pub visible: bool,
    pub kind: NodeKind,
}

impl Node {
    fn new(parent: Option<NodeId>, kind: NodeKind) -> Node {
        Node {
            parent,
            children: Vec::new(),
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            scale: 1.0,
            origin: (0.5, 0.5),
            opacity: 1.0,
            clip: false,
            visible: true,
            kind,
        }
    }

    pub fn parent(&self) -> Option<NodeId> {
        self.parent
    }

    /// In drawing order.
    pub fn children(&self) -> &[NodeId] {
        &self.children
    }

    /// The fill of a rectangle or the tint of a textured node; a group has none.
    pub fn colour(&self) -> Option<Colour> {
        match self.kind {
            NodeKind::Group => None,
            NodeKind::Rect(colour) | NodeKind::Fade(colour) => Some(colour),
            NodeKind::Image(ImageNode { tint, .. })
            | NodeKind::NinePatch(NinePatchNode { tint, .. })
            | NodeKind::Shape(ShapeNode { tint, .. })
            | NodeKind::Icon(IconNode { tint, .. })
            | NodeKind::Text(TextNode { tint, .. }) => Some(tint),
        }
    }

    /// Sets the fill of a rectangle or the tint of a textured node; a group ignores it.
    pub fn set_colour(&mut self, colour: Colour) {
        match &mut self.kind {
            NodeKind::Group => {}
            NodeKind::Rect(fill) | NodeKind::Fade(fill) => *fill = colour,
            NodeKind::Image(ImageNode { tint, .. })
            | NodeKind::NinePatch(NinePatchNode { tint, .. })
            | NodeKind::Shape(ShapeNode { tint, .. })
            | NodeKind::Icon(IconNode { tint, .. })
            | NodeKind::Text(TextNode { tint, .. }) => *tint = colour,
        }
    }

    /// The value of an animated property; a colour as red, green, blue and alpha.
    pub(crate) fn value(&self, property: Property) -> [f32; 4] {
        match property {
            Property::X => [self.x, 0.0, 0.0, 0.0],
            Property::Y => [self.y, 0.0, 0.0, 0.0],
            Property::Scale => [self.scale, 0.0, 0.0, 0.0],
            Property::Opacity => [self.opacity, 0.0, 0.0, 0.0],
            Property::Colour => {
                let colour = self.colour().unwrap_or_default();
                [colour.r, colour.g, colour.b, colour.a].map(f32::from)
            }
        }
    }

    /// Sets an animated property; curves that overshoot cannot push opacity or colour out of range.
    pub(crate) fn set_value(&mut self, property: Property, value: [f32; 4]) {
        match property {
            Property::X => self.x = value[0],
            Property::Y => self.y = value[0],
            Property::Scale => self.scale = value[0],
            Property::Opacity => self.opacity = value[0].clamp(0.0, 1.0),
            Property::Colour => {
                let [r, g, b, a] = value.map(|channel| channel.round().clamp(0.0, 255.0) as u8);
                self.set_colour(Colour::rgba(r, g, b, a));
            }
        }
    }
}

/// What a node shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NodeKind {
    Group,
    Image(ImageNode),
    NinePatch(NinePatchNode),
    Shape(ShapeNode),
    Icon(IconNode),
    /// A colour fading in from nothing at the top to full at the bottom.
    Fade(Colour),
    Text(TextNode),
    Rect(Colour),
}

impl NodeKind {
    /// A rounded rectangle filled with `colour`; `ShapeNode::PILL` makes a pill or disc.
    pub fn plate(colour: Colour, radius: f32) -> NodeKind {
        NodeKind::Shape(ShapeNode {
            shape: Shape::Fill,
            radius,
            tint: colour,
        })
    }

    /// A line of `width` along the inside of a rounded rectangle's edge.
    pub fn ring(colour: Colour, width: f32, radius: f32) -> NodeKind {
        NodeKind::Shape(ShapeNode {
            shape: Shape::Ring(width),
            radius,
            tint: colour,
        })
    }

    /// An icon tinted with `colour`.
    pub fn icon(icon: Icon, colour: Colour) -> NodeKind {
        NodeKind::Icon(IconNode { icon, tint: colour })
    }
}

/// A rounded rectangle, ring or glow of `arl_media::Shape` (widths in units) stretched to the node's
/// rectangle; a glow's rectangle includes its spread. The texture is made at the root's scale when the
/// node is first drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapeNode {
    pub shape: Shape,
    /// The corner radius in units; `PILL` is half the shorter side.
    pub radius: f32,
    pub tint: Colour,
}

impl ShapeNode {
    /// Pills, discs and circles.
    pub const PILL: f32 = f32::INFINITY;
}

/// An icon of the atlases stretched to the node's rectangle, from the atlas of the node's height at the
/// root's scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IconNode {
    pub icon: Icon,
    pub tint: Colour,
}

/// A texture or part of one, stretched to the node's rectangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageNode {
    pub texture: TextureId,
    pub source: PixelRect,
    pub tint: Colour,
}

/// A texture stretched in nine parts: the corners keep their size, edges and centre stretch.
///
/// The texture is made at the root's scale, so the corners grow only with the scales below the root.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NinePatchNode {
    pub texture: TextureId,
    pub source: PixelRect,
    /// Left, top, right, bottom, in texture pixels.
    pub insets: [f32; 4],
    pub tint: Colour,
}

impl NinePatchNode {
    /// Draws the nine parts into `area`; `scale` is the scale below the root's.
    fn draw(&self, area: PixelRect, scale: f32, opacity: f32, display: &mut dyn Display) {
        let [left, top, right, bottom] = self.insets;
        // Screen pixels per texture pixel at the corners. Opposite corners shrink together where the
        // area is smaller than both (`min` drops the NaN of 0 / 0).
        let across = scale * (area.width / ((left + right) * scale)).min(1.0);
        let down = scale * (area.height / ((top + bottom) * scale)).min(1.0);
        // On whole pixels, so neighbouring parts meet without a seam.
        let targets_x = [
            area.x,
            area.x + left * across,
            area.x + area.width - right * across,
            area.x + area.width,
        ]
        .map(f32::round);
        let targets_y = [
            area.y,
            area.y + top * down,
            area.y + area.height - bottom * down,
            area.y + area.height,
        ]
        .map(f32::round);
        let source = self.source;
        let sources_x = [
            source.x,
            source.x + left,
            source.x + source.width - right,
            source.x + source.width,
        ];
        let sources_y = [
            source.y,
            source.y + top,
            source.y + source.height - bottom,
            source.y + source.height,
        ];
        for row in 0..3 {
            for column in 0..3 {
                let quad = Quad {
                    texture: self.texture,
                    source: PixelRect {
                        x: sources_x[column],
                        y: sources_y[row],
                        width: sources_x[column + 1] - sources_x[column],
                        height: sources_y[row + 1] - sources_y[row],
                    },
                    target: PixelRect {
                        x: targets_x[column],
                        y: targets_y[row],
                        width: targets_x[column + 1] - targets_x[column],
                        height: targets_y[row + 1] - targets_y[row],
                    },
                    opacity,
                    tint: self.tint,
                };
                if !quad.source.is_empty() && !quad.target.is_empty() {
                    display.draw(&quad);
                }
            }
        }
    }
}

/// Text rasterised at the root's scale; one texture per node.
///
/// It is drawn at its pixel size from the node's position; the node's size serves layout, scale origin and clip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextNode {
    pub texture: TextureId,
    /// Of the texture, in pixels.
    pub size: (u32, u32),
    pub tint: Colour,
}

/// A property of a node that can be animated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Property {
    X,
    Y,
    Scale,
    Opacity,
    /// The fill of a rectangle or the tint of a textured node.
    Colour,
}

#[cfg(test)]
mod tests;
