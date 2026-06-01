//! Helpers for the live "preview" pane in the UI.
#[allow(dead_code)]
pub fn data_url_for_thumbnail(base64: &str) -> Option<String> {
    let trimmed = base64.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(format!("data:image/jpeg;base64,{trimmed}"))
}
#[allow(dead_code)]
pub fn is_remote_url(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn data_url_wraps_base64() {
        assert_eq!(
            data_url_for_thumbnail("AAA").unwrap(),
            "data:image/jpeg;base64,AAA"
        );
    }
    #[test]
    fn data_url_rejects_empty() {
        assert!(data_url_for_thumbnail("").is_none());
        assert!(data_url_for_thumbnail("   \n  ").is_none());
    }
    #[test]
    fn remote_url_detection() {
        assert!(is_remote_url("https://example.com/"));
        assert!(is_remote_url("http://i.ytimg.com/foo.jpg"));
        assert!(!is_remote_url("data:image/jpeg;base64,AAA"));
        assert!(!is_remote_url("file:///C:/img.jpg"));
    }
}
