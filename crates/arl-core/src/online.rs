//! The online sources in the library: their list jobs, the entries stored and added as copies of
//! games, sources switched on and off, sources that do not answer.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::mem;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::vec;

use arl_model::{
    AmigaModel, Availability, CatalogEntry, CdFormat, CdImage, Disk, DiskImage, FileRef, FloppySet,
    Format, GameId, GameKey, GameRow, HardDriveUse, HardFile, Hashes, Kind, MachineProfile, Media,
    OnlineKey, ParsedName, RelPath, SettingKey, SettingOrigin, SettingValue, Source, SourceChange,
    SourceFailure, SourceId, SourceKind, SourceState, Timestamp, TitleKey, VariantId, VariantRow,
    WhdloadPackage, WhdloadPacking,
};
use arl_observable::{List, Observable, ObservableVec};
use arl_online::{Catalog, ListState, OnlineSource, OnlineSources, SourceError};
use arl_store::db::SourceRow;
use arl_store::db::online::OnlineEntry;

use crate::{
    Context, Job, JobEnd, JobFailure, JobKind, JobSpec, JobSubject, Lane, ListUpdates, Notice,
    NoticeAction, NoticeKind, Priority, Task, TaskContext,
};

/// Fetches the lists of the online sources and keeps their entries in the library: each entry is
/// an online copy of the game with its key, so a game that is also on a stick stays one game.
///
/// A list is fetched by hand, or when it is due once the user has confirmed online games (weekly,
/// unless lists are updated only by hand). A source that does not answer is `Offline` and its
/// copies show `SourceOffline` until it answers again.
pub struct Online {
    ctx: Context,
    /// `OnlineSources::all` unless tests give others.
    clients: RefCell<Vec<Arc<dyn OnlineSource>>>,
    /// Every online source, on or off; those on are also in `Library::sources()`.
    sources: Rc<ObservableVec<Rc<Source>>>,
    sites: RefCell<HashMap<OnlineKey, Site>>,
    this: Weak<Online>,
}

/// One online source with its client and list.
struct Site {
    client: Arc<dyn OnlineSource>,
    /// Where the last fetch ended; none before the first.
    state: Option<ListState>,
    job: Option<Rc<Job>>,
    /// The last fetch got no answer; the copies show `SourceOffline`.
    offline: bool,
    /// The entries of a fetched list are on their way into the library.
    adding: bool,
}

impl Site {
    /// The state of the source while no list is fetched.
    fn idle(&self) -> SourceState {
        match (self.offline, &self.state) {
            (false, Some(_)) => SourceState::Ready,
            (false, None) => SourceState::Connected,
            (true, _) => SourceState::Offline,
        }
    }
}

impl Online {
    pub fn new(ctx: &Context) -> Rc<Online> {
        Rc::new_cyclic(|this| Online {
            clients: RefCell::new(OnlineSources::all(ctx.environment.clock.clone())),
            sources: ObservableVec::tracking(),
            sites: RefCell::new(HashMap::new()),
            ctx: ctx.clone(),
            this: this.clone(),
        })
    }

    /// Every online source, on or off; those on are also in `Library::sources()`. Filled by `load`.
    pub fn sources(&self) -> &Rc<ObservableVec<Rc<Source>>> {
        &self.sources
    }

    /// Fetches the lists of all sources that are on (Menu › Update online lists).
    pub fn update_lists(&self) {
        for source in self.sources.snapshot() {
            self.update(&source);
        }
    }

    /// Fetches the list of a source that is on, unless it is being fetched or added.
    pub fn update(&self, source: &Rc<Source>) {
        let SourceId::Online(key) = source.id() else {
            return;
        };
        if !self.is_listed(source) {
            return;
        }
        let task = match self.sites.borrow().get(key) {
            Some(site) if site.job.is_none() && !site.adding => Fetch {
                client: site.client.clone(),
                previous: site.state.clone(),
            },
            _ => return,
        };
        let spec = JobSpec {
            kind: JobKind::OnlineList,
            subject: JobSubject::Source(source.id().clone()),
            lane: Lane::Net(key.0.to_string()),
            priority: Priority::Normal,
            visible: true,
            can_pause: true,
            can_cancel: true,
        };
        let (this, weak) = (self.this.clone(), Rc::downgrade(source));
        let job = self.ctx.jobs.start(
            spec,
            task,
            |()| {},
            move |end| {
                if let (Some(online), Some(source)) = (this.upgrade(), weak.upgrade()) {
                    online.listed(&source, end);
                }
            },
        );
        source.set_state(SourceState::Scanning {
            done: 0,
            total: None,
        });
        if let Some(site) = self.sites.borrow_mut().get_mut(key) {
            site.job = Some(job);
        }
    }

    /// Switches a source on or off in the settings; a source switched off leaves the library with
    /// its copies, and comes back with them from the database.
    pub fn set_enabled(&self, source: &Rc<Source>, on: bool) {
        let SourceId::Online(key) = source.id() else {
            return;
        };
        let setting = &self.ctx.settings.online.sources_off;
        let mut off: Vec<OnlineKey> = setting.value().get().to_vec();
        off.retain(|other| other != key);
        if !on {
            off.push(key.clone());
        }
        setting.set(off.into());
    }

    /// The client of an online source, for details and downloads.
    pub fn client(&self, key: &OnlineKey) -> Option<Arc<dyn OnlineSource>> {
        let clients = self.clients.borrow();
        clients.iter().find(|client| client.key() == *key).cloned()
    }

    /// Replaces the clients before `load`; tests give scripted ones.
    pub fn set_clients(&self, clients: Vec<Arc<dyn OnlineSource>>) {
        *self.clients.borrow_mut() = clients;
    }

