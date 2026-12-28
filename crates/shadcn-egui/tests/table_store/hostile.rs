//! Servers that change without a word, count wrong, cut their answers or
//! talk nonsense: the rows get complete, and no run of requests is endless.

use crate::server::{Driver, Rng, Row, Server, Store};
use crate::{ask, asked, driver, pass, window};
use shadcn_egui::components::table::{
    RequestId, RowAnchor, RowChange, RowFailure, RowRequest, RowWindow, RowsShown,
};

/// The rows worth holding with 20 rows on the screen: these, one on each
/// side and a page on each side.
const WANTED: usize = 222;

/// Rests, and checks that the screen got complete soon and without a pause.
fn rest_soon(d: &mut Driver, what: &str) {
    // A page and more from a server with a limit of 10 rows.
    let most = if d.server.network.most < 50 { 30 } else { 9 };
    let (now, requests) = (d.now, d.requests());
    d.rest();
    let requests = d.requests() - requests;
    assert!(requests <= most, "{what}: {requests} requests");
    // A quarter of a second between two of them, but no pause.
    // New rows at the top glide in.
    let glide = if d.top == 0.0 { 0.5 } else { 0.0 };
    let least = 0.31 * requests as f64 + 0.1 + glide;
    assert!(d.now - now < least, "{what}: {} s", d.now - now);
    d.check_no_blank();
}

#[test]
fn rows_inserted_untold_leave_no_hole() {
    for most in [10, 50, usize::MAX] {
        for n in [1, 3, 30] {
            let mut d = driver(1000);
            d.server.network.most = most;
            d.rest();
            d.server.insert_untold(0, n);
            for step in 0..150 {
                d.step(1.0);
                rest_soon(&mut d.clone(), &format!("{n} rows, {most}, {step}"));
            }
        }
    }
    // The held rows were found to be old, so all are read again.
    let mut d = driver(1000);
    d.rest();
    d.server.insert_untold(0, 1);
    d.store.scroll_to_index(80);
    rest_soon(&mut d, "a jump");
    d.check_drawn();
}

#[test]
fn the_place_of_a_double_key_is_read_again_with_the_others() {
    let mut d = driver(1000);
    d.server.network.most = 50;
    d.server.rows[7].0 = 5;
    d.rest();
    assert_eq!(d.store.get(5), None);
    // The server puts it right, which a change of the list brings to light.
    d.server.rows[7].0 = 7;
    d.server.insert_untold(20, 1);
    d.scroll(1.5, 1.0);
    rest_soon(&mut d, "further down");
    d.store.scroll_to_first();
    rest_soon(&mut d, "back");
    d.check_drawn();
}

#[test]
fn rows_deleted_untold_leave_no_hole() {
    for most in [10, 50, usize::MAX] {
        for n in [1, 3, 30] {
            let mut d = driver(1000);
            d.server.network.most = most;
            d.store.scroll_to_index(600);
            d.rest();
            d.server.rows.drain(..n);
            for step in 0..150 {
                d.step(-1.0);
                rest_soon(&mut d.clone(), &format!("{n} rows, {most}, {step}"));
            }
        }
    }
}

#[test]
fn untold_changes_at_random_leave_no_hole() {
    for seed in 0..60 {
        println!("seed {seed}");
        let mut rng = Rng::new(seed);
        let mut d = driver(2000);
        d.rest();
        for _ in 0..200 {
            for _ in 0..6 {
                d.step(rng.unit() * 0.8 - 0.2);
            }
            if rng.chance(0.03) {
                let at = rng.below(d.server.rows.len() as u64) as usize;
                if rng.chance(0.5) {
                    d.server.insert_untold(at, 1);
                } else {
                    d.server.rows.remove(at);
                }
            }
        }
        rest_soon(&mut d, "at rest");
    }
}

