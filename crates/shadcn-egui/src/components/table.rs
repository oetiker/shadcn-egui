//! shadcn Table, ported from shadcn-svelte `ui/table/*.svelte` at
//! `tools/stylegen/PIN`: styled `<table>` elements without behaviour of
//! their own. Text size, padding, the head's height, lines and fills come
//! from the style's `cn-table*` recipes.
//!
//! The columns are the browser's automatic table layout ([`Column`]): a
//! column is as wide as its widest cell, and room that is left is shared
//! out. Those widths, like the rows' heights, come from the previous pass,
//! as in [`egui::Grid`]; a table's first pass measures and is not shown.
//!
//! Upstream's `border-collapse` puts half of a row's line in the row above
//! it. Here the line belongs to the row whole, inside its lower edge; the
//! lines land on the same pixels.

mod columns;
mod content;
mod drag;
mod head;
mod list;
mod memory;
mod menu;
mod remote;
mod row;
mod store;
mod tab_order;
mod view;

pub use columns::Column;
pub use head::{SortState, TableHead, TableHeadOutput};
pub use menu::TableColumnsMenu;
pub use remote::RemoteRow;
pub(crate) use row::RowInfo;
pub use row::{TableRow, TableRowUi};
pub use store::{
    ListId, RemoteRows, RequestId, RequestKind, RowAnchor, RowChange, RowFailure, RowRequest,
    RowWindow,
};
#[doc(hidden)]
pub use store::{RowsFrame, RowsShown};
pub use view::TableView;

use crate::components::scroll_area::{scrolls_down, stop_id, ScrollArea};
use crate::components::shared::{node_bounds, on_pixels, part_painter, part_ui, RecipeBox};
use crate::components::text::TextLook;
use crate::kept;
use crate::layout;
use crate::style::app::{default_variant, Resolved};
use crate::style::{pick, pick_len, Prop, Recipe, State, Style};
use crate::Theme;
use egui::accesskit::{self, Role};
use egui::layers::ShapeIdx;
use egui::{
    Align, CornerRadius, Id, IdSalt, InnerResponse, Layout, Painter, Rect, Sense, Shape, Stroke,
    StrokeKind, TextWrapMode, Ui, UiBuilder, Vec2, WidgetText,
};
use memory::Memory;
use row::Kind;
use std::fmt::Debug;
use std::hash::Hash;
use std::ops::{Deref, DerefMut, Range};
use std::rc::Rc;

default_variant!(
    /// The table's variant: upstream has none, so only app variants
    /// ([`TableVariant::app`]) differ from `Default`.
    TableVariant,
    /// The table's recipes an app variant's edit changes.
    TableRecipes {
        /// `data-slot="table-container"`: the box around the table, which
        /// scrolls sideways.
        table_container,
        /// `data-slot="table"`: the table, without its caption.
        table,
        /// `data-slot="table-header"`: the header rows together.
        table_header,
        /// `data-slot="table-body"`: the body rows together.
        table_body,
        /// `data-slot="table-footer"`: the footer rows together.
        table_footer,
        /// `data-slot="table-row"`: a row of any part.
        table_row,
        /// `data-slot="table-head"`: a column's heading.
        table_head,
        /// `data-slot="table-cell"`: a cell of the body or the footer.
        table_cell,
        /// `data-slot="table-caption"`: the text below the table.
        table_caption,
    }
);

/// A size that changes by less from one pass to the next has not changed.
const TOLERANCE: f32 = 0.01; // behaviour-ok: float tolerance, not a design token

/// A shadcn table: a header, rows and a footer in shared columns.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use shadcn_egui::components::badge::Badge;
/// use shadcn_egui::components::table::{Column, Table};
///
/// let invoices = [("INV001", "Paid", "$250.00"), ("INV002", "Pending", "$150.00")];
/// Table::new()
///     .columns([
///         Column::exact(100.0),
///         Column::auto(),
///         Column::auto().align(egui::Align::Max),
///     ])
///     .caption("A list of your recent invoices.")
///     .show(ui, |t| {
///         t.header(|r| {
///             r.head("Invoice");
///             r.head("Status");
///             r.head("Amount");
///         });
///         for (id, status, amount) in invoices {
///             t.row().show(|r| {
///                 r.text(id);
///                 r.cell(|ui| ui.add(Badge::new(status)));
///                 r.text(amount);
///             });
///         }
///         t.footer(|r| {
///             r.cell_span(2, |ui| ui.label("Total"));
///             r.text("$400.00");
///         });
///     });
/// # });
/// ```
///
/// The table fills the width of its `Ui` (upstream's `w-full`) and scrolls
/// sideways where its columns need more. In unbounded room it is as wide
/// as its columns need.
///
/// It keeps its measures from pass to pass under an id made from the `Ui`'s
/// and the salt `"table"`: two tables in one `Ui` need [`Table::id_salt`].
/// An app that runs egui with a single pass per frame sees the table from
/// its second frame on, and a change of its content one frame late.
///
/// A long list goes into [`TableUi::rows`], which draws the rows in view
/// only and scrolls them between the header and the footer.
///
/// [`Table::view`] hides and moves columns, which the user does in a
/// [`TableColumnsMenu`] or by dragging a head, and a [`TableHead`] has a button
/// to sort by its column and one to filter it.
#[must_use = "Call .show(ui, |t| ..)"]
pub struct Table<'a> {
    columns: Vec<Column>,
    caption: Option<WidgetText>,
    variant: TableVariant,
    id_salt: IdSalt,
    height: Option<f32>,
    row_height: Option<f32>,
    scroll_to: Option<(usize, Option<Align>)>,
    view: Option<&'a mut TableView>,
}

