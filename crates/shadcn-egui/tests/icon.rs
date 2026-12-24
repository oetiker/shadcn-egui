#[path = "icons/lucide.rs"]
#[rustfmt::skip]
mod lucide;
mod common;

use egui::{pos2, vec2, Color32, ColorImage, Rect, Shape, TextureId};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use shadcn_egui::components::button::{Button, ButtonSize, ButtonVariant};
use shadcn_egui::components::icon::{paint_icon, Icon, IconView};
use shadcn_egui::{layout, Theme};
use std::sync::Arc;

/// Paint one icon into `rect` at ppp 1 and return the drawn rect and the
/// icon's coverage texture, with a lookup of its alpha at a point in the
/// texture's pixel space.
fn raster(icon: &Icon, rect: Rect) -> (Rect, Arc<ColorImage>) {
    let ctx = egui::Context::default();
    let out = common::Output(ctx.run_ui(egui::RawInput::default(), |ui| {
        let painter = ui.painter_at(Rect::EVERYTHING);
        paint_icon(&painter, rect, icon, Color32::RED, 2.0);
    }));
    fn walk(s: &Shape, out: &mut Vec<Rect>) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            Shape::Mesh(m) if m.texture_id != TextureId::default() => out.push(m.calc_bounds()),
            _ => {}
        }
    }
    let mut rects = Vec::new();
    out.shapes.iter().for_each(|c| walk(&c.shape, &mut rects));
    let imgs: Vec<_> = out
        .textures_delta
        .set
        .iter()
        .filter(|(id, _)| **id != TextureId::default())
        .filter_map(|(_, deltas)| {
            let egui::ImageData::Color(img) = &deltas.last()?.image;
            Some(img.clone())
        })
        .collect();
    assert_eq!((rects.len(), imgs.len()), (1, 1), "one textured image");
    (rects[0], imgs[0].clone())
}

fn alpha(img: &ColorImage, x: usize, y: usize) -> u8 {
    img.pixels()[y * img.resolution()[0] + x].a()
}

#[test]
fn round_caps_draw_the_dot() {
    // circle-alert's dot is a 0.01-unit line at (12, 16); only its round
    // caps make it visible: a disc of radius 1.
    let (_, img) = raster(
        &lucide::CIRCLE_ALERT,
        Rect::from_min_size(pos2(0.0, 0.0), vec2(24.0, 24.0)),
    );
    for (x, y) in [(11, 15), (12, 15), (11, 16), (12, 16)] {
        assert!(alpha(&img, x, y) > 180, "dot at ({x}, {y})");
    }
    // Two pixels left of the dot lie between it and the circle.
    assert_eq!(alpha(&img, 9, 16), 0, "the dot has radius 1");
}

#[test]
fn icon_scales_into_rect() {
    // x.svg: M18 6 L6 18 and M6 6 L18 18, painted at 2x offset by (100, 50).
    let (drawn, img) = raster(
        &lucide::X,
        Rect::from_min_size(pos2(100.0, 50.0), vec2(48.0, 48.0)),
    );
    assert_eq!(
        drawn,
        Rect::from_min_size(pos2(100.0, 50.0), vec2(48.0, 48.0))
    );
    assert_eq!(img.resolution(), [48, 48]);
    // (12, 12) is the crossing, at 2x pixel (24, 24); the stroke is 4 px
    // wide, so a pixel 1.4 px off the line is covered, 2.8 px off is not.
    assert_eq!(alpha(&img, 24, 24), 255);
    assert_eq!(alpha(&img, 25, 23), 255, "1.4 px off the line");
    assert_eq!(alpha(&img, 28, 24), 0, "stroke scales with the icon");
}

#[test]
fn closed_subpaths_stay_closed() {
    use shadcn_egui::{IconShape, Seg};
    // An open and a closed L: only the closed one draws its third edge,
    // from (20, 20) back to (12, 4), passing (16, 12).
    static OPEN: [Seg; 3] = [Seg::M(12.0, 4.0), Seg::L(4.0, 20.0), Seg::L(20.0, 20.0)];
    static CLOSED: [Seg; 4] = [
        Seg::M(12.0, 4.0),
        Seg::L(4.0, 20.0),
        Seg::L(20.0, 20.0),
        Seg::Z,
    ];
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(24.0, 24.0));
    let at = |segs: &'static [Seg]| {
        let icon = Icon {
            name: "triangle",
            size: 24.0,
            shape: IconShape::Segs(segs),
        };
        alpha(&raster(&icon, rect).1, 15, 11)
    };
    assert_eq!(at(&OPEN), 0, "an open path has no closing edge");
    assert!(at(&CLOSED) > 200, "Z draws the closing edge");
}

