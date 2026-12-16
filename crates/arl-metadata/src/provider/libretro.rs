//! libretro-thumbnails: box art, title screens and in-game pictures of libretro's "Commodore -
//! Amiga", "- CD32" and "- CDTV" playlists, found by name in the file lists of their repositories.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::SystemTime;

use arl_model::{
    Chipset, Credit, Format, ImageKind, ImageRef, MetadataRecord, ProviderId, Timestamp, TitleKey,
};
use arl_net::{Request, WorkContext};
use serde::Deserialize;

use crate::provider::wikidata::{encode, timestamp};
use crate::{Clues, KnownGame, Provider, ProviderError};

/// Thumbnails of the libretro project.
pub struct LibretroThumbnails {
    thumbnails: RwLock<Arc<Thumbnails>>,
    /// Where `refresh` keeps the file lists, for the next start.
    saved: PathBuf,
    /// Why loading the lists on first need failed: this session does not ask again until
    /// `refresh` is called.
    failure: Mutex<Option<ProviderError>>,
}

impl LibretroThumbnails {
    pub const ID: &'static str = "libretro";
    /// The name of the saved file lists in the cache.
    pub const FILE: &'static str = "libretro-thumbnails.txt";

    /// The file lists an earlier `refresh` saved; none when there are none.
    pub fn open(saved: PathBuf) -> LibretroThumbnails {
        let thumbnails = std::fs::read_to_string(&saved)
            .ok()
            .map(|text| {
                let fetched = std::fs::metadata(&saved)
                    .and_then(|data| data.modified())
                    .map_or(Timestamp(0), timestamp);
                let entries = text
                    .lines()
                    .filter_map(|line| {
                        let (repository, path) = line.split_once('/')?;
                        let system = System::ALL
                            .into_iter()
                            .find(|system| system.repository() == repository)?;
                        Thumbnail::parse(system, path)
                    })
                    .collect();
                Thumbnails::new(entries, fetched)
            })
            .unwrap_or_default();
        LibretroThumbnails {
            thumbnails: RwLock::new(Arc::new(thumbnails)),
            saved,
            failure: Mutex::new(None),
        }
    }

    /// The file name libretro gives a title: a subtitle after " - " as in its playlists, and
    /// ``&*/:`<>?\|"`` as `_`.
    pub fn name(title: &str) -> String {
        title
            .replace(": ", " - ")
            .chars()
            .map(|c| if "&*/:`<>?\\|\"".contains(c) { '_' } else { c })
            .collect()
    }

    fn thumbnails(&self) -> Arc<Thumbnails> {
        self.thumbnails
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// The file lists, fetched on first need when none were saved.
    fn loaded(&self, ctx: &dyn WorkContext) -> Result<Arc<Thumbnails>, ProviderError> {
        let mut failure = self
            .failure
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let thumbnails = self.thumbnails();
        if !thumbnails.entries.is_empty() {
            return Ok(thumbnails);
        }
        if let Some(error) = failure.as_ref() {
            return Err(error.clone());
        }
        match self.refresh(ctx) {
            Ok(()) => Ok(self.thumbnails()),
            Err(ProviderError::Cancelled) => Err(ProviderError::Cancelled),
            Err(error) => {
                *failure = Some(error.clone());
                Err(error)
            }
        }
    }
}

impl Provider for LibretroThumbnails {
    fn id(&self) -> ProviderId {
        ProviderId(LibretroThumbnails::ID.into())
    }

    /// The repositories have no licence; the images stay their owners'.
    fn credit(&self) -> Credit {
        Credit {
            provider: self.id(),
            name: "libretro-thumbnails".to_string(),
            licence: None,
            address: Some("https://github.com/libretro-thumbnails/libretro-thumbnails".to_string()),
        }
    }

