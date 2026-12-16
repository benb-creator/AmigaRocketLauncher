use std::collections::HashMap;
use std::sync::Arc;

use arl_model::{KnownId, TitleKey, Year};

use crate::KnownGame;

/// One entry of bulk data as a source lists it: a release or version of a game, with its ids.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reference {
    /// Its ids at the sites; entries that share one are one game. AmigaVision ids (`av`) always
    /// join, WHDLoad names (`whdload`) as `install` does, the others only when the titles fit.
    pub ids: Vec<KnownId>,
    /// The archive's file name without extension: "Turrican2_v2.3_0029". Joins as `install`.
    pub archive: Option<String>,
    /// The WHDLoad install, "<WHDLoad name>/<folder>": joins entries where it names one game.
    pub install: Option<String>,
    pub title: String,
    pub year: Option<Year>,
    pub publisher: Option<String>,
    pub developer: Option<String>,
    /// SHA-1 of archives and disk images.
    pub hashes: Vec<[u8; 20]>,
    /// Names of WHDLoad slaves, install folders and archives.
    pub slaves: Vec<String>,
}

impl Reference {
    /// The title without the flags in brackets ("[AGA]", "(NTSC)", "(Deutsch)", "(Psygnosis)");
    /// brackets that make it another product stay: "Turrican 2 (Demo)", "Superfrog (Intro)".
    pub fn clean_title(title: &str) -> String {
        Reference::title_parts(title)
            .iter()
            .filter(|(product, _)| *product != Some(false))
            .map(|(product, part)| match product {
                Some(_) => format!("({part})"),
                None => part.to_string(),
            })
            .collect::<Vec<_>>()
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The keys of a title of bulk data: brackets that make it another product count as words.
    fn key(title: &str) -> TitleKey {
        let text: Vec<&str> = Reference::title_parts(title)
            .into_iter()
            .filter(|(product, _)| *product != Some(false))
            .map(|(_, part)| part)
            .collect();
        TitleKey::of(&text.join(" "))
    }

    /// The text outside brackets (`None`) and inside them, `Some(true)` if it names a product.
    fn title_parts(title: &str) -> Vec<(Option<bool>, &str)> {
        const PRODUCTS: [&str; 13] = [
            "demo",
            "demos",
            "intro",
            "outro",
            "cracktro",
            "preview",
            "pre-release",
            "beta",
            "editor",
            "utility",
            "story",
            "save",
            "tuneshow",
        ];
        let mut parts = Vec::new();
        let mut depth = 0u32;
        let mut start = 0;
        for (i, c) in title.char_indices() {
            match c {
                '(' | '[' => {
                    if depth == 0 {
                        parts.push((None, &title[start..i]));
                        start = i + 1;
                    }
                    depth += 1;
                }
                ')' | ']' if depth > 0 => {
                    depth -= 1;
                    if depth == 0 {
                        let part = &title[start..i];
                        let product =
                            part.split(|c: char| !c.is_alphanumeric() && c != '-')
                                .any(|word| {
                                    PRODUCTS
                                        .iter()
                                        .any(|known| word.eq_ignore_ascii_case(known))
                                });
                        parts.push((Some(product), part));
                        start = i + c.len_utf8();
                    }
                }
                _ => {}
            }
        }
        parts.push((None, &title[start..]));
        parts
    }

    /// A slave's name without folder and `.slave`: "Turrican2/Turrican2.Slave" → "Turrican2".
    pub(crate) fn slave_name(path: &str) -> &str {
        let name = path.rsplit(['/', '\\', ':']).next().unwrap_or(path);
        match name.len().checked_sub(6) {
            Some(at) if name.is_char_boundary(at) && name[at..].eq_ignore_ascii_case(".slave") => {
                &name[..at]
            }
            _ => name,
        }
    }

    /// The WHDLoad name in an archive's file name: "Turrican2_v2.3_0029.lha" → "Turrican2".
    pub fn whdload_name(archive: &str) -> &str {
        let name = archive.rsplit(['/', '\\']).next().unwrap_or(archive);
        let name = match name.rsplit_once('.') {
            Some((stem, extension)) if extension.len() <= 3 && !stem.is_empty() => stem,
            _ => name,
        };
        let version = name
            .match_indices("_v")
            .find(|(i, _)| name.as_bytes().get(i + 2).is_some_and(u8::is_ascii_digit));
        match version {
            Some((0, _)) | None => name,
            Some((i, _)) => &name[..i],
        }
    }
}

/// A game of the index with what the matcher compares.
pub(crate) struct Entry {
    pub(crate) game: KnownGame,
    /// The keys of all its titles, the display title's first.
    pub(crate) keys: Vec<TitleKey>,
    pub(crate) years: Vec<Year>,
    /// Keys of its developers and publishers, one per company.
    pub(crate) makers: Vec<TitleKey>,
}

impl Entry {
    /// True if the year is within a year of one of the game's.
    pub(crate) fn has_year(&self, year: Year) -> bool {
        self.years.iter().any(|known| known.0.abs_diff(year.0) <= 1)
    }