/// Plays a table of `screen` rows, which stands still at the list's end, against
/// `answer` without any time in between; the requests until the store pauses
/// or has all it wants. Shorter waits than a pause take no part.
fn run(
    store: &mut Store,
    mut now: f64,
    screen: f32,
    mut answer: impl FnMut(&RowRequest<u32>) -> RowWindow<Row, u32>,
) -> usize {
    let mut top = 0.0_f64;
    let mut requests = 0;
    while requests < 3000 {
        let frame = store.begin_frame(now);
        let end = frame.count.map_or(0.0, |n| n as f64 - f64::from(screen));
        top = frame
            .scroll_to
            .map_or(top, |row| row as f64)
            .min(end)
            .max(0.0);
        let first = top.floor();
        let below = (top + f64::from(screen)).ceil() as u64 + 1;
        let shown = RowsShown {
            first: first as u64,
            offset: (top - first) as f32,
            drawn: (first as u64).saturating_sub(1)..below.min(frame.count.unwrap_or(below)),
            screen_rows: screen,
            user_input: false,
            focus: None,
        };
        let wake = store.end_frame(now, shown);
        let Some(request) = store.take_requests().pop() else {
            match wake {
                Some(wake) if wake < 0.5 => now += wake,
                _ => return requests,
            }
            continue;
        };
        requests += 1;
        let window = answer(&request);
        store.answer(request.id, window);
    }
    panic!("no pause after 3000 requests");
}

/// One row with a key of its own.
fn one(count: u64, index: u64, key: &mut u32) -> RowWindow<Row, u32> {
    *key += 1;
    RowWindow::from_offset(count, index, vec![(*key, (*key, 0))])
}

#[test]
fn a_shrinking_list_ends_in_a_pause() {
    for screen in [20.0, 20.5] {
        for (start, step) in [(1_000_000, 40), (1_000_000, 1), (1 << 50, 1 << 20)] {
            let (mut store, mut key, mut count) = (Store::new(), 0, start);
            run(&mut store, 0.0, screen, |_| window(start, 0..121));
            store.scroll_to_last();
            let requests = run(&mut store, 1.0, screen, |_| {
                count -= step;
                one(count, count - 1, &mut key)
            });
            assert!(requests <= 5, "{requests} at {screen}, {step}");
            assert!(store.error().is_some() && store.is_loading());
        }
    }
}

#[test]
fn a_growing_list_ends() {
    let (mut store, mut key, mut count) = (Store::new(), 0, 1);
    // Each answer has the row that was missing, and tells of one more.
    let requests = run(&mut store, 0.0, 20.0, |request| {
        count += 1;
        one(count, request.offset().expect("an index"), &mut key)
    });
    assert!(requests <= WANTED + 5, "{requests}");
}

#[test]
fn a_list_that_shrinks_and_grows_ends_in_a_pause() {
    let (mut store, mut key, mut long) = (Store::new(), 0, false);
    run(&mut store, 0.0, 20.0, |_| window(1000, 0..121));
    store.scroll_to_index(500);
    let requests = run(&mut store, 1.0, 20.0, |request| {
        long = !long;
        let at = request.offset().expect("an index");
        one(if long { 1000 } else { at + 1 }, at, &mut key)
    });
    assert!(requests <= WANTED + 5, "{requests}");
}

#[test]
fn a_run_costs_one_request_per_missing_row_at_most() {
    let (mut store, mut key, mut good) = (Store::new(), 0, 0);
    run(&mut store, 0.0, 20.0, |_| window(1000, 0..121));
    store.scroll_to_index(500);
    // One row at a time, and shortly before all are there a key that comes
    // again, so that all are read once more.
    let requests = run(&mut store, 1.0, 20.0, |request| {
        good += 1;
        if good % 71 == 0 {
            key -= 1;
        }
        let rows = asked(request);
        let at = if rows.start < 499 {
            rows.end - 1
        } else {
            rows.start
        };
        one(1000, at, &mut key)
    });
    // Three excuses alone would allow four times 71.
    assert!((150..=WANTED + 3).contains(&requests), "{requests}");
    assert!(store.error().is_some());
}

#[test]
fn a_gap_at_the_top_of_the_screen_is_closed_from_below() {
    // 11 rows are missing above the held ones, and the server sends 10.
    let mut d = driver(1000);
    d.server.network.most = 10;
    d.store.scroll_to_index(600);
    d.rest();
    let start = d.held()[0];
    d.store.scroll_to_index(start - 10);
    rest_soon(&mut d, "a jump");
    d.check_drawn();
}

