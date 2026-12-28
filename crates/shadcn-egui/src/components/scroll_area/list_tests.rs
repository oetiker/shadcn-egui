//! [`ScrollArea::show_list`]: a stretch of a long list that moves along
//! between passes.

use super::list::{goes_down, target_pending, targets_in};
use super::*;
use egui::{pos2, vec2, Align, Event, Pos2};

const M: u64 = 1_000_000;
/// More rows than a `u32` counts.
const HUGE: u64 = 5_000_000_000;
const WINDOW: Vec2 = vec2(600.0, 400.0);
const VIEW: f32 = 200.0;
const TOP: f32 = 50.0;
const MID: Pos2 = pos2(150.0, 150.0);
/// The x of a pointer on the bar.
const BAR: f32 = 295.0;

/// An app that shows a list of `count` rows, 200 x 200 points at (100, 50).
struct App {
    ctx: egui::Context,
    time: f64,
    ppp: f32,
    h: f32,
    view: f32,
    count: u64,
    /// The key of row 0: row i has the key first + i.
    first: i64,
    shift: i64,
    nudge: f32,
    go: Option<(u64, Option<Align>)>,
    /// Call `scroll_to_me(align)` or `request_focus` on the row of this key.
    target: Option<(i64, Option<Align>)>,
    focus: Option<i64>,
    /// Discard the first pass of the next frame.
    discard: bool,
    nested: bool,
    /// Show as much content without a list, and nothing to focus.
    plain: bool,
    disabled: bool,
    shrink: bool,
    /// Scroll sideways too, over rows this wide.
    both: Option<f32>,
    bar_right: Option<f32>,
    /// Every pass of the last frame.
    passes: Vec<Seen>,
}

#[derive(Clone, Debug)]
struct Seen {
    /// The position shown, in points from the list's top.
    pos: f64,
    x: f32,
    /// The screen x of the rows.
    left: f32,
    base: u64,
    user: bool,
    /// Key and screen top of each drawn row.
    rows: Vec<(i64, f32)>,
    focused: Option<i64>,
    outer: f32,
    thumb: Option<Rect>,
    viewport_focus: bool,
    state: egui::scroll_area::State,
}

impl Seen {
    fn y(&self, key: i64) -> f32 {
        self.rows
            .iter()
            .find(|r| r.0 == key)
            .unwrap_or_else(|| panic!("row {key} not drawn: {self:?}"))
            .1
    }
    fn last_key(&self) -> i64 {
        self.rows.last().expect("rows").0
    }
}

impl App {
    fn new(count: u64) -> Self {
        let ctx = egui::Context::default();
        Theme::vega().apply(&ctx);
        ctx.set_theme(egui::Theme::Light);
        ctx.all_styles_mut(|s| s.animation_time = 0.0);
        Self {
            ctx,
            time: 0.0,
            ppp: 1.0,
            h: 37.0,
            view: VIEW,
            count,
            first: 0,
            shift: 0,
            nudge: 0.0,
            go: None,
            target: None,
            focus: None,
            discard: false,
            nested: false,
            plain: false,
            disabled: false,
            shrink: false,
            both: None,
            bar_right: None,
            passes: vec![],
        }
    }

    /// With row `row` at the top of the view.
    fn at(count: u64, row: u64) -> Self {
        Self::new(count).gone_to(row)
    }

    fn gone_to(mut self, row: u64) -> Self {
        self.pass(vec![]);
        self.go = Some((row, Some(Align::Min)));
        self.pass(vec![]);
        self.pass(vec![]);
        self
    }

    /// `k` rows come above the view, or go.
    fn insert(&mut self, k: i64) {
        self.shift = k;
        self.count = self.count.checked_add_signed(k).expect("rows to remove");
        self.first -= k;
    }

    fn list_ui(&mut self, ui: &mut Ui) -> Seen {
        // Each counts once: the repeat of a discarded pass finds nothing.
        let list = List {
            count: self.count,
            row_height: self.h,
            shift: std::mem::take(&mut self.shift),
            scroll_to: self.go.take(),
            nudge: std::mem::take(&mut self.nudge),
            bar_right: self.bar_right,
            endless: false,
        };
        if self.plain {
            let out = ScrollArea::vertical()
                .id_salt("list")
                .max_height(self.view)
                .auto_shrink(false)
                .show(ui, |ui| ui.allocate_space(vec2(150.0, 40_000.0)));
            let stop = out.id.with("shadcn_egui::scroll_area::viewport");
            return Seen {
                pos: f64::from(out.state.clamped_offset().y),
                x: 0.0,
                left: 0.0,
                base: 0,
                user: false,
                focused: None,
                rows: vec![],
                outer: 0.0,
                thumb: None,
                state: out.state,
                viewport_focus: ui.memory(|m| m.has_focus(stop)),
            };
        }
        let (h, first) = (self.h, self.first);
        let (target, focus) = (self.target.take(), self.focus.take());
        let area = match self.both {
            Some(_) => ScrollArea::both(),
            None => ScrollArea::vertical(),
        };
        let width = self.both.unwrap_or(150.0);
        let mut left = 0.0;
        let out = area
            .id_salt("list")
            .max_height(self.view)
            .auto_shrink(self.shrink)
            .show_list(ui, list, |ui, s| {
                ui.set_width(width);
                let lo = ((s.offset / h).floor() as i64 - 1).max(-(s.base as i64));
                let hi = (((s.offset + s.height) / h).ceil() as i64 + 1)
                    .min((list.count - s.base) as i64);
                let corner = ui.max_rect().min;
                left = corner.x;
                let mut rows = vec![];
                for j in lo..hi {
                    let key = first + s.base as i64 + j;
                    let rect =
                        Rect::from_min_size(corner + vec2(0.0, j as f32 * h), vec2(width, h));
                    let r = ui.interact(rect, Id::unique(("row", key)), Sense::click());
                    rows.push((key, rect.top()));
                    if let Some((_, align)) = target.filter(|t| t.0 == key) {
                        r.scroll_to_me(align);
                    }
                    if focus == Some(key) {
                        r.request_focus();
                    }
                }
                rows
            });
        let (rows, s) = out.inner;
        let f = ui.memory(|m| m.focused());
        Seen {
            pos: s.base as f64 * f64::from(h) + f64::from(s.offset),
            x: out.state.clamped_offset().x,
            left,
            base: s.base,
            user: s.user_input,
            focused: rows
                .iter()
                .map(|r| r.0)
                .find(|k| f == Some(Id::unique(("row", *k)))),
            rows,
            outer: 0.0,
            thumb: None,
            state: out.state,
            viewport_focus: f == Some(out.id.with("shadcn_egui::scroll_area::viewport")),
        }
    }

