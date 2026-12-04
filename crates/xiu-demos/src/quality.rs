//! The ball's quality, stepped down when frames run late and back up when they are calm, never
//! with a visible pop (0.2.0).
//!
//! **The levels** ([`LEVELS`]): how many march steps, halvings, shadow steps and horizon samples
//! the shader takes, and whether the shadow and the occlusion are traced. The counts change at
//! once (they are chosen so the change cannot be seen: `trace.rs` holds it); what could be seen
//! changes only by fading ([`FADE`] seconds): the traced shadow to the terminator alone, the
//! traced occlusion to 0.1.1's shade, the outer horizon pair to nothing. While a fade runs, the
//! counts that feed it are kept.
//!
//! **When.** There is no GPU clock on Xiu's device (no features; WebGL2 has none either): a frame
//! over budget shows only as a missed refresh. So the controller reads the steps the scene is
//! given, a pure function of them (and of the refresh's length when the host knows it,
//! [`Quality::set_refresh`]).
//!
//! The refresh's length: the host's when it says (or the steps' when they are shorter); otherwise
//! the shortest *steady* step seen (the fifth smallest of the last 120 counted steps, steady when
//! a quarter of them are within 15% of it), kept while frames still come near it (within 20%) and
//! forgotten after two minutes without one (the display changed). Slow frames cannot drag it up,
//! so frames that turn slow stay late however long they last. Until a display shows otherwise it is
//! taken as at most 1/50 s ([`CEILING`]): frames slow from the very first (a 60 Hz display drawn at
//! 30 frames a second) are then late too; a descent that does not help against that guess (a
//! 30 Hz display) drops it.
//!
//! A frame is late when it is more than 1.45 of the refresh. When at least a quarter of the last
//! second's frames have been late for a whole second, a **descent** starts: down one level (a
//! second at least after the last change), and two seconds later it is judged: kept when the late
//! share has fallen by 40%; one more level down when it has not and the frames are still late
//! (each level saves only about 15%, and a frame's length comes in whole refreshes, so one level
//! may not show and two may); and when the lowest level reached did not help either, the frames
//! are slow for another reason: back to the level the descent started from, then no step down for
//! 30 s. Up by one after 8 s with at most 2% late (the wait doubling, up to two minutes, after a
//! step up that had to be taken back within 3 s, and back to 8 s after a calm minute). Not
//! counted: the first step (a catch-up), a step after a resize, 0, a number that is not finite,
//! and a single step of the host's longest ([`xiu_scheme`]'s 0.1 s: a pause, a hidden window);
//! three of those in a row are counted (a machine drawing at ten frames a second).

use std::collections::VecDeque;

/// What a level asks of the shader.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    /// The most turns the march through the shell takes (its least step is 1/(march - 8) of the
    /// way).
    pub march: u32,
    pub halvings: u32,
    /// Steps of the ray towards the light; 0: the shadow is the terminator alone.
    pub shadow: u32,
    /// Samples of the horizon across the seams: 4, 2 (the inner pair) or 0 (0.1.1's shade).
    pub horizon: u32,
}

/// L0 to L2. The bench (with the ball at its largest at 3840x2160) set them: each saves about 15%
/// of the scheme's time on the one before (a level between L0 and L1 of the design, 40 march turns
/// and 16 shadow steps, saved under 5%, and was merged into L1).
pub const LEVELS: [Level; 3] = [
    Level {
        march: 48,
        halvings: 6,
        shadow: 24,
        horizon: 4,
    },
    Level {
        march: 40,
        halvings: 5,
        shadow: 12,
        horizon: 2,
    },
    Level {
        march: 32,
        halvings: 5,
        shadow: 0,
        horizon: 0,
    },
];

/// The lowest level.
pub const LOWEST: usize = LEVELS.len() - 1;

/// The most each count may be (the shader's loop: 48 + 6 + 1 + 24 + 4 = 83 turns at most).
pub const MOST: Level = Level {
    march: 48,
    halvings: 6,
    shadow: 24,
    horizon: 4,
};

/// How long a fade between what a level shows and the next takes, seconds.
pub const FADE: f64 = 0.75;

