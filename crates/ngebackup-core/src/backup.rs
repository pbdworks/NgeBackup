use crate::classify::{scan_and_classify, MediaKind, PlannedFile};
use crate::index::{BackupHistoryRow, IndexDb, IndexedFileMatch};
use crate::naming::{parse_project_folder, project_folder_name, unique_dest_name};
use crate::{CoreError, Result};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File, FileTimes, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use uuid::Uuid;
use xxhash_rust::xxh3::Xxh3;

const CHUNK_SIZE: usize = 4 * 1024 * 1024; // 4 MiB
const PROGRESS_MIN_INTERVAL: Duration = Duration::from_millis(100); // <= 10/s

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupTarget {
    Existing(PathBuf),
    New { date: NaiveDate, name: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DuplicatePolicy {
    #[default]
    Skip,
    CopyAgain,
    MoveExisting,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicatePrecheck {
    pub duplicate_count: usize,
    pub total_files: usize,
    pub existing_projects: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupJob {
    pub id: Uuid,
    pub card_id: Uuid,
    pub card_label: String,
    pub card_uuid: Option<String>,
    pub card_mount: PathBuf,
    pub destination_name: String,
    pub destination_root: PathBuf,
    pub target: BackupTarget,
    pub eject_after: bool,
    #[serde(default)]
    pub duplicate_policy: DuplicatePolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProgressPhase {
    Scanning,
    Copying,
    Verifying,
    Done,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupProgress {
    pub job_id: Uuid,
    pub card_id: Uuid,
    pub phase: ProgressPhase,
    pub files_done: usize,
    pub files_total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub speed_bps: f64,
    pub eta_secs: Option<u64>,
    pub current_file: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileOutcome {
    Copied,
    Renamed,
    Moved,
    SkippedDuplicate,
    Failed(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileReport {
    pub src: PathBuf,
    pub dest: Option<PathBuf>,
    pub hash: Option<String>,
    pub size: u64,
    pub outcome: FileOutcome,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupReport {
    pub job_id: Uuid,
    pub card_id: Uuid,
    pub project_path: PathBuf,
    pub started_at: String,
    pub finished_at: String,
    pub copied: usize,
    pub skipped: usize,
    pub renamed: usize,
    #[serde(default)]
    pub moved: usize,
    pub failed: usize,
    pub bytes_copied: u64,
    pub cancelled: bool,
    pub all_verified: bool,
    pub eject_after: bool,
    pub files: Vec<FileReport>,
}

fn format_xxh3(val: u64) -> String {
    format!("{val:016x}")
}

fn hash_file_with_cancel(path: &Path, cancel: &AtomicBool) -> Result<String> {
    let mut f = File::open(path)?;
    let mut hasher = Xxh3::new();
    let mut buf = vec![0u8; CHUNK_SIZE];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(CoreError::Cancelled);
        }
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format_xxh3(hasher.digest()))
}

#[cfg(target_os = "linux")]
fn advise_dontneed(file: &File) {
    use std::os::unix::io::AsRawFd;
    unsafe {
        libc::posix_fadvise(file.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED);
    }
}

#[cfg(not(target_os = "linux"))]
fn advise_dontneed(_file: &File) {}

fn temp_part_path(dir: &Path, filename: &str) -> PathBuf {
    dir.join(format!(".{filename}.ngebackup-part"))
}

struct ProgressEmitter<F: FnMut(BackupProgress)> {
    cb: F,
    last_emit: Instant,
    last_bytes_sample: u64,
    last_sample_time: Instant,
    ema_speed_bps: f64,
}

impl<F: FnMut(BackupProgress)> ProgressEmitter<F> {
    fn new(cb: F) -> Self {
        let now = Instant::now();
        Self {
            cb,
            last_emit: now - PROGRESS_MIN_INTERVAL,
            last_bytes_sample: 0,
            last_sample_time: now,
            ema_speed_bps: 0.0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn update(
        &mut self,
        job: &BackupJob,
        phase: ProgressPhase,
        files_done: usize,
        files_total: usize,
        bytes_done: u64,
        bytes_total: u64,
        current_file: &str,
        force: bool,
    ) {
        let now = Instant::now();
        if !force && now.duration_since(self.last_emit) < PROGRESS_MIN_INTERVAL {
            return;
        }
        let dt = now.duration_since(self.last_sample_time).as_secs_f64();
        if dt > 0.05 && bytes_done >= self.last_bytes_sample {
            let inst_bps = (bytes_done - self.last_bytes_sample) as f64 / dt;
            if self.ema_speed_bps == 0.0 {
                self.ema_speed_bps = inst_bps;
            } else {
                self.ema_speed_bps = 0.3 * inst_bps + 0.7 * self.ema_speed_bps;
            }
            self.last_bytes_sample = bytes_done;
            self.last_sample_time = now;
        }

        let eta_secs = if self.ema_speed_bps > 1.0 && bytes_total > bytes_done {
            Some(((bytes_total - bytes_done) as f64 / self.ema_speed_bps).ceil() as u64)
        } else {
            None
        };

        self.last_emit = now;
        (self.cb)(BackupProgress {
            job_id: job.id,
            card_id: job.card_id,
            phase,
            files_done,
            files_total,
            bytes_done,
            bytes_total,
            speed_bps: self.ema_speed_bps,
            eta_secs,
            current_file: current_file.to_string(),
        });
    }
}

pub fn resolve_project_path(destination_root: &Path, target: &BackupTarget) -> Result<PathBuf> {
    match target {
        BackupTarget::Existing(p) => Ok(p.clone()),
        BackupTarget::New { date, name } => {
            let folder = project_folder_name(*date, name)?;
            Ok(destination_root.join(folder))
        }
    }
}

fn extract_project_display_name(dest_file: &Path) -> Option<String> {
    let media_dir = dest_file.parent()?;
    let project_dir = media_dir.parent()?;
    let folder_name = project_dir.file_name()?.to_str()?;
    if let Some((_, display)) = parse_project_folder(folder_name) {
        Some(display)
    } else {
        Some(folder_name.to_string())
    }
}

pub fn precheck_from_items(
    items: &[(String, u64)],
    target_project_path: &Path,
    index: &IndexDb,
) -> Result<DuplicatePrecheck> {
    let mut duplicate_count = 0usize;
    let mut existing_projects = Vec::new();
    let mut seen = HashSet::new();

    for (name, size) in items {
        let matches =
            index.find_existing_candidates_outside(*size, name, target_project_path)?;
        if let Some(first) = matches.first() {
            duplicate_count += 1;
            if let Some(display) = extract_project_display_name(&first.dest_path) {
                if seen.insert(display.clone()) {
                    existing_projects.push(display);
                }
            }
        }
    }

    Ok(DuplicatePrecheck {
        duplicate_count,
        total_files: items.len(),
        existing_projects,
    })
}

pub fn precheck_existing_backups(
    card_mount: &Path,
    destination_root: &Path,
    target: &BackupTarget,
    index: &IndexDb,
) -> Result<DuplicatePrecheck> {
    let target_project_path = resolve_project_path(destination_root, target)?;
    let planned = scan_and_classify(card_mount)?;
    let items: Vec<(String, u64)> = planned
        .iter()
        .map(|pf| {
            let name = pf
                .src
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("file")
                .to_string();
            (name, pf.size)
        })
        .collect();
    precheck_from_items(&items, &target_project_path, index)
}

pub fn run_backup<F>(
    job: &BackupJob,
    index: &IndexDb,
    progress_cb: F,
    cancel: Arc<AtomicBool>,
) -> Result<BackupReport>
where
    F: FnMut(BackupProgress),
{
    let started_at = Utc::now().to_rfc3339();
    let mut emitter = ProgressEmitter::new(progress_cb);

    let project_path = resolve_project_path(&job.destination_root, &job.target)?;

    emitter.update(
        job,
        ProgressPhase::Scanning,
        0,
        0,
        0,
        0,
        "",
        true,
    );

    let planned = scan_and_classify(&job.card_mount)?;
    let files_total = planned.len();
    let bytes_total: u64 = planned.iter().map(|p| p.size).sum();

    if !job.destination_root.exists() {
        fs::create_dir_all(&job.destination_root)?;
    }
    if job.duplicate_policy != DuplicatePolicy::MoveExisting {
        let available = fs2::available_space(&job.destination_root)?;
        if available < bytes_total {
            return Err(CoreError::InsufficientSpace {
                needed: bytes_total,
                available,
            });
        }
    }

    let mut file_reports = Vec::with_capacity(files_total);
    let mut copied = 0usize;
    let mut skipped = 0usize;
    let mut renamed = 0usize;
    let mut moved = 0usize;
    let mut failed = 0usize;
    let mut bytes_copied = 0u64;
    let mut bytes_done = 0u64;
    let mut cancelled = false;
    let mut moved_from_dirs = HashSet::new();

    for (idx, pf) in planned.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }

        let filename = pf
            .src
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file")
            .to_string();

        emitter.update(
            job,
            ProgressPhase::Copying,
            idx,
            files_total,
            bytes_done,
            bytes_total,
            &filename,
            false,
        );

        let subdir_name = match pf.kind {
            MediaKind::Photo => "Photo",
            MediaKind::Video => "Video",
        };
        let target_dir = project_path.join(subdir_name);

        match process_single_file(
            job,
            index,
            pf,
            &filename,
            &project_path,
            &target_dir,
            &cancel,
            &mut moved_from_dirs,
            &mut |phase, chunk_bytes| {
                bytes_done = bytes_done.saturating_add(chunk_bytes);
                emitter.update(
                    job,
                    phase,
                    idx,
                    files_total,
                    bytes_done,
                    bytes_total,
                    &filename,
                    false,
                );
            },
        ) {
            Ok(outcome_report) => {
                match &outcome_report.outcome {
                    FileOutcome::Copied => {
                        copied += 1;
                        bytes_copied = bytes_copied.saturating_add(pf.size);
                    }
                    FileOutcome::Renamed => {
                        renamed += 1;
                        bytes_copied = bytes_copied.saturating_add(pf.size);
                    }
                    FileOutcome::Moved => {
                        moved += 1;
                        bytes_copied = bytes_copied.saturating_add(pf.size);
                    }
                    FileOutcome::SkippedDuplicate => {
                        skipped += 1;
                        // Ensure bytes_done advances for skipped files so progress reaches 100%
                        bytes_done = bytes_done.saturating_add(pf.size);
                    }
                    FileOutcome::Failed(_) => {
                        failed += 1;
                    }
                }
                file_reports.push(outcome_report);
            }
            Err(CoreError::Cancelled) => {
                cancelled = true;
                break;
            }
            Err(e) => {
                failed += 1;
                file_reports.push(FileReport {
                    src: pf.src.clone(),
                    dest: None,
                    hash: None,
                    size: pf.size,
                    outcome: FileOutcome::Failed(e.to_string()),
                });
            }
        }
    }

    if !cancelled {
        for media_dir in moved_from_dirs {
            if fs::remove_dir(&media_dir).is_ok() {
                if let Some(proj_dir) = media_dir.parent() {
                    let _ = fs::remove_dir(proj_dir);
                }
            }
        }
    }

    let finished_at = Utc::now().to_rfc3339();
    let all_verified = failed == 0 && !cancelled;

    emitter.update(
        job,
        ProgressPhase::Done,
        if cancelled { file_reports.len() } else { files_total },
        files_total,
        bytes_done,
        bytes_total,
        "",
        true,
    );

    let status_str = if cancelled {
        "cancelled"
    } else if failed > 0 {
        "failed"
    } else {
        "done"
    };

    let history_row = BackupHistoryRow {
        id: job.id.to_string(),
        card_label: job.card_label.clone(),
        card_uuid: job.card_uuid.clone(),
        project_path: project_path.to_string_lossy().into_owned(),
        destination_name: job.destination_name.clone(),
        started_at: started_at.clone(),
        finished_at: finished_at.clone(),
        status: status_str.to_string(),
        copied: copied + moved,
        skipped,
        renamed,
        failed,
        bytes: bytes_copied,
    };
    let _ = index.record_backup(&history_row);

    Ok(BackupReport {
        job_id: job.id,
        card_id: job.card_id,
        project_path,
        started_at,
        finished_at,
        copied,
        skipped,
        renamed,
        moved,
        failed,
        bytes_copied,
        cancelled,
        all_verified,
        eject_after: job.eject_after,
        files: file_reports,
    })
}

fn preserve_mtime(path: &Path, mtime_secs: i64) {
    if mtime_secs >= 0 {
        if let Ok(f) = OpenOptions::new().write(true).open(path) {
            let mtime = SystemTime::UNIX_EPOCH + Duration::from_secs(mtime_secs as u64);
            let _ = f.set_times(FileTimes::new().set_modified(mtime));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn move_file_verified(
    src_existing: &Path,
    final_dest: &Path,
    expected_hash: &str,
    size: u64,
    mtime_secs: i64,
    filename: &str,
    target_dir: &Path,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(ProgressPhase, u64),
) -> Result<()> {
    if fs::rename(src_existing, final_dest).is_ok() {
        on_progress(ProgressPhase::Copying, size);
        return Ok(());
    }

    // Cross-device fallback: stream-copy, verify checksum, rename, then remove source.
    let part_path = temp_part_path(target_dir, filename);
    let copy_res: Result<String> = (|| {
        let mut src_file = File::open(src_existing)?;
        let mut part_file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&part_path)?;
        let mut hasher = Xxh3::new();
        let mut buf = vec![0u8; CHUNK_SIZE];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(CoreError::Cancelled);
            }
            let n = src_file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            part_file.write_all(&buf[..n])?;
            hasher.update(&buf[..n]);
            on_progress(ProgressPhase::Copying, n as u64);
        }
        part_file.sync_all()?;
        advise_dontneed(&part_file);
        Ok(format_xxh3(hasher.digest()))
    })();

    let copied_hash = match copy_res {
        Ok(h) => h,
        Err(e) => {
            let _ = fs::remove_file(&part_path);
            return Err(e);
        }
    };

    if copied_hash != expected_hash {
        let _ = fs::remove_file(&part_path);
        return Err(CoreError::Io(std::io::Error::other(
            "VerifyMismatch during cross-device move",
        )));
    }

    on_progress(ProgressPhase::Verifying, 0);
    let verify_hash = match hash_file_with_cancel(&part_path, cancel) {
        Ok(h) => h,
        Err(e) => {
            let _ = fs::remove_file(&part_path);
            return Err(e);
        }
    };
    if verify_hash != expected_hash {
        let _ = fs::remove_file(&part_path);
        return Err(CoreError::Io(std::io::Error::other(
            "VerifyMismatch after cross-device move",
        )));
    }

    if let Err(e) = fs::rename(&part_path, final_dest) {
        let _ = fs::remove_file(&part_path);
        return Err(e.into());
    }
    preserve_mtime(final_dest, mtime_secs);
    fs::remove_file(src_existing)?;
    Ok(())
}

fn find_verified_move_match(
    job: &BackupJob,
    index: &IndexDb,
    pf: &PlannedFile,
    filename: &str,
    project_path: &Path,
    cancel: &AtomicBool,
) -> Result<Option<IndexedFileMatch>> {
    let candidates = index.find_existing_candidates_outside(pf.size, filename, project_path)?;
    for cand in &candidates {
        if cand.card_label == job.card_label {
            if let Ok(meta) = fs::metadata(&cand.dest_path) {
                if meta.len() == pf.size {
                    if let Ok(local_hash) = hash_file_with_cancel(&cand.dest_path, cancel) {
                        if local_hash == cand.hash {
                            return Ok(Some(cand.clone()));
                        }
                    }
                }
            }
        }
    }

    if !candidates.is_empty() {
        let src_hash = hash_file_with_cancel(&pf.src, cancel)?;
        return index.find_duplicate_match_outside(&src_hash, pf.size, project_path);
    }

    Ok(None)
}

#[allow(clippy::too_many_arguments)]
fn process_single_file(
    job: &BackupJob,
    index: &IndexDb,
    pf: &PlannedFile,
    filename: &str,
    project_path: &Path,
    target_dir: &Path,
    cancel: &AtomicBool,
    moved_from_dirs: &mut HashSet<PathBuf>,
    on_progress: &mut dyn FnMut(ProgressPhase, u64),
) -> Result<FileReport> {
    let default_dest = target_dir.join(filename);

    // Same-project fast check so re-running into the exact same folder avoids redundant card reads
    if let Ok(meta) = fs::metadata(&default_dest) {
        if meta.len() == pf.size {
            let src_hash = hash_file_with_cancel(&pf.src, cancel)?;
            if hash_file_with_cancel(&default_dest, cancel).ok().as_deref() == Some(src_hash.as_str()) {
                return Ok(FileReport {
                    src: pf.src.clone(),
                    dest: Some(default_dest),
                    hash: Some(src_hash),
                    size: pf.size,
                    outcome: FileOutcome::SkippedDuplicate,
                });
            }
        }
    }

    match job.duplicate_policy {
        DuplicatePolicy::Skip => {
            if index.has_candidate(pf.size, filename)? {
                let src_hash = hash_file_with_cancel(&pf.src, cancel)?;
                if let Some(existing_dest) = index.find_duplicate(&src_hash, pf.size)? {
                    return Ok(FileReport {
                        src: pf.src.clone(),
                        dest: Some(existing_dest),
                        hash: Some(src_hash),
                        size: pf.size,
                        outcome: FileOutcome::SkippedDuplicate,
                    });
                }
            }
        }
        DuplicatePolicy::MoveExisting => {
            if let Some(existing_match) =
                find_verified_move_match(job, index, pf, filename, project_path, cancel)?
            {
                fs::create_dir_all(target_dir)?;
                let final_dest = if default_dest.exists() {
                    let existing_hash = hash_file_with_cancel(&default_dest, cancel).ok();
                    if existing_hash.as_deref() == Some(existing_match.hash.as_str()) {
                        return Ok(FileReport {
                            src: pf.src.clone(),
                            dest: Some(default_dest),
                            hash: Some(existing_match.hash),
                            size: pf.size,
                            outcome: FileOutcome::SkippedDuplicate,
                        });
                    }
                    unique_dest_name(target_dir, filename)
                } else {
                    default_dest
                };

                move_file_verified(
                    &existing_match.dest_path,
                    &final_dest,
                    &existing_match.hash,
                    pf.size,
                    pf.mtime_secs,
                    filename,
                    target_dir,
                    cancel,
                    on_progress,
                )?;

                let now_str = Utc::now().to_rfc3339();
                index.update_file_dest(existing_match.id, &final_dest, &now_str)?;
                if let Some(parent) = existing_match.dest_path.parent() {
                    moved_from_dirs.insert(parent.to_path_buf());
                }

                return Ok(FileReport {
                    src: pf.src.clone(),
                    dest: Some(final_dest),
                    hash: Some(existing_match.hash),
                    size: pf.size,
                    outcome: FileOutcome::Moved,
                });
            }
        }
        DuplicatePolicy::CopyAgain => {}
    }

    // Create target Photo/ or Video/ directory lazily
    fs::create_dir_all(target_dir)?;

    // Stream copy (4 MiB buffer) to .<name>.ngebackup-part while hashing
    let part_path = temp_part_path(target_dir, filename);
    let copy_result: Result<String> = (|| {
        let mut src_file = File::open(&pf.src)?;
        let mut part_file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&part_path)?;
        let mut hasher = Xxh3::new();
        let mut buf = vec![0u8; CHUNK_SIZE];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(CoreError::Cancelled);
            }
            let n = src_file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            part_file.write_all(&buf[..n])?;
            hasher.update(&buf[..n]);
            on_progress(ProgressPhase::Copying, n as u64);
        }
        part_file.sync_all()?;
        advise_dontneed(&part_file);
        Ok(format_xxh3(hasher.digest()))
    })();

    let src_hash = match copy_result {
        Ok(h) => h,
        Err(e) => {
            let _ = fs::remove_file(&part_path);
            return Err(e);
        }
    };

    // Post-hash duplicate check scoped by policy
    let dup_after_hash = match job.duplicate_policy {
        DuplicatePolicy::Skip => index.find_duplicate(&src_hash, pf.size)?,
        DuplicatePolicy::CopyAgain | DuplicatePolicy::MoveExisting => {
            index.find_duplicate_in_dir(&src_hash, pf.size, project_path)?
        }
    };
    if let Some(existing_dest) = dup_after_hash {
        let _ = fs::remove_file(&part_path);
        return Ok(FileReport {
            src: pf.src.clone(),
            dest: Some(existing_dest),
            hash: Some(src_hash),
            size: pf.size,
            outcome: FileOutcome::SkippedDuplicate,
        });
    }

    // Re-read temp file and verify checksum
    on_progress(ProgressPhase::Verifying, 0);
    let verify_hash = match hash_file_with_cancel(&part_path, cancel) {
        Ok(h) => h,
        Err(e) => {
            let _ = fs::remove_file(&part_path);
            return Err(e);
        }
    };

    if verify_hash != src_hash {
        let _ = fs::remove_file(&part_path);
        return Ok(FileReport {
            src: pf.src.clone(),
            dest: None,
            hash: Some(src_hash),
            size: pf.size,
            outcome: FileOutcome::Failed("VerifyMismatch".to_string()),
        });
    }

    // Check collision at final destination
    let (final_dest, outcome) = if default_dest.exists() {
        let existing_hash = hash_file_with_cancel(&default_dest, cancel).ok();
        if existing_hash.as_deref() == Some(src_hash.as_str()) {
            let _ = fs::remove_file(&part_path);
            return Ok(FileReport {
                src: pf.src.clone(),
                dest: Some(default_dest),
                hash: Some(src_hash),
                size: pf.size,
                outcome: FileOutcome::SkippedDuplicate,
            });
        }
        (
            unique_dest_name(target_dir, filename),
            FileOutcome::Renamed,
        )
    } else {
        (default_dest, FileOutcome::Copied)
    };

    // Rename temp -> final, preserve mtime, insert into index
    if let Err(e) = fs::rename(&part_path, &final_dest) {
        let _ = fs::remove_file(&part_path);
        return Err(e.into());
    }
    preserve_mtime(&final_dest, pf.mtime_secs);

    let now_str = Utc::now().to_rfc3339();
    index.insert_file(
        &src_hash,
        pf.size,
        filename,
        &final_dest,
        &job.card_label,
        &now_str,
    )?;

    Ok(FileReport {
        src: pf.src.clone(),
        dest: Some(final_dest),
        hash: Some(src_hash),
        size: pf.size,
        outcome,
    })
}

/// Deletes only source files confirmed by copy+verify or duplicate hash match.
/// Refuses unless `report.all_verified` is true (`failed == 0 && !cancelled`).
pub fn delete_verified_sources(report: &BackupReport) -> Result<usize> {
    if !report.all_verified || report.failed > 0 || report.cancelled {
        return Err(CoreError::UnsafeDelete);
    }

    let mut deleted = 0usize;
    for f in &report.files {
        match f.outcome {
            FileOutcome::Copied
            | FileOutcome::Renamed
            | FileOutcome::Moved
            | FileOutcome::SkippedDuplicate => {
                if f.src.exists() {
                    fs::remove_file(&f.src)?;
                    deleted += 1;
                }
            }
            FileOutcome::Failed(_) => {
                return Err(CoreError::UnsafeDelete);
            }
        }
    }
    Ok(deleted)
}
