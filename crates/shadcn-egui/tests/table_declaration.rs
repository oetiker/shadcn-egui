//! A table whose app declares other columns than in the frame before: what was
//! measured belongs to a column, not to its place in the declaration.

mod common;

use egui::{pos2, vec2, Align, Event, Pos2, Rect, Ui, Vec2};
use shadcn_egui::components::button::{Button, ButtonSize};
use shadcn_egui::components::table::{Column, Table, TableRowUi, TableView};
use shadcn_egui::style::Style;
use shadcn_egui::{Palette, Theme};
use std::time::Duration;

const WINDOW: Vec2 = vec2(1200.0, 800.0);

/// The column of a letter, without an id.
fn column(id: char) -> Column {
    match id {
        'a' => Column::auto(),
        'b' => Column::exact(90.0),
        'c' => Column::remainder(),
        'd' => Column::checkbox(),
        'e' => Column::auto().align(Align::Max),
        _ => Column::auto().align(Align::Center),
    }
}

/// The text of a column's cells: each column needs another width.
fn text(id: char) -> String {
    let n = match id {
        'a' => 9,
        'b' => 3,
        'c' => 6,
        'd' => 1,
        'e' => 16,
        _ => 12,
    };
    id.to_string().repeat(n)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Body {
    Static,
    Windowed,
}

/// An app with one table; a string names its columns.
struct App {
    ctx: egui::Context,
    time: f64,
    body: Body,
    room: f32,
    /// The columns have ids.
    ids: bool,
    /// Rows from this one on are in view.
    go: Option<usize>,
    /// This row of the body has wide content in column `a`.
    wide: Option<usize>,
}

/// What a frame showed.
#[derive(Clone, Debug)]
struct Seen {
    /// The left edge and the width of each visible cell of a row, by column.
    cells: Vec<(char, f32, f32)>,
    passes: usize,
    /// Another frame is due soon.
    wakes: bool,
    /// The columns whose content was painted.
    painted: Vec<char>,
}

impl App {
    fn new(body: Body, room: f32, ids: bool) -> Self {
        let ctx = egui::Context::default();
        Theme::new(Style::nova(), Palette::light(), Palette::dark(), 10.0).apply(&ctx);
        ctx.set_theme(egui::Theme::Light);
        ctx.all_styles_mut(|s| s.animation_time = 0.0);
        let mut app = Self {
            ctx,
            time: 0.0,
            body,
            room,
            ids,
            go: None,
            wide: None,
        };
        app.run(vec![], |_| ());
        app
    }

    fn run(&mut self, events: Vec<Event>, add: impl FnMut(&mut Ui)) -> egui::FullOutput {
        self.time += 0.1;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WINDOW)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        common::no_textures(self.ctx.run_ui(input, add))
    }

    fn frame(&mut self, declared: &str, view: Option<&TableView>) -> Seen {
        self.frame_with(vec![], declared, view)
    }

    fn frame_with(&mut self, events: Vec<Event>, declared: &str, view: Option<&TableView>) -> Seen {
        let (body, room, ids, wide) = (self.body, self.room, self.ids, self.wide);
        let mut go = self.go.take();
        let mut cells = Vec::new();
        let mut view = view.cloned();
        let out = self.run(events, |ui| {
            cells.clear();
            ui.set_max_width(room);
            let columns = declared.chars().map(|id| {
                let column = column(id);
                if ids {
                    column.id(id)
                } else {
                    column
                }
            });
            let mut table = Table::new().columns(columns).height(400.0).row_height(48.0);
            if let Some(view) = &mut view {
                table = table.view(view);
            }
            if let Some(row) = go.take() {
                table = table.scroll_to_row(row, Some(Align::Min));
            }
            let mut row = |r: &mut TableRowUi<'_>, index: usize| {
                cells.clear();
                for id in declared.chars() {
                    let mut text = text(id);
                    if id == 'a' && wide == Some(index) {
                        text = text.repeat(3);
                    }
                    let cell = r.cell(|ui| ui.add(Button::new(text).size(ButtonSize::Xs)));
                    if let Some(cell) = cell {
                        let rect = cell.response.rect;
                        cells.push((id, rect.left(), rect.width()));
                    }
                }
            };
            table.show(ui, |t| match body {
                Body::Static => {
                    for i in 0..2 {
                        t.row().show(|r| row(r, i));
                    }
                }
                Body::Windowed => t.rows(1000, |r, i| r.show(|r| row(r, i))),
            });
        });
        cells.sort_by(|a, b| a.1.total_cmp(&b.1));
        let texts: Vec<String> = common::text_shapes(&out)
            .iter()
            .map(|shape| shape.galley.text().to_owned())
            .collect();
        let painted = declared.chars().filter(|&id| texts.contains(&text(id)));
        Seen {
            painted: painted.collect(),
            cells,
            passes: out.platform_output.num_completed_passes,
            wakes: out.viewport_output[&egui::ViewportId::ROOT].repaint_delay
                < Duration::from_secs(1),
        }
    }

    fn rest(&mut self, declared: &str, view: Option<&TableView>) -> Seen {
        let mut seen = self.frame(declared, view);
        for _ in 0..5 {
            seen = self.frame(declared, view);
        }
        assert!(seen.passes == 1 && !seen.wakes, "no rest: {seen:?}");
        seen
    }

    /// What a new app of this kind shows.
    fn fresh(&self, declared: &str, view: Option<&TableView>) -> Vec<(char, f32, f32)> {
        let mut app = Self::new(self.body, self.room, self.ids);
        app.rest(declared, view).cells
    }

    /// The first frame with `declared` shows all of it as a new table does, and
    /// nothing is left to do. Only where the room cuts cells off, their pictures
    /// do not tell whether they changed: they are measured once.
    fn check(&mut self, declared: &str, view: Option<&TableView>) {
        let what = format!(
            "{:?}, room {}, ids {}, view {view:?}: {declared}",
            self.body, self.room, self.ids
        );
        let fresh = self.fresh(declared, view);
        let seen = self.frame(declared, view);
        assert_same(&seen.cells, &fresh, &what);
        assert!(seen.passes <= 2, "{what}: {seen:?}");
        // egui does not paint text outside the table's room.
        for (id, ..) in fresh.iter().filter(|(_, left, w)| left + w <= self.room) {
            assert!(seen.painted.contains(id), "{what}: {id} is blank, {seen:?}");
        }
        let cuts = fresh.iter().any(|(_, left, w)| left + w > self.room);
        let mut measured = 0;
        let mut next = self.frame(declared, view);
        for _ in 0..if cuts { 3 } else { 0 } {
            assert_same(&next.cells, &fresh, &what);
            measured += usize::from(next.passes > 1);
            next = self.frame(declared, view);
        }
        assert!(measured <= 1, "{what}: measured {measured} times");
        assert_eq!(next.cells, seen.cells, "{what}");
        assert!(next.passes == 1 && !next.wakes, "{what}: {next:?}");
    }
}

