//! shadcn Scroll Area, ported from shadcn-svelte
//! `ui/scroll-area/scroll-area.svelte` and `scroll-area-scrollbar.svelte`
//! at `tools/stylegen/PIN`, which wrap the bits-ui scroll area with its
//! default `type="hover"`. The bars and the thumb come from the style's
//! `cn-scroll-area-scrollbar` and `cn-scroll-area-thumb` recipes, the
//! focus ring from `cn-scroll-area-viewport`. egui's
//! [`egui::ScrollArea`] scrolls the content; its own bars stay hidden, and
//! this module paints shadcn's over the content.
//!
//! Behaviour follows bits-ui: an axis shows its bar while the pointer is
//! over the area or drags a thumb and that axis overflows, and hides it
//! 600 ms after the pointer leaves or the drag ends, with no fade. The
//! bars take no room from the content. Content wider than a vertical
//! area (or taller than a horizontal one) is cut at the area's edge.
//! Pressing the thumb drags it from where it was taken; pressing the
//! track centres the thumb on the pointer, then drags. The wheel scrolls
//! over the bars too; a touch screen scrolls by dragging the content, a
//! mouse does not.
//!
//! Keyboard follows Chrome's focusable scrollers: an area that overflows
//! and holds no focusable widget is a Tab stop and shows the viewport's
//! focus ring; focused, the arrow keys scroll it by 40 px, Page Up/Down
//! and Space (Shift+Space up) by 87.5 % of its height, Home and End to
//! the start and the end. The rows of a table's windowed body are such an
//! area, a Tab stop in any case, and there Page Up/Down, Home and End also
//! work while a row or a widget in it has the focus, unless that widget uses
//! them itself. A widget inside that takes focus is scrolled
//! into view, centred if it was not fully visible, as the browser scrolls
//! a focused element. Focus from a press on the widget itself does not
//! scroll, nor does focus the program gives with [`focus_without_scroll`],
//! the browser's `focus({ preventScroll: true })`.
//!
//! In a disabled `Ui` the area scrolls as in an enabled one, as a browser
//! scroller inside `<fieldset disabled>` does: it is a Tab stop and
//! scrolls by keys, wheel, thumb and touch drag; the widgets in it stay
//! disabled.
//!
//! Differences from upstream:
//! - The content is clipped to a rectangle, not to the root's radius
//!   (`rounded-[inherit]`): egui clips to rectangles only. The focus ring
//!   has square corners for the same reason. Card clips its content the
//!   same way.
//! - The pointer counts as over the area inside the viewport; the caller's
//!   border around it (a 1 px frame) is outside, where the browser counts
//!   the root's border in.
//! - Key scrolling jumps where Chrome animates it.
//! - A touch pan across the area scrolls the nearest area around it that has
//!   something to scroll that way, the crate's or egui's. If that one does not
//!   move, the pan comes back to this area: at its end, and where an egui area
//!   that scrolls the same way, with nothing to scroll, lies directly inside an
//!   egui area, as egui does not hand a pan on.
//! - bits-ui's other visibility types (`scroll`, `auto`, `always`) and
//!   `scrollHideDelay` are not offered yet.

use crate::components::context;
use crate::components::shared::{interaction_state, part_painter, RecipeBox};
use crate::style::app::default_variant;
use crate::style::{pick_len, Recipe, State};
use crate::Theme;
use egui::scroll_area::{DragScroll, ScrollAreaOutput, ScrollBarVisibility, ScrollSource};
use egui::style::ScrollAnimation;
use egui::{Id, IdSalt, Key, Margin, Modifiers, Rect, Sense, Ui, UiBuilder, UiStack, Vec2, Vec2b};

mod list;
#[cfg(test)]
mod list_tests;

pub(crate) use list::List;
use list::{ListMemory, Stretch};

default_variant!(
    /// The scroll area's variant: upstream has none, so only app variants
    /// ([`ScrollAreaVariant::app`]) differ from `Default`.
    ScrollAreaVariant,
    /// The scroll area's recipes an app variant's edit changes.
    ScrollAreaRecipes {
        /// `data-slot="scroll-area"`: the root.
        scroll_area,
        /// `data-slot="scroll-area-viewport"`: the scrolled box and its
        /// focus ring.
        scroll_area_viewport,
        /// `data-slot="scroll-area-scrollbar"`: a bar, the thumb's track.
        scroll_area_scrollbar,
        /// `data-slot="scroll-area-thumb"`: the thumb.
        scroll_area_thumb,
    }
);

/// bits-ui's `scrollHideDelay` default, in seconds.
const HIDE_DELAY: f64 = 0.6; // behaviour-ok: bits-ui ScrollArea `scrollHideDelay` default (600 ms)
/// bits-ui's smallest thumb length (`getThumbSize`).
const MIN_THUMB: f32 = 18.0; // behaviour-ok: bits-ui `getThumbSize` minimum
/// Chrome's arrow-key scroll step (`kPixelsPerLineStep`).
const LINE_STEP: f32 = 40.0; // behaviour-ok: Chrome's arrow-key scroll step
/// Chrome's page step as a share of the visible length
/// (`ScrollableArea::PageStep`).
const PAGE_SHARE: f32 = 0.875; // behaviour-ok: Chrome's page step, 87.5 % of the visible length
/// The id salt of the touch pan of an area in a disabled `Ui`.
const PAN: &str = "shadcn_egui::scroll_area::pan";
/// The longest pass a fling step counts, in seconds.
const PAN_MAX_DT: f32 = 0.1; // behaviour-ok: egui ScrollArea kinetic `dt.at_most(0.1)`
/// How far, beside [`COVER_ROUNDING`], a widget may end from the view's edge
/// and still cover it.
const COVER_SLACK: f32 = 0.05; // behaviour-ok: float tolerance, not a design token
/// The physical pixels by which egui's rounding can leave content short of
/// the view's edge: it puts the content on whole pixels (half a pixel), and
/// rounds both edges of the content's `Ui`, whose size [`Scan::view`] takes
/// (half a pixel each).
const COVER_ROUNDING: f32 = 1.5; // behaviour-ok: egui's pixel rounding, not a design token

/// A scroll area with shadcn's bars: `ScrollArea::vertical().show(ui, |ui|
/// ..)`, as egui's [`egui::ScrollArea`], whose name and setters it keeps.
/// Upstream's `orientation` is the constructor: [`ScrollArea::vertical`]
/// (upstream's default), [`ScrollArea::horizontal`] or
/// [`ScrollArea::both`].
///
/// The area is as large as egui's would be: the room the `Ui` has, capped
/// by [`ScrollArea::max_width`] and [`ScrollArea::max_height`], and
/// shrunk to the content where [`ScrollArea::auto_shrink`] says so. The
/// size and border of upstream's root come from the caller, as an
/// [`egui::Frame`] around the area.
///
/// ```
/// use shadcn_egui::components::scroll_area::ScrollArea;
/// use shadcn_egui::components::separator::separator;
///
/// fn tags(ui: &mut egui::Ui) {
///     ScrollArea::vertical().max_height(288.0).show(ui, |ui| {
///         for i in (1..=50).rev() {
///             ui.label(format!("v1.2.0-beta.{i}"));
///             separator(ui);
///         }
///     });
/// }
/// ```
#[derive(Clone, Debug)]
#[must_use = "You should call .show()"]
pub struct ScrollArea {
    area: egui::ScrollArea,
    direction: Vec2b,
    /// The id salt as egui hashes it.
    salt: IdSalt,
    stick_to_bottom: bool,
    /// As given to egui's `auto_shrink`.
    shrink: Vec2b,
    variant: ScrollAreaVariant,
    /// The long list the content is a stretch of ([`ScrollArea::show_list`]).
    list: Option<List>,
}

