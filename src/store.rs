use crate::config::data_dir;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone)]
pub struct Entry {
    pub url: String,
    pub title: String,
    pub ts: u64,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Store {
    pub bookmarks: Vec<Entry>,
    pub history: Vec<Entry>,
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl Store {
    fn path() -> std::path::PathBuf {
        data_dir().join("store.json")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(data_dir());
        if let Ok(t) = serde_json::to_string(self) {
            let _ = std::fs::write(Self::path(), t);
        }
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|b| b.url == url)
    }

    pub fn toggle_bookmark(&mut self, url: &str, title: &str) {
        if let Some(i) = self.bookmarks.iter().position(|b| b.url == url) {
            self.bookmarks.remove(i);
        } else {
            self.bookmarks.push(Entry { url: url.into(), title: title.into(), ts: now() });
        }
        self.save();
    }

    pub fn add_history(&mut self, url: &str, title: &str) {
        if self.history.last().map(|h| h.url == url).unwrap_or(false) {
            return;
        }
        self.history.push(Entry { url: url.into(), title: title.into(), ts: now() });
        if self.history.len() > 5000 {
            self.history.drain(0..1000);
        }
        self.save();
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        self.save();
    }
}
