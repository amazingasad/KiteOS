//! KiteOS browser engine: HTML5-subset parser, CSS cascade, flow/inline/flex layout, painter,
//! form controls, link/form navigation and a DOM-lite JavaScript binding on top of KiteScript.
pub mod css;
pub mod dom;
pub mod layout;

use crate::gfx::*;
use crate::image::ImageCache;
use crate::input::Key;
use crate::math::*;
use crate::script::{Interp, Res, Value};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::RefCell;
use css::*;
use dom::*;
use layout::*;

pub const WINDOW: usize = usize::MAX;

#[derive(Clone, Debug)]
pub struct Nav {
    pub url: String,
    pub method: String,
    pub body: Vec<u8>,
}

struct Timer {
    id: u32,
    at: u64,
    every: Option<u64>,
    f: Value,
    args: Vec<Value>,
}

#[derive(Default)]
struct JsState {
    listeners: Vec<(usize, String, Value, bool)>,
    timers: Vec<Timer>,
    next_timer: u32,
    dirty: bool,
    wrappers: BTreeMap<usize, Value>,
    nav: Option<Nav>,
    alerts: Vec<String>,
    storage: BTreeMap<String, String>,
    now: u64,
    prevent: bool,
    stop: bool,
    rects: BTreeMap<usize, (f32, f32, f32, f32)>,
    url: String,
    vw: f32,
    vh: f32,
    scroll_to: Option<usize>,
    focus_req: Option<usize>,
    fetches: Vec<FetchReq>,
    fetch_wait: BTreeMap<u32, Value>,
    next_fetch: u32,
    cookies: BTreeMap<String, String>,
    cookie_out: Vec<String>,
    storage_dirty: bool,
    session: BTreeMap<String, String>,
    origin: String,
    perms: Vec<(u32, String)>,
    perm_wait: BTreeMap<u32, Value>,
    next_perm: u32,
}

/// A `fetch()` the page script issued; the host performs it and answers with `Page::provide_fetch`.
#[derive(Clone, Debug)]
pub struct FetchReq {
    pub id: u32,
    pub url: String,
    pub method: String,
    pub body: Vec<u8>,
    pub headers: Vec<(String, String)>,
}

/// Raw response handed back by the host for a `fetch()`.
pub struct FetchRes {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub url: String,
}

/// Site-data isolation key: scheme://host[:port] for network pages, "local" for kite:/file: pages.
pub fn origin_of(url: &str) -> String {
    for sch in ["http://", "https://"] {
        if let Some(rest) = url.strip_prefix(sch) {
            let end = rest.find(|c| c == '/' || c == '?' || c == '#').unwrap_or(rest.len());
            return format!("{}{}", sch, rest[..end].to_ascii_lowercase());
        }
    }
    "local".to_string()
}
/// Host part used for the cookie jar.
pub fn host_of(url: &str) -> String {
    let o = origin_of(url);
    let h = o.split("://").nth(1).unwrap_or("");
    h.split(':').next().unwrap_or("").to_string()
}

#[derive(Clone)]
struct Ctx {
    dom: Rc<RefCell<Dom>>,
    js: Rc<RefCell<JsState>>,
}

enum SheetSrc {
    Inline(String),
    Link(String),
}
enum ScriptSrc {
    Inline(String),
    Link(String),
}

pub struct TapResult {
    pub nav: Option<Nav>,
    pub focus_input: bool,
    pub handled: bool,
}

pub struct Page {
    ctx: Ctx,
    interp: Interp,
    pub url: String,
    pub title: String,
    pub vw: f32,
    pub vh: f32,
    pub scroll: f32,
    pub vel: f32,
    pub dragging: bool,
    pub doc_h: f32,
    items: Vec<Item>,
    ua: Vec<Rule>,
    author: Vec<Rule>,
    sheets: Vec<SheetSrc>,
    scripts: Vec<ScriptSrc>,
    resources: BTreeMap<String, Option<Vec<u8>>>,
    requested: Vec<String>,
    img_sizes: BTreeMap<String, Option<(f32, f32)>>,
    wanted_imgs: Vec<String>,
    scripts_run: bool,
    pub focus: Option<usize>,
    dirty: bool,
    pub loading: bool,
    pub log: Vec<String>,
}

fn kebab(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        if c.is_ascii_uppercase() {
            o.push('-');
            o.push(c.to_ascii_lowercase());
        } else {
            o.push(c);
        }
    }
    o
}

fn url_encode(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            b' ' => o.push('+'),
            _ => o.push_str(&format!("%{:02X}", b)),
        }
    }
    o
}

fn clone_subtree(d: &mut Dom, id: usize, deep: bool) -> usize {
    let kind = d.nodes[id].kind.clone();
    let n = d.detached(kind);
    if deep {
        let kids = d.nodes[id].children.clone();
        for k in kids {
            let c = clone_subtree(d, k, true);
            d.append(n, c);
        }
    }
    n
}

fn query_all(d: &Dom, root: usize, sel: &str) -> Vec<usize> {
    let sels: Vec<Selector> = sel.split(',').filter_map(|s| parse_selector(s.trim())).collect();
    let mut all = Vec::new();
    d.descendants(root, &mut all);
    all.into_iter().filter(|&n| d.tag(n).is_some() && sels.iter().any(|s| matches(d, n, s))).collect()
}

// ------------------------------------------------------------------------- JS bindings
fn arg(a: &[Value], i: usize) -> Value {
    a.get(i).cloned().unwrap_or(Value::Undef)
}

fn wrap(ctx: &Ctx, id: usize) -> Value {
    if let Some(w) = ctx.js.borrow().wrappers.get(&id) {
        return w.clone();
    }
    let o = Value::new_obj();
    let ov = Value::Obj(o.clone());
    let mut m = o.borrow_mut();
    m.insert("__node".into(), Value::Num(id as f64));
    {
        let c = ctx.clone();
        m.insert(
            "__get".into(),
            Value::native(move |_, _, a| Ok(el_get(&c, id, &arg(a, 0).to_str()))),
        );
        let c = ctx.clone();
        m.insert(
            "__set".into(),
            Value::native(move |it, _, a| {
                el_set(&c, it, id, &arg(a, 0).to_str(), arg(a, 1));
                Ok(Value::Undef)
            }),
        );
    }
    macro_rules! method {
        ($name:expr, $body:expr) => {{
            let c = ctx.clone();
            let f: Rc<dyn Fn(&mut Interp, &Value, &[Value]) -> Res> = Rc::new(move |it, this, a| {
                let f2: &dyn Fn(&Ctx, &mut Interp, &Value, &[Value]) -> Res = &$body;
                f2(&c, it, this, a)
            });
            m.insert($name.into(), Value::Native(f));
        }};
    }
    method!("getAttribute", |c: &Ctx, _: &mut Interp, _: &Value, a: &[Value]| Ok(c.dom.borrow().attr(id, &arg(a, 0).to_str()).map(Value::str).unwrap_or(Value::Null)));
    method!("setAttribute", |c: &Ctx, _: &mut Interp, _: &Value, a: &[Value]| {
        c.dom.borrow_mut().set_attr(id, &arg(a, 0).to_str(), &arg(a, 1).to_str());
        c.js.borrow_mut().dirty = true;
        Ok(Value::Undef)
    });
    method!("removeAttribute", |c: &Ctx, _: &mut Interp, _: &Value, a: &[Value]| {
        c.dom.borrow_mut().remove_attr(id, &arg(a, 0).to_str());
        c.js.borrow_mut().dirty = true;
        Ok(Value::Undef)
    });
    method!("hasAttribute", |c: &Ctx, _: &mut Interp, _: &Value, a: &[Value]| Ok(Value::Bool(c.dom.borrow().attr(id, &arg(a, 0).to_str()).is_some())));
    method!("appendChild", |c: &Ctx, _: &mut Interp, _: &Value, a: &[Value]| {
        if let Some(ch) = node_of(&arg(a, 0)) {
            if !c.dom.borrow().is_ancestor(ch, id) {
                c.dom.borrow_mut().append(id, ch);
                c.js.borrow_mut().dirty = true;
            }
        }
        Ok(arg(a, 0))
    });
    method!("removeChild", |c: &Ctx, _: &mut Interp, _: &Value, a: &[Value]| {
        if let Some(ch) = node_of(&arg(a, 0)) {
            c.dom.borrow_mut().detach(ch);
            c.js.borrow_mut().dirty = true;
        }
        Ok(arg(a, 0))
    });
    method!("insertBefore", |c: &Ctx, _: &mut Interp, _: &Value, a: &[Value]| {
        if let Some(ch) = node_of(&arg(a, 0)) {
            let mut d = c.dom.borrow_mut();
            d.detach(ch);
            d.nodes[ch].parent = Some(id);
            let pos = node_of(&arg(a, 1)).and_then(|r| d.nodes[id].children.iter().position(|&x| x == r));
            match pos {
                Some(p) => d.nodes[id].children.insert(p, ch),
                None => d.nodes[id].children.push(ch),
            }
            c.js.borrow_mut().dirty = true;
        }
        Ok(arg(a, 0))
    });
    method!("remove", |c: &Ctx, _: &mut Interp, _: &Value, _: &[Value]| {
        c.dom.borrow_mut().detach(id);
        c.js.borrow_mut().dirty = true;
        Ok(Value::Undef)
    });
    method!("cloneNode", |c: &Ctx, _: &mut Interp, _: &Value, a: &[Value]| {
        let n = clone_subtree(&mut c.dom.borrow_mut(), id, arg(a, 0).truthy());
        Ok(wrap(c, n))
    });
    method!("addEventListener", |c: &Ctx, _: &mut Interp, _: &Value, a: &[Value]| {
        if arg(a, 1).is_callable() {
            c.js.borrow_mut().listeners.push((id, arg(a, 0).to_str(), arg(a, 1), false));
        }
        Ok(Value::Undef)
    });
    method!("removeEventListener", |c: &Ctx, _: &mut Interp, _: &Value, a: &[Value]| {
        let ev = arg(a, 0).to_str();
        let f = arg(a, 1);
        c.js.borrow_mut().listeners.retain(|(n, e, h, _)| !(*n == id && *e == ev && crate::script::strict_eq(h, &f)));
        Ok(Value::Undef)
    });
    method!("querySelector", |c: &Ctx, _: &mut Interp, _: &Value, a: &[Value]| {
        let r = query_all(&c.dom.borrow(), id, &arg(a, 0).to_str());
        Ok(r.first().map(|&n| wrap(c, n)).unwrap_or(Value::Null))
    });
    method!("querySelectorAll", |c: &Ctx, _: &mut Interp, _: &Value, a: &[Value]| {
        let r = query_all(&c.dom.borrow(), id, &arg(a, 0).to_str());
        Ok(Value::arr(r.into_iter().map(|n| wrap(c, n)).collect()))
    });
    method!("getElementsByTagName", |c: &Ctx, _: &mut Interp, _: &Value, a: &[Value]| {
        let t = arg(a, 0).to_str().to_ascii_lowercase();
        let r = query_all(&c.dom.borrow(), id, if t == "*" { "*" } else { &t });
        Ok(Value::arr(r.into_iter().map(|n| wrap(c, n)).collect()))
    });
    method!("closest", |c: &Ctx, _: &mut Interp, _: &Value, a: &[Value]| {
        let sels: Vec<Selector> = arg(a, 0).to_str().split(',').filter_map(|s| parse_selector(s.trim())).collect();
        let d = c.dom.borrow();
        let mut cur = Some(id);
        while let Some(n) = cur {
            if d.tag(n).is_some() && sels.iter().any(|s| matches(&d, n, s)) {
                drop(d);
                return Ok(wrap(c, n));
            }
            cur = d.nodes[n].parent;
        }
        Ok(Value::Null)
    });
    method!("matches", |c: &Ctx, _: &mut Interp, _: &Value, a: &[Value]| {
        let d = c.dom.borrow();
        Ok(Value::Bool(arg(a, 0).to_str().split(',').filter_map(|s| parse_selector(s.trim())).any(|s| matches(&d, id, &s))))
    });
    method!("click", |c: &Ctx, it: &mut Interp, _: &Value, _: &[Value]| {
        dispatch(c, it, id, "click", &[]);
        Ok(Value::Undef)
    });
    method!("focus", |c: &Ctx, it: &mut Interp, _: &Value, _: &[Value]| {
        c.js.borrow_mut().focus_req = Some(id);
        dispatch(c, it, id, "focus", &[]);
        Ok(Value::Undef)
    });
    method!("blur", |_: &Ctx, _: &mut Interp, _: &Value, _: &[Value]| Ok(Value::Undef));
    method!("scrollIntoView", |c: &Ctx, _: &mut Interp, _: &Value, _: &[Value]| {
        c.js.borrow_mut().scroll_to = Some(id);
        Ok(Value::Undef)
    });
    method!("getBoundingClientRect", |c: &Ctx, _: &mut Interp, _: &Value, _: &[Value]| {
        let r = c.js.borrow().rects.get(&id).cloned().unwrap_or((0.0, 0.0, 0.0, 0.0));
        Ok(Value::obj_from(alloc::vec![
            ("x", Value::Num(r.0 as f64)),
            ("y", Value::Num(r.1 as f64)),
            ("left", Value::Num(r.0 as f64)),
            ("top", Value::Num(r.1 as f64)),
            ("width", Value::Num(r.2 as f64)),
            ("height", Value::Num(r.3 as f64)),
            ("right", Value::Num((r.0 + r.2) as f64)),
            ("bottom", Value::Num((r.1 + r.3) as f64)),
        ]))
    });
    method!("contains", |c: &Ctx, _: &mut Interp, _: &Value, a: &[Value]| Ok(Value::Bool(node_of(&arg(a, 0)).map(|n| c.dom.borrow().is_ancestor(id, n)).unwrap_or(false))));
    drop(m);
    ctx.js.borrow_mut().wrappers.insert(id, ov.clone());
    ov
}

