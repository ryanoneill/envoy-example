use serde::Deserialize;
use std::time::Duration;

/// Configuration for the distributed rate limiter filter
#[derive(Debug, Clone, Deserialize)]
pub struct RateLimitConfig {
    /// Kubernetes namespace to discover peers in
    #[serde(default = "default_namespace")]
    pub namespace: String,

    /// Label selector for peer discovery (e.g., "app=envoy-ratelimit")
    #[serde(default = "default_label_selector")]
    pub label_selector: String,

    /// UDP port for gossip protocol
    #[serde(default = "default_gossip_port")]
    pub gossip_port: u16,

    /// Maximum requests per window
    #[serde(default = "default_requests_per_window")]
    pub requests_per_window: u64,

    /// Window duration in seconds
    #[serde(default = "default_window_seconds")]
    pub window_seconds: u64,

    /// Header name containing the auth/user information
    #[serde(default = "default_auth_header")]
    pub auth_header: String,

    /// JSON path within the auth header to extract user ID
    /// If empty, uses the entire header value
    #[serde(default)]
    pub user_id_path: Option<String>,

    /// Gossip interval in milliseconds
    #[serde(default = "default_gossip_interval_ms")]
    pub gossip_interval_ms: u64,

    /// Peer discovery interval in seconds
    #[serde(default = "default_peer_discovery_interval_secs")]
    pub peer_discovery_interval_secs: u64,
}

fn default_namespace() -> String {
    "default".to_string()
}

fn default_label_selector() -> String {
    "app=envoy-ratelimit".to_string()
}

fn default_gossip_port() -> u16 {
    7946
}

fn default_requests_per_window() -> u64 {
    100
}

fn default_window_seconds() -> u64 {
    60
}

fn default_auth_header() -> String {
    "x-auth-user".to_string()
}

fn default_gossip_interval_ms() -> u64 {
    250
}

fn default_peer_discovery_interval_secs() -> u64 {
    30
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            namespace: default_namespace(),
            label_selector: default_label_selector(),
            gossip_port: default_gossip_port(),
            requests_per_window: default_requests_per_window(),
            window_seconds: default_window_seconds(),
            auth_header: default_auth_header(),
            user_id_path: None,
            gossip_interval_ms: default_gossip_interval_ms(),
            peer_discovery_interval_secs: default_peer_discovery_interval_secs(),
        }
    }
}

impl RateLimitConfig {
    pub fn from_bytes(config: &[u8]) -> Self {
        if config.is_empty() {
            return Self::default();
        }

        serde_json::from_slice(config).unwrap_or_else(|e| {
            tracing::warn!("Failed to parse config, using defaults: {}", e);
            Self::default()
        })
    }

    pub fn window_duration(&self) -> Duration {
        Duration::from_secs(self.window_seconds)
    }

    pub fn gossip_interval(&self) -> Duration {
        Duration::from_millis(self.gossip_interval_ms)
    }

    pub fn peer_discovery_interval(&self) -> Duration {
        Duration::from_secs(self.peer_discovery_interval_secs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = RateLimitConfig::default();
        assert_eq!(config.namespace, "default");
        assert_eq!(config.requests_per_window, 100);
        assert_eq!(config.window_seconds, 60);
    }

    #[test]
    fn test_parse_config() {
        let json = r#"{
            "namespace": "production",
            "label_selector": "app=my-envoy",
            "requests_per_window": 1000,
            "window_seconds": 30,
            "auth_header": "authorization"
        }"#;

        let config = RateLimitConfig::from_bytes(json.as_bytes());
        assert_eq!(config.namespace, "production");
        assert_eq!(config.label_selector, "app=my-envoy");
        assert_eq!(config.requests_per_window, 1000);
        assert_eq!(config.window_seconds, 30);
        assert_eq!(config.auth_header, "authorization");
    }

    #[test]
    fn test_partial_config() {
        let json = r#"{"requests_per_window": 500}"#;
        let config = RateLimitConfig::from_bytes(json.as_bytes());

        assert_eq!(config.requests_per_window, 500);
        // Other fields should be defaults
        assert_eq!(config.namespace, "default");
        assert_eq!(config.window_seconds, 60);
    }
}
