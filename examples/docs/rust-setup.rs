// Register the plugin, then attach a window from Rust when the app starts.

use tauri::Manager;
use tauri_plugin_wallpaper::{AttachOptions, WallpaperExt};

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_wallpaper::init())
        .setup(|app| {
            if let Some(window) = app.get_webview_window("wallpaper") {
                window.show()?;
                app.wallpaper().attach_window_with(
                    &window,
                    AttachOptions {
                        forward_mouse_input: true,
                        ..AttachOptions::default()
                    },
                )?;
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running the app");
}
