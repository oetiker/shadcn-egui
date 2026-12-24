//! Moves an icon's straight lines onto whole device pixels
//! ([`Metrics::icon_snap`](crate::Metrics)), as a font's hinting does.
//!
//! One map per axis moves the whole icon, so what met before still meets:
//! the centre line of every horizontal and vertical stroke goes to the
//! nearest place where the stroke, a whole number of pixels wide, fills
//! whole pixels, and everything between two such lines moves in
//! proportion. The tops and sides of large curves count as lines, so a
//! circle keeps its shape. No line moves further than half a pixel, more
//! only to stay in the icon's box.

use shadcn_egui_core::{Icon, Seg};

/// A line this close to horizontal or vertical, in icon units, is one.
const STRAIGHT: f32 = 0.02;
/// A line shorter than this, in icon units, is a part of a curve and not
/// moved for itself; one that is a sub-path of its own is a dot.
const MIN_LINE: f32 = 0.5;
/// Curves at least this round (radius of curvature in icon units) at
/// their top or side are moved onto pixels there.
const MIN_RADIUS: f32 = 2.9;
/// A curve gives way to a straight line closer than this, in pixels.
const CURVE_GAP: f32 = 1.0;
/// Two places this close, in pixels, are one.
const SAME: f32 = 1e-3;

/// The snapped stroke width for a stroke `px` pixels wide: a whole number
/// of pixels, at least one. No stroke stays none.
pub(super) fn stroke_width(px: f32) -> f32 {
    if px > 0.0 && px.is_finite() {
        px.round().max(1.0) // behaviour-ok: at least one device pixel
    } else {
        px
    }
}

/// The map of both axes for one icon at one size.
pub(super) struct Snap([Axis; 2]);

impl Snap {
    /// The map for `icon` in `size` pixels at `scale` pixels per icon
    /// unit, its strokes `stroke_px` wide before they are snapped.
    pub(super) fn new(icon: &Icon, size: [usize; 2], scale: f32, stroke_px: f32) -> Self {
        let lines = Lines::of(icon);
        let axis = |i: usize| Axis::new(&lines.0[i], size[i] as f32, scale, stroke_px);
        Self([axis(0), axis(1)])
    }

    /// Where a point of a stroke's centre line goes: the stroke stays in
    /// the icon's box if it was in it.
    pub(super) fn stroke(&self, p: [f32; 2]) -> [f32; 2] {
        [self.0[0].stroke(p[0]), self.0[1].stroke(p[1])]
    }

    /// Where a point of a fill goes.
    pub(super) fn fill(&self, p: [f32; 2]) -> [f32; 2] {
        [self.0[0].fill(p[0]), self.0[1].fill(p[1])]
    }
}

/// Per axis, the coordinates (icon units) of the lines across it: x of
/// the vertical ones, y of the horizontal ones.
#[derive(Default)]
struct Lines([AxisLines; 2]);

#[derive(Default)]
struct AxisLines {
    straight: Vec<f32>,
    curved: Vec<f32>,
}

impl Lines {
    fn of(icon: &Icon) -> Self {
        let mut lines = Self::default();
        for layer in icon.layers() {
            // The point the next piece starts at, and its sub-path's start.
            let (mut at, mut start): (Option<[f32; 2]>, _) = (None, [0.0; 2]);
            let segs: Vec<Seg> = layer.segs.collect();
            for (i, &seg) in segs.iter().enumerate() {
                match seg {
                    Seg::M(x, y) => (at, start) = (Some([x, y]), [x, y]),
                    Seg::L(x, y) => {
                        let from = at.unwrap_or([x, y]);
                        let alone = matches!(i.checked_sub(1).map(|j| segs[j]), Some(Seg::M(..)))
                            && matches!(segs.get(i + 1), None | Some(Seg::M(..)));
                        lines.line(from, [x, y], alone);
                        if at.is_none() {
                            start = [x, y];
                        }
                        at = Some([x, y]);
                    }
                    Seg::Q(x1, y1, x, y) => {
                        if let Some(a) = at {
                            // The same curve as a cubic.
                            let third = |a: f32, b: f32| a + (b - a) * 2.0 / 3.0; // behaviour-ok: degree elevation
                            let (c, e) = ([x1, y1], [x, y]);
                            let c1 = [third(a[0], c[0]), third(a[1], c[1])];
                            let c2 = [third(e[0], c[0]), third(e[1], c[1])];
                            lines.cubic([a, c1, c2, e]);
                            at = Some(e);
                        }
                    }
                    Seg::C(x1, y1, x2, y2, x, y) => {
                        if let Some(a) = at {
                            lines.cubic([a, [x1, y1], [x2, y2], [x, y]]);
                            at = Some([x, y]);
                        }
                    }
                    Seg::Z => {
                        if let Some(a) = at {
                            lines.line(a, start, false);
                            at = Some(start);
                        }
                    }
                }
            }
        }
        lines
    }