/// What the area keeps between passes, in egui's memory.
#[derive(Clone, Copy, Debug, Default)]
struct Memory {
    /// The input time at which the pointer was last over the area.
    hovered_at: Option<f64>,
    /// Per axis, while a bar drag goes on: where on the thumb it was taken,
    /// from the thumb's start; `None` takes it at the centre.
    grab: [Option<f32>; 2],
    /// This area moved the offset in the last pass: egui's stick-to-end
    /// must not snap it back in this one.
    moved: bool,
    /// The offset the last pass set after egui's area ran (keys, a bar
    /// drag, the wheel in a disabled `Ui`), for egui's area in this pass:
    /// egui takes an offset only through its builder.
    offset: Option<Vec2>,
    /// The widget inside that had focus at the end of the last pass.
    focused: Option<Id>,
    /// egui's touch-drag rect for a disabled `Ui`: the viewport of the
    /// last pass after auto-shrink, while its content was too large for it.
    pan_rect: Option<Rect>,
    /// The fling a touch pan in a disabled `Ui` left: the offset's speed
    /// in points per second, as egui's kinetic scrolling keeps it.
    pan_vel: Vec2,
    /// The axes on which the content was too large in the last pass.
    too_large: Vec2b,
    /// Whose the touch pan on this area is, once its direction is known.
    pan: Option<Pan>,
    /// Of a list: its stretch.
    list: ListMemory,
}

/// Which area a touch pan scrolls.
#[derive(Clone, Copy, Debug)]
enum Pan {
    Own,
    /// This one so far, as the areas around are at their end the way the finger
    /// went: they are asked again, for the finger may turn back.
    End,
    Around(Passed),
}

/// A pan that scrolls an area around this one, and the fling it leaves.
#[derive(Clone, Copy, Debug)]
struct Passed {
    /// The area's content `Ui`.
    area: Id,
    /// The axis.
    d: usize,
    /// Whether it is the crate's. egui does not tell whether an area of its own
    /// scrolls this way.
    ours: bool,
    /// Whether the pan has moved it.
    sure: bool,
    /// Where its content was in the last pass.
    was: f32,
    /// Whether it was to move by a pixel or more, and for how many passes it
    /// has not. egui moves the content two passes later.
    asked: bool,
    still: u8,
    /// The way not yet handed on.
    owed: f32,
    /// The finger's way since, which this area makes up if the pan comes back.
    missed: Vec2,
    /// The fling: the finger's speed in points per second.
    vel: Vec2,
}

/// The way the content of the area `area` is to move along the axis `d`, noted
/// in the pass `pass` for [`hand_pan`].
#[derive(Clone, Copy)]
struct Handed {
    pass: u64,
    area: Id,
    d: usize,
    by: f32,
}

/// What the content held, read at its end inside the egui area.
#[derive(Debug, Default)]
struct Scan {
    /// The widget inside that had focus in the last pass.
    before: Option<Id>,
    /// Whether an enabled widget inside can take focus.
    focusable: bool,
    /// The widget inside that has focus.
    focused: Option<Id>,
    /// The caller's scroll fade and kinetic scrolling, which the content
    /// gets back.
    fade: egui::style::ScrollFadeStyle,
    kinetic: egui::style::KineticScrollStyle,
    /// The axes the area scrolls.
    direction: Vec2b,
    /// The start corner of the area's view.
    origin: egui::Pos2,
    /// Of a list: its stretch, at the offset egui's area shows.
    stretch: Stretch,
}

impl Scan {
    /// Runs `add` in a child of egui's content `Ui` and gives egui the
    /// child's size cut to the room on the axis the area does not scroll:
    /// egui grows the area to content wider than that axis, where bits'
    /// viewport keeps its size and cuts the content (`overflow-x:
    /// hidden`). The clip, the bars and the ring then share one rect.
    fn content<R>(&mut self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
        let room = ui.max_rect();
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(ui.available_rect_before_wrap())
                .layout(*ui.layout())
                .ui_stack_info(context::inherited_info(
                    egui::UiStackInfo::default(),
                    ScrollAxes(self.direction),
                )),
        );
        let start = self.start(&mut child);
        let inner = add(&mut child);
        self.end(&child, start);
        hand_pan(&child);
        let mut used = child.min_rect();
        for d in 0..2 {
            if !self.direction[d] {
                used.max[d] = used.max[d].min(room.max[d]);
            }
        }
        ui.advance_cursor_after_rect(used);
        inner
    }

    /// Gives the content the caller's look back, and counts the widgets
    /// the `Ui`'s layer holds before the content.
    fn start(&self, ui: &mut Ui) -> usize {
        ui.spacing_mut().scroll.fade = self.fade;
        ui.spacing_mut().scroll.kinetic = self.kinetic;
        // The viewport clips the axis it does not scroll too (bits'
        // `overflow-x: hidden` on a vertical area); egui clips only the
        // scrolled axes.
        let (mut clip, max) = (ui.clip_rect(), ui.max_rect());
        for d in 0..2 {
            if !self.direction[d] {
                clip.min[d] = clip.min[d].max(max.min[d]);
                clip.max[d] = clip.max[d].min(max.max[d]);
            }
        }
        ui.set_clip_rect(clip);
        let layer = ui.layer_id();
        ui.ctx()
            .viewport(|v| v.this_pass.widgets.get_layer(layer).count())
    }

    /// Reads the widgets the content added after `start`, and scrolls a
    /// widget that took focus into view, unless a press on it gave it the
    /// focus.
    fn end(&mut self, ui: &Ui, start: usize) {
        let layer = ui.layer_id();
        let focused = ui.memory(|m| m.focused());
        let (focusable, focused_rect) = ui.ctx().viewport(|v| {
            let mut focusable = false;
            let mut rect = None;
            for w in v.this_pass.widgets.get_layer(layer).skip(start) {
                focusable |= w.enabled && w.sense.is_focusable();
                if Some(w.id) == focused {
                    rect = Some(w.rect);
                }
            }
            (focusable, rect)
        });
        self.focusable = focusable;
        self.focused = focused.filter(|_| focused_rect.is_some());
        // The browser scrolls an element that takes focus into view,
        // centred if it is not fully visible (Blink's `CenterIfNeeded`),
        // at once: a focus scroll is not smooth. An element that is itself
        // pressed takes focus where it is (Blink's `HandleMouseFocus`); a
        // press on another one that hands the focus on scrolls. The note of
        // `focus_without_scroll` is read first: `pressed_in_pass` reads the
        // widget's response, on which egui takes the focus away in the pass
        // of a click elsewhere.
        let (Some(id), Some(rect)) = (self.focused, focused_rect) else {
            return;
        };
        // A widget that covers the view along an axis, as a table's row that
        // is wider than the table's view, is as much in view there as it can
        // be: this area leaves the axis alone, and the areas around it look
        // at its view in the widget's place. The view is the whole one, also
        // where a page around the area cuts it.
        let (ctx, clip, view) = (ui.ctx(), ui.clip_rect(), self.view(ui));
        let handed = handed_target(ctx, id).unwrap_or(rect);
        let mut target = handed;
        let mut covered = [false; 2];
        // At the far end the content can stop short of the view's edge.
        let slack = COVER_SLACK + COVER_ROUNDING / ctx.pixels_per_point();
        for d in 0..2 {
            if self.direction[d] {
                covered[d] =
                    target.min[d] <= view.min[d] + slack && target.max[d] >= view.max[d] - slack;
                if covered[d] {
                    (target.min[d], target.max[d]) = (view.min[d], view.max[d]);
                }
            } else if target.size()[d] > view.size()[d] {
                // No area can show what this one cuts off for good.
                let cut = target.intersect(view);
                if cut.min[d] < cut.max[d] {
                    (target.min[d], target.max[d]) = (cut.min[d], cut.max[d]);
                }
            }
        }
        if target != handed {
            hand_target(ctx, id, target);
        }
        let in_view =
            |d: usize| covered[d] || (clip.min[d] <= target.min[d] && target.max[d] <= clip.max[d]);
        if self.focused == self.before
            || (in_view(0) && in_view(1))
            || focused_without_scroll(ui.ctx(), id)
            || pressed_in_pass(ui.ctx(), id)
        {
            return;
        }
        // An area inside this one just scrolled the widget. egui moves its
        // content two passes later; only then shows how far is left for
        // this area.
        let key = Id::NULL.with((
            "shadcn_egui::scroll_area::focus_scroll",
            ui.ctx().viewport_id(),
        ));
        let pass = ui.ctx().cumulative_pass_nr();
        let scrolled = ui.ctx().data(|d| d.get_temp::<u64>(key));
        // Both ends: egui counts a closed window's passes from 0 when it
        // opens again, so an old note can lie ahead of this pass.
        if scrolled.is_some_and(|at| (at..=at + 1).contains(&pass)) {
            self.focused = self.before;
            ui.ctx().request_repaint();
            return;
        }
        ui.ctx().data_mut(|d| d.insert_temp(key, pass));
        for d in 0..2 {
            if covered[d] {
                // Where egui's centring moves nothing: it measures with the
                // size of the clip, from the start of the view.
                target.max[d] = view.min[d] + clip.size()[d];
            }
        }
        ui.scroll_to_rect_animation(
            target,
            Some(egui::Align::Center),
            egui::style::ScrollAnimation::none(),
        );
    }

    /// The area's view: its clip without what the areas around it cut off.
    fn view(&self, ui: &Ui) -> Rect {
        // egui makes its content `Ui` as large as the view.
        let content = |s: &&egui::UiStack| s.kind() == Some(egui::UiKind::ScrollArea);
        let size = ui.stack().iter().find(content).map(|s| s.max_rect.size());
        Rect::from_min_size(self.origin, size.unwrap_or_default())
    }
}

