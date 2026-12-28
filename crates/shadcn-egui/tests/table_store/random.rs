//! A server that inserts, deletes, edits, delays, cuts, loses and fails, and a
//! user who scrolls and jumps: no row in view leaves its place, and at rest
//! the screen is right.

use crate::server::{Driver, Key, Rng, Server, Store, FRAME};
use shadcn_egui::components::table::RowAnchor;
use std::collections::BTreeMap;

/// The simulated seconds with changes, and those until all is at rest.
const BUSY: f64 = 20.0;
const REST: f64 = 120.0;

struct Game {
    d: Driver,
    rng: Rng,
    by_key: bool,
    /// From when on a row in view at the list's top has been blank, without a
    /// failure or a lost answer that explains it.
    blank_since: Option<f64>,
    tally: Tally,
}

/// The frames, by what became of the first row in view.
type Tally = BTreeMap<&'static str, usize>;

/// The held rows in view, with their places from the upper edge on.
struct Seen {
    top: f64,
    glide: bool,
    /// The focused one may be held on its own among blank rows, at an index
    /// out of date.
    loose: bool,
    rows: Vec<(Key, f64)>,
}

impl Game {
    fn new(seed: u64, by_key: bool) -> Self {
        let mut rng = Rng::new(seed);
        let mut server = Server::new(300 + rng.below(3000) as u32);
        server.rng = Rng::new(seed + 1_000_000);
        let network = &mut server.network;
        network.delay = [0.05..0.05, 0.01..0.3, 0.01..1.0][rng.below(3) as usize].clone();
        network.most = [20, 50, usize::MAX, usize::MAX][rng.below(4) as usize];
        network.drops = [0.0, 0.02][rng.below(2) as usize];
        network.fails = [0.0, 0.05][rng.below(2) as usize];
        // Not drawn, so that the other seeds stay as they are.
        network.fails_gone = by_key && seed.is_multiple_of(4);
        server.knows_place = rng.chance(0.5);
        Self {
            d: Driver::new(Store::new().anchor_by_key(by_key), server),
            rng,
            by_key,
            blank_since: None,
            tally: Tally::new(),
        }
    }

    /// The held rows in view.
    fn seen(&self) -> Seen {
        let d = &self.d;
        let held = |i: u64| d.store.get(i).map(|row| *row.0);
        let blank = |i: u64| Some(i) < d.store.count() && held(i).is_none();
        let edge = |i: u64| blank(i + 1) || i.checked_sub(1).is_some_and(blank);
        let end = (d.top + f64::from(d.screen)).ceil() as u64;
        let rows = (d.top.floor() as u64..end).filter_map(|i| Some((i, held(i)?)));
        Seen {
            top: d.top,
            glide: d.glide.is_some(),
            loose: (rows.clone()).any(|(i, key)| Some(key) == d.focus && edge(i)),
            rows: rows.map(|(i, key)| (key, i as f64 - d.top)).collect(),
        }
    }