    /// Start-up, once the database is open (`App` calls it): lists the sources that are on with
    /// their known games; `then` runs when those are in the library. Then the lists that are due
    /// are fetched.
    pub fn load(&self, then: impl FnOnce() + 'static) {
        let clients = self.clients.borrow().clone();
        let keys: Vec<OnlineKey> = clients.iter().map(|client| client.key()).collect();
        let this = self.this.clone();
        self.ctx.db.read(
            move |db| {
                let mut stored = HashMap::new();
                for key in keys {
                    let row = db.source(&SourceId::Online(key.clone()))?;
                    // A state that cannot be read only means that the whole list is fetched.
                    let state = db.online_list::<ListState>(&key).unwrap_or_else(|error| {
                        log::warn!("the list state of {} is fetched anew: {error}", key.0);
                        None
                    });
                    stored.insert(key, (row.map(|row| row.ticked), state));
                }
                Ok(((db.next_game_id()?, db.next_variant_id()?), stored))
            },
            move |stored| {
                let Some(online) = this.upgrade() else {
                    return then();
                };
                let mut stored = match stored {
                    Ok((next, stored)) => {
                        online.ctx.ids.count_from(next);
                        stored
                    }
                    Err(error) => {
                        log::warn!("the online sources start without stored data: {error}");
                        HashMap::new()
                    }
                };
                let off = online.ctx.settings.online.sources_off.value().get();
                for client in clients {
                    let key = client.key();
                    let (ticked, state) = stored.remove(&key).unwrap_or_default();
                    let source = Source::new(
                        SourceId::Online(key.clone()),
                        SourceKind::Online,
                        client.name().into(),
                        None,
                        Some(client.licence().into()),
                    );
                    source.set_ticked(ticked.unwrap_or(true));
                    source.set_enabled(!off.contains(&key));
                    source.set_list_age(state.as_ref().map(|state| state.fetched));
                    let site = Site {
                        client,
                        state,
                        job: None,
                        offline: false,
                        adding: false,
                    };
                    source.set_state(site.idle());
                    online.watch(&source);
                    online.sources.push(source);
                    online.sites.borrow_mut().insert(key, site);
                }
                online.follow_settings();
                let mut on = online.sources.snapshot();
                on.retain(|source| source.enabled());
                on.reverse();
                online.connect_all(on, Box::new(then));
            },
        );
    }

    /// Lists the sources one after the other with their known games; then `then`, then the lists
    /// that are due.
    fn connect_all(&self, mut sources: Vec<Rc<Source>>, then: Box<dyn FnOnce()>) {
        let Some(source) = sources.pop() else {
            then();
            self.update_due();
            return;
        };
        let this = self.this.clone();
        self.connect(
            &source,
            Box::new(move || match this.upgrade() {
                Some(online) => online.connect_all(sources, then),
                None => then(),
            }),
        );
    }

    /// Lists a source in the library and adds its known games; then `then`.
    fn connect(&self, source: &Rc<Source>, then: Box<dyn FnOnce()>) {
        self.ctx.library.sources().push(source.clone());
        let (this, weak) = (self.this.clone(), Rc::downgrade(source));
        self.ctx.load_games(
            source,
            None,
            Box::new(move || {
                if let (Some(online), Some(source)) = (this.upgrade(), weak.upgrade()) {
                    online.count(&source);
                }
                then();
            }),
        );
    }

    /// Stores the tick of a source.
    fn watch(&self, source: &Rc<Source>) {
        let (this, weak) = (self.this.clone(), Rc::downgrade(source));
        source.changed().attach(move |change| {
            let (SourceChange::Ticked, Some(online), Some(source)) =
                (change, this.upgrade(), weak.upgrade())
            else {
                return;
            };
            let row = SourceRow {
                id: source.id().clone(),
                name: source.name(),
                serial: None,
                last_seen: Timestamp(online.ctx.environment.clock.now()),
                ticked: source.ticked(),
                download_target: false,
                last_scan: None,
            };
            online.ctx.db.write(move |db| db.set_source(&row));
        });
    }

    /// Sources switched on or off, the first confirmation and the update setting take effect at once.
    fn follow_settings(&self) {
        let settings = &self.ctx.settings.online;
        let this = self.this.clone();
        settings.sources_off.value().changed().attach(move |_| {
            if let Some(online) = this.upgrade() {
                online.switch();
            }
        });
        let this = self.this.clone();
        settings.confirmed.value().changed().attach(move |_| {
            if let Some(online) = this.upgrade() {
                online.update_due();
            }
        });
        let this = self.this.clone();
        settings.list_updates.value().changed().attach(move |_| {
            if let Some(online) = this.upgrade() {
                online.update_due();
            }
        });
    }

    /// Follows `sources_off`: a source switched on is listed with its known games, one switched
    /// off leaves the library with its copies.
    fn switch(&self) {
        let off = self.ctx.settings.online.sources_off.value().get();
        for source in self.sources.snapshot() {
            let SourceId::Online(key) = source.id() else {
                continue;
            };
            let on = !off.contains(key);
            source.set_enabled(on);
            match (on, self.is_listed(&source)) {
                (true, false) => {
                    let this = self.this.clone();
                    self.connect(
                        &source,
                        Box::new(move || {
                            if let Some(online) = this.upgrade() {
                                online.update_due();
                            }
                        }),
                    );
                }
                (false, true) => {
                    let job = self.sites.borrow_mut().get_mut(key).and_then(|site| {
                        site.offline = false;
                        source.set_state(site.idle());
                        site.job.take()
                    });
                    if let Some(job) = job {
                        job.cancel();
                    }
                    self.ctx.library.remove_source(source.id());
                }
                _ => {}
            }
        }
    }

    /// Fetches the lists that are older than their source wants, once the user has confirmed
    /// online games and unless lists are updated only by hand.
    fn update_due(&self) {
        let settings = &self.ctx.settings.online;
        if !settings.confirmed.value().get()
            || settings.list_updates.value().get() == ListUpdates::ByHand
        {
            return;
        }
        let now = self.ctx.environment.clock.now();
        let due: Vec<Rc<Source>> = self
            .sources
            .snapshot()
            .into_iter()
            .filter(|source| {
                let SourceId::Online(key) = source.id() else {
                    return false;
                };
                self.sites.borrow().get(key).is_some_and(|site| {
                    let age = site.client.refresh_after().as_secs() as i64;
                    site.state
                        .as_ref()
                        .is_none_or(|state| now - state.fetched.0 >= age)
                })
            })
            .collect();
        for source in due {
            self.update(&source);
        }
    }

    /// The end of a list job: the list is applied, or the source is offline or failed.
    fn listed(&self, source: &Rc<Source>, end: JobEnd<Result<Catalog, SourceError>>) {
        let SourceId::Online(key) = source.id() else {
            return;
        };
        let idle = {
            let mut sites = self.sites.borrow_mut();
            let Some(site) = sites.get_mut(key) else {
                return;
            };
            // The end of a job that a newer one replaced.
            if site.job.as_ref().is_some_and(|job| !job.state().is_ended()) {
                return;
            }
            site.job = None;
            site.idle()
        };
        if !self.is_listed(source) {
            return;
        }
        let technical: Arc<str> = match end {
            JobEnd::Done(Ok(catalog)) => return self.apply(source, catalog),
            JobEnd::Done(Err(error)) if error.is_unreachable() => {
                self.set_offline(source, true);
                source.set_state(SourceState::Offline);
                return self.ctx.notices.emit(Notice {
                    kind: NoticeKind::SourceOffline {
                        name: source.name(),
                    },
                    technical: Some(error.to_string().into()),
                    actions: Vec::new(),
                });
            }
            JobEnd::Done(Err(SourceError::Cancelled)) | JobEnd::Cancelled => {
                return source.set_state(idle);
            }
            // The source answered, but not with a whole list.
            JobEnd::Done(Err(error)) => {
                self.set_offline(source, false);
                error.to_string().into()
            }
            JobEnd::Panicked(message) => message.into(),
        };
        let failure = SourceFailure::ListFailed(technical.clone());
        source.set_state(SourceState::Failed(failure));
        self.ctx.notices.emit(Notice {
            kind: NoticeKind::ListFailed {
                name: source.name(),
            },
            technical: Some(technical),
            actions: vec![NoticeAction::UpdateList(source.clone())],
        });
    }