impl Default for Table<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> Table<'a> {
    /// A table without columns; [`Table::columns`] gives it some.
    #[inline]
    pub fn new() -> Self {
        Self {
            columns: Vec::new(),
            caption: None,
            variant: TableVariant::Default,
            id_salt: IdSalt::new("table"),
            height: None,
            row_height: None,
            scroll_to: None,
            view: None,
        }
    }

    /// The columns, from left to right. Every row fills all of them.
    ///
    /// An app that declares other columns than in the frame before gives them
    /// a [`Column::id`] each: a column then keeps its width wherever it is
    /// declared, and only a new one is measured. Columns without an id are all
    /// measured again when their number changes, or one gets another alignment or
    /// its width in another way. Another number in [`Column::exact`] measures
    /// nothing, so it can follow the window's width.
    #[inline]
    pub fn columns(mut self, columns: impl IntoIterator<Item = impl Into<Column>>) -> Self {
        self.columns = columns.into_iter().map(Into::into).collect();
        self
    }

    /// The text below the table, centred (`Table.Caption`).
    #[inline]
    pub fn caption(mut self, text: impl Into<WidgetText>) -> Self {
        self.caption = Some(text.into());
        self
    }

    /// An app variant ([`TableVariant::app`]).
    #[inline]
    pub fn variant(mut self, variant: impl Into<TableVariant>) -> Self {
        self.variant = variant.into();
        self
    }

    /// A source for the table's id where a `Ui` holds more than one, as
    /// egui's `id_salt`; the default is `"table"`.
    #[inline]
    pub fn id_salt(mut self, salt: impl Hash + Debug) -> Self {
        self.id_salt = IdSalt::new(salt);
        self
    }

    /// The most height a table with [`TableUi::rows`],
    /// [`TableUi::rows_by_key`] or [`TableUi::remote_rows`] takes, its
    /// header, footer and caption included; without this call, what its `Ui`
    /// has left. The rows get what the other parts leave, and a table whose rows
    /// fit is lower.
    ///
    /// Give a table in a vertical scroll area its height: egui gives the
    /// content there the height of the view, so the table would take what the
    /// content above it leaves of the view, or one row where that is less. A
    /// `Ui` of infinite height needs this call: without it a `debug_assert!`
    /// fails, and a release build takes the window's height. A table of
    /// [`TableUi::row`]s is as high as its rows and ignores it.
    #[inline]
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// The height of every row of [`TableUi::rows`],
    /// [`TableUi::rows_by_key`] and [`TableUi::remote_rows`], its padding and
    /// its line included, rounded up to whole device pixels; without this call,
    /// that of a row with a line of text. Rows with widgets need it: in a
    /// style with small text even a badge is higher than a line, and content
    /// that is higher than the row is clipped, and fails a
    /// `debug_assert!`. [`TableUi::row`]s are as high as their cells and
    /// ignore it.
    #[inline]
    pub fn row_height(mut self, height: f32) -> Self {
        self.row_height = Some(height);
        self
    }

    /// Scrolls [`TableUi::rows`] or [`TableUi::rows_by_key`] to the row
    /// `index`, at once: to the top (`Align::Min`), the centre or the bottom of the view, or with `None`
    /// only as far as it takes to show the whole row. An index past the end
    /// means the last row. A table with [`TableUi::remote_rows`] fails a
    /// `debug_assert!`: there [`RemoteRows::scroll_to_row`] does this.
    ///
    /// Call it in the frame that is to scroll, not in every frame: the user
    /// could not scroll away. A table of [`TableUi::row`]s ignores it.
    #[inline]
    pub fn scroll_to_row(mut self, index: usize, align: Option<Align>) -> Self {
        self.scroll_to = Some((index, align));
        self
    }

    /// The order of the columns and those that are hidden, by
    /// [`Column::id`]: every column needs one of its own, which a
    /// `debug_assert!` checks.
    ///
    /// The rows do not change with the view: they give all cells in the
    /// declared order. The table puts each in its place and leaves out those of
    /// hidden columns, whose closures do not run. A column keeps its width when
    /// it moves or comes back, and Tab goes through the cells as they stand on
    /// the screen. Where a hidden column has the focus, nothing has it after
    /// that. Shift+Tab from the widget after the trigger of an open popup goes to
    /// the trigger, not back into the popup, where columns moved. Widgets that
    /// are put on the row's `Ui` outside its cells get no place in the Tab order
    /// of moved columns.
    ///
    /// The user moves a column by dragging its head with the mouse: by its text,
    /// its sort button or the space around them, not by its filter button. A line
    /// shows where the column would land, a table that is wider than its room
    /// scrolls when the pointer comes near its edge, and Escape ends the drag
    /// without a change. So the text of a head cannot be selected here, unless its
    /// column is not [`Column::movable`]. On a head a finger scrolls, as
    /// elsewhere in the table; for touch and the keyboard there is the
    /// [`TableColumnsMenu`].
    ///
    /// The table keeps the view for the time of [`Table::show`], so its closure
    /// cannot use it; change it before or after. A change before it shows at
    /// once, one after it in the next pass.
    ///
    /// To save the view, look at two responses: that of [`Table::show`] is
    /// `changed()` after a drag, that of the [`TableColumnsMenu`] after a change
    /// there.
    ///
    /// When the app declares its columns in another order, the view and the
    /// widths follow the ids; the focus and the state of the widgets in the cells
    /// stay with the declared place.
    #[inline]
    pub fn view(mut self, view: &'a mut TableView) -> Self {
        self.view = Some(view);
        self
    }

    /// Shows the table. `add` draws its parts in upstream's order: the
    /// header, the rows, the footer; any of them can be left out. Another
    /// order fails a `debug_assert!`.
    ///
    /// The response is the table's, and [`Response::changed`](egui::Response::changed)
    /// in the pass in which the user dropped a column at another place of the
    /// [`TableView`].
    pub fn show<R>(self, ui: &mut Ui, add: impl FnOnce(&mut TableUi<'_>) -> R) -> InnerResponse<R> {
        let Self {
            columns,
            caption,
            variant,
            id_salt,
            height,
            row_height,
            scroll_to,
            view,
        } = self;
        let order: Rc<[usize]> = match &view {
            Some(view) => {
                view::check_ids(&columns);
                view.screen_order(&columns).into()
            }
            None => (0..columns.len()).collect(),
        };
        let id = ui.make_persistent_id(id_salt);
        let theme = Theme::current(ui.ctx());
        let looks = Rc::new(Looks {
            variant: theme.resolve(variant),
            theme,
        });
        // An outer sizing pass may leave it as it is.
        let old = if ui.is_sizing_pass() {
            kept::get::<Memory>(ui.ctx(), id)
        } else {
            kept::take::<Memory>(ui.ctx(), id)
        };
        let body = old.as_ref().map(|old| old.body.clone());
        let held = row::pointer_held(ui.ctx());
        let declared = old
            .as_ref()
            .is_some_and(|old| Column::same(&columns, &old.columns));
        let prev = old
            .filter(|old| old.body.holds(ui.ctx()))
            .and_then(|old| match declared {
                true => Some(old),
                false => old.redeclared(&columns, held, ui.ctx().cumulative_frame_nr()),
            });
        let measuring = prev.is_none();
        let mut prev = prev.unwrap_or_default();
        prev.body = body.unwrap_or_default();
        // This pass measures what is new, and the next one shows it.
        let renews = !measuring && !held && !(declared && prev.has_measured(&order));
        // As `may_store` of the layout helpers: an outer sizing pass has a
        // room of its own and must not replace what a shown pass measured.
        let keeps = measuring || renews || !ui.is_sizing_pass();
        let names = if measuring {
            columns.as_slice().into()
        } else {
            prev.columns.clone()
        };
        // Columns that stand in for new ones until the pointer is released.
        let waits = !Column::same(&columns, &names);

        let st = looks.state(ui, State::NONE);
        let container = [looks.container()];
        let container_box = RecipeBox::resolve(ui.ctx(), &looks.theme, &container, st);
        let borders = container_box.border_widths();
        let pad = |f: fn(&Recipe) -> &Prop<f32>| pick_len(&container, f, st);
        let [top, right, bottom, left] = [
            borders[0] + pad(|r| &r.pad_top),
            borders[1] + pad(|r| &r.pad_right),
            borders[2] + pad(|r| &r.pad_bottom),
            borders[3] + pad(|r| &r.pad_left),
        ];

        let natural = natural_width(&columns, &order, &prev.content);
        let outer = outer_width(ui, left + natural + right);
        layout::wrap_block(ui, outer.min(ui.available_width()));
        let at = ui.available_rect_before_wrap();
        let room = at.width() - left - right;
        let width = outer - left - right;
        let widths = columns::widths(&columns, &order, &prev.content, width);

        let mut builder = UiBuilder::new()
            .scope_id(id)
            .max_rect(Rect::from_min_max(
                at.min + Vec2::new(left, top),
                egui::pos2((at.max.x - right).max(at.min.x + left), at.max.y),
            ))
            .layout(Layout::top_down(Align::Min));
        if measuring {
            builder = builder.sizing_pass();
        }
        let mut frame = ui.new_child(builder);
        if measuring {
            hide(&mut frame);
        }
        let window = list::Window {
            room: height.unwrap_or(at.height()) - top - bottom,
            // The content above the table may leave nothing of a scroll area's
            // view. What goes past the view can be scrolled to there, where the
            // area scrolls down; elsewhere it would push the footer out of the
            // table's room.
            least_row: height.is_none() && scrolls_down(ui),
            top: frame.cursor().top(),
            right: frame.max_rect().right().min(at.min.x + left + width),
            row_height,
            scroll_to: scroll_to.map(|(row, align)| (row as u64, align)),
            ..list::Window::default()
        };
        let back = RecipeBox::reserve(&frame);

        let mut state = TableState {
            id,
            looks: looks.clone(),
            lefts: left_edges(&order, &widths),
            widths,
            width,
            spacing: frame.spacing().item_spacing,
            measuring,
            measuring_room: if room.is_finite() {
                room
            } else {
                ui.ctx().content_rect().width()
            },
            next: Memory {
                columns: names,
                content: vec![0.0; columns.len()],
                ..Memory::default()
            },
            columns,
            moved: !order.is_sorted(),
            order,
            prev,
            spans: Vec::new(),
            open: None,
            rows: [0; 3],
            window,
            held,
            renews,
            redo: false,
            grips: view.is_some() && !measuring,
            drag: None,
            drop: None,
            repaint: waits && !ui.input(|i| i.pointer.any_down()),
        };
        if state.grips {
            drag::take_escape(ui.ctx(), id);
        }
        // Rows follow each other without a gap; cells get the caller's
        // spacing back.
        frame.spacing_mut().item_spacing.y = 0.0;
        let scrolls = |natural: f32| natural > room + TOLERANCE;
        let run = |ui: &mut Ui, state: &mut TableState| {
            let mut natural = natural;
            let slot = RecipeBox::reserve(ui);
            let min = ui.cursor().min;
            let inner = add(&mut TableUi { ui, table: state });
            state.close(ui);
            let max = egui::pos2(min.x + state.width, ui.cursor().top());
            let table = [looks.table()];
            looks.paint_behind(ui, slot, id, &[&table], Rect::from_min_max(min, max));
            if let Some((drag, view)) = state.drag.zip(view.as_deref()) {
                let rect = Rect::from_min_max(min, max);
                state.drop = drag::show(ui, state, view, drag, rect, scrolls(natural));
            }
            state.settle();
            // The first pass knows the table's width only now.
            let mut width = state.width;
            if measuring {
                natural = natural_width(&state.columns, &state.order, &state.next.content);
                width = width.max(natural);
            }
            // The scroll bar lies over the table's lower edge: over the
            // caption, or over rows that cannot scroll out from under it.
            let clear_bar = caption.is_some() || state.window.count > 0;
            // The caption names the view of the rows too, else what names the table.
            let mut name = ui.unique_id().accesskit_id();
            if let Some(text) = caption {
                name = looks.caption(ui, id, text, width).accesskit_id();
                // The caption is in the table's own node, as upstream's.
                ui.ctx()
                    .accesskit_node_builder(ui.unique_id(), |node| node.push_labelled_by(name));
            }
            if let Some(stop) = state.window.stop {
                name_view(ui.ctx(), stop, name);
            }
            if clear_bar && scrolls(natural) {
                ui.add_space(looks.scroll_bar(ui));
            }
            state.end_window(ui);
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Table);
                if !state.window.endless {
                    node.set_row_count(state.rows.iter().sum::<u64>() as usize);
                }
                if state.window.placeholders {
                    node.set_busy();
                }
                node.set_column_count(state.order.len());
                node.set_bounds(node_bounds(Rect::from_min_max(min, max)));
            });
            (inner, ui.cursor().top() - min.y, name)
        };
        let (inner, height, _) = if !measuring && scrolls(natural) {
            // The table's height is its own, whatever its `Ui` has left.
            frame.set_max_height(f32::INFINITY);
            let view = ScrollArea::horizontal().show(&mut frame, |ui| run(ui, &mut state));
            name_view(ui.ctx(), stop_id(view.id), view.inner.2);
            view.inner
        } else {
            run(&mut frame, &mut state)
        };

        // The first pass knows the columns' widths only now.
        let outer = if measuring {
            let natural = natural_width(&state.columns, &state.order, &state.next.content);
            outer_width(ui, left + natural + right)
        } else {
            outer
        };
        let size = Vec2::new(outer.min(layout::room_width(ui)), top + height + bottom);
        let rect = Rect::from_min_size(at.min, size);
        looks.paint_behind(&frame, back, id.with("container"), &[&container], rect);
        let mut response = layout::end_item(ui, frame, rect, Sense::hover());
        if let Some(((column, to), view)) = state.drop.zip(view) {
            let id = state.columns[column].key();
            if id.is_some_and(|id| view.move_column(&state.columns, id, to)) {
                response.mark_changed();
                // Shows the new order.
                another_pass(ui.ctx(), "a table's column was dropped");
            }
        }
        if keeps {
            state.keep_basis(ui.ctx());
            kept::set(ui.ctx(), id, state.next);
            if state.redo {
                another_pass(ui.ctx(), "a table's columns or rows changed");
            }
            if state.repaint {
                ui.ctx().request_repaint();
            }
        }
        InnerResponse::new(inner, response)
    }
}

