//! [`RemoteRows`]: the rows of a table whose list lives on a server. It decides
//! what to ask for and holds the answers; the app carries the messages. It
//! knows no `Ui` and no clock: the table tells it the time and what it shows.
//!
//! # State
//!
//! What it holds is one contiguous range of [`Slot`]s around the drawn rows.
//! What it does next is its [`Turn`]: idle, one request under way, a pause
//! after a failure, or stopped. What it would ask for is never kept, but
//! derived from the range and the view ([`RemoteRows::need`]), so there is no
//! list of wishes that could go out of date.
//!
//! # Why no answer starts an endless loop of requests
//!
//! Only one request is under way, so a loop needs answers that each lead to
//! the next request without a pause. After an answer the store asks on at
//! once in two cases only ([`RemoteRows::judge`]):
//!
//! - It holds more of the wanted rows (those drawn and a page on each side)
//!   than ever since the view last moved. That happens at most once per
//!   wanted row.
//! - The answer brought nothing more, but there is an excuse: its place was
//!   left, the count moved the view, rows changed places. There are
//!   [`EXCUSES`] of them until the view moves again.
//!
//! Every other answer after which rows are still wanted is a failure, and
//! the pauses after failures grow. So a view that stands still causes at
//! most one request in a row per wanted row and excuse, whatever the server
//! sends, and with whole answers one or two. The mark that has to be beaten falls when
//! the user, the app or a change moves things, and when the list became too
//! short for the view, which moves the view towards the list's start and so
//! ends too.

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

/// The rows loaded beyond the screen, on each side.
const PAGE: usize = 100;
/// Screens per second above which nothing is asked for.
const FAST: f64 = 2.0; // behaviour-ok: a speed
/// The seconds from the last fast movement to the next request.
const QUIET: f64 = 0.15; // behaviour-ok: a time
/// The longest a movement took, in seconds: after a rest the last frame is
/// long ago, the movement is not.
const STEP: f64 = 0.1; // behaviour-ok: a time
/// The seconds after which a request without an answer has failed.
const TIMEOUT: f64 = 30.0; // behaviour-ok: a time
/// The longest pause after a failure, in seconds.
const LONGEST_PAUSE: f64 = 30.0; // behaviour-ok: a time
/// Times that differ by less are the same: a wake may come a hair early.
const HAIR: f64 = 1e-6; // behaviour-ok: float tolerance
/// The answers without progress that are no failure, until the view moves.
/// Each of the known reasons comes once in a view that stands still.
const EXCUSES: u8 = 3;

const NO_ANSWER: &str = "no answer within 30 seconds";
const NOTHING_NEW: &str = "the answer had none of the missing rows";
const KEY_NOT_FOUND: &str = "the key was not found";

/// Ids are unique in the program, not in the store: a late message for a
/// store that the app has replaced by a new one means nothing to that one.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

/// One opened query. Each [`RequestKind::Open`] has a new one; a server that
/// keeps a list open maps its handle to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ListId(u64);

/// One request of a [`RemoteRows`]; its answer names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RequestId(u64);

/// Whether a request starts a list or reads on in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RequestKind {
    /// Run the query anew: the first request, that after
    /// [`reset`](RemoteRows::reset) or [`reopen`](RemoteRows::reopen), and
    /// the repeat of one that failed.
    Open,
    /// Read other rows of the list.
    Move,
}

/// The row a [`RowRequest`] starts from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RowAnchor<K> {
    /// The row at this index, from 0.
    Index(u64),
    /// The row with this key; only after [`RemoteRows::anchor_by_key`].
    Key {
        /// The row's key.
        key: K,
        /// Where the row was last, for a server that cannot find it.
        index: Option<u64>,
    },
}

/// Rows a [`RemoteRows`] asks for: the anchor row, `before` rows before it and
/// `after` rows after it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RowRequest<K = String> {
    /// The list the request belongs to.
    pub list: ListId,
    /// Goes back with [`RemoteRows::answer`] or [`RemoteRows::fail`].
    pub id: RequestId,
    /// Whether the request opens the list. An offset endpoint ignores it.
    pub kind: RequestKind,
    /// The row to start from.
    pub anchor: RowAnchor<K>,
    /// The rows wanted before the anchor.
    pub before: usize,
    /// The rows wanted after the anchor.
    pub after: usize,
}

