//! The gallery's section "Remote table": a table over 1'000'000 records of a
//! server, which this file simulates. It has no thread and no clock of its own,
//! as it also runs in the browser: the time comes from egui.
//! No payments come while the section is out of view. Within one height of the
//! window it is still laid out, so Tab gets into the rows and answers arrive;
//! farther away, unless it has the focus, all of it stands still.

use shadcn_egui::components::badge::{Badge, BadgeVariant};
use shadcn_egui::components::button::{Button, ButtonSize, ButtonVariant};
use shadcn_egui::components::field::Field;
use shadcn_egui::components::slider::Slider;
use shadcn_egui::components::table::{
    Column, ListId, RemoteRows, RequestId, RowAnchor, RowChange, RowFailure, RowRequest, RowWindow,
    Table,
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
/// The width of a control (`w-56`).
const CONTROL_WIDTH: f32 = 224.0;
/// The height of the table (`h-96`).
const TABLE_HEIGHT: f32 = 384.0;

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
    /// the section is first in view.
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

    /// No payments come for this long.
    fn pause(&mut self, seconds: f64) {
        if let Some(inserted) = &mut self.inserted {
            *inserted += seconds;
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
            self.server.ask(now, &request);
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
            .id_salt("remote")
            .height(TABLE_HEIGHT)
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
            let window = h.ctx.content_rect().shrink2(egui::vec2(32.0, 0.0));
            for rect in parts {
                assert!(window.contains_rect(rect), "{width}: {rect:?}");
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

    /// Tab goes from the controls into the rows, and the focus there outlasts
    /// a way through the page.
    #[test]
    fn the_rows_take_the_focus_and_keep_it() {
        for (width, height) in [(1280.0, 600.0), (800.0, 900.0), (360.0, 700.0)] {
            let mut h = gallery(0.1, egui::vec2(width, height));
            h.run_steps(5);
            h.get_by_role_and_label(Role::Slider, "New rows per second")
                .focus();
            h.run_steps(8);
            h.key_press(egui::Key::Tab);
            h.run_steps(8);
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
