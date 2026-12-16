//! The metadata service: identifies games, fetches and merges their metadata once (again only when
//! the user asks), keeps it in the database and in the Pegasus files and `media/` folders beside the
//! copies, fills `Details`, and hashes the files of local copies.
//!
//! Main thread: the queue (visible rows first), the orders and the results. Worker: one task on its
//! own network lane enriches one game after the other (`enrich`); hashes are taken per source on
//! its disk lane (`hash`). The stick is the durable store: a game whose Pegasus block says it was
//! fetched is merged from local data only, so a lost database costs no requests.

mod enrich;
mod hash;
mod pegasus;
#[cfg(test)]
mod tests;

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::vec;

use arl_metadata::{Clues, GenreMapper, Mapping, MergePolicy};
use arl_model::{
    Candidate, Cover, CoverFetch, Details, DetailsState, DocumentKind, Entry, FileRef, Format,
    Game, GameId, GameKey, GameRow, GenreId, Hashes, Kind, KnownId, LibraryView, MatchMethod,
    MatchState, Media, MetadataRecord, MetadataState, OnlineKey, ProviderId, SettingOrigin, Source,
    SourceChange, SourceId, SourceKind, Timestamp, Variant, VariantId,
};
use arl_observable::{List, ListChange, ListExt, Observable, TurnKey};
use arl_store::db::metadata::{FoundMedia, MatchChoice, StoredDetails};

use self::enrich::{CopyOrder, Enriched, Enricher, LocalOrder, Order, Shared, Update, Work};
use self::hash::{HashOrder, HashTask, Hashed};
use self::pegasus::{CopyBlock, Entries};
use crate::covers::{MediaPlace, Mode, Queue};
use crate::jobs::task::Call;
use crate::{Context, Job, JobEnd, JobKind, JobSpec, JobSubject, Lane, Priority};

/// Identifies games and fetches, merges and stores their metadata.
pub struct Metadata {
    ctx: Context,
    /// Providers, reference index and merger, once loaded.
    shared: RefCell<Option<Arc<Shared>>>,
    loading: Cell<bool>,
    queue: RefCell<Queue>,
    worker: RefCell<Option<Worker>>,
    /// The game whose order is prepared or enriched now.
    busy: Cell<Option<GameId>>,
    details: RefCell<HashMap<GameId, Weak<Details>>>,
    unsure: OnceCell<Rc<dyn List<Rc<Game>>>>,
    /// Copies whose files wait to be hashed or are being hashed; their games wait for them.
    hashing: RefCell<HashSet<VariantId>>,
    /// Copies to hash per source, not handed to a job yet.
    to_hash: RefCell<HashMap<SourceId, Vec<VariantId>>>,
    /// Who waits for which copies to be hashed (`hash`).
    hash_waits: RefCell<Vec<HashWait>>,
    /// Online sources whose entries the catalog reads again.
    catalogs: RefCell<Vec<OnlineKey>>,
    this: Weak<Metadata>,
}

/// Copies still to be hashed, and what runs when they are.
type HashWait = (Vec<VariantId>, Box<dyn FnOnce()>);

/// The running enrichment job and the way to send it work.
struct Worker {
    job: Rc<Job>,
    send: Sender<Work>,
}

impl Metadata {
    pub fn new(ctx: &Context) -> Rc<Metadata> {
        Rc::new_cyclic(|this| Metadata {
            ctx: ctx.clone(),
            shared: RefCell::new(None),
            loading: Cell::new(false),
            queue: RefCell::new(Queue::default()),
            worker: RefCell::new(None),
            busy: Cell::new(None),
            details: RefCell::new(HashMap::new()),
            unsure: OnceCell::new(),
            hashing: RefCell::new(HashSet::new()),
            to_hash: RefCell::new(HashMap::new()),
            hash_waits: RefCell::new(Vec::new()),
            catalogs: RefCell::new(Vec::new()),
            this: this.clone(),
        })
    }

    /// Starts the service once the database is open: reads the bulk data and builds the reference
    /// index in the background (`then` runs when that is done), follows the library from now on,
    /// queues the games that were never enriched (if the setting asks for it) and hashes copies.
    pub fn load(&self, then: impl FnOnce() + 'static) {
        if self.loading.replace(true) {
            return then();
        }
        let environment = &self.ctx.environment;
        let (data, cache) = (
            environment.install.data.clone(),
            environment.paths.cache.clone(),
        );
        // The user's WHDBooter folder (kept current by Amiberry) before the bundled one.
        let whdboot = vec![
            environment.paths.data.join("amiberry").join("whdboot"),
            environment.install.root.join("emulator").join("whdboot"),
        ];
        let language = self.ctx.settings.system.language.value().get();
        let this = self.this.clone();
        self.ctx.jobs.start(
            JobSpec::internal(Lane::Cpu),
            Call(move || Shared::load(&data, &cache, &whdboot, language)),
            |()| {},
            move |end| {
                if let Some(metadata) = this.upgrade() {
                    match end {
                        JobEnd::Done(Ok(shared)) => metadata.set_shared(Arc::new(shared)),
                        JobEnd::Done(Err(error)) => log::error!("no metadata providers: {error}"),
                        JobEnd::Panicked(message) => {
                            log::error!("no metadata providers: {message}")
                        }
                        JobEnd::Cancelled => {}
                    }
                }
                then();
            },
        );
        self.watch();
    }

