//! The worker of the metadata service: one task that enriches the games it is sent, one after the
//! other, so each site is asked at most once a second. Per game: match, records, pictures, merge.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use arl_metadata::{
    Clues, GenreMapper, GenreTree, KnownGame, LocalCopy, LocalFiles, Matcher, MergePolicy,
    MergedMetadata, Merger, Provider, ProviderError, Providers, ReferenceIndex,
};
use arl_model::{
    CoverKind, DocumentKind, GameId, Image, ImageKind, ImageRef, KnownId, Language, MatchMethod,
    MatchState, Media, MetadataRecord, MetadataState, Players, ProviderId, Timestamp,
};
use arl_net::{Cancelled, HttpError, WorkContext};
use arl_store::db::metadata::{MatchChoice, StoredCandidate, StoredDetails};
use arl_store::pegasus::Group;

use super::pegasus::{CopyBlock, Entries, GroupBlock};
use crate::covers::{MediaPlace, Mode};
use crate::{JobFailure, Task, TaskContext};

/// What the worker uses for every game; replaced when the bulk data is refreshed.
pub(crate) struct Shared {
    pub providers: Arc<Providers>,
    pub index: Arc<ReferenceIndex>,
    pub tree: Arc<GenreTree>,
    pub genres: Arc<GenreMapper>,
    pub merger: Arc<Merger>,
}

impl Shared {
    /// Reads the bulk data of the providers and builds the reference index; for the `Cpu` lane.
    pub(crate) fn load(
        data: &Path,
        cache: &Path,
        whdboot: &[PathBuf],
        language: Language,
    ) -> Result<Shared, ProviderError> {
        let genres = fs::read_to_string(data.join("db").join("genres.json"))?;
        let tree = Arc::new(GenreTree::from_json(&genres)?);
        let providers = Arc::new(Providers::all(data, cache, whdboot, language));
        Ok(Shared::with(providers, tree))
    }

    pub(crate) fn with(providers: Arc<Providers>, tree: Arc<GenreTree>) -> Shared {
        let genres = Arc::new(GenreMapper::new(tree.clone()));
        Shared {
            index: Arc::new(ReferenceIndex::new(providers.references())),
            merger: Arc::new(Merger::new(genres.clone())),
            genres,
            providers,
            tree,
        }
    }

    /// Fetches the bulk data anew (one request each), then builds the index again.
    fn refresh(&self, ctx: &dyn WorkContext) -> Result<Shared, Cancelled> {
        for provider in self.providers.bulk() {
            match provider.refresh(ctx) {
                Ok(()) => {}
                Err(ProviderError::Cancelled) => return Err(Cancelled),
                Err(error) => log::warn!("{} is not refreshed: {error}", provider.id().0),
            }
        }
        Ok(Shared::with(self.providers.clone(), self.tree.clone()))
    }
}

/// What the main thread sends the worker.
pub(crate) enum Work {
    Setup(Arc<Shared>),
    Game(Box<Order>),
    /// Fetches the bulk data anew.
    Refresh,
}

/// One game to enrich, with what the database and the library know of it.
pub(crate) struct Order {
    pub game: GameId,
    pub mode: Mode,
    /// The game's state before; kept by a merge that restores nothing.
    pub state: MetadataState,
    pub choice: Option<MatchChoice>,
    /// The stored records of the game's key.
    pub records: Vec<MetadataRecord>,
    /// The copies, the one whose data counts most first.
    pub copies: Vec<CopyOrder>,
    pub place: MediaPlace,
    /// The folder of the pictures the game has now, when they are kept elsewhere.
    pub previous: Option<PathBuf>,
    pub language: Language,
    /// Providers the user switched off.
    pub off: Vec<ProviderId>,
    pub now: Timestamp,
    /// Games waiting after this one, for the progress.
    pub remaining: u64,
}

/// One copy of a game to enrich.
pub(crate) struct CopyOrder {
    pub clues: Clues,
    pub media: Media,
    /// A local copy: its Pegasus block and the pictures and texts found with it, as files.
    pub local: Option<LocalOrder>,
}

pub(crate) struct LocalOrder {
    pub block: CopyBlock,
    pub images: Vec<(CoverKind, PathBuf)>,
    pub texts: Vec<(DocumentKind, PathBuf)>,
}

