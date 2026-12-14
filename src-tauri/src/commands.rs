use crate::updater::{
    check_for_updates as core_check_for_updates,
    download_and_install_update as core_download_and_install_update, get_app_version_info,
    AppVersionInfo, UpdateInfo,
};
use crate::AppState;
use chrono::NaiveDate;
use ngebackup_core::backup::{
    delete_verified_sources, precheck_existing_backups, precheck_from_items, resolve_project_path,
    BackupJob, BackupTarget, DuplicatePolicy, DuplicatePrecheck,
};
use ngebackup_core::card::{Card, CardStatus};
use ngebackup_core::eject::eject_device;
use ngebackup_core::index::BackupHistoryRow;
use ngebackup_core::projects::{list_projects as core_list_projects, ProjectEntry};
use ngebackup_core::settings::{save_settings as persist_settings, Destination, Settings};
use ngebackup_core::thumbs::{list_media_items, write_jpeg_bytes_atomic, MediaItem};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectChoice {
    Existing(PathBuf),
    New { date: NaiveDate, name: String },
}

#[derive(Debug, Deserialize)]
pub struct PrecheckBackupRequest {
    pub card_id: Uuid,
    pub destination_id: String,
    pub project: ProjectChoice,
}

#[derive(Debug, Deserialize)]
pub struct StartBackupRequest {
    pub card_id: Uuid,
    pub destination_id: String,
    pub project: ProjectChoice,
    pub eject_after: bool,
    #[serde(default)]
    pub duplicate_policy: DuplicatePolicy,
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    let guard = state.settings.lock().map_err(|e| e.to_string())?;
    Ok(guard.clone().with_online_status())
}

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<Settings, String> {
    let mut guard = state.settings.lock().map_err(|e| e.to_string())?;
    persist_settings(&state.settings_path, &settings).map_err(|e| e.to_string())?;
    *guard = settings.clone().with_online_status();

    let autolaunch = app.autolaunch();
    if settings.autostart {
        let _ = autolaunch.enable();
    } else {
        let _ = autolaunch.disable();
    }

    if let Ok(tray_guard) = state.tray_handles.lock() {
        if let Some(handles) = tray_guard.as_ref() {
            handles.update_language(&settings.language);
        }
    }

    Ok(guard.clone())
}

#[tauri::command]
pub fn add_destination(
    state: State<'_, AppState>,
    name: String,
    path: String,
) -> Result<Settings, String> {
    let trimmed_name = name.trim().to_string();
    if trimmed_name.is_empty() {
        return Err("Destination name cannot be empty".to_string());
    }
    let dest_path = PathBuf::from(path);
    let mut guard = state.settings.lock().map_err(|e| e.to_string())?;
    let id = Uuid::new_v4().to_string();
    guard.destinations.push(Destination {
        id: id.clone(),
        name: trimmed_name,
        path: dest_path,
        online: false,
    });
    if guard.last_destination_id.is_none() {
        guard.last_destination_id = Some(id);
    }
    persist_settings(&state.settings_path, &guard).map_err(|e| e.to_string())?;
    *guard = guard.clone().with_online_status();
    Ok(guard.clone())
}

#[tauri::command]
pub fn remove_destination(state: State<'_, AppState>, id: String) -> Result<Settings, String> {
    let mut guard = state.settings.lock().map_err(|e| e.to_string())?;
    guard.destinations.retain(|d| d.id != id);
    if guard.last_destination_id.as_deref() == Some(id.as_str()) {
        guard.last_destination_id = guard.destinations.first().map(|d| d.id.clone());
    }
    persist_settings(&state.settings_path, &guard).map_err(|e| e.to_string())?;
    *guard = guard.clone().with_online_status();
    Ok(guard.clone())
}

