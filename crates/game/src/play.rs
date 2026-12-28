//! Match flow: turns, clocks, input on the board, markers and tournaments.

use crate::camera::{Director, Shot, Stop};
use crate::hall::{Look, square_at, square_pos};
use crate::lessons::{Course, LESSONS};
use crate::sculpt::{Skin, skeleton};
use crate::sound::{Play, Sfx};
use crate::stage::{Cinematics, Curtain, Order, Skip, Stage};
use crate::statues::{Field, Library, Statue, home_yaw, muster};
use crate::think::Thinker;
use crate::ui::{Screen, Ui};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use chess_core::ai::Level;
use chess_core::clock::{CONTROLS, Clock};
use chess_core::tournament::{Seat, Tournament};
use chess_core::{Color as Side, Game, Kind, Move, Outcome, Sq, file, rank, sq, sq_name};
use std::f32::consts::{FRAC_PI_2, PI};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Solo,
    Duel,
    Speed,
    Tournament,
    Exhibition,
    Tutorial,
}

/// Choices made on the set-up screen.
#[derive(Resource, Clone)]
pub struct Setup {
    pub mode: Mode,
    pub level: Level,
    pub versus_cpu: bool,
    /// 0 white, 1 black, 2 random.
    pub side: usize,
    pub control: usize,
    pub humans: u8,
    pub fights: Cinematics,
    /// Suggest a move every turn instead of only when asked.
    pub hints: bool,
    /// Stone statues or plate armour.
    pub skin: Skin,
}
impl Default for Setup {
    fn default() -> Self {
        Setup {
            mode: Mode::Solo, level: Level::Adept, versus_cpu: true, side: 0, control: 0,
            humans: 1, fights: Cinematics::Full, hints: false,
            skin: Skin::Stone,
        }
    }
}

#[derive(Resource)]
pub struct Match {
    pub game: Game,
    pub clock: Clock,
    pub seats: [Seat; 2],
    pub names: [String; 2],
    pub picked: Option<Sq>,
    pub cursor: Sq,
    /// Shown once the cursor has been moved by keyboard or controller.
    pub cursor_on: bool,
    pub hint: Option<Move>,
    pub promoting: Option<Move>,
    pub mode: Mode,
    wants_hint: bool,
    ending: f32,
    wait: f32,
    reported: bool,
}
impl Match {
    pub fn human_turn(&self) -> bool {
        matches!(self.seats[self.game.board().turn.idx()], Seat::Human(_))
    }
    fn hotseat(&self) -> bool {
        self.seats.iter().all(|s| matches!(s, Seat::Human(_)))
    }
}

#[derive(Resource, Default)]
pub struct Bracket(pub Option<Tournament>);

#[derive(Message)]
pub struct Begin;
/// A request to play this move for the side to move.
#[derive(Message)]
pub struct Submit(pub Move);
#[derive(Message, Clone, Copy, PartialEq, Debug)]
pub enum Wish {
    Undo,
    Hint,
    Resign,
    Leave,
}

#[derive(Component)]
struct Marker(Sq);
#[derive(Resource)]
struct Marks {
    pick: Handle<StandardMaterial>,
    go: Handle<StandardMaterial>,
    strike: Handle<StandardMaterial>,
    cursor: Handle<StandardMaterial>,
    last: Handle<StandardMaterial>,
    danger: Handle<StandardMaterial>,
    hint: Handle<StandardMaterial>,
}

pub struct PlayPlugin;
impl Plugin for PlayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Setup>()
            .init_resource::<Bracket>()
            .init_resource::<Thinker>()
            .init_resource::<Course>()
            .add_message::<Begin>()
            .add_message::<Submit>()
            .add_message::<Wish>()
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (
                    begin,
                    wishes.run_if(resource_exists::<Match>),
                    (board_input, submit, after_move, drive, markers)
                        .chain()
                        .run_if(resource_exists::<Match>),
                )
                    .chain(),
            );
    }
}