    fn line(&mut self, a: [f32; 2], b: [f32; 2], alone: bool) {
        let d = [(b[0] - a[0]).abs(), (b[1] - a[1]).abs()];
        let dot = alone && d[0].max(d[1]) <= STRAIGHT;
        for i in 0..2 {
            if dot || (d[i] <= STRAIGHT && d[1 - i] >= MIN_LINE) {
                self.0[i].straight.push((a[i] + b[i]) / 2.0);
            }
        }
    }

    /// The places where the curve runs along an axis.
    fn cubic(&mut self, p: [[f32; 2]; 4]) {
        for i in 0..2 {
            let d = |j: usize, k: usize| p[j + 1][k] - p[j][k];
            // B'(t) / 3 = a t² + b t + c on this axis.
            let (d0, d1, d2) = (d(0, i), d(1, i), d(2, i));
            let (a, b, c) = (d0 - 2.0 * d1 + d2, 2.0 * (d1 - d0), d0);
            let mut roots = Vec::new();
            if a.abs() < 1e-6 {
                roots.push(-c / b);
            } else {
                let disc = (b * b - 4.0 * a * c).max(0.0).sqrt();
                roots.extend([(-b - disc) / (2.0 * a), (-b + disc) / (2.0 * a)]);
            }
            for t in roots {
                let near = t.is_finite() && (-0.01..=1.01).contains(&t);
                if !near {
                    continue;
                }
                let t = t.clamp(0.0, 1.0); // behaviour-ok: the unit interval
                let u = 1.0 - t; // behaviour-ok: Bernstein polynomial
                let first = |k: usize| {
                    3.0 * (u * u * d(0, k) + 2.0 * u * t * d(1, k) + t * t * d(2, k))
                    // behaviour-ok: Bernstein polynomial
                };
                let second = |k: usize| 6.0 * (u * (d(1, k) - d(0, k)) + t * (d(2, k) - d(1, k))); // behaviour-ok: Bernstein polynomial
                let speed = first(1 - i).abs();
                // Along the other axis there: a true top or side.
                if first(i).abs() > 0.05 * speed || speed * speed < MIN_RADIUS * second(i).abs() {
                    continue;
                }
                let at = u * u * u * p[0][i]
                    + 3.0 * u * u * t * p[1][i] // behaviour-ok: Bernstein polynomial
                    + 3.0 * u * t * t * p[2][i] // behaviour-ok: Bernstein polynomial
                    + t * t * t * p[3][i];
                self.0[i].curved.push(at);
            }
        }
    }
}

/// The map of one axis: pixel positions before and after, ascending;
/// between two of them positions move in proportion, outside them by as
/// much as the outermost.
struct Axis {
    knots: Vec<(f32, f32)>,
    /// The box's side, and half the stroke's width before and after.
    side: f32,
    half: (f32, f32),
}

impl Axis {
    fn new(lines: &AxisLines, side: f32, scale: f32, stroke_px: f32) -> Self {
        let width = stroke_width(stroke_px);
        let half = (stroke_px / 2.0, width / 2.0);
        let mut axis = Self {
            knots: Vec::new(),
            side,
            half,
        };
        let drawn = stroke_px > 0.0 && stroke_px.is_finite() && scale.is_finite();
        if !drawn {
            return axis;
        }
        let px = |v: &Vec<f32>| -> Vec<f32> {
            let mut v: Vec<f32> = v.iter().map(|c| c * scale).collect();
            v.retain(|c| c.is_finite());
            v
        };
        let mut at = px(&lines.straight);
        let straight = at.clone();
        at.extend(
            (px(&lines.curved).into_iter())
                .filter(|c| straight.iter().all(|s| (s - c).abs() >= CURVE_GAP)),
        );
        at.sort_by(f32::total_cmp);
        axis.knots = at.into_iter().map(|p| (p, axis.target(p))).collect();
        axis.knots.dedup_by(|b, a| b.0 - a.0 < SAME);
        // A stroke that touches the box's side still touches it.
        let ends = [(half.0, half.1), (side - half.0, side - half.1)];
        if ends[0].0 < ends[1].0 {
            if axis.knots.first().is_none_or(|k| k.0 > ends[0].0 + SAME) {
                axis.knots.insert(0, ends[0]);
            }
            if axis.knots.last().is_none_or(|k| k.0 < ends[1].0 - SAME) {
                axis.knots.push(ends[1]);
            }
        }
        axis
    }