    /// Returns at once and fills the object when the database answers and whenever a fetch brings more.
    pub fn details(&self, game: &Rc<Game>) -> Rc<Details> {
        let id = *game.id();
        if let Some(details) = self.details.borrow().get(&id).and_then(Weak::upgrade) {
            return details;
        }
        let details = Details::new(id);
        let mut all = self.details.borrow_mut();
        all.retain(|_, details| details.strong_count() > 0);
        all.insert(id, Rc::downgrade(&details));
        let weak = Rc::downgrade(&details);
        self.ctx.db.read(
            move |db| db.details(id),
            move |stored| {
                if let Some(details) = weak.upgrade() {
                    let stored = stored.unwrap_or_else(|error| {
                        log::warn!("the details of game {} cannot be read: {error}", id.0);
                        None
                    });
                    Metadata::fill(&details, stored.unwrap_or_default());
                }
            },
        );
        details
    }

    /// Puts the covers of these games first; drops waiting requests of games that left.
    pub fn want_covers(&self, games: &[Rc<Game>]) {
        let ids = games.iter().map(|game| *game.id()).collect();
        self.queue.borrow_mut().want(ids);
        self.kick_later();
    }

    /// The games a refetch would cover, and the requests and seconds it would take: about one
    /// request a second, as the sites are asked one after the other.
    pub fn estimate(&self, scope: &Scope) -> RefetchEstimate {
        let games = self.games(scope);
        // An article, a cover, and the install page of a WHDLoad copy.
        let requests: u32 = games
            .iter()
            .map(|game| {
                let whdload = game.formats().contains(&Format::Whdload);
                2 + u32::from(whdload)
            })
            .sum();
        // The bulk data: AmigaVision, Wikidata, three file lists of libretro.
        let requests = requests + if matches!(scope, Scope::All) { 5 } else { 0 };
        RefetchEstimate {
            games: games.len() as u32,
            requests,
            seconds: requests,
        }
    }

    /// Fetches the metadata of the games again; for all games the bulk data too.
    pub fn refetch(&self, scope: Scope) -> Rc<Job> {
        let job = self.worker();
        if matches!(scope, Scope::All)
            && let Some(worker) = self.worker.borrow().as_ref()
        {
            let _ = worker.send.send(Work::Refresh);
        }
        for game in self.games(&scope) {
            self.enqueue(&game, Mode::Refetch);
        }
        job
    }

    /// Games whose match is unsure.
    pub fn unsure(&self) -> Rc<dyn List<Rc<Game>>> {
        self.unsure
            .get_or_init(|| {
                self.ctx
                    .library
                    .games()
                    .filtered(|game| game.match_state() == MatchState::Unsure)
            })
            .clone()
    }

    /// Games of the reference index whose title contains the text.
    pub fn candidates_for(
        &self,
        game: &Rc<Game>,
        text: &str,
        then: impl FnOnce(Vec<Candidate>) + 'static,
    ) {
        const MOST: usize = 20;
        let Some(shared) = self.shared.borrow().clone() else {
            return then(Vec::new());
        };
        // Without words, the games like the game's own title.
        let text = match text.trim() {
            "" => game.title().to_string(),
            text => text.to_string(),
        };
        self.ctx.jobs.start(
            JobSpec {
                priority: Priority::Interactive,
                ..JobSpec::internal(Lane::Cpu)
            },
            Call(move || {
                let found = shared.index.search(&text);
                found
                    .into_iter()
                    .take(MOST)
                    .map(|known| {
                        (
                            known.id.clone(),
                            known.title.clone(),
                            known.year,
                            known.publisher.clone(),
                        )
                    })
                    .collect::<Vec<_>>()
            }),
            |()| {},
            move |end| {
                let found = match end {
                    JobEnd::Done(found) => found,
                    JobEnd::Cancelled | JobEnd::Panicked(_) => Vec::new(),
                };
                then(
                    found
                        .into_iter()
                        .map(|(known, title, year, publisher)| Candidate {
                            known,
                            title: title.into(),
                            year,
                            publisher: publisher.map(Into::into),
                            cover: Cover::default(),
                        })
                        .collect(),
                )
            },
        );
    }

    /// The user's match; never overwritten. The game's metadata is fetched for that match.
    pub fn choose(&self, game: &Rc<Game>, known: &KnownId) {
        let choice = MatchChoice::Game(known.clone());
        self.set_choice(game, choice);
        game.set_match_state(MatchState::Sure {
            known: known.clone(),
            method: MatchMethod::User,
            score: 1.0,
        });
        self.queue.borrow_mut().remove(*game.id());
        self.enqueue(game, Mode::Refetch);
        self.want_first(game);
    }

    /// The user says the game is none of the candidates; it is no longer unsure.
    pub fn none_of_these(&self, game: &Rc<Game>) {
        self.set_choice(game, MatchChoice::NoneOfThese);
        game.set_match_state(MatchState::Unknown);
        if let Some(details) = self.details.borrow().get(game.id()).and_then(Weak::upgrade) {
            details.candidates().replace_all(Vec::new());
        }
        self.enqueue(game, Mode::Merge);
    }