impl<K> RowRequest<K> {
    /// The index and the rows there are before it, of an index anchor.
    fn start(&self) -> Option<(u64, usize)> {
        let RowAnchor::Index(index) = self.anchor else {
            return None;
        };
        let before = self.before.min(to_usize(index));
        Some((index - before as u64, before))
    }

    /// The first row wanted, for an `offset`/`limit` endpoint. `None` with a
    /// key anchor.
    pub fn offset(&self) -> Option<u64> {
        self.start().map(|(offset, _)| offset)
    }

    /// The number of rows wanted from [`offset`](Self::offset) on. `None` with
    /// a key anchor.
    pub fn limit(&self) -> Option<usize> {
        self.start()
            .map(|(_, before)| before.saturating_add(1).saturating_add(self.after))
    }
}

/// The answer to a [`RowRequest`]: rows of the list without a gap. Fewer than
/// asked for are fine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowWindow<T, K = String> {
    /// The rows in the whole list.
    pub count: u64,
    /// The index of the first of `rows`.
    pub first: u64,
    /// With a key anchor, the index of its row, or the place the row had
    /// where it is gone. `None` when the server can tell neither.
    pub anchor: Option<u64>,
    /// The rows with their keys, from `first` on.
    pub rows: Vec<(K, T)>,
}

impl<T, K> RowWindow<T, K> {
    /// The answer of an `offset`/`limit` endpoint: `rows` from `offset` on, of
    /// `count` in the list.
    pub fn from_offset(count: u64, offset: u64, rows: Vec<(K, T)>) -> Self {
        Self {
            count,
            first: offset,
            anchor: None,
            rows,
        }
    }
}

/// What changed in a list, as the server tells it unasked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowChange<T, K = String> {
    /// The rows in the whole list now.
    pub count: u64,
    /// From this index on rows may have moved. `None` when only the contents
    /// of `rows` changed.
    pub stale_from: Option<u64>,
    /// Rows with their new contents: index, key, row.
    pub rows: Vec<(u64, K, T)>,
}

/// Why a request brought no rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowFailure {
    /// Worth another try, which the store makes after a pause.
    Retry(String),
    /// No use in trying again: the store asks nothing more until
    /// [`reset`](RemoteRows::reset) or [`reopen`](RemoteRows::reopen).
    Final(String),
}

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

/// A place in the held range.
#[derive(Clone, Debug)]
enum Slot<T, K> {
    Row(K, T),
    /// Not read yet: only while an answer is stored.
    Missing,
    /// Its key came with another index: to be read again.
    Moved,
    /// The server has its key at another index too, where the row is held.
    /// Asking again would bring the same, so it counts as loaded.
    Double,
}

impl<T, K> Slot<T, K> {
    fn loaded(&self) -> bool {
        matches!(self, Self::Row(..) | Self::Double)
    }
}

/// Rows to ask for.
#[derive(Clone, Debug)]
struct Ask<K> {
    /// For a key, as many rows from 0 on: their place is not known.
    rows: Range<u64>,
    /// The row of `rows` to name in the request.
    anchor: u64,
    key: Option<K>,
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
    /// Asks again at this time. `None`: the pause has not begun, as a failure
    /// comes without the time.
    Pause(Option<f64>),
    /// Asks nothing until `reset` or `reopen`.
    Stopped,
}

/// Where the app wants the view, as long as the index or the count is not
/// known.
#[derive(Clone, Debug, PartialEq)]
enum Goal<K> {
    Index(u64),
    Last,
    Key(K),
}

/// The row that has the focus, while it is out of the held range.
#[derive(Clone, Debug)]
struct Focused<T, K> {
    index: u64,
    key: K,
    row: T,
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
/// Keys are unique in a list. Where a server sends one twice, the later row
/// is kept, and the place of the other one stays without a row.
#[derive(Clone, Debug)]
pub struct RemoteRows<T, K = String> {
    by_key: bool,
    page_size: usize,

