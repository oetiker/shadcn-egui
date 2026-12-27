//! A table's rows and cells.

use super::content::Content;
use super::{hide, node_bounds, Part, RowMemory, TableState, TOLERANCE};
use crate::components::shared::{
    content_ui, interaction_state, on_pixels, part_painter, part_ui, pressable,
    widget_info_with_role, ActivationKeys, RecipeBox,
};
use crate::components::text::{content_scope, TextLook};
use crate::layout;
use crate::style::{pick, pick_len, Recipe, State, TextAlign};
use egui::accesskit::{self, Role};
use egui::emath::GuiRounding as _;
use egui::{
    Align, Id, InnerResponse, Layout, Rect, Response, Sense, TextWrapMode, Ui, UiBuilder, Vec2,
    WidgetInfo, WidgetText,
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

/// The place of a row among the rows of its [`Part`], also among those that
/// are not drawn.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowInfo {
    pub(crate) index: u64,
    pub(crate) count: u64,
}

/// A row of a [`Table`](super::Table)'s body, from
/// [`TableUi::row`](super::TableUi::row): `t.row().show(|r| ..)`.
#[must_use = "Call .show(|r| ..)"]
pub struct TableRow<'a> {
    pub(super) ui: &'a mut Ui,
    pub(super) table: &'a mut TableState,
    pub(super) part: Part,
    pub(super) info: RowInfo,
    pub(super) selected: Option<bool>,
    pub(super) expanded: bool,
    pub(super) sense: Sense,
}

