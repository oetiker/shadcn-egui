//! The gallery example's screen: every component under the default preset.

mod common;

use egui::accesskit::{AriaCurrent, Role};
use egui_kittest::kittest::{NodeT as _, Queryable};
use egui_kittest::{Harness, SnapshotOptions, SnapshotResults};
use shadcn_egui::reference::{gallery_ui, gallery_ui_with, GallerySection, GalleryState};
use shadcn_egui::{Preset, Theme};

/// Tall enough that nothing needs scrolling.
const FULL: egui::Vec2 = egui::vec2(1280.0, 3394.0);

/// The gallery in a harness, its page colour also under kittest's 8px outer
/// margin, so no band of another colour shows.
fn page(ui: &mut egui::Ui, state: &mut GalleryState) {
    // Painted first, under the panels, in the colour of the theme the last
    // pass applied (`gallery_ui` applies its preset on the first pass).
    let bg = Theme::current(ui.ctx()).palette().background;
    let page = ui.ctx().viewport_rect();
    ui.ctx()
        .layer_painter(egui::LayerId::background())
        .rect_filled(page, 0.0, bg);
    gallery_ui(ui, state);
}

fn harness(state: GalleryState, size: egui::Vec2) -> Harness<'static, GalleryState> {
    let mut h = Harness::builder()
        .with_size(size)
        .build_ui_state(page, state);
    // Reduced motion: every transition jumps to its end state and the
    // spinner holds still, so the frame `run` settles on is the one shown.
    h.ctx.all_styles_mut(|s| s.animation_time = 0.0);
    h.run();
    h
}

/// The whole gallery, light and dark; and `docs/gallery-screen.png`, the README's view of the light one.
#[test]
fn gallery_default_preset() {
    let mut results = SnapshotResults::new();
    for (suffix, mode) in [("light", egui::Theme::Light), ("dark", egui::Theme::Dark)] {
        let mut h = harness(GalleryState::new(Preset::default(), mode), FULL);
        results.add(common::try_snapshot(&mut h, format!("gallery_{suffix}")));
    }
    let docs = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs");
    let mut h = harness(GalleryState::default(), egui::vec2(1280.0, 900.0));
    let options = SnapshotOptions::new().output_path(docs);
    results.add(common::try_snapshot_options(
        &mut h,
        "gallery-screen",
        &options,
    ));
}

/// Switched from light to dark, the gallery draws as when started dark:
/// its text draws from the font atlas egui built for dark mode.
#[test]
fn gallery_switched_to_dark_draws_as_started_dark() {
    let mut h = harness(GalleryState::default(), FULL);
    h.state_mut().mode = egui::Theme::Dark;
    h.run();
    common::snapshot(&mut h, "gallery_dark");
}

fn stateful(state: GalleryState) -> Harness<'static, GalleryState> {
    harness(state, FULL)
}

#[test]
fn a_valid_code_sets_the_pickers() {
    let mut h = stateful(GalleryState::default());
    h.state_mut().code = "b2D0wqNxT".into();
    h.get_by_role_and_label(Role::Button, "Apply").click();
    h.run();
    let want = Preset::from_code("b2D0wqNxT").expect("README code decodes");
    assert_eq!(h.state().preset, want);
    assert!(h.query_by_label_contains("Not a preset code").is_none());
}

#[test]
fn an_invalid_code_shows_an_error_and_changes_nothing() {
    let mut h = stateful(GalleryState::default());
    h.state_mut().code = "x-1".into();
    h.get_by_role_and_label(Role::Button, "Apply").click();
    h.run();
    assert_eq!(h.state().preset, Preset::default());
    h.get_by_label_contains("Not a preset code: unknown preset code version 'x'");
}

#[test]
fn a_picker_change_rewrites_the_code() {
    let mut h = stateful(GalleryState::default());
    h.get_by_role_and_label(Role::ComboBox, "Style").click();
    h.run();
    h.get_by_role_and_label(Role::ListBoxOption, "vega").click();
    h.run();
    let want = Preset::default().style(shadcn_egui::StyleName::Vega);
    assert_eq!(h.state().preset, want);
    assert_eq!(Some(h.state().code.clone()), want.to_code());
}

#[test]
fn the_dialog_closes_on_its_own_buttons() {
    let mut h = stateful(GalleryState::default());
    for close in ["Save changes", "Cancel"] {
        h.get_by_role_and_label(Role::Button, "Open dialog").click();
        h.run();
        h.get_by_label("Edit profile");
        h.get_by_role_and_label(Role::Button, close).click();
        h.run();
        assert!(h.query_by_label("Edit profile").is_none(), "{close}");
    }
}

