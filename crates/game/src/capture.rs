//! Screenshot mode for checking visuals, native only.
//!
//! `wizard-chess --scene fight:N:Q --shots out --at 1.5,2.7,4 `
//! Scenes: `title`, `setup`, `help`, `board`, `tour`, `fight:<attacker>:<victim>`,
//! `exhibition`, `tournament`, `promote`. The program exits after the last picture.
//! `lesson:<n>` opens the tutorial at that lesson; `hints` turns on every-move hints.
//! `--fast` uses the lighter picture and `--armour` the plate skin.
//! Two scenes are checks: `soak` plays fast computer games and compares the statues
//! with the rules after every move; `hands` plays moves through simulated devices.

use crate::play::{Begin, Match, Mode, Setup, Submit};
use crate::statues::{Field, Library, Statue, muster};
use crate::hall::square_pos;
use crate::stage::{Cinematics, Stage};
use crate::ui::{Screen, Ui};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use chess_core::ai::Level;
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
    if args.iter().any(|a| a == "--fast") {
        app.world_mut().resource_mut::<crate::camera::Director>().fast = true;
    }
    if args.iter().any(|a| a == "--armour") {
        app.world_mut().resource_mut::<Setup>().skin = crate::sculpt::Skin::Plate;
    }
    app.insert_resource(Script {
        scene,
        dir: get("--shots").unwrap_or_else(|| ".".into()),
        at: get("--at").unwrap_or("3".into()).split(',').filter_map(|s| s.parse().ok()).collect(),
        t: 0.0,
        step: 0,
        taken: 0,
        frames: (0, 0.0),
    })
    .add_systems(Update, run)
    .add_systems(Update, study.run_if(resource_exists::<Match>))
    .add_systems(Update, audit.run_if(resource_exists::<Match>))
    .add_systems(PreUpdate, hands.after(bevy::input::InputSystems).run_if(resource_exists::<Match>));
}

/// Plays the whole tutorial, trying a wrong move first wherever there is one.
fn study(
    s: Res<Script>, m: Res<Match>, stage: Res<Stage>, course: Res<crate::lessons::Course>,
    ui: Res<Ui>, mut submit: MessageWriter<Submit>, mut beat: Local<u32>, mut seen: Local<Option<Screen>>,
) {
    if s.scene != "course" {
        return;
    }
    if *seen != Some(ui.screen) {
        *seen = Some(ui.screen);
        info!("study: screen {:?} at lesson {}", ui.screen, course.at + 1);
    }
    if stage.busy() || !m.game.moves.is_empty() {
        *beat = 0;
        return;
    }
    *beat += 1;
    let l = course.lesson();
    let legal = m.game.board().legal_moves();
    if *beat == 15 {
        if let Some(&x) = legal.iter().find(|&&x| !l.accepts(x)) {
            submit.write(Submit(x));
        }
    } else if *beat == 30 {
        let wrong = legal.iter().any(|&x| !l.accepts(x));
        info!("study: lesson {} {}, refused wrong move: {}", course.at + 1, l.title, course.missed == wrong);
        submit.write(Submit(*legal.iter().find(|&&x| l.accepts(x)).unwrap()));
    }
}

/// Whenever nothing is moving, statues and rules must agree exactly.
fn audit(
    m: Res<Match>, field: Res<Field>, stage: Res<Stage>, statues: Query<(&Statue, &Transform)>,
    s: Res<Script>, mut checked: Local<usize>, mut begin: MessageWriter<Begin>,
    mut games: Local<u32>, mut waiting: Local<bool>, mut calm: Local<u32>,
) {
    // Spawns and despawns land a frame after a move ends, so let things settle.
    *calm = if stage.busy() || s.step < 60 { 0 } else { *calm + 1 };
    if *calm < 4 {
        return;
    }
    if m.game.moves.len() != *checked {
        *checked = m.game.moves.len();
        *waiting = false;
        let mut n = 0;
        for (sq, p) in m.game.board().pieces() {
            n += 1;
            let ok = field.at.get(&sq).and_then(|&e| statues.get(e).ok()).is_some_and(|(st, t)| {
                st.kind == p.kind && st.side == p.color
                    && t.translation.distance(square_pos(sq)) < 0.01
            });
            if !ok {
                error!("audit: wrong statue on {} after {:?}", chess_core::sq_name(sq), m.game.log.last());
            }
        }
        if statues.iter().count() != n {
            error!("audit: {} statues for {n} pieces", statues.iter().count());
        }
    }
    if let Some(o) = m.game.outcome.filter(|_| s.scene == "soak" && !*waiting) {
        *games += 1;
        *waiting = true;
        info!("audit: game {} ended {} after {} plies", *games, o.reason(), m.game.log.len());
        begin.write(Begin);
    }
}

