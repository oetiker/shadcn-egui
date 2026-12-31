//! A [`List`] of any length in a [`ScrollArea`]: egui's area scrolls over a
//! stretch of it, which moves along between passes.

use super::{coast, ScrollArea, ScrollAreaOutput, PAN_MAX_DT};
use egui::scroll_area::State;
use egui::{Align, Rect, Ui, Vec2};

/// The length of a list's stretch in points: an `f32` offset in it is exact
/// to 1/256, and the fastest fling does not cover it in one pass.
const STRETCH: f64 = 40_000.0; // behaviour-ok: float precision, not a design token
/// The least length of a stretch, in views.
const STRETCH_VIEWS: f64 = 8.0; // behaviour-ok: room to scroll in, not a design token
/// The stretch moves when the view is closer to its end than this share of it.
const STRETCH_EDGE: f64 = 0.25; // behaviour-ok: room to scroll in, not a design token
/// Positions in a list closer than this are the same: egui rounds the size
/// of the content to 1/32 point.
const SAME_PLACE: f64 = 0.0625; // behaviour-ok: float tolerance, not a design token
/// A smooth scroll is there when fewer points are left.
const ARRIVED: f32 = 1.0; // behaviour-ok: egui ScrollArea `scroll_target` arrival

/// A list of equal rows for [`ScrollArea::show_list`], of any length: a
/// position in it is a row and an offset, never one `f32` distance.
///
/// `shift`, `scroll_to` and `nudge` each count once per call. A caller that
/// runs again for the same change, as in the repeat of a discarded pass,
/// gives 0 and `None`: the area remembers what it did in the discarded one.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct List {
    /// The rows of the whole list.
    pub(crate) count: u64,
    /// The height of every row in points, above 0 and a whole number of
    /// pixels. When it differs from the last pass, the view keeps its first
    /// row and the share of it that is scrolled out.
    pub(crate) row_height: f32,
    /// Rows that came (above 0) or went (below 0) above the view since the
    /// last call: the view goes along with its rows. Counts once per call; a
    /// repeated pass gives 0.
    pub(crate) shift: i64,
    /// Go to this row, an index after `shift`, in this pass; an alignment of
    /// `None` moves only as far as needed. It wins over `nudge` and over the
    /// user's scroll, and ends a fling. While the height of the view is not
    /// known, or changes in this pass, the area keeps it for the next pass.
    /// Counts once per call; a repeated pass gives `None`.
    pub(crate) scroll_to: Option<(u64, Option<Align>)>,
    /// Moves the view down by this many points in this pass (up below 0),
    /// at most to the list's end. Home, End and the thumb win over it.
    /// Counts once per call; a repeated pass gives 0.
    pub(crate) nudge: f32,
    /// The x of the vertical bar's right edge, for a list inside a wider
    /// sideways area; `None` puts the bar at the right edge of this area.
    pub(crate) bar_right: Option<f32>,
    /// The list's length is not known yet, and `count` rows fill the view: it
    /// is cut there, without a bar and a way to scroll. It stays a Tab stop.
    pub(crate) endless: bool,
}

/// The part of a [`List`] the content `Ui` stands for in this pass.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Stretch {
    /// The index of the row at the top of the content `Ui`.
    pub(crate) base: u64,
    /// The rows the content `Ui` has room for, from `base` on.
    pub(crate) rows: u64,
    /// The top of the view, in points below the top of the content `Ui`.
    pub(crate) offset: f32,
    /// The height of the view.
    pub(crate) height: f32,
    /// Whether the user moved the view up or down since the last pass, by
    /// wheel, touch, fling, thumb or a scroll key; what the program or the
    /// focus moved does not count. The last pass can be a discarded one, so
    /// a caller notes it in every pass: the repeat no longer has it.
    pub(crate) user_input: bool,
}

/// Where the `Debug` text of egui's scroll state shows the scroll targets.
const TARGET_FIELD: &str = "offset_target: [";

/// A smooth scroll of egui's area along one axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Target {
    /// The input times of its start and its end.
    pub(super) span: (f64, f64),
    /// The offset it goes to.
    pub(super) to: f32,
}

/// The targets a state scrolls to, per axis; `None` when egui's text of it is
/// not known. egui 0.38 keeps them private; only `Debug` shows them.
fn targets(state: &State) -> Option<[Option<Target>; 2]> {
    let text = format!("{state:?}");
    let targets = targets_in(&text);
    debug_assert!(targets.is_some(), "egui's scroll state changed: {text}");
    targets
}