    /// Compares a fetched list with the stored entries; what changed goes into library and
    /// database.
    fn apply(&self, source: &Rc<Source>, catalog: Catalog) {
        let SourceId::Online(key) = source.id().clone() else {
            return;
        };
        let Catalog {
            entries,
            complete,
            state,
        } = catalog;
        let (this, weak) = (self.this.clone(), Rc::downgrade(source));
        self.ctx.db.read(
            move |db| {
                let mut stored: HashMap<String, OnlineEntry> = db
                    .online_entries(&key)?
                    .into_iter()
                    .map(|stored| (stored.entry.entry.clone(), stored))
                    .collect();
                let (mut changes, mut listed) = (Vec::new(), HashSet::new());
                for mut entry in entries {
                    if !listed.insert(entry.entry.clone()) {
                        continue;
                    }
                    let old = stored.remove(&entry.entry);
                    if let Some(old) = &old {
                        // Every fetch dates the record anew; that alone is no change.
                        let fetched =
                            mem::replace(&mut entry.record.fetched, old.entry.record.fetched);
                        if old.entry == entry {
                            continue;
                        }
                        entry.record.fetched = fetched;
                    }
                    let game = db.game_by_key(&entry.game_key())?;
                    changes.push(Change {
                        variant: old.map(|old| old.variant),
                        entry,
                        game,
                    });
                }
                // A list of changes says nothing of the entries it leaves out.
                let gone = match complete {
                    true => stored.into_values().collect(),
                    false => Vec::new(),
                };
                Ok(Delta {
                    changes,
                    gone,
                    next: (db.next_game_id()?, db.next_variant_id()?),
                })
            },
            move |delta| {
                let (Some(online), Some(source)) = (this.upgrade(), weak.upgrade()) else {
                    return;
                };
                if !online.is_listed(&source) {
                    return;
                }
                match delta {
                    Ok(delta) => online.add(&source, delta, state),
                    Err(error) => {
                        let failure = SourceFailure::ListFailed(error.to_string().into());
                        source.set_state(SourceState::Failed(failure));
                    }
                }
            },
        );
    }

    /// Adds new and changed entries to the library as copies of the games with their keys, removes
    /// the copies of vanished entries, and stores all of it with the list state.
    fn add(&self, source: &Rc<Source>, delta: Delta, state: ListState) {
        let SourceId::Online(key) = source.id() else {
            return;
        };
        self.ctx.ids.count_from(delta.next);
        if let Some(site) = self.sites.borrow_mut().get_mut(key) {
            site.adding = true;
        }
        self.add_part(
            source.clone(),
            Adding {
                changes: delta.changes.into_iter(),
                gone: delta.gone,
                state,
                rows: Vec::new(),
                variants: Vec::new(),
                entries: Vec::new(),
            },
        );
    }

    /// Adds the next changes of a list, as many as one pass of the main loop takes, and the rest
    /// in later passes; Aminet's list has over 5,000 entries. After the last part the vanished
    /// entries go and the database gets the list.
    fn add_part(&self, source: Rc<Source>, mut adding: Adding) {
        // Each costs about 30 µs on a desktop with the grid open (13 trees, filters, metadata).
        const PART: usize = 50;
        let SourceId::Online(key) = source.id().clone() else {
            return;
        };
        // Switched off meanwhile: the list counts as not fetched.
        if !self.is_listed(&source) {
            if let Some(site) = self.sites.borrow_mut().get_mut(&key) {
                site.adding = false;
            }
            return;
        }
        let library = &self.ctx.library;
        let now = Timestamp(self.ctx.environment.clock.now());
        for Change {
            entry,
            variant,
            game,
        } in adding.changes.by_ref().take(PART)
        {
            let key = entry.game_key();
            let row = match (library.game_by_key(&key), game) {
                (Some(owner), _) => owner.row(),
                // A game whose copies are on a stick that is not here, or that has none.
                (None, Some(row)) => row,
                (None, None) => {
                    let row = entry.game_row(self.ctx.ids.game(), key, now);
                    adding.rows.push(row.clone());
                    row
                }
            };
            let id = variant.unwrap_or_else(|| self.ctx.ids.variant());
            let variant = entry.variant_row(id);
            let (owner, _) = library.add(variant.clone(), row);
            adding.variants.push((*owner.id(), variant));
            adding.entries.push(OnlineEntry { variant: id, entry });
        }
        if adding.changes.len() > 0 {
            let this = self.this.clone();
            self.ctx.jobs.later(move || {
                if let Some(online) = this.upgrade() {
                    online.add_part(source, adding);
                }
            });
            return;
        }
        let Adding {
            gone,
            state,
            rows,
            variants,
            entries,
            ..
        } = adding;
        let gone: Vec<String> = gone
            .into_iter()
            .map(|stored| {
                library.remove_variant(stored.variant);
                stored.entry.entry
            })
            .collect();
        if let Some(site) = self.sites.borrow_mut().get_mut(&key) {
            site.state = Some(state.clone());
            site.adding = false;
        }
        source.set_list_age(Some(state.fetched));
        // Entries first: an entry whose variant was not stored counts as new the next time.
        self.ctx.db.write(move |db| {
            db.set_online_entries(&entries)?;
            db.set_games(&rows)?;
            db.set_variants(&variants)?;
            db.remove_online_entries(&key, &gone)?;
            db.set_online_list(&key, &state)
        });
        self.set_offline(&source, false);
        source.set_state(SourceState::Ready);
        self.count(&source);
    }

    /// Marks the copies of a source as offline, or as online again.
    fn set_offline(&self, source: &Source, offline: bool) {
        let SourceId::Online(key) = source.id() else {
            return;
        };
        let changed = self
            .sites
            .borrow_mut()
            .get_mut(key)
            .is_some_and(|site| mem::replace(&mut site.offline, offline) != offline);
        if !changed {
            return;
        }
        for game in self.ctx.library.games().snapshot() {
            for variant in game.variants().snapshot() {
                if variant.source() != source.id() {
                    continue;
                }
                match (offline, variant.availability()) {
                    (true, Availability::Online { .. }) => {
                        variant.set_availability(Availability::SourceOffline)
                    }
                    (false, Availability::SourceOffline) => {
                        variant.set_availability(Availability::Online {
                            size: variant.size(),
                        })
                    }
                    _ => {}
                }
            }
        }
    }

