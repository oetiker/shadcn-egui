mod common;

use egui_kittest::Harness;
use shadcn_egui::{layout, Theme};

/// `vstack` puts its gap between rows, `row` between items.
#[test]
fn row_and_vstack_compose() {
    let mode = egui::Theme::Dark;
    let theme = Theme::vega();
    let (mut top, mut a, mut b) = (
        egui::Rect::NOTHING,
        egui::Rect::NOTHING,
        egui::Rect::NOTHING,
    );
    let mut row_top = 0.0;
    common::measure(&theme, mode, |ui| {
        layout::vstack(ui, 12.0, |ui| {
            top = ui.label("top").rect;
            layout::row(ui, 8.0, |ui| {
                row_top = ui.max_rect().top();
                a = ui.label("a").rect;
                b = ui.label("b").rect;
            });
        });
        ui.label("end")
    });
    assert_eq!(row_top - top.bottom(), 12.0, "vstack gap");
    assert_eq!(b.left() - a.right(), 8.0, "row gap: {a:?} {b:?}");
    assert_eq!(a.left(), top.left());
}

/// `space_between`: the left part hugs the start, the right part the end.
#[test]
fn space_between_composes() {
    let mode = egui::Theme::Dark;
    let theme = Theme::vega();
    let (mut left, mut right, mut row) = (
        egui::Rect::NOTHING,
        egui::Rect::NOTHING,
        egui::Rect::NOTHING,
    );
    common::measure(&theme, mode, |ui| {
        ui.set_width(300.0);
        row = ui.max_rect();
        layout::space_between(
            ui,
            |ui| left = ui.label("left").rect,
            |ui| right = ui.label("right").rect,
        );
        ui.label("end")
    });
    assert_eq!(left.left(), row.left());
    assert_eq!(right.right(), row.right());
    assert!(right.left() > left.right() + 100.0, "{left:?} {right:?}");
}

/// In unbounded room the card takes its content's width, for an empty
/// card its side padding (conformance 3.1), never an infinite width.
#[test]
fn a_card_in_unbounded_room_takes_its_padding() {
    use shadcn_egui::components::card::Card;
    let mode = egui::Theme::Dark;
    let theme = Theme::vega();
    let rect = common::measure(&theme, mode, |ui| {
        ui.allocate_ui(egui::vec2(f32::INFINITY, 400.0), |ui| {
            ui.scope(|ui| Card::new().show(ui, |_| ())).response
        })
        .inner
    });
    // vega's card content is `px-6`.
    assert_eq!(rect.width(), 48.0, "{rect:?}");
}

#[test]
fn wrap_row_wraps_when_out_of_width() {
    use std::cell::RefCell;
    let rects = RefCell::new(Vec::new());
    let mut h = Harness::builder()
        .with_size(egui::vec2(200.0, 200.0))
        .build_ui(|ui| {
            Theme::vega().apply(ui.ctx());
            rects.borrow_mut().clear();
            layout::wrap_row(ui, 8.0, |ui| {
                for _ in 0..4 {
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(80.0, 20.0), egui::Sense::hover());
                    rects.borrow_mut().push(r);
                }
            });
        });
    h.run();
    let r = rects.borrow();
    assert_eq!(r[0].top(), r[1].top(), "first two items share a line");
    assert!(
        r[2].top() >= r[0].bottom() + 8.0,
        "third item wraps with the vertical gap: {:?}",
        *r
    );
    assert_eq!(r[1].left() - r[0].right(), 8.0, "horizontal gap");
    assert_eq!(
        r[2].top() - r[0].bottom(),
        8.0,
        "lines as high as their items, `gap` apart"
    );
}

/// `vstack` items of a `wrap_row` wrap as a whole, as flex items: each
/// keeps its unwrapped width, and one that does not fit the rest of the
/// line starts the next line. Under both app loops: the stack redoes a pass
/// to learn its width.
#[test]
fn vstack_items_wrap_in_a_wrap_row() {
    for app_loop in common::Loop::BOTH {
        let ctx = egui::Context::default();
        let mut rects = Vec::new();
        for _ in 0..3 {
            rects.clear();
            let _ = common::pass(app_loop, &ctx, vec![], |ui| {
                rects.clear();
                ui.set_max_width(300.0);
                layout::wrap_row(ui, 8.0, |ui| {
                    for _ in 0..4 {
                        let r = layout::vstack(ui, 4.0, |ui| ui.label("a long unbroken name").rect);
                        rects.push(r);
                    }
                });
            });
        }
        let one_line = rects[0].height();
        assert!(
            rects.iter().all(|r| r.height() == one_line),
            "{app_loop:?}: no label wraps: {rects:?}"
        );
        assert!(
            rects.iter().all(|r| r.right() <= 300.0),
            "{app_loop:?}: none overflows: {rects:?}"
        );
        let lines = rects.iter().filter(|r| r.top() > rects[0].top()).count();
        assert!(lines > 0, "{app_loop:?}: some items wrap: {rects:?}");
    }
}

/// The vertical centres of a row and its children (a label, then a button
/// `tall`er or shorter than egui's row height), after the row has settled,
/// and the heights of the row and the button.
fn row_centres(ctx: &egui::Context, tall: bool, wrap: Wrap) -> (f32, f32, f32, [f32; 2]) {
    use shadcn_egui::components::button::{Button, ButtonSize};
    let (mut row, mut a, mut b) = (
        egui::Rect::NOTHING,
        egui::Rect::NOTHING,
        egui::Rect::NOTHING,
    );
    let size = if tall { ButtonSize::Lg } else { ButtonSize::Sm };
    // Each run settles within egui's passes; a third run checks it stays put.
    for _ in 0..3 {
        ctx.run_ui(egui::RawInput::default(), |ui| {
            row = ui
                .scope(|ui| {
                    layout::row(ui, 8.0, |ui| {
                        a = match wrap {
                            Wrap::None => ui.label("label").rect,
                            Wrap::EnabledUi => {
                                ui.add_enabled_ui(true, |ui| ui.label("label")).inner.rect
                            }
                            Wrap::Scope => ui.scope(|ui| ui.label("label")).inner.rect,
                        };
                        b = ui.add(Button::new("Button").size(size)).rect;
                    });
                })
                .response
                .rect;
        })
        .drop_without_applying_deltas();
    }
    (
        row.center().y,
        a.center().y,
        b.center().y,
        [row.height(), b.height()],
    )
}

/// How the short child sits in the row: bare, or inside a child Ui that
/// egui makes as high as the row.
#[derive(Clone, Copy, Debug)]
enum Wrap {
    None,
    EnabledUi,
    Scope,
}

/// `row` centres a short child placed before a child taller than egui's
/// row height, and shrinks again to its tallest child when the tall child
/// goes, also when the short child sits in a child Ui.
#[test]
fn row_centres_children_of_mixed_height() {
    for wrap in [Wrap::None, Wrap::EnabledUi, Wrap::Scope] {
        for (name, theme, mode) in common::themes() {
            let ctx = egui::Context::default();
            theme.apply(&ctx);
            ctx.set_theme(mode);
            let (row, a, b, _) = row_centres(&ctx, true, wrap);
            assert_eq!(
                (a, b),
                (row, row),
                "{name} {wrap:?} tall: row {row}, label {a}, button {b}"
            );
            let tall_row = row;
            let (row, a, b, [row_h, button_h]) = row_centres(&ctx, false, wrap);
            assert_eq!(
                (a, b),
                (row, row),
                "{name} {wrap:?} short: row {row}, label {a}, button {b}"
            );
            assert!(
                row < tall_row,
                "{name} {wrap:?}: the row shrinks: {row} vs {tall_row}"
            );
            // As high as its tallest child, not egui's `interact_size`.
            assert_eq!(row_h, button_h, "{name} {wrap:?}");
        }
    }
}

/// A row that mixes a nested `vstack` (egui puts it at the top) with a tall
/// widget settles: after the first frame no pass is redone.
#[test]
fn row_with_a_nested_stack_settles() {
    use shadcn_egui::components::slider::Slider;
    for (name, theme, mode) in common::themes() {
        let ctx = egui::Context::default();
        theme.apply(&ctx);
        ctx.set_theme(mode);
        let (mut a, mut b) = (30.0, 50.0);
        let mut run = || {
            let mut row = egui::Rect::NOTHING;
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                row = ui
                    .scope(|ui| {
                        layout::row(ui, 24.0, |ui| {
                            layout::vstack(ui, 16.0, |ui| {
                                ui.set_width(200.0);
                                ui.add(Slider::new(&mut a, 0.0..=100.0).label("A"));
                                ui.add(Slider::new(&mut a, 0.0..=100.0).label("B"));
                            });
                            ui.add(Slider::new(&mut b, 0.0..=100.0).vertical().label("C"));
                        });
                    })
                    .response
                    .rect;
            });
            out.textures_delta.clear();
            (row, out.platform_output.num_completed_passes)
        };
        let _ = run();
        let (first, _) = run();
        let (second, passes) = run();
        assert_eq!(first, second, "{name}: the row keeps its height");
        assert_eq!(passes, 1, "{name}: a settled row redoes no pass");
    }
}

/// A nested `vstack` counts with the height of what it holds: a button
/// beside a three-line stack is centred on the stack.
#[test]
fn row_centres_a_widget_beside_a_nested_stack() {
    use shadcn_egui::components::button::Button;
    let ctx = egui::Context::default();
    Theme::vega().apply(&ctx);
    let (mut stack, mut button) = (egui::Rect::NOTHING, egui::Rect::NOTHING);
    for _ in 0..3 {
        ctx.run_ui(egui::RawInput::default(), |ui| {
            layout::row(ui, 8.0, |ui| {
                stack = layout::vstack(ui, 8.0, |ui| {
                    ui.label("one");
                    ui.label("two");
                    ui.label("three");
                    ui.min_rect()
                });
                button = ui.add(Button::new("Button")).rect;
            });
        })
        .drop_without_applying_deltas();
    }
    assert!(stack.height() > button.height(), "{stack:?} {button:?}");
    assert_eq!(button.center().y, stack.center().y, "{stack:?} {button:?}");
}

/// A stack relearns its unwrapped width when its image is swapped for one
/// of another intrinsic size that draws at the same size (both shrink to
/// the stack's width, same aspect): the row ends as one that held the new
/// image from the start.
#[test]
fn a_stack_relearns_its_width_when_its_image_keeps_its_drawn_size() {
    fn frame(ctx: &egui::Context, image: &egui::TextureHandle) -> [egui::Rect; 3] {
        let mut out = [egui::Rect::NOTHING; 3];
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.scope(|ui| {
                ui.set_max_width(200.0);
                layout::row(ui, 8.0, |ui| {
                    out[0] = layout::vstack(ui, 4.0, |ui| {
                        let max = ui.available_width();
                        ui.add(
                            egui::Image::from_texture(image)
                                .fit_to_original_size(1.0)
                                .max_width(max),
                        )
                        .rect
                    });
                    out[1] = layout::vstack(ui, 4.0, |ui| {
                        ui.label("Receive emails about new products.").rect
                    });
                    out[2] = ui
                        .allocate_exact_size(egui::vec2(60.0, 20.0), egui::Sense::hover())
                        .0;
                });
            });
        })
        .drop_without_applying_deltas();
        out
    }
    let texture = |ctx: &egui::Context, name: &str, w: usize| {
        let pixels = egui::ColorImage::new([w, w / 3], vec![egui::Color32::GRAY; w * (w / 3)]);
        ctx.load_texture(name, pixels, Default::default())
    };
    let ctx = egui::Context::default();
    Theme::vega().apply(&ctx);
    let (small, large) = (texture(&ctx, "small", 120), texture(&ctx, "large", 240));
    let mut before = [egui::Rect::NOTHING; 3];
    for _ in 0..4 {
        before = frame(&ctx, &small);
    }
    let switched = frame(&ctx, &large);
    assert_eq!(
        before[0].size(),
        switched[0].size(),
        "the case needs an equal drawn size"
    );
    let mut after = switched;
    for _ in 0..4 {
        after = frame(&ctx, &large);
    }
    let fresh_ctx = egui::Context::default();
    Theme::vega().apply(&fresh_ctx);
    let fresh_large = texture(&fresh_ctx, "large", 240);
    let mut fresh = [egui::Rect::NOTHING; 3];
    for _ in 0..5 {
        fresh = frame(&fresh_ctx, &fresh_large);
    }
    assert_ne!(before, fresh, "the case needs another split");
    assert_eq!(after, fresh, "the row relearns the image's width");
}

/// Content for the sizing-pass tests: it pushes the rects to compare. The
/// flag says whether its probe widget measures smaller in a sizing pass.
type Content<'a> = &'a dyn Fn(&mut egui::Ui, bool, &mut Vec<egui::Rect>);

/// Where [`frame_in`] lays out the content.
#[derive(Clone, Copy, Debug)]
enum Host {
    /// The screen's `Ui`.
    Screen,
    /// A raw `egui::Area`, forced into a sizing pass when `true`.
    Area(bool),
}

/// One frame of `content` in `host`: how many passes it took, and the
/// rects `content` pushed in its last pass, relative to the content's
/// top-left corner.
fn frame_in(
    ctx: &egui::Context,
    host: Host,
    sensitive: bool,
    content: Content,
) -> (u64, Vec<egui::Rect>) {
    frame_in_window(ctx, host, sensitive, None, content)
}

/// [`frame_in`] in a window `window` points wide (egui's default where
/// `None`).
fn frame_in_window(
    ctx: &egui::Context,
    host: Host,
    sensitive: bool,
    window: Option<f32>,
    content: Content,
) -> (u64, Vec<egui::Rect>) {
    let input = egui::RawInput {
        screen_rect: window
            .map(|w| egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, 800.0))),
        ..Default::default()
    };
    let before = ctx.cumulative_pass_nr();
    let mut rects = Vec::new();
    let mut run = |ui: &mut egui::Ui| {
        rects.clear();
        content(ui, sensitive, &mut rects);
        let origin = ui.max_rect().min.to_vec2();
        rects.iter_mut().for_each(|r| *r = r.translate(-origin));
    };
    ctx.run_ui(input, |ui| match host {
        Host::Screen => {
            ui.scope(&mut run);
        }
        Host::Area(force) => {
            egui::Area::new(egui::Id::unique("popover"))
                .sizing_pass(force)
                .show(ui.ctx(), &mut run);
        }
    })
    .drop_without_applying_deltas();
    (ctx.cumulative_pass_nr() - before, rects)
}

/// `content` in an `egui::Area`, checked against egui's sizing pass.
///
/// The Area's first frame starts with a sizing pass. Where the content
/// measures the same in it, the frame draws what the content draws on the
/// screen and the next frame takes one pass. Where the content measures
/// smaller there, the next frame may redo its pass (the sizing pass knew
/// no better), and the frame after takes one.
///
/// A sizing pass the app forces on the settled Area keeps nothing the
/// next frame has to undo: both take one pass, and that frame draws what
/// the settled one drew.
fn settles_in_an_area(name: &str, content: Content) {
    let fresh = || {
        let ctx = egui::Context::default();
        Theme::vega().apply(&ctx);
        ctx
    };
    let screen = fresh();
    let mut outside = Vec::new();
    for _ in 0..3 {
        outside = frame_in(&screen, Host::Screen, false, content).1;
    }
    let ctx = fresh();
    let (_, first) = frame_in(&ctx, Host::Area(false), false, content);
    let (passes, second) = frame_in(&ctx, Host::Area(false), false, content);
    assert_eq!(
        first, outside,
        "{name}: the sizing frame draws as the screen"
    );
    assert_eq!(passes, 1, "{name}: the frame after the sizing frame");
    assert_eq!(
        second, outside,
        "{name}: the next frame draws as the screen"
    );

    let ctx = fresh();
    let _ = frame_in(&ctx, Host::Area(false), true, content);
    let (_, second) = frame_in(&ctx, Host::Area(false), true, content);
    let (passes, third) = frame_in(&ctx, Host::Area(false), true, content);
    assert_eq!(second, outside, "{name}: a smaller sizing pass, next frame");
    assert_eq!(passes, 1, "{name}: a smaller sizing pass, a still frame");
    assert_eq!(
        third, outside,
        "{name}: a smaller sizing pass, a still frame"
    );

    let (passes, _) = frame_in(&ctx, Host::Area(true), true, content);
    assert_eq!(passes, 1, "{name}: a forced sizing pass");
    let (passes, after) = frame_in(&ctx, Host::Area(false), true, content);
    assert_eq!(passes, 1, "{name}: the frame after a forced sizing pass");
    assert_eq!(
        after, outside,
        "{name}: a forced sizing pass changes nothing"
    );
}

/// A widget that measures smaller in a sizing pass when `sensitive`, as
/// egui's `Separator` (no length) and `Sides` do.
fn probe(ui: &mut egui::Ui, sensitive: bool, size: egui::Vec2) -> egui::Rect {
    let size = if sensitive && ui.is_sizing_pass() {
        size / 2.0
    } else {
        size
    };
    ui.allocate_exact_size(size, egui::Sense::hover()).0
}

/// The row's height (`request_discard` "layout::row content height
/// changed") in an `egui::Area`.
#[test]
fn row_height_settles_in_an_area() {
    settles_in_an_area("row", &|ui, sensitive, out| {
        layout::row(ui, 8.0, |ui| {
            out.push(ui.button("a").rect);
            out.push(probe(ui, sensitive, egui::vec2(20.0, 60.0)));
            out.push(ui.label("b").rect);
        });
    });
}

