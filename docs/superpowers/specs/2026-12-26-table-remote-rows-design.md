# Table with remote rows (design)

Date: 2026-12-26
Status: draft, for the maintainer's approval
Branch: `feat/table`

Binding: the API rules (`2026-10-18-api-rules.md`), the conformance rules
(`2026-10-18-conformance.md`), decision D-122 (table), the porting standard
(`plugin/skills/port-component/SKILL.md`). Points marked **(call)** are the
author's, each with its reason; the maintainer can overrule them.

## 1. Intent

The maintainer's apps show tables whose rows live on a server. shadcn's Table
is a set of styled HTML elements; it knows nothing about remote data. The
crate's Table gets shadcn's look and, beyond upstream, works well with a
backend that serves windows of a long list: the client holds the rows near
the screen, the scroll bar shows the place in the whole list, and rows that
arrive never make the screen jump.

Words: **index** = the 0-based place of a row in the list; **key** = the
row's identity, chosen by the app; **window** = the rows the client holds;
**drawn rows** = the rows laid out in this pass; **store** = `RemoteRows`.

### 1.1 Goals

- shadcn's Table in all seven styles, light and dark, from generated recipes.
- A body that draws only the visible rows, for local and for remote data, with
  1'000'000 rows as smooth as 100.
- Local data is a full citizen: small tables row by row, long lists windowed, with
  the same look, scrolling, keys and no-jump behaviour as remote rows.
- Sort state, column filters, hidden columns and column order are presented by the
  widget; the app acts on them.
- A store that decides what to fetch, takes answers and changes, and holds a
  bounded number of rows. An app writes only the transport.
- `egui_extras` tables under a shadcn theme lose egui's stripes and take
  shadcn's lines and fills.
- No new dependency.

### 1.2 Non-goals

- Transport, serialisation, async, threads: the app owns them.
- The data work: Table never sorts, filters or pages rows, local or remote. It
  shows the state the app gives it and reports what the user asks for (3.4).
