//! `TableUi::remote_rows`: a `RemoteRows` store behind the real table, with
//! the fake server of `table_store`.

mod common;
#[allow(dead_code, reason = "shared with table_store, which uses the rest")]
#[path = "table_store/server.rs"]
mod server;

use egui::accesskit::Role;
use egui::{pos2, vec2, Align, Color32, Event, Key as Press, Modifiers, Pos2, Rect, Sense, Vec2};
use server::{Key, Message, Row, Server, Store};
use shadcn_egui::components::button::{Button, ButtonSize};
use shadcn_egui::components::input::Input;
use shadcn_egui::components::table::{
    Column, RemoteRows, RowChange, RowFailure, RowRequest, RowWindow, Table, TableView,
};
use shadcn_egui::style::Style;
use shadcn_egui::{Palette, Theme};
use std::collections::HashMap;
use std::time::Duration;

const FRAME: f64 = 1.0 / 60.0;
/// The height of the view, below a header of 41 points (nova).
const VIEW: f32 = 440.0;
const HEADER: f32 = 41.0;
/// The height of a row with a text field, and its line.
const LINE: f32 = 49.0;
/// A pointer over the rows' text.
const MID: Pos2 = pos2(20.0, 250.0);

/// What one pass showed.
#[derive(Clone, Debug, Default)]
struct Seen {
    /// Index, key and place of each row the closure drew.
    rows: Vec<(u64, Key, Rect)>,
    /// The top of the view.
    top: f32,
    /// The first column's right edge.
    second: f32,
    third: f32,
    focused: Option<Key>,
    clicked: Vec<Key>,
    /// The ids of `rows`.
    ids: Vec<egui::Id>,
}

struct App {
    ctx: egui::Context,
    time: f64,
    room: Vec2,
    store: Store,
    server: Server,
    /// A view of the columns "a", "b" and "c", where a test needs one.
    view: Option<TableView>,
    /// egui discards the first pass of the next frame.
    discard: bool,
    /// egui discards the first pass of every frame, and knows so before the table.
    discards: bool,
    /// Rows hold a text field for this map, in place of a button.
    texts: Option<HashMap<Key, String>>,
    /// Rows hold a label in place of a button.
    plain: bool,
    /// The text of the button.
    button: &'static str,
    /// Request the focus for the widget of this row.
    focus: Option<Key>,
    name: fn(Key) -> String,
    out: Option<egui::FullOutput>,
    last: Seen,
    delay: Duration,
}

impl App {
    fn with(store: Store, rows: u32) -> Self {
        let ctx = egui::Context::default();
        Theme::new(Style::nova(), Palette::light(), Palette::dark(), 10.0).apply(&ctx);
        ctx.set_theme(egui::Theme::Light);
        ctx.enable_accesskit();
        Self {
            ctx,
            time: 0.0,
            room: vec2(640.0, HEADER + VIEW),
            store,
            server: Server::new(rows),
            view: None,
            discard: false,
            discards: false,
            texts: None,
            plain: false,
            button: "Go",
            focus: None,
            name: |key| format!("Row {key}"),
            out: None,
            last: Seen::default(),
            delay: Duration::MAX,
        }
    }

    fn new(rows: u32) -> Self {
        Self::with(Store::new().anchor_by_key(true), rows)
    }

    /// At rest with row `top` at the top.
    fn at(rows: u32, top: u64) -> Self {
        let mut app = Self::new(rows);
        app.rest();
        app.store.scroll_to_index(top);
        app.rest();
        app
    }

    fn still(self) -> Self {
        self.ctx.all_styles_mut(|s| s.animation_time = 0.0);
        self
    }

    fn receive(&mut self) {
        for message in self.server.receive(self.time) {
            match message {
                Message::Answer(id, window) => drop(self.store.answer(id, window)),
                Message::Failed(id, why) => self.store.fail(id, why),
                Message::Changed(list, change) => self.store.changed(list, change),
                Message::Closed(list, why) => self.store.closed(list, why),
            }
        }
    }

    /// The next frame, 1/60 s later.
    fn frame(&mut self, events: Vec<Event>) -> Seen {
        self.time += FRAME;
        self.receive();
        self.show(events)
    }

