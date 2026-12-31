//! `TableView`: hidden and moved columns, and Tab through them as they stand
//! on the screen.

mod common;

use egui::accesskit::{Node, NodeId, Role};
use egui::{vec2, Align, Event, Id, Key, Modifiers, Pos2, Rect, Response, Sense, Ui, Vec2};
use egui_kittest::kittest::Queryable as _;
use shadcn_egui::components::badge::Badge;
use shadcn_egui::components::button::{Button, ButtonSize};
use shadcn_egui::components::checkbox::Checkbox;
use shadcn_egui::components::dialog::Dialog;
use shadcn_egui::components::input::Input;
use shadcn_egui::components::label::Label;
use shadcn_egui::components::popover::Popover;
use shadcn_egui::components::scroll_area::ScrollArea;
use shadcn_egui::components::table::{
    Column, RemoteRows, RowWindow, SortState, Table, TableColumnsMenu, TableHead, TableRowUi,
    TableView,
};
use shadcn_egui::layout;
use shadcn_egui::style::Style;
use shadcn_egui::{Palette, Theme};
use std::cell::RefCell;

const WINDOW: Vec2 = vec2(900.0, 800.0);

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    Theme::new(Style::nova(), Palette::light(), Palette::dark(), 10.0).apply(&ctx);
    ctx.set_theme(egui::Theme::Light);
    ctx.enable_accesskit();
    frame(&ctx, 0.0, vec![], |_| ());
    ctx
}

/// One frame at `time`, and how many passes it took.
fn frame(
    ctx: &egui::Context,
    time: f64,
    events: Vec<Event>,
    add: impl FnMut(&mut Ui),
) -> (egui::FullOutput, usize) {
    frame_in(ctx, WINDOW, time, events, add)
}

/// [`frame`] in a window of this size.
fn frame_in(
    ctx: &egui::Context,
    window: Vec2,
    time: f64,
    events: Vec<Event>,
    add: impl FnMut(&mut Ui),
) -> (egui::FullOutput, usize) {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, window)),
        time: Some(time),
        events,
        ..Default::default()
    };
    let out = common::no_textures(ctx.run_ui(input, add));
    let passes = out.platform_output.num_completed_passes;
    (out, passes)
}

/// Columns with these ids.
fn columns<const N: usize>(ids: [&str; N]) -> [Column; N] {
    ids.map(|id| Column::auto().id(id))
}

fn view(order: &[&str], hidden: &[&str]) -> TableView {
    let mut view = TableView::new();
    view.set_order(order.iter().copied());
    for id in hidden {
        view.set_hidden(id, true);
    }
    view
}

// ------------------------------------------------------------ cells and widths

/// The rects of the cells of one row, by the declared column; `None` where
/// hidden. A cell holds a space of this width.
fn cells(ui: &mut Ui, view: &mut TableView, widths: [f32; 3]) -> [Option<Rect>; 3] {
    let shown = Table::new()
        .columns(columns(["a", "b", "c"]))
        .view(view)
        .show(ui, |t| {
            let row = t.row().show(|r| {
                widths.map(|width| {
                    let cell = r.cell(|ui| ui.allocate_space(vec2(width, 10.0)));
                    cell.map(|cell| cell.response.rect)
                })
            });
            row.inner
        });
    shown.inner
}

#[test]
fn hidden_cells_do_not_run() {
    let ctx = context();
    let mut view = view(&[], &["b"]);
    let mut ran = Vec::new();
    for time in [1.0, 2.0] {
        ran.clear();
        frame(&ctx, time, vec![], |ui| {
            Table::new()
                .columns(columns(["a", "b", "c"]))
                .view(&mut view)
                .show(ui, |t| {
                    t.header(|r| {
                        assert!(r.head("A").is_some());
                        assert!(r.head("B").is_none());
                        assert!(r.head("C").is_some());
                    });
                    t.row().show(|r| {
                        for id in ["a", "b", "c"] {
                            let cell = r.cell(|_| ran.push(id));
                            assert_eq!(cell.is_some(), id != "b");
                        }
                    });
                    t.row().show(|r| {
                        r.text("A");
                        // Over hidden columns only.
                        assert!(r.cell_span(1, |_| ran.push("span")).is_none());
                        assert!(r.text("C").is_some());
                    });
                });
        });
    }
    assert_eq!(ran, ["a", "c"]);
}

#[test]
fn row_code_does_not_change() {
    let ctx = context();
    let places = |time: f64, view: &mut TableView| {
        let mut at = [None; 3];
        frame(&ctx, time, vec![], |ui| at = cells(ui, view, [40.0; 3]));
        at.map(|rect| rect.map(|r| r.left()))
    };
    let mut declared = TableView::new();
    let [a, b, c] = places(1.0, &mut declared).map(|x| x.expect("shown"));
    assert!(a < b && b < c);
    let [a, b, c] = places(2.0, &mut view(&["c", "a", "b"], &[])).map(|x| x.expect("shown"));
    assert!(c < a && a < b);
    let [a, b, c] = places(3.0, &mut view(&["c", "a", "b"], &["a"]));
    assert!(a.is_none() && c < b, "{b:?} {c:?}");
}

/// Nothing is left to show, and nothing fails.
#[test]
fn all_columns_hidden() {
    let ctx = context();
    let mut view = view(&["c", "a", "b"], &["a", "b", "c"]);
    for time in [1.0, 2.0] {
        frame(&ctx, time, vec![], |ui| {
            assert_eq!(cells(ui, &mut view, [40.0; 3]), [None; 3]);
        });
    }
}

#[test]
fn widths_follow_the_id() {
    let ctx = context();
    let mut time = 0.0;
    let mut widths = |view: &mut TableView| {
        time += 1.0;
        let mut at = [None; 3];
        let (_, passes) = frame(&ctx, time, vec![], |ui| {
            // Room for the content only: nothing is shared out.
            ui.set_max_width(10.0);
            at = cells(ui, view, [40.0, 90.0, 140.0]);
        });
        (at.map(|rect| rect.map(|r| r.width())), passes)
    };
    let (all, _) = widths(&mut TableView::new());
    let [a, b, c] = all.map(|width| width.expect("shown"));
    assert!(a + 49.0 < b && b + 49.0 < c, "{all:?}");
    // The first frame with another order has the widths: no pass is discarded.
    assert_eq!(widths(&mut view(&["c", "a", "b"], &[])), (all, 1));
    let hidden = [Some(a), None, Some(c)];
    assert_eq!(widths(&mut view(&["c", "a"], &["b"])), (hidden, 1));
    assert_eq!(widths(&mut view(&[], &["b"])), (hidden, 1));
    // It comes back with the width it had.
    assert_eq!(widths(&mut view(&["b"], &[])), (all, 1));
}

/// The widths of a windowed body only grow; those that a row out of view
/// gave go along with the column too.
#[test]
fn widths_of_a_windowed_body_follow_the_id() {
    let ctx = context();
    let mut time = 0.0;
    let mut widths = |view: &mut TableView, go: Option<usize>| {
        let mut at = [None; 2];
        for go in [go, None, None, None] {
            time += 1.0;
            frame(&ctx, time, vec![], |ui| {
                ui.set_max_width(10.0);
                let mut table = Table::new()
                    .columns(columns(["a", "b"]))
                    .view(view)
                    .height(300.0);
                if let Some(row) = go {
                    table = table.scroll_to_row(row, Some(Align::Min));
                }
                table.show(ui, |t| {
                    t.rows(1000, |row, i| {
                        row.show(|r| {
                            let wide = if i == 0 { 200.0 } else { 50.0 };
                            for (at, width) in at.iter_mut().zip([wide, 80.0]) {
                                let cell = r.cell(|ui| ui.allocate_space(vec2(width, 10.0)));
                                *at = cell.map(|cell| cell.response.rect.width());
                            }
                        })
                    });
                });
            });
        }
        at
    };
    let all = widths(&mut TableView::new(), None);
    assert!(all[0] >= Some(200.0), "{all:?}");
    assert_eq!(widths(&mut TableView::new(), Some(500)), all);
    assert_eq!(widths(&mut view(&["b", "a"], &[]), None), all);
    assert_eq!(widths(&mut view(&["b", "a"], &["a"]), None), [None, all[1]]);
    assert_eq!(widths(&mut view(&["b", "a"], &[]), None), all);
}

/// Text and a cell over the first two of three columns: the cell's rect.
fn span(ctx: &egui::Context, time: f64, view: &mut TableView) -> [Option<Rect>; 4] {
    let mut out = [None; 4];
    frame(ctx, time, vec![], |ui| {
        Table::new()
            .columns(columns(["a", "b", "c"]))
            .view(view)
            .show(ui, |t| {
                let row = t.row().show(|r| {
                    [40.0, 60.0, 80.0].map(|width| {
                        let cell = r.cell(|ui| ui.allocate_space(vec2(width, 10.0)));
                        cell.map(|cell| cell.response.rect)
                    })
                });
                let foot = t.footer(|r| {
                    let span = r.cell_span(2, |ui| ui.label("Total"));
                    r.text("Sum");
                    span.map(|span| span.response.rect)
                });
                let [a, b, c] = row.inner;
                out = [a, b, c, foot.inner];
            });
    });
    out
}

#[test]
fn span_over_moved_and_hidden_columns() {
    let ctx = context();
    let mut time = 0.0;
    let mut check = |order: &[&str], hidden: &[&str], covers: &[usize]| {
        time += 1.0;
        let all = span(&ctx, time, &mut view(order, hidden));
        let covered = covers.iter().map(|&c| all[c].expect("shown").x_range());
        let covered = covered.reduce(|a, b| egui::Rangef::new(a.min.min(b.min), a.max.max(b.max)));
        assert_eq!(all[3].map(|r| r.x_range()), covered, "{order:?} {hidden:?}");
    };
    check(&[], &[], &[0, 1]);
    check(&["c", "b", "a"], &[], &[0, 1]);
    // They do not stand together: from the leftmost one.
    check(&["b", "c", "a"], &[], &[1]);
    check(&["b", "c", "a"], &["c"], &[0, 1]);
    check(&[], &["a"], &[1]);
    check(&["b", "a"], &["b"], &[0]);
    check(&[], &["a", "b"], &[]);
}

/// A span makes room in a visible column.
#[test]
fn a_span_widens_its_last_visible_column() {
    let ctx = context();
    let mut seen = [0.0; 2];
    let mut view = view(&["c", "a"], &["b"]);
    for time in [1.0, 2.0] {
        frame(&ctx, time, vec![], |ui| {
            ui.set_max_width(10.0);
            Table::new()
                .columns(columns(["a", "b", "c"]))
                .view(&mut view)
                .show(ui, |t| {
                    let cell = t.row().show(|r| {
                        let cell = r.cell(|ui| ui.allocate_space(vec2(20.0, 10.0)));
                        r.text("B");
                        r.text("C");
                        cell.expect("shown").response.rect.width()
                    });
                    let foot = t.footer(|r| {
                        let cell = r.cell_span(2, |ui| ui.allocate_space(vec2(300.0, 10.0)));
                        r.text("C");
                        cell.expect("shown").response.rect.width()
                    });
                    seen = [cell.inner, foot.inner];
                });
        });
    }
    assert!(seen[0] >= 300.0, "{seen:?}");
    assert_eq!(seen[0], seen[1]);
}

fn with_view(columns: Vec<Column>) {
    let ctx = context();
    let mut view = TableView::new();
    frame(&ctx, 1.0, vec![], |ui| {
        Table::new()
            .columns(columns.clone())
            .view(&mut view)
            .show(ui, |_| ());
    });
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "Column::id")]
fn missing_column_id_panics_in_debug() {
    with_view(vec![Column::auto().id("a"), Column::auto()]);
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "Column::id")]
fn repeated_column_id_panics_in_debug() {
    with_view(columns(["a", "b", "a"]).to_vec());
}

/// The columns that show fill the table, and the row with its fill spans
/// them, whichever is the last one.
#[test]
fn last_visible_column_and_row_fill() {
    let ctx = context();
    let muted = Palette::light().muted;
    for (n, (order, hidden, last)) in [
        (vec![], vec!["c"], 1),
        (vec!["c", "b", "a"], vec![], 0),
        (vec!["b", "c", "a"], vec!["a"], 2),
    ]
    .into_iter()
    .enumerate()
    {
        let mut view = view(&order, &hidden);
        let mut seen = None;
        let mut out = None;
        for step in 0..2 {
            let time = f64::from(step) + 10.0 * n as f64 + 1.0;
            let (full, _) = frame(&ctx, time, vec![], |ui| {
                ui.set_max_width(500.0);
                let shown = Table::new()
                    .columns(columns(["a", "b", "c"]))
                    .view(&mut view)
                    .show(ui, |t| {
                        t.row().selected(true).show(|r| {
                            [0, 1, 2].map(|_| {
                                r.cell(|ui| ui.label("Text"))
                                    .map(|cell| cell.response.rect.right())
                            })
                        })
                    });
                let row = shown.inner;
                seen = Some((shown.response.rect, row.response.rect, row.inner));
            });
            out = Some(full);
        }
        let (table, row, cells) = seen.expect("the table ran");
        assert_eq!(row.x_range(), table.x_range());
        let right = cells[last].expect("shown");
        assert!((right - table.right()).abs() < 0.05, "{right} in {table}");
        let fills = common::box_fills(&out.expect("a frame"));
        let filled = |fill: &(Rect, egui::Color32)| {
            fill.1 == muted && (fill.0.width() - row.width()).abs() < 0.6
        };
        assert!(fills.iter().any(filled), "{order:?}: {fills:?}");
    }
}

/// A cell for a screen reader: its first column on the screen, its span and its
/// name.
type Heard = (Option<usize>, Option<usize>, String);

/// The cells of each row, in the order in which a screen reader goes through
/// them.
fn heard(out: &egui::FullOutput) -> Vec<Vec<Heard>> {
    let update = out.platform_output.accesskit_update.as_ref();
    let nodes = &update.expect("nodes").nodes;
    let node = |id: &NodeId| &nodes.iter().find(|n| n.0 == *id).expect("a node").1;
    let name = |cell: &Node| {
        let names = cell.labelled_by().iter();
        let name = |id| node(id).value().or(node(id).label());
        names.filter_map(name).collect::<String>()
    };
    let rows = nodes.iter().filter(|n| n.1.role() == Role::Row);
    let mut rows: Vec<_> = rows.map(|n| &n.1).collect();
    rows.sort_by_key(|row| row.row_index());
    rows.iter()
        .map(|row| {
            // The cells are in the row's `Ui`.
            let cells = row.children().iter().flat_map(|id| node(id).children());
            let cells = cells.map(node).filter(|n| n.column_index().is_some());
            cells
                .map(|n| (n.column_index(), n.column_span(), name(n)))
                .collect()
        })
        .collect()
}

