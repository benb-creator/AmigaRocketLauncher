//! The dialog when a game needs a Kickstart ROM that is not there (`ux.md` 2.11): what is missing,
//! the way to get it from the Amiga Forever shop, and a new search.

use std::rc::Rc;

use arl_core::{App, Roms};
use arl_model::{AmigaModel, Kickstart, KickstartVersion, RomLack};

use crate::screen::details::Named;
use crate::screen::{Host, Transition};
use crate::texts::{Texts, Word};
use crate::widget::dialog::Dialog;

/// The words of the ROM dialog for one game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RomDialog {
    title: String,
    text: String,
}

impl RomDialog {
    pub const WIDTH: f32 = 1200.0;

    /// For a game on `model` that needs one of `needed` while the ROMs found hold `found`
    /// (as `LaunchCheck::RomMissing` gives them), and what is missing when no ROM fits.
    pub fn new(
        texts: &Texts,
        model: AmigaModel,
        needed: &[Kickstart],
        found: &[Kickstart],
        lack: Option<&RomLack>,
    ) -> RomDialog {
        // "1.3", "1.3 and 3.1", "1.2, 1.3 and 3.1".
        let list = |names: Vec<&str>| match names.split_last() {
            Some((last, rest)) if !rest.is_empty() => {
                texts.fill(Word::Both, &[&rest.join(", "), last])
            }
            _ => names.concat(),
        };
        let version = needed.first().map(|kickstart| kickstart.version);
        // Amiga Forever's file of what is missing (names as in https://www.amigaforever.com/kb/15-101).
        let file = {
            use AmigaModel::{A500, A500Plus, A600, A1200, Cd32, Cdtv};
            use KickstartVersion::{V1_2, V1_3, V2_04, V2_05, V3_0, V3_1};
            let extended = lack == Some(&RomLack::Extended);
            match (version, model) {
                (Some(V3_1), Cd32) if extended => Some("amiga-os-310-cd32-ext.rom"),
                (Some(V1_3), Cdtv) if extended => Some("amiga-os-130-cdtv-ext.rom"),
                (Some(V1_2), A500 | A500Plus | A600) => Some("amiga-os-120.rom"),
                (Some(V1_3), A500 | A500Plus | A600 | Cdtv) => Some("amiga-os-130.rom"),
                (Some(V2_04), A500 | A500Plus | A600) => Some("amiga-os-204.rom"),
                (Some(V2_05), A500 | A500Plus | A600) => Some("amiga-os-205-a600.rom"),
                (Some(V3_0), A1200) => Some("amiga-os-300-a1200.rom"),
                (Some(V3_1), A500 | A500Plus | A600) => Some("amiga-os-310-a600.rom"),
                (Some(V3_1), A1200) => Some("amiga-os-310-a1200.rom"),
                (Some(V3_1), Cd32) => Some("amiga-os-310-cd32.rom"),
                _ => None,
            }
        };
        // What to do: copy Amiga Forever's file, else choose another Kickstart.
        let way = match file {
            Some(file) => texts.fill(Word::RomForeverFile, &[file]),
            None => texts.get(Word::RomOtherSetting).to_owned(),
        };
        let version = version.map_or("", |version| version.name());
        let needed = list(
            needed
                .iter()
                .map(|kickstart| kickstart.version.name())
                .collect(),
        );
        let needed = texts.fill(Word::KickstartFor, &[&needed, model.name()]);
        let mut versions: Vec<KickstartVersion> =
            found.iter().map(|kickstart| kickstart.version).collect();
        versions.sort();
        versions.dedup();
        let found = texts.fill(
            Word::Kickstart,
            &[&list(
                versions.iter().map(|version| version.name()).collect(),
            )],
        );
        let shop = Roms::SHOP_ADDRESS
            .trim_start_matches("https://")
            .trim_start_matches("www.")
            .trim_end_matches('/');
        let steps = texts.fill(Word::RomSteps, &[shop, Roms::FOLDER_NAME]);
        let text = match (lack, versions.len()) {
            (Some(RomLack::Models(models)), _) => {
                let models: Vec<&str> = models.iter().map(|model| model.name()).collect();
                let why = texts.fill(Word::RomOnlyFor, &[version, &list(models)]);
                let needs = texts.fill(Word::RomNeeds, &[&needed]);
                [format!("{needs} {why}"), way, steps].join("\n")
            }
            (Some(RomLack::Extended), _) => {
                let why = texts.fill(Word::RomNoExtended, &[version, model.name()]);
                let needs = texts.fill(Word::RomNeeds, &[&needed]);
                [format!("{needs} {why}"), way, steps].join("\n")
            }
            (_, 0) => [
                texts.get(Word::RomNone).to_owned(),
                way,
                steps,
                texts.fill(Word::RomNeeded, &[&needed, texts.get(Word::Nothing)]),
            ]
            .join("\n"),
            (_, 1) => [texts.fill(Word::RomWrong, &[&needed, &found]), way, steps].join("\n"),
            _ => [
                texts.fill(Word::RomWrongMany, &[&needed, &found]),
                way,
                steps,
            ]
            .join("\n"),
        };
        RomDialog {
            title: texts.get(Word::RomTitle).to_owned(),
            text,
        }
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The dialog with the shop's QR code: "Check again" (focused) searches the places again and
    /// closes; "Open shop in browser" where the system can open web addresses; "Close".
    pub fn dialog<U: Host + 'static>(self, texts: &Texts, app: &Rc<App>) -> Dialog<U> {
        let roms = app.roms().clone();
        let mut dialog = Dialog::new(self.title, self.text)
            .width(Self::WIDTH)
            .code(Roms::SHOP_ADDRESS, texts.get(Word::ScanForShop))
            .button(texts.get(Word::CheckAgain), move |_| {
                roms.check_again();
                Transition::Close
            })
            .safe();
        if app.capabilities().open_web_address {
            let app = app.clone();
            dialog = dialog.button(texts.get(Word::OpenShop), move |_| {
                if let Err(error) = app.open_web_address(Roms::SHOP_ADDRESS) {
                    log::warn!("cannot open {}: {error}", Roms::SHOP_ADDRESS);
                }
                Transition::Stay
            });
        }
        dialog
            .button(texts.get(Word::Close), |_| Transition::Close)
            .cancel()
    }
}

