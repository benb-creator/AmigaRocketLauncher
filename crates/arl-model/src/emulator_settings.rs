use std::cell::RefCell;
use std::mem;
use std::rc::Rc;

use arl_observable::{Notifier, Observable};

use crate::{
    AmigaModel, Chipset, Cpu, CpuSpeed, HardDriveUse, KickstartVersion, Machine, MachineProfile,
    PortDevice, SettingKey, SettingOrigin, SettingValue, VideoStandard,
};

/// One layer of settings and where its values come from.
type Layer = (SettingOrigin, Vec<(SettingKey, SettingValue)>);

/// The emulator settings of one variant, in layers: the user's, game databases, guessed, defaults.
///
/// The first layer that has a key answers. A key no layer has takes the value of the preset of
/// the model (`MachineProfile::of`), with the origin `Default`. The model itself follows the
/// chipset as the presets do: an A500 with AGA is an A1200.
pub struct EmulatorSettings {
    /// Highest first; no layer is empty.
    layers: RefCell<Vec<Layer>>,
    changed: Notifier<EmulatorSettingsChange>,
}

/// A change of an `EmulatorSettings`: the value or the origin of one key, or the user's layer, which is
/// stored with the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EmulatorSettingsChange {
    Value(SettingKey),
    User,
}

impl EmulatorSettings {
    const KEYS: [SettingKey; 14] = [
        SettingKey::Model,
        SettingKey::Chipset,
        SettingKey::Kickstart,
        SettingKey::Cpu,
        SettingKey::Speed,
        SettingKey::Jit,
        SettingKey::ChipMemory,
        SettingKey::SlowMemory,
        SettingKey::FastMemory,
        SettingKey::Video,
        SettingKey::FastFloppy,
        SettingKey::HardDriveUse,
        SettingKey::Port0,
        SettingKey::Port1,
    ];

    /// Settings of stored layers; layers are put in order, values of the wrong kind dropped.
    pub fn new(layers: Vec<Layer>) -> Rc<EmulatorSettings> {
        let mut layers: Vec<Layer> = layers
            .into_iter()
            .map(|(origin, values)| (origin, Self::fitting(values)))
            .filter(|(_, values)| !values.is_empty())
            .collect();
        layers.sort_by_key(|(origin, _)| Self::rank(origin));
        Rc::new(EmulatorSettings {
            layers: RefCell::new(layers),
            changed: Notifier::new(),
        })
    }

    pub fn value(&self, key: SettingKey) -> SettingValue {
        match self.answer(key) {
            Some((_, value)) if key != SettingKey::Model => value,
            _ => self.machine().setting(key),
        }
    }

    pub fn origin(&self, key: SettingKey) -> SettingOrigin {
        self.answer(key)
            .map_or(SettingOrigin::Default, |(origin, _)| origin)
    }

