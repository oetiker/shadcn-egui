//! `Table::rows`: a list of any length, of which the rows in view are drawn.

mod common;

use egui::{pos2, vec2, Align, Event, Key, Modifiers, Pos2, Rect, Sense, Vec2};
use egui_kittest::kittest::Queryable as _;
use shadcn_egui::components::alert::{Alert, AlertTitle};
use shadcn_egui::components::badge::Badge;
use shadcn_egui::components::button::{Button, ButtonSize};
use shadcn_egui::components::progress::Progress;
use shadcn_egui::components::scroll_area::ScrollArea;
use shadcn_egui::components::table::{Column, Table, TableRow, TableUi};
use shadcn_egui::style::Style;
use shadcn_egui::{layout, Palette, Theme};
use std::time::Duration;

const M: usize = 1_000_000;
/// The room of the table: 440 points for its rows between a header of 41
/// and a footer of 37 (nova), and its line.
const ROOM: Vec2 = vec2(640.0, 440.0 + 41.0 + 37.0);
/// A pointer over the rows.
const MID: Pos2 = pos2(150.0, 250.0);
const LINE: f32 = 37.0;
/// The height of a row with a button and its line.
const HIGH: f32 = 41.0;

fn themed(style: Style) -> Theme {
    Theme::new(style, Palette::light(), Palette::dark(), 10.0)
}

/// What one pass showed.
#[derive(Clone, Debug)]
struct Seen {
    table: Rect,
    header: Rect,
    footer: Rect,
    rows: Vec<(usize, Rect)>,
    focused: Option<usize>,
}

impl Seen {
    fn row(&self, index: usize) -> Rect {
        self.rows
            .iter()
            .find(|row| row.0 == index)
            .unwrap_or_else(|| panic!("row {index} is not drawn: {:?}", self.rows))
            .1
    }
    /// The first row in view and how far it is scrolled out.
    fn first(&self) -> (usize, f32) {
        let top = self.header.bottom();
        let row = self.rows.iter().find(|row| row.1.bottom() > top + 0.05);
        let (index, rect) = row.expect("a row in view");
        (*index, top - rect.top())
    }
    fn indices(&self) -> Vec<usize> {
        self.rows.iter().map(|row| row.0).collect()
    }
}

/// An app with a windowed table.
struct App {
    ctx: egui::Context,
    time: f64,
    ppp: f32,
    room: Vec2,
    count: usize,
    columns: Vec<Column>,
    /// Applied to the table in each pass.
    set: Box<dyn Fn(Table) -> Table>,
    go: Option<(usize, Option<Align>)>,
    /// Request the focus for the button of this row.
    focus: Option<usize>,
    /// The table is in a page that scrolls.
    page: bool,
    /// The table's `Ui` only finds out its size.
    sizing: bool,
    passes: usize,
    page_offset: f32,
    out: Option<egui::FullOutput>,
    /// How long the last frame lets the app wait for the next one.
    delay: Duration,
}

type Cells<'a> = dyn FnMut(TableRow<'_>, usize) -> egui::Response + 'a;

impl App {
    fn new(count: usize) -> Self {
        let ctx = egui::Context::default();
        themed(Style::nova()).apply(&ctx);
        ctx.set_theme(egui::Theme::Light);
        ctx.enable_accesskit();
        Self {
            ctx,
            time: 0.0,
            ppp: 1.0,
            room: ROOM,
            count,
            columns: vec![Column::auto(), Column::auto()],
            set: Box::new(|table| table),
            go: None,
            focus: None,
            page: false,
            sizing: false,
            passes: 0,
            page_offset: 0.0,
            out: None,
            delay: Duration::MAX,
        }
    }

    /// With rows high enough for a button.
    fn high(count: usize) -> Self {
        let mut app = Self::new(count);
        app.set = Box::new(|table| table.row_height(HIGH));
        app
    }

    fn at(count: usize, row: usize) -> Self {
        let mut app = Self::new(count);
        app.text(vec![]);
        app.go = Some((row, Some(Align::Min)));
        app.text(vec![]);
        app.text(vec![]);
        app
    }

    /// One frame with `body` as the table's rows.
    fn frame(
        &mut self,
        events: Vec<Event>,
        mut body: impl FnMut(&mut TableUi<'_>, usize, &mut Vec<(usize, Rect)>),
    ) -> Seen {
        self.time += 1.0 / 60.0;
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 700.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        raw.viewports
            .get_mut(&egui::ViewportId::ROOT)
            .expect("the root")
            .native_pixels_per_point = Some(self.ppp);
        let mut seen = None;
        let (count, room) = (self.count, self.room);
        let ctx = self.ctx.clone();
        let (go, set, columns) = (self.go.take(), &self.set, &self.columns);
        // An app that hands the row over once: in the first pass.
        let mut go = go;
        let mut show = |ui: &mut egui::Ui| {
            let mut table = set(Table::new().columns(columns.clone()));
            if let Some((row, align)) = go.take() {
                table = table.scroll_to_row(row, align);
            }
            let shown = table.show(ui, |t| {
                let head = |r: &mut shadcn_egui::components::table::TableRowUi<'_>| {
                    for _ in columns {
                        r.head("Head");
                    }
                };
                let header = t.header(head).response.rect;
                let mut rows = vec![];
                body(t, count, &mut rows);
                let foot = |r: &mut shadcn_egui::components::table::TableRowUi<'_>| {
                    for _ in columns {
                        r.text("Foot");
                    }
                };
                (header, rows, t.footer(foot).response.rect)
            });
            let (header, rows, footer) = shown.inner;
            seen = Some(Seen {
                table: shown.response.rect,
                header,
                footer,
                rows,
                focused: None,
            });
        };
        let (page, sizing) = (self.page, self.sizing);
        let mut page_offset = 0.0;
        let out = ctx.run_ui(raw, |ui| {
            let mut builder =
                egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, room));
            if sizing {
                builder = builder.sizing_pass();
            }
            let mut ui = ui.new_child(builder);
            if page {
                let out = ScrollArea::vertical().show(&mut ui, |ui| {
                    ui.allocate_space(vec2(100.0, 50.0));
                    show(ui);
                    ui.allocate_space(vec2(100.0, 900.0));
                });
                page_offset = out.state.clamped_offset().y;
            } else {
                show(&mut ui);
            }
        });
        self.page_offset = page_offset;
        self.passes = out.platform_output.num_completed_passes;
        self.delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        self.out = Some(common::no_textures(out));
        seen.expect("the table ran")
    }

    /// One frame with rows of two texts.
    fn text(&mut self, events: Vec<Event>) -> Seen {
        self.cells(events, &mut |row, i| {
            let row = row.show(|r| {
                r.text(format!("Row {i}"));
                r.text("Text");
            });
            row.response
        })
    }

    fn cells(&mut self, events: Vec<Event>, cells: &mut Cells<'_>) -> Seen {
        self.frame(events, |t, count, rows| {
            t.rows(count, |row, i| rows.push((i, cells(row, i).rect)));
        })
    }

    /// One frame with a button in each row.
    fn buttons(&mut self, events: Vec<Event>) -> Seen {
        let mut focused = None;
        let focus = self.focus.take();
        let mut seen = self.cells(events, &mut |row, i| {
            let row = row.show(|r| {
                r.text(format!("Row {i}"));
                let button = Button::new("Go").size(ButtonSize::Xs);
                let button = r.cell(|ui| ui.add(button)).expect("a cell").inner;
                if focus == Some(i) {
                    button.request_focus();
                }
                if button.has_focus() {
                    focused = Some(i);
                }
            });
            row.response
        });
        seen.focused = focused;
        seen
    }

    fn rest(&mut self) -> Seen {
        for _ in 0..40 {
            self.text(vec![]);
        }
        self.text(vec![])
    }
}

fn wheel(at: Pos2, delta: Vec2) -> Vec<Event> {
    vec![
        Event::PointerMoved(at),
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        },
    ]
}

#[test]
fn draws_the_screen_plus_three_at_most() {
    let limit = (440.0 / LINE).ceil() as usize + 3;
    for go in [0, M / 2, M - 1] {
        let mut app = App::at(M, go);
        app.text(wheel(MID, vec2(0.0, -20.0)));
        for _ in 0..20 {
            let seen = app.text(vec![]);
            assert!(seen.rows.len() <= limit, "{:?}", seen.indices());
            let (first, _) = seen.first();
            assert!(first == 0 || seen.rows[0].0 == first - 1);
            assert!(seen.rows.last().expect("rows").1.bottom() >= seen.footer.top() - 1.1);
            for pair in seen.rows.windows(2) {
                assert_eq!(pair[0].0 + 1, pair[1].0);
                assert!((pair[0].1.bottom() - pair[1].1.top()).abs() < 0.05);
            }
        }
    }
}

#[test]
fn last_row_is_in_place() {
    for count in [100, M] {
        let mut app = App::at(count, count - 1);
        let seen = app.text(vec![]);
        let last = seen.row(count - 1);
        // The line of the footer is above its row.
        assert!((last.bottom() - (seen.footer.top() - 1.0)).abs() < 0.1);
        assert!((last.height() - LINE).abs() < 0.05);
        assert!((seen.table.bottom() - ROOM.y).abs() < 0.1, "{seen:?}");
    }
}

#[test]
fn shrinks_to_few_rows() {
    let mut app = App::new(3);
    let seen = app.text(vec![]);
    assert_eq!(seen.indices(), [0, 1, 2]);
    assert!((seen.footer.top() - 1.0 - seen.header.bottom() - 3.0 * LINE).abs() < 0.1);
    assert!((seen.table.bottom() - seen.footer.bottom()).abs() < 0.1);
    app.text(vec![]);
    assert_eq!(app.passes, 1);
}

#[test]
fn header_and_footer_stay() {
    let mut app = App::new(M);
    let before = app.text(vec![]);
    app.text(wheel(MID, vec2(0.0, -300.0)));
    let after = app.rest();
    assert!(after.first().0 > 5, "{:?}", after.first());
    assert_eq!(before.header, after.header);
    assert_eq!(before.footer, after.footer);
}

/// The x of the vertical bar's right edge: the thumb is the narrow box that
/// is higher than wide.
fn bar_right(app: &App) -> Option<f32> {
    let fills = common::box_fills(app.out.as_ref().expect("a frame"));
    let thumb = |r: &&(Rect, egui::Color32)| r.0.width() < 14.0 && r.0.height() > 15.0;
    fills.iter().rfind(thumb).map(|r| r.0.right())
}

