//! The transition helper (rules 7, D-88): upstream's timing, reduced motion,
//! and repaints only while a value moves.

use shadcn_egui::components::motion::transition;
use shadcn_egui::style::{Easing, Prop, Recipe, State, Style, Transition};

const PROPERTY: Transition = Transition::OTHER;

/// One pass at `time` seconds: the helper's value for `target` under
/// `layers`, and whether the pass ends with a repaint request (egui adds
/// one trailing repaint after the pass that last asked).
fn pass(ctx: &egui::Context, time: f64, target: f32, layers: &[&Recipe]) -> (f32, bool) {
    let mut value = f32::NAN;
    let mut out = ctx.run_ui(
        egui::RawInput {
            time: Some(time),
            ..Default::default()
        },
        |ui| {
            value = transition(
                ui.ctx(),
                egui::Id::unique("motion-test"),
                target,
                layers,
                PROPERTY,
                State::NONE,
            );
        },
    );
    out.textures_delta.clear();
    let repaint =
        out.viewport_output[&egui::ViewportId::ROOT].repaint_delay == std::time::Duration::ZERO;
    (value, repaint)
}

/// A context past egui's own start-up repaints.
fn fresh() -> egui::Context {
    let ctx = egui::Context::default();
    for time in [0.0, 0.1, 0.2] {
        ctx.run_ui(
            egui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |_| {},
        )
        .drop_without_applying_deltas();
    }
    ctx
}

fn timed(duration: Option<f32>, easing: Option<Easing>) -> Recipe {
    Recipe {
        transition: Prop::fixed(Transition::ALL),
        duration: Prop {
            base: duration,
            ..Prop::default()
        },
        easing: Prop {
            base: easing,
            ..Prop::default()
        },
        ..Recipe::default()
    }
}

/// CSS's `cubic-bezier(x1, y1, x2, y2)` at `t`, solved independently of
/// the crate with Newton steps in f64.
fn reference_bezier(x1: f64, y1: f64, x2: f64, y2: f64, t: f64) -> f64 {
    let b = |a: f64, c: f64, s: f64| {
        3.0 * (1.0 - s).powi(2) * s * a + 3.0 * (1.0 - s) * s * s * c + s.powi(3)
    };
    let db = |a: f64, c: f64, s: f64| {
        3.0 * (1.0 - s).powi(2) * a + 6.0 * (1.0 - s) * s * (c - a) + 3.0 * s * s * (1.0 - c)
    };
    let mut s = t;
    for _ in 0..50 {
        s -= (b(x1, x2, s) - t) / db(x1, x2, s);
    }
    b(y1, y2, s)
}

#[test]
fn value_reaches_its_target_after_the_duration() {
    let ctx = fresh();
    let r = timed(Some(0.2), None);
    assert_eq!(pass(&ctx, 1.0, 0.0, &[&r]).0, 0.0);
    let (start, moving) = pass(&ctx, 2.0, 100.0, &[&r]);
    assert_eq!(start, 0.0, "the change pass shows the start value");
    assert!(moving);
    let (half, moving) = pass(&ctx, 2.1, 100.0, &[&r]);
    assert!(half > 0.0 && half < 100.0, "{half}");
    assert!(moving);
    assert_eq!(pass(&ctx, 2.2, 100.0, &[&r]).0, 100.0);
    // egui repaints once more after the last request; then no more.
    assert_eq!(pass(&ctx, 2.3, 100.0, &[&r]), (100.0, false));
}

#[test]
fn midpoint_follows_the_easing_curve() {
    let curves = [
        (None, (0.4, 0.0, 0.2, 1.0)), // Tailwind's default timing function
        (Some(Easing::InOut), (0.4, 0.0, 0.2, 1.0)),
        (Some(Easing::In), (0.4, 0.0, 1.0, 1.0)),
        (Some(Easing::Out), (0.0, 0.0, 0.2, 1.0)),
        (Some(Easing::Linear), (0.0, 0.0, 1.0, 1.0)),
    ];
    for (easing, (x1, y1, x2, y2)) in curves {
        for t in [0.25, 0.5, 0.75] {
            let ctx = fresh();
            let r = timed(None, easing);
            pass(&ctx, 1.0, 0.0, &[&r]);
            pass(&ctx, 2.0, 1.0, &[&r]);
            // Tailwind's default duration: 150 ms.
            let (v, _) = pass(&ctx, 2.0 + 0.15 * t, 1.0, &[&r]);
            let want = reference_bezier(x1, y1, x2, y2, t) as f32;
            assert!((v - want).abs() < 1e-3, "{easing:?} at {t}: {v} != {want}");
        }
    }
}

#[test]
fn reduced_motion_jumps_without_a_repaint() {
    let ctx = fresh();
    ctx.global_style_mut(|s| s.animation_time = 0.0);
    let r = timed(Some(0.2), None);
    pass(&ctx, 1.0, 0.0, &[&r]);
    assert_eq!(pass(&ctx, 2.0, 100.0, &[&r]), (100.0, false));
}