/// What enriching a game gave.
pub(crate) struct Enriched {
    pub game: GameId,
    pub state: MetadataState,
    pub matched: MatchState,
    pub choice: Option<MatchChoice>,
    pub known: Option<KnownGame>,
    pub records: Vec<MetadataRecord>,
    pub merged: MergedMetadata,
    pub cover: Option<(PathBuf, CoverKind)>,
    pub details: StoredDetails,
    pub entries: Entries,
}

/// What the worker sends back.
pub(crate) enum Update {
    Enriched(Box<Enriched>),
    Index(Arc<ReferenceIndex>),
}

/// The task: waits for work until the main thread drops its sender.
pub(crate) struct Enricher(pub Receiver<Work>);

impl Task for Enricher {
    type Update = Update;
    type Done = ();

    fn run(self: Box<Self>, ctx: &TaskContext<Update>) {
        let work = self.0;
        let (mut shared, mut done) = (None, 0);
        loop {
            if ctx.checkpoint().is_err() {
                return;
            }
            match work.recv_timeout(Duration::from_millis(20)) {
                Ok(Work::Setup(setup)) => shared = Some(setup),
                Ok(Work::Refresh) => {
                    let Some(current) = &shared else { continue };
                    let Ok(refreshed) = current.refresh(ctx) else {
                        return;
                    };
                    ctx.send(Update::Index(refreshed.index.clone()));
                    shared = Some(Arc::new(refreshed));
                }
                Ok(Work::Game(order)) => {
                    let Some(current) = &shared else { continue };
                    ctx.progress(done, Some(done + order.remaining + 1));
                    let Ok(enriched) = current.enrich(*order, ctx) else {
                        return;
                    };
                    ctx.send(Update::Enriched(Box::new(enriched)));
                    done += 1;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn failure(_done: &()) -> Option<JobFailure> {
        None
    }
}

impl Shared {
    /// The pictures of a game that are kept, beside the cover.
    const PICTURES: usize = 6;

    pub(crate) fn enrich(
        &self,
        order: Order,
        ctx: &dyn WorkContext,
    ) -> Result<Enriched, Cancelled> {
        let blocks: Vec<Option<Group>> = order
            .copies
            .iter()
            .map(|copy| copy.local.as_ref().and_then(|local| local.block.read()))
            .collect();
        let choice = order
            .choice
            .clone()
            .or_else(|| blocks.iter().flatten().find_map(Entries::choice));
        // Fetched before (the database was lost, or the stick is new here): only the local data.
        let restored = match order.mode {
            Mode::Fetch => blocks.iter().flatten().find_map(Group::fetched),
            Mode::Local | Mode::Merge | Mode::Refetch => None,
        };
        let mode = match restored {
            Some(_) => Mode::Merge,
            None => order.mode,
        };

        let (matched, candidates) = match &choice {
            Some(MatchChoice::Game(known)) => (
                MatchState::Sure {
                    known: known.clone(),
                    method: MatchMethod::User,
                    score: 1.0,
                },
                Vec::new(),
            ),
            Some(MatchChoice::NoneOfThese) => (MatchState::Unknown, Vec::new()),
            None => self.matches(&order.copies),
        };
        let known = match &matched {
            MatchState::Sure { known, .. } => {
                Some(self.index.get(known).cloned().unwrap_or_else(|| KnownGame {
                    id: known.clone(),
                    ids: vec![known.clone()],
                    title: String::new(),
                    year: None,
                    publisher: None,
                }))
            }
            MatchState::Unsure | MatchState::Unknown => None,
        };

        let online: Vec<Arc<dyn Provider>> = self.providers.online().into();
        let is_online = |id: &ProviderId| online.iter().any(|provider| provider.id() == *id);
        let user = ProviderId(MergePolicy::USER.into());
        // Records from data in memory are made anew: they cost no request and follow the bulk data.
        let mut records: Vec<MetadataRecord> = order
            .records
            .into_iter()
            .filter(|record| match mode {
                Mode::Refetch => record.provider == user,
                Mode::Fetch | Mode::Local | Mode::Merge => {
                    record.provider == user || is_online(&record.provider)
                }
            })
            .collect();
        if !records.iter().any(|record| record.provider == user)
            && let Some(genre) = blocks
                .iter()
                .flatten()
                .find_map(|block| block.text("x-arl-genre"))
        {
            let mut record = MetadataRecord::new(user.clone(), order.now);
            record.genre_labels =
                vec![GenreMapper::label(&arl_model::GenreId(genre.trim().into()))];
            records.push(record);
        }

        let clues = order.copies.first().map(|copy| copy.clues.clone());
        let clues = clues.unwrap_or_else(|| Clues {
            name: Default::default(),
            format: arl_model::Format::Floppy,
            slaves: Vec::new(),
            hashes: Vec::new(),
            embedded_ids: Vec::new(),
        });
        let first_local = order.copies.iter().zip(&blocks).find_map(|(copy, block)| {
            copy.local
                .as_ref()
                .map(|local| (copy, local, block.as_ref()))
        });
        let mut failed = false;
        let mut ask = |provider: &dyn Provider, records: &mut Vec<MetadataRecord>| {
            match provider.record(known.as_ref(), &clues, ctx) {
                Ok(Some(record)) => records.push(record),
                Ok(None) => {}
                Err(ProviderError::Cancelled) => return Err(Cancelled),
                Err(error) => {
                    log::info!("{} has no record now: {error}", provider.id().0);
                    failed = true;
                }
            }
            Ok(())
        };
        if let Some((copy, local, block)) = first_local {
            let block = block.map(GroupBlock);
            let local = LocalFiles::new(
                &LocalCopy {
                    media: &copy.media,
                    pegasus: block
                        .as_ref()
                        .map(|block| block as &dyn arl_metadata::PegasusBlock),
                    folder: &local.block.folder,
                    images: &local.images,
                    texts: &local.texts,
                },
                order.now,
            );
            ask(&local, &mut records)?;
        }
        for provider in self.providers.offline() {
            if !order.off.contains(&provider.id()) {
                ask(provider.as_ref(), &mut records)?;
            }
        }
        if mode != Mode::Merge {
            for provider in &online {
                let id = provider.id();
                let stored = records.iter().any(|record| record.provider == id);
                if !stored && !order.off.contains(&id) {
                    ask(provider.as_ref(), &mut records)?;
                }
            }
        }
        // Errors of providers that answer from memory are no reason to ask again.
        let failed = failed && mode != Mode::Merge;

        let merged = self
            .merger
            .merge(&records, &MergePolicy::standard(order.language));

        let mut pictures = Pictures {
            providers: &self.providers,
            records: &records,
            place: &order.place,
            previous: order.previous.as_deref(),
            mode,
            failed,
            written: Vec::new(),
        };
        let mut cover = match &merged.cover {
            Some(cover) => pictures
                .get(&cover.value, None, 0, ctx)?
                .map(|path| (path, CoverKind::BoxFront)),
            None => None,
        };
        let mut images: Vec<(ImageKind, PathBuf)> = Vec::new();
        for (kind, reference) in merged.images.iter().take(Shared::PICTURES) {
            let number = images.iter().filter(|(other, _)| other == kind).count();
            if let Some(path) = pictures.get(reference, Some(*kind), number, ctx)? {
                images.push((*kind, path));
            }
        }
        if cover.is_none() {
            cover = images
                .iter()
                .find(|(kind, _)| matches!(kind, ImageKind::TitleScreen | ImageKind::InGame))
                .map(|(_, path)| (path.clone(), CoverKind::Screenshot));
        }
        let failed = pictures.failed;

        let state = match (mode, restored) {
            (Mode::Merge, Some(_)) => MetadataState::Done,
            (Mode::Merge, None) => order.state,
            _ if failed => MetadataState::Failed,
            _ => MetadataState::Done,
        };
        let details = self.details(&merged, &images, &candidates);
        let mut entries = self.entries(&merged, &records, &cover, &images, &order.place);
        entries.written = (pictures.written.iter())
            .filter_map(|path| order.place.asset(path))
            .collect();
        entries
            .texts
            .push(("x-arl-match", Entries::matched(&matched, choice.as_ref())));
        for id in known.iter().flat_map(|known| &known.ids) {
            if !entries.ids.contains(id) {
                entries.ids.push(id.clone());
            }
        }
        // A merge keeps the date of the fetch it merges; a block without one gets today's.
        entries.fetched = (state == MetadataState::Done)
            .then(|| (restored.unwrap_or(order.now), mode == Mode::Merge));
        Ok(Enriched {
            game: order.game,
            state,
            matched,
            choice,
            known,
            records,
            merged,
            cover,
            details,
            entries,
        })
    }

    /// The first sure match of a copy, else the candidates of all copies.
    fn matches(&self, copies: &[CopyOrder]) -> (MatchState, Vec<KnownId>) {
        let matcher = Matcher::new(self.index.clone());
        let mut candidates: Vec<KnownId> = Vec::new();
        for copy in copies {
            let (state, found) = matcher.matches(&copy.clues);
            if let MatchState::Sure { .. } = state {
                return (state, Vec::new());
            }
            for id in found {
                if !candidates.contains(&id) {
                    candidates.push(id);
                }
            }
        }
        candidates.truncate(Matcher::CANDIDATES);
        let state = match candidates.is_empty() {
            true => MatchState::Unknown,
            false => MatchState::Unsure,
        };
        (state, candidates)
    }

    fn details(
        &self,
        merged: &MergedMetadata,
        images: &[(ImageKind, PathBuf)],
        candidates: &[KnownId],
    ) -> StoredDetails {
        StoredDetails {
            description: merged.description.clone(),
            control_text: merged
                .instructions
                .as_ref()
                .map(|text| text.value.text.clone()),
            controls: merged.controls.clone(),
            images: images
                .iter()
                .map(|(kind, path)| Image {
                    path: path.as_path().into(),
                    // Unknown until the picture is decoded.
                    width: 0,
                    height: 0,
                    kind: *kind,
                })
                .collect(),
            videos: merged.videos.clone(),
            documents: merged.documents.clone(),
            reviews: merged.reviews.clone(),
            ratings: merged.ratings.clone(),
            links: merged.links.clone(),
            credits: merged
                .providers
                .iter()
                .filter_map(|provider| self.providers.credit(provider))
                .collect(),
            candidates: candidates
                .iter()
                .filter_map(|id| self.index.get(id))
                .map(|known| StoredCandidate {
                    known: known.id.clone(),
                    title: known.title.clone(),
                    year: known.year,
                    publisher: known.publisher.clone(),
                })
                .collect(),
        }
    }

    /// The Pegasus entries of the merged metadata and the pictures.
    fn entries(
        &self,
        merged: &MergedMetadata,
        records: &[MetadataRecord],
        cover: &Option<(PathBuf, CoverKind)>,
        images: &[(ImageKind, PathBuf)],
        place: &MediaPlace,
    ) -> Entries {
        let mut texts: Vec<(&'static str, String)> = Vec::new();
        let mut text = |key, value: Option<String>| {
            if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
                texts.push((key, value));
            }
        };
        text(
            "game",
            merged.title.as_ref().map(|title| title.value.clone()),
        );
        text(
            "developer",
            merged.developer.as_ref().map(|name| name.value.clone()),
        );
        text(
            "publisher",
            merged.publisher.as_ref().map(|name| name.value.clone()),
        );
        text(
            "players",
            merged.players.as_ref().map(|players| {
                match players.value {
                    Players::One => "1",
                    Players::TwoTogether | Players::TwoInTurns => "1-2",
                    Players::ThreeOrMore => "1-4",
                }
                .to_string()
            }),
        );
        text(
            "release",
            merged.date.as_ref().map(|date| {
                let date = date.value;
                match (date.month, date.day) {
                    (Some(month), Some(day)) => format!("{}-{month:02}-{day:02}", date.year.0),
                    (Some(month), None) => format!("{}-{month:02}", date.year.0),
                    _ => date.year.0.to_string(),
                }
            }),
        );
        text(
            "genre",
            merged
                .genre
                .as_ref()
                .map(|genre| self.tree.name_key(genre).to_string()),
        );
        text(
            "description",
            merged
                .description
                .as_ref()
                .map(|text| text.value.text.clone()),
        );
        text(
            "x-arl-controls",
            merged
                .instructions
                .as_ref()
                .map(|text| text.value.text.clone()),
        );
        // The user's genre stays with the game; other genres come back with their providers.
        let user = records
            .iter()
            .filter(|record| &*record.provider.0 == MergePolicy::USER)
            .flat_map(|record| &record.genre_labels)
            .find_map(|label| label.strip_prefix("genre:"));
        // Empty when the user took the choice back: the entry goes.
        texts.push(("x-arl-genre", user.unwrap_or_default().to_string()));

        let asset = |path: &PathBuf| place.asset(path);
        let mut assets: Vec<(&'static str, Vec<String>)> = vec![(
            "assets.box_front",
            cover
                .iter()
                .filter(|(_, kind)| *kind == CoverKind::BoxFront)
                .filter_map(|(path, _)| asset(path))
                .collect(),
        )];
        for (key, kind) in [
            ("assets.titlescreen", ImageKind::TitleScreen),
            ("assets.screenshot", ImageKind::InGame),
            ("assets.box_back", ImageKind::BoxBack),
        ] {
            let paths = images
                .iter()
                .filter(|(other, _)| *other == kind)
                .filter_map(|(_, path)| asset(path));
            assets.push((key, paths.collect()));
        }
        assets.retain(|(_, paths)| !paths.is_empty());
        Entries {
            texts,
            ids: merged.ids.clone(),
            assets,
            fetched: None,
            written: Vec::new(),
        }
    }
}

/// Fetches the pictures of one game into its media place.
struct Pictures<'a> {
    providers: &'a Providers,
    records: &'a [MetadataRecord],
    place: &'a MediaPlace,
    previous: Option<&'a Path>,
    mode: Mode,
    /// A picture could not be fetched for a reason that may pass.
    failed: bool,
    /// The pictures fetched or copied into the media place.
    written: Vec<PathBuf>,
}

impl Pictures<'_> {
    /// A local picture as it is; a remote one from the media place (or the previous place), else
    /// fetched there by the provider that named it unless the mode asks no site.
    fn get(
        &mut self,
        reference: &ImageRef,
        kind: Option<ImageKind>,
        number: usize,
        ctx: &dyn WorkContext,
    ) -> Result<Option<PathBuf>, Cancelled> {
        let address = match reference {
            ImageRef::File(path) => return Ok(path.is_file().then(|| path.clone())),
            ImageRef::Remote(address) => address,
        };
        let file = self.place.file(kind, number, Pictures::extension(address));
        if self.mode != Mode::Refetch
            && let Some((found, copied)) = self.place.existing(&file, self.previous)
        {
            if copied {
                self.written.push(found.clone());
            }
            return Ok(Some(found));
        }
        if self.mode == Mode::Merge {
            return Ok(None);
        }
        let named = |record: &&MetadataRecord| {
            record.cover.as_ref() == Some(reference)
                || record.images.iter().any(|(_, image)| image == reference)
        };
        let provider = self
            .records
            .iter()
            .find(named)
            .and_then(|record| {
                let all = self
                    .providers
                    .offline()
                    .into_iter()
                    .chain(self.providers.online());
                all.into_iter()
                    .find(|provider| provider.id() == record.provider)
            })
            .unwrap_or_else(|| self.providers.libretro.clone());
        let part = file.with_extension("part");
        let fetched = fs::create_dir_all(&self.place.folder)
            .map_err(ProviderError::from)
            .and_then(|()| provider.image(reference, &part, ctx))
            .and_then(|()| fs::rename(&part, &file).map_err(ProviderError::from));
        match fetched {
            Ok(()) => {
                self.written.push(file.clone());
                Ok(Some(file))
            }
            Err(ProviderError::Cancelled) => {
                let _ = fs::remove_file(&part);
                Err(Cancelled)
            }
            Err(error) => {
                let _ = fs::remove_file(&part);
                // A picture that is gone stays gone; others are asked for again.
                let gone = matches!(error, ProviderError::Http(HttpError::Status(404 | 410)));
                self.failed |= !gone;
                log::info!("{address} is not fetched: {error}");
                Ok(None)
            }
        }
    }

    /// The picture's extension by its address; PNG when it names none.
    fn extension(address: &str) -> &'static str {
        let path = address.split(['?', '#']).next().unwrap_or_default();
        let name = path.rsplit('/').next().unwrap_or_default();
        let extension = name.rsplit_once('.').map(|(_, extension)| extension);
        match extension.map(str::to_ascii_lowercase).as_deref() {
            Some("jpg" | "jpeg") => "jpg",
            Some("gif") => "gif",
            Some("webp") => "webp",
            Some("iff" | "ilbm" | "lbm") => "iff",
            _ => "png",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_by_address() {
        assert_eq!(Pictures::extension("https://x.org/a/Box.JPG?size=2"), "jpg");
        assert_eq!(Pictures::extension("https://x.org/a/thumb"), "png");
    }
}
