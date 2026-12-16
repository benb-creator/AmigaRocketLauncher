use std::cell::Cell;
use std::rc::Rc;

use super::*;
use crate::texture::Sprites;
use crate::{HeadlessDisplay, NodeKind};

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn scene_with_node() -> (Scene, NodeId) {
    let mut scene = Scene::new();
    let root = scene.root();
    let node = scene.add(root, NodeKind::Rect(Colour::BLACK));
    (scene, node)
}

fn x(scene: &Scene, node: NodeId) -> f32 {
    scene.get(node).unwrap().x
}

#[test]
fn a_retargeted_tween_continues_from_the_current_value() {
    let (mut scene, node) = scene_with_node();
    let mut animator = Animator::new();
    let start = Instant::now();
    // `Backdrop` is linear over 500 ms.
    animator.animate(node, Target::X(100.0), Animation::Backdrop);
    animator.advance(start, &mut scene);
    animator.advance(start + ms(250), &mut scene);
    assert!((x(&scene, node) - 50.0).abs() < 1e-3);

    animator.animate(node, Target::X(0.0), Animation::Backdrop);
    animator.advance(start + ms(250), &mut scene);
    assert!((x(&scene, node) - 50.0).abs() < 1e-3);
    animator.advance(start + ms(500), &mut scene);
    assert!((x(&scene, node) - 25.0).abs() < 1e-3);
    animator.advance(start + ms(750), &mut scene);
    assert_eq!(x(&scene, node), 0.0);
    assert_eq!(animator.wait(start + ms(750)), None);
}

#[test]
fn reduced_motion_has_no_movement() {
    let (mut scene, node) = scene_with_node();
    let mut animator = Animator::new();
    animator.set_motion(Motion::Reduced);
    assert!(!animator.profile().moves());
    let start = Instant::now();
    animator.play(
        Timeline::new()
            .tween(node, Target::X(100.0), Animation::GridScroll)
            .tween(node, Target::Y(50.0), Animation::CategoryIn)
            .tween(node, Target::Scale(1.1), Animation::Focus)
            .tween(node, Target::Opacity(0.0), Animation::CategoryOut),
    );
    animator.advance(start, &mut scene);
    let placed = scene.get(node).unwrap();
    assert_eq!((placed.x, placed.y, placed.scale), (100.0, 50.0, 1.1));
    assert_eq!(placed.opacity, 1.0);
    animator.advance(start + ms(60), &mut scene);
    assert!((scene.get(node).unwrap().opacity - 0.5).abs() < 1e-3);
    animator.advance(start + ms(120), &mut scene);
    assert_eq!(scene.get(node).unwrap().opacity, 0.0);

    for animation in [
        Animation::DetailsCover,
        Animation::PanelOpen,
        Animation::LaunchTitleIn,
    ] {
        for property in [Property::X, Property::Y, Property::Scale] {
            assert_eq!(
                ReducedMotion.timing(animation, property).duration,
                Duration::ZERO
            );
        }
        let fade = ReducedMotion.timing(animation, Property::Opacity);
        assert_eq!(
            (fade.delay, fade.duration, fade.curve),
            (Duration::ZERO, ms(120), Curve::LINEAR)
        );
    }
}

#[test]
fn full_motion_follows_the_table() {
    let (mut scene, node) = scene_with_node();
    let mut animator = Animator::new();
    assert!(animator.profile().moves());
    scene.node(node).opacity = 0.0;
    let start = Instant::now();
    // `CategoryIn` starts 120 ms into its row and runs 250 ms.
    animator.animate(node, Target::Opacity(1.0), Animation::CategoryIn);
    assert_eq!(animator.wait(start), Some(Duration::ZERO));
    animator.advance(start, &mut scene);
    assert_eq!(animator.wait(start), Some(ms(120)));
    animator.advance(start + ms(120), &mut scene);
    assert_eq!(scene.get(node).unwrap().opacity, 0.0);
    animator.advance(start + ms(245), &mut scene);
    let opacity = scene.get(node).unwrap().opacity;
    assert!(opacity > 0.5 && opacity < 1.0);
    animator.advance(start + ms(370), &mut scene);
    assert_eq!(scene.get(node).unwrap().opacity, 1.0);
}