    fn pass(&mut self, events: Vec<Event>) -> Seen {
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WINDOW)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(self.ppp);
        self.passes.clear();
        let ctx = self.ctx.clone();
        let mut out = ctx.run_ui(input, |ui| {
            let room = Rect::from_min_size(pos2(100.0, TOP), Vec2::splat(200.0));
            let mut builder = UiBuilder::new().max_rect(room);
            if self.disabled {
                builder = builder.disabled();
            }
            let seen = ui.scope_builder(builder, |ui| {
                if !self.nested {
                    return self.list_ui(ui);
                }
                let out = ScrollArea::vertical().id_salt("outer").show(ui, |ui| {
                    let list = ui.scope(|ui| {
                        ui.set_height(VIEW);
                        self.list_ui(ui)
                    });
                    ui.allocate_space(vec2(10.0, 1000.0));
                    list.inner
                });
                Seen {
                    outer: out.state.clamped_offset().y,
                    ..out.inner
                }
            });
            self.passes.push(seen.inner);
            if std::mem::take(&mut self.discard) {
                ui.ctx().request_discard("test");
            }
        });
        out.textures_delta.clear();
        self.time += 1.0 / 60.0;
        let border = Theme::current(&self.ctx)
            .paint(crate::style::Paint::Role(crate::style::Role::Border, 1.0));
        let mut seen = self.passes.last().expect("a pass").clone();
        seen.thumb = out
            .shapes
            .iter()
            .rev()
            .find_map(|s| thumb_in(&s.shape, border));
        seen
    }

    fn settle(&mut self) -> Seen {
        let mut last = self.pass(vec![]);
        for _ in 0..600 {
            let s = self.pass(vec![]);
            if s.pos == last.pos && s.base == last.base {
                return s;
            }
            last = s;
        }
        panic!("does not settle")
    }

    /// Scrolls down with the keys to less than one line before the stretch
    /// moves: 1082 rows, less the view and a quarter of the stretch.
    fn walk_to_the_mark(&mut self) -> Seen {
        self.pass(key(Key::Tab));
        for _ in 0..100 {
            let s = self.pass(vec![]);
            let left = (1082.0 * 37.0 - 200.0 - 10_000.0) - (s.pos - s.base as f64 * 37.0);
            if left < 45.0 {
                return self.pass(vec![]);
            }
            self.pass(key(Key::ArrowDown));
        }
        panic!("no mark")
    }

    /// Below `row`, 12 wheel steps before the stretch moves.
    fn near_edge(row: u64) -> Self {
        let hovered = || {
            let mut a = Self::at(M, row);
            let base = a.pass(vec![Event::PointerMoved(MID)]).base;
            (a, base)
        };
        let (mut a, base) = hovered();
        let mut n = 0;
        while a.pass(vec![wheel(-37.0)]).base == base {
            n += 1;
            assert!(n < 1000);
        }
        let (mut a, _) = hovered();
        for _ in 0..n - 12 {
            a.pass(vec![wheel(-37.0)]);
        }
        assert_eq!(a.settle().base, base);
        a
    }
}

/// The last rect of the colour `fill` in `shape`: the thumb.
fn thumb_in(shape: &egui::Shape, fill: egui::Color32) -> Option<Rect> {
    match shape {
        egui::Shape::Rect(r) => (r.fill == fill).then_some(r.rect),
        egui::Shape::Vec(v) => v.iter().rev().find_map(|s| thumb_in(s, fill)),
        _ => None,
    }
}

fn key_with(modifiers: Modifiers, key: Key) -> Vec<Event> {
    [true, false]
        .map(|pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        })
        .to_vec()
}

