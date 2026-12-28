//! Menus and the in-game display. Every screen works with mouse, touch,
//! keyboard and controller.

use crate::camera::Director;
use crate::lessons::{Course, LESSONS};
use crate::play::{Begin, Bracket, Match, Mode, Setup, Submit, Wish};
use crate::sculpt::Skin;
use crate::sound::{Mixer, Play, Sfx};
use crate::stage::{Cinematics, Stage};
use crate::think::Thinker;
use bevy::prelude::*;
use bevy::ui::FocusPolicy;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};
use chess_core::ai::Level;
use chess_core::clock::CONTROLS;
use chess_core::tournament::Seat;
use chess_core::{Color as Side, Kind, Move};

pub const TITLE: &str = "Stonewake";

const BRONZE: Color = Color::srgb(0.72, 0.53, 0.29);
const GILT: Color = Color::srgb(0.96, 0.82, 0.55);
const BONE: Color = Color::srgb(0.87, 0.83, 0.75);
const ASH: Color = Color::srgb(0.58, 0.55, 0.5);
const INK: Color = Color::srgba(0.022, 0.024, 0.032, 0.86);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Title,
    Setup,
    Help,
    Play,
    Pause,
    Promote,
    Over,
}

#[derive(Resource)]
pub struct Ui {
    pub screen: Screen,
    dirty: bool,
    focus: usize,
    /// Frames since the screen changed; stops one press acting on two screens.
    age: u32,
}
impl Ui {
    pub fn show(&mut self, s: Screen) {
        if s != self.screen {
            self.focus = 0;
        }
        self.screen = s;
        self.dirty = true;
        self.age = 0;
    }
    pub fn fresh(&self) -> bool {
        self.age < 2
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Opt {
    Level,
    Side,
    Clock,
    Fights,
    Rival,
    Humans,
    Hints,
    Skin,
}
#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Act {
    Pick(Mode),
    Cycle(Opt),
    Start,
    Go(Screen),
    Promote(Kind),
    Wish(Wish),
    Rematch,
    NextRound,
    Sound,
    AutoCam,
    Picture,
    Fullscreen,
    Quit,
}
#[derive(Component)]
struct Order(usize);

#[derive(Resource)]
struct Fonts {
    body: Handle<Font>,
    bold: Handle<Font>,
    italic: Handle<Font>,
}

#[derive(Component)]
struct MenuRoot;
#[derive(Component)]
struct HudRoot;
#[derive(Component, Clone, Copy)]
enum Live {
    Name(Side),
    Clock(Side),
    Lost(Side),
    Log,
    LessonTitle,
    LessonText,
    Caption,
    Status,
    Hints,
}
/// True while the controller was the last thing used.
#[derive(Resource, Default)]
struct PadInHand(bool);
#[derive(Component)]
struct Plaque(Side);
#[derive(Component)]
struct Bar;
/// The tutorial panel.
#[derive(Component)]
struct Teach;
/// HUD panels that hide during fights.
#[derive(Component)]
struct Calm;

pub struct UiPlugin;
impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Ui { screen: Screen::Title, dirty: true, focus: 0, age: 0 })
            .insert_resource(UiScale(1.0))
            .init_resource::<PadInHand>()
            .add_systems(PreStartup, load_fonts)
            .add_systems(Startup, build_hud)
            .add_systems(
                Update,
                (scale, whose_hand, hotkeys, navigate, rebuild, restyle, hud, letterbox).chain(),
            );
    }
}

fn load_fonts(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    let mut add = |b: &[u8]| fonts.add(Font::try_from_bytes(b.to_vec()).expect("bundled font"));
    commands.insert_resource(Fonts {
        body: add(include_bytes!("../assets/fonts/LibertinusSerif-Regular.otf")),
        bold: add(include_bytes!("../assets/fonts/LibertinusSerif-Semibold.otf")),
        italic: add(include_bytes!("../assets/fonts/LibertinusSerif-Italic.otf")),
    });
}

fn whose_hand(
    mut hand: ResMut<PadInHand>, pads: Query<&Gamepad>, new: Query<(&Name, &Gamepad), Added<Gamepad>>,
    keys: Res<ButtonInput<KeyCode>>, mouse: Res<ButtonInput<MouseButton>>,
) {
    for (name, p) in &new {
        info!("controller: {name} (vendor {:04x?})", p.vendor_id());
    }
    if pads.iter().any(|p| p.get_just_pressed().next().is_some() || p.left_stick().length() > 0.5) {
        hand.0 = true;
    } else if keys.get_just_pressed().next().is_some() || mouse.get_just_pressed().next().is_some() {
        hand.0 = false;
    }
}

