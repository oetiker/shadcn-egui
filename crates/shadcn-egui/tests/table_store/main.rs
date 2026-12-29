//! `RemoteRows` against a fake server, without a `Ui`: the rules of the design
//! "Table with remote rows", section 4.3.

mod changes;
mod hostile;
mod random;
mod server;

use server::{Driver, Message, Rng, Row, Server, Store};
use shadcn_egui::components::table::{
    ListId, RemoteRows, RequestId, RequestKind, RowAnchor, RowChange, RowFailure, RowRequest,
    RowWindow, RowsFrame, RowsShown,
};
use std::ops::Range;

fn driver(rows: u32) -> Driver {
    Driver::new(Store::new(), Server::new(rows))
}

/// A table of `rows` at rest, with the user at `top`.
fn at(rows: u32, top: u64) -> Driver {
    let mut d = driver(rows);
    d.rest();
    d.store.scroll_to_index(top);
    d.rest();
    d
}

/// Rows whose contents are their index, for answers made by hand.
fn window(count: u64, rows: Range<u32>) -> RowWindow<Row, u32> {
    let first = u64::from(rows.start);
    RowWindow::from_offset(count, first, rows.map(|key| (key, (key, 0))).collect())
}

/// The rows a request with an index anchor asks for.
fn asked(request: &RowRequest<u32>) -> Range<u64> {
    let offset = request.offset().expect("an index anchor");
    offset..offset + request.limit().expect("an index anchor") as u64
}

/// A pass at `now` that shows 20 rows from `first` on, after the user's
/// scroll; the wake and the request.
fn pass(store: &mut Store, now: f64, first: u64) -> (Option<f64>, Option<RowRequest<u32>>) {
    store.begin_frame(now);
    let end = first + 21;
    let shown = RowsShown {
        first,
        offset: 0.0,
        drawn: first.saturating_sub(1)..store.count().map_or(end, |count| end.min(count)),
        screen_rows: 20.0,
        user_input: false,
        focus: None,
    };
    let wake = store.end_frame(now, shown);
    let mut requests = store.take_requests();
    assert!(requests.len() <= 1);
    (wake, requests.pop())
}

/// The request of a pass.
fn ask(store: &mut Store, now: f64, first: u64) -> RowRequest<u32> {
    pass(store, now, first).1.expect("a request")
}

#[test]
fn rule1_holds_two_pages_and_the_screen() {
    let mut d = at(1000, 0);
    assert_eq!(d.held(), (0..121).collect::<Vec<_>>());
    for step in 0..600 {
        d.step(1.0);
        let (held, drawn) = (d.held(), d.drawn());
        assert!(held.len() as u64 <= 200 + drawn.end - drawn.start, "{step}");
        assert!(held.windows(2).all(|w| w[0] + 1 == w[1]), "a gap at {step}");
        assert!(held
            .iter()
            .all(|&i| i + 100 >= drawn.start && i < drawn.end + 100));
    }
    let mut d = at(1000, 500);
    d.rest();
    assert_eq!(d.held(), (399..621).collect::<Vec<_>>());
}

#[test]
fn rule1_focused_row_is_kept() {
    let mut d = at(1000, 0);
    d.focus = Some(5);
    d.show(0.0);
    for first in [300, 900] {
        d.store.scroll_to_index(first);
        d.rest();
        assert_eq!(d.store.get(5), Some((&5, &(5, 0))));
        assert_eq!(d.held().iter().filter(|&&i| i < first - 101).count(), 1);
    }
    // An edit reaches it, and it is there once when its place is loaded again.
    assert_eq!(
        d.store.update(&5, |row| std::mem::replace(&mut row.1, 7)),
        Some(0)
    );
    assert_eq!(d.store.get(5), Some((&5, &(5, 7))));
    d.store.scroll_to_first();
    d.rest();
    d.check_drawn();
    d.store.scroll_to_last();
    d.rest();
    assert!(d.store.get(5).is_some());
    d.focus = None;
    d.show(0.0);
    assert!(d.store.get(5).is_none());
}

