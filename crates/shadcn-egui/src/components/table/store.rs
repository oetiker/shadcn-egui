//! [`RemoteRows`]: the rows of a table whose list lives on a server. It decides
//! what to ask for and holds the answers; the app carries the messages. It
//! knows no `Ui` and no clock: the table tells it the time and what it shows.
//!
//! # State
//!
//! What it holds is one contiguous range around the drawn rows ([`Held`]).
//! What it does next is its [`Turn`]: idle, one request under way, a pause
//! after a failure, or stopped. What it would ask for is never kept, but
//! derived from the range and the view ([`RemoteRows::need`]), so there is no
//! list of wishes that could go out of date.
//!
//! # Why no answer starts an endless loop of requests
//!
//! Requests without a pause between them, in a view that nobody moves, are a
//! [`Run`]. When it begins, the store counts the places worth holding that
//! have no row, as if the list had no end: each may cost one answer, and
//! [`EXCUSES`] more are allowed. Each answer takes one of them, whatever its
//! count, place and rows are, and nothing in an answer gives one back or
//! begins a new run. So the run ends after so many requests at the latest,
//! with a pause or because nothing is missing. A server that sends one row
//! at a time still fills the screen in one run.
//!
//! Most bad answers end it much sooner ([`RemoteRows::judge`]). One that brings
//! none of the rows asked for is a failure, but for the case below. One after which no more
//! rows are loaded than before needs an excuse.
//!
//! A new run begins when the user, the app or a change moves things, or
//! after a pause. The pauses after runs that did not settle grow until nothing
//! is missing, also when their answers bring rows. Those after requests that
//! failed are counted on their own, and an answer with a missing row ends
//! them.
//!
//! Rows that are there but may have changed are asked for every
//! [`AGAIN`] seconds at most, also while the user moves the view and so
//! begins new runs. Blank rows do not wait for that.
//!
//! One answer without rows is no failure at once: that for old rows on the
//! screen, where a single row may hold back the others
//! ([`RemoteRows::put_back`]). Each such answer halves the next request or
//! passes over one row, so they end after the rows on the screen, and they
//! are [`AGAIN`] seconds apart as well.

mod held;
mod messages;

use held::Held;
pub use messages::{
    ListId, RequestId, RequestKind, RowAnchor, RowChange, RowFailure, RowRequest, RowWindow,
};
use std::hash::Hash;
use std::ops::Range;

/// The rows loaded beyond the screen, on each side.
const PAGE: usize = 100;
/// Screens per second above which nothing is asked for.
const FAST: f64 = 2.0; // behaviour-ok: a speed
/// The seconds from the last fast movement to the next request.
const QUIET: f64 = 0.15; // behaviour-ok: a time
/// The least seconds between two requests for rows that are there, but may
/// have changed.
const AGAIN: f64 = 0.25; // behaviour-ok: a time
/// The longest a movement took, in seconds: after a rest the last frame is
/// long ago, the movement is not.
const STEP: f64 = 0.1; // behaviour-ok: a time
/// The seconds after which a request without an answer has failed.
const TIMEOUT: f64 = 30.0; // behaviour-ok: a time
/// The longest pause after a failure, in seconds.
const LONGEST_PAUSE: f64 = 30.0; // behaviour-ok: a time
/// Times that differ by less are the same: a wake may come a hair early.
const HAIR: f64 = 1e-6; // behaviour-ok: float tolerance
/// The answers of a run that may bring no progress. Each of the known
/// reasons comes once: the place was left, the list changed, the server cut
/// an answer.
const EXCUSES: u8 = 3;

const NO_ANSWER: &str = "no answer within 30 seconds";
const NOTHING_NEW: &str = "the answer had none of the missing rows";
const UNSETTLED: &str = "the list changes while it is read";
const KEY_NOT_FOUND: &str = "the key was not found";

/// What the table showed in a pass, for [`RemoteRows::end_frame`].
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct RowsShown<K> {
    /// The first row in view.
    pub first: u64,
    /// The share of that row that is scrolled out, from 0 to 1. A share, not
    /// points: the store does not know the height of a row.
    pub offset: f32,
    /// The rows laid out: those in view and one on each side.
    pub drawn: Range<u64>,
    /// The height of the view in rows.
    pub screen_rows: f32,
    /// Whether the user moved the view since the last pass.
    pub user_input: bool,
    /// The key of the row that has the focus.
    pub focus: Option<K>,
}

/// What the table is to do in a pass, from [`RemoteRows::begin_frame`].
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowsFrame {
    /// The rows in the list. `None` before the first answer.
    pub count: Option<u64>,
    /// Rows that came (above 0) or went above the view.
    pub shift: i64,
    /// Put this row at the top of the view.
    pub scroll_to: Option<u64>,
    /// Those of `shift` that glide into view.
    pub glide_rows: u64,
    /// The rows were dropped: measure the columns again.
    pub reset: bool,
    /// A request is under way or due.
    pub waiting: bool,
}