fn scale(window: Single<&Window, With<PrimaryWindow>>, mut s: ResMut<UiScale>) {
    let want = (window.height() / 800.0).min(window.width() / 1100.0).clamp(0.45, 3.0);
    if (s.0 - want).abs() > 0.01 {
        s.0 = want;
    }
}

fn text(f: &Handle<Font>, s: impl Into<String>, size: f32, c: Color) -> impl Bundle {
    (Text::new(s), TextFont { font: f.clone(), font_size: size, ..default() }, TextColor(c))
}

fn frame(node: Node) -> impl Bundle {
    (
        Node { border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(3)), ..node },
        BackgroundColor(INK),
        BorderColor::all(BRONZE.with_alpha(0.55)),
        BoxShadow::new(Color::srgba(0.0, 0.0, 0.0, 0.6), px(0), px(6), px(0), px(26)),
    )
}

fn option_text(o: Opt, s: &Setup) -> (&'static str, String) {
    match o {
        Opt::Level => ("Opponent", s.level.name().into()),
        Opt::Side => ("Your army", ["White", "Black", "Let fate decide"][s.side].into()),
        Opt::Clock => ("Clock", CONTROLS[s.control].name.into()),
        Opt::Fights => (
            "Fights",
            match s.fights {
                Cinematics::Full => "Full, with camera cuts",
                Cinematics::Brief => "Brief",
                Cinematics::Off => "Board view only",
            }
            .into(),
        ),
        Opt::Skin => ("Pieces", match s.skin {
            Skin::Stone => "Marble and basalt",
            Skin::Plate => "Light and dark plate armour",
        }
        .into()),
        Opt::Hints => ("Hints", if s.hints { "Every move" } else { "Only when asked" }.into()),
        Opt::Rival => ("Rival", if s.versus_cpu { "Computer" } else { "Second player" }.into()),
        Opt::Humans => ("Entrants", if s.humans == 1 { "One player" } else { "Two players" }.into()),
    }
}

fn cycle(o: Opt, s: &mut Setup, by: i32) {
    let turn = |i: usize, n: usize| (i as i32 + by).rem_euclid(n as i32) as usize;
    match o {
        Opt::Level => s.level = Level::ALL[turn(s.level as usize, 5)],
        Opt::Side => s.side = turn(s.side, 3),
        Opt::Clock => {
            s.control = turn(s.control, CONTROLS.len());
            if s.mode == Mode::Speed && s.control == 0 {
                s.control = if by > 0 { 1 } else { CONTROLS.len() - 1 };
            }
        }
        Opt::Fights => {
            let all = [Cinematics::Full, Cinematics::Brief, Cinematics::Off];
            s.fights = all[turn(all.iter().position(|x| *x == s.fights).unwrap(), 3)];
        }
        Opt::Skin => s.skin = if s.skin == Skin::Stone { Skin::Plate } else { Skin::Stone },
        Opt::Hints => s.hints = !s.hints,
        Opt::Rival => s.versus_cpu = !s.versus_cpu,
        Opt::Humans => s.humans = 3 - s.humans,
    }
}

