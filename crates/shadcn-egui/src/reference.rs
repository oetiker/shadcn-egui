//! Reference screens built entirely from the shadcn_egui theme, layout
//! helpers and components: a settings form with tabs ([`settings_ui`], the
//! `settings` example) and a gallery of every component under a live preset
//! picker ([`gallery_ui`], the `gallery` example). The snapshot tests render
//! both.

use crate::components::alert::{alert_action, Alert, AlertVariant};
use crate::components::avatar::{avatar_group_count, Avatar, AvatarBadge, AvatarGroup, AvatarSize};
use crate::components::badge::{badge, Badge, BadgeVariant};
use crate::components::button::{Button, ButtonSize, ButtonVariant};
use crate::components::card::{card_description, card_title, Card};
use crate::components::checkbox::{checkbox, Checkbox};
use crate::components::dialog::{self, Dialog};
use crate::components::field::{field_label, Field, FieldGroup, FieldLabel};
use crate::components::icon::{Glyph, IconView};
use crate::components::input::Input;
use crate::components::item::{Item, ItemGroup, ItemSize, ItemVariant};
use crate::components::kbd::{kbd, Kbd, KbdGroup};
use crate::components::label::label;
use crate::components::popover::{popover_header, Popover};
use crate::components::progress::Progress;
use crate::components::scroll_area::{self, ScrollArea};
use crate::components::select::Select;
use crate::components::separator::{separator, Separator};
use crate::components::shared::scroll_animation;
use crate::components::slider::Slider;
use crate::components::spinner::Spinner;
use crate::components::switch::toggle;
use crate::components::table::{Column, SortState, Table, TableColumnsMenu, TableHead, TableView};
use crate::components::tabs::Tabs;
use crate::components::text::TextLook;
use crate::components::textarea::Textarea;
use crate::components::tooltip::tooltip;
use crate::preset::{
    BaseColor, FontHeading, FontName, IconLibrary, MenuAccent, MenuColor, Preset, RadiusChoice,
    StyleName, ThemeColor,
};
use crate::style::{pick_len, State};
use crate::{layout, Theme};

pub struct SettingsState {
    pub tab: usize,
    pub name: String,
    pub email: String,
    pub password: String,
    pub role: usize,
    pub marketing_emails: bool,
    pub security_emails: bool,
    pub weekly_digest: bool,
    /// Volume slider on the components tab, 0..=100.
    pub slider: f32,
    /// Region select on the components tab; an index past the options shows its placeholder.
    pub region: usize,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            tab: 0,
            name: String::new(),
            email: String::new(),
            password: String::new(),
            role: 0,
            marketing_emails: false,
            security_emails: false,
            weekly_digest: false,
            slider: 50.0,
            region: usize::MAX,
        }
    }
}

/// Render the settings screen into the given root `Ui`. `Theme::apply` must
/// have been called on the context (once, when it was created). The caller
/// owns the root `Ui` (e.g. from eframe's `App::ui`); this fills it with a
/// `CentralPanel`.
pub fn settings_ui(ui: &mut egui::Ui, state: &mut SettingsState) {
    let t = Theme::current(ui.ctx());
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(t.palette().background)
                .inner_margin(egui::Margin::same(32)),
        )
        .show(ui, |ui| {
            layout::vstack(ui, 24.0, |ui| {
                card_title(ui, "Settings");
                card_description(ui, "Manage your account settings and preferences.");
                // The gap between the tab list and its content comes from the style.
                layout::vstack(ui, Tabs::content_gap(ui), |ui| {
                    ui.add(Tabs::new(
                        &mut state.tab,
                        &["Account", "Notifications", "Components"],
                    ));
                    match state.tab {
                        0 => account_tab(ui, state),
                        1 => notifications_tab(ui, state),
                        _ => components_tab(ui, state),
                    }
                });
            });
        });
}

/// A labelled control: a vertical [`Field`], its label over the control,
/// naming it for screen readers.
fn field<R>(ui: &mut egui::Ui, name: &str, control: impl FnOnce(&mut egui::Ui) -> R) {
    Field::new().label(name).show(ui, control);
}

/// A label on the left, its control on the right: a horizontal [`Field`],
/// the label naming the control for screen readers.
fn setting_row<R>(ui: &mut egui::Ui, name: &str, control: impl FnOnce(&mut egui::Ui) -> R) {
    Field::new().horizontal().label(name).show(ui, control);
}

fn account_tab(ui: &mut egui::Ui, state: &mut SettingsState) {
    Card::new().show(ui, |ui| {
        layout::vstack(ui, 16.0, |ui| {
            card_title(ui, "Account");
            card_description(ui, "Update your account details.");
            separator(ui);
            field(ui, "Name", |ui| {
                ui.add(
                    Input::new(&mut state.name)
                        .hint("Your name")
                        .max_width(f32::INFINITY),
                )
            });
            field(ui, "Email", |ui| {
                ui.add(
                    Input::new(&mut state.email)
                        .hint("you@example.com")
                        .max_width(f32::INFINITY),
                )
            });
            field(ui, "Password", |ui| {
                ui.add(
                    Input::new(&mut state.password)
                        .hint("••••••••")
                        .password(true)
                        .max_width(f32::INFINITY),
                )
            });
            field(ui, "Role", |ui| {
                ui.add(Select::new(
                    "role",
                    &mut state.role,
                    &["Member", "Admin", "Owner"],
                ))
            });
            separator(ui);
            layout::space_between(
                ui,
                |_ui| {},
                |ui| {
                    let _ = ui.add(Button::new("Cancel").variant(ButtonVariant::Outline));
                    let _ = ui.add(Button::new("Save").variant(ButtonVariant::Default));
                },
            );
        });
    });
}

fn notifications_tab(ui: &mut egui::Ui, state: &mut SettingsState) {
    Card::new().show(ui, |ui| {
        layout::vstack(ui, 16.0, |ui| {
            card_title(ui, "Notifications");
            card_description(ui, "Choose what you want to be notified about.");
            separator(ui);
            setting_row(ui, "Marketing emails", |ui| {
                toggle(ui, &mut state.marketing_emails)
            });
            setting_row(ui, "Security emails", |ui| {
                toggle(ui, &mut state.security_emails)
            });
            setting_row(ui, "Weekly digest", |ui| {
                checkbox(ui, &mut state.weekly_digest)
            });
            separator(ui);
            label(ui, "Channel status");
            layout::wrap_row(ui, 8.0, |ui| {
                badge(ui, "Active", BadgeVariant::Default);
                badge(ui, "Beta", BadgeVariant::Secondary);
                badge(ui, "Deprecated", BadgeVariant::Destructive);
                badge(ui, "Optional", BadgeVariant::Outline);
            });
        });
    });
}

fn components_tab(ui: &mut egui::Ui, state: &mut SettingsState) {
    Card::new().show(ui, |ui| {
        layout::vstack(ui, 16.0, |ui| {
            card_title(ui, "Components");
            card_description(ui, "Buttons, badges, a slider and a select.");
            separator(ui);
            label(ui, "Button variants");
            layout::wrap_row(ui, 8.0, |ui| {
                let _ = ui.add(Button::new("Default").variant(ButtonVariant::Default));
                let _ = ui.add(Button::new("Secondary").variant(ButtonVariant::Secondary));
                let _ = ui.add(Button::new("Destructive").variant(ButtonVariant::Destructive));
                let _ = ui.add(Button::new("Outline").variant(ButtonVariant::Outline));
                let _ = ui.add(Button::new("Ghost").variant(ButtonVariant::Ghost));
                let _ = ui.add(Button::new("Link").variant(ButtonVariant::Link));
            });
            label(ui, "Button sizes");
            layout::row(ui, 8.0, |ui| {
                let _ = ui.add(
                    Button::new("Small")
                        .variant(ButtonVariant::Secondary)
                        .size(ButtonSize::Sm),
                );
                let _ = ui.add(
                    Button::new("Default")
                        .variant(ButtonVariant::Secondary)
                        .size(ButtonSize::Default),
                );
                let _ = ui.add(
                    Button::new("Large")
                        .variant(ButtonVariant::Secondary)
                        .size(ButtonSize::Lg),
                );
            });
            separator(ui);
            label(ui, "Badges");
            layout::wrap_row(ui, 8.0, |ui| {
                badge(ui, "Default", BadgeVariant::Default);
                badge(ui, "Secondary", BadgeVariant::Secondary);
                badge(ui, "Destructive", BadgeVariant::Destructive);
                badge(ui, "Outline", BadgeVariant::Outline);
            });
            separator(ui);
            // field-slider: a slider is named by the field's title.
            Field::new().title("Volume").show(ui, |ui| {
                ui.add(Slider::new(&mut state.slider, 0.0..=100.0).label("Volume"))
            });
            field(ui, "Region", |ui| {
                ui.add(
                    Select::new("region", &mut state.region, &["Europe", "Americas", "Asia"])
                        .placeholder("Select a region"),
                )
            });
        });
    });
}

