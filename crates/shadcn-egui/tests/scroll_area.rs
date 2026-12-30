//! Scroll Area: bits-ui's hover visibility, the bars' geometry, thumb and
//! track drags, touch-only content drag, keyboard scrolling with Chrome's
//! Tab-stop rule, focus scrolled into view, and snapshots.

mod common;

use egui::{pos2, vec2, Event, Key, Modifiers, Pos2, Rect, Ui, Vec2};
use shadcn_egui::components::scroll_area::{focus_without_scroll, ScrollArea};
use shadcn_egui::components::slider::Slider;
use shadcn_egui::style::{Paint, Role};
use shadcn_egui::Theme;

/// Where every test places its area: 200 × 200 at (100, 50).
const AREA: Rect = Rect {
    min: pos2(100.0, 50.0),
    max: pos2(300.0, 250.0),
};

/// A context under `theme` in light mode that runs passes at a set time.
struct Sim {
    ctx: egui::Context,
    time: f64,
}

impl Sim {
    fn new(theme: &Theme, mode: egui::Theme) -> Self {
        let ctx = egui::Context::default();
        theme.apply(&ctx);
        ctx.set_theme(mode);
        ctx.all_styles_mut(|s| s.animation_time = 0.0);
        Self { ctx, time: 0.0 }
    }

    fn vega() -> Self {
        Self::new(&Theme::vega(), egui::Theme::Light)
    }

    /// One pass at the current time with `events`; the time then moves on
    /// by a 60 Hz frame.
    fn pass<R>(
        &mut self,
        events: Vec<Event>,
        mut add: impl FnMut(&mut Ui) -> R,
    ) -> (R, egui::FullOutput) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, common::PASS_WINDOW)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut r = None;
        let mut out = self.ctx.run_ui(input, |ui| r = Some(add(ui)));
        out.textures_delta.clear();
        self.time += 1.0 / 60.0;
        (r.unwrap(), out)
    }

    /// The colour `paint` resolves to under the context's theme.
    fn paint(&self, paint: Paint) -> egui::Color32 {
        Theme::current(&self.ctx).paint(paint)
    }
}

/// `area` at [`AREA`] with `content` in it, 200 px high at most and not
/// shrunk; returns the offset the area left in its state.
fn place(ui: &mut Ui, area: ScrollArea, content: impl FnOnce(&mut Ui)) -> Vec2 {
    ui.scope_builder(egui::UiBuilder::new().max_rect(AREA), |ui| {
        area.max_height(AREA.height())
            .auto_shrink(false)
            .show(ui, content)
            .state
            .clamped_offset()
    })
    .inner
}

/// Content of `size`, painting nothing.
fn block(size: Vec2) -> impl FnOnce(&mut Ui) {
    move |ui| {
        ui.allocate_space(size);
    }
}

/// The vertical area over 1000 px of content.
fn tall(ui: &mut Ui) -> Vec2 {
    place(ui, ScrollArea::vertical(), block(vec2(200.0, 1000.0)))
}

/// Every rect a frame painted in `color` (thumbs are `border`).
fn rects_of(out: &egui::FullOutput, color: egui::Color32) -> Vec<egui::epaint::RectShape> {
    common::rect_shapes(out)
        .into_iter()
        .filter(|r| r.fill == color)
        .collect()
}

fn thumbs(sim: &Sim, out: &egui::FullOutput) -> Vec<Rect> {
    rects_of(out, sim.paint(Paint::Role(Role::Border, 1.0)))
        .iter()
        .map(|r| r.rect)
        .collect()
}

fn moved(p: Pos2) -> Vec<Event> {
    vec![Event::PointerMoved(p)]
}

const INSIDE: Pos2 = pos2(150.0, 150.0);
const OUTSIDE: Pos2 = pos2(500.0, 350.0);

// Track geometry under vega for `tall`: the bar is the right 10 px, its
// border-l 1 px and padding 1 px leave the track x 292..299, y 51..249.
const TRACK_TOP: f32 = 51.0;
const TRACK_LEN: f32 = 198.0;
/// 198 × 200 / 1000.
const THUMB_LEN: f32 = 39.6;
const MAX_SCROLL: f32 = 800.0;

fn offset_for_thumb_move(dy: f32) -> f32 {
    dy / (TRACK_LEN - THUMB_LEN) * MAX_SCROLL
}

#[test]
fn no_bar_without_hover() {
    let mut sim = Sim::vega();
    sim.pass(moved(OUTSIDE), tall);
    let (_, out) = sim.pass(vec![], tall);
    assert!(thumbs(&sim, &out).is_empty(), "{:?}", thumbs(&sim, &out));
}

#[test]
fn hover_shows_the_vertical_bar_only_when_content_overflows() {
    let mut sim = Sim::vega();
    let (_, out) = sim.pass(moved(INSIDE), tall);
    assert_eq!(
        thumbs(&sim, &out).len(),
        1,
        "an overflowing area shows its thumb"
    );

    let mut sim = Sim::vega();
    let short = |ui: &mut Ui| place(ui, ScrollArea::vertical(), block(vec2(200.0, 150.0)));
    let (_, out) = sim.pass(moved(INSIDE), short);
    assert!(
        thumbs(&sim, &out).is_empty(),
        "short content shows no thumb"
    );
}

/// bits compares whole pixels: content 0.4 px taller than the viewport
/// shows no bar, a whole pixel more does.
#[test]
fn sub_pixel_overflow_shows_no_bar() {
    for (height, bars) in [(200.4, 0), (201.0, 1)] {
        let mut sim = Sim::vega();
        let area = |ui: &mut Ui| place(ui, ScrollArea::vertical(), block(vec2(200.0, height)));
        let (_, out) = sim.pass(moved(INSIDE), area);
        assert_eq!(thumbs(&sim, &out).len(), bars, "content {height} px high");
    }
}

#[test]
fn bar_hides_600ms_after_pointer_leaves() {
    let mut sim = Sim::vega();
    sim.pass(moved(INSIDE), tall);
    let left = sim.time;
    sim.pass(moved(OUTSIDE), tall);
    sim.time = left + 0.5;
    let (_, out) = sim.pass(vec![], tall);
    assert_eq!(thumbs(&sim, &out).len(), 1, "still shown at 0.5 s");
    sim.time = left + 0.7;
    let (_, out) = sim.pass(vec![], tall);
    assert!(thumbs(&sim, &out).is_empty(), "hidden at 0.7 s");
}

/// A pointer that leaves the window hides the bar as one that leaves the
/// area does.
#[test]
fn bar_hides_600ms_after_pointer_leaves_the_window() {
    let mut sim = Sim::vega();
    sim.pass(moved(INSIDE), tall);
    let left = sim.time;
    sim.pass(vec![Event::PointerGone], tall);
    sim.time = left + 0.5;
    let (_, out) = sim.pass(vec![], tall);
    assert_eq!(thumbs(&sim, &out).len(), 1, "still shown at 0.5 s");
    sim.time = left + 0.7;
    let (_, out) = sim.pass(vec![], tall);
    assert!(thumbs(&sim, &out).is_empty(), "hidden at 0.7 s");
}

/// The delay before the next pass the root viewport asked for.
fn repaint_delay(out: &egui::FullOutput) -> std::time::Duration {
    out.viewport_output[&egui::ViewportId::ROOT].repaint_delay
}

/// An app that is idle repaints only when asked: a shown bar asks for a
/// pass at its hide time, the passes it asks for then hide it, and a
/// hidden bar asks for none. egui 0.37 wakes the app at the time asked
/// for (0.34 woke it one predicted frame before).
#[test]
fn a_shown_bar_asks_for_a_pass_at_its_hide_time() {
    let mut sim = Sim::vega();
    let entered = sim.time;
    sim.pass(moved(INSIDE), tall);
    sim.pass(moved(OUTSIDE), tall);
    // The pass after an event asks for the next one at once.
    sim.pass(vec![], tall);
    let quiet = sim.time;
    let (_, out) = sim.pass(vec![], tall);
    assert_eq!(thumbs(&sim, &out).len(), 1, "shown after leaving");
    let delay = repaint_delay(&out).as_secs_f64();
    let hide = entered + 0.6;
    assert!(
        (quiet + delay - hide).abs() < 1e-4,
        "asked for {delay} s at {quiet} s"
    );
    // Run the pass the app asks for, as an integration does.
    sim.time = quiet + delay;
    let (_, out) = sim.pass(vec![], tall);
    assert!(thumbs(&sim, &out).is_empty(), "hidden at the hide time");
    assert_eq!(
        repaint_delay(&out),
        std::time::Duration::MAX,
        "hidden: no pass asked"
    );
}

#[test]
fn thumb_is_border_colour_at_recipe_geometry() {
    for (name, theme, mode) in common::snapshot_themes() {
        let mut sim = Sim::new(&theme, mode);
        let (_, out) = sim.pass(moved(INSIDE), tall);
        let border = sim.paint(Paint::Role(Role::Border, 1.0));
        let found = rects_of(&out, border);
        assert_eq!(found.len(), 1, "{name}: one thumb");
        let thumb = &found[0];
        let r = thumb.rect;
        assert_eq!(
            r.width(),
            7.0,
            "{name}: 10 px bar less border-l and padding"
        );
        assert_eq!(r.right(), AREA.right() - 1.0, "{name}: right padding");
        assert_eq!(
            r.top(),
            AREA.top() + 1.0,
            "{name}: at the top, less padding"
        );
        assert!(
            (r.height() - THUMB_LEN).abs() < 1e-3,
            "{name}: {}",
            r.height()
        );
        let radius = thumb.corner_radius.nw;
        if name.starts_with("lyra") {
            assert_eq!(radius, 0, "{name}: square thumb");
        } else {
            assert!(radius >= 3, "{name}: round thumb, radius {radius}");
        }
    }
}

#[test]
fn thumb_follows_the_offset_and_has_a_minimum_length() {
    let mut sim = Sim::vega();
    sim.pass(moved(INSIDE), tall);
    let id = egui::Id::unique("long");
    let long = |ui: &mut Ui| {
        place(
            ui,
            ScrollArea::vertical().id_salt(id),
            block(vec2(200.0, 100_000.0)),
        )
    };
    let (_, out) = sim.pass(vec![], long);
    let t = thumbs(&sim, &out);
    assert_eq!(t[0].height(), 18.0, "bits' smallest thumb");

    let mut sim = Sim::vega();
    sim.pass(moved(INSIDE), tall);
    // A wheel step down: the thumb moves by its share of the track.
    sim.pass(vec![wheel(-100.0)], tall);
    let (offset, out) = sim.pass(vec![], tall);
    assert!(offset.y > 0.0);
    let top = thumbs(&sim, &out)[0].top();
    let want = TRACK_TOP + offset.y / MAX_SCROLL * (TRACK_LEN - THUMB_LEN);
    assert!((top - want).abs() < 1e-3, "thumb top {top}, want {want}");
}

#[test]
fn content_gets_the_full_width() {
    let mut sim = Sim::vega();
    let mut width = 0.0;
    sim.pass(moved(INSIDE), |ui| {
        // Even under egui's solid bars, which take room from the content.
        ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
        place(ui, ScrollArea::vertical(), |ui| {
            width = ui.available_width();
            ui.allocate_space(vec2(10.0, 1000.0));
        })
    });
    assert_eq!(width, AREA.width(), "the bar takes no room");
}

/// Content wider than a vertical area is cut at the area's width, as
/// bits' `overflow-x: hidden` viewport cuts it: the bar stays at the
/// area's edge and the area takes no more room than it has.
#[test]
fn wider_content_is_cut_at_the_area_edge() {
    let mut sim = Sim::vega();
    let wide = |ui: &mut Ui| {
        ui.scope_builder(egui::UiBuilder::new().max_rect(AREA), |ui| {
            ScrollArea::vertical()
                .max_height(AREA.height())
                .auto_shrink(false)
                .show(ui, block(vec2(300.0, 1000.0)));
        })
        .response
        .rect
    };
    let (_, out) = sim.pass(moved(INSIDE), tall);
    let narrow_thumbs = thumbs(&sim, &out);
    let (used, out) = sim.pass(moved(INSIDE), wide);
    assert_eq!(used, AREA, "the room the area took");
    assert_eq!(
        thumbs(&sim, &out),
        narrow_thumbs,
        "the bar at the area's edge"
    );
}