impl TableRow<'_> {
    /// Whether the app has selected the row (`data-state="selected"`): it
    /// is filled, and assistive technology hears that it is selected. A row
    /// that never gets this call counts as not selectable.
    #[inline]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }

    /// Whether the row's details are open, by a button in it or below it
    /// (upstream's `has-aria-expanded:`): it is filled as under the pointer.
    #[inline]
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    /// What the row reacts to; without this call, to nothing.
    ///
    /// A row that senses clicks is a Tab stop, with a focus ring inside its
    /// edge, and Enter clicks it:
    ///
    /// ```
    /// # egui::__run_test_ui(|ui| {
    /// use shadcn_egui::components::table::{Column, Table};
    /// let mut open = None;
    /// Table::new().columns([Column::auto()]).show(ui, |t| {
    ///     for id in ["INV001", "INV002"] {
    ///         let row = t.row().sense(egui::Sense::click()).show(|r| r.text(id));
    ///         if row.response.clicked() {
    ///             open = Some(id);
    ///         }
    ///     }
    /// });
    /// # });
    /// ```
    ///
    /// A widget in a cell takes its clicks for itself. The text of the
    /// cells gives them to the row, so it cannot be selected. Assistive
    /// technology names the row by its [`TableRowUi::text`] cells: a row of
    /// [`TableRowUi::cell`]s only has no name.
    #[inline]
    pub fn sense(mut self, sense: Sense) -> Self {
        self.sense = if sense.senses_click() {
            sense
        } else {
            // egui makes a widget that senses drags a Tab stop too, but no
            // key drags a row.
            sense - Sense::FOCUSABLE
        };
        self
    }

    /// Shows the row: `add` draws its cells, from the first column to the
    /// last. The response is the row's, over the table's whole width.
    ///
    /// Cells that do not add up to the table's columns fail a
    /// `debug_assert!`; a release build leaves missing cells empty and does
    /// not draw extra ones.
    pub fn show<R>(self, add: impl FnOnce(&mut TableRowUi<'_>) -> R) -> InnerResponse<R> {
        let Self {
            ui,
            table,
            part,
            info,
            selected,
            expanded,
            sense,
        } = self;
        table.enter(ui, part);
        table.next.counts[part as usize] += 1;
        let key = table.id.with((part, info.index));
        let row_index = table.row_index(part, info);

        let looks = table.looks.clone();
        // Header rows keep their line, as upstream's `[&_tr]:border-b` gives
        // it to each.
        let last = part != Part::Header && info.index + 1 == info.count;
        let row = [looks.row()];
        let context = State::NONE
            .with(State::SELECTED, selected == Some(true))
            .with(State::EXPANDED, expanded);
        let row_state = |last| looks.state(ui, context.with(State::LAST, last));
        let ctx = ui.ctx().clone();
        let row_box = |st| RecipeBox::resolve(&ctx, &looks.theme, &row, st);
        let st = row_state(last);
        let [line_top, _, line_bottom, _] = row_box(st).border_widths();
        if table.measuring && last && info.index > 0 {
            // The first pass takes each row for the last one: the row
            // before this one was not, and has a line.
            let [_, _, line, _] = row_box(row_state(false)).border_widths();
            ui.add_space(line - line_bottom);
        }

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
        // Before the cells: a widget in one of them lies above the row and
        // takes the pointer.
        let mut response = ui.interact(rect, key, sense);
        pressable(&mut response, ActivationKeys::Enter);
        let hovered = response.enabled() && is_under_pointer(ui, rect);
        // Not egui's `hovered`: it reaches a few points past the edge of a
        // clickable row, and ends over a widget in it.
        let st = interaction_state(&looks.theme, &response, st)
            .without(State::HOVER)
            .with(State::HOVER, hovered);
        widget_info_with_role(&response, Role::Row, || WidgetInfo::new(Role::Row));
        ui.ctx().accesskit_node_builder(key, |node| {
            node.set_row_index(row_index);
            if let Some(selected) = selected {
                node.set_selected(selected);
            }
        });
        let mut row_box = row_box(st);
        if !table.measuring {
            // The measuring pass has the rows in other places: what the
            // pointer is over there starts no fade.
            row_box = row_box.transitioned(ui.ctx(), key, &row, st);
        }
        let chain: [&[&Recipe]; 3] = [&row, &[looks.part(part)], &[looks.table()]];
        let painter = part_painter(ui, key, &chain, st);
        row_box.paint(&painter, on_pixels(ui.ctx(), rect));

        let mut row_ui = ui.new_child(
            UiBuilder::new()
                .scope_id(key.with("ui"))
                .accessibility_parent(key)
                .max_rect(rect)
                .layout(Layout::top_down(Align::Min)),
        );
        // The table's own `Ui` stacks rows without a gap.
        row_ui.spacing_mut().item_spacing = table.spacing;
        // `whitespace-nowrap` of the head and the cell.
        row_ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
        if sense.interactive() {
            // Selectable text would take the row's clicks.
            row_ui.style_mut().interaction.selectable_labels = false;
        }
        let columns = table.columns.len();
        let mut row = TableRowUi {
            ui: &mut row_ui,
            key,
            part,
            row_index,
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
            names: Vec::new(),
            table,
        };
        let inner = add(&mut row);
        let (filled, next, names) = (row.column, row.next, row.names);
        debug_assert!(
            filled == columns,
            "a table row fills its {columns} columns, this one filled {filled}"
        );
        if sense.senses_click() {
            // What the focus lands on has a name: the row's texts.
            ui.ctx()
                .accesskit_node_builder(key, |node| node.set_labelled_by(names));
        }
        if st.contains(State::FOCUS_VISIBLE) {
            looks.focus_ring(&painter, on_pixels(ui.ctx(), rect), st);
        }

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

/// Whether CSS's `:hover` matches the row `rect`: the pointer is on it or on
/// a widget in it. On the edge between two rows it is on the lower one.
fn is_under_pointer(ui: &Ui, rect: Rect) -> bool {
    // egui keeps the place of a pointer that left the window for one more
    // pass.
    let place = |i: &egui::InputState| i.pointer.interact_pos().filter(|_| i.pointer.has_pointer());
    let Some(mut pos) = ui.input(place) else {
        return false;
    };
    if let Some(from_global) = ui.ctx().layer_transform_from_global(ui.layer_id()) {
        pos = from_global * pos;
    }
    pos.y < rect.bottom() && ui.rect_contains_pointer(rect)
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
    /// The row's place in the table, from 0.
    row_index: usize,
    state: State,
    /// The row without its lines: the cells' height.
    cells: Rect,
    /// The column the next cell starts in.
    column: usize,
    /// Each cell's content in the previous pass, by the column
    /// the cell starts in, and what this pass measures.
    prev: Vec<Option<Content>>,
    next: RowMemory,
    /// The accessibility nodes of the row's texts.
    names: Vec<accesskit::NodeId>,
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
        let name = response.id.accesskit_id();
        self.ui
            .ctx()
            .accesskit_node_builder(slot.id, |node| node.push_labelled_by(name));
        self.names.push(name);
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
        let role = match slot.kind {
            Kind::Head => Role::ColumnHeader,
            Kind::Cell => Role::Cell,
        };
        let mut builder = UiBuilder::new()
            .scope_id(slot.id)
            .accessibility_role(role)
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
        cell.ctx().accesskit_node_builder(slot.id, |node| {
            node.set_row_index(self.row_index);
            node.set_column_index(slot.columns.start);
            if slot.columns.len() > 1 {
                node.set_column_span(slot.columns.len());
            }
            node.set_bounds(node_bounds(slot.rect));
        });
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