/// State of [`gallery_ui`]: the preset and mode the pickers show, the preset
/// code field, and the demo widgets' values.
pub struct GalleryState {
    pub preset: Preset,
    /// Light or dark; the gallery passes it to `ctx.set_theme`.
    pub mode: egui::Theme,
    /// The preset code field; the pickers rewrite it when they change.
    pub code: String,
    /// The last Apply's error, shown under the code field.
    code_error: Option<String>,
    /// What the context shows; `None` until the first pass applies it.
    applied: Option<(Preset, egui::Theme)>,
    tab: usize,
    name: String,
    email: String,
    message: String,
    message_invalid: String,
    checked: bool,
    switch_on: bool,
    volume: f32,
    region: usize,
    dialog_open: bool,
    /// When the progress demo first showed: it moves from 13 to 66
    /// half a second later.
    progress_shown: Option<f64>,
    /// The controlled progress demo's value, 0..=100.
    progress: f32,
    /// The section last chosen, until the user scrolls away from it.
    chosen: Option<Chosen>,
    /// What tells where the preset bar stands in a window with a sidebar.
    bar: Option<Bar>,
}

/// The height the preset bar has, or would have, on top of the window.
#[derive(Clone, Copy)]
struct Bar {
    look: BarLook,
    /// Without the line of an error.
    height: f32,
    /// Two passes gave this height. Some rows learn theirs from the pass
    /// before.
    settled: bool,
}

/// What the height of the preset bar on top follows from.
#[derive(Clone, Copy, PartialEq)]
struct BarLook {
    parts_per_row: usize,
    preset: Preset,
    /// Of a line of text: a new font arrives a pass late.
    line: f32,
}

/// The section last chosen in the sidebar, or with
/// [`GallerySection::scroll_here`]. The page glides to it, until it is there
/// or the user scrolls.
struct Chosen {
    title: String,
    /// The sidebar has shown the entry since the choice.
    entry_shown: bool,
    /// What had the focus at the choice.
    focus: Option<egui::Id>,
    /// The page's scroll area; `None` in the pass of the choice.
    page: Option<egui::Id>,
    /// While the page glides: the input times of the start and the end, and
    /// the offset it goes to in this pass.
    glide: Option<((f64, f64), f32)>,
    /// Once the page is there: how far below the top of the view the card
    /// begins, and the size of the view.
    arrived: Option<(f32, egui::Vec2)>,
}

/// How near the page comes to a place: it rounds its own to pixels.
const NEAR: f32 = 1.0;

impl Chosen {
    fn new(ctx: &egui::Context, title: &str) -> Self {
        Self {
            title: title.to_owned(),
            entry_shown: false,
            focus: ctx.memory(|m| m.focused()),
            page: None,
            glide: None,
            arrived: None,
        }
    }

    /// The offset the page goes to in this pass, on its way from `shown` to
    /// `wanted`. egui's own animation goes on when the user scrolls something
    /// in the page, and nothing but another target ends it; so this is its
    /// formula, step by step.
    fn step(&mut self, ui: &egui::Ui, shown: f32, wanted: f32) -> f32 {
        let animation = scroll_animation(ui);
        let (now, dt) = ui.input(|i| (i.time, i.stable_dt.min(0.1)));
        let (span, at) = self.glide.get_or_insert_with(|| {
            let duration = (wanted - shown).abs() / animation.points_per_second;
            let duration = duration.clamp(animation.duration.min, animation.duration.max);
            ((now, now + f64::from(duration)), shown)
        });
        *at = if now >= span.1 {
            wanted
        } else {
            let ease = egui::emath::ease_in_ease_out;
            let share = egui::emath::interpolation_factor(*span, now, dt, ease);
            egui::lerp(*at..=wanted, share)
        };
        *at
    }

    /// Whether something else took the focus since the choice. The page shows
    /// that then.
    fn focus_moved(&self, ctx: &egui::Context) -> bool {
        let focus = ctx.memory(|m| m.focused());
        focus.is_some() && focus != self.focus
    }

    /// Takes where the card and the page are after a pass. `false` once the
    /// card is no longer where the page brought it: the user scrolled, or the
    /// window or the preset changed.
    fn follow(&mut self, page: egui::Id, card: f32, left: f32, view: egui::Vec2) -> bool {
        self.page = Some(page);
        if let Some((place, size)) = self.arrived {
            return (place - card).abs() < NEAR && size == view;
        }
        if left.abs() < NEAR {
            self.arrived = Some((card, view));
        }
        true
    }
}

/// Whether the user scrolls the page, or something in it, in this pass.
fn user_scrolls(ui: &egui::Ui, page: egui::Id, view: egui::Rect) -> bool {
    use egui::{Event, Key, TouchPhase};
    // Space and Enter press the button that has the focus.
    const KEYS: [Key; 6] = [
        Key::ArrowUp,
        Key::ArrowDown,
        Key::PageUp,
        Key::PageDown,
        Key::Home,
        Key::End,
    ];
    let ctx = ui.ctx();
    let over = ui.rect_contains_pointer(view);
    let typing = ctx.text_edit_focused();
    let scrolls = |event: &Event| match event {
        Event::MouseWheel { delta, .. } => over && *delta != egui::Vec2::ZERO,
        Event::Touch { phase, pos, .. } => {
            matches!(phase, TouchPhase::Start | TouchPhase::Move) && view.contains(*pos)
        }
        Event::Key { key, pressed, .. } => *pressed && !typing && KEYS.contains(key),
        _ => false,
    };
    scroll_area::bar_held(ctx, page) || ui.input(|i| i.events.iter().any(scrolls))
}

impl GalleryState {
    /// Pickers set to `preset` in `mode`; the first [`gallery_ui`] pass applies it.
    pub fn new(preset: Preset, mode: egui::Theme) -> Self {
        Self {
            preset,
            mode,
            code: preset.to_code().unwrap_or_default(),
            code_error: None,
            applied: None,
            tab: 0,
            name: String::new(),
            email: "ada@example".into(),
            message: String::new(),
            message_invalid: String::new(),
            checked: true,
            switch_on: true,
            volume: 50.0,
            region: usize::MAX,
            dialog_open: false,
            progress_shown: None,
            progress: 50.0,
            chosen: None,
            bar: None,
        }
    }

    /// Apply the preset when it changed since the last apply, never every
    /// frame (each apply rebuilds the theme), and switch the context's mode
    /// when the mode changed.
    fn apply_if_changed(&mut self, ctx: &egui::Context) {
        let last = self.applied;
        if last.map(|(p, _)| p) != Some(self.preset) {
            self.preset.apply(ctx);
        }
        if last.map(|(_, m)| m) != Some(self.mode) {
            ctx.set_theme(self.mode);
        }
        self.applied = Some((self.preset, self.mode));
    }

    /// Decode the code field into the pickers, or keep everything and show
    /// why it is not a code.
    fn apply_code(&mut self) {
        match Preset::from_code(self.code.trim()) {
            Ok(p) => {
                self.preset = p;
                self.code_error = None;
            }
            Err(e) => self.code_error = Some(format!("Not a preset code: {e}")),
        }
    }
}

impl Default for GalleryState {
    /// ui.shadcn.com's default preset, light.
    fn default() -> Self {
        Self::new(Preset::default(), egui::Theme::Light)
    }
}