#[test]
fn horizontal_draws_only_the_x_bar() {
    let mut sim = Sim::vega();
    let wide = |ui: &mut Ui| place(ui, ScrollArea::horizontal(), block(vec2(1000.0, 200.0)));
    let (_, out) = sim.pass(moved(INSIDE), wide);
    let t = thumbs(&sim, &out);
    assert_eq!(t.len(), 1, "{t:?}");
    assert_eq!(t[0].height(), 7.0);
    assert_eq!(t[0].bottom(), AREA.bottom() - 1.0);
}

/// An area that shrinks to its content's height puts its bar at the
/// bottom of that height, not at the bottom of the room it had.
#[test]
fn the_bar_sits_on_a_shrunk_area() {
    let mut sim = Sim::vega();
    let wide = |ui: &mut Ui| {
        ui.scope_builder(egui::UiBuilder::new().max_rect(AREA), |ui| {
            ScrollArea::horizontal().show(ui, block(vec2(1000.0, 100.0)))
        });
    };
    let (_, out) = sim.pass(moved(pos2(150.0, 100.0)), wide);
    let t = thumbs(&sim, &out);
    assert_eq!(t.len(), 1, "{t:?}");
    assert_eq!(t[0].bottom(), AREA.top() + 100.0 - 1.0);
}

#[test]
fn both_shortens_the_bars_by_the_corner() {
    let mut sim = Sim::vega();
    let both = |ui: &mut Ui| place(ui, ScrollArea::both(), block(vec2(1000.0, 1000.0)));
    sim.pass(moved(INSIDE), both);
    // Scroll to the end on both axes: each thumb then ends at its track's end.
    let end = vec![Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(-5000.0, -5000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    }];
    sim.pass(end, both);
    let (_, out) = sim.pass(vec![], both);
    let t = thumbs(&sim, &out);
    assert_eq!(t.len(), 2, "{t:?}");
    let vertical = t.iter().find(|r| r.width() == 7.0).unwrap();
    let horizontal = t.iter().find(|r| r.height() == 7.0).unwrap();
    assert_eq!(
        vertical.bottom(),
        AREA.bottom() - 10.0 - 1.0,
        "stops at the corner"
    );
    assert_eq!(
        horizontal.right(),
        AREA.right() - 10.0 - 1.0,
        "stops at the corner"
    );
}

fn wheel(dy: f32) -> Event {
    Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, dy),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn wheel_over_the_bar_scrolls() {
    let mut sim = Sim::vega();
    let on_bar = pos2(295.0, 100.0);
    sim.pass(moved(on_bar), tall);
    sim.pass(vec![wheel(-100.0)], tall);
    let (offset, _) = sim.pass(vec![], tall);
    assert!(offset.y > 0.0, "{offset:?}");
}

/// Hover, press at `from`, drag to `to` in steps, release; returns the
/// offset after each of: the press, the last move, the release, one more
/// pass.
///
/// A bar drag sets the offset after egui's area ran, which egui 0.37
/// takes only in the next pass: each offset is read in a pass without
/// events after the one that moved it.
fn drag(sim: &mut Sim, from: Pos2, to: Pos2, mut area: impl FnMut(&mut Ui) -> Vec2) -> [Vec2; 4] {
    sim.pass(moved(from), &mut area);
    sim.pass(common::pointer_down(from), &mut area);
    let (pressed, _) = sim.pass(vec![], &mut area);
    let mut last = pressed;
    for e in common::pointer_path(from, to, 5) {
        sim.pass(vec![e], &mut area);
        last = sim.pass(vec![], &mut area).0;
    }
    sim.pass(common::pointer_up(to), &mut area);
    let (released, _) = sim.pass(vec![], &mut area);
    let (after, _) = sim.pass(vec![], &mut area);
    [pressed, last, released, after]
}

#[test]
fn dragging_the_thumb_scrolls() {
    let mut sim = Sim::vega();
    let grab = pos2(295.0, TRACK_TOP + 10.0);
    let [pressed, last, released, after] = drag(&mut sim, grab, grab + vec2(0.0, 50.0), tall);
    assert_eq!(pressed.y, 0.0, "a press on the thumb does not move it");
    let want = offset_for_thumb_move(50.0);
    for (when, got) in [("dragged", last), ("released", released), ("after", after)] {
        assert!((got.y - want).abs() < 0.01, "{when}: {} want {want}", got.y);
    }
}

/// A thumb drag that ends outside the area keeps the bar until 600 ms
/// after the release, as bits counts the drag as hovering.
#[test]
fn a_drag_released_outside_hides_600ms_later() {
    let mut sim = Sim::vega();
    let grab = pos2(295.0, TRACK_TOP + 10.0);
    drag(&mut sim, grab, pos2(500.0, TRACK_TOP + 60.0), tall);
    // `drag` ends with a pass after the release.
    let released = sim.time - 2.0 / 60.0;
    sim.time = released + 0.5;
    let (_, out) = sim.pass(vec![], tall);
    assert_eq!(thumbs(&sim, &out).len(), 1, "still shown at 0.5 s");
    sim.time = released + 0.7;
    let (_, out) = sim.pass(vec![], tall);
    assert!(thumbs(&sim, &out).is_empty(), "hidden at 0.7 s");
}

#[test]
fn the_content_follows_the_thumb_in_the_next_pass() {
    let mut sim = Sim::vega();
    let grab = pos2(295.0, TRACK_TOP + 10.0);
    let mut top = f32::NAN;
    let mut area = |ui: &mut Ui| {
        place(ui, ScrollArea::vertical(), |ui| {
            top = ui.allocate_space(vec2(200.0, 1000.0)).1.top();
        })
    };
    sim.pass(moved(grab), &mut area);
    sim.pass(common::pointer_down(grab), &mut area);
    sim.pass(moved(grab + vec2(0.0, 50.0)), &mut area);
    sim.pass(vec![], &mut area);
    // egui puts the content on whole pixels.
    let want = AREA.top() - offset_for_thumb_move(50.0);
    assert!((top - want).abs() <= 0.5, "content top {top}, want {want}");
}

#[test]
fn track_press_centres_the_thumb_on_the_pointer() {
    let mut sim = Sim::vega();
    let at = pos2(295.0, 200.0);
    let [pressed, last, ..] = drag(&mut sim, at, at + vec2(0.0, 20.0), tall);
    let want = offset_for_thumb_move(200.0 - TRACK_TOP - THUMB_LEN / 2.0);
    assert!(
        (pressed.y - want).abs() < 0.01,
        "press: {} want {want}",
        pressed.y
    );
    let want = offset_for_thumb_move(220.0 - TRACK_TOP - THUMB_LEN / 2.0);
    assert!((last.y - want).abs() < 0.01, "drag: {} want {want}", last.y);
}

/// The stuck-to-end trap: egui snaps a stick-to-bottom area back to the
/// end unless it sees the user's scroll; a thumb drag must let go.
#[test]
fn drag_up_unsticks_stick_to_bottom() {
    let mut sim = Sim::vega();
    let mut area = |ui: &mut Ui| {
        place(
            ui,
            ScrollArea::vertical().stick_to_bottom(true),
            block(vec2(200.0, 1000.0)),
        )
    };
    sim.pass(moved(INSIDE), &mut area);
    let (start, _) = sim.pass(vec![], &mut area);
    assert_eq!(start.y, MAX_SCROLL, "starts stuck to the end");
    let thumb = pos2(295.0, TRACK_TOP + TRACK_LEN - THUMB_LEN / 2.0);
    let [_, last, released, after] = drag(&mut sim, thumb, thumb - vec2(0.0, 50.0), &mut area);
    let want = MAX_SCROLL - offset_for_thumb_move(50.0);
    for (when, got) in [("dragged", last), ("released", released), ("after", after)] {
        assert!((got.y - want).abs() < 0.01, "{when}: {} want {want}", got.y);
    }
}

#[test]
fn stick_to_bottom_follows_new_rows() {
    let mut sim = Sim::vega();
    let mut height = 1000.0;
    for _ in 0..3 {
        let (offset, _) = sim.pass(vec![], |ui| {
            place(
                ui,
                ScrollArea::vertical().stick_to_bottom(true),
                block(vec2(200.0, height)),
            )
        });
        assert_eq!(offset.y, height - AREA.height());
        height += 100.0;
    }
}

#[test]
fn a_bar_drag_selects_no_text() {
    let mut sim = Sim::vega();
    let mut area = |ui: &mut Ui| {
        place(ui, ScrollArea::vertical(), |ui| {
            // Lines that wrap fill the width, under the bar too.
            for i in 0..30 {
                ui.label(format!("line {i} ").repeat(12));
            }
        })
    };
    let grab = pos2(295.0, TRACK_TOP + 5.0);
    drag(&mut sim, grab, grab + vec2(-150.0, 40.0), &mut area);
    let (_, out) = sim.pass(vec![Event::Copy], &mut area);
    let copied = out
        .platform_output
        .commands
        .iter()
        .any(|c| matches!(c, egui::OutputCommand::CopyText(t) if !t.is_empty()));
    assert!(!copied, "the drag began on the bar: no text is selected");
}

/// A mouse drag over the content does not scroll (the browser drags
/// only by touch); after a touch event it does.
#[test]
fn content_drags_only_on_a_touch_screen() {
    let from = pos2(150.0, 200.0);
    let to = pos2(150.0, 120.0);

    let mut sim = Sim::vega();
    // A first pass: egui senses a content drag once it knows the content
    // overflows.
    sim.pass(vec![], tall);
    let [.., after] = drag(&mut sim, from, to, tall);
    assert_eq!(
        after.y, 0.0,
        "a mouse drag over the content scrolls nothing"
    );

    let mut sim = Sim::vega();
    let touch = Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(0),
        phase: egui::TouchPhase::Start,
        pos: from,
        force: None,
    };
    sim.pass(vec![touch], tall);
    let [.., released, _] = drag(&mut sim, from, to, tall);
    assert!(released.y >= 79.0, "a touch drag scrolls: {}", released.y);
}

// Keyboard.

fn tab() -> Vec<Event> {
    common::key(Key::Tab)
}

/// Whether the pass reported a scroll view node to accessibility.
fn has_scroll_view(out: &egui::FullOutput) -> bool {
    out.platform_output
        .accesskit_update
        .as_ref()
        .is_some_and(|u| {
            u.nodes
                .iter()
                .any(|(_, n)| n.role() == egui::accesskit::Role::ScrollView)
        })
}

/// An area that overflows and holds nothing focusable is a Tab stop, a
/// scroll view to accessibility; short content or a focusable widget
/// inside takes the stop away.
#[test]
fn tab_stop_only_when_overflowing_with_nothing_focusable() {
    type Area = fn(&mut Ui) -> Vec2;
    let cases: [(&str, Area, bool); 3] = [
        ("tall", tall, true),
        (
            "short",
            |ui| place(ui, ScrollArea::vertical(), block(vec2(200.0, 150.0))),
            false,
        ),
        (
            "button inside",
            |ui| {
                place(ui, ScrollArea::vertical(), |ui| {
                    ui.allocate_space(vec2(200.0, 900.0));
                    let _ = ui.button("inside");
                })
            },
            false,
        ),
    ];
    for (name, area, stop) in cases {
        let mut sim = Sim::vega();
        sim.ctx.enable_accesskit();
        sim.pass(vec![], area);
        sim.pass(tab(), area);
        let (_, out) = sim.pass(vec![], area);
        let focused = sim.ctx.memory(|m| m.focused());
        if name == "button inside" {
            // The Tab goes to the button, never to the area.
            sim.pass(tab(), area);
            sim.pass(vec![], area);
            assert_eq!(
                sim.ctx.memory(|m| m.focused()),
                focused,
                "{name}: one Tab stop only"
            );
        } else {
            assert_eq!(focused.is_some(), stop, "{name}: Tab focus");
        }
        assert_eq!(has_scroll_view(&out), stop, "{name}: scroll view node");
    }
}

