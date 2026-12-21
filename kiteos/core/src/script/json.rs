//! JSON for KiteScript values (used by manifests, settings storage and JSON.parse).
use super::*;
use alloc::string::String;

pub fn stringify(v: &Value, pretty: bool) -> Option<String> {
    let mut out = String::new();
    if write(v, &mut out, pretty, 0, 0) {
        Some(out)
    } else {
        None
    }
}

fn indent(out: &mut String, pretty: bool, depth: usize) {
    if pretty {
        out.push('\n');
        for _ in 0..depth {
            out.push_str("  ");
        }
    }
}

pub fn quote(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write(v: &Value, out: &mut String, pretty: bool, depth: usize, level: usize) -> bool {
    if depth > 24 {
        out.push_str("null");
        return true;
    }
    match v {
        Value::Undef | Value::Func(_) | Value::Native(_) => return false,
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Num(n) => {
            if n.is_finite() {
                out.push_str(&num_to_string(*n))
            } else {
                out.push_str("null")
            }
        }
        Value::Str(s) => quote(s, out),
        Value::Arr(a) => {
            out.push('[');
            let a = a.borrow();
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                indent(out, pretty, level + 1);
                if !write(x, out, pretty, depth + 1, level + 1) {
                    out.push_str("null");
                }
            }
            if !a.is_empty() {
                indent(out, pretty, level);
            }
            out.push(']');
        }
        Value::Obj(o) => {
            out.push('{');
            let mut first = true;
            for (k, x) in o.borrow().iter() {
                let mut tmp = String::new();
                if !write(x, &mut tmp, pretty, depth + 1, level + 1) {
                    continue;
                }
                if !first {
                    out.push(',');
                }
                first = false;
                indent(out, pretty, level + 1);
                quote(k, out);
                out.push(':');
                if pretty {
                    out.push(' ');
                }
                out.push_str(&tmp);
            }
            if !first {
                indent(out, pretty, level);
            }
            out.push('}');
        }
    }
    true
}

pub fn parse(src: &str) -> Result<Value, String> {
    let c: Vec<char> = src.chars().collect();
    let mut i = 0;
    ws(&c, &mut i);
    let v = value(&c, &mut i, 0)?;
    ws(&c, &mut i);
    if i != c.len() {
        return Err(format!("JSON: trailing data at {}", i));
    }
    Ok(v)
}

fn ws(c: &[char], i: &mut usize) {
    while *i < c.len() && c[*i].is_whitespace() {
        *i += 1;
    }
}

fn value(c: &[char], i: &mut usize, depth: usize) -> Result<Value, String> {
    if depth > 64 {
        return Err("JSON: too deep".into());
    }
    if *i >= c.len() {
        return Err("JSON: unexpected end".into());
    }
    match c[*i] {
        '{' => {
            *i += 1;
            let o = Value::new_obj();
            ws(c, i);
            if *i < c.len() && c[*i] == '}' {
                *i += 1;
                return Ok(Value::Obj(o));
            }
            loop {
                ws(c, i);
                let k = match value(c, i, depth + 1)? {
                    Value::Str(s) => s.to_string(),
                    _ => return Err("JSON: key must be string".into()),
                };
                ws(c, i);
                if *i >= c.len() || c[*i] != ':' {
                    return Err("JSON: expected ':'".into());
                }
                *i += 1;
                ws(c, i);
                let v = value(c, i, depth + 1)?;
                o.borrow_mut().insert(k, v);
                ws(c, i);
                if *i < c.len() && c[*i] == ',' {
                    *i += 1;
                    continue;
                }
                if *i < c.len() && c[*i] == '}' {
                    *i += 1;
                    return Ok(Value::Obj(o));
                }
                return Err("JSON: expected ',' or '}'".into());
            }
        }
        '[' => {
            *i += 1;
            let mut v = Vec::new();
            ws(c, i);
            if *i < c.len() && c[*i] == ']' {
                *i += 1;
                return Ok(Value::arr(v));
            }
            loop {
                ws(c, i);
                v.push(value(c, i, depth + 1)?);
                ws(c, i);
                if *i < c.len() && c[*i] == ',' {
                    *i += 1;
                    continue;
                }
                if *i < c.len() && c[*i] == ']' {
                    *i += 1;
                    return Ok(Value::arr(v));
                }
                return Err("JSON: expected ',' or ']'".into());
            }
        }
        '"' => {
            *i += 1;
            let mut s = String::new();
            while *i < c.len() && c[*i] != '"' {
                if c[*i] == '\\' && *i + 1 < c.len() {
                    *i += 1;
                    match c[*i] {
                        'n' => s.push('\n'),
                        't' => s.push('\t'),
                        'r' => s.push('\r'),
                        'b' => s.push('\u{8}'),
                        'f' => s.push('\u{c}'),
                        'u' => {
                            if *i + 4 < c.len() {
                                let h: String = c[*i + 1..*i + 5].iter().collect();
                                let cp = u32::from_str_radix(&h, 16).map_err(|_| "JSON: bad \\u")?;
                                s.push(char::from_u32(cp).unwrap_or('?'));
                                *i += 4;
                            }
                        }
                        o => s.push(o),
                    }
                } else {
                    s.push(c[*i]);
                }
                *i += 1;
            }
            if *i >= c.len() {
                return Err("JSON: unterminated string".into());
            }
            *i += 1;
            Ok(Value::string(s))
        }
        't' if c[*i..].starts_with(&['t', 'r', 'u', 'e']) => {
            *i += 4;
            Ok(Value::Bool(true))
        }
        'f' if c[*i..].starts_with(&['f', 'a', 'l', 's', 'e']) => {
            *i += 5;
            Ok(Value::Bool(false))
        }
        'n' if c[*i..].starts_with(&['n', 'u', 'l', 'l']) => {
            *i += 4;
            Ok(Value::Null)
        }
        _ => {
            let st = *i;
            while *i < c.len() && (c[*i].is_ascii_digit() || matches!(c[*i], '-' | '+' | '.' | 'e' | 'E')) {
                *i += 1;
            }
            let s: String = c[st..*i].iter().collect();
            s.parse::<f64>().map(Value::Num).map_err(|_| format!("JSON: unexpected '{}' at {}", c.get(st).copied().unwrap_or('?'), st))
        }
    }
}
