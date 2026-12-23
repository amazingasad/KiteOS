//! Declarative UI engine. Apps return a tree of plain script objects:
//!   { type:'column', gap:12, padding:16, children:[ {type:'text', text:'Hi'}, ... ] }
//! `build` turns it into a `Node` tree, `layout` runs flexbox-lite, `paint` draws it with the
//! vector renderer, and hit-testing / scrolling / press feedback are handled here.
use crate::gfx::*;
use crate::icons::draw_icon;
use crate::image::ImageCache;
use crate::math::*;
use crate::script::Value;
use crate::theme::Theme;
use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Column,
    Row,
    Stack,
    Text,
    Button,
    Icon,
    Image,
    Spacer,
    Scroll,
    Input,
    Toggle,
    Slider,
    Progress,
    Canvas,
    Card,
    Web,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Size {
    Auto,
    Px(f32),
    Fill,
}

pub struct Node {
    pub kind: Kind,
    pub r: Rect,
    pub id: u32,
    pub w: Size,
    pub h: Size,
    pub flex: f32,
    pub pad: [f32; 4],
    pub gap: f32,
    pub align: u8,   // 0 start 1 center 2 end 3 stretch
    pub justify: u8, // 0 start 1 center 2 end 3 between
    pub bg: Option<Paint>,
    pub radius: f32,
    pub shadow: bool,
    pub opacity: f32,
    pub text: String,
    pub size: f32,
    pub color: Argb,
    pub bold: bool,
    pub text_align: u8,
    pub wrap: bool,
    pub icon: String,
    pub src: String,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub sval: String,
    pub placeholder: String,
    pub dir_h: bool,
    pub ops: Value,
    pub on_tap: Value,
    pub on_long: Value,
    pub on_change: Value,
    pub on_pan: Value,
    pub on_pinch: Value,
    pub on_submit: Value,
    pub on_down: Value,
    pub variant: u8, // button: 0 normal 1 primary 2 ghost
    pub disabled: bool,
    pub ch: Vec<Node>,
    pub content: f32,
    pub web: u32,
    pub lines: Vec<(String, f32)>,
    pub keyid: String,
}

