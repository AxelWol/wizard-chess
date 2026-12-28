//! Performs moves on the board: marching, leaping, castling, and the capture
//! fights with their choreography, dismemberment and camera shots.

use crate::camera::{Director, Shot};
use crate::fx::{Burst, Cooling, Debris, Fx, Pace, Rng};
use crate::hall::{StoneMat, livery, square_pos, stone_material};
use crate::sculpt::Joint::{self, *};
use crate::sculpt::{Skin, skeleton};
use crate::sound::{Play, Sfx};
use crate::statues::{Field, Library, Pose, Statue, home_yaw, spawn_statue};
use bevy::input::gamepad::{GamepadRumbleIntensity, GamepadRumbleRequest};
use bevy::prelude::*;
use chess_core::{Color as Side, Kind, Sq};
use std::f32::consts::PI;
use std::time::Duration;

#[derive(Clone, Copy)]
enum Ev {
    /// Blow lands at this height: sparks, shake, rumble.
    Hit(f32),
    /// The joint is hacked off; velocity is (toward victim, up, sideways).
    Sever(Joint, Vec3),
    Shatter,
    Slow(f32, f32),
    Whoosh,
    Thud,
    /// First or second heavy blow on armour: the plate buckles but holds.
    Dent(u8, f32),
    /// The victim strikes back and the attacker's armour turns the blow.
    Glance(f32),
}

struct Script {
    /// Gap between the fighters.
    reach: f32,
    len: f32,
    attacker: Vec<(f32, Pose)>,
    victim: Vec<(f32, Pose)>,
    events: Vec<(f32, Ev)>,
}

fn p() -> Pose {
    Pose::default()
}

/// Shared victim poses. The victim's +z faces its attacker.
fn reel(x: f32, twist: f32) -> Pose {
    p().lean(-x * 0.5, 0.0, twist * 0.2)
        .off(0.0, 0.0, -x * 0.25)
        .j(Torso, -x * 0.5, twist, twist * 0.3)
        .j(Head, -x * 0.8, -twist * 0.8, 0.0)
        .j(ShoulderL, -x, 0.0, x * 0.9)
        .j(ShoulderR, -x * 0.7, 0.0, -x * 0.9)
}
fn kneel(k: Kind, bow: f32) -> Pose {
    let base = match k {
        Kind::Bishop | Kind::Queen => p().off(0.0, -0.16, 0.0).lean(bow * 0.25, 0.0, 0.0),
        Kind::Knight => p().off(0.0, -0.22, 0.0).lean(0.42, 0.0, 0.0).j(ElbowL, 1.7, 0.0, 0.0)
            .j(ElbowR, 1.7, 0.0, 0.0),
        _ => {
            let drop = skeleton(k).pivot(LegL).y * 0.52;
            p().off(0.0, -drop, 0.05).j(LegL, 1.35, 0.0, 0.0).j(LegR, 1.35, 0.0, 0.0)
        }
    };
    base.j(Torso, bow, 0.0, 0.0).j(Head, bow * 0.9, 0.0, 0.0)
}
fn guard(k: Kind) -> Pose {
    match k {
        Kind::Knight => p().j(Head, -0.35, 0.0, 0.0).lean(-0.06, 0.0, 0.0),
        _ => p().j(Torso, -0.05, 0.3, 0.0).j(ShoulderL, -0.7, -0.2, 0.0).j(ShoulderR, -0.4, 0.0, 0.0),
    }
}

