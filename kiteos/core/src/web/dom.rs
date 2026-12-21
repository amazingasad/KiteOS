//! DOM + forgiving HTML parser for the KiteOS browser.
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Debug)]
pub enum NodeKind {
    Element { tag: String, attrs: Vec<(String, String)> },
    Text(String),
    Comment,
}

#[derive(Clone, Debug)]
pub struct DNode {
    pub kind: NodeKind,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
}

#[derive(Default)]
pub struct Dom {
    pub nodes: Vec<DNode>,
    pub free: Vec<usize>,
}

pub const VOID: &[&str] = &["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"];

impl Dom {
    pub fn new() -> Dom {
        let mut d = Dom::default();
        d.nodes.push(DNode { kind: NodeKind::Element { tag: "#document".to_string(), attrs: Vec::new() }, parent: None, children: Vec::new() });
        d
    }
    pub fn root(&self) -> usize {
        0
    }
    pub fn add(&mut self, parent: usize, kind: NodeKind) -> usize {
        let n = DNode { kind, parent: Some(parent), children: Vec::new() };
        let id = if let Some(f) = self.free.pop() {
            self.nodes[f] = n;
            f
        } else {
            self.nodes.push(n);
            self.nodes.len() - 1
        };
        self.nodes[parent].children.push(id);
        id
    }
    pub fn detached(&mut self, kind: NodeKind) -> usize {
        self.nodes.push(DNode { kind, parent: None, children: Vec::new() });
        self.nodes.len() - 1
    }
    pub fn tag(&self, id: usize) -> Option<&str> {
        match &self.nodes[id].kind {
            NodeKind::Element { tag, .. } => Some(tag),
            _ => None,
        }
    }
    pub fn attr(&self, id: usize, name: &str) -> Option<&str> {
        match &self.nodes[id].kind {
            NodeKind::Element { attrs, .. } => attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str()),
            _ => None,
        }
    }
    pub fn set_attr(&mut self, id: usize, name: &str, val: &str) {
        if let NodeKind::Element { attrs, .. } = &mut self.nodes[id].kind {
            if let Some(a) = attrs.iter_mut().find(|(k, _)| k == name) {
                a.1 = val.to_string();
            } else {
                attrs.push((name.to_string(), val.to_string()));
            }
        }
    }
    pub fn remove_attr(&mut self, id: usize, name: &str) {
        if let NodeKind::Element { attrs, .. } = &mut self.nodes[id].kind {
            attrs.retain(|(k, _)| k != name);
        }
    }
    pub fn has_class(&self, id: usize, c: &str) -> bool {
        self.attr(id, "class").map(|v| v.split_whitespace().any(|x| x == c)).unwrap_or(false)
    }
    pub fn detach(&mut self, id: usize) {
        if let Some(p) = self.nodes[id].parent.take() {
            self.nodes[p].children.retain(|&c| c != id);
        }
    }
    pub fn append(&mut self, parent: usize, child: usize) {
        self.detach(child);
        self.nodes[child].parent = Some(parent);
        self.nodes[parent].children.push(child);
    }
    pub fn text_content(&self, id: usize) -> String {
        let mut s = String::new();
        self.collect_text(id, &mut s);
        s
    }
    fn collect_text(&self, id: usize, out: &mut String) {
        match &self.nodes[id].kind {
            NodeKind::Text(t) => out.push_str(t),
            NodeKind::Element { tag, .. } if tag == "script" || tag == "style" => {}
            _ => {
                for &c in &self.nodes[id].children {
                    self.collect_text(c, out);
                }
            }
        }
    }
    pub fn set_text(&mut self, id: usize, text: &str) {
        let kids: Vec<usize> = core::mem::take(&mut self.nodes[id].children);
        for k in kids {
            self.nodes[k].parent = None;
        }
        if !text.is_empty() {
            self.add(id, NodeKind::Text(text.to_string()));
        }
    }
    pub fn set_inner_html(&mut self, id: usize, html: &str) {
        let kids: Vec<usize> = core::mem::take(&mut self.nodes[id].children);
        for k in kids {
            self.nodes[k].parent = None;
        }
        parse_into(self, id, html);
    }
    pub fn inner_html(&self, id: usize) -> String {
        let mut s = String::new();
        for &c in &self.nodes[id].children {
            self.serialize(c, &mut s);
        }
        s
    }
    fn serialize(&self, id: usize, out: &mut String) {
        match &self.nodes[id].kind {
            NodeKind::Text(t) => out.push_str(&t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")),
            NodeKind::Comment => {}
            NodeKind::Element { tag, attrs } => {
                out.push('<');
                out.push_str(tag);
                for (k, v) in attrs {
                    out.push(' ');
                    out.push_str(k);
                    out.push_str("=\"");
                    out.push_str(&v.replace('"', "&quot;"));
                    out.push('"');
                }
                out.push('>');
                if !VOID.contains(&tag.as_str()) {
                    for &c in &self.nodes[id].children {
                        self.serialize(c, out);
                    }
                    out.push_str("</");
                    out.push_str(tag);
                    out.push('>');
                }
            }
        }
    }
    pub fn find_tag(&self, from: usize, tag: &str) -> Option<usize> {
        if self.tag(from) == Some(tag) {
            return Some(from);
        }
        for &c in &self.nodes[from].children {
            if let Some(f) = self.find_tag(c, tag) {
                return Some(f);
            }
        }
        None
    }
    pub fn find_id(&self, from: usize, id: &str) -> Option<usize> {
        if self.attr(from, "id") == Some(id) {
            return Some(from);
        }
        for &c in &self.nodes[from].children {
            if let Some(f) = self.find_id(c, id) {
                return Some(f);
            }
        }
        None
    }
    pub fn descendants(&self, from: usize, out: &mut Vec<usize>) {
        for &c in &self.nodes[from].children {
            out.push(c);
            self.descendants(c, out);
        }
    }
    pub fn is_ancestor(&self, anc: usize, mut n: usize) -> bool {
        loop {
            if n == anc {
                return true;
            }
            match self.nodes[n].parent {
                Some(p) => n = p,
                None => return false,
            }
        }
    }
}

pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '&' {
            if let Some(end) = c[i + 1..].iter().take(10).position(|&x| x == ';') {
                let name: String = c[i + 1..i + 1 + end].iter().collect();
                let rep: Option<char> = match name.as_str() {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" => Some(' '),
                    "copy" => Some('c'),
                    "reg" => Some('R'),
                    "hellip" => Some('.'),
                    "mdash" | "ndash" => Some('-'),
                    "lsquo" | "rsquo" => Some('\''),
                    "ldquo" | "rdquo" => Some('"'),
                    "bull" => Some('*'),
                    "middot" => Some('.'),
                    "laquo" => Some('<'),
                    "raquo" => Some('>'),
                    n if n.starts_with("#x") || n.starts_with("#X") => u32::from_str_radix(&n[2..], 16).ok().and_then(char::from_u32),
                    n if n.starts_with('#') => n[1..].parse::<u32>().ok().and_then(char::from_u32),
                    _ => None,
                };
                if let Some(r) = rep {
                    out.push(r);
                    i += end + 2;
                    continue;
                }
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

fn closes_p(tag: &str) -> bool {
    matches!(tag, "p" | "div" | "ul" | "ol" | "li" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "table" | "pre" | "form" | "section" | "article" | "header" | "footer" | "nav" | "blockquote" | "hr" | "dl" | "dt" | "dd" | "main" | "aside" | "fieldset")
}

pub fn parse_into(dom: &mut Dom, root: usize, html: &str) {
    let c: Vec<char> = html.chars().collect();
    let mut i = 0;
    let mut stack: Vec<usize> = alloc::vec![root];
    let mut text = String::new();
    let flush = |dom: &mut Dom, stack: &Vec<usize>, text: &mut String| {
        if !text.is_empty() {
            let t = decode_entities(text);
            let parent = *stack.last().unwrap();
            dom.add(parent, NodeKind::Text(t));
            text.clear();
        }
    };
    while i < c.len() {
        if c[i] != '<' {
            text.push(c[i]);
            i += 1;
            continue;
        }
        // comment
        if c[i..].starts_with(&['<', '!', '-', '-']) {
            flush(dom, &stack, &mut text);
            let mut j = i + 4;
            while j + 2 < c.len() && !(c[j] == '-' && c[j + 1] == '-' && c[j + 2] == '>') {
                j += 1;
            }
            i = (j + 3).min(c.len());
            continue;
        }
        if i + 1 < c.len() && (c[i + 1] == '!' || c[i + 1] == '?') {
            while i < c.len() && c[i] != '>' {
                i += 1;
            }
            i += 1;
            continue;
        }
        // closing tag
        if i + 1 < c.len() && c[i + 1] == '/' {
            flush(dom, &stack, &mut text);
            let mut j = i + 2;
            let mut name = String::new();
            while j < c.len() && c[j] != '>' {
                if !c[j].is_whitespace() {
                    name.push(c[j].to_ascii_lowercase());
                }
                j += 1;
            }
            i = j + 1;
            // pop to matching open element if present
            if let Some(pos) = stack.iter().rposition(|&n| dom.tag(n) == Some(name.as_str())) {
                if pos > 0 {
                    stack.truncate(pos);
                }
            }
            continue;
        }
        // opening tag
        if i + 1 < c.len() && (c[i + 1].is_ascii_alphabetic()) {
            flush(dom, &stack, &mut text);
            let mut j = i + 1;
            let mut name = String::new();
            while j < c.len() && !c[j].is_whitespace() && c[j] != '>' && c[j] != '/' {
                name.push(c[j].to_ascii_lowercase());
                j += 1;
            }
            let mut attrs: Vec<(String, String)> = Vec::new();
            let mut self_close = false;
            loop {
                while j < c.len() && c[j].is_whitespace() {
                    j += 1;
                }
                if j >= c.len() {
                    break;
                }
                if c[j] == '>' {
                    j += 1;
                    break;
                }
                if c[j] == '/' {
                    self_close = true;
                    j += 1;
                    continue;
                }
                let mut an = String::new();
                while j < c.len() && !c[j].is_whitespace() && c[j] != '=' && c[j] != '>' && c[j] != '/' {
                    an.push(c[j].to_ascii_lowercase());
                    j += 1;
                }
                while j < c.len() && c[j].is_whitespace() {
                    j += 1;
                }
                let mut av = String::new();
                if j < c.len() && c[j] == '=' {
                    j += 1;
                    while j < c.len() && c[j].is_whitespace() {
                        j += 1;
                    }
                    if j < c.len() && (c[j] == '"' || c[j] == '\'') {
                        let q = c[j];
                        j += 1;
                        while j < c.len() && c[j] != q {
                            av.push(c[j]);
                            j += 1;
                        }
                        j += 1;
                    } else {
                        while j < c.len() && !c[j].is_whitespace() && c[j] != '>' {
                            av.push(c[j]);
                            j += 1;
                        }
                    }
                }
                if !an.is_empty() {
                    attrs.push((an, decode_entities(&av)));
                }
            }
            i = j;
            // implied end tags
            if closes_p(&name) {
                if let Some(&top) = stack.last() {
                    if dom.tag(top) == Some("p") && stack.len() > 1 {
                        stack.pop();
                    }
                }
            }
            if name == "li" {
                if let Some(pos) = stack.iter().rposition(|&n| matches!(dom.tag(n), Some("li") | Some("ul") | Some("ol"))) {
                    if dom.tag(stack[pos]) == Some("li") {
                        stack.truncate(pos);
                    }
                }
            }
            if matches!(name.as_str(), "td" | "th") {
                if let Some(pos) = stack.iter().rposition(|&n| matches!(dom.tag(n), Some("td") | Some("th") | Some("tr") | Some("table"))) {
                    if matches!(dom.tag(stack[pos]), Some("td") | Some("th")) {
                        stack.truncate(pos);
                    }
                }
            }
            if name == "tr" {
                if let Some(pos) = stack.iter().rposition(|&n| matches!(dom.tag(n), Some("tr") | Some("table"))) {
                    if dom.tag(stack[pos]) == Some("tr") {
                        stack.truncate(pos);
                    }
                }
            }
            let parent = *stack.last().unwrap();
            let id = dom.add(parent, NodeKind::Element { tag: name.clone(), attrs });
            if VOID.contains(&name.as_str()) || self_close {
                continue;
            }
            if name == "script" || name == "style" || name == "textarea" || name == "title" {
                // raw text until </name>
                let close: Vec<char> = alloc::format!("</{}", name).chars().collect();
                let mut k = i;
                while k < c.len() {
                    if c[k] == '<' && c.len() >= k + close.len() && c[k..k + close.len()].iter().zip(close.iter()).all(|(a, b)| a.to_ascii_lowercase() == *b) {
                        break;
                    }
                    k += 1;
                }
                let raw: String = c[i..k.min(c.len())].iter().collect();
                if !raw.is_empty() {
                    let t = if name == "script" || name == "style" { raw } else { decode_entities(&raw) };
                    dom.add(id, NodeKind::Text(t));
                }
                while k < c.len() && c[k] != '>' {
                    k += 1;
                }
                i = (k + 1).min(c.len());
                continue;
            }
            stack.push(id);
            continue;
        }
        text.push('<');
        i += 1;
    }
    flush(dom, &stack, &mut text);
}

pub fn parse_document(html: &str) -> Dom {
    let mut d = Dom::new();
    parse_into(&mut d, 0, html);
    d
}