/// A focused area paints the viewport recipe's focus ring; unfocused, none.
#[test]
fn focused_area_shows_the_ring() {
    let mut sim = Sim::vega();
    let ring = sim.paint(Paint::Role(Role::Ring, 0.5));
    let has_ring = |out: &egui::FullOutput| {
        common::rect_shapes(out)
            .iter()
            .any(|r| r.stroke.color == ring && r.stroke.width > 0.0)
            || common::mesh_shapes(out)
                .iter()
                .any(|m| m.vertices.iter().any(|v| v.color == ring))
    };
    let (_, out) = sim.pass(vec![], tall);
    assert!(!has_ring(&out), "no ring before focus");
    sim.pass(tab(), tall);
    let (_, out) = sim.pass(vec![], tall);
    assert!(has_ring(&out), "a ring once Tab focused the area");
}

/// [`tall`] with a button below it, where focus could go.
fn tall_and_button(ui: &mut Ui) -> Vec2 {
    let offset = tall(ui);
    let below = Rect::from_min_size(pos2(100.0, 300.0), vec2(100.0, 30.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(below), |ui| {
        let _ = ui.button("below");
    });
    offset
}

/// The keys Chrome scrolls a focused scroller with.
#[test]
fn keys_scroll_a_focused_area() {
    let tall = tall_and_button;
    let mut sim = Sim::vega();
    sim.pass(vec![], tall);
    sim.pass(tab(), tall);
    sim.pass(vec![], tall);
    let page = AREA.height() * 0.875;
    let steps: [(&str, Vec<Event>, f32); 7] = [
        ("Down", common::key(Key::ArrowDown), 40.0),
        ("Down", common::key(Key::ArrowDown), 80.0),
        ("Up", common::key(Key::ArrowUp), 40.0),
        ("PageDown", common::key(Key::PageDown), 40.0 + page),
        (
            "Shift+Space",
            common::key_with(Modifiers::SHIFT, Key::Space),
            40.0,
        ),
        ("Space", common::key(Key::Space), 40.0 + page),
        ("End", common::key(Key::End), MAX_SCROLL),
    ];
    for (name, events, want) in steps {
        sim.pass(events, tall);
        let (offset, _) = sim.pass(vec![], tall);
        assert!(
            (offset.y - want).abs() < 0.01,
            "{name}: {} want {want}",
            offset.y
        );
    }
    sim.pass(common::key(Key::PageUp), tall);
    let (offset, _) = sim.pass(vec![], tall);
    assert!(
        (offset.y - (MAX_SCROLL - page)).abs() < 0.01,
        "PageUp: {}",
        offset.y
    );
    sim.pass(common::key(Key::Home), tall);
    let (offset, _) = sim.pass(vec![], tall);
    assert_eq!(offset.y, 0.0, "Home");
    // The arrows stay with the area: focus does not move to the button.
    let focused = sim.ctx.memory(|m| m.focused());
    assert!(focused.is_some());
    sim.pass(common::key(Key::ArrowDown), tall);
    sim.pass(vec![], tall);
    assert_eq!(sim.ctx.memory(|m| m.focused()), focused);
}

/// A browser scroller inside `<fieldset disabled>` stays a Tab stop and
/// scrolls by keys, wheel and thumb; the controls in it stay disabled, so
/// the area is the Tab stop even with a button inside.
#[test]
fn a_disabled_ui_scrolls_by_keys_wheel_and_thumb() {
    fn disabled(ui: &mut Ui) -> Vec2 {
        ui.disable();
        place(ui, ScrollArea::vertical(), |ui| {
            ui.allocate_space(vec2(200.0, 900.0));
            let button = ui.button("inside");
            assert!(!button.enabled(), "the button inside stays disabled");
            ui.allocate_space(vec2(200.0, 100.0));
        })
    }
    fn disabled_tall(ui: &mut Ui) -> Vec2 {
        ui.disable();
        tall(ui)
    }
    let mut sim = Sim::vega();
    sim.ctx.enable_accesskit();
    sim.pass(vec![], disabled);
    sim.pass(tab(), disabled);
    let (_, out) = sim.pass(vec![], disabled);
    assert!(sim.ctx.memory(|m| m.focused()).is_some(), "Tab focus");
    assert!(has_scroll_view(&out), "scroll view node");
    sim.pass(common::key(Key::ArrowDown), disabled);
    let (offset, _) = sim.pass(vec![], disabled);
    assert_eq!(offset.y, 40.0, "ArrowDown");

    let mut sim = Sim::vega();
    sim.pass(moved(INSIDE), disabled_tall);
    sim.pass(vec![wheel(-100.0)], disabled_tall);
    let (offset, _) = sim.pass(vec![], disabled_tall);
    assert!(offset.y > 0.0, "wheel: {offset:?}");

    let mut sim = Sim::vega();
    let grab = pos2(295.0, TRACK_TOP + 10.0);
    let [.., after] = drag(&mut sim, grab, grab + vec2(0.0, 50.0), disabled_tall);
    let want = offset_for_thumb_move(50.0);
    assert!(
        (after.y - want).abs() < 0.01,
        "thumb: {} want {want}",
        after.y
    );
}

/// The offsets a touch pan from `from` up by 80 px leaves, pass by
/// pass, through the press, the moves, the release and a fling's coast,
/// with `area` drawn in a `Ui` that is disabled or not.
fn touch_pan(disabled: bool, from: Pos2, area: fn(&mut Ui) -> [Vec2; 2]) -> Vec<[Vec2; 2]> {
    let mut sim = Sim::vega();
    let mut add = move |ui: &mut Ui| {
        if disabled {
            ui.disable();
        }
        area(ui)
    };
    let touch = Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(0),
        phase: egui::TouchPhase::Start,
        pos: from,
        force: None,
    };
    let mut offsets = vec![sim.pass(vec![touch], &mut add).0];
    offsets.push(sim.pass(moved(from), &mut add).0);
    offsets.push(sim.pass(common::pointer_down(from), &mut add).0);
    // Fast moves, so the release leaves a fling.
    for e in common::pointer_path(from, from - vec2(0.0, 80.0), 4) {
        offsets.push(sim.pass(vec![e], &mut add).0);
    }
    offsets.push(
        sim.pass(common::pointer_up(from - vec2(0.0, 80.0)), &mut add)
            .0,
    );
    for _ in 0..20 {
        offsets.push(sim.pass(vec![], &mut add).0);
    }
    offsets
}

/// A browser pans a scroller inside `<fieldset disabled>` by touch as it
/// pans an enabled one, fling included; in nested areas the inner one
/// under the finger takes the pan, and a drag beside an area shrunk to
/// its content pans nothing.
#[test]
fn a_disabled_ui_pans_by_touch_as_an_enabled_one() {
    type Area = fn(&mut Ui) -> [Vec2; 2];
    let centre = pos2(150.0, 200.0);
    let scenes: [(&str, Pos2, Area); 3] = [
        ("tall", centre, |ui| [tall(ui), Vec2::ZERO]),
        // Content 100 wide shrinks the area from the 200 px room to
        // x 100..200; the finger at x 250 is beside it.
        ("beside a shrunk area", pos2(250.0, 200.0), |ui| {
            let offset = ui
                .scope_builder(egui::UiBuilder::new().max_rect(AREA), |ui| {
                    ScrollArea::vertical()
                        .max_height(AREA.height())
                        .show(ui, block(vec2(100.0, 1000.0)))
                        .state
                        .clamped_offset()
                })
                .inner;
            [offset, Vec2::ZERO]
        }),
        ("nested", centre, |ui| {
            let mut inner = Vec2::ZERO;
            let outer = place(ui, ScrollArea::vertical(), |ui| {
                inner = ScrollArea::vertical()
                    .id_salt("inner")
                    .max_height(150.0)
                    .auto_shrink(false)
                    .show(ui, block(vec2(180.0, 600.0)))
                    .state
                    .clamped_offset();
                ui.allocate_space(vec2(200.0, 600.0));
            });
            [outer, inner]
        }),
    ];
    for (name, from, area) in scenes {
        let enabled = touch_pan(false, from, area);
        let disabled = touch_pan(true, from, area);
        let sum = |o: &[Vec2; 2]| o[0].y + o[1].y;
        if name == "beside a shrunk area" {
            assert!(
                enabled.iter().all(|o| sum(o) == 0.0),
                "{name}: the enabled area does not pan"
            );
        } else {
            assert!(
                enabled.iter().any(|o| sum(o) > 0.0),
                "{name}: the enabled area pans"
            );
            // Pass 7 is the release; the fling carries the area on.
            assert!(
                sum(enabled.last().unwrap()) > sum(&enabled[7]) + 1.0,
                "{name}: the release leaves a fling"
            );
        }
        if name == "nested" {
            assert!(
                enabled.iter().all(|o| o[0].y == 0.0),
                "{name}: the inner area takes the pan"
            );
        }
        for (pass, (e, d)) in enabled.iter().zip(&disabled).enumerate() {
            for k in 0..2 {
                assert!(
                    (e[k].y - d[k].y).abs() < 0.01,
                    "{name} pass {pass} area {k}: enabled {} disabled {}",
                    e[k].y,
                    d[k].y
                );
            }
        }
    }
}

/// A page in an area of the axis `page` (0 is sideways), at `from` at first, with
/// an area in it that scrolls the other way: the offsets of both, and whether
/// the button in it was clicked.
struct Nested {
    sim: Sim,
    page: usize,
    egui_page: bool,
    disabled: bool,
    /// The area inside may scroll both ways and is too large one way only.
    both: bool,
    stick: bool,
    /// The page has nothing to scroll.
    fits: bool,
    /// An area between the two that scrolls as the page and has nothing to
    /// scroll: egui's or the crate's.
    middle: Option<bool>,
    slider: f32,
    clicks: usize,
}

impl Nested {
    fn new(page: usize) -> Self {
        Self {
            sim: Sim::vega(),
            page,
            egui_page: false,
            disabled: false,
            both: false,
            stick: false,
            fits: false,
            middle: None,
            slider: 0.0,
            clicks: 0,
        }
    }

    /// A frame; the offset of the page and of the area in it, along the axes
    /// they scroll, and whether another frame is due.
    fn frame(&mut self, events: Vec<Event>) -> (f32, f32, bool) {
        let (page, both, disabled) = (self.page, self.both, self.disabled);
        let (egui_page, stick) = (self.egui_page, self.stick);
        let (fits, middle) = (self.fits, self.middle);
        let (slider, clicks) = (&mut self.slider, &mut self.clicks);
        let ((outer, inner), out) = self.sim.pass(events, |ui| {
            if disabled {
                ui.disable();
            }
            let mut inner = Vec2::ZERO;
            let axes = egui::Vec2b::new(page == 0, page == 1);
            let mut wide = |ui: &mut Ui| {
                let area = match (both, page) {
                    (true, _) => ScrollArea::both(),
                    (_, 0) => ScrollArea::vertical(),
                    _ => ScrollArea::horizontal(),
                };
                let mut size = vec2(150.0, 150.0);
                let shown = area.id_salt("inner").max_width(150.0).max_height(150.0);
                let shown = shown.show(ui, |ui| {
                    let start = ui.min_rect().min;
                    let at = |y: f32| Rect::from_min_size(start + vec2(0.0, y), vec2(140.0, 30.0));
                    *clicks += usize::from(ui.put(at(0.0), egui::Button::new("b")).clicked());
                    ui.put(at(40.0), Slider::new(slider, 0.0..=100.0));
                    size[1 - page] = 600.0;
                    ui.allocate_rect(Rect::from_min_size(start, size), egui::Sense::hover());
                });
                inner = shown.state.clamped_offset();
            };
            let mut content = |ui: &mut Ui| {
                match middle {
                    None => wide(ui),
                    Some(true) => {
                        egui::ScrollArea::new(axes).show(ui, &mut wide);
                    }
                    Some(false) if page == 0 => {
                        ScrollArea::horizontal().show(ui, &mut wide);
                    }
                    Some(false) => {
                        ScrollArea::vertical().show(ui, &mut wide);
                    }
                }
                let mut rest = vec2(150.0, 150.0);
                rest[page] = if fits { 10.0 } else { 1000.0 };
                ui.allocate_space(rest);
            };
            let mut offset = Vec2::ZERO;
            ui.scope_builder(egui::UiBuilder::new().max_rect(AREA), |ui| {
                offset = if egui_page {
                    let area = egui::ScrollArea::new(axes).auto_shrink(false);
                    area.show(ui, &mut content).state.clamped_offset()
                } else {
                    let area = if page == 0 {
                        ScrollArea::horizontal()
                    } else {
                        ScrollArea::vertical()
                    };
                    let area = area.auto_shrink(false).stick_to_bottom(stick);
                    let area = area.max_height(AREA.height());
                    area.show(ui, &mut content).state.clamped_offset()
                };
            });
            (offset[page], inner[1 - page])
        });
        let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        (outer, inner, delay.is_zero())
    }