/// Screen readers hear the columns as they stand on the screen, in the header
/// and the footer too.
#[test]
fn accessibility_tells_the_screen() {
    let ctx = context();
    let mut view = view(&["d", "c", "b", "a"], &["b"]);
    let mut texts = Vec::new();
    let (out, _) = frame(&ctx, 1.0, vec![], |ui| {
        let table = Table::new().columns(columns(["a", "b", "c", "d"]));
        table.view(&mut view).show(ui, |t| {
            t.header(|r| {
                for id in ["A", "B", "C", "D"] {
                    r.head(id);
                }
            });
            t.row().sense(Sense::click()).show(|r| {
                let ids = ["a", "b", "c", "d"].map(|id| r.text(id).map(|text| text.id));
                texts = ids.into_iter().flatten().collect();
            });
            t.footer(|r| {
                r.cell_span(2, |ui| ui.label("Total"));
                r.cell_span(2, |ui| ui.label("Sum"));
            });
        });
    });
    let update = out.platform_output.accesskit_update.as_ref();
    let nodes = &update.expect("nodes").nodes;
    let table = nodes.iter().find(|n| n.1.role() == Role::Table);
    assert_eq!(table.expect("a table").1.column_count(), Some(3));
    let one = |at: usize, name: &str| (Some(at), None, name.to_owned());
    let rows = heard(&out);
    assert_eq!(rows[0], [one(0, "D"), one(1, "C"), one(2, "A")]);
    assert_eq!(rows[1], [one(0, "d"), one(1, "c"), one(2, "a")]);
    // The span over a hidden column is a cell of one.
    let span = (Some(0), Some(2), String::new());
    assert_eq!(rows[2], [span, one(2, "")]);
    // A row that can be clicked takes its name from its texts.
    let row = nodes
        .iter()
        .find(|n| n.1.row_index() == Some(1) && n.1.role() == Role::Row);
    texts.reverse();
    let texts: Vec<_> = texts.iter().map(|id| id.accesskit_id()).collect();
    assert_eq!(row.expect("a row").1.labelled_by(), texts);
}

// ------------------------------------------------------------------ Tab order

/// The columns of a [`Page`]: a button, a checkbox, a field, two buttons, a
/// text, a button.
const IDS: [&str; 6] = ["a", "b", "c", "de", "text", "f"];
const NAMES: [&[&str]; 6] = [&["a"], &["b"], &["c"], &["d", "e"], &[], &["f"]];

/// Name, response and whether the widget had the focus when it was drawn.
type Drawn = RefCell<Vec<(String, Response, bool)>>;

struct Page {
    ctx: egui::Context,
    time: f64,
    /// The visible columns, as they stand on the screen.
    order: Vec<usize>,
    rows: Vec<u32>,
    text: RefCell<String>,
    checked: RefCell<bool>,
    /// The rows are those of a windowed body.
    windowed: bool,
    discard: bool,
    /// An area of its own is called after button a of row 2.
    area: bool,
    /// This button of row 2 has a popover.
    popover: Option<&'static str>,
    row_stop: bool,
    /// Columns b and c share a cell.
    span: bool,
    /// The footer holds buttons in columns a and f.
    foot: bool,
    lock: bool,
    /// Widgets after the table.
    tail: bool,
    /// Button a of this row is not drawn.
    no_button: Option<u32>,
    ask: Option<String>,
    rects: Vec<(String, Rect)>,
    /// Per pass, the widgets that saw themselves focused.
    shown: Vec<Vec<String>>,
    /// Per pass, the focus at its end.
    end: Vec<Option<String>>,
}

impl Page {
    fn new(order: &[usize]) -> Self {
        Self::with(order, |_| ())
    }

    fn with(order: &[usize], set: impl FnOnce(&mut Self)) -> Self {
        let mut page = Self {
            ctx: context(),
            time: 1.0,
            order: order.to_vec(),
            rows: vec![1, 2, 3],
            text: RefCell::new("abc".into()),
            checked: RefCell::new(false),
            windowed: false,
            discard: false,
            area: false,
            popover: None,
            row_stop: false,
            span: false,
            foot: false,
            lock: false,
            tail: true,
            no_button: None,
            ask: None,
            rects: vec![],
            shown: vec![],
            end: vec![],
        };
        set(&mut page);
        page.idle(3);
        page
    }

    fn idle(&mut self, frames: usize) {
        for _ in 0..frames {
            self.run(vec![]);
        }
    }

    /// One frame. The passes it took are those of `shown`.
    fn run(&mut self, events: Vec<Event>) {
        self.shown.clear();
        self.end.clear();
        self.time += 1.0 / 60.0;
        let (ctx, time) = (self.ctx.clone(), self.time);
        frame(&ctx, time, events, |ui| self.ui(ui));
    }

    fn cell(&self, ui: &mut Ui, row: u32, col: usize, names: &Drawn) {
        let note = |name: &str, r: Response| {
            let focus = r.has_focus();
            names.borrow_mut().push((name.to_owned(), r, focus));
        };
        let button = |ui: &mut Ui, letter: &str| {
            let r = ui.add(Button::new(format!("{row}{letter}")).size(ButtonSize::Xs));
            if row == 2 && self.popover == Some(letter) {
                Popover::new(&r).show(|ui| {
                    note("pop1", ui.add(Button::new("pop1")));
                    note("pop2", ui.add(Button::new("pop2")));
                });
            }
            note(&format!("{row}{letter}"), r);
        };
        match col {
            0 if self.no_button != Some(row) => {
                button(ui, "a");
                if self.area && row == 2 {
                    egui::Area::new(Id::unique("area"))
                        .fixed_pos(egui::pos2(10.0, 600.0))
                        .show(ui.ctx(), |ui| {
                            note("pop1", ui.add(Button::new("pop1")));
                            note("pop2", ui.add(Button::new("pop2")));
                        });
                }
            }
            1 => {
                let checked = &mut *self.checked.borrow_mut();
                note(&format!("{row}b"), ui.add(Checkbox::new(checked)));
            }
            2 => {
                let text = &mut *self.text.borrow_mut();
                let field = if self.lock {
                    ui.add(egui::TextEdit::singleline(text).lock_focus(true))
                } else {
                    ui.add(Input::new(text).max_width(60.0))
                };
                note(&format!("{row}c"), field);
            }
            3 => {
                button(ui, "d");
                button(ui, "e");
            }
            5 => button(ui, "f"),
            _ => drop(ui.label("text")),
        }
    }

    fn cells(&self, r: &mut TableRowUi<'_>, row: u32, names: &Drawn) {
        let mut col = 0;
        while col < IDS.len() {
            if self.span && col == 1 {
                r.cell_span(2, |ui| {
                    self.cell(ui, row, 1, names);
                    self.cell(ui, row, 2, names);
                });
                col += 2;
            } else {
                r.cell(|ui| self.cell(ui, row, col, names));
                col += 1;
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        let names = Drawn::default();
        let note = |name: &str, r: Response| {
            let focus = r.has_focus();
            names.borrow_mut().push((name.to_owned(), r, focus));
        };
        note("before0", ui.add(Button::new("before0")));
        note("before", ui.add(Button::new("before")));
        let mut view = TableView::new();
        view.set_order(self.order.iter().map(|&c| IDS[c]));
        for (c, id) in IDS.iter().enumerate() {
            view.set_hidden(id, !self.order.contains(&c));
        }
        let sense = if self.row_stop {
            Sense::click()
        } else {
            Sense::hover()
        };
        Table::new()
            .columns(columns(IDS))
            .view(&mut view)
            .height(300.0)
            .row_height(48.0)
            .show(ui, |t| {
                t.header(|r| {
                    for id in IDS {
                        r.head(id);
                    }
                });
                if self.windowed {
                    t.rows_by_key(
                        self.rows.len(),
                        |i| self.rows[i],
                        |row, i| {
                            let id = self.rows[i];
                            let row = row.sense(sense).show(|r| self.cells(r, id, &names));
                            if self.row_stop {
                                note(&format!("{id}row"), row.response);
                            }
                        },
                    );
                } else {
                    for &id in &self.rows {
                        let row = t.row().sense(sense).show(|r| self.cells(r, id, &names));
                        if self.row_stop {
                            note(&format!("{id}row"), row.response);
                        }
                    }
                }
                if self.foot {
                    t.footer(|r| {
                        r.cell(|ui| note("foot a", ui.add(Button::new("foot a"))));
                        r.cell_span(4, |ui| ui.label("Total"));
                        r.cell(|ui| note("foot f", ui.add(Button::new("foot f"))));
                    });
                }
            });
        if self.tail {
            note("after", ui.add(Button::new("after")));
            note("after0", ui.add(Button::new("after0")));
        }
        let names = names.into_inner();
        if let Some(ask) = self.ask.take() {
            let widget = names.iter().find(|n| n.0 == ask).expect("it is drawn");
            widget.1.request_focus();
        }
        let shown = names.iter().filter(|n| n.2).map(|n| n.0.clone());
        self.shown.push(shown.collect());
        let focused = ui.memory(|m| m.focused());
        self.end.push(focused.map(|id| {
            let widget = names.iter().find(|n| n.1.id == id);
            widget.map_or_else(|| format!("?{id:?}"), |n| n.0.clone())
        }));
        self.rects = names.iter().map(|n| (n.0.clone(), n.1.rect)).collect();
        if self.discard && ui.ctx().current_pass_index() == 0 {
            ui.ctx().request_discard("a test");
        }
    }

    /// The widget that has the focus.
    fn at(&self) -> Option<&str> {
        self.end.last().expect("a pass").as_deref()
    }

    fn rect(&self, name: &str) -> Rect {
        let found = self.rects.iter().find(|r| r.0 == name);
        found.unwrap_or_else(|| panic!("{name} is not drawn")).1
    }

    fn click(&mut self, name: &str) {
        let pos = self.rect(name).center();
        self.run(common::pointer_down(pos));
        self.run(common::pointer_up(pos));
        self.idle(1);
    }

    fn focus(&mut self, name: &str) {
        self.ask = Some(name.into());
        self.idle(2);
        assert_eq!(self.at(), Some(name));
    }

    /// Presses Tab or Shift+Tab and returns the place where the focus rests.
    /// Every pass shows the old place, none, or the new one, in that order.
    fn tab(&mut self, back: bool) -> String {
        let old = self.at().map(str::to_owned);
        let mut trace = vec![];
        self.run(tab_key(back));
        trace.append(&mut self.shown);
        for _ in 0..4 {
            self.run(vec![]);
            trace.append(&mut self.shown);
        }
        let rest = self.at().unwrap_or("none").to_owned();
        let mut stage = 0;
        for shown in &trace {
            assert!(shown.len() <= 1, "two rings: {trace:?}");
            let now = match shown.first() {
                None => 1,
                Some(name) if *name == rest => 2,
                Some(name) if Some(name) == old.as_ref() => 0,
                Some(_) => panic!("a wrong widget on the way to {rest}: {trace:?}"),
            };
            assert!(now >= stage, "the focus went back: {trace:?}");
            stage = now;
        }
        rest
    }

    fn walk(&mut self, back: bool, steps: usize) -> Vec<String> {
        (0..steps).map(|_| self.tab(back)).collect()
    }

    /// The names on the page in screen order.
    fn expected(&self) -> Vec<String> {
        let mut all = vec!["before0".to_owned(), "before".into()];
        for row in &self.rows {
            if self.row_stop {
                all.push(format!("{row}row"));
            }
            let mut spanned = false;
            for &c in &self.order {
                let names: &[&str] = if self.span && (c == 1 || c == 2) {
                    if std::mem::replace(&mut spanned, true) {
                        continue;
                    }
                    &["b", "c"]
                } else {
                    NAMES[c]
                };
                all.extend(names.iter().map(|name| format!("{row}{name}")));
            }
        }
        if self.foot {
            let foot = self.order.iter().filter_map(|c| match c {
                0 => Some("foot a".to_owned()),
                5 => Some("foot f".to_owned()),
                _ => None,
            });
            all.extend(foot);
        }
        if self.tail {
            all.extend(["after".to_owned(), "after0".into()]);
        }
        all
    }

    /// Tab goes through the whole page in screen order, both ways.
    fn check_round(&mut self) {
        let want = self.expected();
        self.focus("before0");
        let mut forward = want[1..].to_vec();
        forward.push("before0".into()); // It wraps, as in egui.
        assert_eq!(self.walk(false, want.len()), forward, "{:?}", self.order);
        self.focus("after0");
        let back: Vec<_> = want[..want.len() - 1].iter().rev().cloned().collect();
        assert_eq!(self.walk(true, back.len()), back, "{:?}", self.order);
    }
}

fn tab_key(back: bool) -> Vec<Event> {
    let shift = if back {
        Modifiers::SHIFT
    } else {
        Modifiers::NONE
    };
    common::key_with(shift, Key::Tab)
}

const DECLARED: &[usize] = &[0, 1, 2, 3, 4, 5];
const ORDERS: [&[usize]; 6] = [
    DECLARED,
    &[3, 0, 5, 4, 2, 1],
    &[5, 4, 3, 2, 1, 0],
    &[4, 5, 0, 2, 1, 3],
    &[2, 5, 1],
    &[4, 2],
];

#[test]
fn whole_page_both_ways_moved_and_hidden_columns() {
    for order in ORDERS {
        Page::new(order).check_round();
    }
}

#[test]
fn a_footer_goes_in_screen_order_too() {
    for order in ORDERS {
        Page::with(order, |p| p.foot = true).check_round();
    }
}

#[test]
fn row_itself_is_a_stop() {
    for windowed in [false, true] {
        let set = |p: &mut Page| (p.row_stop, p.windowed) = (true, windowed);
        Page::with(ORDERS[1], set).check_round();
    }
}

#[test]
fn multi_pass_frames() {
    for order in ORDERS {
        Page::with(order, |p| p.discard = true).check_round();
    }
}

#[test]
fn nothing_focused() {
    assert_eq!(Page::new(ORDERS[1]).tab(false), "before0");
    assert_eq!(Page::new(ORDERS[1]).tab(true), "after0");
}

#[test]
fn order_changes_while_a_cell_has_the_focus() {
    for back in [false, true] {
        let mut p = Page::new(ORDERS[1]);
        p.focus("2a");
        // The key arrives in the same pass as the new order.
        p.order = ORDERS[3].to_vec(); // f a c b d e
        assert_eq!(p.tab(back), if back { "2f" } else { "2c" });
        p.order = ORDERS[2].to_vec(); // f d e c b a
        assert_eq!(p.tab(back), if back { "1a" } else { "2b" });
    }
}

/// The widgets are the same ones wherever their column stands.
#[test]
fn a_moved_cell_keeps_its_focus() {
    let mut p = Page::new(DECLARED);
    p.focus("2c");
    for order in [ORDERS[1], ORDERS[4], DECLARED] {
        p.order = order.to_vec();
        p.idle(2);
        assert_eq!(p.at(), Some("2c"));
    }
    p.run(vec![Event::Text("x".into())]);
    assert!(p.text.borrow().contains('x'));
}

#[test]
fn hiding_columns_while_focused_elsewhere_and_on_it() {
    let mut p = Page::new(ORDERS[1]); // d e a f c b
    p.focus("2a");
    p.order = vec![3, 0, 4, 2, 1]; // f goes in the pass of the key
    assert_eq!(p.tab(false), "2c");
    p.order = vec![3, 0, 4, 1]; // The column with the focus goes.
    p.idle(2);
    assert_eq!(p.at(), None);
}

#[test]
fn shown_column_comes_back() {
    let mut p = Page::new(&[3, 0, 4, 2, 1]);
    p.focus("2a");
    p.order = ORDERS[1].to_vec(); // f is back, right after a
    p.run(vec![]);
    assert_eq!(p.tab(false), "2f");
}

#[test]
fn rows_appear_and_go() {
    let page = |order: &[usize]| Page::with(order, |p| p.windowed = true);
    // The next row goes in the pass of the key.
    let mut p = page(ORDERS[1]);
    p.focus("1b");
    p.rows = vec![1, 3];
    assert_eq!(p.tab(false), "3d");
    // A new row comes in the pass of the key, below and above.
    let mut p = page(ORDERS[1]);
    p.focus("1b");
    p.rows = vec![1, 9, 2, 3];
    assert_eq!(p.tab(false), "9d");
    let mut p = page(ORDERS[1]);
    p.focus("2d");
    p.rows = vec![1, 9, 2, 3];
    assert_eq!(p.tab(true), "9b");
    // A new last row, entered from outside.
    let mut p = page(ORDERS[1]);
    p.focus("after");
    p.rows = vec![1, 2, 3, 9];
    assert_eq!(p.tab(true), "9b");
    // Rows above go; the one with the focus stays.
    let mut p = page(ORDERS[1]);
    p.focus("3d");
    p.rows = vec![3];
    assert_eq!(p.tab(true), "before");
    // All rows go.
    let mut p = page(ORDERS[1]);
    p.focus("before");
    p.rows = vec![];
    assert_eq!(p.tab(false), "after");
}

#[test]
fn a_widget_goes_in_the_pass_of_the_key() {
    // On the screen d e a f c b; button a of row 2 is not drawn any more.
    for (order, from, back, to) in [
        (ORDERS[1], "2e", false, "2f"),
        (ORDERS[1], "2f", true, "2e"),
        // At the ends of the row.
        (ORDERS[2], "2b", false, "3f"),
        (&[0, 5, 1][..], "2f", true, "1b"),
    ] {
        let mut p = Page::new(order);
        p.focus(from);
        p.no_button = Some(2);
        assert_eq!(p.tab(back), to, "{order:?}");
    }
}

#[test]
fn an_area_opened_in_a_cell() {
    // On the screen d e a f c b; the area is called after a.
    let mut p = Page::with(ORDERS[1], |p| p.area = true);
    p.focus("pop1");
    assert_eq!(p.walk(false, 2), ["pop2", "2f"]);
    p.focus("pop1");
    assert_eq!(p.tab(true), "2a");
}

/// Tab from the trigger of an open popover goes into it, and from its last
/// widget to the one after the trigger on the screen.
#[test]
fn tab_enters_an_open_popover() {
    for order in [DECLARED, ORDERS[1], ORDERS[2], ORDERS[3]] {
        for letter in ["a", "e", "f"] {
            let trigger = format!("2{letter}");
            let mut p = Page::with(order, |p| p.popover = Some(letter));
            p.click(&trigger);
            p.idle(20);
            assert_eq!(p.at(), Some(&*trigger));
            let want = p.expected();
            let place = want.iter().position(|name| *name == trigger);
            let place = place.expect("on the page");
            let (prev, next) = (&want[place - 1], &want[place + 1]);
            let what = format!("{trigger} in {order:?}");
            assert_eq!(p.walk(false, 3), ["pop1", "pop2", next], "{what}");
            p.focus("pop1");
            assert_eq!(p.tab(true), trigger, "{what}");
            assert_eq!(p.tab(true), *prev, "{what}");
            // From a widget before the trigger, and past it.
            assert_eq!(p.tab(false), trigger, "{what}");
            p.focus(next);
            assert_eq!(p.tab(false), want[place + 2], "{what}");
        }
    }
}

#[test]
fn click_and_text_field() {
    let mut p = Page::new(ORDERS[1]);
    for (name, next, prev) in [("2f", "2c", "2a"), ("2c", "2b", "2f"), ("2e", "2a", "2d")] {
        for back in [false, true] {
            p.click(name);
            assert_eq!(p.at(), Some(name));
            assert_eq!(p.tab(back), if back { prev } else { next });
        }
    }
    assert_eq!(*p.text.borrow(), "abc");
    // A field that keeps Tab for itself keeps the focus.
    p.lock = true;
    p.idle(2);
    p.focus("2c");
    p.idle(1);
    assert_eq!(p.tab(false), "2c");
}

/// No idle pass between the keys, as with a held Tab key.
#[test]
fn a_key_in_every_pass() {
    for order in ORDERS {
        let mut p = Page::new(order);
        let want = p.expected();
        p.focus("before0");
        for name in &want[1..] {
            p.run(tab_key(false));
            assert_eq!(p.at(), Some(&**name));
        }
        p.focus("after0");
        for name in want[..want.len() - 1].iter().rev() {
            // egui itself moves back one pass late.
            p.run(tab_key(true));
            p.idle(1);
            assert_eq!(p.at(), Some(&**name));
        }
    }
}

/// An arrow key is egui's own search by place.
#[test]
fn arrow_keys() {
    let mut p = Page::new(&[5, 0, 1]);
    p.focus("2f");
    p.run(common::key(Key::ArrowRight));
    p.idle(1);
    assert_eq!(p.at(), Some("2a"));
    p.run(common::key(Key::ArrowDown));
    p.idle(1);
    assert_eq!(p.at(), Some("3a"));
}

#[test]
fn page_that_ends_with_the_table() {
    let mut p = Page::with(ORDERS[2], |p| p.tail = false);
    p.focus("3b");
    assert_eq!(p.walk(false, 2), ["3a", "before0"]);
    assert_eq!(p.walk(true, 2), ["3a", "3b"]);
}

#[test]
fn tab_with_a_span() {
    // Columns b and c stand together, apart, or one of them is hidden.
    let orders: [&[usize]; 5] = [
        DECLARED,
        &[3, 2, 1, 0, 5],
        &[2, 5, 1, 0],
        &[5, 1, 0],
        &[5, 2, 0],
    ];
    for order in orders {
        Page::with(order, |p| p.span = true).check_round();
    }
}

#[test]
fn tab_inside_a_windowed_body() {
    let mut p = Page::with(&[5, 0], |p| {
        p.windowed = true;
        p.foot = true;
        p.rows = (1..=50).collect();
    });
    let want = p.expected();
    p.focus("before");
    // The rows themselves are a stop too: they scroll. Its id has no name.
    assert!(p.tab(false).starts_with('?'));
    let got = p.walk(false, want.len() - 2);
    assert_eq!(got, want[2..]);
    p.focus("foot f");
    let back: Vec<_> = want[2..want.len() - 4].iter().rev().cloned().collect();
    assert_eq!(p.walk(true, back.len()), back);
}

/// The row with the focus is scrolled away: it is drawn beside the view, and
/// Tab still goes through it as it stands on the screen, and out of it.
#[test]
fn tab_in_a_row_that_is_scrolled_away() {
    let set = |p: &mut Page| (p.windowed, p.rows) = (true, (1..=2000).collect());
    for back in [false, true] {
        for start in ["1f", "3f"] {
            let mut p = Page::with(&[3, 5, 0], set); // d e f a
            p.focus(start);
            let at = p.rect("2f").center();
            let wheel = Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                source: egui::MouseWheelSource::Wheel,
                delta: vec2(0.0, -40_000.0),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
            };
            p.run(vec![Event::PointerMoved(at), wheel]);
            p.idle(60);
            assert_eq!(p.at(), Some(start), "it keeps the focus");
            assert!(p.rects.iter().all(|r| r.0 != "6f"), "it is far away");
            let row = &start[..1];
            let next = if back { "e" } else { "a" };
            assert_eq!(p.tab(back), format!("{row}{next}"));
            p.idle(60);
            // It goes on: never twice at the same place, and never lost.
            let mut seen = vec![p.at().map(str::to_owned)];
            for _ in 0..12 {
                p.tab(back);
                seen.push(p.at().map(str::to_owned));
                assert!(seen.last() != Some(&None), "{seen:?}");
                let [.., a, b] = &seen[..] else {
                    unreachable!()
                };
                assert_ne!(a, b, "{seen:?}");
            }
        }
    }
}

/// egui's order serves a table whose columns stand as declared: no pass and
/// no repaint is for the Tab order.
#[test]
fn an_unmoved_table_does_nothing_for_tab() {
    for order in [DECLARED, &[0, 2, 5]] {
        let mut p = Page::new(order);
        p.focus("2a");
        for back in [false, true] {
            p.run(tab_key(back));
            assert_eq!(p.shown.len(), 1);
            p.idle(1);
        }
        p.no_button = Some(2);
        p.idle(3);
        assert_eq!(p.at(), None);
    }
}

// ---------------------------------------------------------------------- heads

#[derive(Clone, Copy, Debug, PartialEq)]
enum Body {
    Static,
    Windowed,
    Remote,
}

const BODIES: [Body; 3] = [Body::Static, Body::Windowed, Body::Remote];

/// A table whose heads sort and filter: the first one is plain, "Status" has a
/// filter, "Amount" both buttons. Its rows have a button each.
struct Heads {
    ctx: egui::Context,
    time: f64,
    body: Body,
    view: TableView,
    align: Align,
    sort: SortState,
    active: bool,
    store: RemoteRows<u32, u32>,
    /// The rows of the list, and those the server tells of.
    rows: u32,
    checked: bool,
    text: String,
    /// The first column has a head of this kind instead of a plain one.
    first: Option<TableHead>,
    /// How many times `sort_clicked()` said so.
    sorts: usize,
    /// The widgets of the last pass.
    drawn: Vec<(&'static str, Response)>,
    /// The response of the head "Status" and of "Amount" was there.
    there: [bool; 2],
    /// The value of the open filter.
    inner: Option<u32>,
    /// How often the filter's closure ran.
    ran: usize,
    /// The left edge of the last cell of a row.
    last_cell: f32,
    passes: usize,
    out: Option<egui::FullOutput>,
}

impl Heads {
    fn new(body: Body) -> Self {
        let mut app = Self {
            ctx: context(),
            time: 1.0,
            body,
            view: TableView::new(),
            align: Align::Min,
            sort: SortState::Unsorted,
            active: false,
            store: RemoteRows::new(),
            rows: 100,
            checked: false,
            text: String::new(),
            first: None,
            sorts: 0,
            drawn: vec![],
            there: [false; 2],
            inner: None,
            ran: 0,
            last_cell: 0.0,
            passes: 0,
            out: None,
        };
        app.idle(5);
        app
    }

