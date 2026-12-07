//! Textarea: behaviour (typing, Enter, Tab, disabled), growth with the
//! content, width, accessibility, and the snapshots of upstream's demos.

mod common;

use egui::accesskit::Role as AccessRole;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use shadcn_egui::components::textarea::{textarea, Textarea, TextareaVariant};
use shadcn_egui::style::{AppVariant, Paint, Role};
use shadcn_egui::Theme;

/// A harness that draws `ui_fn` over a `String` under vega.
fn harness(
    text: &str,
    ui_fn: impl FnMut(&mut egui::Ui, &mut String) + 'static,
) -> Harness<'static, String> {
    let mut ui_fn = ui_fn;
    // A bare control has no accessible name (as upstream's demo); names are
    // not what this test checks.
    let mut h = Harness::builder()
        .with_accessibility_check(false)
        .build_ui_state(
            move |ui, text: &mut String| {
                Theme::vega().apply(ui.ctx());
                ui_fn(ui, text);
            },
            text.to_owned(),
        );
    h.run();
    h
}

#[test]
fn typing_writes_the_binding_and_reports_changed() {
    let changed = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = changed.clone();
    let mut h = harness("", move |ui, text| {
        if textarea(ui, text).changed() {
            seen.set(true);
        }
    });
    h.get_by_role(AccessRole::MultilineTextInput).focus();
    h.run();
    h.get_by_role(AccessRole::MultilineTextInput)
        .type_text("hello");
    h.run();
    assert_eq!(h.state(), "hello");
    assert!(changed.get(), "changed() fires on typing");
}

#[test]
fn enter_starts_a_new_line() {
    let mut h = harness("first", |ui, text| {
        ui.add(Textarea::new(text));
    });
    h.get_by_role(AccessRole::MultilineTextInput).focus();
    h.run();
    h.key_press(egui::Key::End);
    h.key_press(egui::Key::Enter);
    h.run();
    h.get_by_role(AccessRole::MultilineTextInput)
        .type_text("second");
    h.run();
    assert_eq!(h.state(), "first\nsecond");
}

/// Upstream's `<textarea>`: Tab moves the focus on and inserts nothing
/// (D-113, CP-06-12).
#[test]
fn tab_moves_the_focus_and_inserts_nothing() {
    let mut h = harness("", |ui, text| {
        ui.add(Textarea::new(text).id_salt("first"));
        let mut other = String::new();
        ui.add(Textarea::new(&mut other).id_salt("second"));
    });
    h.get_all_by_role(AccessRole::MultilineTextInput)
        .next()
        .unwrap()
        .focus();
    h.run();
    h.key_press(egui::Key::Tab);
    h.run();
    assert_eq!(h.state(), "", "no tab character");
    let mut fields = h.get_all_by_role(AccessRole::MultilineTextInput);
    let (first, second) = (fields.next().unwrap(), fields.next().unwrap());
    assert!(!first.is_focused(), "the first field lost the focus");
    assert!(second.is_focused(), "the second field has it");
}

/// `disabled` comes from the `Ui`: a disabled field takes no typing.
#[test]
fn a_disabled_ui_ignores_typing() {
    let mut h = harness("", |ui, text| {
        ui.add_enabled(false, Textarea::new(text));
    });
    h.get_by_role(AccessRole::MultilineTextInput).focus();
    h.run();
    h.get_by_role(AccessRole::MultilineTextInput)
        .type_text("nope");
    h.run();
    assert_eq!(h.state(), "");
}

/// `show` returns egui's `TextEditOutput`: the response and, while the
/// field has the focus, the cursor.
#[test]
fn show_returns_the_text_edit_output() {
    let ctx = egui::Context::default();
    Theme::vega().apply(&ctx);
    let mut text = String::from("abc");
    let mut cursor = None;
    for _ in 0..3 {
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let out = Textarea::new(&mut text).id_salt("out").show(ui);
            out.response.response.request_focus();
            cursor = out.cursor_range;
            assert_eq!(out.galley.text(), "abc");
        })
        .drop_without_applying_deltas();
    }
    assert!(cursor.is_some(), "a focused field reports its cursor");
}

