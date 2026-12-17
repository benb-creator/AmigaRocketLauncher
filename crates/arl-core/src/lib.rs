//! The logic: the `App` facade and its services. Main-thread halves hold observable objects;
//! worker tasks get plain data and send plain data back through `Jobs`.

pub mod app;
pub mod context;
pub mod covers;
pub mod downloads;
pub mod install;
pub mod jobs;
pub mod launch;
pub mod metadata;
pub mod notices;
pub mod online;
pub mod roms;
pub mod scan;
pub mod session;
pub mod settings;
pub mod sources;
pub mod stick_prep;
pub mod sync;
mod whd_install;
pub mod whdload_kit;

pub use app::{App, Network, Startup};
/// Emulator types that the launcher's API hands out; the UI does not depend on `arl-emulator`.
pub use arl_emulator::{StartFailure, WhdloadFailure, WhdloadState};
/// What `App::power` does; the UI does not depend on `arl-platform`.
pub use arl_platform::PowerAction;
pub use context::{
    Arguments, Context, DatabasePlace, DeviceClass, DeviceProfile, DisplayBackend, EmulatorKind,
    Environment,
};
pub use downloads::{Download, DownloadChange, Downloads};
pub use install::Install;
pub use jobs::{
    Db, Estimate, Feed, Job, JobChange, JobCounts, JobEnd, JobFailure, JobId, JobKind, JobSpec,
    JobState, JobSubject, JobSummary, Jobs, Lane, Priority, Progress, Stage, Task, TaskContext,
    WaitReason,
};
pub use launch::{Hints, Launch, LaunchCheck, LaunchOutcome, LaunchPhase, Launcher, Step};
pub use metadata::{Metadata, RefetchEstimate, Scope};
pub use notices::{
    Notice, NoticeAction, NoticeKind, Notices, Prompt, PromptChange, PromptChoice, PromptKind,
};
pub use online::Online;
pub use roms::Roms;
pub use scan::Scanner;
pub use session::Session;
pub use settings::{
    AnySetting, ChosenStick, ConfirmButton, ControllerSettings, EmulationSettings, LibrarySettings,
    ListUpdates, Motion, OnlineSettings, Picture, ScreenSettings, Setting, SettingText,
    SettingValue, Settings, SystemSettings,
};
pub use sources::{EjectRefusal, Sources};
pub use stick_prep::{
    GameArt, GamePictures, OldDrawer, PrepFloppies, PrepFolders, PrepObstacle, PrepPlan,
    PrepResult, PrepTarget, PreparedFor, StartHook, StartObstacle, StickContent, StickLook,
    StickPainter, StickPrep,
};
pub use sync::{Scan, ScanEnd, ScanOrder};
