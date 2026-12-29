//! [`TableUi::remote_rows`]: a [`RemoteRows`] store in a windowed body, with
//! placeholders where rows are missing.
//!
//! The store finds out where its rows went, and tells the table by how many
//! rows to move the view. The table tells the store in each pass what it
//! showed. Both also in a pass that egui discards: the scroll area keeps its
//! place in it, so the repeat must not move the view again.

use super::content::Content;
use super::list::{show_body, Body};
use super::row::Kind;
use super::{RemoteRows, RowsShown, TableRow, TableRowUi, TableUi};
use crate::components::motion::pulse;
use crate::components::shared::{on_pixels, part_painter, RecipeBox};
use crate::components::text::TextLook;
use egui::{Align, Rect, Vec2};
use std::hash::Hash;
use std::ops::Deref;
use std::time::Duration;

/// The share of a cell that a placeholder's bar takes: of its width, and of
/// the height of its line of text.
const BAR: f32 = 0.75; // behaviour-ok: upstream has no placeholder rows; a design decision

/// A row of [`TableUi::remote_rows`]. It derefs to the app's own row.
#[derive(Debug)]
#[non_exhaustive]
pub struct RemoteRow<'a, T, K> {
    /// Its place in the list, from 0. A row that has the focus and is no
    /// longer in the list has the last one known.
    pub index: u64,
    /// Its key.
    pub key: &'a K,
    row: &'a T,
}

impl<T, K> Deref for RemoteRow<'_, T, K> {
    type Target = T;
    fn deref(&self) -> &T {
        self.row
    }
}