/// A `vstack`'s width in a `wrap_row` (`request_discard` "layout::vstack
/// width changed in a wrap_row") in an `egui::Area`.
#[test]
fn wrap_row_stack_settles_in_an_area() {
    settles_in_an_area("wrap_row", &|ui, sensitive, out| {
        ui.set_max_width(200.0);
        layout::wrap_row(ui, 8.0, |ui| {
            out.push(ui.label("one").rect);
            let stack = layout::vstack(ui, 4.0, |ui| {
                ui.label("top");
                out.push(probe(ui, sensitive, egui::vec2(120.0, 10.0)));
                ui.min_rect()
            });
            out.push(stack);
            out.push(ui.label("two").rect);
        });
    });
}

/// The widths a row plans for its `vstack` items (`request_discard`
/// "layout: a vstack's width in a row changed") in an `egui::Area`, where
/// the stacks fit and where they shrink.
#[test]
fn row_stack_plan_settles_in_an_area() {
    for room in [400.0, 160.0] {
        settles_in_an_area(&format!("row plan in {room}"), &|ui, sensitive, out| {
            ui.set_max_width(room);
            layout::row(ui, 8.0, |ui| {
                let stack = layout::vstack(ui, 4.0, |ui| {
                    ui.label("Receive emails about new products.");
                    out.push(probe(ui, sensitive, egui::vec2(120.0, 10.0)));
                    ui.min_rect()
                });
                out.push(stack);
                out.push(ui.button("Go").rect);
            });
        });
    }
}

/// A shrunk `vstack` whose content measures another size at its planned
/// width (`request_discard` "layout: a vstack in a row measures its
/// content") in an `egui::Area`.
#[test]
fn row_stack_measure_settles_in_an_area() {
    settles_in_an_area("row measure", &|ui, sensitive, out| {
        ui.set_max_width(160.0);
        layout::row(ui, 8.0, |ui| {
            let stack = layout::vstack(ui, 4.0, |ui| {
                ui.label("Receive emails about new products.");
                out.push(probe(ui, sensitive, egui::vec2(60.0, 10.0)));
                ui.min_rect()
            });
            out.push(stack);
            out.push(ui.button("Go").rect);
        });
    });
}

/// A row of a text label, a box of `tall` points and a stretch item, in
/// `host`: the passes of the frame, what `stretch_height` gave, and the
/// rects of the label, the box and the stretch item.
fn stretch_frame(
    ctx: &egui::Context,
    host: Host,
    tall: f32,
) -> (u64, Option<f32>, Vec<egui::Rect>) {
    let given = std::cell::Cell::new(None);
    let (passes, rects) = frame_in(ctx, host, false, &|ui, _, out| {
        layout::row(ui, 8.0, |ui| {
            out.push(ui.label("Ctrl").rect);
            if tall > 0.0 {
                out.push(
                    ui.allocate_exact_size(egui::vec2(10.0, tall), egui::Sense::hover())
                        .0,
                );
            }
            let height = layout::stretch_height(ui);
            given.set(height);
            let size = egui::vec2(1.0, height.unwrap_or(0.0));
            out.push(ui.allocate_exact_size(size, egui::Sense::hover()).0);
        });
    });
    (passes, given.get(), rects)
}

/// `stretch_height` in a row is the height of the row's tallest other
/// item, below the row's `interact_size` floor too, follows it down when
/// it shrinks, and settles: a still frame redoes no pass. In an
/// `egui::Area` it gives the same.
#[test]
fn stretch_height_is_the_tallest_other_item() {
    for host in [Host::Screen, Host::Area(false)] {
        let ctx = egui::Context::default();
        Theme::vega().apply(&ctx);
        let floor = ctx.global_style().spacing.interact_size.y;
        let mut label = 0.0;
        for tall in [60.0, 0.0] {
            for _ in 0..2 {
                let _ = stretch_frame(&ctx, host, tall);
            }
            let (passes, height, rects) = stretch_frame(&ctx, host, tall);
            label = rects[0].height();
            let expected = if tall > 0.0 { tall } else { label };
            assert_eq!(height, Some(expected), "tall {tall}");
            let stretch = rects.last().copied().unwrap();
            assert_eq!(stretch.height(), expected, "tall {tall}");
            let tallest = rects[usize::from(tall > 0.0)];
            assert_eq!(
                stretch.y_range(),
                tallest.y_range(),
                "spans the tallest: {rects:?}"
            );
            assert_eq!(passes, 1, "tall {tall}: a still frame");
        }
        assert!(label < floor, "the case needs text below the floor");
    }
}

/// In a column or outside any row, `stretch_height` gives no height.
#[test]
fn stretch_height_is_none_outside_a_row() {
    let ctx = egui::Context::default();
    Theme::vega().apply(&ctx);
    let mut seen = Vec::new();
    for _ in 0..2 {
        seen.clear();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            seen.push(layout::stretch_height(ui));
            layout::row(ui, 8.0, |ui| {
                ui.label("a");
                layout::vstack(ui, 4.0, |ui| seen.push(layout::stretch_height(ui)));
            });
        })
        .drop_without_applying_deltas();
    }
    assert_eq!(seen, vec![None; 2]);
}

/// A horizontal separator in a `vstack` in a `row`, the crate's and
/// egui's own, neither panics. The crate's has no content width
/// (conformance 3.1), so the stack stays as wide as its label and the
/// rule spans it (`w-full`); egui's fills the room it gets, so the stack
/// takes the room the row's other items leave. Both settle: a still frame
/// takes one pass.
#[test]
fn a_separator_in_a_stack_in_a_row_settles() {
    for egui_own in [false, true] {
        let ctx = egui::Context::default();
        Theme::vega().apply(&ctx);
        let mut rects = [egui::Rect::NOTHING; 5];
        let mut passes = 0;
        for _ in 0..3 {
            let before = ctx.cumulative_pass_nr();
            ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_max_width(300.0);
                rects[0] = ui.max_rect();
                layout::row(ui, 8.0, |ui| {
                    rects[3] = layout::vstack(ui, 4.0, |ui| {
                        rects[1] = ui.label("Account").rect;
                        rects[2] = if egui_own {
                            ui.separator().rect
                        } else {
                            ui.add(shadcn_egui::components::separator::Separator::new())
                                .rect
                        };
                        ui.min_rect()
                    });
                    rects[4] = ui.button("Go").rect;
                });
            })
            .drop_without_applying_deltas();
            passes = ctx.cumulative_pass_nr() - before;
        }
        let [room, label, rule, stack, go] = rects;
        assert_eq!(passes, 1, "egui {egui_own}: a still frame");
        if egui_own {
            assert_eq!(rule.width(), stack.width(), "{rects:?}");
            assert!(stack.width() > label.width(), "{rects:?}");
            assert_eq!(go.right(), room.right(), "{rects:?}");
        } else {
            assert_eq!(rule.x_range(), stack.x_range(), "{rects:?}");
            assert!((stack.width() - label.width()).abs() < 0.5, "{rects:?}");
            assert_eq!(go.left(), stack.right() + 8.0, "{rects:?}");
        }
    }
    let ctx = egui::Context::default();
    Theme::vega().apply(&ctx);
    let mut outside = (0.0, egui::Rect::NOTHING);
    ctx.run_ui(egui::RawInput::default(), |ui| {
        outside = (
            ui.available_width(),
            ui.add(shadcn_egui::components::separator::Separator::new())
                .rect,
        );
    })
    .drop_without_applying_deltas();
    assert_eq!(outside.1.width(), outside.0, "outside a row it spans");
}

/// A vertical separator is `self-stretch`: in a `row` it spans the row's
/// tallest other item, below the row's `interact_size` floor too, and a
/// still frame takes one pass; outside a crate row it takes the height it
/// is given.
#[test]
fn a_vertical_separator_stretches_in_a_row() {
    use shadcn_egui::components::separator::Separator;
    let rule = |out: &egui::FullOutput, theme: &Theme| {
        let border = theme.palette_of(egui::Theme::Dark).border;
        common::rect_shapes(out)
            .into_iter()
            .filter(|r| r.fill == border)
            .map(|r| r.rect)
            .collect::<Vec<_>>()
    };
    for tall in [60.0, 0.0] {
        let ctx = egui::Context::default();
        let theme = Theme::vega();
        theme.apply(&ctx);
        ctx.set_theme(egui::Theme::Dark);
        let floor = ctx.global_style().spacing.interact_size.y;
        let (mut label, mut passes) = (egui::Rect::NOTHING, 0);
        let mut out = egui::FullOutput::default();
        for _ in 0..3 {
            let before = ctx.cumulative_pass_nr();
            out = common::no_textures(ctx.run_ui(egui::RawInput::default(), |ui| {
                layout::row(ui, 8.0, |ui| {
                    label = ui.label("Docs").rect;
                    ui.add(Separator::new().vertical());
                    if tall > 0.0 {
                        ui.allocate_exact_size(egui::vec2(10.0, tall), egui::Sense::hover());
                    }
                });
            }));
            passes = ctx.cumulative_pass_nr() - before;
        }
        let rules = rule(&out, &theme);
        assert_eq!(rules.len(), 1, "{rules:?}");
        let expected = if tall > 0.0 { tall } else { label.height() };
        assert_eq!(rules[0].height(), expected, "tall {tall}");
        assert!(tall > 0.0 || expected < floor, "text below the floor");
        assert_eq!(passes, 1, "tall {tall}: a still frame");
    }
    let ctx = egui::Context::default();
    let theme = Theme::vega();
    theme.apply(&ctx);
    ctx.set_theme(egui::Theme::Dark);
    let mut out = egui::FullOutput::default();
    for _ in 0..2 {
        out = common::no_textures(ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.horizontal(|ui| {
                ui.set_height(24.0);
                ui.add(Separator::new().vertical());
            });
        }));
    }
    assert_eq!(rule(&out, &theme)[0].height(), 24.0, "outside a crate row");
}

/// A box of `w` by `h` points.
fn boxed(ui: &mut egui::Ui, w: f32, h: f32) -> egui::Rect {
    ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover())
        .0
}

/// A stretch item: a rule as high as `stretch_height` gives, 0 without.
fn stretch_rule(ui: &mut egui::Ui) -> egui::Rect {
    let height = layout::stretch_height(ui).unwrap_or(0.0);
    boxed(ui, 1.0, height)
}

/// `content` after it settled in `host`: the passes of a still frame and
/// the rects it pushed.
fn settled(ctx: &egui::Context, host: Host, content: Content) -> (u64, Vec<egui::Rect>) {
    for _ in 0..2 {
        let _ = frame_in(ctx, host, false, content);
    }
    frame_in(ctx, host, false, content)
}

fn vega() -> egui::Context {
    let ctx = egui::Context::default();
    Theme::vega().apply(&ctx);
    ctx
}

/// In a `wrap_row` a stretch item is as high as the tallest other item of
/// its own line (`flex-wrap` with `align-self: stretch`), on the screen
/// and in an `egui::Area`, and a still frame takes one pass.
#[test]
fn stretch_height_is_the_tallest_other_item_of_its_wrap_row_line() {
    for host in [Host::Screen, Host::Area(false)] {
        let (passes, r) = settled(&vega(), host, &|ui, _, out| {
            ui.set_max_width(200.0);
            layout::wrap_row(ui, 8.0, |ui| {
                out.push(boxed(ui, 80.0, 60.0));
                out.push(stretch_rule(ui));
                out.push(boxed(ui, 150.0, 20.0));
                out.push(stretch_rule(ui));
            });
        });
        assert!(r[2].top() > r[0].bottom(), "{host:?}: two lines: {r:?}");
        assert_eq!(r[1].y_range(), r[0].y_range(), "{host:?}: line 1: {r:?}");
        assert_eq!(r[3].y_range(), r[2].y_range(), "{host:?}: line 2: {r:?}");
        assert_eq!(passes, 1, "{host:?}: a still frame");
    }
}

/// `space_between`'s two sides are one row: a stretch item on either side
/// is as high as the tallest other item on both, on the screen and in an
/// `egui::Area`.
#[test]
fn stretch_height_spans_both_sides_of_space_between() {
    for host in [Host::Screen, Host::Area(false)] {
        let (passes, r) = settled(&vega(), host, &|ui, _, out| {
            ui.set_max_width(300.0);
            let out = std::cell::RefCell::new(out);
            layout::space_between(
                ui,
                |ui| {
                    let mut out = out.borrow_mut();
                    out.push(boxed(ui, 10.0, 12.0));
                    out.push(stretch_rule(ui));
                },
                |ui| {
                    let mut out = out.borrow_mut();
                    out.push(boxed(ui, 10.0, 40.0));
                    out.push(stretch_rule(ui));
                },
            );
        });
        assert_eq!(r[1].height(), 40.0, "{host:?}: left side: {r:?}");
        assert_eq!(
            r[3].y_range(),
            r[2].y_range(),
            "{host:?}: right side: {r:?}"
        );
        assert_eq!(passes, 1, "{host:?}: a still frame");
    }
}

/// A card footer is a row: a stretch item in it is as high as the
/// footer's tallest other item, on the screen and in an `egui::Area`.
#[test]
fn stretch_height_works_in_a_card_footer() {
    use shadcn_egui::components::card::Card;
    for host in [Host::Screen, Host::Area(false)] {
        let (passes, r) = settled(&vega(), host, &|ui, _, out| {
            ui.set_max_width(300.0);
            let out = std::cell::RefCell::new(out);
            Card::new()
                .footer(|ui| {
                    let mut out = out.borrow_mut();
                    out.push(boxed(ui, 10.0, 40.0));
                    out.push(stretch_rule(ui));
                    out.push(boxed(ui, 10.0, 12.0));
                })
                .show(ui, |ui| {
                    ui.label("body");
                });
        });
        assert_eq!(r[1].y_range(), r[0].y_range(), "{host:?}: {r:?}");
        assert_eq!(passes, 1, "{host:?}: a still frame");
    }
}

/// A `wrap_row` centres each item on its line (`align-items: center`): an
/// item placed before a taller one is centred too, and the line shrinks
/// when the tall item goes. On the screen and in an `egui::Area`, and a
/// still frame takes one pass.
#[test]
fn wrap_row_centres_items_on_their_line() {
    for host in [Host::Screen, Host::Area(false)] {
        let ctx = vega();
        for tall in [38.0, 0.0] {
            let (passes, r) = settled(&ctx, host, &|ui, _, out| {
                layout::wrap_row(ui, 8.0, |ui| {
                    out.push(boxed(ui, 10.0, 17.0));
                    if tall > 0.0 {
                        out.push(boxed(ui, 10.0, tall));
                    }
                    out.push(boxed(ui, 10.0, 12.0));
                });
            });
            let centre = r[0].center().y;
            assert!(
                r.iter().all(|i| i.center().y == centre),
                "{host:?} tall {tall}: {r:?}"
            );
            let line = r.iter().fold(egui::Rect::NOTHING, |a, b| a.union(*b));
            assert_eq!(line.height(), tall.max(17.0), "{host:?} tall {tall}");
            assert_eq!(passes, 1, "{host:?} tall {tall}: a still frame");
        }
    }
}

/// The height of a `wrap_row`'s first line (`request_discard`
/// "layout::wrap_row line height changed") in an `egui::Area`.
#[test]
fn wrap_row_line_settles_in_an_area() {
    settles_in_an_area("wrap_row line", &|ui, sensitive, out| {
        ui.set_max_width(200.0);
        layout::wrap_row(ui, 8.0, |ui| {
            out.push(boxed(ui, 10.0, 17.0));
            out.push(probe(ui, sensitive, egui::vec2(20.0, 60.0)));
            out.push(boxed(ui, 10.0, 12.0));
        });
    });
}

/// A label in a `wrap_row` is a flex item: after a taller `vstack` it
/// reports its own height, centred on the line, as before the stack; a
/// label that does not fit the rest of the line starts the next line
/// whole. A stack alone on a line too narrow for it still wraps its text.
#[test]
fn a_label_in_a_wrap_row_is_a_flex_item() {
    let ctx = egui::Context::default();
    Theme::vega().apply(&ctx);
    let mut rects = [egui::Rect::NOTHING; 5];
    for _ in 0..3 {
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_max_width(200.0);
            layout::wrap_row(ui, 8.0, |ui| {
                rects[0] = ui.label("one").rect;
                rects[1] = layout::vstack(ui, 4.0, |ui| {
                    ui.label("top");
                    ui.label("bottom");
                    ui.min_rect()
                });
                rects[2] = ui.label("two").rect;
                rects[3] = ui.label("a label too long for the rest").rect;
                rects[4] = layout::vstack(ui, 4.0, |ui| {
                    ui.label("a stack with more text than one line holds");
                    ui.min_rect()
                });
            });
        })
        .drop_without_applying_deltas();
    }
    let [one, stack, two, long, narrow] = rects;
    assert_eq!(two.height(), one.height(), "{rects:?}");
    assert_eq!(two.center().y, stack.center().y, "{rects:?}");
    assert_eq!(long.left(), one.left(), "starts a line: {rects:?}");
    assert!(long.top() >= stack.bottom(), "{rects:?}");
    assert!(narrow.width() <= 200.0, "wraps: {rects:?}");
    assert!(narrow.height() > one.height(), "wraps: {rects:?}");
}