    /// The user's genre for the game, kept as the user's record (`GenreMapper::label`); none takes
    /// it back.
    pub fn set_genre(&self, game: &Rc<Game>, genre: Option<GenreId>) {
        let mut record = MetadataRecord::new(
            ProviderId(MergePolicy::USER.into()),
            Timestamp(self.ctx.environment.clock.now()),
        );
        record.genre_labels = genre.iter().map(GenreMapper::label).collect();
        let key = game.key();
        self.ctx.db.write(move |db| db.set_record(&key, &record));
        self.enqueue(game, Mode::Merge);
        self.want_first(game);
    }

    /// Computes the checksums of the game's copies that lack them, first in line; `then` runs
    /// when they are stored. The launcher waits for it before a game's first start, as a game may
    /// write to its disk images.
    pub fn hash(&self, game: &Rc<Game>, then: impl FnOnce() + 'static) {
        let missing: Vec<Rc<Variant>> = game
            .variants()
            .snapshot()
            .into_iter()
            .filter(|variant| self.hashable(variant))
            .collect();
        if missing.is_empty() {
            return then();
        }
        let ids: Vec<VariantId> = missing.iter().map(|variant| *variant.id()).collect();
        self.hash_waits.borrow_mut().push((ids, Box::new(then)));
        // Each copy gets a job of its own, also one that a background job holds: that one may
        // wait for a scan of its drive.
        let mut per_source: HashMap<SourceId, Vec<VariantId>> = HashMap::new();
        for variant in missing {
            let id = *variant.id();
            if let Some(queued) = self.to_hash.borrow_mut().get_mut(variant.source()) {
                queued.retain(|other| *other != id);
            }
            self.hashing.borrow_mut().insert(id);
            per_source
                .entry(variant.source().clone())
                .or_default()
                .push(id);
        }
        for (source, ids) in per_source {
            self.start_hashing(source, ids, Priority::Interactive);
        }
    }

    fn want_first(&self, game: &Rc<Game>) {
        self.queue.borrow_mut().want(vec![*game.id()]);
        self.kick_later();
    }

    /// The games of a scope.
    fn games(&self, scope: &Scope) -> Vec<Rc<Game>> {
        match scope {
            Scope::Game(game) => vec![game.clone()],
            Scope::All => self.ctx.library.games().snapshot(),
            Scope::View(view) => {
                let mut games: Vec<Rc<Game>> = Vec::new();
                for entry in view.entries().snapshot() {
                    if let Entry::Game(game) | Entry::Copy(game, _) = entry
                        && !games.contains(&game)
                    {
                        games.push(game);
                    }
                }
                games
            }
        }
    }

    fn set_shared(&self, shared: Arc<Shared>) {
        *self.shared.borrow_mut() = Some(shared.clone());
        if let Some(worker) = self.worker.borrow().as_ref() {
            let _ = worker.send.send(Work::Setup(shared));
        }
        self.catalogs
            .borrow_mut()
            .extend(
                self.ctx
                    .library
                    .sources()
                    .snapshot()
                    .iter()
                    .filter_map(|source| match source.id() {
                        SourceId::Online(key) => Some(key.clone()),
                        _ => None,
                    }),
            );
        self.kick_later();
    }

    /// Follows the library: new games are queued, new copies hashed, online lists read into the
    /// catalog.
    fn watch(&self) {
        let library = &self.ctx.library;
        let this = self.this.clone();
        library.games().changed().attach(move |change| {
            if let (ListChange::Inserted { item, .. }, Some(metadata)) = (change, this.upgrade()) {
                metadata.arrived(item);
            }
        });
        self.arrive_part(library.games().snapshot().into_iter());
        let this = self.this.clone();
        library.sources().changed().attach(move |change| {
            if let (ListChange::Inserted { item, .. }, Some(metadata)) = (change, this.upgrade()) {
                metadata.follow(item);
            }
        });
        for source in library.sources().snapshot() {
            self.follow(&source);
        }
    }

    /// The games that were in the library at the start, as many as one pass of the main loop takes
    /// and the rest in later passes: thousands with the online lists.
    fn arrive_part(&self, mut games: vec::IntoIter<Rc<Game>>) {
        // Each costs about 15 µs on a desktop: queued, its state and cover change in 13 trees.
        const PART: usize = 100;
        let library = &self.ctx.library;
        for game in games.by_ref().take(PART) {
            // One that left meanwhile is not followed; one that came back arrived on its own.
            if library
                .game(*game.id())
                .is_some_and(|current| Rc::ptr_eq(&current, &game))
            {
                self.arrived(&game);
            }
        }
        if games.len() > 0 {
            let this = self.this.clone();
            self.ctx.jobs.later(move || {
                if let Some(metadata) = this.upgrade() {
                    metadata.arrive_part(games);
                }
            });
        }
    }

    /// Reads the entries of an online source into the catalog now and whenever its list changed.
    fn follow(&self, source: &Rc<Source>) {
        let SourceId::Online(key) = source.id().clone() else {
            return;
        };
        self.catalogs.borrow_mut().push(key.clone());
        self.kick_later();
        let this = self.this.clone();
        source.changed().attach(move |change| {
            if let (SourceChange::ListAge, Some(metadata)) = (change, this.upgrade()) {
                // At the end of the turn: the online service stores the list after this change.
                metadata.catalogs.borrow_mut().push(key.clone());
                metadata.kick_later();
            }
        });
    }

