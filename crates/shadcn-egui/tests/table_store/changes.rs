//! Rules 7 to 10: what the server tells unasked, the place of the view, new
//! rows at the top, a new connection.

use crate::server::{Driver, Key, Rng, Server, Store, FRAME};
use crate::{ask, asked, at, pass, window};
use shadcn_egui::components::table::{RequestKind, RowAnchor, RowChange, RowRequest};

/// As `at`, with a server that finds rows by their keys.
fn keyed(rows: u32, top: u64) -> Driver {
    let mut d = Driver::new(Store::new().anchor_by_key(true), Server::new(rows));
    d.rest();
    d.store.scroll_to_index(top);
    d.rest();
    d
}

/// Rests, and checks in each frame that the row stays at its place.
fn rest_at(d: &mut Driver, row: (Key, f64)) {
    for _ in 0..180 {
        d.step(0.0);
        assert!(d.shows_at(row), "{row:?} left its place, top {}", d.top);
        d.check_no_blank();
    }
    d.rest();
    assert!(d.shows_at(row));
    d.check_drawn();
}

fn change(
    count: u64,
    stale_from: Option<u64>,
    rows: &[(u64, Key, u32)],
) -> RowChange<(Key, u32), Key> {
    let rows = rows.iter().map(|&(at, key, n)| (at, key, (key, n)));
    RowChange {
        count,
        stale_from,
        rows: rows.collect(),
    }
}

#[test]
fn rule7_reads_again_every_250_ms_at_most() {
    for mut d in [at(5000, 2000), keyed(5000, 2000)] {
        let (before, row) = (d.requests(), d.first().expect("a row"));
        for i in 0..1000 {
            d.server.insert(d.now, 0, 1);
            d.now += 0.01;
            d.show(0.0);
            assert!(d.shows_at(row), "change {i}");
        }
        let requests = d.requests() - before;
        assert!((38..=41).contains(&requests), "{requests} requests");
        assert_eq!(d.store.error(), None);
        rest_at(&mut d, row);
        assert_eq!(d.top, 3000.0);
    }
}

#[test]
fn rule7_content_updates_ask_nothing() {
    let mut d = at(5000, 2000);
    let before = d.requests();
    for i in 0..1000 {
        d.server.edit(d.now, 1990 + i % 40);
        d.now += 0.01;
        d.show(0.0);
    }
    d.rest();
    d.check_drawn();
    assert_eq!(d.requests(), before);
}

#[test]
fn rule7_change_during_a_request_is_laid_over() {
    let mut store = Store::new();
    let request = ask(&mut store, 0.0, 0);
    store.answer(request.id, window(1000, 0..121));
    let request = ask(&mut store, 1.0, 80);
    assert_eq!(asked(&request).start, 121);
    // One row that is held, one that is not, one that is moved along.
    store.changed(
        request.list,
        change(1000, None, &[(90, 90, 7), (125, 125, 7)]),
    );
    store.changed(request.list, change(1000, Some(150), &[(160, 155, 7)]));
    store.answer(request.id, window(1000, 121..202));
    let contents = |store: &Store, at: u64| store.get(at).map(|row| row.1 .1);
    for at in [90, 125, 155] {
        assert_eq!(contents(&store, at), Some(7), "row {at}");
    }
    assert_eq!(contents(&store, 126), Some(0));
    // The rows from 150 on are read once more, and only those.
    let request = ask(&mut store, 2.0, 110);
    assert_eq!(asked(&request).start, 150);
    store.answer(request.id, window(1000, 150..232));
    assert_eq!(pass(&mut store, 3.0, 110), (None, None));
}

#[test]
fn rule7_an_answer_from_before_does_not_undo_a_change() {
    let mut store = Store::new();
    let request = ask(&mut store, 0.0, 0);
    store.answer(request.id, window(1000, 0..121));
    // The answer has all rows, some of them held, and all are older.
    let list = request.list;
    store.changed(list, change(1000, Some(0), &[]));
    let request = ask(&mut store, 1.0, 0);
    store.changed(list, change(1000, None, &[(5, 5, 7)]));
    store.answer(request.id, window(1000, 0..121));
    assert_eq!(store.get(5), Some((&5, &(5, 7))));
    // Rows are gone at the end, where nobody looks: only the count changes.
    let request = ask(&mut store, 2.0, 80);
    store.changed(list, change(990, Some(500), &[]));
    store.answer(request.id, window(1000, 121..202));
    assert_eq!(store.count(), Some(990));
    assert_eq!(pass(&mut store, 3.0, 80), (None, None));
}

#[test]
fn rule7_count_waits_for_the_answer() {
    let mut d = at(1000, 300);
    d.server.insert(d.now, 0, 7);
    let requests = d.requests();
    while d.requests() == requests {
        d.step(0.0);
        assert_eq!((d.store.count(), d.top), (Some(1000), 300.0));
    }
    d.wait(0.1);
    assert_eq!((d.store.count(), d.top), (Some(1007), 307.0));
    // Nothing on the screen may have moved: no answer to wait for.
    let requests = d.requests();
    d.server.insert(d.now, 1007, 3);
    d.wait(0.1);
    assert_eq!((d.store.count(), d.requests()), (Some(1010), requests));
}