    /// One request per repository lists all its files; keeps the lists it had on any failure.
    fn refresh(&self, ctx: &dyn WorkContext) -> Result<(), ProviderError> {
        #[derive(Deserialize)]
        struct Tree {
            tree: Vec<Entry>,
            #[serde(default)]
            truncated: bool,
        }
        #[derive(Deserialize)]
        struct Entry {
            path: String,
            #[serde(rename = "type")]
            kind: String,
        }

        let mut entries = Vec::new();
        for system in System::ALL {
            ctx.checkpoint()?;
            let mut request = Request::new(format!(
                "https://api.github.com/repos/libretro-thumbnails/{}/git/trees/{}?recursive=1",
                system.repository(),
                system.branch()
            ));
            request.headers.push((
                "Accept".to_string(),
                "application/vnd.github+json".to_string(),
            ));
            let response = ctx.http().get(&request)?;
            let tree: Tree = serde_json::from_slice(&response.body).map_err(|error| {
                ProviderError::Format(format!("{}: {error}", system.repository()))
            })?;
            if tree.truncated {
                log::warn!("{}: the file list is incomplete", system.repository());
            }
            entries.extend(
                tree.tree
                    .iter()
                    .filter(|entry| entry.kind == "blob")
                    .filter_map(|entry| Thumbnail::parse(system, &entry.path)),
            );
        }
        if entries.is_empty() {
            return Err(ProviderError::Format("no thumbnails listed".to_string()));
        }
        if let Some(folder) = self.saved.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let lines: Vec<String> = entries
            .iter()
            .map(|entry| format!("{}/{}", entry.system.repository(), entry.path()))
            .collect();
        let part = self.saved.with_extension("part");
        std::fs::write(&part, lines.join("\n") + "\n")?;
        std::fs::rename(&part, &self.saved)?;
        let thumbnails = Thumbnails::new(entries, timestamp(SystemTime::now()));
        *self
            .thumbnails
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Arc::new(thumbnails);
        Ok(())
    }

    /// The thumbnails named like the game, of the version that fits the copy best.
    fn record(
        &self,
        known: Option<&KnownGame>,
        clues: &Clues,
        ctx: &dyn WorkContext,
    ) -> Result<Option<MetadataRecord>, ProviderError> {
        let thumbnails = self.loaded(ctx)?;
        let titles: Vec<&str> = known
            .map(|known| known.title.as_str())
            .into_iter()
            .chain([clues.name.title.as_str()])
            .filter(|title| !title.trim().is_empty())
            .collect();
        let copy = Copy::of(clues);
        let [cover, title, game] = Shot::ALL.map(|shot| thumbnails.find(&titles, &copy, shot));
        if cover.is_none() && title.is_none() && game.is_none() {
            return Ok(None);
        }
        let mut record = MetadataRecord::new(self.id(), thumbnails.fetched);
        record.cover = cover.map(|cover| ImageRef::Remote(cover.address()));
        record.images = [(ImageKind::TitleScreen, title), (ImageKind::InGame, game)]
            .into_iter()
            .filter_map(|(kind, image)| Some((kind, ImageRef::Remote(image?.address()))))
            .collect();
        Ok(Some(record))
    }
}

/// A libretro system of the Amiga, with the repository of its thumbnails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum System {
    Amiga,
    Cd32,
    Cdtv,
}

impl System {
    const ALL: [System; 3] = [System::Amiga, System::Cd32, System::Cdtv];

    fn repository(self) -> &'static str {
        match self {
            System::Amiga => "Commodore_-_Amiga",
            System::Cd32 => "Commodore_-_CD32",
            System::Cdtv => "Commodore_-_CDTV",
        }
    }

    fn branch(self) -> &'static str {
        match self {
            System::Amiga => "master",
            System::Cd32 | System::Cdtv => "main",
        }
    }
}

/// What a thumbnail shows; each kind is a folder of the repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shot {
    Cover,
    Title,
    InGame,
}

impl Shot {
    const ALL: [Shot; 3] = [Shot::Cover, Shot::Title, Shot::InGame];

    fn folder(self) -> &'static str {
        match self {
            Shot::Cover => "Named_Boxarts",
            Shot::Title => "Named_Titles",
            Shot::InGame => "Named_Snaps",
        }
    }
}

