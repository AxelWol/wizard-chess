//! The tutorial: small positions that each teach one idea with one move.

use bevy::prelude::*;
use chess_core::Move;

pub struct Lesson {
    pub title: &'static str,
    pub text: &'static str,
    pub fen: &'static str,
    /// Accepted moves as from-to squares. Empty means any legal move will do.
    pub answers: &'static [&'static str],
    /// Shown after a legal move that misses the point.
    pub nudge: &'static str,
}

impl Lesson {
    pub fn accepts(&self, m: Move) -> bool {
        self.answers.is_empty() || self.answers.iter().any(|a| m.uci().starts_with(a))
    }
}

/// Where the player is in the tutorial.
#[derive(Resource, Default)]
pub struct Course {
    pub at: usize,
    pub missed: bool,
}
impl Course {
    pub fn lesson(&self) -> &'static Lesson {
        &LESSONS[self.at.min(LESSONS.len() - 1)]
    }
}

pub const LESSONS: &[Lesson] = &[
    Lesson {
        title: "The pawn marches",
        text: "Pawns walk straight ahead, one square at a time. From its starting square a pawn \
               may take two. Choose your pawn, then a glowing square.",
        fen: "4k3/8/8/8/8/8/4P3/6K1 w - - 0 1",
        answers: &["e2e3", "e2e4"],
        nudge: "Leave the king where he is for now and move the pawn.",
    },
    Lesson {
        title: "The pawn strikes",
        text: "Pawns fight differently from how they walk: they capture one square diagonally \
               forward. Take the black pawn.",
        fen: "4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1",
        answers: &["e4d5"],
        nudge: "Look diagonally: the square ringed in red is a capture.",
    },
    Lesson {
        title: "The rook",
        text: "Rooks charge any distance in a straight line, along a row or a column, until \
               something blocks them. Take the pawn.",
        fen: "4k3/8/8/p7/8/8/8/R3K3 w - - 0 1",
        answers: &["a1a5"],
        nudge: "The pawn stands on the rook's own column.",
    },
    Lesson {
        title: "The bishop",
        text: "Bishops glide any distance along the diagonals, so each one stays on a single \
               colour for the whole game. Take the pawn.",
        fen: "4k3/8/7p/8/8/8/8/2B1K3 w - - 0 1",
        answers: &["c1h6"],
        nudge: "Follow the long diagonal to the right.",
    },
    Lesson {
        title: "The queen",
        text: "The queen moves like a rook and a bishop combined, which makes her your strongest \
               piece. Take the pawn.",
        fen: "4k3/8/8/7p/8/8/8/3QK3 w - - 0 1",
        answers: &["d1h5"],
        nudge: "She can reach the pawn along a diagonal.",
    },
    Lesson {
        title: "The knight",
        text: "Knights leap in an L: two squares one way and one to the side. They alone jump over \
               other pieces. Take the pawn with your knight.",
        fen: "4k3/8/8/8/8/5p2/4P1P1/4K1N1 w - - 0 1",
        answers: &["g1f3"],
        nudge: "A good capture, but this time let the knight do it.",
    },
    Lesson {
        title: "The king",
        text: "The king steps one square in any direction, but never onto a square an enemy \
               attacks. The queen beside him has no defender. Take her!",
        fen: "4k3/8/8/8/8/8/3q4/4K3 w - - 0 1",
        answers: &["e1d2"],
        nudge: "The king can capture the queen himself.",
    },
    Lesson {
        title: "Check",
        text: "The black rook attacks your king: that is check, and you must answer it. Step \
               aside, block the line, or capture the attacker. Any legal move here will do.",
        fen: "4r1k1/8/8/8/8/8/3P1PB1/3QK3 w - - 0 1",
        answers: &[],
        nudge: "",
    },
    Lesson {
        title: "Checkmate",
        text: "If a king is in check and nothing can save him, it is checkmate and the game is won. \
               Black's king is walled in by his own pawns. Finish it with the rook.",
        fen: "6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 1",
        answers: &["a1a8"],
        nudge: "Bring the rook all the way to the far row.",
    },
    Lesson {
        title: "Castling",
        text: "Once per game the king may move two squares toward a rook, which then jumps to his \
               other side. Neither may have moved, the squares between must be empty, and the king \
               may not start in, cross or enter check. Move your king two squares right.",
        fen: "4k3/8/8/8/8/8/5PPP/4K2R w K - 0 1",
        answers: &["e1g1"],
        nudge: "Move the king two squares toward the rook.",
    },
    Lesson {
        title: "En passant",
        text: "Black's pawn has just advanced two squares to land beside yours. For this one turn \
               you may capture it as if it had moved only one.",
        fen: "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1",
        answers: &["e5d6"],
        nudge: "Capture diagonally, onto the empty square behind the black pawn.",
    },
    Lesson {
        title: "Promotion",
        text: "A pawn that reaches the far row becomes a queen, rook, bishop or knight. Take the \
               last step and choose.",
        fen: "8/P6k/8/8/8/8/8/4K3 w - - 0 1",
        answers: &["a7a8"],
        nudge: "March the pawn onto the last row.",
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use chess_core::{Board, Game, Outcome};

    #[test]
    fn every_lesson_can_be_solved() {
        for l in LESSONS {
            let b = Board::from_fen(l.fen).unwrap();
            let legal = b.legal_moves();
            assert!(legal.iter().any(|&m| l.accepts(m)), "{}", l.title);
            for a in l.answers {
                assert!(legal.iter().any(|m| m.uci().starts_with(a)), "{}: {a}", l.title);
            }
        }
    }

    #[test]
    fn lessons_show_what_they_claim() {
        let solve = |title: &str| {
            let l = LESSONS.iter().find(|l| l.title == title).unwrap();
            let mut g = Game::from_board(Board::from_fen(l.fen).unwrap());
            let before = *g.board();
            let m = before.legal_moves().into_iter().find(|&m| l.accepts(m)).unwrap();
            assert!(g.play(m));
            (before, m, g)
        };
        assert!(matches!(solve("Checkmate").2.outcome, Some(Outcome::Checkmate(_))));
        let (b, m, _) = solve("Castling");
        assert!(b.castle_rook(m).is_some());
        let (b, m, _) = solve("En passant");
        assert!(b.capture_square(m).is_some_and(|s| s != m.to));
        assert!(solve("Promotion").1.promo.is_some());
        let (b, ..) = solve("Check");
        assert!(b.in_check(b.turn));
    }
}
