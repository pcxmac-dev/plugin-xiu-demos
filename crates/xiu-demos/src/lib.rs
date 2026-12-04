//! plugin-xiu-demos: background schemes for Liminal Xiu, the terminal (the user, 2026-12-03: "lets
//! create a plugin called demos for the terminal, and they will be different render schemes, that
//! are selectable"). Xiu compiles it in (a Cargo dependency of its executable, no JavaScript and
//! nothing loaded at run time) and adds its schemes to its registry with [`register`]; the shell
//! lists them (`scheme list`) and switches between them (`scheme set <name>`).
//!
//! Two schemes (0.3.0; the user: "then lets split the ball from mystify and have them as two
//! schemes", "lets have the ball as the first scheme"), each its own scene, made, moved and drawn
//! only while it is the one chosen:
//!
//! - `ball` ([`ball_scheme`], the first and Xiu's default), as the user asked on 2026-12-03: "a 3d
//!   ball bouncing against a cube who is bounded by the window, show an slight impact grid effect
//!   when bouncing, make the ball look like a soccer ball": the cube and its camera ([`space`]),
//!   the ball's flight, bounces and spin ([`ball`]), its panels ([`telstar`]), its padded shape
//!   ([`shape`]), the light moving in the cube ([`light`]), the trace's CPU twin ([`trace`]), the
//!   quality stepped down when frames run late ([`quality`]), the cube's grid and the waves that
//!   light it where the ball hits ([`ripple`]), and the shaders `ball.wgsl` and `grid.wgsl`;
//! - `mystify` ([`mystify_scheme`]), the one Xiu drew itself before (0.22.0 to 0.22.3): Mystify's
//!   moving lines ([`mystify`], [`lines`]) and nothing else.
//!
//! What both draw with on the GPU is [`gpu`].
//!
//! Everything a scheme needs from Xiu comes through the `xiu-scheme` crate (the trait, the
//! registry, the deterministic generator); nothing here knows Xiu's window, text or shell, except
//! whether the shell's text is shown over the scheme, which Xiu tells it with [`set_text_shown`], and
//! the display's refresh when Xiu knows it ([`set_refresh`]).
//!
//! The wgpu version: the schemes draw with the `wgpu` crate xiu-scheme's trait names (its
//! `RenderPass`), so this crate's `wgpu` must be the same version as xiu-scheme's, 30.0 now
//! (Cargo.toml). Cargo then builds one copy; a different version is a second crate whose types do
//! not match the trait's, and the build stops there.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

pub mod ball;
pub mod ball_scheme;
pub mod gpu;
pub mod light;
pub mod lines;
pub mod math;
pub mod mystify;
pub mod mystify_scheme;
pub mod quality;
pub mod ripple;
pub mod shape;
pub mod space;
pub mod telstar;
pub mod trace;

/// Adds this plug-in's schemes to Xiu's registry: `ball` first (Xiu's default: the registry's
/// first), then `mystify`.
pub fn register(registry: &mut xiu_scheme::Registry) {
    registry.add(ball_scheme::entry());
    registry.add(mystify_scheme::entry());
}

/// Whether the shell's text is shown over the schemes before Xiu first says: hidden, as Xiu starts
/// with its terminal overlay hidden (0.22.4 on).
pub const TEXT_SHOWN_AT_START: bool = false;

/// Whether the shell's text is shown over the schemes now.
static TEXT_SHOWN: AtomicBool = AtomicBool::new(TEXT_SHOWN_AT_START);

/// Held by the tests that set [`TEXT_SHOWN`] or [`REFRESH`], process-wide values, so they do not race.
#[cfg(test)]
pub(crate) fn text_shown_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Tells the schemes whether Xiu's text (its terminal overlay) is shown over them: while it is,
/// they keep down what would make it hard to read (the `ball` scheme's ball and its cube's ripples
/// are dimmed, [`ball_scheme::BRIGHTNESS_UNDER_TEXT`]; Mystify's lines are kept dim always); while
/// it is hidden, they are drawn at full brightness. Read at each frame. (xiu-scheme's interface at 7519b3e, which this plug-in builds against, has no
/// word for it: Xiu 0.22.6 calls this from its painter before every frame it draws.)
pub fn set_text_shown(shown: bool) {
    TEXT_SHOWN.store(shown, Ordering::Relaxed);
}

/// What [`set_text_shown`] said last (false, the text hidden, until it is called).
pub fn text_shown() -> bool {
    TEXT_SHOWN.load(Ordering::Relaxed)
}

/// The display's refresh length in seconds as the host last said (`f64` bits; 0: not said).
static REFRESH: AtomicU64 = AtomicU64::new(0);

/// Tells the schemes how long the display's refresh is, in seconds, when the host knows it (the
/// monitor's rate natively; liminal-xiu 0.22.8's page leaves it `None`, as a browser has no way
/// to tell its display's rate); `None` when it does not. The ball's quality judges late frames against it ([`quality::Quality::set_refresh`]):
/// without it, frames over budget from the very first are told apart only by a guess (no display
/// slower than 50 Hz). Read at each step; a value that is not a length is ignored. (Like
/// [`set_text_shown`], outside xiu-scheme's interface at 7519b3e: liminal-xiu calls it when it
/// names this version.)
pub fn set_refresh(seconds: Option<f64>) {
    let bits = seconds
        .filter(|s| s.is_finite() && *s > 0.0 && *s <= 1.0)
        .map_or(0, f64::to_bits);
    REFRESH.store(bits, Ordering::Relaxed);
}

/// What [`set_refresh`] said last (`None` until it is called).
pub fn refresh() -> Option<f64> {
    match REFRESH.load(Ordering::Relaxed) {
        0 => None,
        bits => Some(f64::from_bits(bits)),
    }
}

#[cfg(test)]
mod tests {
    use xiu_scheme::Registry;

    #[test]
    fn it_registers_the_ball_first_then_mystify() {
        let r = Registry::new().with(super::register);
        assert_eq!(r.default_name(), Some("ball"));
        assert_eq!(
            r.names(),
            [
                ("ball", super::ball_scheme::DESCRIPTION),
                ("mystify", super::mystify_scheme::DESCRIPTION),
            ]
        );
        // each entry makes the scheme it names, and each name can be typed
        for e in r.entries() {
            let made = (e.make)(xiu_scheme::SEED);
            assert_eq!((made.name(), made.description()), (e.name, e.description));
            assert!(xiu_scheme::valid_name(e.name));
        }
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

    #[test]
    fn the_refresh_is_unknown_until_the_host_says_and_nonsense_is_ignored() {
        let _held = super::text_shown_lock();
        let before = super::refresh();
        super::set_refresh(Some(1.0 / 60.0));
        assert_eq!(super::refresh(), Some(1.0 / 60.0));
        for bad in [f64::NAN, f64::INFINITY, 0.0, -0.5, 1.5] {
            super::set_refresh(Some(bad));
            assert_eq!(super::refresh(), None, "{bad}");
        }
        super::set_refresh(before);
    }
}