#[test]
fn sideways_scroll_moves_all_three_and_not_the_bar() {
    let mut app = App::new(M);
    app.columns = vec![Column::exact(500.0), Column::exact(500.0)];
    app.text(vec![]);
    let before = app.text(vec![Event::PointerMoved(MID)]);
    let bar = bar_right(&app).expect("a bar");
    assert!((630.0..=640.0).contains(&bar), "{bar}");
    app.text(wheel(MID, vec2(-200.0, 0.0)));
    for _ in 0..40 {
        app.text(vec![]);
    }
    let after = app.text(vec![Event::PointerMoved(MID)]);
    for (a, b) in [
        (before.header, after.header),
        (before.row(3), after.row(3)),
        (before.footer, after.footer),
    ] {
        assert!((a.left() - b.left() - 200.0).abs() < 1.0, "{a} {b}");
        assert_eq!(a.top(), b.top());
    }
    assert_eq!(bar_right(&app), Some(bar));
}

/// The left edge of the second column.
fn second(app: &mut App, wide: fn(usize) -> &'static str) -> f32 {
    let mut left = 0.0;
    app.cells(vec![], &mut |row, i| {
        let row = row.show(|r| {
            r.text(wide(i));
            left = r.cell(|_| ()).expect("a cell").response.rect.left();
        });
        row.response
    });
    left
}

#[test]
fn auto_widths_only_grow_while_scrolling() {
    let mut app = App::new(1000);
    app.columns = vec![Column::auto(), Column::remainder()];
    let wide = |i| {
        if i == 500 {
            "A much wider text"
        } else {
            "Text"
        }
    };
    let narrow = second(&mut app, wide);
    app.go = Some((500, Some(Align::Min)));
    let grown = second(&mut app, wide);
    assert!(grown > narrow + 50.0, "{narrow} {grown}");
    app.go = Some((0, Some(Align::Min)));
    for _ in 0..5 {
        assert_eq!(second(&mut app, wide), grown);
    }
}

#[test]
fn auto_widths_are_measured_again_after_theme_change() {
    let mut app = App::new(1000);
    app.columns = vec![Column::auto(), Column::remainder()];
    let wide = |i| if i == 0 { "A much wider text" } else { "Text" };
    let grown = second(&mut app, wide);
    app.go = Some((500, Some(Align::Min)));
    second(&mut app, wide);
    assert_eq!(second(&mut app, wide), grown);
    themed(Style::vega()).apply(&app.ctx);
    second(&mut app, wide);
    let again = second(&mut app, wide);
    assert!(again < grown - 50.0, "{grown} {again}");
}

#[test]
fn auto_widths_are_measured_again_after_a_change_of_columns() {
    let mut app = App::new(1000);
    app.columns = vec![Column::auto(), Column::remainder()];
    let wide = |i| if i == 0 { "A much wider text" } else { "Text" };
    let grown = second(&mut app, wide);
    app.go = Some((500, Some(Align::Min)));
    second(&mut app, wide);
    app.columns = vec![Column::auto().align(Align::Center), Column::remainder()];
    let again = second(&mut app, wide);
    assert!(again < grown - 50.0, "{grown} {again}");
}

#[test]
fn focus_survives_scrolling_away() {
    // Near: the row is in the stretch the area scrolls over; far: it is not.
    for to in [300, M / 2] {
        let mut app = App::high(M);
        app.buttons(vec![]);
        app.focus = Some(4);
        app.buttons(vec![]);
        assert_eq!(app.buttons(vec![]).focused, Some(4));
        app.go = Some((to, Some(Align::Min)));
        for _ in 0..5 {
            let seen = app.buttons(vec![]);
            assert_eq!(seen.focused, Some(4));
        }
        let seen = app.buttons(vec![]);
        assert_eq!(seen.rows[0].0, 4, "drawn first");
        assert!(seen.row(4).bottom() <= seen.header.bottom());
        assert_eq!(seen.rows[2].0, to, "the view stays");
        // Tab goes to the first row in view, not to the one laid out above.
        app.buttons(common::key(Key::Tab));
        assert_eq!(app.buttons(vec![]).focused, Some(to));
        app.buttons(vec![]);
        assert!(!app.buttons(vec![]).indices().contains(&4), "not kept");
    }
}

/// Tab inside a row that is far away brings the row into view.
#[test]
fn tab_in_a_far_row_scrolls_to_it() {
    let mut app = App::high(M);
    let mut focus = Some(4);
    let mut go = |app: &mut App, events| {
        let mut focused = None;
        let seen = app.cells(events, &mut |row, i| {
            let row = row.show(|r| {
                for column in 0..2 {
                    let button = Button::new("Go").size(ButtonSize::Xs);
                    let button = r.cell(|ui| ui.add(button)).expect("a cell").inner;
                    if focus == Some(i) {
                        button.request_focus();
                        focus = None;
                    }
                    if button.has_focus() {
                        focused = Some((i, column));
                    }
                }
            });
            row.response
        });
        (seen, focused)
    };
    go(&mut app, vec![]);
    go(&mut app, vec![]);
    app.go = Some((M / 2, Some(Align::Min)));
    go(&mut app, vec![]);
    go(&mut app, vec![]);
    go(&mut app, common::key(Key::Tab));
    go(&mut app, vec![]);
    go(&mut app, vec![]);
    let (seen, focused) = go(&mut app, vec![]);
    assert_eq!(focused, Some((4, 1)));
    assert_eq!(seen.first().0, 0);
}

#[test]
fn tab_past_the_last_drawn_row() {
    let mut app = App::high(M);
    app.buttons(vec![]);
    app.focus = Some(0);
    app.buttons(vec![]);
    for row in 1..=50 {
        app.buttons(common::key(Key::Tab));
        for _ in 0..3 {
            app.buttons(vec![]);
        }
        let seen = app.buttons(vec![]);
        assert_eq!(seen.focused, Some(row));
        // The button, 8 points inside its row.
        let rect = seen.row(row).shrink(8.0);
        assert!(rect.top() >= seen.header.bottom() - 0.1, "row {row}");
        assert!(rect.bottom() <= seen.footer.top() + 0.1, "row {row}");
    }
}

#[test]
fn home_end_page_keys() {
    let mut app = App::new(M);
    app.text(vec![]);
    app.text(vec![]);
    // The body is the first Tab stop.
    app.text(common::key(Key::Tab));
    app.text(vec![]);
    for (key, first) in [
        (Key::End, M - 12),
        (Key::Home, 0),
        (Key::PageDown, 10),
        (Key::PageUp, 0),
    ] {
        app.text(common::key(key));
        app.text(vec![]);
        let seen = app.text(vec![]);
        assert_eq!(seen.first().0, first, "{key:?}");
    }
}

/// The focus is on a row, or on a button in it: the page keys scroll its
/// scroller, as in a browser, and the focus stays where it is.
#[test]
fn page_keys_with_the_focus_in_a_row() {
    for on_button in [true, false] {
        let mut app = App::high(M);
        let mut ask = true;
        let mut go = |app: &mut App, events| {
            let mut focused = None;
            let seen = app.cells(events, &mut |row, i| {
                let mut button = None;
                let row = row.sense(Sense::click()).show(|r| {
                    r.text(format!("Row {i}"));
                    button = r.cell(|ui| ui.add(Button::new("Go").size(ButtonSize::Xs)));
                });
                let button = button.expect("a cell").inner;
                let widget = if on_button { &button } else { &row.response };
                if i == 3 && std::mem::take(&mut ask) {
                    widget.request_focus();
                }
                if widget.has_focus() {
                    focused = Some(i);
                }
                row.response
            });
            (seen, focused)
        };
        go(&mut app, vec![]);
        go(&mut app, vec![]);
        for (key, first) in [
            (Key::PageDown, 9),
            (Key::PageUp, 0),
            (Key::End, M - 11),
            (Key::PageDown, M - 11),
            (Key::Home, 0),
        ] {
            go(&mut app, common::key(key));
            go(&mut app, vec![]);
            let (seen, focused) = go(&mut app, vec![]);
            assert_eq!(seen.first().0, first, "{key:?} {on_button}");
            assert_eq!(focused, Some(3), "{key:?} {on_button}");
        }
        // Space is the row's or the button's.
        go(&mut app, common::key(Key::Space));
        go(&mut app, vec![]);
        assert_eq!(go(&mut app, vec![]).0.first().0, 0);
    }
}

/// A widget in a row that uses the page keys itself keeps them.
#[test]
fn page_keys_stay_with_a_widget_that_uses_them() {
    use shadcn_egui::components::{input::Input, select::Select, slider::Slider};
    for kind in ["input", "slider", "select"] {
        let mut app = App::new(M);
        app.set = Box::new(|table| table.row_height(49.0));
        let (mut text, mut value, mut choice) = ("abc".to_owned(), 50.0, 0);
        let mut ask = true;
        let mut go = |app: &mut App, events| {
            let seen = app.cells(events, &mut |row, i| {
                let row = row.show(|r| {
                    r.text(format!("Row {i}"));
                    r.cell(|ui| {
                        if i != 3 {
                            return;
                        }
                        let widget = match kind {
                            "input" => ui.add(Input::new(&mut text)),
                            "slider" => ui.add(Slider::new(&mut value, 0.0..=100.0).step(1.0)),
                            _ => ui.add(Select::new("s", &mut choice, &["One", "Two"])),
                        };
                        if std::mem::take(&mut ask) {
                            widget.request_focus();
                        }
                    });
                });
                row.response
            });
            seen.first().0
        };
        go(&mut app, vec![]);
        go(&mut app, vec![]);
        if kind == "select" {
            go(&mut app, common::key(Key::Enter));
            go(&mut app, vec![]);
            assert!(egui::Popup::is_any_open(&app.ctx));
        }
        for key in [Key::PageDown, Key::End, Key::Home, Key::PageUp] {
            go(&mut app, common::key(key));
            go(&mut app, vec![]);
            assert_eq!(go(&mut app, vec![]), 0, "{kind} {key:?}");
        }
    }
}

/// Tab from the body's stop goes to the first row that is wholly in view, and
/// the view stays; Shift+Tab goes on to the row above.
#[test]
fn tab_into_a_scrolled_body_keeps_the_view() {
    let scrolls = [
        ("PageDown", common::key(Key::PageDown)),
        ("End", common::key(Key::End)),
        ("wheel", wheel(MID, vec2(0.0, -1000.0))),
    ];
    for (name, events) in scrolls {
        let mut app = App::high(M);
        app.buttons(vec![]);
        // The body is the first Tab stop.
        app.buttons(common::key(Key::Tab));
        app.buttons(vec![]);
        app.buttons(events);
        for _ in 0..60 {
            app.buttons(vec![]);
        }
        let before = app.buttons(vec![]);
        assert_eq!(before.focused, None, "{name}");
        let (first, out) = before.first();
        assert!(first > 5, "{name}: {first}");
        app.buttons(common::key(Key::Tab));
        for _ in 0..5 {
            app.buttons(vec![]);
        }
        let seen = app.buttons(vec![]);
        let whole = first + usize::from(out > 0.05);
        assert_eq!(seen.focused, Some(whole), "{name}");
        assert_eq!(seen.first(), (first, out), "{name}");
        app.buttons(common::key_with(Modifiers::SHIFT, Key::Tab));
        for _ in 0..5 {
            app.buttons(vec![]);
        }
        let seen = app.buttons(vec![]);
        assert_eq!(seen.focused, Some(whole - 1), "{name}");
        assert!(seen.row(whole - 1).top() >= seen.header.bottom() - 0.1);
    }
}