pub(super) fn targets_in(text: &str) -> Option<[Option<Target>; 2]> {
    fn target(text: &str) -> Option<(Option<Target>, &str)> {
        if let Some(rest) = text.strip_prefix("None") {
            return Some((None, rest));
        }
        let rest = text.strip_prefix("Some(ScrollingToTarget { animation_time_span: (")?;
        let (start, rest) = rest.split_once(", ")?;
        let (end, rest) = rest.split_once("), target_offset: ")?;
        let (to, rest) = rest.split_once(" })")?;
        let span = (start.parse().ok()?, end.parse().ok()?);
        let to = to.parse().ok()?;
        Some((Some(Target { span, to }), rest))
    }
    let (_, rest) = text.split_once(TARGET_FIELD)?;
    let (x, rest) = target(rest)?;
    let (y, rest) = target(rest.strip_prefix(", ")?)?;
    rest.starts_with(']').then_some([x, y])
}

/// Whether `targets` has one up or down. Unknown ones count as such: the
/// stretch then moves only at its end.
pub(super) fn goes_down(targets: Option<[Option<Target>; 2]>) -> bool {
    targets.is_none_or(|t| t[1].is_some())
}

/// Whether egui's area still scrolls up or down to a target, an absolute
/// offset in its content.
pub(super) fn target_pending(state: &State) -> bool {
    goes_down(targets(state))
}

/// The offset of the target `to` when rows of `old` points get `new` ones.
/// egui aligned a row with the top, the centre or the bottom of the `view`,
/// `gap` points off at the ends: it is the row that such a place fits best,
/// and it keeps the place.
fn realigned(to: f64, down: bool, old: f64, new: f64, view: f64, gap: f64) -> f64 {
    // Several can fit alike, as with whole rows in view: a scroll down ends
    // at the bottom, one up at the top.
    let mut places = [Align::Min, Align::Max, Align::Center];
    if down {
        places.swap(0, 1);
    }
    let row_at = |align: Align| {
        let share = f64::from(align.to_factor());
        let gap = gap * (2.0 * share - 1.0); // behaviour-ok: egui's sign of the gap
        ((to - gap + (view - old) * share) / old, share, gap)
    };
    // By how much the row misses the place, less what egui rounds.
    let miss = |row: f64| ((row - row.round()).abs() * old / SAME_PLACE).round();
    let (row, share, gap) = places
        .map(row_at)
        .into_iter()
        .min_by(|a, b| miss(a.0).total_cmp(&miss(b.0)))
        .expect("three places");
    row * new - (view - new) * share + gap
}

/// What the area keeps of its list between passes.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ListMemory {
    /// The first row of the stretch.
    pub(super) base: Option<u64>,
    /// The height of its rows in the last pass.
    pub(super) row_height: f32,
    /// The view of the last pass.
    pub(super) view: Option<Rect>,
    /// The position from the list's top that a key or the thumb asked for;
    /// infinity is its end.
    pub(super) jump: Option<f64>,
    /// This pass went to the end, as the view of the last pass has it.
    to_end: bool,
    /// The row to go to, until a view of a known height showed it.
    pub(super) scroll_to: Option<(u64, Option<Align>)>,
    /// The smooth scrolls the area took over from egui, per axis: egui's
    /// target stays where it is when the rows move in the content.
    pub(super) carried: [Option<Target>; 2],
    /// The speed of a sideways fling the area took over from egui.
    pub(super) speed_x: f32,
    /// The user moved the view after the last pass read its offset.
    pub(super) user_moved: bool,
}

