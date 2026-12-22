//! Tree-walking evaluator for KiteScript.
use super::parser::*;
use super::*;
use crate::math::Rng;
use alloc::boxed::Box;

pub struct Slot {
    v: Value,
    konst: bool,
}

pub struct Env {
    vars: RefCell<BTreeMap<Rc<str>, Slot>>,
    parent: Option<Rc<Env>>,
}

impl Env {
    pub fn new(parent: Option<Rc<Env>>) -> Rc<Env> {
        Rc::new(Env { vars: RefCell::new(BTreeMap::new()), parent })
    }
    pub fn declare(&self, name: &Rc<str>, v: Value, konst: bool) {
        self.vars.borrow_mut().insert(name.clone(), Slot { v, konst });
    }
    pub fn declare_str(&self, name: &str, v: Value) {
        self.vars.borrow_mut().insert(Rc::from(name), Slot { v, konst: false });
    }
    pub fn lookup(&self, name: &str) -> Option<Value> {
        let mut e: &Env = self;
        loop {
            if let Some(s) = e.vars.borrow().get(name) {
                return Some(s.v.clone());
            }
            match &e.parent {
                Some(p) => e = p,
                None => return None,
            }
        }
    }
    fn assign(&self, name: &str, v: Value) -> Result<(), &'static str> {
        let mut e: &Env = self;
        loop {
            if let Some(s) = e.vars.borrow_mut().get_mut(name) {
                if s.konst {
                    return Err("const");
                }
                s.v = v;
                return Ok(());
            }
            match &e.parent {
                Some(p) => e = p,
                None => return Err("undeclared"),
            }
        }
    }
}

pub enum Flow {
    Normal,
    Return(Value),
    Break,
    Continue,
}

pub struct Interp {
    pub globals: Rc<Env>,
    pub steps: u64,
    pub limit: u64,
    pub halted: bool,
    pub logs: Vec<String>,
    pub now_ms: u64,
    pub rng: Rng,
    pub(crate) depth: u32,
    pub(crate) micro: alloc::collections::VecDeque<super::promise::Micro>,
    pub(crate) in_micro: bool,
    pub(crate) await_vals: BTreeMap<usize, Value>,
}

impl Interp {
    pub fn new() -> Interp {
        let mut it = Interp {
            globals: Env::new(None),
            steps: 0,
            limit: 30_000_000,
            halted: false,
            logs: Vec::new(),
            now_ms: 0,
            rng: Rng::new(0x1234_5678_9abc_def1),
            depth: 0,
            micro: alloc::collections::VecDeque::new(),
            in_micro: false,
            await_vals: BTreeMap::new(),
        };
        builtins::install(&mut it);
        super::promise::install(&mut it);
        it
    }

    pub fn define_global(&mut self, name: &str, v: Value) {
        self.globals.declare_str(name, v);
    }
    pub fn global(&self, name: &str) -> Option<Value> {
        self.globals.lookup(name)
    }
    pub fn begin_event(&mut self) {
        self.steps = 0;
        self.halted = false;
    }

    pub fn error(&self, kind: &str, msg: &str) -> Value {
        Value::obj_from(alloc::vec![("name", Value::str(kind)), ("message", Value::str(msg))])
    }
    fn throw<T>(&self, kind: &str, msg: &str) -> Result<T, Value> {
        Err(self.error(kind, msg))
    }

    /// Parse and run a program in the global scope.
    pub fn run(&mut self, src: &str) -> Result<(), String> {
        let prog = parse_program(src)?;
        let env = self.globals.clone();
        self.hoist(&prog, &env);
        // Keep the AST alive for closures: closures hold Rc<FuncDef>, statements need not persist.
        // depth is raised while the program runs so microtasks only drain once it has finished.
        self.depth += 1;
        for s in prog.iter() {
            match self.exec(s, &env) {
                Ok(_) => {}
                Err(v) => {
                    self.depth -= 1;
                    return Err(format!("{}: {}", v.get("name").to_str(), v.get("message").to_str()));
                }
            }
        }
        self.depth -= 1;
        if !self.micro.is_empty() {
            self.run_microtasks();
        }
        Ok(())
    }

