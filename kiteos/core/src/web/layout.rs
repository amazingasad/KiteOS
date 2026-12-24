//! Browser layout engine: block flow, inline line-breaking, flexbox-lite, lists, form controls, images.
//! Output is a flat display list (`Item`), re-generated on resize / DOM change.
use super::css::*;
use super::dom::*;
use crate::gfx::*;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Debug)]
pub enum ItemKind {
    Rect { color: Argb, radius: f32 },
    Border { color: Argb, w: [f32; 4], radius: f32 },
    Text { s: String, size: f32, color: Argb, bold: bool, underline: bool },
    Image { src: String, alt: String, radius: f32 },
    /// form control; `look` = author (bg, text colour, radius) when the stylesheet set a background
    Control { look: Option<(Argb, Argb, f32)> },
}

#[derive(Clone, Debug)]
pub struct Item {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub node: usize,
    pub kind: ItemKind,
}

pub struct ImgInfo {
    pub w: f32,
    pub h: f32,
}

pub struct Lay<'a> {
    pub dom: &'a Dom,
    pub styles: &'a [Option<Style>],
    pub items: Vec<Item>,
    pub vw: f32,
    pub max_x: f32,
    pub img: &'a dyn Fn(&str) -> Option<ImgInfo>,
    pub base: &'a str,
    pub depth: u32,
}

#[derive(Clone)]
enum Piece {
    Word { s: String, w: f32, size: f32, color: Argb, bold: bool, underline: bool, node: usize },
    Space { w: f32, size: f32 },
    Br,
    Atom { w: f32, h: f32, node: usize, block_root: Option<usize> },
}

fn tw(s: &str, size: f32) -> f32 {
    Surface::text_width(s, size)
}

fn px(l: Len, pct_base: f32) -> Option<f32> {
    match l {
        Len::Px(p) => Some(p),
        Len::Pct(p) => Some(pct_base * p / 100.0),
        Len::Auto => None,
    }
}