/// The font families of every section of the text shapes `out` paints.
fn families(out: &egui::FullOutput) -> Vec<egui::FontFamily> {
    common::text_shapes(out)
        .iter()
        .flat_map(|t| t.galley.job.sections.iter())
        .map(|s| s.format.font_id.family.clone())
        .collect()
}

/// `font-mono` (#54): a monospace textarea lays out its text and its
/// hint text in `FontFamily::Monospace` at the recipe's size, with the
/// line height of the plain field; the plain field keeps the body font.
#[test]
fn a_monospace_textarea_lays_out_text_and_hint_in_monospace() {
    let theme = Theme::vega();
    let text = "PrivateKey = yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=\nListenPort = 51820";
    let galley = |mono: bool| {
        let ctx = egui::Context::default();
        theme.apply(&ctx);
        let mut text = text.to_owned();
        let mut galley = None;
        for _ in 0..2 {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                galley = Some(Textarea::new(&mut text).monospace(mono).show(ui).galley);
            })
            .drop_without_applying_deltas();
        }
        galley.expect("ran")
    };
    let (mono, plain) = (galley(true), galley(false));
    for s in &mono.job.sections {
        assert_eq!(s.format.font_id.family, egui::FontFamily::Monospace);
        assert_eq!(
            s.format.font_id.size,
            plain.job.sections[0].format.font_id.size
        );
    }
    assert!(plain
        .job
        .sections
        .iter()
        .all(|s| s.format.font_id.family != egui::FontFamily::Monospace));
    assert_eq!(mono.rows[0].height(), plain.rows[0].height(), "line height");

    for mono in [true, false] {
        let (_, out) = common::measure_output(&theme, egui::Theme::Light, |ui| {
            let mut empty = String::new();
            ui.add(
                Textarea::new(&mut empty)
                    .monospace(mono)
                    .hint_text("[Interface]"),
            )
        });
        let found = families(&out);
        assert!(!found.is_empty(), "the hint is painted");
        assert!(
            found
                .iter()
                .all(|f| (*f == egui::FontFamily::Monospace) == mono),
            "monospace {mono}: {found:?}"
        );
    }
}

/// `min-h-16`: an empty or short field is 64 px tall in every style.
#[test]
fn an_empty_field_takes_the_minimum_height() {
    for (name, theme, mode) in common::snapshot_themes() {
        let mut text = String::new();
        let h = common::measure(&theme, mode, |ui| ui.add(Textarea::new(&mut text))).height();
        assert_eq!(h, 64.0, "{name}");
        let mut short = String::from("one line");
        let h = common::measure(&theme, mode, |ui| ui.add(Textarea::new(&mut short))).height();
        assert_eq!(h, 64.0, "{name}: one line");
    }
}

/// `field-sizing-content`: past its minimum the field grows one line box
/// per line, its padding and border around them.
#[test]
fn the_field_grows_with_its_lines() {
    for (name, theme, mode) in common::themes() {
        let height = |lines: usize| {
            let mut text = vec!["line"; lines].join("\n");
            common::measure(&theme, mode, |ui| ui.add(Textarea::new(&mut text))).height()
        };
        let (five, six, seven) = (height(5), height(6), height(7));
        let line = six - five;
        assert!(line > 0.0, "{name}: grows");
        assert_eq!(seven - six, line, "{name}: one line box per line");
        // vega and nova: `py-2`, a 1 px border.
        assert_eq!(five, 5.0 * line + 18.0, "{name}: padding and border");
    }
}

/// Wrapped lines count as lines: a long text in a narrow field grows it.
#[test]
fn wrapped_text_grows_the_field() {
    let theme = Theme::vega();
    let mut text = "word ".repeat(40);
    let h = common::measure(&theme, egui::Theme::Light, |ui| {
        ui.add(Textarea::new(&mut text).desired_width(200.0))
    })
    .height();
    assert!(h > 100.0, "wraps and grows: {h}");
}