/// What the table has not done yet: kept until a pass that was told of it
/// has ended.
#[derive(Clone, Copy, Debug, Default)]
struct Due {
    // Task 9 sets the first two.
    shift: i64,
    glide_rows: u64,
    scroll_to: Option<u64>,
    reset: bool,
}

/// Rows to ask for.
#[derive(Clone, Debug)]
struct Ask<K> {
    /// For a key, as many rows from 0 on: their place is not known.
    rows: Range<u64>,
    /// The row of `rows` to name in the request.
    anchor: u64,
    key: Option<K>,
    /// The rows are there, but may have changed: it can wait.
    again: bool,
}

impl<K> Ask<K> {
    fn blank(rows: Range<u64>, anchor: u64) -> Self {
        Self {
            rows,
            anchor,
            key: None,
            again: false,
        }
    }

    fn again(rows: Range<u64>, anchor: u64) -> Self {
        Self {
            again: true,
            ..Self::blank(rows, anchor)
        }
    }
}

/// What the store does next.
#[derive(Clone, Debug)]
enum Turn<K> {
    /// Asks as soon as rows are missing.
    Idle,
    UnderWay {
        id: RequestId,
        kind: RequestKind,
        ask: Ask<K>,
        since: f64,
    },
    /// Pauses for so many seconds from the next pass on, as a failure comes
    /// without the time.
    Failed(f64),
    /// Asks again at this time.
    Pause(f64),
    /// Asks nothing until `reset` or `reopen`.
    Stopped,
}

/// Requests without a pause between them, in a view that stands still. See
/// the module's docs.
#[derive(Clone, Debug)]
struct Run {
    /// The answers until it has to end.
    left: u64,
    excuses: u8,
    /// The rows loaded after the last answer.
    loaded: usize,
}

/// The most rows the server seems to send, from an answer cut short.
///
/// One such answer says little, so the first request that heeds it is
/// followed by one that does not. Each time the same number comes again,
/// twice as many heed it; a longer answer ends it.
#[derive(Clone, Debug)]
struct Limit {
    rows: u64,
    trust: u32,
    /// The requests that heed it before the next that does not.
    left: u32,
}

impl Limit {
    const MOST_TRUST: u32 = 64;
}

/// The place of the view, to take its speed from.
#[derive(Clone, Copy, Debug)]
struct Sample {
    at: f64,
    /// In rows.
    place: f64,
    /// The seconds to the frame before.
    step: f64,
}

/// Where the app wants the view, as long as the index or the count is not
/// known.
#[derive(Clone, Debug, PartialEq)]
enum Goal<K> {
    Index(u64),
    Last,
    Key(K),
}

/// The rows of a table whose list lives on a server: holds those near the
/// screen, and decides what to fetch.
///
/// The app writes the transport. It hands in what the network brought, shows
/// the table, and sends what [`take_requests`](Self::take_requests) gives:
///
/// ```
/// use shadcn_egui::components::table::{RemoteRows, RowFailure, RowWindow};
///
/// struct Invoice { amount: String }
///
/// /// `GET /invoices?offset=..&limit=..`: the count, and rows with their ids.
/// fn fetch(offset: u64, limit: usize) -> Result<(u64, Vec<(String, Invoice)>), String> {
///     # let row = |i| (format!("INV{i}"), Invoice { amount: format!("${i}.00") });
///     # Ok((1000, (offset..1000).take(limit).map(row).collect()))
/// }
///
/// let mut invoices: RemoteRows<Invoice> = RemoteRows::new();
/// // Each frame, after the table was shown. A real app sends the request to
/// // another thread, which calls `Context::request_repaint` with the answer.
/// for request in invoices.take_requests() {
///     let offset = request.offset().expect("no key anchors");
///     let limit = request.limit().expect("no key anchors");
///     match fetch(offset, limit) {
///         Ok((count, rows)) => {
///             invoices.answer(request.id, RowWindow::from_offset(count, offset, rows));
///         }
///         Err(why) => invoices.fail(request.id, RowFailure::Retry(why)),
///     }
/// }
/// ```
///
/// It asks only while the table is shown, for one stretch of rows at a time,
/// and not while the user scrolls fast. A request that fails with
/// [`RowFailure::Retry`] or has no answer for 30 seconds is made again after 1,
/// 2, 4, up to 30 seconds.
///
/// Keys are unique in a list. A key that comes again at another index tells
/// the store that the list has changed, and it reads the rows again. Where
/// one answer has a key twice, the later row is kept, and the place of the
/// other one stays without a row. Where a server has it at two places too
/// far apart for one answer, the store cannot tell this from a list that
/// changes: it keeps the row read last, and reads again with pauses of up to
/// 30 seconds.
#[derive(Clone, Debug)]
pub struct RemoteRows<T, K = String> {
    by_key: bool,
    page_size: usize,