#[test]
fn one_row_in_each_answer_fills_the_screen() {
    let mut d = driver(1000);
    d.server.network.most = 1;
    d.server.network.delay = 0.001..0.001;
    d.store.scroll_to_index(500);
    d.show(0.0);
    d.wait(0.9);
    // Without a pause, which would take a second.
    d.check_drawn();
    assert_eq!((d.store.is_loading(), d.store.error()), (false, None));
    // The same when all rows of an older list are there.
    d.server.network.most = usize::MAX;
    d.store.reopen();
    d.rest();
    assert_eq!(d.held().len(), WANTED);
    d.server.network.most = 1;
    d.store.reopen();
    let (now, before) = (d.now, d.requests());
    d.rest();
    // They wait for each other, but there is no pause.
    assert!(d.now - now < 0.26 * (d.requests() - before) as f64);
    d.check_drawn();
}

/// The requests for a scroll of 1000 rows upwards, when the first of them
/// has an answer of `short` rows and the others of at most `most`.
fn upwards(short: usize, most: usize) -> usize {
    let mut d = driver(5000);
    d.server.network.most = most;
    d.store.scroll_to_index(4000);
    d.rest();
    let before = d.requests();
    while d.top > 3000.0 {
        d.server.network.most = if d.requests() == before { short } else { most };
        d.step(-0.25);
    }
    d.rest();
    d.check_drawn();
    assert_eq!(d.store.error(), None);
    d.requests() - before
}

#[test]
fn one_short_answer_is_soon_forgotten() {
    let normal = upwards(usize::MAX, usize::MAX);
    assert!(normal <= 16, "{normal}");
    for short in [1, 5, 50] {
        let requests = upwards(short, usize::MAX);
        assert!(
            requests <= normal + 3,
            "{short} rows: {requests}, not {normal}"
        );
    }
    // A true limit: 20 requests are the least.
    let limited = upwards(50, 50);
    assert!(limited <= 35, "{limited}");
}

#[test]
fn rows_that_trade_places_end_in_a_pause() {
    let mut store = Store::new();
    let first = ask(&mut store, 0.0, 0);
    store.answer(first.id, window(1000, 0..10));
    let mut fresh = 5000;
    // The rows are of use, so each answer is taken. But after some new rows,
    // the key of the last one comes again at the next index.
    let mut taken = Vec::new();
    while let Some(request) = pass(&mut store, 1.0, 0).1 {
        let at = asked(&request).start;
        let rows = match at.checked_sub(1).and_then(|last| store.get(last)) {
            Some((&key, _)) => vec![(key, (key, 0))],
            None => (0..5).map(|i| (fresh + i, (0, 0))).collect(),
        };
        fresh += 5;
        taken.push(store.answer(request.id, RowWindow::from_offset(1000, at, rows)));
        assert!(taken.len() < 20, "no pause");
    }
    assert!(taken.iter().all(|&taken| taken), "{taken:?}");
    assert_eq!(store.error(), Some("the list changes while it is read"));
    assert_eq!(pass(&mut store, 1.0, 0).0, Some(1.0));
    // The list is still open. The blank rows led nowhere, so the old ones on
    // the screen go first.
    let next = ask(&mut store, 2.0, 0);
    assert_eq!((next.list, next.offset()), (first.list, Some(0)));
}

#[test]
fn key_not_found_is_told_until_the_view_moves() {
    let not_found = Some("the key was not found");
    let search = || {
        let mut d = Driver::new(Store::new().anchor_by_key(true), Server::new(1000));
        // Also when the list opens with it, and rows follow.
        d.store.scroll_to_key(5000);
        d.rest();
        d.check_drawn();
        assert_eq!(d.store.error(), not_found);
        d
    };
    let mut d = search();
    d.step(1.0);
    assert_eq!(d.store.error(), None);
    let mut d = search();
    d.store.reopen();
    assert_eq!(d.store.error(), None);
}

