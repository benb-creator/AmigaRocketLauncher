use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use arl_model::{GenreId, TitleKey};
use serde::Deserialize;

use crate::ProviderError;

/// The genre tree of `metadata.md` 3.3, read from `data/db/genres.json`.
pub struct GenreTree {
    genres: Vec<GenreId>,
    /// The English names, in the order of `genres`.
    names: Vec<String>,
    index: HashMap<Arc<str>, usize>,
}

impl GenreTree {
    /// The genre of games no rule places: compilations and labels such as "Action" alone.
    pub const OTHER: &'static str = "other";

    /// Reads `{"format": 1, "genres": [{"id": "shooter/shmup", "name": "Shoot 'em up"}, …]}`,
    /// parents before their children.
    pub fn from_json(text: &str) -> Result<GenreTree, ProviderError> {
        #[derive(Deserialize)]
        struct File {
            format: u32,
            genres: Vec<Entry>,
        }
        #[derive(Deserialize)]
        struct Entry {
            id: String,
            name: String,
        }

        let file: File = serde_json::from_str(text)
            .map_err(|error| ProviderError::Format(format!("genre tree: {error}")))?;
        if file.format != 1 {
            return Err(ProviderError::Format(format!(
                "genre tree format {}",
                file.format
            )));
        }
        let mut tree = GenreTree {
            genres: Vec::with_capacity(file.genres.len()),
            names: Vec::with_capacity(file.genres.len()),
            index: HashMap::with_capacity(file.genres.len()),
        };
        for entry in file.genres {
            let id = entry.id.as_str();
            let valid = id.split('/').all(|part| {
                !part.is_empty()
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            });
            let parent_known = id
                .rsplit_once('/')
                .is_none_or(|(parent, _)| tree.index.contains_key(parent));
            if !valid || !parent_known || tree.index.contains_key(id) || entry.name.is_empty() {
                return Err(ProviderError::Format(format!("genre tree: entry {id:?}")));
            }
            let id: Arc<str> = entry.id.into();
            tree.index.insert(id.clone(), tree.genres.len());
            tree.genres.push(GenreId(id));
            tree.names.push(entry.name);
        }
        Ok(tree)
    }

    /// All genres, parents before children.
    pub fn all(&self) -> &[GenreId] {
        &self.genres
    }

    pub fn parent(&self, genre: &GenreId) -> Option<GenreId> {
        let (parent, _) = genre.0.rsplit_once('/')?;
        self.get(parent).cloned()
    }

    /// The genre's English name, which is also the key of its name in translated text tables; the
    /// id for a genre the tree does not have.
    pub fn name_key<'a>(&'a self, genre: &'a GenreId) -> &'a str {
        self.index
            .get(&genre.0)
            .map_or(&genre.0, |&at| &self.names[at])
    }

    fn get(&self, id: &str) -> Option<&GenreId> {
        self.index.get(id).map(|&at| &self.genres[at])
    }

    /// The level-1 genre a genre belongs to: "shooter" for "shooter/shmup/vertical".
    pub(crate) fn top(genre: &GenreId) -> &str {
        genre.0.split('/').next().unwrap_or_default()
    }
}

/// Maps the genre labels of providers to genres (keyword rules of `metadata.md` 3.4).
pub struct GenreMapper {
    tree: Arc<GenreTree>,
    rules: Vec<Rule>,
}

/// A rule of `metadata.md` 3.4: labels with a key of `main`, and of `with` where it is not empty,
/// map to `genre`. Rules with the same `main` are one family, of which only the first match counts.
struct Rule {
    /// Keys, separated by spaces.
    main: &'static str,
    with: &'static str,
    /// The rule's leaf, or its nearest ancestor in the tree.
    genre: Option<GenreId>,
    /// Applies only when nothing matched before.
    alone: bool,
}

/// A word or a run of words of a label, joined: "shootemup" for "Shoot 'em up".
struct Key {
    text: String,
    label: usize,
    words: Range<usize>,
}

impl GenreMapper {
    const ID_LABEL: &'static str = "genre:";

