//! Tab in a table with moved columns: from cell to cell as they stand on
//! the screen.
//!
//! egui's Tab order is the order in which the widgets are called, and a row
//! calls its cells in the declared order. So before they run, the row names
//! its focusable widgets of the previous pass to egui in screen order: egui
//! hands the focus from one name to the next, and the widgets find it there
//! when they are drawn. Only egui's public functions are used.

use super::columns::covered;
use crate::kept;
use egui::{Context, Event, FocusDirection, Id, Key, LayerId, Popup, Ui};
use std::ops::Range;
use std::rc::Rc;

/// A focusable widget of a row.
#[derive(Clone, Debug, PartialEq)]
struct Stop {
    id: Id,
    /// The declared columns of its cell; none for the row itself.
    columns: Range<usize>,
}

impl Stop {
    /// Its place in a row with the columns `order`: 0 is the row itself.
    /// `None` in a hidden column.
    fn place(&self, order: &[usize]) -> Option<usize> {
        place(order, &self.columns)
    }
}

fn place(order: &[usize], columns: &Range<usize>) -> Option<usize> {
    if columns.is_empty() {
        return Some(0);
    }
    covered(order, columns.clone()).map(|places| places.start + 1)
}

/// What a row keeps from one pass to the next.
#[derive(Clone, Debug)]
struct Names {
    /// Its widgets, in the order of the calls.
    stops: Vec<Stop>,
    /// Those it named that were not drawn.
    ghosts: Vec<Stop>,
}

/// Where a cell began.
pub(super) struct Start {
    widgets: usize,
    focused: Option<Id>,
}

/// The Tab order of a row while it is drawn.
pub(super) struct TabOrder {
    key: Id,
    layer: LayerId,
    /// The visible columns, from left to right.
    order: Rc<[usize]>,
    named: Vec<Stop>,
    now: Vec<Stop>,
    /// Takes a focus that egui would hand to the next widget called.
    probe: Id,
    /// The widget that got the focus by its name.
    arrived: Option<Id>,
    /// The probe has the focus: it is for the first widget from this place on.
    taken: Option<usize>,
}

impl TabOrder {
    /// Names the widgets of the row `key`, before any of them is drawn.
    /// `probe` is an id for the table.
    pub(super) fn begin(ui: &Ui, key: Id, probe: Id, order: Rc<[usize]>) -> Self {
        let (ctx, layer) = (ui.ctx(), ui.layer_id());
        // What was not drawn in the previous pass names nothing.
        let seen = kept::with(ctx, key, |slot: &mut Option<Names>, before, now| {
            slot.take().filter(|_| before.pass + 1 == now.pass)
        });
        let known = seen.is_some();
        let (mut stops, ghosts) = seen.map_or_else(Default::default, |n| (n.stops, n.ghosts));
        let before = focused(ctx);
        // The focus landed on a widget that is gone: it goes on, the way it
        // came.
        if let Some(ghost) = ghosts.into_iter().find(|g| before == Some(g.id)) {
            let back = ctx.memory(|m| m.focused_via()) == Some(FocusDirection::Previous);
            let way = if back {
                FocusDirection::Previous
            } else {
                FocusDirection::Next
            };
            stops.push(ghost);
            ctx.memory_mut(|m| m.move_focus(way));
        }
        let mut named = on_screen(&order, &stops);
        // Tab from the trigger of an open popup enters the popup, which is
        // called after it: the trigger is to hand on the focus when it is
        // drawn, not here.
        let open = |stop: &Stop| {
            before == Some(stop.id)
                && ctx
                    .read_response(stop.id)
                    .is_some_and(|r| Popup::is_id_open(ctx, Popup::default_response_id(&r)))
        };
        if let Some(trigger) = named.iter().position(open).filter(|_| !goes_back(ctx)) {
            named.truncate(trigger);
        }
        ctx.memory_mut(|m| {
            for stop in &named {
                m.interested_in_focus(stop.id, layer);
            }
        });
        let now = focused(ctx);
        let mut row = Self {
            key,
            layer,
            order,
            named,
            now: Vec::new(),
            probe,
            arrived: now.filter(|_| now != before),
            taken: None,
        };
        if !known {
            row.catch(ctx, 0);
        } else if before.is_some() && now.is_none() {
            // Tab left the row's last widget: no cell of it gets the focus.
            row.catch(ctx, usize::MAX);
        }
        row
    }

    /// Keeps a focus that is under way from the next widget called, for the
    /// first one from the place `from` on.
    fn catch(&mut self, ctx: &Context, from: usize) {
        if focused(ctx).is_some() {
            return;
        }
        let took = ctx.memory_mut(|m| {
            m.interested_in_focus(self.probe, self.layer);
            m.has_focus(self.probe)
        });
        if took {
            self.taken = Some(from);
        }
    }

