//! The rows a store holds: one contiguous range, and the row that has the
//! focus. Each row is held once, by its key. When it comes at a new index, the
//! old place is stale and shows it too, until that place is read again.

use super::{clip, overlap, to_usize};
use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::ops::Range;

/// A place in the held range. A stale one is shown until it is read again,
/// as the list may have changed since.
#[derive(Clone, Debug)]
enum Slot<K> {
    /// The place of a row in `Held::rows`.
    /// `gone`: the server did not find its key when asked for it by key.
    Row { key: K, stale: bool, gone: bool },
    /// One answer had its key twice, and the row is held at the later index.
    /// Asking again would bring the same.
    Double { stale: bool },
    /// Only while an answer is stored.
    Missing,
}

impl<K> Slot<K> {
    /// Whether there is no use in asking for this place.
    fn loaded(&self) -> bool {
        matches!(
            self,
            Self::Row { stale: false, .. } | Self::Double { stale: false }
        )
    }

    fn mark_stale(&mut self) {
        match self {
            Self::Row { stale, .. } | Self::Double { stale } => *stale = true,
            Self::Missing => {}
        }
    }
}

/// A row, and where it is.
#[derive(Clone, Debug)]
struct Known<T> {
    row: T,
    /// Its newest index, which may be out of the held range by now.
    at: u64,
    /// The slots that show it.
    slots: usize,
}

/// What the rows of an answer did to the held ones.
pub(super) struct Stored {
    /// They brought a row that was missing on the screen or next to the held
    /// ones.
    pub(super) useful: bool,
    /// A key of theirs was held at an index they do not have. So the list
    /// changed, and all held rows are to be read again.
    pub(super) list_changed: bool,
}

/// The row that has the focus, while it is out of the held range.
#[derive(Clone, Debug)]
struct Focused<T, K> {
    index: u64,
    key: K,
    row: T,
}

/// The held rows.
#[derive(Clone, Debug)]
pub(super) struct Held<T, K> {
    /// The index of the first slot.
    start: u64,
    slots: VecDeque<Slot<K>>,
    /// The rows of `slots`, each once: an old place shows the newest contents.
    rows: HashMap<K, Known<T>>,
    /// The key of the row that has the focus.
    focus: Option<K>,
    focused: Option<Focused<T, K>>,
    /// That row is not at the last index known: an answer had another there, or
    /// the list ends before it.
    focus_lost: bool,
}

impl<T, K: Clone + Eq + Hash> Held<T, K> {
    pub(super) fn new() -> Self {
        Self {
            start: 0,
            slots: VecDeque::new(),
            rows: HashMap::new(),
            focus: None,
            focused: None,
            focus_lost: false,
        }
    }

    pub(super) fn clear(&mut self) {
        self.start = 0;
        self.slots.clear();
        self.rows.clear();
        self.focused = None;
    }

    pub(super) fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub(super) fn range(&self) -> Range<u64> {
        self.start..self.start + self.slots.len() as u64
    }

    fn slot(&self, index: u64) -> Option<&Slot<K>> {
        self.slots.get(to_usize(index.checked_sub(self.start)?))
    }

    pub(super) fn loaded(&self, index: u64) -> bool {
        self.slot(index).is_some_and(Slot::loaded)
    }

    /// Whether there are rows, and none of them is loaded.
    pub(super) fn all_stale(&self) -> bool {
        !self.is_empty() && !self.slots.iter().any(Slot::loaded)
    }

    /// The rows held at `rows`: index, key, and whether the server no longer
    /// has the key.
    pub(super) fn shown(&self, rows: Range<u64>) -> impl Iterator<Item = (u64, &K, bool)> {
        clip(rows, self.range()).filter_map(|index| match self.slot(index)? {
            Slot::Row { key, gone, .. } => Some((index, key, *gone)),
            _ => None,
        })
    }

    /// The server did not find the row at `index` by its key.
    pub(super) fn mark_gone(&mut self, index: u64) {
        let slot = index.checked_sub(self.start).map(to_usize);
        if let Some(Slot::Row { gone, .. }) = slot.and_then(|at| self.slots.get_mut(at)) {
            *gone = true;
        }
    }

    /// The first held row of `rows` that is to be read again.
    pub(super) fn first_stale(&self, rows: Range<u64>) -> Option<u64> {
        clip(rows, self.range()).find(|&row| !self.loaded(row))
    }

    /// The last held row of `rows` that is to be read again.
    pub(super) fn last_stale(&self, rows: Range<u64>) -> Option<u64> {
        clip(rows, self.range())
            .rev()
            .find(|&row| !self.loaded(row))
    }