    fn arrived(&self, game: &Rc<Game>) {
        for variant in game.variants().snapshot() {
            self.copy_arrived(game, &variant);
        }
        let (this, weak) = (self.this.clone(), Rc::downgrade(game));
        game.variants().changed().attach(move |change| {
            if let (ListChange::Inserted { item, .. }, Some(metadata), Some(game)) =
                (change, this.upgrade(), weak.upgrade())
            {
                metadata.copy_arrived(&game, item);
            }
        });
        if game.metadata_state() == MetadataState::Done {
            return;
        }
        // Without fetching, what lies beside the copies still shows: covers, texts, the block.
        match self.ctx.settings.library.fetch_new.value().get() {
            true => self.enqueue(game, Mode::Fetch),
            false => self.enqueue(game, Mode::Local),
        }
    }

    /// Hashes a new local copy; a copy that comes to a game that is done gets its metadata and
    /// pictures beside it (a downloaded game takes its pictures from the cache).
    fn copy_arrived(&self, game: &Rc<Game>, variant: &Rc<Variant>) {
        if self.hashable(variant) && self.hashing.borrow_mut().insert(*variant.id()) {
            let mut to_hash = self.to_hash.borrow_mut();
            to_hash
                .entry(variant.source().clone())
                .or_default()
                .push(*variant.id());
            drop(to_hash);
            self.kick_later();
        }
        let cached = game
            .cover()
            .image
            .is_some_and(|image| image.starts_with(self.ctx.environment.paths.cache.join("media")));
        if cached
            && game.metadata_state() == MetadataState::Done
            && self
                .source(variant.source())
                .is_some_and(|source| source.writable())
        {
            self.enqueue(game, Mode::Merge);
        }
    }

    /// A copy on a local source whose disk images or WHDLoad install have no hashes yet.
    fn hashable(&self, variant: &Variant) -> bool {
        !variant.hashes_known()
            && !matches!(variant.source(), SourceId::Online(_))
            && matches!(variant.media(), Media::Floppies(_) | Media::Whdload(_))
    }

    fn source(&self, id: &SourceId) -> Option<Rc<Source>> {
        self.ctx
            .library
            .sources()
            .snapshot()
            .into_iter()
            .find(|source| source.id() == id)
    }

    fn enqueue(&self, game: &Rc<Game>, mode: Mode) {
        self.queue.borrow_mut().add(*game.id(), mode);
        if mode > Mode::Merge {
            game.set_metadata_state(MetadataState::Queued);
            let cover = game.cover();
            if cover.image.is_none() {
                game.set_cover(Cover {
                    fetch: CoverFetch::NotFetched,
                    ..cover
                });
            }
        }
        self.kick_later();
    }

    fn kick_later(&self) {
        let this = self.this.clone();
        self.ctx.turn.defer(TurnKey::new(self, 0), move || {
            if let Some(metadata) = this.upgrade() {
                metadata.kick();
            }
        });
    }

    /// At the end of a turn: reads changed catalogs, starts hash jobs, and sends the next game to
    /// the worker when it is free.
    fn kick(&self) {
        for key in self.catalogs.take() {
            self.read_catalog(key);
        }
        let to_hash: Vec<(SourceId, Vec<VariantId>)> = self.to_hash.borrow_mut().drain().collect();
        for (source, ids) in to_hash {
            self.start_hashing(source, ids, Priority::Background);
        }
        if self.shared.borrow().is_none() || self.busy.get().is_some() {
            return;
        }
        let hashing = self.hashing.borrow().clone();
        let library = self.ctx.library.clone();
        let mut queue = self.queue.borrow_mut();
        // Games that left the library (with their stick, or joined to another) wait no more.
        queue.retain(|id| library.game(id).is_some());
        let next = queue.next(|id| {
            library.game(id).is_some_and(|game| {
                game.variants()
                    .snapshot()
                    .iter()
                    .all(|variant| !hashing.contains(variant.id()))
            })
        });
        let empty = queue.len() == 0;
        drop(queue);
        let Some((id, mode)) = next else {
            if empty {
                // Nothing to do: the worker's job ends.
                self.worker.borrow_mut().take();
            }
            return;
        };
        let Some(game) = library.game(id) else {
            return self.kick_later();
        };
        self.busy.set(Some(id));
        self.worker();
        self.prepare(&game, mode);
    }

    /// Reads what the database knows of the game, then sends the order.
    fn prepare(&self, game: &Rc<Game>, mode: Mode) {
        if mode > Mode::Merge {
            game.set_metadata_state(MetadataState::Fetching);
            let cover = game.cover();
            if cover.image.is_none() {
                game.set_cover(Cover {
                    fetch: CoverFetch::Fetching,
                    ..cover
                });
            }
        }
        let mut variants = game.variants().snapshot();
        // The copy whose clues the providers get first: WHDLoad, floppies, CD, hard file.
        variants.sort_by_key(|variant| (variant.format() as u8, *variant.id()));
        let (id, key) = (*game.id(), game.key());
        let ids: Vec<VariantId> = variants.iter().map(|variant| *variant.id()).collect();
        let (this, weak) = (self.this.clone(), Rc::downgrade(game));
        self.ctx.db.read(
            move |db| {
                let copies = ids
                    .iter()
                    .map(|id| Ok((db.clues(*id)?, db.found_media(*id)?)))
                    .collect::<Result<Vec<_>, arl_store::StoreError>>()?;
                Ok((db.records(&key)?, db.match_choice(id)?, copies))
            },
            move |stored| {
                let Some(metadata) = this.upgrade() else {
                    return;
                };
                let (Some(game), Ok((records, choice, copies))) = (weak.upgrade(), stored) else {
                    log::warn!("game {} is not enriched now", id.0);
                    metadata.busy.set(None);
                    return metadata.kick_later();
                };
                // Stored records: merged at an earlier start already.
                if mode == Mode::Local && !records.is_empty() {
                    metadata.busy.set(None);
                    return metadata.kick_later();
                }
                let mode = mode.max(Mode::Merge);
                metadata.send(&game, mode, records, choice, variants, copies);
            },
        );
    }

