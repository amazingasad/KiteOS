//! Promises, the microtask queue and async/await for KiteScript.
//!
//! `async` functions run on an explicit frame machine (no host threads, no coroutines): statements
//! that contain `await` are executed frame by frame and can suspend; statements without `await` run
//! on the ordinary tree-walking evaluator. Supported `await` positions: any expression inside
//! expression statements, declarations, return/throw, if/while/do/for/for-of conditions, and inside
//! blocks, loops and try/catch/finally bodies. `await` inside `switch` case bodies is not supported.
use super::interp::*;
use super::parser::*;
use super::*;

pub struct Micro {
    handler: Value,
    arg: Value,
    child: Value,
    rejected: bool,
}

enum Comp {
    Return(Value),
    Throw(Value),
    Break,
    Continue,
}

#[derive(Clone, Copy)]
enum Target {
    Stmt(*const Stmt),
    Expr(*const Expr),
}

enum Frame {
    Seq { stmts: *const Stmt, len: usize, i: usize, env: Rc<Env> },
    Site { target: Target, env: Rc<Env>, awaits: Vec<*const Expr>, next: usize },
    If { s: *const Stmt, env: Rc<Env>, phase: u8 },
    While { s: *const Stmt, env: Rc<Env>, phase: u8 },
    DoWhile { s: *const Stmt, env: Rc<Env>, phase: u8 },
    For { s: *const Stmt, env: Rc<Env>, phase: u8 },
    ForOf { s: *const Stmt, env: Rc<Env>, items: Vec<Value>, idx: usize, phase: u8 },
    Try { s: *const Stmt, env: Rc<Env>, phase: u8, pending: Option<Comp> },
}

pub struct Task {
    def: Rc<FuncDef>,
    frames: Vec<Frame>,
    vals: BTreeMap<usize, Value>,
    last: Option<Value>,
    promise: Value,
    finished: bool,
}
pub type TaskRef = Rc<RefCell<Task>>;

enum Outcome {
    Done(Result<Value, Value>),
    Suspended,
}

// ------------------------------------------------------------ AST scans
fn expr_awaits(e: &Expr, out: &mut Vec<*const Expr>) {
    match e {
        Expr::Template(parts) => {
            for p in parts {
                if let TplPart::Expr(x) = p {
                    expr_awaits(x, out);
                }
            }
        }
        Expr::Array(v) => v.iter().for_each(|x| expr_awaits(x, out)),
        Expr::Object(props) => {
            for (k, v) in props {
                if let PropKey::Computed(c) = k {
                    expr_awaits(c, out);
                }
                expr_awaits(v, out);
            }
        }
        Expr::Unary(_, a) | Expr::Typeof(a) | Expr::Spread(a) | Expr::Member(a, _, _) => expr_awaits(a, out),
        Expr::Update { target, .. } => expr_awaits(target, out),
        Expr::Binary(_, a, b) | Expr::Logic(_, a, b) | Expr::Assign(a, _, b) | Expr::Index(a, b, _) => {
            expr_awaits(a, out);
            expr_awaits(b, out);
        }
        Expr::Cond(a, b, c) => {
            expr_awaits(a, out);
            expr_awaits(b, out);
            expr_awaits(c, out);
        }
        Expr::Call(f, args, _) | Expr::New(f, args) => {
            expr_awaits(f, out);
            args.iter().for_each(|x| expr_awaits(x, out));
        }
        Expr::Await(inner) => {
            expr_awaits(inner, out);
            out.push(e as *const Expr);
        }
        _ => {}
    }
}
fn has_await_expr(e: &Expr) -> bool {
    let mut v = Vec::new();
    expr_awaits(e, &mut v);
    !v.is_empty()
}
fn opt_has(e: &Option<Expr>) -> bool {
    e.as_ref().map(has_await_expr).unwrap_or(false)
}
fn has_await_stmts(b: &[Stmt]) -> bool {
    b.iter().any(has_await_stmt)
}
fn has_await_stmt(s: &Stmt) -> bool {
    match s {
        Stmt::Expr(e) | Stmt::Throw(e) => has_await_expr(e),
        Stmt::Var(d, _) => d.iter().any(|(_, i)| opt_has(i)),
        Stmt::If(c, t, e) => has_await_expr(c) || has_await_stmt(t) || e.as_ref().map(|x| has_await_stmt(x)).unwrap_or(false),
        Stmt::While(c, b) => has_await_expr(c) || has_await_stmt(b),
        Stmt::DoWhile(b, c) => has_await_expr(c) || has_await_stmt(b),
        Stmt::For { init, cond, update, body } => init.as_ref().map(|i| has_await_stmt(i)).unwrap_or(false) || opt_has(cond) || opt_has(update) || has_await_stmt(body),
        Stmt::ForOf { iter, body, .. } => has_await_expr(iter) || has_await_stmt(body),
        Stmt::Block(b) => has_await_stmts(b),
        Stmt::Return(e) => opt_has(e),
        Stmt::Try { block, catch, finally } => has_await_stmts(block) || catch.as_ref().map(|(_, c)| has_await_stmts(c)).unwrap_or(false) || finally.as_ref().map(|f| has_await_stmts(f)).unwrap_or(false),
        Stmt::Switch(d, _) => has_await_expr(d),
        _ => false,
    }
}
fn site(target: Target, env: &Rc<Env>) -> Frame {
    let mut awaits = Vec::new();
    unsafe {
        match target {
            Target::Stmt(s) => stmt_site_awaits(&*s, &mut awaits),
            Target::Expr(e) => expr_awaits(&*e, &mut awaits),
        }
    }
    Frame::Site { target, env: env.clone(), awaits, next: 0 }
}
fn stmt_site_awaits(s: &Stmt, out: &mut Vec<*const Expr>) {
    match s {
        Stmt::Expr(e) | Stmt::Throw(e) => expr_awaits(e, out),
        Stmt::Var(d, _) => {
            for (_, i) in d {
                if let Some(e) = i {
                    expr_awaits(e, out);
                }
            }
        }
        Stmt::Return(Some(e)) => expr_awaits(e, out),
        Stmt::Switch(d, _) => expr_awaits(d, out),
        _ => {}
    }
}

