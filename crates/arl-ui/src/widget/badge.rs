//! The badge in a tile's corner for a game that is not on a drive here (`ux.md` 3, row "Tile"): a
//! cloud on a dark disc; while it downloads a progress ring with an arrow; red with "!" when the
//! download failed; the cloud struck through while its source can't be reached. When the download
//! ends, the ring fills and the badge pops and goes (`ux.md` 4, row 23). Disc 40, icon 28, ring of
//! radius 16 with `arrow-down` 20 (`icons/README.md` 6).

use std::collections::HashMap;

use arl_model::{Availability, Entry, GameChange, VariantChange};
use arl_observable::{Observable, Subscription};

use crate::anim::{Animation, Target, Timeline};
use crate::bind::{Frames, Watch};
use crate::text::Stage;
use crate::texture::Icon;
use crate::widget::button::{add_icon, add_plate, set_area};
use crate::widget::progress_ring::ProgressRing;
use crate::widget::tile::Tile;
use crate::{NodeId, NodeKind, Scene, ShapeNode, theme};

/// What a badge shows; a local game has none.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Cloud,
    /// The progress from 0 to 1.
    Download(f32),
    Failed,
    Offline,
}

impl Mark {
    pub fn of(availability: Availability) -> Option<Mark> {
        match availability {
            Availability::Local => None,
            Availability::Online { .. } => Some(Mark::Cloud),
            Availability::Downloading { progress, .. } => Some(Mark::Download(progress)),
            Availability::Failed(_) => Some(Mark::Failed),
            Availability::SourceOffline => Some(Mark::Offline),
        }
    }

    /// Whether `other` is drawn with the same shapes, so only the progress differs.
    fn looks_like(self, other: Mark) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }
}

/// The badge of one tile; the `Badges` of the grid's owner make and drop them.
pub struct Badge {
    entry: Entry,
    root: NodeId,
    disc: NodeId,
    /// The icon and ring on the disc; made again when the mark changes.
    shapes: NodeId,
    ring: Option<ProgressRing>,
    mark: Option<Mark>,
    frames: Frames,
    /// Marked when the availability of the game or copy changed.
    watch: Watch,
    _subscription: Subscription,
}

impl Badge {
    /// The diameter of the download ring: radius 16 to the middle of its line.
    const RING: f32 = 32.0 + theme::RING_WIDTH;
    /// The badge grows to this before it shrinks away.
    const POP: f32 = 1.3;

