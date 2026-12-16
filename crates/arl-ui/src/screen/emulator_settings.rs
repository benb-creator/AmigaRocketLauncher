//! Emulator settings of a game (`ux.md` 2.5, "Emulator settings for this game"): each setting of
//! the chosen copy with its value and where the value comes from; a sub-list picks another value,
//! which becomes the user's, and "Reset to automatic" takes the user's values back.

use std::rc::Rc;

use arl_model::{
    Cpu, CpuSpeed, EmulatorSettings, Game, HardDriveUse, PortDevice, SettingKey, SettingOrigin,
    SettingValue, VideoStandard,
};
use arl_observable::{Observable, Subscriptions};

use crate::bind::Watch;
use crate::screen::details::Named;
use crate::screen::launch::Player;
use crate::screen::panels::{Event, Item, Line, Sheet};
use crate::screen::{Hint, Overlay, Transition};
use crate::text::Stage;
use crate::texts::{Texts, Word};
use crate::widget::panel::Side;
use crate::{Action, NodeId};

/// The words of emulator settings: their names, values and origins.
pub(crate) struct SettingNames<'a> {
    texts: &'a Texts,
}

impl<'a> SettingNames<'a> {
    /// The settings in the order they are listed.
    pub(crate) const KEYS: [SettingKey; 14] = [
        SettingKey::Kickstart,
        SettingKey::Model,
        SettingKey::Chipset,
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

    pub(crate) fn new(texts: &'a Texts) -> SettingNames<'a> {
        SettingNames { texts }
    }

    pub(crate) fn key(&self, key: SettingKey) -> &'static str {
        self.texts.get(match key {
            SettingKey::Model => Word::AmigaModel,
            SettingKey::Chipset => Word::Chipset,
            SettingKey::Kickstart => Word::KickstartSetting,
            SettingKey::Cpu => Word::Processor,
            SettingKey::Speed => Word::ProcessorSpeed,
            SettingKey::Jit => Word::Jit,
            SettingKey::ChipMemory => Word::ChipMemory,
            SettingKey::SlowMemory => Word::SlowMemory,
            SettingKey::FastMemory => Word::FastMemory,
            SettingKey::Video => Word::Display,
            SettingKey::FastFloppy => Word::FastFloppy,
            SettingKey::HardDriveUse => Word::RunsFromHardDrive,
            SettingKey::Port0 => Word::Port1,
            SettingKey::Port1 => Word::Port2,
        })
    }

    /// The name of a group of settings on the details page, by its first setting.
    pub(crate) fn group(&self, key: SettingKey) -> &'static str {
        match key {
            SettingKey::Cpu => self.texts.get(Word::Processor),
            SettingKey::ChipMemory => self.texts.get(Word::Memory),
            key => self.key(key),
        }
    }

    pub(crate) fn value(&self, value: SettingValue) -> String {
        let texts = self.texts;
        let word = |word| texts.get(word).to_owned();
        match value {
            SettingValue::Model(model) => model.name().to_owned(),
            SettingValue::Chipset(chipset) => chipset.name().to_owned(),
            SettingValue::Kickstart(version) => version.name().to_owned(),
            SettingValue::Cpu(cpu) => match cpu {
                Cpu::M68000 => "68000",
                Cpu::M68020 => "68020",
                Cpu::M68030 => "68030",
                Cpu::M68040 => "68040",
            }
            .to_owned(),
            SettingValue::Speed(CpuSpeed::Real) => word(Word::RealSpeed),
            SettingValue::Speed(CpuSpeed::Fastest) => word(Word::Fastest),
            SettingValue::Flag(true) => word(Word::Yes),
            SettingValue::Flag(false) => word(Word::No),
            SettingValue::Kilobytes(size) if size >= 1024 && size % 1024 == 0 => {
                texts.fill(Word::Megabytes, &[&(size / 1024).to_string()])
            }
            SettingValue::Kilobytes(size) => texts.fill(Word::Kilobytes, &[&size.to_string()]),
            SettingValue::Megabytes(size) => texts.fill(Word::Megabytes, &[&size.to_string()]),
            SettingValue::Video(VideoStandard::Pal) => "PAL".to_owned(),
            SettingValue::Video(VideoStandard::Ntsc) => "NTSC".to_owned(),
            SettingValue::Port(port) => word(match port {
                PortDevice::Mouse => Word::Mouse,
                PortDevice::Joystick => Word::Joystick,
                PortDevice::Cd32Pad => Word::Cd32Pad,
                PortDevice::Keyboard => Word::Keyboard,
                PortDevice::Nothing => Word::NoDevice,
            }),
            SettingValue::HardDriveUse(HardDriveUse::Whdload) => word(Word::Whdload),
            SettingValue::HardDriveUse(HardDriveUse::Installable) => word(Word::Installable),
            SettingValue::HardDriveUse(HardDriveUse::No) => word(Word::No),
        }
    }

    /// A value as a part of its group's line: memory says which, none of slow or fast memory is left out.
    pub(crate) fn part(&self, key: SettingKey, value: SettingValue) -> Option<String> {
        let shown = self.value(value);
        let word = match (key, value) {
            (SettingKey::SlowMemory, SettingValue::Kilobytes(0))
            | (SettingKey::FastMemory, SettingValue::Megabytes(0)) => return None,
            (SettingKey::ChipMemory, _) => Word::ChipPart,
            (SettingKey::SlowMemory, _) => Word::SlowPart,
            (SettingKey::FastMemory, _) => Word::FastPart,
            _ => return Some(shown),
        };
        Some(self.texts.fill(word, &[&shown]))
    }

