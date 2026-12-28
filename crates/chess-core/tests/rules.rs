use chess_core::ai::{Level, Searcher};
use chess_core::clock::{CONTROLS, Clock};
use chess_core::tournament::{Seat, Tournament};
use chess_core::*;

fn mv(b: &Board, uci: &str) -> Move {
    b.legal_moves().into_iter().find(|m| m.uci() == uci).unwrap_or_else(|| panic!("{uci} illegal"))
}
fn play(g: &mut Game, moves: &str) {
    for u in moves.split_whitespace() {
        let m = mv(g.board(), u);
        assert!(g.play(m));
    }
}
fn think(fen: &str, level: Level, max_nodes: u64) -> (Move, i32) {
    let b = Board::from_fen(fen).unwrap();
    let mut s = Searcher::new(b, vec![b.hash], level, 7);
    let mut calls = 0;
    while !s.step(&mut || {
        calls += 1;
        calls * 1024 > max_nodes
    }) {}
    s.result().unwrap()
}

// Published perft reference counts for standard test positions.
#[test]
fn perft_start() {
    assert_eq!(perft(&Board::start(), 4), 197_281);
}
#[test]
fn perft_castling_pins_and_en_passant() {
    let b = Board::from_fen("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1");
    assert_eq!(perft(&b.unwrap(), 3), 97_862);
}
#[test]
fn perft_endgame() {
    let b = Board::from_fen("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1").unwrap();
    assert_eq!(perft(&b, 4), 43_238);
}
#[test]
fn perft_promotions() {
    let b = Board::from_fen("r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1");
    assert_eq!(perft(&b.unwrap(), 3), 9_467);
}

#[test]
fn incremental_hash_matches_position() {
    let mut a = Game::default();
    let mut b = Game::default();
    play(&mut a, "g1f3 g8f6 b1c3");
    play(&mut b, "b1c3 g8f6 g1f3");
    assert_eq!(a.board().hash, b.board().hash);
}

#[test]
fn fools_mate_and_san() {
    let mut g = Game::default();
    play(&mut g, "f2f3 e7e5 g2g4 d8h4");
    assert_eq!(g.outcome, Some(Outcome::Checkmate(Color::Black)));
    assert_eq!(g.log.last().unwrap(), "Qh4#");
    assert!(g.undo() && g.outcome.is_none());
}

#[test]
fn san_disambiguation_castling_promotion() {
    let b = Board::from_fen("4k3/P7/8/8/8/8/8/R3K1NR w KQ - 0 1").unwrap();
    assert_eq!(b.san(mv(&b, "e1c1")), "O-O-O");
    assert_eq!(b.san(mv(&b, "a7a8q")), "a8=Q+");
    let b = Board::from_fen("4k3/8/8/8/8/8/4K3/R6R w - - 0 1").unwrap();
    assert_eq!(b.san(mv(&b, "a1d1")), "Rad1");
}

#[test]
fn en_passant_captures_the_passed_pawn() {
    let mut g = Game::default();
    play(&mut g, "e2e4 a7a6 e4e5 d7d5");
    let m = mv(g.board(), "e5d6");
    assert_eq!(g.board().capture_square(m), Some(35));
    assert!(g.play(m));
    assert_eq!(g.board().at(35), None);
    assert_eq!(g.fallen()[1], vec![Kind::Pawn]);
}