    fn send(
        &self,
        game: &Rc<Game>,
        mode: Mode,
        records: Vec<MetadataRecord>,
        choice: Option<MatchChoice>,
        variants: Vec<Rc<Variant>>,
        stored: Vec<(Option<arl_store::db::metadata::Clues>, FoundMedia)>,
    ) {
        let sources = self.ctx.library.sources().snapshot();
        let root = |source: &SourceId| {
            sources
                .iter()
                .find(|other| other.id() == source && *other.kind() != SourceKind::Online)
                .and_then(|other| other.root())
        };
        let file = |file: &FileRef| -> Option<PathBuf> {
            // A picture inside an archive was copied out by the scanner; those left are skipped.
            file.inner
                .is_empty()
                .then(|| root(&file.source).map(|root| root.join(file.path.as_str())))
                .flatten()
        };
        let copies = variants
            .iter()
            .zip(stored)
            .map(|(variant, (clues, found))| {
                // The stored media has the hashes the hash job found.
                let (media, embedded_ids) = match clues {
                    Some(clues) => (clues.media, clues.embedded_ids),
                    None => (variant.media().clone(), Vec::new()),
                };
                let clues = Clues {
                    name: variant.name().clone(),
                    format: variant.format(),
                    slaves: match &media {
                        Media::Whdload(package) => package
                            .slaves
                            .iter()
                            .map(|slave| slave.name.clone())
                            .collect(),
                        _ => Vec::new(),
                    },
                    hashes: Metadata::hashes(&media),
                    embedded_ids,
                };
                let local = root(variant.source()).map(|root| LocalOrder {
                    block: CopyBlock::new(&root, variant.folder(), &media),
                    images: found
                        .images
                        .iter()
                        .filter_map(|(kind, image)| Some((*kind, file(image)?)))
                        .collect(),
                    texts: found
                        .texts
                        .iter()
                        .filter_map(|(kind, text)| Some((*kind, file(text)?)))
                        .collect::<Vec<(DocumentKind, PathBuf)>>(),
                });
                CopyOrder {
                    clues,
                    media,
                    local,
                }
            })
            .collect();
        let place = MediaPlace::of(game, &sources, &self.ctx.environment.paths.cache);
        let previous = game
            .cover()
            .image
            .and_then(|image| image.parent().map(Path::to_path_buf))
            .filter(|folder| *folder != place.folder);
        let order = Order {
            game: *game.id(),
            mode,
            state: game.metadata_state(),
            choice,
            records,
            copies,
            place,
            previous,
            language: self.ctx.settings.system.language.value().get(),
            off: self
                .ctx
                .settings
                .online
                .providers_off
                .value()
                .get()
                .to_vec(),
            now: Timestamp(self.ctx.environment.clock.now()),
            remaining: self.queue.borrow().len() as u64,
        };
        let sent = self
            .worker
            .borrow()
            .as_ref()
            .is_some_and(|worker| worker.send.send(Work::Game(Box::new(order))).is_ok());
        if !sent {
            self.busy.set(None);
            self.kick_later();
        }
    }

    /// The hashes of each file of the media.
    fn hashes(media: &Media) -> Vec<Hashes> {
        match media {
            Media::Floppies(set) => set
                .disks
                .iter()
                .chain(&set.save_disks)
                .map(|disk| disk.hashes)
                .collect(),
            Media::Whdload(package) => vec![package.hashes],
            Media::Cd(_) | Media::HardFile(_) => Vec::new(),
        }
    }

    /// The enrichment job, started when there is none.
    fn worker(&self) -> Rc<Job> {
        if let Some(worker) = self.worker.borrow().as_ref() {
            return worker.job.clone();
        }
        let (send, receive) = mpsc::channel();
        if let Some(shared) = self.shared.borrow().clone() {
            let _ = send.send(Work::Setup(shared));
        }
        let spec = JobSpec {
            kind: JobKind::Metadata,
            subject: JobSubject::Games(self.queue.borrow().len() as u32),
            lane: Lane::Net("metadata".into()),
            priority: Priority::Background,
            visible: true,
            can_pause: true,
            can_cancel: true,
        };
        let (this, ended) = (self.this.clone(), self.this.clone());
        let job = self.ctx.jobs.start(
            spec,
            Enricher(receive),
            move |update| {
                if let Some(metadata) = this.upgrade() {
                    match update {
                        Update::Enriched(enriched) => metadata.apply(*enriched),
                        Update::Index(index) => metadata.set_index(index),
                    }
                }
            },
            move |end| {
                if let Some(metadata) = ended.upgrade() {
                    metadata.worker_ended(end);
                }
            },
        );
        *self.worker.borrow_mut() = Some(Worker {
            job: job.clone(),
            send,
        });
        job
    }

