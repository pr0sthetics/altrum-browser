//! Correlation between find-in-page requests and WebKit's asynchronous answers.
//!
//! WebKitGTK's `FindController` does not tag its `found-text` /
//! `failed-to-find-text` signals with the call that produced them. Measured
//! against WebKitGTK 2.54.5: every `search`, `search_next`, `search_previous`
//! and clear call emits exactly one terminal signal, in issue order (FIFO),
//! and counting can take seconds on large documents. A signal that arrives
//! late is therefore attributed to the *oldest* unanswered call, and only the
//! answer to the currently awaited call may change what the UI shows.
//!
//! Request identifiers therefore must stay unique for as long as the WebView
//! that answers them exists, not merely for the lifetime of one find overlay.
//! [`RequestIds`] is the process-wide monotonic allocator shared by every
//! [`FindSession`] and every `browser::FindQueue`; a session that is closed
//! and reopened, or a tab that is left and revisited, can never reuse an
//! identifier that is still somewhere in a WebView's FIFO.
//!
//! [`FindSession`] is the pure state machine for that bookkeeping; this module
//! knows nothing about GTK or WebKit.

use std::cell::Cell;
use std::rc::Rc;

/// Upper bound on matches counted per query. When it is reached WebKit reports
/// `u32::MAX`; the UI treats this value as "cap or more".
pub const FIND_MATCH_CAP: usize = 10_000;

/// Longest query accepted from the find field, in characters. Mirrors the
/// slice the UI applies; the app enforces it again before calling the engine.
pub const FIND_QUERY_MAX: usize = 256;

/// Allocator for find request identifiers, shared by cloning. Identifiers are
/// never issued twice by the same allocator, and every `FindQueue` in the
/// process validates that its entries come from the same monotonically
/// increasing sequence.
#[derive(Clone, Debug)]
pub struct RequestIds {
    next: Rc<Cell<u64>>,
}

impl Default for RequestIds {
    fn default() -> Self {
        Self::new()
    }
}

impl RequestIds {
    /// First identifier is 1; 0 is never issued.
    pub fn new() -> Self {
        Self {
            next: Rc::new(Cell::new(1)),
        }
    }

    /// Allocate the next identifier. Exhausting a `u64` is not reachable in
    /// practice (one call per keystroke for millennia); failing loudly beats
    /// silently reusing an identifier that a WebView might still answer.
    pub fn issue(&self) -> u64 {
        let id = self.next.get();
        let next = id.checked_add(1).expect("find request id space exhausted");
        self.next.set(next);
        id
    }
}

#[derive(Clone, Debug)]
pub struct FindSession {
    query: String,
    matches: usize,
    pending: bool,
    ids: RequestIds,
    /// Sequence number of the call whose answer we are waiting for, if any.
    awaiting: Option<u64>,
}

