//! The texture cache: textures of images and texts by what they show, least recently used out above
//! a budget in bytes. A texture with a live handle is pinned.

use std::collections::HashMap;
use std::mem;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use arl_media::text::{Face, Fit, TextLayout, TextStyle};
use arl_media::{Bitmap, Colour, Recipe};

use super::pool::{Finished, Job, MediaPool, Shared};
use super::sprites::Sprites;
use super::{ImageHandle, ImagePriority, ImageRequest, ImageSource, ImageState, Texture, Ticket};
use crate::bind::Frames;
use crate::{Display, Sampling};

/// Textures by request, least recently used out, limited in bytes; textures in use are pinned.
///
/// Images come from the media pool and are uploaded a few per frame; texts are laid out at once
/// and rasterised at the next upload. Bitmaps are not kept after the upload.
pub struct TextureCache {
    budget: usize,
    /// Bytes of the textures on the display.
    used: usize,
    /// Counts requests; an entry remembers the count of its last use.
    clock: u64,
    entries: HashMap<Key, Entry>,
    /// Texts to rasterise at the next upload.
    texts: Vec<Key>,
    /// Entries whose textures went with the display; made again at the next upload if still in use.
    lost: Vec<Key>,
    pool: Arc<Shared>,
    frames: Frames,
    sprites: Sprites,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Image(ImageSource, Recipe),
    Text(TextKey),
}

/// A text with its style and fit; sizes as bits, since `f32` has no `Eq`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct TextKey {
    text: Arc<str>,
    face: Face,
    size: u32,
    line: u32,
    width: u32,
    lines: usize,
    shrink: Vec<u32>,
    align: u8,
}

#[derive(Default)]
struct Entry {
    /// What the handles share; while one lives, the texture is pinned.
    ticket: Weak<Ticket>,
    texture: Option<Texture>,
    used: u64,
    /// An image's job and the most urgent priority it was queued with, until its result is in.
    job: Option<(Arc<Job>, ImagePriority)>,
    /// A text's layout: rasterised at the upload, and again after the display came back.
    layout: Option<TextLayout>,
}

impl TextureCache {
    /// A cache of at most `budget` bytes of textures (`Budget::textures`) whose images `media` makes;
    /// it asks `frames` for a frame when a texture is ready.
    pub fn new(budget: usize, media: &MediaPool, frames: &Frames) -> TextureCache {
        TextureCache {
            budget,
            used: 0,
            clock: 0,
            entries: HashMap::new(),
            texts: Vec::new(),
            lost: Vec::new(),
            pool: media.shared.clone(),
            frames: frames.clone(),
            sprites: Sprites::new(),
        }
    }

    /// Bytes of textures on the display now.
    pub fn used(&self) -> usize {
        self.used
    }

    /// The textures of shapes and icons, which the scene makes while it draws.
    pub fn sprites(&mut self) -> &mut Sprites {
        &mut self.sprites
    }

    /// The texture of an image: ready at once if it is cached, else made by the media pool.
    pub fn request(&mut self, request: ImageRequest) -> ImageHandle {
        self.clock += 1;
        let ImageRequest {
            source,
            recipe,
            priority,
        } = request;
        let entry = self
            .entries
            .entry(Key::Image(source.clone(), recipe))
            .or_default();
        entry.used = self.clock;
        let ticket = entry.ticket();
        if ticket.state.get() == ImageState::Loading {
            // A started job brings its result; a queued one is queued again if this is more urgent.
            match &mut entry.job {
                Some((job, _)) if job.has_started() => {}
                Some((job, queued)) if job.is_wanted() => {
                    if priority < *queued {
                        *queued = priority;
                        self.pool.submit(job.clone(), priority);
                    }
                }
                _ => {
                    let job = Job::new(source, recipe, &ticket.wanted);
                    self.pool.submit(job.clone(), priority);
                    entry.job = Some((job, priority));
                }
            }
        }
        ImageHandle { ticket }
    }

    /// The texture of a text in white, for tinting, and its layout; sizes in pixels. The layout is
    /// made now, the texture at the next upload unless the text is cached.
    pub fn text(&mut self, text: &str, style: TextStyle, fit: &Fit) -> (ImageHandle, TextLayout) {
        self.clock += 1;
        let key = Key::Text(TextKey {
            text: text.into(),
            face: style.face,
            size: style.size.to_bits(),
            line: style.line.to_bits(),
            width: fit.width.to_bits(),
            lines: fit.lines,
            shrink: fit.shrink.iter().map(|size| size.to_bits()).collect(),
            align: fit.align as u8,
        });
        let entry = self.entries.entry(key.clone()).or_default();
        entry.used = self.clock;
        let fonts = &self.pool.fonts;
        let layout = entry
            .layout
            .get_or_insert_with(|| TextLayout::new(fonts, text, style, fit))
            .clone();
        let ticket = entry.ticket();
        if ticket.state.get() == ImageState::Loading && !self.texts.contains(&key) {
            self.texts.push(key);
        }
        (ImageHandle { ticket }, layout)
    }

