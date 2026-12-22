//! Global objects and built-in methods for KiteScript.
use super::*;
use crate::math;

pub fn install(it: &mut Interp) {
    // console
    let console = Value::new_obj();
    for name in ["log", "info", "warn", "error", "debug"] {
        let tag = name.to_string();
        console.borrow_mut().insert(
            name.to_string(),
            Value::native(move |it, _t, a| {
                let mut s = String::new();
                if tag != "log" && tag != "info" {
                    s.push_str(&tag);
                    s.push_str(": ");
                }
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        s.push(' ');
                    }
                    s.push_str(&v.display());
                }
                if it.logs.len() < 512 {
                    it.logs.push(s);
                }
                Ok(Value::Undef)
            }),
        );
    }
    it.define_global("console", Value::Obj(console));

    // Math
    let m = Value::new_obj();
    {
        let mut mm = m.borrow_mut();
        mm.insert("PI".into(), Value::Num(3.141_592_653_589_793));
        mm.insert("E".into(), Value::Num(2.718_281_828_459_045));
        let f1 = |name: &str, f: fn(f64) -> f64, mm: &mut BTreeMap<String, Value>| {
            mm.insert(name.to_string(), Value::native(move |_, _, a| Ok(Value::Num(f(a.first().map(|v| v.to_num()).unwrap_or(f64::NAN))))));
        };
        f1("floor", math::floor, &mut mm);
        f1("ceil", |x| -math::floor(-x), &mut mm);
        f1("round", |x| math::floor(x + 0.5), &mut mm);
        f1("trunc", |x| if x < 0.0 { -math::floor(-x) } else { math::floor(x) }, &mut mm);
        f1("abs", |x| if x < 0.0 { -x } else { x }, &mut mm);
        f1("sqrt", math::sqrt, &mut mm);
        f1("sin", math::sin, &mut mm);
        f1("cos", math::cos, &mut mm);
        f1("tan", |x| math::sin(x) / math::cos(x), &mut mm);
        f1("atan", math::atan, &mut mm);
        f1("exp", math::exp, &mut mm);
        f1("log", math::ln, &mut mm);
        f1("log2", |x| math::ln(x) / 0.693_147_180_559_945_3, &mut mm);
        f1("log10", |x| math::ln(x) / 2.302_585_092_994_046, &mut mm);
        f1("sign", |x| if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { x }, &mut mm);
        mm.insert("atan2".into(), Value::native(|_, _, a| Ok(Value::Num(math::atan2(arg(a, 0).to_num(), arg(a, 1).to_num())))));
        mm.insert("pow".into(), Value::native(|_, _, a| Ok(Value::Num(math::pow(arg(a, 0).to_num(), arg(a, 1).to_num())))));
        mm.insert(
            "min".into(),
            Value::native(|_, _, a| {
                let mut r = f64::INFINITY;
                for v in a {
                    let n = v.to_num();
                    if n.is_nan() {
                        return Ok(Value::Num(f64::NAN));
                    }
                    if n < r {
                        r = n;
                    }
                }
                Ok(Value::Num(r))
            }),
        );
        mm.insert(
            "max".into(),
            Value::native(|_, _, a| {
                let mut r = f64::NEG_INFINITY;
                for v in a {
                    let n = v.to_num();
                    if n.is_nan() {
                        return Ok(Value::Num(f64::NAN));
                    }
                    if n > r {
                        r = n;
                    }
                }
                Ok(Value::Num(r))
            }),
        );
        mm.insert("random".into(), Value::native(|it, _, _| Ok(Value::Num(it.rng.next_f64()))));
    }
    it.define_global("Math", Value::Obj(m));

    // JSON
    let j = Value::new_obj();
    j.borrow_mut().insert(
        "stringify".into(),
        Value::native(|it, _, a| {
            let pretty = !matches!(arg(a, 2), Value::Undef | Value::Null);
            match json::stringify(&arg(a, 0), pretty) {
                Some(s) => Ok(Value::string(s)),
                None => {
                    let _ = it;
                    Ok(Value::Undef)
                }
            }
        }),
    );
    j.borrow_mut().insert(
        "parse".into(),
        Value::native(|it, _, a| match json::parse(&arg(a, 0).to_str()) {
            Ok(v) => Ok(v),
            Err(e) => Err(it.error("SyntaxError", &e)),
        }),
    );
    it.define_global("JSON", Value::Obj(j));

    // Object
    let o = Value::new_obj();
    {
        let mut oo = o.borrow_mut();
        oo.insert(
            "keys".into(),
            Value::native(|_, _, a| {
                Ok(match arg(a, 0) {
                    Value::Obj(m) => Value::arr(m.borrow().keys().map(|k| Value::str(k)).collect()),
                    Value::Arr(x) => Value::arr((0..x.borrow().len()).map(|i| Value::string(i.to_string())).collect()),
                    _ => Value::arr(Vec::new()),
                })
            }),
        );
        oo.insert(
            "values".into(),
            Value::native(|_, _, a| {
                Ok(match arg(a, 0) {
                    Value::Obj(m) => Value::arr(m.borrow().values().cloned().collect()),
                    Value::Arr(x) => Value::arr(x.borrow().clone()),
                    _ => Value::arr(Vec::new()),
                })
            }),
        );
        oo.insert(
            "entries".into(),
            Value::native(|_, _, a| {
                Ok(match arg(a, 0) {
                    Value::Obj(m) => Value::arr(m.borrow().iter().map(|(k, v)| Value::arr(alloc::vec![Value::str(k), v.clone()])).collect()),
                    _ => Value::arr(Vec::new()),
                })
            }),
        );
        oo.insert(
            "assign".into(),
            Value::native(|_, _, a| {
                let target = arg(a, 0);
                if let Value::Obj(t) = &target {
                    for src in a.iter().skip(1) {
                        if let Value::Obj(s) = src {
                            for (k, v) in s.borrow().iter() {
                                t.borrow_mut().insert(k.clone(), v.clone());
                            }
                        }
                    }
                }
                Ok(target)
            }),
        );
        oo.insert("freeze".into(), Value::native(|_, _, a| Ok(arg(a, 0))));
    }
    it.define_global("Object", Value::Obj(o));

    // Array
    let ar = Value::new_obj();
    ar.borrow_mut().insert("isArray".into(), Value::native(|_, _, a| Ok(Value::Bool(matches!(arg(a, 0), Value::Arr(_))))));
    ar.borrow_mut().insert(
        "from".into(),
        Value::native(|it, _, a| {
            let src = arg(a, 0);
            let mapf = arg(a, 1);
            let items: Vec<Value> = match &src {
                Value::Arr(x) => x.borrow().clone(),
                Value::Str(s) => s.chars().map(|c| Value::string(c.to_string())).collect(),
                Value::Obj(_) => {
                    let n = src.get("length").to_num();
                    (0..(if n.is_nan() { 0 } else { n as usize }.min(1_000_000))).map(|_| Value::Undef).collect()
                }
                _ => Vec::new(),
            };
            if mapf.is_callable() {
                let mut out = Vec::with_capacity(items.len());
                for (i, v) in items.into_iter().enumerate() {
                    out.push(it.call(&mapf, &Value::Undef, &[v, Value::Num(i as f64)])?);
                }
                return Ok(Value::arr(out));
            }
            Ok(Value::arr(items))
        }),
    );
    // Array(n) / new Array(n)
    let array_ctor = Value::native(|_, _, a| {
        if a.len() == 1 {
            if let Value::Num(n) = a[0] {
                return Ok(Value::arr(alloc::vec![Value::Undef; (n.max(0.0) as usize).min(5_000_000)]));
            }
        }
        Ok(Value::arr(a.to_vec()))
    });
    ar.borrow_mut().insert("__call".into(), array_ctor);
    it.define_global("Array", Value::Obj(ar));
    // Number / String / Boolean / parse*
    let number = Value::new_obj();
    {
        let mut n = number.borrow_mut();
        n.insert("__call".into(), Value::native(|_, _, a| Ok(Value::Num(arg(a, 0).to_num()))));
        n.insert("isInteger".into(), Value::native(|_, _, a| Ok(Value::Bool(matches!(arg(a, 0), Value::Num(x) if x.is_finite() && x == math::floor(x))))));
        n.insert("isFinite".into(), Value::native(|_, _, a| Ok(Value::Bool(matches!(arg(a, 0), Value::Num(x) if x.is_finite())))));
        n.insert("isNaN".into(), Value::native(|_, _, a| Ok(Value::Bool(matches!(arg(a, 0), Value::Num(x) if x.is_nan())))));
        n.insert("MAX_SAFE_INTEGER".into(), Value::Num(9007199254740991.0));
        n.insert("EPSILON".into(), Value::Num(2.220446049250313e-16));
    }
    it.define_global("Number", Value::Obj(number));
    it.define_global("Boolean", Value::native(|_, _, a| Ok(Value::Bool(arg(a, 0).truthy()))));
    let string = Value::new_obj();
    string.borrow_mut().insert("__call".into(), Value::native(|_, _, a| Ok(Value::string(arg(a, 0).to_str()))));
    string.borrow_mut().insert(
        "fromCharCode".into(),
        Value::native(|_, _, a| {
            let mut s = String::new();
            for v in a {
                s.push(char::from_u32(v.to_num() as u32).unwrap_or('?'));
            }
            Ok(Value::string(s))
        }),
    );
    it.define_global("String", Value::Obj(string));
    for (name, keep) in [("encodeURIComponent", "-_.!~*'()"), ("encodeURI", "-_.!~*'();/?:@&=+$,#")] {
        it.define_global(
            name,
            Value::native(move |_, _, a| {
                let s = arg(a, 0).to_str();
                let mut out = String::new();
                for b in s.bytes() {
                    if b.is_ascii_alphanumeric() || keep.as_bytes().contains(&b) {
                        out.push(b as char);
                    } else {
                        out.push_str(&format!("%{:02X}", b));
                    }
                }
                Ok(Value::string(out))
            }),
        );
    }
    for name in ["decodeURIComponent", "decodeURI"] {
        it.define_global(
            name,
            Value::native(|_, _, a| {
                let s = arg(a, 0).to_str();
                let b = s.as_bytes();
                let mut out: Vec<u8> = Vec::new();
                let mut i = 0;
                while i < b.len() {
                    if b[i] == b'%' && i + 2 < b.len() {
                        let h = core::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|x| u8::from_str_radix(x, 16).ok());
                        if let Some(v) = h {
                            out.push(v);
                            i += 3;
                            continue;
                        }
                    }
                    out.push(b[i]);
                    i += 1;
                }
                Ok(Value::string(String::from_utf8_lossy(&out).to_string()))
            }),
        );
    }
    it.define_global(
        "parseInt",
        Value::native(|_, _, a| {
            let s = arg(a, 0).to_str();
            let radix = match arg(a, 1) {
                Value::Undef => 10,
                v => v.to_num() as u32,
            };
            let t = s.trim();
            let (neg, t) = if let Some(r) = t.strip_prefix('-') { (true, r) } else { (false, t.strip_prefix('+').unwrap_or(t)) };
            let (radix, t) = if radix == 16 || (radix == 10 && matches!(arg(a, 1), Value::Undef) && (t.starts_with("0x") || t.starts_with("0X"))) {
                (16, t.trim_start_matches("0x").trim_start_matches("0X"))
            } else {
                (if radix < 2 || radix > 36 { 10 } else { radix }, t)
            };
            let mut v = 0f64;
            let mut any = false;
            for c in t.chars() {
                match c.to_digit(radix) {
                    Some(d) => {
                        v = v * radix as f64 + d as f64;
                        any = true;
                    }
                    None => break,
                }
            }
            if !any {
                return Ok(Value::Num(f64::NAN));
            }
            Ok(Value::Num(if neg { -v } else { v }))
        }),
    );
    it.define_global(
        "parseFloat",
        Value::native(|_, _, a| {
            let s = arg(a, 0).to_str();
            let t = s.trim();
            let mut end = 0;
            let b = t.as_bytes();
            let mut seen_dot = false;
            let mut seen_e = false;
            while end < b.len() {
                let c = b[end];
                if c.is_ascii_digit() || ((c == b'-' || c == b'+') && (end == 0 || b[end - 1] == b'e' || b[end - 1] == b'E')) {
                    end += 1;
                } else if c == b'.' && !seen_dot && !seen_e {
                    seen_dot = true;
                    end += 1;
                } else if (c == b'e' || c == b'E') && !seen_e && end > 0 {
                    seen_e = true;
                    end += 1;
                } else {
                    break;
                }
            }
            Ok(Value::Num(t[..end].parse::<f64>().unwrap_or(f64::NAN)))
        }),
    );
    it.define_global("isNaN", Value::native(|_, _, a| Ok(Value::Bool(arg(a, 0).to_num().is_nan()))));
    it.define_global("isFinite", Value::native(|_, _, a| Ok(Value::Bool(arg(a, 0).to_num().is_finite()))));
    it.define_global("NaN", Value::Num(f64::NAN));
    it.define_global("Infinity", Value::Num(f64::INFINITY));
    it.define_global(
        "Error",
        Value::native(|_, _, a| Ok(Value::obj_from(alloc::vec![("name", Value::str("Error")), ("message", Value::string(arg(a, 0).to_str()))]))),
    );

    // Date
    let d = Value::new_obj();
    d.borrow_mut().insert("now".into(), Value::native(|it, _, _| Ok(Value::Num(it.now_ms as f64))));
    it.define_global("Date", Value::Obj(d));
}