    /// The place nearest `p` where the stroke fills whole pixels. Of two
    /// equally near, the one away from the box's middle, so a symmetric
    /// icon stays symmetric; a line in the middle itself goes up or left.
    fn target(&self, p: f32) -> f32 {
        let half = self.half.1;
        // The stroke's first edge, on a whole pixel.
        let edge = p - half;
        let low = edge.floor();
        let tie = (edge - low - 0.5).abs() < SAME; // behaviour-ok: halfway between two pixels
        let up = if tie {
            p > self.side / 2.0 + SAME
        } else {
            edge - low > 0.5 // behaviour-ok: halfway between two pixels
        };
        let edge = if up { low + 1.0 } else { low };
        edge.min(self.side - 2.0 * half).max(0.0) + half
    }

    fn map(&self, p: f32) -> f32 {
        let i = self.knots.partition_point(|k| k.0 <= p);
        match (i.checked_sub(1).map(|i| self.knots[i]), self.knots.get(i)) {
            (Some(a), Some(&b)) => a.1 + (b.1 - a.1) * ((p - a.0) / (b.0 - a.0)),
            (Some(k), None) | (None, Some(&k)) => k.1 + (p - k.0),
            (None, None) => p,
        }
    }

    /// The mapped `p`, kept `after` from the box's sides if `p` was at
    /// least `before` from them.
    fn kept(&self, p: f32, (before, after): (f32, f32)) -> f32 {
        let q = self.map(p);
        if p >= before - SAME && p <= self.side - before + SAME {
            q.min(self.side - after).max(after)
        } else {
            q
        }
    }

    fn stroke(&self, p: f32) -> f32 {
        self.kept(p, self.half)
    }

    fn fill(&self, p: f32) -> f32 {
        self.kept(p, (0.0, 0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Over every icon drawn in strokes and the usual sizes: every straight line
    /// lands with its stroke on whole pixels inside the box, no line
    /// moves over half a pixel but to stay in the box, and positions keep
    /// their order.
    #[test]
    fn every_line_lands_on_pixels_in_order() {
        let sets = [
            crate::icons::lucide::ALL,
            #[cfg(feature = "icons-tabler")]
            crate::icons::tabler::ALL,
            #[cfg(feature = "icons-hugeicons")]
            crate::icons::hugeicons::ALL,
        ];
        for side in [12, 14, 15, 16, 18, 20, 24, 32, 40] {
            for icon in sets.into_iter().flatten() {
                let scale = side as f32 / icon.size;
                let lines = Lines::of(icon);
                for (i, l) in lines.0.iter().enumerate() {
                    let axis = Axis::new(l, side as f32, scale, 2.0 * scale);
                    let half = axis.half.1;
                    let what = format!("{} at {side}, axis {i}", icon.name);
                    for c in &l.straight {
                        let p = c * scale;
                        let q = axis.stroke(p);
                        let edge = q - half;
                        assert!((edge - edge.round()).abs() < 0.03, "{what}: {c} at {q}");
                        let inside = q >= half - 0.01 && q <= side as f32 - half + 0.01;
                        assert!(inside, "{what}: {c} at {q}");
                        let pushed = p < half + 0.5 || p > side as f32 - half - 0.5;
                        assert!(pushed || (q - p).abs() < 0.52, "{what}: {p} to {q}");
                    }
                    let mut last = f32::MIN;
                    for n in 0..=240 {
                        let q = axis.fill(n as f32 / 240.0 * side as f32);
                        assert!(q >= last - 1e-3, "{what}: order at {n}");
                        last = q;
                    }
                }
            }
        }
    }
}