    /// A frame without a word from the server.
    fn show(&mut self, events: Vec<Event>) -> Seen {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 1100.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let ctx = self.ctx.clone();
        let mut seen = Seen::default();
        let mut discard = std::mem::take(&mut self.discard);
        let discards = self.discards;
        let (room, name, plain) = (self.room, self.name, self.plain);
        let button = self.button;
        let view = &mut self.view;
        let (store, texts, focus) = (&mut self.store, &mut self.texts, self.focus.take());
        let out = ctx.run_ui(raw, |ui| {
            // The clicks of all passes count, of the rest the last one.
            seen = Seen {
                clicked: std::mem::take(&mut seen.clicked),
                ..Seen::default()
            };
            if discards && ui.ctx().current_pass_index() == 0 {
                ui.ctx().request_discard("a test");
            }
            let place = Rect::from_min_size(Pos2::ZERO, room);
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(place));
            let mut table = Table::new().columns([
                Column::auto().id("a"),
                Column::auto().id("b"),
                Column::remainder().id("c"),
            ]);
            if let Some(view) = view.as_mut() {
                table = table.view(view);
            }
            table.row_height(LINE).show(&mut ui, |t| {
                let header = t.header(|r| {
                    r.head("Head");
                    let mut left = || r.head("Head").map_or(f32::NAN, |head| head.rect.left());
                    (seen.second, seen.third) = (left(), left());
                });
                seen.top = header.response.rect.bottom();
                t.remote_rows(store, |row, contents| {
                    let (index, key) = (contents.index, *contents.key);
                    let row = row.sense(Sense::click()).show(|r| {
                        r.text(name(key));
                        if plain {
                            r.cell(|ui| ui.label("Text"));
                            r.text("Text");
                            return;
                        }
                        r.cell(|ui| {
                            let widget = match texts {
                                Some(texts) => {
                                    let text = texts.entry(key).or_default();
                                    ui.add(Input::new(text))
                                }
                                None => ui.add(Button::new(button).size(ButtonSize::Xs)),
                            };
                            if focus == Some(key) {
                                widget.request_focus();
                            }
                            if widget.has_focus() {
                                seen.focused = Some(key);
                            }
                            if widget.clicked() {
                                seen.clicked.push(key);
                            }
                        });
                        r.text(format!("{}", contents.1));
                    });
                    seen.ids.push(row.response.id);
                    seen.rows.push((index, key, row.response.rect));
                });
                if store.count() == Some(0) {
                    t.row()
                        .show(|r| r.cell_span(3, |ui| ui.label("No results.")));
                }
            });
            if std::mem::take(&mut discard) {
                ui.ctx().request_discard("a test");
            }
        });
        for request in self.store.take_requests() {
            self.server.ask(self.time, request);
        }
        self.delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        self.out = Some(common::no_textures(out));
        self.last = seen.clone();
        seen
    }

    /// Frames until nothing is under way and nothing moves.
    fn rest(&mut self) -> Seen {
        for _ in 0..2000 {
            let seen = self.frame(vec![]);
            // A caret blinks twice a second.
            let quiet = self.delay > Duration::from_millis(200) && !self.store.is_loading();
            if quiet && self.server.next_message().is_none() {
                return seen;
            }
        }
        panic!(
            "no rest, wake in {:?}, {:?}",
            self.delay,
            self.store.error()
        );
    }

    /// Frames only when the table asks for one or the server has a message,
    /// until neither does.
    fn sleep_until_quiet(&mut self) -> Seen {
        for _ in 0..200 {
            let wake = (self.delay < Duration::MAX).then_some(self.time + self.delay.as_secs_f64());
            let next = [wake, self.server.next_message()];
            let Some(at) = next.into_iter().flatten().min_by(f64::total_cmp) else {
                return self.last.clone();
            };
            self.time = at.max(self.time + FRAME);
            self.receive();
            self.show(vec![]);
        }
        panic!("no rest, {:?}", self.store.error());
    }

    fn requests(&self) -> usize {
        self.server.log.len()
    }

    /// The skeleton bars that were painted, and their colours.
    fn bars(&self) -> Vec<(Rect, Color32)> {
        let fills = common::box_fills(self.out.as_ref().expect("a frame"));
        let bar = |r: &Rect| (r.height() - 15.0).abs() < 1.1 && r.width() > 3.0;
        fills.into_iter().filter(|(r, _)| bar(r)).collect()
    }

    /// The scroll bar's thumb.
    fn thumb(&self) -> Option<Rect> {
        let fills = common::box_fills(self.out.as_ref().expect("a frame"));
        let thumb = |r: &Rect| r.width() < 14.0 && r.height() > 16.0 && r.left() > 600.0;
        fills.into_iter().map(|f| f.0).rfind(thumb)
    }

    fn table_node(&self) -> egui::accesskit::Node {
        let out = self.out.as_ref().expect("a frame");
        let update = out.platform_output.accesskit_update.as_ref();
        let mut nodes = update.expect("nodes").nodes.iter();
        let table = nodes.find(|n| n.1.role() == Role::Table);
        table.expect("a table").1.clone()
    }
}

impl Seen {
    fn top_of(&self, key: Key) -> f32 {
        let row = self.rows.iter().find(|row| row.1 == key);
        row.unwrap_or_else(|| panic!("no row {key}: {:?}", self.rows))
            .2
            .top()
    }

    /// The first row in view, in rows from the list's top.
    fn place(&self) -> f64 {
        let row = self.rows.iter().find(|r| r.2.bottom() > self.top + 0.05);
        let (index, _, rect) = row.expect("a row in view");
        *index as f64 + f64::from((self.top - rect.top()) / LINE)
    }

    /// The rows in view fill it, one below the other.
    fn check_full(&self) {
        let (first, last) = (self.rows[0].2, self.rows[self.rows.len() - 1].2);
        assert!(first.top() <= self.top + 0.05, "{:?}", self.rows);
        assert!(last.bottom() >= HEADER + VIEW - 0.05, "{:?}", self.rows);
        for pair in self.rows.windows(2) {
            assert_eq!(pair[0].0 + 1, pair[1].0);
            assert!((pair[0].2.bottom() - pair[1].2.top()).abs() < 0.05);
        }
    }
}

fn button(pos: Pos2, pressed: bool) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        },
    ]
}

fn wheel(by: f32) -> Vec<Event> {
    vec![
        Event::PointerMoved(MID),
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, by),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        },
    ]
}

fn press(key: Press) -> Vec<Event> {
    vec![Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]
}

#[test]
fn first_answer_fills_the_screen() {
    let mut app = App::new(1000);
    let seen = app.frame(vec![]);
    assert!(seen.rows.is_empty());
    // 440 points are 8.98 rows: 9, in three columns.
    let bars = app.bars();
    assert_eq!(bars.len(), 27, "{bars:?}");
    let last = bars.iter().map(|b| b.0.bottom()).fold(0.0, f32::max);
    assert!(last > HEADER + VIEW - LINE, "{bars:?}");
    assert_eq!(app.requests(), 1);
    while app.store.count().is_none() {
        app.frame(vec![]);
    }
    app.frame(vec![]).check_full();
    assert_eq!((app.requests(), app.bars().len()), (1, 0));
}

#[test]
fn placeholders_then_rows() {
    let mut app = App::at(10_000, 0);
    assert!(!app.table_node().is_busy());
    app.store.scroll_to_index(5000);
    let seen = app.frame(vec![]);
    assert!(seen.rows.is_empty() && app.bars().len() >= 27);
    assert!(app.table_node().is_busy());
    assert_eq!(app.delay, Duration::ZERO, "they pulse");
    let seen = app.rest();
    seen.check_full();
    assert_eq!(seen.place(), 5000.0);
    assert!(app.bars().is_empty() && !app.table_node().is_busy());
    assert!(seen.rows.iter().all(|row| row.0 == u64::from(row.1)));
}

