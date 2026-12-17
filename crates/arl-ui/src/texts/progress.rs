//! The words of progress, of what a stick is prepared for and of scans (`ux.md` 2.14–2.16): the
//! same in the window and in the terminal tool.

use std::time::Duration;

use arl_core::{
    Job, JobState, PrepObstacle, PreparedFor, Stage, StartObstacle, StickContent, WaitReason,
};
use arl_model::{ScanState, Timestamp};

use super::{Texts, Word};
use crate::screen::details::Named;

impl Texts {
    /// Between the parts of a line.
    pub const DOT: &str = " · ";

    /// A number with its digits grouped: "2,431".
    pub fn number(&self, number: u64) -> String {
        let digits = number.to_string();
        let mut text = String::with_capacity(digits.len() + digits.len() / 3);
        for (at, digit) in digits.chars().enumerate() {
            if at > 0 && (digits.len() - at).is_multiple_of(3) {
                text.push(',');
            }
            text.push(digit);
        }
        text
    }

    /// "1 game", "2,431 games".
    pub fn games(&self, count: u32) -> String {
        match count {
            1 => self.get(Word::OneGame).into(),
            _ => self.fill(Word::Games, &[&self.number(count.into())]),
        }
    }

    /// A size in decimal units, as sticks are sold: "350 MB", "14.2 GB".
    pub fn size(&self, bytes: u64) -> String {
        const GIGA: f64 = 1e9;
        const MEGA: f64 = 1e6;
        let bytes = bytes as f64;
        match bytes >= GIGA {
            true => self.fill(Word::Gigabytes, &[&format!("{:.1}", bytes / GIGA)]),
            false => self.fill(Word::Megabytes, &[&format!("{:.0}", (bytes / MEGA).ceil())]),
        }
    }

    /// The step in words, "Copying 37 of 212 games"; none for a job that names no step.
    pub fn stage(&self, stage: Stage) -> Option<String> {
        let count = |word, done: u32, total: u32| {
            self.fill(
                word,
                &[&self.number(done.into()), &self.number(total.into())],
            )
        };
        let word = match stage {
            Stage::Working => return None,
            Stage::Listing { files } => {
                return Some(self.fill(Word::StageListing, &[&self.number(files.into())]));
            }
            Stage::Reading { done, total } => return Some(count(Word::StageReading, done, total)),
            Stage::Checking { done, total } => {
                return Some(count(Word::StageChecking, done, total));
            }
            Stage::Copying { done, total } => return Some(count(Word::StageCopying, done, total)),
            Stage::Converting { done, total } => {
                return Some(count(Word::StageConverting, done, total));
            }
            Stage::Drawing { done, total } => return Some(count(Word::StageDrawing, done, total)),
            Stage::GettingInstalls { done, total } => {
                return Some(count(Word::StageInstalls, done, total));
            }
            Stage::ReadingStick => Word::StageReadingStick,
            Stage::GettingWhdload => Word::StageWhdload,
            Stage::WritingLists => Word::StageLists,
            Stage::CopyingArl => Word::StageArl,
            Stage::AddingToWorkbench => Word::StageWorkbench,
            Stage::Finishing => Word::StageFinishing,
        };
        Some(self.get(word).into())
    }

    /// A clock: "0:42", "4:10", "1:04:10".
    pub fn clock(&self, time: Duration) -> String {
        let seconds = time.as_secs();
        let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        match hours {
            0 => format!("{minutes}:{seconds:02}"),
            _ => format!("{hours}:{minutes:02}:{seconds:02}"),
        }
    }

