//! The words of what ARL knows about a game folder or a stick (`ux.md` 2.14): what a stick is
//! prepared for, and whether the games were scanned, in full words or the short form, each with its
//! colour. Settings, the prepare flow, View › Sources, the Folders tree and the first start use them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use arl_core::{App, Job, JobKind, JobState, JobSubject, PreparedFor, StickContent};
use arl_media::Colour;
use arl_model::{Language, ScanState, Source, SourceId, StickId, Timestamp};
use arl_observable::List;

use crate::texts::{Texts, Word};
use crate::theme;
use crate::widget::activity::JobWords;
use crate::widget::progress::Moment;

/// A line of state in its colour.
pub type StateLine = (String, Colour);

/// The state words of folders and sticks.
pub struct StateWords {
    app: Rc<App>,
    texts: Texts,
    jobs: JobWords,
    /// What each stick is prepared for and when it was read: reading a stick takes a moment, so a
    /// list that changes often reads it at most every few seconds.
    contents: RefCell<HashMap<SourceId, (Option<StickContent>, Instant)>>,
}

impl StateWords {
    /// A stick is read again after this long.
    const FRESH: Duration = Duration::from_secs(5);

    pub fn new(app: &Rc<App>, language: Language) -> StateWords {
        StateWords {
            app: app.clone(),
            texts: Texts::new(language),
            jobs: JobWords::new(app, language),
            contents: RefCell::default(),
        }
    }

    /// What `stick` is prepared for; `full` adds when and how many games where there is room
    /// ("Prepared for the THEA1200: ARL · 3 days ago · 212 games").
    pub fn prepared(&self, stick: &Source, full: bool) -> StateLine {
        let texts = &self.texts;
        if let Some(job) = self.preparation(stick.id()) {
            let percent = self.jobs.moment(&job).share.map_or(0, Moment::percent);
            let percent = texts.fill(Word::Percent, &[&percent.to_string()]);
            return (texts.fill(Word::BeingPrepared, &[&percent]), theme::ACCENT);
        }
        let Some(content) = self.content(stick) else {
            return (texts.get(Word::LeftUntouched).into(), theme::TEXT_FAINT);
        };
        let colour = match content.prepared {
            PreparedFor::Nothing => theme::TEXT_FAINT,
            PreparedFor::NotFinished => theme::ERROR,
            _ => theme::TEXT_DIM,
        };
        let (now, offset) = self.now();
        let words = texts.prepared(&content, now, offset);
        // The short form is the state alone.
        let words = match full {
            true => words,
            false => words
                .split(Texts::DOT)
                .next()
                .unwrap_or_default()
                .to_owned(),
        };
        (words, colour)
    }

    /// Whether the games of a game folder or stick in use were scanned, in full words or the short
    /// form.
    pub fn scan(&self, source: &Source, full: bool) -> StateLine {
        self.scan_words(&self.app.sources().scan_state(source), source.id(), full)
    }

    /// The scan state of one of the user's game folders, in full words.
    pub fn folder(&self, folder: &Path) -> StateLine {
        let state = self.app.sources().folder_scan(folder);
        self.scan_words(&state, &SourceId::Device, true)
    }

    /// A stick in use that is not plugged in, with when it was scanned and its games.
    pub fn away(&self, stick: &StickId) -> StateLine {
        let state = self.app.sources().away_scan(stick);
        self.scan_words(&state, &SourceId::Stick(*stick), true)
    }

    fn scan_words(&self, state: &ScanState, id: &SourceId, full: bool) -> StateLine {
        let texts = &self.texts;
        let colour = match state {
            ScanState::Scanning { .. } => theme::ACCENT,
            ScanState::NotFinished { .. } => theme::ERROR,
            ScanState::Never | ScanState::NotPluggedIn { .. } => theme::TEXT_FAINT,
            ScanState::Waiting | ScanState::Scanned { .. } => theme::TEXT_DIM,
        };
        let percent =
            |share: f32| texts.fill(Word::Percent, &[&Moment::percent(share).to_string()]);
        // In full, a running scan says its step: "Scanning · 62 % · Reading 1,197 of 1,930 game
        // files · about 2 min left".
        let job = (matches!(state, ScanState::Scanning { .. }) && full)
            .then(|| self.scan_job(id))
            .flatten();
        if let Some(job) = job {
            let moment = self.jobs.moment(&job);
            let mut parts = vec![texts.get(Word::ScanningNow).to_owned()];
            parts.extend(moment.share.map(percent));
            parts.push(moment.step);
            parts.extend(moment.left.map(|left| texts.left(Some(left))));
            return (parts.join(Texts::DOT), colour);
        }
        let words = match (state, full) {
            (_, true) => {
                let (now, offset) = self.now();
                texts.scan_state(state, now, offset)
            }
            (ScanState::Never, false) => texts.get(Word::NeverScannedShort).to_owned(),
            (ScanState::Waiting, false) => texts.get(Word::Queued).to_owned(),
            (ScanState::Scanning { done, total }, false) => {
                let share = total
                    .filter(|&total| total > 0)
                    .map(|total| *done as f32 / total as f32);
                match share {
                    Some(share) => texts.fill(Word::ScanningShort, &[&percent(share)]),
                    None => texts.get(Word::ScanningNow).to_lowercase(),
                }
            }
            (ScanState::Scanned { games, .. }, false) => texts.games(*games),
            (ScanState::NotFinished { games }, false) => {
                texts.fill(Word::ScanNotFinishedShort, &[&texts.games(*games)])
            }
            (ScanState::NotPluggedIn { .. }, false) => texts.get(Word::NotPluggedIn).into(),
        };
        (words, colour)
    }

    /// Now in local time (seconds since 1970 in the local time zone), and the seconds the time zone
    /// is ahead of UTC, as `Texts::when` takes them.
    fn now(&self) -> (Timestamp, i64) {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let now = seconds.as_secs() as i64;
        let offset = self.app.utc_offset(now);
        (Timestamp(now + offset), offset)
    }

    /// What `stick` is prepared for, read at most every `FRESH`.
    fn content(&self, stick: &Source) -> Option<StickContent> {
        let now = Instant::now();
        let mut contents = self.contents.borrow_mut();
        if let Some((content, read)) = contents.get(stick.id())
            && now.duration_since(*read) < Self::FRESH
        {
            return *content;
        }
        let content = self.app.stick_prep().content(stick);
        contents.insert(stick.id().clone(), (content, now));
        content
    }

    /// The preparation of this stick that runs now.
    fn preparation(&self, id: &SourceId) -> Option<Rc<Job>> {
        let job = self.app.stick_prep().job().get()?;
        let running = !matches!(
            job.state(),
            JobState::Done | JobState::Failed(_) | JobState::Cancelled
        );
        let subject = JobSubject::Source(id.clone());
        (running && *job.can_cancel() && *job.subject() == subject).then_some(job)
    }

    /// The scan of this source that runs now.
    fn scan_job(&self, id: &SourceId) -> Option<Rc<Job>> {
        let subject = JobSubject::Source(id.clone());
        (self.app.jobs().running().snapshot().into_iter())
            .find(|job| *job.kind() == JobKind::Scan && *job.subject() == subject)
    }
}