- Paging controls (upstream's Pagination) and column resizing.
- Rows of different heights in a windowed body.
- Backends that cannot give a row count (cursor only).
- Date or letter labels on the scroll bar.
- Virtual columns.

### 1.3 Anti-goals (a failure even if it works)

- Memory or frame time that grows with the row count.
- A scroll bar that shows the place within the loaded rows only.
- A visible row that jumps because rows changed above it.
- A request storm: one per frame, or for rows the user only flew past.
- An API that fits one protocol and no plain `offset`/`limit` endpoint.

## 2. Approaches

1. **Table plus store (picked).** The crate draws windowed rows and has a
   store without I/O. More work here, little in each app.
2. Table only, reporting the visible range. Small, but every app writes its
   own cache, retry and no-jump logic. The maintainer asked for this as the
   minimum; approach 1 contains it (`rows`, 3.3).
3. Table plus an async source trait. Short app code, but it ties the crate to
   an async model and egui has none.

## 3. Table

### 3.1 Call

```rust
Table::new()
    .columns([
        Column::exact(100.0),
        Column::auto(),
        Column::auto().align(Align::Max),
    ])
    .caption("A list of your recent invoices.")
    .show(ui, |t| {
        t.header(|r| {
            r.head("Invoice");
            r.head("Status");
            r.head("Amount");
        });
        for inv in &invoices {
            t.row().selected(inv.picked).show(|r| {
                r.text(&inv.id);
                r.cell(|ui| { ui.add(Badge::new(&inv.status)); });
                r.text(&inv.amount);
            });
        }
        t.footer(|r| {
            r.cell_span(2, |ui| { ui.label("Total"); });
            r.text("$2,500.00");
        });
    });
```

- `Table` is a handle component (rules, Handle). `show` returns
  `InnerResponse<R>`. Setters: `columns`, `caption`, `variant`, `id_salt`, `height`,
  `row_height`, `scroll_to_row`. The last two are new host setters (3.3) and need the
  maintainer's approval, because that list is closed.
- `Column`: `auto()`, `exact(f32)`, `remainder()`, `checkbox()` (drops the right
  padding, upstream's `[&:has([role=checkbox])]:pr-0`) and `.align(Align)`, which
  holds for the head, the cells and the footer.
- Parts in source order: header, rows, footer; out of order fails a
  `debug_assert!`, as does a row whose cells do not add up to the columns.
- A row is a builder: `.selected(bool)`, `.expanded(bool)`, `.sense(Sense)`, `.show(..)`.
  `show` returns the row's `Response`, so an app opens a detail view on a click.
  A row with a click sense is a Tab stop and acts on Enter **(call: a row that
  only a mouse can open is not accessible)**.
- Cells: `text(impl Into<WidgetText>)`, `cell(|ui| ..)`, `cell_span(n, |ui| ..)`. Text does not
  wrap (upstream `whitespace-nowrap`).
- Caption below the table. No stripes. No shortcut function (D-122).
- App variants as every component: `TableVariant`, `TableRecipes`.

### 3.2 Layout and look

- Widths: the browser's automatic table layout. Each auto column gets its
  content width; room left over goes to the auto columns in proportion to
  those widths, or to the `remainder` columns when there are any. A table wider
  than its room scrolls sideways in the crate `ScrollArea`, header and footer
  with it.
- Content widths come from the previous pass, as `egui::Grid`; the first pass is a
  sizing pass that is not shown.
- The row fill (hover `muted/50`, selected `muted`, expanded `muted/50`) fades with the
  recipe's `transition-colors`. The last body row has no line below it.
- Generator: `table.rs table: cn-table-container cn-table cn-table-header cn-table-body cn-table-footer cn-table-row cn-table-head cn-table-cell cn-table-caption`
  in `markers.txt`. New to it: `has-aria-expanded:`, `data-[state=selected]:`, `[&_tr]:`,
  `[&_tr:last-child]:`, `[&>tr]:last:`; `[&:has([role=checkbox])]:` is ignored with
  the reason `Column::checkbox()`. A `cn-skeleton` line serves the placeholders (4.3).
- AccessKit roles table, row, column header and cell, with the true row count
  and row index also in a windowed body.

### 3.3 Windowed body, local data

Three forms take local data: `row()` for a small table (3.1), `rows` for a long list
that does not change above the screen, `rows_by_key` for a long list that does (a
live log, newest first).

```rust
t.rows(self.log.len(), |row, i| {
    row.show(|r| { r.text(&self.log[i].time); r.text(&self.log[i].message); })
});

t.rows_by_key(&self.log, |entry| entry.id, |row, entry| {
    row.show(|r| { r.text(&entry.time); r.text(&entry.message); })
});
```

- `rows_by_key` takes a slice and a key per entry. The first visible row keeps its
  place when entries come or go above it, the focus stays with its entry, and at
  the top new entries glide in: rules 8, 9 and 11 of 4.3 without a store. The
  body looks for the key from the old index outwards and only when the entry
  there has another key, so an unchanged list costs one comparison per frame.
  When the entry is gone, the entry now at its index takes over.

- Draws the visible rows plus one on each side, so Tab reaches the next row.
  One windowed body per table, not mixed with `row()` (`debug_assert!`).
- All rows have one height: a line of text plus the cell padding, or
  `Table::row_height` for rows with taller widgets. Taller content is clipped and
  fails a `debug_assert!`. Reason: upstream's cells do not wrap, so equal rows are
  the normal case, and the total height is then exact without measuring.
- The closure returns any `R`, so it may end in `row.show(..)`.
- The body takes the height the `Ui` has, or `Table::height`, and shrinks to its rows
  when they fit. In a `Ui` without a finite height (inside a vertical scroll
  area) `Table::height` is required: a `debug_assert!` says so, and a release build
  takes the window's height.
- Header and footer stay in place while the rows scroll **(call: upstream
  scrolls them away; in a long table that hides the column names)**. They
  share only the sideways scroll with the rows.
- The vertical position is `(index: u64, offset: f32)`, not one `f32` distance: at
  1'000'000 rows of 37 points an `f32` is off by up to 2 points. The crate
  `ScrollArea` still does the scrolling (wheel, touch, fling, keys, focus), over a
  short stretch of virtual content around the current index; after each pass the
  body moves that stretch along. The bar is drawn from the true position. The
  hook this needs in `ScrollArea` changes no behaviour and no snapshot there.
- A windowed body is always a Tab stop, also when its rows hold widgets.
  Otherwise it would gain and lose the focus as rows arrive.
- The vertical bar sits at the table's visible right edge, whatever the
  sideways scroll.
- Auto widths come from the drawn rows and only grow while scrolling, so
  columns do not shift back and forth. A change of the columns, a store reset
  or a new theme measures again.
- The row that holds the focus stays laid out when it is scrolled away, so the
  focus is not lost. It is one row beside the drawn ones.
- `Table::scroll_to_row(index, Option<Align>)`, as `egui_extras`, for `rows` and `rows_by_key`;
  with `remote_rows` the store owns the position (`debug_assert!`).

### 3.4 Sort, filter, hidden and moved columns

Upstream's Table has none of these. Its Data Table guide shows a sort button in
the head, a filter field above the table and a «Columns» menu, with TanStack Table
for the logic. The crate takes over the presentation only. What the guide does
not show (a filter per column, moving a column) is the crate's own design.

```rust
Table::new()
    .columns([
        Column::auto().id("invoice").name("Invoice").hideable(false),
        Column::auto().id("status").name("Status"),
        Column::auto().id("amount").name("Amount").align(Align::Max),
    ])
    .view(&mut self.view)
    .show(ui, |t| {
        t.header(|r| {
            r.head("Invoice");
            TableHead::new("Status")
                .filter(self.query.status.is_some(), |ui| self.query.status_ui(ui))
                .show(r);
            if TableHead::new("Amount").sort(self.query.amount_sort).show(r).sort_clicked() {
                self.query.next_amount_sort();
                self.invoices.reset(); // remote rows: ask the server again
            }
        });
        // The rows as before.
    });
table_columns_menu(ui, "Columns", &columns, &mut self.view);
```

- **Sort:** `.sort(SortState)` (`Unsorted`, `Ascending`, `Descending`) makes the head a ghost
  button with the guide's arrow icon for the state. A click, Enter or Space is
  reported by `sort_clicked()`; the app picks the next state and orders the rows.
  AccessKit gets the sort direction.
- **Filter:** `.filter(active, |ui| ..)` adds a filter button to the head, marked while
  `active`. It opens a crate `Popover` with the app's own controls. The table knows
  nothing of the filter's meaning.
- **Hidden columns and order:** `TableView` holds the order and the hidden columns by
  column id. The app owns it, reads it to save it (`order()`, `hidden()`) and sets it.
  The app draws every row in the declared order; the table leaves out hidden
  cells, whose closures do not run, and puts the others in their place. So row
  code does not change with the view. No request is needed for either.
- **Moving a column:** by dragging its head, with a line at the place where it will
  land, or by the up and down buttons in the columns menu, which are the way for
  the keyboard. `Column::movable(false)` fixes a column.
- **Columns menu:** `table_columns_menu` is an outline button that opens a `Popover` with
  one checkbox per hideable column. Upstream uses a DropdownMenu, which the crate
  does not have yet.
- Column widths are kept by column id, so a column keeps its width when it moves
  or comes back. `.view` needs an id on every column (`debug_assert!`).
- Tab follows the order on the screen, not the declared order. egui's own Tab
  order is the order of the calls, so the table sets it for the cells of moved
  columns **(to be proven first in step 4; the fallback is Tab in the declared
  order, written in the docs)**.
- A `cell_span` covers its declared columns. When a moved column splits them, it
  covers the visible ones that stand together from its first column on.
- Icons: new `IconSlots` for unsorted, ascending, descending and filter, in every
  icon set, through `icongen`.

## 4. RemoteRows

### 4.1 Use

```rust
struct App { invoices: RemoteRows<Invoice>, conn: Connection }

// Each frame: what the network brought.
for message in self.conn.received() {
    match message {
        Message::Answer(request, page) => { self.invoices.answer(request, page.into()); }
        Message::Failed(request, why) => self.invoices.fail(request, RowFailure::Retry(why)),
        Message::Changed(list, change) => self.invoices.changed(list, change.into()),
        Message::Closed(list, why) => self.invoices.closed(list, why),
        Message::Reconnected => self.invoices.reopen(),
    }
}

Table::new().columns(columns).show(ui, |t| {
    t.header(|r| { r.head("Invoice"); r.head("Amount"); });
    t.remote_rows(&mut self.invoices, |row, inv| {
        row.selected(self.picked.contains(inv.key))
            .show(|r| { r.text(&inv.id); r.text(&inv.amount); })
    });
});

for request in self.invoices.take_requests() {
    self.conn.send(request);
}
```

The closure gets a `RemoteRow` with `index` and `key` that derefs to the app's row.
The app calls `ctx.request_repaint()` from its network thread when a message
arrives; the docs say so. The store's own timers (4.3) wake the app by
`request_repaint_after`; while nothing is due, nothing repaints.

### 4.2 Types

| Type | Content |
|---|---|
| `RemoteRows<T, K = String>` | The store. `K: Clone + Eq + Hash`. |
| `RowRequest<K>` | `list: ListId`, `id: RequestId`, `kind: Open or Move`, `anchor: RowAnchor<K>`, `before: usize`, `after: usize` |
| `RowAnchor<K>` | `Index(u64)` or `Key { key: K, index: Option<u64> }` |
| `RowWindow<T, K>` | `count: u64`, `first: u64`, `anchor: Option<u64>`, `rows: Vec<(K, T)>`; the rows are contiguous from `first` |
| `RowChange<T, K>` | `count: u64`, `stale_from: Option<u64>`, `rows: Vec<(u64, K, T)>` |
| `RowFailure` | `Retry(String)`, `Final(String)` |

- A **list** is one opened query. `Open` starts it (first use, `reset`, `reopen`) and
  gives it a new `ListId`; `Move` reads on in it. A backend with a server-side list
  handle maps the handle to the `ListId`; an offset endpoint ignores both.
- A request asks for the anchor row, `before` rows before it and `after` rows after
  it. For an `Index` anchor `request.offset()` and `request.limit()` give the numbers
  for an `offset`/`limit` endpoint, and `RowWindow::from_offset(count, offset, rows)`
  builds the answer.
- `Key` anchors are sent only after `RemoteRows::new().anchor_by_key(true)`. The
  answer then sets `anchor` to the index of the key's row. When that row is gone,
  the server takes its place in the sort order if it can tell it from the key,
  else `index`.
- There is no «last» anchor: `scroll_to_last` asks for the last index, once the
  count is known.
- Methods: `answer`, `fail`, `changed`, `closed`, `reset`, `reopen`, `take_requests`,
  `scroll_to_first`, `scroll_to_last`, `scroll_to_index`, `scroll_to_key` (needs
  `anchor_by_key`, `debug_assert!`), `count() -> Option<u64>`, `get(index)`,
  `update(&key, |row| ..)`, `is_loading`, `error`, `new_above`, `page_size(usize)`.
- `answer` returns `false` when a later `reset` or `reopen` overtook the request, so the
  app can close the list that request opened.

### 4.3 Rules

1. **What it holds.** One contiguous range around the drawn rows, plus the row
   that holds the focus. Rows farther than `page_size` (default 100, at least the
   rows on the screen) from the drawn rows are dropped. So the store holds at most
   2 x 100 rows, the drawn ones and one more.
2. **When it asks.** When a drawn row is missing or stale, or when fewer than a
   quarter of `page_size` rows are loaded before or after the screen and the list
   has more. One request then fills one gap, the nearest to the screen, up to
   `page_size` rows beyond the screen. At most one request is under way, so slow
   scrolling costs one request per some 75 rows.
3. **Fast scrolling.** Above two screens per second it asks nothing; it asks 150 ms
   after the speed drops **(call: numbers to be tuned in the gallery demo)**.
4. **Answers.** The store takes `count` first and moves the position into the list
   if the list is now shorter. Fewer rows than asked are fine: it asks for the
   rest. Only an answer that gives no row of the range asked for, although that
   range, cut to `count`, is not empty, counts as a failure, so it cannot loop. An
   answer for a place the user has left is no failure.
5. **Failures.** `Retry` asks again after 1, 2, 4, up to 30 seconds. No answer
   within 30 seconds counts as `Retry`. `Final` and `closed` stop all requests until
   `reset` or `reopen`. `error()` gives the text; the app shows it.
6. **Late messages.** An answer to a request the store no longer waits for, and a
   change or a close of a list that is not the current one, do nothing.
7. **Changes.** From `stale_from` on, rows may have moved: the store keeps showing
   them and asks again, at most every 250 ms, however many changes come. A
   change that arrives while a request is under way leaves the rows of that
   answer stale, so they show and are read once more. The app therefore need
   not keep answers and changes in order.
8. **No jump.** After a change the store asks at the first visible row, and that
   row keeps its place on the screen although its index changed. With
   `anchor_by_key` this holds always; when the row is gone, the row now in its
   place takes over. With index anchors it holds while the row is still inside
   the answer, so up to about 100 rows inserted above between two answers;
   beyond that the table stays at its index. The docs say so.
9. **New rows at the top.** When the table stands at its first row, new rows are
   added out of sight and the table glides to them within 0.5 s, so the user
   sees the movement. Rows that arrive meanwhile join in. Any input of the user
   ends the glide; under reduced motion the table goes there at once. Away
   from the top, or with the focus in a row, nothing moves and `new_above()`
   counts the new rows until the user reaches them, for a button of the app
   that calls `scroll_to_first`. With index anchors the number is the growth of
   `count`, an estimate.
10. **Reconnect.** `reopen` keeps the rows on the screen and opens again at the first
    visible one. `reset` (another query, sort or filter) drops all rows and starts
    at the top.
11. **Row identity.** The ids of the widgets in a row come from its key, never from
    its index: the focus stays with the record when rows move. The focused row
    keeps its data until the focus leaves it.
12. **Missing rows** show as placeholders: a bar per cell in the look of upstream's
    Skeleton (`cn-skeleton` recipe) with its pulse, which stands still under reduced
    motion. A public Skeleton component is not part of this work. The row
    closure runs only for rows that are there.
13. **Before the first answer** the count is unknown: the body shows placeholders
    for the height it has, and no vertical bar.
14. An empty list (`count() == Some(0)`) shows what the app draws, for example one
    `cell_span` row «No results.», as upstream's demo.

The store has no egui type in its API and no clock: `remote_rows` hands it the time
and the visible rows and gets back when to wake. So it is tested without a `Ui`.

## 5. egui_extras tables

`Theme` sets `Visuals::table`: `striped: false`; header and row lines from the border
role at the style's width; hover `muted/50`; selected `muted`; no column lines; the
cell margin from the style's cell padding. The code that keeps hairlines sharp
per window scale (`set_hairline`) covers these lines too. A test renders one `TableBuilder` table.
Limit, for the docs: `egui_extras` paints the text of a selected row in the
selection's stroke colour, which the theme shares with other widgets, and it
shows the hover fill only in a table with `TableBuilder::sense`.

## 6. Work

One branch and one pull request, in four steps that each pass the gates:

1. Generator, static Table, theme values for `egui_extras`.
2. The `ScrollArea` hook of 3.3; `rows`, `rows_by_key`.
3. `RemoteRows`, `remote_rows`, a gallery page with a simulated slow server (latency,
   failures, live inserts, 1'000'000 rows; no network), a build-ui recipe for a
   remote table, the component map, CHANGES.
4. Section 3.4: heads, view, columns menu, icons, the gallery page with a server
   that sorts and filters.

Tests:

- Snapshots of the demo table, selected, hovered and expanded rows, a
  checkbox column, a sideways scrolled table and placeholders, per style and
  mode.
- Column widths against widths taken from a browser for the demo table.
- Store unit tests, one or more per rule of 4.3.
- A random test: a fake server that inserts, deletes, delays, reorders, cuts,
  drops and fails; after it settles, the drawn rows equal the server's. With key
  anchors the first visible row never moved except by the user or the glide;
  with index anchors the same holds within the limit of rule 8.
- Request counts: a slow scroll over 1'000 rows, a fling over the whole list and
  100 changes per second each stay below a number written in the test.
- `rows_by_key`: inserts and deletes above, at and below the first visible row, a
  list replaced whole, the glide at the top.
- Scale: 1'000'000 rows, local and remote, end to end; drawn rows at most the screen plus three,
  held rows within rule 1, rows placed to within 0.1 point at the end.
- Section 3.4: snapshots of each sort state, an active filter, the columns menu and
  a column in motion; hidden and moved columns keep widths and row code; Tab order.
- Interaction: wheel, thumb, keys, Tab past the last drawn row, focus kept
  over a scroll, wheel passed to the parent at the ends.
- `ScrollArea` tests and snapshots unchanged.

## 7. For the maintainer to confirm

1. The glide at the top (4.3 rule 9).
2. The new host setters `Table::row_height` and `Table::scroll_to_row`.
3. Header and footer fixed in a windowed body, unlike upstream (3.3).
4. The additions of 3.4, which upstream's Table does not have.

## 8. Reviews

A builder's check and a pushback review ran on the first draft (2026-12-26).
Their findings on list identity, late changes, valid answers taken for
failures, timers, request triggers, row identity, the no-jump limit of index
anchors and the scroll code are worked into sections 3 to 6.
