//! What goes between a store and the server.

use super::to_usize;
use std::sync::atomic::{AtomicU64, Ordering};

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

impl ListId {
    pub(super) fn next() -> Self {
        Self(next_id())
    }
}

/// One request of a [`RemoteRows`](super::RemoteRows); its answer names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RequestId(u64);

impl RequestId {
    pub(super) fn next() -> Self {
        Self(next_id())
    }
}

/// Whether a request starts a list or reads on in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RequestKind {
    /// Run the query anew: the first request, that after
    /// [`reset`](super::RemoteRows::reset) or [`reopen`](super::RemoteRows::reopen), and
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
    /// The row with this key; only after [`RemoteRows::anchor_by_key`](super::RemoteRows::anchor_by_key).
    Key {
        /// The row's key.
        key: K,
        /// Where the row was last, for a server that cannot find it.
        index: Option<u64>,
    },
}

/// Rows a [`RemoteRows`](super::RemoteRows) asks for: the anchor row, `before` rows before it and
/// `after` rows after it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RowRequest<K = String> {
    /// The list the request belongs to.
    pub list: ListId,
    /// Goes back with [`RemoteRows::answer`](super::RemoteRows::answer) or [`RemoteRows::fail`](super::RemoteRows::fail).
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
    /// The rows in the whole list now. Not looked at without `stale_from`, as
    /// then it is the same as before. So a row added at the end needs
    /// `stale_from` too.
    pub count: u64,
    /// From this index on rows may have moved. For rows added at the end it is
    /// the index of the first new one. `None` when only the contents of `rows`
    /// changed.
    pub stale_from: Option<u64>,
    /// Rows with their new contents: index, key, row.
    pub rows: Vec<(u64, K, T)>,
}

/// Why a request brought no rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowFailure {
    /// Worth another try, which the store makes after a pause. Not for a key
    /// that is gone: answer that with [`RowWindow::anchor`] `None`, else blank
    /// rows may stay blank and old rows old, with this error, while the store
    /// asks again after 1, 2, 4, up to 30 seconds.
    Retry(String),
    /// No use in trying again: the store asks nothing more until
    /// [`reset`](super::RemoteRows::reset) or [`reopen`](super::RemoteRows::reopen).
    Final(String),
}