    /// A cancelled job empties the queue: its games are enriched another time.
    fn worker_ended(&self, end: JobEnd<()>) {
        let current = self
            .worker
            .borrow()
            .as_ref()
            .map(|worker| worker.job.clone());
        if current.is_some_and(|job| job.state().is_ended()) {
            self.worker.borrow_mut().take();
        }
        if let JobEnd::Cancelled | JobEnd::Panicked(_) = end {
            let mut games = self.queue.borrow_mut().clear();
            games.extend(self.busy.take());
            for game in games.iter().filter_map(|id| self.ctx.library.game(*id)) {
                if matches!(
                    game.metadata_state(),
                    MetadataState::Queued | MetadataState::Fetching
                ) {
                    game.set_metadata_state(MetadataState::Never);
                }
            }
        }
    }

    fn set_index(&self, index: Arc<arl_metadata::ReferenceIndex>) {
        let current = self.shared.borrow().clone();
        if let Some(current) = current {
            *self.shared.borrow_mut() = Some(Arc::new(Shared {
                providers: current.providers.clone(),
                index,
                tree: current.tree.clone(),
                genres: current.genres.clone(),
                merger: current.merger.clone(),
            }));
        }
    }

    /// Reads the stored entries of an online source into the catalog. Games without a genre get
    /// the one their entry names now: enriching thousands of online games takes hours, and a game
    /// enriched before the catalog was read had no entry to take it from.
    fn read_catalog(&self, key: OnlineKey) {
        let Some((catalog, genres)) = self
            .shared
            .borrow()
            .as_ref()
            .map(|shared| (shared.providers.catalog.clone(), shared.genres.clone()))
        else {
            return;
        };
        let read = key.clone();
        let this = self.this.clone();
        // Indexed and mapped on the database's thread: thousands of entries.
        self.ctx.db.read(
            move |db| {
                let entries = db.online_entries(&read)?;
                let mapped: Vec<(VariantId, Mapping)> = (entries.iter())
                    .filter(|stored| stored.entry.kind == Kind::Game)
                    .map(|stored| {
                        let record = &stored.entry.record;
                        let mut labels = record.genre_labels.clone();
                        labels.extend(record.title.iter().map(|title| GenreMapper::hint(title)));
                        (stored.variant, genres.map(&labels))
                    })
                    .collect();
                let entries: Vec<_> = entries.into_iter().map(|stored| stored.entry).collect();
                catalog.update(&read, &entries, true);
                Ok(mapped)
            },
            move |read| match (read, this.upgrade()) {
                (Ok(mapped), Some(metadata)) => metadata.set_genres_part(mapped.into_iter()),
                (Ok(_), None) => {}
                (Err(error), _) => log::warn!("the entries of {} are not read: {error}", key.0),
            },
        );
    }

    /// Gives the games of catalog entries the genre their entry names, if they have none, as many
    /// as one pass of the main loop takes and the rest in later passes.
    fn set_genres_part(&self, mut mapped: vec::IntoIter<(VariantId, Mapping)>) {
        // A genre moves the game in the Genres tree; a list brings thousands.
        const PART: usize = 100;
        let library = &self.ctx.library;
        let mut rows = Vec::new();
        for (variant, mapping) in mapped.by_ref().take(PART) {
            let Some((game, _)) = library.variant(variant) else {
                continue;
            };
            if mapping.primary.is_some() && game.genre().is_none() && game.kind() == Kind::Game {
                game.set_genre(mapping.primary);
                game.set_genres(mapping.secondary.into());
                rows.push(game.row());
            }
        }
        if !rows.is_empty() {
            self.ctx.db.write(move |db| db.set_games(&rows));
        }
        if mapped.len() > 0 {
            let this = self.this.clone();
            self.ctx.jobs.later(move || {
                if let Some(metadata) = this.upgrade() {
                    metadata.set_genres_part(mapped);
                }
            });
        }
    }