/// `icon` at 16 px on a display with scale factor `ppp`, as `IconView`
/// draws it under a theme with `icon_snap` set to `metric`.
fn view(icon: &Icon, ppp: f32, metric: bool, own: Option<bool>) -> Arc<ColorImage> {
    let ctx = egui::Context::default();
    themed(metric).apply(&ctx);
    ctx.set_pixels_per_point(ppp);
    let mut out = common::Output(Default::default());
    for _ in 0..2 {
        out = common::Output(ctx.run_ui(egui::RawInput::default(), |ui| {
            let v = IconView::new(icon);
            ui.add(match own {
                Some(snap) => v.snap(snap),
                None => v,
            });
        }));
        if let Some(img) = icon_images(&out).pop() {
            return img;
        }
    }
    panic!("no icon texture in {} shapes", out.shapes.len());
}

fn themed(icon_snap: bool) -> Theme {
    let mut theme = Theme::vega();
    theme.metrics.icon_snap = icon_snap;
    theme
}

/// The icon textures `out` uploads.
fn icon_images(out: &egui::FullOutput) -> Vec<Arc<ColorImage>> {
    (out.textures_delta.set.iter())
        .filter(|(id, _)| **id != TextureId::default())
        .filter_map(|(_, deltas)| {
            let egui::ImageData::Color(img) = &deltas.last()?.image;
            Some(img.clone())
        })
        .collect()
}

/// The alphas down the middle column and along the middle row.
fn middle(img: &ColorImage) -> [Vec<u8>; 2] {
    let [w, h] = img.resolution();
    [
        (0..h).map(|y| alpha(img, w / 4, y)).collect(),
        (0..w).map(|x| alpha(img, x, h / 4)).collect(),
    ]
}

/// #68: with `icon_snap`, a straight line of an icon fills whole rows of
/// pixels and touches no other, at every display scale; its width is the
/// stroke's, rounded.
#[test]
fn snapped_lines_fill_whole_pixels() {
    use shadcn_egui::icons::lucide::{MENU, MINUS, SQUARE};
    for (ppp, stroke) in [(1.0, 1), (1.25, 2), (1.5, 2), (2.0, 3)] {
        for (icon, rows, cols) in [(&MENU, 3, 0), (&MINUS, 1, 0), (&SQUARE, 2, 2)] {
            let img = view(icon, ppp, true, None);
            for (line, n) in middle(&img).iter().zip([rows, cols]) {
                if n == 0 {
                    continue;
                }
                let full = line.iter().filter(|a| **a == 255).count();
                let clear = line.iter().filter(|a| **a == 0).count();
                let at = format!("{} at {ppp}: {line:?}", icon.name);
                assert_eq!(full + clear, line.len(), "a gray pixel: {at}");
                assert_eq!(full, n * stroke, "{at}");
            }
        }
    }
}

/// A shape that is symmetric about the icon's middle stays so.
#[test]
fn a_snapped_symmetric_icon_stays_symmetric() {
    use shadcn_egui::icons::lucide::{CIRCLE, SQUARE, X};
    for ppp in [0.75, 1.0, 1.25, 1.5, 2.0] {
        for icon in [&CIRCLE, &SQUARE, &X] {
            let img = view(icon, ppp, true, None);
            let n = img.resolution()[0];
            for y in 0..n {
                for x in 0..n {
                    let a = alpha(&img, x, y);
                    for b in [alpha(&img, n - 1 - x, y), alpha(&img, y, x)] {
                        assert!(a.abs_diff(b) <= 1, "{} at {ppp}, ({x}, {y})", icon.name);
                    }
                }
            }
        }
    }
}

/// Without the option an icon keeps its exact shape, bar `IconView::snap`,
/// which wins over the theme both ways.
#[test]
fn icon_snap_is_off_by_default_and_set_per_icon() {
    use shadcn_egui::icons::lucide::MENU;
    assert!(!shadcn_egui::Metrics::default().icon_snap);
    let off = view(&MENU, 1.0, false, None);
    // y = 12 is 8 px: the middle bar covers two thirds of two rows.
    let column = &middle(&off)[0];
    assert_eq!((column[7], column[8]), (170, 170), "{column:?}");
    let on = view(&MENU, 1.0, true, None);
    assert_ne!(off, on);
    assert_eq!(view(&MENU, 1.0, true, Some(false)), off);
    assert_eq!(view(&MENU, 1.0, false, Some(true)), on);
}