/// Gives the Tab stop `stop` of a view of a table the name that the node `name`
/// has. The view is no Tab stop where it holds something that is.
fn name_view(ctx: &egui::Context, stop: Id, name: accesskit::NodeId) {
    if ctx.has_accesskit_node(stop) {
        ctx.accesskit_node_builder(stop, |node| node.push_labelled_by(name));
    }
}

/// Has this pass done again: at once, or in the next frame where egui has no
/// pass left in this one.
fn another_pass(ctx: &egui::Context, why: &'static str) {
    ctx.request_discard(why);
    if !ctx.will_discard() {
        ctx.request_repaint();
    }
}

/// Shows nothing of a measuring pass of `ui`. egui's `invisible` would also
/// disable its widgets, and a field would fade in from its disabled look in
/// the passes after.
fn hide(ui: &mut Ui) {
    ui.set_opacity(0.0); // behaviour-ok: not painted, not a design token
}

/// Where each column of `widths` begins, from the table's left edge, with the
/// columns `order` from left to right.
fn left_edges(order: &[usize], widths: &[f32]) -> Vec<f32> {
    let mut lefts = vec![0.0; widths.len()];
    let mut left = 0.0;
    for &c in order {
        lefts[c] = left;
        left += widths[c];
    }
    lefts
}

