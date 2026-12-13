mod commands;
mod notify;
mod tray;

use commands::{
    add_destination, cancel_backup, delete_verified, eject_card, get_history, get_settings,
    get_thumbnail, list_cards, list_media, list_projects_cmd, open_external,
    project_folder_basename, remove_destination, save_settings, start_backup,
    update_card_status_in_state,
};
use ngebackup_core::backup::{BackupProgress, BackupReport};
use ngebackup_core::card::{inspect_card, Card, CardStatus};
use ngebackup_core::eject::eject_device;
use ngebackup_core::index::IndexDb;
use ngebackup_core::mounts::{resolve_fs_uuid, DriveWatcher, MountEvent, MountWatcher};
use ngebackup_core::queue::{BackupQueue, QueueEventHandler};
use ngebackup_core::settings::{load_settings, Settings};
use ngebackup_core::thumbs::Thumbnailer;
use notify::{notify_backup_done, notify_backup_failed, notify_card_detected, show_main_window};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_autostart::ManagerExt;
use uuid::Uuid;

pub struct AppState {
    pub cards: Arc<Mutex<Vec<Card>>>,
    pub settings: Arc<Mutex<Settings>>,
    pub settings_path: PathBuf,
    pub index: Arc<IndexDb>,
    pub queue: BackupQueue,
    pub handler: Arc<TauriQueueHandler>,
    pub thumbnailer: Arc<Thumbnailer>,
}

pub struct TauriQueueHandler {
    app: AppHandle,
    cards: Arc<Mutex<Vec<Card>>>,
    settings: Arc<Mutex<Settings>>,
}

impl QueueEventHandler for TauriQueueHandler {
    fn on_card_status(&self, card_id: Uuid, status: CardStatus) {
        update_card_status_in_state(&self.app, &self.cards, card_id, status);
    }

    fn on_progress(&self, progress: BackupProgress) {
        let _ = self.app.emit("backup-progress", progress);
    }

    fn on_finished(&self, mut report: BackupReport) {
        let lang = self
            .settings
            .lock()
            .map(|s| s.language.clone())
            .unwrap_or_else(|_| "auto".to_string());

        let (card_label, card_device) = {
            let cards = self.cards.lock().ok();
            cards
                .and_then(|list| {
                    list.iter()
                        .find(|c| c.id == report.card_id)
                        .map(|c| (c.label.clone(), c.device.clone()))
                })
                .unwrap_or_else(|| ("Card".to_string(), String::new()))
        };

        if report.all_verified && report.eject_after && !card_device.is_empty() {
            if eject_device(&card_device).is_ok() {
                update_card_status_in_state(
                    &self.app,
                    &self.cards,
                    report.card_id,
                    CardStatus::Ejected,
                );
            } else {
                report.eject_after = false;
            }
        }

        let proj_name = project_folder_basename(&report.project_path);
        if report.all_verified {
            notify_backup_done(
                &self.app,
                &lang,
                report.copied + report.renamed,
                report.skipped,
                report.bytes_copied,
                &proj_name,
            );
        } else if !report.cancelled {
            notify_backup_failed(
                &self.app,
                &lang,
                &card_label,
                &format!("{} file(s) failed verification", report.failed),
            );
        }

        let _ = self.app.emit("backup-finished", report);
    }

    fn on_error(&self, job_id: Uuid, card_id: Uuid, error: String) {
        let lang = self
            .settings
            .lock()
            .map(|s| s.language.clone())
            .unwrap_or_else(|_| "auto".to_string());
        let card_label = self
            .cards
            .lock()
            .ok()
            .and_then(|list| {
                list.iter()
                    .find(|c| c.id == card_id)
                    .map(|c| c.label.clone())
            })
            .unwrap_or_else(|| "Card".to_string());

        notify_backup_failed(&self.app, &lang, &card_label, &error);

        let _ = self.app.emit(
            "backup-error",
            serde_json::json!({
                "job_id": job_id,
                "card_id": card_id,
                "error": error
            }),
        );
    }
}

fn spawn_mount_watcher(
    app: AppHandle,
    cards: Arc<Mutex<Vec<Card>>>,
    settings: Arc<Mutex<Settings>>,
) {
    std::thread::spawn(move || {
        let mut watcher = MountWatcher::new();
        loop {
            let events = watcher.poll_changes();
            let mut changed = false;

            for ev in events {
                match ev {
                    MountEvent::Added(mount) => {
                        let fs_uuid = resolve_fs_uuid(&mount.device);
                        if let Some(card) = inspect_card(mount.device, mount.mount_point, fs_uuid) {
                            let label = card.label.clone();
                            if let Ok(mut list) = cards.lock() {
                                if !list.iter().any(|c| c.mount_point == card.mount_point) {
                                    list.push(card);
                                    changed = true;
                                }
                            }
                            let lang = settings
                                .lock()
                                .map(|s| s.language.clone())
                                .unwrap_or_else(|_| "auto".to_string());
                            notify_card_detected(&app, &lang, &label);
                        }
                    }
                    MountEvent::Removed(mount) => {
                        if let Ok(mut list) = cards.lock() {
                            let before = list.len();
                            list.retain(|c| c.mount_point != mount.mount_point);
                            if list.len() != before {
                                changed = true;
                            }
                        }
                    }
                }
            }

            if changed {
                if let Ok(list) = cards.lock() {
                    let _ = app.emit("cards-changed", list.clone());
                }
            }

            std::thread::sleep(Duration::from_millis(1500));
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let start_hidden = std::env::args().any(|a| a == "--hidden");

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let config_dir = app.path().app_config_dir()?;
            let data_dir = app.path().app_data_dir()?;
            let cache_dir = app.path().app_cache_dir()?;

            let settings_path = config_dir.join("settings.json");
            let first_run = !settings_path.exists();
            let settings_val = load_settings(&settings_path).unwrap_or_default();

            if first_run && settings_val.autostart {
                let _ = app.autolaunch().enable();
            }

            let index = Arc::new(IndexDb::open(&data_dir.join("index.db"))?);
            let cards = Arc::new(Mutex::new(Vec::new()));
            let settings = Arc::new(Mutex::new(settings_val.clone()));
            let thumbnailer = Arc::new(Thumbnailer::new(&cache_dir));

            let handler = Arc::new(TauriQueueHandler {
                app: app.handle().clone(),
                cards: Arc::clone(&cards),
                settings: Arc::clone(&settings),
            });

            let queue = BackupQueue::new(
                Arc::clone(&index),
                Arc::clone(&handler) as Arc<dyn QueueEventHandler>,
            );

            app.manage(AppState {
                cards: Arc::clone(&cards),
                settings: Arc::clone(&settings),
                settings_path,
                index,
                queue,
                handler,
                thumbnailer,
            });

            if let Err(err) = tray::setup_tray(app.handle(), &settings_val.language) {
                eprintln!("Tray icon unavailable, falling back to window mode: {err}");
            }

            if !start_hidden {
                show_main_window(app.handle());
            }

            spawn_mount_watcher(app.handle().clone(), cards, settings);
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            add_destination,
            remove_destination,
            list_cards,
            list_projects_cmd,
            start_backup,
            cancel_backup,
            list_media,
            get_thumbnail,
            open_external,
            delete_verified,
            eject_card,
            get_history,
        ])
        .run(tauri::generate_context!())
        .expect("error while running NgeBackup");
}
