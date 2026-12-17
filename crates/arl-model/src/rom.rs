use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use arl_observable::{List, ObservableVec};

use crate::{AmigaModel, Kickstart, KickstartVersion, Machine, RomIdentity, RomRole, SourceId};

/// One identified ROM file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KickstartRom {
    pub identity: RomIdentity,
    pub source: SourceId,
    pub path: Arc<Path>,
    /// Needs `rom.key` beside it.
    pub encoded: bool,
    /// Found in `THEA1200/Kickstarts/`.
    pub from_thea1200: bool,
}

impl KickstartRom {
    /// How well the ROM's Kickstart (alone or with the extended ROM) fits the machine's model,
    /// best first: made for it, for a model of the same board family, for no known model (a ROM
    /// known by its header only); none for a ROM of other models or an extended ROM.
    fn fit(&self, machine: &Machine) -> Option<u8> {
        // A500, A500+, A600 and CDTV share the 68000 board and its ROMs; the others have their own.
        let family = |model| match model {
            AmigaModel::A500 | AmigaModel::A500Plus | AmigaModel::A600 | AmigaModel::Cdtv => 0,
            AmigaModel::A1200 => 1,
            AmigaModel::A4000 => 2,
            AmigaModel::Cd32 => 3,
        };
        let models = &self.identity.models;
        if self.identity.role == RomRole::Extended {
            None
        } else if models.contains(&machine.model) {
            Some(0)
        } else if models
            .iter()
            .any(|&model| family(model) == family(machine.model))
        {
            Some(1)
        } else if models.is_empty() {
            Some(2)
        } else {
            None
        }
    }
}

/// What is missing for a machine that `RomSet::best_for` finds no ROM for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RomLack {
    /// No Kickstart of the machine's version.
    Version,
    /// The version only for these models of other board families.
    Models(Vec<AmigaModel>),
    /// The extended ROM of the CD32 or CDTV.
    Extended,
}

/// The ROMs known now, and the choice among them.
pub struct RomSet {
    list: Rc<ObservableVec<Rc<KickstartRom>>>,
}

impl RomSet {
    pub fn new() -> Rc<RomSet> {
        Rc::new(RomSet {
            list: ObservableVec::new(),
        })
    }

    /// In the order they were found (`architecture.md` 4.10); the first of equal ROMs is taken.
    pub fn list(&self) -> &Rc<ObservableVec<Rc<KickstartRom>>> {
        &self.list
    }

    /// The Kickstart ROM for the machine: its version, for its model, its board family or no known
    /// model. A CD32 or CDTV needs the extended ROM too: a ROM that holds both, or a Kickstart ROM
    /// while an extended ROM is there. Preferred: the model's own ROM, one of its family, one that
    /// holds both, one without `rom.key`.
    pub fn best_for(&self, machine: &Machine) -> Option<Rc<KickstartRom>> {
        let extended = !Self::needs_extended(machine) || self.extended(machine).is_some();
        self.list
            .snapshot()
            .into_iter()
            .filter(|rom| {
                rom.identity.kickstart.version == machine.kickstart
                    && (extended || rom.identity.role == RomRole::KickstartWithExtended)
            })
            .filter_map(|rom| Some((rom.fit(machine)?, rom)))
            .min_by_key(|(fit, rom)| {
                (
                    *fit,
                    rom.identity.role != RomRole::KickstartWithExtended,
                    rom.encoded,
                )
            })
            .map(|(_, rom)| rom)
    }

    /// The extended ROM a CD32 or CDTV needs beside the Kickstart ROM of `best_for`; none when that
    /// ROM holds both or the machine needs none.
    pub fn extended_for(&self, machine: &Machine) -> Option<Rc<KickstartRom>> {
        let kickstart = self.best_for(machine)?;
        if !Self::needs_extended(machine) || kickstart.identity.role != RomRole::Kickstart {
            return None;
        }
        self.extended(machine)
    }

