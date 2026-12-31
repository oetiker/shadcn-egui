//! Which columns a table shows, and in which order.

use super::columns::Column;

/// The order and the hidden columns of a [`Table`](super::Table), by
/// [`Column::id`]. The app owns it and gives it to
/// [`Table::view`](super::Table::view); to save it, read [`TableView::order`]
/// and [`TableView::hidden`], and set them again.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use shadcn_egui::components::table::{Column, Table, TableView};
///
/// // In the app's state: Amount stands first, and Status is hidden.
/// let mut view = TableView::new();
/// view.set_order(["amount", "invoice"]);
/// view.set_hidden("status", true);
///
/// Table::new()
///     .columns([
///         Column::auto().id("invoice").hideable(false),
///         Column::auto().id("status"),
///         Column::auto().id("amount").align(egui::Align::Max),
///     ])
///     .view(&mut view)
///     .show(ui, |t| {
///         // The rows are drawn as without a view.
///         t.row().show(|r| {
///             r.text("INV001");
///             r.text("Paid");
///             r.text("$250.00");
///         });
///     });
/// # });
/// ```
///
/// A saved view may be older than the app. Ids no column has are ignored. A
/// column the order does not name stands after the one declared before it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableView {
    order: Vec<String>,
    hidden: Vec<String>,
}

/// Checks that a view can tell the `columns` apart.
pub(super) fn check_ids(columns: &[Column]) {
    debug_assert!(
        (columns.iter().enumerate())
            .all(|(i, c)| c.key().is_some()
                && columns[..i].iter().all(|other| other.key() != c.key())),
        "a `TableView` needs a `Column::id` of its own on every column"
    );
}

impl TableView {
    /// All columns, in the order they are declared.
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// The ids of the columns from left to right, hidden ones included; empty
    /// for the declared order. It holds what was set, so it can lack columns
    /// and name some the table does not have.
    #[inline]
    pub fn order(&self) -> &[String] {
        &self.order
    }

    /// The ids of the hidden columns, in no special order.
    #[inline]
    pub fn hidden(&self) -> &[String] {
        &self.hidden
    }

    /// Sets the order of the columns, from left to right. A
    /// [`Column::movable(false)`](Column::movable) column keeps its declared
    /// place.
    pub fn set_order(&mut self, ids: impl IntoIterator<Item = impl Into<String>>) {
        self.order = ids.into_iter().map(Into::into).collect();
    }

    /// Hides or shows the column `id`. A
    /// [`Column::hideable(false)`](Column::hideable) column shows in any case.
    pub fn set_hidden(&mut self, id: &str, hidden: bool) {
        if !hidden {
            self.hidden.retain(|other| other != id);
        } else if !self.is_hidden(id) {
            self.hidden.push(id.to_owned());
        }
    }

    /// Whether the column `id` is set to hidden.
    pub fn is_hidden(&self, id: &str) -> bool {
        self.hidden.iter().any(|other| other == id)
    }

    /// Moves the column `id` to the place `to` among the visible `columns`,
    /// counted without it; past the end means last. The others keep their
    /// order, hidden ones included: one that followed the moved column stays
    /// where it was. A column that is not movable keeps its
    /// place, also when `to` is that place. Tells whether the view changed.
    pub(crate) fn move_column(&mut self, columns: &[Column], id: &str, to: usize) -> bool {
        let Some(moved) = columns.iter().position(|c| c.key() == Some(id)) else {
            return false;
        };
        if !columns[moved].is_movable() {
            return false;
        }
        let mut all = self.full_order(columns);
        all.retain(|&c| c != moved);
        let mut shown = self.screen_order(columns);
        let before = shown.clone();
        shown.retain(|&c| c != moved);
        let place = |column: usize| all.iter().position(|&c| c == column);
        let at = match shown.get(to) {
            Some(&next) => place(next),
            None => shown.last().and_then(|&last| place(last)).map(|at| at + 1),
        };
        all.insert(at.unwrap_or(0), moved);
        let ids = all.iter().filter_map(|&c| columns[c].key());
        let new = Self {
            order: ids.map(str::to_owned).collect(),
            hidden: self.hidden.clone(),
        };
        let changed = new.screen_order(columns) != before;
        if changed {
            *self = new;
        }
        changed
    }

    /// The gaps between the visible `columns`, counted from the left edge, where
    /// the column `moved` lands if it is dropped there: it then stands beside a
    /// column that is beside the gap now. A gap that a fixed column keeps it out
    /// of is none. The gaps on both sides of it are: it stays.
    pub(super) fn gaps(&self, columns: &[Column], moved: usize) -> Vec<usize> {
        let order = self.screen_order(columns);
        let at = order.iter().position(|&c| c == moved);
        let Some((at, id)) = at.zip(columns[moved].key()) else {
            return Vec::new();
        };
        let lands = |&gap: &usize| {
            let mut view = self.clone();
            view.move_column(columns, id, gap - usize::from(gap > at));
            let new = view.screen_order(columns);
            let now = new.iter().position(|&c| c == moved).unwrap_or(at);
            let left = order[..gap].iter().rfind(|&&c| c != moved);
            let right = order[gap..].iter().find(|&&c| c != moved);
            new[..now].last() == left || new.get(now + 1) == right
        };
        (0..=order.len()).filter(lands).collect()
    }

