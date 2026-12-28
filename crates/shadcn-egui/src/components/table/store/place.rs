//! The place of the first visible row: it stays where it is on the screen when
//! its index changes, and new rows at the list's top glide into view.

use super::{reached, to_usize, Ask, Goal, RemoteRows, RowWindow, Target, EXCUSES};
use crate::components::table::list::GLIDE;
use std::collections::HashMap;
use std::hash::Hash;

/// The share of the first row that may be scrolled out at the list's top.
const TOP: f32 = 0.02; // behaviour-ok: float tolerance

/// What an answer tells about the rows on the screen.
pub(super) enum Found {
    /// They are so many rows further down.
    Moved(i64),
    /// The server does not have the row asked for by its key, and cannot tell
    /// where it was.
    Gone,
    /// They are not where they were, or the view would have to move, and the
    /// server can find them by key.
    Elsewhere,
    Unknown,
}

/// `a - b`.
pub(super) fn diff(a: u64, b: u64) -> i64 {
    let far = i64::try_from(a.abs_diff(b)).unwrap_or(i64::MAX);
    if a < b {
        -far
    } else {
        far
    }
}

impl<T, K: Clone + Eq + Hash> RemoteRows<T, K> {
    /// Whether the new rows at the top glide into view, or will in the next
    /// pass.
    pub(super) fn glides(&self) -> bool {
        self.glide.is_some() || self.due.glide_rows > 0
    }

    /// Whether the table follows the list's top: it stands there or glides
    /// there. Not with the focus in a row, which must not move away.
    pub(super) fn at_top(&self) -> bool {
        let there = self.view.first == 0 && self.view.offset <= TOP;
        self.view.focus.is_none() && (there || self.glides())
    }

    /// The rows in view that are held: index, key, and whether the server no
    /// longer has the key.
    fn in_view(&self) -> impl Iterator<Item = (u64, &K, bool)> {
        // Not the row laid out below the lower edge.
        let end = f64::from(self.view.offset) + f64::from(self.view.screen_rows);
        let end = self.view.first.saturating_add(end.ceil() as u64);
        self.held.shown(self.view.first..end.min(self.drawn().end))
    }

    /// Whether the first row in view may have moved.
    pub(super) fn first_is_stale(&self) -> bool {
        let first = self.in_view().next();
        first.is_some_and(|(index, ..)| !self.held.loaded(index))
    }

    /// The row whose key tells the server where the view is: the first one in
    /// view, or one of the next where it is gone.
    fn landmark(&self) -> Option<(u64, &K)> {
        if !self.by_key || self.at_top() {
            return None;
        }
        let mut first = self.in_view().take(EXCUSES.into());
        first
            .find(|(.., gone)| !gone)
            .map(|(index, key, _)| (index, key))
    }

    /// The request that finds the first row in view again, if it may have
    /// moved and the server can find it by its key.
    pub(super) fn place_ask(&self) -> Option<Ask<K>> {
        let opens = self.list.is_none();
        let (anchor, key) = self.landmark()?;
        if !opens && self.held.loaded(anchor) {
            return None;
        }
        // An answer cut short is to have this row, so that it is not asked
        // for in vain.
        let cut = opens || self.limit.as_ref().is_some_and(|limit| limit.left > 0);
        let before = if cut { 0 } else { self.page() + 1 };
        Some(Ask {
            rows: anchor.saturating_sub(before)..self.around().end.max(anchor + 1),
            anchor,
            target: Target::Place {
                key: key.clone(),
                before,
            },
            again: !opens,
        })
    }

