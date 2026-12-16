//! Wikipedia (CC BY-SA 4.0): the lead of a game's article as its description, in the user's
//! language or else in English, kept with licence and address. The English leads of all games
//! are bulk data: shipped as a snapshot, refreshed in batches; other languages are asked per game.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime};

use arl_model::{Credit, Language, Link, MetadataRecord, ProviderId, Text, Timestamp};
use arl_net::{HttpError, Request, RetryAfter, WorkContext};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde::{Deserialize, Serialize};

use crate::provider::wikidata::{Wikidata, encode, newer, save, timestamp};
use crate::{Clues, KnownGame, Provider, ProviderError};

/// Article leads from Wikipedia, found through Wikidata's links to the articles.
pub struct Wikipedia {
    wikidata: Arc<Wikidata>,
    language: RwLock<Language>,
    leads: RwLock<Arc<Leads>>,
    /// Where `refresh` keeps what it fetched, for the next start.
    saved: PathBuf,
}

impl Wikipedia {
    pub const ID: &'static str = "wikipedia";
    /// The name of the shipped snapshot of English leads in `data/db/` and of the refreshed copy.
    pub const FILE: &'static str = "wikipedia-amiga.json.gz";
    const LICENCE: &'static str = "CC BY-SA 4.0";
    const ENGLISH: Language = Language(*b"en");
    /// The English articles, as Wikidata links them.
    const ARTICLES: &'static str = "https://en.wikipedia.org/wiki/";

    /// With the newer of the shipped leads and the copy an earlier `refresh` saved; no leads when
    /// neither can be read.
    pub fn open(
        wikidata: Arc<Wikidata>,
        language: Language,
        snapshot: &Path,
        saved: PathBuf,
    ) -> Wikipedia {
        let leads = newer(snapshot, &saved, Leads::read).unwrap_or_default();
        Wikipedia {
            wikidata,
            language: RwLock::new(language),
            leads: RwLock::new(Arc::new(leads)),
            saved,
        }
    }

    /// Sets the language whose article comes first.
    pub fn set_language(&self, language: Language) {
        *self
            .language
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = language;
    }

    /// How many games have an English lead.
    pub fn described(&self) -> usize {
        let leads = self.leads();
        leads
            .by_article
            .values()
            .filter(|lead| !lead.text.is_empty())
            .count()
    }

    fn leads(&self) -> Arc<Leads> {
        self.leads
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// The description of a lead: its paragraphs with single spaces, as many as fit in 1,200 bytes,
    /// the first one always (cut after its last sentence that fits). `None` under 100 bytes: such a
    /// lead says no more than the facts line ("X is a 1990 video game published by Y.").
    fn description(lead: &str) -> Option<String> {
        const LEAST: usize = 100;
        const MOST: usize = 1200;
        let mut paragraphs = lead
            .lines()
            .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|paragraph| !paragraph.is_empty());
        let mut text = paragraphs.next()?;
        if text.len() > MOST {
            // A sentence ends with '.', '!' or '?' before a space.
            let end = (text.match_indices(['.', '!', '?']))
                .map(|(at, _)| at + 1)
                .take_while(|&end| end <= MOST)
                .filter(|&end| text[end..].starts_with(' '))
                .last();
            if let Some(end) = end {
                text.truncate(end);
            }
        }
        for paragraph in paragraphs {
            if text.len() + 1 + paragraph.len() > MOST {
                break;
            }
            text.push('\n');
            text.push_str(&paragraph);
        }
        (text.len() >= LEAST).then_some(text)
    }