#[inline]
pub fn arg(a: &[Value], i: usize) -> Value {
    a.get(i).cloned().unwrap_or(Value::Undef)
}

/// Create a bound method value (used when a method is read without being called).
pub fn bound_method(this: &Value, name: &str) -> Value {
    if !is_method(this, name) {
        return Value::Undef;
    }
    let t = this.clone();
    let n = name.to_string();
    Value::native(move |it, _, a| match call_method(it, &t, &n, a) {
        Some(r) => r,
        None => Ok(Value::Undef),
    })
}

fn is_method(this: &Value, name: &str) -> bool {
    match this {
        Value::Arr(_) => matches!(
            name,
            "push" | "pop" | "shift" | "unshift" | "slice" | "splice" | "concat" | "join" | "indexOf" | "lastIndexOf" | "includes"
                | "map" | "filter" | "forEach" | "reduce" | "find" | "findIndex" | "some" | "every" | "sort" | "reverse" | "fill"
                | "flat" | "at" | "toString" | "findLast"
        ),
        Value::Str(_) => matches!(
            name,
            "charAt" | "charCodeAt" | "indexOf" | "lastIndexOf" | "includes" | "slice" | "substring" | "substr" | "split"
                | "toUpperCase" | "toLowerCase" | "trim" | "startsWith" | "endsWith" | "replace" | "replaceAll" | "padStart"
                | "padEnd" | "repeat" | "at" | "toString" | "trimStart" | "trimEnd"
        ),
        Value::Num(_) => matches!(name, "toFixed" | "toString"),
        _ => false,
    }
}