#[track_caller]
fn assert_same(a: &[(char, f32, f32)], b: &[(char, f32, f32)], what: &str) {
    let near = |(a, b): (&(char, f32, f32), &(char, f32, f32))| {
        a.0 == b.0 && (a.1 - b.1).abs() < 0.1 && (a.2 - b.2).abs() < 0.1
    };
    assert!(
        a.len() == b.len() && a.iter().zip(b).all(near),
        "{what}:\n{a:?}\n{b:?}"
    );
}

fn view(order: &[&str], hidden: &[&str]) -> TableView {
    let mut view = TableView::new();
    view.set_order(order.iter().copied());
    for id in hidden {
        view.set_hidden(id, true);
    }
    view
}

/// Reordered, one added in front, two gone, one swapped for another, all new.
const DECLARED: [&str; 6] = ["edbac", "xedbac", "ebac", "eba", "exa", "cd"];

#[test]
fn columns_with_ids_keep_their_measures() {
    let views = [
        None,
        Some(TableView::new()),
        Some(view(&["e", "x", "a"], &["b"])),
    ];
    for body in [Body::Static, Body::Windowed] {
        for room in [200.0, 1000.0] {
            for view in &views {
                let mut app = App::new(body, room, true);
                app.rest("abcde", view.as_ref());
                for declared in DECLARED {
                    app.check(declared, view.as_ref());
                }
            }
        }
    }
}

