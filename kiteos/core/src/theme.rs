//! KiteOS design language, v3: KaiOS 4.0 aesthetics scaled up for big high-DPI screens.
//! (Originally "Soft Geometry"; the rules below still hold, the palette is now violet/teal.)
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
    /// Title bar gradient (top, bottom) and softkey bar background.
    pub title0: Argb,
    pub title1: Argb,
    pub bar: Argb,
}

impl Theme {
    /// KaiOS 4.0 inspired dark palette: ink-violet surfaces, vivid purple accent, teal secondary.
    pub fn dark() -> Theme {
        Theme {
            dark: true,
            bg0: rgb(0x0C, 0x0A, 0x1C),
            bg1: rgb(0x1A, 0x12, 0x40),
            surface: rgb(0x17, 0x14, 0x2E),
            raised: rgb(0x27, 0x22, 0x4C),
            text: rgb(0xF6, 0xF4, 0xFF),
            subtext: rgb(0xA9, 0xA4, 0xCF),
            accent: rgb(0x7B, 0x3F, 0xF0),
            accent2: rgb(0x2F, 0xD6, 0xC4),
            ok: rgb(0x2B, 0xD9, 0x6B),
            danger: rgb(0xFF, 0x4D, 0x5E),
            shadow: rgba(0, 0, 10, 150),
            on_accent: rgb(0xFF, 0xFF, 0xFF),
            title0: rgb(0x7A, 0x3C, 0xE6),
            title1: rgb(0x5B, 0x26, 0xBD),
            bar: rgb(0x10, 0x0D, 0x22),
        }
    }
    pub fn light() -> Theme {
        Theme {
            dark: false,
            bg0: rgb(0xF4, 0xF3, 0xF9),
            bg1: rgb(0xE6, 0xE2, 0xF5),
            surface: rgb(0xFF, 0xFF, 0xFF),
            raised: rgb(0xEF, 0xED, 0xF7),
            text: rgb(0x16, 0x14, 0x2A),
            subtext: rgb(0x6A, 0x67, 0x86),
            accent: rgb(0x6B, 0x2F, 0xE0),
            accent2: rgb(0x12, 0xB0, 0xA0),
            ok: rgb(0x1F, 0xA9, 0x5B),
            danger: rgb(0xE0, 0x36, 0x4A),
            shadow: rgba(40, 30, 90, 70),
            on_accent: rgb(0xFF, 0xFF, 0xFF),
            title0: rgb(0x7A, 0x3C, 0xE6),
            title1: rgb(0x5B, 0x26, 0xBD),
            bar: rgb(0xFF, 0xFF, 0xFF),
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