fn rebuild(
    mut commands: Commands, mut ui: ResMut<Ui>, old: Query<Entity, With<MenuRoot>>,
    f: Res<Fonts>, setup: Res<Setup>, m: Option<Res<Match>>, bracket: Res<Bracket>,
    mixer: Res<Mixer>, director: Res<Director>,
) {
    ui.age += 1;
    if !ui.dirty {
        return;
    }
    ui.dirty = false;
    for e in &old {
        commands.entity(e).despawn();
    }
    if ui.screen == Screen::Play {
        return;
    }
    let mut items: Vec<(String, Act)> = vec![];
    let mut heading = String::new();
    let mut sub = String::new();
    let mut lines: Vec<String> = vec![];
    let mut table: Vec<(String, String)> = vec![];
    match ui.screen {
        Screen::Title => {
            heading = TITLE.into();
            sub = "Living chess in the drowned observatory".into();
            items = vec![
                ("Learn to play".into(), Act::Pick(Mode::Tutorial)),
                ("Challenge the statues".into(), Act::Pick(Mode::Solo)),
                ("Two players".into(), Act::Pick(Mode::Duel)),
                ("Speed chess".into(), Act::Pick(Mode::Speed)),
                ("Tournament".into(), Act::Pick(Mode::Tournament)),
                ("Watch an exhibition".into(), Act::Pick(Mode::Exhibition)),
                ("Controls".into(), Act::Go(Screen::Help)),
            ];
            if !cfg!(target_arch = "wasm32") {
                items.push(("Quit".into(), Act::Quit));
            }
        }
        Screen::Setup => {
            let (h, s, opts): (_, _, &[Opt]) = match setup.mode {
                Mode::Solo => (
                    "Challenge the statues", "One player against the computer",
                    &[Opt::Level, Opt::Side, Opt::Hints, Opt::Clock, Opt::Skin, Opt::Fights],
                ),
                Mode::Duel => (
                    "Two players", "Share the board; the camera swings round each turn",
                    &[Opt::Clock, Opt::Hints, Opt::Skin, Opt::Fights],
                ),
                Mode::Speed if setup.versus_cpu => (
                    "Speed chess", "The clock stops while statues move and fight",
                    &[Opt::Clock, Opt::Rival, Opt::Level, Opt::Side, Opt::Hints, Opt::Skin, Opt::Fights],
                ),
                Mode::Speed => (
                    "Speed chess", "The clock stops while statues move and fight",
                    &[Opt::Clock, Opt::Rival, Opt::Hints, Opt::Skin, Opt::Fights],
                ),
                Mode::Tournament => (
                    "Tournament", "Eight entrants, single elimination; draws are replayed",
                    &[Opt::Humans, Opt::Clock, Opt::Skin, Opt::Fights],
                ),
                // Lessons start straight away, without a set-up screen.
                Mode::Tutorial => ("Learn to play", "", &[]),
                Mode::Exhibition => (
                    "Exhibition", "The computer plays both armies",
                    &[Opt::Level, Opt::Clock, Opt::Skin, Opt::Fights],
                ),
            };
            heading = h.into();
            sub = s.into();
            items = opts.iter().map(|&o| (String::new(), Act::Cycle(o))).collect();
            items.push(("Begin".into(), Act::Start));
            items.push(("Back".into(), Act::Go(Screen::Title)));
        }
        Screen::Help => {
            heading = "Controls".into();
            table = [
                ("Choose and move", "Click, tap, or arrows + Enter", "Left stick or D-pad + A"),
                ("Cancel", "Backspace", "B"),
                ("Next movable piece", "Tab", "LB / RB"),
                ("Orbit and zoom", "Right-drag and wheel, or Q E R F", "Right stick and triggers"),
                ("Hint / take back", "H / U", "Y / X"),
                ("Skip a fight", "Click or Enter", "A"),
                ("Guided camera on or off", "C", "View"),
                ("Pause", "Esc", "Menu"),
            ]
            .iter()
            .map(|(a, b, c)| (a.to_string(), format!("{b}\n{c}")))
            .collect();
            let back = if m.is_some() { Screen::Pause } else { Screen::Title };
            items.push(("Back".into(), Act::Go(back)));
        }
        Screen::Pause => {
            heading = "Paused".into();
            let on = |b: bool| if b { "on" } else { "off" };
            items = vec![("Resume".into(), Act::Go(Screen::Play))];
            if let Some(m) = &m {
                let casual = matches!(m.mode, Mode::Solo | Mode::Duel | Mode::Speed);
                if casual {
                    items.push((String::new(), Act::Cycle(Opt::Hints)));
                }
                if casual && !m.clock.timed() {
                    items.push(("Take back a move".into(), Act::Wish(Wish::Undo)));
                }
                if (casual || m.mode == Mode::Tournament) && m.game.outcome.is_none() {
                    items.push(("Resign".into(), Act::Wish(Wish::Resign)));
                }
            }
            items.push((String::new(), Act::Cycle(Opt::Skin)));
            items.extend([
                (format!("Guided camera: {}", on(director.auto)), Act::AutoCam),
                (format!("Sound: {}", on(mixer.on)), Act::Sound),
                (format!("Picture: {}", if director.fast { "fast" } else { "rich" }), Act::Picture),
                ("Toggle full screen".into(), Act::Fullscreen),
                ("Controls".into(), Act::Go(Screen::Help)),
                ("Leave the match".into(), Act::Wish(Wish::Leave)),
            ]);
        }
        Screen::Promote => {
            heading = "Raise the fallen".into();
            sub = "Your pawn has crossed the board. What does it become?".into();
            items = [("Queen", Kind::Queen), ("Knight", Kind::Knight), ("Rook", Kind::Rook), ("Bishop", Kind::Bishop)]
                .map(|(n, k)| (n.to_string(), Act::Promote(k)))
                .to_vec();
        }
        Screen::Over => {
            let Some(m) = &m else { return };
            if m.mode == Mode::Tutorial {
                heading = "You are ready".into();
                sub = "Win by checkmate. If a player has no legal move but is not in check, it is a draw."
                    .into();
                items.push(("Challenge the statues".into(), Act::Pick(Mode::Solo)));
            } else if let Some(o) = m.game.outcome {
                heading = match o.winner() {
                    Some(w) if m.names[w.idx()] == "You" => "Victory".into(),
                    Some(w) => format!("{} wins", m.names[w.idx()]),
                    None => "Drawn".into(),
                };
                sub = match o.winner() {
                    Some(_) => format!("{} after {} moves", o.reason(), m.game.moves.len().div_ceil(2)),
                    None => o.reason().into(),
                };
            }
            if let Some(t) = &bracket.0 {
                for (i, r) in t.rounds.iter().enumerate() {
                    let names: Vec<_> = r.iter().map(|&e| t.entrants[e].name).collect();
                    let label = ["Quarter-finals", "Semi-finals", "Final", "Champion"][i];
                    let pairs: Vec<_> = names.chunks(2).map(|p| p.join("  v  ")).collect();
                    table.push((label.into(), pairs.join("\n")));
                }
                if t.current().is_some() {
                    let label = if t.replays > 0 {
                        "Replay with colours swapped".into()
                    } else {
                        format!("On to the {}", t.round_name().to_lowercase())
                    };
                    items.push((label, Act::NextRound));
                } else {
                    let champion = t.champion().map_or("", |c| t.entrants[c].name);
                    lines.push(format!("{champion} takes the crown"));
                    items.push(("New tournament".into(), Act::Rematch));
                }
            } else if m.mode != Mode::Tutorial {
                items.push(("Play again".into(), Act::Rematch));
            }
            items.push(("Return to the hall".into(), Act::Wish(Wish::Leave)));
        }
        Screen::Play => {}
    }

    let title = ui.screen == Screen::Title;
    let shade = if title { 0.0 } else { 0.35 };
    ui.focus = ui.focus.min(items.len().saturating_sub(1));
    commands
        .spawn((
            MenuRoot,
            GlobalZIndex(10),
            Node {
                width: percent(100),
                height: percent(100),
                position_type: PositionType::Absolute,
                align_items: AlignItems::Center,
                justify_content: if title { JustifyContent::FlexStart } else { JustifyContent::Center },
                padding: UiRect::left(px(if title { 84 } else { 0 })),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, shade)),
        ))
        .with_children(|root| {
            root.spawn(frame(Node {
                flex_direction: FlexDirection::Column,
                align_items: if title { AlignItems::FlexStart } else { AlignItems::Center },
                padding: UiRect::axes(px(44), px(34)),
                min_width: px(430),
                max_width: px(720),
                ..default()
            }))
            .with_children(|c| {
                c.spawn(text(&f.bold, heading, if title { 68.0 } else { 40.0 }, GILT));
                if !sub.is_empty() {
                    c.spawn(text(&f.italic, sub, 19.0, ASH));
                }
                c.spawn((
                    Node { height: px(1), width: percent(100), margin: UiRect::axes(px(0), px(18)), ..default() },
                    BackgroundColor(BRONZE.with_alpha(0.5)),
                ));
                for (a, b) in table {
                    c.spawn(Node {
                        width: px(560),
                        justify_content: JustifyContent::SpaceBetween,
                        margin: UiRect::bottom(px(9)),
                        column_gap: px(26),
                        ..default()
                    })
                    .with_children(|r| {
                        r.spawn(text(&f.bold, a, 18.0, GILT));
                        r.spawn((
                            text(&f.body, b, 17.0, BONE),
                            TextLayout::new_with_justify(Justify::Right),
                        ));
                    });
                }
                for l in lines {
                    c.spawn(text(&f.italic, l, 24.0, GILT));
                }
                for (i, (label, act)) in items.into_iter().enumerate() {
                    c.spawn((
                        Button,
                        act,
                        Order(i),
                        Node {
                            width: px(if title { 340 } else { 460 }),
                            height: px(44),
                            margin: UiRect::vertical(px(3)),
                            padding: UiRect::horizontal(px(18)),
                            align_items: AlignItems::Center,
                            justify_content: match act {
                                Act::Cycle(_) => JustifyContent::SpaceBetween,
                                _ if title => JustifyContent::FlexStart,
                                _ => JustifyContent::Center,
                            },
                            border: UiRect::left(px(3)),
                            ..default()
                        },
                        BorderColor::all(Color::NONE),
                        BackgroundColor(Color::NONE),
                    ))
                    .with_children(|b| {
                        if let Act::Cycle(o) = act {
                            let (name, value) = option_text(o, &setup);
                            b.spawn(text(&f.body, name, 20.0, ASH));
                            b.spawn(text(&f.bold, format!("‹  {value}  ›"), 20.0, BONE));
                        } else {
                            b.spawn(text(&f.bold, label, 22.0, BONE));
                        }
                    });
                }
            });
        });
}