/// A word wider than the field breaks inside it, as Chrome's `<textarea>`
/// does (`overflow-wrap: break-word`, the UA default): the field keeps its
/// allocated width and grows in height; the box and the text stay inside
/// the allocation. A word that fits on a line by itself is moved down
/// whole, not broken.
#[test]
fn a_long_word_breaks_inside_the_field() {
    let theme = Theme::vega();
    let mut text = format!("see https://{}", "x".repeat(80));
    let mut start = egui::Pos2::ZERO;
    let mut galley = None;
    let (rect, out) = common::measure_output(&theme, egui::Theme::Light, |ui| {
        start = ui.cursor().min;
        let out = Textarea::new(&mut text).desired_width(200.0).show(ui);
        galley = Some(out.galley.clone());
        out.response.response
    });
    assert_eq!(rect.left(), start.x, "{rect:?}");
    assert_eq!(rect.width(), 200.0, "{rect:?}");
    let galley = galley.unwrap();
    assert!(galley.rows.len() > 3, "{} rows", galley.rows.len());
    assert!(galley.size().x <= 200.0, "galley {:?}", galley.size());
    // `see` stays alone on the first row: the URL fits no line beside it.
    assert_eq!(galley.rows[0].text().trim_end(), "see");
    assert!(galley.rows[1].text().starts_with("https"));
    for r in common::rect_shapes(&out) {
        assert!(
            r.rect.left() >= rect.left() && r.rect.right() <= rect.right(),
            "box {:?} outside {rect:?}",
            r.rect
        );
    }
    let tall = common::measure(&theme, egui::Theme::Light, |ui| {
        ui.add(Textarea::new(&mut text).desired_width(200.0))
    });
    let mut one_row = String::from("x");
    let one = common::measure(&theme, egui::Theme::Light, |ui| {
        ui.add(Textarea::new(&mut one_row).desired_width(200.0))
    });
    // The field holds every row: vega's `py-2` and border add 18.
    assert_eq!(tall.height(), galley.size().y + 18.0, "{tall:?}");
    assert!(tall.height() > one.height(), "{tall:?} {one:?}");
}

/// At its content minimum (the padding box around one `M`) the field
/// breaks a word after each char and keeps its box at the allocated rect.
#[test]
fn a_word_breaks_at_the_content_minimum() {
    let theme = Theme::vega();
    let mut text = String::from("MMMM");
    let mut start = egui::Pos2::ZERO;
    let (rect, out) = common::measure_output(&theme, egui::Theme::Light, |ui| {
        start = ui.cursor().min;
        ui.add(Textarea::new(&mut text).desired_width(0.0))
    });
    assert_eq!(rect.left(), start.x, "{rect:?}");
    for r in common::rect_shapes(&out) {
        assert!(
            r.rect.left() >= rect.left() && r.rect.right() <= rect.right(),
            "box {:?} outside {rect:?}",
            r.rect
        );
    }
}

/// A glyph wider than the content minimum's `M` stays inside the field:
/// the response is the allocated box, as Chrome clips the glyph inside
/// the field. Typed text and hint text alike.
#[test]
fn a_glyph_wider_than_the_content_minimum_keeps_the_response_in_the_box() {
    let theme = Theme::vega();
    for (typed, hint) in [("W", ""), ("WWW", ""), ("", "W")] {
        let mut text = String::from(typed);
        let mut start = egui::Pos2::ZERO;
        let mut narrow = 0.0;
        let (rect, out) = common::measure_output(&theme, egui::Theme::Light, |ui| {
            start = ui.cursor().min;
            narrow = common::measure(&theme, egui::Theme::Light, |ui| {
                let mut m = String::from("M");
                ui.add(Textarea::new(&mut m).desired_width(0.0))
            })
            .width();
            ui.add(Textarea::new(&mut text).hint_text(hint).desired_width(0.0))
        });
        assert_eq!(rect.left(), start.x, "{typed:?}/{hint:?}: {rect:?}");
        assert_eq!(rect.width(), narrow, "{typed:?}/{hint:?}: {rect:?}");
        for r in common::rect_shapes(&out) {
            assert!(
                r.rect.left() >= rect.left() && r.rect.right() <= rect.right(),
                "{typed:?}/{hint:?}: box {:?} outside {rect:?}",
                r.rect
            );
        }
    }
}

