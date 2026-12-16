// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::rc::Rc;
use std::sync::Arc;

use arl_observable::{Notifier, Prop, observable};

use crate::{
    Availability, EmulatorSettings, Format, Language, Media, ParsedName, RelPath, SourceId,
    VariantId, VariantRow,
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
    /// The variant of a stored row; availability starts as `Local`.
    pub(crate) fn new(row: VariantRow) -> Rc<Variant> {
        Rc::new(Variant {
            id: row.id,
            source: row.source,
            folder: row.folder,
            media: row.media,
            name: row.name,
            languages: row.languages,
            licence: row.licence,
            availability: Prop::new(Availability::Local),
            hashes_known: Prop::new(row.hashes_known),
            settings: EmulatorSettings::new(row.settings),
            changed: Notifier::new(),
        })
    }

    pub fn format(&self) -> Format {
        todo!()
    }

    pub fn size(&self) -> u64 {
        todo!()
    }

    /// The emulator settings of this copy; model and chipset come from there.
    pub fn settings(&self) -> &Rc<EmulatorSettings> {
        &self.settings
    }
}
