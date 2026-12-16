//! WebKitGTK hands a key press the page leaves unhandled back to GTK (`gtk_main_do_event`), where the
//! toplevel's `key-press-event` handlers, accelerators and Tab focus moves would run on a mirrored key. While
//! a window gets input its lane holds `Hooks`:
//! - an `event` handler on the toplevel: GTK emits `event` before `key-press-event`, so it stops a key press
//!   the lane delivered and hands it back to the web view, which clears WebKitGTK's forward flag (without the
//!   hand-back the page loses the next key);
//! - a `context-menu` handler on the web view that returns true: a native menu would grab the real pointer
//!   and keyboard (the DOM `contextmenu` still fires);
//! - a GtkWindowGroup of the toplevel's own: tao leaves every window in GTK's default group, where an app's
//!   modal dialog holds its grab and would take handed-back keys.
//!
//! Pointer events go to the web view's own GDK window, keys to the toplevel's.
//! While the toplevel is insensitive (`set_enabled(false)`) GTK gives a handed-back key to no handler, so the
//! page loses the mirrored key after each one it leaves unhandled.

use std::ffi::CString;
use std::sync::{Arc, Weak};
use std::time::Instant;

use as_wallpaper::InputEvent;
use gtk::gdk;
use gtk::gdk::ffi as gdk_ffi;
use gtk::glib;
use gtk::glib::translate::{IntoGlib, ToGlibPtr};
use gtk::prelude::*;
use tauri::{AppHandle, Manager, Runtime};
use webkit2gtk::{WebView, WebViewExt};

use super::gdk_map::{
    self, Clock, DoubleClick, GdkInput, GdkKey, GdkPointer, KeyStamp, PointerKind, Press, SentKeys,
};
use super::lane::Lanes;
use super::Input;

#[derive(Debug, Default)]
pub(crate) struct Gtk {
    lanes: Lanes<State>,
}

#[derive(Debug, Default)]
struct State {
    clock: Clock,
    sent: SentKeys,
    hooks: Option<Hooks>,
}

impl State {
    fn release(self) {
        if let Some(hooks) = self.hooks {
            hooks.release();
        }
    }
}

impl Input for Gtk {
    const DELIVERS: bool = true;

    fn push<R: Runtime>(
        self: &Arc<Self>,
        app: &AppHandle<R>,
        hwnd: isize,
        label: &str,
        event: &InputEvent,
    ) {
        if !self.lanes.push(hwnd, event, Instant::now()) {
            return;
        }
        let Some(window) = app.get_webview_window(label) else {
            self.forget(hwnd);
            return;
        };
        let input = Arc::clone(self);
        let started = window.with_webview(move |webview| input.drain(hwnd, &webview.inner()));
        if started.is_err() {
            self.lanes.idle(hwnd);
        }
    }

    fn clear(&self, hwnd: isize) {
        if let Some(state) = self.lanes.clear(hwnd) {
            state.release();
        }
    }

    fn forget(&self, hwnd: isize) {
        if let Some(state) = self.lanes.forget(hwnd) {
            state.release();
        }
    }
}

impl Gtk {
    fn drain(self: &Arc<Self>, hwnd: isize, webview: &WebView) {
        let Some(target) = Target::of(webview) else {
            self.lanes.idle(hwnd);
            return;
        };
        while let Some(input) = self.lanes.next(hwnd, |action, state| {
            if state.hooks.is_none() {
                // Only with an action to deliver: a drain scheduled before a clear finds the queue empty and
                // sets up nothing.
                state.hooks = Hooks::connect(Arc::downgrade(self), hwnd, webview);
            }
            let input = gdk_map::describe(
                action,
                target.scale,
                &mut state.clock,
                now(),
                target.double_click,
            );
            if let GdkInput::Key(key) = &input {
                if key.press {
                    state.sent.record(key.stamp());
                }
            }
            input
        }) {
            target.deliver(&input);
        }
    }

    fn take_sent(&self, hwnd: isize, stamp: &KeyStamp) -> bool {
        self.lanes
            .state(hwnd, |state| state.sent.take(stamp))
            .unwrap_or(false)
    }

    #[cfg(test)]
    fn hook_ids(&self, hwnd: isize) -> Option<(std::ffi::c_ulong, std::ffi::c_ulong)> {
        self.lanes
            .state(hwnd, |state| {
                state.hooks.as_ref().map(|hooks| {
                    // SAFETY: reading the id's number; nothing is freed.
                    unsafe { (hooks.keys.as_raw(), hooks.menu.as_raw()) }
                })
            })
            .flatten()
    }
}

fn now() -> u64 {
    u64::try_from(glib::monotonic_time() / 1000).unwrap_or(0)
}