impl Interp {
    // ------------------------------------------------------------ promises
    pub fn new_promise(&self) -> Value {
        Value::obj_from(alloc::vec![("__p", Value::Bool(true)), ("__s", Value::Num(0.0)), ("__v", Value::Undef), ("__r", Value::arr(Vec::new()))])
    }
    pub fn is_promise(v: &Value) -> bool {
        matches!(v, Value::Obj(o) if o.borrow().contains_key("__p"))
    }
    /// (0 pending / 1 fulfilled / 2 rejected, value)
    pub fn promise_state(v: &Value) -> (u8, Value) {
        (v.get("__s").to_num() as u8, v.get("__v"))
    }

    fn settle(&mut self, p: &Value, state: u8, v: Value) {
        if Self::promise_state(p).0 != 0 {
            return;
        }
        p.set("__s", Value::Num(state as f64));
        p.set("__v", v.clone());
        if let Value::Arr(r) = p.get("__r") {
            let list: Vec<Value> = core::mem::take(&mut *r.borrow_mut());
            for rx in list {
                self.queue_reaction(&rx, state, &v);
            }
        }
    }
    fn queue_reaction(&mut self, rx: &Value, state: u8, v: &Value) {
        let rejected = state == 2;
        let handler = if rejected { rx.get("err") } else { rx.get("ok") };
        self.micro.push_back(Micro { handler, arg: v.clone(), child: rx.get("child"), rejected });
    }
    pub fn resolve_promise(&mut self, p: &Value, v: Value) {
        if Self::promise_state(p).0 != 0 || p.get("__a").truthy() {
            return;
        }
        if let (Value::Obj(a), Value::Obj(b)) = (p, &v) {
            if Rc::ptr_eq(a, b) {
                let e = self.error("TypeError", "promise cannot resolve to itself");
                self.settle(p, 2, e);
                return;
            }
        }
        if Self::is_promise(&v) {
            p.set("__a", Value::Bool(true));
            let (p1, p2) = (p.clone(), p.clone());
            let ok = Value::native(move |it, _, a| {
                p1.set("__a", Value::Bool(false));
                it.resolve_promise(&p1, a.first().cloned().unwrap_or(Value::Undef));
                Ok(Value::Undef)
            });
            let err = Value::native(move |it, _, a| {
                it.settle(&p2, 2, a.first().cloned().unwrap_or(Value::Undef));
                Ok(Value::Undef)
            });
            self.promise_subscribe(&v, ok, err, Value::Undef);
            return;
        }
        if matches!(v, Value::Obj(_)) {
            let th = v.get("then");
            if th.is_callable() {
                let (p1, p2) = (p.clone(), p.clone());
                let ok = Value::native(move |it, _, a| {
                    it.resolve_promise(&p1, a.first().cloned().unwrap_or(Value::Undef));
                    Ok(Value::Undef)
                });
                let err = Value::native(move |it, _, a| {
                    it.settle(&p2, 2, a.first().cloned().unwrap_or(Value::Undef));
                    Ok(Value::Undef)
                });
                p.set("__a", Value::Bool(true));
                if let Err(e) = self.call(&th, &v, &[ok, err]) {
                    p.set("__a", Value::Bool(false));
                    self.settle(p, 2, e);
                }
                return;
            }
        }
        self.settle(p, 1, v);
    }
    pub fn reject_promise(&mut self, p: &Value, e: Value) {
        self.settle(p, 2, e);
    }
    pub fn promise_subscribe(&mut self, p: &Value, ok: Value, err: Value, child: Value) {
        let rx = Value::obj_from(alloc::vec![("ok", ok), ("err", err), ("child", child)]);
        let (st, v) = Self::promise_state(p);
        if st == 0 {
            if let Value::Arr(r) = p.get("__r") {
                r.borrow_mut().push(rx);
            }
        } else {
            self.queue_reaction(&rx, st, &v);
        }
    }
    pub fn promise_then(&mut self, p: &Value, ok: Value, err: Value) -> Value {
        let child = self.new_promise();
        self.promise_subscribe(p, ok, err, child.clone());
        child
    }
    /// Promise.resolve semantics.
    pub fn to_promise(&mut self, v: Value) -> Value {
        if Self::is_promise(&v) {
            return v;
        }
        let p = self.new_promise();
        self.resolve_promise(&p, v);
        p
    }