#[test]
fn then_starts_after_the_previous_tweens() {
    let (mut scene, node) = scene_with_node();
    let mut animator = Animator::new();
    let start = Instant::now();
    animator.play(
        Timeline::new()
            .tween(node, Target::Scale(0.97), Animation::PressDown)
            .then()
            .tween(node, Target::Scale(1.0), Animation::PressUp),
    );
    animator.advance(start, &mut scene);
    assert_eq!(scene.get(node).unwrap().scale, 1.0);
    animator.advance(start + ms(40), &mut scene);
    assert!(scene.get(node).unwrap().scale < 1.0);
    animator.advance(start + ms(80), &mut scene);
    assert!((scene.get(node).unwrap().scale - 0.97).abs() < 1e-6);
    animator.advance(start + ms(140), &mut scene);
    let scale = scene.get(node).unwrap().scale;
    assert!(scale > 0.97 && scale < 1.0);
    animator.advance(start + ms(200), &mut scene);
    assert_eq!(scene.get(node).unwrap().scale, 1.0);
}

#[test]
fn the_end_action_waits_for_tweens_and_pauses() {
    let (mut scene, node) = scene_with_node();
    let mut animator = Animator::new();
    let start = Instant::now();
    animator.play(
        Timeline::new()
            .tween(node, Target::Opacity(0.0), Animation::ToastOut)
            .then()
            .pause(ms(1000))
            .on_end(move |scene| scene.remove(node)),
    );
    animator.advance(start, &mut scene);
    animator.advance(start + ms(150), &mut scene);
    assert!(scene.get(node).is_some());
    assert_eq!(animator.wait(start + ms(150)), Some(ms(1000)));
    animator.advance(start + ms(1150), &mut scene);
    assert!(scene.get(node).is_none());
    assert_eq!(animator.wait(start + ms(1150)), None);
}

#[test]
fn a_replaced_timeline_still_ends() {
    let (mut scene, node) = scene_with_node();
    let mut animator = Animator::new();
    let ended = Rc::new(Cell::new(false));
    let start = Instant::now();
    let flag = ended.clone();
    animator.play(
        Timeline::new()
            .tween(node, Target::X(100.0), Animation::GridScroll)
            .on_end(move |_| flag.set(true)),
    );
    animator.advance(start, &mut scene);
    animator.animate(node, Target::X(0.0), Animation::TileMoved);
    animator.advance(start + ms(100), &mut scene);
    assert!(!ended.get());
    animator.advance(start + ms(300), &mut scene);
    assert!(ended.get());
}

#[test]
fn colours_blend_per_channel() {
    let (mut scene, node) = scene_with_node();
    let mut animator = Animator::new();
    let start = Instant::now();
    animator.animate(
        node,
        Target::Colour(Colour::rgba(200, 100, 0, 255)),
        Animation::Backdrop,
    );
    animator.advance(start, &mut scene);
    animator.advance(start + ms(250), &mut scene);
    assert_eq!(
        scene.get(node).unwrap().colour(),
        Some(Colour::rgba(100, 50, 0, 255))
    );
}

#[test]
fn tweens_of_removed_nodes_end() {
    let (mut scene, node) = scene_with_node();
    let mut animator = Animator::new();
    let start = Instant::now();
    animator.animate(node, Target::X(10.0), Animation::GridScroll);
    scene.remove(node);
    animator.advance(start, &mut scene);
    assert_eq!(animator.wait(start), None);
}

#[test]
fn stop_keeps_the_current_value() {
    let (mut scene, node) = scene_with_node();
    let mut animator = Animator::new();
    let start = Instant::now();
    animator.animate(node, Target::X(100.0), Animation::Backdrop);
    animator.advance(start, &mut scene);
    animator.advance(start + ms(250), &mut scene);
    animator.stop(node);
    animator.advance(start + ms(500), &mut scene);
    assert!((x(&scene, node) - 50.0).abs() < 1e-3);
}

#[test]
fn a_waiting_tween_leaves_the_scene_clean() {
    let (mut scene, node) = scene_with_node();
    let mut animator = Animator::new();
    let start = Instant::now();
    animator.animate(node, Target::Opacity(0.5), Animation::LaunchTitleIn);
    animator.advance(start, &mut scene);
    scene.draw(&mut HeadlessDisplay::new(1920, 1080), &mut Sprites::new());
    animator.advance(start + ms(100), &mut scene);
    assert!(!scene.dirty());
    animator.advance(start + ms(350), &mut scene);
    assert!(scene.dirty());
}
