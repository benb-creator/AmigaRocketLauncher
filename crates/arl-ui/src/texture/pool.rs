//! The media pool: worker threads that make the bitmaps of image requests, most urgent first,
//! through the disk cache.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};
use std::fs::{self, Metadata};
use std::io;
use std::path::Path;
use std::sync::atomic::{self, AtomicBool};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::thread::{self, JoinHandle};
use std::time::UNIX_EPOCH;

use arl_media::{
    Colour, CoverFacts, DecodeError, FontSet, Image, Qr, QrError, Recipe, Thumb, ThumbSize,
};

use super::disk::{DiskCache, DiskKey};
use super::{ImagePriority, ImageSource};

/// Worker threads that decode and compose images, in priority order.
///
/// Requests come through the `TextureCache`; the pool only makes bitmaps. Dropping it ends the
/// threads after the images they are making.
pub struct MediaPool {
    pub(super) shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

/// What the pool's threads and the texture cache share.
pub(super) struct Shared {
    queue: Mutex<Queue>,
    /// A job was queued or the pool stops.
    work: Condvar,
    results: Mutex<VecDeque<Finished>>,
    waker: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    disk: DiskCache,
    pub(super) fonts: FontSet,
}

#[derive(Default)]
struct Queue {
    jobs: BinaryHeap<Queued>,
    /// Numbers the jobs, so that those of one priority run in the order they came.
    count: u64,
    stop: bool,
}

struct Queued {
    priority: ImagePriority,
    order: u64,
    job: Arc<Job>,
}

/// One image to make.
pub(super) struct Job {
    pub(super) source: ImageSource,
    pub(super) recipe: Recipe,
    /// Gone when the last handle of the request was dropped.
    wanted: Weak<()>,
    /// Set by the worker that takes it, or by `skip`.
    started: AtomicBool,
}

/// A made image, or none if it failed.
pub(super) struct Finished {
    pub(super) job: Arc<Job>,
    pub(super) thumb: Option<Thumb>,
}

/// Why an image could not be made; only logged, the request just fails.
#[derive(Debug, thiserror::Error)]
enum MakeError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Decode(#[from] DecodeError),
    #[error(transparent)]
    Qr(#[from] QrError),
}

impl MediaPool {
    /// Starts `workers` threads (`Budget::workers`); `disk` keeps thumbnails and backdrops,
    /// `fonts` draw generated covers and the texts of the texture cache.
    pub fn new(workers: usize, disk: DiskCache, fonts: FontSet) -> MediaPool {
        let shared = Arc::new(Shared {
            queue: Mutex::default(),
            work: Condvar::new(),
            results: Mutex::default(),
            waker: Mutex::new(None),
            disk,
            fonts,
        });
        let threads = (0..workers)
            .map(|n| {
                let shared = shared.clone();
                thread::Builder::new()
                    .name(format!("media {n}"))
                    .spawn(move || {
                        while let Some(job) = shared.next() {
                            shared.run(job);
                        }
                    })
                    .expect("the system starts a thread")
            })
            .collect();
        MediaPool { shared, threads }
    }

    /// Called from a worker thread when an image is made, to end the main loop's wait.
    pub fn set_waker(&self, waker: Arc<dyn Fn() + Send + Sync>) {
        *lock(&self.shared.waker) = Some(waker);
    }

    /// Makes the queued images on this thread, for tests without worker threads.
    #[cfg(test)]
    pub(super) fn run_queued(&self) {
        loop {
            let job = lock(&self.shared.queue).take();
            let Some(job) = job else { break };
            self.shared.run(job);
        }
    }
}

impl Drop for MediaPool {
    fn drop(&mut self) {
        lock(&self.shared.queue).stop = true;
        self.shared.work.notify_all();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

impl Shared {
    pub(super) fn submit(&self, job: Arc<Job>, priority: ImagePriority) {
        let mut queue = lock(&self.queue);
        queue.count += 1;
        let order = queue.count;
        queue.jobs.push(Queued {
            priority,
            order,
            job,
        });
        drop(queue);
        self.work.notify_one();
    }

    /// At most `limit` made images, oldest first.
    pub(super) fn finished(&self, limit: usize) -> Vec<Finished> {
        let mut results = lock(&self.results);
        let count = limit.min(results.len());
        results.drain(..count).collect()
    }

    pub(super) fn has_finished(&self) -> bool {
        !lock(&self.results).is_empty()
    }

    /// The next job to make; waits for one, none when the pool stops.
    fn next(&self) -> Option<Arc<Job>> {
        let mut queue = lock(&self.queue);
        loop {
            if queue.stop {
                return None;
            }
            if let Some(job) = queue.take() {
                return Some(job);
            }
            queue = self
                .work
                .wait(queue)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn run(&self, job: Arc<Job>) {
        let thumb = self
            .make(&job)
            .inspect_err(|error| log::warn!("image {:?} of {:?}: {error}", job.recipe, job.source))
            .ok();
        lock(&self.results).push_back(Finished { job, thumb });
        let waker = lock(&self.waker).clone();
        if let Some(waker) = waker {
            waker();
        }
    }

    /// The image of a job with the rounded corners of its recipe.
    fn make(&self, job: &Job) -> Result<Thumb, MakeError> {
        let recipe = job.recipe;
        let mut thumb = match &job.source {
            ImageSource::File { path, version } => self.load(path, *version, recipe)?,
            ImageSource::Generated { cover, image } => match (recipe, image) {
                (Recipe::Thumb(size), image) => self.generate(size, cover, image.as_deref())?,
                (_, Some(path)) => self.load(path, 0, recipe)?,
                // Without a screenshot the drawn poster is the picture, so a backdrop has its colours.
                (_, None) => {
                    let poster = self.generate(ThumbSize::S240, cover, None)?;
                    recipe.make(Image::read(&poster.bitmap.png())?)?
                }
            },
            // As large as the recipe allows, in whole pixels per module; never cached on disk.
            ImageSource::Qr(text) => {
                let size = match recipe {
                    Recipe::Fit { width, height } => width.min(height),
                    Recipe::Page { width } => width,
                    Recipe::Thumb(size) => size.width(),
                    Recipe::Backdrop => 270,
                };
                Thumb {
                    bitmap: Qr::new(text)?.bitmap(size),
                    ambient: Colour::WHITE,
                }
            }
        };
        recipe.mask(&mut thumb.bitmap);
        Ok(thumb)
    }

    /// An image file through a recipe; thumbnails and backdrops come from the disk cache when they can.
    fn load(&self, path: &Path, version: u32, recipe: Recipe) -> Result<Thumb, MakeError> {
        let file = fs::metadata(path)?;
        // Larger pictures (screenshots, pages) are not worth the disk space.
        let key = matches!(recipe, Recipe::Thumb(_) | Recipe::Backdrop).then(|| {
            DiskKey::of((
                path,
                file.len(),
                modified(&file),
                recipe,
                Recipe::VERSION,
                version,
            ))
        });
        if let Some(thumb) = key.and_then(|key| self.disk.read(key)) {
            return Ok(thumb);
        }
        let bytes = fs::read(path)?;
        let thumb = recipe.make(Image::read(&bytes)?)?;
        if let Some(key) = key {
            self.disk.write(key, &thumb.to_file());
        }
        Ok(thumb)
    }

    /// A generated cover, with the screenshot if there is a readable one.
    fn generate(
        &self,
        size: ThumbSize,
        cover: &CoverFacts,
        image: Option<&Path>,
    ) -> Result<Thumb, MakeError> {
        let file = image.and_then(|path| Some((path, fs::metadata(path).ok()?)));
        let key = DiskKey::of((
            "generated",
            cover,
            file.as_ref()
                .map(|(path, meta)| (path, meta.len(), modified(meta))),
            Recipe::Thumb(size),
            CoverFacts::VERSION,
        ));
        if let Some(thumb) = self.disk.read(key) {
            return Ok(thumb);
        }
        let bytes = image.and_then(|path| fs::read(path).ok());
        let screenshot = bytes.as_deref().and_then(|bytes| Image::read(bytes).ok());
        // A screenshot that does not decode gives way to a drawn picture.
        let thumb = match screenshot.map(|shot| size.generated(Some(shot), cover, &self.fonts)) {
            Some(Ok(thumb)) => thumb,
            _ => size.generated(None, cover, &self.fonts)?,
        };
        self.disk.write(key, &thumb.to_file());
        Ok(thumb)
    }
}

impl Queue {
    /// The most urgent job still wanted and not yet started.
    fn take(&mut self) -> Option<Arc<Job>> {
        while let Some(Queued { job, .. }) = self.jobs.pop() {
            // A dropped request is not made; a job queued twice (more urgent the second time) runs once.
            if job.is_wanted() && !job.started.swap(true, atomic::Ordering::Relaxed) {
                return Some(job);
            }
        }
        None
    }
}

impl Job {
    pub(super) fn new(source: ImageSource, recipe: Recipe, wanted: &Arc<()>) -> Arc<Job> {
        Arc::new(Job {
            source,
            recipe,
            wanted: Arc::downgrade(wanted),
            started: AtomicBool::new(false),
        })
    }

    pub(super) fn is_wanted(&self) -> bool {
        self.wanted.strong_count() > 0
    }

    pub(super) fn has_started(&self) -> bool {
        self.started.load(atomic::Ordering::Relaxed)
    }

    /// The image is not needed any more: if the job has not started, it never does.
    pub(super) fn skip(&self) {
        self.started.store(true, atomic::Ordering::Relaxed);
    }
}

impl Ord for Queued {
    /// Greater is more urgent: the heap pops visible rows first, then the oldest request.
    fn cmp(&self, other: &Queued) -> Ordering {
        other
            .priority
            .cmp(&self.priority)
            .then(other.order.cmp(&self.order))
    }
}

impl PartialOrd for Queued {
    fn partial_cmp(&self, other: &Queued) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Queued {
    fn eq(&self, other: &Queued) -> bool {
        self.order == other.order
    }
}

impl Eq for Queued {}

/// The modification time of a file in nanoseconds, 0 if the file system has none.
fn modified(file: &Metadata) -> u128 {
    file.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
