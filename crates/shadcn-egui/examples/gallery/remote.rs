//! The gallery's "Remote table" page: a table over 1'000'000 records of a
//! server, which this file simulates. It has no thread and no clock of its own,
//! as it also runs in the browser: the time comes from egui.

use shadcn_egui::components::badge::{Badge, BadgeVariant};
use shadcn_egui::components::button::{Button, ButtonSize, ButtonVariant};
use shadcn_egui::components::field::Field;
use shadcn_egui::components::slider::Slider;
use shadcn_egui::components::table::{
    Column, ListId, RemoteRows, RequestId, RowAnchor, RowChange, RowFailure, RowRequest, RowWindow,
    Table,
};
use shadcn_egui::icons::lucide;
use shadcn_egui::{layout, Theme};
use std::ops::RangeInclusive;
use std::time::Duration;

const RECORDS: u64 = 1_000_000;
/// Milliseconds.
const LATENCY: RangeInclusive<f32> = 50.0..=2000.0;
/// The space between the page's parts (`gap-4`).
const GAP: f32 = 16.0;
/// The space between badges (`gap-2`).
const BADGE_GAP: f32 = 8.0;
/// The space between the controls (`gap-8`).
const CONTROL_GAP: f32 = 32.0;
/// The width of a control (`w-56`).
const CONTROL_WIDTH: f32 = 224.0;
/// The space around the page, as around the components.
const MARGIN: i8 = 32;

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
        status: ["Paid", "Pending", "Unpaid"][(mixed % 3) as usize],
        method: ["Credit Card", "PayPal", "Bank Transfer"][(mixed / 3 % 3) as usize],
        amount: format!("${}.{:02}", cents / 100, cents % 100),
    }
}

/// What the network brings.
enum Message {
    Answer(RequestId, RowWindow<Payment, u64>),
    Failed(RequestId, RowFailure),
    Changed(ListId, RowChange<Payment, u64>),
}

/// A server with a list of payments, the newest first, and the slow network
/// to it. A payment's key is its number, from 0 for the oldest. So a new one
/// moves all others down by one, and yet the place of each follows from its key.
struct Server {
    count: u64,
    /// The seconds a message takes, there and back.
    latency: f64,
    /// The share of the requests that fail.
    failures: f64,
    /// New payments per second.
    inserts: f64,
    /// The time of the last insert, or since when there are none. `None` until
    /// the page is first shown.
    inserted: Option<f64>,
    list: Option<ListId>,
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

    /// Puts new payments at the top of the list.
    fn insert(&mut self, now: f64, new: u64) {
        self.count += new;
        if let Some(list) = self.list {
            let change = RowChange {
                count: self.count,
                stale_from: Some(0),
                rows: Vec::new(),
            };
            self.send(now, Message::Changed(list, change));
        }
    }

    fn send(&mut self, now: f64, message: Message) {
        self.messages.push((now + self.latency, message));
    }

    /// Takes a request. Its answer arrives later.
    fn ask(&mut self, now: f64, request: &RowRequest<u64>) {
        self.requests += 1;
        self.list = Some(request.list);
        let message = if self.random() < self.failures {
            let why = "503 Service Unavailable".to_owned();
            Message::Failed(request.id, RowFailure::Retry(why))
        } else {
            Message::Answer(request.id, self.window(request))
        };
        self.send(now, message);
    }