#[test]
fn placeholder_bars_stand_in_their_columns() {
    let mut app = App::at(1000, 0).still();
    let text = app.rest().second;
    app.store.scroll_to_index(500);
    app.frame(vec![]);
    let bars = app.bars();
    // Three quarters of a column, the second one from its text on.
    assert!(
        bars.iter().any(|b| (b.0.left() - text).abs() < 1.1),
        "{text}"
    );
    assert!((bars[0].0.left() - 8.0).abs() < 1.1, "{bars:?}");
    // Its own padding, and the second one's on the left.
    let room = text - 24.0;
    assert!(
        (bars[0].0.width() - 0.75 * room).abs() < 1.6,
        "{bars:?} {room}"
    );
}

/// The opacity of the first bar in each of some frames.
fn pulse(app: &mut App, frames: usize) -> Vec<u8> {
    let alpha = |_| {
        app.frame(vec![]);
        app.bars()[0].1.a()
    };
    (0..frames).map(alpha).collect()
}

#[test]
fn pulse_stops_after_final() {
    let mut app = App::new(1000);
    app.server.network.delay = 100.0..100.0;
    let way = pulse(&mut app, 120);
    let (least, most) = (way.iter().min(), way.iter().max());
    assert!(least.is_some_and(|a| (126..130).contains(a)), "{way:?}");
    assert!(most.is_some_and(|a| *a > 250), "{way:?}");
    // cubic-bezier(0.4, 0, 0.6, 1): at 1/4 of its time 0.129 of the way.
    assert!((i32::from(way[14]) - 239).abs() <= 2, "{way:?}");
    assert_eq!(app.delay, Duration::ZERO);
    assert!(app.table_node().is_busy());
    let id = app.server.log[0].1.id;
    app.store.fail(id, RowFailure::Final("gone".into()));
    app.frame(vec![]);
    assert!(!app.table_node().is_busy(), "nothing loads");
    assert_eq!(pulse(&mut app, 5), [255; 5]);
    assert_eq!(app.delay, Duration::MAX);
    assert_eq!(app.requests(), 1);
}

#[test]
fn pulse_stands_still_under_reduced_motion() {
    let mut app = App::new(1000).still();
    app.server.network.delay = 100.0..100.0;
    assert_eq!(pulse(&mut app, 70), [255; 70]);
    // Only the limit for the request wakes the app.
    assert!(
        (28.0..30.0).contains(&app.delay.as_secs_f64()),
        "{:?}",
        app.delay
    );
}

#[test]
fn idle_table_does_not_repaint() {
    let mut app = App::at(1000, 300);
    let requests = app.requests();
    for _ in 0..20 {
        app.frame(vec![]);
        assert_eq!(app.delay, Duration::MAX);
    }
    assert_eq!(app.requests(), requests);
}

#[test]
fn wakes_itself_for_a_retry() {
    let mut app = App::new(1000).still();
    app.server.network.fails = 1.0;
    while app.store.error().is_none() {
        app.frame(vec![]);
    }
    app.server.network.fails = 0.0;
    app.show(vec![]);
    assert!(
        (0.9..=1.0).contains(&app.delay.as_secs_f64()),
        "{:?}",
        app.delay
    );
    let mut frames = 0;
    while app.requests() == 1 {
        app.time += app.delay.as_secs_f64();
        app.show(vec![]);
        frames += 1;
    }
    assert!(frames <= 4, "{frames} frames");
    app.rest().check_full();
}

#[test]
fn focus_stays_with_the_key() {
    let mut app = App::at(5000, 300);
    app.focus = Some(304);
    app.frame(vec![]);
    let before = app.rest();
    assert_eq!(before.focused, Some(304));
    // Rows come above, then go.
    app.server.insert(app.time, 0, 7);
    let seen = app.rest();
    assert_eq!(
        (seen.focused, seen.top_of(304)),
        (Some(304), before.top_of(304))
    );
    app.server.delete(app.time, 10..40);
    let seen = app.rest();
    assert_eq!(
        (seen.focused, seen.top_of(304)),
        (Some(304), before.top_of(304))
    );
    // Far away, and changed there.
    app.store.scroll_to_index(3000);
    assert_eq!(app.rest().focused, Some(304));
    app.server.insert(app.time, 0, 5);
    let seen = app.rest();
    assert_eq!(seen.focused, Some(304));
    assert!(!(HEADER..HEADER + VIEW).contains(&(seen.top_of(304) + LINE / 2.0)));
    app.store.scroll_to_index(284);
    assert_eq!(app.rest().focused, Some(304));
    assert!(app.rest().top_of(304) > HEADER);
}

#[test]
fn a_deleted_row_keeps_the_focus_and_its_text() {
    let mut app = App::at(5000, 300);
    app.texts = Some(HashMap::new());
    app.focus = Some(304);
    app.frame(vec![]);
    app.frame(vec![Event::Text("ab".into())]);
    app.server.delete(app.time, 304..305);
    let seen = app.rest();
    assert_eq!(seen.focused, Some(304));
    // Other rows fill the view, and it is out of it.
    assert!(seen.top_of(304) >= HEADER + VIEW - 0.05, "{:?}", seen.rows);
    app.frame(vec![Event::Text("c".into())]);
    assert_eq!(app.texts.as_ref().expect("texts")[&304], "abc");
    assert_eq!(app.rest().place(), 300.0);
}

/// Nobody sees a deleted row again at its old place.
#[test]
fn a_deleted_row_with_the_focus_does_not_come_back() {
    let mut app = App::at(5000, 300);
    app.focus = Some(304);
    app.frame(vec![]);
    app.server.delete(app.time, 304..305);
    app.rest();
    app.store.scroll_to_index(3000);
    assert_eq!(app.rest().focused, Some(304));
    app.server.network.delay = 0.5..0.5;
    app.store.scroll_to_index(300);
    for _ in 0..60 {
        let seen = app.frame(vec![]);
        assert_eq!(seen.focused, Some(304));
        assert!(seen.top_of(304) >= HEADER + VIEW - 0.05, "{:?}", seen.rows);
    }
    assert_eq!(app.rest().place(), 300.0);
}

