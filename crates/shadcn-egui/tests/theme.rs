mod common;

use shadcn_egui::theme::Theme;

#[test]
fn apply_sets_panel_fill_and_stores_theme() {
    use shadcn_egui::theme::{theme, Theme};
    let ctx = egui::Context::default();
    Theme::vega().apply(&ctx);
    // run one frame so style takes effect
    ctx.run_ui(Default::default(), |_ui| {})
        .drop_without_applying_deltas();
    let got = theme(&ctx);
    assert!(got.is_dark());
    assert_eq!(
        ctx.global_style().visuals.panel_fill,
        Theme::vega().dark.background
    );
}

/// `RichText::code` is shadcn's inline code in both modes
/// (typography-inline-code: `rounded bg-muted px-[0.3rem] py-[0.2rem]`):
/// the muted fill, Tailwind's own 4 px `rounded` (not the theme radius),
/// and the padding in whole points.
#[test]
fn inline_code_is_shadcn_inline_code() {
    let ctx = egui::Context::default();
    let t = Theme::vega();
    t.apply(&ctx);
    for (mode, muted) in [
        (egui::Theme::Dark, t.dark.muted),
        (egui::Theme::Light, t.light.muted),
    ] {
        let code = ctx.style_of(mode).visuals.code;
        assert_eq!(code.bg_color, muted, "{mode:?}");
        assert_eq!(code.corner_radius, egui::CornerRadius::same(4), "{mode:?}");
        assert_eq!(
            code.margin,
            egui::Margin {
                left: 5,
                right: 5,
                top: 3,
                bottom: 3
            },
            "{mode:?}"
        );
        assert_eq!(code.stroke, egui::Stroke::NONE, "{mode:?}");
        assert_eq!(code.text_color, None, "{mode:?}");
    }
}

#[test]
fn radius_scale_is_derived() {
    let t = Theme::vega();
    assert_eq!(t.radius, 10.0);
    assert_eq!(t.radius_sm(), 6.0);
    assert_eq!(t.radius_md(), 8.0);
    assert_eq!(t.radius_lg(), 10.0);
    assert_eq!(t.radius_xl(), 14.0);
}

#[test]
fn light_and_dark_differ() {
    let l = common::resolved(&Theme::vega(), egui::Theme::Light);
    let d = common::resolved(&Theme::vega(), egui::Theme::Dark);
    assert!(!l.is_dark() && d.is_dark());
    assert_ne!(l.palette().background, d.palette().background);
}

/// One `apply` installs both modes: `ctx.set_theme` alone flips the
/// palette components read and egui's own visuals.
#[test]
fn set_theme_flips_the_palette_after_one_apply() {
    let ctx = egui::Context::default();
    let t = Theme::vega();
    t.apply(&ctx);
    for mode in [egui::Theme::Light, egui::Theme::Dark, egui::Theme::Light] {
        ctx.set_theme(mode);
        ctx.run_ui(Default::default(), |_ui| {})
            .drop_without_applying_deltas();
        assert_eq!(
            Theme::current(&ctx).palette(),
            t.palette_of(mode),
            "{mode:?}"
        );
        assert_eq!(
            ctx.global_style().visuals.dark_mode,
            mode == egui::Theme::Dark,
            "{mode:?}"
        );
    }
}

#[test]
fn dark_border_is_low_alpha_white() {
    let d = Theme::vega();
    // dark --border is oklch(1 0 0 / 10%) -> white at ~26 alpha
    assert_eq!(d.dark.border.a(), 26);
}

use shadcn_egui::style::{Paint, Prop, Radius, Role, Rung, ShadowLevel, State, Style, TextSize};
use shadcn_egui::Palette;

#[test]
fn new_holds_both_palettes() {
    let t = Theme::new(Style::vega(), Palette::light(), Palette::dark(), 10.0);
    assert_eq!((t.light, t.dark), (Palette::light(), Palette::dark()));
    assert_eq!(Theme::vega().style.name, "vega");
}

#[test]
fn state_adds_dark() {
    assert!(Theme::vega()
        .state(&egui::Context::default(), State::HOVER)
        .contains(State::DARK));
    assert!(!common::resolved(&Theme::vega(), egui::Theme::Light)
        .state(&egui::Context::default(), State::HOVER)
        .contains(State::DARK));
}