#[test]
fn rule1_page_smaller_than_the_screen() {
    for page in [0, 1, 10, 19] {
        let mut d = Driver::new(Store::new().page_size(page), Server::new(1000));
        d.rest();
        d.store.scroll_to_index(500);
        d.rest();
        d.check_drawn();
        // The screen's 20 rows count as the page.
        assert_eq!(d.held(), (479..541).collect::<Vec<_>>(), "page {page}");
        d.scroll(1.0, 5.0);
        d.rest();
        d.check_drawn();
    }
}

#[test]
fn is_loading() {
    let mut store = Store::new();
    assert!(store.is_loading(), "the first request is due");
    let request = ask(&mut store, 0.0, 0);
    assert!(store.is_loading(), "under way");
    assert!(store.answer(request.id, window(1000, 0..121)));
    assert!(!store.is_loading(), "all there");
    let request = ask(&mut store, 1.0, 100);
    store.fail(request.id, RowFailure::Retry("down".into()));
    assert!(store.is_loading(), "asks again after a pause");
    pass(&mut store, 1.0, 100);
    let request = ask(&mut store, 2.0, 100);
    store.fail(request.id, RowFailure::Final("gone".into()));
    assert!(!store.is_loading(), "stopped");
    store.reopen();
    assert!(store.is_loading(), "due again");
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "anchor_by_key")]
fn scroll_to_key_needs_key_anchors() {
    Store::new().scroll_to_key(3);
}

#[test]
fn scroll_to_key_asks_for_the_key() {
    let mut d = Driver::new(Store::new().anchor_by_key(true), Server::new(1000));
    d.rest();
    d.store.scroll_to_key(700);
    d.step(0.0);
    let anchor = &d.last_request().anchor;
    assert_eq!(
        *anchor,
        RowAnchor::Key {
            key: 700,
            index: None
        }
    );
    d.rest();
    assert_eq!(d.top, 700.0);
    d.check_drawn();
    // A row that is there needs no request to go to.
    let requests = d.requests();
    d.store.scroll_to_key(710);
    d.step(0.0);
    assert_eq!((d.top, d.requests()), (710.0, requests));
    // One that is nowhere leaves the view, and is not looked for again.
    d.store.scroll_to_key(5000);
    d.rest();
    assert_eq!((d.top, d.requests()), (710.0, requests + 1));
    assert_eq!(d.store.error(), Some("the key was not found"));
}

#[test]
fn rule2_asks_at_a_quarter_page() {
    let mut store = Store::new();
    let request = ask(&mut store, 0.0, 0);
    assert_eq!(asked(&request), 0..121);
    store.answer(request.id, window(1000, 0..121));
    // 25 rows are left below the 96 drawn ones, then 24.
    assert_eq!(pass(&mut store, 1.0, 75), (None, None));
    let request = ask(&mut store, 2.0, 76);
    assert_eq!(asked(&request), 121..197);
    assert_eq!((request.before, request.after), (0, 75));
    store.answer(request.id, window(1000, 121..197));
    assert_eq!(asked(&ask(&mut store, 3.0, 160)), 197..281);
}

#[test]
fn rule2_asks_upwards_and_for_the_nearer_end() {
    let mut store = Store::new();
    store.scroll_to_index(500);
    // The first request goes where the app wants to be.
    let request = ask(&mut store, 0.0, 0);
    assert_eq!(asked(&request), 499..621);
    assert_eq!(request.anchor, RowAnchor::Index(500));
    store.answer(request.id, window(1000, 499..621));
    assert_eq!(store.begin_frame(1.0).scroll_to, Some(500));
    let request = ask(&mut store, 1.0, 500);
    assert_eq!(asked(&request), 399..499);
    assert_eq!((request.before, request.after), (99, 0));
    // Ten rows too far down: the nearer end is above, by one row less.
    let mut store = Store::new();
    store.scroll_to_index(500);
    let request = ask(&mut store, 0.0, 0);
    store.answer(request.id, window(1000, 489..532));
    assert_eq!(asked(&ask(&mut store, 1.0, 500)), 399..489);
}

#[test]
fn rule2_one_request_at_a_time() {
    let mut d = at(100_000, 0);
    d.server.network.delay = 1.0..1.0;
    let before = d.requests();
    // Ten jumps in the second that the answer takes.
    for i in 1..=10 {
        d.store.scroll_to_index(i * 5000);
        d.step(0.0);
        assert_eq!(d.requests(), before + 1);
    }
    d.rest();
    d.check_drawn();
    // The one for the place that was left, then the screen, then above it.
    assert_eq!(d.requests(), before + 3);
}

