use std::time::Duration;

use crate::Property;
use crate::anim::Curve;

/// When a part of an animation starts, how long it runs and how it eases.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    /// From the start of the animation's row.
    pub delay: Duration,
    pub duration: Duration,
    pub curve: Curve,
}

impl Timing {
    const fn new(delay_ms: u64, duration_ms: u64, curve: Curve) -> Timing {
        Timing {
            delay: Duration::from_millis(delay_ms),
            duration: Duration::from_millis(duration_ms),
            curve,
        }
    }
}

/// An animation of `ux.md` 4, or one part of it; the comments give its row there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Animation {
    // 1, 2
    Focus,
    FocusHeld,
    // 3
    GridScroll,
    // 4
    MarqueeOut,
    MarqueeIn,
    // 5
    Backdrop,
    // 6
    IdleDim,
    IdleWake,
    // 7
    CategoryOut,
    CategoryIn,
    PathIn,
    // 8
    ParentOut,
    ParentIn,
    // 9
    SwitchOut,
    SwitchIn,
    // 10
    PanelOpen,
    PanelClose,
    SubListIn,
    // 11
    DetailsCover,
    DetailsGridOut,
    DetailsTextIn,
    DetailsTextOut,
    DetailsCoverBack,
    DetailsGridIn,
    // 12
    LaunchFadeOut,
    LaunchCover,
    LaunchTitleIn,
    LaunchBlack,
    // 13
    Return,
    // 14
    PressDown,
    PressUp,
    // 15
    EdgeOut,
    EdgeBack,
    // 16
    JumpOut,
    JumpIn,
    BubbleIn,
    BubbleOut,
    IndexBarIn,
    IndexBarOut,
    // 17
    ControlFocus,
    // 18
    SectionScroll,
    HeaderFade,
    // 19
    GameOut,
    GameIn,
    // 20
    Slideshow,
    ViewerSlide,
    // 21
    CoverArrives,
    // 22
    TileAdded,
    TileRemoved,
    TileMoved,
    // 23
    Progress,
    BadgeGrow,
    BadgeShrink,
    Pulse,
    // 24
    FavouritePop,
    FavouriteSettle,
    // 25
    ToastIn,
    ToastOut,
    // 26
    DialogScrim,
    DialogIn,
    DialogClose,
    // 27
    SearchIn,
    KeyboardIn,
    ResultFade,
    // 28
    WordMarkIn,
    StartFade,
    RowRise,
    // 29
    ActivityTurn,
}

