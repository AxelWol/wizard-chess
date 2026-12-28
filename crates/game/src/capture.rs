//! Screenshot mode for checking visuals, native only.
//!
//! `wizard-chess --scene fight:N:Q --shots out --at 1.5,2.7,4 `
//! Scenes: `title`, `setup`, `help`, `board`, `tour`, `fight:<attacker>:<victim>`,
//! `exhibition`, `tournament`, `promote`. The program exits after the last picture.

use crate::play::{Begin, Match, Mode, Setup, Submit};
use crate::statues::{Field, Library, Statue, muster};
use crate::ui::{Screen, Ui};
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use chess_core::{Board, Game, Move};

#[derive(Resource)]
struct Script {
    scene: String,
    dir: String,
    at: Vec<f32>,
    t: f32,
    step: u32,
    taken: usize,
    frames: (u32, f32),
}

pub fn install(app: &mut App) {
    let args: Vec<String> = std::env::args().collect();
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let Some(scene) = get("--scene") else { return };
    app.insert_resource(Script {
        scene,
        dir: get("--shots").unwrap_or_else(|| ".".into()),
        at: get("--at").unwrap_or("3".into()).split(',').filter_map(|s| s.parse().ok()).collect(),
        t: 0.0,
        step: 0,
        taken: 0,
        frames: (0, 0.0),
    })
    .add_systems(Update, run);
}

#[allow(clippy::too_many_arguments)]
fn run(
    mut commands: Commands, mut s: ResMut<Script>, time: Res<Time<Real>>, mut ui: ResMut<Ui>,
    mut setup: ResMut<Setup>, mut begin: MessageWriter<Begin>, mut submit: MessageWriter<Submit>,
    m: Option<ResMut<Match>>, lib: Res<Library>, mut field: ResMut<Field>,
    old: Query<Entity, With<Statue>>, mut exit: MessageWriter<AppExit>,
) {
    let scene = s.scene.clone();
    let name = scene.split(':').next().unwrap();
    s.step += 1;
    match s.step {
        5 => match name {
            "title" => {}
            "setup" => ui.show(Screen::Setup),
            "help" => ui.show(Screen::Help),
            _ => {
                setup.mode = match name {
                    "exhibition" => Mode::Exhibition,
                    "tournament" => Mode::Tournament,
                    "speed" => Mode::Speed,
                    _ => Mode::Duel,
                };
                setup.control = (name == "speed") as usize * 2;
                begin.write(Begin);
            }
        },
        8 => {
            let position = match name {
                "fight" => {
                    let mut k = scene.split(':').skip(1);
                    let (a, v) = (k.next().unwrap_or("N"), k.next().unwrap_or("Q"));
                    Some(fight_position(a, v))
                }
                "promote" => Some(("6k1/2P5/8/8/8/8/8/4K3 w - - 0 1".to_string(), "c7c8q".into())),
                "tour" => Some((
                    "rnb1kbnr/pppp1ppp/8/4p3/4P2q/8/PPPPKPPP/RNBQ1BNR b kq - 0 1".into(),
                    "h4e4".into(),
                )),
                _ => None,
            };
            if let (Some((fen, mv)), Some(mut m)) = (position, m) {
                let board = Board::from_fen(&fen).expect("scene position");
                m.game = Game::from_board(board);
                muster(&mut commands, &lib, &mut field, &old, &board);
                commands.insert_resource(Pending(mv));
            }
        }
        _ => {}
    }
    if s.step == 60 {
        commands.queue(|w: &mut World| {
            let Some(p) = w.remove_resource::<Pending>() else { return };
            let Some(m) = w.get_resource::<Match>() else { return };
            let found: Option<Move> =
                m.game.board().legal_moves().into_iter().find(|x| x.uci() == p.0);
            if let Some(mv) = found {
                w.write_message(Submit(mv));
            } else {
                error!("scene move {} is not legal", p.0);
            }
        });
        s.t = 0.0;
    }
    let _ = &mut submit;
    if s.step < 60 {
        return;
    }
    s.t += time.delta_secs();
    s.frames.0 += 1;
    s.frames.1 += time.delta_secs();
    if let Some(&next) = s.at.get(s.taken) {
        if s.t >= next {
            let path = format!("{}/{}-{:.2}.png", s.dir, scene.replace(':', ""), next);
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
            s.taken += 1;
        }
    } else if s.t > s.at.last().unwrap_or(&0.0) + 1.0 {
        info!("average {:.1} fps", s.frames.0 as f32 / s.frames.1);
        exit.write(AppExit::Success);
    }
}

#[derive(Resource)]
struct Pending(String);

/// A position where White's `a` can capture Black's `v` in the middle of the board.
fn fight_position(a: &str, v: &str) -> (String, String) {
    let v = v.to_lowercase();
    // The victim stands on e5; the attacker starts where it can reach it.
    let (row, file, mv) = match a {
        "P" => (4, 3, "d4e5"),
        "N" => (3, 5, "f3e5"),
        "B" => (3, 2, "c3e5"),
        "R" => (2, 4, "e2e5"),
        "K" => (4, 4, "e4e5"),
        _ => (3, 6, "g3e5"),
    };
    let line = |piece: &str, f: usize| {
        let (l, r) = (f, 7 - f);
        let n = |k: usize| if k > 0 { k.to_string() } else { String::new() };
        format!("{}{piece}{}", n(l), n(r))
    };
    let mut rows = vec!["rnbq1bnk".to_string(), "pppp1ppp".into(), "8".into(), line(&v, 4)];
    for r in (1..=4).rev() {
        rows.push(match r {
            r if r == row => line(a, file),
            2 => "PPP3PP".into(),
            1 if a != "K" => "RNB2K2".into(),
            _ => "8".into(),
        });
    }
    (format!("{} w - - 0 1", rows.join("/")), mv.into())
}