pub fn func_method(this: &Value, name: &str) -> Value {
    let f = this.clone();
    match name {
        "call" => Value::native(move |it, _, a| {
            let t = arg(a, 0);
            it.call(&f, &t, if a.is_empty() { &[] } else { &a[1..] })
        }),
        "apply" => Value::native(move |it, _, a| {
            let t = arg(a, 0);
            let args = arg(a, 1).items();
            it.call(&f, &t, &args)
        }),
        "bind" => Value::native(move |_, _, a| {
            let f2 = f.clone();
            let t = arg(a, 0);
            let pre: Vec<Value> = if a.is_empty() { Vec::new() } else { a[1..].to_vec() };
            Ok(Value::native(move |it, _, b| {
                let mut all = pre.clone();
                all.extend_from_slice(b);
                it.call(&f2, &t, &all)
            }))
        }),
        _ => Value::Undef,
    }
}

fn norm_index(i: f64, len: usize) -> usize {
    if i.is_nan() {
        return 0;
    }
    if i < 0.0 {
        let r = len as f64 + i;
        if r < 0.0 {
            0
        } else {
            r as usize
        }
    } else if i as usize > len {
        len
    } else {
        i as usize
    }
}

fn cmp_default(a: &Value, b: &Value) -> core::cmp::Ordering {
    match (a, b) {
        (Value::Num(x), Value::Num(y)) => x.partial_cmp(y).unwrap_or(core::cmp::Ordering::Equal),
        _ => a.to_str().cmp(&b.to_str()),
    }
}

