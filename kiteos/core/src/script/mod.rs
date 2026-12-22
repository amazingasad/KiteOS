//! KiteScript: the JavaScript-like language KiteOS apps (and the browser's
//! page scripts) are written in. Tree-walking interpreter with closures,
//! objects, arrays, template strings, try/catch and an execution budget.
pub mod builtins;
pub mod interp;
pub mod json;
pub mod lexer;
pub mod parser;
pub mod promise;

pub use interp::Interp;

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::RefCell;

pub type ObjRef = Rc<RefCell<BTreeMap<String, Value>>>;
pub type ArrRef = Rc<RefCell<Vec<Value>>>;
pub type Res = Result<Value, Value>;
pub type NativeFn = dyn Fn(&mut Interp, &Value, &[Value]) -> Res;

pub struct Closure {
    pub def: Rc<parser::FuncDef>,
    pub env: Rc<interp::Env>,
}

#[derive(Clone)]
pub enum Value {
    Undef,
    Null,
    Bool(bool),
    Num(f64),
    Str(Rc<str>),
    Arr(ArrRef),
    Obj(ObjRef),
    Func(Rc<Closure>),
    Native(Rc<NativeFn>),
}

impl Default for Value {
    fn default() -> Self {
        Value::Undef
    }
}

impl core::fmt::Debug for Value {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", self.display())
    }
}

pub fn num_to_string(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_string();
    }
    if n.is_infinite() {
        return if n > 0.0 { "Infinity".to_string() } else { "-Infinity".to_string() };
    }
    if n == crate::math::floor(n) && n.abs() < 1e15 {
        return format!("{}", n as i64);
    }
    format!("{}", n)
}

impl Value {
    pub fn str(s: &str) -> Value {
        Value::Str(Rc::from(s))
    }
    pub fn string(s: String) -> Value {
        Value::Str(Rc::from(s.as_str()))
    }
    pub fn new_obj() -> ObjRef {
        Rc::new(RefCell::new(BTreeMap::new()))
    }
    pub fn obj_from(pairs: Vec<(&str, Value)>) -> Value {
        let o = Value::new_obj();
        for (k, v) in pairs {
            o.borrow_mut().insert(k.to_string(), v);
        }
        Value::Obj(o)
    }
    pub fn arr(v: Vec<Value>) -> Value {
        Value::Arr(Rc::new(RefCell::new(v)))
    }
    pub fn native<F: Fn(&mut Interp, &Value, &[Value]) -> Res + 'static>(f: F) -> Value {
        Value::Native(Rc::new(f))
    }
    pub fn truthy(&self) -> bool {
        match self {
            Value::Undef | Value::Null => false,
            Value::Bool(b) => *b,
            Value::Num(n) => *n != 0.0 && !n.is_nan(),
            Value::Str(s) => !s.is_empty(),
            _ => true,
        }
    }
    pub fn to_num(&self) -> f64 {
        match self {
            Value::Undef => f64::NAN,
            Value::Null => 0.0,
            Value::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            Value::Num(n) => *n,
            Value::Str(s) => {
                let t = s.trim();
                if t.is_empty() {
                    0.0
                } else if let Some(h) = t.strip_prefix("0x") {
                    i64::from_str_radix(h, 16).map(|v| v as f64).unwrap_or(f64::NAN)
                } else {
                    t.parse::<f64>().unwrap_or(f64::NAN)
                }
            }
            _ => f64::NAN,
        }
    }
    pub fn as_f32(&self) -> f32 {
        let n = self.to_num();
        if n.is_nan() {
            0.0
        } else {
            n as f32
        }
    }
    pub fn as_i32(&self) -> i32 {
        let n = self.to_num();
        if n.is_nan() {
            0
        } else {
            n as i32
        }
    }
    pub fn to_str(&self) -> String {
        match self {
            Value::Undef => "undefined".to_string(),
            Value::Null => "null".to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Num(n) => num_to_string(*n),
            Value::Str(s) => s.to_string(),
            Value::Arr(a) => {
                let mut out = String::new();
                for (i, v) in a.borrow().iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    if !matches!(v, Value::Undef | Value::Null) {
                        out.push_str(&v.to_str());
                    }
                }
                out
            }
            Value::Obj(_) => "[object Object]".to_string(),
            Value::Func(_) | Value::Native(_) => "function".to_string(),
        }
    }
    /// Debug-friendly rendering (console.log).
    pub fn display(&self) -> String {
        match self {
            Value::Str(s) => s.to_string(),
            Value::Arr(_) | Value::Obj(_) => json::stringify(self, false).unwrap_or_else(|| self.to_str()),
            other => other.to_str(),
        }
    }
    pub fn type_of(&self) -> &'static str {
        match self {
            Value::Undef => "undefined",
            Value::Null => "object",
            Value::Bool(_) => "boolean",
            Value::Num(_) => "number",
            Value::Str(_) => "string",
            Value::Func(_) | Value::Native(_) => "function",
            _ => "object",
        }
    }
    pub fn is_callable(&self) -> bool {
        match self {
            Value::Func(_) | Value::Native(_) => true,
            Value::Obj(o) => o.borrow().contains_key("__call"),
            _ => false,
        }
    }
    pub fn get(&self, key: &str) -> Value {
        match self {
            Value::Obj(o) => o.borrow().get(key).cloned().unwrap_or(Value::Undef),
            _ => Value::Undef,
        }
    }
    pub fn set(&self, key: &str, v: Value) {
        if let Value::Obj(o) = self {
            o.borrow_mut().insert(key.to_string(), v);
        }
    }
    pub fn get_str(&self, key: &str) -> Option<String> {
        match self.get(key) {
            Value::Str(s) => Some(s.to_string()),
            Value::Num(n) => Some(num_to_string(n)),
            _ => None,
        }
    }
    pub fn get_f32(&self, key: &str, default: f32) -> f32 {
        match self.get(key) {
            Value::Num(n) => n as f32,
            Value::Bool(b) => {
                if b {
                    1.0
                } else {
                    0.0
                }
            }
            _ => default,
        }
    }
    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        match self.get(key) {
            Value::Undef => default,
            v => v.truthy(),
        }
    }
    pub fn items(&self) -> Vec<Value> {
        match self {
            Value::Arr(a) => a.borrow().clone(),
            _ => Vec::new(),
        }
    }
}

pub fn strict_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Undef, Value::Undef) | (Value::Null, Value::Null) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Num(x), Value::Num(y)) => x == y,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Arr(x), Value::Arr(y)) => Rc::ptr_eq(x, y),
        (Value::Obj(x), Value::Obj(y)) => Rc::ptr_eq(x, y),
        (Value::Func(x), Value::Func(y)) => Rc::ptr_eq(x, y),
        (Value::Native(x), Value::Native(y)) => Rc::ptr_eq(x, y),
        _ => false,
    }
}

pub fn loose_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Undef | Value::Null, Value::Undef | Value::Null) => true,
        (Value::Undef | Value::Null, _) | (_, Value::Undef | Value::Null) => false,
        (Value::Num(_), Value::Str(_)) | (Value::Str(_), Value::Num(_)) | (Value::Bool(_), _) | (_, Value::Bool(_)) => {
            if matches!((a, b), (Value::Obj(_) | Value::Arr(_), _) | (_, Value::Obj(_) | Value::Arr(_))) {
                return false;
            }
            a.to_num() == b.to_num()
        }
        _ => strict_eq(a, b),
    }
}