impl TableUi<'_> {
    /// The body as the rows of a list on a server, which `rows` holds near the
    /// screen. `add` gets a row and its contents and ends in
    /// [`TableRow::show`]; it runs only for rows that are there.
    ///
    /// ```
    /// # egui::__run_test_ui(|ui| {
    /// use shadcn_egui::components::table::{Column, RemoteRows, Table};
    ///
    /// struct Invoice { amount: String }
    ///
    /// # let mut invoices: RemoteRows<Invoice> = RemoteRows::new();
    /// # let mut picked = String::new();
    /// // `invoices` is a `RemoteRows<Invoice>` in the app's state.
    /// Table::new()
    ///     .columns([Column::auto(), Column::remainder()])
    ///     .height(300.0)
    ///     .show(ui, |t| {
    ///         t.header(|r| {
    ///             r.head("Invoice");
    ///             r.head("Amount");
    ///         });
    ///         t.remote_rows(&mut invoices, |row, invoice| {
    ///             let row = row.selected(*invoice.key == picked);
    ///             let row = row.sense(egui::Sense::click()).show(|r| {
    ///                 r.text(invoice.key);
    ///                 r.text(&invoice.amount);
    ///             });
    ///             if row.response.clicked() {
    ///                 picked = invoice.key.clone();
    ///             }
    ///         });
    ///         if invoices.count() == Some(0) {
    ///             t.row().show(|r| r.cell_span(2, |ui| ui.label("No results.")));
    ///         }
    ///     });
    /// if let Some(why) = invoices.error() {
    ///     ui.label(why);
    /// }
    /// for request in invoices.take_requests() {
    ///     // Send it to the server.
    /// #   let _ = request;
    /// }
    /// # });
    /// ```
    ///
    /// The app hands in what the network brought before the table, and sends
    /// the requests after it: see [`RemoteRows`]. Its network thread calls
    /// `Context::request_repaint` when a message arrives. The table wakes the
    /// app by itself for a request that is due later.
    ///
    /// The rows scroll, and have one height, as those of [`TableUi::rows`].
    /// A row in view keeps its place when others come or go above it, and the
    /// focus stays with its row, also out of view. A row that has the focus and is
    /// deleted from the list is drawn out of view with its last contents until
    /// the focus leaves it. When the row after the focused one is not loaded, Tab
    /// goes on after the table. New rows at the top of the list glide into view as
    /// with [`TableUi::rows_by_key`]; [`RemoteRows::new_above`] counts those the
    /// user does not see. Use the `scroll_to_*` methods of the store in place of
    /// [`Table::scroll_to_row`](super::Table::scroll_to_row), which fails a
    /// `debug_assert!` here.
    ///
    /// Rows that are missing show as placeholders, a bar in each cell. They pulse
    /// while a request is under way or due, not under reduced motion
    /// (`style.animation_time == 0`), and assistive technology hears that the
    /// table is busy. Before the first answer they fill the body, and there is
    /// no scroll bar. A placeholder has no say in the width of an
    /// automatic column.
    ///
    /// The table does not say why rows are missing: when the bars stand still
    /// after [`RowFailure::Final`](super::RowFailure::Final), only
    /// [`RemoteRows::error`] tells the user, so show it. With
    /// [`RemoteRows::is_loading`] the app can show that the store tries again.
    ///
    /// After [`RemoteRows::reset`] the columns keep their widths until new rows
    /// are there, and are then measured again.
    pub fn remote_rows<T, K, R>(
        &mut self,
        rows: &mut RemoteRows<T, K>,
        mut add: impl FnMut(TableRow<'_>, RemoteRow<'_, T, K>) -> R,
    ) where
        K: Clone + Eq + Hash,
    {
        debug_assert!(
            self.table.window.scroll_to.is_none(),
            "Table::scroll_to_row does not scroll `remote_rows`: call RemoteRows::scroll_to_index"
        );
        let ctx = self.ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let frame = rows.begin_frame(now);
        let count = frame.count;
        let looks = self.table.looks.clone();
        let opacity = pulse(&ctx, &[&looks.theme.style.skeleton], now);
        let bars = opacity.filter(|_| frame.waiting).unwrap_or(1.0); // behaviour-ok: opaque

        let table = self.table.id;
        let store = &*rows;
        let had_focus = self.table.prev.body.focus_row;
        // For a moment a row shows at its old place too, with other ids. One that
        // got the focus there keeps those when only the new place is left.
        let row_id = |index: u64, key: &K| {
            let id = table.with(egui::util::hash(key));
            let other = id.with("old place");
            let (old, twice) = store.places(index, key);
            let keeps = !twice && had_focus.is_some_and(|row| row.0 == other);
            if old || keeps {
                other
            } else {
                id
            }
        };
        let id_at = |index: u64| store.get(index).map(|(key, _)| row_id(index, key));
        let focused = store.focused_row();
        let focus_row = had_focus.and_then(|(id, old)| {
            let known = focused.filter(|(at, key, _)| row_id(*at, key) == id);
            let guess = old.saturating_add_signed(frame.shift);
            let mut places = [Some(guess), known.map(|row| row.0)].into_iter().flatten();
            let place = places.find(|&index| id_at(index) == Some(id));
            // Its place is not known: `count` stands for it.
            Some((id, place.or(count.filter(|_| known.is_some()))?))
        });
        // The row that is drawn at the index `count`.
        let apart = |index: u64| focused.filter(|_| Some(index) == count);
        let body = Body {
            count,
            shift: frame.shift,
            scroll_to: frame.scroll_to.map(|row| (row, Some(Align::Min))),
            glide_rows: frame.glide_rows,
            focus_row,
            reset: frame.reset,
        };
        let key = |index: u64| match apart(index) {
            Some((at, key, _)) => row_id(at, key),
            None => id_at(index).unwrap_or_else(|| table.with(("placeholder", index))),
        };
        let shown = show_body(self, body, key, |row, index| {
            let held = store.get(index).map(|(key, row)| (index, key, row));
            if let Some((index, key, contents)) = apart(index).or(held) {
                row.table.window.filled = true;
                let contents = RemoteRow {
                    index,
                    key,
                    row: contents,
                };
                add(row, contents);
            } else {
                row.show(|r| r.placeholders(bars));
            }
        });
        let focus = shown.focus.and_then(|(_, index)| {
            let held = store.get(index).map(|(key, _)| key);
            apart(index).map(|(_, key, _)| key).or(held).cloned()
        });
        let shown = RowsShown {
            first: shown.first,
            offset: shown.offset / shown.row_height,
            drawn: shown.drawn,
            screen_rows: shown.viewport_rows,
            user_input: shown.user_input,
            focus,
        };
        let wake = rows.end_frame(now, shown);
        // Asked again: the pass may have brought blank rows into view.
        self.table.window.placeholders &= rows.is_loading();
        if self.table.window.placeholders && opacity.is_some() {
            ctx.request_repaint();
        }
        if let Some(seconds) = wake {
            ctx.request_repaint_after(Duration::from_secs_f64(seconds));
        }
    }
}

impl TableRowUi<'_> {
    /// The cells of a row that is not there: a bar in each, in the look of
    /// upstream's Skeleton. They tell the columns no width.
    fn placeholders(&mut self, opacity: f32) {
        self.table.window.placeholders |= !self.beside;
        let looks = self.table.looks.clone();
        let look = TextLook::resolve(self, &looks.text(self.part, Kind::Cell), self.state);
        let line = look.line_height();
        let chain = looks.chain(self.part, Kind::Cell);
        let chain: Vec<_> = chain.iter().map(std::slice::from_ref).collect();
        let st = self.state;
        let bar = RecipeBox::resolve(self.ctx(), &looks.theme, &[&looks.theme.style.skeleton], st);
        for _ in 0..self.table.columns.len() {
            let Some(slot) = self.next_slot(Kind::Cell, 1) else {
                continue; // Hidden.
            };
            let size = BAR * Vec2::new(slot.inner.width(), line);
            let cell = self.cell_ui(&slot, Some(Content::sized(size)), line);
            let mut painter = part_painter(&cell, slot.id, &chain, st);
            painter.multiply_opacity(opacity);
            let left = slot.inner.left() + (slot.inner.width() - size.x) * slot.align.to_factor();
            let top = slot.inner.center().y - size.y / 2.0;
            let rect = Rect::from_min_size(egui::pos2(left, top), size);
            bar.paint(&painter, on_pixels(cell.ctx(), rect));
        }
    }
}
