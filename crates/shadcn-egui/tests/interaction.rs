//! Pointer, focus and keys as on upstream's element (conformance 2.6, 4.1):
//! a press focuses without a ring, a keyboard focus shows one, and each
//! widget clicks on its own activation keys; a disabled control shows the
//! cursor upstream gives it.

mod common;

use common::{Backend, Loop};
use egui::{Event, Id, Key, Pos2, Rect};
use shadcn_egui::components::button::Button;
use shadcn_egui::components::checkbox::Checkbox;
use shadcn_egui::components::input::Input;
use shadcn_egui::components::label::Label;
use shadcn_egui::components::scroll_area::ScrollArea;
use shadcn_egui::components::select::Select;
use shadcn_egui::components::shared::{interaction_state, pressable, ActivationKeys};
use shadcn_egui::components::slider::Slider;
use shadcn_egui::components::switch::Switch;
use shadcn_egui::components::table::{Column, Table};
use shadcn_egui::components::tabs::Tabs;
use shadcn_egui::components::textarea::Textarea;
use shadcn_egui::style::State;
use shadcn_egui::Theme;
use std::cell::Cell;

/// Two pressable targets side by side; returns each one's state per pass.
fn two_targets(ctx: &egui::Context, events: Vec<egui::Event>) -> [State; 2] {
    let mut st = [State::NONE; 2];
    common::pass(Loop::RunUi, ctx, events, |ui| {
        let theme = common::resolved(&Theme::vega(), egui::Theme::Light);
        for (i, x) in [0.0, 100.0].into_iter().enumerate() {
            let rect = Rect::from_min_size(egui::pos2(x, 0.0), egui::vec2(80.0, 30.0));
            let mut resp = ui.interact(rect, egui::Id::unique(("target", i)), egui::Sense::click());
            pressable(&mut resp, ActivationKeys::Button);
            st[i] = interaction_state(&theme, &resp, State::NONE);
        }
    });
    st
}

/// A pointer press focuses the target without a ring; Tab then moves focus
/// with one, and a press takes the ring away again.
#[test]
fn press_focuses_without_ring_and_keyboard_focus_shows_it() {
    let ctx = egui::Context::default();
    two_targets(&ctx, vec![]);
    let [a, _] = two_targets(&ctx, common::pointer_down(egui::pos2(40.0, 15.0)));
    assert!(a.contains(State::FOCUS), "{a:?}");
    assert!(!a.contains(State::FOCUS_VISIBLE), "{a:?}");
    two_targets(&ctx, common::pointer_up(egui::pos2(40.0, 15.0)));
    let [a, _] = two_targets(&ctx, vec![]);
    assert!(a.contains(State::FOCUS) && !a.contains(State::FOCUS_VISIBLE));

    two_targets(&ctx, common::key(Key::Tab));
    let [a, b] = two_targets(&ctx, vec![]);
    assert!(!a.contains(State::FOCUS), "{a:?}");
    assert!(b.contains(State::FOCUS | State::FOCUS_VISIBLE), "{b:?}");

    two_targets(&ctx, common::pointer_down(egui::pos2(40.0, 15.0)));
    let [a, b] = two_targets(&ctx, common::pointer_up(egui::pos2(40.0, 15.0)));
    assert!(a.contains(State::FOCUS) && !a.contains(State::FOCUS_VISIBLE));
    assert!(!b.contains(State::FOCUS));
}

/// The browser takes `:focus-visible` when focus moves: a pointer press or
/// drag that moves no focus leaves the ring of a keyboard focus, and a key
/// pressed on a widget a click focused shows the ring, a Ctrl shortcut not.
#[test]
fn the_ring_follows_focus_changes_not_every_press() {
    let ctx = egui::Context::default();
    two_targets(&ctx, vec![]);
    two_targets(&ctx, common::key(Key::Tab));
    let [a, _] = two_targets(&ctx, vec![]);
    assert!(a.contains(State::FOCUS_VISIBLE), "Tab: {a:?}");
    // A drag on empty ground: no click, so egui keeps the focus.
    let (from, to) = (egui::pos2(300.0, 200.0), egui::pos2(360.0, 200.0));
    two_targets(&ctx, common::pointer_down(from));
    two_targets(&ctx, vec![egui::Event::PointerMoved(to)]);
    let [a, _] = two_targets(&ctx, common::pointer_up(to));
    assert!(
        a.contains(State::FOCUS | State::FOCUS_VISIBLE),
        "drag: {a:?}"
    );

    let b = egui::pos2(140.0, 15.0);
    two_targets(&ctx, common::pointer_down(b));
    let [_, bs] = two_targets(&ctx, common::pointer_up(b));
    assert!(bs.contains(State::FOCUS) && !bs.contains(State::FOCUS_VISIBLE));
    let [_, bs] = two_targets(&ctx, common::key_with(egui::Modifiers::COMMAND, Key::S));
    assert!(!bs.contains(State::FOCUS_VISIBLE), "a shortcut: {bs:?}");
    let [_, bs] = two_targets(&ctx, common::key(Key::ArrowLeft));
    assert!(bs.contains(State::FOCUS_VISIBLE), "a key: {bs:?}");
}