#[test]
fn a_property_the_transition_does_not_name_jumps() {
    let ctx = fresh();
    let r = Recipe {
        transition: Prop::fixed(Transition::COLORS),
        ..Recipe::default()
    };
    pass(&ctx, 1.0, 0.0, &[&r]);
    assert_eq!(pass(&ctx, 2.0, 100.0, &[&r]), (100.0, false));
    // No transition at all jumps too.
    pass(&ctx, 3.0, 50.0, &[]);
    assert_eq!(pass(&ctx, 4.0, 50.0, &[]), (50.0, false));
}

#[test]
fn a_settled_value_asks_for_no_repaint() {
    let ctx = fresh();
    let r = timed(None, None);
    assert_eq!(pass(&ctx, 1.0, 40.0, &[&r]), (40.0, false));
    assert_eq!(pass(&ctx, 2.0, 40.0, &[&r]), (40.0, false));
}

#[test]
fn a_reversed_transition_takes_only_the_way_covered() {
    // CSS Transitions 1: going back to the start value mid-way shortens the
    // new transition by the eased progress of the running one.
    let ctx = fresh();
    let r = timed(Some(0.2), Some(Easing::Linear));
    pass(&ctx, 1.0, 0.0, &[&r]);
    pass(&ctx, 2.0, 100.0, &[&r]);
    let (at, _) = pass(&ctx, 2.05, 0.0, &[&r]);
    assert!((at - 25.0).abs() < 1e-3, "{at}");
    // A quarter of the way covered: the way back takes 50 ms, not 200.
    assert!(pass(&ctx, 2.07, 0.0, &[&r]).1);
    assert_eq!(pass(&ctx, 2.11, 0.0, &[&r]).0, 0.0);
    assert_eq!(pass(&ctx, 2.2, 0.0, &[&r]), (0.0, false));
}

/// One pass at `time` that does not show the widget.
fn skip(ctx: &egui::Context, time: f64) {
    ctx.run_ui(
        egui::RawInput {
            time: Some(time),
            ..Default::default()
        },
        |_| {},
    )
    .drop_without_applying_deltas();
}

#[test]
fn a_change_while_not_shown_runs_on_wall_time() {
    // CSS runs a transition whether the element paints or not: a widget
    // skipped for longer than the duration shows its new target at once.
    let ctx = fresh();
    let r = timed(Some(0.2), Some(Easing::Linear));
    pass(&ctx, 1.0, 0.0, &[&r]);
    for time in [1.1, 1.2, 1.3] {
        skip(&ctx, time);
    }
    assert_eq!(pass(&ctx, 1.4, 100.0, &[&r]), (100.0, false));
    // Skipped for half the duration, it is half way.
    skip(&ctx, 1.45);
    let (half, moving) = pass(&ctx, 1.5, 0.0, &[&r]);
    assert!((half - 50.0).abs() < 1e-3, "{half}");
    assert!(moving);
}

#[test]
fn every_style_times_the_progress_indicator() {
    // `transition-all` on the indicator, no duration or easing: Tailwind's
    // 150 ms along its default curve.
    for style in [
        Style::vega(),
        Style::nova(),
        Style::maia(),
        Style::lyra(),
        Style::mira(),
        Style::luma(),
        Style::rhea(),
    ] {
        let ind = &*style.progress_indicator;
        let ctx = fresh();
        pass(&ctx, 1.0, 0.0, &[ind]);
        pass(&ctx, 2.0, 1.0, &[ind]);
        let (v, moving) = pass(&ctx, 2.075, 1.0, &[ind]);
        let want = reference_bezier(0.4, 0.0, 0.2, 1.0, 0.5) as f32;
        assert!((v - want).abs() < 1e-3, "{}: {v} != {want}", style.name);
        assert!(moving);
        assert_eq!(pass(&ctx, 2.15, 1.0, &[ind]).0, 1.0, "{}", style.name);
        assert_eq!(pass(&ctx, 2.3, 1.0, &[ind]), (1.0, false), "{}", style.name);
    }
}

/// One pass of a vega switch showing `on` at `time`, `reduced` setting
/// `animation_time` to 0: the left edge of the last filled rect (the
/// thumb), and whether the pass ends with a repaint request.
fn switch_pass(ctx: &egui::Context, time: f64, on: bool, reduced: bool) -> (f32, bool) {
    let mut out = ctx.run_ui(
        egui::RawInput {
            time: Some(time),
            ..Default::default()
        },
        |ui| {
            shadcn_egui::Theme::vega().apply(ui.ctx());
            if reduced {
                ui.ctx().all_styles_mut(|s| s.animation_time = 0.0);
            }
            let mut on = on;
            ui.add(shadcn_egui::components::switch::Switch::new(&mut on));
        },
    );
    out.textures_delta.clear();
    let left = out
        .shapes
        .iter()
        .rev()
        .find_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.fill.a() > 0 => Some(r.rect.left()),
            _ => None,
        })
        .expect("the thumb");
    let repaint =
        out.viewport_output[&egui::ViewportId::ROOT].repaint_delay == std::time::Duration::ZERO;
    (left, repaint)
}