    /// The user scrolled by `rows`: whether the row that was at `place` went
    /// along. Else what stopped it, if that is an end of the list.
    fn stays(&self, (key, place): (Key, f64), rows: f64) -> Option<&'static str> {
        let d = &self.d;
        if d.shows_at((key, place - rows)) {
            return Some("kept");
        }
        let end = (d.store.count()? as f64 - f64::from(d.screen)).max(0.0);
        let at_start = d.top < 1.0 + rows.max(0.0);
        let at_end = d.top - rows.min(0.0) > end - 1e-3;
        // How far down the row is from where it was to be.
        let mut off = (d.drawn())
            .filter(|&i| d.store.get(i).is_some_and(|row| *row.0 == key))
            .map(|i| i as f64 - d.top - (place - rows));
        let user = |off: f64| off.abs() <= rows.abs() + 1e-3;
        if (at_start || at_end) && off.clone().any(user) {
            return Some("the user is at an end");
        }
        // The list is too short below or above it.
        off.any(|off| at_end && off > 0.0 || at_start && off < 0.0)
            .then_some("moved by an end")
    }

    /// What became of the first row in view, in a frame in which the user
    /// scrolled by `rows`. Panics where it is not one of the ways that the
    /// design knows.
    fn place(&self, before: &Seen, rows: f64) -> &'static str {
        let d = &self.d;
        if d.moved {
            return "jump, reset or glide";
        }
        // Not one in part at the lower edge: the list's end can cut it off.
        let whole = |&(_, place): &(Key, f64)| place + 1.0 <= f64::from(d.screen);
        let mut rows_before = &before.rows[..before.rows.partition_point(whole)];
        if let [(key, place), rest @ ..] = rows_before {
            if before.loose && d.focus == Some(*key) && self.stays((*key, *place), rows).is_none() {
                rows_before = rest;
            }
        }
        let Some(first) = rows_before.first() else {
            return if before.loose {
                "focus, out of date"
            } else {
                "blank"
            };
        };
        // Rule 8: where rows are gone, the next one takes over. One that the
        // store still shows is not gone for it.
        let there = |key: Key| {
            let mut drawn = d.drawn().filter_map(|i| d.store.get(i));
            d.server.rows.iter().any(|row| row.0 == key) || drawn.any(|row| *row.0 == key)
        };
        let Some(&row) = rows_before.iter().find(|row| there(row.0)) else {
            return "all gone";
        };
        let gone = row.0 != first.0;
        if let Some(what) = self.stays(row, rows) {
            return if gone { "gone, next one kept" } else { what };
        }
        // Rule 9: more rows came at the top than an answer has or the store
        // holds, and the user or the focus stops the glide.
        let answered = |key: Key| d.answered.iter().any(|row| row.1 == key);
        if d.glides
            && (before.top == 0.0 || before.glide)
            && !(answered(row.0) && d.first().is_some())
        {
            return "new rows at the top";
        }
        // Rule 8: the answer does not have the row, or the row that is gone was
        // not in its reach either. By key this is right at the
        // list's top, where the request names index 0, and where the first row
        // is gone: the first one that is left can be out of the answer.
        let index = (before.top + first.1).round() as u64;
        let covered = d.answered.iter().any(|row| row.0 == index);
        let read = answered(row.0) && (!gone || covered);
        let next_kept = || {
            let next = before.rows.iter().find(|row| answered(row.0));
            next.is_some_and(|&row| self.stays(row, rows).is_some())
        };
        let by_index = !self.by_key || gone || before.top == 0.0 && d.focus.is_none();
        if by_index && !read {
            let end = (d.store.count().unwrap_or(0) as f64 - f64::from(d.screen)).max(0.0);
            let same = (before.top.min(end) + rows).clamp(0.0, end);
            // At the end the user and the list's length both move the view.
            let way = if before.top + rows.max(0.0) > end {
                rows.abs()
            } else {
                0.0
            };
            if (d.top - same).abs() <= way + 1e-3 {
                return "not in the answer, same index";
            }
            if next_kept() {
                return "not in the answer, next one kept";
            }
        }
        // Rule 8: the server failed for the key, then gave other rows at the
        // place, so the row counts as gone.
        if !read && d.server.failed_keys.contains(&row.0) && next_kept() {
            return "key failed, next one kept";
        }
        panic!(
            "{row:?} left its place at {} s, top {} after {}",
            d.now, d.top, before.top
        );
    }

    /// A frame at the driver's time, and what must hold after it.
    fn frame(&mut self, rows: f64) {
        let before = self.seen();
        self.d.show(rows);
        let what = self.place(&before, rows);
        *self.tally.entry(what).or_default() += 1;
        let d = &self.d;
        // Rule 1: a page on each side, the drawn rows, and the focused one.
        let drawn = d.drawn();
        let near = drawn.start.saturating_sub(100)..drawn.end + 100;
        let beyond = (near.start.saturating_sub(40)..near.start).chain(near.end..near.end + 40);
        let far = beyond
            .filter_map(|i| d.store.get(i))
            .filter(|row| Some(*row.0) != d.focus);
        assert_eq!(far.count(), 0, "rows held far from the screen");
        self.check_top();
    }

    /// Rule 9: a list that follows its top has no blank row in view for longer
    /// than it takes to read it: the request under way, the pauses after it and
    /// after a fast scroll, and the next request.
    fn check_top(&mut self) {
        let d = &self.d;
        // Or the app wants to go elsewhere.
        let goes = (d.server.log.last())
            .is_some_and(|(_, last)| matches!(last.anchor, RowAnchor::Key { index: None, .. }));
        let explained = goes || d.store.error().is_some() || d.server.last_is_lost();
        let at_top = d.focus.is_none() && (d.top == 0.0 || d.glide.is_some());
        let Some(row) = d.blank().filter(|_| at_top && !explained) else {
            self.blank_since = None;
            return;
        };
        let since = *self.blank_since.get_or_insert(d.now);
        let most = 2.0 * d.server.network.delay.end + 0.25 + 0.15 + 3.0 * FRAME;
        let (now, seconds) = (d.now, d.now - since);
        assert!(
            seconds <= most,
            "row {row} blank at the top for {seconds} s, at {now} s"
        );
    }

    /// Lets time pass, with frames only where there is something to do.
    fn wait(&mut self, until: f64) {
        while self.d.now < until {
            let next = [self.d.server.next_message(), self.d.wake];
            let next = next.into_iter().flatten().fold(until, f64::min);
            self.d.now = self.d.now.max(next);
            self.frame(0.0);
        }
    }

    fn change(&mut self) {
        let Self { d, rng, .. } = self;
        let rows = d.server.rows.len() as u64;
        let n = match rng.below(12) {
            0 if self.by_key => 1 + rng.below(3000),
            0..3 => 1 + rng.below(90),
            _ => 1 + rng.below(4),
        };
        // At the top, near the view, or anywhere.
        let at = match rng.below(4) {
            0 => 0,
            1 | 2 => (d.top as u64 + rng.below(60)).saturating_sub(20).min(rows),
            _ => rng.below(rows + 1),
        };
        let end = (at + n).min(rows);
        match rng.below(5) {
            0 | 1 => d.server.insert(d.now, at as usize, n as u32),
            2 | 3 if rows - (end - at) > 50 => d.server.delete(d.now, at as usize..end as usize),
            _ => d.server.edit(d.now, at.min(rows - 1) as usize),
        }
    }

    fn act(&mut self) {
        let what = self.rng.below(20);
        if what < 5 {
            // The app begins anew.
            self.blank_since = None;
        }
        match what {
            0 => {
                let index = self.rng.below(self.d.server.rows.len() as u64);
                self.d.store.scroll_to_index(index);
            }
            1 => self.d.store.scroll_to_first(),
            2 => self.d.store.scroll_to_last(),
            3 if self.by_key => {
                let rows = &self.d.server.rows;
                let key = rows[self.rng.below(rows.len() as u64) as usize].0;
                self.d.store.scroll_to_key(key);
            }
            4 => self.d.store.reopen(),
            5 | 6 => self.d.focus_on(self.d.first().map(|row| row.0)),
            7 | 8 => self.d.focus_on(None),
            9..13 => {
                let speed = self.rng.unit() * 4.0 - 2.0;
                let rows = speed * f64::from(self.d.screen) * FRAME;
                for _ in 0..self.rng.below(60) {
                    self.d.now += FRAME;
                    self.frame(rows);
                }
            }
            _ => self.change(),
        }
        let pause = [0.0, 0.05, 0.3, 1.5][self.rng.below(4) as usize];
        let until = self.d.now + self.rng.unit() * pause;
        self.wait(until);
    }

    fn play(&mut self) {
        while self.d.now < BUSY {
            self.act();
        }
        let (start, lost) = (self.d.now, self.d.server.lost);
        while let Some(next) = [self.d.server.next_message(), self.d.wake]
            .into_iter()
            .flatten()
            .min_by(f64::total_cmp)
        {
            // Each lost answer costs half a minute, also one asked for before.
            let lost = 31.0 * (self.d.server.lost - lost + 2) as f64;
            // The pauses for some keys that are gone, one after the other.
            let gone = if self.d.server.network.fails_gone {
                300.0
            } else {
                0.0
            };
            if next - start >= REST.max(lost).max(gone) {
                // Rows that are gone are asked for again and again where the
                // server fails for them.
                assert!(self.d.server.network.fails_gone, "no rest");
                assert_eq!(self.d.blank(), None, "blank at rest");
                *self.tally.entry("no rest, key gone").or_default() += 1;
                return;
            }
            self.d.now = self.d.now.max(next);
            self.frame(0.0);
        }
        self.d.check_drawn();
        // Only a jump to a key that was gone by then may have failed.
        let error = self.d.store.error();
        assert!(
            matches!(error, None | Some("the key was not found")),
            "{error:?}"
        );
    }
}

#[test]
fn random_server() {
    let seeds = std::env::var("TABLE_SEEDS").map_or(50, |n| n.parse().expect("a number"));
    let mut tallies = [Tally::new(), Tally::new()];
    for seed in 0..seeds {
        for by_key in [true, false] {
            // Shown when the test fails.
            println!("seed {seed}, by key: {by_key}");
            let mut game = Game::new(seed, by_key);
            game.play();
            for (what, n) in game.tally {
                *tallies[usize::from(by_key)].entry(what).or_default() += n;
            }
        }
    }
    println!("by index: {:?}\nby key: {:?}", tallies[0], tallies[1]);
    // Excuses that apply too often would make the check worth nothing.
    for tally in &tallies {
        let kept = tally["kept"] + tally["gone, next one kept"];
        assert!(2 * kept > tally.values().sum(), "{tally:?}");
    }
}