    /// The values offered for a key.
    pub fn allowed(&self, key: SettingKey) -> Vec<SettingValue> {
        use SettingValue as V;
        match key {
            // No A4000 preset: an A4000 runs as a fast A1200.
            SettingKey::Model => [
                AmigaModel::A500,
                AmigaModel::A500Plus,
                AmigaModel::A600,
                AmigaModel::A1200,
                AmigaModel::Cd32,
                AmigaModel::Cdtv,
            ]
            .map(V::Model)
            .to_vec(),
            SettingKey::Chipset => [Chipset::Ocs, Chipset::Ecs, Chipset::Aga]
                .map(V::Chipset)
                .to_vec(),
            SettingKey::Kickstart => [
                KickstartVersion::V1_2,
                KickstartVersion::V1_3,
                KickstartVersion::V2_04,
                KickstartVersion::V2_05,
                KickstartVersion::V3_0,
                KickstartVersion::V3_1,
                KickstartVersion::V3_1_4,
                KickstartVersion::V3_2,
            ]
            .map(V::Kickstart)
            .to_vec(),
            SettingKey::Cpu => [Cpu::M68000, Cpu::M68020, Cpu::M68030, Cpu::M68040]
                .map(V::Cpu)
                .to_vec(),
            SettingKey::Speed => [CpuSpeed::Real, CpuSpeed::Fastest].map(V::Speed).to_vec(),
            SettingKey::Jit | SettingKey::FastFloppy => vec![V::Flag(false), V::Flag(true)],
            // Amiberry's `chipmem_size`, `bogomem_size` and Zorro II `fastmem_size` (at most 8 MB).
            SettingKey::ChipMemory => [512, 1024, 2048].map(V::Kilobytes).to_vec(),
            SettingKey::SlowMemory => [0, 512].map(V::Kilobytes).to_vec(),
            SettingKey::FastMemory => [0, 1, 2, 4, 8].map(V::Megabytes).to_vec(),
            SettingKey::Video => [VideoStandard::Pal, VideoStandard::Ntsc]
                .map(V::Video)
                .to_vec(),
            SettingKey::HardDriveUse => [
                HardDriveUse::Whdload,
                HardDriveUse::Installable,
                HardDriveUse::No,
            ]
            .map(V::HardDriveUse)
            .to_vec(),
            SettingKey::Port0 | SettingKey::Port1 => [
                PortDevice::Mouse,
                PortDevice::Joystick,
                PortDevice::Cd32Pad,
                PortDevice::Keyboard,
                PortDevice::Nothing,
            ]
            .map(V::Port)
            .to_vec(),
        }
    }

    /// Sets the user's value; a value of the wrong kind for the key is ignored.
    pub fn set_override(&self, key: SettingKey, value: SettingValue) {
        if !Self::fits(key, value) {
            return;
        }
        self.change(|layers| {
            let Some((SettingOrigin::User, values)) = layers.first_mut() else {
                layers.insert(0, (SettingOrigin::User, vec![(key, value)]));
                return;
            };
            match values.iter_mut().find(|(other, _)| *other == key) {
                Some(entry) => entry.1 = value,
                None => values.push((key, value)),
            }
        });
    }

    /// Removes the user's value.
    pub fn reset(&self, key: SettingKey) {
        self.change(|layers| {
            if let Some((SettingOrigin::User, values)) = layers.first_mut() {
                values.retain(|(other, _)| *other != key);
            }
        });
    }

    /// Removes all of the user's values.
    pub fn reset_all(&self) {
        self.change(|layers| layers.retain(|(origin, _)| *origin != SettingOrigin::User));
    }

    /// The complete machine: the preset of model and chipset with every answer of the layers.
    pub fn machine(&self) -> Machine {
        let answer = |key| self.answer(key).map(|(_, value)| value);
        let model = match answer(SettingKey::Model) {
            Some(SettingValue::Model(model)) => model,
            _ => AmigaModel::A500,
        };
        // The lowest chipset gives the model's own preset; `of` raises it where needed.
        let chipset = match answer(SettingKey::Chipset) {
            Some(SettingValue::Chipset(chipset)) => chipset,
            _ => Chipset::Ocs,
        };
        let mut machine = MachineProfile::of(model, chipset).machine();
        for key in Self::KEYS {
            if key != SettingKey::Model
                && let Some(value) = answer(key)
            {
                machine.set_setting(key, value);
            }
        }
        machine
    }

    /// Replaces a layer below the user's: the hints of one provider, the guesses, or the defaults.
    /// A new provider's layer goes below the providers already there.
    pub fn set_layer(&self, origin: SettingOrigin, values: Vec<(SettingKey, SettingValue)>) {
        let values = Self::fitting(values);
        self.change(
            |layers| match layers.iter_mut().find(|(other, _)| *other == origin) {
                Some(layer) => layer.1 = values,
                None => {
                    let rank = Self::rank(&origin);
                    let at = layers
                        .iter()
                        .position(|(other, _)| Self::rank(other) > rank)
                        .unwrap_or(layers.len());
                    layers.insert(at, (origin, values));
                }
            },
        );
    }

    /// All layers, for storing.
    pub fn layers(&self) -> Vec<Layer> {
        self.layers.borrow().clone()
    }