    fn idle(&mut self, frames: usize) {
        for _ in 0..frames {
            self.run(vec![]);
        }
    }

    fn run(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let (ctx, time) = (self.ctx.clone(), self.time);
        let (out, passes) = frame(&ctx, time, events, |ui| self.ui(ui));
        self.passes = passes;
        self.out = Some(out);
        for request in self.store.take_requests() {
            let (at, limit) = (request.offset().expect("one"), request.limit());
            let end = self.rows.min(at as u32 + limit.expect("one") as u32);
            let rows = (at as u32..end).map(|i| (i, i)).collect();
            let window = RowWindow::from_offset(u64::from(self.rows), at, rows);
            self.store.answer(request.id, window);
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        let Self {
            body,
            view,
            align,
            sort,
            active,
            store,
            rows,
            checked,
            text,
            first,
            sorts,
            there,
            inner,
            ran,
            last_cell,
            ..
        } = self;
        let drawn = RefCell::new(vec![]);
        let note = |name: &'static str, r: Response| drawn.borrow_mut().push((name, r));
        note("before", ui.add(Button::new("before")));
        let columns = columns(["id", "status", "amount"]).map(|c| c.align(*align));
        let table = Table::new().columns(columns).view(view).height(300.0);
        table.row_height(48.0).show(ui, |t| {
            t.header(|r| {
                match first.clone() {
                    Some(head) => drop(head.show(r)),
                    None => drop(r.head("Invoice")),
                }
                let status = TableHead::new("Status").show_filter(r, *active, |ui| {
                    *ran += 1;
                    note("check", ui.add(Checkbox::new(checked)));
                    note("input", ui.add(Input::new(text)));
                    7
                });
                assert!(!status.sort_clicked());
                *inner = status.inner;
                let amount = TableHead::new("Amount").sort(*sort);
                let amount = amount.show_filter(r, false, |ui| {
                    note("amount check", ui.add(Checkbox::new(checked)));
                });
                *sorts += usize::from(amount.sort_clicked());
                *there = [status.response.is_some(), amount.response.is_some()];
                if let Some(button) = amount.response {
                    note("sort", button);
                }
            });
            let mut cells = |r: &mut TableRowUi<'_>, i: u32| {
                if let Some(id) = r.cell(|ui| ui.add(Button::new("row").size(ButtonSize::Xs))) {
                    note(if i == 0 { "row 0" } else { "row" }, id.inner);
                }
                r.text("Paid");
                if let Some(amount) = r.text("$250.00") {
                    *last_cell = amount.rect.left();
                }
            };
            match body {
                Body::Static => {
                    for i in 0..3 {
                        t.row().show(|r| cells(r, i));
                    }
                }
                Body::Windowed => t.rows(*rows as usize, |row, i| {
                    row.show(|r| cells(r, i as u32));
                }),
                Body::Remote => t.remote_rows(store, |row, contents| {
                    row.show(|r| cells(r, *contents));
                }),
            }
        });
        self.drawn = drawn.into_inner();
    }

    /// The box of the widget with this name for a screen reader.
    fn named(&self, name: &str) -> Rect {
        let out = self.out.as_ref().expect("a frame");
        common::bounds_by_label(out, name).unwrap_or_else(|| panic!("no {name:?}"))
    }

    /// The nodes of the heads, from left to right.
    fn heads(&self) -> Vec<Node> {
        let out = self.out.as_ref().expect("a frame");
        let update = out.platform_output.accesskit_update.as_ref();
        let nodes = update.expect("nodes").nodes.iter();
        let mut heads: Vec<Node> = nodes
            .filter(|n| n.1.role() == Role::ColumnHeader)
            .map(|n| n.1.clone())
            .collect();
        heads.sort_by_key(Node::column_index);
        heads
    }

    fn response(&self, name: &str) -> &Response {
        let found = self.drawn.iter().find(|d| d.0 == name);
        &found.unwrap_or_else(|| panic!("{name} is not drawn")).1
    }

    fn click(&mut self, pos: Pos2) {
        self.run(common::pointer_down(pos));
        self.run(common::pointer_up(pos));
        self.idle(1);
    }

    fn open_filter(&mut self) {
        self.click(self.named("Filter Status").center());
        // Past the opening animation.
        self.idle(20);
        assert_eq!(self.inner, Some(7));
    }

    /// The name of what has the focus, of a button or of a drawn widget.
    fn focus(&self) -> String {
        let Some(id) = self.ctx.memory(|m| m.focused()) else {
            return "none".into();
        };
        if let Some(widget) = self.drawn.iter().find(|d| d.1.id == id) {
            return widget.0.into();
        }
        let out = self.out.as_ref().expect("a frame");
        let update = out.platform_output.accesskit_update.as_ref();
        let nodes = &update.expect("nodes").nodes;
        let node = nodes.iter().find(|n| n.0 == id.accesskit_id());
        // The view of the rows that scroll is a stop, and has no name.
        let name = node.and_then(|n| n.1.label());
        name.unwrap_or("view").to_owned()
    }