fn hash(s: &str, seed: u32) -> u32 {
    let mut h = 0x811C_9DC5u32 ^ seed;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

impl Node {
    fn new(kind: Kind) -> Node {
        Node {
            kind,
            r: Rect::default(),
            id: 0,
            w: Size::Auto,
            h: Size::Auto,
            flex: 0.0,
            pad: [0.0; 4],
            gap: 0.0,
            align: 0,
            justify: 0,
            bg: None,
            radius: 0.0,
            shadow: false,
            opacity: 1.0,
            text: String::new(),
            size: 16.0,
            color: 0,
            bold: false,
            text_align: 0,
            wrap: true,
            icon: String::new(),
            src: String::new(),
            value: 0.0,
            min: 0.0,
            max: 1.0,
            sval: String::new(),
            placeholder: String::new(),
            dir_h: false,
            ops: Value::Undef,
            on_tap: Value::Undef,
            on_long: Value::Undef,
            on_change: Value::Undef,
            on_pan: Value::Undef,
            on_pinch: Value::Undef,
            on_submit: Value::Undef,
            on_down: Value::Undef,
            variant: 0,
            disabled: false,
            ch: Vec::new(),
            content: 0.0,
            web: 0,
            lines: Vec::new(),
            keyid: String::new(),
        }
    }
}

pub fn parse_color(v: &Value, th: &Theme, default: Argb) -> Argb {
    match v {
        Value::Str(s) => match &**s {
            "text" => th.text,
            "subtext" => th.subtext,
            "accent" => th.accent,
            "accent2" => th.accent2,
            "surface" => th.surface,
            "raised" => th.raised,
            "bg" => th.bg0,
            "ok" => th.ok,
            "danger" => th.danger,
            "on_accent" => th.on_accent,
            "white" => 0xFFFF_FFFF,
            "black" => 0xFF00_0000,
            "none" | "transparent" => 0,
            h => parse_hex(h).unwrap_or(default),
        },
        Value::Num(n) => {
            let n = *n as u32;
            if n > 0x00FF_FFFF {
                n
            } else {
                0xFF00_0000 | n
            }
        }
        _ => default,
    }
}

fn parse_size(v: &Value) -> Size {
    match v {
        Value::Num(n) => Size::Px(*n as f32),
        Value::Str(s) if &**s == "fill" => Size::Fill,
        _ => Size::Auto,
    }
}

fn parse_pad(v: &Value) -> [f32; 4] {
    match v {
        Value::Num(n) => [*n as f32; 4],
        Value::Arr(a) => {
            let a = a.borrow();
            let g = |i: usize| a.get(i).map(|x| x.as_f32()).unwrap_or(0.0);
            match a.len() {
                2 => [g(0), g(1), g(0), g(1)], // [vertical, horizontal]
                4 => [g(0), g(1), g(2), g(3)], // top right bottom left
                _ => [0.0; 4],
            }
        }
        _ => [0.0; 4],
    }
}

fn align_of(v: &Value, d: u8) -> u8 {
    match v {
        Value::Str(s) => match &**s {
            "start" | "left" | "top" => 0,
            "center" => 1,
            "end" | "right" | "bottom" => 2,
            "stretch" | "fill" => 3,
            "between" => 3,
            _ => d,
        },
        _ => d,
    }
}

pub fn build(v: &Value, th: &Theme, parent_id: u32, idx: usize, depth: u32) -> Option<Node> {
    if depth > 40 {
        return None;
    }
    let ty = match v {
        Value::Obj(_) => v.get_str("type").unwrap_or_else(|| "column".to_string()),
        Value::Str(s) => {
            let mut n = Node::new(Kind::Text);
            n.text = s.to_string();
            n.color = th.text;
            n.id = hash("t", parent_id.wrapping_add(idx as u32 * 7919));
            return Some(n);
        }
        Value::Num(x) => {
            let mut n = Node::new(Kind::Text);
            n.text = crate::script::num_to_string(*x);
            n.color = th.text;
            n.id = hash("t", parent_id.wrapping_add(idx as u32 * 7919));
            return Some(n);
        }
        _ => return None,
    };
    let kind = match ty.as_str() {
        "column" | "col" | "view" => Kind::Column,
        "row" => Kind::Row,
        "stack" => Kind::Stack,
        "text" | "label" => Kind::Text,
        "button" => Kind::Button,
        "icon" => Kind::Icon,
        "image" => Kind::Image,
        "spacer" => Kind::Spacer,
        "scroll" | "list" => Kind::Scroll,
        "input" | "textfield" => Kind::Input,
        "toggle" | "switch" => Kind::Toggle,
        "slider" => Kind::Slider,
        "progress" => Kind::Progress,
        "canvas" => Kind::Canvas,
        "card" => Kind::Card,
        "web" | "webview" => Kind::Web,
        _ => Kind::Column,
    };
    let mut n = Node::new(kind);
    let key = v.get_str("id").unwrap_or_default();
    n.keyid = key.clone();
    n.id = if key.is_empty() { hash("n", parent_id.wrapping_mul(31).wrapping_add(idx as u32 + 1)) } else { hash(&key, 0xABCD) };
    n.w = parse_size(&v.get("w"));
    n.h = parse_size(&v.get("h"));
    n.flex = v.get_f32("flex", 0.0);
    if n.flex > 0.0 && matches!(kind, Kind::Spacer) {}
    n.pad = parse_pad(&v.get("padding"));
    n.gap = v.get_f32("gap", 0.0);
    n.align = align_of(&v.get("align"), if matches!(kind, Kind::Column | Kind::Card | Kind::Scroll) { 3 } else { 1 });
    n.justify = align_of(&v.get("justify"), 0);
    if let Value::Str(s) = v.get("justify") {
        if &*s == "between" {
            n.justify = 3;
        }
    }
    let bgv = v.get("bg");
    if !matches!(bgv, Value::Undef) {
        let c = parse_color(&bgv, th, 0);
        n.bg = if c >> 24 == 0 { None } else { Some(Paint::Solid(c)) };
    }
    if let Value::Arr(g) = v.get("gradient") {
        let g = g.borrow();
        if g.len() >= 2 {
            n.bg = Some(Paint::Linear { c0: parse_color(&g[0], th, 0), c1: parse_color(&g[1], th, 0), x0: 0.0, y0: 0.0, x1: 0.0, y1: 1.0 });
        }
    }
    n.radius = v.get_f32("radius", 0.0);
    n.shadow = v.get_bool("shadow", false);
    n.opacity = v.get_f32("opacity", 1.0);
    n.disabled = v.get_bool("disabled", false);
    n.on_tap = v.get("onTap");
    n.on_long = v.get("onLongPress");
    n.on_change = v.get("onChange");
    n.on_pan = v.get("onPan");
    n.on_pinch = v.get("onPinch");
    n.on_submit = v.get("onSubmit");
    n.on_down = v.get("onDown");
    n.color = parse_color(&v.get("color"), th, th.text);
    n.size = v.get_f32("size", 16.0);
    n.bold = v.get_bool("bold", false);
    n.wrap = v.get_bool("wrap", true);
    n.text_align = align_of(&v.get("textAlign"), 0);
    if let Some(t) = v.get_str("text") {
        n.text = t;
    }
    if let Some(t) = v.get_str("name") {
        n.icon = t;
    }
    if let Some(t) = v.get_str("icon") {
        n.icon = t;
    }
    if let Some(t) = v.get_str("src") {
        n.src = t;
    }
    n.value = v.get_f32("value", 0.0);
    n.min = v.get_f32("min", 0.0);
    n.max = v.get_f32("max", 1.0);
    if kind == Kind::Input {
        n.sval = v.get_str("value").unwrap_or_default();
        n.placeholder = v.get_str("placeholder").unwrap_or_default();
    }
    if kind == Kind::Toggle {
        n.value = if v.get_bool("value", false) { 1.0 } else { 0.0 };
    }
    n.dir_h = matches!(v.get("dir"), Value::Str(ref s) if &**s == "h");
    n.ops = v.get("ops");
    n.web = v.get_f32("page", 0.0) as u32;
    n.variant = match v.get_str("variant").as_deref() {
        Some("primary") => 1,
        Some("ghost") => 2,
        _ => 0,
    };
    match kind {
        Kind::Button => {
            if n.pad == [0.0; 4] {
                n.pad = [10.0, 18.0, 10.0, 18.0];
            }
            if n.radius == 0.0 {
                n.radius = 18.0;
            }
        }
        Kind::Card => {
            if n.bg.is_none() {
                n.bg = Some(th.card_paint(0.0, 100.0));
            }
            if n.radius == 0.0 {
                n.radius = 24.0;
            }
            if !matches!(v.get("shadow"), Value::Bool(false)) {
                n.shadow = true;
            }
            if n.pad == [0.0; 4] {
                n.pad = [16.0; 4];
            }
        }
        Kind::Input => {
            if n.pad == [0.0; 4] {
                n.pad = [12.0, 16.0, 12.0, 16.0];
            }
            n.radius = if n.radius == 0.0 { 16.0 } else { n.radius };
            if n.bg.is_none() {
                n.bg = Some(Paint::Solid(th.raised));
            }
        }
        _ => {}
    }
    if let Value::Arr(ch) = v.get("children") {
        for (i, c) in ch.borrow().iter().enumerate() {
            if let Some(cn) = build(c, th, n.id, i, depth + 1) {
                n.ch.push(cn);
            }
        }
    }
    Some(n)
}

// ------------------------------------------------------------------ text metrics
pub fn text_w(s: &str, size: f32) -> f32 {
    Surface::text_width(s, size)
}

fn wrap_lines(s: &str, size: f32, max_w: f32) -> Vec<(String, f32)> {
    let cw = size * 0.75;
    let max_chars = if max_w <= cw { 1 } else { (max_w / cw) as usize };
    let mut out = Vec::new();
    for para in s.split('\n') {
        let mut line = String::new();
        let mut len = 0usize;
        for word in para.split(' ') {
            let wl = word.chars().count();
            if len > 0 && len + 1 + wl > max_chars {
                let w = len as f32 * cw;
                out.push((core::mem::take(&mut line), w));
                len = 0;
            }
            if wl > max_chars {
                // hard-break long words
                let mut cur = String::new();
                let mut cl = 0;
                for ch in word.chars() {
                    if cl == max_chars {
                        if len > 0 {
                            line.push(' ');
                        }
                        line.push_str(&cur);
                        out.push((core::mem::take(&mut line), (len + cl + if len > 0 { 1 } else { 0 }) as f32 * cw));
                        len = 0;
                        cur.clear();
                        cl = 0;
                    }
                    cur.push(ch);
                    cl += 1;
                }
                line.push_str(&cur);
                len = cl;
                continue;
            }
            if len > 0 {
                line.push(' ');
                len += 1;
            }
            line.push_str(word);
            len += wl;
        }
        out.push((line, len as f32 * cw));
    }
    out
}

// ------------------------------------------------------------------ layout
fn intrinsic(n: &mut Node, max_w: f32, imgs: &mut ImageCache) -> (f32, f32) {
    let pw = n.pad[1] + n.pad[3];
    let ph = n.pad[0] + n.pad[2];
    let inner_w = match n.w {
        Size::Px(p) => p - pw,
        _ => max_w - pw,
    };
    let (mut w, mut h) = match n.kind {
        Kind::Text => {
            if n.wrap {
                n.lines = wrap_lines(&n.text, n.size, inner_w.max(n.size));
            } else {
                n.lines = alloc::vec![(n.text.clone(), text_w(&n.text, n.size))];
            }
            let mw = n.lines.iter().fold(0.0f32, |a, l| maxf(a, l.1));
            (mw, n.lines.len() as f32 * n.size * 1.3)
        }
        Kind::Button => {
            let tw = text_w(&n.text, n.size);
            let iw = if n.icon.is_empty() { 0.0 } else { n.size * 1.3 + if n.text.is_empty() { 0.0 } else { 8.0 } };
            (tw + iw, n.size * 1.3)
        }
        Kind::Icon => (n.size, n.size),
        Kind::Image => {
            if let Some(s) = imgs.get(&n.src) {
                let (iw, ih) = (s.w as f32, s.h as f32);
                match (n.w, n.h) {
                    (Size::Px(w), Size::Auto) => (w - pw, (w - pw) * ih / iw),
                    (Size::Auto, Size::Px(h)) => ((h - ph) * iw / ih, h - ph),
                    _ => (minf(iw, inner_w), minf(iw, inner_w) * ih / iw),
                }
            } else {
                (n.size, n.size)
            }
        }
        Kind::Spacer => (0.0, 0.0),
        Kind::Input => (inner_w, n.size * 1.3),
        Kind::Toggle => (52.0, 30.0),
        Kind::Slider => (inner_w, 28.0),
        Kind::Progress => (inner_w, 8.0),
        Kind::Canvas | Kind::Web => (inner_w, 200.0),
        Kind::Column | Kind::Card | Kind::Scroll | Kind::Stack | Kind::Row => {
            let horizontal = n.kind == Kind::Row || (n.kind == Kind::Scroll && n.dir_h);
            let gap = n.gap;
            let cnt = n.ch.len();
            let mut main = 0.0f32;
            let mut cross = 0.0f32;
            if n.kind == Kind::Stack {
                for c in n.ch.iter_mut() {
                    let (cw, chh) = child_size(c, inner_w, imgs);
                    main = maxf(main, cw);
                    cross = maxf(cross, chh);
                }
                (main, cross)
            } else {
                for c in n.ch.iter_mut() {
                    let (cw, chh) = child_size(c, if horizontal { f32::MAX / 4.0 } else { inner_w }, imgs);
                    if horizontal {
                        main += cw;
                        cross = maxf(cross, chh);
                    } else {
                        main += chh;
                        cross = maxf(cross, cw);
                    }
                }
                if cnt > 1 {
                    main += gap * (cnt - 1) as f32;
                }
                if horizontal {
                    (main, cross)
                } else {
                    (cross, main)
                }
            }
        }
    };
    w += pw;
    h += ph;
    if n.kind == Kind::Button {
        w += 0.0;
    }
    (w, h)
}

fn child_size(c: &mut Node, max_w: f32, imgs: &mut ImageCache) -> (f32, f32) {
    let (iw, ih) = intrinsic(c, max_w, imgs);
    let w = match c.w {
        Size::Px(p) => p,
        Size::Fill => max_w.min(iw.max(if max_w > 100000.0 { iw } else { max_w })),
        Size::Auto => iw,
    };
    let h = match c.h {
        Size::Px(p) => p,
        _ => ih,
    };
    (w, h)
}

/// Lay out `n` into rect (x,y,w,h).
pub fn layout(n: &mut Node, x: f32, y: f32, w: f32, h: f32, imgs: &mut ImageCache) {
    n.r = Rect { x, y, w, h };
    let ix = x + n.pad[3];
    let iy = y + n.pad[0];
    let iw = maxf(0.0, w - n.pad[1] - n.pad[3]);
    let ih = maxf(0.0, h - n.pad[0] - n.pad[2]);
    match n.kind {
        Kind::Text => {
            // re-wrap to final width
            if n.wrap {
                n.lines = wrap_lines(&n.text, n.size, iw.max(n.size));
            }
        }
        Kind::Column | Kind::Row | Kind::Card | Kind::Scroll => {
            let horizontal = n.kind == Kind::Row || (n.kind == Kind::Scroll && n.dir_h);
            let scroll = n.kind == Kind::Scroll;
            let gap = n.gap;
            let cnt = n.ch.len();
            let main_avail = if horizontal { iw } else { ih };
            let cross_avail = if horizontal { ih } else { iw };
            // pass 1: intrinsic sizes
            let mut sizes: Vec<(f32, f32)> = Vec::with_capacity(cnt);
            for c in n.ch.iter_mut() {
                sizes.push(child_size(c, if horizontal { 1.0e6 } else { iw }, imgs));
            }
            let mut fixed = 0.0f32;
            let mut flex_sum = 0.0f32;
            for (i, c) in n.ch.iter().enumerate() {
                let m = if horizontal { sizes[i].0 } else { sizes[i].1 };
                let fill = if horizontal { c.w == Size::Fill } else { c.h == Size::Fill };
                if c.flex > 0.0 || fill {
                    flex_sum += if c.flex > 0.0 { c.flex } else { 1.0 };
                } else {
                    fixed += m;
                }
            }
            if cnt > 1 {
                fixed += gap * (cnt - 1) as f32;
            }
            let remaining = if scroll { 0.0 } else { maxf(0.0, main_avail - fixed) };
            let mut used = fixed;
            let mut mains: Vec<f32> = Vec::with_capacity(cnt);
            for (i, c) in n.ch.iter().enumerate() {
                let fill = if horizontal { c.w == Size::Fill } else { c.h == Size::Fill };
                if (c.flex > 0.0 || fill) && !scroll {
                    let f = if c.flex > 0.0 { c.flex } else { 1.0 };
                    mains.push(remaining * f / flex_sum);
                } else {
                    mains.push(if horizontal { sizes[i].0 } else { sizes[i].1 });
                }
            }
            if scroll {
                used = mains.iter().sum::<f32>() + if cnt > 1 { gap * (cnt - 1) as f32 } else { 0.0 };
            }
            // justification
            let free = maxf(0.0, main_avail - used);
            let (mut pos, extra_gap) = if scroll {
                (0.0, 0.0)
            } else {
                match n.justify {
                    1 => (free / 2.0, 0.0),
                    2 => (free, 0.0),
                    3 if cnt > 1 => (0.0, free / (cnt - 1) as f32),
                    _ => (0.0, 0.0),
                }
            };
            let mut total = 0.0f32;
            for i in 0..cnt {
                let m = mains[i];
                let cs = if horizontal { sizes[i].1 } else { sizes[i].0 };
                let c = &mut n.ch[i];
                let cross_fill = if horizontal { c.h == Size::Fill } else { c.w == Size::Fill };
                let cross = if n.align == 3 && matches!(if horizontal { c.h } else { c.w }, Size::Auto) || cross_fill { cross_avail } else { minf(cs, cross_avail.max(cs)) };
                let cross = if scroll && !horizontal { iw } else { cross };
                let coff = match n.align {
                    1 => (cross_avail - cross) / 2.0,
                    2 => cross_avail - cross,
                    _ => 0.0,
                };
                let (cx, cy, cw, chh) = if horizontal { (ix + pos, iy + coff, m, cross) } else { (ix + coff, iy + pos, cross, m) };
                layout(c, cx, cy, cw, chh, imgs);
                pos += m + gap + extra_gap;
                total = pos - gap - extra_gap;
            }
            n.content = total + if horizontal { n.pad[1] + n.pad[3] } else { n.pad[0] + n.pad[2] };
        }
        Kind::Stack => {
            for c in n.ch.iter_mut() {
                let (cw, chh) = child_size(c, iw, imgs);
                let cw = if c.w == Size::Fill || c.w == Size::Auto && false { iw } else { cw };
                let chh = if c.h == Size::Fill { ih } else { chh };
                let ox = match c.align { 1 => (iw - cw) / 2.0, 2 => iw - cw, _ => 0.0 };
                layout(c, ix + ox, iy, cw, chh, imgs);
            }
        }
        _ => {}
    }
}

// ------------------------------------------------------------------ interaction state
#[derive(Clone, Copy)]
pub struct Scroll {
    pub pos: f32,
    pub vel: f32,
    pub dragging: bool,
    pub max: f32,
}

#[derive(Default)]
pub struct UiState {
    pub scroll: BTreeMap<u32, Scroll>,
    pub pressed: Option<u32>,
    pub press_amt: f32,
    pub focus: Option<u32>,
    pub slider_drag: Option<u32>,
    pub pan_target: Option<u32>,
    pub toggle_anim: BTreeMap<u32, f32>,
    pub caret_t: f32,
    /// D-pad focus (node id) and whether the focus ring is shown.
    pub dfocus: Option<u32>,
    pub dpad: bool,
}

impl UiState {
    pub fn update(&mut self, dt: f32) {
        self.caret_t += dt;
        for (_, s) in self.scroll.iter_mut() {
            if s.dragging {
                continue;
            }
            // overscroll spring-back, otherwise friction fling
            if s.pos < 0.0 || s.pos > s.max {
                let target = if s.pos < 0.0 { 0.0 } else { s.max };
                let a = -260.0 * (s.pos - target) - 30.0 * s.vel;
                s.vel += a * dt;
                s.pos += s.vel * dt;
                if absf(s.pos - target) < 0.1 && absf(s.vel) < 1.0 {
                    s.pos = target;
                    s.vel = 0.0;
                }
            } else if absf(s.vel) > 4.0 {
                s.pos += s.vel * dt;
                s.vel *= 1.0 / (1.0 + 3.2 * dt);
            } else {
                s.vel = 0.0;
            }
        }
        let ids: Vec<u32> = self.toggle_anim.keys().cloned().collect();
        for id in ids {
            let _ = id;
        }
        let target = if self.pressed.is_some() { 1.0 } else { 0.0 };
        self.press_amt += (target - self.press_amt) * minf(1.0, dt * 18.0);
    }
    pub fn animating(&self) -> bool {
        self.pressed.is_some() || self.press_amt > 0.01 || self.scroll.values().any(|s| s.dragging || absf(s.vel) > 1.0 || s.pos < 0.0 || s.pos > s.max)
    }
}

pub fn scroll_pos(st: &mut UiState, n: &Node) -> f32 {
    let horizontal = n.dir_h;
    let view = if horizontal { n.r.w } else { n.r.h };
    let max = maxf(0.0, n.content - view);
    let e = st.scroll.entry(n.id).or_insert(Scroll { pos: 0.0, vel: 0.0, dragging: false, max });
    e.max = max;
    e.pos
}

// ------------------------------------------------------------------ paint
pub struct PaintCtx<'a> {
    pub g: &'a mut Surface,
    pub th: &'a Theme,
    pub imgs: &'a mut ImageCache,
    pub st: &'a mut UiState,
    pub web_paint: Option<&'a mut dyn FnMut(&mut Surface, u32, Rect, f32)>,
    pub t: f32,
}

