//! shadcn Switch, ported from shadcn-svelte `ui/switch/switch.svelte` at
//! `tools/stylegen/PIN`. Every value, the hit area and the disabled fade
//! included, comes from the style's `cn-switch` (track) and
//! `cn-switch-thumb` recipes. The thumb sits inside the track's 1px transparent border and
//! slides between its two positions with the thumb's `transition-transform`
//! through [`motion::transition`](crate::components::motion::transition):
//! upstream's 150 ms ease-in-out, a jump under reduced motion.

use crate::components::field::ControlSlot;
use crate::components::motion::transition;
use crate::components::shared::{
    disabled_cursor, interaction_state, line_width, on_pixels, part_painter, pressable,
    report_invalid, shift, ActivationKeys, RecipeBox,
};
use crate::style::app::{default_variant, state_size};
use crate::style::{pick, pick_len, Prop, Recipe, State, Transition};
use crate::Theme;
use egui::{vec2, Rect, Sense, Ui, Widget};

/// shadcn `data-size` of the switch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum SwitchSize {
    #[default]
    Default,
    Sm,
    /// An app size: [`SwitchSize::app`].
    #[doc(hidden)]
    App(crate::style::AppVariant<SwitchSize>),
}

state_size!(SwitchSize, SwitchVariant);

default_variant!(
    /// The switch's variant: upstream has none, so only app variants
    /// ([`SwitchVariant::app`]) differ from `Default`.
    SwitchVariant,
    /// The switch's recipes an app variant's or app size's edit changes.
    SwitchRecipes {
        /// `data-slot="switch"`: the track.
        switch,
        /// `data-slot="switch-thumb"`: the thumb.
        switch_thumb,
    }
);

/// A switch. `toggle(ui, &mut on)` is shorthand for
/// `ui.add(Switch::new(&mut on))`.
///
/// The returned response's rect is the visible track. Its click target is
/// larger (the track recipe's `hit_inset_x` and `hit_inset_y`), and the
/// accessibility node (`widget_info`) carries that larger rect. egui has no
/// switch role, so the node reports as a checkbox.
pub struct Switch<'a> {
    on: &'a mut bool,
    size: SwitchSize,
    invalid: Option<bool>,
    variant: SwitchVariant,
}

impl<'a> Switch<'a> {
    pub fn new(on: &'a mut bool) -> Self {
        Self {
            on,
            size: SwitchSize::Default,
            invalid: None,
            variant: SwitchVariant::Default,
        }
    }
    /// shadcn `size`, or an app size ([`SwitchSize::app`]).
    pub fn size(mut self, size: impl Into<SwitchSize>) -> Self {
        self.size = size.into();
        self
    }
    /// An app variant ([`SwitchVariant::app`]).
    pub fn variant(mut self, v: impl Into<SwitchVariant>) -> Self {
        self.variant = v.into();
        self
    }
    /// shadcn `aria-invalid`: destructive border and ring. Inside an
    /// invalid [`Field`](crate::components::field::Field) the switch is
    /// invalid unless this says `false`.
    pub fn invalid(mut self, yes: bool) -> Self {
        self.invalid = Some(yes);
        self
    }
}