    count: Option<u64>,
    /// The index of the first of `held`.
    start: u64,
    held: VecDeque<Slot<T, K>>,
    /// The index of each row in `held`.
    places: HashMap<K, u64>,
    focused: Option<Focused<T, K>>,

    /// What the table showed last; moved along when the store moves the view.
    view: RowsShown<K>,
    goal: Option<Goal<K>>,
    due: Due,

    /// The list of the last `Open`. `None`: the next request opens one.
    list: Option<ListId>,
    turn: Turn<K>,
    outbox: Option<RowRequest<K>>,
    /// The most rows the server sends, once an answer was cut short.
    most: Option<u64>,

    /// The failures since the last good answer.
    failures: u32,
    error: Option<String>,
    key_not_found: bool,
    /// The most wanted rows held since the view moved.
    best: usize,
    excuses: u8,

    /// The time and the place of the view, in rows, to take the speed from.
    /// `None` after a jump, which has no speed.
    sample: Option<(f64, f64)>,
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
            start: 0,
            held: VecDeque::new(),
            places: HashMap::new(),
            focused: None,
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
            most: None,
            failures: 0,
            error: None,
            key_not_found: false,
            best: 0,
            excuses: EXCUSES,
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
    /// it: it no longer waits for it, or none of the missing rows is in it.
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
        let Turn::UnderWay { id, kind, .. } = self.turn else {
            return;
        };
        if id != request {
            return;
        }
        match why {
            RowFailure::Retry(why) => self.retry(kind, why),
            RowFailure::Final(why) => self.stop(why),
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
        // read again, every 250 ms at most, and the count waits for them.
        if let Some(from) = change.stale_from {
            self.cut(from);
        }
        self.set_count(change.count);
        for (index, key, row) in change.rows {
            if self.held_range().contains(&index) {
                self.put(index, key, row, index..index);
            }
        }
        self.fresh_start();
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
        self.start = 0;
        self.held.clear();
        self.places.clear();
        self.focused = None;
        self.count = None;
        self.goal = None;
        self.key_not_found = false;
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
        self.most = None;
        self.failures = 0;
        self.error = None;
        self.fresh_start();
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
        if let Some(&index) = self.places.get(&key) {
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
        if let Some(Slot::Row(key, row)) = self.slot(index) {
            return Some((key, row));
        }
        (self.focused.as_ref())
            .filter(|f| f.index == index && self.count.is_some_and(|count| index < count))
            .map(|f| (&f.key, &f.row))
    }

    /// Changes the row with this key in place, as after an edit of the user,
    /// and gives what `edit` gives. `None` when the row is not held. The next
    /// answer with the row replaces it.
    pub fn update<R>(&mut self, key: &K, edit: impl FnOnce(&mut T) -> R) -> Option<R> {
        if let Some(focused) = self.focused.as_mut().filter(|f| f.key == *key) {
            return Some(edit(&mut focused.row));
        }
        let at = to_usize(self.places.get(key)? - self.start);
        match self.held.get_mut(at) {
            Some(Slot::Row(_, row)) => Some(edit(row)),
            _ => None,
        }
    }

    /// Whether a request is under way or due, also in the pause after a
    /// failure.
    pub fn is_loading(&self) -> bool {
        match self.turn {
            Turn::Idle => self.need().is_some(),
            Turn::UnderWay { .. } | Turn::Pause(_) => true,
            Turn::Stopped => false,
        }
    }

    /// Why there are no rows: the last failure, until rows arrive again.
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
            Turn::Pause(until) => until?,
            Turn::Idle => {
                let ask = self.need()?;
                match self.last_fast.map(|at| at + QUIET) {
                    Some(quiet) if !reached(now, quiet) => quiet,
                    _ => {
                        self.send(now, ask);
                        now + TIMEOUT
                    }
                }
            }
        };
        Some((at - now).max(0.0))
    }

    /// What the time brings: a request that is too old, the end of a pause.
    fn tick(&mut self, now: f64) {
        if let Turn::UnderWay { since, kind, .. } = self.turn {
            if reached(now, since + TIMEOUT) {
                self.retry(kind, NO_ANSWER.to_owned());
            }
        }
        match self.turn {
            Turn::Pause(None) => {
                let doublings = self.failures.saturating_sub(1).min(5);
                let pause = f64::from(1u32 << doublings).min(LONGEST_PAUSE);
                self.turn = Turn::Pause(Some(now + pause));
            }
            Turn::Pause(Some(until)) if reached(now, until) => self.turn = Turn::Idle,
            _ => {}
        }
    }

