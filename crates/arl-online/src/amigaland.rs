//! Amigaland (amigaland.de): commercial games and some applications whose rights holders allow the
//! download, listed through WordPress's REST API. Each post describes one title in WPBakery
//! shortcodes; each archive of its download tab becomes one catalog entry (AGA, ECS, CD32 and
//! language versions are separate archives).

use std::collections::{HashMap, HashSet};
use std::iter;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use arl_model::{
    CatalogEntry, Document, DocumentBody, DocumentKind, Format, ImageKind, ImageRef, Kind,
    Language, Link, MachineProfile, MetadataRecord, OnlineKey, PartialDate, ProviderId, RemoteFile,
    Text, Timestamp, Video, Year,
};
use arl_net::{HttpError, Request, Response, WorkContext};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::{Catalog, ListState, OnlineSource, SourceError};

const KEY: &str = "amigaland";
const API: &str = "https://amigaland.de/wp-json/wp/v2";
/// The fields of a post that the client reads.
const POST_FIELDS: &str = "id,link,modified_gmt,title,featured_media,categories,content";
/// The category of applications; the games are in the letter categories below category 25.
const APPLICATIONS: u64 = 54;
const LICENCE: &str = "Offered with the rights holders' permission for personal, non-commercial use; \
                       not to be passed on.";

/// The client of amigaland.de (Adapter).
#[derive(Default)]
pub struct Amigaland;

impl Amigaland {
    pub fn new() -> Amigaland {
        Amigaland
    }

    /// An answer of the site; a cancelled job stops before asking.
    fn get(&self, request: Request, ctx: &dyn WorkContext) -> Result<Response, SourceError> {
        ctx.checkpoint().map_err(|_| HttpError::Stopped)?;
        Ok(ctx.http().get(&request)?)
    }

    /// A post, read again from the site.
    fn post(&self, id: u64, ctx: &dyn WorkContext) -> Result<Post, SourceError> {
        let address = format!("{API}/posts/{id}?_fields={POST_FIELDS}");
        let response = self
            .get(Request::new(address), ctx)
            .map_err(Amigaland::gone)?;
        let post = serde_json::from_slice(&response.body)
            .map_err(|error| SourceError::Format(error.to_string()))?;
        Post::parse(post).ok_or_else(|| SourceError::Format(format!("post {id} has no title")))
    }

    /// The post of an entry and the index of the entry's download in it; `Gone` when the post or the
    /// archive is no longer there.
    fn current(
        &self,
        entry: &CatalogEntry,
        ctx: &dyn WorkContext,
    ) -> Result<(Post, usize), SourceError> {
        let id = entry
            .entry
            .split_once('/')
            .and_then(|(post, _)| post.parse().ok())
            .ok_or(SourceError::Gone)?;
        let post = self.post(id, ctx)?;
        let index = post
            .downloads
            .iter()
            .position(|download| post.entry_id(download) == entry.entry)
            .ok_or(SourceError::Gone)?;
        Ok((post, index))
    }

    /// Adds the address and title of media items to `attachments`, asking for 100 at a time.
    fn attach(
        &self,
        ids: impl IntoIterator<Item = u64>,
        attachments: &mut Attachments,
        ctx: &dyn WorkContext,
    ) -> Result<(), SourceError> {
        let mut ids: Vec<u64> = ids
            .into_iter()
            .filter(|id| *id != 0 && !attachments.contains_key(id))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        for chunk in ids.chunks(100) {
            let include = chunk
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(",");
            let address =
                format!("{API}/media?include={include}&per_page=100&_fields=id,source_url,title");
            for media in items::<WpMedia>(&self.get(Request::new(address), ctx)?.body)? {
                if media.source_url.starts_with("https://")
                    || media.source_url.starts_with("http://")
                {
                    let title = decode(&media.title.rendered);
                    attachments.insert(
                        media.id,
                        Attachment {
                            address: media.source_url,
                            title,
                        },
                    );
                }
            }
        }
        Ok(())
    }

    /// A deleted or hidden post or file is gone.
    fn gone(error: SourceError) -> SourceError {
        match error {
            SourceError::Http(HttpError::Status(401 | 403 | 404 | 410)) => SourceError::Gone,
            error => error,
        }
    }
}

impl OnlineSource for Amigaland {
    fn key(&self) -> OnlineKey {
        OnlineKey(KEY.into())
    }

    fn name(&self) -> &str {
        "Amigaland"
    }

    fn licence(&self) -> &str {
        LICENCE
    }

    fn refresh_after(&self) -> Duration {
        Duration::from_secs(7 * 24 * 3600)
    }

    /// The whole list, or no changes when the newest change and the number of posts are those of
    /// `previous`. The API sends no `ETag`, and the list is about 8 MB, so that check saves most refreshes.
    fn list(
        &self,
        previous: Option<&ListState>,
        ctx: &dyn WorkContext,
    ) -> Result<Catalog, SourceError> {
        let fetched = now();
        let address = format!("{API}/categories?parent=25&per_page=100&_fields=id");
        let categories = items::<WpCategory>(&self.get(Request::new(address), ctx)?.body)?;
        // A complete list removes what it lacks, so a broken answer must not pass as an empty list.
        if categories.is_empty() {
            return Err(SourceError::Format("no game categories".into()));
        }
        let filter = categories
            .iter()
            .map(|category| category.id)
            .chain([APPLICATIONS])
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",");
        // A deletion lowers the number; any other change raises the newest date.
        let address = format!(
            "{API}/posts?categories={filter}&per_page=1&orderby=modified&order=desc&_fields=id,modified_gmt"
        );
        let check = self.get(Request::new(address), ctx)?;
        let newest = items::<WpPost>(&check.body)?
            .into_iter()
            .next()
            .unwrap_or_default();
        let total = check.header("X-WP-Total").unwrap_or_default().trim();
        let state = ListState {
            fetched,
            marker: Some(format!("{} {total}", newest.modified_gmt)),
        };
        if previous.is_some_and(|previous| previous.marker == state.marker) {
            return Ok(Catalog {
                entries: Vec::new(),
                complete: false,
                state,
            });
        }
        let mut attachments = Attachments::new();
        let mut seen = HashSet::new();
        let mut entries = Vec::new();
        // Ordered by id, so that posts added while listing do not shift the pages.
        for page in 1..=100 {
            let address = format!(
                "{API}/posts?categories={filter}&per_page=100&page={page}&orderby=id&order=asc&_fields={POST_FIELDS}"
            );
            let response = match self.get(Request::new(address), ctx) {
                // Posts deleted while listing leave fewer pages than the first answer said.
                Err(SourceError::Http(HttpError::Status(400))) if page > 1 => break,
                response => response?,
            };
            let found = items::<WpPost>(&response.body)?;
            let count = found.len();
            let posts: Vec<Post> = found
                .into_iter()
                .filter(|post| seen.insert(post.id))
                .filter_map(Post::parse)
                .filter(|post| !post.downloads.is_empty())
                .collect();
            self.attach(posts.iter().flat_map(Post::wanted), &mut attachments, ctx)?;
            entries.extend(posts.iter().flat_map(|post| {
                post.downloads
                    .iter()
                    .map(|download| post.entry(download, &attachments, fetched))
            }));
            let pages = response
                .header("X-WP-TotalPages")
                .and_then(|pages| pages.trim().parse().ok());
            if pages.map_or(count < 100, |pages: u32| page >= pages) {
                break;
            }
        }
        if seen.is_empty() {
            return Err(SourceError::Format("no posts".into()));
        }
        Ok(Catalog {
            entries,
            complete: true,
            state,
        })
    }

    /// The entry from the current post, with the post's other images and its screenshots.
    fn details(
        &self,
        entry: &CatalogEntry,
        ctx: &dyn WorkContext,
    ) -> Result<Option<MetadataRecord>, SourceError> {
        let (post, index) = self.current(entry, ctx)?;
        let mut attachments = Attachments::new();
        let images = post.screenshots.iter().chain(&post.pictures).copied();
        self.attach(post.wanted().chain(images), &mut attachments, ctx)?;
        let mut record = post
            .entry(&post.downloads[index], &attachments, now())
            .record;
        let screenshots = post.screenshots.iter().map(|id| (ImageKind::InGame, id));
        let pictures = post
            .pictures
            .iter()
            .filter(|&&id| id != post.cover && !post.screenshots.contains(&id))
            .map(|id| (ImageKind::Other, id));
        record.images = screenshots
            .chain(pictures)
            .filter_map(|(kind, id)| {
                Some((kind, ImageRef::Remote(attachments.get(id)?.address.clone())))
            })
            .collect();
        Ok(Some(record))
    }

    /// The files of the entry in the current post, with their sizes.
    fn files(
        &self,
        entry: &CatalogEntry,
        ctx: &dyn WorkContext,
    ) -> Result<Vec<RemoteFile>, SourceError> {
        let (post, index) = self.current(entry, ctx)?;
        let files = post
            .entry(&post.downloads[index], &Attachments::new(), now())
            .files;
        files
            .into_iter()
            .map(|mut file| {
                // The answer to a request for the first byte names the size; a missing file is gone.
                let mut request = Request::new(file.address.as_str());
                request.range = Some((0, 0));
                let response = self.get(request, ctx).map_err(Amigaland::gone)?;
                file.size = response
                    .header("Content-Range")
                    .and_then(|range| range.rsplit_once('/'))
                    .and_then(|(_, size)| size.trim().parse().ok())
                    .or((response.status == 200).then_some(response.body.len() as u64));
                Ok(file)
            })
            .collect()
    }
}