/// The modality follows input in passes where no crate widget asks for
/// it: [`Theme::apply`]'s pass hooks take a key pressed in such a pass.
#[test]
fn the_modality_sees_passes_without_crate_widgets() {
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(80.0, 30.0));
    let run = |events, ask: bool| {
        let mut st = State::NONE;
        common::pass(Loop::RunUi, &ctx, events, |ui| {
            Theme::vega().apply(ui.ctx());
            ui.ctx().set_theme(egui::Theme::Light);
            let mut resp = ui.interact(rect, egui::Id::unique("t"), egui::Sense::click());
            if ask {
                pressable(&mut resp, ActivationKeys::Button);
                st = interaction_state(&Theme::current(ui.ctx()), &resp, State::NONE);
            }
        });
        st
    };
    run(vec![], true);
    run(common::pointer_down(rect.center()), true);
    let st = run(common::pointer_up(rect.center()), true);
    assert!(st.contains(State::FOCUS) && !st.contains(State::FOCUS_VISIBLE));
    run(common::key(Key::ArrowLeft), false);
    let st = run(vec![], true);
    assert!(st.contains(State::FOCUS_VISIBLE), "{st:?}");
}

/// A `<button>`: Enter clicks on press; Space shows `ACTIVE` while held and
/// clicks on release; a Space released after focus left clicks nothing.
#[test]
fn button_clicks_on_enter_press_and_space_release() {
    let ctx = egui::Context::default();
    let (rect, clicks, active) = (Cell::new(Rect::NOTHING), Cell::new(0), Cell::new(false));
    let run = |events| {
        common::pass(Loop::RunUi, &ctx, events, |ui| {
            Theme::vega().apply(ui.ctx());
            ui.ctx().set_theme(egui::Theme::Light);
            let resp = ui.add(Button::new("Save"));
            rect.set(resp.rect);
            clicks.set(clicks.get() + usize::from(resp.clicked()));
            active.set(
                interaction_state(&Theme::current(ui.ctx()), &resp, State::NONE)
                    .contains(State::ACTIVE),
            );
            ui.add(Button::new("Other"));
        });
    };
    run(vec![]);
    run(common::click(rect.get().center()));
    assert_eq!(clicks.get(), 1, "the press focuses, the release clicks");
    run(common::key(Key::Enter));
    assert_eq!(clicks.get(), 2, "Enter");
    run(common::key_down(Key::Space));
    assert_eq!(clicks.get(), 2, "Space down is no click");
    run(vec![]);
    assert!(active.get(), "a held Space presses the button");
    run(common::key_up(Key::Space));
    assert_eq!(clicks.get(), 3, "Space up clicks");
    assert!(!active.get());
    run(common::key(Key::Space));
    assert_eq!(clicks.get(), 4, "a Space tap clicks");

    run(common::key_down(Key::Space));
    run(common::key(Key::Tab));
    run(common::key_up(Key::Space));
    assert_eq!(clicks.get(), 4, "focus left before Space came up");
}

/// bits' checkbox toggles on Space, never on Enter.
#[test]
fn checkbox_toggles_on_space_only() {
    let ctx = egui::Context::default();
    let (rect, checked) = (Cell::new(Rect::NOTHING), Cell::new(false));
    let run = |events| {
        common::pass(Loop::RunUi, &ctx, events, |ui| {
            Theme::vega().apply(ui.ctx());
            ui.ctx().set_theme(egui::Theme::Light);
            let mut c = checked.get();
            rect.set(ui.add(Checkbox::new(&mut c)).rect);
            checked.set(c);
        });
    };
    run(vec![]);
    run(common::click(rect.get().center()));
    assert!(checked.get(), "a click toggles and focuses");
    run(common::key(Key::Enter));
    assert!(checked.get(), "Enter does nothing");
    run(common::key(Key::Space));
    assert!(!checked.get(), "Space toggles");
}

