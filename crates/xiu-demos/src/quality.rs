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
//! given, a pure function of them: the refresh's length is the fifth smallest of the last 120
//! steps counted, a frame is late when it is more than 1.45 of that, and the level goes down by
//! one when at least a quarter of the last second's frames have been late for a whole second (so
//! the share is the slow frames' own; a second at least after the last change), is undone when
//! two seconds later the late share has not fallen by 40% (the frames are slow for another
//! reason: then no step down for 30 s), and goes up by one after 8 s with at
//! most 2% late (the wait doubling, up to two minutes, after a step up that had to be taken back
//! within 3 s, and back to 8 s after a calm minute). Not counted: the first step (a catch-up), a
//! step after a resize, 0, a number that is not finite, and a single step of the host's longest
//! ([`xiu_scheme`]'s 0.1 s: a pause, a hidden window); three of those in a row are counted (a
//! machine drawing at ten frames a second).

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
    /// A step down still to be judged: when, and the late share then.
    judging: Option<(f64, f64)>,
    /// Since when the late share has been at least [`DOWN_SHARE`] (a step down waits until a
    /// whole second of it, so the share it is judged against is the slow frames' own).
    over_since: Option<f64>,
    no_down_until: f64,
    up_wait: f64,
    last_up: Option<f64>,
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
            judging: None,
            over_since: None,
            no_down_until: 0.0,
            up_wait: UP_WAIT,
            last_up: None,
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

    /// The refresh's length as the steps show it (none yet: `None`).
    pub fn refresh(&self) -> Option<f64> {
        if self.counted.len() < LEAST_COUNTED {
            return None;
        }
        let mut v: Vec<f64> = self.counted.iter().copied().collect();
        v.sort_by(f64::total_cmp);
        Some(v[4.min(v.len() - 1)])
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
        // a step down judged: undone if the frames did not get better
        if let Some((when, before)) = self.judging
            && now - when >= UNDO_AFTER
        {
            self.judging = None;
            if enough && share > before * (1.0 - UNDO_FALL) && self.level > 0 {
                self.change(self.level - 1, now);
                self.no_down_until = now + NO_DOWN_AFTER_UNDO;
                return;
            }
        }
        if enough && share >= DOWN_SHARE {
            self.over_since.get_or_insert(now);
        } else {
            self.over_since = None;
        }
        if self.over_since.is_some_and(|since| now - since >= 1.0)
            && self.judging.is_none()
            && self.level < LOWEST
            && now - self.last_change >= 1.0
            && now >= self.no_down_until
        {
            // a step up that had to be taken back soon: wait longer before the next
            if self.last_up.is_some_and(|up| now - up <= FAILED_UP) {
                self.up_wait = (self.up_wait * 2.0).min(UP_WAIT_MOST);
            }
            self.judging = Some((now, share));
            self.change(self.level + 1, now);
            return;
        }
        if self.level > 0 && self.judging.is_none() && now - self.last_change >= self.up_wait {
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
    fn a_useless_step_down_is_undone() {
        // the frames are late whatever the level (the shell, the system): one step down, undone
        // two seconds later, then none for 30 s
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
        assert!(levels.len() >= 3, "{levels:?}");
        assert_eq!((levels[1].1, levels[2].1), (1, 0), "{levels:?}");
        assert!(
            (levels[2].0 - levels[1].0 - UNDO_AFTER).abs() < 0.1,
            "{levels:?}"
        );
        if let Some(next) = levels.get(3) {
            assert!(next.0 - levels[2].0 >= NO_DOWN_AFTER_UNDO, "{levels:?}");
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