    fn tab(&mut self, back: bool) -> String {
        self.run(tab_key(back));
        self.idle(4);
        self.focus()
    }
}

/// One step of a mouse wheel over `at`.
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
fn sort_click_enter_space() {
    for body in BODIES {
        let mut app = Heads::new(body);
        let button = app.response("sort").rect;
        // On the release, not on the press: a drag moves the column.
        app.run(common::pointer_down(button.center()));
        assert_eq!(app.sorts, 0);
        app.run(common::pointer_up(button.center()));
        assert_eq!((app.sorts, app.focus()), (1, "sort".into()), "{body:?}");
        for (n, key) in [(2, Key::Enter), (3, Key::Space)] {
            app.run(common::key(key));
            app.idle(1);
            assert_eq!(app.sorts, n, "{body:?} {key:?}");
        }
        app.idle(3);
        assert_eq!(app.sorts, 3);
    }
}

/// A finger that goes down gives no focus and sorts nothing: a tap does both.
#[test]
fn sort_by_touch() {
    for backend in [common::Backend::Winit, common::Backend::Web] {
        let mut app = Heads::new(Body::Static);
        let pos = app.response("sort").rect.center();
        app.run(backend.touch_down(pos));
        app.idle(1);
        assert_eq!((app.sorts, app.focus()), (0, "none".into()));
        app.run(backend.touch_up(pos));
        app.idle(1);
        assert_eq!((app.sorts, app.focus()), (1, "sort".into()));
    }
}

/// A head that cannot sort says so also when its text, which can be selected,
/// is clicked.
#[test]
fn a_plain_head_never_sorts() {
    let ctx = context();
    let mut clicked = 0;
    let mut rect = Rect::NOTHING;
    let mut show = |time: f64, events: Vec<Event>| {
        frame(&ctx, time, events, |ui| {
            Table::new().columns([Column::auto()]).show(ui, |t| {
                t.header(|r| {
                    let head = TableHead::new("Invoice").show(r);
                    assert!(head.inner.is_none());
                    assert!(!head.sort_clicked());
                    let text = head.response.expect("shown");
                    clicked += usize::from(text.clicked());
                    rect = text.rect;
                });
            });
        });
        rect
    };
    show(1.0, vec![]);
    let pos = show(1.1, vec![]).center();
    show(1.2, common::pointer_down(pos));
    show(1.3, common::pointer_up(pos));
    assert_eq!(clicked, 1);
}

#[test]
fn hidden_head_reports_nothing() {
    for body in BODIES {
        let mut app = Heads::new(body);
        app.open_filter();
        let button = app.response("sort").rect.center();
        app.view.set_hidden("status", true);
        app.view.set_hidden("amount", true);
        app.idle(1);
        app.ran = 0;
        app.click(button);
        app.idle(2);
        assert_eq!(app.there, [false; 2], "{body:?}");
        assert_eq!((app.sorts, app.inner, app.ran), (0, None, 0), "{body:?}");
        // The filter closed with its column.
        app.view.set_hidden("status", false);
        app.idle(3);
        assert_eq!((app.there, app.inner), ([true, false], None), "{body:?}");
    }
}

/// The header cell keeps the plain text as its name and has the direction.
#[test]
fn sort_direction_for_screen_readers() {
    use egui::accesskit::SortDirection;
    let mut app = Heads::new(Body::Static);
    for (sort, heard_as) in [
        (SortState::Unsorted, None),
        (SortState::Ascending, Some(SortDirection::Ascending)),
        (SortState::Descending, Some(SortDirection::Descending)),
    ] {
        app.sort = sort;
        app.active = !app.active;
        app.idle(1);
        let heads = app.heads();
        let directions: Vec<_> = heads.iter().map(Node::sort_direction).collect();
        assert_eq!(directions, [None, None, heard_as]);
        let update = app
            .out
            .as_ref()
            .expect("a frame")
            .platform_output
            .accesskit_update
            .as_ref();
        let nodes = &update.expect("nodes").nodes;
        let names: Vec<_> = heads
            .iter()
            .map(|head| {
                let [name] = head.labelled_by() else {
                    panic!("one name: {:?}", head.labelled_by());
                };
                let node = &nodes.iter().find(|n| n.0 == *name).expect("a node").1;
                // A text has its words as its value.
                node.label().or(node.value()).expect("a name").to_owned()
            })
            .collect();
        assert_eq!(names, ["Invoice", "Status", "Amount"]);
    }
}

#[test]
fn filter_opens_and_closes() {
    for body in BODIES {
        let mut app = Heads::new(body);
        assert_eq!((app.inner, app.ran), (None, 0));
        app.open_filter();
        assert_eq!(app.focus(), "Filter Status");
        // Escape closes it, wherever the focus is.
        for inside in [false, true] {
            if inside {
                app.run(common::key(Key::Enter));
                app.idle(20);
                assert_eq!(app.inner, Some(7));
                app.response("input").request_focus();
                app.idle(2);
                assert_eq!(app.focus(), "input");
            }
            app.run(common::key(Key::Escape));
            app.idle(2);
            assert_eq!((app.inner, app.focus()), (None, "Filter Status".into()));
        }
        // A click outside closes it and leaves the focus to what it hit.
        app.open_filter();
        app.click(app.response("before").rect.center());
        app.idle(2);
        assert_eq!((app.inner, app.focus()), (None, "before".into()));
        // So does another click on the button.
        app.open_filter();
        app.click(app.named("Filter Status").center());
        assert_eq!(app.inner, None, "{body:?}");
        // The other filter takes its place.
        app.open_filter();
        app.click(app.named("Filter Amount").center());
        app.idle(2);
        assert_eq!(app.inner, None, "{body:?}");
        app.response("amount check");
    }
}

/// A press that hits nothing leaves the focus nowhere: the filter's button gets
/// it one pass later, also where the press came with Escape.
#[test]
fn filter_button_gets_the_focus_back_after_a_press() {
    use common::{pointer_down, pointer_up, Backend};
    let ground = egui::pos2(700.0, 700.0);
    let escape = || common::key(Key::Escape);
    // The frames of each way to close it; the last one is that of the release.
    let ways = |at: Pos2| -> Vec<(&str, Vec<Vec<Event>>)> {
        let [winit, web] = [Backend::Winit, Backend::Web];
        vec![
            ("click", vec![pointer_down(at), pointer_up(at)]),
            ("click in one frame", vec![common::click(at)]),
            ("tap", vec![winit.touch_down(at), winit.touch_up(at)]),
            ("tap on the web", vec![web.touch_down(at), web.touch_up(at)]),
            (
                "Escape and click",
                vec![[escape(), common::click(at)].concat()],
            ),
            (
                "Escape and press",
                vec![
                    [escape(), pointer_down(at)].concat(),
                    vec![],
                    pointer_up(at),
                ],
            ),
            (
                "Escape under a press",
                vec![pointer_down(at), escape(), vec![], pointer_up(at)],
            ),
        ]
    };
    for inside in [false, true] {
        for on_control in [false, true] {
            for way in 0..ways(ground).len() {
                let mut app = Heads::new(Body::Static);
                app.open_filter();
                if inside {
                    app.click(app.response("input").rect.center());
                    app.idle(2);
                    assert_eq!(app.focus(), "input");
                }
                let at = if on_control {
                    app.response("before").rect.center()
                } else {
                    ground
                };
                let (name, frames) = ways(at).swap_remove(way);
                // egui takes the focus from the pressed control on Escape.
                let focus = if on_control && name != "Escape under a press" {
                    "before"
                } else {
                    "Filter Status"
                };
                for events in frames {
                    app.run(events);
                }
                let out = app.out.as_ref().expect("a frame");
                let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
                assert!(delay.is_zero(), "{name}: another pass is due");
                if !name.contains("press") {
                    assert_ne!(app.focus(), "Filter Status", "{name}: one pass later");
                }
                app.idle(1);
                let what = format!("{name}, from inside {inside}, on {focus}");
                assert_eq!((app.inner, app.focus()), (None, focus.into()), "{what}");
                app.idle(3);
                assert_eq!(app.focus(), focus, "{what}, later");
            }
        }
    }
}

/// A control in the filter closes it: it had the focus and is gone.
#[test]
fn a_filter_that_closes_itself_gives_the_focus_back() {
    let ctx = context();
    let mut time = 1.0;
    let mut run = |events: Vec<Event>| {
        time += 1.0 / 60.0;
        let (out, _) = frame(&ctx, time, events, |ui| {
            Table::new().columns([Column::auto()]).show(ui, |t| {
                t.header(|r| {
                    TableHead::new("Head").show_filter(r, false, |ui| {
                        if ui.add(Button::new("Apply")).clicked() {
                            ui.close();
                        }
                    });
                });
            });
        });
        let at = |name: &str| common::bounds_by_label(&out, name).map(|r| r.center());
        (at("Filter Head"), at("Apply"), ctx.memory(|m| m.focused()))
    };
    run(vec![]);
    let button = run(vec![]).0.expect("a button");
    run(common::click(button));
    let trigger = run(vec![]).2.expect("the button has the focus");
    let apply = run(vec![]).1.expect("open");
    run(common::click(apply));
    let one_later = run(vec![]);
    assert_eq!((one_later.1, one_later.2), (None, Some(trigger)));
}

/// The page stays where it is when the filter's button gets the focus back.
#[test]
fn focus_back_to_a_filter_does_not_scroll() {
    for by_click in [false, true] {
        let ctx = context();
        let (mut time, mut offset, mut open) = (1.0, 0.0, false);
        let mut run = |events: Vec<Event>| {
            time += 1.0 / 60.0;
            let (out, _) = frame(&ctx, time, events, |ui| {
                let area = ScrollArea::vertical().max_height(300.0);
                let shown = area.show(ui, |ui| {
                    ui.add_space(50.0);
                    Table::new().columns([Column::auto()]).show(ui, |t| {
                        t.header(|r| {
                            let head = TableHead::new("Head").show_filter(r, false, |_| ());
                            open = head.inner.is_some();
                        });
                    });
                    ui.add_space(1000.0);
                });
                offset = shown.state.clamped_offset().y;
            });
            let focus = ctx.memory(|m| m.focused());
            (
                common::bounds_by_label(&out, "Filter Head"),
                offset,
                open,
                focus,
            )
        };
        run(vec![]);
        let button = run(vec![]).0.expect("a button");
        run(common::click(button.center()));
        let mut seen = run(vec![]);
        let focus = seen.3;
        assert!(seen.2 && focus.is_some());
        // Wholly out of view it would close.
        let by = button.center().y;
        run(wheel(egui::pos2(600.0, 200.0), vec2(0.0, -by)));
        for _ in 0..30 {
            seen = run(vec![]);
        }
        assert!(seen.2, "still open");
        let scrolled = seen.1;
        let place = seen.0.expect("a button");
        assert!(place.top() < 0.0 && place.bottom() > 0.0, "partly: {place}");
        run(if by_click {
            common::click(egui::pos2(700.0, 700.0))
        } else {
            common::key(Key::Escape)
        });
        for _ in 0..30 {
            seen = run(vec![]);
        }
        assert_eq!((seen.1, seen.2, seen.3), (scrolled, false, focus));
    }
}

/// A screen reader hears whether the filter is active.
#[test]
fn an_active_filter_for_screen_readers() {
    let mut app = Heads::new(Body::Static);
    for active in [false, true] {
        app.active = active;
        app.idle(1);
        let out = app.out.as_ref().expect("a frame");
        let update = out.platform_output.accesskit_update.as_ref();
        let nodes = &update.expect("nodes").nodes;
        let toggled = |name: &str| {
            let node = nodes.iter().find(|n| n.1.label() == Some(name));
            node.expect("a node").1.toggled()
        };
        assert_eq!(toggled("Filter Status"), Some(active.into()));
        assert_eq!(toggled("Filter Amount"), Some(false.into()));
        assert_eq!(toggled("Amount"), None);
    }
}

/// A button that opens a popup does not move down under a press.
#[test]
fn a_pressed_filter_button_stays() {
    let mut app = Heads::new(Body::Static);
    app.active = true;
    app.idle(1);
    let button = app.named("Filter Status");
    let shown = |app: &Heads| {
        let fills = common::box_fills(app.out.as_ref().expect("a frame"));
        let near = |r: &Rect| (r.size() - button.size()).length() < 0.1;
        let mut fills = fills.into_iter().filter(|f| near(&f.0));
        fills.next().expect("its fill").0
    };
    let still = shown(&app);
    app.run(common::pointer_down(button.center()));
    app.idle(20);
    assert_eq!(shown(&app), still);
}

/// A finger that goes down on a head scrolls the table and sorts nothing.
#[test]
fn a_pan_from_a_head_does_not_sort() {
    for by in [common::Backend::Winit, common::Backend::Web] {
        let ctx = context();
        let (mut time, mut sorts) = (1.0, 0);
        let mut run = |events: Vec<Event>| {
            time += 1.0 / 60.0;
            let mut rect = Rect::NOTHING;
            frame(&ctx, time, events, |ui| {
                ui.set_max_width(200.0);
                let columns = [Column::auto(), Column::exact(600.0)];
                Table::new().columns(columns).show(ui, |t| {
                    t.header(|r| {
                        let head = TableHead::new("Head").sort(SortState::Unsorted).show(r);
                        sorts += usize::from(head.sort_clicked());
                        rect = head.response.expect("shown").rect;
                        r.head("Wide");
                    });
                });
            });
            (rect.left(), rect.center(), sorts)
        };
        let ground = egui::pos2(700.0, 700.0);
        // egui scrolls by touch from the second one on.
        run(by.touch_down(ground));
        run(by.touch_up(ground));
        let (left, at, _) = run(vec![]);
        run(by.touch_down(at));
        for step in 1..=4 {
            run(by.touch_move(at - vec2(10.0 * step as f32, 0.0)));
        }
        run(by.touch_up(at - vec2(40.0, 0.0)));
        let (now, _, sorts) = run(vec![]);
        assert!(now < left - 30.0, "{by:?}: {left} to {now}");
        assert_eq!((sorts, ctx.memory(|m| m.focused())), (0, None), "{by:?}");
    }
}

/// A finger that moves up on a table that scrolls sideways scrolls the page.
#[test]
fn a_pan_up_on_a_wide_table_scrolls_the_page() {
    for from_head in [false, true] {
        let ctx = context();
        let by = common::Backend::Winit;
        let (mut time, mut sorts) = (1.0, 0);
        let mut run = |events: Vec<Event>| {
            time += 1.0 / 60.0;
            let mut at = [Pos2::ZERO; 2];
            frame(&ctx, time, events, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.set_max_width(200.0);
                    let columns = [Column::auto(), Column::exact(600.0)];
                    Table::new().columns(columns).show(ui, |t| {
                        t.header(|r| {
                            let head = TableHead::new("Head").sort(SortState::Unsorted).show(r);
                            sorts += usize::from(head.sort_clicked());
                            at[1] = head.response.expect("shown").rect.center();
                            r.head("Wide");
                        });
                        t.row().show(|r| {
                            at[0] = r.text("a").expect("shown").rect.center();
                            r.text("b");
                        });
                    });
                    ui.allocate_space(vec2(10.0, 2000.0));
                });
            });
            (at[usize::from(from_head)], sorts)
        };
        let ground = egui::pos2(700.0, 700.0);
        run(by.touch_down(ground));
        run(by.touch_up(ground));
        let from = run(vec![]).0;
        run(by.touch_down(from));
        for step in 1..=4 {
            run(by.touch_move(from - vec2(0.0, 15.0 * step as f32)));
        }
        for _ in 0..30 {
            run(vec![]);
        }
        run(by.touch_up(from - vec2(0.0, 60.0)));
        run(vec![]);
        let (now, sorts) = run(vec![]);
        assert!(
            (from.y - now.y - 60.0).abs() < 1.0,
            "{from_head}: {from} {now}"
        );
        assert_eq!(sorts, 0);
    }
}

/// Where a style asks for no height of a head, its buttons make the row's.
#[test]
fn a_filter_button_holds_the_row() {
    let ctx = context();
    let theme = Theme::new(Style::nova(), Palette::light(), Palette::dark(), 10.0);
    let theme = common::restyled(theme, |s| s.table_head.height = Default::default());
    theme.apply(&ctx);
    let mut rows = vec![];
    for time in [1.0, 1.1, 1.2] {
        let (out, _) = frame(&ctx, time, vec![], |ui| {
            Table::new().columns([Column::auto()]).show(ui, |t| {
                t.header(|r| drop(TableHead::new("Head").show_filter(r, false, |_| ())));
            });
        });
        let button = common::bounds_by_label(&out, "Filter Head").expect("a button");
        let update = out.platform_output.accesskit_update.as_ref();
        let nodes = &update.expect("nodes").nodes;
        let head = nodes.iter().find(|n| n.1.role() == Role::ColumnHeader);
        let bounds = head.expect("a head").1.bounds().expect("its box");
        rows.push((bounds, button));
    }
    let (cell, button) = rows[2];
    assert!(cell.y0 as f32 <= button.top() && button.bottom() <= cell.y1 as f32);
}