/// A slider's thumb takes focus on press; Space and Enter are no keys of
/// it, so they leave the value where it is.
#[test]
fn slider_focuses_on_press_and_ignores_space() {
    let ctx = egui::Context::default();
    let (rect, value, focused) = (Cell::new(Rect::NOTHING), Cell::new(50.0), Cell::new(false));
    let run = |events| {
        common::pass(Loop::RunUi, &ctx, events, |ui| {
            Theme::vega().apply(ui.ctx());
            ui.ctx().set_theme(egui::Theme::Light);
            ui.set_width(200.0);
            let mut v = value.get();
            let resp = ui.add(Slider::new(&mut v, 0.0..=100.0));
            rect.set(resp.rect);
            focused.set(resp.has_focus());
            value.set(v);
        });
    };
    run(vec![]);
    let quarter = rect.get().lerp_inside(egui::vec2(0.25, 0.5));
    run(common::click(quarter));
    assert!(focused.get(), "the press focuses the slider");
    let pressed = value.get();
    run(vec![egui::Event::PointerMoved(rect.get().right_center())]);
    run(common::key(Key::Space));
    run(common::key(Key::Enter));
    assert_eq!(value.get(), pressed, "Space and Enter move nothing");
}

/// bits' tabs activate automatically: the press focuses a trigger and so
/// selects it, before the release.
#[test]
fn tab_trigger_selects_on_press() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let active = Cell::new(0);
    let run = |events| {
        common::pass(Loop::RunUi, &ctx, events, |ui| {
            Theme::vega().apply(ui.ctx());
            ui.ctx().set_theme(egui::Theme::Light);
            let mut a = active.get();
            ui.add(Tabs::new(&mut a, &["Account", "Password"]));
            active.set(a);
        })
    };
    let out = run(vec![]);
    let password = common::bounds_by_label(&out, "Password").expect("trigger");
    run(common::pointer_down(password.center()));
    assert_eq!(active.get(), 1, "selected on press");
    assert!(ctx.memory(|m| m.focused().is_some()), "and focused");
}

/// bits' switch toggles on Enter and Space, both on keydown, once per key
/// repeat; the key coming up does nothing.
#[test]
fn switch_toggles_on_enter_and_space_presses_with_repeats() {
    let ctx = egui::Context::default();
    let (rect, on) = (Cell::new(Rect::NOTHING), Cell::new(false));
    let run = |events| {
        common::pass(Loop::RunUi, &ctx, events, |ui| {
            Theme::vega().apply(ui.ctx());
            ui.ctx().set_theme(egui::Theme::Light);
            let mut v = on.get();
            rect.set(ui.add(Switch::new(&mut v)).rect);
            on.set(v);
        });
    };
    run(vec![]);
    run(common::click(rect.get().center()));
    assert!(on.get(), "a click toggles and focuses");
    run(common::key(Key::Enter));
    assert!(!on.get(), "Enter");
    run(common::key(Key::Space));
    assert!(on.get(), "Space");
    run(common::key_down(Key::Enter));
    assert!(!on.get(), "on keydown");
    run(vec![egui::Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: true,
        modifiers: egui::Modifiers::NONE,
    }]);
    assert!(on.get(), "a repeat toggles again");
    run(common::key_up(Key::Enter));
    assert!(on.get(), "keyup does nothing");
}

/// bits' select trigger opens on Enter, Space and ArrowDown, on keydown.
#[test]
fn closed_select_opens_on_enter_space_and_arrow_down() {
    const FRUITS: [&str; 3] = ["Apple", "Banana", "Cherry"];
    let ctx = egui::Context::default();
    let (open, value) = (Cell::new(false), Cell::new(0usize));
    let run = |events| {
        common::pass(Loop::RunUi, &ctx, events, |ui| {
            Theme::vega().apply(ui.ctx());
            ui.ctx().set_theme(egui::Theme::Light);
            let mut v = value.get();
            let resp = ui.add(Select::new("fruit", &mut v, &FRUITS));
            open.set(egui::Popup::is_id_open(
                ui.ctx(),
                egui::Popup::default_response_id(&resp),
            ));
            value.set(v);
        });
    };
    run(vec![]);
    run(common::key(Key::Tab));
    assert!(!open.get());
    for k in [Key::Enter, Key::Space, Key::ArrowDown] {
        run(common::key_down(k));
        assert!(open.get(), "{k:?} opens");
        run(common::key_up(k));
        // Enter chooses the highlighted option and closes the list.
        run(common::key(Key::Enter));
        assert!(!open.get(), "after {k:?}, Enter closes");
        assert_eq!(value.get(), 0, "the highlight stayed on the value");
    }
}