    /// True if one of the companies is one of the game's developers or publishers.
    pub(crate) fn has_maker(&self, companies: &str) -> bool {
        Entry::makers(companies).iter().any(|company| {
            let words: Vec<&str> = company.full.split(' ').collect();
            self.makers.iter().any(|maker| {
                // "Ocean" and "Ocean Software", "U.S. Gold" and "US Gold".
                let known: Vec<&str> = maker.full.split(' ').collect();
                maker.compact == company.compact
                    || known.starts_with(&words)
                    || words.starts_with(&known)
            })
        })
    }

    /// The numbers in a title key, sorted; titles whose numbers differ name other games:
    /// "Turrican 2" is not "Turrican 3". Numbers of a machine are no part of the name ("CD32").
    pub(crate) fn numbers(text: &str) -> Vec<&str> {
        const MACHINES: [&str; 2] = ["cd", "a"];
        let words: Vec<&str> = text.split(' ').collect();
        let mut numbers: Vec<&str> = (words.iter().enumerate())
            .filter(|(at, word)| {
                !word.is_empty()
                    && word.bytes().all(|b| b.is_ascii_digit())
                    && !(*at > 0 && MACHINES.contains(&words[at - 1]))
            })
            .map(|(_, word)| *word)
            .collect();
        numbers.sort_unstable();
        numbers
    }

