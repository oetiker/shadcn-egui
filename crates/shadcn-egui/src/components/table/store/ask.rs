//! What to ask for: derived from the held rows and the view each time, never
//! kept.

use super::{clip, overlap, Goal, RemoteRows};
use std::hash::Hash;
use std::ops::Range;

/// What a request is for.
#[derive(Clone, Debug)]
pub(super) enum Target<K> {
    /// Rows at their indices.
    Rows,
    /// A row the app wants to go to.
    Goal(K),
    /// The first row in view, which may have another index by now, and so many
    /// rows before it: there can be more of them than its old index says.
    Place { key: K, before: u64 },
}

/// Rows to ask for.
#[derive(Clone, Debug)]
pub(super) struct Ask<K> {
    /// For a goal, as many rows from 0 on: their place is not known.
    pub(super) rows: Range<u64>,
    /// The row of `rows` to name in the request.
    pub(super) anchor: u64,
    pub(super) target: Target<K>,
    /// The rows are there, but may have changed: it can wait.
    pub(super) again: bool,
}

impl<K> Ask<K> {
    pub(super) fn blank(rows: Range<u64>, anchor: u64) -> Self {
        Self {
            rows,
            anchor,
            target: Target::Rows,
            again: false,
        }
    }
}

/// The most rows the server seems to send, from an answer cut short.
///
/// One such answer says little, so the first request that heeds it is
/// followed by one that does not. Each time the same number comes again,
/// twice as many heed it; a longer answer ends it.
#[derive(Clone, Debug)]
pub(super) struct Limit {
    pub(super) rows: u64,
    pub(super) trust: u32,
    /// The requests that heed it before the next that does not.
    pub(super) left: u32,
}

impl Limit {
    const MOST_TRUST: u32 = 64;
}

impl<T, K: Clone + Eq + Hash> RemoteRows<T, K> {
    /// The rows to load on each side.
    pub(super) fn page(&self) -> u64 {
        (self.page_size as u64).max(self.screen()).max(1)
    }

    /// The rows on the screen, a part of one as a whole.
    pub(super) fn screen(&self) -> u64 {
        self.view.screen_rows.ceil() as u64
    }

    /// The drawn rows that are in the list.
    pub(super) fn drawn(&self) -> Range<u64> {
        clip(self.view.drawn.clone(), 0..self.count.unwrap_or(u64::MAX))
    }

    /// The rows worth holding.
    pub(super) fn wanted(&self) -> Range<u64> {
        clip(self.worth(self.drawn()), 0..self.count.unwrap_or(u64::MAX))
    }

    /// `drawn` and a page on each side, as if the list had no end.
    pub(super) fn worth(&self, drawn: Range<u64>) -> Range<u64> {
        let page = self.page();
        drawn.start.saturating_sub(page)..drawn.end.saturating_add(page)
    }

    /// The rows to read when those in view may have moved. The list may be longer
    /// than its last count.
    pub(super) fn around(&self) -> Range<u64> {
        self.worth(self.drawn())
    }

    /// The next rows to ask for: those the app wants to go to, then the first one
    /// in view if its key can tell where it went, then the first
    /// that are blank on the screen, then those to read again on the screen,
    /// then those beyond the nearer end of the held range, then those to read
    /// again there. Blank rows that failed to come go after all of the screen.
    /// When a request by key failed, blank rows on the screen do not wait for the
    /// next one like it.
    pub(super) fn need(&self) -> Option<Ask<K>> {
        let page = self.page();
        let blank = self.blank();
        let on_screen = (blank.as_ref()).is_some_and(|ask| overlap(&ask.rows, &self.drawn()));
        // Else a server that fails for a key that is gone keeps them blank.
        let key_failed = on_screen && self.failures > 0 && !self.blank_failed;
        if let Some(Goal::Key(key)) = self.goal.as_ref().filter(|_| !key_failed) {
            return Some(Ask {
                rows: 0..self.screen().saturating_add(1).saturating_add(page),
                anchor: 0,
                target: Target::Goal(key.clone()),
                again: false,
            });
        }
        // Else an answer could show other rows in the place of those in view.
        if !(key_failed && self.failed_key.is_some()) {
            if let Some(place) = self.place_ask() {
                return Some(place);
            }
        }
        if self.list.is_none() {
            // The count is not known, or that of an older list.
            let Range { start, end } = self.view.drawn;
            let first = self.view.first.clamp(start, end);
            let end = end.max(first.saturating_add(1)).saturating_add(page);
            if self.at_top() {
                return Some(Ask::blank(0..end, 0));
            }
            // `first` can be the last index there is.
            return Some(Ask::blank(start..end, first.min(end - 1)));
        }
        if self.blank_failed || !on_screen {
            let old = self.old_on_screen();
            return old.or(blank).or_else(|| self.old_near_screen());
        }
        blank
    }

    /// Up to a row that needs no reading, from `from` on.
    fn until_loaded(&self, from: u64) -> Range<u64> {
        let end = self.wanted().end;
        from..self.held.first_loaded(from..end).unwrap_or(end)
    }