#[test]
fn switch_thumb_moves_with_upstreams_timing() {
    // The thumb's `transition-transform`: 150 ms on the default curve.
    let ctx = fresh();
    let (off, _) = switch_pass(&ctx, 1.0, false, false);
    switch_pass(&ctx, 1.5, false, false);
    let (start, moving) = switch_pass(&ctx, 2.0, true, false);
    assert_eq!(start, off);
    assert!(moving);
    let (mid, moving) = switch_pass(&ctx, 2.075, true, false);
    let (on, _) = switch_pass(&ctx, 2.2, true, false);
    assert!(on > off + 1.0);
    let want = off + (on - off) * reference_bezier(0.4, 0.0, 0.2, 1.0, 0.5) as f32;
    // The thumb sits on whole device pixels as it moves (#50).
    assert!((mid - want).abs() <= 0.5, "{mid} != {want}");
    assert_eq!(mid, mid.round(), "{mid} on the pixel grid");
    assert!(moving);
    // Settled: the pass after arrival asks for nothing.
    assert_eq!(switch_pass(&ctx, 2.4, true, false), (on, false));
}

#[test]
fn switch_thumb_jumps_under_reduced_motion() {
    let ctx = fresh();
    let (off, _) = switch_pass(&ctx, 1.0, false, true);
    switch_pass(&ctx, 1.5, false, true);
    let (on, moving) = switch_pass(&ctx, 2.0, true, true);
    assert!(on > off + 1.0);
    assert!(!moving);
}

/// One pass of a vega default button at `time`, the pointer moving to
/// `pointer` if given, in the central panel or in an `Area`: the button's rect, its
/// fill (transparent when unpainted), and whether the pass ends with a repaint request.
fn button_pass(
    ctx: &egui::Context,
    time: f64,
    pointer: Option<egui::Pos2>,
    reduced: bool,
    in_area: bool,
) -> (egui::Rect, egui::Color32, bool) {
    let mut rect = egui::Rect::NOTHING;
    let mut out = ctx.run_ui(
        egui::RawInput {
            time: Some(time),
            events: pointer.map(egui::Event::PointerMoved).into_iter().collect(),
            ..Default::default()
        },
        |ui| {
            shadcn_egui::Theme::vega().apply(ui.ctx());
            if reduced {
                ui.ctx().all_styles_mut(|s| s.animation_time = 0.0);
            }
            let add = |ui: &mut egui::Ui| {
                ui.add(shadcn_egui::components::button::Button::new("Save"))
                    .rect
            };
            rect = if in_area {
                egui::Area::new(egui::Id::unique("area"))
                    .fixed_pos(egui::pos2(40.0, 40.0))
                    .fade_in(false)
                    .show(ui.ctx(), add)
                    .inner
            } else {
                add(ui)
            };
        },
    );
    out.textures_delta.clear();
    let fill = out
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            // The fill sits inside the border (`bg-clip-padding`).
            egui::Shape::Rect(r) if rect.contains_rect(r.rect) && r.fill.a() > 0 => Some(r.fill),
            _ => None,
        })
        // None on an `Area`'s sizing pass.
        .unwrap_or(egui::Color32::TRANSPARENT);
    let repaint =
        out.viewport_output[&egui::ViewportId::ROOT].repaint_delay == std::time::Duration::ZERO;
    (rect, fill, repaint)
}

fn near(a: egui::Color32, b: egui::Color32) -> bool {
    a.to_array()
        .iter()
        .zip(b.to_array())
        .all(|(x, y)| x.abs_diff(y) <= 1)
}

#[test]
fn button_background_fades_on_hover() {
    // `transition-all`, no duration or easing: 150 ms on the default
    // curve, the colours mixed in OKLab. Screen and Area alike.
    for in_area in [false, true] {
        let ctx = fresh();
        // An `Area` paints nothing on its first, sizing pass.
        button_pass(&ctx, 0.5, None, false, in_area);
        let away = Some(egui::pos2(-50.0, -50.0));
        let (rect, idle, _) = button_pass(&ctx, 1.0, away, false, in_area);
        button_pass(&ctx, 1.5, None, false, in_area);
        let (_, start, moving) = button_pass(&ctx, 2.0, Some(rect.center()), false, in_area);
        assert_eq!(start, idle);
        assert!(moving);
        let (_, mid, _) = button_pass(&ctx, 2.075, None, false, in_area);
        let (_, hover, _) = button_pass(&ctx, 2.2, None, false, in_area);
        assert_ne!(hover, idle);
        let eased = reference_bezier(0.4, 0.0, 0.2, 1.0, 0.5) as f32;
        let want = shadcn_egui::color::mix_oklab(idle, hover, eased);
        assert!(near(mid, want), "area {in_area}: {mid:?} != {want:?}");
        // Settled: the pass after arrival asks for nothing.
        let (_, settled, moving) = button_pass(&ctx, 2.4, None, false, in_area);
        assert_eq!((settled, moving), (hover, false));
    }
}