#[test]
fn a_slow_scroll_shows_no_placeholder() {
    let mut app = App::at(5000, 500);
    for frame in 0..600 {
        app.frame(wheel(-10.0));
        assert!(app.bars().is_empty(), "frame {frame}");
    }
    assert!(app.rest().place() > 600.0);
}

/// A wheel with 8 notches of 100 points per second. A notch is a peak in the
/// speed, and the lower the table, the higher the peak in screens per second.
#[test]
fn a_quick_wheel_shows_no_blank_rows_for_long() {
    // A small page, so that the view is soon past the first rows loaded.
    let mut app = App::with(Store::new().page_size(40), 5000);
    app.plain = true;
    app.room.y = HEADER + LINE * 10.0;
    app.rest();
    let (mut blank, mut longest) = (0, 0);
    for frame in 0..200 {
        let notch = frame * 8 / 60 != (frame + 1) * 8 / 60;
        app.frame(if notch { wheel(-100.0) } else { vec![] });
        blank = if app.bars().is_empty() { 0 } else { blank + 1 };
        longest = longest.max(blank);
    }
    // 0.3 s.
    assert!(longest <= 18, "blank for {longest} frames");
    assert!(app.rest().place() > 40.0);
}

#[test]
fn clicks_and_typing_while_rows_come_above() {
    let mut app = App::at(5000, 300);
    app.texts = Some(HashMap::new());
    app.focus = Some(303);
    app.frame(vec![]);
    let top = app.rest().top_of(303);
    let mut typed = String::new();
    for i in 0..60 {
        app.server.insert(app.time, 0, 1);
        let letter = char::from(b'a' + i % 26).to_string();
        typed.push_str(&letter);
        let seen = app.frame(vec![Event::Text(letter)]);
        assert_eq!((seen.focused, seen.top_of(303)), (Some(303), top), "{i}");
    }
    assert_eq!(app.texts.as_ref().expect("texts")[&303], typed);

    // A press and its release, with a change taken in between.
    let mut app = App::at(5000, 300);
    let seen = app.rest();
    let at = pos2(seen.second + 6.0, seen.top_of(305) + LINE / 2.0);
    for _ in 0..5 {
        app.server.insert(app.time, 0, 3);
        app.frame(button(at, true));
        let before = app.store.count();
        while app.store.count() == before {
            assert_eq!(app.frame(vec![]).clicked, []);
        }
        assert_eq!(app.frame(button(at, false)).clicked, [305]);
        app.rest();
    }
}

#[test]
fn one_million_rows_end_to_end() {
    let mut app = App::at(1_000_000, 0);
    app.frame(vec![Event::PointerMoved(pos2(635.0, 200.0))]);
    let thumb = app.rest_with_thumb().center();
    let mut most = 0;
    app.frame(button(thumb, true));
    for i in 0..=40 {
        let y = thumb.y + (HEADER + VIEW + 60.0 - thumb.y) * i as f32 / 40.0;
        most = most.max(
            app.frame(vec![Event::PointerMoved(pos2(thumb.x, y))])
                .rows
                .len(),
        );
    }
    app.frame(button(pos2(thumb.x, HEADER + VIEW + 60.0), false));
    let seen = app.rest();
    seen.check_full();
    let (index, key, rect) = *seen.rows.last().expect("rows");
    assert_eq!((index, key), (999_999, 999_999));
    assert!((rect.bottom() - (HEADER + VIEW)).abs() < 0.1, "{rect:?}");
    assert!(most.max(seen.rows.len()) <= 9 + 3, "{most}");
    let held = (990_000..1_000_000)
        .filter(|&i| app.store.get(i).is_some())
        .count();
    assert!((100..=214).contains(&held), "{held} held");
    assert!(app.store.get(0).is_none());
    assert!(app.requests() < 15, "{} requests", app.requests());
}

impl App {
    /// The thumb, with the pointer over the table.
    fn rest_with_thumb(&mut self) -> Rect {
        self.rest();
        self.thumb().expect("a thumb")
    }
}

#[test]
fn no_bar_before_the_first_answer() {
    let mut app = App::new(1000);
    app.server.network.delay = 1.0..1.0;
    let first = |app: &App| app.bars()[0].0;
    app.frame(vec![Event::PointerMoved(MID)]);
    let place = first(&app);
    for _ in 0..20 {
        app.frame(wheel(-50.0));
        assert_eq!((app.thumb(), first(&app)), (None, place));
    }
    app.rest();
    assert!(app.rest_with_thumb().height() > 16.0);
}

#[test]
fn no_glide_with_focus_in_a_remote_row() {
    let mut app = App::at(1000, 0);
    app.focus = Some(2);
    app.frame(vec![]);
    let top = app.rest().top_of(2);
    app.server.insert(app.time, 0, 3);
    for _ in 0..90 {
        assert_eq!(app.frame(vec![]).top_of(2), top);
    }
    assert_eq!(app.store.new_above(), 3);
}

/// The way of the view to the list's top after a change there.
fn way(app: &mut App, discard: bool) -> Vec<f64> {
    let mut way = vec![];
    for _ in 0..60 {
        app.discard = discard;
        way.push(app.frame(vec![]).place());
    }
    assert_eq!(app.rest().place(), 0.0);
    way
}

#[test]
fn new_rows_glide_in_at_the_top() {
    let mut app = App::at(1000, 0);
    app.server.insert(app.time, 0, 3);
    let way = way(&mut app, false);
    let start = way.iter().position(|at| *at > 0.0).expect("a glide");
    assert!((way[start] - 3.0).abs() < 0.01, "{way:?}");
    assert!(way[start..].windows(2).all(|w| w[1] <= w[0]), "{way:?}");
    assert!(way[start + 24] > 0.0 && way[start + 31] == 0.0, "{way:?}");
}

