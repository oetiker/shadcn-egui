//! The windowed body of a table: a list of any length, of which only the
//! rows in view are drawn.

use super::row::pointer_held;
use super::{Looks, Part, RowInfo, TableRow, TableState, TableUi, TOLERANCE};
use crate::components::scroll_area::{stop_id, List, ScrollArea};
use crate::components::shared::RecipeBox;
use crate::style::State;
use crate::theme::theme_generation;
use egui::emath::GuiRounding as _;
use egui::{Align, FocusDirection, Id, IdMap, Layout, Rangef, Rect, Sense, Ui, UiBuilder, Vec2};
use std::hash::Hash;
use std::ops::Range;

/// How long new rows at the top glide into view, in seconds.
pub(super) const GLIDE: f64 = 0.5; // behaviour-ok: time of a scroll, not a design token
/// How many keys a pass looks at to find its rows in a list that changed.
const SEARCH: usize = 10_000; // behaviour-ok: a limit for the time of a pass
/// Those of them left to find the row that has the focus when the search for
/// the view used up its own.
const FOCUS_SEARCH: usize = 100; // behaviour-ok: more than a screen of rows

pub(super) const MIXED: &str =
    "a table's body is `rows` or `row`s, not both; `row` may stand in for an empty list";

/// The rows of a windowed body in this pass, for [`show_body`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Body {
    /// `None`: not known yet. Rows then fill the view, and nothing scrolls.
    pub(crate) count: Option<u64>,
    /// Rows that came (above 0) or went above the view since the last call.
    pub(crate) shift: i64,
    /// Go to this row, as [`List::scroll_to`].
    pub(crate) scroll_to: Option<(u64, Option<Align>)>,
    /// Those of `shift` that are to glide into view: the view stood at the
    /// list's top or still glides there. Counts once, as `shift`.
    pub(crate) glide_rows: u64,
    /// The key and the index of the row that had the focus in the last pass
    /// ([`Shown::focus`]): it is drawn wherever it is, as egui takes the
    /// focus from a widget that is gone. The index `count` is for a row whose
    /// place nobody knows: it is drawn below the view.
    pub(crate) focus_row: Option<(Id, u64)>,
    /// The rows are those of another list: the columns are measured again.
    /// Counts once, as `shift`.
    pub(crate) reset: bool,
}

/// What [`show_body`] showed.
#[derive(Clone, Debug)]
pub(crate) struct Shown {
    /// The first row in view, and the points of it that are scrolled out.
    pub(crate) first: u64,
    pub(crate) offset: f32,
    /// The height of a row in points.
    pub(crate) row_height: f32,
    /// The rows in view and one on each side.
    pub(crate) drawn: Range<u64>,
    /// The height of the view in rows.
    pub(crate) viewport_rows: f32,
    /// As [`Stretch::user_input`](crate::components::scroll_area::Stretch).
    pub(crate) user_input: bool,
    /// The key and the index of the row that has the focus, itself or a widget
    /// in it.
    pub(crate) focus: Option<(Id, u64)>,
}

/// What the table's setters and its place say about a windowed body, and
/// what the pass finds out about it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Window {
    /// The view of the rows as a Tab stop.
    pub(super) stop: Option<Id>,
    /// The height for the table without its container's padding.
    pub(super) room: f32,
    /// The rows get the height of one at least.
    pub(super) least_row: bool,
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
    /// The height of what stands below the body.
    pub(super) below: f32,
    /// The rows stand in another place than in the last pass.
    pub(super) moving: bool,
    /// The number of rows is not known yet, and `count` those in view.
    pub(super) endless: bool,
    /// Placeholders are in view whose rows are still to come.
    pub(super) placeholders: bool,
    /// The widths are from before a reset ([`Stand::old_widths`]).
    pub(super) old_widths: bool,
    /// The app's rows are drawn, not only placeholders.
    pub(super) filled: bool,
    /// The need of a cell is not known yet.
    pub(super) unsure: bool,
}

/// What the widths of a windowed body were measured with.
#[derive(Clone, Debug, PartialEq)]
struct Basis {
    theme: u64,
    pixels_per_point: f32,
}

/// What a windowed body keeps between passes.
#[derive(Clone, Debug, Default)]
pub(super) struct BodyMemory {
    /// `None` without rows.
    basis: Option<Basis>,
    /// The first row in view, how far it is scrolled out, and the screen x
    /// of the rows.
    place: Option<(u64, f32, f32)>,
    /// The key and the index of the row that has the focus.
    pub(super) focus_row: Option<(Id, u64)>,
    /// Its key, once it was in view with the focus. Until then the view is on
    /// its way to it.
    viewed: Option<Id>,
    /// The widget that has the focus, in a row outside the stretch.
    far_focus: Option<Id>,
    /// The focus moved in such a row: scroll to it.
    reveal: bool,
}