    count: Option<u64>,
    held: Held<T, K>,

    /// What the table showed last; moved along when the store moves the view.
    view: RowsShown<K>,
    goal: Option<Goal<K>>,
    due: Due,

    /// The list of the last `Open`. `None`: the next request opens one.
    list: Option<ListId>,
    turn: Turn<K>,
    outbox: Option<RowRequest<K>>,
    limit: Option<Limit>,

    /// The failures since an answer with a missing row.
    failures: u32,
    /// The runs that ended with a pause since nothing was missing.
    unsettled: u32,
    error: Option<String>,
    key_not_found: bool,
    /// `None`: the next request begins one.
    run: Option<Run>,

    /// When rows that were there were last asked for again.
    last_again: Option<f64>,
    /// The most rows to ask for again on the screen, once a request for more
    /// of them brought none: one may hold back the others.
    reach: Option<u64>,
    /// The last failure was that of blank rows: old rows on the screen have
    /// their turn first.
    blank_failed: bool,
    /// `None` after a jump, which has no speed.
    sample: Option<Sample>,
    /// When the user last moved the view fast.
    last_fast: Option<f64>,
}

impl<T, K: Clone + Eq + Hash> Default for RemoteRows<T, K> {
    fn default() -> Self {
        Self::new()
    }
}

/// The public face.
impl<T, K: Clone + Eq + Hash> RemoteRows<T, K> {
    /// An empty store. It opens its list when a table first shows it.
    pub fn new() -> Self {
        Self {
            by_key: false,
            page_size: PAGE,
            count: None,
            held: Held::new(),
            view: RowsShown {
                first: 0,
                offset: 0.0,
                drawn: 0..0,
                screen_rows: 0.0,
                user_input: false,
                focus: None,
            },
            goal: None,
            due: Due::default(),
            list: None,
            turn: Turn::Idle,
            outbox: None,
            limit: None,
            failures: 0,
            unsettled: 0,
            error: None,
            key_not_found: false,
            run: None,
            last_again: None,
            reach: None,
            blank_failed: false,
            sample: None,
            last_fast: None,
        }
    }

    /// Whether the server can find a row by its key ([`RowAnchor::Key`]).
    /// Default `false`: all requests name an index.
    pub fn anchor_by_key(mut self, yes: bool) -> Self {
        self.by_key = yes;
        self
    }

    /// The rows to load beyond the screen on each side; default 100, and at
    /// least the rows on the screen. Rows farther away are dropped.
    pub fn page_size(mut self, rows: usize) -> Self {
        self.page_size = rows;
        self
    }

    /// The requests to send now. Call it in each frame after the table. A
    /// request is given once; one that the store no longer waits for is not
    /// given at all.
    pub fn take_requests(&mut self) -> Vec<RowRequest<K>> {
        self.outbox.take().into_iter().collect()
    }

    /// The server's answer to a request. `false` when the store does not take
    /// it: it no longer waits for it, or none of the rows it asked for is in
    /// it although they are missing.
    /// The app can then close the list if that request opened one.
    pub fn answer(&mut self, request: RequestId, window: RowWindow<T, K>) -> bool {
        match std::mem::replace(&mut self.turn, Turn::Idle) {
            Turn::UnderWay { id, kind, ask, .. } if id == request => self.take(kind, ask, window),
            other => {
                self.turn = other;
                false
            }
        }
    }

    /// The request failed. Does nothing for one the store no longer waits
    /// for.
    pub fn fail(&mut self, request: RequestId, why: RowFailure) {
        match (std::mem::replace(&mut self.turn, Turn::Idle), why) {
            (Turn::UnderWay { id, kind, ask, .. }, why) if id == request => match why {
                RowFailure::Retry(why) => self.retry(kind, &ask, why),
                RowFailure::Final(why) => self.stop(why),
            },
            (other, _) => self.turn = other,
        }
    }

    /// The server says that the list changed. Does nothing for another list
    /// than the current one.
    pub fn changed(&mut self, list: ListId, change: RowChange<T, K>) {
        // Task 9: a change before the first answer, or during a request, is
        // laid over that answer; it counts as news of the list until then.
        if self.list != Some(list) || self.count.is_none() {
            return;
        }
        // Task 9: rows from `stale_from` on stay on the screen until they are
        // read again (`Held::mark_stale`; `last_again` has the time of the
        // last such request), and the count waits for them.
        if let Some(from) = change.stale_from {
            self.held.cut(from);
        }
        self.set_count(change.count);
        for (index, key, row) in change.rows {
            if self.held.range().contains(&index) {
                self.held.put(index, key, row, index..index);
            }
        }
        self.run = None;
    }

