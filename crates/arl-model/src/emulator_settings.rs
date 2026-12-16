// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use arl_observable::{Notifier, Observable};

use crate::{Machine, SettingKey, SettingOrigin, SettingValue};

/// The emulator settings of one variant, in layers: the user's, game databases, guessed, defaults.
pub struct EmulatorSettings {
    /// Highest first; the first layer that has a key answers.
    layers: RefCell<Vec<(SettingOrigin, Vec<(SettingKey, SettingValue)>)>>,
    changed: Notifier<EmulatorSettingsChange>,
}

/// A change of an `EmulatorSettings`: the value of one key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EmulatorSettingsChange {
    Value(SettingKey),
}

impl EmulatorSettings {
    pub fn new(layers: Vec<(SettingOrigin, Vec<(SettingKey, SettingValue)>)>) -> Rc<EmulatorSettings> {
        Rc::new(EmulatorSettings { layers: RefCell::new(layers), changed: Notifier::new() })
    }

    pub fn value(&self, key: SettingKey) -> SettingValue {
        todo!()
    }

    pub fn origin(&self, key: SettingKey) -> SettingOrigin {
        todo!()
    }

    pub fn allowed(&self, key: SettingKey) -> Vec<SettingValue> {
        todo!()
    }

    /// Sets the user's value.
    pub fn set_override(&self, key: SettingKey, value: SettingValue) {
        todo!()
    }

    /// Removes the user's value.
    pub fn reset(&self, key: SettingKey) {
        todo!()
    }

    pub fn reset_all(&self) {
        todo!()
    }

    pub fn machine(&self) -> Machine {
        todo!()
    }

    /// Replaces one layer below the user's: the hints of one provider, the guesses, or the defaults.
    pub fn set_layer(&self, origin: SettingOrigin, values: Vec<(SettingKey, SettingValue)>) {
        todo!()
    }

    /// All layers, for storing.
    pub fn layers(&self) -> Vec<(SettingOrigin, Vec<(SettingKey, SettingValue)>)> {
        todo!()
    }
}

impl Observable for EmulatorSettings {
    type Change = EmulatorSettingsChange;

    fn changed(&self) -> &Notifier<EmulatorSettingsChange> {
        &self.changed
    }
}