    /// Where a value comes from: "game database", "guessed", "your setting".
    pub(crate) fn origin(&self, origin: &SettingOrigin) -> &'static str {
        self.texts.get(match origin {
            SettingOrigin::User => Word::OriginUser,
            SettingOrigin::GameDatabase(_) => Word::OriginDatabase,
            SettingOrigin::Guessed => Word::OriginGuessed,
            SettingOrigin::Default => Word::OriginDefault,
        })
    }
}

/// A list of the panel.
#[derive(Clone, Debug, PartialEq)]
enum Level {
    Top,
    /// The values offered for a setting.
    Pick(SettingKey),
}

/// What a row stands for.
#[derive(Clone, Debug, PartialEq)]
enum Key {
    Setting(SettingKey),
    /// A value of the setting picked, by its place in `EmulatorSettings::allowed`.
    Value(usize),
    Reset,
}

/// The emulator settings of the chosen copy of a game; a right panel, 600 wide.
pub struct EmulatorSettingsPanel {
    settings: Rc<EmulatorSettings>,
    texts: Texts,
    sheet: Sheet<Level, Key>,
    changed: Watch,
    _subscriptions: Subscriptions,
}

impl EmulatorSettingsPanel {
    pub const WIDTH: f32 = 600.0;

    /// The settings of the game's chosen copy; none for a game without copies.
    pub fn new<U: Player>(ui: &mut U, game: &Game) -> Option<EmulatorSettingsPanel> {
        let settings = game.chosen()?.settings().clone();
        let texts = Texts::new(ui.texts().language());
        let changed = Watch::new(ui.frames());
        let mut subscriptions = Subscriptions::default();
        subscriptions.add(changed.on(settings.changed()));
        let sheet = Sheet::new(
            ui,
            Side::Right,
            Self::WIDTH,
            texts.get(Word::EmulatorSettings),
            None,
            Level::Top,
        );
        let mut panel = EmulatorSettingsPanel {
            settings,
            texts,
            sheet,
            changed,
            _subscriptions: subscriptions,
        };
        panel.refresh(ui);
        Some(panel)
    }

    /// The rows of the current list: text, value and whether it is enabled.
    #[cfg(test)]
    pub(crate) fn rows(&self) -> Vec<(String, String, bool)> {
        self.sheet.lines()
    }

    #[cfg(test)]
    pub(crate) fn focus_row(&mut self, stage: &mut impl Stage, text: &str) {
        self.sheet.focus_text(stage, text);
    }

    fn refresh(&mut self, stage: &mut impl Stage) {
        let items = self.items(&self.sheet.level().clone());
        self.sheet.show(stage, items);
    }

    fn items(&self, level: &Level) -> Vec<Item<Key>> {
        let names = SettingNames::new(&self.texts);
        let settings = &self.settings;
        match level {
            Level::Top => {
                let mut items: Vec<Item<Key>> = SettingNames::KEYS
                    .into_iter()
                    .map(|key| {
                        let origin = settings.origin(key);
                        let value = format!(
                            "{} · {}",
                            names.value(settings.value(key)),
                            names.origin(&origin)
                        );
                        Line::new(Key::Setting(key), names.key(key))
                            .value(value, origin == SettingOrigin::User)
                            .row()
                    })
                    .collect();
                let overridden = SettingNames::KEYS
                    .into_iter()
                    .any(|key| settings.origin(key) == SettingOrigin::User);
                items.push(Item::Divider);
                items.push(
                    Line::new(Key::Reset, self.texts.get(Word::ResetToAutomatic))
                        .enabled(overridden)
                        .row(),
                );
                items
            }
            Level::Pick(key) => {
                let current = settings.value(*key);
                (settings.allowed(*key).into_iter().enumerate())
                    .map(|(at, value)| {
                        Line::new(Key::Value(at), names.value(value))
                            .current(value == current)
                            .row()
                    })
                    .collect()
            }
        }
    }

    fn choose(&mut self, stage: &mut impl Stage, key: Key) {
        match key {
            Key::Setting(setting) => {
                let items = self.items(&Level::Pick(setting));
                let title = SettingNames::new(&self.texts).key(setting);
                self.sheet.push(stage, Level::Pick(setting), title, items);
                let current = self.settings.value(setting);
                if let Some(at) =
                    (self.settings.allowed(setting).iter()).position(|value| *value == current)
                {
                    self.sheet.set_focus(stage, &Key::Value(at));
                }
            }
            Key::Value(at) => {
                if let Level::Pick(setting) = *self.sheet.level()
                    && let Some(value) = self.settings.allowed(setting).get(at)
                {
                    self.settings.set_override(setting, *value);
                }
                self.sheet.pop(stage);
            }
            Key::Reset => self.settings.reset_all(),
        }
    }
}

impl<U: Player + 'static> Overlay<U> for EmulatorSettingsPanel {
    fn root(&self) -> NodeId {
        self.sheet.panel().root()
    }

    fn enter(&mut self, ui: &mut U) {
        self.sheet.panel().open(ui);
    }

    fn leave(&mut self, ui: &mut U) {
        self.sheet.panel().close(ui);
    }

    fn update(&mut self, ui: &mut U) {
        if self.changed.take() {
            self.refresh(ui);
        }
        self.sheet.update(ui);
    }

    fn act(&mut self, action: &Action, ui: &mut U) -> Transition<U> {
        let transition = match self.sheet.act(action, ui) {
            Event::Chosen(key) => {
                self.choose(ui, key);
                Transition::Stay
            }
            Event::Used => Transition::Stay,
            Event::Close => Transition::Close,
            Event::Pass => Transition::Pass,
        };
        self.refresh(ui);
        transition
    }

    fn hints(&self) -> Vec<Hint> {
        self.sheet.hints(&self.texts, Word::Change)
    }
}