/// Tab and Shift+Tab from a row that was scrolled out of view go to the nearest
/// row that is wholly in view, and the view stays.
#[test]
fn tab_from_a_row_that_is_scrolled_away() {
    let up = |points: f32| wheel(MID, vec2(0.0, points));
    // By one row, which is still laid out beside the view; by a part of one
    // more; by pages; and out of the stretch.
    let ways = [
        ("a row down", up(-205.0), true),
        ("a part of a row down", up(-225.0), true),
        ("PageDown", common::key(Key::PageDown), true),
        ("End", common::key(Key::End), true),
        ("a part of a row up", up(300.0), false),
        ("PageUp", common::key(Key::PageUp), false),
        ("Home", common::key(Key::Home), false),
    ];
    for (name, events, down) in ways {
        for shift in [Modifiers::NONE, Modifiers::SHIFT] {
            let mut app = App::high(M);
            app.buttons(vec![]);
            app.go = Some((5000, Some(Align::Min)));
            app.buttons(vec![]);
            let row = if down { 5004 } else { 5006 };
            app.focus = Some(row);
            for _ in 0..30 {
                app.buttons(vec![]);
            }
            app.buttons(events.clone());
            for _ in 0..60 {
                app.buttons(vec![]);
            }
            let before = app.buttons(vec![]);
            assert_eq!(before.focused, Some(row), "{name}");
            let view = before.header.bottom() - 0.1..=before.footer.top() + 0.1;
            let whole =
                |r: &&(usize, Rect)| view.contains(&r.1.top()) && view.contains(&r.1.bottom());
            assert!(
                !before.rows.iter().filter(whole).any(|r| r.0 == row),
                "{name}"
            );
            let mut rows = before.rows.iter().filter(whole);
            let nearest = if down { rows.next() } else { rows.next_back() };
            app.buttons(common::key_with(shift, Key::Tab));
            for _ in 0..40 {
                app.buttons(vec![]);
            }
            let seen = app.buttons(vec![]);
            assert_eq!(seen.focused, nearest.map(|r| r.0), "{name} {shift:?}");
            assert_eq!(seen.first(), before.first(), "{name} {shift:?}");
        }
    }
}

/// Tab in every frame: the focus is ahead of the view, which scrolls after it,
/// and goes on row by row.
#[test]
fn fast_tabs_do_not_turn_back() {
    let mut app = App::high(M);
    app.buttons(vec![]);
    app.go = Some((500, Some(Align::Min)));
    app.focus = Some(505);
    app.buttons(vec![]);
    app.buttons(vec![]);
    let mut at = 505;
    for (shift, steps, by) in [(Modifiers::NONE, 40, 1), (Modifiers::SHIFT, 60, -1)] {
        for _ in 0..steps {
            app.buttons(common::key_with(shift, Key::Tab));
            app.buttons(vec![]);
            at += by;
            assert_eq!(app.buttons(vec![]).focused, Some(at as usize), "{shift:?}");
        }
    }
}

/// What is laid out beside the view has its place for assistive technology at
/// the view's edge, not over the header or outside the table.
#[test]
fn rows_out_of_view_have_no_place_outside_it() {
    for to in [6, 300, M / 2] {
        let mut app = App::high(M);
        app.buttons(vec![]);
        app.focus = Some(4);
        app.buttons(vec![]);
        app.buttons(vec![]);
        app.go = Some((to, Some(Align::Min)));
        app.buttons(vec![]);
        let seen = app.buttons(vec![]);
        assert_eq!(seen.focused, Some(4));
        let update = &app.out.as_ref().expect("a frame").platform_output;
        let nodes = &update.accesskit_update.as_ref().expect("nodes").nodes;
        let view = f64::from(seen.header.bottom()) - 0.1..=f64::from(seen.footer.top()) + 0.1;
        let mut checked = 0;
        for (_, node) in nodes {
            let row = node.role() == egui::accesskit::Role::Row && node.row_index() > Some(0);
            let button = node.role() == egui::accesskit::Role::Button;
            let Some(b) = node.bounds().filter(|_| row || button) else {
                continue;
            };
            // The footer, and a row that is cut off by the lower edge.
            if b.y0 >= f64::from(seen.footer.top()) - 40.0 && b.y1 > b.y0 {
                continue;
            }
            assert!(view.contains(&b.y0) && view.contains(&b.y1), "{to}: {b:?}");
            checked += 1;
        }
        assert!(checked > 20, "{checked}");
    }
}

/// A table that did not show for a minute, as in a tab, opens at its place,
/// also at the end of the list, and at its entries in a list that changed.
#[test]
fn a_table_hidden_for_a_minute_keeps_its_place() {
    fn hide(app: &mut App) {
        for _ in 0..3 {
            app.time += 20.0;
            let raw = egui::RawInput {
                time: Some(app.time),
                ..Default::default()
            };
            drop(common::no_textures(app.ctx.run_ui(raw, |_| ())));
        }
    }
    for row in [500, M - 1] {
        let mut app = App::at(M, row);
        let before = app.rest();
        hide(&mut app);
        assert_eq!(app.text(vec![]).first(), before.first());
        assert_eq!(app.rest().first(), before.first());
    }
    let mut log = Log::at(1000, 500);
    let before = log.rest().first();
    hide(&mut log.app);
    log.insert(0, 30);
    assert_eq!(log.frame(vec![]).first(), before);
}

/// An app that has a pass discarded in every frame sleeps with a table in it, as
/// with a button alone. egui paints nothing in a pass that it will discard.
#[test]
fn a_table_rests_beside_a_pass_discarded_in_each_frame() {
    for body in ["row", "rows", "rows_by_key"] {
        for buttons in [false, true] {
            let mut app = App::high(if body == "row" { 5 } else { 100 });
            let ctx = app.ctx.clone();
            let discard = || {
                if ctx.current_pass_index() == 0 {
                    ctx.request_discard("a test");
                }
            };
            let cells = |row: TableRow<'_>, i: usize| {
                row.show(|r| {
                    r.text(format!("Row {i}"));
                    let button = Button::new("Go").size(ButtonSize::Xs);
                    if buttons {
                        r.cell(|ui| ui.add(button));
                    } else {
                        r.text("Text");
                    }
                });
            };
            for _ in 0..60 {
                app.frame(vec![], |t, count, _| {
                    discard();
                    match body {
                        "row" => (0..count).for_each(|i| cells(t.row(), i)),
                        "rows" => t.rows(count, cells),
                        _ => t.rows_by_key(count, |i| i, cells),
                    }
                });
            }
            assert_eq!(app.passes, 2, "{body}, {buttons}");
            assert_eq!(app.delay, Duration::MAX, "{body}, {buttons}");
        }
    }
}

/// The body is a Tab stop also when its rows hold widgets.
#[test]
fn body_with_widgets_is_a_tab_stop() {
    let mut app = App::high(100);
    app.buttons(vec![]);
    app.buttons(common::key(Key::Tab));
    assert_eq!(app.buttons(vec![]).focused, None);
    app.buttons(common::key(Key::Tab));
    assert_eq!(app.buttons(vec![]).focused, Some(0));
}

#[test]
fn wheel_goes_to_the_parent_at_the_ends() {
    let mut app = App::new(100);
    app.page = true;
    app.set = Box::new(|table| table.height(400.0));
    app.text(vec![]);
    app.text(wheel(MID, vec2(0.0, -100.0)));
    let seen = app.rest();
    assert_eq!(app.page_offset, 0.0);
    assert!(seen.first().0 >= 2);
    app.go = Some((99, None));
    app.text(vec![]);
    app.text(wheel(MID, vec2(0.0, -100.0)));
    app.rest();
    assert!(app.page_offset > 50.0, "{}", app.page_offset);
}

#[test]
fn scroll_to_row_top_centre_bottom_nearest() {
    let mut app = App::new(M);
    app.text(vec![]);
    let mut go = |row, align| {
        app.go = Some((row, align));
        let seen = app.text(vec![]);
        (seen.header.bottom(), seen.row(row), seen.footer.top() - 1.0)
    };
    let near = |a: f32, b: f32| assert!((a - b).abs() < 0.6, "{a} {b}");
    let (top, row, _) = go(700_000, Some(Align::Min));
    near(row.top(), top);
    let (top, row, bottom) = go(500_000, Some(Align::Center));
    near(row.center().y, (top + bottom) / 2.0);
    let (_, row, bottom) = go(300_000, Some(Align::Max));
    near(row.bottom(), bottom);
    // In view: nothing moves; below: the bottom edge.
    let (_, still, _) = go(299_995, None);
    near(still.top(), row.top() - 5.0 * LINE);
    let (_, row, bottom) = go(300_010, None);
    near(row.bottom(), bottom);
    let (top, row, _) = go(0, None);
    near(row.top(), top);
    app.go = Some((M + 5, None));
    let seen = app.text(vec![]);
    near(seen.row(M - 1).bottom(), seen.footer.top() - 1.0);
}

/// The first frame of a table goes to its row, also when the app names the
/// row only once and the frame takes two passes.
#[test]
fn scroll_to_row_in_the_first_frame() {
    let mut app = App::new(M);
    app.go = Some((5000, Some(Align::Min)));
    app.text(vec![]);
    let seen = app.text(vec![]);
    assert_eq!(seen.first().0, 5000);
    assert!(seen.first().1.abs() < 0.6);
}

fn tall(app: &mut App) {
    app.cells(vec![], &mut |row, _| {
        let row = row.show(|r| {
            r.cell(|ui| ui.allocate_response(vec2(20.0, 60.0), Sense::hover()));
            r.text("Text");
        });
        row.response
    });
}

#[test]
#[should_panic(expected = "give `Table::row_height` the height of the tallest")]
fn taller_cell_panics_in_debug() {
    let mut app = App::new(100);
    app.text(vec![]);
    // The cell's column is measured for it in the second frame.
    tall(&mut app);
    tall(&mut app);
}

