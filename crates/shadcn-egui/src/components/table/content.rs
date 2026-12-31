//! What a table remembers of a cell's widgets.
//!
//! The width a cell needs comes from its content and the table's room, never
//! from the present width of its column, so the two do not chase each other:
//! the content is measured on its own, hidden, in the table's room. A shown
//! pass only notices that the content changed.

use crate::layout::CellNotes;
use egui::Vec2;

/// How far content may end from the edge of its room and still end there:
/// egui rounds each edge to 1/32 point.
const EDGE: f32 = 0.05; // behaviour-ok: float tolerance, not a design token

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= EDGE
}

/// What a cell in view painted.
#[derive(Clone, Copy, Debug)]
pub(super) struct Painted {
    /// [`content_hash`](crate::layout::content_hash) of it.
    pub(super) hash: u64,
    /// The points of the cell cut off on the left and on the right: a
    /// sideways scroll brings text in and out.
    pub(super) cut: [f32; 2],
}

impl Painted {
    fn is_cut_as(&self, other: &Self) -> bool {
        (0..2).all(|side| near(self.cut[side], other.cut[side]))
    }
}

/// What a shown pass saw of the content. Another view at the same offered
/// width means that the content changed.
#[derive(Clone, Copy, Debug)]
struct Seen {
    offered: f32,
    width: f32,
    notes: CellNotes,
    /// What it painted when it was last in view.
    painted: Option<Painted>,
    /// It painted something else while it was cut off at other places: the
    /// scroll did that, or a change of the content.
    doubt: bool,
    /// What it showed before the app declared other columns, until it was in
    /// view after that.
    before: Option<Before>,
    /// The content can have changed with that declaration, and neither its
    /// picture nor its width tells.
    untold: bool,
}

/// What a cell showed before the app declared other columns.
#[derive(Clone, Copy, Debug)]
struct Before {
    /// The frame of the new declaration.
    frame: u64,
    offered: f32,
    painted: Painted,
    /// An earlier declaration, right before this one, left it untold.
    untold: bool,
}

impl Before {
    /// Whether what the cell now `painted` in its `offered` width tells if its
    /// content changed. In full view it paints the same text in any width.
    /// Where the columns around it cut it off at other places, the two pictures
    /// show different parts.
    fn compares(&self, offered: f32, painted: Painted) -> bool {
        let is_whole = |painted: Painted| painted.cut.iter().all(|&cut| near(cut, 0.0));
        let whole = is_whole(self.painted) && is_whole(painted);
        let same_part = near(self.offered, offered) && self.painted.is_cut_as(&painted);
        !self.untold && (whole || same_part)
    }
}

/// What a cell's widgets measured.
#[derive(Clone, Copy, Debug)]
pub(super) struct Content {
    /// The width they need and the height they had; what fills its room
    /// counts with its smallest width.
    pub(super) size: Vec2,
    /// They fill the room they get (upstream's `w-full`).
    fills: bool,
    /// The last shown pass.
    seen: Option<Seen>,
    /// The frame that noticed a change of unknown need: the next one
    /// measures. This one shows the content at its old width, as a pass
    /// that measures shows nothing.
    changed: Option<u64>,
}

impl Content {
    /// Content of a known `size` that does not fill its room.
    pub(super) fn sized(size: Vec2) -> Self {
        Self {
            size,
            fills: false,
            seen: None,
            changed: None,
        }
    }

    /// The width the content is laid out in where its cell has `room`.
    pub(super) fn width_in(&self, room: f32) -> f32 {
        if self.fills {
            room
        } else {
            self.size.x.min(room)
        }
    }

    /// Whether `frame` has to measure the content again.
    pub(super) fn is_stale(&self, frame: u64) -> bool {
        self.changed.is_some_and(|changed| changed < frame)
    }

    /// Whether `frame` found the content changed.
    pub(super) fn changed_in(&self, frame: u64) -> bool {
        self.changed == Some(frame)
    }

    /// Whether the content is still to be measured: its size is that of a
    /// width it may not keep.
    pub(super) fn is_pending(&self) -> bool {
        self.changed.is_some()
    }

    /// The content in a table that declares other columns from `frame` on.
    pub(super) fn redeclared(mut self, frame: u64) -> Self {
        if let Some(seen) = &mut self.seen {
            seen.doubt = false;
            let untold = std::mem::take(&mut seen.untold);
            if let Some(painted) = seen.painted.take() {
                seen.before = Some(Before {
                    frame,
                    offered: seen.offered,
                    painted,
                    untold,
                });
            }
        }
        self
    }

    /// Whether the next pass is to look at it again.
    pub(super) fn is_doubtful(&self) -> bool {
        self.seen.is_some_and(|seen| seen.doubt)
    }

    /// Whether this frame could not tell if the content changed with the declared
    /// columns: the next one measures it, if the columns stand. No repaint is
    /// due where the frame before was one like it, so an app that declares other
    /// columns in every frame comes to rest.
    pub(super) fn is_untold(&self) -> bool {
        self.seen
            .is_some_and(|seen| seen.untold && seen.before.is_some_and(|before| !before.untold))
    }

