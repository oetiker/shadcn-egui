//! What a table keeps from one pass to the next, and which of it holds when the
//! app declares other columns.

use super::content::Content;
use super::{list, Column};
use egui::IdMap;
use std::sync::Arc;

/// What a cell measured.
#[derive(Clone, Copy, Debug)]
pub(super) struct CellMemory {
    /// How many declared columns it stands for.
    pub(super) span: usize,
    pub(super) content: Content,
}

/// What a row measured.
#[derive(Clone, Debug, Default)]
pub(super) struct RowMemory {
    /// The height of its cells: the row without its lines.
    pub(super) height: f32,
    /// Of a row of a windowed body: the pass it came with.
    pub(super) born: u64,
    /// Each [`TableRowUi::cell`](super::TableRowUi::cell), by the column it
    /// starts in; text is measured before it is placed and needs no entry.
    pub(super) cells: Vec<Option<CellMemory>>,
}

/// What a table keeps from one pass to the next, under its id. All that is kept
/// per column goes by its index in `columns`.
#[derive(Clone, Debug, Default)]
pub(super) struct Memory {
    /// The declared columns, as they were when they were measured.
    pub(super) columns: Arc<[Column]>,
    /// The widest cell of each column, padding included.
    pub(super) content: Vec<f32>,
    /// Whether `content` tells the width of a column: not of one that was
    /// hidden since it was declared, or since the rows were replaced.
    pub(super) measured: Vec<bool>,
    /// The number of rows of each [`Part`](super::Part).
    pub(super) counts: [usize; 3],
    pub(super) rows: IdMap<RowMemory>,
    pub(super) body: list::BodyMemory,
}

impl Memory {
    /// The measures for a table that now declares `columns`: those of a column
    /// with an id go where it goes. Without an id nobody knows which column it
    /// was, so it is a new one. While the pointer is `held`, when nothing is
    /// measured, it stands for the old one at its index, and
    /// `columns` of the result still names that one. `None` where all columns
    /// are new.
    pub(super) fn redeclared(mut self, columns: &[Column], held: bool, frame: u64) -> Option<Self> {
        let old = &self.columns;
        let stands_in = |c: usize| {
            held && old.len() == columns.len()
                && old[c].key().is_none()
                && columns[c].key().is_none()
        };
        // The old index of each column.
        let mut from: Vec<Option<usize>> = Vec::with_capacity(columns.len());
        for (c, column) in columns.iter().enumerate() {
            let place = if column.key().is_some() {
                let same = |o: &usize| !from.contains(&Some(*o)) && column.measures_as(&old[*o]);
                (0..old.len()).find(same)
            } else {
                stands_in(c).then_some(c)
            };
            from.push(place);
        }
        if from.iter().all(Option::is_none) {
            return None;
        }
        let names = (0..columns.len()).map(|c| if stands_in(c) { &old[c] } else { &columns[c] });
        let names: Arc<[Column]> = names.cloned().collect();
        self.columns = names;
        let of = |c: &Option<usize>| c.map_or(0.0, |c| self.content[c]);
        self.content = from.iter().map(of).collect();
        let of = |c: &Option<usize>| c.is_some_and(|c| self.measured[c]);
        self.measured = from.iter().map(of).collect();
        for row in self.rows.values_mut() {
            let cell = |(c, place): (usize, &Option<usize>)| {
                let place = (*place)?;
                let cell = row.cells.get(place).copied().flatten()?;
                // Only where it stands for the same columns.
                let same = |n: usize| from.get(c + n) == Some(&Some(place + n));
                let content = cell.content.redeclared(frame);
                let cell = CellMemory { content, ..cell };
                (0..cell.span).all(same).then_some(cell)
            };
            row.cells = from.iter().enumerate().map(cell).collect();
        }
        Some(self)
    }

    /// Whether all columns of `order` have a width of their own.
    pub(super) fn has_measured(&self, order: &[usize]) -> bool {
        let measured = |&c: &usize| self.measured.get(c).copied().unwrap_or(false);
        order.iter().all(measured)
    }
}

#[cfg(test)]
mod tests {
    use super::Memory;
    use crate::components::table::{Column, Table};
    use crate::kept;
    use egui::RawInput;

    /// What tables that are gone measured, a row at a time, goes with them. One
    /// in view stays.
    #[test]
    fn tables_that_are_gone_leave_nothing() {
        let ctx = egui::Context::default();
        crate::Theme::vega().apply(&ctx);
        let frame = |time: f64, tables: std::ops::Range<usize>| {
            let input = RawInput {
                time: Some(time),
                ..Default::default()
            };
            ctx.run_ui(input, |ui| {
                for table in tables.clone() {
                    let table = Table::new().columns([Column::auto()]).id_salt(table);
                    table.show(ui, |t| t.row().show(|r| r.text("A")));
                }
            })
            .drop_without_applying_deltas();
            kept::size::<Memory>(&ctx).0
        };
        assert_eq!(frame(1.0, 0..50), 50);
        frame(2.0, 0..1);
        frame(20.0, 0..1);
        frame(40.0, 0..1);
        assert_eq!(frame(60.0, 0..1), 1);
    }
}
