//! What the server tells unasked: which rows may have moved, and new contents.
//! An answer and a change can overtake each other, so what comes during a
//! request counts for its answer too.

use super::{RemoteRows, RequestKind, RowChange, Turn};
use std::collections::HashMap;
use std::hash::Hash;

/// The changes that an answer may not know of.
#[derive(Clone, Debug)]
pub(super) struct News<T, K> {
    /// Changes came since the last request was sent.
    since_request: bool,
    /// The first index from which they moved rows.
    stale_from: Option<u64>,
    /// The rows they brought. `None`: the store holds the new contents.
    rows: HashMap<K, Option<T>>,
    /// The count of the last change, until it is shown or an answer has a
    /// newer one.
    count: Option<u64>,
}

impl<T, K> News<T, K> {
    pub(super) fn none() -> Self {
        Self {
            since_request: false,
            stale_from: None,
            rows: HashMap::new(),
            count: None,
        }
    }

    /// A request goes out: its answer knows all changes that came until now.
    pub(super) fn request_sent(&mut self) {
        self.since_request = false;
        self.stale_from = None;
        self.rows.clear();
    }

    /// The count of an answer was taken.
    pub(super) fn count_taken(&mut self) {
        if !self.since_request {
            self.count = None;
        }
    }
}

impl<T, K: Clone + Eq + Hash> RemoteRows<T, K> {
    /// Takes over a change of the current list.
    pub(super) fn take_change(&mut self, change: RowChange<T, K>) {
        let under_way = matches!(self.turn, Turn::UnderWay { .. });
        if let Some(from) = change.stale_from {
            self.held.mark_stale(from);
            self.run = None;
            if under_way {
                let old = self.news.stale_from.unwrap_or(from);
                self.news.stale_from = Some(old.min(from));
            }
            // Without `stale_from` nothing moved, so the count is known. One
            // that differs is older than the last answer.
            self.news.since_request |= under_way;
            self.news.count = Some(change.count);
        }
        for (index, key, row) in change.rows {
            let held = self.held.row_mut(&key);
            let later = if let Some(held) = held {
                *held = row;
                None
            } else {
                // Another row is held there, so the list is not as it was
                // read: read it again rather than replace a row in view.
                if self.held.loaded(index) {
                    self.held.mark_stale(index);
                }
                Some(row)
            };
            if under_way {
                self.news.rows.insert(key, later);
            }
        }
        self.show_count();
    }

    /// Lays the rows that came during the request over those of its answer,
    /// which begin at `first`.
    pub(super) fn lay_over(&mut self, first: u64, rows: &mut [(K, T)]) {
        if self.news.rows.is_empty() {
            return;
        }
        for (index, (key, row)) in (first..=u64::MAX).zip(rows) {
            match self.news.rows.remove(key) {
                Some(Some(new)) => *row = new,
                Some(None) => match self.held.row_mut(key) {
                    Some(held) => std::mem::swap(held, row),
                    // The new contents were dropped with their place.
                    None => {
                        let from = self.news.stale_from.unwrap_or(index);
                        self.news.stale_from = Some(from.min(index));
                    }
                },
                None => {}
            }
        }
    }

    /// The answer was dealt with. Rows that moved during the request are to be
    /// read once more, as the answer may be from before.
    pub(super) fn apply_news(&mut self) {
        if let Some(from) = self.news.stale_from.take() {
            self.held.mark_stale(from);
        }
        self.news.since_request = false;
        self.show_count();
    }

    /// Takes the count of the last change, unless rows on the screen wait to be
    /// read again: then it comes with their answer, so that nothing moves
    /// before.
    pub(super) fn show_count(&mut self) {
        let opens = matches!(
            self.turn,
            Turn::UnderWay {
                kind: RequestKind::Open,
                ..
            }
        );
        let waits = opens || self.count.is_none() || self.held.first_stale(self.drawn()).is_some();
        if let Some(count) = self.news.count.filter(|_| !waits) {
            // The answer under way may still have the count from before.
            if !self.news.since_request {
                self.news.count = None;
            }
            if self.count != Some(count) {
                self.set_count(count, false);
            }
        }
    }
}