    /// The rows a request asks for, as far as the list has them.
    fn window(&self, request: &RowRequest<u64>) -> RowWindow<Payment, u64> {
        let (at, anchor) = match request.anchor {
            RowAnchor::Index(index) => (index, None),
            RowAnchor::Key { key, .. } => {
                // No payment is ever deleted. A server that finds no place for
                // the key answers with `anchor: None` and no rows.
                let at = self.count - 1 - key;
                (at, Some(at))
            }
        };
        let first = at.saturating_sub(request.before as u64).min(self.count);
        let end = at.saturating_add(request.after as u64 + 1).min(self.count);
        let keys = (first..end).map(|index| self.count - 1 - index);
        RowWindow {
            count: self.count,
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

    /// When there is something to do next: a message arrives, or a payment.
    fn next(&self) -> Option<f64> {
        let insert =
            (self.inserted.filter(|_| self.inserts > 0.0)).map(|at| at + 1.0 / self.inserts);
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

/// The page: the store of the table, the server and the controls for it.
pub struct RemotePage {
    rows: RemoteRows<Payment, u64>,
    server: Server,
    /// Milliseconds.
    latency: f32,
    /// Percent of the requests.
    failures: f32,
    /// New payments per second.
    inserts: f32,
}

impl RemotePage {
    pub fn new() -> Self {
        let server = Server::new();
        Self {
            rows: RemoteRows::new().anchor_by_key(true),
            latency: (server.latency * 1000.0) as f32,
            failures: (server.failures * 100.0) as f32,
            inserts: server.inserts as f32,
            server,
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        let now = ui.input(|i| i.time);
        self.receive(now);
        let background = Theme::current(ui.ctx()).palette().background;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(background).inner_margin(MARGIN))
            .show(ui, |ui| {
                layout::vstack(ui, GAP, |ui| {
                    self.controls(ui);
                    self.state(ui);
                    self.table(ui);
                });
            });
        for request in self.rows.take_requests() {
            self.server.ask(now, &request);
        }
        // An app with a network has its thread wake it in place of this.
        if let Some(at) = self.server.next() {
            let wait = Duration::from_secs_f64((at - now).max(0.0));
            ui.ctx().request_repaint_after(wait);
        }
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
        layout::wrap_row(ui, BADGE_GAP, |ui| {
            // Always there and first, so neither it nor the table moves when
            // rows come.
            let button = Button::new("Show new rows")
                .icon(lucide::ARROW_UP)
                .variant(ButtonVariant::Outline)
                .size(ButtonSize::Sm);
            to_top = ui.add_enabled(above > 0, button).clicked();
            let count = self.rows.count().map_or("…".to_owned(), |n| n.to_string());
            for text in [
                format!("Rows: {count}"),
                format!("Requests: {}", self.server.requests),
                format!("New above: {above}"),
            ] {
                ui.add(Badge::new(text).variant(BadgeVariant::Outline));
            }
            // The table does not say why rows are missing.
            if let Some(why) = self.rows.error() {
                ui.add(Badge::new(why).variant(BadgeVariant::Destructive));
            }
        });
        if to_top {
            self.rows.scroll_to_first();
        }
    }

    fn table(&mut self, ui: &mut egui::Ui) {
        Table::new()
            .columns([
                Column::auto(),
                Column::auto(),
                Column::remainder(),
                Column::auto().align(egui::Align::Max),
            ])
            .show(ui, |t| {
                t.header(|r| {
                    for head in ["Payment", "Status", "Method", "Amount"] {
                        r.head(head);
                    }
                });
                t.remote_rows(&mut self.rows, |row, payment| {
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
    use egui::accesskit::Role;
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    use egui_kittest::Harness;
    use shadcn_egui::components::table::RequestKind;

    type Page = Harness<'static, RemotePage>;

    /// The page at 60 frames per second. No rows come before the test says so.
    fn page() -> Page {
        page_of(egui::vec2(1000.0, 700.0))
    }

    fn page_of(size: egui::Vec2) -> Page {
        let mut page = RemotePage::new();
        page.inserts = 0.0;
        let mut themed = false;
        Harness::builder()
            .with_size(size)
            .with_step_dt(1.0 / 60.0)
            .build_ui_state(
                move |ui, page: &mut RemotePage| {
                    if !std::mem::replace(&mut themed, true) {
                        shadcn_egui::Preset::default().apply(ui.ctx());
                    }
                    page.show(ui);
                },
                page,
            )
    }

    fn frames(h: &mut Page, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            h.step();
        }
    }

    fn text_top(h: &Page, text: &str) -> Option<f32> {
        let node = h.query_all_by_label(text).next()?;
        Some(node.rect().top())
    }

    fn delay(h: &Page) -> Duration {
        h.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay
    }

    /// The keys a server sends for an index, one row before and one after.
    fn keys(server: &mut Server, anchor: RowAnchor<u64>) -> (u64, Vec<u64>) {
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
        let window = server.window(&request);
        assert_eq!(window.count, server.count);
        (window.first, window.rows.iter().map(|row| row.0).collect())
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
    fn every_control_is_in_the_window() {
        for width in [800.0, 480.0, 360.0] {
            let mut h = page_of(egui::vec2(width, 640.0));
            h.state_mut().failures = 100.0;
            h.state_mut().rows.reset();
            frames(&mut h, 2.0);
            assert!(text_top(&h, "503 Service Unavailable").is_some());
            let sliders = h.query_all_by_role(Role::Slider).count();
            assert_eq!(sliders, 3);
            let margin = f32::from(MARGIN);
            let inside = h.ctx.content_rect().shrink(margin - 0.5);
            let buttons = h.query_all_by_label("Show new rows");
            let parts = h.query_all_by_role(Role::Slider).chain(buttons);
            let badges = h.query_all_by_label_contains(": ");
            for part in parts.chain(badges) {
                let (rect, name) = (part.rect(), part.accesskit_node().label());
                assert!(inside.contains_rect(rect), "{width}: {name:?} at {rect:?}");
            }
        }
    }

    #[test]
    fn inserts_keep_their_rate_after_a_long_pause() {
        let mut server = Server::new();
        server.inserts = 4.0;
        // The page was opened late: none for the time before.
        server.insert_due(600.0);
        assert_eq!(server.count, RECORDS);

        let mut server = Server::new();
        server.inserts = 4.0;
        server.insert_due(0.0);
        server.insert_due(0.2);
        assert_eq!((server.count, server.next()), (RECORDS, Some(0.25)));
        server.insert_due(60.1);
        assert_eq!((server.count, server.next()), (RECORDS + 240, Some(60.25)));
        // Switched off and on again: none for the time between.
        server.inserts = 0.0;
        server.insert_due(100.0);
        server.inserts = 4.0;
        server.insert_due(100.1);
        assert_eq!((server.count, server.next()), (RECORDS + 240, Some(100.25)));
    }

    #[test]
    fn it_wakes_for_an_answer_and_is_still_after_it() {
        let mut h = page();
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
        let mut h = page();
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
        let mut h = page();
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
