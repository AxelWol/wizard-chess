//! Computer opponent: iterative-deepening alpha-beta search.
//!
//! The search advances one root move per [`Searcher::step`], so a background
//! thread can loop over it natively while the web build runs slices per frame.

use crate::{Board, Color, Kind, Move, Sq, file, mix, rank};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Level {
    Novice,
    Adept,
    Master,
    Archon,
    Regent,
}

impl Level {
    pub const ALL: [Level; 5] =
        [Level::Novice, Level::Adept, Level::Master, Level::Archon, Level::Regent];

    pub fn name(self) -> &'static str {
        ["Novice", "Adept", "Master", "Archon", "Hollow Regent"][self as usize]
    }
    /// Rough relative strength, used to simulate bracket games. Not a measured Elo.
    pub fn rating(self) -> i32 {
        [700, 1100, 1500, 1800, 2000][self as usize]
    }
    fn max_depth(self) -> i32 {
        [1, 2, 4, 6, 40][self as usize]
    }
    /// Random centipawns added to each root move: larger means more mistakes.
    fn noise(self) -> i32 {
        [160, 60, 15, 0, 0][self as usize]
    }
    pub fn think_seconds(self) -> f32 {
        [0.2, 0.4, 1.0, 2.0, 4.0][self as usize]
    }
}

const INF: i32 = 32_000;
const MATE: i32 = 30_000;
const TT_BITS: usize = 18;

#[derive(Clone, Copy)]
struct Entry {
    key: u64,
    best: Option<Move>,
    score: i16,
    depth: i8,
    /// 0 exact, 1 lower bound, 2 upper bound.
    bound: u8,
}

pub struct Searcher {
    root: Board,
    level: Level,
    moves: Vec<(Move, i32)>,
    depth: i32,
    index: usize,
    best: Option<(Move, i32)>,
    /// Best of the depth in progress, usable once its first move is searched.
    partial: Option<(Move, i32)>,
    tt: Vec<Option<Entry>>,
    killers: [[Option<Move>; 2]; 64],
    history: Vec<i32>,
    path: Vec<u64>,
    pub nodes: u64,
    seed: u64,
    aborted: bool,
}

type Stop<'a> = &'a mut dyn FnMut() -> bool;

impl Searcher {
    /// `hashes` are all positions of the game so far, ending with `root`.
    pub fn new(root: Board, mut hashes: Vec<u64>, level: Level, seed: u64) -> Self {
        hashes.pop();
        let moves = root.legal_moves().into_iter().map(|m| (m, 0)).collect();
        Searcher {
            root,
            level,
            moves,
            depth: 1,
            index: 0,
            best: None,
            partial: None,
            tt: vec![None; 1 << TT_BITS],
            killers: [[None; 2]; 64],
            history: vec![0; 2 * 64 * 64],
            path: hashes,
            nodes: 0,
            seed: mix(seed),
            aborted: false,
        }
    }

    pub fn depth(&self) -> i32 {
        self.depth
    }

    /// Best move found so far with its score for the side to move.
    pub fn result(&self) -> Option<(Move, i32)> {
        self.partial.or(self.best).or(self.moves.first().copied())
    }

