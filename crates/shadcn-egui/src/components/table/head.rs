//! A column's heading with a sort button and a filter button.
//!
//! Upstream's Table has neither. Its Data Table guide puts a ghost button with
//! an arrow icon into the head; a filter per column is the crate's own.

use super::row::{Kind, Slot};
use super::TableRowUi;
use crate::components::button::{Button, ButtonBox, ButtonSize, ButtonVariant};
use crate::components::popover::{tell_trigger, Popover};
use crate::components::scroll_area::focus_without_scroll;
use crate::components::shared::{content_ui, part_ui, scroll_animation};
use crate::components::text::TextLook;
use crate::kept;
use crate::style::{pick, Prop, Recipe, Rule, State, TextSize, When};
use crate::Theme;
use egui::accesskit::{HasPopup, SortDirection};
use egui::emath::GuiRounding as _;
use egui::{Id, Key, Popup, Rect, Response, TextWrapMode, Ui, UiBuilder, Vec2};

/// How the rows are sorted by a column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortState {
    /// Not by this column.
    #[default]
    Unsorted,
    /// The least value first.
    Ascending,
    /// The greatest value first.
    Descending,
}

/// A column's heading with a button that sorts by the column, one that opens
/// a filter for it, or both. Without them it is a
/// [`TableRowUi::head`].
///
/// In a centred or right-aligned column the text and its buttons are aligned
/// together, as one group. A
/// [`Column::exact`](super::Column::exact) that is too narrow for a head with
/// buttons cuts its text with an ellipsis; one narrower than the buttons alone
/// lets them run over its edge.
///
/// The table orders and filters nothing. It shows the state that the app
/// gives it and tells what the user asks for; the app picks the next state and
/// changes its rows:
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use shadcn_egui::components::field::Field;
/// use shadcn_egui::components::input::Input;
/// use shadcn_egui::components::table::{Column, SortState, Table, TableHead};
///
/// # let (mut method, mut sort) = (String::new(), SortState::Unsorted);
/// # let mut invoices = vec![("PayPal", 150), ("Credit Card", 250)];
/// Table::new()
///     .columns([Column::auto(), Column::auto().align(egui::Align::Max)])
///     .show(ui, |t| {
///         t.header(|r| {
///             TableHead::new("Method").show_filter(r, !method.is_empty(), |ui| {
///                 // The label is also the input's accessible name.
///                 Field::new()
///                     .label("Method contains")
///                     .show(ui, |ui| ui.add(Input::new(&mut method)));
///             });
///             if TableHead::new("Amount").sort(sort).show(r).sort_clicked() {
///                 sort = match sort {
///                     SortState::Ascending => SortState::Descending,
///                     _ => SortState::Ascending,
///                 };
///             }
///         });
///         invoices.sort_by_key(|invoice| invoice.1);
///         if sort == SortState::Descending {
///             invoices.reverse();
///         }
///         for (paid_by, amount) in invoices.iter().filter(|i| i.0.contains(&method)) {
///             t.row().show(|r| {
///                 r.text(*paid_by);
///                 r.text(format!("${amount}"));
///             });
///         }
///     });
/// # });
/// ```
#[derive(Clone, Debug)]
#[must_use = "Call .show(r)"]
pub struct TableHead {
    text: String,
    sort: Option<SortState>,
}

/// What [`TableHead::show`] and [`TableHead::show_filter`] give.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct TableHeadOutput<R = ()> {
    /// The response of the sort button, or of the text of a head without
    /// one. `None` where the column is hidden
    /// ([`Table::view`](super::Table::view)).
    pub response: Option<Response>,
    /// What the filter's closure gave, while the filter is open.
    pub inner: Option<R>,
    sorts: bool,
}

impl<R> TableHeadOutput<R> {
    /// Whether the user asks for another order: by a click, a tap, Enter or
    /// Space on the sort button. Never for a head without
    /// [`TableHead::sort`] or in a hidden column.
    #[inline]
    pub fn sort_clicked(&self) -> bool {
        self.sorts && self.response.as_ref().is_some_and(Response::clicked)
    }
}