/// The Table's card sorts and filters its rows, and its total follows.
#[test]
fn the_tables_rows_sort_and_filter() {
    let mut h = stateful(GalleryState::default());
    let rows = |h: &Harness<'_, GalleryState>| {
        let mut rows: Vec<_> = (1..=4)
            .filter_map(|n| Some((h.query_by_label(&format!("INV00{n}"))?.rect().top(), n)))
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.iter().map(|row| row.1.to_string()).collect::<String>()
    };
    assert_eq!(rows(&h), "1234");
    for order in ["2134", "4312", "1234"] {
        h.get_by_role_and_label(Role::Button, "Amount").click();
        h.run();
        assert_eq!(rows(&h), order);
    }
    h.get_by_role_and_label(Role::Button, "Filter Status")
        .click();
    h.run();
    for (status, order, total) in [
        ("Paid", "14", "$700.00"),
        ("Unpaid", "134", "$1,050.00"),
        ("Paid", "3", "$350.00"),
        ("Unpaid", "1234", "$1,200.00"),
    ] {
        h.get_by_role_and_label(Role::CheckBox, status).click();
        h.run();
        assert_eq!(rows(&h), order);
        assert!(h.query_all_by_label(total).next().is_some(), "{total}");
    }
    h.key_press(egui::Key::Escape);
    h.run();
    h.get_by_role_and_label(Role::Button, "Columns").click();
    h.run();
    h.get_by_role_and_label(Role::CheckBox, "Method").click();
    h.run();
    assert!(h.query_by_label("PayPal").is_none());
}

/// The README's preset code, applied through the code field, restyles the
/// whole gallery: style, colours, fonts and the icon library.
#[cfg(all(feature = "fonts-all", feature = "icons-all"))]
#[test]
fn gallery_after_applying_a_code() {
    // Luma's larger controls need more height.
    let mut h = harness(GalleryState::default(), egui::vec2(1280.0, 3755.0));
    h.state_mut().code = "b2D0wqNxT".into();
    h.get_by_role_and_label(Role::Button, "Apply").click();
    h.run();
    // Leave the Apply button unhovered.
    h.hover_at(egui::pos2(1270.0, 3745.0));
    h.run();
    common::snapshot(&mut h, "gallery_code_b2D0wqNxT_light");
}

/// The passes of the gallery's first three frames and the bounds of the
/// widget named `label` in each, its preset and mode applied before the
/// first pass (the `gallery` example's app creator) or only by
/// `gallery_ui` in its first pass.
fn first_frames(before: bool, label: &str) -> Vec<(usize, Option<egui::Rect>)> {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut state = GalleryState::new(Preset::default(), egui::Theme::Light);
    if before {
        state.preset.apply(&ctx);
        ctx.set_theme(state.mode);
    }
    (0..3)
        .map(|_| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, FULL)),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| gallery_ui(ui, &mut state));
            out.textures_delta.clear();
            (
                out.platform_output.num_completed_passes,
                common::bounds_by_label(&out, label),
            )
        })
        .collect()
}

/// Applied before the first pass, the gallery's first frame is in the
/// preset's fonts: the Apply button in frame 0 has the bounds it settles
/// on in frame 2. Applied only in the first pass, the fonts arrive a pass
/// late, in frame 0's second pass: frame 0 takes two passes either way
/// (its first is discarded), so under egui 0.37, which takes the new
/// fonts in the next pass, it ends settled too (under 0.34 it ended in egui's default
/// font). Either way the later frames take one pass each: the form rows
/// are Fields, which keep no row height from the previous pass.
#[test]
fn the_gallery_applied_before_the_first_pass_is_in_its_fonts_in_its_first_frame() {
    let early = first_frames(true, "Apply");
    assert!(early[0].1.is_some(), "the Apply button is in frame 0");
    assert_eq!(early[0].1, early[2].1, "applied early, frame 0 is settled");
    let late = first_frames(false, "Apply");
    assert_eq!(late[0].0, 2, "frame 0 takes two passes: {late:?}");
    assert_eq!(late[0].1, late[2].1, "applied late, frame 0 is settled");
    for frames in [early, late] {
        let passes: Vec<usize> = frames[1..].iter().map(|f| f.0).collect();
        assert_eq!(passes, [1, 1]);
    }
}

// The sidebar and the sections.

/// As the example's window.
const WINDOW: egui::Vec2 = egui::vec2(1280.0, 900.0);

type Page = Harness<'static, GalleryState>;

/// The rect of the title on a section's card.
fn card<S>(h: &Harness<'_, S>, title: &str) -> egui::Rect {
    h.get_by_role_and_label(Role::Label, title).rect()
}

/// Where the preset bar ends, but for its padding.
fn bar_bottom<S>(h: &Harness<'_, S>) -> f32 {
    let selects = h.query_all_by_role(Role::ComboBox);
    let last = selects.filter(|s| s.accesskit_node().label().as_deref() == Some("Menu accent"));
    last.map(|s| s.rect().bottom()).fold(0.0, f32::max)
}

fn is_marked<S>(h: &Harness<'_, S>, title: &str) -> bool {
    let entry = h.get_by_role_and_label(Role::Button, title);
    entry.accesskit_node().aria_current() == Some(AriaCurrent::True)
}