    /// The server closed the list: the store asks nothing more until
    /// [`reset`](Self::reset) or [`reopen`](Self::reopen). Does nothing for
    /// another list than the current one.
    pub fn closed(&mut self, list: ListId, why: impl Into<String>) {
        if self.list == Some(list) {
            self.list = None;
            self.stop(why.into());
        }
    }

    /// Another query, sort or filter: drops all rows and starts at the top.
    pub fn reset(&mut self) {
        self.held.clear();
        self.count = None;
        self.goal = None;
        self.jump(0);
        self.due = Due {
            reset: true,
            ..self.due
        };
        self.reopen();
    }

    /// Opens the list again where the view is, as after a new connection.
    /// The rows on the screen stay until the answer is there.
    pub fn reopen(&mut self) {
        self.list = None;
        self.turn = Turn::Idle;
        self.outbox = None;
        self.limit = None;
        self.failures = 0;
        self.unsettled = 0;
        self.error = None;
        self.key_not_found = false;
        self.blank_failed = false;
        self.new_place();
    }

    /// Goes to the first row.
    pub fn scroll_to_first(&mut self) {
        self.go(Goal::Index(0));
    }

    /// Goes to the last row, once the count is known.
    pub fn scroll_to_last(&mut self) {
        self.go(Goal::Last);
    }

    /// Puts the row at `index` at the top of the view, or the list's last rows
    /// in view when it is near the end or past it.
    pub fn scroll_to_index(&mut self, index: u64) {
        self.go(Goal::Index(index));
    }

    /// Puts the row with this key at the top of the view, once the server has
    /// told where it is. Needs [`anchor_by_key`](Self::anchor_by_key). When
    /// there is no such row, [`error`](Self::error) says so.
    pub fn scroll_to_key(&mut self, key: K) {
        debug_assert!(
            self.by_key,
            "RemoteRows::scroll_to_key needs anchor_by_key(true)"
        );
        if let Some(index) = self.held.place(&key) {
            self.go(Goal::Index(index));
        } else if self.by_key {
            self.go(Goal::Key(key));
        }
    }

    /// The rows in the whole list. `None` before the first answer.
    pub fn count(&self) -> Option<u64> {
        self.count
    }

    /// The key and the row at `index`, if it is held.
    pub fn get(&self, index: u64) -> Option<(&K, &T)> {
        self.held.get(index).filter(|_| Some(index) < self.count)
    }

    /// Changes the row with this key in place, as after an edit of the user,
    /// and gives what `edit` gives. `None` when the row is not held. A row that
    /// shows at its old and its new place changes at both. The next
    /// answer with the row replaces it.
    pub fn update<R>(&mut self, key: &K, edit: impl FnOnce(&mut T) -> R) -> Option<R> {
        self.held.row_mut(key).map(edit)
    }

    /// Whether a request is under way or due, also in the pause after a
    /// failure.
    pub fn is_loading(&self) -> bool {
        match self.turn {
            Turn::Idle => self.need().is_some(),
            Turn::UnderWay { .. } | Turn::Failed(_) | Turn::Pause(_) => true,
            Turn::Stopped => false,
        }
    }

    /// Why there are no rows: the last failure, until rows arrive again. That
    /// [`scroll_to_key`](Self::scroll_to_key) found no row is told until the
    /// view moves or the list is opened again.
    pub fn error(&self) -> Option<&str> {
        let not_found = self.key_not_found.then_some(KEY_NOT_FOUND);
        self.error.as_deref().or(not_found)
    }

    /// The new rows above the view that the user has not seen yet.
    pub fn new_above(&self) -> u64 {
        // Task 9 counts them.
        0
    }
}

/// The table's side.
impl<T, K: Clone + Eq + Hash> RemoteRows<T, K> {
    /// Begins a pass at the time `now`, in seconds.
    ///
    /// `shift`, `scroll_to`, `glide_rows` and `reset` are given until
    /// [`end_frame`](Self::end_frame) follows, which says that the table has
    /// applied them. So a pass that gives up in between loses nothing, and the
    /// caller must:
    ///
    /// - apply them to a place that it keeps also when egui discards the pass,
    ///   as the repeat is not told again;
    /// - call `end_frame` in each pass that applied them, discarded or not, and
    ///   in no other. Else they count twice, or never.
    #[doc(hidden)]
    pub fn begin_frame(&mut self, now: f64) -> RowsFrame {
        self.tick(now);
        RowsFrame {
            count: self.count,
            shift: self.due.shift,
            scroll_to: self.due.scroll_to,
            glide_rows: self.due.glide_rows,
            reset: self.due.reset,
            waiting: self.is_loading(),
        }
    }

