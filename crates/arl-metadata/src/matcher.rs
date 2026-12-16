use std::sync::Arc;

use arl_model::{Format, KnownId, MatchMethod, MatchState, ParsedName, TitleKey};

use crate::index::Entry;
use crate::{Clues, ReferenceIndex};

/// Identifies a game in the reference index: embedded id, hash, slave name, exact title, fuzzy.
pub struct Matcher {
    index: Arc<ReferenceIndex>,
    /// The steps in order (Chain of Responsibility); the first that is sure ends the chain.
    steps: Vec<Box<dyn Step>>,
}

impl Matcher {
    /// At most this many candidates are offered.
    pub const CANDIDATES: usize = 5;

    pub fn new(index: Arc<ReferenceIndex>) -> Matcher {
        Matcher {
            index,
            steps: vec![
                Box::new(EmbeddedId),
                Box::new(Hash),
                Box::new(WhdloadName),
                Box::new(ExactTitle),
                Box::new(Fuzzy),
            ],
        }
    }

    /// The match state and, when unsure, the candidates, the likeliest first.
    pub fn matches(&self, clues: &Clues) -> (MatchState, Vec<KnownId>) {
        let mut candidates: Vec<KnownId> = Vec::new();
        for step in &self.steps {
            match step.check(clues, &self.index) {
                Finding::Sure(known, score) => {
                    let method = step.method();
                    return (
                        MatchState::Sure {
                            known,
                            method,
                            score,
                        },
                        Vec::new(),
                    );
                }
                Finding::Unsure(found) => {
                    for id in found {
                        if !candidates.contains(&id) {
                            candidates.push(id);
                        }
                    }
                }
            }
        }
        // "Sid Meier's Civilization": the title without the name of the person before it.
        if let Some(title) = Matcher::unowned(&clues.name.title) {
            let mut name = clues.name.clone();
            name.title = title.to_string();
            let (state, found) = self.matches(&Clues {
                name,
                ..clues.clone()
            });
            if let MatchState::Sure { .. } = state {
                return (state, found);
            }
            for id in found {
                if !candidates.contains(&id) {
                    candidates.push(id);
                }
            }
        }
        candidates.truncate(Matcher::CANDIDATES);
        let state = if candidates.is_empty() {
            MatchState::Unknown
        } else {
            MatchState::Unsure
        };
        (state, candidates)
    }

    /// The title after a person's name in the possessive, two or three words long: "Civilization"
    /// for "Sid Meier's Civilization", none for "Dragon's Lair".
    fn unowned(title: &str) -> Option<&str> {
        let (owner, rest) = ["'s ", "’s "]
            .iter()
            .find_map(|mark| title.split_once(mark))?;
        let words = owner.split_whitespace().count();
        let rest = rest.trim();
        ((2..=3).contains(&words) && rest.contains(char::is_alphanumeric)).then_some(rest)
    }
}

/// What a step found.
enum Finding {
    /// The game, and how sure the step is (0–1).
    Sure(KnownId, f32),
    /// Games it may be, the likeliest first; none when the step found nothing.
    Unsure(Vec<KnownId>),
}

impl Finding {
    /// Sure when the games found are one, else they are candidates.
    fn of(index: &ReferenceIndex, found: Vec<u32>) -> Finding {
        let mut ids: Vec<KnownId> = Vec::with_capacity(found.len());
        for n in found {
            let id = &index.entries[n as usize].game.id;
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
        match ids.len() {
            1 => Finding::Sure(ids.remove(0), 1.0),
            _ => Finding::Unsure(ids),
        }
    }
}

/// One way to identify a copy.
trait Step: Send + Sync {
    fn method(&self) -> MatchMethod;
    fn check(&self, clues: &Clues, index: &ReferenceIndex) -> Finding;
}

/// Ids in an existing Pegasus file or `igame.data`. An id the index does not know still names
/// the game: it may be in a later version of the data.
struct EmbeddedId;

impl Step for EmbeddedId {
    fn method(&self) -> MatchMethod {
        MatchMethod::EmbeddedId
    }