#[test]
fn rule7_a_waiting_count_comes_also_when_the_rows_left_the_screen() {
    let mut d = at(1000, 500);
    let list = d.last_request().list;
    d.server.rows.truncate(990);
    d.server.network.delay = 5.0..5.0;
    d.store.changed(list, change(990, Some(510), &[]));
    d.show(0.0);
    assert_eq!(d.store.count(), Some(1000));
    while d.store.count() == Some(1000) {
        assert!(d.top > 400.0, "the count never came");
        d.step(-0.5);
    }
    assert_eq!(d.store.count(), Some(990));
    // It came at the end of the pass, so the table has yet to show it.
    assert_eq!(d.frame.and_then(|frame| frame.count), Some(1000));
    assert_eq!(d.wake, Some(d.now));
}

#[test]
fn rule7_an_unknown_row_at_a_held_index_has_the_rows_read_again() {
    let mut d = at(1000, 300);
    // The server has another row there, and nobody told that rows moved.
    d.server.insert_untold(310, 1);
    d.server.edit(d.now, 310);
    d.rest();
    let key = d.server.rows[310].0;
    assert_eq!(d.store.get(310).map(|row| *row.0), Some(key));
    let drawn = d.drawn().map(|i| d.store.get(i).map(|row| *row.0));
    let server = d.drawn().map(|i| Some(d.server.rows[i as usize].0));
    assert!(drawn.eq(server));
}

#[test]
fn rule8_changes_faster_than_the_answers() {
    for mut d in [at(5000, 2000), keyed(5000, 2000)] {
        d.server.network.delay = 0.8..0.8;
        let row = d.first().expect("a row");
        for i in 0..2000 {
            d.server.insert(d.now, 0, 1);
            d.now += 0.01;
            d.show(0.0);
            assert!(d.shows_at(row), "change {i}, top {}", d.top);
        }
    }
}

#[test]
fn rule7_key_is_held_once() {
    for mut d in [at(1000, 300), keyed(1000, 300)] {
        // Row 310 goes to 290, then back beyond the screen.
        for (from, to) in [(310, 290), (290, 350)] {
            let row = d.server.rows.remove(from);
            d.server.rows.insert(to, row);
            d.server.push(
                d.now,
                crate::Message::Changed(d.last_request().list, change(1000, Some(290), &[])),
            );
            d.rest();
            d.check_drawn();
            // Far from the screen an old place may still show a row.
            let near = d.drawn().start - 25..d.drawn().end + 25;
            let keys = near.filter_map(|i| d.store.get(i)).map(|row| *row.0);
            let mut keys: Vec<Key> = keys.collect();
            assert_eq!(keys.len(), 72);
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), 72);
        }
    }
}

#[test]
fn rule8_key_anchor_keeps_the_row() {
    for most in [1, 5, 50, usize::MAX] {
        let mut d = keyed(1000, 300);
        d.step(0.4);
        d.server.network.most = most;
        let (row, requests) = (d.first().expect("a row"), d.requests());
        d.server.insert(d.now, 0, 10_000);
        d.wait(0.12);
        assert!((d.top - 10_300.4).abs() < 1e-6, "{}", d.top);
        assert_eq!(d.requests() - requests, 1);
        let anchor = RowAnchor::Key {
            key: 300,
            index: Some(300),
        };
        assert_eq!(d.server.log[requests].1.anchor, anchor);
        rest_at(&mut d, row);
        d.server.delete(d.now, 5..10_100);
        rest_at(&mut d, row);
        assert!((d.top - 205.4).abs() < 1e-6, "{}", d.top);
    }
}

#[test]
fn rule8_changes_that_nobody_told() {
    // The next answer shows rows in the place of those in view.
    let mut d = keyed(1000, 300);
    let row = d.first().expect("a row");
    d.server.insert_untold(0, 500);
    d.store.reopen();
    rest_at(&mut d, row);
    assert_eq!(d.top, 800.0);
}

#[test]
fn rule8_index_anchor_up_to_100() {
    let mut d = at(1000, 300);
    let row = d.first().expect("a row");
    d.server.insert(d.now, 200, 100);
    rest_at(&mut d, row);
    assert_eq!(d.top, 400.0);
    d.server.delete(d.now, 250..350);
    rest_at(&mut d, row);
    assert_eq!(d.top, 300.0);
    // Beyond that the table stays at its index.
    d.server.insert(d.now, 0, 500);
    d.rest();
    assert_eq!(d.top, 300.0);
    d.check_drawn();
}

#[test]
fn rule8_index_anchor_finds_a_row_that_moved_up() {
    // It went up by 3 and the one after the next down by 1, so that one does
    // not tell where it is.
    for most in [usize::MAX, 50] {
        let mut d = at(1000, 300);
        d.server.network.most = most;
        // The store hears of the limit.
        d.store.scroll_to_index(600);
        d.rest();
        d.store.scroll_to_index(300);
        d.rest();
        let row = d.first().expect("a row");
        d.server.delete(d.now, 285..288);
        d.server.insert(d.now, 299, 4);
        rest_at(&mut d, row);
        assert_eq!(d.top, 297.0);
    }
}

#[test]
fn rule8_index_anchor_reaches_half_an_answer_and_half_a_screen() {
    // With answers of 50 rows and 20 on the screen.
    for rows in [1, 10, 34] {
        for insert in [true, false] {
            let mut d = at(3000, 100);
            d.server.network.most = 50;
            d.store.scroll_to_index(1000);
            d.rest();
            let row = d.first().expect("a row");
            if insert {
                d.server.insert(d.now, 500, rows);
            } else {
                d.server.delete(d.now, 500..500 + rows as usize);
            }
            rest_at(&mut d, row);
        }
    }
}