/// Where the view of a windowed body stands. It is kept in every pass, as
/// the scroll area keeps its place, also where the rest of the table's
/// memory is not (an outer sizing pass): a shift counts for both or none. And
/// it is kept for a table that did not show for a while, as in a tab.
#[derive(Clone, Copy, Debug, Default)]
struct Stand {
    /// The first row in view and the points of it that are scrolled out.
    first: u64,
    offset: f32,
    glide: Option<Glide>,
    /// The widths are those of the rows before a reset. They hold until rows
    /// of the new list are measured.
    old_widths: bool,
    /// The height of what stands below the body: the footer, the caption.
    /// Without it a table that comes back would have another view, and at the
    /// list's end another place.
    below: f32,
}

/// The way of the view to the list's top.
#[derive(Clone, Copy, Debug)]
struct Glide {
    /// The points above the view at the start.
    from: f64,
    /// The input time of the start.
    start: f64,
}

impl Glide {
    fn ended(&self, now: f64) -> bool {
        now - self.start >= GLIDE
    }

    /// The share of the way left at the time `now`: a cubic ease-out, above 0
    /// until the glide ended. In `f64`, as a row that joins divides by it.
    fn left(&self, now: f64) -> f64 {
        let left = 1.0 - ((now - self.start) / GLIDE).clamp(0.0, 1.0); // behaviour-ok: share of the time
        left * left * left
    }
}

impl Stand {
    fn load(ctx: &egui::Context, table: Id) -> Self {
        ctx.data(|d| d.get_temp(table)).unwrap_or_default()
    }

    fn at_top(&self) -> bool {
        self.first == 0 && self.offset <= TOLERANCE
    }

    /// The points to move the view by after its shift, as [`List::nudge`]:
    /// goes on with the glide, or begins it for the new rows of `body`.
    /// `screen` is the height for the view, and `jumps` takes the whole way
    /// at once.
    fn nudge(
        &mut self,
        body: &Body,
        count: u64,
        height: f64,
        screen: f64,
        now: f64,
        jumps: bool,
    ) -> f32 {
        let shift = body.shift as f64 * height;
        let at = self.first as f64 * height + f64::from(self.offset) + shift;
        // The list knows the view of the last pass only, which was lower
        // when its rows were fewer than it has room for.
        let end = (count as f64 * height - screen).max(0.0);
        let mut to = if body.shift > 0 { at.min(end) } else { at };
        if body.glide_rows > 0 && to > 0.0 {
            let old = self.glide;
            let mut glide = old.unwrap_or(Glide {
                from: to,
                start: now,
            });
            // Rows that join a glide make the way longer, not the time. In
            // the pass that ends it they are at the top at once.
            if !glide.ended(now) {
                let left = glide.left(now);
                let joins = if old.is_some() { shift } else { 0.0 };
                let way = glide.from * left + joins;
                glide.from = way.min(screen) / left;
            }
            self.glide = Some(glide);
        }
        if let Some(glide) = self.glide {
            if jumps || glide.ended(now) {
                self.glide = None;
                // The list clamps it, and so ends at its top to the bit.
                to = -height;
            } else {
                to = to.min(glide.from * glide.left(now));
            }
        }
        (to - at) as f32
    }
}

impl BodyMemory {
    /// Whether the widths still hold: they only grow, until the theme or the
    /// scale change. While the pointer is held
    /// they hold in any case, as nothing is measured then.
    pub(super) fn holds(&self, ctx: &egui::Context) -> bool {
        self.basis.as_ref().is_none_or(|basis| {
            pointer_held(ctx)
                || basis.theme == theme_generation(ctx)
                    && basis.pixels_per_point == ctx.pixels_per_point()
        })
    }
}

impl TableState {
    /// Whether the columns keep at least the widths of the last pass, so
    /// that they do not shift back and forth with the rows in view.
    pub(super) fn keeps_widths(&self) -> bool {
        !self.measuring
            && self.window.count > 0
            && self.prev.body.basis.is_some()
            && !self.renews_widths()
    }

    /// Whether this pass sets the widths anew after a reset: it has rows of the
    /// new list, and knows what all of them need.
    pub(super) fn renews_widths(&self) -> bool {
        let window = &self.window;
        window.old_widths && window.filled && !window.unsure && !window.moving && !self.held
    }

