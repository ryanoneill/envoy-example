use crate::gcounter::{GCounter, RateLimitState};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::Arc;
use thiserror::Error;
use tokio::net::UdpSocket;

/// Maximum size of a gossip message (UDP payload)
const MAX_MESSAGE_SIZE: usize = 65507;

/// Maximum number of user entries per gossip message to avoid exceeding UDP limits
const MAX_USERS_PER_MESSAGE: usize = 100;

#[derive(Debug, Error)]
pub enum GossipError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("Message too large")]
    MessageTooLarge,
}

/// A gossip message containing rate limit state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GossipMessage {
    /// The sender's node ID
    pub sender_id: String,
    /// Window timestamp (unix seconds) for synchronization
    pub window_timestamp: u64,
    /// User rate limit data: user_id -> G-Counter
    pub users: HashMap<String, GCounter>,
}

impl GossipMessage {
    pub fn new(sender_id: String, window_timestamp: u64) -> Self {
        Self {
            sender_id,
            window_timestamp,
            users: HashMap::new(),
        }
    }

    pub fn add_user(&mut self, user_id: String, counter: GCounter) {
        self.users.insert(user_id, counter);
    }

    pub fn serialize(&self) -> Result<Vec<u8>, GossipError> {
        let bytes = serde_json::to_vec(self)?;
        if bytes.len() > MAX_MESSAGE_SIZE {
            return Err(GossipError::MessageTooLarge);
        }
        Ok(bytes)
    }

    pub fn deserialize(bytes: &[u8]) -> Result<Self, GossipError> {
        Ok(serde_json::from_slice(bytes)?)
    }
}

/// Handles gossip protocol communication
pub struct GossipHandler {
    /// UDP socket for sending/receiving
    socket: UdpSocket,
    /// Our node ID
    node_id: String,
    /// Reference to the rate limit state
    state: Arc<RateLimitState>,
    /// Known peers
    peers: Arc<RwLock<HashSet<SocketAddr>>>,
}

impl GossipHandler {
    /// Create a new gossip handler bound to the specified port
    pub async fn new(
        port: u16,
        node_id: String,
        state: Arc<RateLimitState>,
        peers: Arc<RwLock<HashSet<SocketAddr>>>,
    ) -> Result<Self, GossipError> {
        let socket = UdpSocket::bind(format!("0.0.0.0:{}", port)).await?;
        tracing::info!("Gossip handler bound to port {}", port);

        Ok(Self {
            socket,
            node_id,
            state,
            peers,
        })
    }

    /// Send our current state to all peers
    pub async fn broadcast(&self) -> Result<(), GossipError> {
        let peers = self.peers.read().clone();
        if peers.is_empty() {
            return Ok(());
        }

        // Get snapshot of our state
        let snapshot = self.state.snapshot_for_gossip();
        if snapshot.is_empty() {
            return Ok(());
        }

        // Current window timestamp (unix seconds, rounded to window)
        let window_timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        // Split into multiple messages if needed
        let messages = self.create_messages(window_timestamp, snapshot);

        for message in messages {
            let bytes = message.serialize()?;

            for peer in &peers {
                if let Err(e) = self.socket.send_to(&bytes, peer).await {
                    tracing::warn!("Failed to send gossip to {}: {}", peer, e);
                }
            }
        }

        tracing::debug!("Broadcast gossip to {} peers", peers.len());
        Ok(())
    }

    /// Create gossip messages, splitting if necessary
    fn create_messages(
        &self,
        window_timestamp: u64,
        snapshot: HashMap<String, GCounter>,
    ) -> Vec<GossipMessage> {
        let mut messages = Vec::new();
        let mut current = GossipMessage::new(self.node_id.clone(), window_timestamp);

        for (user_id, counter) in snapshot {
            current.add_user(user_id, counter);

            if current.users.len() >= MAX_USERS_PER_MESSAGE {
                messages.push(current);
                current = GossipMessage::new(self.node_id.clone(), window_timestamp);
            }
        }

        if !current.users.is_empty() {
            messages.push(current);
        }

        messages
    }

    /// Receive and process incoming gossip messages
    pub async fn receive_one(&self) -> Result<(), GossipError> {
        let mut buf = vec![0u8; MAX_MESSAGE_SIZE];

        let (len, src) = self.socket.recv_from(&mut buf).await?;
        let message = GossipMessage::deserialize(&buf[..len])?;

        tracing::debug!(
            "Received gossip from {} ({}) with {} users",
            message.sender_id,
            src,
            message.users.len()
        );

        // Merge the received state
        for (user_id, counter) in message.users {
            self.state.merge_gossip(&user_id, &counter);
        }

        Ok(())
    }

    /// Get the local socket address
    pub fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.socket.local_addr()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gossip_message_serialization() {
        let mut msg = GossipMessage::new("node-1".to_string(), 1234567890);

        let mut counter = GCounter::new();
        counter.increment("node-1");
        counter.increment("node-1");
        msg.add_user("user-a".to_string(), counter);

        let bytes = msg.serialize().unwrap();
        let deserialized = GossipMessage::deserialize(&bytes).unwrap();

        assert_eq!(deserialized.sender_id, "node-1");
        assert_eq!(deserialized.window_timestamp, 1234567890);
        assert_eq!(deserialized.users.len(), 1);
        assert_eq!(deserialized.users["user-a"].value(), 2);
    }

    #[test]
    fn test_message_splitting() {
        use std::time::Duration;

        let state = Arc::new(RateLimitState::new(
            "node-1".to_string(),
            Duration::from_secs(60),
        ));

        // Add more users than MAX_USERS_PER_MESSAGE
        for i in 0..250 {
            state.increment(&format!("user-{}", i));
        }

        let snapshot = state.snapshot_for_gossip();
        assert_eq!(snapshot.len(), 250);

        // Verify splitting works
        let mut messages = Vec::new();
        let mut current = GossipMessage::new("node-1".to_string(), 0);

        for (user_id, counter) in snapshot {
            current.add_user(user_id, counter);
            if current.users.len() >= MAX_USERS_PER_MESSAGE {
                messages.push(current);
                current = GossipMessage::new("node-1".to_string(), 0);
            }
        }
        if !current.users.is_empty() {
            messages.push(current);
        }

        assert_eq!(messages.len(), 3); // 100 + 100 + 50
    }
}