/// Held as weak references that only the main thread dereferences: the core's threads also touch the lane.
struct Hooks {
    toplevel: glib::SendWeakRef<gtk::Window>,
    keys: glib::SignalHandlerId,
    group: glib::SendWeakRef<gtk::WindowGroup>,
    previous: Option<glib::SendWeakRef<gtk::WindowGroup>>,
    webview: glib::SendWeakRef<WebView>,
    menu: glib::SignalHandlerId,
}

impl std::fmt::Debug for Hooks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Hooks")
            .field("keys", &self.keys)
            .field("menu", &self.menu)
            .finish_non_exhaustive()
    }
}

impl Hooks {
    fn connect(input: Weak<Gtk>, hwnd: isize, webview: &WebView) -> Option<Self> {
        let toplevel = webview.toplevel()?.downcast::<gtk::Window>().ok()?;
        let previous = toplevel
            .has_group()
            .then(|| toplevel.group())
            .flatten()
            .map(|group| group.downgrade().into());
        let group = gtk::WindowGroup::new();
        group.add_window(&toplevel);
        let view = webview.downgrade();
        let keys = toplevel.connect_event(move |_, event| {
            if event.event_type() != gdk::EventType::KeyPress {
                return glib::Propagation::Proceed;
            }
            let Some(key) = event.downcast_ref::<gdk::EventKey>() else {
                return glib::Propagation::Proceed;
            };
            let stamp = KeyStamp {
                time: key.time(),
                keycode: key.hardware_keycode(),
                keyval: key.keyval().into_glib(),
                state: key.state().bits(),
            };
            let mirrored = input
                .upgrade()
                .is_some_and(|input| input.take_sent(hwnd, &stamp));
            if !mirrored {
                return glib::Propagation::Proceed;
            }
            if let Some(view) = view.upgrade() {
                // SAFETY: main thread (a signal handler); GTK only reads
                // the event, which the caller owns.
                unsafe {
                    let event: *const gdk_ffi::GdkEvent = event.to_glib_none().0;
                    gtk::ffi::gtk_widget_event(
                        view.upcast_ref::<gtk::Widget>().to_glib_none().0,
                        event.cast_mut(),
                    );
                }
            }
            glib::Propagation::Stop
        });
        let menu = webview.connect_context_menu(|_, _, _, _| true);
        Some(Self {
            toplevel: toplevel.downgrade().into(),
            keys,
            group: group.downgrade().into(),
            previous,
            webview: webview.downgrade().into(),
            menu,
        })
    }

    fn disconnect(self) {
        if let Some(toplevel) = self.toplevel.upgrade() {
            toplevel.disconnect(self.keys);
            if let Some(group) = self.group.upgrade() {
                if toplevel.group().as_ref() == Some(&group) {
                    match self.previous.and_then(|previous| previous.upgrade()) {
                        Some(previous) => previous.add_window(&toplevel),
                        None => group.remove_window(&toplevel),
                    }
                }
            }
        }
        if let Some(webview) = self.webview.upgrade() {
            webview.disconnect(self.menu);
        }
    }

    /// GTK's main thread runs GLib's default main context, so an idle source there runs on it.
    fn release(self) {
        glib::idle_add_once(move || self.disconnect());
    }
}

struct Target {
    webview: gtk::Widget,
    view: gdk::Window,
    toplevel: gdk::Window,
    scale: f64,
    offset: (f64, f64),
    origin: (f64, f64),
    double_click: DoubleClick,
    pointer: Option<gdk::Device>,
    keyboard: Option<gdk::Device>,
}

impl Target {
    fn of(webview: &WebView) -> Option<Self> {
        let widget: gtk::Widget = webview.clone().upcast();
        let view = widget.window()?;
        let toplevel = view.toplevel();
        let mut offset = (0.0, 0.0);
        let mut window = view.clone();
        while window != toplevel {
            let (x, y) = window.position();
            offset.0 += f64::from(x);
            offset.1 += f64::from(y);
            window = window.parent()?;
        }
        let (x, y) = toplevel.position();
        let gtk_default = DoubleClick::default();
        let double_click = widget
            .settings()
            .map_or(gtk_default, |settings| DoubleClick {
                time: u32::try_from(settings.gtk_double_click_time()).unwrap_or(gtk_default.time),
                distance: u32::try_from(settings.gtk_double_click_distance())
                    .unwrap_or(gtk_default.distance),
            });
        let seat = widget.display().default_seat();
        Some(Self {
            scale: f64::from(widget.scale_factor().max(1)),
            pointer: seat.as_ref().and_then(|seat| seat.pointer()),
            keyboard: seat.as_ref().and_then(|seat| seat.keyboard()),
            webview: widget,
            view,
            toplevel,
            offset,
            origin: (f64::from(x), f64::from(y)),
            double_click,
        })
    }

    fn deliver(&self, input: &GdkInput) {
        match input {
            GdkInput::Pointer(pointer) => self.pointer(pointer),
            GdkInput::Key(key) => self.key(key),
        }
    }

