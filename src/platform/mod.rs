use tauri::{Runtime, WebviewWindow};

pub(crate) mod bridge;
pub(crate) mod core;
pub(crate) mod handle;
pub(crate) mod input;

pub(crate) fn dispatch<R, T, F>(webview_window: &WebviewWindow<R>, f: F) -> crate::Result<T>
where
    R: Runtime,
    T: Send + 'static,
    F: FnOnce(&WebviewWindow<R>) -> crate::Result<T> + Send + 'static,
{
    let (tx, rx) = std::sync::mpsc::channel();
    let window = webview_window.clone();
    webview_window.run_on_main_thread(move || {
        let _ = tx.send(f(&window));
    })?;
    rx.recv().map_err(|_| crate::Error::MainThread)?
}
