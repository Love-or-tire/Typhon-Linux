//! Offline command queue and reconnect backoff for Typhon control daemons.
//!
//! Std-only, no I/O. The daemon owns the transport (D-Bus, socket, ...) and
//! feeds events into [`Link`]; `Link` tells it what to do next.
//!
//! Model:
//! - Commands submitted while disconnected are queued FIFO, bounded by
//!   `max_len` and `max_age`. When full, the oldest entry is dropped and
//!   reported in [`Outcome::Dropped`].
//! - Reconnect uses exponential backoff `base * 2^attempt`, capped at `max`.
//!   The jitter is supplied by the caller so the logic stays deterministic.
//! - On connect, queued commands are flushed in submission order. A send
//!   failure stops the flush and puts the failed command back at the front.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backoff {
    pub base: Duration,
    pub max: Duration,
}

impl Backoff {
    /// Delay before reconnect attempt number `attempt` (0-based).
    pub fn delay(&self, attempt: u32) -> Duration {
        let factor = 1u32.checked_shl(attempt.min(31)).unwrap_or(u32::MAX);
        let d = self.base.checked_mul(factor).unwrap_or(self.max);
        d.min(self.max)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Queued<T> {
    pub at: Instant,
    pub attempts: u32,
    pub item: T,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome<T> {
    Queued,
    /// Queue was full or the entry was too old; the returned item was dropped.
    Dropped(T),
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum State {
    Disconnected,
    Connected,
}

/// What the daemon should do after an event.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    /// Try to connect again after this delay.
    ReconnectIn(Duration),
    /// Nothing to do.
    Idle,
}

pub struct Link<T> {
    state: State,
    queue: VecDeque<Queued<T>>,
    max_len: usize,
    max_age: Duration,
    backoff: Backoff,
    attempt: u32,
}

impl<T> Link<T> {
    pub fn new(max_len: usize, max_age: Duration, backoff: Backoff) -> Self {
        Self {
            state: State::Disconnected,
            queue: VecDeque::new(),
            max_len: max_len.max(1),
            max_age,
            backoff,
            attempt: 0,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    /// Submit a command. While connected the caller should send it directly;
    /// this method only queues. Returns `Dropped` if the queue had to shed an entry.
    pub fn enqueue(&mut self, item: T, now: Instant) -> Outcome<T> {
        let mut dropped = None;
        self.expire(now);
        if self.queue.len() >= self.max_len {
            // Shed the oldest entry to keep the newest intent.
            dropped = self.queue.pop_front().map(|q| q.item);
        }
        self.queue.push_back(Queued {
            at: now,
            attempts: 0,
            item,
        });
        match dropped {
            Some(old) => Outcome::Dropped(old),
            None => Outcome::Queued,
        }
    }

    /// Remove entries older than `max_age`. Returns how many were removed.
    pub fn expire(&mut self, now: Instant) -> usize {
        let before = self.queue.len();
        let max_age = self.max_age;
        self.queue
            .retain(|q| now.saturating_duration_since(q.at) <= max_age);
        before - self.queue.len()
    }

    /// Transport connected. Resets backoff and returns the first queued
    /// command to send, if any. Call [`Link::flushed`] after each send.
    pub fn on_connected(&mut self) -> Option<&T> {
        self.state = State::Connected;
        self.attempt = 0;
        self.queue.front().map(|q| &q.item)
    }

    /// The front command was sent successfully. Returns the next one to send.
    pub fn flushed(&mut self) -> Option<&T> {
        if self.state != State::Connected {
            return None;
        }
        self.queue.pop_front();
        self.queue.front().map(|q| &q.item)
    }

    /// The front command failed to send. It stays at the front for retry, and the
    /// link is considered disconnected.
    pub fn send_failed(&mut self) -> Action {
        self.state = State::Disconnected;
        if let Some(front) = self.queue.front_mut() {
            front.attempts += 1;
        }
        self.schedule()
    }

    /// Transport dropped or a connect attempt failed.
    pub fn on_disconnected(&mut self) -> Action {
        self.state = State::Disconnected;
        self.schedule()
    }

    fn schedule(&mut self) -> Action {
        let delay = self.backoff.delay(self.attempt);
        self.attempt = self.attempt.saturating_add(1);
        Action::ReconnectIn(delay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(max_len: usize, max_age_s: u64) -> Link<&'static str> {
        Link::new(
            max_len,
            Duration::from_secs(max_age_s),
            Backoff {
                base: Duration::from_secs(1),
                max: Duration::from_secs(8),
            },
        )
    }

    #[test]
    fn backoff_doubles_and_caps() {
        let b = Backoff {
            base: Duration::from_secs(1),
            max: Duration::from_secs(8),
        };
        let got: Vec<u64> = (0..6).map(|a| b.delay(a).as_secs()).collect();
        assert_eq!(got, vec![1, 2, 4, 8, 8, 8]);
        assert_eq!(b.delay(u32::MAX).as_secs(), 8);
    }

    #[test]
    fn flush_in_order_on_connect() {
        let t0 = Instant::now();
        let mut l = link(10, 600);
        assert_eq!(l.enqueue("a", t0), Outcome::Queued);
        assert_eq!(l.enqueue("b", t0), Outcome::Queued);
        assert_eq!(l.on_connected(), Some(&"a"));
        assert_eq!(l.flushed(), Some(&"b"));
        assert_eq!(l.flushed(), None);
        assert_eq!(l.pending(), 0);
        assert_eq!(l.state(), State::Connected);
    }

    #[test]
    fn full_queue_drops_oldest() {
        let t0 = Instant::now();
        let mut l = link(2, 600);
        l.enqueue("a", t0);
        l.enqueue("b", t0);
        assert_eq!(l.enqueue("c", t0), Outcome::Dropped("a"));
        assert_eq!(l.on_connected(), Some(&"b"));
        assert_eq!(l.flushed(), Some(&"c"));
    }

    #[test]
    fn stale_entries_expire() {
        let t0 = Instant::now();
        let mut l = link(10, 30);
        l.enqueue("old", t0);
        let later = t0 + Duration::from_secs(31);
        l.enqueue("new", later);
        assert_eq!(l.pending(), 1);
        assert_eq!(l.on_connected(), Some(&"new"));
    }

    #[test]
    fn send_failure_keeps_command_and_backs_off() {
        let t0 = Instant::now();
        let mut l = link(10, 600);
        l.enqueue("a", t0);
        l.enqueue("b", t0);
        l.on_connected();
        assert_eq!(l.send_failed(), Action::ReconnectIn(Duration::from_secs(1)));
        assert_eq!(l.pending(), 2);
        assert_eq!(l.state(), State::Disconnected);
        assert_eq!(l.flushed(), None, "no flush while disconnected");
        assert_eq!(
            l.on_disconnected(),
            Action::ReconnectIn(Duration::from_secs(2))
        );
        assert_eq!(
            l.on_connected(),
            Some(&"a"),
            "failed command is retried first"
        );
    }

    #[test]
    fn backoff_resets_after_successful_connect() {
        let mut l = link(10, 600);
        l.on_disconnected();
        l.on_disconnected();
        assert_eq!(l.on_connected(), None);
        assert_eq!(
            l.on_disconnected(),
            Action::ReconnectIn(Duration::from_secs(1))
        );
    }
}
