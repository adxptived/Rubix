use crate::queue::{DownloadJob, JobStatus};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Persistent download history stored at `%APPDATA%/Rubix/history.json`
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct DownloadHistory {
    pub jobs: Vec<HistoryEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub url: String,
    pub title: Option<String>,
    pub status: String,
    pub created_at: String,
    pub completed_at: Option<String>,
    pub error: Option<String>,
}

impl DownloadHistory {
    pub fn path() -> PathBuf {
        let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
        PathBuf::from(appdata).join("Rubix").join("history.json")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let p = Self::path();
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(p, serde_json::to_string_pretty(self)?)
    }

    /// Add a completed/failed job to history
    pub fn add_entry(&mut self, job: &DownloadJob) {
        let now = chrono::Utc::now().to_rfc3339();
        self.jobs.push(HistoryEntry {
            url: job.url.clone(),
            title: job.metadata.as_ref().map(|m| m.title.clone()),
            status: format!("{:?}", job.status),
            created_at: now.clone(),
            completed_at: if matches!(job.status, JobStatus::Done | JobStatus::Failed | JobStatus::Cancelled) {
                Some(now)
            } else {
                None
            },
            error: job.error.clone(),
        });

        // Keep only last 100 entries
        if self.jobs.len() > 100 {
            self.jobs = self.jobs.split_off(self.jobs.len() - 100);
        }
    }
}