    /// The Kickstart versions the machine can use, and the versions that are there.
    pub fn needed_and_found(&self, machine: &Machine) -> (Vec<Kickstart>, Vec<Kickstart>) {
        // Exec version and revision of each release (`platforms.md` 6); 3.1 differs per model.
        let revision = match (machine.kickstart, machine.model) {
            (KickstartVersion::V1_0, _) => (30, 0),
            (KickstartVersion::V1_1, _) => (31, 34),
            (KickstartVersion::V1_2, _) => (33, 180),
            (KickstartVersion::V1_3, _) => (34, 5),
            (KickstartVersion::V1_4, _) => (36, 16),
            (KickstartVersion::V2_04, _) => (37, 175),
            (KickstartVersion::V2_05, _) => (37, 299),
            (KickstartVersion::V3_0, _) => (39, 106),
            (KickstartVersion::V3_1, AmigaModel::Cd32) => (40, 60),
            (KickstartVersion::V3_1, AmigaModel::A1200 | AmigaModel::A4000) => (40, 68),
            (KickstartVersion::V3_1, _) => (40, 63),
            (KickstartVersion::V3X, _) => (45, 57),
            (KickstartVersion::V3_1_4, _) => (46, 143),
            (KickstartVersion::V3_2, _) => (47, 96),
        };
        let needed = vec![Kickstart {
            version: machine.kickstart,
            revision,
        }];
        let mut found: Vec<Kickstart> = Vec::new();
        for rom in self.list.snapshot() {
            let kickstart = rom.identity.kickstart;
            if rom.identity.role != RomRole::Extended && !found.contains(&kickstart) {
                found.push(kickstart);
            }
        }
        (needed, found)
    }

    /// Why `best_for` finds no ROM for the machine.
    pub fn lack(&self, machine: &Machine) -> RomLack {
        let mut models = Vec::new();
        for rom in self.list.snapshot() {
            if rom.identity.kickstart.version != machine.kickstart
                || rom.identity.role == RomRole::Extended
            {
                continue;
            }
            if rom.fit(machine).is_some() {
                return RomLack::Extended;
            }
            for &model in &rom.identity.models {
                if !models.contains(&model) {
                    models.push(model);
                }
            }
        }
        if models.is_empty() {
            RomLack::Version
        } else {
            RomLack::Models(models)
        }
    }

    fn needs_extended(machine: &Machine) -> bool {
        matches!(machine.model, AmigaModel::Cd32 | AmigaModel::Cdtv)
    }

