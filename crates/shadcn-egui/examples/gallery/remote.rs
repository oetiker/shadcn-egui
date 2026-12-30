//! The gallery's section "Remote table": a table over 1'000'000 records of a
//! server, which this file simulates. It has no thread and no clock of its own,
//! as it also runs in the browser: the time comes from egui.
//! The server sorts and filters; the columns are the table's own matter.
//! No payments come while the section is out of view. Within one height of the
//! window it is still laid out, so Tab gets into the rows and answers arrive;
//! farther away, unless it has the focus, all of it stands still.

use shadcn_egui::components::badge::{Badge, BadgeVariant};
use shadcn_egui::components::button::{Button, ButtonVariant};
use shadcn_egui::components::checkbox::Checkbox;
use shadcn_egui::components::field::{Field, FieldLabel};
use shadcn_egui::components::slider::Slider;
use shadcn_egui::components::table::{
    Column, ListId, RemoteRows, RequestId, RowAnchor, RowChange, RowFailure, RowRequest, RowWindow,
    SortState, Table, TableColumnsMenu, TableHead, TableView,
};
use shadcn_egui::icons::lucide;
use shadcn_egui::layout;
use std::ops::RangeInclusive;
use std::time::Duration;

const RECORDS: u64 = 1_000_000;
/// Milliseconds.
const LATENCY: RangeInclusive<f32> = 50.0..=2000.0;
/// The space between the section's parts (`gap-4`).
const GAP: f32 = 16.0;
/// The space between badges (`gap-2`).
const BADGE_GAP: f32 = 8.0;
/// The space between the controls (`gap-8`).
const CONTROL_GAP: f32 = 32.0;
/// The space between the filter's checkboxes (`gap-3`).
const FILTER_GAP: f32 = 12.0;
/// The width of a control (`w-56`).
const CONTROL_WIDTH: f32 = 224.0;
/// The height of the table (`h-96`).
const TABLE_HEIGHT: f32 = 384.0;

/// Why a request fails.
const UNAVAILABLE: &str = "503 Service Unavailable";

const STATUSES: [&str; 3] = ["Paid", "Pending", "Unpaid"];
/// The statuses of the payments, as places in [`STATUSES`], over and over: the
/// place of a payment in a filtered list then follows from its number too.
const PATTERN: [usize; 10] = [0, 0, 1, 0, 2, 0, 1, 0, 0, 2];
const ROUND: u64 = PATTERN.len() as u64;

/// A record's contents.
#[derive(Clone, Debug, PartialEq)]
struct Payment {
    status: &'static str,
    method: &'static str,
    amount: String,
}

/// The record with this number, made up from the number: nothing is stored.
fn payment(number: u64) -> Payment {
    let mixed = number.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32;
    let cents = mixed % 100_000;
    Payment {
        status: STATUSES[PATTERN[(number % ROUND) as usize]],
        method: ["Credit Card", "PayPal", "Bank Transfer"][(mixed % 3) as usize],
        amount: format!("${}.{:02}", cents / 100, cents % 100),
    }
}

/// Which payments a list has, and in which order.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Query {
    /// By the number, the greatest first unless this is set.
    oldest_first: bool,
    /// The chosen ones of [`STATUSES`]. Without any the list has all payments.
    statuses: [bool; 3],
}

impl Query {
    fn is_filtered(&self) -> bool {
        self.statuses.contains(&true)
    }

    /// The payments of the first round that the list has.
    fn round(&self) -> Vec<u64> {
        let has = |key: &u64| !self.is_filtered() || self.statuses[PATTERN[*key as usize]];
        (0..ROUND).filter(has).collect()
    }

    /// How many of the payments before this `number` the list has.
    fn before(&self, number: u64) -> u64 {
        let round = self.round();
        let rest = round.iter().filter(|key| **key < number % ROUND).count();
        number / ROUND * round.len() as u64 + rest as u64
    }

    /// The number of the payment that has `before` others of the list before it.
    fn number(&self, before: u64) -> u64 {
        let round = self.round();
        let len = round.len() as u64;
        before / len * ROUND + round[(before % len) as usize]
    }
}

/// What the network brings.
enum Message {
    Answer(RequestId, RowWindow<Payment, u64>),
    Failed(RequestId, RowFailure),
    Changed(ListId, RowChange<Payment, u64>),
}

/// A server with payments and the slow network to it. A payment's key is its
/// number, from 0 for the oldest. A new one is the first of a list or the last,
/// so the place of each follows from its key.
struct Server {
    /// Of all payments, whatever the open list shows.
    count: u64,
    /// The seconds a message takes, there and back.
    latency: f64,
    /// The share of the requests that fail.
    failures: f64,
    /// New payments per second.
    inserts: f64,
    /// The time of the last insert, or since when there are none. `None` until
    /// the section is first in view.
    inserted: Option<f64>,
    /// The open list, and what it shows.
    list: Option<(ListId, Query)>,
    requests: u64,
    /// The messages on their way, with the time they arrive.
    messages: Vec<(f64, Message)>,
    /// The state of the generator that picks the failures.
    random: u64,
}

impl Server {
    fn new() -> Self {
        Self {
            count: RECORDS,
            latency: 0.3,
            failures: 0.0,
            inserts: 1.0,
            inserted: None,
            list: None,
            requests: 0,
            messages: Vec::new(),
            random: 1,
        }
    }

    /// The new payments since the last call. The open list hears of them.
    fn insert_due(&mut self, now: f64) {
        let since = *self.inserted.get_or_insert(now);
        let new = ((now - since) * self.inserts).floor();
        if self.inserts <= 0.0 {
            self.inserted = Some(now);
        } else if new >= 1.0 {
            self.inserted = Some(since + new / self.inserts);
            self.insert(now, new as u64);
        }
    }

    /// No payments come for this long.
    fn pause(&mut self, seconds: f64) {
        if let Some(inserted) = &mut self.inserted {
            *inserted += seconds;
        }
    }