#[test]
fn rule8_index_anchor_with_small_changes_and_a_server_limit() {
    for seed in 0..40 {
        let mut rng = Rng::new(seed);
        let mut d = at(3000, 100);
        d.server.network.most = 50;
        d.server.network.delay = [0.05..0.05, 0.4..0.4][seed as usize % 2].clone();
        d.store.scroll_to_index(500);
        d.rest();
        let requests = d.requests();
        for _ in 0..1800 {
            if rng.chance(0.025) {
                let (top, n) = (d.top as u64, 1 + rng.below(6));
                // Above the view, in it, or below.
                let at = match rng.below(3) {
                    0 => rng.below(top),
                    1 => top + rng.below(20),
                    _ => top + 25 + rng.below(500),
                } as usize;
                if rng.chance(0.5) {
                    d.server.insert(d.now, at, n as u32);
                } else {
                    d.server.delete(d.now, at..at + n as usize);
                }
            }
            let top = d.top as u64;
            let rows = (top..top + 20).filter_map(|i| Some((*d.store.get(i)?.0, (i - top) as f64)));
            let rows: Vec<_> = rows.collect();
            d.step(0.0);
            let there = |key: Key| {
                let mut drawn = d.drawn().filter_map(|i| d.store.get(i));
                d.server.rows.iter().any(|row| row.0 == key) || drawn.any(|row| *row.0 == key)
            };
            let row = rows.into_iter().find(|row| there(row.0));
            let row = row.expect("a row that is left");
            assert!(d.shows_at(row), "seed {seed}: {row:?} left, top {}", d.top);
        }
        let requests = d.requests() - requests;
        assert!(requests <= 85, "seed {seed}: {requests} requests in 30 s");
        d.rest();
        d.check_drawn();
    }
}

#[test]
fn rule8_row_gone_next_one_takes_over() {
    for mut d in [at(1000, 300), keyed(1000, 300)] {
        d.server.delete(d.now, 295..303);
        rest_at(&mut d, (303, 3.0));
        assert_eq!(d.top, 292.0);
    }
    // The server cannot tell where the row was, or gives back the index of the
    // request, and the others are far away.
    let mut d = keyed(1000, 300);
    for knows_place in [true, false] {
        d = keyed(1000, 300);
        d.server.knows_place = knows_place;
        d.server.delete(d.now, 300..302);
        d.server.insert(d.now, 0, 10_000);
        rest_at(&mut d, (302, 2.0));
    }
    // None of the rows is left: the table stays at its index.
    let top = d.top as usize;
    d.server.delete(d.now, top - 5..top + 40);
    d.rest();
    d.check_drawn();
    assert_eq!(d.store.error(), None);
    // One that gives back the index may not know better: two more rows are
    // tried.
    let mut d = keyed(1000, 300);
    d.server.delete(d.now, 260..340);
    let requests = d.requests();
    d.rest();
    assert_eq!((d.top, d.requests() - requests), (300.0, 3));
    d.check_drawn();
    // One that gives another place knows it, and is asked once.
    let (mut store, first) = keyed_store();
    store.changed(first.list, change(1500, Some(0), &[]));
    let request = ask(&mut store, 1.0, 300);
    let mut answer = window(1500, 699..922);
    for (key, _) in &mut answer.rows {
        *key += 5000;
    }
    answer.anchor = Some(800);
    assert!(store.answer(request.id, answer));
    assert_eq!(store.begin_frame(1.1).shift, 500);
    assert_eq!(pass(&mut store, 2.0, 800), (None, None));
}

#[test]
fn rule7_an_old_count_does_not_move_the_view() {
    // An edit from before the list grew comes after the answer.
    let mut d = at(1000, 980);
    let list = d.last_request().list;
    d.server.insert(d.now, 0, 50);
    d.rest();
    let row = d.first().expect("a row");
    d.store.changed(list, change(1000, None, &[(5, 5, 1)]));
    rest_at(&mut d, row);
    assert_eq!((d.top, d.store.count()), (1030.0, Some(1050)));
}

#[test]
fn rule7_an_older_answer_does_not_take_back_a_count() {
    let mut store = Store::new();
    let request = ask(&mut store, 0.0, 865);
    store.answer(request.id, window(1000, 845..1000));
    let request = ask(&mut store, 1.0, 865);
    // Rows come at the end during the request, and the user goes there.
    store.changed(request.list, change(1031, Some(1000), &[]));
    assert_eq!(store.count(), Some(1031));
    store.scroll_to_index(985);
    pass(&mut store, 1.1, 985);
    store.answer(request.id, window(1000, 745..845));
    assert_eq!(store.begin_frame(1.2).shift, 0);
    assert_eq!(store.count(), Some(1031));

    // One that waits for the rows is not shown: that of the answer is taken.
    let mut store = Store::new();
    let request = ask(&mut store, 0.0, 300);
    store.answer(request.id, window(1000, 200..422));
    store.changed(request.list, change(950, Some(0), &[]));
    let request = ask(&mut store, 1.0, 300);
    store.changed(request.list, change(940, Some(0), &[]));
    store.answer(request.id, window(950, 200..422));
    assert_eq!(store.count(), Some(950));
}

#[test]
fn rule8_rows_inserted_in_the_view_are_no_deletion() {
    // The rows from 310 on are read again, and it is 310 that moved, not 300.
    let mut store = Store::new();
    let request = ask(&mut store, 0.0, 300);
    store.answer(request.id, window(1000, 200..422));
    store.changed(request.list, change(1008, Some(0), &[]));
    let request = ask(&mut store, 1.0, 300);
    let mut answer = window(1008, 310..422);
    let new = (0..8).map(|i| (5000 + i, (5000 + i, 0)));
    answer.rows.splice(0..0, new);
    store.answer(request.id, answer);
    assert_eq!(store.begin_frame(2.0).shift, 0);
}

