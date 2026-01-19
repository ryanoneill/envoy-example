use k8s_openapi::api::core::v1::Pod;
use kube::{
    api::{Api, ListParams},
    Client,
};
use parking_lot::RwLock;
use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DiscoveryError {
    #[error("Kubernetes client error: {0}")]
    KubeError(#[from] kube::Error),

    #[error("Failed to determine own pod IP")]
    NoSelfIp,
}

/// Discovers peer Envoy instances via the Kubernetes API
pub struct PeerDiscovery {
    /// K8s client
    client: Client,
    /// Namespace to search in
    namespace: String,
    /// Label selector for peer pods
    label_selector: String,
    /// Port for gossip communication
    gossip_port: u16,
    /// Our own pod IP (to exclude from peer list)
    self_ip: String,
    /// Current set of peer addresses
    peers: Arc<RwLock<HashSet<SocketAddr>>>,
}

impl PeerDiscovery {
    /// Create a new peer discovery instance.
    /// Attempts to determine our own pod IP from the environment.
    pub async fn new(
        namespace: String,
        label_selector: String,
        gossip_port: u16,
    ) -> Result<Self, DiscoveryError> {
        let client = Client::try_default().await?;
        let self_ip = get_self_pod_ip()?;

        Ok(Self {
            client,
            namespace,
            label_selector,
            gossip_port,
            self_ip,
            peers: Arc::new(RwLock::new(HashSet::new())),
        })
    }

    /// Refresh the peer list from Kubernetes
    pub async fn refresh(&self) -> Result<(), DiscoveryError> {
        let pods: Api<Pod> = Api::namespaced(self.client.clone(), &self.namespace);

        let list_params = ListParams::default().labels(&self.label_selector);
        let pod_list = pods.list(&list_params).await?;

        let mut new_peers = HashSet::new();

        for pod in pod_list.items {
            if let Some(status) = pod.status {
                if let Some(pod_ip) = status.pod_ip {
                    // Exclude ourselves
                    if pod_ip != self.self_ip {
                        if let Ok(addr) = format!("{}:{}", pod_ip, self.gossip_port).parse() {
                            new_peers.insert(addr);
                        }
                    }
                }
            }
        }

        // Update the peer list
        let mut peers = self.peers.write();
        *peers = new_peers;

        tracing::info!(
            "Discovered {} peers: {:?}",
            peers.len(),
            peers.iter().collect::<Vec<_>>()
        );

        Ok(())
    }

    /// Get a shared reference to the peers set
    pub fn peers(&self) -> Arc<RwLock<HashSet<SocketAddr>>> {
        self.peers.clone()
    }
}

/// Get our own pod IP from the environment.
/// In Kubernetes, this is typically set via the Downward API.
fn get_self_pod_ip() -> Result<String, DiscoveryError> {
    // Try POD_IP environment variable first (set via Downward API)
    if let Ok(ip) = std::env::var("POD_IP") {
        return Ok(ip);
    }

    // Try HOSTNAME and resolve it
    if let Ok(hostname) = std::env::var("HOSTNAME") {
        // In Kubernetes, the hostname is usually the pod name
        // We could try to resolve it, but POD_IP is more reliable
        tracing::warn!(
            "POD_IP not set, falling back to hostname: {}",
            hostname
        );
    }

    // Fallback: try to get the first non-loopback IP
    // This is a last resort and may not work in all environments
    #[cfg(target_os = "linux")]
    {
        use std::net::UdpSocket;
        // Create a UDP socket and "connect" to a public IP to determine our outbound IP
        // This doesn't actually send any packets
        if let Ok(socket) = UdpSocket::bind("0.0.0.0:0") {
            if socket.connect("8.8.8.8:80").is_ok() {
                if let Ok(addr) = socket.local_addr() {
                    return Ok(addr.ip().to_string());
                }
            }
        }
    }

    Err(DiscoveryError::NoSelfIp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_self_pod_ip_from_env() {
        // This test only works if POD_IP is set
        std::env::set_var("POD_IP", "10.0.0.1");
        let result = get_self_pod_ip();
        assert_eq!(result.unwrap(), "10.0.0.1");
        std::env::remove_var("POD_IP");
    }
}