/// The context on the content `Ui` of a [`ScrollArea`]: the axes it scrolls.
#[derive(Clone, Copy)]
struct ScrollAxes(Vec2b);

/// Whether `ui` is in an area that scrolls up and down, so that what goes
/// past the view can be reached.
pub(crate) fn scrolls_down(ui: &Ui) -> bool {
    scrollers_around(ui, 1).next().is_some()
}

/// The areas around `ui` that scroll along the axis `d`, the nearest one first:
/// the frame of each one's egui content, and whether it is the crate's.
///
/// egui does not tell which axes its own areas scroll. Such an area cuts its
/// content to its view on an axis it scrolls and leaves the clip of what is
/// around it on the other, so one with a larger clip on `d` scrolls only the
/// other way. One that fills the clip around it along `d` counts as scrolling
/// along it.
fn scrollers_around(ui: &Ui, d: usize) -> impl Iterator<Item = (&UiStack, bool)> {
    let rounding = 1.0; // behaviour-ok: egui rounds the content's place to pixels
    let clip = ui.clip_rect().size()[d] - rounding;
    // What the crate's area told of the next one out, egui's, of which it is
    // made.
    let mut told = None;
    ui.stack().iter().filter_map(move |s| {
        if let Some(axes) = context::on_frame::<ScrollAxes>(s) {
            told = Some(axes.0[d]);
        }
        if s.kind() != Some(egui::UiKind::ScrollArea) {
            return None;
        }
        let told = told.take();
        let scrolls = told.unwrap_or_else(|| clip <= s.max_rect.size()[d]);
        scrolls.then_some((s, told.is_some()))
    })
}

/// The content of `area`, if it was larger than the view along `d` in the last
/// pass.
fn overflowing(ui: &Ui, area: &UiStack, d: usize) -> Option<egui::WidgetRect> {
    let content = |v: &egui::ViewportState| v.prev_pass.widgets.get(area.unique_id).copied();
    // Whole pixels, as for the bars.
    let larger = |rect: Rect| rect.size()[d].round() > area.max_rect.size()[d].round();
    ui.ctx().viewport(content).filter(|w| larger(w.rect))
}

/// The area around `ui` that a pan along `d` in the direction of `way` goes to:
/// the nearest one with something to scroll, unless it is at its end there. An
/// egui area at its end may be one that does not scroll along `d` at all, so the
/// ones around it are asked too. Tells whether it is the crate's.
fn pan_target(ui: &Ui, d: usize, way: f32) -> Option<(&UiStack, bool)> {
    for (area, ours) in scrollers_around(ui, d) {
        let Some(content) = overflowing(ui, area, d) else {
            continue;
        };
        let (all, seen) = (content.rect, content.interact_rect);
        let hidden = if way > 0.0 {
            seen.min[d] - all.min[d]
        } else {
            all.max[d] - seen.max[d]
        };
        if hidden.round() > 0.0 {
            return Some((area, ours));
        }
        if ours {
            break;
        }
    }
    None
}

/// Where the pan of this pass waits for its area.
fn pan_key(ctx: &egui::Context) -> Id {
    Id::NULL.with(("shadcn_egui::scroll_area::handed", ctx.viewport_id()))
}

/// Gives the pan that waits to its area, once the areas between that would
/// take it are done. That is directly inside the area, or, if it is egui's,
/// outside of the crate's areas in it: no code of the crate runs later.
fn hand_pan(ui: &Ui) {
    let (ctx, key) = (ui.ctx(), pan_key(ui.ctx()));
    let waits = ctx.data(|data| data.get_temp::<Handed>(key));
    let Some(pan) = waits.filter(|pan| pan.pass == ctx.cumulative_pass_nr()) else {
        return;
    };
    for (n, (area, ours)) in scrollers_around(ui, pan.d).enumerate() {
        if area.unique_id == pan.area && (n == 0 || !ours) {
            ctx.data_mut(|data| data.remove::<Handed>(key));
            let mut delta = Vec2::ZERO;
            delta[pan.d] = pan.by;
            ui.scroll_with_delta_animation(delta, ScrollAnimation::none());
        }
        if ours || area.unique_id == pan.area {
            return;
        }
    }
}

/// Where a [`ScrollArea`] notes what the areas around it have to show of the
/// focused widget, per viewport.
fn target_key(ctx: &egui::Context) -> Id {
    Id::NULL.with(("shadcn_egui::scroll_area::target", ctx.viewport_id()))
}