/// Call a built-in method on an array / string / number. None if no such method.
pub fn call_method(it: &mut Interp, this: &Value, name: &str, a: &[Value]) -> Option<Res> {
    if !is_method(this, name) {
        return None;
    }
    Some(match this {
        Value::Arr(arr) => array_method(it, arr, this, name, a),
        Value::Str(s) => string_method(s, name, a),
        Value::Num(n) => number_method(*n, name, a),
        _ => Ok(Value::Undef),
    })
}

fn number_method(n: f64, name: &str, a: &[Value]) -> Res {
    match name {
        "toFixed" => {
            let d = (arg(a, 0).to_num().max(0.0) as usize).min(20);
            Ok(Value::string(format!("{:.*}", d, n)))
        }
        "toString" => {
            let radix = match arg(a, 0) {
                Value::Undef => 10,
                v => v.to_num() as u32,
            };
            if radix == 10 || !(2..=36).contains(&radix) || n != math::floor(n) {
                return Ok(Value::string(num_to_string(n)));
            }
            let neg = n < 0.0;
            let mut v = n.abs() as u64;
            if v == 0 {
                return Ok(Value::str("0"));
            }
            let mut digits = Vec::new();
            while v > 0 {
                digits.push(core::char::from_digit((v % radix as u64) as u32, radix).unwrap());
                v /= radix as u64;
            }
            if neg {
                digits.push('-');
            }
            digits.reverse();
            Ok(Value::string(digits.into_iter().collect()))
        }
        _ => Ok(Value::Undef),
    }
}