/// In an exact column too narrow for its head the text is cut; the buttons stay
/// in the cell, where the pointer reaches all of them.
#[test]
fn a_narrow_head_keeps_its_buttons() {
    let long = "A long name of a column";
    for align in [Align::Min, Align::Center, Align::Max] {
        for (sorts, filters, widths) in [
            (true, true, [74.0, 90.0, 120.0]),
            (true, false, [38.0, 60.0, 120.0]),
            (false, true, [48.0, 60.0, 120.0]),
        ] {
            for width in widths {
                let what = format!("{align:?}, sort {sorts}, filter {filters}, {width}");
                let ctx = context();
                let mut time = 1.0;
                let mut run = |events: Vec<Event>| {
                    time += 1.0 / 60.0;
                    let mut head = None;
                    let (out, _) = frame(&ctx, time, events, |ui| {
                        let column = || Column::exact(width).align(align);
                        Table::new().columns([column(), column()]).show(ui, |t| {
                            t.header(|r| {
                                head = Some(match (sorts, filters) {
                                    (true, false) => {
                                        let shown = TableHead::new(long).sort(SortState::Unsorted);
                                        (shown.show(r).sort_clicked(), false)
                                    }
                                    (sort, _) => {
                                        let mut shown = TableHead::new(long);
                                        if sort {
                                            shown = shown.sort(SortState::Unsorted);
                                        }
                                        let shown = shown.show_filter(r, false, |_| ());
                                        (shown.sort_clicked(), shown.inner.is_some())
                                    }
                                });
                                TableHead::new(long).sort(SortState::Unsorted).show_filter(
                                    r,
                                    false,
                                    |_| (),
                                );
                            });
                        });
                    });
                    (out, head.expect("shown"))
                };
                run(vec![]);
                let (out, _) = run(vec![]);
                let update = out.platform_output.accesskit_update.as_ref();
                let nodes = &update.expect("nodes").nodes;
                let bounds = |n: &Node| {
                    let b = n.bounds().expect("a box");
                    let min = egui::pos2(b.x0 as f32, b.y0 as f32);
                    Rect::from_min_max(min, egui::pos2(b.x1 as f32, b.y1 as f32))
                };
                let head = nodes.iter().find(|n| n.1.role() == Role::ColumnHeader);
                let cell = bounds(&head.expect("a head").1);
                assert!((cell.width() - width).abs() < 0.1, "{what}");
                // The first of each name is that of the first column.
                let named = |name: &str| {
                    let by = |n: &&(NodeId, Node)| {
                        n.1.label() == Some(name) || n.1.value() == Some(name)
                    };
                    let found = nodes.iter().filter(by).map(|n| bounds(&n.1));
                    let first = found.min_by(|a, b| a.left().total_cmp(&b.left()));
                    first.unwrap_or_else(|| panic!("no {name:?}: {what}"))
                };
                let text = named(long);
                let texts = common::text_shapes(&out);
                assert!(texts.iter().all(|t| t.galley.elided), "{what}");
                let mut hits = vec![];
                if sorts {
                    hits.push((text, (true, false)));
                }
                if filters {
                    let button = named(&format!("Filter {long}"));
                    assert!(!sorts || text.right() <= button.left(), "{what}");
                    // Nor does the text show under the button.
                    let texts = out.shapes.iter().filter(|s| match &s.shape {
                        egui::Shape::Text(t) => t.pos.x < cell.right(),
                        _ => false,
                    });
                    let rights = texts.map(|s| {
                        s.clip_rect
                            .right()
                            .min(s.shape.visual_bounding_rect().right())
                    });
                    let right = rights.fold(0.0, f32::max);
                    assert!(right <= button.left(), "{what}: {right} {button:?}");
                    hits.push((button, (false, true)));
                }
                for (button, expected) in hits {
                    assert!(
                        cell.left() <= button.left() && button.right() <= cell.right(),
                        "{what}: {button:?} in {cell:?}"
                    );
                    let inner = button.shrink(1.0);
                    for at in [inner.left_center(), inner.center(), inner.right_center()] {
                        run(common::pointer_down(at));
                        let (_, hit) = run(common::pointer_up(at));
                        assert_eq!(hit, expected, "{what}: {at:?} on {button:?}");
                        run(common::key(Key::Escape));
                        run(vec![]);
                        run(vec![]);
                    }
                }
            }
        }
    }
}

#[test]
fn filter_controls_work() {
    let mut app = Heads::new(Body::Remote);
    app.open_filter();
    app.click(app.response("check").rect.center());
    assert!(app.checked && app.inner.is_some());
    app.click(app.response("input").rect.center());
    app.run(vec![Event::Text("paid".into())]);
    assert_eq!(app.text, "paid");
    app.idle(2);
    assert_eq!((app.inner, app.focus()), (Some(7), "input".into()));
}

#[test]
fn closed_filter_does_not_repaint() {
    for body in BODIES {
        let mut app = Heads::new(body);
        let rests = |app: &mut Heads| {
            app.ran = 0;
            app.idle(60);
            app.idle(1);
            let out = app.out.as_ref().expect("a frame");
            let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            assert_eq!(app.passes, 1);
            delay > std::time::Duration::from_secs(1) && app.ran == 0
        };
        assert!(rests(&mut app), "{body:?}");
        app.open_filter();
        app.run(common::key(Key::Escape));
        assert!(rests(&mut app), "after it was open, {body:?}");
    }
}

/// The rows scroll and the list gets rows: the filter stays where it is.
#[test]
fn open_filter_stays_over_moving_rows() {
    for body in [Body::Windowed, Body::Remote] {
        let mut app = Heads::new(body);
        app.open_filter();
        let at = app.response("input").rect;
        let row = app.response("row 0").rect;
        app.run(wheel(row.center(), vec2(0.0, -400.0)));
        app.idle(30);
        assert!(app.drawn.iter().all(|d| d.0 != "row 0"), "it scrolled");
        assert_eq!((app.inner, app.response("input").rect), (Some(7), at));
        app.rows = 200;
        app.store.reset();
        app.idle(10);
        // A new list begins at its first row.
        let first = app.drawn.iter().any(|d| d.0 == "row 0");
        assert_eq!(first, body == Body::Remote);
        assert_eq!((app.inner, app.response("input").rect), (Some(7), at));
    }
}

/// Neither the sort state nor the filter moves a column, and nothing is
/// measured for them.
#[test]
fn heads_keep_the_columns_still() {
    for body in BODIES {
        for align in [Align::Min, Align::Center, Align::Max] {
            let mut app = Heads::new(body);
            app.align = align;
            app.idle(4);
            let place = |app: &Heads| (app.last_cell, app.response("sort").rect, app.passes);
            let still = place(&app);
            assert_eq!(still.2, 1);
            for sort in [
                SortState::Ascending,
                SortState::Descending,
                SortState::Unsorted,
            ] {
                app.sort = sort;
                app.active = !app.active;
                app.run(vec![]);
                assert_eq!(place(&app), still, "{body:?} {align:?} {sort:?}");
                app.run(vec![]);
                assert_eq!(place(&app), still, "{body:?} {align:?} {sort:?}");
            }
            app.open_filter();
            assert_eq!(place(&app), still, "{body:?} {align:?}, open");
        }
    }
}

/// Tab goes from the filter's button into the open filter, and on from there to
/// the next widget on the screen; back the same way.
#[test]
fn tab_through_the_filter() {
    for body in BODIES {
        let rows = if body == Body::Static {
            "row 0"
        } else {
            "view"
        };
        for (order, next) in [
            (["id", "status", "amount"], "sort"),
            (["amount", "id", "status"], rows),
        ] {
            let mut app = Heads::new(body);
            app.view.set_order(order);
            app.idle(5);
            let what = format!("{body:?} {order:?}");
            app.open_filter();
            assert_eq!(app.tab(false), "check", "{what}");
            assert_eq!(app.tab(false), "input", "{what}");
            assert_eq!(app.tab(false), next, "{what}");
            // That closed it.
            app.open_filter();
            app.response("check").request_focus();
            app.idle(1);
            assert_eq!(app.tab(true), "Filter Status", "{what}");
            let before = if next == "sort" {
                "before"
            } else {
                "Filter Amount"
            };
            assert_eq!(app.tab(true), before, "{what}");
            // Closed, the button is a stop as any other.
            app.response("sort").request_focus();
            app.idle(1);
            assert_eq!(app.tab(false), "Filter Amount", "{what}");
            let after = if next == "sort" {
                rows
            } else {
                "Filter Status"
            };
            assert_eq!(app.tab(false), after, "{what}");
        }
    }
}

/// The text and the header row stand as in a table of plain heads: with
/// `TableHead`, and at the start of the column also with a sort or a filter
/// button.
#[test]
fn heads_stand_as_plain_ones() {
    // The text "Head"'s place, the head's height and the cell's left edge.
    let measure = |theme: &Theme, align: Align, kind: usize| {
        let ctx = egui::Context::default();
        theme.apply(&ctx);
        ctx.set_theme(egui::Theme::Light);
        let mut row = Rect::NOTHING;
        let mut cell = 0.0;
        let mut out = None;
        for time in [1.0, 2.0, 3.0] {
            let (shown, _) = frame(&ctx, time, vec![], |ui| {
                let columns = [Column::auto(), Column::auto()].map(|c| c.align(align));
                Table::new().columns(columns).show(ui, |t| {
                    row = t
                        .header(|r| {
                            r.head("Other");
                            let head = TableHead::new("Head");
                            match kind {
                                0 => drop(r.head("Head")),
                                1 => drop(head.show(r)),
                                2 => drop(head.sort(SortState::Ascending).show(r)),
                                3 => drop(head.show_filter(r, true, |_| ())),
                                _ => drop(head.sort(SortState::Unsorted).show_filter(
                                    r,
                                    false,
                                    |_| (),
                                )),
                            }
                        })
                        .response
                        .rect;
                    t.row().show(|r| {
                        r.text("Other");
                        // Wide enough that no head widens its column.
                        let wide = r.text("A cell that is much wider than any head");
                        cell = wide.expect("shown").rect.left();
                    });
                });
            });
            out = Some(shown);
        }
        let texts = common::text_shapes(&out.expect("a frame"));
        let head = texts.iter().find(|t| t.galley.text() == "Head");
        let head = head.expect("painted");
        (head.pos, head.galley.size(), row, cell)
    };
    let light = common::snapshot_themes()
        .into_iter()
        .filter(|t| t.2 == egui::Theme::Light);
    for (name, theme, _) in light {
        for align in [Align::Min, Align::Center, Align::Max] {
            let plain = measure(&theme, align, 0);
            assert_eq!(measure(&theme, align, 1), plain, "{name} {align:?}");
            for kind in 2..5 {
                let what = format!("{name} {align:?} {kind}");
                let head = measure(&theme, align, kind);
                assert_eq!((head.2, head.3), (plain.2, plain.3), "{what}");
                assert_eq!(head.1, plain.1, "{what}");
                assert!(
                    (head.0.y - plain.0.y).abs() < 0.04,
                    "{what}: {head:?} {plain:?}"
                );
                if align == Align::Min {
                    assert!(
                        (head.0.x - plain.0.x).abs() < 0.04,
                        "{what}: {head:?} {plain:?}"
                    );
                }
            }
        }
    }
}

/// At the right the head ends where its cells end: its last icon in line with
/// their text, its button within the cell.
#[test]
fn right_aligned_head() {
    let mut app = Heads::new(Body::Static);
    app.align = Align::Max;
    app.first = Some(TableHead::new("Invoice").sort(SortState::Descending));
    app.idle(4);
    let heads = app.heads();
    let right = |n: usize| heads[n].bounds().expect("a cell").x1 as f32;
    // `px-2` of the head, and the ring of 3 points around a focused button.
    let sort = app.named("Invoice");
    let near = |a: f32, b: f32| (a - b).abs() < 0.05;
    assert!(near(right(0) - sort.right(), 3.0), "{sort:?}");
    let (sort, filter) = (app.named("Amount"), app.named("Filter Amount"));
    assert!(near(right(2) - filter.right(), 3.0), "{filter:?}");
    assert!(sort.right() < filter.left());
    // The head begins after the column's left edge, and both work.
    assert!(sort.left() >= heads[2].bounds().expect("a cell").x0 as f32);
    app.click(sort.center());
    assert_eq!(app.sorts, 1);
}

/// The room of a column comes from the whole head: its text, its icon and the
/// filter's button.
#[test]
fn a_head_widens_its_column() {
    let ctx = context();
    let mut widths = [0.0; 4];
    for time in [1.0, 2.0] {
        let (_, passes) = frame(&ctx, time, vec![], |ui| {
            ui.set_max_width(10.0);
            let columns = [(); 4].map(|()| Column::auto());
            Table::new().columns(columns).show(ui, |t| {
                t.header(|r| {
                    let head = || TableHead::new("Head");
                    head().show(r);
                    head().sort(SortState::Unsorted).show(r);
                    head().show_filter(r, false, |_| ());
                    head()
                        .sort(SortState::Unsorted)
                        .show_filter(r, false, |_| ());
                });
                t.row().show(|r| {
                    for width in &mut widths {
                        let cell = r.cell(|_| ()).expect("shown");
                        *width = cell.response.rect.width();
                    }
                });
            });
        });
        // Text and icons are known before they are drawn.
        assert_eq!(passes, if time == 1.0 { 2 } else { 1 });
    }
    let [plain, sort, filter, both] = widths;
    assert!(plain + 15.0 < sort && plain + 15.0 < filter, "{widths:?}");
    assert!(sort + 15.0 < both && filter + 15.0 < both, "{widths:?}");
}

// ------------------------------------------------- columns menu and dragging

/// A columns menu over a table with a head of each kind: A is plain, B sorts, C
/// sorts and filters, D is plain.
struct Movable {
    ctx: egui::Context,
    time: f64,
    /// The names of the columns as they are declared. With none there is no
    /// table, only the menu.
    names: String,
    columns: Vec<Column>,
    view: TableView,
    /// The table does not get the view.
    plain: bool,
    window: Vec2,
    /// The room of the table.
    width: f32,
    /// Menu and table are in a dialog, which is open or not.
    dialog: Option<bool>,
    /// They are on a page that scrolls.
    page: bool,
    sorts: usize,
    /// How many times the menu said that the view changed.
    changes: usize,
    /// How many times the table did.
    drops: usize,
    /// The menu's button.
    menu: Option<Response>,
    /// The boxes of the cells of the body, by the declared column, in each pass
    /// of the last frame.
    passes: Vec<[Option<Rect>; 4]>,
    out: egui::FullOutput,
}

impl Movable {
    fn new(set: impl FnOnce(&mut Self)) -> Self {
        let mut app = Self {
            ctx: context(),
            time: 1.0,
            names: String::new(),
            columns: vec![],
            view: TableView::new(),
            plain: false,
            window: WINDOW,
            width: 800.0,
            dialog: None,
            page: false,
            sorts: 0,
            changes: 0,
            drops: 0,
            menu: None,
            passes: vec![],
            out: egui::FullOutput::default(),
        };
        app.declare("ABCD");
        set(&mut app);
        app.idle(5);
        app
    }

    /// Only the menu, in a `window`, for columns of these names. Each can be
    /// hidden or not.
    fn menu(window: Vec2, names: &[(&str, bool)]) -> Self {
        Self::new(|app| {
            app.window = window;
            app.names.clear();
            let column = |&(name, hideable): &(&str, bool)| {
                let id = name.to_lowercase();
                Column::auto().id(id).name(name).hideable(hideable)
            };
            app.columns = names.iter().map(column).collect();
        })
    }

    /// The app declares these columns from now on.
    fn declare(&mut self, names: &str) {
        self.names = names.to_owned();
        let column = |name: char| {
            let id = name.to_lowercase().to_string();
            Column::auto().id(id).name(name)
        };
        self.columns = names.chars().map(column).collect();
    }

