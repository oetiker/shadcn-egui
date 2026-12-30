//! Dragging a column's head to another place: the line where the column would
//! land, and the way of the table under a pointer at its edge.

use super::view::TableView;
use super::{Column, TableState};
use crate::components::shared::{line_width, part_painter};
use crate::style::{Paint, Recipe, Role, State};
use egui::style::ScrollAnimation;
use egui::{
    pos2, Context, CursorIcon, Event, Id, Key, Modifiers, PointerButton, Rect, Sense, Ui, Vec2,
    WidgetRect,
};

/// How near the edge of its view the pointer scrolls the table, at most a
/// quarter of the view.
const EDGE: f32 = 40.0; // behaviour-ok: a zone for the pointer, not a design token
/// Points per second with the pointer on the edge or past it.
const SPEED: f32 = 600.0; // behaviour-ok: a pace the eye can follow, not a design token
/// The longest time one frame scrolls for, in seconds.
const MAX_DT: f32 = 0.1; // behaviour-ok: as the ScrollArea's pan

/// A head that is being dragged.
#[derive(Clone, Copy, Debug)]
pub(super) struct Drag {
    /// Its declared column.
    pub(super) column: usize,
    /// The pointer let go of it in this pass.
    pub(super) dropped: bool,
}

/// Where a dragged column goes: the declared one, and its place among the
/// visible ones, counted without it.
pub(super) type Drop = (usize, usize);

/// Takes drags on the part `rect` of the head of `column`, before what stands on
/// it is drawn: clicks go to that. The `id` is the column's, wherever it is
/// declared, and `table` that of its table.
///
/// A finger pans the table, so on a touch screen the head is there for the
/// mouse only: while it is over it, and until it lets go.
pub(super) fn grip(ui: &Ui, rect: Rect, id: Id, table: Id, column: usize) -> Option<Drag> {
    let ctx = ui.ctx();
    let (touch, touched) = ctx.input(|i| (i.has_touch_screen(), i.any_touches()));
    let is_dragged = || ctx.is_being_dragged(id) || ctx.drag_stopped_id() == Some(id);
    if touch && (touched || !(is_dragged() || ui.rect_contains_pointer(rect))) {
        if touched {
            give_to_pan(ui, id);
        }
        return None;
    }
    // With clicks, egui waits with the drag until the press is no click any
    // more. A pointer only: Tab passes it by.
    let head = ui.interact(rect, id, Sense::click_and_drag() - Sense::FOCUSABLE);
    if !(head.dragged() || head.drag_stopped()) {
        return None;
    }
    // egui keeps a drag whose widget is gone, for one that comes back. This one
    // ends with its column.
    let pass = ctx.cumulative_pass_nr();
    let last = ctx.data_mut(|d| {
        let seen = d.get_temp_mut_or(id.with("pass"), pass);
        std::mem::replace(seen, pass)
    });
    if !head.drag_started() && last + 1 < pass {
        ctx.stop_dragging();
        return None;
    }
    // egui ends a drag on Escape, whose work is done then.
    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        if ctx.input(|i| i.key_down(Key::Escape)) {
            ctx.data_mut(|d| d.insert_temp(escape_key(table), ()));
        }
        return None;
    }
    let button = PointerButton::Primary;
    let dropped = head.drag_stopped_by(button);
    if !(head.dragged_by(button) || dropped) {
        return None;
    }
    ctx.set_cursor_icon(CursorIcon::Grabbing);
    Some(Drag { column, dropped })
}

/// Where the `table` notes that Escape ended a drag and is still held.
fn escape_key(table: Id) -> Id {
    table.with("escape")
}

/// Takes the repeats of the Escape that ended a drag in the `table`, until the
/// key comes up: a dialog around the table stays open. Call it before the heads.
pub(super) fn take_escape(ctx: &Context, table: Id) {
    let key = escape_key(table);
    if ctx.data(|d| d.get_temp::<()>(key)).is_none() {
        return;
    }
    let held = ctx.input_mut(|i| {
        let mut held = true;
        i.events.retain(|event| match event {
            Event::Key {
                key: Key::Escape,
                pressed,
                ..
            } => {
                // The press after a release is a new one.
                held &= pressed;
                !held
            }
            _ => true,
        });
        held && i.key_down(Key::Escape)
    });
    if !held {
        ctx.data_mut(|d| d.remove_temp::<()>(key));
    }
}

