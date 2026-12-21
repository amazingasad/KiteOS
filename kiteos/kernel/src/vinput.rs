//! Role: virtio-input driver — tablet (absolute touch) and keyboard events into the kernel input queue.
use crate::hal_hw::{self, W, H};
use crate::virtio::{Dev, Queue, DESC_WRITE, F_VERSION_1};
use crate::{mem, timer};
use kite_core::input::{InputEvent, Key, KeyEvent, Phase, TouchEvent};

pub struct VInput {
    dev: Dev,
    q: Queue,
    buf: usize,
    x: u32,
    y: u32,
    down: bool,
    btn_changed: bool,
    moved: bool,
}

const STRIDE: usize = 16;

impl VInput {
    pub fn new(dev: Dev) -> Option<VInput> {
        if let Err(e) = dev.begin(F_VERSION_1) {
            kprintln!("virtio-input: {}", e);
            return None;
        }
        let mut q = Queue::new(&dev, 0, 64)?;
        let buf = mem::alloc_dma(STRIDE * q.n as usize, 16) as usize;
        for i in 0..q.n {
            q.set_desc(i, buf + i as usize * STRIDE, 8, DESC_WRITE);
            q.push(i);
        }
        dev.finish();
        dev.notify(0);
        Some(VInput { dev, q, buf, x: 0, y: 0, down: false, btn_changed: false, moved: false })
    }

    pub fn poll(&mut self) {
        let mut any = false;
        while let Some((id, _)) = self.q.pop_used() {
            let p = (self.buf + id as usize * STRIDE) as *const u8;
            let (t, c, v) = unsafe {
                (
                    core::ptr::read_volatile(p as *const u16),
                    core::ptr::read_volatile(p.add(2) as *const u16),
                    core::ptr::read_volatile(p.add(4) as *const u32),
                )
            };
            self.handle(t, c, v);
            self.q.push(id);
            any = true;
        }
        if any {
            self.dev.notify(0);
        }
    }

    fn handle(&mut self, t: u16, c: u16, v: u32) {
        match t {
            3 => {
                // EV_ABS, range 0..32767
                if c == 0 {
                    self.x = v;
                    self.moved = true;
                } else if c == 1 {
                    self.y = v;
                    self.moved = true;
                }
            }
            1 => {
                if c == 0x110 || c == 0x14a {
                    self.down = v != 0;
                    self.btn_changed = true;
                } else if let Some(k) = keymap(c) {
                    if v != 0 {
                        hal_hw::push(InputEvent::Key(KeyEvent { key: k, pressed: true }));
                    } else {
                        hal_hw::push(InputEvent::Key(KeyEvent { key: k, pressed: false }));
                    }
                }
            }
            0 => self.sync(),
            _ => {}
        }
    }

    fn sync(&mut self) {
        let sx = self.x as f32 * W as f32 / 32768.0;
        let sy = self.y as f32 * H as f32 / 32768.0;
        let t = timer::now_ms();
        let phase = if self.btn_changed {
            Some(if self.down { Phase::Down } else { Phase::Up })
        } else if self.down && self.moved {
            Some(Phase::Move)
        } else {
            None
        };
        if let Some(phase) = phase {
            hal_hw::push(InputEvent::Touch(TouchEvent { id: 0, x: sx, y: sy, phase, t_ms: t }));
        }
        self.btn_changed = false;
        self.moved = false;
    }
}

fn keymap(code: u16) -> Option<Key> {
    const ROW1: &[u8] = b"qwertyuiop";
    const ROW2: &[u8] = b"asdfghjkl";
    const ROW3: &[u8] = b"zxcvbnm";
    Some(match code {
        1 => Key::Back,
        2..=10 => Key::Char((b'1' + (code - 2) as u8) as char),
        11 => Key::Char('0'),
        14 => Key::Backspace,
        15 => Key::Tab,
        16..=25 => Key::Char(ROW1[(code - 16) as usize] as char),
        28 => Key::Enter,
        30..=38 => Key::Char(ROW2[(code - 30) as usize] as char),
        44..=50 => Key::Char(ROW3[(code - 44) as usize] as char),
        57 => Key::Char(' '),
        102 => Key::Home,
        103 => Key::Up,
        105 => Key::Left,
        106 => Key::Right,
        108 => Key::Down,
        139 => Key::Menu,
        _ => return None,
    })
}
