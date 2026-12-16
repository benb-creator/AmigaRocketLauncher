//! archive.org: the public-domain Amiga games of the Internet Archive, strictly filtered.

use std::fmt::Write;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use arl_model::{
    CatalogEntry, Format, ImageKind, ImageRef, Kind, Language, Link, MachineProfile,
    MetadataRecord, OnlineKey, PartialDate, ProviderId, RemoteFile, Timestamp, Year,
};
use arl_net::{Request, WorkContext};
use serde::Deserialize;
use serde_json::Value;

use crate::{Catalog, ListState, OnlineSource, SourceError};

/// The source's key, also the provider of its records.
const KEY: &str = "archive.org";
/// The only collection listed: TOSEC's public-domain Amiga games. Other Amiga collections are commercial.
const COLLECTION: &str = "softwarelibrary_amiga_pd";

/// archive.org's collection of public-domain Amiga games (Adapter).
///
/// The list comes from the scrape API and keeps only items whose TOSEC name marks them as free to copy.
/// Its entries have no files: each item is one ADF, but its name is only in the item's metadata, which
/// `details` and `files` read when an entry is opened.
#[derive(Default)]
pub struct ArchiveOrg {
    /// Items last read from the metadata API, newest last. Opening an entry asks for its details and then
    /// its files, and the API sends neither `ETag` nor `Last-Modified`, so `Cached` cannot keep them.
    items: Mutex<Vec<(String, Arc<Item>)>>,
}

impl ArchiveOrg {
    pub fn new() -> ArchiveOrg {
        ArchiveOrg::default()
    }

    /// An item's metadata; `Gone` when the item is missing, dark, or no longer in the collection.
    fn item(&self, entry: &CatalogEntry, ctx: &dyn WorkContext) -> Result<Arc<Item>, SourceError> {
        const KEPT: usize = 8;
        let identifier = entry.entry.as_str();
        if !ArchiveOrg::is_identifier(identifier) {
            return Err(SourceError::Gone);
        }
        let items = || self.items.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, item)) = items().iter().find(|(known, _)| known == identifier) {
            return Ok(item.clone());
        }
        let address = format!("https://archive.org/metadata/{identifier}");
        let body = ctx.http().get(&Request::new(address))?.body;
        let item: Item = serde_json::from_slice(&body).map_err(|error| {
            SourceError::Format(format!("archive.org item {identifier}: {error}"))
        })?;
        // A missing item answers `{}`, a dark one has no metadata either.
        if !item.metadata.collection.contains(COLLECTION) {
            return Err(SourceError::Gone);
        }
        let item = Arc::new(item);
        let mut items = items();
        if items.len() == KEPT {
            items.remove(0);
        }
        items.push((identifier.to_string(), item.clone()));
        Ok(item)
    }

    /// True for an identifier as archive.org makes them, which needs no escaping in an address.
    fn is_identifier(text: &str) -> bool {
        !text.is_empty()
            && text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
    }

    /// The address of a file of an item.
    fn address(identifier: &str, name: &str) -> String {
        format!("https://archive.org/download/{identifier}/{}", encode(name))
    }
}

impl OnlineSource for ArchiveOrg {
    fn key(&self) -> OnlineKey {
        OnlineKey(KEY.into())
    }

    fn name(&self) -> &str {
        "archive.org"
    }

    fn licence(&self) -> &str {
        "Public domain, freeware and shareware games of the Internet Archive's Amiga software library; \
         only games whose names mark them as free to copy are listed"
    }

    fn refresh_after(&self) -> Duration {
        Duration::from_secs(7 * 24 * 3600)
    }

