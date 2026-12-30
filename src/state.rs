use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Debug, Default, Clone, Copy)]
struct Flags {
    attached: bool,
    pinned: bool,
}

#[derive(Debug, Default)]
pub(crate) struct WindowStates(Mutex<HashMap<String, Flags>>);

impl WindowStates {
    pub fn set_attached(&self, label: &str, attached: bool) -> bool {
        let mut map = self.0.lock().unwrap();
        let flags = map.entry(label.to_string()).or_default();
        let changed = flags.attached != attached;
        flags.attached = attached;
        changed
    }

    pub fn set_pinned(&self, label: &str, pinned: bool) -> bool {
        let mut map = self.0.lock().unwrap();
        let flags = map.entry(label.to_string()).or_default();
        let changed = flags.pinned != pinned;
        flags.pinned = pinned;
        changed
    }

    pub fn clear_attached(&self, label: &str) -> bool {
        let mut map = self.0.lock().unwrap();
        match map.get_mut(label) {
            Some(flags) if flags.attached => {
                flags.attached = false;
                true
            }
            _ => false,
        }
    }

    pub fn is_attached(&self, label: &str) -> bool {
        let map = self.0.lock().unwrap();
        map.get(label).map(|f| f.attached).unwrap_or(false)
    }

    pub fn is_pinned(&self, label: &str) -> bool {
        let map = self.0.lock().unwrap();
        map.get(label).map(|f| f.pinned).unwrap_or(false)
    }

    pub fn remove(&self, label: &str) {
        let mut map = self.0.lock().unwrap();
        map.remove(label);
    }
}
