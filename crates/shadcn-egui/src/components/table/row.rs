//! A table's rows and cells.

use super::columns::covered;
use super::content::{Content, Painted};
use super::drag;
use super::memory::{CellMemory, RowMemory};
use super::tab_order::TabOrder;
use super::{hide, node_bounds, Part, TableState, TOLERANCE};
use crate::components::shared::{
    content_ui, interaction_state, on_pixels, part_painter, part_ui, pressable,
    widget_info_with_role, ActivationKeys, RecipeBox,
};
use crate::components::text::{content_scope, TextLook};
use crate::layout;
use crate::style::{pick, pick_len, Recipe, State, TextAlign};
use egui::accesskit::{self, Role};
use egui::emath::GuiRounding as _;
use egui::layers::ShapeIdx;
use egui::text_edit::TextEditState;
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
    /// The id its measures, its fade and its cells belong to.
    pub(super) key: Id,
    /// Its place in a windowed body, where all rows have one height; other
    /// rows follow the one before and are as high as their cells.
    pub(super) slot: Option<Rect>,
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
            key,
            slot,
            selected,
            expanded,
            sense,
        } = self;
        table.enter(ui, part);
        if slot.is_none() {
            table.next.counts[part as usize] += 1;
        }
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
        // Text in the last row of a windowed body stands as in the others,
        // which have a line below it.
        let below = match slot {
            Some(_) => row_box(row_state(false)).border_widths()[2],
            None => line_bottom,
        };
        if slot.is_none() && table.measuring && last && info.index > 0 {
            // The first pass takes each row for the last one: the row
            // before this one was not, and has a line.
            let [_, _, line, _] = row_box(row_state(false)).border_widths();
            ui.add_space(line - line_bottom);
        }

        // The row is as high as its cells were in the previous pass, so
        // its rectangle is known before they run; a new row starts with
        // the height of a line of text.
        let prev = table.prev.rows.remove(&key);
        let pass = ui.ctx().cumulative_pass_nr();
        let born = prev.as_ref().map_or(pass, |row| row.born);
        // A row that was scrolled away and comes back is a new one: it does
        // not fade from the look it had.
        let fade = if slot.is_some() { key.with(born) } else { key };
        let height = prev
            .as_ref()
            .map_or_else(|| looks.line_row(ui, part, st), |row| row.height);
        let origin = egui::pos2(ui.max_rect().left(), ui.cursor().top());
        let rect_of = |cells: f32| {
            let size = Vec2::new(table.width, line_top + cells + line_bottom);
            Rect::from_min_size(origin, size).round_ui()
        };
        let mut rect = slot.unwrap_or_else(|| rect_of(height));
        let clip = ui.clip_rect();
        let beside = slot.is_some() && (rect.bottom() <= clip.top() || rect.top() >= clip.bottom());
        // Before the cells: a widget in one of them lies above the row and
        // takes the pointer.
        let mut tab = table
            .moved
            .then(|| TabOrder::begin(ui, key, table.id.with("tab"), table.order.clone()));
        let start = tab.as_ref().map(|tab| tab.start(&ctx));
        let mut response = ui.interact(rect, key, sense);
        if let Some((tab, start)) = tab.as_mut().zip(start) {
            tab.note(&ctx, 0..0, &start);
        }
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
            row_box = row_box.transitioned(ui.ctx(), fade, &row, st);
        }
        let chain: [&[&Recipe]; 3] = [&row, &[looks.part(part)], &[looks.table()]];
        let painter = part_painter(ui, fade, &chain, st);
        row_box.paint(&painter, on_pixels(ui.ctx(), rect));

        let mut row_ui = ui.new_child(
            UiBuilder::new()
                .scope_id(key.with("ui"))
                .accessibility_parent(key)
                .max_rect(rect)
                .layout(Layout::top_down(Align::Min)),
        );
        if slot.is_some() {
            row_ui.set_clip_rect(clip.intersect(rect));
        }
        // The table's own `Ui` stacks rows without a gap.
        row_ui.spacing_mut().item_spacing = table.spacing;
        // `whitespace-nowrap` of the head and the cell.
        row_ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
        if sense.interactive() {
            // Selectable text would take the row's clicks.
            row_ui.style_mut().interaction.selectable_labels = false;
        }
        let columns = table.columns.len();
        let discards = |ctx: &egui::Context| ctx.output(|o| o.request_discard_reasons.len());
        let before = discards(ui.ctx());
        let mut row = TableRowUi {
            ui: &mut row_ui,
            key,
            part,
            row_index,
            state: st,
            cells: Rect::from_min_max(
                rect.min + Vec2::new(0.0, line_top),
                rect.max - Vec2::new(0.0, below),
            ),
            windowed: slot.is_some(),
            beside,
            unsure: false,
            column: 0,
            prev: prev.map(|row| row.cells).unwrap_or_default(),
            next: RowMemory {
                height: 0.0,
                born,
                cells: vec![None; columns],
            },
            names: Vec::new(),
            nodes: Vec::new(),
            tab,
            table,
        };
        let inner = add(&mut row);
        if beside && !row.table.measuring && discards(row.ctx()) > before {
            // A widget that is new, as an Alert, wants another pass before
            // it is seen. Nobody sees this row: the next frame is that pass.
            row.ctx()
                .output_mut(|o| o.request_discard_reasons.truncate(before));
            row.table.repaint = true;
        }
        let room = row.cells.height();
        let (filled, next, unsure) = (row.column, row.next, row.unsure);
        let (mut names, nodes) = (row.names, row.nodes);
        if let Some(tab) = row.tab {
            tab.end(&ctx);
        }
        debug_assert!(
            filled == columns,
            "a table row fills its {columns} columns, this one filled {filled}"
        );
        table.window.unsure |= unsure;
        if table.moved {
            read_as_shown(&row_ui, nodes);
            names.sort_by_key(|name| name.0);
        }
        if sense.senses_click() {
            // What the focus lands on has a name: the row's texts.
            let names: Vec<_> = names.into_iter().map(|name| name.1).collect();
            ui.ctx()
                .accesskit_node_builder(key, |node| node.set_labelled_by(names));
        }
        if st.contains(State::FOCUS_VISIBLE) {
            looks.focus_ring(&painter, on_pixels(ui.ctx(), rect), st);
        }

        let measured = next.height;
        if slot.is_some() {
            let pixel = 1.0 / ui.pixels_per_point(); // behaviour-ok: one device pixel of rounding
            debug_assert!(
                unsure || table.measuring || measured <= room + pixel,
                "a row's content is {measured} points high, its table's rows leave it {room}: \
                 give `Table::row_height` the height of the tallest"
            );
        } else if table.measuring {
            // Not shown: only the space the row takes counts.
            let size = Vec2::new(table.width, line_top + measured + line_bottom);
            rect = Rect::from_min_size(origin, size).round_ui();
            response.rect = rect;
        } else if (measured - height).abs() > TOLERANCE {
            table.redo = true;
        }
        table.next.rows.insert(key, next);
        if slot.is_none() {
            ui.advance_cursor_after_rect(rect);
        }
        InnerResponse::new(inner, response)
    }
}

