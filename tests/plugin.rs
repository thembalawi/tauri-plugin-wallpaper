use tauri::test::{mock_builder, mock_context, noop_assets, MockRuntime};
use tauri_plugin_wallpaper::{
    AttachRequest, DetachRequest, Error, InteractiveRequest, PinRequest, UnpinRequest, WallpaperExt,
};

fn create_app() -> tauri::App<MockRuntime> {
    mock_builder()
        .plugin(tauri_plugin_wallpaper::init())
        .build(mock_context(noop_assets()))
        .expect("failed to build mock app with wallpaper plugin")
}

#[test]
fn plugin_initializes_and_registers_state() {
    let app = create_app();
    let _wallpaper = app.wallpaper();
}

#[test]
fn attach_returns_window_not_found_for_unknown_label() {
    let app = create_app();
    let result = app.wallpaper().attach(AttachRequest::new("does-not-exist"));
    assert!(matches!(result, Err(Error::WindowNotFound(label)) if label == "does-not-exist"));
}

#[test]
fn detach_returns_window_not_found_for_unknown_label() {
    let app = create_app();
    let result = app.wallpaper().detach(DetachRequest::new("does-not-exist"));
    assert!(matches!(result, Err(Error::WindowNotFound(_))));
}

#[test]
fn pin_returns_window_not_found_for_unknown_label() {
    let app = create_app();
    let result = app.wallpaper().pin(PinRequest::new("does-not-exist"));
    assert!(matches!(result, Err(Error::WindowNotFound(_))));
}

#[test]
fn unpin_returns_window_not_found_for_unknown_label() {
    let app = create_app();
    let result = app.wallpaper().unpin(UnpinRequest::new("does-not-exist"));
    assert!(matches!(result, Err(Error::WindowNotFound(_))));
}

#[test]
fn capabilities_reports_current_platform() {
    let app = create_app();
    let capabilities = app.wallpaper().capabilities();
    assert_eq!(capabilities.platform, std::env::consts::OS);

    #[cfg(target_os = "windows")]
    {
        assert!(capabilities.pin);
        assert!(capabilities.unpin);
        assert!(capabilities.occlusion);
        assert!(capabilities.wallpaper_image);
        assert_eq!(capabilities.attach, capabilities.detach);
        assert_eq!(capabilities.attach, capabilities.input_forwarding);
        assert_eq!(capabilities.attach, capabilities.interactive);
    }
}

#[test]
fn capabilities_serializes_camel_case() {
    let app = create_app();
    let json = serde_json::to_value(app.wallpaper().capabilities()).unwrap();
    for field in [
        "platform",
        "attach",
        "detach",
        "reset",
        "pin",
        "unpin",
        "inputForwarding",
        "interactive",
        "occlusion",
        "wallpaperImage",
    ] {
        assert!(
            json.get(field).is_some(),
            "missing capability field {field}"
        );
    }
}

#[test]
fn is_attached_and_is_pinned_default_to_false() {
    let app = create_app();
    assert!(!app.wallpaper().is_attached("main"));
    assert!(!app.wallpaper().is_pinned("main"));
    assert!(!app.wallpaper().is_attached("does-not-exist"));
}

#[test]
fn attach_with_unknown_monitor_fails() {
    let app = create_app();
    let window =
        tauri::WebviewWindowBuilder::new(&app, "with-monitor", tauri::WebviewUrl::default())
            .build()
            .expect("failed to create mock window");

    let request = AttachRequest::from_webview_window(&window).with_monitor("no-such-monitor");
    let result = app.wallpaper().attach(request);
    assert!(matches!(result, Err(Error::MonitorNotFound(name)) if name == "no-such-monitor"));
}

#[test]
fn set_interactive_returns_window_not_found_for_unknown_label() {
    let app = create_app();
    let result = app.wallpaper().set_interactive(InteractiveRequest {
        window_label: "does-not-exist".into(),
        interactive: true,
    });
    assert!(matches!(result, Err(Error::WindowNotFound(_))));
}

#[test]
fn stop_occlusion_monitor_is_safe_without_start() {
    let app = create_app();
    app.wallpaper().stop_occlusion_monitor();
}

#[test]
fn attach_request_builder_sets_options() {
    let request = AttachRequest::new("w")
        .with_input_forwarding(true, false)
        .with_monitor("DISPLAY1");
    assert!(request.forward_mouse_input);
    assert!(!request.forward_keyboard_input);
    assert_eq!(request.monitor.as_deref(), Some("DISPLAY1"));
}

#[test]
fn window_not_found_error_serializes_for_ipc() {
    let error = Error::WindowNotFound("main".into());
    let json = serde_json::to_string(&error).unwrap();
    assert_eq!(json, r#""window with label \"main\" not found""#);
}

#[test]
fn stop_and_restart_occlusion_monitor() {
    let app = create_app();
    app.wallpaper()
        .start_occlusion_monitor()
        .unwrap_or_else(|error| {
            assert!(matches!(error, Error::Unsupported { .. }), "{error}");
        });
    app.wallpaper().stop_occlusion_monitor();
}

#[test]
fn desktop_queries_answer_from_the_core() {
    let app = create_app();
    let wallpaper = app.wallpaper();
    let visibility = wallpaper.visibility().expect("visibility");
    for entry in &visibility {
        assert!(!entry.monitor.is_empty());
        assert!(entry.window_labels.is_empty(), "nothing is attached");
    }
    assert!(!wallpaper.dump_desktop().expect("dump").is_empty());
    // Read only: the test never changes the icons on the desktop it runs on.
    assert!(matches!(
        wallpaper.desktop_icons_visible(),
        Ok(_) | Err(Error::Core(_))
    ));
}

#[test]
fn optional_capabilities_follow_attach() {
    let app = create_app();
    let capabilities = app.wallpaper().capabilities();
    let json = serde_json::to_value(&capabilities).unwrap();
    for field in ["iconsCovered", "icons", "keyboardInput"] {
        assert_eq!(
            json.get(field).is_some(),
            capabilities.attach,
            "{field} is present exactly when attach is available"
        );
    }
}

#[test]
fn event_names_are_stable() {
    use tauri_plugin_wallpaper::*;
    assert_eq!(EVENT_ATTACHED, "wallpaper://attached");
    assert_eq!(EVENT_DETACHED, "wallpaper://detached");
    assert_eq!(EVENT_PINNED, "wallpaper://pinned");
    assert_eq!(EVENT_UNPINNED, "wallpaper://unpinned");
    assert_eq!(EVENT_REATTACHED, "wallpaper://reattached");
    assert_eq!(EVENT_OCCLUSION, "wallpaper://occlusion");
    assert_eq!(EVENT_VISIBILITY, "wallpaper://visibility");
    assert_eq!(EVENT_LOST, "wallpaper://lost");
    assert_eq!(EVENT_ATTACH_FAILED, "wallpaper://attach-failed");
    assert_eq!(EVENT_SHELL_RESTARTED, "wallpaper://shell-restarted");
    assert_eq!(EVENT_GEOMETRY, "wallpaper://geometry");
}

#[test]
fn visibility_with_a_window_reads_monitor_names_through_it() {
    let app = create_app();
    let _window = tauri::WebviewWindowBuilder::new(&app, "control", tauri::WebviewUrl::default())
        .build()
        .expect("failed to create mock window");
    let visibility = app.wallpaper().visibility().expect("visibility");
    for entry in &visibility {
        assert!(!entry.monitor.is_empty());
        assert!(entry.window_labels.is_empty(), "nothing is attached");
    }
    let _ = app.wallpaper().capabilities();
}
