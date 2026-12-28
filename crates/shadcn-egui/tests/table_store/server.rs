//! A server that holds a list, with the troubles of a network, and a driver
//! that plays the table in front of a store.

use shadcn_egui::components::table::{
    ListId, RemoteRows, RequestId, RequestKind, RowAnchor, RowChange, RowFailure, RowRequest,
    RowWindow, RowsFrame, RowsShown,
};
use std::ops::Range;

pub type Key = u32;
/// A row's contents: its key and how often it was edited.
pub type Row = (Key, u32);
pub type Store = RemoteRows<Row, Key>;

/// A xorshift generator.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    /// From 0 to below 1.
    pub fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn below(&mut self, end: u64) -> u64 {
        (self.unit() * end as f64) as u64
    }

    pub fn chance(&mut self, share: f64) -> bool {
        self.unit() < share
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    Answer(RequestId, RowWindow<Row, Key>),
    Failed(RequestId, RowFailure),
    Changed(ListId, RowChange<Row, Key>),
    Closed(ListId, String),
}

/// What goes wrong between the store and the server.
#[derive(Clone, Debug)]
pub struct Network {
    /// Seconds to a message's delivery. Messages overtake each other when it
    /// is a real range.
    pub delay: Range<f64>,
    /// The most rows in an answer.
    pub most: usize,
    /// The share of the answers that get lost.
    pub drops: f64,
    /// The share of the requests that fail with `Retry`.
    pub fails: f64,
    /// Each request with this number fails with `Retry`; 0 for none.
    pub fails_each: usize,
    /// Requests for a key that is gone fail with `Retry`, for good.
    pub fails_gone: bool,
}

#[derive(Clone)]
pub struct Server {
    /// Rows that the count has and no answer.
    pub phantoms: usize,
    /// For a key that is gone it takes the index in the request, else it
    /// answers that it can tell no place.
    pub knows_place: bool,
    pub rows: Vec<(Key, Row)>,
    pub network: Network,
    pub rng: Rng,
    /// All requests, with the time.
    pub log: Vec<(f64, RowRequest<Key>)>,
    /// The list opened last.
    list: Option<ListId>,
    queue: Vec<(f64, Message)>,
    /// When the last change arrives: the next one does not overtake it.
    last_change: f64,
    /// The answers lost so far.
    pub lost: usize,
    /// The keys that a request failed for.
    pub failed_keys: Vec<Key>,
    /// The number of the last request whose answer got lost.
    last_lost: Option<usize>,
    next_key: Key,
}

impl Server {
    pub fn new(rows: u32) -> Self {
        Self {
            phantoms: 0,
            knows_place: true,
            rows: (0..rows).map(|key| (key, (key, 0))).collect(),
            network: Network {
                delay: 0.05..0.05,
                most: usize::MAX,
                drops: 0.0,
                fails: 0.0,
                fails_each: 0,
                fails_gone: false,
            },
            rng: Rng::new(1),
            log: Vec::new(),
            list: None,
            queue: Vec::new(),
            last_change: 0.0,
            lost: 0,
            failed_keys: Vec::new(),
            last_lost: None,
            next_key: rows,
        }
    }

    pub fn push(&mut self, now: f64, message: Message) {
        let Range { start, end } = self.network.delay;
        let mut at = now + start + self.rng.unit() * (end - start);
        if matches!(message, Message::Changed(..)) {
            at = at.max(self.last_change);
            self.last_change = at;
        }
        self.queue.push((at, message));
    }

    pub fn ask(&mut self, now: f64, request: RowRequest<Key>) {
        self.log.push((now, request.clone()));
        if request.kind == RequestKind::Open {
            self.list = Some(request.list);
        }
        if self.rng.chance(self.network.drops) {
            self.lost += 1;
            self.last_lost = Some(self.log.len());
            return;
        }
        let gone = matches!(&request.anchor, RowAnchor::Key { key, .. }
            if self.network.fails_gone && !self.rows.iter().any(|row| row.0 == *key));
        let message = if self.rng.chance(self.network.fails)
            || gone
            || (self.network.fails_each > 0
                && self.log.len().is_multiple_of(self.network.fails_each))
        {
            if let RowAnchor::Key { key, .. } = &request.anchor {
                self.failed_keys.push(*key);
            }
            Message::Failed(request.id, RowFailure::Retry("server down".into()))
        } else {
            Message::Answer(request.id, self.window(&request))
        };
        self.push(now, message);
    }

