//! The grid of tiles (`ux.md` 1.4 and 2.1). It is virtual: tiles exist for the visible rows and two
//! rows above and below. It addresses its list by index and holds the focus by `EntryId`, so
//! insertions and removals elsewhere do not move the focused tile.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use arl_model::EntryId;
use arl_observable::{List, ListChange, Subscriptions};

use super::tile::{Face, Tile, TileLook};
use super::{Direction, FocusMove, Handled, Widget};
use crate::anim::{Animation, Target, Timeline};
use crate::bind::{Frames, ListWatch, Watch};
use crate::text::Stage;
use crate::texture::ImagePriority;
use crate::theme::{GAP_X, HEIGHT, ROW_PITCH, TILE_HEIGHT, TILE_WIDTH};
use crate::{Action, NodeId, NodeKind, Ui, theme};

/// What a grid's tiles show of its items; the owner of the grid knows them.
pub trait Faces<T> {
    /// The id that holds the focus on an item through insertions and removals.
    fn id(&self, item: &T) -> EntryId;
    /// What the item's tile shows now.
    fn face(&self, item: &T) -> Face;
    /// Subscribes `watch` to the changes of the item's face; the tile keeps the subscriptions.
    fn watch(&self, _item: &T, _watch: &Watch) -> Subscriptions {
        Subscriptions::default()
    }
}

/// The tiles of a list in rows. The focused item is in the first or second visible row; the third
/// row peeks under the bottom fade.
pub struct Grid<T: Clone + 'static> {
    list: Rc<dyn List<T>>,
    changes: ListWatch<T>,
    faces: Box<dyn Faces<T>>,
    frames: Frames,
    look: TileLook,
    root: NodeId,
    /// The glows, behind all tiles and not clipped: they lie under the marquee.
    glows: NodeId,
    /// Clips the tiles `CLIP_ABOVE` above the first row, so scrolled rows vanish completely above.
    clip: NodeId,
    /// Holds the tiles and scrolls; one transform for the whole grid.
    content: NodeId,
    width: f32,
    /// The top of the first row on screen.
    first_row: f32,
    columns: usize,
    /// The first visible row.
    top: usize,
    focus: Option<Focus>,
    /// The grid has the screen's focus: only then the focused tile shows its focus look.
    active: bool,
    /// While a direction is held, focus moves are quicker and no new images load.
    held: bool,
    /// The tiles of the visible rows and two rows around, the visible rows first.
    slots: Vec<Slot>,
    /// Tiles of removed items while they fade out.
    leaving: Vec<Tile>,
}

/// The focused item and where it is in the list.
struct Focus {
    id: EntryId,
    at: usize,
}

/// A tile with the item it shows.
struct Slot {
    id: EntryId,
    at: usize,
    tile: Tile,
    /// Marked when the item's face changed.
    watch: Watch,
    _subscriptions: Subscriptions,
}

/// What one round of list changes did, for the tiles' animations.
#[derive(Default)]
struct Batch {
    added: HashSet<EntryId>,
    removed: HashSet<EntryId>,
    changed: HashSet<EntryId>,
    reset: bool,
    /// The tiles move by this in y while the content moves back, so they stay on screen.
    shift: f32,
}

/// How the content gets to its new place.
enum Scroll {
    Now,
    Slide,
    /// Out at once, then at the new place in again: a jump of more than three rows.
    Fade,
}

