//! A table's rows and cells.

use super::content::Content;
use super::{hide, Part, RowMemory, TableState, TOLERANCE};
use crate::components::shared::{content_ui, on_pixels, part_painter, part_ui, RecipeBox};
use crate::components::text::{content_scope, TextLook};
use crate::layout;
use crate::style::{pick, pick_len, Recipe, State, TextAlign};
use egui::emath::GuiRounding as _;
use egui::{
    Align, Id, InnerResponse, Layout, Rect, Response, Sense, TextWrapMode, Ui, UiBuilder, Vec2,
    WidgetText,
};
use std::ops::{Deref, DerefMut, Range};

/// Which of the two cell elements a cell is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// `<th>`.
    Head,
    /// `<td>`.
    Cell,
}

/// A row of a [`Table`](super::Table)'s body, from
/// [`TableUi::row`](super::TableUi::row): `t.row().show(|r| ..)`.
#[must_use = "Call .show(|r| ..)"]
pub struct TableRow<'a> {
    pub(super) ui: &'a mut Ui,
    pub(super) table: &'a mut TableState,
    pub(super) part: Part,
}

impl TableRow<'_> {
    /// Shows the row: `add` draws its cells, from the first column to the
    /// last. The response is the row's, over the table's whole width.
    ///
    /// Cells that do not add up to the table's columns fail a
    /// `debug_assert!`; a release build leaves missing cells empty and does
    /// not draw extra ones.
    pub fn show<R>(self, add: impl FnOnce(&mut TableRowUi<'_>) -> R) -> InnerResponse<R> {
        let Self { ui, table, part } = self;
        table.enter(ui, part);
        let index = table.next.counts[part as usize];
        table.next.counts[part as usize] += 1;
        let key = table.id.with((part, index));

        let looks = table.looks.clone();
        // The last row is known from the previous pass. Header rows keep
        // their line, as upstream's `[&_tr]:border-b` gives it to each.
        let last = part != Part::Header
            && (table.measuring || index + 1 == table.prev.counts[part as usize]);
        let row = [looks.row()];
        let row_state = |last| looks.state(ui, State::NONE.with(State::LAST, last));
        let row_box = |st| RecipeBox::resolve(ui.ctx(), &looks.theme, &row, st);
        if table.measuring && last && index > 0 {
            // The first pass takes each row for the last one: the row
            // before this one was not, and has a line.
            let [_, _, line, _] = row_box(row_state(false)).border_widths();
            let [_, _, last_line, _] = row_box(row_state(true)).border_widths();
            ui.add_space(line - last_line);
        }
        let st = looks.state(ui, State::NONE.with(State::LAST, last));
        let row_box = RecipeBox::resolve(ui.ctx(), &looks.theme, &row, st);
        let [line_top, _, line_bottom, _] = row_box.border_widths();

        // The row is as high as its cells were in the previous pass, so
        // its rectangle is known before they run; a new row starts with
        // the height of a line of text.
        let prev = table.prev.rows.get(&key).cloned();
        let height = prev
            .as_ref()
            .map_or_else(|| looks.line_row(ui, part, st), |row| row.height);
        let origin = egui::pos2(ui.max_rect().left(), ui.cursor().top());
        let rect_of = |cells: f32| {
            let size = Vec2::new(table.width, line_top + cells + line_bottom);
            Rect::from_min_size(origin, size).round_ui()
        };
        let mut rect = rect_of(height);
        let mut response = ui.interact(rect, key, Sense::hover());
        let chain: [&[&Recipe]; 3] = [&row, &[looks.part(part)], &[looks.table()]];
        row_box.paint(
            &part_painter(ui, key, &chain, st),
            on_pixels(ui.ctx(), rect),
        );

        let mut row_ui = ui.new_child(
            UiBuilder::new()
                .scope_id(key.with("ui"))
                .max_rect(rect)
                .layout(Layout::top_down(Align::Min)),
        );
        // The table's own `Ui` stacks rows without a gap.
        row_ui.spacing_mut().item_spacing = table.spacing;
        // `whitespace-nowrap` of the head and the cell.
        row_ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
        let columns = table.columns.len();
        let mut row = TableRowUi {
            ui: &mut row_ui,
            key,
            part,
            state: st,
            cells: Rect::from_min_max(
                rect.min + Vec2::new(0.0, line_top),
                rect.max - Vec2::new(0.0, line_bottom),
            ),
            column: 0,
            prev: prev.map(|row| row.cells).unwrap_or_default(),
            next: RowMemory {
                height: 0.0,
                cells: vec![None; columns],
            },
            table,
        };
        let inner = add(&mut row);
        let (filled, next) = (row.column, row.next);
        debug_assert!(
            filled == columns,
            "a table row fills its {columns} columns, this one filled {filled}"
        );

        let measured = next.height;
        if table.measuring {
            // Not shown: only the space the row takes counts.
            let size = Vec2::new(table.width, line_top + measured + line_bottom);
            rect = Rect::from_min_size(origin, size).round_ui();
            response.rect = rect;
        } else if (measured - height).abs() > TOLERANCE {
            table.redo = true;
        }
        table.next.rows.insert(key, next);
        ui.advance_cursor_after_rect(rect);
        InnerResponse::new(inner, response)
    }
}