    /// Adds new payments. The open list hears of them.
    fn insert(&mut self, now: f64, new: u64) {
        let old = self.count;
        self.count += new;
        let Some((list, query)) = self.list else {
            return;
        };
        let (old, count) = (query.before(old), query.before(self.count));
        if count > old {
            let change = RowChange {
                count,
                stale_from: Some(if query.oldest_first { old } else { 0 }),
                rows: Vec::new(),
            };
            self.send(now, Message::Changed(list, change));
        }
    }

    fn send(&mut self, now: f64, message: Message) {
        self.messages.push((now + self.latency, message));
    }

    /// Takes a request for the rows of a query. Its answer arrives later.
    fn ask(&mut self, now: f64, request: &RowRequest<u64>, query: Query) {
        self.requests += 1;
        self.list = Some((request.list, query));
        let message = if self.random() < self.failures {
            let why = UNAVAILABLE.to_owned();
            Message::Failed(request.id, RowFailure::Retry(why))
        } else {
            Message::Answer(request.id, self.window(request, query))
        };
        self.send(now, message);
    }

    /// The rows a request asks for, as far as the list has them.
    fn window(&self, request: &RowRequest<u64>, query: Query) -> RowWindow<Payment, u64> {
        let count = query.before(self.count);
        // Between a place in the list and the one from the oldest on: the same
        // way there and back.
        let place = |at: u64| {
            if query.oldest_first {
                at
            } else {
                count - 1 - at
            }
        };
        let (at, anchor) = match request.anchor {
            RowAnchor::Index(index) => (index, None),
            RowAnchor::Key { key, .. } => {
                // No payment is ever deleted, and another query starts without
                // a key. A server that finds no place for
                // the key answers with `anchor: None` and no rows.
                let at = place(query.before(key));
                (at, Some(at))
            }
        };
        let first = at.saturating_sub(request.before as u64).min(count);
        let end = at.saturating_add(request.after as u64 + 1).min(count);
        let keys = (first..end).map(|at| query.number(place(at)));
        RowWindow {
            count,
            first,
            anchor,
            rows: keys.map(|key| (key, payment(key))).collect(),
        }
    }

    /// The messages that have arrived, the earliest first.
    fn receive(&mut self, now: f64) -> Vec<Message> {
        self.messages.sort_by(|a, b| a.0.total_cmp(&b.0));
        let arrived = self.messages.partition_point(|(at, _)| *at <= now);
        (self.messages.drain(..arrived))
            .map(|(_, message)| message)
            .collect()
    }

    /// When there is something to do next: a message arrives, or a payment if
    /// `payments` come.
    fn next(&self, payments: bool) -> Option<f64> {
        let inserted = self.inserted.filter(|_| payments && self.inserts > 0.0);
        let insert = inserted.map(|at| at + 1.0 / self.inserts);
        let messages = self.messages.iter().map(|(at, _)| *at);
        messages.chain(insert).min_by(f64::total_cmp)
    }

    /// From 0 to below 1 (xorshift).
    fn random(&mut self) -> f64 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 11) as f64 / (1_u64 << 53) as f64
    }
}

/// The section: the store of the table, the server and the controls for it.
pub struct RemoteTable {
    rows: RemoteRows<Payment, u64>,
    /// How the user sorts and filters the rows.
    query: Query,
    /// The hidden and moved columns.
    view: TableView,
    server: Server,
    /// The time of the last pass, and whether the section was in view in it.
    last: (f64, bool),
    /// Whether something in the section had the focus in the last pass.
    focused: bool,
    /// Milliseconds.
    latency: f32,
    /// Percent of the requests.
    failures: f32,
    /// New payments per second.
    inserts: f32,
}