    /// A badge for `entry` in a tile's badge `slot`, or none while the entry is local.
    pub fn new(
        stage: &mut impl Stage,
        slot: NodeId,
        entry: &Entry,
        frames: &Frames,
    ) -> Option<Badge> {
        let mark = Mark::of(Self::availability(entry)?)?;
        let watch = Watch::new(frames);
        let subscription = match entry {
            Entry::Copy(_, variant) => watch.on_some(variant.changed(), |change| {
                matches!(change, VariantChange::Availability)
            }),
            _ => watch.on_some(entry.game()?.changed(), |change| {
                matches!(change, GameChange::Availability)
            }),
        };
        let scene = stage.scene();
        let root = scene.add(slot, NodeKind::Group);
        set_area(
            scene,
            root,
            [0.0, 0.0, theme::BADGE_SIZE, theme::BADGE_SIZE],
        );
        let area = [0.0, 0.0, theme::BADGE_SIZE, theme::BADGE_SIZE];
        let disc = add_plate(scene, root, theme::BADGE_FILL, area, ShapeNode::PILL);
        let shapes = scene.add(root, NodeKind::Group);
        let mut badge = Badge {
            entry: entry.clone(),
            root,
            disc,
            shapes,
            ring: None,
            mark: None,
            frames: frames.clone(),
            watch,
            _subscription: subscription,
        };
        badge.show(stage, Some(mark));
        Some(badge)
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    pub fn mark(&self) -> Option<Mark> {
        self.mark
    }

    /// The ring while the game downloads.
    pub fn ring(&self) -> Option<&ProgressRing> {
        self.ring.as_ref()
    }

    /// Follows the availability; false once the badge is gone from the scene.
    pub fn update(&mut self, stage: &mut impl Stage) -> bool {
        if self.watch.take()
            && let Some(availability) = Self::availability(&self.entry)
        {
            self.show(stage, Mark::of(availability));
        }
        if let Some(ring) = &mut self.ring {
            ring.update(stage);
        }
        stage.scene().get(self.root).is_some()
    }

    /// Takes the nodes out of the scene at once.
    pub fn remove(&self, scene: &mut Scene) {
        scene.remove(self.root);
    }

    /// The availability the badge shows: of the copy for a copy's tile, else of the game.
    fn availability(entry: &Entry) -> Option<Availability> {
        match entry {
            Entry::Copy(_, variant) => Some(variant.availability()),
            entry => entry.game().map(|game| game.availability()),
        }
    }

    fn show(&mut self, stage: &mut impl Stage, mark: Option<Mark>) {
        let before = std::mem::replace(&mut self.mark, mark);
        let Some(mark) = mark else {
            // A finished download fills its ring and pops; otherwise the badge just goes.
            match before {
                Some(Mark::Download(_)) => self.pop(stage),
                _ => self.remove(stage.scene()),
            }
            return;
        };
        if let (Mark::Download(progress), Some(ring)) = (mark, &mut self.ring) {
            ring.set_progress(stage, Some(progress));
        }
        if before.is_some_and(|before| before.looks_like(mark)) {
            return;
        }
        let scene = stage.scene();
        scene.remove(self.shapes);
        self.shapes = scene.add(self.root, NodeKind::Group);
        let disc = match mark {
            Mark::Failed => theme::ERROR,
            _ => theme::BADGE_FILL,
        };
        scene.node(self.disc).set_colour(disc);
        self.ring = None;
        if let Mark::Download(progress) = mark {
            let mut ring = ProgressRing::new(stage, self.shapes, Self::RING, &self.frames);
            let gap = (theme::BADGE_SIZE - Self::RING) / 2.0;
            let node = stage.scene().node(ring.root());
            (node.x, node.y) = (gap, gap);
            ring.set_progress(stage, Some(progress));
            self.ring = Some(ring);
        }
        let (icon, size) = match mark {
            Mark::Cloud => (Icon::Cloud, theme::ICON_SMALL),
            Mark::Offline => (Icon::CloudOff, theme::ICON_SMALL),
            Mark::Failed => (Icon::Exclamation, theme::ICON_SMALL),
            Mark::Download(_) => (Icon::ArrowDown, 20.0),
        };
        let at = (theme::BADGE_SIZE - size) / 2.0;
        add_icon(
            stage.scene(),
            self.shapes,
            icon,
            theme::TEXT,
            (at, at),
            size,
        );
    }

    /// The ring fills, the badge grows to 1.3 and shrinks to nothing; then its nodes go.
    fn pop(&mut self, stage: &mut impl Stage) {
        if let Some(ring) = &mut self.ring {
            ring.set_progress(stage, Some(1.0));
        }
        let root = self.root;
        stage.animator().play(
            Timeline::new()
                .tween(root, Target::Scale(Self::POP), Animation::BadgeGrow)
                .then()
                .tween(root, Target::Scale(0.0), Animation::BadgeShrink)
                .on_end(move |scene| scene.remove(root)),
        );
    }
}

/// The badges of a grid's tiles: one in the badge slot of each tile whose game or copy is not local.
pub struct Badges {
    frames: Frames,
    /// By the tile's badge slot.
    shown: HashMap<NodeId, Badge>,
}

impl Badges {
    pub fn new(frames: &Frames) -> Badges {
        Badges {
            frames: frames.clone(),
            shown: HashMap::new(),
        }
    }

    /// The badge in a tile, if it has one.
    pub fn of(&self, tile: &Tile) -> Option<&Badge> {
        self.shown.get(&tile.badge())
    }

