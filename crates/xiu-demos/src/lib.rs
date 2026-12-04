//! plugin-xiu-demos: background schemes for Liminal Xiu, the terminal (the user, 2026-12-03: "lets
//! create a plugin called demos for the terminal, and they will be different render schemes, that
//! are selectable"). Xiu compiles it in (a Cargo dependency of its executable, no JavaScript and
//! nothing loaded at run time) and adds its schemes to its registry with [`register`]; the shell
//! lists them (`scheme list`) and switches between them (`scheme set <name>`).
//!
//! Its first scheme, `mystify` ([`scene`]), is the one Xiu drew itself before (0.22.0 to 0.22.3),
//! Mystify's moving lines ([`mystify`], [`lines`]), with, as the user asked the same day, "a 3d
//! ball bouncing against a cube who is bounded by the window, show an slight impact grid effect
//! when bouncing, make the ball look like a soccer ball": the cube and its camera ([`space`]),
//! the ball's flight, bounces and spin ([`ball`]), its panels ([`telstar`]), its padded shape
//! ([`shape`]), the cube's grid and the waves that light it where the ball hits ([`ripple`]), and
//! the shaders in `src/shaders`.
//!
//! Everything a scheme needs from Xiu comes through the `xiu-scheme` crate (the trait, the
//! registry, the deterministic generator); nothing here knows Xiu's window, text or shell, except
//! whether the shell's text is shown over the scheme, which Xiu tells it with [`set_text_shown`].
//!
//! The wgpu version: the schemes draw with the `wgpu` crate xiu-scheme's trait names (its
//! `RenderPass`), so this crate's `wgpu` must be the same version as xiu-scheme's, 30.0 now
//! (Cargo.toml). Cargo then builds one copy; a different version is a second crate whose types do
//! not match the trait's, and the build stops there.

use std::sync::atomic::{AtomicBool, Ordering};

pub mod ball;
pub mod light;
pub mod lines;
pub mod math;
pub mod mystify;
pub mod quality;
pub mod ripple;
pub mod scene;
pub mod shape;
pub mod space;
pub mod telstar;
pub mod trace;

/// Adds this plug-in's schemes to Xiu's registry: `mystify` first, Xiu's default.
pub fn register(registry: &mut xiu_scheme::Registry) {
    registry.add(scene::entry());
}

/// Whether the shell's text is shown over the schemes before Xiu first says: hidden, as Xiu starts
/// with its terminal overlay hidden (0.22.4 on).
pub const TEXT_SHOWN_AT_START: bool = false;

/// Whether the shell's text is shown over the schemes now.
static TEXT_SHOWN: AtomicBool = AtomicBool::new(TEXT_SHOWN_AT_START);

/// Held by the tests that set [`TEXT_SHOWN`], one process-wide value, so they do not race.
#[cfg(test)]
pub(crate) fn text_shown_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Tells the schemes whether Xiu's text (its terminal overlay) is shown over them: while it is,
/// they keep down what would make it hard to read (the ball and the cube's ripples are dimmed,
/// [`scene::BRIGHTNESS_UNDER_TEXT`]); while it is hidden, they are drawn at full brightness. Read
/// at each frame. (xiu-scheme's interface at 7519b3e, which this plug-in builds against, has no
/// word for it: Xiu 0.22.6 calls this from its painter before every frame it draws.)
pub fn set_text_shown(shown: bool) {
    TEXT_SHOWN.store(shown, Ordering::Relaxed);
}

/// What [`set_text_shown`] said last (false, the text hidden, until it is called).
pub fn text_shown() -> bool {
    TEXT_SHOWN.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use xiu_scheme::Registry;

    #[test]
    fn it_registers_mystify_first() {
        let r = Registry::new().with(super::register);
        assert_eq!(r.default_name(), Some("mystify"));
        assert_eq!(r.names()[0].1, super::scene::DESCRIPTION);
    }

    #[test]
    fn the_text_is_hidden_until_xiu_says_otherwise() {
        // as Xiu starts, its overlay hidden: the ball and the ripples at full brightness
        const { assert!(!super::TEXT_SHOWN_AT_START) };
        let _held = super::text_shown_lock();
        let before = super::text_shown();
        super::set_text_shown(true);
        assert!(super::text_shown());
        super::set_text_shown(false);
        assert!(!super::text_shown());
        super::set_text_shown(before);
    }
}