    /// Ends a pass that showed `shown`, and asks for rows if it is time to.
    /// Gives the seconds after which there must be another pass, if any.
    #[doc(hidden)]
    pub fn end_frame(&mut self, now: f64, shown: RowsShown<K>) -> Option<f64> {
        self.due = Due::default();
        self.tick(now);
        self.look(now, shown);
        let at = match self.turn {
            Turn::Stopped => return None,
            Turn::UnderWay { since, .. } => since + TIMEOUT,
            // `tick` has begun the pause.
            Turn::Failed(pause) => now + pause,
            Turn::Pause(until) => until,
            Turn::Idle => {
                let mut ask = self.need()?;
                let mut from = self.last_fast.map_or(now, |at| at + QUIET);
                let again = self.last_again.map_or(now, |at| at + AGAIN);
                if ask.again && !reached(now, again) {
                    // Blank rows need not wait for old ones that do.
                    match self.blank().filter(|_| !self.blank_failed) {
                        Some(blank) => ask = blank,
                        None => from = from.max(again),
                    }
                }
                if reached(now, from) {
                    self.send(now, ask);
                    now + TIMEOUT
                } else {
                    from
                }
            }
        };
        Some((at - now).max(0.0))
    }

    /// What the time brings: a request that is too old, the end of a pause.
    fn tick(&mut self, now: f64) {
        match std::mem::replace(&mut self.turn, Turn::Idle) {
            Turn::UnderWay {
                since, kind, ask, ..
            } if reached(now, since + TIMEOUT) => self.retry(kind, &ask, NO_ANSWER),
            other => self.turn = other,
        }
        match self.turn {
            Turn::Failed(pause) => self.turn = Turn::Pause(now + pause),
            Turn::Pause(until) if reached(now, until) => self.turn = Turn::Idle,
            _ => {}
        }
    }

    /// Takes over what the table showed.
    fn look(&mut self, now: f64, shown: RowsShown<K>) {
        let place = shown.first as f64 + f64::from(shown.offset);
        let (from, step) = match self.sample {
            // Another pass of the same frame.
            Some(last) if last.at >= now => (last.place, last.step),
            Some(last) => (last.place, (now - last.at).min(STEP)),
            None => (place, STEP),
        };
        let screens = (place - from).abs() / f64::from(shown.screen_rows).max(1.0); // behaviour-ok: at least a row
        if shown.user_input && screens / step > FAST {
            self.last_fast = Some(now);
        }
        self.sample = Some(Sample {
            at: now,
            place,
            step,
        });
        // The table keeps its view in a list that became shorter. That comes
        // from an answer, so it begins no new run.
        let end = shown.first.saturating_add(shown.screen_rows.ceil() as u64);
        let kept_in_list =
            !shown.user_input && shown.first < self.view.first && self.count <= Some(end);
        let moved = shown.first != self.view.first && !kept_in_list;
        self.view = shown;
        self.view.drawn.end = self.view.drawn.end.max(self.view.drawn.start);
        // The table cannot go there yet, but the first request can.
        if let (None, Some(Goal::Index(index))) = (self.count, &self.goal) {
            self.view_at(*index);
        } else if moved {
            self.new_place();
            self.key_not_found = false;
        }
        self.held.focus_on(self.view.focus.clone());
        self.held.trim(self.wanted());
    }

    fn send(&mut self, now: f64, ask: Ask<K>) {
        let kind = match self.list {
            Some(_) => RequestKind::Move,
            None => RequestKind::Open,
        };
        if ask.key.is_none() && overlap(&ask.rows, &self.held.range()) {
            self.last_again = Some(now);
        }
        if self.run.is_none() {
            // An answer to `Open` takes the place of all rows.
            let loaded = match kind {
                RequestKind::Open => 0,
                RequestKind::Move => self.held.loaded_rows(),
            };
            let Range { start, end } = self.worth(self.view.drawn.clone());
            self.run = Some(Run {
                left: (end - start)
                    .saturating_sub(loaded as u64)
                    .saturating_add(EXCUSES.into()),
                excuses: EXCUSES,
                loaded,
            });
        }
        let list = *self.list.get_or_insert_with(ListId::next);
        let id = RequestId::next();
        let anchor = match &ask.key {
            Some(key) => RowAnchor::Key {
                key: key.clone(),
                index: None,
            },
            None => RowAnchor::Index(ask.anchor),
        };
        self.outbox = Some(RowRequest {
            list,
            id,
            kind,
            anchor,
            before: to_usize(ask.anchor - ask.rows.start),
            after: to_usize(ask.rows.end - 1 - ask.anchor),
        });
        self.turn = Turn::UnderWay {
            id,
            kind,
            ask,
            since: now,
        };
    }
}

/// What to ask for, and what an answer is worth.
impl<T, K: Clone + Eq + Hash> RemoteRows<T, K> {
    /// The rows to load on each side.
    fn page(&self) -> u64 {
        (self.page_size as u64).max(self.screen()).max(1)
    }