/// A finger went down on the handle `id`, which was there as the mouse pointer
/// rests on the head: what a finger drags below it gets the drag.
fn give_to_pan(ui: &Ui, id: Id) {
    let ctx = ui.ctx();
    if !ctx.input(|i| i.pointer.any_pressed()) {
        return;
    }
    let below = ctx.viewport(|v| {
        let at = v.hits.drag.filter(|hit| hit.id == id)?;
        // Back to front.
        let under = v.hits.contains_pointer.iter();
        let under = under.take_while(|w| w.id != id);
        let drags =
            |w: &&WidgetRect| w.layer_id == at.layer_id && w.enabled && w.sense.senses_drag();
        under.filter(drags).last().map(|w| w.id)
    });
    if let Some(below) = below {
        ctx.set_dragged_id(below);
    }
}

/// Shows where the dragged column would land in the `table`, whose rows `ui`
/// holds, and scrolls it sideways if it `scrolls`. Gives the place once the
/// column is dropped.
pub(super) fn show(
    ui: &Ui,
    state: &TableState,
    view: &TableView,
    drag: Drag,
    table: Rect,
    scrolls: bool,
) -> Option<Drop> {
    let ctx = ui.ctx();
    let mut pointer = ctx.input(|i| i.pointer.interact_pos())?;
    if let Some(from_global) = ctx.layer_transform_from_global(ui.layer_id()) {
        pointer = from_global * pointer;
    }
    let order = &*state.order;
    let at = order.iter().position(|&c| c == drag.column)?;
    // The left edge of each column, and the right one of the last.
    let edge = |gap: usize| {
        let after = |&c: &usize| state.lefts[c] + state.widths[c];
        let left = order.get(gap).map(|&c| state.lefts[c]);
        table.left() + left.or_else(|| order.last().map(after)).unwrap_or(0.0)
    };
    let far = |gap: &usize| (edge(*gap) - pointer.x).abs();
    let gaps = view.gaps(&state.columns, drag.column).into_iter();
    let gap = gaps.min_by(|a, b| far(a).total_cmp(&far(b)))?;
    if drag.dropped {
        return Some((drag.column, gap - usize::from(gap > at)));
    }

    let looks = &state.looks;
    let ppp = ctx.pixels_per_point();
    let width = 2.0 * line_width(looks.theme.metrics.border, ppp); // behaviour-ok: twice the hairline
                                                                   // In the middle of the gap, but whole at the table's edges.
    let middle = edge(gap) - width / 2.0; // behaviour-ok: centred
    let left = middle.min(edge(order.len()) - width).max(table.left());
    let left = (left * ppp).round() / ppp;
    let line = Rect::from_min_max(pos2(left, table.top()), pos2(left + width, table.bottom()));
    let chain: [&[&Recipe]; 1] = [&[looks.table()]];
    let id = state.id.with("drag");
    let painter = part_painter(ui, id, &chain, looks.state(ui, State::NONE));
    let color = looks.theme.paint(Paint::Role(Role::Primary, 1.0)); // behaviour-ok: the crate's own line, in no recipe
    painter.rect_filled(line, 0.0, color);

    if scrolls {
        scroll(ui, pointer.x, table);
    }
    None
}

/// Moves the `table` on under a pointer at `x` near an edge of its view, the
/// faster the nearer, while there is more of it on that side.
fn scroll(ui: &Ui, x: f32, table: Rect) {
    let view = ui.clip_rect();
    let zone = EDGE.min(view.width() / 4.0); // behaviour-ok: see `EDGE`
    if zone <= 0.0 {
        return;
    }
    let share = |inside: f32| (1.0 - inside / zone).clamp(0.0, 1.0); // behaviour-ok: a share
    let hidden = |by: f32| by * ui.pixels_per_point() >= 1.0; // behaviour-ok: one device pixel
    let left = share(x - view.left());
    let right = share(view.right() - x);
    let way = if left > 0.0 && hidden(view.left() - table.left()) {
        left
    } else if right > 0.0 && hidden(table.right() - view.right()) {
        -right
    } else {
        return;
    };
    let dt = ui.input(|i| i.stable_dt).min(MAX_DT);
    let by = Vec2::new(way * SPEED * dt, 0.0);
    ui.scroll_with_delta_animation(by, ScrollAnimation::none());
    ui.ctx().request_repaint();
}

/// Whether the head of `column` can be dragged, in a table with a view.
pub(super) fn is_grip(column: &Column) -> bool {
    column.is_movable() && column.key().is_some()
}