/// Every line of a `wrap_row` is as high as its own tallest item and
/// centres its items, `gap` below the line before: a line after a taller
/// one, started by a crate widget, is not as high as that one; an item
/// placed before a taller one is centred; and the line, an egui `Label` on
/// it, shrinks when its tall item goes, redoing the changed frame's pass
/// once. On the screen and in an `egui::Area`, and a still frame takes one
/// pass.
#[test]
fn wrap_row_lines_have_their_own_height() {
    use shadcn_egui::components::badge::Badge;
    for host in [Host::Screen, Host::Area(false)] {
        let ctx = vega();
        let content = |tall: f32| {
            move |ui: &mut egui::Ui, _: bool, out: &mut Vec<egui::Rect>| {
                ui.set_max_width(200.0);
                layout::wrap_row(ui, 8.0, |ui| {
                    out.push(boxed(ui, 150.0, 50.0));
                    out.push(ui.add(Badge::new("Badge")).rect);
                    if tall > 0.0 {
                        out.push(boxed(ui, 10.0, tall));
                    }
                    out.push(ui.label("label").rect);
                    out.push(boxed(ui, 10.0, 6.0));
                });
            }
        };
        for (i, tall) in [40.0, 0.0].into_iter().enumerate() {
            let content = content(tall);
            if i > 0 {
                let (passes, _) = frame_in(&ctx, host, false, &content);
                assert_eq!(passes, 2, "{host:?} tall {tall}: the change, once");
            }
            let (passes, r) = settled(&ctx, host, &content);
            let line = &r[1..];
            let centre = line[0].center().y;
            assert!(
                line.iter().all(|i| i.center().y == centre),
                "{host:?} tall {tall}: centred: {r:?}"
            );
            let union = line.iter().fold(egui::Rect::NOTHING, |a, b| a.union(*b));
            let own = line.iter().map(|i| i.height()).fold(0.0, f32::max);
            assert_eq!(union.height(), own, "{host:?} tall {tall}: {r:?}");
            assert!(own < 50.0, "{host:?} tall {tall}: {r:?}");
            assert_eq!(
                union.top() - r[0].bottom(),
                8.0,
                "{host:?} tall {tall}: gap"
            );
            assert_eq!(union.left(), r[0].left(), "{host:?} tall {tall}: line 2");
            assert_eq!(passes, 1, "{host:?} tall {tall}: a still frame");
        }
    }
}

