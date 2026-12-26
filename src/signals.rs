//! Tells a pointer that is shaken or swiped back-and-forth from one that just goes places.

use glam::DVec2;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shake {
    Gentle,
    Hard,
    /// Fast, wide horizontal left-right swipe (4+ reversals) toggling cat-bed rest / wake.
    Nest,
}

/// A stroke back and forth counts from this length, in points.
const STROKE: f64 = 16.0;
const WINDOW: f64 = 0.9;
/// Points a second for vertical/diagonal wild shake (`Hard`).
const HARD: f64 = 1350.0;

/// Thresholds for the deliberate fast horizontal left-right swipe (`Nest`).
/// Requires 4 consecutive wide horizontal strokes (>= 140pt each, avg >= 190pt, >= 1550 pt/s)
/// so normal browsing, UI clicking, and small mouse wiggles never false-trigger it.
const NEST_WINDOW: f64 = 0.85;
const NEST_STROKES: usize = 4;
const NEST_MIN_STROKE: f64 = 140.0;
const NEST_TOTAL: f64 = 760.0;
const NEST_SPEED: f64 = 1550.0;
const NEST_RATIO: f64 = 2.3;
const NEST_COOLDOWN: f64 = 1.4;

#[derive(Default)]
struct Axis {
    /// The furthest it went before it turned around, and which way that was.
    peak: f64,
    way: f64,
    /// When each stroke started, and how long it grew.
    strokes: VecDeque<(f64, f64)>,
}

impl Axis {
    fn reset(&mut self, at: f64) {
        self.peak = at;
        self.way = 0.0;
        self.strokes.clear();
    }

    fn add(&mut self, at: f64, now: f64) {
        let gone = at - self.peak;
        if gone * self.way >= 0.0 && self.way != 0.0 {
            // The stroke under way grows; it is counted once it ends.
            if let Some(last) = self.strokes.back_mut() {
                last.1 += gone.abs();
            }
            self.peak = at;
        } else if gone.abs() > STROKE {
            self.strokes.push_back((now, gone.abs()));
            self.way = gone.signum();
            self.peak = at;
        }
        while self.strokes.front().is_some_and(|s| now - s.0 > WINDOW) {
            self.strokes.pop_front();
        }
    }

    fn recent_total(&self, now: f64, window: f64) -> f64 {
        self.strokes.iter().filter(|s| now - s.0 <= window).map(|s| s.1).sum()
    }

    fn shake(&self, now: f64) -> Option<Shake> {
        let first = self.strokes.front()?.0;
        let speed = self.strokes.iter().map(|s| s.1).sum::<f64>() / (now - first).max(0.2);
        match self.strokes.len() {
            4.. if speed > HARD && self.strokes.iter().rev().take(4).all(|s| s.1 >= 55.0) => Some(Shake::Hard),
            5.. if speed <= HARD => Some(Shake::Gentle),
            _ => None,
        }
    }
}

#[derive(Default)]
pub struct ShakeDetector {
    x: Axis,
    y: Axis,
    initialized: bool,
    cooldown_until: f64,
}

impl ShakeDetector {
    /// `at` is in points, whatever the display's scale; `now` in seconds.
    pub fn add(&mut self, at: DVec2, now: f64) -> Option<Shake> {
        self.detect(at, now, true)
    }

    pub fn detect(&mut self, at: DVec2, now: f64, swipe_to_nest: bool) -> Option<Shake> {
        if !self.initialized {
            self.initialized = true;
            self.x.reset(at.x);
            self.y.reset(at.y);
            return None;
        }
        if now < self.cooldown_until {
            self.x.reset(at.x);
            self.y.reset(at.y);
            return None;
        }
        self.x.add(at.x, now);
        self.y.add(at.y, now);

        // Priority 1: Fast, wide horizontal left-right swipe (4+ reversals) -> toggle cat bed.
        if swipe_to_nest && self.is_horizontal_nest(now) {
            self.x.reset(at.x);
            self.y.reset(at.y);
            self.cooldown_until = now + NEST_COOLDOWN;
            return Some(Shake::Nest);
        }

        // Priority 2: Vertical / diagonal wild shake -> dizzy fall; gentle small shake -> purr.
        // Suppress horizontal-only `Hard` so medium horizontal swipes don't accidentally fall dizzy.
        let total_x = self.x.recent_total(now, WINDOW);
        let total_y = self.y.recent_total(now, WINDOW);
        let pure_horizontal = swipe_to_nest && total_x > 1.0 && total_x >= total_y * 2.2;
        let x_shake = self.x.shake(now).filter(|&s| !(pure_horizontal && s == Shake::Hard));
        let found = x_shake.max(self.y.shake(now));
        if found.is_some() {
            self.cooldown_until = now + 1.2;
            self.x.reset(at.x);
            self.y.reset(at.y);
        }
        found
    }