#[test]
fn rule3_fast_in_a_repeated_pass() {
    let mut d = driver(100_000);
    d.rest();
    let before = d.requests();
    for _ in 0..30 {
        d.now += 1.0 / 60.0;
        d.pass(0.0);
        d.pass(500.0);
        assert!(d.store.take_requests().is_empty(), "at {}", d.top);
    }
    d.rest();
    d.check_drawn();
    assert_eq!(d.requests(), before + 2);
}

#[test]
fn a_page_without_end_costs_no_time() {
    let (done, end) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut store = Store::new().page_size(usize::MAX);
        for (now, first) in [(0.0, 0), (1.0, 50), (2.0, 100)] {
            let request = ask(&mut store, now, 0);
            assert_eq!(request.offset(), Some(u64::from(first)));
            store.answer(request.id, window(u64::MAX - 1, first..first + 50));
        }
        done.send(()).expect("the test waits");
    });
    // A walk over all rows of the list would take years.
    let wait = std::time::Duration::from_secs(10);
    end.recv_timeout(wait).expect("no walk over the list");
}

#[test]
fn a_key_at_two_far_places_is_found_out() {
    // The server's limit keeps the two out of one answer.
    let mut d = driver(1000);
    d.server.network.most = 20;
    d.server.rows[110] = (70, (70, 77));
    d.store.scroll_to_index(80);
    d.wait(600.0);
    let first = d.requests();
    d.wait(600.0);
    // No storm: a pause of 30 seconds after each attempt at all rows, which
    // takes this server some 15 answers.
    let later = d.requests() - first;
    assert!(later <= 320, "{later} requests in ten minutes");
}

/// A small version of the review's hostile driver: no panic, bounded runs
/// and rows, and right rows once the server is good again.
#[test]
fn nonsense_then_a_good_server() {
    const SCREENS: [f32; 5] = [1.0, 0.0, 20.0, 20.5, 60.3];
    for seed in 0..200 {
        println!("seed {seed}");
        let mut rng = Rng::new(seed);
        let page = [0, 1, 7, 100, 100, 100][rng.below(6) as usize];
        let by_key = rng.chance(0.5);
        let store = Store::new().page_size(page).anchor_by_key(by_key);
        let mut d = Driver::new(store, Server::new(rng.below(3000) as u32));
        d.screen = SCREENS[rng.below(5) as usize];
        let rows = page.max(d.screen.ceil() as usize).max(1);
        let odd = |rng: &mut Rng, near: u64| match rng.below(8) {
            0 => 0,
            1 => u64::MAX - rng.below(4),
            2 => rng.below(300),
            3 => u64::MAX / 2,
            _ => near.saturating_add(rng.below(60)).saturating_sub(30),
        };
        let mut ids: Vec<RequestId> = Vec::new();
        let mut last: Option<RowRequest<u32>> = None;
        let mut in_a_row = 0;
        for _ in 0..300 {
            let step = [0.0, 0.016, 0.2, 0.2, rng.unit() * 90.0][rng.below(5) as usize];
            d.now += step;
            let mut moved = true;
            match rng.below(40) {
                0 => d.store.scroll_to_index(odd(&mut rng, 1000)),
                1 => d.store.scroll_to_last(),
                2 if by_key => d.store.scroll_to_key(rng.below(400) as u32),
                3 => d.store.reset(),
                4 => d.store.reopen(),
                5 => d.focus = Some(rng.below(400) as u32),
                6 => d.focus = None,
                _ => moved = false,
            }
            let scroll = if rng.chance(0.1) {
                rng.unit() * 133.0 - 60.0
            } else {
                0.0
            };
            d.pass(scroll);
            d.pass(0.0);
            if let Some(request) = d.store.take_requests().pop() {
                in_a_row = if moved || scroll != 0.0 {
                    1
                } else {
                    in_a_row + 1
                };
                assert!(
                    in_a_row <= 2 * rows + 70,
                    "seed {seed}: {in_a_row} requests"
                );
                ids.push(request.id);
                last = Some(request);
            }
            let Some(request) = &last else { continue };
            let near = request.offset().unwrap_or(d.drawn().start);
            let keys = 1 + rng.below(400);
            let new = 0..rng.below(130);
            let answer = RowWindow {
                count: odd(&mut rng, near.saturating_add(100)),
                first: odd(&mut rng, near),
                anchor: rng.chance(0.5).then(|| odd(&mut rng, near)),
                rows: new.map(|_| (rng.below(keys) as u32, (0, 1))).collect(),
            };
            match rng.below(12) {
                0 => {
                    let id = ids[rng.below(ids.len() as u64) as usize];
                    let count = d.store.count();
                    let taken = d.store.answer(id, answer);
                    assert!(id == request.id || !taken && d.store.count() == count);
                }
                1 => d.store.fail(request.id, RowFailure::Retry("down".into())),
                2 if rng.chance(0.05) => d.store.closed(request.list, "closed"),
                3 => {
                    let change = RowChange {
                        count: odd(&mut rng, near),
                        stale_from: rng.chance(0.5).then(|| odd(&mut rng, near)),
                        rows: vec![(odd(&mut rng, near), rng.below(400) as u32, (0, 2))],
                    };
                    d.store.changed(request.list, change);
                    in_a_row = 0;
                }
                4 => {}
                _ => {
                    d.store.answer(request.id, answer);
                }
            }
        }
        d.server.network.most = [50, 200, usize::MAX][rng.below(3) as usize];
        d.focus = None;
        d.store.reopen();
        rest_soon(&mut d, &format!("seed {seed}"));
        if !d.drawn().is_empty() {
            d.check_drawn();
        }
    }
}