    /// The keys of the companies in a list: "Innerprise, Rainbow Arts", TOSEC's "A - B".
    pub(crate) fn makers(companies: &str) -> Vec<TitleKey> {
        companies
            .split([',', '/', ';'])
            .flat_map(|part| part.split(" - "))
            .map(TitleKey::of)
            .filter(|key| !key.compact.is_empty())
            .collect()
    }
}

/// All known games from the bulk data, joined by shared external ids; immutable, shared as `Arc`.
pub struct ReferenceIndex {
    pub(crate) entries: Vec<Entry>,
    /// Every id of a game; an id that several games list belongs to the first.
    by_id: HashMap<KnownId, u32>,
    by_hash: HashMap<[u8; 20], u32>,
    /// Compact keys of slave, folder and archive names.
    by_slave: HashMap<Arc<str>, Vec<u32>>,
    /// The three keys of every title.
    by_title: HashMap<Arc<str>, Vec<u32>>,
    /// `search_words` of the titles.
    by_word: HashMap<Arc<str>, Vec<u32>>,
}

impl ReferenceIndex {
    /// Joins the references to games: the first reference of a game gives its title, the earliest
    /// year is its year.
    pub fn new(references: Vec<Reference>) -> ReferenceIndex {
        let keys: Vec<TitleKey> = references
            .iter()
            .map(|reference| Reference::key(&reference.title))
            .collect();
        let mut groups = Groups::new(&references, &keys);

        // Strong ids first: each joins with the first reference that has it.
        let mut holders: HashMap<&KnownId, usize> = HashMap::new();
        for (i, reference) in references.iter().enumerate() {
            for id in &reference.ids {
                let join = Site::of(id).join;
                if join == Join::Weak {
                    continue;
                }
                match holders.get(id) {
                    Some(&holder) => groups.join(holder, i, join == Join::IfTitlesFit),
                    None => {
                        holders.insert(id, i);
                    }
                }
            }
        }

        // Then archives, installs and WHDLoad names, from the most to the least exact: each joins
        // what it names when that is one game, or else only the references without strong ids.
        let mut weak: Vec<Vec<usize>> = Vec::new();
        let mut at: HashMap<String, usize> = HashMap::new();
        for level in 0..3 {
            for (i, reference) in references.iter().enumerate() {
                let keys: Vec<String> = match level {
                    0 => reference
                        .archive
                        .iter()
                        .map(|archive| format!("archive:{}", archive.to_lowercase()))
                        .collect(),
                    1 => reference
                        .install
                        .iter()
                        .map(|install| format!("install:{}", install.to_lowercase()))
                        .collect(),
                    _ => reference
                        .ids
                        .iter()
                        .filter(|id| Site::of(id).join == Join::Weak)
                        .map(|id| id.0.to_lowercase())
                        .collect(),
                };
                for key in keys {
                    match at.get(&key) {
                        Some(&n) => weak[n].push(i),
                        None => {
                            at.insert(key, weak.len());
                            weak.push(vec![i]);
                        }
                    }
                }
            }
        }
        for members in &weak {
            groups.join_weakly(members);
        }

        ReferenceIndex::from_groups(&references, &keys, groups)
    }

    fn from_groups(
        references: &[Reference],
        keys: &[TitleKey],
        mut groups: Groups,
    ) -> ReferenceIndex {
        let mut members: Vec<Vec<usize>> = Vec::new();
        let mut group_of: HashMap<usize, usize> = HashMap::new();
        for i in 0..references.len() {
            let root = groups.root(i);
            let at = *group_of.entry(root).or_insert_with(|| {
                members.push(Vec::new());
                members.len() - 1
            });
            members[at].push(i);
        }

        let mut index = ReferenceIndex {
            entries: Vec::with_capacity(members.len()),
            by_id: HashMap::new(),
            by_hash: HashMap::new(),
            by_slave: HashMap::new(),
            by_title: HashMap::new(),
            by_word: HashMap::new(),
        };
        for group in &members {
            let n = index.entries.len() as u32;
            let mut ids: Vec<KnownId> = Vec::new();
            let mut entry = Entry {
                game: KnownGame {
                    id: KnownId(Arc::from("")),
                    ids: Vec::new(),
                    title: references[group[0]].title.clone(),
                    year: None,
                    publisher: None,
                },
                keys: Vec::new(),
                years: Vec::new(),
                makers: Vec::new(),
            };
            for &i in group {
                let reference = &references[i];
                for id in &reference.ids {
                    if !ids.contains(id) {
                        ids.push(id.clone());
                    }
                }
                if !keys[i].compact.is_empty() && !entry.keys.contains(&keys[i]) {
                    entry.keys.push(keys[i].clone());
                }
                if let Some(year) = reference.year.filter(|year| !entry.years.contains(year)) {
                    entry.years.push(year);
                }
                if entry.game.publisher.is_none() {
                    entry.game.publisher = reference.publisher.clone();
                }
                for company in [&reference.developer, &reference.publisher]
                    .into_iter()
                    .flatten()
                {
                    for maker in Entry::makers(company) {
                        if !entry.makers.contains(&maker) {
                            entry.makers.push(maker);
                        }
                    }
                }
                for hash in &reference.hashes {
                    index.by_hash.entry(*hash).or_insert(n);
                }
                for slave in &reference.slaves {
                    let key = ReferenceIndex::slave_key(slave);
                    if !key.is_empty() {
                        ReferenceIndex::add(&mut index.by_slave, key, n);
                    }
                }
            }
            entry.game.year = entry.years.iter().min().copied();

            // The game's id: one that no game before has, by the order of sites, the lowest number.
            // Only installs that share their WHDLoad name with other games have none.
            let own = ids
                .iter()
                .filter(|id| !index.by_id.contains_key(*id))
                .min_by_key(|id| Site::of(id).order(id))
                .cloned();
            let install = group.iter().find_map(|&i| references[i].install.as_ref());
            let primary = match (own, install) {
                (Some(id), _) => id,
                (None, Some(install)) => KnownId(format!("install:{install}").into()),
                (None, None) => KnownId(format!("title:{}", keys[group[0]].full).into()),
            };
            ids.retain(|id| *id != primary);
            ids.sort_by_key(|id| Site::of(id).order(id));
            ids.insert(0, primary.clone());
            for id in &ids {
                index.by_id.entry(id.clone()).or_insert(n);
            }
            entry.game.id = primary;
            entry.game.ids = ids;

            for key in &entry.keys {
                for text in [&key.full, &key.main, &key.compact] {
                    ReferenceIndex::add(&mut index.by_title, text.clone(), n);
                }
                for word in ReferenceIndex::search_words(key) {
                    ReferenceIndex::add(&mut index.by_word, word, n);
                }
            }
            index.entries.push(entry);
        }
        index
    }

