//! What a table remembers of a cell's widgets, and the width it learns from
//! a pass: egui draws a widget once per pass, in the room it is offered, so
//! the width it would like to have has to be read from what it did there.

use super::TOLERANCE;
use crate::layout::{Asks, MEASURING_ROOM};
use egui::Vec2;

/// The width a cell of egui widgets that take any room counts with: they do
/// not tell their least width. Where it is too small they overflow, and
/// the column grows.
const LEAST_FILL: f32 = 96.0; // behaviour-ok: the least width of egui's own `ProgressBar`

/// How far content may end from the edge of its room and still end there:
/// egui rounds each edge to 1/32 point.
const EDGE: f32 = 0.05; // behaviour-ok: float tolerance, not a design token

/// How a cell's widgets fill the room they get (upstream's `w-full`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fill {
    /// They take their own width.
    No,
    /// They fill it, and tell in each pass what they need.
    Told,
    /// They fill it and tell so; what they need shows only in unbounded
    /// room (a container, or widgets below each other).
    Loose,
    /// They end where the room ends and do not tell why (egui's widgets).
    Silent,
}

/// What a cell's widgets measured.
#[derive(Clone, Copy, Debug)]
pub(super) struct Content {
    /// The size they need; what fills its room counts with its smallest
    /// width.
    pub(super) size: Vec2,
    fill: Fill,
    /// The difference they asked for ([`Asks::difference`]) although the
    /// cell had room: they limit themselves, as with `ui.set_max_width`,
    /// and a wider cell does not change them.
    own: f32,
    /// How far filling content ran over the room of the pass, if known, and
    /// the width it needs should that come from a widget behind the filling
    /// one: that one runs over in any room.
    over: Option<f32>,
    beside: f32,
    /// Measured in unbounded room, in the previous pass.
    fresh: bool,
}

impl Content {
    /// Content of a known `size` that does not fill its room.
    pub(super) fn sized(size: Vec2) -> Self {
        Self {
            size,
            fill: Fill::No,
            own: 0.0,
            over: None,
            beside: size.x,
            fresh: false,
        }
    }

    /// Whether the content fills the room it gets.
    pub(super) fn fills(&self) -> bool {
        self.fill != Fill::No
    }

    /// The width the content is laid out in where its cell has `room`.
    pub(super) fn width_in(&self, room: f32) -> f32 {
        if self.fills() {
            room
        } else {
            self.size.x.min(room)
        }
    }

    fn filling(self, fill: Fill, width: f32) -> Self {
        Self {
            size: Vec2::new(width, self.size.y),
            fill,
            beside: width,
            ..self
        }
    }

    /// The content that took `size` in [`MEASURING_ROOM`]; `ends` is the
    /// width of the widgets at the room's two ends, as far as known.
    pub(super) fn measured(size: Vec2, ends: f32, asks: &Asks) -> Self {
        let own = asks.difference();
        let new = Self {
            own,
            fresh: true,
            ..Self::sized(size)
        };
        let over = size.x - MEASURING_ROOM;
        if !over.is_finite() || over >= -EDGE {
            // All of the room, whatever it is.
            let over = if over.is_finite() { over.max(0.0) } else { 0.0 };
            Self {
                over: Some(over),
                own: 0.0,
                ..new.filling(Fill::Silent, ends.max(LEAST_FILL + over))
            }
        } else if asks.fills && own.abs() <= TOLERANCE {
            let fill = if asks.loose { Fill::Loose } else { Fill::Told };
            new.filling(fill, size.x)
        } else {
            new
        }
    }

    /// The content that was `self` in the previous pass and now took
    /// `size` where it was `offered` a width; `None` where only another
    /// measuring can tell what it needs.
    pub(super) fn next(&self, size: Vec2, offered: f32, asks: &Asks) -> Option<Self> {
        let new = Self::sized(size);
        let difference = asks.difference();
        let over = size.x - offered;
        if self.own.abs() > TOLERANCE && (difference - self.own).abs() <= TOLERANCE {
            return Some(Self {
                own: self.own,
                ..new
            });
        }
        if asks.loose {
            if self.fill != Fill::Loose && !self.fresh {
                return None;
            }
            let next = self.filled(Fill::Loose, size, over);
            let least = next.size.x.max(offered + difference);
            return Some(Self {
                size: Vec2::new(least, size.y),
                ..next
            });
        }
        // It ends before the room does, or took more than the room to fill.
        if over < -EDGE || (asks.fills && -difference > offered + EDGE) {
            return Some(Self {
                own: difference,
                ..new
            });
        }
        if asks.fills {
            return Some(new.filling(Fill::Told, (size.x + difference).max(0.0)));
        }
        if difference > EDGE {
            // Capped to the room: what it asked for is what it needs.
            return Some(Self::sized(Vec2::new(size.x + difference, size.y)));
        }
        if self.fill == Fill::Silent {
            return Some(self.filled(Fill::Silent, size, over));
        }
        if over <= EDGE && size.x > self.size.x + EDGE {
            // It ends at a room wider than it needed: it fills the room.
            let least = if self.fresh { self.size.x } else { LEAST_FILL };
            return Some(Self {
                over: Some(0.0),
                ..new.filling(Fill::Silent, least)
            });
        }
        Some(new)
    }

    /// Content that filled its room before and does so again, `over` wider
    /// than its room.
    fn filled(&self, fill: Fill, size: Vec2, over: f32) -> Self {
        let over = over.max(0.0);
        let again = self.over.is_some_and(|o| (over - o).abs() <= EDGE);
        let (width, beside) = if over <= EDGE {
            (self.size.x, self.size.x)
        } else if again {
            // Room does not help: a widget stands behind the filling one.
            (self.beside, self.beside)
        } else {
            let more = self.over.map_or(0.0, |o| over - o);
            (size.x, self.beside + more)
        };
        Self {
            size: Vec2::new(width, size.y),
            fill,
            own: 0.0,
            over: Some(over),
            beside,
            fresh: false,
        }
    }
}