    fn check(&self, clues: &Clues, index: &ReferenceIndex) -> Finding {
        let mut found: Vec<KnownId> = Vec::new();
        for id in &clues.embedded_ids {
            if let Some(game) = index.get(id).filter(|game| !found.contains(&game.id)) {
                found.push(game.id.clone());
            }
        }
        match (found.len(), clues.embedded_ids.first()) {
            (1, _) => Finding::Sure(found.remove(0), 1.0),
            (0, Some(first)) => Finding::Sure(first.clone(), 1.0),
            _ => Finding::Unsure(found),
        }
    }
}

/// SHA-1 of the archive or of the disk images.
struct Hash;

impl Step for Hash {
    fn method(&self) -> MatchMethod {
        MatchMethod::Hash
    }

    fn check(&self, clues: &Clues, index: &ReferenceIndex) -> Finding {
        let found: Vec<u32> = clues
            .hashes
            .iter()
            .filter_map(|hashes| hashes.sha1.as_ref())
            .filter_map(|sha1| index.hash_entry(sha1))
            .collect();
        Finding::of(index, found)
    }
}

/// The names of the slaves, and of the archive or folder of a WHDLoad install, by compact key.
struct WhdloadName;

impl Step for WhdloadName {
    fn method(&self) -> MatchMethod {
        MatchMethod::WhdloadName
    }

    fn check(&self, clues: &Clues, index: &ReferenceIndex) -> Finding {
        // A name that several games share ("GenericKick31") says nothing, a few are candidates.
        const FEW: usize = 3;
        let archive = (clues.format == Format::Whdload).then_some(clues.name.title.as_str());
        let mut found: Vec<u32> = Vec::new();
        let mut shared: Vec<u32> = Vec::new();
        for name in clues.slaves.iter().map(String::as_str).chain(archive) {
            match index.slave_entries(name) {
                [one] => found.push(*one),
                some if some.len() <= FEW => shared.extend(some),
                _ => {}
            }
        }
        if found.is_empty() {
            found = shared;
        }
        found.sort_unstable();
        Finding::of(index, found)
    }
}

/// The title as the file name gives it, with the year or publisher agreeing.
struct ExactTitle;

impl Step for ExactTitle {
    fn method(&self) -> MatchMethod {
        MatchMethod::Title
    }