impl FindSession {
    /// `ids` must be the same allocator the WebView's `FindQueue` validates
    /// against (the app keeps one for its whole lifetime).
    pub fn new(ids: RequestIds) -> Self {
        Self {
            query: String::new(),
            matches: 0,
            pending: false,
            ids,
            awaiting: None,
        }
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn matches(&self) -> usize {
        self.matches
    }

    /// True until the engine has answered the newest query for the current
    /// document (or while a new document is loading and the query will be
    /// re-run). The UI shows "searching…" instead of a stale count.
    pub fn pending(&self) -> bool {
        self.pending
    }

    /// Sequence number whose answer would currently be accepted.
    pub fn awaiting(&self) -> Option<u64> {
        self.awaiting
    }

    fn reserve(&mut self) -> u64 {
        self.ids.issue()
    }

    /// Set a new query (an empty query clears). Returns the sequence number of
    /// the controller call the caller must issue. Any answer still in flight
    /// for an older call is invalidated.
    pub fn update(&mut self, query: &str) -> u64 {
        self.query = query.to_string();
        self.matches = 0;
        let seq = self.reserve();
        if query.is_empty() {
            self.pending = false;
            self.awaiting = None;
        } else {
            self.pending = true;
            self.awaiting = Some(seq);
        }
        seq
    }

    /// Sequence number for a `search_next` / `search_previous` call. The count
    /// and pending state do not change; the step's own signal is expected and
    /// must not be mistaken for an answer to a different call.
    pub fn step(&mut self) -> u64 {
        self.reserve()
    }

    /// A new document started loading in the view. Outstanding answers can no
    /// longer describe what is on screen: burn the next sequence number so
    /// none of them can be accepted, clear the count and (if a query is set)
    /// keep showing "searching…" until [`rerun`](Self::rerun) is answered.
    pub fn navigation_started(&mut self) {
        let _ = self.reserve();
        self.awaiting = None;
        self.matches = 0;
        self.pending = !self.query.is_empty();
    }

    /// The new document finished loading. Returns the sequence number for the
    /// re-run call when the query is non-empty and must be searched again.
    pub fn rerun(&mut self) -> Option<u64> {
        if self.query.is_empty() {
            self.pending = false;
            self.awaiting = None;
            return None;
        }
        let seq = self.reserve();
        self.awaiting = Some(seq);
        self.pending = true;
        self.matches = 0;
        Some(seq)
    }

    /// The WebView's engine process died (or was reset): every answer still in
    /// flight is lost for good. Keep the query but stop waiting for an answer
    /// that can never arrive; the reload's load-finished event re-runs the
    /// query through [`rerun`](Self::rerun) with a fresh identifier.
    pub fn engine_reset(&mut self) {
        self.awaiting = None;
        self.matches = 0;
        self.pending = !self.query.is_empty();
    }

    /// Feed an engine answer. Returns true only when it belongs to the call we
    /// are waiting for (anything older is stale and ignored).
    pub fn apply(&mut self, seq: u64, count: usize) -> bool {
        if self.awaiting != Some(seq) {
            return false;
        }
        self.awaiting = None;
        self.pending = false;
        self.matches = count.min(FIND_MATCH_CAP);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> FindSession {
        FindSession::new(RequestIds::new())
    }

    #[test]
    fn first_query_is_pending_until_its_answer_arrives() {
        let mut find = session();
        let seq = find.update("alpha");
        assert_eq!(find.query(), "alpha");
        assert!(find.pending());
        assert_eq!(find.matches(), 0);
        assert_eq!(find.awaiting(), Some(seq));
        assert!(find.apply(seq, 4));
        assert!(!find.pending());
        assert_eq!(find.matches(), 4);
        assert_eq!(find.awaiting(), None);
        // A duplicate answer for the same call is ignored.
        assert!(!find.apply(seq, 9));
        assert_eq!(find.matches(), 4);
    }

    #[test]
    fn stale_answer_cannot_overwrite_a_newer_query() {
        let mut find = session();
        let slow = find.update("zed");
        let fast = find.update("beta");
        assert_eq!(find.query(), "beta");
        // The slow query answers first (FIFO): stale, must not be shown.
        assert!(!find.apply(slow, FIND_MATCH_CAP));
        assert!(find.pending());
        assert_eq!(find.matches(), 0);
        // Then the answer for the current query arrives.
        assert!(find.apply(fast, 2));
        assert!(!find.pending());
        assert_eq!(find.matches(), 2);
    }

    #[test]
    fn clearing_invalidates_pending_results() {
        let mut find = session();
        let slow = find.update("zed");
        let clear = find.update("");
        assert_eq!(find.query(), "");
        assert!(!find.pending());
        assert_eq!(find.matches(), 0);
        // The search started before the clear may still answer: ignored.
        assert!(!find.apply(slow, 500));
        assert_eq!(find.matches(), 0);
        // The clear itself may report "failed to find": also ignored.
        assert!(!find.apply(clear, 0));
        assert_eq!(find.matches(), 0);
    }

    #[test]
    fn repeated_identical_queries_each_wait_for_their_own_answer() {
        let mut find = session();
        let first = find.update("alpha");
        assert!(find.apply(first, 4));
        let second = find.update("alpha");
        assert_ne!(first, second);
        assert!(find.pending());
        assert_eq!(find.matches(), 0);
        assert!(
            !find.apply(first, 4),
            "old answer for the same text is still stale"
        );
        assert!(find.apply(second, 4));
    }

    #[test]
    fn step_signals_do_not_consume_the_pending_answer() {
        let mut find = session();
        let query = find.update("alpha");
        let next = find.step();
        let prev = find.step();
        assert!(next != query && prev != next);
        // Next/previous answers report the total count; they are not the
        // awaited query answer and must not clear the pending state.
        assert!(!find.apply(next, 4));
        assert!(!find.apply(prev, 4));
        assert!(find.pending());
        assert!(find.apply(query, 4));
        assert!(!find.pending());
        // After settling, a later step answer leaves the count alone.
        let later = find.step();
        assert!(!find.apply(later, 4));
        assert_eq!(find.matches(), 4);
    }

    #[test]
    fn navigation_resets_count_and_reruns_query_only_after_load_finishes() {
        let mut find = session();
        let old = find.update("alpha");
        assert!(find.apply(old, 7));
        assert_eq!(find.matches(), 7);

        find.navigation_started();
        assert_eq!(find.matches(), 0);
        assert!(
            find.pending(),
            "non-empty query stays pending across navigation"
        );
        assert_eq!(find.awaiting(), None);
        // A late answer from the previous document is ignored.
        assert!(!find.apply(old, 7));
        assert_eq!(find.matches(), 0);

        let rerun = find.rerun().expect("non-empty query is re-run");
        assert_eq!(find.awaiting(), Some(rerun));
        assert!(find.apply(rerun, 3));
        assert_eq!(find.matches(), 3);
        assert!(!find.pending());
    }

    #[test]
    fn navigation_with_in_flight_query_invalidates_the_old_answer() {
        let mut find = session();
        let in_flight = find.update("zed");
        find.navigation_started();
        // The old document's slow answer arrives while the new one loads.
        assert!(!find.apply(in_flight, FIND_MATCH_CAP));
        assert!(find.pending());
        assert_eq!(find.matches(), 0);
        let rerun = find.rerun().unwrap();
        assert!(find.apply(rerun, 1));
    }

    #[test]
    fn navigation_with_empty_query_does_not_rerun() {
        let mut find = session();
        let _ = find.update("alpha");
        let _ = find.update("");
        find.navigation_started();
        assert!(!find.pending());
        assert_eq!(find.rerun(), None);
        assert!(!find.pending());
    }

    #[test]
    fn counts_are_capped_at_the_engine_limit() {
        let mut find = session();
        let seq = find.update("zed");
        assert!(find.apply(seq, u32::MAX as usize));
        assert_eq!(find.matches(), FIND_MATCH_CAP);
        let seq = find.update("zed");
        assert!(find.apply(seq, 50_000));
        assert_eq!(find.matches(), FIND_MATCH_CAP);
    }

    #[test]
    fn sequence_numbers_are_never_reused() {
        let mut find = session();
        let mut seen = std::collections::HashSet::new();
        for _ in 0..50 {
            let a = find.update("alpha");
            let b = find.step();
            find.navigation_started();
            let c = find.rerun().unwrap();
            for seq in [a, b, c] {
                assert!(seen.insert(seq), "sequence number {seq} was reused");
            }
            assert!(find.apply(c, 1));
        }
    }

    #[test]
    fn a_new_session_sharing_the_clock_cannot_accept_the_previous_sessions_answer() {
        // Regression: the old implementation restarted sequence numbers at 1
        // for every new session while the WebView's FindQueue survived the
        // session. Reopening the overlay immediately reused id 1, so the
        // answer still queued for the previous session was applied to the new
        // one.
        let ids = RequestIds::new();
        let mut old = FindSession::new(ids.clone());
        let old_seq = old.update("zed");
        drop(old); // overlay closed; the clear call is still in the queue

        let mut new = FindSession::new(ids.clone());
        let new_seq = new.update("zed");
        assert_ne!(
            old_seq, new_seq,
            "a new session must not reuse an id the WebView may still answer"
        );
        assert!(!new.apply(old_seq, 0), "the old session's answer is stale");
        assert!(new.pending());
        assert_eq!(new.matches(), 0);
        assert!(new.apply(new_seq, 3));
        assert_eq!(new.matches(), 3);
        assert!(!new.pending());
    }

    #[test]
    fn switching_tabs_and_returning_never_reuses_request_ids() {
        let ids = RequestIds::new();
        let mut seen = std::collections::HashSet::new();
        for _ in 0..25 {
            // Tab A: open, search, leave the tab while the answer is pending.
            let mut a = FindSession::new(ids.clone());
            let seq_a = a.update("alpha");
            assert!(seen.insert(seq_a));
            // Tab B: open, search, close, reopen, step, navigate.
            let mut b = FindSession::new(ids.clone());
            let seq_b = b.update("beta");
            let step_b = b.step();
            let nav_b = b.rerun().unwrap();
            let clear_b = b.update("");
            for seq in [seq_b, step_b, nav_b, clear_b] {
                assert!(seen.insert(seq), "request id {seq} was reused");
            }
            drop(a);
            drop(b);
        }
    }

    #[test]
    fn clear_and_replace_queries_rapidly_keep_each_answer_distinct() {
        let ids = RequestIds::new();
        let mut find = FindSession::new(ids.clone());
        let slow = find.update("ze");
        let clear = find.update("");
        let replaced = find.update("beta");
        assert!(slow != clear && clear != replaced && slow != replaced);
        // Delayed answers arrive in FIFO order for the earlier calls.
        assert!(!find.apply(slow, 8));
        assert!(!find.apply(clear, 0));
        assert!(find.pending());
        assert!(find.apply(replaced, 2));
        assert_eq!(find.matches(), 2);
        // A duplicated answer after the queue has drained is ignored.
        assert!(!find.apply(replaced, 7));
        assert_eq!(find.matches(), 2);
    }

    #[test]
    fn engine_reset_drops_pending_answers_until_the_query_is_rerun() {
        let mut find = session();
        let lost = find.update("alpha");
        assert!(find.apply(lost, 5));
        let lost = find.update("beta");
        find.engine_reset();
        assert_eq!(find.query(), "beta");
        assert!(find.pending());
        assert_eq!(find.matches(), 0);
        assert_eq!(find.awaiting(), None);
        assert!(!find.apply(lost, 9), "answer from the dead engine is stale");
        let rerun = find.rerun().unwrap();
        assert_ne!(rerun, lost);
        assert!(find.apply(rerun, 1));
        assert_eq!(find.matches(), 1);
    }

    #[test]
    fn request_ids_are_unique_across_clones_and_start_at_one() {
        let ids = RequestIds::new();
        let other = ids.clone();
        let first = ids.issue();
        assert_eq!(first, 1);
        assert_eq!(other.issue(), 2);
        assert_eq!(ids.issue(), 3);
    }
}