/// A store with key anchors that shows the rows from 300 on, and has 200 to 421.
fn keyed_store() -> (Store, RowRequest<Key>) {
    let mut store = Store::new().anchor_by_key(true);
    let request = ask(&mut store, 0.0, 300);
    store.answer(request.id, window(1000, 200..422));
    (store, request)
}

#[test]
fn rule8_an_answer_cut_before_the_row_does_not_take_the_next_one() {
    let (mut store, first) = keyed_store();
    store.changed(first.list, change(1000, Some(0), &[]));
    let request = ask(&mut store, 1.0, 300);
    // Row 300 is where it was, and those after 302 went up.
    let mut answer = window(1000, 199..219);
    answer.rows.extend((303..323).map(|key| (key, (key, 0))));
    answer.anchor = Some(300);
    assert!(store.answer(request.id, answer));
    assert_eq!(store.begin_frame(1.1).shift, 0);
    let request = ask(&mut store, 2.0, 300);
    let anchor = RowAnchor::Key {
        key: 300,
        index: Some(300),
    };
    assert_eq!((request.anchor, request.before), (anchor, 0));
}

#[test]
fn rule8_an_answer_for_a_place_the_app_gave_up_leaves_the_view() {
    let (mut store, _) = keyed_store();
    store.scroll_to_key(5000);
    let request = ask(&mut store, 1.0, 300);
    store.scroll_to_index(310);
    store.begin_frame(1.1);
    pass(&mut store, 1.1, 310);
    // The list has other rows there by now.
    let mut answer = window(1500, 290..411);
    for (key, _) in &mut answer.rows {
        *key += 5000;
    }
    answer.anchor = Some(290);
    store.answer(request.id, answer);
    assert_eq!(store.get(310).map(|row| *row.0), Some(310));
    let request = ask(&mut store, 2.0, 310);
    let anchor = RowAnchor::Key {
        key: 310,
        index: Some(310),
    };
    assert_eq!(request.anchor, anchor);
}

#[test]
fn rule8_100_deleted_above_near_the_end() {
    // With index anchors only where the answers reach the rows.
    let keyed = [850, 930, 960, 980].map(|first| keyed(1000, first));
    for mut d in keyed.into_iter().chain([at(1000, 960), at(1000, 980)]) {
        d.server.network.most = 50;
        let row = d.first().expect("a row");
        // Twice: the store does not know of the limit, and then it does.
        for _ in 0..2 {
            d.server.delete(d.now, 200..300);
            rest_at(&mut d, row);
        }
        assert_eq!(d.top, f64::from(row.0) - 200.0);
    }
}

#[test]
fn rule9_a_glide_gives_no_new_requests() {
    // The list grows with each request, and each answer has 3 rows. A run
    // that began anew in each frame of a glide would never pause.
    let mut d = at(3000, 0);
    d.server.network.most = 3;
    d.store.reset();
    let start = d.requests();
    let mut seen = start;
    for _ in 0..600 {
        d.step(0.0);
        if d.requests() > seen {
            seen = d.requests();
            d.server.insert_untold(0, 3);
        }
    }
    assert!(seen - start <= 60, "{} requests in 10 s", seen - start);
}

#[test]
fn rule8_a_server_that_fails_for_keys_that_are_gone() {
    // The rows from 850 to 1200 go, and the server fails for each of their
    // keys, where it should answer that it has no place for them. The user
    // stays, or goes on to where the held rows end, below or above, and the
    // app may open the list again or look for a row that is gone. Rows may
    // then stay blank or old. But the store keeps its pauses, and all is right
    // once the server answers as it should.
    for (rows, most) in [(0, usize::MAX), (110, usize::MAX), (-110, 20), (110, 20)] {
        for then in ["nothing", "reopen", "a key"] {
            let case = format!("{rows} rows on, {most} in an answer, {then}");
            let mut d = keyed(3000, 1000);
            d.server.network.fails_gone = true;
            d.server.network.most = most;
            d.server.delete(d.now, 850..1200);
            d.wait(1.0);
            d.step(f64::from(rows));
            match then {
                "reopen" => d.store.reopen(),
                "a key" => d.store.scroll_to_key(1190),
                _ => {}
            }
            let before = d.requests();
            d.wait(120.0);
            let gone = |key: &Key| (850..1200).contains(key);
            let log = &d.server.log[before..];
            for two in log.windows(2) {
                let failed = matches!(&two[0].1.anchor, RowAnchor::Key { key, .. } if gone(key));
                let pause = two[1].0 - two[0].0;
                assert!(
                    !failed || pause >= 1.0,
                    "{case}: next request after {pause} s"
                );
            }
            assert!(log.len() <= 30, "{case}: {} requests", log.len());
            d.server.network.fails_gone = false;
            d.rest();
            d.check_drawn();
            let error = (then == "a key").then_some("the key was not found");
            assert_eq!((d.blank(), d.store.error()), (None, error), "{case}");
        }
    }
}

