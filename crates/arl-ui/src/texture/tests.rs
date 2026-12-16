use std::fs::{self, File};
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, mpsc};
use std::time::Duration;

use arl_media::text::{Face, Fit, TextStyle};
use arl_media::{Bitmap, Colour, CoverFacts, FontSet, Recipe, Thumb, ThumbSize};

use super::*;
use crate::anim::Animator;
use crate::bind::Frames;
use crate::text::Stage;
use crate::{Display, HeadlessDisplay, HeadlessProbe, Scene};

pub(crate) fn fonts() -> FontSet {
    static FONTS: OnceLock<FontSet> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            FontSet::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"))
                .expect("bundled fonts")
        })
        .clone()
}

/// A folder of its own for a test, removed afterwards.
pub(crate) struct Folder(pub(crate) PathBuf);

impl Folder {
    pub(crate) fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("arl-ui-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    /// A JPEG of one colour: a thumbnail file is one after its 8-byte header.
    pub(crate) fn jpeg(&self, name: &str, width: u32, height: u32, colour: Colour) -> Arc<Path> {
        let file = Thumb {
            bitmap: Bitmap::filled(width, height, colour),
            ambient: colour,
        }
        .to_file();
        let path = self.0.join(name);
        fs::write(&path, &file[8..]).unwrap();
        path.into()
    }

    /// The files in the disk cache.
    fn thumbs(&self) -> usize {
        fs::read_dir(self.0.join("thumbs")).map_or(0, |files| files.count())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A stage with a headless display and a media pool without threads; `run` makes the queued
/// images and uploads them with the texts.
pub(crate) struct Kit {
    pub(crate) scene: Scene,
    pub(crate) animator: Animator,
    pub(crate) textures: TextureCache,
    pub(crate) media: MediaPool,
    pub(crate) display: Box<dyn Display>,
    pub(crate) probe: HeadlessProbe,
    pub(crate) frames: Frames,
    pub(crate) folder: Folder,
}

impl Kit {
    pub(crate) fn new(name: &str, budget: usize) -> Kit {
        let folder = Folder::new(name);
        let disk = DiskCache::new(folder.0.join("thumbs"), 1 << 20);
        let media = MediaPool::new(0, disk, fonts());
        let frames = Frames::new();
        let textures = TextureCache::new(budget, &media, &frames);
        let display = HeadlessDisplay::new(1920, 1080);
        let probe = display.probe();
        Kit {
            scene: Scene::new(),
            animator: Animator::new(),
            textures,
            media,
            display: Box::new(display),
            probe,
            frames,
            folder,
        }
    }

    pub(crate) fn run(&mut self) {
        self.media.run_queued();
        self.textures.upload(&mut *self.display, usize::MAX);
    }

    fn request(
        &mut self,
        path: &Arc<Path>,
        recipe: Recipe,
        priority: ImagePriority,
    ) -> ImageHandle {
        self.textures.request(ImageRequest {
            source: ImageSource::File {
                path: path.clone(),
                version: 0,
            },
            recipe,
            priority,
        })
    }

    /// Releases the display and acquires it again, as around a game.
    pub(crate) fn release(&mut self) {
        let display = mem::replace(&mut self.display, Box::new(HeadlessDisplay::new(1, 1)));
        self.display = display
            .release()
            .acquire()
            .unwrap_or_else(|_| panic!("the display comes back"));
        self.textures.forget_textures();
    }
}

impl Stage for Kit {
    fn scene(&mut self) -> &mut Scene {
        &mut self.scene
    }

    fn animator(&mut self) -> &mut Animator {
        &mut self.animator
    }

    fn textures(&mut self) -> &mut TextureCache {
        &mut self.textures
    }
}

/// 40×50 pixels: 8,000 bytes as a texture.
const FIT: Recipe = Recipe::Fit {
    width: 40,
    height: 50,
};
const SMALL: usize = 40 * 50 * 4;

fn ready(handle: &ImageHandle) -> Texture {
    match handle.state() {
        ImageState::Ready(texture) => texture,
        state => panic!("not ready: {state:?}"),
    }
}

#[test]
fn cache_stays_under_its_budget_and_keeps_pinned_textures() {
    let mut kit = Kit::new("budget", 3 * SMALL);
    let paths: Vec<Arc<Path>> = (0..6)
        .map(|n| {
            let colour = Colour::rgb(n * 40, 0, 0);
            kit.folder.jpeg(&format!("{n}.jpg"), 40, 50, colour)
        })
        .collect();
    let mut handles: Vec<ImageHandle> = paths
        .iter()
        .map(|path| kit.request(path, FIT, ImagePriority::Visible))
        .collect();
    kit.run();
    // All six are in use: kept even above the budget.
    assert_eq!(kit.probe.textures(), 6);
    let pinned: Vec<Texture> = handles[..2].iter().map(ready).collect();
    handles.truncate(2);
    kit.textures.upload(&mut *kit.display, 2);
    assert!(kit.textures.used() <= 3 * SMALL);
    assert_eq!(kit.probe.textures(), 3);
    for (path, texture) in paths.iter().zip(pinned) {
        let again = kit.request(path, FIT, ImagePriority::Near);
        assert_eq!(again.state(), ImageState::Ready(texture));
    }
    drop(handles);
    kit.textures.upload(&mut *kit.display, 2);
    assert_eq!(kit.probe.textures(), 3, "nothing goes below the budget");
}

#[test]
fn least_recently_used_texture_goes_first() {
    let mut kit = Kit::new("lru", 2 * SMALL);
    let [a, b, c] =
        ["a.jpg", "b.jpg", "c.jpg"].map(|name| kit.folder.jpeg(name, 40, 50, Colour::WHITE));
    for path in [&a, &b, &c] {
        let handle = kit.request(path, FIT, ImagePriority::Visible);
        kit.run();
        ready(&handle);
    }
    assert_eq!(kit.probe.textures(), 2);
    assert!(matches!(
        kit.request(&b, FIT, ImagePriority::Visible).state(),
        ImageState::Ready(_)
    ));
    assert_eq!(
        kit.request(&a, FIT, ImagePriority::Visible).state(),
        ImageState::Loading
    );
}

#[test]
fn a_dropped_request_is_not_decoded() {
    let mut kit = Kit::new("dropped", 1 << 20);
    let thumb = Recipe::Thumb(ThumbSize::S160);
    let kept = kit
        .folder
        .jpeg("kept.jpg", 400, 500, Colour::rgb(200, 0, 0));
    let dropped = kit
        .folder
        .jpeg("dropped.jpg", 400, 500, Colour::rgb(0, 200, 0));
    let handle = kit.request(&kept, thumb, ImagePriority::Visible);
    drop(kit.request(&dropped, thumb, ImagePriority::Visible));
    kit.run();
    let texture = ready(&handle);
    assert_eq!((texture.width, texture.height), (160, 200));
    assert_eq!(kit.probe.textures(), 1);
    assert_eq!(kit.folder.thumbs(), 1, "only the kept image was made");
}

#[test]
fn visible_rows_come_first_and_a_request_can_become_more_urgent() {
    let mut kit = Kit::new("priority", 1 << 20);
    let paths = ["near.jpg", "later.jpg", "visible.jpg"]
        .map(|name| kit.folder.jpeg(name, 40, 50, Colour::WHITE));
    let near = kit.request(&paths[0], FIT, ImagePriority::Near);
    let later = kit.request(&paths[1], FIT, ImagePriority::Near);
    let visible = kit.request(&paths[2], FIT, ImagePriority::Visible);
    let _urgent = kit.request(&paths[1], FIT, ImagePriority::Visible);
    kit.media.run_queued();
    let states = |handles: &[&ImageHandle]| -> Vec<bool> {
        handles
            .iter()
            .map(|handle| matches!(handle.state(), ImageState::Ready(_)))
            .collect()
    };
    let all = [&visible, &later, &near];
    kit.textures.upload(&mut *kit.display, 1);
    assert_eq!(states(&all), [true, false, false]);
    kit.textures.upload(&mut *kit.display, 1);
    assert_eq!(states(&all), [true, true, false]);
    kit.textures.upload(&mut *kit.display, 1);
    assert_eq!(states(&all), [true, true, true]);
    assert_eq!(
        kit.probe.textures(),
        3,
        "the image asked for twice is made once"
    );
}

#[test]
fn one_image_asked_twice_is_made_once_and_a_cached_one_is_ready_at_once() {
    let mut kit = Kit::new("twice", 1 << 20);
    let path = kit.folder.jpeg("a.jpg", 40, 50, Colour::WHITE);
    let first = kit.request(&path, FIT, ImagePriority::Visible);
    let second = kit.request(&path, FIT, ImagePriority::Near);
    drop(first);
    kit.run();
    let texture = ready(&second);
    assert_eq!(kit.probe.textures(), 1);
    assert!(
        kit.frames.take(),
        "a texture that became ready asks for a frame"
    );
    drop(second);
    kit.textures.upload(&mut *kit.display, 2);
    let again = kit.request(&path, FIT, ImagePriority::Visible);
    assert_eq!(again.state(), ImageState::Ready(texture));
    // A new version of the cover is another image.
    let newer = kit.textures.request(ImageRequest {
        source: ImageSource::File { path, version: 1 },
        recipe: FIT,
        priority: ImagePriority::Visible,
    });
    assert_eq!(newer.state(), ImageState::Loading);
}

#[test]
fn missing_and_damaged_files_fail() {
    let mut kit = Kit::new("failed", 1 << 20);
    let missing: Arc<Path> = kit.folder.0.join("missing.png").into();
    let damaged: Arc<Path> = kit.folder.0.join("damaged.jpg").into();
    fs::write(&damaged, b"not an image").unwrap();
    let handles = [
        kit.request(&missing, FIT, ImagePriority::Visible),
        kit.request(
            &damaged,
            Recipe::Thumb(ThumbSize::S160),
            ImagePriority::Visible,
        ),
    ];
    kit.run();
    assert!(
        handles
            .iter()
            .all(|handle| handle.state() == ImageState::Failed)
    );
    assert_eq!(kit.probe.textures(), 0);
    // Not tried again while its handles live.
    let again = kit.request(
        &damaged,
        Recipe::Thumb(ThumbSize::S160),
        ImagePriority::Visible,
    );
    assert_eq!(again.state(), ImageState::Failed);
}

#[test]
fn a_qr_code_is_as_large_as_the_recipe_allows_in_whole_modules() {
    let mut kit = Kit::new("qr", 1 << 20);
    let handle = kit.textures.request(ImageRequest {
        source: ImageSource::Qr("https://example.org".into()),
        recipe: Recipe::Fit {
            width: 400,
            height: 360,
        },
        priority: ImagePriority::Visible,
    });
    kit.run();
    let ImageState::Ready(texture) = handle.state() else {
        panic!("the code is made");
    };
    assert_eq!(texture.width, texture.height);
    assert!((300..=360).contains(&texture.width), "{}", texture.width);
}

#[test]
fn generated_covers_with_and_without_a_screenshot() {
    let mut kit = Kit::new("generated", 1 << 20);
    let shot = kit
        .folder
        .jpeg("shot.jpg", 320, 256, Colour::rgb(30, 40, 210));
    let generated = |image: Option<Arc<Path>>, recipe| ImageRequest {
        source: ImageSource::Generated {
            cover: CoverFacts {
                title: "Orbit Kings".into(),
                genre: Some("shooter".into()),
                label: Some("Shooter".into()),
                year: Some(1991),
                publisher: None,
            },
            image,
        },
        recipe,
        priority: ImagePriority::Visible,
    };
    let thumb = Recipe::Thumb(ThumbSize::S160);
    let plain = kit.textures.request(generated(None, thumb));
    let with_shot = kit.textures.request(generated(Some(shot), thumb));
    let unreadable = kit
        .textures
        .request(generated(Some(kit.folder.0.join("gone.png").into()), thumb));
    let backdrop = kit.textures.request(generated(None, Recipe::Backdrop));
    kit.run();
    for handle in [&plain, &with_shot, &unreadable] {
        let texture = ready(handle);
        assert_eq!((texture.width, texture.height), (160, 200));
    }
    assert!(ready(&with_shot).ambient.b > 150);
    assert_eq!(ready(&unreadable).ambient, ready(&plain).ambient);
    // A backdrop without a screenshot is made from the drawn poster.
    assert_eq!(
        (ready(&backdrop).width, ready(&backdrop).height),
        (480, 270)
    );
}

#[test]
fn after_the_display_comes_back_textures_in_use_are_made_again_from_the_disk_cache() {
    let mut kit = Kit::new("reload", 1 << 20);
    let thumb = Recipe::Thumb(ThumbSize::S160);
    let path = kit
        .folder
        .jpeg("cover.jpg", 400, 500, Colour::rgb(30, 90, 200));
    let other = kit.folder.jpeg("other.jpg", 400, 500, Colour::WHITE);
    let handle = kit.request(&path, thumb, ImagePriority::Visible);
    drop(kit.request(&other, thumb, ImagePriority::Near));
    kit.run();
    let before = ready(&handle);
    // Same size and time, but no longer an image: only the disk cache can make it now.
    let meta = fs::metadata(&path).unwrap();
    fs::write(&path, vec![0; meta.len() as usize]).unwrap();
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(meta.modified().unwrap())
        .unwrap();
    kit.release();
    assert_eq!(handle.state(), ImageState::Loading);
    assert_eq!(kit.probe.textures(), 0);
    kit.textures.upload(&mut *kit.display, 2);
    kit.run();
    let after = ready(&handle);
    assert_ne!(after.id, before.id);
    assert_eq!(after.ambient, before.ambient);
    assert_eq!(
        kit.probe.textures(),
        1,
        "only textures in use are made again"
    );
}

#[test]
fn texts_are_laid_out_at_once_and_uploaded_at_their_size() {
    let mut kit = Kit::new("text", 1 << 20);
    let style = TextStyle::new(Face::Regular, 28.0, 40.0);
    let (handle, layout) = kit.textures.text("Turrican II", style, &Fit::default());
    assert!(layout.width() > 50 && layout.lines() == 1);
    assert_eq!(handle.state(), ImageState::Loading);
    kit.textures.upload(&mut *kit.display, 0);
    let texture = ready(&handle);
    assert_eq!(
        (texture.width, texture.height),
        (layout.width(), layout.height())
    );
    let (same, _) = kit.textures.text("Turrican II", style, &Fit::default());
    assert_eq!(same.state(), ImageState::Ready(texture));
    let narrow = Fit {
        width: 60.0,
        ..Fit::default()
    };
    let (other, wrapped) = kit.textures.text("Turrican II", style, &narrow);
    assert!(wrapped.lines() > 1);
    assert_eq!(other.state(), ImageState::Loading);
    let (empty, _) = kit.textures.text("", style, &Fit::default());
    kit.textures.upload(&mut *kit.display, 0);
    assert_eq!(empty.state(), ImageState::Failed);
    assert!(matches!(other.state(), ImageState::Ready(_)));
    // After the display came back, texts in use are rasterised again.
    kit.release();
    assert_eq!(same.state(), ImageState::Loading);
    kit.textures.upload(&mut *kit.display, 0);
    kit.textures.upload(&mut *kit.display, 0);
    assert!(matches!(same.state(), ImageState::Ready(_)));
}

#[test]
fn worker_threads_make_images_and_wake_the_loop() {
    let folder = Folder::new("threads");
    let media = MediaPool::new(2, DiskCache::new(folder.0.join("thumbs"), 1 << 20), fonts());
    let (woken, wakes) = mpsc::channel();
    media.set_waker(Arc::new(move || {
        let _ = woken.send(());
    }));
    let frames = Frames::new();
    let mut textures = TextureCache::new(1 << 20, &media, &frames);
    let mut display = HeadlessDisplay::new(1920, 1080);
    let handles: Vec<ImageHandle> = (0..4)
        .map(|n| {
            let path = folder.jpeg(&format!("{n}.jpg"), 300, 400, Colour::rgb(n * 60, 80, 80));
            textures.request(ImageRequest {
                source: ImageSource::File { path, version: 0 },
                recipe: Recipe::Thumb(ThumbSize::S240),
                priority: ImagePriority::Visible,
            })
        })
        .collect();
    for _ in &handles {
        wakes
            .recv_timeout(Duration::from_secs(30))
            .expect("a worker makes the image");
    }
    textures.upload(&mut display, usize::MAX);
    assert!(handles.iter().all(|handle| ready(handle).width == 240));
    assert!(frames.take());
    drop(media);
}
