//! Vector icons, no image loader. Icon data is generated ahead of time by
//! `tools/icongen` (strokes as path commands, fills as pre-triangulated
//! meshes); [`paint_icon`] rasterises it on the CPU into a cached coverage
//! texture and draws that tinted, so a translucent colour applies once to
//! the whole icon.
//!
//! Lucide icons are 24x24 outlines drawn with a 2-unit round-capped stroke.
//! Round caps matter: some icons draw dots as zero-length lines, which vanish
//! without them. Every stroke is painted with the caps and joins its icon
//! gives it: round in Lucide and Tabler, and in Hugeicons also butt or
//! square ends and miter or bevel corners where the set draws them.

use super::icon_raster;
use crate::Theme;
use egui::emath::Rot2;
use egui::{pos2, Color32, Mesh, Painter, Pos2, Rect, Response, Sense, Ui, Vec2, Widget};
pub use shadcn_egui_core::{Icon, IconLayer, IconShape, IconSlots, Seg};

/// What a part's icon slot shows (`data-icon="inline-start"`,
/// `"inline-end"`): an icon, or upstream's `<Spinner>` in its place, the
/// theme's `loader` icon turning
/// ([`Spinner`](crate::components::spinner::Spinner)).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glyph {
    Icon(Icon),
    /// The theme's `loader` icon, turning; its accessible name is
    /// "Loading".
    Spinner,
}

impl From<Icon> for Glyph {
    fn from(icon: Icon) -> Self {
        Glyph::Icon(icon)
    }
}

/// Paint `icon` scaled into the square `rect`: the fill (if any) and the
/// strokes of each layer at the layer's alpha, from one coverage texture
/// tinted `color`. `stroke_width` is in icon units (Lucide's own is 2.0)
/// and scales with the icon.
///
/// The texture is rasterised once per icon, physical pixel size and stroke
/// width, and cached in the context; `rect` snaps to whole physical pixels.
/// An icon larger than 1024 physical pixels is drawn from a 1024-pixel
/// texture scaled up. A curve with no start point is skipped.
///
/// With [`Metrics::icon_snap`](crate::Metrics) in the applied theme, the
/// icon's straight lines move onto whole physical pixels.
pub fn paint_icon(painter: &Painter, rect: Rect, icon: &Icon, color: Color32, stroke_width: f32) {
    let snap = crate::theme::icon_snap(painter.ctx());
    paint(painter, rect, icon, color, stroke_width, 0.0, snap);
}

/// [`paint_icon`], turned clockwise by `angle` radians about the centre of
/// the snapped rect: rasterised at that angle, as a browser rasterises a
/// turned SVG, into a texture drawn 1:1 on the pixel grid. Only when the
/// turned box is larger than the texture limit, or the turned textures
/// are at their bounds, is the unturned texture drawn turned, sampled
/// smoothed. Its lines never move onto whole pixels, at no angle: they
/// would jump as the icon starts to turn.
pub(crate) fn paint_icon_rotated(
    painter: &Painter,
    rect: Rect,
    icon: &Icon,
    color: Color32,
    stroke_width: f32,
    angle: f32,
) {
    paint(painter, rect, icon, color, stroke_width, angle, false);
}