/// Tells the areas around that `target` stands for the widget `id`.
fn hand_target(ctx: &egui::Context, id: Id, target: Rect) {
    let note = (ctx.cumulative_pass_nr(), id, target);
    let key = target_key(ctx);
    ctx.data_mut(|d| d.insert_temp(key, note));
}

/// What an area inside told in this pass with [`hand_target`].
fn handed_target(ctx: &egui::Context, id: Id) -> Option<Rect> {
    let key = target_key(ctx);
    let (pass, of, target) = ctx.data(|d| d.get_temp::<(u64, Id, Rect)>(key))?;
    (pass == ctx.cumulative_pass_nr() && of == id).then_some(target)
}

/// Gives the widget of `response` the focus and leaves every
/// [`ScrollArea`] around it where it is, as the browser's
/// `focus({ preventScroll: true })`. Focus from [`egui::Response::request_focus`]
/// scrolls a widget that is not fully in view to the centre of its area.
///
/// Call it in the pass that moves the focus, inside the area or after it.
/// It holds for that one move: when the focus comes back later, by Tab or
/// `request_focus`, the area scrolls again.
///
/// A popover with a field of its own takes the focus from its trigger.
/// This one gives it back when a key closes it, and the page stays, also
/// where the trigger is partly scrolled out of view:
///
/// ```
/// use shadcn_egui::components::button::Button;
/// use shadcn_egui::components::input::Input;
/// use shadcn_egui::components::popover::Popover;
/// use shadcn_egui::components::scroll_area::focus_without_scroll;
///
/// fn search(ui: &mut egui::Ui, text: &mut String) {
///     let trigger = ui.add(Button::new("Search"));
///     let popup = egui::Popup::default_response_id(&trigger);
///     let was_open = egui::Popup::is_id_open(ui.ctx(), popup);
///     Popover::new(&trigger).show(|ui| {
///         ui.add(Input::new(text)).request_focus();
///     });
///     let closed = was_open && !egui::Popup::is_id_open(ui.ctx(), popup);
///     // A click outside leaves the focus to what it hit.
///     if closed && !ui.input(|i| i.pointer.any_click()) {
///         focus_without_scroll(&trigger);
///     }
/// }
/// ```
pub fn focus_without_scroll(response: &egui::Response) {
    let ctx = &response.ctx;
    response.request_focus();
    let (key, pass) = (no_scroll_key(ctx), ctx.cumulative_pass_nr());
    ctx.data_mut(|d| d.insert_temp(key, (response.id, pass)));
}

/// Where [`focus_without_scroll`] notes the widget and the pass, per
/// viewport: egui counts passes per viewport.
fn no_scroll_key(ctx: &egui::Context) -> Id {
    Id::NULL.with((
        "shadcn_egui::scroll_area::focus_without_scroll",
        ctx.viewport_id(),
    ))
}

/// Whether [`focus_without_scroll`] gave the widget `id` the focus in this
/// pass, or in the last one: called after the area has ended, the area sees
/// the focus one pass later. The note stays, as nested areas both read it.
fn focused_without_scroll(ctx: &egui::Context, id: Id) -> bool {
    let (key, pass) = (no_scroll_key(ctx), ctx.cumulative_pass_nr());
    ctx.data(|d| d.get_temp::<(Id, u64)>(key))
        .is_some_and(|(noted, at)| noted == id && (at..=at + 1).contains(&pass))
}

/// Whether the pointer pressed or released the widget `id` in this pass,
/// as it does when it gives the widget focus: a button on the press, some
/// egui widgets on the click.
fn pressed_in_pass(ctx: &egui::Context, id: Id) -> bool {
    ctx.input(|i| i.pointer.any_pressed() || i.pointer.any_released())
        && ctx
            .read_response(id)
            .is_some_and(|r| r.interact_pointer_pos().is_some())
}

/// Whether Page Up, Page Down, Home and End are for the focused widget `id` or
/// an open popup, and not for the list around it. The crate's widgets take the
/// keys they use out of the input; egui's text fields only read them, and a
/// popup may come later in the pass.
fn keeps_page_keys(ctx: &egui::Context, id: Id) -> bool {
    egui::text_edit::TextEditState::load(ctx, id).is_some() || egui::Popup::is_any_open(ctx)
}

/// The bar of the area `area` along the axis `d`.
fn bar_id(area: Id, d: usize) -> Id {
    area.with(("shadcn_egui::scroll_area::bar", d))
}

/// The Tab stop of the area with this id ([`ScrollAreaOutput::id`]).
pub(crate) fn stop_id(area: Id) -> Id {
    area.with("shadcn_egui::scroll_area::viewport")
}

/// Whether the user holds a bar of the area with this id
/// ([`ScrollAreaOutput::id`]).
pub(crate) fn bar_held(ctx: &egui::Context, area: Id) -> bool {
    (0..2).any(|d| ctx.is_being_dragged(bar_id(area, d)))
}

/// One pass of a fling, as egui's kinetic scrolling: moves `offset` and slows
/// `vel`. Returns whether it still ran.
fn coast(
    vel: &mut f32,
    offset: &mut f32,
    dt: f32,
    kinetic: egui::style::KineticScrollStyle,
) -> bool {
    let decay = kinetic.decay_time;
    let left = vel.abs() * decay;
    if left < kinetic.stop_distance || !left.is_finite() {
        *vel = 0.0;
        return false;
    }
    let next = *vel * (-dt / decay).exp();
    *offset += decay * (*vel - next);
    *vel = next;
    true
}

impl ScrollArea {
    fn new(direction: Vec2b) -> Self {
        Self {
            area: egui::ScrollArea::new(direction),
            direction,
            salt: IdSalt::new("scroll_area"),
            stick_to_bottom: false,
            shrink: Vec2b::TRUE,
            variant: ScrollAreaVariant::Default,
            list: None,
        }
    }

    /// Scrolls up and down: upstream's default `orientation="vertical"`.
    #[inline]
    pub fn vertical() -> Self {
        Self::new(Vec2b::new(false, true))
    }

    /// Scrolls left and right: `orientation="horizontal"`.
    #[inline]
    pub fn horizontal() -> Self {
        Self::new(Vec2b::new(true, false))
    }

    /// Scrolls both ways: `orientation="both"`.
    #[inline]
    pub fn both() -> Self {
        Self::new(Vec2b::TRUE)
    }

    /// The widest the area grows, as egui's `max_width`.
    #[inline]
    pub fn max_width(mut self, width: f32) -> Self {
        self.area = self.area.max_width(width);
        self
    }

    /// The tallest the area grows, as egui's `max_height`.
    #[inline]
    pub fn max_height(mut self, height: f32) -> Self {
        self.area = self.area.max_height(height);
        self
    }

    /// Per axis, whether the area shrinks to content smaller than the room
    /// it has, as egui's `auto_shrink` (default: both).
    #[inline]
    pub fn auto_shrink(mut self, shrink: impl Into<Vec2b>) -> Self {
        self.shrink = shrink.into();
        self.area = self.area.auto_shrink(self.shrink);
        self
    }

    /// Keeps the area scrolled to the bottom while new content comes in,
    /// as egui's `stick_to_bottom`: scrolling up lets go, scrolling back
    /// to the bottom sticks again.
    #[inline]
    pub fn stick_to_bottom(mut self, stick: bool) -> Self {
        self.stick_to_bottom = stick;
        self
    }