/// The click target of a checkbox and a switch is larger than the
/// visible control: a click beside the control, inside the target, still
/// toggles it.
#[test]
fn a_click_beside_a_check_control_inside_its_target_toggles() {
    for switch in [false, true] {
        let ctx = egui::Context::default();
        let (rect, on) = (Cell::new(Rect::NOTHING), Cell::new(false));
        let run = |events| {
            common::pass(Loop::RunUi, &ctx, events, |ui| {
                Theme::vega().apply(ui.ctx());
                ui.ctx().set_theme(egui::Theme::Light);
                ui.add_space(20.0);
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    let mut c = on.get();
                    rect.set(if switch {
                        ui.add(Switch::new(&mut c)).rect
                    } else {
                        ui.add(Checkbox::new(&mut c)).rect
                    });
                    on.set(c);
                });
            });
        };
        run(vec![]);
        let beside = rect.get().left_center() - egui::vec2(4.0, 0.0);
        run(common::click(beside));
        assert!(on.get(), "switch {switch}: a click beside toggles");
        let above = rect.get().center_top() - egui::vec2(0.0, 4.0);
        run(common::click(above));
        assert!(!on.get(), "switch {switch}: a click above toggles");
    }
}

/// One control of [`a_disabled_control_shows_the_not_allowed_cursor`]:
/// drawn enabled or with `ui.add_enabled(false, ..)`.
type Control = fn(&mut egui::Ui, bool) -> egui::Response;

/// Upstream's `disabled:cursor-not-allowed` (checkbox, switch, select
/// trigger, textarea; the label as `peer-disabled:`): the pointer over a
/// disabled control, its hit area beside it included, shows the
/// not-allowed cursor, whether `add_enabled` or a disabled area disables
/// it. The input's rule comes with `disabled:pointer-events-none`, so the
/// browser shows the cursor of what lies under it: the default one here.
/// An enabled control never shows it.
#[test]
fn a_disabled_control_shows_the_not_allowed_cursor() {
    let controls: [(&str, Control, Option<f32>, bool); 6] = [
        (
            "checkbox",
            |ui, on| ui.add_enabled(on, Checkbox::new(&mut false)),
            Some(4.0),
            true,
        ),
        (
            "switch",
            |ui, on| ui.add_enabled(on, Switch::new(&mut false)),
            Some(4.0),
            true,
        ),
        (
            "select",
            |ui, on| ui.add_enabled(on, Select::new("fruit", &mut 0, &["Apple", "Pear"])),
            None,
            true,
        ),
        (
            "label",
            |ui, on| ui.add_enabled(on, Label::new("Email")),
            None,
            true,
        ),
        (
            "textarea",
            |ui, on| ui.add_enabled(on, Textarea::new(&mut String::new())),
            None,
            true,
        ),
        (
            "input",
            |ui, on| ui.add_enabled(on, Input::new(&mut String::new())),
            None,
            false,
        ),
    ];
    for (name, control, beside, shows) in controls {
        for (how, enabled, ui_enabled) in [
            ("enabled", true, true),
            ("add_enabled", false, true),
            ("disabled area", true, false),
        ] {
            let ctx = egui::Context::default();
            let rect = Cell::new(Rect::NOTHING);
            let run = |events| {
                common::pass(Loop::RunUi, &ctx, events, |ui| {
                    Theme::vega().apply(ui.ctx());
                    ui.ctx().set_theme(egui::Theme::Light);
                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        ui.add_enabled_ui(ui_enabled, |ui| rect.set(control(ui, enabled).rect));
                    });
                })
            };
            run(vec![]);
            let mut points = vec![rect.get().center()];
            points.extend(beside.map(|d| rect.get().left_center() - egui::vec2(d, 0.0)));
            for at in points {
                let cursor = run(vec![egui::Event::PointerMoved(at)])
                    .platform_output
                    .cursor_icon;
                let disabled = !(enabled && ui_enabled);
                if disabled && shows {
                    assert_eq!(
                        cursor,
                        egui::CursorIcon::NotAllowed,
                        "{name}, {how}, at {at:?}"
                    );
                } else {
                    assert_ne!(
                        cursor,
                        egui::CursorIcon::NotAllowed,
                        "{name}, {how}, at {at:?}"
                    );
                }
                if disabled && !shows {
                    assert_eq!(cursor, egui::CursorIcon::Default, "{name}, {how}");
                }
            }
        }
    }
}

/// The text `ui_fn` paints that contains `needle`: its bounds in a pass.
fn text_bounds(out: &egui::FullOutput, needle: &str) -> Rect {
    common::text_shapes(out)
        .into_iter()
        .find(|t| t.galley.text().contains(needle))
        .map(|t| t.visual_bounding_rect())
        .unwrap_or_else(|| panic!("no text containing {needle:?}"))
}

/// The text a pass asks the platform to copy, if any.
fn copied_text(out: &egui::FullOutput) -> Option<String> {
    out.platform_output.commands.iter().find_map(|c| match c {
        egui::OutputCommand::CopyText(s) => Some(s.clone()),
        _ => None,
    })
}