#[test]
fn a_key_that_is_gone_from_its_row_is_asked_for_by_key() {
    // Untold changes and key anchors: the jump lands on the row itself.
    let mut d = Driver::new(Store::new().anchor_by_key(true), Server::new(1000));
    d.rest();
    d.server.insert_untold(0, 5);
    d.store.scroll_to_key(700);
    d.step(0.0);
    let anchor = &d.last_request().anchor;
    assert!(matches!(anchor, RowAnchor::Key { key: 700, .. }));
    d.rest();
    assert_eq!(d.top, 705.0);
    d.check_drawn();
}

/// The seconds for a scroll of 1000 rows, 20 in a second, of a user who
/// waits for blank rows, while each third request fails.
fn seconds_with_failures(most: usize, down: bool) -> f64 {
    let mut d = driver(3000);
    d.store.scroll_to_index(if down { 500 } else { 1500 });
    d.rest();
    d.server.network.most = most;
    d.server.network.fails_each = 3;
    let (start, from) = (d.now, d.top);
    let rows = if down { 1.0 } else { -1.0 } / 3.0;
    while (d.top - from).abs() < 1000.0 {
        let blank = d.drawn().any(|row| d.store.get(row).is_none());
        d.step(if blank { 0.0 } else { rows });
        assert!(d.now - start < 200.0, "{most} rows, down {down}: {}", d.top);
    }
    d.now - start
}

#[test]
fn rule5_an_answer_with_rows_ends_the_row_of_failures() {
    // The scroll itself takes 50 seconds. At a limit of 5 rows the 1000 rows
    // take 200 requests, and each other one a second after a failure.
    let up = seconds_with_failures(20, false);
    let down = seconds_with_failures(5, true);
    println!("{up} s, {down} s");
    assert!(up < 65.0, "{up} s");
    assert!(down < 130.0, "{down} s");
}

#[test]
fn rule7_untold_changes_are_read_again_every_250_ms_at_most() {
    let mut d = driver(5000);
    d.server.network.most = 50;
    d.rest();
    let before = d.requests();
    // For a minute 10 rows per second, and a new row at the top each 0.3 s.
    for frame in 0..3600 {
        if frame % 18 == 0 {
            d.server.insert_untold(0, 1);
        }
        d.step(1.0 / 6.0);
        d.check_no_blank();
    }
    // Four in each of the 60 seconds, and those for the 600 rows that came
    // into view, 25 at least by each.
    let requests = d.requests() - before;
    assert!(
        requests <= 4 * 60 + 600 / 25,
        "{requests} requests in a minute"
    );
    // Rows that are only old wait, blank ones do not.
    d.rest();
    d.server.insert_untold(0, 1);
    for jump in 1..=5 {
        d.store.scroll_to_index(1000 + jump * 300);
        d.show(0.0);
        // The answer under way and the one for this place.
        d.wait(0.12);
        d.check_no_blank();
    }
}