    /// The first loaded row of `rows`.
    pub(super) fn first_loaded(&self, rows: Range<u64>) -> Option<u64> {
        clip(rows, self.range()).find(|&row| self.loaded(row))
    }

    /// The last loaded row of `rows`.
    pub(super) fn last_loaded(&self, rows: Range<u64>) -> Option<u64> {
        clip(rows, self.range()).rev().find(|&row| self.loaded(row))
    }

    pub(super) fn loaded_rows(&self) -> usize {
        self.slots.iter().filter(|slot| slot.loaded()).count()
    }

    /// The row at `index`, also the focused one out of the range.
    pub(super) fn get(&self, index: u64) -> Option<(&K, &T)> {
        if let Some(Slot::Row { key, .. }) = self.slot(index) {
            return self.rows.get(key).map(|known| (key, &known.row));
        }
        let focused = (self.focused.as_ref()).filter(|f| f.index == index && !self.focus_lost);
        focused.map(|f| (&f.key, &f.row))
    }

    /// The newest index of a row, if it is in the range.
    pub(super) fn place(&self, key: &K) -> Option<u64> {
        let at = self.rows.get(key)?.at;
        matches!(self.slot(at)?, Slot::Row { key: own, .. } if own == key).then_some(at)
    }

    /// Whether `index` is an old place of a row that is at its newest one too,
    /// and whether the row has more than one place.
    pub(super) fn places(&self, index: u64, key: &K) -> (bool, bool) {
        let old = self.place(key).is_some_and(|newest| newest != index);
        (old, self.rows.get(key).is_some_and(|known| known.slots > 1))
    }

    /// The row that has the focus: its index, or its last known one when it is
    /// out of the range.
    pub(super) fn focused_row(&self) -> Option<(u64, &K, &T)> {
        if let Some(focused) = &self.focused {
            return Some((focused.index, &focused.key, &focused.row));
        }
        let (key, known) = self.rows.get_key_value(self.focus.as_ref()?)?;
        Some((known.at, key, &known.row))
    }

    pub(super) fn row_mut(&mut self, key: &K) -> Option<&mut T> {
        if let Some(focused) = self.focused.as_mut().filter(|f| f.key == *key) {
            return Some(&mut focused.row);
        }
        self.rows.get_mut(key).map(|known| &mut known.row)
    }

    /// The row with this key has the focus: it is kept also out of the range.
    pub(super) fn focus_on(&mut self, key: Option<K>) {
        if self
            .focused
            .as_ref()
            .is_some_and(|f| key.as_ref() != Some(&f.key))
        {
            self.focused = None;
        }
        self.focus_lost &= self.focus == key;
        self.focus = key;
    }

    /// Drops the rows from `index` on.
    pub(super) fn cut(&mut self, index: u64) {
        while self.range().end > index && !self.slots.is_empty() {
            let slot = self.slots.pop_back();
            self.release(slot);
        }
    }

    /// Drops the rows not worth holding.
    pub(super) fn trim(&mut self, wanted: Range<u64>) {
        self.cut(wanted.end);
        while self.start < wanted.start && !self.slots.is_empty() {
            let slot = self.slots.pop_front();
            self.release(slot);
            self.start += 1;
        }
    }

    /// Has the rows from `index` on read again.
    pub(super) fn mark_stale(&mut self, index: u64) {
        let from = to_usize(index.saturating_sub(self.start)).min(self.slots.len());
        self.slots.range_mut(from..).for_each(Slot::mark_stale);
    }

    /// All rows have moved by `by`, as one of them did. The others are to be
    /// read again.
    pub(super) fn shift(&mut self, by: i64) {
        let lost = by.unsigned_abs().saturating_sub(self.start);
        if by < 0 && lost > 0 {
            // Those that would be before the list's first row.
            for _ in 0..lost.min(self.slots.len() as u64) {
                let slot = self.slots.pop_front();
                self.release(slot);
            }
            self.start += lost;
        }
        let end = u64::MAX - self.slots.len() as u64;
        self.start = self.start.saturating_add_signed(by).min(end);
        let known = self.rows.values_mut().map(|known| &mut known.at);
        for at in known.chain(self.focused.as_mut().map(|f| &mut f.index)) {
            *at = at.saturating_add_signed(by);
        }
        self.mark_stale(0);
    }

    /// The list has `count` rows. The focused row stays in it, as nobody
    /// knows where it went.
    pub(super) fn end_at(&mut self, count: u64) {
        self.cut(count);
        if let Some(focused) = &mut self.focused {
            self.focus_lost |= focused.index >= count;
            focused.index = focused.index.min(count.saturating_sub(1));
        }
    }

