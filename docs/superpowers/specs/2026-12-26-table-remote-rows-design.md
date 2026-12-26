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
- A store that decides what to fetch, takes answers and changes, and holds a
  bounded number of rows. An app writes only the transport.
- `egui_extras` tables under a shadcn theme lose egui's stripes and take
  shadcn's lines and fills.
- No new dependency.

### 1.2 Non-goals

- Transport, serialisation, async, threads: the app owns them.
- Sorting, filtering, paging controls, column resizing, reordering or hiding.
  The app sorts and filters on the server and resets the store.
- Rows of different heights in a windowed body.
- Backends that cannot give a row count (cursor only).
- Date or letter labels on the scroll bar.
- Virtual columns.

### 1.3 Anti-goals (a failure even if it works)

- Memory or frame time that grows with the row count.
- A scroll bar that shows the place within the loaded rows only.
- A visible row that moves because rows changed above it.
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
  `InnerResponse<R>`. Setters: `columns`, `caption`, `variant`, `id_salt`, `height`, `row_height`.
  `row_height` is a new host setter and needs the maintainer's approval (3.3).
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
  in `markers.txt`. New to it: `has-aria-expanded:`, `data-[state=selected]:`, `[&_tr]:`, `[&_tr:last-child]:`, `[&>tr]:last:`.
- AccessKit roles table, row, column header and cell, with the true row count
  and row index also in a windowed body.

### 3.3 Windowed body, local data

```rust
t.rows(self.log.len(), |row, i| {
    row.show(|r| { r.text(&self.log[i].time); r.text(&self.log[i].message); })
});
```

- Draws the visible rows plus one on each side, so Tab reaches the next row.
  One windowed body per table, not mixed with `row()` (`debug_assert!`).
- All rows have one height: a line of text plus the cell padding, or
  `Table::row_height` for rows with taller widgets. Taller content is clipped and
  fails a `debug_assert!`. Reason: upstream's cells do not wrap, so equal rows are
  the normal case, and the total height is then exact without measuring.
- The body takes the height the `Ui` has, or `Table::height`, and shrinks to its rows
  when they fit. Header and footer stay in place while the rows scroll
  **(call: upstream scrolls them away; in a long table that hides the column
  names)**.
- The vertical position is `(index: u64, offset: f32)`, not one `f32` distance: at
  1'000'000 rows of 37 points an `f32` is off by up to 2 points. So the body does
  not scroll in `egui::ScrollArea`; it shares bars, keys, wheel, touch and focus
  behaviour with the crate `ScrollArea` through code extracted from it, which
  changes no behaviour and no snapshot there.
- The vertical bar sits at the table's visible right edge, whatever the
  sideways scroll.
- Auto widths come from the drawn rows and only grow while scrolling, so
  columns do not shift back and forth. A change of the columns, a store reset
  or a new theme measures again.
- The row that holds the focus stays drawn when it is scrolled away, so the
  focus is not lost.
- `Table::scroll_to_row(index, Option<Align>)`, as `egui_extras`.

## 4. RemoteRows

### 4.1 Use

```rust
struct App { invoices: RemoteRows<Invoice>, conn: Connection }

// Each frame: what the network brought.
for message in self.conn.received() {
    match message {
        Message::Answer(id, page) => { self.invoices.answer(id, page.into()); }
        Message::Failed(id, why) => self.invoices.fail(id, RowFailure::Retry(why)),
        Message::Changed(change) => self.invoices.changed(change.into()),
        Message::Reconnected => self.invoices.reopen(),
    }
}

Table::new().columns(columns).show(ui, |t| {
    t.header(|r| { r.head("Invoice"); r.head("Amount"); });
    t.remote_rows(&mut self.invoices, |row, inv| {
        row.show(|r| { r.text(&inv.id); r.text(&inv.amount); })
    });
});

for request in self.invoices.take_requests() {
    self.conn.send(request);
}
```

The app calls `ctx.request_repaint()` from its network thread when a message
arrives; the docs say so.

### 4.2 Types

| Type | Content |
|---|---|
| `RemoteRows<T, K = String>` | The store. `K: Clone + Eq + Hash`. |
| `RowRequest<K>` | `id: RequestId`, `kind: Open or Move`, `anchor: RowAnchor<K>`, `before: usize`, `after: usize` |
| `RowAnchor<K>` | `First`, `Last`, `Index(u64)`, `Key(K)` |
| `RowWindow<T, K>` | `count: u64`, `first: u64`, `anchor: u64`, `rows: Vec<(K, T)>`; the rows are contiguous from `first` |
| `RowChange<T, K>` | `count: u64`, `stale_from: Option<u64>`, `rows: Vec<(u64, K, T)>` |
| `RowFailure` | `Retry(String)`, `Final(String)` |

