//! Spring physics. Every KiteOS motion is a Spring: interruptible, velocity-preserving.
use crate::math::*;

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub x: f32,
    pub v: f32,
    pub target: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl Spring {
    pub const fn new(x: f32) -> Self {
        Spring { x, v: 0.0, target: x, stiffness: 320.0, damping: 28.0 }
    }
    /// Build from stiffness and damping ratio (1.0 = critically damped).
    pub fn tuned(x: f32, stiffness: f32, ratio: f32) -> Self {
        let damping = 2.0 * ratio * sqrtf(stiffness);
        Spring { x, v: 0.0, target: x, stiffness, damping }
    }
    /// Retarget without touching position or velocity (interruptible).
    pub fn set_target(&mut self, t: f32) {
        self.target = t;
    }
    /// Retarget and kick with a release velocity (px/s) from a fling.
    pub fn release(&mut self, t: f32, velocity: f32) {
        self.target = t;
        self.v = velocity;
    }
    /// Directly track a finger: position follows input, velocity measured.
    pub fn drag_to(&mut self, x: f32, dt: f32) {
        if dt > 0.0 {
            self.v = (x - self.x) / dt;
        }
        self.x = x;
        self.target = x;
    }
    pub fn snap(&mut self, x: f32) {
        self.x = x;
        self.target = x;
        self.v = 0.0;
    }
    pub fn settled(&self) -> bool {
        absf(self.v) < 0.5 && absf(self.x - self.target) < 0.05
    }
    /// Advance by dt seconds using fixed 1/240 s substeps (semi-implicit Euler).
    pub fn step(&mut self, dt: f32) {
        let mut t = minf(dt, 0.1);
        while t > 0.0 {
            let h = minf(t, 1.0 / 240.0);
            let a = -self.stiffness * (self.x - self.target) - self.damping * self.v;
            self.v += a * h;
            self.x += self.v * h;
            t -= h;
        }
        if self.settled() {
            self.x = self.target;
            self.v = 0.0;
        }
    }
}

/// Simple tween used for color/alpha fades where overshoot is undesirable.
#[derive(Clone, Copy, Debug)]
pub struct Ease {
    pub x: f32,
    pub target: f32,
    pub rate: f32,
}
impl Ease {
    pub const fn new(x: f32) -> Self {
        Ease { x, target: x, rate: 14.0 }
    }
    pub fn step(&mut self, dt: f32) {
        let k = 1.0 - 1.0 / (1.0 + self.rate * dt);
        self.x += (self.target - self.x) * k;
        if absf(self.x - self.target) < 0.001 {
            self.x = self.target;
        }
    }
    pub fn settled(&self) -> bool {
        self.x == self.target
    }
}

/// Velocity tracker over the last ~100 ms of samples.
#[derive(Clone, Default)]
pub struct VelocityTracker {
    t: [f32; 8],
    x: [f32; 8],
    y: [f32; 8],
    n: usize,
    head: usize,
}
impl VelocityTracker {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn reset(&mut self) {
        self.n = 0;
        self.head = 0;
    }
    pub fn add(&mut self, t: f32, x: f32, y: f32) {
        self.t[self.head] = t;
        self.x[self.head] = x;
        self.y[self.head] = y;
        self.head = (self.head + 1) % 8;
        if self.n < 8 {
            self.n += 1;
        }
    }
    /// Returns (vx, vy) in px/s using the oldest sample within 120 ms.
    pub fn velocity(&self) -> (f32, f32) {
        if self.n < 2 {
            return (0.0, 0.0);
        }
        let newest = (self.head + 8 - 1) % 8;
        let tn = self.t[newest];
        let mut oldest = newest;
        for i in 1..self.n {
            let idx = (newest + 8 - i) % 8;
            if tn - self.t[idx] > 0.12 {
                break;
            }
            oldest = idx;
        }
        let dt = tn - self.t[oldest];
        if dt <= 0.001 {
            return (0.0, 0.0);
        }
        ((self.x[newest] - self.x[oldest]) / dt, (self.y[newest] - self.y[oldest]) / dt)
    }
}
