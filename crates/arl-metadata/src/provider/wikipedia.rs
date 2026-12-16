//! Wikipedia (CC BY-SA 4.0): the lead of a game's article as its description, in the user's
//! language or else in English, kept with licence and address.

use std::sync::{Arc, RwLock};
use std::time::SystemTime;

use arl_model::{Credit, Language, Link, MetadataRecord, ProviderId, Text};
use arl_net::{HttpError, Request, WorkContext};
use serde::Deserialize;

use crate::provider::wikidata::{Wikidata, timestamp};
use crate::{Clues, KnownGame, Provider, ProviderError};

/// Article leads from Wikipedia, found through Wikidata's links to the articles.
pub struct Wikipedia {
    wikidata: Arc<Wikidata>,
    language: RwLock<Language>,
}

impl Wikipedia {
    pub const ID: &'static str = "wikipedia";
    const LICENCE: &'static str = "CC BY-SA 4.0";

    pub fn new(wikidata: Arc<Wikidata>, language: Language) -> Wikipedia {
        Wikipedia {
            wikidata,
            language: RwLock::new(language),
        }
    }

    /// Sets the language whose article comes first.
    pub fn set_language(&self, language: Language) {
        *self
            .language
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = language;
    }

    /// The summary of an article: "https://de.wikipedia.org/wiki/A/B" →
    /// "https://de.wikipedia.org/api/rest_v1/page/summary/A%2FB". Wikidata writes the title
    /// percent-encoded but for `/`, which the summary takes as one path segment.
    fn summary_address(article: &str) -> Option<String> {
        let (site, title) = article.split_once("/wiki/")?;
        Some(format!(
            "{site}/api/rest_v1/page/summary/{}",
            title.replace('/', "%2F")
        ))
    }

    /// The lead of an article; `None` when the article is gone or has no lead (a disambiguation
    /// page, a redirect to a section).
    fn lead(article: &str, ctx: &dyn WorkContext) -> Result<Option<Text>, ProviderError> {
        #[derive(Deserialize)]
        struct Summary {
            #[serde(rename = "type")]
            kind: String,
            #[serde(default)]
            extract: String,
            lang: Option<String>,
            content_urls: Option<Addresses>,
        }
        #[derive(Deserialize)]
        struct Addresses {
            desktop: Option<Page>,
        }
        #[derive(Deserialize)]
        struct Page {
            page: String,
        }

        let Some(address) = Wikipedia::summary_address(article) else {
            return Ok(None);
        };
        ctx.checkpoint()?;
        let response = match ctx.http().get(&Request::new(address)) {
            Err(HttpError::Status(404)) => return Ok(None),
            response => response?,
        };
        let summary: Summary = serde_json::from_slice(&response.body)
            .map_err(|error| ProviderError::Format(format!("Wikipedia summary: {error}")))?;
        let text = summary.extract.trim();
        if summary.kind != "standard" || text.is_empty() {
            return Ok(None);
        }
        let page = summary
            .content_urls
            .and_then(|addresses| addresses.desktop)
            .map(|desktop| desktop.page)
            .filter(|page| page.starts_with("https://"))
            .unwrap_or_else(|| article.to_string());
        let language = summary
            .lang
            .as_deref()
            .and_then(Language::parse)
            .or_else(|| {
                let site = article.strip_prefix("https://")?;
                Language::parse(site.split('.').next()?)
            });
        Ok(Some(Text {
            language,
            text: text.to_string(),
            licence: Some(Wikipedia::LICENCE.to_string()),
            address: Some(page),
        }))
    }
}

impl Provider for Wikipedia {
    fn id(&self) -> ProviderId {
        ProviderId(Wikipedia::ID.into())
    }

    fn credit(&self) -> Credit {
        Credit {
            provider: self.id(),
            name: "Wikipedia".to_string(),
            licence: Some(Wikipedia::LICENCE.to_string()),
            address: Some("https://www.wikipedia.org/".to_string()),
        }
    }