impl<'a> Lay<'a> {
    fn st(&self, n: usize) -> Option<&'a Style> {
        self.styles.get(n).and_then(|s| s.as_ref())
    }

    fn is_inline_level(&self, n: usize) -> bool {
        match &self.dom.nodes[n].kind {
            NodeKind::Text(_) => true,
            NodeKind::Comment => false,
            NodeKind::Element { tag, .. } => {
                if tag == "br" {
                    return true;
                }
                match self.st(n) {
                    Some(s) => matches!(s.display, Display::Inline | Display::InlineBlock),
                    None => false,
                }
            }
        }
    }

    fn visible(&self, n: usize) -> bool {
        match self.dom.nodes[n].kind {
            NodeKind::Element { .. } => self.st(n).map(|s| s.display != Display::None).unwrap_or(false),
            NodeKind::Text(_) => true,
            _ => false,
        }
    }

    // ---- inline content collection
    fn collect_inline(&mut self, n: usize, parent_style: &Style, out: &mut Vec<Piece>, avail_w: f32) {
        match &self.dom.nodes[n].kind {
            NodeKind::Text(t) => {
                let s = parent_style;
                let size = s.font_size;
                if s.pre {
                    for (li, line) in t.split('\n').enumerate() {
                        if li > 0 {
                            out.push(Piece::Br);
                        }
                        if !line.is_empty() {
                            let w = tw(line, size);
                            out.push(Piece::Word { s: line.replace('\t', "    "), w, size, color: s.color, bold: s.bold, underline: s.underline, node: self.dom.nodes[n].parent.unwrap_or(0) });
                        }
                    }
                    return;
                }
                let mut word = String::new();
                let mut prev_space = false;
                let node = self.dom.nodes[n].parent.unwrap_or(0);
                let flush = |word: &mut String, out: &mut Vec<Piece>| {
                    if !word.is_empty() {
                        let w = if s.bold { Surface::text_width_b(word, size) } else { tw(word, size) };
                        out.push(Piece::Word { s: core::mem::take(word), w, size, color: s.color, bold: s.bold, underline: s.underline, node });
                    }
                };
                for ch in t.chars() {
                    if ch.is_whitespace() {
                        flush(&mut word, out);
                        if !prev_space {
                            out.push(Piece::Space { w: tw(" ", size), size });
                        }
                        prev_space = true;
                    } else {
                        word.push(ch);
                        prev_space = false;
                    }
                }
                flush(&mut word, out);
            }
            NodeKind::Element { tag, attrs } => {
                let tag = tag.as_str();
                let Some(s) = self.st(n) else { return };
                if s.display == Display::None {
                    return;
                }
                match tag {
                    "br" => out.push(Piece::Br),
                    "img" => {
                        let src = attrs.iter().find(|(k, _)| k == "src").map(|(_, v)| v.as_str()).unwrap_or("");
                        let full = crate::net::resolve_url(self.base, src);
                        let info = (self.img)(&full);
                        let aw = attrs.iter().find(|(k, _)| k == "width").and_then(|(_, v)| v.trim_end_matches("px").parse::<f32>().ok());
                        let ah = attrs.iter().find(|(k, _)| k == "height").and_then(|(_, v)| v.trim_end_matches("px").parse::<f32>().ok());
                        let sw = px(s.width, avail_w);
                        let sh = px(s.height, 0.0);
                        let (nw, nh) = info.map(|i| (i.w, i.h)).unwrap_or((aw.unwrap_or(48.0), ah.unwrap_or(48.0)));
                        let mut w = sw.or(aw).unwrap_or(nw);
                        let mut h = sh.or(ah).unwrap_or(if sw.or(aw).is_some() { w * nh / nw.max(1.0) } else { nh });
                        if sw.is_none() && aw.is_none() && w > avail_w {
                            h = h * avail_w / w;
                            w = avail_w;
                        }
                        if let Some(mw) = px(s.max_width, avail_w) {
                            if w > mw {
                                h = h * mw / w;
                                w = mw;
                            }
                        }
                        out.push(Piece::Atom { w: w.max(1.0), h: h.max(1.0), node: n, block_root: None });
                    }
                    "input" | "button" | "select" | "textarea" => {
                        let (w, h) = self.control_size(n, tag, s);
                        out.push(Piece::Atom { w, h, node: n, block_root: None });
                    }
                    _ => {
                        if s.display == Display::InlineBlock {
                            let max_c = self.max_content(n);
                            let forced = px(s.width, avail_w);
                            let w = forced.unwrap_or(max_c.min(avail_w).max(1.0));
                            out.push(Piece::Atom { w, h: 0.0, node: n, block_root: Some(n) });
                        } else {
                            // plain inline: recurse, children use this element's style
                            let kids = self.dom.nodes[n].children.clone();
                            for c in kids {
                                if self.is_inline_level(c) || matches!(self.dom.nodes[c].kind, NodeKind::Text(_)) {
                                    self.collect_inline(c, s, out, avail_w);
                                } else if self.visible(c) {
                                    // block inside inline: treat as atom block
                                    let w = avail_w;
                                    out.push(Piece::Br);
                                    out.push(Piece::Atom { w, h: 0.0, node: c, block_root: Some(c) });
                                    out.push(Piece::Br);
                                }
                            }
                        }
                    }
                }
            }
            NodeKind::Comment => {}
        }
    }

    pub fn control_size(&self, n: usize, tag: &str, s: &Style) -> (f32, f32) {
        let size = s.font_size;
        let lh = size * 1.3;
        match tag {
            "input" => match self.dom.attr(n, "type").unwrap_or("text") {
                "checkbox" | "radio" => (size * 1.25, size * 1.25),
                "hidden" => (0.0, 0.0),
                "submit" | "button" | "reset" => {
                    let label = self.dom.attr(n, "value").unwrap_or(match self.dom.attr(n, "type") {
                        Some("reset") => "Reset",
                        _ => "Submit",
                    });
                    (tw(label, size) + 28.0, lh + 16.0)
                }
                _ => {
                    let cols = self.dom.attr(n, "size").and_then(|v| v.parse::<f32>().ok()).unwrap_or(20.0);
                    (px(s.width, self.vw).unwrap_or((cols * size * 0.75 + 20.0).min(self.vw - 24.0)), lh + 16.0)
                }
            },
            "button" => {
                let label = self.dom.text_content(n);
                (px(s.width, self.vw).unwrap_or(tw(label.trim(), size) + 28.0), lh + 16.0)
            }
            "select" => {
                let mut widest = 4.0f32;
                let mut opts = Vec::new();
                self.dom.descendants(n, &mut opts);
                for o in opts {
                    if self.dom.tag(o) == Some("option") {
                        widest = widest.max(self.dom.text_content(o).trim().chars().count() as f32);
                    }
                }
                (px(s.width, self.vw).unwrap_or(widest * size * 0.75 + 44.0), lh + 16.0)
            }
            _ => {
                let cols = self.dom.attr(n, "cols").and_then(|v| v.parse::<f32>().ok()).unwrap_or(24.0);
                let rows = self.dom.attr(n, "rows").and_then(|v| v.parse::<f32>().ok()).unwrap_or(3.0);
                (px(s.width, self.vw).unwrap_or((cols * size * 0.75 + 20.0).min(self.vw - 24.0)), rows * lh + 16.0)
            }
        }
    }

    /// Width of the box's content if laid out with unlimited space.
    pub fn max_content(&mut self, n: usize) -> f32 {
        if self.depth > 6 {
            return 100.0;
        }
        let mut scratch = Lay { dom: self.dom, styles: self.styles, items: Vec::new(), vw: self.vw, max_x: 0.0, img: self.img, base: self.base, depth: self.depth + 1 };
        let s = self.st(n).cloned().unwrap_or_else(Style::root);
        let pad = s.padding[1] + s.padding[3] + s.border_w[1] + s.border_w[3];
        scratch.layout_children(n, 0.0, 0.0, 20000.0);
        (scratch.max_x + pad).min(20000.0)
    }

    // ---- block layout
    /// Lays out element `n` as a block. Returns border-box height. `forced_w` = forced outer width.
    pub fn block(&mut self, n: usize, x: f32, y: f32, avail_w: f32, forced_w: Option<f32>) -> f32 {
        let Some(s) = self.st(n) else { return 0.0 };
        let s = s.clone();
        let ml = px(s.margin[3], avail_w);
        let mr = px(s.margin[1], avail_w);
        let hpad = s.padding[1] + s.padding[3] + s.border_w[1] + s.border_w[3];
        let mut content_w;
        let mut left = ml.unwrap_or(0.0);
        if let Some(fw) = forced_w {
            content_w = (fw - hpad).max(0.0);
            left = 0.0;
        } else if let Some(w) = px(s.width, avail_w) {
            content_w = w;
            if ml.is_none() {
                let free = (avail_w - w - hpad - mr.unwrap_or(0.0)).max(0.0);
                left = if mr.is_none() { free / 2.0 } else { free };
            }
        } else {
            content_w = (avail_w - left - mr.unwrap_or(0.0) - hpad).max(0.0);
        }
        if let Some(mw) = px(s.max_width, avail_w) {
            if content_w > mw && forced_w.is_none() {
                let extra = content_w - mw;
                content_w = mw;
                if ml.is_none() && mr.is_none() || s.text_align == 1 && false {
                    left += extra / 2.0;
                } else if ml.is_none() {
                    left += extra;
                }
                if ml.is_none() {
                    left = left.max(0.0);
                }
            }
        }
        if s.float_right && forced_w.is_none() && s.width == Len::Auto {
            let mc = self.max_content(n).min(avail_w - hpad);
            let extra = (content_w - mc).max(0.0);
            content_w = mc;
            left += extra;
        }
        let bx = x + left;
        let bw = content_w + hpad;
        let by = y;
        let bg_idx = self.items.len();
        self.items.push(Item { x: bx, y: by, w: bw, h: 0.0, node: n, kind: ItemKind::Rect { color: 0, radius: 0.0 } });
        let cx = bx + s.border_w[3] + s.padding[3];
        let cy = by + s.border_w[0] + s.padding[0];
        // list marker
        if s.display == Display::ListItem {
            let (idx, ordered) = self.list_index(n);
            let mark = if ordered { alloc::format!("{}.", idx) } else { "\u{2022}".replace('\u{2022}', "*") };
            let msize = s.font_size;
            let mw = tw(&mark, msize);
            self.items.push(Item { x: cx - mw - 8.0, y: cy + (msize * s.line_height - msize) / 2.0, w: mw, h: msize, node: n, kind: ItemKind::Text { s: mark, size: msize, color: s.color, bold: false, underline: false } });
        }
        let content_h = self.layout_children(n, cx, cy, content_w);
        let mut h = content_h + s.padding[0] + s.padding[2] + s.border_w[0] + s.border_w[2];
        if let Some(sh) = px(s.height, 0.0) {
            h = sh + s.padding[0] + s.padding[2] + s.border_w[0] + s.border_w[2];
        }
        h = h.max(s.min_height);
        self.set_box(bg_idx, h, &s);
        self.max_x = self.max_x.max(bx + bw);
        h
    }

    fn set_box(&mut self, bg_idx: usize, h: f32, s: &Style) {
        let it = &mut self.items[bg_idx];
        it.h = h;
        if s.bg >> 24 != 0 {
            it.kind = ItemKind::Rect { color: mul_alpha(s.bg, s.opacity), radius: s.radius };
        }
        if s.border_w.iter().any(|&w| w > 0.0) {
            let (x, y, w) = (it.x, it.y, it.w);
            self.items.push(Item { x, y, w, h, node: self.items[bg_idx].node, kind: ItemKind::Border { color: s.border_color, w: s.border_w, radius: s.radius } });
        }
    }

    pub fn set_height(&mut self, bg_idx: usize, h: f32) {
        let s = self.styles[self.items[bg_idx].node].clone().unwrap_or_else(Style::root);
        // remove previously pushed border for this box (it directly follows its children) is expensive; patch in place
        self.items[bg_idx].h = h;
        let nid = self.items_node(bg_idx);
        for it in self.items.iter_mut() {
            if it.node == nid {
                if let ItemKind::Border { .. } = it.kind {
                    it.h = h;
                }
            }
        }
        let _ = s;
    }
    fn items_node(&self, idx: usize) -> usize {
        self.items[idx].node
    }

    fn list_index(&self, n: usize) -> (usize, bool) {
        let Some(p) = self.dom.nodes[n].parent else { return (1, false) };
        let ordered = self.dom.tag(p) == Some("ol");
        let mut i = 0;
        for &c in &self.dom.nodes[p].children {
            if self.dom.tag(c) == Some("li") && self.visible(c) {
                i += 1;
            }
            if c == n {
                break;
            }
        }
        let start = self.dom.attr(p, "start").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1);
        (i + start - 1, ordered)
    }

    /// Lay out children of `n` into the content box at (x,y) with width w. Returns content height.
    pub fn layout_children(&mut self, n: usize, x: f32, y: f32, w: f32) -> f32 {
        let s = self.st(n).cloned().unwrap_or_else(Style::root);
        let kids: Vec<usize> = self.dom.nodes[n].children.iter().copied().filter(|&c| self.visible(c)).collect();
        if s.display == Display::Flex {
            return self.flex(n, &kids, &s, x, y, w);
        }
        if s.display == Display::Grid {
            return self.grid(&kids, &s, x, y, w);
        }
        let mut cursor = y;
        let mut prev_mb = 0.0f32;
        let mut inline_run: Vec<usize> = Vec::new();
        let mut first = true;
        let mut idx = 0;
        while idx <= kids.len() {
            let at_end = idx == kids.len();
            let c = if at_end { None } else { Some(kids[idx]) };
            let inline = c.map(|c| self.is_inline_level(c)).unwrap_or(false);
            if inline {
                inline_run.push(c.unwrap());
                idx += 1;
                continue;
            }
            if !inline_run.is_empty() {
                // skip pure-whitespace runs
                let only_ws = inline_run.iter().all(|&r| matches!(&self.dom.nodes[r].kind, NodeKind::Text(t) if t.trim().is_empty()));
                if !only_ws {
                    let h = self.inline_run(&inline_run, &s, x, cursor + 0.0, w);
                    cursor += h;
                    prev_mb = 0.0;
                    first = false;
                }
                inline_run.clear();
            }
            if let Some(c) = c {
                let cs = self.st(c).cloned().unwrap_or_else(Style::root);
                let mt = px(cs.margin[0], w).unwrap_or(0.0);
                let mb = px(cs.margin[2], w).unwrap_or(0.0);
                let gap = if first { mt } else { prev_mb.max(mt) };
                let top = cursor + gap - if first { 0.0 } else { 0.0 };
                let h = self.block(c, x, top, w, None);
                cursor = top + h;
                prev_mb = mb;
                first = false;
            }
            idx += 1;
        }
        cursor += prev_mb;
        cursor - y
    }

    fn inline_run(&mut self, run: &[usize], style: &Style, x: f32, y: f32, w: f32) -> f32 {
        let mut pieces = Vec::new();
        for &r in run {
            self.collect_inline(r, style, &mut pieces, w);
        }
        self.flow_pieces(&pieces, style, x, y, w)
    }

    fn flow_pieces(&mut self, pieces: &[Piece], style: &Style, x: f32, y: f32, w: f32) -> f32 {
        struct Line {
            items: Vec<(Piece, f32)>, // piece, x offset
            width: f32,
            height: f32,
        }
        let line_h = |size: f32| size * style.line_height.max(1.0);
        let mut lines: Vec<Line> = Vec::new();
        let mut cur = Line { items: Vec::new(), width: 0.0, height: line_h(style.font_size) };
        let mut idx = 0;
        // pre-measure block atoms
        let mut atom_h: Vec<f32> = alloc::vec![0.0; pieces.len()];
        for (i, p) in pieces.iter().enumerate() {
            if let Piece::Atom { w: aw, block_root: Some(r), .. } = p {
                let mut scratch = Lay { dom: self.dom, styles: self.styles, items: Vec::new(), vw: self.vw, max_x: 0.0, img: self.img, base: self.base, depth: self.depth + 1 };
                atom_h[i] = scratch.block(*r, 0.0, 0.0, *aw, Some(*aw));
            }
        }
        while idx < pieces.len() {
            let p = pieces[idx].clone();
            match p {
                Piece::Br => {
                    lines.push(core::mem::replace(&mut cur, Line { items: Vec::new(), width: 0.0, height: line_h(style.font_size) }));
                }
                Piece::Space { w: sw, size } => {
                    if !cur.items.is_empty() && !matches!(cur.items.last(), Some((Piece::Space { .. }, _))) {
                        if cur.width + sw <= w + 0.01 || style.nowrap {
                            let xo = cur.width;
                            cur.width += sw;
                            cur.items.push((Piece::Space { w: sw, size }, xo));
                        }
                    }
                }
                Piece::Word { w: ww, size, .. } => {
                    if cur.width + ww > w + 0.01 && !cur.items.is_empty() && !style.nowrap {
                        // trim trailing space
                        while let Some((Piece::Space { w: sw, .. }, _)) = cur.items.last() {
                            cur.width -= *sw;
                            cur.items.pop();
                        }
                        lines.push(core::mem::replace(&mut cur, Line { items: Vec::new(), width: 0.0, height: line_h(style.font_size) }));
                    }
                    // very long word: hard split
                    if ww > w && w > 20.0 && !style.nowrap {
                        if let Piece::Word { s, size: sz, color, bold, underline, node, .. } = &p {
                            let cw = sz * 0.75;
                            let per = ((w / cw) as usize).max(1);
                            let chars: Vec<char> = s.chars().collect();
                            for chunk in chars.chunks(per) {
                                let cs: String = chunk.iter().collect();
                                let cwid = tw(&cs, *sz);
                                if cur.width + cwid > w + 0.01 && !cur.items.is_empty() {
                                    lines.push(core::mem::replace(&mut cur, Line { items: Vec::new(), width: 0.0, height: line_h(style.font_size) }));
                                }
                                let xo = cur.width;
                                cur.width += cwid;
                                cur.height = cur.height.max(line_h(*sz));
                                cur.items.push((Piece::Word { s: cs, w: cwid, size: *sz, color: *color, bold: *bold, underline: *underline, node: *node }, xo));
                            }
                        }
                    } else {
                        let xo = cur.width;
                        cur.width += ww;
                        cur.height = cur.height.max(line_h(size));
                        cur.items.push((p.clone(), xo));
                    }
                }
                Piece::Atom { w: aw, h: ah, block_root, .. } => {
                    let hh = if block_root.is_some() { atom_h[idx] } else { ah };
                    if cur.width + aw > w + 0.01 && !cur.items.is_empty() && !style.nowrap {
                        while let Some((Piece::Space { w: sw, .. }, _)) = cur.items.last() {
                            cur.width -= *sw;
                            cur.items.pop();
                        }
                        lines.push(core::mem::replace(&mut cur, Line { items: Vec::new(), width: 0.0, height: line_h(style.font_size) }));
                    }
                    let xo = cur.width;
                    cur.width += aw;
                    cur.height = cur.height.max(hh + 2.0);
                    let mut p2 = p.clone();
                    if let Piece::Atom { h, .. } = &mut p2 {
                        *h = hh;
                    }
                    cur.items.push((p2, xo));
                }
            }
            idx += 1;
        }
        if !cur.items.is_empty() {
            while let Some((Piece::Space { w: sw, .. }, _)) = cur.items.last() {
                cur.width -= *sw;
                cur.items.pop();
            }
            lines.push(cur);
        }
        // emit
        let mut cy = y;
        let mut last_was_blank = false;
        for line in lines {
            if line.items.is_empty() {
                // <br> only line
                if !last_was_blank || true {
                    cy += line.height;
                }
                last_was_blank = true;
                continue;
            }
            last_was_blank = false;
            let off = match style.text_align {
                1 => ((w - line.width) / 2.0).max(0.0),
                2 => (w - line.width).max(0.0),
                _ => 0.0,
            };
            for (p, xo) in &line.items {
                let ix = x + off + xo;
                match p {
                    Piece::Word { s, w: ww, size, color, bold, underline, node } => {
                        let ty = cy + (line.height - size) / 2.0;
                        self.items.push(Item { x: ix, y: ty, w: *ww, h: *size, node: *node, kind: ItemKind::Text { s: s.clone(), size: *size, color: *color, bold: *bold, underline: *underline } });
                    }
                    Piece::Atom { w: aw, h: ah, node, block_root } => {
                        let iy = cy + line.height - ah - 1.0;
                        if let Some(r) = block_root {
                            self.block(*r, ix, iy, *aw, Some(*aw));
                        } else {
                            self.emit_atom(*node, ix, iy, *aw, *ah);
                        }
                    }
                    _ => {}
                }
            }
            self.max_x = self.max_x.max(x + off + line.width);
            cy += line.height;
        }
        cy - y
    }

    fn emit_atom(&mut self, n: usize, x: f32, y: f32, w: f32, h: f32) {
        let tag = self.dom.tag(n).unwrap_or("");
        if tag == "img" {
            let src = crate::net::resolve_url(self.base, self.dom.attr(n, "src").unwrap_or(""));
            let radius = self.st(n).map(|s| s.radius).unwrap_or(0.0);
            self.items.push(Item { x, y, w, h, node: n, kind: ItemKind::Image { src, alt: self.dom.attr(n, "alt").unwrap_or("").to_string(), radius } });
        } else {
            let look = self.st(n).filter(|s| s.bg >> 24 != 0).map(|s| (s.bg, s.color, s.radius));
            self.items.push(Item { x, y, w, h, node: n, kind: ItemKind::Control { look } });
        }
    }

    // ---- flexbox-lite
    fn flex(&mut self, n: usize, kids: &[usize], s: &Style, x: f32, y: f32, w: f32) -> f32 {
        let items: Vec<usize> = kids.iter().copied().filter(|&c| self.dom.tag(c).is_some()).collect();
        if items.is_empty() {
            return 0.0;
        }
        let _ = n;
        if s.flex_row && s.wrap {
            // greedy line breaking by base width, then each line is an ordinary flex row
            let mut lines: Vec<Vec<usize>> = Vec::new();
            let mut cur: Vec<usize> = Vec::new();
            let mut used = 0.0f32;
            for &c in &items {
                let cs = self.st(c).cloned().unwrap_or_else(Style::root);
                let hp = cs.padding[1] + cs.padding[3] + cs.border_w[1] + cs.border_w[3];
                let bw = px(cs.width, w).map(|v| v + hp).unwrap_or_else(|| self.max_content(c).min(w))
                    + px(cs.margin[3], w).unwrap_or(0.0) + px(cs.margin[1], w).unwrap_or(0.0);
                if !cur.is_empty() && used + s.col_gap + bw > w + 0.01 {
                    lines.push(core::mem::take(&mut cur));
                    used = 0.0;
                }
                used += if cur.is_empty() { bw } else { s.col_gap + bw };
                cur.push(c);
            }
            if !cur.is_empty() {
                lines.push(cur);
            }
            let mut cy = y;
            let mut one = s.clone();
            one.wrap = false;
            one.gap = s.col_gap;
            for (i, ln) in lines.iter().enumerate() {
                let h = self.flex_row_line(ln, &one, x, cy, w);
                cy += h + if i + 1 < lines.len() { s.row_gap } else { 0.0 };
            }
            return cy - y;
        }
        let gap = s.gap;
        if s.flex_row {
            return self.flex_row_line(&items, s, x, y, w);
        }
        {
            let mut cy = y;
            for (i, &c) in items.iter().enumerate() {
                let cs = self.st(c).cloned().unwrap_or_else(Style::root);
                let mt = px(cs.margin[0], w).unwrap_or(0.0);
                let mb = px(cs.margin[2], w).unwrap_or(0.0);
                let stretch = s.align_items == 3 || px(cs.width, w).is_some();
                let h = if stretch {
                    self.block(c, x, cy + mt, w, None)
                } else {
                    let mc = self.max_content(c).min(w);
                    let off = if s.align_items == 1 { (w - mc) / 2.0 } else if s.align_items == 2 { w - mc } else { 0.0 };
                    self.block(c, x + off, cy + mt, w - off, Some(mc))
                };
                cy += mt + h + mb + if i + 1 < items.len() { gap } else { 0.0 };
            }
            cy - y
        }
    }

    fn flex_row_line(&mut self, items: &[usize], s: &Style, x: f32, y: f32, w: f32) -> f32 {
        let gap = s.gap;
            // base widths
            let mut base: Vec<f32> = Vec::new();
            let mut grows: Vec<f32> = Vec::new();
            for &c in items {
                let cs = self.st(c).cloned().unwrap_or_else(Style::root);
                let hp = cs.padding[1] + cs.padding[3] + cs.border_w[1] + cs.border_w[3];
                let ml = px(cs.margin[3], w).unwrap_or(0.0);
                let mr = px(cs.margin[1], w).unwrap_or(0.0);
                let b = if let Some(wd) = px(cs.width, w) {
                    wd + hp
                } else if cs.grow > 0.0 {
                    hp
                } else {
                    self.max_content(c).min(w)
                };
                base.push(b + ml + mr);
                grows.push(cs.grow);
            }
            let total_gap = gap * (items.len() as f32 - 1.0);
            let sum: f32 = base.iter().sum();
            let free = w - sum - total_gap;
            let gsum: f32 = grows.iter().sum();
            let mut widths = base.clone();
            if free > 0.0 && gsum > 0.0 {
                for i in 0..items.len() {
                    widths[i] += free * grows[i] / gsum;
                }
            } else if free < 0.0 && sum > 0.0 {
                let k = ((w - total_gap) / sum).max(0.1);
                for v in widths.iter_mut() {
                    *v *= k;
                }
            }
            let used: f32 = widths.iter().sum::<f32>() + total_gap;
            let left_free = (w - used).max(0.0);
            let (mut cx, extra) = match s.justify {
                1 => (left_free / 2.0, 0.0),
                2 => (left_free, 0.0),
                3 if items.len() > 1 => (0.0, left_free / (items.len() as f32 - 1.0)),
                4 => (left_free / items.len() as f32 / 2.0, left_free / items.len() as f32),
                _ => (0.0, 0.0),
            };
            let mut row_h = 0.0f32;
            let mut placed: Vec<(usize, usize, f32)> = Vec::new(); // item idx, bg idx, h
            for (i, &c) in items.iter().enumerate() {
                let cs = self.st(c).cloned().unwrap_or_else(Style::root);
                let ml = px(cs.margin[3], w).unwrap_or(0.0);
                let mr = px(cs.margin[1], w).unwrap_or(0.0);
                let mt = px(cs.margin[0], w).unwrap_or(0.0);
                let bg_idx = self.items.len();
                let outer = (widths[i] - ml - mr).max(0.0);
                let h = self.block(c, x + cx + ml, y + mt, outer, Some(outer));
                placed.push((i, bg_idx, h + mt));
                row_h = row_h.max(h + mt + px(cs.margin[2], w).unwrap_or(0.0));
                cx += widths[i] + gap + extra;
            }
            // align-items
            for (i, bg_idx, h) in placed {
                let c = items[i];
                let mt = self.st(c).and_then(|cs| px(cs.margin[0], w)).unwrap_or(0.0);
                let ih = h - mt;
                match s.align_items {
                    3 => {
                        if ih < row_h {
                            self.set_height(bg_idx, row_h - mt);
                        }
                    }
                    1 | 2 => {
                        let shift = if s.align_items == 1 { (row_h - h) / 2.0 } else { row_h - h };
                        self.shift_items(bg_idx, shift);
                    }
                    _ => {}
                }
            }
            row_h
    }

    /// CSS Grid subset: grid-template-columns (px, %, fr, auto, repeat, minmax/auto-fit), gaps, column spans.
    fn grid(&mut self, kids: &[usize], s: &Style, x: f32, y: f32, w: f32) -> f32 {
        let items: Vec<usize> = kids.iter().copied().filter(|&c| self.dom.tag(c).is_some()).collect();
        if items.is_empty() {
            return 0.0;
        }
        let cg = s.col_gap;
        let mut tracks: Vec<Track> = s.cols.clone();
        if let Some(Track::AutoFit(min)) = tracks.first().copied() {
            let n = (((w + cg) / (min.max(1.0) + cg)) as usize).max(1);
            tracks = alloc::vec![Track::Fr(1.0); n];
        }
        if tracks.is_empty() {
            tracks.push(Track::Fr(1.0));
        }
        let n = tracks.len();
        let avail = (w - cg * (n as f32 - 1.0)).max(0.0);
        let mut widths = alloc::vec![0.0f32; n];
        let mut fixed = 0.0;
        let mut frs = 0.0;
        for (i, t) in tracks.iter().enumerate() {
            match *t {
                Track::Px(p) => { widths[i] = p; fixed += p; }
                Track::Pct(p) => { widths[i] = w * p / 100.0; fixed += widths[i]; }
                Track::Fr(f) => frs += f,
                _ => {}
            }
        }
        // auto tracks: widest max-content among single-span items in that column
        let mut col = 0usize;
        for &c in &items {
            let sp = self.st(c).map(|c| c.span).unwrap_or(1);
            let span = if sp == 0 { n } else { sp.min(n) };
            if col + span > n { col = 0; }
            if span == 1 && tracks[col] == Track::Auto {
                let mc = self.max_content(c);
                if mc > widths[col] { widths[col] = mc; }
            }
            col = (col + span) % n;
        }
        for (i, t) in tracks.iter().enumerate() {
            if *t == Track::Auto { fixed += widths[i]; }
        }
        let free = (avail - fixed).max(0.0);
        for (i, t) in tracks.iter().enumerate() {
            if let Track::Fr(f) = *t {
                widths[i] = if frs > 0.0 { free * f / frs.max(1.0).max(f.min(frs)) } else { 0.0 };
                widths[i] = if frs > 0.0 { free * f / frs } else { 0.0 };
            }
        }
        let mut offs = alloc::vec![0.0f32; n];
        let mut acc = 0.0;
        for i in 0..n { offs[i] = acc; acc += widths[i] + cg; }
        let mut cy = y;
        let mut col = 0usize;
        let mut row: Vec<(usize, usize)> = Vec::new(); // (bg item index, height)
        let mut row_h = 0.0f32;
        let mut first_row = true;
        let flush = |me: &mut Self, row: &mut Vec<(usize, usize)>, row_h: f32| {
            for (bg, h) in row.drain(..) {
                if (h as f32) < row_h { me.set_height(bg, row_h - 0.0); }
            }
        };
        for &c in &items {
            let sp = self.st(c).map(|c| c.span).unwrap_or(1);
            let span = if sp == 0 { n } else { sp.min(n) };
            if col + span > n || (col == 0 && !first_row && row.is_empty() && false) {
                // wrap to next row
                flush(self, &mut row, row_h);
                cy += row_h + s.row_gap;
                row_h = 0.0;
                col = 0;
            }
            first_row = false;
            let cw: f32 = (col..col + span).map(|i| widths[i]).sum::<f32>() + cg * (span as f32 - 1.0);
            let bg = self.items.len();
            let h = self.block(c, x + offs[col], cy, cw, Some(cw));
            row.push((bg, h as usize));
            if h > row_h { row_h = h; }
            col += span;
            if col >= n {
                flush(self, &mut row, row_h);
                cy += row_h + s.row_gap;
                row_h = 0.0;
                col = 0;
                first_row = true;
            }
        }
        if !row.is_empty() {
            flush(self, &mut row, row_h);
            cy += row_h;
        } else {
            cy -= s.row_gap;
        }
        cy - y
    }

    fn shift_items(&mut self, from: usize, dy: f32) {
        for it in self.items[from..].iter_mut() {
            it.y += dy;
        }
    }
}

pub fn compute_all_styles(dom: &Dom, rules: &[&Rule], vw: f32) -> Vec<Option<Style>> {
    let mut out: Vec<Option<Style>> = alloc::vec![None; dom.nodes.len()];
    let mut root = Style::root();
    root.display = Display::Block;
    fn rec(dom: &Dom, n: usize, parent: &Style, rules: &[&Rule], vw: f32, out: &mut Vec<Option<Style>>, depth: u32) {
        if depth > 120 {
            return;
        }
        for &c in &dom.nodes[n].children {
            if dom.tag(c).is_some() {
                let s = compute_style(dom, c, parent, rules, vw);
                let s2 = s.clone();
                out[c] = Some(s);
                if s2.display != Display::None {
                    rec(dom, c, &s2, rules, vw, out, depth + 1);
                }
            }
        }
    }
    out[0] = Some(root.clone());
    rec(dom, 0, &root, rules, vw, &mut out, 0);
    out
}