/// Press on the text containing `needle` near its start, drag a little
/// way into it and release, then move along the text with no button held
/// and press Ctrl+C. Returns what that copies.
fn select_then_hover(
    app_loop: Loop,
    needle: &str,
    mut ui_fn: impl FnMut(&mut egui::Ui),
) -> Option<String> {
    let ctx = egui::Context::default();
    let mut out = common::pass(app_loop, &ctx, vec![], &mut ui_fn);
    // Past an overlay's open animation (100 ms; a pass without a time is
    // egui's 1/60 s later): while it plays, the text moves and grows from
    // one pass to the next, away from the place measured here.
    for _ in 0..12 {
        out = common::pass(app_loop, &ctx, vec![], &mut ui_fn);
    }
    let r = text_bounds(&out, needle);
    let (y, start) = (r.center().y, r.left() + 1.0);
    let end = start + r.width() * 0.4;
    let _ = common::pass(
        app_loop,
        &ctx,
        common::pointer_down(egui::pos2(start, y)),
        &mut ui_fn,
    );
    let _ = common::pass(
        app_loop,
        &ctx,
        vec![egui::Event::PointerMoved(egui::pos2(end, y))],
        &mut ui_fn,
    );
    let _ = common::pass(
        app_loop,
        &ctx,
        common::pointer_up(egui::pos2(end, y)),
        &mut ui_fn,
    );
    let _ = common::pass(
        app_loop,
        &ctx,
        vec![egui::Event::PointerMoved(egui::pos2(r.right() - 1.0, y))],
        &mut ui_fn,
    );
    copied_text(&common::pass(
        app_loop,
        &ctx,
        vec![egui::Event::Copy],
        &mut ui_fn,
    ))
}

/// cpu-rendering.md section 5 tells a custom loop to run frames through
/// `Context::run_ui`: only there does egui end a label selection on the
/// release and hand Ctrl+C's text to the platform. Through its own
/// `begin_pass`/`end_pass` the selection follows the pointer after the
/// release and nothing is copied.
#[test]
fn dialog_text_selection_ends_on_release_only_under_run_ui() {
    use shadcn_egui::components::dialog::Dialog;
    let title = "Delete this session now";
    let dialog = |ui: &mut egui::Ui| {
        Theme::vega().apply(ui.ctx());
        Dialog::new("d", title).show(ui.ctx(), &mut true, |_| ());
    };
    let copied = select_then_hover(Loop::RunUi, title, dialog).expect("run_ui copies");
    assert!(
        !copied.is_empty() && title.starts_with(&copied) && copied.len() < title.len() - 4,
        "the selection stops where the button came up: {copied:?}"
    );
    assert_eq!(select_then_hover(Loop::Own, title, dialog), None);
}

/// A badge is a `span` upstream with no `select-none`: its text selects
/// and copies as the browser's does.
#[test]
fn badge_text_selects_and_copies() {
    use shadcn_egui::components::badge::{Badge, BadgeVariant};
    let text = "Experimental feature";
    for variant in [BadgeVariant::Default, BadgeVariant::Link] {
        let copied = select_then_hover(Loop::RunUi, text, |ui| {
            Theme::vega().apply(ui.ctx());
            ui.add(Badge::new(text).variant(variant));
        });
        let copied = copied.unwrap_or_else(|| panic!("{variant:?}: nothing copied"));
        assert!(
            !copied.is_empty() && text.starts_with(&copied) && copied.len() < text.len(),
            "{variant:?}: {copied:?}"
        );
    }
}

/// Crate text selects by default; an app that turns egui's
/// `selectable_labels` off turns selection off in crate text too (the
/// maintainer's exception to concept 1 of the API rules, 2026-10-30).
#[test]
fn text_selection_follows_egui_selectable_labels() {
    use shadcn_egui::components::badge::Badge;
    use shadcn_egui::components::dialog::Dialog;
    let (title, chip) = ("Delete this session now", "Experimental feature");
    for selectable in [true, false] {
        let setup = move |ui: &mut egui::Ui| {
            ui.ctx()
                .all_styles_mut(|s| s.interaction.selectable_labels = selectable);
            Theme::vega().apply(ui.ctx());
        };
        let dialog = select_then_hover(Loop::RunUi, title, |ui| {
            setup(ui);
            Dialog::new("d", title).show(ui.ctx(), &mut true, |_| ());
        });
        let badge = select_then_hover(Loop::RunUi, chip, |ui| {
            setup(ui);
            ui.add(Badge::new(chip));
        });
        assert_eq!(dialog.is_some(), selectable, "dialog title: {dialog:?}");
        assert_eq!(badge.is_some(), selectable, "badge: {badge:?}");
    }
}

