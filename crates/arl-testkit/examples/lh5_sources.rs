//! Writes the files of each `Lh5Sample` into `<folder>/level0`, `level1` and `level2`, to make
//! the checked-in `-lh5-` archives again (see `Lh5Sample`).

use std::fs;
use std::path::PathBuf;

use arl_testkit::Lh5Sample;

fn main() {
    let folder = PathBuf::from(
        std::env::args()
            .nth(1)
            .expect("usage: lh5_sources <folder>"),
    );
    for sample in Lh5Sample::ALL {
        for (path, data) in sample.files() {
            let full = folder.join(format!("level{}", sample.level())).join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, data).unwrap();
        }
    }
}