    /// Gives the tiles of the grid, each with its entry, the badges they need; badges of tiles that
    /// went are forgotten (their nodes go with the tile). The owner calls it after the grid's update.
    pub fn update<'a>(
        &mut self,
        stage: &mut impl Stage,
        tiles: impl IntoIterator<Item = (&'a Tile, Entry)>,
    ) {
        let mut shown = HashMap::with_capacity(self.shown.len());
        for (tile, entry) in tiles {
            let slot = tile.badge();
            let id = entry.id();
            let badge = match self.shown.remove(&slot) {
                Some(badge) if badge.entry.id() == id => Some(badge),
                old => {
                    if let Some(old) = old {
                        old.remove(stage.scene());
                    }
                    Badge::new(stage, slot, &entry, &self.frames)
                }
            };
            if let Some(mut badge) = badge
                && badge.update(stage)
            {
                shown.insert(slot, badge);
            }
        }
        self.shown = shown;
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use arl_model::{DownloadFailure, DownloadPhase, Game, Library, Variant};
    use arl_observable::Turn;

    use super::*;
    use crate::texture::tests::Kit;
    use crate::widget::tile::{Face, TileLook};
    use crate::{ImageSource, ThumbSize};

    /// A tile with a game whose only copy is online, and the badges of it.
    struct Bench {
        kit: Kit,
        turn: Rc<Turn>,
        game: Rc<Game>,
        copy: Rc<Variant>,
        tile: Tile,
        badges: Badges,
    }

    impl Bench {
        fn new(name: &str) -> Bench {
            let mut kit = Kit::new(name, 1 << 20);
            let look = TileLook::new(ThumbSize::S240);
            let turn = Turn::new();
            let library = Library::new(&turn);
            let (game, copy) = crate::widget::download_button::tests::online_game(&library);
            turn.flush();
            let root = kit.scene.root();
            let face = Face::Cover(ImageSource::Generated {
                cover: arl_media::CoverFacts {
                    title: game.title(),
                    ..Default::default()
                },
                image: None,
            });
            let tile = Tile::new(&mut kit, root, root, look, face, None);
            let frames = kit.frames.clone();
            Bench {
                kit,
                turn,
                game,
                copy,
                tile,
                badges: Badges::new(&frames),
            }
        }

        fn set(&mut self, availability: Availability) {
            self.copy.set_availability(availability);
            self.turn.flush();
            self.update();
        }

        fn update(&mut self) {
            let entry = Entry::Game(self.game.clone());
            self.badges.update(&mut self.kit, [(&self.tile, entry)]);
        }

        fn badge(&self) -> Option<&Badge> {
            self.badges.of(&self.tile)
        }

        fn mark(&self) -> Option<Mark> {
            self.badge().and_then(Badge::mark)
        }

        fn finish(&mut self) {
            let start = Instant::now();
            self.kit.animator.advance(start, &mut self.kit.scene);
            (self.kit.animator).advance(start + Duration::from_secs(2), &mut self.kit.scene);
            self.update();
        }
    }

    #[test]
    fn each_state_of_an_online_game_has_its_badge() {
        let mut bench = Bench::new("t53-badges");
        bench.update();
        assert_eq!(bench.mark(), Some(Mark::Cloud), "online, not downloaded");
        let badge = bench.badge().unwrap();
        let slot = bench.kit.scene.get(bench.tile.badge()).unwrap();
        assert_eq!(slot.children(), [badge.root()], "in the tile's corner");
        let disc = bench.kit.scene.get(badge.disc).unwrap();
        assert_eq!(disc.colour(), Some(theme::BADGE_FILL));

        let downloading = |progress| Availability::Downloading {
            progress,
            phase: DownloadPhase::Downloading,
        };
        bench.set(downloading(0.42));
        assert_eq!(bench.mark(), Some(Mark::Download(0.42)), "downloading");
        bench.finish();
        let ring = bench.badge().unwrap().ring().unwrap();
        assert_eq!(ring.arc(), (0.0, 0.42), "the ring follows the progress");
        bench.set(downloading(0.6));
        bench.finish();
        assert_eq!(bench.badge().unwrap().ring().unwrap().arc(), (0.0, 0.6));

        bench.set(Availability::Failed(DownloadFailure::FileDamaged));
        assert_eq!(bench.mark(), Some(Mark::Failed), "failed");
        let badge = bench.badge().unwrap();
        assert!(badge.ring().is_none());
        let disc = bench.kit.scene.get(badge.disc).unwrap();
        assert_eq!(disc.colour(), Some(theme::ERROR), "red");

        bench.set(Availability::SourceOffline);
        assert_eq!(bench.mark(), Some(Mark::Offline), "source offline");
        let disc = bench.kit.scene.get(bench.badge().unwrap().disc).unwrap();
        assert_eq!(disc.colour(), Some(theme::BADGE_FILL));

        bench.set(Availability::Online { size: 1 << 20 });
        assert_eq!(bench.mark(), Some(Mark::Cloud));
        let root = bench.badge().unwrap().root();
        bench.set(Availability::Local);
        assert!(bench.badge().is_none(), "local: no badge");
        assert!(bench.kit.scene.get(root).is_none());
    }

    #[test]
    fn a_finished_download_pops_its_badge() {
        let mut bench = Bench::new("t53-badge-pop");
        bench.set(Availability::Downloading {
            progress: 0.9,
            phase: DownloadPhase::Adding,
        });
        bench.finish();
        let root = bench.badge().unwrap().root();
        bench.set(Availability::Local);
        // It stays while it pops: the ring fills and the badge grows first.
        let start = Instant::now();
        bench.kit.animator.advance(start, &mut bench.kit.scene);
        bench
            .kit
            .animator
            .advance(start + Duration::from_millis(190), &mut bench.kit.scene);
        bench.update();
        let badge = bench.badge().expect("popping");
        assert!(badge.ring().unwrap().arc().1 > 0.99);
        assert!(bench.kit.scene.get(root).unwrap().scale > 1.0);
        bench.finish();
        assert!(bench.badge().is_none());
        assert!(bench.kit.scene.get(root).is_none(), "gone after the pop");
        // A local game gets no badge again.
        bench.update();
        assert!(bench.badge().is_none());
    }
}