/// The width the visible `columns`, those of `order`, need for `content`.
fn natural_width(columns: &[Column], order: &[usize], content: &[f32]) -> f32 {
    columns::widths(columns, order, content, 0.0).iter().sum()
}

/// The width of a table that needs `natural`: all the room there is, and
/// not less than it needs. A sizing pass gets what the table needs, so it
/// does not widen a parent that takes its content's width.
fn outer_width(ui: &Ui, natural: f32) -> f32 {
    let requested = if ui.is_sizing_pass() {
        natural
    } else {
        f32::INFINITY
    };
    layout::capped_width(ui, requested, natural)
}

/// The parts of a table, in upstream's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Part {
    Header,
    Body,
    Footer,
}

/// A part whose rows are being drawn: where it began, and the place its box
/// is painted into when its height is known.
#[derive(Clone, Copy, Debug)]
struct OpenPart {
    part: Part,
    top: f32,
    slot: ShapeIdx,
}

/// The table while its closure runs.
pub(crate) struct TableState {
    id: Id,
    looks: Rc<Looks>,
    /// As declared; all that is kept per column goes by its index here.
    columns: Vec<Column>,
    /// The visible ones of them, from left to right.
    order: Rc<[usize]>,
    /// They stand in another order than the declared one.
    moved: bool,
    /// Per column, its width and its left edge from the table's.
    widths: Vec<f32>,
    lefts: Vec<f32>,
    /// The width of the rows.
    width: f32,
    /// The caller's item spacing, for the cells.
    spacing: Vec2,
    /// The table's first pass: nothing is shown.
    measuring: bool,
    /// The room a cell measures its content in: the table's own.
    measuring_room: f32,
    prev: Memory,
    next: Memory,
    /// The cells over several columns, by their places in `order`, and the
    /// width each needs.
    spans: Vec<(Range<usize>, f32)>,
    open: Option<OpenPart>,
    /// The number of rows of each [`Part`] drawn so far, those of it that
    /// are not drawn included.
    rows: [u64; 3],
    /// The windowed body.
    window: list::Window,
    /// The pointer is held or was released ([`row::pointer_held`]): nothing is
    /// measured.
    held: bool,
    /// Columns are new, or were never measured: cells without a measure are
    /// measured in this pass, also in a windowed body.
    renews: bool,
    /// This pass used a measure that turned out to be wrong.
    redo: bool,
    /// The heads of movable columns can be dragged.
    grips: bool,
    /// The one that is, and where its column goes when it is dropped.
    drag: Option<drag::Drag>,
    drop: Option<drag::Drop>,
    /// A cell's content changed: the next frame measures it.
    repaint: bool,
}