/// A finger that began on a row does not leave the focus there, which would
/// hold the view.
#[test]
fn new_rows_glide_in_after_a_pan_that_began_on_a_row() {
    for by in [common::Backend::Winit, common::Backend::Web] {
        let mut app = App::at(1000, 0);
        app.plain = true;
        app.rest();
        let to = |step: f32| MID + vec2(0.0, 10.0 * step);
        app.frame(by.touch_down(to(0.0)));
        // Up the list, and back to its top.
        for step in [-1.0, -2.0, -4.0, -6.0, -3.0, 0.0, 3.0, 6.0] {
            app.frame(by.touch_move(to(step)));
        }
        app.frame(by.touch_up(to(6.0)));
        assert_eq!(app.rest().place(), 0.0);
        assert_eq!(app.ctx.memory(|m| m.focused()), None, "{by:?}");
        app.server.insert(app.time, 0, 3);
        let way = way(&mut app, false);
        assert!(way.iter().any(|at| *at > 0.0), "{by:?}: {way:?}");
    }
}

/// A pass that egui discards neither loses nor doubles what the store told.
#[test]
fn discarded_passes_with_all_that_is_due() {
    // A glide.
    let ways = [false, true].map(|discard| {
        let mut app = App::at(1000, 0);
        app.server.insert(app.time, 0, 3);
        way(&mut app, discard)
    });
    for (a, b) in ways[0].iter().zip(&ways[1]) {
        assert!((a - b).abs() < 0.002, "{ways:?}");
    }
    // A shift.
    let mut app = App::at(1000, 300);
    let top = app.rest().top_of(302);
    app.server.insert(app.time, 0, 40);
    for _ in 0..60 {
        app.discard = true;
        assert_eq!(app.frame(vec![]).top_of(302), top);
    }
    assert_eq!(app.rest().place(), 340.0);
    // A jump, with a shift in the same pass.
    app.server.delete(app.time, 0..40);
    for _ in 0..60 {
        app.time += FRAME;
        app.receive();
        if app.store.count() == Some(1000) {
            break;
        }
        app.show(vec![]);
    }
    app.store.scroll_to_index(600);
    app.discard = true;
    app.show(vec![]);
    let seen = app.rest();
    assert_eq!((seen.place(), seen.rows[1].1), (600.0, 600));
    // A reset.
    app.store.reset();
    app.discard = true;
    app.frame(vec![]);
    let seen = app.rest();
    assert_eq!((seen.place(), seen.rows[0].1), (0.0, 0));
}

#[test]
fn widths_measured_again_after_reset() {
    for discard in [false, true] {
        let mut app = App::new(1000);
        app.name = |key| format!("A long name for row {key}");
        app.rest();
        // A scroll through placeholders changes nothing.
        let wide = app.rest().second;
        app.store.scroll_to_index(200);
        for _ in 0..3 {
            assert_eq!(app.frame(vec![]).second, wide);
        }
        let wide = app.rest().second;
        app.name = |key| format!("{key}");
        assert_eq!(app.rest().second, wide, "they only grow");
        app.store.reset();
        app.discard = discard;
        for _ in 0..3 {
            assert_eq!(app.frame(vec![]).second, wide, "no rows yet");
        }
        let narrow = app.rest().second;
        let mut new = App::new(1000);
        new.name = app.name;
        assert_eq!(narrow, new.rest().second);
        assert!(narrow < wide - 50.0, "{narrow} {wide}");
    }
}

/// The need of a field is known only after its first frame: its column does not
/// shrink until then.
#[test]
fn a_column_of_widgets_stands_still_over_a_reset() {
    let mut app = App::new(1000);
    app.texts = Some(HashMap::new());
    app.name = |key| format!("A long name for row {key}");
    app.rest();
    let before = app.rest();
    app.name = |key| format!("{key}");
    app.store.reset();
    let room = before.third - before.second;
    for _ in 0..30 {
        let seen = app.frame(vec![]);
        assert_eq!(seen.third - seen.second, room);
    }
    assert!(app.rest().second < before.second - 50.0);
}

/// All rows of a short list are new after a reset, so none beside the view was
/// measured before.
#[test]
fn a_reset_to_a_short_list_moves_each_column_once() {
    let mut app = App::new(1000);
    app.texts = Some(HashMap::new());
    app.name = |key| format!("A long name for row {key}");
    app.rest();
    let before = app.rest();
    app.name = |key| format!("{key}");
    app.server.rows.truncate(3);
    app.store.reset();
    let mut ways = vec![before.third];
    for _ in 0..60 {
        ways.push(app.frame(vec![]).third);
    }
    ways.dedup();
    assert_eq!(ways.len(), 2, "{ways:?}");
    assert!(ways[1] < ways[0] - 50.0, "{ways:?}");
}

/// What a cell with a label needs is known only after its first frame. The
/// table asks for the next one, as a label does not.
#[test]
fn widths_after_a_reset_need_no_input() {
    let mut app = App::new(1000).still();
    app.plain = true;
    app.name = |key| format!("A long name for row {key}");
    let wide = app.rest().second;
    app.name = |key| format!("{key}");
    app.store.reset();
    app.frame(vec![]);
    let narrow = app.sleep_until_quiet().second;
    assert!(narrow < wide - 50.0, "{narrow} {wide}");
}

