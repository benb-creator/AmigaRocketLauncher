//! The dialog when a game needs a Kickstart ROM that is not there (`ux.md` 2.11): what is missing,
//! the way to get it from the Amiga Forever shop, and a new search.

use std::rc::Rc;

use arl_core::{App, Roms};
use arl_model::{AmigaModel, Kickstart, KickstartVersion};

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
    /// (as `LaunchCheck::RomMissing` gives them).
    pub fn new(
        texts: &Texts,
        model: AmigaModel,
        needed: &[Kickstart],
        found: &[Kickstart],
    ) -> RomDialog {
        // "1.3", "1.3 and 3.1", "1.2, 1.3 and 3.1".
        let list = |names: Vec<&str>| match names.split_last() {
            Some((last, rest)) if !rest.is_empty() => {
                texts.fill(Word::Both, &[&rest.join(", "), last])
            }
            _ => names.concat(),
        };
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
        let text = match versions.len() {
            0 => [
                texts.get(Word::RomNone).to_owned(),
                steps,
                texts.fill(Word::RomNeeded, &[&needed, texts.get(Word::Nothing)]),
            ]
            .join("\n"),
            1 => [texts.fill(Word::RomWrong, &[&needed, &found]), steps].join("\n"),
            _ => [texts.fill(Word::RomWrongMany, &[&needed, &found]), steps].join("\n"),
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
        let rom = RomDialog::new(&texts, AmigaModel::A500, &[], &[]);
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
        let two = RomDialog::new(&texts, AmigaModel::A1200, &needed, &found);
        assert!(
            two.text().contains("Kickstart 1.3 and 2.04 were found"),
            "{}",
            two.text()
        );
    }
}
