//! Runs the computer opponent without stalling the picture: on its own thread
//! natively, and in small slices per frame in the browser.

use bevy::platform::time::Instant;
use bevy::prelude::*;
use chess_core::ai::{Level, Searcher};
use chess_core::{Game, Move};

#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc};

/// Best move and its score in centipawns for the side to move.
pub type Verdict = Option<(Move, i32)>;

#[derive(Resource, Default)]
pub struct Thinker {
    #[cfg(not(target_arch = "wasm32"))]
    job: Option<(Arc<AtomicBool>, Mutex<mpsc::Receiver<Verdict>>)>,
    #[cfg(target_arch = "wasm32")]
    job: Option<(Searcher, Instant, f32)>,
}

impl Thinker {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    pub fn start(&mut self, game: &Game, level: Level, seed: u64, budget: f32) {
        self.cancel();
        let mut search = Searcher::new(*game.board(), game.hashes(), level, seed);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let quit = Arc::new(AtomicBool::new(false));
            let flag = quit.clone();
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let begun = Instant::now();
                let mut stop = || {
                    flag.load(Ordering::Relaxed) || begun.elapsed().as_secs_f32() > budget
                };
                while !stop() && !search.step(&mut stop) {}
                let _ = tx.send(search.result());
            });
            self.job = Some((quit, Mutex::new(rx)));
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = &mut search;
            self.job = Some((search, Instant::now(), budget));
        }
    }

    pub fn cancel(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((quit, _)) = &self.job {
            quit.store(true, Ordering::Relaxed);
        }
        self.job = None;
    }

    /// Returns the verdict once thinking is over.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn poll(&mut self) -> Option<Verdict> {
        let (_, rx) = self.job.as_ref()?;
        let got = rx.lock().ok()?.try_recv().ok()?;
        self.job = None;
        Some(got)
    }
    #[cfg(target_arch = "wasm32")]
    pub fn poll(&mut self) -> Option<Verdict> {
        let (search, begun, budget) = self.job.as_mut()?;
        let frame = Instant::now();
        let mut done = begun.elapsed().as_secs_f32() > *budget;
        while !done && frame.elapsed().as_millis() < 7 {
            // A single deep root move may not hold up the frame for long.
            done = search.step(&mut || frame.elapsed().as_millis() > 45);
        }
        if !done {
            return None;
        }
        let got = search.result();
        self.job = None;
        Some(got)
    }
}