    /// Whether the answer to the last request got lost.
    pub fn last_is_lost(&self) -> bool {
        self.last_lost == Some(self.log.len())
    }

    /// The rows a request asks for, cut at the end.
    pub fn window(&self, request: &RowRequest<Key>) -> RowWindow<Row, Key> {
        let count = self.rows.len();
        let (anchor, at) = match &request.anchor {
            RowAnchor::Index(index) => (None, Some(*index)),
            RowAnchor::Key { key, index } => {
                let found = self.rows.iter().position(|row| row.0 == *key);
                let place = index.filter(|_| self.knows_place);
                let at = found.map(|at| at as u64).or(place);
                (at, at)
            }
        };
        let rows = at.map_or(0..0, |at| {
            let at = at as usize;
            let end = at.saturating_add(request.after).saturating_add(1);
            let start = at.saturating_sub(request.before).min(count);
            start..end.min(count).min(start.saturating_add(self.network.most))
        });
        RowWindow {
            count: (count + self.phantoms) as u64,
            first: rows.start as u64,
            anchor,
            rows: self.rows[rows].to_vec(),
        }
    }

    /// The messages that have arrived, the earliest first.
    pub fn receive(&mut self, now: f64) -> Vec<Message> {
        self.queue.sort_by(|a, b| a.0.total_cmp(&b.0));
        let due = self.queue.partition_point(|(at, _)| *at <= now);
        self.queue
            .drain(..due)
            .map(|(_, message)| message)
            .collect()
    }

    pub fn next_message(&self) -> Option<f64> {
        self.queue.iter().map(|(at, _)| *at).min_by(f64::total_cmp)
    }

    /// Puts `n` new rows at `at` and tells the open list.
    pub fn insert(&mut self, now: f64, at: usize, n: u32) {
        self.insert_untold(at, n);
        self.moved(now, at);
    }

    /// Puts `n` new rows at `at`, as a server that tells nobody.
    pub fn insert_untold(&mut self, at: usize, n: u32) {
        let new = self.next_key..self.next_key + n;
        self.next_key += n;
        self.rows.splice(at..at, new.map(|key| (key, (key, 0))));
    }

    /// Takes rows out and tells the open list.
    pub fn delete(&mut self, now: f64, rows: Range<usize>) {
        let at = rows.start;
        self.rows.drain(rows);
        self.moved(now, at);
    }

    fn moved(&mut self, now: f64, from: usize) {
        let change = RowChange {
            count: self.rows.len() as u64,
            stale_from: Some(from as u64),
            rows: Vec::new(),
        };
        self.tell(now, change);
    }

    /// Edits a row in place and sends it along.
    pub fn edit(&mut self, now: f64, at: usize) {
        self.rows[at].1 .1 += 1;
        let (key, row) = self.rows[at];
        let change = RowChange {
            count: self.rows.len() as u64,
            stale_from: None,
            rows: vec![(at as u64, key, row)],
        };
        self.tell(now, change);
    }

    fn tell(&mut self, now: f64, change: RowChange<Row, Key>) {
        if let Some(list) = self.list {
            self.push(now, Message::Changed(list, change));
        }
    }
}

pub const FRAME: f64 = 1.0 / 60.0;
/// The seconds a glide takes, as in the table.
const GLIDE: f64 = 0.5;
/// The most frames and requests of a driver: an endless loop fails the test.
const MOST_FRAMES: u32 = 100_000;
const MOST_REQUESTS: usize = 2_000;

/// The table in front of a store, with time and a user.
#[derive(Clone)]
pub struct Driver {
    pub store: Store,
    pub server: Server,
    pub now: f64,
    /// The place of the view, in rows.
    pub top: f64,
    pub screen: f32,
    pub focus: Option<Key>,
    /// What the last pass was told and what it showed.
    pub frame: Option<RowsFrame>,
    pub shown: Option<RowsShown<Key>>,
    /// The time of the pass the store asked for.
    pub wake: Option<f64>,
    /// The way of the table to the list's top: the rows at the start, and when.
    pub glide: Option<(f64, f64)>,
    /// The app, a glide or a reset moved the view in the last frame.
    pub moved: bool,
    /// The last frame was told that new rows glide, also when the user or the
    /// focus holds them.
    pub glides: bool,
    /// The rows of the answer that the last frame brought to the store.
    pub answered: Vec<(u64, Key)>,
    frames: u32,
}

