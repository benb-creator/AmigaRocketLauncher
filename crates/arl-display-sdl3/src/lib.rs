//! `Sdl3Display`: the `Display` of `arl-ui` on SDL3. A full-screen KMSDRM display on a Raspberry Pi
//! without desktop, a window elsewhere; SDL's renderer and textures, keyboard, mouse, gamepads with SDL's
//! mapping files, UI sounds. `release` quits SDL as a whole for the hand-over to the emulator (no DRM,
//! input or sound device stays open); `acquire` starts it again.
//!
//! # Building SDL3
//!
//! - Without features (development): the SDL3 that `pkg-config` finds is linked, as that build provides it: a
//!   distribution's `libsdl3-dev`, or a build whose `lib/pkgconfig` is in `PKG_CONFIG_PATH`. Its video drivers are
//!   those of that build.
//! - Feature `static` (Linux packages): `sdl3-sys` builds SDL 3.4.22 from source with CMake and links it statically.
//!   Its video drivers are those whose development files CMake finds on the build host.
//! - Windows and macOS packages link SDL's own release build of the same version, shipped beside the program
//!   (`tools/package.py`): on Windows without features (`SDL3.lib` through `-L native=<folder>`, `SDL3.dll` beside
//!   `arl.exe`), on macOS with the feature `framework` (`SDL3.framework` through `-L framework=<folder>`, in the app's
//!   `Contents/Frameworks`).
//!
//! The static build loads its back ends at run time (SDL's `SDL_DEPS_SHARED`, on by default), so the binary links
//! none of libdrm, gbm, EGL, X11, Wayland, ALSA, PulseAudio or PipeWire, but CMake needs their headers:
//!
//! - Linux (Raspberry Pi OS, Debian; arm64 and amd64): the packages of "Build Dependencies" in SDL's
//!   `docs/README-linux.md` (Ubuntu list plus `libpipewire-0.3-dev libwayland-dev libdecor-0-dev`). KMSDRM needs
//!   `libdrm-dev libgbm-dev libegl-dev libgles-dev`. SDL's CMake stops when X11 is found without one of its
//!   extensions, or when neither X11 nor Wayland is found; it leaves KMSDRM out silently. So check the line
//!   `Video drivers:` of the CMake summary (`cargo build -vv`) for `kmsdrm offscreen wayland x11`.
//! - Cross builds (`cargo zigbuild`): a sysroot with these headers, given to CMake through `CMAKE_TOOLCHAIN_FILE`
//!   (read by the `cmake` crate, also per target as `CMAKE_TOOLCHAIN_FILE_<target>`) and to pkg-config through
//!   `PKG_CONFIG_SYSROOT_DIR` and `PKG_CONFIG_LIBDIR`.
//! - Windows (MSVC) and macOS: the platform drivers need nothing extra (macOS: the SDK of Xcode).
//! - A machine without desktop headers, such as the shared build machine: a `CMAKE_TOOLCHAIN_FILE` that sets
//!   `SDL_X11` and `SDL_WAYLAND` off and `SDL_UNIX_CONSOLE_BUILD` on. That SDL has only the `offscreen` and `dummy`
//!   drivers, chosen with `SDL_VIDEO_DRIVER=offscreen` (and `SDL_AUDIO_DRIVER=dummy`); enough for the tests.

mod display;
mod mappings;
mod session;

pub use display::{Sdl3Display, Sdl3Options};
