//! All words of the UI in one table keyed by an enum; English first.
//!
//! UI text is in sentence case, never all caps (abbreviations such as AGA or ROM stay as they are),
//! and says what is, not what to click.

use arl_model::Language;

/// Declares `Word` with its English text, in one table.
macro_rules! words {
    ($($(#[$doc:meta])* $word:ident => $english:literal,)*) => {
        /// A word or phrase of the UI. `{}` in a text is filled by `Texts::fill`.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Word {
            $($(#[$doc])* $word,)*
        }

        impl Word {
            pub const ALL: &[Word] = &[$(Word::$word,)*];

            fn english(self) -> &'static str {
                match self {
                    $(Word::$word => $english,)*
                }
            }
        }
    };
}

words! {
    // Hints and buttons (`ux.md` 5, per screen).
    Back => "Back",
    Close => "Close",
    Cancel => "Cancel",
    Ok => "OK",
    Retry => "Try again",
    Open => "Open",
    Choose => "Choose",
    Change => "Change",
    Details => "Details",
    Play => "Play",
    UpOneLevel => "Up one level",
    BrowseBy => "Browse by",
    View => "View",
    Search => "Search",
    Menu => "Menu",
    Sections => "Sections",
    PreviousSection => "Previous section",
    NextSection => "Next section",
    ToGrid => "To the games",
    Type => "Type",
    Delete => "Delete",
    Space => "Space",
    Results => "Results",
    Keys => "Keys",
    PreviousGame => "Previous game",
    NextGame => "Next game",
    Scroll => "Scroll",
    PageFit => "Page fit",
    PreviousPage => "Previous page",
    NextPage => "Next page",
    Flip => "Flip",
    Fit => "Fit",
    Switch => "Switch",
    Help => "Help",
    Favourite => "Favourite",
    Quit => "Quit",
    // Category trees (`TreeId`).
    AllGames => "All games",
    RecentlyPlayed => "Recently played",
    Favourites => "Favourites",
    RecentlyAdded => "Recently added",
    Genres => "Genres",
    Folders => "Folders",
    Years => "Years",
    Publishers => "Publishers",
    Players => "Players",
    AmigaModel => "Amiga model",
    Controls => "Controls",
    Languages => "Languages",
    AppsAndDemos => "Apps and demos",
    // Counts and states.
    /// One game.
    OneGame => "1 game",
    /// A number of games other than one.
    Games => "{} games",
    Online => "Online",
    Loading => "Loading",
    // The switch of the top bar and the View panel (`ux.md` 2.1, 2.3).
    Local => "Local",
    LocalAndOnline => "Local + Online",
    // Splash and Library (`ux.md` 2.1, 2.10).
    AppName => "Amiga Rocket Launcher",
    /// The "All" tile of a category.
    AllOf => "All {}",
    /// The last part of the path in the view of an "All" tile.
    All => "All",
    OneGameIn => "1 game in {}",
    GamesIn => "{} games in {}",
    OneSubCategory => "1 sub-category",
    SubCategories => "{} sub-categories",
    OneSubGenre => "1 sub-genre",
    SubGenres => "{} sub-genres",
    NoGamesYet => "No games here yet",
    NoGamesYetText => "Insert a USB stick with Amiga games, or look at the free and licensed games online",
    ShowOnline => "Show online games",
    WhereGamesGo => "Where do games go?",
    WhereGamesGoText => "Copy the games to a USB stick, into any folder: WHDLoad folders and archives, ADF, DMS, ZIP, 7z and ISO files. When the stick is in, its games appear here.",
    /// A stick without games.
    NoGamesOn => "No games found on {}",
    LookedFor => "Looked for WHDLoad, ADF, DMS, ZIP, 7z, ISO",
    Rescan => "Rescan",
    NoFavourites => "No favourites yet",
    NoFavouritesText => "Mark a game with the star on its page",
    // Category names (`ux.md` 2.2).
    ThisDevice => "This device",
    UsbStick => "USB stick",
    /// A decade: "1990s".
    Decade => "{}s",
    OnePlayer => "1 player",
    TwoPlayersTogether => "2 players together",
    TwoPlayersInTurns => "2 players in turns",
    ThreeOrMorePlayers => "3 and more players",
    ModelA500 => "A500 (OCS, ECS)",
    ModelA500Plus => "A500+",
    ModelA600 => "A600",
    ModelA1200 => "A1200 (AGA)",
    ModelA4000 => "A4000",
    ModelCd32 => "CD32",
    ModelCdtv => "CDTV",
    Joystick => "Joystick",
    Mouse => "Mouse",
    Keyboard => "Keyboard",
    Cd32Pad => "CD32 pad",
    LightGun => "Light gun",
    KindGames => "Games",
    Applications => "Applications",
    Demos => "Demos",
    DiskMagazines => "Disk magazines",
    LanguageCs => "Czech",
    LanguageDa => "Danish",
    LanguageDe => "German",
    LanguageEl => "Greek",
    LanguageEn => "English",
    LanguageEs => "Spanish",
    LanguageFi => "Finnish",
    LanguageFr => "French",
    LanguageHu => "Hungarian",
    LanguageIt => "Italian",
    LanguageNl => "Dutch",
    LanguageNo => "Norwegian",
    LanguagePl => "Polish",
    LanguagePt => "Portuguese",
    LanguageSv => "Swedish",
    // Genres (`metadata.md` 3.3).
    Platform => "Platform",
    JumpAndRun => "Jump and run",
    ActionPlatform => "Action platform",
    PuzzlePlatform => "Puzzle platform",
    SingleScreenPlatform => "Single-screen and flip-screen",
    CinematicPlatform => "Cinematic and climbing",
    Shooter => "Shooter",
    ShootEmUp => "Shoot 'em up",
    Horizontal => "Horizontal",
    Vertical => "Vertical",
    OtherShootEmUps => "Other shoot 'em ups",
    RunAndGun => "Run and gun",
    TopDownShooter => "Top-down and isometric",
    FirstPersonShooter => "First-person and 3D",
    GalleryShooter => "Gallery and target",
    Fighting => "Fighting",
    BeatEmUp => "Beat 'em up",
    OneOnOne => "One-on-one fighting",
    Arcade => "Arcade",
    BatAndBall => "Bat and ball",
    Maze => "Maze",
    SingleScreenArcade => "Single-screen arcade",
    Pinball => "Pinball",
    ActionAdventure => "Action-adventure",
    Adventure => "Adventure",
    PointAndClick => "Point-and-click",
    TextAdventure => "Text and illustrated text",
    OtherAdventure => "Other graphic adventures",
    RolePlaying => "Role-playing",
    Dungeon => "First-person dungeon",
    PartyRpg => "Party and overhead",
    ActionRpg => "Action RPG",
    Strategy => "Strategy",
    RealTime => "Real-time and god games",
    TurnBased => "Turn-based and 4X",
    Wargames => "Wargames",
    Economy => "Economy, trading and management",
    Tactics => "Tactics and squad",
    Simulation => "Simulation",
    Flight => "Flight and space combat",
    Vehicles => "Vehicles, naval and tanks",
    LifeSimulation => "Life and other",
    Racing => "Racing",
    BehindView => "Behind-view",
    TopDownRacing => "Top-down",
    Motorbikes => "Motorbikes and other vehicles",
    VehicularCombat => "Vehicular combat",
    Sports => "Sports",
    Football => "Football",
    FootballAction => "Action",
    FootballManagement => "Management",
    TeamSports => "Team ball sports",
    GolfCueTarget => "Golf, cue and target",
    Racket => "Racket",
    CombatSports => "Combat sports",
    MultiEvent => "Multi-event, winter and extreme",
    OtherSports => "Other sports",
    Puzzle => "Puzzle",
    FallingBlocks => "Falling blocks and matching",
    ActionPuzzle => "Action puzzle",
    LogicPuzzle => "Logic, tile and maze",
    WordQuiz => "Word, quiz and trivia",
    Board => "Board, cards and casino",
    BoardGames => "Chess and board games",
    CardsCasino => "Cards and casino",
    Educational => "Educational and kids",
    Other => "Other",
}

/// The text table of the chosen language.
pub struct Texts {
    language: Language,
}

impl Texts {
    /// The table for `language`; words it lacks are in English.
    pub fn new(language: Language) -> Texts {
        Texts { language }
    }

    pub fn language(&self) -> Language {
        self.language
    }

    /// The text of a word. English is the only table so far.
    pub fn get(&self, word: Word) -> &'static str {
        word.english()
    }

    /// The text of a word with its `{}` filled by `values` in order.
    pub fn fill(&self, word: Word, values: &[&str]) -> String {
        let mut text = String::new();
        let mut values = values.iter();
        let mut parts = self.get(word).split("{}");
        text.push_str(parts.next().unwrap_or_default());
        for part in parts {
            text.push_str(values.next().copied().unwrap_or_default());
            text.push_str(part);
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_text_is_all_caps_or_asks_to_click() {
        let texts = Texts::new(Language(*b"en"));
        for &word in Word::ALL {
            let text = texts.get(word);
            assert!(!text.is_empty(), "{word:?}");
            // The genre "Point-and-click" names a kind of game, not something to click.
            let text = text.replace("Point-and-click", "");
            assert!(!text.to_lowercase().contains("click"), "{word:?}: {text}");
            // Abbreviations (OK, ROM, AGA) are short; anything longer has lower-case letters.
            for part in text.split_whitespace() {
                let letters = part.chars().filter(|c| c.is_alphabetic()).count();
                assert!(
                    letters <= 4 || part.chars().any(char::is_lowercase),
                    "{word:?}: {text}"
                );
            }
        }
    }

    #[test]
    fn fill_puts_values_in_order() {
        let texts = Texts::new(Language(*b"de"));
        assert_eq!(texts.fill(Word::Games, &["1,204"]), "1,204 games");
        assert!(texts.fill(Word::Games, &[]).contains("games"));
        assert_eq!(texts.fill(Word::Play, &["x"]), "Play");
    }
}