#[test]
fn row_height_makes_room_for_a_taller_cell() {
    let mut app = App::new(100);
    app.set = Box::new(|table| table.row_height(77.0));
    tall(&mut app);
    assert_eq!(app.text(vec![]).row(0).height(), 77.0);
}

#[test]
#[should_panic(expected = "a table has one windowed body")]
fn two_windowed_bodies_panic_in_debug() {
    App::new(5).frame(vec![], |t, count, _| {
        for _ in 0..2 {
            t.rows(count, |row, _| row.show(|r| [r.text("A"), r.text("B")]));
        }
    });
}

#[test]
#[should_panic(expected = "needs a height")]
fn no_height_panics_in_debug() {
    let mut app = App::new(5);
    app.page = true;
    app.room.y = f32::INFINITY;
    app.text(vec![]);
}

#[test]
fn height_setter() {
    let mut app = App::new(M);
    app.set = Box::new(|table| table.height(300.0).caption("A caption"));
    app.text(vec![]);
    let seen = app.text(vec![]);
    assert!((seen.table.height() - 300.0).abs() < 0.1, "{}", seen.table);
    // The caption is below the footer and does not scroll away.
    assert!(seen.footer.bottom() < 300.0 - 30.0);
}

/// In a scroll area the table has the height that the view leaves below the
/// content above it, and a row where it leaves nothing.
#[test]
fn in_a_scroll_area_a_table_shows_at_least_a_row() {
    // The rows' height in a view of 400 points, and the table's.
    let shown = |above: f32, height: Option<f32>| {
        let ctx = App::new(1).ctx;
        let (mut rows, mut table) = (0, 0.0);
        for _ in 0..3 {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500.0, 400.0))),
                ..Default::default()
            };
            ctx.run_ui(raw, |ui| {
                rows = 0;
                let shown = egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(above);
                    let table = Table::new().columns([Column::auto()]);
                    let table = match height {
                        Some(height) => table.height(height),
                        None => table,
                    };
                    table.show(ui, |t| {
                        t.header(|r| drop(r.head("A")));
                        t.rows(1000, |row, _| {
                            rows += 1;
                            row.show(|r| drop(r.text("A")));
                        });
                    })
                });
                table = shown.inner.response.rect.height();
            })
            .drop_without_applying_deltas();
        }
        (rows, table)
    };
    let (rows, table) = shown(100.0, None);
    assert!(rows > 5 && (table - 300.0).abs() < 10.0, "{rows} {table}");
    for above in [390.0, 400.0, 2000.0] {
        let (rows, table) = shown(above, None);
        assert!(rows >= 1 && (60.0..90.0).contains(&table), "{rows} {table}");
    }
    let (rows, table) = shown(2000.0, Some(200.0));
    assert!(rows >= 4 && (table - 200.0).abs() < 1.0, "{rows} {table}");
}

/// An area that scrolls only sideways does not bring a footer back that
/// goes past its view: the rows take what is left there, as outside an area.
/// One that scrolls down, around or inside it, does.
#[test]
fn a_low_table_in_a_sideways_area_keeps_its_footer_in_view() {
    use shadcn_egui::components::scroll_area::ScrollArea;
    type Area = fn(&mut egui::Ui, &mut dyn FnMut(&mut egui::Ui));
    let areas: [(&str, bool, Area); 8] = [
        ("sideways", false, |ui, add| {
            ScrollArea::horizontal().show(ui, |ui| add(ui));
        }),
        ("both", true, |ui, add| {
            ScrollArea::both().show(ui, |ui| add(ui));
        }),
        ("down", true, |ui, add| {
            ScrollArea::vertical().show(ui, |ui| add(ui));
        }),
        ("sideways in down", true, |ui, add| {
            ScrollArea::vertical().show(ui, |ui| {
                ScrollArea::horizontal().show(ui, |ui| add(ui));
            });
        }),
        ("down in sideways", true, |ui, add| {
            ScrollArea::horizontal().show(ui, |ui| {
                ScrollArea::vertical().show(ui, |ui| add(ui));
            });
        }),
        ("egui's sideways", false, |ui, add| {
            egui::ScrollArea::horizontal().show(ui, |ui| add(ui));
        }),
        ("egui's both", true, |ui, add| {
            egui::ScrollArea::both().show(ui, |ui| add(ui));
        }),
        ("egui's down", true, |ui, add| {
            egui::ScrollArea::vertical().show(ui, |ui| add(ui));
        }),
    ];
    for (name, scrolls_down, area) in areas {
        let ctx = App::new(1).ctx;
        let mut bottom = 0.0;
        for _ in 0..3 {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500.0, 420.0))),
                ..Default::default()
            };
            ctx.run_ui(raw, |ui| {
                // A window's margin, 400 points high inside.
                egui::Frame::new().inner_margin(10.0).show(ui, |ui| {
                    area(ui, &mut |ui| {
                        ui.add_space(330.0);
                        let table = Table::new().columns([Column::auto()]);
                        let shown = table.show(ui, |t| {
                            t.header(|r| drop(r.head("A")));
                            t.rows(1000, |row, _| row.show(|r| drop(r.text("A"))));
                            t.footer(|r| drop(r.text("Sum")));
                        });
                        bottom = shown.response.rect.bottom();
                    });
                });
            })
            .drop_without_applying_deltas();
        }
        assert_eq!(bottom > 420.0, scrolls_down, "{name}: {bottom}");
    }
}

#[test]
fn row_height_is_whole_pixels() {
    let mut app = App::new(M);
    app.ppp = 1.5;
    app.text(vec![]);
    let seen = app.text(vec![]);
    let pitch = seen.row(9).top() - seen.row(0).top();
    // 36 points are 54 pixels, and the line is one.
    assert!((pitch * 1.5 - 9.0 * 55.0).abs() < 0.2, "{pitch}");
    app.set = Box::new(|table| table.row_height(40.1));
    app.text(vec![]);
    let seen = app.text(vec![]);
    let pitch = seen.row(9).top() - seen.row(0).top();
    assert!((pitch * 1.5 - 9.0 * 61.0).abs() < 0.2, "{pitch}");
}

#[test]
#[should_panic(expected = "`rows` or `row`s, not both")]
fn row_mixed_with_rows_panics_in_debug() {
    App::new(5).frame(vec![], |t, count, _| {
        t.rows(count, |row, _| row.show(|r| [r.text("A"), r.text("B")]));
        t.row().show(|r| [r.text("A"), r.text("B")]);
    });
}

#[test]
fn one_row_in_place_of_an_empty_list() {
    let mut app = App::new(0);
    let show = |app: &mut App| {
        app.frame(vec![], |t, count, rows| {
            t.rows(count, |row, i| {
                let row = row.show(|r| [r.text("A"), r.text("B")]);
                rows.push((i, row.response.rect));
            });
            if count == 0 {
                let row = t
                    .row()
                    .show(|r| r.cell_span(2, |ui| ui.label("No results.")));
                rows.push((0, row.response.rect));
            }
        })
    };
    let seen = show(&mut app);
    assert_eq!(seen.rows.len(), 1);
    assert_eq!(seen.rows[0].1.top(), seen.header.bottom());
    app.count = 100;
    assert!(show(&mut app).rows.len() > 10);
    app.count = 0;
    assert_eq!(show(&mut app).rows.len(), 1);
}

#[test]
fn row_info_has_the_true_index() {
    let mut app = App::at(M, 500_000);
    let seen = app.text(vec![]);
    let out = app.out.as_ref().expect("a frame");
    let update = out.platform_output.accesskit_update.as_ref();
    let nodes = &update.expect("nodes").nodes;
    let role = |role| nodes.iter().filter(move |n| n.1.role() == role);
    let table = role(egui::accesskit::Role::Table).next().expect("a table");
    assert_eq!(table.1.row_count(), Some(M + 2));
    let rows: Vec<usize> = role(egui::accesskit::Role::Row)
        .filter_map(|n| n.1.row_index())
        .collect();
    for index in seen.indices() {
        assert!(rows.contains(&(index + 1)), "{index} in {rows:?}");
    }
    assert!(rows.contains(&0) && rows.contains(&(M + 1)), "{rows:?}");
}

#[test]
fn list_shrinks_to_nothing_while_far_down_and_focused() {
    for count in [0, 1, 7] {
        let mut app = App::high(M);
        app.buttons(vec![]);
        app.go = Some((900_000, Some(Align::Min)));
        app.buttons(vec![]);
        app.focus = Some(900_003);
        app.buttons(vec![]);
        assert_eq!(app.buttons(vec![]).focused, Some(900_003));
        app.count = count;
        for _ in 0..3 {
            let seen = app.buttons(vec![]);
            assert_eq!(seen.rows.len(), count);
            assert_eq!(seen.focused, None);
        }
        app.count = M;
        assert_eq!(app.buttons(vec![]).first().0, 0);
    }
}

#[test]
fn style_and_scale_change_keep_the_first_row() {
    let mut app = App::at(M, 500_000);
    let steps: [&dyn Fn(&mut App); 3] = [
        &|app| themed(Style::maia()).apply(&app.ctx),
        &|app| app.ppp = 1.5,
        &|app| themed(Style::mira()).apply(&app.ctx),
    ];
    for step in steps {
        step(&mut app);
        for _ in 0..3 {
            let (first, out) = app.text(vec![]).first();
            assert!(first == 500_000 && out.abs() < 1.0, "{first} {out}");
        }
    }
}

#[test]
fn tiny_areas() {
    for room in [vec2(0.0, 0.0), vec2(1.0, 1.0), vec2(200.0, 20.0)] {
        for count in [0, 1, M] {
            let mut app = App::new(count);
            app.room = room;
            app.text(vec![]);
            app.text(wheel(pos2(0.5, 0.5), vec2(0.0, -50.0)));
            for _ in 0..5 {
                let seen = app.text(vec![]);
                assert!(seen.rows.len() <= 4, "{}", seen.rows.len());
            }
            assert_eq!(app.passes, 1, "{room} {count}");
        }
    }
}

/// Tab to a row wider than the table's view scrolls down only.
#[test]
fn tab_to_a_wide_row_scrolls_down_only() {
    let mut app = App::new(M);
    app.columns = vec![Column::exact(500.0), Column::exact(500.0)];
    let mut focused = None;
    let mut go = |app: &mut App, events| {
        app.cells(events, &mut |row, i| {
            let row = row.sense(Sense::click()).show(|r| {
                r.text(format!("Row {i}"));
                r.text("Text");
            });
            if row.response.has_focus() {
                focused = Some(i);
            }
            row.response
        })
    };
    go(&mut app, vec![]);
    let left = go(&mut app, vec![]).header.left();
    for _ in 0..20 {
        go(&mut app, common::key(Key::Tab));
        for _ in 0..4 {
            assert_eq!(go(&mut app, vec![]).header.left(), left);
        }
    }
    let seen = go(&mut app, vec![]);
    assert_eq!(focused, Some(18));
    assert!(seen.row(18).bottom() <= seen.footer.top());
}

