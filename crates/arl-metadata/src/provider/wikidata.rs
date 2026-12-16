//! Wikidata (CC0): one query gives all items with a Hall of Light id, with their ids at other
//! sites, date, companies, genres, YouTube videos and Wikipedia articles.

use std::collections::HashMap;
use std::fmt::Write;
use std::iter;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::SystemTime;

use arl_model::{
    Credit, KnownId, Language, MetadataRecord, PartialDate, ProviderId, Timestamp, TitleKey, Video,
    Year,
};
use arl_net::{Request, WorkContext};
use serde::{Deserialize, Serialize};

use crate::index::Reference;
use crate::{Clues, KnownGame, Provider, ProviderError};

/// Wikidata's crosswalk of Amiga games.
pub struct Wikidata {
    items: RwLock<Arc<Items>>,
    /// Where `refresh` keeps what it fetched, for the next start.
    saved: PathBuf,
}

impl Wikidata {
    pub const ID: &'static str = "wikidata";
    /// The name of the shipped snapshot in `data/db/` and of the refreshed copy.
    pub const FILE: &'static str = "wikidata-amiga.json";
    const SERVICE: &'static str = "https://query.wikidata.org/sparql?query=";
    /// One row per value, as `?item ?field ?value`: grouping in the query runs into the
    /// service's 60 s limit, and each branch starts from the items so that it stays small.
    /// Labels come in English or "mul" (the default for all languages), dates with precision
    /// and platform. Only software (Q7397, games and the applications Hall of Light lists): a
    /// wrong Hall of Light id on a locomotive gave a game the locomotive's article.
    const QUERY: &'static str = r#"
        SELECT ?item ?field ?value WITH {
          SELECT DISTINCT ?item WHERE { ?item wdt:P4671 [] . ?item wdt:P31/wdt:P279* wd:Q7397 }
        } AS %items WHERE {
          INCLUDE %items .
          { ?item rdfs:label ?value . FILTER(LANG(?value) IN ("en", "mul")) BIND("title" AS ?field) }
          UNION { ?item wdt:P4671 ?value . BIND("hol" AS ?field) }
          UNION { ?item wdt:P4846 ?value . BIND("lemon" AS ?field) }
          UNION { ?item wdt:P12225 ?value . BIND("whdload" AS ?field) }
          UNION { ?item wdt:P7683 ?value . BIND("openretro" AS ?field) }
          UNION { ?item wdt:P11688 ?value . BIND("mobygames" AS ?field) }
          UNION { ?item wdt:P1651 ?value . BIND("youtube" AS ?field) }
          UNION { VALUES (?property ?name) { (wdt:P123 "publisher") (wdt:P178 "developer") (wdt:P136 "genre") }
                  ?item ?property ?entity . ?entity rdfs:label ?value . FILTER(LANG(?value) IN ("en", "mul"))
                  BIND(CONCAT(?name, " ", STRAFTER(STR(?entity), "entity/")) AS ?field) }
          UNION { ?item p:P577 ?date .
                  ?date psv:P577 [ wikibase:timeValue ?time ; wikibase:timePrecision ?precision ] .
                  OPTIONAL { ?date pq:P400 ?platform }
                  BIND(CONCAT(STR(?time), " ", STR(?precision), " ",
                              COALESCE(STRAFTER(STR(?platform), "entity/"), "")) AS ?value)
                  BIND("date" AS ?field) }
          UNION { ?value schema:about ?item ; schema:isPartOf ?wiki .
                  FILTER(STRENDS(STR(?wiki), ".wikipedia.org/")) BIND("article" AS ?field) }
        }"#;

    /// The newer of the shipped snapshot and the copy an earlier `refresh` saved; no items when
    /// neither can be read.
    pub fn open(snapshot: &Path, saved: PathBuf) -> Wikidata {
        let items = newer(snapshot, &saved, |bytes, fetched| {
            serde_json::from_slice::<Vec<Item>>(bytes)
                .map(|items| Items::new(items, fetched))
                .map_err(|error| ProviderError::Format(error.to_string()))
        })
        .unwrap_or_default();
        Wikidata {
            items: RwLock::new(Arc::new(items)),
            saved,
        }
    }