/// The lines of a `wrap_row` are `gap` apart for every gap, height of an
/// item and direction: a `vstack`, and a widget of the crate's allocation
/// helpers. A still frame takes one pass.
#[test]
fn wrap_row_lines_are_the_gap_apart() {
    type Place = fn(&mut egui::Ui, f32) -> egui::Rect;
    let items: [(&str, Place); 2] = [
        ("vstack", |ui, h| {
            layout::vstack(ui, 0.0, |ui| boxed(ui, 80.0, h))
        }),
        ("widget", |ui, h| {
            layout::allocate_item(ui, egui::vec2(80.0, h), egui::Sense::hover()).0
        }),
    ];
    let mut wrong = Vec::new();
    for (name, place) in items {
        for gap in [0.0, 4.0, 8.0, 12.0, 16.0, 24.0, 32.0, 64.0] {
            for heights in [[10.0; 4], [20.0; 4], [60.0; 4], [60.0, 10.0, 40.0, 20.0]] {
                for main_dir in [egui::Direction::LeftToRight, egui::Direction::RightToLeft] {
                    let (passes, r) = settled(&vega(), Host::Screen, &|ui, _, out| {
                        ui.set_max_width(150.0);
                        let line =
                            egui::Layout::from_main_dir_and_cross_align(main_dir, egui::Align::Min);
                        ui.with_layout(line, |ui| {
                            layout::wrap_row(ui, gap, |ui| {
                                out.extend(heights.map(|h| place(ui, h)));
                            });
                        });
                    });
                    let gaps: Vec<f32> = r.windows(2).map(|r| r[1].top() - r[0].bottom()).collect();
                    if gaps.iter().any(|g| (g - gap).abs() > 0.01) || passes != 1 {
                        wrong.push(format!(
                            "{name} {gap} {heights:?} {main_dir:?}: {gaps:?}, {passes}"
                        ));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

/// So are they in egui's `horizontal_wrapped` where the crate starts them.
#[test]
fn vstack_lines_in_horizontal_wrapped_are_the_gap_apart() {
    for gap in [4.0, 8.0, 32.0] {
        let (_, r) = settled(&vega(), Host::Screen, &|ui, _, out| {
            ui.set_max_width(150.0);
            ui.spacing_mut().item_spacing.y = gap;
            ui.horizontal_wrapped(|ui| {
                for _ in 0..4 {
                    out.push(layout::vstack(ui, 0.0, |ui| boxed(ui, 80.0, 60.0)));
                }
            });
        });
        let gaps: Vec<f32> = r.windows(2).map(|r| r[1].top() - r[0].bottom()).collect();
        assert_eq!(gaps, [gap; 3], "{r:?}");
    }
}

/// The heights of a `wrap_row`'s further lines (`request_discard`
/// "layout::wrap_row line height changed") in an `egui::Area`.
#[test]
fn wrap_row_lines_settle_in_an_area() {
    use shadcn_egui::components::badge::Badge;
    settles_in_an_area("wrap_row lines", &|ui, sensitive, out| {
        ui.set_max_width(200.0);
        layout::wrap_row(ui, 8.0, |ui| {
            out.push(boxed(ui, 150.0, 50.0));
            out.push(ui.add(Badge::new("Badge")).rect);
            out.push(probe(ui, sensitive, egui::vec2(20.0, 40.0)));
            out.push(ui.label("label").rect);
        });
    });
}

/// Pins a known limit of `wrap_row`: a line that a plain egui widget
/// starts is started by egui, which makes it as high as a taller line
/// before it and centres its items in that height. Egui gives the crate
/// no hook between two egui widgets; when it does, this test flips to
/// the line's own height (`wrap_row_lines_have_their_own_height`).
#[test]
fn a_wrap_row_line_an_egui_widget_starts_keeps_the_height_before() {
    for host in [Host::Screen, Host::Area(false)] {
        let (passes, r) = settled(&vega(), host, &|ui, _, out| {
            ui.set_max_width(200.0);
            layout::wrap_row(ui, 8.0, |ui| {
                out.push(boxed(ui, 150.0, 50.0));
                out.push(boxed(ui, 60.0, 10.0));
                out.push(boxed(ui, 10.0, 6.0));
            });
        });
        assert_eq!(r[1].left(), r[0].left(), "{host:?}: line 2: {r:?}");
        assert_eq!(r[1].center().y, r[2].center().y, "{host:?}: {r:?}");
        let band_top = r[0].bottom() + 8.0;
        assert_eq!(
            r[1].center().y - band_top,
            25.0,
            "{host:?}: centred in a 50 px line: {r:?}"
        );
        assert_eq!(passes, 1, "{host:?}: a still frame");
    }
}

/// An app's own widget that allocates through `layout::allocate_item` or
/// `layout::allocate_item_space` places itself in a `wrap_row` as a crate
/// widget does: the line it starts after a taller line is as high as its
/// own tallest item, `gap` below the line before. On the screen and in an
/// `egui::Area`, and a still frame takes one pass.
#[test]
fn an_app_widget_starts_a_wrap_row_line_at_its_own_height() {
    /// An app widget: a box of `w` by `h` points that the crate wraps.
    fn app_box(ui: &mut egui::Ui, w: f32, h: f32) -> egui::Rect {
        layout::allocate_item(ui, egui::vec2(w, h), egui::Sense::click()).0
    }
    /// The same, allocated as `ui.allocate_space` does.
    fn app_space(ui: &mut egui::Ui, w: f32, h: f32) -> egui::Rect {
        layout::allocate_item_space(ui, egui::vec2(w, h)).1
    }
    type Place = fn(&mut egui::Ui, f32, f32) -> egui::Rect;
    for (name, start) in [("item", app_box as Place), ("space", app_space)] {
        for host in [Host::Screen, Host::Area(false)] {
            let (passes, r) = settled(&vega(), host, &|ui, _, out| {
                ui.set_max_width(200.0);
                layout::wrap_row(ui, 8.0, |ui| {
                    out.push(boxed(ui, 150.0, 50.0));
                    out.push(start(ui, 60.0, 10.0));
                    out.push(boxed(ui, 10.0, 6.0));
                });
            });
            assert_eq!(r[1].left(), r[0].left(), "{name} {host:?}: line 2: {r:?}");
            assert_eq!(r[1].top() - r[0].bottom(), 8.0, "{name} {host:?}: {r:?}");
            assert_eq!(r[1].height(), 10.0, "{name} {host:?}: {r:?}");
            assert_eq!(r[1].center().y, r[2].center().y, "{name} {host:?}: {r:?}");
            assert_eq!(passes, 1, "{name} {host:?}: a still frame");
        }
    }
}

/// A crate `Label` longer than a whole `wrap_row` line is a flex item
/// that shrinks to the line (`min-width: auto` is its longest word): it
/// starts a line, takes the line's width and wraps its text inside, and
/// the next crate item starts the line after it. A short label keeps its one
/// line. On the screen and in an `egui::Area`, and a still frame takes one
/// pass.
#[test]
fn a_crate_label_longer_than_a_wrap_row_line_wraps_to_the_line() {
    use shadcn_egui::components::label::Label;
    for host in [Host::Screen, Host::Area(false)] {
        let (passes, r) = settled(&vega(), host, &|ui, _, out| {
            ui.set_max_width(200.0);
            layout::wrap_row(ui, 8.0, |ui| {
                out.push(ui.add(Label::new("short")).rect);
                out.push(
                    ui.add(Label::new(
                        "a crate label with more text than one whole line holds",
                    ))
                    .rect,
                );
                let size = egui::vec2(10.0, 6.0);
                out.push(layout::allocate_item(ui, size, egui::Sense::hover()).0);
            });
        });
        let [short, long, next] = r[..] else {
            panic!("{r:?}")
        };
        assert_eq!(long.left(), short.left(), "{host:?}: starts a line: {r:?}");
        assert_eq!(long.top() - short.bottom(), 8.0, "{host:?}: gap: {r:?}");
        assert_eq!(long.width(), 200.0, "{host:?}: the line's width: {r:?}");
        assert!(
            long.height() > 2.0 * short.height() - 0.5,
            "{host:?}: wraps: {r:?}"
        );
        assert_eq!(next.left(), short.left(), "{host:?}: next line: {r:?}");
        assert_eq!(next.top() - long.bottom(), 8.0, "{host:?}: {r:?}");
        assert_eq!(passes, 1, "{host:?}: a still frame");
    }
}

const LONG_LABEL: &str = "a crate label with more text than one whole line holds";

/// A crate Label wraps where the browser wraps it (conformance 3.4): in a
/// column narrower than its text at the column's width, and a short label
/// keeps its one line.
#[test]
fn a_crate_label_wraps_in_a_narrow_column() {
    use shadcn_egui::components::label::Label;
    for host in [Host::Screen, Host::Area(false)] {
        let (passes, r) = settled(&vega(), host, &|ui, _, out| {
            ui.set_max_width(120.0);
            ui.vertical(|ui| {
                out.push(ui.add(Label::new("short")).rect);
                out.push(ui.add(Label::new(LONG_LABEL)).rect);
            });
        });
        let [short, long] = r[..] else {
            panic!("{r:?}")
        };
        assert!(long.width() <= 120.0, "{host:?}: wraps at 120: {r:?}");
        assert!(
            long.height() > 2.0 * short.height() - 0.5,
            "{host:?}: wraps: {r:?}"
        );
        assert!(short.width() < 120.0, "{host:?}: content-sized: {r:?}");
        assert_eq!(passes, 1, "{host:?}: a still frame");
    }
}

/// In a crate `row` a crate Label is a flex item (`flex-shrink: 1`): it
/// keeps its one line while the row has room, and where it has not it
/// shrinks to the room the row's other items leave and its text wraps, as
/// a `vstack` of text there does. The item after it follows at the gap,
/// inside the row. On the screen and in an `egui::Area`, and a still frame
/// takes one pass.
#[test]
fn a_crate_label_in_a_row_shrinks_to_the_room_left() {
    use shadcn_egui::components::label::Label;
    for host in [Host::Screen, Host::Area(false)] {
        for room in [600.0, 200.0] {
            let (passes, r) = settled(&vega(), host, &|ui, _, out| {
                ui.set_max_width(room);
                out.push(ui.max_rect());
                layout::row(ui, 8.0, |ui| {
                    out.push(ui.button("Go").rect);
                    out.push(ui.add(Label::new(LONG_LABEL)).rect);
                    out.push(boxed(ui, 10.0, 10.0));
                });
            });
            let [area, go, label, after] = r[..] else {
                panic!("{r:?}")
            };
            assert_eq!(label.left(), go.right() + 8.0, "{host:?} {room}: {r:?}");
            assert_eq!(after.left(), label.right() + 8.0, "{host:?} {room}: {r:?}");
            assert!(after.right() <= area.right(), "{host:?} {room}: {r:?}");
            if room > 300.0 {
                assert!(label.height() < 20.0, "{host:?}: one line: {r:?}");
            } else {
                assert!(label.height() > 20.0, "{host:?}: wraps: {r:?}");
                assert_eq!(after.right(), area.right(), "{host:?}: {r:?}");
            }
            assert_eq!(passes, 1, "{host:?} {room}: a still frame");
        }
    }
}

/// In a plain egui horizontal layout a crate Label follows the `Ui`'s
/// text wrap mode, as egui's `Label` does: it extends past the room by
/// default and wraps at the room left where the `Ui` wraps text.
#[test]
fn a_crate_label_in_a_plain_horizontal_follows_its_wrap_mode() {
    use shadcn_egui::components::label::Label;
    for wrap in [false, true] {
        let (_, r) = settled(&vega(), Host::Screen, &|ui, _, out| {
            ui.set_max_width(200.0);
            ui.horizontal(|ui| {
                if wrap {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                }
                out.push(ui.button("Go").rect);
                out.push(ui.add(Label::new(LONG_LABEL)).rect);
            });
        });
        let [go, label] = r[..] else { panic!("{r:?}") };
        if wrap {
            assert!(label.right() <= 200.0, "wraps at the room: {r:?}");
            assert!(label.height() > 20.0, "wraps: {r:?}");
        } else {
            assert!(label.right() > 200.0, "extends: {r:?}");
            assert!(label.height() < 20.0, "one line: {r:?}");
        }
        assert_eq!(label.left(), go.right() + ui_gap(), "{r:?}");
    }
}

/// egui's default `item_spacing.x` under the vega theme.
fn ui_gap() -> f32 {
    vega().global_style().spacing.item_spacing.x
}

/// A `vstack` that fits its `row` is laid out at its measured width, so
/// its `w-full` children span the stack's width, as in CSS: a horizontal
/// crate separator spans it, and an Input in a stack wider than the
/// Input's maximum width keeps that maximum. On the screen and in an `egui::Area`, and a
/// still frame takes one pass.
#[test]
fn w_full_children_span_a_fitting_stack_in_a_row() {
    use shadcn_egui::components::input::Input;
    use shadcn_egui::components::separator::Separator;
    for host in [Host::Screen, Host::Area(false)] {
        let (passes, r) = settled(&vega(), host, &|ui, _, out| {
            ui.set_max_width(500.0);
            layout::row(ui, 8.0, |ui| {
                let stack = layout::vstack(ui, 4.0, |ui| {
                    out.push(
                        ui.label("A label that is wider than the field's own maximum width")
                            .rect,
                    );
                    out.push(ui.add(Separator::new()).rect);
                    let mut text = String::new();
                    out.push(ui.add(Input::new(&mut text)).rect);
                    ui.min_rect()
                });
                out.push(stack);
                out.push(ui.button("Go").rect);
            });
        });
        let [label, rule, input, stack, go] = r[..] else {
            panic!("{r:?}")
        };
        assert_eq!(stack.width(), label.width(), "{host:?}: {r:?}");
        assert_eq!(rule.x_range(), stack.x_range(), "{host:?}: {r:?}");
        // Text entry fills up to its maximum width (conformance 3.1).
        let field = Theme::vega().metrics.field_max_width;
        assert!(stack.width() > field, "{host:?}: {r:?}");
        assert_eq!(input.left(), stack.left(), "{host:?}: {r:?}");
        assert_eq!(input.width(), field, "{host:?}: {r:?}");
        assert_eq!(go.left(), stack.right() + 8.0, "{host:?}: {r:?}");
        assert_eq!(passes, 1, "{host:?}: a still frame");
    }
}

/// When the text of a fitting `vstack` in a `row` changes, the frame of
/// the change redoes its pass once and never shows the text wrapped at the
/// old width; the next frame lays the stack out at its new width, its
/// separator spanning it, in one pass. On the screen and in an
/// `egui::Area`.
#[test]
fn a_fitting_stack_whose_text_changes_shows_no_wrapped_frame() {
    use shadcn_egui::components::separator::Separator;
    let content = |text: &'static str| {
        move |ui: &mut egui::Ui, _: bool, out: &mut Vec<egui::Rect>| {
            ui.set_max_width(400.0);
            layout::row(ui, 8.0, |ui| {
                let stack = layout::vstack(ui, 4.0, |ui| {
                    out.push(ui.label(text).rect);
                    out.push(ui.add(Separator::new()).rect);
                    ui.min_rect()
                });
                out.push(stack);
            });
        }
    };
    for host in [Host::Screen, Host::Area(false)] {
        let ctx = vega();
        let (_, before) = settled(&ctx, host, &content("Account"));
        let (passes, change) = frame_in(&ctx, host, false, &content("Account settings"));
        assert_eq!(passes, 2, "{host:?}: one discard: {change:?}");
        assert_eq!(
            change[0].height(),
            before[0].height(),
            "{host:?}: not wrapped: {change:?}"
        );
        let (passes, after) = frame_in(&ctx, host, false, &content("Account settings"));
        assert_eq!(passes, 1, "{host:?}: the frame after");
        assert_eq!(after[0].height(), before[0].height(), "{host:?}");
        assert_eq!(
            after[1].x_range(),
            after[2].x_range(),
            "{host:?}: {after:?}"
        );
        assert!(after[2].width() > before[2].width(), "{host:?}: {after:?}");
    }
}

/// A framed child: the crate's `Card` (with a footer when `footer`) or an
/// egui `Frame` with an inner margin of 16. Its rect: the last widget it
/// registered, the box it allocated around its content.
fn framed(ui: &mut egui::Ui, card: bool, footer: bool) -> egui::Rect {
    use shadcn_egui::components::card::Card;
    if card {
        let card = Card::new();
        let card = if footer {
            card.footer(|ui| {
                ui.label("Footer");
            })
        } else {
            card
        };
        card.show(ui, |ui| {
            ui.label("Card");
        });
    } else {
        egui::Frame::new().inner_margin(16.0).show(ui, |ui| {
            ui.label("Frame");
        });
    }
    let layer = ui.layer_id();
    ui.ctx()
        .viewport(|v| v.this_pass.widgets.get_layer(layer).last().map(|w| w.rect))
        .expect("the frame registered its box")
}

/// A framed child in a crate row: an egui `Frame` with an inner margin,
/// a crate `Card` with and without a footer. In a `row` and a `wrap_row`
/// its line is as high as its box with the margin, a `Button` beside it
/// is centred on it, and a stretch item beside it spans it. The card,
/// which sets no width upstream, is as wide as its content, so the
/// button follows it on its line. On the screen and in an `egui::Area`,
/// and a still frame takes one pass.
#[test]
fn a_framed_child_is_one_item_of_a_crate_row() {
    use shadcn_egui::components::button::Button;
    let cases = [(false, false), (true, false), (true, true)];
    for wraps in [false, true] {
        for (card, footer) in cases {
            for host in [Host::Screen, Host::Area(false)] {
                let (passes, r) = settled(&vega(), host, &|ui, _, out| {
                    ui.set_max_width(400.0);
                    let top = ui.cursor().top();
                    let items = |ui: &mut egui::Ui| {
                        out.push(framed(ui, card, footer));
                        out.push(ui.add(Button::new("Go")).rect);
                        out.push(stretch_rule(ui));
                    };
                    if wraps {
                        layout::wrap_row(ui, 8.0, items);
                    } else {
                        layout::row(ui, 8.0, items);
                    }
                    let gap = ui.spacing().item_spacing.y;
                    out.push(egui::Rect::from_x_y_ranges(
                        0.0..=0.0,
                        top..=ui.cursor().top() - gap,
                    ));
                });
                let case = format!("wraps {wraps} card {card} footer {footer} {host:?}: {r:?}");
                let [frame, go, rule, band] = r[..] else {
                    panic!("{case}")
                };
                assert_eq!(rule.left(), go.right() + 8.0, "{case}");
                assert_eq!(passes, 1, "{case}: a still frame");
                assert!(frame.width() < 200.0, "content-sized: {case}");
                assert_eq!(go.left(), frame.right() + 8.0, "{case}");
                assert_eq!(band.height(), frame.height(), "line height: {case}");
                assert_eq!(rule.y_range(), frame.y_range(), "stretch: {case}");
                assert!(
                    (go.center().y - frame.center().y).abs() < 0.5,
                    "centred: {case}"
                );
            }
        }
    }
}

/// Two `vstack`s that shrink in a `row`, each with wrapped text of a
/// fixed line height and a `w-full` separator, keep their size when the
/// theme's body font changes under the same family: the row still ends as
/// one that had the new font from the start.
#[test]
fn a_shrunk_stack_relearns_its_width_when_its_font_changes() {
    use shadcn_egui::components::separator::Separator;
    fn frame(ctx: &egui::Context) -> [egui::Rect; 2] {
        let mut out = [egui::Rect::NOTHING; 2];
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.scope(|ui| {
                ui.set_max_width(280.0);
                layout::row(ui, 8.0, |ui| {
                    for (i, text) in [
                        "Receive emails about new products and offers.",
                        "Get notified when someone mentions you in a comment.",
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        out[i] = layout::vstack(ui, 4.0, |ui| {
                            ui.label(egui::RichText::new(text).line_height(Some(20.0)));
                            ui.add(Separator::new());
                            ui.min_rect()
                        });
                    }
                });
            });
        })
        .drop_without_applying_deltas();
        out
    }
    let oxanium = || Theme::vega().fonts(&shadcn_egui_font_oxanium::FONT, None);
    let ctx = vega();
    let mut before = [egui::Rect::NOTHING; 2];
    for _ in 0..4 {
        before = frame(&ctx);
    }
    oxanium().apply(&ctx);
    let switched = frame(&ctx);
    assert_eq!(
        before.map(|r| r.size()),
        switched.map(|r| r.size()),
        "the case needs an equal size"
    );
    let mut after = switched;
    for _ in 0..4 {
        after = frame(&ctx);
    }
    let fresh_ctx = egui::Context::default();
    oxanium().apply(&fresh_ctx);
    let mut fresh = [egui::Rect::NOTHING; 2];
    for _ in 0..5 {
        fresh = frame(&fresh_ctx);
    }
    assert_ne!(before, fresh, "the case needs another split");
    assert_eq!(after, fresh, "the row relearns the font's widths");
}

/// The rects of a card in `ui` with `add` in its body: the card's box
/// (the last widget it registered) and what `add` returns.
fn card_with(
    ui: &mut egui::Ui,
    add: impl FnOnce(&mut egui::Ui) -> egui::Rect,
) -> (egui::Rect, egui::Rect) {
    use shadcn_egui::components::card::Card;
    let inner = Card::new().show(ui, add);
    let layer = ui.layer_id();
    let card = ui
        .ctx()
        .viewport(|v| v.this_pass.widgets.get_layer(layer).last().map(|w| w.rect))
        .expect("the card registered its box");
    (card, inner)
}

/// A card sets no width upstream, so in a crate row it is a flex item:
/// as wide as its content (its padding, 24 px a side in vega) where the
/// row has room, shrinking with its text wrapped to the room the row's
/// other items leave where it has not. Every style's card is
/// `overflow-hidden`, a scroll container, whose automatic minimum width
/// in a flex row is 0: too narrow for its widest unbreakable content it
/// still takes only the room left, pushes nothing, and clips its content
/// at its box. In a `wrap_row` a card that does not fit beside the button
/// takes a line of its own at the line's width. In a `row` and a
/// `wrap_row`, on the screen and in an `egui::Area`; a still frame takes
/// one pass.
#[test]
fn a_card_is_a_flex_item_of_a_crate_row() {
    use shadcn_egui::components::button::Button;
    const LONG: &str = "Receive emails about new products, features and more.";
    for wraps in [false, true] {
        for host in [Host::Screen, Host::Area(false)] {
            for (room, text, wide) in [
                (400.0, "Short", 0.0),
                (300.0, LONG, 0.0),
                (150.0, "", 200.0),
            ] {
                let (passes, r) = settled(&vega(), host, &|ui, _, out| {
                    ui.set_max_width(room);
                    out.push(ui.max_rect());
                    let items = |ui: &mut egui::Ui| {
                        let mut clip = egui::Rect::NOTHING;
                        let (card, inner) = card_with(ui, |ui| {
                            clip = ui.clip_rect();
                            if wide > 0.0 {
                                boxed(ui, wide, 20.0)
                            } else {
                                ui.label(text).rect
                            }
                        });
                        out.extend([card, inner, clip]);
                        out.push(ui.add(Button::new("Go")).rect);
                    };
                    if wraps {
                        layout::wrap_row(ui, 8.0, items);
                    } else {
                        layout::row(ui, 8.0, items);
                    }
                });
                let case = format!("wraps {wraps} {host:?} room {room}: {r:?}");
                let [space, card, inner, clip, go] = r[..] else {
                    panic!("{case}")
                };
                assert_eq!(passes, 1, "{case}: a still frame");
                assert_eq!(card.left(), space.left(), "{case}");
                if room < 400.0 {
                    // Laid out in the room it got, the card clips there;
                    // laid out unbounded (fitting a `wrap_row` line), its
                    // content cannot overflow it.
                    assert!(clip.left() >= card.left(), "clipped: {case}");
                    assert!(clip.right() <= card.right(), "clipped: {case}");
                }
                if wraps && room < 400.0 {
                    // The card does not fit beside the button: it takes
                    // its own line at the line's width, and the button
                    // starts the next.
                    assert_eq!(card.width(), room, "{case}");
                    assert_eq!(go.left(), card.left(), "{case}");
                    assert_eq!(go.top(), card.bottom() + 8.0, "{case}");
                    continue;
                }
                assert_eq!(go.left(), card.right() + 8.0, "{case}");
                assert_eq!(inner.left(), card.left() + 24.0, "{case}");
                if room == 400.0 {
                    assert_eq!(card.width(), inner.width() + 48.0, "content: {case}");
                } else if room == 300.0 {
                    assert_eq!(go.right(), space.right(), "shrinks: {case}");
                    assert!(inner.height() > 30.0, "wraps: {case}");
                    assert!(inner.right() <= card.right() - 24.0, "{case}");
                } else {
                    assert_eq!(go.right(), space.right(), "shrinks: {case}");
                    assert!(inner.right() > card.right(), "overflows: {case}");
                }
            }
        }
    }
}

/// The card's `overflow-hidden` clips its footer as it clips its body:
/// a footer box wider than the card overflows it, and the footer's clip
/// rect stays inside the card's box, in a column and in a crate row, on
/// the screen and in an `egui::Area`.
#[test]
fn a_card_clips_its_footer_at_its_box() {
    use shadcn_egui::components::card::Card;
    for in_row in [false, true] {
        for host in [Host::Screen, Host::Area(false)] {
            let (passes, r) = settled(&vega(), host, &|ui, _, out| {
                ui.set_max_width(150.0);
                let item = |ui: &mut egui::Ui, out: &mut Vec<egui::Rect>| {
                    let (mut clip, mut foot) = (egui::Rect::NOTHING, egui::Rect::NOTHING);
                    Card::new()
                        .footer(|ui| {
                            clip = ui.clip_rect();
                            foot = boxed(ui, 200.0, 20.0);
                        })
                        .show(ui, |ui| ui.label("Body"));
                    let layer = ui.layer_id();
                    let card = ui
                        .ctx()
                        .viewport(|v| v.this_pass.widgets.get_layer(layer).last().map(|w| w.rect))
                        .expect("the card registered its box");
                    out.extend([card, clip, foot]);
                };
                if in_row {
                    layout::row(ui, 8.0, |ui| item(ui, out));
                } else {
                    item(ui, out);
                }
            });
            let case = format!("in a row {in_row} {host:?}: {r:?}");
            let [card, clip, foot] = r[..] else {
                panic!("{case}")
            };
            assert_eq!(card.width(), 150.0, "{case}");
            assert!(foot.right() > card.right(), "overflows: {case}");
            assert!(clip.left() >= card.left(), "clipped: {case}");
            assert!(clip.right() <= card.right(), "clipped: {case}");
            assert_eq!(passes, 1, "{case}");
        }
    }
}

/// In a column a card spans the available width, as a block does, also
/// inside a `vstack` in a row, where it spans the stack; where the width
/// is unbounded it takes its content's width. A still frame takes one
/// pass.
///
/// The stack is as wide as its label unwrapped (242.84375 in vega), and
/// so is the label's own rect: epaint rounds the wrap width to whole
/// points (243 here) and reports the galley no wider than that, on its GUI
/// grid (`Galley::round_output_to_gui`), which this width already sits on.
/// Under egui 0.34 the label measured 243.0625 and was cut to 243.
#[test]
fn a_card_fills_a_column_and_takes_its_content_width_when_unbounded() {
    let (passes, r) = settled(&vega(), Host::Screen, &|ui, _, out| {
        ui.set_max_width(400.0);
        out.push(ui.max_rect());
        out.push(card_with(ui, |ui| ui.label("Column").rect).0);
        layout::row(ui, 8.0, |ui| {
            let stack = layout::vstack(ui, 4.0, |ui| {
                out.push(ui.label("A label wider than the card's content").rect);
                out.push(card_with(ui, |ui| ui.label("In a stack").rect).0);
                ui.min_rect()
            });
            out.push(stack);
        });
        ui.allocate_ui(egui::vec2(f32::INFINITY, 200.0), |ui| {
            out.extend(<[_; 2]>::from(card_with(ui, |ui| {
                ui.label("Unbounded").rect
            })));
        });
    });
    let [space, column, label, in_stack, stack, unbounded, text] = r[..] else {
        panic!("{r:?}")
    };
    assert_eq!(column.x_range(), space.x_range(), "{r:?}");
    assert_eq!(in_stack.x_range(), stack.x_range(), "{r:?}");
    assert_eq!(stack.width(), 242.84375, "{r:?}");
    assert_eq!(label.width(), stack.width(), "{r:?}");
    assert_eq!(unbounded.width(), text.width() + 48.0, "{r:?}");
    assert_eq!(passes, 1, "{r:?}");
}

/// A stack that fits its row is laid out at its unwrapped width, a
/// fractional one (see
/// `a_card_fills_a_column_and_takes_its_content_width_when_unbounded`):
/// a still frame takes one pass, on the screen and in an `egui::Area`,
/// and on the screen asks for no repaint.
#[test]
fn a_stack_of_a_label_with_a_fractional_width_settles() {
    for host in [Host::Screen, Host::Area(false)] {
        let ctx = vega();
        let (passes, r) = settled(&ctx, host, &|ui, _, out| {
            let row = layout::row(ui, 8.0, |ui| {
                layout::vstack(ui, 4.0, |ui| {
                    out.push(ui.label("A label wider than the card's content").rect);
                });
                ui.min_rect()
            });
            out.push(row);
        });
        let [label, row] = r[..] else { panic!("{r:?}") };
        assert_eq!(passes, 1, "{host:?} {r:?}");
        assert_eq!(row.width(), 242.84375, "{host:?} {r:?}");
        assert_eq!(label.width(), 242.84375, "{host:?} {r:?}");
        // An Area's fade-in asks for repaints while the test's clock
        // stands still.
        if matches!(host, Host::Screen) {
            assert!(!ctx.has_requested_repaint());
        }
    }
}

/// A `space_between` in unbounded room (a card footer where the card is
/// laid out without a width limit) has no free space to put between its
/// sides, as a `justify-between` row in max-content sizing: the right
/// side follows the left one a gap apart (none in vega's footer), and the
/// card around it takes that width plus its footer padding (24 px a side
/// in vega). On its own in unbounded room the row is as wide as its two
/// sides and the gap. In a crate row with room the card is that wide too,
/// as the row measures it unbounded, and the row's next item follows it.
#[test]
fn a_space_between_in_unbounded_room_takes_its_content_width() {
    use shadcn_egui::components::card::Card;
    for in_row in [false, true] {
        let (passes, r) = settled(&vega(), Host::Screen, &|ui, _, out| {
            let body = |ui: &mut egui::Ui, out: &mut Vec<egui::Rect>| {
                let (mut l, mut b, mut gap) = (egui::Rect::NOTHING, egui::Rect::NOTHING, 0.0);
                Card::new()
                    .footer(|ui| {
                        gap = ui.spacing().item_spacing.x;
                        layout::space_between(
                            ui,
                            |ui| l = ui.label("Left side").rect,
                            |ui| b = ui.button("Go").rect,
                        )
                    })
                    .show(ui, |ui| ui.label("Body"));
                let layer = ui.layer_id();
                let card = ui
                    .ctx()
                    .viewport(|v| v.this_pass.widgets.get_layer(layer).last().map(|w| w.rect))
                    .expect("the card registered its box");
                let mut gap2 = 0.0;
                let row = ui
                    .horizontal(|ui| {
                        gap2 = ui.spacing().item_spacing.x;
                        layout::space_between(
                            ui,
                            |ui| {
                                ui.label("Left side");
                            },
                            |ui| {
                                let _ = ui.button("Go");
                            },
                        );
                    })
                    .response
                    .rect;
                out.extend([
                    card,
                    l,
                    b,
                    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(gap, gap2)),
                    row,
                ]);
            };
            if in_row {
                ui.set_max_width(400.0);
                layout::row(ui, 8.0, |ui| body(ui, out));
            } else {
                ui.allocate_ui(egui::vec2(f32::INFINITY, 400.0), |ui| body(ui, out));
            }
        });
        let [card, left, go, gap, row] = r[..] else {
            panic!("{r:?}")
        };
        let case = format!("in a row {in_row}: {r:?}");
        assert_eq!(go.left(), left.right() + gap.width(), "{case}");
        assert_eq!(card.right(), go.right() + 24.0, "{case}");
        if in_row {
            assert_eq!(row.left(), card.right() + 8.0, "{case}");
        } else {
            assert_eq!(
                row.width(),
                left.width() + gap.height() + go.width(),
                "{case}"
            );
        }
        assert_eq!(passes, 1, "{case}");
    }
}

/// `space_between` keeps the source order of its right side, as CSS
/// `justify-between` does: the widgets of `right` show left to right in
/// the order the code adds them, the last one flush with the row's end,
/// in bounded and unbounded room, on screen and in an `Area`, settled in
/// one pass a frame.
#[test]
fn space_between_keeps_the_source_order_of_its_right_side() {
    for host in [Host::Screen, Host::Area(false)] {
        for width in [400.0, f32::INFINITY] {
            let (passes, r) = settled(&vega(), host, &|ui, _, out| {
                ui.allocate_ui(egui::vec2(width, 100.0), |ui| {
                    let end = ui.max_rect().right();
                    let (mut left, mut rects) = (egui::Rect::NOTHING, Vec::new());
                    layout::space_between(
                        ui,
                        |ui| left = ui.label("Left side").rect,
                        |ui| {
                            for b in ["One", "Two", "Three"] {
                                rects.push(ui.button(b).rect);
                            }
                        },
                    );
                    rects.insert(0, left);
                    let row_end = if end.is_finite() {
                        end
                    } else {
                        ui.min_rect().right()
                    };
                    out.extend(rects);
                    out.push(egui::Rect::from_x_y_ranges(row_end..=row_end, 0.0..=0.0));
                });
            });
            let case = format!("{host:?} width {width}: {r:?}");
            let [left, one, two, three, end] = r[..] else {
                panic!("{case}")
            };
            assert!(left.right() <= one.left(), "{case}");
            assert!(one.right() < two.left(), "{case}");
            assert!(two.right() < three.left(), "{case}");
            assert_eq!(three.right(), end.right(), "{case}");
            assert_eq!(passes, 1, "{case}");
        }
    }
}

/// `dialog::footer` keeps the order the code adds its actions in, as
/// upstream's `sm:flex-row sm:justify-end` does: they show left to
/// right, the last one flush with the footer's end, on screen and in an
/// `Area`, settled in one pass a frame.
#[test]
fn dialog_footer_keeps_the_source_order_of_its_actions() {
    use shadcn_egui::components::dialog;
    for host in [Host::Screen, Host::Area(false)] {
        for labels in [&["Cancel", "Save"][..], &["One", "Two", "Three"]] {
            let (passes, r) = settled(&vega(), host, &|ui, _, out| {
                ui.allocate_ui(egui::vec2(400.0, 100.0), |ui| {
                    let end = ui.max_rect().right();
                    dialog::footer(ui, |ui| {
                        for b in labels {
                            out.push(ui.button(*b).rect);
                        }
                    });
                    out.push(egui::Rect::from_x_y_ranges(end..=end, 0.0..=0.0));
                });
            });
            let case = format!("{host:?} {labels:?}: {r:?}");
            let (end, buttons) = r.split_last().expect("rects");
            assert_eq!(buttons.len(), labels.len(), "{case}");
            for pair in buttons.windows(2) {
                assert!(pair[0].right() < pair[1].left(), "{case}");
            }
            let last = buttons.last().expect("buttons");
            assert_eq!(last.right(), end.right(), "{case}");
            assert_eq!(passes, 1, "{case}");
        }
    }
}

/// A card action keeps the order the code adds its widgets in, as the
/// `card-action` cell does: they show left to right, the last one where a
/// single action ends, on screen and in an `Area`, settled in one pass a
/// frame.
#[test]
fn card_action_keeps_the_source_order_of_its_widgets() {
    use shadcn_egui::components::card::{card_header_with_action, Card};
    for host in [Host::Screen, Host::Area(false)] {
        let (passes, r) = settled(&vega(), host, &|ui, _, out| {
            ui.allocate_ui(egui::vec2(320.0, 300.0), |ui| {
                for labels in [&["Go"][..], &["One", "Two", "Three"]] {
                    Card::new().show(ui, |ui| {
                        card_header_with_action(ui, "Title", "Description", |ui| {
                            for b in labels {
                                out.push(ui.button(*b).rect);
                            }
                        });
                    });
                }
            });
        });
        let case = format!("{host:?}: {r:?}");
        let [single, one, two, three] = r[..] else {
            panic!("{case}")
        };
        assert!(one.right() < two.left(), "{case}");
        assert!(two.right() < three.left(), "{case}");
        assert_eq!(three.right(), single.right(), "{case}");
        assert_eq!(passes, 1, "{case}");
    }
}

/// A raw egui widget that fills to infinity (`add_sized` with an
/// infinite width) in a card or a vstack of a crate row or wrap_row in
/// unbounded room
/// makes that item infinitely wide, as it makes an egui `Frame` around it,
/// and the row settles: one pass a frame, no repaint asked for.
#[test]
fn an_infinitely_filling_item_of_a_row_in_unbounded_room_settles() {
    use shadcn_egui::components::card::Card;
    for (card, wrap) in [(false, false), (true, false), (false, true), (true, true)] {
        let ctx = vega();
        let (passes, r) = settled(&ctx, Host::Screen, &|ui, _, out| {
            ui.allocate_ui(egui::vec2(f32::INFINITY, 400.0), |ui| {
                let row = |ui: &mut egui::Ui, add: &mut dyn FnMut(&mut egui::Ui)| {
                    if wrap {
                        layout::wrap_row(ui, 8.0, |ui| add(ui));
                    } else {
                        layout::row(ui, 8.0, |ui| add(ui));
                    }
                };
                row(ui, &mut |ui| {
                    let fill = |ui: &mut egui::Ui| {
                        ui.add_sized([f32::INFINITY, 20.0], egui::Separator::default())
                    };
                    let item = if card {
                        Card::new().show(ui, |ui| fill(ui));
                        let layer = ui.layer_id();
                        ui.ctx()
                            .viewport(|v| {
                                v.this_pass.widgets.get_layer(layer).last().map(|w| w.rect)
                            })
                            .expect("the card registered its box")
                    } else {
                        layout::vstack(ui, 4.0, |ui| fill(ui));
                        ui.min_rect()
                    };
                    out.push(item);
                })
            });
        });
        let case = format!("card {card}, wrap_row {wrap}: {r:?}");
        assert_eq!(r[0].width(), f32::INFINITY, "{case}");
        assert_eq!(passes, 1, "{case}");
        assert!(!ctx.has_requested_repaint(), "{case}");
    }
}

/// One content-sized crate widget (conformance 3.1) per index, with ids
/// of its own per `slot`: a button, a badge, a select trigger and a tab
/// list.
fn content_sized(ui: &mut egui::Ui, widget: usize, slot: usize) -> egui::Response {
    use shadcn_egui::components::{badge::Badge, button::Button, select::Select, tabs::Tabs};
    const OPTIONS: [&str; 2] = ["Apple", "Banana"];
    const IDS: [&str; 3] = ["select-0", "select-1", "select-2"];
    let mut index = 0;
    match widget {
        0 => ui.add(Button::new("Save")),
        1 => ui.add(Badge::new("New")),
        2 => ui.add(Select::new(IDS[slot], &mut index, &OPTIONS)),
        _ => {
            ui.push_id(slot, |ui| ui.add(Tabs::new(&mut index, &["One", "Two"])))
                .inner
        }
    }
}

/// The widest box a frame painted no wider than 400 points: the box of
/// the one widget the frame holds.
fn widest_box(out: &egui::FullOutput) -> egui::Rect {
    common::rect_shapes(out)
        .into_iter()
        .map(|r| r.rect)
        .filter(|r| r.width() <= 400.0)
        .max_by(|a, b| a.width().total_cmp(&b.width()))
        .unwrap_or(egui::Rect::NOTHING)
}

/// A content-sized crate widget in a justified layout takes the layout's
/// width, as egui's `Button` does (conformance 3.1): it paints and senses
/// that width in `add_sized` and in a `top_down_justified` column, on
/// screen and in an `Area`, settled in one pass a frame. Elsewhere it
/// keeps its content width.
#[test]
fn a_content_sized_widget_takes_a_justified_layout_width() {
    for widget in 0..4 {
        for host in [Host::Screen, Host::Area(false)] {
            let mut boxes = Vec::new();
            for place in 0..3 {
                let content = |ui: &mut egui::Ui, _: bool, out: &mut Vec<egui::Rect>| {
                    ui.allocate_ui(egui::vec2(400.0, 400.0), |ui| match place {
                        0 => out.push(content_sized(ui, widget, 0).rect),
                        1 => out.push(
                            ui.add_sized([300.0, 30.0], |ui: &mut egui::Ui| {
                                content_sized(ui, widget, 1)
                            })
                            .rect,
                        ),
                        _ => {
                            ui.allocate_ui_with_layout(
                                egui::vec2(250.0, 100.0),
                                egui::Layout::top_down_justified(egui::Align::Min),
                                |ui| out.push(content_sized(ui, widget, 2).rect),
                            );
                        }
                    });
                };
                let ctx = vega();
                let (passes, r) = settled(&ctx, host, &content);
                let case = format!("widget {widget} {host:?} place {place}: {r:?}");
                assert_eq!(passes, 1, "{case}");
                let mut out = ctx.run_ui(egui::RawInput::default(), |ui| match host {
                    Host::Screen => content(ui, false, &mut Vec::new()),
                    // No fade-in: a faded box paints as meshes, and the
                    // painted width is read from rect shapes.
                    Host::Area(_) => {
                        egui::Area::new(egui::Id::unique("popover"))
                            .fade_in(false)
                            .show(ui.ctx(), |ui| content(ui, false, &mut Vec::new()));
                    }
                });
                out.textures_delta.clear();
                let painted = widest_box(&out);
                assert_eq!(painted.width(), r[0].width(), "{case}: painted {painted:?}");
                boxes.push(painted.width());
            }
            let case = format!("widget {widget} {host:?}: {boxes:?}");
            assert!(boxes[0] < 200.0, "{case}");
            assert_eq!(boxes[1], 300.0, "{case}");
            assert_eq!(boxes[2], 250.0, "{case}");
        }
    }
}

/// A button or badge stretched by a justified layout keeps its content
/// where the recipe places it (`justify-center`): the label is centred in
/// the wider box.
#[test]
fn a_stretched_button_centres_its_label() {
    for widget in 0..2 {
        let (rect, out) = common::measure_output(&Theme::vega(), egui::Theme::Dark, |ui| {
            ui.add_sized([300.0, 30.0], |ui: &mut egui::Ui| {
                content_sized(ui, widget, 0)
            })
        });
        assert_eq!(widest_box(&out).width(), 300.0, "widget {widget}");
        let texts = common::text_shapes(&out);
        let [text] = &texts[..] else {
            panic!("widget {widget}: {texts:?}")
        };
        let centre = text.pos.x + text.galley.rect.center().x;
        assert!(
            (centre - rect.center().x).abs() < 1.0,
            "widget {widget}: label centre {centre}, box {rect:?}"
        );
        assert_eq!(rect.width(), 300.0, "widget {widget}");
    }
}

/// `dialog::footer` applies upstream's `flex-col-reverse gap-2
/// sm:flex-row sm:justify-end` by itself (conformance 3.5): in a window
/// narrower than `sm` (640 px) its actions stack, the last one the code
/// adds on top, each as wide as the footer, a gap apart; from `sm` up they
/// form a row at the end. On screen and in an `Area`, settled in one pass
/// a frame; a resize across `sm` redoes at most one pass.
#[test]
fn dialog_footer_stacks_its_actions_below_sm() {
    use shadcn_egui::components::dialog;
    for host in [Host::Screen, Host::Area(false)] {
        for labels in [&["Cancel", "Save"][..], &["One", "Two", "Three"]] {
            let content = |ui: &mut egui::Ui, _: bool, out: &mut Vec<egui::Rect>| {
                ui.allocate_ui(egui::vec2(400.0, 300.0), |ui| {
                    let room = ui.max_rect();
                    dialog::footer(ui, |ui| {
                        for b in labels {
                            out.push(ui.button(*b).rect);
                        }
                    });
                    out.push(room);
                });
            };
            let ctx = vega();
            for window in [500.0, 800.0, 500.0] {
                let first = frame_in_window(&ctx, host, false, Some(window), &content).0;
                let _ = frame_in_window(&ctx, host, false, Some(window), &content);
                let (passes, r) = frame_in_window(&ctx, host, false, Some(window), &content);
                let case = format!("{host:?} {labels:?} window {window}: {r:?}");
                let (room, buttons) = r.split_last().expect("rects");
                assert_eq!(buttons.len(), labels.len(), "{case}");
                assert_eq!(passes, 1, "{case}");
                assert!(first <= 2, "{case}: {first} passes after the resize");
                if window < 640.0 {
                    let gap = buttons[0].top() - buttons[1].bottom();
                    assert!(gap > 0.0, "{case}");
                    for pair in buttons.windows(2) {
                        assert_eq!(pair[0].top() - pair[1].bottom(), gap, "{case}");
                    }
                    for b in buttons {
                        assert_eq!(b.x_range(), buttons[0].x_range(), "{case}");
                        assert!(b.width() > room.width() - 100.0, "{case}");
                    }
                } else {
                    for pair in buttons.windows(2) {
                        assert!(pair[0].right() < pair[1].left(), "{case}");
                        assert_eq!(pair[0].y_range(), pair[1].y_range(), "{case}");
                    }
                    let last = buttons.last().expect("buttons");
                    assert_eq!(last.right(), room.right(), "{case}");
                }
            }
        }
    }
}

/// A vertical separator outside a crate row takes its own minimum height,
/// 0 (upstream's `self-stretch` with no `h-full`; Chrome draws it 0 px
/// high in a block or a flex column): in a `vstack`, in a plain vertical
/// `Ui` and in a `Ui` of unbounded size. In an unbounded horizontal `Ui`
/// its height stays finite.
#[test]
fn a_vertical_separator_outside_a_row_takes_its_minimum_height() {
    use shadcn_egui::components::separator::Separator;
    let vertical = || Separator::new().vertical();
    let (passes, r) = settled(&vega(), Host::Screen, &|ui, _, out| {
        layout::vstack(ui, 4.0, |ui| out.push(ui.add(vertical()).rect));
        out.push(ui.add(vertical()).rect);
        ui.allocate_ui(egui::vec2(f32::INFINITY, f32::INFINITY), |ui| {
            out.push(ui.add(vertical()).rect)
        });
        ui.allocate_ui_with_layout(
            egui::vec2(f32::INFINITY, f32::INFINITY),
            // `Align::Min`: egui centres any item at infinity in an
            // unbounded height.
            egui::Layout::left_to_right(egui::Align::Min),
            |ui| out.push(ui.add(vertical()).rect),
        );
    });
    let [stack, column, unbounded, row] = r[..] else {
        panic!("{r:?}")
    };
    for (case, rect) in [
        ("vstack", stack),
        ("column", column),
        ("unbounded", unbounded),
    ] {
        assert_eq!(rect.height(), 0.0, "{case}: {rect:?}");
        assert!(rect.is_finite(), "{case}: {rect:?}");
    }
    assert!(row.is_finite(), "unbounded horizontal: {row:?}");
    assert_eq!(passes, 1, "a still frame");
}

/// `dialog::footer` from `sm` up aligns its actions as upstream's
/// `sm:flex-row` with no `items-*` (`align-items: stretch`): a button
/// with its own height sits at the top of the row, so a small button
/// beside a default one shares its top, on screen and in an `Area`.
#[test]
fn dialog_footer_puts_its_actions_at_the_top_of_the_row() {
    use shadcn_egui::components::button::{Button, ButtonSize};
    use shadcn_egui::components::dialog;
    for host in [Host::Screen, Host::Area(false)] {
        let (passes, r) = settled(&vega(), host, &|ui, _, out| {
            ui.allocate_ui(egui::vec2(400.0, 100.0), |ui| {
                dialog::footer(ui, |ui| {
                    out.push(ui.add(Button::new("Later").size(ButtonSize::Sm)).rect);
                    out.push(ui.add(Button::new("Save")).rect);
                });
            });
        });
        let [small, default] = r[..] else {
            panic!("{host:?}: {r:?}")
        };
        assert!(small.height() < default.height(), "{host:?}: {r:?}");
        assert_eq!(small.top(), default.top(), "{host:?}: {r:?}");
        assert_eq!(passes, 1, "{host:?}: a still frame");
    }
}

/// `dialog::footer` from `sm` up is a crate row: a stretch item in it is
/// as high as the footer's tallest other item, on screen and in an
/// `Area`.
#[test]
fn stretch_height_works_in_a_dialog_footer() {
    use shadcn_egui::components::dialog;
    for host in [Host::Screen, Host::Area(false)] {
        let (passes, r) = settled(&vega(), host, &|ui, _, out| {
            ui.allocate_ui(egui::vec2(400.0, 100.0), |ui| {
                dialog::footer(ui, |ui| {
                    out.push(boxed(ui, 10.0, 40.0));
                    out.push(stretch_rule(ui));
                    out.push(boxed(ui, 10.0, 12.0));
                });
            });
        });
        assert_eq!(r[1].height(), 40.0, "{host:?}: {r:?}");
        assert_eq!(passes, 1, "{host:?}: a still frame");
    }
}

/// A crate Label in `dialog::footer` (from `sm` up) is a flex item of its
/// row: it shrinks to the room the actions leave and wraps there, so the
/// last action still ends at the footer's end.
#[test]
fn a_crate_label_in_a_dialog_footer_shrinks_to_the_room_left() {
    use shadcn_egui::components::dialog;
    use shadcn_egui::components::label::Label;
    for host in [Host::Screen, Host::Area(false)] {
        let (passes, r) = settled(&vega(), host, &|ui, _, out| {
            ui.allocate_ui(egui::vec2(260.0, 200.0), |ui| {
                out.push(ui.max_rect());
                dialog::footer(ui, |ui| {
                    out.push(ui.add(Label::new(LONG_LABEL)).rect);
                    out.push(ui.button("Save").rect);
                });
            });
        });
        let [room, label, save] = r[..] else {
            panic!("{host:?}: {r:?}")
        };
        assert!(label.height() > 20.0, "{host:?}: wraps: {r:?}");
        assert!(label.left() >= room.left(), "{host:?}: {r:?}");
        assert_eq!(save.right(), room.right(), "{host:?}: {r:?}");
        assert_eq!(passes, 1, "{host:?}: a still frame");
    }
}

/// `dialog::footer` in a `Ui` of unbounded width is as wide as its
/// actions: `justify-end` in max-content sizing leaves no free space. Its
/// rect stays finite, from `sm` up and below.
#[test]
fn dialog_footer_in_unbounded_room_takes_its_content_width() {
    use shadcn_egui::components::dialog;
    for window in [800.0, 500.0] {
        let content = |ui: &mut egui::Ui, _: bool, out: &mut Vec<egui::Rect>| {
            let footer = ui
                .allocate_ui(egui::vec2(f32::INFINITY, f32::INFINITY), |ui| {
                    dialog::footer(ui, |ui| {
                        out.push(ui.button("Cancel").rect);
                        out.push(ui.button("Save").rect);
                    });
                })
                .response
                .rect;
            out.push(footer);
        };
        let ctx = vega();
        for _ in 0..2 {
            let _ = frame_in_window(&ctx, Host::Screen, false, Some(window), &content);
        }
        let (passes, r) = frame_in_window(&ctx, Host::Screen, false, Some(window), &content);
        let [cancel, save, footer] = r[..] else {
            panic!("window {window}: {r:?}")
        };
        let case = format!("window {window}: {r:?}");
        assert!(footer.is_finite(), "{case}");
        assert!(cancel.is_finite() && save.is_finite(), "{case}");
        let left = cancel.left().min(save.left());
        let right = cancel.right().max(save.right());
        assert_eq!(left - footer.left(), footer.right() - right, "{case}");
        assert_eq!(passes, 1, "{case}");
    }
}

/// `dialog::footer` below `sm` in a `Ui` of unbounded width is
/// upstream's `flex-col-reverse` (`align-items: stretch`) in max-content
/// sizing: the column is as wide as its widest action, and each action
/// is stretched to that width. A label change that narrows the widest
/// action narrows the column again. In bounded room each action stays as
/// wide as the footer. Settled in one pass a frame, on the screen with no
/// repaint asked for.
#[test]
fn dialog_footer_below_sm_in_unbounded_room_stretches_to_its_widest_action() {
    use shadcn_egui::components::dialog;
    for host in [Host::Screen, Host::Area(false)] {
        // One context through the cases: the label change re-measures.
        let ctx = vega();
        for (labels, bounded) in [
            (&["OK", "Save changes", "Cancel"][..], false),
            (&["OK", "Save", "Cancel"][..], false),
            (&["OK", "Save changes", "Cancel"][..], true),
        ] {
            let content = |ui: &mut egui::Ui, _: bool, out: &mut Vec<egui::Rect>| {
                // Each action's natural width, in a plain row.
                ui.horizontal(|ui| {
                    for b in labels {
                        out.push(ui.button(*b).rect);
                    }
                });
                let size = if bounded {
                    egui::vec2(400.0, 300.0)
                } else {
                    egui::vec2(f32::INFINITY, f32::INFINITY)
                };
                ui.allocate_ui(size, |ui| {
                    out.push(ui.max_rect());
                    dialog::footer(ui, |ui| {
                        for b in labels {
                            out.push(ui.button(*b).rect);
                        }
                    });
                });
            };
            for _ in 0..3 {
                let _ = frame_in_window(&ctx, host, false, Some(500.0), &content);
            }
            let (passes, r) = frame_in_window(&ctx, host, false, Some(500.0), &content);
            let case = format!("{host:?} {labels:?} bounded {bounded}: {r:?}");
            let (natural, rest) = r.split_at(labels.len());
            let (room, actions) = rest.split_first().expect("room");
            assert_eq!(actions.len(), labels.len(), "{case}");
            let widest = natural.iter().map(|n| n.width()).fold(0.0, f32::max);
            for a in actions {
                assert!(a.is_finite(), "{case}");
                assert_eq!(a.x_range(), actions[0].x_range(), "{case}");
                if bounded {
                    assert!(a.width() > room.width() - 100.0, "{case}");
                } else {
                    assert_eq!(a.width(), widest, "{case}");
                }
            }
            assert_eq!(passes, 1, "{case}");
            if matches!(host, Host::Screen) {
                assert!(!ctx.has_requested_repaint(), "{case}");
            }
        }
    }
}

/// A Tabs list in a horizontally justified layout takes the layout's
/// width and shares it among its triggers as their `flex-1` does: equal
/// widths, each label centred in its trigger, settled in one pass a
/// frame, on screen and in an `Area`.
#[test]
fn a_justified_tabs_list_shares_its_width_equally() {
    use shadcn_egui::components::tabs::Tabs;
    for host in [Host::Screen, Host::Area(false)] {
        let content = |ui: &mut egui::Ui, _: bool, out: &mut Vec<egui::Rect>| {
            ui.allocate_ui_with_layout(
                egui::vec2(360.0, 100.0),
                egui::Layout::top_down_justified(egui::Align::Min),
                |ui| {
                    let mut tab = 0;
                    let layer = ui.layer_id();
                    let before = ui
                        .ctx()
                        .viewport(|v| v.this_pass.widgets.get_layer(layer).count());
                    let list = ui
                        .add(Tabs::new(&mut tab, &["A", "Longer label", "C"]))
                        .rect;
                    out.push(list);
                    ui.ctx().viewport(|v| {
                        out.extend(
                            v.this_pass
                                .widgets
                                .get_layer(layer)
                                .skip(before)
                                // The triggers: the list's own nodes
                                // (its `tablist` node) sense no click.
                                .filter(|w| w.sense.senses_click())
                                .map(|w| w.rect)
                                .filter(|r| *r != list && list.contains_rect(*r)),
                        )
                    });
                },
            );
        };
        let ctx = vega();
        let (passes, r) = settled(&ctx, host, &content);
        let case = format!("{host:?}: {r:?}");
        let (list, triggers) = r.split_first().expect("list");
        assert_eq!(list.width(), 360.0, "{case}");
        assert_eq!(triggers.len(), 3, "{case}");
        for t in triggers {
            assert!((t.width() - triggers[0].width()).abs() < 0.01, "{case}");
        }
        assert_eq!(passes, 1, "{case}");
        // The same frame again, with the rects on the screen, to compare
        // with the painted labels.
        let mut abs = Vec::new();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| match host {
            Host::Screen => content(ui, false, &mut abs),
            Host::Area(_) => {
                egui::Area::new(egui::Id::unique("popover"))
                    .show(ui.ctx(), |ui| content(ui, false, &mut abs));
            }
        });
        out.textures_delta.clear();
        let texts = common::text_shapes(&out);
        assert_eq!(texts.len(), 3, "{case}");
        for (t, trigger) in texts.iter().zip(&abs[1..]) {
            let centre = t.pos.x + t.galley.rect.center().x;
            assert!(
                (centre - trigger.center().x).abs() < 1.0,
                "{case}: label centre {centre}, trigger {trigger:?}"
            );
        }
    }
}

/// A horizontal Field in a column narrower than its label and control
/// together keeps to the column: the control stays inside it and the row
/// does not run past it, settled in one pass a frame. In a crate row it is
/// one item that starts after the items before it.
#[test]
fn a_horizontal_field_keeps_to_a_narrow_column_and_a_crate_row() {
    use shadcn_egui::components::field::Field;
    for host in [Host::Screen, Host::Area(false)] {
        for in_row in [false, true] {
            let (passes, r) = settled(&vega(), host, &|ui, _, out| {
                ui.set_max_width(180.0);
                out.push(ui.max_rect());
                let add = |ui: &mut egui::Ui, out: &mut Vec<egui::Rect>| {
                    let row = Field::new()
                        .horizontal()
                        .label("A name that does not fit")
                        .show(ui, |ui| {
                            out.push(ui.add(egui::Label::new("ok")).rect);
                        })
                        .response
                        .rect;
                    out.push(row);
                };
                if in_row {
                    layout::row(ui, 8.0, |ui| {
                        out.push(ui.button("Go").rect);
                        add(ui, out);
                    });
                } else {
                    add(ui, out);
                }
            });
            let case = format!("{host:?} in_row {in_row}: {r:?}");
            let (column, row, control) = if in_row {
                let [column, go, control, row] = r[..] else {
                    panic!("{case}")
                };
                assert!(row.left() >= go.right(), "{case}");
                (column, row, control)
            } else {
                let [column, control, row] = r[..] else {
                    panic!("{case}")
                };
                (column, row, control)
            };
            assert!(row.right() <= column.right() + 0.01, "{case}");
            assert!(control.right() <= column.right() + 0.01, "{case}");
            assert!(control.left() > row.left(), "{case}");
            assert_eq!(passes, 1, "{case}");
        }
    }
}

/// A crate row is as high as its tallest item (conformance 3.3: egui's
/// `interact_size` is no parent height): in a `Ui` whose `interact_size.y`
/// is 60, a row of 12 and 20 point boxes is 20 high, and its items sit in
/// it. On the screen and in an `egui::Area`; a still frame takes one pass.
#[test]
fn crate_rows_are_as_high_as_their_tallest_item() {
    type Row = fn(&mut egui::Ui, &mut dyn FnMut(&mut egui::Ui));
    let rows: [(&str, Row); 3] = [
        ("row", |ui, add| layout::row(ui, 8.0, |ui| add(ui))),
        ("wrap_row", |ui, add| {
            layout::wrap_row(ui, 8.0, |ui| add(ui))
        }),
        ("space_between", |ui, add| {
            let add = std::cell::RefCell::new(add);
            layout::space_between(ui, |ui| (add.borrow_mut())(ui), |_| {});
        }),
    ];
    for (name, row) in rows {
        for host in [Host::Screen, Host::Area(false)] {
            let (passes, r) = settled(&vega(), host, &|ui, _, out| {
                ui.spacing_mut().interact_size.y = 60.0;
                let mut items = Vec::new();
                let outer = ui
                    .scope(|ui| {
                        row(ui, &mut |ui| {
                            items.push(boxed(ui, 10.0, 12.0));
                            items.push(boxed(ui, 10.0, 20.0));
                        })
                    })
                    .response
                    .rect;
                out.push(outer);
                out.extend(items);
            });
            let case = format!("{name} {host:?}: {r:?}");
            assert_eq!(r[0].height(), 20.0, "{case}");
            assert_eq!(r[2].y_range(), r[0].y_range(), "{case}");
            assert_eq!(r[1].center().y, r[0].center().y, "{case}");
            assert_eq!(passes, 1, "{case}");
        }
    }
}

/// A card footer is as high as its tallest item, not egui's
/// `interact_size`: a footer 10 points taller makes the card 10 points
/// taller, also below `interact_size.y`.
#[test]
fn a_card_footer_is_as_high_as_its_tallest_item() {
    use shadcn_egui::components::card::Card;
    let height = |tall: f32| {
        let (passes, r) = settled(&vega(), Host::Screen, &move |ui, _, out| {
            ui.spacing_mut().interact_size.y = 60.0;
            ui.set_max_width(300.0);
            Card::new()
                .footer(|ui| {
                    boxed(ui, 10.0, 12.0);
                    boxed(ui, 10.0, tall);
                })
                .show(ui, |ui| {
                    ui.label("body");
                });
            out.push(ui.min_rect());
        });
        assert_eq!(passes, 1, "tall {tall}");
        r[0].height()
    };
    assert_eq!(height(30.0) - height(20.0), 10.0);
}

/// A dialog footer from `sm` up is as high as its tallest action, not
/// egui's `interact_size`: an action 10 points taller makes the footer
/// 10 points taller, also below `interact_size.y`.
#[test]
fn a_dialog_footer_is_as_high_as_its_tallest_action() {
    use shadcn_egui::components::dialog;
    let height = |tall: f32| {
        let (passes, r) = settled(&vega(), Host::Screen, &move |ui, _, out| {
            ui.spacing_mut().interact_size.y = 60.0;
            let r = ui
                .allocate_ui(egui::vec2(400.0, 200.0), |ui| {
                    dialog::footer(ui, |ui| {
                        boxed(ui, 10.0, 12.0);
                        boxed(ui, 10.0, tall);
                    });
                })
                .response
                .rect;
            out.push(r);
        });
        assert_eq!(passes, 1, "tall {tall}");
        r[0].height()
    };
    assert_eq!(height(30.0) - height(20.0), 10.0);
}

/// A horizontal Field (`items-center`) is as high as its taller child,
/// the label's line or the control, not egui's `interact_size`, and
/// centres both in it; it grows with a taller control and shrinks again
/// when it goes. On the screen and in an `egui::Area`; a still frame takes
/// one pass.
#[test]
fn a_horizontal_field_is_as_high_as_its_label_or_control() {
    use shadcn_egui::components::field::Field;
    let label = common::measure(&Theme::vega(), egui::Theme::Light, |ui| {
        Field::new()
            .horizontal()
            .label("Name")
            .show(ui, |_| {})
            .response
    })
    .height();
    for host in [Host::Screen, Host::Area(false)] {
        let ctx = vega();
        for tall in [30.0, 4.0] {
            let (passes, r) = settled(&ctx, host, &move |ui, _, out| {
                ui.spacing_mut().interact_size.y = 60.0;
                ui.set_max_width(380.0);
                let mut control = egui::Rect::NOTHING;
                let row = Field::new()
                    .horizontal()
                    .label("Name")
                    .show(ui, |ui| control = boxed(ui, 10.0, tall))
                    .response
                    .rect;
                out.extend([row, control]);
            });
            let case = format!("{host:?} tall {tall}: {r:?}");
            assert_eq!(r[0].height(), label.max(tall), "{case}");
            assert_eq!(r[1].center().y, r[0].center().y, "{case}");
            assert_eq!(passes, 1, "{case}");
        }
    }
}

/// A checkbox's or switch's hit area (`after:absolute after:-inset-*`)
/// takes no part in the row's layout, as an absolute box in a flex row:
/// a `space_between` row of a label and the control is as high as the
/// taller of the two, and a stretch item beside the control is as high
/// as the control's box.
#[test]
fn a_hit_area_is_no_row_content() {
    use shadcn_egui::components::{checkbox::checkbox, label::label, switch::toggle};
    for switch in [false, true] {
        let (passes, r) = settled(&vega(), Host::Screen, &move |ui, _, out| {
            ui.set_max_width(300.0);
            let out = std::cell::RefCell::new(out);
            let row = ui
                .scope(|ui| {
                    layout::space_between(
                        ui,
                        |ui| {
                            let r = label(ui, "Accept terms").rect;
                            out.borrow_mut().push(r);
                        },
                        |ui| {
                            let mut on = true;
                            let r = if switch {
                                toggle(ui, &mut on).rect
                            } else {
                                checkbox(ui, &mut on).rect
                            };
                            let rule = stretch_rule(ui);
                            out.borrow_mut().extend([r, rule]);
                        },
                    );
                })
                .response
                .rect;
            out.borrow_mut().push(row);
        });
        let case = format!("switch {switch}: {r:?}");
        let [label, control, rule, row] = r[..] else {
            panic!("{case}")
        };
        let content = label.height().max(control.height());
        assert!(content < 20.0, "{case}");
        assert_eq!(row.height(), content, "{case}");
        assert_eq!(rule.height(), content, "{case}");
        assert_eq!(passes, 1, "{case}");
    }
}

/// A checkbox's or switch's larger click target (upstream
/// `after:absolute after:-inset-*`) takes no part in the row's layout: a
/// crate `row` or `space_between` of a label and the control is as high
/// as its tallest visible item, as in the browser, not as the target.
#[test]
fn a_row_of_a_label_and_a_check_control_is_as_high_as_its_content() {
    use shadcn_egui::components::checkbox::Checkbox;
    use shadcn_egui::components::label::Label;
    use shadcn_egui::components::switch::Switch;
    type Row = fn(&mut egui::Ui, &mut dyn FnMut(&mut egui::Ui));
    let rows: [(&str, Row); 2] = [
        ("row", |ui, add| layout::row(ui, 8.0, |ui| add(ui))),
        ("space_between", |ui, add| {
            let add = std::cell::RefCell::new(add);
            layout::space_between(ui, |ui| (add.borrow_mut())(ui), |_| {});
        }),
    ];
    type Control = fn(&mut egui::Ui) -> egui::Rect;
    let controls: [(&str, Control); 2] = [
        ("checkbox", |ui| ui.add(Checkbox::new(&mut false)).rect),
        ("switch", |ui| ui.add(Switch::new(&mut false)).rect),
    ];
    for (name, row) in rows {
        for (control, add) in controls {
            let (passes, r) = settled(&vega(), Host::Screen, &|ui, _, out| {
                let mut items = Vec::new();
                let outer = ui
                    .scope(|ui| {
                        row(ui, &mut |ui| {
                            items.push(ui.add(Label::new("Email")).rect);
                            items.push(add(ui));
                        })
                    })
                    .response
                    .rect;
                out.push(outer);
                out.extend(items);
            });
            let case = format!("{name} {control}: {r:?}");
            let content = r[1].height().max(r[2].height());
            assert_eq!(r[0].height(), content, "{case}");
            assert_eq!(passes, 1, "{case}");
        }
    }
}

/// A slider's larger thumb target (`after:absolute after:-inset-*`) takes
/// no part in a crate row's layout: a `row` of one slider is as high as
/// the slider, in every style (mira and lyra have a 12 px slider and an
/// 8 px vertical target inset).
#[test]
fn a_row_of_a_slider_is_as_high_as_the_slider() {
    use shadcn_egui::components::slider::Slider;
    for (name, theme, _) in common::snapshot_themes()
        .into_iter()
        .filter(|(n, ..)| n.ends_with("light"))
    {
        let ctx = egui::Context::default();
        theme.apply(&ctx);
        let (passes, r) = settled(&ctx, Host::Screen, &|ui, _, out| {
            let mut slider = egui::Rect::NOTHING;
            let row = ui
                .scope(|ui| {
                    layout::row(ui, 8.0, |ui| {
                        ui.set_width(300.0);
                        let mut v = 50.0;
                        slider = ui.add(Slider::new(&mut v, 0.0..=100.0).label("V")).rect;
                    })
                })
                .response
                .rect;
            out.extend([row, slider]);
        });
        let case = format!("{name}: {r:?}");
        assert_eq!(r[0].height(), r[1].height(), "{case}");
        assert_eq!(passes, 1, "{case}");
    }
}

/// An app's own control, built on the public API only, keeps a crate row
/// content-high with a hit target larger than its box
/// (`after:absolute after:-inset-*`): the row and a stretch item beside
/// the control are as high as the label or the box, not as the target.
#[test]
fn an_app_control_with_a_hit_area_keeps_a_crate_row_content_high() {
    use shadcn_egui::components::{label::label, shared::hit_area};
    let (passes, r) = settled(&vega(), Host::Screen, &|ui, _, out| {
        let mut items = Vec::new();
        let row = ui
            .scope(|ui| {
                layout::row(ui, 8.0, |ui| {
                    items.push(label(ui, "Email").rect);
                    let (rect, base) =
                        layout::allocate_item(ui, egui::vec2(16.0, 16.0), egui::Sense::hover());
                    let hit = rect.expand2(egui::vec2(12.0, 8.0));
                    let resp = hit_area(ui, hit, base.id.with("hit"), egui::Sense::click());
                    items.extend([rect, resp.rect, stretch_rule(ui)]);
                })
            })
            .response
            .rect;
        out.push(row);
        out.extend(items);
    });
    let case = format!("{r:?}");
    let [row, label, control, hit, rule] = r[..] else {
        panic!("{case}")
    };
    assert_eq!(hit.height(), control.height() + 16.0, "{case}");
    let content = label.height().max(control.height());
    assert_eq!(row.height(), content, "{case}");
    assert_eq!(rule.height(), content, "{case}");
    assert_eq!(passes, 1, "{case}");
}

/// The hit areas a crate row skips are kept per viewport: an immediate
/// viewport shown inside a row, with its own checkbox, leaves the parent
/// row's checkbox target out of the row's height.
#[test]
fn a_hit_area_stays_no_row_content_across_an_immediate_viewport() {
    use shadcn_egui::components::{checkbox::checkbox, label::label};
    // A backend with real immediate viewports, as eframe's: the child
    // runs its own pass, nested in the parent's.
    egui::Context::set_immediate_viewport_renderer(|ctx, mut viewport| {
        let id = viewport.ids.this;
        let input = egui::RawInput {
            viewport_id: id,
            viewports: std::iter::once((id, egui::ViewportInfo::default())).collect(),
            ..Default::default()
        };
        ctx.run_ui(input, |ui| (viewport.viewport_ui_cb)(ui))
            .drop_without_applying_deltas();
    });
    let ctx = vega();
    ctx.set_embed_viewports(false);
    // The parent's pass numbers run ahead of the child's.
    for _ in 0..2 {
        let _ = frame_in(&ctx, Host::Screen, false, &|_, _, _| {});
    }
    let (passes, r) = settled(&ctx, Host::Screen, &|ui, _, out| {
        let mut items = Vec::new();
        let row = ui
            .scope(|ui| {
                layout::row(ui, 8.0, |ui| {
                    items.push(label(ui, "Email").rect);
                    items.push(checkbox(ui, &mut false).rect);
                    ui.ctx().show_viewport_immediate(
                        egui::ViewportId::from_hash_of("child"),
                        egui::ViewportBuilder::default(),
                        |ui, class| {
                            assert!(matches!(class, egui::ViewportClass::Immediate));
                            checkbox(ui, &mut false);
                        },
                    );
                })
            })
            .response
            .rect;
        out.push(row);
        out.extend(items);
    });
    let case = format!("{r:?}");
    assert_eq!(r[0].height(), r[1].height().max(r[2].height()), "{case}");
    assert_eq!(passes, 1, "{case}");
}

/// A crate row is as high as a block item in it, an alert, a card or a
/// textarea, and centres a smaller item beside it: in `row` and
/// `space_between`, on the screen and in an `egui::Area`; a still frame
/// takes one pass.
#[test]
fn a_crate_row_is_as_high_as_a_block_item() {
    use shadcn_egui::components::alert::Alert;
    use shadcn_egui::components::card::Card;
    use shadcn_egui::components::textarea::Textarea;
    type Item = fn(&mut egui::Ui) -> egui::Rect;
    let items: [(&str, Item); 3] = [
        ("alert", |ui| {
            ui.add(
                Alert::new()
                    .title("Heads up")
                    .description("A longer description."),
            )
            .rect
        }),
        ("card", |ui| {
            ui.scope(|ui| {
                Card::new()
                    .footer(|ui| {
                        ui.label("footer");
                    })
                    .show(ui, |ui| {
                        ui.label("body");
                    })
            })
            .response
            .rect
        }),
        ("textarea", |ui| {
            let mut text = String::from("one\ntwo\nthree");
            ui.add(Textarea::new(&mut text)).rect
        }),
    ];
    type Row = fn(&mut egui::Ui, &mut dyn FnMut(&mut egui::Ui));
    let rows: [(&str, Row); 2] = [
        ("row", |ui, add| layout::row(ui, 8.0, |ui| add(ui))),
        ("space_between", |ui, add| {
            let add = std::cell::RefCell::new(add);
            layout::space_between(ui, |ui| (add.borrow_mut())(ui), |_| {});
        }),
    ];
    for (row_name, row) in rows {
        for (item_name, item) in items {
            for host in [Host::Screen, Host::Area(false)] {
                let (passes, r) = settled(&vega(), host, &|ui, _, out| {
                    ui.set_max_width(400.0);
                    let mut rects = Vec::new();
                    let outer = ui
                        .scope(|ui| {
                            row(ui, &mut |ui| {
                                rects.push(boxed(ui, 10.0, 12.0));
                                ui.scope(|ui| {
                                    ui.set_max_width(300.0);
                                    rects.push(item(ui));
                                });
                            })
                        })
                        .response
                        .rect;
                    out.push(outer);
                    out.extend(rects);
                });
                let case = format!("{row_name} {item_name} {host:?}: {r:?}");
                assert!(r[2].height() > 12.0, "{case}");
                assert_eq!(r[0].height(), r[2].height(), "{case}");
                assert_eq!(r[2].y_range(), r[0].y_range(), "{case}");
                assert_eq!(r[1].center().y, r[0].center().y, "{case}");
                assert_eq!(passes, 1, "{case}");
            }
        }
    }
}

/// A progress bar beside a slider: the row is as high as the taller of
/// the two drawn bars, not the slider's thumb target, and the progress
/// bar is centred in it, in every style.
#[test]
fn a_row_of_a_progress_and_a_slider_is_as_high_as_the_bars() {
    use shadcn_egui::components::progress::Progress;
    use shadcn_egui::components::slider::Slider;
    for (name, theme, _) in common::snapshot_themes()
        .into_iter()
        .filter(|(n, ..)| n.ends_with("light"))
    {
        let ctx = egui::Context::default();
        theme.apply(&ctx);
        let (passes, r) = settled(&ctx, Host::Screen, &|ui, _, out| {
            let (mut progress, mut slider) = (egui::Rect::NOTHING, egui::Rect::NOTHING);
            let row = ui
                .scope(|ui| {
                    layout::row(ui, 8.0, |ui| {
                        ui.scope(|ui| {
                            ui.set_max_width(120.0);
                            progress = ui.add(Progress::new(0.4)).rect;
                        });
                        ui.scope(|ui| {
                            ui.set_max_width(120.0);
                            let mut v = 50.0;
                            slider = ui.add(Slider::new(&mut v, 0.0..=100.0).label("V")).rect;
                        });
                    })
                })
                .response
                .rect;
            out.extend([row, progress, slider]);
        });
        let case = format!("{name}: {r:?}");
        assert_eq!(r[0].height(), r[1].height().max(r[2].height()), "{case}");
        assert_eq!(r[1].center().y, r[0].center().y, "{case}");
        assert_eq!(passes, 1, "{case}");
    }
}

/// Two `space_between` rows of a label and a control in a card, as the
/// gallery's "Checkbox, Switch, Slider and Select" group: per frame, the
/// card's height after the frame's last pass, the frame's passes and its
/// repaint delay. The theme is applied before the first frame, or by
/// the first pass itself (`in_pass`), as `gallery_ui` applies its preset.
fn label_rows_frames(in_pass: bool) -> Vec<(f32, usize, std::time::Duration)> {
    use shadcn_egui::components::{checkbox::checkbox, label::label, switch::toggle};
    let ctx = egui::Context::default();
    if !in_pass {
        Theme::vega().apply(&ctx);
    }
    let (mut a, mut b) = (false, false);
    (0..4)
        .map(|frame| {
            let mut height = 0.0;
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                if in_pass && frame == 0 {
                    Theme::vega().apply(ui.ctx());
                }
                height = ui
                    .scope(|ui| {
                        ui.set_width(300.0);
                        shadcn_egui::components::card::Card::new().show(ui, |ui| {
                            layout::vstack(ui, 16.0, |ui| {
                                layout::space_between(
                                    ui,
                                    |ui| drop(label(ui, "Accept terms")),
                                    |ui| drop(checkbox(ui, &mut a)),
                                );
                                layout::space_between(
                                    ui,
                                    |ui| drop(label(ui, "Airplane mode")),
                                    |ui| drop(toggle(ui, &mut b)),
                                );
                            });
                        });
                    })
                    .response
                    .rect
                    .height();
            });
            out.textures_delta.clear();
            let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            (height, out.platform_output.num_completed_passes, delay)
        })
        .collect()
}

