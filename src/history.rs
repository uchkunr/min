use std::path::PathBuf;

use serde::{Deserialize, Serialize};

const MAX_ITEMS: usize = 12;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentItem {
    pub url: String,
    pub label: String,
}

#[derive(Debug, Default)]
pub struct HistoryStore {
    path: PathBuf,
    items: Vec<RecentItem>,
}

impl HistoryStore {
    pub fn load(path: PathBuf) -> Self {
        let raw_items = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<RecentItem>>(&s).ok())
            .unwrap_or_default();

        // Automatically drop redirect/tracking entries from older history files.
        let mut cleaned = false;
        let items: Vec<RecentItem> = raw_items
            .into_iter()
            .filter_map(|mut item| {
                if is_redirect_url(&item.url) {
                    cleaned = true;
                    return None;
                }
                if !item.url.contains("/search?") {
                    let better = compact_label(&item.url);
                    if better != item.label {
                        item.label = better;
                        cleaned = true;
                    }
                }
                Some(item)
            })
            .collect();

        let store = Self { path, items };
        if cleaned {
            store.save();
        }
        store
    }

    pub fn items(&self) -> &[RecentItem] {
        &self.items
    }

    pub fn record(&mut self, url: &str, raw_label: Option<&str>) {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return;
        }
        if is_redirect_url(url) {
            return;
        }
        let label = raw_label
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| compact_label(url));

        self.items.retain(|i| i.url != url);
        self.items.insert(
            0,
            RecentItem {
                url: url.to_string(),
                label,
            },
        );
        self.items.truncate(MAX_ITEMS);
        self.save();
    }

    fn save(&self) {
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(&self.items) {
            let _ = std::fs::write(&self.path, json);
        }
    }
}

pub fn is_redirect_url(url_str: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url_str) else {
        return false;
    };
    let host = parsed
        .host_str()
        .unwrap_or("")
        .trim_start_matches("www.")
        .to_ascii_lowercase();
    let path = parsed.path().to_ascii_lowercase();

    // Google search-result bounce/tracking links look like "google.com" in a host label
    // but redirect to an unrelated third-party website.
    if (host == "google.com" || host.ends_with(".google.com"))
        && matches!(path.as_str(), "/goto" | "/url" | "/aclk" | "/imgres" | "/amp")
    {
        return true;
    }

    if path.starts_with("/goto/") || path.starts_with("/aclk/") {
        return true;
    }

    false
}

pub fn compact_label(url_str: &str) -> String {
    if let Ok(parsed) = url::Url::parse(url_str) {
        if parsed.path() == "/search" {
            if let Some((_, q)) = parsed.query_pairs().find(|(k, _)| k == "q") {
                if !q.trim().is_empty() {
                    return q.trim().to_string();
                }
            }
        }
        if let Some(host) = parsed.host_str() {
            let host = host.strip_prefix("www.").unwrap_or(host);
            let mut label = match parsed.port() {
                Some(port) => format!("{host}:{port}"),
                None => host.to_string(),
            };
            let path = parsed.path().trim_end_matches('/');
            if !path.is_empty() && path != "/" {
                let truncated: String = path.chars().take(36).collect();
                label.push_str(&truncated);
            }
            return label;
        }
    }
    url_str.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_google_redirect_urls() {
        assert!(is_redirect_url(
            "https://www.google.com/goto?url=CAESSQHEIkXX"
        ));
        assert!(is_redirect_url(
            "https://www.google.com/url?q=https://example.com"
        ));
        assert!(!is_redirect_url("https://www.google.com/"));
        assert!(!is_redirect_url("https://www.google.com/search?q=rust"));
    }

    #[test]
    fn preserves_port_and_path_in_compact_label() {
        assert_eq!(compact_label("https://google.com/"), "google.com");
        assert_eq!(
            compact_label("https://github.com/uchkunr/min"),
            "github.com/uchkunr/min"
        );
        assert_eq!(
            compact_label("http://localhost:1000/api"),
            "localhost:1000/api"
        );
        assert_eq!(
            compact_label("https://www.google.com/search?q=rust+lang"),
            "rust lang"
        );
    }
}
