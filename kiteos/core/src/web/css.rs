//! CSS parser + cascade for the KiteOS browser. Supports type/class/id/universal/attribute selectors,
//! descendant & child combinators, selector lists, :first-child/:last-child/:not-free subset,
//! specificity ordering, !important, inline styles and inheritance.
use alloc::format;
use super::dom::*;
use crate::gfx::Argb;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Debug)]
pub struct Simple {
    pub tag: Option<String>,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub attrs: Vec<(String, Option<String>)>,
    pub first_child: bool,
    pub last_child: bool,
}

#[derive(Clone, Debug)]
pub struct Selector {
    /// Rightmost compound first. Each earlier entry is (combinator, compound), combinator ' ' or '>'.
    pub parts: Vec<(char, Simple)>,
    pub spec: u32,
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub sel: Selector,
    pub decls: Vec<(String, String, bool)>,
    pub order: u32,
}

pub fn parse_sheet(src: &str, order_base: u32) -> Vec<Rule> {
    // strip comments
    let mut clean = String::with_capacity(src.len());
    let c: Vec<char> = src.chars().collect();
    let mut i = 0;
    while i < c.len() {
        if i + 1 < c.len() && c[i] == '/' && c[i + 1] == '*' {
            i += 2;
            while i + 1 < c.len() && !(c[i] == '*' && c[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else {
            clean.push(c[i]);
            i += 1;
        }
    }
    let c: Vec<char> = clean.chars().collect();
    let mut rules = Vec::new();
    let mut i = 0;
    let mut order = order_base;
    while i < c.len() {
        while i < c.len() && c[i].is_whitespace() {
            i += 1;
        }
        if i >= c.len() {
            break;
        }
        let st = i;
        while i < c.len() && c[i] != '{' && c[i] != ';' {
            i += 1;
        }
        if i >= c.len() {
            break;
        }
        if c[i] == ';' {
            i += 1; // @import etc.
            continue;
        }
        let prelude: String = c[st..i].iter().collect();
        i += 1;
        let bs = i;
        let mut depth = 1;
        while i < c.len() && depth > 0 {
            if c[i] == '{' {
                depth += 1;
            } else if c[i] == '}' {
                depth -= 1;
            }
            i += 1;
        }
        let body: String = c[bs..i.saturating_sub(1).max(bs)].iter().collect();
        let p = prelude.trim();
        if p.starts_with("@media") {
            // honour simple max-width/min-width conditions against a fixed 480px viewport? Apply unconditionally
            // for `screen`/`all` and ignore print / explicit tiny breakpoints.
            if p.contains("print") {
                continue;
            }
            let inner = parse_sheet(&body, order);
            order += inner.len() as u32 + 1;
            rules.extend(inner);
            continue;
        }
        if p.starts_with('@') {
            continue;
        }
        let decls = parse_decls(&body);
        for s in p.split(',') {
            if let Some(sel) = parse_selector(s.trim()) {
                rules.push(Rule { sel, decls: decls.clone(), order });
                order += 1;
            }
        }
    }
    rules
}

pub fn parse_decls(body: &str) -> Vec<(String, String, bool)> {
    let mut out = Vec::new();
    let mut depth = 0;
    let mut cur = String::new();
    let mut parts = Vec::new();
    for ch in body.chars() {
        match ch {
            '(' => {
                depth += 1;
                cur.push(ch);
            }
            ')' => {
                depth -= 1;
                cur.push(ch);
            }
            ';' if depth == 0 => parts.push(core::mem::take(&mut cur)),
            _ => cur.push(ch),
        }
    }
    parts.push(cur);
    for d in parts {
        if let Some(i) = d.find(':') {
            let name = d[..i].trim().to_ascii_lowercase();
            let mut val = d[i + 1..].trim().to_string();
            let mut imp = false;
            if let Some(p) = val.to_ascii_lowercase().find("!important") {
                val = val[..p].trim().to_string();
                imp = true;
            }
            if !name.is_empty() && !val.is_empty() {
                out.push((name, val, imp));
            }
        }
    }
    out
}

fn parse_compound(s: &str) -> Option<Simple> {
    let mut sm = Simple { tag: None, id: None, classes: Vec::new(), attrs: Vec::new(), first_child: false, last_child: false };
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut ident = |i: &mut usize| -> String {
        let mut o = String::new();
        while *i < c.len() && (c[*i].is_alphanumeric() || c[*i] == '-' || c[*i] == '_') {
            o.push(c[*i]);
            *i += 1;
        }
        o
    };
    while i < c.len() {
        match c[i] {
            '*' => i += 1,
            '#' => {
                i += 1;
                sm.id = Some(ident(&mut i));
            }
            '.' => {
                i += 1;
                sm.classes.push(ident(&mut i));
            }
            '[' => {
                let mut j = i + 1;
                let mut body = String::new();
                while j < c.len() && c[j] != ']' {
                    body.push(c[j]);
                    j += 1;
                }
                i = j + 1;
                if let Some(e) = body.find('=') {
                    let k = body[..e].trim().to_ascii_lowercase();
                    let v = body[e + 1..].trim().trim_matches(|x| x == '"' || x == '\'').to_string();
                    sm.attrs.push((k, Some(v)));
                } else {
                    sm.attrs.push((body.trim().to_ascii_lowercase(), None));
                }
            }
            ':' => {
                i += 1;
                if i < c.len() && c[i] == ':' {
                    return None; // pseudo-elements unsupported: drop the rule
                }
                let n = ident(&mut i);
                match n.as_str() {
                    "first-child" => sm.first_child = true,
                    "last-child" => sm.last_child = true,
                    "root" => sm.tag = Some("html".to_string()),
                    "hover" | "active" | "focus" | "visited" | "link" => return None,
                    _ => return None,
                }
            }
            ch if ch.is_alphabetic() => {
                sm.tag = Some(ident(&mut i).to_ascii_lowercase());
            }
            _ => return None,
        }
    }
    Some(sm)
}

pub fn parse_selector(s: &str) -> Option<Selector> {
    if s.is_empty() {
        return None;
    }
    // tokenise by combinators
    let mut comps: Vec<(char, String)> = Vec::new();
    let mut cur = String::new();
    let mut comb = ' ';
    let mut pending_comb: Option<char> = None;
    for ch in s.chars() {
        match ch {
            '>' | '+' | '~' => {
                if !cur.is_empty() {
                    comps.push((comb, core::mem::take(&mut cur)));
                }
                if ch != '>' {
                    return None;
                }
                pending_comb = Some('>');
            }
            c if c.is_whitespace() => {
                if !cur.is_empty() {
                    comps.push((comb, core::mem::take(&mut cur)));
                    comb = pending_comb.take().unwrap_or(' ');
                    pending_comb = None;
                    // next compound uses ' ' unless a '>' follows
                    comb = ' ';
                }
            }
            c => {
                if let Some(pc) = pending_comb.take() {
                    comb = pc;
                }
                cur.push(c);
            }
        }
    }
    if !cur.is_empty() {
        comps.push((comb, cur));
    }
    if comps.is_empty() {
        return None;
    }
    // comps[k].0 is the combinator linking comps[k] to the previous (left) compound
    let mut parts = Vec::new();
    let mut spec = 0u32;
    for (cb, txt) in comps.iter().rev() {
        let sm = parse_compound(txt)?;
        spec += (sm.id.is_some() as u32) * 10000 + (sm.classes.len() as u32 + sm.attrs.len() as u32 + sm.first_child as u32 + sm.last_child as u32) * 100 + sm.tag.is_some() as u32;
        parts.push((*cb, sm));
    }
    // parts[0] = rightmost with its link to the left neighbour in parts[1]
    Some(Selector { parts, spec })
}

fn matches_simple(dom: &Dom, n: usize, s: &Simple) -> bool {
    let Some(tag) = dom.tag(n) else { return false };
    if let Some(t) = &s.tag {
        if t != tag {
            return false;
        }
    }
    if let Some(id) = &s.id {
        if dom.attr(n, "id") != Some(id.as_str()) {
            return false;
        }
    }
    for c in &s.classes {
        if !dom.has_class(n, c) {
            return false;
        }
    }
    for (k, v) in &s.attrs {
        match (dom.attr(n, k), v) {
            (None, _) => return false,
            (Some(a), Some(v)) if a != v => return false,
            _ => {}
        }
    }
    if s.first_child || s.last_child {
        let Some(p) = dom.nodes[n].parent else { return false };
        let els: Vec<usize> = dom.nodes[p].children.iter().copied().filter(|&c| dom.tag(c).is_some()).collect();
        if s.first_child && els.first() != Some(&n) {
            return false;
        }
        if s.last_child && els.last() != Some(&n) {
            return false;
        }
    }
    true
}

pub fn matches(dom: &Dom, n: usize, sel: &Selector) -> bool {
    fn rec(dom: &Dom, n: usize, parts: &[(char, Simple)], idx: usize) -> bool {
        if !matches_simple(dom, n, &parts[idx].1) {
            return false;
        }
        if idx + 1 >= parts.len() {
            return true;
        }
        let link = parts[idx].0;
        let mut p = dom.nodes[n].parent;
        if link == '>' {
            return match p {
                Some(pp) => rec(dom, pp, parts, idx + 1),
                None => false,
            };
        }
        while let Some(pp) = p {
            if rec(dom, pp, parts, idx + 1) {
                return true;
            }
            p = dom.nodes[pp].parent;
        }
        false
    }
    rec(dom, n, &sel.parts, 0)
}

// ------------------------------------------------------------------ values
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Len {
    Auto,
    Px(f32),
    Pct(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Display {
    Block,
    Inline,
    InlineBlock,
    Flex,
    Grid,
    None,
    ListItem,
}

/// One `grid-template-columns` track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Track {
    Px(f32),
    Pct(f32),
    Fr(f32),
    Auto,
    /// repeat(auto-fit|auto-fill, minmax(min, 1fr))
    AutoFit(f32),
}

#[derive(Clone, Debug)]
pub struct Style {
    pub display: Display,
    pub color: Argb,
    pub bg: Argb,
    pub font_size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub text_align: u8, // 0 left 1 center 2 right
    pub line_height: f32,
    pub margin: [Len; 4], // t r b l
    pub padding: [f32; 4],
    pub border_w: [f32; 4],
    pub border_color: Argb,
    pub radius: f32,
    pub width: Len,
    pub height: Len,
    pub max_width: Len,
    pub min_height: f32,
    pub flex_row: bool,
    pub justify: u8, // 0 start 1 center 2 end 3 between 4 around
    pub align_items: u8, // 0 start 1 center 2 end 3 stretch
    pub gap: f32,
    pub grow: f32,
    pub nowrap: bool,
    pub pre: bool,
    pub visible: bool,
    pub list_ordered: bool,
    pub float_right: bool,
    pub opacity: f32,
    pub wrap: bool,
    pub cols: Vec<Track>,
    pub col_gap: f32,
    pub row_gap: f32,
    /// grid item column span (0 = whole row)
    pub span: usize,
    /// custom properties (`--name`), inherited
    pub vars: alloc::rc::Rc<alloc::collections::BTreeMap<String, String>>,
}

impl Style {
    pub fn root() -> Style {
        Style {
            display: Display::Block,
            color: 0xFF1A_1A1A,
            bg: 0,
            font_size: 16.0,
            bold: false,
            italic: false,
            underline: false,
            text_align: 0,
            line_height: 1.35,
            margin: [Len::Px(0.0); 4],
            padding: [0.0; 4],
            border_w: [0.0; 4],
            border_color: 0xFF80_8080,
            radius: 0.0,
            width: Len::Auto,
            height: Len::Auto,
            max_width: Len::Auto,
            min_height: 0.0,
            flex_row: true,
            justify: 0,
            align_items: 3,
            gap: 0.0,
            grow: 0.0,
            nowrap: false,
            pre: false,
            visible: true,
            list_ordered: false,
            float_right: false,
            opacity: 1.0,
            wrap: false,
            cols: Vec::new(),
            col_gap: 0.0,
            row_gap: 0.0,
            span: 1,
            vars: alloc::rc::Rc::new(alloc::collections::BTreeMap::new()),
        }
    }
    fn inherit(parent: &Style) -> Style {
        let mut s = Style::root();
        s.color = parent.color;
        s.font_size = parent.font_size;
        s.bold = parent.bold;
        s.italic = parent.italic;
        s.underline = parent.underline;
        s.text_align = parent.text_align;
        s.line_height = parent.line_height;
        s.pre = parent.pre;
        s.nowrap = parent.nowrap;
        s.visible = parent.visible;
        s.list_ordered = parent.list_ordered;
        s.vars = parent.vars.clone();
        s
    }
}

pub fn named_color(n: &str) -> Option<Argb> {
    Some(match n {
        "black" => 0xFF00_0000,
        "white" => 0xFFFF_FFFF,
        "red" => 0xFFFF_0000,
        "green" => 0xFF00_8000,
        "lime" => 0xFF00_FF00,
        "blue" => 0xFF00_00FF,
        "yellow" => 0xFFFF_FF00,
        "cyan" | "aqua" => 0xFF00_FFFF,
        "magenta" | "fuchsia" => 0xFFFF_00FF,
        "gray" | "grey" => 0xFF80_8080,
        "silver" => 0xFFC0_C0C0,
        "maroon" => 0xFF80_0000,
        "olive" => 0xFF80_8000,
        "navy" => 0xFF00_0080,
        "purple" => 0xFF80_0080,
        "teal" => 0xFF00_8080,
        "orange" => 0xFFFF_A500,
        "pink" => 0xFFFF_C0CB,
        "brown" => 0xFFA5_2A2A,
        "gold" => 0xFFFF_D700,
        "indigo" => 0xFF4B_0082,
        "violet" => 0xFFEE_82EE,
        "coral" => 0xFFFF_7F50,
        "salmon" => 0xFFFA_8072,
        "tomato" => 0xFFFF_6347,
        "crimson" => 0xFFDC_143C,
        "lightgray" | "lightgrey" => 0xFFD3_D3D3,
        "darkgray" | "darkgrey" => 0xFFA9_A9A9,
        "whitesmoke" => 0xFFF5_F5F5,
        "lightblue" => 0xFFAD_D8E6,
        "skyblue" => 0xFF87_CEEB,
        "royalblue" => 0xFF41_69E1,
        "steelblue" => 0xFF46_82B4,
        "darkblue" => 0xFF00_008B,
        "darkgreen" => 0xFF00_6400,
        "darkred" => 0xFF8B_0000,
        "transparent" => 0,
        _ => return None,
    })
}

pub fn parse_color(v: &str) -> Option<Argb> {
    let v = v.trim().to_ascii_lowercase();
    if v.starts_with('#') {
        return crate::gfx::parse_hex(&v);
    }
    if let Some(args) = v.strip_prefix("rgba(").or_else(|| v.strip_prefix("rgb(")) {
        let args = args.trim_end_matches(')');
        let nums: Vec<f32> = args.split(|c| c == ',' || c == ' ' || c == '/').filter(|s| !s.is_empty()).map(|s| if let Some(p) = s.strip_suffix('%') { p.parse::<f32>().unwrap_or(0.0) * 2.55 } else { s.parse::<f32>().unwrap_or(0.0) }).collect();
        if nums.len() >= 3 {
            let a = if nums.len() >= 4 { if nums[3] <= 1.0 { nums[3] * 255.0 } else { nums[3] } } else { 255.0 };
            return Some(crate::gfx::rgba(nums[0].clamp(0.0, 255.0) as u8, nums[1].clamp(0.0, 255.0) as u8, nums[2].clamp(0.0, 255.0) as u8, a.clamp(0.0, 255.0) as u8));
        }
        return None;
    }
    named_color(&v)
}

fn parse_len(v: &str, font: f32, vw: f32) -> Option<Len> {
    let v = v.trim();
    if v == "auto" {
        return Some(Len::Auto);
    }
    if v == "0" {
        return Some(Len::Px(0.0));
    }
    let num = |suffix: &str| v.strip_suffix(suffix).and_then(|n| n.trim().parse::<f32>().ok());
    if let Some(n) = num("px") {
        return Some(Len::Px(n));
    }
    if let Some(n) = num("rem") {
        return Some(Len::Px(n * 16.0));
    }
    if let Some(n) = num("em") {
        return Some(Len::Px(n * font));
    }
    if let Some(n) = num("pt") {
        return Some(Len::Px(n * 1.333));
    }
    if let Some(n) = num("%") {
        return Some(Len::Pct(n));
    }
    if let Some(n) = num("vw") {
        return Some(Len::Px(n * vw / 100.0));
    }
    v.parse::<f32>().ok().map(Len::Px)
}

fn px_of(l: Len) -> f32 {
    match l {
        Len::Px(p) => p,
        _ => 0.0,
    }
}

fn sides(v: &str, font: f32, vw: f32) -> Option<[Len; 4]> {
    let p: Vec<Len> = v.split_whitespace().filter_map(|x| parse_len(x, font, vw)).collect();
    Some(match p.len() {
        1 => [p[0]; 4],
        2 => [p[0], p[1], p[0], p[1]],
        3 => [p[0], p[1], p[2], p[1]],
        4 => [p[0], p[1], p[2], p[3]],
        _ => return None,
    })
}

fn parse_tracks(v: &str, font: f32, vw: f32) -> Vec<Track> {
    let mut out = Vec::new();
    let one = |t: &str| -> Option<Track> {
        if let Some(n) = t.strip_suffix("fr") {
            return n.parse::<f32>().ok().map(|f| Track::Fr(f.max(0.0)));
        }
        if t == "auto" || t == "max-content" || t == "min-content" {
            return Some(Track::Auto);
        }
        if t.starts_with("minmax(") {
            let inner = &t[7..t.len().saturating_sub(1)];
            let (a, b) = inner.split_once(',')?;
            if b.trim().ends_with("fr") {
                return Some(match parse_len(a.trim(), font, vw) {
                    Some(Len::Px(p)) => Track::AutoFit(p),
                    _ => Track::Fr(1.0),
                });
            }
            return match parse_len(b.trim(), font, vw) {
                Some(Len::Px(p)) => Some(Track::Px(p)),
                _ => Some(Track::Auto),
            };
        }
        match parse_len(t, font, vw) {
            Some(Len::Px(p)) => Some(Track::Px(p)),
            Some(Len::Pct(p)) => Some(Track::Pct(p)),
            _ => None,
        }
    };
    // split on whitespace outside parentheses
    let mut toks: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut depth = 0;
    for ch in v.chars() {
        match ch {
            '(' => {
                depth += 1;
                cur.push(ch);
            }
            ')' => {
                depth -= 1;
                cur.push(ch);
            }
            c if c.is_whitespace() && depth == 0 => {
                if !cur.is_empty() {
                    toks.push(core::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        toks.push(cur);
    }
    for t in toks {
        if let Some(inner) = t.strip_prefix("repeat(").and_then(|r| r.strip_suffix(')')) {
            if let Some((n, body)) = inner.split_once(',') {
                let body = body.trim();
                let n = n.trim();
                let tr = one(body);
                if n == "auto-fit" || n == "auto-fill" {
                    if let Some(Track::AutoFit(m)) = tr {
                        out.push(Track::AutoFit(m));
                    } else if let Some(Track::Px(p)) = tr {
                        out.push(Track::AutoFit(p));
                    }
                } else if let (Ok(k), Some(tr)) = (n.parse::<usize>(), tr) {
                    for _ in 0..k.min(24) {
                        out.push(tr);
                    }
                } else if let Ok(k) = n.parse::<usize>() {
                    // repeat(n, a b c)
                    for _ in 0..k.min(24) {
                        let mut parts = Vec::new();
                        let mut c2 = String::new();
                        let mut d = 0;
                        for ch in body.chars() {
                            match ch {
                                '(' => { d += 1; c2.push(ch); }
                                ')' => { d -= 1; c2.push(ch); }
                                c if c.is_whitespace() && d == 0 => { if !c2.is_empty() { parts.push(core::mem::take(&mut c2)); } }
                                _ => c2.push(ch),
                            }
                        }
                        if !c2.is_empty() { parts.push(c2); }
                        for p in parts { if let Some(t) = one(&p) { out.push(t); } }
                    }
                }
            }
        } else if let Some(tr) = one(&t) {
            out.push(tr);
        }
    }
    out
}

pub fn apply_decl(s: &mut Style, name: &str, val: &str, parent: &Style, vw: f32) {
    let v = val.trim();
    let font = s.font_size;
    match name {
        "display" => {
            s.display = match v {
                "none" => Display::None,
                "inline" => Display::Inline,
                "inline-block" => Display::InlineBlock,
                "inline-flex" => Display::Flex,
                "flex" | "inline-flex-block" => Display::Flex,
                "grid" | "inline-grid" => Display::Grid,
                "list-item" => Display::ListItem,
                _ => Display::Block,
            }
        }
        "color" => {
            if let Some(c) = parse_color(v) {
                s.color = c;
            }
        }
        "background" | "background-color" => {
            // take the first colour-looking token
            for tok in v.split_whitespace() {
                if let Some(c) = parse_color(tok) {
                    s.bg = c;
                    break;
                }
            }
            if let Some(a) = v.find("rgb") {
                if let Some(c) = parse_color(&v[a..]) {
                    s.bg = c;
                }
            }
        }
        "font-size" => {
            let base = parent.font_size;
            let named = match v {
                "xx-small" => Some(9.0),
                "x-small" => Some(10.0),
                "small" => Some(13.0),
                "medium" => Some(16.0),
                "large" => Some(18.0),
                "x-large" => Some(24.0),
                "xx-large" => Some(32.0),
                "smaller" => Some(base * 0.83),
                "larger" => Some(base * 1.2),
                _ => None,
            };
            if let Some(n) = named {
                s.font_size = n;
            } else if let Some(Len::Px(p)) = parse_len(v, base, vw) {
                s.font_size = p.max(4.0);
            } else if let Some(Len::Pct(p)) = parse_len(v, base, vw) {
                s.font_size = base * p / 100.0;
            }
        }
        "font-weight" => s.bold = v == "bold" || v == "bolder" || v.parse::<u32>().map(|n| n >= 600).unwrap_or(false),
        "font-style" => s.italic = v == "italic" || v == "oblique",
        "text-decoration" | "text-decoration-line" => s.underline = v.contains("underline"),
        "text-align" => {
            s.text_align = match v {
                "center" => 1,
                "right" | "end" => 2,
                _ => 0,
            }
        }
        "line-height" => {
            if let Ok(n) = v.parse::<f32>() {
                s.line_height = n;
            } else if let Some(Len::Px(p)) = parse_len(v, s.font_size, vw) {
                s.line_height = p / s.font_size;
            }
        }
        "margin" => {
            if let Some(m) = sides(v, font, vw) {
                s.margin = m;
            }
        }
        "margin-top" => s.margin[0] = parse_len(v, font, vw).unwrap_or(Len::Auto),
        "margin-right" => s.margin[1] = parse_len(v, font, vw).unwrap_or(Len::Auto),
        "margin-bottom" => s.margin[2] = parse_len(v, font, vw).unwrap_or(Len::Auto),
        "margin-left" => s.margin[3] = parse_len(v, font, vw).unwrap_or(Len::Auto),
        "padding" => {
            if let Some(m) = sides(v, font, vw) {
                s.padding = [px_of(m[0]), px_of(m[1]), px_of(m[2]), px_of(m[3])];
            }
        }
        "padding-top" => s.padding[0] = px_of(parse_len(v, font, vw).unwrap_or(Len::Px(0.0))),
        "padding-right" => s.padding[1] = px_of(parse_len(v, font, vw).unwrap_or(Len::Px(0.0))),
        "padding-bottom" => s.padding[2] = px_of(parse_len(v, font, vw).unwrap_or(Len::Px(0.0))),
        "padding-left" => s.padding[3] = px_of(parse_len(v, font, vw).unwrap_or(Len::Px(0.0))),
        "border" | "border-top" | "border-bottom" | "border-left" | "border-right" => {
            let mut w = 0.0;
            let mut col = None;
            for tok in v.split_whitespace() {
                if let Some(Len::Px(p)) = parse_len(tok, font, vw) {
                    w = p;
                } else if matches!(tok, "thin") {
                    w = 1.0;
                } else if matches!(tok, "medium") {
                    w = 2.0;
                } else if matches!(tok, "thick") {
                    w = 4.0;
                } else if tok == "none" || tok == "hidden" {
                    w = 0.0;
                } else if let Some(c) = parse_color(tok) {
                    col = Some(c);
                } else if matches!(tok, "solid" | "dashed" | "dotted" | "double") && w == 0.0 {
                    w = 1.0;
                }
            }
            match name {
                "border" => s.border_w = [w; 4],
                "border-top" => s.border_w[0] = w,
                "border-right" => s.border_w[1] = w,
                "border-bottom" => s.border_w[2] = w,
                _ => s.border_w[3] = w,
            }
            if let Some(c) = col {
                s.border_color = c;
            }
        }
        "border-width" => {
            if let Some(m) = sides(v, font, vw) {
                s.border_w = [px_of(m[0]), px_of(m[1]), px_of(m[2]), px_of(m[3])];
            }
        }
        "border-color" => {
            if let Some(c) = parse_color(v) {
                s.border_color = c;
            }
        }
        "border-radius" => {
            if let Some(Len::Px(p)) = parse_len(v.split_whitespace().next().unwrap_or("0"), font, vw) {
                s.radius = p;
            } else if v.ends_with('%') {
                s.radius = 999.0;
            }
        }
        "width" => s.width = parse_len(v, font, vw).unwrap_or(Len::Auto),
        "height" => s.height = parse_len(v, font, vw).unwrap_or(Len::Auto),
        "max-width" => s.max_width = parse_len(v, font, vw).unwrap_or(Len::Auto),
        "min-height" => s.min_height = px_of(parse_len(v, font, vw).unwrap_or(Len::Px(0.0))),
        "flex-direction" => s.flex_row = !v.starts_with("column"),
        "justify-content" => {
            s.justify = match v {
                "center" => 1,
                "flex-end" | "end" => 2,
                "space-between" => 3,
                "space-around" | "space-evenly" => 4,
                _ => 0,
            }
        }
        "align-items" => {
            s.align_items = match v {
                "center" => 1,
                "flex-end" | "end" => 2,
                "flex-start" | "start" => 0,
                _ => 3,
            }
        }
        "gap" | "grid-gap" => {
            let mut it = v.split_whitespace();
            let a = px_of(parse_len(it.next().unwrap_or("0"), font, vw).unwrap_or(Len::Px(0.0)));
            let b = it.next().map(|t| px_of(parse_len(t, font, vw).unwrap_or(Len::Px(0.0)))).unwrap_or(a);
            s.gap = a;
            s.row_gap = a;
            s.col_gap = b;
        }
        "column-gap" | "grid-column-gap" => s.col_gap = px_of(parse_len(v, font, vw).unwrap_or(Len::Px(0.0))),
        "row-gap" | "grid-row-gap" => {
            s.row_gap = px_of(parse_len(v, font, vw).unwrap_or(Len::Px(0.0)));
            s.gap = s.row_gap;
        }
        "flex-wrap" => s.wrap = v == "wrap" || v == "wrap-reverse",
        "flex-flow" => {
            if v.contains("column") {
                s.flex_row = false;
            } else if v.contains("row") {
                s.flex_row = true;
            }
            s.wrap = v.contains("wrap") && !v.contains("nowrap");
        }
        "grid-template-columns" => s.cols = parse_tracks(v, font, vw),
        "grid-column" | "grid-column-start" => {
            let t = v.trim();
            s.span = if let Some(r) = t.strip_prefix("span ") {
                r.trim().parse::<usize>().unwrap_or(1).max(1)
            } else if t.contains("/") && t.contains("-1") {
                0
            } else if let Some((a, b)) = t.split_once('/') {
                let a = a.trim().parse::<i32>().unwrap_or(1);
                let b = b.trim().strip_prefix("span ").and_then(|x| x.trim().parse::<i32>().ok()).unwrap_or_else(|| b.trim().parse::<i32>().unwrap_or(a + 1) - a);
                b.max(1) as usize
            } else {
                1
            };
        }
        "flex" | "flex-grow" => s.grow = v.split_whitespace().next().and_then(|x| x.parse::<f32>().ok()).unwrap_or(if v == "auto" { 1.0 } else { 0.0 }),
        "white-space" => {
            s.pre = v.starts_with("pre");
            s.nowrap = v == "nowrap" || v == "pre";
        }
        "visibility" => s.visible = v != "hidden",
        "float" => s.float_right = v == "right",
        "opacity" => s.opacity = v.parse::<f32>().unwrap_or(1.0).clamp(0.0, 1.0),
        _ => {}
    }
}

pub fn ua_sheet() -> Vec<Rule> {
    parse_sheet(
        "html,body{display:block} head,script,style,title,meta,link,template,noscript{display:none}
         body{margin:8px} p{margin:12px 0} h1{font-size:32px;font-weight:bold;margin:21px 0} h2{font-size:24px;font-weight:bold;margin:19px 0}
         h3{font-size:19px;font-weight:bold;margin:18px 0} h4{font-weight:bold;margin:16px 0} h5{font-size:13px;font-weight:bold;margin:14px 0} h6{font-size:11px;font-weight:bold;margin:16px 0}
         b,strong,th{font-weight:bold} i,em,cite,var,dfn{font-style:italic} u,ins{text-decoration:underline}
         a{color:#2b5fd9;text-decoration:underline} small{font-size:13px} big{font-size:20px} sub,sup{font-size:12px}
         code,kbd,samp,tt{color:#9b2c5b} pre{display:block;white-space:pre;margin:12px 0;background:#f0f0f4;padding:8px;font-size:13px}
         blockquote{margin:12px 28px;padding-left:12px;border-left:3px solid #c0c0c8;color:#555}
         ul,ol{margin:12px 0;padding-left:28px} li{display:list-item} ol{list-style:decimal}
         hr{margin:8px 0;border-top:1px solid #b0b0b8;height:0} img{display:inline-block}
         div,section,article,header,footer,nav,main,aside,form,fieldset,figure,figcaption,details,summary,address,dl,dt,table,thead,tbody,tfoot,caption{display:block}
         dd{display:block;margin-left:28px} table{margin:8px 0} tr{display:flex} td,th{display:block;flex:1;padding:4px} th{text-align:center}
         button,input,select,textarea{display:inline-block} center{display:block;text-align:center} mark{background:#ffe97a}
         s,strike,del{text-decoration:line-through} legend{display:block;font-weight:bold}",
        0,
    )
}

/// Compute the style of element `n` given the parent's computed style.
type Vars = alloc::collections::BTreeMap<String, String>;

/// Replace every `var(--name[, fallback])` in `val` (nested, up to a fixed depth).
pub fn subst_vars(val: &str, vars: &Vars) -> String {
    let mut cur = val.to_string();
    for _ in 0..8 {
        let Some(p) = cur.find("var(") else { break };
        let b = cur.as_bytes();
        let mut depth = 0;
        let mut end = None;
        for (i, &ch) in b.iter().enumerate().skip(p + 3) {
            if ch == b'(' {
                depth += 1;
            } else if ch == b')' {
                depth -= 1;
                if depth == 0 {
                    end = Some(i);
                    break;
                }
            }
        }
        let Some(e) = end else { break };
        let inner = &cur[p + 4..e];
        let (name, fb) = match inner.find(',') {
            Some(c) => (inner[..c].trim(), Some(inner[c + 1..].trim())),
            None => (inner.trim(), None),
        };
        let rep = vars.get(name).cloned().or_else(|| fb.map(|f| f.to_string())).unwrap_or_default();
        cur = format!("{}{}{}", &cur[..p], rep, &cur[e + 1..]);
    }
    cur
}

pub fn compute_style(dom: &Dom, n: usize, parent: &Style, rules: &[&Rule], vw: f32) -> Style {
    let mut s = Style::inherit(parent);
    let tag = dom.tag(n).unwrap_or("");
    // matched rules ordered by (important, specificity, order)
    let mut matched: Vec<(&Rule, u32)> = Vec::new();
    for r in rules {
        if matches(dom, n, &r.sel) {
            matched.push((r, r.sel.spec));
        }
    }
    matched.sort_by_key(|(r, sp)| (*sp, r.order));
    // presentational attributes first (lowest priority)
    if let Some(c) = dom.attr(n, "color").filter(|_| tag == "font").and_then(parse_color) {
        s.color = c;
    }
    if let Some(c) = dom.attr(n, "bgcolor").and_then(parse_color) {
        s.bg = c;
    }
    if let Some(a) = dom.attr(n, "align") {
        s.text_align = match a {
            "center" => 1,
            "right" => 2,
            _ => 0,
        };
    }
    let inline: Vec<(String, String, bool)> = dom.attr(n, "style").map(parse_decls).unwrap_or_default();
    // custom properties first, so var() in any declaration of this element sees them
    let has_custom = matched.iter().any(|(r, _)| r.decls.iter().any(|d| d.0.starts_with("--"))) || inline.iter().any(|d| d.0.starts_with("--"));
    if has_custom {
        let mut m: Vars = (*s.vars).clone();
        for pass in 0..2 {
            for (r, _) in &matched {
                for (k, v, imp) in &r.decls {
                    if k.starts_with("--") && (*imp == (pass == 1)) {
                        let val = subst_vars(v, &m);
                        m.insert(k.clone(), val);
                    }
                }
            }
            for (k, v, imp) in &inline {
                if k.starts_with("--") && (*imp == (pass == 1)) {
                    let val = subst_vars(v, &m);
                    m.insert(k.clone(), val);
                }
            }
        }
        s.vars = alloc::rc::Rc::new(m);
    }
    let vars = s.vars.clone();
    let ap = |s: &mut Style, k: &str, v: &str| {
        if k.starts_with("--") {
            return;
        }
        if v.contains("var(") {
            let t = subst_vars(v, &vars);
            apply_decl(s, k, &t, parent, vw);
        } else {
            apply_decl(s, k, v, parent, vw);
        }
    };
    for (r, _) in &matched {
        for (k, v, imp) in &r.decls {
            if !*imp {
                ap(&mut s, k, v);
            }
        }
    }
    for (k, v, imp) in &inline {
        if !*imp {
            ap(&mut s, k, v);
        }
    }
    for (r, _) in &matched {
        for (k, v, imp) in &r.decls {
            if *imp {
                ap(&mut s, k, v);
            }
        }
    }
    for (k, v, imp) in &inline {
        if *imp {
            ap(&mut s, k, v);
        }
    }
    if tag == "ol" {
        s.list_ordered = true;
    } else if tag == "ul" {
        s.list_ordered = false;
    }
    if matches!(tag, "td" | "th") && dom.attr(n, "width").is_some() {
        if let Some(Len::Px(p)) = dom.attr(n, "width").and_then(|w| parse_len(w, 16.0, vw)) {
            s.width = Len::Px(p);
        }
    }
    s
}