fn key(key: Key) -> Vec<Event> {
    key_with(Modifiers::NONE, key)
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn pointer_down(pos: Pos2) -> Vec<Event> {
    vec![Event::PointerMoved(pos), button(pos, true)]
}

fn pointer_up(pos: Pos2) -> Vec<Event> {
    vec![button(pos, false)]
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

/// Between two passes every row drawn in both moved by the position's change.
fn no_jump(a: &Seen, b: &Seen, ppp: f32) {
    let mut worst = 0.0f64;
    for (k, y) in &a.rows {
        if let Some((_, y2)) = b.rows.iter().find(|r| r.0 == *k) {
            worst = worst.max(((y2 - y) as f64 + (b.pos - a.pos)).abs());
        }
    }
    // egui lays the content on whole pixels: a pass is off by less than one.
    assert!(
        worst <= 1.0 / ppp as f64 + 0.01,
        "jump {worst}: {a:?} {b:?}"
    );
}

#[test]
fn rows_are_placed() {
    for (count, h, ppp) in [
        (M, 37.0f32, 1.0f32),
        (M, 56.0 / 1.5, 1.5),
        (HUGE, 37.0, 1.0),
        (HUGE, 56.0 / 1.5, 1.5),
    ] {
        for row in [0, 1, count / 2, count - 1] {
            for (align, want) in [
                (Align::Min, 0.0),
                (Align::Center, (VIEW - h) / 2.0),
                (Align::Max, VIEW - h),
            ] {
                let mut a = App::new(count);
                (a.h, a.ppp) = (h, ppp);
                a.pass(vec![]);
                a.go = Some((row, Some(align)));
                let s = a.pass(vec![]);
                // The list's ends stop it.
                let max = count as f64 * h as f64 - VIEW as f64;
                let pos = (row as f64 * h as f64 - want as f64).clamp(0.0, max);
                let y = TOP as f64 + row as f64 * h as f64 - pos;
                assert!((s.pos - pos).abs() < 0.01);
                // egui puts the content on whole pixels: up to half a pixel
                // where the position is not on one, else exact.
                let whole = h == 37.0 && align != Align::Center;
                let limit = if whole { 0.02 } else { 0.5 / ppp as f64 + 0.02 };
                let error = (s.y(row as i64) as f64 - y).abs();
                assert!(error < limit, "row {row} of {count}, {align:?}: {error}");
            }
        }
    }
}

#[test]
fn wheel_over_many_moves_sums_up() {
    for (count, h, ppp, step) in [
        (M, 37.0f32, 1.0f32, 50.0f32),
        (M, 56.0 / 1.5, 1.5, 33.3),
        (M, 37.0, 1.0, 3000.0),
        (HUGE, 37.0, 1.0, 50.0),
    ] {
        for dir in [-1.0f32, 1.0] {
            let mut a = App::new(count);
            (a.h, a.ppp) = (h, ppp);
            a.pass(vec![]);
            a.go = Some((count / 2, Some(Align::Min)));
            a.pass(vec![Event::PointerMoved(MID)]);
            let start = a.pass(vec![]);
            let (mut last, mut moves) = (start.clone(), 0);
            let n = 1500;
            for i in 0..n + 60 {
                let s = a.pass(if i < n {
                    vec![wheel(dir * step)]
                } else {
                    vec![]
                });
                no_jump(&last, &s, ppp);
                moves += u32::from(s.base != last.base);
                last = s;
            }
            let want = -(dir as f64) * step as f64 * n as f64;
            assert!(moves >= 4);
            // Each pass rounds to the f32 of an offset under 40 000: 1/512 at most.
            assert!((last.pos - start.pos - want).abs() < n as f64 / 512.0);
        }
    }
}

fn touch(from: Pos2, phase: egui::TouchPhase) -> Event {
    Event::Touch {
        device_id: egui::TouchDeviceId(1),
        id: egui::TouchId(0),
        phase,
        pos: from,
        force: None,
    }
}

/// Presses, drags up by dy per pass for n passes, releases, coasts.
fn touch_fling(a: &mut App, dy: f32, n: usize) -> Vec<Seen> {
    let from = pos2(150.0, 240.0);
    let mut v = vec![a.pass(vec![touch(from, egui::TouchPhase::Start)])];
    v.push(a.pass(vec![Event::PointerMoved(from)]));
    v.push(a.pass(pointer_down(from)));
    let mut p = from;
    for _ in 0..n {
        p.y -= dy;
        v.push(a.pass(vec![Event::PointerMoved(p)]));
    }
    v.push(a.pass(pointer_up(p)));
    for _ in 0..200 {
        v.push(a.pass(vec![]));
    }
    v
}

#[test]
fn drag_and_fling_cross_a_move_of_the_stretch() {
    for (dy, n) in [(8.0, 20), (40.0, 5), (150.0, 4), (2000.0, 3)] {
        let mut inside = App::at(M, 500_000);
        let mut edge = App::near_edge(500_000);
        let (a, b) = (
            touch_fling(&mut inside, dy, n),
            touch_fling(&mut edge, dy, n),
        );
        let mut moved_at = vec![];
        let mut worst = 0.0f64;
        for i in 1..a.len() {
            let (da, db) = (a[i].pos - a[i - 1].pos, b[i].pos - b[i - 1].pos);
            worst = worst.max((da - db).abs());
            no_jump(&b[i - 1], &b[i], 1.0);
            if b[i].base != b[i - 1].base {
                moved_at.push(i);
            }
        }
        assert!(worst < 0.01, "drag {dy}: {worst}");
        assert!(!moved_at.is_empty());
    }
}

#[test]
fn the_bar_is_the_whole_list_s() {
    let mut a = App::at(M, 500_000);
    let x = BAR;
    let s = a.pass(vec![Event::PointerMoved(pos2(x, 60.0))]);
    let t = s.thumb.expect("bar");
    assert!((t.center().y - 150.0).abs() < 0.2, "{t:?}");
    // Take the thumb: nothing moves until the pointer does.
    let from = pos2(x, t.center().y + 3.0);
    a.pass(vec![Event::PointerMoved(from)]);
    a.pass(pointer_down(from));
    let held = a.pass(vec![]);
    assert_eq!(held.pos, s.pos);
    let mut last = held.pos;
    for (y, name) in [
        (from.y - 40.0, "up 40"),
        (-500.0, "top"),
        (from.y, "back"),
        (900.0, "bottom"),
        (from.y + 20.0, "down 20"),
    ] {
        a.pass(vec![Event::PointerMoved(pos2(x, y))]);
        let s = a.pass(vec![]);
        last = s.pos;
        match name {
            "top" => assert_eq!(s.pos, 0.0),
            "bottom" => {
                assert_eq!(s.pos, 37.0e6 - 200.0);
                assert_eq!(s.y(M as i64 - 1), 250.0 - 37.0);
            }
            "back" => assert!((s.pos / 18.5e6 - 1.0).abs() < 0.001),
            _ => {}
        }
        if y > 60.0 && y < 240.0 {
            assert!((s.thumb.unwrap().center().y + 3.0 - y).abs() < 0.2);
        }
    }
    a.pass(pointer_up(pos2(x, from.y + 20.0)));
    assert_eq!(a.settle().pos, last);
    // A press on the track.
    a.pass(vec![Event::PointerMoved(pos2(x, 100.0))]);
    a.pass(pointer_down(pos2(x, 100.0)));
    let s = a.pass(vec![]);
    assert!((s.thumb.unwrap().center().y - 100.0).abs() < 0.2);
}

#[test]
fn keys_scroll_the_whole_list() {
    let mut a = App::at(M, 500_000);
    a.pass(key(Key::Tab));
    let s = a.pass(vec![]);
    assert!(
        s.viewport_focus,
        "the viewport is the first stop, though rows take focus: {s:?}"
    );
    for (k, d) in [
        (Key::ArrowDown, 40.0),
        (Key::ArrowUp, -40.0),
        (Key::PageDown, 175.0),
        (Key::Space, 175.0),
        (Key::PageUp, -175.0),
    ] {
        let before = a.pass(vec![]).pos;
        a.pass(key(k));
        let s = a.settle();
        assert_eq!(s.pos - before, d);
    }
    a.pass(key(Key::Home));
    let s = a.settle();
    assert_eq!((s.pos, s.base, s.y(0)), (0.0, 0, TOP));
    a.pass(key(Key::End));
    let s = a.settle();
    assert_eq!((s.pos, s.y(M as i64 - 1)), (37.0e6 - 200.0, 250.0 - 37.0));
    a.pass(key(Key::PageDown));
    assert_eq!(a.settle().pos, 37.0e6 - 200.0);
    a.pass(key(Key::PageUp));
    assert_eq!(a.settle().pos, 37.0e6 - 375.0);
    // 300 Page Downs from the middle cross the stretch's end.
    let mut a = App::at(M, 500_000);
    a.pass(key(Key::Tab));
    let (s0, mut n) = (a.pass(vec![]), 0);
    let mut last = s0.clone();
    for _ in 0..300 {
        a.pass(key(Key::PageDown));
        let s = a.pass(vec![]);
        n += i32::from(s.base != last.base);
        no_jump(&last, &s, 1.0);
        last = s;
    }
    assert_eq!(last.pos - s0.pos, 300.0 * 175.0);
    assert!(n >= 3 && last.viewport_focus);
}

/// A target set while the stretch wants to move: it must arrive, and the
/// rows must move smoothly on the way.
#[test]
fn a_target_holds_the_stretch() {
    for align in [Some(Align::Center), None] {
        let mut a = App::near_edge(500_000);
        let s0 = a.pass(vec![]);
        // The view crosses the mark by a key, in the same pass as the target.
        let s = a.walk_to_the_mark();
        assert_eq!(s.base, s0.base);
        let bottom = s.last_key();
        a.target = Some((bottom, align));
        let before = a.pass(key(Key::PageDown));
        let (mut last, mut changes) = (before, vec![]);
        for i in 0..60 {
            let s = a.pass(vec![]);
            no_jump(&last, &s, 1.0);
            if s.base != last.base {
                changes.push(i);
            }
            last = s;
        }
        assert_eq!(changes.len(), 1);
        assert!(changes[0] > 2, "held while the target was pending");
        let want = if align.is_some() {
            150.0 - 18.5
        } else {
            250.0 - 37.0 - a.ctx.global_style().spacing.item_spacing.y
        };
        // egui keeps the item spacing below a row it scrolls to.
        assert!((last.y(bottom) - want).abs() <= 1.0, "{}", last.y(bottom));
    }
}

#[test]
fn focus_scrolls_and_tab_walks() {
    // request_focus on the row beside the drawn ones, at the mark.
    let mut a = App::near_edge(500_000);
    let s = a.pass(vec![]);
    let beside = s.last_key();
    a.focus = Some(beside);
    a.pass(vec![]);
    let s = a.settle();
    assert_eq!(s.focused, Some(beside));
    assert!((s.y(beside) - 131.5).abs() <= 0.5);
    // Tab over 400 rows crosses the mark; each focused row is in view.
    let (mut last, mut moves) = (s, 0);
    let mut row = beside;
    for _ in 0..400 {
        a.pass(key(Key::Tab));
        let s = a.settle();
        row += 1;
        assert_eq!(s.focused, Some(row));
        let y = s.y(row);
        assert!(
            (TOP - 0.01..=250.0 - 37.0 + 0.01).contains(&y),
            "{row} at {y}"
        );
        moves += i32::from(s.base != last.base);
        last = s;
    }
    assert!(moves >= 1);
    for _ in 0..30 {
        a.pass(key_with(Modifiers::SHIFT, Key::Tab));
        let s = a.settle();
        row -= 1;
        assert_eq!(s.focused, Some(row));
    }
}

#[test]
fn the_wheel_goes_to_the_parent_at_the_list_s_ends_only() {
    let mut a = App::at(M, 500_000);
    a.nested = true;
    a.pass(vec![]); // other ids: a new area
    a.go = Some((500_000, Some(Align::Min)));
    a.pass(vec![Event::PointerMoved(MID)]);
    let (mut moves, mut last) = (0, a.pass(vec![]));
    for _ in 0..1500 {
        let s = a.pass(vec![wheel(-37.0)]);
        assert_eq!(s.outer, 0.0);
        moves += i32::from(s.base != last.base);
        last = s;
    }
    a.settle();
    assert!(moves >= 3);
    a.go = Some((M - 1, Some(Align::Max)));
    a.pass(vec![]);
    let end = a.settle();
    assert_eq!((end.pos, end.outer), (37.0e6 - 200.0, 0.0));
    a.pass(vec![wheel(-20.0)]);
    let mut s = a.pass(vec![]);
    for _ in 0..30 {
        s = a.pass(vec![]);
    }
    assert_eq!(s.pos, 37.0e6 - 200.0);
    assert!((s.outer - 20.0).abs() < 0.1, "{}", s.outer);
}

#[test]
fn short_lists() {
    for count in [0, 1, 5, 6, 1081, 1082, 1083, 1500] {
        let mut a = App::new(count);
        a.pass(vec![Event::PointerMoved(MID)]);
        let s = a.pass(vec![]);
        let max = (count as f64 * 37.0 - 200.0).max(0.0);
        assert_eq!(
            (s.pos, s.base, s.thumb.is_some()),
            (0.0, 0, max > 0.0),
            "{count}"
        );
        assert_eq!(s.rows.len() as u64, count.min(7));
        for _ in 0..20 {
            a.pass(vec![wheel(-4000.0)]);
        }
        let s = a.settle();
        assert_eq!(s.pos, max, "{count}");
        a.pass(key(Key::Tab));
        assert_eq!(a.pass(vec![]).viewport_focus, max > 0.0, "{count}");
    }
}

#[test]
fn a_list_that_shrinks_at_its_end() {
    let mut a = App::at(M, 500_000);
    a.go = Some((M - 1, Some(Align::Max)));
    a.pass(vec![]);
    a.settle();
    for count in [M - 3, M - 5000, 1000, 6, 3, 0, M] {
        a.count = count;
        let s = a.pass(vec![]); // The first pass already shows the end.
        let max = (count as f64 * 37.0 - 200.0).max(0.0);
        if count == M {
            assert_eq!(s.pos, 0.0);
        } else {
            assert_eq!(s.pos, max);
            if count > 0 {
                assert_eq!(
                    s.y(count as i64 - 1),
                    if max > 0.0 {
                        213.0
                    } else {
                        TOP + (count - 1) as f32 * 37.0
                    }
                );
            }
        }
        assert_eq!(a.settle().pos, s.pos);
    }
}

#[test]
fn rows_above_come_and_go() {
    // Position, rows inserted (or removed) above.
    for (row, k) in [
        (500_000u64, 5i64),
        (500_000, 300_000),
        (500_000, -300_000),
        (3, 5),
        (3, 3_000_000),
        (2000, -1990),
        (999_990, 5),
        (999_990, -999_000),
        (100, -90),
    ] {
        for flinging in [false, true] {
            let mut a = App::at(M, row);
            a.pass(vec![Event::PointerMoved(MID)]);
            if flinging {
                a.pass(vec![wheel(-120.0)]);
            }
            a.pass(vec![]);
            let mut reference = App::at(M, row);
            reference.pass(vec![Event::PointerMoved(MID)]);
            if flinging {
                reference.pass(vec![wheel(-120.0)]);
            }
            reference.pass(vec![]);
            a.insert(k);
            for _ in 0..40 {
                let (s, r) = (a.pass(vec![]), reference.pass(vec![]));
                let top = r.rows.iter().find(|x| x.1 >= TOP).unwrap();
                assert!(
                    (s.y(top.0) - top.1).abs() < 0.01,
                    "row {row} k {k}: {} {}",
                    s.y(top.0),
                    top.1
                );
            }
        }
    }
}

/// Rows above change while a scroll to a target runs.
#[test]
fn a_target_survives_an_insert_above() {
    let mut a = App::at(M, 500_000);
    let s = a.pass(vec![]);
    let row = s.last_key();
    a.target = Some((row, Some(Align::Center)));
    a.pass(vec![]);
    a.pass(vec![]);
    a.insert(1000);
    let s = a.settle();
    assert!((s.y(row) - 131.5).abs() <= 1.0, "{}", s.y(row));
}

/// A jump ends a fling and a pending target.
#[test]
fn a_jump_wins() {
    let mut a = App::at(M, 500_000);
    touch_fling(&mut a, 40.0, 5);
    let s = a.pass(vec![]);
    a.target = Some((s.last_key(), Some(Align::Center)));
    a.pass(vec![]);
    a.go = Some((10, Some(Align::Min)));
    a.pass(vec![]);
    assert_eq!(a.settle().pos, 370.0);
    // As little as needed: a visible row does not move.
    a.go = Some((11, None));
    a.pass(vec![]);
    assert_eq!(a.settle().pos, 370.0);
    a.go = Some((20, None));
    a.pass(vec![]);
    assert_eq!(a.settle().pos, 21.0 * 37.0 - 200.0);
}

/// A fling coasts on when rows come above it.
#[test]
fn a_fling_survives_an_insert_above() {
    for (row, k) in [(500_000u64, 1000i64), (300, 1000), (300, 3_000_000)] {
        let run = |k: i64| {
            let mut a = App::at(M, row);
            let from = pos2(150.0, 240.0);
            a.pass(vec![touch(from, egui::TouchPhase::Start)]);
            a.pass(vec![Event::PointerMoved(from)]);
            a.pass(pointer_down(from));
            for i in 1..5 {
                a.pass(vec![Event::PointerMoved(from - vec2(0.0, 40.0 * i as f32))]);
            }
            a.pass(pointer_up(from - vec2(0.0, 160.0)));
            a.pass(vec![]);
            a.insert(k);
            (0..150)
                .map(|_| {
                    let s = a.pass(vec![]);
                    s.pos - k as f64 * 37.0
                })
                .collect::<Vec<_>>()
        };
        let (with, without) = (run(k), run(0));
        let worst = with
            .iter()
            .zip(&without)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f64::max);
        assert!(without[149] - without[0] > 300.0 && worst < 0.01, "{worst}");
    }
}

#[test]
fn unknown_state_text_counts_as_pending() {
    for text in [
        "",
        "State { offset: [0.0 0.0] }",
        "offset_target: [None, Some(Other { to: 1.0 })]",
        "offset_target: [None, Some(ScrollingToTarget { animation_time_span: (0.0, 1.0), target_offset: x })]",
        "offset_target: [None]",
    ] {
        assert!(goes_down(targets_in(text)), "{text}");
    }
    assert!(!goes_down(targets_in("offset_target: [None, None], vel")));
}

/// Fails when an egui update renames the field: the stretch would then move
/// only at its end, where a running fling stops.
#[test]
fn egui_state_text_is_known() {
    let mut a = App::at(M, 500_000);
    let s = a.pass(vec![]);
    assert!(!target_pending(&egui::scroll_area::State::default()));
    assert!(!target_pending(&s.state));
    a.target = Some((s.last_key(), Some(Align::Center)));
    assert!(target_pending(&a.pass(vec![]).state));
    a.settle();
    assert!(!target_pending(&a.pass(vec![]).state));
}

#[test]
fn scroll_to_in_the_first_pass() {
    for (align, pos) in [
        (Some(Align::Min), 18_500.0),
        (Some(Align::Max), 18_537.0 - 200.0),
        (None, 18_537.0 - 200.0),
    ] {
        let mut a = App::new(M);
        a.go = Some((500, align));
        a.pass(vec![]);
        assert_eq!(a.pass(vec![]).pos, pos, "{align:?}");
        assert_eq!(a.settle().pos, pos, "{align:?}");
    }
    // Rows that come above meanwhile move the row's index.
    let mut a = App::new(M);
    a.go = Some((500, Some(Align::Min)));
    a.pass(vec![]);
    a.insert(7);
    assert_eq!(a.pass(vec![]).y(500), TOP);
}

/// A view as high as its rows, or none, says nothing of the height the view
/// gets when more rows come.
#[test]
fn scroll_to_waits_for_the_height_of_the_view() {
    for count in [0, 3] {
        let mut a = App::new(count);
        a.shrink = true;
        a.settle();
        a.count = M;
        a.go = Some((500, Some(Align::Max)));
        a.pass(vec![]);
        assert_eq!(a.settle().y(500), TOP + VIEW - 37.0, "{count}");
    }
    // The view gets lower in the pass of the call.
    let mut a = App::at(M, 0);
    a.view = 100.0;
    a.go = Some((500, Some(Align::Max)));
    a.pass(vec![]);
    assert_eq!(a.settle().y(500), TOP + 100.0 - 37.0);
    // No rows: nothing to wait for.
    let mut a = App::new(0);
    a.go = Some((5, Some(Align::Min)));
    a.settle();
    a.count = M;
    assert_eq!(a.settle().pos, 0.0);
}

/// egui gives a view without room 64 points: less than one of these rows.
#[test]
fn a_view_lower_than_a_row() {
    let mut a = App::new(M);
    (a.h, a.view) = (100.0, 0.0);
    let mut a = a.gone_to(0);
    // From above to its top, from below to its bottom, and no way inside it.
    a.go = Some((500, None));
    assert_eq!(a.pass(vec![]).pos, 50_000.0);
    a.go = Some((900, Some(Align::Min)));
    a.pass(vec![]);
    a.go = Some((500, None));
    assert_eq!(a.pass(vec![]).pos, 50_036.0);
    a.nudge = -10.0;
    a.go = Some((500, None));
    assert_eq!(a.pass(vec![]).pos, 50_026.0);
}

#[test]
fn new_row_height_keeps_the_row() {
    for (row, k) in [
        (500_000u64, 0i64),
        (500_000, 1000),
        (3, 0),
        (3, 5),
        (999_000, -5),
    ] {
        for h in [74.0f32, 20.0, 37.5] {
            let mut a = App::at(M, row);
            a.nudge = 9.25;
            a.pass(vec![]);
            a.h = h;
            a.insert(k);
            let want = (row as f64 + k as f64 + 0.25) * f64::from(h);
            let s = a.pass(vec![]);
            assert!(
                (s.pos - want).abs() < 0.01,
                "{row} {k} {h}: {} {want}",
                s.pos
            );
            assert!((a.settle().pos - want).abs() < 0.01);
            assert!(!s.user);
        }
    }
    // At the end of the list the view stays full.
    let mut a = App::at(M, M - 1);
    a.h = 20.0;
    assert_eq!(a.pass(vec![]).pos, 20.0e6 - 200.0);
}

#[test]
fn nudge_moves_by_points() {
    let mut a = App::at(M, 500_000);
    let start = a.pass(vec![]).pos;
    for (by, sum) in [
        (10.5, 10.5),
        (-30.25, -19.75),
        (15_000.0, 14_980.25),
        (-90_000.0, -75_019.75),
    ] {
        a.nudge = by;
        assert_eq!(a.pass(vec![]).pos - start, sum);
        // Once per call.
        assert_eq!(a.pass(vec![]).pos - start, sum);
    }
    for (by, pos) in [
        (-1.0e9, 0.0),
        (-5.0, 0.0),
        (1.0e9, 37.0e6 - 200.0),
        (5.0, 37.0e6 - 200.0),
    ] {
        a.nudge = by;
        assert_eq!(a.pass(vec![]).pos, pos);
    }
    // A row that is asked for wins.
    a.nudge = 5.0;
    a.go = Some((10, Some(Align::Min)));
    assert_eq!(a.pass(vec![]).pos, 370.0);
}

#[test]
fn disabled_ui_scrolls_the_list() {
    let mut a = App::new(M);
    a.disabled = true;
    let mut a = a.gone_to(500_000);
    let start = a.pass(vec![Event::PointerMoved(MID)]).pos;
    // The wheel, over a move of the stretch.
    let base = a.pass(vec![]).base;
    for _ in 0..500 {
        a.pass(vec![wheel(-50.0)]);
    }
    let s = a.settle();
    assert!((s.pos - start - 25_000.0).abs() < 1.0, "{}", s.pos - start);
    assert_ne!(s.base, base);
    // Keys.
    a.pass(key(Key::Tab));
    assert!(a.pass(vec![]).viewport_focus);
    let before = a.settle().pos;
    a.pass(key(Key::PageDown));
    assert_eq!(a.settle().pos - before, 175.0);
    a.pass(key(Key::End));
    assert_eq!(a.settle().pos, 37.0e6 - 200.0);
    a.pass(key(Key::Home));
    assert_eq!(a.settle().pos, 0.0);
    // The thumb.
    let s = a.pass(vec![Event::PointerMoved(pos2(BAR, 60.0))]);
    let from = s.thumb.expect("bar").center();
    a.pass(pointer_down(from));
    a.pass(vec![Event::PointerMoved(from + vec2(0.0, 1000.0))]);
    assert_eq!(a.pass(vec![]).pos, 37.0e6 - 200.0);
}

/// A jump ends the fling that a touch pan in a disabled `Ui` left too.
#[test]
fn a_jump_ends_a_fling_in_a_disabled_ui() {
    let mut a = App::new(M);
    a.disabled = true;
    let mut a = a.gone_to(500_000);
    touch_fling(&mut a, 40.0, 5);
    let (s, next) = (a.pass(vec![]), a.pass(vec![]));
    assert!(next.pos > s.pos && next.user, "it coasts");
    a.go = Some((10, Some(Align::Min)));
    a.pass(vec![]);
    assert_eq!(a.settle().pos, 370.0);
}

#[test]
fn discarded_pass_shifts_once() {
    let mut a = App::at(M, 500_000);
    a.discard = true;
    a.insert(5);
    a.pass(vec![]);
    let ys: Vec<f32> = a.passes.iter().map(|s| s.y(500_000)).collect();
    assert_eq!(ys, [TOP, TOP]);
    a.discard = true;
    a.nudge = 10.0;
    a.pass(vec![]);
    let ys: Vec<f32> = a.passes.iter().map(|s| s.y(500_000)).collect();
    assert_eq!(ys, [TOP - 10.0, TOP - 10.0]);
    a.discard = true;
    a.go = Some((20, Some(Align::Min)));
    a.pass(vec![]);
    let at: Vec<f64> = a.passes.iter().map(|s| s.pos).collect();
    assert_eq!(at, [740.0, 740.0]);
    // Of the first pass ever, too.
    let mut a = App::new(M);
    a.discard = true;
    a.go = Some((20, Some(Align::Min)));
    assert_eq!(a.pass(vec![]).pos, 740.0);
    assert_eq!(a.passes.len(), 2);
}

#[test]
fn trackpad_events_cross_a_move() {
    let swipe = |a: &mut App| {
        let event = |phase, dy| Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, dy),
            phase,
            source: egui::MouseWheelSource::Trackpad,
            modifiers: Modifiers::NONE,
        };
        a.pass(vec![Event::PointerMoved(MID)]);
        let mut seen = vec![a.pass(vec![event(egui::TouchPhase::Start, 0.0)])];
        for i in 0..60 {
            seen.push(a.pass(vec![event(egui::TouchPhase::Move, -15.0 - i as f32 / 4.0)]));
        }
        seen.push(a.pass(vec![event(egui::TouchPhase::End, 0.0)]));
        for _ in 0..30 {
            seen.push(a.pass(vec![]));
        }
        seen
    };
    let inside = swipe(&mut App::at(M, 500_000));
    let edge = swipe(&mut App::near_edge(500_000));
    let mut moves = 0;
    for (a, b) in inside.windows(2).zip(edge.windows(2)) {
        let (da, db) = (a[1].pos - a[0].pos, b[1].pos - b[0].pos);
        assert!((da - db).abs() < 0.01, "{da} {db}");
        no_jump(&b[0], &b[1], 1.0);
        moves += u32::from(b[0].base != b[1].base);
    }
    assert_eq!(moves, 1);
    let way = inside[inside.len() - 1].pos - inside[0].pos;
    assert!((way - 1342.5).abs() < 0.5, "{way}");
}

