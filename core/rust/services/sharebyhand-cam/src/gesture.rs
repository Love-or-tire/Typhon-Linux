//! Open hand, fist, and the order in which the daemon wants to hear about them.

use std::time::{Duration, Instant};

const WRIST: usize = 0;
const STEADY_FRAMES: u32 = 3;
const FIST_WITHIN: Duration = Duration::from_millis(4500);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture {
    Open,
    Fist,
    Neutral,
}

pub fn classify(joints: &[(f32, f32); 21]) -> Gesture {
    let distance =
        |a: usize, b: usize| (joints[a].0 - joints[b].0).hypot(joints[a].1 - joints[b].1);
    let thumb = distance(4, 17) > distance(3, 17) * 1.08;
    let fingers = [(8, 6), (12, 10), (16, 14), (20, 18)]
        .into_iter()
        .filter(|&(tip, pip)| distance(tip, WRIST) > distance(pip, WRIST) * 1.08)
        .count();
    match fingers + usize::from(thumb) {
        4.. => Gesture::Open,
        0..=1 => Gesture::Fist,
        _ => Gesture::Neutral,
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    /// Open hand, then fist: send.
    Sending,
    /// Open hand: receive.
    Receiving,
}

pub struct Watch {
    mode: Mode,
    last: Gesture,
    steady: u32,
    opened: Option<Instant>,
}

impl Watch {
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            last: Gesture::Neutral,
            steady: 0,
            opened: None,
        }
    }

    /// Takes one frame's gesture; returns the event to report and whether that ends the watch.
    pub fn see(&mut self, gesture: Option<Gesture>, now: Instant) -> Option<(&'static str, bool)> {
        let Some(gesture) = gesture else {
            self.steady = 0;
            return None;
        };
        self.steady = if gesture == self.last {
            self.steady + 1
        } else {
            1
        };
        self.last = gesture;
        if self.steady < STEADY_FRAMES {
            return None;
        }
        match (self.mode, gesture) {
            (Mode::Receiving, Gesture::Open) => Some(("five_receive", true)),
            (Mode::Sending, Gesture::Open) => {
                let first = self.opened.replace(now).is_none();
                first.then_some(("five_send", false))
            }
            (Mode::Sending, Gesture::Fist)
                if self.opened.is_some_and(|t| now - t <= FIST_WITHIN) =>
            {
                Some(("fist_send", true))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hand above its wrist, fingers stretched (`reach` 1) or curled (`reach` 0.3).
    fn hand(reach: f32) -> [(f32, f32); 21] {
        let mut joints = [(0.5, 0.9); 21];
        for finger in 0..5 {
            let x = 0.3 + finger as f32 * 0.1;
            let tip = if reach > 0.5 { 0.2 } else { 0.7 };
            for (i, y) in [0.6, 0.5, 0.4, tip].into_iter().enumerate() {
                joints[1 + finger * 4 + i] = (x, y);
            }
        }
        if reach <= 0.5 {
            joints[4] = (0.65, 0.6);
        }
        joints
    }

    #[test]
    fn tells_an_open_hand_from_a_fist() {
        assert_eq!(classify(&hand(1.0)), Gesture::Open);
        assert_eq!(classify(&hand(0.3)), Gesture::Fist);
    }

    #[test]
    fn sends_on_open_then_fist_only_in_time() {
        let start = Instant::now();
        let mut watch = Watch::new(Mode::Sending);
        let mut see = |g, at: u64| watch.see(Some(g), start + Duration::from_secs(at));
        assert_eq!(see(Gesture::Fist, 0), None);
        assert_eq!(see(Gesture::Fist, 0), None);
        assert_eq!(see(Gesture::Fist, 0), None);
        assert_eq!(see(Gesture::Open, 1), None);
        assert_eq!(see(Gesture::Open, 1), None);
        assert_eq!(see(Gesture::Open, 1), Some(("five_send", false)));
        assert_eq!(see(Gesture::Open, 1), None);
        assert_eq!(see(Gesture::Fist, 9), None);
        assert_eq!(see(Gesture::Fist, 9), None);
        assert_eq!(see(Gesture::Fist, 9), None);
        assert_eq!(see(Gesture::Open, 10), None);
        see(Gesture::Open, 10);
        see(Gesture::Open, 10);
        see(Gesture::Fist, 11);
        see(Gesture::Fist, 11);
        assert_eq!(see(Gesture::Fist, 11), Some(("fist_send", true)));
    }
}