    /// The start of the last of `rows`, as many as the server sends: it cuts at
    /// the end, and that would leave a gap to the rows that are there.
    fn heeding_limit(&self, rows: &Range<u64>) -> u64 {
        let limit = self.limit.as_ref().filter(|limit| limit.left > 0);
        let most = limit.map_or(u64::MAX, |limit| limit.rows);
        rows.start.max(rows.end.saturating_sub(most))
    }

    /// All rows are to be read again, and one answer may have them all. That also
    /// shows whether a key is there twice.
    fn all_at_once(&self) -> bool {
        self.limit.is_none() && self.held.all_stale()
    }

    /// The blank rows to ask for: the first on the screen, else those beyond
    /// the nearer end of the held range.
    pub(super) fn blank(&self) -> Option<Ask<K>> {
        let (drawn, wanted) = (self.drawn(), self.wanted());
        let held = self.held.range();
        let row = if held.contains(&drawn.start) {
            held.end
        } else {
            drawn.start
        };
        if drawn.contains(&row) {
            // From the first blank row on, so that an answer cut short fills
            // the screen first. But a gap above held rows on the screen has to
            // be closed from below.
            let gap = row < held.start && held.start < drawn.end;
            let start = if gap {
                self.heeding_limit(&(row..held.start))
            } else {
                row
            };
            return Some(Ask::blank(start..self.until_loaded(row).end, start));
        }
        if held.is_empty() {
            return None;
        }
        let before = held.start.checked_sub(1).filter(|&row| row >= wanted.start);
        let after = Some(held.end).filter(|&row| row < wanted.end);
        self.nearer(before, after)
    }

    /// The rows to read again on the screen.
    fn old_on_screen(&self) -> Option<Ask<K>> {
        if self.first_is_stale() {
            let (rows, anchor) = self.around_first();
            return Some(self.again(Ask::blank(rows, anchor)));
        }
        let row = self.held.first_stale(self.drawn())?;
        Some(self.again(Ask::blank(self.until_loaded(row), row)))
    }

    /// The rows to read when the first one in view may have moved and only its
    /// old index can tell the server where it was, and the row to name.
    ///
    /// The row may be above or below that index by now. Of an answer that the
    /// server cuts, what the screen does not need is half before the row and
    /// half after the screen. So the row, or another one of the screen, is found
    /// after a move of less than half an answer and half a screen, either way.
    fn around_first(&self) -> (Range<u64>, u64) {
        let Range { start, end } = self.around();
        if self.at_top() {
            // A glide ends there, maybe before the next answer.
            return (0..end, 0);
        }
        let first = self.view.first;
        let Some(limit) = &self.limit else {
            return (start..end, first);
        };
        // At least one, as the row before the first is laid out too, but never
        // so many that the row itself is cut off.
        let spare = limit.rows.saturating_sub(self.screen()) / 2;
        let before = spare.max(1).min(limit.rows.saturating_sub(1));
        (start.max(first.saturating_sub(before))..end, first)
    }

    /// The rows to read again near the screen.
    fn old_near_screen(&self) -> Option<Ask<K>> {
        let (drawn, wanted) = (self.drawn(), self.wanted());
        let before = self.held.last_stale(wanted.start..drawn.start);
        let after = self.held.first_stale(drawn.end..wanted.end);
        self.nearer(before, after).map(|ask| self.again(ask))
    }

    fn again(&self, ask: Ask<K>) -> Ask<K> {
        let all = self.all_at_once().then(|| self.around());
        Ask {
            rows: all.unwrap_or(ask.rows),
            again: true,
            ..ask
        }
    }

    /// Rows next to the screen, if fewer than a quarter of a page are between:
    /// those of the nearer side.
    fn nearer(&self, before: Option<u64>, after: Option<u64>) -> Option<Ask<K>> {
        let drawn = self.drawn();
        let page = self.page();
        let few = |rows: &u64| rows.saturating_mul(4) < page;
        let above = before
            .map(|row| drawn.start.saturating_sub(row + 1))
            .filter(few);
        let below = after.map(|row| row.saturating_sub(drawn.end)).filter(few);
        match (above, below) {
            (Some(above), below) if below.is_none_or(|below| above < below) => {
                let row = before?;
                let start = self.wanted().start;
                let far = self.held.last_loaded(start..row);
                let rows = far.map_or(start, |row| row + 1)..row + 1;
                Some(Ask::blank(self.heeding_limit(&rows)..rows.end, row))
            }
            (_, Some(_)) => after.map(|row| Ask::blank(self.until_loaded(row), row)),
            _ => None,
        }
    }

    /// Notes how many rows the server sent, and whether it had more of those
    /// asked for.
    pub(super) fn learn_limit(&mut self, sent: u64, cut: bool) {
        match &mut self.limit {
            Some(limit) if cut && sent == limit.rows => {
                limit.trust = (limit.trust * 2).min(Limit::MOST_TRUST);
                limit.left = limit.trust;
            }
            limit if cut => {
                *limit = Some(Limit {
                    rows: sent,
                    trust: 1,
                    left: 1,
                });
            }
            Some(limit) if sent <= limit.rows => limit.left = limit.left.saturating_sub(1),
            limit => *limit = None,
        }
    }
}
