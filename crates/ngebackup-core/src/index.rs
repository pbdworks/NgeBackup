use crate::Result;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone)]
pub struct IndexedFileMatch {
    pub id: i64,
    pub hash: String,
    pub dest_path: PathBuf,
    pub card_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupHistoryRow {
    pub id: String,
    pub card_label: String,
    pub card_uuid: Option<String>,
    pub project_path: String,
    pub destination_name: String,
    pub started_at: String,
    pub finished_at: String,
    pub status: String,
    pub copied: usize,
    pub skipped: usize,
    pub renamed: usize,
    pub failed: usize,
    pub bytes: u64,
}

pub struct IndexDb {
    conn: Mutex<Connection>,
}

impl IndexDb {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS files (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                hash TEXT NOT NULL,
                size INTEGER NOT NULL,
                original_name TEXT NOT NULL,
                dest_path TEXT NOT NULL,
                card_label TEXT NOT NULL,
                backed_up_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_files_size_name ON files (size, original_name);
            CREATE INDEX IF NOT EXISTS idx_files_hash ON files (hash);

            CREATE TABLE IF NOT EXISTS backups (
                id TEXT PRIMARY KEY,
                card_label TEXT NOT NULL,
                card_uuid TEXT,
                project_path TEXT NOT NULL,
                destination_name TEXT NOT NULL,
                started_at TEXT NOT NULL,
                finished_at TEXT NOT NULL,
                status TEXT NOT NULL,
                copied INTEGER NOT NULL,
                skipped INTEGER NOT NULL,
                renamed INTEGER NOT NULL,
                failed INTEGER NOT NULL,
                bytes INTEGER NOT NULL
            );
            ",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn has_candidate(&self, size: u64, original_name: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("index mutex poisoned");
        let exists: i64 = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM files WHERE size = ?1 AND original_name = ?2)",
            params![size as i64, original_name],
            |row| row.get(0),
        )?;
        Ok(exists != 0)
    }

    /// Returns a destination path for `(hash, size)` only if the destination file still exists on disk.
    pub fn find_duplicate(&self, hash: &str, size: u64) -> Result<Option<PathBuf>> {
        let conn = self.conn.lock().expect("index mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT dest_path FROM files WHERE hash = ?1 AND size = ?2 ORDER BY id DESC",
        )?;
        let rows = stmt.query_map(params![hash, size as i64], |row| row.get::<_, String>(0))?;
        for row in rows {
            let dest_str = row?;
            let path = PathBuf::from(&dest_str);
            if path.exists() {
                return Ok(Some(path));
            }
        }
        Ok(None)
    }

    /// Returns existing candidates by `(size, original_name)` whose destination exists outside `exclude_project_root`.
    pub fn find_existing_candidates_outside(
        &self,
        size: u64,
        original_name: &str,
        exclude_project_root: &Path,
    ) -> Result<Vec<IndexedFileMatch>> {
        let conn = self.conn.lock().expect("index mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, hash, dest_path, card_label FROM files
             WHERE size = ?1 AND original_name = ?2
             ORDER BY id DESC",
        )?;
        let rows = stmt.query_map(params![size as i64, original_name], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, hash, dest_str, card_label) = row?;
            let path = PathBuf::from(&dest_str);
            if !path.starts_with(exclude_project_root) && path.exists() {
                out.push(IndexedFileMatch {
                    id,
                    hash,
                    dest_path: path,
                    card_label,
                });
            }
        }
        Ok(out)
    }

    /// Returns a destination path for `(hash, size)` only if it lives inside `project_root` and still exists on disk.
    pub fn find_duplicate_in_dir(
        &self,
        hash: &str,
        size: u64,
        project_root: &Path,
    ) -> Result<Option<PathBuf>> {
        let conn = self.conn.lock().expect("index mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT dest_path FROM files WHERE hash = ?1 AND size = ?2 ORDER BY id DESC",
        )?;
        let rows = stmt.query_map(params![hash, size as i64], |row| row.get::<_, String>(0))?;
        for row in rows {
            let dest_str = row?;
            let path = PathBuf::from(&dest_str);
            if path.starts_with(project_root) && path.exists() {
                return Ok(Some(path));
            }
        }
        Ok(None)
    }

    /// Returns a verified `(hash, size)` match whose destination exists outside `exclude_project_root`.
    pub fn find_duplicate_match_outside(
        &self,
        hash: &str,
        size: u64,
        exclude_project_root: &Path,
    ) -> Result<Option<IndexedFileMatch>> {
        let conn = self.conn.lock().expect("index mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, hash, dest_path, card_label FROM files
             WHERE hash = ?1 AND size = ?2
             ORDER BY id DESC",
        )?;
        let rows = stmt.query_map(params![hash, size as i64], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?;
        for row in rows {
            let (id, row_hash, dest_str, card_label) = row?;
            let path = PathBuf::from(&dest_str);
            if !path.starts_with(exclude_project_root) && path.exists() {
                return Ok(Some(IndexedFileMatch {
                    id,
                    hash: row_hash,
                    dest_path: path,
                    card_label,
                }));
            }
        }
        Ok(None)
    }

    pub fn update_file_dest(
        &self,
        id: i64,
        new_dest_path: &Path,
        backed_up_at: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("index mutex poisoned");
        conn.execute(
            "UPDATE files SET dest_path = ?1, backed_up_at = ?2 WHERE id = ?3",
            params![
                new_dest_path.to_string_lossy().as_ref(),
                backed_up_at,
                id
            ],
        )?;
        Ok(())
    }

    pub fn insert_file(
        &self,
        hash: &str,
        size: u64,
        original_name: &str,
        dest_path: &Path,
        card_label: &str,
        backed_up_at: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("index mutex poisoned");
        conn.execute(
            "INSERT INTO files (hash, size, original_name, dest_path, card_label, backed_up_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                hash,
                size as i64,
                original_name,
                dest_path.to_string_lossy().as_ref(),
                card_label,
                backed_up_at,
            ],
        )?;
        Ok(())
    }

    pub fn record_backup(&self, row: &BackupHistoryRow) -> Result<()> {
        let conn = self.conn.lock().expect("index mutex poisoned");
        conn.execute(
            "INSERT OR REPLACE INTO backups
             (id, card_label, card_uuid, project_path, destination_name, started_at, finished_at, status, copied, skipped, renamed, failed, bytes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                row.id,
                row.card_label,
                row.card_uuid,
                row.project_path,
                row.destination_name,
                row.started_at,
                row.finished_at,
                row.status,
                row.copied as i64,
                row.skipped as i64,
                row.renamed as i64,
                row.failed as i64,
                row.bytes as i64,
            ],
        )?;
        Ok(())
    }

    pub fn history(&self, limit: usize) -> Result<Vec<BackupHistoryRow>> {
        let conn = self.conn.lock().expect("index mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, card_label, card_uuid, project_path, destination_name,
                    started_at, finished_at, status, copied, skipped, renamed, failed, bytes
             FROM backups
             ORDER BY started_at DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(BackupHistoryRow {
                id: row.get(0)?,
                card_label: row.get(1)?,
                card_uuid: row.get(2)?,
                project_path: row.get(3)?,
                destination_name: row.get(4)?,
                started_at: row.get(5)?,
                finished_at: row.get(6)?,
                status: row.get(7)?,
                copied: row.get::<_, i64>(8)? as usize,
                skipped: row.get::<_, i64>(9)? as usize,
                renamed: row.get::<_, i64>(10)? as usize,
                failed: row.get::<_, i64>(11)? as usize,
                bytes: row.get::<_, i64>(12)? as u64,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn delete_backup(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("index mutex poisoned");
        let affected = conn.execute("DELETE FROM backups WHERE id = ?1", params![id])?;
        Ok(affected > 0)
    }

    pub fn clear_backups(&self) -> Result<usize> {
        let conn = self.conn.lock().expect("index mutex poisoned");
        let affected = conn.execute("DELETE FROM backups", [])?;
        Ok(affected)
    }
}