fn node_of(v: &Value) -> Option<usize> {
    match v.get("__node") {
        Value::Num(n) => Some(n as usize),
        _ => None,
    }
}

fn el_get(c: &Ctx, id: usize, key: &str) -> Value {
    let d = c.dom.borrow();
    let tag = d.tag(id).unwrap_or("").to_string();
    let attr = |n: &str| d.attr(id, n).map(Value::str).unwrap_or(Value::str(""));
    match key {
        "tagName" | "nodeName" => Value::string(tag.to_ascii_uppercase()),
        "nodeType" => Value::Num(if matches!(d.nodes[id].kind, NodeKind::Text(_)) { 3.0 } else { 1.0 }),
        "id" => attr("id"),
        "className" => attr("class"),
        "innerHTML" => Value::string(d.inner_html(id)),
        "textContent" | "innerText" => Value::string(d.text_content(id)),
        "value" => match tag.as_str() {
            "textarea" => Value::string(d.text_content(id)),
            "select" => {
                let mut opts = Vec::new();
                d.descendants(id, &mut opts);
                let opts: Vec<usize> = opts.into_iter().filter(|&o| d.tag(o) == Some("option")).collect();
                let sel = opts.iter().find(|&&o| d.attr(o, "selected").is_some()).or(opts.first());
                match sel {
                    Some(&o) => Value::string(d.attr(o, "value").map(|s| s.to_string()).unwrap_or_else(|| d.text_content(o).trim().to_string())),
                    None => Value::str(""),
                }
            }
            _ => attr("value"),
        },
        "checked" => Value::Bool(d.attr(id, "checked").is_some()),
        "disabled" => Value::Bool(d.attr(id, "disabled").is_some()),
        "href" | "src" | "name" | "type" | "placeholder" | "title" | "alt" | "action" | "method" | "for" => attr(key),
        "parentNode" | "parentElement" => match d.nodes[id].parent {
            Some(p) => {
                drop(d);
                wrap(c, p)
            }
            None => Value::Null,
        },
        "children" | "childNodes" => {
            let kids: Vec<usize> = d.nodes[id].children.iter().copied().filter(|&k| key == "childNodes" || d.tag(k).is_some()).collect();
            drop(d);
            Value::arr(kids.into_iter().map(|k| wrap(c, k)).collect())
        }
        "firstChild" | "firstElementChild" | "lastChild" | "lastElementChild" => {
            let els: Vec<usize> = d.nodes[id].children.iter().copied().filter(|&k| key.contains("Child") && !key.contains("Element") || d.tag(k).is_some()).collect();
            let pick = if key.starts_with("first") { els.first() } else { els.last() };
            match pick.copied() {
                Some(k) => {
                    drop(d);
                    wrap(c, k)
                }
                None => Value::Null,
            }
        }
        "nextSibling" | "nextElementSibling" | "previousSibling" | "previousElementSibling" => {
            let Some(p) = d.nodes[id].parent else { return Value::Null };
            let sibs: Vec<usize> = d.nodes[p].children.iter().copied().filter(|&k| !key.contains("Element") || d.tag(k).is_some()).collect();
            let pos = sibs.iter().position(|&k| k == id);
            let tgt = pos.and_then(|i| if key.starts_with("next") { sibs.get(i + 1).copied() } else if i > 0 { Some(sibs[i - 1]) } else { None });
            match tgt {
                Some(k) => {
                    drop(d);
                    wrap(c, k)
                }
                None => Value::Null,
            }
        }
        "style" => {
            drop(d);
            style_obj(c, id)
        }
        "classList" => {
            drop(d);
            class_list(c, id)
        }
        "dataset" => {
            drop(d);
            dataset_obj(c, id)
        }
        "offsetWidth" | "clientWidth" => Value::Num(c.js.borrow().rects.get(&id).map(|r| r.2).unwrap_or(0.0) as f64),
        "offsetHeight" | "clientHeight" => Value::Num(c.js.borrow().rects.get(&id).map(|r| r.3).unwrap_or(0.0) as f64),
        "offsetTop" => Value::Num(c.js.borrow().rects.get(&id).map(|r| r.1).unwrap_or(0.0) as f64),
        "offsetLeft" => Value::Num(c.js.borrow().rects.get(&id).map(|r| r.0).unwrap_or(0.0) as f64),
        _ => Value::Undef,
    }
}

fn el_set(c: &Ctx, it: &mut Interp, id: usize, key: &str, v: Value) {
    let _ = it;
    let mut d = c.dom.borrow_mut();
    c.js.borrow_mut().dirty = true;
    match key {
        "id" => d.set_attr(id, "id", &v.to_str()),
        "className" => d.set_attr(id, "class", &v.to_str()),
        "innerHTML" => d.set_inner_html(id, &v.to_str()),
        "textContent" | "innerText" => d.set_text(id, &v.to_str()),
        "value" => {
            if d.tag(id) == Some("textarea") {
                d.set_text(id, &v.to_str());
            } else if d.tag(id) == Some("select") {
                let want = v.to_str();
                let mut opts = Vec::new();
                d.descendants(id, &mut opts);
                let opts: Vec<usize> = opts.into_iter().filter(|&o| d.tag(o) == Some("option")).collect();
                for o in opts {
                    let ov = d.attr(o, "value").map(|s| s.to_string()).unwrap_or_else(|| d.text_content(o).trim().to_string());
                    if ov == want {
                        d.set_attr(o, "selected", "");
                    } else {
                        d.remove_attr(o, "selected");
                    }
                }
            } else {
                d.set_attr(id, "value", &v.to_str());
            }
        }
        "checked" | "disabled" => {
            if v.truthy() {
                d.set_attr(id, key, "");
            } else {
                d.remove_attr(id, key);
            }
        }
        "href" | "src" | "name" | "type" | "placeholder" | "title" | "alt" | "action" | "method" | "for" => d.set_attr(id, key, &v.to_str()),
        k if k.starts_with("on") && v.is_callable() => {
            let ev = k[2..].to_string();
            drop(d);
            let mut js = c.js.borrow_mut();
            js.listeners.retain(|(n, e, _, prop)| !(*n == id && *e == ev && *prop));
            js.listeners.push((id, ev, v, true));
        }
        _ => {}
    }
}