#[test]
fn rule3_quiet_while_fast_then_150_ms() {
    let mut d = at(100_000, 0);
    let before = d.requests();
    d.scroll(4.4, 20.0);
    assert_eq!(d.requests(), before, "above four screens per second");
    d.scroll(50.0, 1.0);
    assert_eq!(d.requests(), before);
    let stopped = d.now;
    while d.requests() == before {
        d.step(0.0);
        assert!(d.now < stopped + 1.0);
    }
    // Until 0.6 screens at most lie in the window, of the 50 per second.
    let after = d.server.log[before].0 - stopped;
    assert!((0.138..0.155).contains(&after), "{after}");
    // The store says itself when that is.
    let mut d = at(100_000, 0);
    d.scroll(50.0, 1.0);
    let wake = d.wake.expect("a wake") - d.now;
    assert!((wake - (0.15 - 0.6 / 50.0)).abs() < 1e-6, "{wake}");
    // Sooner when the way of the last 150 ms is soon short enough again.
    let mut d = at(100_000, 0);
    d.scroll(4.4, 20.0);
    let wake = d.wake.expect("a wake") - d.now;
    assert!((wake - (0.15 - 0.6 / 4.4)).abs() < 1e-6, "{wake}");

    let mut d = at(100_000, 0);
    let before = d.requests();
    d.scroll(3.6, 20.0);
    assert!(d.requests() > before + 10, "below four screens per second");
    d.rest();
    d.check_drawn();
}

#[test]
fn rule3_the_limit_is_the_same_at_every_frame_rate() {
    for rate in [2, 10, 15, 30, 60, 240] {
        let dt = 1.0 / f64::from(rate);
        let scroll = |speed: f64| {
            let mut d = at(100_000, 0);
            let before = d.requests();
            for _ in 0..rate * 15 {
                d.now += dt;
                d.show(speed * f64::from(d.screen) * dt);
            }
            let asked = d.requests() - before;
            d.rest();
            d.check_drawn();
            asked
        };
        assert_eq!(scroll(4.4), 0, "above the limit, {rate} frames per second");
        let asked = scroll(3.6);
        assert!(asked > 5, "{asked} below it, {rate} frames per second");
    }
}

#[test]
fn rule3_peaks_are_not_fast() {
    // A wheel's notch moves the view by a quarter of a low screen at once, at
    // 15 screens per second. Eight in a second are 2.
    let mut d = at(100_000, 0);
    let before = d.requests();
    for frame in 0..1200 {
        d.step(if frame % 8 == 0 { 5.0 } else { 0.0 });
        assert_eq!(d.blank(), None, "frame {frame}");
    }
    assert!(d.requests() > before + 5);
}

#[test]
fn rule3_a_jump_has_no_speed() {
    let mut d = at(100_000, 0);
    let before = d.requests();
    d.store.scroll_to_index(50_000);
    // Also when the user scrolls a little in the same frame.
    d.step(0.25);
    assert_eq!(d.requests(), before + 1);
}

#[test]
fn rule4_short_answers_fill_the_screen_first() {
    let mut d = driver(1000);
    d.screen = 60.0;
    d.server.network.most = 50;
    d.store.scroll_to_index(500);
    d.rest();
    d.check_drawn();
    let log: Vec<_> = d.server.log.iter().map(|(_, r)| asked(r).start).collect();
    // 499 to 549, the rest of the screen, then the ends in turn.
    assert_eq!(log[..2], [499, 549]);
    assert_eq!(d.server.log[1].1.before, 0);
    assert!(log.len() <= 5, "{log:?}");
    assert_eq!(d.store.error(), None);
}

#[test]
fn rule4_answers_cut_short_reach_the_rows_below() {
    // The server's limit shows for the first time in a request upwards, and
    // it cuts at the end: 50 rows that do not reach the held ones.
    let mut d = at(1000, 500);
    d.server.network.most = 50;
    for _ in 0..200 {
        d.step(-1.0);
    }
    d.rest();
    d.check_drawn();
    assert_eq!(d.store.error(), None);
    // From 300 up to 279 below the first row there are rows without a gap.
    let held = d.held();
    assert!(held.windows(2).all(|w| w[0] + 1 == w[1]));
}