    /// Applies what the worker found: key, properties, cover, settings, details; stores them in
    /// the database and the Pegasus files.
    fn apply(&self, enriched: Enriched) {
        if self.busy.get() == Some(enriched.game) {
            self.busy.set(None);
        }
        self.kick_later();
        let library = &self.ctx.library;
        let Some(game) = library.game(enriched.game) else {
            return;
        };
        let variants = game.variants().snapshot();
        if let Some(known) = &enriched.known {
            self.set_key(&game, GameKey::Known(known.id.clone()));
        }
        // A game that joined one with an older id lives on in that one.
        let game = variants
            .first()
            .and_then(|variant| library.variant(*variant.id()))
            .map_or(game, |(owner, _)| owner);
        let merged = &enriched.merged;
        if let Some(title) = &merged.title {
            let title = &title.value;
            let row = GameRow::new(*game.id(), game.key(), title, game.kind(), game.added());
            game.set_sort_title(row.sort_title);
            game.set_title(row.title);
        }
        if let Some(date) = &merged.date {
            game.set_year(Some(date.value.year));
        }
        if let Some(publisher) = &merged.publisher {
            game.set_publisher(Some(library.shared(&publisher.value)));
        }
        if let Some(developer) = &merged.developer {
            game.set_developer(Some(library.shared(&developer.value)));
        }
        if let Some(players) = &merged.players {
            game.set_players(Some(players.value));
        }
        if merged.genre.is_some() {
            game.set_genre(merged.genre.clone());
            game.set_genres(merged.genres.clone().into());
        }
        if !merged.control_devices.is_empty() {
            game.set_controls(merged.control_devices.clone().into());
        }
        if !merged.languages.is_empty() {
            game.set_languages(merged.languages.clone().into());
        }
        if !merged.ratings.is_empty() {
            let sum: f32 = merged.ratings.iter().map(|rating| rating.score).sum();
            game.set_rating(Some(sum / merged.ratings.len() as f32));
        }
        game.set_has_manual(
            merged
                .documents
                .iter()
                .any(|document| document.kind == DocumentKind::Manual),
        );
        let cover = game.cover();
        game.set_cover(match &enriched.cover {
            Some((path, kind)) => {
                let changed = cover.image.as_deref() != Some(path.as_path());
                Cover {
                    image: Some(path.as_path().into()),
                    kind: *kind,
                    version: cover.version + u32::from(changed),
                    fetch: CoverFetch::Ready,
                }
            }
            None => Cover {
                fetch: match cover.image {
                    Some(_) => CoverFetch::Ready,
                    None => CoverFetch::NotNeeded,
                },
                ..cover
            },
        });
        game.set_match_state(enriched.matched.clone());
        game.set_metadata_state(enriched.state);

        // The hints of game databases as layers of each copy's settings.
        let user = ProviderId(MergePolicy::USER.into());
        let mut settings = Vec::new();
        for variant in game.variants().snapshot() {
            let current = variant.settings();
            for (origin, _) in current.layers() {
                let SettingOrigin::GameDatabase(provider) = &origin else {
                    continue;
                };
                if !merged.settings.iter().any(|(other, _)| other == provider) {
                    current.set_layer(origin.clone(), Vec::new());
                }
            }
            for (provider, values) in merged.settings.iter().filter(|(id, _)| *id != user) {
                current.set_layer(
                    SettingOrigin::GameDatabase(provider.clone()),
                    values.clone(),
                );
            }
            settings.push((*variant.id(), current.layers()));
        }

        if let Some(details) = self.details.borrow().get(game.id()).and_then(Weak::upgrade) {
            Metadata::fill(&details, enriched.details.clone());
        }

        let (id, key) = (*game.id(), game.key());
        let row = game.row();
        let moves: Vec<(VariantId, GameId)> =
            settings.iter().map(|(variant, _)| (*variant, id)).collect();
        let Enriched {
            records,
            details,
            choice,
            entries,
            ..
        } = enriched;
        self.ctx.db.write(move |db| {
            db.set_games(&[row])?;
            db.move_variants(&moves)?;
            db.set_variant_settings(&settings)?;
            db.set_records(&key, &records)?;
            db.set_details(id, &details)?;
            match &choice {
                Some(choice) => db.set_match_choice(id, Some(choice)),
                None => Ok(()),
            }
        });
        self.write_blocks(&game, entries);
    }

    /// Writes the entries into the Pegasus block of each copy on a writable source, on the disk
    /// lane of the source; the pictures' paths go into the block beside them.
    fn write_blocks(&self, game: &Rc<Game>, entries: Entries) {
        let sources = self.ctx.library.sources().snapshot();
        let place = MediaPlace::of(game, &sources, &self.ctx.environment.paths.cache);
        let mut blocks: HashMap<SourceId, Vec<(CopyBlock, bool)>> = HashMap::new();
        for variant in game.variants().snapshot() {
            let Some(root) = sources
                .iter()
                .find(|source| source.id() == variant.source() && source.writable())
                .and_then(|source| source.root())
            else {
                continue;
            };
            let block = CopyBlock::new(&root, variant.folder(), variant.media());
            let beside = place.beside.as_ref() == Some(&block.folder);
            blocks
                .entry(variant.source().clone())
                .or_default()
                .push((block, beside));
        }
        let entries = Arc::new(entries);
        for (source, blocks) in blocks {
            let (entries, pegasus) = (entries.clone(), self.ctx.pegasus.clone());
            self.ctx.jobs.start(
                JobSpec::internal(Lane::Disk(source)),
                Call(move || {
                    for (block, beside) in blocks {
                        block.update(&pegasus, |group| entries.apply(group, beside));
                    }
                }),
                |()| {},
                |_| {},
            );
        }
    }

    /// Gives the game the key of its known game: it joins a game that has the key, else takes the
    /// key along with all its copies.
    fn set_key(&self, game: &Rc<Game>, key: GameKey) {
        if game.key() == key {
            return;
        }
        let library = &self.ctx.library;
        let variants = game.variants().snapshot();
        let row = match library.game_by_key(&key) {
            Some(owner) => owner.row(),
            None if variants.len() == 1 => GameRow { key, ..game.row() },
            // `Library::set_key` moves one copy at a time: the first starts a game of the key,
            // the last takes this game (and its id) there. The new game has no play data of its own.
            // `Library::set_key` moves one copy at a time: the first starts a game of the key,
            // the last takes this game (its id and play data) there. The new game has no play
            // data of its own, as the two are added.
            None => GameRow {
                id: self.ctx.ids.game(),
                key,
                favourite: false,
                last_played: None,
                play_count: 0,
                chosen: None,
                ..game.row()
            },
        };
        for variant in variants {
            let row = library
                .game_by_key(&row.key)
                .map_or_else(|| row.clone(), |owner| owner.row());
            library.set_key(&variant, row);
        }
    }