/// A theme applied inside the first pass settles by the end of the second
/// frame, then a still frame takes one pass and asks for no repaint.
///
/// egui swaps in the theme's fonts only at the next pass, so the first
/// pass measures the labels in egui's default font; the second pass gives
/// each label that narrower width (a flex item's width from the previous
/// pass) and its wider Inter text wraps, and the frame has no third pass
/// to undo it. The second frame redoes one pass. Applied before the first
/// frame, the theme's fonts are there from the first pass on.
#[test]
fn a_theme_applied_in_the_first_pass_settles_by_the_second_frame() {
    let before = label_rows_frames(false);
    let settled = before[1].0;
    for (frame, &(height, passes, delay)) in before.iter().enumerate().skip(1) {
        assert_eq!(height, settled, "applied before, frame {frame}");
        assert_eq!(passes, 1, "applied before, frame {frame}: a still frame");
        assert_eq!(
            delay,
            std::time::Duration::MAX,
            "applied before, frame {frame}"
        );
    }
    let in_pass = label_rows_frames(true);
    assert!(in_pass[0].1 <= 2, "{in_pass:?}");
    assert_eq!(
        in_pass[1].0, settled,
        "the second frame ends settled: {in_pass:?}"
    );
    for (frame, &(height, passes, delay)) in in_pass.iter().enumerate().skip(2) {
        assert_eq!(height, settled, "applied in pass, frame {frame}");
        assert_eq!(passes, 1, "applied in pass, frame {frame}: a still frame");
        assert_eq!(
            delay,
            std::time::Duration::MAX,
            "applied in pass, frame {frame}"
        );
    }
}