    /// Takes over what the table showed.
    fn look(&mut self, now: f64, shown: RowsShown<K>) {
        let place = shown.first as f64 + f64::from(shown.offset);
        match self.sample {
            // Another pass of the same frame.
            Some((then, _)) if then >= now => {}
            Some((then, from)) => {
                let screens = (place - from).abs() / f64::from(shown.screen_rows).max(1.0); // behaviour-ok: at least a row
                if shown.user_input && screens / (now - then).min(STEP) > FAST {
                    self.last_fast = Some(now);
                }
                self.sample = Some((now, place));
            }
            None => self.sample = Some((now, place)),
        }
        let moved = shown.first != self.view.first;
        self.view = shown;
        self.view.drawn.end = self.view.drawn.end.max(self.view.drawn.start);
        // The table cannot go there yet, but the first request can.
        if let (None, Some(Goal::Index(index))) = (self.count, &self.goal) {
            self.view_at(*index);
        } else if moved {
            self.fresh_start();
        }
        if (self.focused.as_ref()).is_some_and(|f| self.view.focus.as_ref() != Some(&f.key)) {
            self.focused = None;
        }
        self.trim();
    }

    fn send(&mut self, now: f64, ask: Ask<K>) {
        let kind = match self.list {
            Some(_) => RequestKind::Move,
            None => RequestKind::Open,
        };
        let list = *self.list.get_or_insert_with(|| ListId(next_id()));
        let id = RequestId(next_id());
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
        let (drawn, page) = (self.drawn(), self.page());
        let all = drawn.start.saturating_sub(page)..drawn.end.saturating_add(page);
        clip(all, 0..self.count.unwrap_or(u64::MAX))
    }

    fn held_range(&self) -> Range<u64> {
        self.start..self.start + self.held.len() as u64
    }

    fn slot(&self, index: u64) -> Option<&Slot<T, K>> {
        self.held.get(to_usize(index.checked_sub(self.start)?))
    }

    fn loaded(&self, index: u64) -> bool {
        self.slot(index).is_some_and(Slot::loaded)
    }

