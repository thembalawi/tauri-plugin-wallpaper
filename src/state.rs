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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_not_attached_not_pinned() {
        let states = WindowStates::default();
        assert!(!states.is_attached("main"));
        assert!(!states.is_pinned("main"));
    }

    #[test]
    fn tracks_attached_and_pinned_independently() {
        let states = WindowStates::default();

        assert!(states.set_attached("wallpaper", true));
        assert!(states.set_pinned("pin", true));

        assert!(states.is_attached("wallpaper"));
        assert!(!states.is_pinned("wallpaper"));
        assert!(states.is_pinned("pin"));
        assert!(!states.is_attached("pin"));
    }

    #[test]
    fn set_reports_change() {
        let states = WindowStates::default();
        assert!(states.set_attached("w", true));
        assert!(!states.set_attached("w", true));
        assert!(states.set_attached("w", false));
        assert!(!states.set_attached("w", false));
    }

    #[test]
    fn remove_clears_all_flags() {
        let states = WindowStates::default();
        states.set_attached("w", true);
        states.set_pinned("w", true);
        states.remove("w");
        assert!(!states.is_attached("w"));
        assert!(!states.is_pinned("w"));
    }

    #[test]
    fn clear_attached_ignores_unknown_windows() {
        let states = WindowStates::default();
        assert!(!states.clear_attached("gone"));
        assert!(states.set_attached("w", true));
        assert!(states.clear_attached("w"));
        assert!(!states.clear_attached("w"));
        assert!(!states.is_attached("w"));
    }
}
