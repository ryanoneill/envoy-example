use envoy_proxy_dynamic_modules_rust_sdk::*;
use serde::Deserialize;

declare_init_functions!(init, new_http_filter_config);

/// Called once when the module is loaded by Envoy.
fn init() -> bool {
    true
}

/// Factory function called by Envoy to create filter configurations.
fn new_http_filter_config<EC: EnvoyHttpFilterConfig, EHF: EnvoyHttpFilter>(
    _envoy_filter_config: &mut EC,
    _name: &str,
    config: &[u8],
) -> Option<Box<dyn HttpFilterConfig<EHF>>> {
    let filter_config = ExampleFilterConfig::from_bytes(config);
    Some(Box::new(filter_config))
}

/// JSON configuration structure for the filter.
#[derive(Deserialize, Default)]
struct FilterConfigJson {
    header_name: Option<String>,
    header_value: Option<String>,
}

/// Configuration for the example filter.
/// This is instantiated once per filter configuration in Envoy.
struct ExampleFilterConfig {
    header_name: String,
    header_value: String,
}

impl ExampleFilterConfig {
    fn from_bytes(config: &[u8]) -> Self {
        if config.is_empty() {
            Self::default()
        } else {
            let parsed: FilterConfigJson =
                serde_json::from_slice(config).unwrap_or_default();
            Self {
                header_name: parsed
                    .header_name
                    .unwrap_or_else(|| "x-envoy-dynamic-module".to_string()),
                header_value: parsed
                    .header_value
                    .unwrap_or_else(|| "example-filter".to_string()),
            }
        }
    }
}

impl Default for ExampleFilterConfig {
    fn default() -> Self {
        Self {
            header_name: "x-envoy-dynamic-module".to_string(),
            header_value: "example-filter".to_string(),
        }
    }
}

impl<EHF: EnvoyHttpFilter> HttpFilterConfig<EHF> for ExampleFilterConfig {
    fn new_http_filter(&self, _envoy: &mut EHF) -> Box<dyn HttpFilter<EHF>> {
        Box::new(ExampleFilter {
            header_name: self.header_name.clone(),
            header_value: self.header_value.clone(),
        })
    }
}

/// The actual filter instance, created per-request.
struct ExampleFilter {
    header_name: String,
    header_value: String,
}

impl<EHF: EnvoyHttpFilter> HttpFilter<EHF> for ExampleFilter {
    fn on_response_headers(
        &mut self,
        envoy_filter: &mut EHF,
        _end_of_stream: bool,
    ) -> abi::envoy_dynamic_module_type_on_http_filter_response_headers_status {
        // Add a custom header to the response
        envoy_filter.set_response_header(
            &self.header_name,
            self.header_value.as_bytes(),
        );
        abi::envoy_dynamic_module_type_on_http_filter_response_headers_status::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_default() {
        let config = ExampleFilterConfig::from_bytes(b"");
        assert_eq!(config.header_name, "x-envoy-dynamic-module");
        assert_eq!(config.header_value, "example-filter");
    }

    #[test]
    fn test_config_custom() {
        let config = ExampleFilterConfig::from_bytes(
            br#"{"header_name": "x-custom", "header_value": "custom-value"}"#,
        );
        assert_eq!(config.header_name, "x-custom");
        assert_eq!(config.header_value, "custom-value");
    }
}