    /// The next rows to ask for: those the app wants to go to, then the first
    /// that are missing on the screen, then the nearer end of the held range.
    fn need(&self) -> Option<Ask<K>> {
        let ask = |rows: Range<u64>, anchor| Ask {
            rows,
            anchor,
            key: None,
        };
        let page = self.page();
        if let Some(Goal::Key(key)) = &self.goal {
            return Some(Ask {
                rows: 0..self.screen().saturating_add(1).saturating_add(page),
                anchor: 0,
                key: Some(key.clone()),
            });
        }
        if self.list.is_none() {
            // The count is not known, or that of an older list.
            let Range { start, end } = self.view.drawn;
            let first = self.view.first.clamp(start, end);
            let end = end.max(first.saturating_add(1)).saturating_add(page);
            // `first` can be the last index there is.
            return Some(ask(start..end, first.min(end - 1)));
        }
        let (drawn, wanted) = (self.drawn(), self.wanted());
        // Up to a row that is there.
        let until = |from: u64| {
            let end = (from..wanted.end).find(|&row| self.loaded(row));
            from..end.unwrap_or(wanted.end)
        };
        if let Some(row) = drawn.clone().find(|&row| !self.loaded(row)) {
            // From the first missing row on, so that an answer cut short
            // fills the screen first.
            return Some(ask(until(row), row));
        }
        if self.held.is_empty() {
            return None;
        }
        // The loaded rows next to the screen, if they are fewer than a
        // quarter of a page and the list has more.
        let few = |rows: u64| rows.saturating_mul(4) < page;
        let after = (drawn.end..wanted.end)
            .find(|&row| !self.loaded(row))
            .filter(|row| few(row - drawn.end));
        let before = (wanted.start..drawn.start)
            .rev()
            .find(|&row| !self.loaded(row))
            .filter(|row| few(drawn.start - 1 - row));
        match (before, after) {
            (Some(row), after) if after.is_none_or(|a| drawn.start - 1 - row < a - drawn.end) => {
                // Up to the rows that are there, or an answer cut short would
                // leave a gap: a server cuts at the end.
                let far = (wanted.start..row).rev().find(|&row| self.loaded(row));
                let far = far.map_or(wanted.start, |row| row + 1);
                let most = self.most.unwrap_or(u64::MAX);
                Some(ask(far.max((row + 1).saturating_sub(most))..row + 1, row))
            }
            (_, Some(row)) => Some(ask(until(row), row)),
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

        // The rows it can have, before those not worth holding go.
        let sent = window.rows.len() as u64;
        let there = clip(ask.rows.clone(), 0..window.count);
        let short = window.first == there.start && (1..there.end - there.start).contains(&sent);
        let learned = short && self.most.is_none_or(|most| sent < most);
        if learned {
            self.most = Some(sent);
        } else if self.most.is_some_and(|most| sent > most) {
            self.most = None;
        }

        let new = window.first..window.first.saturating_add(sent).min(window.count);
        if kind == RequestKind::Open {
            // The rows of the older list go, unless this answer is a failure.
            let drawn = self.drawn();
            if overlap(&new, &drawn) || !overlap(&ask.rows, &drawn) {
                self.cut(0);
                self.best = 0;
            }
        }
        let useful = self.store(window.first, window.rows, new);
        self.judge(kind, &ask, useful, learned)
    }

    /// Whether the store asks on at once after an answer, or takes it for a
    /// failure and pauses. The module's docs say why this ends.
    fn judge(&mut self, kind: RequestKind, ask: &Ask<K>, useful: bool, learned: bool) -> bool {
        let next = self.need();
        let loaded = self.held.iter().filter(|slot| slot.loaded()).count();
        if next.is_none() || useful && loaded > self.best {
            self.best = self.best.max(loaded);
            self.failures = 0;
            self.error = None;
            return true;
        }
        // Rows were missing that this request asked for, and still are.
        let same = next.is_some_and(|next| overlap(&next.rows, &ask.rows));
        if self.excuses == 0 || same && !useful && !learned {
            self.retry(kind, NOTHING_NEW.to_owned());
            return false;
        }
        self.excuses -= 1;
        true
    }

    fn retry(&mut self, kind: RequestKind, why: String) {
        if kind == RequestKind::Open {
            self.list = None;
        }
        self.outbox = None;
        self.failures = self.failures.saturating_add(1);
        self.error = Some(why);
        self.turn = Turn::Pause(None);
    }

    fn stop(&mut self, why: String) {
        self.outbox = None;
        self.error = Some(why);
        self.turn = Turn::Stopped;
    }

    /// The view or the list is another one: what the answers brought so far
    /// is no measure for the next ones.
    fn fresh_start(&mut self) {
        self.best = 0;
        self.excuses = EXCUSES;
    }
}

/// The place of the view.
impl<T, K: Clone + Eq + Hash> RemoteRows<T, K> {
    fn go(&mut self, goal: Goal<K>) {
        self.key_not_found = false;
        self.goal = Some(goal);
        self.fresh_start();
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
        self.fresh_start();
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
    fn keep_in_list(&mut self) -> bool {
        let Some(count) = self.count else {
            return false;
        };
        // Only by a whole row: the table's place at the end may differ from
        // this one by a rounding.
        let last = count.saturating_sub(self.view.screen_rows.floor() as u64);
        let moves = self.view.first > last;
        if moves {
            self.view_at(count.saturating_sub(self.screen()));
            self.sample = None;
        }
        moves
    }

    fn set_count(&mut self, count: u64) {
        self.count = Some(count);
        self.cut(count);
        self.reach_goal();
        if self.keep_in_list() {
            self.trim();
            // What is left near the new place is what has to be beaten.
            self.best = self.held.iter().filter(|slot| slot.loaded()).count();
        }
    }
}

/// The held range.
impl<T, K: Clone + Eq + Hash> RemoteRows<T, K> {
    /// Drops the rows from `index` on.
    fn cut(&mut self, index: u64) {
        while self.held_range().end > index && !self.held.is_empty() {
            let last = self.held_range().end - 1;
            let slot = self.held.pop_back();
            self.release(last, slot);
        }
    }

