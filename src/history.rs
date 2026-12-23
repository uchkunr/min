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
        let items = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<RecentItem>>(&s).ok())
            .unwrap_or_default();
        Self { path, items }
    }

    pub fn items(&self) -> &[RecentItem] {
        &self.items
    }

    pub fn record(&mut self, url: &str, raw_label: Option<&str>) {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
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
            return host.strip_prefix("www.").unwrap_or(host).to_string();
        }
    }
    url_str.to_string()
}