/// A post as the REST API sends it.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct WpPost {
    id: u64,
    link: String,
    modified_gmt: String,
    title: Rendered,
    featured_media: u64,
    categories: Vec<u64>,
    content: Rendered,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Rendered {
    rendered: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct WpMedia {
    id: u64,
    source_url: String,
    title: Rendered,
}

#[derive(Debug, Deserialize)]
struct WpCategory {
    id: u64,
}

/// Media items by id.
type Attachments = HashMap<u64, Attachment>;

/// An uploaded file: an image, or a flag whose title names a language.
struct Attachment {
    address: String,
    title: String,
}

/// A game or application post, read from its WPBakery shortcodes.
#[derive(Debug)]
struct Post {
    id: u64,
    link: String,
    title: String,
    updated: Option<Timestamp>,
    kind: Kind,
    cover: u64,
    description: String,
    publisher: Option<String>,
    developer: Option<String>,
    genres: Vec<String>,
    year: Option<Year>,
    /// The words of the "Sprache" tab and its flag images.
    language_words: String,
    flags: Vec<u64>,
    /// One per line of the "WinUAE Config" tab; the first is the main one.
    machines: Vec<MachineProfile>,
    downloads: Vec<Download>,
    /// Further archives (save, data and editor disks) that come with every download.
    extras: Vec<String>,
    documents: Vec<Document>,
    videos: Vec<String>,
    /// The images of the side column, usually box and cover.
    pictures: Vec<u64>,
    /// The images of the media grid.
    screenshots: Vec<u64>,
}

/// An archive of a download tab: one version of the title.
#[derive(Debug)]
struct Download {
    address: String,
    /// What the tab title and the link text say besides the title: "AGA", "CD 32", "deutsch".
    words: String,
    /// The flag the link is drawn as.
    flag: Option<u64>,
}

/// A link in a post with its text and the image it is drawn as.
#[derive(Debug, Default)]
struct Anchor {
    address: String,
    text: String,
    image: Option<u64>,
}

/// A tab of a post while it is read.
#[derive(Debug, Default)]
struct Tab {
    title: String,
    text: String,
    anchors: Vec<Anchor>,
    images: Vec<u64>,
}

impl Post {
    /// Reads a post; none without id or title.
    fn parse(wp: WpPost) -> Option<Post> {
        let title = lines(&wp.title.rendered).join(" ");
        if wp.id == 0 || title.is_empty() {
            return None;
        }
        let link = if wp.link.starts_with("https://amigaland.de/") {
            wp.link
        } else {
            format!("https://amigaland.de/?p={}", wp.id)
        };
        let mut post = Post {
            id: wp.id,
            link,
            title,
            updated: timestamp(&wp.modified_gmt),
            kind: if wp.categories.contains(&APPLICATIONS) {
                Kind::Application
            } else {
                Kind::Game
            },
            cover: wp.featured_media,
            description: String::new(),
            publisher: None,
            developer: None,
            genres: Vec::new(),
            year: None,
            language_words: String::new(),
            flags: Vec::new(),
            machines: Vec::new(),
            downloads: Vec::new(),
            extras: Vec::new(),
            documents: Vec::new(),
            videos: Vec::new(),
            pictures: Vec::new(),
            screenshots: Vec::new(),
        };
        let mut tab: Option<Tab> = None;
        let mut anchor: Option<Anchor> = None;
        let mut description: Option<String> = None;
        let mut described = false;
        let mut side = false;
        for piece in Pieces(&wp.content.rendered) {
            match piece {
                Piece::Open("vc_tab", attributes) => {
                    let title = attribute(attributes, "title").unwrap_or_default();
                    tab = Some(Tab {
                        title,
                        ..Tab::default()
                    });
                }
                Piece::Close("vc_tab") => {
                    if let Some(mut tab) = tab.take() {
                        tab.anchors.extend(anchor.take());
                        post.add_tab(tab);
                    }
                }
                Piece::Open("vc_column", attributes) => {
                    side = attribute(attributes, "width").as_deref() == Some("1/4")
                }
                Piece::Close("vc_column") => side = false,
                // The description is the first text block of the main column.
                Piece::Open("vc_column_text", _) if tab.is_none() && !side && !described => {
                    description = Some(String::new());
                    described = true;
                }
                Piece::Close("vc_column_text") => {
                    if let Some(text) = description.take() {
                        post.description = lines(&text).join("\n\n");
                    }
                }
                Piece::Open("vc_single_image", attributes) => {
                    let image =
                        attribute(attributes, "image").and_then(|id| id.trim().parse().ok());
                    match (tab.as_mut(), attribute(attributes, "link")) {
                        (Some(tab), Some(address)) => tab.anchors.push(Anchor {
                            address,
                            text: String::new(),
                            image,
                        }),
                        (Some(tab), None) => tab.images.extend(image),
                        (None, _) if side => post.pictures.extend(image),
                        _ => {}
                    }
                }
                Piece::Open("vc_media_grid", attributes) => {
                    let include = attribute(attributes, "include").unwrap_or_default();
                    post.screenshots.extend(
                        include
                            .split(',')
                            .filter_map(|id| id.trim().parse::<u64>().ok()),
                    );
                }
                Piece::Open("vc_video", attributes) => {
                    let address = attribute(attributes, "link").unwrap_or_default();
                    post.add_link(
                        Anchor {
                            address,
                            ..Anchor::default()
                        },
                        "",
                        false,
                    );
                }
                Piece::Tag(name, attributes) => match name.as_str() {
                    "a" => {
                        anchor = attribute(attributes, "href").map(|address| Anchor {
                            address,
                            ..Anchor::default()
                        })
                    }
                    "/a" => match (tab.as_mut(), anchor.take()) {
                        (Some(tab), Some(anchor)) => tab.anchors.push(anchor),
                        (None, Some(anchor)) => post.add_link(anchor, "", false),
                        _ => {}
                    },
                    "br" | "p" | "/p" | "li" | "/li" | "div" | "/div" | "h1" | "h2" | "h3"
                    | "h4" | "/h1" | "/h2" | "/h3" | "/h4" => {
                        if let Some(text) = tab
                            .as_mut()
                            .map(|tab| &mut tab.text)
                            .or(description.as_mut())
                        {
                            text.push('\n');
                        }
                    }
                    _ => {}
                },
                Piece::Text(text) => {
                    if let Some(anchor) = anchor.as_mut() {
                        anchor.text.push_str(text);
                    }
                    if let Some(sink) = tab
                        .as_mut()
                        .map(|tab| &mut tab.text)
                        .or(description.as_mut())
                    {
                        sink.push_str(text);
                    }
                }
                _ => {}
            }
        }
        Some(post)
    }

    /// Takes the fields of one tab, by its title.
    fn add_tab(&mut self, tab: Tab) {
        let title = tab.title.to_lowercase();
        let lines = lines(&tab.text);
        if title.starts_with("publisher") {
            // A name, or the logos of developer and publisher.
            self.publisher = lines.first().cloned().or_else(|| {
                tab.anchors
                    .iter()
                    .find_map(|anchor| Post::company(&anchor.address))
            });
        } else if title.starts_with("winuae") {
            self.machines = lines
                .iter()
                .filter_map(|line| Post::profile(line))
                .collect();
        } else if title.starts_with("genre") {
            (self.genres, self.year) = Post::genres(&lines.join(", "));
        } else if title.starts_with("sprache") {
            self.language_words = lines.join(" ");
            self.flags = tab.images;
        } else if title.starts_with("entwickler") {
            self.developer = lines.first().cloned();
        }
        let main = title.starts_with("download");
        for anchor in tab.anchors {
            self.add_link(anchor, &tab.title, main);
        }
    }

    /// Takes a link as a video, a manual, a download or an extra archive; other links are left out.
    fn add_link(&mut self, anchor: Anchor, tab: &str, main: bool) {
        // Archives that Amiga Rocket Launcher can open; RAR cannot be.
        const ARCHIVES: [&str; 9] = ["zip", "7z", "lha", "lzh", "lzx", "adf", "adz", "dms", "ipf"];
        if let Some(video) = Post::video(&anchor.address) {
            if !self.videos.contains(&video) {
                self.videos.push(video);
            }
            return;
        }
        let Some(address) = Post::upload(&anchor.address) else {
            return;
        };
        // The first mention counts; the download tab comes before the others.
        let known = self
            .downloads
            .iter()
            .any(|download| download.address == address)
            || self.extras.contains(&address)
            || self.documents.iter().any(
                |document| matches!(&document.body, DocumentBody::Link(link) if *link == address),
            );
        if known {
            return;
        }
        let file = address.rsplit('/').next().unwrap_or_default();
        let extension = file
            .rsplit_once('.')
            .map(|(_, extension)| extension.to_ascii_lowercase())
            .unwrap_or_default();
        let archive = ARCHIVES.contains(&extension.as_str());
        let text = lines(&anchor.text).join(" ");
        // "Download Black Viper (AGA)" says "AGA" about the version.
        let label = text
            .get(..9)
            .filter(|start| start.eq_ignore_ascii_case("download "))
            .map_or(text.as_str(), |_| &text[9..]);
        let version = label
            .get(..self.title.len())
            .filter(|start| start.eq_ignore_ascii_case(&self.title))
            .map_or(label, |_| &label[self.title.len()..]);
        let tab = tab
            .get(..8)
            .filter(|start| start.eq_ignore_ascii_case("download"))
            .map_or(tab, |_| &tab[8..]);
        // The link's own words come first: a tab "Data Disk / Handbücher" holds both.
        let role = match Role::of(version) {
            Role::Game => Role::of(tab),
            role => role,
        };
        if extension == "pdf" || (archive && role == Role::Manual) {
            let title = if label.is_empty() {
                file.rsplit_once('.')
                    .map_or(file, |(stem, _)| stem)
                    .replace(['-', '_'], " ")
            } else {
                label.to_string()
            };
            self.documents.push(Document {
                kind: DocumentKind::Manual,
                title,
                body: DocumentBody::Link(address),
            });
        } else if archive && main && role == Role::Game {
            let words = format!("{tab} {version}");
            self.downloads.push(Download {
                address,
                words,
                flag: anchor.image,
            });
        } else if archive {
            self.extras.push(address);
        }
    }

    /// The images that entries show: the cover and the flags that name languages.
    fn wanted(&self) -> impl Iterator<Item = u64> + '_ {
        iter::once(self.cover)
            .chain(self.flags.iter().copied())
            .chain(self.downloads.iter().filter_map(|download| download.flag))
    }

    /// The id of a download's entry: post id and file name.
    fn entry_id(&self, download: &Download) -> String {
        format!(
            "{}/{}",
            self.id,
            download.address.rsplit('/').next().unwrap_or_default()
        )
    }

    /// The catalog entry of one download.
    fn entry(
        &self,
        download: &Download,
        attachments: &Attachments,
        fetched: Timestamp,
    ) -> CatalogEntry {
        // Floppy images inside archives are only known after unpacking.
        const FLOPPIES: [&str; 4] = [".adf", ".adz", ".dms", ".ipf"];
        let named = |id: &u64| {
            attachments
                .get(id)
                .map_or("", |attachment| attachment.title.as_str())
        };
        let flag = download.flag.as_ref().map_or("", named);
        let hints = Hints::of(&format!("{} {flag}", download.words));
        let machine = self.machine(hints.system);
        let cd = hints.system.is_some_and(System::is_cd)
            || matches!(machine, Some(MachineProfile::Cd32 | MachineProfile::Cdtv));
        let file = |address: &String, cd: bool| {
            // The name becomes a file name on the stick.
            let name: String = unescape(address.rsplit('/').next().unwrap_or_default())
                .chars()
                .map(|c| {
                    if c.is_control() || r#"\/:*?"<>|"#.contains(c) {
                        '_'
                    } else {
                        c
                    }
                })
                .collect();
            let name = if name.trim_matches('.').is_empty() {
                format!("{}.zip", self.id)
            } else {
                name
            };
            let floppy = FLOPPIES
                .iter()
                .any(|extension| name.to_ascii_lowercase().ends_with(extension));
            let format = if cd {
                Some(Format::Cd)
            } else {
                floppy.then_some(Format::Floppy)
            };
            RemoteFile {
                address: address.clone(),
                name,
                size: None,
                md5: None,
                format,
            }
        };
        let mut record = MetadataRecord::new(ProviderId(KEY.into()), fetched);
        record.title = Some(self.title.clone());
        record.date = self.year.map(|year| PartialDate {
            year,
            month: None,
            day: None,
        });
        record.publisher = self.publisher.clone();
        record.developer = self.developer.clone();
        record.languages = hints.languages;
        if record.languages.is_empty() {
            let flags = self.flags.iter().map(named).collect::<Vec<_>>().join(" ");
            record.languages = Hints::of(&format!("{} {flags}", self.language_words)).languages;
        }
        record.kind = Some(self.kind);
        if !self.description.is_empty() {
            record.descriptions.push(Text {
                language: Some(Language(*b"de")),
                text: self.description.clone(),
                licence: None,
                address: Some(self.link.clone()),
            });
        }
        record.genre_labels = self.genres.clone();
        record.cover = attachments
            .get(&self.cover)
            .map(|attachment| ImageRef::Remote(attachment.address.clone()));
        record.videos = self
            .videos
            .iter()
            .map(|address| Video {
                title: self.title.clone(),
                source: "YouTube".into(),
                address: address.clone(),
                preview: None,
                seconds: None,
            })
            .collect();
        record.documents = self.documents.clone();
        record.links.push(Link {
            name: "Amigaland".into(),
            address: self.link.clone(),
        });
        CatalogEntry {
            source: OnlineKey(KEY.into()),
            entry: self.entry_id(download),
            kind: self.kind,
            record,
            files: iter::once(file(&download.address, cd))
                .chain(self.extras.iter().map(|extra| file(extra, false)))
                .collect(),
            machine,
            licence: LICENCE.into(),
            updated: self.updated,
        }
    }

    /// The machine for a version: the configuration line of its system, else the system's own
    /// machine, else the main configuration.
    fn machine(&self, system: Option<System>) -> Option<MachineProfile> {
        let main = self.machines.first().copied();
        let Some(system) = system else {
            return main;
        };
        let configured = |system: System| {
            self.machines
                .iter()
                .copied()
                .find(|profile| system.fits(*profile))
        };
        // A CD version without a CD machine in the configuration needs the AGA machine, not an A500.
        let drive = (system == System::Cd)
            .then(|| configured(System::Aga))
            .flatten();
        configured(system).or(drive).or(system.profile()).or(main)
    }

    /// The machine of one line of the "WinUAE Config" tab, as in "AGA: WinUAE – Config : A1200-3.1 + CD
    /// oder Akiko" (a CD32) or "mind. WinUAE – Config : A500-2.0" (Kickstart 2: an ECS machine).
    fn profile(line: &str) -> Option<MachineProfile> {
        let words = words(line);
        let has = |names: &[&str]| words.iter().any(|word| names.contains(&word.as_str()));
        let model = words.iter().position(|word| {
            word.len() > 3
                && word.starts_with('a')
                && word[1..].bytes().all(|byte| byte.is_ascii_digit())
        })?;
        let kickstart = words
            .get(model + 1)
            .and_then(|word| word.chars().next()?.to_digit(10))
            .unwrap_or(1);
        Some(if has(&["cdtv"]) {
            MachineProfile::Cdtv
        } else if has(&["cd", "cd32", "akiko"]) {
            MachineProfile::Cd32
        } else {
            match &words[model][1..] {
                "1200" if has(&["030", "040", "060", "68030", "68040", "68060"]) => {
                    MachineProfile::A1200Fast
                }
                "1200" => MachineProfile::A1200,
                "4000" => MachineProfile::A1200Fast,
                "600" => MachineProfile::A600,
                "500" if kickstart < 2 => MachineProfile::A500,
                "500" | "2000" | "3000" => MachineProfile::A500Plus,
                _ => return None,
            }
        })
    }

    /// Genre labels and year of the "Genre / Jahr" tab: "Rennspiel / Action, 1996". The labels are those
    /// before the first year.
    fn genres(text: &str) -> (Vec<String>, Option<Year>) {
        let bytes = text.as_bytes();
        let mut year = None;
        let mut end = text.len();
        let mut at = 0;
        while at < bytes.len() {
            let run = bytes[at..]
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .count();
            if run == 4 {
                let number: u16 = text[at..at + 4].parse().unwrap_or_default();
                if (1970..=2099).contains(&number) {
                    year = Some(Year(number));
                    end = at;
                    break;
                }
            }
            at += run.max(1);
        }
        let labels = text[..end]
            .split([',', '/', ';', '–', '\n'])
            .map(|label| {
                label.trim_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ':' | '-'))
            })
            .filter(|label| !label.is_empty())
            .map(String::from)
            .collect();
        (labels, year)
    }

    /// A company name from the file name of its logo: "39642-kingsoft-gmbh.png" is "Kingsoft GmbH". The
    /// numbered names come from MobyGames; others are free-form, and some are no names at all.
    fn company(address: &str) -> Option<String> {
        const NOISE: [&str; 9] = [
            "logo",
            "icon",
            "historical",
            "large",
            "full",
            "colour",
            "white",
            "background",
            "scaled",
        ];
        let file = address.rsplit('/').next()?;
        let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
        let stem = stem.split(".svg").next().unwrap_or_default();
        let mut words = Vec::new();
        for part in stem.split(['-', '_', ' ']) {
            let lower = part.to_ascii_lowercase();
            if lower == "screenshot" {
                return None;
            }
            // Thumbnail sizes ("250px", "large100"), edit marks ("e1669839528210") and hashes are no words.
            let digits = part.bytes().filter(u8::is_ascii_digit).count();
            let hash = digits > 0 && lower.bytes().all(|byte| byte.is_ascii_hexdigit());
            let size = lower.ends_with("px") || (lower.starts_with('e') && digits >= 8);
            let leading = part.bytes().take_while(u8::is_ascii_digit).count();
            let trailing = part.bytes().rev().take_while(u8::is_ascii_digit).count();
            let word = if leading >= 3 { &part[leading..] } else { part };
            let word = if trailing == 3 && word.len() > 3 {
                &word[..word.len() - 3]
            } else {
                word
            };
            let lower = word.to_ascii_lowercase();
            if hash
                || size
                || lower.bytes().all(|byte| byte.is_ascii_digit())
                || NOISE.contains(&lower.as_str())
            {
                continue;
            }
            words.push(match lower.as_str() {
                "gmbh" => "GmbH".to_string(),
                "gesmbh" => "GesmbH".to_string(),
                "inc" => "Inc.".to_string(),
                "ltd" => "Ltd.".to_string(),
                "srl" => "Srl".to_string(),
                short if short.len() <= 2 => short.to_ascii_uppercase(),
                _ => {
                    let mut chars = word.chars();
                    chars
                        .next()
                        .map(|first| first.to_uppercase().chain(chars).collect())
                        .unwrap_or_default()
                }
            });
        }
        (!words.is_empty()).then(|| words.join(" "))
    }

    /// The address of a YouTube video without playlist and tracking parameters.
    fn video(address: &str) -> Option<String> {
        let id = match address.split_once("youtube.com/watch?") {
            Some((_, query)) => query
                .split(['&', '#'])
                .find_map(|pair| pair.strip_prefix("v="))?,
            None => address
                .split_once("youtu.be/")?
                .1
                .split(['?', '&', '#', '/'])
                .next()?,
        };
        let valid = !id.is_empty()
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
        valid.then(|| format!("https://www.youtube.com/watch?v={id}"))
    }

    /// The https address of a file uploaded to Amigaland; none for other addresses.
    fn upload(address: &str) -> Option<String> {
        let rest = address
            .strip_prefix("https://")
            .or_else(|| address.strip_prefix("http://"))?;
        let path = rest
            .strip_prefix("www.")
            .unwrap_or(rest)
            .strip_prefix("amigaland.de/wp-content/uploads/")?;
        let file = path.rsplit('/').next().unwrap_or_default();
        let valid = !file.is_empty()
            && !path.contains(['?', '#', '"', '<', '>', '\\'])
            && !path.split('/').any(|part| part == "..");
        valid.then(|| format!("https://amigaland.de/wp-content/uploads/{path}"))
    }
}

