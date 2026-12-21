//! Chess engine: legal move generation (castling, en passant, promotion), FEN I/O and an
//! alpha-beta negamax search (iterative deepening, MVV-LVA ordering, quiescence, node budget).
//! Square index = rank*8 + file, rank 0 = White's back rank. Pieces: 1..6 = P N B R Q K, negative = Black.
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub const P: i8 = 1;
pub const N: i8 = 2;
pub const B: i8 = 3;
pub const R: i8 = 4;
pub const Q: i8 = 5;
pub const K: i8 = 6;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Move {
    pub from: u8,
    pub to: u8,
    pub promo: i8, // 0 or N/B/R/Q
}

#[derive(Clone)]
pub struct Board {
    pub sq: [i8; 64],
    pub white: bool,
    /// bit0 WK, bit1 WQ, bit2 BK, bit3 BQ
    pub castle: u8,
    pub ep: i8,
    pub halfmove: u32,
    pub fullmove: u32,
}

const KN: [(i8, i8); 8] = [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)];
const KG: [(i8, i8); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];
const DIAG: [(i8, i8); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];
const ORTH: [(i8, i8); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

impl Board {
    pub fn start() -> Board {
        Board::from_fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1").unwrap()
    }

    pub fn from_fen(fen: &str) -> Result<Board, String> {
        let mut parts = fen.split_whitespace();
        let placement = parts.next().ok_or("empty FEN")?;
        let mut b = Board { sq: [0; 64], white: true, castle: 0, ep: -1, halfmove: 0, fullmove: 1 };
        let mut rank = 7i32;
        let mut file = 0i32;
        for c in placement.chars() {
            match c {
                '/' => {
                    rank -= 1;
                    file = 0;
                }
                '1'..='8' => file += c as i32 - '0' as i32,
                _ => {
                    if !(0..8).contains(&rank) || !(0..8).contains(&file) {
                        return Err("bad FEN placement".to_string());
                    }
                    let t = match c.to_ascii_lowercase() {
                        'p' => P,
                        'n' => N,
                        'b' => B,
                        'r' => R,
                        'q' => Q,
                        'k' => K,
                        _ => return Err("bad FEN piece".to_string()),
                    };
                    b.sq[(rank * 8 + file) as usize] = if c.is_ascii_uppercase() { t } else { -t };
                    file += 1;
                }
            }
        }
        b.white = parts.next().unwrap_or("w") == "w";
        for c in parts.next().unwrap_or("-").chars() {
            match c {
                'K' => b.castle |= 1,
                'Q' => b.castle |= 2,
                'k' => b.castle |= 4,
                'q' => b.castle |= 8,
                _ => {}
            }
        }
        let ep = parts.next().unwrap_or("-");
        if ep.len() == 2 {
            let f = ep.as_bytes()[0] as i8 - b'a' as i8;
            let r = ep.as_bytes()[1] as i8 - b'1' as i8;
            if (0..8).contains(&f) && (0..8).contains(&r) {
                b.ep = r * 8 + f;
            }
        }
        b.halfmove = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        b.fullmove = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1);
        if b.king_sq(true).is_none() || b.king_sq(false).is_none() {
            return Err("FEN needs both kings".to_string());
        }
        Ok(b)
    }

    pub fn to_fen(&self) -> String {
        let mut s = String::new();
        for rank in (0..8).rev() {
            let mut empty = 0;
            for file in 0..8 {
                let p = self.sq[rank * 8 + file];
                if p == 0 {
                    empty += 1;
                } else {
                    if empty > 0 {
                        s.push_str(&empty.to_string());
                        empty = 0;
                    }
                    let c = match p.abs() {
                        P => 'p',
                        N => 'n',
                        B => 'b',
                        R => 'r',
                        Q => 'q',
                        _ => 'k',
                    };
                    s.push(if p > 0 { c.to_ascii_uppercase() } else { c });
                }
            }
            if empty > 0 {
                s.push_str(&empty.to_string());
            }
            if rank > 0 {
                s.push('/');
            }
        }
        s.push(' ');
        s.push(if self.white { 'w' } else { 'b' });
        s.push(' ');
        if self.castle == 0 {
            s.push('-');
        } else {
            if self.castle & 1 != 0 {
                s.push('K');
            }
            if self.castle & 2 != 0 {
                s.push('Q');
            }
            if self.castle & 4 != 0 {
                s.push('k');
            }
            if self.castle & 8 != 0 {
                s.push('q');
            }
        }
        s.push(' ');
        if self.ep >= 0 {
            s.push((b'a' + (self.ep % 8) as u8) as char);
            s.push((b'1' + (self.ep / 8) as u8) as char);
        } else {
            s.push('-');
        }
        s.push_str(&format!(" {} {}", self.halfmove, self.fullmove));
        s
    }

    pub fn king_sq(&self, white: bool) -> Option<usize> {
        let k = if white { K } else { -K };
        self.sq.iter().position(|&p| p == k)
    }

    /// Is square `s` attacked by the side `by_white`?
    pub fn attacked(&self, s: usize, by_white: bool) -> bool {
        let sgn: i8 = if by_white { 1 } else { -1 };
        let (r, f) = ((s / 8) as i8, (s % 8) as i8);
        // pawns
        let pr = r - sgn;
        for df in [-1i8, 1] {
            let (rr, ff) = (pr, f + df);
            if (0..8).contains(&rr) && (0..8).contains(&ff) && self.sq[(rr * 8 + ff) as usize] == P * sgn {
                return true;
            }
        }
        for (dr, df) in KN {
            let (rr, ff) = (r + dr, f + df);
            if (0..8).contains(&rr) && (0..8).contains(&ff) && self.sq[(rr * 8 + ff) as usize] == N * sgn {
                return true;
            }
        }
        for (dr, df) in KG {
            let (rr, ff) = (r + dr, f + df);
            if (0..8).contains(&rr) && (0..8).contains(&ff) && self.sq[(rr * 8 + ff) as usize] == K * sgn {
                return true;
            }
        }
        for (dirs, a, b) in [(&DIAG, B, Q), (&ORTH, R, Q)] {
            for &(dr, df) in dirs.iter() {
                let (mut rr, mut ff) = (r + dr, f + df);
                while (0..8).contains(&rr) && (0..8).contains(&ff) {
                    let p = self.sq[(rr * 8 + ff) as usize];
                    if p != 0 {
                        if p == a * sgn || p == b * sgn {
                            return true;
                        }
                        break;
                    }
                    rr += dr;
                    ff += df;
                }
            }
        }
        false
    }

    pub fn in_check(&self, white: bool) -> bool {
        match self.king_sq(white) {
            Some(k) => self.attacked(k, !white),
            None => false,
        }
    }

    fn push_pawn(&self, from: usize, to: usize, out: &mut Vec<Move>) {
        let last = to / 8 == 7 || to / 8 == 0;
        if last {
            for pr in [Q, R, B, N] {
                out.push(Move { from: from as u8, to: to as u8, promo: pr });
            }
        } else {
            out.push(Move { from: from as u8, to: to as u8, promo: 0 });
        }
    }

    pub fn pseudo_moves(&self, captures_only: bool) -> Vec<Move> {
        let mut out = Vec::with_capacity(48);
        let sgn: i8 = if self.white { 1 } else { -1 };
        for s in 0..64usize {
            let p = self.sq[s];
            if p == 0 || (p > 0) != self.white {
                continue;
            }
            let (r, f) = ((s / 8) as i8, (s % 8) as i8);
            match p.abs() {
                P => {
                    let fwd = r + sgn;
                    if (0..8).contains(&fwd) {
                        let t = (fwd * 8 + f) as usize;
                        if self.sq[t] == 0 && (!captures_only || fwd == 7 || fwd == 0) {
                            self.push_pawn(s, t, &mut out);
                            let start = if self.white { 1 } else { 6 };
                            if r == start && self.sq[((r + 2 * sgn) * 8 + f) as usize] == 0 && !captures_only {
                                out.push(Move { from: s as u8, to: ((r + 2 * sgn) * 8 + f) as u8, promo: 0 });
                            }
                        }
                        for df in [-1i8, 1] {
                            let ff = f + df;
                            if !(0..8).contains(&ff) {
                                continue;
                            }
                            let t = (fwd * 8 + ff) as usize;
                            let tp = self.sq[t];
                            if (tp != 0 && (tp > 0) != self.white) || t as i8 == self.ep {
                                self.push_pawn(s, t, &mut out);
                            }
                        }
                    }
                }
                N | K => {
                    let tbl: &[(i8, i8); 8] = if p.abs() == N { &KN } else { &KG };
                    for &(dr, df) in tbl.iter() {
                        let (rr, ff) = (r + dr, f + df);
                        if !(0..8).contains(&rr) || !(0..8).contains(&ff) {
                            continue;
                        }
                        let t = (rr * 8 + ff) as usize;
                        let tp = self.sq[t];
                        if tp == 0 {
                            if !captures_only {
                                out.push(Move { from: s as u8, to: t as u8, promo: 0 });
                            }
                        } else if (tp > 0) != self.white {
                            out.push(Move { from: s as u8, to: t as u8, promo: 0 });
                        }
                    }
                    if p.abs() == K && !captures_only {
                        let (home, ks, qs) = if self.white { (4usize, 1u8, 2u8) } else { (60usize, 4u8, 8u8) };
                        if s == home && !self.attacked(home, !self.white) {
                            if self.castle & ks != 0 && self.sq[home + 1] == 0 && self.sq[home + 2] == 0 && self.sq[home + 3] == R * sgn && !self.attacked(home + 1, !self.white) && !self.attacked(home + 2, !self.white) {
                                out.push(Move { from: s as u8, to: (home + 2) as u8, promo: 0 });
                            }
                            if self.castle & qs != 0
                                && self.sq[home - 1] == 0
                                && self.sq[home - 2] == 0
                                && self.sq[home - 3] == 0
                                && self.sq[home - 4] == R * sgn
                                && !self.attacked(home - 1, !self.white)
                                && !self.attacked(home - 2, !self.white)
                            {
                                out.push(Move { from: s as u8, to: (home - 2) as u8, promo: 0 });
                            }
                        }
                    }
                }
                B | R | Q => {
                    let a: &[&[(i8, i8); 4]] = match p.abs() {
                        B => &[&DIAG],
                        R => &[&ORTH],
                        _ => &[&DIAG, &ORTH],
                    };
                    for dirs in a {
                        for &(dr, df) in dirs.iter() {
                            let (mut rr, mut ff) = (r + dr, f + df);
                            while (0..8).contains(&rr) && (0..8).contains(&ff) {
                                let t = (rr * 8 + ff) as usize;
                                let tp = self.sq[t];
                                if tp == 0 {
                                    if !captures_only {
                                        out.push(Move { from: s as u8, to: t as u8, promo: 0 });
                                    }
                                } else {
                                    if (tp > 0) != self.white {
                                        out.push(Move { from: s as u8, to: t as u8, promo: 0 });
                                    }
                                    break;
                                }
                                rr += dr;
                                ff += df;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Apply a pseudo-legal move (no legality check).
    pub fn make(&self, m: Move) -> Board {
        let mut b = self.clone();
        let (f, t) = (m.from as usize, m.to as usize);
        let p = b.sq[f];
        let cap = b.sq[t];
        b.sq[f] = 0;
        b.sq[t] = if m.promo != 0 { m.promo * p.signum() } else { p };
        if p.abs() == P && t as i8 == self.ep {
            let cs = if self.white { t - 8 } else { t + 8 };
            b.sq[cs] = 0;
        }
        b.ep = -1;
        if p.abs() == P && (t as i32 - f as i32).abs() == 16 {
            b.ep = ((f + t) / 2) as i8;
        }
        if p.abs() == K {
            if (t as i32 - f as i32).abs() == 2 {
                if t > f {
                    b.sq[f + 1] = b.sq[f + 3];
                    b.sq[f + 3] = 0;
                } else {
                    b.sq[f - 1] = b.sq[f - 4];
                    b.sq[f - 4] = 0;
                }
            }
            if self.white {
                b.castle &= !3;
            } else {
                b.castle &= !12;
            }
        }
        for (sq, mask) in [(0usize, 2u8), (7, 1), (56, 8), (63, 4), (4, 3), (60, 12)] {
            if f == sq || t == sq {
                b.castle &= !mask;
            }
        }
        b.halfmove = if p.abs() == P || cap != 0 { 0 } else { self.halfmove + 1 };
        if !self.white {
            b.fullmove += 1;
        }
        b.white = !self.white;
        b
    }

    pub fn legal_moves(&self) -> Vec<Move> {
        let mut v = Vec::with_capacity(40);
        for m in self.pseudo_moves(false) {
            let nb = self.make(m);
            if !nb.in_check(self.white) {
                v.push(m);
            }
        }
        v
    }

    pub fn status(&self) -> &'static str {
        let moves = self.legal_moves();
        let chk = self.in_check(self.white);
        if moves.is_empty() {
            return if chk { "checkmate" } else { "stalemate" };
        }
        if self.halfmove >= 100 {
            return "draw";
        }
        // insufficient material: K vs K, K+minor vs K
        let mut minors = 0;
        for &p in self.sq.iter() {
            match p.abs() {
                0 | K => {}
                N | B => minors += 1,
                _ => {
                    minors = 99;
                    break;
                }
            }
        }
        if minors <= 1 {
            return "draw";
        }
        if chk {
            "check"
        } else {
            "ongoing"
        }
    }

    pub fn perft(&self, depth: u32) -> u64 {
        if depth == 0 {
            return 1;
        }
        let mut n = 0;
        for m in self.legal_moves() {
            n += self.make(m).perft(depth - 1);
        }
        n
    }
}

pub fn move_to_uci(m: Move) -> String {
    let mut s = String::new();
    s.push((b'a' + m.from % 8) as char);
    s.push((b'1' + m.from / 8) as char);
    s.push((b'a' + m.to % 8) as char);
    s.push((b'1' + m.to / 8) as char);
    match m.promo {
        Q => s.push('q'),
        R => s.push('r'),
        B => s.push('b'),
        N => s.push('n'),
        _ => {}
    }
    s
}

// ------------------------------------------------------------------ evaluation & search
const VAL: [i32; 7] = [0, 100, 320, 330, 500, 900, 0];

const PST_P: [i32; 64] = [
    0, 0, 0, 0, 0, 0, 0, 0, 5, 10, 10, -20, -20, 10, 10, 5, 5, -5, -10, 0, 0, -10, -5, 5, 0, 0, 0, 20, 20, 0, 0, 0, 5, 5, 10, 25, 25, 10, 5, 5, 10, 10, 20, 30, 30, 20, 10, 10, 50, 50, 50, 50, 50, 50, 50,
    50, 0, 0, 0, 0, 0, 0, 0, 0,
];
const PST_N: [i32; 64] = [
    -50, -40, -30, -30, -30, -30, -40, -50, -40, -20, 0, 5, 5, 0, -20, -40, -30, 5, 10, 15, 15, 10, 5, -30, -30, 0, 15, 20, 20, 15, 0, -30, -30, 5, 15, 20, 20, 15, 5, -30, -30, 0, 10, 15, 15, 10, 0, -30,
    -40, -20, 0, 0, 0, 0, -20, -40, -50, -40, -30, -30, -30, -30, -40, -50,
];
const PST_B: [i32; 64] = [
    -20, -10, -10, -10, -10, -10, -10, -20, -10, 5, 0, 0, 0, 0, 5, -10, -10, 10, 10, 10, 10, 10, 10, -10, -10, 0, 10, 10, 10, 10, 0, -10, -10, 5, 5, 10, 10, 5, 5, -10, -10, 0, 5, 10, 10, 5, 0, -10, -10, 0,
    0, 0, 0, 0, 0, -10, -20, -10, -10, -10, -10, -10, -10, -20,
];
const PST_R: [i32; 64] = [
    0, 0, 0, 5, 5, 0, 0, 0, -5, 0, 0, 0, 0, 0, 0, -5, -5, 0, 0, 0, 0, 0, 0, -5, -5, 0, 0, 0, 0, 0, 0, -5, -5, 0, 0, 0, 0, 0, 0, -5, -5, 0, 0, 0, 0, 0, 0, -5, 5, 10, 10, 10, 10, 10, 10, 5, 0, 0, 0, 0, 0, 0, 0, 0,
];
const PST_Q: [i32; 64] = [
    -20, -10, -10, -5, -5, -10, -10, -20, -10, 0, 5, 0, 0, 0, 0, -10, -10, 5, 5, 5, 5, 5, 0, -10, 0, 0, 5, 5, 5, 5, 0, -5, -5, 0, 5, 5, 5, 5, 0, -5, -10, 0, 5, 5, 5, 5, 0, -10, -10, 0, 0, 0, 0, 0, 0, -10, -20,
    -10, -10, -5, -5, -10, -10, -20,
];
const PST_K: [i32; 64] = [
    20, 30, 10, 0, 0, 10, 30, 20, 20, 20, 0, 0, 0, 0, 20, 20, -10, -20, -20, -20, -20, -20, -20, -10, -20, -30, -30, -40, -40, -30, -30, -20, -30, -40, -40, -50, -50, -40, -40, -30, -30, -40, -40, -50, -50,
    -40, -40, -30, -30, -40, -40, -50, -50, -40, -40, -30, -30, -40, -40, -50, -50, -40, -40, -30,
];

fn pst(p: i8, s: usize) -> i32 {
    let idx = if p > 0 { s } else { (7 - s / 8) * 8 + s % 8 };
    match p.abs() {
        P => PST_P[idx],
        N => PST_N[idx],
        B => PST_B[idx],
        R => PST_R[idx],
        Q => PST_Q[idx],
        _ => PST_K[idx],
    }
}

/// Static evaluation from the side-to-move's perspective (centipawns).
pub fn evaluate(b: &Board) -> i32 {
    let mut score = 0;
    for s in 0..64 {
        let p = b.sq[s];
        if p == 0 {
            continue;
        }
        let v = VAL[p.abs() as usize] + pst(p, s);
        score += if p > 0 { v } else { -v };
    }
    if b.white {
        score
    } else {
        -score
    }
}

pub struct Searcher {
    pub nodes: u64,
    pub budget: u64,
    pub stopped: bool,
}

const MATE: i32 = 100_000;

fn order_key(b: &Board, m: &Move) -> i32 {
    let victim = b.sq[m.to as usize].abs();
    let mover = b.sq[m.from as usize].abs();
    let mut k = 0;
    if victim != 0 {
        k += 10_000 + VAL[victim as usize] * 10 - VAL[mover as usize];
    } else if m.to as i8 == b.ep && mover == P {
        k += 10_000 + 900;
    }
    if m.promo != 0 {
        k += 8_000 + VAL[m.promo as usize];
    }
    k
}

impl Searcher {
    fn quiesce(&mut self, b: &Board, mut alpha: i32, beta: i32) -> i32 {
        self.nodes += 1;
        let stand = evaluate(b);
        if stand >= beta {
            return beta;
        }
        if stand > alpha {
            alpha = stand;
        }
        let mut ms = b.pseudo_moves(true);
        ms.sort_by_key(|m| -order_key(b, m));
        for m in ms {
            let nb = b.make(m);
            if nb.in_check(b.white) {
                continue;
            }
            let sc = -self.quiesce(&nb, -beta, -alpha);
            if sc >= beta {
                return beta;
            }
            if sc > alpha {
                alpha = sc;
            }
            if self.nodes > self.budget {
                self.stopped = true;
                break;
            }
        }
        alpha
    }

    fn negamax(&mut self, b: &Board, depth: i32, mut alpha: i32, beta: i32, ply: i32) -> i32 {
        if depth <= 0 {
            return self.quiesce(b, alpha, beta);
        }
        self.nodes += 1;
        if b.halfmove >= 100 {
            return 0;
        }
        let mut ms = b.pseudo_moves(false);
        ms.sort_by_key(|m| -order_key(b, m));
        let mut any = false;
        for m in ms {
            let nb = b.make(m);
            if nb.in_check(b.white) {
                continue;
            }
            any = true;
            let sc = -self.negamax(&nb, depth - 1, -beta, -alpha, ply + 1);
            if self.stopped {
                return 0;
            }
            if sc >= beta {
                return beta;
            }
            if sc > alpha {
                alpha = sc;
            }
            if self.nodes > self.budget {
                self.stopped = true;
                return 0;
            }
        }
        if !any {
            return if b.in_check(b.white) { -MATE + ply } else { 0 };
        }
        alpha
    }
}

/// Pick the best move; searches depth 1..=max_depth until `node_budget` is exhausted.
pub fn best_move(b: &Board, max_depth: i32, node_budget: u64) -> Option<(Move, i32)> {
    let mut moves = b.legal_moves();
    if moves.is_empty() {
        return None;
    }
    moves.sort_by_key(|m| -order_key(b, m));
    let mut best = (moves[0], 0);
    let mut s = Searcher { nodes: 0, budget: node_budget, stopped: false };
    for depth in 1..=max_depth.max(1) {
        let mut cur_best: Option<(Move, i32)> = None;
        let mut alpha = -MATE - 1;
        for &m in &moves {
            let nb = b.make(m);
            let sc = -s.negamax(&nb, depth - 1, -MATE - 1, -alpha, 1);
            if s.stopped {
                break;
            }
            if cur_best.map(|c| sc > c.1).unwrap_or(true) {
                cur_best = Some((m, sc));
                alpha = sc;
            }
        }
        if s.stopped {
            break;
        }
        if let Some(c) = cur_best {
            best = c;
            // put best first for the next iteration
            if let Some(i) = moves.iter().position(|&m| m == c.0) {
                moves.swap(0, i);
            }
            if c.1 > MATE - 100 {
                break;
            }
        }
    }
    Some(best)
}

pub fn parse_uci(b: &Board, s: &str) -> Option<Move> {
    let by = s.as_bytes();
    if by.len() < 4 {
        return None;
    }
    let f = (by[0].wrapping_sub(b'a')) + 8 * (by[1].wrapping_sub(b'1'));
    let t = (by[2].wrapping_sub(b'a')) + 8 * (by[3].wrapping_sub(b'1'));
    if f >= 64 || t >= 64 {
        return None;
    }
    let promo = match by.get(4) {
        Some(b'q') => Q,
        Some(b'r') => R,
        Some(b'b') => B,
        Some(b'n') => N,
        _ => 0,
    };
    b.legal_moves().into_iter().find(|m| m.from == f && m.to == t && (m.promo == promo || (promo == 0 && m.promo == Q && false)))
}