/// A link badge (`href`, an `<a>`) takes the style's `[a]:hover` fill,
/// shows the pointing hand, reports the link role, focuses on a press and
/// clicks on Enter only; a plain badge keeps its fill under the pointer.
#[test]
fn a_link_badge_hovers_clicks_and_activates_on_enter_only() {
    use shadcn_egui::components::badge::Badge;
    let theme = common::resolved(&Theme::vega(), egui::Theme::Light);
    let primary = theme.role(shadcn_egui::style::Role::Primary);
    let fill_and_click = |link: bool, events: &[Vec<egui::Event>]| {
        let ctx = egui::Context::default();
        ctx.set_theme(egui::Theme::Light);
        ctx.all_styles_mut(|s| s.animation_time = 0.0);
        let (mut fill, mut clicks, mut cursor) = (None, 0, egui::CursorIcon::Default);
        let (mut info, mut rect) = (None, egui::Rect::NOTHING);
        let mut frames = vec![
            vec![],
            vec![egui::Event::PointerMoved(egui::pos2(500.0, 300.0))],
        ];
        frames.extend_from_slice(events);
        frames.push(vec![egui::Event::PointerMoved(egui::pos2(20.0, 10.0))]);
        frames.push(vec![]);
        for events in frames {
            let out = common::pass(Loop::RunUi, &ctx, events, |ui| {
                Theme::vega().apply(ui.ctx());
                let resp = ui.add(Badge::new("Docs").link(link));
                clicks += usize::from(resp.clicked());
                info = Some(resp.has_focus());
                rect = resp.rect;
            });
            fill = common::box_fills(&out)
                .into_iter()
                .find(|f| f.0 == rect)
                .map(|f| f.1);
            cursor = out.platform_output.cursor_icon;
        }
        (fill, clicks, cursor, info)
    };
    let (fill, _, cursor, _) = fill_and_click(true, &[]);
    assert_eq!(fill, Some(primary.gamma_multiply(0.8)), "link hover fill");
    assert_eq!(cursor, egui::CursorIcon::PointingHand);
    let (fill, _, cursor, _) = fill_and_click(false, &[]);
    assert_eq!(fill, Some(primary), "a plain badge keeps its fill");
    assert_ne!(cursor, egui::CursorIcon::PointingHand);

    // A press focuses the link; Space then does nothing, Enter clicks.
    let press = common::click(egui::pos2(20.0, 10.0));
    let (_, clicks, _, focused) = fill_and_click(true, std::slice::from_ref(&press));
    assert_eq!(
        (clicks, focused),
        (1, Some(true)),
        "a press clicks and focuses"
    );
    let (_, clicks, _, _) = fill_and_click(true, &[press.clone(), common::key(Key::Space)]);
    assert_eq!(clicks, 1, "Space does not activate a link");
    let (_, clicks, _, _) = fill_and_click(true, &[press, common::key(Key::Enter)]);
    assert_eq!(clicks, 2, "Enter activates a link");
}

/// A page that scrolls: a button "First" and a widget with its value below it.
struct TouchPage<'a> {
    ctx: egui::Context,
    time: Cell<f64>,
    /// Draws the widget; its rectangle, with the value changed by a click.
    add: &'a dyn Fn(&mut egui::Ui, &mut usize) -> Rect,
    value: Cell<usize>,
    first: Cell<(Id, Rect)>,
    widget: Cell<Rect>,
    offset: Cell<f32>,
}

impl<'a> TouchPage<'a> {
    fn new(add: &'a dyn Fn(&mut egui::Ui, &mut usize) -> Rect) -> Self {
        let ctx = egui::Context::default();
        Theme::vega().apply(&ctx);
        let page = Self {
            ctx,
            time: Cell::new(0.0),
            add,
            value: Cell::new(0),
            first: Cell::new((Id::NULL, Rect::NOTHING)),
            widget: Cell::new(Rect::NOTHING),
            offset: Cell::new(0.0),
        };
        page.rest();
        // egui scrolls by touch from the second one on.
        let ground = egui::pos2(300.0, 50.0);
        page.frame(Backend::Winit.touch_down(ground));
        page.frame(Backend::Winit.touch_up(ground));
        page.rest();
        page
    }