fn script(a: Kind, v: Kind) -> Script {
    use Ev::*;
    let up = |x, y, z| Vec3::new(x, y, z);
    let neck = skeleton(v).height * 0.76;
    let belly = skeleton(v).height * 0.45;
    match a {
        // Spear through the belly, wrenched out; then the kneeling victim is beheaded.
        Kind::Pawn => {
            let couch = p().j(Torso, 0.05, -0.5, 0.0).j(ShoulderR, 0.7, 0.0, 0.0)
                .j(ElbowR, 0.8, 0.0, 0.0).j(ShoulderL, -0.5, 0.0, 0.0).off(0.0, -0.03, -0.12);
            let thrust = p().j(Torso, 0.35, 0.35, 0.0).j(ShoulderR, -0.8, 0.0, 0.0)
                .j(ElbowR, 1.95, 0.0, 0.0).off(0.0, -0.06, 0.24).j(LegL, -0.5, 0.0, 0.0)
                .j(LegR, 0.5, 0.0, 0.0);
            let twist = p().j(Torso, 0.4, 0.15, 0.2).j(ShoulderR, -0.75, 0.0, 0.2)
                .j(ElbowR, 1.95, 0.0, 0.0).off(0.0, -0.06, 0.27).j(LegL, -0.5, 0.0, 0.0)
                .j(LegR, 0.5, 0.0, 0.0);
            let raise = p().j(Torso, -0.3, -0.35, 0.0).j(ShoulderR, -1.9, 0.0, 0.0)
                .j(ElbowR, -0.2, 0.0, 0.0).j(ShoulderL, -0.6, 0.0, 0.4).off(0.0, 0.0, -0.02);
            let chop = p().j(Torso, 0.65, 0.3, 0.0).j(ShoulderR, 0.35, 0.0, 0.0)
                .j(ElbowR, 1.1, 0.0, 0.0).off(0.0, -0.05, 0.1).j(LegL, -0.4, 0.0, 0.0);
            let bash = p().j(Torso, 0.3, -0.7, 0.0).j(ShoulderL, -1.3, 0.0, 0.0)
                .j(ElbowL, 0.9, 0.0, 0.0).off(0.0, 0.0, 0.34).j(LegR, 0.5, 0.0, 0.0);
            Script {
                reach: 0.98,
                len: 4.6,
                attacker: vec![
                    (0.0, p()), (0.55, couch), (0.75, thrust), (1.2, twist), (1.45, thrust),
                    (1.7, couch), (2.3, raise), (2.5, raise), (2.68, chop), (3.0, chop),
                    (3.4, bash.off(0.0, 0.0, 0.0)), (3.6, bash), (3.9, bash), (4.6, p()),
                ],
                victim: vec![
                    (0.0, guard(v)), (0.72, guard(v)), (0.85, reel(-0.7, 0.1)),
                    (1.2, reel(-0.8, 0.3)), (1.6, reel(-0.3, 0.0)), (2.1, kneel(v, 0.35)),
                    (2.65, kneel(v, 0.55)), (2.85, kneel(v, -0.1)), (3.6, kneel(v, -0.2)),
                ],
                events: vec![
                    (0.6, Whoosh), (0.75, Hit(belly)), (1.2, Hit(belly)), (2.1, Thud),
                    (2.52, Whoosh), (2.6, Slow(0.28, 0.55)), (2.66, Hit(neck * 0.75)),
                    (2.67, Sever(Head, up(0.5, 2.3, 0.9))), (3.58, Hit(belly * 0.8)), (3.6, Shatter),
                ],
            }
        }
        // Rears and kicks an arm off, gores with the brow blade, then stamps the wreck flat.
        Kind::Knight => {
            let rear = p().lean(-0.85, 0.0, 0.0).off(0.0, 0.3, -0.12).j(Head, 0.5, 0.0, 0.0)
                .j(ShoulderL, -0.9, 0.0, 0.0).j(ShoulderR, -0.5, 0.0, 0.0)
                .j(ElbowL, 1.5, 0.0, 0.0).j(ElbowR, 1.3, 0.0, 0.0).j(LegL, 0.6, 0.0, 0.0)
                .j(LegR, 0.6, 0.0, 0.0);
            let kick = p().lean(-0.6, 0.0, 0.0).off(0.0, 0.24, 0.12).j(Head, 0.4, 0.0, 0.0)
                .j(ShoulderL, -1.5, 0.0, 0.0).j(ShoulderR, -1.2, 0.0, 0.0)
                .j(ElbowL, 0.1, 0.0, 0.0).j(ElbowR, 0.2, 0.0, 0.0).j(LegL, 0.4, 0.0, 0.0)
                .j(LegR, 0.4, 0.0, 0.0);
            let dip = p().j(Head, 0.75, 0.0, 0.0).off(0.0, -0.05, -0.2);
            let gore = p().j(Head, 0.15, 0.0, 0.15).off(0.0, 0.0, 0.16).lean(-0.1, 0.0, 0.0);
            let toss = p().j(Head, -0.6, 0.2, 0.3).off(0.0, 0.0, 0.1).lean(-0.2, 0.0, 0.0);
            let stamp = p().lean(0.12, 0.0, 0.0).off(0.0, -0.04, 0.26).j(Head, 0.5, 0.0, 0.0);
            Script {
                reach: 0.98,
                len: 4.7,
                attacker: vec![
                    (0.0, p()), (0.55, rear), (0.78, kick), (0.95, kick), (1.3, p()), (1.6, dip),
                    (1.85, gore), (2.2, toss), (2.7, p()), (3.15, rear), (3.35, rear),
                    (3.55, stamp), (3.9, stamp), (4.7, p()),
                ],
                victim: vec![
                    (0.0, guard(v)), (0.76, guard(v)), (0.95, reel(0.7, 0.6)), (1.5, reel(0.2, 0.2)),
                    (1.84, reel(0.1, 0.0)), (2.0, reel(-0.6, 0.1)),
                    (2.25, reel(0.9, -0.5).off(0.0, 0.22, -0.2)), (2.7, kneel(v, 0.3)),
                    (3.5, kneel(v, -0.35)),
                ],
                events: vec![
                    (0.5, Whoosh), (0.77, Hit(neck * 0.8)),
                    (0.79, Sever(ShoulderL, up(1.8, 1.9, 1.4))), (1.3, Thud), (1.84, Hit(belly)),
                    (2.12, Slow(0.35, 0.4)), (2.18, Sever(Head, up(-0.4, 2.9, 1.0))), (2.7, Thud),
                    (3.4, Whoosh), (3.55, Hit(belly * 0.5)), (3.56, Shatter),
                ],
            }
        }
        // Glaive low, glaive high, and the staff driven through what is left.
        Kind::Bishop => {
            let low = p().j(Torso, 0.3, -1.0, 0.0).j(ShoulderR, 0.2, 0.0, 0.0)
                .j(ElbowR, 1.35, 0.0, 0.0);
            let swept = p().j(Torso, 0.35, 1.0, 0.0).j(ShoulderR, 0.1, 0.0, 0.0)
                .j(ElbowR, 1.4, 0.0, 0.0).j(ShoulderL, -0.4, 0.0, 0.8);
            let high = p().j(Torso, -0.1, 1.2, 0.0).j(ShoulderR, -1.2, 0.0, 0.0)
                .j(ElbowR, 1.1, 0.0, 0.0);
            let reap = p().j(Torso, 0.15, -0.9, 0.0).j(ShoulderR, -1.0, 0.0, 0.0)
                .j(ElbowR, 2.3, 0.0, 0.0).off(0.0, 0.0, 0.08);
            let lift = p().j(Torso, -0.25, 0.0, 0.0).j(ShoulderR, -1.7, 0.0, 0.0)
                .j(ElbowR, 1.6, 0.0, 0.0).j(ShoulderL, -1.7, 0.0, 0.0).off(0.0, 0.05, 0.0);
            let slam = p().j(Torso, 0.5, 0.0, 0.0).j(ShoulderR, -0.3, 0.0, 0.0)
                .j(ElbowR, 1.5, 0.0, 0.0).j(ShoulderL, -0.4, 0.0, 0.0).off(0.0, -0.04, 0.14);
            Script {
                reach: 1.05,
                len: 4.5,
                attacker: vec![
                    (0.0, p()), (0.5, low), (0.75, swept), (1.2, high), (1.75, high), (1.95, reap),
                    (2.4, reap), (2.95, lift), (3.2, lift), (3.38, slam), (3.8, slam), (4.5, p()),
                ],
                victim: vec![
                    (0.0, guard(v)), (0.64, guard(v)), (0.85, reel(-0.5, 0.7)),
                    (1.2, kneel(v, 0.25)), (1.85, kneel(v, 0.1)), (2.05, kneel(v, -0.35)),
                    (3.35, kneel(v, -0.1)),
                ],
                events: vec![
                    (0.55, Whoosh), (0.66, Hit(0.3)), (0.67, Sever(ElbowR, up(0.8, 1.6, 1.8))),
                    (1.2, Thud), (1.77, Whoosh), (1.8, Slow(0.25, 0.55)), (1.86, Hit(neck * 0.8)),
                    (1.87, Sever(Head, up(0.3, 2.0, -1.9))), (3.25, Whoosh), (3.38, Hit(belly)),
                    (3.4, Shatter),
                ],
            }
        }
        // A punch, an arm torn from its socket, and two fists brought down together.
        Kind::Rook => {
            let cock = p().j(Torso, 0.0, -0.8, 0.0).j(ShoulderR, 0.8, 0.0, 0.0)
                .j(ElbowR, -0.7, 0.0, 0.0);
            let punch = p().j(Torso, 0.25, 0.8, 0.0).j(ShoulderR, -1.5, 0.0, 0.0)
                .j(ElbowR, 0.4, 0.0, 0.0).off(0.0, 0.0, 0.12);
            let grab = p().j(Torso, 0.2, -0.5, 0.0).j(ShoulderL, -1.4, -0.1, 0.0)
                .j(ElbowL, 0.3, 0.0, 0.0).off(0.0, 0.0, 0.14);
            let tear = p().j(Torso, -0.2, 1.1, 0.0).j(ShoulderL, -1.1, 0.7, 0.3)
                .j(ElbowL, -0.5, 0.0, 0.0);
            let heave = p().j(Torso, -0.4, 0.0, 0.0).j(ShoulderL, -2.7, 0.0, -0.3)
                .j(ShoulderR, -2.7, 0.0, 0.3).j(ElbowL, -0.3, 0.0, 0.0).j(ElbowR, -0.3, 0.0, 0.0);
            let crush = p().j(Torso, 0.75, 0.0, 0.0).j(ShoulderL, -0.95, 0.0, -0.3)
                .j(ShoulderR, -0.95, 0.0, 0.3).j(ElbowL, 0.7, 0.0, 0.0).j(ElbowR, 0.7, 0.0, 0.0)
                .off(0.0, -0.03, 0.16);
            Script {
                reach: 0.8,
                len: 4.8,
                attacker: vec![
                    (0.0, p()), (0.6, cock), (0.8, punch), (1.1, punch), (1.5, grab), (1.8, grab),
                    (2.05, tear), (2.5, tear), (3.1, heave), (3.45, heave), (3.62, crush),
                    (4.1, crush), (4.8, p()),
                ],
                victim: vec![
                    (0.0, guard(v)), (0.76, guard(v)), (0.92, reel(1.0, 0.4)),
                    (1.4, reel(0.3, 0.2)), (1.8, reel(-0.3, -0.4)), (2.1, reel(0.5, 0.9)),
                    (2.6, kneel(v, 0.4)), (3.5, kneel(v, -0.3)), (3.62, kneel(v, 0.5)),
                ],
                events: vec![
                    (0.62, Whoosh), (0.78, Hit(neck)), (1.55, Hit(belly * 1.3)),
                    (1.84, Slow(0.4, 0.35)), (1.92, Sever(ShoulderR, up(-0.9, 2.0, -2.2))),
                    (2.6, Thud), (3.47, Whoosh), (3.55, Slow(0.25, 0.45)), (3.6, Hit(neck * 0.7)),
                    (3.6, Sever(Head, up(1.3, 1.3, 1.0))), (3.63, Shatter),
                ],
            }
        }
        // Both arms, one after the other, then crossed blades close on the neck.
        Kind::Queen => {
            let open = p().j(ShoulderL, -1.5, 0.5, 0.5).j(ShoulderR, -1.5, -0.5, -0.5)
                .j(Torso, -0.1, -0.5, 0.0);
            let cut_r = p().j(Torso, 0.25, 0.9, 0.0).j(ShoulderR, 0.1, 0.0, 0.0)
                .j(ElbowR, 1.0, 0.0, 0.0).j(ShoulderL, -1.6, 0.4, 0.5).off(0.0, 0.0, 0.1);
            let cut_l = p().j(Torso, 0.25, -0.9, 0.0).j(ShoulderL, 0.1, 0.0, 0.0)
                .j(ElbowL, 1.0, 0.0, 0.0).j(ShoulderR, 0.3, -0.4, -0.5).off(0.0, 0.0, 0.14);
            let spread = p().j(ShoulderL, -0.9, 0.9, 0.0).j(ShoulderR, -0.9, -0.9, 0.0)
                .j(ElbowL, 1.7, 0.0, 0.0).j(ElbowR, 1.7, 0.0, 0.0).j(Torso, -0.1, 0.0, 0.0);
            let scissor = p().j(ShoulderL, -1.0, -0.6, 0.0).j(ShoulderR, -1.0, 0.6, 0.0)
                .j(ElbowL, 1.9, 0.0, 0.0).j(ElbowR, 1.9, 0.0, 0.0).j(Torso, 0.2, 0.0, 0.0)
                .off(0.0, 0.0, 0.14);
            let sneer = p().j(Torso, -0.12, 0.5, 0.0).j(Head, -0.2, -0.3, 0.0)
                .j(ShoulderR, -0.2, 0.0, -0.4);
            let finish = p().j(Torso, 0.4, 0.8, 0.0).j(ShoulderR, -0.2, 0.0, 0.0)
                .j(ElbowR, 1.5, 0.0, 0.0).off(0.0, 0.0, 0.2);
            Script {
                reach: 0.85,
                len: 4.6,
                attacker: vec![
                    (0.0, p()), (0.4, open), (0.62, cut_r), (0.9, cut_r), (1.12, cut_l),
                    (1.4, cut_l), (1.9, spread), (2.25, spread), (2.42, scissor), (2.8, scissor),
                    (3.2, sneer), (3.45, sneer), (3.62, finish), (3.9, finish), (4.6, p()),
                ],
                victim: vec![
                    (0.0, guard(v)), (0.55, guard(v)), (0.7, reel(0.4, 0.7)), (1.0, reel(0.3, 0.3)),
                    (1.2, reel(0.5, -0.8)), (1.75, kneel(v, 0.2)), (2.35, kneel(v, -0.25)),
                    (2.6, kneel(v, 0.1)), (3.6, kneel(v, -0.15)),
                ],
                events: vec![
                    (0.45, Whoosh), (0.55, Hit(neck * 0.85)),
                    (0.56, Sever(ShoulderL, up(0.7, 2.0, 1.7))), (0.95, Whoosh),
                    (1.05, Hit(neck * 0.85)), (1.06, Sever(ShoulderR, up(0.7, 1.8, -1.7))),
                    (1.75, Thud), (2.28, Whoosh), (2.3, Slow(0.22, 0.6)), (2.38, Hit(neck * 0.8)),
                    (2.39, Sever(Head, up(0.1, 2.7, 0.3))), (3.5, Whoosh), (3.58, Hit(belly)),
                    (3.6, Shatter),
                ],
            }
        }
        // An execution: disarm, force to the knees, one unhurried overhead stroke.
        Kind::King => {
            let wind = p().j(Torso, -0.1, -0.9, 0.0).j(ShoulderR, -1.1, -0.3, -0.3);
            let cut = p().j(Torso, 0.3, 0.9, 0.0).j(ShoulderR, 0.1, 0.0, 0.0)
                .j(ElbowR, 1.1, 0.0, 0.0).off(0.0, 0.0, 0.08);
            let shove = p().j(Torso, 0.2, -0.5, 0.0).j(ShoulderL, -1.4, 0.0, 0.0)
                .j(ElbowL, 0.2, 0.0, 0.0).off(0.0, 0.0, 0.15).j(LegR, 0.35, 0.0, 0.0);
            let doom = p().j(Torso, -0.3, 0.0, 0.0).j(ShoulderR, -2.2, 0.3, 0.0)
                .j(ShoulderL, -2.2, -0.3, 0.0).j(ElbowR, -0.2, 0.0, 0.0).j(Head, 0.3, 0.0, 0.0);
            let fall = p().j(Torso, 0.8, 0.0, 0.0).j(ShoulderR, -0.1, 0.3, 0.0)
                .j(ShoulderL, -0.5, -0.4, 0.0).j(ElbowR, 1.2, 0.0, 0.0).off(0.0, -0.05, 0.16)
                .j(LegL, -0.4, 0.0, 0.0).j(LegR, 0.3, 0.0, 0.0);
            Script {
                reach: 0.98,
                len: 4.9,
                attacker: vec![
                    (0.0, p()), (0.55, wind), (0.8, cut), (1.15, cut), (1.5, shove), (1.75, shove),
                    (2.4, doom), (3.15, doom), (3.32, fall), (4.0, fall), (4.9, p()),
                ],
                victim: vec![
                    (0.0, guard(v)), (0.7, guard(v)), (0.88, reel(0.6, 0.7)), (1.45, reel(0.1, 0.0)),
                    (1.6, reel(0.8, 0.0)), (2.1, kneel(v, 0.3)), (3.2, kneel(v, 0.65)),
                    (3.35, kneel(v, 0.8)),
                ],
                events: vec![
                    (0.62, Whoosh), (0.72, Hit(neck * 0.85)),
                    (0.73, Sever(ShoulderL, up(0.6, 2.1, 1.9))), (1.5, Hit(neck * 0.7)), (2.1, Thud),
                    (3.17, Whoosh), (3.2, Slow(0.2, 0.7)), (3.27, Hit(neck * 0.7)),
                    (3.27, Sever(Head, up(0.7, 1.7, 0.8))), (3.31, Shatter),
                ],
            }
        }
    }
}

