use crate::media::ExportProgress;
use crate::model::{Project, ProjectSession};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{RwLock, broadcast};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "snake_case")]
pub enum ServerEvent {
    ProjectUpdated {
        source: String,
        summary: String,
    },
    ExportProgress(ExportProgress),
    McpAction(McpActionEntry),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpActionEntry {
    pub id: String,
    pub timestamp: String,
    pub tool: String,
    pub summary: String,
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct StateSnapshot {
    pub project: Project,
    pub can_undo: bool,
    pub can_redo: bool,
    pub dirty: bool,
    pub duration: f64,
}

pub struct AppState {
    pub session: RwLock<ProjectSession>,
    pub cache_dir: PathBuf,
    pub events_tx: broadcast::Sender<ServerEvent>,
    pub exports: RwLock<HashMap<String, ExportProgress>>,
    pub mcp_log: RwLock<Vec<McpActionEntry>>,
    pub server_port: RwLock<u16>,
    pub binary_path: String,
}

impl AppState {
    pub fn new(initial_project: Project, cache_dir: PathBuf) -> Arc<Self> {
        let (events_tx, _) = broadcast::channel(128);
        let binary_path = std::env::current_exe()
            .ok()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "kinoform".into());
        Arc::new(Self {
            session: RwLock::new(ProjectSession::new(initial_project)),
            cache_dir,
            events_tx,
            exports: RwLock::new(HashMap::new()),
            mcp_log: RwLock::new(Vec::new()),
            server_port: RwLock::new(0),
            binary_path,
        })
    }

    pub async fn snapshot(&self) -> StateSnapshot {
        let s = self.session.read().await;
        StateSnapshot {
            duration: s.project.duration(),
            project: s.project.clone(),
            can_undo: s.can_undo(),
            can_redo: s.can_redo(),
            dirty: s.dirty,
        }
    }

    pub fn notify_project_updated(&self, source: &str, summary: impl Into<String>) {
        let _ = self.events_tx.send(ServerEvent::ProjectUpdated {
            source: source.to_string(),
            summary: summary.into(),
        });
    }

    pub async fn record_mcp_action(&self, tool: &str, summary: impl Into<String>, ok: bool) {
        let entry = McpActionEntry {
            id: Uuid::new_v4().to_string(),
            timestamp: Utc::now().format("%H:%M:%S").to_string(),
            tool: tool.to_string(),
            summary: summary.into(),
            ok,
        };
        {
            let mut log = self.mcp_log.write().await;
            log.insert(0, entry.clone());
            log.truncate(60);
        }
        let _ = self.events_tx.send(ServerEvent::McpAction(entry));
    }
}

pub fn default_cache_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
        PathBuf::from(xdg).join("kinoform")
    } else if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(".cache").join("kinoform")
    } else {
        std::env::temp_dir().join("kinoform-cache")
    }
}

pub fn active_server_file() -> PathBuf {
    default_cache_dir().join("active_server.json")
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ActiveServerInfo {
    pub pid: u32,
    pub port: u16,
    pub url: String,
    pub mcp_url: String,
}

pub async fn write_active_server(port: u16) {
    let path = active_server_file();
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await.ok();
    }
    let info = ActiveServerInfo {
        pid: std::process::id(),
        port,
        url: format!("http://127.0.0.1:{port}"),
        mcp_url: format!("http://127.0.0.1:{port}/mcp"),
    };
    if let Ok(json) = serde_json::to_string_pretty(&info) {
        tokio::fs::write(path, json).await.ok();
    }
}

pub fn clear_active_server_if_owner() {
    let path = active_server_file();
    if let Ok(text) = std::fs::read_to_string(&path)
        && let Ok(info) = serde_json::from_str::<ActiveServerInfo>(&text)
            && info.pid == std::process::id() {
                let _ = std::fs::remove_file(path);
            }
}