/// Render the gallery into the given root `Ui`: a preset bar on top (a
/// preset code field and one select per preset part, and the mode) and every
/// component below it in a scroll area, in two columns where they have room.
/// From 768 points of width on, a sidebar at the left lists the sections, and
/// an entry scrolls the page to its card. The preset bar scrolls with the page
/// in a narrower window, and where it would take more than half of the height.
///
/// The gallery applies `state.preset` and `state.mode` itself, on its first
/// pass and whenever a picker changed them. Applied in the first pass, the
/// preset's fonts arrive a pass late and the first frame shows the layout
/// unsettled; an app applies both before the first pass too, as the `gallery`
/// example does. Fonts and icon libraries whose feature is off are not
/// offered.
///
/// Two galleries in one window each need a `Ui::push_id` of their own around
/// them, or their widgets share ids.
///
/// [`gallery_ui_with`] adds sections of the app's own.
pub fn gallery_ui(ui: &mut egui::Ui, state: &mut GalleryState) {
    gallery_ui_with(ui, state, "", []);
}

/// A section an app adds to the gallery with [`gallery_ui_with`].
#[must_use = "Pass it to `gallery_ui_with`"]
pub struct GallerySection<'a> {
    title: &'a str,
    about: &'a str,
    scroll_here: bool,
    content: Box<dyn FnOnce(&mut egui::Ui) + 'a>,
}

impl<'a> GallerySection<'a> {
    /// A section with this title, which is also its entry in the sidebar, the
    /// line below the title, and the card's content. The content is laid out
    /// in every pass, also while it is scrolled out of view.
    pub fn new(title: &'a str, about: &'a str, content: impl FnOnce(&mut egui::Ui) + 'a) -> Self {
        Self {
            title,
            about,
            scroll_here: false,
            content: Box::new(content),
        }
    }

    /// Scrolls the page to this section, as its entry in the sidebar does:
    /// `true` in one pass is enough.
    #[inline]
    pub fn scroll_here(mut self, yes: bool) -> Self {
        self.scroll_here = yes;
        self
    }
}

/// [`gallery_ui`] with sections of the app's own at the end: each a card over
/// the full width below the components, and an entry at the end of the
/// sidebar, below `heading`. With the gallery's last heading, `"Data"`, they
/// go on under that one. Their titles differ from each other and from the
/// gallery's own.
///
/// ```
/// use shadcn_egui::reference::{gallery_ui_with, GallerySection, GalleryState};
///
/// fn ui(ui: &mut egui::Ui, state: &mut GalleryState, clicks: &mut u32) {
///     let counter = GallerySection::new("Counter", "Counts clicks.", |ui| {
///         if ui.button(format!("{clicks}")).clicked() {
///             *clicks += 1;
///         }
///     });
///     gallery_ui_with(ui, state, "My parts", [counter]);
/// }
/// ```
pub fn gallery_ui_with<'a>(
    ui: &mut egui::Ui,
    state: &mut GalleryState,
    heading: &str,
    extra: impl IntoIterator<Item = GallerySection<'a>>,
) {
    let extra: Vec<_> = extra.into_iter().collect();
    #[cfg(debug_assertions)]
    check_titles(&extra);
    // Apply before anything reads the theme.
    state.apply_if_changed(ui.ctx());
    let wide = ui.available_width() >= SIDEBAR_FROM;
    // In a narrow or low window it would leave the page no room.
    let bar_on_top = wide && preset_bar_on_top(ui, state);
    let gallery = ui.scope_id();
    if bar_on_top {
        let fill = Theme::current(ui.ctx()).palette().background;
        egui::Panel::top("gallery_preset_bar")
            .frame(egui::Frame::new().fill(fill))
            .show(ui, |ui| {
                own_ids(ui, gallery.with("bar"), |ui| preset_bar(ui, state));
            });
    }
    if let Some(s) = extra.iter().find(|s| s.scroll_here) {
        state.chosen = Some(Chosen::new(ui.ctx(), s.title));
    }
    if wide {
        sidebar(ui, state, heading, &extra);
    }
    let t = Theme::current(ui.ctx());
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(t.palette().background))
        .show(ui, |ui| {
            let view = ui.available_rect_before_wrap();
            let glides = state.chosen.as_ref().filter(|c| c.arrived.is_none());
            if let Some(page) = glides.and_then(|c| c.page) {
                if user_scrolls(ui, page, view) {
                    state.chosen = None;
                    // The step of the last pass still shows.
                    ui.ctx().request_repaint();
                }
            }
            let page = ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                let (start, spacing) = (ui.min_rect().top(), ui.spacing().item_spacing.y);
                if !bar_on_top {
                    own_ids(ui, gallery.with("bar"), |ui| preset_bar(ui, state));
                }
                let top = egui::Frame::new()
                    .inner_margin(egui::Margin::same(32))
                    .show(ui, |ui| {
                        own_ids(ui, gallery.with("page"), |ui| {
                            gallery_components(ui, state, extra)
                        })
                    })
                    .inner?;
                // Where egui scrolls to for `Align::TOP`.
                let card = top - start - spacing;
                let end = (ui.min_rect().height() - view.height()).max(0.0);
                let wanted = card.clamp(0.0, end);
                let chosen = state.chosen.as_mut()?;
                if chosen.arrived.is_none() {
                    if chosen.focus_moved(ui.ctx()) {
                        // The sidebar has drawn the mark already.
                        ui.ctx().request_repaint();
                        return None;
                    }
                    let to = chosen.step(ui, view.top() - start, wanted);
                    let top = egui::pos2(ui.min_rect().left(), start + to + spacing);
                    ui.scroll_to_rect_animation(
                        egui::Rect::from_min_size(top, egui::Vec2::ZERO),
                        Some(egui::Align::TOP),
                        egui::style::ScrollAnimation::none(),
                    );
                    ui.ctx().request_repaint();
                }
                Some((card, wanted))
            });
            let offset = page.state.clamped_offset().y;
            let view = page.inner_rect.size();
            // A section that is gone leaves the choice with it.
            let followed =
                page.inner
                    .zip(state.chosen.as_mut())
                    .is_some_and(|((card, wanted), chosen)| {
                        chosen.follow(page.id, card - offset, wanted - offset, view)
                    });
            if !followed {
                state.chosen = None;
            }
        });
}