pub fn paint(n: &Node, ctx: &mut PaintCtx, ox: f32, oy: f32, alpha: f32) {
    let a = alpha * n.opacity;
    if a <= 0.01 {
        return;
    }
    let r = Rect { x: n.r.x + ox, y: n.r.y + oy, w: n.r.w, h: n.r.h };
    let th = *ctx.th;
    let pressed = ctx.st.pressed == Some(n.id);
    let press_k = if pressed { ctx.st.press_amt } else { 0.0 };
    // press feedback: gentle scale-down of interactive nodes
    let (r, scale) = if press_k > 0.0 && matches!(n.kind, Kind::Button | Kind::Card | Kind::Row | Kind::Column) && !n.on_tap.is_callable() == false {
        let s = 1.0 - 0.035 * press_k;
        (Rect { x: r.x + r.w * (1.0 - s) / 2.0, y: r.y + r.h * (1.0 - s) / 2.0, w: r.w * s, h: r.h * s }, s)
    } else {
        (r, 1.0)
    };
    let _ = scale;
    if n.shadow {
        ctx.g.shadow(r.x, r.y + 6.0, r.w, r.h, n.radius, 18.0, mul_alpha(th.shadow, a));
    }
    match n.kind {
        Kind::Button => {
            let (bgp, fg): (Paint, Argb) = match n.variant {
                1 => (th.accent_paint(r.x, r.y, r.w, r.h), th.on_accent),
                2 => (Paint::Solid(mix(th.surface, th.text, 0.0) & 0x00FF_FFFF), th.accent),
                _ => (Paint::Solid(th.raised), th.text),
            };
            let bgp = if let Some(b) = n.bg { b } else { bgp };
            let fg = if n.color != th.text { n.color } else { fg };
            let bgp = match bgp {
                Paint::Solid(c) if c >> 24 > 0 => Paint::Solid(mix(mul_alpha(c, a), 0xFFFF_FFFF, press_k * 0.12)),
                p => p,
            };
            let rad = minf(n.radius, minf(r.w, r.h) / 2.0);
            if n.disabled {
                ctx.g.rrect(r.x, r.y, r.w, r.h, rad, mul_alpha(th.raised, 0.5 * a));
            } else {
                ctx.g.rrect(r.x, r.y, r.w, r.h, rad, bgp);
            }
            let fg = if n.disabled { mul_alpha(th.subtext, a) } else { mul_alpha(fg, a) };
            let tw = text_w(&n.text, n.size);
            let iw = if n.icon.is_empty() { 0.0 } else { n.size * 1.3 + if n.text.is_empty() { 0.0 } else { 8.0 } };
            let total = tw + iw;
            let mut cx = r.x + (r.w - total) / 2.0;
            let cy = r.y + r.h / 2.0;
            if !n.icon.is_empty() {
                draw_icon(ctx.g, &n.icon, cx + n.size * 0.65, cy, n.size * 1.3, fg);
                cx += iw;
            }
            if !n.text.is_empty() {
                ctx.g.text(&n.text, cx, cy - n.size / 2.0, n.size, fg);
            }
        }
        Kind::Text => {
            let col = mul_alpha(n.color, a);
            let lh = n.size * 1.3;
            for (i, (line, lw)) in n.lines.iter().enumerate() {
                let x = match n.text_align {
                    1 => r.x + n.pad[3] + (r.w - n.pad[1] - n.pad[3] - lw) / 2.0,
                    2 => r.x + r.w - n.pad[1] - lw,
                    _ => r.x + n.pad[3],
                };
                let y = r.y + n.pad[0] + i as f32 * lh + (lh - n.size) / 2.0;
                ctx.g.text(line, x, y, n.size, col);
                if n.bold {
                    ctx.g.text(line, x + n.size / 14.0, y, n.size, col);
                }
            }
        }
        Kind::Icon => draw_icon(ctx.g, &n.icon, r.x + r.w / 2.0, r.y + r.h / 2.0, n.size, mul_alpha(n.color, a)),
        Kind::Image => {
            if let Some(img) = ctx.imgs.get(&n.src) {
                let (iw, ih) = (img.w as f32, img.h as f32);
                let k = minf((r.w - n.pad[1] - n.pad[3]) / iw, (r.h - n.pad[0] - n.pad[2]) / ih);
                let (dw, dh) = (iw * k, ih * k);
                ctx.g.blit_scaled(img, r.x + (r.w - dw) / 2.0, r.y + (r.h - dh) / 2.0, dw, dh, n.radius, a);
            } else {
                ctx.g.rrect(r.x, r.y, r.w, r.h, n.radius, mul_alpha(th.raised, a));
            }
        }
        Kind::Progress => {
            ctx.g.rrect(r.x, r.y, r.w, r.h, r.h / 2.0, mul_alpha(th.raised, a));
            let f = clampf((n.value - n.min) / maxf(n.max - n.min, 0.0001), 0.0, 1.0);
            if f > 0.0 {
                ctx.g.rrect(r.x, r.y, maxf(r.h, r.w * f), r.h, r.h / 2.0, th.accent_paint(r.x, r.y, r.w, r.h));
            }
        }
        Kind::Toggle => {
            let on = n.value > 0.5;
            let k = ctx.st.toggle_anim.entry(n.id).or_insert(if on { 1.0 } else { 0.0 });
            *k += ((if on { 1.0 } else { 0.0 }) - *k) * 0.35;
            let k = *k;
            let track = mix(th.raised, th.accent, k);
            ctx.g.rrect(r.x, r.y, r.w, r.h, r.h / 2.0, mul_alpha(track, a));
            let kx = r.x + 3.0 + (r.w - r.h) * k;
            ctx.g.circle(kx + (r.h - 6.0) / 2.0, r.y + r.h / 2.0, (r.h - 6.0) / 2.0, mul_alpha(0xFFFF_FFFF, a));
        }
        Kind::Slider => {
            let cy = r.y + r.h / 2.0;
            ctx.g.rrect(r.x, cy - 3.0, r.w, 6.0, 3.0, mul_alpha(th.raised, a));
            let f = clampf((n.value - n.min) / maxf(n.max - n.min, 0.0001), 0.0, 1.0);
            ctx.g.rrect(r.x, cy - 3.0, maxf(6.0, r.w * f), 6.0, 3.0, mul_alpha(th.accent, a));
            ctx.g.shadow(r.x + r.w * f - 11.0, cy - 11.0, 22.0, 22.0, 11.0, 6.0, mul_alpha(th.shadow, a));
            ctx.g.circle(r.x + r.w * f, cy, 11.0, mul_alpha(0xFFFF_FFFF, a));
        }
        Kind::Input => {
            if let Some(b) = n.bg {
                ctx.g.rrect(r.x, r.y, r.w, r.h, n.radius, b);
            }
            let focused = ctx.st.focus == Some(n.id);
            if focused {
                ctx.g.rrect_stroke(r.x, r.y, r.w, r.h, n.radius, 2.0, th.accent);
            }
            let ty = r.y + (r.h - n.size) / 2.0;
            let tx = r.x + n.pad[3];
            let max_chars = ((r.w - n.pad[1] - n.pad[3]) / (n.size * 0.75)) as usize;
            if n.sval.is_empty() && !focused {
                ctx.g.text(&n.placeholder, tx, ty, n.size, mul_alpha(th.subtext, a));
            } else {
                let cs: Vec<char> = n.sval.chars().collect();
                let start = cs.len().saturating_sub(max_chars.saturating_sub(1));
                let shown: String = cs[start..].iter().collect();
                let w = ctx.g.text(&shown, tx, ty, n.size, mul_alpha(n.color, a));
                if focused && ((ctx.st.caret_t * 2.0) as i32) % 2 == 0 {
                    ctx.g.rrect(tx + w + 1.0, ty - 1.0, 2.0, n.size + 2.0, 1.0, th.accent);
                }
            }
        }
        Kind::Canvas => {
            let old = ctx.g.set_clip(r.x, r.y, r.w, r.h);
            if let Some(b) = n.bg {
                ctx.g.rrect(r.x, r.y, r.w, r.h, n.radius, b);
            }
            run_ops(ctx, &n.ops, r.x, r.y, a);
            ctx.g.restore_clip(old);
        }
        Kind::Web => {
            if let Some(wp) = ctx.web_paint.as_mut() {
                let old = ctx.g.set_clip(r.x, r.y, r.w, r.h);
                wp(ctx.g, n.web, r, a);
                ctx.g.restore_clip(old);
            }
        }
        Kind::Spacer => {}
        _ => {
            if let Some(b) = n.bg {
                let b = match b {
                    Paint::Linear { c0, c1, x0, x1, .. } => Paint::Linear { c0, c1, x0: x0 * r.w + r.x, x1: x1 * r.w + r.x, y0: r.y, y1: r.y + r.h },
                    Paint::Solid(c) => Paint::Solid(mul_alpha(c, a)),
                };
                let b = if let Paint::Solid(_) = b { b } else { b };
                // card gradients computed against actual rect
                let b = if n.kind == Kind::Card { th.card_paint(r.y, r.h) } else { b };
                ctx.g.rrect(r.x, r.y, r.w, r.h, n.radius, b);
            }
        }
    }
    // children
    if !n.ch.is_empty() {
        if n.kind == Kind::Scroll {
            let off = scroll_pos(ctx.st, n);
            let old = ctx.g.set_clip(r.x, r.y, r.w, r.h);
            let (dx, dy) = if n.dir_h { (-off, 0.0) } else { (0.0, -off) };
            for c in &n.ch {
                // cull
                let cr = Rect { x: c.r.x + ox + dx, y: c.r.y + oy + dy, w: c.r.w, h: c.r.h };
                if cr.y + cr.h < r.y - 2.0 || cr.y > r.y + r.h + 2.0 || cr.x + cr.w < r.x - 2.0 || cr.x > r.x + r.w + 2.0 {
                    continue;
                }
                paint(c, ctx, ox + dx, oy + dy, a);
            }
            ctx.g.restore_clip(old);
            // scroll indicator
            let view = if n.dir_h { r.w } else { r.h };
            if n.content > view + 1.0 && !n.dir_h {
                let kk = view / n.content;
                let th_h = maxf(24.0, view * kk);
                let ty = r.y + (r.h - th_h) * clampf(off / (n.content - view), 0.0, 1.0);
                let active = ctx.st.scroll.get(&n.id).map(|s| s.dragging || absf(s.vel) > 20.0).unwrap_or(false);
                ctx.g.rrect(r.x + r.w - 6.0, ty, 3.0, th_h, 1.5, mul_alpha(th.subtext, if active { 0.6 } else { 0.18 } * a));
            }
        } else {
            for c in &n.ch {
                paint(c, ctx, ox, oy, a);
            }
        }
    }
}