#[test]
fn bar_at_the_given_x() {
    let mut a = App::at(M, 500_000);
    let own = a.pass(vec![Event::PointerMoved(MID)]).thumb.expect("bar");
    a.bar_right = Some(250.0);
    let given = a.pass(vec![]).thumb.expect("bar");
    assert_eq!(given, own.translate(vec2(-50.0, 0.0)));
    // It takes the pointer there.
    let from = given.center();
    a.pass(vec![Event::PointerMoved(from)]);
    a.pass(pointer_down(from));
    a.pass(vec![Event::PointerMoved(from + vec2(0.0, 1000.0))]);
    assert_eq!(a.pass(vec![]).pos, 37.0e6 - 200.0);
}

#[test]
fn user_input_only_from_the_user() {
    /// Whether one of the passes from `events` until rest tells of the user.
    fn user(a: &mut App, events: Vec<Event>) -> bool {
        let mut any = a.pass(events).user;
        for _ in 0..40 {
            any |= a.pass(vec![]).user;
        }
        assert!(!a.pass(vec![]).user, "at rest");
        any
    }
    for disabled in [false, true] {
        let mut a = App::new(M);
        a.disabled = disabled;
        assert!(!a.pass(vec![]).user);
        let mut a = a.gone_to(500_000);
        assert!(!user(&mut a, vec![Event::PointerMoved(MID)]));
        // The program.
        a.insert(5);
        assert!(!user(&mut a, vec![]), "shift");
        a.nudge = 30.0;
        assert!(!user(&mut a, vec![]), "nudge");
        a.nudge = -15_000.0;
        assert!(!user(&mut a, vec![]), "nudge over a move of the stretch");
        a.go = Some((400_000, Some(Align::Center)));
        assert!(!user(&mut a, vec![]), "scroll_to");
        let beside = a.pass(vec![]).last_key();
        a.target = Some((beside, Some(Align::Center)));
        assert!(!user(&mut a, vec![]), "scroll_to_me");
        assert!((a.pass(vec![]).y(beside) - 131.5).abs() <= 1.0);
        if !disabled {
            let beside = a.pass(vec![]).last_key();
            a.focus = Some(beside);
            assert!(!user(&mut a, vec![]), "focus");
            assert!((a.pass(vec![]).y(beside) - 131.5).abs() <= 1.0);
        }
        // The user.
        assert!(user(&mut a, vec![wheel(-20.0)]), "wheel");
        a.ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        a.pass(key(Key::Tab));
        assert!(a.pass(vec![]).viewport_focus);
        a.settle();
        for k in [Key::ArrowDown, Key::PageUp, Key::End, Key::Home] {
            assert!(user(&mut a, key(k)), "{k:?}");
        }
        // Already there: nothing moves.
        assert!(!user(&mut a, key(Key::Home)));
        assert!(!user(&mut a, key(Key::ArrowUp)));
        // The thumb: not when it is taken, only when it moves.
        let from = a
            .pass(vec![Event::PointerMoved(pos2(BAR, 150.0))])
            .thumb
            .expect("bar")
            .center();
        assert!(!user(&mut a, pointer_down(from)), "taken");
        let to = from + vec2(0.0, 30.0);
        assert!(user(&mut a, vec![Event::PointerMoved(to)]), "thumb");
        assert!(!user(&mut a, pointer_up(to)));
        // A press on the track moves it once, then the list rests.
        assert!(user(&mut a, pointer_down(pos2(BAR, 200.0))), "track");
        a.pass(pointer_up(pos2(BAR, 200.0)));
        // Touch: the drag and the fling.
        a.pass(vec![Event::PointerMoved(MID)]);
        let seen = touch_fling(&mut a, 40.0, 5);
        assert!(seen[4].user, "drag");
        assert!(seen[12].user && seen[12].pos > seen[11].pos, "fling");
        assert!(!a.settle().user);
    }
}