    fn add(map: &mut HashMap<Arc<str>, Vec<u32>>, key: Arc<str>, n: u32) {
        let list = map.entry(key).or_default();
        if list.last() != Some(&n) {
            list.push(n);
        }
    }

    /// What finds similar titles: the first three letters of each word that is not a number or
    /// short ("of"), and the first four of the compact key ("Super Frog", "Superfrog").
    fn search_words(key: &TitleKey) -> Vec<Arc<str>> {
        let start = |text: &str, letters: usize| text.chars().take(letters).collect::<String>();
        let mut words: Vec<Arc<str>> = key
            .full
            .split(' ')
            .filter(|word| word.chars().count() >= 3 && !word.bytes().all(|b| b.is_ascii_digit()))
            .map(|word| format!("~{}", start(word, 3)).into())
            .collect();
        words.push(format!("^{}", start(&key.compact, 4)).into());
        words
    }

    /// The game whose archive or disk image has this SHA-1.
    pub fn by_hash(&self, sha1: &[u8; 20]) -> Option<&KnownGame> {
        self.hash_entry(sha1)
            .map(|n| &self.entries[n as usize].game)
    }

    pub(crate) fn hash_entry(&self, sha1: &[u8; 20]) -> Option<u32> {
        self.by_hash.get(sha1).copied()
    }

    /// The games installed by a WHDLoad slave of this name ("Turrican2.slave", "Turrican2"), or
    /// whose install folder or archive has the name.
    pub fn by_slave(&self, name: &str) -> Vec<&KnownGame> {
        self.slave_entries(name)
            .iter()
            .map(|&n| &self.entries[n as usize].game)
            .collect()
    }

    pub(crate) fn slave_entries(&self, name: &str) -> &[u32] {
        self.by_slave
            .get(&ReferenceIndex::slave_key(name))
            .map_or(&[], Vec::as_slice)
    }

    /// The compact key of a slave, folder or archive name, without path and `.slave`.
    fn slave_key(name: &str) -> Arc<str> {
        TitleKey::of(Reference::slave_name(name)).compact
    }

    /// The games with this title key, in any of its three strengths.
    pub fn by_title(&self, key: &TitleKey) -> Vec<&KnownGame> {
        self.title_entries(key)
            .into_iter()
            .map(|n| &self.entries[n as usize].game)
            .collect()
    }

    pub(crate) fn title_entries(&self, key: &TitleKey) -> Vec<u32> {
        let mut found: Vec<u32> = Vec::new();
        for text in [&key.full, &key.main, &key.compact] {
            for &n in self.by_title.get(text).map_or(&[][..], Vec::as_slice) {
                if !found.contains(&n) {
                    found.push(n);
                }
            }
        }
        found
    }

