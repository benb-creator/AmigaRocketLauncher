// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::rc::Rc;

use arl_model::{Game, Source};
use arl_observable::Value;

use crate::{Context, Job};

/// "Prepare stick for THEA1200": copies and converts games and writes the stick catalog.
pub struct StickPrep {
    ctx: Context,
    result: Value<Option<Rc<PrepResult>>>,
}

impl StickPrep {
    pub fn new(ctx: &Context) -> Rc<StickPrep> {
        Rc::new(StickPrep { ctx: ctx.clone(), result: Value::new(None) })
    }

    pub fn plan(&self, target: &Rc<Source>, then: impl FnOnce(PrepPlan) + 'static) {
        todo!()
    }

    pub fn start(&self, plan: PrepPlan) -> Rc<Job> {
        todo!()
    }

    /// The result of the last preparation.
    pub fn result(&self) -> &Value<Option<Rc<PrepResult>>> {
        &self.result
    }
}

/// What a preparation would do.
#[derive(Clone, Debug)]
pub struct PrepPlan {
    pub copy: Vec<Rc<Game>>,
    pub convert: Vec<Rc<Game>>,
    pub impossible: Vec<(Rc<Game>, PrepObstacle)>,
    pub needed: u64,
    pub free: u64,
}

/// Why a game cannot be put on the stick for THEA1200.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrepObstacle {
    OnlineOnly,
    /// An image format that cannot be converted (IPF, SCP, CHD).
    UnsupportedImage,
    EncryptedDms,
    Unreadable,
}

/// What a preparation did.
#[derive(Clone, Debug, PartialEq)]
pub struct PrepResult {
    pub copied: u32,
    pub converted: u32,
    pub failed: Vec<(Rc<Game>, PrepObstacle)>,
}