/// An entry of the sidebar finds its card by the title.
#[cfg(debug_assertions)]
fn check_titles(extra: &[GallerySection<'_>]) {
    let own = GROUPS.iter().flat_map(|g| g.sections).map(|s| s.title);
    let mut seen = std::collections::HashSet::new();
    for title in own.chain(extra.iter().map(|s| s.title)) {
        assert!(seen.insert(title), "two sections have the title {title:?}");
    }
}

/// Shows `add` with ids that do not follow from where it stands and what is
/// beside it: a widget whose id changes loses the focus.
fn own_ids<R>(ui: &mut egui::Ui, id: egui::Id, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let own = egui::UiBuilder::new().scope_id(id);
    ui.scope_builder(own, add).inner
}

/// Whether the preset bar stands on top of the window: where it takes at most
/// half of the height, with the line of an error while that shows. An invisible
/// one is laid out for its height there, only after something changed and until
/// two passes agree.
fn preset_bar_on_top(ui: &mut egui::Ui, state: &mut GalleryState) -> bool {
    let line = ui.text_style_height(&egui::TextStyle::Body);
    let look = BarLook {
        parts_per_row: parts_per_row(ui.available_width() - 2.0 * f32::from(BAR_PADDING.left)),
        preset: state.preset,
        line,
    };
    let last = state.bar.filter(|b| b.look == look);
    let bar = last.filter(|b| b.settled).unwrap_or_else(|| {
        let hidden = egui::UiBuilder::new()
            .id_salt("gallery_preset_bar_height")
            .invisible();
        let mut hidden = ui.new_child(hidden);
        let error = state.code_error.take();
        preset_bar(&mut hidden, state);
        state.code_error = error;
        let height = hidden.min_rect().height();
        Bar {
            look,
            height,
            settled: last.is_some_and(|b| (b.height - height).abs() < NEAR),
        }
    });
    state.bar = Some(bar);
    if !bar.settled {
        ui.ctx()
            .request_discard("the height of the preset bar changed");
        ui.ctx().request_repaint();
    }
    let error = state.code_error.as_ref().map_or(0.0, |_| BAR_GAP + line);
    bar.height + error <= ui.available_height() / 2.0
}

/// The width of the gallery's sidebar: shadcn's (`w-64`) and the little more
/// that the longest name takes in the default preset.
const SIDEBAR_WIDTH: f32 = 272.0;

/// The least width of a gallery with a sidebar, where shadcn shows one too
/// (`md`).
const SIDEBAR_FROM: f32 = 768.0;

/// Every section by name, below its group. The palette has no sidebar roles,
/// so the page's colours and the border serve.
fn sidebar(
    ui: &mut egui::Ui,
    state: &mut GalleryState,
    extra_heading: &str,
    extra: &[GallerySection<'_>],
) {
    let background = Theme::current(ui.ctx()).palette().background;
    let entry = |ui: &mut egui::Ui, state: &mut GalleryState, title: &str| {
        let marked = state.chosen.as_ref().is_some_and(|c| c.title == title);
        let variant = if marked {
            ButtonVariant::Secondary
        } else {
            ButtonVariant::Ghost
        };
        let button = Button::new(title).variant(variant).size(ButtonSize::Sm);
        let resp = ui.add(button.align_start());
        if marked {
            ui.ctx().accesskit_node_builder(resp.id, |node| {
                node.set_aria_current(egui::accesskit::AriaCurrent::True);
            });
        }
        if resp.clicked() {
            state.chosen = Some(Chosen::new(ui.ctx(), title));
        }
        // The one of an address, or in a low window, can be out of view.
        let chosen = state.chosen.as_mut().filter(|c| c.title == title);
        if let Some(chosen) = chosen.filter(|c| !c.entry_shown) {
            chosen.entry_shown = true;
            resp.scroll_to_me_animation(None, scroll_animation(ui));
        }
    };
    // In line with the text of the entries.
    let heading = |ui: &mut egui::Ui, name: &str| {
        let t = Theme::current(ui.ctx());
        let size = [&*t.style.button_size_sm];
        let left = pick_len(&size, |r| &r.pad_left, State::NONE) as i8;
        let indent = egui::Margin {
            left,
            ..egui::Margin::ZERO
        };
        egui::Frame::new()
            .inner_margin(indent)
            .show(ui, |ui| muted(ui, name));
    };
    let ids = ui.scope_id().with("sidebar");
    egui::Panel::left("gallery_sidebar")
        .exact_size(SIDEBAR_WIDTH)
        .resizable(false)
        .frame(egui::Frame::new().fill(background))
        .show(ui, |ui| {
            let area = ScrollArea::vertical().id_salt("gallery-sidebar");
            area.auto_shrink(false).show(ui, |ui| {
                let padding = egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 16));
                let list = egui::Layout::top_down_justified(egui::Align::Min);
                // As in `own_ids`.
                let list = egui::UiBuilder::new().scope_id(ids).layout(list);
                padding.show(ui, |ui| {
                    ui.scope_builder(list, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for (i, group) in GROUPS.iter().enumerate() {
                            if i > 0 {
                                ui.add_space(16.0);
                            }
                            heading(ui, group.name);
                            for s in group.sections {
                                entry(ui, state, s.title);
                            }
                        }
                        let last = GROUPS.last().map(|g| g.name);
                        if !extra.is_empty() && last != Some(extra_heading) {
                            ui.add_space(16.0);
                            heading(ui, extra_heading);
                        }
                        for s in extra {
                            entry(ui, state, s.title);
                        }
                    });
                });
            });
        });
}

/// Width of a preset part select: fixed, so the bar does not change with the
/// feature set, and wide enough for the longest id (`inverted-translucent`).
const PART_WIDTH: f32 = 192.0;

/// The demos' own muted paragraph (`text-sm text-muted-foreground`), which
/// belongs to no component: caller text in a recipe of its own.
fn muted(ui: &mut egui::Ui, text: &str) -> egui::Response {
    use crate::style::{Paint, Prop, Recipe, Role, TextSize};
    let recipe = Recipe {
        text_size: Prop::fixed(TextSize::Sm),
        text: Prop::fixed(Paint::Role(Role::MutedForeground, 1.0)),
        ..Recipe::default()
    };
    let st = Theme::current(ui.ctx()).state(ui.ctx(), State::NONE);
    TextLook::resolve(ui, &[&recipe], st).label(ui, text, egui::TextWrapMode::Wrap)
}

/// One preset part: a [`Field`] with its label over a select of `options`,
/// `current` the index of the preset's value (`None`: not offered, shown as
/// the placeholder `missing`), and `help` as its description. Returns the
/// newly picked index.
fn part_select(
    ui: &mut egui::Ui,
    (name, help): (&str, Option<&str>),
    options: &[&str],
    current: Option<usize>,
    missing: &str,
) -> Option<usize> {
    let mut idx = current.unwrap_or(usize::MAX);
    let mut picked = None;
    ui.scope(|ui| {
        // The field, and the help line in it, are as wide as the select.
        ui.set_max_width(PART_WIDTH);
        let field = Field::new().label(name).id_salt(name);
        let field = match help {
            Some(help) => field.description(help),
            None => field,
        };
        field.show(ui, |ui| {
            let resp = ui.add(
                Select::new(name, &mut idx, options)
                    .placeholder(missing)
                    .width(PART_WIDTH),
            );
            if resp.changed() && idx < options.len() {
                picked = Some(idx);
            }
        });
    });
    picked
}

/// [`part_select`] over `all`, named by `id`; the preset's value is `value`.
fn enum_select<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    name: (&str, Option<&str>),
    all: &[T],
    id: impl Fn(T) -> &'static str,
    value: &mut T,
) {
    let names: Vec<&str> = all.iter().map(|&v| id(v)).collect();
    let current = all.iter().position(|v| v == value);
    // A value this build lacks (a code naming a font whose feature is off)
    // shows as the muted placeholder; the theme falls back with a warning.
    let missing = id(*value);
    if let Some(i) = part_select(ui, name, &names, current, missing) {
        *value = all[i];
    }
}

/// Between the lines of the preset bar.
const BAR_GAP: f32 = 12.0;

/// The room around the preset bar's contents.
const BAR_PADDING: egui::Margin = egui::Margin::symmetric(32, 16);

/// The preset code field, the mode and the preset parts.
fn preset_bar(ui: &mut egui::Ui, state: &mut GalleryState) {
    let t = Theme::current(ui.ctx());
    let before = (state.preset, state.mode);
    let error_before = state.code_error.is_some();
    egui::Frame::new().inner_margin(BAR_PADDING).show(ui, |ui| {
        layout::vstack(ui, BAR_GAP, |ui| {
            layout::wrap_row(ui, 8.0, |ui| {
                let name = label(ui, "Preset code");
                let resp = ui
                    .add(
                        Input::new(&mut state.code)
                            .hint("b0")
                            .max_width(160.0)
                            .id_salt("gallery_preset_code")
                            .invalid(state.code_error.is_some()),
                    )
                    .labelled_by(name.id);
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let apply = ui.add(Button::new("Apply").variant(ButtonVariant::Outline));
                if enter || apply.clicked() {
                    state.apply_code();
                }
                ui.add_space(16.0);
                let mut dark = usize::from(state.mode == egui::Theme::Dark);
                if ui.add(Tabs::new(&mut dark, &["Light", "Dark"])).changed() {
                    state.mode = if dark == 1 {
                        egui::Theme::Dark
                    } else {
                        egui::Theme::Light
                    };
                }
            });
            if let Some(err) = &state.code_error {
                ui.label(egui::RichText::new(err).color(t.palette().destructive));
            }
            preset_selects(ui, &mut state.preset);
        });
    });
    if (state.preset, state.mode) != before {
        state.code = state.preset.to_code().unwrap_or_default();
        state.code_error = None;
        // A picker changed after this pass read the theme: redo the pass,
        // which applies the new preset first.
        ui.ctx().request_discard("preset changed");
    } else if state.code_error.is_some() != error_before {
        // The place of the bar follows from its height.
        ui.ctx().request_discard("an error line came or went");
    }
}