#[test]
fn rule8_a_request_above_old_rows_is_not_sent_again_and_again() {
    // Ten rows a second come at the top, the server sends 50 rows at most, and
    // the user has gone 40 rows up. An answer by index for rows above the view
    // is not taken once the list has changed. So the first row is found by its
    // key before the next one, every 250 ms at most, and each of these lets
    // one such answer go to waste at most.
    for (delay, rate, most) in [(0.1, 10.0, 121), (0.1, 5.0, 241), (0.05, 30.0, 241)] {
        let mut d = Driver::new(Store::new().anchor_by_key(true), Server::new(3000));
        d.server.network.most = 50;
        d.server.network.delay = delay..delay;
        d.rest();
        d.store.scroll_to_index(1000);
        d.rest();
        let mut due = 0.0;
        let mut frame = |d: &mut Driver, rows: f64| {
            due += rate * FRAME;
            while due >= 1.0 {
                d.server.insert(d.now, 0, 1);
                due -= 1.0;
            }
            d.step(rows);
        };
        for at in 0..240 {
            let up = (120..180).contains(&at);
            frame(&mut d, if up { -40.0 / 60.0 } else { 0.0 });
        }
        let (before, row) = (d.requests(), d.first().expect("a row"));
        for _ in 0..1800 {
            frame(&mut d, 0.0);
            assert!(d.shows_at(row), "{row:?} left its place, top {}", d.top);
        }
        let requests = d.requests() - before;
        assert!(requests <= most, "{delay} s, {rate} a second: {requests}");
    }
}

#[test]
fn rule8_an_answer_from_above_does_not_take_the_place_after_a_change() {
    // The user has gone up past the held rows, and the blank rows are asked for
    // by index. A row comes at the top before the answer does: its rows are
    // one further up than the store takes them to be.
    for most in [usize::MAX, 50, 5] {
        let mut d = keyed(3000, 1000);
        d.server.network.most = most;
        d.server.network.delay = 0.2..0.2;
        let first = d.held()[0];
        d.step((first - 3) as f64 - d.top);
        let row = (first as Key, 3.0);
        assert!(d.blank().is_some() && d.shows_at(row));
        assert!(matches!(d.last_request().anchor, RowAnchor::Index(_)));
        d.server.insert(d.now, 0, 1);
        rest_at_with_blanks(&mut d, row);
    }
}

/// As `rest_at`, but rows may be blank on the way.
fn rest_at_with_blanks(d: &mut Driver, row: (Key, f64)) {
    for _ in 0..180 {
        d.step(0.0);
        assert!(d.shows_at(row), "{row:?} left its place, top {}", d.top);
    }
    d.rest();
    assert!(d.shows_at(row));
    d.check_drawn();
}

#[test]
fn rule8_blank_rows_above_come_while_the_list_changes() {
    // The user has gone up past the held rows. No answer by index is taken for
    // the blank rows while the first held row may have moved, and with ten new
    // rows a second it always may: they come with that row, by its key.
    for (most, up) in [(20, 18), (50, 10), (5, 3)] {
        let mut d = keyed(3000, 1000);
        d.server.network.most = most;
        d.server.network.delay = 0.2..0.2;
        let frame = |d: &mut Driver, at: usize, rows: f64| {
            if at.is_multiple_of(6) {
                d.server.insert(d.now, 0, 1);
            }
            d.step(rows);
        };
        for at in 0..120 {
            frame(&mut d, at, 0.0);
        }
        let first = d.held()[0];
        let rows = (first - up) as f64 - d.top;
        frame(&mut d, 120, rows);
        let row = (
            d.store.get(first).map(|row| *row.0).expect("held"),
            up as f64,
        );
        assert!(d.blank().is_some() && d.shows_at(row));
        for at in 121..1920 {
            frame(&mut d, at, 0.0);
            assert!(d.shows_at(row), "{most} rows: {row:?} left its place");
            assert!(
                at < 180 || d.blank().is_none(),
                "{most} rows: blank at {at}"
            );
        }
    }
}

#[test]
fn rule8_rows_above_come_while_the_reader_scrolls_up() {
    // The server sends 50 rows at most and takes 0.2 s, a row comes at the
    // list's top every 2 s, and the reader goes up by half a screen or a
    // whole one a second. The edge of the held rows is on the screen then, and
    // the request by key brings rows beyond those laid out above it: else the
    // reader is past them when they come, for as long as the scroll lasts.
    for speed in [10.0, 20.0] {
        for phase in 0..8 {
            let mut d = Driver::new(Store::new().anchor_by_key(true), Server::new(3000));
            d.server.network.most = 50;
            d.server.network.delay = 0.2..0.2;
            d.rest();
            d.store.scroll_to_index(1500);
            d.rest();
            let mut due = f64::from(phase) / 8.0;
            let (mut run, mut longest) = (0, 0);
            for _ in 0..600 {
                due += 0.5 * FRAME;
                if due >= 1.0 {
                    d.server.insert(d.now, 0, 1);
                    due -= 1.0;
                }
                let before = d.requests();
                d.step(-speed * FRAME);
                if d.requests() > before {
                    // The row itself is in an answer cut short. Now and then
                    // a request does not heed the limit: a page and a row.
                    let request = d.last_request();
                    let by_key = matches!(request.anchor, RowAnchor::Key { .. });
                    let whole = request.before == 101;
                    assert!(!by_key || whole || request.before < 50, "{request:?}");
                }
                run = if d.blank().is_some() { run + 1 } else { 0 };
                longest = longest.max(run);
            }
            assert!(
                longest <= 30,
                "{speed} rows a second, phase {phase}: blank for {longest} frames"
            );
            d.rest();
            d.check_drawn();
        }
    }
}