    fn event(
        kind: gdk_ffi::GdkEventType,
        window: &gdk::Window,
        device: Option<&gdk::Device>,
    ) -> *mut gdk_ffi::GdkEvent {
        // SAFETY: a new event of a valid type; `any` is the common prefix
        // of every event variant, and the window pointer is a new
        // reference, which `gdk_event_free` drops.
        unsafe {
            let event = gdk_ffi::gdk_event_new(kind);
            (*event).any.window = window.to_glib_full();
            (*event).any.send_event = 0;
            if let Some(device) = device {
                gdk_ffi::gdk_event_set_device(event, device.to_glib_none().0);
                gdk_ffi::gdk_event_set_source_device(event, device.to_glib_none().0);
            }
            event
        }
    }

    fn send(&self, event: *mut gdk_ffi::GdkEvent) {
        // SAFETY: main thread (with_webview runs there); `event` is a
        // complete event from `Target::event`, freed exactly once here.
        unsafe {
            gtk::ffi::gtk_widget_event(self.webview.to_glib_none().0, event);
            gdk_ffi::gdk_event_free(event);
        }
    }

    fn pointer(&self, pointer: &GdkPointer) {
        let (x, y) = pointer.in_view(self.offset);
        let (x_root, y_root) = (
            self.origin.0 + self.offset.0 + x,
            self.origin.1 + self.offset.1 + y,
        );
        let device = self.pointer.as_ref();
        let event = match pointer.kind {
            PointerKind::Enter | PointerKind::Leave => {
                let kind = if pointer.kind == PointerKind::Enter {
                    gdk_ffi::GDK_ENTER_NOTIFY
                } else {
                    gdk_ffi::GDK_LEAVE_NOTIFY
                };
                let event = Self::event(kind, &self.view, device);
                // SAFETY: a crossing event, so `crossing` is its variant.
                unsafe {
                    let crossing = &mut (*event).crossing;
                    crossing.subwindow = std::ptr::null_mut();
                    crossing.time = pointer.time;
                    crossing.x = x;
                    crossing.y = y;
                    crossing.x_root = x_root;
                    crossing.y_root = y_root;
                    crossing.mode = gdk_ffi::GDK_CROSSING_NORMAL;
                    crossing.detail = gdk_ffi::GDK_NOTIFY_NONLINEAR;
                    crossing.focus = glib::ffi::GFALSE;
                    crossing.state = pointer.state;
                }
                event
            }
            PointerKind::Motion => {
                let event = Self::event(gdk_ffi::GDK_MOTION_NOTIFY, &self.view, device);
                // SAFETY: a motion event, so `motion` is its variant.
                unsafe {
                    let motion = &mut (*event).motion;
                    motion.time = pointer.time;
                    motion.x = x;
                    motion.y = y;
                    motion.x_root = x_root;
                    motion.y_root = y_root;
                    motion.axes = std::ptr::null_mut();
                    motion.state = pointer.state;
                    motion.is_hint = 0;
                }
                event
            }
            PointerKind::Press { button, press } => {
                let kind = match press {
                    Press::Single => gdk_ffi::GDK_BUTTON_PRESS,
                    Press::Double => gdk_ffi::GDK_DOUBLE_BUTTON_PRESS,
                    Press::Triple => gdk_ffi::GDK_TRIPLE_BUTTON_PRESS,
                };
                self.button(kind, button, pointer, (x, y), (x_root, y_root))
            }
            PointerKind::Release { button } => self.button(
                gdk_ffi::GDK_BUTTON_RELEASE,
                button,
                pointer,
                (x, y),
                (x_root, y_root),
            ),
            PointerKind::Scroll { dx, dy } => {
                let event = Self::event(gdk_ffi::GDK_SCROLL, &self.view, device);
                // SAFETY: a scroll event, so `scroll` is its variant.
                unsafe {
                    let scroll = &mut (*event).scroll;
                    scroll.time = pointer.time;
                    scroll.x = x;
                    scroll.y = y;
                    scroll.x_root = x_root;
                    scroll.y_root = y_root;
                    scroll.state = pointer.state;
                    scroll.direction = gdk_ffi::GDK_SCROLL_SMOOTH;
                    scroll.delta_x = dx;
                    scroll.delta_y = dy;
                    scroll.is_stop = 0;
                }
                event
            }
        };
        self.send(event);
    }

    fn button(
        &self,
        kind: gdk_ffi::GdkEventType,
        button: u32,
        pointer: &GdkPointer,
        (x, y): (f64, f64),
        (x_root, y_root): (f64, f64),
    ) -> *mut gdk_ffi::GdkEvent {
        let event = Self::event(kind, &self.view, self.pointer.as_ref());
        // SAFETY: a button event, so `button` is its variant.
        unsafe {
            let fields = &mut (*event).button;
            fields.time = pointer.time;
            fields.x = x;
            fields.y = y;
            fields.x_root = x_root;
            fields.y_root = y_root;
            fields.axes = std::ptr::null_mut();
            fields.state = pointer.state;
            fields.button = button;
        }
        event
    }

