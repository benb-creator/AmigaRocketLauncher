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
    /// The genre of games no rule places: compilations and labels such as "Music" alone.
    pub const OTHER: &'static str = "other";
    /// The genre of games labelled "Action" and nothing more.
    pub const ACTION: &'static str = "arcade/action";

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

/// What labels say of a game's genre.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mapping {
    /// The genre the game is listed under.
    pub primary: Option<GenreId>,
    /// Genres in other level-1 genres than the primary one, never `other`.
    pub secondary: Vec<GenreId>,
    pub naming: Naming,
}

/// How far labels name the primary genre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Naming {
    /// No genre of their own: nothing, `other`, or "Action" or "Simulation" alone.
    #[default]
    Weak,
    /// A level-1 genre; the sub-genre is the largest one the labels leave open ("Platform").
    Main,
    /// The sub-genre too ("puzzle-platform game").
    Sub,
}

/// A rule of `metadata.md` 3.4: labels with a key of `main`, and of `with` where it is not empty,
/// map to `genre`. Rules with the same `main` are one family, of which only the first match counts.
struct Rule {
    /// Keys, separated by spaces.
    main: &'static str,
    with: &'static str,
    /// The rule's leaf, or its nearest ancestor in the tree.
    genre: Option<GenreId>,
    naming: Naming,
}

/// A word or a run of words of a label, joined: "shootemup" for "Shoot 'em up".
struct Key {
    text: String,
    label: usize,
    words: Range<usize>,
}

impl GenreMapper {
    const ID_LABEL: &'static str = "genre:";
    /// The start of a label that is a text which may name the genre, such as a package's short
    /// description or a title: it only narrows what the other labels name, or names a genre where
    /// they name none of their own.
    pub const HINT: &'static str = "about:";