impl Animation {
    /// The timing in full motion.
    ///
    /// The delay is where the part starts in its row, so the parts of a row can be played together;
    /// waits for the user ("stays 5 s", "after focus rests") belong to the widget. Parts without a
    /// curve in the table fade linearly or move with `ENTER` or `EXIT`; where the table gives one
    /// time for two steps (badge, favourite), each step takes half.
    pub fn timing(self) -> Timing {
        use Animation::*;
        match self {
            Focus => Timing::new(0, 150, Curve::STANDARD),
            FocusHeld => Timing::new(0, 90, Curve::STANDARD),
            GridScroll => Timing::new(0, 300, Curve::OUT_CUBIC),
            MarqueeOut => Timing::new(0, 80, Curve::LINEAR),
            MarqueeIn => Timing::new(80, 120, Curve::ENTER),
            Backdrop => Timing::new(0, 500, Curve::LINEAR),
            IdleDim => Timing::new(0, 1000, Curve::LINEAR),
            IdleWake => Timing::new(0, 150, Curve::LINEAR),
            CategoryOut => Timing::new(0, 200, Curve::EXIT),
            CategoryIn => Timing::new(120, 250, Curve::ENTER),
            PathIn => Timing::new(120, 200, Curve::ENTER),
            ParentOut => Timing::new(0, 180, Curve::EXIT),
            ParentIn => Timing::new(100, 220, Curve::ENTER),
            SwitchOut => Timing::new(0, 150, Curve::LINEAR),
            SwitchIn => Timing::new(150, 200, Curve::ENTER),
            PanelOpen => Timing::new(0, 250, Curve::ENTER),
            PanelClose => Timing::new(0, 200, Curve::EXIT),
            SubListIn => Timing::new(0, 200, Curve::ENTER),
            DetailsCover => Timing::new(0, 350, Curve::STANDARD),
            DetailsGridOut => Timing::new(0, 200, Curve::EXIT),
            DetailsTextIn => Timing::new(150, 250, Curve::ENTER),
            DetailsTextOut => Timing::new(0, 150, Curve::EXIT),
            DetailsCoverBack => Timing::new(0, 300, Curve::STANDARD),
            DetailsGridIn => Timing::new(100, 200, Curve::ENTER),
            LaunchFadeOut => Timing::new(0, 300, Curve::EXIT),
            LaunchCover => Timing::new(0, 400, Curve::STANDARD),
            LaunchTitleIn => Timing::new(300, 200, Curve::LINEAR),
            LaunchBlack => Timing::new(0, 250, Curve::LINEAR),
            Return => Timing::new(0, 400, Curve::LINEAR),
            PressDown => Timing::new(0, 80, Curve::STANDARD),
            PressUp => Timing::new(0, 120, Curve::STANDARD),
            EdgeOut => Timing::new(0, 60, Curve::STANDARD),
            EdgeBack => Timing::new(0, 140, Curve::STANDARD),
            JumpOut => Timing::new(0, 100, Curve::LINEAR),
            JumpIn => Timing::new(0, 150, Curve::LINEAR),
            BubbleIn => Timing::new(0, 120, Curve::ENTER),
            BubbleOut => Timing::new(0, 200, Curve::LINEAR),
            IndexBarIn => Timing::new(0, 150, Curve::ENTER),
            IndexBarOut => Timing::new(0, 200, Curve::LINEAR),
            ControlFocus => Timing::new(0, 120, Curve::STANDARD),
            SectionScroll => Timing::new(0, 350, Curve::OUT_CUBIC),
            HeaderFade => Timing::new(0, 200, Curve::LINEAR),
            GameOut => Timing::new(0, 150, Curve::EXIT),
            GameIn => Timing::new(150, 220, Curve::ENTER),
            Slideshow => Timing::new(0, 500, Curve::LINEAR),
            ViewerSlide => Timing::new(0, 250, Curve::STANDARD),
            CoverArrives => Timing::new(0, 200, Curve::LINEAR),
            TileAdded => Timing::new(0, 250, Curve::ENTER),
            TileRemoved => Timing::new(0, 200, Curve::LINEAR),
            TileMoved => Timing::new(0, 300, Curve::STANDARD),
            Progress => Timing::new(0, 200, Curve::LINEAR),
            BadgeGrow => Timing::new(0, 200, Curve::OUT_BACK),
            BadgeShrink => Timing::new(0, 200, Curve::EXIT),
            Pulse => Timing::new(0, 400, Curve::LINEAR),
            FavouritePop => Timing::new(0, 150, Curve::OUT_BACK),
            FavouriteSettle => Timing::new(0, 150, Curve::OUT_BACK),
            ToastIn => Timing::new(0, 200, Curve::ENTER),
            ToastOut => Timing::new(0, 150, Curve::EXIT),
            DialogScrim => Timing::new(0, 150, Curve::LINEAR),
            DialogIn => Timing::new(0, 200, Curve::ENTER),
            DialogClose => Timing::new(0, 120, Curve::EXIT),
            SearchIn => Timing::new(0, 200, Curve::LINEAR),
            KeyboardIn => Timing::new(0, 250, Curve::ENTER),
            ResultFade => Timing::new(0, 120, Curve::LINEAR),
            WordMarkIn => Timing::new(0, 400, Curve::ENTER),
            StartFade => Timing::new(0, 400, Curve::LINEAR),
            RowRise => Timing::new(0, 250, Curve::ENTER),
            ActivityTurn => Timing::new(0, 1000, Curve::LINEAR),
        }
    }
}

/// How the animations play (Strategy); `Animator::set_motion` chooses one from the setting.
pub trait MotionProfile {
    fn timing(&self, animation: Animation, _property: Property) -> Timing {
        animation.timing()
    }

    /// False if nothing may move or scale: focus shows by the ring only.
    fn moves(&self) -> bool {
        true
    }
}

/// Every animation as `ux.md` 4 describes it.
pub struct FullMotion;

impl MotionProfile for FullMotion {}

/// Reduced motion: opacity and colour cross-fade in 120 ms; position and scale change at once.
pub struct ReducedMotion;

impl MotionProfile for ReducedMotion {
    fn timing(&self, _animation: Animation, property: Property) -> Timing {
        match property {
            Property::Opacity | Property::Colour => Timing::new(0, 120, Curve::LINEAR),
            Property::X | Property::Y | Property::Scale => Timing::new(0, 0, Curve::LINEAR),
        }
    }

    fn moves(&self) -> bool {
        false
    }
}