#[test]
fn rule4_useless_answer_is_a_failure() {
    let mut store = Store::new();
    let request = ask(&mut store, 0.0, 0);
    // Rows, but not those.
    assert!(!store.answer(request.id, window(1000, 400..500)));
    assert!(store.error().is_some());
    assert_eq!(pass(&mut store, 0.0, 0), (Some(1.0), None));
    let request = ask(&mut store, 1.0, 0);
    assert_eq!(request.kind, RequestKind::Open);
    assert!(store.answer(request.id, window(1000, 0..121)));
    assert_eq!(store.error(), None);
    // No rows, although there are some.
    let request = ask(&mut store, 2.0, 200);
    assert!(!store.answer(request.id, window(1000, 200..200)));
    assert_eq!(pass(&mut store, 2.0, 200), (Some(1.0), None));
    // The pauses grow, as nothing good came.
    let request = ask(&mut store, 3.0, 200);
    assert_eq!(request.kind, RequestKind::Move);
    assert!(!store.answer(request.id, window(1000, 0..121)));
    assert_eq!(pass(&mut store, 3.0, 200), (Some(2.0), None));
}

#[test]
fn rule4_answer_for_a_left_place_is_none() {
    let mut store = Store::new();
    let request = ask(&mut store, 0.0, 0);
    store.answer(request.id, window(10_000, 0..121));
    let old = ask(&mut store, 1.0, 3000);
    assert_eq!(pass(&mut store, 1.5, 7000).1, None);
    assert!(store.answer(old.id, window(10_000, 2999..3121)));
    assert_eq!(store.error(), None);
    // At once, for the place where the user is.
    assert_eq!(asked(&ask(&mut store, 2.0, 7000)), 6999..7121);
}

#[test]
fn rule4_count_smaller_than_position() {
    let mut d = at(1000, 900);
    d.server.rows.truncate(300);
    // Nobody told the store; it finds out by the next request.
    d.store.scroll_to_index(700);
    let before = d.requests();
    d.rest();
    assert_eq!(d.top, 280.0);
    d.check_drawn();
    assert_eq!(d.store.error(), None);
    assert!(d.requests() <= before + 3);
}

/// Answers the requests of a view that stands still until the store pauses;
/// the number of requests.
fn until_pause(
    store: &mut Store,
    first: u64,
    mut answer: impl FnMut(&RowRequest<u32>) -> RowWindow<Row, u32>,
) -> usize {
    for requests in 0..1000 {
        let count = store.count().unwrap_or(u64::MAX);
        let first = first.min(count.saturating_sub(20));
        let Some(request) = pass(store, 1.0, first).1 else {
            return requests;
        };
        let window = answer(&request);
        store.answer(request.id, window);
    }
    panic!("no pause after 1000 requests");
}

#[test]
fn rule4_a_list_that_shrinks_with_each_answer_ends_in_a_pause() {
    let mut store = Store::new();
    let request = ask(&mut store, 0.0, 0);
    store.answer(request.id, window(1_000_000, 0..121));
    store.scroll_to_index(900_000);
    // Each answer says that the list ends above the view, and has no rows.
    let mut count = 900_000;
    let requests = until_pause(&mut store, 900_000, |_| {
        count -= 150;
        window(count, 0..0)
    });
    assert!(requests <= 5, "{requests} requests");
    assert!(store.error().is_some() && store.is_loading());
}

#[test]
fn rule4_rows_on_the_screen_stay_when_others_do_not_join_them() {
    let mut store = Store::new();
    let request = ask(&mut store, 0.0, 0);
    store.answer(request.id, window(1000, 0..5));
    // As many, but not joined to the held ones: they would take turns.
    let request = ask(&mut store, 1.0, 0);
    assert_eq!(asked(&request), 5..121);
    assert!(!store.answer(request.id, window(1000, 10..15)));
    assert!(store.get(0).is_some() && store.get(10).is_none());
    pass(&mut store, 1.0, 0);
    let request = ask(&mut store, 2.0, 0);
    // Also if there are more of them.
    assert!(!store.answer(request.id, window(1000, 10..20)));
    assert!(store.get(0).is_some() && store.get(10).is_none());
    pass(&mut store, 2.0, 0);
    let request = ask(&mut store, 4.0, 0);
    assert!(store.answer(request.id, window(1000, 5..121)));
    assert_eq!(pass(&mut store, 4.0, 0), (None, None));
}