impl TableState {
    /// Notes that the cell over the `places` in the order needs `width`.
    fn cell_width(&mut self, places: Range<usize>, width: f32) {
        if places.len() == 1 {
            let content = &mut self.next.content[self.order[places.start]];
            *content = content.max(width);
        } else {
            self.spans.push((places, width));
        }
    }

    /// Notes a row of `part`: its place among the rows of all parts, from 0.
    fn row_index(&mut self, part: Part, info: RowInfo) -> usize {
        self.rows[part as usize] = info.count;
        let before: u64 = self.rows[..part as usize].iter().sum();
        (before + info.index) as usize
    }

    /// Starts `part` unless it is the one being drawn.
    fn enter(&mut self, ui: &mut Ui, part: Part) {
        let open = self.open.map(|open| open.part);
        if open == Some(part) {
            return;
        }
        debug_assert!(
            open < Some(part),
            "a table's parts come in the order header, rows, footer; {part:?} came after {open:?}"
        );
        self.close(ui);
        self.open = Some(OpenPart {
            part,
            top: ui.cursor().top(),
            slot: RecipeBox::reserve(ui),
        });
        let [line, ..] = self.part_lines(ui, part);
        ui.add_space(line);
    }

    /// Ends the part being drawn, and paints its box behind its rows.
    fn close(&mut self, ui: &mut Ui) {
        let Some(OpenPart { part, top, slot }) = self.open.take() else {
            return;
        };
        let [_, _, line, _] = self.part_lines(ui, part);
        ui.add_space(line);
        let rect = Rect::from_min_size(
            egui::pos2(ui.max_rect().left(), top),
            Vec2::new(self.width, ui.cursor().top() - top),
        );
        let looks = self.looks.clone();
        let chain: [&[&Recipe]; 2] = [&[looks.part(part)], &[looks.table()]];
        looks.paint_behind(ui, slot, self.id.with(part), &chain, rect);
    }