/// Plays 40 rounds of scrolls and untold changes of the list, and checks in
/// each frame that no row on the screen which had contents lost them.
fn check_rows_stay(seed: u64, most: usize) {
    let mut rng = Rng::new(seed);
    let mut d = driver(1000);
    d.screen = 60.0;
    d.server.network.most = most;
    d.store.scroll_to_index(400);
    d.rest();
    let mut had: Vec<u64> = d.drawn().collect();
    for round in 0..40 {
        let at = rng.below(d.server.rows.len() as u64 - 40) as usize;
        match rng.below(4) {
            0 => d.server.insert_untold(at, 1 + rng.below(30) as u32),
            1 => drop(d.server.rows.drain(at..at + 1 + rng.below(30) as usize)),
            2 => d.store.reopen(),
            _ => {}
        }
        let speed = rng.unit() * 3.0 - 1.5;
        for _ in 0..20 {
            d.step(speed);
            let shown = |row: &u64| d.store.get(*row).is_some();
            let lost = had
                .iter()
                .find(|row| d.drawn().contains(row) && !shown(row));
            assert_eq!(lost, None, "seed {seed}, {most} rows, round {round}");
            had = d.drawn().filter(shown).collect();
        }
    }
    d.rest();
    d.check_no_blank();
}

#[test]
fn rows_stay_on_the_screen_until_they_are_read_again() {
    for seed in 0..50 {
        for most in [5, 50, usize::MAX] {
            check_rows_stay(seed, most);
        }
    }
}

#[test]
fn a_key_is_known_at_its_new_index_when_the_old_place_is_read_again() {
    let mut store = Store::new();
    let request = ask(&mut store, 0.0, 0);
    store.answer(request.id, window(1000, 0..121));
    // One row more at the top: row 120 is now at 121, and the server sends 29.
    let moved = |first: u32, end: u32| {
        let rows = (first..end).map(|at| (at - 1, (at - 1, 1))).collect();
        RowWindow::from_offset(1001, u64::from(first), rows)
    };
    let request = ask(&mut store, 1.0, 80);
    assert_eq!(request.offset(), Some(121));
    store.answer(request.id, moved(121, 150));
    // Until its place is read again, the row stays there too.
    assert_eq!(store.get(120), Some((&120, &(120, 1))));
    assert_eq!(store.get(121), Some((&120, &(120, 1))));
    let request = ask(&mut store, 2.0, 80);
    // Four rows more than the screen has, above it: the first may have gone up.
    assert_eq!(request.offset(), Some(76));
    store.answer(request.id, moved(76, 121));
    assert_eq!(store.get(120), Some((&119, &(119, 1))));
    assert_eq!(store.update(&120, |row| row.1), Some(1));
}

/// The drawn rows whose contents are not those of the server.
fn wrong(d: &Driver) -> Vec<u64> {
    let real = d.server.rows.len() as u64;
    let right = |&row: &u64| {
        let (key, contents) = &d.server.rows[row as usize];
        d.store.get(row) == Some((key, contents))
    };
    let drawn = d.drawn();
    (drawn.start..drawn.end.min(real))
        .filter(|row| !right(row))
        .collect()
}

#[test]
fn rows_that_never_come_do_not_keep_old_ones() {
    // The count is too high, and the view is near the last row there is.
    for most in [20, 50, usize::MAX] {
        for first in [960, 970, 979, 995] {
            let mut d = driver(1000);
            d.server.phantoms = 300;
            d.server.network.most = most;
            d.store.scroll_to_index(first);
            d.show(0.0);
            d.wait(20.0);
            assert_eq!(wrong(&d), [], "{most} rows from {first}: before");
            d.server.insert_untold(0, 1);
            d.wait(90.0);
            assert_eq!(wrong(&d), [], "{most} rows from {first}");
        }
    }
}