/// The host's longest step (xiu-scheme's `MAX_STEP`): one alone is a pause, not a frame.
pub const PAUSE: f64 = 0.1;

const WINDOW: usize = 120;
const LATE: f64 = 1.45;
const DOWN_SHARE: f64 = 0.25;
const CALM_SHARE: f64 = 0.02;
const UNDO_AFTER: f64 = 2.0;
const UNDO_FALL: f64 = 0.4;
const NO_DOWN_AFTER_UNDO: f64 = 30.0;
const UP_WAIT: f64 = 8.0;
const UP_WAIT_MOST: f64 = 120.0;
const FAILED_UP: f64 = 3.0;
const CALM_RESET: f64 = 60.0;
/// The longest the refresh is taken to be until a display shows otherwise (no display slower
/// than 50 Hz is assumed: a 48 or 50 Hz display's frames are not late against it).
pub const CEILING: f64 = 1.0 / 50.0;
/// The window's quantile that must agree with its fifth smallest for the latter to be steady, and
/// by how much.
const QUARTER: usize = WINDOW / 4 - 1;
const STEADY: f64 = 1.15;
/// A frame within this of the remembered refresh keeps it; none for [`FORGET`] seconds forgets it.
const NEAR: f64 = 1.2;
const FORGET: f64 = 120.0;
/// The fewest steps counted before anything is judged, and frames in the last second.
const LEAST_COUNTED: usize = 30;
const LEAST_IN_SECOND: usize = 8;

/// The weights the shader mixes with: the traced shadow's, the traced occlusion's, the outer
/// horizon pair's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blend {
    pub shadow: f64,
    pub occlusion: f64,
    pub outer: f64,
}

impl Blend {
    fn of(level: usize) -> Blend {
        let l = LEVELS[level];
        let on = |b: bool| if b { 1.0 } else { 0.0 };
        Blend {
            shadow: on(l.shadow > 0),
            occlusion: on(l.horizon > 0),
            outer: on(l.horizon >= 4),
        }
    }
}

/// The controller.
#[derive(Clone, Debug, PartialEq)]
pub struct Quality {
    level: usize,
    pinned: Option<usize>,
    blend: Blend,
    /// Its own clock: the sum of the steps given.
    time: f64,
    /// The last [`WINDOW`] steps counted.
    counted: VecDeque<f64>,
    /// The counted frames of about the last second: when, and whether late.
    second: VecDeque<(f64, bool)>,
    /// Per whole second of the clock: frames counted, and late, over the last two minutes.
    seconds: VecDeque<(i64, u32, u32)>,
    started: bool,
    skip_next: bool,
    pauses_in_a_row: u32,
    last_change: f64,
    /// A descent still to be judged.
    descent: Option<Descent>,
    /// Since when the late share has been at least [`DOWN_SHARE`] (a step down waits until a
    /// whole second of it, so the share it is judged against is the slow frames' own).
    over_since: Option<f64>,
    no_down_until: f64,
    up_wait: f64,
    last_up: Option<f64>,
    /// The host's refresh, when it says.
    hint: Option<f64>,
    /// The shortest steady step seen, and when a frame last came near it.
    best: Option<f64>,
    near_at: f64,
    /// Whether [`CEILING`] still holds (until a descent fails against it).
    ceiling: bool,
}

/// A descent: when its last step down was taken, the late share before its first, the level it
/// started from.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Descent {
    when: f64,
    before: f64,
    from: usize,
}

impl Default for Quality {
    fn default() -> Self {
        Quality::new()
    }
}

impl Quality {
    /// Adaptive, at full quality.
    pub fn new() -> Quality {
        Quality {
            level: 0,
            pinned: None,
            blend: Blend::of(0),
            time: 0.0,
            counted: VecDeque::with_capacity(WINDOW),
            second: VecDeque::new(),
            seconds: VecDeque::new(),
            started: false,
            skip_next: false,
            pauses_in_a_row: 0,
            last_change: 0.0,
            descent: None,
            over_since: None,
            no_down_until: 0.0,
            up_wait: UP_WAIT,
            last_up: None,
            hint: None,
            best: None,
            near_at: 0.0,
            ceiling: true,
        }
    }