    /// Fills a details object with what is stored; it is ready then.
    fn fill(details: &Details, stored: StoredDetails) {
        details.set_description(stored.description);
        details.set_control_text(stored.control_text.map(Into::into));
        details.controls().replace_all(stored.controls);
        details.images().replace_all(stored.images);
        details.videos().replace_all(stored.videos);
        details.documents().replace_all(stored.documents);
        details.reviews().replace_all(stored.reviews);
        details.ratings().replace_all(stored.ratings);
        details.links().replace_all(stored.links);
        details.credits().replace_all(stored.credits);
        details.candidates().replace_all(
            stored
                .candidates
                .into_iter()
                .map(|candidate| Candidate {
                    known: candidate.known,
                    title: candidate.title.into(),
                    year: candidate.year,
                    publisher: candidate.publisher.map(Into::into),
                    cover: Cover::default(),
                })
                .collect(),
        );
        details.set_state(DetailsState::Ready);
    }

    /// Stores the user's choice now; the Pegasus files get it with the next merge.
    fn set_choice(&self, game: &Rc<Game>, choice: MatchChoice) {
        let id = *game.id();
        self.ctx
            .db
            .write(move |db| db.set_match_choice(id, Some(&choice)));
    }

    /// Hands copies of one source to a hash job once the database gave their stored media.
    fn start_hashing(&self, source: SourceId, ids: Vec<VariantId>, priority: Priority) {
        // Without the files no checksums: who waits for them goes on.
        let Some((origin, root)) = self.source(&source).and_then(|origin| {
            let root = origin.root()?;
            Some((origin, root))
        }) else {
            for id in ids {
                self.hashed_or_not(id);
            }
            return;
        };
        let writable = origin.writable();
        let variants: Vec<Rc<Variant>> = ids
            .iter()
            .filter_map(|id| self.ctx.library.variant(*id).map(|(_, variant)| variant))
            .collect();
        let read: Vec<VariantId> = variants.iter().map(|variant| *variant.id()).collect();
        let this = self.this.clone();
        self.ctx.db.read(
            move |db| {
                read.iter()
                    .map(|id| db.clues(*id))
                    .collect::<Result<Vec<_>, _>>()
            },
            move |stored| {
                let Some(metadata) = this.upgrade() else {
                    return;
                };
                let stored = stored.unwrap_or_else(|_| vec![None; variants.len()]);
                let orders: Vec<HashOrder> = variants
                    .iter()
                    .zip(stored)
                    .map(|(variant, clues)| {
                        let media =
                            clues.map_or_else(|| variant.media().clone(), |clues| clues.media);
                        HashOrder {
                            variant: *variant.id(),
                            block: writable
                                .then(|| CopyBlock::new(&root, variant.folder(), &media)),
                            root: root.to_path_buf(),
                            media,
                        }
                    })
                    .collect();
                metadata.hash_job(source, orders, priority);
            },
        );
    }

    fn hash_job(&self, source: SourceId, orders: Vec<HashOrder>, priority: Priority) {
        // The user waits for an interactive job: not on the disk lane, which a scan holds for
        // minutes.
        let lane = match priority {
            Priority::Interactive => Lane::Cpu,
            Priority::Normal | Priority::Background => Lane::Disk(source.clone()),
        };
        let spec = JobSpec {
            kind: JobKind::Hash,
            subject: JobSubject::Source(source.clone()),
            lane,
            priority,
            visible: true,
            can_pause: true,
            can_cancel: true,
        };
        let ids: Vec<VariantId> = orders.iter().map(|order| order.variant).collect();
        let (this, ended) = (self.this.clone(), self.this.clone());
        self.ctx.jobs.start(
            spec,
            HashTask(orders, self.ctx.pegasus.clone()),
            move |hashed: Hashed| {
                if let Some(metadata) = this.upgrade() {
                    metadata.hashed(&source, hashed);
                }
            },
            move |_| {
                // Copies a cancelled job did not reach are hashed another time.
                if let Some(metadata) = ended.upgrade() {
                    for id in &ids {
                        metadata.hashed_or_not(*id);
                    }
                }
            },
        );
    }

    fn hashed(&self, source: &SourceId, hashed: Hashed) {
        let copy = match hashed {
            Ok(copy) => copy,
            Err(id) => return self.hashed_or_not(id),
        };
        let id = copy.variant;
        if let Some((_, variant)) = self.ctx.library.variant(id) {
            variant.set_hashes_known(true);
        }
        let source = source.clone();
        self.ctx.db.write(move |db| {
            db.set_variant_hashes(&[(copy.variant, copy.media)])?;
            db.set_hashes(&source, &copy.files)
        });
        self.hashed_or_not(id);
    }

    /// The copy no longer waits for its hashes: its game may be enriched, waiters may go on.
    fn hashed_or_not(&self, id: VariantId) {
        if !self.hashing.borrow_mut().remove(&id) {
            return;
        }
        let waits = self.hash_waits.take();
        let (mut ready, mut left) = (Vec::new(), Vec::new());
        for (mut ids, then) in waits {
            ids.retain(|other| *other != id);
            match ids.is_empty() {
                true => ready.push(then),
                false => left.push((ids, then)),
            }
        }
        self.hash_waits.borrow_mut().extend(left);
        for then in ready {
            then();
        }
        self.kick_later();
    }
}

/// Which games a refetch covers.
#[derive(Clone, Debug)]
pub enum Scope {
    Game(Rc<Game>),
    View(Rc<LibraryView>),
    All,
}

/// What a refetch would cost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RefetchEstimate {
    pub games: u32,
    /// Requests to sites; about one a second.
    pub requests: u32,
    pub seconds: u32,
}