    /// The address of the query.
    pub fn address() -> String {
        let query = Wikidata::QUERY.split_whitespace().collect::<Vec<_>>();
        format!("{}{}", Wikidata::SERVICE, encode(&query.join(" ")))
    }

    fn items(&self) -> Arc<Items> {
        self.items
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// The items for the reference index.
    pub fn references(&self) -> Vec<Reference> {
        self.items().items.iter().map(Item::reference).collect()
    }

    /// The address of the game's Wikipedia article in a language.
    pub fn article(&self, known: &KnownGame, language: Language) -> Option<String> {
        let items = self.items();
        let item = items.find(known)?;
        let host = format!("https://{language}.wikipedia.org/");
        item.articles
            .iter()
            .find(|article| article.starts_with(&host))
            .cloned()
    }

    /// The addresses of all items' Wikipedia articles in a language.
    pub fn articles(&self, language: Language) -> Vec<String> {
        let host = format!("https://{language}.wikipedia.org/");
        let items = self.items();
        let articles = items.items.iter().flat_map(|item| &item.articles);
        articles
            .filter(|article| article.starts_with(&host))
            .cloned()
            .collect()
    }
}

impl Provider for Wikidata {
    fn id(&self) -> ProviderId {
        ProviderId(Wikidata::ID.into())
    }

    fn credit(&self) -> Credit {
        Credit {
            provider: self.id(),
            name: "Wikidata".to_string(),
            licence: Some("CC0 1.0".to_string()),
            address: Some("https://www.wikidata.org/".to_string()),
        }
    }

    /// Asks the query service; keeps the items it had on any failure.
    fn refresh(&self, ctx: &dyn WorkContext) -> Result<(), ProviderError> {
        ctx.checkpoint()?;
        let mut request = Request::new(Wikidata::address());
        request.headers.push((
            "Accept".to_string(),
            "application/sparql-results+json".to_string(),
        ));
        let response = ctx.http().get(&request)?;
        let items = Items::parse(&response.body)?;
        let json =
            serde_json::to_vec(&items).map_err(|error| ProviderError::Io(error.to_string()))?;
        save(&self.saved, &json)?;
        let items = Items::new(items, timestamp(SystemTime::now()));
        *self
            .items
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Arc::new(items);
        Ok(())
    }

    fn record(
        &self,
        known: Option<&KnownGame>,
        _clues: &Clues,
        _ctx: &dyn WorkContext,
    ) -> Result<Option<MetadataRecord>, ProviderError> {
        let Some(known) = known else {
            return Ok(None);
        };
        let items = self.items();
        Ok(items.find(known).map(|item| item.record(items.fetched)))
    }
}

/// The items of one query answer, with an index of all their ids.
struct Items {
    items: Vec<Item>,
    by_id: HashMap<KnownId, usize>,
    fetched: Timestamp,
}

impl Default for Items {
    fn default() -> Items {
        Items::new(Vec::new(), Timestamp(0))
    }
}

impl Items {
    /// Items without a title or a Wikidata id (a damaged file) are left out.
    fn new(items: Vec<Item>, fetched: Timestamp) -> Items {
        let items: Vec<Item> = items
            .into_iter()
            .filter(|item| {
                !item.title.is_empty() && item.ids.first().is_some_and(|id| id.0.starts_with("wd:"))
            })
            .collect();
        let mut by_id = HashMap::new();
        for (n, item) in items.iter().enumerate() {
            for id in &item.ids {
                by_id.entry(id.clone()).or_insert(n);
            }
        }
        Items {
            items,
            by_id,
            fetched,
        }
    }

    /// The item of the game's Wikidata id, else of its first id that an item has.
    /// The item of a game: of several (a game joined with its add-on), the one with its title.
    fn find(&self, known: &KnownGame) -> Option<&Item> {
        let wikidata = known.ids.iter().filter(|id| id.0.starts_with("wd:"));
        let mut found = wikidata
            .chain(&known.ids)
            .filter_map(|id| self.by_id.get(id))
            .map(|&n| &self.items[n]);
        let first = found.next()?;
        let title = TitleKey::of(&known.title).full;
        Some(
            iter::once(first)
                .chain(found)
                .find(|item| TitleKey::of(&item.title).full == title)
                .unwrap_or(first),
        )
    }