/// Fights in plate armour. The strokes are the ones the attacker knows from
/// `script`, regrouped: two blows that dent, an answer from the victim, a third
/// that tears an arm away and a last one that bursts the suit open.
fn duel(a: Kind, v: Kind) -> Script {
    use Ev::*;
    let known = script(a, v);
    let at = |t: f32| sample(&known.attacker, t);
    let swap = |q: Pose| {
        let mut m = q;
        for (l, r) in [(ShoulderL, ShoulderR), (ElbowL, ElbowR), (LegL, LegR)] {
            m.rot.swap(l as usize, r as usize);
        }
        for r in &mut m.rot {
            *r *= Vec3::new(1.0, -1.0, -1.0);
        }
        m.lean *= Vec3::new(1.0, -1.0, -1.0);
        m
    };
    // Wind-up and landing of each blow, as moments in the known fight.
    let blows: [(Pose, Pose); 4] = match a {
        Kind::Pawn => [(at(0.55), at(0.75)), (at(2.5), at(2.68)), (at(3.4), at(3.6)), (at(1.7), at(1.2))],
        Kind::Knight => [(at(0.55), at(0.78)), (at(1.6), at(1.85)), (at(1.6), at(2.2)), (at(3.35), at(3.55))],
        Kind::Bishop => [(at(0.5), at(0.75)), (at(1.75), at(1.95)), (at(0.75), at(0.5)), (at(3.2), at(3.38))],
        Kind::Rook => [
            (at(0.6), at(0.8)), (swap(at(0.6)), swap(at(0.8))), (at(1.8), at(2.05)), (at(3.45), at(3.62)),
        ],
        Kind::Queen => [(at(0.4), at(0.62)), (at(0.62), at(1.12)), (at(2.25), at(2.42)), (at(3.45), at(3.62))],
        Kind::King => [(at(0.55), at(0.8)), (at(0.8), at(0.55)), (at(1.15), at(1.5)), (at(3.15), at(3.32))],
    };
    let height = skeleton(v).height;
    let (chest, neck) = (height * 0.58, height * 0.76);
    let (swing_back, answer) = if v == Kind::Knight {
        (p().j(Head, 0.75, 0.0, 0.0).off(0.0, -0.05, -0.15), p().j(Head, 0.0, 0.0, 0.2).off(0.0, 0.0, 0.14))
    } else {
        (
            p().j(Torso, -0.1, -0.7, 0.0).j(ShoulderR, -1.3, 0.0, -0.2).j(ShoulderL, -0.5, 0.0, 0.0),
            p().j(Torso, 0.3, 0.7, 0.0).j(ShoulderR, -0.5, 0.0, 0.0).j(ElbowR, 0.6, 0.0, 0.0)
                .off(0.0, 0.0, 0.14),
        )
    };
    let flinch = p().lean(-0.14, 0.0, 0.0).off(0.0, 0.0, -0.1).j(ShoulderL, -0.8, 0.0, 0.3)
        .j(Head, -0.2, 0.25, 0.0);

    let mut attacker = vec![(0.0, p())];
    let mut victim = vec![(0.0, guard(v))];
    let mut events = vec![];
    let mut t = 0.0;
    for (i, (wind, land)) in blows.into_iter().enumerate() {
        let last = i == 3;
        let ready = t + if last { 0.8 } else { 0.45 };
        let lift = ready + if last { 0.3 } else { 0.06 };
        let hit = lift + 0.18;
        attacker.extend([(ready, wind), (lift, wind), (hit, land), (hit + 0.28, land)]);
        victim.push((hit - 0.03, victim.last().unwrap().1));
        events.push((lift, Whoosh));
        t = hit + 0.28;
        match i {
            0 => {
                events.push((hit - 0.02, Dent(1, chest)));
                victim.extend([(hit + 0.14, reel(0.45, 0.35)), (t + 0.1, reel(0.15, 0.1))]);
                // The victim is still in one piece and answers.
                victim.extend([(t + 0.45, swing_back), (t + 0.62, answer), (t + 0.8, answer)]);
                victim.push((t + 1.15, guard(v)));
                events.extend([(t + 0.46, Whoosh), (t + 0.6, Glance(chest))]);
                attacker.extend([(t + 0.55, p()), (t + 0.7, flinch), (t + 0.95, flinch)]);
                t += 1.0;
            }
            1 => {
                events.push((hit - 0.02, Dent(2, chest)));
                victim.extend([(hit + 0.14, reel(0.8, -0.6)), (t + 0.25, reel(0.4, -0.3))]);
            }
            2 => {
                let side = if a == Kind::Rook { ShoulderR } else { ShoulderL };
                let out = if side == ShoulderL { 1.7 } else { -1.7 };
                events.push((hit - 0.02, Hit(chest)));
                events.push((hit - 0.01, Sever(side, Vec3::new(0.7, 2.0, out))));
                events.push((t + 0.5, Thud));
                victim.extend([(hit + 0.14, reel(0.6, 0.8)), (t + 0.5, kneel(v, 0.3))]);
            }
            _ => {
                events.push((lift + 0.06, Slow(0.22, 0.65)));
                events.push((hit - 0.03, Hit(neck * 0.75)));
                events.push((hit - 0.03, Sever(Head, Vec3::new(0.6, 2.4, 0.7))));
                events.push((hit + 0.02, Shatter));
                victim.push((hit + 0.2, kneel(v, -0.2)));
                attacker.push((hit + 0.75, land));
            }
        }
    }
    let len = t + 1.2;
    attacker.push((len, p()));
    Script { reach: known.reach, len, attacker, victim, events }
}