#[test]
fn radius_scale_multiplies() {
    let t = Theme::vega();
    assert_eq!(t.rung(Rung::Sm), 6.0);
    assert_eq!(t.rung(Rung::Md), 8.0);
    assert_eq!(t.rung(Rung::Xl), 14.0);
    assert_eq!(t.rung(Rung::Xl4), 26.0);
    assert_eq!(t.radius_px(Radius::Min(Rung::Md, 6.0), 100.0), 6.0);
    assert_eq!(t.radius_px(Radius::Rung(Rung::Full), 10.0), 10.0);
}

#[test]
fn radius_clamps() {
    let mut t = Theme::vega();
    t.radius = 0.0;
    assert_eq!(t.radius_px(Radius::Rung(Rung::Xl4), 50.0), 0.0);
    t.radius = 400.0;
    let r = t.radius_px(Radius::Rung(Rung::Xl4), 1000.0);
    assert!(r <= 255.0, "{r}");
    assert_eq!(t.radius_px(Radius::Rung(Rung::Xl4), 9.0), 9.0);
}

#[test]
fn paint_alpha_and_mix() {
    let t = common::resolved(&Theme::vega(), egui::Theme::Light);
    let p = t.paint(Paint::Role(Role::Primary, 1.0));
    assert_eq!(p, t.palette().primary);
    let half = t.paint(Paint::Role(Role::Primary, 0.5));
    assert!((half.a() as i32 - 128).abs() <= 1, "{half:?}");
    assert_eq!(half, t.palette().primary.gamma_multiply(0.5));
    assert_eq!(
        t.paint(Paint::Role(Role::Transparent, 1.0)),
        egui::Color32::TRANSPARENT
    );
    let mix = t.paint(Paint::Mix(Role::Secondary, Role::Foreground, 0.05));
    assert_ne!(mix, t.palette().secondary);
}

#[test]
fn text_and_shadow() {
    let t = Theme::vega();
    assert_eq!(t.text_px(TextSize::Sm), 14.0);
    assert_eq!(t.text_px(TextSize::Px(12.8)), 12.8);
    assert!(t.shadow(ShadowLevel::None).is_empty());
    // Tailwind v4 theme.css: (level, [(y offset, blur, spread, alpha)]).
    for (level, want) in [
        (ShadowLevel::Xs2, &[(1.0, 0.0, 0.0, 0.05)][..]),
        (ShadowLevel::Xs, &[(1.0, 2.0, 0.0, 0.05)]),
        (
            ShadowLevel::Sm,
            &[(1.0, 3.0, 0.0, 0.1), (1.0, 2.0, -1.0, 0.1)],
        ),
        (
            ShadowLevel::Md,
            &[(4.0, 6.0, -1.0, 0.1), (2.0, 4.0, -2.0, 0.1)],
        ),
        (
            ShadowLevel::Lg,
            &[(10.0, 15.0, -3.0, 0.1), (4.0, 6.0, -4.0, 0.1)],
        ),
        (
            ShadowLevel::Xl,
            &[(20.0, 25.0, -5.0, 0.1), (8.0, 10.0, -6.0, 0.1)],
        ),
        (ShadowLevel::Xl2, &[(25.0, 50.0, -12.0, 0.25)]),
    ] {
        let got: Vec<_> = t
            .shadow(level)
            .iter()
            .map(|l| {
                assert_eq!(l.offset().x, 0.0, "{level:?}");
                assert_eq!(l.color(), egui::Color32::BLACK, "{level:?}");
                (l.offset().y, l.blur(), l.spread(), l.alpha())
            })
            .collect();
        assert_eq!(got, want, "{level:?}");
    }
}

#[test]
fn bold_menu_accent_swaps_accent_for_primary() {
    let p = Palette::light().with_bold_menu_accent();
    assert_eq!(p.accent, Palette::light().primary);
    assert_eq!(p.accent_foreground, Palette::light().primary_foreground);
}

#[test]
fn current_without_apply_is_vega_dark_and_cheap() {
    let ctx = egui::Context::default();
    let a = Theme::current(&ctx);
    let b = Theme::current(&ctx);
    assert!(a.is_dark());
    assert_eq!(a.style.name, "vega");
    // The fallback shares one Style instead of building one per call.
    assert!(std::sync::Arc::ptr_eq(&a.style, &b.style));
}