/// egui paints on demand: a widget in view fades also after a long time
/// without a frame.
#[test]
fn button_background_fades_after_an_idle_minute() {
    for idle in [5.0, 60.0, 3600.0] {
        let ctx = fresh();
        button_pass(&ctx, 0.5, None, false, false);
        let away = Some(egui::pos2(-50.0, -50.0));
        let (rect, rest, _) = button_pass(&ctx, 1.0, away, false, false);
        let t = 1.0 + idle;
        let (_, start, moving) = button_pass(&ctx, t, Some(rect.center()), false, false);
        assert_eq!((start, moving), (rest, true), "after {idle} s");
        let (_, mid, _) = button_pass(&ctx, t + 0.075, None, false, false);
        let (_, hover, _) = button_pass(&ctx, t + 0.2, None, false, false);
        assert_ne!(hover, rest);
        assert!(mid != rest && mid != hover, "after {idle} s: {mid:?}");
    }
}

#[test]
fn button_background_jumps_under_reduced_motion() {
    let ctx = fresh();
    // The theme's fonts reach the atlas on the second pass.
    button_pass(&ctx, 0.5, Some(egui::pos2(-50.0, -50.0)), true, false);
    let (rect, idle, _) = button_pass(&ctx, 1.0, None, true, false);
    let (_, hover, _) = button_pass(&ctx, 2.0, Some(rect.center()), true, false);
    assert_ne!(hover, idle);
    // The pointer's move repaints, and egui adds one trailing repaint;
    // nothing moves after that.
    button_pass(&ctx, 2.01, None, true, false);
    assert_eq!(
        button_pass(&ctx, 2.02, None, true, false),
        (rect, hover, false)
    );
}

#[test]
fn a_colour_the_transition_does_not_name_jumps() {
    use shadcn_egui::components::shared::RecipeBox;
    use shadcn_egui::style::{Paint, Role};
    // `transition-[color,box-shadow]` (vega's input): the background is
    // not named and jumps; under `transition-colors` it fades.
    for (transition, fades) in [
        (Transition::COLOR.or(Transition::SHADOW), false),
        (Transition::COLORS, true),
    ] {
        let part = |role| Recipe {
            bg: Prop::fixed(Paint::Role(role, 1.0)),
            transition: Prop::fixed(transition),
            ..Recipe::default()
        };
        let (from, to) = (part(Role::Muted), part(Role::Primary));
        let theme = shadcn_egui::Theme::vega();
        let ctx = fresh();
        let fill = |time: f64, r: &Recipe| {
            let mut fill = None;
            ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    fill = RecipeBox::resolve(ui.ctx(), &theme, &[r], State::NONE)
                        .transitioned(ui.ctx(), egui::Id::unique("box"), &[r], State::NONE)
                        .fill();
                },
            )
            .drop_without_applying_deltas();
            fill.expect("a fill")
        };
        let idle = fill(1.0, &from);
        let start = fill(2.0, &to);
        let mid = fill(2.075, &to);
        let target = fill(3.0, &to);
        assert_ne!(target, idle);
        if fades {
            assert_eq!(start, idle);
            assert!(mid != idle && mid != target, "{mid:?}");
        } else {
            assert_eq!((start, mid), (target, target));
            assert_eq!(mid, target);
        }
    }
}

/// A fill at a role's alpha (`bg-destructive/50`) fades from the theme's
/// colour at that alpha, unclipped, as Chrome does: Chrome 156 shows
/// `oklab(0.252 0.0275 0.0142 / 0.888)`, drawn [48, 28, 26], at 75 of
/// 150 ms from `bg-destructive/50` to `bg-primary` (light neutral).
#[test]
fn an_alpha_scaled_fill_fades_from_its_theme_colour() {
    use shadcn_egui::components::shared::RecipeBox;
    use shadcn_egui::style::{Paint, Role};
    let part = |paint| Recipe {
        bg: Prop::fixed(paint),
        transition: Prop::fixed(Transition::COLORS),
        ..Recipe::default()
    };
    let from = part(Paint::Role(Role::Destructive, 0.5));
    let to = part(Paint::Role(Role::Primary, 1.0));
    // The light palette, in the theme's own mode.
    let mut theme = shadcn_egui::Theme::vega();
    theme.dark = theme.light;
    let ctx = fresh();
    let fill = |time: f64, r: &Recipe| {
        let mut fill = None;
        ctx.run_ui(
            egui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ui| {
                fill = RecipeBox::resolve(ui.ctx(), &theme, &[r], State::NONE)
                    .transitioned(ui.ctx(), egui::Id::unique("box"), &[r], State::NONE)
                    .fill();
            },
        )
        .drop_without_applying_deltas();
        fill.expect("a fill")
    };
    fill(1.0, &from);
    fill(2.0, &to);
    let mid = fill(2.075, &to).to_array();
    let alpha = 0.887_781;
    let chrome = [48.0 * alpha, 28.0 * alpha, 26.0 * alpha, 255.0 * alpha];
    for (got, want) in mid.into_iter().zip(chrome) {
        assert!((f32::from(got) - want).abs() <= 1.0, "{mid:?} {chrome:?}");
    }
}

