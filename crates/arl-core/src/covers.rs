//! Covers and other pictures of games: which game's are fetched next (the visible rows first), and
//! where they are kept (beside a copy on a writable stick, else in the device cache).

use std::collections::HashMap;
use std::fs;
use std::mem;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use arl_model::{Game, GameId, GameKey, ImageKind, Source};
use arl_observable::List;

/// How much a game's enrichment may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Mode {
    /// A `Merge` of a game that was never merged (while new games are not fetched): skipped when
    /// records of the game are stored.
    Local,
    /// Merges what is stored and what lies beside the copies; asks no site.
    Merge,
    /// Asks the sites whose records are missing.
    Fetch,
    /// Asks every site again.
    Refetch,
}

/// The games waiting for their metadata, in order; the visible rows go first.
#[derive(Default)]
pub(crate) struct Queue {
    waiting: Vec<GameId>,
    /// The mode of each waiting game; a whole library is queued at the start.
    modes: HashMap<GameId, Mode>,
    /// The games the UI shows now, in the order it gave.
    wanted: Vec<GameId>,
}

impl Queue {
    /// Adds a game at the end; a game that waits keeps its place and the stronger mode.
    pub(crate) fn add(&mut self, game: GameId, mode: Mode) {
        match self.modes.get_mut(&game) {
            Some(waiting) => *waiting = mode.max(*waiting),
            None => {
                self.modes.insert(game, mode);
                self.waiting.push(game);
            }
        }
    }

    pub(crate) fn remove(&mut self, game: GameId) {
        if self.modes.remove(&game).is_some() {
            self.waiting.retain(|id| *id != game);
        }
    }

    /// Keeps the games for which `keep` holds.
    pub(crate) fn retain(&mut self, keep: impl Fn(GameId) -> bool) {
        let modes = &mut self.modes;
        self.waiting.retain(|id| {
            let kept = keep(*id);
            if !kept {
                modes.remove(id);
            }
            kept
        });
    }

    /// Replaces the wanted games: those that left lose their place in front.
    pub(crate) fn want(&mut self, games: Vec<GameId>) {
        self.wanted = games;
    }

    /// Takes the next game: the first wanted one that waits (none while it may not go yet), else
    /// the first that may go.
    pub(crate) fn next(&mut self, may_go: impl Fn(GameId) -> bool) -> Option<(GameId, Mode)> {
        let wanted = (self.wanted.iter()).find(|game| self.modes.contains_key(game));
        let at = match wanted {
            Some(&game) if may_go(game) => self.waiting.iter().position(|id| *id == game)?,
            Some(_) => return None,
            None => self.waiting.iter().position(|id| may_go(*id))?,
        };
        let game = self.waiting.remove(at);
        Some((game, self.modes.remove(&game)?))
    }

    pub(crate) fn len(&self) -> usize {
        self.waiting.len()
    }

    /// Empties the queue; gives the games that waited.
    pub(crate) fn clear(&mut self) -> Vec<GameId> {
        self.modes.clear();
        mem::take(&mut self.waiting)
    }
}

/// Where the pictures of one game are kept: `media/<basename>/` beside a copy on a writable source,
/// as Pegasus looks for them, else a folder of the game in the device cache.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MediaPlace {
    pub folder: PathBuf,
    /// The folder of the copy whose Pegasus file names the pictures; none in the cache.
    pub beside: Option<PathBuf>,
}

impl MediaPlace {
    /// Beside the first copy on a writable local source, else in `<cache>/media/games/`.
    pub(crate) fn of(game: &Game, sources: &[Rc<Source>], cache: &Path) -> MediaPlace {
        for variant in game.variants().snapshot() {
            let root = sources
                .iter()
                .find(|source| source.id() == variant.source() && source.writable())
                .and_then(|source| source.root());
            let (Some(root), Some(file)) = (root, variant.media().files().first().copied()) else {
                continue;
            };
            let beside = root.join(variant.folder().as_str());
            let name = file.path.as_str().rsplit('/').next().unwrap_or_default();
            // "Turrican2.lha" and the install folder "Turrican2" both give "Turrican2".
            let base = match name.rsplit_once('.') {
                Some((base, _)) if !base.is_empty() => base,
                _ => name,
            };
            return MediaPlace {
                folder: beside.join("media").join(base),
                beside: Some(beside),
            };
        }
        MediaPlace {
            folder: cache
                .join("media")
                .join("games")
                .join(MediaPlace::name(&game.key())),
            beside: None,
        }
    }

