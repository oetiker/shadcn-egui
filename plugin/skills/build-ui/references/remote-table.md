# A table over rows on a server

`TableUi::remote_rows` shows a list of any length that lives on a server. A
`RemoteRows` store in the app's state holds the rows near the screen, at most
about 200 more than it shows. It asks for rows as the user scrolls, keeps the
view in place when the list changes, and draws placeholders where rows are
missing. It knows no transport: the app sends the requests of
`take_requests()` and hands in what comes back. At most one request is under
way.

In each frame, in this order:

1. Hand the messages of the network to the store: `answer`, `fail`, `changed`,
   `closed`, `reopen`.
2. Show the table with `t.remote_rows(&mut rows, |row, contents| ..)`.
3. Send `rows.take_requests()`.

Rows that are all in memory, sort, filter and columns: `table.md`.
`cargo run --example gallery --features fonts-all,icons-all`, section "Remote
table", plays a slow server with failures and live inserts.

## An `offset`/`limit` endpoint

`request.offset()` and `request.limit()` are the numbers for the URL,
`RowWindow::from_offset` builds the answer. `fetch` stands for the app's HTTP
client; replace its body.

```rust
use shadcn_egui::components::table::{
    Column, RemoteRows, RequestId, RowFailure, RowWindow, Table,
};
use std::sync::mpsc::{channel, Receiver, Sender};

struct Invoice {
    amount: String,
}

/// The body of `GET /invoices?offset=..&limit=..`.
struct Page {
    /// The rows in the whole list.
    total: u64,
    /// The index of the first of `rows`.
    offset: u64,
    /// Each with its key: what names the record for good, never its index.
    rows: Vec<(String, Invoice)>,
}

/// Blocks until the answer is there.
fn fetch(offset: u64, limit: usize) -> Result<Page, RowFailure> {
    // `Retry` for a timeout or a 5xx status: the store asks again after 1, 2,
    // 4, up to 30 seconds. `Final` where that is no use, as for 403.
    Err(RowFailure::Retry(format!("no server for rows {offset} + {limit}")))
}

struct Invoices {
    rows: RemoteRows<Invoice>,
    sender: Sender<(RequestId, Result<Page, RowFailure>)>,
    inbox: Receiver<(RequestId, Result<Page, RowFailure>)>,
}

impl Invoices {
    fn new() -> Self {
        let (sender, inbox) = channel();
        Self { rows: RemoteRows::new(), sender, inbox }
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        for (request, result) in self.inbox.try_iter() {
            match result {
                Ok(page) => {
                    let window = RowWindow::from_offset(page.total, page.offset, page.rows);
                    self.rows.answer(request, window);
                }
                Err(why) => self.rows.fail(request, why),
            }
        }

        // The table does not say why rows are missing. The line stays while
        // there is no error and never wraps, so that the table does not move.
        // Under the pointer it shows a cut text in full.
        ui.add(egui::Label::new(self.rows.error().unwrap_or_default()).truncate());
        Table::new().columns([Column::auto(), Column::remainder()]).show(ui, |t| {
            t.header(|r| {
                r.head("Invoice");
                r.head("Amount");
            });
            t.remote_rows(&mut self.rows, |row, invoice| {
                row.show(|r| {
                    r.text(invoice.key);
                    r.text(&invoice.amount);
                });
            });
            if self.rows.count() == Some(0) {
                t.row().show(|r| r.cell_span(2, |ui| ui.label("No results.")));
            }
        });

        for request in self.rows.take_requests() {
            // An index anchor, as `anchor_by_key` is off, has both.
            let (Some(offset), Some(limit)) = (request.offset(), request.limit()) else {
                continue;
            };
            let (sender, ctx) = (self.sender.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                // Fails only when the app has closed the table.
                sender.send((request.id, fetch(offset, limit))).ok();
                ctx.request_repaint();
            });
        }
    }
}
```

Another query, sort or filter: put it in the URL and call `rows.reset()`, which
drops the rows and starts at the top. `rows.reopen()` reads the same list again
and keeps the view.

## A server that keeps the list open

A server that holds the query's result and tells what changes in it. The first
request of a list has the kind `Open` and a new `ListId`; `Move` reads on in the
same list. `anchor_by_key(true)` lets the store ask for a row by its key, so the
view stays with its row however far it moves. `Socket` stands for the app's
connection.

