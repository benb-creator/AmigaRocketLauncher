use super::*;
use crate::texture::Sprites;
use crate::{DrawCall, HeadlessDisplay, HeadlessProbe};

fn rect(x: f32, y: f32, width: f32, height: f32) -> PixelRect {
    PixelRect {
        x,
        y,
        width,
        height,
    }
}

fn image(texture: u32) -> NodeKind {
    NodeKind::Image(ImageNode {
        texture: TextureId(texture),
        source: rect(0.0, 0.0, 10.0, 10.0),
        tint: Colour::WHITE,
    })
}

/// Places a node in parent units.
fn place(scene: &mut Scene, node: NodeId, area: PixelRect) {
    let node = scene.node(node);
    node.x = area.x;
    node.y = area.y;
    node.width = area.width;
    node.height = area.height;
}

fn draw(scene: &mut Scene) -> HeadlessProbe {
    let mut display = HeadlessDisplay::new(1920, 1080);
    let probe = display.probe();
    scene.draw(&mut display, &mut Sprites::new());
    probe
}

fn textures(probe: &HeadlessProbe) -> Vec<u32> {
    probe.quads().iter().map(|quad| quad.texture.0).collect()
}

fn assert_near(actual: PixelRect, expected: PixelRect) {
    let pairs = [
        (actual.x, expected.x),
        (actual.y, expected.y),
        (actual.width, expected.width),
        (actual.height, expected.height),
    ];
    assert!(
        pairs.iter().all(|(a, e)| (a - e).abs() < 1e-3),
        "{actual:?} is not {expected:?}"
    );
}

#[test]
fn draws_parents_before_children_and_children_in_order() {
    let mut scene = Scene::new();
    let root = scene.root();
    let first = scene.add(root, image(1));
    scene.add(first, image(2));
    scene.add(first, image(3));
    scene.add(root, image(4));
    assert_eq!(textures(&draw(&mut scene)), vec![1, 2, 3, 4]);

    scene.set_parent(first, root);
    assert_eq!(textures(&draw(&mut scene)), vec![4, 1, 2, 3]);
}

#[test]
fn transform_and_opacity_pass_down_the_tree() {
    let mut scene = Scene::new();
    let root = scene.root();
    scene.node(root).scale = 0.5;
    let group = scene.add(root, NodeKind::Group);
    place(&mut scene, group, rect(100.0, 50.0, 200.0, 100.0));
    let node = scene.node(group);
    node.scale = 2.0;
    node.opacity = 0.5;
    let child = scene.add(group, image(1));
    place(&mut scene, child, rect(10.0, 20.0, 30.0, 40.0));
    let node = scene.node(child);
    node.opacity = 0.5;
    node.scale = 3.0;
    node.origin = (0.0, 0.0);

    let quads = draw(&mut scene).quads();
    // The group grows about its centre (200, 100) to 0, 0 – 400, 200 in units: 0, 0 – 200, 100 in pixels.
    // The child at (10, 20) of the group is at (20, 40) in units; it grows from its top left corner.
    assert_near(quads[0].target, rect(10.0, 20.0, 90.0, 120.0));
    assert!((quads[0].opacity - 0.25).abs() < 1e-6);
}

#[test]
fn rectangles_fade_by_alpha() {
    let mut scene = Scene::new();
    let root = scene.root();
    let fill = scene.add(root, NodeKind::Rect(Colour::rgba(10, 20, 30, 200)));
    place(&mut scene, fill, rect(0.0, 0.0, 10.0, 10.0));
    scene.node(fill).opacity = 0.5;
    assert_eq!(
        draw(&mut scene).drawn(),
        vec![DrawCall::Fill(
            rect(0.0, 0.0, 10.0, 10.0),
            Colour::rgba(10, 20, 30, 100)
        )]
    );
}

#[test]
fn clip_applies_to_the_subtree_and_nests() {
    let mut scene = Scene::new();
    let root = scene.root();
    let outer = scene.add(root, NodeKind::Group);
    place(&mut scene, outer, rect(0.0, 0.0, 100.0, 100.0));
    scene.node(outer).clip = true;
    let inside = scene.add(outer, image(1));
    place(&mut scene, inside, rect(50.0, 50.0, 100.0, 100.0));
    let inner = scene.add(outer, NodeKind::Group);
    place(&mut scene, inner, rect(80.0, 80.0, 100.0, 100.0));
    scene.node(inner).clip = true;
    scene.add(inner, image(2));
    // Outside the outer clip: the whole subtree is left out.
    let away = scene.add(outer, NodeKind::Group);
    place(&mut scene, away, rect(200.0, 0.0, 10.0, 10.0));
    scene.node(away).clip = true;
    scene.add(away, image(3));
    scene.add(root, image(4));

    let calls = draw(&mut scene).drawn();
    let quad = |index: usize| match calls[index] {
        DrawCall::Quad(quad) => quad.texture.0,
        _ => 0,
    };
    let outer_clip = Some(rect(0.0, 0.0, 100.0, 100.0));
    assert_eq!(calls[0], DrawCall::Clip(outer_clip));
    assert_eq!(quad(1), 1);
    assert_eq!(calls[2], DrawCall::Clip(Some(rect(80.0, 80.0, 20.0, 20.0))));
    assert_eq!(quad(3), 2);
    assert_eq!(calls[4], DrawCall::Clip(outer_clip));
    assert_eq!(calls[5], DrawCall::Clip(None));
    assert_eq!(quad(6), 4);
    assert_eq!(calls.len(), 7);
}