    /// The whole list each time: the scrape API cannot tell what changed or went away.
    fn list(
        &self,
        _previous: Option<&ListState>,
        ctx: &dyn WorkContext,
    ) -> Result<Catalog, SourceError> {
        // 1,000 items (300 kB) per page keep each answer quick; the collection has about 2,200.
        const LIST: &str = "https://archive.org/services/search/v1/scrape\
            ?q=collection%3Asoftwarelibrary_amiga_pd%20AND%20mediatype%3Asoftware\
            &fields=identifier,description,collection,oai_updatedate&count=1000";
        const PAGES: usize = 100;
        let fetched = now();
        let mut entries = Vec::new();
        let mut listed = 0;
        let mut address = LIST.to_string();
        for _ in 0..PAGES {
            ctx.checkpoint()?;
            let body = ctx.http().get(&Request::new(address))?.body;
            let page: Page = serde_json::from_slice(&body)
                .map_err(|error| SourceError::Format(format!("archive.org list: {error}")))?;
            listed += page.items.len();
            entries.extend(page.items.iter().filter_map(|item| item.entry(fetched)));
            let Some(cursor) = page.cursor else {
                // A failing search index can answer with no items; that must not empty the catalog.
                if listed == 0 {
                    return Err(SourceError::Format("archive.org list: no items".into()));
                }
                let state = ListState {
                    fetched,
                    marker: None,
                };
                return Ok(Catalog {
                    entries,
                    complete: true,
                    state,
                });
            };
            address = format!("{LIST}&cursor={}", encode(&cursor));
        }
        Err(SourceError::Format(format!(
            "archive.org list: more than {PAGES} pages"
        )))
    }

    /// The record of the list with the title screen as cover and the screenshots.
    fn details(
        &self,
        entry: &CatalogEntry,
        ctx: &dyn WorkContext,
    ) -> Result<Option<MetadataRecord>, SourceError> {
        let item = self.item(entry, ctx)?;
        let identifier = entry.entry.as_str();
        let mut record = Name::parse(item.metadata.description.first()).record(identifier, now());
        // The title screen (`.jpg` or `.png`) is often one of the numbered screenshots again.
        let cover = item
            .files
            .iter()
            .find(|file| file.name.first().starts_with("00_coverscreenshot."));
        let cover_md5 = cover.map_or("", |cover| cover.md5.first());
        if let Some(cover) = cover {
            record.cover = Some(ImageRef::Remote(ArchiveOrg::address(
                identifier,
                cover.name.first(),
            )));
        }
        record.images = item
            .files
            .iter()
            .filter(|file| {
                let name = file.name.first();
                name.starts_with("screenshot_")
                    && !name.contains("_thumb.")
                    && (cover_md5.is_empty() || file.md5.first() != cover_md5)
            })
            .map(|file| {
                let address = ArchiveOrg::address(identifier, file.name.first());
                (ImageKind::InGame, ImageRef::Remote(address))
            })
            .collect();
        Ok(Some(record))
    }

    /// The item's ADF with size and MD5 from its metadata.
    fn files(
        &self,
        entry: &CatalogEntry,
        ctx: &dyn WorkContext,
    ) -> Result<Vec<RemoteFile>, SourceError> {
        let item = self.item(entry, ctx)?;
        let files: Vec<RemoteFile> = item
            .files
            .iter()
            .filter(|file| file.format.first() == "Amiga Disk File")
            .filter_map(|file| {
                let name = file.name.first();
                // The name becomes a file name on the stick.
                if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\']) {
                    return None;
                }
                let hex = file.md5.first().as_bytes();
                let md5 = (hex.len() == 32)
                    .then(|| {
                        let digit = |byte: u8| char::from(byte).to_digit(16);
                        let mut md5 = [0; 16];
                        for (byte, pair) in md5.iter_mut().zip(hex.chunks(2)) {
                            *byte = (digit(pair[0])? * 16 + digit(pair[1])?) as u8;
                        }
                        Some(md5)
                    })
                    .flatten();
                Some(RemoteFile {
                    address: ArchiveOrg::address(&entry.entry, name),
                    name: name.to_string(),
                    size: file.size.first().parse().ok(),
                    md5,
                    format: Some(Format::Floppy),
                })
            })
            .collect();
        if files.is_empty() {
            return Err(SourceError::Gone);
        }
        Ok(files)
    }
}

/// One page of the scrape API.
#[derive(Deserialize)]
struct Page {
    items: Vec<Listed>,
    /// Where the next page starts; absent on the last page.
    cursor: Option<String>,
}