    /// Searches one root move. Returns true when the search is complete or stopped.
    pub fn step(&mut self, stop: Stop) -> bool {
        if self.moves.is_empty() || self.depth > self.level.max_depth() {
            return true;
        }
        let noise = self.level.noise();
        let m = self.moves[self.index].0;
        let child = self.root.after(m);
        // Noisy levels compare all moves, so every score has to be exact.
        let alpha = if noise > 0 { -INF } else { self.partial.map_or(-INF, |p| p.1) };
        self.path.push(self.root.hash);
        let mut score = if alpha > -INF {
            -self.search(&child, self.depth - 1, 1, -alpha - 1, -alpha, true, stop)
        } else {
            INF
        };
        if score > alpha && !self.aborted {
            score = -self.search(&child, self.depth - 1, 1, -INF, -alpha, true, stop);
        }
        self.path.pop();
        if self.aborted {
            return true;
        }
        if noise > 0 && score.abs() < MATE - 100 {
            self.seed = mix(self.seed);
            score += (self.seed % noise as u64) as i32;
        }
        self.moves[self.index].1 = score;
        if self.partial.is_none_or(|p| score > p.1) {
            self.partial = Some((m, score));
        }
        self.index += 1;
        if self.index == self.moves.len() {
            self.best = self.partial.take();
            self.moves.sort_by_key(|&(m, s)| (Some(m) != self.best.map(|b| b.0), -s));
            self.index = 0;
            self.depth += 1;
            // One legal move, or a forced mate found: nothing more to learn.
            return self.moves.len() == 1 || self.best.is_some_and(|b| b.1.abs() > MATE - 100);
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn search(
        &mut self, b: &Board, depth: i32, ply: usize, mut alpha: i32, beta: i32, null_ok: bool,
        stop: Stop,
    ) -> i32 {
        if b.halfmove >= 100 || b.insufficient_material() || self.repeated(b) {
            return 0;
        }
        let check = b.in_check(b.turn);
        let depth = depth + check as i32;
        if depth <= 0 || ply >= 60 {
            return self.quiesce(b, alpha, beta, stop);
        }
        if self.tally(stop) {
            return 0;
        }

        let slot = b.hash as usize & ((1 << TT_BITS) - 1);
        let mut hinted = None;
        if let Some(e) = self.tt[slot].filter(|e| e.key == b.hash) {
            hinted = e.best;
            let s = e.score as i32;
            // Mate scores depend on the distance from the root, so don't reuse them.
            if e.depth as i32 >= depth
                && s.abs() < MATE - 100
                && (e.bound == 0 || (e.bound == 1 && s >= beta) || (e.bound == 2 && s <= alpha))
            {
                return s;
            }
        }

        // Null move: if passing still beats beta, a real move will too. Skipped
        // without pieces, where being forced to move can be a disadvantage.
        let has_pieces = b
            .pieces()
            .any(|(_, p)| p.color == b.turn && !matches!(p.kind, Kind::Pawn | Kind::King));
        if null_ok && !check && depth >= 3 && has_pieces && beta < MATE - 100 {
            self.path.push(b.hash);
            let s = -self.search(&b.pass(), depth - 3, ply + 1, -beta, -beta + 1, false, stop);
            self.path.pop();
            if self.aborted {
                return 0;
            }
            if s >= beta {
                return beta;
            }
        }

        let mut moves = Vec::with_capacity(48);
        b.pseudo(false, &mut moves);
        let mut scored: Vec<(i32, Move)> =
            moves.into_iter().map(|m| (self.order(b, m, hinted, ply), m)).collect();
        scored.sort_unstable_by_key(|x| -x.0);

        let (mut best, mut best_move, mut legal) = (-INF, None, 0);
        let start_alpha = alpha;
        self.path.push(b.hash);
        for (_, m) in scored {
            let child = b.after(m);
            if child.in_check(b.turn) {
                continue;
            }
            legal += 1;
            let quiet = b.capture_square(m).is_none() && m.promo.is_none();
            let mut score;
            if legal == 1 {
                score = -self.search(&child, depth - 1, ply + 1, -beta, -alpha, true, stop);
            } else {
                // Late quiet moves get a shallower look first.
                let cut = (quiet && legal > 4 && depth >= 3 && !check) as i32;
                score =
                    -self.search(&child, depth - 1 - cut, ply + 1, -alpha - 1, -alpha, true, stop);
                if score > alpha && (cut > 0 || score < beta) {
                    score = -self.search(&child, depth - 1, ply + 1, -beta, -alpha, true, stop);
                }
            }
            if self.aborted {
                self.path.pop();
                return 0;
            }
            if score > best {
                best = score;
                best_move = Some(m);
            }
            alpha = alpha.max(score);
            if alpha >= beta {
                if quiet {
                    let k = &mut self.killers[ply];
                    if k[0] != Some(m) {
                        *k = [Some(m), k[0]];
                    }
                    self.history[history_index(b.turn, m)] += depth * depth;
                }
                break;
            }
        }
        self.path.pop();
        if legal == 0 {
            return if check { -MATE + ply as i32 } else { 0 };
        }
        let bound = if best >= beta { 1 } else if best <= start_alpha { 2 } else { 0 };
        self.tt[slot] = Some(Entry {
            key: b.hash,
            best: best_move,
            score: best as i16,
            depth: depth as i8,
            bound,
        });
        best
    }

    /// Follows captures until the position is calm, so exchanges are scored fully.
    fn quiesce(&mut self, b: &Board, mut alpha: i32, beta: i32, stop: Stop) -> i32 {
        if self.tally(stop) {
            return 0;
        }
        let stand = evaluate(b);
        if stand >= beta {
            return stand;
        }
        alpha = alpha.max(stand);
        let mut best = stand;
        let mut moves = Vec::with_capacity(16);
        b.pseudo(true, &mut moves);
        moves.sort_unstable_by_key(|&m| -capture_gain(b, m));
        for m in moves {
            let child = b.after(m);
            if child.in_check(b.turn) {
                continue;
            }
            let score = -self.quiesce(&child, -beta, -alpha, stop);
            if self.aborted {
                return 0;
            }
            best = best.max(score);
            alpha = alpha.max(score);
            if alpha >= beta {
                break;
            }
        }
        best
    }

    fn tally(&mut self, stop: Stop) -> bool {
        self.nodes += 1;
        if self.nodes % 1024 == 0 && stop() {
            self.aborted = true;
        }
        self.aborted
    }

    fn repeated(&self, b: &Board) -> bool {
        self.path.iter().rev().take(b.halfmove as usize).any(|&h| h == b.hash)
    }

    fn order(&self, b: &Board, m: Move, hinted: Option<Move>, ply: usize) -> i32 {
        if Some(m) == hinted {
            return 2_000_000;
        }
        let gain = capture_gain(b, m);
        if gain > 0 {
            return 1_000_000 + gain;
        }
        if self.killers[ply].contains(&Some(m)) {
            return 900_000;
        }
        self.history[history_index(b.turn, m)].min(800_000)
    }
}

fn history_index(c: Color, m: Move) -> usize {
    c.idx() * 4096 + m.from as usize * 64 + m.to as usize
}

fn value(k: Kind) -> i32 {
    [100, 320, 335, 500, 950, 0][k as usize - 1]
}

fn capture_gain(b: &Board, m: Move) -> i32 {
    let victim = b.capture_square(m).and_then(|s| b.at(s)).map_or(0, |p| value(p.kind) * 16);
    let attacker = b.at(m.from).map_or(0, |p| p.kind as i32);
    let promo = m.promo.map_or(0, |k| value(k) * 16);
    if victim + promo == 0 { 0 } else { victim + promo - attacker }
}

/// Static score in centipawns for the side to move.
pub fn evaluate(b: &Board) -> i32 {
    let (mut mid, mut end, mut phase) = (0, 0, 0);
    let mut pawns = [[0u8; 8]; 2];
    let mut bishops = [0; 2];
    for (s, p) in b.pieces() {
        if p.kind == Kind::Pawn {
            pawns[p.color.idx()][file(s) as usize] |= 1 << rank(s);
        }
    }
    for (s, p) in b.pieces() {
        let c = p.color.idx();
        let sign = if p.color == Color::White { 1 } else { -1 };
        let (mut m, mut e) = placement(p.kind, s, p.color);
        m += value(p.kind);
        e += value(p.kind);
        phase += [0, 1, 1, 2, 4, 0][p.kind as usize - 1];
        let f = file(s) as usize;
        let r = if p.color == Color::White { rank(s) } else { 7 - rank(s) };
        let neighbours = f.saturating_sub(1)..=(f + 1).min(7);
        match p.kind {
            Kind::Pawn => {
                if pawns[c][f].count_ones() > 1 {
                    m -= 8;
                    e -= 14;
                }
                if !neighbours.clone().any(|x| x != f && pawns[c][x] != 0) {
                    m -= 12;
                    e -= 10;
                }
                let ahead: u8 = if sign > 0 {
                    (0xFFu16 << (rank(s) + 1)) as u8
                } else {
                    ((1u16 << rank(s)) - 1) as u8
                };
                if neighbours.clone().all(|x| pawns[1 - c][x] & ahead == 0) {
                    m += r * r * 2;
                    e += r * r * 5;
                }
            }
            Kind::Bishop => bishops[c] += 1,
            Kind::Rook => {
                if pawns[c][f] == 0 {
                    let open = if pawns[1 - c][f] == 0 { 25 } else { 12 };
                    m += open;
                    e += open / 2;
                }
            }
            Kind::King => {
                m -= 14 * neighbours.filter(|&x| pawns[c][x] == 0).count() as i32;
            }
            _ => {}
        }
        mid += sign * m;
        end += sign * e;
    }
    let pair = 30 * ((bishops[0] > 1) as i32 - (bishops[1] > 1) as i32);
    let phase = phase.min(24);
    let score = (mid * phase + end * (24 - phase)) / 24 + pair;
    10 + if b.turn == Color::White { score } else { -score }
}

/// Positional bonus (middlegame, endgame) from simple centre/advance formulas.
fn placement(k: Kind, s: Sq, c: Color) -> (i32, i32) {
    let f = file(s);
    let r = if c == Color::White { rank(s) } else { 7 - rank(s) };
    // 0 on the rim up to 3 in the centre, per axis.
    let (cf, cr) = (f.min(7 - f), r.min(7 - r));
    let centre = cf + cr;
    match k {
        Kind::Pawn => (r * 3 + if cf == 3 { r.min(4) * 9 } else { 0 }, r * 8),
        Kind::Knight => (centre * 10 - 32, centre * 8 - 26),
        Kind::Bishop => (centre * 5 - 12 - if r == 0 { 10 } else { 0 }, centre * 4 - 10),
        Kind::Rook => (cf * 3 + if r == 6 { 22 } else { 0 }, if r == 6 { 16 } else { 0 }),
        Kind::Queen => (centre * 2 - 4, centre * 6 - 16),
        Kind::King => {
            let corner = if r == 0 && !(3..=5).contains(&f) { 30 } else { 0 };
            (corner - r * 22, centre * 12 - 34)
        }
    }
}
