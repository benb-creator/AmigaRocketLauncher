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