/// An item on a page, with the fields the list asks for.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Listed {
    identifier: Texts,
    description: Texts,
    collection: Texts,
    /// The times the item changed, ISO 8601 in UTC.
    oai_updatedate: Texts,
}

impl Listed {
    /// The entry of an item in the collection whose name marks it as free to copy.
    fn entry(&self, fetched: Timestamp) -> Option<CatalogEntry> {
        let identifier = self.identifier.first();
        if !self.collection.contains(COLLECTION) || !ArchiveOrg::is_identifier(identifier) {
            return None;
        }
        let name = Name::parse(self.description.first());
        let licence = name.licence()?;
        // These times sort as text.
        let updated = self
            .oai_updatedate
            .0
            .iter()
            .max()
            .and_then(|time| timestamp(time));
        Some(CatalogEntry {
            source: OnlineKey(KEY.into()),
            entry: identifier.to_string(),
            kind: Kind::Game,
            record: name.record(identifier, fetched),
            files: Vec::new(),
            machine: name.machine(),
            licence: licence.to_string(),
            updated,
        })
    }
}

/// What the metadata API says about one item; `{}` for a missing one.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Item {
    metadata: Fields,
    files: Vec<ItemFile>,
}

/// The metadata of an item that the client reads.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Fields {
    description: Texts,
    collection: Texts,
}

/// A file of an item.
#[derive(Default, Deserialize)]
#[serde(default)]
struct ItemFile {
    name: Texts,
    /// "Amiga Disk File", "JPEG", "JPEG Thumb", "Item Tile" …
    format: Texts,
    /// Bytes, as text.
    size: Texts,
    md5: Texts,
}

/// The values of a field: archive.org sends one value as a string, several as an array, some as numbers.
#[derive(Default, Deserialize)]
#[serde(from = "Value")]
struct Texts(Vec<String>);

impl Texts {
    /// The first value; empty when there is none.
    fn first(&self) -> &str {
        self.0.first().map_or("", String::as_str)
    }

    fn contains(&self, value: &str) -> bool {
        self.0.iter().any(|text| text == value)
    }
}

impl From<Value> for Texts {
    fn from(value: Value) -> Texts {
        let text = |value: Value| match value {
            Value::String(text) => Some(text),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        };
        Texts(match value {
            Value::Array(values) => values.into_iter().filter_map(text).collect(),
            value => text(value).into_iter().collect(),
        })
    }
}

/// An item's TOSEC name as archive.org writes it in `description`, with each `-` turned into a space:
/// "Deluxe Galaga v1.9 (1994 04 25)(Vigdal, Edgar)(SW)[h Sadeness]".
struct Name<'a> {
    /// Without version, trailing article in front: "Last Tetris, The v1.0" is "The Last Tetris".
    title: String,
    date: Option<PartialDate>,
    publisher: Option<&'a str>,
    /// The `(…)` fields after the publisher: system, language, copyright status, disk number.
    fields: Vec<&'a str>,
    /// The parts of the `[…]` flags: "h Sadeness", "KS2.0", "charityware".
    flags: Vec<&'a str>,
}