```rust
use shadcn_egui::components::table::{
    ListId, RemoteRows, RequestId, RequestKind, RowAnchor, RowChange, RowFailure, RowWindow,
};
use std::collections::HashMap;

struct Invoice {
    amount: String,
}

/// What the app sends. The app numbers its lists and requests.
enum ToServer {
    /// Run the query and keep its result as `list`.
    Open { list: u64 },
    /// Send the row at `key`, else at `index`, and the rows around it.
    Read {
        list: u64,
        request: u64,
        key: Option<String>,
        index: Option<u64>,
        before: usize,
        after: usize,
    },
    Close { list: u64 },
}

/// What the server sends.
enum FromServer {
    Rows {
        request: u64,
        count: u64,
        first: u64,
        /// The index of the key's row. When the row is gone: the place it had,
        /// if the server can tell it, else `None`.
        anchor: Option<u64>,
        rows: Vec<(String, Invoice)>,
    },
    Failed { request: u64, why: String },
    /// Rows came, went or moved, from the index `from` on.
    Moved { list: u64, count: u64, from: u64 },
    /// One row has new contents and is where it was.
    Edited { list: u64, count: u64, index: u64, key: String, row: Invoice },
    Closed { list: u64, why: String },
    /// The connection is back; the server has forgotten all lists.
    Reconnected,
}

/// Its thread puts messages in the inbox and calls `Context::request_repaint`.
struct Socket;

impl Socket {
    fn send(&self, _: ToServer) {}
    fn received(&self) -> Vec<FromServer> {
        Vec::new()
    }
}

struct Invoices {
    // `RemoteRows::new().anchor_by_key(true)`
    rows: RemoteRows<Invoice>,
    socket: Socket,
    /// The open list, and its number at the server.
    list: Option<(ListId, u64)>,
    /// The requests under way, by their number at the server.
    requests: HashMap<u64, RequestId>,
    last_number: u64,
}

impl Invoices {
    fn number(&mut self) -> u64 {
        self.last_number += 1;
        self.last_number
    }

    /// The store's name of a list, if it is still the open one.
    fn list(&self, number: u64) -> Option<ListId> {
        self.list.filter(|list| list.1 == number).map(|list| list.0)
    }

    /// Before the table.
    fn receive(&mut self) {
        for message in self.socket.received() {
            match message {
                FromServer::Rows { request, count, first, anchor, rows } => {
                    if let Some(request) = self.requests.remove(&request) {
                        self.rows.answer(request, RowWindow { count, first, anchor, rows });
                    }
                }
                FromServer::Failed { request, why } => {
                    if let Some(request) = self.requests.remove(&request) {
                        self.rows.fail(request, RowFailure::Retry(why));
                    }
                }
                FromServer::Moved { list, count, from } => {
                    if let Some(list) = self.list(list) {
                        let stale_from = Some(from);
                        self.rows.changed(list, RowChange { count, stale_from, rows: vec![] });
                    }
                }
                FromServer::Edited { list, count, index, key, row } => {
                    if let Some(list) = self.list(list) {
                        let rows = vec![(index, key, row)];
                        self.rows.changed(list, RowChange { count, stale_from: None, rows });
                    }
                }
                FromServer::Closed { list, why } => {
                    if let Some(list) = self.list(list) {
                        self.list = None;
                        self.rows.closed(list, why);
                    }
                }
                FromServer::Reconnected => {
                    self.list = None;
                    self.rows.reopen();
                }
            }
        }
    }

    /// After the table.
    fn send(&mut self) {
        for request in self.rows.take_requests() {
            if request.kind == RequestKind::Open {
                // The store waits for nothing of the list before.
                self.requests.clear();
                if let Some((_, list)) = self.list.take() {
                    self.socket.send(ToServer::Close { list });
                }
                let list = self.number();
                self.list = Some((request.list, list));
                self.socket.send(ToServer::Open { list });
            }
            let Some((_, list)) = self.list else { continue };
            let number = self.number();
            self.requests.insert(number, request.id);
            let (key, index) = match request.anchor {
                RowAnchor::Index(index) => (None, Some(index)),
                RowAnchor::Key { key, index } => (Some(key), index),
            };
            self.socket.send(ToServer::Read {
                list,
                request: number,
                key,
                index,
                before: request.before,
                after: request.after,
            });
        }
    }
}
```

## What the server must do

- **Send more rows per answer than the screen shows.** A request asks for up to
  about 200 rows and the screen. Fewer in the answer are fine, but a limit below
  the screen's rows can leave rows blank while the list keeps changing.
- **Send rows without a gap**, from `first` on, and `count` for the whole list.
  Keys are unique in the list and stay with their record.
- **Answer `anchor: None` for a key that is gone**, never `Retry`. If the server
  can tell the place the row had in the sort order, it sends that place and its
  rows instead. After a `Retry` the store cannot know that the row is
  gone: blank rows may stay blank and old rows old while it asks again.
- **Tell every change**, or let the app call `reopen()`. `stale_from` is the first
  index whose row may have moved. Rows added at the end need it too: it is then
  the index of the first new row, and without it `count` is not looked at.
  `stale_from: None` is only for new contents of rows that stay in place.

Answers and changes may arrive in any order. However many changes come, the
store reads rows again every 250 ms at most.

## What the app must do

- **Call `Context::request_repaint` from the network thread** when a message has
  arrived, after it is in the inbox. egui sleeps otherwise, and the rows show
  only when the user moves the pointer. The store wakes the app by itself for
  its own timers.
- **Show `rows.error()`.** The table draws only placeholders, which stand still
  when no request will follow (after `Final` or `closed`). A button that calls
  `rows.reopen()` then tries again.
- **Offer the way to new rows.** Away from the top nothing moves when rows come
  there; `rows.new_above()` counts them, for a button that calls
  `rows.scroll_to_first()`. At the top they glide into view.

## Limits

- The table takes the height that its `Ui` has left. In a vertical scroll area
  that is what the view leaves below the content above the table, and one row
  at least: give the table its height there, with `Table::height`.
- The limits of `table.md` hold too. All rows have one height: a control higher
  than the row's text, such as a `Button`, needs `Table::row_height`.
- Tab leaves the table at a row that is not loaded yet.
- Without `anchor_by_key` the view keeps its row while about 100 rows at most come
  or go above it between two answers, and fewer when the server sends fewer
  rows than it is asked for. Beyond that the table stays at its index and
  shows other rows. With keys there is no such limit.
- The place in the list is not saved: after a restart of the app the table opens
  at the top. `scroll_to_row` or `scroll_to_key` right after `RemoteRows::new()`
  opens it elsewhere.