fn run_ops(ctx: &mut PaintCtx, ops: &Value, ox: f32, oy: f32, a: f32) {
    let th = *ctx.th;
    let Value::Arr(list) = ops else { return };
    let list = list.borrow();
    let mut clips: Vec<IRect> = Vec::new();
    for op in list.iter() {
        let Value::Arr(o) = op else { continue };
        let o = o.borrow();
        let name = match o.first() {
            Some(Value::Str(s)) => s.clone(),
            _ => continue,
        };
        let f = |i: usize| o.get(i).map(|v| v.as_f32()).unwrap_or(0.0);
        let c = |i: usize, d: Argb| mul_alpha(o.get(i).map(|v| parse_color(v, &th, d)).unwrap_or(d), a);
        match &*name {
            "rect" => {
                let r = f(5);
                ctx.g.rrect(ox + f(1), oy + f(2), f(3), f(4), r, Paint::Solid(c(6, th.text)));
            }
            "rect_g" => {
                ctx.g.rrect(ox + f(1), oy + f(2), f(3), f(4), f(5), Paint::vertical(c(6, th.text), c(7, th.text), oy + f(2), oy + f(2) + f(4)));
            }
            "stroke" => ctx.g.rrect_stroke(ox + f(1), oy + f(2), f(3), f(4), f(5), f(6), c(7, th.text)),
            "circle" => ctx.g.circle(ox + f(1), oy + f(2), f(3), c(4, th.text)),
            "ring" => {
                let r = f(3);
                ctx.g.rrect_stroke(ox + f(1) - r, oy + f(2) - r, r * 2.0, r * 2.0, r, f(4), c(5, th.text));
            }
            "line" => ctx.g.line(ox + f(1), oy + f(2), ox + f(3), oy + f(4), f(5), c(6, th.text)),
            "text" => {
                let s = o.get(1).map(|v| v.to_str()).unwrap_or_default();
                let size = f(4);
                let (mut x, y) = (ox + f(2), oy + f(3));
                // optional alignment arg 7: "center" about x, "right" ending at x
                if let Some(Value::Str(al)) = o.get(6) {
                    let w = text_w(&s, size);
                    if &**al == "center" {
                        x -= w / 2.0;
                    } else if &**al == "right" {
                        x -= w;
                    }
                }
                ctx.g.text(&s, x, y, size, c(5, th.text));
            }
            "icon" => {
                let nm = o.get(1).map(|v| v.to_str()).unwrap_or_default();
                draw_icon(ctx.g, &nm, ox + f(2), oy + f(3), f(4), c(5, th.text));
            }
            "image" => {
                let src = o.get(1).map(|v| v.to_str()).unwrap_or_default();
                if let Some(img) = ctx.imgs.get(&src) {
                    ctx.g.blit_scaled(img, ox + f(2), oy + f(3), f(4), f(5), f(6), a);
                }
            }
            "poly" => {
                if let Some(Value::Arr(p)) = o.get(1) {
                    let p = p.borrow();
                    let pts: Vec<(f32, f32)> = p.chunks(2).filter(|ch| ch.len() == 2).map(|ch| (ox + ch[0].as_f32(), oy + ch[1].as_f32())).collect();
                    ctx.g.polygon(&pts, c(2, th.text));
                }
            }
            "shadow" => ctx.g.shadow(ox + f(1), oy + f(2), f(3), f(4), f(5), f(6), mul_alpha(th.shadow, a)),
            "clip" => {
                let old = ctx.g.set_clip(ox + f(1), oy + f(2), f(3), f(4));
                clips.push(old);
            }
            "unclip" => {
                if let Some(old) = clips.pop() {
                    ctx.g.restore_clip(old);
                }
            }
            _ => {}
        }
    }
    while let Some(old) = clips.pop() {
        ctx.g.restore_clip(old);
    }
}