/// Home and End mean the list as it is when they act.
#[test]
fn end_goes_to_the_end_of_a_list_that_grows() {
    let mut a = App::at(M, 500_000);
    a.pass(key(Key::Tab));
    a.pass(key(Key::End));
    a.insert(5);
    assert_eq!(a.pass(vec![]).pos, 37.0 * (M + 5) as f64 - 200.0);
    a.pass(key(Key::Home));
    a.insert(5);
    assert_eq!(a.pass(vec![]).pos, 0.0);
}

/// End is the end of the list also when the view grows with the list in the
/// pass that acts on it; no frame shows another place.
#[test]
fn end_goes_to_the_end_of_a_view_that_grows() {
    let mut a = App::new(4);
    a.shrink = true;
    a.view = 100.0;
    a.pass(vec![]);
    a.pass(vec![]);
    a.pass(key(Key::Tab));
    assert!(a.pass(vec![]).viewport_focus);
    a.pass(key(Key::End));
    a.view = VIEW;
    a.count = 500;
    let seen = a.pass(vec![]);
    assert_eq!(seen.pos, 500.0 * 37.0 - 200.0);
    assert!(a.passes.iter().any(|s| s.user), "{:?}", a.passes);
    let next = a.pass(vec![]);
    assert_eq!((next.pos, next.user, a.passes.len()), (seen.pos, false, 1));
}