    pub fn run_microtasks(&mut self) {
        if self.in_micro {
            return;
        }
        self.in_micro = true;
        let mut n = 0;
        while let Some(m) = self.micro.pop_front() {
            n += 1;
            if n > 200_000 {
                self.micro.clear();
                break;
            }
            if m.handler.is_callable() {
                let r = self.call(&m.handler, &Value::Undef, &[m.arg.clone()]);
                if Self::is_promise(&m.child) {
                    match r {
                        Ok(v) => self.resolve_promise(&m.child, v),
                        Err(e) => self.reject_promise(&m.child, e),
                    }
                }
            } else if Self::is_promise(&m.child) {
                if m.rejected {
                    self.reject_promise(&m.child, m.arg);
                } else {
                    self.resolve_promise(&m.child, m.arg);
                }
            }
        }
        self.in_micro = false;
    }

    /// `p.then / p.catch / p.finally` for native promises.
    pub fn promise_method(&self, name: &str) -> Option<Value> {
        match name {
            "then" => Some(Value::native(|it, this, a| {
                let ok = a.first().cloned().unwrap_or(Value::Undef);
                let err = a.get(1).cloned().unwrap_or(Value::Undef);
                Ok(it.promise_then(this, ok, err))
            })),
            "catch" => Some(Value::native(|it, this, a| {
                let err = a.first().cloned().unwrap_or(Value::Undef);
                Ok(it.promise_then(this, Value::Undef, err))
            })),
            "finally" => Some(Value::native(|it, this, a| {
                let f = a.first().cloned().unwrap_or(Value::Undef);
                let (f1, f2) = (f.clone(), f);
                let ok = Value::native(move |it, _, a| {
                    if f1.is_callable() {
                        it.call(&f1, &Value::Undef, &[])?;
                    }
                    Ok(a.first().cloned().unwrap_or(Value::Undef))
                });
                let err = Value::native(move |it, _, a| {
                    if f2.is_callable() {
                        it.call(&f2, &Value::Undef, &[])?;
                    }
                    Err(a.first().cloned().unwrap_or(Value::Undef))
                });
                Ok(it.promise_then(this, ok, err))
            })),
            _ => None,
        }
    }