fn setup(
    mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>, look: Res<Look>, lib: Res<Library>,
    mut field: ResMut<Field>, old: Query<Entity, With<Statue>>,
) {
    let mut glow = |tex: &Handle<Image>, r: f32, g: f32, b: f32| {
        mats.add(StandardMaterial {
            base_color: LinearRgba::rgb(r, g, b).into(),
            base_color_texture: Some(tex.clone()),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            depth_bias: 20.0,
            ..default()
        })
    };
    let marks = Marks {
        pick: glow(&look.glow_ring, 2.6, 1.7, 0.5),
        go: glow(&look.glow_disc, 0.35, 1.3, 1.5),
        strike: glow(&look.glow_ring, 4.2, 0.4, 0.15),
        cursor: glow(&look.glow_square, 2.4, 2.0, 1.3),
        last: glow(&look.glow_square, 0.34, 0.2, 0.05),
        danger: glow(&look.glow_square, 3.2, 0.2, 0.06),
        hint: glow(&look.glow_ring, 0.6, 2.6, 0.9),
    };
    let quad = meshes.add(Plane3d::default().mesh().size(0.98, 0.98));
    for s in 0..64u8 {
        // Two layers, so a marker can sit on top of the last-move highlight.
        for layer in 0..2 {
            commands.spawn((
                Marker(s + layer * 64),
                Mesh3d(quad.clone()),
                MeshMaterial3d(marks.go.clone()),
                Transform::from_translation(square_pos(s) + Vec3::Y * (0.006 + layer as f32 * 0.004)),
                Visibility::Hidden,
                NotShadowCaster,
            ));
        }
    }
    commands.insert_resource(marks);
    muster(&mut commands, &lib, &mut field, &old, &chess_core::Board::start());
}

fn seed(time: &Time<Real>) -> u64 {
    // Players start at unpredictable moments, which is random enough for a game.
    time.elapsed().as_nanos() as u64
}

#[allow(clippy::too_many_arguments)]
fn begin(
    mut events: MessageReader<Begin>, mut commands: Commands, setup: Res<Setup>,
    mut bracket: ResMut<Bracket>, mut thinker: ResMut<Thinker>, mut stage: ResMut<Stage>,
    mut field: ResMut<Field>, lib: Res<Library>, old: Query<Entity, With<Statue>>,
    mut director: ResMut<Director>, mut ui: ResMut<Ui>, time: Res<Time<Real>>,
    mut course: ResMut<Course>,
) {
    if events.read().count() == 0 {
        return;
    }
    thinker.cancel();
    stage.clear();
    stage.style = setup.fights;
    let (mut seats, mut names) = ([Seat::Human(0); 2], ["White", "Black"].map(String::from));
    match setup.mode {
        Mode::Tournament => {
            let t = bracket.0.get_or_insert_with(|| Tournament::new(setup.humans, seed(&time)));
            let Some((w, b)) = t.current() else { return };
            seats = [t.entrants[w].seat, t.entrants[b].seat];
            names = [w, b].map(|i| t.entrants[i].name.to_string());
        }
        Mode::Exhibition => {
            seats = [Seat::Cpu(setup.level); 2];
            names = match setup.skin {
                Skin::Stone => ["The Alabaster Host", "The Basalt Host"],
                Skin::Plate => ["The Bright Host", "The Dark Host"],
            }
            .map(String::from);
        }
        Mode::Tutorial => stage.style = Cinematics::Brief,
        Mode::Duel => names = ["Player One", "Player Two"].map(String::from),
        Mode::Solo | Mode::Speed => {
            if setup.mode == Mode::Speed && !setup.versus_cpu {
                names = ["Player One", "Player Two"].map(String::from);
            } else {
                let black = setup.side == 1 || (setup.side == 2 && seed(&time) / 1000 % 2 == 0);
                let me = black as usize;
                seats[1 - me] = Seat::Cpu(setup.level);
                names[me] = "You".into();
                names[1 - me] = format!("The {}", setup.level.name());
            }
        }
    }
    let game = if setup.mode == Mode::Tutorial {
        course.missed = false;
        Game::from_board(chess_core::Board::from_fen(course.lesson().fen).expect("lesson"))
    } else {
        Game::default()
    };
    muster(&mut commands, &lib, &mut field, &old, game.board());
    let seat = if matches!(seats[0], Seat::Cpu(_)) && matches!(seats[1], Seat::Human(_)) {
        PI
    } else {
        0.0
    };
    director.menu = false;
    director.fight = None;
    director.tour.clear();
    director.sit(seat);
    ui.show(Screen::Play);
    commands.insert_resource(Match {
        game,
        clock: Clock::new(CONTROLS[setup.control]),
        seats,
        names,
        picked: None,
        cursor: if seat == 0.0 { 12 } else { 52 },
        cursor_on: false,
        hint: None,
        promoting: None,
        mode: setup.mode,
        wants_hint: false,
        ending: 0.0,
        wait: 1.6,
        reported: false,
    });
}