impl Widget for Switch<'_> {
    fn ui(self, ui: &mut Ui) -> egui::Response {
        let t = Theme::current(ui.ctx());
        let v = t.resolve_pair(self.variant, self.size);
        let track = [v.part(&t.style, |s| &s.switch, |r| &r.switch)];
        let thumb = [v.part(&t.style, |s| &s.switch_thumb, |r| &r.switch_thumb)];
        let enabled = ui.is_enabled();
        let slot = ControlSlot::of(ui);
        let invalid = slot.invalid(self.invalid);
        let size_bit = v.bits().or(slot.state());
        // Geometry depends on neither the value nor interaction.
        let g = t.state(ui.ctx(), size_bit.with(State::INVALID, invalid));
        let get = |f: fn(&Recipe) -> &Prop<f32>| pick_len(&track, f, g);

        // No size: CSS's initial `auto`, the thumb inside the border.
        let border = line_width(get(|r| &r.border_width), ui.ctx().pixels_per_point()) * 2.0;
        let thumb_side = |f: fn(&Recipe) -> &Prop<f32>| pick_len(&thumb, f, g);
        let size = vec2(
            pick(&track, |r| &r.width, g).unwrap_or_else(|| thumb_side(|r| &r.width) + border),
            pick(&track, |r| &r.height, g).unwrap_or_else(|| thumb_side(|r| &r.height) + border),
        );
        let (rect, base) = crate::layout::allocate_item(ui, size, Sense::hover());
        let hit = rect.expand2(vec2(get(|r| &r.hit_inset_x), get(|r| &r.hit_inset_y)));
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let mut resp = crate::components::shared::hit_area(ui, hit, base.id.with("hit"), sense);
        pressable(&mut resp, ActivationKeys::EnterAndSpace);
        if enabled && (resp.clicked() || slot.pressed) {
            *self.on = !*self.on;
            resp.mark_changed();
        }
        let on = *self.on;
        let context = |checked: bool| {
            size_bit
                .or(if checked {
                    State::CHECKED
                } else {
                    State::UNCHECKED
                })
                .with(State::INVALID, invalid)
        };
        let st = interaction_state(&t, &resp, context(on).with(State::DISABLED, !enabled));

        if ui.is_rect_visible(rect) {
            // The thumb lies inside the border, vertically centred; its
            // translate differs per value and moves as its transition says.
            // Where the thumb goes on the pixel grid (`on_track_pixels`),
            // it starts from the border's CSS width, which the on thumb's
            // translate (`calc(100% - 2px)`) assumes as well, so both ends
            // keep the same gap; Blink's border, rounded down to device
            // pixels, would leave the on thumb's gap wider by the
            // difference, twice.
            let css_border = pick_len(&track, |r| &r.border_width, st);
            let border_w = if ui.ctx().tessellation_options(|o| o.round_rects_to_pixels) {
                css_border
            } else {
                line_width(css_border, ui.ctx().pixels_per_point())
            };
            let side = |f: fn(&Recipe) -> &Prop<f32>| pick_len(&thumb, f, st);
            let size = vec2(side(|r| &r.width), side(|r| &r.height));
            let home =
                Rect::from_min_size(rect.left_center() + vec2(border_w, -size.y / 2.0), size);
            let at = |checked: bool| {
                let s = t.state(ui.ctx(), context(checked));
                shift(
                    home,
                    pick(&thumb, |r| &r.shift_x, s),
                    pick(&thumb, |r| &r.shift_y, s),
                )
            };
            // The `translate` moves, not the screen position: a switch
            // that moves takes its thumb along.
            let target = at(on);
            let x = transition(
                ui.ctx(),
                base.id.with("thumb-x"),
                target.left() - home.left(),
                &thumb,
                Transition::TRANSFORM,
                st,
            );
            let thumb_rect = on_track_pixels(
                ui.ctx(),
                rect,
                Rect::from_min_size(egui::pos2(home.left() + x, target.top()), size),
            );
            let thumb_box = RecipeBox::resolve(ui.ctx(), &t, &thumb, st);
            let thumb_painter =
                part_painter(ui, base.id.with("thumb"), &[&thumb[..], &track[..]], st);
            // The track under the thumb is hidden, as in the root's faded
            // group.
            let track_painter = part_painter(ui, base.id, &[&track[..]], st);
            let track_shapes = RecipeBox::resolve(ui.ctx(), &t, &track, st)
                .transitioned(ui.ctx(), base.id, &track, st)
                .shapes_at(ui.ctx(), rect, track_painter.opacity());
            track_painter.extend(thumb_box.hiding(
                ui.ctx(),
                thumb_rect,
                thumb_painter.opacity(),
                track_shapes,
            ));
            thumb_box.paint(&thumb_painter, thumb_rect);
        }
        // bits' switch root: `role="switch"` with `aria-checked`; egui
        // reports `selected` as the checked state. No label of its own: name
        // it with `labelled_by(label.id)`, which an own label, even an empty
        // one, would override.
        resp.widget_info(|| egui::WidgetInfo {
            enabled,
            selected: Some(on),
            ..egui::WidgetInfo::new(egui::Role::Switch)
        });
        // `data-disabled:cursor-not-allowed`, on the hit area as on its
        // `::after`.
        disabled_cursor(&resp, !enabled);
        report_invalid(&resp, invalid);
        slot.done(ui, &resp, st, enabled, true);
        resp.rect = rect;
        resp
    }
}