    /// One request for the article in the user's language; a second for the English one when
    /// that has none or no lead.
    fn record(
        &self,
        known: Option<&KnownGame>,
        _clues: &Clues,
        ctx: &dyn WorkContext,
    ) -> Result<Option<MetadataRecord>, ProviderError> {
        const ENGLISH: Language = Language(*b"en");
        let Some(known) = known else {
            return Ok(None);
        };
        let language = *self
            .language
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut languages = vec![language];
        if language != ENGLISH {
            languages.push(ENGLISH);
        }
        for language in languages {
            let Some(article) = self.wikidata.article(known, language) else {
                continue;
            };
            if let Some(text) = Wikipedia::lead(&article, ctx)? {
                let mut record = MetadataRecord::new(self.id(), timestamp(SystemTime::now()));
                record.links.push(Link {
                    name: "Wikipedia".to_string(),
                    address: text.address.clone().unwrap_or(article),
                });
                record.descriptions.push(text);
                return Ok(Some(record));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use arl_model::KnownId;
    use arl_testkit::StickTree;

    use super::*;
    use crate::index::tests::{Context, fixtures};
    use crate::provider::wikidata::tests::{answer, clues, sample, service};

    const EN: &str =
        "https://en.wikipedia.org/api/rest_v1/page/summary/Turrican_II:_The_Final_Fight";
    const DE: &str =
        "https://de.wikipedia.org/api/rest_v1/page/summary/Turrican_II:_The_Final_Fight";
    const FR: &str =
        "https://fr.wikipedia.org/api/rest_v1/page/summary/Turrican_II:_The_Final_Fight";

    fn language(code: &str) -> Language {
        Language::parse(code).unwrap()
    }

    fn turrican2() -> KnownGame {
        KnownGame {
            id: KnownId("hol:1535".into()),
            ids: vec![KnownId("hol:1535".into())],
            title: "Turrican II: The Final Fight".to_string(),
            year: None,
            publisher: None,
        }
    }

    /// Wikipedia on the recorded Wikidata items, with the recorded summaries.
    fn sample_wikipedia(folder: &StickTree, user: &str, fr: &str) -> Wikipedia {
        let wikipedia = Wikipedia::new(Arc::new(sample(folder)), language(user));
        let summaries = fixtures().join("http/wikipedia");
        folder.add_file(
            "answers.txt",
            format!(
                "{}{EN} {}\n{DE} {}\n{FR} {fr}\n",
                answer(),
                summaries.join("en-turrican2.http").display(),
                summaries.join("de-turrican2.http").display(),
            )
            .as_bytes(),
        );
        wikipedia
    }

    #[test]
    fn the_lead_in_the_user_language_keeps_licence_and_address() {
        let folder = service();
        let wikipedia = sample_wikipedia(&folder, "de", "!404");
        let ctx = Context::new(folder.root());
        let record = wikipedia
            .record(Some(&turrican2()), &clues("Turrican2.lha"), &ctx)
            .unwrap()
            .unwrap();
        assert_eq!(record.provider, ProviderId("wikipedia".into()));
        let [text] = record.descriptions.as_slice() else {
            panic!("one description");
        };
        assert_eq!(text.language, Some(language("de")));
        assert!(
            text.text
                .starts_with("Turrican II: The Final Fight ist ein Computerspiel")
        );
        assert_eq!(text.licence.as_deref(), Some("CC BY-SA 4.0"));
        assert_eq!(
            text.address.as_deref(),
            Some("https://de.wikipedia.org/wiki/Turrican_II%3A_The_Final_Fight")
        );
        assert_eq!(record.links[0].address, text.address.clone().unwrap());
        assert_eq!(wikipedia.credit().licence.as_deref(), Some("CC BY-SA 4.0"));
    }

    #[test]
    fn english_comes_when_the_language_has_no_lead() {
        let folder = service();
        let ctx = Context::new(folder.root());
        let english = |user: &str, fr: &str| {
            let wikipedia = sample_wikipedia(&folder, user, fr);
            let record = wikipedia
                .record(Some(&turrican2()), &clues("Turrican2.lha"), &ctx)
                .unwrap()
                .unwrap();
            let text = &record.descriptions[0];
            assert_eq!(text.language, Some(language("en")));
            assert!(
                text.text
                    .contains("run and gun video game developed by Factor 5")
            );
            assert_eq!(
                text.address.as_deref(),
                Some("https://en.wikipedia.org/wiki/Turrican_II%3A_The_Final_Fight")
            );
        };
        // No Spanish article.
        english("es", "!404");
        // A French article that is gone.
        english("fr", "!404");
        // A French page without a lead.
        folder.add_file(
            "fr.json",
            br#"{"type":"disambiguation","extract":"Turrican II may refer to:","lang":"fr"}"#,
        );
        english("fr", "fr.json");

        // The user's language changes.
        let wikipedia = sample_wikipedia(&folder, "en", "!404");
        wikipedia.set_language(language("de"));
        let record = wikipedia
            .record(Some(&turrican2()), &clues("Turrican2.lha"), &ctx)
            .unwrap()
            .unwrap();
        assert_eq!(record.descriptions[0].language, Some(language("de")));
    }

    #[test]
    fn failures_are_errors_and_unknown_games_have_no_record() {
        let folder = service();
        let wikipedia = sample_wikipedia(&folder, "fr", "!offline");
        let ctx = Context::new(folder.root());
        assert_eq!(
            wikipedia.record(Some(&turrican2()), &clues("Turrican2.lha"), &ctx),
            Err(ProviderError::Http(HttpError::Offline))
        );
        folder.add_file("fr.json", b"<html>not a summary</html>");
        let wikipedia = sample_wikipedia(&folder, "fr", "fr.json");
        assert!(matches!(
            wikipedia.record(Some(&turrican2()), &clues("Turrican2.lha"), &ctx),
            Err(ProviderError::Format(_))
        ));

        let unknown = KnownGame {
            ids: vec![KnownId("hol:999999".into())],
            ..turrican2()
        };
        assert_eq!(
            wikipedia.record(Some(&unknown), &clues("Game.lha"), &ctx),
            Ok(None)
        );
        assert_eq!(wikipedia.record(None, &clues("Game.lha"), &ctx), Ok(None));
    }

    #[test]
    fn the_records_of_the_four_providers_merge_by_the_standard_policy() {
        use crate::{GenreMapper, LibretroThumbnails, MergePolicy, Merger, WhdloadDe};

        let folder = service();
        let mut answers = answer();
        for site in ["libretro", "whdload.de"] {
            let recorded = fixtures().join("http").join(site);
            let lines = std::fs::read_to_string(recorded.join("answers.txt")).unwrap();
            for (address, file) in lines.lines().filter_map(|line| line.split_once(' ')) {
                answers += &format!("{address} {}\n", recorded.join(file).display());
            }
        }
        let summaries = fixtures().join("http/wikipedia");
        answers += &format!("{DE} {}\n", summaries.join("de-turrican2.http").display());
        folder.add_file("answers.txt", answers.as_bytes());
        let ctx = Context::new(folder.root());

        let wikidata = Arc::new(sample(&folder));
        let providers: [&dyn Provider; 4] = [
            &*wikidata,
            &Wikipedia::new(wikidata.clone(), language("de")),
            &LibretroThumbnails::open(folder.path("cache/libretro-thumbnails.txt")),
            &WhdloadDe,
        ];
        let known = KnownGame {
            ids: vec![
                KnownId("hol:1535".into()),
                KnownId("whdload:Turrican2".into()),
            ],
            ..turrican2()
        };
        let mut clues = clues("Turrican2_v2.3_0029.lha");
        clues.slaves = vec!["Turrican2/Turrican2.Slave".to_string()];
        let records: Vec<MetadataRecord> = providers
            .iter()
            .filter_map(|provider| provider.record(Some(&known), &clues, &ctx).unwrap())
            .collect();
        assert_eq!(records.len(), 4);

        let genres = Arc::new(GenreMapper::new(crate::genre::tests::tree()));
        let merged = Merger::new(genres).merge(&records, &MergePolicy::standard(language("de")));
        let id = |text: &str| ProviderId(text.into());
        assert_eq!(merged.title.unwrap().provider, id("wikidata"));
        let description = merged.description.unwrap();
        assert_eq!(description.provider, id("wikipedia"));
        assert!(description.value.licence.is_some() && description.value.address.is_some());
        assert_eq!(merged.cover.unwrap().provider, id("libretro"));
        assert_eq!(merged.instructions.unwrap().provider, id("whdload-de"));
        for provider in ["wikidata", "wikipedia", "libretro", "whdload-de"] {
            assert!(merged.providers.contains(&id(provider)), "{provider}");
        }
    }

    #[test]
    fn summaries_take_the_title_as_one_segment() {
        assert_eq!(
            Wikipedia::summary_address("https://en.wikipedia.org/wiki/AC/DC").as_deref(),
            Some("https://en.wikipedia.org/api/rest_v1/page/summary/AC%2FDC")
        );
        assert_eq!(
            Wikipedia::summary_address(
                "https://fr.wikipedia.org/wiki/Agony_(jeu_vid%C3%A9o,_1992)"
            )
            .as_deref(),
            Some("https://fr.wikipedia.org/api/rest_v1/page/summary/Agony_(jeu_vid%C3%A9o,_1992)")
        );
    }
}