/// [`paint_icon`] and [`paint_icon_rotated`]: `snap` is for an icon at
/// angle 0.
fn paint(
    painter: &Painter,
    rect: Rect,
    icon: &Icon,
    color: Color32,
    stroke_width: f32,
    angle: f32,
    snap: bool,
) {
    let ppp = painter.pixels_per_point();
    let (x0, y0) = ((rect.min.x * ppp).round(), (rect.min.y * ppp).round());
    let w = (rect.width() * ppp).round().max(1.0); // behaviour-ok: at least one device pixel
    let h = (rect.height() * ppp).round().max(1.0); // behaviour-ok: at least one device pixel
    let finite = [x0, y0, w, h].iter().all(|v| v.is_finite());
    if !finite || icon.size.is_nan() || icon.size <= 0.0 {
        return;
    }
    let drawn = Rect::from_min_size(pos2(x0 / ppp, y0 / ppp), Vec2::new(w / ppp, h / ppp));
    let ctx = painter.ctx();
    let side = icon_raster::MAX_SIDE.min(ctx.input(|i| i.max_texture_side)) as f32;
    let k = (side / w.max(h)).min(1.0); // behaviour-ok: never rasterise larger than drawn
    let (tw, th) = ((w * k).round().max(1.0), (h * k).round().max(1.0)); // behaviour-ok: at least one device pixel

    // Turned, and not scaled down to the texture limit: rasterise at the angle.
    let turned = angle != 0.0; // behaviour-ok: 0 is the unturned angle
    if turned && (tw, th) == (w, h) {
        let [mx, my] = icon_raster::turned_margin(w as usize, h as usize);
        let fits = (w as usize + 2 * mx).max(h as usize + 2 * my) as f32 <= side;
        let tex = fits
            .then(|| {
                icon_raster::turned_texture(ctx, icon, w as usize, h as usize, stroke_width, angle)
            })
            .flatten();
        if let Some(tex) = tex {
            let margin = Vec2::new(mx as f32, my as f32) / ppp;
            let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)); // behaviour-ok: the whole texture (UV unit square)
            let mut mesh = Mesh::with_texture(tex.id());
            mesh.add_rect_with_uv(drawn.expand2(margin), uv, color);
            painter.add(mesh);
            return;
        }
    }
    // A bitmap drawn turned is sampled smoothed: nearest samples would
    // leave stair steps along its edges.
    // A texture drawn larger than it is has no device pixels to snap to.
    let snap = snap && !turned && (tw, th) == (w, h);
    let tex = icon_raster::texture(
        ctx,
        icon,
        tw as usize,
        th as usize,
        stroke_width,
        turned,
        snap,
    );
    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)); // behaviour-ok: the whole texture (UV unit square)
    let mut mesh = Mesh::with_texture(tex.id());
    mesh.add_rect_with_uv(drawn, uv, color);
    // At 0 the vertices stay as they are, bit for bit.
    if angle != 0.0 {
        mesh.rotate(Rot2::from_angle(angle), drawn.center());
    }
    painter.add(mesh);
}

/// An icon as a widget: `ui.add(IconView::new(&icons::MIC))`. Sized
/// `Metrics::icon`, in the `Ui`'s text colour (`currentColor`), stroked
/// `Metrics::icon_stroke`.
/// It has no accessible name; give it one with `.labelled_by(label.id)`.
pub struct IconView<'a> {
    icon: &'a Icon,
    size: Option<f32>,
    color: Option<Color32>,
    snap: Option<bool>,
}

impl<'a> IconView<'a> {
    pub fn new(icon: &'a Icon) -> Self {
        Self {
            icon,
            size: None,
            color: None,
            snap: None,
        }
    }
    pub fn size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }
    /// The colour; the `Ui`'s text colour by default.
    pub fn color(mut self, color: impl Into<Color32>) -> Self {
        self.color = Some(color.into());
        self
    }
    /// Whether the icon's horizontal and vertical lines move onto whole
    /// device pixels; `Metrics::icon_snap` by default.
    pub fn snap(mut self, snap: bool) -> Self {
        self.snap = Some(snap);
        self
    }
}

impl Widget for IconView<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let t = Theme::current(ui.ctx());
        let side = self.size.unwrap_or(t.metrics.icon);
        let (rect, resp) = crate::layout::allocate_item(ui, Vec2::splat(side), Sense::hover());
        // No label of its own (the icon's name is an id, not text a reader
        // should hear): name it with `labelled_by(label.id)`, which an own
        // label would override.
        crate::components::shared::widget_info_never_disabled(&resp, || {
            egui::WidgetInfo::new(egui::Role::Image)
        });
        if ui.is_rect_visible(rect) {
            let color = self.color.unwrap_or(ui.visuals().text_color());
            let snap = self.snap.unwrap_or(t.metrics.icon_snap);
            let stroke = t.metrics.icon_stroke;
            paint(ui.painter(), rect, self.icon, color, stroke, 0.0, snap);
        }
        resp
    }
}