/// One image file of a repository.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Thumbnail {
    system: System,
    shot: Shot,
    /// The file name without ".png": "Turrican II - The Final Fight (Europe) (AGA)".
    name: String,
}

impl Thumbnail {
    /// "Named_Boxarts/Turrican II - The Final Fight.png"; other folders and files are no thumbnails.
    fn parse(system: System, path: &str) -> Option<Thumbnail> {
        let (folder, file) = path.split_once('/')?;
        let shot = Shot::ALL.into_iter().find(|shot| shot.folder() == folder)?;
        let name = file.strip_suffix(".png")?;
        if name.trim().is_empty() || name.contains(['/', '\n']) {
            return None;
        }
        Some(Thumbnail {
            system,
            shot,
            name: name.to_string(),
        })
    }

    fn path(&self) -> String {
        format!("{}/{}.png", self.shot.folder(), self.name)
    }

    fn address(&self) -> String {
        format!(
            "https://raw.githubusercontent.com/libretro-thumbnails/{}/{}/{}/{}.png",
            self.system.repository(),
            self.system.branch(),
            self.shot.folder(),
            encode(&self.name)
        )
    }

    /// The keys a game's title can have to find this: `_` also stands for "&" ("Bill _ Ted's").
    fn keys(&self) -> Vec<TitleKey> {
        let mut keys = vec![TitleKey::of(&self.name)];
        if self.name.contains(" _ ") {
            keys.push(TitleKey::of(&self.name.replace(" _ ", " & ")));
        }
        keys
    }

    /// The contents of the brackets: "Europe", "AGA", "Demo", "1994", "!".
    fn tags(&self) -> Vec<&str> {
        let mut tags = Vec::new();
        let mut start = None;
        for (i, c) in self.name.char_indices() {
            match (c, start) {
                ('(' | '[', None) => start = Some(i + 1),
                (')' | ']', Some(from)) => {
                    tags.push(self.name[from..i].trim());
                    start = None;
                }
                _ => {}
            }
        }
        tags
    }

    /// How well the version fits the copy, the most important first: machine, chipset, demo or
    /// not, the system's own repository, a plain or European version, fewer tags.
    fn fit(&self, copy: &Copy) -> (bool, bool, bool, bool, u8, Reverse<usize>) {
        const PREVIEWS: [&str; 6] = ["demo", "promo", "preview", "beta", "proto", "sample"];
        let tags = self.tags();
        let has = |word: &str| tags.iter().any(|tag| tag.eq_ignore_ascii_case(word));
        let system = match () {
            _ if has("CD32") => System::Cd32,
            _ if has("CDTV") => System::Cdtv,
            _ => self.system,
        };
        let aga = has("AGA") || system == System::Cd32;
        let demo = tags.iter().any(|tag| {
            let tag = tag.to_ascii_lowercase();
            PREVIEWS.iter().any(|word| tag.starts_with(word))
        });
        let region = match () {
            _ if tags.is_empty() => 2,
            _ if tags
                .iter()
                .any(|tag| tag.contains("Europe") || tag.contains("World")) =>
            {
                1
            }
            _ => 0,
        };
        (
            system == copy.system,
            aga == copy.aga,
            demo == copy.demo,
            self.system == copy.system,
            region,
            Reverse(tags.len()),
        )
    }
}

/// The file lists of all systems, by title key.
struct Thumbnails {
    entries: Vec<Thumbnail>,
    /// By the compact key of the title.
    by_title: HashMap<Arc<str>, Vec<usize>>,
    /// Names with a subtitle by their main title without spaces: "Lethal Xcess - Wings of Death II".
    by_main: HashMap<String, Vec<usize>>,
    fetched: Timestamp,
}

impl Default for Thumbnails {
    fn default() -> Thumbnails {
        Thumbnails::new(Vec::new(), Timestamp(0))
    }
}