/// The names of the entries, in their order: the buttons left of the page.
fn entries(h: &Page) -> Vec<String> {
    let page = card(h, "Component gallery").left();
    let top = card(h, "Actions").top();
    let entries = h.query_all_by_role(Role::Button);
    entries
        .filter(|b| b.rect().right() < page && b.rect().top() > top)
        .map(|b| b.accesskit_node().label().unwrap_or_default())
        .collect()
}

fn wheel<S>(h: &mut Harness<'_, S>, at: egui::Pos2, down: f32) {
    h.event(egui::Event::PointerMoved(at));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -down),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    h.run();
}

/// Every component module of the crate is named by an entry, and every entry
/// has its card.
#[test]
fn every_component_has_an_entry() {
    let h = stateful(GalleryState::default());
    let entries = entries(&h);
    let modules = include_str!("../src/components/mod.rs");
    // On every card, or no component to look at.
    let elsewhere = ["card", "icon_atom", "motion", "shared", "text"];
    for module in modules.lines().filter_map(|l| l.strip_prefix("pub mod ")) {
        let module = module.trim_end_matches(';');
        let name = module.replace('_', " ");
        let named = entries.iter().any(|e| e.to_lowercase().contains(&name));
        assert!(
            named || elsewhere.contains(&module),
            "{module} in {entries:?}"
        );
    }
    for entry in &entries {
        assert!(card(&h, entry).width() > 0.0, "{entry}");
    }
}

/// The sidebar goes down the left column of the page, then down the right one.
#[test]
fn the_page_runs_in_the_order_of_the_sidebar() {
    let h = stateful(GalleryState::default());
    let places: Vec<egui::Pos2> = entries(&h).iter().map(|e| card(&h, e).min).collect();
    assert!(places.len() > 10, "{places:?}");
    for pair in places.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        assert!(a.x < b.x || (a.x == b.x && a.y < b.y), "{a:?} {b:?}");
    }
}

/// A click brings the card to the top of the view, or as near as the page's
/// end allows, and marks its entry alone.
#[test]
fn a_click_on_an_entry_shows_its_section() {
    let mut h = harness(GalleryState::default(), WINDOW);
    let all = entries(&h);
    let (mut at_top, mut lower) = (Vec::new(), Vec::new());
    for title in &all {
        // The focus brings an entry below the edge of the sidebar into view.
        h.get_by_role_and_label(Role::Button, title).focus();
        h.run();
        h.get_by_role_and_label(Role::Button, title).click();
        h.run();
        let place = card(&h, title);
        assert!(
            h.ctx.content_rect().contains_rect(place),
            "{title} {place:?}"
        );
        for entry in &all {
            assert_eq!(is_marked(&h, entry), entry == title, "{entry} for {title}");
        }
        let before = place.top();
        wheel(&mut h, egui::pos2(1240.0, 800.0), 60.0);
        if card(&h, title).top() < before {
            at_top.push((title.clone(), before));
        } else {
            lower.push(title.clone());
        }
    }
    // The first, some in the middle, and some of the right column.
    for title in ["Button", "Alert", "Avatar", "Scroll Area"] {
        assert!(at_top.iter().any(|(t, _)| t == title), "{title}: {lower:?}");
    }
    let top = at_top[0].1;
    assert!(
        at_top.iter().all(|(_, y)| (y - top).abs() <= 1.0),
        "{at_top:?}"
    );
    let below = top - bar_bottom(&h);
    assert!((0.0..100.0).contains(&below), "{below}");
}

#[test]
fn enter_and_space_on_an_entry_show_its_section() {
    for key in [egui::Key::Enter, egui::Key::Space] {
        let mut h = harness(GalleryState::default(), WINDOW);
        let before = card(&h, "Alert").top();
        h.get_by_role_and_label(Role::Button, "Alert").focus();
        h.run();
        h.key_press(key);
        h.run();
        let after = card(&h, "Alert").top();
        assert!(is_marked(&h, "Alert"), "{key:?}");
        assert_eq!(common::focused_label(&h).as_deref(), Some("Alert"));
        // It is the first of its column, below the page's title.
        assert!(after < before - 40.0, "{key:?}: {before} {after}");
    }
}

/// Tab goes from the bar into the sidebar and from there into the page, and
/// back; an entry below the edge of a low window comes into view.
#[test]
fn tab_goes_through_the_sidebar_into_the_page() {
    let mut h = harness(GalleryState::default(), egui::vec2(1280.0, 640.0));
    let all = entries(&h);
    h.get_by_role_and_label(Role::Button, &all[0]).focus();
    h.run();
    for entry in &all[1..] {
        h.key_press(egui::Key::Tab);
        h.run();
        assert_eq!(common::focused_label(&h).as_ref(), Some(entry));
        let place = h.get_by_role_and_label(Role::Button, entry).rect();
        assert!(
            h.ctx.content_rect().contains_rect(place),
            "{entry} {place:?}"
        );
    }
    h.key_press(egui::Key::Tab);
    h.run();
    // The page's scroll area is itself a stop only without controls in it.
    assert_eq!(common::focused_label(&h).as_deref(), Some("Default"));
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::Tab);
    h.run();
    assert_eq!(common::focused_label(&h).as_ref(), all.last());
}