    /// The extended ROM of the machine's model; one without `rom.key` first.
    fn extended(&self, machine: &Machine) -> Option<Rc<KickstartRom>> {
        self.list
            .snapshot()
            .into_iter()
            .filter(|rom| {
                rom.identity.role == RomRole::Extended
                    && rom.identity.models.contains(&machine.model)
            })
            .min_by_key(|rom| rom.encoded)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::{MachineProfile, StickId};

    fn rom(
        version: KickstartVersion,
        revision: (u16, u16),
        models: &[AmigaModel],
        role: RomRole,
        name: &str,
    ) -> Rc<KickstartRom> {
        Rc::new(KickstartRom {
            identity: RomIdentity {
                kickstart: Kickstart { version, revision },
                models: models.to_vec(),
                role,
                crc32: 0,
                sha1: [0; 20],
            },
            source: SourceId::Stick(StickId([1; 16])),
            path: PathBuf::from(format!("Kickstarts/{name}")).into(),
            encoded: false,
            from_thea1200: false,
        })
    }

    fn encoded(rom: &Rc<KickstartRom>) -> Rc<KickstartRom> {
        Rc::new(KickstartRom {
            encoded: true,
            ..KickstartRom::clone(rom)
        })
    }

    fn set(roms: &[&Rc<KickstartRom>]) -> Rc<RomSet> {
        let set = RomSet::new();
        for &rom in roms {
            set.list().push(rom.clone());
        }
        set
    }

    fn kickstart(version: KickstartVersion, revision: (u16, u16)) -> Kickstart {
        Kickstart { version, revision }
    }

    use AmigaModel::{A500, A600, A1200, A4000, Cd32, Cdtv};
    use KickstartVersion::{V1_3, V2_04, V2_05, V3_1};
    use RomRole::{Extended, KickstartWithExtended};

    #[test]
    fn the_rom_of_each_machine() {
        let ks13 = rom(
            V1_3,
            (34, 5),
            &[A500],
            RomRole::Kickstart,
            "amiga-os-130.rom",
        );
        let ks205 = rom(
            V2_05,
            (37, 299),
            &[A600],
            RomRole::Kickstart,
            "amiga-os-205.rom",
        );
        let ks31 = rom(
            V3_1,
            (40, 63),
            &[A500, A600],
            RomRole::Kickstart,
            "amiga-os-310-a600.rom",
        );
        let ks31_a1200 = rom(
            V3_1,
            (40, 68),
            &[A1200],
            RomRole::Kickstart,
            "amiga-os-310-a1200.rom",
        );
        let ks31_a4000 = rom(
            V3_1,
            (40, 68),
            &[A4000],
            RomRole::Kickstart,
            "amiga-os-310-a4000.rom",
        );
        let set = set(&[&ks31_a4000, &ks31, &ks13, &ks205, &ks31_a1200]);
        let best = |profile: MachineProfile| set.best_for(&profile.machine());

        assert_eq!(best(MachineProfile::A500), Some(ks13));
        assert_eq!(best(MachineProfile::A600), Some(ks205));
        assert_eq!(best(MachineProfile::A1200), Some(ks31_a1200.clone()));
        assert_eq!(best(MachineProfile::A1200Fast), Some(ks31_a1200));
        // No Kickstart 2.04; no CDTV extended ROM.
        assert_eq!(best(MachineProfile::A500Plus), None);
        assert_eq!(best(MachineProfile::Cdtv), None);
        // A ROM of the same board family serves a model that has none of its own.
        let a500plus = Machine {
            kickstart: V3_1,
            ..MachineProfile::A500Plus.machine()
        };
        assert_eq!(set.best_for(&a500plus), Some(ks31));
        let a1200 = Machine {
            kickstart: V1_3,
            ..MachineProfile::A1200.machine()
        };
        assert_eq!(set.best_for(&a1200), None);
    }

    #[test]
    fn own_model_then_without_key_then_first_found() {
        let family = rom(V3_1, (40, 63), &[A500], RomRole::Kickstart, "a500.rom");
        let own = encoded(&rom(
            V3_1,
            (40, 63),
            &[A600],
            RomRole::Kickstart,
            "a600.rom",
        ));
        let a600 = Machine {
            kickstart: V3_1,
            ..MachineProfile::A600.machine()
        };
        assert_eq!(set(&[&family, &own]).best_for(&a600), Some(own.clone()));

        let plain = rom(
            V3_1,
            (40, 63),
            &[A600],
            RomRole::Kickstart,
            "a600-plain.rom",
        );
        assert_eq!(set(&[&own, &plain]).best_for(&a600), Some(plain.clone()));
        let other = rom(V3_1, (40, 63), &[A600], RomRole::Kickstart, "other.rom");
        assert_eq!(set(&[&plain, &other]).best_for(&a600), Some(plain.clone()));
        assert_eq!(set(&[&other, &plain]).best_for(&a600), Some(other));
    }

    #[test]
    fn a_rom_of_no_known_model_serves_its_version_after_known_ones() {
        // Each preset's version by a ROM known by its header only, for no model.
        for profile in [
            MachineProfile::A500,
            MachineProfile::A500Plus,
            MachineProfile::A600,
            MachineProfile::A1200,
        ] {
            let machine = profile.machine();
            let unknown = rom(machine.kickstart, (0, 0), &[], RomRole::Kickstart, "x.rom");
            assert_eq!(set(&[&unknown]).best_for(&machine), Some(unknown.clone()));
        }
        let a1200 = MachineProfile::A1200.machine();
        let unknown = rom(
            V3_1,
            (40, 70),
            &[],
            RomRole::Kickstart,
            "amiga-os-310-x.rom",
        );
        let a4000 = rom(V3_1, (40, 68), &[A4000], RomRole::Kickstart, "a4000.rom");
        let a600 = rom(V3_1, (40, 63), &[A600], RomRole::Kickstart, "a600.rom");
        let own = encoded(&rom(
            V3_1,
            (40, 68),
            &[A1200],
            RomRole::Kickstart,
            "a1200.rom",
        ));
        // Another family's ROM serves no A1200; one of no known model does, after its own.
        assert_eq!(set(&[&a4000, &a600]).best_for(&a1200), None);
        let roms = set(&[&a4000, &unknown, &a600]);
        assert_eq!(roms.best_for(&a1200), Some(unknown.clone()));
        let roms = set(&[&unknown, &own]);
        assert_eq!(roms.best_for(&a1200), Some(own));
        // Its family's ROM comes before one of no known model.
        let a500plus = Machine {
            kickstart: V3_1,
            ..MachineProfile::A500Plus.machine()
        };
        assert_eq!(set(&[&unknown, &a600]).best_for(&a500plus), Some(a600));
        // A CD32 still needs its extended ROM.
        let cd32 = MachineProfile::Cd32.machine();
        assert_eq!(set(&[&unknown]).best_for(&cd32), None);
    }

    #[test]
    fn what_is_missing() {
        let a1200 = MachineProfile::A1200.machine();
        let ks13 = rom(V1_3, (34, 5), &[A500], RomRole::Kickstart, "a.rom");
        assert_eq!(set(&[&ks13]).lack(&a1200), RomLack::Version);
        let a4000 = rom(V3_1, (40, 68), &[A4000], RomRole::Kickstart, "b.rom");
        let cd32 = rom(V3_1, (40, 60), &[Cd32], RomRole::Kickstart, "c.rom");
        let roms = set(&[&ks13, &a4000, &cd32, &a4000]);
        assert_eq!(roms.lack(&a1200), RomLack::Models(vec![A4000, Cd32]));
        assert_eq!(
            roms.lack(&MachineProfile::Cd32.machine()),
            RomLack::Extended
        );
    }

    #[test]
    fn cd32_and_cdtv_need_the_extended_rom() {
        let cd32 = MachineProfile::Cd32.machine();
        let kick = rom(
            V3_1,
            (40, 60),
            &[Cd32],
            RomRole::Kickstart,
            "amiga-os-310-cd32.rom",
        );
        let ext = rom(
            V3_1,
            (40, 60),
            &[Cd32],
            Extended,
            "amiga-os-310-cd32-ext.rom",
        );
        let both = rom(V3_1, (40, 60), &[Cd32], KickstartWithExtended, "cd32.rom");

        let alone = set(&[&kick]);
        assert_eq!(alone.best_for(&cd32), None);
        assert_eq!(alone.extended_for(&cd32), None);
        let found = kickstart(V3_1, (40, 60));
        assert_eq!(alone.needed_and_found(&cd32), (vec![found], vec![found]));

        let pair = set(&[&ext, &kick]);
        assert_eq!(pair.best_for(&cd32), Some(kick.clone()));
        assert_eq!(pair.extended_for(&cd32), Some(ext.clone()));
        let all = set(&[&ext, &kick, &both]);
        assert_eq!(all.best_for(&cd32), Some(both.clone()));
        assert_eq!(all.extended_for(&cd32), None);
        assert_eq!(set(&[&both]).best_for(&cd32), Some(both));

        // The CDTV runs on the A500's Kickstart 1.3 with its own extended ROM.
        let cdtv = MachineProfile::Cdtv.machine();
        let ks13 = rom(
            V1_3,
            (34, 5),
            &[A500],
            RomRole::Kickstart,
            "amiga-os-130.rom",
        );
        let cdtv_ext = rom(V1_3, (34, 5), &[Cdtv], Extended, "cdtv-ext.rom");
        let roms = set(&[&ks13, &ext, &cdtv_ext]);
        assert_eq!(roms.best_for(&cdtv), Some(ks13));
        assert_eq!(roms.extended_for(&cdtv), Some(cdtv_ext));
        assert_eq!(roms.extended_for(&MachineProfile::A500.machine()), None);
    }

    #[test]
    fn missing_and_wrong_versions_are_reported() {
        let a1200 = MachineProfile::A1200.machine();
        let needed = vec![kickstart(V3_1, (40, 68))];
        assert_eq!(RomSet::new().best_for(&a1200), None);
        assert_eq!(
            RomSet::new().needed_and_found(&a1200),
            (needed.clone(), vec![])
        );

        let ks13 = rom(
            V1_3,
            (34, 5),
            &[A500],
            RomRole::Kickstart,
            "amiga-os-130.rom",
        );
        let copy = rom(V1_3, (34, 5), &[A500], RomRole::Kickstart, "kick13.rom");
        let ext = rom(
            V3_1,
            (40, 60),
            &[Cd32],
            Extended,
            "amiga-os-310-cd32-ext.rom",
        );
        let roms = set(&[&ks13, &ext, &copy]);
        assert_eq!(roms.best_for(&a1200), None);
        assert_eq!(
            roms.needed_and_found(&a1200),
            (needed, vec![kickstart(V1_3, (34, 5))])
        );
        let (needed, _) = roms.needed_and_found(&MachineProfile::A500Plus.machine());
        assert_eq!(needed, [kickstart(V2_04, (37, 175))]);
        let (needed, _) = roms.needed_and_found(&MachineProfile::A600.machine());
        assert_eq!(needed, [kickstart(V2_05, (37, 299))]);
    }
}