#[cfg(test)]
mod tests {
    use arl_model::Language;

    use super::*;

    fn kickstart(version: KickstartVersion) -> Kickstart {
        Kickstart {
            version,
            revision: (0, 0),
        }
    }

    #[test]
    fn without_any_rom_it_names_the_shop_the_folder_and_what_is_needed() {
        let texts = Texts::new(Language(*b"en"));
        let dialog = RomDialog::new(
            &texts,
            AmigaModel::A500,
            &[kickstart(KickstartVersion::V1_3)],
            &[],
            None,
        );
        assert!(dialog.title().contains("Kickstart ROM"));
        let text = dialog.text();
        assert!(text.contains("None was found"), "{text}");
        assert!(
            text.contains("amigaforever.com") && !text.contains("https"),
            "{text}"
        );
        assert!(text.contains("folder Kickstarts"), "{text}");
        assert!(
            text.contains("Kickstart 1.3 (A500)") && text.contains("none"),
            "{text}"
        );
    }

    #[test]
    fn the_dialog_has_the_shops_code() {
        let bench = crate::screen::settings::tests::Bench::new("rom-dialog-code");
        let texts = Texts::new(Language(*b"en"));
        let rom = RomDialog::new(&texts, AmigaModel::A500, &[], &[], None);
        let dialog: Dialog = rom.dialog(&texts, &bench.app());
        assert_eq!(dialog.code_address(), Some(Roms::SHOP_ADDRESS));
    }

    #[test]
    fn with_other_roms_it_says_which_were_found() {
        let texts = Texts::new(Language(*b"en"));
        let needed = [kickstart(KickstartVersion::V3_1)];
        let one = RomDialog::new(
            &texts,
            AmigaModel::A1200,
            &needed,
            &[kickstart(KickstartVersion::V1_3)],
            Some(&RomLack::Version),
        );
        assert!(
            one.text().contains("needs Kickstart 3.1 (A1200)"),
            "{}",
            one.text()
        );
        assert!(
            one.text().contains("Only Kickstart 1.3 was found"),
            "{}",
            one.text()
        );
        assert!(!one.text().contains("None was found"));
        // Revisions of one version count once.
        let found = [
            kickstart(KickstartVersion::V2_04),
            kickstart(KickstartVersion::V1_3),
            Kickstart {
                version: KickstartVersion::V1_3,
                revision: (1, 1),
            },
        ];
        let two = RomDialog::new(&texts, AmigaModel::A1200, &needed, &found, None);
        assert!(
            two.text().contains("Kickstart 1.3 and 2.04 were found"),
            "{}",
            two.text()
        );
    }

    #[test]
    fn it_names_why_the_roms_found_dont_serve_and_the_file_to_copy() {
        use AmigaModel::{A500, A1200, A4000, Cd32};
        use KickstartVersion::{V1_3, V2_04, V3_1, V3_1_4};
        let texts = Texts::new(Language(*b"en"));
        let text = |model, needed, found: &[KickstartVersion], lack| {
            let found: Vec<Kickstart> = found.iter().map(|&version| kickstart(version)).collect();
            RomDialog::new(&texts, model, &[kickstart(needed)], &found, Some(&lack))
                .text()
                .to_owned()
        };
        // Only the A3000's 1.3, which is skipped, and a 2.04.
        let one_three = text(A500, V1_3, &[V2_04], RomLack::Version);
        assert!(
            one_three.contains("needs Kickstart 1.3 (A500)")
                && one_three.contains("Only Kickstart 2.04 was found")
                && one_three.contains("the file amiga-os-130.rom"),
            "{one_three}"
        );
        let other = text(A1200, V3_1, &[V3_1], RomLack::Models(vec![A4000, Cd32]));
        assert!(
            other.contains("Kickstart 3.1 was found, but only for the A4000 and CD32")
                && other.contains("amiga-os-310-a1200.rom"),
            "{other}"
        );
        let cd32 = text(Cd32, V3_1, &[V3_1], RomLack::Extended);
        assert!(
            cd32.contains("not the extended ROM of the CD32")
                && cd32.contains("amiga-os-310-cd32-ext.rom"),
            "{cd32}"
        );
        // No Amiga Forever file: another Kickstart is the way.
        let newer = text(A1200, V3_1_4, &[V3_1], RomLack::Version);
        assert!(
            newer.contains("emulator settings") && !newer.contains("amiga-os"),
            "{newer}"
        );
    }
}
