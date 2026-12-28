//! Rules 7 to 10: what the server tells unasked, the place of the view, new
//! rows at the top, a new connection.

use crate::server::{Driver, Key, Server, Store};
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
    d.scroll(-1.5, 1.0);
    assert_eq!(d.store.count(), Some(990));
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
fn rule8_row_gone_next_one_takes_over() {
    for mut d in [at(1000, 300), keyed(1000, 300)] {
        d.server.delete(d.now, 295..303);
        rest_at(&mut d, (303, 3.0));
        assert_eq!(d.top, 292.0);
    }
    // The server cannot tell where the row was, and the others are far away.
    let mut d = keyed(1000, 300);
    d.server.knows_place = false;
    d.server.delete(d.now, 300..302);
    d.server.insert(d.now, 0, 10_000);
    rest_at(&mut d, (302, 2.0));
    // None of the rows is left: the table stays at its index.
    let top = d.top as usize;
    d.server.delete(d.now, top - 5..top + 40);
    d.rest();
    d.check_drawn();
    assert_eq!(d.store.error(), None);
    // One that gives a place is asked once.
    let mut d = keyed(1000, 300);
    d.server.delete(d.now, 260..340);
    let requests = d.requests();
    d.rest();
    assert_eq!((d.top, d.requests() - requests), (300.0, 1));
    d.check_drawn();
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