#[test]
fn columns_without_ids_are_measured_anew() {
    for body in [Body::Static, Body::Windowed] {
        for room in [200.0, 1000.0] {
            let mut app = App::new(body, room, false);
            app.rest("abcde", None);
            for declared in DECLARED {
                app.check(declared, None);
            }
        }
    }
}

/// A windowed body keeps a width that a row out of view gave, with its column.
#[test]
fn a_width_from_a_row_out_of_view_goes_with_its_column() {
    let mut app = App::new(Body::Windowed, 200.0, true);
    app.wide = Some(0);
    let width = |cells: &[(char, f32, f32)], id: char| {
        let cell = cells.iter().find(|cell| cell.0 == id);
        cell.expect("shown").2
    };
    let wide = width(&app.rest("abe", None).cells, 'a');
    app.go = Some(500);
    assert_eq!(width(&app.rest("abe", None).cells, 'a'), wide);
    let seen = app.frame("xeba", None);
    assert_eq!(width(&seen.cells, 'a'), wide);
    assert!(wide > width(&app.fresh("xeba", None), 'a') + 50.0);
    // Without ids nobody knows whose it was.
    app = App::new(Body::Windowed, 200.0, false);
    app.wide = Some(0);
    app.rest("abe", None);
    app.go = Some(500);
    app.rest("abe", None);
    app.check("eba", None);
}

/// A column that is hidden while the declaration changes comes back as it was,
/// and one that came hidden is measured when it shows.
#[test]
fn hidden_columns_over_a_new_declaration() {
    for body in [Body::Static, Body::Windowed] {
        // Wide enough that no column is cut off: a table that scrolls sideways
        // looks at a cell again when another view brought it into sight.
        let mut app = App::new(body, 1000.0, true);
        app.rest("abcde", Some(&TableView::new()));
        let hidden = view(&[], &["e", "x"]);
        app.rest("abcde", Some(&hidden));
        app.check("xedbac", Some(&hidden));
        app.check("xedbac", Some(&view(&[], &["x"])));
        app.check("xedbac", Some(&TableView::new()));
    }
}

/// Nothing is measured under a held pointer; the columns get their widths
/// when it is released.
#[test]
fn a_new_declaration_under_a_held_pointer() {
    let away = pos2(1100.0, 700.0);
    for body in [Body::Static, Body::Windowed] {
        for ids in [false, true] {
            let mut app = App::new(body, 1000.0, ids);
            app.rest("abcde", None);
            app.frame_with(common::pointer_down(away), "abcde", None);
            for _ in 0..3 {
                let seen = app.frame("edbac", None);
                assert_eq!(seen.painted.len(), 5, "{body:?}, ids {ids}");
            }
            let released = app.frame_with(common::pointer_up(away), "edbac", None);
            assert!(released.wakes || ids, "{body:?}, ids {ids}");
            app.check("edbac", None);
        }
    }
}

