use envoy_proxy_dynamic_modules_rust_sdk::*;
use std::sync::Arc;

mod auth;
mod background;
mod config;
mod gcounter;
mod gossip;
mod peer_discovery;

use background::BackgroundService;
use config::RateLimitConfig;
use gcounter::RateLimitState;

declare_init_functions!(init, new_http_filter_config);

/// Called once when the module is loaded by Envoy.
fn init() -> bool {
    // Initialize tracing (logs go to Envoy's log system)
    true
}

/// Factory function called by Envoy to create filter configurations.
fn new_http_filter_config<EC: EnvoyHttpFilterConfig, EHF: EnvoyHttpFilter>(
    _envoy_filter_config: &mut EC,
    _name: &str,
    config_bytes: &[u8],
) -> Option<Box<dyn HttpFilterConfig<EHF>>> {
    let config = RateLimitConfig::from_bytes(config_bytes);

    // Start the background service (peer discovery + gossip)
    let background = match BackgroundService::start(&config) {
        Ok(bg) => bg,
        Err(e) => {
            // Log error but continue - will work in degraded single-node mode
            envoy_log_error!("Failed to start background service: {}", e);

            // Create a standalone state without background service
            let node_id = std::env::var("POD_IP")
                .or_else(|_| std::env::var("HOSTNAME"))
                .unwrap_or_else(|_| "standalone".to_string());

            let state = Arc::new(RateLimitState::new(node_id, config.window_duration()));

            return Some(Box::new(RateLimitFilterConfig {
                config,
                state,
                _background: None,
            }));
        }
    };

    let state = background.state();

    Some(Box::new(RateLimitFilterConfig {
        config,
        state,
        _background: Some(background),
    }))
}

/// Configuration for the rate limit filter.
/// Created once per filter configuration in Envoy.
struct RateLimitFilterConfig {
    config: RateLimitConfig,
    state: Arc<RateLimitState>,
    // Keep background service alive for the lifetime of the config
    _background: Option<BackgroundService>,
}

// Safety: The filter config is accessed from multiple worker threads
// All interior mutability is handled via Arc<RwLock<...>>
unsafe impl Sync for RateLimitFilterConfig {}

impl<EHF: EnvoyHttpFilter> HttpFilterConfig<EHF> for RateLimitFilterConfig {
    fn new_http_filter(&self, _envoy: &mut EHF) -> Box<dyn HttpFilter<EHF>> {
        Box::new(RateLimitFilter {
            config: self.config.clone(),
            state: self.state.clone(),
            user_id: None,
        })
    }
}

/// Per-request filter instance.
struct RateLimitFilter {
    config: RateLimitConfig,
    state: Arc<RateLimitState>,
    user_id: Option<String>,
}

impl<EHF: EnvoyHttpFilter> HttpFilter<EHF> for RateLimitFilter {
    fn on_request_headers(
        &mut self,
        envoy_filter: &mut EHF,
        _end_of_stream: bool,
    ) -> abi::envoy_dynamic_module_type_on_http_filter_request_headers_status {
        // Extract user ID from auth header
        let headers = envoy_filter.get_request_headers();
        let header_value = headers
            .iter()
            .find(|(key, _)| {
                key.as_slice()
                    .eq_ignore_ascii_case(self.config.auth_header.as_bytes())
            })
            .map(|(_, value)| value);

        let header_value = match header_value {
            Some(value) => value,
            None => {
                envoy_log_debug!("Missing auth header: {}", self.config.auth_header);
                // No auth header - let the request through (could be health check, etc.)
                return abi::envoy_dynamic_module_type_on_http_filter_request_headers_status::Continue;
            }
        };

        // Parse user ID from header
        let user_id = match auth::extract_user_id(
            header_value.as_slice(),
            self.config.user_id_path.as_deref(),
        ) {
            Ok(id) => id,
            Err(e) => {
                envoy_log_warn!("Failed to extract user ID: {}", e);
                return abi::envoy_dynamic_module_type_on_http_filter_request_headers_status::Continue;
            }
        };

        // Store user ID for potential use in response headers
        self.user_id = Some(user_id.clone());

        // Increment counter and check limit
        let count = self.state.increment(&user_id);

        if count > self.config.requests_per_window {
            envoy_log_info!(
                "Rate limit exceeded for user {}: {} > {}",
                user_id,
                count,
                self.config.requests_per_window
            );

            // Send 429 Too Many Requests
            let limit_str = self.config.requests_per_window.to_string();
            let retry_str = self.config.window_seconds.to_string();
            envoy_filter.send_response(
                429,
                vec![
                    ("x-ratelimit-limit", limit_str.as_bytes()),
                    ("x-ratelimit-remaining", b"0" as &[u8]),
                    ("retry-after", retry_str.as_bytes()),
                ],
                Some(b"Rate limit exceeded"),
                Some("rate_limited"),
            );

            return abi::envoy_dynamic_module_type_on_http_filter_request_headers_status::StopIteration;
        }

        envoy_log_debug!(
            "Rate limit check passed for user {}: {}/{}",
            user_id,
            count,
            self.config.requests_per_window
        );

        abi::envoy_dynamic_module_type_on_http_filter_request_headers_status::Continue
    }

    fn on_response_headers(
        &mut self,
        envoy_filter: &mut EHF,
        _end_of_stream: bool,
    ) -> abi::envoy_dynamic_module_type_on_http_filter_response_headers_status {
        // Add rate limit headers to response
        if let Some(ref user_id) = self.user_id {
            let count = self.state.get_count(user_id);
            let remaining = self.config.requests_per_window.saturating_sub(count);

            envoy_filter.set_response_header(
                "x-ratelimit-limit",
                self.config.requests_per_window.to_string().as_bytes(),
            );
            envoy_filter.set_response_header(
                "x-ratelimit-remaining",
                remaining.to_string().as_bytes(),
            );
        }

        abi::envoy_dynamic_module_type_on_http_filter_response_headers_status::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_parsing() {
        let json = br#"{
            "namespace": "test-ns",
            "requests_per_window": 50,
            "window_seconds": 30,
            "auth_header": "x-api-key"
        }"#;

        let config = RateLimitConfig::from_bytes(json);
        assert_eq!(config.namespace, "test-ns");
        assert_eq!(config.requests_per_window, 50);
        assert_eq!(config.window_seconds, 30);
        assert_eq!(config.auth_header, "x-api-key");
    }
}