/// The preset parts, one select each, in the order of the shadcn create page.
const PART_COUNT: usize = 10;

/// The gap between the preset part selects.
const PART_GAP: f32 = 12.0;

/// How many preset part selects stand side by side in this width.
fn parts_per_row(width: f32) -> usize {
    (((width + PART_GAP) / (PART_WIDTH + PART_GAP)) as usize).max(1)
}

/// The preset part selects in rows of as many as fit the width, aligned at
/// the top (only some parts have a help line). egui's wrapping layout cannot
/// wrap a label-over-select stack, so the rows are counted here.
fn preset_selects(ui: &mut egui::Ui, p: &mut Preset) {
    let gap = PART_GAP;
    let per_row = parts_per_row(ui.available_width());
    let parts: Vec<usize> = (0..PART_COUNT).collect();
    layout::vstack(ui, gap, |ui| {
        for chunk in parts.chunks(per_row) {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &i in chunk {
                    preset_part(ui, i, p);
                }
            });
        }
    });
}

/// Preset part `i`'s select, listing its enum's own values; fonts and icon
/// libraries this build lacks are left out.
fn preset_part(ui: &mut egui::Ui, i: usize, p: &mut Preset) {
    let fonts = || -> Vec<FontName> {
        FontName::ALL
            .iter()
            .copied()
            .filter(|&f| crate::fonts::files(f).is_some())
            .collect()
    };
    match i {
        0 => enum_select(
            ui,
            ("Style", None),
            StyleName::ALL,
            StyleName::id,
            &mut p.style,
        ),
        1 => enum_select(
            ui,
            (
                "Base colour",
                Some("Greys for backgrounds, text and borders."),
            ),
            BaseColor::ALL,
            BaseColor::id,
            &mut p.base_color,
        ),
        2 => enum_select(
            ui,
            (
                "Theme colour",
                Some("Accent for buttons, focus ring and active controls."),
            ),
            ThemeColor::ALL,
            ThemeColor::id,
            &mut p.theme,
        ),
        3 => enum_select(
            ui,
            (
                "Chart colour (charts only)",
                Some("Used by charts; no effect on these components."),
            ),
            ThemeColor::ALL,
            ThemeColor::id,
            &mut p.chart_color,
        ),
        4 => enum_select(ui, ("Font", None), &fonts(), FontName::id, &mut p.font),
        5 => {
            let headings: Vec<FontHeading> = std::iter::once(FontHeading::Inherit)
                .chain(fonts().into_iter().map(FontHeading::Font))
                .collect();
            let id = |h: FontHeading| match h {
                FontHeading::Inherit => "inherit",
                FontHeading::Font(f) => f.id(),
            };
            enum_select(
                ui,
                ("Heading font", None),
                &headings,
                id,
                &mut p.font_heading,
            );
        }
        6 => {
            let libraries: Vec<IconLibrary> = IconLibrary::ALL
                .iter()
                .copied()
                .filter(|&l| crate::icons::slots(l).is_some())
                .collect();
            enum_select(
                ui,
                ("Icon library", None),
                &libraries,
                IconLibrary::id,
                &mut p.icons,
            );
        }
        // Every listed radius has an id; only `Px`, which no code names, lacks one.
        7 => enum_select(
            ui,
            ("Radius", None),
            RadiusChoice::ALL,
            |r| r.id().unwrap_or("custom"),
            &mut p.radius,
        ),
        8 => enum_select(
            ui,
            ("Menu colour", Some("Normal or inverted menus.")),
            MenuColor::ALL,
            MenuColor::id,
            &mut p.menu_color,
        ),
        _ => enum_select(
            ui,
            (
                "Menu accent",
                Some("Strength of the highlighted menu item."),
            ),
            MenuAccent::ALL,
            MenuAccent::id,
            &mut p.menu_accent,
        ),
    }
}

const BUTTON_VARIANTS: [(ButtonVariant, &str); 6] = [
    (ButtonVariant::Default, "Default"),
    (ButtonVariant::Secondary, "Secondary"),
    (ButtonVariant::Outline, "Outline"),
    (ButtonVariant::Ghost, "Ghost"),
    (ButtonVariant::Destructive, "Destructive"),
    (ButtonVariant::Link, "Link"),
];

const BUTTON_SIZES: [(ButtonSize, &str); 4] = [
    (ButtonSize::Xs, "Size xs"),
    (ButtonSize::Sm, "Size sm"),
    (ButtonSize::Default, "Size default"),
    (ButtonSize::Lg, "Size lg"),
];

const BADGE_VARIANTS: [(BadgeVariant, &str); 6] = [
    (BadgeVariant::Default, "Default"),
    (BadgeVariant::Secondary, "Secondary"),
    (BadgeVariant::Destructive, "Destructive"),
    (BadgeVariant::Outline, "Outline"),
    (BadgeVariant::Ghost, "Ghost"),
    (BadgeVariant::Link, "Link"),
];

/// A section's card: a heading-font title, a description and the content.
/// Tells where it begins if it is the chosen one, to which the page scrolls.
fn section_card(
    ui: &mut egui::Ui,
    page: egui::Id,
    state: &mut GalleryState,
    title: &str,
    about: &str,
    add: impl FnOnce(&mut egui::Ui, &mut GalleryState),
) -> Option<f32> {
    let start = ui.cursor().min;
    // Its controls keep their ids, and so the focus, in the other column.
    own_ids(ui, page.with(title), |ui| {
        Card::new().show(ui, |ui| {
            layout::vstack(ui, 16.0, |ui| {
                layout::vstack(ui, 6.0, |ui| {
                    card_title(ui, title);
                    card_description(ui, about);
                });
                add(ui, state);
            });
        });
    });
    let chosen = state.chosen.as_ref()?;
    (chosen.title == title).then_some(start.y)
}

/// The least width of the page's contents with two columns of cards.
const COLUMNS_FROM: f32 = 768.0;

/// A column of the gallery's page, where it has two.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Left,
    Right,
}

/// A heading of the sidebar, with the cards below it.
struct Group {
    name: &'static str,
    side: Side,
    sections: &'static [Section],
}

/// A card of the gallery and its entry in the sidebar.
struct Section {
    title: &'static str,
    about: &'static str,
    content: fn(&mut egui::Ui, &mut GalleryState),
}

/// Every section of the gallery. Both the page and the sidebar are made from
/// this list: they run down the left column, then down the right one, or down
/// the only one.
const GROUPS: &[Group] = &[
    Group {
        name: "Actions",
        side: Side::Left,
        sections: &[
            Section {
                title: "Button",
                about: "Every variant in every size.",
                content: buttons_group,
            },
            Section {
                title: "Kbd",
                about: "Key chips and groups.",
                content: kbd_gallery,
            },
        ],
    },
    Group {
        name: "Forms",
        side: Side::Left,
        sections: &[
            Section {
                title: "Field",
                about: "A label, a control, a description or errors; a choice card.",
                content: field_gallery,
            },
            Section {
                title: "Input and Label",
                about: "Text fields named by their label.",
                content: inputs_group,
            },
            Section {
                title: "Textarea",
                about: "Multi-line text that grows with its content; disabled; invalid.",
                content: textarea_group,
            },
            Section {
                title: "Checkbox, Switch, Slider and Select",
                about: "Controls with a value.",
                content: controls_group,
            },
        ],
    },
    Group {
        name: "Feedback",
        side: Side::Left,
        sections: &[
            Section {
                title: "Alert",
                about: "Default with an icon, destructive, and one with an action.",
                content: alerts_group,
            },
            Section {
                title: "Progress",
                about: "A value that moves, and one a slider sets.",
                content: progress_group,
            },
            Section {
                title: "Spinner",
                about: "Sizes, in a button and in badges.",
                content: spinner_group,
            },
        ],
    },
    Group {
        name: "Overlays",
        side: Side::Right,
        sections: &[Section {
            title: "Dialog, Popover and Tooltip",
            about: "Overlays opened from a button.",
            content: overlays_group,
        }],
    },
    Group {
        name: "Display",
        side: Side::Right,
        sections: &[
            Section {
                title: "Avatar",
                about: "Sizes, a badge and a group with a count.",
                content: avatar_gallery,
            },
            Section {
                title: "Badge",
                about: "Every variant.",
                content: badges_group,
            },
            Section {
                title: "Icons",
                about: "The icons the components draw, from the preset's icon library.",
                content: icons_group,
            },
            Section {
                title: "Item",
                about: "Variants, sizes, media and a group.",
                content: item_group,
            },
        ],
    },
    Group {
        name: "Layout",
        side: Side::Right,
        sections: &[
            Section {
                title: "Scroll Area",
                about: "Vertical and horizontal.",
                content: scroll_area_group,
            },
            Section {
                title: "Tabs and Separator",
                about: "Tabs over their content.",
                content: tabs_group,
            },
        ],
    },
    Group {
        name: "Data",
        side: Side::Right,
        sections: &[Section {
            title: "Table",
            about: "Rows to select, sort and filter; columns to hide and move.",
            content: table_group,
        }],
    },
];