    /// Reads the answer of the query service (SPARQL results in JSON): rows of item, field and
    /// value, joined per item in the order of the answer.
    fn parse(body: &[u8]) -> Result<Vec<Item>, ProviderError> {
        #[derive(Deserialize)]
        struct Answer {
            results: Results,
        }
        #[derive(Deserialize)]
        struct Results {
            bindings: Vec<Row>,
        }
        #[derive(Deserialize)]
        struct Row {
            item: Option<Term>,
            field: Option<Term>,
            value: Option<Term>,
        }
        #[derive(Deserialize)]
        struct Term {
            value: String,
            #[serde(rename = "xml:lang", default)]
            language: Option<String>,
        }

        let answer: Answer = serde_json::from_slice(body)
            .map_err(|error| ProviderError::Format(format!("Wikidata answer: {error}")))?;
        let mut drafts: Vec<Draft> = Vec::new();
        let mut by_item: HashMap<String, usize> = HashMap::new();
        for row in answer.results.bindings {
            let (Some(item), Some(field), Some(value)) = (row.item, row.field, row.value) else {
                continue;
            };
            let Some(id) = item
                .value
                .strip_prefix("http://www.wikidata.org/entity/")
                .filter(|id| Draft::is_item(id))
            else {
                continue;
            };
            let n = *by_item.entry(id.to_string()).or_insert_with(|| {
                drafts.push(Draft::new(id));
                drafts.len() - 1
            });
            drafts[n].add(&field.value, value.value.trim(), value.language.as_deref());
        }
        let items: Vec<Item> = drafts.into_iter().filter_map(Draft::item).collect();
        if items.is_empty() {
            return Err(ProviderError::Format(
                "Wikidata answer without items".to_string(),
            ));
        }
        Ok(items)
    }
}

/// An item as the snapshot keeps it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Item {
    /// "wd:Q2269628" first, then its ids at other sites: "hol:1535", "whdload:Turrican2Demo" …
    ids: Vec<KnownId>,
    title: String,
    #[serde(default)]
    date: Option<PartialDate>,
    #[serde(default)]
    publishers: Vec<String>,
    #[serde(default)]
    developers: Vec<String>,
    /// Labels as Wikidata writes them: "run and gun", "platform game".
    #[serde(default)]
    genres: Vec<String>,
    /// YouTube video ids.
    #[serde(default)]
    videos: Vec<String>,
    /// Articles in Wikipedias of a two-letter language: "https://de.wikipedia.org/wiki/…".
    #[serde(default)]
    articles: Vec<String>,
}

impl Item {
    fn companies(names: &[String]) -> Option<String> {
        Some(names.join(", ")).filter(|names| !names.is_empty())
    }

    fn reference(&self) -> Reference {
        Reference {
            ids: self.ids.clone(),
            title: self.title.clone(),
            year: self.date.map(|date| date.year),
            publisher: Item::companies(&self.publishers),
            developer: Item::companies(&self.developers),
            ..Reference::default()
        }
    }

    fn record(&self, fetched: Timestamp) -> MetadataRecord {
        let mut record = MetadataRecord::new(ProviderId(Wikidata::ID.into()), fetched);
        record.title = Some(self.title.clone());
        record.date = self.date;
        record.publisher = Item::companies(&self.publishers);
        record.developer = Item::companies(&self.developers);
        record.genre_labels = self.genres.clone();
        record.videos = self
            .videos
            .iter()
            .map(|video| Video {
                title: self.title.clone(),
                source: "YouTube".to_string(),
                address: format!("https://www.youtube.com/watch?v={video}"),
                preview: None,
                seconds: None,
            })
            .collect();
        record.ids = self.ids.clone();
        record
    }
}

/// An item while the rows of the answer come in.
struct Draft {
    item: Item,
    /// English and "mul" label.
    titles: [Option<String>; 2],
    /// Dates of the Amiga (true) and without platform (false).
    dates: Vec<(bool, PartialDate)>,
    /// Labels of publishers, developers and genres: field, entity, English and "mul" label.
    labels: Vec<(String, String, [Option<String>; 2])>,
}