/// The system a version is for, as labels and configurations name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum System {
    /// OCS or ECS: "ECS" on Amigaland means any machine before the A1200.
    Classic,
    Aga,
    Cd32,
    Cdtv,
    /// A CD version without the system named.
    Cd,
}

impl System {
    fn is_cd(self) -> bool {
        matches!(self, System::Cd32 | System::Cdtv | System::Cd)
    }

    fn fits(self, profile: MachineProfile) -> bool {
        match self {
            System::Classic => matches!(
                profile,
                MachineProfile::A500 | MachineProfile::A500Plus | MachineProfile::A600
            ),
            System::Aga => matches!(profile, MachineProfile::A1200 | MachineProfile::A1200Fast),
            System::Cd32 => profile == MachineProfile::Cd32,
            System::Cdtv => profile == MachineProfile::Cdtv,
            System::Cd => matches!(profile, MachineProfile::Cd32 | MachineProfile::Cdtv),
        }
    }

    /// The machine when no configuration line fits.
    fn profile(self) -> Option<MachineProfile> {
        match self {
            System::Classic => Some(MachineProfile::A500),
            System::Aga => Some(MachineProfile::A1200),
            System::Cd32 => Some(MachineProfile::Cd32),
            System::Cdtv => Some(MachineProfile::Cdtv),
            System::Cd => None,
        }
    }
}