/// Puts the accessibility `nodes` of the cells in the `Ui` of a row into the
/// order of their places: they came in the order of the calls. What an app put
/// beside them stays where it is.
fn read_as_shown(row: &Ui, mut nodes: Vec<(usize, accesskit::NodeId)>) {
    nodes.sort_by_key(|node| node.0);
    row.ctx().accesskit_node_builder(row.unique_id(), |parent| {
        let mut children = parent.children().to_vec();
        let cells = children
            .iter_mut()
            .filter(|child| nodes.iter().any(|node| node.1 == **child));
        for (child, node) in cells.zip(&nodes) {
            *child = node.1;
        }
        parent.set_children(children);
    });
}

/// The text field in `rect` that has the focus, with its state.
fn focused_field(ctx: &egui::Context, rect: Rect) -> Option<(Id, TextEditState)> {
    let id = ctx.memory(|m| m.focused())?;
    let field = ctx.read_response(id)?.rect;
    if !rect.intersects(field) {
        return None;
    }
    Some((id, TextEditState::load(ctx, id)?))
}

/// What the widgets of `layer` from the `first` on react to: it tells a
/// slider from a progress bar, which paint no text and both fill their room.
fn senses(ctx: &egui::Context, layer: egui::LayerId, first: usize) -> Vec<u8> {
    ctx.viewport(|v| {
        let widgets = v.this_pass.widgets.get_layer(layer).skip(first);
        let senses = widgets.map(|widget| widget.sense);
        senses
            .filter(|s| s.interactive())
            .map(|s| s.bits())
            .collect()
    })
}