    /// A source for the area's id where two areas share a `Ui`, as egui's
    /// `id_salt`; the default salt is `"scroll_area"`, egui's.
    #[inline]
    pub fn id_salt(mut self, salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        // `IdSalt::new` hashes `&salt` as `salt`: egui gets the same id.
        self.salt = IdSalt::new(&salt);
        self.area = self.area.id_salt(salt);
        self
    }

    /// An app variant ([`ScrollAreaVariant::app`]).
    #[inline]
    pub fn variant(mut self, v: impl Into<ScrollAreaVariant>) -> Self {
        self.variant = v.into();
        self
    }

    /// Shows the area with `add_contents` in it, as egui's `show`.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> ScrollAreaOutput<R> {
        self.run(ui, |area, ui, scan| {
            area.show(ui, |ui| scan.content(ui, add_contents))
        })
    }

    /// Shows only the rows of `total_rows` (each `row_height_sans_spacing`
    /// tall, plus the item spacing) that are in view, as egui's
    /// `show_rows`: `add_contents` gets their range.
    pub fn show_rows<R>(
        self,
        ui: &mut Ui,
        row_height_sans_spacing: f32,
        total_rows: usize,
        add_contents: impl FnOnce(&mut Ui, std::ops::Range<usize>) -> R,
    ) -> ScrollAreaOutput<R> {
        self.run(ui, |area, ui, scan| {
            area.show_rows(ui, row_height_sans_spacing, total_rows, |ui, rows| {
                scan.content(ui, |ui| add_contents(ui, rows))
            })
        })
    }

    /// egui's touch drag and fling, which its area runs only in an
    /// enabled `Ui`, for an area in a disabled one: run before the content,
    /// as egui runs it, so a nested area's pan lies above it, and moves
    /// `offset`, which egui's area then takes, so the content moves in this
    /// pass. Returns whether it moved the offset. As egui 0.37's
    /// `AxisPhysics` without its rubber band (see [`ScrollArea::run`]):
    /// the content follows the finger, the release leaves the pointer's
    /// speed, and the fling decays exponentially (`decay_time`) until
    /// less than `stop_distance` of it is left.
    #[allow(clippy::too_many_arguments)]
    fn touch_pan(
        &self,
        ui: &Ui,
        id: Id,
        touch: bool,
        mem: &mut Memory,
        offset: &mut Vec2,
        enabled_ui: &mut Option<Ui>,
        make_enabled_ui: impl FnOnce(&Ui) -> Ui,
    ) -> bool {
        let ctx = ui.ctx();
        let start = *offset;
        let rect = mem.pan_rect.filter(|_| touch);
        let resp = rect.map(|rect| {
            enabled_ui
                .get_or_insert_with(|| make_enabled_ui(ui))
                .interact(rect, id.with(PAN), Sense::DRAG)
        });
        if resp.as_ref().is_some_and(|r| r.dragged()) {
            let delta = ctx.input(|i| i.pointer.delta());
            for d in 0..2 {
                if self.direction[d] {
                    offset[d] -= delta[d];
                }
            }
            mem.pan_vel = Vec2::ZERO;
        } else if let Some(resp) = resp {
            if resp.drag_stopped() {
                // The offset runs against the pointer.
                mem.pan_vel = -(self.direction.to_vec2() * ctx.input(|i| i.pointer.velocity()));
            }
            let dt = ctx.input(|i| i.stable_dt).min(PAN_MAX_DT);
            let kinetic = ui.spacing().scroll.kinetic;
            for d in 0..2 {
                if coast(&mut mem.pan_vel[d], &mut offset[d], dt, kinetic) {
                    ctx.request_repaint();
                }
            }
        }
        *offset != start
    }

    /// A touch pan mostly along an axis this area has nothing to scroll on
    /// goes to the nearest area around it that has, as in the browser; egui
    /// gives a drag to the innermost area only. Leaves the way of the other
    /// area's content, its fling included, for [`hand_pan`].
    ///
    /// Tells whether the pan of this pass is such a one. If the other area
    /// turns out not to move, the pan is this area's again, and the finger's
    /// way it missed is told too.
    fn pass_on(&self, ui: &Ui, drag: Id, mem: &mut Memory) -> (bool, Vec2) {
        let ctx = ui.ctx();
        let dragged = ctx.is_being_dragged(drag);
        let held = dragged || ctx.drag_stopped_id() == Some(drag);
        let (pressed, delta, velocity, dt, way) = ctx.input(|i| {
            let p = &i.pointer;
            let way = p.press_origin().zip(p.latest_pos());
            let way = way.map_or(Vec2::ZERO, |(from, to)| to - from);
            let dt = i.stable_dt.min(PAN_MAX_DT);
            (p.any_pressed(), p.delta(), p.velocity(), dt, way)
        });
        // A new touch ends the last pan and its fling.
        if (pressed && (!dragged || ctx.drag_started_id() == Some(drag)))
            || (!held && matches!(mem.pan, Some(Pan::Own | Pan::End)))
        {
            mem.pan = None;
        }
        if pressed && ui.is_enabled() {
            mem.pan_vel = Vec2::ZERO;
        }
        let slop = ctx.options(|o| o.input_options.max_click_dist);
        if dragged && matches!(mem.pan, None | Some(Pan::End)) && way.length() > slop {
            let d = usize::from(way.y.abs() >= way.x.abs());
            let area = (!mem.too_large[d]).then(|| pan_target(ui, d, way[d]));
            let none = if mem.too_large[d] { Pan::Own } else { Pan::End };
            mem.pan = Some(area.flatten().map_or(none, |(area, ours)| {
                Pan::Around(Passed {
                    area: area.unique_id,
                    d,
                    ours,
                    sure: false,
                    was: area.max_rect.min[d],
                    asked: false,
                    still: 0,
                    // The content follows the finger from where it went down.
                    owed: way[d] - delta[d],
                    missed: Vec2::ZERO,
                    vel: Vec2::ZERO,
                })
            }));
        }
        let Some(Pan::Around(mut p)) = mem.pan else {
            return (false, Vec2::ZERO);
        };
        let d = p.d;
        let own = dragged.then_some(Pan::Own);
        let same = ui.stack().iter().find(|s| s.unique_id == p.area);
        let same = same.filter(|s| overflowing(ui, s, d).is_some());
        let toward = if held { way[d] } else { p.vel[d] };
        let area = same.map(|s| (s, p.ours));
        let Some((area, ours)) = area.or_else(|| pan_target(ui, d, toward)) else {
            mem.pan = own;
            return (false, if held { p.missed } else { Vec2::ZERO });
        };
        let (pixel, at) = (ctx.pixels_per_point().recip(), area.max_rect.min[d]);
        if area.unique_id != p.area {
            (p.area, p.ours, p.was) = (area.unique_id, ours, at);
            (p.sure, p.asked) = (false, false);
        }
        let moved = (at - p.was).abs() > pixel / 2.0;
        p.was = at;
        p.sure |= moved;
        p.still = p.still.saturating_add(1) * u8::from(p.asked && !moved);
        if p.still > 1 && !(p.sure && held) {
            // One that did move is at its end: only its fling ends.
            if p.sure {
                (p.vel, p.missed) = (Vec2::ZERO, Vec2::ZERO);
            }
            mem.pan = own;
            mem.pan_vel = -(self.direction.to_vec2() * p.vel);
            return (false, p.missed);
        }
        if dragged {
            p.owed += delta[d];
            p.missed += delta;
        } else if held {
            p.vel = velocity;
        }
        let mut by = std::mem::take(&mut p.owed);
        let kinetic = ui.spacing().scroll.kinetic;
        let coasts = coast(&mut p.vel[d], &mut by, dt, kinetic);
        if !p.sure && !p.ours {
            // A pixel asks: if the area does not scroll this way, egui gives
            // it to one that comes later in the pass.
            let ask = if p.asked { 0.0 } else { pixel.copysign(by) };
            (p.owed, by) = (by - ask, ask);
        }
        p.asked = !p.sure || by.abs() >= pixel;
        let (pass, area, key) = (ctx.cumulative_pass_nr(), p.area, pan_key(ctx));
        ctx.data_mut(|data| data.insert_temp(key, Handed { pass, area, d, by }));
        if coasts || !p.sure {
            ctx.request_repaint();
        }
        mem.pan = (dragged || coasts || !p.sure).then_some(Pan::Around(p));
        (held, Vec2::ZERO)
    }

    fn run<R>(
        self,
        ui: &mut Ui,
        show: impl FnOnce(egui::ScrollArea, &mut Ui, &mut Scan) -> ScrollAreaOutput<R>,
    ) -> ScrollAreaOutput<R> {
        let ctx = ui.ctx().clone();
        let id = ui.make_persistent_id(self.salt);
        let mem_id = id.with("shadcn_egui::scroll_area");
        let mut mem: Memory = ctx.data(|d| d.get_temp(mem_id)).unwrap_or_default();
        let touch = ctx.input(|i| i.has_touch_screen());

        // A scroller `<div>` has no disabled state: inside `<fieldset
        // disabled>` it stays a Tab stop and scrolls by keys, wheel, thumb
        // and touch, while the controls in it are disabled. egui gives a
        // disabled `Ui` no focus, drag or wheel, so the area takes that
        // input through an enabled `Ui` on the same layer and clip, made
        // only where there is something to scroll.
        let make_enabled_ui = |ui: &Ui| {
            Ui::new(
                ctx.clone(),
                id.with("shadcn_egui::scroll_area::input"),
                UiBuilder::new()
                    .layer_id(ui.layer_id())
                    .max_rect(ui.clip_rect())
                    .accessibility_parent(ui.unique_id()),
            )
        };
        let mut enabled_ui = None;
        let state = egui::scroll_area::State::load(&ctx, id);
        let mut start = mem
            .offset
            .take()
            .or(state.map(|s| s.unclamped_offset()))
            .unwrap_or_default();
        let mut panned = false;
        // The widget that takes the pan: egui's, or this area's own.
        let drag = id.with(if ui.is_enabled() { "area" } else { PAN });
        let (passes_on, missed) = self.pass_on(ui, drag, &mut mem);
        for d in 0..2 {
            let before = start[d];
            if mem.too_large[d] {
                start[d] -= missed[d];
            }
            // The fling that came back; egui takes none for its area.
            if ui.is_enabled() {
                let dt = ctx.input(|i| i.stable_dt).min(PAN_MAX_DT);
                let kinetic = ui.spacing().scroll.kinetic;
                if coast(&mut mem.pan_vel[d], &mut start[d], dt, kinetic) {
                    ctx.request_repaint();
                }
            }
            if start[d] != before {
                panned = true;
                mem.list.user_moved |= d == 1;
            }
        }
        if let Some(rect) = mem.pan_rect.filter(|_| passes_on) {
            // It takes nothing in this pass, but a finger that goes down in the
            // next one has to find it.
            let input = if ui.is_enabled() {
                &*ui
            } else {
                enabled_ui.get_or_insert_with(|| make_enabled_ui(ui))
            };
            input.interact(rect, drag, Sense::DRAG);
        }
        if !ui.is_enabled() && state.is_some() && !passes_on {
            let before = start.y;
            panned |= self.touch_pan(
                ui,
                id,
                touch,
                &mut mem,
                &mut start,
                &mut enabled_ui,
                make_enabled_ui,
            );
            mem.list.user_moved |= start.y != before;
        }
        let focus_id = stop_id(id);
        let mut stretch = Stretch::default();
        let mut reset = false;
        let mut list_stop = None;
        if let Some(list) = &self.list {
            (stretch.rows, reset) = mem.list.lay_stretch(
                list,
                state.as_ref(),
                &mut start.y,
                &mut mem.pan_vel.y,
                ui.spacing().item_spacing.y,
            );
            stretch.base = mem.list.base.unwrap_or_default();
            stretch.offset = start.y;
            stretch.user_input = std::mem::take(&mut mem.list.user_moved);
            if reset {
                egui::scroll_area::State::default().store(&ctx, id);
            }
            // A Tab stop before the rows, as the browser has the scroller
            // before its content; so with the size of the last pass, where
            // the area is in this one.
            let height = list.count as f64 * f64::from(list.row_height);
            let view = mem
                .list
                .view
                .filter(|r| height.round() > f64::from(r.height().round()));
            if let Some(view) = view {
                if !ui.is_enabled() && enabled_ui.is_none() {
                    enabled_ui = Some(make_enabled_ui(ui));
                }
                let input = enabled_ui.as_ref().unwrap_or(ui);
                let corner = ui.available_rect_before_wrap().min;
                let view = Rect::from_min_size(corner, view.size());
                let focused = ctx.memory(|m| m.has_focus(focus_id));
                let resp = input.interact(view, focus_id, Sense::FOCUSABLE);
                // egui takes the focus away on a click that hits something
                // above the stop, as the content is here. Tab takes it too.
                let press = ctx.input(|i| i.pointer.any_pressed() || i.pointer.any_click());
                let taken = focused && press && !ctx.memory(|m| m.has_focus(focus_id));
                if taken && input.rect_contains_pointer(view) {
                    resp.request_focus();
                }
                list_stop = Some(resp);
            }
        }
        let mut area = self.area;
        if reset || panned || state.is_some_and(|s| s.unclamped_offset() != start) {
            area = area.scroll_offset(start);
        }

        let area = area
            // An offset this area set in the last pass is the user's
            // scroll, which egui's stick-to-end would undo.
            .stick_to_bottom(self.stick_to_bottom && !mem.moved && !panned)
            // bits' bars lie over the viewport and take no room.
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
            .content_margin(Margin::ZERO)
            // The browser scrolls by dragging the content only on touch.
            .scroll_source(ScrollSource {
                scroll_bar: false,
                drag: if passes_on {
                    DragScroll::Never
                } else {
                    DragScroll::OnTouch
                },
                mouse_wheel: true,
            });
        let mut scan = Scan {
            before: mem.focused,
            fade: ui.spacing().scroll.fade,
            kinetic: ui.spacing().scroll.kinetic,
            direction: self.direction,
            origin: ui.available_rect_before_wrap().min,
            stretch,
            ..Scan::default()
        };
        // egui extras upstream lacks: fades over a scrolled edge, and a
        // rubber band past the edge on touch and trackpad. Chrome's
        // scroller stops at its edge (conformance 1: egui decides no
        // behaviour).
        ui.spacing_mut().scroll.fade.strength = 0.0;
        ui.spacing_mut().scroll.kinetic.rubber_band = false;
        let out = show(area, ui, &mut scan);
        hand_pan(ui);
        ui.spacing_mut().scroll.fade = scan.fade;
        ui.spacing_mut().scroll.kinetic = scan.kinetic;
        debug_assert_eq!(out.id, id, "the crate's area id is egui's");
        mem.focused = scan.focused;

        let t = Theme::current(&ctx);
        let v = t.resolve(self.variant);
        let bar = [v.part(
            &t.style,
            |_, s| &s.scroll_area_scrollbar,
            |r| &r.scroll_area_scrollbar,
        )];
        let thumb = [v.part(
            &t.style,
            |_, s| &s.scroll_area_thumb,
            |r| &r.scroll_area_thumb,
        )];
        let viewport = [v.part(
            &t.style,
            |_, s| &s.scroll_area_viewport,
            |r| &r.scroll_area_viewport,
        )];
        // egui's `inner_rect` is the room before the area shrinks to
        // its content; the viewport is what it allocates in the end.
        let inner = {
            let mut size = out.inner_rect.size();
            for d in 0..2 {
                size[d] = match (self.direction[d], self.shrink[d]) {
                    (true, true) => size[d].min(out.content_size[d]),
                    (true, false) => size[d],
                    (false, true) => out.content_size[d],
                    (false, false) => size[d].max(out.content_size[d]),
                };
            }
            Rect::from_min_size(out.inner_rect.min, size)
        };
        let max_scroll = (out.content_size - inner.size()).max(Vec2::ZERO);
        // bits compares the viewport's whole-pixel `offsetHeight` with its
        // `scrollHeight`: sub-pixel overflow shows no bar.
        let overflows =
            |d: usize| self.direction[d] && out.content_size[d].round() > inner.size()[d].round();
        let overflow = [overflows(0), overflows(1)];
        let shown_offset = out.state.clamped_offset();
        let mut offset = shown_offset;
        // Of a list: the points above the stretch, and the whole scroll way.
        let whole = self.list.map(|list| {
            let shown = stretch.offset.clamp(0.0, max_scroll.y);
            // A drag, a fling, the wheel and a scroll target move egui's
            // offset for the next pass. While it goes to a target, the user
            // counts from the pass after the one that took the target away.
            mem.list.user_moved = shown_offset.y != shown
                && (reset || !state.as_ref().is_some_and(list::target_pending));
            let first = start.clamp(Vec2::ZERO, max_scroll);
            let moved = [shown_offset.x != first.x, shown_offset.y != first.y];
            let held = ctx.is_being_dragged(id.with("area"));
            mem.list.go_on(ui, moved, held, &mut offset);
            mem.list.end_pass(&ctx, &list, inner)
        });
        let before_input = offset;

        // The next pass's touch pan, where egui's would be: the viewport
        // after auto-shrink, while the content is too large for it.
        let too_large = |d: usize| self.direction[d] && inner.size()[d] < out.content_size[d];
        mem.too_large = Vec2b::new(too_large(0), too_large(1));
        mem.pan_rect = mem.too_large.any().then_some(inner);

        // Viewport focus and bars of a disabled `Ui` (see above).
        if !ui.is_enabled() && enabled_ui.is_none() && (overflow[0] || overflow[1]) {
            enabled_ui = Some(make_enabled_ui(ui));
        }
        let input = enabled_ui.as_ref().unwrap_or(ui);
        if !ui.is_enabled() && input.rect_contains_pointer(inner) {
            // egui's wheel step, which its area skips in a disabled `Ui`
            // (egui 0.37 `AxisPhysics::wheel` without a rubber band: the
            // offset stops at the edge, and a delta it cannot use goes on
            // to a parent area).
            let only =
                ui.style().always_scroll_the_only_direction && self.direction.x != self.direction.y;
            for d in 0..2 {
                if !self.direction[d] {
                    continue;
                }
                let delta = ctx.input(|i| {
                    let v = i.smooth_scroll_delta();
                    if only {
                        v.x + v.y
                    } else {
                        v[d]
                    }
                });
                if (offset[d] > 0.0 && delta > 0.0) || (offset[d] < max_scroll[d] && delta < 0.0) {
                    offset[d] -= delta;
                    // A parent area does not scroll by it too.
                    ctx.input_mut(|i| {
                        if only {
                            i.smooth_scroll_delta = Vec2::ZERO;
                        } else {
                            i.smooth_scroll_delta[d] = 0.0;
                        }
                    });
                }
            }
        }

        // Keyboard: a Tab stop where the area overflows and holds nothing
        // focusable (Chrome's focusable scrollers). A list has its own.
        let own_stop = (overflow[0] || overflow[1]) && !scan.focusable && whole.is_none();
        let stop = if own_stop {
            Some(input.interact(inner, focus_id, Sense::FOCUSABLE))
        } else {
            list_stop
        };
        let page = inner.height() * PAGE_SHARE;
        let own_focus = stop.as_ref().is_some_and(|resp| resp.has_focus());
        if let Some(resp) = stop {
            // A scroller `<div>` has no disabled state.
            ctx.accesskit_node_builder(resp.id, |node| {
                node.set_role(egui::accesskit::Role::ScrollView);
                node.clear_disabled();
            });
            if own_focus {
                ctx.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        focus_id,
                        egui::EventFilter {
                            horizontal_arrows: self.direction.x,
                            vertical_arrows: self.direction.y,
                            ..Default::default()
                        },
                    )
                });
                let keys = ctx.input_mut(|i| {
                    let mut n = |m: Modifiers, k: Key| i.count_and_consume_key(m, k) as f32;
                    let none = Modifiers::NONE;
                    // A pattern without Shift matches a shifted key too:
                    // Shift+Space is taken first.
                    let shift_space = n(Modifiers::SHIFT, Key::Space);
                    [
                        (n(none, Key::ArrowRight) - n(none, Key::ArrowLeft)) * LINE_STEP,
                        (n(none, Key::ArrowDown) - n(none, Key::ArrowUp)) * LINE_STEP
                            + (n(none, Key::Space) - shift_space) * page,
                    ]
                });
                for d in 0..2 {
                    if self.direction[d] {
                        offset[d] += keys[d];
                    }
                }
            }
            let st = interaction_state(&t, &resp, v.bits());
            RecipeBox::resolve(&ctx, &t, &viewport, st)
                .transitioned(&ctx, focus_id, &viewport, st)
                .paint(&part_painter(ui, focus_id, &[&viewport[..]], st), inner);
        }
        // In a list also from a widget in it, as in the browser.
        let from_content = whole.is_some()
            && overflow[1]
            && scan.focused.is_some_and(|id| !keeps_page_keys(&ctx, id));
        if own_focus || from_content {
            let [pages, home, end] = ctx.input_mut(|i| {
                let mut n = |k: Key| i.count_and_consume_key(Modifiers::NONE, k) as f32;
                [n(Key::PageDown) - n(Key::PageUp), n(Key::Home), n(Key::End)]
            });
            if self.direction.y {
                offset.y += pages * page;
                // The ends of a list are not those of its stretch.
                if home > 0.0 {
                    match whole {
                        Some(_) => mem.list.jump = Some(0.0),
                        None => offset.y = 0.0,
                    }
                }
                if end > 0.0 {
                    match whole {
                        Some(_) => mem.list.jump = Some(f64::INFINITY),
                        None => offset.y = max_scroll.y,
                    }
                }
            }
        }

        // Visibility: bits' `type="hover"`.
        let now = ctx.input(|i| i.time);
        let bar_id = |d: usize| bar_id(id, d);
        let dragging = ctx.is_being_dragged(bar_id(0)) || ctx.is_being_dragged(bar_id(1));
        // A thumb drag counts as hovering, so a drag released outside
        // hides the bar 600 ms after its end.
        if ui.rect_contains_pointer(inner) || dragging {
            mem.hovered_at = Some(now);
        }
        let since = mem.hovered_at.map_or(f64::INFINITY, |at| now - at);
        if since > 0.0 && since < HIDE_DELAY {
            ctx.request_repaint_after_secs((HIDE_DELAY - since) as f32);
        }
        let hover = since < HIDE_DELAY;
        let shown = [overflow[0] && hover, overflow[1] && hover];

        let states = [
            t.state(&ctx, v.bits().or(State::HORIZONTAL)),
            t.state(&ctx, v.bits().or(State::VERTICAL)),
        ];
        // The bar across each axis: the horizontal bar's height, the
        // vertical bar's width.
        let thickness = [
            pick_len(&bar, |r| &r.height, states[0]),
            pick_len(&bar, |r| &r.width, states[1]),
        ];
        let [bar_height, bar_width] = thickness;
        for d in 0..2 {
            if !shown[d] {
                mem.grab[d] = None;
                continue;
            }
            let st = states[d];
            // bits' corner: each bar stops short of the other while both
            // show.
            let other = if shown[1 - d] { thickness[1 - d] } else { 0.0 };
            let bar_rect = if d == 1 {
                let right = self.list.and_then(|l| l.bar_right);
                let right = right.unwrap_or(inner.right());
                Rect::from_min_max(
                    egui::pos2(right - bar_width, inner.top()),
                    egui::pos2(right, inner.bottom() - other),
                )
            } else {
                Rect::from_min_max(
                    egui::pos2(inner.left(), inner.bottom() - bar_height),
                    egui::pos2(inner.right() - other, inner.bottom()),
                )
            };
            let bar_box = RecipeBox::resolve(&ctx, &t, &bar, st);
            let track = track_rect(&bar_box, &bar, st, bar_rect);
            let len = track.size()[d];
            let whole = whole.filter(|_| d == 1);
            let content = whole.map_or(out.content_size[d], |(_, max)| {
                (max + f64::from(inner.height())) as f32
            });
            let thumb_len = (len * inner.size()[d] / content).max(MIN_THUMB);
            let free = (len - thumb_len).max(0.0);
            let thumb_start = |offset: f32, jump: Option<f64>| {
                if let Some((above, max)) = whole.filter(|&(_, max)| max > 0.0) {
                    let at = jump.unwrap_or(above + f64::from(offset));
                    track.min[d] + (at / max).clamp(0.0, 1.0) as f32 * free // behaviour-ok: share of the scroll way
                } else if max_scroll[d] > 0.0 {
                    track.min[d] + offset.clamp(0.0, max_scroll[d]) / max_scroll[d] * free
                } else {
                    track.min[d]
                }
            };

            // Interacted after the content, so it lies above it, as bits'
            // absolute bar does. A press drags at once (no click sense).
            let resp = input.interact(bar_rect, bar_id(d), Sense::DRAG);
            if let Some(p) = resp.interact_pointer_pos() {
                if resp.drag_started() {
                    let start = thumb_start(offset[d], mem.list.jump);
                    let at = p[d] - start;
                    // bits' `pointerOffset || thumbCenter`.
                    mem.grab[d] = (at > 0.0 && at <= thumb_len).then_some(at);
                }
                if resp.dragged() {
                    let grab = mem.grab[d].unwrap_or(thumb_len / 2.0);
                    // bits' `getScrollPositionFromPointer`.
                    if let Some((_, max)) = whole.filter(|_| free > 0.0) {
                        // A thumb at rest leaves the list alone: a pixel of
                        // the track can stand for many rows.
                        let go = if resp.drag_started() {
                            mem.grab[d].is_none()
                        } else {
                            ctx.input(|i| i.pointer.delta()[d]) != 0.0
                        };
                        if go {
                            let share = f64::from((p[d] - track.min[d] - grab) / free);
                            // The end of the track is that of the list, also
                            // of one that grows until the jump.
                            let at_end = share >= 1.0; // behaviour-ok: the whole track
                            mem.list.jump = Some(if at_end {
                                f64::INFINITY
                            } else {
                                (share * max).max(0.0)
                            });
                        }
                    } else if free > 0.0 {
                        offset[d] = (p[d] - track.min[d] - grab) / free * max_scroll[d];
                    }
                }
            }
            if !resp.dragged() && !resp.drag_started() {
                mem.grab[d] = None;
            }

            if ui.is_rect_visible(bar_rect) {
                bar_box.paint(&part_painter(ui, bar_id(d), &[&bar[..]], st), bar_rect);
                let start = thumb_start(offset[d], mem.list.jump);
                let mut thumb_rect = track;
                thumb_rect.min[d] = start;
                thumb_rect.max[d] = start + thumb_len;
                let thumb_id = bar_id(d).with("thumb");
                RecipeBox::resolve(&ctx, &t, &thumb, st).paint(
                    &part_painter(ui, thumb_id, &[&thumb[..], &bar[..]], st),
                    thumb_rect,
                );
            }
        }

        let offset = offset.clamp(Vec2::ZERO, max_scroll);
        mem.moved = offset != shown_offset || panned;
        if offset != shown_offset {
            mem.offset = Some(offset);
            mem.list.user_moved |= offset.y != before_input.y;
            ctx.request_repaint();
        }
        if mem.list.jump.is_some() {
            ctx.request_repaint();
        }
        ctx.data_mut(|d| d.insert_temp(mem_id, mem));
        out
    }
}

