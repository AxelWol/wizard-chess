//! Chess rules, computer opponent, clocks and tournament brackets.
//! Pure logic with no dependencies, so it runs the same natively and in WASM.

pub mod ai;
pub mod clock;
pub mod game;
pub mod tournament;

pub use game::{Game, Outcome};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Color {
    White,
    Black,
}

impl Color {
    pub fn other(self) -> Self {
        match self {
            Color::White => Color::Black,
            Color::Black => Color::White,
        }
    }
    pub fn idx(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Kind {
    Pawn = 1,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
}

impl Kind {
    pub const ALL: [Kind; 6] =
        [Kind::Pawn, Kind::Knight, Kind::Bishop, Kind::Rook, Kind::Queen, Kind::King];

    pub fn letter(self) -> char {
        ['P', 'N', 'B', 'R', 'Q', 'K'][self as usize - 1]
    }
    /// Conventional point value, used for the "material" display.
    pub fn points(self) -> i32 {
        [1, 3, 3, 5, 9, 0][self as usize - 1]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Piece {
    pub color: Color,
    pub kind: Kind,
}

/// 0 = a1, 7 = h1, 63 = h8.
pub type Sq = u8;
pub fn file(s: Sq) -> i32 {
    (s & 7) as i32
}
pub fn rank(s: Sq) -> i32 {
    (s >> 3) as i32
}
pub fn sq(f: i32, r: i32) -> Option<Sq> {
    ((0..8).contains(&f) && (0..8).contains(&r)).then_some((r * 8 + f) as Sq)
}
pub fn sq_name(s: Sq) -> String {
    format!("{}{}", (b'a' + (s & 7)) as char, (s >> 3) + 1)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Move {
    pub from: Sq,
    pub to: Sq,
    pub promo: Option<Kind>,
}

impl Move {
    pub fn uci(self) -> String {
        let p = self.promo.map(|k| k.letter().to_ascii_lowercase().to_string()).unwrap_or_default();
        format!("{}{}{}", sq_name(self.from), sq_name(self.to), p)
    }
}

const NO_EP: u8 = 64;
const ROOK_DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const BISHOP_DIRS: [(i32, i32); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];
const KNIGHT_JUMPS: [(i32, i32); 8] =
    [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)];
const PROMOS: [Kind; 4] = [Kind::Queen, Kind::Knight, Kind::Rook, Kind::Bishop];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Board {
    squares: [Option<Piece>; 64],
    pub turn: Color,
    /// Bits: 1 white short, 2 white long, 4 black short, 8 black long.
    castling: u8,
    ep: u8,
    pub halfmove: u16,
    pub fullmove: u16,
    kings: [Sq; 2],
    pub hash: u64,
}

/// SplitMix64: gives a fixed pseudo-random number per key, so no table is needed.
pub(crate) const fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}
const fn build_keys() -> [u64; 1024] {
    let mut t = [0; 1024];
    let mut i = 0;
    while i < 1024 {
        t[i] = mix(i as u64 + 1);
        i += 1;
    }
    t
}
static KEYS: [u64; 1024] = build_keys();
fn piece_key(p: Piece, s: Sq) -> u64 {
    KEYS[(p.color.idx() * 6 + p.kind as usize - 1) * 64 + s as usize]
}
const TURN_KEY: usize = 800;
const CASTLE_KEY: usize = 810;
const EP_KEY: usize = 830;

impl Default for Board {
    fn default() -> Self {
        Self::start()
    }
}

impl Board {
    pub fn start() -> Self {
        Self::from_fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1").unwrap()
    }

    pub fn from_fen(fen: &str) -> Option<Self> {
        let mut parts = fen.split_whitespace();
        let mut squares = [None; 64];
        let (mut f, mut r) = (0, 7);
        for c in parts.next()?.chars() {
            match c {
                '/' => {
                    f = 0;
                    r -= 1;
                }
                '1'..='8' => f += c as i32 - '0' as i32,
                _ => {
                    let kind = Kind::ALL.into_iter().find(|k| k.letter() == c.to_ascii_uppercase())?;
                    let color = if c.is_uppercase() { Color::White } else { Color::Black };
                    squares[sq(f, r)? as usize] = Some(Piece { color, kind });
                    f += 1;
                }
            }
        }
        let turn = if parts.next()? == "w" { Color::White } else { Color::Black };
        let mut castling = 0;
        for c in parts.next().unwrap_or("-").chars() {
            castling |= match c {
                'K' => 1,
                'Q' => 2,
                'k' => 4,
                'q' => 8,
                _ => 0,
            };
        }
        let ep = match parts.next().unwrap_or("-").as_bytes() {
            [f @ b'a'..=b'h', r @ b'1'..=b'8'] => (r - b'1') * 8 + (f - b'a'),
            _ => NO_EP,
        };
        let halfmove = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let fullmove = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1);
        let find = |color| {
            squares.iter().position(|&p| p == Some(Piece { color, kind: Kind::King })).map(|s| s as Sq)
        };
        let kings = [find(Color::White)?, find(Color::Black)?];
        let mut b =
            Board { squares, turn, castling, ep, halfmove, fullmove, kings, hash: 0 };
        b.hash = b.full_hash();
        Some(b)
    }

    fn full_hash(&self) -> u64 {
        let mut h = KEYS[CASTLE_KEY + self.castling as usize];
        for (s, p) in self.pieces() {
            h ^= piece_key(p, s);
        }
        if self.turn == Color::Black {
            h ^= KEYS[TURN_KEY];
        }
        if self.ep != NO_EP {
            h ^= KEYS[EP_KEY + self.ep as usize];
        }
        h
    }

    pub fn at(&self, s: Sq) -> Option<Piece> {
        self.squares[s as usize]
    }
    pub fn pieces(&self) -> impl Iterator<Item = (Sq, Piece)> + '_ {
        self.squares.iter().enumerate().filter_map(|(i, p)| p.map(|p| (i as Sq, p)))
    }
    pub fn king(&self, c: Color) -> Sq {
        self.kings[c.idx()]
    }
    pub fn in_check(&self, c: Color) -> bool {
        self.attacked(self.king(c), c.other())
    }

    /// Is `s` attacked by any piece of colour `by`?
    pub fn attacked(&self, s: Sq, by: Color) -> bool {
        self.attackers(s, by, true) > 0
    }

    /// Counts attackers of `s`; stops at the first when `any` is set.
    pub fn attackers(&self, s: Sq, by: Color, any: bool) -> u32 {
        let (f, r) = (file(s), rank(s));
        let mut n = 0;
        let is = |t: Option<Sq>, k: Kind| {
            t.is_some_and(|t| self.at(t) == Some(Piece { color: by, kind: k }))
        };
        let back = if by == Color::White { -1 } else { 1 };
        for df in [-1, 1] {
            n += is(sq(f + df, r + back), Kind::Pawn) as u32;
        }
        for (df, dr) in KNIGHT_JUMPS {
            n += is(sq(f + df, r + dr), Kind::Knight) as u32;
        }
        for (df, dr) in ROOK_DIRS.into_iter().chain(BISHOP_DIRS) {
            n += is(sq(f + df, r + dr), Kind::King) as u32;
        }
        if any && n > 0 {
            return n;
        }
        for (dirs, k) in [(ROOK_DIRS, Kind::Rook), (BISHOP_DIRS, Kind::Bishop)] {
            for (df, dr) in dirs {
                let (mut x, mut y) = (f + df, r + dr);
                while let Some(t) = sq(x, y) {
                    if let Some(p) = self.at(t) {
                        if p.color == by && (p.kind == k || p.kind == Kind::Queen) {
                            n += 1;
                            if any {
                                return n;
                            }
                        }
                        break;
                    }
                    x += df;
                    y += dr;
                }
            }
        }
        n
    }

    /// Moves that obey piece movement but may leave the king attacked.
    pub(crate) fn pseudo(&self, captures_only: bool, out: &mut Vec<Move>) {
        let us = self.turn;
        for (from, p) in self.pieces() {
            if p.color != us {
                continue;
            }
            let (f, r) = (file(from), rank(from));
            let mut step = |df: i32, dr: i32, slide: bool| {
                let (mut x, mut y) = (f + df, r + dr);
                while let Some(to) = sq(x, y) {
                    match self.at(to) {
                        Some(q) => {
                            if q.color != us {
                                out.push(Move { from, to, promo: None });
                            }
                            break;
                        }
                        None if !captures_only => out.push(Move { from, to, promo: None }),
                        None => {}
                    }
                    if !slide {
                        break;
                    }
                    x += df;
                    y += dr;
                }
            };
            match p.kind {
                Kind::Knight => KNIGHT_JUMPS.iter().for_each(|&(a, b)| step(a, b, false)),
                Kind::Bishop => BISHOP_DIRS.iter().for_each(|&(a, b)| step(a, b, true)),
                Kind::Rook => ROOK_DIRS.iter().for_each(|&(a, b)| step(a, b, true)),
                Kind::Queen => {
                    ROOK_DIRS.iter().chain(&BISHOP_DIRS).for_each(|&(a, b)| step(a, b, true))
                }
                Kind::King => {
                    ROOK_DIRS.iter().chain(&BISHOP_DIRS).for_each(|&(a, b)| step(a, b, false));
                    if !captures_only {
                        self.castles(from, out);
                    }
                }
                Kind::Pawn => self.pawn_moves(from, captures_only, out),
            }
        }
    }

    fn pawn_moves(&self, from: Sq, captures_only: bool, out: &mut Vec<Move>) {
        let (f, r) = (file(from), rank(from));
        let (dir, home, last) = if self.turn == Color::White { (1, 1, 7) } else { (-1, 6, 0) };
        let mut push = |to: Sq| {
            if rank(to) == last {
                out.extend(PROMOS.map(|k| Move { from, to, promo: Some(k) }));
            } else {
                out.push(Move { from, to, promo: None });
            }
        };
        if let Some(one) = sq(f, r + dir).filter(|&t| self.at(t).is_none()) {
            if !captures_only || rank(one) == last {
                push(one);
            }
            if r == home && !captures_only {
                if let Some(two) = sq(f, r + 2 * dir).filter(|&t| self.at(t).is_none()) {
                    push(two);
                }
            }
        }
        for df in [-1, 1] {
            if let Some(to) = sq(f + df, r + dir) {
                if to == self.ep || self.at(to).is_some_and(|q| q.color != self.turn) {
                    push(to);
                }
            }
        }
    }

    fn castles(&self, from: Sq, out: &mut Vec<Move>) {
        let (short, long, home) =
            if self.turn == Color::White { (1, 2, 4) } else { (4, 8, 60) };
        if from != home || self.castling & (short | long) == 0 {
            return;
        }
        let foe = self.turn.other();
        let empty = |s: Sq| self.at(s).is_none();
        let safe = |s: Sq| !self.attacked(s, foe);
        if !safe(home) {
            return;
        }
        if self.castling & short != 0
            && empty(home + 1) && empty(home + 2)
            && safe(home + 1) && safe(home + 2)
        {
            out.push(Move { from, to: home + 2, promo: None });
        }
        if self.castling & long != 0
            && empty(home - 1) && empty(home - 2) && empty(home - 3)
            && safe(home - 1) && safe(home - 2)
        {
            out.push(Move { from, to: home - 2, promo: None });
        }
    }

    pub fn legal_moves(&self) -> Vec<Move> {
        let mut v = Vec::with_capacity(48);
        self.pseudo(false, &mut v);
        v.retain(|&m| !self.after(m).in_check(self.turn));
        v
    }

    /// Square of the piece this move captures (differs from `to` for en passant).
    pub fn capture_square(&self, m: Move) -> Option<Sq> {
        if self.at(m.to).is_some() {
            return Some(m.to);
        }
        let pawn = self.at(m.from).is_some_and(|p| p.kind == Kind::Pawn);
        (pawn && file(m.from) != file(m.to)).then(|| (m.from & !7) | (m.to & 7))
    }

    /// If the move castles, the rook's (from, to).
    pub fn castle_rook(&self, m: Move) -> Option<(Sq, Sq)> {
        if self.at(m.from)?.kind != Kind::King {
            return None;
        }
        match file(m.to) - file(m.from) {
            2 => Some((m.from + 3, m.from + 1)),
            -2 => Some((m.from - 4, m.from - 1)),
            _ => None,
        }
    }

    fn put(&mut self, s: Sq, p: Option<Piece>) {
        if let Some(old) = self.squares[s as usize] {
            self.hash ^= piece_key(old, s);
        }
        if let Some(new) = p {
            self.hash ^= piece_key(new, s);
        }
        self.squares[s as usize] = p;
    }

    /// The position after a (pseudo-legal) move.
    pub fn after(&self, m: Move) -> Board {
        let mut b = *self;
        let Some(p) = self.at(m.from) else { return b };
        let us = self.turn;
        b.halfmove += 1;
        if p.kind == Kind::Pawn {
            b.halfmove = 0;
        }
        if let Some(c) = self.capture_square(m) {
            b.put(c, None);
            b.halfmove = 0;
        }
        if let Some((rf, rt)) = self.castle_rook(m) {
            let rook = b.at(rf);
            b.put(rf, None);
            b.put(rt, rook);
        }
        b.put(m.from, None);
        b.put(m.to, Some(Piece { color: us, kind: m.promo.unwrap_or(p.kind) }));
        if p.kind == Kind::King {
            b.kings[us.idx()] = m.to;
        }

        b.hash ^= KEYS[CASTLE_KEY + b.castling as usize];
        for s in [m.from, m.to] {
            b.castling &= !match s {
                0 => 2,
                4 => 3,
                7 => 1,
                56 => 8,
                60 => 12,
                63 => 4,
                _ => 0,
            };
        }
        b.hash ^= KEYS[CASTLE_KEY + b.castling as usize];

        if b.ep != NO_EP {
            b.hash ^= KEYS[EP_KEY + b.ep as usize];
            b.ep = NO_EP;
        }
        // Only record en passant when an enemy pawn stands ready to use it, so
        // that otherwise identical positions count as repetitions.
        if p.kind == Kind::Pawn && (rank(m.to) - rank(m.from)).abs() == 2 {
            let foe = Some(Piece { color: us.other(), kind: Kind::Pawn });
            if [-1, 1].iter().any(|d| {
                sq(file(m.to) + d, rank(m.to)).is_some_and(|t| b.at(t) == foe)
            }) {
                b.ep = (m.from + m.to) / 2;
                b.hash ^= KEYS[EP_KEY + b.ep as usize];
            }
        }
        if us == Color::Black {
            b.fullmove += 1;
        }
        b.turn = us.other();
        b.hash ^= KEYS[TURN_KEY];
        b
    }

    /// Passes the turn (null-move pruning in the search).
    pub(crate) fn pass(&self) -> Board {
        let mut b = *self;
        if b.ep != NO_EP {
            b.hash ^= KEYS[EP_KEY + b.ep as usize];
            b.ep = NO_EP;
        }
        b.turn = b.turn.other();
        b.hash ^= KEYS[TURN_KEY];
        b
    }

    /// Neither side can possibly give mate.
    pub fn insufficient_material(&self) -> bool {
        let mut knights = 0;
        let mut bishops = [0, 0];
        for (s, p) in self.pieces() {
            match p.kind {
                Kind::King => {}
                Kind::Knight => knights += 1,
                Kind::Bishop => bishops[((file(s) + rank(s)) & 1) as usize] += 1,
                _ => return false,
            }
        }
        let b = bishops[0] + bishops[1];
        knights + b <= 1 || (knights == 0 && (bishops[0] == 0 || bishops[1] == 0))
    }

    /// Could `c` ever deliver mate? Decides whether a flag fall loses or draws.
    pub fn can_mate(&self, c: Color) -> bool {
        let (mut minors, mut major) = (0, false);
        for (_, p) in self.pieces().filter(|(_, p)| p.color == c) {
            match p.kind {
                Kind::King => {}
                Kind::Knight | Kind::Bishop => minors += 1,
                _ => major = true,
            }
        }
        major || minors > 1
    }

    /// Pieces of `c` that are attacked and either undefended or worth more than
    /// some attacker. The camera and board markers point these out.
    pub fn hanging(&self, c: Color) -> Vec<Sq> {
        let foe = c.other();
        self.pieces()
            .filter(|&(s, p)| {
                p.color == c
                    && p.kind != Kind::King
                    && self.attacked(s, foe)
                    && (!self.attacked(s, c) || self.cheapest_attacker(s, foe) < p.kind.points())
            })
            .map(|(s, _)| s)
            .collect()
    }

    fn cheapest_attacker(&self, s: Sq, by: Color) -> i32 {
        let mut b = *self;
        b.turn = by;
        let mut v = Vec::new();
        b.pseudo(true, &mut v);
        v.iter()
            .filter(|m| m.to == s)
            .filter_map(|m| b.at(m.from))
            .map(|p| if p.kind == Kind::King { 100 } else { p.kind.points() })
            .min()
            .unwrap_or(100)
    }

    /// Standard algebraic notation for a legal move.
    pub fn san(&self, m: Move) -> String {
        let Some(p) = self.at(m.from) else { return m.uci() };
        let mut s = String::new();
        if self.castle_rook(m).is_some() {
            s.push_str(if file(m.to) == 6 { "O-O" } else { "O-O-O" });
        } else {
            let capture = self.capture_square(m).is_some();
            if p.kind == Kind::Pawn {
                if capture {
                    s.push((b'a' + (m.from & 7)) as char);
                }
            } else {
                s.push(p.kind.letter());
                let rivals: Vec<Sq> = self
                    .legal_moves()
                    .iter()
                    .filter(|o| o.to == m.to && o.from != m.from && self.at(o.from) == Some(p))
                    .map(|o| o.from)
                    .collect();
                if !rivals.is_empty() {
                    let name = sq_name(m.from);
                    if rivals.iter().all(|&o| file(o) != file(m.from)) {
                        s.push_str(&name[..1]);
                    } else if rivals.iter().all(|&o| rank(o) != rank(m.from)) {
                        s.push_str(&name[1..]);
                    } else {
                        s.push_str(&name);
                    }
                }
            }
            if capture {
                s.push('x');
            }
            s.push_str(&sq_name(m.to));
            if let Some(k) = m.promo {
                s.push('=');
                s.push(k.letter());
            }
        }
        let next = self.after(m);
        if next.in_check(next.turn) {
            s.push(if next.legal_moves().is_empty() { '#' } else { '+' });
        }
        s
    }
}

pub fn perft(b: &Board, depth: u32) -> u64 {
    let moves = b.legal_moves();
    if depth <= 1 {
        return if depth == 0 { 1 } else { moves.len() as u64 };
    }
    moves.iter().map(|&m| perft(&b.after(m), depth - 1)).sum()
}