    /// Sets the number of games with a copy on the source.
    fn count(&self, source: &Source) {
        let games = self.ctx.library.games().snapshot();
        let count = games.iter().filter(|game| {
            let variants = game.variants().snapshot();
            variants
                .iter()
                .any(|variant| variant.source() == source.id())
        });
        source.set_game_count(count.count() as u32);
    }

    /// Whether the source is on and in the library's list: answers for a source switched off
    /// since are not applied.
    fn is_listed(&self, source: &Rc<Source>) -> bool {
        self.ctx.library.sources().position(source).is_some()
    }
}

/// Fetches one list on the source's network lane.
struct Fetch {
    client: Arc<dyn OnlineSource>,
    previous: Option<ListState>,
}

impl Task for Fetch {
    type Update = ();
    type Done = Result<Catalog, SourceError>;

    fn run(self: Box<Self>, ctx: &TaskContext<()>) -> Self::Done {
        self.client.list(self.previous.as_ref(), ctx)
    }

    fn failure(done: &Self::Done) -> Option<JobFailure> {
        match done {
            Ok(_) | Err(SourceError::Cancelled) => None,
            Err(error) if error.is_unreachable() => Some(JobFailure::Offline),
            Err(error) => Some(JobFailure::Failed(error.to_string().into())),
        }
    }
}

/// What a fetched list changes against the stored entries.
struct Delta {
    changes: Vec<Change>,
    /// Stored entries a whole list no longer has.
    gone: Vec<OnlineEntry>,
    /// The database's next game and variant ids.
    next: (GameId, VariantId),
}

/// The changes of a fetched list on their way into the library, and what the database gets once
/// they are all in.
struct Adding {
    changes: vec::IntoIter<Change>,
    /// Stored entries a whole list no longer has.
    gone: Vec<OnlineEntry>,
    state: ListState,
    rows: Vec<GameRow>,
    variants: Vec<(GameId, VariantRow)>,
    entries: Vec<OnlineEntry>,
}

/// An entry that is new or changed, with what the database knows of it.
struct Change {
    entry: CatalogEntry,
    /// The variant of the entry as stored before.
    variant: Option<VariantId>,
    /// The stored game with the entry's key.
    game: Option<GameRow>,
}

/// What the library makes of an entry of an online list.
trait Listed {
    fn title(&self) -> &str;
    /// The key of its game: title, year and kind, as for a copy that a scan finds.
    fn game_key(&self) -> GameKey;
    /// A new game named after the entry.
    fn game_row(&self, id: GameId, key: GameKey, added: Timestamp) -> GameRow;
    /// The online copy.
    fn variant_row(&self, id: VariantId) -> VariantRow;
}

impl Listed for CatalogEntry {
    fn title(&self) -> &str {
        self.record
            .title
            .as_deref()
            .filter(|title| !title.trim().is_empty())
            .unwrap_or(&self.entry)
    }

    fn game_key(&self) -> GameKey {
        GameKey::Title {
            key: TitleKey::of(self.title()),
            year: self.record.date.map(|date| date.year),
            kind: self.kind,
        }
    }

    fn game_row(&self, id: GameId, key: GameKey, added: Timestamp) -> GameRow {
        let record = &self.record;
        GameRow {
            year: record.date.map(|date| date.year),
            publisher: record.publisher.as_deref().map(Arc::from),
            developer: record.developer.as_deref().map(Arc::from),
            players: record.players,
            languages: record.languages.clone().into(),
            ..GameRow::new(id, key, self.title(), self.kind, added)
        }
    }