    /// The time left, rounded and in words: "about 7 min left"; never "0 min".
    pub fn left(&self, left: Option<Duration>) -> String {
        let Some(left) = left else {
            return self.get(Word::WorkingOutLeft).into();
        };
        let minutes = left.as_secs_f64() / 60.0;
        // Whole minutes up to 10, steps of 5 up to an hour, then steps of 10.
        let rounded = match minutes {
            _ if minutes < 1.0 => return self.get(Word::UnderAMinuteLeft).into(),
            _ if minutes < 9.5 => minutes.round().max(1.0),
            _ if minutes < 57.5 => (minutes / 5.0).round() * 5.0,
            _ => (minutes / 10.0).round() * 10.0,
        } as u64;
        match (rounded / 60, rounded % 60) {
            (0, minutes) => self.fill(Word::MinutesLeft, &[&minutes.to_string()]),
            (hours, 0) => self.fill(Word::HoursLeft, &[&hours.to_string()]),
            (hours, minutes) => self.fill(
                Word::HoursMinutesLeft,
                &[&hours.to_string(), &minutes.to_string()],
            ),
        }
    }

    /// A job's progress in one line: "14 % · Copying 37 of 212 games · 1:10 so far · about 7 min
    /// left". The percentage is rounded down: 100 % only once the job is done.
    pub fn progress(&self, job: &Job) -> String {
        let progress = job.progress();
        let state = job.state();
        let mut parts = Vec::new();
        if let Some(total) = progress.total.filter(|total| *total > 0) {
            let percent = match state {
                JobState::Done => 100,
                _ => (progress.done.min(total) * 100 / total).min(99),
            };
            parts.push(self.fill(Word::Percent, &[&percent.to_string()]));
        }
        parts.extend(self.stage(progress.stage));
        match state {
            JobState::Paused => parts.push(self.get(Word::Paused).into()),
            JobState::Queued | JobState::Waiting(WaitReason::Queue) => {
                parts.push(self.get(Word::Queued).into())
            }
            JobState::Waiting(WaitReason::Offline) => {
                parts.push(self.get(Word::WaitingOffline).into())
            }
            JobState::Waiting(WaitReason::AskingSlowly) => {
                parts.push(self.get(Word::WaitingSlowly).into())
            }
            _ => {
                parts.push(self.fill(Word::SoFar, &[&self.clock(job.elapsed())]));
                if !state.is_ended() {
                    let left = progress.total.and_then(|_| job.left());
                    parts.push(self.left(left));
                }
            }
        }
        parts.join(Self::DOT)
    }