/// A long name is cut where a style's font is wide, and its entry stays in the
/// sidebar.
#[test]
fn every_entry_fits_in_the_sidebar() {
    for &style in shadcn_egui::StyleName::ALL {
        let preset = Preset::default().style(style);
        #[cfg(feature = "font-jetbrains-mono")]
        let preset = preset.font(shadcn_egui::preset::FontName::JetbrainsMono);
        let h = harness(GalleryState::new(preset, egui::Theme::Light), WINDOW);
        let page = card(&h, "Component gallery").left() - 32.0;
        for entry in entries(&h) {
            let place = h.get_by_role_and_label(Role::Button, &entry).rect();
            assert!(place.right() < page - 8.0, "{style:?} {entry}: {place:?}");
        }
    }
}

#[test]
fn a_narrow_window_has_no_sidebar_and_all_sections() {
    let all = entries(&harness(GalleryState::default(), WINDOW));
    // The harness leaves 8 points free on each side.
    for (width, shown) in [(784.0, true), (783.0, false), (360.0, false)] {
        let mut h = harness(GalleryState::default(), egui::vec2(width, 700.0));
        assert_eq!(h.query_by_label("Actions").is_some(), shown, "{width}");
        if shown {
            continue;
        }
        let last = |h: &Page| all.iter().map(|t| card(h, t).top()).fold(0.0, f32::max);
        assert!(last(&h) > 700.0);
        for _ in 0..20 {
            wheel(&mut h, egui::pos2(width - 10.0, 690.0), 1000.0);
        }
        assert!(last(&h) < 700.0, "{width}: {}", last(&h));
    }
}

#[test]
fn the_mark_goes_when_the_user_scrolls_away() {
    let mut h = harness(GalleryState::default(), WINDOW);
    h.get_by_role_and_label(Role::Button, "Alert").click();
    h.run();
    // The sidebar's own scrolling and a new look are no scrolling of the page.
    wheel(&mut h, egui::pos2(60.0, 800.0), 60.0);
    h.state_mut().mode = egui::Theme::Dark;
    h.run();
    assert!(is_marked(&h, "Alert"));
    wheel(&mut h, egui::pos2(1240.0, 800.0), 60.0);
    assert!(!is_marked(&h, "Alert"));
}

/// What a user does to scroll the page while it glides.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Input {
    /// The wheel, by this many points down.
    Wheel(f32),
    Touch,
    Bar,
    Key,
}

impl Input {
    fn events(self, h: &Page) -> Vec<egui::Event> {
        let on_page = egui::pos2(1240.0, 800.0);
        // Above the thumb, on the bar at the right edge.
        let bar = egui::pos2(h.ctx.content_rect().right() - 4.0, bar_bottom(h) + 80.0);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let touch = |phase| egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(0),
            phase,
            pos: on_page,
            force: None,
        };
        let key = |pressed| egui::Event::Key {
            key: egui::Key::PageDown,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        match self {
            Self::Wheel(down) => vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -down),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            }],
            Self::Touch => vec![touch(egui::TouchPhase::Start), touch(egui::TouchPhase::End)],
            Self::Bar => vec![
                egui::Event::PointerMoved(bar),
                button(bar, true),
                button(bar, false),
            ],
            Self::Key => vec![key(true), key(false)],
        }
    }
}

/// The step of a glide in which the user's input begins.
const STOP: usize = 3;

/// All motion on or off. With it on the longest glide takes 0.3 seconds.
fn set_motion(h: &mut Page, on: bool) {
    let time = egui::Style::default().animation_time;
    h.ctx.all_styles_mut(|s| {
        s.animation_time = if on { time } else { 0.0 };
        s.scroll_animation = egui::style::ScrollAnimation::default();
    });
}

/// A gallery with motion, 30 frames a second.
fn moving() -> Page {
    let mut h = Harness::builder()
        .with_size(WINDOW)
        .with_step_dt(1.0 / 30.0)
        .build_ui_state(page, GalleryState::default());
    set_motion(&mut h, true);
    h
}

/// The page glides from one section to another, and each of the inputs ends
/// the glide.
fn glides_unless_stopped(from: &str, to: &str, inputs: &[Input]) {
    let mut h = moving();
    let mut glide = |stop: Option<Input>| {
        // At once to the start.
        set_motion(&mut h, false);
        h.get_by_role_and_label(Role::Button, from).click();
        h.run_steps(3);
        assert!(is_marked(&h, from));
        set_motion(&mut h, true);
        h.get_by_role_and_label(Role::Button, to).click();
        let mut tops = vec![card(&h, to).top()];
        for step in 0..11 {
            if step == 1 {
                h.event(egui::Event::PointerMoved(egui::pos2(1240.0, 800.0)));
            }
            // One event a pass, as a user is slower than that.
            if let Some(input) = stop.filter(|_| step >= STOP) {
                if let Some(event) = input.events(&h).into_iter().nth(step - STOP) {
                    h.event(event);
                }
            }
            h.step();
            tops.push(card(&h, to).top());
        }
        (tops, is_marked(&h, to))
    };
    let (tops, marked) = glide(None);
    let end = tops[tops.len() - 1];
    let mut places = tops.clone();
    places.dedup();
    assert!(places.len() > 5, "{places:?}");
    let on = |p: &[f32]| (p[1] > p[0]) == (to == "Kbd");
    assert!(places.windows(2).all(on), "{places:?}");
    assert!(marked);
    for &input in inputs {
        let (stopped, marked) = glide(Some(input));
        assert!(!marked, "{to} {input:?}");
        let place = stopped[stopped.len() - 1];
        assert!((place - end).abs() > 20.0, "{to} {input:?}: {place}");
        // Only the user's own input moves the page on.
        let own = match input {
            Input::Wheel(down) => down.abs() + 1.0,
            Input::Bar => continue,
            _ => 1.0,
        };
        let moved = (place - stopped[STOP + 1]).abs();
        assert!(moved <= own, "{to} {input:?}: {moved} in {stopped:?}");
    }
}