impl TableHead {
    /// A head with this text.
    #[inline]
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            sort: None,
        }
    }

    /// Makes the head a button to sort by the column, with an arrow for the
    /// `state` the rows are in. Assistive technology hears the direction with
    /// the column.
    #[inline]
    pub fn sort(mut self, state: SortState) -> Self {
        self.sort = Some(state);
        self
    }

    /// Shows the head as the row's next cell.
    pub fn show(self, r: &mut TableRowUi<'_>) -> TableHeadOutput {
        self.show_parts(r, None::<(bool, fn(&mut Ui))>)
    }

    /// Shows the head with a filter button behind its text, filled while the
    /// filter is `active`. The button is named "Filter" and the head's text;
    /// assistive technology hears `active` as its toggled state.
    ///
    /// It opens a [`Popover`] with what `add` draws; `add` runs only while that
    /// is open. A click outside or Escape closes it and gives the focus back to
    /// the button, unless the click gave it to another control. It also closes
    /// when the button is scrolled wholly out of view, by the table or the page,
    /// and the focus goes to the button without scrolling back. Tab and Shift+Tab
    /// out of it close it and go on from there. Hiding the column closes it too.
    ///
    /// egui keeps one popup open per window, so the filter cannot hold a widget
    /// that opens another: a [`Select`](crate::components::select::Select) in
    /// it would close the filter. Use checkboxes, inputs and sliders.
    pub fn show_filter<R>(
        self,
        r: &mut TableRowUi<'_>,
        active: bool,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> TableHeadOutput<R> {
        self.show_parts(r, Some((active, add)))
    }

    fn show_parts<R>(
        self,
        r: &mut TableRowUi<'_>,
        filter: Option<(bool, impl FnOnce(&mut Ui) -> R)>,
    ) -> TableHeadOutput<R> {
        let Self { text, sort } = self;
        let sorts = sort.is_some();
        let output = |shown: Option<(Response, Option<R>)>| {
            let (response, inner) = shown.unzip();
            TableHeadOutput {
                response,
                inner: inner.flatten(),
                sorts,
            }
        };
        if sort.is_none() && filter.is_none() {
            return output(r.head(text).map(|response| (response, None)));
        }
        let Some(slot) = r.next_slot(Kind::Head, 1) else {
            return output(None);
        };
        let (active, add) = filter.unzip();
        let parts = Parts::fit(r, &slot, &text, sort, active);
        let (size, line) = (parts.size(), parts.look.line_height());
        let (looks, state) = (r.table.looks.clone(), r.state);
        let chain = looks.chain(r.part, Kind::Head);
        let chain: Vec<_> = chain.iter().map(std::slice::from_ref).collect();
        let shown = r.sized_cell(&slot, size, line, parts.grip(), |ui| {
            parts.draw(ui, &slot, &chain, state, active.zip(add))
        });
        if let Some(direction) = sort.and_then(direction) {
            r.ctx()
                .accesskit_node_builder(slot.id, |node| node.set_sort_direction(direction));
        }
        output(Some(shown))
    }
}

/// The parts of a head with buttons, before they are drawn: its size is known
/// without a pass to measure it.
struct Parts<'a> {
    text: &'a str,
    look: TextLook,
    text_width: f32,
    /// Whether the text ends in an ellipsis.
    is_cut: bool,
    /// The text as a button, in a head that sorts.
    sort: Option<Button>,
    /// The size of that button, or else of the text.
    head: Vec2,
    filter: Option<(Button, Vec2)>,
    /// Between the head and the filter's button.
    gap: f32,
    /// How far the first and the last part reach out into the cell's padding:
    /// their content stands where a plain head's does.
    out: [f32; 2],
}

impl<'a> Parts<'a> {
    /// The parts for the cell at `slot`: in an exact column that is too narrow
    /// the text is cut, so that the buttons stay in the cell.
    fn fit(
        r: &TableRowUi<'_>,
        slot: &Slot,
        text: &'a str,
        sort: Option<SortState>,
        active: Option<bool>,
    ) -> Self {
        let parts = Self::new(r, slot, text, sort, active, f32::INFINITY);
        let over = parts.size().x - slot.inner.width();
        if over <= 0.0 || !r.is_exact(slot) {
            return parts;
        }
        let width = (parts.text_width - over).max(0.0);
        Self::new(r, slot, text, sort, active, width)
    }

