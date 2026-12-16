//! Writes the sample stick of `StickTree::add_sample()` into a folder, e.g. to try the program
//! on a prepared folder as stick.

use std::path::PathBuf;

use arl_testkit::StickTree;

fn main() {
    let folder = PathBuf::from(
        std::env::args()
            .nth(1)
            .expect("usage: sample_stick <folder>"),
    );
    StickTree::at(&folder).add_sample();
}