    /// One file stands for all files of the entry: its path is the entry's id, its size theirs.
    /// The format of the first file decides the media; an archive to be installed is a hard file,
    /// one whose content is known only once unpacked counts as floppy disks.
    fn variant_row(&self, id: VariantId) -> VariantRow {
        let (record, first) = (&self.record, self.files.first());
        let source = SourceId::Online(self.source.clone());
        let file = FileRef {
            source: source.clone(),
            path: RelPath::new(&self.entry),
            inner: Vec::new(),
            size: self.files.iter().filter_map(|file| file.size).sum(),
            mtime: self.updated.unwrap_or(Timestamp(0)),
        };
        let installable = (
            SettingKey::HardDriveUse,
            SettingValue::HardDriveUse(HardDriveUse::Installable),
        );
        let format = first.and_then(|file| file.format).or_else(|| {
            record
                .settings
                .contains(&installable)
                .then_some(Format::HardFile)
        });
        let media = match format {
            Some(Format::Whdload) => Media::Whdload(WhdloadPackage {
                file,
                packed: WhdloadPacking::Lha,
                slaves: Vec::new(),
                hashes: Hashes::default(),
            }),
            Some(Format::Cd) => Media::Cd(CdImage {
                file,
                image: CdFormat::Iso,
                system: match self.machine {
                    Some(MachineProfile::Cdtv) => AmigaModel::Cdtv,
                    _ => AmigaModel::Cd32,
                },
                audio_tracks: false,
            }),
            Some(Format::HardFile) => Media::HardFile(HardFile {
                file,
                partitioned: false,
            }),
            Some(Format::Floppy) | None => Media::Floppies(FloppySet {
                disks: vec![Disk {
                    file,
                    image: DiskImage::Adf,
                    index: 0,
                    label: None,
                    volume_name: None,
                    bootable: true,
                    hashes: Hashes {
                        md5: first.and_then(|file| file.md5),
                        ..Hashes::default()
                    },
                }],
                save_disks: Vec::new(),
                total: None,
            }),
        };
        // The machine the source names, and its hints, as a game database's layer.
        let mut hints = Vec::new();
        if let Some(profile) = self.machine {
            let machine = profile.machine();
            hints.push((SettingKey::Model, SettingValue::Model(machine.model)));
            hints.push((SettingKey::Chipset, SettingValue::Chipset(machine.chipset)));
            hints.push((
                SettingKey::FastMemory,
                SettingValue::Megabytes(machine.fast_mb),
            ));
        }
        hints.extend(record.settings.iter().copied());
        VariantRow {
            id,
            source,
            folder: RelPath::new(""),
            media,
            name: ParsedName {
                title: self.title().into(),
                year: record.date.map(|date| date.year),
                publisher: record.publisher.clone(),
                languages: record.languages.clone(),
                demo: self.kind == Kind::Demo,
                ..ParsedName::default()
            },
            languages: record.languages.clone().into(),
            licence: Some(self.licence.as_str().into()),
            hashes_known: false,
            embedded_ids: record.ids.clone(),
            settings: vec![(SettingOrigin::GameDatabase(record.provider.clone()), hints)],
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use arl_model::{
        FloppySet, Game, GenreId, MetadataRecord, PartialDate, ProviderId, RemoteFile, ScanUpdate,
        ScannedGame, Visibility, Year,
    };
    use arl_net::{FakeClock, HttpError, WorkContext};

    use super::*;
    use crate::context::TestHome;
    use crate::sync::{Scan, ScanEnd};
    use crate::{DatabasePlace, Environment, JobState, Sources};

    const DAY: u64 = 24 * 60 * 60;

    /// The clock of every run starts here (2026-01-01).
    const START: i64 = 1_767_225_600;

    /// Aminet with lists given by the test: each fetch takes the next answer, the last one stays.
    struct Scripted {
        answers: Mutex<Vec<Result<Catalog, SourceError>>>,
        fetches: AtomicUsize,
    }

    impl Scripted {
        fn new(answers: Vec<Result<Catalog, SourceError>>) -> Arc<Scripted> {
            Arc::new(Scripted {
                answers: Mutex::new(answers),
                fetches: AtomicUsize::new(0),
            })
        }

        fn answer(&self, answers: Vec<Result<Catalog, SourceError>>) {
            *self.answers.lock().unwrap() = answers;
        }

        fn fetches(&self) -> usize {
            self.fetches.load(Ordering::SeqCst)
        }
    }

    impl OnlineSource for Scripted {
        fn key(&self) -> OnlineKey {
            OnlineKey("aminet".into())
        }

        fn name(&self) -> &str {
            "Aminet"
        }

        fn licence(&self) -> &str {
            "Freely distributable"
        }

        fn refresh_after(&self) -> std::time::Duration {
            Duration::from_secs(7 * DAY)
        }

        fn list(
            &self,
            _previous: Option<&ListState>,
            _ctx: &dyn WorkContext,
        ) -> Result<Catalog, SourceError> {
            self.fetches.fetch_add(1, Ordering::SeqCst);
            let mut answers = self.answers.lock().unwrap();
            match answers.len() {
                1 => answers[0].clone(),
                _ => answers.remove(0),
            }
        }
    }

    fn entry(id: &str, title: &str, year: Option<u16>) -> CatalogEntry {
        let mut record = MetadataRecord::new(ProviderId("aminet".into()), Timestamp(START));
        record.title = Some(title.into());
        record.date = year.map(|year| PartialDate {
            year: Year(year),
            month: None,
            day: None,
        });
        CatalogEntry {
            source: OnlineKey("aminet".into()),
            entry: id.into(),
            kind: Kind::Game,
            record,
            files: vec![RemoteFile {
                address: format!("https://aminet.net/{id}"),
                name: id.rsplit('/').next().unwrap().into(),
                size: Some(100_000),
                md5: None,
                format: Some(Format::Floppy),
            }],
            machine: None,
            licence: "Freely distributable".into(),
            updated: Some(Timestamp(START - 10 * DAY as i64)),
        }
    }

    fn whole(entries: Vec<CatalogEntry>) -> Result<Catalog, SourceError> {
        Ok(Catalog {
            entries,
            complete: true,
            state: ListState {
                fetched: Timestamp(START),
                marker: Some("\"etag\"".into()),
            },
        })
    }

    /// Agony is also on this device; Tetris is only online.
    fn agony_and_tetris() -> Result<Catalog, SourceError> {
        whole(vec![
            entry("game/actio/Agony.adf", "Agony", Some(1992)),
            entry("game/think/Tetris.lha", "Tetris", None),
        ])
    }

    /// The scan of this device: a floppy copy of each title, in a folder that does not exist, so
    /// no Pegasus file is written.
    struct Found {
        folder: PathBuf,
        titles: Vec<&'static str>,
    }

    impl Task for Found {
        type Update = ScanUpdate;
        type Done = ScanEnd;

        fn run(self: Box<Self>, ctx: &TaskContext<ScanUpdate>) -> ScanEnd {
            let games = self.titles.iter().map(|title| {
                let path = self.folder.join(format!("{title} (1992).adf"));
                let path = RelPath::new(&path.to_string_lossy());
                let disk = Disk {
                    file: FileRef {
                        source: SourceId::Device,
                        path: path.clone(),
                        inner: Vec::new(),
                        size: 901_120,
                        mtime: Timestamp(1_700_000_000),
                    },
                    image: DiskImage::Adf,
                    index: 0,
                    label: None,
                    volume_name: None,
                    bootable: true,
                    hashes: Hashes::default(),
                };
                ScannedGame {
                    media: Media::Floppies(FloppySet {
                        disks: vec![disk],
                        save_disks: Vec::new(),
                        total: None,
                    }),
                    folder: path.parent(),
                    name: ParsedName {
                        title: title.to_string(),
                        year: Some(Year(1992)),
                        ..ParsedName::default()
                    },
                    kind: Kind::Game,
                    texts: Vec::new(),
                    images: Vec::new(),
                    embedded_ids: Vec::new(),
                    written: Vec::new(),
                }
            });
            ctx.send(ScanUpdate::Found(games.collect()));
            Ok(())
        }
    }

    /// One run of the program without UI: this device with the local games, and the online
    /// sources over a database file in `home`.
    struct World {
        ctx: Context,
        sources: Rc<Sources>,
        online: Rc<Online>,
    }

    impl World {
        /// A run at `START` plus `days`, with online games confirmed or not.
        fn start(
            home: &Path,
            days: u64,
            local: Vec<&'static str>,
            client: &Arc<Scripted>,
            confirmed: bool,
        ) -> World {
            let clock = Arc::new(FakeClock::new(START));
            clock.advance(Duration::from_secs(days * DAY));
            let mut environment = Environment::for_tests(home);
            // What a test puts there, not the repository's snapshots: `Metadata` took seconds to
            // read those in a test build, and longer than `pump_until` waits on a busy machine.
            environment.install.data = home.join("install");
            let ctx = Context::new(Environment {
                clock,
                database: DatabasePlace::File(home.join("library.sqlite")),
                ..environment
            });
            ctx.db.open(Some(home.join("library.sqlite")), |opened| {
                opened.unwrap();
            });
            ctx.settings.online.confirmed.set(confirmed);
            let sources = Sources::new(&ctx);
            let folder = home.join("games");
            sources.set_scanner(move |_| {
                Scan::new(Found {
                    folder: folder.clone(),
                    titles: local.clone(),
                })
            });
            let online = Online::new(&ctx);
            online.set_clients(vec![client.clone()]);
            let world = World {
                ctx,
                sources,
                online,
            };
            let loaded = Rc::new(Cell::new(0));
            let count = || {
                let loaded = loaded.clone();
                move || loaded.set(loaded.get() + 1)
            };
            world.sources.load(count());
            world.online.load(count());
            world.pump_until(|| loaded.get() == 2);
            world.pump_until(|| world.device().state() == SourceState::Ready);
            world
        }

        /// Pumps until `done` holds; fails after five seconds.
        fn pump_until(&self, done: impl Fn() -> bool) {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                self.ctx.turn.flush();
                if done() {
                    return;
                }
                assert!(Instant::now() < deadline, "timed out");
                self.ctx.jobs.wait(Some(Duration::from_millis(10)));
                self.ctx.jobs.pump(Duration::from_secs(1));
            }
        }

        /// Fetches the list by hand and waits for its end.
        fn update(&self) {
            let source = self.aminet();
            self.online.update(&source);
            self.pump_until(|| {
                !matches!(source.state(), SourceState::Scanning { .. })
                    && self.ctx.jobs.running().is_empty()
            });
        }

        fn device(&self) -> Rc<Source> {
            let sources = self.sources.list().snapshot();
            let device = sources
                .iter()
                .find(|source| *source.id() == SourceId::Device);
            device.unwrap().clone()
        }

        fn aminet(&self) -> Rc<Source> {
            self.online.sources().get(0).unwrap()
        }

        fn game(&self, title: &str) -> Option<Rc<Game>> {
            let games = self.ctx.library.games().snapshot();
            games.into_iter().find(|game| &*game.title() == title)
        }

        fn titles(&self) -> Vec<String> {
            let games = self.ctx.library.games().snapshot();
            let mut titles: Vec<String> =
                games.iter().map(|game| game.title().to_string()).collect();
            titles.sort();
            titles
        }

        /// The sources of the copies of a game, this device first.
        fn copies(&self, title: &str) -> Vec<SourceId> {
            let variants = self.game(title).unwrap().variants().snapshot();
            let mut sources: Vec<SourceId> = variants
                .iter()
                .map(|variant| variant.source().clone())
                .collect();
            sources.sort_by_key(|source| *source != SourceId::Device);
            sources
        }

        /// The stored entries of Aminet.
        fn stored(&self) -> Vec<OnlineEntry> {
            let stored = Rc::new(RefCell::new(None));
            let then = stored.clone();
            self.ctx.db.read(
                |db| db.online_entries(&OnlineKey("aminet".into())),
                move |entries| *then.borrow_mut() = Some(entries.unwrap()),
            );
            self.pump_until(|| stored.borrow().is_some());
            stored.take().unwrap()
        }
    }

    impl Drop for World {
        fn drop(&mut self) {
            self.ctx.turn.flush();
            self.ctx.db.close();
            self.ctx.jobs.shutdown();
        }
    }

    fn aminet() -> SourceId {
        SourceId::Online(OnlineKey("aminet".into()))
    }

    #[test]
    fn an_online_entry_and_a_local_copy_are_one_game() {
        let home = TestHome::new("online-one-game");
        let client = Scripted::new(vec![agony_and_tetris()]);
        // Confirmed after the start, so the list comes after the scan of this device.
        let world = World::start(home.path(), 0, vec!["Agony"], &client, false);
        assert_eq!(world.titles(), ["Agony"]);
        assert_eq!(client.fetches(), 0);
        world.ctx.settings.online.confirmed.set(true);
        world.pump_until(|| world.aminet().state() == SourceState::Ready);
        assert_eq!(client.fetches(), 1);

        assert_eq!(world.titles(), ["Agony", "Tetris"]);
        assert_eq!(world.copies("Agony"), [SourceId::Device, aminet()]);
        let agony = world.game("Agony").unwrap();
        assert_eq!(agony.availability(), Availability::Local);
        assert_eq!(*agony.chosen().unwrap().source(), SourceId::Device);
        let tetris = world.game("Tetris").unwrap();
        assert_eq!(
            tetris.availability(),
            Availability::Online { size: 100_000 }
        );
        let online = tetris.chosen().unwrap();
        assert_eq!(online.licence().as_deref(), Some("Freely distributable"));
        assert_eq!(world.aminet().game_count(), 2);
        assert_eq!(world.aminet().list_age(), Some(Timestamp(START)));
        let ids = (*agony.id(), *tetris.id(), *online.id());
        drop((agony, tetris, online));
        drop(world);

        // The next run, a day later: the known games are there at once, no list is due.
        let world = World::start(home.path(), 1, vec!["Agony"], &client, true);
        assert_eq!(world.titles(), ["Agony", "Tetris"]);
        assert_eq!(world.copies("Agony"), [SourceId::Device, aminet()]);
        let tetris = world.game("Tetris").unwrap();
        let agony = world.game("Agony").unwrap();
        assert_eq!(
            (*agony.id(), *tetris.id(), *tetris.chosen().unwrap().id()),
            ids
        );
        assert_eq!(world.aminet().state(), SourceState::Ready);
        assert_eq!(client.fetches(), 1);
    }

    #[test]
    fn online_games_have_the_genre_of_their_entry_before_they_are_enriched() {
        let home = TestHome::new("online-genres");
        // The genres alone, which map the entry's labels.
        let db = home.path().join("install/db");
        fs::create_dir_all(&db).unwrap();
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        fs::copy(
            repository.join("assets/db/genres.json"),
            db.join("genres.json"),
        )
        .unwrap();
        let mut tetris = entry("game/think/Tetris.lha", "Tetris", None);
        tetris.record.genre_labels = vec!["Thinking game".into(), "about:Tetris clone".into()];
        let client = Scripted::new(vec![whole(vec![tetris])]);
        let world = World::start(home.path(), 0, Vec::new(), &client, true);
        world.pump_until(|| world.aminet().state() == SourceState::Ready);
        assert_eq!(world.game("Tetris").unwrap().genre(), None);
        let metadata = crate::Metadata::new(&world.ctx);
        let loaded = Rc::new(Cell::new(false));
        metadata.load({
            let loaded = loaded.clone();
            move || loaded.set(true)
        });
        world.pump_until(|| loaded.get());
        world.pump_until(|| world.game("Tetris").unwrap().genre().is_some());
        assert_eq!(
            world.game("Tetris").unwrap().genre(),
            Some(GenreId("puzzle/falling-blocks".into()))
        );
    }

    #[test]
    fn games_of_a_list_and_of_a_later_scan_get_their_own_ids() {
        let home = TestHome::new("online-ids");
        let client = Scripted::new(vec![agony_and_tetris()]);
        let world = World::start(home.path(), 0, Vec::new(), &client, true);
        world.pump_until(|| world.aminet().state() == SourceState::Ready);
        let folder = home.path().join("games");
        world.sources.set_scanner(move |_| {
            Scan::new(Found {
                folder: folder.clone(),
                titles: vec!["Turrican", "Lotus"],
            })
        });
        world.sources.rescan(&world.device());
        world.pump_until(|| world.titles().len() == 4);
        world.pump_until(|| world.device().state() == SourceState::Ready);
        let games = world.ctx.library.games().snapshot();
        let mut ids: Vec<GameId> = games.iter().map(|game| *game.id()).collect();
        let mut variants: Vec<VariantId> = games
            .iter()
            .flat_map(|game| game.variants().snapshot())
            .map(|variant| *variant.id())
            .collect();
        ids.sort();
        ids.dedup();
        variants.sort();
        variants.dedup();
        assert_eq!((ids.len(), variants.len()), (4, 4));
    }

    #[test]
    fn a_long_list_goes_into_the_library_in_parts() {
        let home = TestHome::new("online-parts");
        let entries = (0..120)
            .map(|n| entry(&format!("game/actio/G{n}.lha"), &format!("Game {n}"), None))
            .collect();
        let client = Scripted::new(vec![whole(entries)]);
        let world = World::start(home.path(), 0, Vec::new(), &client, false);
        let source = world.aminet();
        world.online.update(&source);
        // The games after each message, as the main loop applies them between frames.
        let mut counts = vec![0];
        let deadline = Instant::now() + Duration::from_secs(5);
        while matches!(source.state(), SourceState::Scanning { .. }) {
            assert!(Instant::now() < deadline, "timed out");
            world.ctx.jobs.wait(Some(Duration::from_millis(10)));
            world.ctx.jobs.pump(Duration::ZERO);
            world.ctx.turn.flush();
            counts.push(world.ctx.library.games().len());
            // Asking again while the parts go in fetches nothing.
            if counts.last() == Some(&50) {
                world.online.update(&source);
            }
        }
        let most = counts.windows(2).map(|pair| pair[1] - pair[0]).max();
        assert_eq!(most, Some(50), "games added by one message: {counts:?}");
        assert_eq!(world.titles().len(), 120);
        assert_eq!(client.fetches(), 1);
        drop(world);

        let world = World::start(home.path(), 1, Vec::new(), &client, false);
        assert_eq!(world.titles().len(), 120, "all parts are stored");
    }

    #[test]
    fn a_local_copy_found_later_joins_the_online_game() {
        let home = TestHome::new("online-later");
        let client = Scripted::new(vec![agony_and_tetris()]);
        let world = World::start(home.path(), 0, Vec::new(), &client, true);
        world.pump_until(|| world.aminet().state() == SourceState::Ready);
        assert_eq!(world.titles(), ["Agony", "Tetris"]);
        let agony = *world.game("Agony").unwrap().id();
        drop(world);

        let world = World::start(home.path(), 1, vec!["Agony"], &client, true);
        assert_eq!(world.titles(), ["Agony", "Tetris"]);
        assert_eq!(world.copies("Agony"), [SourceId::Device, aminet()]);
        let game = world.game("Agony").unwrap();
        assert_eq!(*game.id(), agony);
        assert_eq!(game.availability(), Availability::Local);
    }

    #[test]
    fn switch_off_hides_online_only_games() {
        let home = TestHome::new("online-switch");
        let client = Scripted::new(vec![agony_and_tetris()]);
        let world = World::start(home.path(), 0, vec!["Agony"], &client, false);
        world.update();
        let visibility = Visibility::new(world.ctx.library.sources());
        let (agony, tetris) = (world.game("Agony").unwrap(), world.game("Tetris").unwrap());
        assert!(visibility.allows(&agony));
        assert!(!visibility.allows(&tetris), "online only, switch on Local");
        visibility.show_online().set(true);
        assert!(visibility.allows(&agony) && visibility.allows(&tetris));

        // A source switched off in the settings leaves with its copies.
        let source = world.aminet();
        world.online.set_enabled(&source, false);
        world.pump_until(|| world.game("Tetris").is_none());
        assert!(!source.enabled());
        assert_eq!(world.titles(), ["Agony"]);
        assert_eq!(world.copies("Agony"), [SourceId::Device]);
        assert!(world.ctx.library.sources().position(&source).is_none());
        let off = world.ctx.settings.online.sources_off.value().get();
        assert_eq!(&*off, [OnlineKey("aminet".into())]);

        // Switched on, it comes back from the database without a fetch.
        world.online.set_enabled(&source, true);
        world.pump_until(|| world.game("Tetris").is_some());
        assert!(source.enabled());
        assert_eq!(world.copies("Agony"), [SourceId::Device, aminet()]);
        assert_eq!(client.fetches(), 1);
    }

    #[test]
    fn an_unreachable_source_shows_offline() {
        let home = TestHome::new("online-offline");
        let client = Scripted::new(vec![agony_and_tetris()]);
        let world = World::start(home.path(), 0, vec!["Agony"], &client, false);
        world.update();
        let notices = Rc::new(RefCell::new(Vec::new()));
        let _subscription = world.ctx.notices.events().subscribe({
            let notices = notices.clone();
            move |notice: &Notice| notices.borrow_mut().push(notice.kind.clone())
        });

        client.answer(vec![Err(SourceError::Http(HttpError::Offline))]);
        world.update();
        let source = world.aminet();
        assert_eq!(source.state(), SourceState::Offline);
        let (agony, tetris) = (world.game("Agony").unwrap(), world.game("Tetris").unwrap());
        assert_eq!(tetris.availability(), Availability::SourceOffline);
        assert_eq!(agony.availability(), Availability::Local);
        let remote = agony.variants().get(1).unwrap();
        assert_eq!(remote.availability(), Availability::SourceOffline);
        assert!(matches!(
            &notices.borrow()[..],
            [NoticeKind::SourceOffline { name }] if &**name == "Aminet"
        ));
        let job = world.ctx.jobs.history().get(0).unwrap();
        assert_eq!(job.state(), JobState::Failed(JobFailure::Offline));
        assert_eq!(world.titles(), ["Agony", "Tetris"], "the games stay");

        // An answer that is no list: the source is there, its list failed.
        client.answer(vec![Err(SourceError::Format("<html>".into()))]);
        world.update();
        assert!(matches!(
            source.state(),
            SourceState::Failed(SourceFailure::ListFailed(_))
        ));
        assert!(matches!(
            notices.borrow().last(),
            Some(NoticeKind::ListFailed { name }) if &**name == "Aminet"
        ));
        assert_eq!(
            tetris.availability(),
            Availability::Online { size: 100_000 }
        );

        client.answer(vec![Err(SourceError::Http(HttpError::Timeout))]);
        world.update();
        assert_eq!(tetris.availability(), Availability::SourceOffline);
        client.answer(vec![agony_and_tetris()]);
        world.update();
        assert_eq!(source.state(), SourceState::Ready);
        assert_eq!(
            tetris.availability(),
            Availability::Online { size: 100_000 }
        );
        assert_eq!(
            remote.availability(),
            Availability::Online { size: 100_000 }
        );
        assert_eq!(notices.borrow().len(), 3);
    }

    #[test]
    fn a_list_that_breaks_off_offers_to_fetch_it_again() {
        let home = TestHome::new("online-incomplete");
        let client = Scripted::new(vec![Err(SourceError::Http(HttpError::Incomplete))]);
        let world = World::start(home.path(), 0, Vec::new(), &client, false);
        let notices = Rc::new(RefCell::new(Vec::new()));
        let _subscription = world.ctx.notices.events().subscribe({
            let notices = notices.clone();
            move |notice: &Notice| notices.borrow_mut().push(notice.clone())
        });
        world.update();
        let source = world.aminet();
        assert!(matches!(
            source.state(),
            SourceState::Failed(SourceFailure::ListFailed(_))
        ));
        let notice = notices.borrow_mut().pop().expect("a notice");
        assert!(matches!(notice.kind, NoticeKind::ListFailed { .. }));
        let [NoticeAction::UpdateList(again)] = &notice.actions[..] else {
            panic!("{:?}", notice.actions);
        };
        assert!(Rc::ptr_eq(again, &source));
        client.answer(vec![agony_and_tetris()]);
        world.online.update(again);
        world.pump_until(|| source.state() == SourceState::Ready);
        assert_eq!(world.titles(), ["Agony", "Tetris"]);
    }

    #[test]
    fn lists_are_fetched_once_confirmed_when_due() {
        let home = TestHome::new("online-due");
        let client = Scripted::new(vec![agony_and_tetris()]);
        let world = World::start(home.path(), 0, Vec::new(), &client, false);
        assert_eq!(world.aminet().state(), SourceState::Connected);
        assert_eq!(
            client.fetches(),
            0,
            "nothing is fetched before the user agrees"
        );
        drop(world);

        // Updates by hand only: confirmed, nothing is fetched on its own.
        let world = World::start(home.path(), 0, Vec::new(), &client, false);
        let online = &world.ctx.settings.online;
        online.list_updates.set(ListUpdates::ByHand);
        online.confirmed.set(true);
        world.pump_until(|| world.ctx.jobs.running().is_empty());
        assert_eq!(client.fetches(), 0);
        world.online.update_lists();
        world.pump_until(|| world.aminet().state() == SourceState::Ready);
        assert_eq!(client.fetches(), 1);
        online.list_updates.set(ListUpdates::Weekly);
        world.pump_until(|| world.ctx.jobs.running().is_empty());
        assert_eq!(client.fetches(), 1, "the list is new");
        drop(world);

        let world = World::start(home.path(), 6, Vec::new(), &client, true);
        assert_eq!(client.fetches(), 1);
        drop(world);
        let world = World::start(home.path(), 7, Vec::new(), &client, true);
        world.pump_until(|| client.fetches() == 2);
        world.pump_until(|| world.aminet().state() == SourceState::Ready);
        assert_eq!(world.titles(), ["Agony", "Tetris"]);
    }

    #[test]
    fn changed_and_vanished_entries() {
        let home = TestHome::new("online-changes");
        let zool = entry("game/jump/Zool.adf", "Zool", Some(1992));
        let mut first = agony_and_tetris().unwrap();
        first.entries.push(zool);
        let client = Scripted::new(vec![Ok(first)]);
        let world = World::start(home.path(), 0, Vec::new(), &client, false);
        world.update();
        assert_eq!(world.titles(), ["Agony", "Tetris", "Zool"]);
        let stored = world.stored();
        assert_eq!(stored.len(), 3);
        let tetris = world.game("Tetris").unwrap().variants().get(0).unwrap();

        // No changes: nothing happens.
        client.answer(vec![Ok(Catalog {
            entries: Vec::new(),
            complete: false,
            state: ListState {
                fetched: Timestamp(START + 60),
                marker: Some("\"etag\"".into()),
            },
        })]);
        world.update();
        assert_eq!(world.titles(), ["Agony", "Tetris", "Zool"]);
        assert_eq!(world.aminet().list_age(), Some(Timestamp(START + 60)));

        // Fetched again, Agony is the same, Tetris has a new title, Zool is gone.
        let mut agony = entry("game/actio/Agony.adf", "Agony", Some(1992));
        agony.record.fetched = Timestamp(START + 120);
        let deluxe = entry("game/think/Tetris.lha", "Tetris Deluxe", None);
        client.answer(vec![whole(vec![agony, deluxe.clone()])]);
        world.update();
        assert_eq!(world.titles(), ["Agony", "Tetris Deluxe"]);
        let moved = world
            .game("Tetris Deluxe")
            .unwrap()
            .variants()
            .get(0)
            .unwrap();
        assert_eq!(moved.id(), tetris.id(), "the copy keeps its id");
        assert_eq!(moved.name().title, "Tetris Deluxe");
        let stored_now = world.stored();
        assert_eq!(stored_now.len(), 2);
        assert_eq!(
            stored_now[0], stored[0],
            "an unchanged entry is not written"
        );
        assert_eq!(stored_now[1].entry, deluxe);
        assert_eq!(world.aminet().game_count(), 2);
    }

    #[test]
    fn entries_become_copies_with_their_media_and_hints() {
        let mut cd = entry("12/Speedball.zip", "Speedball 2", Some(1991));
        cd.files[0].format = Some(Format::Cd);
        cd.machine = Some(MachineProfile::Cd32);
        cd.record.publisher = Some("The Bitmap Brothers".into());
        let row = cd.variant_row(VariantId(7));
        let Media::Cd(image) = &row.media else {
            panic!("{:?}", row.media);
        };
        assert_eq!(image.system, AmigaModel::Cd32);
        assert_eq!(image.file.path.as_str(), "12/Speedball.zip");
        assert_eq!(row.name.title, "Speedball 2");
        assert_eq!(row.name.year, Some(Year(1991)));
        let (origin, hints) = &row.settings[0];
        assert_eq!(
            *origin,
            SettingOrigin::GameDatabase(ProviderId("aminet".into()))
        );
        assert!(hints.contains(&(SettingKey::Model, SettingValue::Model(AmigaModel::Cd32))));

        // An archive to be installed is a hard file; files without a size count nothing.
        let mut program = entry("game/misc/Tool.lha", "Tool", None);
        program.files[0].format = None;
        program.files[0].size = None;
        program.record.settings.push((
            SettingKey::HardDriveUse,
            SettingValue::HardDriveUse(HardDriveUse::Installable),
        ));
        let row = program.variant_row(VariantId(8));
        assert_eq!(row.media.format(), Format::HardFile);
        assert_eq!(row.media.size(), 0);

        // archive.org lists no files: its items are disk images.
        let mut item = entry("Agony_1992_Psygnosis", "Agony", Some(1992));
        item.files.clear();
        item.record.title = None;
        assert_eq!(
            item.variant_row(VariantId(9)).media.format(),
            Format::Floppy
        );
        let game = item.game_row(GameId(3), item.game_key(), Timestamp(START));
        assert_eq!(&*game.title, "Agony_1992_Psygnosis");
        let numbered = entry("x", "Lotus 2", None);
        let row = numbered.game_row(GameId(4), numbered.game_key(), Timestamp(START));
        assert_eq!(&*row.sort_title, "lotus 00002");
    }
}