fn style_obj(c: &Ctx, id: usize) -> Value {
    let o = Value::new_obj();
    let c1 = c.clone();
    o.borrow_mut().insert(
        "__get".into(),
        Value::native(move |_, _, a| {
            let name = kebab(&arg(a, 0).to_str());
            let d = c1.dom.borrow();
            let decls = parse_decls(d.attr(id, "style").unwrap_or(""));
            Ok(decls.iter().rev().find(|(k, _, _)| *k == name).map(|(_, v, _)| Value::str(v)).unwrap_or(Value::str("")))
        }),
    );
    let c2 = c.clone();
    o.borrow_mut().insert(
        "__set".into(),
        Value::native(move |_, _, a| {
            let name = kebab(&arg(a, 0).to_str());
            let val = arg(a, 1).to_str();
            let mut d = c2.dom.borrow_mut();
            let mut decls = parse_decls(d.attr(id, "style").unwrap_or(""));
            decls.retain(|(k, _, _)| *k != name);
            if !val.is_empty() {
                decls.push((name, val, false));
            }
            let s: String = decls.iter().map(|(k, v, _)| format!("{}:{};", k, v)).collect();
            d.set_attr(id, "style", &s);
            c2.js.borrow_mut().dirty = true;
            Ok(Value::Undef)
        }),
    );
    let c3 = c.clone();
    o.borrow_mut().insert(
        "setProperty".into(),
        Value::native(move |_, _, a| {
            let name = arg(a, 0).to_str();
            let val = arg(a, 1).to_str();
            let mut d = c3.dom.borrow_mut();
            let mut decls = parse_decls(d.attr(id, "style").unwrap_or(""));
            decls.retain(|(k, _, _)| *k != name);
            decls.push((name, val, false));
            let s: String = decls.iter().map(|(k, v, _)| format!("{}:{};", k, v)).collect();
            d.set_attr(id, "style", &s);
            c3.js.borrow_mut().dirty = true;
            Ok(Value::Undef)
        }),
    );
    Value::Obj(o)
}

fn class_list(c: &Ctx, id: usize) -> Value {
    let o = Value::new_obj();
    let mk = |name: &str, c: &Ctx, f: fn(&mut Vec<String>, &str, Option<bool>) -> bool| {
        let c = c.clone();
        (
            name.to_string(),
            Value::native(move |_, _, a| {
                let cls = arg(a, 0).to_str();
                let force = a.get(1).map(|v| v.truthy());
                let mut d = c.dom.borrow_mut();
                let mut list: Vec<String> = d.attr(id, "class").unwrap_or("").split_whitespace().map(|s| s.to_string()).collect();
                let r = f(&mut list, &cls, force);
                d.set_attr(id, "class", &list.join(" "));
                c.js.borrow_mut().dirty = true;
                Ok(Value::Bool(r))
            }),
        )
    };
    for (k, v) in [
        mk("add", c, |l, c, _| {
            if !l.iter().any(|x| x == c) {
                l.push(c.to_string());
            }
            true
        }),
        mk("remove", c, |l, c, _| {
            l.retain(|x| x != c);
            false
        }),
        mk("toggle", c, |l, c, force| {
            let has = l.iter().any(|x| x == c);
            let want = force.unwrap_or(!has);
            if want && !has {
                l.push(c.to_string());
            } else if !want {
                l.retain(|x| x != c);
            }
            want
        }),
    ] {
        o.borrow_mut().insert(k, v);
    }
    let c2 = c.clone();
    o.borrow_mut().insert("contains".into(), Value::native(move |_, _, a| Ok(Value::Bool(c2.dom.borrow().has_class(id, &arg(a, 0).to_str())))));
    Value::Obj(o)
}

fn dataset_obj(c: &Ctx, id: usize) -> Value {
    let o = Value::new_obj();
    let c1 = c.clone();
    o.borrow_mut().insert("__get".into(), Value::native(move |_, _, a| Ok(c1.dom.borrow().attr(id, &format!("data-{}", kebab(&arg(a, 0).to_str()))).map(Value::str).unwrap_or(Value::Undef))));
    let c2 = c.clone();
    o.borrow_mut().insert(
        "__set".into(),
        Value::native(move |_, _, a| {
            c2.dom.borrow_mut().set_attr(id, &format!("data-{}", kebab(&arg(a, 0).to_str())), &arg(a, 1).to_str());
            Ok(Value::Undef)
        }),
    );
    Value::Obj(o)
}

/// Dispatch a DOM event with bubbling. Returns true if preventDefault() was called.
fn dispatch(c: &Ctx, it: &mut Interp, target: usize, name: &str, props: &[(&str, Value)]) -> bool {
    {
        let mut js = c.js.borrow_mut();
        js.prevent = false;
        js.stop = false;
    }
    let ev = Value::new_obj();
    {
        let mut e = ev.borrow_mut();
        e.insert("type".into(), Value::str(name));
        e.insert("target".into(), wrap(c, target));
        e.insert("bubbles".into(), Value::Bool(true));
        for (k, v) in props {
            e.insert(k.to_string(), v.clone());
        }
        let c1 = c.clone();
        e.insert("preventDefault".into(), Value::native(move |_, _, _| {
            c1.js.borrow_mut().prevent = true;
            Ok(Value::Undef)
        }));
        let c2 = c.clone();
        e.insert("stopPropagation".into(), Value::native(move |_, _, _| {
            c2.js.borrow_mut().stop = true;
            Ok(Value::Undef)
        }));
    }
    let evv = Value::Obj(ev);
    let mut path = Vec::new();
    {
        let d = c.dom.borrow();
        let mut cur = Some(target);
        while let Some(n) = cur {
            path.push(n);
            cur = d.nodes[n].parent;
        }
    }
    path.push(WINDOW);
    for n in path {
        if c.js.borrow().stop {
            break;
        }
        evv.set("currentTarget", if n == WINDOW { Value::Null } else { wrap(c, n) });
        // listeners
        let handlers: Vec<Value> = c.js.borrow().listeners.iter().filter(|(ln, le, _, _)| *ln == n && le == name).map(|(_, _, h, _)| h.clone()).collect();
        let this = if n == WINDOW { Value::Undef } else { wrap(c, n) };
        for h in handlers {
            if let Err(e) = it.call(&h, &this, &[evv.clone()]) {
                it.logs.push(format!("Uncaught {}: {}", e.get("name").to_str(), e.get("message").to_str()));
            }
        }
        // inline on<event> attribute
        if n != WINDOW {
            let code = c.dom.borrow().attr(n, &format!("on{}", name)).map(|s| s.to_string());
            if let Some(code) = code {
                let src = format!("(function(event){{{}\n}})", code);
                match it.eval_str(&src) {
                    Ok(f) => {
                        if let Err(e) = it.call(&f, &this, &[evv.clone()]) {
                            it.logs.push(format!("Uncaught {}: {}", e.get("name").to_str(), e.get("message").to_str()));
                        }
                    }
                    Err(e) => it.logs.push(e),
                }
            }
        }
    }
    c.js.borrow().prevent
}

const SHIM: &str = "
var Notification = {
  permission: 'default',
  __call: function (title, o) { __notify(title, o && o.body); },
  requestPermission: function (cb) {
    return __perm('notifications').then(function (g) { Notification.permission = g ? 'granted' : 'denied'; if (cb) cb(Notification.permission); return Notification.permission; });
  }
};
navigator.geolocation = {
  getCurrentPosition: function (ok, err) {
    __perm('geolocation').then(function (g) { if (err) err({ code: g ? 2 : 1, message: g ? 'Position unavailable' : 'User denied Geolocation' }); });
  },
  watchPosition: function (ok, err) { navigator.geolocation.getCurrentPosition(ok, err); return 1; },
  clearWatch: function () {}
};
navigator.mediaDevices = {
  getUserMedia: function (c) {
    var n = (c && c.video) ? 'camera' : 'microphone';
    return __perm(n).then(function (g) { var e = new Error(g ? 'Requested device not found' : 'Permission denied'); e.name = g ? 'NotFoundError' : 'NotAllowedError'; throw e; });
  }
};
navigator.onLine = true;
var URLSearchParams = {
  __call: function (init) {
    var s = String(init || ''), m = {};
    if (s.charAt(0) == '?') s = s.substring(1);
    if (s) {
      var parts = s.split('&');
      for (var i = 0; i < parts.length; i++) {
        var kv = parts[i].split('=');
        m[decodeURIComponent(kv[0].split('+').join(' '))] = decodeURIComponent(kv.slice(1).join('=').split('+').join(' '));
      }
    }
    return {
      get: function (k) { return m[k] !== undefined ? m[k] : null; },
      has: function (k) { return m[k] !== undefined; },
      set: function (k, v) { m[k] = String(v); },
      toString: function () { var a = []; for (var k in m) a.push(encodeURIComponent(k) + '=' + encodeURIComponent(m[k])); return a.join('&'); }
    };
  }
};
";

fn make_store(ctx: &Ctx, session: bool) -> Value {
    fn with<R>(c: &Ctx, session: bool, f: impl FnOnce(&mut BTreeMap<String, String>) -> R) -> R {
        let mut js = c.js.borrow_mut();
        if session {
            f(&mut js.session)
        } else {
            f(&mut js.storage)
        }
    }
    let st = Value::new_obj();
    {
        let mut m = st.borrow_mut();
        let c = ctx.clone();
        m.insert("getItem".into(), Value::native(move |_, _, a| Ok(with(&c, session, |s| s.get(&arg(a, 0).to_str()).map(|v| Value::str(v))).unwrap_or(Value::Null))));
        let c = ctx.clone();
        m.insert("setItem".into(), Value::native(move |it, _, a| {
            let (k, v) = (arg(a, 0).to_str(), arg(a, 1).to_str());
            // 5 MB per origin, like browsers
            let used: usize = with(&c, session, |s| s.iter().filter(|(kk, _)| **kk != k).map(|(kk, vv)| kk.len() + vv.len()).sum());
            if used + k.len() + v.len() > 5 * 1024 * 1024 {
                return Err(it.error("QuotaExceededError", "storage quota exceeded"));
            }
            with(&c, session, |s| s.insert(k, v));
            if !session {
                c.js.borrow_mut().storage_dirty = true;
            }
            Ok(Value::Undef)
        }));
        let c = ctx.clone();
        m.insert("removeItem".into(), Value::native(move |_, _, a| {
            with(&c, session, |s| s.remove(&arg(a, 0).to_str()));
            if !session {
                c.js.borrow_mut().storage_dirty = true;
            }
            Ok(Value::Undef)
        }));
        let c = ctx.clone();
        m.insert("clear".into(), Value::native(move |_, _, _| {
            with(&c, session, |s| s.clear());
            if !session {
                c.js.borrow_mut().storage_dirty = true;
            }
            Ok(Value::Undef)
        }));
        let c = ctx.clone();
        m.insert("key".into(), Value::native(move |_, _, a| {
            let i = arg(a, 0).to_num() as usize;
            Ok(with(&c, session, |s| s.keys().nth(i).map(|k| Value::str(k))).unwrap_or(Value::Null))
        }));
        let c = ctx.clone();
        m.insert("__get".into(), Value::native(move |_, _, a| {
            let k = arg(a, 0).to_str();
            if k == "length" {
                return Ok(Value::Num(with(&c, session, |s| s.len()) as f64));
            }
            Ok(with(&c, session, |s| s.get(&k).map(|v| Value::str(v))).unwrap_or(Value::Undef))
        }));
        let c = ctx.clone();
        m.insert("__set".into(), Value::native(move |_, _, a| {
            with(&c, session, |s| s.insert(arg(a, 0).to_str(), arg(a, 1).to_str()));
            if !session {
                c.js.borrow_mut().storage_dirty = true;
            }
            Ok(Value::Undef)
        }));
    }
    Value::Obj(st)
}

