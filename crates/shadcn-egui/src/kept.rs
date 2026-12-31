//! What widgets keep from one pass to the next, by id, in the context's
//! temporary data. Widgets come and go, as the rows of a long list do: those
//! that are gone leave nothing here, where egui's own store keeps each entry
//! for ever.

use crate::components::shared::{with_viewport_state, PerViewport};
use egui::{Context, Id, IdMap};

/// Entries of widgets that are gone are dropped after this many seconds.
const KEEP: f64 = 10.0; // behaviour-ok: far longer than a transition, not a design token

/// When an entry was last asked for, in its viewport.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Seen {
    pub(crate) pass: u64,
    pub(crate) time: f64,
}

/// The entries of one type in one viewport: each viewport counts its own
/// passes and can have a clock of its own.
#[derive(Clone)]
struct Kept<T> {
    of: IdMap<(Option<T>, Seen)>,
    /// The time of the last sweep.
    swept: f64,
}

impl<T> Default for Kept<T> {
    fn default() -> Self {
        Self {
            of: IdMap::default(),
            swept: 0.0,
        }
    }
}

impl<T> Kept<T> {
    /// Now and then, drops the entries of widgets that are gone: not asked
    /// for in the last pass, nor for some time. Time alone does not tell: an
    /// app at rest paints no frame, and its widgets are still in view.
    fn sweep(&mut self, now: Seen) {
        if now.time - self.swept <= KEEP {
            return;
        }
        self.swept = now.time;
        self.of
            .retain(|_, (_, seen)| seen.pass + 1 >= now.pass || now.time - seen.time <= KEEP);
        // A fast scroll leaves a large map; room to grow saves the next one
        // the same steps.
        self.of.shrink_to(2 * self.of.len()); // behaviour-ok: spare capacity
    }

    fn with<R>(&mut self, id: Id, now: Seen, f: impl FnOnce(&mut Option<T>, Seen, Seen) -> R) -> R {
        let (value, seen) = self.of.entry(id).or_insert_with(|| (None, now));
        let before = std::mem::replace(seen, now);
        f(value, before, now)
    }
}

fn kept_id() -> Id {
    Id::unique("shadcn_egui::kept")
}

/// Runs `f` on the entry of the widget part `id` in this viewport, `None`
/// when it is new, with the pass and time that asked for it before (now for a
/// new one), and with now. A part in view asks in every pass, else it counts
/// as gone. `f` runs under the context's lock.
pub(crate) fn with<T, R>(
    ctx: &Context,
    id: Id,
    f: impl FnOnce(&mut Option<T>, Seen, Seen) -> R,
) -> R
where
    T: Clone + Send + Sync + 'static,
{
    let (viewport, time) = ctx.input(|i| (i.raw.viewport_id, i.time));
    let pass = ctx.cumulative_pass_nr();
    let now = Seen { pass, time };
    // Widgets call this many times in a pass: all but the first find the
    // viewport's entries at once.
    let first = ctx.data_mut(|d| {
        let all = d.get_temp_mut_or_default::<PerViewport<Kept<T>>>(kept_id());
        match all.current(viewport, pass) {
            Some(kept) => Ok(kept.with(id, now, f)),
            None => Err(f),
        }
    });
    let mut f = match first {
        Ok(done) => return done,
        Err(f) => Some(f),
    };
    with_viewport_state(
        ctx,
        kept_id(),
        viewport,
        pass,
        |all: &mut PerViewport<Kept<T>>, closed| {
            let kept = all.at(closed, viewport, pass, |kept, _| kept.sweep(now));
            kept.with(id, now, f.take().expect("runs once"))
        },
    )
}

/// The value kept under `id`.
pub(crate) fn get<T: Clone + Send + Sync + 'static>(ctx: &Context, id: Id) -> Option<T> {
    with(ctx, id, |slot, _, _| slot.clone())
}

/// Takes the value under `id` out, for one that is put back with [`set`] in the
/// same pass: large ones need no copy.
pub(crate) fn take<T: Clone + Send + Sync + 'static>(ctx: &Context, id: Id) -> Option<T> {
    with(ctx, id, |slot, _, _| slot.take())
}

/// Keeps `value` under `id`.
pub(crate) fn set<T: Clone + Send + Sync + 'static>(ctx: &Context, id: Id, value: T) {
    with(ctx, id, |slot, _, _| *slot = Some(value));
}

/// Runs `f` on the value under `id`, the default one when there is none.
pub(crate) fn update<T, R>(ctx: &Context, id: Id, f: impl FnOnce(&mut T) -> R) -> R
where
    T: Clone + Default + Send + Sync + 'static,
{
    with(ctx, id, |slot, _, _| f(slot.get_or_insert_default()))
}

