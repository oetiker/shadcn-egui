# Table with remote rows (design)

Date: 2026-12-26
Status: approved by the maintainer on 2026-12-26, the points of section 7 included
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
  maintainer's approval, because that list is closed (given 2026-12-26).
- `Column`: `auto()`, `exact(f32)`, `remainder()`, `checkbox()` (drops the right
  padding, upstream's `[&:has([role=checkbox])]:pr-0`) and `.align(Align)`, which
  holds for the head, the cells and the footer.
- Parts in source order: header, rows, footer; out of order fails a
  `debug_assert!`, as does a row whose cells do not add up to the columns.
- A row is a builder: `.selected(bool)`, `.expanded(bool)`, `.sense(Sense)`, `.show(..)`.
  `show` returns an `InnerResponse<R>` whose `response` is the row's, so an app opens
  a detail view on a click.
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

t.rows_by_key(self.log.len(), |i| self.log[i].id, |row, i| {
    row.show(|r| { r.text(&self.log[i].time); r.text(&self.log[i].message); })
});
```

- `rows_by_key` takes a count, a key per index (`K: Clone + Eq + Hash + Send + Sync + 'static`) and the row
  closure, so any container serves (a `VecDeque` log). The first visible row keeps
  its place when entries come or go above it, the focus stays with its entry,
  and at the top new entries glide in: rules 8, 9 and 11 of 4.3 without a store.
  The body remembers the keys it drew. When the key at the old index differs, it
  looks for the first visible key from there outwards; when that entry is gone,
  for the next one it drew. The search ends after 10'000 calls of the key
  closure in a pass, those for the row that has the focus included; then the table
  stays at its index. An unchanged list costs one call beside those for the rows in
  view and one on each side of them; a row that has the focus adds one call, or
  three when it is out of view.

- Draws the visible rows plus one on each side, so Tab reaches the next row.
  One windowed body per table, not mixed with `row()` (`debug_assert!`), except
  that `row()` may stand in for a windowed body without rows («No results.»).
- All rows have one height: a line of text plus the cell padding, or
  `Table::row_height` for rows with taller widgets, rounded to whole device pixels. Taller content is clipped and
  fails a `debug_assert!`. Reason: upstream's cells do not wrap, so equal rows are
  the normal case, and the total height is then exact without measuring.
- The closure returns any `R`, so it may end in `row.show(..)`.
- The table takes the height the `Ui` has, or `Table::height`: that of the whole table,
  with header, footer and caption. The body gets what they leave, and shrinks to its rows
  when they fit. egui gives the content of a vertical scroll area the height of the
  view, so there the table takes what the content above it leaves of the view: pass
  `Table::height`. Without it the body there has room for one row at least, so that a
  table is never silently empty. A `Ui` of infinite height requires `Table::height`: a
  `debug_assert!` says so, and a release build takes the window's height.
- Header and footer stay in place while the rows scroll **(call: upstream
  scrolls them away; in a long table that hides the column names)**. They
  share only the sideways scroll with the rows.
- The vertical position is `(index: u64, offset: f32)`, not one `f32` distance: at
  1'000'000 rows of 37 points an `f32` is off by up to 2 points. The crate
  `ScrollArea` still does the scrolling (wheel, touch, fling, keys, focus), over a
  short stretch of virtual content around the current index; between passes the
  body moves that stretch along. The bar is drawn from the true position. The
  hook this needs in `ScrollArea` changes no behaviour and no snapshot there. It
  covers: Home and End to the ends of the list, not of the stretch; the thumb;
  the Tab stop below; and scroll targets (`scroll_to_me`, the focus scroll), which
  egui keeps as absolute offsets of the stretch. The stretch therefore moves
  only while no target is pending, and it is longer than the fastest fling
  covers in one pass (40'000 points, section 9).
- Every cell has an id made from its row and its column, never from a call
  counter, so a hidden cell or a row that goes does not rename other widgets.
- A windowed body whose rows overflow is always a Tab stop, also when they hold widgets.
  Otherwise it would gain and lose the focus as rows arrive. Tab from it goes to
  the first row that is wholly in view. Page Up, Page Down, Home and End also
  scroll the body while a row or a widget in it has the focus, unless the widget
  uses them itself; the focus stays on the row.
- The vertical bar sits at the table's visible right edge, whatever the
  sideways scroll.
- Auto widths come from the drawn rows and only grow while scrolling, so
  columns do not shift back and forth. A change of the columns, a store reset
  or a new theme measures again.
- The row that holds the focus stays laid out when it is scrolled away, so the
  focus is not lost. It is one row beside the drawn ones. Tab and Shift+Tab from
  it go to the nearest row that is wholly in view, so the view stays; Tab to a
  further widget in that row goes there, and the view follows.
  Accessibility nodes of rows outside the view have their bounds at its edge.
- `Table::scroll_to_row(index, Option<Align>)`, as `egui_extras`, for `rows` and `rows_by_key`;
  with `remote_rows` the store owns the position (`debug_assert!`).

### 3.4 Sort, filter, hidden and moved columns

Upstream's Table has none of these. Its Data Table guide shows a sort button in
the head, a filter field above the table and a «Columns» menu, with TanStack Table
for the logic. The crate takes over the presentation only. What the guide does
not show (a filter per column, moving a column) is the crate's own design.

```rust
let columns = [
    Column::auto().id("invoice").name("Invoice").hideable(false),
    Column::auto().id("status").name("Status"),
    Column::auto().id("amount").name("Amount").align(Align::Max),
];
Table::new()
    .columns(columns.clone())
    .view(&mut self.view)
    .show(ui, |t| {
        t.header(|r| {
            r.head("Invoice");
            TableHead::new("Status")
                .show_filter(r, self.query.status.is_some(), |ui| self.query.status_ui(ui));
            if TableHead::new("Amount").sort(self.query.amount_sort).show(r).sort_clicked() {
                self.query.next_amount_sort();
                self.invoices.reset(); // remote rows: ask the server again
            }
        });
        // The rows as before.
    });
ui.add(TableColumnsMenu::new("Columns", &columns, &mut self.view));
```

- **Sort:** `.sort(SortState)` (`Unsorted`, `Ascending`, `Descending`) makes the head a ghost
  button with the guide's arrow icon for the state. A click, Enter or Space is
  reported by `sort_clicked()`; the app picks the next state and orders the rows.
  AccessKit gets the sort direction.
- **Filter:** `show_filter(r, active, |ui| ..)` in place of `show(r)` adds a filter
  button to the head, marked while `active`. It opens a crate `Popover` with the
  app's own controls, which closes when Tab takes the focus out of it. The table knows nothing of the filter's meaning. egui keeps
  one popup open per window, so in this version the filter holds controls
  without a popup of their own (checkboxes, inputs, sliders, no Select); the docs
  say so. Nested overlays are work of their own (conformance 5.1).
- **Hidden columns and order:** `TableView` holds the order and the hidden columns by
  column id. The app owns it, reads it to save it (`order()`, `hidden()`) and sets it.
  Two responses say `changed()` when the user changed it: that of the columns menu, and
  that of `Table::show` after a drag that moved a column.
  The app draws every row in the declared order; the table leaves out hidden
  cells, whose closures do not run, and puts the others in their place. So row
  code does not change with the view. A hidden cell or head has no response:
  `cell` returns `Option<InnerResponse<R>>`, and `sort_clicked()` is false. No request is needed for either.
- **Moving a column:** by dragging its head, with a line at the place where it will
  land, or by the up and down buttons in the columns menu, which are the way for
  the keyboard. `Column::movable(false)` fixes a column.
- **Columns menu:** `TableColumnsMenu` is an outline button that opens a `Popover` with
  one checkbox per hideable column. The last visible column cannot be hidden. Upstream uses a DropdownMenu, which the crate
  does not have yet.
- Column widths are kept by column id, so a column keeps its width when it moves
  or comes back, also when the app declares its columns in another order, adds one
  or drops one. Columns without ids are measured anew when the declaration differs:
  in the number of columns, their ids, their kind (auto, exact, remainder, checkbox) or
  their alignment, not in the number of an exact width. `.view` needs an id on every column (`debug_assert!`).
- Tab follows the order on the screen, not the declared order. egui's own Tab
  order is the order of the calls, so before a row draws its cells it names its
  focusable widgets of the previous pass to egui in screen order (proven in a
  trial, section 9). While the trigger of an open popup has the focus and Tab goes
  forward, the names stop before the trigger, so that Tab enters the popup.
  Shift+Tab from the widget after the trigger goes to the trigger. Only a view with
  moved columns does this. A row's accessibility children stand in the same order.
- Hiding the column that holds the focus drops the focus, as a browser does when
  the focused element is removed.
- A `cell_span` covers its declared columns. It starts at the one of them
  that is visible and leftmost on the screen, and covers those that stand together
  from there; it is left out only when
  all of them are hidden.
- A saved `TableView` may be older than the app: unknown ids are ignored, new
  columns stand at their declared place, a `hideable(false)` column always shows.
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
  else `index`. When it can do neither, it answers with `anchor: None`: a
  `scroll_to_key` then ends and `error()` says that the key was not found.
- There is no «last» anchor: `scroll_to_last` asks for the last index, once the
  count is known.
- Methods: `answer`, `fail`, `changed`, `closed`, `reset`, `reopen`, `take_requests`,
  `scroll_to_first`, `scroll_to_last`, `scroll_to_row`, `scroll_to_key` (needs
  `anchor_by_key`, `debug_assert!`), `count() -> Option<u64>`, `get(index)`,
  `update(&key, |row| ..)`, `is_loading`, `error`, `new_above`, `page_size(usize)`.
- `answer` returns `false` for every answer it does not take, so the app can close the
  list that request opened. A repeated `Open` gets a new `ListId`.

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
3. **Fast scrolling.** It asks nothing while the user has moved the view by more than
   0.6 screens within the last 150 ms, that is, faster than four screens per second. A
   movement counts with the share of its time in these 150 ms, so the limit is the same
   at every frame rate; the first one after a rest counts in full. So it
   asks 150 ms after a fast movement at the latest, and the peaks of a wheel's notches
   do not count as fast. Measured with 10, 20 and 40 rows at 50 and 300 ms latency: rows
   stay blank only under a wheel that really goes faster than that (six screens per
   second in a table of 10 rows).

4. **Answers.** The store first finds the first visible row again (rule 8), then
   takes `count` and moves the position into the list if it lies past the end.
   Fewer rows than asked are fine: the next request starts at the first drawn row
   that is missing, with `before = 0`, so the screen fills first. An answer is a
   failure when it brings no row that is missing on the screen or joins the held
   range, although such rows exist. An answer for a place the
   user has left is no failure. While the view stands still, the store takes three
   answers after which no more rows are loaded than before (a list that changes, an
   answer cut short); the next such answer is a failure with its pause, also when it
   brought rows. And in any case it asks without a pause at most once per missing row,
   and three times more. So it cannot loop.
5. **Failures.** `Retry` asks again after 1, 2, 4, up to 30 seconds. No answer
   within 30 seconds counts as `Retry`. `Final` and `closed` stop all requests until
   `reset` or `reopen`. `error()` gives the text; the app shows it. It ends when rows
   arrive, and when the rows that failed to come are not wanted any more.
6. **Late messages.** An answer to a request the store no longer waits for, and a
   change or a close of a list that is not the current one, do nothing.
7. **Changes.** From `stale_from` on, rows may have moved: the store keeps showing
   them and asks again, at most every 250 ms, however many changes come. A
   change's `count` counts only with the next answer when `stale_from` is set, so
   nothing moves before the rows are known. When no held row on the screen is stale,
   no request follows and it counts at once; the answer to a request from before the
   change then does not take it back to a smaller one. Without `stale_from` nothing moved:
   the pushed rows replace the held ones, no request follows, and `count` is not
   looked at, as one that differs is older than the last answer. For rows added at
   the end `stale_from` is therefore the index of the first new one. A pushed row with
   an unknown key, at an index where another row is held, has the rows from there
   on read again. When a change
   arrives while a request is under way, its pushed rows are laid over that
   answer by key, and only the rows from `stale_from` on are read once more. The
   app therefore need not keep answers and changes in order. A key has one
   place, the newest: a row whose key comes at a new index stays on the screen at the
   old one until that place is read again. A key that comes again at an index
   where it was not held shows a change that nobody announced: all held rows are read
   again, under the same limit of 250 ms. Rows that are blank do not wait for it,
   except after a failed request for blank rows: then old rows on the screen go first,
   and with a small server limit blank rows on the screen can wait for the 250 ms.
   Blank rows above the first held row wait for it too, with or without a server limit,
   while that row is due to be found by its key (rule 8).
   Other changes that nobody announced show only by chance: the app uses `changed` or
   `reopen`.
   Only when one answer has a key twice is it a duplicate: the later row stays,
   and the other place shows a placeholder that stands still, as nothing is due for it.
8. **No jump.** After a change the store asks at the first visible row, and that
   row keeps its place on the screen although its index changed. With
   `anchor_by_key` this holds however far the row moved. When the row is gone, the
   next row that was on the screen takes over, else the row now in its place. A server
   that answers `anchor: None`, or gives back the `index` of the request (section 4.2),
   may not know that place: when no row of the screen is in its answer, it is asked for
   the next two rows by key, each after 250 ms, and then the table stays at its index.
   One that gives another place is not asked again. An answer that has other rows in the
   place of those in view, or a `count` that would move the view, is not taken; a
   request by key follows. Nor is an answer by index that begins above the first visible
   row while that row may have moved: it would put rows from another place before it.
   This needs no failure, only a change during the request. So while the row is due to
   be found by its key, no such request is sent, and blank rows laid out above the row
   come with the request by key; after an answer that was not taken, the row is found
   first, which is every 250 ms at most. With a server limit at least half of such an
   answer is for rows above the row, so that they are there when a reader who scrolls up
   reaches them. A server should send more rows per answer than the screen shows, else
   rows can stay blank while the list keeps changing. The answer to `scroll_to_key` is
   taken whatever it tells of the rows in view. Near the list's end the app's row cannot
   stand at the top of the view, and a row above it would then be the one that keeps its
   place. So the held rows are dropped with that answer, but for the row that has the
   focus, and those above the app's row are blank until the next answer. This holds also
   when `count` is the same, as rows may have come and gone that the store has not heard
   of. No request that fails makes a row count as gone. A server must answer `anchor: None` for a key that is gone, not `Retry`: with
   `Retry` blank rows may stay blank and old rows old while `error()` is set, and the
   store asks again after its pauses of 1, 2, 4, up to 30 seconds.

   With index anchors it holds while a row of the screen is still inside the answer.
   The request begins a page before the first visible row, so that is up to about 100
   rows inserted or deleted above between two answers. When the server cuts its answers,
   the store asks for the rows so that those the screen does not need are half before the
   first visible row and half after the screen. It then holds for a move, up or down, of
   less than half an answer and half a screen: 34 rows with 50 in an answer and 20 on the
   screen, 59 with 100. An answer smaller than the screen has one row before the first
   visible one, and holds for a move down of less than the answer less that row. More
   rows than that cannot be told from other rows, as an answer cannot span them: the
   table then stays at its index. It holds for fewer after `reopen`, which reads from
   the first visible row on, and when the request was for a gap elsewhere. When an answer
   covers the row's old index without the row, the next row in the answer takes over. The
   docs say so.
9. **New rows at the top.** When the table stands at its first row, new rows are
   loaded and added out of sight, then the table glides to them within 0.5 s, at
   most one screen of them, so the user
   sees the movement. Rows that arrive meanwhile join in. Any input of the user
   ends the glide; under reduced motion the table goes there at once. Away
   from the top, or with the focus in a row, nothing moves and `new_above()`
   counts the new rows until the user reaches them, for a button of the app
   that calls `scroll_to_first`. The number is how far the first
   visible row moved down, so what was deleted above it is taken off: 5 new rows and 3
   deleted give 2. When the row was not found, it is the growth of `count`, an estimate. At the top
   the request names index 0, also with key anchors, with a server limit, and while the
   table glides there.
10. **Reconnect.** `reopen` keeps the rows on the screen and opens again at the first
    visible one. `reset` (another query, sort or filter) drops all rows and starts
    at the top.
11. **Row identity.** The ids of the widgets in a row come from its key, never from
    its index: the focus stays with the record when rows move. The focused row
    keeps its data until the focus leaves it. Once an answer shows that it is not at
    its last known index, it is drawn after the last row, never at that index. A row
    that shows at its old place too keeps the focus in either.
12. **Missing rows** show as placeholders: a bar per cell in the look of upstream's
    Skeleton (`cn-skeleton` recipe) with its pulse, which stands still under reduced
    motion and while no request is due (after `Final` or `closed`). The table is busy
    for assistive technology only while a request is under way or due. A public
    Skeleton component is not part of this work. The row closure runs only for rows
    that are there.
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
per window scale (`set_line_widths`) covers these lines too. A test renders one
`TableBuilder` table. Limit, for the docs: `egui_extras` paints the text of a
selected row in the selection's stroke colour, which the theme shares with other
widgets, and it shows the hover fill only in a table with an interactive
`TableBuilder::sense`, such as `Sense::click()`.

## 6. Work

One branch and one pull request, in four steps that each pass the gates:

1. Generator, static Table, theme values for `egui_extras`.
2. The `ScrollArea` hook of 3.3; `rows`, `rows_by_key`.
3. `RemoteRows`, `remote_rows`, a gallery section with a simulated slow server (latency,
   failures, live inserts, 1'000'000 rows; no network), a build-ui recipe for a
   remote table, the component map, CHANGES.
4. Section 3.4: heads, view, columns menu, icons, the gallery section with a server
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
- Rules 4, 7 and 8 together: 100 rows deleted above a screen near the end; steady
  content updates cause no request; a server that sends at most 50 rows.
- Request counts: a slow scroll over 1'000 rows, a fling over the whole list and
  100 changes per second each stay below a number written in the test.
- `rows_by_key`: inserts and deletes above, at and below the first visible row, a
  list replaced whole, the glide at the top.
- Scale: 1'000'000 rows, local and remote, end to end; drawn rows at most the screen plus three,
  held rows within rule 1, rows placed to within 0.1 point at the end.
- Section 3.4: snapshots of each sort state, an active filter, the columns menu and
  a column in motion; hidden and moved columns keep widths and row code; Tab order.
- Interaction: wheel, thumb, keys, Tab past the last drawn row, focus kept
  over a scroll, a focus scroll while the stretch moves, Home and End, wheel passed to the parent at the ends.
- `ScrollArea` tests and snapshots unchanged.

## 7. Confirmed by the maintainer (2026-12-26)

1. The glide at the top (4.3 rule 9).
2. The new host setters `Table::row_height` and `Table::scroll_to_row`.
3. Header and footer fixed in a windowed body, unlike upstream (3.3).
4. The additions of 3.4, which upstream's Table does not have.

## 8. Reviews

A builder's check and a pushback review ran on the first draft (2026-12-26).
Their findings on list identity, late changes, valid answers taken for
failures, timers, request triggers, row identity, the no-jump limit of index
anchors and the scroll code are worked into sections 3 to 6. A second pushback
review of the whole document (2026-12-26) gave 16 findings, all worked in: among
them popups in a filter, pending scroll targets, shrinking lists, endless
re-reading, short answers, `rows_by_key` with any container.

## 9. Trials

Two throwaway trials ran on 2026-12-26 on egui 0.38.1.

**Tab order of moved columns: works**, with egui's public functions only. A row
calls `Memory::interested_in_focus` for its widgets of the previous pass in screen
order before the cells run, and once more for its last widget after them. A
focus that lands on a widget which is gone moves on in the same direction.
Entry and exit at both ends, rows that come and go, and frames with several
passes were tested. Shift+Tab, and Tab into a row that was not drawn before, can
take one pass more. Tab from the trigger of an open popup must still enter the
popup: the row names neither the trigger nor what follows it, but only while the
trigger has the focus and Tab goes forward. In all other cases it names all.

**`ScrollArea` over a stretch: works.** Rows sit within 0.02 points of their place
at 1'000'000 rows; wheel, drag, fling, thumb, keys, focus scroll and rows inserted
above cross a move of the stretch without a jump. egui keeps a pending scroll
target private: the crate reads it from the `Debug` text of
`egui::scroll_area::State`. If a later egui renames the field, a test fails, and a
release build takes a target as pending, so the stretch then moves only at its
end, where a running fling stops. No scroll goes to a wrong place.
After a restart of the app a table opens at its top.