/// While empty, the field grows to hold its wrapped hint text, as Chrome's
/// `field-sizing: content` sizes an empty field by its placeholder.
#[test]
fn a_long_hint_grows_the_empty_field() {
    let theme = Theme::vega();
    let hint = "a long hint ".repeat(30);
    let mut text = String::new();
    let h = common::measure(&theme, egui::Theme::Light, |ui| {
        ui.add(
            Textarea::new(&mut text)
                .hint_text(hint.as_str())
                .desired_width(200.0),
        )
    })
    .height();
    assert!(h > 100.0, "grows with the hint: {h}");
}

/// Text entry fills up to `Metrics::field_max_width`; `.desired_width`
/// changes the cap, `f32::INFINITY` fills.
#[test]
fn width_caps_at_the_field_maximum_unless_desired() {
    let theme = Theme::vega();
    let max = theme.metrics.field_max_width;
    let mut text = String::new();
    let w = common::measure(&theme, egui::Theme::Light, |ui| {
        ui.add(Textarea::new(&mut text))
    })
    .width();
    assert_eq!(w, max);
    let mut avail = 0.0;
    let w = common::measure(&theme, egui::Theme::Light, |ui| {
        avail = ui.available_width();
        ui.add(Textarea::new(&mut text).desired_width(f32::INFINITY))
    })
    .width();
    assert!(w > max, "fills: {w}");
    assert_eq!(w, avail);
}

/// A field raised to its content minimum overflows a column narrower than
/// that minimum without widening it (conformance 3.6).
#[test]
fn the_field_overflows_a_narrow_column_without_widening_it() {
    let ctx = egui::Context::default();
    Theme::vega().apply(&ctx);
    let mut text = String::new();
    let mut widths = (0.0, 0.0);
    for _ in 0..2 {
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.allocate_ui(egui::vec2(10.0, 100.0), |ui| {
                ui.set_max_width(10.0);
                let field = ui.add(Textarea::new(&mut text));
                widths = (field.rect.width(), ui.min_rect().width());
            });
        })
        .drop_without_applying_deltas();
    }
    assert!(widths.0 > 10.0, "the field keeps its minimum: {widths:?}");
    assert_eq!(widths.1, 10.0, "the column keeps its width");
}

/// The box's 1 px border colour, the last one painted.
fn border(shapes: &[egui::epaint::RectShape]) -> Option<egui::Color32> {
    shapes
        .iter()
        .rev()
        .find(|r| r.stroke.width == 1.0)
        .map(|r| r.stroke.color)
}

/// `border-input focus-visible:border-ring focus-visible:ring-3
/// ring-ring/50`: the border is input-coloured at rest; focus turns it
/// ring-coloured and adds a 3 px ring at half alpha. A text field matches
/// `:focus-visible` after a pointer press too.
#[test]
fn a_focused_field_shows_the_ring() {
    for (name, theme, mode) in common::themes() {
        let p = theme.palette_of(mode);
        let mut text = String::new();
        let (rect, idle) = common::measure_output(&theme, mode, |ui| {
            ui.add(Textarea::new(&mut text).id_salt("field"))
        });
        let idle = common::rect_shapes(&idle);
        assert_eq!(border(&idle), Some(p.input), "{name} idle: {idle:?}");
        assert!(
            idle.iter().all(|r| r.stroke.width != 3.0),
            "{name}: ring while idle"
        );
        let (_, focused) = common::measure_output(&theme, mode, |ui| {
            let resp = ui.add(Textarea::new(&mut text).id_salt("field"));
            resp.request_focus();
            resp
        });
        let focused = common::rect_shapes(&focused);
        assert_eq!(
            border(&focused),
            Some(p.ring),
            "{name} focused: {focused:?}"
        );
        let ring = focused
            .iter()
            .find(|r| r.stroke.width == 3.0)
            .unwrap_or_else(|| panic!("{name}: no ring in {focused:?}"));
        assert_eq!(ring.stroke.color, p.ring.gamma_multiply(0.5), "{name}");
        assert_eq!(ring.rect, rect, "{name}");
    }

    // A pointer press focuses the field and shows the ring.
    let theme = Theme::vega();
    let ring = theme.palette_of(egui::Theme::Light).ring;
    let ctx = egui::Context::default();
    theme.apply(&ctx);
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|s| s.animation_time = 0.0);
    let mut text = String::new();
    let mut frame = |events: Vec<egui::Event>| {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut rect = egui::Rect::NOTHING;
        let mut out = ctx.run_ui(input, |ui| rect = ui.add(Textarea::new(&mut text)).rect);
        out.textures_delta.clear();
        (rect, out)
    };
    let (rect, _) = frame(Vec::new());
    let _ = frame(common::click(rect.center()));
    let (_, out) = frame(Vec::new());
    let shapes = common::rect_shapes(&out);
    assert_eq!(border(&shapes), Some(ring), "pointer focus: {shapes:?}");
    assert!(shapes.iter().any(|r| r.stroke.width == 3.0), "{shapes:?}");
}

