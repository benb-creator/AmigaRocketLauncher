// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::rc::Rc;

use arl_model::RomSet;
use arl_observable::Value;

use crate::Context;

/// Searches the places for Kickstart ROMs and fills the `RomSet`.
pub struct Roms {
    ctx: Context,
    scanning: Value<bool>,
}

impl Roms {
    /// Where the user can buy ROMs (Amiga Forever).
    pub const SHOP_ADDRESS: &'static str = "https://www.amigaforever.com/";
    /// The folder on a stick to copy ROMs to.
    pub const FOLDER_NAME: &'static str = "Kickstarts";

    pub fn new(ctx: &Context) -> Rc<Roms> {
        Rc::new(Roms { ctx: ctx.clone(), scanning: Value::new(false) })
    }

    pub fn set(&self) -> &Rc<RomSet> {
        &self.ctx.roms
    }

    pub fn scanning(&self) -> &Value<bool> {
        &self.scanning
    }

    pub fn check_again(&self) {
        todo!()
    }
}