fn restyle(
    ui: Res<Ui>, mut q: Query<(&Order, &mut BackgroundColor, &mut BorderColor, &Children)>,
    mut texts: Query<&mut TextColor>,
) {
    for (o, mut bg, mut border, kids) in &mut q {
        let on = o.0 == ui.focus;
        bg.set_if_neq(BackgroundColor(if on { BRONZE.with_alpha(0.2) } else { Color::NONE }));
        border.set_if_neq(BorderColor::all(if on { GILT } else { Color::NONE }));
        if let Some(mut c) = kids.last().and_then(|&k| texts.get_mut(k).ok()) {
            c.set_if_neq(TextColor(if on { GILT } else { BONE }));
        }
    }
}

fn hotkeys(
    mut ui: ResMut<Ui>, keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>,
    mut director: ResMut<Director>, mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut mixer: ResMut<Mixer>, m: Option<Res<Match>>,
) {
    if ui.fresh() {
        return;
    }
    let pad = |b| pads.iter().any(|p| p.just_pressed(b));
    if keys.just_pressed(KeyCode::F11) {
        toggle_fullscreen(&mut window);
    }
    if keys.just_pressed(KeyCode::KeyM) {
        mixer.on = !mixer.on;
    }
    if keys.just_pressed(KeyCode::KeyC) || pad(GamepadButton::Select) {
        director.auto = !director.auto;
        director.tour.clear();
    }
    let menu = keys.just_pressed(KeyCode::Escape) || pad(GamepadButton::Start);
    let back = keys.just_pressed(KeyCode::Escape) || pad(GamepadButton::East);
    match ui.screen {
        Screen::Play if menu => ui.show(Screen::Pause),
        Screen::Pause if menu || back => ui.show(Screen::Play),
        Screen::Setup if back => ui.show(Screen::Title),
        Screen::Help if back => ui.show(if m.is_some() { Screen::Pause } else { Screen::Title }),
        _ => {}
    }
}