impl<'a> Name<'a> {
    /// Reads a name; one without a date field is not a TOSEC name and keeps only its title.
    fn parse(text: &'a str) -> Name<'a> {
        const ARTICLES: [&str; 11] = [
            "The", "A", "An", "Der", "Die", "Das", "Le", "La", "Les", "Il", "El",
        ];
        let text = text.trim();
        let (title, mut rest) = text.split_at(text.find(" (").unwrap_or(text.len()));
        let title = match title.rsplit_once(' ') {
            Some((main, version))
                if version.starts_with('v')
                    && version[1..].starts_with(|c: char| c.is_ascii_digit()) =>
            {
                main
            }
            _ => title,
        };
        let title = match title.rsplit_once(", ") {
            Some((main, article)) if ARTICLES.contains(&article) => format!("{article} {main}"),
            _ => title.to_string(),
        };
        let (mut fields, mut flags) = (Vec::new(), Vec::new());
        while let Some(open) = rest.find(['(', '[']) {
            let close = if rest[open..].starts_with('(') {
                ')'
            } else {
                ']'
            };
            let Some(length) = rest[open + 1..].find(close) else {
                break;
            };
            let inner = &rest[open + 1..open + 1 + length];
            if close == ')' {
                fields.push(inner.trim());
            } else {
                flags.extend(inner.split(", ").map(str::trim));
            }
            rest = &rest[open + 2 + length..];
        }
        // The date comes first, after an optional "(demo playable)"; unknown digits are `x` ("199x").
        let at = fields.iter().position(|field| {
            (field.starts_with("19") || field.starts_with("20"))
                && field.len() >= 4
                && field
                    .bytes()
                    .take(4)
                    .all(|byte| byte.is_ascii_digit() || byte == b'x')
        });
        let Some(at) = at else {
            return Name {
                title,
                date: None,
                publisher: None,
                fields: Vec::new(),
                flags: Vec::new(),
            };
        };
        let mut parts = fields[at].split(' ');
        let year = parts.next().and_then(|year| year.parse::<u16>().ok());
        let month = parts
            .next()
            .and_then(|month| month.parse::<u8>().ok())
            .filter(|month| (1..=12).contains(month));
        let day = parts
            .next()
            .and_then(|day| day.parse::<u8>().ok())
            .filter(|day| (1..=31).contains(day));
        let date = year.map(|year| PartialDate {
            year: Year(year),
            month,
            day: month.and(day),
        });
        // An unknown publisher is "-", which archive.org turned into a space.
        let publisher = fields
            .get(at + 1)
            .copied()
            .filter(|publisher| !publisher.is_empty());
        let fields = fields.split_off((at + 2).min(fields.len()));
        Name {
            title,
            date,
            publisher,
            fields,
            flags,
        }
    }

    /// The licence note, when the name marks the item as free to copy. Strict: an unmarked item is not.
    fn licence(&self) -> Option<&'static str> {
        // Licenceware was sold through PD libraries; "SW-R" is the registered (paid) shareware.
        let paid = self.fields.iter().any(|field| {
            matches!(
                *field,
                "LW" | "SW R" | "SW-R" | "GW R" | "GW-R" | "CW R" | "CW-R"
            )
        });
        // Cracked copies, and copies with a boot-block virus, which spreads to disks inserted later.
        let altered = self
            .flags
            .iter()
            .any(|flag| matches!(flag.split(' ').next(), Some("cr" | "v")));
        if paid || altered {
            return None;
        }
        self.fields
            .iter()
            .chain(&self.flags)
            .find_map(|part| match *part {
                "PD" => Some("Public domain"),
                "FW" => Some("Freeware"),
                "SW" => Some("Shareware"),
                "GW" | "giftware" => Some("Giftware"),
                "CW" | "cardware" => Some("Cardware"),
                "charityware" => Some("Charityware"),
                "mailware" => Some("Mailware"),
                "GPL" => Some("GPL"),
                _ => None,
            })
    }

    /// The machine a chipset field or a Kickstart or CPU flag asks for; none means the A500.
    fn machine(&self) -> Option<MachineProfile> {
        let parts = || self.fields.iter().chain(&self.flags);
        if parts().any(|part| matches!(*part, "AGA" | "KS3.0" | "KS3.1" | "68020" | "68030")) {
            Some(MachineProfile::A1200)
        } else if parts().any(|part| {
            matches!(
                *part,
                "ECS" | "ECS AGA" | "KS2" | "KS2.0" | "KS2.04" | "KS2.05"
            )
        }) {
            Some(MachineProfile::A500Plus)
        } else {
            None
        }
    }