    /// Evaluate a single expression string against globals (used by tests and tools).
    pub fn eval_str(&mut self, src: &str) -> Result<Value, String> {
        let e = parse_expression(src)?;
        let env = self.globals.clone();
        self.eval(&e, &env).map_err(|v| format!("{}: {}", v.get("name").to_str(), v.get("message").to_str()))
    }

    pub fn call_global(&mut self, name: &str, args: &[Value]) -> Option<Res> {
        let f = self.globals.lookup(name)?;
        if !f.is_callable() {
            return None;
        }
        Some(self.call(&f, &Value::Undef, args))
    }

    pub fn call(&mut self, f: &Value, this: &Value, args: &[Value]) -> Res {
        let r = self.call_inner(f, this, args);
        if self.depth == 0 && !self.in_micro && !self.micro.is_empty() {
            self.run_microtasks();
        }
        r
    }

    fn call_inner(&mut self, f: &Value, this: &Value, args: &[Value]) -> Res {
        match f {
            Value::Native(n) => {
                let n = n.clone();
                n(self, this, args)
            }
            Value::Func(c) => self.call_closure(c, this, args),
            Value::Obj(o) => {
                let f = o.borrow().get("__call").cloned();
                match f {
                    Some(f) => self.call(&f, this, args),
                    None => self.throw("TypeError", "value is not a function"),
                }
            }
            _ => self.throw("TypeError", "value is not a function"),
        }
    }

    fn call_closure(&mut self, c: &Rc<Closure>, this: &Value, args: &[Value]) -> Res {
        if self.depth > 160 {
            return self.throw("RangeError", "call stack exceeded");
        }
        let env = Env::new(Some(c.env.clone()));
        if !c.def.arrow {
            env.declare_str("this", this.clone());
            env.declare_str("arguments", Value::arr(args.to_vec()));
        }
        for (i, (name, def)) in c.def.params.iter().enumerate() {
            let v = match args.get(i) {
                Some(Value::Undef) | None => match def {
                    Some(d) => self.eval(d, &env)?,
                    None => Value::Undef,
                },
                Some(v) => v.clone(),
            };
            env.declare(name, v, false);
        }
        if c.def.is_async {
            return Ok(self.start_async(c, env));
        }
        self.depth += 1;
        let r = match &c.def.body {
            FuncBody::Expr(e) => self.eval(e, &env),
            FuncBody::Block(b) => {
                self.hoist(b, &env);
                let mut result = Ok(Value::Undef);
                for s in b.iter() {
                    match self.exec(s, &env) {
                        Ok(Flow::Return(v)) => {
                            result = Ok(v);
                            break;
                        }
                        Ok(_) => {}
                        Err(e) => {
                            result = Err(e);
                            break;
                        }
                    }
                }
                result
            }
        };
        self.depth -= 1;
        r
    }

    pub(crate) fn hoist(&mut self, stmts: &[Stmt], env: &Rc<Env>) {
        for s in stmts {
            if let Stmt::Func(def) = s {
                if let Some(n) = &def.name {
                    let f = Value::Func(Rc::new(Closure { def: def.clone(), env: env.clone() }));
                    env.declare(n, f, false);
                }
            }
        }
    }

    #[inline]
    fn tick(&mut self) -> Result<(), Value> {
        self.steps += 1;
        if self.steps > self.limit {
            self.halted = true;
            return Err(self.error("TimeoutError", "script execution budget exceeded"));
        }
        Ok(())
    }