/// The same id with another way to get its width.
#[test]
fn a_column_changes_its_kind() {
    let show = |app: &mut App, first: Column| {
        let mut widths = [0.0; 2];
        app.run(vec![], |ui| {
            ui.set_max_width(10.0);
            let columns = [first.clone().id("a"), Column::auto().id("b")];
            Table::new().columns(columns).show(ui, |t| {
                t.row().show(|r| {
                    for (id, width) in ['e', 'a'].into_iter().zip(&mut widths) {
                        let cell = r.cell(|ui| ui.add(Button::new(text(id))));
                        *width = cell.expect("shown").response.rect.width();
                    }
                });
            });
        });
        widths
    };
    let kinds = [
        Column::auto(),
        Column::exact(30.0),
        Column::checkbox(),
        Column::exact(60.0),
        Column::remainder(),
    ];
    let mut app = App::new(Body::Static, 200.0, true);
    for kind in kinds {
        let mut fresh = App::new(Body::Static, 200.0, true);
        show(&mut fresh, kind.clone());
        let fresh = show(&mut fresh, kind.clone());
        assert_eq!(show(&mut app, kind.clone()), fresh, "{kind:?}");
    }
}

/// One frame of a table whose cells fill their columns, as many letters in the
/// cell `a` as `len` and 12 in the others: the width of `a`, the passes, and
/// whether another frame is due.
fn filled(app: &mut App, ids: &str, len: usize) -> (f32, usize, bool) {
    let mut width = 0.0;
    let room = app.room;
    let out = app.run(vec![], |ui| {
        ui.set_max_width(room);
        let columns = ids.chars().map(|id| Column::auto().id(id));
        Table::new().columns(columns).show(ui, |t| {
            t.row().show(|r| {
                for id in ids.chars() {
                    let label = "m".repeat(if id == 'a' { len } else { 12 });
                    let cell = r.cell(|ui| {
                        let size = vec2(ui.available_width(), 20.0);
                        ui.add_sized(size, Button::new(label))
                    });
                    if id == 'a' {
                        width = cell.expect("shown").response.rect.width();
                    }
                }
            });
        });
    });
    let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    let passes = out.platform_output.num_completed_passes;
    (width, passes, delay < Duration::from_secs(1))
}

/// Draws frames as long as one is due; the width of `a` then.
fn filled_at_rest(app: &mut App, ids: &str, len: usize) -> f32 {
    for _ in 0..10 {
        let (width, _, wakes) = filled(app, ids, len);
        if !wakes {
            return width;
        }
    }
    panic!("no rest: {ids}, {len}")
}

/// The text of a cell that fills its room gets shorter or longer in the very
/// frame that declares other columns: its width does not tell, its text does, or
/// it is measured once where it was or is cut off.
#[test]
fn content_that_changes_with_the_declaration() {
    // The same columns, one more behind and before, two swapped, one for
    // another.
    let all = ["abc", "abcx", "xabc", "cba", "abx"].map(|to| ("abc", to));
    let cut = [("bca", "abc"), ("abc", "bac"), ("ba", "ab")];
    let mut cases = vec![];
    for (room, declared) in [
        (1000.0, &all[..]),
        (f32::INFINITY, &all),
        (10.0, &all),
        (300.0, &cut),
        (400.0, &cut),
    ] {
        cases.extend(declared.iter().map(|&(from, to)| (room, from, to)));
    }
    for (room, from, to) in cases {
        for (old, new) in [(20, 5), (5, 20)] {
            let mut app = App::new(Body::Static, room, true);
            filled_at_rest(&mut app, from, old);
            let fresh = filled_at_rest(&mut App::new(Body::Static, room, true), to, new);
            let seen = filled_at_rest(&mut app, to, new);
            assert!(
                (seen - fresh).abs() < 0.1,
                "room {room}, {old} to {new}, {from} to {to}: {seen}, a new table {fresh}"
            );
        }
    }
}