    fn widgets(&self, ctx: &Context) -> usize {
        ctx.viewport(|v| v.this_pass.widgets.get_layer(self.layer).count())
    }

    /// Before the widgets of a cell.
    pub(super) fn start(&self, ctx: &Context) -> Start {
        Start {
            widgets: self.widgets(ctx),
            focused: focused(ctx),
        }
    }

    /// After the widgets of the cell over the declared `columns`, or with
    /// none after the row's own.
    pub(super) fn note(&mut self, ctx: &Context, columns: Range<usize>, start: &Start) {
        ctx.viewport(|v| {
            let widgets = v.this_pass.widgets.get_layer(self.layer);
            let stops = widgets
                .skip(start.widgets)
                .filter(|w| w.enabled && w.sense.is_focusable())
                .map(|w| Stop {
                    id: w.id,
                    columns: columns.clone(),
                });
            self.now.extend(stops);
        });
        // Tab left a popup that the cell shows in a layer of its own, or the
        // trigger of one that has nothing to focus.
        if start.focused.is_some() && focused(ctx).is_none() {
            let place = place(&self.order, &columns).unwrap_or(0);
            self.catch(ctx, place + 1);
        }
    }

    /// After the row's cells.
    pub(super) fn end(self, ctx: &Context) {
        let now = on_screen(&self.order, &self.now);
        let last = now.last().map(|stop| stop.id);
        // Shift+Tab from the next widget goes to the last one named.
        if let Some(last) = last {
            ctx.memory_mut(|m| m.interested_in_focus(last, self.layer));
        }
        let taken = self
            .taken
            .filter(|_| ctx.memory(|m| m.has_focus(self.probe)));
        if let Some(from) = taken {
            let to = now.iter().find(|s| s.place(&self.order) >= Some(from));
            if let Some(to) = to {
                // It is drawn already: its ring shows in the next pass.
                ctx.memory_mut(|m| m.request_focus(to.id));
                ctx.request_repaint();
            } else {
                // On to what comes after the row, as egui does by itself.
                let from = last.unwrap_or(self.probe);
                ctx.memory_mut(|m| {
                    m.request_focus(from);
                    m.move_focus(FocusDirection::Next);
                    m.interested_in_focus(from, self.layer);
                });
            }
        }
        let mut ghosts = self.named;
        ghosts.retain(|stop| !self.now.contains(stop));
        if !ghosts.is_empty() {
            // A label or a disabled widget with the same id drops the focus:
            // it stays, and the next pass sends it on.
            let arrived = self.arrived.filter(|&id| ghosts.iter().any(|g| g.id == id));
            if let Some(id) = arrived.filter(|_| focused(ctx).is_none()) {
                ctx.memory_mut(|m| m.request_focus(id));
            }
            ctx.request_repaint();
        }
        let stops = self.now;
        kept::set(ctx, self.key, Names { stops, ghosts });
    }
}

fn focused(ctx: &Context) -> Option<Id> {
    ctx.memory(|m| m.focused())
}

/// Whether the last Tab of this pass is a Shift+Tab, as egui reads it.
fn goes_back(ctx: &Context) -> bool {
    ctx.input(|i| {
        let tabs = i.events.iter().rev().filter_map(|event| match event {
            Event::Key {
                key: Key::Tab,
                pressed: true,
                modifiers,
                ..
            } => Some(modifiers.shift_only()),
            _ => None,
        });
        tabs.into_iter().next() == Some(true)
    })
}

/// The `stops` in visible columns, from left to right in a row with the
/// columns `order`.
fn on_screen(order: &[usize], stops: &[Stop]) -> Vec<Stop> {
    let mut shown: Vec<_> = stops
        .iter()
        .filter(|stop| stop.place(order).is_some())
        .cloned()
        .collect();
    shown.sort_by_key(|stop| stop.place(order));
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_stand_as_on_the_screen() {
        let stop = |n: u32, columns: Range<usize>| Stop {
            id: Id::unique(n),
            columns,
        };
        // The row, a cell with two widgets, a hidden one, a span and a cell.
        let stops = [
            stop(0, 0..0),
            stop(1, 0..1),
            stop(2, 0..1),
            stop(3, 1..2),
            stop(4, 2..4),
            stop(5, 4..5),
        ];
        let ids: Vec<Id> = on_screen(&[4, 3, 0], &stops).iter().map(|s| s.id).collect();
        assert_eq!(ids, [0, 5, 4, 1, 2].map(|n: u32| Id::unique(n)));
    }
}