    /// The finger goes down at `from` and moves by `way` in five steps; it holds
    /// still before it leaves, or flings. The offsets when all is at rest.
    fn pan(&mut self, by: common::Backend, from: Pos2, way: Vec2, fling: bool) -> (f32, f32) {
        // egui scrolls by touch from the second one on.
        self.frame(by.touch_down(OUTSIDE));
        self.frame(by.touch_up(OUTSIDE));
        self.frame(vec![]);
        let steps = [0.2, 0.4, 0.6, 0.8, 1.0].map(|share| way * share);
        self.drag(by, from, &steps, fling);
        let (page, inner, _) = self.rest();
        (page, inner)
    }

    /// The finger goes down at `from`, to each of `ways` from there, and up.
    fn drag(&mut self, by: common::Backend, from: Pos2, ways: &[Vec2], fling: bool) {
        self.frame(by.touch_down(from));
        for &way in ways {
            self.frame(by.touch_move(from + way));
        }
        if !fling {
            for _ in 0..30 {
                self.frame(vec![]);
            }
        }
        self.frame(by.touch_up(from + ways[ways.len() - 1]));
    }

    /// The offsets when all is at rest, and after how many frames that is.
    fn rest(&mut self) -> (f32, f32, usize) {
        for frames in 0..600 {
            let (page, inner, due) = self.frame(vec![]);
            if !due {
                return (page, inner, frames);
            }
        }
        panic!("no rest");
    }
}

/// The browser gives a pan to the innermost area that scrolls its way: one
/// across the area goes to the page around it, one along it stays.
#[test]
fn a_touch_pan_across_an_area_scrolls_the_page_around_it() {
    let from = pos2(150.0, 180.0);
    for page in [0, 1] {
        for (egui_page, disabled, both) in [
            (false, false, false),
            (false, false, true),
            (true, false, false),
            (false, true, false),
        ] {
            for by in [common::Backend::Winit, common::Backend::Web] {
                let new = || Nested {
                    egui_page,
                    disabled,
                    both,
                    ..Nested::new(page)
                };
                let what =
                    format!("page {page}, egui {egui_page}, disabled {disabled}, {both}, {by:?}");
                // Not straight, as no finger moves.
                let mut across = vec2(-15.0, -15.0);
                across[page] = -60.0;
                let mut along = vec2(-15.0, -15.0);
                along[1 - page] = -60.0;

                let (outer, inner) = new().pan(by, from, across, false);
                assert!((outer - 60.0).abs() < 0.6, "{what}: {outer}");
                assert!(inner < 0.6, "{what}: {inner}");
                let (flung, inner) = new().pan(by, from, across, true);
                assert!(flung > 70.0 && inner < 0.6, "{what}: {flung} {inner}");
                let (outer, inner) = new().pan(by, from, along, false);
                assert_eq!(outer, 0.0, "{what}");
                assert!((inner - 60.0).abs() < 0.6, "{what}: {inner}");
            }
        }
    }
}

/// A page with nothing to scroll takes no pan: a slanted one moves the area in
/// it, and a fling that moves nothing leaves nothing to draw.
#[test]
fn a_page_that_fits_takes_no_pan() {
    let by = common::Backend::Winit;
    let from = pos2(150.0, 180.0);
    for page in [0, 1] {
        for (egui_page, disabled, middle) in [
            (false, false, None),
            (true, false, None),
            (false, true, None),
            (false, false, Some(false)),
            (false, false, Some(true)),
        ] {
            let what = format!("page {page}, egui {egui_page}, disabled {disabled}, {middle:?}");
            let way = |along: f32, across: f32| {
                let mut way = Vec2::splat(-across);
                way[1 - page] = -along;
                way
            };
            let pan = |ways: &[Vec2], fling| {
                let mut app = Nested {
                    egui_page,
                    disabled,
                    middle,
                    fits: true,
                    ..Nested::new(page)
                };
                app.pan(by, OUTSIDE, Vec2::ZERO, false);
                app.drag(by, from, ways, fling);
                app.rest()
            };
            let slanted = [(2.0, 7.0), (20.0, 10.0), (60.0, 14.0)].map(|(a, b)| way(a, b));
            let (outer, inner, _) = pan(&slanted, false);
            assert_eq!(outer, 0.0, "{what}");
            assert!((inner - 60.0).abs() < 0.6, "{what}, slanted: {inner}");
            // A hair more across than 45 degrees, on both axes alike.
            let diagonal = [10.0, 30.0, 60.0].map(|a| way(a, a + 0.1));
            let (_, inner, _) = pan(&diagonal, false);
            assert!((inner - 60.0).abs() < 0.6, "{what}, 45 degrees: {inner}");
            let across = [20.0, 40.0, 60.0].map(|a| way(0.0, a));
            let (outer, inner, frames) = pan(&across, true);
            assert_eq!((outer, inner), (0.0, 0.0), "{what}");
            assert!(frames < 10, "{what}: {frames} frames for nothing");
        }
    }
}

/// An area with nothing to scroll is stepped over on the way to the page.
#[test]
fn a_pan_passes_an_area_that_has_nothing_to_scroll() {
    let by = common::Backend::Winit;
    let from = pos2(150.0, 180.0);
    for page in [0, 1] {
        for (egui_page, disabled, egui_middle) in [
            (false, false, false),
            (false, false, true),
            (true, false, false),
            (false, true, false),
            (true, false, true),
        ] {
            let what = format!("page {page}, egui {egui_page} {egui_middle}, disabled {disabled}");
            let new = || Nested {
                egui_page,
                disabled,
                middle: Some(egui_middle),
                ..Nested::new(page)
            };
            let mut across = vec2(-15.0, -15.0);
            across[page] = -60.0;
            let (outer, inner) = new().pan(by, from, across, false);
            if egui_page && egui_middle {
                // Nothing of the crate's runs between two areas of egui's: the
                // pan stays where it is.
                assert_eq!(outer, 0.0, "{what}");
                assert!((inner - 15.0).abs() < 0.6, "{what}: {inner}");
                continue;
            }
            assert!((outer - 60.0).abs() < 0.6, "{what}: {outer}");
            assert!(inner < 0.6, "{what}: {inner}");
            let (flung, _) = new().pan(by, from, across, true);
            assert!(flung > 70.0, "{what}: {flung}");
        }
    }
}

/// Areas in one another, the innermost the crate's and at the window's corner.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Layout {
    /// egui page > egui area that scrolls sideways > wide area.
    SideInPage,
    /// The same with a wide table.
    SideInPageTable,
    /// egui page that scrolls sideways > egui column > area that scrolls down.
    ColumnInSidePage,
    /// egui page that scrolls down, too wide for the window > area that scrolls
    /// down; an area that scrolls sideways follows it.
    TooWidePage,
    /// egui area that scrolls sideways, too tall for the window > wide area.
    TooTallSide,
    /// The crate's page > area that scrolls down, with nothing to scroll at
    /// first > wide area.
    Three,
}

struct Layered {
    sim: Sim,
    layout: Layout,
    disabled: bool,
    /// The area in the middle of [`Layout::Three`] has something to scroll.
    grown: bool,
    /// Its page has nothing to scroll.
    fits: bool,
}

/// How far each area has scrolled along its axis.
#[derive(Clone, Copy, Debug, Default)]
struct Offsets {
    page: f32,
    middle: f32,
    inner: f32,
    beside: f32,
}

impl Layered {
    /// The offsets, and whether another frame is due.
    fn frame(&mut self, events: Vec<Event>) -> (Offsets, bool) {
        let (layout, grown, disabled) = (self.layout, self.grown, self.disabled);
        let fits = self.fits;
        let (offsets, out) = self.sim.pass(events, |ui| {
            if disabled {
                ui.disable();
            }
            let mut at = Offsets::default();
            let wide = |ui: &mut Ui| {
                let area = ScrollArea::horizontal().id_salt("wide").max_width(300.0);
                let shown = area.show(ui, |ui| ui.allocate_space(vec2(900.0, 190.0)));
                shown.state.clamped_offset().x
            };
            let tall = |ui: &mut Ui| {
                let area = ScrollArea::vertical().id_salt("tall").max_height(200.0);
                let shown = area.show(ui, |ui| ui.allocate_space(vec2(290.0, 900.0)));
                shown.state.clamped_offset().y
            };
            match layout {
                Layout::SideInPage | Layout::SideInPageTable => {
                    let page = egui::ScrollArea::vertical().show(ui, |ui| {
                        let side = egui::ScrollArea::horizontal().show(ui, |ui| {
                            ui.vertical(|ui| {
                                if layout == Layout::SideInPage {
                                    at.inner = wide(ui);
                                } else {
                                    let left = ui.cursor().left();
                                    at.inner = left - wide_table(ui);
                                }
                                ui.allocate_space(vec2(1500.0, 100.0));
                            });
                        });
                        at.middle = side.state.clamped_offset().x;
                        ui.allocate_space(vec2(100.0, 3000.0));
                    });
                    at.page = page.state.clamped_offset().y;
                }
                Layout::ColumnInSidePage => {
                    let page = egui::ScrollArea::horizontal().show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            let column = egui::ScrollArea::vertical().show(ui, |ui| {
                                at.inner = tall(ui);
                                ui.allocate_space(vec2(290.0, 1500.0));
                            });
                            at.middle = column.state.clamped_offset().y;
                            ui.allocate_space(vec2(3000.0, 100.0));
                        });
                    });
                    at.page = page.state.clamped_offset().x;
                }
                Layout::TooWidePage => {
                    let page = egui::ScrollArea::vertical().show(ui, |ui| {
                        at.inner = tall(ui);
                        at.beside = wide(ui);
                        ui.allocate_space(vec2(1200.0, 1500.0));
                    });
                    at.page = page.state.clamped_offset().y;
                }
                Layout::TooTallSide => {
                    let page = egui::ScrollArea::horizontal().show(ui, |ui| {
                        ui.vertical(|ui| {
                            at.inner = wide(ui);
                            ui.allocate_space(vec2(1500.0, 1200.0));
                        });
                    });
                    at.page = page.state.clamped_offset().x;
                }
                Layout::Three => {
                    let page = ScrollArea::vertical().show(ui, |ui| {
                        let middle = ScrollArea::vertical().id_salt("middle").max_height(300.0);
                        let middle = middle.show(ui, |ui| {
                            at.inner = wide(ui);
                            ui.allocate_space(vec2(10.0, if grown { 900.0 } else { 10.0 }));
                        });
                        at.middle = middle.state.clamped_offset().y;
                        ui.allocate_space(vec2(100.0, if fits { 10.0 } else { 3000.0 }));
                    });
                    at.page = page.state.clamped_offset().y;
                }
            }
            at
        });
        let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        (offsets, delay.is_zero())
    }

    fn new(layout: Layout) -> Self {
        let by = common::Backend::Winit;
        let mut app = Self {
            sim: Sim::vega(),
            layout,
            disabled: false,
            grown: false,
            fits: false,
        };
        // egui scrolls by touch from the second one on.
        app.frame(by.touch_down(OUTSIDE));
        app.frame(by.touch_up(OUTSIDE));
        for _ in 0..4 {
            app.frame(vec![]);
        }
        app
    }

    /// The offsets after a pan by `ways` and its fling, and after how many
    /// frames all is at rest.
    fn pan(&mut self, ways: &[Vec2], fling: bool) -> (Offsets, usize) {
        let by = common::Backend::Winit;
        let from = pos2(150.0, 100.0);
        self.frame(by.touch_down(from));
        for &way in ways {
            self.frame(by.touch_move(from + way));
        }
        if !fling {
            for _ in 0..20 {
                self.frame(vec![]);
            }
        }
        self.frame(by.touch_up(from + ways[ways.len() - 1]));
        for frames in 0..600 {
            let (offsets, due) = self.frame(vec![]);
            if !due {
                return (offsets, frames);
            }
        }
        panic!("no rest");
    }
}

