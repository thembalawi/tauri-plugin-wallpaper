use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use as_wallpaper::InputEvent;

use super::mirror::{Action, Mirror};

pub(crate) const LANE_LIMIT: usize = 256;
/// A drain scheduled this long ago that has not finished is taken for lost, and the next push schedules
/// another.
pub(crate) const STALL: Duration = Duration::from_secs(2);

#[derive(Debug, Default)]
pub(crate) struct Lane<S> {
    mirror: Mirror,
    queue: VecDeque<Action>,
    scheduled: Option<Instant>,
    state: S,
}

impl<S: Default> Lane<S> {
    fn enqueue(&mut self, action: Action) {
        if action.is_plain_move() && self.queue.back().is_some_and(Action::is_plain_move) {
            self.queue.pop_back();
        }
        if self.queue.len() >= LANE_LIMIT {
            let victim = self
                .queue
                .iter()
                .position(Action::is_plain_move)
                .or_else(|| self.queue.iter().position(Action::is_droppable));
            match victim {
                Some(index) => {
                    self.queue.remove(index);
                }
                None if action.is_droppable() => return,
                None => {}
            }
        }
        self.queue.push_back(action);
    }

    fn claim(&mut self, now: Instant) -> bool {
        match self.scheduled {
            Some(since) if now.duration_since(since) < STALL => false,
            _ => {
                self.scheduled = Some(now);
                true
            }
        }
    }

    fn next(&mut self) -> Option<Action> {
        let action = self.queue.pop_front();
        if action.is_none() {
            self.scheduled = None;
        }
        action
    }