/// What a link is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Game,
    Manual,
    /// A save, data, scenario or editor disk, or codes, that belong to the game.
    Extra,
}

impl Role {
    /// The role that a link's text or its tab's title names; the game when they name none.
    fn of(text: &str) -> Role {
        const MANUALS: [&str; 5] = [
            " handbuch",
            " handbücher",
            " manual",
            " manuel ",
            " anleitung",
        ];
        const EXTRAS: [&str; 20] = [
            " data disk",
            " data disc",
            " datadisk",
            " datendisk",
            " extra disk",
            " add on ",
            " addon",
            " save disk",
            " savedisk",
            " savegame",
            " editor ",
            " edit system ",
            " profi disk ",
            " mission disk ",
            " szenario disk ",
            " scenario disk ",
            " codes ",
            " map ",
            " maps ",
            " sticker",
        ];
        let joined = format!(" {} ", words(text).join(" "));
        if MANUALS.iter().any(|word| joined.contains(word)) {
            Role::Manual
        } else if EXTRAS.iter().any(|word| joined.contains(word)) {
            Role::Extra
        } else {
            Role::Game
        }
    }
}

/// What the words of a label, a tab title or a flag's name say about a version.
#[derive(Debug)]
struct Hints {
    system: Option<System>,
    languages: Vec<Language>,
}