    /// A file name for a game key on any file system.
    fn name(key: &GameKey) -> String {
        let text = key.to_string();
        let name: String = text
            .chars()
            .map(|c| match c {
                'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '.' => c,
                _ => '_',
            })
            .collect();
        name.chars().take(120).collect()
    }

    /// The file of the cover or of the `number`th picture of a kind, by Pegasus' asset names.
    pub(crate) fn file(&self, kind: Option<ImageKind>, number: usize, extension: &str) -> PathBuf {
        let name = match kind {
            None => "boxFront",
            Some(ImageKind::TitleScreen) => "titlescreen",
            Some(ImageKind::InGame) => "screenshot",
            Some(ImageKind::BoxBack) => "boxBack",
            Some(ImageKind::Disk) => "cartridge",
            Some(ImageKind::Map | ImageKind::Other) => "image",
        };
        let name = match number {
            0 => format!("{name}.{extension}"),
            _ => format!("{name}{}.{extension}", number + 1),
        };
        self.folder.join(name)
    }

    /// A file with the stem of `file` in this place or in `previous`, any extension; one found
    /// only in `previous` is copied here (pictures of an online game move to its downloaded copy),
    /// which the flag tells.
    pub(crate) fn existing(&self, file: &Path, previous: Option<&Path>) -> Option<(PathBuf, bool)> {
        let stem = file.file_stem()?.to_owned();
        let find = |folder: &Path| {
            fs::read_dir(folder).ok()?.flatten().find_map(|entry| {
                let path = entry.path();
                let found = path.file_stem() == Some(&stem)
                    && path
                        .extension()
                        .is_some_and(|extension| extension != "part");
                found.then_some(path)
            })
        };
        if let Some(found) = find(&self.folder) {
            return Some((found, false));
        }
        let found = find(previous.filter(|previous| *previous != self.folder)?)?;
        let target = self.folder.join(found.file_name()?);
        fs::create_dir_all(&self.folder)
            .and_then(|()| fs::copy(&found, &target))
            .inspect_err(|error| log::warn!("{} cannot be copied: {error}", found.display()))
            .ok()?;
        Some((target, true))
    }

    /// The path of a picture as the Pegasus file beside the copy names it; none for a picture
    /// elsewhere.
    pub(crate) fn asset(&self, picture: &Path) -> Option<String> {
        let relative = picture.strip_prefix(self.beside.as_ref()?).ok()?;
        let parts: Vec<String> = relative
            .components()
            .map(|part| part.as_os_str().to_str().map(str::to_owned))
            .collect::<Option<_>>()?;
        Some(parts.join("/"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wanted_games_go_first_and_lose_their_place_when_they_leave() {
        let mut queue = Queue::default();
        for id in 1..=5 {
            queue.add(GameId(id), Mode::Fetch);
        }
        queue.add(GameId(2), Mode::Refetch);
        queue.add(GameId(3), Mode::Merge);
        assert_eq!(queue.len(), 5);
        queue.want(vec![GameId(4), GameId(9), GameId(2)]);
        let all = |_| true;
        assert_eq!(queue.next(all), Some((GameId(4), Mode::Fetch)));
        assert_eq!(queue.next(all), Some((GameId(2), Mode::Refetch)));
        // A game that may not go yet (its files are being hashed) is passed over, unless it is
        // wanted: then the others wait for it.
        assert_eq!(
            queue.next(|game| game != GameId(1)),
            Some((GameId(3), Mode::Fetch))
        );
        queue.want(vec![GameId(5)]);
        assert_eq!(queue.next(|game| game != GameId(5)), None);
        assert_eq!(queue.next(all), Some((GameId(5), Mode::Fetch)));
        assert_eq!(queue.next(all), Some((GameId(1), Mode::Fetch)));
        assert_eq!(queue.next(all), None);
    }

    #[test]
    fn pictures_get_pegasus_names_and_relative_assets() {
        let place = MediaPlace {
            folder: PathBuf::from("/stick/Games/media/Turrican2"),
            beside: Some(PathBuf::from("/stick/Games")),
        };
        let cover = place.file(None, 0, "png");
        assert_eq!(
            cover,
            Path::new("/stick/Games/media/Turrican2/boxFront.png")
        );
        assert_eq!(
            place.file(Some(ImageKind::InGame), 1, "jpg"),
            Path::new("/stick/Games/media/Turrican2/screenshot2.jpg")
        );
        assert_eq!(
            place.asset(&cover).as_deref(),
            Some("media/Turrican2/boxFront.png")
        );
        assert_eq!(place.asset(Path::new("/cache/media/x.png")), None);
        let key = GameKey::Known(arl_model::KnownId("hol:1535".into()));
        assert_eq!(MediaPlace::name(&key), "known_hol_1535");
    }
}