    /// The rows on the screen, a part of one as a whole.
    fn screen(&self) -> u64 {
        self.view.screen_rows.ceil() as u64
    }

    /// The drawn rows that are in the list.
    fn drawn(&self) -> Range<u64> {
        clip(self.view.drawn.clone(), 0..self.count.unwrap_or(u64::MAX))
    }

    /// The rows worth holding.
    fn wanted(&self) -> Range<u64> {
        clip(self.worth(self.drawn()), 0..self.count.unwrap_or(u64::MAX))
    }

    /// `drawn` and a page on each side, as if the list had no end.
    fn worth(&self, drawn: Range<u64>) -> Range<u64> {
        let page = self.page();
        drawn.start.saturating_sub(page)..drawn.end.saturating_add(page)
    }

    /// The next rows to ask for: those the app wants to go to, then the first
    /// that are blank on the screen, then those to read again on the screen,
    /// then those beyond the nearer end of the held range, then those to read
    /// again there. Blank rows that failed to come go after all of the screen.
    fn need(&self) -> Option<Ask<K>> {
        let page = self.page();
        if let Some(Goal::Key(key)) = &self.goal {
            return Some(Ask {
                rows: 0..self.screen().saturating_add(1).saturating_add(page),
                anchor: 0,
                key: Some(key.clone()),
                again: false,
            });
        }
        if self.list.is_none() {
            // The count is not known, or that of an older list.
            let Range { start, end } = self.view.drawn;
            let first = self.view.first.clamp(start, end);
            let end = end.max(first.saturating_add(1)).saturating_add(page);
            // `first` can be the last index there is.
            return Some(Ask::blank(start..end, first.min(end - 1)));
        }
        let blank = self.blank();
        let old = self.old_on_screen();
        let on_screen = |ask: &Ask<K>| overlap(&ask.rows, &self.drawn());
        if self.blank_failed || !blank.as_ref().is_some_and(on_screen) {
            return old.or(blank).or_else(|| self.old_near_screen());
        }
        blank
    }

    /// Up to a row that needs no reading, from `from` on.
    fn until_settled(&self, from: u64) -> Range<u64> {
        let end = self.wanted().end;
        from..self.held.first_settled(from..end).unwrap_or(end)
    }

    /// The start of the last of `rows`, as many as the server sends: it cuts at
    /// the end, and that would leave a gap to the rows that are there.
    fn heeding_limit(&self, rows: &Range<u64>) -> u64 {
        let limit = self.limit.as_ref().filter(|limit| limit.left > 0);
        let most = limit.map_or(u64::MAX, |limit| limit.rows);
        rows.start.max(rows.end.saturating_sub(most))
    }

    /// All rows are to be read again, and may be so in one answer. That shows
    /// whether a key is there twice.
    fn all_at_once(&self) -> bool {
        self.held.all_stale() && self.limit.is_none() && self.reach.is_none()
    }

    /// The blank rows to ask for: the first on the screen, else those beyond
    /// the nearer end of the held range.
    fn blank(&self) -> Option<Ask<K>> {
        let (drawn, wanted) = (self.drawn(), self.wanted());
        let held = self.held.range();
        let row = if held.contains(&drawn.start) {
            held.end
        } else {
            drawn.start
        };
        if drawn.contains(&row) {
            if self.all_at_once() {
                return Some(Ask::blank(wanted, row));
            }
            // From the first blank row on, so that an answer cut short fills
            // the screen first. But a gap above held rows on the screen has to
            // be closed from below.
            let gap = row < held.start && held.start < drawn.end;
            let start = if gap {
                self.heeding_limit(&(row..held.start))
            } else {
                row
            };
            return Some(Ask::blank(start..self.until_settled(row).end, start));
        }
        if held.is_empty() {
            return None;
        }
        let before = held.start.checked_sub(1).filter(|&row| row >= wanted.start);
        let after = Some(held.end).filter(|&row| row < wanted.end);
        self.nearer(before, after)
    }

    /// The rows to read again on the screen.
    fn old_on_screen(&self) -> Option<Ask<K>> {
        let row = self.held.first_stale(self.drawn())?;
        let rows = if self.all_at_once() {
            self.wanted()
        } else {
            let Range { start, end } = self.until_settled(row);
            let reach = self.reach.unwrap_or(u64::MAX);
            start..end.min(start.saturating_add(reach))
        };
        Some(Ask::again(rows, row))
    }

    /// The rows to read again near the screen.
    fn old_near_screen(&self) -> Option<Ask<K>> {
        let (drawn, wanted) = (self.drawn(), self.wanted());
        let ask = self.nearer(
            self.held.last_stale(wanted.start..drawn.start),
            self.held.first_stale(drawn.end..wanted.end),
        )?;
        let rows = if self.all_at_once() { wanted } else { ask.rows };
        Some(Ask::again(rows, ask.anchor))
    }

