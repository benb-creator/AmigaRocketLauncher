//! Images on the way to the screen: requests, the media pool that makes their bitmaps on worker
//! threads with a disk cache, and the texture cache that uploads them and keeps them in a budget.

mod cache;
mod disk;
mod pool;
mod sprites;

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use arl_core::DeviceClass;
use arl_media::{Colour, CoverFacts, Recipe, ThumbSize};

use crate::TextureId;

pub use cache::TextureCache;
pub use disk::DiskCache;
pub use pool::MediaPool;
pub use sprites::{Icon, Sprites};

/// An image the UI wants as a texture.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageRequest {
    pub source: ImageSource,
    pub recipe: Recipe,
    pub priority: ImagePriority,
}

/// Where the pixels come from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ImageSource {
    /// `version` is the cover version, so a changed file is loaded again.
    File {
        path: Arc<Path>,
        version: u32,
    },
    /// A generated cover, with the image if there is one.
    Generated {
        cover: CoverFacts,
        image: Option<Arc<Path>>,
    },
    Qr(Arc<str>),
}

/// Which requests the media pool works on first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ImagePriority {
    /// Visible rows.
    Visible,
    /// Two rows around.
    Near,
}

/// A pending or finished image request; dropping the last handle cancels a request that has not
/// started. While a handle lives, its texture stays in the cache.
#[derive(Clone, Debug)]
pub struct ImageHandle {
    ticket: Rc<Ticket>,
}

impl ImageHandle {
    pub fn state(&self) -> ImageState {
        self.ticket.state.get()
    }
}

/// What the handles of one request share.
#[derive(Debug)]
struct Ticket {
    state: Cell<ImageState>,
    /// The media pool's job holds a weak reference: when the last handle is dropped, it is not started.
    wanted: Arc<()>,
}

impl Ticket {
    fn new(state: ImageState) -> Rc<Ticket> {
        Rc::new(Ticket {
            state: Cell::new(state),
            wanted: Arc::new(()),
        })
    }
}

/// The state of an image request.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ImageState {
    Loading,
    Ready(Texture),
    Failed,
}

/// A texture on the display, made from an image or a text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Texture {
    pub id: TextureId,
    /// In pixels.
    pub width: u32,
    pub height: u32,
    /// The ambient colour of an image (`ux.md` 1.6); white for text.
    pub ambient: Colour,
}

impl Texture {
    fn bytes(self) -> usize {
        self.width as usize * self.height as usize * 4
    }
}

/// Image sizes and limits of a device class (architecture 6.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    /// The grid thumbnail; Details and the launch screen use the next size up.
    pub thumb: ThumbSize,
    /// Bytes of textures in the texture cache.
    pub textures: usize,
    /// Bytes of thumbnail files in the disk cache.
    pub disk: u64,
    /// Threads of the media pool.
    pub workers: usize,
}

impl Budget {
    pub fn of(class: DeviceClass) -> Budget {
        const MB: usize = 1 << 20;
        match class {
            DeviceClass::Small => Budget {
                thumb: ThumbSize::S160,
                textures: 48 * MB,
                disk: 200 * MB as u64,
                workers: 1,
            },
            DeviceClass::Standard => Budget {
                thumb: ThumbSize::S240,
                textures: 128 * MB,
                disk: 500 * MB as u64,
                workers: 2,
            },
            DeviceClass::Large => Budget {
                thumb: ThumbSize::S480,
                textures: 256 * MB,
                disk: 500 * MB as u64,
                workers: 2,
            },
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
