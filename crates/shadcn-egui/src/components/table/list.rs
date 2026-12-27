//! The windowed body of a table: a list of any length, of which only the
//! rows in view are drawn.

use super::row::pointer_held;
use super::{Column, Looks, Part, RowInfo, TableRow, TableState, TableUi, TOLERANCE};
use crate::components::scroll_area::{List, ScrollArea};
use crate::components::shared::RecipeBox;
use crate::style::State;
use crate::theme::theme_generation;
use egui::emath::GuiRounding as _;
use egui::{Align, Id, Layout, Rect, Sense, Ui, UiBuilder, Vec2};
use std::ops::Range;

pub(super) const MIXED: &str =
    "a table's body is `rows` or `row`s, not both; `row` may stand in for an empty list";

/// The rows of a windowed body in this pass, for [`show_body`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Body {
    pub(crate) count: u64,
    /// Rows that came (above 0) or went above the view since the last call.
    pub(crate) shift: i64,
    /// Go to this row, as [`List::scroll_to`].
    pub(crate) scroll_to: Option<(u64, Option<Align>)>,
    /// Rows at the top that are to glide into view.
    #[expect(dead_code, reason = "used by Task 7")]
    pub(crate) glide_rows: u64,
    /// The key and the index of the row that had the focus in the last pass
    /// ([`Shown::focus`]): it is drawn wherever it is, as egui takes the
    /// focus from a widget that is gone.
    pub(crate) focus_row: Option<(Id, u64)>,
}

/// What [`show_body`] showed.
#[derive(Clone, Debug)]
pub(crate) struct Shown {
    /// The first row in view, and the points of it that are scrolled out.
    #[expect(dead_code, reason = "used by Task 7")]
    pub(crate) first: u64,
    #[expect(dead_code, reason = "used by Task 7")]
    pub(crate) offset: f32,
    /// The rows in view and one on each side.
    pub(crate) drawn: Range<u64>,
    /// The height of the view in rows.
    #[expect(dead_code, reason = "used by Task 7")]
    pub(crate) viewport_rows: f32,
    /// As [`Stretch::user_input`](crate::components::scroll_area::Stretch).
    #[expect(dead_code, reason = "used by Task 7")]
    pub(crate) user_input: bool,
    /// The key of the row that has the focus, itself or a widget in it.
    pub(crate) focus: Option<Id>,
}

/// What the table's setters and its place say about a windowed body, and
/// what the pass finds out about it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Window {
    /// The height for the table without its container's padding.
    pub(super) room: f32,
    /// The top of the table.
    pub(super) top: f32,
    /// The table's right edge in view, whatever its sideways scroll.
    pub(super) right: f32,
    pub(super) row_height: Option<f32>,
    pub(super) scroll_to: Option<(u64, Option<Align>)>,
    /// The table has a windowed body, with this many rows, which ends here.
    pub(super) shown: bool,
    pub(super) count: u64,
    pub(super) bottom: f32,
    /// The rows stand in another place than in the last pass.
    pub(super) moving: bool,
}

/// What the widths of a windowed body were measured with.
#[derive(Clone, Debug, PartialEq)]
struct Basis {
    theme: u64,
    pixels_per_point: f32,
    columns: Vec<Column>,
}

/// What a windowed body keeps between passes.
#[derive(Clone, Debug, Default)]
pub(super) struct BodyMemory {
    /// `None` without rows.
    basis: Option<Basis>,
    /// The height of what stands below the body: the footer, the caption.
    below: f32,
    /// The first row in view, how far it is scrolled out, and the screen x
    /// of the rows.
    place: Option<(u64, f32, f32)>,
    /// The key and the index of the row that has the focus.
    focus_row: Option<(Id, u64)>,
    /// The widget that has the focus, in a row outside the stretch.
    far_focus: Option<Id>,
    /// The focus moved in such a row: scroll to it.
    reveal: Option<u64>,
}

impl BodyMemory {
    /// Whether the widths still hold for `columns`: they only grow, until
    /// the columns, the theme or the scale change. While the pointer is held
    /// they hold in any case, as nothing is measured then.
    pub(super) fn holds(&self, ctx: &egui::Context, columns: &[Column]) -> bool {
        self.basis.as_ref().is_none_or(|basis| {
            pointer_held(ctx)
                || basis.theme == theme_generation(ctx)
                    && basis.pixels_per_point == ctx.pixels_per_point()
                    && basis.columns == columns
        })
    }
}

impl TableState {
    /// Whether the columns keep at least the widths of the last pass, so
    /// that they do not shift back and forth with the rows in view.
    pub(super) fn keeps_widths(&self) -> bool {
        !self.measuring && self.window.count > 0 && self.prev.body.basis.is_some()
    }

    /// Notes what stands below a windowed body, at the end of the table.
    pub(super) fn end_window(&mut self, ui: &Ui) {
        if self.window.shown {
            let below = ui.cursor().top() - self.window.bottom;
            self.redo |= (below - self.prev.body.below).abs() > TOLERANCE;
            self.next.body.below = below;
        }
    }