    // ------------------------------------------------------------ async functions
    pub(crate) fn start_async(&mut self, c: &Rc<Closure>, env: Rc<Env>) -> Value {
        let promise = self.new_promise();
        let mut frames = Vec::new();
        match &c.def.body {
            FuncBody::Block(b) => {
                self.hoist(b, &env);
                frames.push(Frame::Seq { stmts: b.as_ptr(), len: b.len(), i: 0, env: env.clone() });
            }
            FuncBody::Expr(e) => frames.push(site(Target::Expr(e as *const Expr), &env)),
        }
        let t: TaskRef = Rc::new(RefCell::new(Task { def: c.def.clone(), frames, vals: BTreeMap::new(), last: None, promise: promise.clone(), finished: false }));
        self.run_task(&t, None);
        promise
    }

    fn resume_task(&mut self, t: &TaskRef, r: Result<Value, Value>) {
        if t.borrow().finished {
            return;
        }
        self.run_task(t, Some(r));
    }

    fn run_task(&mut self, t: &TaskRef, resume: Option<Result<Value, Value>>) {
        let (mut frames, vals, mut last, def) = {
            let mut tk = t.borrow_mut();
            (core::mem::take(&mut tk.frames), core::mem::take(&mut tk.vals), tk.last.take(), tk.def.clone())
        };
        let saved = core::mem::replace(&mut self.await_vals, vals);
        let depth_before = self.depth;
        let outcome = self.drive(t, &mut frames, &mut last, resume);
        self.depth = depth_before;
        let vals = core::mem::replace(&mut self.await_vals, saved);
        match outcome {
            Outcome::Suspended => {
                let mut tk = t.borrow_mut();
                tk.frames = frames;
                tk.vals = vals;
                tk.last = last;
            }
            Outcome::Done(r) => {
                let promise = {
                    let mut tk = t.borrow_mut();
                    tk.finished = true;
                    tk.promise.clone()
                };
                match r {
                    Ok(v) => {
                        let v = if matches!(def.body, FuncBody::Expr(_)) { last.take().unwrap_or(v) } else { v };
                        self.resolve_promise(&promise, v)
                    }
                    Err(e) => self.reject_promise(&promise, e),
                }
            }
        }
    }