    /// When something was, both times local (seconds since 1970 in the local time zone): "just
    /// now", "12 min ago", "today 14:32", "yesterday 14:32", "3 days ago", "12 Dec 2026".
    pub fn when(&self, at: Timestamp, now: Timestamp) -> String {
        const DAY: i64 = 86_400;
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let ago = now.0 - at.0;
        let days = now.0.div_euclid(DAY) - at.0.div_euclid(DAY);
        let time = || {
            let seconds = at.0.rem_euclid(DAY);
            format!("{}:{:02}", seconds / 3600, seconds / 60 % 60)
        };
        match (ago, days) {
            (..60, _) => self.get(Word::JustNow).into(),
            (..3600, _) => self.fill(Word::MinutesAgo, &[&(ago / 60).to_string()]),
            (_, 0) => self.fill(Word::TodayAt, &[&time()]),
            (_, 1) => self.fill(Word::YesterdayAt, &[&time()]),
            (_, 2..=6) => self.fill(Word::DaysAgo, &[&days.to_string()]),
            _ => {
                // Days since 1970 to a civil date (Howard Hinnant's algorithm).
                let z = at.0.div_euclid(DAY) + 719_468;
                let era = z.div_euclid(146_097);
                let day_of_era = z - era * 146_097;
                let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524
                    - day_of_era / 146_096)
                    / 365;
                let day_of_year =
                    day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
                let month = (5 * day_of_year + 2) / 153;
                let day = day_of_year - (153 * month + 2) / 5 + 1;
                let month = if month < 10 { month + 3 } else { month - 9 };
                let year = year_of_era + era * 400 + i64::from(month <= 2);
                format!("{day} {} {year}", MONTHS[month as usize - 1])
            }
        }
    }

    /// What a stick is prepared for; when and how many games where known: "Prepared for the
    /// THEA1200: ARL · 3 days ago · 212 games". `now` is local, as for `when`; `offset` turns the
    /// stick's time into local time.
    pub fn prepared(&self, content: &StickContent, now: Timestamp, offset: i64) -> String {
        let word = match content.prepared {
            PreparedFor::Both => Word::PreparedBoth,
            PreparedFor::Arl => Word::PreparedArl,
            PreparedFor::Carousel => Word::PreparedCarousel,
            PreparedFor::Nothing => return self.get(Word::NotPrepared).into(),
            PreparedFor::NotFinished => return self.get(Word::PreparationNotFinished).into(),
        };
        let mut parts = vec![self.get(word).to_string()];
        parts.extend((content.at).map(|at| self.when(Timestamp(at.0 + offset), now)));
        parts.push(self.games(content.games));
        parts.join(Self::DOT)
    }

    /// Whether a game folder or stick was scanned, in full words: "Scanned today 14:32 · 412
    /// games". Times as for `prepared`.
    pub fn scan_state(&self, state: &ScanState, now: Timestamp, offset: i64) -> String {
        match state {
            ScanState::Never => self.get(Word::NeverScanned).into(),
            ScanState::Waiting => self.get(Word::WaitingToBeScanned).into(),
            ScanState::Scanning { done, total } => {
                let mut parts = vec![self.get(Word::ScanningNow).to_string()];
                if let Some(total) = total.filter(|total| *total > 0) {
                    let percent = (u64::from(*done) * 100 / u64::from(total)).min(99);
                    parts.push(self.fill(Word::Percent, &[&percent.to_string()]));
                }
                parts.join(Self::DOT)
            }
            ScanState::Scanned { at, games } => {
                let when = self.when(Timestamp(at.0 + offset), now);
                let scanned = self.fill(Word::ScannedAt, &[&when]);
                [scanned, self.games(*games)].join(Self::DOT)
            }
            ScanState::NotFinished { games } => {
                self.fill(Word::ScanNotFinished, &[&self.games(*games)])
            }
            ScanState::NotPluggedIn { at: None, .. } => self.get(Word::NotPluggedIn).into(),
            ScanState::NotPluggedIn {
                at: Some(at),
                games,
            } => {
                let when = self.when(Timestamp(at.0 + offset), now);
                let away = self.fill(Word::NotPluggedInScanned, &[&when]);
                [away, self.games(*games)].join(Self::DOT)
            }
        }
    }

    /// The row of a reason why games are not on the stick (`ux.md` 2.16).
    pub fn prep_reason(&self, obstacle: PrepObstacle) -> String {
        self.get(match obstacle {
            PrepObstacle::OnlineOnly => Word::ReasonOnline,
            PrepObstacle::UnsupportedImage => Word::ReasonImage,
            PrepObstacle::UnsupportedWhdload => Word::ReasonWhdloadPacking,
            PrepObstacle::EncryptedDms => Word::ReasonEncrypted,
            PrepObstacle::TooLarge => Word::ReasonFilesTooLarge,
            PrepObstacle::Unreadable => Word::ReasonUnreadable,
            PrepObstacle::TooMany => Word::ReasonTooMany,
        })
        .into()
    }

    /// The row of a reason why games can't start on the THEA1200 (`ux.md` 2.16).
    pub fn start_reason(&self, obstacle: StartObstacle) -> String {
        let word = match obstacle {
            StartObstacle::FloppiesWithoutInstall => Word::ReasonFloppies,
            StartObstacle::OwnLoader => Word::ReasonOwnLoader,
            StartObstacle::NeedsRawDic => Word::ReasonRawDic,
            StartObstacle::InstallMethod => Word::ReasonInstallMethod,
            StartObstacle::TooFewDisks => Word::ReasonTooFewDisks,
            StartObstacle::DisksDiffer => Word::ReasonDisksDiffer,
            StartObstacle::DisksOnStick => Word::ReasonDisksOnStick,
            StartObstacle::CopyProtected => Word::ReasonCopyProtected,
            StartObstacle::CdWithoutInstall => Word::ReasonCd,
            StartObstacle::HardFile => Word::ReasonHardFile,
            StartObstacle::Kickstart(Some(version)) => {
                return self.fill(Word::ReasonKickstart, &[version.name()]);
            }
            StartObstacle::Kickstart(None) => Word::ReasonAnyKickstart,
            StartObstacle::NoKickstarts => Word::ReasonNoKickstarts,
            StartObstacle::Unreadable => Word::ReasonUnreadable,
            StartObstacle::FailedOnDevice => Word::ReasonFailed,
        };
        self.get(word).into()
    }
}