/// The hover goes to the row that comes under the pointer.
#[test]
fn hover_follows_the_wheel() {
    let fills = |app: &App, rect: Rect| {
        let fills = common::box_fills(app.out.as_ref().expect("a frame"));
        let same = |at: Rect| {
            (at.top() - rect.top()).abs() < 1.5
                && (at.height() - rect.height()).abs() < 2.5
                && at.width() > 600.0
        };
        let fills = fills.iter().filter(|(at, _)| same(*at));
        fills.map(|(_, colour)| *colour).collect::<Vec<_>>()
    };
    let mut app = App::new(M);
    app.text(vec![]);
    app.text(vec![Event::PointerMoved(MID)]);
    app.text(wheel(MID, vec2(0.0, -LINE * 4.0)));
    let seen = app.rest();
    let (first, _) = seen.first();
    assert!(first >= 3);
    // The line only.
    let plain = fills(&app, seen.row(first + 1));
    for (i, rect) in &seen.rows {
        if rect.top() >= seen.header.bottom() && rect.bottom() <= seen.footer.top() {
            assert_eq!(fills(&app, *rect) != plain, rect.contains(MID), "row {i}");
        }
    }
    // A row that comes back does not fade from its old look.
    let hovered = seen
        .rows
        .iter()
        .find(|r| r.1.contains(MID))
        .expect("a row")
        .0;
    app.go = Some((M / 2, Some(Align::Min)));
    app.text(vec![Event::PointerGone]);
    app.go = Some((hovered, Some(Align::Min)));
    let seen = app.text(vec![]);
    assert_eq!(fills(&app, seen.row(hovered)), plain);
}

/// Only the list's last row has no line, also far down.
#[test]
fn only_the_last_row_has_no_line() {
    let line = |app: &App, rect: Rect| {
        let at = pos2(rect.left(), rect.bottom() - 1.0);
        let meshes = common::mesh_shapes(app.out.as_ref().expect("a frame"));
        let mut points = meshes.iter().flat_map(|m| &m.vertices);
        points.any(|v| v.color.a() > 0 && (v.pos - at).length() < 1.0)
    };
    let mut app = App::at(M, M - 1);
    let seen = app.text(vec![]);
    for i in M - 5..M {
        assert_eq!(line(&app, seen.row(i)), i < M - 1, "row {i}");
    }
}

/// The passes of each frame of a scroll by `step` points per frame.
fn passes(columns: Vec<Column>, step: f32, sideways: bool, cells: &mut Cells<'_>) -> Vec<usize> {
    let mut app = App::new(M);
    app.columns = columns;
    app.set = Box::new(|table| table.row_height(61.0));
    for _ in 0..5 {
        app.cells(vec![], cells);
    }
    let delta = if sideways {
        vec2(-step, 0.0)
    } else {
        vec2(0.0, -step)
    };
    let mut all = vec![];
    for _ in 0..60 {
        app.cells(wheel(MID, delta), cells);
        all.push(app.passes);
    }
    // At rest: what was not measured on the way is, and then it is quiet.
    let mut rest = vec![];
    for _ in 0..90 {
        app.cells(vec![], cells);
        rest.push(app.passes);
    }
    assert!(rest.iter().filter(|p| **p > 1).count() <= 4, "{rest:?}");
    assert!(rest[80..].iter().all(|p| *p == 1), "{rest:?}");
    all
}

/// Rows that come into view cost no second pass, slow or fast.
#[test]
fn scrolling_takes_one_pass_per_frame() {
    let mut text = |row: TableRow<'_>, i: usize| {
        let row = row.show(|r| {
            r.text(format!("Row {:07}", i));
            r.text("Text");
        });
        row.response
    };
    let mut progress = |row: TableRow<'_>, i: usize| {
        let row = row.show(|r| {
            r.cell(|ui| ui.add(Progress::new((i % 100) as f32)));
            r.cell(|ui| ui.add(Badge::new(["Paid", "Pending"][i % 2])));
        });
        row.response
    };
    let mut alert = |row: TableRow<'_>, _: usize| {
        let row = row.show(|r| {
            r.cell(|ui| Alert::new().show(ui, |ui| ui.add(AlertTitle::new("Heads up"))));
            r.text("Text");
        });
        row.response
    };
    let columns = || vec![Column::auto(), Column::auto().align(Align::Max)];
    for step in [10.0, 90.0, 1000.0] {
        for cells in [&mut text as &mut Cells<'_>, &mut progress] {
            let passes = passes(columns(), step, false, cells);
            let more = passes.iter().filter(|p| **p > 1).count();
            // Where a wider text than any before widens its column.
            assert!(more <= 3, "step {step}: {passes:?}");
        }
    }
    // An Alert is laid out twice when it is new, wherever it is: beside the
    // view that takes no second pass either.
    let slow = passes(columns(), 10.0, false, &mut alert);
    let more = slow.iter().filter(|p| **p > 1).count();
    assert!(more <= 1, "{slow:?}");
    // Columns that leave and enter the view.
    let wide = || vec![Column::exact(400.0), Column::exact(500.0).align(Align::Max)];
    for cells in [&mut text as &mut Cells<'_>, &mut progress] {
        let passes = passes(wide(), 7.0, true, cells);
        assert!(passes.iter().all(|p| *p == 1), "{passes:?}");
    }
}

/// Content that hides its need, in a row that a jump brings into view, gets
/// its width when the rows stand still.
#[test]
fn an_alert_that_comes_into_view_widens_its_column() {
    let mut app = App::new(M);
    app.set = Box::new(|table| table.row_height(61.0));
    app.columns = vec![Column::auto(), Column::remainder()];
    let mut width = 0.0;
    let mut show = |app: &mut App| {
        app.cells(vec![], &mut |row, i| {
            let title = ["Short", "A title that is a good deal longer"][usize::from(i > 1000)];
            let row = row.show(|r| {
                let cell = r.cell(|ui| Alert::new().show(ui, |ui| ui.add(AlertTitle::new(title))));
                width = cell.expect("a cell").response.rect.width();
                r.text("Text");
            });
            row.response
        });
        width
    };
    let short = show(&mut app);
    app.go = Some((5000, Some(Align::Min)));
    let wide = (0..5).map(|_| show(&mut app)).last().expect("frames");
    assert!(wide > short + 100.0, "{short} {wide}");
    // As wide as in a table that begins with it.
    let mut other = App::new(M);
    other.set = Box::new(|table| table.row_height(61.0));
    other.columns = app.columns.clone();
    other.go = Some((5000, Some(Align::Min)));
    show(&mut other);
    assert_eq!(show(&mut other), wide);
}

/// Rows that a jump brings into view show their widgets in that frame, in
/// one pass and where they stay.
#[test]
fn a_jump_shows_widgets_at_once_and_in_place() {
    let mut app = App::new(M);
    app.set = Box::new(|table| table.row_height(61.0));
    app.columns = [Align::Min, Align::Center, Align::Max]
        .map(|align| Column::exact(200.0).align(align))
        .to_vec();
    let show = |app: &mut App| {
        app.cells(vec![], &mut |row, i| {
            let row = row.show(|r| {
                r.cell(|ui| ui.add(Badge::new(format!("A{i}"))));
                r.cell(|ui| ui.add(Button::new(format!("B{i}"))));
                r.cell(|ui| ui.add(Button::new(format!("C{i}"))));
            });
            row.response
        });
        let texts = common::text_shapes(app.out.as_ref().expect("a frame"));
        let texts = texts.iter().filter(|t| t.galley.text().contains("50"));
        texts
            .map(|t| (t.galley.text().to_owned(), t.pos))
            .collect::<Vec<_>>()
    };
    show(&mut app);
    show(&mut app);
    app.go = Some((500_000, Some(Align::Min)));
    let at_once = show(&mut app);
    assert_eq!(app.passes, 1);
    for _ in 0..3 {
        show(&mut app);
    }
    let after = show(&mut app);
    for row in 500_000..500_007 {
        for column in ["A", "B", "C"] {
            let name = format!("{column}{row}");
            let at = |texts: &[(String, Pos2)]| {
                let text = texts.iter().find(|t| t.0 == name);
                text.unwrap_or_else(|| panic!("{name} is not painted")).1
            };
            let by = at(&at_once) - at(&after);
            assert!(by.length() <= 1.0, "{name} moved by {by:?}");
        }
    }
}

/// The widgets of a row that a jump brought into view take the pointer where
/// they are painted: the app is asked for the frame that moves them there,
/// also when nothing else happens.
#[test]
fn a_tap_after_a_jump_hits_the_widget_that_is_painted_there() {
    for align in [Align::Min, Align::Center, Align::Max] {
        let mut app = App::new(M);
        app.set = Box::new(|table| table.row_height(61.0));
        app.columns = vec![Column::exact(100.0), Column::exact(300.0).align(align)];
        let mut clicked = vec![];
        let mut show = |app: &mut App, events| {
            app.cells(events, &mut |row, i| {
                let row = row.show(|r| {
                    r.text("Text");
                    let button = r.cell(|ui| ui.add(Button::new(format!("B{i}"))));
                    if button.expect("a cell").inner.clicked() {
                        clicked.push(i);
                    }
                });
                row.response
            });
        };
        for _ in 0..40 {
            show(&mut app, vec![]);
        }
        assert!(
            app.delay > Duration::from_secs(1),
            "at rest: {:?}",
            app.delay
        );
        app.go = Some((5000, Some(Align::Min)));
        show(&mut app, vec![]);
        assert_eq!(app.delay, Duration::ZERO, "{align:?}");
        let texts = common::text_shapes(app.out.as_ref().expect("a frame"));
        let text = texts.iter().find(|t| t.galley.text() == "B5003");
        let at = text.expect("a button").visual_bounding_rect().center();
        show(&mut app, vec![]);
        show(&mut app, common::click(at));
        show(&mut app, vec![]);
        assert_eq!(clicked, [5003], "{align:?}");
    }
}

/// Rows with an egui label that wraps: short texts, then longer ones.
fn wrapped(app: &mut App, events: Vec<Event>) -> (Seen, f32) {
    let mut width = 0.0;
    let seen = app.cells(events, &mut |row, i| {
        let text = ["Short", "A long text of several words in a cell"][usize::from(i >= 25)];
        let row = row.show(|r| {
            let cell = r.cell(|ui| ui.add(egui::Label::new(text).wrap()));
            width = cell.expect("a cell").response.rect.width();
            r.text("Text");
        });
        row.response
    });
    (seen, width)
}