/// A table 900 points wide in a room of 300; where its first text is.
fn wide_table(ui: &mut Ui) -> f32 {
    use shadcn_egui::components::table::{Column, Table};
    let mut left = 0.0;
    ui.scope(|ui| {
        ui.set_max_width(300.0);
        let columns = [Column::exact(300.0), Column::exact(600.0)];
        Table::new().columns(columns).show(ui, |t| {
            for _ in 0..5 {
                t.row().show(|r| {
                    left = r.text("a").expect("shown").rect.left();
                    r.text("b");
                });
            }
        });
    });
    left
}

/// egui does not tell which way its areas scroll: one that fills its view the
/// other way too does not keep a pan from the page around it.
#[test]
fn a_pan_passes_an_egui_area_that_scrolls_the_other_way() {
    for (layout, page) in [
        (Layout::SideInPage, 1),
        (Layout::SideInPageTable, 1),
        (Layout::ColumnInSidePage, 0),
    ] {
        let ways = [20.0, 40.0, 80.0].map(|a| {
            let mut way = Vec2::ZERO;
            way[page] = -a;
            way
        });
        let start = Layered::new(layout).frame(vec![]).0;
        let (held, _) = Layered::new(layout).pan(&ways, false);
        assert!((held.page - 80.0).abs() < 0.6, "{layout:?}: {held:?}");
        assert_eq!((held.middle, held.inner), (0.0, start.inner), "{layout:?}");
        let (flung, _) = Layered::new(layout).pan(&ways, true);
        assert!(flung.page > 200.0, "{layout:?}: {flung:?}");
        assert_eq!(
            (flung.middle, flung.inner),
            (0.0, start.inner),
            "{layout:?}"
        );
    }
}

/// A pan that moves nothing around goes back to the area, which then stands
/// where the finger is; a fling that moves nothing lets the window rest.
#[test]
fn a_pan_that_moves_nothing_around_comes_back() {
    for (layout, own, disabled) in [
        (Layout::TooWidePage, 1, false),
        (Layout::TooWidePage, 1, true),
        (Layout::TooTallSide, 0, false),
        (Layout::TooTallSide, 0, true),
    ] {
        let new = || {
            let mut app = Layered::new(layout);
            app.disabled = disabled;
            app.frame(vec![]);
            app
        };
        let layout = (layout, disabled);
        let way = |along: f32, across: f32| {
            let mut way = Vec2::splat(-across);
            way[own] = -along;
            way
        };
        let slanted = [(2.0, 7.0), (20.0, 10.0), (60.0, 12.0), (120.0, 14.0)];
        let slanted = slanted.map(|(along, across)| way(along, across));
        let (held, _) = new().pan(&slanted, false);
        assert!((held.inner - 120.0).abs() < 0.6, "{layout:?}: {held:?}");
        assert_eq!(held.page, 0.0, "{layout:?}");
        // The area next to it that does scroll that way stays, but for the
        // pixel that asks.
        assert!(held.beside <= 1.0, "{layout:?}: {held:?}");
        let (flung, _) = new().pan(&slanted, true);
        assert!(flung.inner > 500.0, "{layout:?}: {flung:?}");
        // The finger leaves in the frame after the one that told its way.
        let (flicked, _) = new().pan(&[way(10.0, 40.0)], true);
        assert!(flicked.inner >= 10.0, "{layout:?}: {flicked:?}");

        let across = [20.0, 40.0, 80.0].map(|a| way(0.0, a));
        let (flung, frames) = new().pan(&across, true);
        assert_eq!((flung.page, flung.inner), (0.0, 0.0), "{layout:?}");
        assert!(frames < 20, "{layout:?}: {frames} frames for nothing");
    }
}

/// At the end of the page a pan stays in the area, as in the browser.
#[test]
fn a_page_at_its_end_takes_no_pan() {
    let mut app = Layered::new(Layout::Three);
    let slanted = [(2.0, -7.0), (20.0, -10.0), (60.0, -12.0), (120.0, -14.0)];
    let (held, _) = app.pan(&slanted.map(|(x, y)| vec2(-x, -y)), false);
    assert_eq!((held.page, held.inner), (0.0, 120.0));
    let (_, frames) = Layered::new(Layout::Three).pan(&[vec2(0.0, 40.0), vec2(0.0, 80.0)], true);
    assert!(frames < 20, "{frames} frames for nothing");
}

/// A finger that starts towards the end the page is at and turns back without
/// leaving the glass scrolls the page, as in the browser.
#[test]
fn a_pan_that_turns_back_scrolls_the_page() {
    let from = pos2(150.0, 180.0);
    for page in [0, 1] {
        for (egui_page, disabled) in [(false, false), (true, false), (false, true)] {
            for by in [common::Backend::Winit, common::Backend::Web] {
                for turn in [3.0, 9.0, 30.0] {
                    let mut app = Nested {
                        egui_page,
                        disabled,
                        ..Nested::new(page)
                    };
                    app.frame(by.touch_down(OUTSIDE));
                    app.frame(by.touch_up(OUTSIDE));
                    app.frame(vec![]);
                    let ways = [turn / 2.0, turn, 0.0, -20.0, -40.0, -60.0, -80.0, -100.0];
                    let ways = ways.map(|way| {
                        let mut to = Vec2::ZERO;
                        to[page] = way;
                        to
                    });
                    app.drag(by, from, &ways, false);
                    let (outer, inner, _) = app.rest();
                    let what = format!(
                        "page {page}, egui {egui_page}, disabled {disabled}, {turn}, {by:?}"
                    );
                    assert!((outer - 100.0).abs() < 0.6, "{what}: {outer}");
                    assert_eq!(inner, 0.0, "{what}");
                }
            }
        }
    }
}

/// One gesture and its fling move one area, also when another one nearer gets
/// something to scroll meanwhile.
#[test]
fn a_pan_stays_with_the_area_it_began_with() {
    let by = common::Backend::Winit;
    let from = pos2(150.0, 180.0);
    let at = |step: usize| from - vec2(0.0, 10.0 * step as f32);
    for grows_at in [4, 100] {
        let mut app = Layered::new(Layout::Three);
        app.frame(by.touch_down(from));
        for step in 1..=8 {
            app.grown |= step == grows_at;
            app.frame(by.touch_move(at(step)));
        }
        app.frame(by.touch_up(at(8)));
        app.frame(vec![]);
        app.grown = true;
        for _ in 0..300 {
            app.frame(vec![]);
        }
        let (end, due) = app.frame(vec![]);
        assert!(!due);
        assert_eq!((end.middle, end.inner), (0.0, 0.0), "{grows_at}");
        assert!(end.page > 200.0, "{grows_at}: {end:?}");
    }
}

/// A pan goes on where the area it moved has nothing to scroll any more: with
/// the next one around, or in the area the finger is on.
#[test]
fn a_pan_outlives_the_overflow_of_the_area_it_moved() {
    let by = common::Backend::Winit;
    let from = pos2(150.0, 180.0);
    let at = |step: usize| from - vec2(5.0, 10.0) * step as f32;
    for shrinks_at in [1, 2, 5] {
        for page in [false, true] {
            let mut app = Layered::new(Layout::Three);
            app.grown = !page;
            app.frame(vec![]);
            app.frame(vec![]);
            app.frame(by.touch_down(from));
            for step in 1..=10 {
                if step == shrinks_at {
                    (app.grown, app.fits) = (false, page);
                }
                app.frame(by.touch_move(at(step)));
            }
            let mut end = Offsets::default();
            for _ in 0..20 {
                end = app.frame(vec![]).0;
            }
            let what = format!("{shrinks_at}, page {page}: {end:?}");
            if page {
                assert!((end.inner - 50.0).abs() < 0.6, "{what}");
            } else {
                assert!(end.page > 15.0 && end.inner == 0.0, "{what}");
            }
        }
    }
}

/// The area is there for a finger that goes down in the frame after a pan
/// that went to the page.
#[test]
fn a_touch_right_after_a_pan_passed_on_reaches_the_area() {
    let by = common::Backend::Winit;
    let from = pos2(150.0, 180.0);
    for disabled in [false, true] {
        let mut app = Nested {
            disabled,
            ..Nested::new(1)
        };
        app.pan(by, OUTSIDE, Vec2::ZERO, false);
        app.drag(by, from, &[vec2(0.0, -10.0), vec2(0.0, -20.0)], false);
        // Above the bar at the area's lower edge.
        let from = pos2(150.0, 140.0);
        app.drag(by, from, &[vec2(-20.0, 0.0), vec2(-60.0, 0.0)], false);
        let (page, inner, _) = app.rest();
        assert!((page - 20.0).abs() < 0.6, "disabled {disabled}: {page}");
        assert!((inner - 60.0).abs() < 0.6, "disabled {disabled}: {inner}");
    }
}

/// A new touch stops the page, and one that sticks to its end lets go.
#[test]
fn a_pan_passed_on_acts_as_one_of_the_page() {
    let by = common::Backend::Winit;
    let from = pos2(150.0, 180.0);
    let mut app = Nested::new(1);
    app.frame(by.touch_down(OUTSIDE));
    app.frame(by.touch_up(OUTSIDE));
    app.frame(vec![]);
    app.frame(by.touch_down(from));
    for step in 1..=5 {
        app.frame(by.touch_move(from - vec2(0.0, 12.0 * step as f32)));
    }
    app.frame(by.touch_up(from - vec2(0.0, 60.0)));
    app.frame(vec![]);
    // Beside the area inside.
    app.frame(by.touch_down(pos2(275.0, 150.0)));
    app.frame(by.touch_up(pos2(275.0, 150.0)));
    app.frame(vec![]);
    let held = app.frame(vec![]).0;
    for _ in 0..10 {
        app.frame(vec![]);
    }
    assert!(held > 60.0);
    assert_eq!(app.frame(vec![]).0, held);

    let mut app = Nested {
        stick: true,
        ..Nested::new(1)
    };
    let mut end = 0.0;
    for _ in 0..5 {
        end = app.frame(vec![]).0;
    }
    assert!(end > 900.0);
    // Back to where the area inside is in view, then by a pan from it.
    let ground = pos2(275.0, 100.0);
    for _ in 0..12 {
        app.pan(by, ground, vec2(0.0, 90.0), false);
    }
    assert_eq!(app.frame(vec![]).0, 0.0);
    let (page, _) = app.pan(by, from, vec2(0.0, -60.0), false);
    assert!((page - 60.0).abs() < 0.6, "{page}");
    let (page, _) = app.pan(by, pos2(150.0, 100.0), vec2(0.0, 30.0), false);
    assert!((page - 30.0).abs() < 0.6, "{page}");
}