/// One icon drawn both ways in one pass gets a texture of each kind.
#[test]
fn the_cache_keeps_snapped_icons_apart() {
    use shadcn_egui::icons::lucide::MENU;
    let (_, out) = common::measure_output(&themed(false), egui::Theme::Light, |ui| {
        ui.add(IconView::new(&MENU).snap(false));
        ui.add(IconView::new(&MENU).snap(true))
    });
    let ids: std::collections::HashSet<_> = common::mesh_shapes(&out)
        .into_iter()
        .map(|m| m.texture_id)
        .filter(|id| *id != TextureId::default())
        .collect();
    assert_eq!(ids.len(), 2);
}

/// The metric reaches the icons components draw and icon atoms, also when
/// it changes on a running app; the Spinner turns and keeps its shape.
#[test]
fn icon_snap_reaches_every_icon_but_the_spinner() {
    use shadcn_egui::components::icon_atom::IconAtom;
    use shadcn_egui::components::item::Item;
    use shadcn_egui::components::spinner::Spinner;
    use shadcn_egui::icons::lucide::MENU;
    type Add = fn(&mut egui::Ui);
    let cases: [(&str, Add, bool); 5] = [
        (
            "paint_icon",
            |ui| {
                let rect = Rect::from_min_size(pos2(8.0, 8.0), vec2(16.0, 16.0));
                paint_icon(ui.painter(), rect, &MENU, Color32::RED, 2.0);
            },
            true,
        ),
        (
            "button",
            |ui| {
                ui.add(Button::new("Menu").icon(MENU));
            },
            true,
        ),
        (
            "item",
            |ui| {
                ui.add(Item::new().title("Menu").icon(MENU));
            },
            true,
        ),
        (
            "atom",
            |ui| {
                ui.add(egui::Button::new(IconAtom::new(MENU).tint(Color32::RED)));
            },
            true,
        ),
        (
            "spinner",
            |ui| {
                ui.add(Spinner::new());
            },
            false,
        ),
    ];
    for (name, add, snaps) in cases {
        let ctx = egui::Context::default();
        // The last icon texture of a few still passes.
        let draw = |snap: bool| {
            themed(snap).apply(&ctx);
            ctx.all_styles_mut(|s| s.animation_time = 0.0);
            let mut last = None;
            for _ in 0..3 {
                let out = common::Output(ctx.run_ui(egui::RawInput::default(), add));
                last = icon_images(&out).pop().or(last);
            }
            last
        };
        let off = draw(false).expect(name);
        match draw(true) {
            Some(on) => assert_eq!(on != off, snaps, "{name}"),
            None => assert!(!snaps, "{name}: not drawn again"),
        }
    }
}

/// An icon atom with a colour of its own follows a new `icon_stroke`.
#[test]
fn a_tinted_icon_atom_follows_the_stroke_width() {
    use shadcn_egui::components::icon_atom::IconAtom;
    let ctx = egui::Context::default();
    let draw = |stroke: f32| {
        let mut theme = Theme::vega();
        theme.metrics.icon_stroke = stroke;
        theme.apply(&ctx);
        let atom = || IconAtom::new(shadcn_egui::icons::lucide::MENU).tint(Color32::RED);
        let mut last = None;
        for _ in 0..3 {
            let out = common::Output(ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.add(egui::Button::new(atom()));
            }));
            last = icon_images(&out).pop().or(last);
        }
        last
    };
    let thin = draw(1.0).expect("drawn");
    assert_ne!(draw(2.0).expect("drawn again"), thin);
}