impl Driver {
    pub fn new(store: Store, server: Server) -> Self {
        Self {
            store,
            server,
            now: 0.0,
            top: 0.0,
            screen: 20.0,
            focus: None,
            frame: None,
            shown: None,
            wake: None,
            glide: None,
            moved: false,
            glides: false,
            answered: Vec::new(),
            frames: 0,
        }
    }

    pub fn requests(&self) -> usize {
        self.server.log.len()
    }

    pub fn last_request(&self) -> &RowRequest<Key> {
        &self.server.log.last().expect("a request").1
    }

    /// One frame later, with the view moved by the user by `rows`.
    pub fn step(&mut self, rows: f64) {
        self.now += FRAME;
        self.show(rows);
    }

    /// A frame at `now`: the messages, one or two passes, the requests.
    pub fn show(&mut self, rows: f64) {
        self.frames += 1;
        self.moved = false;
        self.glides = false;
        self.answered.clear();
        assert!(self.frames < MOST_FRAMES, "too many frames");
        for message in self.server.receive(self.now) {
            self.deliver(message);
        }
        self.pass(rows);
        if self.frames.is_multiple_of(3) {
            // The first one was discarded.
            self.pass(0.0);
        }
        self.send();
    }

    fn send(&mut self) {
        for request in self.store.take_requests() {
            self.server.ask(self.now, request);
            let requests = self.requests();
            assert!(requests < MOST_REQUESTS, "too many requests");
        }
    }

    /// The user puts the focus in a row, or takes it away. The store hears of
    /// it at the end of that pass, before the next message comes.
    pub fn focus_on(&mut self, key: Option<Key>) {
        self.focus = key;
        self.pass(0.0);
        self.send();
    }

    pub fn deliver(&mut self, message: Message) {
        match message {
            Message::Answer(request, window) => {
                // Not one that comes too late.
                if (self.server.log.last()).is_some_and(|(_, last)| last.id == request) {
                    self.answered = (window.first..)
                        .zip(window.rows.iter().map(|row| row.0))
                        .collect();
                }
                self.store.answer(request, window);
            }
            Message::Failed(request, why) => self.store.fail(request, why),
            Message::Changed(list, change) => self.store.changed(list, change),
            Message::Closed(list, why) => self.store.closed(list, why),
        }
    }

    pub fn pass(&mut self, rows: f64) {
        let frame = self.store.begin_frame(self.now);
        let screen = f64::from(self.screen);
        // Before the first answer there is nothing to scroll.
        let end = frame.count.map_or(0.0, |n| (n as f64 - screen).max(0.0));
        self.top += frame.shift as f64;
        if let Some(row) = frame.scroll_to {
            self.top = row as f64;
        }
        self.glide(&frame, rows != 0.0, end);
        self.glides |= frame.glide_rows > 0;
        self.moved |= self.glide.is_some() || frame.scroll_to.is_some() || frame.reset;
        self.top = (self.top + rows).clamp(0.0, end);
        let first = self.top.floor();
        let below = (self.top + screen).ceil() as u64;
        let first_row = first as u64;
        let shown = RowsShown {
            first: first_row,
            offset: (self.top - first) as f32,
            drawn: first_row.saturating_sub(1)
                ..(below.saturating_add(1)).min(frame.count.unwrap_or(u64::MAX)),
            screen_rows: self.screen,
            user_input: rows != 0.0,
            focus: self.focus,
        };
        self.shown = Some(shown.clone());
        self.frame = Some(frame);
        self.wake = self.store.end_frame(self.now, shown).map(|s| self.now + s);
        if self.glide.is_some() {
            let next = self.now + FRAME;
            self.wake = Some(self.wake.map_or(next, |at| at.min(next)));
        }
    }

