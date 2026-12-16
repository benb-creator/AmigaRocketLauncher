//! Images on the way to the screen: requests, the media pool, the texture cache (task T18).

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use arl_media::{Colour, Recipe};

use crate::TextureId;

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
    File { path: Arc<Path>, version: u32 },
    /// A generated cover with the title, on the image if there is one.
    Generated { title: Arc<str>, image: Option<Arc<Path>> },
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

/// A pending or finished image request; dropping the handle cancels a request that has not started.
pub struct ImageHandle {
    state: Rc<Cell<ImageState>>,
}

impl ImageHandle {
    pub fn state(&self) -> ImageState {
        self.state.get()
    }
}

/// The state of an image request.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ImageState {
    Loading,
    /// The texture and the ambient colour of the image.
    Ready(TextureId, Colour),
    Failed,
}

/// Textures by request, least recently used out, limited in bytes; visible textures are pinned.
pub struct TextureCache {}

/// Worker threads that decode and compose images, in priority order.
pub struct MediaPool {}
