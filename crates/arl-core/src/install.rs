use std::fs;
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
        Install {
            data: root.join("data"),
            root,
        }
    }

    /// Finds the tree from the executable's path; `root` (`ARL_INSTALL`) overrides it.
    pub fn locate(root: Option<&Path>) -> Install {
        let install = match root {
            Some(root) => Install::development(root),
            None => Install::of_program(&std::env::current_exe().unwrap_or_default()),
        };
        if !install.fonts().is_dir() {
            log::warn!("no fonts in {}", install.data.display());
        }
        install
    }

    /// `<root>/data`, or `<root>/assets` in a repository.
    fn development(root: &Path) -> Install {
        let assets = root.join("assets");
        if !root.join("data").is_dir() && assets.is_dir() {
            Install {
                root: root.to_path_buf(),
                data: assets,
            }
        } else {
            Install::at(root.to_path_buf())
        }
    }

    /// The folder of the program; on macOS `Contents/Resources` beside the program's `Contents/MacOS`.
    /// A development build without a tree uses the repository it was built from.
    fn of_program(program: &Path) -> Install {
        let folder = program.parent().unwrap_or(Path::new("."));
        let resources = folder.with_file_name("Resources");
        if let Some(root) = [folder, &resources]
            .into_iter()
            .find(|root| root.join("data").is_dir())
        {
            return Install::at(root.to_path_buf());
        }
        if cfg!(debug_assertions) {
            let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            if repository.join("assets").is_dir() {
                return Install::development(&repository);
            }
        }
        Install::at(folder.to_path_buf())
    }

    /// `Inter-Regular.ttf`, `Inter-SemiBold.ttf`, `BarlowCondensed-SemiBold.ttf`.
    pub fn fonts(&self) -> PathBuf {
        self.data.join("fonts")
    }

    /// The bundled gamepad mappings in the order SDL reads them, later lines winning: SDL's community database,
    /// then the pads that Amiberry adds (a file of their own, as they are Amiberry's, under the GPL).
    pub fn gamepad_mappings(&self) -> Vec<PathBuf> {
        let folder = self.data.join("ui");
        vec![
            folder.join("gamecontrollerdb.txt"),
            folder.join("gamecontrollerdb-amiberry.txt"),
        ]
    }

    /// The bundled Amiberry: `emulator/amiberry` (Amiberry's package, Windows' portable zip), the app on macOS,
    /// else an AppImage (other Linux).
    pub fn emulator(&self) -> Option<PathBuf> {
        let folder = self.root.join("emulator");
        let program = folder.join(format!("amiberry{}", std::env::consts::EXE_SUFFIX));
        let app = folder.join("Amiberry.app/Contents/MacOS/Amiberry");
        if program.is_file() {
            return Some(program);
        }
        if cfg!(target_os = "macos") && app.is_file() {
            return Some(app);
        }
        let mut images: Vec<PathBuf> = fs::read_dir(&folder)
            .into_iter()
            .flatten()
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "AppImage")
                    && path.is_file()
            })
            .collect();
        // Several are unusual; the last by name wins.
        images.sort();
        images.pop()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::TestHome;

    fn folders(home: &Path, folders: &[&str]) {
        for folder in folders {
            fs::create_dir_all(home.join(folder)).unwrap();
        }
    }

    #[test]
    fn the_tree_is_next_to_the_program() {
        let home = TestHome::new("install-program");
        let root = home.path().join("opt/arl");
        folders(&root, &["data/fonts"]);
        let install = Install::of_program(&root.join("arl"));
        assert_eq!(install, Install::at(root.clone()));
        assert_eq!(install.fonts(), root.join("data/fonts"));
        assert!(
            install
                .gamepad_mappings()
                .iter()
                .all(|file| file.starts_with(root.join("data/ui")))
        );
    }

    #[test]
    fn a_mac_app_keeps_the_tree_in_resources() {
        let home = TestHome::new("install-mac");
        let contents = home.path().join("Amiga Rocket Launcher.app/Contents");
        folders(&contents, &["MacOS", "Resources/data"]);
        let install = Install::of_program(&contents.join("MacOS/arl"));
        assert_eq!(install.data, contents.join("Resources/data"));
    }

    #[test]
    fn a_repository_serves_its_assets_as_data() {
        let home = TestHome::new("install-repository");
        folders(home.path(), &["assets/fonts"]);
        let install = Install::locate(Some(home.path()));
        assert_eq!(install.root, home.path());
        assert_eq!(install.data, home.path().join("assets"));

        folders(home.path(), &["data"]);
        assert_eq!(
            Install::locate(Some(home.path())),
            Install::at(home.path().to_path_buf())
        );
    }

    #[test]
    #[cfg(debug_assertions)]
    fn a_development_build_finds_the_repository() {
        let home = TestHome::new("install-build");
        let install = Install::of_program(&home.path().join("target/debug/arl"));
        assert!(install.fonts().join("Inter-Regular.ttf").is_file());
        assert!(install.gamepad_mappings().iter().all(|file| file.is_file()));
    }

    #[test]
    fn the_bundled_emulator_is_found() {
        let home = TestHome::new("install-emulator");
        let install = Install::at(home.path().to_path_buf());
        assert_eq!(install.emulator(), None);

        let emulator = home.path().join("emulator");
        folders(
            home.path(),
            &["emulator/Amiberry-8.5.0-x86_64.AppImage.home"],
        );
        for image in [
            "Amiberry-8.4.0-x86_64.AppImage",
            "Amiberry-8.5.0-x86_64.AppImage",
        ] {
            fs::write(emulator.join(image), "").unwrap();
        }
        assert_eq!(
            install.emulator(),
            Some(emulator.join("Amiberry-8.5.0-x86_64.AppImage"))
        );

        let program = emulator.join(format!("amiberry{}", std::env::consts::EXE_SUFFIX));
        fs::write(&program, "").unwrap();
        assert_eq!(install.emulator(), Some(program));
    }
}