    pub fn new(tree: Arc<GenreTree>) -> GenreMapper {
        // Keys are the folded words of a label and runs of up to four of them, joined; German
        // compounds also give their parts ("Rennspiel": renn, spiel).
        const SHMUP: &str = "shootemup shootemups shmup scrollingshooter";
        const SHOOTER: &str = "shooter shooters shooting baller ballerspiel";
        const HORIZONTAL: &str = "horizontal horizontally sideways sidescrolling";
        const VERTICAL: &str = "vertical vertically";
        const RUN_AND_GUN: &str = "runandgun runngun";
        const PLATFORM: &str =
            "platform platforms platformer plattform jumpandrun jumpnrun jumprun";
        const TOP_DOWN: &str = "topdown overhead isometric isometrisch";
        const FIRST_PERSON: &str = "firstperson 1stperson 3d ego egoshooter fps";
        const GALLERY: &str = "lightgun gallery target shootinggallery";
        const BEAT_EM_UP: &str = "beatemup beatemups brawler prugel";
        const FIGHTING: &str = "fighting fighter kampfspiel";
        const BAT_AND_BALL: &str = "batandball breakout ballandpaddle";
        const PINBALL: &str = "pinball flipper";
        const MAZE: &str = "maze mazes labyrinth";
        const ACTION: &str = "action aktion";
        const QUICK: &str = "action aktion reaction reaktion realtime";
        const PUZZLE: &str = "puzzle puzzles denkspiel denk knobelspiel knobel logic logik";
        const FLIP_SCREEN: &str = "flipscreen singlescreen flickscreen";
        const CINEMATIC: &str = "climber climbing cinematic rotoscoped rotoscoping";
        const CUTE: &str = "cute jumponthings jumpandrun jumpnrun jumprun mascot";
        const ACTION_ADVENTURE: &str = "actionadventure actionabenteuer";
        const ADVENTURE: &str = "adventure adventures abenteuer";
        const POINT_AND_CLICK: &str = "pointandclick pointnclick pointclick";
        const TEXT: &str = "text textadventure interactivefiction";
        const OTHER_ADVENTURE: &str =
            "visualnovel interactivemovie graphicadventure grafikadventure";
        const RPG: &str = "rpg rpgs roleplaying roleplay rollenspiel crpg";
        const DUNGEON: &str = "firstperson dungeon dungeoncrawl dungeoncrawler 3d";
        const DUNGEON_CRAWL: &str = "dungeoncrawl dungeoncrawler";
        const WARGAME: &str = "wargame wargames kriegsspiel";
        const STRATEGY: &str = "strategy strategic strategie";
        const REAL_TIME: &str = "realtime rts echtzeit godgame godgames";
        const GOD_GAME: &str = "godgame godgames rts echtzeitstrategie";
        const TURN_BASED: &str = "turnbased 4x rundenbasiert rundenstrategie";
        const FOUR_X: &str = "4x rundenstrategie";
        const MANAGEMENT: &str = "management manager trading trade handel economy economic \
            business wirtschaft wirtschafts wirtschaftssimulation wirtschaftsimulation aufbau \
            tycoon";
        const TACTICS: &str = "tactical tactics squad taktik taktisch";
        const FLIGHT: &str = "flight flightsim flug flugsimulator flugsimulation";
        const SPACE: &str = "space weltraum";
        const SIMULATION: &str = "simulation simulations simulator simulators sim simulationen";
        const VEHICLES: &str = "tank tanks panzer submarine submarines uboot boat boats boot ship \
            ships schiff naval vehicle vehicles train trains truck";
        const LIFE: &str = "life leben";
        const RACING: &str = "racing racer race races rennspiel renn rennen autorennen driving \
            drive fahren formel formula f1 motorsport rally rallye kart";
        const MOTORBIKES: &str = "motorbike motorbikes motorcycle motorcycles motorrad bike bikes \
            boat boats powerboat jetski motocross";
        const COMBAT: &str = "combat vehicularcombat carcombat";
        const VEHICULAR_COMBAT: &str = "vehicularcombat carcombat";
        const TEAM: &str = "americanfootball basketball icehockey eishockey hockey rugby cricket \
            baseball volleyball handball teamsport";
        const FOOTBALL: &str = "football soccer fussball";
        const GOLF_CUE_TARGET: &str =
            "golf minigolf snooker pool billiards billard darts bowling bowls kegeln";
        const RACKET: &str = "tennis squash tabletennis tischtennis badminton pingpong";
        const COMBAT_SPORTS: &str = "boxing boxen wrestling ringen kickboxing";
        const MULTI_EVENT: &str = "olympics olympic olympia olympiade winter wintersport skiing \
            ski athletics leichtathletik decathlon zehnkampf multievent extreme skateboard \
            skateboarding surfing snowboarding bmx";
        const SPORTS: &str = "sport sports fishing fischen angeln";
        const FALLING_BLOCKS: &str =
            "tetris fallingblocks fallingblock match3 columns tilematching";
        const WORD_QUIZ: &str = "quiz trivia word words wort ratespiel";
        const BOARD: &str = "chess schach board boardgame brett brettspiel backgammon draughts \
            checkers reversi othello";
        const CARDS: &str = "cards card cardgame karten kartenspiel casino gambling glucksspiel \
            poker blackjack solitaire patience roulette slots bingo";
        const EDUCATIONAL: &str =
            "educational education edutainment kids children lernspiel lern kinder lernen";
        const COMPILATION: &str = "compilation compilations sammlung kompilation";
        const REACTION: &str = "reaction reaktion geschicklichkeit geschicklichkeits dexterity";
        const ARCADE: &str = "arcade";
        const WEAK: &str = "action aktion music musik horror stealth sandbox party";
        const NONE: &str = "";
        // The rows of 3.4 that combine or name a sub-genre, in the table's order; sports come
        // before `management`, so that sports management stays in sports, and team sports before
        // football, so that American football is not football.
        const SPECIFIC: &[(&str, &str, &str)] = &[
            (SHMUP, HORIZONTAL, "shooter/shmup/horizontal"),
            (SHMUP, VERTICAL, "shooter/shmup/vertical"),
            (SHMUP, NONE, "shooter/shmup/other"),
            (RUN_AND_GUN, NONE, "shooter/run-and-gun"),
            (SHOOTER, PLATFORM, "shooter/run-and-gun"),
            (SHOOTER, TOP_DOWN, "shooter/top-down"),
            (SHOOTER, FIRST_PERSON, "shooter/first-person"),
            (GALLERY, NONE, "shooter/gallery"),
            (BEAT_EM_UP, NONE, "fighting/beat-em-up"),
            (FIGHTING, NONE, "fighting/one-on-one"),
            (BAT_AND_BALL, NONE, "arcade/bat-and-ball"),
            (PINBALL, NONE, "arcade/pinball"),
            (MAZE, QUICK, "arcade/maze"),
            (PLATFORM, PUZZLE, "platform/puzzle"),
            (PLATFORM, FLIP_SCREEN, "platform/single-screen"),
            (PLATFORM, CINEMATIC, "platform/cinematic"),
            (PLATFORM, CUTE, "platform/jump-and-run"),
            (ACTION_ADVENTURE, NONE, "action-adventure"),
            (ADVENTURE, ACTION, "action-adventure"),
            (POINT_AND_CLICK, NONE, "adventure/point-and-click"),
            (TEXT, NONE, "adventure/text"),
            (OTHER_ADVENTURE, NONE, "adventure/other"),
            (RPG, DUNGEON, "rpg/dungeon"),
            (DUNGEON_CRAWL, NONE, "rpg/dungeon"),
            (RPG, ACTION, "rpg/action"),
            (WARGAME, NONE, "strategy/wargames"),
            (STRATEGY, REAL_TIME, "strategy/real-time"),
            (GOD_GAME, NONE, "strategy/real-time"),
            (STRATEGY, TURN_BASED, "strategy/turn-based"),
            (FOUR_X, NONE, "strategy/turn-based"),
            (TEAM, NONE, "sports/team"),
            (FOOTBALL, MANAGEMENT, "sports/football/management"),
            (FOOTBALL, NONE, "sports/football/action"),
            (GOLF_CUE_TARGET, NONE, "sports/golf-cue-target"),
            (RACKET, NONE, "sports/racket"),
            (COMBAT_SPORTS, NONE, "sports/combat"),
            (MULTI_EVENT, NONE, "sports/multi-event"),
            (SPORTS, MANAGEMENT, "sports/other"),
            (MANAGEMENT, NONE, "strategy/economy"),
            (TACTICS, NONE, "strategy/tactics"),
            (FLIGHT, NONE, "simulation/flight"),
            (SIMULATION, SPACE, "simulation/flight"),
            (SIMULATION, VEHICLES, "simulation/vehicles"),
            (SIMULATION, LIFE, "simulation/life"),
            (RACING, TOP_DOWN, "racing/top-down"),
            (RACING, MOTORBIKES, "racing/motorbikes"),
            (RACING, COMBAT, "racing/vehicular-combat"),
            (VEHICULAR_COMBAT, NONE, "racing/vehicular-combat"),
            (FALLING_BLOCKS, NONE, "puzzle/falling-blocks"),
            (PUZZLE, QUICK, "puzzle/action"),
            (WORD_QUIZ, NONE, "puzzle/word-quiz"),
            (BOARD, NONE, "board/board"),
            (CARDS, NONE, "board/cards-casino"),
            (EDUCATIONAL, NONE, "educational"),
            (COMPILATION, NONE, GenreTree::OTHER),
        ];
        // The "(rest)" rows, after every specific one: "Shooter" alone counts as a shoot 'em up,
        // and "Strategy" alone as turn-based, the largest groups the labels leave open.
        const REST: &[(&str, &str, &str)] = &[
            (SHOOTER, NONE, "shooter/shmup/other"),
            (PLATFORM, NONE, "platform/action"),
            (ADVENTURE, NONE, "adventure/other"),
            (RPG, NONE, "rpg/party"),
            (STRATEGY, NONE, "strategy/turn-based"),
            (RACING, NONE, "racing/behind-view"),
            (SPORTS, NONE, "sports/other"),
            (MAZE, NONE, "puzzle/logic"),
            (PUZZLE, NONE, "puzzle/logic"),
            (REACTION, NONE, "arcade/single-screen"),
        ];
        // Labels that name a genre only when no other does: "Simulation" with racing or sports
        // words says how, not what.
        const ALONE: &[(&str, &str, &str)] = &[
            (SIMULATION, NONE, "simulation/life"),
            (ARCADE, NONE, "arcade/single-screen"),
            (WEAK, NONE, GenreTree::OTHER),
        ];

        let rules = SPECIFIC
            .iter()
            .chain(REST)
            .map(|rule| (rule, false))
            .chain(ALONE.iter().map(|rule| (rule, true)))
            .map(|(&(main, with, leaf), alone)| {
                // A tree without the leaf takes its nearest ancestor.
                let genre = leaf
                    .match_indices('/')
                    .map(|(end, _)| &leaf[..end])
                    .chain([leaf])
                    .rev()
                    .find_map(|id| tree.get(id))
                    .cloned();
                Rule {
                    main,
                    with,
                    genre,
                    alone,
                }
            })
            .collect();
        GenreMapper { tree, rules }
    }