/// More rows go than were above the view: it stands at the list's top, in
/// the same pass.
#[test]
fn a_shift_past_the_top_stops_at_row_0() {
    for (row, k) in [(10, -50), (500_000, -600_000)] {
        let mut a = App::at(M, row);
        a.insert(k);
        let s = a.pass(vec![]);
        assert_eq!((s.pos, s.base), (0.0, 0));
        assert_eq!(a.settle().pos, 0.0);
    }
}

/// A focused row as wide as the view, or wider, moves up and down only, also
/// where the view crosses the mark at which the stretch moves.
#[test]
fn a_wide_focused_row_keeps_the_sideways_position() {
    for (width, x) in [(200.0, 0.0), (300.0, 0.0), (300.0, 40.0)] {
        let mut a = App::near_edge(500_000);
        a.both = Some(width);
        a.go = Some((500_700, Some(Align::Min)));
        a.pass(vec![]);
        a.pass(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(-x, 0.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        }]);
        for _ in 0..30 {
            a.pass(vec![]);
        }
        let s = a.pass(vec![]);
        assert!((s.x - x).abs() < 0.1, "{}", s.x);
        // Down to the mark, then over it during the focus scroll.
        let edge = 1082.0 * 37.0 - 200.0 - 10_000.0 - 10.0;
        a.nudge = (edge - (s.pos - s.base as f64 * 37.0)) as f32;
        let s = a.pass(vec![]);
        let beside = s.last_key();
        a.focus = Some(beside);
        assert_eq!(a.pass(vec![]).base, s.base);
        // Over the mark while the focus scroll is pending: the stretch waits.
        a.nudge = 20.0;
        assert_eq!(a.pass(vec![]).base, s.base);
        let end = a.settle();
        assert_ne!(end.base, s.base);
        assert_eq!(end.x, s.x, "width {width}");
        assert_eq!(end.focused, Some(beside));
        assert!((end.y(beside) - 131.5).abs() <= 1.0, "{}", end.y(beside));
    }
}

