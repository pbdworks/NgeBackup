use crate::notify::{resolve_lang, show_main_window};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

pub struct TrayHandles {
    open_item: MenuItem<Wry>,
    quit_item: MenuItem<Wry>,
}

impl TrayHandles {
    pub fn update_language(&self, setting_lang: &str) {
        let (open_text, quit_text) = tray_labels(setting_lang);
        let _ = self.open_item.set_text(open_text);
        let _ = self.quit_item.set_text(quit_text);
    }
}

fn tray_labels(setting_lang: &str) -> (&'static str, &'static str) {
    if resolve_lang(setting_lang) == "id" {
        ("Buka NgeBackup", "Keluar")
    } else {
        ("Open NgeBackup", "Quit")
    }
}

pub fn setup_tray(app: &AppHandle, setting_lang: &str) -> tauri::Result<TrayHandles> {
    let (open_text, quit_text) = tray_labels(setting_lang);

    let open_item = MenuItem::with_id(app, "open", open_text, true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", quit_text, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open_item, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id("main-tray")
        .menu(&menu)
        .tooltip("NgeBackup")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(win) = app.get_webview_window("main") {
                    if win.is_visible().unwrap_or(false) {
                        let _ = win.hide();
                    } else {
                        show_main_window(app);
                    }
                }
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(TrayHandles {
        open_item,
        quit_item,
    })
}

#[cfg(test)]
mod tests {
    use super::tray_labels;

    #[test]
    fn test_tray_labels_id_and_en() {
        assert_eq!(tray_labels("id"), ("Buka NgeBackup", "Keluar"));
        assert_eq!(tray_labels("en"), ("Open NgeBackup", "Quit"));
    }
}