    /// Uploads the texts asked for and at most `limit` images the media pool made, then keeps the
    /// cache in its budget. Asks for a frame when a texture became ready or more images wait.
    pub fn upload(&mut self, display: &mut dyn Display, limit: usize) {
        let mut changed = false;
        for key in mem::take(&mut self.lost) {
            let Some(entry) = self.entries.get_mut(&key) else {
                continue;
            };
            let Some(ticket) = entry.ticket.upgrade() else {
                continue;
            };
            match key {
                Key::Text(_) => self.texts.push(key),
                Key::Image(source, recipe) => {
                    let job = Job::new(source, recipe, &ticket.wanted);
                    self.pool.submit(job.clone(), ImagePriority::Visible);
                    entry.job = Some((job, ImagePriority::Visible));
                }
            }
        }
        for key in mem::take(&mut self.texts) {
            let Some(entry) = self.entries.get_mut(&key) else {
                continue;
            };
            // Rasterised only while wanted, and once.
            let wanted = entry.ticket.strong_count() > 0 && entry.texture.is_none();
            let Some(layout) = entry.layout.as_ref().filter(|_| wanted) else {
                continue;
            };
            if layout.width() == 0 || layout.height() == 0 {
                if let Some(ticket) = entry.ticket.upgrade() {
                    ticket.state.set(ImageState::Failed);
                }
                continue;
            }
            let bitmap = layout.rasterise(Colour::WHITE);
            self.used += entry.store(display, &bitmap, Sampling::Linear, Colour::WHITE);
            changed = true;
        }
        for Finished { job, thumb } in self.pool.finished(limit) {
            let key = Key::Image(job.source.clone(), job.recipe);
            let Some(entry) = self.entries.get_mut(&key) else {
                continue;
            };
            if entry.texture.is_some() {
                // A second job of the same image, queued while the first was running.
                continue;
            }
            // The first result serves the entry; a newer job of it is not needed any more.
            if let Some((queued, _)) = entry.job.take() {
                queued.skip();
            }
            changed = true;
            match thumb {
                Some(thumb) => {
                    // Screenshots up to 400 pixels wide are enlarged by whole pixels: nearest keeps them sharp.
                    let sampling = match job.recipe {
                        Recipe::Fit { .. } if thumb.bitmap.width <= 400 => Sampling::Nearest,
                        _ => Sampling::Linear,
                    };
                    self.used += entry.store(display, &thumb.bitmap, sampling, thumb.ambient);
                }
                None => {
                    if let Some(ticket) = entry.ticket.upgrade() {
                        ticket.state.set(ImageState::Failed);
                    }
                }
            }
        }
        self.evict(display);
        if changed || self.pool.has_finished() {
            self.frames.request();
        }
    }

    /// The display was released and took all textures; those in use are made again at the next
    /// upload, from the disk cache where it has them.
    pub fn forget_textures(&mut self) {
        self.used = 0;
        self.sprites.forget_textures();
        for (key, entry) in &mut self.entries {
            if entry.texture.take().is_some()
                && let Some(ticket) = entry.ticket.upgrade()
            {
                ticket.state.set(ImageState::Loading);
                self.lost.push(key.clone());
            }
        }
        self.entries.retain(|_, entry| entry.is_needed());
    }

    /// Drops what nobody needs, then the least recently used unpinned textures above the budget.
    fn evict(&mut self, display: &mut dyn Display) {
        let clock = self.clock;
        self.entries.retain(|_, entry| {
            // Pinned textures are in use now.
            if entry.ticket.strong_count() > 0 {
                entry.used = clock;
            }
            entry.texture.is_some() || entry.is_needed()
        });
        while self.used > self.budget {
            let victim = self
                .entries
                .iter()
                .filter(|(_, entry)| entry.texture.is_some() && entry.ticket.strong_count() == 0)
                .min_by_key(|(_, entry)| entry.used)
                .map(|(key, _)| key.clone());
            let Some(texture) = victim
                .and_then(|key| self.entries.remove(&key))
                .and_then(|entry| entry.texture)
            else {
                break;
            };
            display.drop_texture(texture.id);
            self.used -= texture.bytes();
        }
    }
}

impl Entry {
    /// The ticket of the live handles, or a new one with the entry's state.
    fn ticket(&mut self) -> Rc<Ticket> {
        self.ticket.upgrade().unwrap_or_else(|| {
            let ticket = Ticket::new(self.texture.map_or(ImageState::Loading, ImageState::Ready));
            self.ticket = Rc::downgrade(&ticket);
            ticket
        })
    }

    /// Without texture an entry is needed while a handle lives or its image is being made.
    fn is_needed(&self) -> bool {
        self.ticket.strong_count() > 0
            || self.job.as_ref().is_some_and(|(job, _)| job.has_started())
    }

    /// Makes the texture and tells the handles; returns its bytes.
    fn store(
        &mut self,
        display: &mut dyn Display,
        bitmap: &Bitmap,
        sampling: Sampling,
        ambient: Colour,
    ) -> usize {
        let state = match display.create_texture(bitmap, sampling) {
            Ok(id) => {
                let texture = Texture {
                    id,
                    width: bitmap.width,
                    height: bitmap.height,
                    ambient,
                };
                self.texture = Some(texture);
                ImageState::Ready(texture)
            }
            Err(error) => {
                log::warn!("texture of {}×{}: {error}", bitmap.width, bitmap.height);
                ImageState::Failed
            }
        };
        if let Some(ticket) = self.ticket.upgrade() {
            ticket.state.set(state);
        }
        self.texture.map_or(0, Texture::bytes)
    }
}