    /// The record of an item with this name, as far as the list knows it.
    fn record(&self, identifier: &str, fetched: Timestamp) -> MetadataRecord {
        // A language field holds lower-case codes ("de", "en de"); country fields are upper case.
        let languages = self
            .fields
            .iter()
            .find(|field| {
                field.split(' ').all(|code| {
                    code.len() == 2 && code.bytes().all(|byte| byte.is_ascii_lowercase())
                })
            })
            .map_or(Vec::new(), |field| {
                field.split(' ').filter_map(Language::parse).collect()
            });
        // Games made with the Shoot-'Em-Up Construction Kit are marked; they are shoot 'em ups.
        let genre_labels = (self.flags.iter())
            .filter(|flag| flag.eq_ignore_ascii_case("SEUCK"))
            .map(|flag| flag.to_string())
            .take(1)
            .collect();
        MetadataRecord {
            title: Some(self.title.clone()).filter(|title| !title.is_empty()),
            date: self.date,
            publisher: self.publisher.map(str::to_string),
            languages,
            kind: Some(Kind::Game),
            genre_labels,
            // The item's tile, a small title screen; every item has one.
            cover: Some(ImageRef::Remote(format!(
                "https://archive.org/services/img/{identifier}"
            ))),
            links: vec![Link {
                name: "archive.org".into(),
                address: format!("https://archive.org/details/{identifier}"),
            }],
            ..MetadataRecord::new(ProviderId(KEY.into()), fetched)
        }
    }
}