impl Thumbnails {
    fn new(entries: Vec<Thumbnail>, fetched: Timestamp) -> Thumbnails {
        let mut by_title: HashMap<Arc<str>, Vec<usize>> = HashMap::new();
        let mut by_main: HashMap<String, Vec<usize>> = HashMap::new();
        for (n, entry) in entries.iter().enumerate() {
            for key in entry.keys() {
                if key.main != key.full {
                    by_main
                        .entry(key.main.replace(' ', ""))
                        .or_default()
                        .push(n);
                }
                if !key.compact.is_empty() {
                    by_title.entry(key.compact).or_default().push(n);
                }
            }
        }
        Thumbnails {
            entries,
            by_title,
            by_main,
            fetched,
        }
    }

    /// The best fitting thumbnail of the first title that has any of that kind. A title without
    /// subtitle also finds names that add one, when they all name one game: "Lethal Xcess", but
    /// not "Nightbreed" ("- The Action Game", "- The Interactive Movie").
    fn find(&self, titles: &[&str], copy: &Copy, shot: Shot) -> Option<&Thumbnail> {
        titles.iter().find_map(|title| {
            let key = TitleKey::of(&LibretroThumbnails::name(title));
            let found = match self.by_title.get(&key.compact) {
                Some(found) => found,
                None if key.main == key.full => {
                    let found = self.by_main.get(&key.main.replace(' ', ""))?;
                    let game = |n: &usize| TitleKey::of(&self.entries[*n].name).compact;
                    let first = game(&found[0]);
                    if found.iter().any(|n| game(n) != first) {
                        return None;
                    }
                    found
                }
                None => return None,
            };
            found
                .iter()
                .map(|&n| &self.entries[n])
                .filter(|entry| entry.shot == shot)
                .max_by(|a, b| a.fit(copy).cmp(&b.fit(copy)).then(b.name.cmp(&a.name)))
        })
    }
}

/// What the copy is, to choose among the versions of a game.
struct Copy {
    system: System,
    aga: bool,
    demo: bool,
}