    /// The level now (L0 the best).
    pub fn level(&self) -> usize {
        self.pinned.unwrap_or(self.level)
    }

    /// Pins a level (pictures, the bench): at once, its weights too; `None` lets it adapt again.
    pub fn pin(&mut self, level: Option<usize>) {
        self.pinned = level.map(|l| l.min(LOWEST));
        if let Some(l) = self.pinned {
            self.blend = Blend::of(l);
        }
    }

    pub fn blend(&self) -> Blend {
        self.blend
    }

    /// What the shader is told to take: the level's counts, with those a running fade still needs.
    pub fn counts(&self) -> Level {
        let mut l = LEVELS[self.level()];
        if self.blend.shadow > 0.0 {
            l.shadow = l.shadow.max(LEVELS[1].shadow);
        }
        if self.blend.outer > 0.0 {
            l.horizon = 4;
        } else if self.blend.occlusion > 0.0 {
            l.horizon = l.horizon.max(2);
        }
        l
    }

    /// The box changed size: the next step is not a frame's.
    pub fn resized(&mut self) {
        self.skip_next = true;
    }

    /// The late share of the last second's counted frames (none: 0).
    pub fn late_share(&self) -> f64 {
        if self.second.is_empty() {
            return 0.0;
        }
        self.second.iter().filter(|(_, late)| *late).count() as f64 / self.second.len() as f64
    }

    /// The host's refresh length in seconds, when it knows it (a monitor's rate natively, the
    /// browser's frames on the web); `None`, or a value that is not a length (not finite, not
    /// over 0, over a second), leaves the steps to show it.
    pub fn set_refresh(&mut self, seconds: Option<f64>) {
        self.hint = seconds.filter(|s| s.is_finite() && *s > 0.0 && *s <= 1.0);
    }

    /// The fifth smallest of the last [`WINDOW`] counted steps, and the window's quarter
    /// (none: fewer than [`LEAST_COUNTED`] counted).
    fn window(&self) -> Option<(f64, f64)> {
        if self.counted.len() < LEAST_COUNTED {
            return None;
        }
        let mut v: Vec<f64> = self.counted.iter().copied().collect();
        v.sort_by(f64::total_cmp);
        let at = |i: usize| v[i.min(v.len() - 1)];
        Some((at(4), at(QUARTER)))
    }

    /// The refresh's length as the steps (and the host) show it (none yet: `None`).
    pub fn refresh(&self) -> Option<f64> {
        let (low, _) = self.window()?;
        let seen = self.best.unwrap_or(low);
        Some(match self.hint {
            Some(h) => h.min(seen),
            None if self.ceiling => seen.min(CEILING),
            None => seen,
        })
    }

    /// Keeps the shortest steady step, forgotten after [`FORGET`] seconds with no frame near it.
    fn remember(&mut self, dt: f64) {
        let Some((low, quarter)) = self.window() else {
            return;
        };
        if quarter <= STEADY * low && self.best.is_none_or(|b| low < b) {
            self.best = Some(low);
            self.near_at = self.time;
        }
        if let Some(b) = self.best {
            if dt <= NEAR * b {
                self.near_at = self.time;
            } else if self.time - self.near_at > FORGET {
                self.best = Some(low);
                self.near_at = self.time;
            }
        }
    }

    /// The scene moved on by `dt` seconds.
    pub fn step(&mut self, dt: f64) {
        let finite = dt.is_finite();
        let dt = if finite { dt.max(0.0) } else { 0.0 };
        self.time += dt;
        self.fade(dt);
        let first = !self.started;
        self.started = true;
        let after_resize = std::mem::take(&mut self.skip_next);
        let pause = (dt - PAUSE).abs() < 1e-9;
        if pause {
            self.pauses_in_a_row += 1;
        } else {
            self.pauses_in_a_row = 0;
        }
        let counted =
            !first && !after_resize && finite && dt > 0.0 && (!pause || self.pauses_in_a_row >= 3);
        if !counted {
            return;
        }
        let refresh = self.refresh();
        if self.counted.len() == WINDOW {
            self.counted.pop_front();
        }
        self.counted.push_back(dt);
        self.remember(dt);
        let late = refresh.is_some_and(|t| dt > LATE * t);
        // only frames judged against a refresh: the last second is then all judged
        if refresh.is_some() {
            self.second.push_back((self.time, late));
        }
        while self
            .second
            .front()
            .is_some_and(|(t, _)| *t <= self.time - 1.0)
        {
            self.second.pop_front();
        }
        let whole = self.time.floor() as i64;
        match self.seconds.back_mut() {
            Some((s, frames, lates)) if *s == whole => {
                *frames += 1;
                *lates += u32::from(late);
            }
            _ => self.seconds.push_back((whole, 1, u32::from(late))),
        }
        while self
            .seconds
            .front()
            .is_some_and(|(s, _, _)| (*s as f64) < self.time - UP_WAIT_MOST - 1.0)
        {
            self.seconds.pop_front();
        }
        if refresh.is_some() && self.pinned.is_none() {
            self.decide();
        }
    }

