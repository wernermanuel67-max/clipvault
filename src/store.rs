use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_MAX_HISTORY: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterTab {
    All,
    Pinned,
    Snippets,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClipEntry {
    pub id: u64,
    pub content: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub is_snippet: bool,
    pub timestamp_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipStore {
    pub entries: Vec<ClipEntry>,
    #[serde(default = "default_max_history")]
    pub max_history: usize,
    #[serde(default = "default_next_id")]
    next_id: u64,
    #[serde(skip)]
    path: PathBuf,
}

fn default_max_history() -> usize {
    DEFAULT_MAX_HISTORY
}

fn default_next_id() -> u64 {
    1
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn format_relative_time(timestamp_secs: u64) -> String {
    let now = now_unix_secs();
    let diff = now.saturating_sub(timestamp_secs);
    if diff < 60 {
        "just now".to_string()
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86400 {
        format!("{}h ago", diff / 3600)
    } else {
        format!("{}d ago", diff / 86400)
    }
}

impl ClipStore {
    pub fn default_storage_path() -> PathBuf {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
            && !xdg.trim().is_empty()
        {
            return PathBuf::from(xdg).join("clipvault").join("history.json");
        }
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("clipvault")
            .join("history.json")
    }

    pub fn new(path: PathBuf, max_history: usize) -> Self {
        Self {
            entries: Vec::new(),
            max_history: max_history.max(1),
            next_id: 1,
            path,
        }
    }

    pub fn load_default() -> Self {
        Self::load_from(Self::default_storage_path())
    }

    pub fn load_from(path: PathBuf) -> Self {
        match fs::read_to_string(&path) {
            Ok(data) => match serde_json::from_str::<ClipStore>(&data) {
                Ok(mut store) => {
                    store.path = path;
                    if store.max_history == 0 {
                        store.max_history = DEFAULT_MAX_HISTORY;
                    }
                    let max_existing = store.entries.iter().map(|e| e.id).max().unwrap_or(0);
                    if store.next_id <= max_existing {
                        store.next_id = max_existing + 1;
                    }
                    store
                }
                Err(_) => Self::new(path, DEFAULT_MAX_HISTORY),
            },
            Err(_) => Self::new(path, DEFAULT_MAX_HISTORY),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn save(&self) -> io::Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let tmp_path = self.path.with_extension("json.tmp");
        fs::write(&tmp_path, json)?;
        fs::rename(&tmp_path, &self.path)?;
        Ok(())
    }

    /// Adds a clipboard text entry, deduplicating any existing non-snippet entry with identical
    /// content and moving it to the top while preserving its pinned status.
    /// Returns `true` if the store was modified.
    pub fn add_clipboard_text(&mut self, text: String) -> bool {
        if text.trim().is_empty() {
            return false;
        }

        let now = now_unix_secs();

        if let Some(pos) = self
            .entries
            .iter()
            .position(|e| !e.is_snippet && e.content == text)
        {
            if pos == 0 {
                self.entries[0].timestamp_secs = now;
                return false;
            }
            let mut existing = self.entries.remove(pos);
            existing.timestamp_secs = now;
            self.entries.insert(0, existing);
            return true;
        }

        let entry = ClipEntry {
            id: self.next_id,
            content: text,
            title: None,
            pinned: false,
            is_snippet: false,
            timestamp_secs: now,
        };
        self.next_id += 1;
        self.entries.insert(0, entry);
        self.enforce_limit();
        true
    }

    /// Adds a reusable custom snippet. Returns `true` if added.
    pub fn add_snippet(&mut self, title: Option<String>, content: String) -> bool {
        if content.trim().is_empty() {
            return false;
        }
        let cleaned_title = title.and_then(|t| {
            let trimmed = t.trim().to_string();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        });

        let entry = ClipEntry {
            id: self.next_id,
            content,
            title: cleaned_title,
            pinned: false,
            is_snippet: true,
            timestamp_secs: now_unix_secs(),
        };
        self.next_id += 1;
        self.entries.insert(0, entry);
        true
    }

    pub fn toggle_pin(&mut self, id: u64) -> bool {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            entry.pinned = !entry.pinned;
            return true;
        }
        false
    }

    pub fn delete(&mut self, id: u64) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.id != id);
        self.entries.len() != before
    }

    /// Removes all unpinned non-snippet entries and returns the number removed.
    pub fn clear_unpinned(&mut self) -> usize {
        let before = self.entries.len();
        self.entries.retain(|e| e.pinned || e.is_snippet);
        before - self.entries.len()
    }

    pub fn filtered_entries(&self, tab: FilterTab, query: &str) -> Vec<&ClipEntry> {
        let q = query.trim().to_lowercase();
        self.entries
            .iter()
            .filter(|entry| match tab {
                FilterTab::All => true,
                FilterTab::Pinned => entry.pinned,
                FilterTab::Snippets => entry.is_snippet,
            })
            .filter(|entry| {
                if q.is_empty() {
                    return true;
                }
                let in_content = entry.content.to_lowercase().contains(&q);
                let in_title = entry
                    .title
                    .as_deref()
                    .map(|t| t.to_lowercase().contains(&q))
                    .unwrap_or(false);
                in_content || in_title
            })
            .collect()
    }

    pub fn search(&self, query: &str) -> Vec<&ClipEntry> {
        self.filtered_entries(FilterTab::All, query)
    }

    pub fn count_by_tab(&self, tab: FilterTab) -> usize {
        match tab {
            FilterTab::All => self.entries.len(),
            FilterTab::Pinned => self.entries.iter().filter(|e| e.pinned).count(),
            FilterTab::Snippets => self.entries.iter().filter(|e| e.is_snippet).count(),
        }
    }

    fn enforce_limit(&mut self) {
        let mut unpinned_count = self
            .entries
            .iter()
            .filter(|e| !e.pinned && !e.is_snippet)
            .count();

        if unpinned_count <= self.max_history {
            return;
        }

        let mut i = self.entries.len();
        while i > 0 && unpinned_count > self.max_history {
            i -= 1;
            if !self.entries[i].pinned && !self.entries[i].is_snippet {
                self.entries.remove(i);
                unpinned_count -= 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_history_path(name: &str) -> PathBuf {
        let n = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir()
            .join(format!("clipvault_test_{}_{}_{}", std::process::id(), name, n))
            .join("history.json")
    }

    #[test]
    fn test_deduplication_moves_to_top_and_preserves_pin() {
        let mut store = ClipStore::new(temp_history_path("dedup"), 10);
        assert!(store.add_clipboard_text("alpha".to_string()));
        assert!(store.add_clipboard_text("beta".to_string()));
        assert!(store.add_clipboard_text("gamma".to_string()));

        // Pin "alpha" (currently at index 2)
        let alpha_id = store.entries[2].id;
        assert!(store.toggle_pin(alpha_id));

        // Copying "alpha" again should move it to index 0, not duplicate it, and keep it pinned.
        assert!(store.add_clipboard_text("alpha".to_string()));
        assert_eq!(store.entries.len(), 3);
        assert_eq!(store.entries[0].content, "alpha");
        assert!(store.entries[0].pinned);

        // Copying the same top item again should not create a duplicate.
        assert!(!store.add_clipboard_text("alpha".to_string()));
        assert_eq!(store.entries.len(), 3);

        // Empty or whitespace-only entries are ignored.
        assert!(!store.add_clipboard_text("   \n\t ".to_string()));
        assert_eq!(store.entries.len(), 3);
    }

    #[test]
    fn test_pinning_and_clear_unpinned() {
        let mut store = ClipStore::new(temp_history_path("pin"), 10);
        store.add_clipboard_text("keep me".to_string());
        store.add_clipboard_text("remove 1".to_string());
        store.add_clipboard_text("remove 2".to_string());
        store.add_snippet(Some("Greeting".to_string()), "Hello world!".to_string());

        let keep_id = store
            .entries
            .iter()
            .find(|e| e.content == "keep me")
            .unwrap()
            .id;
        assert!(store.toggle_pin(keep_id));

        let removed = store.clear_unpinned();
        assert_eq!(removed, 2);
        assert_eq!(store.entries.len(), 2);
        assert!(store.entries.iter().any(|e| e.content == "keep me" && e.pinned));
        assert!(store.entries.iter().any(|e| e.is_snippet && e.content == "Hello world!"));
    }

    #[test]
    fn test_search_and_tab_filtering() {
        let mut store = ClipStore::new(temp_history_path("search"), 20);
        store.add_clipboard_text("cargo build --release".to_string());
        store.add_clipboard_text("git status --short".to_string());
        store.add_snippet(Some("Deploy Script".to_string()), "rsync -avz ./dist server:/var/www".to_string());

        let cargo_id = store
            .entries
            .iter()
            .find(|e| e.content.contains("cargo"))
            .unwrap()
            .id;
        store.toggle_pin(cargo_id);

        assert_eq!(store.filtered_entries(FilterTab::All, "").len(), 3);
        assert_eq!(store.filtered_entries(FilterTab::Pinned, "").len(), 1);
        assert_eq!(store.filtered_entries(FilterTab::Snippets, "").len(), 1);

        // Case-insensitive content search
        let res = store.search("RELEASE");
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].content, "cargo build --release");

        // Search matches snippet title as well
        let res_title = store.filtered_entries(FilterTab::Snippets, "deploy");
        assert_eq!(res_title.len(), 1);
        assert_eq!(res_title[0].title.as_deref(), Some("Deploy Script"));
    }

    #[test]
    fn test_json_persistence_roundtrip() {
        let path = temp_history_path("persist");
        let mut store = ClipStore::new(path.clone(), 50);
        store.add_clipboard_text("first entry".to_string());
        store.add_clipboard_text("second entry".to_string());
        store.add_snippet(Some("Email".to_string()), "hello@example.com".to_string());
        let first_id = store
            .entries
            .iter()
            .find(|e| e.content == "first entry")
            .unwrap()
            .id;
        store.toggle_pin(first_id);

        store.save().expect("save should succeed");

        let loaded = ClipStore::load_from(path.clone());
        assert_eq!(loaded.entries.len(), 3);
        assert_eq!(loaded.max_history, 50);
        assert!(loaded.entries.iter().any(|e| e.content == "first entry" && e.pinned));
        assert!(loaded.entries.iter().any(|e| e.is_snippet && e.title.as_deref() == Some("Email")));

        // Clean up temp directory
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }

    #[test]
    fn test_max_history_eviction_keeps_pinned_and_snippets() {
        let mut store = ClipStore::new(temp_history_path("limit"), 2);
        store.add_clipboard_text("pinned item".to_string());
        let pinned_id = store.entries[0].id;
        store.toggle_pin(pinned_id);

        store.add_snippet(Some("Sig".to_string()), "Best regards".to_string());
        store.add_clipboard_text("unpinned 1".to_string());
        store.add_clipboard_text("unpinned 2".to_string());
        store.add_clipboard_text("unpinned 3".to_string());

        // Only 2 unpinned regular items should remain, plus the 1 pinned item and 1 snippet.
        assert_eq!(store.entries.len(), 4);
        assert!(store.entries.iter().any(|e| e.content == "pinned item"));
        assert!(store.entries.iter().any(|e| e.is_snippet));
        assert!(store.entries.iter().any(|e| e.content == "unpinned 3"));
        assert!(store.entries.iter().any(|e| e.content == "unpinned 2"));
        assert!(!store.entries.iter().any(|e| e.content == "unpinned 1"));
    }
}