    /// Rows next to the screen, if fewer than a quarter of a page are between:
    /// those of the nearer side.
    fn nearer(&self, before: Option<u64>, after: Option<u64>) -> Option<Ask<K>> {
        let drawn = self.drawn();
        let page = self.page();
        let few = |rows: &u64| rows.saturating_mul(4) < page;
        let above = before
            .map(|row| drawn.start.saturating_sub(row + 1))
            .filter(few);
        let below = after.map(|row| row.saturating_sub(drawn.end)).filter(few);
        match (above, below) {
            (Some(above), below) if below.is_none_or(|below| above < below) => {
                let row = before?;
                let start = self.wanted().start;
                let far = self.held.last_settled(start..row);
                let rows = far.map_or(start, |row| row + 1)..row + 1;
                Some(Ask::blank(self.heeding_limit(&rows)..rows.end, row))
            }
            (_, Some(_)) => after.map(|row| Ask::blank(self.until_settled(row), row)),
            _ => None,
        }
    }

    /// Stores the answer to `ask`. Whether it was of use.
    fn take(&mut self, kind: RequestKind, mut ask: Ask<K>, window: RowWindow<T, K>) -> bool {
        // The app has not even sent it, but knows the answer.
        self.outbox = None;
        if let Some(key) = ask.key.take() {
            let found = window.anchor;
            ask.rows = found.map_or(0..0, |at| at..at.saturating_add(ask.rows.end));
            // Else the app wants to go elsewhere by now.
            if self.goal == Some(Goal::Key(key)) {
                self.goal = found.map(Goal::Index);
                self.key_not_found = found.is_none();
            }
        }
        self.set_count(window.count);

        let sent = window.rows.len() as u64;
        let there = clip(ask.rows.clone(), 0..window.count);
        let cut = window.first == there.start && (1..there.end - there.start).contains(&sent);
        self.learn_limit(sent, cut);

        let new = window.first..window.first.saturating_add(sent).min(window.count);
        if kind == RequestKind::Open {
            // The rows are those of the older list, unless this answer is a
            // failure.
            let drawn = self.drawn();
            if overlap(&new, &drawn) || !overlap(&ask.rows, &drawn) {
                self.held.mark_stale(0);
            }
        }
        let (wanted, drawn) = (self.wanted(), self.drawn());
        let stored = (self.held).store(window.first, window.rows, new, wanted, drawn);
        // Rows were missing that this request asked for, and still are, and
        // nothing explains it.
        if stored.useful {
            self.came(&ask);
        }
        let next = self.need();
        let same = (next.iter().chain(&self.blank())).any(|next| overlap(&next.rows, &ask.rows));
        if same && !stored.useful && !cut {
            if !self.put_back(&ask) {
                self.failed(kind, NOTHING_NEW);
            }
            return false;
        }
        self.judge(next.is_none(), &ask, stored.useful, stored.list_changed);
        true
    }

    /// Rows of `ask` came.
    fn came(&mut self, ask: &Ask<K>) {
        if ask.again {
            self.reach = self.reach.map(|rows| rows.saturating_mul(2));
        } else {
            self.blank_failed = false;
        }
        if self.old_on_screen().is_none() {
            self.held.forget_refusals();
        }
        if self.old_on_screen().is_none() {
            self.reach = None;
        }
    }

    /// The rows of `ask` did not come: lets others go first. Whether there are
    /// others to read again on the screen, which need no pause.
    ///
    /// Any row of a request can be the one that the server does not give. So
    /// the next requests get shorter, down to one row, and that is passed over
    /// until the others on the screen had their turn.
    fn put_back(&mut self, ask: &Ask<K>) -> bool {
        let drawn = self.drawn();
        if !ask.again || !drawn.contains(&ask.anchor) {
            self.blank_failed = !ask.again;
            return false;
        }
        if ask.rows.end - ask.rows.start > 1 {
            let rows = ask.rows.end.min(drawn.end) - ask.anchor;
            self.reach = Some((rows / 2).max(1));
        } else {
            self.held.refuse(ask.anchor);
        }
        let others = self.old_on_screen().is_some();
        if !others {
            self.held.forget_refusals();
            self.blank_failed = false;
        }
        others
    }

    /// Notes how many rows the server sent, and whether it had more of those
    /// asked for.
    fn learn_limit(&mut self, sent: u64, cut: bool) {
        match &mut self.limit {
            Some(limit) if cut && sent == limit.rows => {
                limit.trust = (limit.trust * 2).min(Limit::MOST_TRUST);
                limit.left = limit.trust;
            }
            limit if cut => {
                *limit = Some(Limit {
                    rows: sent,
                    trust: 1,
                    left: 1,
                });
            }
            Some(limit) if sent <= limit.rows => limit.left = limit.left.saturating_sub(1),
            limit => *limit = None,
        }
    }

