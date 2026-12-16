// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::sync::Arc;

use arl_model::{FileRef, RelPath, ScannedGame};

use crate::FileType;

/// One folder or container: its entries with detected types and small heads.
#[derive(Clone, Debug)]
pub struct Listing {
    /// The folder, or the folder of the container.
    pub folder: RelPath,
    /// The container this listing is the content of; none for a folder.
    pub container: Option<FileRef>,
    pub entries: Vec<ListingEntry>,
}

/// One file of a listing.
#[derive(Clone, Debug)]
pub struct ListingEntry {
    pub file: FileRef,
    pub file_type: FileType,
    /// The first bytes of the file.
    pub head: Arc<[u8]>,
}

/// Which entries of a listing a recogniser has taken.
#[derive(Clone, Debug, Default)]
pub struct Claims {
    claimed: Vec<bool>,
}

impl Claims {
    pub fn new(entries: usize) -> Claims {
        Claims { claimed: vec![false; entries] }
    }

    pub fn claim(&mut self, entry: usize) {
        todo!()
    }

    pub fn is_claimed(&self, entry: usize) -> bool {
        todo!()
    }
}

/// Finds games of one kind in a listing (Chain of Responsibility).
pub trait Recogniser {
    /// Claims entries of the listing and returns the games they form.
    fn recognise(&self, listing: &Listing, claimed: &mut Claims) -> Vec<ScannedGame>;
}

/// The factory of recognisers.
pub struct Recognisers;

impl Recognisers {
    /// WHDLoad, CD, hard file, floppy: in this order.
    pub fn all() -> Vec<Box<dyn Recogniser>> {
        todo!()
    }
}
