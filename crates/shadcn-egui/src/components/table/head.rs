//! A column's heading with a sort button and a filter button.
//!
//! Upstream's Table has neither. Its Data Table guide puts a ghost button with
//! an arrow icon into the head; a filter per column is the crate's own.

use super::row::Kind;
use super::TableRowUi;
use crate::components::button::{Button, ButtonBox, ButtonSize, ButtonVariant};
use crate::components::popover::Popover;
use crate::components::scroll_area::focus_without_scroll;
use crate::components::shared::{content_ui, part_ui};
use crate::components::text::TextLook;
use crate::style::{pick, Prop, Recipe, Rule, TextSize, When};
use crate::Theme;
use egui::accesskit::SortDirection;
use egui::emath::GuiRounding as _;
use egui::{Popup, Rect, Response, TextWrapMode, Ui, UiBuilder, Vec2};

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
/// The table orders and filters nothing. It shows the state that the app
/// gives it and tells what the user asks for; the app picks the next state and
/// changes its rows:
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use shadcn_egui::components::input::Input;
/// use shadcn_egui::components::table::{Column, SortState, Table, TableHead};
///
/// # let (mut method, mut sort) = (String::new(), SortState::Unsorted);
/// # let mut invoices = vec![("PayPal", 150), ("Credit Card", 250)];
/// Table::new()
///     .columns([Column::auto(), Column::auto().align(egui::Align::Max)])
///     .show(ui, |t| {
///         t.header(|r| {
///             TableHead::new("Method")
///                 .show_filter(r, !method.is_empty(), |ui| ui.add(Input::new(&mut method)));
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
    /// filter is `active`. The button is named "Filter" and the head's text.
    ///
    /// It opens a [`Popover`] with what `add` draws; `add` runs only while that
    /// is open. A click outside or Escape closes it, and so does hiding the
    /// column. Escape gives the focus back to the button.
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

        let (part, state) = (r.part, r.state);
        let looks = r.table.looks.clone();
        let layers = looks.text(part, Kind::Head);
        let look = TextLook::resolve(r, &layers, state);
        let line = look.line_height();
        let icons = Theme::current(r.ctx()).icons;
        let [_, pad_right, _, pad_left] = slot.padding;

        // Each part's box, and how far the first and the last one reach out
        // into the cell's padding: their content stands where a plain head's
        // does. The focus ring stays in the cell.
        let into = |padding: f32, inset: f32, b: &ButtonBox| inset.min(padding - b.ring).max(0.0);
        let plain = |icon| {
            Button::new(text.as_str())
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .icon_end(icon)
        };
        let b = plain(icons.sort_none).measure(r);
        let gap = b.gap;
        let mut out = [0.0; 2];
        let (head, head_size) = match sort {
            Some(sort) => {
                let icon = match sort {
                    SortState::Unsorted => icons.sort_none,
                    SortState::Ascending => icons.sort_ascending,
                    SortState::Descending => icons.sort_descending,
                };
                let sides = [
                    into(pad_left, b.inset[0], &b),
                    into(pad_right, b.inset[1], &b),
                ];
                let fixed = |value| Prop {
                    base: None,
                    rules: vec![Rule::important(When::ALWAYS, value)],
                };
                let inherit = Recipe {
                    text_size: Prop::fixed(TextSize::Px(look.size())),
                    line_height: Prop::fixed(line / look.size()),
                    weight: of(pick(&layers, |r| &r.weight, state)),
                    tracking: of(pick(&layers, |r| &r.tracking, state)),
                    uppercase: of(pick(&layers, |r| &r.uppercase, state)),
                    text: of(pick(&layers, |r| &r.text, state)),
                    pad_left: fixed((sides[0] - b.border).max(0.0)),
                    pad_right: fixed((sides[1] - b.border).max(0.0)),
                    ..Recipe::default()
                };
                let button = plain(icon).extra_layer(inherit);
                let measured = button.measure(r);
                out = measured.inset;
                (Some(button), measured.size)
            }
            None => {
                let mode = TextWrapMode::Extend;
                let block = look.layout(r, text.as_str(), mode, f32::INFINITY);
                (None, block.size())
            }
        };
        let filter = filter.map(|(active, add)| {
            let variant = if active {
                ButtonVariant::Secondary
            } else {
                ButtonVariant::Ghost
            };
            let button = Button::new(format!("Filter {text}"))
                .variant(variant)
                .size(ButtonSize::IconSm)
                .icon(icons.filter)
                .has_popup(true);
            let b = button.measure(r);
            out[1] = into(pad_right, b.inset[1], &b);
            (button, b.size, add)
        });

        let boxes = head_size.x + filter.as_ref().map_or(0.0, |f| gap + f.1.x);
        let height = filter.as_ref().map_or(0.0, |f| f.1.y).max(head_size.y);
        let [out_left, out_right] = out;
        let size = Vec2::new(boxes - out_left - out_right, height.max(line));
        let centre = slot.inner.center().y;
        // The box of `size` that begins at `left`, centred in the row.
        let at = |left: f32, size: Vec2| {
            let top = centre - size.y / 2.0; // behaviour-ok: centred
            Rect::from_min_size(egui::pos2(left, top), size)
        };
        let chain = looks.chain(part, Kind::Head);
        let chain: Vec<_> = chain.iter().map(std::slice::from_ref).collect();
        let shown = r.sized_cell(&slot, size, line, |ui| {
            let left = ui.max_rect().left() - out_left;
            let response = match head {
                Some(button) => content_ui(ui, slot.id, &chain, state, |ui| {
                    let builder = UiBuilder::new().id_salt("sort");
                    ui.new_child(builder.max_rect(at(left, head_size)))
                        .add(button)
                }),
                None => part_ui(ui, slot.id, &chain, state, |ui| {
                    let rect = at(left, Vec2::new(head_size.x, line)).round_ui();
                    let builder = UiBuilder::new().id_salt("text");
                    let mut ui = ui.new_child(builder.max_rect(rect));
                    look.label(&mut ui, text.as_str(), TextWrapMode::Extend)
                }),
            };
            let inner = filter.and_then(|(button, size, add)| {
                content_ui(ui, slot.id, &chain, state, |ui| {
                    show_filter_at(ui, at(left + head_size.x + gap, size), button, add)
                })
            });
            (response, inner)
        });
        if let Some(direction) = sort.and_then(direction) {
            r.ctx()
                .accesskit_node_builder(slot.id, |node| node.set_sort_direction(direction));
        }
        output(Some(shown))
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
    add: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let mut child = ui.new_child(UiBuilder::new().id_salt("filter").max_rect(rect));
    // The button's id, before it is drawn: it shows whether its popup is open.
    let popup = child.next_auto_id().with("popup");
    let ctx = ui.ctx().clone();
    let was_open = Popup::is_id_open(&ctx, popup);
    let trigger = child.add(button.expanded(was_open));
    debug_assert_eq!(popup, Popup::default_response_id(&trigger));
    if !was_open && !trigger.clicked() {
        return None;
    }
    let inner = Popover::new(&trigger).show(add);
    let closed = was_open && !Popup::is_id_open(&ctx, popup);
    // A click leaves the focus to what it hit.
    if closed && !ctx.input(|i| i.pointer.any_click()) {
        focus_without_scroll(&trigger);
    }
    inner
}