    /// The title of an English article: "…/wiki/Whale%27s_Voyage" → "Whale's Voyage".
    fn title(article: &str) -> String {
        let path = article.strip_prefix(Wikipedia::ARTICLES).unwrap_or(article);
        let bytes = path.as_bytes();
        let mut title = Vec::with_capacity(bytes.len());
        let mut at = 0;
        while at < bytes.len() {
            let escape = bytes
                .get(at + 1..at + 3)
                .filter(|hex| bytes[at] == b'%' && hex.iter().all(u8::is_ascii_hexdigit));
            match escape {
                Some(hex) => {
                    let hex = std::str::from_utf8(hex).unwrap_or_default();
                    title.push(u8::from_str_radix(hex, 16).unwrap_or_default());
                    at += 3;
                }
                None => {
                    title.push(bytes[at]);
                    at += 1;
                }
            }
        }
        String::from_utf8_lossy(&title).replace('_', " ")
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

    /// The lead of an article, asked for online; `None` when the article is gone or has no lead
    /// (a disambiguation page, a redirect to a section) or only a short one.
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
        let text = match summary.kind.as_str() {
            "standard" => Wikipedia::description(&summary.extract),
            _ => None,
        };
        let Some(text) = text else {
            return Ok(None);
        };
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
            text,
            licence: Some(Wikipedia::LICENCE.to_string()),
            address: Some(page),
        }))
    }

    /// The leads of up to 20 English articles, the most TextExtracts gives in one answer. An
    /// article that redirects gets none: Wikidata links a redirect on purpose, to a broader
    /// article or a section of one. Asks again while the answer says to continue or that the
    /// databases lag (`maxlag`, which comes as 200 with `Retry-After`).
    fn batch(articles: &[String], ctx: &dyn WorkContext) -> Result<Vec<Lead>, ProviderError> {
        #[derive(Deserialize)]
        struct Answer {
            #[serde(default)]
            query: Query,
            error: Option<Failure>,
            #[serde(rename = "continue")]
            more: Option<serde_json::Map<String, serde_json::Value>>,
        }
        #[derive(Default, Deserialize)]
        struct Query {
            #[serde(default)]
            normalized: Vec<Renamed>,
            #[serde(default)]
            redirects: Vec<Renamed>,
            #[serde(default)]
            pages: Vec<Page>,
        }
        #[derive(Deserialize)]
        struct Renamed {
            from: String,
            to: String,
        }
        #[derive(Deserialize)]
        struct Page {
            title: String,
            extract: Option<String>,
        }
        #[derive(Deserialize)]
        struct Failure {
            code: String,
            #[serde(default)]
            info: String,
        }
        const ADDRESS: &str = "https://en.wikipedia.org/w/api.php?action=query&format=json\
            &formatversion=2&prop=extracts&exintro=1&explaintext=1&exlimit=20&redirects=1\
            &maxlag=5&titles=";
        const LAGS: u32 = 5;

        let titles: Vec<String> = articles
            .iter()
            .map(|article| Wikipedia::title(article))
            .collect();
        let address = format!("{ADDRESS}{}", encode(&titles.join("|")));
        let mut normalized = HashMap::new();
        let mut redirected = HashSet::new();
        let mut extracts = HashMap::new();
        let (mut more, mut lags) = (String::new(), 0);
        loop {
            ctx.checkpoint()?;
            let response = ctx.http().get(&Request::new(format!("{address}{more}")))?;
            let answer: Answer = serde_json::from_slice(&response.body)
                .map_err(|error| ProviderError::Format(format!("Wikipedia extracts: {error}")))?;
            if let Some(failure) = answer.error {
                if failure.code != "maxlag" || lags == LAGS {
                    let Failure { code, info } = failure;
                    return Err(ProviderError::Format(format!("Wikipedia: {code}: {info}")));
                }
                lags += 1;
                let now = timestamp(SystemTime::now()).0;
                let wait = (response.header("Retry-After").and_then(RetryAfter::parse))
                    .map_or(Duration::from_secs(5), |after| after.wait(now));
                std::thread::sleep(wait.min(Duration::from_secs(60)));
                continue;
            }
            for Renamed { from, to } in answer.query.normalized {
                normalized.insert(from, to);
            }
            redirected.extend(
                answer
                    .query
                    .redirects
                    .into_iter()
                    .map(|redirect| redirect.from),
            );
            for page in answer.query.pages {
                if let Some(extract) = page.extract {
                    extracts.insert(page.title, extract);
                }
            }
            let Some(next) = answer.more else {
                break;
            };
            more = next
                .iter()
                .map(|(key, value)| {
                    let value = value
                        .as_str()
                        .map_or_else(|| value.to_string(), String::from);
                    format!("&{}={}", encode(key), encode(&value))
                })
                .collect();
        }
        Ok(articles
            .iter()
            .zip(titles)
            .map(|(article, title)| {
                let title = normalized.remove(&title).unwrap_or(title);
                let text = match redirected.contains(&title) {
                    true => None,
                    false => (extracts.get(&title)).and_then(|lead| Wikipedia::description(lead)),
                };
                Lead {
                    article: article.clone(),
                    title,
                    text: text.unwrap_or_default(),
                }
            })
            .collect())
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

    /// Asks for the leads of all English articles of Wikidata, 20 a request; keeps the leads it
    /// had on any failure.
    fn refresh(&self, ctx: &dyn WorkContext) -> Result<(), ProviderError> {
        let articles = self.wikidata.articles(Wikipedia::ENGLISH);
        if articles.is_empty() {
            return Err(ProviderError::Format(
                "Wikidata links no English articles".to_string(),
            ));
        }
        let mut leads = Vec::with_capacity(articles.len());
        for batch in articles.chunks(20) {
            leads.extend(Wikipedia::batch(batch, ctx)?);
        }
        // In the order of the addresses, so that two snapshots compare line by line.
        leads.sort_by(|a, b| a.article.cmp(&b.article));
        let mut json = Vec::new();
        for lead in &leads {
            serde_json::to_writer(&mut json, lead)
                .map_err(|error| ProviderError::Io(error.to_string()))?;
            json.push(b'\n');
        }
        let mut gzip = GzEncoder::new(Vec::new(), Compression::best());
        gzip.write_all(&json)?;
        save(&self.saved, &gzip.finish()?)?;
        let leads = Leads::new(leads, timestamp(SystemTime::now()));
        *self
            .leads
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Arc::new(leads);
        Ok(())
    }

    /// The lead in the user's language, asked for online; else, and without a network, the English
    /// one of the bulk data, which is asked for online only when the bulk data lacks the article.
    fn record(
        &self,
        known: Option<&KnownGame>,
        _clues: &Clues,
        ctx: &dyn WorkContext,
    ) -> Result<Option<MetadataRecord>, ProviderError> {
        let Some(known) = known else {
            return Ok(None);
        };
        let language = *self
            .language
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let leads = self.leads();
        let english = self.wikidata.article(known, Wikipedia::ENGLISH);
        let bulk = english
            .as_ref()
            .and_then(|article| leads.by_article.get(article));
        let now = timestamp(SystemTime::now());
        let own = match self.wikidata.article(known, language) {
            Some(article) if language != Wikipedia::ENGLISH => {
                match Wikipedia::lead(&article, ctx) {
                    Err(ProviderError::Http(HttpError::Offline))
                        if bulk.is_some_and(|lead| !lead.text.is_empty()) =>
                    {
                        None
                    }
                    lead => lead?,
                }
            }
            _ => None,
        };
        let found = match (own, bulk, english) {
            (Some(text), _, _) => Some((text, now)),
            (None, Some(lead), _) => lead.text().map(|text| (text, leads.fetched)),
            (None, None, Some(article)) => Wikipedia::lead(&article, ctx)?.map(|text| (text, now)),
            (None, None, None) => None,
        };
        Ok(found.map(|(text, fetched)| {
            let mut record = MetadataRecord::new(self.id(), fetched);
            if let Some(address) = &text.address {
                record.links.push(Link {
                    name: "Wikipedia".to_string(),
                    address: address.clone(),
                });
            }
            record.descriptions.push(text);
            record
        }))
    }
}