/// Lays the page out and tells where the chosen section's card begins, if it
/// is there.
fn gallery_components(
    ui: &mut egui::Ui,
    state: &mut GalleryState,
    extra: Vec<GallerySection<'_>>,
) -> Option<f32> {
    let mut chosen = None;
    let page = ui.scope_id();
    layout::vstack(ui, 24.0, |ui| {
        layout::vstack(ui, 6.0, |ui| {
            card_title(ui, "Component gallery");
            card_description(
                ui,
                "Every shadcn-egui component under the preset chosen above.",
            );
        });
        // Read before the columns: content wider than one widens the page.
        let width = ui.available_width();
        let mut cards = |ui: &mut egui::Ui, sides: &[Side]| {
            layout::vstack(ui, 24.0, |ui| {
                let groups = GROUPS.iter().filter(|g| sides.contains(&g.side));
                for s in groups.flat_map(|g| g.sections) {
                    let top = section_card(ui, page, state, s.title, s.about, s.content);
                    chosen = chosen.or(top);
                }
            });
        };
        if width < COLUMNS_FROM {
            cards(ui, &[Side::Left, Side::Right]);
        } else {
            ui.columns_const(|[left, right]| {
                cards(left, &[Side::Left]);
                cards(right, &[Side::Right]);
            });
        }
        for s in extra {
            ui.scope(|ui| {
                ui.set_max_width(width);
                let content = |ui: &mut egui::Ui, _: &mut GalleryState| (s.content)(ui);
                let top = section_card(ui, page, state, s.title, s.about, content);
                chosen = chosen.or(top);
            });
        }
    });
    chosen
}

fn buttons_group(ui: &mut egui::Ui, _: &mut GalleryState) {
    let icons = Theme::current(ui.ctx()).icons;
    for (size, size_name) in BUTTON_SIZES {
        layout::vstack(ui, 8.0, |ui| {
            muted(ui, size_name);
            layout::wrap_row(ui, 8.0, |ui| {
                for (variant, name) in BUTTON_VARIANTS {
                    let _ = ui.add(Button::new(name).variant(variant).size(size));
                }
            });
        });
    }
    layout::vstack(ui, 8.0, |ui| {
        muted(ui, "Icon sizes, an icon with text, disabled");
        layout::wrap_row(ui, 8.0, |ui| {
            for size in [
                ButtonSize::IconXs,
                ButtonSize::IconSm,
                ButtonSize::Icon,
                ButtonSize::IconLg,
            ] {
                let _ = ui.add(
                    Button::new("Close")
                        .variant(ButtonVariant::Outline)
                        .size(size)
                        .icon(icons.close),
                );
            }
            let _ = ui.add(Button::new("Confirm").icon(icons.check));
            let _ = ui.add_enabled(false, Button::new("Disabled"));
        });
    });
}

fn badges_group(ui: &mut egui::Ui, _: &mut GalleryState) {
    layout::wrap_row(ui, 8.0, |ui| {
        for (variant, name) in BADGE_VARIANTS {
            badge(ui, name, variant);
        }
    });
}

fn alerts_group(ui: &mut egui::Ui, _: &mut GalleryState) {
    use crate::icons::lucide;
    layout::vstack(ui, 16.0, |ui| {
        ui.add(
            Alert::new()
                .icon(lucide::CIRCLE_CHECK)
                .title("Payment successful")
                .description(
                    "Your payment of $29.99 has been processed. A receipt has been \
                             sent to your email address.",
                ),
        );
        ui.add(
            Alert::new()
                .variant(AlertVariant::Destructive)
                .icon(lucide::CIRCLE_ALERT)
                .title("Payment failed")
                .description(
                    "Your payment could not be processed. Please check your payment \
                             method and try again.",
                ),
        );
        Alert::new()
            .title("Dark mode is now available")
            .description("Enable it under your profile settings to get started.")
            .show(ui, |ui| {
                alert_action(ui, |ui| {
                    let _ = ui.add(Button::new("Enable").size(ButtonSize::Xs));
                });
            });
    });
}

fn kbd_gallery(ui: &mut egui::Ui, _: &mut GalleryState) {
    let icons = Theme::current(ui.ctx()).icons;
    layout::vstack(ui, 16.0, |ui| {
        KbdGroup::new().show(ui, |ui| {
            for k in ["⌘", "⇧", "⌥", "⌃"] {
                kbd(ui, k);
            }
        });
        KbdGroup::new().show(ui, |ui| {
            kbd(ui, "Ctrl");
            TextLook::resolve(ui, &[], State::NONE).label(ui, "+", egui::TextWrapMode::Extend);
            kbd(ui, "B");
        });
        ui.horizontal_wrapped(|ui| {
            muted(ui, "Use");
            KbdGroup::new().show(ui, |ui| {
                kbd(ui, "Ctrl + B");
                kbd(ui, "Ctrl + K");
            });
            muted(ui, "to open the command palette");
        });
        ui.add(Kbd::icon_only(icons.check, "Enter"));
    });
}

/// The caller's `rounded-md border` around a scroll area demo, at most as wide
/// as the card.
fn scroll_root(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    // The theme writes the hairline in the border colour here.
    let border = ui.visuals().widgets.noninteractive.bg_stroke;
    egui::Frame::new()
        .stroke(border)
        .corner_radius(Theme::current(ui.ctx()).radius_md())
        .show(ui, |ui| {
            ui.set_width(width.min(ui.available_width()));
            add(ui);
        });
}

/// shadcn-svelte's `scroll-area-demo` (50 tags in an `h-72 w-48` root)
/// and `scroll-area-horizontal` (three works in a `w-96` root); `muted`
/// boxes of the photos' 300 × 400 stand in for the images, as the
/// gallery installs no image loader.
fn scroll_area_group(ui: &mut egui::Ui, _: &mut GalleryState) {
    layout::vstack(ui, 16.0, |ui| {
        // The roots' 1 px border is outside the stated size.
        scroll_root(ui, 190.0, |ui| {
            ScrollArea::vertical()
                .id_salt("gallery-tags")
                .max_height(286.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    egui::Frame::new().inner_margin(16).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        label(ui, "Tags");
                        ui.add_space(16.0);
                        for i in (1..=50).rev() {
                            ui.label(format!("v1.2.0-beta.{i}"));
                            ui.add_space(8.0);
                            separator(ui);
                            ui.add_space(8.0);
                        }
                    });
                });
        });
        scroll_root(ui, 382.0, |ui| {
            ScrollArea::horizontal()
                .id_salt("gallery-works")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    egui::Frame::new().inner_margin(16).show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 16.0;
                            for artist in ["Ornella Binni", "Tom Byrom", "Vladimir Malyavko"] {
                                ui.vertical(|ui| work(ui, artist));
                            }
                        });
                    });
                });
        });
    });
}

