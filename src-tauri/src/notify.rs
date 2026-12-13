use tauri::{AppHandle, Manager};

pub fn resolve_lang(setting_lang: &str) -> &'static str {
    match setting_lang {
        "id" => "id",
        "en" => "en",
        _ => {
            if std::env::var("LANG")
                .map(|v| v.to_ascii_lowercase().starts_with("id"))
                .unwrap_or(false)
            {
                "id"
            } else {
                "en"
            }
        }
    }
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx + 1 < UNITS.len() {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.1} {}", UNITS[idx])
    }
}

#[cfg(target_os = "linux")]
fn send_clickable_notification(app: AppHandle, summary: String, body: String, open_label: String) {
    std::thread::spawn(move || {
        let res = notify_rust::Notification::new()
            .appname("NgeBackup")
            .summary(&summary)
            .body(&body)
            .action("default", &open_label)
            .show();

        if let Ok(handle) = res {
            handle.wait_for_action(|action| {
                if action == "default" {
                    show_main_window(&app);
                }
            });
        }
    });
}

#[cfg(not(target_os = "linux"))]
fn send_clickable_notification(app: AppHandle, summary: String, body: String, _open_label: String) {
    use tauri_plugin_notification::NotificationExt;
    let _ = app.notification().builder().title(summary).body(body).show();
}

pub fn notify_card_detected(app: &AppHandle, setting_lang: &str, label: &str) {
    let lang = resolve_lang(setting_lang);
    let (summary, body, open_label) = if lang == "id" {
        (
            format!("Kartu kamera terdeteksi: {label}"),
            "Klik untuk memilih tujuan & project backup.".to_string(),
            "Buka NgeBackup".to_string(),
        )
    } else {
        (
            format!("Camera card detected: {label}"),
            "Click to choose destination & backup project.".to_string(),
            "Open NgeBackup".to_string(),
        )
    };
    send_clickable_notification(app.clone(), summary, body, open_label);
}

pub fn notify_backup_done(
    app: &AppHandle,
    setting_lang: &str,
    copied: usize,
    skipped: usize,
    bytes: u64,
    project_name: &str,
) {
    let lang = resolve_lang(setting_lang);
    let size_str = format_bytes(bytes);
    let (summary, body, open_label) = if lang == "id" {
        (
            "Backup selesai & terverifikasi".to_string(),
            format!("{copied} disalin ({size_str}), {skipped} duplikat dilewati → {project_name}"),
            "Buka NgeBackup".to_string(),
        )
    } else {
        (
            "Backup complete & verified".to_string(),
            format!("{copied} copied ({size_str}), {skipped} duplicates skipped → {project_name}"),
            "Open NgeBackup".to_string(),
        )
    };
    send_clickable_notification(app.clone(), summary, body, open_label);
}

pub fn notify_backup_failed(app: &AppHandle, setting_lang: &str, card_label: &str, detail: &str) {
    let lang = resolve_lang(setting_lang);
    let (summary, body, open_label) = if lang == "id" {
        (
            format!("Backup gagal: {card_label}"),
            detail.to_string(),
            "Buka NgeBackup".to_string(),
        )
    } else {
        (
            format!("Backup failed: {card_label}"),
            detail.to_string(),
            "Open NgeBackup".to_string(),
        )
    };
    send_clickable_notification(app.clone(), summary, body, open_label);
}