    /// The late share over the last `span` whole seconds (the one running included).
    fn share_over(&self, span: f64) -> (u32, f64) {
        let from = (self.time - span).floor() as i64;
        let (mut frames, mut lates) = (0, 0);
        for &(s, f, l) in &self.seconds {
            if s >= from {
                frames += f;
                lates += l;
            }
        }
        let share = if frames == 0 {
            0.0
        } else {
            f64::from(lates) / f64::from(frames)
        };
        (frames, share)
    }

    fn decide(&mut self) {
        let now = self.time;
        let share = self.late_share();
        // a whole second judged (since the start, or since the last change)
        let enough = self.second.len() >= LEAST_IN_SECOND
            && self.second.front().is_some_and(|(t, _)| now - t >= 0.9);
        if enough && share >= DOWN_SHARE {
            self.over_since.get_or_insert(now);
        } else {
            self.over_since = None;
        }
        // a descent judged: kept if the frames got better, one level further down if they did not
        // and are still late, undone (to where it started) if even its lowest level did not help
        if let Some(d) = self.descent
            && now - d.when >= UNDO_AFTER
        {
            if !enough || share <= d.before * (1.0 - UNDO_FALL) {
                self.descent = None;
            } else if self.level < LOWEST && share >= DOWN_SHARE {
                self.change(self.level + 1, now);
                self.descent = Some(Descent { when: now, ..d });
                return;
            } else {
                self.descent = None;
                // the frames are as slow at every level: if only the guessed ceiling made them
                // late, the display is that slow
                if self.hint.is_none()
                    && self.ceiling
                    && self.best.or(self.window().map(|w| w.0)).unwrap_or(0.0) > CEILING
                {
                    self.ceiling = false;
                }
                self.change(d.from, now);
                self.no_down_until = now + NO_DOWN_AFTER_UNDO;
                return;
            }
        }
        if self.over_since.is_some_and(|since| now - since >= 1.0)
            && self.descent.is_none()
            && self.level < LOWEST
            && now - self.last_change >= 1.0
            && now >= self.no_down_until
        {
            // a step up that had to be taken back soon: wait longer before the next
            if self.last_up.is_some_and(|up| now - up <= FAILED_UP) {
                self.up_wait = (self.up_wait * 2.0).min(UP_WAIT_MOST);
            }
            self.descent = Some(Descent {
                when: now,
                before: share,
                from: self.level,
            });
            self.change(self.level + 1, now);
            return;
        }
        if self.level > 0 && self.descent.is_none() && now - self.last_change >= self.up_wait {
            let (frames, calm) = self.share_over(self.up_wait);
            if frames as usize >= LEAST_IN_SECOND && calm <= CALM_SHARE {
                self.last_up = Some(now);
                self.change(self.level - 1, now);
                return;
            }
        }
        if self.up_wait > UP_WAIT && now - self.last_change >= CALM_RESET {
            let (_, calm) = self.share_over(CALM_RESET);
            if calm <= CALM_SHARE {
                self.up_wait = UP_WAIT;
            }
        }
    }

    fn change(&mut self, level: usize, now: f64) {
        self.level = level.min(LOWEST);
        self.last_change = now;
        // what was measured at the old level says nothing of the new one
        self.second.clear();
        self.over_since = None;
    }