/// Percent-encodes all but the unreserved characters, for a path segment or a query value.
fn encode(text: &str) -> String {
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

/// Reads a time in UTC as archive.org writes it: "2024-07-21T05:34:08Z".
fn timestamp(text: &str) -> Option<Timestamp> {
    let number = |at: usize, length: usize| text.get(at..at + length)?.parse::<i64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 2)?, number(8, 2)?);
    let (hour, minute, second) = (number(11, 2)?, number(14, 2)?, number(17, 2)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Days since 1970 of a civil date (H. Hinnant's algorithm, years starting in March).
    let shifted = if month <= 2 { year - 1 } else { year };
    let era = shifted.div_euclid(400);
    let year_of_era = shifted - era * 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    Some(Timestamp(
        days * 86_400 + hour * 3600 + minute * 60 + second,
    ))
}

fn now() -> Timestamp {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    Timestamp(since.map_or(0, |since| since.as_secs() as i64))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    use arl_net::{Cancelled, Http, HttpError, Proceed, ReplayHttp, Response};

    use super::*;

    /// Recorded answers of a folder in `tests/fixtures/http/archive_org`; notes the addresses asked for.
    struct Recorded {
        replay: ReplayHttp,
        asked: Mutex<Vec<String>>,
        cancelled: bool,
        folder: PathBuf,
    }

    impl Recorded {
        fn new(folder: &str) -> Recorded {
            let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/http/archive_org")
                .join(folder);
            Recorded {
                replay: ReplayHttp::new(folder.clone()),
                asked: Mutex::new(Vec::new()),
                cancelled: false,
                folder,
            }
        }

        fn asked(&self) -> Vec<String> {
            self.asked.lock().unwrap().clone()
        }
    }

    impl Http for Recorded {
        fn get(&self, request: &Request) -> Result<Response, HttpError> {
            self.asked.lock().unwrap().push(request.address.clone());
            self.replay.get(request)
        }

        fn download(
            &self,
            request: &Request,
            into: &Path,
            progress: &dyn Fn(u64, Option<u64>) -> Proceed,
        ) -> Result<u64, HttpError> {
            self.replay.download(request, into, progress)
        }
    }

    impl WorkContext for Recorded {
        fn http(&self) -> &dyn Http {
            self
        }

        fn checkpoint(&self) -> Result<(), Cancelled> {
            if self.cancelled {
                Err(Cancelled)
            } else {
                Ok(())
            }
        }

        fn cache_folder(&self) -> &Path {
            &self.folder
        }
    }

    fn entry<'a>(catalog: &'a Catalog, identifier: &str) -> &'a CatalogEntry {
        catalog
            .entries
            .iter()
            .find(|entry| entry.entry == identifier)
            .unwrap_or_else(|| panic!("{identifier} is not listed"))
    }

    const GALAGA: &str = "Deluxe_Galaga_v1.9_1994-04-25_Vigdal_Edgar_SW";
    const ZYRAD: &str = "Zyrad_II_1994_Scougall_Steven_PD";

    #[test]
    fn list_reads_every_page_and_keeps_only_items_marked_free() {
        let ctx = Recorded::new("");
        let catalog = ArchiveOrg::new().list(None, &ctx).unwrap();
        // Three pages and no request per item.
        assert_eq!(ctx.asked().len(), 3);
        // The cursor of the first page ends in "==", which the address escapes.
        assert!(ctx.asked()[1].ends_with("XQ%3D%3D"));
        assert!(catalog.complete);
        assert_eq!(catalog.state.marker, None);
        // The pages hold 27 items; 14 are marked free.
        let mut licences = BTreeMap::new();
        for entry in &catalog.entries {
            *licences.entry(entry.licence.as_str()).or_insert(0) += 1;
        }
        let expected = [
            ("Cardware", 1),
            ("Charityware", 1),
            ("Freeware", 3),
            ("Giftware", 1),
            ("Mailware", 1),
            ("Public domain", 5),
            ("Shareware", 2),
        ];
        assert_eq!(licences, BTreeMap::from(expected));
        let left_out = [
            // Registered shareware and licenceware.
            "Air_Taxi_1994_May_David_SW-R_h_Pazza_AMOS",
            "Jackman_1996_NC_Gamez_SW-R_h_BTTR_AMOS",
            "Splat_2_1997_Hay_Fraser_SW-R",
            "Schoolboy_Sixes_v3.1_1998_McCloud_F1_Licenceware_LW_AMOS",
            // Cracked, also when marked as shareware.
            "Bazza_n_Runt_1994_Clarke_Paul_cr_PDY_h_Bad_Karma",
            "Gordian_Tomb_1990_Xample_cr_PMT",
            "Scorched_Tanks_v1.75_1994-02-21_Welch_Michael_SW_cr_Aliengroup_h_HCC_KS2.0_AMOS",
            // With a virus; the copy without one is listed.
            "Ack-Ack_1993_Spire_Soft_PD_h_ASO_v_Liberator_v5.01_AMOS",
            "Kampf_um_Eriador_1988_Fantastic_Simulations_de_FW_v_Butonic_v3.00",
            // Not marked: "PD" in a publisher's or library's name does not count, nor does a name
            // that is not in TOSEC form.
            "109_1991_-_PD_h_ASO_SEUCK",
            "Bouncer_demo-playable_1995_Kirk_D._5D_Licenceware_Saddletramp_PD",
            "Marbles_1991_Zandelin_Ola_PD-Soft",
            "Scud_Buster_v0.8_demo-playable_1992_Dortch_H.",
        ];
        for identifier in left_out {
            assert!(
                catalog
                    .entries
                    .iter()
                    .all(|entry| entry.entry != identifier),
                "{identifier}"
            );
        }
        assert!(
            catalog
                .entries
                .iter()
                .all(|entry| entry.source == OnlineKey("archive.org".into()))
        );
    }

    #[test]
    fn list_maps_the_fields_of_the_name() {
        let catalog = ArchiveOrg::new().list(None, &Recorded::new("")).unwrap();
        let galaga = entry(&catalog, GALAGA);
        let record = &galaga.record;
        assert_eq!(record.title.as_deref(), Some("Deluxe Galaga"));
        assert_eq!(
            record.date,
            Some(PartialDate {
                year: Year(1994),
                month: Some(4),
                day: Some(25)
            })
        );
        assert_eq!(record.publisher.as_deref(), Some("Vigdal, Edgar"));
        assert_eq!(record.kind, Some(Kind::Game));
        assert_eq!(record.provider, ProviderId("archive.org".into()));
        assert!(record.languages.is_empty());
        assert_eq!(
            record.cover,
            Some(ImageRef::Remote(format!(
                "https://archive.org/services/img/{GALAGA}"
            )))
        );
        assert!(
            record
                .links
                .iter()
                .any(|link| link.address == format!("https://archive.org/details/{GALAGA}"))
        );
        assert_eq!(galaga.kind, Kind::Game);
        assert_eq!(galaga.licence, "Shareware");
        assert_eq!(galaga.machine, None);
        assert!(galaga.files.is_empty());
        // The newest of its change times, 2024-07-21T05:35:01Z.
        assert_eq!(galaga.updated, Some(Timestamp(1_721_540_101)));

        let tetris = entry(
            &catalog,
            "Last_Tetris_The_v1.0_1993_Lidberg_Fredrik_CW_h_Assassins_ALE",
        );
        assert_eq!(tetris.record.title.as_deref(), Some("The Last Tetris"));
        assert_eq!(
            tetris.record.date.map(|date| (date.year, date.month)),
            Some((Year(1993), None))
        );

        let kniffel = entry(&catalog, "Amiga_Kniffel_19xx_-_de_PD");
        assert_eq!(kniffel.record.title.as_deref(), Some("Amiga Kniffel"));
        assert_eq!(kniffel.record.date, None);
        assert_eq!(kniffel.record.publisher, None);
        assert_eq!(kniffel.record.languages, vec![Language(*b"de")]);

        let aquakon = entry(
            &catalog,
            "Aquakon_demo-playable_1995_Digital_Ninja_F1_Licenceware_AGA_PD_AMOS",
        );
        assert_eq!(aquakon.record.title.as_deref(), Some("Aquakon"));
        assert_eq!(aquakon.machine, Some(MachineProfile::A1200));
        assert_eq!(aquakon.licence, "Public domain");

        let pacman = entry(&catalog, "Pacman_96_1996_Alcatraz_GW_h_BTTR_68020_KS3.0");
        assert_eq!(pacman.machine, Some(MachineProfile::A1200));
        let five_years = entry(
            &catalog,
            "1497_Five_Years_After_v0.09_1996-08-15_Hagqvist_Jan_SW_KS2.0",
        );
        assert_eq!(
            five_years.record.title.as_deref(),
            Some("1497 Five Years After")
        );
        assert_eq!(five_years.machine, Some(MachineProfile::A500Plus));
        assert!(galaga.record.genre_labels.is_empty());
        let seuck = Name::parse("5. Kolonne (19xx)(Hardliners)(PD)[h Nordlicht][SEUCK]");
        assert_eq!(
            seuck.record("x", Timestamp(0)).genre_labels,
            ["SEUCK"],
            "made with the Shoot-'Em-Up Construction Kit"
        );
        let gravediving = entry(
            &catalog,
            "GraveDiving_1988_Activas_Washing_Corporation_The_PD",
        );
        assert_eq!(
            gravediving.record.publisher.as_deref(),
            Some("Activas Washing Corporation, The")
        );
    }

    #[test]
    fn details_and_files_ask_for_the_item_once() {
        let ctx = Recorded::new("");
        let archive_org = ArchiveOrg::new();
        let catalog = archive_org.list(None, &ctx).unwrap();
        let galaga = entry(&catalog, GALAGA);
        let record = archive_org.details(galaga, &ctx).unwrap().unwrap();
        let download =
            |name: &str| ImageRef::Remote(format!("https://archive.org/download/{GALAGA}/{name}"));
        assert_eq!(record.title.as_deref(), Some("Deluxe Galaga"));
        assert_eq!(record.cover, Some(download("00_coverscreenshot.jpg")));
        // screenshot_03.jpg is the title screen again; thumbnails are left out.
        let screenshots = [
            "screenshot_00.jpg",
            "screenshot_01.jpg",
            "screenshot_02.jpg",
        ];
        let expected: Vec<_> = screenshots
            .iter()
            .map(|name| (ImageKind::InGame, download(name)))
            .collect();
        assert_eq!(record.images, expected);

        let files = archive_org.files(galaga, &ctx).unwrap();
        let adf = format!("{GALAGA}.adf");
        assert_eq!(
            files,
            vec![RemoteFile {
                address: format!("https://archive.org/download/{GALAGA}/{adf}"),
                name: adf,
                size: Some(901_120),
                md5: Some([
                    0x1d, 0xb2, 0xa1, 0xdb, 0x63, 0x2f, 0x53, 0xaa, 0x10, 0xd0, 0x31, 0xa4, 0x39,
                    0x2a, 0x43, 0x72
                ]),
                format: Some(Format::Floppy),
            }]
        );
        let metadata = format!("https://archive.org/metadata/{GALAGA}");
        assert_eq!(
            ctx.asked()
                .iter()
                .filter(|address| **address == metadata)
                .count(),
            1
        );
    }

    #[test]
    fn vanished_entries_leave_the_list_and_their_items_are_gone() {
        let archive_org = ArchiveOrg::new();
        let before = archive_org.list(None, &Recorded::new("")).unwrap();
        let zyrad = entry(&before, ZYRAD).clone();
        let later = Recorded::new("later");
        let after = archive_org.list(Some(&before.state), &later).unwrap();
        assert!(after.complete);
        assert_eq!(after.entries.len(), before.entries.len() - 1);
        assert!(after.entries.iter().all(|entry| entry.entry != ZYRAD));
        assert_eq!(archive_org.details(&zyrad, &later), Err(SourceError::Gone));
        assert_eq!(archive_org.files(&zyrad, &later), Err(SourceError::Gone));
    }

    #[test]
    fn failures_give_no_partial_list() {
        let archive_org = ArchiveOrg::new();
        let failing = Recorded::new("failing");
        // The second page times out.
        assert_eq!(
            archive_org.list(None, &failing),
            Err(SourceError::Http(HttpError::Timeout))
        );
        let catalog = archive_org.list(None, &Recorded::new("")).unwrap();
        let galaga = entry(&catalog, GALAGA);
        // An error page instead of the item's metadata.
        assert!(matches!(
            archive_org.details(galaga, &failing),
            Err(SourceError::Format(_))
        ));
        // An answer without items would make every entry vanish.
        assert!(matches!(
            archive_org.list(None, &Recorded::new("empty")),
            Err(SourceError::Format(_))
        ));
        let cancelled = Recorded {
            cancelled: true,
            ..Recorded::new("")
        };
        assert_eq!(
            archive_org.list(None, &cancelled),
            Err(SourceError::Cancelled)
        );
        assert!(cancelled.asked().is_empty());
    }

    #[test]
    fn only_plain_items_of_the_collection_are_listed() {
        let page: Page = serde_json::from_str(
            r#"{"items":[
                {"identifier":"Commercial_1990_Publisher_PD","description":"Commercial (1990)(Publisher)(PD)",
                 "collection":["softwarelibrary_amiga_games","softwarelibrary_amiga"]},
                {"identifier":"Odd name","description":"Odd Name (1990)(Someone)(PD)",
                 "collection":"softwarelibrary_amiga_pd"},
                {"identifier":"Registered_1995_Someone_SW-R","description":"Registered (1995)(Someone)(SW-R)",
                 "collection":"softwarelibrary_amiga_pd"},
                {"identifier":"Public_1993_PD","description":"Public (1993)(PD)",
                 "collection":"softwarelibrary_amiga_pd"},
                {"identifier":"Lenient_1991_Someone_FW","description":["Lenient (1991)(Someone)(FW)[KS2.04]"],
                 "collection":"softwarelibrary_amiga_pd","oai_updatedate":12345}
            ],"count":5,"total":5}"#,
        )
        .unwrap();
        let entries: Vec<CatalogEntry> = page
            .items
            .iter()
            .filter_map(|item| item.entry(Timestamp(0)))
            .collect();
        // Another collection, an identifier that needs escaping, registered shareware, "PD" as publisher.
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].entry, "Lenient_1991_Someone_FW");
        assert_eq!(entries[0].machine, Some(MachineProfile::A500Plus));
        assert_eq!(entries[0].updated, None);
        assert_eq!(page.cursor, None);
    }

    #[test]
    fn times_and_cursors() {
        assert_eq!(
            timestamp("2024-07-21T05:34:08Z"),
            Some(Timestamp(1_721_540_048))
        );
        assert_eq!(
            timestamp("2000-02-29T23:59:59Z"),
            Some(Timestamp(951_868_799))
        );
        assert_eq!(timestamp("1970-01-01T00:00:00Z"), Some(Timestamp(0)));
        assert_eq!(timestamp("2024-13-01T00:00:00Z"), None);
        assert_eq!(timestamp("2024-07"), None);
        assert_eq!(encode("W3siaWQiOiJhIn1d+/="), "W3siaWQiOiJhIn1d%2B%2F%3D");
        assert_eq!(encode("Zyrad II.adf"), "Zyrad%20II.adf");
    }
}
