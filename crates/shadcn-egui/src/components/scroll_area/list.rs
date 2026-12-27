//! A [`List`] of any length in a [`ScrollArea`]: egui's area scrolls over a
//! stretch of it, which moves along between passes.

use super::{ScrollArea, ScrollAreaOutput};
use egui::{Align, Rect, Ui};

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

/// Whether egui's area still scrolls to a target, an absolute offset in its
/// content. egui 0.38 keeps it private; only `Debug` shows it.
pub(super) fn target_pending(state: &egui::scroll_area::State) -> bool {
    let text = format!("{state:?}");
    debug_assert!(
        text.contains(TARGET_FIELD),
        "egui's scroll state changed: {text}"
    );
    text_shows_target(&text)
}

/// Whether the text of a scroll state shows a target. A text without the
/// field counts as one: the stretch then moves only at its end.
pub(super) fn text_shows_target(text: &str) -> bool {
    text.split_once(TARGET_FIELD)
        .is_none_or(|(_, targets)| !targets.starts_with("None, None]"))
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
    /// The row to go to, until a view of a known height showed it.
    pub(super) scroll_to: Option<(u64, Option<Align>)>,
    /// The offset in the stretch a focus scroll under way goes to.
    pub(super) focus_to: Option<f32>,
    /// The user moved the view after the last pass read its offset.
    pub(super) user_moved: bool,
}

impl ListMemory {
    /// Lays the stretch of `list` for this pass and moves `offset` with it.
    /// Returns the rows in it, and whether egui's state must go, with its
    /// scroll target and its speed.
    pub(super) fn lay_stretch(
        &mut self,
        list: &List,
        state: Option<&egui::scroll_area::State>,
        offset: &mut f32,
    ) -> (u64, bool) {
        debug_assert!(list.row_height > 0.0, "a list's rows have a height");
        let h = f64::from(list.row_height);
        let view = self.view.map_or(0.0, |r| f64::from(r.height()));
        let len = STRETCH.max(STRETCH_VIEWS * view);
        let rows = list.count.min((len / h).ceil() as u64);
        let last_base = list.count - rows;
        let max = (list.count as f64 * h - view).max(0.0);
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
        // Whether an offset from before this pass now means another place.
        let mut moved = scale != 1.0 || i128::from(base) != want; // behaviour-ok: no change of the height
        let ends = |base: u64| {
            let above = base as f64 * h;
            (-above, max - above)
        };
        let (start, end) = ends(base);
        if at < start - SAME_PLACE || at > end + SAME_PLACE {
            at = at.clamp(start, end);
            moved = true;
        }

        let now = base as f64 * h + at;
        let mut jump = self.jump.take().map(|to| (to * scale).clamp(0.0, max));
        if let Some((row, align)) = self.scroll_to.filter(|_| view > 0.0) {
            let top = row.min(list.count - 1) as f64 * h;
            let room = view - h;
            jump = Some(match align {
                Some(a) => top - room * f64::from(a.to_factor()),
                // A row taller than the view fills it.
                None => now.clamp(top - room.max(0.0), top - room.min(0.0)),
            });
        } else if let Some(to) = jump {
            self.user_moved |= (to - now).abs() > SAME_PLACE;
        }

        let reset = if let Some(to) = jump {
            let to = to.clamp(0.0, max);
            base = (((to - len / 2.0) / h).round().max(0.0) as u64).min(last_base);
            at = to - base as f64 * h;
            true
        } else {
            let (above, below) = (base > 0, base < last_base);
            let stretch_end = rows as f64 * h - view;
            let edge = len * STRETCH_EDGE;
            let off_centre = (above && at < edge) || (below && at > stretch_end - edge);
            let at_false_end = (above && at <= 0.0) || (below && at >= stretch_end);
            // The target is an offset in the stretch as it was: the stretch
            // waits for it, unless the view has no way to go.
            let pending = (off_centre || moved) && state.is_some_and(target_pending);
            if off_centre && (!pending || at_false_end || moved) {
                let by = ((at - len / 2.0) / h).round() as i64;
                let new = base.saturating_add_signed(by).min(last_base);
                at -= (i128::from(new) - i128::from(base)) as f64 * h;
                base = new;
                moved = true;
            }
            let dropped = pending && moved;
            if let Some(to) = self.focus_to.filter(|_| dropped) {
                // A focus scroll is not smooth: it arrives in this pass.
                let (start, end) = ends(base);
                at = (at + f64::from(to - *offset) * scale).clamp(start, end);
            }
            dropped
        };
        self.base = Some(base);
        *offset = at as f32;
        (rows, reset)
    }

    /// Notes the view of the pass that ends. Returns the points of the list
    /// above the stretch, and the way it scrolls in all.
    pub(super) fn end_pass(&mut self, ctx: &egui::Context, list: &List, view: Rect) -> (f64, f64) {
        let h = f64::from(list.row_height);
        let height = view.height();
        let known = self.view.is_some_and(|r| r.height() == height);
        self.view = Some(view);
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
    /// Shows a list of any length. egui's area scrolls over a stretch of it
    /// that moves along between passes: `add_contents` draws row `i` at
    /// `(i - base) * row_height` below the top of its `Ui`. The bar, Home and
    /// End are those of the whole list, and a list that overflows is a Tab
    /// stop also when its rows take focus.
    #[cfg_attr(not(test), expect(dead_code, reason = "used by Task 6"))]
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
                    ui.set_height(stretch.rows as f32 * list.row_height);
                    (add_contents(ui, stretch), stretch)
                })
            })
        })
    }
}