#[allow(clippy::too_many_arguments)]
fn wishes(
    mut events: MessageReader<Wish>, mut m: ResMut<Match>, mut commands: Commands,
    mut thinker: ResMut<Thinker>, mut stage: ResMut<Stage>, mut field: ResMut<Field>,
    lib: Res<Library>, old: Query<Entity, With<Statue>>, mut director: ResMut<Director>,
    mut ui: ResMut<Ui>, mut bracket: ResMut<Bracket>,
) {
    for w in events.read() {
        match w {
            Wish::Undo => {
                // Takebacks would undermine a clock or a tournament.
                if stage.busy() || m.clock.timed()
                    || matches!(m.mode, Mode::Tournament | Mode::Tutorial)
                {
                    continue;
                }
                thinker.cancel();
                let mut any = m.game.undo();
                if any && !m.hotseat() && !m.human_turn() {
                    any = m.game.undo();
                }
                if any {
                    muster(&mut commands, &lib, &mut field, &old, m.game.board());
                }
                (m.picked, m.hint, m.wants_hint, m.ending) = (None, None, false, 0.0);
            }
            Wish::Hint => {
                if m.human_turn() && !stage.busy() && m.game.outcome.is_none() && !thinker.busy()
                    && m.mode != Mode::Tournament
                {
                    m.wants_hint = true;
                }
            }
            Wish::Resign => {
                let turn = m.game.board().turn;
                let loser = if m.human_turn() { turn } else { turn.other() };
                thinker.cancel();
                m.game.resign(loser);
                ui.show(Screen::Play);
            }
            Wish::Leave => {
                thinker.cancel();
                stage.clear();
                bracket.0 = None;
                director.fight = None;
                director.tour.clear();
                director.menu = true;
                muster(&mut commands, &lib, &mut field, &old, &chess_core::Board::start());
                commands.remove_resource::<Match>();
                // The end of the tutorial leads straight to a set-up screen.
                let next = if ui.screen == Screen::Setup { Screen::Setup } else { Screen::Title };
                ui.show(next);
            }
        }
    }
}

/// Finds the square under a ray, letting tall statues be clicked on their bodies.
fn pick(ray: Ray3d, m: &Match) -> Option<Sq> {
    let mut best: Option<(f32, Sq)> = None;
    for (s, p) in m.game.board().pieces() {
        let (base, h) = (square_pos(s), skeleton(p.kind).height * 0.92);
        for i in 0..6 {
            let c = base + Vec3::Y * (h * (i as f32 + 0.5) / 6.0);
            let along = (c - ray.origin).dot(*ray.direction);
            let miss = ray.get_point(along).distance(c);
            if miss < 0.24 && best.is_none_or(|b| along < b.0) {
                best = Some((along, s));
            }
        }
    }
    let d = -ray.origin.y / ray.direction.y;
    let ground = (d > 0.0).then(|| ray.get_point(d)).and_then(square_at);
    let Some((_, s)) = best else { return ground };
    // With a piece in hand, a legal target square wins over a statue in front of it.
    let targets = m.picked.map(|p| m.game.moves_from(p)).unwrap_or_default();
    let legal = |q: Sq| targets.iter().any(|t| t.to == q);
    if !legal(s) && ground.is_some_and(legal) { ground } else { Some(s) }
}