    fn check(&self, clues: &Clues, index: &ReferenceIndex) -> Finding {
        let name = &clues.name;
        let key = TitleKey::of(&name.title);
        if key.compact.is_empty() || name.year.is_none() && name.publisher.is_none() {
            return Finding::Unsure(Vec::new());
        }
        let agreeing: Vec<u32> = index
            .title_entries(&key)
            .into_iter()
            .filter(|&n| {
                let entry = &index.entries[n as usize];
                name.year.is_some_and(|year| entry.has_year(year))
                    || name
                        .publisher
                        .as_deref()
                        .is_some_and(|publisher| entry.has_maker(publisher))
            })
            .collect();
        // The whole title first; then the name without its subtitle: "Monkey Island 2".
        let whole: Vec<u32> = agreeing
            .iter()
            .copied()
            .filter(|&n| {
                let entry = &index.entries[n as usize];
                entry
                    .keys
                    .iter()
                    .any(|known| known.full == key.full || known.compact == key.compact)
            })
            .collect();
        if !whole.is_empty() {
            return Finding::of(index, ExactTitle::likeliest(index, name, whole));
        }
        let short: Vec<u32> = agreeing
            .iter()
            .copied()
            .filter(|&n| {
                index.entries[n as usize]
                    .keys
                    .iter()
                    .any(|known| known.main == key.full)
            })
            .collect();
        if !short.is_empty() {
            return Finding::of(index, short);
        }
        // Another subtitle of the same release: "Dune II - The Battle for Arrakis" (US) is "Dune II:
        // The Building of a Dynasty" (Europe).
        let other: Vec<u32> = agreeing
            .into_iter()
            .filter(|&n| {
                key.main != key.full
                    && index.entries[n as usize]
                        .keys
                        .iter()
                        .any(|known| known.main == key.main && known.main != known.full)
            })
            .collect();
        Finding::of(index, ExactTitle::likeliest(index, name, other))
    }
}

impl ExactTitle {
    /// Of several games with the title, those that agree on the year, then also on the publisher,
    /// then those named without a note in brackets: "Bloodwych", not "Bloodwych (The Extended
    /// Levels)"; "Cannon Fodder" of 1993, not the new campaign of 2008 by the same publisher.
    fn likeliest(index: &ReferenceIndex, name: &ParsedName, found: Vec<u32>) -> Vec<u32> {
        let entry = |n: &u32| &index.entries[*n as usize];
        let year = |n: &u32| name.year.is_some_and(|year| entry(n).has_year(year));
        let maker = |n: &u32| {
            (name.publisher.as_deref()).is_some_and(|publisher| entry(n).has_maker(publisher))
        };
        let plain = |n: &u32| !entry(n).game.title.contains(['(', '[']);
        let mut found = found;
        for test in [&year as &dyn Fn(&u32) -> bool, &maker, &plain] {
            if found.len() < 2 {
                break;
            }
            let kept: Vec<u32> = found.iter().copied().filter(|n| test(n)).collect();
            if !kept.is_empty() {
                found = kept;
            }
        }
        found
    }
}

/// Similar titles: sure at 0.92 with a gap of 0.05 to the next, candidates from 0.75.
struct Fuzzy;

impl Fuzzy {
    /// How alike a copy's title is to a known one (0–1). Titles whose numbers differ stay below
    /// the sure score: "Turrican 2" is never "Turrican 3".
    fn similarity(local: &TitleKey, known: &TitleKey) -> f32 {
        const DIFFERENT_NUMBERS: f32 = 0.8;
        let local_numbers = Entry::numbers(&local.full);
        let capped = |score: f32, text: &str| {
            if Entry::numbers(text) == local_numbers {
                score
            } else {
                score.min(DIFFERENT_NUMBERS)
            }
        };
        let full = Fuzzy::ratio(&Fuzzy::sorted(&local.full), &Fuzzy::sorted(&known.full))
            .max(Fuzzy::ratio(&local.compact, &known.compact));
        let mut score = capped(full, &known.full);
        if known.main != known.full {
            // The copy's name may lack the subtitle; a little less sure than the whole title.
            score = score.max(capped(
                0.95 * Fuzzy::ratio(&local.full, &known.main),
                &known.main,
            ));
        }
        score
    }

    /// The words in order, so that word order does not count.
    fn sorted(text: &str) -> String {
        let mut words: Vec<&str> = text.split(' ').collect();
        words.sort_unstable();
        words.join(" ")
    }

    /// 1 − Levenshtein distance / length of the longer text; 0 when the lengths alone rule out 0.75.
    fn ratio(a: &str, b: &str) -> f32 {
        let a: Vec<char> = a.chars().collect();
        let b: Vec<char> = b.chars().collect();
        let longer = a.len().max(b.len());
        if longer == 0 || a.len().abs_diff(b.len()) * 4 > longer {
            return 0.0;
        }
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for (i, &x) in a.iter().enumerate() {
            let mut diagonal = row[0];
            row[0] = i + 1;
            for (j, &y) in b.iter().enumerate() {
                let next = (diagonal + usize::from(x != y))
                    .min(row[j] + 1)
                    .min(row[j + 1] + 1);
                diagonal = row[j + 1];
                row[j + 1] = next;
            }
        }
        1.0 - row[b.len()] as f32 / longer as f32
    }