    /// Games that share a word or the first letters with the title, for the fuzzy comparison.
    pub(crate) fn similar_entries(&self, key: &TitleKey) -> Vec<u32> {
        let mut found: Vec<u32> = ReferenceIndex::search_words(key)
            .iter()
            .filter_map(|word| self.by_word.get(word))
            .flatten()
            .copied()
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    /// The game with this id, which need not be its first id.
    pub fn get(&self, id: &KnownId) -> Option<&KnownGame> {
        self.by_id.get(id).map(|&n| &self.entries[n as usize].game)
    }

    /// Games whose title contains the text, for the manual chooser: titles that start with it
    /// first, then by title.
    pub fn search(&self, text: &str) -> Vec<&KnownGame> {
        let key = TitleKey::of(text);
        if key.compact.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<(bool, &KnownGame)> = self
            .entries
            .iter()
            .filter_map(|entry| {
                let start = entry
                    .keys
                    .iter()
                    .any(|known| known.compact.starts_with(&*key.compact));
                let inside = start
                    || entry.keys.iter().any(|known| {
                        known.full.contains(&*key.full) || known.compact.contains(&*key.compact)
                    });
                inside.then_some((!start, &entry.game))
            })
            .collect();
        found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.title.cmp(&b.1.title)));
        found.into_iter().map(|(_, game)| game).collect()
    }
}

/// How references that share an id of a site are joined.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Join {
    Always,
    /// Only when the titles fit: data files have a wrong id now and then.
    IfTitlesFit,
    /// Only where it names one game; demos and games share WHDLoad names.
    Weak,
}

/// What an id's site means for joining and for choosing a game's id.
struct Site {
    rank: usize,
    join: Join,
}

impl Site {
    fn of(id: &KnownId) -> Site {
        // Ids of curated per-game sites first; a WHDLoad name may later name another install.
        const ORDER: [&str; 8] = [
            "hol",
            "lemon",
            "wd",
            "av",
            "openretro",
            "demozoo",
            "pouet",
            "whdload",
        ];
        let site = id.0.split_once(':').map_or("", |(site, _)| site);
        Site {
            rank: ORDER
                .iter()
                .position(|known| *known == site)
                .unwrap_or(ORDER.len()),
            join: match site {
                "av" => Join::Always,
                "whdload" => Join::Weak,
                _ => Join::IfTitlesFit,
            },
        }
    }

    /// Sorts ids by site, then numbers by value: "hol:999" before "hol:1535".
    fn order(&self, id: &KnownId) -> (usize, usize, Arc<str>) {
        let value = id.0.split_once(':').map_or(&*id.0, |(_, value)| value);
        let width = if value.bytes().all(|b| b.is_ascii_digit()) {
            value.len()
        } else {
            usize::MAX
        };
        (self.rank, width, id.0.clone())
    }
}

/// References joined to games (union–find), with what the joining rules need per game.
struct Groups<'a> {
    parent: Vec<usize>,
    /// Per root: the keys of its titles.
    keys: Vec<Vec<&'a TitleKey>>,
    /// Per root: whether one of its references has a strong id.
    anchored: Vec<bool>,
}

