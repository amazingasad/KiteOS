//! KiteScript parser: ES5/ES6-subset → AST.
use super::lexer::*;
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

#[derive(Debug)]
pub enum Expr {
    Num(f64),
    Str(Rc<str>),
    Template(Vec<TplPart>),
    Bool(bool),
    Null,
    Undef,
    This,
    Ident(Rc<str>),
    Array(Vec<Expr>),
    Object(Vec<(PropKey, Expr)>),
    Func(Rc<FuncDef>),
    Unary(&'static str, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    /// && || ??
    Logic(&'static str, Box<Expr>, Box<Expr>),
    Assign(Box<Expr>, Option<&'static str>, Box<Expr>),
    Update { target: Box<Expr>, inc: bool, prefix: bool },
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>, bool),
    New(Box<Expr>, Vec<Expr>),
    Member(Box<Expr>, Rc<str>, bool),
    Index(Box<Expr>, Box<Expr>, bool),
    Typeof(Box<Expr>),
    Spread(Box<Expr>),
    Await(Box<Expr>),
}

#[derive(Debug)]
pub enum TplPart {
    Str(Rc<str>),
    Expr(Expr),
}

#[derive(Debug)]
pub enum PropKey {
    Name(Rc<str>),
    Computed(Expr),
    Spread,
}

#[derive(Debug)]
pub enum FuncBody {
    Block(Vec<Stmt>),
    Expr(Expr),
}

#[derive(Debug)]
pub struct FuncDef {
    pub name: Option<Rc<str>>,
    pub params: Vec<(Rc<str>, Option<Expr>)>,
    pub body: FuncBody,
    pub arrow: bool,
    pub is_async: bool,
}

#[derive(Debug)]
pub enum Stmt {
    Expr(Expr),
    Var(Vec<(Rc<str>, Option<Expr>)>, bool),
    Func(Rc<FuncDef>),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    While(Expr, Box<Stmt>),
    DoWhile(Box<Stmt>, Expr),
    For { init: Option<Box<Stmt>>, cond: Option<Expr>, update: Option<Expr>, body: Box<Stmt> },
    ForOf { name: Rc<str>, iter: Expr, body: Box<Stmt>, is_in: bool },
    Block(Vec<Stmt>),
    Return(Option<Expr>),
    Break,
    Continue,
    Throw(Expr),
    Try { block: Vec<Stmt>, catch: Option<(Rc<str>, Vec<Stmt>)>, finally: Option<Vec<Stmt>> },
    Switch(Expr, Vec<(Option<Expr>, Vec<Stmt>)>),
    Empty,
}

pub struct Parser {
    t: Vec<Token>,
    i: usize,
    in_async: u32,
}

type PR<T> = Result<T, String>;

pub fn parse_program(src: &str) -> PR<Vec<Stmt>> {
    let t = lex(src)?;
    let mut p = Parser { t, i: 0, in_async: 0 };
    let mut out = Vec::new();
    while !p.at_eof() {
        out.push(p.stmt()?);
    }
    Ok(out)
}

pub fn parse_expression(src: &str) -> PR<Expr> {
    let t = lex(src)?;
    let mut p = Parser { t, i: 0, in_async: 0 };
    let e = p.expr()?;
    Ok(e)
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.t[self.i].tok
    }
    fn peek_at(&self, n: usize) -> &Tok {
        let k = (self.i + n).min(self.t.len() - 1);
        &self.t[k].tok
    }
    fn line(&self) -> u32 {
        self.t[self.i].line
    }
    fn at_eof(&self) -> bool {
        matches!(self.peek(), Tok::Eof)
    }
    fn next(&mut self) -> Tok {
        let t = self.t[self.i].tok.clone();
        if self.i < self.t.len() - 1 {
            self.i += 1;
        }
        t
    }
    fn is_p(&self, p: &str) -> bool {
        matches!(self.peek(), Tok::P(x) if *x == p)
    }
    fn eat_p(&mut self, p: &str) -> bool {
        if self.is_p(p) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn expect_p(&mut self, p: &str) -> PR<()> {
        if self.eat_p(p) {
            Ok(())
        } else {
            Err(format!("line {}: expected '{}' but found {}", self.line(), p, tok_name(self.peek())))
        }
    }
    fn is_kw(&self, k: &str) -> bool {
        matches!(self.peek(), Tok::Ident(x) if x == k)
    }
    fn eat_kw(&mut self, k: &str) -> bool {
        if self.is_kw(k) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn ident(&mut self) -> PR<Rc<str>> {
        match self.next() {
            Tok::Ident(s) => Ok(Rc::from(s.as_str())),
            t => Err(format!("line {}: expected identifier, found {}", self.line(), tok_name(&t))),
        }
    }
    fn semi(&mut self) -> PR<()> {
        if self.eat_p(";") {
            return Ok(());
        }
        if self.is_p("}") || self.at_eof() || self.t[self.i].nl {
            return Ok(());
        }
        Err(format!("line {}: expected ';' but found {}", self.line(), tok_name(self.peek())))
    }

    fn block(&mut self) -> PR<Vec<Stmt>> {
        self.expect_p("{")?;
        let mut v = Vec::new();
        while !self.is_p("}") {
            if self.at_eof() {
                return Err("unexpected end of file in block".to_string());
            }
            v.push(self.stmt()?);
        }
        self.expect_p("}")?;
        Ok(v)
    }

    fn stmt(&mut self) -> PR<Stmt> {
        if self.is_p("{") {
            return Ok(Stmt::Block(self.block()?));
        }
        if self.eat_p(";") {
            return Ok(Stmt::Empty);
        }
        if let Tok::Ident(k) = self.peek().clone() {
            match k.as_str() {
                "let" | "const" | "var" => {
                    self.i += 1;
                    let is_const = k == "const";
                    let s = self.var_decls(is_const)?;
                    self.semi()?;
                    return Ok(s);
                }
                "function" => {
                    if let Tok::Ident(_) = self.peek_at(1) {
                        self.i += 1;
                        let f = self.func_rest(true, false, false)?;
                        return Ok(Stmt::Func(f));
                    }
                }
                "async" => {
                    if matches!(self.peek_at(1), Tok::Ident(f) if f == "function") && matches!(self.peek_at(2), Tok::Ident(_)) {
                        self.i += 2;
                        let f = self.func_rest(true, false, true)?;
                        return Ok(Stmt::Func(f));
                    }
                }
                "if" => {
                    self.i += 1;
                    self.expect_p("(")?;
                    let c = self.expr()?;
                    self.expect_p(")")?;
                    let t = Box::new(self.stmt()?);
                    let e = if self.eat_kw("else") { Some(Box::new(self.stmt()?)) } else { None };
                    return Ok(Stmt::If(c, t, e));
                }
                "while" => {
                    self.i += 1;
                    self.expect_p("(")?;
                    let c = self.expr()?;
                    self.expect_p(")")?;
                    return Ok(Stmt::While(c, Box::new(self.stmt()?)));
                }
                "do" => {
                    self.i += 1;
                    let b = Box::new(self.stmt()?);
                    if !self.eat_kw("while") {
                        return Err(format!("line {}: expected 'while'", self.line()));
                    }
                    self.expect_p("(")?;
                    let c = self.expr()?;
                    self.expect_p(")")?;
                    self.eat_p(";");
                    return Ok(Stmt::DoWhile(b, c));
                }
                "for" => {
                    self.i += 1;
                    return self.for_stmt();
                }
                "return" => {
                    self.i += 1;
                    let v = if self.is_p(";") || self.is_p("}") || self.t[self.i].nl || self.at_eof() { None } else { Some(self.expr()?) };
                    self.semi()?;
                    return Ok(Stmt::Return(v));
                }
                "break" => {
                    self.i += 1;
                    self.semi()?;
                    return Ok(Stmt::Break);
                }
                "continue" => {
                    self.i += 1;
                    self.semi()?;
                    return Ok(Stmt::Continue);
                }
                "throw" => {
                    self.i += 1;
                    let e = self.expr()?;
                    self.semi()?;
                    return Ok(Stmt::Throw(e));
                }
                "try" => {
                    self.i += 1;
                    let block = self.block()?;
                    let mut catch = None;
                    let mut finally = None;
                    if self.eat_kw("catch") {
                        let name: Rc<str> = if self.eat_p("(") {
                            let n = self.ident()?;
                            self.expect_p(")")?;
                            n
                        } else {
                            Rc::from("_e")
                        };
                        catch = Some((name, self.block()?));
                    }
                    if self.eat_kw("finally") {
                        finally = Some(self.block()?);
                    }
                    return Ok(Stmt::Try { block, catch, finally });
                }
                "switch" => {
                    self.i += 1;
                    self.expect_p("(")?;
                    let d = self.expr()?;
                    self.expect_p(")")?;
                    self.expect_p("{")?;
                    let mut cases = Vec::new();
                    while !self.is_p("}") {
                        let test = if self.eat_kw("case") {
                            Some(self.expr()?)
                        } else if self.eat_kw("default") {
                            None
                        } else {
                            return Err(format!("line {}: expected case/default", self.line()));
                        };
                        self.expect_p(":")?;
                        let mut body = Vec::new();
                        while !self.is_p("}") && !self.is_kw("case") && !self.is_kw("default") {
                            body.push(self.stmt()?);
                        }
                        cases.push((test, body));
                    }
                    self.expect_p("}")?;
                    return Ok(Stmt::Switch(d, cases));
                }
                _ => {}
            }
        }
        let e = self.expr()?;
        self.semi()?;
        Ok(Stmt::Expr(e))
    }

    fn var_decls(&mut self, is_const: bool) -> PR<Stmt> {
        let mut v = Vec::new();
        loop {
            let n = self.ident()?;
            let init = if self.eat_p("=") { Some(self.assign()?) } else { None };
            v.push((n, init));
            if !self.eat_p(",") {
                break;
            }
        }
        Ok(Stmt::Var(v, is_const))
    }

    fn for_stmt(&mut self) -> PR<Stmt> {
        self.expect_p("(")?;
        // for (let x of/in ...)
        let save = self.i;
        if self.is_kw("let") || self.is_kw("const") || self.is_kw("var") {
            self.i += 1;
            if let Tok::Ident(_) = self.peek() {
                let name = self.ident()?;
                if self.is_kw("of") || self.is_kw("in") {
                    let is_in = self.is_kw("in");
                    self.i += 1;
                    let iter = self.expr()?;
                    self.expect_p(")")?;
                    let body = Box::new(self.stmt()?);
                    return Ok(Stmt::ForOf { name, iter, body, is_in });
                }
            }
            self.i = save;
        }
        let init = if self.eat_p(";") {
            None
        } else if self.is_kw("let") || self.is_kw("const") || self.is_kw("var") {
            let c = self.is_kw("const");
            self.i += 1;
            let s = self.var_decls(c)?;
            self.expect_p(";")?;
            Some(Box::new(s))
        } else {
            let e = self.expr()?;
            self.expect_p(";")?;
            Some(Box::new(Stmt::Expr(e)))
        };
        let cond = if self.is_p(";") { None } else { Some(self.expr()?) };
        self.expect_p(";")?;
        let update = if self.is_p(")") { None } else { Some(self.expr()?) };
        self.expect_p(")")?;
        let body = Box::new(self.stmt()?);
        Ok(Stmt::For { init, cond, update, body })
    }

    fn func_rest(&mut self, named: bool, _expr: bool, is_async: bool) -> PR<Rc<FuncDef>> {
        let name = if named || matches!(self.peek(), Tok::Ident(_)) { Some(self.ident()?) } else { None };
        self.expect_p("(")?;
        let params = self.params()?;
        let body = self.async_block(is_async)?;
        Ok(Rc::new(FuncDef { name, params, body: FuncBody::Block(body), arrow: false, is_async }))
    }

    /// Parse a function body with `await` enabled or disabled (nested non-async functions reset it).
    fn async_block(&mut self, is_async: bool) -> PR<Vec<Stmt>> {
        let saved = self.in_async;
        self.in_async = if is_async { 1 } else { 0 };
        let b = self.block();
        self.in_async = saved;
        b
    }

    fn params(&mut self) -> PR<Vec<(Rc<str>, Option<Expr>)>> {
        let mut p = Vec::new();
        while !self.is_p(")") {
            let n = self.ident()?;
            let d = if self.eat_p("=") { Some(self.assign()?) } else { None };
            p.push((n, d));
            if !self.eat_p(",") {
                break;
            }
        }
        self.expect_p(")")?;
        Ok(p)
    }

    pub fn expr(&mut self) -> PR<Expr> {
        let e = self.assign()?;
        if self.is_p(",") {
            // comma operator: evaluate all, keep last (rare); fold as array-last via Binary(",")
            let mut cur = e;
            while self.eat_p(",") {
                let r = self.assign()?;
                cur = Expr::Binary(",", Box::new(cur), Box::new(r));
            }
            return Ok(cur);
        }
        Ok(e)
    }

    fn is_arrow_ahead(&self) -> bool {
        // at '(' : find matching ')' then check '=>'
        let mut depth = 0;
        let mut j = self.i;
        while j < self.t.len() {
            match &self.t[j].tok {
                Tok::P("(") => depth += 1,
                Tok::P(")") => {
                    depth -= 1;
                    if depth == 0 {
                        return matches!(self.t.get(j + 1).map(|t| &t.tok), Some(Tok::P("=>")));
                    }
                }
                Tok::Eof => return false,
                _ => {}
            }
            j += 1;
        }
        false
    }

    fn arrow_body(&mut self, params: Vec<(Rc<str>, Option<Expr>)>, is_async: bool) -> PR<Expr> {
        let saved = self.in_async;
        self.in_async = if is_async { 1 } else { 0 };
        let body = if self.is_p("{") { self.block().map(FuncBody::Block) } else { self.assign().map(FuncBody::Expr) };
        self.in_async = saved;
        Ok(Expr::Func(Rc::new(FuncDef { name: None, params, body: body?, arrow: true, is_async })))
    }

    fn assign(&mut self) -> PR<Expr> {
        // async arrow functions: async (a) => ..., async a => ...
        if self.is_kw("async") && !self.t[self.i + 1].nl {
            let save = self.i;
            self.i += 1;
            if self.is_p("(") && self.is_arrow_ahead() {
                self.i += 1;
                let params = self.params()?;
                self.expect_p("=>")?;
                return self.arrow_body(params, true);
            }
            if let (Tok::Ident(n), Tok::P("=>")) = (self.peek().clone(), self.peek_at(1).clone()) {
                if !is_keyword(&n) {
                    self.i += 2;
                    return self.arrow_body(vec![(Rc::from(n.as_str()), None)], true);
                }
            }
            self.i = save;
        }
        // arrow functions
        if self.is_p("(") && self.is_arrow_ahead() {
            self.i += 1;
            let params = self.params()?;
            self.expect_p("=>")?;
            return self.arrow_body(params, false);
        }
        if let (Tok::Ident(n), Tok::P("=>")) = (self.peek().clone(), self.peek_at(1).clone()) {
            if !is_keyword(&n) {
                self.i += 2;
                return self.arrow_body(vec![(Rc::from(n.as_str()), None)], false);
            }
        }
        let lhs = self.cond()?;
        if let Tok::P(p) = self.peek().clone() {
            let op: Option<Option<&'static str>> = match p {
                "=" => Some(None),
                "+=" => Some(Some("+")),
                "-=" => Some(Some("-")),
                "*=" => Some(Some("*")),
                "/=" => Some(Some("/")),
                "%=" => Some(Some("%")),
                "&=" => Some(Some("&")),
                "|=" => Some(Some("|")),
                "^=" => Some(Some("^")),
                "<<=" => Some(Some("<<")),
                ">>=" => Some(Some(">>")),
                "**=" => Some(Some("**")),
                "&&=" => Some(Some("&&")),
                "||=" => Some(Some("||")),
                "??=" => Some(Some("??")),
                _ => None,
            };
            if let Some(op) = op {
                self.i += 1;
                match lhs {
                    Expr::Ident(_) | Expr::Member(..) | Expr::Index(..) => {}
                    _ => return Err(format!("line {}: invalid assignment target", self.line())),
                }
                let rhs = self.assign()?;
                return Ok(Expr::Assign(Box::new(lhs), op, Box::new(rhs)));
            }
        }
        Ok(lhs)
    }

    fn cond(&mut self) -> PR<Expr> {
        let c = self.logic_or()?;
        if self.eat_p("?") {
            let a = self.assign()?;
            self.expect_p(":")?;
            let b = self.assign()?;
            return Ok(Expr::Cond(Box::new(c), Box::new(a), Box::new(b)));
        }
        Ok(c)
    }
    fn logic_or(&mut self) -> PR<Expr> {
        let mut l = self.logic_and()?;
        loop {
            if self.eat_p("||") {
                let r = self.logic_and()?;
                l = Expr::Logic("||", Box::new(l), Box::new(r));
            } else if self.eat_p("??") {
                let r = self.logic_and()?;
                l = Expr::Logic("??", Box::new(l), Box::new(r));
            } else {
                return Ok(l);
            }
        }
    }
    fn logic_and(&mut self) -> PR<Expr> {
        let mut l = self.binary(0)?;
        while self.eat_p("&&") {
            let r = self.binary(0)?;
            l = Expr::Logic("&&", Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn binary(&mut self, min: u8) -> PR<Expr> {
        let mut l = self.unary()?;
        loop {
            let (op, prec): (&'static str, u8) = match self.peek() {
                Tok::P(p) => match *p {
                    "|" => ("|", 1),
                    "^" => ("^", 2),
                    "&" => ("&", 3),
                    "==" => ("==", 4),
                    "!=" => ("!=", 4),
                    "===" => ("===", 4),
                    "!==" => ("!==", 4),
                    "<" => ("<", 5),
                    ">" => (">", 5),
                    "<=" => ("<=", 5),
                    ">=" => (">=", 5),
                    "<<" => ("<<", 6),
                    ">>" => (">>", 6),
                    ">>>" => (">>>", 6),
                    "+" => ("+", 7),
                    "-" => ("-", 7),
                    "*" => ("*", 8),
                    "/" => ("/", 8),
                    "%" => ("%", 8),
                    "**" => ("**", 9),
                    _ => return Ok(l),
                },
                Tok::Ident(k) if k == "in" => ("in", 5),
                Tok::Ident(k) if k == "instanceof" => ("instanceof", 5),
                _ => return Ok(l),
            };
            if prec < min {
                return Ok(l);
            }
            // `in` inside for-headers is handled before reaching here
            self.i += 1;
            let r = if op == "**" { self.binary(prec)? } else { self.binary(prec + 1)? };
            l = Expr::Binary(op, Box::new(l), Box::new(r));
        }
    }

    fn unary(&mut self) -> PR<Expr> {
        if let Tok::P(p) = self.peek().clone() {
            match p {
                "!" | "-" | "+" | "~" => {
                    self.i += 1;
                    let e = self.unary()?;
                    return Ok(Expr::Unary(p, Box::new(e)));
                }
                "++" | "--" => {
                    self.i += 1;
                    let e = self.unary()?;
                    return Ok(Expr::Update { target: Box::new(e), inc: p == "++", prefix: true });
                }
                _ => {}
            }
        }
        if self.is_kw("typeof") {
            self.i += 1;
            let e = self.unary()?;
            return Ok(Expr::Typeof(Box::new(e)));
        }
        if self.in_async > 0 && self.is_kw("await") {
            self.i += 1;
            let e = self.unary()?;
            return Ok(Expr::Await(Box::new(e)));
        }
        if self.is_kw("delete") {
            self.i += 1;
            let e = self.unary()?;
            return Ok(Expr::Unary("delete", Box::new(e)));
        }
        let e = self.postfix()?;
        Ok(e)
    }

    fn postfix(&mut self) -> PR<Expr> {
        let e = self.call()?;
        if !self.t[self.i].nl {
            if self.is_p("++") || self.is_p("--") {
                let inc = self.is_p("++");
                self.i += 1;
                return Ok(Expr::Update { target: Box::new(e), inc, prefix: false });
            }
        }
        Ok(e)
    }

    fn args(&mut self) -> PR<Vec<Expr>> {
        let mut a = Vec::new();
        while !self.is_p(")") {
            if self.eat_p("...") {
                a.push(Expr::Spread(Box::new(self.assign()?)));
            } else {
                a.push(self.assign()?);
            }
            if !self.eat_p(",") {
                break;
            }
        }
        self.expect_p(")")?;
        Ok(a)
    }

    fn call(&mut self) -> PR<Expr> {
        let mut e = if self.is_kw("new") {
            self.i += 1;
            let mut callee = self.primary()?;
            loop {
                if self.eat_p(".") {
                    let n = self.prop_name()?;
                    callee = Expr::Member(Box::new(callee), n, false);
                } else {
                    break;
                }
            }
            let args = if self.eat_p("(") { self.args()? } else { Vec::new() };
            Expr::New(Box::new(callee), args)
        } else {
            self.primary()?
        };
        loop {
            if self.eat_p(".") {
                let n = self.prop_name()?;
                e = Expr::Member(Box::new(e), n, false);
            } else if self.eat_p("?.") {
                if self.eat_p("(") {
                    let a = self.args()?;
                    e = Expr::Call(Box::new(e), a, true);
                } else if self.eat_p("[") {
                    let i = self.expr()?;
                    self.expect_p("]")?;
                    e = Expr::Index(Box::new(e), Box::new(i), true);
                } else {
                    let n = self.prop_name()?;
                    e = Expr::Member(Box::new(e), n, true);
                }
            } else if self.is_p("[") {
                self.i += 1;
                let i = self.expr()?;
                self.expect_p("]")?;
                e = Expr::Index(Box::new(e), Box::new(i), false);
            } else if self.is_p("(") {
                self.i += 1;
                let a = self.args()?;
                e = Expr::Call(Box::new(e), a, false);
            } else {
                return Ok(e);
            }
        }
    }

    fn prop_name(&mut self) -> PR<Rc<str>> {
        match self.next() {
            Tok::Ident(s) => Ok(Rc::from(s.as_str())),
            t => Err(format!("line {}: expected property name, found {}", self.line(), tok_name(&t))),
        }
    }

    fn primary(&mut self) -> PR<Expr> {
        let line = self.line();
        match self.next() {
            Tok::Num(n) => Ok(Expr::Num(n)),
            Tok::Str(s) => Ok(Expr::Str(Rc::from(s.as_str()))),
            Tok::Tpl(chunks) => {
                let mut parts = Vec::new();
                for c in chunks {
                    match c {
                        TplChunk::Str(s) => parts.push(TplPart::Str(Rc::from(s.as_str()))),
                        TplChunk::Expr(src) => parts.push(TplPart::Expr(parse_expression(&src)?)),
                    }
                }
                Ok(Expr::Template(parts))
            }
            Tok::Ident(id) => match id.as_str() {
                "true" => Ok(Expr::Bool(true)),
                "false" => Ok(Expr::Bool(false)),
                "null" => Ok(Expr::Null),
                "undefined" => Ok(Expr::Undef),
                "this" => Ok(Expr::This),
                "function" => {
                    let f = self.func_rest(false, true, false)?;
                    Ok(Expr::Func(f))
                }
                "async" if matches!(self.peek(), Tok::Ident(f) if f == "function") => {
                    self.i += 1;
                    let f = self.func_rest(false, true, true)?;
                    Ok(Expr::Func(f))
                }
                _ => {
                    if is_keyword(&id) {
                        Err(format!("line {}: unexpected keyword '{}'", line, id))
                    } else {
                        Ok(Expr::Ident(Rc::from(id.as_str())))
                    }
                }
            },
            Tok::P("(") => {
                let e = self.expr()?;
                self.expect_p(")")?;
                Ok(e)
            }
            Tok::P("[") => {
                let mut v = Vec::new();
                while !self.is_p("]") {
                    if self.eat_p("...") {
                        v.push(Expr::Spread(Box::new(self.assign()?)));
                    } else {
                        v.push(self.assign()?);
                    }
                    if !self.eat_p(",") {
                        break;
                    }
                }
                self.expect_p("]")?;
                Ok(Expr::Array(v))
            }
            Tok::P("{") => {
                let mut props = Vec::new();
                while !self.is_p("}") {
                    if self.eat_p("...") {
                        props.push((PropKey::Spread, self.assign()?));
                    } else {
                        let mut method_async = false;
                        if self.is_kw("async") && matches!(self.peek_at(1), Tok::Ident(_) | Tok::Str(_)) && matches!(self.peek_at(2), Tok::P("(")) {
                            self.i += 1;
                            method_async = true;
                        }
                        let key = match self.next() {
                            Tok::Ident(s) => PropKey::Name(Rc::from(s.as_str())),
                            Tok::Str(s) => PropKey::Name(Rc::from(s.as_str())),
                            Tok::Num(n) => PropKey::Name(Rc::from(super::num_to_string(n).as_str())),
                            Tok::P("[") => {
                                let e = self.assign()?;
                                self.expect_p("]")?;
                                PropKey::Computed(e)
                            }
                            t => return Err(format!("line {}: bad object key {}", line, tok_name(&t))),
                        };
                        if self.eat_p(":") {
                            let v = self.assign()?;
                            props.push((key, v));
                        } else if self.is_p("(") {
                            // method shorthand
                            self.i += 1;
                            let params = self.params()?;
                            let body = self.async_block(method_async)?;
                            let name = if let PropKey::Name(n) = &key { Some(n.clone()) } else { None };
                            props.push((key, Expr::Func(Rc::new(FuncDef { name, params, body: FuncBody::Block(body), arrow: false, is_async: method_async }))));
                        } else if let PropKey::Name(n) = &key {
                            // shorthand {a}
                            let v = Expr::Ident(n.clone());
                            props.push((key, v));
                        } else {
                            return Err(format!("line {}: bad object literal", line));
                        }
                    }
                    if !self.eat_p(",") {
                        break;
                    }
                }
                self.expect_p("}")?;
                Ok(Expr::Object(props))
            }
            t => Err(format!("line {}: unexpected {}", line, tok_name(&t))),
        }
    }
}