/// Where the cell shows all of its text before and after, nothing is measured;
/// where it was cut off, once.
#[test]
fn the_same_content_in_other_columns() {
    // The passes of the frames after the new declaration.
    let passes = |room: f32, from: &str, to: &str| {
        let mut app = App::new(Body::Static, room, true);
        filled_at_rest(&mut app, from, 20);
        let mut frames = vec![];
        loop {
            let (_, passes, wakes) = filled(&mut app, to, 20);
            frames.push(passes);
            assert!(frames.len() < 10, "no rest: {from} to {to}");
            if !wakes {
                return frames;
            }
        }
    };
    for to in ["acb", "cba", "ab"] {
        assert_eq!(passes(1000.0, "abc", to), [1], "{to}");
    }
    let cut = passes(300.0, "bca", "abc");
    assert_eq!(
        cut.iter().filter(|&&passes| passes > 1).count(),
        1,
        "{cut:?}"
    );
}

/// A cell that was cut off is not measured either where its width tells what it
/// needs, or where its column does not follow it.
#[test]
fn a_cut_cell_that_needs_no_measure() {
    for exact in [false, true] {
        let mut app = App::new(Body::Static, 300.0, true);
        let mut show = |ids: &str| {
            let out = app.run(vec![], |ui| {
                ui.set_max_width(300.0);
                let columns = ids.chars().map(|id| {
                    let column = if exact {
                        Column::exact(200.0)
                    } else {
                        Column::auto()
                    };
                    column.id(id)
                });
                Table::new().columns(columns).show(ui, |t| {
                    t.header(|r| ids.chars().for_each(|_| drop(r.head("m".repeat(20)))));
                    t.row().show(|r| {
                        for _ in ids.chars() {
                            r.cell(|ui| {
                                let width = if exact { ui.available_width() } else { 10.0 };
                                ui.add_sized(vec2(width, 20.0), Button::new("m"))
                            });
                        }
                    });
                });
            });
            let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            let passes = out.platform_output.num_completed_passes;
            (passes, delay < Duration::from_secs(1))
        };
        for _ in 0..5 {
            show("bca");
        }
        for frame in 0..3 {
            assert_eq!(show("abc"), (1, false), "exact {exact}, frame {frame}");
        }
    }
}

/// The content changed with a declaration that did not tell it, and the next frame
/// declares one that would.
#[test]
fn content_that_changes_before_the_last_declaration() {
    let mut app = App::new(Body::Static, 300.0, true);
    filled_at_rest(&mut app, "bca", 20);
    filled(&mut app, "abc", 5);
    filled(&mut app, "abcx", 5);
    // The frame that finds the columns standing.
    filled(&mut app, "abcx", 5);
    let fresh = filled_at_rest(&mut App::new(Body::Static, 300.0, true), "abcx", 5);
    let seen = filled_at_rest(&mut app, "abcx", 5);
    assert!((seen - fresh).abs() < 0.1, "{seen}, a new table {fresh}");
}

/// An app that declares other columns in every frame comes to rest, and the
/// width is right once the columns stand.
#[test]
fn other_columns_in_every_frame_come_to_rest() {
    let mut app = App::new(Body::Static, 300.0, true);
    filled_at_rest(&mut app, "bca", 20);
    let mut wakes = vec![];
    for step in 0..10 {
        let ids = ["abc", "bca"][step % 2];
        let (_, passes, due) = filled(&mut app, ids, 5);
        assert_eq!(passes, 1, "step {step}");
        wakes.push(due);
    }
    // Each cell asks for a frame the first time that it cannot tell.
    assert!(wakes[2..].iter().all(|&due| !due), "{wakes:?}");
    // The frame that finds them standing measures in the next one.
    filled(&mut app, "bca", 5);
    let fresh = filled_at_rest(&mut App::new(Body::Static, 300.0, true), "bca", 5);
    let seen = filled_at_rest(&mut app, "bca", 5);
    assert!((seen - fresh).abs() < 0.1, "{seen}, a new table {fresh}");
}