/// With and against the direction of the glide.
const WHEEL: [Input; 2] = [Input::Wheel(-100.0), Input::Wheel(100.0)];

#[test]
fn the_wheel_ends_a_glide_down() {
    glides_unless_stopped("Kbd", "Spinner", &WHEEL);
}

#[test]
fn the_wheel_ends_a_glide_up() {
    glides_unless_stopped("Spinner", "Kbd", &WHEEL);
}

#[test]
fn a_touch_the_bar_a_key_and_a_small_wheel_step_end_a_glide() {
    let inputs = [
        Input::Wheel(3.0),
        Input::Wheel(-3.0),
        Input::Touch,
        Input::Bar,
        Input::Key,
    ];
    glides_unless_stopped("Kbd", "Spinner", &inputs);
}

/// A move of the focus ends the glide too: the page shows the control that has
/// the focus, not the section.
#[test]
fn a_move_of_the_focus_ends_the_glide() {
    for (tab, to) in [
        (Some(egui::Modifiers::NONE), "Default"),
        (Some(egui::Modifiers::SHIFT), "Tabs and Separator"),
        // Given by a program, or a screen reader.
        (None, "Open dialog"),
    ] {
        let mut h = moving();
        h.get_by_role_and_label(Role::Button, "Table").focus();
        h.run_steps(2);
        let start = card(&h, "Table").top();
        h.key_down(egui::Key::Enter);
        h.run_steps(STOP + 1);
        let on_the_way = card(&h, "Table").top();
        assert!(on_the_way < start, "{to}: Enter starts a glide");
        match tab {
            // In one event: with those of the modifiers the glide goes on.
            Some(modifiers) => h.event(egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }),
            None => h.get_by_role_and_label(Role::Button, to).focus(),
        }
        h.run_steps(11);
        h.key_up(egui::Key::Enter);
        h.step();
        assert_eq!(common::focused_label(&h).as_deref(), Some(to));
        assert!(!is_marked(&h, "Table"), "{to}");
        // The page has more than one "Default".
        let mut buttons = h.query_all_by_role(Role::Button);
        let place = buttons.find(|b| b.accesskit_node().is_focused());
        let place = place.expect("a button has the focus").rect();
        let view = h.ctx.content_rect().with_min_y(bar_bottom(&h));
        assert!(view.contains_rect(place), "{to}: {place:?}");
        let end = card(&h, "Table").top();
        assert!(end > WINDOW.y, "{to}: {start} {on_the_way} {end}");
    }
}

/// After a change of the window's size or of the preset the marked card is at
/// the top of the view, or no entry is marked.
#[test]
fn no_mark_on_a_card_that_a_new_layout_moved() {
    let shown = |h: &Page| card(h, "Alert").top() - bar_bottom(h).max(0.0);
    let mut at = harness(GalleryState::default(), WINDOW);
    at.get_by_role_and_label(Role::Button, "Alert").click();
    at.run();
    assert!(is_marked(&at, "Alert"));
    let top = shown(&at);
    let check = |h: &Page, what: &str| {
        let moved = (shown(h) - top).abs() > 8.0;
        assert!(!(is_marked(h, "Alert") && moved), "{what}: {}", shown(h));
    };
    at.set_size(egui::vec2(1000.0, 900.0));
    at.run();
    check(&at, "narrower");
    at.get_by_role_and_label(Role::Button, "Alert").click();
    at.run();
    assert!(is_marked(&at, "Alert"));
    at.state_mut().preset = Preset::default().style(shadcn_egui::StyleName::Vega);
    at.run();
    check(&at, "another style");
}