#[test]
fn consumer_override_takes_effect() {
    let mut s = Style::nova();
    s.button_size_default.height.base = Some(40.0);
    let t = Theme::new(s, Palette::light(), Palette::dark(), 10.0);
    assert_eq!(
        t.style
            .button_size_default
            .height
            .get(t.state(&egui::Context::default(), State::NONE)),
        Some(40.0)
    );
}

#[test]
fn context_mode_sets_the_dark_state() {
    let ctx = egui::Context::default();
    Theme::new(Style::vega(), Palette::light(), Palette::dark(), 10.0).apply(&ctx);
    for mode in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.set_theme(mode);
        let dark = Theme::current(&ctx)
            .state(&ctx, State::HOVER)
            .contains(State::DARK);
        assert_eq!(dark, mode == egui::Theme::Dark, "{mode:?}");
    }
}

use shadcn_egui::icons::lucide::{
    ARROW_DOWN, ARROW_UP, ARROW_UP_DOWN, CHECK, CHEVRON_DOWN, CHEVRON_LEFT, CHEVRON_RIGHT,
    CHEVRON_UP, LIST_FILTER, LOADER_CIRCLE, MORE_HORIZONTAL, SLOTS as LUCIDE_SLOTS, X as CLOSE,
};
use shadcn_egui::{FontName, IconLibrary, IconSlots};

#[test]
fn a_new_theme_draws_lucide_and_its_own_menu_colours() {
    let t = Theme::vega();
    let mut lucide = IconSlots::all(CLOSE);
    lucide.check = CHECK;
    lucide.select_trigger = CHEVRON_DOWN;
    lucide.chevron_down_plain = CHEVRON_DOWN;
    lucide.chevron_up = CHEVRON_UP;
    lucide.chevron_left = CHEVRON_LEFT;
    lucide.chevron_right = CHEVRON_RIGHT;
    lucide.more_horizontal = MORE_HORIZONTAL;
    lucide.loader = LOADER_CIRCLE;
    lucide.sort_none = ARROW_UP_DOWN;
    lucide.sort_ascending = ARROW_UP;
    lucide.sort_descending = ARROW_DOWN;
    lucide.filter = LIST_FILTER;
    assert_eq!(t.icons, lucide);
    assert_eq!(t.icons, LUCIDE_SLOTS);
    assert!(!t.menu_inverted);
    assert_eq!(
        t.menu_theme(),
        t,
        "no menu colours: the menu draws with the theme itself"
    );
}

#[test]
fn icon_and_menu_builders() {
    let crosses = IconSlots::all(CLOSE);
    assert_eq!(Theme::vega().icons(crosses).icons, crosses);
    let t = common::resolved(&Theme::vega().menu_inverted(true), egui::Theme::Light);
    assert!(t.menu_inverted);
    let mt = t.menu_theme();
    assert_eq!((mt.palette(), mt.is_dark()), (&Palette::dark(), true));
    assert!(
        std::sync::Arc::ptr_eq(&mt.style, &t.style),
        "the menu theme shares the style"
    );
    assert_eq!(
        (t.palette(), t.is_dark()),
        (&Palette::light(), false),
        "the theme itself is unchanged"
    );
}

#[test]
fn registries_hold_what_this_build_bundles() {
    assert_eq!(
        shadcn_egui::fonts::files(FontName::Inter).map(|f| f.name),
        Some("inter")
    );
    assert_eq!(
        shadcn_egui::icons::slots(IconLibrary::Lucide),
        Some(LUCIDE_SLOTS)
    );
    #[cfg(feature = "font-oxanium")]
    assert_eq!(
        shadcn_egui::fonts::files(FontName::Oxanium).map(|f| f.name),
        Some("oxanium")
    );
    #[cfg(not(feature = "font-oxanium"))]
    assert_eq!(shadcn_egui::fonts::files(FontName::Oxanium), None);
}

/// New `Theme` fields must stay small: `Theme::vega()` already needs
/// ~200 KB of a 256 KB test stack (see `every_exported_style_builds_on_a_small_stack`).
#[test]
fn theme_stays_small() {
    assert!(
        std::mem::size_of::<Theme>() <= 1024,
        "Theme is {} bytes",
        std::mem::size_of::<Theme>()
    );
}

