// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::path::{Path, PathBuf};

/// The install tree: the program, `data/`, `emulator/`, `amiga/`, `licences/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Install {
    pub root: PathBuf,
    /// `<root>/data`; in development `assets/` of the repository.
    pub data: PathBuf,
}

impl Install {
    /// The tree with `data/` in its usual place.
    pub fn at(root: PathBuf) -> Install {
        Install { data: root.join("data"), root }
    }

    /// Finds the tree from the executable's path; `root` (`ARL_INSTALL`) overrides it.
    pub fn locate(root: Option<&Path>) -> Install {
        todo!()
    }
}