fn sample(track: &[(f32, Pose)], t: f32) -> Pose {
    let i = track.partition_point(|k| k.0 <= t);
    if i == 0 {
        return track[0].1;
    }
    if i == track.len() {
        return track[i - 1].1;
    }
    let (a, b) = (&track[i - 1], &track[i]);
    let u = (t - a.0) / (b.0 - a.0);
    // Short segments are blows, so they accelerate; long ones ease in and out.
    let u = if b.0 - a.0 < 0.26 { u * u } else { u * u * (3.0 - 2.0 * u) };
    a.1.mix(&b.1, u)
}

fn stride(k: Kind, dist: f32) -> Pose {
    let s = (dist * 7.5).sin();
    let c = (dist * 7.5).cos();
    match k {
        Kind::Bishop | Kind::Queen => p().lean(0.06, 0.0, s * 0.025).off(0.0, c.abs() * 0.012, 0.0)
            .j(ShoulderL, s * 0.12, 0.0, 0.0),
        Kind::Rook => p().lean(0.03, 0.0, s * 0.07).off(0.0, c.abs() * 0.025, 0.0)
            .j(LegL, s * 0.5, 0.0, 0.0).j(LegR, -s * 0.5, 0.0, 0.0)
            .j(ShoulderL, -s * 0.35, 0.0, 0.0).j(ShoulderR, s * 0.35, 0.0, 0.0),
        _ => p().lean(0.05, 0.0, s * 0.02).off(0.0, c.abs() * 0.02 - 0.01, 0.0)
            .j(LegL, s * 0.55, 0.0, 0.0).j(LegR, -s * 0.55, 0.0, 0.0)
            .j(ShoulderL, -s * 0.25, 0.0, 0.0),
    }
}
fn gallop(u: f32) -> Pose {
    let lift = (u * PI).sin();
    let pitch = -(u * PI).cos() * 0.4 * lift.powf(0.5);
    p().lean(pitch, 0.0, 0.0)
        .j(ShoulderL, -1.1 * lift, 0.0, 0.0).j(ShoulderR, -0.9 * lift, 0.0, 0.0)
        .j(ElbowL, 1.3 * lift * (1.0 - u), 0.0, 0.0).j(ElbowR, 1.5 * lift * (1.0 - u), 0.0, 0.0)
        .j(LegL, 0.8 * lift, 0.0, 0.0).j(LegR, 0.7 * lift, 0.0, 0.0)
        .j(Head, -0.25 * lift, 0.0, 0.0)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Cinematics {
    #[default]
    Full,
    Brief,
    Off,
}

/// What the board should show for one chess move.
#[derive(Clone, Debug)]
pub struct Order {
    pub from: Sq,
    pub to: Sq,
    pub victim: Option<Sq>,
    pub castle: Option<(Sq, Sq)>,
    pub promo: Option<Kind>,
}

struct Performance {
    order: Order,
    mover: Entity,
    kind: Kind,
    side: Side,
    skin: Skin,
    foe: Option<(Entity, Kind)>,
    script: Option<Script>,
    dir: Vec3,
    t: f32,
    march: f32,
    next: usize,
    /// Wounds still pouring: height, sideways offset, time left.
    wounds: Vec<(f32, f32, f32)>,
    slow: (f32, f32),
    shattered: bool,
    steps: i32,
    /// Seconds left of the close-up on a fresh dent.
    close: f32,
}

#[derive(Resource, Default)]
pub struct Stage {
    act: Option<Performance>,
    pub style: Cinematics,
    pub fighting: bool,
}
impl Stage {
    pub fn busy(&self) -> bool {
        self.act.is_some()
    }
    pub fn clear(&mut self) {
        self.act = None;
        self.fighting = false;
    }
    pub fn begin(&mut self, order: Order, field: &Field, statues: &Query<&mut Statue>) {
        let Some(&mover) = field.at.get(&order.from) else { return };
        let Ok(s) = statues.get(mover) else { return };
        let foe = order
            .victim
            .and_then(|v| field.at.get(&v))
            .and_then(|&e| statues.get(e).ok().map(|s| (e, s.kind)));
        let goal = square_pos(order.victim.unwrap_or(order.to));
        let way = goal - square_pos(order.from);
        let script = foe.map(|(_, k)| match s.skin {
            Skin::Stone => script(s.kind, k),
            Skin::Plate => duel(s.kind, k),
        });
        let dist = way.length() - script.as_ref().map_or(0.0, |s| s.reach);
        let speed = if self.style == Cinematics::Full { 2.6 } else { 5.0 };
        self.act = Some(Performance {
            kind: s.kind,
            side: s.side,
            skin: s.skin,
            mover,
            foe,
            script,
            dir: way.normalize_or(Vec3::Z),
            t: 0.0,
            march: (dist.max(0.0) / speed).clamp(0.45, 2.2),
            next: 0,
            wounds: vec![],
            slow: (1.0, 0.0),
            shattered: false,
            steps: 0,
            close: 0.0,
            order,
        });
    }
}

/// Sent when a move has finished playing out.
#[derive(Message)]
pub struct Curtain;
/// Skips the current performance.
#[derive(Message)]
pub struct Skip;

pub struct StagePlugin;
impl Plugin for StagePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Stage>()
            .add_message::<Curtain>()
            .add_message::<Skip>()
            .add_systems(Update, perform);
    }
}