    /// The first layer's origin and value for the key.
    fn answer(&self, key: SettingKey) -> Option<(SettingOrigin, SettingValue)> {
        self.layers.borrow().iter().find_map(|(origin, values)| {
            values
                .iter()
                .find(|(other, _)| *other == key)
                .map(|(_, value)| (origin.clone(), *value))
        })
    }

    /// The user's values.
    pub fn overrides(&self) -> Vec<(SettingKey, SettingValue)> {
        match self.layers.borrow().first() {
            Some((SettingOrigin::User, values)) => values.clone(),
            _ => Vec::new(),
        }
    }

    /// Changes the layers and notifies each key whose value or origin changed, then a change of the
    /// user's layer.
    fn change(&self, edit: impl FnOnce(&mut Vec<Layer>)) {
        let state = || Self::KEYS.map(|key| (self.value(key), self.origin(key)));
        let (before, user) = (state(), self.overrides());
        {
            let mut layers = self.layers.borrow_mut();
            edit(&mut layers);
            layers.retain(|(_, values)| !values.is_empty());
        }
        let after = state();
        for (key, (before, after)) in Self::KEYS.into_iter().zip(before.iter().zip(&after)) {
            if before != after {
                self.changed.emit(EmulatorSettingsChange::Value(key));
            }
        }
        if self.overrides() != user {
            self.changed.emit(EmulatorSettingsChange::User);
        }
    }

    /// The values that have the kind their key needs.
    fn fitting(values: Vec<(SettingKey, SettingValue)>) -> Vec<(SettingKey, SettingValue)> {
        values
            .into_iter()
            .filter(|&(key, value)| Self::fits(key, value))
            .collect()
    }

    fn fits(key: SettingKey, value: SettingValue) -> bool {
        mem::discriminant(&MachineProfile::A500.machine().setting(key)) == mem::discriminant(&value)
    }

    /// The place of a layer, highest first.
    fn rank(origin: &SettingOrigin) -> u8 {
        match origin {
            SettingOrigin::User => 0,
            SettingOrigin::GameDatabase(_) => 1,
            SettingOrigin::Guessed => 2,
            SettingOrigin::Default => 3,
        }
    }
}

impl Observable for EmulatorSettings {
    type Change = EmulatorSettingsChange;

    fn changed(&self) -> &Notifier<EmulatorSettingsChange> {
        &self.changed
    }
}

/// A machine read and written per setting.
trait MachineSettings {
    fn setting(&self, key: SettingKey) -> SettingValue;
    /// Ignores a value of the wrong kind.
    fn set_setting(&mut self, key: SettingKey, value: SettingValue);
}

impl MachineSettings for Machine {
    fn setting(&self, key: SettingKey) -> SettingValue {
        match key {
            SettingKey::Model => SettingValue::Model(self.model),
            SettingKey::Chipset => SettingValue::Chipset(self.chipset),
            SettingKey::Kickstart => SettingValue::Kickstart(self.kickstart),
            SettingKey::Cpu => SettingValue::Cpu(self.cpu),
            SettingKey::Speed => SettingValue::Speed(self.speed),
            SettingKey::Jit => SettingValue::Flag(self.jit),
            SettingKey::ChipMemory => SettingValue::Kilobytes(self.chip_kb),
            SettingKey::SlowMemory => SettingValue::Kilobytes(self.slow_kb),
            SettingKey::FastMemory => SettingValue::Megabytes(self.fast_mb),
            SettingKey::Video => SettingValue::Video(self.video),
            SettingKey::FastFloppy => SettingValue::Flag(self.fast_floppy),
            // Not part of the machine: a game runs from a hard drive only when a layer says so.
            SettingKey::HardDriveUse => SettingValue::HardDriveUse(HardDriveUse::No),
            SettingKey::Port0 => SettingValue::Port(self.port0),
            SettingKey::Port1 => SettingValue::Port(self.port1),
        }
    }