/// A cell over two columns gives its measure to no other cell: where the
/// columns moved apart, and where a row draws a cell of one in its place.
#[test]
fn a_span_keeps_its_measure_to_itself() {
    let show = |app: &mut App, ids: [&str; 3], span: bool| {
        let mut width = 0.0;
        app.run(vec![], |ui| {
            ui.set_max_width(10.0);
            let columns = ids.map(|id| Column::auto().id(id));
            Table::new().columns(columns).show(ui, |t| {
                t.row().show(|r| {
                    let mut at = 0;
                    while at < ids.len() {
                        let n = if span && ids[at] == "a" { 2 } else { 1 };
                        let label = if n == 2 { "e" } else { "d" };
                        let label = label.repeat(if n == 2 { 40 } else { 2 });
                        let cell = r.cell_span(n, |ui| ui.add(Button::new(label)));
                        if ids[at] == "a" {
                            width = cell.expect("shown").response.rect.width();
                        }
                        at += n;
                    }
                });
                // It keeps the column wider than the cell of one needs.
                t.row().show(|r| {
                    for id in ids {
                        let label = "d".repeat(if id == "a" { 30 } else { 2 });
                        r.cell(|ui| ui.add(Button::new(label)));
                    }
                });
            });
        });
        width
    };
    for ids in [["a", "b", "c"], ["a", "c", "b"], ["c", "a", "b"]] {
        let mut app = App::new(Body::Static, 200.0, true);
        for _ in 0..3 {
            show(&mut app, ["a", "b", "c"], true);
        }
        let mut fresh = App::new(Body::Static, 200.0, true);
        show(&mut fresh, ids, false);
        let fresh = show(&mut fresh, ids, false);
        assert_eq!(show(&mut app, ids, false), fresh, "{ids:?}");
    }
}

/// An exact width that follows the window's: no other declaration, so nothing
/// is measured, and the other columns keep their widths.
#[test]
fn an_exact_width_that_changes_in_every_frame() {
    // The widths of the cells, the passes, and the texts that were painted.
    let show = |app: &mut App, width: f32| {
        let (body, ids) = (app.body, app.ids);
        let mut cells = [0.0; 3];
        let out = app.run(vec![], |ui| {
            let columns = [Column::exact(width), Column::auto(), Column::remainder()];
            let columns = columns.into_iter().zip(["a", "b", "c"]);
            let columns = columns.map(|(c, id)| if ids { c.id(id) } else { c });
            let mut row = |r: &mut TableRowUi<'_>| {
                for (id, cell) in ['a', 'e', 'c'].into_iter().zip(&mut cells) {
                    let button = Button::new(text(id)).size(ButtonSize::Xs);
                    let shown = r.cell(|ui| ui.add(button));
                    *cell = shown.expect("shown").response.rect.width();
                }
            };
            let table = Table::new().columns(columns).height(400.0).row_height(48.0);
            table.show(ui, |t| match body {
                Body::Static => drop(t.row().show(&mut row)),
                Body::Windowed => t.rows(1000, |r, _| r.show(&mut row)),
            });
        });
        let texts = common::text_shapes(&out);
        let painted = ['a', 'e', 'c'].map(|id| texts.iter().any(|t| t.galley.text() == text(id)));
        (cells, out.platform_output.num_completed_passes, painted)
    };
    for body in [Body::Static, Body::Windowed] {
        for ids in [false, true] {
            let mut app = App::new(body, 1000.0, ids);
            for _ in 0..5 {
                show(&mut app, 300.0);
            }
            let auto = show(&mut app, 300.0).0[1];
            for step in 1..=20 {
                let width = 300.0 + 3.0 * step as f32;
                let what = format!("{body:?}, ids {ids}, step {step}");
                let (cells, passes, painted) = show(&mut app, width);
                assert_eq!(passes, 1, "{what}");
                assert_eq!(painted, [true; 3], "{what}");
                assert!((cells[0] - width).abs() < 0.1, "{what}: {cells:?}");
                assert!((cells[1] - auto).abs() < 0.1, "{what}: {cells:?} {auto}");
            }
        }
    }
}