/// A recipe whose `prop` changes under `FOCUS_VISIBLE`, timed by `t`.
fn focus_recipe(t: Transition) -> Recipe {
    use shadcn_egui::style::{Paint, Role, Rule, ShadowLevel, When};
    let when = When::new(State::FOCUS_VISIBLE, State::NONE);
    let mut r = Recipe {
        transition: Prop::fixed(t),
        ..Recipe::default()
    };
    r.outline_width.rules.push(Rule {
        when,
        rank: 1,
        value: 2.0,
    });
    r.outline_color.rules.push(Rule {
        when,
        rank: 1,
        value: Paint::Role(Role::Ring, 1.0),
    });
    r.shadow.rules.push(Rule {
        when,
        rank: 1,
        value: ShadowLevel::Md,
    });
    r
}

/// The shapes of `r`'s box on one pass at `time` under `s`, through
/// `RecipeBox::transitioned`.
fn box_pass(ctx: &egui::Context, time: f64, r: &Recipe, s: State) -> Vec<egui::Shape> {
    use shadcn_egui::components::shared::RecipeBox;
    let theme = shadcn_egui::Theme::vega();
    let rect = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(40.0, 20.0));
    let mut shapes = Vec::new();
    let mut out = ctx.run_ui(
        egui::RawInput {
            time: Some(time),
            ..Default::default()
        },
        |ui| {
            shapes = RecipeBox::resolve(ui.ctx(), &theme, &[r], s)
                .transitioned(ui.ctx(), egui::Id::unique("box"), &[r], s)
                .shapes(ui.ctx(), rect);
        },
    );
    // Keep the images the pass uploads, for `shadow_alpha`.
    ctx.data_mut(|d| {
        let uploads = d.get_temp_mut_or_default::<Uploads>(egui::Id::unique("uploads"));
        for (id, deltas) in std::mem::take(&mut out.textures_delta.set) {
            for delta in deltas {
                let egui::ImageData::Color(image) = delta.image;
                if delta.pos.is_none() {
                    uploads.insert(id, image);
                }
            }
        }
        out.textures_delta.clear();
    });
    shapes
}

/// The whole images the passes of a context uploaded, by texture.
type Uploads = std::collections::HashMap<egui::TextureId, std::sync::Arc<egui::ColorImage>>;

/// The outline's width among `shapes`: the only stroked rect.
fn outline_width(shapes: &[egui::Shape]) -> f32 {
    shapes
        .iter()
        .find_map(|s| match s {
            egui::Shape::Rect(r) if r.stroke.width > 0.0 => Some(r.stroke.width),
            _ => None,
        })
        .unwrap_or(0.0)
}