    /// The widths of the lines around `part`: top, right, bottom, left.
    fn part_lines(&self, ui: &Ui, part: Part) -> [f32; 4] {
        let looks = &self.looks;
        let st = looks.state(ui, State::NONE);
        RecipeBox::resolve(ui.ctx(), &looks.theme, &[looks.part(part)], st).border_widths()
    }

    /// Completes this pass's measures and compares them with the ones it
    /// was drawn with.
    fn settle(&mut self) {
        // Narrow spans first, so a wide one finds what they gave.
        self.spans.sort_by_key(|(places, _)| places.len());
        for (places, width) in std::mem::take(&mut self.spans) {
            let columns = self.order[places].iter().copied();
            let grows = |c: &usize| !self.columns[*c].is_exact();
            let Some(last) = columns.clone().rev().find(grows) else {
                continue;
            };
            let has: f32 = columns
                .map(|c| self.columns[c].natural(self.next.content[c]))
                .sum();
            self.next.content[last] += (width - has).max(0.0);
        }
        // A hidden column comes back with the width it had, but for one from
        // the rows before a reset.
        let reset = self.renews_widths();
        let mut measured = vec![true; self.columns.len()];
        for (c, measured) in measured.iter_mut().enumerate() {
            if !self.order.contains(&c) {
                *measured = !reset && self.prev.has_measured(&[c]);
                self.next.content[c] = match *measured {
                    true => self.prev.content[c],
                    false => 0.0,
                };
            }
        }
        self.next.measured = measured;
        if reset {
            self.forget_hidden_cells();
        }
        if self.keeps_widths() {
            for (new, old) in self.next.content.iter_mut().zip(&self.prev.content) {
                *new = new.max(*old);
            }
        }
        let changed = |&c: &usize| {
            let (new, old) = (self.next.content[c], self.prev.content[c]);
            !self.columns[c].is_exact() && (new - old).abs() > TOLERANCE
        };
        self.redo |= self.measuring
            || self.next.counts != self.prev.counts
            || self.order.iter().any(changed);
    }