/// One work of `scroll-area-horizontal`: the photo, then its credit.
fn work(ui: &mut egui::Ui, artist: &str) {
    let t = Theme::current(ui.ctx());
    let (_, r) = ui.allocate_space(egui::vec2(300.0, 400.0));
    ui.painter()
        .rect_filled(r, t.radius_md(), t.palette().muted);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let muted = t.palette().muted_foreground;
        ui.label(egui::RichText::new("Photo by ").size(12.0).color(muted));
        ui.label(egui::RichText::new(artist).size(12.0).strong());
    });
}

/// shadcn-svelte's spinner demos: sizes, a disabled button and badges
/// with a spinner. `spinner-custom-demo` is left out: it turns another
/// icon itself and uses no `<Spinner>`.
fn spinner_group(ui: &mut egui::Ui, _: &mut GalleryState) {
    layout::vstack(ui, 16.0, |ui| {
        layout::row(ui, 24.0, |ui| {
            for side in [12.0, 16.0, 24.0, 32.0] {
                let _ = ui.add(Spinner::new().size(side));
            }
        });
        layout::wrap_row(ui, 8.0, |ui| {
            let _ = ui.add_enabled(
                false,
                Button::new("Please wait")
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Outline)
                    .icon(Glyph::Spinner),
            );
            let _ = ui.add(Badge::new("Syncing").icon(Glyph::Spinner));
            let _ = ui.add(
                Badge::new("Generating")
                    .variant(BadgeVariant::Secondary)
                    .icon_end(Glyph::Spinner),
            );
        });
    });
}

/// shadcn-svelte's item demos: the outline variant with icon media and an
/// action, a muted link item at the small size, and `item-group-demo`'s
/// group of outline items with avatars. The demo's `rounded-full` on the
/// icon buttons is a Button look, an app variant (axiom 8), and is not
/// reproduced.
fn item_group(ui: &mut egui::Ui, _: &mut GalleryState) {
    use crate::icons::lucide;
    layout::vstack(ui, 16.0, |ui| {
        Item::new()
            .variant(ItemVariant::Outline)
            .icon(lucide::SHIELD_ALERT)
            .title("Security Alert")
            .description("New login detected from unknown device.")
            .show(ui, |ui| {
                let _ = ui.add(Button::new("Review").size(ButtonSize::Sm));
            });
        let _ = ui.add(
            Item::new()
                .variant(ItemVariant::Muted)
                .size(ItemSize::Sm)
                .icon(lucide::BADGE_CHECK)
                .title("Your profile has been verified.")
                .link(true),
        );
        ItemGroup::new().show(ui, |ui| {
            for (name, mail) in [
                ("shadcn", "shadcn@vercel.com"),
                ("maxleiter", "maxleiter@vercel.com"),
            ] {
                Item::new()
                    .variant(ItemVariant::Outline)
                    .media(move |ui| {
                        let _ = ui.add(Avatar::new(&name[..1]));
                    })
                    .title(name)
                    .description(mail)
                    .show(ui, |ui| {
                        let _ = ui.add(
                            Button::new("Add")
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Icon)
                                .icon(lucide::PLUS),
                        );
                    });
            }
        });
    });
}

/// The invoices of shadcn-svelte's table demo: number, status, method and
/// amount in dollars.
const INVOICES: [(&str, &str, &str, u32); 4] = [
    ("INV001", "Paid", "Credit Card", 250),
    ("INV002", "Pending", "PayPal", 150),
    ("INV003", "Unpaid", "Bank Transfer", 350),
    ("INV004", "Paid", "Credit Card", 450),
];

/// What the user chose in the table.
#[derive(Clone, Default)]
struct TableChoice {
    /// The number of the selected invoice.
    selected: Option<&'static str>,
    /// By the amount.
    sort: SortState,
    /// The statuses to show; all when it is empty.
    statuses: Vec<&'static str>,
    /// The hidden and moved columns.
    view: TableView,
}

/// shadcn-svelte's table demo with its first four invoices, the status in a
/// badge, and rows to select by a click. The app sorts and filters its rows
/// itself, before it shows them.
fn table_group(ui: &mut egui::Ui, _: &mut GalleryState) {
    // The user's choice lives in egui's memory: the gallery keeps no app
    // state for it.
    let key = egui::Id::unique("shadcn_egui::reference::table_choice");
    let stored = ui.data(|d| d.get_temp::<TableChoice>(key));
    let mut choice = stored.unwrap_or_else(|| TableChoice {
        selected: Some("INV002"),
        ..Default::default()
    });
    let TableChoice {
        selected,
        sort,
        statuses,
        view,
    } = &mut choice;

    let mut invoices = INVOICES.to_vec();
    invoices.retain(|invoice| statuses.is_empty() || statuses.contains(&invoice.1));
    match sort {
        SortState::Unsorted => {}
        SortState::Ascending => invoices.sort_by_key(|invoice| invoice.3),
        SortState::Descending => invoices.sort_by_key(|invoice| std::cmp::Reverse(invoice.3)),
    }

    let columns = [
        Column::exact(100.0)
            .id("invoice")
            .name("Invoice")
            .hideable(false),
        Column::auto().id("status").name("Status"),
        Column::auto().id("method").name("Method"),
        Column::auto()
            .id("amount")
            .name("Amount")
            .align(egui::Align::Max),
    ];
    layout::vstack(ui, 16.0, |ui| {
        ui.add(TableColumnsMenu::new("Columns", &columns, view));
        Table::new()
            .columns(columns)
            .view(view)
            .caption("A list of your recent invoices.")
            .show(ui, |t| {
                t.header(|r| {
                    r.head("Invoice");
                    let is_filtered = !statuses.is_empty();
                    TableHead::new("Status")
                        .show_filter(r, is_filtered, |ui| status_filter(ui, statuses));
                    r.head("Method");
                    let amount = TableHead::new("Amount").sort(*sort).show(r);
                    if amount.sort_clicked() {
                        *sort = match sort {
                            SortState::Unsorted => SortState::Ascending,
                            SortState::Ascending => SortState::Descending,
                            SortState::Descending => SortState::Unsorted,
                        };
                    }
                });
                for &(number, status, method, amount) in &invoices {
                    let row = t.row().selected(*selected == Some(number));
                    let row = row.sense(egui::Sense::click()).show(|r| {
                        r.text(number);
                        r.cell(|ui| ui.add(Badge::new(status).variant(BadgeVariant::Outline)));
                        r.text(method);
                        r.text(dollars(amount));
                    });
                    if row.response.clicked() {
                        *selected = Some(number);
                    }
                }
                t.footer(|r| {
                    r.cell_span(3, |ui| {
                        // `ui.label` would not take the footer's weight.
                        let look = TextLook::resolve(ui, &[], State::NONE);
                        look.label(ui, "Total", egui::TextWrapMode::Extend)
                    });
                    r.text(dollars(invoices.iter().map(|invoice| invoice.3).sum()));
                });
            });
    });
    ui.data_mut(|d| d.insert_temp(key, choice));
}

/// The table's filter: a checkbox for each status.
fn status_filter(ui: &mut egui::Ui, chosen: &mut Vec<&'static str>) {
    layout::vstack(ui, 12.0, |ui| {
        for status in ["Paid", "Pending", "Unpaid"] {
            let mut on = chosen.contains(&status);
            Field::new().horizontal().id_salt(status).show(ui, |ui| {
                if ui.add(Checkbox::new(&mut on)).changed() {
                    chosen.retain(|other| *other != status);
                    if on {
                        chosen.push(status);
                    }
                }
                ui.add(FieldLabel::new(status));
            });
        }
    });
}

/// An amount as the demo writes it.
fn dollars(amount: u32) -> String {
    match (amount / 1000, amount % 1000) {
        (0, rest) => format!("${rest}.00"),
        (thousands, rest) => format!("${thousands},{rest:03}.00"),
    }
}