impl Copy {
    fn of(clues: &Clues) -> Copy {
        let flag = |word: &str| {
            clues
                .name
                .flags
                .iter()
                .any(|flag| flag.eq_ignore_ascii_case(word))
        };
        let system = match clues.format {
            _ if flag("CDTV") => System::Cdtv,
            _ if flag("CD32") => System::Cd32,
            Format::Cd => System::Cd32,
            _ => System::Amiga,
        };
        Copy {
            system,
            aga: clues.name.chipset == Some(Chipset::Aga) || system == System::Cd32,
            demo: clues.name.demo,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use arl_formats::FileName;
    use arl_model::{Hashes, KnownId};
    use arl_net::HttpError;
    use arl_testkit::StickTree;

    use super::*;
    use crate::index::tests::{Context, fixtures};

    const RAW: &str = "https://raw.githubusercontent.com/libretro-thumbnails/";

    fn listings() -> PathBuf {
        fixtures().join("http/libretro")
    }

    fn clues(file: &str, format: Format) -> Clues {
        Clues {
            name: FileName::parse(file).name,
            format,
            slaves: Vec::new(),
            hashes: vec![Hashes::default()],
            embedded_ids: Vec::new(),
        }
    }

    fn known(title: &str) -> KnownGame {
        KnownGame {
            id: KnownId("hol:1".into()),
            ids: vec![KnownId("hol:1".into())],
            title: title.to_string(),
            year: None,
            publisher: None,
        }
    }

    /// The thumbnails of the recorded file lists, saved in a temporary folder.
    fn sample(folder: &StickTree) -> LibretroThumbnails {
        let libretro = LibretroThumbnails::open(folder.path("cache/libretro-thumbnails.txt"));
        libretro.refresh(&Context::new(&listings())).unwrap();
        libretro
    }

    /// Cover, title screen and in-game picture, as path of the repository.
    fn shots(record: &MetadataRecord) -> [Option<String>; 3] {
        let path = |image: &ImageRef| match image {
            ImageRef::Remote(address) => address.strip_prefix(RAW).unwrap().to_string(),
            ImageRef::File(_) => panic!("a remote image"),
        };
        let image = |kind| {
            record
                .images
                .iter()
                .find(|(of, _)| *of == kind)
                .map(|(_, image)| path(image))
        };
        [
            record.cover.as_ref().map(path),
            image(ImageKind::TitleScreen),
            image(ImageKind::InGame),
        ]
    }

    #[test]
    fn names_are_mapped_as_libretro_does() {
        assert_eq!(
            LibretroThumbnails::name("Turrican II: The Final Fight"),
            "Turrican II - The Final Fight"
        );
        assert_eq!(
            LibretroThumbnails::name("Bill & Ted's Excellent Adventure"),
            "Bill _ Ted's Excellent Adventure"
        );
        assert_eq!(
            LibretroThumbnails::name(r#"A*B/C:D`E<F>G?H\I|J"K"#),
            "A_B_C_D_E_F_G_H_I_J_K"
        );
    }

    #[test]
    fn the_game_gets_the_thumbnails_of_its_name() {
        let folder = StickTree::new();
        let libretro = sample(&folder);
        let ctx = Context::new(&listings());
        let record = |known: Option<&KnownGame>, clues: &Clues| {
            libretro.record(known, clues, &ctx).unwrap().unwrap()
        };

        let turrican2 = record(
            Some(&known("Turrican II: The Final Fight")),
            &clues("Turrican2_v2.3_0029.lha", Format::Whdload),
        );
        assert_eq!(turrican2.provider, ProviderId("libretro".into()));
        assert_eq!(
            shots(&turrican2),
            [
                "Commodore_-_Amiga/master/Named_Boxarts/Turrican%20II%20-%20The%20Final%20Fight.png",
                "Commodore_-_Amiga/master/Named_Titles/Turrican%20II%20-%20The%20Final%20Fight.png",
                "Commodore_-_Amiga/master/Named_Snaps/Turrican%20II%20-%20The%20Final%20Fight.png",
            ]
            .map(|path| Some(path.to_string()))
        );

        // The AGA version of an AGA copy.
        let aga = record(
            Some(&known("Turrican II: The Final Fight")),
            &clues("Turrican2_v2.3_AGA.lha", Format::Whdload),
        );
        assert!(
            aga.cover.unwrap()
                == ImageRef::Remote(format!(
                    "{RAW}Commodore_-_Amiga/master/Named_Boxarts/Turrican%20II%20-%20The%20Final%20Fight%20%28Europe%29%20%28AGA%29.png"
                ))
        );

        // The article at the end, "&" as "_", and a title from the file name alone.
        let chaos = record(
            Some(&known("The Chaos Engine")),
            &clues("x.lha", Format::Whdload),
        );
        assert!(
            shots(&chaos)[0]
                .as_ref()
                .unwrap()
                .ends_with("/Chaos%20Engine%2C%20The.png")
        );
        let bill = record(
            Some(&known("Bill & Ted's Excellent Adventure")),
            &clues("x.lha", Format::Whdload),
        );
        assert!(
            shots(&bill)[2]
                .as_ref()
                .unwrap()
                .ends_with("/Bill%20_%20Ted%27s%20Excellent%20Adventure.png")
        );
        let bill = record(
            None,
            &clues("Bill and Teds Excellent Adventure.adf", Format::Floppy),
        );
        assert!(bill.cover.is_some());
    }

    #[test]
    fn the_version_fits_the_copy() {
        let folder = StickTree::new();
        let libretro = sample(&folder);
        let ctx = Context::new(&listings());
        let shots = |title: &str, clues: &Clues| {
            shots(
                &libretro
                    .record(Some(&known(title)), clues, &ctx)
                    .unwrap()
                    .unwrap(),
            )
        };

        // A CD32 copy: the CD32 repository first.
        let [cover, _, game] = shots(
            "The Chaos Engine",
            &clues("Chaos Engine (CD32).iso", Format::Cd),
        );
        assert_eq!(
            cover.as_deref(),
            Some(
                "Commodore_-_CD32/main/Named_Boxarts/Chaos%20Engine%2C%20The%20%28Europe%29%20%28En%2CFr%2CDe%2CIt%29.png"
            )
        );
        assert!(game.unwrap().starts_with("Commodore_-_CD32/"));

        // Demos and promotional versions only for a demo.
        let [_, title, game] = shots("Superfrog", &clues("Superfrog.lha", Format::Whdload));
        assert!(title.unwrap().ends_with("/Superfrog.png"));
        assert!(game.unwrap().ends_with("/Superfrog.png"));
        let [cover, _, game] = shots("Superfrog", &clues("Superfrog (Demo).adf", Format::Floppy));
        assert!(cover.unwrap().ends_with("/Superfrog.png"));
        assert!(game.unwrap().contains("%28Demo%29"));

        // A plain or European version before others.
        let [cover, title, game] = shots("Lemmings", &clues("Lemmings.lha", Format::Whdload));
        assert!(cover.unwrap().ends_with("Named_Boxarts/Lemmings.png"));
        assert!(
            title
                .unwrap()
                .ends_with("Named_Titles/Lemmings%20%28Europe%29.png")
        );
        assert!(
            game.unwrap()
                .ends_with("Named_Snaps/Lemmings%20%28Europe%29.png")
        );

        // A game libretro does not have.
        assert_eq!(
            libretro.record(
                Some(&known("Unknown Game")),
                &clues("Unknown.lha", Format::Whdload),
                &ctx
            ),
            Ok(None)
        );
    }

    #[test]
    fn the_lists_are_loaded_once_and_kept() {
        let folder = StickTree::new();
        let saved = folder.path("cache/libretro-thumbnails.txt");
        let clues = clues("Turrican2.lha", Format::Whdload);
        let turrican2 = known("Turrican II: The Final Fight");

        // Without saved lists the first record loads them.
        let libretro = LibretroThumbnails::open(saved.clone());
        assert!(
            libretro
                .record(Some(&turrican2), &clues, &Context::new(&listings()))
                .unwrap()
                .is_some()
        );
        assert!(std::fs::read_to_string(&saved).unwrap().contains(
            "Commodore_-_CDTV/Named_Boxarts/Turrican II - The Final Fight (Germany).png"
        ));

        // The next start reads them and asks nothing.
        let offline = Context::new(Path::new("/nonexistent"));
        let reopened = LibretroThumbnails::open(saved.clone());
        assert_eq!(
            reopened.record(Some(&turrican2), &clues, &offline).unwrap(),
            libretro.record(Some(&turrican2), &clues, &offline).unwrap()
        );

        // A failure to load is kept for the session; a refresh asks again.
        let fresh = LibretroThumbnails::open(folder.path("other/libretro-thumbnails.txt"));
        folder.add_file(
            "answers.txt",
            b"https://api.github.com/repos/libretro-thumbnails/Commodore_-_Amiga/git/trees/master?recursive=1 !offline\n",
        );
        let failing = Context::new(folder.root());
        let offline = Err(ProviderError::Http(HttpError::Offline));
        assert_eq!(fresh.record(Some(&turrican2), &clues, &failing), offline);
        let working = Context::new(&listings());
        assert_eq!(fresh.record(Some(&turrican2), &clues, &working), offline);
        fresh.refresh(&working).unwrap();
        assert!(
            fresh
                .record(Some(&turrican2), &clues, &working)
                .unwrap()
                .is_some()
        );

        // A list that is not one keeps what there is.
        folder.add_file(
            "answers.txt",
            b"https://api.github.com/repos/libretro-thumbnails/Commodore_-_Amiga/git/trees/master?recursive=1 page.html\n",
        );
        folder.add_file("page.html", b"<html>rate limited</html>");
        assert!(matches!(
            fresh.refresh(&failing),
            Err(ProviderError::Format(_))
        ));
        assert!(
            fresh
                .record(Some(&turrican2), &clues, &working)
                .unwrap()
                .is_some()
        );
        assert_eq!(fresh.credit().name, "libretro-thumbnails");
    }
}
