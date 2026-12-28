//! A full game: position history, move log and result.

use crate::{Board, Color, Kind, Move, Sq};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Checkmate(Color),
    Resigned(Color),
    /// Won on time.
    Flag(Color),
    Stalemate,
    Repetition,
    FiftyMoves,
    Insufficient,
}

impl Outcome {
    pub fn winner(self) -> Option<Color> {
        match self {
            Outcome::Checkmate(c) | Outcome::Resigned(c) | Outcome::Flag(c) => Some(c),
            _ => None,
        }
    }
    pub fn reason(self) -> &'static str {
        match self {
            Outcome::Checkmate(_) => "by checkmate",
            Outcome::Resigned(_) => "by resignation",
            Outcome::Flag(_) => "on time",
            Outcome::Stalemate => "Stalemate",
            Outcome::Repetition => "Threefold repetition",
            Outcome::FiftyMoves => "Fifty quiet moves",
            Outcome::Insufficient => "Too few pieces to mate",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Game {
    boards: Vec<Board>,
    pub moves: Vec<Move>,
    pub log: Vec<String>,
    pub outcome: Option<Outcome>,
}

impl Default for Game {
    fn default() -> Self {
        Self::from_board(Board::start())
    }
}

impl Game {
    pub fn from_board(b: Board) -> Self {
        let mut g = Game { boards: vec![b], moves: vec![], log: vec![], outcome: None };
        g.outcome = g.judge();
        g
    }
    pub fn board(&self) -> &Board {
        self.boards.last().unwrap()
    }
    /// Hashes of all positions so far, for repetition detection in the search.
    pub fn hashes(&self) -> Vec<u64> {
        self.boards.iter().map(|b| b.hash).collect()
    }
    pub fn moves_from(&self, s: Sq) -> Vec<Move> {
        self.board().legal_moves().into_iter().filter(|m| m.from == s).collect()
    }

    /// Plays a move if it is legal.
    pub fn play(&mut self, m: Move) -> bool {
        if self.outcome.is_some() || !self.board().legal_moves().contains(&m) {
            return false;
        }
        self.log.push(self.board().san(m));
        let next = self.board().after(m);
        self.boards.push(next);
        self.moves.push(m);
        self.outcome = self.judge();
        true
    }

    pub fn undo(&mut self) -> bool {
        if self.moves.pop().is_none() {
            return false;
        }
        self.boards.pop();
        self.log.pop();
        self.outcome = None;
        true
    }

    pub fn resign(&mut self, loser: Color) {
        self.outcome.get_or_insert(Outcome::Resigned(loser.other()));
    }

    pub fn flag(&mut self, loser: Color) {
        let o = if self.board().can_mate(loser.other()) {
            Outcome::Flag(loser.other())
        } else {
            Outcome::Insufficient
        };
        self.outcome.get_or_insert(o);
    }

    /// Pieces each side has lost, sorted by value: `[white's, black's]`.
    pub fn fallen(&self) -> [Vec<Kind>; 2] {
        let mut out = [vec![], vec![]];
        for (i, m) in self.moves.iter().enumerate() {
            let b = &self.boards[i];
            if let Some(p) = b.capture_square(*m).and_then(|s| b.at(s)) {
                out[p.color.idx()].push(p.kind);
            }
        }
        out.iter_mut().for_each(|v| v.sort());
        out
    }

    fn judge(&self) -> Option<Outcome> {
        let b = self.board();
        if b.legal_moves().is_empty() {
            return Some(if b.in_check(b.turn) {
                Outcome::Checkmate(b.turn.other())
            } else {
                Outcome::Stalemate
            });
        }
        if b.insufficient_material() {
            return Some(Outcome::Insufficient);
        }
        if b.halfmove >= 100 {
            return Some(Outcome::FiftyMoves);
        }
        let seen = self.boards.iter().filter(|x| x.hash == b.hash).count();
        (seen >= 3).then_some(Outcome::Repetition)
    }
}