/// Lucide icons at sizes from 12 to 24 px at a scale factor of 1: each
/// size without `icon_snap` and, below it, with it.
#[test]
fn icon_snap_snapshot() {
    use shadcn_egui::icons::lucide as l;
    let icons = [
        l::MENU,
        l::MINUS,
        l::PLUS,
        l::SQUARE,
        l::CIRCLE,
        l::SEARCH,
        l::SETTINGS,
        l::CIRCLE_CHECK,
        l::CIRCLE_ALERT,
        l::CHECK,
        l::X,
        l::CHEVRON_DOWN,
        l::CHEVRONS_UP_DOWN,
        l::ARROW_RIGHT,
        l::ELLIPSIS,
        l::HOUSE,
        l::CALENDAR,
        l::FILE_TEXT,
        l::FOLDER,
        l::TRASH_2,
        l::MIC,
        l::MONITOR,
        l::USER,
        l::BELL,
        l::MAIL,
        l::LOCK,
        l::STAR,
        l::COPY,
    ];
    let light = vec![("vega_light", Theme::vega(), egui::Theme::Light)];
    common::snapshot_with_themes(
        "icon_snap",
        vec2(930.0, 326.0),
        light,
        |ui| {
            layout::vstack(ui, 12.0, |ui| {
                for size in [12.0, 14.0, 15.0, 16.0, 20.0, 24.0] {
                    layout::vstack(ui, 4.0, |ui| {
                        for snap in [false, true] {
                            layout::row(ui, 32.0 - size, |ui| {
                                for icon in &icons {
                                    ui.add(IconView::new(icon).size(size).snap(snap));
                                }
                            });
                        }
                    });
                }
            });
        },
        |_| {},
    );
}

#[test]
fn icon_widgets_are_labelled() {
    use std::cell::Cell;
    let clicked = Cell::new(false);
    let mut h = Harness::new_ui(|ui| {
        Theme::vega().apply(ui.ctx());
        // No name of its own: a visible label names it.
        let label = ui.label("Microphone");
        ui.add(IconView::new(&lucide::MIC)).labelled_by(label.id);
        if ui
            .add(
                Button::new("Power off")
                    .icon(lucide::POWER)
                    .size(ButtonSize::Icon),
            )
            .clicked()
        {
            clicked.set(true);
        }
    });
    h.get_by_role_and_label(egui::accesskit::Role::Image, "Microphone");
    assert!(
        h.query_by_label("mic").is_none(),
        "the icon's internal name is no label"
    );
    h.get_by_label("Power off").click();
    h.run();
    assert!(
        clicked.get(),
        "icon-only button is reachable by its text label"
    );
}

/// An icon draws in `currentColor`: the `Ui`'s text colour, unless the
/// caller gives one.
#[test]
fn an_icon_takes_the_uis_text_colour() {
    let theme = Theme::vega();
    let colour = |set: Option<Color32>| {
        let (_, out) = common::measure_output(&theme, egui::Theme::Light, |ui| {
            ui.visuals_mut().override_text_color = Some(Color32::RED);
            match set {
                Some(c) => ui.add(IconView::new(&lucide::MIC).color(c)),
                None => ui.add(IconView::new(&lucide::MIC)),
            }
        });
        let textured: Vec<_> = common::mesh_shapes(&out)
            .into_iter()
            .filter(|m| m.texture_id != TextureId::default())
            .collect();
        assert_eq!(textured.len(), 1, "one icon");
        common::mesh_colour(&textured[0])
    };
    assert_eq!(colour(None), Color32::RED);
    assert_eq!(colour(Some(Color32::BLUE)), Color32::BLUE);
}

#[test]
fn icons_snapshot() {
    common::snapshot_all("icons", vec2(420.0, 120.0), |ui| {
        layout::vstack(ui, 16.0, |ui| {
            layout::row(ui, 16.0, |ui| {
                for icon in lucide::ALL {
                    ui.add(IconView::new(icon));
                }
                for icon in lucide::ALL.iter().take(3) {
                    ui.add(IconView::new(icon).size(24.0));
                }
            });
            layout::row(ui, 8.0, |ui| {
                ui.add(Button::new("Microphone").icon(lucide::MIC));
                ui.add(
                    Button::new("Display")
                        .icon(lucide::MONITOR)
                        .variant(ButtonVariant::Outline),
                );
                ui.add(
                    Button::new("Close")
                        .icon(lucide::X)
                        .size(ButtonSize::Icon)
                        .variant(ButtonVariant::Ghost),
                );
                ui.add(
                    Button::new("Power")
                        .icon(lucide::POWER)
                        .size(ButtonSize::Icon)
                        .variant(ButtonVariant::Destructive),
                );
            });
        });
    });
}

#[test]
fn core_types_are_reexported() {
    let a: shadcn_egui::Icon = lucide::X;
    let b: shadcn_egui_core::Icon = a;
    let c: shadcn_egui::components::icon::Icon = b;
    assert_eq!(c.name, "x");
    let mut layer: shadcn_egui::IconLayer = c.layers().next().expect("a layer");
    assert!(matches!(layer.segs.next(), Some(shadcn_egui::Seg::M(..))));
}