fn make_response(it: &mut Interp, r: FetchRes) -> Value {
    let body: Rc<Vec<u8>> = Rc::new(r.body);
    let hdrs: Rc<Vec<(String, String)>> = Rc::new(r.headers);
    let resp = Value::new_obj();
    {
        let mut m = resp.borrow_mut();
        m.insert("ok".into(), Value::Bool(r.status >= 200 && r.status < 300));
        m.insert("status".into(), Value::Num(r.status as f64));
        m.insert("statusText".into(), Value::str(""));
        m.insert("url".into(), Value::string(r.url));
        m.insert("redirected".into(), Value::Bool(false));
        let h = Value::new_obj();
        {
            let hh = hdrs.clone();
            h.borrow_mut().insert("get".into(), Value::native(move |_, _, a| {
                let n = arg(a, 0).to_str();
                Ok(hh.iter().find(|(k, _)| k.eq_ignore_ascii_case(&n)).map(|(_, v)| Value::str(v)).unwrap_or(Value::Null))
            }));
            let hh = hdrs.clone();
            h.borrow_mut().insert("has".into(), Value::native(move |_, _, a| {
                let n = arg(a, 0).to_str();
                Ok(Value::Bool(hh.iter().any(|(k, _)| k.eq_ignore_ascii_case(&n))))
            }));
        }
        m.insert("headers".into(), Value::Obj(h));
        let b = body.clone();
        m.insert("text".into(), Value::native(move |it, _, _| Ok(it.to_promise(Value::string(String::from_utf8_lossy(&b).to_string())))));
        let b = body.clone();
        m.insert("json".into(), Value::native(move |it, _, _| {
            let p = it.new_promise();
            match crate::script::json::parse(&String::from_utf8_lossy(&b)) {
                Ok(v) => it.resolve_promise(&p, v),
                Err(e) => {
                    let er = it.error("SyntaxError", &e);
                    it.reject_promise(&p, er)
                }
            }
            Ok(p)
        }));
        let b = body.clone();
        m.insert("arrayBuffer".into(), Value::native(move |it, _, _| Ok(it.to_promise(Value::arr(b.iter().map(|x| Value::Num(*x as f64)).collect())))));
        let c = resp.clone();
        let _ = c;
    }
    let _ = it;
    Value::Obj(resp)
}

fn install_globals(ctx: &Ctx, it: &mut Interp) {
    let c = ctx.clone();
    it.define_global("__perm", Value::native(move |it, _, a| {
        let p = it.new_promise();
        let mut js = c.js.borrow_mut();
        js.next_perm += 1;
        let id = js.next_perm;
        js.perm_wait.insert(id, p.clone());
        js.perms.push((id, arg(a, 0).to_str()));
        Ok(p)
    }));
    let c = ctx.clone();
    it.define_global("__notify", Value::native(move |_, _, a| {
        let t = format!("{}{}", arg(a, 0).to_str(), if matches!(arg(a, 1), Value::Undef | Value::Null) { String::new() } else { format!(": {}", arg(a, 1).to_str()) });
        c.js.borrow_mut().alerts.push(t);
        Ok(Value::Undef)
    }));
    let c = ctx.clone();
    it.define_global("fetch", Value::native(move |it, _, a| {
        let p = it.new_promise();
        let (url_arg, init) = (arg(a, 0), arg(a, 1));
        let url = if let Value::Obj(_) = url_arg { url_arg.get("url").to_str() } else { url_arg.to_str() };
        let base = c.js.borrow().url.clone();
        let url = crate::net::resolve_url(&base, &url);
        let method = init.get_str("method").unwrap_or_else(|| "GET".to_string()).to_ascii_uppercase();
        let body = match init.get("body") {
            Value::Undef | Value::Null => Vec::new(),
            Value::Obj(_) | Value::Arr(_) => crate::script::json::stringify(&init.get("body"), false).unwrap_or_default().into_bytes(),
            v => v.to_str().into_bytes(),
        };
        let mut headers = Vec::new();
        if let Value::Obj(h) = init.get("headers") {
            for (k, v) in h.borrow().iter() {
                headers.push((k.clone(), v.to_str()));
            }
        }
        let mut js = c.js.borrow_mut();
        js.next_fetch += 1;
        let id = js.next_fetch;
        js.fetch_wait.insert(id, p.clone());
        js.fetches.push(FetchReq { id, url, method, body, headers });
        Ok(p)
    }));

    // document
    let doc = Value::new_obj();
    {
        let mut m = doc.borrow_mut();
        let c = ctx.clone();
        m.insert("getElementById".into(), Value::native(move |_, _, a| {
            let r = c.dom.borrow().find_id(0, &arg(a, 0).to_str());
            Ok(r.map(|n| wrap(&c, n)).unwrap_or(Value::Null))
        }));
        let c = ctx.clone();
        m.insert("querySelector".into(), Value::native(move |_, _, a| {
            let r = query_all(&c.dom.borrow(), 0, &arg(a, 0).to_str());
            Ok(r.first().map(|&n| wrap(&c, n)).unwrap_or(Value::Null))
        }));
        let c = ctx.clone();
        m.insert("querySelectorAll".into(), Value::native(move |_, _, a| {
            let r = query_all(&c.dom.borrow(), 0, &arg(a, 0).to_str());
            Ok(Value::arr(r.into_iter().map(|n| wrap(&c, n)).collect()))
        }));
        let c = ctx.clone();
        m.insert("getElementsByTagName".into(), Value::native(move |_, _, a| {
            let t = arg(a, 0).to_str().to_ascii_lowercase();
            let r = query_all(&c.dom.borrow(), 0, &t);
            Ok(Value::arr(r.into_iter().map(|n| wrap(&c, n)).collect()))
        }));
        let c = ctx.clone();
        m.insert("getElementsByClassName".into(), Value::native(move |_, _, a| {
            let r = query_all(&c.dom.borrow(), 0, &format!(".{}", arg(a, 0).to_str()));
            Ok(Value::arr(r.into_iter().map(|n| wrap(&c, n)).collect()))
        }));
        let c = ctx.clone();
        m.insert("createElement".into(), Value::native(move |_, _, a| {
            let n = c.dom.borrow_mut().detached(NodeKind::Element { tag: arg(a, 0).to_str().to_ascii_lowercase(), attrs: Vec::new() });
            Ok(wrap(&c, n))
        }));
        let c = ctx.clone();
        m.insert("createTextNode".into(), Value::native(move |_, _, a| {
            let n = c.dom.borrow_mut().detached(NodeKind::Text(arg(a, 0).to_str()));
            Ok(wrap(&c, n))
        }));
        let c = ctx.clone();
        m.insert("addEventListener".into(), Value::native(move |_, _, a| {
            if arg(a, 1).is_callable() {
                c.js.borrow_mut().listeners.push((WINDOW, arg(a, 0).to_str(), arg(a, 1), false));
            }
            Ok(Value::Undef)
        }));
        let c = ctx.clone();
        m.insert("__get".into(), Value::native(move |_, _, a| {
            let k = arg(a, 0).to_str();
            let d = c.dom.borrow();
            Ok(match k.as_str() {
                "body" => {
                    let b = d.find_tag(0, "body");
                    drop(d);
                    b.map(|n| wrap(&c, n)).unwrap_or(Value::Null)
                }
                "head" => {
                    let b = d.find_tag(0, "head");
                    drop(d);
                    b.map(|n| wrap(&c, n)).unwrap_or(Value::Null)
                }
                "documentElement" => {
                    let b = d.find_tag(0, "html");
                    drop(d);
                    b.map(|n| wrap(&c, n)).unwrap_or(Value::Null)
                }
                "title" => Value::string(d.find_tag(0, "title").map(|t| d.text_content(t).trim().to_string()).unwrap_or_default()),
                "URL" | "location" => Value::string(c.js.borrow().url.clone()),
                "readyState" => Value::str("complete"),
                "cookie" => Value::string(c.js.borrow().cookies.iter().map(|(k, v)| format!("{}={}", k, v)).collect::<Vec<_>>().join("; ")),
                _ => Value::Undef,
            })
        }));
        let c = ctx.clone();
        m.insert("__set".into(), Value::native(move |_, _, a| {
            if arg(a, 0).to_str() == "cookie" {
                let raw = arg(a, 1).to_str();
                let first = raw.split(';').next().unwrap_or("");
                if let Some((k, v)) = first.split_once('=') {
                    let mut js = c.js.borrow_mut();
                    let lower = raw.to_ascii_lowercase();
                    if lower.contains("max-age=0") || lower.contains("max-age=-") || lower.contains("1970") {
                        js.cookies.remove(k.trim());
                    } else {
                        js.cookies.insert(k.trim().to_string(), v.trim().to_string());
                    }
                    js.cookie_out.push(raw);
                }
            }
            if arg(a, 0).to_str() == "title" {
                let mut d = c.dom.borrow_mut();
                if let Some(t) = d.find_tag(0, "title") {
                    d.set_text(t, &arg(a, 1).to_str());
                }
            }
            Ok(Value::Undef)
        }));
    }
    it.define_global("document", Value::Obj(doc));

    // location
    let loc = Value::new_obj();
    {
        let mut m = loc.borrow_mut();
        let c = ctx.clone();
        m.insert("__get".into(), Value::native(move |_, _, a| {
            let url = c.js.borrow().url.clone();
            Ok(match arg(a, 0).to_str().as_str() {
                "href" => Value::string(url),
                "pathname" => Value::string(url.splitn(4, '/').nth(3).map(|p| format!("/{}", p.split(['?', '#']).next().unwrap_or(""))).unwrap_or("/".into())),
                "host" | "hostname" => Value::string(url.splitn(4, '/').nth(2).unwrap_or("").to_string()),
                "protocol" => Value::string(url.split(':').next().map(|p| format!("{}:", p)).unwrap_or_default()),
                "search" => Value::string(match url.split('#').next().unwrap_or("").split_once('?') {
                    Some((_, q)) if !q.is_empty() => format!("?{}", q),
                    _ => String::new(),
                }),
                "hash" => Value::string(match url.split_once('#') {
                    Some((_, h)) if !h.is_empty() => format!("#{}", h),
                    _ => String::new(),
                }),
                "origin" => Value::string(origin_of(&url)),
                "toString" => Value::native(|_, _, _| Ok(Value::Undef)),
                _ => Value::Undef,
            })
        }));
        let c = ctx.clone();
        m.insert("__set".into(), Value::native(move |_, _, a| {
            if arg(a, 0).to_str() == "href" {
                let base = c.js.borrow().url.clone();
                c.js.borrow_mut().nav = Some(Nav { url: crate::net::resolve_url(&base, &arg(a, 1).to_str()), method: "GET".into(), body: Vec::new() });
            }
            Ok(Value::Undef)
        }));
        for nm in ["assign", "replace"] {
            let c = ctx.clone();
            m.insert(nm.into(), Value::native(move |_, _, a| {
                let base = c.js.borrow().url.clone();
                c.js.borrow_mut().nav = Some(Nav { url: crate::net::resolve_url(&base, &arg(a, 0).to_str()), method: "GET".into(), body: Vec::new() });
                Ok(Value::Undef)
            }));
        }
        let c = ctx.clone();
        m.insert("reload".into(), Value::native(move |_, _, _| {
            let u = c.js.borrow().url.clone();
            c.js.borrow_mut().nav = Some(Nav { url: u, method: "GET".into(), body: Vec::new() });
            Ok(Value::Undef)
        }));
    }
    it.define_global("location", Value::Obj(loc.clone()));

    // timers
    for (name, repeat) in [("setTimeout", false), ("setInterval", true)] {
        let c = ctx.clone();
        it.define_global(name, Value::native(move |_, _, a| {
            let f = arg(a, 0);
            let ms = arg(a, 1).to_num();
            let ms = if ms.is_nan() || ms < 4.0 { 4 } else { ms as u64 };
            let mut js = c.js.borrow_mut();
            js.next_timer += 1;
            let id = js.next_timer;
            let at = js.now + ms;
            let args = if a.len() > 2 { a[2..].to_vec() } else { Vec::new() };
            js.timers.push(Timer { id, at, every: if repeat { Some(ms) } else { None }, f, args });
            Ok(Value::Num(id as f64))
        }));
    }
    let c = ctx.clone();
    it.define_global("requestAnimationFrame", Value::native(move |_, _, a| {
        let mut js = c.js.borrow_mut();
        js.next_timer += 1;
        let id = js.next_timer;
        let at = js.now + 16;
        js.timers.push(Timer { id, at, every: None, f: arg(a, 0), args: Vec::new() });
        Ok(Value::Num(id as f64))
    }));
    for name in ["clearTimeout", "clearInterval", "cancelAnimationFrame"] {
        let c = ctx.clone();
        it.define_global(name, Value::native(move |_, _, a| {
            let id = arg(a, 0).to_num() as u32;
            c.js.borrow_mut().timers.retain(|t| t.id != id);
            Ok(Value::Undef)
        }));
    }
    let c = ctx.clone();
    it.define_global("alert", Value::native(move |_, _, a| {
        c.js.borrow_mut().alerts.push(arg(a, 0).to_str());
        Ok(Value::Undef)
    }));
    it.define_global("confirm", Value::native(|_, _, _| Ok(Value::Bool(true))));
    it.define_global("prompt", Value::native(|_, _, _| Ok(Value::Null)));

    // navigator, localStorage, window
    it.define_global("navigator", Value::obj_from(alloc::vec![("userAgent", Value::str("Mozilla/5.0 (KiteOS) KiteBrowser/1.0")), ("language", Value::str("en-US")), ("platform", Value::str("KiteOS"))]));
    it.define_global("localStorage", make_store(ctx, false));
    it.define_global("sessionStorage", make_store(ctx, true));
    let win = Value::new_obj();
    {
        let mut m = win.borrow_mut();
        let c = ctx.clone();
        m.insert("addEventListener".into(), Value::native(move |_, _, a| {
            if arg(a, 1).is_callable() {
                c.js.borrow_mut().listeners.push((WINDOW, arg(a, 0).to_str(), arg(a, 1), false));
            }
            Ok(Value::Undef)
        }));
        let c = ctx.clone();
        m.insert("__get".into(), Value::native(move |_, _, a| {
            let js = c.js.borrow();
            Ok(match arg(a, 0).to_str().as_str() {
                "innerWidth" => Value::Num(js.vw as f64),
                "innerHeight" => Value::Num(js.vh as f64),
                _ => Value::Undef,
            })
        }));
    }
    let wv = Value::Obj(win);
    for g in ["document", "location", "navigator", "localStorage", "sessionStorage", "fetch", "Promise", "queueMicrotask", "console", "setTimeout", "setInterval", "clearTimeout", "clearInterval", "alert", "Math", "JSON", "parseInt", "parseFloat", "encodeURIComponent", "decodeURIComponent", "encodeURI", "decodeURI"] {
        if let Some(v) = it.global(g) {
            wv.set(g, v);
        }
    }
    it.define_global("window", wv.clone());
    it.define_global("self", wv.clone());
    it.define_global("globalThis", wv);
}