impl Hints {
    fn of(text: &str) -> Hints {
        let words = words(text);
        // A CD version of an AGA game is a CD version.
        let cd = words
            .iter()
            .enumerate()
            .find_map(|(at, word)| match word.as_str() {
                "cdtv" => Some(System::Cdtv),
                "cd32" | "akiko" => Some(System::Cd32),
                "cd" if words.get(at + 1).is_some_and(|next| next == "32") => Some(System::Cd32),
                // "CD-Version", "CD-ISO", "CD (10 MB)"; not the name "Make CD".
                "cd" if words.get(at + 1).is_some_and(|next| {
                    matches!(next.as_str(), "version" | "iso" | "rom")
                        || next.starts_with(|c: char| c.is_ascii_digit())
                }) =>
                {
                    Some(System::Cd)
                }
                _ => None,
            });
        let system = cd.or_else(|| {
            words.iter().find_map(|word| match word.as_str() {
                "aga" => Some(System::Aga),
                "ecs" | "ocs" => Some(System::Classic),
                _ => None,
            })
        });
        let mut languages = Vec::new();
        for word in &words {
            let code = match word.as_str() {
                "en" | "eng" => *b"en",
                "de" | "ger" => *b"de",
                "fr" => *b"fr",
                word if word.starts_with("engl") => *b"en",
                word if word.starts_with("deu") || word.starts_with("german") => *b"de",
                word if word.starts_with("fran") || word.starts_with("french") => *b"fr",
                word if word.starts_with("ital") => *b"it",
                word if word.starts_with("span") => *b"es",
                _ => continue,
            };
            if !languages.contains(&Language(code)) {
                languages.push(Language(code));
            }
        }
        Hints { system, languages }
    }
}

/// A piece of a post's content: a WPBakery shortcode, an HTML tag or the text between them.
#[derive(Debug, PartialEq, Eq)]
enum Piece<'a> {
    /// `[vc_name attributes]`
    Open(&'a str, &'a str),
    /// `[/vc_name]`
    Close(&'a str),
    /// `<name attributes>`: the name in lower case, with a leading `/` in an end tag.
    Tag(String, &'a str),
    Text(&'a str),
}

/// The pieces of a post's content; scripts and styles are left out. Other brackets ("[cr CPY]") are text.
struct Pieces<'a>(&'a str);

impl<'a> Iterator for Pieces<'a> {
    type Item = Piece<'a>;

    fn next(&mut self) -> Option<Piece<'a>> {
        loop {
            let rest = self.0;
            let first = rest.chars().next()?;
            if (rest.starts_with("[vc_") || rest.starts_with("[/vc_"))
                && let Some(end) = rest.find(']')
            {
                self.0 = &rest[end + 1..];
                let inner = &rest[1..end];
                return Some(match inner.strip_prefix('/') {
                    Some(name) => Piece::Close(name.trim()),
                    None => {
                        let (name, attributes) =
                            inner.split_once(char::is_whitespace).unwrap_or((inner, ""));
                        Piece::Open(name, attributes)
                    }
                });
            }
            if first == '<'
                && rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!')
                && let Some(end) = rest.find('>')
            {
                let inner = rest[1..end].trim_end_matches('/');
                let (name, attributes) =
                    inner.split_once(char::is_whitespace).unwrap_or((inner, ""));
                let name = name.to_ascii_lowercase();
                self.0 = &rest[end + 1..];
                if name == "script" || name == "style" {
                    // Lower case keeps the byte positions.
                    let skipped = self
                        .0
                        .to_ascii_lowercase()
                        .find(&format!("</{name}"))
                        .map_or(self.0.len(), |at| {
                            self.0[at..]
                                .find('>')
                                .map_or(self.0.len(), |end| at + end + 1)
                        });
                    self.0 = &self.0[skipped..];
                    continue;
                }
                return Some(Piece::Tag(name, attributes));
            }
            let end = rest[first.len_utf8()..]
                .find(['[', '<'])
                .map_or(rest.len(), |at| at + first.len_utf8());
            self.0 = &rest[end..];
            return Some(Piece::Text(&rest[..end]));
        }
    }
}