    fn drive(&mut self, t: &TaskRef, frames: &mut Vec<Frame>, last: &mut Option<Value>, resume: Option<Result<Value, Value>>) -> Outcome {
        let mut comp: Option<Comp> = None;
        match resume {
            Some(Ok(v)) => {
                if let Some(Frame::Site { awaits, next, .. }) = frames.last_mut() {
                    let key = awaits[*next] as usize;
                    *next += 1;
                    self.await_vals.insert(key, v);
                }
            }
            Some(Err(e)) => {
                // the awaiting site is abandoned; the exception is raised at the await
                if matches!(frames.last(), Some(Frame::Site { .. })) {
                    frames.pop();
                }
                comp = Some(Comp::Throw(e));
            }
            None => {}
        }
        loop {
            if self.halted {
                return Outcome::Done(Err(self.error("TimeoutError", "script execution budget exceeded")));
            }
            if let Some(c) = comp.take() {
                if let Some(fin) = Self::unwind(frames, c) {
                    return Outcome::Done(fin);
                }
                continue;
            }
            if frames.is_empty() {
                return Outcome::Done(Ok(Value::Undef));
            }
            let ti = frames.len() - 1;
            // Gather the small amount of state needed, then act without holding a borrow of the frame.
            enum A {
                PopFrame,
                Exec(*const Stmt, Rc<Env>),
                Push(Frame),
                Site,
                IfPhase0(*const Stmt, Rc<Env>),
                Other,
            }
            let act = match &mut frames[ti] {
                Frame::Seq { stmts, len, i, env } => {
                    if *i >= *len {
                        A::PopFrame
                    } else {
                        let s = unsafe { stmts.add(*i) };
                        *i += 1;
                        A::Exec(s, env.clone())
                    }
                }
                Frame::Site { .. } => A::Site,
                Frame::If { s, env, phase } => {
                    if *phase == 0 {
                        *phase = 1;
                        A::IfPhase0(*s, env.clone())
                    } else {
                        A::Other
                    }
                }
                _ => A::Other,
            };
            match act {
                A::PopFrame => {
                    frames.pop();
                }
                A::Push(f) => frames.push(f),
                A::Exec(sp, env) => {
                    let s = unsafe { &*sp };
                    if !has_await_stmt(s) {
                        match self.exec(s, &env) {
                            Ok(Flow::Normal) => {}
                            Ok(Flow::Return(v)) => comp = Some(Comp::Return(v)),
                            Ok(Flow::Break) => comp = Some(Comp::Break),
                            Ok(Flow::Continue) => comp = Some(Comp::Continue),
                            Err(e) => comp = Some(Comp::Throw(e)),
                        }
                        continue;
                    }
                    match s {
                        Stmt::Expr(_) | Stmt::Var(..) | Stmt::Return(_) | Stmt::Throw(_) | Stmt::Switch(..) => frames.push(site(Target::Stmt(sp), &env)),
                        Stmt::If(..) => frames.push(Frame::If { s: sp, env, phase: 0 }),
                        Stmt::While(..) => frames.push(Frame::While { s: sp, env, phase: 0 }),
                        Stmt::DoWhile(..) => frames.push(Frame::DoWhile { s: sp, env, phase: 0 }),
                        Stmt::For { .. } => {
                            let lenv = Env::new(Some(env));
                            frames.push(Frame::For { s: sp, env: lenv, phase: 0 });
                        }
                        Stmt::ForOf { .. } => frames.push(Frame::ForOf { s: sp, env, items: Vec::new(), idx: 0, phase: 0 }),
                        Stmt::Block(b) => {
                            let inner = Env::new(Some(env));
                            self.hoist(b, &inner);
                            frames.push(Frame::Seq { stmts: b.as_ptr(), len: b.len(), i: 0, env: inner });
                        }
                        Stmt::Try { .. } => frames.push(Frame::Try { s: sp, env, phase: 0, pending: None }),
                        _ => {}
                    }
                }
                A::IfPhase0(sp, env) => {
                    if let Stmt::If(c, _, _) = unsafe { &*sp } {
                        frames.push(site(Target::Expr(c as *const Expr), &env));
                    }
                }
                A::Site => {
                    let (target, env, node) = match &frames[ti] {
                        Frame::Site { target, env, awaits, next } => (*target, env.clone(), awaits.get(*next).copied()),
                        _ => unreachable!(),
                    };
                    if let Some(np) = node {
                        let Expr::Await(inner) = (unsafe { &*np }) else { unreachable!() };
                        match self.eval(inner, &env) {
                            Err(e) => {
                                frames.pop();
                                comp = Some(Comp::Throw(e));
                            }
                            Ok(v) => {
                                // always yield to the microtask queue, even for settled promises (as JS does)
                                let v = self.to_promise(v);
                                let (t1, t2) = (t.clone(), t.clone());
                                let ok = Value::native(move |it, _, a| {
                                    it.resume_task(&t1, Ok(a.first().cloned().unwrap_or(Value::Undef)));
                                    Ok(Value::Undef)
                                });
                                let err = Value::native(move |it, _, a| {
                                    it.resume_task(&t2, Err(a.first().cloned().unwrap_or(Value::Undef)));
                                    Ok(Value::Undef)
                                });
                                self.promise_subscribe(&v, ok, err, Value::Undef);
                                return Outcome::Suspended;
                            }
                        }
                    } else {
                        frames.pop();
                        match target {
                            Target::Stmt(sp) => match self.exec(unsafe { &*sp }, &env) {
                                Ok(Flow::Normal) => {}
                                Ok(Flow::Return(v)) => comp = Some(Comp::Return(v)),
                                Ok(Flow::Break) => comp = Some(Comp::Break),
                                Ok(Flow::Continue) => comp = Some(Comp::Continue),
                                Err(e) => comp = Some(Comp::Throw(e)),
                            },
                            Target::Expr(ep) => match self.eval(unsafe { &*ep }, &env) {
                                Ok(v) => *last = Some(v),
                                Err(e) => comp = Some(Comp::Throw(e)),
                            },
                        }
                        self.await_vals.clear();
                    }
                }
                A::Other => {
                    if let Some(c) = self.step_compound(frames, last) {
                        comp = Some(c);
                    }
                }
            }
        }
    }

