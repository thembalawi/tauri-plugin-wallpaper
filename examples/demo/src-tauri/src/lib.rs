use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow, WebviewWindowBuilder,
};

fn show_wallpaper(app_handle: &AppHandle, window: &WebviewWindow) {
    if let Ok(Some(monitor)) = app_handle.primary_monitor() {
        let area = monitor.work_area();
        let (width, height) = (area.size.width / 2, area.size.height / 2);
        let _ = window.set_position(PhysicalPosition::new(
            area.position.x + width as i32,
            area.position.y + height as i32,
        ));
        let _ = window.set_size(PhysicalSize::new(width, height));
    }
    let _ = window.show();
}

/// Async: creating a window from a synchronous command can deadlock on Windows.
#[tauri::command]
async fn recreate_wallpaper(app_handle: AppHandle) -> Result<(), String> {
    if app_handle.get_webview_window("wallpaper").is_some() {
        return Err("the old wallpaper window is still registered".into());
    }
    let config = app_handle
        .config()
        .app
        .windows
        .iter()
        .find(|config| config.label == "wallpaper")
        .cloned()
        .ok_or("tauri.conf.json has no wallpaper window")?;
    let window = WebviewWindowBuilder::from_config(&app_handle, &config)
        .map_err(|e| e.to_string())?
        .build()
        .map_err(|e| e.to_string())?;
    show_wallpaper(&app_handle, &window);
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![recreate_wallpaper])
        .plugin(tauri_plugin_wallpaper::init())
        .setup(|app| {
            let app_handle = app.handle();

            if let Some(wallpaper_window) = app_handle.get_webview_window("wallpaper") {
                show_wallpaper(app_handle, &wallpaper_window);
                if let Some(main) = app_handle.get_webview_window("main") {
                    let _ = main.set_focus();
                }
            }

            if std::env::var("WALLPAPER_MONITOR_TEST").is_ok() {
                use tauri_plugin_wallpaper::{AttachRequest, DetachRequest, WallpaperExt};
                let handle = app_handle.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(4));
                    let window = handle.get_webview_window("wallpaper").unwrap();
                    let _ = window.show();
                    let monitors = window.available_monitors().unwrap_or_default();
                    for monitor in monitors {
                        let Some(name) = monitor.name().cloned() else {
                            continue;
                        };
                        eprintln!(
                            "[wp-montest] {name}: scale_factor={}",
                            monitor.scale_factor()
                        );
                        let result = handle
                            .wallpaper()
                            .attach(AttachRequest::new("wallpaper").with_monitor(&name));
                        std::thread::sleep(std::time::Duration::from_millis(800));
                        let position = window.inner_position().unwrap();
                        let size = window.inner_size().unwrap();
                        let expected_position = monitor.position();
                        let expected_size = monitor.size();
                        let pass = position.x == expected_position.x
                            && position.y == expected_position.y
                            && size.width == expected_size.width
                            && size.height == expected_size.height;
                        eprintln!(
                            "[wp-montest] {name}: attach={result:?} expected=({},{} {}x{}) actual=({},{} {}x{}) => {}",
                            expected_position.x,
                            expected_position.y,
                            expected_size.width,
                            expected_size.height,
                            position.x,
                            position.y,
                            size.width,
                            size.height,
                            if pass { "PASS" } else { "FAIL" }
                        );
                    }
                    let _ = handle.wallpaper().detach(DetachRequest::new("wallpaper"));
                    let _ = window.hide();
                    eprintln!("[wp-montest] DONE");
                });
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