/// The English leads of the bulk data, by article.
struct Leads {
    by_article: HashMap<String, Lead>,
    fetched: Timestamp,
}

impl Default for Leads {
    fn default() -> Leads {
        Leads::new(Vec::new(), Timestamp(0))
    }
}

impl Leads {
    /// Leads of other sites (a damaged file) are left out.
    fn new(leads: Vec<Lead>, fetched: Timestamp) -> Leads {
        let by_article = leads
            .into_iter()
            .filter(|lead| lead.article.starts_with(Wikipedia::ARTICLES))
            .map(|lead| (lead.article.clone(), lead))
            .collect();
        Leads {
            by_article,
            fetched,
        }
    }

    /// Reads the snapshot: one lead per line in JSON, compressed with gzip.
    fn read(bytes: &[u8], fetched: Timestamp) -> Result<Leads, ProviderError> {
        let mut json = String::new();
        GzDecoder::new(bytes).read_to_string(&mut json)?;
        let leads = json
            .lines()
            .map(serde_json::from_str)
            .collect::<Result<Vec<Lead>, _>>()
            .map_err(|error| ProviderError::Format(format!("Wikipedia leads: {error}")))?;
        Ok(Leads::new(leads, fetched))
    }
}

/// An English lead as the snapshot keeps it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Lead {
    /// The address Wikidata links: "https://en.wikipedia.org/wiki/Turrican_II:_The_Final_Fight".
    article: String,
    title: String,
    /// Empty when the article has none worth showing (`Wikipedia::description`) or redirects.
    #[serde(default)]
    text: String,
}

