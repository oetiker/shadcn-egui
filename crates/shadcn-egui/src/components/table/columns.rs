//! A table's columns and their widths: the browser's automatic table
//! layout, without a `Ui`.

use egui::Align;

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
    /// one's. A widget that fills its cell does so only on the left; in
    /// the other two it has its smallest width.
    #[inline]
    pub fn align(mut self, align: Align) -> Self {
        self.align = Some(align);
        self
    }

    /// The column's id: a name that stays the same wherever the column
    /// stands.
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

    /// The caller's [`Column::align`].
    pub(super) fn alignment(&self) -> Option<Align> {
        self.align
    }

    /// Whether its cells drop the padding on the right.
    pub(super) fn is_checkbox(&self) -> bool {
        self.checkbox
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
/// or have endless room, keep their content widths.
pub(crate) fn widths(columns: &[Column], content: &[f32], room: f32) -> Vec<f32> {
    let content = content.iter().copied().chain(std::iter::repeat(0.0));
    let mut widths: Vec<f32> = columns
        .iter()
        .zip(content)
        .map(|(column, content)| column.natural(content))
        .collect();
    let left = room - widths.iter().sum::<f32>();
    if !left.is_finite() || left <= 0.0 {
        return widths;
    }
    let taker = if columns.iter().any(|c| c.width == Width::Remainder) {
        Width::Remainder
    } else {
        Width::Auto
    };
    let mut takers: Vec<&mut f32> = widths
        .iter_mut()
        .zip(columns)
        .filter_map(|(width, column)| (column.width == taker).then_some(width))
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

#[cfg(test)]
mod tests {
    use super::*;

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