#[test]
fn hidden_and_transparent_subtrees_are_left_out() {
    let mut scene = Scene::new();
    let root = scene.root();
    let hidden = scene.add(root, image(1));
    scene.add(hidden, image(2));
    scene.node(hidden).visible = false;
    let transparent = scene.add(root, NodeKind::Group);
    scene.add(transparent, image(3));
    scene.node(transparent).opacity = 0.0;
    scene.add(root, image(4));
    assert_eq!(textures(&draw(&mut scene)), vec![4]);
}

#[test]
fn nine_parts_cover_the_area_with_corners_at_texture_size() {
    let mut scene = Scene::new();
    let root = scene.root();
    scene.node(root).scale = 0.5;
    let patch = scene.add(
        root,
        NodeKind::NinePatch(NinePatchNode {
            texture: TextureId(1),
            source: rect(0.0, 0.0, 30.0, 30.0),
            insets: [10.0, 10.0, 10.0, 10.0],
            tint: Colour::WHITE,
        }),
    );
    place(&mut scene, patch, rect(0.0, 0.0, 200.0, 100.0));
    let quads = draw(&mut scene).quads();
    assert_eq!(quads.len(), 9);
    assert_near(quads[0].target, rect(0.0, 0.0, 10.0, 10.0));
    assert_near(quads[0].source, rect(0.0, 0.0, 10.0, 10.0));
    assert_near(quads[4].target, rect(10.0, 10.0, 80.0, 30.0));
    assert_near(quads[4].source, rect(10.0, 10.0, 10.0, 10.0));
    assert_near(quads[8].target, rect(90.0, 40.0, 10.0, 10.0));
    let covered: f32 = quads.iter().map(|q| q.target.width * q.target.height).sum();
    assert!((covered - 100.0 * 50.0).abs() < 1e-2);

    // Scaled below the root, the corners grow; smaller than its corners, the patch shrinks them.
    scene.node(patch).scale = 2.0;
    scene.node(patch).origin = (0.0, 0.0);
    assert_near(
        draw(&mut scene).quads()[0].target,
        rect(0.0, 0.0, 20.0, 20.0),
    );
    scene.node(patch).scale = 1.0;
    scene.node(patch).width = 20.0;
    let quads = draw(&mut scene).quads();
    assert_eq!(quads.len(), 6);
    assert_near(quads[0].target, rect(0.0, 0.0, 5.0, 10.0));
}

#[test]
fn text_keeps_its_pixel_size_on_whole_pixels() {
    let mut scene = Scene::new();
    let root = scene.root();
    scene.node(root).scale = 720.0 / 1080.0;
    let text = scene.add(
        root,
        NodeKind::Text(TextNode {
            texture: TextureId(1),
            size: (120, 21),
            tint: Colour::WHITE,
        }),
    );
    place(&mut scene, text, rect(100.0, 100.0, 180.0, 32.0));
    let quad = draw(&mut scene).quads()[0];
    assert_near(quad.target, rect(67.0, 67.0, 120.0, 21.0));
    assert_near(quad.source, rect(0.0, 0.0, 120.0, 21.0));
}

#[test]
fn remove_takes_the_children_along() {
    let mut scene = Scene::new();
    let root = scene.root();
    let parent = scene.add(root, image(1));
    let child = scene.add(parent, image(2));
    let other = scene.add(root, image(3));
    draw(&mut scene);
    assert!(!scene.dirty());

    scene.remove(parent);
    assert!(scene.dirty());
    assert!(scene.get(parent).is_none() && scene.get(child).is_none());
    assert_eq!(scene.get(root).unwrap().children(), &[other]);
    scene.remove(parent);
    assert_eq!(textures(&draw(&mut scene)), vec![3]);
}

#[test]
#[should_panic]
fn a_node_cannot_move_below_itself() {
    let mut scene = Scene::new();
    let root = scene.root();
    let parent = scene.add(root, NodeKind::Group);
    let child = scene.add(parent, NodeKind::Group);
    scene.set_parent(parent, child);
}

#[test]
fn colour_is_fill_or_tint() {
    let mut scene = Scene::new();
    let root = scene.root();
    let fill = scene.add(root, NodeKind::Rect(Colour::BLACK));
    let picture = scene.add(root, image(1));
    let red = Colour::rgba(255, 0, 0, 255);
    scene.node(fill).set_colour(red);
    scene.node(picture).set_colour(red);
    assert_eq!(scene.get(fill).unwrap().colour(), Some(red));
    assert_eq!(scene.get(picture).unwrap().colour(), Some(red));
    assert_eq!(scene.get(root).unwrap().colour(), None);
}