impl Draft {
    fn new(id: &str) -> Draft {
        Draft {
            item: Item {
                ids: vec![KnownId(format!("wd:{id}").into())],
                ..Item::default()
            },
            titles: [None, None],
            dates: Vec::new(),
            labels: Vec::new(),
        }
    }

    /// "Q2269628".
    fn is_item(id: &str) -> bool {
        id.strip_prefix('Q')
            .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
    }

    /// Takes one row; values that do not fit their field are dropped.
    fn add(&mut self, field: &str, value: &str, language: Option<&str>) {
        if value.is_empty() {
            return;
        }
        // English before "mul": the language-neutral label is the fallback.
        let slot = match language {
            Some("en") => Some(0),
            Some("mul") => Some(1),
            _ => None,
        };
        let number = value.bytes().all(|b| b.is_ascii_digit());
        let word = !value.contains(|c: char| c.is_whitespace() || c == '/');
        let site = match field {
            "hol" | "lemon" | "mobygames" if number => Some(field),
            "whdload" | "openretro" if word => Some(field),
            _ => None,
        };
        if let Some(site) = site {
            let id = KnownId(format!("{site}:{value}").into());
            if !self.item.ids.contains(&id) {
                self.item.ids.push(id);
            }
            return;
        }
        match (field, slot) {
            ("title", Some(slot)) => self.titles[slot] = Some(value.to_string()),
            ("youtube", _) if word && value.is_ascii() => self.item.videos.push(value.to_string()),
            ("date", _) => {
                if let Some(date) = Draft::date(value) {
                    self.dates.push(date);
                }
            }
            ("article", _) if Draft::is_article(value) => {
                self.item.articles.push(value.to_string());
            }
            (_, Some(slot)) => {
                let Some((name, entity)) = field.split_once(' ') else {
                    return;
                };
                if !matches!(name, "publisher" | "developer" | "genre") {
                    return;
                }
                let at = match self
                    .labels
                    .iter()
                    .position(|(known, of, _)| known == name && of == entity)
                {
                    Some(at) => at,
                    None => {
                        self.labels
                            .push((name.to_string(), entity.to_string(), [None, None]));
                        self.labels.len() - 1
                    }
                };
                self.labels[at].2[slot] = Some(value.to_string());
            }
            _ => {}
        }
    }

    /// "1991-01-01T00:00:00Z 9 Q100047": time, precision (9 year, 10 month, 11 day), platform.
    /// Dates for another platform than the Amiga are no dates of the Amiga game.
    fn date(value: &str) -> Option<(bool, PartialDate)> {
        const AMIGA: &str = "Q100047";
        let mut parts = value.split(' ');
        let time = parts.next()?;
        let precision: u8 = parts.next()?.parse().ok()?;
        let platform = parts.next().unwrap_or_default();
        if !platform.is_empty() && platform != AMIGA || precision < 9 {
            return None;
        }
        let number = |at: usize, length: usize| time.get(at..at + length)?.parse::<u16>().ok();
        let year = number(0, 4).filter(|year| (1950..=2100).contains(year))?;
        let month = number(5, 2)
            .filter(|month| precision >= 10 && (1..=12).contains(month))
            .map(|month| month as u8);
        let day = number(8, 2)
            .filter(|day| month.is_some() && precision >= 11 && (1..=31).contains(day))
            .map(|day| day as u8);
        Some((
            platform == AMIGA,
            PartialDate {
                year: Year(year),
                month,
                day,
            },
        ))
    }

    /// "https://de.wikipedia.org/wiki/…": only Wikipedias of a two-letter language can be the
    /// user's language.
    fn is_article(address: &str) -> bool {
        address
            .strip_prefix("https://")
            .and_then(|rest| rest.split_once(".wikipedia.org/wiki/"))
            .is_some_and(|(language, title)| {
                Language::parse(language).is_some()
                    && language.bytes().all(|b| b.is_ascii_lowercase())
                    && !title.is_empty()
                    && !title.contains(|c: char| c.is_whitespace() || c == '#' || c == '?')
            })
    }