    fn key(&self, key: &GdkKey) {
        let kind = if key.press {
            gdk_ffi::GDK_KEY_PRESS
        } else {
            gdk_ffi::GDK_KEY_RELEASE
        };
        let event = Self::event(kind, &self.toplevel, self.keyboard.as_ref());
        let string = CString::new(key.string.as_str()).unwrap_or_default();
        // SAFETY: a key event, so `key` is its variant; `string` is a new
        // GLib allocation, which `gdk_event_free` releases.
        unsafe {
            let fields = &mut (*event).key;
            fields.time = key.time;
            fields.state = key.state;
            fields.keyval = key.keyval;
            fields.length = i32::try_from(string.as_bytes().len()).unwrap_or(0);
            fields.string = glib::ffi::g_strdup(string.as_ptr());
            fields.hardware_keycode = key.keycode;
            fields.group = 0;
            fields.is_modifier = u32::from(key.is_modifier);
        }
        self.send(event);
    }
}

#[cfg(test)]
mod lab {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{mpsc, Mutex};
    use std::time::Duration;

    use as_wallpaper::{Modifiers, MouseButton};
    use serde_json::{json, Value};
    use tauri::{WebviewUrl, WebviewWindowBuilder};

    use super::*;

    const LABEL: &str = "lab";
    const HWND: isize = 0x0040_0001;

    /// The page reports in its title, which is cut past 998 characters (measured): keep the report small.
    const PAGE: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>loading</title><style>
html,body{margin:0;height:100%;overflow:hidden;background:#123}
#t{position:absolute;left:100px;top:100px;width:200px;height:150px;background:#00f}
#t:hover{background:#0f0}
#sc{position:absolute;left:400px;top:100px;width:200px;height:150px;overflow:auto}
#inp{position:absolute;left:100px;top:300px;width:200px;height:30px;box-sizing:border-box;border:0;padding:0;font-size:16px}
</style></head><body><div id="t"></div><div id="sc"><div style="width:3000px;height:3000px"></div></div><input id="inp">
<script>
const S={moves:0,last:null,enters:0,downs:[],ups:0,clicks:0,click:null,dbl:0,ctx:0,wheel:{dx:0,dy:0,n:0,mode:-1},keys:[],presses:"",leaves:0};
const P=e=>({x:e.clientX,y:e.clientY,b:e.button,d:e.detail});
const M=e=>(e.shiftKey?"S":"")+(e.ctrlKey?"C":"")+(e.altKey?"A":"")+(e.metaKey?"M":"");
function up(){S.hover=t.matches(":hover");S.input=inp.value;S.top=sc.scrollTop;S.left=sc.scrollLeft;S.active=document.activeElement&&document.activeElement.id;document.title=JSON.stringify(S);}
addEventListener("mousemove",e=>{S.moves++;S.last=P(e);up();});
t.addEventListener("mouseenter",()=>{S.enters++;up();});
t.addEventListener("mouseleave",()=>{S.leaves++;up();});
addEventListener("mousedown",e=>{S.downs.push(P(e));up();});
addEventListener("mouseup",()=>{S.ups++;up();});
addEventListener("click",e=>{S.clicks++;S.click=P(e);up();});
addEventListener("dblclick",()=>{S.dbl++;up();});
addEventListener("contextmenu",e=>{S.ctx++;if(e.target===t)e.preventDefault();up();});
addEventListener("wheel",e=>{S.wheel.dx+=e.deltaX;S.wheel.dy+=e.deltaY;S.wheel.n++;S.wheel.mode=e.deltaMode;up();},{passive:true});
addEventListener("keydown",e=>{S.keys.push(e.key+"|"+e.code+"|"+M(e));up();});
addEventListener("keypress",e=>{S.presses+=e.key;up();});
setInterval(up,100);up();
</script></body></html>"#;

    fn none() -> Modifiers {
        Modifiers::default()
    }

    fn on_main<T: Send + 'static>(
        handle: &AppHandle<tauri::Wry>,
        read: impl FnOnce(&WebView) -> T + Send + 'static,
    ) -> T {
        let window = handle.get_webview_window(LABEL).expect("lab window");
        let (tx, rx) = mpsc::channel();
        window
            .with_webview(move |webview| {
                let _ = tx.send(read(&webview.inner()));
            })
            .expect("with_webview");
        rx.recv_timeout(Duration::from_secs(10))
            .expect("main thread")
    }

    fn report(handle: &AppHandle<tauri::Wry>) -> Value {
        std::thread::sleep(Duration::from_millis(400));
        let title = on_main(handle, |webview| {
            webview.title().map(|t| t.to_string()).unwrap_or_default()
        });
        serde_json::from_str(&title).unwrap_or(Value::String(title))
    }

    fn toplevel(webview: &WebView) -> gtk::Window {
        webview
            .toplevel()
            .and_then(|widget| widget.downcast::<gtk::Window>().ok())
            .expect("toplevel GtkWindow")
    }