/// Assert that both of egui's styles carry `t`, whichever one is active.
fn assert_both_styles(ctx: &egui::Context, t: &Theme) {
    for which in [egui::Theme::Dark, egui::Theme::Light] {
        let s = ctx.style_of(which);
        assert_eq!(
            s.visuals.panel_fill,
            t.palette_of(which).background,
            "{which:?}"
        );
        assert_eq!(
            s.text_styles[&egui::TextStyle::Body].size,
            t.metrics.text_sm,
            "{which:?}"
        );
        assert_eq!(
            s.spacing.item_spacing,
            ctx.global_style().spacing.item_spacing,
            "{which:?}"
        );
    }
}

#[test]
fn apply_reaches_both_styles_on_a_light_context() {
    let ctx = egui::Context::default();
    ctx.set_theme(egui::Theme::Light);
    let t = Theme::vega();
    t.apply(&ctx);
    ctx.run_ui(Default::default(), |_ui| {})
        .drop_without_applying_deltas();
    assert_eq!(ctx.global_style().visuals.panel_fill, t.light.background);
    assert_both_styles(&ctx, &t);
}

#[test]
fn apply_survives_a_system_theme_switch() {
    let ctx = egui::Context::default();
    let t = Theme::vega();
    t.apply(&ctx);
    for sys in [egui::Theme::Light, egui::Theme::Dark] {
        let input = egui::RawInput {
            system_theme: Some(sys),
            ..Default::default()
        };
        ctx.run_ui(input, |_ui| {}).drop_without_applying_deltas();
        assert_eq!(
            ctx.global_style().visuals.panel_fill,
            t.palette_of(sys).background,
            "{sys:?}"
        );
        assert_both_styles(&ctx, &t);
    }
}

/// The hairline of plain egui widgets at a scale, read from both styles and
/// from the root ui the pass hands out.
fn hairlines(ctx: &egui::Context, ppp: f32) -> Vec<f32> {
    let input = egui::RawInput {
        viewports: std::iter::once((
            egui::ViewportId::ROOT,
            egui::ViewportInfo {
                native_pixels_per_point: Some(ppp),
                ..Default::default()
            },
        ))
        .collect(),
        ..Default::default()
    };
    let mut root = 0.0;
    ctx.run_ui(input, |ui| {
        root = ui.visuals().widgets.inactive.bg_stroke.width
    })
    .drop_without_applying_deltas();
    let mut out = vec![root];
    for which in [egui::Theme::Dark, egui::Theme::Light] {
        let v = &ctx.style_of(which).visuals;
        out.extend([
            v.window_stroke.width,
            v.selection.stroke.width,
            v.widgets.noninteractive.bg_stroke.width,
            v.widgets.inactive.bg_stroke.width,
            v.widgets.open.fg_stroke.width,
        ]);
    }
    out
}

#[test]
fn plain_widget_hairlines_sit_on_device_pixels() {
    // Blink floors a border to whole device px (one at least): 1 px is
    // 1 device px at 1.5x, as the crate's own borders.
    let ctx = egui::Context::default();
    Theme::vega().apply(&ctx);
    ctx.set_theme(egui::Theme::Light);
    for (ppp, device) in [(1.5, 1.0), (1.0, 1.0), (2.0, 2.0), (1.75, 1.0), (1.5, 1.0)] {
        for w in hairlines(&ctx, ppp) {
            assert_eq!(w * ppp, device, "{ppp}");
        }
    }
}

/// The table of a theme's style, shared by both tests below.
fn table_of(ctx: &egui::Context, mode: egui::Theme) -> egui::style::TableStyle {
    ctx.style_of(mode).visuals.table
}

