//! Eight-entrant knockout. Computer-only pairings are resolved by rating.

use crate::ai::Level;
use crate::{Color, mix};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Seat {
    Human(u8),
    Cpu(Level),
}

#[derive(Clone, Debug)]
pub struct Entrant {
    pub name: &'static str,
    pub seat: Seat,
}

#[derive(Clone, Debug)]
pub struct Tournament {
    pub entrants: Vec<Entrant>,
    /// Entrant indices still in each round: 8, 4, 2, then the champion.
    pub rounds: Vec<Vec<usize>>,
    /// Winners decided so far in the current round, by pairing.
    decided: Vec<Option<usize>>,
    /// Drawn games in the current pairing; each replay swaps colours.
    pub replays: u32,
    seed: u64,
}

const CONTENDERS: [(&str, Level); 7] = [
    ("Brannoc Tull", Level::Novice),
    ("Ysolde Marrow", Level::Adept),
    ("Corvin Ashgrove", Level::Novice),
    ("Sister Halcyon", Level::Master),
    ("Old Pell", Level::Adept),
    ("Vesper Quill", Level::Master),
    ("The Hollow Regent", Level::Regent),
];

impl Tournament {
    /// `humans` is 1 or 2. Two humans start in opposite halves and can only meet in the final.
    pub fn new(humans: u8, seed: u64) -> Self {
        let mut cpus = CONTENDERS.iter().map(|&(name, l)| Entrant { name, seat: Seat::Cpu(l) });
        let entrants: Vec<_> = (0..8)
            .map(|i| match i {
                0 => Entrant { name: "Player One", seat: Seat::Human(0) },
                4 if humans > 1 => Entrant { name: "Player Two", seat: Seat::Human(1) },
                _ => cpus.next().unwrap(),
            })
            .collect();
        let mut t = Tournament {
            entrants,
            rounds: vec![(0..8).collect()],
            decided: vec![None; 4],
            replays: 0,
            seed,
        };
        t.advance();
        t
    }

    fn human(&self, e: usize) -> bool {
        matches!(self.entrants[e].seat, Seat::Human(_))
    }

    /// The next pairing to be played on the board, as (white, black).
    pub fn current(&self) -> Option<(usize, usize)> {
        let i = self.decided.iter().position(|d| d.is_none())?;
        let r = self.rounds.last()?;
        let (a, b) = (r[i * 2], r[i * 2 + 1]);
        // Alternate colours by round, and again for every replay after a draw.
        Some(if (self.rounds.len() as u32 + self.replays) % 2 == 1 { (a, b) } else { (b, a) })
    }

    pub fn round_name(&self) -> &'static str {
        match self.rounds.last().map(Vec::len) {
            Some(8) => "Quarter-final",
            Some(4) => "Semi-final",
            Some(2) => "Final",
            _ => "Champion",
        }
    }

    pub fn champion(&self) -> Option<usize> {
        self.rounds.last().filter(|r| r.len() == 1).map(|r| r[0])
    }

    /// Records the board result; `None` means a draw and forces a replay.
    pub fn report(&mut self, winner: Option<Color>) {
        let Some((w, b)) = self.current() else { return };
        let Some(c) = winner else {
            self.replays += 1;
            return;
        };
        let i = self.decided.iter().position(|d| d.is_none()).unwrap();
        self.decided[i] = Some(if c == Color::White { w } else { b });
        self.replays = 0;
        self.advance();
    }

    /// Settles computer-only pairings and opens new rounds until a human must play.
    fn advance(&mut self) {
        while self.champion().is_none() {
            let r = self.rounds.last().unwrap().clone();
            for i in 0..self.decided.len() {
                let (a, b) = (r[i * 2], r[i * 2 + 1]);
                if self.decided[i].is_none() && !self.human(a) && !self.human(b) {
                    self.decided[i] = Some(self.simulate(a, b));
                }
            }
            if self.decided.iter().any(|d| d.is_none()) {
                return;
            }
            let next: Vec<usize> = self.decided.iter().map(|d| d.unwrap()).collect();
            self.decided = vec![None; next.len() / 2];
            self.rounds.push(next);
        }
    }

    fn simulate(&mut self, a: usize, b: usize) -> usize {
        let strength = |e: usize| match self.entrants[e].seat {
            Seat::Cpu(l) => l.rating() as f64,
            Seat::Human(_) => 1500.0,
        };
        let expect = 1.0 / (1.0 + 10f64.powf((strength(b) - strength(a)) / 400.0));
        self.seed = mix(self.seed);
        if (self.seed >> 11) as f64 / (1u64 << 53) as f64 <= expect { a } else { b }
    }
}