// ------------------------------------------------------------------ hit testing
/// Deepest node containing the point (taking scroll offsets into account) that satisfies `pred`.
pub fn hit<'a>(n: &'a Node, st: &UiState, x: f32, y: f32, pred: &dyn Fn(&Node) -> bool) -> Option<&'a Node> {
    if !n.r.contains(x, y) {
        return None;
    }
    let (dx, dy) = if n.kind == Kind::Scroll {
        let p = st.scroll.get(&n.id).map(|s| s.pos).unwrap_or(0.0);
        if n.dir_h {
            (p, 0.0)
        } else {
            (0.0, p)
        }
    } else {
        (0.0, 0.0)
    };
    for c in n.ch.iter().rev() {
        if let Some(h) = hit(c, st, x + dx, y + dy, pred) {
            return Some(h);
        }
    }
    if pred(n) {
        Some(n)
    } else {
        None
    }
}

/// Collect the ancestor chain (root..target) for the node with `id`; used to find the enclosing scroller.
pub fn path_to<'a>(n: &'a Node, id: u32, out: &mut Vec<&'a Node>) -> bool {
    out.push(n);
    if n.id == id {
        return true;
    }
    for c in &n.ch {
        if path_to(c, id, out) {
            return true;
        }
    }
    out.pop();
    false
}

