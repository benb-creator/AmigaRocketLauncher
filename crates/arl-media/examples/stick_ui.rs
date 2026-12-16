//! Writes the fonts, icons and shapes of the stick's `ARL/ui/` from the repository's assets into a
//! folder, as stick preparation makes them, for the THEA1200 front end's `make shots` and local
//! runs: `cargo run -p arl-media --example stick_ui -- <folder>`.

use std::fs;
use std::path::{Path, PathBuf};

use arl_media::{Arlf, FontSet};

fn main() {
    let folder = PathBuf::from(std::env::args().nth(1).expect("usage: stick_ui <folder>"));
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let fonts = FontSet::load(&assets.join("fonts")).expect("the bundled fonts");
    let files = Arlf::ui(&fonts, &assets.join("ui/icons")).expect("the bundled icons");
    fs::create_dir_all(&folder).expect("the folder");
    for (name, file) in files {
        fs::write(folder.join(name), file.encode()).expect("a written file");
    }
}