    /// Notes what the widths were measured with.
    pub(super) fn keep_basis(&mut self, ctx: &egui::Context) {
        if self.window.count == 0 {
            return;
        }
        let basis = Basis {
            theme: theme_generation(ctx),
            pixels_per_point: ctx.pixels_per_point(),
            columns: std::mem::take(&mut self.columns),
        };
        let old = self.prev.body.basis.take().filter(|_| !self.measuring);
        // They differ only while the pointer is held.
        self.repaint |= old.as_ref().is_some_and(|old| *old != basis);
        self.next.body.basis = Some(old.unwrap_or(basis));
    }
}

impl Looks {
    /// The height of every row of a windowed body, in whole pixels: `asked`,
    /// or that of a row with one line of text.
    fn windowed_row(&self, ui: &Ui, asked: Option<f32>) -> f32 {
        let height = asked.filter(|h| h.is_finite()).unwrap_or_else(|| {
            let st = self.state(ui, State::NONE);
            let row_box = RecipeBox::resolve(ui.ctx(), &self.theme, &[self.row()], st);
            let [top, _, bottom, _] = row_box.border_widths();
            top + self.line_row(ui, Part::Body, st) + bottom
        });
        let pixels = ui.pixels_per_point();
        let least = 1.0; // behaviour-ok: a list's rows have a height
        (height * pixels - TOLERANCE).ceil().max(least) / pixels
    }
}