impl Lead {
    /// As a description with licence and address; `None` without text.
    fn text(&self) -> Option<Text> {
        (!self.text.is_empty()).then(|| Text {
            language: Some(Wikipedia::ENGLISH),
            text: self.text.clone(),
            licence: Some(Wikipedia::LICENCE.to_string()),
            address: Some(self.article.clone()),
        })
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

    /// Wikipedia on the recorded Wikidata items with the leads of a snapshot, if there is one.
    fn open(folder: &StickTree, user: &str) -> Wikipedia {
        Wikipedia::open(
            Arc::new(sample(folder)),
            language(user),
            &folder.path("db/wikipedia-amiga.json.gz"),
            folder.path("cache/wikipedia-amiga.json.gz"),
        )
    }

    /// Wikipedia on the recorded Wikidata items, with the recorded summaries.
    fn sample_wikipedia(folder: &StickTree, user: &str, fr: &str) -> Wikipedia {
        let wikipedia = open(folder, user);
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
            &Wikipedia::open(
                wikidata.clone(),
                language("de"),
                &folder.path("missing.json.gz"),
                folder.path("cache/wikipedia-amiga.json.gz"),
            ),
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

    fn superfrog() -> KnownGame {
        KnownGame {
            id: KnownId("hol:2223".into()),
            ids: vec![KnownId("hol:2223".into())],
            title: "Superfrog".to_string(),
            year: None,
            publisher: None,
        }
    }

    #[test]
    fn the_shipped_leads_need_no_network() {
        // Only the Wikidata query has an answer: any request to Wikipedia would fail.
        let folder = service();
        let leads = concat!(
            r#"{"article":"https://en.wikipedia.org/wiki/Turrican_II:_The_Final_Fight","#,
            r#""title":"Turrican II: The Final Fight","text":"Turrican II: The Final Fight is a "#,
            r#"run and gun video game. It was developed by Factor 5 for the Amiga."}"#,
            "\n",
            r#"{"article":"https://en.wikipedia.org/wiki/Superfrog","title":"Superfrog","text":""}"#,
            "\n",
        );
        let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
        gzip.write_all(leads.as_bytes()).unwrap();
        folder.add_file("db/wikipedia-amiga.json.gz", &gzip.finish().unwrap());
        let ctx = Context::new(folder.root());
        let wikipedia = open(&folder, "en");
        assert_eq!(wikipedia.described(), 1);
        let record = wikipedia
            .record(Some(&turrican2()), &clues("Turrican2.lha"), &ctx)
            .unwrap()
            .unwrap();
        let text = &record.descriptions[0];
        assert!(text.text.contains("developed by Factor 5"));
        assert_eq!(text.language, Some(language("en")));
        assert_eq!(text.licence.as_deref(), Some("CC BY-SA 4.0"));
        let article = "https://en.wikipedia.org/wiki/Turrican_II:_The_Final_Fight";
        assert_eq!(text.address.as_deref(), Some(article));
        assert_eq!(record.links[0].address, article);
        // An article without a lead worth showing is not asked for.
        let superfrog = wikipedia.record(Some(&superfrog()), &clues("Superfrog.lha"), &ctx);
        assert_eq!(superfrog, Ok(None));

        // The user's language when it can be asked for; the English lead without a network.
        folder.add_file(
            "answers.txt",
            format!("{}{DE} !offline\n", answer()).as_bytes(),
        );
        let wikipedia = open(&folder, "de");
        let record = wikipedia
            .record(Some(&turrican2()), &clues("Turrican2.lha"), &ctx)
            .unwrap()
            .unwrap();
        assert_eq!(record.descriptions[0].language, Some(language("en")));
        let summary = fixtures().join("http/wikipedia/de-turrican2.http");
        folder.add_file(
            "answers.txt",
            format!("{}{DE} {}\n", answer(), summary.display()).as_bytes(),
        );
        let record = wikipedia
            .record(Some(&turrican2()), &clues("Turrican2.lha"), &ctx)
            .unwrap()
            .unwrap();
        assert_eq!(record.descriptions[0].language, Some(language("de")));
    }

    #[test]
    fn a_refresh_asks_for_the_leads_in_batches_and_saves_them() {
        const API: &str = "https://en.wikipedia.org/w/api.php?action=query&format=json\
            &formatversion=2&prop=extracts&exintro=1&explaintext=1&exlimit=20&redirects=1\
            &maxlag=5&titles=Turrican%7CEye%20of%20the%20Beholder%20%28video%20game%29%7C\
            The%20Chaos%20Engine%7CTurrican%20II%3A%20The%20Final%20Fight%7C\
            Lemmings%202%3A%20The%20Tribes%7CSuperfrog%7CAgony%20%281992%20video%20game%29%7C\
            The%20Lost%20Vikings";
        let folder = service();
        // The second part of the answer comes after the "continue" of the first.
        folder.add_file(
            "first.json",
            concat!(
                r#"{"continue":{"excontinue":4,"continue":"||"},"query":{"#,
                r#""redirects":[{"from":"Turrican","to":"Turrican (series)"}],"pages":["#,
                r#"{"title":"Turrican (series)","extract":"Turrican is a series of run and gun games, "#,
                r#"first released for the Commodore 64 in 1990 and later for the Amiga."},"#,
                r#"{"title":"Turrican II: The Final Fight","extract":"Turrican II: The Final Fight "#,
                r#"is a run and gun  video game.\nIt was developed by Factor 5 and published by "#,
                r#"Rainbow Arts.\n\n"}]}}"#
            )
            .as_bytes(),
        );
        folder.add_file(
            "second.json",
            concat!(
                r#"{"batchcomplete":true,"query":{"pages":["#,
                r#"{"title":"Superfrog","extract":"Superfrog is a 1993 platform game."},"#,
                r#"{"title":"The Lost Vikings","missing":true}]}}"#
            )
            .as_bytes(),
        );
        folder.add_file(
            "answers.txt",
            format!(
                "{}{API} first.json\n{API}&continue=%7C%7C&excontinue=4 second.json\n",
                answer()
            )
            .as_bytes(),
        );
        let ctx = Context::new(folder.root());
        let wikipedia = open(&folder, "en");
        wikipedia.refresh(&ctx).unwrap();
        assert_eq!(wikipedia.described(), 1);

        // The next start reads the saved copy: the lead without a request, the redirect and the
        // short lead as none.
        folder.add_file("answers.txt", b"");
        let wikipedia = Wikipedia::open(
            Arc::new(sample(&service())),
            language("en"),
            &folder.path("missing.json.gz"),
            folder.path("cache/wikipedia-amiga.json.gz"),
        );
        let record = wikipedia
            .record(Some(&turrican2()), &clues("Turrican2.lha"), &ctx)
            .unwrap()
            .unwrap();
        assert_eq!(
            record.descriptions[0].text,
            "Turrican II: The Final Fight is a run and gun video game.\n\
             It was developed by Factor 5 and published by Rainbow Arts."
        );
        let turrican = KnownGame {
            ids: vec![KnownId("hol:1533".into())],
            ..turrican2()
        };
        for game in [turrican, superfrog()] {
            assert_eq!(
                wikipedia.record(Some(&game), &clues("Game.lha"), &ctx),
                Ok(None)
            );
        }
    }

    #[test]
    fn short_leads_are_no_description_and_long_ones_are_cut() {
        let sentence = "This sentence has a length of fifty bytes in all. ";
        assert_eq!(
            Wikipedia::description("Globdule is a 1993 video game."),
            None
        );
        assert_eq!(Wikipedia::description(" \n\n "), None);
        // Whole paragraphs while they fit; the first is cut after its last sentence that fits.
        let paragraph = sentence.repeat(10);
        let lead = [paragraph.as_str(); 4].join("\n\n");
        let text = Wikipedia::description(&lead).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.lines().all(|line| line.len() == 499));
        let text = Wikipedia::description(&sentence.repeat(30)).unwrap();
        assert!(text.len() <= 1200 && text.len() > 1100 && text.ends_with("all."));
    }

    #[test]
    fn titles_are_decoded_from_the_address() {
        assert_eq!(
            Wikipedia::title("https://en.wikipedia.org/wiki/Whale%27s_Voyage"),
            "Whale's Voyage"
        );
        assert_eq!(
            Wikipedia::title("https://en.wikipedia.org/wiki/Mot%C3%B6rhead_(video_game)%zz"),
            "Motörhead (video game)%zz"
        );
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
