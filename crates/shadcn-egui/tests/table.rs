//! Table: its columns against a browser's, its rows, and how it settles.

mod common;

use egui::{Align, Rect, Vec2, Widget as _};
use egui_kittest::kittest::Queryable as _;
use shadcn_egui::components::alert::{Alert, AlertTitle};
use shadcn_egui::components::badge::Badge;
use shadcn_egui::components::button::Button;
use shadcn_egui::components::card::Card;
use shadcn_egui::components::checkbox::Checkbox;
use shadcn_egui::components::field::{Field, FieldLabel};
use shadcn_egui::components::input::Input;
use shadcn_egui::components::progress::Progress;
use shadcn_egui::components::scroll_area::ScrollArea;
use shadcn_egui::components::select::Select;
use shadcn_egui::components::slider::Slider;
use shadcn_egui::components::table::{Column, Table, TableRow, TableUi};
use shadcn_egui::components::text::TextLook;
use shadcn_egui::components::textarea::Textarea;
use shadcn_egui::style::{Prop, State, Style};
use shadcn_egui::{layout, Palette, Theme};
use std::time::Duration;

const INVOICES: [[&str; 3]; 7] = [
    ["INV001", "Paid", "$250.00"],
    ["INV002", "Pending", "$150.00"],
    ["INV003", "Unpaid", "$350.00"],
    ["INV004", "Paid", "$450.00"],
    ["INV005", "Paid", "$550.00"],
    ["INV006", "Pending", "$200.00"],
    ["INV007", "Unpaid", "$300.00"],
];

fn themed(style: Style) -> Theme {
    Theme::new(style, Palette::light(), Palette::dark(), 10.0)
}

/// A context with `style`'s theme and fonts in place.
fn context(style: Style) -> egui::Context {
    let ctx = egui::Context::default();
    themed(style).apply(&ctx);
    // The fonts reach the atlas with the second frame.
    pass(&ctx, Vec::new(), |_| ());
    ctx
}

/// One frame with `add` in a `Ui` 640 points wide: what the last pass
/// returned, how many passes the frame took, and the repaint it asked for.
fn pass<R>(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    mut add: impl FnMut(&mut egui::Ui) -> R,
) -> (R, usize, Duration) {
    let mut result = None;
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(800.0, 900.0),
        )),
        events,
        ..Default::default()
    };
    let out = common::Output(ctx.run_ui(input, |ui| {
        ui.scope(|ui| {
            ui.set_max_width(640.0);
            result = Some(add(ui));
        });
    }));
    (
        result.expect("the closure ran"),
        out.platform_output.num_completed_passes,
        out.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
    )
}

/// The rects of [`demo`].
struct Demo {
    table: Rect,
    header: Rect,
    /// The first row's status cell.
    status: Rect,
    rows: Vec<Rect>,
    footer: Rect,
}

/// The table of `fixtures/table_widths.html`.
fn demo(ui: &mut egui::Ui) -> Demo {
    let shown = Table::new()
        .columns([
            Column::exact(100.0),
            Column::auto(),
            Column::auto().align(Align::Max),
        ])
        .caption("A list of your recent invoices.")
        .show(ui, |t| {
            let header = t.header(|r| {
                r.head("Invoice");
                r.head("Status");
                r.head("Amount");
            });
            let mut status = Vec::new();
            let mut rows = Vec::new();
            for [id, state, amount] in INVOICES {
                let row = t.row().show(|r| {
                    r.text(id);
                    let cell = r.cell(|ui| ui.add(Badge::new(state)));
                    status.push(cell.expect("a shown column").response.rect);
                    r.text(amount);
                });
                rows.push(row.response.rect);
            }
            let footer = t.footer(|r| {
                r.cell_span(2, |ui| ui.label("Total"));
                r.text("$2,500.00");
            });
            (header.response.rect, status[0], rows, footer.response.rect)
        });
    let (header, status, rows, footer) = shown.inner;
    Demo {
        table: shown.response.rect,
        header,
        status,
        rows,
        footer,
    }
}

/// The columns as wide as Chrome 159.0.8154.112 lays them out on
/// `fixtures/table_widths.html` (vega and nova give a table and a badge the
/// same classes).
#[test]
fn demo_widths_match_the_browser() {
    const CHROME: [f32; 3] = [100.0, 262.125, 277.875];
    for style in [Style::vega(), Style::nova()] {
        let name = style.name;
        let ctx = context(style);
        let (d, ..) = pass(&ctx, Vec::new(), demo);
        let got = [
            d.status.left() - d.table.left(),
            d.status.width(),
            d.table.right() - d.status.right(),
        ];
        for (got, chrome) in got.iter().zip(CHROME) {
            assert!((got - chrome).abs() <= 0.5, "{name:?}: {got} for {chrome}");
        }
    }
}

/// A line of 20 points, 8 of padding above and below, and the row's line;
/// the last row of the body has no line. The rows follow each other
/// without a gap, and the footer's line is above its row.
#[test]
fn row_height_is_line_plus_padding() {
    let ctx = context(Style::nova());
    let (d, ..) = pass(&ctx, Vec::new(), demo);
    let heights: Vec<f32> = d.rows.iter().map(|r| r.height()).collect();
    assert_eq!(heights, [37.0, 37.0, 37.0, 37.0, 37.0, 37.0, 36.0]);
    // The head's 40 and the line.
    assert_eq!(d.header.height(), 41.0);
    assert_eq!(d.header.bottom(), d.rows[0].top());
    for pair in d.rows.windows(2) {
        assert_eq!(pair[0].bottom(), pair[1].top());
    }
    assert_eq!(d.footer.top(), d.rows[6].bottom() + 1.0);
    // The caption: its margin and its line.
    assert_eq!(d.table.bottom(), d.footer.bottom() + 16.0 + 20.0);
}

#[test]
fn cells_are_centred() {
    let ctx = context(Style::nova());
    let show = |ui: &mut egui::Ui| {
        Table::new()
            .columns([Column::auto(), Column::auto(), Column::auto()])
            .show(ui, |t| {
                t.row().show(|r| {
                    let text = r.text("Text").expect("a text").rect;
                    let small = r.cell(|ui| ui.add(Badge::new("Badge")).rect);
                    let tall = r.cell(|ui| {
                        ui.allocate_response(Vec2::new(30.0, 60.0), egui::Sense::hover())
                            .rect
                    });
                    [
                        text,
                        small.expect("a cell").inner,
                        tall.expect("a cell").inner,
                    ]
                })
            })
            .inner
    };
    let (row, ..) = pass(&ctx, Vec::new(), show);
    // The tallest cell and its padding; the only row has no line.
    assert_eq!(row.response.rect.height(), 76.0);
    for rect in row.inner {
        assert_eq!(rect.center().y, row.response.rect.center().y);
    }
}

/// `Column::align` places text and widgets, in a head as in a cell.
#[test]
fn columns_align_their_cells() {
    let ctx = context(Style::nova());
    let show = |ui: &mut egui::Ui| {
        let column = |align| Column::exact(200.0).align(align);
        Table::new()
            .columns([
                column(Align::Min),
                column(Align::Center),
                column(Align::Max),
            ])
            .show(ui, |t| {
                let heads = t.header(|r| [(); 3].map(|()| r.head("Head").expect("a head").rect));
                let row = t.row().show(|r| {
                    [(); 3].map(|()| {
                        let cell = r.cell(|ui| ui.add(Badge::new("Badge")).rect);
                        cell.expect("a cell").inner
                    })
                });
                (heads.response.rect.left(), [heads.inner, row.inner])
            })
            .inner
    };
    let ((left, rows), ..) = pass(&ctx, Vec::new(), show);
    for [min, center, max] in rows {
        assert!((min.left() - (left + 8.0)).abs() < 0.05, "{min:?}");
        assert!(
            (center.center().x - (left + 300.0)).abs() < 0.05,
            "{center:?}"
        );
        assert!((max.right() - (left + 592.0)).abs() < 0.05, "{max:?}");
    }
}

/// Room without an end gives a table the width its columns need, also
/// after the pass that measures them.
#[test]
fn unbounded_room_gives_the_columns_their_content() {
    let ctx = context(Style::nova());
    let show = |ui: &mut egui::Ui| {
        ui.set_max_width(f32::INFINITY);
        let shown = Table::new()
            .columns([Column::auto(), Column::remainder()])
            .show(ui, |t| {
                let row = t.row().show(|r| {
                    for width in [20.0, 50.0] {
                        r.cell(|ui| {
                            ui.allocate_response(Vec2::new(width, 10.0), egui::Sense::hover());
                        });
                    }
                });
                row.response.rect.width()
            });
        (shown.response.rect.width(), shown.inner)
    };
    for _ in 0..2 {
        let (widths, ..) = pass(&ctx, Vec::new(), show);
        assert_eq!(widths, (36.0 + 66.0, 36.0 + 66.0));
    }
}

/// A checkbox column has no padding to the right of its content.
#[test]
fn checkbox_column_drops_the_right_padding() {
    let ctx = context(Style::nova());
    let show = |ui: &mut egui::Ui| {
        Table::new()
            .columns([Column::checkbox(), Column::remainder()])
            .show(ui, |t| {
                t.row().show(|r| {
                    let cell = r.cell(|ui| {
                        ui.allocate_response(Vec2::splat(16.0), egui::Sense::hover());
                    });
                    r.text("Text");
                    cell.expect("a cell").response.rect.width()
                })
            })
            .inner
            .inner
    };
    let (width, ..) = pass(&ctx, Vec::new(), show);
    assert_eq!(width, 24.0);
}

#[test]
fn wide_table_scrolls_sideways() {
    let ctx = context(Style::nova());
    let show = |ui: &mut egui::Ui| {
        let shown = Table::new()
            .columns([
                Column::exact(300.0),
                Column::exact(300.0),
                Column::exact(300.0),
            ])
            .show(ui, |t| {
                let head = t.header(|r| ["A", "B", "C"].map(|text| r.head(text).is_some()));
                let row = t
                    .row()
                    .show(|r| ["1", "2", "3"].map(|text| r.text(text).is_some()));
                [head.response.rect, row.response.rect]
            });
        (shown.response.rect, shown.inner)
    };
    pass(&ctx, Vec::new(), show);
    let ((table, [head, row]), ..) = pass(&ctx, Vec::new(), show);
    assert_eq!(table.width(), 640.0);
    assert_eq!(table.height(), 41.0 + 36.0);
    assert_eq!([head.width(), row.width()], [900.0, 900.0]);
    assert_eq!([head.left(), row.left()], [table.left(); 2]);
    // The wheel scrolls head and row together, to the table's end.
    let wheel = vec![
        egui::Event::PointerMoved(row.left_center() + Vec2::new(50.0, 0.0)),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::new(-500.0, 0.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        },
    ];
    pass(&ctx, wheel, show);
    for _ in 0..60 {
        pass(&ctx, Vec::new(), show);
    }
    let ((table, [head, row]), ..) = pass(&ctx, Vec::new(), show);
    assert!((head.right() - table.right()).abs() < 0.1, "{head:?}");
    assert_eq!(head.left(), row.left());
}