    /// The item, if it has a title: the earliest Amiga date, else the earliest without platform;
    /// labels in English, else "mul".
    fn item(self) -> Option<Item> {
        let [english, neutral] = self.titles;
        let mut item = self.item;
        item.title = english.or(neutral)?;
        item.date = self
            .dates
            .iter()
            .min_by_key(|(amiga, date)| (!amiga, *date))
            .map(|(_, date)| *date);
        for (name, _, [english, neutral]) in self.labels {
            let Some(label) = english.or(neutral) else {
                continue;
            };
            let list = match name.as_str() {
                "publisher" => &mut item.publishers,
                "developer" => &mut item.developers,
                _ => &mut item.genres,
            };
            if !list.contains(&label) {
                list.push(label);
            }
        }
        Some(item)
    }
}

// Generic utilities of the providers.

/// Percent-encodes all but the unreserved characters, for a path segment or a query value.
pub(crate) fn encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

/// A system time as seconds since 1970.
pub(crate) fn timestamp(time: SystemTime) -> Timestamp {
    Timestamp(
        time.duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs() as i64),
    )
}

/// What `read` makes of the newer of a shipped snapshot and the copy a refresh saved, with the
/// file's time; the other file when that one cannot be read, `None` when neither can.
pub(crate) fn newer<T>(
    snapshot: &Path,
    saved: &Path,
    read: impl Fn(&[u8], Timestamp) -> Result<T, ProviderError>,
) -> Option<T> {
    let modified = |path: &Path| {
        std::fs::metadata(path)
            .and_then(|data| data.modified())
            .ok()
    };
    let mut files = [snapshot, saved];
    if modified(saved) > modified(snapshot) {
        files.reverse();
    }
    files.iter().find_map(|path| {
        let bytes = std::fs::read(path).ok()?;
        let fetched = modified(path).map_or(Timestamp(0), timestamp);
        read(&bytes, fetched)
            .inspect_err(|error| log::warn!("{}: {error}", path.display()))
            .ok()
    })
}