    fn is_horizontal_nest(&self, now: f64) -> bool {
        let recent: Vec<(f64, f64)> = self
            .x
            .strokes
            .iter()
            .copied()
            .filter(|s| now - s.0 <= NEST_WINDOW)
            .collect();
        if recent.len() < NEST_STROKES {
            return false;
        }
        let tail = &recent[recent.len() - NEST_STROKES..];
        if !tail.iter().all(|s| s.1 >= NEST_MIN_STROKE) {
            return false;
        }
        let total_x: f64 = tail.iter().map(|s| s.1).sum();
        if total_x < NEST_TOTAL {
            return false;
        }
        let span = (now - tail[0].0).max(0.18);
        if total_x / span < NEST_SPEED {
            return false;
        }
        let total_y = self.y.recent_total(now, NEST_WINDOW);
        total_x >= total_y * NEST_RATIO
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::dvec2;
    use std::f64::consts::TAU;

    fn run(seconds: f64, path: impl Fn(f64) -> DVec2) -> Vec<Shake> {
        let mut detector = ShakeDetector::default();
        let steps = (seconds * 120.0) as usize;
        (0..steps).map(|i| i as f64 / 120.0).filter_map(|t| detector.add(path(t), t)).collect()
    }

    #[test]
    fn a_small_shake_is_gentle() {
        let found = run(1.5, |t| dvec2(500.0 + 40.0 * (t * TAU * 4.0).sin(), 300.0));
        assert!(!found.is_empty() && !found.contains(&Shake::Hard) && !found.contains(&Shake::Nest), "{found:?}");
    }

    #[test]
    fn fast_horizontal_swipe_toggles_nest_with_cooldown() {
        // Medium horizontal wiggles (~70pt amplitude = ~140pt strokes < 180pt) must NOT false-trigger Nest.
        let medium = run(0.9, |t| dvec2(500.0 + 70.0 * (t * TAU * 3.5).sin(), 300.0));
        assert!(!medium.contains(&Shake::Nest), "medium wiggle should not trigger Nest: {medium:?}");
        assert!(!medium.contains(&Shake::Hard), "horizontal wiggle should not trigger Hard: {medium:?}");

        // Deliberate wide fast left-right swipe (~160pt amplitude = ~320pt strokes >= 180pt, speed ~2240 pt/s)
        // triggers Nest cleanly once per cooldown window, never Hard.
        let found = run(0.9, |t| dvec2(500.0 + 160.0 * (t * TAU * 3.5).sin(), 300.0));
        assert_eq!(found.iter().filter(|&&s| s == Shake::Nest).count(), 1, "expected single Nest with cooldown: {found:?}");
        assert!(!found.contains(&Shake::Hard), "horizontal swipe must not trigger dizzy fall: {found:?}");

        // After the 1.4s cooldown passes, a second wide fast horizontal swipe toggles again!
        let found2 = run(2.8, |t| {
            if t < 0.7 || t > 2.0 {
                dvec2(500.0 + 160.0 * (t * TAU * 3.5).sin(), 300.0)
            } else {
                dvec2(500.0, 300.0)
            }
        });
        assert_eq!(found2.iter().filter(|&&s| s == Shake::Nest).count(), 2, "expected two Nest toggles: {found2:?}");
    }

    #[test]
    fn a_wild_vertical_or_diagonal_shake_is_hard() {
        for way in [dvec2(0.0, 1.0), dvec2(0.7, 0.7)] {
            let found = run(1.5, |t| way * 220.0 * (t * TAU * 5.0).sin());
            assert!(found.contains(&Shake::Hard), "{way}: {found:?}");
        }
    }

    #[test]
    fn wide_shakes_fall_on_either_axis_when_swipe_is_disabled() {
        for axis in [DVec2::X, DVec2::Y] {
            let mut detector = ShakeDetector::default();
            let events: Vec<_> = (0..72)
                .filter_map(|i| {
                    let t = i as f64 / 60.0;
                    detector.detect(axis * 160.0 * (t * TAU * 3.5).sin(), t, false)
                })
                .collect();
            assert_eq!(events, [Shake::Hard]);
        }
    }

    #[test]
    fn ordinary_moves_are_no_shake() {
        // Across the screen and back, in circles, and trembling in place.
        assert!(run(3.0, |t| dvec2(900.0 * (t * TAU * 0.6).sin(), 0.0)).is_empty());
        assert!(run(3.0, |t| DVec2::from_angle(t * TAU) * 200.0).is_empty());
        assert!(run(3.0, |t| dvec2(5.0 * (t * TAU * 8.0).sin(), 0.0)).is_empty());
    }
}