fn string_method(s: &Rc<str>, name: &str, a: &[Value]) -> Res {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let sub = |from: usize, to: usize| -> Value { Value::string(chars[from.min(len)..to.min(len).max(from.min(len))].iter().collect()) };
    Ok(match name {
        "charAt" => {
            let i = arg(a, 0).to_num();
            let i = if i.is_nan() { 0.0 } else { i };
            if i >= 0.0 && (i as usize) < len {
                Value::string(chars[i as usize].to_string())
            } else {
                Value::str("")
            }
        }
        "at" => {
            let i = arg(a, 0).to_num();
            let idx = if i < 0.0 { len as f64 + i } else { i };
            if idx >= 0.0 && (idx as usize) < len {
                Value::string(chars[idx as usize].to_string())
            } else {
                Value::Undef
            }
        }
        "charCodeAt" => {
            let i = arg(a, 0).to_num();
            let i = if i.is_nan() { 0.0 } else { i };
            if i >= 0.0 && (i as usize) < len {
                Value::Num(chars[i as usize] as u32 as f64)
            } else {
                Value::Num(f64::NAN)
            }
        }
        "indexOf" | "includes" => {
            let needle = arg(a, 0).to_str();
            let start = if name == "indexOf" { norm_index(arg(a, 1).to_num(), len) } else { 0 };
            let hay: String = chars[start..].iter().collect();
            let pos = hay.find(&needle).map(|b| hay[..b].chars().count() + start);
            if name == "includes" {
                Value::Bool(pos.is_some())
            } else {
                Value::Num(pos.map(|p| p as f64).unwrap_or(-1.0))
            }
        }
        "lastIndexOf" => {
            let needle = arg(a, 0).to_str();
            match s.rfind(&needle) {
                Some(b) => Value::Num(s[..b].chars().count() as f64),
                None => Value::Num(-1.0),
            }
        }
        "slice" => {
            let f = norm_index(arg(a, 0).to_num(), len);
            let t = if matches!(arg(a, 1), Value::Undef) { len } else { norm_index(arg(a, 1).to_num(), len) };
            sub(f, t)
        }
        "substring" => {
            let mut f = arg(a, 0).to_num();
            let mut t = if matches!(arg(a, 1), Value::Undef) { len as f64 } else { arg(a, 1).to_num() };
            if f.is_nan() || f < 0.0 {
                f = 0.0;
            }
            if t.is_nan() || t < 0.0 {
                t = 0.0;
            }
            let (f, t) = (f as usize, t as usize);
            let (f, t) = if f > t { (t, f) } else { (f, t) };
            sub(f, t)
        }
        "substr" => {
            let f = norm_index(arg(a, 0).to_num(), len);
            let n = if matches!(arg(a, 1), Value::Undef) { len } else { arg(a, 1).to_num().max(0.0) as usize };
            sub(f, f.saturating_add(n))
        }
        "split" => {
            let sep = arg(a, 0);
            let parts: Vec<Value> = match sep {
                Value::Undef => alloc::vec![Value::Str(s.clone())],
                Value::Str(p) if p.is_empty() => chars.iter().map(|c| Value::string(c.to_string())).collect(),
                Value::Str(p) => s.split(&*p).map(Value::str).collect(),
                _ => alloc::vec![Value::Str(s.clone())],
            };
            Value::arr(parts)
        }
        "toUpperCase" => Value::string(s.to_uppercase()),
        "toLowerCase" => Value::string(s.to_lowercase()),
        "trim" => Value::str(s.trim()),
        "trimStart" => Value::str(s.trim_start()),
        "trimEnd" => Value::str(s.trim_end()),
        "startsWith" => Value::Bool(s.starts_with(&*arg(a, 0).to_str())),
        "endsWith" => Value::Bool(s.ends_with(&*arg(a, 0).to_str())),
        "replace" | "replaceAll" => {
            let from = arg(a, 0).to_str();
            let to = arg(a, 1).to_str();
            if from.is_empty() {
                Value::Str(s.clone())
            } else if name == "replace" {
                Value::string(s.replacen(&from, &to, 1))
            } else {
                Value::string(s.replace(&from, &to))
            }
        }
        "padStart" | "padEnd" => {
            let target = arg(a, 0).to_num().max(0.0) as usize;
            let pad = match arg(a, 1) {
                Value::Undef => " ".to_string(),
                v => v.to_str(),
            };
            if len >= target || pad.is_empty() {
                Value::Str(s.clone())
            } else {
                let need = target - len;
                let fill: String = pad.chars().cycle().take(need).collect();
                if name == "padStart" {
                    Value::string(format!("{}{}", fill, s))
                } else {
                    Value::string(format!("{}{}", s, fill))
                }
            }
        }
        "repeat" => Value::string(s.repeat((arg(a, 0).to_num().max(0.0) as usize).min(100_000))),
        "toString" => Value::Str(s.clone()),
        _ => Value::Undef,
    })
}