impl<T: Clone + 'static> Grid<T> {
    /// Tiles are clipped this far above the first row; rows scrolled out vanish completely above.
    const CLIP_ABOVE: f32 = 24.0;
    /// Rows a step of the focus may scroll; a farther target is reached by a jump.
    const SCROLL_ROWS: usize = 3;
    /// Rows on screen: two full ones and the one that peeks.
    const VISIBLE_ROWS: usize = 3;
    /// Rows above and below the visible ones that have tiles.
    const NEAR_ROWS: usize = 2;
    /// Rows a page moves: the full rows of a screen.
    const PAGE_ROWS: usize = 2;

    /// A grid of `list` in `parent`, as wide as `width` units, its first row at y `first_row`, with
    /// the focus on the first item.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        stage: &mut impl Stage,
        parent: NodeId,
        list: Rc<dyn List<T>>,
        faces: impl Faces<T> + 'static,
        frames: &Frames,
        width: f32,
        first_row: f32,
        look: TileLook,
    ) -> Grid<T> {
        let scene = stage.scene();
        let root = scene.add(parent, NodeKind::Group);
        let glows = scene.add(root, NodeKind::Group);
        let clip = scene.add(root, NodeKind::Group);
        let content = scene.add(clip, NodeKind::Group);
        let node = scene.node(clip);
        node.y = first_row - Self::CLIP_ABOVE;
        node.clip = true;
        let focus = list.get(0).map(|item| Focus {
            id: faces.id(&item),
            at: 0,
        });
        let mut grid = Grid {
            changes: ListWatch::new(&*list, frames),
            list,
            faces: Box::new(faces),
            frames: frames.clone(),
            look,
            root,
            glows,
            clip,
            content,
            width,
            first_row,
            columns: Self::columns_for(width),
            top: 0,
            focus,
            active: true,
            held: false,
            slots: Vec::new(),
            leaving: Vec::new(),
        };
        grid.scroll(stage, Scroll::Now);
        grid.set_width(stage, width);
        grid
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    /// The first visible row.
    pub fn top(&self) -> usize {
        self.top
    }

    /// The focused item; none in an empty grid.
    pub fn focused(&self) -> Option<T> {
        self.list.get(self.focus.as_ref()?.at)
    }

    pub fn focused_id(&self) -> Option<EntryId> {
        self.focus.as_ref().map(|focus| focus.id)
    }

    pub fn focused_index(&self) -> Option<usize> {
        self.focus.as_ref().map(|focus| focus.at)
    }

    /// The focused item's tile, e.g. for the cover that flies to the details page.
    pub fn focused_tile(&self) -> Option<&Tile> {
        let id = self.focused_id()?;
        self.slots
            .iter()
            .find(|slot| slot.id == id)
            .map(|slot| &slot.tile)
    }

    /// The tiles with the index of their item, the visible rows first.
    pub fn tiles(&self) -> impl Iterator<Item = (usize, &Tile)> {
        self.slots.iter().map(|slot| (slot.at, &slot.tile))
    }

    /// The index of an item in the list; a linear search.
    pub fn position(&self, id: EntryId) -> Option<usize> {
        self.list
            .snapshot()
            .iter()
            .position(|item| self.faces.id(item) == id)
    }

    /// Whether the grid has the screen's focus. Without it the focused tile looks like the others,
    /// and the grid remembers it.
    pub fn set_active(&mut self, stage: &mut impl Stage, active: bool) {
        if active != self.active {
            self.active = active;
            self.show_focus(stage);
        }
    }

    /// While a direction is held (`InputMapper::repeating`), focus moves take 90 ms and no new
    /// images load: tiles without a cached cover show the flat plate until the focus rests.
    pub fn set_held(&mut self, stage: &mut impl Stage, held: bool) {
        if held != self.held {
            self.held = held;
            for n in 0..self.slots.len() {
                let priority = self.priority(self.slots[n].at);
                self.slots[n].tile.load(stage, priority);
            }
        }
    }

    /// Lays out the tiles for a canvas `width` units wide; the focused row keeps its place.
    pub fn set_width(&mut self, stage: &mut impl Stage, width: f32) {
        let columns = Self::columns_for(width);
        let scene = stage.scene();
        let root = scene.node(self.root);
        (root.width, root.height) = (width, HEIGHT);
        let clip = scene.node(self.clip);
        (clip.width, clip.height) = (width, HEIGHT - self.clip_top());
        self.width = width;
        if columns != self.columns {
            let row = self
                .focus
                .as_ref()
                .map_or(0, |focus| focus.at / self.columns);
            let below = row.saturating_sub(self.top);
            self.columns = columns;
            let row = self.focus.as_ref().map_or(0, |focus| focus.at / columns);
            self.top = row.saturating_sub(below);
            self.scroll(stage, Scroll::Slide);
        }
        self.place(stage, &Batch::default());
    }

    /// Takes the look of another display scale or device.
    pub fn set_look(&mut self, stage: &mut impl Stage, look: TileLook) {
        self.look = look;
        for slot in &mut self.slots {
            slot.tile.set_look(stage, look);
        }
    }

    /// Moves the focus to the item at `index`. With `animate` the grid scrolls, or fades when the
    /// target is more than three rows away (`ux.md` 4, row 16); without, it is there at once.
    pub fn set_focus(&mut self, stage: &mut impl Stage, index: usize, animate: bool) {
        let Some(item) = self.list.get(index) else {
            return;
        };
        self.focus = Some(Focus {
            id: self.faces.id(&item),
            at: index,
        });
        let row = index / self.columns;
        // The focused row is the first or second visible row.
        let top = self.top.clamp(row.saturating_sub(1), row);
        let far = top.abs_diff(self.top) > Self::SCROLL_ROWS;
        let scrolled = top != self.top;
        self.top = top;
        match (animate, far) {
            (false, _) => self.scroll(stage, Scroll::Now),
            (true, true) => self.scroll(stage, Scroll::Fade),
            (true, false) if scrolled => self.scroll(stage, Scroll::Slide),
            (true, false) => {}
        }
        self.place(stage, &Batch::default());
    }

    /// Shifts the focused tile 8 units against an edge and back, for an edge move the owner does
    /// not use (`ux.md` 2.1: Right at the last column, Down at the last row).
    pub fn nudge(&self, stage: &mut impl Stage, direction: Direction) {
        if let Some(tile) = self.focused_tile() {
            tile.nudge(stage, direction);
        }
    }

    /// Moves the focus one step; at an edge nothing moves and the owner decides.
    pub fn focus(&mut self, direction: Direction, stage: &mut impl Stage) -> FocusMove {
        let Some(at) = self.focused_index() else {
            return FocusMove::Edge;
        };
        let (columns, last) = (self.columns, self.list.len().saturating_sub(1));
        let column = at % columns;
        let target = match direction {
            Direction::Left if column > 0 => at - 1,
            Direction::Right if column + 1 < columns && at < last => at + 1,
            Direction::Up if at >= columns => at - columns,
            // To the last item when the next row is shorter.
            Direction::Down if at / columns < last / columns => (at + columns).min(last),
            _ => return FocusMove::Edge,
        };
        self.set_focus(stage, target, true);
        FocusMove::Moved
    }

    /// Directions, pages (two rows), first and last item, the wheel (a row per notch) and pointing
    /// at a tile. Other actions are the owner's.
    pub fn act(&mut self, action: &Action, stage: &mut impl Stage) -> Handled {
        let direction = match action {
            Action::Up => Some(Direction::Up),
            Action::Down => Some(Direction::Down),
            Action::Left => Some(Direction::Left),
            Action::Right => Some(Direction::Right),
            _ => None,
        };
        if let Some(direction) = direction {
            return match self.focus(direction, stage) {
                FocusMove::Moved => Handled::Yes,
                FocusMove::Edge => Handled::No,
            };
        }
        let Some(at) = self.focused_index() else {
            return Handled::No;
        };
        let columns = self.columns;
        let last = self.list.len() - 1;
        let row = at / columns;
        let to_row = |row: usize| (row * columns + at % columns).min(last);
        let target = match *action {
            Action::PageUp => to_row(row.saturating_sub(Self::PAGE_ROWS)),
            Action::PageDown => to_row(row + Self::PAGE_ROWS),
            Action::Wheel(notches) if notches > 0 => to_row(row.saturating_sub(notches as usize)),
            Action::Wheel(notches) => to_row(row + notches.unsigned_abs() as usize),
            Action::First => 0,
            Action::Last => last,
            Action::Point(x, y) => match self.index_at(stage, x, y) {
                Some(index) => index,
                None => return Handled::No,
            },
            _ => return Handled::No,
        };
        if target == at {
            return Handled::No;
        }
        self.set_focus(stage, target, true);
        Handled::Yes
    }

    /// Applies the list's changes, keeping the focus on its item and the focused row where it is on
    /// screen; shows the images that are ready.
    pub fn update(&mut self, stage: &mut impl Stage) {
        let scene = stage.scene();
        self.leaving.retain(|tile| scene.get(tile.root()).is_some());
        let changes = self.changes.take();
        let batch = (!changes.is_empty()).then(|| self.apply(changes));
        if let Some(batch) = &batch {
            if batch.shift != 0.0 {
                for node in [self.glows, self.content] {
                    stage.scene().node(node).y -= batch.shift;
                }
                self.scroll(stage, Scroll::Slide);
            }
            self.place(stage, batch);
        }
        for slot in &mut self.slots {
            let changed = batch
                .as_ref()
                .is_some_and(|batch| batch.reset || batch.changed.contains(&slot.id));
            if (slot.watch.take() || changed)
                && let Some(item) = self.list.get(slot.at)
            {
                slot.tile.set_face(stage, self.faces.face(&item));
            }
            slot.tile.update(stage);
        }
    }

    /// Follows the focused item through the changes, or gives the focus to its nearest neighbour
    /// when it is gone; returns what happened.
    fn apply(&mut self, changes: Vec<ListChange<T>>) -> Batch {
        let mut batch = Batch::default();
        let old_row = self
            .focus
            .as_ref()
            .map_or(0, |focus| focus.at / self.columns);
        // The focused item was removed; it may come back in the same round, moved.
        let mut lost = false;
        for change in changes {
            match change {
                ListChange::Inserted { at, item } => {
                    let id = self.faces.id(&item);
                    if !batch.removed.remove(&id) {
                        batch.added.insert(id);
                    }
                    if let Some(focus) = &mut self.focus {
                        if lost && focus.id == id {
                            (focus.at, lost) = (at, false);
                        } else if at <= focus.at {
                            focus.at += 1;
                        }
                    }
                }
                ListChange::Removed { at, item } => {
                    let id = self.faces.id(&item);
                    if !batch.added.remove(&id) {
                        batch.removed.insert(id);
                    }
                    if let Some(focus) = &mut self.focus {
                        if at < focus.at {
                            focus.at -= 1;
                        } else if at == focus.at {
                            lost = true;
                        }
                    }
                }
                ListChange::Moved { from, to, item } => {
                    let id = self.faces.id(&item);
                    if let Some(focus) = &mut self.focus {
                        if !lost && focus.id == id {
                            focus.at = to;
                        } else {
                            focus.at -= usize::from(from < focus.at);
                            focus.at += usize::from(to <= focus.at);
                        }
                    }
                }
                ListChange::Changed { item, .. } => {
                    batch.changed.insert(self.faces.id(&item));
                }
                ListChange::Reset => batch.reset = true,
            }
        }
        if batch.reset {
            batch.added.clear();
            batch.removed.clear();
            if let Some(id) = self.focused_id() {
                match self.position(id) {
                    Some(at) => self.focus = Some(Focus { id, at }),
                    None => lost = true,
                }
            }
        }
        let len = self.list.len();
        let neighbour = match &self.focus {
            _ if len == 0 => None,
            Some(focus) if lost || focus.at >= len => Some(focus.at.min(len - 1)),
            Some(focus) => Some(focus.at),
            None => Some(0),
        };
        self.focus = neighbour.and_then(|at| {
            let item = self.list.get(at)?;
            Some(Focus {
                id: self.faces.id(&item),
                at,
            })
        });
        // The focused row stays where it is on screen.
        let row = self
            .focus
            .as_ref()
            .map_or(0, |focus| focus.at / self.columns);
        let top = (self.top + row).saturating_sub(old_row);
        let top = top.clamp(row.saturating_sub(1), row);
        batch.shift = (top as f32 - self.top as f32) * ROW_PITCH;
        self.top = top;
        batch
    }

    /// Makes, keeps and removes tiles so that exactly the rows around the visible ones have tiles,
    /// each at its place, and the focused one with its look.
    fn place(&mut self, stage: &mut impl Stage, batch: &Batch) {
        let (len, columns) = (self.list.len(), self.columns);
        let rows = len.div_ceil(columns);
        let visible = self.top..(self.top + Self::VISIBLE_ROWS).min(rows);
        let first = self.top.saturating_sub(Self::NEAR_ROWS);
        let end = (visible.end + Self::NEAR_ROWS).min(rows);
        let mut old: HashMap<EntryId, Slot> = HashMap::new();
        for slot in self.slots.drain(..) {
            // An id twice in the list: the second item gets a tile of its own.
            if let Some(twin) = old.insert(slot.id, slot) {
                twin.tile.remove(stage.scene());
            }
        }
        let focus = self.focused_id();
        let order = visible
            .clone()
            .chain(first..visible.start)
            .chain(visible.end..end);
        for at in order.flat_map(|row| row * columns..((row + 1) * columns).min(len)) {
            let Some(item) = self.list.get(at) else {
                continue;
            };
            let id = self.faces.id(&item);
            let (x, y) = self.place_of(at);
            let priority = self.priority(at);
            let slot = match old.remove(&id) {
                Some(mut slot) => {
                    if batch.shift != 0.0 || slot.tile.at() != (x, y) {
                        slot.tile.shift(stage.scene(), batch.shift);
                        slot.tile.move_to(stage, x, y, Some(Animation::TileMoved));
                    }
                    slot.tile.load(stage, priority);
                    slot.at = at;
                    slot
                }
                None => {
                    let face = self.faces.face(&item);
                    let watch = Watch::new(&self.frames);
                    let subscriptions = self.faces.watch(&item, &watch);
                    let mut tile =
                        Tile::new(stage, self.content, self.glows, self.look, face, priority);
                    tile.move_to(stage, x, y, None);
                    if self.active && focus == Some(id) {
                        tile.set_focus(stage, true, None);
                    }
                    if batch.added.contains(&id) {
                        tile.appear(stage);
                    }
                    Slot {
                        id,
                        at,
                        tile,
                        watch,
                        _subscriptions: subscriptions,
                    }
                }
            };
            self.slots.push(slot);
        }
        for (id, slot) in old {
            if batch.removed.contains(&id) {
                slot.tile.leave(stage);
                self.leaving.push(slot.tile);
            } else {
                slot.tile.remove(stage.scene());
            }
        }
        self.show_focus(stage);
    }

    /// Gives the focus look to the focused tile, while the grid is active, and takes it from the others.
    fn show_focus(&mut self, stage: &mut impl Stage) {
        let focus = self.focused_id().filter(|_| self.active);
        let animation = if self.held {
            Animation::FocusHeld
        } else {
            Animation::Focus
        };
        for slot in &mut self.slots {
            let focused = focus == Some(slot.id);
            if slot.tile.is_focused() != focused {
                slot.tile.set_focus(stage, focused, Some(animation));
            }
            // Tiles made later lie above it.
            if focused {
                slot.tile.raise(stage.scene());
            }
        }
    }

    /// Moves the content and the glows to the place of the top row.
    fn scroll(&mut self, stage: &mut impl Stage, how: Scroll) {
        let y = self.first_row - self.top as f32 * ROW_PITCH;
        let places = [(self.glows, y), (self.content, y - self.clip_top())];
        match how {
            Scroll::Slide => {
                let mut timeline = Timeline::new();
                for (node, y) in places {
                    timeline = timeline.tween(node, Target::Y(y), Animation::GridScroll);
                }
                stage.animator().play(timeline);
            }
            Scroll::Now | Scroll::Fade => {
                let fade = matches!(how, Scroll::Fade);
                for (node, y) in places {
                    stage.animator().stop(node);
                    let layer = stage.scene().node(node);
                    layer.y = y;
                    layer.opacity = if fade { 0.0 } else { 1.0 };
                    if fade {
                        let fade_in = Target::Opacity(1.0);
                        stage.animator().animate(node, fade_in, Animation::JumpIn);
                    }
                }
            }
        }
    }

    /// Where the tiles are clipped.
    fn clip_top(&self) -> f32 {
        self.first_row - Self::CLIP_ABOVE
    }

    /// The columns that fit between the safe margins (`ux.md` 1.4).
    fn columns_for(width: f32) -> usize {
        let fitting = (width - 2.0 * theme::SAFE_X + GAP_X) / (TILE_WIDTH + GAP_X);
        (fitting.max(1.0) as usize).min(theme::MAX_COLUMNS)
    }

    /// The top-left corner of a tile in the content.
    fn place_of(&self, at: usize) -> (f32, f32) {
        let columns = self.columns;
        let block = columns as f32 * (TILE_WIDTH + GAP_X) - GAP_X;
        let left = (self.width - block) / 2.0;
        let x = left + (at % columns) as f32 * (TILE_WIDTH + GAP_X);
        (x, (at / columns) as f32 * ROW_PITCH)
    }

    /// The priority of the images of a tile: visible rows first; none while a direction is held.
    fn priority(&self, at: usize) -> Option<ImagePriority> {
        let row = at / self.columns;
        let visible = (self.top..self.top + Self::VISIBLE_ROWS).contains(&row);
        match (self.held, visible) {
            (true, _) => None,
            (false, true) => Some(ImagePriority::Visible),
            (false, false) => Some(ImagePriority::Near),
        }
    }

    /// The index of the tile under a point in units of the grid's parent.
    fn index_at(&self, stage: &mut impl Stage, x: f32, y: f32) -> Option<usize> {
        let root = stage.scene().get(self.root)?;
        let (x, y) = (x - root.x, y - root.y);
        let (left, _) = self.place_of(0);
        let (x_in, y_in) = (x - left, y - self.first_row + self.top as f32 * ROW_PITCH);
        let (column, row) = (
            x_in.div_euclid(TILE_WIDTH + GAP_X),
            y_in.div_euclid(ROW_PITCH),
        );
        // On a tile, not in a gap, and below the clip.
        let on_tile = x_in.rem_euclid(TILE_WIDTH + GAP_X) < TILE_WIDTH
            && y_in.rem_euclid(ROW_PITCH) < TILE_HEIGHT
            && y >= self.clip_top();
        if !on_tile || column < 0.0 || row < 0.0 || column as usize >= self.columns {
            return None;
        }
        let at = row as usize * self.columns + column as usize;
        (at < self.list.len()).then_some(at)
    }
}