/// Text that wraps only until its column has its width is not too high,
/// however fast the row came; it ends on one line.
#[test]
fn a_wrapped_text_is_checked_at_its_settled_width() {
    let columns = vec![Column::auto(), Column::remainder()];
    let mut slow = App::new(100);
    slow.columns.clone_from(&columns);
    for _ in 0..80 {
        wrapped(&mut slow, wheel(MID, vec2(0.0, -15.0)));
    }
    let mut wide = 0.0;
    for _ in 0..40 {
        let (seen, width) = wrapped(&mut slow, vec![]);
        assert!(seen.first().0 >= 25, "{:?}", seen.first());
        wide = width;
    }
    assert!(wide > 200.0, "{wide}");
    // The rows after the jump are all long, or only those in view are.
    for (count, to) in [(100, 30), (38, 37)] {
        for step in [0.0, -300.0] {
            let mut app = App::new(count);
            app.columns.clone_from(&columns);
            for _ in 0..3 {
                wrapped(&mut app, vec![]);
            }
            if step == 0.0 {
                app.go = Some((to, Some(Align::Min)));
                wrapped(&mut app, vec![]);
            } else {
                for _ in 0..10 {
                    wrapped(&mut app, wheel(MID, vec2(0.0, step)));
                }
            }
            let last = (0..60).map(|_| wrapped(&mut app, vec![]).1).last();
            let last = last.expect("frames");
            assert!((last - wide).abs() < 0.1, "{count} {step}: {last} {wide}");
            assert_eq!(app.passes, 1);
        }
    }
}

/// The content of a row changes during a sideways scroll, and then the row is
/// only partly in view: that does not keep the app busy.
#[test]
fn a_table_scrolled_both_ways_comes_to_rest() {
    let show = |app: &mut App, events, closed: bool| {
        app.cells(events, &mut |row, i| {
            let row = row.show(|r| {
                r.text("Text");
                if i == 1 {
                    r.text("The bank is closed on Monday and on Tuesday");
                    return;
                }
                // Fills its cell, and needs no second pass for a new text.
                r.cell(|ui| {
                    let text = ["Open", "Closed"][usize::from(closed)];
                    let room = vec2(ui.available_width(), 20.0);
                    ui.add(egui::Button::new(text).min_size(room));
                });
            });
            row.response
        })
    };
    for change in 0..6 {
        let mut app = App::new(M);
        app.set = Box::new(|table| table.row_height(61.0));
        app.columns = vec![Column::exact(500.0), Column::auto()];
        for _ in 0..5 {
            show(&mut app, vec![], false);
        }
        for frame in 0..=change {
            show(&mut app, wheel(MID, vec2(-9.0, 0.0)), frame == change);
        }
        show(&mut app, wheel(MID, vec2(0.0, -8.0)), true);
        let mut frames = 0;
        while {
            show(&mut app, vec![], true);
            app.delay < Duration::from_secs(1)
        } {
            frames += 1;
            assert!(
                frames < 100,
                "change {change}: a frame is asked for again and again"
            );
        }
    }
}

/// Nothing is measured under a held pointer: the check waits with it.
#[test]
fn a_wrapped_text_is_not_checked_under_a_held_pointer() {
    let mut app = App::new(100);
    app.columns = vec![Column::auto(), Column::remainder()];
    for _ in 0..3 {
        wrapped(&mut app, vec![]);
    }
    let (_, short) = wrapped(&mut app, common::pointer_down(MID));
    app.go = Some((30, Some(Align::Min)));
    for _ in 0..5 {
        // egui rounds the size of the content to 1/32 point.
        assert!((wrapped(&mut app, vec![]).1 - short).abs() < 1.0);
    }
    wrapped(&mut app, common::pointer_up(MID));
    let wide = (0..5).map(|_| wrapped(&mut app, vec![]).1).last();
    assert!(wide.expect("frames") > short + 100.0, "{short} {wide:?}");
}

/// Content that is too high at any width fails also after a jump.
#[test]
#[should_panic(expected = "give `Table::row_height` the height of the tallest")]
fn taller_cell_panics_after_a_jump_in_debug() {
    let mut app = App::new(M);
    for go in [None, Some((5000, Some(Align::Min))), None, None, None, None] {
        app.go = go;
        app.cells(vec![], &mut |row, i| {
            let height = if i < 1000 { 10.0 } else { 60.0 };
            let row = row.show(|r| {
                r.cell(|ui| ui.allocate_response(vec2(20.0, height), Sense::hover()));
                r.text("Text");
            });
            row.response
        });
    }
}

/// A row that comes beside the view and wants a second pass gets it in the
/// next frame: that one is asked for.
#[test]
fn a_new_alert_beside_the_view_asks_for_the_next_frame() {
    let mut app = App::new(M);
    app.set = Box::new(|table| table.row_height(61.0));
    app.columns = vec![Column::exact(300.0), Column::exact(100.0)];
    let show = |app: &mut App| {
        // Rows the first frames do not draw have an Alert.
        app.cells(vec![], &mut |row, i| {
            let row = row.show(|r| {
                r.cell(|ui| {
                    if i > 9 {
                        Alert::new().show(ui, |ui| ui.add(AlertTitle::new("Heads up")));
                    }
                });
                r.text("Text");
            });
            row.response
        })
    };
    for _ in 0..40 {
        show(&mut app);
    }
    let last = *show(&mut app).indices().last().expect("rows");
    assert!(last <= 9, "{last}");
    assert!(
        app.delay > Duration::from_secs(1),
        "at rest: {:?}",
        app.delay
    );
    app.go = Some((10 - last, Some(Align::Min)));
    let seen = show(&mut app);
    assert_eq!(
        seen.indices().last(),
        Some(&10),
        "one new row, beside the view"
    );
    assert_eq!((app.passes, app.delay), (1, Duration::ZERO));
}

/// Rows that are gone leave nothing in egui's memory, whatever the crate's
/// widgets in their cells keep there.
#[test]
fn rows_scrolled_past_leave_no_memory() {
    let mut app = App::new(M);
    app.set = Box::new(|table| table.row_height(61.0));
    app.columns = vec![Column::auto(); 3];
    let show = |app: &mut App| {
        app.cells(vec![], &mut |row, i| {
            let row = row.show(|r| {
                r.text(format!("Row {i}"));
                r.cell(|ui| {
                    layout::row(ui, 4.0, |ui| {
                        ui.add(Button::new("A"));
                        ui.add(Button::new("B"));
                    })
                });
                r.cell(|ui| Alert::new().show(ui, |ui| ui.add(AlertTitle::new("Heads up"))));
            });
            row.response
        });
        app.ctx.data(|d| d.len())
    };
    let mut before = 0;
    for _ in 0..5 {
        before = show(&mut app);
    }
    for row in (0..5000).step_by(50) {
        app.go = Some((row, Some(Align::Min)));
        show(&mut app);
    }
    let after = show(&mut app);
    assert!(after <= before + 50, "{before} entries, then {after}");
}

/// The rows take what is left, also when that is less than one row.
#[test]
fn a_low_table_keeps_its_footer_in_its_room() {
    let mut app = App::new(M);
    app.room.y = 100.0;
    app.text(vec![]);
    let seen = app.text(vec![]);
    assert!((seen.table.height() - 100.0).abs() < 0.1, "{}", seen.table);
}

#[test]
fn a_table_that_begins_to_scroll_sideways_keeps_its_rows() {
    let mut app = App::at(M, 5000);
    app.columns = vec![Column::exact(500.0), Column::exact(500.0)];
    assert_eq!(app.text(vec![]).first().0, 5000);
}

/// The horizontal bar covers neither the caption nor the last row.
#[test]
fn the_sideways_bar_has_room_below() {
    for caption in [None, Some("A caption")] {
        let mut below = [100.0, 500.0].map(|width| {
            let mut app = App::at(M, M - 1);
            app.columns = vec![Column::exact(width), Column::exact(width)];
            app.set = Box::new(move |table| match caption {
                Some(text) => table.caption(text),
                None => table,
            });
            app.text(vec![]);
            let seen = app.text(vec![]);
            assert!((seen.table.bottom() - ROOM.y).abs() < 0.1, "{}", seen.table);
            seen.table.bottom() - seen.footer.bottom()
        });
        below.reverse();
        assert!((below[0] - below[1] - 10.0).abs() < 0.1, "{below:?}");
    }
}

/// An app with a list that changes above the view: rows by key.
struct Log {
    app: App,
    ids: Vec<u64>,
    /// The id of the next new entry.
    new: u64,
    /// A button in each row.
    buttons: bool,
    /// Request the focus for the button of this entry.
    focus: Option<u64>,
    /// Each frame has a pass that egui discards.
    discard: bool,
    /// How often the last frame asked for a key.
    calls: usize,
}

impl Log {
    fn new(count: u64) -> Self {
        let mut log = Self {
            app: App::new(0),
            ids: (0..count).collect(),
            new: 10_000_000,
            buttons: false,
            focus: None,
            discard: false,
            calls: 0,
        };
        log.frame(vec![]);
        log.frame(vec![]);
        log
    }

    /// Scrolled to `row`, and 20 points of it out of view.
    fn at(count: u64, row: usize) -> Self {
        let mut log = Self::new(count);
        log.app.go = Some((row, Some(Align::Min)));
        log.frame(vec![]);
        log.frame(wheel(MID, vec2(0.0, -20.0)));
        log.rest();
        log
    }

    fn insert(&mut self, at: usize, count: u64) {
        self.ids.splice(at..at, self.new..self.new + count);
        self.new += count;
    }

    /// One frame. The rows are noted by entry, not by index.
    fn frame(&mut self, events: Vec<Event>) -> Seen {
        let Self { app, ids, .. } = self;
        app.count = ids.len();
        let (buttons, discard) = (self.buttons, self.discard);
        let ctx = app.ctx.clone();
        let (mut focused, mut calls) = (None, 0);
        let focus = self.focus.take();
        let mut seen = app.frame(events, |t, count, rows| {
            if discard && ctx.current_pass_index() == 0 {
                ctx.request_discard("a test");
            }
            let key = |i: usize| {
                calls += 1;
                ids[i]
            };
            t.rows_by_key(count, key, |row, i| {
                let entry = ids[i];
                let row = row.show(|r| {
                    r.text(format!("Entry {entry}"));
                    if !buttons {
                        r.text("Text");
                        return;
                    }
                    let button = Button::new("Go").size(ButtonSize::Xs);
                    let button = r.cell(|ui| ui.add(button)).expect("a cell").inner;
                    if focus == Some(entry) {
                        button.request_focus();
                    }
                    if button.has_focus() {
                        focused = Some(entry as usize);
                    }
                });
                rows.push((entry as usize, row.response.rect));
            });
        });
        self.calls = calls;
        seen.focused = focused;
        seen
    }