/// Plain `egui_extras` tables take shadcn's Table: no stripes, border lines
/// between the rows only, `muted/50` under the pointer, `muted` on a
/// selected row and the style's cell padding, all from the recipes.
#[test]
fn extras_table_style() {
    for (name, t, mode) in common::snapshot_themes() {
        let ctx = egui::Context::default();
        t.apply(&ctx);
        let table = table_of(&ctx, mode);
        let p = t.palette_of(mode);
        assert!(!table.striped, "{name}");
        assert_eq!(
            table.hovered_row_fill,
            Some(p.muted.gamma_multiply(0.5)),
            "{name}"
        );
        assert_eq!(table.selected_row_fill, Some(p.muted), "{name}");
        let line = egui::Stroke::new(1.0, p.border);
        assert_eq!(table.header_stroke, line, "{name}");
        assert_eq!(table.row_stroke, line, "{name}");
        assert_eq!(table.column_stroke.width, 0.0, "{name}");
        assert_eq!(table.outer_stroke.width, 0.0, "{name}");
        // `p-2`; maia and luma have `p-3`.
        let padding = if name.starts_with("maia") || name.starts_with("luma") {
            12
        } else {
            8
        };
        assert_eq!(table.cell_margin, egui::Margin::same(padding), "{name}");
    }

    // The values are the recipes', so an app's edit of them reaches the table.
    let mut style = Style::vega();
    style.table_row.bg = Prop::fixed(Paint::Role(Role::Primary, 1.0));
    style.table_row.border_bottom_width = Prop::fixed(2.0);
    style.table_cell.pad_left = Prop::fixed(3.0);
    let t = Theme::new(style, Palette::light(), Palette::dark(), 10.0);
    let ctx = egui::Context::default();
    t.apply(&ctx);
    for mode in [egui::Theme::Dark, egui::Theme::Light] {
        let table = table_of(&ctx, mode);
        let p = t.palette_of(mode);
        assert_eq!(table.hovered_row_fill, Some(p.primary), "{mode:?}");
        assert_eq!(table.selected_row_fill, Some(p.primary), "{mode:?}");
        assert_eq!(table.row_stroke.width, 2.0, "{mode:?}");
        assert_eq!(table.header_stroke.width, 2.0, "{mode:?}");
        assert_eq!(table.cell_margin.left, 3, "{mode:?}");
        assert_eq!(table.cell_margin.right, 8, "{mode:?}");
    }
}

#[test]
fn extras_table_hairline_follows_scale() {
    let ctx = egui::Context::default();
    Theme::vega().apply(&ctx);
    for (ppp, device) in [(1.5, 1.0), (1.0, 1.0), (2.0, 2.0), (1.75, 1.0), (1.5, 1.0)] {
        hairlines(&ctx, ppp);
        for mode in [egui::Theme::Dark, egui::Theme::Light] {
            let table = table_of(&ctx, mode);
            let window = ctx.style_of(mode).visuals.window_stroke.width;
            assert_eq!(table.row_stroke.width, window, "{ppp}");
            assert_eq!(table.row_stroke.width * ppp, device, "{ppp}");
            assert_eq!(table.header_stroke.width * ppp, device, "{ppp}");
        }
    }

    // The table's lines have the recipe's width, also where the theme's
    // hairline (`Metrics::border`) is another one.
    let mut t = Theme::vega();
    t.metrics.border = 3.0;
    let ctx = egui::Context::default();
    t.apply(&ctx);
    for ppp in [1.0, 1.5, 2.0, 1.0] {
        hairlines(&ctx, ppp);
        let device = (ppp * 1.0_f32).floor();
        for mode in [egui::Theme::Dark, egui::Theme::Light] {
            let table = table_of(&ctx, mode);
            assert_eq!(table.row_stroke.width * ppp, device, "{mode:?} {ppp}");
            assert_eq!(table.header_stroke.width * ppp, device, "{mode:?} {ppp}");
        }
    }
}

/// A plain `egui_extras` table with a header, a selected row and a row under
/// the pointer.
#[test]
fn extras_table_snapshot() {
    use egui_extras::{Column, TableBuilder};
    const ROWS: [(&str, &str, &str); 4] = [
        ("INV001", "Paid", "$250.00"),
        ("INV002", "Pending", "$150.00"),
        ("INV003", "Unpaid", "$350.00"),
        ("INV004", "Paid", "$450.00"),
    ];
    common::snapshot_all_with(
        "extras_table",
        egui::vec2(380.0, 270.0),
        |ui| {
            TableBuilder::new(ui)
                .sense(egui::Sense::click())
                .columns(Column::exact(90.0), 3)
                .header(24.0, |mut row| {
                    for head in ["Invoice", "Status", "Amount"] {
                        row.col(|ui| {
                            ui.label(head);
                        });
                    }
                })
                .body(|body| {
                    body.rows(20.0, ROWS.len(), |mut row| {
                        let (invoice, status, amount) = ROWS[row.index()];
                        row.set_selected(row.index() == 2);
                        for cell in [invoice, status, amount] {
                            row.col(|ui| {
                                ui.label(cell);
                            });
                        }
                    });
                });
        },
        |h| {
            h.hover_at(egui::pos2(200.0, 100.0));
            h.run();
        },
    );
}