fn row_of(cells: usize) {
    let ctx = context(Style::nova());
    pass(&ctx, Vec::new(), |ui| {
        Table::new()
            .columns([Column::auto(), Column::auto()])
            .show(ui, |t| {
                t.row().show(|r| {
                    for _ in 0..cells {
                        r.text("Text");
                    }
                });
            });
    });
}

#[test]
fn right_cell_count_does_not_panic() {
    row_of(2);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "a table row fills its 2 columns, this one filled 1")]
fn wrong_cell_count_panics_in_debug() {
    row_of(1);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "a table row fills its 2 columns, this one filled 3")]
fn too_many_cells_panic_in_debug() {
    row_of(3);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "a table's parts come in the order header, rows, footer")]
fn parts_out_of_order_panic_in_debug() {
    let ctx = context(Style::nova());
    pass(&ctx, Vec::new(), |ui| {
        Table::new().columns([Column::auto()]).show(ui, |t| {
            t.footer(|r| r.text("Footer").is_some());
            t.row().show(|r| r.text("Row").is_some());
        });
    });
}

#[test]
fn still_table_takes_one_pass() {
    let ctx = context(Style::nova());
    let (_, passes, _) = pass(&ctx, Vec::new(), demo);
    assert_eq!(passes, 2, "the first frame measures, then shows");
    for frame in 2..5 {
        let (_, passes, repaint) = pass(&ctx, Vec::new(), demo);
        assert_eq!(passes, 1, "frame {frame}");
        assert_eq!(repaint, Duration::MAX, "frame {frame}");
    }
}

/// The columns of two tables in one `Ui` do not mix.
#[test]
fn two_tables_with_salts() {
    let ctx = context(Style::nova());
    let one = |ui: &mut egui::Ui, salt: &str, text: &str| {
        Table::new()
            .id_salt(salt)
            .columns([Column::auto(), Column::remainder()])
            .show(ui, |t: &mut TableUi<'_>| {
                let row = t.row().show(|r| {
                    let first = r.cell(|ui| ui.label(text));
                    r.text("Rest");
                    first.expect("a cell").response.rect.width()
                });
                row.inner
            })
            .inner
    };
    let show = |ui: &mut egui::Ui| [one(ui, "a", "A much longer text"), one(ui, "b", "B")];
    let (first, ..) = pass(&ctx, Vec::new(), show);
    let (second, passes, _) = pass(&ctx, Vec::new(), show);
    assert_eq!(first, second);
    assert_eq!(passes, 1);
    assert!(first[0] > first[1] + 50.0, "{first:?}");
}

/// A spanning cell wider than its columns widens the last of them.
#[test]
fn a_span_widens_its_last_column() {
    let ctx = context(Style::nova());
    let show = |ui: &mut egui::Ui| {
        Table::new()
            .columns([Column::auto(), Column::auto(), Column::remainder()])
            .show(ui, |t| {
                let widths = t.row().show(|r| {
                    [(); 3].map(|()| {
                        let cell = r.cell(|ui| {
                            ui.allocate_response(Vec2::new(20.0, 10.0), egui::Sense::hover());
                        });
                        cell.expect("a cell").response.rect.width()
                    })
                });
                t.footer(|r| {
                    r.cell_span(2, |ui| {
                        ui.allocate_response(Vec2::new(200.0, 10.0), egui::Sense::hover());
                    });
                    r.text("Rest");
                });
                widths.inner
            })
            .inner
    };
    let (widths, ..) = pass(&ctx, Vec::new(), show);
    assert_eq!(widths, [36.0, 216.0 - 36.0, 640.0 - 216.0]);
}

/// A widget that fills its cell takes the column's width and does not
/// widen the column pass by pass.
#[test]
fn a_filling_widget_keeps_the_columns() {
    let ctx = context(Style::nova());
    let show = |ui: &mut egui::Ui| {
        Table::new()
            .columns([Column::auto(), Column::auto()])
            .show(ui, |t| {
                t.row().show(|r| {
                    let filled = r.cell(|ui| {
                        let width = if ui.is_sizing_pass() {
                            50.0
                        } else {
                            ui.available_width()
                        };
                        ui.allocate_response(Vec2::new(width, 10.0), egui::Sense::hover());
                        width
                    });
                    r.cell(|ui| {
                        ui.allocate_response(Vec2::new(50.0, 10.0), egui::Sense::hover());
                    });
                    filled.expect("a cell").inner
                })
            })
            .inner
            .inner
    };
    for _ in 0..3 {
        let (width, ..) = pass(&ctx, Vec::new(), show);
        assert_eq!(width, 320.0 - 16.0);
    }
}

/// A table `room` wide of a text, `widget` in `column` and a text: the
/// widths of the table, its row, the widget's cell and the widget.
fn beside_texts(
    ctx: &egui::Context,
    room: f32,
    column: Column,
    mut widget: impl FnMut(&mut egui::Ui) -> f32,
) -> [f32; 4] {
    let (widths, ..) = pass(ctx, Vec::new(), |ui| {
        ui.set_max_width(room);
        let shown = Table::new()
            .columns([Column::auto(), column.clone(), Column::auto()])
            .show(ui, |t| {
                t.row().show(|r| {
                    r.text("INV001");
                    let cell = r.cell(&mut widget).expect("a cell");
                    r.text("$250.00");
                    [cell.response.rect.width(), cell.inner]
                })
            });
        let row = shown.inner;
        let [cell, widget] = row.inner;
        [
            shown.response.rect.width(),
            row.response.rect.width(),
            cell,
            widget,
        ]
    });
    widths
}

/// The columns a widget is tried in: each width and each alignment.
fn widget_columns() -> [Column; 4] {
    [
        Column::auto(),
        Column::remainder(),
        Column::auto().align(Align::Center),
        Column::remainder().align(Align::Max),
    ]
}

/// A `w-full` widget asks for no width: with a `Progress` the column is as
/// wide as with an empty cell. The widget fills it, and both follow the
/// room.
#[test]
fn a_progress_fills_its_column_and_does_not_widen_it() {
    for column in widget_columns() {
        let ctx = context(Style::nova());
        for room in [640.0, 640.0, 400.0, 600.0] {
            let empty = beside_texts(&context(Style::nova()), room, column.clone(), |_| 0.0);
            let [table, row, cell, bar] = beside_texts(&ctx, room, column.clone(), |ui| {
                ui.add(Progress::new(0.5)).rect.width()
            });
            assert_eq!([table, row, cell], empty[..3], "{column:?} in {room}");
            assert_eq!(row, room, "{column:?}");
            assert!((bar - (cell - 16.0)).abs() < 0.1, "{column:?}: {bar}");
        }
    }
}

/// Filling widgets with a smallest width of their own (a slider's thumb, a
/// field's padding) fill the cell too, and the table stays in its room.
#[test]
fn filling_widgets_keep_the_table_in_its_room() {
    let slider = |ui: &mut egui::Ui| ui.add(Slider::new(&mut 50.0, 0.0..=100.0)).rect.width();
    let input = |ui: &mut egui::Ui| {
        let mut text = String::from("Text");
        ui.add(Input::new(&mut text).max_width(f32::INFINITY))
            .rect
            .width()
    };
    let egui_field = |ui: &mut egui::Ui| {
        let mut text = String::from("Text");
        ui.add(egui::TextEdit::singleline(&mut text).desired_width(f32::INFINITY))
            .rect
            .width()
    };
    for (name, widget) in [
        ("slider", slider as fn(&mut egui::Ui) -> f32),
        ("input", input),
        ("egui field", egui_field),
    ] {
        for column in widget_columns() {
            let ctx = context(Style::nova());
            for room in [640.0, 400.0, 600.0] {
                let [table, row, cell, width] = beside_texts(&ctx, room, column.clone(), widget);
                assert_eq!([table, row], [room; 2], "{name} in {column:?}");
                assert!(
                    (width - (cell - 16.0)).abs() < 0.1,
                    "{name} in {column:?}: {width} in {cell}"
                );
            }
        }
    }
}

/// An `Input` has a default width and asks for it, also after a narrow
/// window.
#[test]
fn an_input_asks_for_its_width() {
    let input = |ui: &mut egui::Ui| ui.add(Input::new(&mut String::new())).rect.width();
    let ctx = context(Style::nova());
    let (own, ..) = pass(&ctx, Vec::new(), input);
    for room in [200.0, 640.0, 200.0] {
        let [table, row, cell, width] = beside_texts(&ctx, room, Column::auto(), input);
        assert_eq!(table, room);
        assert!(row >= own, "{row}");
        assert_eq!(width, own);
        assert!(cell + 0.1 >= own + 16.0, "{cell}");
    }
}

/// Content that took a filling widget's place is aligned as its column.
#[test]
fn content_after_a_filling_widget_is_aligned() {
    let ctx = context(Style::nova());
    let show = |busy: bool| {
        move |ui: &mut egui::Ui| {
            Table::new()
                .columns([Column::exact(200.0).align(Align::Max)])
                .show(ui, |t| {
                    t.row().show(|r| {
                        let cell = r.cell(|ui| {
                            if busy {
                                ui.add(Progress::new(0.5)).rect
                            } else {
                                ui.add(Badge::new("Done")).rect
                            }
                        });
                        let cell = cell.expect("a cell");
                        cell.response.rect.right() - cell.inner.right()
                    })
                })
                .inner
                .inner
        }
    };
    pass(&ctx, Vec::new(), show(true));
    let (gap, ..) = pass(&ctx, Vec::new(), show(false));
    assert!((gap - 8.0).abs() < 0.05, "{gap}");
}

/// A text that turns into a field, as for editing in place, gives the
/// field the width it asks for.
#[test]
fn a_field_in_place_of_a_text_gets_its_width() {
    let ctx = context(Style::nova());
    let input = |ui: &mut egui::Ui| ui.add(Input::new(&mut String::new())).rect.width();
    let (own, ..) = pass(&ctx, Vec::new(), input);
    let show = |edit: bool| {
        move |ui: &mut egui::Ui| {
            Table::new()
                .columns([Column::auto().align(Align::Max), Column::remainder()])
                .show(ui, |t| {
                    t.row().show(|r| {
                        let width = if edit {
                            r.cell(input).expect("a cell").inner
                        } else {
                            r.text("Name").expect("a text").rect.width()
                        };
                        r.text("Rest");
                        width
                    })
                })
                .inner
                .inner
        }
    };
    pass(&ctx, Vec::new(), show(false));
    pass(&ctx, Vec::new(), show(true));
    let (width, ..) = pass(&ctx, Vec::new(), show(true));
    assert_eq!(width, own);
}