fn array_method(it: &mut Interp, arr: &ArrRef, this: &Value, name: &str, a: &[Value]) -> Res {
    match name {
        "push" => {
            let mut v = arr.borrow_mut();
            for x in a {
                v.push(x.clone());
            }
            Ok(Value::Num(v.len() as f64))
        }
        "pop" => Ok(arr.borrow_mut().pop().unwrap_or(Value::Undef)),
        "shift" => {
            let mut v = arr.borrow_mut();
            if v.is_empty() {
                Ok(Value::Undef)
            } else {
                Ok(v.remove(0))
            }
        }
        "unshift" => {
            let mut v = arr.borrow_mut();
            for (i, x) in a.iter().enumerate() {
                v.insert(i, x.clone());
            }
            Ok(Value::Num(v.len() as f64))
        }
        "slice" => {
            let v = arr.borrow();
            let f = norm_index(arg(a, 0).to_num(), v.len());
            let t = if matches!(arg(a, 1), Value::Undef) { v.len() } else { norm_index(arg(a, 1).to_num(), v.len()) };
            Ok(Value::arr(if f < t { v[f..t].to_vec() } else { Vec::new() }))
        }
        "splice" => {
            let mut v = arr.borrow_mut();
            let len = v.len();
            let f = norm_index(arg(a, 0).to_num(), len);
            let dc = if a.len() < 2 { len - f } else { (arg(a, 1).to_num().max(0.0) as usize).min(len - f) };
            let removed: Vec<Value> = v.drain(f..f + dc).collect();
            for (i, x) in a.iter().skip(2).enumerate() {
                v.insert(f + i, x.clone());
            }
            Ok(Value::arr(removed))
        }
        "concat" => {
            let mut out = arr.borrow().clone();
            for x in a {
                match x {
                    Value::Arr(o) => out.extend(o.borrow().iter().cloned()),
                    other => out.push(other.clone()),
                }
            }
            Ok(Value::arr(out))
        }
        "join" => {
            let sep = match arg(a, 0) {
                Value::Undef => ",".to_string(),
                v => v.to_str(),
            };
            let mut s = String::new();
            for (i, v) in arr.borrow().iter().enumerate() {
                if i > 0 {
                    s.push_str(&sep);
                }
                if !matches!(v, Value::Undef | Value::Null) {
                    s.push_str(&v.to_str());
                }
            }
            Ok(Value::string(s))
        }
        "toString" => Ok(Value::string(this.to_str())),
        "indexOf" | "includes" => {
            let needle = arg(a, 0);
            let pos = arr.borrow().iter().position(|x| strict_eq(x, &needle));
            if name == "includes" {
                Ok(Value::Bool(pos.is_some()))
            } else {
                Ok(Value::Num(pos.map(|p| p as f64).unwrap_or(-1.0)))
            }
        }
        "lastIndexOf" => {
            let needle = arg(a, 0);
            let pos = arr.borrow().iter().rposition(|x| strict_eq(x, &needle));
            Ok(Value::Num(pos.map(|p| p as f64).unwrap_or(-1.0)))
        }
        "at" => {
            let v = arr.borrow();
            let i = arg(a, 0).to_num();
            let idx = if i < 0.0 { v.len() as f64 + i } else { i };
            Ok(if idx >= 0.0 { v.get(idx as usize).cloned().unwrap_or(Value::Undef) } else { Value::Undef })
        }
        "reverse" => {
            arr.borrow_mut().reverse();
            Ok(this.clone())
        }
        "fill" => {
            let v = arg(a, 0);
            for x in arr.borrow_mut().iter_mut() {
                *x = v.clone();
            }
            Ok(this.clone())
        }
        "flat" => {
            let mut out = Vec::new();
            for x in arr.borrow().iter() {
                match x {
                    Value::Arr(i) => out.extend(i.borrow().iter().cloned()),
                    o => out.push(o.clone()),
                }
            }
            Ok(Value::arr(out))
        }
        "sort" => {
            let f = arg(a, 0);
            let mut v = arr.borrow().clone();
            if f.is_callable() {
                // insertion-merge sort that tolerates throwing comparators
                let mut err = None;
                merge_sort(&mut v, &mut |x, y| {
                    if err.is_some() {
                        return core::cmp::Ordering::Equal;
                    }
                    match it.call(&f, &Value::Undef, &[x.clone(), y.clone()]) {
                        Ok(r) => {
                            let n = r.to_num();
                            if n < 0.0 {
                                core::cmp::Ordering::Less
                            } else if n > 0.0 {
                                core::cmp::Ordering::Greater
                            } else {
                                core::cmp::Ordering::Equal
                            }
                        }
                        Err(e) => {
                            err = Some(e);
                            core::cmp::Ordering::Equal
                        }
                    }
                });
                if let Some(e) = err {
                    return Err(e);
                }
            } else {
                v.sort_by(cmp_default);
            }
            *arr.borrow_mut() = v;
            Ok(this.clone())
        }
        "map" | "filter" | "forEach" | "find" | "findIndex" | "findLast" | "some" | "every" | "reduce" => {
            let f = arg(a, 0);
            if !f.is_callable() {
                return Err(it.error("TypeError", "callback is not a function"));
            }
            let snapshot = arr.borrow().clone();
            match name {
                "reduce" => {
                    let mut iter = snapshot.into_iter().enumerate();
                    let mut acc = if a.len() > 1 {
                        a[1].clone()
                    } else {
                        match iter.next() {
                            Some((_, v)) => v,
                            None => return Err(it.error("TypeError", "reduce of empty array with no initial value")),
                        }
                    };
                    for (i, v) in iter {
                        acc = it.call(&f, &Value::Undef, &[acc, v, Value::Num(i as f64)])?;
                    }
                    Ok(acc)
                }
                "findLast" => {
                    for (i, v) in snapshot.into_iter().enumerate().rev() {
                        if it.call(&f, &Value::Undef, &[v.clone(), Value::Num(i as f64)])?.truthy() {
                            return Ok(v);
                        }
                    }
                    Ok(Value::Undef)
                }
                _ => {
                    let mut out = Vec::new();
                    for (i, v) in snapshot.into_iter().enumerate() {
                        let r = it.call(&f, &Value::Undef, &[v.clone(), Value::Num(i as f64), this.clone()])?;
                        match name {
                            "map" => out.push(r),
                            "filter" => {
                                if r.truthy() {
                                    out.push(v)
                                }
                            }
                            "find" => {
                                if r.truthy() {
                                    return Ok(v);
                                }
                            }
                            "findIndex" => {
                                if r.truthy() {
                                    return Ok(Value::Num(i as f64));
                                }
                            }
                            "some" => {
                                if r.truthy() {
                                    return Ok(Value::Bool(true));
                                }
                            }
                            "every" => {
                                if !r.truthy() {
                                    return Ok(Value::Bool(false));
                                }
                            }
                            _ => {}
                        }
                    }
                    Ok(match name {
                        "map" | "filter" => Value::arr(out),
                        "findIndex" => Value::Num(-1.0),
                        "some" => Value::Bool(false),
                        "every" => Value::Bool(true),
                        _ => Value::Undef,
                    })
                }
            }
        }
        _ => Ok(Value::Undef),
    }
}

fn merge_sort(v: &mut Vec<Value>, cmp: &mut dyn FnMut(&Value, &Value) -> core::cmp::Ordering) {
    let n = v.len();
    if n < 2 {
        return;
    }
    let mut right = v.split_off(n / 2);
    merge_sort(v, cmp);
    merge_sort(&mut right, cmp);
    let left = core::mem::take(v);
    let mut out = Vec::with_capacity(n);
    let (mut i, mut j) = (0, 0);
    while i < left.len() && j < right.len() {
        if cmp(&left[i], &right[j]) != core::cmp::Ordering::Greater {
            out.push(left[i].clone());
            i += 1;
        } else {
            out.push(right[j].clone());
            j += 1;
        }
    }
    out.extend_from_slice(&left[i..]);
    out.extend_from_slice(&right[j..]);
    *v = out;
}