impl RemoteTable {
    pub fn new() -> Self {
        let server = Server::new();
        Self {
            rows: RemoteRows::new().anchor_by_key(true),
            query: Query::default(),
            view: TableView::new(),
            latency: (server.latency * 1000.0) as f32,
            failures: (server.failures * 100.0) as f32,
            inserts: server.inserts as f32,
            server,
            last: (0.0, false),
            focused: false,
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        let now = ui.input(|i| i.time);
        let (last, in_view) = self.last;
        if !in_view {
            self.server.pause(now - last);
        }
        self.receive(now);
        let layer = ui.layer_id();
        let widgets_before = (ui.ctx()).viewport(|v| v.this_pass.widgets.get_layer(layer).count());
        let (place, laid_out) = layout::vstack(ui, GAP, |ui| {
            let top = ui.cursor().top();
            self.controls(ui);
            self.state(ui);
            let size = egui::vec2(ui.available_width(), TABLE_HEIGHT);
            let table = egui::Rect::from_min_size(ui.cursor().min, size);
            let laid_out = self.focused || is_near(ui, table.with_min_y(top));
            if laid_out {
                ui.scope(|ui| {
                    ui.set_min_height(TABLE_HEIGHT);
                    self.table(ui);
                });
            } else {
                // The store would wake the app from time to time, to ask again
                // for rows that do not come.
                ui.allocate_space(size);
            }
            (ui.min_rect(), laid_out)
        });
        let focus = ui.memory(|m| m.focused());
        self.focused = ui.ctx().viewport(|v| {
            let mut widgets = v.this_pass.widgets.get_layer(layer).skip(widgets_before);
            widgets.any(|w| Some(w.id) == focus)
        });
        let in_view = ui.is_rect_visible(place);
        self.last = (now, in_view);
        if !laid_out {
            return;
        }
        for request in self.rows.take_requests() {
            self.server.ask(now, &request, self.query);
        }
        // An app with a network has its thread wake it in place of this.
        if let Some(at) = self.server.next(in_view) {
            let wait = Duration::from_secs_f64((at - now).max(0.0));
            ui.ctx().request_repaint_after(wait);
        }
    }

    /// How many requests the server has got.
    #[cfg(test)]
    pub fn requests(&self) -> u64 {
        self.server.requests
    }

    /// Hands the store what the network brought.
    fn receive(&mut self, now: f64) {
        self.server.latency = f64::from(self.latency) / 1000.0;
        self.server.failures = f64::from(self.failures) / 100.0;
        self.server.inserts = f64::from(self.inserts);
        self.server.insert_due(now);
        for message in self.server.receive(now) {
            match message {
                Message::Answer(request, window) => {
                    self.rows.answer(request, window);
                }
                Message::Failed(request, why) => self.rows.fail(request, why),
                Message::Changed(list, change) => self.rows.changed(list, change),
            }
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        layout::wrap_row(ui, CONTROL_GAP, |ui| {
            control(ui, "Latency", " ms", &mut self.latency, LATENCY, 50.0);
            let failures = &mut self.failures;
            control(ui, "Failed requests", " %", failures, 0.0..=100.0, 5.0);
            let inserts = &mut self.inserts;
            control(ui, "New rows per second", "", inserts, 0.0..=10.0, 1.0);
        });
    }

    /// What the store and the server tell, and the way to the new rows.
    fn state(&mut self, ui: &mut egui::Ui) {
        let above = self.rows.new_above();
        let mut to_top = false;
        let count = self.rows.count().map_or("…".to_owned(), |n| n.to_string());
        let outline = |text: String| Some(Badge::new(text).variant(BadgeVariant::Outline));
        let error = |why: &str| Badge::new(why).variant(BadgeVariant::Destructive);
        let badges = [
            outline(format!("Rows: {count}")),
            outline(format!("Requests: {}", self.server.requests)),
            outline(format!("New above: {above}")),
            self.rows.error().map(error),
        ];
        let longest = [
            outline("Rows: 00000000".to_owned()),
            outline("Requests: 00000".to_owned()),
            outline("New above: 000000".to_owned()),
            Some(error(UNAVAILABLE)),
        ];
        let sizes = longest.into_iter().flatten().map(|b| size_of(ui, b));
        let room = wrapped_height(&sizes.collect::<Vec<_>>(), ui.available_width());
        layout::vstack(ui, BADGE_GAP, |ui| {
            layout::wrap_row(ui, BADGE_GAP, |ui| {
                let button = Button::new("Show new rows")
                    .icon(lucide::ARROW_UP)
                    .variant(ButtonVariant::Outline);
                to_top = ui.add_enabled(above > 0, button).clicked();
                ui.add(TableColumnsMenu::new("Columns", &columns(), &mut self.view));
            });
            // Room for the lines of the longest texts: the table stands still
            // while the count is loading, and with an error.
            layout::vstack(ui, 0.0, |ui| {
                ui.set_min_height(room);
                layout::wrap_row(ui, BADGE_GAP, |ui| {
                    // The last one: the table does not say why rows are missing.
                    for badge in badges.into_iter().flatten() {
                        ui.add(badge);
                    }
                });
            });
        });
        if to_top {
            self.rows.scroll_to_first();
        }
    }

    fn table(&mut self, ui: &mut egui::Ui) {
        let Self {
            rows, query, view, ..
        } = self;
        let old = *query;
        Table::new()
            .id_salt("remote")
            .height(TABLE_HEIGHT)
            .columns(columns())
            .view(view)
            .show(ui, |t| {
                t.header(|r| {
                    let sort = if query.oldest_first {
                        SortState::Ascending
                    } else {
                        SortState::Descending
                    };
                    let number = TableHead::new("Payment").sort(sort).show(r);
                    query.oldest_first ^= number.sort_clicked();
                    let status = TableHead::new("Status");
                    let is_filtered = query.is_filtered();
                    status.show_filter(r, is_filtered, |ui| statuses(ui, query));
                    r.head("Method");
                    r.head("Amount");
                });
                if *query != old {
                    rows.reset();
                }
                t.remote_rows(rows, |row, payment| {
                    row.show(|r| {
                        r.text(name(*payment.key));
                        r.text(payment.status);
                        r.text(payment.method);
                        r.text(&payment.amount);
                    });
                });
            });
    }
}

fn columns() -> [Column; 4] {
    [
        Column::auto().id("payment").name("Payment").hideable(false),
        Column::auto().id("status").name("Status"),
        Column::remainder().id("method").name("Method"),
        Column::auto()
            .id("amount")
            .name("Amount")
            .align(egui::Align::Max),
    ]
}

/// The status filter: a checkbox for each.
fn statuses(ui: &mut egui::Ui, query: &mut Query) {
    layout::vstack(ui, FILTER_GAP, |ui| {
        for (name, on) in STATUSES.iter().zip(&mut query.statuses) {
            Field::new().horizontal().id_salt(name).show(ui, |ui| {
                ui.add(Checkbox::new(on));
                ui.add(FieldLabel::new(*name));
            });
        }
    });
}

/// The size of a badge, which does not show.
fn size_of(ui: &mut egui::Ui, badge: Badge) -> egui::Vec2 {
    let builder = egui::UiBuilder::new().id_salt("size").invisible();
    ui.new_child(builder.sizing_pass()).add(badge).rect.size()
}

/// The height of badges of these sizes in a `wrap_row` of this width.
fn wrapped_height(badges: &[egui::Vec2], width: f32) -> f32 {
    let line = badges.iter().map(|size| size.y).fold(0.0, f32::max);
    let (mut height, mut x) = (line, 0.0);
    for size in badges {
        if x > 0.0 && x + size.x > width {
            height += BADGE_GAP + line;
            x = 0.0;
        }
        x += size.x + BADGE_GAP;
    }
    height
}

/// Whether this is in the window, or within one height of the window from it.
fn is_near(ui: &egui::Ui, place: egui::Rect) -> bool {
    let window = ui.ctx().content_rect();
    let near = window.expand2(egui::vec2(0.0, window.height()));
    near.y_range().intersects(place.y_range())
}

/// The name of the payment with this key.
fn name(key: u64) -> String {
    format!("PAY-{:07}", key + 1)
}

/// A slider below a label that tells its value.
fn control(
    ui: &mut egui::Ui,
    name: &str,
    unit: &str,
    value: &mut f32,
    range: RangeInclusive<f32>,
    step: f32,
) {
    // A `vstack` wraps as a whole in a `wrap_row`, which a plain scope does not.
    layout::vstack(ui, 0.0, |ui| {
        ui.set_max_width(CONTROL_WIDTH);
        let text = format!("{name}: {value}{unit}");
        let slider = Slider::new(value, range).step(step).label(name);
        let field = Field::new().label(text).id_salt(name);
        field.show(ui, |ui| ui.add(slider));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Gallery, GalleryState};
    use egui::accesskit::Role;
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    use egui_kittest::Harness;
    use shadcn_egui::components::table::RequestKind;

    type Section = Harness<'static, RemoteTable>;

    /// The section alone at 60 frames per second. No rows come before the test
    /// says so.
    fn section() -> Section {
        let mut section = RemoteTable::new();
        section.inserts = 0.0;
        harness(1.0 / 60.0, egui::vec2(1000.0, 700.0), section, |ui, s| {
            s.show(ui)
        })
    }

    /// The whole gallery. No rows come before the test says so.
    fn gallery(step: f32, size: egui::Vec2) -> Harness<'static, Gallery> {
        let mut gallery = Gallery::new(GalleryState::default());
        gallery.remote.inserts = 0.0;
        harness(step, size, gallery, |ui, g| g.show(ui))
    }

    fn harness<S: 'static>(
        step: f32,
        size: egui::Vec2,
        state: S,
        show: fn(&mut egui::Ui, &mut S),
    ) -> Harness<'static, S> {
        let mut themed = false;
        Harness::builder()
            .with_size(size)
            .with_step_dt(step)
            .build_ui_state(
                move |ui, state: &mut S| {
                    if !std::mem::replace(&mut themed, true) {
                        shadcn_egui::Preset::default().apply(ui.ctx());
                    }
                    show(ui, state);
                },
                state,
            )
    }