/// Without a page around it an area takes its share of every pan.
#[test]
fn a_touch_pan_across_an_area_alone_stays_in_it() {
    let by = common::Backend::Winit;
    let mut sim = Sim::vega();
    let from = pos2(150.0, 180.0);
    let mut frames = vec![by.touch_down(OUTSIDE), by.touch_up(OUTSIDE), vec![]];
    frames.push(by.touch_down(from));
    for step in 1..=5 {
        frames.push(by.touch_move(from - vec2(4.0, 12.0) * step as f32));
    }
    let wide = |ui: &mut Ui| place(ui, ScrollArea::horizontal(), block(vec2(1000.0, 200.0)));
    let offsets = frames.into_iter().map(|events| sim.pass(events, wide).0.x);
    assert_eq!(offsets.last(), Some(20.0));
}

/// A tap on a button in the area clicks, and a slider keeps its drag.
#[test]
fn taps_and_sliders_in_an_area_across_the_page() {
    let by = common::Backend::Winit;
    let mut app = Nested::new(1);
    let (button, slider) = (pos2(170.0, 65.0), pos2(170.0, 105.0));
    assert_eq!(app.pan(by, button, Vec2::ZERO, true), (0.0, 0.0));
    assert_eq!(app.clicks, 1);
    // A pan from the button is no click.
    let (page, _) = app.pan(by, button, vec2(0.0, -40.0), false);
    assert!((page - 40.0).abs() < 0.6, "{page}");
    assert_eq!(app.clicks, 1);
    let mut app = Nested::new(1);
    let offsets = app.pan(by, slider, vec2(30.0, -40.0), false);
    assert_eq!(offsets, (0.0, 0.0));
    assert!(app.slider > 0.0);
}

/// Chrome's scroller stops at its edge: a touch pan past the start, and
/// the fling it leaves, never move the content past it (egui 0.37's
/// rubber band would), in an enabled and in a disabled `Ui`.
#[test]
fn a_touch_pan_past_the_edge_does_not_stretch() {
    for disabled in [false, true] {
        let mut sim = Sim::vega();
        let mut area = move |ui: &mut Ui| {
            if disabled {
                ui.disable();
            }
            ui.scope_builder(egui::UiBuilder::new().max_rect(AREA), |ui| {
                ScrollArea::vertical()
                    .max_height(AREA.height())
                    .auto_shrink(false)
                    .show(ui, block(vec2(200.0, 1000.0)))
                    .state
                    .unclamped_offset()
            })
            .inner
        };
        let from = pos2(150.0, 100.0);
        let touch = Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(0),
            phase: egui::TouchPhase::Start,
            pos: from,
            force: None,
        };
        let mut offsets = vec![sim.pass(vec![touch], &mut area).0];
        offsets.push(sim.pass(moved(from), &mut area).0);
        offsets.push(sim.pass(common::pointer_down(from), &mut area).0);
        // Down: the content would follow the finger past its start.
        for e in common::pointer_path(from, from + vec2(0.0, 80.0), 4) {
            offsets.push(sim.pass(vec![e], &mut area).0);
        }
        offsets.push(
            sim.pass(common::pointer_up(from + vec2(0.0, 80.0)), &mut area)
                .0,
        );
        for _ in 0..10 {
            offsets.push(sim.pass(vec![], &mut area).0);
        }
        assert!(
            offsets.iter().all(|o| o.y == 0.0),
            "disabled {disabled}: {offsets:?}"
        );
    }
}

/// The number of accessibility nodes a pass reported.
fn node_count(out: &egui::FullOutput) -> usize {
    out.platform_output
        .accesskit_update
        .as_ref()
        .map_or(0, |u| u.nodes.len())
}

/// A disabled area that does not overflow reports the same nodes as an
/// enabled one: nothing in it takes input.
#[test]
fn a_disabled_area_without_overflow_adds_no_node() {
    let count = |disabled: bool| {
        let mut sim = Sim::vega();
        sim.ctx.enable_accesskit();
        let mut add = move |ui: &mut Ui| {
            if disabled {
                ui.disable();
            }
            place(ui, ScrollArea::vertical(), block(vec2(200.0, 150.0)))
        };
        sim.pass(vec![], &mut add);
        node_count(&sim.pass(vec![], &mut add).1)
    };
    assert_eq!(count(true), count(false));
}

/// The browser scrolls an element that takes focus into view, centred.
#[test]
fn a_focused_widget_is_scrolled_into_view() {
    let mut sim = Sim::vega();
    let mut rects = [Rect::NOTHING; 10];
    let mut ids = [egui::Id::NULL; 10];
    let mut area = |ui: &mut Ui| {
        place(ui, ScrollArea::vertical(), |ui| {
            for i in 0..10 {
                let r = ui.add_sized(vec2(100.0, 50.0), egui::Button::new(format!("b{i}")));
                rects[i] = r.rect;
                ids[i] = r.id;
            }
        })
    };
    sim.pass(vec![], &mut area);
    // Tab to b0..b5; b5 starts below the 200 px viewport.
    for _ in 0..6 {
        sim.pass(tab(), &mut area);
        sim.pass(vec![], &mut area);
    }
    let (offset, _) = sim.pass(vec![], &mut area);
    drop(area);
    assert_eq!(sim.ctx.memory(|m| m.focused()), Some(ids[5]));
    assert!(offset.y > 0.0, "scrolled");
    assert!(AREA.contains_rect(rects[5]), "b5 at {:?}", rects[5]);
    assert!(
        (rects[5].center().y - AREA.center().y).abs() < 1.0,
        "centred: {:?}",
        rects[5]
    );
}

/// A widget that covers the view along an axis is as much in view there as
/// it can be: taking focus scrolls the other axis only.
#[test]
fn a_focused_widget_that_covers_the_view_scrolls_the_other_axis_only() {
    for (at, size, want) in [
        // Centred: 300 + 50 / 2 - 200 / 2.
        (vec2(0.0, 300.0), vec2(1000.0, 50.0), vec2(0.0, 225.0)),
        (vec2(300.0, 0.0), vec2(50.0, 1000.0), vec2(225.0, 0.0)),
        (vec2(0.0, 20.0), vec2(1000.0, 50.0), Vec2::ZERO),
        (Vec2::ZERO, vec2(1000.0, 1000.0), Vec2::ZERO),
    ] {
        let mut sim = Sim::vega();
        let mut area = |ui: &mut Ui| {
            place(ui, ScrollArea::both(), |ui| {
                let min = ui.allocate_space(vec2(1000.0, 1000.0)).1.min;
                let rect = Rect::from_min_size(min + at, size);
                ui.interact(rect, egui::Id::unique("widget"), egui::Sense::click());
            })
        };
        sim.pass(vec![], &mut area);
        sim.pass(tab(), &mut area);
        for _ in 0..3 {
            sim.pass(vec![], &mut area);
        }
        let (offset, _) = sim.pass(vec![], &mut area);
        let focused = sim.ctx.memory(|m| m.focused());
        assert_eq!(focused, Some(egui::Id::unique("widget")));
        assert!((offset - want).length() < 0.1, "{offset:?}, not {want:?}");
    }
}

/// A focused widget in an area that is itself partly out of a page: the page
/// scrolls to a small widget, and for one that covers the inner area's view,
/// to that view. An inner area in full view leaves the page where it is.
#[test]
fn a_page_scrolls_to_a_focused_widget_in_an_area_it_cuts() {
    // Along the axis: where the inner area of 100 points begins, the
    // widget's length, and the offsets of the page of 200 points and of the
    // inner area.
    for (at, length, want, want_inner) in [
        // The inner area first centres a small widget in the strip that
        // shows, here of 10 points: 40 / 2 - 10 / 2. Then the page centres
        // it: 190 + 40 / 2 - 15 - 200 / 2.
        (190.0, 40.0, 95.0, 15.0),
        (170.0, 40.0, 85.0, 5.0),
        // The inner area centred: 190 + 100 / 2 - 200 / 2.
        (190.0, 150.0, 140.0, 0.0),
        (190.0, 1000.0, 140.0, 0.0),
        (400.0, 1000.0, 350.0, 0.0),
        (50.0, 40.0, 0.0, 0.0),
        (50.0, 1000.0, 0.0, 0.0),
    ] {
        for d in 0..2 {
            let along = |main: f32, cross: f32| {
                let mut v = Vec2::splat(cross);
                v[d] = main;
                v
            };
            let mut sim = Sim::vega();
            let mut area = |ui: &mut Ui| {
                let mut inner = Vec2::ZERO;
                let page = place(ui, ScrollArea::both(), |ui| {
                    let min = ui.allocate_space(vec2(1000.0, 1000.0)).1.min;
                    let room = Rect::from_min_size(min + along(at, 0.0), Vec2::splat(100.0));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
                        let area = [ScrollArea::horizontal(), ScrollArea::vertical()][d].clone();
                        let out = area.auto_shrink(false).show(ui, |ui| {
                            let min = ui.allocate_space(along(1000.0, 50.0)).1.min;
                            let rect = Rect::from_min_size(min, along(length, 50.0));
                            ui.interact(rect, egui::Id::unique("widget"), egui::Sense::click());
                        });
                        inner = out.state.clamped_offset();
                    });
                });
                (page, inner)
            };
            sim.pass(vec![], &mut area);
            sim.pass(tab(), &mut area);
            for _ in 0..8 {
                sim.pass(vec![], &mut area);
            }
            let ((page, inner), _) = sim.pass(vec![], &mut area);
            let what = format!("axis {d}, area at {at}, widget of {length}");
            assert!((page - along(want, 0.0)).length() < 0.1, "{what}: {page:?}");
            let off = (inner - along(want_inner, 0.0)).length();
            assert!(off < 0.1, "{what}: inner {inner:?}");
        }
    }
}

/// A focused widget higher than the sideways scrolling area it is in, which
/// cuts it off for good: the page scrolls to the part that area can show.
#[test]
fn a_page_scrolls_to_what_an_area_shows_of_a_higher_widget() {
    // The inner area is 150..250 on the page of 200 points. Where the widget
    // begins in it, where the page is, and where it goes.
    for (at, from, want) in [
        // The part shown, 170..250, centred.
        (20.0, 0.0, 110.0),
        // The widget covers the page, but shows only 50 points.
        (0.0, 200.0, 100.0),
        // The inner area is in full view.
        (0.0, 80.0, 80.0),
    ] {
        let mut sim = Sim::vega();
        let mut area = |ui: &mut Ui| {
            place(ui, ScrollArea::vertical(), |ui| {
                let min = ui.allocate_space(vec2(200.0, 1000.0)).1.min;
                let room = Rect::from_min_size(min + vec2(0.0, 150.0), vec2(200.0, 100.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
                    ScrollArea::horizontal().auto_shrink(false).show(ui, |ui| {
                        let min = ui.allocate_space(vec2(1000.0, 50.0)).1.min;
                        let rect = Rect::from_min_size(min + vec2(0.0, at), vec2(50.0, 455.0));
                        ui.interact(rect, egui::Id::unique("widget"), egui::Sense::click());
                    });
                });
            })
        };
        sim.pass(vec![], &mut area);
        sim.pass(moved(INSIDE), &mut area);
        sim.pass(vec![wheel(-from)], &mut area);
        for _ in 0..60 {
            sim.pass(vec![], &mut area);
        }
        let (start, _) = sim.pass(vec![], &mut area);
        assert!((start.y - from).abs() < 0.5, "{start:?}, not {from}");
        sim.pass(tab(), &mut area);
        for _ in 0..8 {
            sim.pass(vec![], &mut area);
        }
        let (offset, _) = sim.pass(vec![], &mut area);
        let what = format!("widget at {at}, page from {from}");
        assert!((offset.y - want).abs() < 0.6, "{what}: {offset:?}");
    }
}