#[allow(clippy::too_many_arguments)]
fn board_input(
    mut m: ResMut<Match>, ui: Res<Ui>, stage: Res<Stage>, keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>, touches: Res<Touches>, pads: Query<&Gamepad>,
    window: Single<&Window, With<PrimaryWindow>>,
    cam: Single<(&Camera, &GlobalTransform), With<Camera3d>>, mut director: ResMut<Director>,
    mut submit: MessageWriter<Submit>, mut skip: MessageWriter<Skip>,
    mut wish: MessageWriter<Wish>, mut sounds: MessageWriter<Play>, mut glide: Local<f32>,
    time: Res<Time>,
) {
    if ui.screen != Screen::Play || ui.fresh() {
        return;
    }
    let pad = |b| pads.iter().any(|p| p.just_pressed(b));
    let accept = pad(GamepadButton::South) || keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::Space);
    let click = !director.blocked && mouse.just_pressed(MouseButton::Left);
    let tap = touches.iter_just_pressed().next().map(|t| t.position()).filter(|_| !director.blocked);
    if stage.busy() {
        if accept || click || tap.is_some() {
            skip.write(Skip);
        }
        return;
    }
    if m.game.outcome.is_some() || !m.human_turn() {
        return;
    }
    if pad(GamepadButton::North) || keys.just_pressed(KeyCode::KeyH) {
        wish.write(Wish::Hint);
    }
    if pad(GamepadButton::West) || keys.just_pressed(KeyCode::KeyU) {
        wish.write(Wish::Undo);
        return;
    }
    if pad(GamepadButton::East) || keys.just_pressed(KeyCode::Backspace) {
        m.picked = None;
    }

    // Shoulder buttons and Tab hop between pieces that can move.
    let hop = (pad(GamepadButton::RightTrigger) || keys.just_pressed(KeyCode::Tab)) as i32
        - pad(GamepadButton::LeftTrigger) as i32;
    if hop != 0 {
        let mut from: Vec<Sq> = m.game.board().legal_moves().iter().map(|x| x.from).collect();
        from.dedup();
        let at = from.iter().position(|&s| s >= m.cursor).unwrap_or(0) as i32;
        let same = from.get(at as usize) == Some(&m.cursor);
        let next = at + if hop > 0 { same as i32 } else { -1 };
        m.cursor = from[next.rem_euclid(from.len() as i32) as usize];
        m.cursor_on = true;
    }

    let mut step = Vec2::ZERO;
    for (k, d) in [
        (KeyCode::ArrowUp, Vec2::Y), (KeyCode::ArrowDown, -Vec2::Y),
        (KeyCode::ArrowRight, Vec2::X), (KeyCode::ArrowLeft, -Vec2::X),
    ] {
        step += d * keys.just_pressed(k) as i32 as f32;
    }
    for (b, d) in [
        (GamepadButton::DPadUp, Vec2::Y), (GamepadButton::DPadDown, -Vec2::Y),
        (GamepadButton::DPadRight, Vec2::X), (GamepadButton::DPadLeft, -Vec2::X),
    ] {
        step += d * pad(b) as i32 as f32;
    }
    *glide -= time.delta_secs();
    let stick = pads.iter().map(|p| p.left_stick()).fold(Vec2::ZERO, |a, b| a + b);
    if stick.length() < 0.3 {
        *glide = 0.0;
    } else if stick.length() > 0.55 && *glide <= 0.0 {
        *glide = 0.19;
        step += Vec2::new((stick.x * 1.3).round(), (stick.y * 1.3).round()).clamp(-Vec2::ONE, Vec2::ONE);
    }
    if step != Vec2::ZERO {
        // "Up" always means away from the viewer.
        let q = (director.yaw / FRAC_PI_2).round() * FRAC_PI_2;
        let d = Quat::from_rotation_y(q) * Vec3::new(step.x, 0.0, -step.y);
        let (f, r) = (file(m.cursor) + d.x.round() as i32, rank(m.cursor) - d.z.round() as i32);
        if let Some(s) = sq(f, r) {
            m.cursor = s;
        }
        m.cursor_on = true;
        director.tour.clear();
    }

    let mut chosen = (accept && m.cursor_on).then_some(m.cursor);
    if accept {
        m.cursor_on = true;
    }
    let pointer = tap.or_else(|| window.cursor_position().filter(|_| click));
    if let Some(at) = pointer {
        chosen = cam.0.viewport_to_world(cam.1, at).ok().and_then(|r| pick(r, &m));
        m.cursor_on = false;
        if chosen.is_none() {
            m.picked = None;
        }
    }
    let Some(s) = chosen else { return };
    m.cursor = s;
    let turn = m.game.board().turn;
    if let Some(from) = m.picked {
        let options: Vec<Move> =
            m.game.moves_from(from).into_iter().filter(|x| x.to == s).collect();
        if options.len() > 1 {
            m.promoting = Some(options[0]);
            return;
        }
        if let Some(&mv) = options.first() {
            submit.write(Submit(mv));
            return;
        }
    }
    let own = m.game.board().at(s).is_some_and(|p| p.color == turn);
    m.picked = (own && m.picked != Some(s)).then_some(s);
    if m.picked.is_some() {
        director.tour.clear();
        sounds.write(Play(Sfx::Select));
    }
}