/// The value of `name=` in a shortcode's or tag's attributes, decoded. WordPress turns the quotes of
/// shortcodes into typographic ones that often differ at both ends (`“1/4″`), so any of them ends such a
/// value; a value in plain quotes ends with the same quote.
fn attribute(attributes: &str, name: &str) -> Option<String> {
    const TYPOGRAPHIC: [&str; 7] = ["“", "”", "″", "&#8220;", "&#8221;", "&#8243;", "&quot;"];
    let mut rest = attributes;
    loop {
        let at = rest.find(name)?;
        let starts = at == 0 || rest[..at].ends_with(char::is_whitespace);
        rest = &rest[at + name.len()..];
        let Some(value) = rest.strip_prefix('=').filter(|_| starts) else {
            continue;
        };
        let value = if let Some(plain) = value.strip_prefix(['"', '\'']) {
            let quote = value.as_bytes()[0] as char;
            &plain[..plain.find(quote).unwrap_or(plain.len())]
        } else {
            let open = TYPOGRAPHIC.iter().find(|quote| value.starts_with(*quote))?;
            let value = &value[open.len()..];
            &value[..TYPOGRAPHIC
                .iter()
                .filter_map(|quote| value.find(quote))
                .min()
                .unwrap_or(value.len())]
        };
        return Some(decode(value));
    }
}

/// The lower-case words of a text, split at everything but letters and digits.
fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(String::from)
        .collect()
}

/// The non-empty lines of HTML text: references decoded, white space collapsed.
fn lines(text: &str) -> Vec<String> {
    decode(text)
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect()
}

/// Text with its HTML character references replaced.
fn decode(text: &str) -> String {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        decoded.push_str(&rest[..at]);
        rest = &rest[at..];
        let reference = rest
            .find(';')
            .filter(|end| *end <= 10)
            .map(|end| &rest[1..end]);
        let character = reference.and_then(|reference| match reference {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            _ => {
                let number = reference.strip_prefix('#')?;
                let code = match number.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => number.parse().ok()?,
                };
                char::from_u32(code)
            }
        });
        match (character, reference) {
            (Some(character), Some(reference)) => {
                decoded.push(character);
                rest = &rest[reference.len() + 2..];
            }
            _ => {
                decoded.push('&');
                rest = &rest[1..];
            }
        }
    }
    decoded.push_str(rest);
    decoded
}

/// A path segment with its `%XX` escapes replaced.
fn unescape(segment: &str) -> String {
    let bytes = segment.as_bytes();
    let mut unescaped = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                unescaped.push(byte);
                at += 3;
            }
            (byte, _) => {
                unescaped.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&unescaped).into_owned()
}

/// A WordPress date in UTC ("2026-09-24T21:37:49").
fn timestamp(text: &str) -> Option<Timestamp> {
    let (date, time) = text.split_once('T')?;
    let mut date = date.split('-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (date.next()??, date.next()??, date.next()??);
    let mut time = time.split(':').map(|part| part.parse::<i64>().ok());
    let (hour, minute, second) = (time.next()??, time.next()??, time.next()??);
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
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
    Timestamp(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_secs() as i64),
    )
}