/// Writes a refreshed copy through a temporary file, so that a broken write leaves the old one.
pub(crate) fn save(path: &Path, bytes: &[u8]) -> Result<(), ProviderError> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let part = path.with_extension("part");
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, path)?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use arl_formats::FileName;
    use arl_model::{Format, Hashes};
    use arl_net::HttpError;
    use arl_testkit::StickTree;

    use super::*;
    use crate::ReferenceIndex;
    use crate::index::tests::{Context, fixtures};

    fn id(text: &str) -> KnownId {
        KnownId(text.into())
    }

    pub(crate) fn clues(file: &str) -> Clues {
        Clues {
            name: FileName::parse(file).name,
            format: Format::Whdload,
            slaves: Vec::new(),
            hashes: vec![Hashes::default()],
            embedded_ids: Vec::new(),
        }
    }

    /// The line of `answers.txt` with the trimmed answer of 2026-12-16 to the query.
    pub(crate) fn answer() -> String {
        let answer = fixtures().join("http/wikidata/sparql.json");
        format!("{} {}\n", Wikidata::address(), answer.display())
    }

    /// A folder with the recorded answer to the query.
    pub(crate) fn service() -> StickTree {
        let folder = StickTree::new();
        folder.add_file("answers.txt", answer().as_bytes());
        folder
    }

    /// Wikidata with the items of the recorded answer, saved in the folder.
    pub(crate) fn sample(folder: &StickTree) -> Wikidata {
        let wikidata = Wikidata::open(
            &folder.path("missing.json"),
            folder.path("cache/wikidata-amiga.json"),
        );
        wikidata.refresh(&Context::new(folder.root())).unwrap();
        wikidata
    }

    fn known(ids: &[&str]) -> KnownGame {
        KnownGame {
            id: id(ids[0]),
            ids: ids.iter().map(|text| id(text)).collect(),
            title: String::new(),
            year: None,
            publisher: None,
        }
    }

    #[test]
    fn the_answer_becomes_items_with_ids() {
        let folder = service();
        let wikidata = sample(&folder);
        let references = wikidata.references();
        assert_eq!(references.len(), 8);
        let turrican2 = references
            .iter()
            .find(|reference| reference.ids[0] == id("wd:Q2269628"))
            .unwrap();
        // The item has its title only as the label of all languages ("mul").
        assert_eq!(turrican2.title, "Turrican II: The Final Fight");
        assert_eq!(turrican2.year, Some(Year(1991)));
        for other in [
            "hol:1535",
            "hol:1536",
            "hol:6522",
            "lemon:1081",
            "lemon:4153",
            "whdload:Turrican2Demo",
            "openretro:e3aa812b-7b9a-5c21-8bdd-bb3881e6f697",
            "mobygames:6468",
        ] {
            assert!(turrican2.ids.contains(&id(other)), "{other}");
        }
        assert_eq!(turrican2.publisher.as_deref(), Some("Rainbow Arts"));

        let turrican = references
            .iter()
            .find(|reference| reference.title == "Turrican")
            .unwrap();
        assert!(turrican.developer.as_ref().unwrap().contains("Factor 5"));
        assert!(turrican.publisher.as_ref().unwrap().contains("Accolade"));

        // The index joins the item with others by its ids.
        let index = ReferenceIndex::new(references);
        assert_eq!(
            index.get(&id("hol:1536")).unwrap().id,
            index.get(&id("wd:Q2269628")).unwrap().id
        );
    }

    #[test]
    fn the_record_has_dates_companies_genres_and_ids() {
        let folder = service();
        let wikidata = sample(&folder);
        let ctx = Context::new(folder.root());
        let record = |ids: &[&str]| {
            wikidata
                .record(Some(&known(ids)), &clues("Game.lha"), &ctx)
                .unwrap()
        };

        // Found by another id than its Wikidata id.
        let vikings = record(&["hol:925"]).unwrap();
        assert_eq!(vikings.provider, ProviderId("wikidata".into()));
        assert_eq!(vikings.title.as_deref(), Some("The Lost Vikings"));
        // The date for the SNES (Q183259) is not the Amiga's; the one without platform is.
        assert_eq!(
            vikings.date,
            Some(PartialDate {
                year: Year(1993),
                month: Some(4),
                day: Some(29)
            })
        );
        assert_eq!(vikings.developer.as_deref(), Some("Blizzard Entertainment"));
        assert_eq!(
            vikings.publisher.as_deref(),
            Some("Interplay Entertainment")
        );
        assert!(
            vikings
                .genre_labels
                .contains(&"puzzle-platformer".to_string())
        );
        assert!(vikings.ids.contains(&id("wd:Q1052386")));
        assert!(vikings.ids.contains(&id("whdload:LostVikings")));

        let beholder = record(&["wd:Q1385731"]).unwrap();
        assert_eq!(beholder.date.unwrap().year, Year(1990));
        assert_eq!(beholder.date.unwrap().month, None);

        // Of a game joined with another item, the item with its title.
        let joined = KnownGame {
            title: "Eye of the Beholder".into(),
            ..known(&["wd:Q1052386", "wd:Q1385731"])
        };
        let record_of_joined = wikidata.record(Some(&joined), &clues("Game.lha"), &ctx);
        assert_eq!(
            record_of_joined.unwrap().unwrap().date.unwrap().year,
            Year(1990)
        );

        // A game Wikidata does not know, or none at all, has no record.
        assert_eq!(record(&["hol:999999"]), None);
        assert_eq!(wikidata.record(None, &clues("Game.lha"), &ctx), Ok(None));
    }

    #[test]
    fn articles_are_found_by_language() {
        let folder = service();
        let wikidata = sample(&folder);
        let turrican2 = known(&["hol:1535"]);
        let language = |code: &str| Language::parse(code).unwrap();
        assert_eq!(
            wikidata.article(&turrican2, language("de")).as_deref(),
            Some("https://de.wikipedia.org/wiki/Turrican_II:_The_Final_Fight")
        );
        assert_eq!(wikidata.article(&turrican2, language("es")), None);
        // Wikis without a two-letter language are left out.
        let chaos = known(&["wd:Q762130"]);
        assert!(wikidata.article(&chaos, language("en")).is_some());
        assert!(
            wikidata
                .items()
                .find(&chaos)
                .unwrap()
                .articles
                .iter()
                .all(|article| { !article.contains("//lld.") && !article.contains("//arz.") })
        );
    }

    #[test]
    fn rows_are_read_with_care() {
        let date = |value: &str| {
            Draft::date(value).map(|(amiga, date)| (amiga, date.year.0, date.month, date.day))
        };
        assert_eq!(
            date("1991-01-01T00:00:00Z 9 "),
            Some((false, 1991, None, None))
        );
        assert_eq!(
            date("1994-11-01T00:00:00Z 10 Q100047"),
            Some((true, 1994, Some(11), None))
        );
        assert_eq!(date("1994-03-18T00:00:00Z 11 Q183259"), None);
        assert_eq!(date("1990-01-01T00:00:00Z 8 "), None);
        assert_eq!(date("garbage"), None);

        let mut draft = Draft::new("Q1");
        draft.add("hol", "12a", None);
        draft.add("hol", "12", None);
        draft.add("whdload", "Two Words", None);
        draft.add("title", "Titel", Some("de"));
        draft.add("article", "https://en.wikipedia.org/wiki/A_Game", None);
        draft.add("article", "http://example.com/wiki/A_Game", None);
        draft.add("genre Q5", "jeu de plateforme", Some("fr"));
        draft.add("genre Q5", "platform game", Some("mul"));
        draft.add("genre Q5", "platformer", Some("en"));
        draft.add("cheats Q6", "unknown field", Some("en"));
        // No English or "mul" title: no item.
        let titled = Draft::new("Q2");
        assert_eq!(titled.item(), None);
        draft.add("title", "A Game", Some("mul"));
        let item = draft.item().unwrap();
        assert_eq!(item.title, "A Game");
        assert_eq!(item.ids, [id("wd:Q1"), id("hol:12")]);
        assert_eq!(item.genres, ["platformer"]);
        assert_eq!(item.articles, ["https://en.wikipedia.org/wiki/A_Game"]);

        assert!(matches!(
            Items::parse(b"<html>busy</html>"),
            Err(ProviderError::Format(_))
        ));
        assert!(matches!(
            Items::parse(br#"{"head":{"vars":[]},"results":{"bindings":[]}}"#),
            Err(ProviderError::Format(_))
        ));
    }

    #[test]
    fn refresh_keeps_the_items_and_the_next_start_reads_them() {
        let folder = service();
        let wikidata = sample(&folder);
        let saved = folder.path("cache/wikidata-amiga.json");
        assert!(saved.exists());
        let reopened = Wikidata::open(&folder.path("missing.json"), saved.clone());
        assert_eq!(reopened.references(), wikidata.references());

        // A failure keeps what there is.
        folder.add_file(
            "answers.txt",
            format!("{} !503\n", Wikidata::address()).as_bytes(),
        );
        assert_eq!(
            wikidata.refresh(&Context::new(folder.root())),
            Err(ProviderError::Http(HttpError::Busy {
                status: 503,
                retry_after: None
            }))
        );
        assert_eq!(wikidata.references().len(), 8);

        // A damaged file gives no items.
        folder.add_file("damaged.json", b"[{\"ids\": 5}]");
        assert!(
            Wikidata::open(&folder.path("damaged.json"), folder.path("missing.json"))
                .references()
                .is_empty()
        );
        assert!(
            Wikidata::address().starts_with("https://query.wikidata.org/sparql?query=SELECT%20")
        );
        assert!(
            Wikidata::QUERY.contains("?item wdt:P31/wdt:P279* wd:Q7397"),
            "software only, no locomotives with a Hall of Light id"
        );
    }

    #[test]
    fn encoding_keeps_only_unreserved_characters() {
        assert_eq!(
            encode("Bill _ Ted's (Europe).png"),
            "Bill%20_%20Ted%27s%20%28Europe%29.png"
        );
        assert_eq!(encode("Über/ä"), "%C3%9Cber%2F%C3%A4");
    }
}
