use crate::core::metadata::VideoMetadata;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct CacheEntry {
    metadata: VideoMetadata,
    fetched_at: Instant,
}

const CACHE_TTL: Duration = Duration::from_secs(300);

static CACHE: std::sync::LazyLock<Mutex<HashMap<String, CacheEntry>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn get(url: &str) -> Option<VideoMetadata> {
    let mut cache = CACHE.lock().ok()?;
    if let Some(entry) = cache.get(url) {
        if entry.fetched_at.elapsed() < CACHE_TTL {
            return Some(entry.metadata.clone());
        }
        cache.remove(url);
    }
    None
}

pub fn insert(url: &str, metadata: VideoMetadata) {
    if let Ok(mut cache) = CACHE.lock() {
        cache.insert(
            url.to_string(),
            CacheEntry {
                metadata,
                fetched_at: Instant::now(),
            },
        );
        // Only clean up expired entries when cache grows large
        if cache.len() > 50 {
            cache.retain(|_, entry| entry.fetched_at.elapsed() < CACHE_TTL);
        }
    }
}

pub fn clear() {
    if let Ok(mut cache) = CACHE.lock() {
        cache.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_returns_inserted_value() {
        clear();
        let meta = VideoMetadata {
            title: "Test Video".to_string(),
            ..Default::default()
        };
        insert("https://youtube.com/watch?v=cache_test_1", meta);
        let cached = get("https://youtube.com/watch?v=cache_test_1");
        assert!(cached.is_some());
        assert_eq!(cached.unwrap().title, "Test Video");
    }

    #[test]
    fn cache_returns_none_for_missing_key() {
        clear();
        assert!(get("https://youtube.com/watch?v=nonexistent_cache").is_none());
    }

    #[test]
    fn cache_clear_removes_all_entries() {
        clear();
        let meta = VideoMetadata::default();
        insert("https://youtube.com/watch?v=clear_a", meta.clone());
        insert("https://youtube.com/watch?v=clear_b", meta);
        clear();
        assert!(get("https://youtube.com/watch?v=clear_a").is_none());
        assert!(get("https://youtube.com/watch?v=clear_b").is_none());
    }
}