    /// The label of a genre itself: "genre:shooter/run-and-gun" (as its category id), for the
    /// user's choice and for a genre stored in a Pegasus file.
    pub fn label(genre: &GenreId) -> String {
        format!("{}{}", GenreMapper::ID_LABEL, genre.0)
    }

    /// The primary genre and the secondary ones. A label of a genre (`label`) maps to that genre
    /// and comes first; the other labels go through the rules. Secondary genres are in other
    /// level-1 genres than the primary one, never `other`.
    pub fn map(&self, labels: &[String]) -> (Option<GenreId>, Vec<GenreId>) {
        const APOSTROPHES: [char; 6] = ['\'', '’', '‘', '‚', '`', '´'];
        const ENDS: &str = "spiel spiele simulation simulator sport shooter rennen";
        let mut found: Vec<GenreId> = Vec::new();
        let mut keys: Vec<Key> = Vec::new();
        // Words that a rule has used, per label.
        let mut used: Vec<Vec<bool>> = Vec::with_capacity(labels.len());
        for (label, text) in labels.iter().enumerate() {
            let id = text.trim().strip_prefix(GenreMapper::ID_LABEL);
            if let Some(genre) = id.and_then(|id| self.tree.get(id)) {
                found.push(genre.clone());
                used.push(Vec::new());
                continue;
            }
            // Lower case and folded, apostrophes dropped: "Shoot-´em-Up" is shoot, em, up.
            let words: Vec<String> = text
                .split(|c: char| !c.is_alphanumeric() && !APOSTROPHES.contains(&c))
                .map(|word| word.replace(APOSTROPHES, ""))
                .filter(|word| !word.is_empty())
                .map(|word| {
                    if word.is_ascii() {
                        word.to_ascii_lowercase()
                    } else {
                        // `TitleKey` folds Latin letters: "Glücksspiel" is glucksspiel.
                        TitleKey::of(&word).compact.to_string()
                    }
                })
                .collect();
            for (start, word) in words.iter().enumerate() {
                let mut text = String::new();
                for end in start + 1..=(start + 4).min(words.len()) {
                    text.push_str(&words[end - 1]);
                    keys.push(Key {
                        text: text.clone(),
                        label,
                        words: start..end,
                    });
                }
                // A German compound that ends in a genre word also gives its parts: "Rennspiel"
                // renn and spiel, "Sportsimulation" sport and simulation.
                if let Some(end) = ENDS
                    .split(' ')
                    .find(|end| word.len() >= end.len() + 3 && word.ends_with(end))
                {
                    let (head, tail) = word.split_at(word.len() - end.len());
                    for part in [head, tail] {
                        keys.push(Key {
                            text: part.to_string(),
                            label,
                            words: start..start + 1,
                        });
                    }
                }
            }
            used.push(vec![false; words.len()]);
        }

        let free =
            |key: &Key, used: &[Vec<bool>]| !used[key.label][key.words.clone()].contains(&true);
        let mut matched = !found.is_empty();
        let mut families: Vec<&str> = Vec::new();
        for rule in &self.rules {
            if (rule.alone && matched) || families.contains(&rule.main) {
                continue;
            }
            let Some(main) = keys
                .iter()
                .find(|key| free(key, &used) && rule.main.split(' ').any(|main| main == key.text))
            else {
                continue;
            };
            let with = keys
                .iter()
                .find(|key| free(key, &used) && rule.with.split(' ').any(|with| with == key.text));
            if with.is_none() && !rule.with.is_empty() {
                continue;
            }
            for key in [Some(main), with].into_iter().flatten() {
                used[key.label][key.words.clone()].fill(true);
            }
            families.push(rule.main);
            found.extend(rule.genre.clone());
            matched = true;
        }

        let mut found = found.into_iter();
        let primary = found.next();
        let mut secondary: Vec<GenreId> = Vec::new();
        if let Some(primary) = &primary {
            let top = GenreTree::top(primary);
            for genre in found {
                if &*genre.0 != GenreTree::OTHER
                    && GenreTree::top(&genre) != top
                    && !secondary.contains(&genre)
                {
                    secondary.push(genre);
                }
            }
        }
        (primary, secondary)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The shipped tree.
    pub(crate) fn tree() -> Arc<GenreTree> {
        Arc::new(GenreTree::from_json(include_str!("../../../assets/db/genres.json")).unwrap())
    }

    fn genre(id: &str) -> GenreId {
        GenreId(id.into())
    }

    fn map(mapper: &GenreMapper, labels: &[&str]) -> (Option<GenreId>, Vec<GenreId>) {
        let labels: Vec<String> = labels.iter().map(|label| label.to_string()).collect();
        mapper.map(&labels)
    }

    /// Checks the primary genre of each label set.
    fn check(cases: &[(&[&str], &str)]) {
        let mapper = GenreMapper::new(tree());
        for &(labels, expected) in cases {
            assert_eq!(map(&mapper, labels).0, Some(genre(expected)), "{labels:?}");
        }
    }

    #[test]
    fn the_shipped_tree_has_the_ids_of_3_3_with_parents_first() {
        let tree = tree();
        let all = tree.all();
        assert_eq!(all.len(), 67);
        assert_eq!(all.first(), Some(&genre("platform")));
        assert_eq!(all.last(), Some(&genre(GenreTree::OTHER)));
        for (at, genre) in all.iter().enumerate() {
            if let Some(parent) = tree.parent(genre) {
                assert!(all[..at].contains(&parent), "{genre:?}");
            }
        }
        assert_eq!(
            tree.parent(&genre("shooter/shmup/vertical")),
            Some(genre("shooter/shmup"))
        );
        assert_eq!(tree.parent(&genre("shooter")), None);
        assert_eq!(tree.name_key(&genre("shooter/run-and-gun")), "Run and gun");
        assert_eq!(tree.name_key(&genre("pirates")), "pirates");
        // Level 3 only below large level-2 nodes.
        assert!(all.iter().all(|genre| genre.0.split('/').count() <= 3));
    }

    #[test]
    fn a_damaged_tree_is_refused() {
        for text in [
            "{",
            r#"{"format": 2, "genres": []}"#,
            r#"{"format": 1, "genres": [{"id": "shooter/shmup", "name": "Shoot 'em up"}]}"#,
            r#"{"format": 1, "genres": [{"id": "Shooter", "name": "Shooter"}]}"#,
            r#"{"format": 1, "genres": [{"id": "shooter//x", "name": "X"}]}"#,
            r#"{"format": 1, "genres": [{"id": "a", "name": "A"}, {"id": "a", "name": "A"}]}"#,
            r#"{"format": 1, "genres": [{"id": "a", "name": ""}]}"#,
        ] {
            assert!(
                matches!(GenreTree::from_json(text), Err(ProviderError::Format(_))),
                "{text}"
            );
        }
    }

    /// Every row of `metadata.md` 3.4, with the labels its first column names.
    #[test]
    fn rows_of_the_mapping_table() {
        check(&[
            (&["shootemup", "horizontal"], "shooter/shmup/horizontal"),
            (&["Shoot 'em up", "Vertical"], "shooter/shmup/vertical"),
            (&["shootemup"], "shooter/shmup/other"),
            (&["shooter", "platform"], "shooter/run-and-gun"),
            (&["shooting", "runandgun"], "shooter/run-and-gun"),
            (&["Run and gun"], "shooter/run-and-gun"),
            (&["shooter", "topdown"], "shooter/top-down"),
            (&["Shooter", "Isometric"], "shooter/top-down"),
            (&["shooter", "firstperson"], "shooter/first-person"),
            (&["Shooter", "3D"], "shooter/first-person"),
            (&["1st-person", "Shooter"], "shooter/first-person"),
            (&["lightgun"], "shooter/gallery"),
            (&["Light gun shooter"], "shooter/gallery"),
            (&["gallery"], "shooter/gallery"),
            (&["target"], "shooter/gallery"),
            (&["beatemup"], "fighting/beat-em-up"),
            (&["Beat 'em Up"], "fighting/beat-em-up"),
            (&["Fighting"], "fighting/one-on-one"),
            (&["batandball"], "arcade/bat-and-ball"),
            (&["Breakout"], "arcade/bat-and-ball"),
            (&["pinball"], "arcade/pinball"),
            (&["maze", "reaction"], "arcade/maze"),
            (&["Maze", "Action"], "arcade/maze"),
            (&["reaction"], "arcade/single-screen"),
            (&["Arcade"], "arcade/single-screen"),
            (&["Arcade", "Racing"], "racing/behind-view"),
            (&["platform", "puzzle"], "platform/puzzle"),
            (&["platform", "flipscreen"], "platform/single-screen"),
            (&["platform", "climber"], "platform/cinematic"),
            (&["platform", "cinematic"], "platform/cinematic"),
            (&["platform", "rotoscoped"], "platform/cinematic"),
            (&["platform", "cute"], "platform/jump-and-run"),
            (&["platform", "jumponthings"], "platform/jump-and-run"),
            (&["Platform"], "platform/action"),
            (&["actionadventure"], "action-adventure"),
            (&["Adventure", "Action"], "action-adventure"),
            (&["pointandclick"], "adventure/point-and-click"),
            (&["Point and Click"], "adventure/point-and-click"),
            (&["text"], "adventure/text"),
            (&["Text Adventure"], "adventure/text"),
            (&["interactive fiction"], "adventure/text"),
            (&["Adventure"], "adventure/other"),
            (&["Visual Novel"], "adventure/other"),
            (&["rpg", "firstperson"], "rpg/dungeon"),
            (&["Role-playing", "dungeon"], "rpg/dungeon"),
            (&["rpg", "action"], "rpg/action"),
            (&["Action RPG"], "rpg/action"),
            (&["RPG"], "rpg/party"),
            (&["roleplaying"], "rpg/party"),
            (&["wargame"], "strategy/wargames"),
            (&["strategy", "realtime"], "strategy/real-time"),
            (&["Strategy", "God game"], "strategy/real-time"),
            (&["strategy", "turnbased"], "strategy/turn-based"),
            (&["4X"], "strategy/turn-based"),
            (&["management"], "strategy/economy"),
            (&["trading"], "strategy/economy"),
            (&["economy"], "strategy/economy"),
            (
                &["Construction and Management Simulation"],
                "strategy/economy",
            ),
            (&["sports", "management"], "sports/other"),
            (&["tactical"], "strategy/tactics"),
            (&["squad"], "strategy/tactics"),
            (&["flight"], "simulation/flight"),
            (&["space", "simulation"], "simulation/flight"),
            (&["Flight Simulator"], "simulation/flight"),
            (&["simulation", "tank"], "simulation/vehicles"),
            (&["simulation", "submarine"], "simulation/vehicles"),
            (&["simulation", "boats"], "simulation/vehicles"),
            (&["Vehicle Simulation"], "simulation/vehicles"),
            (&["Life Simulation"], "simulation/life"),
            (&["simulation"], "simulation/life"),
            (&["racing", "topdown"], "racing/top-down"),
            (&["racing", "motorbikes"], "racing/motorbikes"),
            (&["racing", "boats"], "racing/motorbikes"),
            (&["racing", "combat"], "racing/vehicular-combat"),
            (&["Vehicular combat"], "racing/vehicular-combat"),
            (&["racing"], "racing/behind-view"),
            (&["Racing / Driving"], "racing/behind-view"),
            (&["football", "management"], "sports/football/management"),
            (&["soccer", "management"], "sports/football/management"),
            (&["football"], "sports/football/action"),
            (&["soccer"], "sports/football/action"),
            (&["americanfootball"], "sports/team"),
            (&["American football"], "sports/team"),
            (&["basketball"], "sports/team"),
            (&["icehockey"], "sports/team"),
            (&["rugby"], "sports/team"),
            (&["cricket"], "sports/team"),
            (&["baseball"], "sports/team"),
            (&["golf"], "sports/golf-cue-target"),
            (&["snooker"], "sports/golf-cue-target"),
            (&["pool"], "sports/golf-cue-target"),
            (&["darts"], "sports/golf-cue-target"),
            (&["bowling"], "sports/golf-cue-target"),
            (&["tennis"], "sports/racket"),
            (&["squash"], "sports/racket"),
            (&["boxing"], "sports/combat"),
            (&["wrestling"], "sports/combat"),
            (&["olympics"], "sports/multi-event"),
            (&["winter"], "sports/multi-event"),
            (&["skiing"], "sports/multi-event"),
            (&["athletics"], "sports/multi-event"),
            (&["sports"], "sports/other"),
            (&["Sport"], "sports/other"),
            (&["tetris"], "puzzle/falling-blocks"),
            (&["fallingblocks"], "puzzle/falling-blocks"),
            (&["match3"], "puzzle/falling-blocks"),
            (&["columns"], "puzzle/falling-blocks"),
            (&["puzzle", "action"], "puzzle/action"),
            (&["puzzle", "reaction"], "puzzle/action"),
            (&["puzzle", "realtime"], "puzzle/action"),
            (&["quiz"], "puzzle/word-quiz"),
            (&["trivia"], "puzzle/word-quiz"),
            (&["word"], "puzzle/word-quiz"),
            (&["Quiz"], "puzzle/word-quiz"),
            (&["puzzle"], "puzzle/logic"),
            (&["chess"], "board/board"),
            (&["board"], "board/board"),
            (&["Board Game"], "board/board"),
            (&["cards"], "board/cards-casino"),
            (&["casino"], "board/cards-casino"),
            (&["gambling"], "board/cards-casino"),
            (&["educational"], "educational"),
            (&["education"], "educational"),
            (&["kids"], "educational"),
            (&["compilation"], GenreTree::OTHER),
            (&["action"], GenreTree::OTHER),
            (&["action", "racing"], "racing/behind-view"),
            (&["music"], GenreTree::OTHER),
            (&["horror"], GenreTree::OTHER),
            (&["stealth"], GenreTree::OTHER),
            (&["sandbox"], GenreTree::OTHER),
            (&["party"], GenreTree::OTHER),
            (&["horror", "adventure"], "adventure/other"),
        ]);
    }

    #[test]
    fn labels_of_the_sources() {
        check(&[
            // AmigaVision subcategories.
            (&["Shoot'em Up"], "shooter/shmup/other"),
            (&["Shoot Em Up"], "shooter/shmup/other"),
            (&["Role Playing"], "rpg/party"),
            (&["Adventure", "NSFW"], "adventure/other"),
            (&["Casino"], "board/cards-casino"),
            (&["Maze"], "puzzle/logic"),
            // Amigaland ("Genre / Jahr", German and free-form).
            (&["Shoot-‚em-up"], "shooter/shmup/other"),
            (&["Shoot´em Up"], "shooter/shmup/other"),
            (&["Rennspiel", "Action"], "racing/behind-view"),
            (&["Formel 1", "Simulation"], "racing/behind-view"),
            (&["Rollenspiel (RPG)"], "rpg/party"),
            (&["RPG 3D"], "rpg/dungeon"),
            (&["Strategie"], "strategy/turn-based"),
            (&["Wirtschaftssimulation"], "strategy/economy"),
            (&["Fussball-Manager"], "sports/football/management"),
            (&["Fußball"], "sports/football/action"),
            (&["Eishockey-Simulation"], "sports/team"),
            (&["Sport-Simulation"], "sports/other"),
            (&["Actionsport"], "sports/other"),
            (&["Ego-Shooter"], "shooter/first-person"),
            (&["3D-Shooter"], "shooter/first-person"),
            (&["Jump ´n Run"], "platform/jump-and-run"),
            (&["Jump & Run"], "platform/jump-and-run"),
            (&["Action (Fighting)"], "fighting/one-on-one"),
            (&["Action-Abenteuer"], "action-adventure"),
            (&["Action-Puzzle"], "puzzle/action"),
            (&["Abenteuer"], "adventure/other"),
            (&["Flugsimulator"], "simulation/flight"),
            (&["U-Boot Simulation"], "simulation/vehicles"),
            (&["Flipper"], "arcade/pinball"),
            (&["Break Out"], "arcade/bat-and-ball"),
            (&["Geschicklichkeit"], "arcade/single-screen"),
            (&["Taktik"], "strategy/tactics"),
            (&["Denkspiel"], "puzzle/logic"),
            (&["Tetris Clone"], "puzzle/falling-blocks"),
            (&["Glücksspiel"], "board/cards-casino"),
            (&["Lernspiel"], "educational"),
            (&["Action Compilation"], GenreTree::OTHER),
            // Aminet directories.
            (&["Shooter"], "shooter/shmup/other"),
            (&["Board Game"], "board/board"),
            // Wikidata.
            (&["platform game"], "platform/action"),
            (&["vertically scrolling shooter"], "shooter/shmup/vertical"),
            (&["action-adventure game"], "action-adventure"),
            (&["role-playing video game", "dungeon crawl"], "rpg/dungeon"),
            (&["real-time strategy"], "strategy/real-time"),
            (
                &["association football video game"],
                "sports/football/action",
            ),
            (&["sports management game"], "sports/other"),
            (&["puzzle-platform game"], "platform/puzzle"),
        ]);
    }

    #[test]
    fn labels_without_a_genre_give_none() {
        let mapper = GenreMapper::new(tree());
        assert_eq!(map(&mapper, &[]), (None, Vec::new()));
        assert_eq!(
            map(&mapper, &["NSFW", "Midi-Programm", ""]),
            (None, Vec::new())
        );
    }

    #[test]
    fn genre_labels_map_to_their_genre_and_come_first() {
        let mapper = GenreMapper::new(tree());
        assert_eq!(
            map(
                &mapper,
                &["Racing", " genre:shooter/run-and-gun ", "genre:pirates"]
            ),
            (
                Some(genre("shooter/run-and-gun")),
                vec![genre("racing/behind-view")]
            )
        );
    }

    #[test]
    fn secondary_genres_are_in_other_level_1_genres() {
        let mapper = GenreMapper::new(tree());
        // Combined rules use their words up: no platform/action beside run and gun.
        assert_eq!(
            map(&mapper, &["shooter", "platform", "horizontal"]),
            (Some(genre("shooter/run-and-gun")), Vec::new())
        );
        assert_eq!(
            map(&mapper, &["Puzzle", "Platform", "Compilation", "Racing"]),
            (
                Some(genre("platform/puzzle")),
                vec![genre("racing/behind-view")]
            )
        );
        // One leaf per family; American football is not football too.
        assert_eq!(
            map(&mapper, &["American football", "sports"]),
            (Some(genre("sports/team")), Vec::new())
        );
        assert_eq!(
            map(&mapper, &["Adventure", "Strategy", "Strategy", "Racing"]),
            (
                Some(genre("adventure/other")),
                vec![genre("strategy/turn-based"), genre("racing/behind-view")]
            )
        );
    }

    #[test]
    fn a_smaller_tree_takes_the_nearest_ancestor() {
        let tree = GenreTree::from_json(
            r#"{"format": 1, "genres": [
                {"id": "shooter", "name": "Shooter"},
                {"id": "shooter/shmup", "name": "Shoot 'em up"},
                {"id": "other", "name": "Other"}
            ]}"#,
        )
        .unwrap();
        let mapper = GenreMapper::new(Arc::new(tree));
        assert_eq!(
            map(&mapper, &["shootemup", "vertical"]).0,
            Some(genre("shooter/shmup"))
        );
        assert_eq!(
            map(&mapper, &["shooter", "topdown"]).0,
            Some(genre("shooter"))
        );
        assert_eq!(map(&mapper, &["racing"]).0, None);
    }
}
