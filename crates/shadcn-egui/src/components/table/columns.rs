//! A table's columns and their widths: the browser's automatic table
//! layout, without a `Ui`.

use egui::Align;
use std::ops::Range;

/// How a column gets its width.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Width {
    Auto,
    Exact(f32),
    Remainder,
}

/// One column of a [`Table`](super::Table): its width and how its head and
/// its cells are aligned.
///
/// ```
/// use shadcn_egui::components::table::Column;
///
/// let columns = [
///     Column::checkbox(),
///     Column::exact(100.0),
///     Column::auto(),
///     Column::auto().align(egui::Align::Max),
/// ];
/// # let _ = columns;
/// ```
#[derive(Clone, Debug, PartialEq)]
#[must_use = "Give the column to `Table::columns`"]
pub struct Column {
    width: Width,
    checkbox: bool,
    align: Option<Align>,
    id: Option<String>,
    name: Option<String>,
    hideable: bool,
    movable: bool,
}

impl Column {
    #[inline]
    fn new(width: Width) -> Self {
        Self {
            width,
            checkbox: false,
            align: None,
            id: None,
            name: None,
            hideable: true,
            movable: true,
        }
    }

    /// As wide as its widest cell. Room the table has left goes to these
    /// columns in proportion to their widths, unless there is a
    /// [`Column::remainder`].
    #[inline]
    pub fn auto() -> Self {
        Self::new(Width::Auto)
    }

    /// `width` points wide, its cells' padding included (upstream's
    /// `w-[100px]` on a head). Content that is wider runs over its edge;
    /// the browser would widen the column.
    #[inline]
    pub fn exact(width: f32) -> Self {
        Self::new(Width::Exact(width))
    }

    /// As wide as its widest cell, and it takes the room the other columns
    /// leave. Several of them share it equally.
    #[inline]
    pub fn remainder() -> Self {
        Self::new(Width::Remainder)
    }

    /// A [`Column::auto`] of checkboxes: its cells have no padding on the
    /// right (upstream's `[&:has([role=checkbox])]:pr-0`).
    #[inline]
    pub fn checkbox() -> Self {
        Self {
            checkbox: true,
            ..Self::auto()
        }
    }

    /// Where the head, the cells and the footer cells stand in the column:
    /// `Align::Min` left (the default), `Align::Center`, `Align::Max` right
    /// (upstream's `text-end`). A cell that spans columns takes the first
    /// one's. A widget that fills its room (a `Progress`, a `Slider`) fills
    /// the cell in all three.
    #[inline]
    pub fn align(mut self, align: Align) -> Self {
        self.align = Some(align);
        self
    }

    /// The column's id: a name that stays the same wherever the column
    /// stands. [`Table::view`](super::Table::view) needs one on every column.
    #[inline]
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// The column's name for people, where it is listed apart from its
    /// head.
    #[inline]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Whether a [`TableView`](super::TableView) can hide the column, as it
    /// can without this call. With `false` the column always shows, also with
    /// a saved view that hides it.
    #[inline]
    pub fn hideable(mut self, yes: bool) -> Self {
        self.hideable = yes;
        self
    }

    /// Whether a [`TableView`](super::TableView) can move the column, as it
    /// can without this call. With `false` the column keeps its declared
    /// place, and the others move around it.
    #[inline]
    pub fn movable(mut self, yes: bool) -> Self {
        self.movable = yes;
        self
    }