/// A bar that would take more than half of the window scrolls with the page,
/// beside the sidebar.
#[test]
fn a_high_preset_bar_scrolls_with_the_page() {
    for (size, stays) in [
        (WINDOW, true),
        (egui::vec2(800.0, 600.0), false),
        (egui::vec2(1280.0, 500.0), false),
    ] {
        let mut h = harness(GalleryState::default(), size);
        let bar = |h: &Page| h.get_by_role_and_label(Role::Button, "Apply").rect();
        let before = bar(&h);
        let heading = card(&h, "Actions");
        assert_eq!(heading.top() < 60.0, !stays, "{size:?}: {heading:?}");
        h.event(egui::Event::PointerMoved(
            size.to_pos2() - egui::vec2(30.0, 60.0),
        ));
        h.event(Input::Wheel(400.0).events(&h).remove(0));
        h.run_steps(10);
        assert_eq!(bar(&h) == before, stays, "{size:?}");
        assert_eq!(card(&h, "Actions"), heading, "{size:?}");
    }
}

fn apply<S>(h: &Harness<'_, S>) -> egui::Rect {
    h.get_by_role_and_label(Role::Button, "Apply").rect()
}

/// A window so low that the preset bar scrolls with the page.
const LOW: egui::Vec2 = egui::vec2(1280.0, 500.0);

/// In a window where the bar stands in the page, a new preset does not show it
/// on top, not for one frame, and does not take its focus.
#[test]
fn a_new_preset_leaves_the_bar_and_its_focus() {
    let mut h = harness(GalleryState::default(), LOW);
    // Right of the sidebar; each style has its own widths.
    let in_page = card(&h, "Component gallery").left();
    let mut last = (h.state().preset, apply(&h).left());
    let mut step = |h: &mut Page| {
        h.step();
        let now = (h.state().preset, apply(h).left());
        assert!(now.1 > in_page, "{now:?}");
        assert!(now.0 != last.0 || now.1 == last.1, "{last:?} {now:?}");
        last = now;
    };
    // One event a frame, so that no frame goes unseen.
    let mut press = |h: &mut Page, key: egui::Key| {
        h.key_down(key);
        step(h);
        h.key_up(key);
        for _ in 0..3 {
            step(h);
        }
        assert_eq!(h.output().platform_output.num_completed_passes, 1);
    };
    h.get_by_role_and_label(Role::ComboBox, "Style").focus();
    h.run();
    // With the keys: opens the list, goes to the next style and takes it.
    for round in 0..2 {
        let before = h.state().preset;
        for key in [egui::Key::Enter, egui::Key::ArrowDown, egui::Key::Enter] {
            press(&mut h, key);
        }
        assert_ne!(h.state().preset, before, "{round}");
        assert_eq!(common::focused_label(&h).as_deref(), Some("Style"));
    }
    h.key_press(egui::Key::Tab);
    h.run();
    assert_eq!(common::focused_label(&h).as_deref(), Some("Base colour"));

    // A code, by Enter and by the button.
    let code = |style| Preset::default().style(style).to_code().unwrap();
    h.state_mut().code = code(shadcn_egui::StyleName::Lyra);
    h.get_by_role_and_label(Role::TextInput, "Preset code")
        .focus();
    h.run();
    press(&mut h, egui::Key::Enter);
    assert_eq!(h.state().preset.style, shadcn_egui::StyleName::Lyra);
    h.state_mut().code = code(shadcn_egui::StyleName::Vega);
    h.get_by_role_and_label(Role::Button, "Apply").focus();
    h.run();
    press(&mut h, egui::Key::Space);
    assert_eq!(h.state().preset.style, shadcn_egui::StyleName::Vega);
    assert_eq!(common::focused_label(&h).as_deref(), Some("Apply"));
}

/// The first layout in a new style can be some points off, as rows learn their
/// height. The settled one tells the place of the bar, which changes once.
#[test]
fn the_settled_height_tells_the_place_of_the_bar() {
    use shadcn_egui::StyleName::{Nova, Sera, Vega};
    // The heights at this width: 512 in Nova and Sera; in Vega 564 at first,
    // then 580.
    for (room, style, on_top) in [(520.0, Sera, true), (572.0, Vega, false)] {
        let size = egui::vec2(784.0, 2.0 * room + 16.0);
        let preset = Preset::default().style(Nova);
        let mut h = harness(GalleryState::new(preset, egui::Theme::Light), size);
        let in_page = card(&h, "Component gallery").left();
        assert!(apply(&h).left() < in_page, "{style:?}");
        h.state_mut().preset = preset.style(style);
        let mut places = Vec::new();
        for _ in 0..5 {
            h.step();
            places.push(apply(&h).left() < in_page);
        }
        assert_eq!(places.last(), Some(&on_top), "{style:?}");
        places.dedup();
        assert!(
            places.len() <= 1 + usize::from(!on_top),
            "{style:?}: {places:?}"
        );
    }
}

