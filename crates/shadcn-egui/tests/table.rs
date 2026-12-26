//! Table: its columns against a browser's, its rows, and how it settles.

mod common;

use egui::{Align, Rect, Vec2};
use shadcn_egui::components::badge::Badge;
use shadcn_egui::components::input::Input;
use shadcn_egui::components::progress::Progress;
use shadcn_egui::components::slider::Slider;
use shadcn_egui::components::table::{Column, Table, TableUi};
use shadcn_egui::style::Style;
use shadcn_egui::{Palette, Theme};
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