    fn reset(&mut self) -> S {
        self.queue.clear();
        self.mirror = Mirror::default();
        std::mem::take(&mut self.state)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Lanes<S> {
    lanes: Mutex<HashMap<isize, Lane<S>>>,
}

impl<S: Default> Lanes<S> {
    fn lanes(&self) -> MutexGuard<'_, HashMap<isize, Lane<S>>> {
        self.lanes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn push(&self, hwnd: isize, event: &InputEvent, now: Instant) -> bool {
        let mut lanes = self.lanes();
        let lane = lanes.entry(hwnd).or_default();
        let actions = lane.mirror.map(event);
        if actions.is_empty() {
            return false;
        }
        for action in actions {
            lane.enqueue(action);
        }
        lane.claim(now)
    }

    pub fn next<T>(&self, hwnd: isize, describe: impl FnOnce(Action, &mut S) -> T) -> Option<T> {
        let mut lanes = self.lanes();
        let lane = lanes.get_mut(&hwnd)?;
        let action = lane.next()?;
        Some(describe(action, &mut lane.state))
    }

    #[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
    pub fn state<T>(&self, hwnd: isize, f: impl FnOnce(&mut S) -> T) -> Option<T> {
        self.lanes().get_mut(&hwnd).map(|lane| f(&mut lane.state))
    }

    pub fn idle(&self, hwnd: isize) {
        if let Some(lane) = self.lanes().get_mut(&hwnd) {
            lane.queue.clear();
            lane.scheduled = None;
        }
    }

    pub fn clear(&self, hwnd: isize) -> Option<S> {
        self.lanes().get_mut(&hwnd).map(Lane::reset)
    }

    pub fn forget(&self, hwnd: isize) -> Option<S> {
        self.lanes().remove(&hwnd).map(|lane| lane.state)
    }

    #[cfg(test)]
    fn waiting(&self, hwnd: isize) -> Vec<Action> {
        self.lanes()
            .get(&hwnd)
            .map(|lane| lane.queue.iter().cloned().collect())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use as_wallpaper::{Modifiers, MouseButton};

    use super::super::mirror::Pointer;
    use super::*;

    fn none() -> Modifiers {
        Modifiers::default()
    }

    fn mv(x: i32) -> InputEvent {
        InputEvent::MouseMove {
            x,
            y: 0,
            modifiers: none(),
        }
    }

    fn press(x: i32) -> InputEvent {
        InputEvent::MouseDown {
            x,
            y: 0,
            button: MouseButton::Left,
            click_count: 1,
            modifiers: none(),
        }
    }

    fn key(vk: u32) -> InputEvent {
        InputEvent::Key {
            vk,
            scan: 0,
            down: true,
            repeat: false,
            text: None,
            modifiers: none(),
        }
    }

    fn wheel() -> InputEvent {
        InputEvent::Wheel {
            x: 0,
            y: 0,
            delta_x: 0,
            delta_y: 120,
            modifiers: none(),
        }
    }

    fn kind(action: &Action) -> Option<Pointer> {
        match action {
            Action::Pointer { kind, .. } => Some(*kind),
            Action::Key(_) => None,
        }
    }

    fn x_of(action: &Action) -> i32 {
        match action {
            Action::Pointer { x, .. } => *x,
            Action::Key(_) => panic!("a key"),
        }
    }

    #[test]
    fn the_first_push_schedules_and_later_ones_join() {
        let lanes = Lanes::<()>::default();
        let now = Instant::now();
        assert!(lanes.push(1, &mv(1), now));
        assert!(!lanes.push(1, &press(1), now));
        assert!(
            lanes.push(2, &mv(1), now),
            "another window has its own lane"
        );
        let mut seen = Vec::new();
        while let Some(action) = lanes.next(1, |action, _| action) {
            seen.push(kind(&action));
        }
        assert_eq!(
            seen,
            [
                Some(Pointer::Enter),
                Some(Pointer::Move),
                Some(Pointer::Down {
                    button: super::super::mirror::Button::Left,
                    clicks: 1
                })
            ]
        );
        assert!(lanes.push(1, &mv(2), now), "an empty queue idled the lane");
    }

    #[test]
    fn an_event_without_actions_schedules_nothing() {
        let lanes = Lanes::<()>::default();
        assert!(!lanes.push(1, &InputEvent::MouseLeave, Instant::now()));
        assert!(lanes.waiting(1).is_empty());
    }

    #[test]
    fn waiting_moves_collapse_into_the_newest() {
        let lanes = Lanes::<()>::default();
        let now = Instant::now();
        lanes.push(1, &mv(1), now);
        lanes.push(1, &mv(2), now);
        lanes.push(1, &mv(3), now);
        let waiting = lanes.waiting(1);
        assert_eq!(waiting.len(), 2, "the enter and the newest move");
        assert_eq!(x_of(&waiting[1]), 3);
        lanes.push(1, &key(0x41), now);
        lanes.push(1, &mv(4), now);
        lanes.push(1, &mv(5), now);
        let waiting = lanes.waiting(1);
        assert_eq!(waiting.len(), 4, "a move never jumps over a key");
        assert_eq!(x_of(&waiting[3]), 5);
        lanes.push(1, &press(5), now);
        lanes.push(1, &mv(6), now);
        lanes.push(1, &mv(7), now);
        assert_eq!(lanes.waiting(1).len(), 7);
    }

    #[test]
    fn a_stalled_drain_is_replaced() {
        let lanes = Lanes::<()>::default();
        let start = Instant::now();
        assert!(lanes.push(1, &mv(1), start));
        assert!(!lanes.push(1, &mv(2), start + STALL / 2));
        assert!(lanes.push(1, &mv(3), start + STALL));
    }

    #[test]
    fn idle_drops_and_unschedules_clear_also_forgets_state() {
        let lanes = Lanes::<u32>::default();
        let now = Instant::now();
        lanes.push(1, &mv(1), now);
        lanes.next(1, |_, state| *state = 7);
        lanes.idle(1);
        assert!(lanes.waiting(1).is_empty());
        assert!(lanes.push(1, &press(1), now), "idle lanes schedule again");
        assert_eq!(
            lanes.next(1, |_, state| *state),
            Some(7),
            "idle keeps state"
        );
        assert_eq!(lanes.state(1, |state| *state), Some(7));
        assert_eq!(lanes.clear(1), Some(7), "clear hands the state back");
        assert_eq!(lanes.state(1, |state| *state), Some(0));
        assert_eq!(lanes.next(1, |_, state| *state), None);
        lanes.push(1, &mv(1), now);
        assert_eq!(
            lanes.next(1, |action, state| (kind(&action), *state)),
            Some((Some(Pointer::Enter), 0))
        );
        lanes.state(1, |state| *state = 9);
        assert_eq!(lanes.forget(1), Some(9), "forget hands the state back");
        assert_eq!(lanes.next(1, |action, _| action), None);
        assert_eq!(lanes.state(1, |state| *state), None);
        assert_eq!(lanes.clear(1), None);
        assert_eq!(lanes.forget(1), None);
    }

    #[test]
    fn a_full_lane_drops_the_oldest_move_first_then_wheel_steps() {
        let mut lane = Lane::<()>::default();
        let mut mirror = Mirror::default();
        let mut add = |lane: &mut Lane<()>, event: InputEvent| {
            for action in mirror.map(&event) {
                lane.enqueue(action);
            }
        };
        add(&mut lane, wheel());
        add(&mut lane, mv(1));
        for vk in 0..(LANE_LIMIT as u32 - 3) {
            add(&mut lane, key(vk));
        }
        assert_eq!(lane.queue.len(), LANE_LIMIT);
        add(&mut lane, press(5));
        assert_eq!(lane.queue.len(), LANE_LIMIT);
        assert_eq!(kind(&lane.queue[0]), Some(Pointer::Enter));
        assert_eq!(
            kind(&lane.queue[1]),
            Some(Pointer::Wheel { dx: 0, dy: 120 }),
            "the move went first"
        );
        add(&mut lane, press(6));
        assert_eq!(lane.queue.len(), LANE_LIMIT);
        assert_eq!(kind(&lane.queue[1]), None, "then the wheel step");
    }

    #[test]
    fn a_full_lane_never_drops_what_must_arrive() {
        let mut lane = Lane::<()>::default();
        let mut mirror = Mirror::default();
        for vk in 0..(LANE_LIMIT as u32) {
            for action in mirror.map(&key(vk)) {
                lane.enqueue(action);
            }
        }
        for action in mirror.map(&mv(9)) {
            lane.enqueue(action);
        }
        assert_eq!(lane.queue.len(), LANE_LIMIT + 1, "the enter is kept");
        assert_eq!(kind(lane.queue.back().unwrap()), Some(Pointer::Enter));
        for action in mirror.map(&InputEvent::MouseLeave) {
            lane.enqueue(action);
        }
        assert_eq!(kind(lane.queue.back().unwrap()), Some(Pointer::Leave));
        assert!(lane.queue.iter().all(|action| !action.is_droppable()));
    }
}
