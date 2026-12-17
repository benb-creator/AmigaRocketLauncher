//! The domain: value types (plain data, `Send`, `serde`) and observable objects (`Rc`, main thread). No I/O.

pub mod browse;
pub mod details;
pub mod emulator_settings;
pub mod game;
pub mod library;
pub mod rom;
pub mod source;
pub mod value;
pub mod variant;

pub use browse::*;
pub use details::{Candidate, Details, DetailsChange, DetailsState};
pub use emulator_settings::{EmulatorSettings, EmulatorSettingsChange};
pub use game::{Game, GameChange};
pub use library::Library;
pub use rom::{KickstartRom, RomLack, RomSet};
pub use source::{ScanState, Source, SourceChange, SourceFailure, SourceKind, SourceState};
pub use value::*;
pub use variant::{Variant, VariantChange};