/// A widget that is already in full view when it takes focus stays put.
#[test]
fn a_visible_focused_widget_does_not_scroll() {
    let mut sim = Sim::vega();
    let mut area = |ui: &mut Ui| {
        place(ui, ScrollArea::vertical(), |ui| {
            for i in 0..10 {
                ui.add_sized(vec2(100.0, 50.0), egui::Button::new(format!("b{i}")));
            }
        })
    };
    sim.pass(vec![], &mut area);
    // b0..b2: b2 sits below the centre, in full view.
    for _ in 0..3 {
        sim.pass(tab(), &mut area);
        sim.pass(vec![], &mut area);
    }
    let (offset, _) = sim.pass(vec![], &mut area);
    assert_eq!(offset.y, 0.0);
}

/// The controls of [`Partly`], by the way they take the focus.
#[derive(Clone, Copy, Debug)]
enum Control {
    Button,
    Checkbox,
    Input,
}

/// Where a pass of [`Partly`] calls `focus_without_scroll`.
#[derive(Clone, Copy, Debug)]
enum Refocus {
    /// Right after the control, inside the areas.
    Inside,
    /// After the areas have ended.
    After,
}

/// Rows of 60 px in the 200 px viewport, each control 12 px into its row:
/// the fourth is cut at the viewport's lower edge. A button outside the
/// area focuses the fourth row's control. `nested` puts the rows' area
/// into a second, outer one.
struct Partly {
    sim: Sim,
    control: Control,
    nested: bool,
    /// The fourth row's control and the button outside, as last placed.
    rect: Rect,
    outside: Rect,
    clicked: u32,
    /// The next pass gives the fourth row's control the focus without a
    /// scroll.
    refocus: Option<Refocus>,
}

impl Partly {
    fn new(control: Control, nested: bool) -> Self {
        let mut p = Partly {
            sim: Sim::vega(),
            control,
            nested,
            rect: Rect::NOTHING,
            outside: Rect::NOTHING,
            clicked: 0,
            refocus: None,
        };
        for _ in 0..3 {
            p.pass(vec![]);
        }
        p
    }

    /// The offsets of the inner and the outer area after one pass, and the
    /// focused widget being the fourth row's control.
    fn pass(&mut self, events: Vec<Event>) -> (f32, f32, bool) {
        use shadcn_egui::components::{button::Button, checkbox::Checkbox, input::Input};
        let (control, nested, refocus) = (self.control, self.nested, self.refocus.take());
        let (rect, outside, clicked) = (&mut self.rect, &mut self.outside, &mut self.clicked);
        let ((inner, outer, focused), _) = self.sim.pass(events, |ui| {
            let mut target = egui::Id::NULL;
            let mut trigger = None;
            let mut rows = |ui: &mut Ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                for i in 0..10 {
                    let row = Rect::from_min_size(ui.cursor().min, vec2(180.0, 60.0));
                    let place = row.with_min_y(row.top() + 12.0);
                    let r = ui
                        .scope_builder(egui::UiBuilder::new().max_rect(place), |ui| match control {
                            Control::Button => ui.add(Button::new(format!("b{i}"))),
                            Control::Checkbox => ui.add(Checkbox::new(&mut false)),
                            Control::Input => {
                                ui.add(Input::new(&mut String::new()).id_salt(("i", i)))
                            }
                        })
                        .inner;
                    ui.advance_cursor_after_rect(row);
                    if i == 3 {
                        (*rect, target) = (r.rect, r.id);
                        *clicked += u32::from(r.clicked());
                        if matches!(refocus, Some(Refocus::Inside)) {
                            focus_without_scroll(&r);
                        }
                        trigger = Some(r);
                    }
                }
            };
            let mut outer = 0.0;
            let inner = if nested {
                let mut inner = 0.0;
                outer = place(ui, ScrollArea::vertical().id_salt("outer"), |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    inner = ScrollArea::vertical()
                        .id_salt("inner")
                        .max_height(250.0)
                        .auto_shrink(false)
                        .show(ui, &mut rows)
                        .state
                        .clamped_offset()
                        .y;
                    ui.allocate_space(vec2(100.0, 400.0));
                })
                .y;
                inner
            } else {
                place(ui, ScrollArea::vertical(), &mut rows).y
            };
            if let (Some(Refocus::After), Some(r)) = (refocus, &trigger) {
                focus_without_scroll(r);
            }
            let at = Rect::from_min_size(pos2(400.0, 50.0), vec2(120.0, 40.0));
            let r = ui.put(at, Button::new("focus it"));
            *outside = r.rect;
            if r.clicked() {
                ui.memory_mut(|m| m.request_focus(target));
            }
            (inner, outer, ui.memory(|m| m.focused()) == Some(target))
        });
        (inner, outer, focused)
    }

    /// A point of the control inside the viewport.
    fn visible(&self) -> Pos2 {
        let shown = self.rect.intersect(AREA);
        assert!(shown.height() > 2.0, "{:?} partly shown", self.rect);
        assert!(!AREA.contains_rect(self.rect), "{:?} partly cut", self.rect);
        pos2(self.rect.left() + 8.0, shown.center().y)
    }

    /// The offsets some passes later, when every scroll has run.
    fn settle(&mut self) -> (f32, f32, bool) {
        for _ in 0..4 {
            self.pass(vec![]);
        }
        self.pass(vec![])
    }
}

/// A click on a control the viewport cuts leaves the content where it is,
/// as in the browser, so the control stays under the pointer (#67): in
/// every pass from the press to well after the release, and the next Tab
/// does not make up for it.
#[test]
fn a_click_on_a_cut_control_does_not_scroll() {
    for nested in [false, true] {
        for control in [Control::Button, Control::Checkbox, Control::Input] {
            for one_pass in [false, true] {
                let case = format!("{control:?}, nested {nested}, one pass {one_pass}");
                let mut p = Partly::new(control, nested);
                let at = p.visible();
                let mut passes = vec![];
                if one_pass {
                    passes.push(p.pass(common::click(at)));
                } else {
                    passes.push(p.pass(common::pointer_down(at)));
                    passes.push(p.pass(vec![]));
                    passes.push(p.pass(common::pointer_up(at)));
                }
                for _ in 0..4 {
                    passes.push(p.pass(vec![]));
                }
                assert!(passes.last().expect("passes").2, "{case}: focused");
                assert_eq!(p.clicked, 1, "{case}: clicked");
                for (i, o) in passes.iter().enumerate() {
                    assert_eq!((o.0, o.1), (0.0, 0.0), "{case}: pass {i}");
                }
            }
        }
    }
}

/// Focus that does not come from a press on the control itself scrolls it
/// into view: Tab, and a click on another control that focuses it. A
/// button held down elsewhere changes nothing.
#[test]
fn focus_from_elsewhere_scrolls_a_cut_control_into_view() {
    for nested in [false, true] {
        for control in [Control::Button, Control::Checkbox, Control::Input] {
            for by_click in [false, true] {
                let case = format!("{control:?}, nested {nested}, by click {by_click}");
                let mut p = Partly::new(control, nested);
                p.visible();
                if by_click {
                    let at = p.outside.center();
                    p.pass(common::pointer_down(at));
                    p.pass(common::pointer_up(at));
                } else {
                    for _ in 0..4 {
                        p.pass(tab());
                        p.pass(vec![]);
                    }
                }
                let (inner, outer, focused) = p.settle();
                assert!(focused, "{case}: focused");
                assert!(inner + outer > 0.0, "{case}: scrolled");
                assert!(AREA.contains_rect(p.rect), "{case}: {:?}", p.rect);
            }
        }
    }
}

/// egui counts the passes of a closed window from 0 when it opens again. A
/// focus scroll before the window closed does not hold back the one after:
/// the control comes into view, and the window rests once it has.
#[test]
fn focus_scrolls_in_a_window_that_opens_again() {
    use std::cell::{Cell, RefCell};
    let child = egui::ViewportId::from_hash_of("scroll_area_window");
    let mut sim = Sim::vega();
    // As eframe runs an immediate viewport: a pass of its own inside the
    // parent's pass.
    sim.ctx.set_embed_viewports(false);
    egui::Context::set_immediate_viewport_renderer(|ctx, mut viewport| {
        let id = viewport.ids.this;
        let input = egui::RawInput {
            viewport_id: id,
            viewports: [(id, egui::ViewportInfo::default())].into_iter().collect(),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, common::PASS_WINDOW)),
            ..Default::default()
        };
        ctx.run_ui(input, |ui| (viewport.viewport_ui_cb)(ui))
            .drop_without_applying_deltas();
    });

    #[derive(Clone, Copy, PartialEq)]
    enum Act {
        None,
        Focus,
        /// Back to the top, without the focus.
        Reset,
    }
    let act = Cell::new(Act::None);
    // The offset and the control's place.
    let state = Cell::new((0.0, Rect::NOTHING));
    // What asked for the window's pass.
    let causes = RefCell::new(Vec::new());
    let mut pass = |open: bool, next: Act| {
        act.set(next);
        sim.pass(vec![], |ui| {
            if !open {
                return;
            }
            let builder = egui::ViewportBuilder::default();
            ui.ctx().show_viewport_immediate(child, builder, |ui, _| {
                *causes.borrow_mut() = ui.ctx().repaint_causes();
                let mut rect = Rect::NOTHING;
                let offset = place(ui, ScrollArea::vertical(), |ui| {
                    if act.get() == Act::Reset {
                        let none = egui::style::ScrollAnimation::none();
                        ui.scroll_with_delta_animation(vec2(0.0, 1000.0), none);
                    }
                    ui.add_space(300.0);
                    let r = ui.button("Save");
                    match act.get() {
                        Act::Focus => r.request_focus(),
                        Act::Reset => r.surrender_focus(),
                        Act::None => {}
                    }
                    ui.add_space(500.0);
                    rect = r.rect;
                });
                state.set((offset.y, rect));
            });
        });
        sim.ctx.cumulative_pass_nr_for(child)
    };
    let mut opening = |waits: usize| {
        for _ in 0..waits {
            pass(true, Act::None);
        }
        assert_eq!(state.get().0, 0.0, "at the top");
        let at = pass(true, Act::Focus);
        for _ in 0..5 {
            pass(true, Act::None);
        }
        let (offset, rect) = state.get();
        let asks = causes.borrow().iter().any(|c| {
            let file = c.file.replace('\\', "/");
            file.ends_with("components/scroll_area.rs")
        });
        pass(true, Act::Reset);
        for _ in 0..3 {
            pass(true, Act::None);
        }
        // Closed: egui forgets the window and its pass count.
        pass(false, Act::None);
        assert_eq!(pass(false, Act::None), 0, "egui forgot the window");
        (at, offset, rect, asks)
    };
    let (first, offset, rect, _) = opening(40);
    assert!(offset > 0.0 && AREA.contains_rect(rect), "first: {rect:?}");
    let (second, offset, rect, asks) = opening(3);
    assert!(second < first, "the count starts again: {first}, {second}");
    let shown = offset > 0.0 && AREA.contains_rect(rect);
    assert!(
        shown && !asks,
        "again: {rect:?}, still asks for passes: {asks}"
    );
}

/// `focus_without_scroll` leaves a cut control where it is (#74), in one
/// area and in nested ones, called inside the areas or after them, in a
/// pass without input and in the pass of a click on something else.
#[test]
fn focus_without_scroll_leaves_a_cut_control_in_place() {
    for nested in [false, true] {
        for control in [Control::Button, Control::Checkbox, Control::Input] {
            for refocus in [Refocus::Inside, Refocus::After] {
                for click in [false, true] {
                    let case = format!("{control:?}, nested {nested}, {refocus:?}, click {click}");
                    let mut p = Partly::new(control, nested);
                    p.visible();
                    let mut events = vec![];
                    if click {
                        // Nothing lies there: only the pointer's release.
                        p.pass(common::pointer_down(pos2(500.0, 350.0)));
                        events = common::pointer_up(pos2(500.0, 350.0));
                    }
                    p.refocus = Some(refocus);
                    let mut passes = vec![p.pass(events)];
                    for _ in 0..5 {
                        passes.push(p.pass(vec![]));
                    }
                    for (i, o) in passes.iter().enumerate() {
                        assert_eq!(*o, (0.0, 0.0, true), "{case}: pass {i}");
                    }
                }
            }
        }
    }
}