/// The bar's content box: `rect` less its border and padding, where the
/// thumb runs.
fn track_rect(bar_box: &RecipeBox, bar: &[&Recipe], st: State, rect: Rect) -> Rect {
    let [bt, br, bb, bl] = bar_box.border_widths();
    let pad = |f: fn(&Recipe) -> &crate::style::Prop<f32>| pick_len(bar, f, st);
    Rect::from_min_max(
        rect.min + egui::vec2(bl + pad(|r| &r.pad_left), bt + pad(|r| &r.pad_top)),
        rect.max - egui::vec2(br + pad(|r| &r.pad_right), bb + pad(|r| &r.pad_bottom)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{AppVariant, Paint, Role};

    /// An app variant's edit gets `ScrollAreaRecipes` and changes only what
    /// it names.
    #[test]
    fn edit_compiles_and_changes_its_part() {
        const LOUD: AppVariant<ScrollAreaVariant> = ScrollAreaVariant::app("loud");
        let t = Theme::vega().variant(
            LOUD,
            ScrollAreaVariant::Default,
            |r: &mut ScrollAreaRecipes, _| r.scroll_area_thumb.recolor(Role::Border, Role::Primary),
        );
        let v = t.resolve(ScrollAreaVariant::from(LOUD));
        let thumb = v.part(
            &t.style,
            |_, s| &s.scroll_area_thumb,
            |r| &r.scroll_area_thumb,
        );
        assert_eq!(
            thumb.bg.get(State::NONE),
            Some(Paint::Role(Role::Primary, 1.0))
        );
        let bar = v.part(
            &t.style,
            |_, s| &s.scroll_area_scrollbar,
            |r| &r.scroll_area_scrollbar,
        );
        assert_eq!(bar, &*t.style.scroll_area_scrollbar);
    }
}