    fn run(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        self.passes.clear();
        let Self {
            names,
            columns,
            view,
            plain,
            width,
            dialog,
            page,
            sorts,
            changes,
            drops,
            menu,
            passes,
            ..
        } = self;
        let mut add = |ui: &mut Ui| {
            let button = ui.add(TableColumnsMenu::new("Columns", columns, view));
            *changes += usize::from(button.changed());
            *menu = Some(button);
            if names.is_empty() {
                return;
            }
            let mut cells = [None; 4];
            ui.scope(|ui| {
                ui.set_max_width(*width);
                let mut table = Table::new().columns(columns.clone());
                if !*plain {
                    table = table.view(view);
                }
                let shown = table.show(ui, |t| {
                    t.header(|r| {
                        for name in names.chars() {
                            let head = TableHead::new(name);
                            let sorted = match name {
                                'B' => head.sort(SortState::Unsorted).show(r).sort_clicked(),
                                'C' => {
                                    let head = head.sort(SortState::Unsorted);
                                    let head = head.show_filter(r, false, |ui| ui.label("filter"));
                                    head.sort_clicked()
                                }
                                _ => head.show(r).sort_clicked(),
                            };
                            *sorts += usize::from(sorted);
                        }
                    });
                    t.row().show(|r| {
                        for name in names.chars() {
                            let c = "ABCDE".find(name).expect("a column");
                            let size = vec2(30.0 * (c + 1) as f32, 10.0);
                            let cell = r.cell(|ui| {
                                let cell = ui.allocate_response(size, Sense::click());
                                let name = format!("cell {name}");
                                let info =
                                    || egui::WidgetInfo::labeled(egui::Role::Button, true, &name);
                                cell.widget_info(info);
                            });
                            if let Some(seen) = cells.get_mut(c) {
                                *seen = cell.map(|cell| cell.response.rect);
                            }
                        }
                    });
                });
                *drops += usize::from(shown.response.changed());
            });
            passes.push(cells);
        };
        let out = frame_in(&self.ctx, self.window, self.time, events, |ui| {
            if let Some(open) = dialog {
                let dialog = Dialog::new("dialog", "Dialog").width(850.0);
                dialog.show(ui.ctx(), open, &mut add);
            } else if *page {
                ScrollArea::vertical().show(ui, |ui| {
                    add(ui);
                    ui.allocate_space(vec2(10.0, 2000.0));
                });
            } else {
                add(ui);
            }
        });
        self.out = out.0;
    }

    /// The box of the open menu.
    fn panel(&self) -> Rect {
        let button = self.menu.as_ref().expect("a menu");
        let popup = egui::Popup::default_response_id(button);
        let panel = self.ctx.memory(|m| m.area_rect(popup));
        panel.expect("the menu is open")
    }

    fn idle(&mut self, frames: usize) {
        for _ in 0..frames {
            self.run(vec![]);
        }
    }

    fn cells(&self) -> [Option<Rect>; 4] {
        *self.passes.last().expect("a pass")
    }

    fn cell(&self, name: char) -> Rect {
        let c = "ABCD".find(name).expect("a column");
        self.cells()[c].expect("shown")
    }

    /// The columns as they stand in this pass, from left to right.
    fn order_of(cells: &[Option<Rect>; 4]) -> String {
        let shown = cells.iter().zip("ABCD".chars());
        let mut shown: Vec<_> = shown
            .filter_map(|(r, c)| Some((r.as_ref()?.left(), c)))
            .collect();
        shown.sort_by(|a, b| a.0.total_cmp(&b.0));
        shown.iter().map(|s| s.1).collect()
    }

    fn order(&self) -> String {
        Self::order_of(&self.cells())
    }

    /// The place on the head of a column, left of its middle.
    fn head(&self, name: char) -> Pos2 {
        let cell = self.cell(name);
        egui::pos2(cell.left() + 14.0, cell.top() - 20.0)
    }

    fn node(&self, name: &str) -> Option<Node> {
        let update = self.out.platform_output.accesskit_update.as_ref();
        let nodes = &update.expect("nodes").nodes;
        // A head can have the name of the column's checkbox.
        let role = if name.len() == 1 {
            Role::CheckBox
        } else {
            Role::Button
        };
        let mut found = nodes.iter().map(|n| &n.1);
        let node = found.find(|n| n.role() == role && self.name(n) == name);
        node.cloned()
    }

    /// The name of a node, which can be that of its label.
    fn name(&self, node: &Node) -> String {
        let update = self.out.platform_output.accesskit_update.as_ref();
        let nodes = &update.expect("nodes").nodes;
        let label = node.labelled_by().first();
        let label = label.and_then(|id| nodes.iter().find(|n| n.0 == *id));
        let name = label.and_then(|n| n.1.label().or(n.1.value()));
        node.label().or(name).unwrap_or_default().to_owned()
    }

    /// The box of a checkbox or a button.
    fn place(&self, name: &str) -> Rect {
        let bounds = self.node(name).and_then(|n| n.bounds());
        let b = bounds.unwrap_or_else(|| panic!("no {name:?}"));
        Rect::from_min_max(
            egui::pos2(b.x0 as f32, b.y0 as f32),
            egui::pos2(b.x1 as f32, b.y1 as f32),
        )
    }

    fn click(&mut self, name: &str) {
        let at = self.place(name).center();
        self.run(common::pointer_down(at));
        self.run(common::pointer_up(at));
        self.idle(2);
    }

    fn open(&mut self) {
        self.click("Columns");
        self.idle(20);
    }

    fn is_open(&self) -> bool {
        egui::Popup::is_any_open(&self.ctx)
    }

    /// The name of what has the focus.
    fn focus(&self) -> String {
        let id = self.ctx.memory(|m| m.focused());
        let update = self.out.platform_output.accesskit_update.as_ref();
        let nodes = &update.expect("nodes").nodes;
        let node = id.and_then(|id| nodes.iter().find(|n| n.0 == id.accesskit_id()));
        node.map_or("none".to_owned(), |n| self.name(&n.1))
    }

    /// Presses at `from` and moves to `to` in some steps, without a release.
    fn pull(&mut self, from: Pos2, to: Pos2) {
        self.run(common::pointer_down(from));
        for step in 1..=5 {
            let at = from + (to - from) * (step as f32 / 5.0);
            self.run(vec![Event::PointerMoved(at)]);
        }
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.pull(from, to);
        self.run(common::pointer_up(to));
    }

    /// The line at the place of the dragged column: its left and right edge.
    fn line(&self) -> Option<Rect> {
        let primary = Palette::light().primary;
        let mut found = self.out.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.fill == primary && r.rect.width() < 4.0 => Some(r.rect),
            _ => None,
        });
        found.next()
    }
}

fn key(key: Key) -> Vec<Event> {
    let event = |pressed| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    vec![event(true), event(false)]
}

#[test]
fn menu_hides_and_shows() {
    let mut app = Movable::new(|app| {
        app.columns[0] = app.columns[0].clone().hideable(false);
    });
    app.open();
    assert!(app.node("A").is_none(), "no checkbox");
    let place = app.place("D");
    app.click("B");
    assert_eq!((app.order().as_str(), app.changes), ("ACD", 1));
    assert_eq!(app.view.hidden(), ["b"]);
    assert!(app.is_open());
    // Its row stays, and so does the menu.
    assert_eq!(app.place("D"), place);
    assert_eq!(app.focus(), "B");
    for name in ["Move B up", "Move B down"] {
        assert!(app.node(name).expect("a button").is_disabled(), "{name}");
    }
    app.click("B");
    assert_eq!((app.order().as_str(), app.changes), ("ABCD", 2));
    app.run(key(Key::Escape));
    app.idle(3);
    assert!(!app.is_open());
    assert_eq!(app.focus(), "Columns");
}

/// The focus goes with the column, and at the end to its other button.
#[test]
fn menu_moves_by_keyboard() {
    let mut app = Movable::new(|_| ());
    app.run(tab_key(false));
    app.run(key(Key::Enter));
    app.idle(20);
    assert!(app.is_open());
    let place = app.place("Columns");
    for _ in 0..20 {
        if app.focus() == "Move C up" {
            break;
        }
        app.run(tab_key(false));
        app.idle(1);
    }
    assert_eq!(app.focus(), "Move C up");
    app.run(key(Key::Enter));
    app.idle(2);
    assert_eq!(
        (app.order().as_str(), app.focus().as_str()),
        ("ACBD", "Move C up")
    );
    app.run(key(Key::Space));
    app.idle(2);
    assert_eq!(
        (app.order().as_str(), app.focus().as_str()),
        ("CABD", "Move C down")
    );
    assert!(app.node("Move C up").expect("a button").is_disabled());
    for order in ["ACBD", "ABCD", "ABDC"] {
        app.run(key(Key::Enter));
        app.idle(2);
        assert_eq!(app.order(), order);
    }
    assert_eq!((app.focus().as_str(), app.changes), ("Move C up", 5));
    assert!(app.is_open());
    assert_eq!(app.place("Columns"), place);
}

#[test]
fn last_column_stays() {
    let mut app = Movable::new(|app| {
        for id in ["a", "b"] {
            app.view.set_hidden(id, true);
        }
    });
    app.open();
    app.click("D");
    assert_eq!(app.order(), "C");
    assert!(app.node("C").expect("a checkbox").is_disabled());
    app.click("C");
    assert_eq!((app.order().as_str(), app.changes), ("C", 1));
    app.click("A");
    assert!(!app.node("C").expect("a checkbox").is_disabled());
}

/// By its text or its sort button; the line stands where it lands, and no
/// frame after the release shows the old order.
#[test]
fn drag_moves_the_column() {
    for (name, to, order) in [('A', 'C', "BACD"), ('B', 'A', "BACD"), ('C', 'D', "ABCD")] {
        let mut app = Movable::new(|_| ());
        let widths = app.cells().map(|cell| cell.expect("shown").width());
        let to = app.cell(to).left_top() + vec2(5.0, 0.0);
        assert_eq!(app.line(), None);
        app.pull(app.head(name), to);
        assert_eq!(app.order(), "ABCD");
        let line = app.line().expect("a line");
        assert!(
            (line.center().x - (to.x - 5.0)).abs() <= 1.0,
            "{name}: {line:?}"
        );
        assert_eq!(line.width(), 2.0);
        app.run(common::pointer_up(to));
        assert_eq!(app.order(), order, "{name}");
        assert_eq!((app.line(), app.sorts), (None, 0));
        // An app saves the view on this. The menu does not tell of a drag.
        let moved = usize::from(order != "ABCD");
        assert_eq!((app.drops, app.changes), (moved, 0), "{name}");
        for (cell, width) in app.cells().iter().zip(widths) {
            assert!((cell.expect("shown").width() - width).abs() < 0.01);
        }
        app.idle(3);
        assert_eq!(app.order(), order);
        assert_eq!(app.drops, moved, "once");
    }
}

#[test]
fn short_drag_sorts_long_drag_does_not() {
    for (way, sorts) in [(0.0, 1), (4.0, 1), (30.0, 0)] {
        let mut app = Movable::new(|_| ());
        let from = app.head('B');
        app.drag(from, from + vec2(way, 0.0));
        app.idle(1);
        assert_eq!((app.sorts, app.order().as_str()), (sorts, "ABCD"), "{way}");
    }
    // Nor one that comes back to where it began.
    let mut app = Movable::new(|_| ());
    let from = app.head('B');
    app.pull(from, app.cell('D').center());
    app.run(vec![Event::PointerMoved(from)]);
    app.run(common::pointer_up(from));
    app.idle(1);
    assert_eq!((app.sorts, app.order().as_str()), (0, "ABCD"));
}

#[test]
fn escape_cancels() {
    let mut app = Movable::new(|_| ());
    let to = app.cell('D').right_top();
    app.pull(app.head('A'), to);
    assert!(app.line().is_some());
    app.run(key(Key::Escape));
    assert_eq!(app.line(), None);
    app.run(vec![Event::PointerMoved(to - vec2(20.0, 0.0))]);
    assert_eq!(app.line(), None);
    app.run(common::pointer_up(to));
    app.idle(2);
    assert_eq!(app.order(), "ABCD");
    // In the frame of the release too.
    app.pull(app.head('A'), to);
    app.run([key(Key::Escape), common::pointer_up(to)].concat());
    app.idle(2);
    assert_eq!(app.order(), "ABCD");
}

/// A fixed column is not dragged, and none lands before it.
#[test]
fn fixed_column_is_no_target() {
    let mut app = Movable::new(|app| {
        app.columns[0] = app.columns[0].clone().movable(false);
    });
    app.drag(app.head('A'), app.cell('D').right_top());
    app.idle(2);
    assert_eq!(app.order(), "ABCD");
    let first = app.cell('A').left_top();
    app.pull(app.head('D'), first);
    let line = app.line().expect("a line");
    assert!((line.center().x - app.cell('B').left()).abs() <= 1.0);
    app.run(common::pointer_up(first));
    assert_eq!(app.order(), "ADBC");
    app.open();
    assert!(app.node("Move A down").is_none());
    assert!(app.node("Move D up").expect("a button").is_disabled());
    assert!(!app.node("Move D down").expect("a button").is_disabled());
}

/// The table goes on under a pointer that rests at its edge, up to its end.
#[test]
fn drag_scrolls_sideways() {
    let mut app = Movable::new(|app| app.width = 150.0);
    let left = app.cell('A').left();
    let edge = egui::pos2(left + 145.0, app.head('A').y);
    app.pull(app.head('A'), edge);
    app.idle(200);
    assert!((app.cell('D').right() - (left + 150.0)).abs() < 1.0);
    let still = app.cells();
    app.idle(5);
    assert_eq!(app.cells(), still);
    assert_eq!(app.line().map(|line| line.width()), Some(2.0));
    // It rests at the end: nothing asks for another frame.
    let delay = app.out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    assert!(delay > std::time::Duration::from_secs(1), "{delay:?}");
    app.run(common::pointer_up(edge));
    assert_eq!(app.order(), "BCDA");
    // And back.
    let first = egui::pos2(left + 2.0, edge.y);
    app.pull(app.head('A'), first);
    app.idle(200);
    assert_eq!(app.cell('B').left(), left);
    app.run(common::pointer_up(first));
    assert_eq!(app.order(), "ABCD");
}

/// The filter button is no handle, and a drag that starts on it opens nothing.
#[test]
fn a_filter_button_is_no_handle() {
    let mut app = Movable::new(|_| ());
    let filter = app.place("Filter C");
    app.pull(filter.center(), app.cell('A').left_top());
    assert_eq!(app.line(), None);
    app.run(common::pointer_up(app.cell('A').left_top()));
    app.idle(2);
    assert_eq!((app.order().as_str(), app.is_open()), ("ABCD", false));
}

/// A finger on a head scrolls; it moves no column, the first time neither.
#[test]
fn touch_moves_no_column() {
    for by in [common::Backend::Winit, common::Backend::Web] {
        let mut app = Movable::new(|app| app.width = 150.0);
        for round in 0..2 {
            let from = app.head('A') + vec2(60.0, 0.0);
            let left = app.cell('A').left();
            app.run(by.touch_down(from));
            for step in 1..=5 {
                app.run(by.touch_move(from - vec2(10.0 * step as f32, 0.0)));
                assert_eq!(app.line(), None);
            }
            app.run(by.touch_up(from - vec2(50.0, 0.0)));
            assert_eq!(app.order(), "ABCD");
            if round == 1 {
                assert!(app.cell('A').left() < left - 30.0, "{by:?}");
            }
        }
        // The mouse does, on the same screen.
        app.idle(300);
        let from = egui::pos2(app.cell('D').left() + 14.0, app.head('D').y);
        app.run(vec![Event::PointerMoved(from)]);
        app.drag(from, app.cell('C').left_top());
        assert_ne!(app.order(), "ABCD", "{by:?}");
    }
}

