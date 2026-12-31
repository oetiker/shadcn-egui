//! How far the user moved the view lately, to tell a fast scroll from a slow
//! one.

use super::reached;
use std::collections::VecDeque;

/// Screens per second above which nothing is asked for.
const FAST: f64 = 4.0; // behaviour-ok: a speed
/// The seconds over which the speed is taken.
const WINDOW: f64 = 0.15; // behaviour-ok: a time
/// The seconds whose movements are kept as one, so that there are few of them
/// however many frames there are.
const SLICE: f64 = 0.01; // behaviour-ok: a time

/// The movements of the last [`WINDOW`] seconds. Their sum counts, not the speed
/// of a frame: the notches of a wheel are peaks, and the lower the table, the
/// more screens each one is. A movement counts with the share of its time that
/// lies in the window, so the limit is the same at every frame rate.
#[derive(Clone, Debug, Default)]
pub(super) struct Recent {
    moved: VecDeque<Moved>,
    /// The time of the last pass, and of the last one with another time.
    pass: Option<f64>,
    before: Option<f64>,
    /// When the user last moved the view.
    last: Option<f64>,
}

/// A movement, even over its time.
#[derive(Clone, Copy, Debug)]
struct Moved {
    /// The frame before, if the user moved the view in that one too. How long
    /// the first movement after a rest took is not known: it has no length and
    /// counts in full.
    begun: f64,
    at: f64,
    screens: f64,
}

impl Recent {
    /// In this pass the user moved the view by so many screens, up or down.
    /// Every pass is told, also one without a movement.
    pub(super) fn pass(&mut self, now: f64, screens: f64) {
        if self.pass != Some(now) {
            self.before = self.pass.replace(now);
        }
        self.moved.retain(|moved| !reached(now, moved.at + WINDOW));
        if screens <= 0.0 {
            return;
        }
        let begun = self.before.filter(|_| self.last == self.before);
        self.last = Some(now);
        match self.moved.back_mut() {
            Some(last) if now <= last.at || now < last.begun + SLICE => {
                last.at = now.max(last.at);
                last.screens += screens;
            }
            _ => self.moved.push_back(Moved {
                begun: begun.unwrap_or(now),
                at: now,
                screens,
            }),
        }
    }

    /// From when on the view is slow, if it stays where it is. `None` when the
    /// movements that are kept are not too much together. The time can lie in
    /// the past: the view is then slow already, as part of them is over.
    pub(super) fn slow_from(&self) -> Option<f64> {
        let mut over = self.moved.iter().map(|moved| moved.screens).sum::<f64>() - FAST * WINDOW;
        if over <= 0.0 {
            return None;
        }
        for moved in &self.moved {
            if over <= moved.screens {
                // So much of this one has to leave the window.
                let share = over / moved.screens;
                return Some(moved.begun + share * (moved.at - moved.begun) + WINDOW);
            }
            over -= moved.screens;
        }
        // Not reached but for rounding.
        self.moved.back().map(|moved| moved.at + WINDOW)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn few_movements_are_kept_however_many_frames_there_are() {
        let mut recent = Recent::default();
        for frame in 0..100_000 {
            // 5 screens per second.
            recent.pass(f64::from(frame) * 1e-4, 5e-4);
            assert!(recent.moved.len() <= 17, "{}", recent.moved.len());
        }
        let end = 99_999.0 * 1e-4;
        // A fifth of the window has to pass.
        let from = recent.slow_from().expect("fast");
        assert!((from - end - 0.03).abs() < 1e-3, "{from}");
        // The last movement alone is too much: the whole window from it on.
        recent.pass(end, 7.0);
        let from = recent.slow_from().expect("fast");
        assert!((from - end - WINDOW).abs() < 1e-3, "{from}");
    }

    #[test]
    fn a_movement_counts_with_its_share_in_the_window() {
        // Three frames of half a second.
        let mut recent = Recent::default();
        recent.pass(0.5, 0.0);
        // After a rest it counts in full.
        recent.pass(1.0, 2.0);
        assert_eq!(recent.slow_from(), Some(1.0 + WINDOW));
        // 4 screens per second: just slow enough, at once.
        recent.pass(1.5, 2.0);
        let from = recent.slow_from().expect("more than the window's part");
        assert!((from - 1.5).abs() < 1e-9, "{from}");
        // 8 screens per second: half of the window has to pass. A second pass
        // of the frame changes nothing.
        recent.pass(2.0, 4.0);
        recent.pass(2.0, 0.0);
        let from = recent.slow_from().expect("fast");
        assert!((from - 2.075).abs() < 1e-9, "{from}");
        // Not in a row with the one before: in full again.
        recent.pass(2.5, 0.0);
        recent.pass(3.0, 1.0);
        assert_eq!(recent.slow_from(), Some(3.0 + WINDOW));
    }
}
