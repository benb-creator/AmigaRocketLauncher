use std::rc::Rc;
use std::sync::Arc;

use arl_observable::{Notifier, Prop, observable};

use crate::{
    Availability, Chipset, Cpu, EmulatorSettings, Format, HardDriveUse, Language, Media,
    ParsedName, RelPath, SettingKey, SettingOrigin, SettingValue, SourceId, VariantId, VariantRow,
};

observable! {
    /// One playable copy of a game at one place.
    pub struct Variant: VariantChange {
        id: VariantId,
        source: SourceId,
        /// The folder of the copy, relative to the source root.
        folder: RelPath,
        media: Media,
        /// What the file name says.
        name: ParsedName,
        languages: Arc<[Language]>,
        /// The licence of an online copy.
        licence: Option<Arc<str>>,
        availability / set_availability: Availability => Availability,
        /// True once the checksums of the files are known.
        hashes_known / set_hashes_known: bool => Hashes,
    }
    private {
        settings: Rc<EmulatorSettings>,
    }
}

impl Variant {
    /// The variant of a stored row: `Online` on an online source, else `Local`. The guessed layer
    /// of its settings is made anew from the media and the file name.
    pub(crate) fn new(row: VariantRow) -> Rc<Variant> {
        let availability = match row.source {
            SourceId::Online(_) => Availability::Online {
                size: row.media.size(),
            },
            SourceId::Device | SourceId::Stick(_) => Availability::Local,
        };

        let slaves = match &row.media {
            Media::Whdload(package) => package.slaves.as_slice(),
            _ => &[],
        };
        let chipset = row.name.chipset.or(slaves
            .iter()
            .any(|slave| slave.needs_aga)
            .then_some(Chipset::Aga));
        let mut guesses = vec![(
            SettingKey::Model,
            SettingValue::Model(row.media.default_model()),
        )];
        guesses
            .extend(chipset.map(|chipset| (SettingKey::Chipset, SettingValue::Chipset(chipset))));
        guesses.extend(
            row.name
                .video
                .map(|video| (SettingKey::Video, SettingValue::Video(video))),
        );
        if slaves.iter().any(|slave| slave.needs_68020) {
            guesses.push((SettingKey::Cpu, SettingValue::Cpu(Cpu::M68020)));
        }
        if row.media.format() == Format::Whdload {
            let whdload = SettingValue::HardDriveUse(HardDriveUse::Whdload);
            guesses.push((SettingKey::HardDriveUse, whdload));
        }
        let mut layers = row.settings;
        layers.retain(|(origin, _)| *origin != SettingOrigin::Guessed);
        layers.push((SettingOrigin::Guessed, guesses));

        Rc::new(Variant {
            id: row.id,
            source: row.source,
            folder: row.folder,
            media: row.media,
            name: row.name,
            languages: row.languages,
            licence: row.licence,
            availability: Prop::new(availability),
            hashes_known: Prop::new(row.hashes_known),
            settings: EmulatorSettings::new(layers),
            changed: Notifier::new(),
        })
    }

    pub fn format(&self) -> Format {
        self.media.format()
    }

    /// The size of all files in bytes.
    pub fn size(&self) -> u64 {
        self.media.size()
    }

    /// The emulator settings of this copy; model and chipset come from there.
    pub fn settings(&self) -> &Rc<EmulatorSettings> {
        &self.settings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::{online, stick, variant_row};
    use crate::value::sample::{cd, floppies, whdload};
    use crate::{AmigaModel, KickstartVersion, Machine, MachineProfile, PortDevice, VideoStandard};

    #[test]
    fn guesses_from_the_media_and_the_name() {
        let floppy = Variant::new(variant_row(1, stick(1), floppies(2)));
        assert_eq!(floppy.settings().machine(), MachineProfile::A500.machine());
        assert_eq!(
            floppy.settings().origin(SettingKey::Model),
            SettingOrigin::Guessed
        );

        let mut row = variant_row(2, stick(1), floppies(2));
        row.name.chipset = Some(Chipset::Aga);
        row.name.video = Some(VideoStandard::Ntsc);
        let aga = Variant::new(row);
        assert_eq!(
            aga.settings().machine(),
            Machine {
                video: VideoStandard::Ntsc,
                ..MachineProfile::A1200.machine()
            }
        );

        let installed = Variant::new(variant_row(3, stick(1), whdload("Games/Agony.lha")));
        let settings = installed.settings();
        assert_eq!(settings.machine().model, AmigaModel::A1200);
        assert_eq!(
            settings.value(SettingKey::HardDriveUse),
            SettingValue::HardDriveUse(HardDriveUse::Whdload)
        );
        assert_eq!(
            settings.origin(SettingKey::HardDriveUse),
            SettingOrigin::Guessed
        );

        let mut row = variant_row(4, stick(1), whdload("Games/Agony.lha"));
        if let Media::Whdload(package) = &mut row.media {
            package.slaves[0].needs_aga = true;
        }
        assert_eq!(
            Variant::new(row).settings().value(SettingKey::Chipset),
            SettingValue::Chipset(Chipset::Aga)
        );

        let disc = Variant::new(variant_row(
            5,
            stick(1),
            cd("CD32/Agony.cue", AmigaModel::Cd32),
        ));
        let machine = disc.settings().machine();
        assert_eq!(
            (machine.model, machine.kickstart, machine.port1),
            (
                AmigaModel::Cd32,
                KickstartVersion::V3_1,
                PortDevice::Cd32Pad
            )
        );
    }

    #[test]
    fn the_guesses_are_made_anew_and_the_user_values_stay() {
        let mut row = variant_row(1, stick(1), whdload("Games/Agony.lha"));
        row.settings = vec![
            (
                SettingOrigin::Guessed,
                vec![(SettingKey::Model, SettingValue::Model(AmigaModel::Cdtv))],
            ),
            (
                SettingOrigin::User,
                vec![(SettingKey::Jit, SettingValue::Flag(true))],
            ),
        ];
        let variant = Variant::new(row);
        let settings = variant.settings();
        assert_eq!(settings.machine().model, AmigaModel::A1200);
        assert_eq!(settings.value(SettingKey::Jit), SettingValue::Flag(true));
        assert_eq!(settings.origin(SettingKey::Jit), SettingOrigin::User);
        assert_eq!(settings.layers()[0].0, SettingOrigin::User);
    }

    #[test]
    fn format_size_and_availability() {
        let local = Variant::new(variant_row(1, stick(1), floppies(2)));
        assert_eq!(
            (local.format(), local.size(), local.availability()),
            (Format::Floppy, 2 * 901_120, Availability::Local)
        );
        let remote = Variant::new(variant_row(2, online(), whdload("Agony.lha")));
        assert_eq!(remote.format(), Format::Whdload);
        assert_eq!(
            remote.availability(),
            Availability::Online { size: 524_288 }
        );
    }
}
