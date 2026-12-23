//! Raw input events and the gesture recognizer that turns them into the
//! KiteOS "flow" language: four edge swipes, corner diagonals, two-finger
//! swipe, pinch, and ordinary content gestures (tap / long-press / pan).
use crate::anim::VelocityTracker;
use crate::math::*;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Down,
    Move,
    Up,
    Cancel,
}

#[derive(Clone, Copy, Debug)]
pub struct TouchEvent {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub phase: Phase,
    pub t_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Char(char),
    Backspace,
    Enter,
    Left,
    Right,
    Up,
    Down,
    Back,
    Home,
    Menu,
    Tab,
}

#[derive(Clone, Copy, Debug)]
pub struct KeyEvent {
    pub key: Key,
    pub pressed: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum InputEvent {
    Touch(TouchEvent),
    Key(KeyEvent),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, Debug)]
pub enum Gesture {
    /// Finger went down (raw, for press feedback).
    Down { x: f32, y: f32 },
    EdgeBegin { edge: Edge },
    /// dx/dy: displacement since touch start. vx/vy: px/s.
    EdgeMove { edge: Edge, dx: f32, dy: f32, x: f32, y: f32, vx: f32, vy: f32 },
    EdgeEnd { edge: Edge, dx: f32, dy: f32, vx: f32, vy: f32, cancelled: bool },
    CornerSwipe { corner: Corner },
    TwoSwipeBegin,
    TwoSwipeMove { dy: f32 },
    TwoSwipeEnd { dy: f32, vy: f32 },
    Tap { x: f32, y: f32 },
    DoubleTap { x: f32, y: f32 },
    LongPress { x: f32, y: f32 },
    PanBegin { x: f32, y: f32 },
    Pan { x: f32, y: f32, dx: f32, dy: f32, vx: f32, vy: f32 },
    PanEnd { x: f32, y: f32, vx: f32, vy: f32 },
    Pinch { cx: f32, cy: f32, scale: f32, dscale: f32, pdx: f32, pdy: f32 },
    PinchEnd,
    /// Finger lifted without a recognised gesture (release feedback).
    Up,
}

#[derive(Clone, Copy)]
struct Pointer {
    id: u32,
    sx: f32,
    sy: f32,
    x: f32,
    y: f32,
    t0: u64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Idle,
    Pending,
    Edge(Edge),
    Corner(Corner),
    Pan,
    TwoUndecided,
    TwoSwipe,
    Pinch,
    LongPressed,
    Ignored,
}

pub struct GestureRecognizer {
    pub w: f32,
    pub h: f32,
    pub dp: f32,
    /// Side edge zone as a fraction of the width (0 = default 22 dp).
    pub side_frac: f32,
    mode: Mode,
    p: [Option<Pointer>; 2],
    vt: VelocityTracker,
    last_tap_t: u64,
    last_tap_x: f32,
    last_tap_y: f32,
    pinch_d0: f32,
    pinch_last: f32,
    pinch_c: (f32, f32),
    two_start_y: f32,
    corner_fired: bool,
}

impl GestureRecognizer {
    pub fn new(w: f32, h: f32, dp: f32) -> Self {
        GestureRecognizer {
            w,
            h,
            dp,
            mode: Mode::Idle,
            p: [None, None],
            side_frac: 0.0,
            vt: VelocityTracker::new(),
            last_tap_t: 0,
            last_tap_x: -1000.0,
            last_tap_y: -1000.0,
            pinch_d0: 1.0,
            pinch_last: 1.0,
            pinch_c: (0.0, 0.0),
            two_start_y: 0.0,
            corner_fired: false,
        }
    }

    pub fn edge_zone(&self) -> f32 {
        22.0 * self.dp
    }
    fn slop(&self) -> f32 {
        10.0 * self.dp
    }
    fn corner_box(&self) -> f32 {
        70.0 * self.dp
    }
    pub fn is_idle(&self) -> bool {
        self.mode == Mode::Idle
    }