#[test]
fn rule8_a_short_failure_does_not_lose_the_place() {
    // As above, but the server has the rows further down, and is away for some
    // seconds.
    // One row more than `up` is blank and laid out above the held ones: with a
    // limit of so many or fewer an answer for them ends above the held ones.
    for (most, up) in [(usize::MAX, 10), (15, 10), (11, 10), (5, 10), (5, 4)] {
        for reopen in [false, true] {
            let mut d = keyed(3000, 0);
            d.server.network.most = most;
            d.store.scroll_to_index(1000);
            d.rest();
            let first = d.held()[0];
            d.server.network.fails_each = 1;
            d.server.insert(d.now, 0, 500);
            if reopen {
                // Before the store hears of the new rows.
                d.store.reopen();
            }
            d.step(0.0);
            d.step((first - up) as f64 - d.top);
            let row = (first as Key, up as f64);
            assert!(d.blank().is_some() && d.shows_at(row));
            for seconds in [0.3, 0.5, 2.0, 5.0, 11.0, 20.0, 40.0] {
                let mut d = d.clone();
                d.wait(seconds);
                d.server.network.fails_each = 0;
                d.rest();
                let case = format!("{most} rows, {up} up, reopen {reopen}, away for {seconds} s");
                assert!(d.shows_at(row), "{case}, top {}", d.top);
                d.check_drawn();
            }
        }
    }
}

#[test]
fn rule9_no_blank_rows_at_the_top_with_a_server_limit() {
    for (most, delay, frames) in [(20, 0.4, 6), (20, 0.3, 12), (30, 0.6, 6), (50, 0.6, 2)] {
        for mut d in [at(3000, 0), keyed(3000, 0)] {
            d.server.network.most = most;
            d.server.network.delay = delay..delay;
            d.wait(5.0);
            let before = d.requests();
            for frame in 0..1800 {
                if frame % frames == 0 {
                    d.server.insert(d.now, 0, 1);
                }
                d.step(0.0);
                assert_eq!(d.blank(), None, "{most} rows, {delay} s, frame {frame}");
            }
            for (_, request) in &d.server.log[before..] {
                let top = asked(request).start == 0;
                assert!(!top || matches!(request.anchor, RowAnchor::Index(0)));
            }
        }
    }
}

#[test]
fn rule9_reopen_in_a_glide_reads_from_the_top() {
    let mut d = at(3000, 0);
    d.server.insert(d.now, 0, 15);
    while d.glide.is_none() || d.top > 5.0 {
        d.step(0.0);
    }
    assert!(d.top > 1.0);
    d.store.reopen();
    d.step(0.0);
    assert!(matches!(d.last_request().anchor, RowAnchor::Index(0)));
    d.rest();
    d.check_drawn();
}

/// Lets a glide end; its places. It may take half a second from its start.
fn glide(d: &mut Driver) -> Vec<f64> {
    let mut places = Vec::new();
    for _ in 0..60 {
        d.step(0.0);
        d.check_no_blank();
        if d.glide.is_some() {
            assert_eq!(d.store.new_above(), 0);
            places.push(d.top);
        }
    }
    assert!((25..=31).contains(&places.len()), "{} frames", places.len());
    assert_eq!((d.top, d.store.new_above()), (0.0, 0));
    d.rest();
    d.check_drawn();
    places
}

#[test]
fn rule9_new_rows_at_the_top() {
    // Beyond one answer the way is a screen too.
    for (new, way) in [(5, 5.0), (60, 20.0), (500, 20.0)] {
        for mut d in [at(1000, 0), keyed(1000, 0)] {
            d.server.insert(d.now, 0, new);
            let places = glide(&mut d);
            assert_eq!(places[0], way, "{new} new rows");
            assert!(places.windows(2).all(|two| two[1] < two[0]));
        }
    }
    // Rows that arrive meanwhile join in, and it does not take longer.
    let mut d = keyed(1000, 0);
    d.server.insert(d.now, 0, 5);
    d.wait(0.12);
    d.server.insert(d.now, 0, 3);
    let joined = glide(&mut d);
    assert!(joined.windows(2).any(|two| two[1] > two[0]));

    // None is new above the view while it follows the top, whatever the clock's
    // rounding says about the end of a glide.
    let mut d = keyed(1000, 0);
    for frame in 0..3600 {
        d.server.insert(d.now, 0, 1 + u32::from(frame % 3 > 0));
        d.step(0.0);
        assert_eq!(d.store.new_above(), 0, "frame {frame}, top {}", d.top);
    }

    // A list shorter than the screen has no way to glide.
    let mut d = at(5, 0);
    d.server.insert(d.now, 0, 2);
    d.rest();
    d.check_drawn();
    assert_eq!((d.top, d.store.new_above()), (0.0, 0));
}

#[test]
fn rule9_new_above_counts_away_from_the_top() {
    for mut d in [at(1000, 300), keyed(1000, 300)] {
        let row = d.first().expect("a row");
        d.server.insert(d.now, 0, 5);
        rest_at(&mut d, row);
        assert_eq!(d.store.new_above(), 5);
        d.server.insert(d.now, 1005, 50);
        d.server.insert(d.now, 0, 3);
        rest_at(&mut d, row);
        assert_eq!(d.store.new_above(), 8);
        // Rows deleted above count against them.
        d.server.delete(d.now, 100..103);
        rest_at(&mut d, row);
        assert_eq!(d.store.new_above(), 5);
        d.server.insert(d.now, 0, 3);
        rest_at(&mut d, row);
        while d.top > 6.0 {
            d.step(-0.5);
        }
        assert_eq!(d.store.new_above(), 6);
        // Those seen are not counted again.
        d.scroll(1.0, 1.0);
        assert_eq!(d.store.new_above(), 6);
        d.store.scroll_to_first();
        d.rest();
        assert_eq!(d.store.new_above(), 0);
    }
    // With index anchors, and the rows out of reach, the growth of the list.
    let mut d = at(1000, 600);
    d.server.insert(d.now, 0, 500);
    d.rest();
    assert_eq!((d.top, d.store.new_above()), (600.0, 500));
}