/// What a cell shows: a name for messages, and the widget.
type Shown = (&'static str, fn(&mut egui::Ui) -> f32);

const BADGE: Shown = ("badge", |ui| ui.add(Badge::new("Paid")).rect.width());
const LONG_BADGE: Shown = ("long badge", |ui| {
    ui.add(Badge::new("Waiting for the bank's answer"))
        .rect
        .width()
});
const INPUT: Shown = ("input", |ui| {
    ui.add(Input::new(&mut String::new())).rect.width()
});
const TEXTAREA: Shown = ("textarea", |ui| {
    ui.add(Textarea::new(&mut String::new())).rect.width()
});
const SELECT: Shown = ("select", |ui| {
    ui.add(Select::new(
        "state",
        &mut 0,
        &["Paid", "Waiting for the bank"],
    ))
    .rect
    .width()
});
const TWO_BUTTONS: Shown = ("row of two buttons", |ui| {
    layout::row(ui, 8.0, |ui| {
        let edit = ui.add(Button::new("Edit"));
        edit.rect.union(ui.add(Button::new("Delete")).rect).width()
    })
});
const PROGRESS: Shown = ("progress", |ui| ui.add(Progress::new(0.5)).rect.width());
const BADGE_PROGRESS: Shown = ("badge and progress", |ui| {
    ui.add(Badge::new("Paid"));
    ui.add(Progress::new(0.5)).rect.width()
});
const LONG_BADGE_PROGRESS: Shown = ("long badge and progress", |ui| {
    ui.add(Badge::new("Waiting for the bank's answer"));
    ui.add(Progress::new(0.5)).rect.width()
});
const PROGRESS_BADGE: Shown = ("progress and badge", |ui| {
    ui.add(Progress::new(0.5));
    ui.add(Badge::new("50 %")).rect.width()
});
const ROW_PROGRESS_BADGE: Shown = ("row of progress and badge", |ui| {
    layout::row(ui, 8.0, |ui| (PROGRESS_BADGE.1)(ui))
});
const STACK_PROGRESS_BADGE: Shown = ("stack of progress and badge", |ui| {
    layout::vstack(ui, 4.0, |ui| {
        ui.add(Progress::new(0.5));
        ui.add(Badge::new("Waiting for the bank")).rect.width()
    })
});
const STACK_INPUT: Shown = ("stack of an input", |ui| {
    layout::vstack(ui, 4.0, |ui| (INPUT.1)(ui))
});
const TWO_INPUTS: Shown = ("two inputs", |ui| {
    let field = |ui: &mut egui::Ui| ui.add(Input::new(&mut String::new()).max_width(90.0)).rect;
    let from = field(ui);
    from.union(field(ui)).width()
});
const WRAPPING_BUTTONS: Shown = ("wrapping row of two buttons", |ui| {
    layout::wrap_row(ui, 8.0, |ui| {
        let edit = ui.add(Button::new("Edit"));
        edit.rect.union(ui.add(Button::new("Delete")).rect).width()
    })
});
const SPACE_BETWEEN: Shown = ("space between", |ui| {
    layout::space_between(
        ui,
        |ui| {
            ui.add(Badge::new("Waiting"));
        },
        |ui| {
            ui.add(Button::new("Delete"));
        },
    );
    ui.min_rect().width()
});
const NARROWED_INPUT: Shown = ("input in a narrowed room", |ui| {
    ui.set_max_width(100.0);
    (INPUT.1)(ui)
});
const NARROWED_PROGRESS: Shown = ("progress in a narrowed room", |ui| {
    ui.set_max_width(100.0);
    (PROGRESS.1)(ui)
});
const COLUMNS: Shown = ("ui.columns", |ui| {
    ui.columns(2, |ui| {
        ui[0].label("A");
        ui[1].label("B");
    });
    ui.min_rect().width()
});
const RIGHT_TO_LEFT: Shown = ("right to left", |ui| {
    let layout = egui::Layout::right_to_left(Align::Center);
    ui.with_layout(layout, |ui| {
        let delete = ui.add(Button::new("Delete"));
        delete.rect.union(ui.add(Button::new("Edit")).rect).width()
    })
    .inner
});
const PROGRESS_BAR: Shown = ("egui progress bar", |ui| {
    ui.add(egui::ProgressBar::new(0.5)).rect.width()
});
const FIELD_BADGE: Shown = ("egui field and badge", |ui| {
    let mut text = String::new();
    ui.add(egui::TextEdit::singleline(&mut text).desired_width(f32::INFINITY));
    ui.add(Badge::new("Paid")).rect.width()
});
const ALERT: Shown = ("alert", |ui| {
    let alert = Alert::new().show(ui, |ui| {
        ui.add(AlertTitle::new("The bank is closed"));
    });
    alert.response.rect.width()
});

const WAITING_BADGE: Shown = ("badge as wide as a button", |ui| {
    ui.add(Badge::new("Waiting for")).rect.width()
});
const SHORT_ALERT: Shown = ("short alert", |ui| alert(ui, "Closed"));
const LONG_ALERT: Shown = ("long alert", |ui| alert(ui, "The bank is closed on Monday"));
const SHORT_CARD: Shown = ("short card", |ui| card(ui, "Closed"));
const LONG_CARD: Shown = ("long card", |ui| card(ui, "The bank is closed on Monday"));
const SHORT_FIELD: Shown = ("short field", |ui| field(ui, "Closed"));
const LONG_FIELD: Shown = ("long field", |ui| field(ui, "The bank is closed on Monday"));

fn alert(ui: &mut egui::Ui, text: &str) -> f32 {
    let alert = Alert::new().show(ui, |ui| {
        ui.add(AlertTitle::new(text));
    });
    alert.response.rect.width()
}

fn card(ui: &mut egui::Ui, text: &str) -> f32 {
    let card = Card::new().show(ui, |ui| ui.label(text));
    card.rect.width()
}

fn field(ui: &mut egui::Ui, text: &str) -> f32 {
    let field = Field::new().horizontal().show(ui, |ui| {
        ui.add(FieldLabel::new(text));
        ui.add(Badge::new("Paid"));
    });
    field.response.rect.width()
}

/// Contents that compute a width from the room of their cell.
const FROM_THE_ROOM: [Shown; 6] = [
    ("input beside a unit", |ui| {
        let width = ui.available_width() - 40.0;
        let input = ui.add(Input::new(&mut String::new()).max_width(width));
        input.rect.union(ui.label("kg").rect).width()
    }),
    ("progress over half the room", |ui| {
        let width = ui.available_width() * 0.5;
        ui.add(Progress::new(0.5).desired_width(width)).rect.width()
    }),
    ("egui progress bar over half the room", |ui| {
        let width = ui.available_width() * 0.5;
        ui.add(egui::ProgressBar::new(0.5).desired_width(width))
            .rect
            .width()
    }),
    ("progress in a room less 20", |ui| {
        ui.set_max_width((ui.available_width() - 20.0).max(0.0));
        (PROGRESS.1)(ui)
    }),
    ("progress in half the room", |ui| {
        ui.set_max_width(ui.available_width() * 0.5);
        (PROGRESS.1)(ui)
    }),
    ("input in half the room", |ui| {
        ui.set_max_width(ui.available_width() * 0.5);
        (INPUT.1)(ui)
    }),
];

/// Every content above.
const CONTENTS: [Shown; 24] = [
    WRAPPING_BUTTONS,
    SPACE_BETWEEN,
    BADGE,
    LONG_BADGE,
    INPUT,
    TEXTAREA,
    SELECT,
    TWO_BUTTONS,
    PROGRESS,
    BADGE_PROGRESS,
    LONG_BADGE_PROGRESS,
    PROGRESS_BADGE,
    ROW_PROGRESS_BADGE,
    STACK_PROGRESS_BADGE,
    STACK_INPUT,
    TWO_INPUTS,
    NARROWED_INPUT,
    NARROWED_PROGRESS,
    COLUMNS,
    RIGHT_TO_LEFT,
    PROGRESS_BAR,
    FIELD_BADGE,
    ALERT,
    ("nothing", |_| 0.0),
];

/// The rooms and the alignments a content is tried in: a table wider than
/// its room, and one with room left.
fn places() -> impl Iterator<Item = (f32, Column)> {
    [120.0, 640.0].into_iter().flat_map(|room| {
        [Align::Min, Align::Max].map(move |align| (room, Column::auto().align(align)))
    })
}

fn near(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.1)
}

