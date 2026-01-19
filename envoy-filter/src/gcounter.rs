use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A G-Counter (Grow-only Counter) CRDT.
///
/// Each node maintains its own count, and the total is the sum across all nodes.
/// Merging takes the max of each node's count, which is conflict-free.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GCounter {
    /// Map of node_id -> count for this node's contributions
    counts: HashMap<String, u64>,
}

impl GCounter {
    pub fn new() -> Self {
        Self {
            counts: HashMap::new(),
        }
    }

    /// Increment the counter for a specific node
    pub fn increment(&mut self, node_id: &str) {
        *self.counts.entry(node_id.to_string()).or_insert(0) += 1;
    }

    /// Get the total count across all nodes
    pub fn value(&self) -> u64 {
        self.counts.values().sum()
    }

    /// Get the count for a specific node (used in tests)
    #[cfg(test)]
    pub fn node_value(&self, node_id: &str) -> u64 {
        self.counts.get(node_id).copied().unwrap_or(0)
    }

    /// Merge another G-Counter into this one (take max per node)
    pub fn merge(&mut self, other: &GCounter) {
        for (node_id, &count) in &other.counts {
            let entry = self.counts.entry(node_id.clone()).or_insert(0);
            *entry = (*entry).max(count);
        }
    }

}

impl Default for GCounter {
    fn default() -> Self {
        Self::new()
    }
}

/// Time-windowed rate limit entry using G-Counter
#[derive(Debug)]
pub struct WindowedCounter {
    /// The G-Counter for the current window
    counter: GCounter,
    /// When this window started
    window_start: Instant,
    /// Duration of each window
    window_duration: Duration,
}

impl WindowedCounter {
    pub fn new(window_duration: Duration) -> Self {
        Self {
            counter: GCounter::new(),
            window_start: Instant::now(),
            window_duration,
        }
    }

    /// Check if the window has expired and reset if needed.
    /// Returns true if the window was reset.
    pub fn maybe_reset(&mut self) -> bool {
        if self.window_start.elapsed() >= self.window_duration {
            self.counter = GCounter::new();
            self.window_start = Instant::now();
            true
        } else {
            false
        }
    }

    /// Increment and return the new total
    pub fn increment(&mut self, node_id: &str) -> u64 {
        self.maybe_reset();
        self.counter.increment(node_id);
        self.counter.value()
    }

    /// Get current count without incrementing
    pub fn value(&self) -> u64 {
        self.counter.value()
    }

    /// Merge in counts from another node
    pub fn merge(&mut self, other: &GCounter) {
        // Don't merge if window has expired - start fresh
        if !self.maybe_reset() {
            self.counter.merge(other);
        }
    }

    /// Get the underlying counter for gossip
    pub fn counter(&self) -> &GCounter {
        &self.counter
    }

    /// Time remaining in current window
    pub fn time_remaining(&self) -> Duration {
        self.window_duration
            .saturating_sub(self.window_start.elapsed())
    }
}

/// Thread-safe rate limit state for a single user
pub type UserRateLimit = Arc<RwLock<WindowedCounter>>;

/// Collection of rate limits keyed by user ID
#[derive(Debug)]
pub struct RateLimitState {
    /// User ID -> windowed counter
    users: RwLock<HashMap<String, UserRateLimit>>,
    /// Window duration for new entries
    window_duration: Duration,
    /// Our node ID
    node_id: String,
}

impl RateLimitState {
    pub fn new(node_id: String, window_duration: Duration) -> Self {
        Self {
            users: RwLock::new(HashMap::new()),
            window_duration,
            node_id,
        }
    }

    /// Increment the counter for a user and return the new total.
    /// Creates a new entry if the user doesn't exist.
    pub fn increment(&self, user_id: &str) -> u64 {
        let counter = self.get_or_create_counter(user_id);
        let mut guard = counter.write();
        guard.increment(&self.node_id);
        guard.value()
    }