#[test]
fn reopen_keeps_the_rows_until_they_are_read_again() {
    let mut d = at(1000, 300);
    let old = d.server.rows.clone();
    for row in &mut d.server.rows {
        row.1 .1 = 1;
    }
    d.server.network.most = 50;
    d.store.reopen();
    d.step(0.0);
    assert_eq!(d.last_request().kind, RequestKind::Open);
    for index in d.drawn() {
        assert_eq!(
            d.store.get(index).map(|row| *row.1),
            Some(old[index as usize].1)
        );
    }
    d.wait(0.06);
    for index in 299..349 {
        assert_eq!(
            d.store.get(index).map(|row| row.1 .1),
            Some(1),
            "row {index}"
        );
    }
    assert_eq!(d.top, 300.0);
    d.rest();
    d.check_drawn();
}

/// Fails each request at once and gives the pauses until the next one.
fn pauses(store: &mut Store, now: &mut f64, n: usize) -> Vec<f64> {
    let mut pauses = Vec::new();
    let mut request = ask(store, *now, 0);
    for _ in 0..n {
        store.fail(request.id, RowFailure::Retry("down".into()));
        assert_eq!(store.error(), Some("down"));
        let (wake, none) = pass(store, *now, 0);
        assert_eq!(none, None);
        pauses.push(wake.expect("a wake"));
        // Not a moment earlier.
        assert_eq!(
            pass(store, *now + pauses[pauses.len() - 1] - 0.01, 0).1,
            None
        );
        *now += pauses[pauses.len() - 1];
        request = ask(store, *now, 0);
    }
    pauses
}

#[test]
fn rule5_backoff_1_2_4_to_30() {
    let (mut store, mut now) = (Store::new(), 0.0);
    let all = [1.0, 2.0, 4.0, 8.0, 16.0, 30.0, 30.0, 30.0];
    assert_eq!(pauses(&mut store, &mut now, 8), all);
    // A good answer ends the row of failures.
    store.reset();
    let request = ask(&mut store, now, 0);
    store.fail(request.id, RowFailure::Retry("down".into()));
    pass(&mut store, now, 0);
    let request = ask(&mut store, now + 1.0, 0);
    store.answer(request.id, window(1000, 0..121));
    assert_eq!(store.error(), None);
    let request = ask(&mut store, now + 2.0, 100);
    store.fail(request.id, RowFailure::Retry("down".into()));
    assert_eq!(pass(&mut store, now + 2.0, 100).0, Some(1.0));
}

#[test]
fn rule5_timeout_30_s() {
    let mut store = Store::new();
    let (wake, request) = pass(&mut store, 5.0, 0);
    let request = request.expect("a request");
    assert_eq!(wake, Some(30.0));
    assert_eq!(pass(&mut store, 34.9, 0).1, None);
    assert_eq!(store.error(), None);
    assert_eq!(pass(&mut store, 35.0, 0), (Some(1.0), None));
    assert_eq!(store.error(), Some("no answer within 30 seconds"));
    // Too late: a new request is due.
    assert!(!store.answer(request.id, window(1000, 0..121)));
    assert_ne!(ask(&mut store, 36.0, 0).id, request.id);
}

#[test]
fn rule5_final_and_closed_stop() {
    for closed in [false, true] {
        let mut store = Store::new();
        let request = ask(&mut store, 0.0, 0);
        if closed {
            store.closed(request.list, "session ended");
        } else {
            store.fail(request.id, RowFailure::Final("session ended".into()));
        }
        assert_eq!(store.error(), Some("session ended"));
        assert!(!store.is_loading());
        assert!(!store.answer(request.id, window(1000, 0..121)));
        for hour in 0..5 {
            assert_eq!(pass(&mut store, f64::from(hour) * 3600.0, 0), (None, None));
        }
        if closed {
            store.reopen();
        } else {
            store.reset();
        }
        assert_eq!(store.error(), None);
        let again = ask(&mut store, 1e6, 0);
        assert_eq!(again.kind, RequestKind::Open);
        assert_ne!(again.list, request.list);
    }
}