/// `aria-invalid:border-destructive aria-invalid:ring-3`: dark themes use
/// the `/50` border and `/40` ring.
#[test]
fn an_invalid_field_shows_the_destructive_border_and_ring() {
    for (name, theme, mode) in common::themes() {
        let mut text = String::new();
        let (_, out) = common::measure_output(&theme, mode, |ui| {
            ui.add(Textarea::new(&mut text).invalid(true))
        });
        let shapes = common::rect_shapes(&out);
        let d = theme.palette_of(mode).destructive;
        let (border, ring) = if name.ends_with("dark") {
            (d.gamma_multiply(0.5), d.gamma_multiply(0.4))
        } else {
            (d, d.gamma_multiply(0.2))
        };
        assert!(
            shapes
                .iter()
                .any(|r| r.stroke.width == 1.0 && r.stroke.color == border),
            "{name}: border in {shapes:?}"
        );
        assert!(
            shapes
                .iter()
                .any(|r| r.stroke.width == 3.0 && r.stroke.color == ring),
            "{name}: ring in {shapes:?}"
        );
    }
}

/// `disabled:opacity-50`, and in nova and lyra `disabled:bg-input/50`: a
/// disabled `Ui` paints the text at the part's disabled opacity and the
/// box in its disabled fill at the same opacity.
#[test]
fn a_disabled_ui_fades_the_field() {
    use shadcn_egui::style::{pick, State};
    for (name, theme, mode) in common::themes() {
        let layers = [&*theme.style.textarea];
        let dark = mode == egui::Theme::Dark;
        let disabled = State::DISABLED.with(State::DARK, dark);
        let opacity = pick(&layers, |r| &r.opacity, disabled).expect("disabled opacity");
        let mut text = String::from("abc");
        let (_, on) = common::measure_output(&theme, mode, |ui| ui.add(Textarea::new(&mut text)));
        let (rect, off) = common::measure_output(&theme, mode, |ui| {
            ui.add_enabled(false, Textarea::new(&mut text))
        });
        assert_eq!(
            common::text_colour(&off),
            common::text_colour(&on).gamma_multiply(opacity),
            "{name}"
        );
        let r = common::resolved(&theme, mode);
        let fill = pick(&layers, |r| &r.bg, disabled).map_or(egui::Color32::TRANSPARENT, |p| {
            r.paint(p).gamma_multiply(opacity)
        });
        // The fill is the box, or under an opaque border the box less half
        // the border (the browser's background bleed avoidance).
        // Faded, fill and border are one mesh, feathered half a point out.
        let painted = common::box_fills(&off)
            .into_iter()
            .find(|(r, fill)| {
                rect.expand(1.0).contains_rect(*r)
                    && r.width() >= rect.width() - 1.0
                    && *fill != egui::Color32::TRANSPARENT
            })
            .map_or(egui::Color32::TRANSPARENT, |(_, fill)| fill);
        assert_eq!(painted, fill, "{name}");
    }
    // nova and lyra fill the disabled box; vega does not.
    use shadcn_egui::style::Style;
    let bg = |t: &Style, s: State| pick(&[&*t.textarea], |r| &r.bg, s);
    let (nova, vega) = (Style::nova(), Style::vega());
    assert_ne!(bg(&nova, State::DISABLED), bg(&nova, State::NONE));
    assert_eq!(bg(&vega, State::DISABLED), bg(&vega, State::NONE));
}