    fn frame(&self, events: Vec<Event>) {
        self.time.set(self.time.get() + 1.0 / 60.0);
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0))),
            time: Some(self.time.get()),
            events,
            ..Default::default()
        };
        self.ctx
            .run_ui(raw, |ui| {
                let shown = ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(100.0);
                    let first = ui.add(Button::new("First"));
                    self.first.set((first.id, first.rect));
                    let mut value = self.value.get();
                    self.widget.set((self.add)(ui, &mut value));
                    self.value.set(value);
                    ui.add_space(1000.0);
                });
                self.offset.set(shown.state.clamped_offset().y);
            })
            .drop_without_applying_deltas();
    }

    fn rest(&self) {
        for _ in 0..60 {
            self.frame(vec![]);
        }
    }

    fn focus(&self) -> Option<Id> {
        self.ctx.memory(|m| m.focused())
    }

    /// The finger goes down on the widget and pushes the page up.
    fn pan(&self, by: Backend) {
        let (from, before) = (self.widget.get().center(), self.offset.get());
        let focus = self.focus();
        self.frame(by.touch_down(from));
        assert_eq!(self.focus(), focus, "{by:?}: the finger goes down");
        for step in 1..=8 {
            let to = from - egui::vec2(0.0, 5.0 * step as f32);
            self.frame(by.touch_move(to));
            assert_eq!(self.focus(), focus, "{by:?}: the finger moves");
        }
        // Held still at the end: no fling.
        self.rest();
        self.frame(by.touch_up(from - egui::vec2(0.0, 40.0)));
        self.rest();
        assert!(
            self.offset.get() > before + 20.0,
            "{by:?}: the page scrolls"
        );
        assert_eq!(self.focus(), focus, "{by:?}: after the pan");
    }

    fn tap(&self, by: Backend, in_one_pass: bool) {
        let at = self.widget.get().center();
        if in_one_pass {
            self.frame([by.touch_down(at), by.touch_up(at)].concat());
        } else {
            let focus = self.focus();
            self.frame(by.touch_down(at));
            assert_eq!(self.focus(), focus, "{by:?}: the finger is down");
            self.frame(by.touch_up(at));
        }
        self.frame(vec![]);
    }
}

type Add = dyn Fn(&mut egui::Ui, &mut usize) -> Rect;

fn a_button(ui: &mut egui::Ui, value: &mut usize) -> Rect {
    let resp = ui.add(Button::new("Button"));
    *value += usize::from(resp.clicked());
    resp.rect
}

fn a_checkbox(ui: &mut egui::Ui, value: &mut usize) -> Rect {
    let mut on = *value > 0;
    let resp = ui.add(Checkbox::new(&mut on));
    *value = usize::from(on);
    resp.rect
}

fn some_tabs(ui: &mut egui::Ui, value: &mut usize) -> Rect {
    let rect = ui.add(Tabs::new(value, &["One", "Two"])).rect;
    // The one that is not selected.
    let at = if *value == 0 { 0.75 } else { 0.25 };
    let centre = rect.lerp_inside(egui::vec2(at, 0.5));
    Rect::from_center_size(centre, egui::vec2(2.0, 2.0))
}

fn a_table_row(ui: &mut egui::Ui, value: &mut usize) -> Rect {
    let table = Table::new().columns([Column::auto()]);
    let shown = table.show(ui, |t| {
        let row = t.row().sense(egui::Sense::click());
        row.show(|r| drop(r.text("Row"))).response
    });
    *value += usize::from(shown.inner.clicked());
    shown.inner.rect
}

const TOUCHED: [(&str, &Add); 4] = [
    ("button", &a_button),
    ("checkbox", &a_checkbox),
    ("tabs", &some_tabs),
    ("row", &a_table_row),
];

/// The browser focuses on a mouse press, but on touch only with the tap: a
/// finger that scrolls the page leaves the focus where it was.
#[test]
fn a_touch_focuses_with_the_tap_not_with_the_press() {
    for (name, add) in TOUCHED {
        for by in [Backend::Winit, Backend::Web] {
            for in_one_pass in [false, true] {
                let page = TouchPage::new(add);
                page.pan(by);
                assert_eq!((page.focus(), page.value.get()), (None, 0), "{name}");

                let first = page.first.get().0;
                page.ctx.memory_mut(|m| m.request_focus(first));
                page.rest();
                page.pan(by);
                assert_eq!((page.focus(), page.value.get()), (Some(first), 0), "{name}");

                page.tap(by, in_one_pass);
                let focus = page.focus();
                let case = format!("{name} {by:?}, one pass: {in_one_pass}");
                assert!(focus.is_some() && focus != Some(first), "{case}: {focus:?}");
                assert_eq!(page.value.get(), 1, "{case}");

                // A mouse on the same machine focuses with the press.
                let at = page.first.get().1.center();
                page.frame(common::pointer_down(at));
                assert_eq!(page.focus(), Some(first), "{case}");
            }
        }
    }
}