#[test]
fn draws() {
    let mut g = Game::default();
    play(&mut g, "g1f3 g8f6 f3g1 f6g8 g1f3 g8f6 f3g1 f6g8");
    assert_eq!(g.outcome, Some(Outcome::Repetition));
    let g = Game::from_board(Board::from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1").unwrap());
    assert_eq!(g.outcome, Some(Outcome::Stalemate));
    let g = Game::from_board(Board::from_fen("7k/8/6K1/8/8/8/8/6N1 b - - 0 1").unwrap());
    assert_eq!(g.outcome, Some(Outcome::Insufficient));
}

#[test]
fn flag_against_a_bare_king_is_a_draw() {
    let mut g = Game::from_board(Board::from_fen("k7/8/8/8/8/8/8/K6Q w - - 0 1").unwrap());
    g.flag(Color::White);
    assert_eq!(g.outcome, Some(Outcome::Insufficient));
}

#[test]
fn clock_counts_down_and_increments() {
    let mut c = Clock::new(CONTROLS[2]);
    assert!(!c.tick(Color::White, 10.0));
    c.moved(Color::White);
    assert_eq!(c.left[0], 172.0);
    assert!(c.tick(Color::Black, 500.0));
    assert!(!Clock::new(CONTROLS[0]).tick(Color::White, 1e6));
}

#[test]
fn ai_finds_mates_and_free_pieces() {
    let (m, score) = think("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", Level::Archon, 200_000);
    assert_eq!(m.uci(), "a1a8");
    assert!(score > 29_000);
    // Mate in two: the rooks walk the king off the board.
    let (_, score) = think("7k/8/8/8/8/8/R7/1R4K1 w - - 0 1", Level::Regent, 2_000_000);
    assert!(score > 29_000, "score {score}");
    let (m, _) = think("4k3/8/8/3q4/8/4N3/8/4K3 w - - 0 1", Level::Archon, 200_000);
    assert_eq!(m.uci(), "e3d5");
}

#[test]
fn every_level_plays_legal_games() {
    for level in [Level::Novice, Level::Adept, Level::Master] {
        let mut g = Game::default();
        for ply in 0..40 {
            if g.outcome.is_some() {
                break;
            }
            let mut s = Searcher::new(*g.board(), g.hashes(), level, ply);
            let mut n = 0;
            while !s.step(&mut || {
                n += 1;
                n > 20
            }) {}
            assert!(g.play(s.result().unwrap().0));
        }
    }
}

/// Stronger levels should beat weaker ones, or the names mean nothing.
#[test]
fn master_beats_novice() {
    let mut points = 0.0;
    for n in 0..4u64 {
        let master = if n % 2 == 0 { Color::White } else { Color::Black };
        let mut g = Game::default();
        while g.outcome.is_none() && g.moves.len() < 160 {
            let level = if g.board().turn == master { Level::Master } else { Level::Novice };
            let seed = n * 1000 + g.moves.len() as u64;
            let mut s = Searcher::new(*g.board(), g.hashes(), level, seed);
            let mut calls = 0;
            while !s.step(&mut || {
                calls += 1;
                calls > 60
            }) {}
            g.play(s.result().unwrap().0);
        }
        points += match g.outcome.and_then(Outcome::winner) {
            Some(c) if c == master => 1.0,
            Some(_) => 0.0,
            None => 0.5,
        };
    }
    assert!(points >= 3.0, "master scored {points}/4");
}

#[test]
fn tournament_runs_to_a_champion() {
    let mut t = Tournament::new(2, 1);
    let mut games = 0;
    while let Some((w, b)) = t.current() {
        let human = |e: usize| matches!(t.entrants[e].seat, Seat::Human(_));
        assert!(human(w) || human(b));
        let win = if human(w) { Color::White } else { Color::Black };
        if games == 0 {
            t.report(None);
            assert_eq!(t.current(), Some((b, w)), "a replay swaps colours");
            t.report(Some(win.other()));
        } else {
            t.report(Some(win));
        }
        games += 1;
    }
    // Two quarter-finals, two semi-finals and the final between both humans.
    assert_eq!(games, 5);
    assert_eq!(t.rounds.len(), 4);
    assert!(t.champion().is_some());
}

#[test]
fn losing_ends_the_human_run() {
    let mut t = Tournament::new(1, 3);
    let (w, _) = t.current().unwrap();
    t.report(Some(if w == 0 { Color::Black } else { Color::White }));
    assert!(t.current().is_none() && t.champion().is_some_and(|c| c != 0));
}
