use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use anyhow::{anyhow, Context, Result};
use chrono::Local;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use crate::config::to_extended_win_path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryRecord {
    pub id: i64,
    pub task_uuid: String,
    pub url: String,
    pub title: String,
    pub format_label: String,
    pub output_path: Option<String>,
    pub status: String,
    pub error_message: Option<String>,
    pub finished_at: String,
}

#[derive(Debug, Clone)]
pub struct NewHistoryRecord {
    pub task_uuid: String,
    pub url: String,
    pub title: String,
    pub format_label: String,
    pub output_path: Option<String>,
    pub status: String,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone)]
pub struct HistoryStore {
    conn: Arc<Mutex<Connection>>,
}

impl HistoryStore {
    pub fn new(db_path: PathBuf) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(to_extended_win_path(parent))
                .with_context(|| format!("No se pudo crear directorio SQLite {:?}", parent))?;
        }
        let conn = Connection::open(&db_path)
            .with_context(|| format!("No se pudo abrir la base SQLite {:?}", db_path))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA busy_timeout = 5000;
             CREATE TABLE IF NOT EXISTS download_history (
                 id            INTEGER PRIMARY KEY AUTOINCREMENT,
                 task_uuid     TEXT NOT NULL,
                 url           TEXT NOT NULL,
                 title         TEXT NOT NULL,
                 format_label  TEXT NOT NULL,
                 output_path   TEXT,
                 status        TEXT NOT NULL,
                 error_message TEXT,
                 finished_at   TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_history_finished_at
                 ON download_history(id DESC);",
        )
        .context("Error inicializando esquema SQLite de historial")?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn insert_record(&self, rec: &NewHistoryRecord) -> Result<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| anyhow!("Lock de SQLite envenenado"))?;
        let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        conn.execute(
            "INSERT INTO download_history
             (task_uuid, url, title, format_label, output_path, status, error_message, finished_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                rec.task_uuid,
                rec.url,
                rec.title,
                rec.format_label,
                rec.output_path,
                rec.status,
                rec.error_message,
                timestamp,
            ],
        )
        .context("No se pudo insertar registro en download_history")?;
        Ok(())
    }

    pub fn list_recent(&self, limit: usize) -> Result<Vec<HistoryRecord>> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| anyhow!("Lock de SQLite envenenado"))?;
        let mut stmt = conn.prepare(
            "SELECT id, task_uuid, url, title, format_label, output_path, status, error_message, finished_at
             FROM download_history
             ORDER BY id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(HistoryRecord {
                id: row.get(0)?,
                task_uuid: row.get(1)?,
                url: row.get(2)?,
                title: row.get(3)?,
                format_label: row.get(4)?,
                output_path: row.get(5)?,
                status: row.get(6)?,
                error_message: row.get(7)?,
                finished_at: row.get(8)?,
            })
        })?;
        let mut records = Vec::new();
        for item in rows {
            records.push(item?);
        }
        Ok(records)
    }

    pub fn clear_history(&self) -> Result<()> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| anyhow!("Lock de SQLite envenenado"))?;
        conn.execute("DELETE FROM download_history", [])?;
        Ok(())
    }
}