    /// Advance the compound frame on top of the stack (loops, try, if after its condition).
    fn step_compound(&mut self, frames: &mut Vec<Frame>, last: &mut Option<Value>) -> Option<Comp> {
        let ti = frames.len() - 1;
        // Take the frame out so we can freely push new ones.
        let f = frames.pop().unwrap();
        match f {
            Frame::If { s, env, .. } => {
                // phase 1: condition value is ready
                let v = last.take().unwrap_or(Value::Undef);
                if let Stmt::If(_, t, e) = unsafe { &*s } {
                    let branch: Option<&Stmt> = if v.truthy() { Some(&**t) } else { e.as_ref().map(|b| &**b) };
                    if let Some(b) = branch {
                        frames.push(Frame::Seq { stmts: b as *const Stmt, len: 1, i: 0, env });
                    }
                }
            }
            Frame::While { s, env, phase } => {
                let Stmt::While(c, body) = (unsafe { &*s }) else { return None };
                if phase == 0 {
                    frames.push(Frame::While { s, env: env.clone(), phase: 1 });
                    frames.push(site(Target::Expr(c as *const Expr), &env));
                } else if last.take().unwrap_or(Value::Undef).truthy() {
                    frames.push(Frame::While { s, env: env.clone(), phase: 0 });
                    frames.push(Frame::Seq { stmts: &**body as *const Stmt, len: 1, i: 0, env });
                }
            }
            Frame::DoWhile { s, env, phase } => {
                let Stmt::DoWhile(body, c) = (unsafe { &*s }) else { return None };
                match phase {
                    0 => {
                        frames.push(Frame::DoWhile { s, env: env.clone(), phase: 1 });
                        frames.push(Frame::Seq { stmts: &**body as *const Stmt, len: 1, i: 0, env });
                    }
                    1 => {
                        frames.push(Frame::DoWhile { s, env: env.clone(), phase: 2 });
                        frames.push(site(Target::Expr(c as *const Expr), &env));
                    }
                    _ => {
                        if last.take().unwrap_or(Value::Undef).truthy() {
                            frames.push(Frame::DoWhile { s, env, phase: 0 });
                        }
                    }
                }
            }
            Frame::For { s, env, phase } => {
                let Stmt::For { init, cond, update, body } = (unsafe { &*s }) else { return None };
                match phase {
                    0 => {
                        frames.push(Frame::For { s, env: env.clone(), phase: 1 });
                        if let Some(i) = init {
                            frames.push(Frame::Seq { stmts: &**i as *const Stmt, len: 1, i: 0, env });
                        }
                    }
                    1 => {
                        frames.push(Frame::For { s, env: env.clone(), phase: 2 });
                        match cond {
                            Some(c) => frames.push(site(Target::Expr(c as *const Expr), &env)),
                            None => *last = Some(Value::Bool(true)),
                        }
                    }
                    2 => {
                        if last.take().unwrap_or(Value::Undef).truthy() {
                            frames.push(Frame::For { s, env: env.clone(), phase: 3 });
                            frames.push(Frame::Seq { stmts: &**body as *const Stmt, len: 1, i: 0, env });
                        }
                    }
                    3 => match update {
                        Some(u) => {
                            frames.push(Frame::For { s, env: env.clone(), phase: 4 });
                            frames.push(site(Target::Expr(u as *const Expr), &env));
                        }
                        None => frames.push(Frame::For { s, env, phase: 1 }),
                    },
                    _ => {
                        last.take();
                        frames.push(Frame::For { s, env, phase: 1 });
                    }
                }
            }
            Frame::ForOf { s, env, mut items, mut idx, phase } => {
                let Stmt::ForOf { name, iter, body, is_in } = (unsafe { &*s }) else { return None };
                if phase == 0 {
                    frames.push(Frame::ForOf { s, env: env.clone(), items, idx, phase: 1 });
                    frames.push(site(Target::Expr(iter as *const Expr), &env));
                    return None;
                }
                if phase == 1 {
                    let it = last.take().unwrap_or(Value::Undef);
                    items = match (&it, is_in) {
                        (Value::Arr(a), false) => a.borrow().clone(),
                        (Value::Arr(a), true) => (0..a.borrow().len()).map(|i| Value::string(i.to_string())).collect(),
                        (Value::Str(st), false) => st.chars().map(|c| Value::string(c.to_string())).collect(),
                        (Value::Obj(o), true) => o.borrow().keys().map(|k| Value::str(k)).collect(),
                        (Value::Undef | Value::Null, _) => Vec::new(),
                        _ => return Some(Comp::Throw(self.error("TypeError", "value is not iterable"))),
                    };
                    idx = 0;
                }
                if idx < items.len() {
                    let ienv = Env::new(Some(env.clone()));
                    ienv.declare(name, items[idx].clone(), false);
                    idx += 1;
                    frames.push(Frame::ForOf { s, env, items, idx, phase: 2 });
                    frames.push(Frame::Seq { stmts: &**body as *const Stmt, len: 1, i: 0, env: ienv });
                }
            }
            Frame::Try { s, env, phase, pending } => {
                let Stmt::Try { block, catch: _, finally } = (unsafe { &*s }) else { return None };
                match phase {
                    0 => {
                        let inner = Env::new(Some(env.clone()));
                        self.hoist(block, &inner);
                        frames.push(Frame::Try { s, env, phase: 1, pending: None });
                        frames.push(Frame::Seq { stmts: block.as_ptr(), len: block.len(), i: 0, env: inner });
                    }
                    1 | 2 => {
                        // try or catch finished normally
                        if finally.is_some() {
                            frames.push(Frame::Try { s, env, phase: 3, pending: None });
                        }
                    }
                    3 => {
                        let fb = finally.as_ref().unwrap();
                        let inner = Env::new(Some(env.clone()));
                        self.hoist(fb, &inner);
                        frames.push(Frame::Try { s, env, phase: 4, pending });
                        frames.push(Frame::Seq { stmts: fb.as_ptr(), len: fb.len(), i: 0, env: inner });
                    }
                    _ => {
                        if let Some(c) = pending {
                            return Some(c);
                        }
                    }
                }
            }
            other => frames.push(other),
        }
        let _ = ti;
        None
    }