#[test]
fn rule6_late_messages_do_nothing() {
    let mut store = Store::new();
    let old = ask(&mut store, 0.0, 0);
    store.reset();
    let new = ask(&mut store, 0.1, 0);
    assert!(!store.answer(old.id, window(50, 0..50)));
    store.fail(old.id, RowFailure::Final("late".into()));
    store.closed(old.list, "late");
    let change = |count| RowChange {
        count,
        stale_from: Some(0),
        rows: vec![(3, 99, (99, 9))],
    };
    store.changed(old.list, change(5));
    assert_eq!((store.count(), store.error()), (None, None));
    assert!(store.answer(new.id, window(1000, 0..121)));
    // The same answer again, then the same messages for the old list.
    assert!(!store.answer(new.id, window(7, 0..7)));
    store.changed(old.list, change(5));
    store.closed(old.list, "late");
    assert_eq!((store.count(), store.error()), (Some(1000), None));
    assert_eq!(store.get(3), Some((&3, &(3, 0))));
    assert_eq!(pass(&mut store, 1.0, 0), (None, None));
}

#[test]
fn a_request_that_was_not_taken_is_not_given_late() {
    let mut store = Store::new();
    store.begin_frame(0.0);
    let shown = RowsShown {
        first: 0,
        offset: 0.0,
        drawn: 0..21,
        screen_rows: 20.0,
        user_input: false,
        focus: None,
    };
    store.end_frame(0.0, shown);
    store.reset();
    assert_eq!(store.take_requests(), []);
    assert!(pass(&mut store, 0.1, 0).1.is_some());
}

#[test]
fn rule14_empty_list() {
    let mut d = driver(0);
    d.rest();
    assert_eq!(d.store.count(), Some(0));
    assert_eq!((d.requests(), d.store.is_loading()), (1, false));
    assert_eq!((d.store.get(0), d.store.error()), (None, None));
    d.store.scroll_to_last();
    d.store.scroll_to_index(5);
    d.rest();
    assert_eq!(d.requests(), 1);
    // Another query.
    d.store.reset();
    assert_eq!(d.store.count(), None);
    d.server.rows = Server::new(3).rows;
    d.rest();
    d.check_drawn();
    assert_eq!(d.requests(), 2);
}

/// A request made by hand; its ids are those of a real one.
fn request(anchor: RowAnchor<u32>, before: usize, after: usize) -> RowRequest<u32> {
    let real = ask(&mut Store::new(), 0.0, 0);
    RowRequest {
        anchor,
        before,
        after,
        ..real
    }
}

#[test]
fn offset_and_limit() {
    let numbers = |index, before, after| {
        let request = request(RowAnchor::Index(index), before, after);
        (request.offset(), request.limit())
    };
    assert_eq!(numbers(500, 100, 120), (Some(400), Some(221)));
    assert_eq!(numbers(500, 0, 0), (Some(500), Some(1)));
    // Near the start there are fewer rows before the anchor.
    assert_eq!(numbers(30, 100, 120), (Some(0), Some(151)));
    assert_eq!(numbers(0, 100, 120), (Some(0), Some(121)));
    assert_eq!(
        numbers(u64::MAX, 1, usize::MAX),
        (Some(u64::MAX - 1), Some(usize::MAX))
    );
    let key = RowAnchor::Key {
        key: 3,
        index: Some(9),
    };
    let request = request(key, 100, 120);
    assert_eq!((request.offset(), request.limit()), (None, None));
}

#[test]
fn from_offset() {
    let window = RowWindow::from_offset(1000, 40, vec![(7, 'a'), (8, 'b')]);
    let RowWindow {
        count,
        first,
        anchor,
        rows,
    } = window;
    assert_eq!((count, first, anchor), (1000, 40, None));
    assert_eq!(rows, [(7, 'a'), (8, 'b')]);
}