    /// Drops what the cells in hidden columns measured.
    fn forget_hidden_cells(&mut self) {
        for row in self.next.rows.values_mut() {
            for (c, cell) in row.cells.iter_mut().enumerate() {
                let shows = |cell: &mut memory::CellMemory| {
                    columns::covered(&self.order, c..c + cell.span).is_some()
                };
                *cell = cell.take_if(shows);
            }
        }
    }
}

/// The recipes a table draws with.
struct Looks {
    theme: Theme,
    variant: Resolved<TableVariant>,
}

impl Looks {
    fn get(
        &self,
        builtin: fn(TableVariant, &Style) -> &Recipe,
        app: fn(&TableRecipes) -> &Recipe,
    ) -> &Recipe {
        self.variant.part(&self.theme.style, builtin, app)
    }

    fn container(&self) -> &Recipe {
        self.get(|_, s| &s.table_container, |r| &r.table_container)
    }

    fn table(&self) -> &Recipe {
        self.get(|_, s| &s.table, |r| &r.table)
    }

    fn part(&self, part: Part) -> &Recipe {
        match part {
            Part::Header => self.get(|_, s| &s.table_header, |r| &r.table_header),
            Part::Body => self.get(|_, s| &s.table_body, |r| &r.table_body),
            Part::Footer => self.get(|_, s| &s.table_footer, |r| &r.table_footer),
        }
    }

    fn row(&self) -> &Recipe {
        self.get(|_, s| &s.table_row, |r| &r.table_row)
    }

    fn cell(&self, kind: Kind) -> &Recipe {
        match kind {
            Kind::Head => self.get(|_, s| &s.table_head, |r| &r.table_head),
            Kind::Cell => self.get(|_, s| &s.table_cell, |r| &r.table_cell),
        }
    }

    /// The recipes a cell's text takes its look from, the outermost first:
    /// text attributes inherit from the table, the part and the row.
    fn text(&self, part: Part, kind: Kind) -> [&Recipe; 4] {
        [self.table(), self.part(part), self.row(), self.cell(kind)]
    }

    /// The elements around a cell's content, the cell first, for its
    /// opacity.
    fn chain(&self, part: Part, kind: Kind) -> [&Recipe; 4] {
        [self.cell(kind), self.row(), self.part(part), self.table()]
    }

    fn state(&self, ui: &Ui, state: State) -> State {
        self.theme.state(ui.ctx(), self.variant.bits().or(state))
    }

    /// The height of a row of `part` with one line of text, without its
    /// lines.
    fn line_row(&self, ui: &Ui, part: Part, st: State) -> f32 {
        let kind = match part {
            Part::Header => Kind::Head,
            Part::Body | Part::Footer => Kind::Cell,
        };
        let cell = [self.cell(kind)];
        let text = TextLook::resolve(ui, &self.text(part, kind), st).line_height();
        let padding = pick_len(&cell, |r| &r.pad_top, st) + pick_len(&cell, |r| &r.pad_bottom, st);
        (text + padding).max(pick_len(&cell, |r| &r.height, st))
    }

    /// Paints the box of the element `chain` begins with on `rect`, into
    /// the place `slot` held under its content.
    fn paint_behind(&self, ui: &Ui, slot: ShapeIdx, id: Id, chain: &[&[&Recipe]], rect: Rect) {
        let st = self.state(ui, State::NONE);
        let ctx = ui.ctx();
        let painter = part_painter(ui, id, chain, st);
        let shapes = RecipeBox::resolve(ctx, &self.theme, chain[0], st).shapes_at(
            ctx,
            on_pixels(ctx, rect),
            painter.opacity(),
        );
        painter.set(slot, Shape::Vec(shapes));
    }

    /// Paints the focus ring inside the edge of the row `rect`: rows have no
    /// gap for one outside. Upstream's rows take no focus; the ring is that
    /// of its other focusable area, the scroll area's viewport.
    fn focus_ring(&self, painter: &Painter, rect: Rect, st: State) {
        let ring = [&*self.theme.style.scroll_area_viewport];
        let width = pick_len(&ring, |r| &r.ring_width, st);
        if let Some(color) = pick(&ring, |r| &r.ring_color, st) {
            let stroke = Stroke::new(width, self.theme.paint(color));
            painter.rect_stroke(rect, CornerRadius::ZERO, stroke, StrokeKind::Inside);
        }
    }