/// Frames of this content, 1/60 s apart, in a room of this width; with `discards`
/// the app has the first pass of each discarded. Gives the reasons for more passes
/// and the wait for the next frame, both of the last frame.
fn last_of_frames(
    width: f32,
    discards: bool,
    mut add: impl FnMut(&mut egui::Ui),
) -> (Vec<String>, std::time::Duration) {
    let ctx = vega();
    let mut last = (vec![], std::time::Duration::ZERO);
    for i in 0..40 {
        let size = egui::vec2(width, 600.0);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            time: Some(f64::from(i) / 60.0),
            ..Default::default()
        };
        let out = common::no_textures(ctx.run_ui(input, |ui| {
            if discards && ui.ctx().current_pass_index() == 0 {
                ui.ctx().request_discard("the app");
            }
            add(ui);
        }));
        let why = out.platform_output.request_discard_reasons.iter();
        let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        last = (why.map(ToString::to_string).collect(), delay);
    }
    last
}

/// A `wrap_row` directly in a `wrap_row` rests: a still frame has one pass.
#[test]
fn a_wrap_row_in_a_wrap_row_rests() {
    use shadcn_egui::components::button::Button;
    for width in [120.0, 200.0, 333.3, 800.0] {
        let (why, delay) = last_of_frames(width, false, |ui| {
            layout::wrap_row(ui, 8.0, |ui| {
                ui.add(Button::new("before"));
                layout::wrap_row(ui, 8.0, |ui| {
                    for i in 0..4 {
                        ui.add(Button::new(format!("Button {i}")));
                        layout::vstack(ui, 4.0, |ui| ui.label(format!("Stack {i}")));
                    }
                });
                ui.add(Button::new("after"));
            });
        });
        assert!(why.is_empty(), "{width}: {why:?}");
        assert_eq!(delay, std::time::Duration::MAX, "{width}");
    }
}