#[test]
fn repeated_open_has_a_new_list_id() {
    let mut store = Store::new();
    let mut lists: Vec<ListId> = Vec::new();
    let mut ids: Vec<RequestId> = Vec::new();
    let mut now = 0.0;
    for _ in 0..4 {
        let request = ask(&mut store, now, 0);
        assert_eq!(request.kind, RequestKind::Open);
        assert!(!lists.contains(&request.list) && !ids.contains(&request.id));
        lists.push(request.list);
        ids.push(request.id);
        store.fail(request.id, RowFailure::Retry("down".into()));
        now += pass(&mut store, now, 0).0.expect("a wake");
    }
    // A store that takes the place of this one knows none of them either.
    let request = ask(&mut Store::new(), 0.0, 0);
    assert!(!lists.contains(&request.list) && !ids.contains(&request.id));
    // Within a list the id stays.
    let open = ask(&mut store, now, 0);
    store.answer(open.id, window(1000, 0..121));
    let more = ask(&mut store, now, 100);
    assert_eq!((more.kind, more.list), (RequestKind::Move, open.list));
}

#[test]
fn slow_scroll_over_1000_rows() {
    for delay in [0.0, 0.05, 0.3] {
        let mut d = driver(5000);
        d.server.network.delay = delay..delay;
        d.rest();
        let mut missing = 0;
        while d.top < 1000.0 {
            d.step(0.25);
            missing += d.drawn().filter(|&i| d.store.get(i).is_none()).count();
        }
        assert!(d.requests() <= 16, "{} requests at {delay} s", d.requests());
        assert_eq!(missing, 0, "rows came too late at {delay} s");
    }
}

#[test]
fn fling_over_the_list() {
    let mut d = at(26_000, 0);
    let before = d.requests();
    // It slows down as a fling does, from 3000 screens per second.
    let mut speed = 3000.0;
    while speed > 0.05 {
        d.scroll(speed, 1.0 / 60.0);
        speed *= 0.96;
    }
    d.rest();
    d.check_drawn();
    assert!(d.top > 24_000.0, "{}", d.top);
    let requests = d.requests() - before;
    assert!(requests <= 3, "{requests} requests");
}

#[test]
fn duplicate_keys_from_the_server() {
    let mut d = driver(1000);
    // In one answer, and in two: 122 is loaded after 90, and near enough to
    // the screen to be missed there.
    d.server.rows[7] = (5, (5, 77));
    d.server.rows[122] = (90, (90, 77));
    d.rest();
    assert_eq!(d.store.get(5), None);
    assert_eq!(d.store.get(7), Some((&5, &(5, 77))), "the later row stays");
    assert_eq!(d.requests(), 1);
    d.store.scroll_to_index(80);
    d.rest();
    d.wait(300.0);
    let copies = [90, 122].map(|i| d.store.get(i).is_some());
    assert_eq!(copies.iter().filter(|&&there| there).count(), 1);
    assert_eq!(d.store.error(), None);
    assert!(d.requests() <= 5, "{} requests", d.requests());
    // All rows the same.
    let mut d = driver(1000);
    d.server.rows.fill((1, (1, 1)));
    d.rest();
    d.scroll(1.0, 10.0);
    d.rest();
    assert!(d.requests() <= 40, "{} requests", d.requests());
}

#[test]
fn jump_is_given_until_a_pass_has_ended() {
    let mut store = Store::new();
    store.reset();
    let request = ask(&mut store, 0.0, 0);
    store.answer(request.id, window(1000, 0..121));
    store.scroll_to_index(40);
    let jump = RowsFrame {
        count: Some(1000),
        shift: 0,
        scroll_to: Some(40),
        glide_rows: 0,
        reset: false,
        waiting: false,
    };
    // A pass that gave up before it drew the rows.
    assert_eq!(store.begin_frame(1.0), jump);
    assert_eq!(store.begin_frame(1.0), jump);
    pass(&mut store, 1.0, 40);
    let done = RowsFrame {
        scroll_to: None,
        ..jump
    };
    assert_eq!(store.begin_frame(1.0), done);
    store.reset();
    let frame = store.begin_frame(2.0);
    assert!(frame.reset && frame.waiting);
    assert_eq!((frame.count, frame.scroll_to), (None, Some(0)));
}