    #[derive(Default)]
    struct Probes {
        handed_back: Mutex<Vec<u32>>,
        app_keys: AtomicUsize,
        menus: AtomicUsize,
    }

    impl Probes {
        fn snapshot(&self) -> Value {
            json!({
                "handed_back": *self.handed_back.lock().unwrap(),
                "app_keys": self.app_keys.load(Ordering::SeqCst),
                "menus": self.menus.load(Ordering::SeqCst),
            })
        }
    }

    fn screen(webview: &WebView) -> Value {
        let visible = gtk::Window::list_toplevels()
            .iter()
            .filter(|window| window.is_visible())
            .count();
        let display = webview.display();
        let seat = display.default_seat().expect("seat");
        let grabbed = |device: Option<gdk::Device>| {
            device.is_some_and(|device| display.device_is_grabbed(&device))
        };
        json!({
            "visible": visible,
            "pointer_grabbed": grabbed(seat.pointer()),
            "keyboard_grabbed": grabbed(seat.keyboard()),
        })
    }

    fn real_key(webview: &WebView, keyval: u32, keycode: u16) {
        let window = webview.window().expect("GDK window").toplevel();
        let keyboard = webview
            .display()
            .default_seat()
            .and_then(|seat| seat.keyboard());
        let event = Target::event(gdk_ffi::GDK_KEY_PRESS, &window, keyboard.as_ref());
        // SAFETY: a key event, so `key` is its variant; main thread; the
        // event is freed once, after GTK handled it.
        unsafe {
            let fields = &mut (*event).key;
            fields.time = gdk_map::event_time(now()).wrapping_add(7);
            fields.state = 0;
            fields.keyval = keyval;
            fields.length = 0;
            fields.string = glib::ffi::g_strdup(c"".as_ptr());
            fields.hardware_keycode = keycode;
            fields.group = 0;
            fields.is_modifier = 0;
            gtk::ffi::gtk_main_do_event(event);
            gdk_ffi::gdk_event_free(event);
        }
    }

    struct Driver {
        handle: AppHandle<tauri::Wry>,
        input: Arc<Gtk>,
        scale: i32,
    }

    impl Driver {
        fn feed(&self, event: InputEvent) {
            self.input.push(&self.handle, HWND, LABEL, &event);
        }

        fn at(&self, css: i32) -> i32 {
            css * self.scale
        }

        fn mv(&self, x: i32, y: i32) {
            self.feed(InputEvent::MouseMove {
                x: self.at(x),
                y: self.at(y),
                modifiers: none(),
            });
        }

        fn click(&self, x: i32, y: i32, button: MouseButton, clicks: u32) {
            let (x, y) = (self.at(x), self.at(y));
            self.feed(InputEvent::MouseDown {
                x,
                y,
                button,
                click_count: clicks,
                modifiers: none(),
            });
            self.feed(InputEvent::MouseUp {
                x,
                y,
                button,
                click_count: clicks,
                modifiers: none(),
            });
        }

        fn key(&self, vk: u32, scan: u32, text: Option<&str>, modifiers: Modifiers) {
            for down in [true, false] {
                self.feed(InputEvent::Key {
                    vk,
                    scan,
                    down,
                    repeat: false,
                    text: if down { text.map(String::from) } else { None },
                    modifiers,
                });
            }
        }
    }