fn hands(
    s: Res<Script>, m: Res<Match>, mut window: Single<&mut Window, With<PrimaryWindow>>,
    cam: Single<(&Camera, &GlobalTransform), With<Camera3d>>, stage: Res<Stage>,
    mut mouse: ResMut<ButtonInput<MouseButton>>, mut keys: ResMut<ButtonInput<KeyCode>>,
    mut pads: Query<&mut Gamepad>, mut beat: Local<u32>, mut phase: Local<usize>,
) {
    if s.scene != "hands" || s.step < 120 || stage.busy() || !m.human_turn() {
        return;
    }
    *beat += 1;
    if *beat % 20 != 0 {
        mouse.release_all();
        keys.release_all();
        for mut p in &mut pads {
            p.digital_mut().release_all();
        }
        return;
    }
    let mut click = |sq: u8, height: f32| {
        if let Ok(p) = cam.0.world_to_viewport(cam.1, square_pos(sq) + Vec3::Y * height) {
            window.set_cursor_position(Some(p));
            mouse.press(MouseButton::Left);
        }
    };
    let mut pad = |b| {
        for mut p in &mut pads {
            p.digital_mut().press(b);
        }
    };
    use GamepadButton as B;
    match *phase {
        0 => click(12, 0.75),
        1 => click(28, 0.0),
        2 => info!("hands: after mouse {:?}", m.game.log),
        // The cursor is on e4: two squares left and three down is c1, then up to c2.
        3 | 4 => keys.press(KeyCode::ArrowLeft),
        5 | 6 => keys.press(KeyCode::ArrowDown),
        7 => keys.press(KeyCode::Enter),
        8 => keys.press(KeyCode::ArrowUp),
        9 => keys.press(KeyCode::Enter),
        10 => info!("hands: after keyboard {:?}", m.game.log),
        // From c3, over to g2 and up one square with the controller.
        11..=14 => pad(B::DPadRight),
        15 => pad(B::DPadDown),
        16 => pad(B::South),
        17 => pad(B::DPadUp),
        18 => pad(B::South),
        19 => info!("hands: after controller {:?}", m.game.log),
        _ => {}
    }
    info!("hands: phase {} cursor {} picked {:?} log {:?}", *phase, m.cursor, m.picked, m.game.log);
    *phase += 1;
}

#[allow(clippy::too_many_arguments)]
fn run(
    mut commands: Commands, mut s: ResMut<Script>, time: Res<Time<Real>>, mut ui: ResMut<Ui>,
    mut setup: ResMut<Setup>, mut begin: MessageWriter<Begin>, mut submit: MessageWriter<Submit>,
    m: Option<ResMut<Match>>, lib: Res<Library>, mut field: ResMut<Field>,
    old: Query<Entity, With<Statue>>, mut exit: MessageWriter<AppExit>,
    mut course: ResMut<crate::lessons::Course>,
) {
    let scene = s.scene.clone();
    let name = scene.split(':').next().unwrap();
    if s.step == 4 && lib.skin != setup.skin {
        return; // The armour is still being forged.
    }
    s.step += 1;
    match s.step {
        5 => match name {
            "title" => {}
            "setup" => ui.show(Screen::Setup),
            "help" => ui.show(Screen::Help),
            _ => {
                setup.mode = match name {
                    "exhibition" | "soak" => Mode::Exhibition,
                    "hands" => Mode::Solo,
                    "tournament" => Mode::Tournament,
                    "lesson" | "course" => Mode::Tutorial,
                    "speed" => Mode::Speed,
                    _ => Mode::Duel,
                };
                if name == "hands" {
                    // A real controller may be asleep, so the check brings its own.
                    commands.spawn((Name::new("Simulated controller"), Gamepad::default()));
                }
                if matches!(name, "soak" | "hands") {
                    setup.level = Level::Novice;
                    setup.fights = Cinematics::Off;
                }
                setup.hints = name == "hints";
                if let Some(n) = scene.strip_prefix("lesson:").and_then(|n| n.parse::<usize>().ok()) {
                    course.at = n - 1;
                }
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
