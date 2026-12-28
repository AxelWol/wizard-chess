//! Chess clock with increment. Time is fed in by the caller.

use crate::Color;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TimeControl {
    pub name: &'static str,
    pub base: f32,
    pub increment: f32,
}

pub const UNTIMED: TimeControl = TimeControl { name: "Untimed", base: 0.0, increment: 0.0 };
pub const CONTROLS: [TimeControl; 5] = [
    UNTIMED,
    TimeControl { name: "Bullet 1+0", base: 60.0, increment: 0.0 },
    TimeControl { name: "Blitz 3+2", base: 180.0, increment: 2.0 },
    TimeControl { name: "Blitz 5+0", base: 300.0, increment: 0.0 },
    TimeControl { name: "Rapid 10+5", base: 600.0, increment: 5.0 },
];

#[derive(Clone, Debug)]
pub struct Clock {
    pub control: TimeControl,
    pub left: [f32; 2],
}

impl Clock {
    pub fn new(control: TimeControl) -> Self {
        Clock { control, left: [control.base; 2] }
    }
    pub fn timed(&self) -> bool {
        self.control.base > 0.0
    }
    /// Runs `side`'s clock; returns true when its flag has fallen.
    pub fn tick(&mut self, side: Color, dt: f32) -> bool {
        if !self.timed() {
            return false;
        }
        let t = &mut self.left[side.idx()];
        *t = (*t - dt).max(0.0);
        *t == 0.0
    }
    pub fn moved(&mut self, side: Color) {
        if self.timed() {
            self.left[side.idx()] += self.control.increment;
        }
    }
    pub fn text(&self, side: Color) -> String {
        if !self.timed() {
            return "--:--".into();
        }
        let t = self.left[side.idx()];
        if t < 10.0 {
            format!("0:{t:04.1}")
        } else {
            let s = t.ceil() as u32;
            format!("{}:{:02}", s / 60, s % 60)
        }
    }
}