    fn drive(handle: AppHandle<tauri::Wry>) -> Vec<(&'static str, Value)> {
        on_main(&handle, |webview| {
            webview.load_html(PAGE, Some("http://lab.invalid/"))
        });
        let ready = Instant::now();
        while report(&handle).get("moves").is_none() {
            assert!(
                ready.elapsed() < Duration::from_secs(30),
                "the page never loaded"
            );
        }
        let scale = on_main(&handle, |webview| webview.scale_factor());
        let driver = Driver {
            handle: handle.clone(),
            input: Arc::new(Gtk::default()),
            scale,
        };
        let mut seen = Vec::new();

        let probes = Arc::new(Probes::default());
        let early = Arc::clone(&probes);
        on_main(&handle, move |webview| {
            let keys = Arc::clone(&early);
            toplevel(webview).connect_event(move |_, event| {
                if let Some(key) = event.downcast_ref::<gdk::EventKey>() {
                    if event.event_type() == gdk::EventType::KeyPress {
                        keys.handed_back
                            .lock()
                            .unwrap()
                            .push(key.keyval().into_glib());
                    }
                }
                glib::Propagation::Proceed
            });
            webview.connect_context_menu(move |_, _, _, _| {
                early.menus.fetch_add(1, Ordering::SeqCst);
                false
            });
        });

        driver.mv(150, 120);
        driver.mv(160, 130);
        seen.push(("hover", report(&handle)));

        assert!(
            driver.input.hook_ids(HWND).is_some(),
            "hooks at the first drain"
        );
        let late = Arc::clone(&probes);
        on_main(&handle, move |webview| {
            toplevel(webview).connect_key_press_event(move |_, _| {
                late.app_keys.fetch_add(1, Ordering::SeqCst);
                glib::Propagation::Proceed
            });
        });

        driver.click(170, 140, MouseButton::Left, 1);
        seen.push(("click", report(&handle)));

        driver.click(180, 150, MouseButton::Left, 1);
        driver.click(180, 150, MouseButton::Left, 2);
        seen.push(("double", report(&handle)));

        driver.click(190, 160, MouseButton::Left, 1);
        std::thread::sleep(Duration::from_millis(50));
        driver.click(190, 160, MouseButton::Left, 1);
        seen.push(("singles", report(&handle)));

        driver.click(200, 170, MouseButton::Right, 1);
        seen.push(("right", report(&handle)));

        // WebKit scrolls only the dominant axis of a smooth scroll that has both.
        driver.mv(500, 170);
        for (delta_x, delta_y) in [(0, -240), (120, 0)] {
            driver.feed(InputEvent::Wheel {
                x: driver.at(500),
                y: driver.at(170),
                delta_x,
                delta_y,
                modifiers: none(),
            });
        }
        seen.push(("wheel", report(&handle)));

        driver.click(200, 315, MouseButton::Left, 1);
        driver.key(0x41, 0x1E, Some("a"), none());
        let shift = Modifiers {
            shift: true,
            ..none()
        };
        driver.key(0x42, 0x30, Some("B"), shift);
        driver.key(0x31, 0x02, Some("1"), none());
        driver.key(0x41, 0x1E, Some("ش"), none());
        driver.key(0x20, 0x39, Some(" "), none());
        driver.key(0x08, 0x0E, Some("\u{8}"), none());
        driver.key(0x25, 0xE04B, None, none());
        seen.push(("keys", report(&handle)));

        let control = Modifiers {
            control: true,
            ..none()
        };
        driver.key(0x41, 0x1E, Some("\u{1}"), control);
        let meta = Modifiers {
            meta: true,
            ..none()
        };
        driver.key(0x4B, 0x25, None, meta);
        driver.key(0x0D, 0x1C, Some("\r"), none());
        seen.push(("modifiers", report(&handle)));

        let before = probes.snapshot();
        driver.key(0x74, 0x3F, None, none());
        driver.key(0x51, 0x10, Some("\u{11}"), control);
        driver.key(0x09, 0x0F, Some("\t"), none());
        driver.key(0x58, 0x2D, Some("x"), none());
        seen.push(("shortcuts", report(&handle)));
        seen.push(("shortcuts_before", before));
        seen.push(("shortcuts_probes", probes.snapshot()));

        on_main(&handle, |webview| real_key(webview, 0xFFC3, 72));
        seen.push(("real", report(&handle)));
        seen.push(("real_probes", probes.snapshot()));

        let responses = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&responses);
        let (owner, dialog, grabbed) = on_main(&handle, move |webview| {
            let owner = gtk::Window::new(gtk::WindowType::Toplevel);
            let dialog = gtk::Dialog::new();
            dialog.set_transient_for(Some(&owner));
            dialog.set_modal(true);
            dialog.connect_response(move |_, _| {
                counted.fetch_add(1, Ordering::SeqCst);
            });
            dialog.show();
            let default = owner.group().expect("default group");
            let grab = default.current_grab();
            let grabbed = json!({
                "dialog_has_grab": grab.as_ref() == Some(dialog.upcast_ref::<gtk::Widget>()),
                "own_group": toplevel(webview).has_group(),
                "dialog_in_default_group": !dialog.has_group(),
            });
            let owner: glib::SendWeakRef<gtk::Window> = owner.downgrade().into();
            let dialog: glib::SendWeakRef<gtk::Dialog> = dialog.downgrade().into();
            (owner, dialog, grabbed)
        });
        seen.push(("dialog_setup", grabbed));
        let before = probes.snapshot();
        driver.key(0x1B, 0x01, None, none());
        report(&handle);
        driver.key(0x59, 0x15, Some("y"), none());
        seen.push(("dialog", report(&handle)));
        seen.push(("dialog_before", before));
        seen.push(("dialog_probes", probes.snapshot()));
        let open = on_main(&handle, move |_| {
            let open = dialog.upgrade().is_some_and(|dialog| dialog.is_visible());
            let dialog = dialog
                .upgrade()
                .map(|dialog| dialog.upcast::<gtk::Widget>());
            let owner = owner.upgrade().map(|owner| owner.upcast::<gtk::Widget>());
            for window in [dialog, owner].into_iter().flatten() {
                // SAFETY: main thread; the test owns both windows and holds
                // no other reference to them.
                unsafe { window.destroy() };
            }
            open
        });
        seen.push((
            "dialog_after",
            json!({ "open": open, "responses": responses.load(Ordering::SeqCst) }),
        ));