    fn rest(&mut self) -> Seen {
        for _ in 0..60 {
            self.frame(vec![]);
        }
        self.frame(vec![])
    }

    /// The points of the list above the view.
    fn above(&self, seen: &Seen) -> f32 {
        let (entry, out) = seen.first();
        let index = self.ids.iter().position(|id| *id == entry as u64);
        index.expect("an entry") as f32 * LINE + out
    }

    /// Changes the list and checks that the entries in view stay, in the
    /// frame of the change and after it.
    fn stays(&mut self, change: impl Fn(&mut Self)) {
        let before = self.frame(vec![]);
        for _ in 0..3 {
            change(self);
            for _ in 0..4 {
                let seen = self.frame(vec![]);
                let (first, out) = before.first();
                assert_eq!(seen.first().0, first);
                assert!((seen.first().1 - out).abs() < 0.05, "{seen:?}");
                let place = |s: &Seen| s.row(first).top();
                assert!((place(&seen) - place(&before)).abs() < 0.05);
            }
        }
    }
}

#[test]
fn inserts_above_do_not_move_the_view() {
    for ppp in [1.0, 1.5] {
        for discard in [false, true] {
            // Shorter than the stretch the area scrolls over, and longer.
            // The last one is at the end of its list.
            for (count, row) in [(200, 50), (100_000, 50_000), (100_000, 2), (300, 299)] {
                let mut log = Log::at(count, row);
                log.app.ppp = ppp;
                log.rest();
                log.discard = discard;
                log.stays(|log| log.insert(0, 3));
                log.stays(|log| log.insert(1, 1500));
            }
        }
    }
}

#[test]
fn deletes_above_do_not_move_the_view() {
    for discard in [false, true] {
        for (count, row) in [(200, 50), (100_000, 50_000)] {
            let mut log = Log::at(count, row);
            log.discard = discard;
            log.stays(|log| drop(log.ids.drain(3..9)));
        }
    }
    // The first row in view goes: the next one keeps its place.
    let mut log = Log::at(100_000, 50_000);
    let next = log.frame(vec![]).row(50_001);
    log.ids.remove(50_000);
    log.insert(0, 5);
    let seen = log.frame(vec![]);
    assert!((seen.row(50_001).top() - next.top()).abs() < 0.05);
}

#[test]
fn changes_below_do_not_move_the_view() {
    let mut log = Log::at(1000, 50);
    log.stays(|log| log.insert(55, 4));
    log.stays(|log| drop(log.ids.drain(70..90)));
    // At the top too.
    let mut log = Log::new(1000);
    log.stays(|log| log.insert(1, 4));
    // A list with no entry of the old one stays at its index.
    let mut log = Log::at(20_000, 50);
    log.ids = (1_000_000..1_020_000).collect();
    assert_eq!(log.frame(vec![]).first().0, 1_000_050);
}

/// A pass that only finds out a size moves the view and remembers it.
#[test]
fn a_change_seen_first_in_a_sizing_pass_counts_once() {
    let sized = |log: &mut Log| {
        log.app.sizing = true;
        log.frame(vec![]);
        log.app.sizing = false;
    };
    let mut log = Log::at(100_000, 500);
    log.stays(|log| {
        log.insert(0, 3);
        sized(log);
    });
    let mut log = Log::new(1000);
    log.insert(0, 3);
    sized(&mut log);
    let seen = log.frame(vec![]);
    let at = log.above(&seen);
    assert!(at < 3.0 * LINE && at > 2.0 * LINE, "{at}");
    let seen = log.rest();
    assert_eq!(log.above(&seen), 0.0);
}

/// Rows that come above the view in every frame do not keep a cell in view
/// from being measured again.
#[test]
fn a_cell_grows_while_rows_come_above() {
    let run = |inserts: u64| {
        let mut app = App::at(1000, 500);
        let mut ids: Vec<u64> = (0..1000).collect();
        let mut right = 0.0;
        for frame in 0..30 {
            ids.splice(0..0, (0..inserts).map(|i| 10_000 + frame * 10 + i));
            app.count = ids.len();
            let title = ["Up", "Up and running again"][usize::from(frame > 10)];
            app.set = Box::new(|table| table.row_height(61.0));
            app.frame(vec![], |t, count, rows| {
                t.rows_by_key(
                    count,
                    |i| ids[i],
                    |row, i| {
                        let row = row.show(|r| {
                            r.cell(|ui| Alert::new().show(ui, |ui| ui.add(AlertTitle::new(title))));
                            right = r.text("Text").map_or(0.0, |r| r.rect.left());
                        });
                        rows.push((i, row.response.rect));
                    },
                );
            });
        }
        right
    };
    let still = run(0);
    assert!(still > 150.0, "{still}");
    assert_eq!(run(1), still);
}

/// An unchanged list is asked for the rows it draws and for one more key.
#[test]
fn a_list_at_rest_asks_for_few_keys() {
    let mut log = Log::at(100_000, 500);
    let seen = log.frame(vec![]);
    assert_eq!(log.calls, seen.rows.len() + 1);
    assert_eq!(log.app.passes, 1);
}

#[test]
fn focus_stays_with_its_entry() {
    for (discard, row) in [(false, 0), (true, 0), (false, 500), (false, 50_000)] {
        let mut log = Log::new(100_000);
        log.app.set = Box::new(|table| table.row_height(HIGH));
        log.buttons = true;
        log.frame(vec![]);
        log.focus = Some(4);
        log.frame(vec![]);
        // In view, beside it in the stretch, and far away.
        log.app.go = Some((row, Some(Align::Min)));
        log.frame(vec![]);
        let seen = log.frame(vec![]);
        assert_eq!(seen.focused, Some(4));
        // The rows and one more; the focus adds one, or three out of view.
        let kept = usize::from(row > 0);
        assert_eq!(
            log.calls,
            seen.rows.len() - kept + 1 + 1 + 2 * kept,
            "{row}"
        );
        log.discard = discard;
        for (at, count) in [(0, 1), (2, 40), (0, 700)] {
            log.insert(at, count);
            for _ in 0..3 {
                let seen = log.frame(vec![]);
                assert_eq!(seen.focused, Some(4), "{at} {count}");
                assert_eq!(seen.first().0, row);
            }
        }
        // Rows between the view and the entry: only its index changes.
        let entry = log.ids.iter().position(|id| *id == 4).expect("there");
        log.insert(entry, 30);
        log.frame(vec![]);
        assert_eq!(log.frame(vec![]).focused, Some(4));
        // The first row in view goes, not this one.
        if row > 4 {
            let first = log.frame(vec![]).first().0 as u64;
            log.ids.retain(|id| *id != first);
            log.frame(vec![]);
            assert_eq!(log.frame(vec![]).focused, Some(4), "{row}");
        }
        // Its entry goes, and the focus with it.
        log.ids.retain(|id| *id != 4);
        log.frame(vec![]);
        assert_eq!(log.frame(vec![]).focused, None);
    }
}

/// The way to the top in each frame after `count` new entries, until the
/// app rests.
fn glide(log: &mut Log, count: u64) -> Vec<f32> {
    log.insert(0, count);
    let mut way = vec![];
    for _ in 0..100 {
        let seen = log.frame(vec![]);
        way.push(log.above(&seen));
        if log.app.delay > Duration::ZERO {
            return way;
        }
    }
    panic!("no rest: {way:?}");
}

fn falls(way: &[f32]) -> bool {
    way.windows(2).all(|w| w[1] <= w[0] + 0.05)
}

#[test]
fn glide_at_the_top() {
    let mut log = Log::new(1000);
    let way = glide(&mut log, 3);
    // The rows first keep their place.
    assert!((way[0] - 3.0 * LINE).abs() < 0.05, "{way:?}");
    assert!(falls(&way), "{way:?}");
    // Fast at first, then slower.
    assert!(way[15] < 0.3 * way[0] && way[15] > 0.0, "{way:?}");
    assert!(way.len() > 25, "{way:?}");
    // 0.5 s are 30 frames; then all is still.
    assert!(way[31..].iter().all(|at| *at == 0.0), "{way:?}");
    assert!(way.len() <= 35, "{way:?}");
    for _ in 0..5 {
        log.frame(vec![]);
        assert_eq!(log.app.delay, Duration::MAX);
    }
    // At most one screen of many new rows.
    let way = glide(&mut log, 2000);
    assert!((way[0] - 440.0).abs() < 0.05, "{way:?}");
    assert!(falls(&way) && way.last() == Some(&0.0), "{way:?}");
}

/// Passes that egui discards neither lose nor double a step.
#[test]
fn glide_with_discarded_passes() {
    let way = glide(&mut Log::new(1000), 5);
    let mut log = Log::new(1000);
    log.discard = true;
    let twice = glide(&mut log, 5);
    for (a, b) in way.iter().zip(&twice) {
        assert!((a - b).abs() < 0.05, "{way:?}\n{twice:?}");
    }
    assert_eq!(twice.last(), Some(&0.0));
}

/// A row that comes during a glide changes neither its end nor, in the frame
/// it comes in, the place of the others.
#[test]
fn rows_that_arrive_join_the_glide() {
    let run = |joins: u64| {
        let mut log = Log::new(1000);
        log.insert(0, 3);
        let mut way = vec![];
        for frame in 0..40 {
            if frame == 12 {
                log.insert(0, joins);
            }
            let seen = log.frame(vec![]);
            way.push(log.above(&seen));
        }
        way
    };
    let (alone, joined) = (run(0), run(2));
    assert_eq!(alone[..12], joined[..12]);
    let step = joined[12] - alone[12] - 2.0 * LINE;
    assert!(step.abs() <= 1.0, "{alone:?}\n{joined:?}");
    assert!(falls(&joined[12..]), "{joined:?}");
    let end = |way: &[f32]| way.iter().position(|at| *at == 0.0);
    assert!(end(&alone).is_some_and(|at| at <= 31), "{alone:?}");
    assert!(joined[31..].iter().all(|at| *at == 0.0), "{joined:?}");
}