/// The app declares other columns while one is dragged: the drag stays with that
/// column, and ends with it.
#[test]
fn a_drag_belongs_to_its_column() {
    for names in ["BACD", "EABCD", "DCBA"] {
        let mut app = Movable::new(|_| ());
        app.pull(app.head('A'), app.cell('D').right_top());
        app.declare(names);
        app.idle(2);
        let to = app.cell('C').right_top() - vec2(1.0, 0.0);
        app.run(vec![Event::PointerMoved(to)]);
        assert!(app.line().is_some(), "{names}");
        app.run(common::pointer_up(to));
        app.idle(1);
        let mut wanted = names.replace(['A', 'E'], "");
        wanted.insert(wanted.find('C').expect("C") + 1, 'A');
        assert_eq!(app.order(), wanted, "{names}");
    }
    // It goes away, declared no more or hidden, and also comes back.
    for hides in [false, true] {
        for comes_back in [false, true] {
            let mut app = Movable::new(|_| ());
            app.pull(app.head('A'), app.cell('D').right_top());
            assert!(app.line().is_some());
            let show = |app: &mut Movable, shows: bool| {
                if hides {
                    app.view.set_hidden("a", !shows);
                } else {
                    app.declare(if shows { "ABCD" } else { "BCD" });
                }
                app.idle(2);
            };
            show(&mut app, false);
            assert_eq!(app.line(), None);
            if comes_back {
                show(&mut app, true);
                let to = app.cell('D').right_top() - vec2(2.0, 0.0);
                app.run(vec![Event::PointerMoved(to)]);
                assert_eq!(app.line(), None, "{hides}");
            }
            app.run(common::pointer_up(app.cell('D').right_top()));
            show(&mut app, true);
            assert_eq!(app.order(), "ABCD", "{hides} {comes_back}");
            assert_eq!(app.sorts, 0);
        }
    }
}

/// The line is whole at the table's edges, and the pointer tells of the drag.
#[test]
fn the_line_stays_in_the_table() {
    let mut app = Movable::new(|_| ());
    let (first, last) = (app.cell('A').left(), app.cell('D').right());
    let y = app.head('B').y;
    app.pull(app.head('B'), egui::pos2(last, y));
    assert_eq!(app.line().expect("a line").right(), last);
    let cursor = |app: &Movable| app.out.platform_output.cursor_icon;
    assert_eq!(cursor(&app), egui::CursorIcon::Grabbing);
    let to = egui::pos2(first, y);
    app.run(vec![Event::PointerMoved(to)]);
    assert_eq!(app.line().expect("a line").left(), first);
    app.run(common::pointer_up(to));
    app.idle(1);
    assert_ne!(cursor(&app), egui::CursorIcon::Grabbing);
}

/// Escape ends the drag only, however long the key is held; the next one closes
/// the dialog.
#[test]
fn escape_in_a_drag_keeps_the_dialog() {
    let down = || common::key_down(Key::Escape);
    let up = || common::key_up(Key::Escape);
    for way in 0..5 {
        let mut app = Movable::new(|app| app.dialog = Some(true));
        app.idle(30);
        let to = app.cell('D').right_top();
        app.pull(app.head('A'), to);
        assert!(app.line().is_some());
        let release = || common::pointer_up(to);
        let frames: Vec<Vec<Event>> = match way {
            0 => vec![down(), up(), release()],
            // The key repeats, before and after the release.
            1 => vec![down(), down(), vec![], down(), release(), down(), up()],
            // All in one frame.
            2 => vec![[down(), up(), release()].concat()],
            3 => vec![[release(), down()].concat(), down(), up()],
            _ => vec![[down(), release()].concat(), down(), vec![], down(), up()],
        };
        for events in frames {
            app.run(events);
            assert_eq!(app.dialog, Some(true), "{way}");
        }
        app.idle(2);
        assert_eq!((app.order().as_str(), app.dialog), ("ABCD", Some(true)));
        assert_eq!(app.line(), None);
        app.run(down());
        assert_eq!(app.dialog, Some(false), "{way}");
    }
}

/// The mouse pointer rests on the head that a finger then goes down on: it pans
/// as on any other place.
#[test]
fn a_finger_beside_a_resting_mouse_pans() {
    for by in [common::Backend::Winit, common::Backend::Web] {
        for name in ['A', 'B'] {
            for page in [false, true] {
                let mut app = Movable::new(|app| {
                    app.page = page;
                    app.width = if page { 800.0 } else { 150.0 };
                });
                // The first touch tells egui of the screen.
                let ground = egui::pos2(850.0, 700.0);
                app.run(by.touch_down(ground));
                app.run(by.touch_up(ground));
                app.idle(60);
                let from = app.head(name);
                app.run(vec![Event::PointerMoved(from)]);
                app.idle(3);
                // A tap there still sorts.
                app.run(by.touch_down(from));
                app.run(by.touch_up(from));
                app.idle(1);
                let taps = usize::from(name == 'B');
                assert_eq!(app.sorts, taps);
                app.run(vec![Event::PointerMoved(from)]);
                app.idle(3);
                let before = app.cell(name).min;
                let way = if page {
                    vec2(0.0, -10.0)
                } else {
                    vec2(-10.0, 0.0)
                };
                app.run(by.touch_down(from));
                for step in 1..=5 {
                    app.run(by.touch_move(from + way * step as f32));
                    assert_eq!(app.line(), None);
                }
                let what = format!("{by:?} {name} {page}");
                let moved = app.cell(name).min - before;
                assert!((moved - way * 5.0).length() < 11.0, "{what}: {moved}");
                app.run(by.touch_up(from + way * 5.0));
                app.idle(2);
                assert_eq!((app.order().as_str(), app.sorts), ("ABCD", taps), "{what}");
            }
        }
    }
}

impl Movable {
    /// Whether nothing asks for another frame.
    fn rests(&self) -> bool {
        let root = &self.out.viewport_output[&egui::ViewportId::ROOT];
        root.repaint_delay > std::time::Duration::from_secs(1)
    }
}

/// The popover of a button closes when the button is wholly out of view, no
/// earlier, and the button gets the focus where it is.
#[test]
fn a_popover_goes_with_its_button() {
    for (button, sideways) in [("Columns", false), ("Filter C", false), ("Filter C", true)] {
        for inside in [false, true] {
            let what = format!("{button} {sideways} {inside}");
            // Sideways the column has been moved to the first place.
            let mut app = Movable::new(|app| {
                app.page = !sideways;
                if sideways {
                    app.width = 150.0;
                    app.view.set_order(["c", "a", "b", "d"]);
                }
            });
            app.click(button);
            app.idle(20);
            if inside && button == "Columns" {
                app.run(tab_key(false));
                app.idle(1);
                assert_eq!(app.focus(), "A");
            }
            let left = app.cell('C').left();
            let (at, by) = if sideways {
                // Not on the row: the popover covers it.
                (app.head('C'), vec2(-4.0, 0.0))
            } else {
                (egui::pos2(400.0, 700.0), vec2(0.0, -4.0))
            };
            // How much of the button shows.
            let shows = |app: &Movable| {
                let place = app.place(button);
                if sideways {
                    place.right() - left
                } else {
                    place.bottom()
                }
            };
            let (mut partly, mut frames) = (0, 0);
            while shows(&app) > -30.0 {
                app.run(wheel(at, by));
                let shows = shows(&app);
                if shows > 4.0 {
                    assert!(app.is_open(), "{what}: {shows}");
                    partly += usize::from(shows < 20.0);
                } else if shows < -4.0 {
                    assert!(!app.is_open(), "{what}: {shows}");
                }
                frames += 1;
                assert!(frames < 200, "{what}: it does not scroll");
            }
            assert!(partly > 0, "{what}");
            app.idle(60);
            assert_eq!(app.focus(), button, "{what}");
            let place = app.place(button);
            app.idle(10);
            assert_eq!(app.place(button), place, "{what}");
            assert!(shows(&app) < -30.0, "{what}: the focus scrolled");
            assert!(app.rests() && !app.is_open(), "{what}");
            // The key brings the button back with its popover.
            app.run(key(Key::Enter));
            app.idle(60);
            assert!(app.is_open() && shows(&app) > 20.0, "{what}");
        }
    }
}

/// The text of a head is out of view, its filter button partly in view.
#[test]
fn a_filter_button_that_is_partly_visible_opens() {
    let mut app = Movable::new(|app| {
        app.width = 150.0;
        app.view.set_order(["c", "a", "b", "d"]);
    });
    let left = app.cell('C').left();
    let at = app.cell('C').center();
    while app.place("Filter C").left() > left - 10.0 {
        app.run(wheel(at, vec2(-4.0, 0.0)));
        app.idle(10);
    }
    let place = app.place("Filter C");
    assert!(place.right() > left + 5.0, "{place}");
    let at = egui::pos2((left + place.right()) / 2.0, place.center().y);
    app.run(common::pointer_down(at));
    app.run(common::pointer_up(at));
    app.idle(20);
    assert!(app.is_open());
}

fn many() -> Vec<String> {
    (0..26).map(|i| format!("Column {i}")).collect()
}

/// The list goes on with a row that moves, no further than it must, and at once
/// under reduced motion.
#[test]
fn a_moved_row_stays_in_view() {
    let names = &many()[..10];
    let names: Vec<_> = names.iter().map(|name| (name.as_str(), true)).collect();
    for (height, reduced) in [(250.0, false), (160.0, true)] {
        let mut app = Movable::menu(vec2(400.0, height), &names);
        if reduced {
            app.ctx.all_styles_mut(|s| s.animation_time = 0.0);
        }
        app.open();
        app.click("Move Column 0 down");
        // At the end the other button gets the focus.
        for (way, presses) in [("down", 8), ("up", 9)] {
            let name = format!("Move Column 0 {way}");
            for press in 1..=presses {
                assert_eq!(app.focus(), name);
                let other = app.place("Move Column 1 up").top();
                let before = app.place(&name);
                app.run(key(Key::Enter));
                let mut tops = std::collections::BTreeSet::new();
                for _ in 0..if reduced { 4 } else { 12 } {
                    app.idle(1);
                    tops.insert(app.place(&name).top().round() as i32);
                }
                // Its new place in the list, and that after the list went on.
                assert!(!reduced || tops.len() <= 2, "{tops:?}");
                let what = format!("{height} {way} {press}");
                let (place, panel) = (app.place(&name), app.panel());
                assert!(
                    panel.shrink(4.0).contains_rect(place),
                    "{what}: {place} {panel}"
                );
                // It either stands lower, or the list went on by one row.
                let step = (place.top() - before.top()).abs();
                let scrolled = (app.place("Move Column 1 up").top() - other).abs();
                assert!(
                    step <= 40.0 && scrolled <= 80.0,
                    "{what}: {step} {scrolled}"
                );
                let still = app.place(&name);
                app.idle(1);
                assert_eq!(app.place(&name), still, "{what}");
            }
        }
    }
}

/// The list takes the room of the window that the button leaves, and never
/// covers the button.
#[test]
fn the_list_takes_the_room_of_the_window() {
    let names = many();
    let names: Vec<_> = names.iter().map(|name| (name.as_str(), true)).collect();
    for height in [160.0, 300.0, 760.0, 1400.0] {
        let mut app = Movable::menu(vec2(400.0, height), &names);
        app.open();
        let (panel, button) = (app.panel(), app.place("Columns"));
        assert!(panel.top() >= button.bottom(), "{height}: {panel}");
        assert!(panel.bottom() <= height, "{height}: {panel}");
        let last = app.place("Move Column 25 up");
        if height < 1000.0 {
            assert!(panel.bottom() > height - 2.0, "{height}: {panel}");
        } else {
            assert!(panel.contains_rect(last), "{panel} {last}");
        }
    }
}

/// A name that is too long ends in an ellipsis before the buttons; screen readers
/// hear all of it. The rows are alike with and without a checkbox.
#[test]
fn long_names_leave_room_for_the_buttons() {
    let id = "customer_billing_address_postal_code_ext";
    let words = "Donaudampfschifffahrtsgesellschaft Kapitänspatentprüfungskommission";
    assert_eq!(id.len(), 40);
    for (name, theme, mode) in common::themes() {
        let names = [
            (id, true),
            ("Short", true),
            (words, false),
            ("Brief", false),
        ];
        let mut app = Movable::menu(vec2(360.0, 600.0), &names);
        theme.apply(&app.ctx);
        app.ctx.set_theme(mode);
        app.idle(3);
        app.open();
        let panel = app.panel();
        assert!(app.ctx.content_rect().contains_rect(panel), "{name}");
        let texts = common::text_shapes(&app.out);
        let text = |of: &str| {
            let mut found = texts.iter().filter(|t| t.galley.text() == of);
            found.next().unwrap_or_else(|| panic!("{name}: no {of}"))
        };
        let mut tops = vec![];
        for (of, _) in names {
            let up = app.place(&format!("Move {of} up"));
            let down = app.place(&format!("Move {of} down"));
            assert!(
                panel.shrink(4.0).contains_rect(down),
                "{name} {of}: {down} {panel}"
            );
            assert!(up.right() < down.left() + 0.1);
            let shape = text(of);
            let is_long = of.len() > 10;
            assert_eq!(shape.galley.elided, is_long, "{name} {of}");
            assert_eq!(shape.galley.rows.len(), 1, "{name} {of}");
            let ink = shape.visual_bounding_rect();
            assert!(ink.right() <= up.left(), "{name} {of}: {ink} {up}");
            tops.push((up.center().y, shape.pos.y - up.center().y, shape.pos.x));
        }
        for i in 1..4 {
            assert!((tops[i].1 - tops[0].1).abs() < 1.01, "{name}: {tops:?}");
            assert!((tops[i].2 - tops[0].2).abs() < 0.51, "{name}: {tops:?}");
            let step = |i: usize| tops[i].0 - tops[i - 1].0;
            assert!((step(i) - step(1)).abs() < 0.51, "{name}: {tops:?}");
        }
        let update = app.out.platform_output.accesskit_update.as_ref();
        let nodes = &update.expect("nodes").nodes;
        for (of, _) in names {
            let label = |n: &Node| n.role() == Role::Label && n.value().or(n.label()) == Some(of);
            assert!(nodes.iter().any(|n| label(&n.1)), "{name}: {of}");
        }
    }
}

/// With all columns hidden, the first one that shows cannot be hidden again nor
/// moved: its row has nothing left for the focus.
#[test]
fn the_first_shown_column_has_no_control() {
    let mut app = Movable::new(|app| {
        for id in ["a", "b", "c", "d"] {
            app.view.set_hidden(id, true);
        }
    });
    app.open();
    app.click("B");
    assert_eq!(app.order(), "B");
    for name in ["B", "Move B up", "Move B down"] {
        assert!(app.node(name).expect("a control").is_disabled(), "{name}");
    }
    assert!(app.is_open());
}

/// What a user meets in the table, as the columns stand: the cells' edges and
/// what a screen reader tells.
type Met = (Vec<egui::Rangef>, Vec<Vec<Heard>>);

impl Movable {
    fn met(&self) -> Met {
        let order = self.order();
        let edges = order.chars().map(|name| self.cell(name).x_range());
        (edges.collect(), heard(&self.out))
    }

    /// Where Tab goes from the menu's button until it is back there, forwards and
    /// backwards.
    fn ways(&mut self) -> [Vec<String>; 2] {
        let ways = [false, true].map(|back| {
            self.menu.as_ref().expect("a menu").request_focus();
            self.idle(1);
            let mut way = vec![];
            loop {
                self.run(tab_key(back));
                self.idle(1);
                let name = self.focus();
                if name == "Columns" || way.len() > 20 {
                    return way;
                }
                way.push(name);
            }
        });
        self.ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        self.idle(1);
        ways
    }
}