/// The cells of a row, one call per column from the first to the last.
///
/// It is also the row's [`Ui`]: read the context, the style or the
/// painter from it, and put widgets into [`TableRowUi::cell`].
pub struct TableRowUi<'a> {
    ui: &'a mut Ui,
    table: &'a mut TableState,
    key: Id,
    part: Part,
    state: State,
    /// The row without its lines: the cells' height.
    cells: Rect,
    /// The column the next cell starts in.
    column: usize,
    /// Each cell's content in the previous pass, by the column
    /// the cell starts in, and what this pass measures.
    prev: Vec<Option<Content>>,
    next: RowMemory,
}

impl Deref for TableRowUi<'_> {
    type Target = Ui;
    fn deref(&self) -> &Ui {
        self.ui
    }
}

impl DerefMut for TableRowUi<'_> {
    fn deref_mut(&mut self) -> &mut Ui {
        self.ui
    }
}

/// The place of a cell in its row.
struct Slot {
    id: Id,
    kind: Kind,
    columns: Range<usize>,
    align: Align,
    /// The cell's box, its padding (top, right, bottom, left) and what
    /// that leaves.
    rect: Rect,
    padding: [f32; 4],
    inner: Rect,
}

impl TableRowUi<'_> {
    /// A column's heading (`Table.Head`, a `<th>`). `None` where the column
    /// is not shown; so far that is a column the table does not have.
    pub fn head(&mut self, text: impl Into<WidgetText>) -> Option<Response> {
        self.text_cell(Kind::Head, text.into())
    }

    /// A cell of text (`Table.Cell`), on one line. The response is the
    /// text's. `None` as for [`TableRowUi::head`].
    pub fn text(&mut self, text: impl Into<WidgetText>) -> Option<Response> {
        self.text_cell(Kind::Cell, text.into())
    }

    /// A cell of widgets (`Table.Cell`), left to right on one line; text in
    /// it does not wrap. The response is the cell's, padding included.
    /// `None` as for [`TableRowUi::head`]; `add` does not run then.
    ///
    /// Widgets of different height line up in a
    /// [`layout::row`](crate::layout::row), upstream's `flex items-center`
    /// element in a cell.
    ///
    /// The column takes the width the widgets ask for; a widget that changes
    /// gets its width one frame later, under a held pointer after its
    /// release. An egui widget that caps itself
    /// without a sign, as `TextEdit`, is not noticed where it replaces
    /// content of the same width: use an
    /// [`Input`](crate::components::input::Input) there. `Ui::columns` wants
    /// a [`Column::exact`](super::Column::exact) or a
    /// [`Column::remainder`](super::Column::remainder).
    /// Content exactly as wide as the table's room counts as filling it, and
    /// its column gets only what the others leave.
    ///
    /// egui's `Label` takes the size and colour of the cell's text, not its
    /// weight (medium in a footer), and sits up to a point lower than
    /// [`TableRowUi::text`]. `TextLook::resolve(ui, &[], State::NONE)` and
    /// its [`label`](TextLook::label) draw text that matches.
    pub fn cell<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
        self.cell_span(1, add)
    }

    /// A cell over `n` columns (`colspan`), else as [`TableRowUi::cell`].
    /// Content wider than the columns widens the last of them that is not
    /// [`Column::exact`](super::Column::exact); over exact columns only, it
    /// runs over their edge.
    pub fn cell_span<R>(
        &mut self,
        n: usize,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> Option<InnerResponse<R>> {
        let slot = self.next_slot(Kind::Cell, n)?;
        let ctx = self.ui.ctx().clone();
        let frame = ctx.cumulative_frame_nr();
        let prev = self.prev.get(slot.columns.start).copied().flatten();
        // A slider would take its value from the place it has in the
        // measuring pass: none while the pointer is held or released, nor
        // later in that frame, where egui no longer tells the release.
        let down = ctx.input(|i| i.pointer.any_down());
        let held = down || ctx.current_pass_index() > 0 || ctx.input(|i| i.pointer.any_released());
        let stale = prev.is_some_and(|content| content.is_stale(frame));
        self.table.repaint |= stale && held && !down;
        let prev = prev.filter(|_| held || !stale);
        let looks = self.table.looks.clone();
        let look = TextLook::resolve(self.ui, &looks.text(self.part, slot.kind), self.state);
        let line = look.line_height();
        let response = self
            .ui
            .interact(slot.rect, slot.id.with("cell"), Sense::hover());
        let mut cell = self.cell_ui(&slot, prev, line);
        let offered = cell.max_rect().width();
        let chain = looks.chain(self.part, slot.kind);
        let chain: Vec<_> = chain.iter().map(std::slice::from_ref).collect();
        let layer = cell.layer_id();
        let first = ctx.graphics(|g| g.get(layer).map_or(0, |l| l.next_idx().0));
        let ((inner, mut size), notes) = layout::cell_notes(&ctx, || {
            content_ui(&mut cell, slot.id, &chain, self.state, |ui| {
                content_scope(ui, &look, |ui| {
                    let inner = add(ui);
                    (inner, ui.min_rect().size())
                })
                .inner
            })
        });
        // egui does not paint text outside the clip: only a row in full view
        // tells what its content is.
        let in_view = self.ui.clip_rect().y_range();
        let in_view = in_view.contains(slot.rect.top()) && in_view.contains(slot.rect.bottom());
        let painted = in_view.then(|| layout::content_hash(&ctx, layer, first));
        // A line box is never lower than the line height.
        size.y = size.y.max(line);
        let content = match prev {
            None => {
                self.table.redo = true;
                Content::measured(size, offered, notes)
            }
            Some(prev) => {
                let content = prev.shown(size, offered, notes, painted, frame);
                self.table.repaint |= content.changed_in(frame);
                let room = slot.inner.width();
                let moved = (content.width_in(room) - prev.width_in(room)).abs();
                self.table.redo |= (size.y - prev.size.y).abs() > TOLERANCE
                    || (slot.align != Align::Min && moved > TOLERANCE);
                content
            }
        };
        self.next.cells[slot.columns.start] = Some(content);
        self.measured(&slot, content.size);
        Some(InnerResponse::new(inner, response))
    }

    fn text_cell(&mut self, kind: Kind, text: WidgetText) -> Option<Response> {
        let slot = self.next_slot(kind, 1)?;
        let looks = self.table.looks.clone();
        let look = TextLook::resolve(self.ui, &looks.text(self.part, kind), self.state);
        // Text has its size before it is placed: no pass to measure it.
        let block = look.layout(self.ui, text.clone(), TextWrapMode::Extend, f32::INFINITY);
        let line = look.line_height();
        let size = Vec2::new(block.size().x, block.size().y.max(line));
        let mut cell = self.cell_ui(&slot, Some(Content::sized(size)), line);
        let chain = looks.chain(self.part, kind);
        let chain: Vec<_> = chain.iter().map(std::slice::from_ref).collect();
        let response = part_ui(&mut cell, slot.id, &chain, self.state, |ui| {
            look.label(ui, text, TextWrapMode::Extend)
        });
        self.measured(&slot, size);
        Some(response)
    }

    /// The place of the next cell, over `span` columns; `None` behind the
    /// last column. It counts there too, for the check at the row's end.
    fn next_slot(&mut self, kind: Kind, span: usize) -> Option<Slot> {
        debug_assert!(span > 0, "a table cell spans one column or more");
        let first = self.column;
        self.column += span.max(1);
        let table = &*self.table;
        let columns = first..self.column.min(table.columns.len());
        let column = table.columns.get(first)?;

        let recipe = [table.looks.cell(kind)];
        let pad = |f| pick_len(&recipe, f, self.state);
        let right = if columns.len() == 1 && column.is_checkbox() {
            0.0
        } else {
            pad(|r| &r.pad_right)
        };
        let width: f32 = columns.clone().map(|c| table.widths[c]).sum();
        let rect = Rect::from_min_size(
            egui::pos2(self.cells.left() + table.lefts[first], self.cells.top()),
            Vec2::new(width, self.cells.height()),
        );
        let padding = [
            pad(|r| &r.pad_top),
            right,
            pad(|r| &r.pad_bottom),
            pad(|r| &r.pad_left),
        ];
        let [top, right, bottom, left] = padding;
        let min = rect.min + Vec2::new(left, top);
        let max = rect.max - Vec2::new(right, bottom);
        let align = column.alignment().unwrap_or_else(|| {
            match pick(&recipe, |r| &r.text_align, self.state) {
                Some(TextAlign::Center) => Align::Center,
                Some(TextAlign::Right) => Align::Max,
                Some(TextAlign::Left) | None => Align::Min,
            }
        });
        Some(Slot {
            id: self.key.with(first),
            kind,
            columns,
            align,
            rect,
            padding,
            inner: Rect::from_min_max(min, max.max(min)),
        })
    }

    /// The `Ui` of the cell at `slot`, one line high, for content of
    /// `size`: centred on the row's height and aligned in the column.
    /// Content of unknown size is laid out in the table's room, not shown,
    /// to measure it: there text does not wrap and a filling widget takes
    /// its smallest width ([`capped_width`](crate::layout::capped_width)),
    /// the browser's max-content.
    fn cell_ui(&mut self, slot: &Slot, content: Option<Content>, line: f32) -> Ui {
        let inner = slot.inner;
        let mut builder = UiBuilder::new()
            .scope_id(slot.id)
            .layout(Layout::left_to_right(Align::Center));
        let (left, right, top) = if let Some(content) = content {
            let width = content.width_in(inner.width());
            let left = match slot.align {
                Align::Min => inner.left(),
                Align::Center => inner.center().x - width / 2.0,
                Align::Max => inner.right() - width,
            };
            let right = match slot.align {
                Align::Min => inner.right(),
                Align::Center | Align::Max => left + width,
            };
            (left, right, inner.center().y - content.size.y / 2.0)
        } else {
            builder = builder.sizing_pass();
            let right = inner.left() + self.table.measuring_room;
            (inner.left(), right, inner.top())
        };
        let rect = Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, top + line));
        let rect = rect.round_ui();
        let builder = layout::cell_builder(builder, content.is_none().then_some(rect.right()));
        let mut cell = self.ui.new_child(builder.max_rect(rect));
        if content.is_none() {
            hide(&mut cell);
        }
        cell
    }

    /// Notes the `size` of the content at `slot` for the next pass.
    fn measured(&mut self, slot: &Slot, size: Vec2) {
        let [top, right, bottom, left] = slot.padding;
        // A `height` on a table cell is its least height.
        let least = pick_len(
            &[self.table.looks.cell(slot.kind)],
            |r| &r.height,
            self.state,
        );
        let height = (top + size.y + bottom).max(least);
        let width = left + size.x + right;
        self.next.height = self.next.height.max(height);
        self.table.cell_width(slot.columns.clone(), width);
    }
}