fn toggle_fullscreen(w: &mut Window) {
    w.mode = match w.mode {
        WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
        _ => WindowMode::Windowed,
    };
}

#[allow(clippy::too_many_arguments)]
fn navigate(
    mut ui: ResMut<Ui>, keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>,
    buttons: Query<(&Order, &Act, &Interaction, Ref<Interaction>)>,
    (mut setup, mut mixer, mut director, mut bracket, mut m): (
        ResMut<Setup>, ResMut<Mixer>, ResMut<Director>, ResMut<Bracket>, Option<ResMut<Match>>,
    ),
    mut course: ResMut<Course>,
    (mut begin, mut submit, mut wish, mut sounds, mut exit): (
        MessageWriter<Begin>, MessageWriter<Submit>, MessageWriter<Wish>, MessageWriter<Play>,
        MessageWriter<AppExit>,
    ),
    mut window: Single<&mut Window, With<PrimaryWindow>>, time: Res<Time<Real>>,
    mut glide: Local<f32>, mut pointer: Local<Option<Vec2>>,
) {
    // The menu is rebuilt after each change; a mouse that merely rests on it
    // must not take the focus away from the keyboard or controller.
    let moved = *pointer != window.cursor_position();
    *pointer = window.cursor_position();
    director.blocked = ui.screen != Screen::Play;
    if ui.screen == Screen::Play || ui.fresh() {
        return;
    }
    let count = buttons.iter().count();
    if count == 0 {
        return;
    }
    let pad = |b| pads.iter().any(|p| p.just_pressed(b));
    *glide -= time.delta_secs();
    let stick = pads.iter().map(|p| p.left_stick()).fold(Vec2::ZERO, |a, b| a + b);
    let mut push = IVec2::ZERO;
    if stick.length() < 0.4 {
        *glide = 0.0;
    } else if stick.length() > 0.6 && *glide <= 0.0 {
        *glide = 0.24;
        push = if stick.x.abs() > stick.y.abs() {
            IVec2::new(stick.x.signum() as i32, 0)
        } else {
            IVec2::new(0, -stick.y.signum() as i32)
        };
    }
    let any = |k: KeyCode, b| (keys.just_pressed(k) || pad(b)) as i32;
    push.y += any(KeyCode::ArrowDown, GamepadButton::DPadDown)
        - any(KeyCode::ArrowUp, GamepadButton::DPadUp);
    push.x += any(KeyCode::ArrowRight, GamepadButton::DPadRight)
        - any(KeyCode::ArrowLeft, GamepadButton::DPadLeft);
    if push.y != 0 {
        ui.focus = (ui.focus as i32 + push.y).rem_euclid(count as i32) as usize;
        sounds.write(Play(Sfx::Click));
    }

    let mut fire = keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::Space)
        || pad(GamepadButton::South);
    for (o, _, now, changed) in &buttons {
        let touched = *now == Interaction::Pressed || (moved && *now == Interaction::Hovered);
        if changed.is_changed() && touched {
            ui.focus = o.0;
            fire |= *now == Interaction::Pressed;
        }
    }
    let Some(act) = buttons.iter().find(|b| b.0.0 == ui.focus).map(|b| *b.1) else { return };
    if let Act::Cycle(o) = act {
        let by = if push.x != 0 { push.x } else { fire as i32 };
        if by != 0 {
            cycle(o, &mut setup, by);
            sounds.write(Play(Sfx::Click));
            ui.dirty = true;
        }
        return;
    }
    if !fire {
        return;
    }
    sounds.write(Play(Sfx::Select));
    match act {
        Act::Pick(mode) => {
            setup.mode = mode;
            setup.control = if mode == Mode::Speed { 2 } else { 0 };
            if mode == Mode::Tutorial {
                course.at = 0;
                begin.write(Begin);
            } else {
                if m.is_some() {
                    // Coming from the end of the tutorial: clear the board first.
                    wish.write(Wish::Leave);
                }
                // Newcomers fresh from the lessons start gently, with hints on.
                if m.as_ref().is_some_and(|m| m.mode == Mode::Tutorial) {
                    setup.level = Level::Novice;
                    setup.hints = true;
                }
                ui.show(Screen::Setup);
            }
        }
        Act::Cycle(_) => {}
        Act::Start | Act::Rematch => {
            bracket.0 = None;
            begin.write(Begin);
        }
        Act::NextRound => {
            begin.write(Begin);
        }
        Act::Go(s) => ui.show(s),
        Act::Promote(k) => {
            if let Some(mv) = m.as_mut().and_then(|m| m.promoting.take()) {
                submit.write(Submit(Move { promo: Some(k), ..mv }));
            }
            ui.show(Screen::Play);
        }
        Act::Wish(w) => {
            wish.write(w);
            if w == Wish::Undo {
                ui.show(Screen::Play);
            }
        }
        Act::Sound => {
            mixer.on = !mixer.on;
            ui.dirty = true;
        }
        Act::AutoCam => {
            director.auto = !director.auto;
            ui.dirty = true;
        }
        Act::Picture => {
            director.fast = !director.fast;
            ui.dirty = true;
        }
        Act::Fullscreen => toggle_fullscreen(&mut window),
        Act::Quit => {
            exit.write(AppExit::Success);
        }
    }
}

