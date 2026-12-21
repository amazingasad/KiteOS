//! "Soft Geometry" — the KiteOS design language.
//!
//! Why: KiteOS targets wide/square screens and one-handed edge gestures, so the UI is built from
//! large rounded forms with layered depth instead of hairlines and chrome. Rules:
//!   1. Everything is a card: radius 20-28 dp, never sharp corners.
//!   2. Depth through 3 layers (backdrop < surface < raised), expressed with soft shadows and a
//!      faint top-lit gradient, not borders.
//!   3. One warm accent (kite coral → amber) against a cool indigo base, so interactive things are
//!      the only warm things on screen.
//!   4. Motion = springs only; elements keep their velocity when the user interrupts them.
use crate::gfx::*;

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub dark: bool,
    pub bg0: Argb,
    pub bg1: Argb,
    pub surface: Argb,
    pub raised: Argb,
    pub text: Argb,
    pub subtext: Argb,
    pub accent: Argb,
    pub accent2: Argb,
    pub ok: Argb,
    pub danger: Argb,
    pub shadow: Argb,
    pub on_accent: Argb,
}

impl Theme {
    pub fn dark() -> Theme {
        Theme {
            dark: true,
            bg0: rgb(0x0E, 0x10, 0x24),
            bg1: rgb(0x1C, 0x1F, 0x42),
            surface: rgb(0x23, 0x27, 0x4B),
            raised: rgb(0x31, 0x36, 0x66),
            text: rgb(0xF3, 0xF4, 0xFF),
            subtext: rgb(0xA3, 0xA8, 0xD4),
            accent: rgb(0xFF, 0x7A, 0x59),
            accent2: rgb(0xFF, 0xB3, 0x47),
            ok: rgb(0x4A, 0xDE, 0x9A),
            danger: rgb(0xFF, 0x5C, 0x7A),
            shadow: rgba(0, 0, 8, 150),
            on_accent: rgb(0x2A, 0x10, 0x08),
        }
    }
    pub fn light() -> Theme {
        Theme {
            dark: false,
            bg0: rgb(0xEE, 0xF0, 0xFF),
            bg1: rgb(0xDD, 0xE1, 0xFA),
            surface: rgb(0xFF, 0xFF, 0xFF),
            raised: rgb(0xF4, 0xF5, 0xFF),
            text: rgb(0x16, 0x18, 0x36),
            subtext: rgb(0x5C, 0x61, 0x8F),
            accent: rgb(0xF2, 0x5C, 0x3A),
            accent2: rgb(0xFF, 0x9F, 0x2E),
            ok: rgb(0x1E, 0xA9, 0x6B),
            danger: rgb(0xE0, 0x3A, 0x5C),
            shadow: rgba(30, 36, 90, 70),
            on_accent: rgb(0xFF, 0xFF, 0xFF),
        }
    }
    pub fn background(&self, w: f32, h: f32) -> Paint {
        Paint::Linear { c0: self.bg1, c1: self.bg0, x0: 0.0, y0: 0.0, x1: w * 0.35, y1: h }
    }
    pub fn card_paint(&self, y: f32, h: f32) -> Paint {
        Paint::vertical(mix(self.surface, 0xFFFF_FFFF, if self.dark { 0.05 } else { 0.0 }), self.surface, y, y + h)
    }
    pub fn accent_paint(&self, x: f32, y: f32, w: f32, h: f32) -> Paint {
        Paint::Linear { c0: self.accent2, c1: self.accent, x0: x, y0: y, x1: x + w, y1: y + h }
    }
}