/// A log at its top shows its newest entry at least every 0.6 s, however fast
/// they come.
#[test]
fn a_busy_log_shows_its_newest_entry() {
    for (rate, discard) in [(1, false), (10, false), (10, true), (100, false)] {
        let mut log = Log::new(1000);
        log.discard = discard;
        let (mut last, mut hidden) = (0.0, 0);
        for frame in 0..360 {
            let new = (frame + 1) * rate / 60 - frame * rate / 60;
            log.insert(0, new);
            let seen = log.frame(vec![]);
            let at = log.above(&seen);
            // The rows go down only, and at most one screen is hidden.
            assert!(at <= last + new as f32 * LINE + 0.05, "{rate}: {at}");
            assert!(at <= 440.05, "{rate}: {at}");
            last = at;
            hidden = if at == 0.0 { 0 } else { hidden + 1 };
            assert!(hidden < 36, "{rate} rows per second, frame {frame}: {at}");
        }
        let seen = log.rest();
        assert_eq!(log.above(&seen), 0.0);
        assert_eq!(log.app.delay, Duration::MAX);
    }
}

/// A list that fits its view, or just begins to overflow, shows its rows
/// without a gap in the very frame that brings a new one.
#[test]
fn inserts_in_a_short_list_leave_no_gap() {
    for held in [false, true] {
        for focus in [None, Some(0)] {
            for count in [1, 3, 9] {
                let mut log = Log::new(count);
                log.app.set = Box::new(|table| table.row_height(HIGH));
                log.buttons = true;
                log.focus = focus;
                if held {
                    let press = Event::PointerButton {
                        pos: pos2(20.0, 60.0),
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    };
                    log.frame(vec![Event::PointerMoved(pos2(20.0, 60.0)), press]);
                }
                for insert in 0..4 {
                    for _ in 0..40 {
                        log.frame(vec![]);
                    }
                    log.insert(0, 1);
                    let what = format!("{count} rows, {focus:?}, held {held}, insert {insert}");
                    let mut before: Option<Seen> = None;
                    for _ in 0..4 {
                        let seen = log.frame(vec![]);
                        let (top, bottom) = (seen.header.bottom(), seen.footer.top() - 1.0);
                        let last = seen.rows.last().expect("rows").1;
                        assert!(last.bottom() >= bottom - 0.1, "{what}: {seen:?}");
                        if log.ids.len() as f32 * HIGH <= 440.0 {
                            let first = seen.row(log.ids[0] as usize);
                            assert!((first.top() - top).abs() < 0.1, "{what}: {seen:?}");
                        }
                        // An app at rest has nothing left to put right.
                        if let Some(before) = before {
                            assert_eq!(before.rows, seen.rows, "{what}");
                        }
                        before = (log.app.delay == Duration::MAX).then_some(seen);
                    }
                }
            }
        }
    }
}

/// A view that gets higher at the end of its list asks for the frame that
/// closes the gap.
#[test]
fn a_higher_view_at_the_end_leaves_no_gap() {
    for focus in [None, Some(99)] {
        let mut log = Log::new(100);
        log.app.set = Box::new(|table| table.row_height(HIGH));
        log.buttons = true;
        log.app.go = Some((99, None));
        log.frame(vec![]);
        log.focus = focus;
        log.rest();
        log.app.room.y += 100.0;
        let mut frames = 0;
        let seen = loop {
            let seen = log.frame(vec![]);
            frames += 1;
            if log.app.delay > Duration::ZERO {
                break seen;
            }
            assert!(frames < 10);
        };
        let last = seen.row(99).bottom();
        assert!((last - seen.footer.top() + 1.0).abs() < 0.1, "{seen:?}");
    }
}

/// The search reaches as far with the focus in a row.
#[test]
fn many_rows_at_once_leave_view_and_focus() {
    for count in [2600, 4000, 4900] {
        for row in [4, 20_000] {
            let mut log = Log::new(100_000);
            log.app.set = Box::new(|table| table.row_height(HIGH));
            log.buttons = true;
            log.frame(vec![]);
            log.focus = Some(6);
            log.frame(vec![]);
            log.app.go = Some((row, Some(Align::Min)));
            log.frame(vec![]);
            assert_eq!(log.frame(vec![]).focused, Some(6));
            log.insert(0, count);
            for _ in 0..3 {
                let seen = log.frame(vec![]);
                assert_eq!(seen.first().0, row, "{count}");
                assert_eq!(seen.focused, Some(6), "{count} {row}");
            }
        }
    }
}

#[test]
fn glide_in_a_list_that_just_overflows() {
    for count in [3, 11, 12] {
        let mut log = Log::new(count);
        let way = glide(&mut log, 5);
        assert!(falls(&way) && way.last() == Some(&0.0), "{count}: {way:?}");
    }
    // It moves from the start, however short the way is.
    let way = glide(&mut Log::new(3), 10);
    assert!((way[0] - 41.0).abs() < 0.05, "{way:?}");
    assert!(way[1] < way[0] - 1.0 && falls(&way), "{way:?}");
}

/// Starts a glide, sends `events` during it and returns the way at each end
/// of the time after.
fn interrupted(discard: bool, events: Vec<Event>) -> [f32; 2] {
    let mut log = Log::new(1000);
    log.discard = discard;
    log.insert(0, 8);
    for _ in 0..5 {
        log.frame(vec![]);
    }
    log.frame(events);
    // The wheel moves the view a little longer.
    for _ in 0..20 {
        log.frame(vec![]);
    }
    let seen = log.frame(vec![]);
    let start = log.above(&seen);
    let seen = log.rest();
    [start, log.above(&seen)]
}

#[test]
fn glide_ends_on_wheel() {
    for discard in [false, true] {
        let [start, end] = interrupted(discard, wheel(MID, vec2(0.0, -30.0)));
        assert!(start > 100.0 && start == end, "{start} {end}");
    }
}

/// A row must not go away under a click.
#[test]
fn glide_ends_on_a_press_in_the_rows() {
    let press = |pos| {
        let button = |pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        vec![Event::PointerMoved(pos), button(true), button(false)]
    };
    let [start, end] = interrupted(false, press(MID));
    assert!(start > 100.0 && start == end, "{start} {end}");
    // Elsewhere it does not matter.
    let [start, end] = interrupted(false, press(pos2(150.0, 650.0)));
    assert!(start < 20.0 && end == 0.0, "{start} {end}");
}

#[test]
fn glide_ends_on_scroll_to_row() {
    let mut log = Log::new(1000);
    log.insert(0, 8);
    for _ in 0..5 {
        log.frame(vec![]);
    }
    log.app.go = Some((100, Some(Align::Min)));
    log.frame(vec![]);
    let seen = log.rest();
    assert_eq!(log.above(&seen), 100.0 * LINE);
    // Asked for in the frame that brings the rows, none begins.
    let mut log = Log::new(1000);
    log.insert(0, 8);
    log.app.go = Some((100, Some(Align::Min)));
    log.frame(vec![]);
    let seen = log.rest();
    assert_eq!(log.above(&seen), 100.0 * LINE);
}

#[test]
fn no_glide_with_focus_in_a_row() {
    let mut log = Log::new(1000);
    log.app.set = Box::new(|table| table.row_height(HIGH));
    log.buttons = true;
    log.focus = Some(2);
    log.frame(vec![]);
    log.frame(vec![]);
    log.insert(0, 3);
    for _ in 0..40 {
        let seen = log.frame(vec![]);
        assert_eq!((seen.first().0, seen.focused), (0, Some(2)));
    }
    // The focus that comes during a glide ends it.
    let mut log = Log::new(1000);
    log.app.set = Box::new(|table| table.row_height(HIGH));
    log.buttons = true;
    log.frame(vec![]);
    log.insert(0, 8);
    for _ in 0..5 {
        log.frame(vec![]);
    }
    log.focus = Some(2);
    log.frame(vec![]);
    let start = log.frame(vec![]).first();
    assert_eq!(log.rest().first(), start);
    assert_ne!(start.0 as u64, log.ids[0]);
}

#[test]
fn reduced_motion() {
    let mut log = Log::new(100_000);
    log.app
        .ctx
        .all_styles_mut(|style| style.animation_time = 0.0);
    for count in [3, 4000] {
        log.insert(0, count);
        let seen = log.frame(vec![]);
        assert_eq!(log.above(&seen), 0.0);
        log.frame(vec![]);
        assert_eq!(log.app.delay, Duration::MAX);
    }
}

#[test]
fn duplicate_keys_do_not_panic() {
    let mut log = Log::new(1000);
    log.app.set = Box::new(|table| table.row_height(HIGH));
    log.buttons = true;
    log.ids[3] = 2;
    log.ids[4] = 2;
    log.focus = Some(2);
    log.frame(vec![]);
    let seen = log.frame(vec![]);
    let entries: Vec<_> = seen.indices()[..6].to_vec();
    assert_eq!(entries, [0, 1, 2, 2, 2, 5]);
    // Each button is a widget of its own.
    let out = log.app.out.as_ref().expect("a frame");
    let tree = out.platform_output.accesskit_update.as_ref();
    let nodes = &tree.expect("accesskit").nodes;
    let buttons = nodes
        .iter()
        .filter(|(_, node)| node.role() == egui::accesskit::Role::Button);
    assert_eq!(buttons.count(), seen.rows.len());
    for at in [0, 3, 4] {
        log.insert(at, 2);
        log.frame(vec![]);
        log.frame(vec![]);
    }
    log.app.go = Some((500, Some(Align::Min)));
    log.frame(vec![]);
    log.insert(0, 1);
    log.rest();
}

/// Keys of rows scrolled past are not kept.
#[test]
fn keys_scrolled_past_leave_no_memory() {
    let mut log = Log::new(100_000);
    let before = log.app.ctx.data(|d| d.len());
    for row in (0..5000).step_by(50) {
        log.app.go = Some((row, Some(Align::Min)));
        log.insert(0, 1);
        log.frame(vec![]);
    }
    let after = log.app.ctx.data(|d| d.len());
    assert!(after <= before + 50, "{before} entries, then {after}");
}

/// The middle of a long list, with its bar.
#[test]
fn table_rows_snapshots() {
    let show = |ui: &mut egui::Ui| {
        let mut table = Table::new()
            .columns([
                Column::exact(100.0),
                Column::auto(),
                Column::auto().align(Align::Max),
            ])
            .caption("A list of your recent invoices.");
        let gone = egui::Id::unique("gone");
        if !ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<bool>(gone), true)) {
            table = table.scroll_to_row(500_000, Some(Align::Center));
        }
        table.show(ui, |t| {
            t.header(|r| [r.head("Invoice"), r.head("Status"), r.head("Amount")]);
            t.rows(M, |row, i| {
                row.selected(i == 500_001).show(|r| {
                    r.text(format!("INV{i}"));
                    r.text(["Paid", "Pending", "Unpaid"][i % 3]);
                    r.text("$250.00");
                })
            });
            t.footer(|r| {
                r.text("Total");
                r.text("");
                r.text("$250.00");
            });
        });
    };
    common::snapshot_all_with("table_rows", vec2(400.0, 360.0), show, |h| {
        h.get_by_label("INV499999").hover();
        h.run();
    });
}
