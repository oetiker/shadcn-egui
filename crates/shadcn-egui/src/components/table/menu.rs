//! The menu that hides, shows and moves the columns of a table.
//!
//! Upstream's Data Table guide has a dropdown menu with a checkbox per column.
//! The crate has no dropdown menu yet, so this is a popover; the buttons that
//! move a column are its own.

use super::head::popover_button;
use super::view::check_ids;
use super::{Column, TableView};
use crate::components::button::{Button, ButtonSize, ButtonVariant};
use crate::components::checkbox::{box_width, Checkbox};
use crate::components::field::{Field, FieldLabel};
use crate::components::scroll_area::{focus_without_scroll, ScrollArea};
use crate::components::shared::{scroll_animation, DEFAULT_SIDE_OFFSET};
use crate::layout;
use crate::style::{pick_len, State};
use crate::Theme;
use egui::{Margin, Rect, Response, Ui, UiBuilder, Vec2, Widget};

/// A button that opens a list of a table's columns: each has a checkbox to show
/// or hide it and two buttons to move it.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use shadcn_egui::components::table::{Column, Table, TableColumnsMenu, TableView};
///
/// // In the app's state.
/// let mut view = TableView::new();
///
/// let columns = [
///     Column::auto().id("invoice").name("Invoice").hideable(false),
///     Column::auto().id("status").name("Status"),
///     Column::auto().id("amount").name("Amount").align(egui::Align::Max),
/// ];
/// let menu = ui.add(TableColumnsMenu::new("Columns", &columns, &mut view));
/// let table = Table::new().columns(columns).view(&mut view).show(ui, |t| {
///     t.row().show(|r| {
///         r.text("INV001");
///         r.text("Paid");
///         r.text("$250.00");
///     });
/// });
/// // The menu, or the drag of a head.
/// if menu.changed() || table.response.changed() {
///     // Save `view.order()` and `view.hidden()`.
/// }
/// # });
/// ```
///
/// The response is the button's, and `changed()` when the user changed the view
/// in the list. The table's own response tells of a column that was dragged.
///
/// Give it the columns and the view that [`Table::view`](super::Table::view)
/// gets. A table drawn before the menu shows a change in the next pass.
///
/// The list has the columns by their [`Column::name`]s, or else their ids, in the
/// order of the view, hidden ones too. One that is not [`Column::hideable`] has no
/// checkbox, and the last column in view cannot be hidden. One that is not
/// [`Column::movable`] has no buttons; those of the others move the column past the
/// next one in view, and are disabled where there is none, where that one is not
/// movable, and for a hidden column. A name that is too long for its row ends in an
/// ellipsis.
///
/// The list stays open over a change. The focus stays with a column that moves,
/// and the list scrolls to it: where the button that has the focus gets disabled,
/// it goes to the other one. With all columns hidden, the first one to show is the
/// last one in view: nothing in its row can be used then, and the focus is lost.
/// The list closes when its button is scrolled wholly out of view, and the focus
/// goes to the button without scrolling back. Tab out of the list closes
/// it too.
///
/// The response is the button's, and tells of a [`changed`](Response::changed)
/// view. For assistive technology the buttons are named "Move", the column and
/// "up" or "down".
#[must_use = "Add it with `ui.add(..)`"]
pub struct TableColumnsMenu<'a> {
    text: String,
    columns: &'a [Column],
    view: &'a mut TableView,
}

/// What the user asks for.
enum Change {
    /// Whether the column is to be hidden.
    Hide(usize, bool),
    Move(Step),
}

/// A press of a button that moves a column.
struct Step {
    column: usize,
    /// The way in the table; in the list it is down.
    right: bool,
    /// The place, as [`TableView::move_column`] counts.
    to: usize,
    pressed: Response,
    /// The column's button for the other way.
    other: Response,
}

impl<'a> TableColumnsMenu<'a> {
    /// A menu for `columns` that changes `view`, behind a button with `text`.
    #[inline]
    pub fn new(text: impl Into<String>, columns: &'a [Column], view: &'a mut TableView) -> Self {
        Self {
            text: text.into(),
            columns,
            view,
        }
    }
}

impl Widget for TableColumnsMenu<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let Self {
            text,
            columns,
            view,
        } = self;
        check_ids(columns);
        let button = Button::new(text)
            .variant(ButtonVariant::Outline)
            .icon_end(Theme::current(ui.ctx()).icons.chevron_down_plain)
            .has_popup(true);
        let (mut trigger, changed) =
            popover_button(ui, button, |ui, at| list(ui, at, columns, view));
        if changed == Some(true) {
            trigger.mark_changed();
            ui.ctx().request_repaint();
        }
        trigger
    }
}