    /// The height of the bar of a table that scrolls sideways.
    fn scroll_bar(&self, ui: &Ui) -> f32 {
        let st = self.theme.state(ui.ctx(), State::HORIZONTAL);
        pick_len(
            &[&self.theme.style.scroll_area_scrollbar],
            |r| &r.height,
            st,
        )
    }

    /// Draws the caption below a table `width` wide: it wraps, and is
    /// centred, the browser's default for a `<caption>`. Returns the id of
    /// its text.
    fn caption(&self, ui: &mut Ui, id: Id, text: WidgetText, width: f32) -> Id {
        let layers = [
            self.table(),
            self.get(|_, s| &s.table_caption, |r| &r.table_caption),
        ];
        let st = self.state(ui, State::NONE);
        let own = &layers[1..];
        ui.add_space(pick_len(own, |r| &r.margin_top, st));
        let look = TextLook::resolve(ui, &layers, st);
        let origin = egui::pos2(ui.max_rect().left(), ui.cursor().top());
        let id = id.with("caption");
        let mut caption = ui.new_child(
            UiBuilder::new()
                .scope_id(id)
                .accessibility_role(Role::Caption)
                .max_rect(Rect::from_min_size(
                    origin,
                    Vec2::new(width, look.line_height()),
                ))
                .layout(Layout::top_down(Align::Center)),
        );
        let text = part_ui(&mut caption, id, &[own, &layers[..1]], st, |ui| {
            look.label(ui, text, TextWrapMode::Wrap)
        });
        ui.advance_cursor_after_rect(caption.min_rect());
        ui.add_space(pick_len(own, |r| &r.margin_bottom, st));
        text.id
    }
}

/// What the closure of [`Table::show`] draws the table with. It is also the
/// table's [`Ui`].
pub struct TableUi<'a> {
    ui: &'a mut Ui,
    table: &'a mut TableState,
}

impl Deref for TableUi<'_> {
    type Target = Ui;
    fn deref(&self) -> &Ui {
        self.ui
    }
}

impl DerefMut for TableUi<'_> {
    fn deref_mut(&mut self) -> &mut Ui {
        self.ui
    }
}

impl TableUi<'_> {
    /// A header row (`Table.Header` with a `Table.Row`), before any other
    /// row. Its cells are [`TableRowUi::head`]s.
    pub fn header<R>(&mut self, add: impl FnOnce(&mut TableRowUi<'_>) -> R) -> InnerResponse<R> {
        self.row_of(Part::Header).show(add)
    }

    /// The next row of the body: `t.row().show(|r| ..)`. In a table with
    /// [`TableUi::rows`] or [`TableUi::remote_rows`] it may only stand in for
    /// an empty list («No results.»).
    pub fn row(&mut self) -> TableRow<'_> {
        debug_assert!(self.table.window.count == 0, "{}", list::MIXED);
        self.row_of(Part::Body)
    }

    /// A footer row (`Table.Footer` with a `Table.Row`), after the rows.
    pub fn footer<R>(&mut self, add: impl FnOnce(&mut TableRowUi<'_>) -> R) -> InnerResponse<R> {
        self.row_of(Part::Footer).show(add)
    }

    fn row_of(&mut self, part: Part) -> TableRow<'_> {
        // The number of rows is known from the previous pass; a row past it
        // is the last one until the next pass.
        let index = self.table.next.counts[part as usize];
        let count = self.table.prev.counts[part as usize].max(index + 1);
        let info = RowInfo {
            index: index as u64,
            count: count as u64,
        };
        TableRow {
            key: self.table.id.with((part, info.index)),
            slot: None,
            ui: self.ui,
            table: self.table,
            part,
            info,
            selected: None,
            expanded: false,
            sense: Sense::hover(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{AppVariant, Paint, Role};

    /// An app variant's edit gets `TableRecipes` and changes only what it
    /// names.
    #[test]
    fn edit_compiles_and_changes_its_part() {
        const LOUD: AppVariant<TableVariant> = TableVariant::app("loud");
        let t = Theme::vega().variant(LOUD, TableVariant::Default, |r: &mut TableRecipes, _| {
            r.table_head.text.set(Paint::Role(Role::Primary, 1.0))
        });
        let v = t.resolve(TableVariant::from(LOUD));
        let head = v.part(&t.style, |_, s| &s.table_head, |r| &r.table_head);
        assert_eq!(
            head.text.get(State::NONE),
            Some(Paint::Role(Role::Primary, 1.0))
        );
        assert_eq!(head.height, t.style.table_head.height);
        let cell = v.part(&t.style, |_, s| &s.table_cell, |r| &r.table_cell);
        assert_eq!(cell, &*t.style.table_cell);
    }
}