/// The items of a JSON list; items that do not fit `T` are left out.
fn items<T: DeserializeOwned>(body: &[u8]) -> Result<Vec<T>, SourceError> {
    let values: Vec<serde_json::Value> =
        serde_json::from_slice(body).map_err(|error| SourceError::Format(error.to_string()))?;
    Ok(values
        .into_iter()
        .filter_map(|value| serde_json::from_value(value).ok())
        .collect())
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Mutex;

    use arl_net::{Cancelled, Http, Proceed, ReplayHttp};

    use super::*;

    const BLACK_VIPER_AGA: &str = "1545/blackviper.zip";
    const KINGS_QUEST: &str = "16127/Kings-Quest-II-Romancing-the-Throne-1987Sierra.zip";
    const JAMBALA_CD32: &str = "21877/Seven-Gates-of-Jambala-The-1993Unique.zip";

    /// A job over answers recorded in `tests/fixtures/http/amigaland/<folder>`; it keeps the
    /// addresses asked for.
    struct Context {
        replay: ReplayHttp,
        asked: Mutex<Vec<String>>,
        cancelled: bool,
    }

    impl Context {
        fn new(folder: &str) -> Context {
            let fixtures =
                Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/http/amigaland");
            Context {
                replay: ReplayHttp::new(fixtures.join(folder)),
                asked: Mutex::new(Vec::new()),
                cancelled: false,
            }
        }

        /// The addresses asked for since the last call, without the common start.
        fn asked(&self) -> Vec<String> {
            let asked = std::mem::take(&mut *self.asked.lock().unwrap());
            asked
                .iter()
                .map(|address| {
                    address
                        .split('?')
                        .next()
                        .unwrap_or_default()
                        .replace(API, "")
                })
                .collect()
        }
    }

    impl Http for Context {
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

    impl WorkContext for Context {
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
            Path::new(env!("CARGO_MANIFEST_DIR"))
        }
    }

    fn entry<'a>(catalog: &'a Catalog, id: &str) -> &'a CatalogEntry {
        catalog
            .entries
            .iter()
            .find(|entry| entry.entry == id)
            .unwrap_or_else(|| panic!("no entry {id}"))
    }

    fn languages(entry: &CatalogEntry) -> Vec<String> {
        entry
            .record
            .languages
            .iter()
            .map(Language::to_string)
            .collect()
    }

    #[test]
    fn lists_both_pages_with_one_entry_per_download() {
        let ctx = Context::new("");
        let catalog = Amigaland::new().list(None, &ctx).unwrap();
        assert!(catalog.complete);
        assert_eq!(
            ctx.asked(),
            [
                "/categories",
                "/posts",
                "/posts",
                "/media",
                "/posts",
                "/media"
            ],
            "categories, check, then page and covers twice"
        );
        let mut ids: Vec<&str> = catalog
            .entries
            .iter()
            .map(|entry| entry.entry.as_str())
            .collect();
        ids.sort_unstable();
        assert_eq!(
            ids,
            [
                "1316/AirborneRanger.zip",
                "1545/Amiga_CD32_Black_Viper.zip",
                "1545/Black_Viper.zip",
                "1545/blackviper.zip",
                KINGS_QUEST,
                "21877/Seven-Gates-of-Jambala-The-1993Unique.zip",
                "21877/jambala.zip",
                "24949/ADS-Advanced-Destroyer-Simulator-1990U.S.-Goldcr-EPh-TBD.zip",
                "24949/ADS-Advanced-Destroyer-Simulator-v1.0-1990U.S.-GoldFrcr-PDX.zip",
                "7171/DOpusMagellan2iso.zip",
            ],
            "Amberstar (3896) only links to other sites"
        );
        assert!(
            catalog
                .entries
                .iter()
                .all(|entry| entry.source.0.as_ref() == "amigaland" && !entry.licence.is_empty())
        );
    }

    #[test]
    fn maps_the_fields_of_a_post() {
        let catalog = Amigaland::new().list(None, &Context::new("")).unwrap();
        let viper = entry(&catalog, BLACK_VIPER_AGA);
        let record = &viper.record;
        assert_eq!(record.title.as_deref(), Some("Black Viper"));
        assert_eq!(record.date.map(|date| date.year), Some(Year(1996)));
        assert_eq!(record.genre_labels, ["Rennspiel", "Action"]);
        assert_eq!(record.publisher.as_deref(), Some("Neo"));
        assert_eq!(
            languages(viper),
            ["en", "de"],
            "from the flag image \"englisch deu\""
        );
        assert_eq!(viper.kind, Kind::Game);
        assert_eq!(viper.machine, Some(MachineProfile::A1200));
        assert_eq!(viper.updated, timestamp("2025-05-05T21:11:12"));
        let Some(ImageRef::Remote(cover)) = &record.cover else {
            panic!("no cover");
        };
        assert!(cover.starts_with("https://amigaland.de/wp-content/uploads/"));
        assert!(record.descriptions[0].text.len() > 200);
        assert_eq!(record.descriptions[0].language, Some(Language(*b"de")));
        assert_eq!(record.documents.len(), 2);
        let pdf = |document: &Document| matches!(&document.body, DocumentBody::Link(address) if address.ends_with(".pdf"));
        assert!(record.documents.iter().all(pdf));
        assert_eq!(
            record.videos[0].address,
            "https://www.youtube.com/watch?v=oBC4GMq20C8"
        );
        assert_eq!(record.links[0].address, "https://amigaland.de/black-viper");
        assert_eq!(viper.files.len(), 1);
        assert_eq!(
            viper.files[0].address,
            "https://amigaland.de/wp-content/uploads/2018/05/blackviper.zip"
        );
        assert_eq!(viper.files[0].name, "blackviper.zip");
        assert_eq!(
            viper.files[0].format, None,
            "an archive shows its disks only when unpacked"
        );

        let ecs = entry(&catalog, "1545/Black_Viper.zip");
        assert_eq!(ecs.machine, Some(MachineProfile::A500));
        let cd32 = entry(&catalog, "1545/Amiga_CD32_Black_Viper.zip");
        assert_eq!(cd32.machine, Some(MachineProfile::Cd32));
        assert_eq!(cd32.files[0].format, Some(Format::Cd));

        let ranger = entry(&catalog, "1316/AirborneRanger.zip");
        assert_eq!(ranger.machine, Some(MachineProfile::A500));
        assert_eq!(languages(ranger), ["en"]);
        assert_eq!(ranger.record.publisher.as_deref(), Some("Microprose"));
        assert_eq!(ranger.record.date.map(|date| date.year), Some(Year(1989)));
        assert_eq!(ranger.record.documents.len(), 2);
    }

    #[test]
    fn maps_versions_extras_and_applications() {
        let catalog = Amigaland::new().list(None, &Context::new("")).unwrap();
        let ads = |file: &str| {
            entry(
                &catalog,
                &format!("24949/ADS-Advanced-Destroyer-Simulator-{file}.zip"),
            )
        };
        assert_eq!(
            languages(ads("1990U.S.-Goldcr-EPh-TBD")),
            ["en"],
            "the English flag is the button"
        );
        assert_eq!(languages(ads("v1.0-1990U.S.-GoldFrcr-PDX")), ["fr"]);
        assert_eq!(
            ads("1990U.S.-Goldcr-EPh-TBD").record.publisher.as_deref(),
            Some("Futura")
        );

        let quest = entry(&catalog, KINGS_QUEST);
        assert!(
            quest
                .record
                .title
                .as_deref()
                .unwrap()
                .starts_with("King’s Quest II")
        );
        assert_eq!(
            quest.record.publisher.as_deref(),
            Some("Sierra Entertainment")
        );
        let names: Vec<&str> = quest.files.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Kings-Quest-II-Romancing-the-Throne-1987Sierra.zip",
                "Kings-Quest-II-Romancing-the-Throne-1987Sierrasave-disk.zip"
            ],
            "the save disk comes with the game"
        );

        let jambala = entry(&catalog, JAMBALA_CD32);
        assert_eq!(
            jambala.machine,
            Some(MachineProfile::Cd32),
            "the label says CD 32; the configuration names only the A500"
        );
        assert_eq!(
            entry(&catalog, "21877/jambala.zip").machine,
            Some(MachineProfile::A500)
        );
        assert!(
            catalog
                .entries
                .iter()
                .flat_map(|entry| &entry.files)
                .all(|file| !file.address.contains("not-a-game")),
            "addresses in scripts are no downloads"
        );

        let opus = entry(&catalog, "7171/DOpusMagellan2iso.zip");
        assert_eq!(opus.kind, Kind::Application);
        assert_eq!(opus.record.publisher.as_deref(), Some("GP Software"));
        assert_eq!(
            opus.machine,
            Some(MachineProfile::A1200),
            "a CD for the configured A1200, not a CD32"
        );
        assert_eq!(opus.files[0].format, Some(Format::Cd));
        assert_eq!(languages(opus), ["de", "en"]);
    }

    #[test]
    fn an_unchanged_list_costs_two_small_requests() {
        let ctx = Context::new("");
        let source = Amigaland::new();
        let first = source.list(None, &ctx).unwrap();
        ctx.asked();
        let second = source.list(Some(&first.state), &ctx).unwrap();
        assert!(!second.complete);
        assert!(second.entries.is_empty());
        assert_eq!(second.state.marker, first.state.marker);
        assert_eq!(ctx.asked(), ["/categories", "/posts"]);
    }

    #[test]
    fn vanished_posts_and_downloads_leave_the_list() {
        let source = Amigaland::new();
        let first = source.list(None, &Context::new("")).unwrap();
        let later = source
            .list(Some(&first.state), &Context::new("later"))
            .unwrap();
        assert!(
            later.complete,
            "a complete list lets the caller remove what is missing"
        );
        let ids: Vec<&str> = later
            .entries
            .iter()
            .map(|entry| entry.entry.as_str())
            .collect();
        assert!(ids.contains(&"21877/jambala.zip"));
        assert!(!ids.contains(&JAMBALA_CD32));
        assert!(!ids.iter().any(|id| id.starts_with("16127/")));
        assert_eq!(later.entries.len(), first.entries.len() - 2);
    }

    #[test]
    fn a_lost_connection_fails_the_whole_list() {
        let result = Amigaland::new().list(None, &Context::new("offline"));
        assert_eq!(result, Err(SourceError::Http(HttpError::Offline)));
    }

    #[test]
    fn a_cancelled_job_asks_nothing() {
        let ctx = Context {
            cancelled: true,
            ..Context::new("")
        };
        assert_eq!(
            Amigaland::new().list(None, &ctx),
            Err(SourceError::Http(HttpError::Stopped))
        );
        assert!(ctx.asked().is_empty());
    }

    #[test]
    fn details_add_screenshots_and_pictures() {
        let ctx = Context::new("");
        let source = Amigaland::new();
        let catalog = source.list(None, &ctx).unwrap();
        ctx.asked();
        let record = source
            .details(entry(&catalog, BLACK_VIPER_AGA), &ctx)
            .unwrap()
            .unwrap();
        assert_eq!(ctx.asked(), ["/posts/1545", "/media"]);
        let count = |kind: ImageKind| {
            record
                .images
                .iter()
                .filter(|(image, _)| *image == kind)
                .count()
        };
        assert_eq!(count(ImageKind::InGame), 9);
        assert_eq!(
            count(ImageKind::Other),
            2,
            "the side column without the cover"
        );
        assert!(record.cover.is_some());
        assert_eq!(
            record.languages,
            entry(&catalog, BLACK_VIPER_AGA).record.languages
        );
    }

    #[test]
    fn files_are_resolved_with_their_sizes() {
        let ctx = Context::new("");
        let source = Amigaland::new();
        let catalog = source.list(None, &ctx).unwrap();
        let files = source.files(entry(&catalog, KINGS_QUEST), &ctx).unwrap();
        let sizes: Vec<Option<u64>> = files.iter().map(|file| file.size).collect();
        assert_eq!(sizes, [Some(367_494), Some(396_790)]);
        let files = source
            .files(entry(&catalog, BLACK_VIPER_AGA), &ctx)
            .unwrap();
        assert_eq!(files[0].size, Some(3_295_777));
        assert_eq!(
            source.files(entry(&catalog, "1545/Black_Viper.zip"), &ctx),
            Err(SourceError::Gone),
            "the server has no such file"
        );
    }

    #[test]
    fn vanished_entries_are_gone() {
        let source = Amigaland::new();
        let catalog = source.list(None, &Context::new("")).unwrap();
        let later = Context::new("later");
        assert_eq!(
            source.files(entry(&catalog, KINGS_QUEST), &later),
            Err(SourceError::Gone),
            "the post was deleted"
        );
        assert_eq!(
            source.files(entry(&catalog, JAMBALA_CD32), &later),
            Err(SourceError::Gone),
            "the download was removed"
        );
        assert_eq!(
            source.details(entry(&catalog, KINGS_QUEST), &later),
            Err(SourceError::Gone)
        );
        assert!(
            source
                .files(entry(&catalog, "21877/jambala.zip"), &later)
                .is_err_and(|error| error != SourceError::Gone),
            "the post is there; its file was not recorded"
        );
    }

    #[test]
    fn configuration_lines_name_machines() {
        let profile = |line: &str| Post::profile(line);
        assert_eq!(
            profile("WinUAE – Config : A500-1.3"),
            Some(MachineProfile::A500)
        );
        assert_eq!(
            profile("mind. WinUAE – Config : A500-2.0"),
            Some(MachineProfile::A500Plus)
        );
        assert_eq!(
            profile("ECS: WinUAE – Config : A2000-2.0 (+HD)"),
            Some(MachineProfile::A500Plus)
        );
        assert_eq!(
            profile("AGA: WinUAE – Config : A1200 – 3.1"),
            Some(MachineProfile::A1200)
        );
        assert_eq!(
            profile("WinUAE – Config : A1200-3.1 mit 68060 CPU!"),
            Some(MachineProfile::A1200Fast)
        );
        assert_eq!(
            profile("CD 32:\u{a0}WinUAE – Config : A1200-3.1 + CD oder Akiko"),
            Some(MachineProfile::Cd32)
        );
        assert_eq!(
            profile("WinUAE – Config : A500-1.3 – CDTV"),
            Some(MachineProfile::Cdtv)
        );
        assert_eq!(profile("ECS:"), None);
    }

    #[test]
    fn labels_name_systems_languages_and_roles() {
        let hints = Hints::of(" (CD 32 - 260 MB)");
        assert_eq!(hints.system, Some(System::Cd32));
        assert_eq!(
            Hints::of("AGA - deutsch CD-Version (19 MB)").system,
            Some(System::Cd),
            "the CD wins over its chipset"
        );
        assert_eq!(Hints::of(" ECS, 2,2 MB").system, Some(System::Classic));
        assert_eq!(Hints::of("Oldtimer CD (10 MB)").system, Some(System::Cd));
        assert_eq!(
            Hints::of("Make CD").system,
            None,
            "a name, not a CD version"
        );
        let languages = Hints::of("englisch / französisch flag_de Italienisch").languages;
        assert_eq!(
            languages,
            [
                Language(*b"en"),
                Language(*b"fr"),
                Language(*b"de"),
                Language(*b"it")
            ]
        );
        assert_eq!(Role::of("Data Disk / Handbücher"), Role::Manual);
        assert_eq!(Role::of("Datadisk"), Role::Extra);
        assert_eq!(Role::of("Kick Off - Extra Time (Add-On)"), Role::Extra);
        assert_eq!(Role::of("The Promised Lands (Data Disc)"), Role::Extra);
        assert_eq!(Role::of(" (AGA)"), Role::Game);
    }

    #[test]
    fn logo_file_names_give_company_names() {
        let company = |file: &str| {
            Post::company(&format!(
                "https://amigaland.de/wp-content/uploads/2023/01/{file}"
            ))
        };
        assert_eq!(
            company("39642-kingsoft-gmbh.png").as_deref(),
            Some("Kingsoft GmbH")
        );
        assert_eq!(
            company("250px-Sierra-Entertainment-Logo.svg_.png").as_deref(),
            Some("Sierra Entertainment")
        );
        assert_eq!(company("151Thalion.png").as_deref(), Some("Thalion"));
        assert_eq!(
            company("team17-e1689459498876.webp").as_deref(),
            Some("Team17")
        );
        assert_eq!(
            company("310834-bitmap_brothers_logo_large100.png").as_deref(),
            Some("Bitmap Brothers")
        );
        assert_eq!(company("719793.png"), None);
        assert_eq!(company("270aced4-bc75-11ed-bde2-02420a000179.webp"), None);
        assert_eq!(
            company("223502-elvira-amiga-screenshot-horrorsoft-logo.png"),
            None
        );
    }

    #[test]
    fn genre_tabs_give_labels_and_year() {
        assert_eq!(
            Post::genres("Formel 1 – Simulation, 1992"),
            (
                vec!["Formel 1".to_string(), "Simulation".to_string()],
                Some(Year(1992))
            )
        );
        assert_eq!(
            Post::genres("Adventure, 1989, CDTV-Version: 1992"),
            (vec!["Adventure".to_string()], Some(Year(1989)))
        );
        assert_eq!(
            Post::genres("Midi-Programm"),
            (vec!["Midi-Programm".to_string()], None)
        );
    }

    #[test]
    fn text_utilities() {
        assert_eq!(
            decode("King&#8217;s &amp; &#x41;&bogus; &"),
            "King’s & A&bogus; &"
        );
        let shortcode = "image=&#8220;24952&#8243; onclick=&#8220;custom_link&#8220; link=&#8220;https://x/a.zip&#8220;";
        assert_eq!(
            attribute(shortcode, "link").as_deref(),
            Some("https://x/a.zip")
        );
        assert_eq!(
            attribute(r#"class="x" href="https://x/?a=1&amp;b=2""#, "href").as_deref(),
            Some("https://x/?a=1&b=2")
        );
        assert_eq!(
            unescape("Beneath%20a%20Steel%20Sky%5B!%5D.zip"),
            "Beneath a Steel Sky[!].zip"
        );
        assert_eq!(timestamp("1970-01-02T00:00:01"), Some(Timestamp(86_401)));
        assert_eq!(timestamp("2026-13-01T00:00:00"), None);
        assert_eq!(
            Post::video("https://www.youtube.com/watch?v=KaTN6hNWsKQ&pp=ygUU").as_deref(),
            Some("https://www.youtube.com/watch?v=KaTN6hNWsKQ")
        );
        assert_eq!(
            Post::upload("http://www.amigaland.de/wp-content/uploads/2018/05/a.zip").as_deref(),
            Some("https://amigaland.de/wp-content/uploads/2018/05/a.zip")
        );
        assert_eq!(
            Post::upload("https://amiga-spiele.de/wp-content/uploads/2018/05/a.zip"),
            None
        );
        let pieces: Vec<Piece> =
            Pieces("a[cr CPY]<script>x[vc_tab]</script><BR/>[/vc_tab]ü").collect();
        assert_eq!(
            pieces,
            [
                Piece::Text("a"),
                Piece::Text("[cr CPY]"),
                Piece::Tag("br".into(), ""),
                Piece::Close("vc_tab"),
                Piece::Text("ü")
            ]
        );
    }
}