    /// A slot is gone, and with the last one of its row the row; the one that
    /// has the focus is kept.
    fn release(&mut self, slot: Option<Slot<K>>) {
        let Some(Slot::Row { key, .. }) = slot else {
            return;
        };
        if let Some(known) = self.rows.get_mut(&key).filter(|known| known.slots > 1) {
            known.slots -= 1;
            return;
        }
        let known = self.rows.remove(&key);
        if let Some(known) = known.filter(|_| self.focus.as_ref() == Some(&key)) {
            self.focused = Some(Focused {
                index: known.at,
                key,
                row: known.row,
            });
        }
    }

    /// Stores the rows of an answer, which are at `new` and begin at `first`, as
    /// far as they are worth it.
    pub(super) fn store(
        &mut self,
        first: u64,
        rows: Vec<(K, T)>,
        new: Range<u64>,
        wanted: Range<u64>,
        drawn: Range<u64>,
    ) -> Stored {
        if let Some((at, key, _)) = self.focused_row() {
            let there = rows.iter().any(|row| row.0 == *key);
            let answer = first..first.saturating_add(rows.len() as u64);
            if there || answer.contains(&at) {
                self.focus_lost = !there;
            }
        }
        self.trim(wanted.clone());
        let new = clip(new, wanted);
        let held = self.range();
        let mut takes = !new.is_empty();
        let mut joins = false;
        if takes && !self.slots.is_empty() {
            joins = new.start <= held.end && held.start <= new.end;
            if !joins {
                // Two ranges and room for one. Rows on the screen stay.
                takes = !overlap(&held, &drawn) && overlap(&new, &drawn);
                if takes {
                    self.cut(0);
                }
            }
        }
        if !takes {
            for (index, (key, row)) in (first..=u64::MAX).zip(rows) {
                self.refresh_focused(index, key, row);
            }
            return Stored {
                useful: false,
                list_changed: false,
            };
        }
        if self.slots.is_empty() {
            self.start = new.start;
        }
        while self.start > new.start {
            self.start -= 1;
            self.slots.push_front(Slot::Missing);
        }
        while self.range().end < new.end {
            self.slots.push_back(Slot::Missing);
        }
        let mut filled = Vec::new();
        let mut list_changed = false;
        for (index, (key, row)) in (first..=u64::MAX).zip(rows) {
            if !new.contains(&index) {
                self.refresh_focused(index, key, row);
                continue;
            }
            if !self.loaded(index) {
                filled.push(index);
            }
            list_changed |= self.put(index, key, row, new.clone());
        }
        // A key that came twice may have emptied its first place again.
        let useful =
            (filled.into_iter()).any(|row| self.loaded(row) && (joins || drawn.contains(&row)));
        if list_changed {
            // Those of this answer too: where the server has the key at two
            // places, only an answer with both can tell.
            self.mark_stale(0);
        }
        Stored {
            useful,
            list_changed,
        }
    }

    /// New contents for the focused row, from rows that are not held.
    fn refresh_focused(&mut self, index: u64, key: K, row: T) {
        if self.focused.as_ref().is_some_and(|f| f.key == key) {
            self.focused = Some(Focused { index, key, row });
        }
    }

    /// Puts a row at a held index. `answer` is where the rows are that came with
    /// this one. Whether the key shows that the list changed: it was loaded at
    /// an index outside.
    pub(super) fn put(&mut self, index: u64, key: K, row: T, answer: Range<u64>) -> bool {
        let at = |index: u64| to_usize(index - self.start);
        let here = at(index);
        let mut list_changed = false;
        if let Some(old) = self.place(&key).filter(|&old| old != index) {
            let place = &mut self.slots[at(old)];
            if answer.contains(&old) {
                let before = std::mem::replace(place, Slot::Double { stale: false });
                self.release(Some(before));
            } else {
                list_changed = place.loaded();
                place.mark_stale();
            }
        }
        let before = std::mem::replace(&mut self.slots[here], Slot::Missing);
        self.release(Some(before));
        if self.focused.as_ref().is_some_and(|f| f.key == key) {
            self.focused = None;
        }
        self.focus_lost &= self.focus.as_ref() != Some(&key);
        let slots = self.rows.get(&key).map_or(0, |known| known.slots) + 1;
        let known = Known {
            row,
            at: index,
            slots,
        };
        self.rows.insert(key.clone(), known);
        self.slots[here] = Slot::Row {
            key,
            stale: false,
            gone: false,
        };
        list_changed
    }
}
