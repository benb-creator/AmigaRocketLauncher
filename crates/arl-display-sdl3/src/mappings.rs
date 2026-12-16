use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

/// Gamepad mappings in SDL's format for this platform, from mapping files such as SDL's controller database.
///
/// SDL reads them from the hint `SDL_GAMECONTROLLERCONFIG` when gamepads start, so pads already plugged in
/// are mapped too. SDL does not filter that hint by platform; this type does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Mappings(String);

impl Mappings {
    /// Reads the files in order, so that a later file (the user's) overrides an earlier one; missing files are skipped.
    /// `platform` is SDL's name of this platform (`SDL_GetPlatform`).
    pub fn read(files: &[PathBuf], platform: &str) -> Mappings {
        let mut mappings = Mappings::default();
        for file in files {
            match fs::read(file) {
                Ok(bytes) => mappings.add(&String::from_utf8_lossy(&bytes), platform),
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    log::debug!("no gamepad mappings in {}", file.display())
                }
                Err(error) => log::warn!("gamepad mappings {}: {error}", file.display()),
            }
        }
        mappings
    }

    /// Appends the mapping lines of `text` that are for `platform` or for any platform.
    pub fn add(&mut self, text: &str, platform: &str) {
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') || line.contains('\0') {
                continue;
            }
            let line_platform = line
                .split(',')
                .find_map(|field| field.trim().strip_prefix("platform:"));
            // Older files name macOS "Mac OS X", as SDL2 did.
            let ours = line_platform.is_none_or(|name| {
                name.eq_ignore_ascii_case(platform) || (name == "Mac OS X" && platform == "macOS")
            });
            if ours {
                self.0.push_str(line);
                self.0.push('\n');
            }
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DB: &str = "\
# Game Controller DB for SDL
03000000790000000600000010010000,Pad on Linux,a:b2,b:b1,platform:Linux,
03000000790000000600000000000000,Pad on Windows,a:b2,b:b1,platform:Windows,

030000005e0400008e02000000007801,Pad anywhere,a:b0,b:b1,
03000000790000000600000000000001,Pad on a Mac,a:b2,b:b1,platform:Mac OS X,
";

    #[test]
    fn keeps_this_platform_and_any_platform() {
        let mut mappings = Mappings::default();
        mappings.add(DB, "Linux");
        let text = mappings.as_str();
        assert!(text.contains("Pad on Linux"));
        assert!(text.contains("Pad anywhere"));
        assert!(!text.contains("Pad on Windows"));
        assert!(!text.contains("Pad on a Mac"));
        assert!(!text.contains('#'));
        assert_eq!(text.lines().count(), 2);
    }

    #[test]
    fn old_mac_name_matches_macos() {
        let mut mappings = Mappings::default();
        mappings.add(DB, "macOS");
        assert!(mappings.as_str().contains("Pad on a Mac"));
        assert!(!mappings.as_str().contains("Pad on Linux"));
    }

    #[test]
    fn later_files_come_later_and_missing_files_are_skipped() {
        let folder = std::env::temp_dir().join(format!("arl-mappings-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let database = folder.join("gamecontrollerdb.txt");
        let user = folder.join("user.txt");
        fs::write(&database, DB).unwrap();
        fs::write(
            &user,
            "03000000790000000600000010010000,My pad,a:b1,b:b2,platform:Linux\n",
        )
        .unwrap();
        let files = [database, folder.join("missing.txt"), user];
        let mappings = Mappings::read(&files, "Linux");
        fs::remove_dir_all(&folder).unwrap();
        let text = mappings.as_str();
        assert!(text.find("Pad on Linux").unwrap() < text.find("My pad").unwrap());
    }
}
