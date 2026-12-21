//! KiteScript lexer. Produces a flat token vector with newline-before flags
//! (used for automatic semicolon insertion).
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq)]
pub enum TplChunk {
    Str(String),
    Expr(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Num(f64),
    Str(String),
    Tpl(Vec<TplChunk>),
    Ident(String),
    P(&'static str),
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub nl: bool,
    pub line: u32,
}

const PUNCTS: &[&str] = &[
    "...", "===", "!==", "**=", "<<=", ">>=", ">>>", "&&=", "||=", "??=", "=>", "==", "!=", "<=", ">=", "&&", "||", "??", "?.",
    "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<", ">>", "**", "{", "}", "(", ")", "[", "]", ";", ",", "<",
    ">", "+", "-", "*", "/", "%", "&", "|", "^", "!", "~", "?", ":", "=", ".",
];

pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    let c: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut line = 1u32;
    let mut nl = false;
    let mut out = Vec::new();
    while i < c.len() {
        let ch = c[i];
        if ch == '\n' {
            line += 1;
            nl = true;
            i += 1;
            continue;
        }
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch == '/' && i + 1 < c.len() && c[i + 1] == '/' {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if ch == '/' && i + 1 < c.len() && c[i + 1] == '*' {
            i += 2;
            while i + 1 < c.len() && !(c[i] == '*' && c[i + 1] == '/') {
                if c[i] == '\n' {
                    line += 1;
                    nl = true;
                }
                i += 1;
            }
            i += 2;
            continue;
        }
        let tok;
        if ch.is_ascii_digit() || (ch == '.' && i + 1 < c.len() && c[i + 1].is_ascii_digit()) {
            let st = i;
            if ch == '0' && i + 1 < c.len() && (c[i + 1] == 'x' || c[i + 1] == 'X') {
                i += 2;
                let mut v = 0f64;
                while i < c.len() && c[i].is_ascii_hexdigit() {
                    v = v * 16.0 + c[i].to_digit(16).unwrap() as f64;
                    i += 1;
                }
                tok = Tok::Num(v);
            } else {
                while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                    i += 1;
                }
                if i < c.len() && (c[i] == 'e' || c[i] == 'E') {
                    i += 1;
                    if i < c.len() && (c[i] == '+' || c[i] == '-') {
                        i += 1;
                    }
                    while i < c.len() && c[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                let s: String = c[st..i].iter().collect();
                tok = Tok::Num(s.parse::<f64>().map_err(|_| format!("line {}: bad number {}", line, s))?);
            }
        } else if ch.is_alphabetic() || ch == '_' || ch == '$' {
            let st = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_' || c[i] == '$') {
                i += 1;
            }
            tok = Tok::Ident(c[st..i].iter().collect());
        } else if ch == '"' || ch == '\'' {
            let q = ch;
            i += 1;
            let mut s = String::new();
            while i < c.len() && c[i] != q {
                if c[i] == '\\' && i + 1 < c.len() {
                    i += 1;
                    i += read_escape(&c, i, &mut s);
                    continue;
                }
                if c[i] == '\n' {
                    return Err(format!("line {}: unterminated string", line));
                }
                s.push(c[i]);
                i += 1;
            }
            i += 1;
            tok = Tok::Str(s);
        } else if ch == '`' {
            i += 1;
            let mut chunks = Vec::new();
            let mut cur = String::new();
            while i < c.len() && c[i] != '`' {
                if c[i] == '\\' && i + 1 < c.len() {
                    i += 1;
                    i += read_escape(&c, i, &mut cur);
                    continue;
                }
                if c[i] == '$' && i + 1 < c.len() && c[i + 1] == '{' {
                    if !cur.is_empty() {
                        chunks.push(TplChunk::Str(core::mem::take(&mut cur)));
                    }
                    i += 2;
                    let mut depth = 1;
                    let st = i;
                    while i < c.len() {
                        match c[i] {
                            '{' => depth += 1,
                            '}' => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            _ => {}
                        }
                        i += 1;
                    }
                    chunks.push(TplChunk::Expr(c[st..i].iter().collect()));
                    i += 1;
                    continue;
                }
                if c[i] == '\n' {
                    line += 1;
                }
                cur.push(c[i]);
                i += 1;
            }
            i += 1;
            if !cur.is_empty() {
                chunks.push(TplChunk::Str(cur));
            }
            tok = Tok::Tpl(chunks);
        } else {
            let mut found = None;
            for p in PUNCTS {
                let pc: Vec<char> = p.chars().collect();
                if i + pc.len() <= c.len() && c[i..i + pc.len()] == pc[..] {
                    found = Some(*p);
                    break;
                }
            }
            match found {
                Some(p) => {
                    // "?." followed by digit is a ternary, not optional chaining
                    if p == "?." && i + 2 < c.len() && c[i + 2].is_ascii_digit() {
                        i += 1;
                        tok = Tok::P("?");
                    } else {
                        i += p.chars().count();
                        tok = Tok::P(p);
                    }
                }
                None => return Err(format!("line {}: unexpected character '{}'", line, ch)),
            }
        }
        out.push(Token { tok, nl, line });
        nl = false;
    }
    out.push(Token { tok: Tok::Eof, nl: true, line });
    Ok(out)
}

fn read_escape(c: &[char], i: usize, s: &mut String) -> usize {
    match c[i] {
        'n' => s.push('\n'),
        't' => s.push('\t'),
        'r' => s.push('\r'),
        '0' => s.push('\0'),
        'b' => s.push('\u{8}'),
        'u' => {
            if i + 4 < c.len() {
                let h: String = c[i + 1..i + 5].iter().collect();
                if let Ok(v) = u32::from_str_radix(&h, 16) {
                    s.push(char::from_u32(v).unwrap_or('?'));
                    return 5;
                }
            }
            s.push('u');
        }
        'x' => {
            if i + 2 < c.len() {
                let h: String = c[i + 1..i + 3].iter().collect();
                if let Ok(v) = u32::from_str_radix(&h, 16) {
                    s.push(char::from_u32(v).unwrap_or('?'));
                    return 3;
                }
            }
            s.push('x');
        }
        other => s.push(other),
    }
    1
}

pub fn is_keyword(s: &str) -> bool {
    matches!(
        s,
        "let" | "const" | "var" | "function" | "return" | "if" | "else" | "while" | "for" | "do" | "break" | "continue" | "of" | "in"
            | "true" | "false" | "null" | "undefined" | "this" | "typeof" | "throw" | "try" | "catch" | "finally" | "switch"
            | "case" | "default" | "new" | "delete"
    ) && !s.is_empty()
}

#[allow(dead_code)]
pub fn tok_name(t: &Tok) -> String {
    match t {
        Tok::Num(n) => n.to_string(),
        Tok::Str(s) => format!("\"{}\"", s),
        Tok::Tpl(_) => "template".into(),
        Tok::Ident(s) => s.clone(),
        Tok::P(p) => (*p).into(),
        Tok::Eof => "end of file".into(),
    }
}