#[test]
fn update_reaches_a_row_at_each_place_where_it_shows() {
    let mut store = Store::new();
    let request = ask(&mut store, 0.0, 0);
    store.answer(request.id, window(1000, 0..121));
    // Row 95 comes again at 121, and its old place is still on the screen.
    let request = ask(&mut store, 1.0, 80);
    let rows = (0..30).map(|i| (95 + i, (95 + i, 1))).collect();
    store.answer(request.id, RowWindow::from_offset(1026, 121, rows));
    assert_eq!(
        store.update(&95, |row| std::mem::replace(&mut row.1, 7)),
        Some(1)
    );
    assert_eq!(store.get(95), Some((&95, &(95, 7))));
    assert_eq!(store.get(121), Some((&95, &(95, 7))));
    // The new place is dropped, the old one still shows.
    store.scroll_to_index(20);
    let first = store.begin_frame(1.1).scroll_to.expect("a jump");
    pass(&mut store, 1.1, first - 1);
    pass(&mut store, 1.1, 0);
    assert!(store.get(121).is_none() && store.get(95).is_some());
    assert_eq!(
        store.update(&95, |row| std::mem::replace(&mut row.1, 8)),
        Some(7)
    );
    assert_eq!(store.get(95), Some((&95, &(95, 8))));
    // And it is gone with the last place.
    store.scroll_to_index(500);
    pass(&mut store, 1.1, 500);
    assert_eq!(store.update(&95, |_| ()), None);
}

#[test]
fn blank_rows_on_the_screen_come_before_old_ones() {
    let mut store = Store::new();
    let request = ask(&mut store, 0.0, 0);
    store.answer(request.id, window(1000, 0..121));
    // Row 120 comes again at 121: all held rows, 0 to 149, are old.
    let request = ask(&mut store, 1.0, 80);
    let rows = (120..149).map(|key| (key, (key, 0))).collect();
    store.answer(request.id, RowWindow::from_offset(1001, 121, rows));
    // At 140 the old rows end in the middle of the screen.
    assert_eq!(asked(&ask(&mut store, 2.0, 140)).start, 150);
}

#[test]
fn blank_rows_near_the_screen_do_not_wait_with_old_ones() {
    let mut store = Store::new();
    let request = ask(&mut store, 0.0, 0);
    store.answer(request.id, window(1000, 0..121));
    let request = ask(&mut store, 1.0, 80);
    let rows = (120..149).map(|key| (key, (key, 0))).collect();
    store.answer(request.id, RowWindow::from_offset(1001, 121, rows));
    // Seven of the old rows. The next have to wait a little.
    let request = ask(&mut store, 2.0, 120);
    assert_eq!(asked(&request).start, 116);
    let rows = (115..122).map(|key| (key, (key, 0))).collect();
    store.answer(request.id, RowWindow::from_offset(1001, 116, rows));
    // The first row in view was one of them: the held rows moved with it.
    let request = ask(&mut store, 2.05, 121);
    assert_eq!(asked(&request).start, 151);
}

/// The seconds from the first right row on until all rows on the screen that
/// the server has are right, and the requests in that time.
fn seconds_until_right(d: &mut Driver) -> f64 {
    let real = d.server.rows.len() as u64;
    let shown = |d: &Driver| d.drawn().filter(|&row| row < real).count();
    while wrong(d).len() == shown(d) {
        d.step(0.0);
        assert!(d.now < 200.0, "no row came");
    }
    let start = d.now;
    while !wrong(d).is_empty() {
        d.step(0.0);
        assert!(d.now < start + 100.0, "{:?} are old", wrong(d));
    }
    d.now - start
}