    /// The parts with a text of `width` at most.
    fn new(
        r: &TableRowUi<'_>,
        slot: &Slot,
        text: &'a str,
        sort: Option<SortState>,
        active: Option<bool>,
        width: f32,
    ) -> Self {
        let looks = r.table.looks.clone();
        let layers = looks.text(r.part, Kind::Head);
        let look = TextLook::resolve(r, &layers, r.state);
        let is_cut = width.is_finite();
        let mode = wrap_mode(is_cut);
        let text_size = look.layout(r, text, mode, width).size();
        let [_, pad_right, _, pad_left] = slot.padding;

        let button = sort_button(text, sort.unwrap_or_default(), r);
        let plain = button.measure(r);
        let mut out = [0.0; 2];
        // Where not even the ellipsis has room.
        let mut head = Vec2::new(text_size.x.min(width), text_size.y);
        let sort = sort.map(|_| {
            let pads = [
                reach(pad_left, plain.inset[0], &plain),
                reach(pad_right, plain.inset[1], &plain),
            ];
            let pads = pads.map(|pad| (pad - plain.border).max(0.0));
            let inherit = text_recipe(&look, &layers, r.state, pads);
            let mut button = button.extra_layer(inherit);
            if is_cut {
                button = button.text_width(width);
            }
            let measured = button.measure(r);
            (out, head) = (measured.inset, measured.size);
            button
        });
        let filter = active.map(|active| {
            let button = filter_button(text, active, r);
            let measured = button.measure(r);
            out[1] = reach(pad_right, measured.inset[1], &measured);
            (button, measured.size)
        });
        Self {
            text,
            look,
            text_width: text_size.x.min(width),
            is_cut,
            sort,
            head,
            filter,
            gap: plain.gap,
            out,
        }
    }

    /// The size of the cell's content.
    fn size(&self) -> Vec2 {
        let filter = self.filter.as_ref().map(|f| f.1);
        let width = self.head.x + filter.map_or(0.0, |size| self.gap + size.x);
        let height = filter.map_or(0.0, |size| size.y).max(self.head.y);
        let [left, right] = self.out;
        Vec2::new(width - left - right, height.max(self.look.line_height()))
    }

    /// Where the filter's button begins, from the left of the content: a drag of
    /// the head starts before it.
    fn grip(&self) -> Option<f32> {
        let filter = self.head.x + self.gap - self.out[0];
        self.filter.as_ref().map(|_| filter)
    }

    /// Draws the parts in the cell's `ui`. Gives the response of the sort button
    /// or the text, and what the open filter's closure gave.
    fn draw<R>(
        self,
        ui: &mut Ui,
        slot: &Slot,
        chain: &[&[&Recipe]],
        state: State,
        filter: Option<(bool, impl FnOnce(&mut Ui) -> R)>,
    ) -> (Response, Option<R>) {
        let left = ui.max_rect().left() - self.out[0];
        let filter_left = left + self.head.x + self.gap;
        // The box of `size` that begins at `left`, centred in the row.
        let at = |left: f32, size: Vec2| {
            let top = slot.inner.center().y - size.y / 2.0; // behaviour-ok: centred
            Rect::from_min_size(egui::pos2(left, top), size)
        };
        let response = if let Some(button) = self.sort {
            content_ui(ui, slot.id, chain, state, |ui| {
                let builder = UiBuilder::new().id_salt("sort");
                ui.new_child(builder.max_rect(at(left, self.head)))
                    .add(button)
            })
        } else {
            part_ui(ui, slot.id, chain, state, |ui| {
                let size = Vec2::new(self.text_width, self.look.line_height());
                let rect = at(left, size).round_ui();
                let builder = UiBuilder::new().id_salt("text");
                let mut ui = ui.new_child(builder.max_rect(rect));
                if self.is_cut {
                    // Where not even the ellipsis has room.
                    let mut clip = ui.clip_rect();
                    clip.max.x = clip.max.x.min(rect.right());
                    ui.set_clip_rect(clip);
                }
                self.look.label(&mut ui, self.text, wrap_mode(self.is_cut))
            })
        };
        let inner = self
            .filter
            .zip(filter)
            .and_then(|((button, size), (active, add))| {
                content_ui(ui, slot.id, chain, state, |ui| {
                    show_filter_at(ui, at(filter_left, size), button, active, add)
                })
            });
        (response, inner)
    }
}