/// shadcn textarea `text-base md:text-sm`: the field text is 16 px in a
/// window narrower than 768 px, 14 px from 768 px up.
#[test]
fn the_text_follows_the_md_breakpoint() {
    let theme = Theme::vega();
    let text_px = |width: f32| {
        let ctx = egui::Context::default();
        theme.apply(&ctx);
        ctx.set_theme(egui::Theme::Light);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 400.0),
            )),
            ..Default::default()
        };
        let mut text = String::from("Hello");
        let mut out = None;
        for _ in 0..2 {
            out = Some(common::no_textures(ctx.run_ui(input.clone(), |ui| {
                ui.add(Textarea::new(&mut text));
            })));
        }
        common::text_shapes(&out.unwrap())
            .iter()
            .map(|t| t.galley.job.sections[0].format.font_id.size)
            .next()
            .expect("the field's text")
    };
    assert_eq!(text_px(767.0), theme.metrics.text_base);
    assert_eq!(text_px(768.0), theme.metrics.text_sm);
}

/// The empty field shows its hint in the style's placeholder colour.
#[test]
fn the_hint_takes_the_placeholder_colour() {
    let theme = Theme::vega();
    let mut text = String::new();
    let (_, out) = common::measure_output(&theme, egui::Theme::Light, |ui| {
        ui.add(Textarea::new(&mut text).hint_text("Type here"))
    });
    let want = common::resolved(&theme, egui::Theme::Light).role(Role::MutedForeground);
    assert_eq!(common::text_colour(&out), want);
}

/// A recipe without a placeholder colour shows the hint in upstream's
/// `placeholder:text-muted-foreground`, never in an egui colour
/// (conformance 2.1).
#[test]
fn a_recipe_without_a_placeholder_colour_falls_back_to_muted() {
    const PLAIN: AppVariant<TextareaVariant> = TextareaVariant::app("plain");
    let theme = Theme::vega().variant(PLAIN, TextareaVariant::Default, |r, _| {
        r.textarea.text = shadcn_egui::style::Prop::default();
    });
    let mut text = String::new();
    let (_, out) = common::measure_output(&theme, egui::Theme::Light, |ui| {
        ui.add(
            Textarea::new(&mut text)
                .hint_text("Type here")
                .variant(PLAIN),
        )
    });
    let want = common::resolved(&theme, egui::Theme::Light).role(Role::MutedForeground);
    assert_eq!(common::text_colour(&out), want);
}

/// An app variant's edit reaches the drawn field.
#[test]
fn an_app_variant_recolours_the_field() {
    const BRAND: AppVariant<TextareaVariant> = TextareaVariant::app("brand");
    let theme = Theme::vega().variant(BRAND, TextareaVariant::Default, |r, _| {
        r.textarea.text.set(Paint::Role(Role::Destructive, 1.0))
    });
    let mut text = String::from("typed");
    let (_, out) = common::measure_output(&theme, egui::Theme::Light, |ui| {
        ui.add(Textarea::new(&mut text).variant(BRAND))
    });
    let want = common::resolved(&theme, egui::Theme::Light).role(Role::Destructive);
    assert_eq!(common::text_colour(&out), want);
}

/// A recipe without `field-sizing-content` cannot be drawn (no scrolling
/// field): it fails a `debug_assert!` instead of drawing silently wrong.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "grows with its content")]
fn a_recipe_that_does_not_grow_fails_a_debug_assert() {
    const FIXED: AppVariant<TextareaVariant> = TextareaVariant::app("fixed");
    let theme = Theme::vega().variant(FIXED, TextareaVariant::Default, |r, _| {
        r.textarea.field_sizing_content.set(false)
    });
    let mut text = String::new();
    let _ = common::measure(&theme, egui::Theme::Light, |ui| {
        ui.add(Textarea::new(&mut text).variant(FIXED))
    });
}