    fn exec_block(&mut self, stmts: &[Stmt], env: &Rc<Env>) -> Result<Flow, Value> {
        let inner = Env::new(Some(env.clone()));
        self.hoist(stmts, &inner);
        for s in stmts {
            match self.exec(s, &inner)? {
                Flow::Normal => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Normal)
    }

    pub(crate) fn exec(&mut self, s: &Stmt, env: &Rc<Env>) -> Result<Flow, Value> {
        self.tick()?;
        match s {
            Stmt::Expr(e) => {
                self.eval(e, env)?;
                Ok(Flow::Normal)
            }
            Stmt::Var(decls, konst) => {
                for (n, init) in decls {
                    let v = match init {
                        Some(e) => self.eval(e, env)?,
                        None => Value::Undef,
                    };
                    env.declare(n, v, *konst);
                }
                Ok(Flow::Normal)
            }
            Stmt::Func(def) => {
                // hoisted already for blocks/programs; harmless re-declare for single-statement bodies
                if let Some(n) = &def.name {
                    if env.vars.borrow().get(n.as_ref()).is_none() {
                        let f = Value::Func(Rc::new(Closure { def: def.clone(), env: env.clone() }));
                        env.declare(n, f, false);
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::If(c, t, e) => {
                if self.eval(c, env)?.truthy() {
                    self.exec(t, env)
                } else if let Some(e) = e {
                    self.exec(e, env)
                } else {
                    Ok(Flow::Normal)
                }
            }
            Stmt::While(c, body) => {
                while self.eval(c, env)?.truthy() {
                    match self.exec(body, env)? {
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        _ => {}
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::DoWhile(body, c) => {
                loop {
                    match self.exec(body, env)? {
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        _ => {}
                    }
                    if !self.eval(c, env)?.truthy() {
                        break;
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::For { init, cond, update, body } => {
                let lenv = Env::new(Some(env.clone()));
                if let Some(i) = init {
                    self.exec(i, &lenv)?;
                }
                loop {
                    if let Some(c) = cond {
                        if !self.eval(c, &lenv)?.truthy() {
                            break;
                        }
                    }
                    match self.exec(body, &lenv)? {
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        _ => {}
                    }
                    if let Some(u) = update {
                        self.eval(u, &lenv)?;
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::ForOf { name, iter, body, is_in } => {
                let it = self.eval(iter, env)?;
                let items: Vec<Value> = match (&it, is_in) {
                    (Value::Arr(a), false) => a.borrow().clone(),
                    (Value::Arr(a), true) => (0..a.borrow().len()).map(|i| Value::string(i.to_string())).collect(),
                    (Value::Str(s), false) => s.chars().map(|c| Value::string(c.to_string())).collect(),
                    (Value::Obj(o), true) => o.borrow().keys().map(|k| Value::str(k)).collect(),
                    (Value::Undef | Value::Null, _) => Vec::new(),
                    _ => return self.throw("TypeError", "value is not iterable"),
                };
                for item in items {
                    let ienv = Env::new(Some(env.clone()));
                    ienv.declare(name, item, false);
                    match self.exec(body, &ienv)? {
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        _ => {}
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::Block(b) => self.exec_block(b, env),
            Stmt::Return(e) => {
                let v = match e {
                    Some(e) => self.eval(e, env)?,
                    None => Value::Undef,
                };
                Ok(Flow::Return(v))
            }
            Stmt::Break => Ok(Flow::Break),
            Stmt::Continue => Ok(Flow::Continue),
            Stmt::Throw(e) => {
                let v = self.eval(e, env)?;
                Err(v)
            }
            Stmt::Try { block, catch, finally } => {
                let mut result = self.exec_block(block, env);
                if let Err(ex) = &result {
                    if !self.halted {
                        if let Some((name, cb)) = catch {
                            let cenv = Env::new(Some(env.clone()));
                            cenv.declare(name, ex.clone(), false);
                            self.hoist(cb, &cenv);
                            let mut r2 = Ok(Flow::Normal);
                            for st in cb {
                                match self.exec(st, &cenv) {
                                    Ok(Flow::Normal) => {}
                                    other => {
                                        r2 = other;
                                        break;
                                    }
                                }
                            }
                            result = r2;
                        }
                    }
                }
                if let Some(f) = finally {
                    match self.exec_block(f, env)? {
                        Flow::Normal => {}
                        other => return Ok(other),
                    }
                }
                result
            }
            Stmt::Switch(d, cases) => {
                let dv = self.eval(d, env)?;
                let senv = Env::new(Some(env.clone()));
                let mut matched = None;
                for (i, (t, _)) in cases.iter().enumerate() {
                    if let Some(t) = t {
                        let tv = self.eval(t, &senv)?;
                        if strict_eq(&dv, &tv) {
                            matched = Some(i);
                            break;
                        }
                    }
                }
                if matched.is_none() {
                    matched = cases.iter().position(|(t, _)| t.is_none());
                }
                if let Some(start) = matched {
                    for (_, body) in cases[start..].iter() {
                        for st in body {
                            match self.exec(st, &senv)? {
                                Flow::Normal => {}
                                Flow::Break => return Ok(Flow::Normal),
                                other => return Ok(other),
                            }
                        }
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::Empty => Ok(Flow::Normal),
        }
    }

    // ---------------------------------------------------------------- eval
    pub fn eval(&mut self, e: &Expr, env: &Rc<Env>) -> Res {
        self.tick()?;
        match e {
            Expr::Num(n) => Ok(Value::Num(*n)),
            Expr::Str(s) => Ok(Value::Str(s.clone())),
            Expr::Bool(b) => Ok(Value::Bool(*b)),
            Expr::Null => Ok(Value::Null),
            Expr::Undef => Ok(Value::Undef),
            Expr::This => Ok(env.lookup("this").unwrap_or(Value::Undef)),
            Expr::Template(parts) => {
                let mut s = String::new();
                for p in parts {
                    match p {
                        TplPart::Str(x) => s.push_str(x),
                        TplPart::Expr(e) => s.push_str(&self.eval(e, env)?.to_str()),
                    }
                }
                Ok(Value::string(s))
            }
            Expr::Ident(n) => match env.lookup(n) {
                Some(v) => Ok(v),
                None => {
                    let m = format!("{} is not defined", n);
                    self.throw("ReferenceError", &m)
                }
            },
            Expr::Array(items) => {
                let mut v = Vec::with_capacity(items.len());
                for it in items {
                    if let Expr::Spread(inner) = it {
                        let sv = self.eval(inner, env)?;
                        match sv {
                            Value::Arr(a) => v.extend(a.borrow().iter().cloned()),
                            Value::Str(s) => v.extend(s.chars().map(|c| Value::string(c.to_string()))),
                            _ => return self.throw("TypeError", "spread of non-iterable"),
                        }
                    } else {
                        v.push(self.eval(it, env)?);
                    }
                }
                Ok(Value::arr(v))
            }
            Expr::Object(props) => {
                let o = Value::new_obj();
                for (k, ve) in props {
                    match k {
                        PropKey::Name(n) => {
                            let v = self.eval(ve, env)?;
                            o.borrow_mut().insert(n.to_string(), v);
                        }
                        PropKey::Computed(ke) => {
                            let kv = self.eval(ke, env)?.to_str();
                            let v = self.eval(ve, env)?;
                            o.borrow_mut().insert(kv, v);
                        }
                        PropKey::Spread => {
                            if let Value::Obj(src) = self.eval(ve, env)? {
                                for (kk, vv) in src.borrow().iter() {
                                    o.borrow_mut().insert(kk.clone(), vv.clone());
                                }
                            }
                        }
                    }
                }
                Ok(Value::Obj(o))
            }
            Expr::Func(def) => Ok(Value::Func(Rc::new(Closure { def: def.clone(), env: env.clone() }))),
            Expr::Spread(_) => self.throw("SyntaxError", "unexpected spread"),
            Expr::Await(n) => match self.await_vals.get(&(e as *const Expr as usize)) {
                Some(v) => Ok(v.clone()),
                None => {
                    let _ = n;
                    self.throw("SyntaxError", "await is not supported at this position")
                }
            },
            Expr::Typeof(inner) => {
                if let Expr::Ident(n) = &**inner {
                    return Ok(Value::str(env.lookup(n).map(|v| v.type_of()).unwrap_or("undefined")));
                }
                Ok(Value::str(self.eval(inner, env)?.type_of()))
            }
            Expr::Unary(op, inner) => {
                if *op == "delete" {
                    match &**inner {
                        Expr::Member(o, n, _) => {
                            if let Value::Obj(m) = self.eval(o, env)? {
                                m.borrow_mut().remove(n.as_ref());
                            }
                        }
                        Expr::Index(o, k, _) => {
                            let ov = self.eval(o, env)?;
                            let kv = self.eval(k, env)?.to_str();
                            if let Value::Obj(m) = ov {
                                m.borrow_mut().remove(&kv);
                            }
                        }
                        _ => {}
                    }
                    return Ok(Value::Bool(true));
                }
                let v = self.eval(inner, env)?;
                Ok(match *op {
                    "!" => Value::Bool(!v.truthy()),
                    "-" => Value::Num(-v.to_num()),
                    "+" => Value::Num(v.to_num()),
                    "~" => Value::Num(!(to_i32(v.to_num())) as f64),
                    _ => Value::Undef,
                })
            }
            Expr::Binary(op, l, r) => {
                let a = self.eval(l, env)?;
                let b = self.eval(r, env)?;
                self.binop(op, &a, &b)
            }
            Expr::Logic(op, l, r) => {
                let a = self.eval(l, env)?;
                match *op {
                    "&&" => {
                        if a.truthy() {
                            self.eval(r, env)
                        } else {
                            Ok(a)
                        }
                    }
                    "||" => {
                        if a.truthy() {
                            Ok(a)
                        } else {
                            self.eval(r, env)
                        }
                    }
                    _ => {
                        if matches!(a, Value::Undef | Value::Null) {
                            self.eval(r, env)
                        } else {
                            Ok(a)
                        }
                    }
                }
            }
            Expr::Cond(c, a, b) => {
                if self.eval(c, env)?.truthy() {
                    self.eval(a, env)
                } else {
                    self.eval(b, env)
                }
            }
            Expr::Assign(target, op, rhs) => {
                let newv = match op {
                    None => self.eval(rhs, env)?,
                    Some(o) => {
                        let cur = self.eval(target, env)?;
                        match *o {
                            "&&" => {
                                if !cur.truthy() {
                                    return Ok(cur);
                                }
                                self.eval(rhs, env)?
                            }
                            "||" => {
                                if cur.truthy() {
                                    return Ok(cur);
                                }
                                self.eval(rhs, env)?
                            }
                            "??" => {
                                if !matches!(cur, Value::Undef | Value::Null) {
                                    return Ok(cur);
                                }
                                self.eval(rhs, env)?
                            }
                            _ => {
                                let r = self.eval(rhs, env)?;
                                self.binop(o, &cur, &r)?
                            }
                        }
                    }
                };
                self.store(target, newv.clone(), env)?;
                Ok(newv)
            }
            Expr::Update { target, inc, prefix } => {
                let cur = self.eval(target, env)?.to_num();
                let nv = if *inc { cur + 1.0 } else { cur - 1.0 };
                self.store(target, Value::Num(nv), env)?;
                Ok(Value::Num(if *prefix { nv } else { cur }))
            }
            Expr::Member(o, name, opt) => {
                let ov = self.eval(o, env)?;
                if *opt && matches!(ov, Value::Undef | Value::Null) {
                    return Ok(Value::Undef);
                }
                self.get_member(&ov, name)
            }
            Expr::Index(o, k, opt) => {
                let ov = self.eval(o, env)?;
                if *opt && matches!(ov, Value::Undef | Value::Null) {
                    return Ok(Value::Undef);
                }
                let kv = self.eval(k, env)?;
                self.get_index(&ov, &kv)
            }
            Expr::Call(callee, args, optional) => {
                match &**callee {
                    Expr::Member(o, name, opt) => {
                        let ov = self.eval(o, env)?;
                        if *opt && matches!(ov, Value::Undef | Value::Null) {
                            return Ok(Value::Undef);
                        }
                        let argv = self.eval_args(args, env)?;
                        if matches!(ov, Value::Arr(_) | Value::Str(_) | Value::Num(_)) {
                            if let Some(r) = builtins::call_method(self, &ov, name, &argv) {
                                return r;
                            }
                        }
                        let f = self.get_member(&ov, name)?;
                        if *optional && matches!(f, Value::Undef | Value::Null) {
                            return Ok(Value::Undef);
                        }
                        if !f.is_callable() {
                            let m = format!("{} is not a function", name);
                            return self.throw("TypeError", &m);
                        }
                        self.call(&f, &ov, &argv)
                    }
                    Expr::Index(o, k, _) => {
                        let ov = self.eval(o, env)?;
                        let kv = self.eval(k, env)?;
                        let argv = self.eval_args(args, env)?;
                        let f = self.get_index(&ov, &kv)?;
                        if !f.is_callable() {
                            return self.throw("TypeError", "value is not a function");
                        }
                        self.call(&f, &ov, &argv)
                    }
                    other => {
                        let f = self.eval(other, env)?;
                        let argv = self.eval_args(args, env)?;
                        if *optional && matches!(f, Value::Undef | Value::Null) {
                            return Ok(Value::Undef);
                        }
                        if !f.is_callable() {
                            let m = match other {
                                Expr::Ident(n) => format!("{} is not a function", n),
                                _ => "value is not a function".to_string(),
                            };
                            return self.throw("TypeError", &m);
                        }
                        self.call(&f, &Value::Undef, &argv)
                    }
                }
            }
            Expr::New(callee, args) => {
                let f = self.eval(callee, env)?;
                let argv = self.eval_args(args, env)?;
                match &f {
                    Value::Native(_) | Value::Obj(_) => {
                        let r = self.call(&f, &Value::Undef, &argv)?;
                        Ok(r)
                    }
                    Value::Func(_) => {
                        let obj = Value::Obj(Value::new_obj());
                        let r = self.call(&f, &obj, &argv)?;
                        if matches!(r, Value::Obj(_)) {
                            Ok(r)
                        } else {
                            Ok(obj)
                        }
                    }
                    _ => self.throw("TypeError", "value is not a constructor"),
                }
            }
        }
    }

    fn eval_args(&mut self, args: &[Expr], env: &Rc<Env>) -> Result<Vec<Value>, Value> {
        let mut v = Vec::with_capacity(args.len());
        for a in args {
            if let Expr::Spread(inner) = a {
                if let Value::Arr(arr) = self.eval(inner, env)? {
                    v.extend(arr.borrow().iter().cloned());
                }
            } else {
                v.push(self.eval(a, env)?);
            }
        }
        Ok(v)
    }

    fn store(&mut self, target: &Expr, v: Value, env: &Rc<Env>) -> Result<(), Value> {
        match target {
            Expr::Ident(n) => match env.assign(n, v.clone()) {
                Ok(()) => Ok(()),
                Err("const") => {
                    let m = format!("assignment to constant {}", n);
                    self.throw("TypeError", &m)
                }
                Err(_) => {
                    // implicit global, like sloppy-mode JS
                    self.globals.declare(n, v, false);
                    Ok(())
                }
            },
            Expr::Member(o, name, _) => {
                let ov = self.eval(o, env)?;
                self.set_member(&ov, name, v)
            }
            Expr::Index(o, k, _) => {
                let ov = self.eval(o, env)?;
                let kv = self.eval(k, env)?;
                match (&ov, &kv) {
                    (Value::Arr(a), Value::Num(n)) => {
                        let i = *n as i64;
                        if i < 0 || *n != crate::math::floor(*n) {
                            return self.throw("RangeError", "invalid array index");
                        }
                        let i = i as usize;
                        if i > 5_000_000 {
                            return self.throw("RangeError", "array too large");
                        }
                        let mut a = a.borrow_mut();
                        if i >= a.len() {
                            a.resize(i + 1, Value::Undef);
                        }
                        a[i] = v;
                        Ok(())
                    }
                    _ => {
                        let ks = kv.to_str();
                        self.set_member(&ov, &ks, v)
                    }
                }
            }
            _ => self.throw("SyntaxError", "invalid assignment target"),
        }
    }

    pub fn set_member(&mut self, ov: &Value, key: &str, v: Value) -> Result<(), Value> {
        match ov {
            Value::Obj(o) => {
                let setter = o.borrow().get("__set").cloned();
                if let Some(sf) = setter {
                    if !o.borrow().contains_key(key) {
                        self.call(&sf, ov, &[Value::str(key), v])?;
                        return Ok(());
                    }
                }
                o.borrow_mut().insert(key.to_string(), v);
                Ok(())
            }
            Value::Arr(a) => {
                if key == "length" {
                    let n = v.to_num().max(0.0) as usize;
                    a.borrow_mut().resize(n.min(5_000_000), Value::Undef);
                    return Ok(());
                }
                if let Ok(i) = key.parse::<usize>() {
                    let mut a = a.borrow_mut();
                    if i >= a.len() {
                        a.resize(i + 1, Value::Undef);
                    }
                    a[i] = v;
                }
                Ok(())
            }
            Value::Undef | Value::Null => {
                let m = format!("Cannot set properties of {} (setting '{}')", ov.to_str(), key);
                self.throw("TypeError", &m)
            }
            _ => Ok(()),
        }
    }

    pub fn get_member(&mut self, ov: &Value, name: &str) -> Res {
        match ov {
            Value::Obj(o) => {
                let found = o.borrow().get(name).cloned();
                if let Some(v) = found {
                    return Ok(v);
                }
                if o.borrow().contains_key("__p") {
                    if let Some(m) = self.promise_method(name) {
                        return Ok(m);
                    }
                }
                let g = o.borrow().get("__get").cloned();
                if let Some(g) = g {
                    return self.call(&g, ov, &[Value::str(name)]);
                }
                Ok(Value::Undef)
            }
            Value::Arr(a) => {
                if name == "length" {
                    return Ok(Value::Num(a.borrow().len() as f64));
                }
                if let Ok(i) = name.parse::<usize>() {
                    return Ok(a.borrow().get(i).cloned().unwrap_or(Value::Undef));
                }
                Ok(builtins::bound_method(ov, name))
            }
            Value::Str(s) => {
                if name == "length" {
                    return Ok(Value::Num(s.chars().count() as f64));
                }
                if let Ok(i) = name.parse::<usize>() {
                    return Ok(s.chars().nth(i).map(|c| Value::string(c.to_string())).unwrap_or(Value::Undef));
                }
                Ok(builtins::bound_method(ov, name))
            }
            Value::Num(_) => Ok(builtins::bound_method(ov, name)),
            Value::Func(_) | Value::Native(_) => Ok(builtins::func_method(ov, name)),
            Value::Undef | Value::Null => {
                let m = format!("Cannot read properties of {} (reading '{}')", ov.to_str(), name);
                self.throw("TypeError", &m)
            }
            Value::Bool(_) => Ok(Value::Undef),
        }
    }

    pub fn get_index(&mut self, ov: &Value, kv: &Value) -> Res {
        match (ov, kv) {
            (Value::Arr(a), Value::Num(n)) => {
                let i = *n as i64;
                if i < 0 {
                    return Ok(Value::Undef);
                }
                Ok(a.borrow().get(i as usize).cloned().unwrap_or(Value::Undef))
            }
            (Value::Str(s), Value::Num(n)) => {
                let i = *n as i64;
                if i < 0 {
                    return Ok(Value::Undef);
                }
                Ok(s.chars().nth(i as usize).map(|c| Value::string(c.to_string())).unwrap_or(Value::Undef))
            }
            _ => {
                let k = kv.to_str();
                self.get_member(ov, &k)
            }
        }
    }

    pub fn binop(&mut self, op: &str, a: &Value, b: &Value) -> Res {
        Ok(match op {
            "+" => match (a, b) {
                (Value::Num(x), Value::Num(y)) => Value::Num(x + y),
                (Value::Str(_), _) | (_, Value::Str(_)) | (Value::Arr(_), _) | (_, Value::Arr(_)) | (Value::Obj(_), _) | (_, Value::Obj(_)) => {
                    let mut s = a.to_str();
                    s.push_str(&b.to_str());
                    Value::string(s)
                }
                _ => Value::Num(a.to_num() + b.to_num()),
            },
            "-" => Value::Num(a.to_num() - b.to_num()),
            "*" => Value::Num(a.to_num() * b.to_num()),
            "/" => Value::Num(a.to_num() / b.to_num()),
            "%" => {
                let (x, y) = (a.to_num(), b.to_num());
                Value::Num(if y == 0.0 { f64::NAN } else { x % y })
            }
            "**" => Value::Num(crate::math::pow(a.to_num(), b.to_num())),
            "==" => Value::Bool(loose_eq(a, b)),
            "!=" => Value::Bool(!loose_eq(a, b)),
            "===" => Value::Bool(strict_eq(a, b)),
            "!==" => Value::Bool(!strict_eq(a, b)),
            "<" | ">" | "<=" | ">=" => {
                let r = if let (Value::Str(x), Value::Str(y)) = (a, b) {
                    match op {
                        "<" => x < y,
                        ">" => x > y,
                        "<=" => x <= y,
                        _ => x >= y,
                    }
                } else {
                    let (x, y) = (a.to_num(), b.to_num());
                    match op {
                        "<" => x < y,
                        ">" => x > y,
                        "<=" => x <= y,
                        _ => x >= y,
                    }
                };
                Value::Bool(r)
            }
            "&" => Value::Num((to_i32(a.to_num()) & to_i32(b.to_num())) as f64),
            "|" => Value::Num((to_i32(a.to_num()) | to_i32(b.to_num())) as f64),
            "^" => Value::Num((to_i32(a.to_num()) ^ to_i32(b.to_num())) as f64),
            "<<" => Value::Num(to_i32(a.to_num()).wrapping_shl(to_i32(b.to_num()) as u32 & 31) as f64),
            ">>" => Value::Num((to_i32(a.to_num()) >> (to_i32(b.to_num()) as u32 & 31)) as f64),
            ">>>" => Value::Num(((to_i32(a.to_num()) as u32) >> (to_i32(b.to_num()) as u32 & 31)) as f64),
            "," => b.clone(),
            "in" => match b {
                Value::Obj(o) => Value::Bool(o.borrow().contains_key(&a.to_str())),
                Value::Arr(arr) => {
                    let n = a.to_num();
                    Value::Bool(n >= 0.0 && (n as usize) < arr.borrow().len())
                }
                _ => Value::Bool(false),
            },
            "instanceof" => Value::Bool(false),
            _ => return self.throw("SyntaxError", "unknown operator"),
        })
    }
}

pub fn to_i32(n: f64) -> i32 {
    if n.is_nan() || n.is_infinite() {
        return 0;
    }
    let m = n % 4294967296.0;
    (m as i64) as u32 as i32
}

#[allow(dead_code)]
fn _unused(_: Box<u8>) {}