/// In a list shorter than a stretch the rows above are part of it, so the
/// offset moves when some come: a focus scroll under way still arrives.
#[test]
fn a_focus_scroll_arrives_while_rows_come_above() {
    for (count, row) in [(500, 100), (M, 500_000)] {
        let mut a = App::at(count, row);
        let beside = a.pass(vec![]).last_key();
        a.focus = Some(beside);
        a.pass(vec![]);
        // egui gets there in two passes.
        a.insert(1);
        a.pass(vec![]);
        for _ in 0..5 {
            a.insert(1);
            let s = a.pass(vec![]);
            assert_eq!(s.focused, Some(beside));
            assert!(
                (s.y(beside) - 131.5).abs() <= 1.0,
                "{count}: {}",
                s.y(beside)
            );
        }
    }
}

/// At the list's end the `f32` offset can lie a little past the true end:
/// that is no change of the list, and a target under way stays.
#[test]
fn targets_at_the_end_of_the_list() {
    for (h, ppp) in [(56.0 / 1.5, 1.5), (100.0 / 3.0, 3.0), (47.0 / 1.25, 1.25)] {
        for count in M..M + 4 {
            let mut a = App::new(count);
            (a.h, a.ppp) = (h, ppp);
            let mut a = a.gone_to(count - 1);
            let above = a.settle().rows[0].0;
            a.target = Some((above, Some(Align::Center)));
            a.pass(vec![]);
            let y = a.settle().y(above);
            let want = TOP + (VIEW - h) / 2.0;
            assert!((y - want).abs() <= 1.0, "{h} {count}: {y}, not {want}");
        }
    }
}

/// A smooth scroll goes on and arrives as if no row had come or gone above,
/// also in a list shorter than a stretch.
#[test]
fn a_smooth_target_arrives_while_rows_come_and_go_above() {
    // The rows that come above in each pass of the scroll.
    let single = |at: usize, k: i64| (0..60).map(|i| if i == at { k } else { 0 }).collect();
    let mut cases: Vec<Vec<i64>> = [0, 1, 2, 5, 9].map(|at| single(at, 1)).to_vec();
    cases.extend([single(3, -1), single(4, -60), single(4, 2000), vec![1; 60]]);
    cases.push((0..60).map(|i| if i % 2 == 0 { 3 } else { -2 }).collect());
    for (count, row) in [(500, 100), (1100, 100), (M, 500_000)] {
        for align in [Some(Align::Center), None] {
            for case in &cases {
                let start = || {
                    let mut a = App::at(count, row);
                    let beside = a.pass(vec![]).last_key();
                    a.target = Some((beside, align));
                    a.pass(vec![]);
                    (a, beside)
                };
                let ((mut a, beside), (mut still, _)) = (start(), start());
                for (i, k) in case.iter().enumerate() {
                    a.insert(*k);
                    let (y, want) = (a.pass(vec![]), still.pass(vec![]));
                    assert!(!y.user, "{count} {align:?} {case:?}");
                    let (y, want) = (y.y(beside), want.y(beside));
                    assert!(
                        (y - want).abs() < 0.1,
                        "{count} {align:?} {case:?}, pass {i}: {y}, not {want}"
                    );
                }
                assert!(a.settle().y(beside) <= TOP + VIEW - 37.0);
            }
        }
    }
}

/// The user and a new target end the scroll the area took over.
#[test]
fn a_smooth_target_over_an_insert_gives_way() {
    let start = || {
        let mut a = App::at(500, 100);
        let beside = a.pass(vec![Event::PointerMoved(MID)]).last_key();
        a.target = Some((beside, Some(Align::Center)));
        a.pass(vec![]);
        a.insert(1);
        for _ in 0..3 {
            a.pass(vec![]);
        }
        (a, beside)
    };
    let (mut a, beside) = start();
    a.pass(vec![wheel(200.0)]);
    let end = a.settle();
    assert!(end.pos < 101.0 * 37.0, "{end:?}");
    let (mut a, _) = start();
    a.go = Some((10, Some(Align::Min)));
    a.pass(vec![]);
    assert_eq!(a.settle().pos, 370.0);
    let (mut a, _) = start();
    a.target = Some((beside - 3, Some(Align::Max)));
    a.pass(vec![]);
    let y = a.settle().y(beside - 3);
    let gap = a.ctx.global_style().spacing.item_spacing.y;
    assert!((y - (TOP + VIEW - 37.0 - gap)).abs() <= 1.0, "{y}");
    let (mut a, _) = start();
    let above = a.pass(vec![]).rows[0].0;
    a.focus = Some(above);
    a.pass(vec![]);
    let y = a.settle().y(above);
    assert!((y - 131.5).abs() <= 1.0, "focus: {y}");
}

#[test]
fn a_smooth_target_arrives_at_a_new_row_height() {
    for (count, row) in [(500, 100), (M, 500_000)] {
        for h in [20.0, 50.0, 74.0] {
            for k in [0, 1] {
                // The row, its alignment, and the share of the free room
                // above it at the end.
                for (last, align, share) in [
                    (true, Some(Align::Center), 0.5),
                    (true, None, 1.0),
                    (false, Some(Align::Center), 0.5),
                    (false, None, 0.0),
                ] {
                    let mut a = App::at(count, row);
                    let s = a.pass(vec![]);
                    let key = if last { s.last_key() } else { s.rows[0].0 };
                    a.target = Some((key, align));
                    for _ in 0..4 {
                        a.pass(vec![]);
                    }
                    a.h = h;
                    a.insert(k);
                    let y = a.settle().y(key);
                    let want = TOP + (VIEW - h) * share;
                    // egui keeps the item spacing beside the row.
                    assert!(
                        (y - want).abs() <= 8.0,
                        "{count} {h} {k} {align:?}: {y}, not {want}"
                    );
                }
            }
        }
    }
}

/// With an odd number of whole rows in view and no item spacing a row at
/// an end of the view also fits its centre: the scroll of a row into view
/// ends at the end it went to.
#[test]
fn a_smooth_target_ends_at_the_end_it_goes_to() {
    for last in [true, false] {
        for h in [20.0, 50.0, 74.0] {
            let mut a = App::new(M);
            a.ctx.all_styles_mut(|s| s.spacing.item_spacing.y = 0.0);
            // Five rows in the view of 200 points.
            a.h = 40.0;
            let mut a = a.gone_to(500_000);
            a.pass(vec![]);
            let key = if last { 500_005 } else { 499_999 };
            a.target = Some((key, None));
            for _ in 0..4 {
                a.pass(vec![]);
            }
            a.h = h;
            let y = a.settle().y(key);
            let want = TOP + if last { VIEW - h } else { 0.0 };
            assert!((y - want).abs() <= 1.0, "{last} {h}: {y}, not {want}");
        }
    }
}