    /// The caller's [`Column::id`].
    pub(super) fn key(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// The caller's [`Column::name`].
    pub(super) fn title(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The caller's [`Column::hideable`].
    pub(super) fn is_hideable(&self) -> bool {
        self.hideable
    }

    /// The caller's [`Column::movable`].
    pub(super) fn is_movable(&self) -> bool {
        self.movable
    }

    /// The caller's [`Column::align`].
    pub(super) fn alignment(&self) -> Option<Align> {
        self.align
    }

    /// Whether its cells drop the padding on the right.
    pub(super) fn is_checkbox(&self) -> bool {
        self.checkbox
    }

    /// Whether two declarations name the same columns: as many, with the same
    /// ids, of the same kinds and aligned alike. The number of an exact width is
    /// no measure: it can follow the window's width in each frame.
    pub(super) fn same(new: &[Self], old: &[Self]) -> bool {
        let kind = |column: &Self| std::mem::discriminant(&column.width);
        let same = |(a, b): (&Self, &Self)| {
            a.id == b.id && a.checkbox == b.checkbox && a.align == b.align && kind(a) == kind(b)
        };
        new.len() == old.len() && new.iter().zip(old).all(same)
    }

    /// Whether it is the column `old` was, and what that one measured holds
    /// for it. The cells of an exact column do not tell what they need.
    pub(super) fn measures_as(&self, old: &Self) -> bool {
        self.id == old.id && self.checkbox == old.checkbox && (self.is_exact() || !old.is_exact())
    }

    /// Whether its width does not come from its cells.
    pub(super) fn is_exact(&self) -> bool {
        matches!(self.width, Width::Exact(_))
    }

    /// Its width before room is shared out: `content`, its widest cell
    /// with padding, or its exact width. Never negative or NaN.
    pub(super) fn natural(&self, content: f32) -> f32 {
        match self.width {
            Width::Exact(width) => width,
            Width::Auto | Width::Remainder => content,
        }
        .max(0.0)
    }
}

/// The columns' widths in a table that has `room`, from the widths of
/// their `content` (the widest cell, padding included). Room that is left
/// goes to the remainder columns in equal parts, else to the auto columns
/// in proportion to their content, in equal parts where none has any. With
/// exact columns only it stays empty. Columns that need more than `room`,
/// or have endless room, keep their content widths. A column that is not in
/// `order` is hidden: it has no width and takes no room.
pub(crate) fn widths(columns: &[Column], order: &[usize], content: &[f32], room: f32) -> Vec<f32> {
    let mut widths = vec![0.0; columns.len()];
    for &c in order {
        widths[c] = columns[c].natural(content.get(c).copied().unwrap_or(0.0));
    }
    let left = room - widths.iter().sum::<f32>();
    if !left.is_finite() || left <= 0.0 {
        return widths;
    }
    let taker = if order.iter().any(|&c| columns[c].width == Width::Remainder) {
        Width::Remainder
    } else {
        Width::Auto
    };
    let mut takers: Vec<&mut f32> = widths
        .iter_mut()
        .enumerate()
        .filter(|(c, _)| columns[*c].width == taker && order.contains(c))
        .map(|(_, width)| width)
        .collect();
    let count = takers.len() as f32;
    let sum: f32 = takers.iter().map(|width| **width).sum();
    for width in &mut takers {
        **width += if taker == Width::Auto && sum > 0.0 {
            left * **width / sum
        } else {
            left / count
        };
    }
    widths
}

/// The places on the screen that a cell over the `declared` columns takes:
/// from the first one there on, as many as stand together. `order` holds the
/// visible columns from left to right; `None` when all of them are hidden.
pub(super) fn covered(order: &[usize], declared: Range<usize>) -> Option<Range<usize>> {
    let start = order.iter().position(|c| declared.contains(c))?;
    let together = order[start..].iter().take_while(|c| declared.contains(c));
    Some(start..start + together.count())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The widths of columns that all show, as declared.
    fn widths(columns: &[Column], content: &[f32], room: f32) -> Vec<f32> {
        let order: Vec<usize> = (0..columns.len()).collect();
        super::widths(columns, &order, content, room)
    }

    #[test]
    fn hidden_columns_take_no_room() {
        let columns = [Column::auto(), Column::remainder(), Column::auto()];
        let content = [50.0, 80.0, 100.0];
        assert_eq!(
            super::widths(&columns, &[2, 0], &content, 300.0),
            [100.0, 0.0, 200.0]
        );
        assert_eq!(
            super::widths(&columns, &[1, 0], &content, 300.0),
            [50.0, 250.0, 0.0]
        );
        assert_eq!(super::widths(&columns, &[], &content, 300.0), [0.0; 3]);
    }

    #[test]
    fn a_span_covers_what_stands_together() {
        assert_eq!(covered(&[0, 1, 2], 0..2), Some(0..2));
        assert_eq!(covered(&[2, 1, 0], 0..2), Some(1..3));
        assert_eq!(covered(&[1, 2, 0], 0..2), Some(0..1));
        assert_eq!(covered(&[2, 1], 0..2), Some(1..2));
        assert_eq!(covered(&[2], 0..2), None);
        assert_eq!(covered(&[0, 1], 2..5), None);
    }

    #[test]
    fn room_left_goes_to_auto_in_proportion() {
        let columns = [Column::auto(), Column::auto()];
        assert_eq!(widths(&columns, &[50.0, 100.0], 300.0), [100.0, 200.0]);
        // An exact column takes its part first.
        let columns = [Column::exact(60.0), Column::auto(), Column::checkbox()];
        assert_eq!(
            widths(&columns, &[10.0, 50.0, 10.0], 180.0),
            [60.0, 100.0, 20.0]
        );
    }

    #[test]
    fn remainder_takes_all_that_is_left() {
        let columns = [Column::auto(), Column::remainder()];
        assert_eq!(widths(&columns, &[50.0, 100.0], 300.0), [50.0, 250.0]);
        let columns = [Column::remainder(), Column::auto(), Column::remainder()];
        assert_eq!(
            widths(&columns, &[10.0, 50.0, 40.0], 300.0),
            [110.0, 50.0, 140.0]
        );
    }

    #[test]
    fn exact_keeps_its_width() {
        let columns = [Column::exact(100.0), Column::exact(50.0)];
        assert_eq!(widths(&columns, &[300.0, 0.0], 400.0), [100.0, 50.0]);
        let columns = [Column::exact(-1.0), Column::exact(f32::NAN)];
        assert_eq!(widths(&columns, &[0.0, 0.0], 400.0), [0.0, 0.0]);
    }

    #[test]
    fn wider_than_room_keeps_content_widths() {
        let columns = [Column::auto(), Column::remainder(), Column::exact(80.0)];
        assert_eq!(
            widths(&columns, &[50.0, 100.0, 0.0], 200.0),
            [50.0, 100.0, 80.0]
        );
        assert_eq!(
            widths(&columns, &[50.0, 100.0, 0.0], f32::INFINITY),
            [50.0, 100.0, 80.0]
        );
    }

    #[test]
    fn no_content_no_nan() {
        let columns = [Column::auto(), Column::auto()];
        assert_eq!(widths(&columns, &[0.0, 0.0], 300.0), [150.0, 150.0]);
        // Before the first measure there is no content at all.
        assert_eq!(widths(&columns, &[], 300.0), [150.0, 150.0]);
        assert!(widths(&[], &[], 300.0).is_empty());
    }
}