// ------------------------------------------------------------------------- Page
impl Page {
    pub fn new(vw: f32, vh: f32) -> Page {
        let dom = Rc::new(RefCell::new(Dom::new()));
        let js = Rc::new(RefCell::new(JsState { vw, vh, ..Default::default() }));
        let ctx = Ctx { dom, js };
        let mut interp = Interp::new();
        interp.limit = 6_000_000;
        install_globals(&ctx, &mut interp);
        let _ = interp.run(SHIM);
        Page {
            ctx,
            interp,
            url: String::new(),
            title: String::new(),
            vw,
            vh,
            scroll: 0.0,
            vel: 0.0,
            dragging: false,
            doc_h: 0.0,
            items: Vec::new(),
            ua: ua_sheet(),
            author: Vec::new(),
            sheets: Vec::new(),
            scripts: Vec::new(),
            resources: BTreeMap::new(),
            requested: Vec::new(),
            img_sizes: BTreeMap::new(),
            wanted_imgs: Vec::new(),
            scripts_run: false,
            focus: None,
            dirty: true,
            loading: true,
            log: Vec::new(),
        }
    }

    /// Fresh document from HTML. Subresources to fetch are available via `take_requests`.
    pub fn load(&mut self, url: &str, html: &str) {
        self.load_with(url, html, BTreeMap::new(), BTreeMap::new());
    }

    /// Load a document with the origin's persisted localStorage and cookies already in place.
    /// sessionStorage survives only navigations inside the same origin; pending fetches are dropped.
    pub fn load_with(&mut self, url: &str, html: &str, local: BTreeMap<String, String>, cookies: BTreeMap<String, String>) {
        *self.ctx.dom.borrow_mut() = parse_document(html);
        {
            let mut js = self.ctx.js.borrow_mut();
            let origin = origin_of(url);
            if js.origin != origin {
                js.session.clear();
            }
            js.origin = origin;
            js.storage = local;
            js.storage_dirty = false;
            js.cookies = cookies;
            js.cookie_out.clear();
            js.fetches.clear();
            js.fetch_wait.clear();
            js.url = url.to_string();
            js.listeners.clear();
            js.timers.clear();
            js.wrappers.clear();
            js.nav = None;
            js.alerts.clear();
            js.dirty = false;
        }
        self.url = url.to_string();
        self.title.clear();
        self.scroll = 0.0;
        self.vel = 0.0;
        self.sheets.clear();
        self.scripts.clear();
        self.resources.clear();
        self.requested.clear();
        self.img_sizes.clear();
        self.wanted_imgs.clear();
        self.author.clear();
        self.scripts_run = false;
        self.focus = None;
        self.loading = true;
        let d = self.ctx.dom.borrow();
        let mut all = Vec::new();
        d.descendants(0, &mut all);
        for n in all {
            match d.tag(n) {
                Some("style") => self.sheets.push(SheetSrc::Inline(d.text_content_raw(n))),
                Some("link") if d.attr(n, "rel").map(|r| r.contains("stylesheet")).unwrap_or(false) => {
                    if let Some(h) = d.attr(n, "href") {
                        let full = crate::net::resolve_url(url, h);
                        self.sheets.push(SheetSrc::Link(full));
                    }
                }
                Some("script") => {
                    if let Some(s) = d.attr(n, "src") {
                        self.scripts.push(ScriptSrc::Link(crate::net::resolve_url(url, s)));
                    } else {
                        let t = d.text_content_raw(n);
                        if !t.trim().is_empty() {
                            self.scripts.push(ScriptSrc::Inline(t));
                        }
                    }
                }
                Some("img") => {
                    if let Some(s) = d.attr(n, "src") {
                        let full = crate::net::resolve_url(url, s);
                        if !self.wanted_imgs.contains(&full) {
                            self.wanted_imgs.push(full);
                        }
                    }
                }
                _ => {}
            }
        }
        drop(d);
        for s in &self.sheets {
            if let SheetSrc::Link(u) = s {
                self.resources.insert(u.clone(), None);
            }
        }
        for s in &self.scripts {
            if let ScriptSrc::Link(u) = s {
                self.resources.insert(u.clone(), None);
            }
        }
        self.try_finish_blocking();
    }

    /// Resources not yet handed to the host: (url, kind) kind 0 css/js text, 1 image.
    pub fn take_requests(&mut self) -> Vec<(String, u8)> {
        let mut out = Vec::new();
        let keys: Vec<(String, bool)> = self.resources.iter().map(|(k, v)| (k.clone(), v.is_some())).collect();
        for (k, have) in keys {
            if !have && !self.requested.contains(&k) {
                self.requested.push(k.clone());
                out.push((k, 0));
            }
        }
        for u in self.wanted_imgs.clone() {
            if !self.requested.contains(&u) && u.starts_with("http") || (!self.requested.contains(&u) && !u.starts_with("data:") && !u.is_empty()) {
                self.requested.push(u.clone());
                out.push((u, 1));
            }
        }
        out
    }

    /// Hand over a fetched text resource (css/js). `None` = failed.
    pub fn provide(&mut self, url: &str, data: Option<Vec<u8>>) {
        if let Some(slot) = self.resources.get_mut(url) {
            *slot = Some(data.unwrap_or_default());
        }
        self.try_finish_blocking();
    }
    pub fn provide_image(&mut self, url: &str, size: Option<(f32, f32)>) {
        self.img_sizes.insert(url.to_string(), size);
        self.dirty = true;
    }