    fn start_edge(&self, x: f32, y: f32) -> Option<Edge> {
        let z = self.edge_zone();
        let zs = if self.side_frac > 0.0 { maxf(z, self.w * self.side_frac) } else { z };
        // prefer bottom/top over left/right when both: corners handled separately
        if y >= self.h - z {
            Some(Edge::Bottom)
        } else if y <= z {
            Some(Edge::Top)
        } else if x <= zs {
            Some(Edge::Left)
        } else if x >= self.w - zs {
            Some(Edge::Right)
        } else {
            None
        }
    }
    fn start_corner(&self, x: f32, y: f32) -> Option<Corner> {
        let c = self.corner_box();
        let l = x <= c;
        let r = x >= self.w - c;
        let t = y <= c;
        let b = y >= self.h - c;
        match (l, r, t, b) {
            (true, _, true, _) => Some(Corner::TopLeft),
            (_, true, true, _) => Some(Corner::TopRight),
            (true, _, _, true) => Some(Corner::BottomLeft),
            (_, true, _, true) => Some(Corner::BottomRight),
            _ => None,
        }
    }

    fn pcount(&self) -> usize {
        self.p.iter().filter(|p| p.is_some()).count()
    }
    fn find(&self, id: u32) -> Option<usize> {
        for i in 0..2 {
            if let Some(p) = self.p[i] {
                if p.id == id {
                    return Some(i);
                }
            }
        }
        None
    }

    pub fn tick(&mut self, now_ms: u64, out: &mut Vec<Gesture>) {
        if self.mode == Mode::Pending {
            if let Some(p) = self.p[0] {
                if now_ms.saturating_sub(p.t0) >= 500 {
                    self.mode = Mode::LongPressed;
                    out.push(Gesture::LongPress { x: p.x, y: p.y });
                }
            }
        }
    }

    pub fn on_touch(&mut self, ev: &TouchEvent, out: &mut Vec<Gesture>) {
        let tsec = ev.t_ms as f32 / 1000.0;
        match ev.phase {
            Phase::Down => {
                if self.pcount() >= 2 {
                    return;
                }
                let slot = if self.p[0].is_none() { 0 } else { 1 };
                self.p[slot] = Some(Pointer { id: ev.id, sx: ev.x, sy: ev.y, x: ev.x, y: ev.y, t0: ev.t_ms });
                if self.pcount() == 1 {
                    self.vt.reset();
                    self.vt.add(tsec, ev.x, ev.y);
                    self.corner_fired = false;
                    out.push(Gesture::Down { x: ev.x, y: ev.y });
                    self.mode = Mode::Pending;
                } else {
                    // second finger
                    match self.mode {
                        Mode::Pending | Mode::Pan | Mode::LongPressed => {
                            if self.mode == Mode::Pan {
                                let p0 = self.p[0].unwrap();
                                out.push(Gesture::PanEnd { x: p0.x, y: p0.y, vx: 0.0, vy: 0.0 });
                            }
                            let a = self.p[0].unwrap();
                            let b = self.p[1].unwrap();
                            self.pinch_d0 = maxf(dist(a.x, a.y, b.x, b.y), 1.0);
                            self.pinch_last = 1.0;
                            self.pinch_c = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
                            self.two_start_y = (a.y + b.y) / 2.0;
                            self.mode = Mode::TwoUndecided;
                        }
                        _ => {
                            // edge / corner gesture in flight: ignore second finger
                        }
                    }
                }
            }
            Phase::Move => {
                let Some(i) = self.find(ev.id) else { return };
                if let Some(p) = self.p[i].as_mut() {
                    p.x = ev.x;
                    p.y = ev.y;
                }
                if i == 0 {
                    self.vt.add(tsec, ev.x, ev.y);
                }
                self.on_move(i, out);
            }
            Phase::Up | Phase::Cancel => {
                let Some(i) = self.find(ev.id) else { return };
                if let Some(p) = self.p[i].as_mut() {
                    p.x = ev.x;
                    p.y = ev.y;
                }
                if i == 0 {
                    self.vt.add(tsec, ev.x, ev.y);
                }
                self.on_up(i, ev, out, ev.phase == Phase::Cancel);
            }
        }
    }