/// A column that is hidden over a reset is measured when it comes back, also in
/// rows with the keys of old ones.
#[test]
fn a_hidden_column_is_measured_after_a_reset() {
    for id in ["a", "b"] {
        let mut hidden = TableView::new();
        hidden.set_hidden(id, true);
        // The left edge of the column after the one that comes back.
        let after = |seen: &Seen| if id == "a" { seen.second } else { seen.third };
        let mut app = App::new(1000);
        app.view = Some(TableView::new());
        app.name = |key| format!("A long name for row {key}");
        app.button = "A button with a long text";
        let wide = after(&app.rest());
        app.view = Some(hidden);
        app.rest();
        app.name = |key| format!("{key}");
        app.button = "Go";
        app.store.reset();
        app.rest();
        app.view = Some(TableView::new());
        let back = after(&app.frame(vec![]));
        let mut new = App::new(1000);
        (new.name, new.button) = (app.name, app.button);
        assert_eq!(back, after(&new.rest()), "{id}: {wide}");
        assert_eq!(after(&app.rest()), back);
        assert!(back < wide - 50.0, "{id}: {back} {wide}");
    }
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "call RemoteRows::scroll_to_index")]
fn scroll_to_row_with_remote_rows_panics_in_debug() {
    let mut store: RemoteRows<Row, Key> = RemoteRows::new();
    egui::__run_test_ui(|ui| {
        let table = Table::new().columns([Column::auto()]).height(300.0);
        table.scroll_to_row(3, Some(Align::Min)).show(ui, |t| {
            t.remote_rows(&mut store, |row, _| row.show(|r| r.text("Row")));
        });
    });
}

#[test]
fn home_end_thumb() {
    let mut app = App::at(100_000, 500);
    // The viewport is the first Tab stop.
    app.frame(press(Press::Tab));
    app.frame(press(Press::End));
    let seen = app.rest();
    seen.check_full();
    assert_eq!(seen.rows.last().expect("rows").0, 99_999);
    app.frame(press(Press::Home));
    let seen = app.rest();
    assert_eq!((seen.place(), seen.rows[0].1), (0.0, 0));
    app.frame(vec![Event::PointerMoved(pos2(635.0, 200.0))]);
    let thumb = app.rest_with_thumb().center();
    app.frame(button(thumb, true));
    let half = pos2(thumb.x, HEADER + VIEW / 2.0);
    app.frame(vec![Event::PointerMoved(half)]);
    app.frame(button(half, false));
    let seen = app.rest();
    seen.check_full();
    assert!(
        (40_000.0..60_000.0).contains(&seen.place()),
        "{}",
        seen.place()
    );
}

#[test]
fn the_view_keeps_the_focus_over_a_reset() {
    let mut app = App::at(1000, 500);
    app.frame(press(Press::Tab));
    app.rest();
    app.store.reset();
    app.rest();
    app.frame(press(Press::End));
    assert_eq!(app.rest().rows.last().expect("rows").0, 999);
}

#[test]
fn row_count_for_screen_readers() {
    let mut app = App::new(12_345);
    app.frame(vec![]);
    assert_eq!(app.table_node().row_count(), None, "not known yet");
    app.rest();
    assert_eq!(app.table_node().row_count(), Some(12_346));
}

#[test]
fn empty_list_shows_the_app_s_row() {
    let mut app = App::new(0);
    app.frame(vec![]);
    assert!(!app.bars().is_empty());
    app.rest();
    assert!(app.bars().is_empty());
    let out = app.out.as_ref().expect("a frame");
    let update = format!("{:?}", out.platform_output.accesskit_update);
    assert!(update.contains("No results."), "{update}");
    app.server.insert(app.time, 0, 100);
    app.rest().check_full();
}

#[test]
fn hidden_for_minutes_then_shown() {
    let mut app = App::at(1000, 0);
    app.server.insert(app.time, 0, 3);
    app.time += 300.0;
    app.receive();
    let requests = app.requests();
    let row = app.show(vec![]);
    assert_eq!(row.place(), 0.0);
    let mut app2 = App::at(1000, 400);
    let before = app2.rest();
    app2.server.insert(app2.time, 0, 3);
    app2.time += 300.0;
    let requests2 = app2.requests();
    for _ in 0..60 {
        assert_eq!(
            app2.frame(vec![]).top_of(400),
            before.top_of(400),
            "no glide"
        );
    }
    assert_eq!(app2.requests(), requests2 + 1);
    app.rest();
    assert_eq!(app.requests(), requests + 1);
}

#[test]
fn tiny_remote_areas() {
    for size in [
        [0.0, 0.0],
        [1.0, 1.0],
        [640.0, 0.0],
        [640.0, 45.0],
        [5.0, 300.0],
        [30.0, 60.0],
    ] {
        let mut app = App::new(1000);
        app.room = size.into();
        for _ in 0..120 {
            app.frame(vec![]);
        }
        assert!(app.requests() <= 1, "{size:?}: {} requests", app.requests());
        assert_eq!(app.store.error(), None);
    }
}

#[test]
fn a_duplicate_key_shows_a_still_placeholder() {
    let mut app = App::new(12);
    app.server.rows[3].0 = 7;
    app.server.rows[3].1 = (7, 0);
    let seen = app.rest();
    assert_eq!(app.bars().len(), 3);
    assert!(app.bars().iter().all(|bar| bar.1.a() == 255));
    assert!(!seen.rows.iter().any(|row| row.0 == 3));
    app.frame(vec![]);
    assert_eq!(app.delay, Duration::MAX);
    assert!(!app.table_node().is_busy(), "nothing loads");
}

/// A frame in which row 305 shows at its old and its new place.
fn show_twice(app: &mut App) -> Seen {
    app.server.network.delay = 100.0..100.0;
    let list = app.server.log[0].1.list;
    let change = RowChange {
        count: 1000,
        stale_from: Some(300),
        rows: vec![],
    };
    app.store.changed(list, change);
    let requests = app.requests();
    for _ in 0..30 {
        app.frame(vec![]);
    }
    assert_eq!(app.requests(), requests + 1);
    let id = app.server.log[requests].1.id;
    let rows = [300, 301, 305].map(|key| (key, (key, 0)));
    app.store.answer(
        id,
        RowWindow {
            count: 1000,
            first: 300,
            anchor: Some(300),
            rows: rows.to_vec(),
        },
    );
    let seen = app.frame(vec![]);
    let twice = seen.rows.iter().filter(|row| row.1 == 305).count();
    assert_eq!(twice, 2, "{:?}", seen.rows);
    seen
}

