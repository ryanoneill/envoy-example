use thiserror::Error;

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("Missing auth header")]
    MissingHeader,

    #[error("Invalid UTF-8 in header")]
    InvalidUtf8,

    #[error("Invalid JSON in header: {0}")]
    InvalidJson(#[from] serde_json::Error),

    #[error("User ID path not found in header")]
    PathNotFound,
}

/// Extract user ID from an auth header value.
///
/// If `user_id_path` is provided, treats the header as JSON and extracts the value
/// at that path (dot-separated). Otherwise, uses the entire header value.
pub fn extract_user_id(
    header_value: &[u8],
    user_id_path: Option<&str>,
) -> Result<String, AuthError> {
    let header_str = std::str::from_utf8(header_value).map_err(|_| AuthError::InvalidUtf8)?;

    if header_str.is_empty() {
        return Err(AuthError::MissingHeader);
    }

    match user_id_path {
        Some(path) if !path.is_empty() => extract_json_path(header_str, path),
        _ => Ok(header_str.to_string()),
    }
}

/// Extract a value from JSON using a dot-separated path.
/// Example: "user.id" extracts {"user": {"id": "123"}} -> "123"
fn extract_json_path(json_str: &str, path: &str) -> Result<String, AuthError> {
    let value: serde_json::Value = serde_json::from_str(json_str)?;

    let mut current = &value;
    for segment in path.split('.') {
        current = current.get(segment).ok_or(AuthError::PathNotFound)?;
    }

    // Convert the final value to a string
    match current {
        serde_json::Value::String(s) => Ok(s.clone()),
        serde_json::Value::Number(n) => Ok(n.to_string()),
        serde_json::Value::Bool(b) => Ok(b.to_string()),
        _ => Ok(current.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_simple_header() {
        let result = extract_user_id(b"user-123", None);
        assert_eq!(result.unwrap(), "user-123");
    }

    #[test]
    fn test_extract_empty_path() {
        let result = extract_user_id(b"user-456", Some(""));
        assert_eq!(result.unwrap(), "user-456");
    }

    #[test]
    fn test_extract_json_simple() {
        let header = br#"{"user_id": "alice"}"#;
        let result = extract_user_id(header, Some("user_id"));
        assert_eq!(result.unwrap(), "alice");
    }

    #[test]
    fn test_extract_json_nested() {
        let header = br#"{"user": {"id": "bob", "name": "Bob"}}"#;
        let result = extract_user_id(header, Some("user.id"));
        assert_eq!(result.unwrap(), "bob");
    }

    #[test]
    fn test_extract_json_number() {
        let header = br#"{"user_id": 12345}"#;
        let result = extract_user_id(header, Some("user_id"));
        assert_eq!(result.unwrap(), "12345");
    }

    #[test]
    fn test_missing_header() {
        let result = extract_user_id(b"", None);
        assert!(matches!(result, Err(AuthError::MissingHeader)));
    }

    #[test]
    fn test_path_not_found() {
        let header = br#"{"user_id": "alice"}"#;
        let result = extract_user_id(header, Some("nonexistent"));
        assert!(matches!(result, Err(AuthError::PathNotFound)));
    }

    #[test]
    fn test_invalid_json() {
        let header = b"not-json";
        let result = extract_user_id(header, Some("user_id"));
        assert!(matches!(result, Err(AuthError::InvalidJson(_))));
    }
}