const SETTLE: f32 = 0.75;

#[allow(clippy::too_many_arguments)]
fn perform(
    mut commands: Commands, time: Res<Time>, mut stage: ResMut<Stage>, mut field: ResMut<Field>,
    lib: Res<Library>, mut statues: Query<&mut Statue>, mut roots: Query<&mut Transform>,
    globals: Query<&GlobalTransform>,
    (mut pace, mut rng, mut cooling, mut director): (
        ResMut<Pace>, ResMut<Rng>, ResMut<Cooling>, ResMut<Director>,
    ),
    mut mats: ResMut<Assets<StoneMat>>,
    (mut bursts, mut sounds, mut rumble, mut curtain, mut skips): (
        MessageWriter<Burst>, MessageWriter<Play>, MessageWriter<GamepadRumbleRequest>,
        MessageWriter<Curtain>, MessageReader<Skip>,
    ),
    pads: Query<Entity, With<Gamepad>>,
) {
    let skip = skips.read().count() > 0;
    let style = stage.style;
    let Some(a) = stage.act.as_mut() else {
        pace.0 = 1.0;
        return;
    };
    let real = time.delta_secs().min(0.05);
    a.slow.1 -= real;
    a.close -= real;
    let tempo = match style {
        Cinematics::Full => 1.0,
        Cinematics::Brief => 1.9,
        Cinematics::Off => 4.0,
    };
    let slow = if a.slow.1 > 0.0 && style == Cinematics::Full { a.slow.0 } else { 1.0 };
    pace.0 = slow * if style == Cinematics::Full { 1.0 } else { 1.5 };
    a.t += real * slow * tempo;

    let fight = a.script.as_ref().map_or(0.0, |s| s.len);
    let total = a.march + if a.script.is_some() { fight + SETTLE } else { 0.0 };
    if skip {
        a.t = total;
    }
    let start = square_pos(a.order.from);
    let end = square_pos(a.order.to);
    let stand = a.script.as_ref().map_or(end, |s| {
        square_pos(a.order.victim.unwrap()) - a.dir * s.reach
    });
    let yaw = a.dir.x.atan2(a.dir.z);
    let home = home_yaw(a.side);
    let (toward, turned) = (Quat::from_rotation_y(yaw), Quat::from_rotation_y(home));

    // --- Attacker (or the marching piece) ---
    let u = (a.t / a.march).clamp(0.0, 1.0);
    let ease = u * u * (3.0 - 2.0 * u);
    let ft = a.t - a.march;
    let mut pose;
    let (mut pos, mut rot);
    if ft < 0.0 || a.script.is_none() {
        pos = start.lerp(stand, ease);
        let facing = (a.t * 5.0).min(1.0);
        rot = turned.slerp(toward, facing);
        if a.kind == Kind::Knight {
            pos.y = (u * PI).sin() * 0.75;
            pose = gallop(u);
        } else {
            let gone = start.distance(pos);
            pose = p().mix(&stride(a.kind, gone), (u * 6.0).min((1.0 - u) * 6.0).min(1.0));
            let step = (gone * 7.5 / PI) as i32;
            if step > a.steps {
                a.steps = step;
                sounds.write(Play(Sfx::Step));
                bursts.write(dust(pos, 2, 0.16));
            }
        }
        if a.script.is_none() && u > 0.7 {
            rot = toward.slerp(turned, (u - 0.7) / 0.3);
        }
        if a.t == 0.0 || a.steps == 0 {
            a.steps = 1;
            sounds.write(Play(Sfx::Grind));
        }
    } else if ft < fight {
        pos = stand;
        rot = toward;
        pose = sample(&a.script.as_ref().unwrap().attacker, ft);
    } else {
        let k = ((ft - fight) / SETTLE).clamp(0.0, 1.0);
        pos = stand.lerp(end, k * k * (3.0 - 2.0 * k));
        rot = toward.slerp(turned, k);
        pose = stride(a.kind, stand.distance(pos)).mix(&p(), k);
    }
    if a.t >= total {
        pos = end;
        rot = turned;
        pose = p();
    }
    if let Ok(mut t) = roots.get_mut(a.mover) {
        t.translation = pos;
        t.rotation = rot;
    }
    if let Ok(mut s) = statues.get_mut(a.mover) {
        s.pose = pose;
    }

    // --- Rook in castling ---
    if let Some((rf, rt)) = a.order.castle {
        if let Some(&e) = field.at.get(&rf) {
            if let Ok(mut t) = roots.get_mut(e) {
                let k = if a.t >= total { 1.0 } else { ease };
                t.translation = square_pos(rf).lerp(square_pos(rt), k);
                // Swing around behind the king instead of through him.
                t.translation.z += (k * PI).sin() * 0.55 * if a.side == Side::White { 1.0 } else { -1.0 };
            }
            if let Ok(mut s) = statues.get_mut(e) {
                s.pose = p().mix(&stride(Kind::Rook, ease * 3.0), (ease * PI).sin());
            }
        }
    }

    // --- Victim and events ---
    if let (Some((foe, foe_kind)), Some(script)) = (a.foe, a.script.as_ref()) {
        let ground = square_pos(a.order.victim.unwrap());
        let side = Vec3::Y.cross(a.dir);
        let foe_side = a.side.other();
        let blood = if foe_side == Side::White { Fx::Spirit } else { Fx::Ember };
        if !a.shattered {
            let away = Quat::from_rotation_y(yaw + PI);
            let turn = ((a.t - a.march + 0.5) / 0.45).clamp(0.0, 1.0);
            if let Ok(mut t) = roots.get_mut(foe) {
                t.rotation = Quat::from_rotation_y(home_yaw(foe_side)).slerp(away, turn);
            }
            if let Ok(mut s) = statues.get_mut(foe) {
                s.pose = if ft < 0.0 { p().mix(&guard(foe_kind), turn) } else {
                    sample(&script.victim, ft)
                };
            }
        }
        while let Some(&(at, ev)) = script.events.get(a.next).filter(|e| e.0 <= ft) {
            let _ = at;
            a.next += 1;
            let mut shake = |amount: f32, dir: &mut Director| {
                dir.shake = dir.shake.max(amount);
                for e in &pads {
                    rumble.write(GamepadRumbleRequest::Add {
                        duration: Duration::from_millis(140 + (amount * 300.0) as u64),
                        intensity: GamepadRumbleIntensity {
                            strong_motor: amount.min(1.0),
                            weak_motor: (amount * 0.6).min(1.0),
                        },
                        gamepad: e,
                    });
                }
            };
            match ev {
                Ev::Hit(h) => {
                    let at = ground - a.dir * 0.16 + Vec3::Y * h;
                    bursts.write(Burst {
                        kind: Fx::Ember, at, dir: -a.dir * 0.4 + Vec3::Y * 0.5, spread: 1.0,
                        speed: 2.8, count: 60, size: 0.011,
                    });
                    bursts.write(Burst {
                        kind: blood, at, dir: a.dir * 0.5 + Vec3::Y * 0.4, spread: 0.7,
                        speed: 2.2, count: 50, size: 0.015,
                    });
                    bursts.write(dust(at, 5, 0.2));
                    sounds.write(Play(if a.skin == Skin::Plate { Sfx::Clang } else { Sfx::Clash }));
                    shake(0.35, &mut director);
                }
                Ev::Sever(joint, v) => {
                    let Ok(mut s) = statues.get_mut(foe) else { continue };
                    // Losing an elbow takes the forearm; losing a shoulder takes both.
                    let Some(limb) = s.joints[joint as usize].take() else { continue };
                    if joint == ShoulderL { s.joints[ElbowL as usize] = None; }
                    if joint == ShoulderR { s.joints[ElbowR as usize] = None; }
                    let world = globals.get(limb).map(|g| g.compute_transform()).unwrap_or_default();
                    commands.entity(limb).remove::<ChildOf>().insert((
                        world,
                        Debris {
                            vel: a.dir * v.x + Vec3::Y * v.y + side * v.z,
                            spin: rng.vec() * 8.0,
                            age: 0.0,
                            life: 5.5,
                            rest: if joint == Head { 0.1 } else { 0.06 },
                        },
                    ));
                    let local = skeleton(foe_kind).pivot(joint);
                    a.wounds.push((local.y, local.x, 1.5));
                    bursts.write(Burst {
                        kind: blood, at: world.translation, dir: Vec3::Y + a.dir * 0.3,
                        spread: 0.6, speed: 2.8, count: 120, size: 0.016,
                    });
                    sounds.write(Play(if a.skin == Skin::Plate { Sfx::Rend } else { Sfx::Sever }));
                    shake(0.5, &mut director);
                }
                Ev::Shatter => {
                    a.shattered = true;
                    a.wounds.clear();
                    shatter(
                        &mut commands, &lib, &mut mats, &mut cooling, &mut rng, foe, foe_kind,
                        foe_side, ground, a.dir, &statues, &globals,
                    );
                    if let Some(v) = a.order.victim {
                        field.at.remove(&v);
                    }
                    bursts.write(dust(ground + Vec3::Y * 0.4, 34, 0.5));
                    bursts.write(Burst {
                        kind: blood, at: ground + Vec3::Y * 0.5, dir: Vec3::Y * 0.7 + a.dir * 0.4,
                        spread: 1.0, speed: 3.6, count: 220, size: 0.017,
                    });
                    sounds.write(Play(if a.skin == Skin::Plate { Sfx::Collapse } else { Sfx::Shatter }));
                    shake(1.0, &mut director);
                }
                Ev::Dent(n, h) => {
                    a.close = 0.75;
                    if let Ok(s) = statues.get(foe) {
                        let dents = &lib.meshes(a.skin, foe_kind).dents;
                        let mut beat = |joint: Joint, i: usize| {
                            if let (Some(e), Some(m)) = (s.joints[joint as usize], dents.get(i)) {
                                commands.entity(e).insert(Mesh3d(m.clone()));
                            }
                        };
                        beat(Torso, n as usize - 1);
                        if n > 1 {
                            beat(Head, 2);
                        }
                    }
                    let at = ground - a.dir * 0.2 + Vec3::Y * h;
                    bursts.write(Burst {
                        kind: Fx::Ember, at, dir: -a.dir * 0.5 + Vec3::Y * 0.4, spread: 1.1,
                        speed: 3.4, count: 110, size: 0.011,
                    });
                    sounds.write(Play(Sfx::Clang));
                    shake(0.3 + 0.15 * n as f32, &mut director);
                }
                Ev::Glance(h) => {
                    bursts.write(Burst {
                        kind: Fx::Ember, at: stand + a.dir * 0.2 + Vec3::Y * h,
                        dir: Vec3::Y * 0.8 + side * 0.5, spread: 0.7, speed: 2.4, count: 45,
                        size: 0.009,
                    });
                    sounds.write(Play(Sfx::Clang));
                    shake(0.2, &mut director);
                }
                Ev::Slow(f, d) => a.slow = (f, d),
                Ev::Whoosh => { sounds.write(Play(Sfx::Whoosh)); }
                Ev::Thud => {
                    sounds.write(Play(Sfx::Step));
                    bursts.write(dust(ground, 9, 0.3));
                    shake(0.2, &mut director);
                }
            }
        }
        // Stumps pour molten light until the statue breaks.
        let twist = Quat::from_rotation_y(yaw + PI);
        for w in &mut a.wounds {
            w.2 -= real * slow;
            if w.2 > 0.0 && rng.unit() < 0.8 {
                let drop = statues.get(foe).map(|s| s.pose.off.y).unwrap_or(0.0);
                bursts.write(Burst {
                    kind: blood,
                    at: ground + twist * Vec3::new(w.1, 0.0, 0.0) + Vec3::Y * (w.0 + drop),
                    dir: Vec3::Y * 0.8 + side * w.1.signum() * (w.1.abs() > 0.01) as u32 as f32 * 0.5,
                    spread: 0.3, speed: 1.9, count: 6, size: 0.014,
                });
            }
        }
        if style != Cinematics::Off && a.t > a.march - 0.5 && ft < fight - 0.3 {
            director.fight = Some(if a.close > 0.0 && style == Cinematics::Full {
                let side = if side.dot(ground) > 0.0 { side } else { -side };
                let h = skeleton(foe_kind).height;
                Shot {
                    id: 110 + (ft > fight * 0.4) as u32,
                    // Aim a little behind the victim, because the blow throws it back.
                    eye: ground - a.dir * 0.95 + side * 1.45 + Vec3::Y * h * 0.8,
                    look: ground + a.dir * 0.14 + Vec3::Y * h * 0.55,
                    fov: 0.72,
                }
            } else {
                fight_shot(ft, fight, stand, ground, a.dir, side, a.kind, foe_kind)
            });
        } else {
            director.fight = None;
        }
    }

    let fighting = a.script.is_some();
    if a.t >= total {
        // Finish the bookkeeping: who stands where now.
        let order = a.order.clone();
        let (mover, side) = (a.mover, a.side);
        let promo = order.promo;
        field.at.remove(&order.from);
        if let Some((rf, rt)) = order.castle {
            if let Some(e) = field.at.remove(&rf) {
                if let Ok(mut s) = statues.get_mut(e) {
                    s.pose = p();
                }
                field.at.insert(rt, e);
            }
        }
        let mut stands = mover;
        if let Some(kind) = promo {
            commands.entity(mover).despawn();
            stands = spawn_statue(&mut commands, &lib, kind, side, end);
            bursts.write(Burst {
                kind: if side == Side::White { Fx::Spirit } else { Fx::Ember },
                at: end + Vec3::Y * 0.2, dir: Vec3::Y * 1.4, spread: 0.6, speed: 2.6, count: 160,
                size: 0.045,
            });
            sounds.write(Play(Sfx::Bell));
        }
        field.at.insert(order.to, stands);
        director.fight = None;
        pace.0 = 1.0;
        sounds.write(Play(Sfx::Step));
        stage.act = None;
        stage.fighting = false;
        curtain.write(Curtain);
    } else {
        stage.fighting = fighting;
    }
}