#[cfg(test)]
mod tests {
    use arl_model::Language;

    use super::*;

    fn texts() -> Texts {
        Texts::new(Language(*b"en"))
    }

    #[test]
    fn steps_and_counts_read_as_the_design_says() {
        let texts = texts();
        let copying = Stage::Copying {
            done: 37,
            total: 1212,
        };
        assert_eq!(texts.stage(copying).unwrap(), "Copying 37 of 1,212 games");
        assert_eq!(
            texts.stage(Stage::Listing { files: 12_400 }).unwrap(),
            "Listing files · 12,400 so far"
        );
        assert_eq!(texts.stage(Stage::Working), None);
        assert_eq!(texts.games(1), "1 game");
        assert_eq!(texts.size(21_400_000_000), "21.4 GB");
    }

    #[test]
    fn the_time_left_is_rounded_and_never_zero() {
        let texts = texts();
        let left = |seconds: u64| texts.left(Some(Duration::from_secs(seconds)));
        assert_eq!(left(20), "less than a minute left");
        assert_eq!(left(61), "about 1 min left");
        assert_eq!(left(7 * 60 + 10), "about 7 min left");
        assert_eq!(left(23 * 60), "about 25 min left");
        assert_eq!(left(80 * 60 + 100), "about 1 h 20 min left");
        assert_eq!(left(119 * 60), "about 2 h left");
        assert_eq!(texts.left(None), "working out the time left");
        assert_eq!(texts.clock(Duration::from_secs(42)), "0:42");
        assert_eq!(texts.clock(Duration::from_secs(3850)), "1:04:10");
    }

    #[test]
    fn when_is_near_in_words_and_far_as_a_date() {
        let texts = texts();
        // 2026-12-17 14:32 and 2026-12-12 08:00.
        let now = Timestamp(1_797_517_920);
        let ago = |seconds: i64| texts.when(Timestamp(now.0 - seconds), now);
        assert_eq!(ago(10), "just now");
        assert_eq!(ago(12 * 60), "12 min ago");
        assert_eq!(ago(3 * 3600), "today 11:32");
        assert_eq!(ago(24 * 3600), "yesterday 14:32");
        assert_eq!(ago(3 * 86_400), "3 days ago");
        assert_eq!(ago(10 * 86_400), "7 Dec 2026");
    }

    #[test]
    fn a_stick_s_state_names_when_and_its_games() {
        let texts = texts();
        let now = Timestamp(1_797_517_920);
        let content = StickContent {
            prepared: PreparedFor::Arl,
            at: Some(Timestamp(now.0 - 3 * 86_400)),
            games: 212,
            started: false,
        };
        assert_eq!(
            texts.prepared(&content, now, 0),
            "Prepared for the THEA1200: ARL · 3 days ago · 212 games"
        );
        let scanned = ScanState::Scanned {
            at: Timestamp(now.0 - 600),
            games: 412,
        };
        assert_eq!(
            texts.scan_state(&scanned, now, 0),
            "Scanned 10 min ago · 412 games"
        );
        assert_eq!(
            texts.scan_state(&ScanState::NotFinished { games: 212 }, now, 0),
            "Scan not finished · 212 games so far"
        );
        let away = ScanState::NotPluggedIn {
            at: Some(Timestamp(now.0 - 3 * 86_400)),
            games: 412,
        };
        assert_eq!(
            texts.scan_state(&away, now, 0),
            "Not plugged in · scanned 3 days ago · 412 games"
        );
        let never = ScanState::NotPluggedIn { at: None, games: 0 };
        assert_eq!(texts.scan_state(&never, now, 0), "Not plugged in");
    }
}
