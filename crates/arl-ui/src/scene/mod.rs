// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

//! The retained scene graph: nodes in an arena, drawn depth-first when something changed.

use arl_media::Colour;
use slotmap::SlotMap;

use crate::{Display, PixelRect, Sampling, TextureId};

slotmap::new_key_type! {
    /// A node of the scene.
    pub struct NodeId;
}

/// All nodes; units are those of `ux.md` 1.3 (1080 high), scaled once at the root.
pub struct Scene {
    nodes: SlotMap<NodeId, Node>,
    root: NodeId,
    dirty: bool,
}

impl Scene {
    /// A scene with an empty root group.
    pub fn new() -> Scene {
        let mut nodes = SlotMap::with_key();
        let root = nodes.insert(Node {
            parent: None,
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
            kind: NodeKind::Group,
        });
        Scene { nodes, root, dirty: true }
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    /// True if a node changed since the last `draw()`.
    pub fn dirty(&self) -> bool {
        self.dirty
    }

    pub fn add(&mut self, parent: NodeId, kind: NodeKind) -> NodeId {
        todo!()
    }

    /// Removes the node with its children.
    pub fn remove(&mut self, node: NodeId) {
        todo!()
    }

    /// Marks the scene dirty.
    pub fn node(&mut self, node: NodeId) -> &mut Node {
        todo!()
    }

    pub fn draw(&mut self, display: &mut dyn Display) {
        todo!()
    }
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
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
    pub scale: f32,
    /// The point that scaling keeps in place, as a fraction of the size: (0.5, 0.5) is the centre.
    pub origin: (f32, f32),
    pub opacity: f32,
    /// Clips the children to the node's rectangle.
    pub clip: bool,
    pub visible: bool,
    pub kind: NodeKind,
}

/// What a node shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NodeKind {
    Group,
    Image(ImageNode),
    NinePatch(NinePatchNode),
    Text(TextNode),
    Rect(Colour),
}

/// A texture or part of one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageNode {
    pub texture: TextureId,
    pub source: PixelRect,
    pub tint: Colour,
    pub sampling: Sampling,
}

/// A texture stretched in nine parts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NinePatchNode {
    pub texture: TextureId,
    /// Left, top, right, bottom, in texture pixels.
    pub insets: [f32; 4],
    pub tint: Colour,
}

/// Rasterised text; one texture per node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextNode {
    pub texture: TextureId,
}

/// A property of a node that can be animated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Property {
    X,
    Y,
    Scale,
    Opacity,
    Colour,
}