fn dust(at: Vec3, count: u32, size: f32) -> Burst {
    Burst { kind: Fx::Dust, at, dir: Vec3::Y * 0.35, spread: 0.9, speed: 0.8, count, size }
}

#[allow(clippy::too_many_arguments)]
fn shatter(
    commands: &mut Commands, lib: &Library, mats: &mut Assets<StoneMat>, cooling: &mut Cooling,
    rng: &mut Rng, foe: Entity, kind: Kind, side: Side, ground: Vec3, dir: Vec3,
    statues: &Query<&mut Statue>, globals: &Query<&GlobalTransform>,
) {
    let Ok(s) = statues.get(foe) else { return };
    let skin = s.skin;
    let mut broken = livery(skin, side);
    broken.state.w = 1.0;
    let hot = mats.add(stone_material(broken));
    cooling.0.push((hot.clone(), 1.5));
    let torso = s.joints[Torso as usize]
        .and_then(|e| globals.get(e).ok())
        .map(|g| g.compute_transform())
        .unwrap_or(Transform::from_translation(ground));
    for (mesh, centre) in &lib.meshes(skin, kind).fragments {
        let out = torso.rotation * *centre;
        let vel = out.normalize_or(Vec3::Y) * (0.9 + rng.unit() * 1.5)
            + dir * (0.5 + rng.unit())
            + Vec3::Y * (0.9 + rng.unit() * 1.5);
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(hot.clone()),
            Transform::from_translation(torso.translation + out).with_rotation(torso.rotation),
            Debris { vel, spin: rng.vec() * 7.0, age: 0.0, life: 5.0, rest: 0.07 },
        ));
    }
    // Limbs still attached fall away whole.
    for j in [Head, ShoulderL, ShoulderR, LegL, LegR] {
        let Some(e) = s.joints[j as usize] else { continue };
        let Ok(g) = globals.get(e) else { continue };
        commands.entity(e).remove::<ChildOf>().insert((
            g.compute_transform(),
            Debris {
                vel: dir * rng.unit() + rng.vec() * 0.9 + Vec3::Y * 1.2,
                spin: rng.vec() * 5.0,
                age: 0.0,
                life: 5.0,
                rest: 0.07,
            },
        ));
    }
    for _ in 0..34 {
        let i = (rng.unit() * 4.99) as usize;
        let size = 0.018 + rng.unit() * 0.05;
        // Splinters of plate are flat, chips of stone are not.
        let flat = if skin == Skin::Plate { 0.22 } else { 1.0 };
        let vel = rng.vec() * 2.0 + dir * 0.9 + Vec3::Y * 2.0;
        let at = ground + Vec3::Y * (0.2 + rng.unit() * 0.7) + rng.vec() * 0.12;
        commands.spawn((
            Mesh3d(lib.pebbles[i].clone()),
            MeshMaterial3d(lib.material(skin, side).clone()),
            Transform::from_translation(at).with_scale(Vec3::new(size, size * flat, size)),
            Debris { vel, spin: rng.vec() * 14.0, age: 0.0, life: 4.5, rest: size * 0.5 },
        ));
    }
    commands.entity(foe).despawn();
}