/// For a moment a row shows at its old and its new place.
#[test]
fn a_key_that_shows_twice_has_two_ids() {
    let mut app = App::at(1000, 300);
    let seen = show_twice(&mut app);
    let ids: std::collections::HashSet<_> = seen.ids.iter().collect();
    assert_eq!(ids.len(), seen.rows.len());
}

/// The user clicks into a row that went up while it shows at its old and its
/// new place. (One that went down does not: an answer has the first row in
/// view, and so both places.)
#[test]
fn the_focus_stays_with_a_row_that_shows_twice() {
    for copy in [0, 1] {
        let mut app = App::at(1000, 300);
        app.texts = Some(HashMap::new());
        app.rest();
        app.server.network.delay = 100.0..100.0;
        let list = app.server.log[0].1.list;
        let row = app.server.rows.remove(305);
        app.server.rows.insert(302, row);
        let change = RowChange {
            count: 1000,
            stale_from: Some(300),
            rows: vec![],
        };
        app.store.changed(list, change);
        let requests = app.requests();
        while app.requests() == requests {
            app.frame(vec![]);
        }
        // An answer that ends before the old place.
        let window = RowWindow {
            count: 1000,
            first: 300,
            anchor: Some(300),
            rows: app.server.rows[300..303].to_vec(),
        };
        app.server.network.delay = 0.3..0.3;
        app.store.answer(app.server.log[requests].1.id, window);
        let seen = app.frame(vec![]);
        let places = seen.rows.iter().filter(|row| row.1 == 305);
        let places: Vec<_> = places.map(|row| row.2.center().y).collect();
        assert_eq!(places.len(), 2, "{:?}", seen.rows);
        let field = pos2(seen.second + 30.0, places[copy]);
        app.frame(button(field, true));
        app.frame(button(field, false));
        app.frame(vec![Event::Text("ab".into())]);
        for _ in 0..90 {
            let seen = app.frame(vec![]);
            assert_eq!(seen.focused, Some(305), "copy {copy}");
        }
        app.frame(vec![Event::Text("c".into())]);
        assert_eq!(app.texts.as_ref().expect("texts")[&305], "abc");
        let seen = app.frame(vec![]);
        assert_eq!(seen.rows.iter().filter(|row| row.1 == 305).count(), 1);
    }
}