    fn try_finish_blocking(&mut self) {
        if self.scripts_run || self.resources.values().any(|v| v.is_none()) {
            return;
        }
        // stylesheets in document order
        let mut author = Vec::new();
        let mut order = 1000u32;
        for s in &self.sheets {
            let text = match s {
                SheetSrc::Inline(t) => t.clone(),
                SheetSrc::Link(u) => self.resources.get(u).and_then(|v| v.clone()).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default(),
            };
            let rules = parse_sheet(&text, order);
            order += rules.len() as u32 + 10;
            author.extend(rules);
        }
        self.author = author;
        self.scripts_run = true;
        self.relayout();
        // run scripts
        let srcs: Vec<String> = self
            .scripts
            .iter()
            .map(|s| match s {
                ScriptSrc::Inline(t) => t.clone(),
                ScriptSrc::Link(u) => self.resources.get(u).and_then(|v| v.clone()).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default(),
            })
            .collect();
        for s in srcs {
            self.interp.begin_event();
            if let Err(e) = self.interp.run(&s) {
                self.interp.logs.push(format!("script error: {}", e));
            }
        }
        let ctx = self.ctx.clone();
        for ev in ["DOMContentLoaded", "load"] {
            self.interp.begin_event();
            dispatch(&ctx, &mut self.interp, 0, ev, &[]);
        }
        self.loading = false;
        self.dirty = true;
        self.drain_js();
    }

    fn drain_js(&mut self) {
        for l in self.interp.logs.drain(..) {
            if self.log.len() < 200 {
                self.log.push(l);
            }
        }
    }

    pub fn resize(&mut self, vw: f32, vh: f32) {
        if (self.vw - vw).abs() > 0.5 || (self.vh - vh).abs() > 0.5 {
            self.vw = vw;
            self.vh = vh;
            let mut js = self.ctx.js.borrow_mut();
            js.vw = vw;
            js.vh = vh;
            drop(js);
            self.dirty = true;
        }
    }

    pub fn relayout(&mut self) {
        let dom = self.ctx.dom.borrow();
        let rules: Vec<&Rule> = self.ua.iter().chain(self.author.iter()).collect();
        let styles = compute_all_styles(&dom, &rules, self.vw);
        let sizes = &self.img_sizes;
        let imgf = |u: &str| -> Option<ImgInfo> { sizes.get(u).and_then(|s| s.map(|(w, h)| ImgInfo { w, h })) };
        let mut lay = Lay { dom: &dom, styles: &styles, items: Vec::new(), vw: self.vw, max_x: 0.0, img: &imgf, base: &self.url, depth: 0 };
        let h = lay.layout_children(0, 0.0, 0.0, self.vw);
        self.items = core::mem::take(&mut lay.items);
        self.doc_h = h.max(0.0);
        self.title = dom.find_tag(0, "title").map(|t| dom.text_content(t).trim().to_string()).unwrap_or_default();
        let mut rects = BTreeMap::new();
        for it in &self.items {
            if matches!(it.kind, ItemKind::Rect { .. } | ItemKind::Control { .. } | ItemKind::Image { .. }) {
                rects.entry(it.node).or_insert((it.x, it.y, it.w, it.h));
            }
        }
        drop(dom);
        self.ctx.js.borrow_mut().rects = rects;
        self.dirty = false;
        let max = self.max_scroll();
        if self.scroll > max {
            self.scroll = max;
        }
    }

    pub fn max_scroll(&self) -> f32 {
        maxf(0.0, self.doc_h - self.vh)
    }

    /// Timers, scroll physics, relayout. Returns true while something is animating.
    pub fn tick(&mut self, now_ms: u64, dt: f32) -> bool {
        // timers
        self.ctx.js.borrow_mut().now = now_ms;
        let due: Vec<(Value, Vec<Value>)> = {
            let mut js = self.ctx.js.borrow_mut();
            let mut due = Vec::new();
            let mut keep = Vec::new();
            for mut t in js.timers.drain(..) {
                if t.at <= now_ms {
                    due.push((t.f.clone(), t.args.clone()));
                    if let Some(e) = t.every {
                        t.at = now_ms + e;
                        keep.push(t);
                    }
                } else {
                    keep.push(t);
                }
            }
            js.timers = keep;
            due
        };
        for (f, args) in due {
            self.interp.begin_event();
            if let Err(e) = self.interp.call(&f, &Value::Undef, &args) {
                self.interp.logs.push(format!("timer error: {}: {}", e.get("name").to_str(), e.get("message").to_str()));
            }
        }
        self.drain_js();
        if self.ctx.js.borrow().dirty {
            self.ctx.js.borrow_mut().dirty = false;
            self.dirty = true;
        }
        if self.dirty && self.scripts_run {
            self.relayout();
        }
        if let Some(n) = self.ctx.js.borrow_mut().scroll_to.take() {
            if let Some(r) = self.ctx.js.borrow().rects.get(&n) {
                self.scroll = clampf(r.1 - 8.0, 0.0, self.max_scroll());
            }
        }
        // scroll physics
        let max = self.max_scroll();
        let mut active = false;
        if !self.dragging {
            if self.scroll < 0.0 || self.scroll > max {
                let target = if self.scroll < 0.0 { 0.0 } else { max };
                let a = -260.0 * (self.scroll - target) - 30.0 * self.vel;
                self.vel += a * dt;
                self.scroll += self.vel * dt;
                if absf(self.scroll - target) < 0.1 && absf(self.vel) < 1.0 {
                    self.scroll = target;
                    self.vel = 0.0;
                } else {
                    active = true;
                }
            } else if absf(self.vel) > 4.0 {
                self.scroll += self.vel * dt;
                self.vel *= 1.0 / (1.0 + 3.2 * dt);
                active = true;
            } else {
                self.vel = 0.0;
            }
        }
        active || !self.ctx.js.borrow().timers.is_empty() || self.loading
    }