/// The same with stacks, where the nested row goes to the next line.
#[test]
fn stacks_in_a_wrap_row_in_a_wrap_row_rest() {
    for width in [90.0, 150.0, 200.0, 333.3, 800.0] {
        let (why, delay) = last_of_frames(width, false, |ui| {
            layout::wrap_row(ui, 24.0, |ui| {
                layout::vstack(ui, 4.0, |ui| boxed(ui, 100.0, 30.0));
                layout::wrap_row(ui, 16.0, |ui| {
                    for _ in 0..3 {
                        layout::vstack(ui, 4.0, |ui| boxed(ui, 60.0, 20.0));
                    }
                });
            });
        });
        assert!(why.is_empty(), "{width}: {why:?}");
        assert_eq!(delay, std::time::Duration::MAX, "{width}");
    }
}

/// A stack once wider than its `wrap_row` line goes back beside the item before
/// it when its content gets smaller, and the row rests.
#[test]
fn a_stack_that_shrinks_goes_back_to_its_line() {
    use shadcn_egui::components::card::Card;
    const LONG: &str = "a text that is a good deal wider than the whole line of the row";
    type Stack = fn(&mut egui::Ui, bool) -> egui::Rect;
    let stacks: [(&str, Stack); 3] = [
        ("box", |ui, wide| {
            layout::vstack(ui, 4.0, |ui| {
                boxed(ui, if wide { 400.0 } else { 60.0 }, 20.0)
            })
        }),
        ("text", |ui, wide| {
            layout::vstack(ui, 4.0, |ui| {
                ui.label(if wide { LONG } else { "short" }).rect
            })
        }),
        ("card", |ui, wide| {
            let text = if wide { LONG } else { "short" };
            Card::new().show(ui, |ui| ui.label(text).rect)
        }),
    ];
    for (name, stack) in stacks {
        let run = |wide_frames: std::ops::Range<usize>, discards: bool| {
            let (mut frame, mut at) = (0, egui::Rect::NOTHING);
            let (why, delay) = last_of_frames(300.0, discards, |ui| {
                // A frame can have several passes.
                if ui.ctx().current_pass_index() == 0 {
                    frame += 1;
                }
                layout::wrap_row(ui, 8.0, |ui| {
                    boxed(ui, 100.0, 20.0);
                    at = stack(ui, wide_frames.contains(&frame));
                });
            });
            assert!(why.is_empty(), "{name} {discards}: {why:?}");
            assert_eq!(delay, std::time::Duration::MAX, "{name} {discards}");
            at
        };
        let never = run(0..0, false);
        for discards in [false, true] {
            let first = run(0..10, discards);
            assert_eq!(first, never, "{name} {discards}: wide first");
            let between = run(5..10, discards);
            assert_eq!(between, never, "{name} {discards}: wide in between");
            // A stack that stays wide rests on a line of its own.
            let wide = run(0..100, discards);
            assert!(wide.top() > never.bottom(), "{name} {discards}: {wide}");
        }
    }
}

/// A `wrap_row` of several lines beside a higher item is centred with all its
/// lines, also after it gets another line.
#[test]
fn a_wrap_row_of_several_lines_is_centred_as_a_whole() {
    for wrapping in [false, true] {
        for boxes in [2, 4, 6] {
            let mut high = egui::Rect::NOTHING;
            let mut all = egui::Rect::NOTHING;
            let mut frame = 0;
            let (why, _) = last_of_frames(400.0, false, |ui| {
                frame += 1;
                all = egui::Rect::NOTHING;
                let mut add = |ui: &mut egui::Ui| {
                    high = boxed(ui, 100.0, 200.0);
                    ui.scope(|ui| {
                        ui.set_max_width(130.0);
                        layout::wrap_row(ui, 10.0, |ui| {
                            // Two on a line.
                            for _ in 0..if frame < 10 { 2 } else { boxes } {
                                all |= boxed(ui, 60.0, 20.0);
                            }
                        });
                    });
                };
                if wrapping {
                    layout::wrap_row(ui, 8.0, |ui| add(ui));
                } else {
                    layout::row(ui, 8.0, |ui| add(ui));
                }
            });
            let what = format!("{wrapping} {boxes}: {high} {all}");
            assert!(why.is_empty(), "{what} {why:?}");
            assert_eq!(all.height(), boxes as f32 / 2.0 * 30.0 - 10.0, "{what}");
            assert!((all.center().y - high.center().y).abs() < 0.1, "{what}");
        }
    }
}