/// After any steps of the menu and drags the table is one whose columns are
/// declared in that order.
#[test]
fn moved_columns_equal_declared_ones() {
    let mut random = 7_u64;
    let mut pick = |n: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random >> 33) as usize % n
    };
    let mut app = Movable::new(|_| ());
    // Without the menu's opening animation.
    app.ctx.all_styles_mut(|s| s.animation_time = 0.0);
    // How many drags, steps of the menu, and clicks in it changed the table.
    let mut changes = [0; 3];
    let mut declared: std::collections::HashMap<String, Met> = Default::default();
    let mut ways = std::collections::HashSet::new();
    for step in 0..80 {
        let before = app.order();
        let shown = before.len();
        let at = pick(shown);
        let name = before.chars().nth(at).expect("a column");
        let mut wanted: Vec<char> = before.chars().collect();
        match pick(4) {
            // The menu's buttons.
            0 => {
                let down = pick(2) == 1;
                let button = format!("Move {name} {}", if down { "down" } else { "up" });
                app.click("Columns");
                let to = if down { at + 1 } else { at.wrapping_sub(1) };
                let there = to < shown;
                assert_eq!(app.node(&button).expect("a button").is_disabled(), !there);
                app.click(&button);
                if there {
                    wanted.swap(at, to);
                    changes[1] += 1;
                }
                app.run(key(Key::Escape));
            }
            // Its checkboxes.
            1 => {
                let hidden = ["A", "B", "C", "D"]
                    .into_iter()
                    .find(|n| !before.contains(n));
                let name = hidden.filter(|_| pick(3) > 0);
                let name = name.unwrap_or(["A", "B", "C", "D"][pick(4)]);
                app.click("Columns");
                app.click(name);
                app.run(key(Key::Escape));
                app.idle(2);
                let hidden = app.view.is_hidden(&name.to_lowercase());
                let is_last = before == name;
                assert_eq!(hidden, before.contains(name) && !is_last, "{before} {name}");
                assert_eq!(app.order().contains(name), !hidden);
                // Where a column comes back is the view's matter.
                let others = |order: &str| order.replace(name, "");
                assert_eq!(others(&app.order()), others(&before));
                wanted = app.order().chars().collect();
                changes[2] += usize::from(!is_last);
            }
            _ => {
                let onto = pick(shown);
                let to = wanted[onto];
                let right = pick(2) == 1;
                let cell = app.cell(to);
                let x = if right {
                    cell.right() - 1.0
                } else {
                    cell.left() + 1.0
                };
                app.drag(app.head(name), egui::pos2(x, cell.top()));
                if onto != at {
                    wanted.remove(at);
                    let onto = wanted.iter().position(|&o| o == to).expect("a column");
                    wanted.insert(onto + usize::from(right), name);
                }
                changes[0] += usize::from(!before.chars().eq(wanted.iter().copied()));
            }
        }
        app.idle(2);
        let order = app.order();
        assert_eq!(order, wanted.iter().collect::<String>(), "{before} {name}");
        let (edges, heard) = app.met();
        let theirs = declared.entry(order.clone()).or_insert_with(|| {
            let plain = Movable::new(|app| {
                app.declare(&order);
                app.plain = true;
            });
            plain.met()
        });
        // Each key takes a frame, so not in each step.
        if step % 6 == 0 && ways.insert(order.clone()) {
            let mut plain = Movable::new(|app| {
                app.declare(&order);
                app.plain = true;
            });
            let way = app.ways();
            assert_eq!(way, plain.ways(), "{order}");
            assert!(way[0].len() >= order.len(), "{way:?}");
        }
        for (a, b) in edges.iter().zip(&theirs.0) {
            assert!(
                (a.min - b.min).abs() < 0.1 && (a.max - b.max).abs() < 0.1,
                "{order}: {edges:?} {theirs:?}"
            );
        }
        assert_eq!(heard, theirs.1, "{order}");
        assert_eq!(heard.len(), 2);
    }
    assert!(changes.iter().all(|&n| n >= 8), "{changes:?}");
    assert!(ways.len() > 8, "{}", ways.len());
}

// ------------------------------------------------------------------- snapshot

/// Status is hidden, Amount stands first, and the footer's first cell spans
/// Invoice, Status and Method.
fn moved(ui: &mut Ui) {
    let mut view = view(&["amount", "invoice", "status", "method"], &["status"]);
    Table::new()
        .columns([
            Column::auto().id("invoice"),
            Column::auto().id("status"),
            Column::auto().id("method"),
            Column::auto().id("amount").align(Align::Max),
        ])
        .view(&mut view)
        .caption("A list of your recent invoices.")
        .show(ui, |t| {
            t.header(|r| {
                for head in ["Invoice", "Status", "Method", "Amount"] {
                    r.head(head);
                }
            });
            for (id, method, amount, picked) in [
                ("INV001", "Credit Card", "$250.00", false),
                ("INV002", "PayPal", "$150.00", true),
                ("INV003", "Bank Transfer", "$350.00", false),
            ] {
                t.row().selected(picked).show(|r| {
                    r.text(id);
                    r.cell(|ui| ui.add(Badge::new("Paid")));
                    r.cell(|ui| ui.add(Badge::new(method)));
                    r.text(amount);
                });
            }
            t.footer(|r| {
                r.cell_span(3, |ui| ui.label("Total of three invoices"));
                r.text("$750.00");
            });
        });
}

#[test]
fn table_view_snapshots() {
    common::snapshot_all("table_view", vec2(420.0, 300.0), moved);
}

/// The three sort states and an active filter.
fn heads(ui: &mut Ui) {
    let columns = [Align::Min, Align::Min, Align::Center, Align::Max];
    Table::new()
        .columns(columns.map(|align| Column::auto().align(align)))
        .show(ui, |t| {
            t.header(|r| {
                TableHead::new("Invoice").sort(SortState::Ascending).show(r);
                TableHead::new("Status").show_filter(r, true, |_| ());
                TableHead::new("Method")
                    .sort(SortState::Unsorted)
                    .show_filter(r, false, |_| ());
                TableHead::new("Amount").sort(SortState::Descending).show(r);
            });
            for (id, amount) in [("INV001", "$250.00"), ("INV002", "$150.00")] {
                t.row().show(|r| {
                    r.text(id);
                    r.text("Paid");
                    r.text("PayPal");
                    r.text(amount);
                });
            }
        });
}

#[test]
fn table_heads_snapshots() {
    common::snapshot_all("table_heads", vec2(480.0, 150.0), heads);
}

#[test]
fn table_filter_open_snapshots() {
    let mut paid = true;
    let mut pending = false;
    let filter = |ui: &mut Ui| {
        Table::new()
            .columns([Column::auto(), Column::auto().align(Align::Max)])
            .show(ui, |t| {
                t.header(|r| {
                    TableHead::new("Status").show_filter(r, true, |ui| {
                        layout::vstack(ui, 8.0, |ui| {
                            for (name, on) in [("Paid", &mut paid), ("Pending", &mut pending)] {
                                layout::row(ui, 8.0, |ui| {
                                    ui.add(Checkbox::new(on));
                                    ui.add(Label::new(name));
                                });
                            }
                        });
                    });
                    TableHead::new("Amount").sort(SortState::Unsorted).show(r);
                });
                for (status, amount) in [("Paid", "$250.00"), ("Paid", "$150.00")] {
                    t.row().show(|r| {
                        r.text(status);
                        r.text(amount);
                    });
                }
            });
    };
    common::snapshot_all_with("table_filter_open", vec2(420.0, 220.0), filter, |h| {
        h.get_by_label("Filter Status").click();
        h.run();
    });
}

/// Invoice cannot be hidden, Method is, and the amount stands first; the
/// checkbox column is fixed.
#[test]
fn table_columns_menu_snapshots() {
    let mut view = view(&["amount", "invoice", "status", "method"], &["method"]);
    let columns = [
        Column::checkbox()
            .id("pick")
            .name("Selection")
            .hideable(false)
            .movable(false),
        Column::auto().id("invoice").name("Invoice").hideable(false),
        Column::auto().id("status").name("Status"),
        Column::auto().id("method").name("Method"),
        Column::auto().id("amount").name("Amount"),
    ];
    let menu = |ui: &mut Ui| {
        ui.add(TableColumnsMenu::new("Columns", &columns, &mut view));
    };
    common::snapshot_all_with("table_columns_menu", vec2(340.0, 300.0), menu, |h| {
        h.get_by_label("Columns").click();
        h.run();
    });
}

/// Amount on its way to the place before Status.
#[test]
fn table_drag_snapshots() {
    let mut view = TableView::new();
    let table = |ui: &mut Ui| {
        let columns = columns(["invoice", "status", "amount"]);
        Table::new().columns(columns).view(&mut view).show(ui, |t| {
            t.header(|r| {
                r.head("Invoice");
                r.head("Status");
                TableHead::new("Amount").sort(SortState::Ascending).show(r);
            });
            for (id, amount) in [("INV001", "$150.00"), ("INV002", "$250.00")] {
                t.row().show(|r| {
                    r.text(id);
                    r.text("Paid");
                    r.text(amount);
                });
            }
        });
    };
    common::snapshot_all_with("table_drag", vec2(420.0, 150.0), table, |h| {
        let from = h.get_by_label("Amount").rect().center();
        let to = h.get_by_label("Status").rect().left_center();
        h.event(Event::PointerMoved(from));
        h.event(Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        h.run();
        h.event(Event::PointerMoved(to));
        h.run();
    });
}

/// Tab and Shift+Tab out of an open filter close it, and the focus stays where they
/// put it. A press on the popover's ground takes the focus too and closes nothing.
#[test]
fn tab_out_of_a_popover_closes_it() {
    for body in BODIES {
        for (inside, back, next) in [("input", false, "sort"), ("check", true, "Filter Status")] {
            let mut app = Heads::new(body);
            app.open_filter();
            app.response(inside).request_focus();
            app.idle(2);
            assert!(egui::Popup::is_any_open(&app.ctx), "{body:?} {inside}");
            assert_eq!(app.tab(back), next, "{body:?}");
            assert!(!egui::Popup::is_any_open(&app.ctx), "{body:?} {inside}");
            app.idle(5);
            assert_eq!(app.focus(), next, "{body:?}");
        }
        let mut app = Heads::new(body);
        app.open_filter();
        app.response("input").request_focus();
        app.idle(1);
        assert_eq!(app.tab(true), "check");
        assert!(egui::Popup::is_any_open(&app.ctx), "Tab inside");
        let ground = app.response("input").rect.left_center() - vec2(6.0, 0.0);
        app.click(ground);
        app.idle(5);
        assert_eq!(app.focus(), "none");
        assert!(egui::Popup::is_any_open(&app.ctx), "a press on the ground");
        // A Tab after it enters the filter or goes on; it is no way out of it.
        app.run(common::key(Key::Escape));
        app.idle(2);
        assert!(!egui::Popup::is_any_open(&app.ctx));
    }
    let mut app = Movable::new(|_| ());
    app.open();
    app.run(tab_key(false));
    app.idle(2);
    assert!(app.is_open(), "the focus went in");
    app.run(tab_key(true));
    app.idle(3);
    assert_eq!((app.focus().as_str(), app.is_open()), ("Columns", false));
}

/// Enter on a button out of view opens its popover and brings the button back. A
/// turn of the wheel stops that: the popover goes, as its button is not seen.
#[test]
fn the_wheel_ends_the_way_back_to_a_button() {
    for button in ["Columns", "Filter C"] {
        let mut app = Movable::new(|app| app.page = true);
        app.click(button);
        app.run(key(Key::Escape));
        app.idle(5);
        assert_eq!(app.focus(), button);
        for _ in 0..3 {
            app.run(wheel(egui::pos2(400.0, 700.0), vec2(0.0, -500.0)));
            app.idle(30);
        }
        assert!(app.place(button).bottom() < -500.0, "{button}");
        app.run(key(Key::Enter));
        app.idle(3);
        assert!(app.is_open(), "{button}: on the way");
        app.run(wheel(egui::pos2(400.0, 700.0), vec2(0.0, -40.0)));
        app.idle(60);
        assert!(app.place(button).bottom() < 0.0, "{button}");
        assert!(!app.is_open(), "{button}");
        assert_eq!(app.focus(), button);
        assert!(app.rests(), "{button}");
    }
}

/// Page keys on the way back scroll nothing: the button is in no list.
#[test]
fn a_page_key_lets_a_button_come_back() {
    for button in ["Columns", "Filter C"] {
        for press in [Key::PageDown, Key::End] {
            let mut app = Movable::new(|app| app.page = true);
            app.click(button);
            app.run(key(Key::Escape));
            app.idle(5);
            for _ in 0..3 {
                app.run(wheel(egui::pos2(400.0, 700.0), vec2(0.0, -500.0)));
                app.idle(30);
            }
            app.run(key(Key::Enter));
            app.idle(3);
            assert!(app.place(button).bottom() < 0.0, "{button}: on the way");
            app.run(key(press));
            app.idle(60);
            assert!(app.place(button).top() >= 0.0, "{button} {press:?}");
            assert!(app.is_open(), "{button} {press:?}");
        }
    }
}

/// The view of a wide table that scrolls sideways is a Tab stop with the name of
/// the table.
#[test]
fn the_sideways_view_has_a_name() {
    for (caption, rows) in [(true, 0), (false, 0), (true, 100), (false, 100)] {
        let ctx = context();
        let mut nodes = vec![];
        for i in 0..5 {
            let out = frame(&ctx, f64::from(i), vec![], |ui| {
                let mut table = Table::new().columns([Column::exact(3000.0)]);
                if caption {
                    table = table.caption("Invoices");
                }
                if rows > 0 {
                    table = table.height(200.0);
                }
                table.show(ui, |t| {
                    if rows > 0 {
                        t.rows(rows, |row, _| {
                            row.show(|r| {
                                r.text("a");
                            });
                        });
                    } else {
                        t.row().show(|r| {
                            r.text("a");
                        });
                    }
                });
            });
            let update = out.0.platform_output.accesskit_update;
            nodes = update.expect("nodes").nodes;
        }
        let views = nodes.iter().filter(|n| n.1.role() == Role::ScrollView);
        let names: Vec<_> = views.map(|n| n.1.labelled_by().first().copied()).collect();
        assert!(!names.is_empty(), "{caption} {rows}");
        for name in names {
            let name = name.unwrap_or_else(|| panic!("a name: {caption} {rows}"));
            let label = &nodes.iter().find(|n| n.0 == name).expect("its node").1;
            if caption {
                assert_eq!(label.value().or(label.label()), Some("Invoices"));
            } else {
                assert_eq!(label.role(), Role::Table);
            }
        }
    }
}

/// The view of the rows is a Tab stop. It has the name of the table: its caption.
#[test]
fn the_view_of_the_rows_has_a_name() {
    for caption in [true, false] {
        let ctx = context();
        let mut nodes = vec![];
        for i in 0..5 {
            let out = frame(&ctx, f64::from(i), vec![], |ui| {
                let mut table = Table::new().columns([Column::auto()]).height(200.0);
                if caption {
                    table = table.caption("Invoices");
                }
                table.show(ui, |t| {
                    t.rows(100, |row, i| {
                        row.show(|r| {
                            r.text(format!("{i}"));
                        });
                    });
                });
            });
            let update = out.0.platform_output.accesskit_update;
            nodes = update.expect("nodes").nodes;
        }
        let of = |role| nodes.iter().find(|n| n.1.role() == role).expect("a node");
        let view = &of(Role::ScrollView).1;
        let name = view.labelled_by().first().expect("a name");
        if caption {
            let label = &nodes.iter().find(|n| n.0 == *name).expect("its node").1;
            assert_eq!(label.value().or(label.label()), Some("Invoices"));
        } else {
            assert_eq!(*name, of(Role::Table).0);
        }
    }
}