/// The thumb at the end of its track means the end of the list, and else
/// the rows it stands at.
#[test]
fn a_thumb_drag_holds_while_rows_come_above() {
    for count in [500, M] {
        let drag = |to: f32| {
            let mut a = App::at(count, count / 2);
            let s = a.pass(vec![Event::PointerMoved(pos2(BAR, 60.0))]);
            let from = s.thumb.expect("bar").center();
            a.pass(vec![Event::PointerMoved(from)]);
            a.pass(pointer_down(from));
            a.pass(vec![Event::PointerMoved(from + vec2(0.0, to))]);
            a
        };
        let mut a = drag(1000.0);
        a.insert(10);
        let end = (count + 10) as f64 * 37.0 - 200.0;
        assert_eq!(a.pass(vec![]).pos, end, "{count}");
        assert_eq!(a.settle().pos, end);
        let mut a = drag(-1000.0);
        a.insert(10);
        assert_eq!(a.pass(vec![]).pos, 0.0, "{count}");
        let (mut a, mut still) = (drag(30.0), drag(30.0));
        a.insert(10);
        let way = a.pass(vec![]).pos - still.pass(vec![]).pos;
        assert!((way - 370.0).abs() < 0.01, "{count}: {way}");
    }
}

/// Tab into the list while the page still scrolls: the page ends where it does
/// for an area without a list.
#[test]
fn tab_into_the_list_of_a_page_that_scrolls() {
    let run = |plain: bool, step: f32, passes: usize| {
        let mut a = App::new(M);
        (a.nested, a.plain) = (true, plain);
        a.pass(vec![]);
        a.pass(vec![]);
        // At its end, the area leaves the wheel to the page.
        a.pass(key(Key::Tab));
        a.pass(key(Key::End));
        a.pass(vec![]);
        a.ctx
            .memory_mut(|m| m.surrender_focus(m.focused().expect("the viewport")));
        a.pass(vec![Event::PointerMoved(pos2(150.0, 240.0))]);
        a.pass(vec![wheel(-120.0)]);
        for _ in 0..30 {
            a.pass(vec![]);
        }
        let before = a.pass(vec![]).outer;
        assert!((before - 120.0).abs() < 0.1, "{before}");
        // A trackpad moves the page by all of it in one pass.
        for (phase, dy) in [
            (egui::TouchPhase::Start, 0.0),
            (egui::TouchPhase::Move, step),
        ] {
            a.pass(vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, dy),
                phase,
                source: egui::MouseWheelSource::Trackpad,
                modifiers: Modifiers::NONE,
            }]);
        }
        for _ in 0..passes {
            a.pass(vec![]);
        }
        a.pass(key(Key::Tab));
        for _ in 0..30 {
            a.pass(vec![]);
        }
        let s = a.pass(vec![]);
        assert!(s.viewport_focus);
        s.outer
    };
    for step in [2.0, 7.0, 20.0, -20.0] {
        for passes in 0..3 {
            let (list, plain) = (run(false, step, passes), run(true, step, passes));
            assert_eq!((list, plain), (0.0, 0.0), "{step}, after {passes} passes");
        }
    }
}

/// A list 2000 points wide after a touch fling both ways.
fn flung_both_ways() -> App {
    let mut a = App::new(M);
    a.both = Some(2000.0);
    let mut a = a.gone_to(500_000);
    let mut p = pos2(250.0, 200.0);
    a.pass(vec![touch(p, egui::TouchPhase::Start)]);
    a.pass(vec![Event::PointerMoved(p)]);
    a.pass(pointer_down(p));
    for _ in 0..5 {
        p -= vec2(20.0, 20.0);
        a.pass(vec![Event::PointerMoved(p)]);
    }
    a.pass(pointer_up(p));
    for _ in 0..3 {
        a.pass(vec![]);
    }
    a
}

#[test]
fn a_jump_leaves_the_sideways_scroll_alone() {
    // A fling, and a smooth scroll to the middle of a row.
    let to_row = || {
        let mut a = App::new(M);
        a.both = Some(2000.0);
        let mut a = a.gone_to(500_000);
        let row = a.pass(vec![]).last_key();
        a.target = Some((row, Some(Align::Center)));
        for _ in 0..4 {
            a.pass(vec![]);
        }
        a
    };
    for start in [&flung_both_ways as &dyn Fn() -> App, &to_row] {
        let (mut a, mut still) = (start(), start());
        a.go = Some((10, Some(Align::Min)));
        let first = still.passes[0].left;
        for i in 0..200 {
            let (s, r) = (a.pass(vec![]), still.pass(vec![]));
            assert!(
                (s.left - r.left).abs() <= 1.0,
                "pass {i}: {}, not {}",
                s.left,
                r.left
            );
            assert_eq!(s.pos, 370.0);
        }
        let way = first - still.pass(vec![]).left;
        assert!(way > 100.0, "{way}");
    }
}

/// A finger on the content stops the fling that went on over a jump.
#[test]
fn a_finger_stops_the_sideways_fling_after_a_jump() {
    let mut a = flung_both_ways();
    a.go = Some((10, Some(Align::Min)));
    for _ in 0..3 {
        a.pass(vec![]);
    }
    a.pass(vec![touch(MID, egui::TouchPhase::Start)]);
    a.pass(pointer_down(MID));
    let held = a.pass(vec![]).left;
    for _ in 0..5 {
        assert_eq!(a.pass(vec![]).left, held);
    }
    a.pass(pointer_up(MID));
    assert_eq!(a.pass(vec![]).left, held);
    assert_eq!(a.pass(vec![]).left, held);
}

/// A tap or a click on the content leaves the focus with the viewport, as in
/// an area without a list; one beside the list takes it away.
#[test]
fn a_tap_on_the_content_keeps_the_focus() {
    // On a row, and beside the rows.
    for (x, touches) in [(150.0, true), (270.0, true), (150.0, false), (270.0, false)] {
        let at = pos2(x, 150.0);
        let mut a = App::at(M, 500_000);
        let tap = |a: &mut App, at: Pos2| {
            if touches {
                a.pass(vec![touch(at, egui::TouchPhase::Start)]);
            }
            a.pass(vec![Event::PointerMoved(at)]);
            a.pass(pointer_down(at));
            a.pass(pointer_up(at));
            a.pass(vec![])
        };
        tap(&mut a, at);
        a.pass(key(Key::Tab));
        assert!(a.pass(vec![]).viewport_focus);
        assert!(tap(&mut a, at).viewport_focus, "{x} {touches}");
        let before = a.settle().pos;
        a.pass(key(Key::PageDown));
        assert_eq!(a.settle().pos - before, 175.0);
        assert!(!tap(&mut a, pos2(500.0, 350.0)).viewport_focus);
    }
    // A row that takes the focus on the click gets it.
    let mut a = App::at(M, 500_000);
    a.pass(key(Key::Tab));
    a.pass(pointer_down(MID));
    a.focus = Some(500_002);
    a.pass(pointer_up(MID));
    assert_eq!(a.pass(vec![]).focused, Some(500_002));
}