#[tauri::command]
pub fn list_cards(state: State<'_, AppState>) -> Result<Vec<Card>, String> {
    let guard = state.cards.lock().map_err(|e| e.to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub fn list_projects(
    state: State<'_, AppState>,
    destination_id: String,
) -> Result<Vec<ProjectEntry>, String> {
    let guard = state.settings.lock().map_err(|e| e.to_string())?;
    let dest = guard
        .destinations
        .iter()
        .find(|d| d.id == destination_id)
        .ok_or_else(|| "Destination not found".to_string())?;
    core_list_projects(&dest.path).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn precheck_backup(
    state: State<'_, AppState>,
    request: PrecheckBackupRequest,
) -> Result<DuplicatePrecheck, String> {
    let card_mount = {
        let cards = state.cards.lock().map_err(|e| e.to_string())?;
        cards
            .iter()
            .find(|c| c.id == request.card_id)
            .map(|c| c.mount_point.clone())
            .ok_or_else(|| "Card not found".to_string())?
    };

    let dest_root = {
        let settings = state.settings.lock().map_err(|e| e.to_string())?;
        settings
            .destinations
            .iter()
            .find(|d| d.id == request.destination_id)
            .map(|d| d.path.clone())
            .ok_or_else(|| "Destination not found".to_string())?
    };

    let target = match request.project {
        ProjectChoice::Existing(p) => BackupTarget::Existing(p),
        ProjectChoice::New { date, name } => BackupTarget::New { date, name },
    };

    let cached_items = state
        .media_cache
        .lock()
        .ok()
        .and_then(|c| c.get(&request.card_id).cloned())
        .map(|items| {
            items
                .into_iter()
                .map(|m| (m.name, m.size))
                .collect::<Vec<_>>()
        });

    let index = Arc::clone(&state.index);
    if let Some(items) = cached_items {
        let target_project_path = resolve_project_path(&dest_root, &target).map_err(|e| e.to_string())?;
        return precheck_from_items(&items, &target_project_path, &index)
            .map_err(|e| e.to_string());
    }

    tauri::async_runtime::spawn_blocking(move || {
        precheck_existing_backups(&card_mount, &dest_root, &target, &index).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn start_backup(
    state: State<'_, AppState>,
    request: StartBackupRequest,
) -> Result<Uuid, String> {
    let card = {
        let cards = state.cards.lock().map_err(|e| e.to_string())?;
        cards
            .iter()
            .find(|c| c.id == request.card_id)
            .cloned()
            .ok_or_else(|| "Card not found".to_string())?
    };

    if card.status == CardStatus::Ejected {
        return Err("Card is already ejected".to_string());
    }

    let (dest_name, dest_root) = {
        let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
        let dest = settings
            .destinations
            .iter()
            .find(|d| d.id == request.destination_id)
            .cloned()
            .ok_or_else(|| "Destination not found".to_string())?;
        if !dest.path.exists() || !dest.path.is_dir() {
            return Err("Destination drive is offline".to_string());
        }
        settings.last_destination_id = Some(dest.id.clone());
        let _ = persist_settings(&state.settings_path, &settings);
        (dest.name, dest.path)
    };

    let target = match request.project {
        ProjectChoice::Existing(p) => BackupTarget::Existing(p),
        ProjectChoice::New { date, name } => BackupTarget::New { date, name },
    };

    let job_id = Uuid::new_v4();
    let job = BackupJob {
        id: job_id,
        card_id: card.id,
        card_label: card.label,
        card_uuid: card.fs_uuid,
        card_mount: card.mount_point,
        destination_name: dest_name,
        destination_root: dest_root,
        target,
        eject_after: request.eject_after,
        duplicate_policy: request.duplicate_policy,
    };

    state.queue.enqueue(job, state.handler.as_ref());
    Ok(job_id)
}

#[tauri::command]
pub fn cancel_backup(state: State<'_, AppState>) -> bool {
    state.queue.cancel_current()
}

#[tauri::command]
pub async fn list_media(state: State<'_, AppState>, card_id: Uuid) -> Result<Vec<MediaItem>, String> {
    if let Ok(cache) = state.media_cache.lock() {
        if let Some(cached) = cache.get(&card_id) {
            return Ok(cached.clone());
        }
    }

    let mount_point = {
        let cards = state.cards.lock().map_err(|e| e.to_string())?;
        cards
            .iter()
            .find(|c| c.id == card_id)
            .map(|c| c.mount_point.clone())
            .ok_or_else(|| "Card not found".to_string())?
    };

    let items = tauri::async_runtime::spawn_blocking(move || {
        list_media_items(&mount_point).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    if let Ok(mut cache) = state.media_cache.lock() {
        cache.insert(card_id, items.clone());
    }
    Ok(items)
}

#[cfg(target_os = "linux")]
fn try_gvfs_preview_thumb(path: &Path, out_path: &Path) -> Option<PathBuf> {
    use gio::prelude::*;

    if !path.to_string_lossy().contains("/gvfs/") {
        return None;
    }

    let gfile = gio::File::for_path(path);
    let info = gfile
        .query_info(
            "preview::icon",
            gio::FileQueryInfoFlags::NONE,
            gio::Cancellable::NONE,
        )
        .ok()?;
    let icon = info
        .attribute_object("preview::icon")?
        .downcast::<gio::LoadableIcon>()
        .ok()?;
    let (stream, _) = icon.load(320, gio::Cancellable::NONE).ok()?;

    let mut buf = Vec::new();
    const MAX_THUMB_BYTES: usize = 2 * 1024 * 1024;
    while buf.len() < MAX_THUMB_BYTES {
        let chunk = stream.read_bytes(64 * 1024, gio::Cancellable::NONE).ok()?;
        if chunk.is_empty() {
            break;
        }
        buf.extend_from_slice(&chunk);
    }

    write_jpeg_bytes_atomic(&buf, out_path)?;
    Some(out_path.to_path_buf())
}

#[tauri::command]
pub async fn get_thumbnail(
    state: State<'_, AppState>,
    path: String,
) -> Result<Option<String>, String> {
    let thumbnailer = state.thumbnailer.clone();
    let p = PathBuf::from(path);
    let out = tauri::async_runtime::spawn_blocking(move || {
        if let Some(cached_path) = thumbnailer.cache_path_for(&p) {
            if cached_path.exists() {
                return Some(cached_path);
            }
            #[cfg(target_os = "linux")]
            if let Some(gvfs_thumb) = try_gvfs_preview_thumb(&p, &cached_path) {
                return Some(gvfs_thumb);
            }
        }
        thumbnailer.get_thumbnail(&p)
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(out.map(|p| p.to_string_lossy().into_owned()))
}

#[tauri::command]
pub fn open_external(app: AppHandle, path: String) -> Result<(), String> {
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_verified(
    state: State<'_, AppState>,
    backup_id: Uuid,
    confirm: String,
) -> Result<usize, String> {
    if confirm != "HAPUS" && confirm != "DELETE" {
        return Err("Confirmation text must be HAPUS or DELETE".to_string());
    }
    let report = state
        .queue
        .get_report(backup_id)
        .ok_or_else(|| "Backup report not found".to_string())?;
    delete_verified_sources(&report).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn eject_card(
    app: AppHandle,
    state: State<'_, AppState>,
    card_id: Uuid,
) -> Result<(), String> {
    let device = {
        let cards = state.cards.lock().map_err(|e| e.to_string())?;
        cards
            .iter()
            .find(|c| c.id == card_id)
            .map(|c| c.device.clone())
            .ok_or_else(|| "Card not found".to_string())?
    };

    eject_device(&device).map_err(|e| e.to_string())?;

    {
        let mut cards = state.cards.lock().map_err(|e| e.to_string())?;
        if let Some(c) = cards.iter_mut().find(|c| c.id == card_id) {
            c.status = CardStatus::Ejected;
        }
        let _ = app.emit("cards-changed", cards.clone());
    }
    Ok(())
}

#[tauri::command]
pub fn get_history(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<BackupHistoryRow>, String> {
    state
        .index
        .history(limit.unwrap_or(50))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_history_item(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    state.index.delete_backup(&id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_history(state: State<'_, AppState>) -> Result<usize, String> {
    state.index.clear_backups().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_app_version() -> AppVersionInfo {
    get_app_version_info()
}

#[tauri::command]
pub async fn check_for_updates() -> Result<UpdateInfo, String> {
    core_check_for_updates().await
}

#[tauri::command]
pub async fn download_and_install_update(
    app: AppHandle,
    info: UpdateInfo,
) -> Result<String, String> {
    core_download_and_install_update(&app, info).await
}

pub fn update_card_status_in_state(
    app: &AppHandle,
    cards_mutex: &std::sync::Mutex<Vec<Card>>,
    card_id: Uuid,
    status: CardStatus,
) {
    if let Ok(mut cards) = cards_mutex.lock() {
        if let Some(c) = cards.iter_mut().find(|c| c.id == card_id) {
            c.status = status;
        }
        let _ = app.emit("cards-changed", cards.clone());
    }
}

pub fn project_folder_basename(path: &Path) -> String {
    path.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string()
}