/// Cuts between four angles; positions are relative to the line of attack.
#[allow(clippy::too_many_arguments)]
fn fight_shot(
    ft: f32, len: f32, stand: Vec3, foe: Vec3, dir: Vec3, side: Vec3, ak: Kind, vk: Kind,
) -> Shot {
    let mid = (stand + foe) * 0.5;
    let (ha, hv) = (skeleton(ak).height, skeleton(vk).height);
    let tall = ha.max(hv);
    // Stay on whichever side has more open board in front of the lens.
    let side = if side.dot(mid) > 0.0 { side } else { -side };
    let u = (ft / len).clamp(-0.2, 1.0);
    let at = |d: f32, s: f32, h: f32| mid + dir * d + side * s + Vec3::Y * h;
    let (id, eye, look, fov) = if u < 0.24 {
        (0, at(-0.2 + ft * 0.12, 3.0, tall * 0.62), mid + Vec3::Y * tall * 0.5, 0.72)
    } else if u < 0.46 {
        // Over the attacker's shoulder.
        (1, at(-1.75, 1.05, ha * 1.08), foe + Vec3::Y * hv * 0.55, 0.68)
    } else if u < 0.68 {
        // From the floor, looking up at the killing stroke.
        (2, at(1.2, 1.7 - ft * 0.05, 0.2), mid + Vec3::Y * tall * 0.52, 0.85)
    } else {
        (3, at(-0.1 - (ft - len * 0.68) * 0.15, 2.7, tall * 0.8), mid + Vec3::Y * tall * 0.3, 0.75)
    };
    Shot { id: 100 + id, eye, look, fov }
}