    /// Get current count for a user
    pub fn get_count(&self, user_id: &str) -> u64 {
        let users = self.users.read();
        users
            .get(user_id)
            .map(|c| c.read().value())
            .unwrap_or(0)
    }

    /// Merge gossip data from another node
    pub fn merge_gossip(&self, user_id: &str, counter: &GCounter) {
        let user_counter = self.get_or_create_counter(user_id);
        user_counter.write().merge(counter);
    }

    /// Get or create a counter for a user
    fn get_or_create_counter(&self, user_id: &str) -> UserRateLimit {
        // Fast path: check if exists
        {
            let users = self.users.read();
            if let Some(counter) = users.get(user_id) {
                return counter.clone();
            }
        }

        // Slow path: create new entry
        let mut users = self.users.write();
        users
            .entry(user_id.to_string())
            .or_insert_with(|| Arc::new(RwLock::new(WindowedCounter::new(self.window_duration))))
            .clone()
    }

    /// Get all user counters for gossip (returns user_id -> GCounter snapshot)
    pub fn snapshot_for_gossip(&self) -> HashMap<String, GCounter> {
        let users = self.users.read();
        users
            .iter()
            .map(|(user_id, counter)| {
                let counter = counter.read();
                (user_id.clone(), counter.counter().clone())
            })
            .collect()
    }

    /// Clean up expired entries (call periodically)
    pub fn cleanup_expired(&self) {
        let mut users = self.users.write();
        users.retain(|_, counter| {
            let counter = counter.read();
            // Keep if window hasn't expired or has recent activity
            counter.time_remaining() > Duration::ZERO || counter.value() > 0
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gcounter_increment() {
        let mut counter = GCounter::new();
        counter.increment("node-1");
        counter.increment("node-1");
        counter.increment("node-2");

        assert_eq!(counter.value(), 3);
        assert_eq!(counter.node_value("node-1"), 2);
        assert_eq!(counter.node_value("node-2"), 1);
    }

    #[test]
    fn test_gcounter_merge() {
        let mut counter1 = GCounter::new();
        counter1.increment("node-1");
        counter1.increment("node-1");

        let mut counter2 = GCounter::new();
        counter2.increment("node-1"); // Lower than counter1
        counter2.increment("node-2");
        counter2.increment("node-2");

        counter1.merge(&counter2);

        // Should take max: node-1=2, node-2=2
        assert_eq!(counter1.value(), 4);
        assert_eq!(counter1.node_value("node-1"), 2);
        assert_eq!(counter1.node_value("node-2"), 2);
    }

    #[test]
    fn test_gcounter_merge_is_commutative() {
        let mut a = GCounter::new();
        a.increment("node-1");
        a.increment("node-1");

        let mut b = GCounter::new();
        b.increment("node-2");

        let mut a_merge_b = a.clone();
        a_merge_b.merge(&b);

        let mut b_merge_a = b.clone();
        b_merge_a.merge(&a);

        assert_eq!(a_merge_b.value(), b_merge_a.value());
    }

    #[test]
    fn test_rate_limit_state() {
        let state = RateLimitState::new("node-1".to_string(), Duration::from_secs(60));

        assert_eq!(state.increment("user-a"), 1);
        assert_eq!(state.increment("user-a"), 2);
        assert_eq!(state.increment("user-b"), 1);

        assert_eq!(state.get_count("user-a"), 2);
        assert_eq!(state.get_count("user-b"), 1);
        assert_eq!(state.get_count("user-c"), 0);
    }

    #[test]
    fn test_merge_gossip() {
        let state = RateLimitState::new("node-1".to_string(), Duration::from_secs(60));
        state.increment("user-a"); // node-1: 1

        let mut remote_counter = GCounter::new();
        remote_counter.increment("node-2");
        remote_counter.increment("node-2");

        state.merge_gossip("user-a", &remote_counter);

        // Should now be 3: node-1=1, node-2=2
        assert_eq!(state.get_count("user-a"), 3);
    }
}