/// The rows of the open menu, whose button is at `trigger`. Tells whether the
/// view changed.
fn list(ui: &mut Ui, trigger: Rect, columns: &[Column], view: &mut TableView) -> bool {
    let t = Theme::current(ui.ctx());
    let panel = [&*t.style.popover_content];
    let st = t.state(ui.ctx(), State::NONE);
    let gap = pick_len(&panel, |r| &r.gap, st);
    let pads = pick_len(&panel, |r| &r.pad_top, st) + pick_len(&panel, |r| &r.pad_bottom, st);
    // The higher one of the rooms above and below the button.
    let window = ui.ctx().content_rect();
    let room = (window.bottom() - trigger.bottom()).max(trigger.top() - window.top());
    let ring = step_button(ui, "", false).measure(ui).ring;
    let mut change = None;
    // The row that has just moved.
    let moved_key = ui.scope_id().with("moved");
    let moved = ui.data_mut(|d| d.remove_temp::<String>(moved_key));
    // egui gives a popup a height of its own at most, however high the window is.
    ui.set_max_height(room);
    ScrollArea::vertical()
        .id_salt("columns")
        .max_height((room - DEFAULT_SIDE_OFFSET - pads).max(0.0))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            // The area cuts what reaches out of it, as the focus ring does.
            let frame = egui::Frame::new().inner_margin(Margin::same(ring.ceil() as i8));
            frame.show(ui, |ui| {
                layout::vstack(ui, gap, |ui| {
                    for c in view.full_order(columns) {
                        // The widgets go with the column when it moves.
                        let id = ui.scope_id().with(("column", columns[c].key()));
                        let shown = ui.scope_builder(UiBuilder::new().scope_id(id), |ui| {
                            change = row(ui, columns, view, c).or(change.take());
                        });
                        if moved.is_some() && moved.as_deref() == columns[c].key() {
                            let rect = shown.response.rect.expand(ring);
                            ui.scroll_to_rect_animation(rect, None, scroll_animation(ui));
                        }
                    }
                });
            });
        });
    let Some(change) = change else {
        return false;
    };
    match change {
        Change::Hide(c, hidden) => {
            if let Some(id) = columns[c].key() {
                view.set_hidden(id, hidden);
            }
        }
        Change::Move(step) => {
            if let Some(id) = columns[step.column].key() {
                view.move_column(columns, id, step.to);
                ui.data_mut(|d| d.insert_temp(moved_key, id.to_owned()));
            }
            // A disabled button gives the focus away.
            let goes_on = view.step(columns, step.column, step.right).is_some();
            if !goes_on && step.pressed.has_focus() {
                focus_without_scroll(&step.other);
            }
        }
    }
    true
}

/// The row of the column `c`. Gives what the user asks for in it.
fn row(ui: &mut Ui, columns: &[Column], view: &TableView, c: usize) -> Option<Change> {
    let column = &columns[c];
    let id = column.key().unwrap_or_default();
    let name = column.title().unwrap_or(id);
    let order = view.screen_order(columns);
    let shows = order.contains(&c);
    if column.is_hideable() {
        let mut on = shows;
        let is_last = shows && order.len() == 1;
        let field = Field::new().horizontal().id_salt("row");
        let shown = field.show(ui, |ui| {
            let checkbox = ui.add_enabled(!is_last, Checkbox::new(&mut on));
            add_name(ui, column, name);
            (checkbox.changed(), steps(ui, columns, view, c, name))
        });
        let (hides, step) = shown.inner;
        return hides.then_some(Change::Hide(c, !on)).or(step);
    }
    // No field: a click on its label would press the first button.
    let t = Theme::current(ui.ctx());
    let field = [&*t.style.field, &*t.style.field_orientation_horizontal];
    let gap = pick_len(&field, |r| &r.gap, t.state(ui.ctx(), State::NONE));
    // As high as a row with buttons, also without them.
    let height = step_button(ui, name, false).measure(ui).size.y;
    let mut step = None;
    layout::space_between(
        ui,
        |ui| {
            ui.spacing_mut().item_spacing.x = gap;
            // The names stand below each other.
            layout::allocate_item_space(ui, Vec2::new(box_width(ui), height));
            add_name(ui, column, name);
        },
        |ui| {
            ui.spacing_mut().item_spacing.x = gap;
            step = steps(ui, columns, view, c, name);
        },
    );
    step
}

/// The `name` of the `column` in the room that its buttons leave.
fn add_name(ui: &mut Ui, column: &Column, name: &str) {
    let mut room = layout::room_width(ui);
    if column.is_movable() {
        let button = step_button(ui, name, false).measure(ui).size.x;
        room -= 2.0 * (ui.spacing().item_spacing.x + button); // behaviour-ok: two buttons
    }
    ui.add(FieldLabel::new(name).text_width(room.max(0.0)));
}

/// The buttons that move the column `c` with this `name`.
fn steps(
    ui: &mut Ui,
    columns: &[Column],
    view: &TableView,
    c: usize,
    name: &str,
) -> Option<Change> {
    if !columns[c].is_movable() {
        return None;
    }
    let steps = [false, true].map(|right| {
        let to = view.step(columns, c, right);
        let button = ui.add_enabled(to.is_some(), step_button(ui, name, right));
        (right, to, button)
    });
    let pressed = steps.iter().position(|step| step.2.clicked())?;
    let (right, to, button) = steps[pressed].clone();
    Some(Change::Move(Step {
        column: c,
        right,
        to: to?,
        pressed: button,
        other: steps[1 - pressed].2.clone(),
    }))
}

/// The button that moves the column with this name one place, which is up in the
/// list and left in the table, or `right` and down.
fn step_button(ui: &Ui, name: &str, right: bool) -> Button {
    let icons = Theme::current(ui.ctx()).icons;
    let (way, icon) = if right {
        ("down", icons.chevron_down_plain)
    } else {
        ("up", icons.chevron_up)
    };
    Button::new(format!("Move {name} {way}"))
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::IconXs)
        .icon(icon)
}