pub fn find<'a>(n: &'a Node, id: u32) -> Option<&'a Node> {
    if n.id == id {
        return Some(n);
    }
    for c in &n.ch {
        if let Some(f) = find(c, id) {
            return Some(f);
        }
    }
    None
}

// ------------------------------------------------------------------ D-pad focus
pub struct Foc {
    pub id: u32,
    pub r: Rect,
    pub kind: Kind,
    pub radius: f32,
    /// Enclosing scroller: id, viewport (screen coords), horizontal?
    pub scroll: Option<(u32, Rect, bool)>,
}

/// Collect focusable nodes in screen coordinates (scroll offsets applied). A node that contains a
/// focusable descendant is skipped so only the innermost control takes focus.
pub fn focusables(n: &Node, st: &UiState, ox: f32, oy: f32, sc: Option<(u32, Rect, bool)>, out: &mut Vec<Foc>, pred: &dyn Fn(&Node) -> bool) {
    let r = Rect { x: n.r.x + ox, y: n.r.y + oy, w: n.r.w, h: n.r.h };
    let (mut cx, mut cy) = (ox, oy);
    let mut sc2 = sc;
    if n.kind == Kind::Scroll {
        let p = st.scroll.get(&n.id).map(|s| s.pos).unwrap_or(0.0);
        sc2 = Some((n.id, r, n.dir_h));
        if n.dir_h {
            cx -= p;
        } else {
            cy -= p;
        }
    }
    let mine = pred(n) && !n.disabled && n.kind != Kind::Web && n.r.w > 1.0 && n.r.h > 1.0;
    let idx = out.len();
    if mine {
        out.push(Foc { id: n.id, r, kind: n.kind, radius: n.radius, scroll: sc });
    }
    for c in &n.ch {
        focusables(c, st, cx, cy, sc2, out, pred);
    }
    if mine && out.len() > idx + 1 {
        out.remove(idx);
    }
}

/// Directional focus search over rectangles. dir: 0 left, 1 right, 2 up, 3 down.
pub fn nav_target(rs: &[Rect], cur: usize, dir: u8) -> Option<usize> {
    let c = rs.get(cur)?;
    let (cx, cy) = (c.x + c.w / 2.0, c.y + c.h / 2.0);
    let mut best: Option<(f32, usize)> = None;
    for (i, r) in rs.iter().enumerate() {
        if i == cur {
            continue;
        }
        let (dx, dy) = (r.x + r.w / 2.0 - cx, r.y + r.h / 2.0 - cy);
        let (main, cross) = match dir {
            0 => (-dx, absf(dy)),
            1 => (dx, absf(dy)),
            2 => (-dy, absf(dx)),
            _ => (dy, absf(dx)),
        };
        if main <= 1.0 {
            continue;
        }
        let score = main + cross * 2.5;
        if best.map(|b| score < b.0).unwrap_or(true) {
            best = Some((score, i));
        }
    }
    best.map(|b| b.1)
}