/// Outside a `Table`'s cell, `capped_width` is the request, at most the room
/// `Ui::available_width` gives, at least the content's minimum.
#[test]
fn capped_width_takes_the_room_of_the_ui_outside_a_table() {
    fn check(ui: &egui::Ui, what: &str, seen: &mut usize) {
        let room = ui.available_width();
        for min in [0.0, 30.0, 5000.0] {
            for asked in [0.0, 50.0, 299.5, 4000.0, f32::INFINITY] {
                let want = asked.min(room);
                let want = if want.is_finite() { want.max(min) } else { min };
                let got = layout::capped_width(ui, asked, min);
                assert_eq!(got, want, "{what}: {asked} in {room}, at least {min}");
            }
            assert_eq!(layout::capped_width(ui, f32::NAN, min), min, "{what}");
        }
        *seen += 1;
    }
    let mut seen = 0;
    last_of_frames(300.0, false, |ui| {
        seen = 0;
        check(ui, "plain", &mut seen);
        ui.scope(|ui| {
            ui.set_max_width(120.0);
            check(ui, "narrowed", &mut seen);
        });
        layout::row(ui, 8.0, |ui| {
            boxed(ui, 100.0, 20.0);
            check(ui, "row", &mut seen);
            layout::vstack(ui, 8.0, |ui| check(ui, "stack in a row", &mut seen));
        });
        layout::wrap_row(ui, 8.0, |ui| {
            boxed(ui, 100.0, 20.0);
            check(ui, "wrap_row", &mut seen);
        });
        let endless = egui::vec2(f32::INFINITY, 20.0);
        ui.allocate_ui(endless, |ui| check(ui, "endless", &mut seen));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            boxed(ui, 100.0, 20.0);
            check(ui, "right to left", &mut seen);
        });
        egui::ScrollArea::horizontal().show(ui, |ui| check(ui, "scroll", &mut seen));
        egui_extras::TableBuilder::new(ui)
            .column(egui_extras::Column::exact(80.0))
            .body(|mut body| {
                body.row(20.0, |mut row| {
                    row.col(|ui| check(ui, "egui_extras cell", &mut seen));
                });
            });
    });
    assert_eq!(seen, 9);
}

/// An app that has a pass discarded in every frame sleeps with a stack in a row.
/// egui paints nothing in a pass that it will discard.
#[test]
fn a_stack_in_a_row_rests_beside_a_pass_discarded_in_each_frame() {
    // Wide enough, and so narrow that the text wraps.
    for width in [600.0, 100.0] {
        let (_, delay) = last_of_frames(width, true, |ui| {
            layout::row(ui, 8.0, |ui| {
                layout::vstack(ui, 4.0, |ui| ui.label("Some words in a stack"));
                ui.label("beside");
            });
        });
        assert_eq!(delay, std::time::Duration::MAX, "{width}");
    }
    // The stacked actions of a dialog's footer in unbounded room.
    let (_, delay) = last_of_frames(500.0, true, |ui| {
        layout::row(ui, 8.0, |ui| {
            layout::vstack(ui, 4.0, |ui| {
                shadcn_egui::components::dialog::footer(ui, |ui| {
                    ui.add(shadcn_egui::components::button::Button::new("Cancel"));
                    ui.add(shadcn_egui::components::button::Button::new("Save"));
                });
            });
        });
    });
    assert_eq!(delay, std::time::Duration::MAX, "a footer");
}

/// An `AvatarGroup` goes to the next line of a `wrap_row` as a whole, alone and in
/// a `vstack`.
#[test]
fn an_avatar_group_wraps_as_a_whole() {
    use shadcn_egui::components::avatar::{Avatar, AvatarGroup};
    for stacked in [false, true] {
        // The group is 80 wide; beside the first box there is room for `left`.
        for (left, wraps) in [(30.0, true), (70.0, true), (90.0, false)] {
            let mut first = egui::Rect::NOTHING;
            let mut group = vec![];
            let (why, _) = last_of_frames(300.0, false, |ui| {
                group.clear();
                ui.set_max_width(100.0 + 8.0 + left);
                layout::wrap_row(ui, 8.0, |ui| {
                    first = boxed(ui, 100.0, 20.0);
                    let mut add = |ui: &mut egui::Ui| {
                        AvatarGroup::new().show(ui, |ui| {
                            for name in ["A", "B", "C"] {
                                group.push(ui.add(Avatar::new(name)).rect);
                            }
                        });
                    };
                    if stacked {
                        layout::vstack(ui, 0.0, add);
                    } else {
                        add(ui);
                    }
                });
            });
            let what = format!("{stacked} {left}: {first} {group:?}");
            assert!(why.is_empty(), "{what} {why:?}");
            assert_eq!(group[0].top() >= first.bottom(), wraps, "{what}");
            assert!(group.iter().all(|a| a.top() == group[0].top()), "{what}");
            let start = if wraps {
                first.left()
            } else {
                first.right() + 8.0
            };
            assert!((group[0].left() - start).abs() < 0.1, "{what}");
        }
    }
}

/// Frames of this content as [`last_of_frames`], without a discard by the app. Each of
/// the last four still frames takes one pass, asks for no other and leaves the
/// rects that `add` pushes where they were. Gives those rects.
fn rests_in_place(
    what: &str,
    width: f32,
    mut add: impl FnMut(&mut egui::Ui, &mut Vec<egui::Rect>),
) -> Vec<egui::Rect> {
    let ctx = vega();
    let mut shown: Vec<Vec<egui::Rect>> = vec![];
    for i in 0..40 {
        let size = egui::vec2(width, 600.0);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            time: Some(f64::from(i) / 60.0),
            ..Default::default()
        };
        let (mut rects, mut passes) = (vec![], 0);
        let out = common::no_textures(ctx.run_ui(input, |ui| {
            rects.clear();
            passes += 1;
            add(ui, &mut rects);
        }));
        if i < 36 {
            continue;
        }
        let why = &out.platform_output.request_discard_reasons;
        assert!(why.is_empty(), "{what}, frame {i}: {why:?}");
        assert_eq!(passes, 1, "{what}, frame {i}");
        let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        assert_eq!(delay, std::time::Duration::MAX, "{what}, frame {i}");
        shown.push(rects);
    }
    assert!(shown.iter().all(|r| *r == shown[0]), "{what}: {shown:?}");
    shown.remove(0)
}

/// A `vstack` in a row that holds a `wrap_row` rests where the row shrinks it,
/// and its items stay where they are.
#[test]
fn a_stack_with_a_wrap_row_in_a_row_rests() {
    // The row gives the stack 157 points, then the 244 of its widest item: the
    // boxes are on three lines, then on two.
    let r = rests_in_place("shrunk", 480.0, |ui, r| {
        layout::row_top(ui, 24.0, |ui| {
            boxed(ui, 299.0, 17.0);
            layout::vstack(ui, 16.0, |ui| {
                layout::wrap_row(ui, 4.0, |ui| {
                    r.push(boxed(ui, 99.0, 20.0));
                    r.push(boxed(ui, 80.0, 32.0));
                    r.push(boxed(ui, 244.0, 17.0));
                });
            });
        });
    });
    assert_eq!(r[1].left(), r[0].right() + 4.0, "{r:?}");
    assert_eq!(r[1].center().y, r[0].center().y, "{r:?}");
    assert_eq!(r[2].left(), r[0].left(), "{r:?}");
    assert!(r[2].top() >= r[1].bottom() + 4.0, "{r:?}");

    // The stack is as wide as its widest item, and its row of two lines at no
    // width has one line there.
    let r = rests_in_place("at its own width", 200.0, |ui, r| {
        layout::row(ui, 8.0, |ui| {
            boxed(ui, 204.0, 17.0);
            layout::vstack(ui, 8.0, |ui| {
                layout::wrap_row(ui, 8.0, |ui| {
                    r.push(boxed(ui, 80.0, 32.0));
                    r.push(boxed(ui, 67.0, 32.0));
                });
                r.push(boxed(ui, 230.0, 35.0));
            });
        });
    });
    assert_eq!(
        (r[1].left(), r[1].top()),
        (r[0].right() + 8.0, r[0].top()),
        "{r:?}"
    );
    assert_eq!(r[2].top(), r[0].bottom() + 8.0, "{r:?}");

    // The same with widgets.
    use shadcn_egui::components::avatar::{Avatar, AvatarGroup};
    use shadcn_egui::components::button::Button;
    let group = |ui: &mut egui::Ui, n: usize| {
        let avatars = |ui: &mut egui::Ui| {
            for name in &["AB", "CD", "EF", "GH", "IJ"][..n] {
                ui.add(Avatar::new(*name));
            }
        };
        AvatarGroup::new().show(ui, avatars).response.rect
    };
    rests_in_place("widgets", 200.0, |ui, r| {
        layout::row(ui, 8.0, |ui| {
            ui.label("lorem ipsum dolor sit amet con");
            layout::vstack(ui, 8.0, |ui| {
                layout::wrap_row(ui, 8.0, |ui| {
                    r.push(group(ui, 3));
                    r.push(ui.add(Button::new("lorem i")).rect);
                });
                let r = std::cell::RefCell::new(&mut *r);
                layout::space_between(
                    ui,
                    |ui| r.borrow_mut().push(group(ui, 5)),
                    |ui| r.borrow_mut().push(boxed(ui, 94.0, 35.0)),
                );
            });
        });
    });
}

/// A `vstack` in a row rests where its `wrap_row` holds a full-width widget: at
/// the stack's width that widget takes a line of its own, so the stack is higher
/// there than unwrapped.
#[test]
fn a_stack_whose_wrap_row_holds_a_full_width_widget_rests() {
    use shadcn_egui::components::progress::Progress;
    let r = rests_in_place("a progress", 800.0, |ui, r| {
        layout::row(ui, 24.0, |ui| {
            layout::vstack(ui, 16.0, |ui| {
                r.push(boxed(ui, 128.0, 32.0));
                layout::wrap_row(ui, 4.0, |ui| {
                    r.push(boxed(ui, 44.0, 17.0));
                    r.push(ui.add(Progress::new(0.5)).rect);
                    r.push(boxed(ui, 70.0, 20.0));
                });
            });
        });
    });
    assert_eq!(r[2].width(), 128.0, "{r:?}");
    assert!(
        r[1].bottom() < r[2].top() && r[2].bottom() < r[3].top(),
        "{r:?}"
    );
}

/// A `vstack` wider than its `wrap_row` line rests where a row in it takes a pass
/// more to settle than the stack.
#[test]
fn a_stack_wider_than_its_line_rests_while_its_content_settles() {
    rests_in_place("a space_between", 120.0, |ui, r| {
        layout::wrap_row(ui, 16.0, |ui| {
            layout::vstack(ui, 8.0, |ui| {
                layout::space_between(
                    ui,
                    |_| {},
                    |ui| r.push(ui.label("lorem ipsum dolor sit amet conse").rect),
                );
                layout::row(ui, 8.0, |ui| {
                    let long = "lorem ipsum dolor sit amet consectetur lorem ipsum dolor si";
                    r.push(ui.label(long).rect);
                });
            });
        });
    });
}

/// An `AvatarGroup` that starts a line of a `wrap_row` is centred on that line,
/// as on a line that it does not start, and the row rests beside a nested one.
#[test]
fn an_avatar_group_is_centred_on_the_line_it_starts() {
    use shadcn_egui::components::avatar::{Avatar, AvatarGroup};
    let group = |ui: &mut egui::Ui| {
        let avatars = |ui: &mut egui::Ui| {
            ui.add(Avatar::new("AB"));
            ui.add(Avatar::new("CD"));
        };
        AvatarGroup::new().show(ui, avatars).response.rect
    };
    for nested in [false, true] {
        let r = rests_in_place(&format!("nested {nested}"), 200.0, |ui, r| {
            layout::wrap_row(ui, 16.0, |ui| {
                r.push(boxed(ui, 180.0, 32.0));
                r.push(group(ui));
                r.push(boxed(ui, 54.0, 65.0));
                if nested {
                    layout::wrap_row(ui, 24.0, |ui| r.push(boxed(ui, 10.0, 139.0)));
                }
            });
        });
        assert_eq!(r[1].left(), r[0].left(), "{nested}: {r:?}");
        assert!(r[1].top() >= r[0].bottom(), "{nested}: {r:?}");
        assert_eq!(r[2].left(), r[1].right() + 16.0, "{nested}: {r:?}");
        assert!(
            (r[1].center().y - r[2].center().y).abs() < 0.1,
            "{nested}: {r:?}"
        );
    }
}

/// Twenty frames of `add` with the first text and twenty with the second, the
/// app asleep at the end of both. Gives the rects that `add` pushes in the last
/// pass.
fn after_a_text_change(
    what: &str,
    width: f32,
    [before, after]: [&str; 2],
    add: impl Fn(&mut egui::Ui, &str, &mut Vec<egui::Rect>),
) -> Vec<egui::Rect> {
    let ctx = vega();
    let mut rects = vec![];
    for i in 0..40 {
        let size = egui::vec2(width, 600.0);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            time: Some(f64::from(i) / 60.0),
            ..Default::default()
        };
        let out = common::no_textures(ctx.run_ui(input, |ui| {
            rects.clear();
            add(ui, if i < 20 { before } else { after }, &mut rects);
        }));
        if i == 19 || i == 39 {
            let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            assert_eq!(delay, std::time::Duration::MAX, "{what}, frame {i}");
        }
    }
    rects
}

/// `add` with a text that gets shorter, and one that gets longer, ends where a new
/// context places the new text.
fn follows_its_text(
    what: &str,
    width: f32,
    add: impl Fn(&mut egui::Ui, &str, &mut Vec<egui::Rect>),
) {
    const LONG: &str = "lorem ipsum dolor sit amet consectetur lorem ipsum";
    const SHORT: &str = "lorem ipsum dolor si";
    let [short, long] =
        [SHORT, LONG].map(|text| after_a_text_change(what, width, [text, text], &add));
    assert_ne!(short, long, "{what}: the text moves nothing");
    let shorter = after_a_text_change(what, width, [LONG, SHORT], &add);
    let longer = after_a_text_change(what, width, [SHORT, LONG], &add);
    assert_eq!([shorter, longer], [short, long], "{what}: shorter, longer");
}

/// A stack follows its text where the app asks for another pass in every pass, so
/// that no pass is free of a request.
#[test]
fn a_stack_follows_its_text_where_the_app_asks_in_every_pass() {
    follows_its_text("in a row", 333.0, |ui, text, r| {
        ui.ctx().request_discard("the app");
        layout::row(ui, 8.0, |ui| {
            layout::vstack(ui, 8.0, |ui| ui.label(text));
            r.push(boxed(ui, 60.0, 20.0));
        });
    });
}

/// The same in a `wrap_row`, where the long text is wider than the line.
#[test]
fn a_stack_follows_its_text_in_a_wrap_row_where_the_app_asks_in_every_pass() {
    follows_its_text("in a wrap_row", 240.0, |ui, text, r| {
        ui.ctx().request_discard("the app");
        layout::wrap_row(ui, 8.0, |ui| {
            boxed(ui, 60.0, 20.0);
            r.push(layout::vstack(ui, 8.0, |ui| ui.label(text)).rect);
        });
    });
}

/// The same for the stacked buttons of a dialog's footer in unbounded room, each as
/// wide as the widest.
#[test]
fn a_footer_follows_its_text_where_the_app_asks_in_every_pass() {
    follows_its_text("a dialog's footer", 300.0, |ui, text, r| {
        use shadcn_egui::components::{button::Button, dialog};
        ui.ctx().request_discard("the app");
        ui.scope(|ui| {
            ui.set_max_width(f32::INFINITY);
            dialog::footer(ui, |ui| {
                r.push(ui.add(Button::new("Cancel")).rect);
                r.push(ui.add(Button::new(text)).rect);
            });
        });
    });
}

/// A stack follows its text below a part of the page that takes two passes in every
/// frame.
#[test]
fn a_stack_follows_its_text_below_a_row_that_takes_two_passes() {
    use shadcn_egui::components::badge::Badge;
    follows_its_text("below a wrap_row", 300.0, |ui, text, r| {
        layout::vstack(ui, 8.0, |ui| {
            layout::wrap_row(ui, 16.0, |ui| {
                layout::vstack(ui, 8.0, |ui| ui.add(Badge::new("New")));
                boxed(ui, 54.0, 65.0);
                boxed(ui, 10.0, 139.0);
            });
            let above = ui.ctx().output(|o| o.request_discard_reasons.len());
            if ui.ctx().current_pass_index() == 1 {
                assert!(above > 0, "the wrap_row above asks for no pass");
            }
            layout::row(ui, 8.0, |ui| {
                layout::vstack(ui, 8.0, |ui| ui.label(text));
                r.push(boxed(ui, 60.0, 20.0));
            });
        });
    });
}