    /// The score of a known game: its most similar title, with the year and publisher.
    fn score(key: &TitleKey, clues: &Clues, entry: &Entry) -> f32 {
        const AGREES: f32 = 0.03;
        const YEAR_DIFFERS: f32 = 0.05;
        let mut score = entry
            .keys
            .iter()
            .map(|known| Fuzzy::similarity(key, known))
            .fold(0.0, f32::max);
        if let Some(year) = clues.name.year.filter(|_| !entry.years.is_empty()) {
            score += if entry.has_year(year) {
                AGREES
            } else {
                -YEAR_DIFFERS
            };
        }
        if clues
            .name
            .publisher
            .as_deref()
            .is_some_and(|publisher| entry.has_maker(publisher))
        {
            score += AGREES;
        }
        score.min(1.0)
    }
}

impl Step for Fuzzy {
    fn method(&self) -> MatchMethod {
        MatchMethod::Fuzzy
    }

    fn check(&self, clues: &Clues, index: &ReferenceIndex) -> Finding {
        const SURE: f32 = 0.92;
        const GAP: f32 = 0.05;
        const CANDIDATE: f32 = 0.75;
        let key = TitleKey::of(&clues.name.title);
        if key.compact.is_empty() {
            return Finding::Unsure(Vec::new());
        }
        let mut scored: Vec<(f32, u32)> = index
            .similar_entries(&key)
            .into_iter()
            .map(|n| (Fuzzy::score(&key, clues, &index.entries[n as usize]), n))
            .filter(|&(score, _)| score >= CANDIDATE)
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let id = |n: u32| index.entries[n as usize].game.id.clone();
        match scored.as_slice() {
            [(best, n), rest @ ..]
                if *best >= SURE && rest.first().is_none_or(|next| best - next.0 >= GAP) =>
            {
                Finding::Sure(id(*n), *best)
            }
            _ => Finding::Unsure(
                scored
                    .iter()
                    .take(Matcher::CANDIDATES)
                    .map(|&(_, n)| id(n))
                    .collect(),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use arl_formats::FileName;
    use arl_model::{Hashes, ParsedName};

    use super::*;
    use crate::Reference;
    use crate::index::tests::{sample, sha1};

    fn id(text: &str) -> KnownId {
        KnownId(text.into())
    }

    fn clues(file: &str) -> Clues {
        let format = if file.ends_with(".lha") {
            Format::Whdload
        } else {
            Format::Floppy
        };
        Clues {
            name: FileName::parse(file).name,
            format,
            slaves: Vec::new(),
            hashes: Vec::new(),
            embedded_ids: Vec::new(),
        }
    }

    fn nameless() -> Clues {
        Clues {
            name: ParsedName::default(),
            ..clues("")
        }
    }

    fn matcher() -> Matcher {
        Matcher::new(Arc::new(sample().2))
    }

    /// The game a sure match found, with the method and score.
    fn sure(matcher: &Matcher, clues: &Clues) -> (String, MatchMethod, f32) {
        match matcher.matches(clues) {
            (
                MatchState::Sure {
                    known,
                    method,
                    score,
                },
                candidates,
            ) => {
                assert!(candidates.is_empty());
                (
                    matcher
                        .index
                        .get(&known)
                        .map_or(known.0.to_string(), |game| game.title.clone()),
                    method,
                    score,
                )
            }
            other => panic!("not sure: {other:?}"),
        }
    }

    /// The titles of the candidates of an unsure match.
    fn unsure(matcher: &Matcher, clues: &Clues) -> Vec<String> {
        match matcher.matches(clues) {
            (MatchState::Unsure, candidates) => candidates
                .iter()
                .map(|known| matcher.index.get(known).unwrap().title.clone())
                .collect(),
            other => panic!("not unsure: {other:?}"),
        }
    }

    #[test]
    fn embedded_ids_name_the_game() {
        let matcher = matcher();
        let embedded = |ids: &[&str]| Clues {
            embedded_ids: ids.iter().map(|text| id(text)).collect(),
            ..nameless()
        };
        let (state, _) = matcher.matches(&embedded(&["hol:1536"]));
        assert_eq!(
            state,
            MatchState::Sure {
                known: id("hol:1535"),
                method: MatchMethod::EmbeddedId,
                score: 1.0
            }
        );
        // An id the data does not know yet still names the game.
        let (state, _) = matcher.matches(&embedded(&["hol:99999"]));
        assert!(matches!(state, MatchState::Sure { known, .. } if known == id("hol:99999")));
        let titles = unsure(&matcher, &embedded(&["hol:1535", "hol:1537"]));
        assert_eq!(titles, ["Turrican II: The Final Fight", "Turrican 3"]);
    }

    #[test]
    fn a_hash_names_the_game() {
        let matcher = matcher();
        let clues = Clues {
            hashes: vec![Hashes {
                sha1: Some(sha1("256185084db3d42d845acb180fbe8782ed93acd3")),
                ..Hashes::default()
            }],
            ..clues("Unknown Name.lha")
        };
        assert_eq!(
            sure(&matcher, &clues),
            (
                "Turrican II: The Final Fight".to_string(),
                MatchMethod::Hash,
                1.0
            )
        );
    }

    #[test]
    fn slave_and_archive_names_name_the_game() {
        let matcher = matcher();
        let slave = Clues {
            slaves: vec!["Turrican2CDTV/Turrican2CDTV.Slave".into()],
            ..nameless()
        };
        let (title, method, _) = sure(&matcher, &slave);
        assert_eq!(
            (title.as_str(), method),
            ("Turrican II: The Final Fight", MatchMethod::WhdloadName)
        );
        // Only Amiberry's database knows Agony here.
        assert_eq!(
            sure(&matcher, &clues("Agony_v2.1_NTSC_2701.lha")),
            ("Agony".to_string(), MatchMethod::WhdloadName, 1.0)
        );
        // A game and a demo share the slave's name.
        let shared = Clues {
            slaves: vec!["Odyssey.slave".into()],
            ..nameless()
        };
        assert_eq!(unsure(&matcher, &shared), ["Odyssey", "Odyssey"]);
    }

    #[test]
    fn of_several_games_with_the_title_the_likeliest_is_sure() {
        let game = |title: &str, id: &str, year: u16, publisher: &str| Reference {
            ids: vec![KnownId(id.into())],
            title: title.into(),
            year: Some(arl_model::Year(year)),
            publisher: Some(publisher.into()),
            ..Reference::default()
        };
        let matcher = Matcher::new(Arc::new(ReferenceIndex::new(vec![
            game("Bloodwych", "hol:157", 1989, "Image Works"),
            game(
                "Bloodwych (The Extended Levels)",
                "hol:158",
                1989,
                "Image Works",
            ),
            game("Cannon Fodder", "hol:2917", 1993, "Virgin"),
            game(
                "Cannon Fodder (50 fps)",
                "av:cannonfodder50fps",
                2026,
                "Virgin",
            ),
            game("Tetris (Mirrorsoft)", "hol:1358", 1987, "Mirrorsoft"),
            game("Tetris (Infogrames)", "hol:1359", 1988, "Infogrames"),
            game("Civilization", "hol:3030", 1991, "MicroProse"),
            game(
                "Dune II: The Building of a Dynasty",
                "hol:440",
                1993,
                "Virgin",
            ),
        ])));
        for (file, title) in [
            ("Bloodwych (1989)(Image Works).adf", "Bloodwych"),
            (
                "Cannon Fodder (1993)(Virgin)(Disk 1 of 3).adf",
                "Cannon Fodder",
            ),
            ("Tetris (1988)(Mirrorsoft).adf", "Tetris (Mirrorsoft)"),
            (
                "Sid Meier's Civilization (1992)(MicroProse)(Disk 1 of 4).adf",
                "Civilization",
            ),
            (
                "Dune II - The Battle for Arrakis (1993)(Virgin)(Disk 1 of 3).adf",
                "Dune II: The Building of a Dynasty",
            ),
        ] {
            assert_eq!(sure(&matcher, &clues(file)).0, title, "{file}");
        }
        assert_eq!(Matcher::unowned("Sid Meier's Pirates!"), Some("Pirates!"));
        assert_eq!(Matcher::unowned("Dragon's Lair"), None);
    }

    #[test]
    fn an_exact_title_needs_the_year_or_publisher() {
        let matcher = matcher();
        let (title, method, _) = sure(
            &matcher,
            &clues("Turrican II - The Final Fight (1991)(Rainbow Arts)(Disk 1 of 2).adf"),
        );
        assert_eq!(
            (title.as_str(), method),
            ("Turrican II: The Final Fight", MatchMethod::Title)
        );
        let (title, method, _) = sure(
            &matcher,
            &clues("Secret of Monkey Island, The (1990)(Lucasfilm)(Disk 1 of 4).adf"),
        );
        assert_eq!(
            (title.as_str(), method),
            ("The Secret of Monkey Island", MatchMethod::Title)
        );
        // Without the subtitle, and by the publisher alone.
        let (title, method, _) = sure(
            &matcher,
            &clues("Monkey Island 2 (1992)(LucasArts)(Disk 1 of 11).adf"),
        );
        assert_eq!(
            (title.as_str(), method),
            ("Monkey Island 2: LeChuck's Revenge", MatchMethod::Title)
        );
        let (title, method, _) = sure(
            &matcher,
            &clues("Lotus III - The Ultimate Challenge (19xx)(Gremlin).adf"),
        );
        assert_eq!(
            (title.as_str(), method),
            ("Lotus III: The Ultimate Challenge", MatchMethod::Title)
        );
        // A game with the wrong hol id of another stays apart from it.
        let (title, _, _) = sure(&matcher, &clues("Discovery (1992)(Impressions).adf"));
        assert_eq!(title, "Discovery & Data Disks");
    }

    #[test]
    fn similar_titles_are_sure_from_092() {
        let matcher = matcher();
        let (title, method, score) = sure(&matcher, &clues("Lemmings 2 - The Tribe.adf"));
        assert_eq!(
            (title.as_str(), method),
            ("Lemmings 2: The Tribes", MatchMethod::Fuzzy)
        );
        assert!((0.92..1.0).contains(&score));
        assert_eq!(
            sure(&matcher, &clues("Turrican 3.adf")),
            ("Turrican 3".to_string(), MatchMethod::Fuzzy, 1.0)
        );
    }

    #[test]
    fn a_differing_number_never_matches() {
        let matcher = matcher();
        assert_eq!(
            sure(&matcher, &clues("Turrican 2.adf")).0,
            "Turrican II: The Final Fight"
        );
        assert_eq!(
            sure(&matcher, &clues("Turrican 3 (1993)(Rainbow Arts).adf")).0,
            "Turrican 3"
        );
        let titles = unsure(&matcher, &clues("Turrican 4.adf"));
        assert!(titles.iter().all(|title| title.starts_with("Turrican")));
        let titles = unsure(&matcher, &clues("Lotus 4 (1993)(Gremlin).adf"));
        assert!(!titles.is_empty());

        let only = ReferenceIndex::new(vec![Reference {
            ids: vec![id("hol:1537")],
            title: "Turrican 3".into(),
            ..Reference::default()
        }]);
        let matcher = Matcher::new(Arc::new(only));
        for name in [
            "Turrican 2 (1991)(Rainbow Arts).adf",
            "Turrican II.adf",
            "Turrican.adf",
        ] {
            assert_eq!(unsure(&matcher, &clues(name)), ["Turrican 3"], "{name}");
        }
    }

    #[test]
    fn unsure_cases_give_candidates() {
        let matcher = matcher();
        assert_eq!(
            unsure(&matcher, &clues("Pinball Fantasy.adf")),
            ["Pinball Fantasies"]
        );
        assert_eq!(
            unsure(&matcher, &clues("Turican 2.adf"))[0],
            "Turrican II: The Final Fight"
        );
        // A game and a demo of the same title (and an older archive of either).
        let titles = unsure(&matcher, &clues("Rampage.adf"));
        assert!(titles.len() >= 2 && titles.iter().all(|title| title == "Rampage"));
        assert_eq!(
            matcher.matches(&clues("Something Else Entirely.adf")),
            (MatchState::Unknown, Vec::new())
        );
        assert_eq!(
            matcher.matches(&nameless()),
            (MatchState::Unknown, Vec::new())
        );
    }
}