/// Shows `body`, which scrolls in the height the table has left between its
/// header and its footer. `key` gives the id of a row, and `draw` draws it.
pub(crate) fn show_body(
    t: &mut TableUi<'_>,
    body: Body,
    mut key: impl FnMut(u64) -> Id,
    mut draw: impl FnMut(TableRow<'_>, u64),
) -> Shown {
    let TableUi { ui, table } = t;
    let Body { count, .. } = body;
    debug_assert!(!table.window.shown, "a table has one windowed body");
    debug_assert!(
        count == 0 || table.next.counts[Part::Body as usize] == 0,
        "{MIXED}"
    );
    table.enter(ui, Part::Body);
    if count > 0 {
        table.rows[Part::Body as usize] = count;
    }
    debug_assert!(
        table.window.room.is_finite(),
        "a table with `rows` needs a height: its `Ui` has none, call `Table::height`"
    );
    let room = if table.window.room.is_finite() {
        table.window.room
    } else {
        ui.ctx().content_rect().height()
    };
    let min = egui::pos2(ui.max_rect().left(), ui.cursor().top());
    let above = min.y - table.window.top;
    let room = (room - above - table.prev.body.below).max(0.0);
    let height = table.looks.windowed_row(ui, table.window.row_height);
    (table.window.shown, table.window.count) = (true, count);

    // An id of its own: the list keeps its place when the table begins to
    // scroll sideways, which puts it into another `Ui`.
    let mut area = ui.new_child(
        UiBuilder::new()
            .scope_id(table.id.with("rows"))
            .max_rect(Rect::from_min_size(min, Vec2::new(table.width, room)))
            .layout(Layout::top_down(Align::Min)),
    );
    let reveal = table.prev.body.reveal;
    let list = List {
        count,
        row_height: height,
        shift: body.shift,
        scroll_to: body
            .scroll_to
            .or(reveal.map(|row| (row, Some(Align::Center)))),
        nudge: 0.0,
        bar_right: Some(table.window.right),
    };
    let out = ScrollArea::vertical()
        .auto_shrink([false, true])
        .no_least_height()
        .show_list(&mut area, list, |ui, stretch| {
            let origin = ui.max_rect().min;
            let base = stretch.base;
            let end = (stretch.rows as f32 * height - stretch.height).max(0.0);
            let offset = stretch.offset.clamp(0.0, end);
            let hidden = (offset / height).floor();
            let first = (base + hidden as u64).min(count);
            let below = ((offset + stretch.height) / height).ceil() as u64;
            let drawn = first.saturating_sub(1)..(base + below + 1).min(count);

            let place = (first, offset - hidden * height, origin.x);
            table.window.moving = table.prev.body.place.is_some_and(|old| old != place);
            table.next.body.place = Some(place);

            // The top of the row `index`, in rows below the `Ui`'s top.
            let row_at = |index: u64| index as f64 - base as f64;
            let kept = body
                .focus_row
                .filter(|&(id, index)| index < count && !drawn.contains(&index) && key(index) == id)
                .map(|(_, index)| index);
            let far = kept.filter(|index| !(base..base + stretch.rows).contains(index));
            let above = kept.filter(|&index| index < drawn.start);
            let after = kept.filter(|&index| index >= drawn.end);
            let rows = above.into_iter().chain(drawn.clone()).chain(after);

            let layer = ui.layer_id();
            let ctx = ui.ctx().clone();
            let widgets = || ctx.viewport(|v| v.this_pass.widgets.get_layer(layer).count());
            // Each row, and how many widgets there were behind it.
            let mut ends = Vec::new();
            let start = widgets();
            for index in rows {
                let at = match far {
                    // Out of the `Ui`'s reach: next to the drawn rows.
                    Some(far) if far == index && index < drawn.start => row_at(drawn.start) - 1.0, // behaviour-ok: one row above
                    Some(far) if far == index => row_at(drawn.end),
                    _ => row_at(index),
                };
                let top = Vec2::new(0.0, (at * f64::from(height)) as f32);
                let rect = Rect::from_min_size(origin + top, Vec2::new(table.width, height));
                let id = key(index);
                let row = TableRow {
                    ui,
                    table,
                    part: Part::Body,
                    info: RowInfo { index, count },
                    key: id,
                    slot: Some(rect.round_ui()),
                    selected: None,
                    expanded: false,
                    sense: Sense::hover(),
                };
                draw(row, index);
                ends.push((id, index, widgets()));
            }
            let focused = ctx.memory(|m| m.focused()).and_then(|id| {
                let place = ctx.viewport(|v| {
                    let mut widgets = v.this_pass.widgets.get_layer(layer);
                    widgets.position(|w| w.id == id)
                })?;
                let row = ends.iter().find(|(.., end)| place < *end)?;
                (place >= start).then_some((id, row.0, row.1))
            });
            if let Some((id, _, index)) = focused.filter(|f| far == Some(f.2)) {
                // The area scrolls to a widget that takes the focus, but
                // this one's row is not where it is drawn.
                let old = table.prev.body.far_focus;
                table.next.body.far_focus = Some(id);
                if old.is_some_and(|old| old != id) {
                    table.next.body.reveal = Some(index);
                    ctx.request_repaint();
                }
            }
            Shown {
                first,
                offset: place.1,
                drawn,
                viewport_rows: stretch.height / height,
                user_input: stretch.user_input,
                focus: focused.map(|f| f.1),
            }
        });
    let size = Vec2::new(table.width, area.min_rect().height());
    ui.advance_cursor_after_rect(Rect::from_min_size(min, size));
    table.window.bottom = ui.cursor().top();
    out.inner.0
}

impl TableUi<'_> {
    /// The body as a list of `count` rows, of which only those in view are
    /// drawn: a million rows cost no more than a hundred. `add` gets a row
    /// and its index and ends in [`TableRow::show`].
    ///
    /// ```
    /// # egui::__run_test_ui(|ui| {
    /// use shadcn_egui::components::table::{Column, Table};
    ///
    /// let log = [("12:00", "Started"), ("12:01", "Ready")];
    /// Table::new()
    ///     .columns([Column::auto(), Column::remainder()])
    ///     .height(300.0)
    ///     .show(ui, |t| {
    ///         t.header(|r| {
    ///             r.head("Time");
    ///             r.head("Message");
    ///         });
    ///         t.rows(log.len(), |row, i| {
    ///             row.show(|r| {
    ///                 r.text(log[i].0);
    ///                 r.text(log[i].1);
    ///             })
    ///         });
    ///         if log.is_empty() {
    ///             t.row().show(|r| r.cell_span(2, |ui| ui.label("No results.")));
    ///         }
    ///     });
    /// # });
    /// ```
    ///
    /// The rows scroll up and down between the header, the footer and the
    /// caption, which stay in place; sideways all of them scroll together.
    /// The table takes the height its `Ui` has left, or [`Table::height`](super::Table::height),
    /// and is lower when its rows fit.
    ///
    /// All rows have one height: that of a line of text, or
    /// [`Table::row_height`](super::Table::row_height). Higher content is clipped and fails a
    /// `debug_assert!`.
    ///
    /// A column is as wide as the widest cell drawn so far and does not get
    /// narrower while the rows scroll. A change of the columns, the theme or
    /// the scale measures it again.
    ///
    /// A row is known by its index: the list may grow at its end, but rows
    /// that come or go above the view move what is in it. A table has one
    /// such body, without a [`TableUi::row`] beside it unless `count` is 0;
    /// both fail a `debug_assert!`.
    ///
    /// Rows scrolled past leave nothing in memory, but for the state egui
    /// itself keeps of each text field
    /// ([`Input`](crate::components::input::Input)) for as long as the app
    /// runs.
    ///
    /// Rows that overflow are a Tab stop, for the arrow keys, Page Up, Page
    /// Down, Home and End. The row that has the focus keeps it when it is
    /// scrolled away.
    pub fn rows<R>(&mut self, count: usize, mut add: impl FnMut(TableRow<'_>, usize) -> R) {
        let id = self.table.id.with("row");
        let key = |index: u64| id.with(index);
        let focus_row = self.table.prev.body.focus_row;
        let body = Body {
            count: count as u64,
            shift: 0,
            scroll_to: self.table.window.scroll_to,
            glide_rows: 0,
            focus_row,
        };
        let shown = show_body(self, body, key, |row, index| {
            add(row, index as usize);
        });
        let mut drawn = shown.drawn.chain(focus_row.map(|(_, index)| index));
        self.table.next.body.focus_row = shown
            .focus
            .and_then(|id| Some((id, drawn.find(|&index| key(index) == id)?)));
    }
}