fn submit(
    mut events: MessageReader<Submit>, mut m: ResMut<Match>, mut stage: ResMut<Stage>,
    field: Res<Field>, statues: Query<&mut Statue>, mut director: ResMut<Director>,
    mut thinker: ResMut<Thinker>, mut course: ResMut<Course>, mut sounds: MessageWriter<Play>,
) {
    for Submit(mv) in events.read() {
        let board = *m.game.board();
        if m.mode == Mode::Tutorial && !course.lesson().accepts(*mv) {
            course.missed = true;
            (m.picked, m.promoting) = (None, None);
            sounds.write(Play(Sfx::Click));
            continue;
        }
        if stage.busy() || !m.game.play(*mv) {
            continue;
        }
        // A hint still being worked out belongs to the old position.
        thinker.cancel();
        m.clock.moved(board.turn);
        (m.picked, m.hint, m.promoting, m.wants_hint) = (None, None, None, false);
        director.tour.clear();
        let order = Order {
            from: mv.from,
            to: mv.to,
            victim: board.capture_square(*mv),
            castle: board.castle_rook(*mv),
            promo: mv.promo,
        };
        stage.begin(order, &field, &statues);
    }
}

fn kind_name(k: Kind) -> &'static str {
    ["Pawn", "Knight", "Bishop", "Rook", "Queen", "King"][k as usize - 1]
}

/// When a move has played out: turn the camera and point out what matters.
fn after_move(
    mut done: MessageReader<Curtain>, mut m: ResMut<Match>, mut director: ResMut<Director>,
    stage: Res<Stage>, mut sounds: MessageWriter<Play>,
) {
    if done.read().count() == 0 {
        return;
    }
    let board = *m.game.board();
    let turn = board.turn;
    m.wait = 0.0;
    if m.mode == Mode::Tutorial {
        sounds.write(Play(Sfx::Bell));
        return;
    }
    if m.hotseat() && director.auto {
        director.home = if turn == Side::White { 0.0 } else { PI };
    }
    let check = board.in_check(turn);
    if check {
        sounds.write(Play(Sfx::Bell));
    }
    if m.game.outcome.is_some() || !director.auto || m.clock.timed()
        || stage.style != Cinematics::Full
    {
        return;
    }
    // Fly past the king in check, or past the most valuable piece in danger.
    let (at, caption, hold) = if check {
        (board.king(turn), "Check! The king is under attack".to_string(), 2.2)
    } else if m.human_turn() {
        let Some(s) = board
            .hanging(turn)
            .into_iter()
            .max_by_key(|&s| board.at(s).map_or(0, |p| p.kind.points()))
            .filter(|&s| board.at(s).is_some_and(|p| p.kind != Kind::Pawn))
        else {
            return;
        };
        let name = kind_name(board.at(s).unwrap().kind);
        (s, format!("Your {name} on {} is in danger", sq_name(s)), 2.0)
    } else {
        return;
    };
    let p = square_pos(at);
    let h = board.at(at).map_or(1.0, |p| skeleton(p.kind).height);
    let front = Quat::from_rotation_y(home_yaw(turn)) * Vec3::Z;
    let eye = p + front * 2.7 + Vec3::new(if p.x > 0.0 { -1.5 } else { 1.5 }, h + 0.75, 0.0);
    director.tour.push_back(Stop {
        shot: Shot { id: 1, eye, look: p + Vec3::Y * h * 0.5, fov: 0.75 },
        hold,
        caption,
    });
}

