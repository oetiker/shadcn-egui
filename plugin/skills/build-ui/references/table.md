# Tables

`shadcn_egui::components::table::Table`. Rows on a server: `remote-table.md`.

## Parts

| Upstream or intent | In the crate |
|---|---|
| `<Table>` | `Table::new().columns([..]).show(ui, \|t\| ..)`, in the order header, rows, footer. Two tables in one `Ui` need `.id_salt(..)` |
| `<TableHeader>`, `<TableHead>` | `t.header(\|r\| ..)` with `r.head(text)` or a `TableHead` per column |
| `<TableRow>`, `<TableCell>` | `t.row().show(\|r\| ..)` with `r.text(text)` or `r.cell(\|ui\| ..)`; `r.cell_span(n, \|ui\| ..)` is `colspan` |
| `<TableFooter>`, `<TableCaption>` | `t.footer(\|r\| ..)`, `.caption(text)` on the table |
| `w-[100px]`, `text-right` on a head | `Column::exact(100.0)`, `Column::auto().align(Align::Max)`: for the head and all cells of the column |
| `w-full` on one column | `Column::remainder()` |
| A column of checkboxes | `Column::checkbox()` |
| `data-state="selected"` | `t.row().selected(is_selected)` |
| A row whose details are open (`aria-expanded`) | `t.row().expanded(is_open)` |
| `onClick` on a row | `t.row().sense(Sense::click()).show(..).response.clicked()`: also a Tab stop, Enter clicks it |
| Sort button in a head (Data Table guide) | `TableHead::new(text).sort(state).show(r).sort_clicked()`; the app picks the next `SortState` and orders its rows |
| Filter for a column (the crate's own) | `TableHead::new(text).show_filter(r, active, \|ui\| ..)` in place of `.show(r)`: a button with a popover; the app filters its rows |
| Hidden and moved columns | `.id(..)` and `.name(..)` on every column, a `TableView` in the app's state, `Table::view(&mut view)`. The code of the rows stays as it is. `Column::hideable(false)` and `Column::movable(false)` rule either out |
| "Columns" menu (Data Table guide) | `ui.add(TableColumnsMenu::new("Columns", &columns, &mut view))`; `.changed()` tells of a change in its list. A drag of a head is `.response.changed()` of `Table::show`: save `view.order()` and `view.hidden()` after either |

## Which rows

| Rows | Call |
|---|---|
| A few | `t.row()` in a loop: draws all, each as high as its cells |
| Many, in memory, that do not change above the view | `t.rows(count, \|row, i\| ..)` |
| Many, in memory, that come and go, as in a live log | `t.rows_by_key(count, \|i\| key, \|row, i\| ..)`: the view and the focus stay with their rows, new ones at the top glide in. A key names its entry for good and is never the index |
| On a server | `t.remote_rows(&mut store, \|row, contents\| ..)`, see `remote-table.md` |

The last three draw the rows in view only and scroll them between the header and
the footer. They take the height that the `Ui` has left, or `Table::height`, which
a table in a vertical scroll area needs. A row keeps the focus when it is scrolled
away: Tab then goes to the nearest row in view, but with a widget in the focused row
it goes to that widget, and the view goes back to it.

## Sort, filter and columns

```rust
use shadcn_egui::components::field::Field;
use shadcn_egui::components::input::Input;
use shadcn_egui::components::table::{
    Column, SortState, Table, TableColumnsMenu, TableHead, TableView,
};

struct Invoices {
    rows: Vec<(String, u32)>,
    sort: SortState,
    /// The text of the filter, empty for all rows.
    number: String,
    view: TableView,
}

impl Invoices {
    fn ui(&mut self, ui: &mut egui::Ui) {
        // The app orders and filters.
        let number = &self.number;
        let mut rows: Vec<_> = self.rows.iter().filter(|r| r.0.contains(number)).collect();
        match self.sort {
            SortState::Unsorted => {}
            SortState::Ascending => rows.sort_by_key(|r| r.1),
            SortState::Descending => rows.sort_by_key(|r| std::cmp::Reverse(r.1)),
        }

        let columns = [
            Column::auto().id("invoice").name("Invoice").hideable(false),
            Column::auto().id("amount").name("Amount").align(egui::Align::Max),
        ];
        let menu = ui.add(TableColumnsMenu::new("Columns", &columns, &mut self.view));
        let table = Table::new().columns(columns).view(&mut self.view).show(ui, |t| {
            t.header(|r| {
                let active = !self.number.is_empty();
                TableHead::new("Invoice").show_filter(r, active, |ui| {
                    // The label is also the input's accessible name.
                    Field::new()
                        .label("Number contains")
                        .show(ui, |ui| ui.add(Input::new(&mut self.number)));
                });
                if TableHead::new("Amount").sort(self.sort).show(r).sort_clicked() {
                    self.sort = match self.sort {
                        SortState::Unsorted => SortState::Ascending,
                        SortState::Ascending => SortState::Descending,
                        SortState::Descending => SortState::Unsorted,
                    };
                }
            });
            for (number, amount) in rows {
                // Always all cells, in the declared order.
                t.row().show(|r| {
                    r.text(number);
                    r.text(format!("${amount}"));
                });
            }
        });
        // By the menu, or by dragging a head.
        if menu.changed() || table.response.changed() {
            // Save `self.view.order()` and `self.view.hidden()`.
        }
    }
}
```

## A live log

```rust
use shadcn_egui::components::badge::Badge;
use shadcn_egui::components::table::{Column, Table};
use std::collections::VecDeque;

struct Entry {
    id: u64,
    level: String,
    text: String,
}

/// The height of a row with a badge.
const LOG_ROW: f32 = 48.0;

/// The newest entry is the first.
fn log(ui: &mut egui::Ui, log: &VecDeque<Entry>) {
    Table::new()
        .columns([Column::exact(100.0), Column::remainder()])
        .row_height(LOG_ROW)
        .height(300.0)
        .show(ui, |t| {
            t.header(|r| {
                r.head("Level");
                r.head("Message");
            });
            t.rows_by_key(
                log.len(),
                |i| log[i].id,
                |row, i| {
                    row.show(|r| {
                        r.cell(|ui| ui.add(Badge::new(&log[i].level)));
                        r.text(&log[i].text);
                    });
                },
            );
        });
}
```

## Limits

- **Equal row heights.** With `rows`, `rows_by_key` and `remote_rows` every row has
  the height of a line of text, or `Table::row_height`. A control
  higher than that needs `Table::row_height`: it is cut off without it, and fails
  an assertion in a debug build. That is a `Button`, `Input`, `Select` or `Avatar`
  in every style, a `Badge` in lyra and mira, a `Kbd` in lyra, mira and luma, and a
  `Switch` in lyra. A `Checkbox`, `Slider`, `Progress`, `Spinner` or icon fits.
- **No column resizing** by the user.
- **No `Select` in a filter**, nor another widget with a popup: opening it closes the
  filter. Use checkboxes, inputs and sliders. Tab out of an open filter closes it too.
- **Touch does not drag heads.** A finger scrolls the table; the columns menu moves
  the columns there, and for the keyboard.
- **Text in a cell's closure:** `ui.label` sits up to a point low and does not take the
  footer's `font-medium`. `TextLook::resolve(ui, &[], State::NONE).label(ui, "Total",
  TextWrapMode::Extend)` matches `r.text`.
- **Text in cells does not wrap**, as upstream; a table wider than its room scrolls
  sideways.