    /// Route an abrupt completion to the nearest handler. Returns Some(result) when it leaves the function.
    fn unwind(frames: &mut Vec<Frame>, c: Comp) -> Option<Result<Value, Value>> {
        let mut c = c;
        loop {
            let Some(f) = frames.pop() else {
                return Some(match c {
                    Comp::Return(v) => Ok(v),
                    Comp::Throw(e) => Err(e),
                    _ => Ok(Value::Undef),
                });
            };
            match f {
                Frame::While { .. } | Frame::DoWhile { .. } | Frame::For { .. } | Frame::ForOf { .. } => match c {
                    Comp::Break => return None,
                    Comp::Continue => {
                        frames.push(f);
                        return None;
                    }
                    _ => {}
                },
                Frame::Try { s, env, phase, pending: _ } => {
                    let Stmt::Try { catch, finally, .. } = (unsafe { &*s }) else { continue };
                    if phase == 1 {
                        if let (Comp::Throw(ex), Some((name, cb))) = (&c, catch) {
                            let cenv = Env::new(Some(env.clone()));
                            cenv.declare(name, ex.clone(), false);
                            frames.push(Frame::Try { s, env: env.clone(), phase: 2, pending: None });
                            frames.push(Frame::Seq { stmts: cb.as_ptr(), len: cb.len(), i: 0, env: cenv });
                            return None;
                        }
                    }
                    if phase == 1 || phase == 2 {
                        if finally.is_some() {
                            frames.push(Frame::Try { s, env, phase: 3, pending: Some(c) });
                            return None;
                        }
                    }
                    // phase 0, 3, 4 (or no finally): keep unwinding
                }
                _ => {}
            }
            let _ = &mut c;
        }
    }
}