/// No panic, and an end, whatever a server says.
#[test]
fn nonsense_from_the_server() {
    for seed in 0..300 {
        println!("seed {seed}");
        let mut rng = Rng::new(seed);
        let mut store: Store = RemoteRows::new().anchor_by_key(seed % 2 == 0);
        let odd = |rng: &mut Rng, near: u64| match rng.below(6) {
            0 => 0,
            1 => u64::MAX - rng.below(4),
            2 => rng.below(300),
            _ => near.saturating_add(rng.below(40)).saturating_sub(20),
        };
        let (mut now, mut first) = (0.0, 0);
        for round in 0..6 {
            // The view stands still; the answers come at once.
            let mut in_a_row = 0;
            for _ in 0..400 {
                let frame = store.begin_frame(now);
                let before = first;
                first = frame.scroll_to.unwrap_or(first);
                let count = frame.count.unwrap_or(u64::MAX);
                first = first.min(count.saturating_sub(20));
                if first != before {
                    in_a_row = 0;
                }
                let shown = RowsShown {
                    first,
                    offset: 0.0,
                    drawn: first.saturating_sub(1)..first.saturating_add(21).min(count),
                    screen_rows: 20.0,
                    user_input: false,
                    focus: Some(3),
                };
                let wake = store.end_frame(now, shown);
                let Some(request) = store.take_requests().pop() else {
                    in_a_row = 0;
                    match wake {
                        Some(wake) => now += wake,
                        None => break,
                    }
                    continue;
                };
                in_a_row += 1;
                assert!(in_a_row <= 250, "seed {seed}: no pause");
                let near = request.offset().unwrap_or(first);
                let keys = 1 + rng.below(400);
                let rows = 0..rng.below(130);
                let answer = RowWindow {
                    count: odd(&mut rng, near.saturating_add(100)),
                    first: odd(&mut rng, near),
                    anchor: rng.chance(0.5).then(|| odd(&mut rng, near)),
                    rows: rows.map(|_| (rng.below(keys) as u32, (0, 0))).collect(),
                };
                store.answer(request.id, answer);
                if rng.chance(0.05) {
                    let change = RowChange {
                        count: odd(&mut rng, near),
                        stale_from: rng.chance(0.5).then(|| odd(&mut rng, near)),
                        rows: vec![(odd(&mut rng, near), rng.below(keys) as u32, (0, 1))],
                    };
                    store.changed(request.list, change);
                    in_a_row = 0;
                }
            }
            match round % 3 {
                0 => store.scroll_to_index(odd(&mut rng, 5000)),
                1 => store.scroll_to_last(),
                _ if seed % 2 == 0 => store.scroll_to_key(rng.below(500) as u32),
                _ => store.reset(),
            }
        }
    }
}

/// A server that is slow, cuts, loses and mixes up its answers, and a user
/// who scrolls and jumps: at rest the screen is right.
#[test]
fn a_troubled_network_settles() {
    for seed in 0..40 {
        println!("seed {seed}");
        let mut rng = Rng::new(seed);
        let mut d = driver(3000);
        d.server.rng = Rng::new(seed + 1000);
        d.server.network.delay = 0.01..1.0;
        d.server.network.most = [50, 200][(seed % 2) as usize];
        d.server.network.drops = 0.05;
        d.server.network.fails = 0.1;
        for _ in 0..10 {
            match rng.below(4) {
                0 => d.store.scroll_to_index(rng.below(3100)),
                1 => d.scroll(rng.unit() * 8.0 - 4.0, 1.0),
                2 => d.wait(rng.unit() * 3.0),
                _ => d.store.reopen(),
            }
        }
        d.rest();
        d.check_drawn();
        assert_eq!(d.store.error(), None, "seed {seed}");
    }
}

/// Changes and answers in the order in which they happened.
#[test]
fn changes_in_order_are_read() {
    let mut d = at(1000, 300);
    let keys = |d: &Driver| d.server.rows.len();
    d.server.insert(d.now, 310, 5);
    d.rest();
    assert_eq!(keys(&d), 1005);
    d.check_drawn();
    d.server.delete(d.now, 200..305);
    d.rest();
    d.check_drawn();
    let requests = d.requests();
    d.server.edit(d.now, 305);
    d.rest();
    d.check_drawn();
    assert_eq!(d.requests(), requests, "the row came with the change");
    let list = d.last_request().list;
    d.server.push(d.now, Message::Closed(list, "bye".into()));
    d.rest();
    assert_eq!(d.store.error(), Some("bye"));
}