impl<T: Clone + 'static> Widget for Grid<T> {
    fn root(&self) -> NodeId {
        self.root
    }

    fn update(&mut self, ui: &mut Ui) {
        Grid::update(self, ui);
    }

    fn act(&mut self, action: &Action, ui: &mut Ui) -> Handled {
        Grid::act(self, action, ui)
    }

    fn focus(&mut self, direction: Direction, ui: &mut Ui) -> FocusMove {
        Grid::focus(self, direction, ui)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;
    use std::time::{Duration, Instant};

    use arl_media::ThumbSize;
    use arl_observable::ObservableVec;

    use super::*;
    use crate::texture::ImageSource;
    use crate::texture::tests::Kit;
    use crate::theme::FOCUS_SCALE;

    #[derive(Clone, Debug, PartialEq)]
    struct Item(u64);

    /// Each item's cover is a file that is never read: the tests do not run the media pool.
    struct Numbers;

    impl Faces<Item> for Numbers {
        fn id(&self, item: &Item) -> EntryId {
            EntryId(item.0)
        }

        fn face(&self, item: &Item) -> Face {
            Face::Cover(ImageSource::File {
                path: Path::new(&format!("/nowhere/{}.jpg", item.0)).into(),
                version: 0,
            })
        }
    }

    /// 16:9 at 1080 units: seven columns.
    const WIDTH: f32 = 1920.0;

    fn grid(kit: &mut Kit, items: u64) -> (Grid<Item>, Rc<ObservableVec<Item>>) {
        let list = ObservableVec::new();
        for n in 0..items {
            list.push(Item(n));
        }
        let look = TileLook::new(ThumbSize::S160);
        let (root, frames) = (kit.scene.root(), kit.frames.clone());
        let items: Rc<dyn List<Item>> = list.clone();
        let grid = Grid::new(kit, root, items, Numbers, &frames, WIDTH, 250.0, look);
        (grid, list)
    }

    /// Plays all animations to their end.
    fn finish(kit: &mut Kit) {
        let start = Instant::now();
        kit.animator.advance(start, &mut kit.scene);
        kit.animator
            .advance(start + Duration::from_secs(2), &mut kit.scene);
    }

    /// The rows that have tiles; every item of these rows has exactly one tile.
    fn rows(grid: &Grid<Item>, kit: &Kit) -> BTreeSet<usize> {
        let at: Vec<usize> = grid.tiles().map(|(at, _)| at).collect();
        let rows: BTreeSet<usize> = at.iter().map(|at| at / grid.columns()).collect();
        let len = grid.list.len();
        let expected: BTreeSet<usize> = rows
            .iter()
            .flat_map(|row| row * 7..((row + 1) * 7).min(len))
            .collect();
        assert_eq!(at.len(), expected.len(), "one tile per item");
        assert_eq!(at.iter().copied().collect::<BTreeSet<_>>(), expected);
        for (at, tile) in grid.tiles() {
            assert_eq!(grid.list.get(at).map(|item| EntryId(item.0)), {
                let slot = grid.slots.iter().find(|slot| slot.at == at).unwrap();
                Some(slot.id)
            });
            assert!(kit.scene.get(tile.root()).is_some());
        }
        let content = kit.scene.get(grid.content).unwrap().children().len();
        assert_eq!(
            content,
            at.len() + grid.leaving.len(),
            "no other tile nodes"
        );
        rows
    }

    /// Where the focused tile is on screen, once the animations ended.
    fn focused_on_screen(grid: &Grid<Item>, kit: &Kit) -> (f32, f32) {
        let tile = grid.focused_tile().expect("a focused tile");
        let node = kit.scene.get(tile.root()).unwrap();
        let content = kit.scene.get(grid.content).unwrap();
        (node.x, grid.clip_top() + content.y + node.y)
    }

    fn focused_tiles(grid: &Grid<Item>) -> Vec<EntryId> {
        grid.slots
            .iter()
            .filter(|slot| slot.tile.is_focused())
            .map(|slot| slot.id)
            .collect()
    }

    #[test]
    fn tiles_exist_only_for_the_visible_rows_and_two_around() {
        let mut kit = Kit::new("grid-rows", 1 << 20);
        let (mut grid, _list) = grid(&mut kit, 100);
        assert_eq!(grid.columns(), 7);
        assert_eq!(rows(&grid, &kit), (0..=4).collect());
        assert_eq!(focused_on_screen(&grid, &kit), (96.0, 250.0));
        for _ in 0..9 {
            assert_eq!(grid.focus(Direction::Down, &mut kit), FocusMove::Moved);
        }
        assert_eq!(grid.focused_index(), Some(63));
        // Row 9 is the second visible row: rows 8 to 10 are visible, 6, 7, 11 and 12 around.
        assert_eq!(grid.top(), 8);
        assert_eq!(rows(&grid, &kit), (6..=12).collect());
        assert_eq!(kit.scene.get(grid.glows).unwrap().children().len(), 49);
        // At the end of the list there is nothing below.
        assert_eq!(grid.act(&Action::Last, &mut kit), Handled::Yes);
        assert_eq!(grid.focused_index(), Some(99));
        assert_eq!(rows(&grid, &kit), (11..=14).collect());
        finish(&mut kit);
        grid.update(&mut kit);
        assert_eq!(focused_tiles(&grid), [EntryId(99)]);
        // The visible rows ask for their images before the others.
        let first: Vec<usize> = grid.tiles().take(9).map(|(at, _)| at / 7).collect();
        assert!(first.iter().all(|row| (13..=14).contains(row)), "{first:?}");
    }

    #[test]
    fn grid_scrolls_by_whole_rows_with_the_focus_in_the_first_or_second_row() {
        let mut kit = Kit::new("grid-scroll", 1 << 20);
        let (mut grid, _list) = grid(&mut kit, 100);
        let content_y = |kit: &Kit, grid: &Grid<Item>| kit.scene.get(grid.content).unwrap().y;
        let start = content_y(&kit, &grid);
        let mut tops = Vec::new();
        for direction in [Direction::Down; 4].into_iter().chain([Direction::Up; 4]) {
            grid.focus(direction, &mut kit);
            finish(&mut kit);
            let row = grid.focused_index().unwrap() / 7;
            assert!(row == grid.top() || row == grid.top() + 1);
            let scrolled = (start - content_y(&kit, &grid)) / ROW_PITCH;
            assert_eq!(scrolled, grid.top() as f32, "whole rows");
            tops.push(grid.top());
        }
        assert_eq!(tops, [0, 1, 2, 3, 3, 2, 1, 0]);
        // A page is two rows, the wheel one per notch; up is positive.
        assert_eq!(grid.act(&Action::PageDown, &mut kit), Handled::Yes);
        assert_eq!(grid.focused_index(), Some(14));
        assert_eq!(grid.act(&Action::Wheel(-1), &mut kit), Handled::Yes);
        assert_eq!(grid.focused_index(), Some(21));
        assert_eq!(grid.act(&Action::Wheel(5), &mut kit), Handled::Yes);
        assert_eq!(grid.focused_index(), Some(0));
        assert_eq!(grid.act(&Action::PageUp, &mut kit), Handled::No);
        // Far away the grid jumps: it fades in at the new place.
        grid.set_focus(&mut kit, 70, true);
        let content = kit.scene.get(grid.content).unwrap();
        assert_eq!((content.y, content.opacity), (start - 9.0 * ROW_PITCH, 0.0));
        finish(&mut kit);
        assert_eq!(kit.scene.get(grid.content).unwrap().opacity, 1.0);
        // Pointing at a tile focuses it.
        let (x, y) = (96.0 + 252.0 * 2.0 + 10.0, 250.0 + ROW_PITCH + 10.0);
        assert_eq!(grid.act(&Action::Point(x, y), &mut kit), Handled::Yes);
        assert_eq!(grid.focused_index(), Some(72));
        let gap = (96.0 + 216.0 + 10.0, y);
        assert_eq!(
            grid.act(&Action::Point(gap.0, gap.1), &mut kit),
            Handled::No
        );
    }

    #[test]
    fn edge_moves_report_edge() {
        let mut kit = Kit::new("grid-edges", 1 << 20);
        // Rows of 7 and 3.
        let (mut grid, list) = grid(&mut kit, 10);
        assert_eq!(grid.focus(Direction::Up, &mut kit), FocusMove::Edge);
        assert_eq!(grid.focus(Direction::Left, &mut kit), FocusMove::Edge);
        assert_eq!(grid.act(&Action::Left, &mut kit), Handled::No);
        grid.set_focus(&mut kit, 6, false);
        assert_eq!(grid.focus(Direction::Right, &mut kit), FocusMove::Edge);
        assert_eq!(grid.focused_index(), Some(6));
        // Down to a shorter row goes to its last item.
        assert_eq!(grid.focus(Direction::Down, &mut kit), FocusMove::Moved);
        assert_eq!(grid.focused_index(), Some(9));
        assert_eq!(grid.focus(Direction::Down, &mut kit), FocusMove::Edge);
        assert_eq!(grid.focus(Direction::Right, &mut kit), FocusMove::Edge);
        assert_eq!(grid.focus(Direction::Left, &mut kit), FocusMove::Moved);
        assert_eq!(grid.focus(Direction::Up, &mut kit), FocusMove::Moved);
        assert_eq!(grid.focused_index(), Some(1));
        // A nudge moves the tile and brings it back.
        let tile = grid.focused_tile().unwrap().root();
        let x = kit.scene.get(tile).unwrap().x;
        grid.nudge(&mut kit, Direction::Right);
        let start = Instant::now();
        kit.animator.advance(start, &mut kit.scene);
        kit.animator
            .advance(start + Duration::from_millis(60), &mut kit.scene);
        assert_eq!(kit.scene.get(tile).unwrap().x, x + 8.0);
        finish(&mut kit);
        assert_eq!(kit.scene.get(tile).unwrap().x, x);
        // An empty grid has nothing to focus.
        list.replace_all(Vec::new());
        grid.update(&mut kit);
        assert_eq!(grid.focused_id(), None);
        assert!(grid.tiles().next().is_none());
        for direction in [
            Direction::Up,
            Direction::Down,
            Direction::Left,
            Direction::Right,
        ] {
            assert_eq!(grid.focus(direction, &mut kit), FocusMove::Edge);
        }
        assert_eq!(grid.act(&Action::Last, &mut kit), Handled::No);
        list.push(Item(5));
        grid.update(&mut kit);
        assert_eq!(grid.focused_id(), Some(EntryId(5)));
    }

    #[test]
    fn focus_stays_on_its_entry_through_insertions_and_removals() {
        let mut kit = Kit::new("grid-focus", 1 << 20);
        let (mut grid, list) = grid(&mut kit, 100);
        grid.set_focus(&mut kit, 31, false);
        // Insertions and removals before and after it.
        list.insert(0, Item(1000));
        list.insert(40, Item(1001));
        list.remove_at(50);
        grid.update(&mut kit);
        assert_eq!(grid.focused_id(), Some(EntryId(31)));
        assert_eq!(grid.focused_index(), Some(32));
        finish(&mut kit);
        let place = focused_on_screen(&grid, &kit);
        assert_eq!(place, (96.0 + 4.0 * 252.0, 250.0 + ROW_PITCH));
        // A whole row more before it: it stays where it is on screen.
        for n in 0..7 {
            list.insert(0, Item(2000 + n));
        }
        grid.update(&mut kit);
        assert_eq!(grid.focused_index(), Some(39));
        finish(&mut kit);
        assert_eq!(focused_on_screen(&grid, &kit), place);
        assert_eq!(focused_tiles(&grid), [EntryId(31)]);
        rows(&grid, &kit);
        // Moved, also out and in again in one go.
        list.move_to(39, 2);
        grid.update(&mut kit);
        assert_eq!(grid.focused_index(), Some(2));
        let item = list.remove_at(2);
        list.insert(20, item);
        grid.update(&mut kit);
        assert_eq!(grid.focused_index(), Some(20));
        assert_eq!(grid.focused_id(), Some(EntryId(31)));
        // A reset finds it again.
        let mut items = list.snapshot();
        items.reverse();
        list.replace_all(items);
        grid.update(&mut kit);
        assert_eq!(grid.focused_id(), Some(EntryId(31)));
        assert_eq!(grid.focused().map(|item| item.0), Some(31));
        rows(&grid, &kit);
        // When it goes, its neighbour gets the focus.
        let at = grid.focused_index().unwrap();
        let next = list.get(at + 1).unwrap();
        list.remove_at(at);
        grid.update(&mut kit);
        assert_eq!(grid.focused_id(), Some(EntryId(next.0)));
        assert_eq!(grid.focused_index(), Some(at));
        finish(&mut kit);
        grid.update(&mut kit);
        assert_eq!(focused_tiles(&grid), [EntryId(next.0)]);
        // The last item gone: the one before it.
        grid.set_focus(&mut kit, list.len() - 1, false);
        let before = list.get(list.len() - 2).unwrap();
        list.remove_at(list.len() - 1);
        grid.update(&mut kit);
        assert_eq!(grid.focused_id(), Some(EntryId(before.0)));
        rows(&grid, &kit);
    }

    #[test]
    fn added_tiles_come_in_and_removed_ones_fade_out() {
        let mut kit = Kit::new("grid-changes", 1 << 20);
        let (mut grid, list) = grid(&mut kit, 20);
        let removed = grid.slots.iter().find(|slot| slot.at == 3).unwrap();
        let removed = removed.tile.root();
        list.remove_at(3);
        list.insert(5, Item(500));
        grid.update(&mut kit);
        assert_eq!(grid.leaving.len(), 1);
        let added = grid
            .slots
            .iter()
            .find(|slot| slot.id == EntryId(500))
            .unwrap();
        let added = added.tile.root();
        assert_eq!(kit.scene.get(added).unwrap().opacity, 0.0);
        // The tile after the removed one moves into its place.
        let moved = grid
            .slots
            .iter()
            .find(|slot| slot.id == EntryId(4))
            .unwrap();
        let moved = moved.tile.root();
        assert_eq!(kit.scene.get(moved).unwrap().x, 96.0 + 4.0 * 252.0);
        finish(&mut kit);
        grid.update(&mut kit);
        assert!(kit.scene.get(removed).is_none());
        assert!(grid.leaving.is_empty());
        assert_eq!(kit.scene.get(added).unwrap().opacity, 1.0);
        assert_eq!(kit.scene.get(moved).unwrap().x, 96.0 + 3.0 * 252.0);
        rows(&grid, &kit);
    }

    #[test]
    fn focus_look_follows_the_grid_having_the_focus() {
        let mut kit = Kit::new("grid-active", 1 << 20);
        let (mut grid, _list) = grid(&mut kit, 20);
        let tile = grid.focused_tile().unwrap().root();
        assert_eq!(kit.scene.get(tile).unwrap().scale, FOCUS_SCALE);
        let children = kit.scene.get(grid.content).unwrap().children();
        assert_eq!(children.last(), Some(&tile), "above its neighbours");
        grid.set_active(&mut kit, false);
        finish(&mut kit);
        assert_eq!(kit.scene.get(tile).unwrap().scale, 1.0);
        assert!(focused_tiles(&grid).is_empty());
        assert_eq!(grid.focused_id(), Some(EntryId(0)), "remembered");
        grid.focus(Direction::Right, &mut kit);
        assert!(focused_tiles(&grid).is_empty());
        grid.set_active(&mut kit, true);
        assert_eq!(focused_tiles(&grid), [EntryId(1)]);
        // Narrower: five columns, centred, the focused row in its place.
        grid.set_focus(&mut kit, 15, false);
        assert_eq!(grid.top(), 1);
        grid.set_width(&mut kit, 1440.0);
        assert_eq!(grid.columns(), 5);
        assert_eq!((grid.top(), grid.focused_index()), (2, Some(15)));
        finish(&mut kit);
        let (left, _) = grid.place_of(0);
        assert_eq!(left, (1440.0 - 5.0 * 252.0 + 36.0) / 2.0);
        assert_eq!(rows(&grid, &kit), (0..=3).collect());
        assert_eq!(focused_tiles(&grid), [EntryId(15)]);
    }
}