// ------------------------------------------------------------ globals
pub fn install(it: &mut Interp) {
    let p = Value::new_obj();
    {
        let mut m = p.borrow_mut();
        m.insert(
            "__call".into(),
            Value::native(|it, _, a| {
                let ex = a.first().cloned().unwrap_or(Value::Undef);
                if !ex.is_callable() {
                    return Err(it.error("TypeError", "Promise resolver is not a function"));
                }
                let pr = it.new_promise();
                let (p1, p2) = (pr.clone(), pr.clone());
                let res = Value::native(move |it, _, a| {
                    it.resolve_promise(&p1, a.first().cloned().unwrap_or(Value::Undef));
                    Ok(Value::Undef)
                });
                let rej = Value::native(move |it, _, a| {
                    it.reject_promise(&p2, a.first().cloned().unwrap_or(Value::Undef));
                    Ok(Value::Undef)
                });
                if let Err(e) = it.call(&ex, &Value::Undef, &[res, rej]) {
                    it.reject_promise(&pr, e);
                }
                Ok(pr)
            }),
        );
        m.insert("resolve".into(), Value::native(|it, _, a| Ok(it.to_promise(a.first().cloned().unwrap_or(Value::Undef)))));
        m.insert(
            "reject".into(),
            Value::native(|it, _, a| {
                let pr = it.new_promise();
                it.reject_promise(&pr, a.first().cloned().unwrap_or(Value::Undef));
                Ok(pr)
            }),
        );
        for (name, mode) in [("all", 0u8), ("allSettled", 1), ("race", 2), ("any", 3)] {
            m.insert(
                name.into(),
                Value::native(move |it, _, a| {
                    let items: Vec<Value> = match a.first() {
                        Some(Value::Arr(x)) => x.borrow().clone(),
                        _ => Vec::new(),
                    };
                    let out = it.new_promise();
                    let n = items.len();
                    if n == 0 {
                        match mode {
                            0 | 1 => it.resolve_promise(&out, Value::arr(Vec::new())),
                            3 => {
                                let e = it.error("AggregateError", "All promises were rejected");
                                it.reject_promise(&out, e)
                            }
                            _ => {}
                        }
                        return Ok(out);
                    }
                    let results: Rc<RefCell<Vec<Value>>> = Rc::new(RefCell::new(alloc::vec![Value::Undef; n]));
                    let left = Rc::new(core::cell::Cell::new(n));
                    for (i, item) in items.into_iter().enumerate() {
                        let src = it.to_promise(item);
                        let (o1, o2) = (out.clone(), out.clone());
                        let (r1, r2) = (results.clone(), results.clone());
                        let (l1, l2) = (left.clone(), left.clone());
                        let ok = Value::native(move |it, _, a| {
                            let v = a.first().cloned().unwrap_or(Value::Undef);
                            match mode {
                                2 | 3 => it.resolve_promise(&o1, v),
                                _ => {
                                    r1.borrow_mut()[i] = if mode == 1 { Value::obj_from(alloc::vec![("status", Value::str("fulfilled")), ("value", v)]) } else { v };
                                    l1.set(l1.get() - 1);
                                    if l1.get() == 0 {
                                        it.resolve_promise(&o1, Value::arr(r1.borrow().clone()));
                                    }
                                }
                            }
                            Ok(Value::Undef)
                        });
                        let err = Value::native(move |it, _, a| {
                            let v = a.first().cloned().unwrap_or(Value::Undef);
                            match mode {
                                0 | 2 => it.reject_promise(&o2, v),
                                1 => {
                                    r2.borrow_mut()[i] = Value::obj_from(alloc::vec![("status", Value::str("rejected")), ("reason", v)]);
                                    l2.set(l2.get() - 1);
                                    if l2.get() == 0 {
                                        it.resolve_promise(&o2, Value::arr(r2.borrow().clone()));
                                    }
                                }
                                _ => {
                                    l2.set(l2.get() - 1);
                                    if l2.get() == 0 {
                                        let e = it.error("AggregateError", "All promises were rejected");
                                        it.reject_promise(&o2, e);
                                    }
                                }
                            }
                            Ok(Value::Undef)
                        });
                        it.promise_subscribe(&src, ok, err, Value::Undef);
                    }
                    Ok(out)
                }),
            );
        }
    }
    it.define_global("Promise", Value::Obj(p));
    it.define_global(
        "queueMicrotask",
        Value::native(|it, _, a| {
            let f = a.first().cloned().unwrap_or(Value::Undef);
            it.micro.push_back(Micro { handler: f, arg: Value::Undef, child: Value::Undef, rejected: false });
            Ok(Value::Undef)
        }),
    );
}