    /// Drops the rows not worth holding.
    fn trim(&mut self) {
        let wanted = self.wanted();
        self.cut(wanted.end);
        while self.start < wanted.start && !self.held.is_empty() {
            let slot = self.held.pop_front();
            self.release(self.start, slot);
            self.start += 1;
        }
    }

    /// A row left the held range; the one that has the focus is kept.
    fn release(&mut self, index: u64, slot: Option<Slot<T, K>>) {
        let Some(Slot::Row(key, row)) = slot else {
            return;
        };
        self.places.remove(&key);
        if self.view.focus.as_ref() == Some(&key) {
            self.focused = Some(Focused { index, key, row });
        }
    }

    /// Stores the rows of an answer, which are at `new` and begin at `first`, as
    /// far as they are worth it. Whether they brought a row that was missing
    /// on the screen or next to the held ones.
    fn store(&mut self, first: u64, rows: Vec<(K, T)>, new: Range<u64>) -> bool {
        self.trim();
        let new = clip(new, self.wanted());
        let drawn = self.drawn();
        let held = self.held_range();
        let mut takes = !new.is_empty();
        let mut joins = false;
        if takes && !self.held.is_empty() {
            joins = new.start <= held.end && held.start <= new.end;
            if !joins {
                // Two ranges and room for one: that with more of the screen.
                let here = clip(new.clone(), drawn.clone());
                let there = clip(held, drawn.clone()).filter(|&row| self.loaded(row));
                takes = here.end - here.start > there.count() as u64;
                if takes {
                    self.cut(0);
                }
            }
        }
        if !takes {
            for (index, (key, row)) in (first..=u64::MAX).zip(rows) {
                self.refresh_focused(index, key, row);
            }
            return false;
        }
        if self.held.is_empty() {
            self.start = new.start;
        }
        while self.start > new.start {
            self.start -= 1;
            self.held.push_front(Slot::Missing);
        }
        while self.held_range().end < new.end {
            self.held.push_back(Slot::Missing);
        }
        let mut filled = Vec::new();
        for (index, (key, row)) in (first..=u64::MAX).zip(rows) {
            if !new.contains(&index) {
                self.refresh_focused(index, key, row);
                continue;
            }
            if !self.loaded(index) {
                filled.push(index);
            }
            self.put(index, key, row, new.clone());
        }
        // A key that came twice may have emptied its first place again.
        (filled.into_iter()).any(|row| self.loaded(row) && (joins || drawn.contains(&row)))
    }

    /// New contents for the focused row, from rows that are not held.
    fn refresh_focused(&mut self, index: u64, key: K, row: T) {
        if self.focused.as_ref().is_some_and(|f| f.key == key) {
            self.focused = Some(Focused { index, key, row });
        }
    }

    /// Puts a row at a held index. A key is held once: at its new index.
    /// `answer` is where the rows are that came with this one.
    fn put(&mut self, index: u64, key: K, row: T, answer: Range<u64>) {
        let at = |index: u64| to_usize(index - self.start);
        let here = at(index);
        if let Some(&old) = self.places.get(&key).filter(|&&old| old != index) {
            // This place was read again as its key had moved, and now the key
            // is back: the server has it twice. Without this the two places
            // would take it from each other for ever.
            let twice = answer.contains(&old) || matches!(self.held[here], Slot::Moved);
            let old = at(old);
            self.held[old] = if twice { Slot::Double } else { Slot::Moved };
        }
        self.places.remove(&key);
        let before = std::mem::replace(&mut self.held[here], Slot::Missing);
        // The row before with the same key was found by its place only.
        if !matches!(&before, Slot::Row(old, _) if *old == key) {
            self.release(index, Some(before));
        }
        if self.focused.as_ref().is_some_and(|f| f.key == key) {
            self.focused = None;
        }
        self.places.insert(key.clone(), index);
        self.held[here] = Slot::Row(key, row);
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