#[allow(clippy::too_many_arguments)]
fn drive(
    mut m: ResMut<Match>, mut thinker: ResMut<Thinker>, stage: Res<Stage>, time: Res<Time>,
    real: Res<Time<Real>>, mut ui: ResMut<Ui>, mut submit: MessageWriter<Submit>,
    mut bracket: ResMut<Bracket>, mut director: ResMut<Director>, mut sounds: MessageWriter<Play>,
    (mut course, setup, mut begin): (ResMut<Course>, Res<Setup>, MessageWriter<Begin>),
) {
    let dt = time.delta_secs();
    if m.promoting.is_some() && ui.screen == Screen::Play {
        ui.show(Screen::Promote);
    }
    if stage.busy() || matches!(ui.screen, Screen::Pause | Screen::Help) {
        return;
    }
    if m.mode == Mode::Tutorial {
        if m.wants_hint {
            let l = course.lesson();
            m.hint = m.game.board().legal_moves().into_iter().find(|&x| l.accepts(x));
            m.wants_hint = false;
        }
        if m.game.moves.is_empty() || m.reported {
            return;
        }
        // Leave a moment to enjoy the result, then move on.
        m.ending += dt;
        if m.ending > 1.6 {
            m.reported = true;
            if course.at + 1 < LESSONS.len() {
                course.at += 1;
                begin.write(Begin);
            } else {
                ui.show(Screen::Over);
            }
        }
        return;
    }
    let turn = m.game.board().turn;
    if let Some(o) = m.game.outcome {
        if m.ending == 0.0 {
            let lost = o.winner().is_some_and(|w| matches!(m.seats[w.idx()], Seat::Cpu(_)));
            sounds.write(Play(if lost { Sfx::Defeat } else { Sfx::Bell }));
            if let Outcome::Checkmate(w) = o {
                let k = square_pos(m.game.board().king(w.other()));
                let away = Quat::from_rotation_y(home_yaw(w.other())) * Vec3::new(1.2, 0.0, 2.4);
                director.tour.push_back(Stop {
                    shot: Shot { id: 1, eye: k + away + Vec3::Y * 1.5, look: k + Vec3::Y * 0.9, fov: 0.7 },
                    hold: 9999.0,
                    caption: "Checkmate".into(),
                });
            }
        }
        m.ending += dt;
        if m.ending > 2.4 && !m.reported {
            m.reported = true;
            if m.mode == Mode::Tournament {
                if let Some(t) = bracket.0.as_mut() {
                    t.report(o.winner());
                }
            }
            ui.show(Screen::Over);
        }
        return;
    }
    // A short breath before the first move, then the clock runs.
    m.wait -= dt;
    if m.wait > 0.0 {
        return;
    }
    if m.clock.tick(turn, dt) {
        thinker.cancel();
        m.game.flag(turn);
        if ui.screen == Screen::Promote {
            m.promoting = None;
            ui.show(Screen::Play);
        }
        return;
    }
    if let Some(verdict) = thinker.poll() {
        if let Some((mv, _)) = verdict {
            if m.human_turn() {
                m.hint = Some(mv);
                m.wants_hint = false;
            } else {
                submit.write(Submit(mv));
            }
        }
        return;
    }
    if thinker.busy() || !director.tour.is_empty() && !m.clock.timed() && !m.human_turn() {
        return;
    }
    let seat = m.seats[turn.idx()];
    if let Seat::Cpu(level) = seat {
        let mut budget = level.think_seconds();
        if m.clock.timed() {
            budget = budget.min(m.clock.left[turn.idx()] / 30.0).max(0.03);
        }
        thinker.start(&m.game, level, seed(&real), budget);
    } else if m.wants_hint
        || (setup.hints && m.hint.is_none() && m.mode != Mode::Tournament)
    {
        thinker.start(&m.game, Level::Archon, 1, 0.8);
    }
}

fn markers(
    m: Res<Match>, stage: Res<Stage>, marks: Res<Marks>,
    mut q: Query<(&Marker, &mut Visibility, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let board = m.game.board();
    let moves = m.picked.map(|s| m.game.moves_from(s)).unwrap_or_default();
    let last = m.game.moves.last();
    let check = board.in_check(board.turn).then(|| board.king(board.turn));
    let quiet = !stage.busy();
    for (mark, mut vis, mut mat) in &mut q {
        let (s, top) = (mark.0 % 64, mark.0 >= 64);
        let want = if !quiet {
            None
        } else if top {
            if m.picked == Some(s) {
                Some(&marks.pick)
            } else if let Some(mv) = moves.iter().find(|x| x.to == s) {
                Some(if board.capture_square(*mv).is_some() { &marks.strike } else { &marks.go })
            } else if m.hint.is_some_and(|h| h.from == s || h.to == s) {
                Some(&marks.hint)
            } else {
                None
            }
        } else if m.cursor_on && m.cursor == s && m.human_turn() {
            Some(&marks.cursor)
        } else if check == Some(s) {
            Some(&marks.danger)
        } else if last.is_some_and(|l| l.from == s || l.to == s) {
            Some(&marks.last)
        } else {
            None
        };
        let show = if want.is_some() { Visibility::Visible } else { Visibility::Hidden };
        vis.set_if_neq(show);
        if let Some(w) = want.filter(|w| **w != mat.0) {
            mat.0 = w.clone();
        }
    }
}