/// `focus_without_scroll` counts for the focus it gives only: when the
/// focus leaves the control and comes back by Tab or by the program, the
/// control is scrolled into view.
#[test]
fn a_later_focus_scrolls_again() {
    for nested in [false, true] {
        for by_tab in [false, true] {
            let case = format!("nested {nested}, by tab {by_tab}");
            let mut p = Partly::new(Control::Button, nested);
            p.refocus = Some(Refocus::Inside);
            p.pass(vec![]);
            assert_eq!(p.settle(), (0.0, 0.0, true), "{case}");
            if by_tab {
                // To the third control, in full view, and back.
                p.pass(common::key_with(Modifiers::SHIFT, Key::Tab));
                assert_eq!(p.settle(), (0.0, 0.0, false), "{case}: away");
                p.pass(tab());
            } else {
                let at = p.outside.center();
                p.pass(common::pointer_down(at));
                p.pass(common::pointer_up(at));
            }
            let (inner, outer, focused) = p.settle();
            assert!(focused, "{case}: focused");
            assert!(inner + outer > 0.0, "{case}: scrolled");
            assert!(AREA.contains_rect(p.rect), "{case}: {:?}", p.rect);
        }
    }
}

/// A popover that closes by Escape gives the focus back to its trigger,
/// which the viewport cuts, and the page stays (#74).
#[test]
fn focus_that_returns_from_a_popover_does_not_scroll() {
    use shadcn_egui::components::{input::Input, popover::Popover};

    /// The scroll offset and the place and id of the trigger.
    fn page(ui: &mut Ui, scroll: f32) -> (f32, Rect, egui::Id) {
        let area = ScrollArea::vertical().auto_shrink([false, false]);
        let shown = area.show(ui, |ui| {
            if scroll != 0.0 {
                let none = egui::style::ScrollAnimation::none();
                ui.scroll_with_delta_animation(vec2(0.0, -scroll), none);
            }
            ui.add_space(500.0);
            let trigger = ui.button("Open");
            let was_open = egui::Popup::is_any_open(ui.ctx());
            Popover::new(&trigger).show(|ui| {
                ui.add(Input::new(&mut String::new())).request_focus();
            });
            if was_open && !egui::Popup::is_any_open(ui.ctx()) {
                focus_without_scroll(&trigger);
            }
            ui.add_space(1000.0);
            (trigger.rect, trigger.id)
        });
        (shown.state.clamped_offset().y, shown.inner.0, shown.inner.1)
    }

    let mut sim = Sim::vega();
    sim.pass(vec![], |ui| page(ui, 0.0));
    // The upper half of the trigger is above the viewport.
    let ((_, trigger, _), _) = sim.pass(vec![], |ui| page(ui, 0.0));
    sim.pass(vec![], |ui| page(ui, trigger.center().y));
    let mut settle = |events: Vec<Event>| {
        sim.pass(events, |ui| page(ui, 0.0));
        for _ in 0..4 {
            sim.pass(vec![], |ui| page(ui, 0.0));
        }
        let (state, _) = sim.pass(vec![], |ui| page(ui, 0.0));
        let open = egui::Popup::is_any_open(&sim.ctx);
        (state, open, sim.ctx.memory(|m| m.focused()))
    };
    let ((before, trigger, id), ..) = settle(vec![]);
    assert!(trigger.top() < 0.0 && trigger.bottom() > 2.0, "{trigger:?}");
    let at = pos2(trigger.center().x, trigger.bottom() / 2.0);
    let ((offset, ..), open, focused) = settle(common::click(at));
    assert!(open, "opened");
    assert_ne!(focused, Some(id), "the field has the focus");
    assert_eq!(offset, before, "it opened");
    let ((offset, ..), open, focused) = settle(common::key(Key::Escape));
    assert!(!open, "closed");
    assert_eq!(focused, Some(id), "the trigger has the focus");
    assert_eq!(offset, before, "it closed");
}

#[test]
fn the_default_id_is_egui_s() {
    let mut sim = Sim::vega();
    let (ids, _) = sim.pass(vec![], |ui| {
        let ours = ScrollArea::vertical().id_salt("list").show(ui, |_| ()).id;
        let ours_default = ScrollArea::vertical().show(ui, |_| ()).id;
        (
            ours,
            ui.make_persistent_id(egui::IdSalt::new("list")),
            ours_default,
            ui.make_persistent_id(egui::IdSalt::new("scroll_area")),
        )
    });
    assert_eq!(ids.0, ids.1);
    assert_eq!(ids.2, ids.3);
}

/// `show_rows` hands the content egui's row range for the offset.
#[test]
fn show_rows_passes_egui_s_range() {
    let mut ranges = Vec::new();
    for ours in [true, false] {
        let mut sim = Sim::vega();
        let mut range = 0..0;
        let mut rows = |ui: &mut Ui| {
            ui.scope_builder(egui::UiBuilder::new().max_rect(AREA), |ui| {
                let add = |ui: &mut Ui, rows: std::ops::Range<usize>| {
                    for _ in rows.clone() {
                        ui.allocate_space(vec2(100.0, 20.0));
                    }
                    range = rows;
                };
                if ours {
                    ScrollArea::vertical()
                        .max_height(200.0)
                        .show_rows(ui, 20.0, 100, add);
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(200.0)
                        .show_rows(ui, 20.0, 100, add);
                }
            });
        };
        sim.pass(moved(INSIDE), &mut rows);
        sim.pass(vec![wheel(-300.0)], &mut rows);
        sim.pass(vec![], &mut rows);
        drop(rows);
        assert!(range.start > 0, "scrolled: {range:?}");
        ranges.push(range);
    }
    assert_eq!(ranges[0], ranges[1]);
}

/// `overflow: hidden` clips at the viewport's edge: scrolled content
/// never paints past it, over the root's border (egui 0.34's
/// `clip_rect_margin` let it paint 3 px past).
#[test]
fn content_is_clipped_at_the_viewport() {
    let mut sim = Sim::vega();
    let fill = egui::Color32::from_rgb(1, 2, 3);
    let area = |ui: &mut Ui| {
        place(ui, ScrollArea::vertical(), |ui| {
            let (_, r) = ui.allocate_space(vec2(200.0, 1000.0));
            ui.painter().rect_filled(r, 0.0, fill);
        })
    };
    let (_, out) = sim.pass(vec![], area);
    let clips: Vec<Rect> = out
        .shapes
        .iter()
        .filter(|c| matches!(&c.shape, egui::Shape::Rect(r) if r.fill == fill))
        .map(|c| c.clip_rect)
        .collect();
    assert_eq!(clips, vec![AREA]);
}

/// Upstream paints nothing over a scrolled edge; egui fades it.
#[test]
fn no_fade_over_a_scrolled_edge() {
    let mut sim = Sim::vega();
    sim.pass(moved(INSIDE), tall);
    sim.pass(vec![wheel(-300.0)], tall);
    sim.pass(moved(OUTSIDE), tall);
    sim.time += 1.0;
    let (offset, out) = sim.pass(vec![], tall);
    assert!(offset.y > 0.0 && offset.y < MAX_SCROLL, "{offset:?}");
    assert!(
        common::mesh_shapes(&out).is_empty(),
        "a fade mesh was painted"
    );
}

// Snapshots: the docs page's two demos and an area that scrolls both
// ways, scrolled and hovered so the bars show.

/// The pointer over the area, then a wheel step of `delta`.
fn hover_and_scroll(at: Pos2, delta: Vec2) -> impl FnMut(&mut egui_kittest::Harness<'_>) {
    move |h| {
        h.input_mut().events.push(Event::PointerMoved(at));
        h.run();
        h.input_mut().events.push(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        });
        h.run();
    }
}

/// The root's `rounded-md border`, as the demos' caller draws it.
fn root(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let t = Theme::current(ui.ctx());
    egui::Frame::new()
        .stroke(egui::Stroke::new(
            1.0_f32,
            t.paint(Paint::Role(Role::Border, 1.0)),
        ))
        .corner_radius(t.radius_md())
        .show(ui, add);
}

fn muted(ui: &Ui) -> egui::Color32 {
    Theme::current(ui.ctx()).paint(Paint::Role(Role::MutedForeground, 1.0))
}

/// `scroll-area-demo`: 50 tags in an `h-72 w-48` root, `p-4` inside.
fn tags_demo(ui: &mut Ui) {
    use shadcn_egui::components::separator::separator;
    root(ui, |ui| {
        ui.set_width(190.0);
        ScrollArea::vertical()
            .max_height(286.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Frame::new().inner_margin(16).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(egui::RichText::new("Tags").strong());
                    ui.add_space(16.0);
                    for i in (1..=50).rev() {
                        ui.label(format!("v1.2.0-beta.{i}"));
                        ui.add_space(8.0);
                        separator(ui);
                        ui.add_space(8.0);
                    }
                });
            });
    });
}

/// `scroll-area-horizontal`: three works in a `w-96` root, `p-4` and
/// `space-x-4` inside; `muted` boxes of the images' 300 × 400 stand in
/// for the photos (no image loader).
fn works_demo(ui: &mut Ui) {
    let artists = ["Ornella Binni", "Tom Byrom", "Vladimir Malyavko"];
    root(ui, |ui| {
        ui.set_width(382.0);
        ScrollArea::horizontal()
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Frame::new().inner_margin(16).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 16.0;
                        for artist in artists {
                            ui.vertical(|ui| {
                                let t = Theme::current(ui.ctx());
                                let (_, r) = ui.allocate_space(vec2(300.0, 400.0));
                                ui.painter().rect_filled(
                                    r,
                                    t.radius_md(),
                                    t.paint(Paint::Role(Role::Muted, 1.0)),
                                );
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    ui.label(
                                        egui::RichText::new("Photo by ")
                                            .size(12.0)
                                            .color(muted(ui)),
                                    );
                                    ui.label(egui::RichText::new(artist).size(12.0).strong());
                                });
                            });
                        }
                    });
                });
            });
    });
}

/// An area that scrolls both ways over a grid of cells.
fn grid_demo(ui: &mut Ui) {
    root(ui, |ui| {
        ui.set_width(278.0);
        ScrollArea::both()
            .max_height(198.0)
            .auto_shrink(false)
            .show(ui, |ui| {
                egui::Grid::new("cells")
                    .spacing(vec2(16.0, 8.0))
                    .show(ui, |ui| {
                        for row in 0..20 {
                            for col in 0..8 {
                                ui.label(format!("Cell {row}.{col}"));
                            }
                            ui.end_row();
                        }
                    });
            });
    });
}

/// Two styles, light and dark: vega's round thumb and lyra's square one.
fn two_styles() -> Vec<common::Themed> {
    common::snapshot_themes()
        .into_iter()
        .filter(|(name, ..)| name.starts_with("vega") || name.starts_with("lyra"))
        .collect()
}

#[test]
fn scroll_area_snapshot() {
    common::snapshot_all_with(
        "scroll_area",
        vec2(240.0, 340.0),
        tags_demo,
        hover_and_scroll(pos2(100.0, 150.0), vec2(0.0, -120.0)),
    );
}

#[test]
fn scroll_area_horizontal_snapshot() {
    common::snapshot_with_themes(
        "scroll_area_horizontal",
        vec2(430.0, 540.0),
        two_styles(),
        works_demo,
        hover_and_scroll(pos2(200.0, 200.0), vec2(-200.0, 0.0)),
    );
}

#[test]
fn scroll_area_both_snapshot() {
    common::snapshot_with_themes(
        "scroll_area_both",
        vec2(330.0, 250.0),
        two_styles(),
        grid_demo,
        hover_and_scroll(pos2(150.0, 120.0), vec2(-60.0, -60.0)),
    );
}