/// Upstream's textarea-demo and textarea-button, then the disabled
/// (`disabled` from the `Ui`) and invalid (`aria-invalid`) states on the
/// bare field, a filled field with a wrapped and a broken line, and a
/// focused one. textarea-field, -disabled and -invalid wrap the field in
/// a Field: their own snapshots follow.
#[test]
fn textarea_snapshot() {
    use shadcn_egui::components::button::Button;
    // `text-base md:text-sm`: the phone and the desktop text size.
    common::snapshot_widths("textarea", 700.0, common::snapshot_themes(), |ui| {
        let mut demo = String::new();
        let mut button = String::new();
        let mut disabled = String::new();
        let mut invalid = String::new();
        let mut filled = String::from(
            "A message long enough to wrap onto a second line in the phone layout, \
             and a line of its own:\nthe last line.",
        );
        let mut focused = String::from("typing here");
        let hint = "Type your message here.";
        ui.add(Textarea::new(&mut demo).hint_text(hint).id_salt("demo"));
        ui.add_space(16.0);
        // textarea-button: `grid w-full gap-2`.
        shadcn_egui::layout::vstack(ui, 8.0, |ui| {
            ui.add(Textarea::new(&mut button).hint_text(hint).id_salt("button"));
            ui.add(Button::new("Send message"));
        });
        ui.add_space(16.0);
        ui.add_enabled(
            false,
            Textarea::new(&mut disabled)
                .hint_text(hint)
                .id_salt("disabled"),
        );
        ui.add_space(16.0);
        ui.add(
            Textarea::new(&mut invalid)
                .hint_text(hint)
                .invalid(true)
                .id_salt("invalid"),
        );
        ui.add_space(16.0);
        ui.add(Textarea::new(&mut filled).id_salt("filled"));
        ui.add_space(16.0);
        let resp = ui.add(Textarea::new(&mut focused).id_salt("focused"));
        resp.request_focus();
    });
}

/// A Field demo at the desktop width, where `md:text-sm` applies as on
/// the docs page; the bare field's phone size is in `textarea_snapshot`.
/// The demos set no width: the field gets 384 points here.
fn field_demo(name: &str, add: impl Fn(&mut egui::Ui)) {
    common::snapshot_all(name, egui::vec2(800.0, 190.0), |ui| {
        ui.allocate_ui(egui::vec2(384.0, ui.available_height()), |ui| {
            ui.set_width(384.0);
            add(ui);
        });
    });
}

/// textarea-field: a label, a description, then the field.
#[test]
fn textarea_field_snapshot() {
    use shadcn_egui::components::field::{field_description, field_label, Field};
    field_demo("textarea_field", |ui| {
        Field::new().show(ui, |ui| {
            field_label(ui, "Message");
            field_description(ui, "Enter your message below.");
            ui.add(Textarea::new(&mut String::new()).hint_text("Type your message here."));
        });
    });
}

/// textarea-disabled: `data-disabled` on the field and `disabled` on the
/// textarea, both from a disabled `Ui`.
#[test]
fn textarea_disabled_snapshot() {
    use shadcn_egui::components::field::Field;
    field_demo("textarea_disabled", |ui| {
        ui.add_enabled_ui(false, |ui| {
            Field::new().label("Message").show(ui, |ui| {
                ui.add(Textarea::new(&mut String::new()).hint_text("Type your message here."))
            });
        });
    });
}

/// textarea-invalid: `data-invalid` on the field; the textarea takes
/// `aria-invalid` from it, the description follows it.
#[test]
fn textarea_invalid_snapshot() {
    use shadcn_egui::components::field::Field;
    field_demo("textarea_invalid", |ui| {
        Field::new()
            .invalid(true)
            .label("Message")
            .description("Please enter a valid message.")
            .show(ui, |ui| {
                ui.add(Textarea::new(&mut String::new()).hint_text("Type your message here."))
            });
    });
}

/// Where [`host_frame`] shows the field.
#[derive(Clone, Copy, Debug)]
enum Host {
    /// The pass's root `Ui`.
    Screen,
    /// A plain egui container: a group frame.
    Plain,
    /// A crate container: a card's content.
    Card,
    /// A raw `egui::Area`, whose first frame is an invisible sizing pass.
    Area,
}