    pub fn take_perm_requests(&mut self) -> Vec<(u32, String)> {
        core::mem::take(&mut self.ctx.js.borrow_mut().perms)
    }
    pub fn provide_perm(&mut self, id: u32, granted: bool) {
        let Some(p) = self.ctx.js.borrow_mut().perm_wait.remove(&id) else { return };
        self.interp.resolve_promise(&p, Value::Bool(granted));
        self.interp.begin_event();
        self.interp.run_microtasks();
        self.drain_js();
        self.dirty = true;
    }
    pub fn origin(&self) -> String {
        self.ctx.js.borrow().origin.clone()
    }
    pub fn take_fetches(&mut self) -> Vec<FetchReq> {
        core::mem::take(&mut self.ctx.js.borrow_mut().fetches)
    }
    /// localStorage of the current origin when a script changed it since the last call.
    pub fn take_storage(&mut self) -> Option<(String, BTreeMap<String, String>)> {
        let mut js = self.ctx.js.borrow_mut();
        if js.storage_dirty {
            js.storage_dirty = false;
            Some((js.origin.clone(), js.storage.clone()))
        } else {
            None
        }
    }
    pub fn take_cookie_writes(&mut self) -> Vec<String> {
        core::mem::take(&mut self.ctx.js.borrow_mut().cookie_out)
    }
    /// Answer a `fetch()`: Ok(response) or Err(network error text). Cross-origin responses need CORS approval.
    pub fn provide_fetch(&mut self, id: u32, res: Result<FetchRes, String>) {
        let Some(p) = self.ctx.js.borrow_mut().fetch_wait.remove(&id) else { return };
        let origin = self.ctx.js.borrow().origin.clone();
        match res {
            Ok(r) => {
                let ro = origin_of(&r.url);
                let acao = r.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("access-control-allow-origin")).map(|(_, v)| v.trim().to_string());
                let allowed = ro == origin || origin == "local" || ro == "local" || acao.as_deref() == Some("*") || acao.as_deref() == Some(origin.as_str());
                if !allowed {
                    let e = self.interp.error("TypeError", "Failed to fetch: blocked by CORS policy");
                    self.interp.reject_promise(&p, e);
                } else {
                    let resp = make_response(&mut self.interp, r);
                    self.interp.resolve_promise(&p, resp);
                }
            }
            Err(msg) => {
                let e = self.interp.error("TypeError", &format!("Failed to fetch: {}", msg));
                self.interp.reject_promise(&p, e);
            }
        }
        self.interp.begin_event();
        self.interp.run_microtasks();
        self.drain_js();
        self.dirty = true;
    }

    pub fn alerts(&mut self) -> Vec<String> {
        core::mem::take(&mut self.ctx.js.borrow_mut().alerts)
    }
    pub fn take_js_nav(&mut self) -> Option<Nav> {
        self.ctx.js.borrow_mut().nav.take()
    }
    pub fn focus_wanted(&mut self) -> bool {
        if let Some(n) = self.ctx.js.borrow_mut().focus_req.take() {
            self.focus = Some(n);
            return true;
        }
        false
    }

    pub fn pan(&mut self, dy: f32) {
        self.dragging = true;
        let max = self.max_scroll();
        let mut d = -dy;
        // rubber-band resistance when past the edges
        if (self.scroll < 0.0 && d < 0.0) || (self.scroll > max && d > 0.0) {
            d *= 0.35;
        }
        self.scroll += d;
        self.vel = 0.0;
    }
    pub fn release(&mut self, vy: f32) {
        self.dragging = false;
        self.vel = -vy;
    }

    // -------------------------------------------------------------------- painting
    pub fn paint(&self, g: &mut Surface, x: f32, y: f32, th: &crate::theme::Theme, imgs: &mut ImageCache) {
        let dom = self.ctx.dom.borrow();
        let mut canvas_bg = 0xFFFF_FFFFu32;
        for tg in ["html", "body"] {
            if let Some(n) = dom.find_tag(0, tg) {
                if let Some(c) = self.item_bg_of(n) {
                    canvas_bg = c;
                }
            }
        }
        g.fill_rect(x as i32, y as i32, self.vw as i32 + 1, self.vh as i32 + 1, canvas_bg);
        let top = self.scroll - 40.0;
        let bot = self.scroll + self.vh + 40.0;
        for it in &self.items {
            if it.y + it.h < top || it.y > bot {
                continue;
            }
            let ix = x + it.x;
            let iy = y + it.y - self.scroll;
            match &it.kind {
                ItemKind::Rect { color, radius } => {
                    if *color >> 24 != 0 {
                        g.rrect(ix, iy, it.w, it.h, *radius, *color);
                    }
                }
                ItemKind::Border { color, w, radius } => {
                    if *radius > 1.0 && w[0] == w[1] && w[1] == w[2] && w[2] == w[3] {
                        g.rrect_stroke(ix, iy, it.w, it.h, *radius, w[0], *color);
                    } else {
                        if w[0] > 0.0 {
                            g.fill_rect(ix as i32, iy as i32, it.w as i32, w[0].max(1.0) as i32, *color);
                        }
                        if w[2] > 0.0 {
                            g.fill_rect(ix as i32, (iy + it.h - w[2]) as i32, it.w as i32, w[2].max(1.0) as i32, *color);
                        }
                        if w[3] > 0.0 {
                            g.fill_rect(ix as i32, iy as i32, w[3].max(1.0) as i32, it.h as i32, *color);
                        }
                        if w[1] > 0.0 {
                            g.fill_rect((ix + it.w - w[1]) as i32, iy as i32, w[1].max(1.0) as i32, it.h as i32, *color);
                        }
                    }
                }
                ItemKind::Text { s, size, color, bold, underline } => {
                    if *bold {
                        g.text_b(s, ix, iy, *size, *color);
                    } else {
                        g.text(s, ix, iy, *size, *color);
                    }
                    if *underline {
                        g.fill_rect(ix as i32, (iy + size + 1.0) as i32, it.w as i32, 1, *color);
                    }
                }
                ItemKind::Image { src, alt, radius } => {
                    if let Some(img) = imgs.get(src) {
                        g.blit_scaled(img, ix, iy, it.w, it.h, *radius, 1.0);
                    } else {
                        g.rrect(ix, iy, it.w, it.h, 4.0, 0xFFE8_E8EE);
                        g.rrect_stroke(ix, iy, it.w, it.h, 4.0, 1.0, 0xFFB0_B0BC);
                        if !alt.is_empty() && it.w > 30.0 {
                            let old = g.set_clip(ix, iy, it.w, it.h);
                            g.text(alt, ix + 4.0, iy + 4.0, 11.0, 0xFF60_6070);
                            g.restore_clip(old);
                        }
                    }
                }
                ItemKind::Control { look } => self.paint_control(&dom, g, it, ix, iy, th, *look),
            }
        }
    }

    /// Background colour of the first Rect item laid out for node `n` (used for canvas propagation).
    fn item_bg_of(&self, n: usize) -> Option<Argb> {
        self.items.iter().find(|i| i.node == n).and_then(|i| match i.kind {
            ItemKind::Rect { color, .. } if color >> 24 == 0xFF => Some(color),
            _ => None,
        })
    }
    fn paint_control(&self, dom: &Dom, g: &mut Surface, it: &Item, x: f32, y: f32, th: &crate::theme::Theme, look: Option<(Argb, Argb, f32)>) {
        let n = it.node;
        let tag = dom.tag(n).unwrap_or("");
        let ty = dom.attr(n, "type").unwrap_or("text");
        let focused = self.focus == Some(n);
        let disabled = dom.attr(n, "disabled").is_some();
        let size = 14.0;
        match (tag, ty) {
            ("input", "checkbox") => {
                g.rrect(x, y, it.w, it.h, 4.0, 0xFFFF_FFFF);
                g.rrect_stroke(x, y, it.w, it.h, 4.0, 1.5, if focused { th.accent } else { 0xFF70_7080 });
                if dom.attr(n, "checked").is_some() {
                    g.rrect(x + 2.5, y + 2.5, it.w - 5.0, it.h - 5.0, 2.5, th.accent);
                }
            }
            ("input", "radio") => {
                g.circle(x + it.w / 2.0, y + it.h / 2.0, it.w / 2.0, 0xFFFF_FFFF);
                g.rrect_stroke(x, y, it.w, it.h, it.w / 2.0, 1.5, if focused { th.accent } else { 0xFF70_7080 });
                if dom.attr(n, "checked").is_some() {
                    g.circle(x + it.w / 2.0, y + it.h / 2.0, it.w / 4.0, th.accent);
                }
            }
            ("input", "submit") | ("input", "button") | ("input", "reset") | ("button", _) => {
                let label = if tag == "button" { dom.text_content(n).trim().to_string() } else { dom.attr(n, "value").unwrap_or(if ty == "reset" { "Reset" } else { "Submit" }).to_string() };
                let primary = ty == "submit" || tag == "button";
                let (bg, fg, rad) = match look {
                    Some((b, c, r)) if !disabled => (b, c, if r > 0.0 { r } else { 10.0 }),
                    _ => (if disabled { 0xFFD8_D8E0 } else if primary { th.accent } else { 0xFFE6_E6EE }, if primary && !disabled { th.on_accent } else { 0xFF30_3040 }, 10.0),
                };
                g.rrect(x, y, it.w, it.h, rad, bg);
                let tw = Surface::text_width(&label, size);
                g.text(&label, x + (it.w - tw) / 2.0, y + (it.h - size) / 2.0, size, fg);
            }
            ("select", _) => {
                g.rrect(x, y, it.w, it.h, 8.0, 0xFFFF_FFFF);
                g.rrect_stroke(x, y, it.w, it.h, 8.0, 1.0, 0xFF90_90A0);
                let mut opts = Vec::new();
                dom.descendants(n, &mut opts);
                let opts: Vec<usize> = opts.into_iter().filter(|&o| dom.tag(o) == Some("option")).collect();
                let sel = opts.iter().find(|&&o| dom.attr(o, "selected").is_some()).or(opts.first());
                let label = sel.map(|&o| dom.text_content(o).trim().to_string()).unwrap_or_default();
                g.text(&label, x + 10.0, y + (it.h - size) / 2.0, size, 0xFF20_2030);
                crate::icons::draw_icon(g, "chev_right", x + it.w - 16.0, y + it.h / 2.0, 12.0, 0xFF60_6070);
            }
            ("textarea", _) => {
                g.rrect(x, y, it.w, it.h, 8.0, 0xFFFF_FFFF);
                g.rrect_stroke(x, y, it.w, it.h, 8.0, if focused { 2.0 } else { 1.0 }, if focused { th.accent } else { 0xFF90_90A0 });
                let txt = dom.text_content(n);
                let old = g.set_clip(x + 4.0, y + 4.0, it.w - 8.0, it.h - 8.0);
                let cols = ((it.w - 20.0) / (size * 0.75)).max(1.0) as usize;
                let mut ly = y + 8.0;
                for line in txt.split('\n') {
                    let cs: Vec<char> = line.chars().collect();
                    for ch in cs.chunks(cols) {
                        let s: String = ch.iter().collect();
                        g.text(&s, x + 10.0, ly, size, 0xFF20_2030);
                        ly += size * 1.3;
                    }
                    if cs.is_empty() {
                        ly += size * 1.3;
                    }
                }
                g.restore_clip(old);
            }
            _ => {
                g.rrect(x, y, it.w, it.h, 8.0, if disabled { 0xFFEE_EEF2 } else { 0xFFFF_FFFF });
                g.rrect_stroke(x, y, it.w, it.h, 8.0, if focused { 2.0 } else { 1.0 }, if focused { th.accent } else { 0xFF90_90A0 });
                let val = dom.attr(n, "value").unwrap_or("");
                let max_chars = ((it.w - 20.0) / (size * 0.75)) as usize;
                if val.is_empty() && !focused {
                    let ph = dom.attr(n, "placeholder").unwrap_or("");
                    g.text(ph, x + 10.0, y + (it.h - size) / 2.0, size, 0xFF9A_9AA8);
                } else {
                    let shown: String = if ty == "password" { "*".repeat(val.chars().count()) } else { val.to_string() };
                    let cs: Vec<char> = shown.chars().collect();
                    let start = cs.len().saturating_sub(max_chars.saturating_sub(1));
                    let t: String = cs[start..].iter().collect();
                    let w = g.text(&t, x + 10.0, y + (it.h - size) / 2.0, size, 0xFF20_2030);
                    if focused {
                        g.rrect(x + 11.0 + w, y + (it.h - size) / 2.0 - 1.0, 2.0, size + 2.0, 1.0, th.accent);
                    }
                }
            }
        }
    }

    // -------------------------------------------------------------------- interaction
    fn hit_node(&self, vx: f32, vy: f32) -> Option<usize> {
        let (px, py) = (vx, vy + self.scroll);
        let mut best: Option<usize> = None;
        for it in self.items.iter().rev() {
            if matches!(it.kind, ItemKind::Border { .. }) {
                continue;
            }
            if px >= it.x && px < it.x + it.w && py >= it.y && py < it.y + it.h {
                // prefer content (text / image / control) over background rects
                if !matches!(it.kind, ItemKind::Rect { .. }) {
                    return Some(it.node);
                }
                if best.is_none() {
                    best = Some(it.node);
                }
            }
        }
        best
    }

    pub fn tap(&mut self, vx: f32, vy: f32) -> TapResult {
        let mut res = TapResult { nav: None, focus_input: false, handled: false };
        let Some(node) = self.hit_node(vx, vy) else {
            self.focus = None;
            return res;
        };
        self.interp.begin_event();
        let ctx = self.ctx.clone();
        let prevented = dispatch(&ctx, &mut self.interp, node, "click", &[("clientX", Value::Num(vx as f64)), ("clientY", Value::Num(vy as f64))]);
        self.drain_js();
        res.handled = true;
        if let Some(n) = self.take_js_nav() {
            res.nav = Some(n);
        }
        if prevented || res.nav.is_some() {
            return res;
        }
        // default actions: walk up to the first actionable ancestor
        let mut cur = Some(node);
        let dom_ptr = self.ctx.dom.clone();
        while let Some(n) = cur {
            let (tag, ty, parent, href) = {
                let d = dom_ptr.borrow();
                (d.tag(n).unwrap_or("").to_string(), d.attr(n, "type").unwrap_or("text").to_string(), d.nodes[n].parent, d.attr(n, "href").map(|s| s.to_string()))
            };
            match tag.as_str() {
                "a" => {
                    if let Some(h) = href {
                        if let Some(id) = h.strip_prefix('#') {
                            let t = dom_ptr.borrow().find_id(0, id);
                            if let Some(t) = t {
                                self.ctx.js.borrow_mut().scroll_to = Some(t);
                            }
                        } else if let Some(code) = h.strip_prefix("javascript:") {
                            self.interp.begin_event();
                            if let Err(e) = self.interp.run(code) {
                                self.interp.logs.push(e);
                            }
                            self.drain_js();
                        } else {
                            res.nav = Some(Nav { url: crate::net::resolve_url(&self.url, &h), method: "GET".into(), body: Vec::new() });
                        }
                    }
                    return res;
                }
                "input" => {
                    let disabled = dom_ptr.borrow().attr(n, "disabled").is_some();
                    if disabled {
                        return res;
                    }
                    match ty.as_str() {
                        "checkbox" => {
                            let mut d = dom_ptr.borrow_mut();
                            if d.attr(n, "checked").is_some() {
                                d.remove_attr(n, "checked");
                            } else {
                                d.set_attr(n, "checked", "");
                            }
                            drop(d);
                            self.fire_change(n);
                        }
                        "radio" => {
                            let mut d = dom_ptr.borrow_mut();
                            let name = d.attr(n, "name").unwrap_or("").to_string();
                            if !name.is_empty() {
                                let mut all = Vec::new();
                                d.descendants(0, &mut all);
                                for o in all {
                                    if d.tag(o) == Some("input") && d.attr(o, "type") == Some("radio") && d.attr(o, "name") == Some(name.as_str()) {
                                        d.remove_attr(o, "checked");
                                    }
                                }
                            }
                            d.set_attr(n, "checked", "");
                            drop(d);
                            self.fire_change(n);
                        }
                        "submit" | "image" => {
                            res.nav = self.submit_form(n, Some(n));
                        }
                        "button" | "reset" | "hidden" => {}
                        _ => {
                            self.focus = Some(n);
                            res.focus_input = true;
                        }
                    }
                    self.dirty = true;
                    return res;
                }
                "textarea" => {
                    self.focus = Some(n);
                    res.focus_input = true;
                    return res;
                }
                "button" => {
                    if ty != "button" && ty != "reset" {
                        res.nav = self.submit_form(n, Some(n));
                    }
                    return res;
                }
                "select" => {
                    // cycle to next option
                    let mut d = dom_ptr.borrow_mut();
                    let mut opts = Vec::new();
                    d.descendants(n, &mut opts);
                    let opts: Vec<usize> = opts.into_iter().filter(|&o| d.tag(o) == Some("option")).collect();
                    if !opts.is_empty() {
                        let cur_i = opts.iter().position(|&o| d.attr(o, "selected").is_some()).unwrap_or(0);
                        for &o in &opts {
                            d.remove_attr(o, "selected");
                        }
                        d.set_attr(opts[(cur_i + 1) % opts.len()], "selected", "");
                    }
                    drop(d);
                    self.fire_change(n);
                    self.dirty = true;
                    return res;
                }
                "label" => {
                    let target = {
                        let d = dom_ptr.borrow();
                        d.attr(n, "for").and_then(|f| d.find_id(0, f))
                    };
                    if let Some(t) = target {
                        self.dirty = true;
                        let (tt, tty) = {
                            let d = dom_ptr.borrow();
                            (d.tag(t).unwrap_or("").to_string(), d.attr(t, "type").unwrap_or("text").to_string())
                        };
                        if tt == "input" && (tty == "checkbox" || tty == "radio") {
                            let mut d = dom_ptr.borrow_mut();
                            if tty == "checkbox" && d.attr(t, "checked").is_some() {
                                d.remove_attr(t, "checked");
                            } else {
                                d.set_attr(t, "checked", "");
                            }
                        } else {
                            self.focus = Some(t);
                            res.focus_input = true;
                        }
                    }
                    return res;
                }
                _ => {}
            }
            cur = parent;
        }
        self.focus = None;
        res
    }

    fn fire_change(&mut self, n: usize) {
        let ctx = self.ctx.clone();
        self.interp.begin_event();
        dispatch(&ctx, &mut self.interp, n, "input", &[]);
        dispatch(&ctx, &mut self.interp, n, "change", &[]);
        self.drain_js();
        self.dirty = true;
    }

    pub fn submit_form(&mut self, from: usize, submitter: Option<usize>) -> Option<Nav> {
        let dom_ptr = self.ctx.dom.clone();
        // find enclosing form
        let form = {
            let d = dom_ptr.borrow();
            let mut cur = Some(from);
            let mut f = None;
            while let Some(n) = cur {
                if d.tag(n) == Some("form") {
                    f = Some(n);
                    break;
                }
                cur = d.nodes[n].parent;
            }
            f
        }?;
        let ctx = self.ctx.clone();
        self.interp.begin_event();
        let prevented = dispatch(&ctx, &mut self.interp, form, "submit", &[]);
        self.drain_js();
        if prevented {
            return None;
        }
        let d = dom_ptr.borrow();
        let mut all = Vec::new();
        d.descendants(form, &mut all);
        let mut pairs: Vec<(String, String)> = Vec::new();
        for n in all {
            let Some(tag) = d.tag(n) else { continue };
            let Some(name) = d.attr(n, "name") else { continue };
            if d.attr(n, "disabled").is_some() {
                continue;
            }
            match tag {
                "input" => match d.attr(n, "type").unwrap_or("text") {
                    "checkbox" | "radio" => {
                        if d.attr(n, "checked").is_some() {
                            pairs.push((name.to_string(), d.attr(n, "value").unwrap_or("on").to_string()));
                        }
                    }
                    "submit" | "button" | "reset" | "image" => {
                        if Some(n) == submitter {
                            pairs.push((name.to_string(), d.attr(n, "value").unwrap_or("").to_string()));
                        }
                    }
                    _ => pairs.push((name.to_string(), d.attr(n, "value").unwrap_or("").to_string())),
                },
                "textarea" => pairs.push((name.to_string(), d.text_content(n))),
                "select" => {
                    let mut opts = Vec::new();
                    d.descendants(n, &mut opts);
                    let opts: Vec<usize> = opts.into_iter().filter(|&o| d.tag(o) == Some("option")).collect();
                    if let Some(&o) = opts.iter().find(|&&o| d.attr(o, "selected").is_some()).or(opts.first()) {
                        pairs.push((name.to_string(), d.attr(o, "value").map(|s| s.to_string()).unwrap_or_else(|| d.text_content(o).trim().to_string())));
                    }
                }
                _ => {}
            }
        }
        let qs: Vec<String> = pairs.iter().map(|(k, v)| format!("{}={}", url_encode(k), url_encode(v))).collect();
        let qs = qs.join("&");
        let action = d.attr(form, "action").unwrap_or("");
        let method = d.attr(form, "method").unwrap_or("get").to_ascii_uppercase();
        let base = crate::net::resolve_url(&self.url, if action.is_empty() { &self.url } else { action });
        let base_noq = base.split('?').next().unwrap_or("").to_string();
        if method == "POST" {
            Some(Nav { url: base_noq, method, body: qs.into_bytes() })
        } else {
            Some(Nav { url: if qs.is_empty() { base_noq } else { format!("{}?{}", base_noq, qs) }, method: "GET".into(), body: Vec::new() })
        }
    }

    pub fn has_focus(&self) -> bool {
        self.focus.is_some()
    }

    /// Keyboard input to the focused field. Returns a navigation if Enter submitted a form.
    pub fn key(&mut self, k: Key) -> Option<Nav> {
        let n = self.focus?;
        let dom_ptr = self.ctx.dom.clone();
        let tag = dom_ptr.borrow().tag(n).unwrap_or("").to_string();
        let ty = dom_ptr.borrow().attr(n, "type").unwrap_or("text").to_string();
        let ctx = self.ctx.clone();
        self.interp.begin_event();
        dispatch(&ctx, &mut self.interp, n, "keydown", &[("key", Value::string(match k { Key::Char(c) => c.to_string(), Key::Enter => "Enter".into(), Key::Backspace => "Backspace".into(), _ => "Unidentified".into() }))]);
        match k {
            Key::Char(c) => {
                let mut d = dom_ptr.borrow_mut();
                if tag == "textarea" {
                    let mut t = d.text_content(n);
                    t.push(c);
                    d.set_text(n, &t);
                } else {
                    let mut v = d.attr(n, "value").unwrap_or("").to_string();
                    v.push(c);
                    d.set_attr(n, "value", &v);
                }
                drop(d);
                dispatch(&ctx, &mut self.interp, n, "input", &[]);
            }
            Key::Backspace => {
                let mut d = dom_ptr.borrow_mut();
                if tag == "textarea" {
                    let mut t = d.text_content(n);
                    t.pop();
                    d.set_text(n, &t);
                } else {
                    let mut v = d.attr(n, "value").unwrap_or("").to_string();
                    v.pop();
                    d.set_attr(n, "value", &v);
                }
                drop(d);
                dispatch(&ctx, &mut self.interp, n, "input", &[]);
            }
            Key::Enter => {
                if tag == "textarea" {
                    let mut d = dom_ptr.borrow_mut();
                    let mut t = d.text_content(n);
                    t.push('\n');
                    d.set_text(n, &t);
                } else if ty != "button" {
                    dispatch(&ctx, &mut self.interp, n, "change", &[]);
                    self.drain_js();
                    self.dirty = true;
                    return self.submit_form(n, None);
                }
            }
            _ => {}
        }
        self.drain_js();
        self.dirty = true;
        None
    }

    pub fn text_of_document(&self) -> String {
        self.ctx.dom.borrow().text_content(0)
    }
    pub fn item_count(&self) -> usize {
        self.items.len()
    }
    pub fn visible_text(&self) -> Vec<String> {
        self.items.iter().filter_map(|i| if let ItemKind::Text { s, .. } = &i.kind { Some(s.clone()) } else { None }).collect()
    }
    /// Evaluate script in the page (used by tests and the dev console).
    pub fn eval(&mut self, src: &str) -> Result<String, String> {
        self.interp.begin_event();
        let r = self.interp.eval_str(src).map(|v| v.display());
        self.drain_js();
        r
    }
    pub fn click_node_by_id(&mut self, id: &str) -> bool {
        let n = self.ctx.dom.borrow().find_id(0, id);
        match n {
            Some(n) => {
                let r = self.items.iter().find(|i| i.node == n).map(|i| (i.x + i.w / 2.0, i.y + i.h / 2.0));
                if let Some((x, y)) = r {
                    self.scroll = 0.0;
                    let _ = self.tap(x, y);
                    return true;
                }
                false
            }
            None => false,
        }
    }
}

impl Dom {
    /// Raw text of a script/style element (text_content skips them).
    pub fn text_content_raw(&self, id: usize) -> String {
        let mut s = String::new();
        for &c in &self.nodes[id].children {
            if let NodeKind::Text(t) = &self.nodes[c].kind {
                s.push_str(t);
            }
        }
        s
    }
}