fn build_hud(mut commands: Commands, f: Res<Fonts>) {
    commands
        .spawn((
            HudRoot,
            Node {
                width: percent(100),
                height: percent(100),
                position_type: PositionType::Absolute,
                ..default()
            },
            FocusPolicy::Pass,
            Visibility::Hidden,
        ))
        .with_children(|root| {
            for side in [Side::Black, Side::White] {
                let mut n = Node {
                    position_type: PositionType::Absolute,
                    left: px(26),
                    width: px(270),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::axes(px(18), px(12)),
                    ..default()
                };
                if side == Side::Black { n.top = px(26) } else { n.bottom = px(26) }
                root.spawn((frame(n), Plaque(side), Calm)).with_children(|c| {
                    c.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() })
                        .with_children(|r| {
                            r.spawn((text(&f.bold, "", 21.0, BONE), Live::Name(side)));
                            r.spawn((text(&f.bold, "", 26.0, GILT), Live::Clock(side)));
                        });
                    c.spawn((text(&f.body, "", 16.0, ASH), Live::Lost(side)));
                });
            }
            root.spawn((
                frame(Node {
                    position_type: PositionType::Absolute,
                    right: px(26),
                    top: px(26),
                    width: px(200),
                    min_height: px(60),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::axes(px(18), px(12)),
                    ..default()
                }),
                Calm,
            ))
            .with_children(|c| {
                c.spawn(text(&f.italic, "Chronicle", 18.0, BRONZE));
                c.spawn((text(&f.body, "", 17.0, BONE), Live::Log));
            });
            root.spawn((
                frame(Node {
                    position_type: PositionType::Absolute,
                    left: percent(50),
                    margin: UiRect::left(px(-340)),
                    top: px(24),
                    width: px(680),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::axes(px(28), px(18)),
                    row_gap: px(6),
                    ..default()
                }),
                Teach,
                Visibility::Hidden,
            ))
            .with_children(|c| {
                c.spawn((text(&f.bold, "", 25.0, GILT), Live::LessonTitle));
                c.spawn((text(&f.body, "", 19.0, BONE), Live::LessonText));
            });
            for top in [true, false] {
                root.spawn((
                    Bar,
                    GlobalZIndex(-1),
                    Node {
                        position_type: PositionType::Absolute,
                        width: percent(100),
                        height: percent(0),
                        top: if top { px(0) } else { auto() },
                        bottom: if top { auto() } else { px(0) },
                        ..default()
                    },
                    BackgroundColor(Color::BLACK),
                ));
            }
            root.spawn(Node {
                position_type: PositionType::Absolute,
                bottom: px(0),
                width: percent(100),
                padding: UiRect { top: px(34), bottom: px(20), ..default() },
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            })
            // A soft shade keeps the text readable over pale marble.
            .insert(BackgroundGradient::from(LinearGradient::to_top(vec![
                ColorStop::new(Color::BLACK.with_alpha(0.8), percent(0)),
                ColorStop::new(Color::BLACK.with_alpha(0.0), percent(100)),
            ])))
            .with_children(|c| {
                c.spawn((
                    text(&f.bold, "", 27.0, GILT),
                    TextShadow { offset: Vec2::splat(1.5), color: Color::BLACK },
                    Live::Caption,
                ));
                c.spawn((
                    text(&f.italic, "", 19.0, BONE),
                    TextShadow { offset: Vec2::splat(1.0), color: Color::BLACK },
                    Live::Status,
                ));
                c.spawn((
                    text(&f.body, "", 16.0, BONE),
                    TextShadow { offset: Vec2::splat(1.0), color: Color::BLACK },
                    Live::Hints,
                ));
            });
        });
}