/// The text the host tests show: two rows in a field of the maximum width.
const WRAPPING: &str = "A message long enough to wrap onto a second row of the field, \
     and then some more words to be sure.";

/// One frame of a textarea holding `text` in `host` under `app_loop`:
/// how many passes it took and the field's rect.
fn host_frame(
    app_loop: common::Loop,
    ctx: &egui::Context,
    host: Host,
    text: &mut String,
) -> (u64, egui::Rect) {
    use shadcn_egui::components::card::{card_content, Card};
    let before = ctx.cumulative_pass_nr();
    let mut rect = egui::Rect::NOTHING;
    let _ = common::pass(app_loop, ctx, vec![], |ui| {
        let mut add = |ui: &mut egui::Ui| ui.add(Textarea::new(text).id_salt("hosted")).rect;
        rect = match host {
            Host::Screen => add(ui),
            Host::Plain => egui::Frame::group(ui.style()).show(ui, add).inner,
            Host::Card => Card::new().show(ui, |ui| card_content(ui, add)),
            Host::Area => {
                egui::Area::new(egui::Id::unique("area"))
                    .fixed_pos(egui::pos2(40.0, 40.0))
                    // egui's fade-in animates the Area itself.
                    .fade_in(false)
                    .show(ui.ctx(), add)
                    .inner
            }
        };
    });
    (ctx.cumulative_pass_nr() - before, rect)
}

/// A context under vega light, as the host tests use it.
fn vega_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    Theme::vega().apply(&ctx);
    ctx.set_theme(egui::Theme::Light);
    ctx
}

/// The field's settled size on the screen under `app_loop`, its text
/// [`WRAPPING`]: in the pass window, narrower than `md`, so 16 px text.
fn screen_size(app_loop: common::Loop) -> egui::Vec2 {
    let ctx = vega_ctx();
    let mut text = String::from(WRAPPING);
    let mut size = egui::Vec2::ZERO;
    for _ in 0..3 {
        size = host_frame(app_loop, &ctx, Host::Screen, &mut text).1.size();
    }
    size
}

/// In a plain egui host and in a card's content, under both app loops,
/// the field holds its wrapped text at the maximum width from the first
/// frame on: every frame takes one pass, and after egui's own second
/// frame none asks for a repaint.
#[test]
fn a_field_settles_in_a_card_and_in_a_plain_host_under_both_loops() {
    for app_loop in common::Loop::BOTH {
        let want = screen_size(app_loop);
        for host in [Host::Plain, Host::Card] {
            let ctx = vega_ctx();
            let mut text = String::from(WRAPPING);
            for frame in 0..3 {
                let (passes, rect) = host_frame(app_loop, &ctx, host, &mut text);
                let case = format!("{app_loop:?} {host:?} frame {frame}");
                assert_eq!(passes, 1, "{case}");
                assert_eq!(rect.size(), want, "{case}: {rect:?}");
                // egui asks for a second frame after a context's first,
                // with a plain label alone too, and egui 0.37 a third, as it
                // sends the window its theme in the first.
                if frame > 1 {
                    assert!(!ctx.has_requested_repaint(), "{case}");
                }
            }
        }
    }
}

/// In an `egui::Area`, under both app loops, the frame after egui's
/// invisible sizing pass shows the field at its screen size; the frame
/// after that takes one pass and asks for no repaint.
#[test]
fn a_field_settles_in_an_area_under_both_loops() {
    for app_loop in common::Loop::BOTH {
        let want = screen_size(app_loop);
        let ctx = vega_ctx();
        let mut text = String::from(WRAPPING);
        let _sizing = host_frame(app_loop, &ctx, Host::Area, &mut text);
        let (_, rect) = host_frame(app_loop, &ctx, Host::Area, &mut text);
        assert_eq!(rect.size(), want, "{app_loop:?}: after sizing: {rect:?}");
        let (passes, rect) = host_frame(app_loop, &ctx, Host::Area, &mut text);
        assert_eq!(passes, 1, "{app_loop:?}");
        assert_eq!(rect.size(), want, "{app_loop:?}: settled: {rect:?}");
        assert!(!ctx.has_requested_repaint(), "{app_loop:?}");
    }
}