impl<'a> Groups<'a> {
    fn new(references: &[Reference], keys: &'a [TitleKey]) -> Groups<'a> {
        Groups {
            parent: (0..references.len()).collect(),
            keys: keys.iter().map(|key| vec![key]).collect(),
            anchored: references
                .iter()
                .map(|reference| {
                    reference
                        .ids
                        .iter()
                        .any(|id| Site::of(id).join != Join::Weak)
                })
                .collect(),
        }
    }

    fn root(&mut self, mut i: usize) -> usize {
        while self.parent[i] != i {
            self.parent[i] = self.parent[self.parent[i]];
            i = self.parent[i];
        }
        i
    }

    /// Joins the games of two references; `guarded`: only when their titles fit.
    fn join(&mut self, a: usize, b: usize, guarded: bool) {
        let (a, b) = (self.root(a), self.root(b));
        if a == b || guarded && !self.titles_fit(a, b) {
            return;
        }
        let (keep, gone) = (a.min(b), a.max(b));
        self.parent[gone] = keep;
        self.anchored[keep] |= self.anchored[gone];
        let moved = std::mem::take(&mut self.keys[gone]);
        self.keys[keep].extend(moved);
    }

    /// Joins the references of one weak key: all of them when they name at most one game with
    /// strong ids, else only those without.
    fn join_weakly(&mut self, members: &[usize]) {
        let mut anchored: Vec<usize> = Vec::new();
        let mut loose: Vec<usize> = Vec::new();
        for &i in members {
            let root = self.root(i);
            let list = if self.anchored[root] {
                &mut anchored
            } else {
                &mut loose
            };
            if !list.contains(&root) {
                list.push(root);
            }
        }
        if anchored.len() <= 1 {
            loose.extend(anchored);
        }
        for pair in loose.windows(2) {
            self.join(pair[0], pair[1], false);
        }
    }

    /// True if two games have titles that may name one game: the same numbers, and the same main
    /// title, one compact key starting the other ("OutRun Arcade"), or a shared word that is not
    /// a number. Data files give a sequel the id of the first game now and then.
    fn titles_fit(&self, a: usize, b: usize) -> bool {
        self.keys[a].iter().any(|x| {
            self.keys[b].iter().any(|y| {
                !x.compact.is_empty()
                    && !y.compact.is_empty()
                    && Entry::numbers(&x.full) == Entry::numbers(&y.full)
                    && (x.main == y.main
                        || x.compact.starts_with(&*y.compact)
                        || y.compact.starts_with(&*x.compact)
                        || x.full.split(' ').any(|word| {
                            word.len() >= 4
                                && !word.bytes().all(|b| b.is_ascii_digit())
                                && y.full.split(' ').any(|other| other == word)
                        }))
            })
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::{Path, PathBuf};

    use arl_net::{Cancelled, Http, ReplayHttp, WorkContext};

    use super::*;
    use crate::{AmigaVision, WhdloadDb};

    pub(crate) fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
    }

    /// The providers on the trimmed data files and the index built from them.
    pub(crate) fn sample() -> (AmigaVision, WhdloadDb, ReferenceIndex) {
        let amigavision = AmigaVision::open(
            &fixtures().join("amigavision/titles.csv"),
            PathBuf::from("/nonexistent/titles.csv"),
        );
        let db = WhdloadDb::open(&[fixtures().join("whdboot")]);
        let mut references = amigavision.references();
        references.extend(db.references());
        let index = ReferenceIndex::new(references);
        (amigavision, db, index)
    }

    /// A job's context with recorded answers.
    pub(crate) struct Context {
        pub(crate) http: ReplayHttp,
        pub(crate) folder: PathBuf,
    }

    impl Context {
        pub(crate) fn new(folder: &Path) -> Context {
            Context {
                http: ReplayHttp::new(folder.to_path_buf()),
                folder: folder.to_path_buf(),
            }
        }
    }

    impl WorkContext for Context {
        fn http(&self) -> &dyn Http {
            &self.http
        }

        fn checkpoint(&self) -> Result<(), Cancelled> {
            Ok(())
        }

        fn cache_folder(&self) -> &Path {
            &self.folder
        }
    }

    pub(crate) fn sha1(text: &str) -> [u8; 20] {
        std::array::from_fn(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
    }

    fn id(text: &str) -> KnownId {
        KnownId(text.into())
    }

    fn reference(title: &str, ids: &[&str]) -> Reference {
        Reference {
            ids: ids.iter().map(|text| id(text)).collect(),
            title: title.to_string(),
            ..Reference::default()
        }
    }

    #[test]
    fn whdload_names_end_before_the_version() {
        assert_eq!(
            Reference::whdload_name("Turrican2_v2.3_0029.lha"),
            "Turrican2"
        );
        assert_eq!(
            Reference::whdload_name("game/_hacks/Turrican2_v1.21_AGA.lha"),
            "Turrican2"
        );
        assert_eq!(
            Reference::whdload_name("Turrican2_v2.1-B_0029"),
            "Turrican2"
        );
        assert_eq!(Reference::whdload_name("Lotus96k-WHDL"), "Lotus96k-WHDL");
        assert_eq!(Reference::whdload_name("St.Dragon_v1.0.lha"), "St.Dragon");
    }

    #[test]
    fn brackets_stay_when_they_name_another_product() {
        assert_eq!(
            Reference::clean_title("Pinball Fntsies [AGA] (NTSC)"),
            "Pinball Fntsies"
        );
        assert_eq!(
            Reference::clean_title("Turrican 2 (Demo)"),
            "Turrican 2 (Demo)"
        );
        assert_eq!(
            Reference::key("Superfrog (Intro)").full.as_ref(),
            "superfrog intro"
        );
        assert_eq!(Reference::key("Ninja (Psygnosis)").full.as_ref(), "ninja");
    }

    #[test]
    fn shared_ids_join_references_into_one_game() {
        let index = ReferenceIndex::new(vec![
            reference(
                "Turrican II: The Final Fight",
                &["av:turrican2", "hol:1535", "lemon:1081"],
            ),
            reference(
                "Turrican II",
                &["av:turrican2cdtv", "hol:1536", "lemon:1081"],
            ),
            Reference {
                year: Some(Year(1991)),
                ..reference("Turrican 2", &["wd:Q2269628", "hol:1536"])
            },
        ]);
        let game = index.get(&id("wd:Q2269628")).unwrap();
        assert_eq!(game.id, id("hol:1535"));
        assert_eq!(game.title, "Turrican II: The Final Fight");
        assert_eq!(game.year, Some(Year(1991)));
        for other in ["av:turrican2cdtv", "lemon:1081", "hol:1536"] {
            assert_eq!(index.get(&id(other)).unwrap().id, game.id);
        }
    }

    #[test]
    fn a_wrong_id_does_not_join_unlike_titles() {
        let index = ReferenceIndex::new(vec![
            reference(
                "Monkey Island 2: LeChuck's Revenge",
                &["av:mi2", "hol:1860"],
            ),
            reference(
                "Discovery & Data Disks",
                &["av:discovery", "hol:1860", "lemon:4730"],
            ),
            // AmigaVision's own ids join versions whatever their titles.
            reference("Defender of the Crown II", &["av:dotc2", "hol:2001"]),
            reference("Verteidiger der Krone II", &["av:dotc2de", "av:dotc2"]),
        ]);
        let discovery = index.get(&id("av:discovery")).unwrap();
        assert_eq!(discovery.id, id("lemon:4730"));
        assert_eq!(
            index.get(&id("hol:1860")).unwrap().title,
            "Monkey Island 2: LeChuck's Revenge"
        );
        assert_eq!(index.get(&id("av:dotc2de")).unwrap().id, id("hol:2001"));
    }

    #[test]
    fn sequels_that_share_a_wrong_id_stay_apart() {
        let index = ReferenceIndex::new(vec![
            reference("Rick Dangerous", &["wd:Q1872394", "lemon:894"]),
            reference("Rick Dangerous II", &["wd:Q3935000", "lemon:894"]),
            reference("Pinball Dreams", &["wd:Q7194777", "hol:1648"]),
            reference("Pinball Dreams CD32", &["av:pinballdreamscd32", "hol:1648"]),
        ]);
        let game = |text: &str| index.get(&id(text)).unwrap();
        assert_eq!(game("wd:Q3935000").title, "Rick Dangerous II");
        assert_ne!(game("wd:Q1872394").id, game("wd:Q3935000").id);
        assert_eq!(
            game("av:pinballdreamscd32").id,
            game("wd:Q7194777").id,
            "the number of a machine is no part of the name"
        );
    }

    #[test]
    fn installs_join_where_they_name_one_game() {
        let install = |title: &str, archive: &str, folder: &str| Reference {
            archive: Some(archive.to_string()),
            install: Some(format!("{}/{folder}", Reference::whdload_name(archive))),
            ids: vec![id(&format!("whdload:{}", Reference::whdload_name(archive)))],
            title: title.to_string(),
            slaves: vec![folder.to_string()],
            ..Reference::default()
        };
        let game = Reference {
            archive: Some("Odyssey_v2.1_2854".into()),
            ..install("Odyssey", "Odyssey_v2.1_2854", "Odyssey")
        };
        let demo = Reference {
            archive: Some("Odyssey_v1.1_Alcatraz".into()),
            ..install("Odyssey", "Odyssey_v1.1_Alcatraz", "Odyssey")
        };
        let mut references = vec![
            Reference {
                ids: [game.ids.clone(), vec![id("hol:2278")]].concat(),
                ..game
            },
            Reference {
                ids: [demo.ids.clone(), vec![id("pouet:398")]].concat(),
                ..demo
            },
            install("Odyssey", "Odyssey_v1.1_Alcatraz", "Odyssey"),
            install("Odyssey", "Odyssey_v2.0_0195", "Odyssey"),
            install("Agony", "Agony_v2.1_0960", "Agony"),
            install("Agony (NTSC)", "Agony_v2.1_NTSC_2701", "AgonyNTSC"),
        ];
        references[2].hashes = vec![[1; 20]];
        let index = ReferenceIndex::new(references);

        // The same archive joins the demo; an older archive of either cannot be placed.
        assert_eq!(index.by_hash(&[1; 20]).unwrap().id, id("pouet:398"));
        assert_eq!(index.by_slave("Odyssey.slave").len(), 3);
        assert!(index.get(&id("install:Odyssey/Odyssey")).is_some());
        // Installs of one WHDLoad name that no curated entry has are one game.
        assert_eq!(index.by_slave("AgonyNTSC.Slave"), index.by_slave("agony"));
        assert_eq!(index.by_slave("agony")[0].id, id("whdload:Agony"));
    }

    #[test]
    fn lookups_by_title_and_search() {
        let index = ReferenceIndex::new(vec![
            reference("Monkey Island 2: LeChuck's Revenge", &["av:mi2"]),
            reference("The Secret of Monkey Island", &["av:mi1"]),
            reference("Mr. Monkey", &["av:mr"]),
        ]);
        assert_eq!(
            index.by_title(&TitleKey::of("Monkey Island 2"))[0].id,
            id("av:mi2")
        );
        assert_eq!(
            index.by_title(&TitleKey::of("Secret of Monkey Island, The"))[0].id,
            id("av:mi1")
        );
        assert!(index.by_title(&TitleKey::of("Monkey Island 3")).is_empty());
        let found: Vec<&str> = index
            .search("monkey")
            .iter()
            .map(|game| game.title.as_str())
            .collect();
        assert_eq!(
            found,
            [
                "Monkey Island 2: LeChuck's Revenge",
                "Mr. Monkey",
                "The Secret of Monkey Island"
            ]
        );
        assert!(index.search("").is_empty());
    }

    #[test]
    fn the_sample_data_joins_both_sources() {
        let (_, _, index) = sample();
        let turrican2 = index
            .get(&id("av:game--turrican2cdtv--turrican2cdtv"))
            .unwrap();
        assert_eq!(turrican2.id, id("hol:1535"));
        assert_eq!(turrican2.title, "Turrican II: The Final Fight");
        assert!(turrican2.ids.contains(&id("whdload:Turrican2")));
        // An archive that AmigaVision does not list joins by its install.
        assert_eq!(
            index
                .by_hash(&sha1("256185084db3d42d845acb180fbe8782ed93acd3"))
                .unwrap()
                .id,
            turrican2.id
        );
        assert_eq!(index.by_slave("Turrican2AGA.slave")[0].id, turrican2.id);
        assert_eq!(index.get(&id("whdload:Agony")).unwrap().title, "Agony");
    }
}