    /// Whether the store asks on at once after an answer that it took, or
    /// pauses. The module's docs say why this ends.
    fn judge(&mut self, complete: bool, ask: &Ask<K>, useful: bool, list_changed: bool) {
        let loaded = self.held.loaded_rows();
        // Without a run the view has moved since the request.
        let run = self.run.as_mut();
        if complete || useful {
            self.error = None;
            self.failures = 0;
        }
        if complete {
            self.unsettled = 0;
        }
        let Some(run) = run else { return };
        if complete {
            self.run = None;
            return;
        }
        run.left = run.left.saturating_sub(1);
        let progress = useful && !list_changed && loaded > run.loaded;
        let excused = progress || run.excuses > 0;
        if !progress {
            run.excuses = run.excuses.saturating_sub(1);
        }
        run.loaded = loaded;
        if run.left == 0 || !excused {
            self.blank_failed = !ask.again;
            self.unsettled = self.unsettled.saturating_add(1);
            self.pause(self.unsettled, UNSETTLED);
        }
    }

    fn retry(&mut self, kind: RequestKind, ask: &Ask<K>, why: impl Into<String>) {
        self.put_back(ask);
        self.failed(kind, why);
    }

    fn failed(&mut self, kind: RequestKind, why: impl Into<String>) {
        if kind == RequestKind::Open {
            self.list = None;
        }
        self.failures = self.failures.saturating_add(1);
        self.pause(self.failures, why);
    }

    /// Pauses after the `nth` failure of its sort in a row.
    fn pause(&mut self, nth: u32, why: impl Into<String>) {
        self.outbox = None;
        self.run = None;
        self.error = Some(why.into());
        let doublings = nth.saturating_sub(1).min(5);
        self.turn = Turn::Failed(f64::from(1u32 << doublings).min(LONGEST_PAUSE));
    }

    fn stop(&mut self, why: String) {
        self.outbox = None;
        self.error = Some(why);
        self.turn = Turn::Stopped;
    }
}

/// The place of the view.
impl<T, K: Clone + Eq + Hash> RemoteRows<T, K> {
    fn go(&mut self, goal: Goal<K>) {
        self.key_not_found = false;
        self.goal = Some(goal);
        self.run = None;
        self.reach_goal();
    }

    /// Goes to the goal, if its index and the count are known.
    fn reach_goal(&mut self) {
        let Some(count) = self.count else { return };
        let index = match &self.goal {
            Some(Goal::Index(index)) => *index,
            Some(Goal::Last) => u64::MAX,
            Some(Goal::Key(_)) | None => return,
        };
        self.goal = None;
        if count > 0 {
            self.jump(index.min(count - 1));
        }
    }

    /// Tells the table to go to a row, and reckons with it from now on.
    fn jump(&mut self, index: u64) {
        self.due.scroll_to = Some(index);
        self.sample = None;
        self.view_at(index);
        self.keep_in_list();
        self.new_place();
    }

    /// What answers brought at the last place says little about this one.
    fn new_place(&mut self) {
        self.run = None;
        self.reach = None;
        self.held.forget_refusals();
    }

    /// Takes the view to begin at `first`, as the table will show it.
    fn view_at(&mut self, first: u64) {
        let end = first.saturating_add(self.screen()).saturating_add(1);
        self.view.first = first;
        self.view.offset = 0.0;
        self.view.drawn = first.saturating_sub(1)..end;
    }

    /// Moves the view up when the list ends above its lower edge, as the
    /// table does.
    fn keep_in_list(&mut self) {
        let Some(count) = self.count else { return };
        // Only by a whole row: the table's place at the end may differ from
        // this one by a rounding.
        let last = count.saturating_sub(self.view.screen_rows.floor() as u64);
        if self.view.first > last {
            self.view_at(count.saturating_sub(self.screen()));
            self.sample = None;
        }
    }

    fn set_count(&mut self, count: u64) {
        self.count = Some(count);
        self.held.cut(count);
        self.reach_goal();
        self.keep_in_list();
        self.held.trim(self.wanted());
    }
}

fn reached(now: f64, at: f64) -> bool {
    now + HAIR >= at
}

fn to_usize(rows: u64) -> usize {
    usize::try_from(rows).unwrap_or(usize::MAX)
}

/// The part of `rows` in `bounds`; empty, but in order, where there is none.
fn clip(rows: Range<u64>, bounds: Range<u64>) -> Range<u64> {
    let start = rows.start.clamp(bounds.start, bounds.end);
    start..rows.end.clamp(start, bounds.end.max(start))
}

fn overlap(a: &Range<u64>, b: &Range<u64>) -> bool {
    a.start.max(b.start) < a.end.min(b.end)
}