    /// The place, as [`TableView::move_column`] counts, that brings the visible
    /// column `c` to the other side of its visible neighbour, the left one or
    /// the one on its `right`. `None` at the end and next to a fixed column.
    pub(super) fn step(&self, columns: &[Column], c: usize, right: bool) -> Option<usize> {
        let order = self.screen_order(columns);
        let at = order.iter().position(|&other| other == c)?;
        let to = if right { at + 1 } else { at.checked_sub(1)? };
        let neighbour = &columns[*order.get(to)?];
        (columns[c].is_movable() && neighbour.is_movable()).then_some(to)
    }

    /// The visible ones of `columns` from left to right, as indices.
    pub(crate) fn screen_order(&self, columns: &[Column]) -> Vec<usize> {
        let mut order = self.full_order(columns);
        order.retain(|&c| {
            let column = &columns[c];
            !column.is_hideable() || !column.key().is_some_and(|id| self.is_hidden(id))
        });
        order
    }

    /// All `columns` from left to right, hidden ones included.
    pub(super) fn full_order(&self, columns: &[Column]) -> Vec<usize> {
        // The movable ones first; the fixed ones then push in between.
        let mut order = Vec::with_capacity(columns.len());
        for id in &self.order {
            let known = columns.iter().position(|c| c.key() == Some(id));
            let known = known.filter(|&c| columns[c].is_movable());
            order.extend(known.filter(|c| !order.contains(c)));
        }
        let mut fixed = 0;
        for (c, column) in columns.iter().enumerate() {
            if !column.is_movable() {
                fixed += 1;
            } else if !order.contains(&c) {
                let left = c.checked_sub(1);
                let after = left.and_then(|left| order.iter().position(|&other| other == left));
                // After a fixed column, whose place is known.
                let at = after.map_or(c - fixed, |at| at + 1);
                order.insert(at.min(order.len()), c);
            }
        }
        for (c, column) in columns.iter().enumerate() {
            if !column.is_movable() {
                order.insert(c, c);
            }
        }
        order
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Columns of these ids; `!` in front means not hideable, `=` not movable.
    fn columns(ids: &[&str]) -> Vec<Column> {
        let column = |id: &&str| {
            Column::auto()
                .id(id.trim_start_matches(['!', '=']))
                .hideable(!id.starts_with('!'))
                .movable(!id.starts_with('='))
        };
        ids.iter().map(column).collect()
    }

    fn view(order: &[&str], hidden: &[&str]) -> TableView {
        let mut view = TableView::new();
        view.set_order(order.iter().copied());
        for id in hidden {
            view.set_hidden(id, true);
        }
        view
    }

    fn shown(view: &TableView, columns: &[Column]) -> String {
        let order = view.screen_order(columns);
        order.iter().filter_map(|&c| columns[c].key()).collect()
    }

    #[test]
    fn an_empty_view_is_the_declared_order() {
        let c = columns(&["a", "=b", "c"]);
        assert_eq!(TableView::new().screen_order(&c), [0, 1, 2]);
        assert!(TableView::new().screen_order(&[]).is_empty());
        // Without ids too: a release build goes on.
        let c = [Column::auto(), Column::auto()];
        assert_eq!(view(&["a"], &["b"]).screen_order(&c), [0, 1]);
    }

    #[test]
    fn unknown_and_repeated_ids_are_ignored() {
        let c = columns(&["a", "b", "c"]);
        let v = view(&["x", "c", "a", "c", "y", "b"], &["z"]);
        assert_eq!(shown(&v, &c), "cab");
    }

    #[test]
    fn a_new_column_stands_after_its_left_neighbour() {
        let c = columns(&["a", "b", "c", "d"]);
        assert_eq!(shown(&view(&["c", "b", "a"], &[]), &c), "cdba");
        // The first one has none, and two new ones stay together.
        assert_eq!(shown(&view(&["d", "c"], &[]), &c), "abdc");
        // The neighbour is hidden, or fixed.
        assert_eq!(shown(&view(&["c", "b", "a"], &["c"]), &c), "dba");
        let c = columns(&["a", "=b", "c", "d"]);
        assert_eq!(shown(&view(&["d", "a"], &[]), &c), "dbca");
        let c = columns(&["=a", "b", "c"]);
        assert_eq!(shown(&view(&["c"], &[]), &c), "abc");
    }

    #[test]
    fn a_column_that_is_not_hideable_shows_in_an_old_view() {
        let c = columns(&["!a", "b", "c"]);
        let v = view(&["c", "a", "b"], &["a", "b"]);
        assert_eq!(shown(&v, &c), "ca");
        assert!(v.is_hidden("a"));
    }

    #[test]
    fn a_column_that_is_not_movable_keeps_its_place() {
        let c = columns(&["=a", "b", "=c", "d"]);
        assert_eq!(shown(&view(&["d", "c", "b", "a"], &[]), &c), "adcb");
        assert_eq!(shown(&view(&["d", "b"], &["d"]), &c), "acb");
        let c = columns(&["a", "b", "=c"]);
        assert_eq!(shown(&view(&["c", "b", "a"], &[]), &c), "bac");
    }

    #[test]
    fn hidden_and_order_are_what_was_set() {
        let mut v = view(&["b", "a"], &["b", "b", "x"]);
        assert_eq!(v.order(), ["b", "a"]);
        assert_eq!(v.hidden(), ["b", "x"]);
        v.set_hidden("b", false);
        assert!(!v.is_hidden("b") && v.is_hidden("x"));
    }

    #[test]
    fn move_column_goes_to_a_visible_place() {
        let c = columns(&["a", "b", "c", "d"]);
        let moved = |hidden: &[&str], id: &str, to: usize| {
            let mut v = view(&[], hidden);
            v.move_column(&c, id, to);
            shown(&v, &c)
        };
        assert_eq!(moved(&[], "d", 0), "dabc");
        assert_eq!(moved(&[], "a", 2), "bcad");
        assert_eq!(moved(&[], "a", 9), "bcda");
        assert_eq!(moved(&["b"], "d", 1), "adc");
        assert_eq!(moved(&["d"], "a", 2), "bca");
        // A hidden column comes back beside the one it followed.
        let mut v = view(&[], &["b"]);
        v.move_column(&c, "d", 0);
        v.set_hidden("b", false);
        assert_eq!(shown(&v, &c), "dabc");
    }

    /// Dropped in one of its gaps, a column stands there; the others, beside a
    /// fixed column, would put it elsewhere.
    #[test]
    fn gaps_are_where_a_column_lands() {
        let gaps = |ids: &[&str], hidden: &[&str], moved: usize| {
            view(&[], hidden).gaps(&columns(ids), moved)
        };
        assert_eq!(gaps(&["a", "b", "c"], &[], 0), [0, 1, 2, 3]);
        // A fixed column at the start or the end keeps its place.
        assert_eq!(gaps(&["=a", "b", "c"], &[], 2), [1, 2, 3]);
        assert_eq!(gaps(&["a", "b", "=c"], &[], 0), [0, 1, 2]);
        // In the middle: `a` changes places with `c`, over `b`.
        assert_eq!(gaps(&["a", "=b", "c", "d"], &[], 0), [0, 1, 3, 4]);
        assert_eq!(gaps(&["a", "=b", "c"], &[], 2), [0, 2, 3]);
        assert_eq!(gaps(&["a", "b", "c"], &["b"], 0), [0, 1, 2]);
        assert_eq!(gaps(&["a", "b", "c"], &["b"], 1), [0; 0]);
    }

    /// A step brings a visible column past its visible neighbour and changes
    /// nothing else, whatever is hidden or fixed.
    #[test]
    fn steps_swap_visible_neighbours() {
        let ids = ["a", "b", "c", "d", "e"];
        // Each column is plain, hidden, fixed, or both.
        for kinds in 0..4_usize.pow(5) {
            let kind = |c: usize| kinds / 4_usize.pow(c as u32) % 4;
            let columns: Vec<Column> = (0..5)
                .map(|c| Column::auto().id(ids[c]).movable(kind(c) < 2))
                .collect();
            let mut view = view(&["d", "a", "e", "c", "b"], &[]);
            for (c, id) in ids.iter().enumerate() {
                view.set_hidden(id, kind(c) % 2 == 1);
            }
            let order = view.screen_order(&columns);
            for (at, &c) in order.iter().enumerate() {
                for right in [false, true] {
                    let other = if right { at + 1 } else { at.wrapping_sub(1) };
                    let fixed = |at: usize| order.get(at).is_none_or(|&c| kind(c) >= 2);
                    let step = view.step(&columns, c, right);
                    assert_eq!(step.is_none(), fixed(at) || fixed(other), "{kinds} {c}");
                    let Some(to) = step else { continue };
                    let mut moved = view.clone();
                    moved.move_column(&columns, ids[c], to);
                    let mut swapped = order.clone();
                    swapped.swap(at, other);
                    assert_eq!(moved.screen_order(&columns), swapped, "{kinds} {c} {right}");
                }
            }
        }
    }

    #[test]
    fn move_column_without_effect_changes_nothing() {
        let c = columns(&["a", "=b", "c"]);
        for (id, to) in [("a", 0), ("b", 0), ("x", 1), ("c", 7)] {
            let mut v = TableView::new();
            v.move_column(&c, id, to);
            assert_eq!(v, TableView::new(), "{id} to {to}");
        }
        // Over a fixed one, which stays.
        let mut v = TableView::new();
        v.move_column(&c, "c", 0);
        assert_eq!(shown(&v, &c), "cba");
    }
}