#[test]
fn rule9_focus_and_user_hold_the_view() {
    // More than a screen: the rows stay, none is dropped for a glide.
    let mut d = keyed(1000, 0);
    d.focus = Some(4);
    d.show(0.0);
    d.server.insert(d.now, 0, 500);
    rest_at(&mut d, (0, 0.0));
    assert_eq!((d.top, d.store.new_above()), (500.0, 500));
    for mut d in [at(1000, 0), keyed(1000, 0)] {
        d.focus = Some(4);
        d.show(0.0);
        d.server.insert(d.now, 0, 5);
        rest_at(&mut d, (0, 0.0));
        assert_eq!((d.top, d.store.new_above()), (5.0, 5));

        d.focus = None;
        d.store.scroll_to_first();
        d.rest();
        d.server.insert(d.now, 0, 10);
        while d.glide.is_none() {
            d.step(0.0);
        }
        d.scroll(0.05, 0.1);
        let row = d.first().expect("a row");
        assert_eq!(d.store.new_above(), d.top.floor() as u64);
        // What comes now does not glide.
        d.server.insert(d.now, 0, 2);
        rest_at(&mut d, row);
    }
}

#[test]
fn rule10_reopen_keeps_reset_drops() {
    for mut d in [at(1000, 300), keyed(1000, 300)] {
        let row = d.first().expect("a row");
        // While the connection was gone.
        d.server.insert_untold(0, 60);
        d.store.reopen();
        d.step(0.0);
        assert_eq!(d.last_request().kind, RequestKind::Open);
        rest_at(&mut d, row);
        assert_eq!(d.top, 360.0);

        d.store.reset();
        assert_eq!((d.store.count(), d.store.get(360)), (None, None));
        d.rest();
        assert_eq!((d.top, d.store.new_above()), (0.0, 0));
        assert_eq!(d.last_request().kind, RequestKind::Open);
        d.check_drawn();
    }
    // At the top the new rows glide in.
    let mut d = keyed(1000, 0);
    d.server.insert_untold(0, 5);
    d.store.reopen();
    assert_eq!(glide(&mut d)[0], 5.0);
}

#[test]
fn scroll_to_first_last_index_key() {
    let mut d = keyed(1000, 300);
    d.server.insert(d.now, 0, 5);
    d.rest();
    d.store.scroll_to_last();
    d.rest();
    assert_eq!(d.top, 985.0);
    d.store.scroll_to_key(20);
    d.rest();
    assert_eq!((d.top, d.first()), (25.0, Some((20, 0.0))));
    d.store.scroll_to_index(500);
    d.server.insert(d.now, 0, 5);
    d.rest();
    d.check_drawn();
    // A key that is held, at a place that is out of date.
    let row = d.first().expect("a row");
    d.server.insert(d.now, 0, 5);
    while d.server.next_message().is_some() {
        d.step(0.0);
    }
    d.store.scroll_to_key(row.0 + 10);
    d.rest();
    assert_eq!(d.first(), Some((row.0 + 10, 0.0)));
    // The top, although new rows come meanwhile.
    d.store.scroll_to_first();
    d.server.insert(d.now, 0, 5);
    d.rest();
    assert_eq!(d.top, 0.0);
    d.check_drawn();
}

#[test]
fn scroll_to_key_goes_up_while_the_held_rows_are_old() {
    // Right after `reopen`, or after a change: the answer begins above the
    // rows on the screen, and it is for the app's row, not for them.
    for then in ["reopen", "a change"] {
        for most in [usize::MAX, 50] {
            let mut d = keyed(3000, 1000);
            d.server.network.most = most;
            let before = d.requests();
            if then == "reopen" {
                d.store.reopen();
            } else {
                // The store hears of it while the request is under way.
                d.server.insert(d.now, 0, 5);
                d.wait(0.045);
            }
            d.store.scroll_to_key(100);
            for _ in 0..600 {
                if d.first() == Some((100, 0.0)) {
                    break;
                }
                d.step(0.0);
            }
            assert_eq!(d.first(), Some((100, 0.0)), "{then}, {most} rows");
            assert_eq!(d.requests() - before, 2, "{then}, {most} rows");
            d.rest();
            d.check_drawn();
        }
    }
}

#[test]
fn scroll_to_arrives_after_rows_went_at_the_end() {
    // The view is at the list's end or near it, and rows of it are deleted.
    // The app sends the view elsewhere before the store hears of that, or
    // before it has read the rows again: the old rows are still laid out, at
    // places that are out of date, and the view is to rest at its goal, not
    // where one of them went.
    for goal in ["key", "index", "last"] {
        for (start, reopen, early, most, back) in cases() {
            let mut d = keyed(3000, start);
            d.server.network.most = most;
            d.server.network.delay = 0.1..0.1;
            let at = start as usize;
            d.server.delete(d.now, at - 3..at + 18);
            if reopen {
                d.store.reopen();
            }
            if !early {
                d.wait(0.12);
            }
            let to = start as Key - back;
            match goal {
                "key" => d.store.scroll_to_key(to),
                "index" => d.store.scroll_to_index(u64::from(to)),
                _ => d.store.scroll_to_last(),
            }
            d.rest();
            let case = format!(
                "to {goal}, from {start}, reopen {reopen}, early {early}, {most} rows, {back} back"
            );
            let end = d.server.rows.len() as f64 - 20.0;
            let top = match goal {
                "key" => d.server.rows.iter().position(|row| row.0 == to),
                "index" => Some(to as usize),
                _ => None,
            };
            let top = top.map_or(end, |top| (top as f64).min(end));
            assert_eq!((d.top, d.store.error()), (top, None), "{case}");
            d.check_drawn();
        }
    }
}