/// The entries of type `T` in the root viewport and the room for them.
#[cfg(test)]
pub(crate) fn size<T: Clone + Send + Sync + 'static>(ctx: &Context) -> (usize, usize) {
    ctx.data_mut(|d| {
        let all = d.get_temp_mut_or_default::<PerViewport<Kept<T>>>(kept_id());
        all.get(egui::ViewportId::ROOT)
            .map_or((0, 0), |kept| (kept.of.len(), kept.of.capacity()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::table::{Column, Table};
    use crate::layout;
    use egui::{Align, RawInput, Ui, ViewportId};

    fn frame(ctx: &Context, viewport: ViewportId, time: f64, mut add: impl FnMut(&mut Ui)) {
        let mut input = RawInput {
            viewport_id: viewport,
            time: Some(time),
            ..Default::default()
        };
        input.viewports.entry(viewport).or_default();
        ctx.run_ui(input, |ui| add(ui))
            .drop_without_applying_deltas();
    }

    fn touch(ids: std::ops::Range<u32>) -> impl FnMut(&mut Ui) {
        move |ui| {
            for id in ids.clone() {
                update(ui.ctx(), Id::unique(id), |n: &mut u32| *n += 1);
            }
        }
    }

    #[test]
    fn widgets_that_are_gone_leave_nothing() {
        let ctx = Context::default();
        let root = ViewportId::ROOT;
        frame(&ctx, root, 1.0, touch(0..10_000));
        frame(&ctx, root, 1.0 + KEEP / 2.0, touch(10_000..10_050));
        frame(&ctx, root, 2.0 + KEEP, touch(10_050..10_051));
        let (len, room) = size::<u32>(&ctx);
        assert_eq!(len, 51);
        assert!(room < 1000, "{room}");
    }

    /// An app at rest paints no frame: what is in view stays.
    #[test]
    fn widgets_in_view_stay_after_an_idle_hour() {
        let ctx = Context::default();
        for time in [1.0, 3600.0, 7200.0] {
            frame(&ctx, ViewportId::ROOT, time, touch(0..3));
        }
        frame(&ctx, ViewportId::ROOT, 7201.0, |ui| {
            assert_eq!(get::<u32>(ui.ctx(), Id::unique(2_u32)), Some(3));
        });
    }

    /// A window with a clock far ahead does not make the root's entries old,
    /// and has its own.
    #[test]
    fn each_viewport_has_its_own_entries_and_clock() {
        let ctx = Context::default();
        let window = ViewportId::from_hash_of("window");
        frame(&ctx, ViewportId::ROOT, 1.0, touch(0..3));
        for time in [5000.0, 5100.0] {
            frame(&ctx, window, time, touch(0..1));
        }
        frame(&ctx, ViewportId::ROOT, 1.1, |_| ());
        frame(&ctx, ViewportId::ROOT, 1.2, |ui| {
            assert_eq!(get::<u32>(ui.ctx(), Id::unique(0_u32)), Some(1));
        });
    }

    /// The layout helpers in the rows of a list.
    #[test]
    fn rows_scrolled_past_leave_nothing() {
        let ctx = Context::default();
        crate::Theme::vega().apply(&ctx);
        let show = |time: f64, row: usize| {
            frame(&ctx, ViewportId::ROOT, time, |ui| {
                Table::new()
                    .columns([Column::auto()])
                    .height(400.0)
                    .scroll_to_row(row, Some(Align::Min))
                    .show(ui, |t| {
                        t.rows(1_000_000, |row, _| {
                            row.show(|r| {
                                r.cell(|ui| {
                                    layout::row(ui, 4.0, |ui| {
                                        ui.label("A");
                                        layout::vstack(ui, 0.0, |ui| ui.label("B"));
                                    })
                                });
                            })
                        });
                    });
            });
            [
                size::<f32>(&ctx).0,
                size::<Vec<f32>>(&ctx).0,
                size::<Vec<Option<f32>>>(&ctx).0,
            ]
        };
        let first = show(1.0, 0);
        assert!(first.iter().all(|&n| n > 5), "{first:?}");
        let mut time = 1.0;
        for row in (0..5000).step_by(10) {
            time += 0.1;
            let now = show(time, row);
            // Twice what comes in the time an entry stays.
            assert!(now.iter().all(|&n| n < 5000), "{now:?} at row {row}");
        }
        for _ in 0..3 {
            time += KEEP + 1.0;
            show(time, 5000);
        }
        let last = show(time, 5000);
        assert!(
            last.iter().zip(first).all(|(&n, first)| n <= first + 5),
            "{first:?}, {last:?}"
        );
    }
}