    /// Turns the wheel over the table by this many points.
    fn wheel(h: &mut Harness<'_, Gallery>, at: egui::Pos2, down: f32) {
        h.event(egui::Event::PointerMoved(at));
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -down),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(30);
    }

    /// Whether some of the section is in the window.
    fn in_view(h: &Harness<'_, Gallery>) -> bool {
        let button = h.get_by_label("Show new rows").rect();
        h.ctx.content_rect().contains_rect(button)
    }

    fn frames(h: &mut Section, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            h.step();
        }
    }

    fn text_top<S>(h: &Harness<'_, S>, text: &str) -> Option<f32> {
        let node = h.query_all_by_label(text).next()?;
        Some(node.rect().top())
    }

    fn delay<S>(h: &Harness<'_, S>) -> Duration {
        h.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay
    }

    /// A request for the row at `anchor`, one row before and one after.
    fn request(anchor: RowAnchor<u64>) -> RowRequest<u64> {
        let mut store: RemoteRows<Payment, u64> = RemoteRows::new();
        store.begin_frame(0.0);
        store.end_frame(
            0.0,
            shadcn_egui::components::table::RowsShown {
                first: 0,
                offset: 0.0,
                drawn: 0..1,
                screen_rows: 1.0,
                user_input: false,
                focus: None,
            },
        );
        let mut request = store.take_requests().remove(0);
        assert_eq!(request.kind, RequestKind::Open);
        (request.anchor, request.before, request.after) = (anchor, 1, 1);
        request
    }

    /// The keys a server sends for `anchor`, the newest payment first.
    fn keys(server: &mut Server, anchor: RowAnchor<u64>) -> (u64, Vec<u64>) {
        let window = server.window(&request(anchor), Query::default());
        assert_eq!(window.count, server.count);
        (window.first, window.rows.iter().map(|row| row.0).collect())
    }

    /// Every query, against a list that is really sorted and filtered.
    #[test]
    fn the_server_sorts_and_filters() {
        for bits in 0..16 {
            let bit = |at: usize| bits >> at & 1 == 1;
            let query = Query {
                oldest_first: bit(3),
                statuses: [bit(0), bit(1), bit(2)],
            };
            let list = |count: u64| {
                let chosen = |key: &u64| {
                    let status = payment(*key).status;
                    let at = STATUSES.iter().position(|s| *s == status);
                    bits % 8 == 0 || bit(at.expect("a known status"))
                };
                let mut keys: Vec<u64> = (0..count).filter(chosen).collect();
                if !query.oldest_first {
                    keys.reverse();
                }
                keys
            };
            let mut server = Server::new();
            server.count = 23;
            for new in [0, 1, 2, 3, 1, 1, 9, 1, 1, 1] {
                let old = list(server.count);
                server.ask(0.0, &request(RowAnchor::Index(0)), query);
                server.receive(f64::MAX);
                server.insert(0.0, new);
                let now = list(server.count);
                let told = server.receive(f64::MAX).pop().map(|message| match message {
                    Message::Changed(_, change) => (change.count, change.stale_from),
                    _ => panic!("no answer is due"),
                });
                let same = old.iter().zip(&now).take_while(|(a, b)| a == b).count();
                let moved = (old != now).then_some((now.len() as u64, Some(same as u64)));
                assert_eq!(told, moved, "{query:?} {new}");

                for (at, &key) in now.iter().enumerate() {
                    let rows = &now[at.saturating_sub(1)..(at + 2).min(now.len())];
                    let index = Some(at as u64);
                    for (anchor, place) in [
                        (RowAnchor::Index(at as u64), None),
                        (RowAnchor::Key { key, index: None }, index),
                    ] {
                        let window = server.window(&request(anchor), query);
                        assert_eq!(window.count, now.len() as u64);
                        assert_eq!(window.first, at.saturating_sub(1) as u64);
                        assert_eq!(window.anchor, place);
                        let keys: Vec<u64> = window.rows.iter().map(|row| row.0).collect();
                        assert_eq!(keys, rows, "{query:?} {at}");
                    }
                }
            }
        }
    }

    /// The lowest control with this name: the page's cards above the section
    /// have some of the same names.
    fn control_named<'t, S>(
        h: &'t Harness<'_, S>,
        role: Role,
        name: &'t str,
    ) -> egui_kittest::Node<'t> {
        let nodes = h.query_all_by_role_and_label(role, name);
        let lowest = nodes.max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
        lowest.unwrap_or_else(|| panic!("no {role:?} {name:?}"))
    }

    fn click(h: &mut Section, role: Role, name: &str) {
        control_named(h, role, name).click();
        frames(h, 1.0);
    }

    /// The statuses of the rows in view, from the top.
    fn statuses(h: &Section) -> Vec<String> {
        let mut rows: Vec<_> = (STATUSES.iter())
            .flat_map(|status| h.query_all_by_label(status))
            .filter(|n| n.accesskit_node().role() != Role::CheckBox)
            .map(|n| (n.rect().top(), n.accesskit_node().label()))
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.into_iter().filter_map(|row| row.1).collect()
    }

    #[test]
    fn a_click_on_the_head_sorts() {
        let mut h = section();
        frames(&mut h, 1.0);
        h.state_mut().rows.scroll_to_index(500);
        frames(&mut h, 1.0);
        click(&mut h, Role::Button, "Payment");
        let first = text_top(&h, "PAY-0000001").expect("the oldest is at the top");
        assert!(text_top(&h, "PAY-0000002") > Some(first));
        h.get_by_label("Rows: 1000000");
        // New ones come at the end, which the badge does not count.
        h.state_mut().inserts = 10.0;
        frames(&mut h, 2.0);
        h.state_mut().inserts = 0.0;
        frames(&mut h, 1.0);
        assert_eq!(text_top(&h, "PAY-0000001"), Some(first));
        h.get_by_label("New above: 0");
        let count = h.state().server.count;
        assert!(count > RECORDS + 10);
        h.get_by_label(&format!("Rows: {count}"));
        h.state_mut().rows.scroll_to_last();
        frames(&mut h, 1.0);
        assert!(text_top(&h, &name(count - 1)).is_some());

        click(&mut h, Role::Button, "Payment");
        assert_eq!(text_top(&h, &name(count - 1)), Some(first));
        assert!(!h.state().rows.is_loading());
    }

    #[test]
    fn the_filter_shows_the_chosen_statuses() {
        let mut h = section();
        frames(&mut h, 1.0);
        h.state_mut().rows.scroll_to_index(500);
        click(&mut h, Role::Button, "Filter Status");
        // It stays open over a choice.
        click(&mut h, Role::CheckBox, "Pending");
        let shown = statuses(&h);
        assert!(shown.len() > 5 && shown.iter().all(|status| status == "Pending"));
        h.get_by_label("Rows: 200000");
        click(&mut h, Role::CheckBox, "Unpaid");
        let shown = statuses(&h);
        assert!(shown.len() > 5);
        for status in STATUSES {
            let shows = shown.iter().any(|other| other == status);
            assert_eq!(shows, status != "Paid", "{shown:?}");
        }
        h.get_by_label("Rows: 400000");

        // The others come at their rate, but only the chosen ones count.
        h.key_press(egui::Key::Escape);
        h.state_mut().inserts = 10.0;
        frames(&mut h, 3.0);
        h.state_mut().inserts = 0.0;
        frames(&mut h, 1.0);
        let new = h.state().server.count - RECORDS;
        assert!((28..=31).contains(&new), "{new}");
        let is_paid = |key: &u64| payment(*key).status == "Paid";
        let paid = (RECORDS..RECORDS + new).filter(is_paid).count() as u64;
        h.get_by_label(&format!("Rows: {}", 400_000 + new - paid));
        let shown = statuses(&h);
        assert!(paid > 0 && shown.len() > 5);
        assert!(!shown.iter().any(|status| status == "Paid"));

        // Without a choice all are there again.
        click(&mut h, Role::Button, "Filter Status");
        click(&mut h, Role::CheckBox, "Pending");
        click(&mut h, Role::CheckBox, "Unpaid");
        h.get_by_label(&format!("Rows: {}", RECORDS + new));
    }

    /// Far down in a sorted and filtered list the rows keep their places.
    #[test]
    fn rows_that_come_do_not_move_a_filtered_view() {
        for oldest_first in [false, true] {
            let mut h = section();
            h.state_mut().query = Query {
                oldest_first,
                statuses: [false, true, false],
            };
            frames(&mut h, 1.0);
            h.state_mut().rows.scroll_to_index(100_000);
            frames(&mut h, 1.0);
            let (key, _) = h.state().rows.get(100_003).expect("a row in view");
            let text = name(*key);
            let top = text_top(&h, &text).expect("a row in view");
            h.state_mut().inserts = 10.0;
            for _ in 0..180 {
                h.step();
                assert_eq!(text_top(&h, &text), Some(top));
            }
            h.state_mut().inserts = 0.0;
            frames(&mut h, 1.0);
            let new = h.state().rows.count().expect("an answer") - 200_000;
            assert!((5..=7).contains(&new), "{new}");
            let above = if oldest_first { 0 } else { new };
            assert_eq!(h.state().rows.new_above(), above);
        }
    }

    #[test]
    fn the_menu_and_a_drag_change_the_columns() {
        let mut h = section();
        frames(&mut h, 1.0);
        click(&mut h, Role::Button, "Columns");
        click(&mut h, Role::CheckBox, "Method");
        assert_eq!(text_top(&h, "PayPal"), None);
        click(&mut h, Role::CheckBox, "Method");
        assert!(text_top(&h, "PayPal").is_some());
        let left = |h: &Section, head| control_named(h, Role::Button, head).rect().left();
        assert!(left(&h, "Payment") < left(&h, "Filter Status"));
        click(&mut h, Role::Button, "Move Status up");
        assert!(left(&h, "Payment") > left(&h, "Filter Status"));
        h.key_press(egui::Key::Escape);
        frames(&mut h, 0.5);

        // From the text before the filter's button to the right end.
        let filter = control_named(&h, Role::Button, "Filter Status").rect();
        let from = filter.left_center() - egui::vec2(20.0, 0.0);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        h.event(egui::Event::PointerMoved(from));
        h.event(button(from, true));
        h.step();
        let to = egui::pos2(990.0, from.y);
        for at in [from + egui::vec2(30.0, 0.0), to] {
            h.event(egui::Event::PointerMoved(at));
            frames(&mut h, 0.1);
        }
        h.event(button(to, false));
        frames(&mut h, 0.5);
        assert!(left(&h, "Filter Status") > 800.0);
        let requests = h.state().server.requests;
        assert_eq!(requests, 1, "columns need no other rows");
    }

    /// A popover whose button leaves the view closes, and the section is at
    /// rest as without it.
    #[test]
    fn a_popover_closes_out_of_view() {
        for (button, inside) in [("Columns", "Method"), ("Filter Status", "Unpaid")] {
            // Out of view altogether, and by so much that the rows still show.
            for down in [-5000.0, 1.0] {
                let mut h = gallery(0.1, egui::vec2(1280.0, 300.0));
                h.state_mut().remote.inserts = 10.0;
                h.state_mut().open("#remote-table");
                h.run_steps(20);
                let place = control_named(&h, Role::Button, button).rect();
                control_named(&h, Role::Button, button).click();
                h.run_steps(5);
                assert!(h.query_by_role_and_label(Role::CheckBox, inside).is_some());
                control_named(&h, Role::CheckBox, inside).focus();
                h.run_steps(5);
                assert!(h.query_by_role_and_label(Role::CheckBox, inside).is_some());

                let down = if down > 0.0 {
                    place.bottom() + 20.0
                } else {
                    down
                };
                wheel(&mut h, egui::pos2(1270.0, 290.0), down);
                let open = h.query_by_role_and_label(Role::CheckBox, inside);
                assert!(open.is_none(), "{button} {down}");
                if down > 0.0 {
                    let rows = h.query_all_by_label_contains("PAY-");
                    let window = h.ctx.content_rect();
                    let shown = rows.filter(|row| window.contains_rect(row.rect()));
                    assert!(shown.count() > 0, "{button}");
                    continue;
                }
                let state = |h: &Harness<'_, Gallery>| {
                    let server = &h.state().remote.server;
                    (server.count, server.requests)
                };
                let left = state(&h);
                h.run_steps(50);
                assert_eq!(state(&h), left, "{button}");
                assert_eq!(delay(&h), Duration::MAX, "{button}");
            }
        }
    }

    /// From the button above the badges to the head of the table.
    fn state_height<S>(h: &Harness<'_, S>) -> f32 {
        let head = control_named(h, Role::Button, "Payment").rect();
        head.top() - h.get_by_label("Show new rows").rect().top()
    }

    /// The table stands where it was. A table that does not scroll sideways, as
    /// an empty one in a narrow window, draws its head a part of a pixel off.
    #[track_caller]
    fn assert_stands<S>(h: &Harness<'_, S>, before: f32, what: &str) {
        let now = state_height(h);
        assert!((now - before).abs() < 0.5, "{what}: {before} to {now}");
    }

    /// Whatever the badges tell, the table stands still below them.
    #[test]
    fn the_table_does_not_move() {
        // On both sides of the widths where the badges take a line less (320,
        // 570) and the table stops to scroll sideways (400), and between them.
        for width in [280, 310, 320, 360, 400, 560, 570, 900] {
            let size = egui::vec2(width as f32, 700.0);
            let mut section = RemoteTable::new();
            section.inserts = 0.0;
            let mut h = harness(0.1, size, section, |ui, s| s.show(ui));
            h.run_steps(10);
            let before = state_height(&h);
            let watch = |h: &mut Section, what: &str| {
                for _ in 0..8 {
                    h.step();
                    assert_stands(h, before, &format!("{width}: {what}"));
                }
            };
            control_named(&h, Role::Button, "Payment").click();
            watch(&mut h, "sort");
            control_named(&h, Role::Button, "Filter Status").click();
            watch(&mut h, "open");
            for status in STATUSES {
                control_named(&h, Role::CheckBox, status).click();
                watch(&mut h, status);
            }
            h.key_press(egui::Key::Escape);
            h.state_mut().failures = 100.0;
            control_named(&h, Role::Button, "Payment").click();
            watch(&mut h, "failure");
            assert!(h.query_by_label("503 Service Unavailable").is_some());
            h.state_mut().failures = 0.0;
            for count in [0, 7, 99_999_999] {
                h.state_mut().server.count = count;
                h.state_mut().server.requests = count / 10_000;
                h.state_mut().rows.reset();
                watch(&mut h, &count.to_string());
            }
        }
    }

    /// Nor in the whole gallery, in windows where the badges once lost a line
    /// while the count was loading.
    #[test]
    fn the_table_does_not_move_in_the_gallery() {
        for width in [390.0, 402.0, 412.0, 940.0] {
            let mut h = gallery(0.1, egui::vec2(width, 900.0));
            h.state_mut().open("#remote-table");
            h.run_steps(20);
            let loads = |h: &Harness<'_, Gallery>| h.query_by_label("Rows: 1000000").is_none();
            assert!(!loads(&h), "{width}");
            let before = state_height(&h);
            control_named(&h, Role::Button, "Payment").click();
            let mut loading = 0;
            for _ in 0..12 {
                h.step();
                loading += usize::from(loads(&h));
                assert_stands(&h, before, &width.to_string());
            }
            assert!(loading > 0 && !loads(&h), "{width}: {loading}");
        }
    }

    #[test]
    fn a_new_payment_moves_the_others_down() {
        let mut server = Server::new();
        let middle = RowAnchor::Index(10);
        assert_eq!(
            keys(&mut server, middle.clone()),
            (9, vec![999_990, 999_989, 999_988])
        );
        server.insert(0.0, 2);
        assert_eq!(
            keys(&mut server, middle),
            (9, vec![999_992, 999_991, 999_990])
        );
        let key = RowAnchor::Key {
            key: 999_989,
            index: Some(10),
        };
        assert_eq!(
            keys(&mut server, key),
            (11, vec![999_990, 999_989, 999_988])
        );
        assert_eq!(
            keys(&mut server, RowAnchor::Index(0)),
            (0, vec![1_000_001, 1_000_000])
        );
        assert_eq!(
            keys(&mut server, RowAnchor::Index(1_000_001)),
            (1_000_000, vec![1, 0])
        );
        assert_eq!(keys(&mut server, RowAnchor::Index(2_000_000)).1, []);
    }

    #[test]
    fn every_control_can_be_reached() {
        for width in [1280.0, 800.0, 480.0, 360.0] {
            let mut h = gallery(1.0 / 60.0, egui::vec2(width, 900.0));
            h.state_mut().remote.failures = 100.0;
            h.state_mut().open("#remote-table");
            h.run_steps(60);
            let why = h.get_by_label("503 Service Unavailable").rect();
            let sliders = h.query_all_by_role(Role::Slider);
            let names = ["Latency", "Failed requests", "New rows per second"];
            let sliders = sliders.filter(|s| {
                let name = s.accesskit_node().label().unwrap_or_default();
                names.contains(&name.as_str())
            });
            let mut parts: Vec<_> = sliders.map(|s| s.rect()).collect();
            assert_eq!(parts.len(), 3, "{width}");
            parts.push(why);
            for text in ["Show new rows", "Rows: …", "Requests: 1", "New above: 0"] {
                parts.push(h.get_by_label(text).rect());
            }
            for text in ["Columns", "Payment", "Filter Status"] {
                parts.push(control_named(&h, Role::Button, text).rect());
            }
            let window = h.ctx.content_rect();
            let section = window.shrink2(egui::vec2(32.0, 0.0));
            for rect in parts {
                assert!(section.contains_rect(rect), "{width}: {rect:?}");
            }

            let open = |h: &mut Harness<'_, Gallery>, button| {
                control_named(h, Role::Button, button).click();
                h.run_steps(20);
            };
            open(&mut h, "Filter Status");
            for status in STATUSES {
                let rect = control_named(&h, Role::CheckBox, status).rect();
                assert!(window.contains_rect(rect), "{width}: {rect:?}");
            }
            h.key_press(egui::Key::Escape);
            h.run_steps(20);
            open(&mut h, "Columns");
            for name in ["Payment", "Status", "Method", "Amount"] {
                if name != "Payment" {
                    let rect = control_named(&h, Role::CheckBox, name).rect();
                    assert!(window.contains_rect(rect), "{width}: {rect:?}");
                }
                for way in ["up", "down"] {
                    let button = format!("Move {name} {way}");
                    let rect = control_named(&h, Role::Button, &button).rect();
                    assert!(window.contains_rect(rect), "{width}: {rect:?}");
                }
            }
        }
    }

    #[test]
    fn the_address_scrolls_to_the_section() {
        let mut h = gallery(1.0 / 60.0, egui::vec2(1280.0, 900.0));
        h.run_steps(10);
        assert!(!in_view(&h));
        h.state_mut().open("#remote-table");
        h.run_steps(10);
        assert!(in_view(&h));
        // Another address leaves the page where it is, and the first one shows
        // the section again.
        wheel(&mut h, egui::pos2(300.0, 600.0), -5000.0);
        wheel(&mut h, egui::pos2(300.0, 600.0), -5000.0);
        h.state_mut().open("");
        h.run_steps(10);
        assert!(!in_view(&h));
        h.state_mut().open("#remote-table");
        h.run_steps(10);
        assert!(in_view(&h));
    }

    /// Far from the view no payments come, no requests go out, and nothing
    /// wakes the app; back in view the payments go on at their rate.
    #[test]
    fn out_of_view_it_stands_still() {
        for failures in [0.0, 100.0] {
            let mut h = gallery(0.1, egui::vec2(1280.0, 900.0));
            (h.state_mut().remote.inserts, h.state_mut().remote.failures) = (10.0, failures);
            let state = |h: &Harness<'_, Gallery>| {
                let server = &h.state().remote.server;
                (server.count, server.requests)
            };
            h.run_steps(50);
            assert_eq!(state(&h), (RECORDS, 0));
            assert_eq!(delay(&h), Duration::MAX);

            h.state_mut().open("#remote-table");
            h.run_steps(25);
            let (count, requests) = state(&h);
            assert!((RECORDS + 20..=RECORDS + 25).contains(&count), "{count}");
            assert!(requests > 0);
            assert!(delay(&h) < Duration::from_secs(1));

            wheel(&mut h, egui::pos2(1250.0, 600.0), -5000.0);
            assert!(!in_view(&h));
            let left = state(&h);
            h.run_steps(100);
            assert_eq!(state(&h), left);
            assert_eq!(delay(&h), Duration::MAX, "{failures}");

            h.state_mut().open("#remote-table");
            h.run_steps(12);
            let new = state(&h).0 - left.0;
            assert!((8..=12).contains(&new), "{new} in 1.2 s");
        }
    }

    /// Whether the focus is on the rows of the table.
    fn rows_focused(h: &Harness<'_, Gallery>) -> bool {
        let views = h.query_all_by_role(Role::ScrollView);
        views.into_iter().any(|n| n.accesskit_node().is_focused())
    }

    /// Next to the view the table is laid out: an answer still comes, then all
    /// is at rest, and no payments come.
    #[test]
    fn next_to_the_view_it_gets_its_answers_and_rests() {
        let mut h = gallery(0.1, egui::vec2(1280.0, 900.0));
        (h.state_mut().remote.inserts, h.state_mut().remote.latency) = (10.0, 2000.0);
        h.state_mut().open("#remote-table");
        h.run_steps(12);
        assert_eq!(h.state().remote.server.requests, 1);
        assert_eq!(text_top(&h, "PAY-1000000"), None);
        // Up to where the section is just below the window.
        for _ in 0..40 {
            if in_view(&h) {
                h.event(egui::Event::PointerMoved(egui::pos2(1250.0, 600.0)));
                h.event(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, 150.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            h.step();
        }
        let top = h.get_by_label("Show new rows").rect().top();
        assert!((900.0..1400.0).contains(&top), "{top}");
        let count = h.state().remote.server.count;
        h.run_steps(60);
        let server = &h.state().remote.server;
        assert_eq!(server.count, count);
        assert!(server.messages.is_empty());
        assert!(h.query_all_by_label_contains("PAY-").next().is_some());
        assert_eq!(delay(&h), Duration::MAX);
    }

    /// Tab goes from the controls over the heads into the rows and back, and
    /// the focus on the rows outlasts a way through the page.
    #[test]
    fn the_rows_take_the_focus_and_keep_it() {
        for (width, height) in [(1280.0, 600.0), (800.0, 900.0), (360.0, 700.0)] {
            let mut h = gallery(0.1, egui::vec2(width, height));
            h.run_steps(5);
            h.get_by_role_and_label(Role::Slider, "New rows per second")
                .focus();
            h.run_steps(8);
            let heads = ["Columns", "Payment", "Filter Status"];
            for head in heads {
                h.key_press(egui::Key::Tab);
                h.run_steps(8);
                let button = control_named(&h, Role::Button, head);
                assert!(button.accesskit_node().is_focused(), "{width}: {head}");
                let window = h.ctx.content_rect();
                assert!(window.contains_rect(button.rect()), "{width}: {head}");
            }
            h.key_press(egui::Key::Tab);
            h.run_steps(8);
            assert!(rows_focused(&h), "{width}x{height}");
            for head in heads.iter().rev() {
                h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::Tab);
                h.run_steps(8);
                let button = control_named(&h, Role::Button, head);
                assert!(button.accesskit_node().is_focused(), "{width}: {head}");
            }
            for _ in 0..=heads.len() - 1 {
                h.key_press(egui::Key::Tab);
                h.run_steps(8);
            }
            assert!(rows_focused(&h), "{width}x{height}");
            wheel(&mut h, egui::pos2(width - 12.0, height - 20.0), -5000.0);
            let top = h.get_by_label("Show new rows").rect().top();
            assert!(top > 2.0 * height, "{width}x{height}: {top}");
            assert!(rows_focused(&h), "{width}x{height}");
            assert_eq!(delay(&h), Duration::MAX);
            h.state_mut().open("#remote-table");
            h.run_steps(8);
            let row = text_top(&h, "PAY-0999998").expect("a row in view");
            h.key_press(egui::Key::ArrowDown);
            h.run_steps(3);
            assert_eq!(text_top(&h, "PAY-0999998"), Some(row - 40.0));
        }
    }

    /// The wheel scrolls the table, and at its end the page.
    #[test]
    fn the_wheel_goes_on_from_the_table_to_the_page() {
        let mut h = gallery(1.0 / 60.0, egui::vec2(1280.0, 900.0));
        h.state_mut().open("#remote-table");
        h.run_steps(60);
        let row = h.get_by_label("PAY-0999998").rect();
        let page = h.get_by_label("Show new rows").rect();
        wheel(&mut h, row.center(), 40.0);
        assert_eq!(h.get_by_label("Show new rows").rect(), page);
        assert!(text_top(&h, "PAY-0999998") < Some(row.top() - 30.0));
        wheel(&mut h, row.center(), -40.0);
        assert_eq!(text_top(&h, "PAY-0999998"), Some(row.top()));
        assert_eq!(h.get_by_label("Show new rows").rect(), page);
        wheel(&mut h, row.center(), -40.0);
        assert!(h.get_by_label("Show new rows").rect().top() > page.top() + 30.0);
    }

    #[test]
    fn inserts_keep_their_rate_after_a_long_pause() {
        let mut server = Server::new();
        server.inserts = 4.0;
        // The section was shown late: none for the time before.
        server.insert_due(600.0);
        assert_eq!(server.count, RECORDS);

        let mut server = Server::new();
        server.inserts = 4.0;
        server.insert_due(0.0);
        server.insert_due(0.2);
        assert_eq!((server.count, server.next(true)), (RECORDS, Some(0.25)));
        server.insert_due(60.1);
        assert_eq!(
            (server.count, server.next(true)),
            (RECORDS + 240, Some(60.25))
        );
        // Switched off and on again: none for the time between.
        server.inserts = 0.0;
        server.insert_due(100.0);
        server.inserts = 4.0;
        server.insert_due(100.1);
        assert_eq!(
            (server.count, server.next(true)),
            (RECORDS + 240, Some(100.25))
        );
    }

    #[test]
    fn it_wakes_for_an_answer_and_is_still_after_it() {
        let mut h = section();
        h.state_mut().latency = 2000.0;
        frames(&mut h, 4.0);
        assert!(text_top(&h, "PAY-1000000").is_some());
        assert_eq!((delay(&h), h.state().server.requests), (Duration::MAX, 1));
        // Reduced motion: no pulse draws frames meanwhile.
        h.ctx.all_styles_mut(|s| s.animation_time = 0.0);
        h.state_mut().rows.reset();
        frames(&mut h, 0.5);
        let wake = delay(&h).as_secs_f64();
        assert!((1.4..1.6).contains(&wake), "{wake}");
    }

    #[test]
    fn rows_that_come_above_do_not_move_the_view() {
        let mut h = section();
        frames(&mut h, 1.0);
        h.state_mut().rows.scroll_to_index(500_000);
        frames(&mut h, 1.0);
        let text = "PAY-0499995";
        let top = text_top(&h, text).expect("a row in view");
        h.state_mut().inserts = 10.0;
        for _ in 0..180 {
            h.step();
            assert_eq!(text_top(&h, text), Some(top));
        }
        assert!(h.state().rows.new_above() > 20);
        h.state_mut().inserts = 0.0;
        frames(&mut h, 1.0);
        let newest = name(h.state().server.count - 1);
        assert_eq!(text_top(&h, &newest), None);
        h.get_by_label("Show new rows").click();
        frames(&mut h, 2.0);
        assert!(text_top(&h, &newest).is_some());
        assert_eq!(h.state().rows.new_above(), 0);
        assert!(h
            .get_by_label("Show new rows")
            .accesskit_node()
            .is_disabled());
    }

    #[test]
    fn a_failure_is_shown_until_rows_come() {
        let mut h = section();
        h.state_mut().failures = 100.0;
        h.state_mut().rows.reset();
        frames(&mut h, 1.0);
        let why = "503 Service Unavailable";
        assert!(text_top(&h, why).is_some());
        h.state_mut().failures = 0.0;
        frames(&mut h, 3.0);
        assert_eq!(text_top(&h, why), None);
        assert!(text_top(&h, "PAY-1000000").is_some());
    }
}