- `Open` starts a list (first use, `reset`, `reopen`); `Move` reads on in it. A backend
  with a server-side list handle needs the difference; an `offset`/`limit` endpoint
  ignores it.
- `Key` anchors are sent only after `RemoteRows::new().anchor_by_key(true)`. Without
  it the store asks by index only, which every `offset`/`limit` endpoint can answer:
  `RowWindow::from_offset(count, offset, rows)` fills `anchor`.
- Methods: `answer`, `fail`, `changed`, `reset`, `reopen`, `take_requests`, `scroll_to(RowAnchor)`, `count() -> Option<u64>`, `get(index)`, `update(&key, |row| ..)`, `is_loading`, `error`, `new_above`.
- `answer` returns `false` when a later `reset` or `reopen` overtook the request, so the app
  can close the list that request opened.

### 4.3 Rules

1. **Window.** One request covers at most 100 rows before and 100 after the
   first visible row. Rows farther than 100 from the drawn rows are dropped.
   So the store holds at most 200 rows plus the drawn ones.
   `RemoteRows::max_request(usize)` changes the 100.
2. **When it asks.** Only for missing rows near the screen, at most one request
   under way. While the user scrolls faster than two screens per second it
   asks nothing; it asks 150 ms after the speed drops **(call: numbers to be
   tuned in the gallery demo)**.
3. **Short answers.** A server may send fewer rows than asked. The store asks for
   the rest, nearest to the screen first. An answer with none of the missing
   rows counts as a failure, so it cannot loop.
4. **Failures.** `Retry` asks again after 1, 2, 4, up to 30 seconds. `Final` asks no more
   until `reset` or `reopen`. `error()` gives the text; the app shows it.
5. **Old answers.** An answer to a request the store no longer waits for changes
   nothing.
6. **Changes.** From `stale_from` on, rows may have moved: the store keeps showing
   them until the new rows arrive, and asks again at the first visible row, by
   key when it may. The first visible row then keeps its place on the screen,
   also when its index changed. When its row is gone, the row now in its
   place takes over.
7. **At the top.** New rows above the first row also do not move the screen;
   `new_above()` counts them, and the app can show a button that calls
   `scroll_to(First)` (section 7, question 1).
8. **Reconnect.** `reopen` keeps the rows on the screen and opens again at the first
   visible one. `reset` (another query, sort or filter) drops all rows and starts
   at the top.
9. **Missing rows** show as placeholders: a bar per cell in the look of upstream's
   Skeleton (`cn-skeleton` recipe, without its pulse; Skeleton itself is not part
   of this work). The row closure runs only for rows that are there.
10. **Before the first answer** the count is unknown: the body shows placeholders for
    the height it has, and no vertical bar.
11. An empty list (`count() == Some(0)`) shows what the app draws, for example one
    `cell_span` row «No results.», as upstream's demo.

The store has no clock of its own and no egui type in its API: `remote_rows` hands
it the time and the visible rows. So it is tested without a `Ui`.

## 5. egui_extras tables

`Theme` sets `Visuals::table`: `striped: false`; header and row lines from the border
role at the style's width; hover `muted/50`; selected `muted`; no column lines; the
cell margin from the style's cell padding. A test renders one `TableBuilder` table.
Limit, for the docs: `egui_extras` paints the text of a selected row in the
selection's stroke colour, which the theme shares with other widgets.

## 6. Work

One branch and one pull request, in three steps that each pass the gates:

1. Generator, static Table, theme values for `egui_extras`.
2. Shared scroll code extracted from `ScrollArea`; `rows`.
3. `RemoteRows`, `remote_rows`, a gallery page with a simulated slow server (latency,
   failures, live inserts, 1'000'000 rows; no network), a build-ui recipe for a
   remote table, the component map, CHANGES.

Tests:

- Snapshots of the demo table, selected, hovered and expanded rows, a
  checkbox column, a sideways scrolled table and placeholders, per style and
  mode.
- Column widths against widths taken from a browser for the demo table.
- Store unit tests, one or more per rule of 4.3.
- A random test: a fake server that inserts, deletes, delays, cuts and fails;
  after it settles, the drawn rows equal the server's, and the first visible
  row never moved except by the user.
- Scale: 1'000'000 rows, end to end; drawn rows at most the screen plus three,
  held rows within rule 1, rows placed to within 0.1 point at the end.
- Interaction: wheel, thumb, keys, Tab past the last drawn row, focus kept
  over a scroll, wheel passed to the parent at the ends.
- `ScrollArea` tests and snapshots unchanged.

## 7. Questions for the maintainer

1. New rows while the table stands at its top: keep still and count
   (`new_above`, recommended for this version), or glide to them?
2. `Table::row_height` as a new host setter?
3. Header and footer fixed in a windowed body?