/// A list of 8 rows of which `there` have arrived.
fn partly(ui: &mut egui::Ui, there: Option<usize>) {
    type Invoices = RemoteRows<[&'static str; 2]>;
    let all = [
        ["Paid", "$250.00"],
        ["Pending", "$150.00"],
        ["Unpaid", "$350.00"],
    ];
    let id = egui::Id::unique("invoices");
    let mut store: Invoices = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let columns = [
        Column::exact(100.0),
        Column::auto(),
        Column::auto().align(Align::Max),
    ];
    Table::new().columns(columns).height(340.0).show(ui, |t| {
        t.header(|r| {
            r.head("Invoice");
            r.head("Status");
            r.head("Amount");
        });
        t.remote_rows(&mut store, |row, invoice| {
            row.show(|r| {
                r.text(invoice.key);
                r.text(invoice[0]);
                r.text(invoice[1]);
            })
        });
    });
    let first = |r: &RowRequest<String>| r.offset() == Some(0);
    for request in store.take_requests() {
        if let Some(there) = there.filter(|_| first(&request)) {
            let row = |i: usize| (format!("INV{:03}", i + 1), all[i % 3]);
            let window = RowWindow::from_offset(8, 0, (0..there).map(row).collect());
            store.answer(request.id, window);
            ui.ctx().request_repaint();
        }
    }
    ui.data_mut(|d| d.insert_temp(id, store));
}

/// Reduced motion: a pulse has no picture of its own.
fn still(h: &mut egui_kittest::Harness<'_>) {
    h.ctx.all_styles_mut(|s| s.animation_time = 0.0);
    h.run_steps(8);
}

#[test]
fn table_placeholders_snapshots() {
    let size = vec2(420.0, 360.0);
    common::snapshot_all_with("table_placeholders", size, |ui| partly(ui, None), still);
}

#[test]
fn table_placeholders_half_snapshots() {
    let size = vec2(420.0, 360.0);
    let half = |ui: &mut egui::Ui| partly(ui, Some(4));
    common::snapshot_all_with("table_placeholders_half", size, half, still);
}

fn moved(ids: [&str; 3]) -> TableView {
    let mut view = TableView::new();
    view.set_order(ids);
    view
}

/// Presses Tab and lets the focus come to rest.
fn tab(app: &mut App, back: bool) -> Option<egui::Id> {
    let shift = if back {
        Modifiers::SHIFT
    } else {
        Modifiers::NONE
    };
    app.frame(common::key_with(shift, Press::Tab));
    for _ in 0..5 {
        app.frame(vec![]);
    }
    app.ctx.memory(|m| m.focused())
}

#[test]
fn placeholders_leave_out_hidden_columns() {
    let bars = |view: TableView| {
        let mut app = App::new(1000);
        app.view = Some(view);
        app.frame(vec![]);
        app.frame(vec![]);
        app.bars()
    };
    let all = bars(TableView::new());
    assert!(all.len() > 9 && all.len() % 3 == 0, "{all:?}");
    let mut view = moved(["c", "a", "b"]);
    view.set_hidden("a", true);
    let some = bars(view);
    assert_eq!(some.len(), all.len() / 3 * 2);
}

/// Screen readers hear the bars of moved columns in the order of the screen.
#[test]
fn placeholders_are_heard_as_on_the_screen() {
    let mut app = App::new(1000);
    app.view = Some(moved(["c", "b", "a"]));
    app.frame(vec![]);
    assert!(!app.bars().is_empty());
    let update = &app.out.as_ref().expect("a frame").platform_output;
    let nodes = &update.accesskit_update.as_ref().expect("nodes").nodes;
    let column = |id| nodes.iter().find(|n| n.0 == id)?.1.column_index();
    let rows = nodes.iter().map(|n| {
        let columns = n.1.children().iter().filter_map(|id| column(*id));
        columns.collect::<Vec<_>>()
    });
    let rows: Vec<_> = rows.filter(|columns| !columns.is_empty()).collect();
    assert!(rows.len() > 5, "{rows:?}");
    assert!(rows.iter().all(|columns| *columns == [0, 1, 2]), "{rows:?}");
}

/// With the focus in a row, the page keys scroll the body and the focus stays;
/// from the body's own stop, Tab goes to the first row in view.
#[test]
fn page_keys_and_tab_in_remote_rows() {
    let first = |seen: &Seen| {
        let row = seen.rows.iter().find(|row| row.2.top() >= HEADER - 0.05);
        row.expect("a row in view").1
    };
    for view in [None, Some(moved(["c", "b", "a"]))] {
        let mut app = App::at(5000, 300);
        app.view = view;
        app.focus = Some(304);
        app.frame(vec![]);
        app.rest();
        for (key, to) in [
            (Press::PageDown, 308),
            (Press::PageUp, 300),
            (Press::End, 4992),
            (Press::Home, 0),
        ] {
            app.frame(press(key));
            let seen = app.rest();
            assert_eq!(seen.focused, Some(304), "{key:?}");
            assert_eq!(first(&seen), to, "{key:?}");
        }

        app.ctx.memory_mut(|m| m.stop_text_input());
        app.rest();
        let stop = tab(&mut app, false).expect("the body's stop");
        assert!(!app.last.ids.contains(&stop));
        app.frame(press(Press::PageDown));
        let before = app.rest();
        let id = tab(&mut app, false);
        let seen = app.rest();
        let at = seen.ids.iter().position(|i| Some(*i) == id);
        assert_eq!(seen.rows[at.expect("a row")].1, first(&before));
        assert_eq!(seen.top_of(12), before.top_of(12), "the view stays");
        tab(&mut app, true);
        let seen = app.rest();
        assert!(seen.top_of(first(&before)) > before.top_of(first(&before)));
    }
}

/// An app that has a pass discarded in every frame sleeps with remote rows.
#[test]
fn remote_rows_rest_beside_a_pass_discarded_in_each_frame() {
    for plain in [false, true] {
        let mut app = App::new(5000);
        app.plain = plain;
        app.discards = true;
        app.rest();
        for _ in 0..10 {
            app.frame(vec![]);
        }
        assert_eq!(app.delay, Duration::MAX, "{plain}");
    }
}

/// Tab and Shift+Tab from a row that was scrolled away go to the nearest row
/// that is wholly in view, which stays, also in moved columns.
#[test]
fn tab_from_a_remote_row_that_is_scrolled_away() {
    let wheel = |by: f32| {
        vec![
            Event::PointerMoved(MID),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, by),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            },
        ]
    };
    let ways = [
        (press(Press::PageDown), true),
        (wheel(-300.0), true),
        (press(Press::PageUp), false),
        (wheel(300.0), false),
    ];
    for view in [None, Some(moved(["c", "b", "a"]))] {
        for (events, down) in &ways {
            for back in [false, true] {
                let mut app = App::at(5000, 300);
                app.view = view.clone();
                app.focus = Some(304);
                app.frame(vec![]);
                app.rest();
                app.frame(events.clone());
                for _ in 0..60 {
                    app.frame(vec![]);
                }
                let before = app.rest();
                assert_eq!(before.focused, Some(304));
                let whole = |row: &&(u64, Key, Rect)| {
                    row.2.top() >= HEADER - 0.1 && row.2.bottom() <= HEADER + VIEW + 0.1
                };
                let mut rows = before.rows.iter().filter(whole);
                let nearest = if *down { rows.next() } else { rows.next_back() };
                let nearest = *nearest.expect("a row");
                tab(&mut app, back);
                let seen = app.rest();
                let what = format!("{events:?} {back} {}", view.is_some());
                let at = seen.rows.iter().find(|row| row.1 == nearest.1);
                assert_eq!(at.map(|row| row.2), Some(nearest.2), "{what}");
                let id = app.ctx.memory(|m| m.focused()).expect("a focus");
                let rect = app.ctx.read_response(id).expect("a widget").rect;
                assert!(nearest.2.contains(rect.center()), "{what}: {rect:?}");
            }
        }
    }
}

/// A row that is gone from the list is drawn after the last one while it has
/// the focus. Tab goes on from it, and it goes.
#[test]
fn tab_leaves_a_deleted_row_of_moved_columns() {
    for back in [false, true] {
        let mut app = App::new(5000);
        app.view = Some(moved(["c", "b", "a"]));
        app.rest();
        app.store.scroll_to_index(300);
        app.rest();
        app.focus = Some(304);
        app.frame(vec![]);
        app.server.delete(app.time, 304..305);
        let seen = app.rest();
        assert_eq!(seen.focused, Some(304));
        let mut old = app.ctx.memory(|m| m.focused());
        // With Shift+Tab to the row itself first.
        for _ in 0..4 {
            let new = tab(&mut app, back);
            assert!(new.is_some() && new != old, "back: {back}");
            old = new;
        }
        app.rest();
        assert!(app.last.rows.iter().all(|row| row.1 != 304));
    }
}

/// Tab goes through both places of a row and on.
#[test]
fn tab_passes_a_row_that_shows_twice() {
    for back in [false, true] {
        let mut app = App::new(1000);
        app.view = Some(moved(["c", "b", "a"]));
        app.rest();
        app.store.scroll_to_index(300);
        app.rest();
        app.focus = Some(if back { 301 } else { 300 });
        app.frame(vec![]);
        show_twice(&mut app);
        let mut seen = vec![app.ctx.memory(|m| m.focused())];
        for _ in 0..8 {
            let new = tab(&mut app, back);
            assert!(new.is_some() && !seen.contains(&new), "back: {back}");
            seen.push(new);
        }
    }
}