/// The darkest alpha the shadow among `shapes` paints: its texture's
/// strongest texel times the fade of its quads.
fn shadow_alpha(ctx: &egui::Context, shapes: &[egui::Shape]) -> u8 {
    let uploads = ctx.data(|d| {
        d.get_temp::<Uploads>(egui::Id::unique("uploads"))
            .unwrap_or_default()
    });
    fn meshes<'a>(s: &'a egui::Shape, out: &mut Vec<&'a egui::Mesh>) {
        match s {
            egui::Shape::Mesh(m) => out.push(m),
            egui::Shape::Vec(v) => v.iter().for_each(|s| meshes(s, out)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    shapes.iter().for_each(|s| meshes(s, &mut found));
    found
        .into_iter()
        .filter_map(|m| {
            let texel = uploads
                .get(&m.texture_id)?
                .pixels()
                .iter()
                .map(|p| p.a())
                .max()?;
            let fade = m.vertices.iter().map(|v| v.color.a()).max()?;
            Some((u16::from(texel) * u16::from(fade) / 255) as u8)
        })
        .max()
        .unwrap_or(0)
}

#[test]
fn outline_width_moves_under_transition_all_only() {
    let ctx = fresh();
    let r = focus_recipe(Transition::ALL);
    box_pass(&ctx, 1.0, &r, State::NONE);
    assert_eq!(
        outline_width(&box_pass(&ctx, 2.0, &r, State::FOCUS_VISIBLE)),
        0.0
    );
    let half = outline_width(&box_pass(&ctx, 2.075, &r, State::FOCUS_VISIBLE));
    let want = 2.0 * reference_bezier(0.4, 0.0, 0.2, 1.0, 0.5) as f32;
    assert!((half - want).abs() < 1e-3, "{half} != {want}");
    assert_eq!(
        outline_width(&box_pass(&ctx, 2.2, &r, State::FOCUS_VISIBLE)),
        2.0
    );
    // `transition-colors` does not name `outline-width`: it jumps.
    let ctx = fresh();
    let r = focus_recipe(Transition::COLORS);
    box_pass(&ctx, 1.0, &r, State::NONE);
    assert_eq!(
        outline_width(&box_pass(&ctx, 2.0, &r, State::FOCUS_VISIBLE)),
        2.0
    );
}

#[test]
fn shadow_elevation_fades_where_box_shadow_is_named() {
    let ctx = fresh();
    let r = focus_recipe(Transition::COLOR.or(Transition::SHADOW));
    box_pass(&ctx, 1.0, &r, State::NONE);
    let full = {
        let ctx = fresh();
        shadow_alpha(&ctx, &box_pass(&ctx, 1.0, &r, State::FOCUS_VISIBLE))
    };
    assert!(full > 0);
    assert_eq!(
        shadow_alpha(&ctx, &box_pass(&ctx, 2.0, &r, State::FOCUS_VISIBLE)),
        0
    );
    let half = shadow_alpha(&ctx, &box_pass(&ctx, 2.075, &r, State::FOCUS_VISIBLE));
    assert!(half > 0 && half < full, "{half} of {full}");
    assert_eq!(
        shadow_alpha(&ctx, &box_pass(&ctx, 2.2, &r, State::FOCUS_VISIBLE)),
        full
    );
    // `transition-colors` does not name `box-shadow`: it jumps.
    let ctx = fresh();
    let r = focus_recipe(Transition::COLORS);
    box_pass(&ctx, 1.0, &r, State::NONE);
    assert_eq!(
        shadow_alpha(&ctx, &box_pass(&ctx, 2.0, &r, State::FOCUS_VISIBLE)),
        full
    );
}

#[test]
fn disabled_opacity_fades_where_opacity_is_named() {
    use shadcn_egui::components::shared::part_opacity;
    use shadcn_egui::style::{Rule, When};
    let fade = |t: Transition| {
        let mut r = Recipe {
            transition: Prop::fixed(t),
            ..Recipe::default()
        };
        r.opacity.rules.push(Rule {
            when: When::new(State::DISABLED, State::NONE),
            rank: 1,
            value: 0.5,
        });
        r
    };
    let at = |ctx: &egui::Context, time: f64, r: &Recipe, s: State| {
        let mut o = f32::NAN;
        ctx.run_ui(
            egui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ui| o = part_opacity(ui, egui::Id::unique("part"), &[&[r]], s),
        )
        .drop_without_applying_deltas();
        o
    };
    let ctx = fresh();
    let r = fade(Transition::ALL);
    assert_eq!(at(&ctx, 1.0, &r, State::NONE), 1.0);
    assert_eq!(at(&ctx, 2.0, &r, State::DISABLED), 1.0);
    // Tailwind's 150 ms along its default curve, at 75 ms.
    let half = at(&ctx, 2.075, &r, State::DISABLED);
    let want = 1.0 - 0.5 * reference_bezier(0.4, 0.0, 0.2, 1.0, 0.5) as f32;
    assert!((half - want).abs() < 1e-3, "{half} != {want}");
    assert_eq!(at(&ctx, 2.2, &r, State::DISABLED), 0.5);
    // `transition-colors` does not name `opacity`: it jumps.
    let ctx = fresh();
    let r = fade(Transition::COLORS);
    at(&ctx, 1.0, &r, State::NONE);
    assert_eq!(at(&ctx, 2.0, &r, State::DISABLED), 0.5);
}

/// One pass of a vega switch showing `on` at `time`, `shift` px from the
/// left: the thumb's left edge minus the track's, and whether the pass
/// ends with a repaint request.
fn moved_switch_pass(ctx: &egui::Context, time: f64, on: bool, shift: f32) -> (f32, bool) {
    let mut out = ctx.run_ui(
        egui::RawInput {
            time: Some(time),
            ..Default::default()
        },
        |ui| {
            shadcn_egui::Theme::vega().apply(ui.ctx());
            ui.horizontal(|ui| {
                ui.add_space(shift);
                let mut on = on;
                ui.add(shadcn_egui::components::switch::Switch::new(&mut on));
            });
        },
    );
    out.textures_delta.clear();
    let lefts: Vec<f32> = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.fill.a() > 0 => Some(r.rect.left()),
            _ => None,
        })
        .collect();
    let repaint =
        out.viewport_output[&egui::ViewportId::ROOT].repaint_delay == std::time::Duration::ZERO;
    (lefts[lefts.len() - 1] - lefts[0], repaint)
}

#[test]
fn switch_thumb_stays_in_its_track_when_the_switch_moves() {
    // The thumb's `translate` is relative to the switch: moving the
    // switch moves the thumb with it, nothing transitions.
    let ctx = fresh();
    moved_switch_pass(&ctx, 1.0, true, 0.0);
    let (home, _) = moved_switch_pass(&ctx, 1.5, true, 0.0);
    assert!(home > 1.0, "{home}");
    for time in [2.0, 2.02, 2.04] {
        assert_eq!(moved_switch_pass(&ctx, time, true, 40.0), (home, false));
    }
}