    fn set_setting(&mut self, key: SettingKey, value: SettingValue) {
        match (key, value) {
            (SettingKey::Model, SettingValue::Model(model)) => self.model = model,
            (SettingKey::Chipset, SettingValue::Chipset(chipset)) => self.chipset = chipset,
            (SettingKey::Kickstart, SettingValue::Kickstart(version)) => self.kickstart = version,
            (SettingKey::Cpu, SettingValue::Cpu(cpu)) => self.cpu = cpu,
            (SettingKey::Speed, SettingValue::Speed(speed)) => self.speed = speed,
            (SettingKey::Jit, SettingValue::Flag(jit)) => self.jit = jit,
            (SettingKey::ChipMemory, SettingValue::Kilobytes(size)) => self.chip_kb = size,
            (SettingKey::SlowMemory, SettingValue::Kilobytes(size)) => self.slow_kb = size,
            (SettingKey::FastMemory, SettingValue::Megabytes(size)) => self.fast_mb = size,
            (SettingKey::Video, SettingValue::Video(video)) => self.video = video,
            (SettingKey::FastFloppy, SettingValue::Flag(fast)) => self.fast_floppy = fast,
            (SettingKey::Port0, SettingValue::Port(device)) => self.port0 = device,
            (SettingKey::Port1, SettingValue::Port(device)) => self.port1 = device,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use arl_observable::Subscription;

    use super::*;
    use crate::ProviderId;

    fn database(provider: &str) -> SettingOrigin {
        SettingOrigin::GameDatabase(ProviderId(provider.into()))
    }

    /// The keys whose value or origin changed.
    fn record(settings: &EmulatorSettings) -> (Rc<RefCell<Vec<SettingKey>>>, Subscription) {
        let log = Rc::new(RefCell::new(Vec::new()));
        let subscription = settings.changed().subscribe({
            let log = log.clone();
            move |change| {
                if let EmulatorSettingsChange::Value(key) = change {
                    log.borrow_mut().push(*key)
                }
            }
        });
        (log, subscription)
    }

    /// Each value is the machine's.
    fn assert_consistent(settings: &EmulatorSettings) {
        let machine = settings.machine();
        for key in EmulatorSettings::KEYS {
            if key != SettingKey::HardDriveUse {
                assert_eq!(settings.value(key), machine.setting(key), "{key:?}");
            }
        }
    }

    #[test]
    fn the_first_layer_answers() {
        use SettingValue as V;
        let settings = EmulatorSettings::new(vec![
            (
                SettingOrigin::Guessed,
                vec![
                    (SettingKey::Model, V::Model(AmigaModel::A500)),
                    (SettingKey::Video, V::Video(VideoStandard::Ntsc)),
                ],
            ),
            (
                database("amigavision"),
                vec![
                    (SettingKey::Video, V::Video(VideoStandard::Pal)),
                    (SettingKey::FastFloppy, V::Flag(true)),
                    // Of the wrong kind: dropped.
                    (SettingKey::Kickstart, V::Flag(true)),
                ],
            ),
        ]);
        assert_eq!(
            settings.value(SettingKey::Video),
            V::Video(VideoStandard::Pal)
        );
        assert_eq!(settings.origin(SettingKey::Video), database("amigavision"));
        assert_eq!(settings.value(SettingKey::FastFloppy), V::Flag(true));
        assert_eq!(settings.origin(SettingKey::Model), SettingOrigin::Guessed);
        assert_eq!(
            settings.value(SettingKey::Kickstart),
            V::Kickstart(KickstartVersion::V1_3)
        );
        assert_eq!(
            settings.origin(SettingKey::Kickstart),
            SettingOrigin::Default
        );
        assert_eq!(
            settings.value(SettingKey::HardDriveUse),
            V::HardDriveUse(HardDriveUse::No)
        );
        assert_eq!(
            settings.machine(),
            Machine {
                fast_floppy: true,
                ..MachineProfile::A500.machine()
            }
        );
        assert_consistent(&settings);
        assert_eq!(
            settings
                .layers()
                .iter()
                .map(|(origin, _)| origin.clone())
                .collect::<Vec<_>>(),
            [database("amigavision"), SettingOrigin::Guessed]
        );
    }

    #[test]
    fn without_layers_an_a500() {
        let settings = EmulatorSettings::new(Vec::new());
        assert_eq!(settings.machine(), MachineProfile::A500.machine());
        assert_eq!(settings.origin(SettingKey::Model), SettingOrigin::Default);
        assert_consistent(&settings);
    }

    #[test]
    fn the_model_follows_the_chipset() {
        use SettingValue as V;
        // A floppy game whose name says AGA.
        let settings = EmulatorSettings::new(vec![(
            SettingOrigin::Guessed,
            vec![
                (SettingKey::Model, V::Model(AmigaModel::A500)),
                (SettingKey::Chipset, V::Chipset(Chipset::Aga)),
            ],
        )]);
        assert_eq!(
            settings.value(SettingKey::Model),
            V::Model(AmigaModel::A1200)
        );
        assert_eq!(settings.origin(SettingKey::Model), SettingOrigin::Guessed);
        assert_eq!(settings.machine(), MachineProfile::A1200.machine());
        assert_consistent(&settings);

        settings.set_override(SettingKey::Model, V::Model(AmigaModel::A600));
        assert_eq!(
            settings.value(SettingKey::Model),
            V::Model(AmigaModel::A1200)
        );
        settings.set_override(SettingKey::Chipset, V::Chipset(Chipset::Ecs));
        assert_eq!(settings.machine(), MachineProfile::A600.machine());
        assert_eq!(settings.origin(SettingKey::Model), SettingOrigin::User);
        assert_consistent(&settings);

        // A chipset below the model's own.
        settings.set_override(SettingKey::Model, V::Model(AmigaModel::A1200));
        settings.set_override(SettingKey::Chipset, V::Chipset(Chipset::Ocs));
        assert_eq!(
            settings.machine(),
            Machine {
                chipset: Chipset::Ocs,
                ..MachineProfile::A1200.machine()
            }
        );
        assert_consistent(&settings);
    }

    #[test]
    fn overrides_notify_and_reset() {
        use SettingValue as V;
        let settings = EmulatorSettings::new(vec![(
            SettingOrigin::Guessed,
            vec![(SettingKey::Model, V::Model(AmigaModel::A500))],
        )]);
        let (log, _subscription) = record(&settings);
        let users = Rc::new(RefCell::new(0));
        let _users = settings.changed().subscribe({
            let users = users.clone();
            move |change| *users.borrow_mut() += u32::from(*change == EmulatorSettingsChange::User)
        });

        settings.set_override(SettingKey::Model, V::Model(AmigaModel::A1200));
        assert_eq!(settings.origin(SettingKey::Model), SettingOrigin::User);
        assert_eq!(
            settings.overrides(),
            [(SettingKey::Model, V::Model(AmigaModel::A1200))]
        );
        assert_eq!(*users.borrow(), 1);
        // The preset of the new model changes what no layer answers.
        for key in [
            SettingKey::Model,
            SettingKey::Chipset,
            SettingKey::Kickstart,
            SettingKey::Cpu,
            SettingKey::ChipMemory,
            SettingKey::SlowMemory,
        ] {
            assert!(log.borrow().contains(&key), "{key:?}");
        }
        assert!(!log.borrow().contains(&SettingKey::Video));

        log.borrow_mut().clear();
        settings.set_override(SettingKey::Model, V::Model(AmigaModel::A1200));
        settings.set_override(SettingKey::Jit, V::Megabytes(4));
        assert!(log.borrow().is_empty());
        assert_eq!(*users.borrow(), 1, "the user's layer is the same");
        assert_eq!(settings.value(SettingKey::Jit), V::Flag(false));

        settings.set_override(SettingKey::Jit, V::Flag(true));
        assert_eq!(*log.borrow(), [SettingKey::Jit]);
        log.borrow_mut().clear();
        settings.reset(SettingKey::Model);
        assert_eq!(
            settings.value(SettingKey::Model),
            V::Model(AmigaModel::A500)
        );
        assert_eq!(settings.origin(SettingKey::Model), SettingOrigin::Guessed);
        assert!(log.borrow().contains(&SettingKey::Kickstart));
        assert!(!log.borrow().contains(&SettingKey::Jit));

        // The same value as below still changes the origin.
        log.borrow_mut().clear();
        settings.set_override(SettingKey::Video, V::Video(VideoStandard::Pal));
        assert_eq!(*log.borrow(), [SettingKey::Video]);

        log.borrow_mut().clear();
        settings.reset_all();
        assert_eq!(*log.borrow(), [SettingKey::Jit, SettingKey::Video]);
        assert_eq!(settings.origin(SettingKey::Jit), SettingOrigin::Default);
        assert!(
            settings
                .layers()
                .iter()
                .all(|(origin, _)| *origin != SettingOrigin::User)
        );
        settings.reset(SettingKey::Jit);
        assert_eq!(log.borrow().len(), 2);
        assert!(settings.overrides().is_empty());
        // Set Model, Jit, Video; reset Model and all.
        assert_eq!(*users.borrow(), 5);
        settings.set_layer(database("whdload"), vec![(SettingKey::Jit, V::Flag(true))]);
        assert_eq!(*users.borrow(), 5, "another layer");
    }

    #[test]
    fn layers_are_replaced_in_place() {
        use SettingValue as V;
        let settings = EmulatorSettings::new(Vec::new());
        settings.set_override(SettingKey::Cpu, V::Cpu(Cpu::M68020));
        settings.set_layer(
            SettingOrigin::Default,
            vec![(SettingKey::FastFloppy, V::Flag(true))],
        );
        settings.set_layer(
            database("amigavision"),
            vec![(SettingKey::Chipset, V::Chipset(Chipset::Ecs))],
        );
        // Below the provider already there.
        settings.set_layer(
            database("whdload_db"),
            vec![
                (SettingKey::Chipset, V::Chipset(Chipset::Aga)),
                (SettingKey::Video, V::Video(VideoStandard::Ntsc)),
                (SettingKey::Cpu, V::Cpu(Cpu::M68030)),
            ],
        );
        settings.set_layer(
            SettingOrigin::Guessed,
            vec![(SettingKey::Kickstart, V::Flag(true))],
        );
        assert_eq!(
            settings
                .layers()
                .iter()
                .map(|(origin, _)| origin.clone())
                .collect::<Vec<_>>(),
            [
                SettingOrigin::User,
                database("amigavision"),
                database("whdload_db"),
                SettingOrigin::Default
            ]
        );
        assert_eq!(
            (
                settings.value(SettingKey::Chipset),
                settings.origin(SettingKey::Chipset)
            ),
            (V::Chipset(Chipset::Ecs), database("amigavision"))
        );
        assert_eq!(settings.origin(SettingKey::Video), database("whdload_db"));
        assert_eq!(settings.value(SettingKey::Cpu), V::Cpu(Cpu::M68020));
        assert_eq!(
            settings.origin(SettingKey::FastFloppy),
            SettingOrigin::Default
        );

        let (log, _subscription) = record(&settings);
        settings.set_layer(database("amigavision"), Vec::new());
        assert_eq!(
            settings.value(SettingKey::Chipset),
            V::Chipset(Chipset::Aga)
        );
        assert!(log.borrow().contains(&SettingKey::Chipset));
        assert_eq!(settings.layers().len(), 3);
        assert_consistent(&settings);
    }

    #[test]
    fn allowed_values_fit_their_key_and_hold_the_presets() {
        let settings = EmulatorSettings::new(Vec::new());
        let presets = [
            MachineProfile::A500,
            MachineProfile::A500Plus,
            MachineProfile::A600,
            MachineProfile::A1200,
            MachineProfile::A1200Fast,
            MachineProfile::Cd32,
            MachineProfile::Cdtv,
        ];
        for key in EmulatorSettings::KEYS {
            let allowed = settings.allowed(key);
            assert!(
                allowed
                    .iter()
                    .all(|&value| EmulatorSettings::fits(key, value)),
                "{key:?}"
            );
            for profile in presets {
                let value = profile.machine().setting(key);
                assert!(allowed.contains(&value), "{key:?} {profile:?}");
            }
        }
    }
}