    /// Moves the view on its way to the list's top, as the table does.
    fn glide(&mut self, frame: &RowsFrame, user: bool, end: f64) {
        let screen = f64::from(self.screen);
        let left = |start: f64| (1.0 - (self.now - start) / GLIDE).max(0.0).powi(3);
        let at = self.top.min(end);
        if user || self.focus.is_some() || frame.scroll_to.is_some() {
            self.glide = None;
        } else if frame.glide_rows > 0 && at > 0.0 {
            self.glide = Some(match self.glide {
                None => (at.min(screen), self.now),
                Some((from, start)) if left(start) > 0.0 => {
                    let way = from * left(start) + frame.shift as f64;
                    (way.min(screen) / left(start), start)
                }
                ended => ended.expect("a glide"),
            });
        }
        if let Some((from, start)) = self.glide {
            self.top = at.min(from * left(start));
            self.moved = true;
            if left(start) == 0.0 {
                self.glide = None;
            }
        }
    }

    /// The key of the first row in view, and the rows from the upper edge of
    /// the view to it, 0 or below.
    pub fn first(&self) -> Option<(Key, f64)> {
        let first = self.top.floor();
        let (key, _) = self.store.get(first as u64)?;
        Some((*key, first - self.top))
    }

    /// Whether the row with this key shows `place` rows below the upper edge.
    pub fn shows_at(&self, (key, place): (Key, f64)) -> bool {
        let index = (self.top + place).round();
        let near = (self.top + place - index).abs() < 1e-3;
        near && index >= 0.0
            && self
                .store
                .get(index as u64)
                .is_some_and(|row| *row.0 == key)
    }

    /// Scrolls at `speed` screens per second for `seconds`.
    pub fn scroll(&mut self, speed: f64, seconds: f64) {
        let rows = speed * f64::from(self.screen) * FRAME;
        for _ in 0..(seconds / FRAME).round() as usize {
            self.step(rows);
        }
    }

    /// Lets time pass, with frames only where there is something to do.
    pub fn wait(&mut self, seconds: f64) {
        let end = self.now + seconds;
        loop {
            let message = self.server.next_message();
            let next = [message, self.wake].into_iter().flatten();
            let next = next.min_by(f64::total_cmp).unwrap_or(end);
            if next >= end {
                self.now = end;
                return self.show(0.0);
            }
            self.now = self.now.max(next);
            self.show(0.0);
        }
    }

    /// Lets time pass until nothing is under way or due.
    pub fn rest(&mut self) {
        let start = self.now;
        self.show(0.0);
        while let Some(at) = self
            .server
            .next_message()
            .into_iter()
            .chain(self.wake)
            .min_by(f64::total_cmp)
        {
            assert!(self.now - start < 300.0, "no rest in 300 seconds");
            self.now = self.now.max(at);
            self.show(0.0);
        }
        assert!(!self.store.is_loading(), "loading for ever");
    }

    /// The rows drawn now that are in the list.
    pub fn drawn(&self) -> Range<u64> {
        self.shown.as_ref().expect("a pass").drawn.clone()
    }

    /// The indices of the held rows, by a look at each of the list.
    pub fn held(&self) -> Vec<u64> {
        let count = self.store.count().unwrap_or(0);
        (0..count)
            .filter(|&i| self.store.get(i).is_some())
            .collect()
    }

    /// The first row in view without contents.
    pub fn blank(&self) -> Option<u64> {
        let end = (self.top + f64::from(self.screen)).ceil() as u64;
        let end = end.min(self.store.count().unwrap_or(end));
        (self.top as u64..end).find(|&row| self.store.get(row).is_none())
    }

    /// Checks that each drawn row has contents, if not the newest.
    pub fn check_no_blank(&self) {
        let blank = self.drawn().find(|&row| self.store.get(row).is_none());
        assert_eq!((blank, self.store.error()), (None, None));
    }

    /// Checks that the drawn rows are those of the server.
    pub fn check_drawn(&self) {
        assert_eq!(self.store.count(), Some(self.server.rows.len() as u64));
        for index in self.drawn() {
            let (key, row) = self.server.rows[index as usize];
            assert_eq!(self.store.get(index), Some((&key, &row)), "row {index}");
        }
    }
}