    /// Notes what stands below a windowed body, at the end of the table.
    pub(super) fn end_window(&mut self, ui: &Ui) {
        if self.window.shown {
            let below = ui.cursor().top() - self.window.bottom;
            let old = Stand::load(ui.ctx(), self.id).below;
            self.redo |= (below - old).abs() > TOLERANCE;
            self.window.below = below;
        }
    }

    /// Notes what the widths were measured with, and the height below the body.
    pub(super) fn keep_basis(&mut self, ctx: &egui::Context) {
        if !self.window.shown {
            return;
        }
        let mut stand = Stand::load(ctx, self.id);
        stand.below = self.window.below;
        stand.old_widths &= !self.renews_widths();
        ctx.data_mut(|d| d.insert_temp(self.id, stand));
        if self.window.count == 0 {
            return;
        }
        let basis = Basis {
            theme: theme_generation(ctx),
            pixels_per_point: ctx.pixels_per_point(),
        };
        // Until the rows after a reset are measured. A held pointer ends with a
        // frame of its own.
        let waits = self.window.old_widths && self.window.filled && !self.renews_widths();
        self.repaint |= waits && !ctx.input(|i| i.pointer.any_down());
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
    mut body: Body,
    mut key: impl FnMut(u64) -> Id,
    mut draw: impl FnMut(TableRow<'_>, u64),
) -> Shown {
    let TableUi { ui, table } = t;
    debug_assert!(!table.window.shown, "a table has one windowed body");
    debug_assert!(
        body.count == Some(0) || table.next.counts[Part::Body as usize] == 0,
        "{MIXED}"
    );
    table.enter(ui, Part::Body);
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
    let height = table.looks.windowed_row(ui, table.window.row_height);
    let least = if table.window.least_row { height } else { 0.0 };
    let mut stand = Stand::load(ui.ctx(), table.id);
    let room = (room - above - stand.below).max(least);
    let fill = (room / height).ceil().max(1.0) as u64; // behaviour-ok: at least a row
    let count = body.count.unwrap_or(fill);
    let endless = body.count.is_none();
    if count > 0 {
        table.rows[Part::Body as usize] = count;
    }
    (table.window.shown, table.window.count) = (true, count);
    table.window.endless = endless;

    // An id of its own: the list keeps its place when the table begins to
    // scroll sideways, which puts it into another `Ui`.
    let mut area = ui.new_child(
        UiBuilder::new()
            .scope_id(table.id.with("rows"))
            .max_rect(Rect::from_min_size(min, Vec2::new(table.width, room)))
            .layout(Layout::top_down(Align::Min)),
    );
    // To the far row that has the focus, as an index of this pass.
    let reveal = body
        .focus_row
        .filter(|row| table.prev.body.reveal && row.1 < count);
    stand.old_widths |= body.reset;
    table.window.old_widths = stand.old_widths;
    let now = area.input(|i| i.time);
    // Rows must not go away under a click.
    let pressed = area.input(|i| i.pointer.any_down() || i.pointer.any_pressed())
        && area.rect_contains_pointer(area.max_rect());
    if pressed || body.scroll_to.is_some() || reveal.is_some() {
        stand.glide = None;
        body.glide_rows = 0;
    }
    let jumps = area.ctx().global_style().animation_time <= 0.0;
    let nudge = stand.nudge(&body, count, f64::from(height), f64::from(room), now, jumps);
    let list = List {
        count,
        row_height: height,
        shift: body.shift,
        scroll_to: body
            .scroll_to
            .or(reveal.map(|(_, row)| (row, Some(Align::Center)))),
        nudge,
        bar_right: Some(table.window.right),
        endless,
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
            // Rows that go along with a shift stand still.
            let shifted = |row: u64| row.saturating_add_signed(body.shift);
            table.window.moving =
                (table.prev.body.place).is_some_and(|old| (shifted(old.0), old.1, old.2) != place);
            table.next.body.place = Some(place);

            // The top of the row `index`, in rows below the `Ui`'s top.
            let row_at = |index: u64| index as f64 - base as f64;
            let kept = body
                .focus_row
                .filter(|&(id, index)| {
                    index <= count && !drawn.contains(&index) && key(index) == id
                })
                .map(|(_, index)| index);
            let far = kept.filter(|index| !(base..base + stretch.rows).contains(index));
            let above = kept.filter(|&index| index < drawn.start);
            let after = kept.filter(|&index| index >= drawn.end);
            let rows = above.into_iter().chain(drawn.clone()).chain(after);

            let layer = ui.layer_id();
            let ctx = ui.ctx().clone();
            let widgets = || ctx.viewport(|v| v.this_pass.widgets.get_layer(layer).count());
            let size = Vec2::new(table.width, height);
            let slot = |at: f64| {
                let top = Vec2::new(0.0, (at * f64::from(height)) as f32);
                Rect::from_min_size(origin + top, size).round_ui()
            };
            let clip = ui.clip_rect().y_range();
            let outside = |rect: Rect| rect.bottom() <= clip.min || rect.top() >= clip.max;
            let whole = |&index: &u64| {
                let row = slot(row_at(index)).y_range();
                clip.contains(row.min) && clip.contains(row.max)
            };
            // Tab from the body's own stop goes to the first row that is wholly
            // in view: a row above it would move the view back. Tab and
            // Shift+Tab from a row that was scrolled away go to the nearest such
            // row. The first of the two `probes` stands for the rows above
            // `entry`, the last for those below `exit`: it takes the focus there
            // and hands it on at that row.
            let entry = drawn.clone().find(whole).unwrap_or(first);
            let exit = drawn.clone().rfind(whole).unwrap_or(first);
            let probes = ["first", "last"].map(|name| table.id.with(("tab to a row", name)));
            let viewed = table.prev.body.viewed;
            // A row at `count` is gone from the list: Tab goes on from it.
            let away = (body.focus_row)
                .filter(|&(id, index)| {
                    viewed == Some(id) && index < count && outside(slot(row_at(index)))
                })
                .map(|(_, index)| index);
            // egui's Shift+Tab goes to the last one that was interested, so to
            // the probe from the row after it.
            let offer = |probe: Id, index: u64| {
                ctx.memory_mut(|m| {
                    if away == Some(index) || m.focused().is_none() {
                        m.interested_in_focus(probe, layer);
                    }
                });
            };
            // Each row, and how many widgets there were behind it.
            let mut ends = Vec::new();
            // How many rows a key has had: a second one gets ids of its own.
            let mut same = IdMap::<u32>::default();
            let start = widgets();
            for index in rows {
                // Tab from a row above that the view is still on its way to goes
                // to the next one drawn.
                let from_stop = index == drawn.start && above.is_none();
                if index < entry && (from_stop || away.is_some_and(|away| away <= index)) {
                    offer(probes[0], index);
                }
                if index > exit && away == Some(index) {
                    offer(probes[1], index);
                }
                for (probe, _) in probes
                    .into_iter()
                    .zip([entry, exit])
                    .filter(|p| p.1 == index)
                {
                    ctx.memory_mut(|m| {
                        if m.has_focus(probe) {
                            m.move_focus(FocusDirection::Next);
                            m.interested_in_focus(probe, layer);
                        }
                    });
                }
                let before = widgets();
                let at = match far {
                    // Out of the `Ui`'s reach: next to the drawn rows.
                    Some(far) if far == index && index < drawn.start => row_at(drawn.start) - 1.0, // behaviour-ok: one row above
                    Some(far) if far == index => row_at(drawn.end),
                    _ => row_at(index),
                };
                let rect = slot(at);
                let id = key(index);
                let copies = same.entry(id).or_default();
                let row_id = if *copies == 0 { id } else { id.with(*copies) };
                *copies += 1;
                if away == Some(index) {
                    // Shift+Tab from a widget in a row that is a Tab stop itself
                    // comes to the row, and goes on.
                    ctx.memory_mut(|m| {
                        let came = m.focused_via() == Some(FocusDirection::Previous)
                            && !m.had_focus_last_frame(row_id);
                        if m.has_focus(row_id) && came {
                            m.request_focus(probes[usize::from(index > exit)]);
                        }
                    });
                }
                let row = TableRow {
                    ui,
                    table,
                    part: Part::Body,
                    info: RowInfo {
                        index,
                        // None of them is known to be the last one.
                        count: if endless { count + 1 } else { count },
                    },
                    key: row_id,
                    slot: Some(rect),
                    selected: None,
                    expanded: false,
                    sense: Sense::hover(),
                };
                draw(row, index);
                ends.push((id, index, widgets()));
                if outside(rect) {
                    let cells = (0..table.columns.len()).map(|column| row_id.with(column));
                    clamp_nodes(&ctx, layer, before, cells, clip);
                }
                if index > exit && away == Some(index) {
                    ctx.memory_mut(|m| {
                        if m.focused().is_none() {
                            m.interested_in_focus(probes[1], layer);
                        }
                    });
                }
            }
            if ctx.memory(|m| m.has_focus(probes[1])) {
                // The next pass hands it on.
                ctx.request_repaint();
            }
            let focused = ctx.memory(|m| m.focused()).and_then(|id| {
                let place = ctx.viewport(|v| {
                    let mut widgets = v.this_pass.widgets.get_layer(layer);
                    widgets.position(|w| w.id == id)
                })?;
                let row = ends.iter().find(|(.., end)| place < *end)?;
                (place >= start).then_some((id, row.0, row.1))
            });
            table.next.body.focus_row = focused.map(|(_, key, index)| (key, index));
            table.next.body.viewed = focused
                .filter(|&(_, key, index)| viewed == Some(key) || !outside(slot(row_at(index))))
                .map(|(_, key, _)| key);
            if let Some((id, ..)) = focused.filter(|f| far == Some(f.2)) {
                // The area scrolls to a widget that takes the focus, but
                // this one's row is not where it is drawn.
                let old = table.prev.body.far_focus;
                table.next.body.far_focus = Some(id);
                if old.is_some_and(|old| old != id) {
                    table.next.body.reveal = true;
                    ctx.request_repaint();
                }
            }
            (stand.first, stand.offset) = (first, place.1);
            if stretch.user_input || focused.is_some() {
                stand.glide = None;
            }
            // Past the end the area drew a gap, and puts it right only in the
            // next pass.
            let pixel = 1.0 / ctx.pixels_per_point(); // behaviour-ok: one pixel
            if stand.glide.is_some() || (stretch.offset - offset).abs() >= pixel {
                ctx.request_repaint();
            }
            ctx.data_mut(|d| d.insert_temp(table.id, stand));
            Shown {
                first,
                offset: place.1,
                row_height: height,
                drawn,
                viewport_rows: stretch.height / height,
                user_input: stretch.user_input,
                focus: focused.map(|f| (f.1, f.2)),
            }
        });
    let size = Vec2::new(table.width, area.min_rect().height());
    ui.advance_cursor_after_rect(Rect::from_min_size(min, size));
    table.window.bottom = ui.cursor().top();
    table.window.stop = Some(stop_id(out.id));
    out.inner.0
}

/// Puts the accessibility nodes of a row outside the view at the edge of
/// `view`: those of the widgets of `layer` from the `first` on and of the
/// `cells`. The row has the focus or is about to come into view, but where it is
/// laid out there is something else.
fn clamp_nodes(
    ctx: &egui::Context,
    layer: egui::LayerId,
    first: usize,
    cells: impl Iterator<Item = Id>,
    view: Rangef,
) {
    let widgets: Vec<Id> = ctx.viewport(|v| {
        let widgets = v.this_pass.widgets.get_layer(layer);
        widgets.skip(first).map(|widget| widget.id).collect()
    });
    for id in widgets.into_iter().chain(cells) {
        if !ctx.has_accesskit_node(id) {
            continue;
        }
        ctx.accesskit_node_builder(id, |node| {
            if let Some(mut bounds) = node.bounds() {
                // A view of no height can end above its top.
                let [min, max] = [view.min, view.max.max(view.min)].map(f64::from);
                bounds.y0 = bounds.y0.clamp(min, max);
                bounds.y1 = bounds.y1.clamp(min, max);
                node.set_bounds(bounds);
            }
        });
    }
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
    /// narrower while the rows scroll. A change of the theme or the scale
    /// measures it again, and one of the columns as
    /// [`Table::columns`](super::Table::columns) says.
    ///
    /// A row is known by its index: the list may grow at its end, but rows
    /// that come or go above the view move what is in it; for such a list
    /// there is [`TableUi::rows_by_key`]. A table has one such body, without a
    /// [`TableUi::row`] beside it unless `count` is 0; both fail a
    /// `debug_assert!`.
    ///
    /// Rows scrolled past leave nothing of the table in memory. egui itself
    /// keeps a small state of some widgets in them for as long as the app
    /// runs.
    ///
    /// Rows that overflow are a Tab stop, for the arrow keys, Page Up, Page
    /// Down, Home and End; from there, Tab goes to the first row in view.
    /// Page Up, Page Down, Home and End also scroll the rows while one of
    /// them, or a widget in it that does not use these keys itself, has the
    /// focus. The row that has the focus keeps it when it is scrolled away. Tab
    /// and Shift+Tab then go to the nearest row that is wholly in view, and the
    /// view stays. Where the row that has the focus holds a widget, Tab goes to
    /// it instead, and the view goes back to the row.
    pub fn rows<R>(&mut self, count: usize, mut add: impl FnMut(TableRow<'_>, usize) -> R) {
        let id = self.table.id.with("row");
        let key = |index: u64| id.with(index);
        let body = Body {
            count: Some(count as u64),
            shift: 0,
            scroll_to: self.table.window.scroll_to,
            glide_rows: 0,
            focus_row: (self.table.prev.body.focus_row).filter(|row| row.1 < count as u64),
            reset: false,
        };
        show_body(self, body, key, |row, index| {
            add(row, index as usize);
        });
    }

    /// As [`TableUi::rows`], for a list that changes above the rows in view,
    /// such as a live log with its newest entry first. `key` gives a value
    /// that belongs to the entry at an index, wherever it goes: its id in the
    /// database, not its index.
    ///
    /// ```
    /// # egui::__run_test_ui(|ui| {
    /// use shadcn_egui::components::table::{Column, Table};
    /// use std::collections::VecDeque;
    ///
    /// struct Entry {
    ///     id: u64,
    ///     text: String,
    /// }
    /// let mut log = VecDeque::new();
    /// log.push_front(Entry { id: 1, text: "Started".into() });
    /// log.push_front(Entry { id: 2, text: "Ready".into() });
    /// Table::new()
    ///     .columns([Column::remainder()])
    ///     .height(300.0)
    ///     .show(ui, |t| {
    ///         t.rows_by_key(
    ///             log.len(),
    ///             |i| log[i].id,
    ///             |row, i| row.show(|r| r.text(&log[i].text)),
    ///         );
    ///     });
    /// # });
    /// ```
    ///
    /// When entries come or go above the view, its rows stay where they are.
    /// When the first row in view goes, the next one that was in view keeps
    /// its place. The focus stays with its entry too, also out of view.
    ///
    /// At the top of the list new entries glide into view, one screen of
    /// them at most, within half a second. Entries that arrive meanwhile join
    /// in and do not make it longer. The wheel and every other scroll, a
    /// press on the rows and the focus in a row end the glide; with the focus
    /// in a row none begins. Under reduced motion
    /// (`style.animation_time == 0`) the new entries show at once.
    ///
    /// `key` is called for the rows in view, one on each side of them, and once
    /// more. A row that has the focus adds one call, or three out of view.
    /// After a change it is called up to 10'000 times in all, from the old
    /// place of the first row in view outwards. When none of the rows in view
    /// is found, the table stays at its index. Two entries should not have the
    /// same key: both show, but the focus in one of them can go to the other
    /// or be lost, also when the table only scrolls.
    pub fn rows_by_key<K, R>(
        &mut self,
        count: usize,
        mut key: impl FnMut(usize) -> K,
        mut add: impl FnMut(TableRow<'_>, usize) -> R,
    ) where
        K: Clone + Eq + Hash + Send + Sync + 'static,
    {
        let table = self.table.id;
        let count = count as u64;
        let ctx = self.ui.ctx().clone();
        let row_id = |key: &K| table.with(egui::util::hash(key));
        let old = ctx.data_mut(|d| d.remove_temp::<DrawnKeys<K>>(table));
        let old = old.unwrap_or_default();

        let focus = self.table.prev.body.focus_row;
        let look = |index: u64| key(index as usize);
        let (shift, focus_row) = find_rows(&old, focus, count, look, row_id);
        let stand = Stand::load(&ctx, table);
        let glides = focus_row.is_none() && (stand.at_top() || stand.glide.is_some());
        let body = Body {
            count: Some(count),
            shift,
            scroll_to: self.table.window.scroll_to,
            glide_rows: if glides { shift.max(0) as u64 } else { 0 },
            focus_row: focus_row.filter(|row| row.1 < count),
            reset: false,
        };
        let mut keys = Vec::new();
        let id_at = |index: u64| {
            let key = key(index as usize);
            let id = row_id(&key);
            keys.push((index, key));
            id
        };
        let shown = show_body(self, body, id_at, |row, index| {
            add(row, index as usize);
        });
        // Not the row that has the focus somewhere else.
        keys.retain(|(index, _)| shown.drawn.contains(index));
        let first = keys.iter().position(|(index, _)| *index == shown.first);
        let drawn = DrawnKeys {
            first: first.unwrap_or(keys.len()),
            keys,
        };
        ctx.data_mut(|d| d.insert_temp(table, drawn));
    }
}

/// The rows that [`TableUi::rows_by_key`] drew in the last pass. Kept in every
/// pass, as [`Stand`].
#[derive(Clone, Debug)]
struct DrawnKeys<K> {
    /// The index and the key of each.
    keys: Vec<(u64, K)>,
    /// The place in `keys` of the first row in view.
    first: usize,
}

impl<K> Default for DrawnKeys<K> {
    fn default() -> Self {
        Self {
            keys: Vec::new(),
            first: 0,
        }
    }
}

/// By how many rows the rows of `old` in view moved ([`find_shift`], 0 when
/// none is found), and the row that has the `focus` with its new index.
/// Calls `key` at most [`SEARCH`] times for both.
fn find_rows<K: Eq>(
    old: &DrawnKeys<K>,
    focus: Option<(Id, u64)>,
    count: u64,
    mut key: impl FnMut(u64) -> K,
    id: impl Fn(&K) -> Id,
) -> (i64, Option<(Id, u64)>) {
    let Some((focus, index)) = focus else {
        let shift = find_shift(&old.keys, old.first, count, key, SEARCH);
        return (shift.unwrap_or(0), None);
    };
    let sweep = SEARCH - FOCUS_SEARCH;
    let (mut looks, mut found) = (0, None);
    // Each key found on the way serves the search for the focus too.
    let mut look = |at: u64| {
        looks += 1;
        let key = key(at);
        if found.is_none() && id(&key) == focus {
            found = Some(at);
        }
        key
    };
    let shift = find_shift(&old.keys, old.first, count, &mut look, sweep).unwrap_or(0);
    let swept = looks;
    // Mostly it moved as the view did.
    let guess = index.saturating_add_signed(shift);
    let mut is_focus = |at: u64| {
        looks += 1;
        id(&key(at)) == focus
    };
    if found.is_none() && guess < count && is_focus(guess) {
        found = Some(guess);
    }
    // One that was in view: the sweep goes on. One far from it has its own.
    if let (None, Some(&(at, _))) = (found, old.keys.get(old.first)) {
        if old.keys.iter().any(|row| row.0 == index) {
            let mut rest = outwards(at, count).take(sweep).skip(swept);
            found = rest.find(|&at| is_focus(at));
        }
    }
    let found = found.or_else(|| {
        let left = SEARCH - looks;
        let more = find_shift(&[(guess, focus)], 0, count, |at| id(&key(at)), left);
        Some(guess.saturating_add_signed(more?))
    });
    // An index that is not its own: `show_body` sees that and lets it go.
    (shift, Some((focus, found.unwrap_or(guess))))
}

/// The indices below `count` from `at` on, the nearest first.
fn outwards(at: u64, count: u64) -> impl Iterator<Item = u64> {
    let mut after = at..count;
    let mut before = (0..at.min(count)).rev();
    let pairs = std::iter::from_fn(move || {
        let pair = [after.next(), before.next()];
        pair.iter().any(Option::is_some).then_some(pair)
    });
    pairs.flatten().flatten()
}

/// By how many rows the rows in view moved in a list that changed: those of
/// `drawn`, each with its old index and its key, from the place `first` on.
///
/// It looks for the first one from its old index outwards. The next one still
/// there stands in for one that is gone. After `budget` calls of `key` it
/// gives up; `None` when none was found.
pub(crate) fn find_shift<K: Eq>(
    drawn: &[(u64, K)],
    first: usize,
    count: u64,
    mut key: impl FnMut(u64) -> K,
    budget: usize,
) -> Option<i64> {
    let mut wanted = drawn.get(first..)?;
    let at = wanted.first()?.0;
    let mut shift = None;
    for index in outwards(at, count).take(budget) {
        let key = key(index);
        if let Some(place) = wanted.iter().position(|row| row.1 == key) {
            shift = Some(index as i64 - wanted[place].0 as i64);
            // Only a row before this one is better.
            wanted = &wanted[..place];
            if wanted.is_empty() {
                break;
            }
        }
    }
    shift
}

#[cfg(test)]
mod tests {
    use super::{find_rows, find_shift, DrawnKeys, SEARCH};
    use egui::Id;

    /// The keys `from..to` as drawn at the indices from `at` on.
    fn drawn(at: u64, keys: std::ops::Range<u64>) -> Vec<(u64, u64)> {
        (at..).zip(keys).collect()
    }

    /// The shift in `list`, and how many keys it took.
    fn find(drawn: &[(u64, u64)], first: usize, list: &[u64]) -> (Option<i64>, usize) {
        let mut calls = 0;
        let key = |i: u64| {
            calls += 1;
            list[i as usize]
        };
        let shift = find_shift(drawn, first, list.len() as u64, key, SEARCH);
        (shift, calls)
    }

    #[test]
    fn an_unchanged_list_takes_one_look() {
        let list: Vec<u64> = (0..100).collect();
        assert_eq!(find(&drawn(49, 49..60), 1, &list), (Some(0), 1));
        // Changes below the first row in view do not count.
        let list: Vec<u64> = (0..52).chain(900..950).collect();
        assert_eq!(find(&drawn(49, 49..60), 1, &list), (Some(0), 1));
    }

    #[test]
    fn rows_inserted_above() {
        let list: Vec<u64> = (900..907).chain(0..100).collect();
        assert_eq!(find(&drawn(49, 49..60), 1, &list).0, Some(7));
        assert_eq!(find(&drawn(0, 0..12), 0, &list).0, Some(7));
    }

    #[test]
    fn rows_deleted_above() {
        let list: Vec<u64> = (20..100).collect();
        assert_eq!(find(&drawn(49, 49..60), 1, &list).0, Some(-20));
        // The list is now shorter than the old index.
        let list: Vec<u64> = (45..60).collect();
        assert_eq!(find(&drawn(49, 49..60), 1, &list).0, Some(-45));
    }

    #[test]
    fn the_next_row_stands_in_for_one_that_is_gone() {
        let gone = |i: &u64| *i != 50 && *i != 51;
        let list: Vec<u64> = (900..903).chain((0..100).filter(gone)).collect();
        assert_eq!(find(&drawn(49, 49..60), 1, &list).0, Some(1));
        // Also in a list too long to be sure that the first one is gone.
        let list: Vec<u64> = (9_000_000..9_000_003)
            .chain((0..100_000).filter(gone))
            .collect();
        assert_eq!(find(&drawn(49, 49..60), 1, &list), (Some(1), SEARCH));
    }

    /// The view from entry 20'000 on and the focus in `entry`, in `list`: the
    /// shift, the new index of the focus and the calls.
    fn find_both(entry: u64, list: &[u64]) -> (i64, u64, usize) {
        let old = DrawnKeys {
            keys: drawn(19_999, 19_999..20_013),
            first: 1,
        };
        let id = |key: &u64| Id::unique(*key);
        let focus = Some((id(&entry), entry));
        let mut calls = 0;
        let key = |i: u64| {
            calls += 1;
            list[i as usize]
        };
        let (shift, focus) = find_rows(&old, focus, list.len() as u64, key, id);
        (shift, focus.expect("a row").1, calls)
    }

    #[test]
    fn view_and_focus_share_one_search() {
        let old = 0..100_000;
        let new = |count: u64| 1_000_000..1_000_000 + count;
        let list: Vec<u64> = old.clone().collect();
        // At rest: one look each, and one in all for the first row in view.
        assert_eq!(find_both(20_000, &list), (0, 20_000, 1));
        assert_eq!(find_both(20_005, &list), (0, 20_005, 2));
        assert_eq!(find_both(4, &list), (0, 4, 2));
        // Above both.
        let list: Vec<u64> = new(4900).chain(old.clone()).collect();
        for entry in [20_005, 4] {
            let (shift, focus, calls) = find_both(entry, &list);
            assert_eq!((shift, focus), (4900, entry + 4900));
            assert!(calls <= SEARCH, "{calls}");
        }
        // Between the two: the sweep passed the focus, or goes on to it.
        for at in [20_000, 20_001] {
            let list: Vec<u64> = (0..at).chain(new(4900)).chain(at..100_000).collect();
            for entry in [20_005, 19_999] {
                let (shift, focus, calls) = find_both(entry, &list);
                assert_eq!(shift, if at == 20_000 { 4900 } else { 0 });
                assert_eq!(focus, if entry < at { entry } else { entry + 4900 });
                assert!(calls <= SEARCH, "{calls}");
            }
        }
        // The focus went the other way than the view.
        let mut list: Vec<u64> = new(2000).chain(old.clone()).collect();
        list.retain(|key| *key != 20_005);
        list.insert(17_000, 20_005);
        assert_eq!(find_both(20_005, &list).1, 17_000);
        // The first row in view is gone: the far focus is still found.
        let list: Vec<u64> = old.filter(|key| *key != 20_000).collect();
        let (shift, focus, calls) = find_both(4, &list);
        assert_eq!((shift, focus), (-1, 4));
        assert!(calls <= SEARCH, "{calls}");
        // Nothing is left.
        let list: Vec<u64> = new(100_000).collect();
        for entry in [20_005, 4] {
            let (shift, _, calls) = find_both(entry, &list);
            assert_eq!((shift, calls), (0, SEARCH));
        }
    }

    #[test]
    fn a_replaced_list_ends_the_search() {
        let list: Vec<u64> = (1_000_000..1_050_000).collect();
        assert_eq!(find(&drawn(49, 49..60), 1, &list), (None, 10_000));
        assert_eq!(find(&drawn(49, 49..60), 1, &[7, 8]), (None, 2));
        assert_eq!(find(&drawn(49, 49..60), 1, &[]), (None, 0));
        assert_eq!(find(&[], 0, &list), (None, 0));
        // An index past the end.
        assert_eq!(find(&drawn(90_000, 49..60), 1, &list), (None, 10_000));
    }
}