/// Whether the pointer is held, or was released in this frame: a widget that
/// is measured then would take the pointer's place for a value. egui tells of
/// a release in the frame's first pass only.
pub(super) fn pointer_held(ctx: &egui::Context) -> bool {
    ctx.current_pass_index() > 0 || ctx.input(|i| i.pointer.any_down() || i.pointer.any_released())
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
    pub(super) table: &'a mut TableState,
    key: Id,
    pub(super) part: Part,
    /// The row's place in the table, from 0.
    row_index: usize,
    pub(super) state: State,
    /// The row without its lines: the cells' height.
    cells: Rect,
    /// A row of a windowed body.
    windowed: bool,
    /// It is drawn, but outside the view.
    pub(super) beside: bool,
    /// A cell's content is hidden, or not laid out as it needs to be.
    unsure: bool,
    /// The column the next cell starts in.
    column: usize,
    /// Each cell's content in the previous pass, by the column
    /// the cell starts in, and what this pass measures.
    prev: Vec<Option<CellMemory>>,
    next: RowMemory,
    /// The accessibility nodes of the row's texts, by their places on the
    /// screen.
    names: Vec<(usize, accesskit::NodeId)>,
    /// Where columns moved: the nodes of the cells, by their places.
    nodes: Vec<(usize, accesskit::NodeId)>,
    /// Where columns moved: Tab goes as they stand.
    tab: Option<TabOrder>,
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
pub(super) struct Slot {
    pub(super) id: Id,
    kind: Kind,
    /// The declared columns it was called for, some of them hidden perhaps.
    declared: Range<usize>,
    /// The places on the screen it takes.
    places: Range<usize>,
    pub(super) align: Align,
    /// The cell's box, its padding (top, right, bottom, left) and what
    /// that leaves.
    rect: Rect,
    pub(super) padding: [f32; 4],
    pub(super) inner: Rect,
}

impl TableRowUi<'_> {
    /// A column's heading (`Table.Head`, a `<th>`). `None` where the column
    /// is hidden ([`Table::view`](super::Table::view)). A
    /// [`TableHead`](super::TableHead) can also sort and filter.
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
    /// release, and with a text field in the cell that has the focus in the
    /// next frame without input. In that frame the field's cursor and
    /// selection are put back after `add` to what they were before it: one
    /// that `add` sets itself (`TextEditState::store`) is lost there, so set
    /// it again in the frame after. An egui widget that caps itself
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
    /// With hidden or moved columns it starts at the leftmost visible one of
    /// them and covers those of them that stand together from there; the places
    /// of the others stay empty. `None` when all of them are hidden.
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
        let prev = self.prev.get(slot.declared.start).copied().flatten();
        let prev = prev.filter(|cell| cell.span == slot.declared.len());
        let prev = prev.map(|cell| cell.content);
        // A slider would take its value from the place it has in the
        // measuring pass: none while the pointer is held or released, nor
        // later in that frame, where egui no longer tells the release.
        let down = ctx.input(|i| i.pointer.any_down());
        let held = pointer_held(&ctx);
        let stale = prev.is_some_and(|content| content.is_stale(frame));
        // A text field scrolls its text to its cursor, within the width it has:
        // that of the measuring pass would leave the text elsewhere. The field
        // the user types in gets its state back after it, so it is measured in
        // a frame without events, which would change that state.
        let field = if stale || prev.is_none() {
            focused_field(&ctx, slot.rect)
        } else {
            None
        };
        let typed = field.is_some() && ctx.input(|i| !i.events.is_empty());
        // Rows that move bring new content into view in each frame: it is
        // measured when they stand still, in one pass for all of them.
        let waits = held || self.table.window.moving || typed;
        self.table.repaint |= stale && waits && !down;
        // A row that comes into a windowed body is measured beside the
        // view, where nobody misses it. One that is in view at once is
        // shown with the columns as they are, unless one of these is new.
        let measures = self.table.measuring || self.table.renews;
        let comes = self.windowed && !measures && prev.is_none();
        let at_once = comes && (held || !self.beside);
        let prev = prev.filter(|_| waits || !stale);
        let looks = self.table.looks.clone();
        let look = TextLook::resolve(self.ui, &looks.text(self.part, slot.kind), self.state);
        let line = look.line_height();
        let response = self
            .ui
            .interact(slot.rect, slot.id.with("cell"), Sense::hover());
        let laid_out = prev.or(at_once.then(|| Content::unknown(line)));
        let mut cell = self.cell_ui(&slot, laid_out, line);
        let offered = cell.max_rect().width();
        let chain = looks.chain(self.part, slot.kind);
        let chain: Vec<_> = chain.iter().map(std::slice::from_ref).collect();
        let layer = cell.layer_id();
        let first = ctx.graphics(|g| g.get(layer).map_or(0, |l| l.next_idx().0));
        let widgets = ctx.viewport(|v| v.this_pass.widgets.get_layer(layer).count());
        let start = self.tab.as_ref().map(|tab| tab.start(&ctx));
        let ((inner, mut size), notes) = layout::cell_notes(&ctx, || {
            content_ui(&mut cell, slot.id, &chain, self.state, |ui| {
                content_scope(ui, &look, |ui| {
                    let inner = add(ui);
                    (inner, ui.min_rect().size())
                })
                .inner
            })
        });
        if let Some((id, state)) = field.filter(|_| laid_out.is_none() && !typed) {
            state.store(&ctx, id);
        }
        if let Some((tab, start)) = self.tab.as_mut().zip(start) {
            tab.note(&ctx, slot.declared.clone(), &start);
        }
        // egui does not paint text outside the clip: only a row in full view
        // tells what its content is, and only against one that was cut off
        // at the same places sideways.
        let view = self.ui.clip_rect();
        let rows = view.y_range();
        let in_view = rows.contains(slot.rect.top()) && rows.contains(slot.rect.bottom());
        let hash = in_view.then(|| layout::content_hash(&ctx, layer, first));
        let painted = hash.flatten().map(|hash| Painted {
            hash: egui::util::hash((hash, senses(&ctx, layer, widgets))),
            cut: [
                (view.left() - slot.rect.left()).max(0.0),
                (slot.rect.right() - view.right()).max(0.0),
            ],
        });
        // A line box is never lower than the line height.
        size.y = size.y.max(line);
        let grows = |c: &usize| !self.table.columns[*c].is_exact();
        let grows = self.table.order[slot.places.clone()].iter().any(grows);
        let content = match prev {
            None if at_once => {
                let pixel = 1.0 / ctx.pixels_per_point(); // behaviour-ok: one device pixel of rounding
                let too_high = size.y > slot.inner.height() + pixel;
                let content =
                    Content::first_shown(size, offered, notes, painted, grows, too_high, frame);
                let changed = content.changed_in(frame);
                self.table.repaint |= changed;
                self.unsure |= changed;
                let room = slot.inner.width();
                let left = (room - content.width_in(room)) * slot.align.to_factor();
                let up = (size.y - line) / 2.0; // behaviour-ok: half of what is higher than its line
                let by = Vec2::new(left, -up).round_to_pixels(ctx.pixels_per_point());
                // Its place depends on its size: the widgets stand there from
                // the next pass on, their picture does at once.
                self.table.repaint |= by != Vec2::ZERO;
                ctx.graphics_mut(|g| {
                    let list = g.entry(layer);
                    for shape in first..list.next_idx().0 {
                        list.mutate_shape(ShapeIdx(shape), |s| s.shape.translate(by));
                    }
                });
                content
            }
            None => {
                self.table.redo |= !comes;
                self.unsure = true;
                Content::measured(size, offered, notes)
            }
            Some(prev) => {
                let content = prev.shown(size, offered, notes, painted, grows, frame);
                self.table.repaint |= content.changed_in(frame);
                // Out of view there is nothing to look at: it waits.
                self.table.repaint |= painted.is_some() && content.is_doubtful();
                self.table.repaint |= content.is_untold();
                self.unsure |= content.is_pending();
                let room = slot.inner.width();
                let moved = (content.width_in(room) - prev.width_in(room)).abs();
                self.table.redo |= (size.y - prev.size.y).abs() > TOLERANCE
                    || (slot.align != Align::Min && moved > TOLERANCE);
                content
            }
        };
        self.next.cells[slot.declared.start] = Some(CellMemory {
            span: slot.declared.len(),
            content,
        });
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
        let chain = looks.chain(self.part, kind);
        let chain: Vec<_> = chain.iter().map(std::slice::from_ref).collect();
        let state = self.state;
        let (response, ()) = self.sized_cell(&slot, size, line, None, |ui| {
            let label = |ui: &mut Ui| look.label(ui, text, TextWrapMode::Extend);
            (part_ui(ui, slot.id, &chain, state, label), ())
        });
        Some(response)
    }

    /// The cell at `slot` with content whose `size` is known before it is
    /// drawn: it needs no pass to measure it. `add` gives the response of the
    /// widget that names the cell, and gets a `Ui` as wide as the content.
    ///
    /// A head that can be dragged is so up to `grip`, counted from where the
    /// content begins, or all of it.
    pub(super) fn sized_cell<R>(
        &mut self,
        slot: &Slot,
        size: Vec2,
        line: f32,
        grip: Option<f32>,
        add: impl FnOnce(&mut Ui) -> (Response, R),
    ) -> (Response, R) {
        let mut cell = self.cell_ui(slot, Some(Content::sized(size)), line);
        let ctx = cell.ctx().clone();
        let column = slot.declared.start;
        if self.table.grips
            && slot.kind == Kind::Head
            && self.part == Part::Header
            && drag::is_grip(&self.table.columns[column])
        {
            let mut rect = slot.rect;
            if let Some(grip) = grip {
                rect.max.x = cell.max_rect().left() + grip;
            }
            // Selectable text would take the drag.
            cell.style_mut().interaction.selectable_labels = false;
            // It goes with the column, wherever that is declared.
            let id = self.key.with(("drag", self.table.columns[column].key()));
            let drag = drag::grip(&cell, rect, id, self.table.id, column);
            self.table.drag = self.table.drag.or(drag);
        }
        let start = self.tab.as_ref().map(|tab| tab.start(&ctx));
        let (response, inner) = add(&mut cell);
        if let Some((tab, start)) = self.tab.as_mut().zip(start) {
            tab.note(&ctx, slot.declared.clone(), &start);
        }
        let name = response.id.accesskit_id();
        ctx.accesskit_node_builder(slot.id, |node| node.push_labelled_by(name));
        self.names.push((slot.places.start, name));
        self.measured(slot, size);
        (response, inner)
    }

    /// The place of the next cell, over `span` columns; `None` where they
    /// are hidden or behind the last one. It counts there too, for the check at
    /// the row's end.
    pub(super) fn next_slot(&mut self, kind: Kind, span: usize) -> Option<Slot> {
        debug_assert!(span > 0, "a table cell spans one column or more");
        let first = self.column;
        self.column += span.max(1);
        let table = &*self.table;
        let declared = first..self.column;
        let Some(places) = covered(&table.order, declared.clone()) else {
            // A hidden cell comes back with the size it had.
            if let Some(cell) = self.next.cells.get_mut(first) {
                *cell = self.prev.get(first).copied().flatten();
            }
            return None;
        };
        let columns = &table.order[places.clone()];
        let column = &table.columns[columns[0]];

        let recipe = [table.looks.cell(kind)];
        let pad = |f| pick_len(&recipe, f, self.state);
        let right = if columns.len() == 1 && column.is_checkbox() {
            0.0
        } else {
            pad(|r| &r.pad_right)
        };
        let width: f32 = columns.iter().map(|&c| table.widths[c]).sum();
        let rect = Rect::from_min_size(
            egui::pos2(
                self.cells.left() + table.lefts[columns[0]],
                self.cells.top(),
            ),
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
            declared,
            places,
            align,
            rect,
            padding,
            inner: Rect::from_min_max(min, max.max(min)),
        })
    }

    /// Whether the column of the cell at `slot` has an exact width.
    pub(super) fn is_exact(&self, slot: &Slot) -> bool {
        let columns = &self.table.order[slot.places.clone()];
        columns.iter().all(|&c| self.table.columns[c].is_exact())
    }

    /// The `Ui` of the cell at `slot`, one line high, for content of
    /// `size`: centred on the row's height and aligned in the column.
    /// Content of unknown size is laid out in the table's room, not shown,
    /// to measure it: there text does not wrap and a filling widget takes
    /// its smallest width ([`capped_width`](crate::layout::capped_width)),
    /// the browser's max-content.
    pub(super) fn cell_ui(&mut self, slot: &Slot, content: Option<Content>, line: f32) -> Ui {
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
        if self.table.moved {
            let node = (slot.places.start, slot.id.accesskit_id());
            self.nodes.push(node);
        }
        cell.ctx().accesskit_node_builder(slot.id, |node| {
            node.set_row_index(self.row_index);
            node.set_column_index(slot.places.start);
            if slot.places.len() > 1 {
                node.set_column_span(slot.places.len());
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
        self.table.cell_width(slot.places.clone(), width);
    }
}