impl ListMemory {
    /// Lays the stretch of `list` for this pass and moves `offset` with it.
    /// `pan_speed` is that of a fling in a disabled `Ui`, `gap` the item
    /// spacing. Returns the rows in it, and whether egui's state must go, with
    /// its scroll targets and its speed: what of them is to go on goes on in
    /// [`ListMemory::go_on`].
    pub(super) fn lay_stretch(
        &mut self,
        list: &List,
        state: Option<&State>,
        offset: &mut f32,
        pan_speed: &mut f32,
        gap: f32,
    ) -> (u64, bool) {
        debug_assert!(list.row_height > 0.0, "a list's rows have a height");
        let h = f64::from(list.row_height);
        let view = self.view.map_or(0.0, |r| f64::from(r.height()));
        let len = STRETCH.max(STRETCH_VIEWS * view);
        let rows = list.count.min((len / h).ceil() as u64);
        let last_base = list.count - rows;
        let max = match list.endless {
            true => 0.0,
            false => (list.count as f64 * h - view).max(0.0),
        };
        let old_height = std::mem::replace(&mut self.row_height, list.row_height);
        // A row kept from the last pass is an index before the shift.
        let kept = self
            .scroll_to
            .take()
            .map(|(row, align)| (row.saturating_add_signed(list.shift), align));
        self.scroll_to = list.scroll_to.or(kept).filter(|_| list.count > 0);
        let Some(old_base) = self.base else {
            // Without a base, egui's own offset says nothing.
            self.base = Some(0);
            *offset = 0.0;
            return (rows, true);
        };

        // The same share of the same row, also at another row height.
        let scale = h / f64::from(old_height);
        // Rows above came or went: the base goes along, the offset stays.
        let want = i128::from(old_base) + i128::from(list.shift);
        let mut base = want.clamp(0, i128::from(last_base)) as u64;
        let mut at = f64::from(*offset) * scale
            + (want - i128::from(base)) as f64 * h
            + f64::from(list.nudge);
        let resized = list.row_height != old_height;
        // Whether an offset from before this pass now means another place.
        let mut moved = resized || i128::from(base) != want;
        let ends = |base: u64| {
            let above = base as f64 * h;
            (-above, max - above)
        };
        let (start, end) = ends(base);
        if at < start - SAME_PLACE || at > end + SAME_PLACE {
            at = at.clamp(start, end);
            moved = true;
        }

        self.to_end = self.jump == Some(f64::INFINITY);
        let now = base as f64 * h + at;
        // A place between the ends goes along with its rows.
        let with_rows = |to: f64| to * scale + list.shift as f64 * h;
        let mut jump = self
            .jump
            .take()
            .map(|to| if to > 0.0 { with_rows(to) } else { to });
        if let Some((row, align)) = self.scroll_to.filter(|_| view > 0.0) {
            self.to_end = false;
            let top = row.min(list.count - 1) as f64 * h;
            let room = view - h;
            jump = Some(match align {
                Some(a) => top - room * f64::from(a.to_factor()),
                // A row taller than the view fills it.
                None => now.clamp(top - room.max(0.0), top - room.min(0.0)),
            });
        } else if let Some(to) = jump {
            self.user_moved |= (to.clamp(0.0, max) - now).abs() > SAME_PLACE;
        }

        let reset = if let Some(to) = jump {
            let to = to.clamp(0.0, max);
            base = (((to - len / 2.0) / h).round().max(0.0) as u64).min(last_base);
            at = to - base as f64 * h;
            self.carried[1] = None;
            *pan_speed = 0.0;
            let targets = state.map_or(Some([None; 2]), targets);
            let reset = goes_down(targets) || state.is_some_and(|s| s.velocity().y != 0.0);
            if reset {
                self.carry_sideways(state, targets);
            }
            reset
        } else {
            let (above, below) = (base > 0, base < last_base);
            let stretch_end = rows as f64 * h - view;
            let edge = len * STRETCH_EDGE;
            let off_centre = (above && at < edge) || (below && at > stretch_end - edge);
            let at_false_end = (above && at <= 0.0) || (below && at >= stretch_end);
            let targets = match state.filter(|_| off_centre || moved) {
                Some(state) => targets(state),
                None => Some([None; 2]),
            };
            // The target is an offset in the stretch as it was: the stretch
            // waits for it, unless the view has no way to go.
            let pending = goes_down(targets);
            if off_centre && (!pending || at_false_end || moved) {
                let by = ((at - len / 2.0) / h).round() as i64;
                let new = base.saturating_add_signed(by).min(last_base);
                at -= (i128::from(new) - i128::from(base)) as f64 * h;
                base = new;
                moved = true;
            }
            let reset = pending && moved;
            if reset {
                self.carry_sideways(state, targets);
                self.carried[1] = targets.and_then(|t| t[1]);
            }
            if let Some(target) = &mut self.carried[1] {
                let mut to = f64::from(target.to);
                if resized {
                    let down = target.to > *offset;
                    to = realigned(to, down, h / scale, h, view, f64::from(gap));
                }
                target.to = (to + (want - i128::from(base)) as f64 * h) as f32;
            }
            reset
        };
        self.base = Some(base);
        *offset = at as f32;
        (rows, reset)
    }