#[test]
fn old_rows_are_read_without_a_pause_for_blank_ones_that_never_come() {
    let mut d = driver(1000);
    d.server.phantoms = 300;
    d.server.network.most = 1;
    d.store.scroll_to_index(979);
    d.show(0.0);
    d.wait(120.0);
    assert_eq!(wrong(&d), []);
    d.server.insert_untold(0, 1);
    // 22 rows, one in each quarter of a second.
    let seconds = seconds_until_right(&mut d);
    assert!(seconds < 6.5, "{seconds} s");
}

#[test]
fn blank_and_old_rows_that_do_not_come_take_turns() {
    let mut store = Store::new();
    let request = ask(&mut store, 0.0, 0);
    store.answer(request.id, window(1000, 0..121));
    let request = ask(&mut store, 1.0, 80);
    let rows = (120..149).map(|key| (key, (key, 0))).collect();
    store.answer(request.id, RowWindow::from_offset(1001, 121, rows));
    // The old rows end at 149, in the middle of the screen. Nothing comes.
    let mut now = 2.0;
    let mut starts = Vec::new();
    for _ in 0..4 {
        let request = ask(&mut store, now, 140);
        starts.push(asked(&request).start);
        store.answer(request.id, window(1001, 0..0));
        now += pass(&mut store, now, 140).0.expect("a pause");
    }
    assert_eq!(starts, [150, 136, 150, 136]);

    // Once blank rows came, they go first again: 5 come, and the key of the
    // last one shows that all rows are old.
    let shifted = |rows: std::ops::Range<u32>| rows.map(|at| (at - 1, (at - 1, 0)));
    let request = ask(&mut store, now, 140);
    store.answer(request.id, window(1001, 0..0));
    now += pass(&mut store, now, 140).0.expect("a pause");
    let request = ask(&mut store, now, 140);
    let rows = shifted(139..150).collect();
    store.answer(request.id, RowWindow::from_offset(1001, 139, rows));
    let request = ask(&mut store, now, 140);
    assert_eq!(asked(&request).start, 150);
    let rows = shifted(150..154).chain([(140, (140, 0))]).collect();
    store.answer(request.id, RowWindow::from_offset(1001, 150, rows));
    assert_eq!(asked(&ask(&mut store, now + 1.0, 140)).start, 155);
}

#[test]
fn rule5_a_server_that_gives_nothing_is_asked_twice_a_minute() {
    // The screen is full of old rows; blank ones are on it, near it, or not.
    for (first, count) in [(0, 121), (100, 200), (400, 1000)] {
        let mut store = Store::new();
        let shown = |store: &mut Store, now: f64| {
            store.begin_frame(now);
            let drawn = first.max(1) - 1..(first + 61).min(count);
            let shown = RowsShown {
                first,
                offset: 0.0,
                drawn,
                screen_rows: 60.0,
                user_input: false,
                focus: None,
            };
            let wake = store.end_frame(now, shown);
            (wake, store.take_requests().pop())
        };
        store.scroll_to_index(first);
        let request = shown(&mut store, 0.0).1.expect("a request");
        let from = asked(&request).start;
        let all = window(count, from as u32..(from as u32 + 80).min(count as u32));
        store.answer(request.id, all);
        // From now on all rows are those of an older list.
        store.reopen();
        let request = shown(&mut store, 0.1).1.expect("a request");
        store.answer(request.id, window(count, from as u32..from as u32 + 1));
        let (mut now, mut pauses, mut times) = (0.2, Vec::new(), Vec::new());
        while now < 1000.0 {
            match shown(&mut store, now) {
                (_, Some(request)) => {
                    times.push(now);
                    store.answer(request.id, window(count, 0..0));
                }
                (wake, None) => {
                    pauses.push(wake.expect("a wake"));
                    now += pauses[pauses.len() - 1];
                }
            }
        }
        pauses.retain(|&pause| pause > 0.3);
        let pauses: Vec<f64> = pauses.iter().map(|pause| pause.round()).collect();
        assert_eq!(pauses[..7], [1.0, 2.0, 4.0, 8.0, 16.0, 30.0, 30.0]);
        let late = times.iter().filter(|&&at| at > 400.0).count();
        assert!(late <= 20, "{late} requests in ten minutes");
    }
}