/// A move a beginner can read, with its chess notation: "knight to c3  (Nc3)".
fn in_words(board: &chess_core::Board, mv: chess_core::Move) -> String {
    let san = board.san(mv);
    if board.castle_rook(mv).is_some() {
        return format!("castle, king to {}  ({san})", chess_core::sq_name(mv.to));
    }
    let name = |k: chess_core::Kind| format!("{k:?}").to_lowercase();
    let piece = board.at(mv.from).map_or(String::new(), |p| name(p.kind));
    let verb = if board.capture_square(mv).is_some() { "takes on" } else { "to" };
    let promo = mv.promo.map_or(String::new(), |k| format!(", becoming a {}", name(k)));
    format!("{piece} {verb} {}{promo}  ({san})", chess_core::sq_name(mv.to))
}

#[allow(clippy::type_complexity)]
fn hud(
    m: Option<Res<Match>>, director: Res<Director>, stage: Res<Stage>, thinker: Res<Thinker>,
    bracket: Res<Bracket>, hand: Res<PadInHand>, course: Res<Course>, ui: Res<Ui>,
    mut root: Single<&mut Visibility, (With<HudRoot>, Without<Calm>, Without<Teach>)>,
    mut calm: Query<&mut Visibility, (With<Calm>, Without<Teach>)>,
    mut teach: Single<&mut Visibility, With<Teach>>,
    mut texts: Query<(&Live, &mut Text, &mut TextColor)>,
    mut plaques: Query<(&Plaque, &mut BorderColor)>,
) {
    let Some(m) = m else {
        root.set_if_neq(Visibility::Hidden);
        return;
    };
    root.set_if_neq(Visibility::Inherited);
    let fight = director.fight.is_some();
    let lesson = m.mode == Mode::Tutorial;
    teach.set_if_neq(if lesson && !fight && ui.screen == Screen::Play {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    for mut v in &mut calm {
        v.set_if_neq(if fight || lesson { Visibility::Hidden } else { Visibility::Inherited });
    }
    let board = m.game.board();
    let turn = board.turn;
    for (p, mut b) in &mut plaques {
        let on = p.0 == turn && m.game.outcome.is_none();
        b.set_if_neq(BorderColor::all(if on { GILT } else { BRONZE.with_alpha(0.35) }));
    }
    let fallen = m.game.fallen();
    let points = |s: Side| fallen[s.idx()].iter().map(|k| k.points()).sum::<i32>();
    for (live, mut t, mut color) in &mut texts {
        let mut tint = None;
        let s = match live {
            Live::Name(s) => m.names[s.idx()].clone(),
            Live::Clock(s) => {
                if m.clock.timed() && m.clock.left[s.idx()] < 20.0 {
                    tint = Some(Color::srgb(1.0, 0.36, 0.22));
                } else {
                    tint = Some(GILT);
                }
                if m.clock.timed() { m.clock.text(*s) } else { String::new() }
            }
            Live::Lost(s) => {
                // Trophies: what this side has destroyed, and its lead in points.
                let foe = s.other();
                let won: String =
                    fallen[foe.idx()].iter().rev().map(|k| format!("{} ", k.letter())).collect();
                let lead = points(foe) - points(*s);
                let lead = if lead > 0 { format!(" +{lead}") } else { String::new() };
                if won.is_empty() { "No trophies yet".into() } else { format!("Slain  {won}{lead}") }
            }
            Live::Log => {
                let rows: Vec<String> = m
                    .game
                    .log
                    .chunks(2)
                    .enumerate()
                    .map(|(i, c)| format!("{}.  {}", i + 1, c.join("   ")))
                    .collect();
                rows[rows.len().saturating_sub(12)..].join("\n")
            }
            Live::LessonTitle => {
                format!("{} of {}  ·  {}", course.at + 1, LESSONS.len(), course.lesson().title)
            }
            Live::LessonText => {
                let l = course.lesson();
                if !m.game.moves.is_empty() {
                    "Well done.".into()
                } else if course.missed {
                    format!("Not quite. {}", l.nudge)
                } else {
                    l.text.into()
                }
            }
            Live::Caption if lesson => String::new(),
            Live::Status if lesson => String::new(),
            Live::Caption => match (&m.game.outcome, director.caption()) {
                _ if fight => String::new(),
                (_, Some(c)) => c.to_string(),
                _ if stage.busy() => String::new(),
                (None, None) if board.in_check(turn) => "Check".into(),
                _ => String::new(),
            },
            Live::Status => {
                if m.game.outcome.is_some() || stage.busy() {
                    String::new()
                } else if matches!(m.seats[turn.idx()], Seat::Cpu(_)) {
                    format!("{} is thinking", m.names[turn.idx()])
                } else if thinker.busy() {
                    "Consulting the orrery".into()
                } else {
                    let who = &m.names[turn.idx()];
                    let army = if turn == Side::White { "white" } else { "black" };
                    if let Some(h) = m.hint {
                        t.set_if_neq(Text(format!("Suggested move: {}", in_words(board, h))));
                        continue;
                    }
                    let whose = if who == "You" { "Your move".into() } else { format!("{who} to move, {army}") };
                    match &bracket.0 {
                        Some(t) => format!("{}  ·  {whose}", t.round_name()),
                        None => whose,
                    }
                }
            }
            Live::Hints => {
                let pad = hand.0;
                match (stage.fighting, m.human_turn() && !stage.busy() && m.game.outcome.is_none(), pad) {
                    (true, _, true) => "A  skip".into(),
                    (true, _, false) => "Click to skip".into(),
                    // Lessons move on by themselves, so there is nothing to take back.
                    (_, true, true) if lesson => "A choose    B cancel    Y hint    Menu pause".into(),
                    (_, true, false) if lesson => "Click a piece, then a square    H hint    Esc menu".into(),
                    (_, true, true) if m.clock.timed() => "A choose    B cancel    Y hint    RB next piece    Menu pause".into(),
                    (_, true, false) if m.clock.timed() => "Click a piece, then a square    H hint    Esc menu".into(),
                    (_, true, true) => "A choose    B cancel    Y hint    X take back    RB next piece    Menu pause".into(),
                    (_, true, false) => "Click a piece, then a square    H hint    U take back    Esc menu".into(),
                    _ => String::new(),
                }
            }
        };
        if t.0 != s {
            t.0 = s;
        }
        if let Some(c) = tint {
            color.set_if_neq(TextColor(c));
        }
    }
}

fn letterbox(director: Res<Director>, time: Res<Time>, mut q: Query<(&Bar, &mut Node)>) {
    let goal = if director.fight.is_some() { 10.0 } else { 0.0 };
    for (_, mut n) in &mut q {
        let Val::Percent(h) = n.height else { continue };
        if (h - goal).abs() > 0.02 {
            n.height = percent(h + (goal - h) * (1.0 - (-7.0 * time.delta_secs()).exp()));
        }
    }
}
