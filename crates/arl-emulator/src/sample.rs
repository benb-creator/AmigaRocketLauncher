//! Plans for the tests of this crate.

use std::path::PathBuf;

use arl_model::{GameId, Machine, VariantId};

use crate::{GameScreen, LaunchMedia, LaunchPlan, SaveFolders};

/// A plan on a kiosk with ROMs and save folders on a stick at `/stick`.
pub fn plan(machine: Machine, media: LaunchMedia) -> LaunchPlan {
    LaunchPlan {
        game: GameId(1),
        variant: VariantId(1),
        machine,
        roms: vec![PathBuf::from("/stick/Kickstarts/kick.rom")],
        rom_folder: PathBuf::from("/stick/Kickstarts"),
        media,
        overrides: Vec::new(),
        saves: SaveFolders {
            whdload: PathBuf::from("/stick/.arl/saves/whdload"),
            states: PathBuf::from("/stick/.arl/saves/states"),
            screenshots: PathBuf::from("/stick/.arl/saves/screenshots"),
            configs: PathBuf::from("/stick/.arl/emulator/conf"),
            disks: PathBuf::from("/stick/.arl/saves/disks"),
        },
        needs_whdload: false,
        amiga_drawer: None,
        pads: vec!["THEGamepad".to_string()],
        controls: Vec::new(),
        screen: GameScreen::Kiosk,
    }
}