    /// Takes over what egui's area does sideways, before its state goes.
    fn carry_sideways(&mut self, state: Option<&State>, targets: Option<[Option<Target>; 2]>) {
        self.carried[0] = targets.and_then(|t| t[0]).or(self.carried[0]);
        let speed = state.map_or(0.0, |s| s.velocity().x);
        if speed != 0.0 {
            self.speed_x = speed;
        }
    }

    /// Goes on with the scrolls taken over from egui, at the end of a pass
    /// as egui's area does: moves `offset` for the next one. `moved` tells
    /// per axis whether egui's area moved the offset, and `held` whether a
    /// finger holds the content.
    pub(super) fn go_on(&mut self, ui: &Ui, moved: [bool; 2], held: bool, offset: &mut Vec2) {
        if self.carried == [None; 2] && self.speed_x == 0.0 {
            return;
        }
        // The user, or a target of egui's own, took over.
        for d in 0..2 {
            if held || moved[d] {
                self.carried[d] = None;
            }
        }
        if held || self.carried[0].is_some() {
            self.speed_x = 0.0;
        }
        let (time, dt) = ui.input(|i| (i.time, i.stable_dt.min(PAN_MAX_DT)));
        for d in 0..2 {
            let Some(Target { span, to }) = self.carried[d] else {
                continue;
            };
            // egui's step: it is there when less than a point is left.
            let share =
                egui::emath::interpolation_factor(span, time, dt, egui::emath::ease_in_ease_out);
            let ended = share >= 1.0; // behaviour-ok: the whole way
            if ended || (offset[d] - to).abs() < ARRIVED {
                offset[d] = to;
                self.carried[d] = None;
            } else {
                offset[d] += (to - offset[d]) * share;
            }
        }
        coast(
            &mut self.speed_x,
            &mut offset.x,
            dt,
            ui.spacing().scroll.kinetic,
        );
        ui.ctx().request_repaint();
    }

    /// Notes the view of the pass that ends. Returns the points of the list
    /// above the stretch, and the way it scrolls in all.
    pub(super) fn end_pass(&mut self, ctx: &egui::Context, list: &List, view: Rect) -> (f64, f64) {
        let h = f64::from(list.row_height);
        let height = view.height();
        let known = self.view.is_some_and(|r| r.height() == height);
        self.view = Some(view);
        if self.to_end && !known {
            // The end is another place in this view: once more.
            self.jump = Some(f64::INFINITY);
            ctx.request_discard("the view of a list changed on the way to its end");
            if !ctx.will_discard() {
                ctx.request_repaint();
            }
        }
        if known && height > 0.0 {
            self.scroll_to = None;
        } else if self.scroll_to.is_some() && height > 0.0 {
            ctx.request_repaint();
        }
        (
            self.base.unwrap_or_default() as f64 * h,
            (list.count as f64 * h - f64::from(height)).max(0.0),
        )
    }
}

impl ScrollArea {
    /// Takes only the height there is: egui gives a view at least 64 points,
    /// which would cover what stands below it.
    pub(crate) fn no_least_height(mut self) -> Self {
        self.area = self.area.min_scrolled_height(0.0);
        self
    }

    /// Shows a list of any length. egui's area scrolls over a stretch of it
    /// that moves along between passes: `add_contents` draws row `i` at
    /// `(i - base) * row_height` below the top of its `Ui`. The bar, Home and
    /// End are those of the whole list, and a list that overflows is a Tab
    /// stop also when its rows take focus. One step of the wheel goes at most
    /// to the end of that stretch, about half its length ([`STRETCH`]): no
    /// device sends a longer one.
    pub(crate) fn show_list<R>(
        mut self,
        ui: &mut Ui,
        list: List,
        add_contents: impl FnOnce(&mut Ui, Stretch) -> R,
    ) -> ScrollAreaOutput<(R, Stretch)> {
        debug_assert!(
            !self.stick_to_bottom,
            "stick_to_bottom would stick to the end of the stretch"
        );
        self.list = Some(list);
        self.run(ui, |area, ui, scan| {
            area.show_viewport(ui, |ui, view| {
                let mut stretch = scan.stretch;
                stretch.offset = view.top();
                stretch.height = view.height();
                scan.content(ui, |ui| {
                    let height = stretch.rows as f32 * list.row_height;
                    ui.set_height(if list.endless {
                        height.min(view.height())
                    } else {
                        height
                    });
                    (add_contents(ui, stretch), stretch)
                })
            })
        })
    }
}
