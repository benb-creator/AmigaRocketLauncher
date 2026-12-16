//! Thumbnail and backdrop recipes: a cover fitted to 4:5 by the rule of `ux.md` 1.4 (task T06).

/// The size of a grid thumbnail, by device class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThumbSize {
    /// 160×200.
    S160,
    /// 240×300.
    S240,
    /// 480×600.
    S480,
}

/// What to make of an image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Recipe {
    /// A grid tile in 4:5.
    Thumb(ThumbSize),
    /// 480×270, blurred, darkened, top fade.
    Backdrop,
    /// The whole image within a maximum size.
    Fit { width: u32, height: u32 },
    /// A page of a manual at a width.
    Page { width: u32 },
}