        let quiet = on_main(&handle, screen);
        driver.click(700, 500, MouseButton::Right, 1);
        seen.push(("menu", report(&handle)));
        seen.push(("menu_screen_before", quiet));
        seen.push(("menu_screen", on_main(&handle, screen)));
        seen.push(("menu_probes", probes.snapshot()));

        driver.mv(150, 150);
        seen.push(("back", report(&handle)));
        driver.feed(InputEvent::MouseLeave);
        seen.push(("leave", report(&handle)));

        let (keys, menu) = driver.input.hook_ids(HWND).expect("hooks");
        driver.input.clear(HWND);
        assert!(driver.input.hook_ids(HWND).is_none(), "the lane let go");
        std::thread::sleep(Duration::from_millis(300));
        let connected = on_main(&handle, move |webview| {
            let is_connected = |object: *mut glib::gobject_ffi::GObject, id| {
                // SAFETY: a live object on the main thread; only reads.
                unsafe { glib::gobject_ffi::g_signal_handler_is_connected(object, id) != 0 }
            };
            let window = toplevel(webview);
            json!({
                "keys": is_connected(window.upcast_ref::<glib::Object>().to_glib_none().0, keys),
                "menu": is_connected(webview.upcast_ref::<glib::Object>().to_glib_none().0, menu),
                "own_group": window.has_group(),
            })
        });
        seen.push(("cleared", connected));