#[test]
fn a_nan_target_settles() {
    let ctx = fresh();
    let r = timed(None, None);
    pass(&ctx, 1.0, 0.0, &[&r]);
    let (v, moving) = pass(&ctx, 2.0, f32::NAN, &[&r]);
    assert!(v.is_nan() && !moving);
    let (v, moving) = pass(&ctx, 3.0, f32::NAN, &[&r]);
    assert!(v.is_nan() && !moving);
    // From a NaN there is no way to move along: the next value jumps.
    assert_eq!(pass(&ctx, 4.0, 5.0, &[&r]), (5.0, false));
}

#[test]
fn a_property_moves_where_the_transition_names_any_part_of_it() {
    use shadcn_egui::components::motion::transition_color;
    // `transition-[color,box-shadow]` names `color`: a colour asked for
    // under `Transition::COLORS` fades.
    let r = Recipe {
        transition: Prop::fixed(Transition::COLOR.or(Transition::SHADOW)),
        ..Recipe::default()
    };
    let ctx = fresh();
    let at = |time: f64, c: egui::Color32| {
        let mut out = c;
        ctx.run_ui(
            egui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ui| {
                out = transition_color(
                    ui.ctx(),
                    egui::Id::unique("c"),
                    c,
                    &[&r],
                    Transition::COLORS,
                    State::NONE,
                )
            },
        )
        .drop_without_applying_deltas();
        out
    };
    at(1.0, egui::Color32::BLACK);
    assert_eq!(at(2.0, egui::Color32::WHITE), egui::Color32::BLACK);
    let mid = at(2.075, egui::Color32::WHITE);
    assert!(mid != egui::Color32::BLACK && mid != egui::Color32::WHITE);
}

#[test]
fn sibling_labels_keep_their_own_transitions() {
    use shadcn_egui::components::label::Label;
    use shadcn_egui::style::{Rule, When};
    // A label whose style fades it when disabled, under
    // `transition-opacity`: two in one `Ui`, one disabled, each settles
    // at its own opacity.
    let mut style = (*shadcn_egui::Theme::vega().style).clone();
    style.label.transition = Prop::fixed(Transition::OPACITY);
    style.label.opacity.rules.push(Rule {
        when: When::new(State::DISABLED, State::NONE),
        rank: 1,
        value: 0.5,
    });
    let mut theme = shadcn_egui::Theme::vega();
    theme.style = std::sync::Arc::new(style);
    let ctx = fresh();
    let mut repaints = Vec::new();
    for time in [1.0, 2.0, 3.0, 4.0] {
        let mut out = ctx.run_ui(
            egui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ui| {
                theme.apply(ui.ctx());
                ui.add(Label::new("On"));
                ui.add_enabled(false, Label::new("Off"));
            },
        );
        out.textures_delta.clear();
        repaints.push(
            out.viewport_output[&egui::ViewportId::ROOT].repaint_delay == std::time::Duration::ZERO,
        );
    }
    assert!(!repaints[3], "{repaints:?}");
}

/// One pass of a button under `theme` in `mode` at `time`, the pointer
/// away: its fill, and whether the pass ends with a repaint request.
fn themed_button_pass(
    ctx: &egui::Context,
    time: f64,
    theme: &shadcn_egui::Theme,
    mode: egui::Theme,
) -> (egui::Color32, bool) {
    let mut rect = egui::Rect::NOTHING;
    let mut out = ctx.run_ui(
        egui::RawInput {
            time: Some(time),
            ..Default::default()
        },
        |ui| {
            ui.ctx().set_theme(mode);
            theme.apply(ui.ctx());
            rect = ui
                .add(shadcn_egui::components::button::Button::new("Save"))
                .rect;
        },
    );
    out.textures_delta.clear();
    let fill = out
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Rect(r) if rect.contains_rect(r.rect) && r.fill.a() > 0 => Some(r.fill),
            _ => None,
        })
        .expect("a fill");
    let repaint =
        out.viewport_output[&egui::ViewportId::ROOT].repaint_delay == std::time::Duration::ZERO;
    (fill, repaint)
}

#[test]
fn a_theme_or_mode_change_jumps() {
    // The shadcn pages turn transitions off for a theme change
    // (`disableTransitions`, `disableTransitionOnChange`).
    use egui::Theme::{Dark, Light};
    let vega = shadcn_egui::Theme::vega();
    let mut swapped = vega.clone();
    swapped.light = vega.dark;
    let settled = |theme: &shadcn_egui::Theme, mode| {
        let ctx = fresh();
        themed_button_pass(&ctx, 1.0, theme, mode);
        themed_button_pass(&ctx, 2.0, theme, mode).0
    };
    let (light, dark) = (settled(&vega, Light), settled(&vega, Dark));
    assert_ne!(light, dark);
    let ctx = fresh();
    themed_button_pass(&ctx, 1.0, &vega, Light);
    themed_button_pass(&ctx, 2.0, &vega, Light);
    // Light to dark.
    assert_eq!(themed_button_pass(&ctx, 3.0, &vega, Dark).0, dark);
    assert_eq!(themed_button_pass(&ctx, 3.05, &vega, Dark), (dark, false));
    // Back to light, then a palette change in the same mode.
    themed_button_pass(&ctx, 4.0, &vega, Light);
    themed_button_pass(&ctx, 5.0, &vega, Light);
    assert_eq!(themed_button_pass(&ctx, 6.0, &swapped, Light).0, dark);
    assert_eq!(
        themed_button_pass(&ctx, 6.05, &swapped, Light),
        (dark, false)
    );
}