/// How a text is laid out that `is_cut` or has its whole width.
fn wrap_mode(is_cut: bool) -> TextWrapMode {
    if is_cut {
        TextWrapMode::Truncate
    } else {
        TextWrapMode::Extend
    }
}

/// How far the button `b` reaches out into the cell's `padding`, with its
/// content `inset` from its edge. Its focus ring stays in the cell.
fn reach(padding: f32, inset: f32, b: &ButtonBox) -> f32 {
    inset.min(padding - b.ring).max(0.0)
}

/// The head's text as a button, the arrow for `sort` at its end.
fn sort_button(text: &str, sort: SortState, ui: &Ui) -> Button {
    let icons = Theme::current(ui.ctx()).icons;
    let icon = match sort {
        SortState::Unsorted => icons.sort_none,
        SortState::Ascending => icons.sort_ascending,
        SortState::Descending => icons.sort_descending,
    };
    Button::new(text)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Sm)
        .icon_end(icon)
}

/// The button that opens the filter of the head with this text.
fn filter_button(text: &str, active: bool, ui: &Ui) -> Button {
    let variant = if active {
        ButtonVariant::Secondary
    } else {
        ButtonVariant::Ghost
    };
    Button::new(format!("Filter {text}"))
        .variant(variant)
        .size(ButtonSize::IconSm)
        .icon(Theme::current(ui.ctx()).icons.filter)
        .has_popup(true)
}

/// A layer that gives a button the text of the head's `layers`, and the
/// padding `pads` left and right of it.
fn text_recipe(look: &TextLook, layers: &[&Recipe], state: State, pads: [f32; 2]) -> Recipe {
    let fixed = |value| Prop {
        base: None,
        rules: vec![Rule::important(When::ALWAYS, value)],
    };
    let [pad_left, pad_right] = pads;
    Recipe {
        text_size: Prop::fixed(TextSize::Px(look.size())),
        line_height: Prop::fixed(look.line_height() / look.size()),
        weight: of(pick(layers, |r| &r.weight, state)),
        tracking: of(pick(layers, |r| &r.tracking, state)),
        uppercase: of(pick(layers, |r| &r.uppercase, state)),
        text: of(pick(layers, |r| &r.text, state)),
        pad_left: fixed(pad_left),
        pad_right: fixed(pad_right),
        ..Recipe::default()
    }
}

/// `value` for a recipe layer, where there is one.
fn of<T: Copy>(value: Option<T>) -> Prop<T> {
    value.map(Prop::fixed).unwrap_or_default()
}

/// What assistive technology hears; nothing for a column that could be sorted.
fn direction(sort: SortState) -> Option<SortDirection> {
    match sort {
        SortState::Unsorted => None,
        SortState::Ascending => Some(SortDirection::Ascending),
        SortState::Descending => Some(SortDirection::Descending),
    }
}

/// The filter's button on `rect`, and its popover with `add` while it is open.
fn show_filter_at<R>(
    ui: &mut Ui,
    rect: Rect,
    button: Button,
    active: bool,
    add: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let mut child = ui.new_child(UiBuilder::new().id_salt("filter").max_rect(rect));
    let (trigger, inner) = popover_button(&mut child, button, |ui, _| add(ui));
    ui.ctx()
        .accesskit_node_builder(trigger.id, |node| node.set_toggled(active.into()));
    inner
}