    /// Looks for the rows in view in an answer. `old`: they are from an older
    /// list.
    pub(super) fn find_place(&self, ask: &Ask<K>, window: &RowWindow<T, K>, old: bool) -> Found {
        let landmark = self.landmark();
        // Those before the landmark are gone.
        let first = landmark.or_else(|| self.in_view().next().map(|(at, key, _)| (at, key)));
        let Some((first, _)) = first else {
            return Found::Unknown;
        };
        let mut in_view: HashMap<&K, u64> = HashMap::new();
        for (index, key, _) in self.in_view().filter(|&(index, ..)| index >= first) {
            in_view.entry(key).or_insert(index);
        }
        let sent = window.rows.len() as u64;
        let covers = |index: u64| {
            let past = window.first.saturating_add(sent);
            (window.first..past.min(window.count)).contains(&index)
        };
        let nearest = (window.first..window.count)
            .zip(&window.rows)
            .filter_map(|(new, (key, _))| Some((*in_view.get(key)?, new)))
            .min_by_key(|&(index, _)| index);
        let next = match nearest {
            Some((index, new)) if index == first => return Found::Moved(diff(new, index)),
            Some((index, new)) => Some(diff(new, index)),
            None => None,
        };
        let ends_above = !self.fits(window.count);
        // The view is about to go to the row that the app wants.
        let goes = window.anchor.is_some()
            && matches!((&ask.target, &self.goal), (Target::Goal(key), Some(Goal::Key(goal))) if key == goal);
        match (&ask.target, landmark) {
            // The user has moved the view on: other rows are to stay now.
            (Target::Place { key, .. }, Some((_, now))) if key != now => Found::Elsewhere,
            (Target::Place { .. }, Some(_)) => match (next, window.anchor) {
                // The answer is cut short before the row.
                (_, Some(at)) if at != ask.anchor && !covers(at) => {
                    Found::Moved(diff(at, ask.anchor))
                }
                // The same, or it is gone: the next answer begins at the row.
                (_, Some(at)) if at < window.count && sent > 0 && !covers(at) => Found::Elsewhere,
                // It is gone, and one of the next takes over.
                (Some(by), _) => Found::Moved(by),
                // Else the row now in its place.
                (None, Some(at)) => Found::Moved(diff(at, ask.anchor)),
                (None, None) => Found::Gone,
            },
            // Its count would move the view, or its rows are in their place.
            (_, Some(_)) if !goes && (ends_above || covers(first)) => Found::Elsewhere,
            (_, Some(_)) => Found::Unknown,
            // The server cannot say where the first one is. The next one tells
            // it where the first one may have moved too.
            (_, None) => match next {
                Some(by) if covers(first) => Found::Moved(by),
                // Else it may still be where it was, before or after the
                // answer, and other rows came or went between the two.
                Some(by)
                    if (old || self.first_is_stale())
                        && (window.first == 0 || first >= window.count) =>
                {
                    Found::Moved(by)
                }
                _ => Found::Unknown,
            },
        }
    }

    /// The rows in view have moved by `by`, and the view goes with them.
    pub(super) fn shift_by(&mut self, by: i64) {
        if by != 0 {
            self.held.shift(by);
            self.move_view(by);
        }
    }

    /// An answer does not tell where the rows in view are now, and the view
    /// keeps its index.
    pub(super) fn place_lost(&mut self, window: &RowWindow<T, K>) {
        if self.in_view().next().is_none() {
            return;
        }
        let first = self.view.first;
        if self.at_top() {
            // More rows came than an answer has: the last screen of them
            // glides into view.
            if window.first == 0 {
                let new = |(key, _): &&(K, T)| self.held.place(key).is_none();
                let most = to_usize(self.screen());
                let new = window.rows.iter().take(most).take_while(new).count();
                self.held.mark_stale(0);
                self.move_view(new as i64);
            }
        } else if first
            .checked_sub(window.first)
            .is_some_and(|at| at < window.rows.len() as u64)
        {
            // Other rows are there now. Those that the list has more are taken
            // to be above them.
            let growth = window.count.saturating_sub(self.count.unwrap_or(u64::MAX));
            self.above = self.above.saturating_add(growth);
        }
    }

    fn move_view(&mut self, by: i64) {
        if by == 0 {
            return;
        }
        let old = self.view.first;
        let mut first = old.saturating_add_signed(by);
        let moved = diff(first, old);
        let at_top = self.at_top();
        if let Some(row) = &mut self.due.scroll_to {
            // The app wants to see the top, not the row that was there.
            if at_top {
                return;
            }
            *row = first;
        } else {
            self.due.shift = self.due.shift.saturating_add(moved);
        }
        self.above = self.above.saturating_add_signed(moved);
        if at_top && moved > 0 {
            self.due.glide_rows = self.due.glide_rows.saturating_add(moved as u64);
            // The table begins one screen from the top at most.
            first = first.min(self.screen());
        }
        let offset = self.view.offset;
        self.view_at(first);
        self.view.offset = offset;
        if let Some(sample) = &mut self.sample {
            sample.place = first as f64 + f64::from(offset);
        }
    }

    /// Notes at the end of a pass whether the table glides. `before` is the
    /// place of the view in the frame before, if there was one.
    pub(super) fn follow_glide(&mut self, now: f64, glide_rows: u64, before: Option<f64>) {
        let place = self.view.first as f64 + f64::from(self.view.offset);
        // A press on the rows holds them.
        let held = glide_rows == 0 && before.is_some_and(|before| place >= before);
        let over = self.glide.is_some_and(|start| reached(now, start + GLIDE));
        let stopped = self.view.user_input || self.view.focus.is_some();
        if stopped || held || over {
            self.glide = None;
        } else if glide_rows > 0 {
            self.glide = self.glide.or(Some(now));
        }
        self.above = self.above.min(self.view.first);
    }
}
