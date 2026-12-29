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
/// more screens each one is.
#[derive(Clone, Debug, Default)]
pub(super) struct Recent(VecDeque<Moved>);

#[derive(Clone, Copy, Debug)]
struct Moved {
    begun: f64,
    /// The last movement in the slice.
    at: f64,
    screens: f64,
}

impl Recent {
    /// The user moved the view by so many screens, up or down.
    pub(super) fn add(&mut self, now: f64, screens: f64) {
        self.0.retain(|moved| !reached(now, moved.at + WINDOW));
        match self.0.back_mut() {
            Some(last) if now < last.begun + SLICE => {
                last.at = now;
                last.screens += screens;
            }
            _ => self.0.push_back(Moved {
                begun: now,
                at: now,
                screens,
            }),
        }
    }

    /// From when on the view is slow, if it stays where it is. `None` when it is
    /// already.
    pub(super) fn slow_from(&self) -> Option<f64> {
        let mut screens: f64 = self.0.iter().map(|moved| moved.screens).sum();
        let mut from = None;
        for moved in &self.0 {
            if screens <= FAST * WINDOW {
                break;
            }
            screens -= moved.screens;
            from = Some(moved.at + WINDOW);
        }
        from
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
            recent.add(f64::from(frame) * 1e-4, 5e-4);
            assert!(recent.0.len() <= 17, "{}", recent.0.len());
        }
        let end = 99_999.0 * 1e-4;
        let from = recent.slow_from().expect("fast");
        assert!((end..end + WINDOW).contains(&from), "{from}");
        // The last movement alone is too much: the whole window from it on.
        recent.add(end, 7.0);
        assert_eq!(recent.slow_from(), Some(end + WINDOW));
    }
}