/// A cell whose widget is replaced by another looks as in a new table in
/// the frame after the change.
#[test]
fn a_widget_in_place_of_another_gets_its_width() {
    let mut wrong = Vec::new();
    for (from, to) in [
        (BADGE, INPUT),
        (BADGE, TEXTAREA),
        (BADGE, SELECT),
        (BADGE, TWO_BUTTONS),
        (BADGE, LONG_BADGE),
        (BADGE, PROGRESS),
        (BADGE, PROGRESS_BADGE),
        (BADGE, ROW_PROGRESS_BADGE),
        (BADGE, STACK_INPUT),
        (BADGE, WRAPPING_BUTTONS),
        (BADGE, SPACE_BETWEEN),
        (WAITING_BADGE, WRAPPING_BUTTONS),
        (BADGE, SHORT_ALERT),
        (BADGE, SHORT_CARD),
        (BADGE, SHORT_FIELD),
        (SHORT_ALERT, LONG_ALERT),
        (LONG_ALERT, SHORT_ALERT),
        (SHORT_CARD, LONG_CARD),
        (LONG_CARD, SHORT_CARD),
        (SHORT_FIELD, LONG_FIELD),
        (LONG_FIELD, SHORT_FIELD),
        (SHORT_ALERT, LONG_CARD),
        (BADGE, TWO_INPUTS),
        (BADGE, NARROWED_INPUT),
        (BADGE, NARROWED_PROGRESS),
        (BADGE, STACK_PROGRESS_BADGE),
        (BADGE, ALERT),
        (PROGRESS, STACK_INPUT),
        (PROGRESS, ALERT),
        (INPUT, BADGE),
        (INPUT, SELECT),
        (LONG_BADGE, TWO_BUTTONS),
        (PROGRESS, BADGE),
        (PROGRESS, LONG_BADGE),
        (PROGRESS, INPUT),
        (PROGRESS, TEXTAREA),
        (PROGRESS, SELECT),
        (PROGRESS, TWO_BUTTONS),
        (BADGE_PROGRESS, LONG_BADGE_PROGRESS),
        (LONG_BADGE_PROGRESS, BADGE_PROGRESS),
        (PROGRESS_BAR, LONG_BADGE),
        (RIGHT_TO_LEFT, INPUT),
    ] {
        for (room, column) in places() {
            let what = format!("{} to {} in {room}, {column:?}", from.0, to.0);
            let new = context(Style::nova());
            beside_texts(&new, room, column.clone(), to.1);
            let new = beside_texts(&new, room, column.clone(), to.1);
            let ctx = context(Style::nova());
            for _ in 0..3 {
                beside_texts(&ctx, room, column.clone(), from.1);
            }
            let changed = beside_texts(&ctx, room, column.clone(), to.1);
            let later = beside_texts(&ctx, room, column.clone(), to.1);
            if !near(later, new) {
                wrong.push(format!("{what}: {changed:?}, {later:?}, new {new:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// egui's layouts that take the room they get give no width of their own:
/// they fill the cell, and the column is never narrower than what they
/// hold.
#[test]
fn an_egui_layout_that_fills_stays_in_its_cell() {
    for from in [None, Some(BADGE), Some(LONG_BADGE), Some(INPUT)] {
        for to in [COLUMNS, RIGHT_TO_LEFT, PROGRESS_BAR] {
            for (room, column) in places() {
                let ctx = context(Style::nova());
                // Its two columns need more than the gap between them.
                if to.0 == COLUMNS.0 && room == 120.0 {
                    continue;
                }
                for from in from.iter().flat_map(|from| [from; 3]) {
                    beside_texts(&ctx, room, column.clone(), from.1);
                }
                for _ in 0..2 {
                    beside_texts(&ctx, room, column.clone(), to.1);
                }
                let [_, row, cell, width] = beside_texts(&ctx, room, column.clone(), to.1);
                let what = format!("{from:?} to {} in {room}, {column:?}", to.0);
                assert!(width <= cell - 16.0 + 0.1, "{what}: {width} in {cell}");
                assert!(width > 30.0, "{what}: {width}");
                assert!(row <= 640.0, "{what}: {row}");
            }
        }
    }
}

/// No content keeps a table busy: from the third frame on, from the
/// fourth for `space_between`, each frame has one pass and asks for no
/// repaint, also where a column of an exact width is too narrow for it.
#[test]
fn no_content_keeps_a_table_busy() {
    let exact = |align| (640.0, Column::exact(60.0).align(align));
    let places = || places().chain([Align::Min, Align::Max].map(exact));
    let mut busy = Vec::new();
    for content in CONTENTS {
        for (room, column) in places() {
            if content.0 == COLUMNS.0 && room == 120.0 {
                continue;
            }
            let ctx = context(Style::nova());
            // A text field asks for repaints on its own.
            let mut alone = |ui: &mut egui::Ui| content.1(ui);
            for _ in 0..3 {
                pass(&ctx, Vec::new(), &mut alone);
            }
            let (_, _, own_delay) = pass(&ctx, Vec::new(), &mut alone);
            // The width of a side that `space_between` places at the end
            // costs a pass of its own.
            let settled = if content.0 == SPACE_BETWEEN.0 { 4 } else { 3 };
            let mut show = |ui: &mut egui::Ui| {
                ui.set_max_width(room);
                Table::new()
                    .columns([Column::auto(), column.clone(), Column::auto()])
                    .show(ui, |t| {
                        let row = t.row().show(|r| {
                            r.text("INV001");
                            r.cell(content.1);
                            r.text("$250.00");
                        });
                        row.response.rect.width()
                    })
                    .inner
            };
            pass(&ctx, Vec::new(), &mut show);
            for frame in 2..6 {
                let (_, passes, delay) = pass(&ctx, Vec::new(), &mut show);
                if frame >= settled && (passes != 1 || delay < own_delay) {
                    let name = content.0;
                    let cause = ctx.repaint_causes();
                    busy.push(format!(
                        "{name} in {room}, {column:?}, frame {frame}: {passes} {delay:?} {cause:?}"
                    ));
                }
            }
        }
    }
    assert!(busy.is_empty(), "{busy:#?}");
}

/// A width that content computes from the room of its cell settles in the
/// first frames, at a width the table's room explains.
#[test]
fn content_that_reads_its_room_comes_to_rest() {
    let mut wrong = Vec::new();
    for content in FROM_THE_ROOM {
        for room in [120.0, 640.0] {
            for align in [Align::Min, Align::Center, Align::Max] {
                for column in [Column::auto(), Column::exact(60.0)] {
                    let column = column.align(align);
                    let ctx = context(Style::nova());
                    let show = |frame: usize| {
                        let mut widths = [0.0; 2];
                        let (_, passes, delay) = pass(&ctx, Vec::new(), |ui| {
                            ui.set_max_width(room);
                            Table::new()
                                .columns([Column::auto(), column.clone(), Column::auto()])
                                .show(ui, |t| {
                                    t.row().show(|r| {
                                        r.text("INV001");
                                        let cell = r.cell(content.1).expect("a cell");
                                        widths = [cell.response.rect.width(), cell.inner];
                                        r.text("$250.00");
                                    });
                                });
                        });
                        let rests =
                            frame < 3 || (passes == 1 && delay > Duration::from_millis(100));
                        (widths, rests)
                    };
                    let mut first = None;
                    let mut busy = 0;
                    let mut moved = 0;
                    let mut last = [0.0; 2];
                    for frame in 1..=120 {
                        let (widths, rests) = show(frame);
                        busy += usize::from(!rests);
                        if frame >= 3 {
                            moved += usize::from(*first.get_or_insert(widths) != widths);
                        }
                        last = widths;
                    }
                    if busy > 0 || moved > 0 || last[0] > room + 40.0 {
                        let name = content.0;
                        wrong.push(format!(
                            "{name} in {room}, {column:?}: {busy} busy, {moved} moved, {last:?}"
                        ));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// `Ui::columns` in a column that takes the rest keeps the table in its
/// room, also where a field in it gets less than it asks for.
#[test]
fn egui_columns_with_fields_stay_in_the_remainder() {
    let ctx = context(Style::nova());
    for _ in 0..4 {
        let [table, row, ..] = beside_texts(&ctx, 640.0, Column::remainder(), |ui| {
            ui.columns(2, |ui| {
                for ui in ui {
                    ui.add(Input::new(&mut String::new()));
                }
            });
            0.0
        });
        assert_eq!([table, row], [640.0; 2]);
    }
}

/// A slider that is dragged beside a text of its value follows the pointer:
/// no pass gives the app another value while the cell learns its width.
#[test]
fn a_dragged_slider_beside_its_value_does_not_jump() {
    let ctx = context(Style::nova());
    let mut value = 0.0;
    let mut show = |events: Vec<egui::Event>| {
        let mut rect = Rect::NOTHING;
        let mut values = Vec::new();
        pass(&ctx, events, |ui| {
            Table::new()
                .columns([Column::exact(200.0), Column::auto()])
                .show(ui, |t| {
                    t.row().show(|r| {
                        r.cell(|ui| {
                            ui.label(format!("{value:.3}"));
                            rect = ui.add(Slider::new(&mut value, 0.0..=100.0)).rect;
                            values.push(value);
                        });
                        r.text("Rest");
                    });
                });
        });
        (rect, values)
    };
    for _ in 0..4 {
        show(Vec::new());
    }
    let (start, _) = show(Vec::new());
    let at = |x: f32| start.left_center() + Vec2::new(x, 0.0);
    let button = |pressed, x| egui::Event::PointerButton {
        pos: at(x),
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    show(vec![egui::Event::PointerMoved(at(20.0))]);
    show(vec![button(true, 20.0)]);
    let mut all = Vec::new();
    for step in 1..20_u8 {
        let x = 20.0 + 4.0 * f32::from(step);
        all.extend(show(vec![egui::Event::PointerMoved(at(x))]).1);
    }
    all.extend(show(vec![button(false, 96.0)]).1);
    for _ in 0..3 {
        all.extend(show(Vec::new()).1);
    }
    for pair in all.windows(2) {
        assert!((pair[1] - pair[0]).abs() < 12.0, "{all:?}");
    }
    assert!(all.last() > Some(&20.0), "{all:?}");
}

/// A click on a slider beside a text of its value sets the value of the
/// place clicked: the cell is not measured before the release is handled. The
/// release asks for the frame that measures.
#[test]
fn a_click_beside_a_text_that_follows_it_lands() {
    for (room, column) in places() {
        let ctx = context(Style::nova());
        let mut value = 0.0;
        let mut show = |events: Vec<egui::Event>| {
            let mut rect = Rect::NOTHING;
            let (_, _, delay) = pass(&ctx, events, |ui| {
                ui.set_max_width(room);
                Table::new()
                    .columns([Column::exact(200.0), column.clone()])
                    .show(ui, |t| {
                        t.row().show(|r| {
                            r.cell(|ui| {
                                ui.label(format!("{value:06.2}"));
                                rect = ui.add(Slider::new(&mut value, 0.0..=100.0)).rect;
                            });
                            r.text("A text beside it");
                        });
                    });
            });
            (rect, delay, value)
        };
        for _ in 0..5 {
            show(Vec::new());
        }
        let pos = show(Vec::new()).0.lerp_inside(Vec2::new(0.3, 0.5));
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        show(vec![egui::Event::PointerMoved(pos)]);
        show(vec![press(true)]);
        show(Vec::new());
        let (_, _, down) = show(Vec::new());
        let (_, delay, _) = show(vec![press(false)]);
        for _ in 0..4 {
            show(Vec::new());
        }
        let (_, _, value) = show(Vec::new());
        let what = format!("{room}, {column:?}");
        assert!((value - 30.0).abs() < 5.0, "{what}: {value}");
        // The slider moves a little with the width of the text.
        assert!((value - down).abs() < 1.0, "{what}: {value} after {down}");
        assert_eq!(delay, Duration::ZERO, "{what}: the release measures next");
    }
}

/// The text of an Input that is too long for it stays where it is while the
/// user types, as in an Input outside a table.
#[test]
fn text_in_a_narrow_column_does_not_jump() {
    let start = |column: Option<Column>, room: f32, wide: f32, keys: &[(egui::Key, u8)]| {
        let ctx = context(Style::nova());
        let mut text = "A text that is much longer than its field is wide. ".repeat(3);
        let mut asks = true;
        let mut show = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut field = |ui: &mut egui::Ui| {
                let response = ui.add(Input::new(&mut text).max_width(wide));
                if std::mem::take(&mut asks) {
                    response.request_focus();
                }
            };
            let out = common::Output(ctx.run_ui(input, |ui| {
                if let Some(column) = &column {
                    ui.set_max_width(room);
                    Table::new().columns([column.clone()]).show(ui, |t| {
                        t.row().show(|r| drop(r.cell(&mut field)));
                    });
                } else {
                    ui.set_max_width(room - 16.0);
                    field(ui);
                }
            }));
            let text = out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text().contains("much") => Some(t.pos.x),
                _ => None,
            });
            text.expect("the text")
        };
        for _ in 0..5 {
            show(vec![]);
        }
        for &(key, times) in keys {
            for _ in 0..times {
                show(common::key(key));
            }
        }
        let before = show(vec![]);
        let mut ways = vec![];
        for _ in 0..4 {
            show(vec![egui::Event::Text("x".to_owned())]);
            for _ in 0..3 {
                ways.push(show(vec![]) - before);
            }
        }
        ways
    };
    // Near the end, and in the middle at the right edge.
    let places = [
        &[(egui::Key::ArrowLeft, 8)][..],
        &[(egui::Key::Home, 1), (egui::Key::ArrowRight, 50)],
    ];
    let columns = [
        (Column::exact(140.0), 140.0, 280.0),
        (Column::exact(140.0), 140.0, f32::INFINITY),
        (Column::remainder(), 400.0, f32::INFINITY),
    ];
    let cases = columns.iter().flat_map(|c| places.map(|p| (c, p)));
    let jumps = cases.map(|((column, room, wide), keys)| {
        let what = format!("{room}, {wide}, {keys:?}");
        let alone = start(None, *room, *wide, keys);
        let table = start(Some(column.clone()), *room, *wide, keys);
        let far = |(table, alone): (&f32, &f32)| (table - alone).abs();
        (what, table.iter().zip(&alone).map(far).fold(0.0, f32::max))
    });
    let jumps: Vec<_> = jumps.collect();
    assert!(jumps.iter().all(|jump| jump.1 < 1.0), "{jumps:?}");
}

/// A text beside the Input it follows gets its width while the user types, and
/// the table rests after that.
#[test]
fn a_text_beside_its_input_gets_its_width_while_typing() {
    let ctx = context(Style::nova());
    let mut text = String::new();
    let mut asks = true;
    let mut show = |ctx: &egui::Context, events: Vec<egui::Event>| {
        let (width, _, delay) = pass(ctx, events, |ui| {
            let columns = [Column::auto(), Column::auto(), Column::remainder()];
            let row = Table::new().columns(columns).show(ui, |t| {
                t.row().show(|r| {
                    let cell = r.cell(|ui| {
                        let field = ui.add(Input::new(&mut text).max_width(80.0));
                        if std::mem::take(&mut asks) {
                            field.request_focus();
                        }
                        ui.label(&text);
                    });
                    r.text("A text");
                    r.text("The rest");
                    cell.expect("a cell").response.rect.width()
                })
            });
            row.inner.inner
        });
        (width, delay)
    };
    for _ in 0..5 {
        show(&ctx, vec![]);
    }
    let narrow = show(&ctx, vec![]).0;
    for _ in 0..12 {
        show(&ctx, vec![egui::Event::Text("m".to_owned())]);
    }
    for _ in 0..3 {
        show(&ctx, vec![]);
    }
    let (width, delay) = show(&ctx, vec![]);
    assert!(delay > Duration::ZERO, "no rest");
    let new = context(Style::nova());
    let wide = (0..5).map(|_| show(&new, vec![]).0).last();
    assert!(width > narrow + 40.0, "{width}, before {narrow}");
    assert_eq!(Some(width), wide);
}

/// A Slider in place of a Progress, which paints no text either and fills its
/// cell too, gets a column of its own width.
#[test]
fn a_slider_in_place_of_a_progress_gets_its_width() {
    let width = |ctx: &egui::Context, slider: bool| {
        let mut value = 50.0;
        let mut show = || {
            pass(ctx, vec![], |ui| {
                ui.set_max_width(120.0);
                let row = Table::new()
                    .columns([Column::auto(), Column::auto()])
                    .show(ui, |t| {
                        t.row().show(|r| {
                            let cell = r.cell(|ui| match slider {
                                true => ui.add(Slider::new(&mut value, 0.0..=100.0)),
                                false => ui.add(Progress::new(0.5)),
                            });
                            r.text("A text beside it");
                            cell.expect("a cell").response.rect.width()
                        })
                    });
                row.inner.inner
            })
            .0
        };
        (0..5).map(|_| show()).last()
    };
    for slider in [true, false] {
        let ctx = context(Style::nova());
        width(&ctx, !slider);
        let new = context(Style::nova());
        assert_eq!(width(&ctx, slider), width(&new, slider), "{slider}");
    }
}

/// Rows that scroll into view and out of it are the same rows: no frame
/// needs a second pass. A row that changed out of view is measured when it
/// comes back.
#[test]
fn scrolling_a_long_table_takes_one_pass() {
    let ctx = context(Style::nova());
    let show = |events: Vec<egui::Event>, first: &str| {
        pass(&ctx, events, |ui| {
            ui.set_max_height(300.0);
            let scroll = egui::ScrollArea::vertical().show(ui, |ui| {
                Table::new()
                    .columns([Column::auto(), Column::auto()])
                    .show(ui, |t| {
                        let mut width = 0.0;
                        for row in 0..200 {
                            t.row().show(|r| {
                                let cell = r.cell(|ui| {
                                    if row == 0 {
                                        alert(ui, first);
                                    } else {
                                        ui.add(Badge::new(format!("Badge {row}")));
                                    }
                                });
                                width = cell.expect("a cell").response.rect.width();
                                r.text("Rest");
                            });
                        }
                        width
                    })
                    .inner
            });
            (scroll.inner, scroll.state.clamped_offset().y)
        })
    };
    let wheel = |y| {
        vec![
            egui::Event::PointerMoved(egui::pos2(50.0, 100.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, y),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    };
    for _ in 0..4 {
        show(Vec::new(), "Closed");
    }
    let ((before, _), ..) = show(Vec::new(), "Closed");
    let mut twice = 0;
    for _ in 0..60 {
        let (_, passes, _) = show(wheel(-37.0), "Closed");
        twice += usize::from(passes > 1);
    }
    let ((_, offset), ..) = show(Vec::new(), "Closed");
    assert!(offset > 1000.0, "{offset}");
    assert_eq!(twice, 0, "frames of two passes");
    let long = "The bank is closed on Monday and on Tuesday";
    for _ in 0..3 {
        show(Vec::new(), long);
    }
    for _ in 0..90 {
        show(wheel(37.0), long);
    }
    let ((after, offset), ..) = show(Vec::new(), long);
    assert_eq!(offset, 0.0);
    assert!(after > before + 20.0, "{after} after {before}");
}

/// One wheel step of `y` points over a table.
fn wheel(y: f32) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(egui::pos2(50.0, 100.0)),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::new(0.0, y),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        },
    ]
}

/// One frame of 200 rows in a scroll area 300 points high, `cell` in the
/// first column: that column's width, the scroll offset and the passes.
fn long_table(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    mut cell: impl FnMut(&mut egui::Ui, usize),
) -> (f32, f32, usize) {
    let ((width, offset), passes, _) = pass(ctx, events, |ui| {
        ui.set_max_height(300.0);
        let scroll = egui::ScrollArea::vertical().show(ui, |ui| {
            Table::new()
                .columns([Column::auto(), Column::auto()])
                .show(ui, |t| {
                    let mut width = 0.0;
                    for row in 0..200 {
                        t.row().show(|r| {
                            let cell = r.cell(|ui| cell(ui, row));
                            width = cell.expect("a cell").response.rect.width();
                            r.text("Rest");
                        });
                    }
                    width
                })
                .inner
        });
        (scroll.inner, scroll.state.clamped_offset().y)
    });
    (width, offset, passes)
}

/// Content that hides its need and changed before its row was ever in view
/// is measured when the row comes into view.
#[test]
fn a_row_that_changed_before_it_was_seen_gets_its_width() {
    let long = "The bank is closed on Monday and on Tuesday";
    let show = |ctx: &egui::Context, events, text: &str| {
        long_table(ctx, events, |ui, row| {
            if row == 150 {
                alert(ui, text);
            } else {
                ui.add(Badge::new(format!("Badge {row}")));
            }
        })
    };
    let settled = |text: &str| {
        let ctx = context(Style::nova());
        for _ in 0..4 {
            show(&ctx, Vec::new(), text);
        }
        let (width, ..) = show(&ctx, Vec::new(), text);
        (ctx, width)
    };
    let (_, new) = settled(long);
    let (ctx, before) = settled("Closed");
    assert!(new > before + 20.0, "{new} for {before}");
    for _ in 0..3 {
        show(&ctx, Vec::new(), long);
    }
    let mut end = 0.0;
    for _ in 0..70 {
        (_, end, _) = show(&ctx, wheel(-150.0), long);
    }
    let (after, offset, _) = show(&ctx, Vec::new(), long);
    assert!(offset > 5000.0 && offset == end, "at the end: {offset}");
    assert!((after - new).abs() < 0.1, "{after}, new table {new}");
}

/// A filling widget hides its need, so its row is measured once more when it
/// first comes into view, and never again. The steps are small enough that
/// a row is still in view in the frame after it came: one that is not has
/// shown nothing to compare with, and is measured again when it returns.
#[test]
fn a_filling_row_is_measured_once_when_it_comes_into_view() {
    let ctx = context(Style::nova());
    let show = |events| {
        let mut measured = Vec::new();
        let (_, offset, passes) = long_table(&ctx, events, |ui, row| {
            if ui.is_sizing_pass() {
                measured.push(row);
            }
            ui.add(Progress::new(0.4));
        });
        (measured, offset, passes)
    };
    for _ in 0..5 {
        show(Vec::new());
    }
    let mut count = [0; 200];
    let mut end = 0.0;
    for _ in 0..110 {
        let (measured, offset, passes) = show(wheel(-75.0));
        assert!(passes <= 2, "{passes} passes at {offset}");
        assert_eq!(passes > 1, !measured.is_empty(), "at {offset}");
        for row in measured {
            count[row] += 1;
        }
        end = offset;
    }
    assert!(end > 5000.0, "{end}");
    assert!(count.iter().all(|&n| n <= 1), "{count:?}");
    for _ in 0..110 {
        let (measured, offset, passes) = show(wheel(75.0));
        assert_eq!((passes, measured), (1, Vec::new()), "back at {offset}");
        end = offset;
    }
    assert_eq!(end, 0.0);
}

/// A cell that is partly out of view sideways gets its new width also when
/// its content changes in a frame that scrolls: the width is not lost, only
/// found when the table stands still.
#[test]
fn content_that_changes_during_a_sideways_scroll_gets_its_width() {
    let long = "The bank is closed on Monday and on Tuesday and on Friday";
    // The last column's width; the first cell's alert fills it.
    let show = |ctx: &egui::Context, events, text: &str| {
        pass(ctx, events, |ui| {
            let table = Table::new().columns([Column::exact(500.0), Column::auto()]);
            let table = table.show(ui, |t| {
                let mut width = 0.0;
                for text in [text, "The bank is closed on Monday"] {
                    t.row().show(|r| {
                        r.text("Rest");
                        let cell = r.cell(|ui| alert(ui, text));
                        width = cell.expect("a cell").response.rect.width();
                    });
                }
                width
            });
            table.inner
        })
    };
    let settled = |text: &str| {
        let ctx = context(Style::nova());
        for _ in 0..4 {
            show(&ctx, Vec::new(), text);
        }
        let width = show(&ctx, Vec::new(), text).0;
        (ctx, width)
    };
    let (_, new) = settled(long);
    let sideways = || {
        vec![
            egui::Event::PointerMoved(egui::pos2(50.0, 20.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(-10.0, 0.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    };
    for at in 0..8 {
        let (ctx, before) = settled("Closed");
        assert!(new > before + 20.0, "{new} for {before}");
        for frame in 0..8 {
            let text = if frame < at { "Closed" } else { long };
            let (_, passes, _) = show(&ctx, sideways(), text);
            assert!(passes == 1 || frame >= at, "{passes} passes");
        }
        // As an app that paints on demand: until no frame is asked for.
        let mut frames = 0;
        while show(&ctx, Vec::new(), long).2 < Duration::from_secs(1) {
            frames += 1;
            assert!(frames < 100, "the table does not come to rest");
        }
        let after = show(&ctx, Vec::new(), long).0;
        assert!(
            (after - new).abs() < 0.1,
            "changed at {at}: {after}, not {new}"
        );
    }
}

/// The cell's content is painted in every frame, also where a field takes a
/// badge's place, and where a field's width follows an animation; the
/// column ends as wide as in a new table. No width is that of a room: such
/// content counts as filling it, a limit `TableRowUi::cell` names.
#[test]
fn a_field_that_changes_is_painted_in_every_frame() {
    for (room, column) in places() {
        let field = |width: f32| {
            move |ui: &mut egui::Ui| {
                let field = Input::new(&mut String::new()).max_width(width).ui(ui);
                field.rect.width()
            }
        };
        let new = context(Style::nova());
        beside_texts(&new, room, column.clone(), field(290.0));
        let new = beside_texts(&new, room, column.clone(), field(290.0));
        let ctx = context(Style::nova());
        let mut last = [0.0; 4];
        for frame in 0..40_u8 {
            let mut opacity = 0.0;
            last = beside_texts(&ctx, room, column.clone(), |ui| {
                opacity = ui.opacity();
                match frame {
                    0..5 => (BADGE.1)(ui),
                    5..10 => field(290.0)(ui),
                    10..20 => field(290.0 - 20.0 * f32::from(frame - 9))(ui),
                    20..30 => field(90.0 + 20.0 * f32::from(frame - 19))(ui),
                    _ => field(290.0)(ui),
                }
            });
            assert!(opacity > 0.0, "frame {frame} in {room}, {column:?}");
        }
        assert!(near(last, new), "{room}, {column:?}: {last:?}, new {new:?}");
    }
}

/// What a popup shows that a cell opened is not the cell's content.
#[test]
fn a_popup_from_a_cell_leaves_the_cell_as_it_is() {
    for (room, column) in places() {
        let ctx = context(Style::nova());
        let show = |open: bool| {
            beside_texts(&ctx, room, column.clone(), |ui| {
                if open {
                    egui::Area::new(egui::Id::unique("popup")).show(ui.ctx(), |ui| {
                        ui.set_max_width(200.0);
                        ui.add(Progress::new(0.5));
                        ui.add(Input::new(&mut String::new()));
                        layout::wrap_row(ui, 8.0, |ui| {
                            for _ in 0..9 {
                                ui.add(Button::new("Edit"));
                            }
                        });
                    });
                }
                (BADGE.1)(ui)
            })
        };
        for _ in 0..3 {
            show(false);
        }
        let closed = show(false);
        for open in [true, true, true, false, false, false] {
            assert_eq!(show(open), closed, "{room}, {column:?}");
        }
    }
}

/// A popup opens where it stays: its first pass, which measures it, gives
/// it the size of the table it then shows.
#[test]
fn a_captioned_table_in_a_popup_does_not_jump() {
    let ctx = context(Style::nova());
    let show = |ui: &mut egui::Ui| {
        egui::Area::new(egui::Id::unique("popup"))
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ui.ctx(), |ui| {
                Table::new()
                    .columns([Column::auto(), Column::auto()])
                    .caption("A list of your recent invoices.")
                    .show(ui, |t| {
                        t.header(|r| {
                            r.head("Invoice number");
                            r.head("Payment amount");
                        });
                        for [id, _, amount] in INVOICES {
                            t.row().show(|r| {
                                r.text(id);
                                r.text(amount);
                            });
                        }
                    })
                    .response
                    .rect
            })
            .inner
    };
    let (first, ..) = pass(&ctx, Vec::new(), show);
    let (second, ..) = pass(&ctx, Vec::new(), show);
    assert_eq!(first, second);
    assert!(first.width() > 0.0);
}

/// Text with line breaks makes its row higher; the other cells stay
/// centred.
#[test]
fn a_text_cell_takes_several_lines() {
    let ctx = context(Style::nova());
    let show = |ui: &mut egui::Ui| {
        Table::new()
            .columns([Column::auto(), Column::auto()])
            .show(ui, |t| {
                t.row()
                    .show(|r| ["One\nTwo\nThree", "One"].map(|text| r.text(text).unwrap().rect))
            })
            .inner
    };
    let (row, ..) = pass(&ctx, Vec::new(), show);
    // Three lines of 20 and the padding; the only row has no line.
    assert_eq!(row.response.rect.height(), 76.0);
    for rect in row.inner {
        assert_eq!(rect.center().y, row.response.rect.center().y);
    }
}

/// An exact column keeps its width under a span: the content widens the
/// last column that is not exact, and runs over where all are exact.
#[test]
fn a_span_that_ends_on_an_exact_column_widens_the_one_before() {
    let ctx = context(Style::nova());
    let show = |first: Column| {
        let (widths, ..) = pass(&ctx, Vec::new(), |ui| {
            Table::new()
                .columns([first.clone(), Column::exact(50.0), Column::remainder()])
                .show(ui, |t| {
                    let row = t.row().show(|r| {
                        [(); 3].map(|()| r.cell(|_| ()).expect("a cell").response.rect.width())
                    });
                    t.footer(|r| {
                        r.cell_span(2, |ui| {
                            ui.allocate_response(Vec2::new(200.0, 10.0), egui::Sense::hover());
                        });
                        r.text("Rest");
                    });
                    row.inner
                })
                .inner
        });
        widths
    };
    assert_eq!(show(Column::auto()), [166.0, 50.0, 424.0]);
    assert_eq!(show(Column::exact(60.0)), [60.0, 50.0, 530.0]);
}

/// Rows and content that change show in place in the same frame, and the
/// line below the last row moves with it.
#[test]
fn changes_settle_in_the_frame_they_happen() {
    let ctx = context(Style::nova());
    let show = |texts: &'static [&'static str]| {
        move |ui: &mut egui::Ui| {
            Table::new()
                .columns([Column::auto().align(Align::Max), Column::remainder()])
                .show(ui, |t| {
                    let row = |text: &'static str| {
                        let row = t.row().show(|r| {
                            let cell = r.cell(|ui| ui.add(Badge::new(text)).rect);
                            r.text("Rest");
                            let cell = cell.expect("a cell");
                            (cell.response.rect, cell.inner)
                        });
                        (row.response.rect.height(), row.inner)
                    };
                    texts.iter().copied().map(row).collect::<Vec<_>>()
                })
                .inner
        }
    };
    pass(&ctx, Vec::new(), show(&["A"]));
    let (rows, ..) = pass(&ctx, Vec::new(), show(&["A", "A much longer badge"]));
    let heights: Vec<f32> = rows.iter().map(|r| r.0).collect();
    assert_eq!(heights, [37.0, 36.0]);
    for (_, (cell, badge)) in rows {
        assert!(
            (cell.right() - 8.0 - badge.right()).abs() < 0.05,
            "{badge:?}"
        );
        assert!(badge.left() + 0.05 >= cell.left() + 8.0, "{badge:?}");
    }
    let (_, passes, _) = pass(&ctx, Vec::new(), show(&["A", "A much longer badge"]));
    assert_eq!(passes, 1);
}

/// One frame at `time` seconds, as [`pass`], and what it painted.
fn frame<R>(
    ctx: &egui::Context,
    time: f64,
    events: Vec<egui::Event>,
    mut add: impl FnMut(&mut egui::Ui) -> R,
) -> (R, common::Output) {
    let mut result = None;
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(800.0, 900.0),
        )),
        time: Some(time),
        events,
        ..Default::default()
    };
    let out = common::Output(ctx.run_ui(input, |ui| {
        ui.scope(|ui| {
            ui.set_max_width(640.0);
            result = Some(add(ui));
        });
    }));
    (result.expect("the closure ran"), out)
}

/// The fill painted over the whole of the row `rect`.
fn row_fill(out: &egui::FullOutput, rect: Rect) -> egui::Color32 {
    common::box_fills(out)
        .into_iter()
        .rfind(|(at, colour)| {
            let same = (at.width() - rect.width()).abs() < 2.0
                && (at.top() - rect.top()).abs() < 1.5
                && (at.bottom() - rect.bottom()).abs() < 2.5;
            same && colour.a() > 0
        })
        .map_or(egui::Color32::TRANSPARENT, |(_, colour)| colour)
}

/// Whether a line one point high is painted along the lower edge of the row
/// `rect`, which has no fill.
fn has_line(out: &egui::FullOutput, rect: Rect) -> bool {
    let painted: Vec<egui::Pos2> = common::mesh_shapes(out)
        .iter()
        .flat_map(|mesh| &mesh.vertices)
        .filter(|vertex| vertex.color.a() > 0)
        .map(|vertex| vertex.pos)
        .collect();
    let at = |x: f32, y: f32| {
        painted
            .iter()
            .any(|p| (*p - egui::pos2(x, y)).length() < 1.0)
    };
    at(rect.left(), rect.bottom() - 1.0) && at(rect.right(), rect.bottom() - 1.0)
}

/// A row of a text and a button, `set` applied: its response, the button's
/// response and the text's.
fn text_and_button(
    t: &mut TableUi<'_>,
    text: &str,
    set: impl FnOnce(TableRow<'_>) -> TableRow<'_>,
) -> [egui::Response; 3] {
    let shown = set(t.row()).show(|r| {
        let text = r.text(text).expect("a cell");
        let button = r.cell(|ui| ui.add(Button::new("Open"))).expect("a cell");
        (button.inner, text)
    });
    [shown.response, shown.inner.0, shown.inner.1]
}

fn two_columns() -> Table<'static> {
    Table::new().columns([Column::auto(), Column::auto()])
}

/// A click anywhere on a row with a click sense is the row's, also on the
/// text of a cell; a click on a widget in it is the widget's alone.
#[test]
fn click_on_row_and_on_widget_in_it() {
    let ctx = context(Style::vega());
    let mut clicks = [0, 0];
    let mut show = |events| {
        let mut rects = [Rect::NOTHING; 3];
        pass(&ctx, events, |ui| {
            two_columns().show(ui, |t| {
                let all = text_and_button(t, "INV001", |row| row.sense(egui::Sense::click()));
                clicks[0] += i32::from(all[0].clicked());
                clicks[1] += i32::from(all[1].clicked());
                rects = all.map(|r| r.rect);
            });
        });
        (rects, clicks)
    };
    show(Vec::new());
    let ([row, button, text], _) = show(Vec::new());
    for (at, want) in [
        (row.left_top() + Vec2::splat(2.0), [1, 0]),
        (text.center(), [2, 0]),
        (button.center(), [2, 1]),
    ] {
        show(vec![egui::Event::PointerMoved(at)]);
        show(common::pointer_down(at));
        show(common::pointer_up(at));
        assert_eq!(show(Vec::new()).1, want, "at {at}");
    }
}

/// A click or a key that changes the content of the table, so that the
/// frame takes a second pass, still counts once.
#[test]
fn row_input_counts_once_in_a_frame_of_two_passes() {
    let ctx = context(Style::vega());
    let mut clicks = 0_usize;
    let mut show = |events| {
        let mut rect = Rect::NOTHING;
        let (_, passes, _) = pass(&ctx, events, |ui| {
            two_columns().show(ui, |t| {
                let text = "wide ".repeat(clicks + 1);
                let [row, ..] = text_and_button(t, &text, |row| row.sense(egui::Sense::click()));
                rect = row.rect;
                if row.clicked() {
                    clicks += 1;
                }
                // After the click: this pass draws another text already.
                let _ = text_and_button(t, &"wide ".repeat(clicks + 1), |row| row);
            });
        });
        (rect, passes, clicks)
    };
    show(Vec::new());
    let (row, ..) = show(Vec::new());
    let at = row.left_top() + Vec2::splat(2.0);
    show(common::pointer_down(at));
    assert_eq!(show(common::pointer_up(at)).1, 2);
    assert_eq!(show(Vec::new()).2, 1);
    // The press gave the row the focus.
    assert_eq!(show(common::key(egui::Key::Enter)).1, 2);
    assert_eq!(show(Vec::new()).2, 2);
}

/// Tab reaches a row with a click sense before the widgets in it. Enter
/// clicks it, Space does not. The focus ring lies inside the row and shows
/// for the keyboard only.
#[test]
fn enter_acts_on_focused_row() {
    let ctx = context(Style::vega());
    let mut clicks = 0;
    let mut show = |events| {
        let ((rect, focus), out) = frame(&ctx, 0.0, events, |ui| {
            let shown = two_columns().show(ui, |t| {
                let [row, button, _] =
                    text_and_button(t, "INV001", |row| row.sense(egui::Sense::click()));
                clicks += i32::from(row.clicked());
                (row.rect, [row.has_focus(), button.has_focus()])
            });
            shown.inner
        });
        let ring = common::rect_shapes(&out).into_iter().any(|shape| {
            shape.stroke.width > 1.0
                && shape.stroke_kind == egui::StrokeKind::Inside
                && rect.expand(0.5).contains_rect(shape.rect)
                && (shape.rect.width() - rect.width()).abs() < 1.0
        });
        (rect, focus, ring, clicks)
    };
    show(Vec::new());
    show(Vec::new());
    show(common::key(egui::Key::Tab));
    let (rect, focus, ring, _) = show(Vec::new());
    assert_eq!((focus, ring), ([true, false], true));
    show(common::key(egui::Key::Space));
    assert_eq!(show(Vec::new()).3, 0, "Space");
    show(common::key(egui::Key::Enter));
    assert_eq!(show(Vec::new()).3, 1, "Enter");
    show(common::key(egui::Key::Tab));
    let (_, focus, ring, _) = show(Vec::new());
    assert_eq!((focus, ring), ([false, true], false));
    let at = rect.left_top() + Vec2::splat(2.0);
    show(common::pointer_down(at));
    show(common::pointer_up(at));
    let (_, focus, ring, _) = show(Vec::new());
    assert_eq!((focus, ring), ([true, false], false), "after a press");
}

/// A row without a click sense is no Tab stop, also one that senses drags.
#[test]
fn plain_row_is_no_tab_stop() {
    for sense in [egui::Sense::hover(), egui::Sense::drag()] {
        let ctx = context(Style::vega());
        let show = |events| {
            let mut focus = [false; 2];
            pass(&ctx, events, |ui| {
                two_columns().show(ui, |t| {
                    let [row, button, _] = text_and_button(t, "INV001", |row| row.sense(sense));
                    assert_eq!(row.sense.senses_drag(), sense.senses_drag());
                    focus = [row.has_focus(), button.has_focus()];
                });
            });
            focus
        };
        show(Vec::new());
        show(common::key(egui::Key::Tab));
        assert_eq!(show(Vec::new()), [false, true], "{sense:?}");
    }
}

/// Five clickable rows, wider than a room of 200 points: their rects.
fn wide_rows(ui: &mut egui::Ui) -> Vec<Rect> {
    rows_of(ui, [300.0, 300.0])
}

/// [`wide_rows`] in columns of the given widths.
fn rows_of(ui: &mut egui::Ui, columns: [f32; 2]) -> Vec<Rect> {
    let shown = Table::new()
        .columns(columns.map(Column::exact))
        .show(ui, |t| {
            let mut rects = Vec::new();
            for [invoice, status, _] in &INVOICES[..5] {
                let row = t.row().sense(egui::Sense::click()).show(|r| {
                    r.text(*invoice);
                    r.text(*status);
                });
                rects.push(row.response.rect);
            }
            rects
        });
    shown.inner
}

/// Tab to a row wider than the view leaves the first columns in view, and a
/// page around the table scrolls only to a row that is out of its view.
#[test]
fn tab_to_a_wide_row_does_not_scroll_sideways() {
    let ctx = context(Style::vega());
    let show = |events| {
        let ((view, rows), ..) = pass(&ctx, events, |ui| {
            ui.set_max_size(Vec2::new(200.0, 100.0));
            let page = ScrollArea::vertical().show(ui, wide_rows);
            (page.inner_rect, page.inner)
        });
        (view, rows)
    };
    show(Vec::new());
    let (_, before) = show(Vec::new());
    for (i, first) in before.iter().enumerate() {
        show(common::key(egui::Key::Tab));
        for _ in 0..4 {
            show(Vec::new());
        }
        let (view, rows) = show(Vec::new());
        assert_eq!(rows[i].left(), first.left(), "row {i} sideways");
        if i < 2 {
            assert_eq!(rows[i], *first, "row {i} was in view");
        } else {
            let y = rows[i].y_range();
            assert!(view.y_range().contains(y.min) && view.y_range().contains(y.max));
        }
    }
}

/// At the far end of a table egui's rounding to whole pixels can leave the
/// rows a little short of the view's edge: Tab moves nothing there either.
#[test]
fn tab_to_a_wide_row_at_the_far_end_does_not_scroll() {
    let mut jumps = Vec::new();
    // Pixels per point; the room and the first column where the row ends one
    // pixel or more short of the view.
    let places: [(f32, &[[f32; 2]]); 5] = [
        (1.0, &[[152.4, 300.0], [150.2, 200.8]]),
        (1.1, &[[150.2, 200.8], [151.1, 200.7]]),
        (1.25, &[[150.5, 200.6], [151.3, 201.4]]),
        (1.5, &[[150.8, 201.2], [150.2, 200.6]]),
        (2.0, &[[150.6, 200.9]]),
    ];
    for (scale, sizes) in places {
        let ctx = context(Style::vega());
        ctx.set_pixels_per_point(scale);
        for (step, &[width, column]) in sizes.iter().enumerate() {
            let show = |events| {
                let (row, ..) = pass(&ctx, events, |ui| {
                    ui.set_max_width(width);
                    ui.push_id(step, |ui| rows_of(ui, [column, 300.0])[0]).inner
                });
                row
            };
            show(Vec::new());
            let start = show(Vec::new());
            let mut events = wheel(0.0);
            events[0] = egui::Event::PointerMoved(start.left_center() + Vec2::new(50.0, 0.0));
            if let egui::Event::MouseWheel { delta, .. } = &mut events[1] {
                *delta = Vec2::new(-1000.0, 0.0);
            }
            show(events);
            for _ in 0..20 {
                show(Vec::new());
            }
            let end = show(Vec::new());
            assert!((end.right() - start.left() - width).abs() < 1.0, "{end:?}");
            show(common::key(egui::Key::Tab));
            assert!(ctx.memory(|m| m.focused()).is_some());
            for _ in 0..3 {
                show(Vec::new());
            }
            if (show(Vec::new()).left() - end.left()).abs() > 0.01 {
                jumps.push((scale, width, column));
            }
            ctx.memory_mut(|m| m.focused().map(|id| m.surrender_focus(id)));
        }
    }
    assert!(jumps.is_empty(), "{} jumps: {jumps:?}", jumps.len());
}

/// Tab to a row of a table that the page cuts sideways brings the table into
/// view, not the row's middle.
#[test]
fn tab_to_a_wide_row_shows_a_table_the_page_cuts() {
    let ctx = context(Style::vega());
    let show = |events| {
        let (shown, ..) = pass(&ctx, events, |ui| {
            ui.set_max_size(Vec2::new(200.0, 300.0));
            let page = ScrollArea::both().show(ui, |ui| {
                let min = ui.allocate_space(Vec2::new(600.0, 250.0)).1.min;
                let room =
                    Rect::from_min_size(min + Vec2::new(180.0, 0.0), Vec2::new(150.0, 250.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(room), wide_rows)
                    .inner
            });
            (page.inner_rect, page.inner)
        });
        shown
    };
    show(Vec::new());
    let (view, rows) = show(Vec::new());
    assert_eq!(rows[0].left(), view.left() + 180.0);
    show(common::key(egui::Key::Tab));
    for _ in 0..8 {
        show(Vec::new());
    }
    // The table's 150 points centred in 200.
    let (view, rows) = show(Vec::new());
    assert!(
        (rows[0].left() - view.left() - 25.0).abs() < 0.1,
        "{rows:?}"
    );
}

/// `rows` body rows under a header: the rects of the header row and of
/// the body rows.
fn header_and_rows(ui: &mut egui::Ui, rows: usize) -> (Rect, Vec<Rect>) {
    let shown = Table::new().columns([Column::auto()]).show(ui, |t| {
        let header = t.header(|r| r.head("Invoice")).response.rect;
        let rows = (0..rows).map(|_| t.row().show(|r| r.text("INV001")).response.rect);
        (header, rows.collect())
    });
    shown.inner
}

/// The last body row has no line below it, also in the frame that adds or
/// removes a row.
#[test]
fn last_row_has_no_line() {
    let ctx = context(Style::vega());
    for rows in [3, 3, 4, 2, 1] {
        let ((_, rects), out) = frame(&ctx, 0.0, Vec::new(), |ui| header_and_rows(ui, rows));
        let lines: Vec<bool> = rects.iter().map(|rect| has_line(&out, *rect)).collect();
        let want: Vec<bool> = (1..=rows).map(|row| row < rows).collect();
        assert_eq!(lines, want, "{rows} rows");
    }
}

#[test]
fn header_row_keeps_its_line() {
    let ctx = context(Style::vega());
    for rows in [2, 0] {
        let ((header, _), out) = frame(&ctx, 0.0, Vec::new(), |ui| header_and_rows(ui, rows));
        assert!(has_line(&out, header), "over {rows} rows");
    }
}

/// A selected and an expanded row are filled as upstream's; one that is
/// neither is not.
#[test]
fn selected_and_expanded_rows_are_filled() {
    let ctx = context(Style::vega());
    let theme = Theme::current(&ctx);
    let palette = theme.palette();
    let set: [fn(TableRow<'_>) -> TableRow<'_>; 5] = [
        |row| row,
        |row| row.selected(true),
        |row| row.expanded(true),
        |row| row.selected(true).expanded(true),
        |row| row.selected(false).expanded(false),
    ];
    for (i, set) in set.into_iter().enumerate() {
        // A table of its own: one row, without a line.
        let (rect, out) = frame(&ctx, 0.0, Vec::new(), |ui| {
            let shown = two_columns()
                .id_salt(i)
                .show(ui, |t| text_and_button(t, "INV001", set));
            shown.inner[0].rect
        });
        let want = match i {
            1 | 3 => palette.muted,
            2 => palette.muted.gamma_multiply(0.5),
            _ => egui::Color32::TRANSPARENT,
        };
        let fill = row_fill(&out, rect);
        for (a, b) in fill.to_array().into_iter().zip(want.to_array()) {
            assert!(a.abs_diff(b) <= 1, "row {i}: {fill:?}, not {want:?}");
        }
    }
}

/// The row under the pointer is filled, also under a widget in it, but not
/// under a layer above it; the fill fades in and out.
#[test]
fn hover_fades() {
    let ctx = context(Style::vega());
    let show = |time: f64, events: Vec<egui::Event>, covered: bool| {
        let ([row, button], out) = frame(&ctx, time, events, |ui| {
            let shown = two_columns().show(ui, |t| text_and_button(t, "INV001", |row| row));
            let [row, button, _] = shown.inner.map(|r| r.rect);
            if covered {
                egui::Area::new(egui::Id::unique("cover"))
                    .fixed_pos(row.min)
                    .show(ui.ctx(), |ui| {
                        ui.allocate_exact_size(row.size(), egui::Sense::hover())
                    });
            }
            [row, button]
        });
        (row_fill(&out, row).a(), row, button)
    };
    show(0.0, Vec::new(), false);
    let (rest, row, button) = show(0.5, Vec::new(), false);
    assert_eq!(rest, 0);
    let to = |pos| vec![egui::Event::PointerMoved(pos)];
    show(1.0, to(row.left_center() + Vec2::new(2.0, 0.0)), false);
    let (half, ..) = show(1.075, Vec::new(), false);
    let (full, ..) = show(1.5, Vec::new(), false);
    assert!(0 < half && half < full, "{half} on the way to {full}");
    // Over the button the row stays hovered.
    show(2.0, to(button.center()), false);
    assert_eq!(show(2.5, Vec::new(), false).0, full);
    show(3.0, vec![egui::Event::PointerGone], false);
    let (half, ..) = show(3.075, Vec::new(), false);
    assert!(0 < half && half < full, "{half} on the way from {full}");
    assert_eq!(show(3.5, Vec::new(), false).0, 0);
    // An egui area takes the pointer from its second frame on.
    show(4.0, Vec::new(), true);
    show(4.1, Vec::new(), true);
    show(4.5, to(row.left_center() + Vec2::new(2.0, 0.0)), true);
    assert_eq!(show(5.0, Vec::new(), true).0, 0, "covered");
}

/// Of the header and the rows, exactly the one under the pointer is filled:
/// on the edge between two the lower one, and none beside the table.
#[test]
fn one_row_is_hovered() {
    // Without lines, which would count as fills here.
    let mut style = Style::vega();
    style.table_row.border_bottom_width = Prop::fixed(0.0);
    let ctx = context(style);
    ctx.all_styles_mut(|s| s.animation_time = 0.0);
    for sense in [egui::Sense::hover(), egui::Sense::click()] {
        let show = |y: f32| {
            let pointer = vec![egui::Event::PointerMoved(egui::pos2(5.0, y))];
            let (rects, out) = frame(&ctx, 0.0, pointer, |ui| {
                let table = Table::new().columns([Column::auto()]);
                let shown = table.show(ui, |t| {
                    let mut rects = vec![t.header(|r| r.head("Invoice")).response.rect];
                    for _ in 0..3 {
                        let row = t.row().sense(sense).show(|r| r.text("INV001"));
                        rects.push(row.response.rect);
                    }
                    rects
                });
                shown.inner
            });
            let filled: Vec<bool> = rects.iter().map(|r| row_fill(&out, *r).a() > 0).collect();
            (rects, filled)
        };
        let (rects, _) = show(0.0);
        let end = rects[3].bottom() + 10.0;
        for y in (0..).map(|step| step as f32 * 0.5).take_while(|y| *y < end) {
            let (rects, filled) = show(y);
            let under = |r: &Rect| r.top() <= y && y < r.bottom();
            let want: Vec<bool> = rects.iter().map(under).collect();
            assert_eq!(filled, want, "{sense:?}, pointer at {y}");
        }
    }
}

/// A caption of a table that scrolls sideways has room for the scroll bar
/// below it; a table that fits is as high as its parts.
#[test]
fn a_scrolled_caption_has_room_for_the_bar() {
    let ctx = context(Style::vega());
    let bar = Style::vega()
        .scroll_area_scrollbar
        .height
        .get(State::HORIZONTAL);
    let heights = [150.0, 640.0].map(|room| {
        let show = |caption: bool| {
            let mut height = 0.0;
            pass(&ctx, Vec::new(), |ui| {
                ui.set_max_width(room);
                let table = Table::new().columns([Column::exact(200.0)]);
                let table = table.id_salt((caption, room as i32));
                let table = if caption { table.caption("Few") } else { table };
                let shown = table.show(ui, |t| t.row().show(|r| r.text("INV001")).inner);
                height = shown.response.rect.height();
            });
            height
        };
        [show(true), show(false)]
    });
    let [[wide, wide_bare], [fits, fits_bare]] = heights;
    assert_eq!(wide - fits, bar.expect("a height"));
    assert_eq!(wide_bare, fits_bare);
}

/// A table that appears under the pointer shows the row there filled at
/// once: its measuring pass, where the rows have other heights, starts no
/// fade.
#[test]
fn a_new_table_is_hovered_at_once() {
    let ctx = context(Style::vega());
    // In the button's row, but below a row of one line of text.
    let pointer = vec![egui::Event::PointerMoved(egui::pos2(5.0, 45.0))];
    let show = |time, events| {
        let (row, out) = frame(&ctx, time, events, |ui| {
            let shown = two_columns().show(ui, |t| text_and_button(t, "INV001", |row| row));
            shown.inner[0].rect
        });
        row_fill(&out, row).a()
    };
    let first = show(0.0, pointer);
    assert!(first > 0);
    assert_eq!(first, show(1.0, Vec::new()));
}

/// A disabled `Ui` disables the widgets of a row and the row itself, which
/// the pointer does not fill either.
#[test]
fn disabled_ui() {
    for disabled in [false, true] {
        let ctx = context(Style::vega());
        let mut clicks = [0, 0];
        let mut show = |time, events| {
            let (rects, out) = frame(&ctx, time, events, |ui| {
                if disabled {
                    ui.disable();
                }
                let shown = two_columns().show(ui, |t| {
                    text_and_button(t, "INV001", |row| row.sense(egui::Sense::click()))
                });
                let all = shown.inner;
                clicks[0] += i32::from(all[0].clicked());
                clicks[1] += i32::from(all[1].clicked());
                all.map(|r| r.rect)
            });
            (rects, row_fill(&out, rects[0]).a(), clicks)
        };
        show(0.0, Vec::new());
        let ([row, button, _], ..) = show(0.5, Vec::new());
        for at in [row.left_top() + Vec2::splat(2.0), button.center()] {
            show(1.0, common::pointer_down(at));
            show(1.1, common::pointer_up(at));
        }
        show(1.5, Vec::new());
        let (_, fill, clicks) = show(2.0, Vec::new());
        assert_eq!(clicks, if disabled { [0, 0] } else { [1, 1] });
        assert_eq!(fill > 0, !disabled, "disabled {disabled}");
    }
}

/// Upstream's table demo: its first rows, the footer and the caption.
fn invoices(ui: &mut egui::Ui) {
    Table::new()
        .columns([
            Column::exact(100.0),
            Column::auto(),
            Column::auto().align(Align::Max),
        ])
        .caption("A list of your recent invoices.")
        .show(ui, |t| {
            t.header(|r| {
                r.head("Invoice");
                r.head("Status");
                r.head("Amount");
            });
            for [invoice, status, amount] in &INVOICES[..3] {
                t.row().show(|r| {
                    r.text(*invoice);
                    r.cell(|ui| ui.add(Badge::new(*status)));
                    r.text(*amount);
                });
            }
            t.footer(|r| {
                r.cell_span(2, |ui| {
                    TextLook::resolve(ui, &[], State::NONE).label(
                        ui,
                        "Total",
                        egui::TextWrapMode::Extend,
                    )
                });
                r.text("$750.00");
            });
        });
}

#[test]
fn table_snapshots() {
    common::snapshot_all("table", Vec2::new(480.0, 330.0), invoices);
}

/// A plain, a selected, an expanded, a hovered and a focused row, with
/// checkboxes.
#[test]
fn table_states_snapshots() {
    let show = |ui: &mut egui::Ui| {
        Table::new()
            .columns([
                Column::checkbox(),
                Column::auto(),
                Column::auto().align(Align::Max),
            ])
            .show(ui, |t| {
                t.header(|r| {
                    r.cell(|ui| ui.add(Checkbox::new(&mut false)));
                    r.head("State");
                    r.head("Amount");
                });
                let states = [
                    "Plain", "Selected", "Expanded", "Hovered", "Focused", "Last",
                ];
                for (state, [.., amount]) in states.into_iter().zip(INVOICES) {
                    let mut selected = state == "Selected";
                    let row = t.row().selected(selected).expanded(state == "Expanded");
                    let focused = state == "Focused";
                    let row = row.sense(if focused {
                        egui::Sense::click()
                    } else {
                        egui::Sense::hover()
                    });
                    row.show(|r| {
                        r.cell(|ui| ui.add(Checkbox::new(&mut selected)));
                        r.text(state);
                        r.text(amount);
                    });
                }
            });
    };
    common::snapshot_all_with("table_states", Vec2::new(400.0, 360.0), show, |h| {
        h.get_by_role_and_label(egui::accesskit::Role::Row, "Focused $550.00")
            .focus();
        h.run();
        h.get_by_label("Hovered").hover();
        h.run();
    });
}

/// A table wider than its room, scrolled to its end: header, rows and
/// footer move together, and the bar shows.
#[test]
fn table_sideways_snapshots() {
    common::snapshot_all_with("table_sideways", Vec2::new(220.0, 300.0), invoices, |h| {
        h.get_by_label("INV002").hover();
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::new(-500.0, 0.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        });
        h.run();
    });
}