#[test]
fn scroll_to_key_in_the_last_screen() {
    // The goal is below the view and cannot stand at its top. The rows above
    // it are rows held from before, at places that are out of date.
    let most = [usize::MAX, 50];
    let early = [true, false];
    for (gone, from) in [(1, 2865), (30, 2850)] {
        for (most, early) in most.into_iter().flat_map(|m| early.map(|e| (m, e))) {
            for to in 2980..3000 {
                let mut d = keyed(3000, from);
                d.server.network.most = most;
                d.server.network.delay = 0.1..0.1;
                d.server.delete(d.now, 10..10 + gone);
                if !early {
                    d.wait(0.12);
                }
                d.store.scroll_to_key(to);
                d.rest();
                let case = format!("to {to}, {gone} gone, {most} rows, early {early}");
                let end = 3000.0 - gone as f64 - 20.0;
                assert_eq!((d.top, d.store.error()), (end, None), "{case}");
                d.check_drawn();
            }
        }
    }
}

#[test]
fn scroll_to_key_keeps_the_row_with_the_focus() {
    let mut d = keyed(3000, 2850);
    d.focus_on(Some(2860));
    d.server.delete(d.now, 10..40);
    d.store.scroll_to_key(2984);
    while d.top < 2900.0 {
        d.step(0.0);
        assert_eq!(d.store.update(&2860, |row| row.0), Some(2860));
    }
    d.rest();
    assert_eq!(d.store.update(&2860, |row| row.0), Some(2860));
    assert_eq!(d.top, 2950.0);
    d.check_drawn();
}

#[test]
fn scroll_to_key_when_as_many_rows_came_as_went() {
    // The count is the same, and the news comes after the answer: nothing
    // tells the store that the rows held above the goal have moved.
    for swapped in [1, 5, 30] {
        for to in 2986..3000 {
            let mut d = keyed(3000, 2865);
            assert!(d.store.get(to.into()).is_none(), "{to} is held");
            d.server.network.delay = 0.1..0.1;
            let news = d.now + 0.2;
            d.server.delete(news, 10..10 + swapped);
            d.server.insert(news, 3000 - swapped, swapped as u32);
            d.store.scroll_to_key(to);
            d.rest();
            let top = (f64::from(to) - swapped as f64).min(2980.0);
            let case = format!("to {to}, {swapped} swapped");
            assert_eq!((d.top, d.store.error()), (top, None), "{case}");
            d.check_drawn();
        }
    }
}

/// Where the view starts, whether the list is opened again, whether the app
/// is faster than the news of the change, the most rows in an answer, and
/// how far up the goal is.
fn cases() -> impl Iterator<Item = (u64, bool, bool, usize, Key)> {
    let most = [usize::MAX, 100, 50];
    let back = [5, 15, 25, 60, 130, 700];
    let flags = [(false, false), (false, true), (true, false), (true, true)];
    [2980, 2900, 1000].into_iter().flat_map(move |start| {
        flags.into_iter().flat_map(move |(reopen, early)| {
            most.into_iter().flat_map(move |most| {
                back.into_iter()
                    .map(move |back| (start, reopen, early, most, back))
            })
        })
    })
}

#[test]
fn scroll_to_key_not_found() {
    let mut d = keyed(1000, 300);
    let row = d.first().expect("a row");
    d.server.insert(d.now, 0, 5);
    d.store.scroll_to_key(77_777);
    d.rest();
    assert!(d.shows_at(row));
    d.check_drawn();
    assert_eq!(d.store.error(), Some("the key was not found"));
}

#[test]
fn update_by_key() {
    let mut d = keyed(1000, 300);
    d.server.insert(d.now, 0, 5);
    d.rest();
    assert_eq!(d.store.update(&310, |row| row.1 = 9), Some(()));
    assert_eq!(d.store.get(315), Some((&310, &(310, 9))));
    assert_eq!(d.store.update(&900, |row| row.1 = 9), None);
}

#[test]
fn focused_row_deleted_while_far_down() {
    for mut d in [at(1000, 10), keyed(1000, 10)] {
        d.focus = Some(15);
        d.show(0.0);
        d.store.scroll_to_index(700);
        d.rest();
        let row = d.first().expect("a row");
        d.server.delete(d.now, 15..16);
        rest_at(&mut d, row);
        // The row keeps its contents as long as it has the focus.
        assert_eq!(d.store.update(&15, |row| row.0), Some(15));
        assert!(d
            .held()
            .iter()
            .any(|&i| d.store.get(i).expect("held").0 == &15));
        d.server.delete(d.now, 5..90);
        rest_at(&mut d, row);
        assert_eq!(d.store.update(&15, |row| row.0), Some(15));
        // Where it was are others by now.
        d.store.scroll_to_first();
        d.rest();
        d.check_drawn();
        d.focus = None;
        d.show(0.0);
        assert_eq!(d.store.update(&15, |row| row.0), None);
    }
}
