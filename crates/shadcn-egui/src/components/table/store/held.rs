//! The rows a store holds: one contiguous range, and the row that has the
//! focus. Each key is held once, and its place is known.

use super::{clip, to_usize};
use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::ops::Range;

/// A place in the held range.
#[derive(Clone, Debug)]
enum Slot<T, K> {
    Row(K, T),
    /// Not read yet: only while an answer is stored.
    Missing,
    /// Its key came with another index: to be read again.
    Moved,
    /// The server has its key at another index too, where the row is held.
    /// Asking again would bring the same, so it counts as loaded.
    Double,
}

impl<T, K> Slot<T, K> {
    fn loaded(&self) -> bool {
        matches!(self, Self::Row(..) | Self::Double)
    }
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
    slots: VecDeque<Slot<T, K>>,
    /// The index of each row in `slots`.
    places: HashMap<K, u64>,
    /// The key of the row that has the focus.
    focus: Option<K>,
    focused: Option<Focused<T, K>>,
}

impl<T, K: Clone + Eq + Hash> Held<T, K> {
    pub(super) fn new() -> Self {
        Self {
            start: 0,
            slots: VecDeque::new(),
            places: HashMap::new(),
            focus: None,
            focused: None,
        }
    }

    pub(super) fn clear(&mut self) {
        self.start = 0;
        self.slots.clear();
        self.places.clear();
        self.focused = None;
    }

    pub(super) fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub(super) fn range(&self) -> Range<u64> {
        self.start..self.start + self.slots.len() as u64
    }

    fn slot(&self, index: u64) -> Option<&Slot<T, K>> {
        self.slots.get(to_usize(index.checked_sub(self.start)?))
    }

    /// Whether there is no use in asking for this row.
    pub(super) fn loaded(&self, index: u64) -> bool {
        self.slot(index).is_some_and(Slot::loaded)
    }

    pub(super) fn loaded_rows(&self) -> usize {
        self.slots.iter().filter(|slot| slot.loaded()).count()
    }

    /// The row at `index`, also the focused one out of the range.
    pub(super) fn get(&self, index: u64) -> Option<(&K, &T)> {
        if let Some(Slot::Row(key, row)) = self.slot(index) {
            return Some((key, row));
        }
        let focused = self.focused.as_ref().filter(|f| f.index == index);
        focused.map(|f| (&f.key, &f.row))
    }

    /// The index of a row in the range.
    pub(super) fn place(&self, key: &K) -> Option<u64> {
        self.places.get(key).copied()
    }

    pub(super) fn row_mut(&mut self, key: &K) -> Option<&mut T> {
        if let Some(focused) = self.focused.as_mut().filter(|f| f.key == *key) {
            return Some(&mut focused.row);
        }
        let at = to_usize(self.places.get(key)? - self.start);
        match self.slots.get_mut(at) {
            Some(Slot::Row(_, row)) => Some(row),
            _ => None,
        }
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
        self.focus = key;
    }

    /// Drops the rows from `index` on.
    pub(super) fn cut(&mut self, index: u64) {
        while self.range().end > index && !self.slots.is_empty() {
            let last = self.range().end - 1;
            let slot = self.slots.pop_back();
            self.release(last, slot);
        }
    }

    /// Drops the rows not worth holding.
    pub(super) fn trim(&mut self, wanted: Range<u64>) {
        self.cut(wanted.end);
        while self.start < wanted.start && !self.slots.is_empty() {
            let slot = self.slots.pop_front();
            self.release(self.start, slot);
            self.start += 1;
        }
    }

    /// A row left the held range; the one that has the focus is kept.
    fn release(&mut self, index: u64, slot: Option<Slot<T, K>>) {
        let Some(Slot::Row(key, row)) = slot else {
            return;
        };
        self.places.remove(&key);
        if self.focus.as_ref() == Some(&key) {
            self.focused = Some(Focused { index, key, row });
        }
    }

    /// Stores the rows of an answer, which are at `new` and begin at `first`, as
    /// far as they are worth it. Whether they brought a row that was missing
    /// on the screen or next to the held ones.
    pub(super) fn store(
        &mut self,
        first: u64,
        rows: Vec<(K, T)>,
        new: Range<u64>,
        wanted: Range<u64>,
        drawn: Range<u64>,
    ) -> bool {
        self.trim(wanted.clone());
        let new = clip(new, wanted);
        let held = self.range();
        let mut takes = !new.is_empty();
        let mut joins = false;
        if takes && !self.slots.is_empty() {
            joins = new.start <= held.end && held.start <= new.end;
            if !joins {
                // Two ranges and room for one: that with more of the screen.
                let here = clip(new.clone(), drawn.clone());
                let there = clip(held, drawn.clone()).filter(|&row| self.loaded(row));
                takes = here.end - here.start > there.count() as u64;
                if takes {
                    self.cut(0);
                }
            }
        }
        if !takes {
            for (index, (key, row)) in (first..=u64::MAX).zip(rows) {
                self.refresh_focused(index, key, row);
            }
            return false;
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
        for (index, (key, row)) in (first..=u64::MAX).zip(rows) {
            if !new.contains(&index) {
                self.refresh_focused(index, key, row);
                continue;
            }
            if !self.loaded(index) {
                filled.push(index);
            }
            self.put(index, key, row, new.clone());
        }
        // A key that came twice may have emptied its first place again.
        (filled.into_iter()).any(|row| self.loaded(row) && (joins || drawn.contains(&row)))
    }

    /// New contents for the focused row, from rows that are not held.
    fn refresh_focused(&mut self, index: u64, key: K, row: T) {
        if self.focused.as_ref().is_some_and(|f| f.key == key) {
            self.focused = Some(Focused { index, key, row });
        }
    }

    /// Puts a row at a held index. A key is held once: at its new index.
    /// `answer` is where the rows are that came with this one.
    pub(super) fn put(&mut self, index: u64, key: K, row: T, answer: Range<u64>) {
        let at = |index: u64| to_usize(index - self.start);
        let here = at(index);
        if let Some(&old) = self.places.get(&key).filter(|&&old| old != index) {
            // This place was read again as its key had moved, and now the key
            // is back: the server has it twice. Without this the two places
            // would take it from each other for ever.
            let twice = answer.contains(&old) || matches!(self.slots[here], Slot::Moved);
            let old = at(old);
            self.slots[old] = if twice { Slot::Double } else { Slot::Moved };
        }
        self.places.remove(&key);
        let before = std::mem::replace(&mut self.slots[here], Slot::Missing);
        // The row before with the same key was found by its place only.
        if !matches!(&before, Slot::Row(old, _) if *old == key) {
            self.release(index, Some(before));
        }
        if self.focused.as_ref().is_some_and(|f| f.key == key) {
            self.focused = None;
        }
        self.places.insert(key.clone(), index);
        self.slots[here] = Slot::Row(key, row);
    }
}