    fn on_move(&mut self, i: usize, out: &mut Vec<Gesture>) {
        let slop = self.slop();
        match self.mode {
            Mode::Pending => {
                if i != 0 {
                    return;
                }
                let p = self.p[0].unwrap();
                let dx = p.x - p.sx;
                let dy = p.y - p.sy;
                let d = sqrtf(dx * dx + dy * dy);
                if d < slop {
                    return;
                }
                // corner diagonal?
                if let Some(c) = self.start_corner(p.sx, p.sy) {
                    let ax = absf(dx);
                    let ay = absf(dy);
                    let toward_x = match c {
                        Corner::TopLeft | Corner::BottomLeft => dx > 0.0,
                        _ => dx < 0.0,
                    };
                    let toward_y = match c {
                        Corner::TopLeft | Corner::TopRight => dy > 0.0,
                        _ => dy < 0.0,
                    };
                    if toward_x && toward_y && ax > 0.45 * ay && ay > 0.45 * ax {
                        self.mode = Mode::Corner(c);
                        return;
                    }
                }
                if let Some(e) = self.start_edge(p.sx, p.sy) {
                    let ok = match e {
                        Edge::Left => dx > 0.0 && absf(dx) > absf(dy) * 0.6,
                        Edge::Right => dx < 0.0 && absf(dx) > absf(dy) * 0.6,
                        Edge::Top => dy > 0.0 && absf(dy) > absf(dx) * 0.6,
                        Edge::Bottom => dy < 0.0 && absf(dy) > absf(dx) * 0.6,
                    };
                    if ok {
                        self.mode = Mode::Edge(e);
                        out.push(Gesture::EdgeBegin { edge: e });
                        let (vx, vy) = self.vt.velocity();
                        out.push(Gesture::EdgeMove { edge: e, dx, dy, x: p.x, y: p.y, vx, vy });
                        return;
                    }
                }
                self.mode = Mode::Pan;
                out.push(Gesture::PanBegin { x: p.sx, y: p.sy });
                let (vx, vy) = self.vt.velocity();
                out.push(Gesture::Pan { x: p.x, y: p.y, dx, dy, vx, vy });
            }
            Mode::Edge(e) => {
                if i != 0 {
                    return;
                }
                let p = self.p[0].unwrap();
                let (vx, vy) = self.vt.velocity();
                out.push(Gesture::EdgeMove { edge: e, dx: p.x - p.sx, dy: p.y - p.sy, x: p.x, y: p.y, vx, vy });
            }
            Mode::Corner(c) => {
                if i != 0 || self.corner_fired {
                    return;
                }
                let p = self.p[0].unwrap();
                let dx = p.x - p.sx;
                let dy = p.y - p.sy;
                if sqrtf(dx * dx + dy * dy) > 110.0 * self.dp {
                    self.corner_fired = true;
                    out.push(Gesture::CornerSwipe { corner: c });
                }
            }
            Mode::Pan => {
                if i != 0 {
                    return;
                }
                let p = self.p[0].unwrap();
                let (vx, vy) = self.vt.velocity();
                out.push(Gesture::Pan { x: p.x, y: p.y, dx: p.x - p.sx, dy: p.y - p.sy, vx, vy });
            }
            Mode::TwoUndecided | Mode::TwoSwipe | Mode::Pinch => {
                let (Some(a), Some(b)) = (self.p[0], self.p[1]) else { return };
                let d = maxf(dist(a.x, a.y, b.x, b.y), 1.0);
                let my = (a.y + b.y) / 2.0;
                let mx = (a.x + b.x) / 2.0;
                let ratio = d / self.pinch_d0;
                if self.mode == Mode::TwoUndecided {
                    let dy = my - self.two_start_y;
                    let dscale = absf(ratio - 1.0);
                    let da = (a.y - a.sy, b.y - b.sy);
                    let both_down = da.0 > 0.0 && da.1 > 0.0;
                    if both_down && dy > slop * 2.0 && dscale < 0.25 && absf(mx - self.pinch_c.0) < dy {
                        self.mode = Mode::TwoSwipe;
                        out.push(Gesture::TwoSwipeBegin);
                    } else if dscale > 0.12 {
                        self.mode = Mode::Pinch;
                    }
                }
                match self.mode {
                    Mode::TwoSwipe => out.push(Gesture::TwoSwipeMove { dy: my - self.two_start_y }),
                    Mode::Pinch => {
                        let ds = ratio / self.pinch_last;
                        self.pinch_last = ratio;
                        let pdx = mx - self.pinch_c.0;
                        let pdy = my - self.pinch_c.1;
                        self.pinch_c = (mx, my);
                        out.push(Gesture::Pinch { cx: mx, cy: my, scale: ratio, dscale: ds, pdx, pdy });
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn on_up(&mut self, i: usize, ev: &TouchEvent, out: &mut Vec<Gesture>, cancel: bool) {
        let (vx, vy) = self.vt.velocity();
        match self.mode {
            Mode::Pending => {
                if i == 0 {
                    let p = self.p[0].unwrap();
                    if !cancel {
                        let dtap = ev.t_ms.saturating_sub(self.last_tap_t);
                        if dtap < 320 && dist(p.x, p.y, self.last_tap_x, self.last_tap_y) < 40.0 * self.dp {
                            out.push(Gesture::DoubleTap { x: p.x, y: p.y });
                            self.last_tap_t = 0;
                        } else {
                            out.push(Gesture::Tap { x: p.x, y: p.y });
                            self.last_tap_t = ev.t_ms;
                            self.last_tap_x = p.x;
                            self.last_tap_y = p.y;
                        }
                    }
                    out.push(Gesture::Up);
                }
            }
            Mode::Edge(e) => {
                if i == 0 {
                    let p = self.p[0].unwrap();
                    out.push(Gesture::EdgeEnd { edge: e, dx: p.x - p.sx, dy: p.y - p.sy, vx, vy, cancelled: cancel });
                }
            }
            Mode::Corner(c) => {
                if i == 0 && !self.corner_fired && !cancel {
                    let p = self.p[0].unwrap();
                    let dx = p.x - p.sx;
                    let dy = p.y - p.sy;
                    if sqrtf(dx * dx + dy * dy) > 60.0 * self.dp {
                        out.push(Gesture::CornerSwipe { corner: c });
                    }
                }
            }
            Mode::Pan => {
                if i == 0 {
                    let p = self.p[0].unwrap();
                    out.push(Gesture::PanEnd { x: p.x, y: p.y, vx, vy });
                    out.push(Gesture::Up);
                }
            }
            Mode::LongPressed => {
                if i == 0 {
                    out.push(Gesture::Up);
                }
            }
            Mode::TwoSwipe => {
                let (a, b) = (self.p[0], self.p[1]);
                let mut my = self.two_start_y;
                if let (Some(a), Some(b)) = (a, b) {
                    my = (a.y + b.y) / 2.0;
                }
                out.push(Gesture::TwoSwipeEnd { dy: my - self.two_start_y, vy });
            }
            Mode::Pinch => out.push(Gesture::PinchEnd),
            _ => {}
        }
        self.p[i] = None;
        if self.pcount() == 0 {
            self.mode = Mode::Idle;
        } else if matches!(self.mode, Mode::TwoUndecided | Mode::TwoSwipe | Mode::Pinch) {
            // one finger of a two-finger gesture lifted: swallow the remainder
            self.mode = Mode::Ignored;
        }
        if self.mode == Mode::Ignored && self.pcount() == 0 {
            self.mode = Mode::Idle;
        }
    }
}

fn dist(ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let dx = ax - bx;
    let dy = ay - by;
    sqrtf(dx * dx + dy * dy)
}
