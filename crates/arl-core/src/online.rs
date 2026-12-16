// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::rc::Rc;

use arl_model::Source;

use crate::Context;

/// Fetches the lists of the online sources and keeps their games in the library.
pub struct Online {
    ctx: Context,
}

impl Online {
    pub fn new(ctx: &Context) -> Rc<Online> {
        Rc::new(Online { ctx: ctx.clone() })
    }

    pub fn update_lists(&self) {
        todo!()
    }

    pub fn update(&self, source: &Rc<Source>) {
        todo!()
    }
}