#[test]
fn a_new_outline_fades_from_the_base_ring_colour() {
    use shadcn_egui::style::{Paint, Role};
    // shadcn's base layer `* { @apply outline-ring/50 }` gives every part a
    // resting `outline-color`: an outline that appears under
    // `transition-colors` fades from ring at 50 %, whatever the text colour.
    let mut r = focus_recipe(Transition::COLORS);
    r.text = Prop::fixed(Paint::Role(Role::Destructive, 1.0));
    let colour = |shapes: &[egui::Shape]| {
        shapes
            .iter()
            .find_map(|s| match s {
                egui::Shape::Rect(r) if r.stroke.width > 0.0 => Some(r.stroke.color),
                _ => None,
            })
            .expect("an outline")
    };
    let base = shadcn_egui::Theme::vega().paint(Paint::Role(Role::Ring, 0.5));
    let ctx = fresh();
    box_pass(&ctx, 1.0, &r, State::NONE);
    assert_eq!(colour(&box_pass(&ctx, 2.0, &r, State::FOCUS_VISIBLE)), base);
    let mid = colour(&box_pass(&ctx, 2.075, &r, State::FOCUS_VISIBLE));
    let ring = colour(&box_pass(&ctx, 2.2, &r, State::FOCUS_VISIBLE));
    assert!(mid != base && mid != ring, "{mid:?}");
}

#[test]
fn an_outline_without_a_colour_takes_the_base_ring_colour() {
    use shadcn_egui::style::{Paint, Role};
    // `outline-2` alone: the colour is the base layer's `outline-ring/50`.
    let mut r = focus_recipe(Transition::COLORS);
    r.outline_color = Prop::default();
    let base = shadcn_egui::Theme::vega().paint(Paint::Role(Role::Ring, 0.5));
    let ctx = fresh();
    let stroke = box_pass(&ctx, 1.0, &r, State::FOCUS_VISIBLE)
        .iter()
        .find_map(|s| match s {
            egui::Shape::Rect(r) if r.stroke.width > 0.0 => Some(r.stroke),
            _ => None,
        })
        .expect("an outline");
    assert_eq!(stroke.color, base);
}

#[test]
fn a_duration_without_a_transition_moves_every_property_on_ease() {
    // CSS's initial `transition-property` is `all` and its initial timing
    // function `ease`: `duration-200` alone transitions every property.
    let only_duration = Recipe {
        duration: Prop::fixed(0.2),
        ..Recipe::default()
    };
    let ctx = fresh();
    pass(&ctx, 1.0, 0.0, &[&only_duration]);
    pass(&ctx, 2.0, 1.0, &[&only_duration]);
    let (v, moving) = pass(&ctx, 2.1, 1.0, &[&only_duration]);
    let want = reference_bezier(0.25, 0.1, 0.25, 1.0, 0.5) as f32;
    assert!((v - want).abs() < 1e-3, "{v} != {want}");
    assert!(moving);
    // `transition-none` still turns it off.
    let none = Recipe {
        transition: Prop::fixed(Transition::NONE),
        ..only_duration
    };
    let ctx = fresh();
    pass(&ctx, 1.0, 0.0, &[&none]);
    assert_eq!(pass(&ctx, 2.0, 1.0, &[&none]), (1.0, false));
}

#[test]
fn a_faded_box_fades_its_outline_too() {
    use shadcn_egui::components::shared::RecipeBox;
    use shadcn_egui::style::{Paint, Role};
    // A panel fading in (`opacity`) fades every colour of its box, the
    // outline included, also once `transitioned` has run.
    let r = focus_recipe(Transition::COLORS);
    let s = State::FOCUS_VISIBLE;
    let theme = shadcn_egui::Theme::vega();
    let rect = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(40.0, 20.0));
    let ctx = fresh();
    let mut outline = None;
    for time in [1.0, 5.0] {
        ctx.run_ui(
            egui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ui| {
                let shapes = RecipeBox::resolve(ui.ctx(), &theme, &[&r], s)
                    .faded(0.5)
                    .transitioned(ui.ctx(), egui::Id::unique("box"), &[&r], s)
                    .shapes(ui.ctx(), rect);
                outline = shapes.iter().find_map(|s| match s {
                    egui::Shape::Rect(r) if r.stroke.width > 0.0 => Some(r.stroke.color),
                    _ => None,
                });
            },
        )
        .drop_without_applying_deltas();
    }
    let want = theme
        .paint(Paint::Role(Role::Ring, 1.0))
        .gamma_multiply(0.5);
    let got = outline.expect("an outline");
    assert!(near(got, want), "{got:?} != {want:?}");
}