    /// The content that took `size` in the measuring `room`.
    pub(super) fn measured(size: Vec2, room: f32, notes: CellNotes) -> Self {
        // An egui widget that takes all the room does not tell its least
        // width: it counts with none until it runs over its cell.
        let takes_all = (size.x - room).abs() <= EDGE;
        let need = if takes_all { 0.0 } else { size.x };
        Self {
            fills: notes.fills || takes_all,
            ..Self::sized(Vec2::new(need, size.y))
        }
    }

    /// New content one `line` high, laid out in all the room its cell has.
    pub(super) fn unknown(line: f32) -> Self {
        Self {
            fills: true,
            ..Self::sized(Vec2::new(0.0, line))
        }
    }

    /// [`Content::unknown`] after its first pass, shown in `frame`, where it
    /// took `size` and was `offered` a width. What fills that or got less
    /// than it asked for hides its need, and so does text that wraps to more
    /// than its row has room for (`too_high`); where its column `grows`, it
    /// is to be measured.
    pub(super) fn first_shown(
        size: Vec2,
        offered: f32,
        notes: CellNotes,
        painted: Option<Painted>,
        grows: bool,
        too_high: bool,
        frame: u64,
    ) -> Self {
        let fills = notes.fills || (size.x - offered).abs() <= EDGE;
        let over = size.x > offered + EDGE;
        let need = if fills && !over { 0.0 } else { size.x };
        Self {
            size: Vec2::new(need, size.y),
            fills,
            seen: Some(Seen {
                offered,
                width: size.x,
                notes,
                painted,
                doubt: false,
                before: None,
                untold: false,
            }),
            changed: (grows && (fills || notes.capped || too_high)).then_some(frame),
        }
    }

    /// The content after a shown pass of `frame`, where it took `size` and
    /// was `offered` a width in a column that `grows` or not.
    pub(super) fn shown(
        self,
        size: Vec2,
        offered: f32,
        notes: CellNotes,
        painted: Option<Painted>,
        grows: bool,
        frame: u64,
    ) -> Self {
        let last = self.seen.filter(|seen| near(seen.offered, offered));
        // The widths can still change in the passes of that frame.
        let redeclared = self.seen.and_then(|seen| {
            let before = seen.before?;
            (before.frame == frame || seen.painted.is_none()).then_some(before)
        });
        let replaced = redeclared.zip(painted).is_some_and(|(before, painted)| {
            before.compares(offered, painted) && before.painted.hash != painted.hash
        });
        let incomparable = redeclared
            .zip(painted)
            .is_some_and(|(before, painted)| !before.compares(offered, painted));
        // The columns stand since the frame that could not tell.
        let settles = self.seen.is_some_and(|seen| {
            let stands = seen.before.is_none_or(|before| before.frame != frame);
            seen.untold && stands
        });
        let before = last
            .and_then(|l| l.painted)
            .filter(|_| redeclared.is_none());
        // In view for the first time since it was measured: a change of
        // content whose width hides its need went unseen until now.
        let unseen = painted.is_some()
            && redeclared.is_none()
            && self.seen.is_some_and(|seen| seen.painted.is_none())
            && (notes.fills || notes.capped);
        let both = before.zip(painted);
        let other = both.is_some_and(|(old, new)| old.hash != new.hash);
        let stands = both.is_some_and(|(old, new)| old.is_cut_as(&new));
        // A sideways scroll brings text in and out, so a change of the
        // content in the same pass does not show. Where its width does not
        // tell it either, it is measured when the scroll stands.
        let hides = notes.fills || notes.capped || near(size.x, offered);
        let doubt = self.is_doubtful() || (grows && hides && other && !stands);
        let repainted = stands && (other || doubt);
        let painted = painted.or(before);
        let changed = last.is_some_and(|l| !near(l.width, size.x) || l.notes != notes)
            || repainted
            || unseen
            || replaced
            || settles;
        let fills = notes.fills || (self.fills && near(size.x, offered));
        // Only a measuring pass knows what a widget needs that fills its
        // room or got less than it asked for. Content that ran over before
        // follows its room: a wider one would not hold it either.
        let shrank = !fills && last.is_some_and(|l| size.x < l.width - EDGE);
        let ran_over = self.seen.is_some_and(|s| s.width > s.offered + EDGE);
        let over = size.x > offered + EDGE && !ran_over;
        let known = !notes.capped && !notes.fills && (over || shrank);
        Self {
            size: Vec2::new(if known { size.x } else { self.size.x }, size.y),
            fills,
            seen: Some(Seen {
                offered,
                width: size.x,
                notes,
                painted,
                doubt: doubt && !repainted,
                before: redeclared,
                untold: incomparable && grows && hides,
            }),
            changed: self.changed.or((changed && !known).then_some(frame)),
        }
    }
}
