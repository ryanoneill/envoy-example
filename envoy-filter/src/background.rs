use crate::config::RateLimitConfig;
use crate::gcounter::RateLimitState;
use crate::gossip::GossipHandler;
use crate::peer_discovery::PeerDiscovery;
use std::sync::Arc;
use std::thread;
use tokio::runtime::Runtime;
use tokio::sync::oneshot;

/// Background service that handles peer discovery and gossip
pub struct BackgroundService {
    /// Shutdown signal sender
    shutdown_tx: Option<oneshot::Sender<()>>,
    /// Thread handle
    thread_handle: Option<thread::JoinHandle<()>>,
    /// Shared rate limit state
    state: Arc<RateLimitState>,
}

impl BackgroundService {
    /// Start the background service with the given configuration
    pub fn start(config: &RateLimitConfig) -> Result<Self, BackgroundError> {
        // Generate a unique node ID based on pod IP or random
        let node_id = generate_node_id();

        // Create the shared state
        let state = Arc::new(RateLimitState::new(
            node_id.clone(),
            config.window_duration(),
        ));
        let state_clone = state.clone();

        // Clone config values for the background thread
        let namespace = config.namespace.clone();
        let label_selector = config.label_selector.clone();
        let gossip_port = config.gossip_port;
        let gossip_interval = config.gossip_interval();
        let peer_discovery_interval = config.peer_discovery_interval();

        // Create shutdown channel
        let (shutdown_tx, shutdown_rx) = oneshot::channel();

        // Spawn the background thread with its own Tokio runtime
        let thread_handle = thread::Builder::new()
            .name("ratelimit-background".to_string())
            .spawn(move || {
                let rt = Runtime::new().expect("Failed to create Tokio runtime");

                rt.block_on(async move {
                    if let Err(e) = run_background_tasks(
                        node_id,
                        namespace,
                        label_selector,
                        gossip_port,
                        gossip_interval,
                        peer_discovery_interval,
                        state_clone,
                        shutdown_rx,
                    )
                    .await
                    {
                        tracing::error!("Background service error: {}", e);
                    }
                });
            })
            .map_err(|e| BackgroundError::ThreadSpawn(e.to_string()))?;

        tracing::info!("Background service started");

        Ok(Self {
            shutdown_tx: Some(shutdown_tx),
            thread_handle: Some(thread_handle),
            state,
        })
    }

    /// Get a reference to the shared rate limit state
    pub fn state(&self) -> Arc<RateLimitState> {
        self.state.clone()
    }

    /// Shutdown the background service
    pub fn shutdown(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.thread_handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for BackgroundService {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Run the background tasks (peer discovery + gossip)
async fn run_background_tasks(
    node_id: String,
    namespace: String,
    label_selector: String,
    gossip_port: u16,
    gossip_interval: std::time::Duration,
    peer_discovery_interval: std::time::Duration,
    state: Arc<RateLimitState>,
    mut shutdown_rx: oneshot::Receiver<()>,
) -> Result<(), BackgroundError> {
    // Initialize peer discovery
    let peer_discovery = match PeerDiscovery::new(
        namespace,
        label_selector,
        gossip_port,
    )
    .await
    {
        Ok(pd) => pd,
        Err(e) => {
            tracing::warn!("Peer discovery init failed, running in standalone mode: {}", e);
            // Continue without peer discovery - will work in single-node mode
            return run_standalone_mode(state, shutdown_rx).await;
        }
    };

    // Do initial peer discovery
    if let Err(e) = peer_discovery.refresh().await {
        tracing::warn!("Initial peer discovery failed: {}", e);
    }

    // Initialize gossip handler
    let gossip = GossipHandler::new(
        gossip_port,
        node_id,
        state.clone(),
        peer_discovery.peers(),
    )
    .await?;

    tracing::info!("Gossip handler listening on {}", gossip.local_addr()?);

    // Create interval timers
    let mut gossip_ticker = tokio::time::interval(gossip_interval);
    let mut discovery_ticker = tokio::time::interval(peer_discovery_interval);
    let mut cleanup_ticker = tokio::time::interval(std::time::Duration::from_secs(60));

    loop {
        tokio::select! {
            // Shutdown signal
            _ = &mut shutdown_rx => {
                tracing::info!("Background service shutting down");
                break;
            }

            // Gossip broadcast
            _ = gossip_ticker.tick() => {
                if let Err(e) = gossip.broadcast().await {
                    tracing::warn!("Gossip broadcast failed: {}", e);
                }
            }

            // Receive incoming gossip
            result = gossip.receive_one() => {
                if let Err(e) = result {
                    tracing::debug!("Gossip receive error: {}", e);
                }
            }

            // Peer discovery refresh
            _ = discovery_ticker.tick() => {
                if let Err(e) = peer_discovery.refresh().await {
                    tracing::warn!("Peer discovery refresh failed: {}", e);
                }
            }

            // Cleanup expired entries
            _ = cleanup_ticker.tick() => {
                state.cleanup_expired();
            }
        }
    }

    Ok(())
}

/// Run in standalone mode (no peer discovery)
async fn run_standalone_mode(
    state: Arc<RateLimitState>,
    mut shutdown_rx: oneshot::Receiver<()>,
) -> Result<(), BackgroundError> {
    let mut cleanup_ticker = tokio::time::interval(std::time::Duration::from_secs(60));

    loop {
        tokio::select! {
            _ = &mut shutdown_rx => {
                tracing::info!("Standalone mode shutting down");
                break;
            }
            _ = cleanup_ticker.tick() => {
                state.cleanup_expired();
            }
        }
    }

    Ok(())
}

/// Generate a unique node ID
fn generate_node_id() -> String {
    // Try to use POD_IP as the node ID for consistency
    if let Ok(pod_ip) = std::env::var("POD_IP") {
        return pod_ip;
    }

    // Fallback to hostname
    if let Ok(hostname) = std::env::var("HOSTNAME") {
        return hostname;
    }

    // Last resort: generate a random ID
    format!("node-{:08x}", rand_u32())
}

/// Simple random u32 without external dependencies
fn rand_u32() -> u32 {
    use std::time::{SystemTime, UNIX_EPOCH};

    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();

    // Mix time-based entropy
    let nanos = duration.as_nanos() as u32;
    let secs = duration.as_secs() as u32;

    nanos.wrapping_mul(1103515245).wrapping_add(secs)
}

#[derive(Debug, thiserror::Error)]
pub enum BackgroundError {
    #[error("Failed to spawn background thread: {0}")]
    ThreadSpawn(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Gossip error: {0}")]
    Gossip(#[from] crate::gossip::GossipError),
}