    /// The weights move towards the level's by at most `dt / FADE`.
    fn fade(&mut self, dt: f64) {
        if self.pinned.is_some() {
            return;
        }
        let goal = Blend::of(self.level);
        let most = dt / FADE;
        let toward = |from: f64, to: f64| from + (to - from).clamp(-most, most);
        self.blend = Blend {
            shadow: toward(self.blend.shadow, goal.shadow),
            occlusion: toward(self.blend.occlusion, goal.occlusion),
            outer: toward(self.blend.outer, goal.outer),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames at `hz`, the late ones (two refreshes long) as `late(level, k)` says, for `seconds`.
    fn run(q: &mut Quality, hz: f64, seconds: f64, late: impl Fn(usize, u64) -> bool) {
        let t = 1.0 / hz;
        let mut k = 0u64;
        let mut spent = 0.0;
        while spent < seconds {
            let dt = if late(q.level(), k) { 2.0 * t } else { t };
            q.step(dt);
            spent += dt;
            k += 1;
        }
    }

    fn started() -> Quality {
        let mut q = Quality::new();
        q.step(8.0); // a catch-up
        q
    }

    #[test]
    fn steady_frames_keep_full_quality() {
        for hz in [60.0, 144.0, 240.0] {
            let mut q = started();
            run(&mut q, hz, 60.0, |_, _| false);
            assert_eq!(q.level(), 0, "{hz}");
            assert_eq!(q.blend(), Blend::of(0));
            // and the odd late frame changes nothing
            run(&mut q, hz, 60.0, |_, k| k % 200 == 0);
            assert_eq!(q.level(), 0, "{hz}");
        }
    }

    #[test]
    fn late_frames_step_down_one_level_at_a_time() {
        // half the frames late at L0, two in seven at L1, a tenth at L2: it goes down to L2
        let mut q = started();
        let mut levels = vec![(0.0, 0)];
        let mut spent = 0.0;
        let mut k = 0u64;
        while spent < 20.0 {
            let late = match q.level() {
                0 => k.is_multiple_of(2),
                1 => k % 7 < 2,
                2 => k.is_multiple_of(10),
                _ => false,
            };
            let dt = if late { 2.0 / 60.0 } else { 1.0 / 60.0 };
            q.step(dt);
            spent += dt;
            k += 1;
            if levels.last().unwrap().1 != q.level() {
                levels.push((spent, q.level()));
            }
        }
        assert_eq!(
            levels.iter().map(|l| l.1).collect::<Vec<_>>(),
            [0, 1, 2],
            "{levels:?}"
        );
        assert!(levels[2].0 - levels[1].0 >= 1.0, "{levels:?}");
        // every level late: down to the lowest and never below, one at a time, a second apart at least
        // (after two calm seconds, which show the refresh's length)
        let mut q = started();
        run(&mut q, 60.0, 2.0, |_, _| false);
        let mut last = (-2.0, 0);
        let mut spent = 0.0;
        let mut k = 0u64;
        while spent < 30.0 {
            // 19 frames in 20 late at L0, 11 in 20 at L1, two in seven at L2 (the lowest): each
            // step down helps enough to be kept (the late share falls by 40% at least), and it
            // goes no lower than L2 however late the frames still are
            let late = match q.level() {
                0 => !k.is_multiple_of(20),
                1 => k % 20 < 11,
                _ => k % 7 < 2,
            };
            let dt = if late { 2.0 / 60.0 } else { 1.0 / 60.0 };
            q.step(dt);
            spent += dt;
            k += 1;
            if q.level() != last.1 {
                assert!(q.level().abs_diff(last.1) == 1);
                assert!(spent - last.0 >= 1.0 - 1e-9);
                last = (spent, q.level());
            }
            assert!(q.level() <= LOWEST);
        }
        assert_eq!(q.level(), LOWEST);
    }

    #[test]
    fn a_useless_descent_is_undone() {
        // the frames are late whatever the level (the shell, the system): down to the lowest, a
        // level each two seconds, then back to L0 two seconds later, then none for 30 s
        let mut q = started();
        let mut levels = vec![(0.0, 0)];
        let mut spent = 0.0;
        let mut k = 0u64;
        while spent < 40.0 {
            let dt = if k.is_multiple_of(2) {
                2.0 / 60.0
            } else {
                1.0 / 60.0
            };
            q.step(dt);
            spent += dt;
            k += 1;
            if levels.last().unwrap().1 != q.level() {
                levels.push((spent, q.level()));
            }
        }
        assert!(levels.len() >= 4, "{levels:?}");
        assert_eq!(
            [levels[1].1, levels[2].1, levels[3].1],
            [1, 2, 0],
            "{levels:?}"
        );
        for i in [2, 3] {
            assert!(
                (levels[i].0 - levels[i - 1].0 - UNDO_AFTER).abs() < 0.1,
                "{levels:?}"
            );
        }
        if let Some(next) = levels.get(4) {
            assert!(next.0 - levels[3].0 >= NO_DOWN_AFTER_UNDO, "{levels:?}");
        }
        // the refresh measured (1/60) is under the ceiling: the ceiling was not what made them late
        assert!(q.ceiling);
    }

    /// Runs `seconds` of frames each as long as `frame(level)` says; returns the share of the
    /// time spent in frames longer than `refresh`, and the levels taken in order.
    fn frames_of(
        q: &mut Quality,
        seconds: f64,
        refresh: f64,
        frame: impl Fn(usize) -> f64,
    ) -> (f64, Vec<usize>) {
        let (mut spent, mut slow) = (0.0, 0.0);
        let mut levels = vec![q.level()];
        while spent < seconds {
            let dt = frame(q.level());
            q.step(dt);
            spent += dt;
            if dt > refresh * 1.01 {
                slow += dt;
            }
            if *levels.last().unwrap() != q.level() {
                levels.push(q.level());
            }
        }
        (slow / spent, levels)
    }

    #[test]
    fn when_only_the_lowest_level_fits_it_goes_down_to_it() {
        // a 60 Hz display: L0 and L1 both miss the refresh (a frame of two), only L2 fits; one
        // level alone shows nothing, two do. Calm for five seconds first, then slow
        let mut q = started();
        run(&mut q, 60.0, 5.0, |_, _| false);
        let frame = |l: usize| if l < LOWEST { 2.0 / 60.0 } else { 1.0 / 60.0 };
        let (_, levels) = frames_of(&mut q, 6.0, 1.0 / 60.0, frame);
        assert_eq!(levels, [0, 1, 2]);
        // and it stays there, but for the odd probe up (each waiting twice as long as the last)
        let (slow, _) = frames_of(&mut q, 120.0, 1.0 / 60.0, frame);
        assert!(slow < 0.1, "{slow}");
        // the slow spells did not raise the refresh
        assert!((q.refresh().unwrap() - 1.0 / 60.0).abs() < 1e-9);
    }

    #[test]
    fn frames_over_budget_from_the_first_step_down() {
        // L0 at 30 frames a second from the very first on a 60 Hz display, L1 fitting: the host's
        // refresh, or without it the ceiling, shows them late
        for hint in [Some(1.0 / 60.0), None] {
            let mut q = Quality::new();
            q.set_refresh(hint);
            q.step(8.0);
            let frame = |l: usize| if l == 0 { 2.0 / 60.0 } else { 1.0 / 60.0 };
            let (slow, levels) = frames_of(&mut q, 60.0, 1.0 / 60.0, frame);
            assert_eq!(levels[..2], [0, 1], "{hint:?}");
            assert_eq!(q.level(), 1, "{hint:?}");
            assert!(slow < 0.2, "{hint:?} {slow}");
            // and only L2 fitting: down to it
            let mut q = Quality::new();
            q.set_refresh(hint);
            q.step(8.0);
            let frame = |l: usize| if l < LOWEST { 2.0 / 60.0 } else { 1.0 / 60.0 };
            let (slow, _) = frames_of(&mut q, 60.0, 1.0 / 60.0, frame);
            assert_eq!(q.level(), LOWEST, "{hint:?}");
            assert!(slow < 0.2, "{hint:?} {slow}");
        }
        // a 144 Hz display, L0 a frame of two from the first: under the ceiling, so only the
        // host's refresh shows those frames late
        for (hint, level) in [(Some(1.0 / 144.0), 1), (None, 0)] {
            let mut q = Quality::new();
            q.set_refresh(hint);
            q.step(8.0);
            let frame = |l: usize| if l == 0 { 2.0 / 144.0 } else { 1.0 / 144.0 };
            frames_of(&mut q, 6.0, 1.0 / 144.0, frame);
            assert_eq!(q.level(), level, "{hint:?}");
        }
    }

    #[test]
    fn a_30_hz_display_costs_one_descent_at_most() {
        // every frame 1/30 s at every level, from the first, and the host silent: the ceiling makes
        // them late, the descent does not help, so it is undone and the ceiling dropped
        let mut q = started();
        let (_, levels) = frames_of(&mut q, 180.0, 1.0 / 30.0, |_| 1.0 / 30.0);
        assert_eq!(levels, [0, 1, 2, 0]);
        assert!(!q.ceiling);
        assert!((q.refresh().unwrap() - 1.0 / 30.0).abs() < 1e-9);
        // a 50 Hz display is not taken as late at all
        let mut q = started();
        let (_, levels) = frames_of(&mut q, 60.0, 1.0 / 50.0, |_| 1.0 / 50.0);
        assert_eq!(levels, [0]);
        assert!(q.ceiling);
    }

    #[test]
    fn a_long_slow_spell_does_not_raise_the_refresh_but_a_new_display_does() {
        // calm at 60 Hz, then 1/30 s at every level for a minute and a half: the refresh stays
        // 1/60 (the old window's fifth smallest was 1/30 after about four seconds of it)
        let mut q = started();
        run(&mut q, 60.0, 5.0, |_, _| false);
        frames_of(&mut q, 90.0, 1.0 / 30.0, |_| 1.0 / 30.0);
        assert!((q.refresh().unwrap() - 1.0 / 60.0).abs() < 1e-9);
        // two minutes with no frame near it: the display changed, the steady step follows; and
        // once a descent has failed against the ceiling, the refresh is the display's
        frames_of(&mut q, FORGET - 90.0 + 5.0, 1.0 / 30.0, |_| 1.0 / 30.0);
        assert_eq!(q.best, Some(1.0 / 30.0));
        frames_of(&mut q, 60.0, 1.0 / 30.0, |_| 1.0 / 30.0);
        assert!(!q.ceiling);
        assert!((q.refresh().unwrap() - 1.0 / 30.0).abs() < 1e-9);
        // a host's refresh longer than the frames is not believed; nonsense is ignored
        let mut q = started();
        q.set_refresh(Some(1.0 / 30.0));
        run(&mut q, 144.0, 3.0, |_, _| false);
        assert!((q.refresh().unwrap() - 1.0 / 144.0).abs() < 1e-9);
        for bad in [f64::NAN, f64::INFINITY, 0.0, -1.0, 2.0] {
            q.set_refresh(Some(bad));
            assert_eq!(q.hint, None, "{bad}");
        }
    }

    #[test]
    fn calm_frames_step_back_up_slowly_and_wait_longer_after_a_failed_step_up() {
        let mut q = started();
        // pushed down to L1
        run(&mut q, 60.0, 3.0, |l, k| l == 0 && k % 2 == 0);
        assert_eq!(q.level(), 1);
        let down = q.last_change;
        // calm: back up after 8 s (and the late second before the change out of the window), not
        // before
        let left = down + 7.9 - q.time;
        run(&mut q, 60.0, left, |_, _| false);
        assert_eq!(q.level(), 1);
        run(&mut q, 60.0, 1.5, |_, _| false);
        assert_eq!(q.level(), 0, "{}", q.time - down);
        let up = q.last_change;
        assert!(
            up - down >= UP_WAIT && up - down < UP_WAIT + 1.5,
            "{}",
            up - down
        );
        // late again at once: down again, and the next step up waits twice as long
        run(&mut q, 60.0, 2.0, |l, k| l == 0 && k % 2 == 0);
        assert_eq!(q.level(), 1);
        assert!(q.last_change - up <= FAILED_UP);
        assert_eq!(q.up_wait, 16.0);
        let down = q.last_change;
        let left = down + 15.5 - q.time;
        run(&mut q, 60.0, left, |_, _| false);
        assert_eq!(q.level(), 1, "16 s now");
        run(&mut q, 60.0, 2.0, |_, _| false);
        assert_eq!(q.level(), 0);
        // a calm minute: back to 8 s
        run(&mut q, 60.0, 62.0, |_, _| false);
        assert_eq!(q.up_wait, UP_WAIT);
    }

    #[test]
    fn pauses_catch_ups_and_resizes_are_not_late_frames() {
        let mut q = started();
        run(&mut q, 60.0, 5.0, |_, _| false);
        // a pause now and then (a hidden window), a resize with its long step
        for _ in 0..40 {
            q.step(PAUSE);
            run(&mut q, 60.0, 0.5, |_, _| false);
            q.resized();
            q.step(0.07);
            run(&mut q, 60.0, 0.5, |_, _| false);
        }
        q.step(0.0);
        q.step(f64::NAN);
        q.step(f64::INFINITY);
        assert_eq!(q.level(), 0);
        assert_eq!(q.late_share(), 0.0);
    }

    #[test]
    fn three_tenths_of_a_second_in_a_row_are() {
        // a machine drawing at ten frames a second after a fast start: late frames, counted
        let mut q = started();
        run(&mut q, 60.0, 3.0, |_, _| false);
        for _ in 0..12 {
            q.step(PAUSE);
        }
        assert!(q.late_share() > 0.5, "{}", q.late_share());
    }

    #[test]
    fn a_fade_never_jumps() {
        let mut q = started();
        let mut last = q.blend();
        let mut spent = 0.0;
        let mut k = 0u64;
        let mut faded = false;
        while spent < 40.0 {
            // each step down helps, so it goes down to the lowest level, fading as it goes
            let late = match q.level() {
                0 => !k.is_multiple_of(10),
                1 => k.is_multiple_of(4),
                _ => k.is_multiple_of(10),
            };
            let dt = if late { 2.0 / 60.0 } else { 1.0 / 60.0 };
            q.step(dt);
            spent += dt;
            k += 1;
            let b = q.blend();
            for (a, c) in [
                (last.shadow, b.shadow),
                (last.occlusion, b.occlusion),
                (last.outer, b.outer),
            ] {
                assert!((a - c).abs() <= dt / FADE + 1e-12, "{a} {c}");
                if a != c && c > 0.0 && c < 1.0 {
                    faded = true;
                }
            }
            // a fade still running keeps the counts that feed it
            let n = q.counts();
            if b.shadow > 0.0 {
                assert!(n.shadow > 0);
            }
            if b.outer > 0.0 {
                assert_eq!(n.horizon, 4);
            }
            last = b;
        }
        assert!(faded);
    }

    #[test]
    fn the_same_steps_give_the_same_levels() {
        let go = || {
            let mut q = started();
            let mut out = Vec::new();
            for k in 0..5000u64 {
                q.step(if k % 3 == 0 { 2.0 / 60.0 } else { 1.0 / 60.0 });
                out.push((q.level(), q.blend()));
            }
            out
        };
        assert_eq!(go(), go());
    }

    #[test]
    fn a_pinned_level_stays() {
        let mut q = started();
        q.pin(Some(1));
        assert_eq!(q.blend(), Blend::of(1));
        run(&mut q, 60.0, 20.0, |_, k| k.is_multiple_of(2));
        assert_eq!(q.level(), 1);
        q.pin(Some(9));
        assert_eq!(q.level(), LOWEST);
        assert_eq!(q.counts(), LEVELS[LOWEST]);
        q.pin(None);
        assert_eq!(q.level(), 0);
    }

    #[test]
    fn no_level_asks_for_more_than_the_shader_takes() {
        for l in LEVELS {
            assert!(l.march <= MOST.march && l.march > 8);
            assert!(l.halvings <= MOST.halvings);
            assert!(l.shadow <= MOST.shadow);
            assert!(matches!(l.horizon, 0 | 2 | 4));
        }
        const { assert!(MOST.march + MOST.halvings + 1 + MOST.shadow + MOST.horizon <= 96) };
    }
}