/// A `button` and the popover it opens, with `add` while that is open, which
/// gets the button's box. The focus comes back to the button when it closes, as it
/// also does when the button leaves the view. Tab out of it closes it too, and the
/// focus stays where that put it.
pub(super) fn popover_button<R>(
    ui: &mut Ui,
    button: Button,
    add: impl FnOnce(&mut Ui, Rect) -> R,
) -> (Response, Option<R>) {
    // The button's id, before it is drawn: it shows whether its popup is open.
    let popup = ui.next_auto_id().with("popup");
    let ctx = ui.ctx().clone();
    let was_open = Popup::is_id_open(&ctx, popup);
    let trigger = ui.add(button.expanded(was_open));
    debug_assert_eq!(popup, Popup::default_response_id(&trigger));
    let leaves = !ui.is_sizing_pass() && leaves_view(ui, &trigger, popup, was_open);
    let leaves = tab_leaves(&ctx, popup, was_open) || leaves;
    if leaves {
        Popup::close_id(&ctx, popup);
        tell_trigger(&trigger, HasPopup::Dialog, false);
    }
    let inner = (!leaves)
        .then(|| Popover::new(&trigger).show(|ui| add(ui, trigger.rect)))
        .flatten();
    let closed = was_open && !Popup::is_id_open(&ctx, popup);
    return_focus(&trigger, popup, closed);
    (trigger, inner)
}

/// Whether the `trigger` of the `popup`, which `is_open` since an earlier pass, has
/// just left the view. A key can open the popup of a button that has the focus out
/// of view: that brings the button back, until the user scrolls.
fn leaves_view(ui: &Ui, trigger: &Response, popup: Id, is_open: bool) -> bool {
    // Not `Ui::is_rect_visible`, which is false in each pass that egui discards.
    let is_in_view = ui.clip_rect().intersect(trigger.rect).is_positive();
    let was_in_view = kept::with(
        ui.ctx(),
        popup.with("shadcn_egui::table::in_view"),
        |slot: &mut Option<bool>, _, _| slot.replace(is_in_view),
    );
    if !is_in_view && !is_open && trigger.clicked() {
        trigger.scroll_to_me_animation(None, scroll_animation(ui));
    }
    let scrolls = || {
        ui.input(|i| {
            let is_wheel = |e: &egui::Event| matches!(e, egui::Event::MouseWheel { .. });
            i.events.iter().any(is_wheel) || i.pointer.is_decidedly_dragging()
        })
    };
    is_open && !is_in_view && (was_in_view == Some(true) || scrolls())
}

/// Whether Tab or Shift+Tab has taken the focus out of the `popup`, which `is_open`
/// since an earlier pass. egui moves the focus after the pass of the key.
fn tab_leaves(ctx: &egui::Context, popup: Id, is_open: bool) -> bool {
    let key = popup.with("shadcn_egui::table::tab_leaves");
    let waits = ctx.data_mut(|d| d.remove_temp::<()>(key)).is_some();
    if !is_open {
        return false;
    }
    let focused = ctx.memory(|m| m.focused());
    let place = focused.and_then(|id| ctx.read_response(id));
    let is_inside = place.map(|r| r.layer_id.id == popup);
    let waits = match is_inside {
        Some(true) => ctx.input(|i| i.key_pressed(Key::Tab)),
        Some(false) => return waits,
        // On its way, unless a press took it.
        None => waits && !ctx.input(|i| i.pointer.any_pressed()),
    };
    if waits {
        ctx.data_mut(|d| d.insert_temp(key, ()));
    }
    false
}

/// Gives the focus back to the `trigger` one pass after its `popup` `closed`,
/// where nothing has it then: what the press hit keeps it.
fn return_focus(trigger: &Response, popup: Id, closed: bool) {
    let ctx = &trigger.ctx;
    let key = popup.with("shadcn_egui::table::return_focus");
    let pass = ctx.cumulative_pass_nr();
    let noted = ctx.data_mut(|d| d.remove_temp::<u64>(key));
    let waits = noted.is_some_and(|at| at + 1 == pass);
    if !closed && !waits {
        return;
    }
    // A press that came with Escape takes the focus away when it ends.
    let down = ctx.input(|i| i.pointer.any_down());
    if closed || down {
        ctx.data_mut(|d| d.insert_temp(key, pass));
        if !down {
            ctx.request_repaint();
        }
        return;
    }
    let focused = ctx.memory(|m| m.focused());
    let is_inside = |id: Id| {
        ctx.read_response(id)
            .is_some_and(|r| r.layer_id.id == popup)
    };
    if focused.is_none_or(is_inside) {
        focus_without_scroll(trigger);
    }
}