/// `thumb` on the device pixel grid of `track` as egui fills the track
/// (`round_rects_to_pixels`), so the gaps between thumb and track are
/// whole pixels, the same at either end. The thumb keeps one size in
/// pixels and its edge nearer to the track's edge keeps its rounded
/// distance from that edge: the off thumb's left gap and the on thumb's
/// right gap round alike. Across, the thumb is centred in the filled
/// track's pixels, plus any laid-out offset from the centre (an app's
/// `shift_y`), so its top and bottom gaps differ by one pixel at most
/// (#58): where the centre falls between two pixels, the thumb takes the
/// one its laid-out top rounds to, as Blink snaps it. Rounding its gap
/// from the track's top instead adds egui's rounding of the track's
/// edges to the bottom gap.
fn on_track_pixels(ctx: &egui::Context, track: Rect, thumb: Rect) -> Rect {
    if !ctx.tessellation_options(|o| o.round_rects_to_pixels) {
        return thumb;
    }
    let ppp = ctx.pixels_per_point();
    let filled = on_pixels(ctx, track);
    let snap = |v: f32| (v * ppp).round() / ppp;
    let size = vec2(snap(thumb.width()), snap(thumb.height()));
    // The gaps of the laid-out thumb, rounded, from the filled track's
    // edges.
    let (left, right) = (thumb.left() - track.left(), track.right() - thumb.right());
    let x = if left <= right {
        filled.left() + snap(left)
    } else {
        filled.right() - snap(right) - size.x
    };
    // Across, in pixels below the filled track's top: the thumb's own
    // rounded top, kept within the pixel around its centred place. The
    // offset from centre is cut to a thousandth of a pixel, so float
    // noise in a centred thumb does not widen that pixel to two.
    let free = ((filled.height() - size.y) * ppp).round();
    let off = (thumb.center().y - track.center().y) * ppp;
    let off = (off * 1000.0).round() / 1000.0; // behaviour-ok: float noise cut, not a style value
    let centred = free / 2.0 + off;
    let top = ((thumb.top() - filled.top()) * ppp)
        .round()
        .clamp(centred.floor(), centred.ceil());
    let y = filled.top() + top / ppp;
    Rect::from_min_size(egui::pos2(x, y), size)
}

/// Shorthand for `ui.add(Switch::new(on))`.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> egui::Response {
    ui.add(Switch::new(on))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{AppVariant, Paint, Role};

    const DANGER: AppVariant<SwitchVariant> = SwitchVariant::app("danger");
    const WIDE: AppVariant<SwitchSize> = SwitchSize::app("wide");

    fn danger(r: &mut SwitchRecipes, _: crate::StyleName) {
        r.switch_thumb.bg.set(Paint::Role(Role::Destructive, 1.0));
    }
    fn wide(r: &mut SwitchRecipes, _: crate::StyleName) {
        r.switch.width.set(60.0);
    }

    /// An app variant's and an app size's edits get `SwitchRecipes`; named
    /// together, both hold, and the app size keeps its base's bits.
    #[test]
    fn edit_compiles_and_variant_and_size_combine() {
        let t = Theme::vega()
            .variant(DANGER, SwitchVariant::Default, danger)
            .size(WIDE, SwitchSize::Sm, wide);
        let v = t.resolve_pair(SwitchVariant::from(DANGER), SwitchSize::from(WIDE));
        assert_eq!(v.bits(), State::SIZE_SM);
        let thumb = v.part(&t.style, |s| &s.switch_thumb, |r| &r.switch_thumb);
        assert_eq!(
            thumb.bg.get(State::NONE),
            Some(Paint::Role(Role::Destructive, 1.0))
        );
        // The width is drawn under the base's bits, where `sm`'s own rule
        // gave it before the edit.
        let track = v.part(&t.style, |s| &s.switch, |r| &r.switch);
        assert_eq!(track.width.get(v.bits()), Some(60.0));
        let only_size = t.resolve_pair(SwitchVariant::Default, SwitchSize::from(WIDE));
        let thumb = only_size.part(&t.style, |s| &s.switch_thumb, |r| &r.switch_thumb);
        assert_eq!(
            thumb.bg.get(only_size.bits()),
            t.style.switch_thumb.bg.get(State::SIZE_SM)
        );
        let track = only_size.part(&t.style, |s| &s.switch, |r| &r.switch);
        assert_eq!(track.width.get(only_size.bits()), Some(60.0));
        // The parts it does not edit draw as `sm` does.
        assert_eq!(
            track.height.get(only_size.bits()),
            t.style.switch.height.get(State::SIZE_SM)
        );
    }
}