        let stale = Arc::clone(&driver.input);
        let grouped = on_main(&handle, move |webview| {
            stale.drain(HWND, webview);
            toplevel(webview).has_group()
        });
        seen.push((
            "stale",
            json!({ "hooks": driver.input.hook_ids(HWND).is_some(), "own_group": grouped }),
        ));
        seen
    }

    #[test]
    #[ignore = "creates a window: set TAURI_PLUGIN_WALLPAPER_LAB=1 under an X display"]
    fn synthesised_events_reach_the_page() {
        if std::env::var_os("TAURI_PLUGIN_WALLPAPER_LAB").is_none() {
            return;
        }
        let app = tauri::Builder::<tauri::Wry>::new()
            .any_thread()
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .expect("app");
        WebviewWindowBuilder::new(
            &app,
            LABEL,
            WebviewUrl::External("about:blank".parse().expect("URL")),
        )
        .inner_size(800.0, 600.0)
        .position(0.0, 0.0)
        .focused(false)
        .build()
        .expect("window");
        let handle = app.handle().clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let driven = std::panic::AssertUnwindSafe(|| drive(handle.clone()));
            let seen = std::panic::catch_unwind(driven);
            let _ = tx.send(seen);
            handle.exit(0);
        });
        app.run_return(|_, _| {});
        let seen = rx.recv().expect("driver").expect("driver panicked");
        for (step, report) in &seen {
            println!("{step}: {report}");
        }
        let step = |name: &str| -> &Value {
            &seen.iter().find(|(step, _)| *step == name).expect("step").1
        };

        let hover = step("hover");
        assert_eq!(hover["last"]["x"], 160, "{hover}");
        assert_eq!(hover["last"]["y"], 130, "{hover}");
        assert_eq!(hover["enters"], 1, "{hover}");
        assert_eq!(hover["hover"], true, "{hover}");

        let click = step("click");
        assert_eq!(click["clicks"], 1, "{click}");
        assert_eq!(click["ups"], 1, "{click}");
        assert_eq!(click["click"]["x"], 170, "{click}");
        assert_eq!(click["click"]["y"], 140, "{click}");
        assert_eq!(click["click"]["d"], 1, "{click}");

        let double = step("double");
        assert_eq!(double["dbl"], 1, "{double}");
        let downs = double["downs"].as_array().unwrap();
        assert_eq!(downs.len(), 3, "one mousedown per press: {double}");
        assert_eq!(downs[2]["d"], 2, "{double}");

        let singles = step("singles");
        assert_eq!(singles["dbl"], 1, "no new double click: {singles}");
        let downs = singles["downs"].as_array().unwrap();
        assert_eq!(downs.len(), 5, "{singles}");
        assert_eq!(downs[3]["d"], 1, "{singles}");
        assert_eq!(downs[4]["d"], 1, "{singles}");

        let right = step("right");
        assert_eq!(right["ctx"], 1, "{right}");
        assert_eq!(right["downs"][5]["b"], 2, "{right}");
        assert_eq!(
            step("menu_probes")["menus"],
            1,
            "a cancelled contextmenu asks for no native menu, the next does"
        );

        let wheel = step("wheel");
        assert!(
            wheel["wheel"]["dy"].as_f64().unwrap() > 0.0,
            "toward the user scrolls down: {wheel}"
        );
        assert!(
            wheel["wheel"]["dx"].as_f64().unwrap() > 0.0,
            "positive is right: {wheel}"
        );
        assert!(wheel["top"].as_f64().unwrap() > 0.0, "{wheel}");
        assert!(wheel["left"].as_f64().unwrap() > 0.0, "{wheel}");

        let keys = step("keys");
        assert_eq!(keys["active"], "inp", "{keys}");
        assert_eq!(keys["input"], "aB1ش", "{keys}");
        let typed: Vec<&str> = keys["keys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|key| key.as_str().unwrap())
            .collect();
        assert_eq!(
            typed,
            [
                "a|KeyA|",
                "B|KeyB|S",
                "1|Digit1|",
                "ش|KeyA|",
                " |Space|",
                "Backspace|Backspace|",
                "ArrowLeft|ArrowLeft|"
            ],
            "{keys}"
        );

        let modifiers = step("modifiers");
        let typed: Vec<&str> = modifiers["keys"]
            .as_array()
            .unwrap()
            .iter()
            .skip(7)
            .map(|key| key.as_str().unwrap())
            .collect();
        assert_eq!(
            typed,
            ["a|KeyA|C", "k|KeyK|M", "Enter|Enter|"],
            "{modifiers}"
        );
        assert_eq!(modifiers["input"], "k", "{modifiers}");
        assert!(
            modifiers["presses"].as_str().unwrap().ends_with("Enter"),
            "{modifiers}"
        );

        let shortcuts = step("shortcuts");
        let typed: Vec<&str> = shortcuts["keys"]
            .as_array()
            .unwrap()
            .iter()
            .skip(10)
            .map(|key| key.as_str().unwrap())
            .collect();
        assert_eq!(
            typed,
            ["F5|F5|", "q|KeyQ|C", "Tab|Tab|", "x|KeyX|"],
            "the page gets every key, the one after the handed-back ones too: {shortcuts}"
        );
        let handed_back = |name: &str| -> Vec<u64> {
            step(name)["handed_back"]
                .as_array()
                .unwrap()
                .iter()
                .map(|keyval| keyval.as_u64().unwrap())
                .collect()
        };
        let before = handed_back("shortcuts_before");
        let after = handed_back("shortcuts_probes");
        let new = &after[before.len()..];
        assert!(
            new.contains(&0xFFC2) && new.contains(&0x71),
            "WebKitGTK handed F5 and Ctrl+Q back to GTK: {new:x?}"
        );
        let probes = step("shortcuts_probes");
        assert_eq!(
            probes["app_keys"], 0,
            "no mirrored key reached the app's handlers: {probes}"
        );
        let real = step("real_probes");
        assert!(
            real["app_keys"].as_u64().unwrap() >= 1,
            "a real key still reaches them: {real}"
        );

        let menu = step("menu");
        assert_eq!(menu["ctx"], 2, "the page got its contextmenu: {menu}");
        let downs = menu["downs"].as_array().unwrap();
        assert_eq!(downs.last().unwrap()["b"], 2, "{menu}");
        assert_eq!(
            step("menu_screen"),
            step("menu_screen_before"),
            "no popup and no grab"
        );
        assert_eq!(step("menu_screen")["pointer_grabbed"], false);
        assert_eq!(step("menu_screen")["keyboard_grabbed"], false);

        assert_eq!(step("back")["hover"], true, "{}", step("back"));
        let leave = step("leave");
        assert_eq!(leave["hover"], false, "{leave}");
        assert!(leave["leaves"].as_i64().unwrap() >= 1, "{leave}");

        let setup = step("dialog_setup");
        assert_eq!(setup["dialog_has_grab"], true, "{setup}");
        assert_eq!(setup["dialog_in_default_group"], true, "{setup}");
        assert_eq!(setup["own_group"], true, "{setup}");
        let new = &handed_back("dialog_probes")[handed_back("dialog_before").len()..];
        assert!(
            new.contains(&0xFF1B),
            "WebKitGTK handed Escape back to GTK: {new:x?}"
        );
        let after = step("dialog_after");
        assert_eq!(after["responses"], 0, "the dialog got no key: {after}");
        assert_eq!(after["open"], true, "{after}");
        let dialog = step("dialog");
        let typed: Vec<&str> = dialog["keys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|key| key.as_str().unwrap())
            .collect();
        assert_eq!(
            typed[typed.len().saturating_sub(2)..],
            ["Escape|Escape|", "y|KeyY|"],
            "the page gets the key after the handed-back Escape: {dialog}"
        );
        assert_eq!(
            step("dialog_probes")["app_keys"],
            step("dialog_before")["app_keys"],
            "no mirrored key reached the app's handlers"
        );

        let cleared = step("cleared");
        assert_eq!(cleared["keys"], false, "{cleared}");
        assert_eq!(cleared["menu"], false, "{cleared}");
        assert_eq!(cleared["own_group"], false, "{cleared}");
        let stale = step("stale");
        assert_eq!(stale["hooks"], false, "{stale}");
        assert_eq!(stale["own_group"], false, "{stale}");
    }
}