/// The bar goes from the top of the window into the page and back with its
/// focus and its open list, and the sidebar and the page keep theirs. The
/// change shows in its first frame, and costs no pass after it.
#[test]
fn the_focus_stays_when_the_bar_changes_its_place() {
    let mut h = harness(GalleryState::default(), WINDOW);
    let on_top = apply(&h);
    // The first two: the same place, but another count of selects in a row of
    // a bar on top.
    let narrow = [1080.0, 1090.0].map(|w| egui::vec2(w, 500.0));
    let all = [narrow[0], narrow[1], LOW, WINDOW];
    for (role, name, sizes) in [
        (Role::TextInput, "Preset code", &all[..]),
        (Role::Button, "Apply", &all[2..]),
        (Role::ComboBox, "Style", &all[..]),
        (Role::ComboBox, "Menu accent", &all[2..]),
        (Role::Button, "Kbd", &all[2..]),
        (Role::Button, "Open dialog", &all[2..]),
    ] {
        h.get_by_role_and_label(role, name).focus();
        h.run();
        for &size in sizes {
            h.set_size(size);
            h.step();
            let place = apply(&h);
            assert_eq!(place.left() == on_top.left(), size == WINDOW, "{size:?}");
            h.step();
            assert_eq!(apply(&h).left(), place.left(), "{size:?}");
            let passes = h.output().platform_output.num_completed_passes;
            assert_eq!(passes, 1, "{size:?}");
            let focused = common::focused_label(&h);
            assert_eq!(focused.as_deref(), Some(name), "{size:?}");
        }
    }
    h.get_by_role_and_label(Role::ComboBox, "Style").click();
    h.run();
    for size in [LOW, WINDOW] {
        h.set_size(size);
        h.run();
        h.get_by_role_and_label(Role::ListBoxOption, "vega");
    }
}

/// The line of an error counts as a part of the bar while it shows.
#[test]
fn the_line_of_an_error_counts_for_the_place_of_the_bar() {
    let mut h = harness(GalleryState::default(), WINDOW);
    let on_top = apply(&h).left();
    // Room for the bar on top, but not for one line more. The harness leaves 8
    // points free on each side, and the sidebar has 16 above its first line.
    let bar = card(&h, "Actions").top() - 16.0 - 8.0;
    h.set_size(egui::vec2(1280.0, 2.0 * bar + 16.0 + 10.0));
    h.run();
    assert_eq!(apply(&h).left(), on_top);
    let good = h.state().code.clone();
    let codes = [("x-1", false), (&good, true)];
    for (code, stays) in codes.into_iter().chain(codes) {
        h.state_mut().code = code.into();
        h.get_by_role_and_label(Role::Button, "Apply").click();
        h.step();
        for _ in 0..4 {
            let error = h.query_by_label_contains("Not a preset code").is_some();
            // The click takes a frame to arrive.
            if error != stays {
                assert_eq!(apply(&h).left() == on_top, stays, "{code}");
            }
            h.step();
        }
        assert_eq!(apply(&h).left() == on_top, stays, "{code}");
    }
}

/// One column in the order of the sidebar where two have no room, and no card
/// is cut.
#[test]
fn the_cards_stand_in_one_column_in_a_narrow_page() {
    let all = entries(&harness(GalleryState::default(), WINDOW));
    for (width, columns) in [(360.0, 1), (800.0, 1), (1000.0, 1), (1280.0, 2)] {
        let h = harness(GalleryState::default(), egui::vec2(width, 900.0));
        let places: Vec<egui::Pos2> = all.iter().map(|t| card(&h, t).min).collect();
        let mut lefts: Vec<f32> = places.iter().map(|p| p.x).collect();
        lefts.dedup();
        assert_eq!(lefts.len(), columns, "{width}: {lefts:?}");
        if columns == 1 {
            assert!(places.windows(2).all(|p| p[0].y < p[1].y), "{width}");
        }
        if width >= 800.0 {
            // The widest demos: the group of avatars and the choice card.
            for part in ["+3", "Focus is shared across devices."] {
                let right = h.get_by_label(part).rect().right();
                assert!(
                    right <= width - 8.0 - 32.0 - 16.0,
                    "{width} {part}: {right}"
                );
            }
        }
    }
}

#[test]
fn the_mode_tabs_fit_a_narrow_window() {
    let h = harness(GalleryState::default(), egui::vec2(360.0, 900.0));
    let tab = h.get_by_role_and_label(Role::Tab, "Dark").rect();
    assert!(tab.right() <= 360.0 - 8.0 - 32.0, "{tab:?}");
}

/// Sections of the app stand under a heading of their own, or go on under the
/// last one if that has the same name.
#[test]
fn added_sections_have_a_heading() {
    for (heading, count) in [("My parts", 1), ("Data", 1)] {
        let h = Harness::builder().with_size(FULL).build_ui_state(
            move |ui, state| {
                let mine = GallerySection::new("Mine", "Of the app.", |ui| {
                    ui.add(egui::Label::new("content"));
                });
                gallery_ui_with(ui, state, heading, [mine]);
            },
            GalleryState::default(),
        );
        let found: Vec<_> = h.query_all_by_label(heading).map(|n| n.rect()).collect();
        assert_eq!(found.len(), count, "{heading}: {found:?}");
        let entry = h.get_by_role_and_label(Role::Button, "Mine").rect();
        assert!(found[0].top() < entry.top());
        if heading != "Data" {
            let table = h.get_by_role_and_label(Role::Button, "Table").rect();
            assert!(found[0].top() > table.bottom());
        }
    }
}