    pub fn new(tree: Arc<GenreTree>) -> GenreMapper {
        // Keys are the folded words of a label and runs of up to four of them, joined; German
        // compounds also give their parts ("Rennspiel": renn, spiel). Names of games that gave a
        // style its name ("Tetris clone") count as that style; misspellings of the sites too.
        const SHMUP: &str = "shootemup shootemups shotemup shmup shmups scrollingshooter \
            railshooter fixedshooter multidirectionalshooter caveflyer galaga galaxian invaders \
            spaceinvaders asteroids";
        const SHMUP_HORIZONTAL: &str = "rtype gradius nemesis uridium katakis";
        // SEUCK: games of the Shoot-'Em-Up Construction Kit, which scrolls vertically.
        const SHMUP_VERTICAL: &str = "xevious raiden xenon swiv seuck";
        const SHOOTER: &str = "shooter shooters shooting baller ballerspiel";
        const HORIZONTAL: &str = "horizontal horizontally sideways sidescrolling";
        const VERTICAL: &str = "vertical vertically";
        const RUN_AND_GUN: &str = "runandgun runngun contra";
        const PLATFORM: &str = "platform platforms platformer plattform jumpandrun jumpnrun \
            jumprun jumnrun metroidvania";
        const TOP_DOWN: &str = "topdown overhead isometric isometrisch";
        const FIRST_PERSON: &str = "firstperson 1stperson thirdperson 3d ego egoshooter fps";
        const DOOM: &str = "doomclone wolfenstein firstpersonshooter";
        const GALLERY: &str = "lightgun target shootinggallery cabal skeet";
        const BEAT_EM_UP: &str = "beatemup beatemups brawler prugel";
        const HACK_AND_SLASH: &str = "hackandslash hacknslash";
        const FIGHTING: &str = "fighting kampfspiel karate kungfu martialarts streetfighter \
            mortalkombat";
        const BAT_AND_BALL: &str = "batandball breakout ballandpaddle arkanoid pong";
        const PINBALL: &str = "pinball flipper";
        const MAZE_CHASE: &str = "mazechase mazegame mazevideogame pacman pacmania bomberman \
            dynablaster pengo";
        const SINGLE_SCREEN: &str =
            "tron lightcycle lightcycles snake nibbles qix zolyx gamewatch lcdgame";
        const MAZE: &str = "maze mazes labyrinth";
        const ACTION: &str = "action aktion";
        const QUICK: &str = "action aktion reaction reaktion realtime";
        const PUZZLE: &str = "puzzle puzzles puuzle denkspiel denk knobelspiel knobel logic logik";
        const LOGIC: &str = "sokoban mastermind minesweeper mahjong mahjongg shanghai sudoku \
            nonogram picross";
        const ACTION_PUZZLE: &str = "lemmings boulderdash rocksanddiamonds pipemania pipedream";
        const FLIP_SCREEN: &str = "flipscreen singlescreen flickscreen";
        const SINGLE_SCREEN_PLATFORM: &str = "loderunner bubblebobble";
        const CINEMATIC: &str = "climber climbing cinematic rotoscoped rotoscoping vertical";
        const CUTE: &str = "cute jumponthings jumpandrun jumpnrun jumprun jumnrun mascot";
        const ACTION_ADVENTURE: &str =
            "actionadventure actionadvendure actionabenteuer survivalhorror";
        const ADVENTURE: &str = "adventure adventures adventrue advendure abenteuer";
        const POINT_AND_CLICK: &str = "pointandclick pointnclick pointclick";
        const TEXT: &str = "text textadventure interactivefiction textbased";
        const OTHER_ADVENTURE: &str = "visualnovel interactivemovie interactivefilm \
            graphicadventure grafikadventure firstpersonadventure";
        const RPG: &str =
            "rpg rpgs roleplaying roleplay rollenspiel crpg roguelike nethack moria angband";
        const DUNGEON: &str = "firstperson dungeon dungeoncrawl dungeoncrawler 3d";
        const DUNGEON_CRAWL: &str = "dungeoncrawl dungeoncrawler";
        const RPG_ACTION: &str = "action aktion hackandslash";
        const WARGAME: &str = "wargame wargames kriegsspiel";
        const STRATEGY: &str = "strategy strategic strategie startegie stretegie";
        const REAL_TIME: &str = "realtime rts echtzeit godgame godgames";
        const GOD_GAME: &str = "godgame godgames rts echtzeitstrategie";
        const TURN_BASED: &str = "turnbased 4x rundenbasiert rundenstrategie";
        const FOUR_X: &str = "4x rundenstrategie";
        const SPACE_FLIGHT: &str = "spaceflight spacetrading spacecombat spacesim spacesimulator";
        const MANAGEMENT: &str = "management trading trade handel economy economic business \
            wirtschaft wirtschafts wirtschaftssimulation wirtschaftsimulation aufbau tycoon \
            citybuilding citybuilder government polit stockmarket";
        // A "Manager" in a title is mostly one of a sport.
        const MANAGER: &str = "management manager";
        const TACTICS: &str = "tactical tactics squad taktik taktisch artillery";
        const FLIGHT: &str =
            "flight flightsim flug flugsimulator flugsimulation helicopter hubschrauber";
        const SPACE: &str = "space weltraum";
        const SIMULATION: &str = "simulation simulations simulator simulators sim simulationen";
        const VEHICLES: &str = "tank tanks panzer submarine submarines uboot boat boats boot ship \
            ships schiff naval vehicle vehicles train trains truck";
        const LIFE: &str = "life leben";
        const RACING: &str = "racing racer race races rennspiel renn rennen autorennen driving \
            drive fahren formel formula f1 motorsport rally rallye kart speedway";
        const MOTORBIKES: &str = "motorbike motorbikes motorcycle motorcycles motorrad bike bikes \
            boat boats powerboat jetski motocross superbike";
        const MOTORCYCLE: &str =
            "motorbike motorbikes motorcycle motorcycles motorrad motocross superbike";
        const COMBAT: &str = "combat vehicularcombat carcombat";
        const VEHICULAR_COMBAT: &str = "vehicularcombat carcombat destructionderby";
        const TEAM: &str = "americanfootball basketball icehockey eishockey hockey rugby cricket \
            baseball volleyball handball teamsport";
        const FOOTBALL: &str = "football soccer fussball bundesliga kickoff";
        const GOLF_CUE_TARGET: &str =
            "golf minigolf snooker pool billiards billard darts bowling bowls kegeln";
        const RACKET: &str = "tennis squash tabletennis tischtennis badminton pingpong";
        const COMBAT_SPORTS: &str = "boxing boxen wrestling ringen kickboxing judo sumo";
        const MULTI_EVENT: &str = "olympics olympic olympia olympiade winter wintersport skiing \
            ski athletics leichtathletik decathlon zehnkampf multievent skateboard \
            skateboarding surfing snowboarding bmx";
        const SPORTS: &str = "sport sports fishing fischen angeln";
        const FALLING_BLOCKS: &str = "tetris fallingblocks fallingblock match3 columns \
            tilematching puyo drmario samegame puzzlebobble bustamove";
        const WORD_QUIZ: &str =
            "quiz trivia word words wort ratespiel gameshow hangman crossword scrabble";
        const BOARD: &str = "chess schach board boardgame brett brettspiel backgammon draughts \
            checkers reversi othello monopoly connectfour viergewinnt 4wins battleship \
            battleships schiffeversenken stratego riskclone";
        // Aminet's game/board: board, card and other table games.
        const TABLETOP: &str = "tabletop";
        const CARDS: &str = "cards card cardgame karten kartenspiel casino gambling glucksspiel \
            poker blackjack solitaire patience roulette slots bingo dice yahtzee kniffel \
            fruitmachine doppelkopf skat schafkopf rommee canasta";
        const EDUCATIONAL: &str = "educational education edutainment kids children lernspiel \
            lern kinder lernen typing";
        const COMPILATION: &str = "compilation compilations sammlung kompilation";
        const REACTION: &str = "reaction reaktion geschicklichkeit geschicklichkeits dexterity";
        const ARCADE: &str = "arcade";
        // Aminet's game/think: puzzles, board and card games.
        const THINKING: &str = "thinking";
        const WEAK: &str = "music musik horror stealth sandbox party";
        const NONE: &str = "";
        // The rows of 3.4 that combine or name a sub-genre, in the table's order; sports come
        // before `management`, so that sports management stays in sports, and team sports before
        // football, so that American football is not football. Space trading is space flight.
        const SPECIFIC: &[(&str, &str, &str)] = &[
            (SHMUP, HORIZONTAL, "shooter/shmup/horizontal"),
            (SHMUP, VERTICAL, "shooter/shmup/vertical"),
            (SHMUP_HORIZONTAL, NONE, "shooter/shmup/horizontal"),
            (SHMUP_VERTICAL, NONE, "shooter/shmup/vertical"),
            (RUN_AND_GUN, NONE, "shooter/run-and-gun"),
            (SHOOTER, PLATFORM, "shooter/run-and-gun"),
            (SHOOTER, TOP_DOWN, "shooter/top-down"),
            (SHOOTER, FIRST_PERSON, "shooter/first-person"),
            (DOOM, NONE, "shooter/first-person"),
            (GALLERY, NONE, "shooter/gallery"),
            (BEAT_EM_UP, NONE, "fighting/beat-em-up"),
            (FIGHTING, NONE, "fighting/one-on-one"),
            (RACKET, NONE, "sports/racket"),
            (BAT_AND_BALL, NONE, "arcade/bat-and-ball"),
            (PINBALL, NONE, "arcade/pinball"),
            (MAZE_CHASE, NONE, "arcade/maze"),
            (SINGLE_SCREEN, NONE, "arcade/single-screen"),
            (MAZE, QUICK, "arcade/maze"),
            (PLATFORM, PUZZLE, "platform/puzzle"),
            (PLATFORM, FLIP_SCREEN, "platform/single-screen"),
            (SINGLE_SCREEN_PLATFORM, NONE, "platform/single-screen"),
            (PLATFORM, CINEMATIC, "platform/cinematic"),
            (PLATFORM, CUTE, "platform/jump-and-run"),
            (ACTION_ADVENTURE, NONE, "action-adventure"),
            (ADVENTURE, ACTION, "action-adventure"),
            (POINT_AND_CLICK, NONE, "adventure/point-and-click"),
            (TEXT, NONE, "adventure/text"),
            (OTHER_ADVENTURE, NONE, "adventure/other"),
            (RPG, DUNGEON, "rpg/dungeon"),
            (DUNGEON_CRAWL, NONE, "rpg/dungeon"),
            (RPG, RPG_ACTION, "rpg/action"),
            (HACK_AND_SLASH, NONE, "fighting/beat-em-up"),
            (FOUR_X, NONE, "strategy/turn-based"),
            (WARGAME, NONE, "strategy/wargames"),
            (STRATEGY, REAL_TIME, "strategy/real-time"),
            (GOD_GAME, NONE, "strategy/real-time"),
            (STRATEGY, TURN_BASED, "strategy/turn-based"),
            (TEAM, NONE, "sports/team"),
            (FOOTBALL, MANAGER, "sports/football/management"),
            (GOLF_CUE_TARGET, NONE, "sports/golf-cue-target"),
            (COMBAT_SPORTS, NONE, "sports/combat"),
            (MULTI_EVENT, NONE, "sports/multi-event"),
            (SPORTS, MANAGER, "sports/other"),
            (SPACE_FLIGHT, NONE, "simulation/flight"),
            (MANAGEMENT, NONE, "strategy/economy"),
            (TACTICS, NONE, "strategy/tactics"),
            (FLIGHT, NONE, "simulation/flight"),
            (MOTORCYCLE, NONE, "racing/motorbikes"),
            (SIMULATION, SPACE, "simulation/flight"),
            (SIMULATION, VEHICLES, "simulation/vehicles"),
            (SIMULATION, LIFE, "simulation/life"),
            (RACING, TOP_DOWN, "racing/top-down"),
            (RACING, MOTORBIKES, "racing/motorbikes"),
            (RACING, COMBAT, "racing/vehicular-combat"),
            (VEHICULAR_COMBAT, NONE, "racing/vehicular-combat"),
            (FALLING_BLOCKS, NONE, "puzzle/falling-blocks"),
            (ACTION_PUZZLE, NONE, "puzzle/action"),
            (PUZZLE, QUICK, "puzzle/action"),
            (LOGIC, NONE, "puzzle/logic"),
            (WORD_QUIZ, NONE, "puzzle/word-quiz"),
            (BOARD, NONE, "board/board"),
            (CARDS, NONE, "board/cards-casino"),
            (EDUCATIONAL, NONE, "educational"),
            (COMPILATION, NONE, GenreTree::OTHER),
        ];
        // The "(rest)" rows, after every specific one: "Shooter" alone counts as a shoot 'em up,
        // and "Strategy" alone as turn-based, the largest groups the labels leave open. Shoot 'em
        // ups and football first, as they name a sub-genre, but leave its own sub-genres open.
        const REST: &[(&str, &str, &str)] = &[
            (SHMUP, NONE, "shooter/shmup/other"),
            (FOOTBALL, NONE, "sports/football/action"),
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
            (TABLETOP, NONE, "board/board"),
        ];
        // Labels that name a genre only when no other does: "Simulation" with racing or sports
        // words says how, not what; "Action" alone is any action game.
        const ALONE: &[(&str, &str, &str)] = &[
            (SIMULATION, NONE, "simulation/life"),
            (ARCADE, NONE, "arcade/single-screen"),
            (THINKING, NONE, "puzzle/logic"),
            (ACTION, NONE, GenreTree::ACTION),
            (WEAK, NONE, GenreTree::OTHER),
        ];

        let rules = [
            (SPECIFIC, Naming::Sub),
            (REST, Naming::Main),
            (ALONE, Naming::Weak),
        ]
        .into_iter()
        .flat_map(|(rules, naming)| rules.iter().map(move |rule| (rule, naming)))
        .map(|(&(main, with, leaf), naming)| {
            // A tree without the leaf takes its nearest ancestor.
            let genre = leaf
                .match_indices('/')
                .map(|(end, _)| &leaf[..end])
                .chain([leaf])
                .rev()
                .find_map(|id| tree.get(id))
                .cloned();
            // `other` names no genre of its own, wherever it comes from.
            let naming = match leaf == GenreTree::OTHER {
                true => Naming::Weak,
                false => naming,
            };
            Rule {
                main,
                with,
                genre,
                naming,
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

    /// A text as a label that may name the genre (`HINT`).
    pub fn hint(text: &str) -> String {
        format!("{}{text}", GenreMapper::HINT)
    }

    /// The primary genre and the secondary ones. A label of a genre (`label`) maps to that genre
    /// and comes first; the other labels go through the rules, hints (`hint`) last.
    pub fn map(&self, labels: &[String]) -> Mapping {
        let (hints, named): (Vec<&String>, Vec<&String>) = labels
            .iter()
            .partition(|label| label.trim_start().starts_with(GenreMapper::HINT));
        let mapping = Mapping::of(self.found(&named));
        match hints.is_empty() {
            true => mapping,
            false => self.narrow(mapping, labels),
        }
    }

    /// The mapping narrowed by more labels, hints among them: a sub-genre of the same level-1
    /// genre where the mapping names only the level-1 genre, any genre where it names none of its
    /// own.
    pub fn narrow(&self, mapping: Mapping, labels: &[String]) -> Mapping {
        if mapping.naming == Naming::Sub {
            return mapping;
        }
        let found = self.found(&labels.iter().collect::<Vec<_>>());
        // The rules go from the narrowest to the widest: the first genre of the same level-1 genre
        // is at least as narrow as the mapping's.
        let better = match &mapping.primary {
            Some(primary) if mapping.naming == Naming::Main => {
                found.iter().position(|(genre, naming)| {
                    *naming > Naming::Weak && GenreTree::top(genre) == GenreTree::top(primary)
                })
            }
            Some(_) => found.iter().position(|(_, naming)| *naming > Naming::Weak),
            // Where nothing else names one, "an arcade game" says more than nothing.
            None => (found.iter()).position(|(genre, _)| &*genre.0 != GenreTree::OTHER),
        };
        let Some(at) = better else {
            return mapping;
        };
        let chosen = found[at].clone();
        let rest: Vec<(GenreId, Naming)> = match mapping.naming {
            Naming::Main => (mapping.secondary.into_iter())
                .map(|genre| (genre, Naming::Sub))
                .collect(),
            Naming::Weak | Naming::Sub => found,
        };
        Mapping::of(std::iter::once(chosen).chain(rest).collect())
    }

    /// The genres the labels name, in the order of the rules, each with how far it is named.
    fn found(&self, labels: &[&String]) -> Vec<(GenreId, Naming)> {
        const APOSTROPHES: [char; 6] = ['\'', '’', '‘', '‚', '`', '´'];
        const ENDS: &str = "spiel spiele simulation simulator sport shooter rennen";
        let mut found: Vec<(GenreId, Naming)> = Vec::new();
        let mut keys: Vec<Key> = Vec::new();
        // Words that a rule has used, per label.
        let mut used: Vec<Vec<bool>> = Vec::with_capacity(labels.len());
        for (label, text) in labels.iter().enumerate() {
            let text = text.trim();
            let text = text.strip_prefix(GenreMapper::HINT).unwrap_or(text);
            let id = text.strip_prefix(GenreMapper::ID_LABEL);
            if let Some(genre) = id.and_then(|id| self.tree.get(id)) {
                found.push((genre.clone(), Naming::Sub));
                used.push(Vec::new());
                continue;
            }
            // Lower case and folded, apostrophes dropped, CamelCase split: "Shoot-´em-Up" is
            // shoot, em, up; "AtomicTetris" atomic, tetris.
            let words: Vec<String> = text
                .split(|c: char| !c.is_alphanumeric() && !APOSTROPHES.contains(&c))
                .map(|word| word.replace(APOSTROPHES, ""))
                .flat_map(|word| {
                    let (mut parts, mut part, mut lower) = (Vec::new(), String::new(), false);
                    for c in word.chars() {
                        if lower && c.is_uppercase() {
                            parts.push(std::mem::take(&mut part));
                        }
                        lower = c.is_lowercase();
                        part.push(c);
                    }
                    parts.push(part);
                    parts
                })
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
            if (rule.naming == Naming::Weak && matched) || families.contains(&rule.main) {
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
            found.extend(rule.genre.clone().map(|genre| (genre, rule.naming)));
            matched = true;
        }
        found
    }
}

impl Mapping {
    /// The first genre found is the primary one; the others of other level-1 genres are secondary.
    fn of(found: Vec<(GenreId, Naming)>) -> Mapping {
        let mut found = found.into_iter();
        let Some((primary, naming)) = found.next() else {
            return Mapping::default();
        };
        let top = GenreTree::top(&primary);
        let mut secondary: Vec<GenreId> = Vec::new();
        for (genre, _) in found {
            if &*genre.0 != GenreTree::OTHER
                && GenreTree::top(&genre) != top
                && !secondary.contains(&genre)
            {
                secondary.push(genre);
            }
        }
        Mapping {
            primary: Some(primary),
            secondary,
            naming,
        }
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
        let mapping = mapper.map(&labels);
        (mapping.primary, mapping.secondary)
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
        assert_eq!(all.len(), 68);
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
            (&["action"], GenreTree::ACTION),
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
            (&["Adventrue"], "adventure/other"),
            (&["Stretegie"], "strategy/turn-based"),
            (&["Action Puuzle"], "puzzle/action"),
            (&["Action + Jum´n Run"], "platform/jump-and-run"),
            (&["Politsimulation"], "strategy/economy"),
            (&["Boulderdash-Clone"], "puzzle/action"),
            (&["Strategie", "Poker"], "board/cards-casino"),
            (&["Action"], GenreTree::ACTION),
            // Aminet directories.
            (&["Shooter"], "shooter/shmup/other"),
            (&["Tabletop game"], "board/board"),
            (&["Thinking game"], "puzzle/logic"),
            (&["Text Adventure"], "adventure/text"),
            // archive.org: TOSEC's flag of the Shoot-'Em-Up Construction Kit.
            (&["SEUCK"], "shooter/shmup/vertical"),
            // Wikidata.
            (&["platform game"], "platform/action"),
            (&["Metroidvania"], "platform/action"),
            (&["rail shooter"], "shooter/shmup/other"),
            (&["cabal shooter"], "shooter/gallery"),
            (&["hack and slash"], "fighting/beat-em-up"),
            (&["role-playing video game", "hack and slash"], "rpg/action"),
            (&["karate video game"], "fighting/one-on-one"),
            (&["maze video game"], "arcade/maze"),
            (&["rocks-and-diamonds video game"], "puzzle/action"),
            (&["sokoban video game"], "puzzle/logic"),
            (&["mahjong solitaire video game"], "puzzle/logic"),
            (&["interactive film"], "adventure/other"),
            (&["survival horror"], "action-adventure"),
            (&["roguelike"], "rpg/party"),
            (&["4X", "computer wargame"], "strategy/turn-based"),
            (&["artillery game"], "strategy/tactics"),
            (&["city-building game"], "strategy/economy"),
            (&["government simulation game"], "strategy/economy"),
            (&["Stock Market Game"], "strategy/economy"),
            (&["space trading and combat game"], "simulation/flight"),
            (&["motorcycle simulation game"], "racing/motorbikes"),
            (&["game show"], "puzzle/word-quiz"),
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

    /// Every genre of the shipped Wikidata snapshot places a game, but for themes and settings.
    #[test]
    fn every_wikidata_genre_is_mapped_or_a_theme() {
        const THEMES: [&str; 33] = [
            "3D computer graphics software",
            "Christmas video game",
            "LGBT-themed video game",
            "Western video game",
            "advergame",
            "biopunk",
            "casual game",
            "crossover fiction",
            "cyberpunk video game",
            "dystopian fiction",
            "erotic video game",
            "fantasy video game",
            "film noir",
            "gallows humor",
            "game creation system",
            "graphics software",
            "halloween video game",
            "historical video game",
            "minigame collection",
            "neo-noir video game",
            "parody",
            "post-apocalyptic video game",
            "propaganda",
            "satirical video game",
            "science fiction video game",
            "side-scrolling video game",
            "space opera video game",
            "survival game",
            "urban crawl",
            "vampire video game",
            "video game about pirates",
            "video game with LGBT character",
            "zombie video game",
        ];
        let mapper = GenreMapper::new(tree());
        let items: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../../../assets/db/wikidata-amiga.json")).unwrap();
        let mut labels: Vec<&str> = (items.iter())
            .flat_map(|item| item["genres"].as_array().into_iter().flatten())
            .filter_map(|genre| genre.as_str())
            .collect();
        labels.sort_unstable();
        labels.dedup();
        assert!(labels.len() > 100);
        for label in labels {
            let (genre, _) = map(&mapper, &[label]);
            assert_eq!(
                genre.is_none(),
                THEMES.contains(&label),
                "{label}: {genre:?}"
            );
        }
    }

    #[test]
    fn naming_says_how_far_the_labels_name_the_genre() {
        let mapper = GenreMapper::new(tree());
        let naming = |labels: &[&str]| {
            let labels: Vec<String> = labels.iter().map(|label| label.to_string()).collect();
            mapper.map(&labels).naming
        };
        assert_eq!(naming(&["puzzle-platform game"]), Naming::Sub);
        assert_eq!(naming(&["genre:platform"]), Naming::Sub);
        assert_eq!(naming(&["Platform"]), Naming::Main);
        assert_eq!(
            naming(&["Shoot'em Up"]),
            Naming::Main,
            "the third level is open"
        );
        assert_eq!(naming(&["Action"]), Naming::Weak);
        assert_eq!(naming(&["Simulation"]), Naming::Weak);
        assert_eq!(naming(&["Compilation"]), Naming::Weak);
        assert_eq!(naming(&[]), Naming::Weak);
    }

    #[test]
    fn hints_narrow_the_genre_or_name_one_where_the_labels_do_not() {
        check(&[
            // A sub-genre of the labels' genre.
            (&["Puzzle", "about:Tetris clone"], "puzzle/falling-blocks"),
            (
                &["Sports", "about:Sensible Soccer"],
                "sports/football/action",
            ),
            (&["RPG", "about:Dungeon Master"], "rpg/dungeon"),
            (
                &["Tabletop game", "about:The Poker game"],
                "board/cards-casino",
            ),
            // Never another level-1 genre than the labels name.
            (
                &["Adventure", "about:Flight of the Amazon Queen"],
                "adventure/other",
            ),
            (
                &["Shooter", "about:A text adventure"],
                "shooter/shmup/other",
            ),
            (&["Text Adventure", "about:Shoot 'em up"], "adventure/text"),
            // Any genre where they name none of their own.
            (
                &["Action", "about:Fun new breakout clone"],
                "arcade/bat-and-ball",
            ),
            (
                &["Thinking game", "about:Chess with a strong engine"],
                "board/board",
            ),
            (
                &["about:Great jump'n'run arcade game!"],
                "platform/jump-and-run",
            ),
            (&["about:AtomicTetris PC clone"], "puzzle/falling-blocks"),
            (
                &["about:Arcade game inspired by Air Sea Battle"],
                "arcade/single-screen",
            ),
        ]);
        let mapper = GenreMapper::new(tree());
        assert_eq!(
            map(
                &mapper,
                &["about:Two player game", "about:Music for Megaball"]
            ),
            (None, Vec::new()),
            "a text of no genre is no genre, not other"
        );
        assert_eq!(GenreMapper::hint("Zool"), "about:Zool");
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