/// shadcn-svelte's avatar demos without images (the gallery installs no
/// image loader, so each avatar shows its fallback): sizes, a badge with an
/// icon, and a group with a count.
fn field_gallery(ui: &mut egui::Ui, _: &mut GalleryState) {
    // The switch's state lives in egui's memory: the gallery
    // keeps no app state for it.
    let key = egui::Id::unique("shadcn_egui::reference::field_share");
    let mut share = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(true);
    let mut terms = ui
        .data(|d| d.get_temp::<bool>(key.with("terms")))
        .unwrap_or(false);
    FieldGroup::new().show(ui, |ui| {
        let mut email: &str = "max@";
        Field::new()
            .label("Email")
            .error("Enter a valid email address.")
            .show(ui, |ui| ui.add(Input::new(&mut email)));
        Field::new().horizontal().show(ui, |ui| {
            ui.add(crate::components::checkbox::Checkbox::new(&mut terms));
            field_label(ui, "Accept the terms and conditions");
        });
        FieldLabel::choice_card().show(ui, |ui| {
            Field::new()
                .horizontal()
                .title("Share across devices")
                .description("Focus is shared across devices.")
                .show(ui, |ui| {
                    ui.add(crate::components::switch::Switch::new(&mut share))
                });
        });
    });
    ui.data_mut(|d| {
        d.insert_temp(key, share);
        d.insert_temp(key.with("terms"), terms);
    });
}

fn avatar_gallery(ui: &mut egui::Ui, _: &mut GalleryState) {
    let icons = crate::icons::lucide::PLUS;
    layout::wrap_row(ui, 24.0, |ui| {
        layout::row(ui, 8.0, |ui| {
            for size in [AvatarSize::Sm, AvatarSize::Default, AvatarSize::Lg] {
                let _ = ui.add(Avatar::new("CN").size(size));
            }
        });
        let _ = ui.add(Avatar::new("PP").badge(AvatarBadge::new().icon(icons)));
        // Four avatars of 32 points that overlap by 8: a group does not go to
        // the next line by itself.
        layout::wrap_line(ui, 104.0);
        AvatarGroup::new().show(ui, |ui| {
            for name in ["CN", "LR", "ER"] {
                let _ = ui.add(Avatar::new(name));
            }
            avatar_group_count(ui, "+3");
        });
    });
}

fn icons_group(ui: &mut egui::Ui, _: &mut GalleryState) {
    let t = Theme::current(ui.ctx());
    let slots = [
        ("check", &t.icons.check),
        ("select_trigger", &t.icons.select_trigger),
        ("chevron_down_plain", &t.icons.chevron_down_plain),
        ("chevron_up", &t.icons.chevron_up),
        ("chevron_left", &t.icons.chevron_left),
        ("chevron_right", &t.icons.chevron_right),
        ("more_horizontal", &t.icons.more_horizontal),
        ("close", &t.icons.close),
        ("loader", &t.icons.loader),
        ("sort_none", &t.icons.sort_none),
        ("sort_ascending", &t.icons.sort_ascending),
        ("sort_descending", &t.icons.sort_descending),
        ("filter", &t.icons.filter),
    ];
    layout::wrap_row(ui, 24.0, |ui| {
        for (slot, icon) in slots {
            layout::vstack(ui, 4.0, |ui| {
                let name = label(ui, icon.name);
                let _ = ui.add(IconView::new(icon).size(24.0)).labelled_by(name.id);
                muted(ui, slot);
            });
        }
    });
}

fn inputs_group(ui: &mut egui::Ui, state: &mut GalleryState) {
    field(ui, "Name", |ui| {
        ui.add(
            Input::new(&mut state.name)
                .hint("Your name")
                .max_width(f32::INFINITY),
        )
    });
    field(ui, "Email (invalid)", |ui| {
        ui.add(
            Input::new(&mut state.email)
                .invalid(true)
                .max_width(f32::INFINITY),
        )
    });
}

/// shadcn-svelte's textarea-demo and textarea-button, and the field's
/// disabled and invalid states.
fn textarea_group(ui: &mut egui::Ui, state: &mut GalleryState) {
    const HINT: &str = "Type your message here.";
    layout::vstack(ui, 8.0, |ui| {
        ui.add(
            Textarea::new(&mut state.message)
                .hint_text(HINT)
                .desired_width(f32::INFINITY),
        );
        let _ = ui.add(Button::new("Send message"));
    });
    ui.add_enabled(
        false,
        Textarea::new(&mut String::new())
            .hint_text(HINT)
            .desired_width(f32::INFINITY),
    );
    ui.add(
        Textarea::new(&mut state.message_invalid)
            .hint_text(HINT)
            .invalid(true)
            .desired_width(f32::INFINITY),
    );
}

fn controls_group(ui: &mut egui::Ui, state: &mut GalleryState) {
    setting_row(ui, "Accept terms", |ui| checkbox(ui, &mut state.checked));
    setting_row(ui, "Airplane mode", |ui| toggle(ui, &mut state.switch_on));
    // field-slider: a slider is named by the field's title.
    Field::new().title("Volume").show(ui, |ui| {
        ui.add(Slider::new(&mut state.volume, 0.0..=100.0).label("Volume"))
    });
    field(ui, "Region", |ui| {
        ui.add(
            Select::new(
                "gallery_region",
                &mut state.region,
                &["Europe", "Americas", "Asia"],
            )
            .placeholder("Select a region"),
        )
    });
}

/// shadcn-svelte's `progress-demo` (13, then 66 after 500 ms, at 60 % of
/// the width) and `progress-controlled` (a slider drives the value).
fn progress_group(ui: &mut egui::Ui, state: &mut GalleryState) {
    let now = ui.input(|i| i.time);
    let since = now - *state.progress_shown.get_or_insert(now);
    let value = if since < 0.5 {
        ui.ctx().request_repaint_after_secs((0.5 - since) as f32);
        13.0
    } else {
        66.0
    };
    let width = ui.available_width() * 0.6;
    ui.add(Progress::from_value(value, 100.0).desired_width(width));
    // progress-controlled: `flex w-full max-w-sm flex-col gap-4`.
    ui.scope(|ui| {
        ui.set_max_width(ui.available_width().min(384.0));
        layout::vstack(ui, 16.0, |ui| {
            ui.add(Progress::from_value(state.progress, 100.0));
            ui.add(
                Slider::new(&mut state.progress, 0.0..=100.0)
                    .step(1.0)
                    .label("Progress"),
            )
        });
    });
}

fn tabs_group(ui: &mut egui::Ui, state: &mut GalleryState) {
    layout::vstack(ui, Tabs::content_gap(ui), |ui| {
        ui.add(Tabs::new(&mut state.tab, &["Overview", "Usage", "Billing"]));
        let text = match state.tab {
            0 => "The overview tab.",
            1 => "The usage tab.",
            _ => "The billing tab.",
        };
        muted(ui, text);
    });
    separator(ui);
    layout::row(ui, 12.0, |ui| {
        label(ui, "Blog");
        ui.add(Separator::new().vertical());
        label(ui, "Docs");
        ui.add(Separator::new().vertical());
        label(ui, "Source");
    });
}

fn overlays_group(ui: &mut egui::Ui, state: &mut GalleryState) {
    layout::wrap_row(ui, 8.0, |ui| {
        let open = ui.add(Button::new("Open dialog").variant(ButtonVariant::Outline));
        if open.clicked() {
            state.dialog_open = true;
        }
        let trigger = ui.add(
            Button::new("Open popover")
                .variant(ButtonVariant::Outline)
                .has_popup(true),
        );
        Popover::new(&trigger).show(|ui| {
            popover_header(ui, "Dimensions", "Set the dimensions for the layer.");
        });
        let _ = tooltip(
            ui.add(Button::new("Tooltip").variant(ButtonVariant::Outline)),
            "Add to library",
        );
    });
    let mut close = false;
    Dialog::new("gallery_dialog", "Edit profile")
        .description("Make changes to your profile here. Click save when you are done.")
        .show(ui.ctx(), &mut state.dialog_open, |ui| {
            dialog::footer(ui, |ui| {
                close |= ui
                    .add(Button::new("Cancel").variant(ButtonVariant::Outline))
                    .clicked();
                close |= ui.add(Button::new("Save changes")).clicked();
            });
        });
    if close {
        state.dialog_open = false;
    }
}