#[cfg(debug_assertions)]
#[test]
#[should_panic = "two sections have the title \"Table\""]
fn a_title_the_gallery_has_is_refused() {
    let _ = Harness::builder().with_size(WINDOW).build_ui_state(
        |ui, state| {
            let mine = GallerySection::new("Table", "Of the app.", |_| {});
            gallery_ui_with(ui, state, "Mine", [mine]);
        },
        GalleryState::default(),
    );
}

/// An app's section is the last card, over both columns, and the last entry;
/// `scroll_here` shows it.
#[test]
fn an_added_section_is_the_last_one() {
    for width in [1280.0, 800.0, 360.0] {
        let state = (GalleryState::default(), false);
        let mut h = Harness::builder()
            .with_size(egui::vec2(width, 900.0))
            .build_ui_state(
                |ui, (state, show): &mut (GalleryState, bool)| {
                    let mine = GallerySection::new("Mine", "Of the app.", |ui| {
                        ui.add(egui::Label::new("content"));
                        let (_, r) = ui.allocate_space(egui::vec2(ui.available_width(), 700.0));
                        ui.interact(r, egui::Id::unique("mine"), egui::Sense::click())
                            .widget_info(|| egui::WidgetInfo::labeled(Role::Image, true, "room"));
                    });
                    let mine = mine.scroll_here(std::mem::take(show));
                    gallery_ui_with(ui, state, "App", [mine]);
                },
                state,
            );
        h.ctx.all_styles_mut(|s| s.animation_time = 0.0);
        h.run();
        let mine = card(&h, "Mine");
        assert!(mine.top() > 900.0, "{width}: {mine:?}");
        assert!(mine.top() > card(&h, "Table").top());
        assert!(mine.top() > card(&h, "Item").top());
        h.state_mut().1 = true;
        h.run();
        let below = card(&h, "Mine").top() - bar_bottom(&h);
        assert!((0.0..100.0).contains(&below), "{width}: {below}");
        let room = h.get_by_role_and_label(Role::Image, "room").rect();
        assert!(room.right() <= width - 32.0, "{width}: {room:?}");
        let table = card(&h, "Table").left();
        assert!(room.left() < table || width < 1000.0, "{width}: {room:?}");
        if width > 768.0 {
            assert!(is_marked(&h, "Mine"));
            // The sidebar scrolls to an entry below its edge.
            let entry = h.get_by_role_and_label(Role::Button, "Mine").rect();
            assert!(h.ctx.content_rect().contains_rect(entry), "{entry:?}");
        }
    }
}

/// What a card holds stays off its edge in a narrow window. A scroll area cuts
/// its own content.
#[test]
fn no_demo_is_cut_in_a_narrow_window() {
    for width in [360.0, 390.0, 430.0] {
        let h = harness(GalleryState::default(), egui::vec2(width, 9000.0));
        // The margins of the harness and the page. The card's padding is 16
        // points, of which a focus ring takes some.
        let edge = width - 8.0 - 32.0;
        for shape in &h.output().shapes {
            let rect = shape.shape.visual_bounding_rect();
            let in_a_card = shape.clip_rect.left() == 40.0 && shape.clip_rect.right() == edge;
            if in_a_card && rect.is_positive() {
                assert!(rect.right() <= edge - 12.0, "{width}: {rect:?}");
            }
        }
        // The one that scrolls sideways fits, too.
        let works = h.get_by_label_contains("Ornella Binni").rect();
        assert!(works.left() < edge, "{width}: {works:?}");
    }
}

/// The cards stand in two columns, then in one: a control in one of them keeps
/// the focus.
#[test]
fn the_focus_stays_when_the_cards_change_their_column() {
    let mut h = harness(GalleryState::default(), WINDOW);
    for (role, name) in [
        (Role::Button, "Secondary"),
        (Role::Slider, "Progress"),
        (Role::Button, "Open dialog"),
    ] {
        let named = h
            .query_all_by_role(role)
            .find(|n| n.accesskit_node().label().as_deref() == Some(name));
        named.expect("a control").focus();
        h.run();
        for size in [egui::vec2(1000.0, 900.0), WINDOW] {
            h.set_size(size);
            h.run();
            let focused = common::focused_label(&h);
            assert_eq!(focused.as_deref(), Some(name), "{size:?}");
        }
    }
}

/// egui paints a warning over two widgets with one id in a debug build. The
/// cards stand in two columns or in one.
#[test]
fn a_new_style_gives_no_id_twice() {
    use shadcn_egui::StyleName;
    for size in [WINDOW, egui::vec2(800.0, 900.0)] {
        let mut h = harness(GalleryState::default(), size);
        for style in [StyleName::Vega, StyleName::Lyra, StyleName::Nova] {
            h.state_mut().preset.style = style;
            for step in 0..3 {
                h.step();
                for shape in &h.output().shapes {
                    if let egui::Shape::Text(text) = &shape.shape {
                        let text = text.galley.text();
                        assert!(!text.contains("use of widget ID"), "{style:?} {step}");
                    }
                }
            }
        }
    }
}