/// egui-winit gives the finger's lift its own place, and the pointer's
/// release the place of the last move: the two can differ in a tap.
#[test]
fn a_tap_whose_lift_lies_beside_the_release_focuses() {
    for (name, add) in TOUCHED {
        for in_one_pass in [false, true] {
            let page = TouchPage::new(add);
            let at = page.widget.get().center();
            let mut up = Backend::Winit.touch_up(at);
            up[0] = common::finger(at + egui::vec2(0.5, 0.0), egui::TouchPhase::End);
            let down = Backend::Winit.touch_down(at);
            if in_one_pass {
                page.frame([down, up].concat());
            } else {
                page.frame(down);
                page.frame(up);
            }
            let case = format!("{name}, one pass: {in_one_pass}");
            page.frame(vec![]);
            assert!(page.focus().is_some(), "{case}");
            assert_eq!(page.value.get(), 1, "{case}");

            // A mouse after the touch focuses with the press.
            let (first, rect) = page.first.get();
            page.frame(common::pointer_down(rect.center()));
            assert_eq!(page.focus(), Some(first), "{case}");
        }
    }
}

/// For a second finger eframe sends another press in the browser, at the
/// place of the first: a pinch that begins on a widget is no tap on it.
#[test]
fn a_second_finger_moves_no_focus() {
    for (name, add) in TOUCHED {
        let page = TouchPage::new(add);
        let at = page.widget.get().center();
        page.frame(Backend::Web.touch_down(at));
        let mut second = Backend::Web.touch_down(at);
        let there = at + egui::vec2(60.0, 40.0);
        second[1] = match common::finger(there, egui::TouchPhase::Start) {
            Event::Touch {
                device_id,
                phase,
                pos,
                force,
                ..
            } => Event::Touch {
                device_id,
                id: egui::TouchId(1),
                phase,
                pos,
                force,
            },
            other => other,
        };
        page.frame(second);
        assert_eq!((page.focus(), page.value.get()), (None, 0), "{name}");
        page.frame(vec![]);
        assert_eq!((page.focus(), page.value.get()), (None, 0), "{name}");
    }
}

/// Another tap on the widget with the focus leaves it there.
#[test]
fn a_second_tap_keeps_the_focus() {
    let page = TouchPage::new(&a_button);
    page.tap(Backend::Winit, false);
    let focus = page.focus();
    assert!(focus.is_some());
    page.tap(Backend::Winit, false);
    assert_eq!((page.focus(), page.value.get()), (focus, 2));
}

/// A tap, as a click, focuses a widget that is partly out of view where it is.
#[test]
fn a_tap_at_the_edge_does_not_scroll() {
    for by in [Backend::Winit, Backend::Web] {
        let page = TouchPage::new(&a_button);
        // The button is cut by the lower edge of the view.
        let far = |ui: &mut egui::Ui, value: &mut usize| {
            ui.add_space(300.0 - ui.cursor().top() - 20.0);
            a_button(ui, value)
        };
        let page = TouchPage { add: &far, ..page };
        page.rest();
        let rect = page.widget.get();
        assert!(rect.bottom() > 300.0 && rect.center().y < 300.0, "{rect}");
        page.tap(by, false);
        page.rest();
        assert!(page.focus().is_some());
        assert_eq!((page.offset.get(), page.value.get()), (0.0, 1));
    }
}

/// egui focuses none of its own buttons on a press or a tap, and the theme
/// leaves that as it is.
#[test]
fn touch_on_a_plain_egui_button_moves_no_focus_to_it() {
    let page = TouchPage::new(&|ui, value| {
        let resp = ui.button("egui");
        *value += usize::from(resp.clicked());
        resp.rect
    });
    let first = page.first.get().0;
    page.ctx.memory_mut(|m| m.request_focus(first));
    page.rest();
    page.pan(Backend::Winit);
    assert_eq!(page.focus(), Some(first));
    page.tap(Backend::Winit, false);
    // A click elsewhere takes the focus away.
    assert_eq!((page.focus(), page.value.get()), (None, 1));
}

/// bits focuses the slider's thumb by script on `pointerdown`, so also for a
/// finger.
#[test]
fn a_finger_focuses_the_slider_on_press() {
    for by in [Backend::Winit, Backend::Web] {
        let page = TouchPage::new(&|ui, value| {
            let mut v = *value as f32;
            let rect = ui.add(Slider::new(&mut v, 0.0..=100.0)).rect;
            *value = v as usize;
            rect
        });
        page.frame(by.touch_down(page.widget.get().center()));
        assert!(page.focus().is_some(), "{by:?}");
        assert_eq!(page.value.get(), 50);
    }
}
