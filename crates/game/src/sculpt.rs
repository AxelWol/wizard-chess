//! Statues are sculpted in code as signed distance fields and turned into
//! meshes at start-up. Working with solids means each limb is a closed shape
//! that can be posed or severed, and torsos can be split into real fragments.
//!
//! Vertex data consumed by `stone.wgsl`:
//! * `UV_0`, `UV_1.x`: position in the part's own space, so veins stick to it
//! * `UV_1.y`: seed that varies the pattern between parts
//! * `COLOR`: ambient occlusion, edge wear, metal trim mask, ember mask

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use chess_core::Kind;

mod armour;

/// What the armies are made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
pub enum Skin {
    #[default]
    Stone,
    Plate,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Joint {
    Torso,
    Head,
    ShoulderL,
    ElbowL,
    ShoulderR,
    ElbowR,
    LegL,
    LegR,
}

impl Joint {
    pub const ALL: [Joint; 8] = [
        Joint::Torso,
        Joint::Head,
        Joint::ShoulderL,
        Joint::ElbowL,
        Joint::ShoulderR,
        Joint::ElbowR,
        Joint::LegL,
        Joint::LegR,
    ];
    pub fn parent(self) -> Option<Joint> {
        match self {
            Joint::Torso | Joint::LegL | Joint::LegR => None,
            Joint::Head | Joint::ShoulderL | Joint::ShoulderR => Some(Joint::Torso),
            Joint::ElbowL => Some(Joint::ShoulderL),
            Joint::ElbowR => Some(Joint::ShoulderR),
        }
    }
}

const STONE: f32 = 0.0;
const TRIM: f32 = 1.0;
const EMBER: f32 = 2.0;
/// Bare metal where a blade has cut through the finish.
const SCRAPE: f32 = 3.0;

/// Distance plus material.
#[derive(Clone, Copy)]
struct S {
    d: f32,
    m: f32,
}
fn st(d: f32) -> S {
    S { d, m: STONE }
}
fn tr(d: f32) -> S {
    S { d, m: TRIM }
}
impl S {
    fn or(self, o: S) -> S {
        if self.d < o.d { self } else { o }
    }
    /// Union with a soft fillet of size `k`.
    fn melt(self, o: S, k: f32) -> S {
        let h = (k - (self.d - o.d).abs()).max(0.0) / k;
        S { d: self.d.min(o.d) - h * h * k * 0.25, m: self.or(o).m }
    }
    fn carve(self, d: f32, m: f32) -> S {
        if -d > self.d { S { d: -d, m } } else { self }
    }
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}
fn ball(p: Vec3, c: Vec3, r: f32) -> f32 {
    p.distance(c) - r
}
fn ell(p: Vec3, c: Vec3, r: Vec3) -> f32 {
    let q = p - c;
    let k0 = (q / r).length();
    let k1 = (q / (r * r)).length();
    if k1 < 1e-6 { -r.min_element() } else { k0 * (k0 - 1.0) / k1 }
}
/// Capsule whose radius tapers from `ra` to `rb`.
fn limb(p: Vec3, a: Vec3, b: Vec3, ra: f32, rb: f32) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    p.distance(a + ab * t) - (ra + (rb - ra) * t)
}
fn slab(p: Vec3, c: Vec3, h: Vec3, r: f32) -> f32 {
    let q = (p - c).abs() - h + Vec3::splat(r);
    q.max(Vec3::ZERO).length() + q.max_element().min(0.0) - r
}
/// Vertical cone frustum between heights `y0` and `y1`.
fn cone(p: Vec3, y0: f32, y1: f32, r0: f32, r1: f32) -> f32 {
    let t = ((p.y - y0) / (y1 - y0)).clamp(0.0, 1.0);
    let radial = p.xz().length() - (r0 + (r1 - r0) * t);
    let slope = ((r1 - r0) / (y1 - y0)).abs();
    (radial / (1.0 + slope * slope).sqrt()).max((p.y - y1).max(y0 - p.y))
}
fn hoop(p: Vec3, y: f32, big: f32, small: f32) -> f32 {
    Vec2::new(p.xz().length() - big, p.y - y).length() - small
}
/// Repeats space `n` times around the vertical axis.
fn around(p: Vec3, n: f32) -> Vec3 {
    let step = std::f32::consts::TAU / n;
    let a = p.x.atan2(p.z);
    let a = a - step * (a / step).round();
    let r = p.xz().length();
    v(r * a.sin(), p.y, r * a.cos())
}
fn blade(p: Vec3, a: Vec3, b: Vec3, wide: Vec3, w: f32, t: f32) -> f32 {
    let ab = b - a;
    let along = (p - a).dot(ab) / ab.length_squared();
    let u = along.clamp(0.0, 1.0);
    let q = p - (a + ab * u);
    let taper = (1.0 - u).powf(0.45).max(0.02);
    let n = ab.normalize().cross(wide);
    // Diamond cross-section gives crisp, light-catching edges.
    let d = q.dot(wide).abs() / (w * taper) + q.dot(n).abs() / t - 1.0;
    (d * t * 0.7).max((-along * ab.length()).max((along - 1.0) * ab.length()))
}

/// Joint positions on the figure's left (+x); the right side is mirrored.
#[derive(Clone, Copy)]
pub struct Skeleton {
    hip: Vec3,
    waist: f32,
    neck: Vec3,
    shoulder: Vec3,
    elbow: Vec3,
    hand: Vec3,
    pub height: f32,
}

pub fn skeleton(k: Kind) -> Skeleton {
    let s = |hip, waist, neck, shoulder, elbow, hand, height| Skeleton {
        hip, waist, neck, shoulder, elbow, hand, height,
    };
    match k {
        Kind::Pawn => s(
            v(0.075, 0.36, 0.0), 0.38, v(0.0, 0.73, 0.0),
            v(0.17, 0.66, 0.0), v(0.21, 0.5, -0.02), v(0.17, 0.5, 0.15), 1.0,
        ),
        Kind::Rook => s(
            v(0.13, 0.3, 0.0), 0.3, v(0.0, 0.97, 0.0),
            v(0.3, 0.84, 0.0), v(0.37, 0.62, 0.0), v(0.34, 0.44, 0.12), 1.3,
        ),
        Kind::Knight => s(
            v(0.12, 0.64, -0.24), 0.68, v(0.0, 0.8, 0.22),
            v(0.11, 0.62, 0.2), v(0.115, 0.36, 0.21), v(0.115, 0.04, 0.2), 1.4,
        ),
        Kind::Bishop => s(
            v(0.0, 0.5, 0.0), 0.54, v(0.0, 1.04, 0.01),
            v(0.17, 0.95, 0.0), v(0.22, 0.75, -0.03), v(0.17, 0.75, 0.16), 1.55,
        ),
        Kind::Queen => s(
            v(0.0, 0.6, 0.0), 0.64, v(0.0, 1.13, 0.0),
            v(0.15, 1.05, 0.0), v(0.21, 0.86, -0.03), v(0.23, 0.82, 0.14), 1.6,
        ),
        Kind::King => s(
            v(0.1, 0.5, 0.0), 0.52, v(0.0, 1.18, 0.0),
            v(0.23, 1.07, 0.0), v(0.3, 0.84, -0.02), v(0.24, 0.8, 0.18), 1.75,
        ),
    }
}

impl Skeleton {
    pub fn pivot(&self, j: Joint) -> Vec3 {
        let flip = |p: Vec3| v(-p.x, p.y, p.z);
        match j {
            Joint::Torso => v(0.0, self.waist, 0.0),
            Joint::Head => self.neck,
            Joint::ShoulderL => self.shoulder,
            Joint::ElbowL => self.elbow,
            Joint::ShoulderR => flip(self.shoulder),
            Joint::ElbowR => flip(self.elbow),
            Joint::LegL => self.hip,
            Joint::LegR => flip(self.hip),
        }
    }
}

/// Tapered plate-armour limb with a cuff at the lower end.
fn plate(p: Vec3, a: Vec3, b: Vec3, r: f32) -> S {
    let cuff = a.lerp(b, 0.82);
    st(limb(p, a, b, r, r * 0.78) - lames(p, a, b, 4.0) * r * 0.13)
        .or(tr(limb(p, cuff, b, r * 0.95, r * 1.08)))
}
/// Overlapping bands: a sawtooth along the limb, 0..1.
fn lames(p: Vec3, a: Vec3, b: Vec3, n: f32) -> f32 {
    let ab = b - a;
    (((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 0.999) * n).fract()
}
fn fist(p: Vec3, c: Vec3, r: f32) -> S {
    let knuckles = (0..3)
        .map(|i| ball(p, c + v(0.0, (i as f32 - 1.0) * r * 0.6, r * 0.55), r * 0.42))
        .fold(f32::MAX, f32::min);
    st(ball(p, c, r * 0.85)).melt(st(knuckles), r * 0.3)
}

fn sample(skin: Skin, k: Kind, j: Joint, p: Vec3) -> S {
    let s = skeleton(k);
    let sided = matches!(j, Joint::ShoulderL | Joint::ElbowL | Joint::LegL);
    // Mirror right-hand parts onto the left so limbs are modelled once.
    let q = if sided || matches!(j, Joint::Torso | Joint::Head) { p } else { v(-p.x, p.y, p.z) };
    if skin == Skin::Plate {
        return armour::suit(k, j, q, s);
    }
    match k {
        Kind::Pawn => footman(j, q, s),
        Kind::Rook => bastion(j, q, s),
        Kind::Knight => destrier(j, q, s),
        Kind::Bishop => prelate(j, q, s),
        Kind::Queen => queen(j, q, s),
        Kind::King => king(j, q, s),
    }
}

/// Pawn: a kettle-helmed levy with a boar spear and round shield.
fn footman(j: Joint, p: Vec3, s: Skeleton) -> S {
    let m = v(p.x.abs(), p.y, p.z);
    match j {
        Joint::Torso => {
            let body = limb(p, v(0.0, 0.42, 0.0), v(0.0, 0.62, 0.0), 0.1, 0.13);
            let skirt = cone(p, 0.27, 0.45, 0.155, 0.1);
            let pleats = (p.x.atan2(p.z) * 12.0).sin() * 0.006;
            st(body)
                .melt(st(skirt + pleats), 0.04)
                .or(tr(hoop(p, 0.435, 0.108, 0.016)))
                .or(tr(slab(p, v(0.0, 0.435, 0.12), v(0.026, 0.026, 0.012), 0.006)))
                .or(st(ell(m, v(0.165, 0.685, 0.0), v(0.078, 0.058, 0.083))
                    - lames(m, v(0.1, 0.72, 0.0), v(0.24, 0.62, 0.0), 3.0) * 0.009))
                .or(tr(hoop(p - v(0.0, 0.0, 0.0), 0.725, 0.062, 0.016)))
        }
        Joint::Head => {
            let face = ell(p, v(0.0, 0.815, 0.0), v(0.07, 0.085, 0.078));
            let dome = ell(p, v(0.0, 0.86, 0.0), v(0.088, 0.085, 0.092)).max(0.85 - p.y);
            let brim = cone(p, 0.838, 0.868, 0.15, 0.09);
            st(face)
                .carve(slab(m, v(0.03, 0.822, 0.075), v(0.018, 0.008, 0.03), 0.004), EMBER)
                .or(st(dome))
                .or(tr(brim))
                .or(tr(blade(p, v(0.0, 0.93, 0.0), v(0.0, 1.0, 0.0), Vec3::Z, 0.02, 0.02)))
        }
        Joint::ShoulderL | Joint::ShoulderR => plate(p, s.shoulder, s.elbow, 0.045),
        Joint::ElbowL => {
            // The shield faces forward and outward.
            let c = v(0.2, 0.52, 0.2);
            let d = p - c;
            let r = d.xy().length();
            let dish = (d.z + r * r * 0.9).abs() - 0.012;
            plate(p, s.elbow, s.hand, 0.04)
                .or(st(dish.max(r - 0.15)))
                .or(tr((Vec2::new(r - 0.15, d.z + 0.02).length()) - 0.013))
                .or(tr(ell(p, c + v(0.0, 0.0, 0.01), v(0.04, 0.04, 0.03))))
        }
        Joint::ElbowR => {
            let x = s.hand.x;
            let z = s.hand.z;
            plate(p, s.elbow, s.hand, 0.04)
                .or(fist(p, s.hand, 0.042))
                .or(st(limb(p, v(x, 0.04, z), v(x, 1.0, z), 0.013, 0.013)))
                .or(tr(blade(p, v(x, 0.98, z), v(x, 1.24, z), Vec3::Z, 0.05, 0.022)))
                .or(tr(limb(p, v(x, 0.985, z - 0.07), v(x, 0.985, z + 0.07), 0.011, 0.011)))
        }
        Joint::LegL | Joint::LegR => leg(p, s.hip, 0.055, 0.12),
    }
}

fn leg(p: Vec3, hip: Vec3, r: f32, foot: f32) -> S {
    let knee = v(hip.x * 1.1, hip.y * 0.52, 0.015);
    let ankle = v(hip.x * 1.1, 0.05, -0.01);
    st(limb(p, hip, knee, r, r * 0.8))
        .or(st(limb(p, knee, ankle, r * 0.88, r * 0.68)))
        .or(tr(ell(p, knee + v(0.0, 0.0, r * 0.5), v(r * 0.75, r, r * 0.6))))
        .melt(st(slab(p, v(ankle.x, 0.028, foot * 0.3), v(r * 0.9, 0.028, foot * 0.72), 0.02)), 0.02)
}

/// Rook: a walking gatehouse with block fists.
fn bastion(j: Joint, p: Vec3, s: Skeleton) -> S {
    let m = v(p.x.abs(), p.y, p.z);
    match j {
        Joint::Torso => {
            let a = around(p, 14.0);
            let courses = ((p.y * 11.0).fract() - 0.5).abs();
            let mortar = if courses > 0.46 { 0.006 } else { 0.0 };
            let gate = slab(p, v(0.0, 0.53, 0.22), v(0.075, 0.11, 0.07), 0.01)
                .min(Vec2::new(p.x, p.y - 0.64).length().max((p.z - 0.22).abs() - 0.07) - 0.075);
            let bars = ((p.x * 28.0).fract() - 0.5).abs() / 28.0;
            st(cone(p, 0.26, 0.9, 0.25, 0.215) + mortar)
                .carve(gate, EMBER)
                .or(tr((bars - 0.005).max(gate + 0.004).max((p.z - 0.2).abs() - 0.007)))
                .melt(st(cone(p, 0.84, 0.93, 0.22, 0.28)), 0.03)
                .or(tr(hoop(p, 0.93, 0.275, 0.014)))
                .or(st(slab(a, v(0.0, 0.97, 0.255), v(0.034, 0.045, 0.025), 0.006)))
                .or(st(cone(p, 0.88, 0.95, 0.24, 0.2)))
                .melt(st(ball(m, v(0.27, 0.83, 0.0), 0.1)), 0.03)
        }
        Joint::Head => {
            let a = around(p, 8.0);
            st(cone(p, 0.94, 1.18, 0.135, 0.125))
                .carve(slab(m, v(0.05, 1.08, 0.13), v(0.028, 0.011, 0.05), 0.003), EMBER)
                .carve(slab(p, v(0.0, 1.02, 0.13), v(0.008, 0.035, 0.03), 0.002), EMBER)
                .or(st(cone(p, 1.16, 1.21, 0.13, 0.16)))
                .or(tr(hoop(p, 1.205, 0.158, 0.011)))
                .or(st(slab(a, v(0.0, 1.245, 0.143), v(0.036, 0.04, 0.02), 0.005)))
        }
        Joint::ShoulderL | Joint::ShoulderR => {
            st(limb(p, s.shoulder, s.elbow, 0.08, 0.066) - lames(p, s.shoulder, s.elbow, 3.0) * 0.012)
                .or(tr(limb(
                p,
                s.elbow + v(-0.04, 0.03, 0.0),
                s.elbow + v(0.04, 0.03, 0.0),
                0.075,
                0.075,
            )))
        }
        Joint::ElbowL | Joint::ElbowR => {
            let h = s.hand;
            let fingers = ((p.x - h.x) * 24.0).sin().abs() * 0.008;
            st(limb(p, s.elbow, h, 0.075, 0.09))
                .melt(st(slab(p, h, v(0.1, 0.095, 0.1), 0.03) + fingers), 0.03)
                .or(tr(slab(p, h + v(0.0, 0.09, -0.01), v(0.107, 0.016, 0.107), 0.01)))
        }
        Joint::LegL | Joint::LegR => {
            let q = p - v(s.hip.x, 0.0, 0.0);
            st(cone(q, 0.0, 0.32, 0.115, 0.085))
                .or(tr(cone(q, 0.0, 0.05, 0.13, 0.122)))
                .or(st(slab(q, v(0.0, 0.03, 0.09), v(0.085, 0.03, 0.09), 0.015)))
        }
    }
}

/// Knight: a riderless war-horse in barding with a blade fixed to its brow.
fn destrier(j: Joint, p: Vec3, s: Skeleton) -> S {
    let m = v(p.x.abs(), p.y, p.z);
    match j {
        Joint::Torso => {
            let tail = limb(p, v(0.0, 0.76, -0.38), v(0.0, 0.3, -0.5), 0.05, 0.025);
            let strands = (p.x * 160.0).sin() * 0.004;
            let plates = ((p.z * 14.0).fract() - 0.5).abs();
            let step = if plates > 0.44 { 0.006 } else { 0.0 };
            st(ell(p, v(0.0, 0.7, 0.14), v(0.17, 0.19, 0.2)))
                .melt(st(ell(p, v(0.0, 0.69, -0.05), v(0.16, 0.17, 0.28))), 0.08)
                .melt(st(ell(p, v(0.0, 0.72, -0.24), v(0.18, 0.19, 0.18))), 0.08)
                .melt(st(limb(p, v(0.0, 0.74, 0.2), v(0.0, 0.92, 0.3), 0.14, 0.11)), 0.06)
                .or(st(ell(p, v(0.0, 0.72, -0.06), v(0.205, 0.195, 0.37)).max(0.6 - p.y) + step))
                .or(tr(ell(p, v(0.0, 0.72, -0.06), v(0.213, 0.203, 0.378))
                    .max((p.y - 0.605).abs() - 0.016)))
                .melt(st(tail + strands), 0.03)
        }
        Joint::Head => {
            let poll = v(0.0, 1.2, 0.36);
            let nose = v(0.0, 1.02, 0.6);
            let ridge = p.z + (p.y - 0.8) * 0.12;
            let mane = slab(p, v(0.0, 1.08, 0.2), v(0.024, 0.21, 0.085), 0.016)
                + ((p.y * 75.0 + p.z * 40.0).sin() * 0.5 + 0.5) * 0.009;
            let cheek = st(limb(p, poll, nose, 0.095, 0.055));
            st(limb(p, v(0.0, 0.84, 0.23), poll, 0.145, 0.085))
                .melt(cheek, 0.05)
                .melt(st(ball(m, v(0.03, 1.08, 0.46), 0.07)), 0.04)
                .carve(ball(m, v(0.036, 1.02, 0.655), 0.014), STONE)
                .carve(slab(p, v(0.0, 0.985, 0.62), v(0.08, 0.005, 0.06), 0.002), STONE)
                .carve(ell(m, v(0.082, 1.165, 0.43), v(0.024, 0.016, 0.026)), EMBER)
                .or(st(mane))
                .or(st(limb(m, v(0.05, 1.25, 0.33), v(0.065, 1.37, 0.32), 0.03, 0.008)))
                .or(tr(limb(p, v(0.0, 1.22, 0.45), v(0.0, 1.07, 0.6), 0.062, 0.035)
                    .max(-(p.y + p.z - 1.625))))
                .or(tr(blade(p, v(0.0, 1.2, 0.48), v(0.0, 1.34, 0.76), Vec3::X, 0.03, 0.02)))
                .or(tr((hoop(p - v(0.0, 0.0, 0.25), 0.94, 0.15, 0.012)).max(-ridge)))
        }
        Joint::ShoulderL | Joint::ShoulderR => {
            st(limb(p, s.shoulder, s.elbow, 0.08, 0.045)).or(st(ball(p, s.elbow, 0.048)))
        }
        Joint::ElbowL | Joint::ElbowR => shank(p, s.elbow, s.hand),
        Joint::LegL | Joint::LegR => {
            let hock = v(0.125, 0.34, -0.33);
            st(limb(p, s.hip, hock, 0.1, 0.045)).melt(shank(p, hock, v(0.125, 0.04, -0.28)), 0.02)
        }
    }
}
fn shank(p: Vec3, top: Vec3, hoof: Vec3) -> S {
    let fetlock = hoof + v(0.0, 0.07, 0.0);
    st(limb(p, top, fetlock, 0.042, 0.03))
        .melt(st(ball(p, fetlock, 0.038)), 0.02)
        .or(st(cone(p - v(hoof.x, 0.0, hoof.z + 0.01), 0.0, 0.075, 0.056, 0.036)))
        .or(tr(cone(p - v(hoof.x, 0.0, hoof.z + 0.01), 0.0, 0.016, 0.06, 0.059)))
}

/// Folds of heavy cloth hanging around the vertical axis.
fn folds(p: Vec3, n: f32, depth: f32) -> f32 {
    let a = p.x.atan2(p.z);
    ((a * n).sin() * 0.7 + (a * n * 1.9 + 1.3 + p.y * 4.0).sin() * 0.3) * depth
}

fn sleeve(p: Vec3) -> f32 {
    (p.x * 60.0 + p.y * 95.0 + p.z * 40.0).sin() * 0.005
}

/// Staff with a crescent blade, standing at `x`, `z`.
fn glaive(p: Vec3, x: f32, z: f32) -> S {
    let c = p - v(x, 1.4, z);
    let arc = c.yz().length();
    let crescent = (arc - 0.15).max(-((c - v(0.0, 0.07, 0.0)).yz().length() - 0.135));
    st(limb(p, v(x, 0.05, z), v(x, 1.27, z), 0.016, 0.016))
        .or(tr(crescent.max(c.x.abs() - 0.012)))
        .or(tr(ball(p, v(x, 1.25, z), 0.03)))
        .or(tr(blade(p, v(x, 0.08, z), v(x, -0.0, z), Vec3::Z, 0.025, 0.02)))
}

/// Bishop: a veiled prelate with a cleft mitre and a crescent glaive.
fn prelate(j: Joint, p: Vec3, s: Skeleton) -> S {
    let m = v(p.x.abs(), p.y, p.z);
    match j {
        Joint::LegL => st((cone(p, 0.0, 0.62, 0.25, 0.12) + folds(p, 9.0, 0.014)) * 0.8)
            .or(tr((cone(p, 0.02, 0.055, 0.257, 0.25) + folds(p, 9.0, 0.014)) * 0.8)),
        Joint::Torso => {
            let chest = limb(p, v(0.0, 0.6, 0.0), v(0.0, 0.88, 0.0), 0.12, 0.14);
            let cape = cone(p, 0.72, 1.01, 0.225, 0.08) + folds(p, 7.0, 0.008);
            let stole = slab(m, v(0.055, 0.7, 0.13), v(0.022, 0.2, 0.05), 0.006);
            st(chest)
                .or(tr(stole))
                .or(st(cape * 0.8))
                .or(tr((cone(p, 0.72, 0.745, 0.231, 0.222) + folds(p, 7.0, 0.008)) * 0.8))
                .or(tr(hoop(p, 0.6, 0.128, 0.016)))
        }
        Joint::Head => {
            let skull = ell(p, v(0.0, 1.12, 0.01), v(0.075, 0.09, 0.08));
            let hood = ell(p, v(0.0, 1.11, -0.01), v(0.1, 0.12, 0.1));
            let mitre = ell(p, v(0.0, 1.2, 0.0), v(0.1, 0.31, 0.085)).max(1.18 - p.y);
            let cleft = (p.x + (p.y - 1.4) * 0.35).abs() - 0.012;
            st(hood)
                .carve(ell(p, v(0.0, 1.1, 0.095), v(0.055, 0.075, 0.05)), STONE)
                .or(st(skull)
                    .carve(slab(m, v(0.028, 1.125, 0.09), v(0.014, 0.006, 0.03), 0.003), EMBER))
                .or(st(mitre).carve(cleft.max(1.3 - p.y), EMBER))
                .or(tr((mitre - 0.006).max((p.y - 1.2).abs() - 0.018)))
                .or(tr((mitre - 0.005).max(p.x.abs() - 0.012).max(p.y - 1.33)))
        }
        Joint::ShoulderL | Joint::ShoulderR => {
            st((limb(p, s.shoulder, s.elbow, 0.05, 0.064) + sleeve(p)) * 0.8)
        }
        Joint::ElbowL => st((limb(p, s.elbow, s.hand, 0.06, 0.074) + sleeve(p)) * 0.8)
            .carve(ball(p, s.hand + v(0.0, 0.0, 0.03), 0.055), STONE)
            .or(fist(p, s.hand + v(0.0, 0.0, 0.03), 0.038)),
        Joint::ElbowR => {
            let (x, z) = (s.hand.x, s.hand.z + 0.03);
            st((limb(p, s.elbow, s.hand, 0.06, 0.074) + sleeve(p)) * 0.8)
                .carve(ball(p, s.hand + v(0.0, 0.0, 0.03), 0.055), STONE)
                .or(fist(p, v(x, s.hand.y, z), 0.04))
                .or(glaive(p, x, z))
        }
        Joint::LegR => st(1.0),
    }
}

/// Queen: a gowned duellist with a thorn crown and paired sabres.
fn queen(j: Joint, p: Vec3, s: Skeleton) -> S {
    let m = v(p.x.abs(), p.y, p.z);
    match j {
        Joint::LegL => {
            let flare = 0.12 + 0.17 * (1.0 - p.y / 0.7).clamp(0.0, 1.0).powf(1.6);
            let flare = flare - (p.y - 0.6).max(0.0).powi(2) * 4.5;
            let gown = (p.xz().length() - flare + folds(p, 11.0, 0.016)).max(p.y - 0.7).max(-p.y);
            st(gown * 0.7).or(tr((gown - 0.006).max((p.y - 0.045).abs() - 0.018) * 0.7))
        }
        Joint::Torso => {
            let waist = ell(p, v(0.0, 0.68, 0.0), v(0.11, 0.13, 0.095));
            let ribs = ell(p, v(0.0, 0.93, 0.0), v(0.13, 0.17, 0.095));
            let a = p.x.atan2(p.z);
            // Tall fan collar standing open at the front.
            let collar = ((p.xz().length() - 0.09 - (p.y - 1.0) * 0.55).abs() - 0.012)
                .max((p.y - 1.2 + a.cos() * 0.08).max(1.0 - p.y))
                .max(0.9 - a.abs());
            st(waist)
                .melt(st(ribs), 0.07)
                .melt(st(ell(m, v(0.055, 0.955, 0.065), v(0.055, 0.055, 0.05))), 0.03)
                .melt(st(limb(p, v(0.0, 1.05, 0.0), v(0.0, 1.14, 0.0), 0.055, 0.04)), 0.05)
                .melt(st(ell(m, v(0.15, 1.06, 0.0), v(0.055, 0.045, 0.055))), 0.03)
                .or(tr(collar * 0.8))
                .or(tr(hoop(p, 0.755, 0.1, 0.014)))
                .or(tr(ell(p, v(0.0, 0.755, 0.1), v(0.03, 0.04, 0.02))))
        }
        Joint::Head => {
            let a = around(p, 9.0);
            let lean = v(a.x, a.y, a.z - (a.y - 1.31) * 0.28);
            st(ell(p, v(0.0, 1.225, 0.01), v(0.068, 0.09, 0.076)))
                .melt(st(ell(p, v(0.0, 1.185, 0.045), v(0.035, 0.04, 0.04))), 0.03)
                .melt(st(limb(p, v(0.0, 1.225, 0.083), v(0.0, 1.2, 0.092), 0.008, 0.012)), 0.015)
                .carve(ell(m, v(0.028, 1.232, 0.083), v(0.014, 0.007, 0.02)), EMBER)
                .melt(st(ell(p, v(0.0, 1.24, -0.035), v(0.084, 0.095, 0.075))), 0.01)
                .melt(st(limb(p, v(0.0, 1.22, -0.08), v(0.0, 0.98, -0.12), 0.06, 0.03)), 0.03)
                .or(tr(hoop(p, 1.3, 0.079, 0.012)))
                .or(tr(blade(lean, v(0.0, 1.3, 0.079), v(0.0, 1.46, 0.079), Vec3::X, 0.023, 0.018)))
        }
        Joint::ShoulderL | Joint::ShoulderR => plate(p, s.shoulder, s.elbow, 0.036),
        Joint::ElbowL | Joint::ElbowR => {
            let h = s.hand;
            // Sabre: a thin curved sheet swept through the hand.
            let c = p - v(h.x, h.y - 0.02, h.z);
            let bend = c.z - 0.02 - (c.y * 1.9).powi(2) * 0.12;
            let width = 0.026 * (1.0 - (c.y / 0.62)).clamp(0.0, 1.0).powf(0.5);
            let sabre = (c.x.abs() / 0.014 + bend.abs() / width.max(0.006) - 1.0) * 0.009;
            plate(p, s.elbow, h, 0.032)
                .or(fist(p, h, 0.033))
                .or(tr(sabre.max(0.06 - c.y).max(c.y - 0.62)))
                .or(tr(ell(p, h + v(0.0, 0.045, 0.0), v(0.03, 0.01, 0.055))))
                .or(st(limb(p, h - v(0.0, 0.07, 0.0), h + v(0.0, 0.05, 0.0), 0.014, 0.012)))
        }
        Joint::LegR => st(1.0),
    }
}

/// King: crowned plate, a fur-heavy mantle and a two-handed sword.
fn king(j: Joint, p: Vec3, s: Skeleton) -> S {
    let m = v(p.x.abs(), p.y, p.z);
    match j {
        Joint::Torso => {
            let chest = ell(p, v(0.0, 0.95, 0.0), v(0.19, 0.2, 0.14));
            let belly = limb(p, v(0.0, 0.6, 0.0), v(0.0, 0.82, 0.0), 0.12, 0.13);
            let tasset = cone(p, 0.36, 0.62, 0.2, 0.13) + folds(p, 8.0, 0.006);
            let fold = (p.x * 38.0).sin() * 0.016 * (1.15 - p.y).clamp(0.0, 1.0);
            let back = (p.z + 0.13 + (1.1 - p.y) * 0.1 + fold).abs() - 0.017;
            let cape = back
                .max(p.x.abs() - 0.15 - (1.1 - p.y) * 0.13)
                .max((p.y - 1.1).max(0.07 - p.y));
            let fur = hoop(p * v(0.62, 1.0, 1.0), 1.1, 0.125, 0.05)
                + (p.x * 70.0).sin() * (p.z * 70.0).sin() * 0.006;
            st(belly)
                .melt(st(chest), 0.05)
                .or(st(tasset * 0.9))
                .or(tr(hoop(p, 0.625, 0.135, 0.02)))
                .or(tr(ell(p, v(0.0, 0.625, 0.14), v(0.04, 0.04, 0.02))))
                .or(st(cape * 0.6))
                .or(st(ell(m, v(0.24, 1.09, 0.0), v(0.1, 0.075, 0.105))
                    - lames(m, v(0.16, 1.15, 0.0), v(0.36, 1.0, 0.0), 4.0) * 0.011))
                .or(tr((ell(m, v(0.24, 1.085, 0.0), v(0.107, 0.075, 0.112)).abs() - 0.006)
                    .max((m.y - 1.06).abs() - 0.012)))
                .or(st(fur * 0.7))
                .or(tr(limb(m, v(0.0, 0.88, 0.14), v(0.13, 1.06, 0.1), 0.012, 0.012)))
                .or(tr(ball(p, v(0.0, 0.87, 0.14), 0.03)))
        }
        Joint::Head => {
            let a = around(p, 8.0);
            let beard = limb(p, v(0.0, 1.25, 0.07), v(0.0, 1.09, 0.13), 0.062, 0.02)
                + (p.x * 130.0).sin() * 0.005;
            st(ell(p, v(0.0, 1.31, 0.0), v(0.08, 0.1, 0.09)))
                .melt(st(slab(p, v(0.0, 1.335, 0.075), v(0.055, 0.01, 0.02), 0.008)), 0.02)
                .melt(st(limb(p, v(0.0, 1.32, 0.09), v(0.0, 1.29, 0.107), 0.01, 0.016)), 0.015)
                .carve(ell(m, v(0.032, 1.315, 0.095), v(0.016, 0.008, 0.022)), EMBER)
                .or(st(beard * 0.8))
                .melt(st(ell(p, v(0.0, 1.27, -0.05), v(0.09, 0.13, 0.07))), 0.02)
                .or(tr((cone(p, 1.375, 1.43, 0.092, 0.1)).max(-cone(p, 1.4, 1.5, 0.08, 0.09))))
                .or(tr(blade(a, v(0.0, 1.42, 0.094), v(0.0, 1.56, 0.11), Vec3::X, 0.036, 0.02)))
                .or(tr(limb(p, v(0.0, 1.4, 0.0), v(0.0, 1.62, 0.0), 0.02, 0.012)))
                .or(tr((Vec2::new(p.xy().distance(Vec2::new(0.0, 1.66)) - 0.045, p.z)).length() - 0.011))
        }
        Joint::ShoulderL | Joint::ShoulderR => plate(p, s.shoulder, s.elbow, 0.062),
        Joint::ElbowL => plate(p, s.elbow, s.hand, 0.056).or(fist(p, s.hand, 0.055)),
        Joint::ElbowR => {
            let h = s.hand;
            let edge = v(0.0, 0.0, 1.0);
            let sword = blade(p, h + v(0.0, 0.14, 0.0), h + v(0.0, 1.02, 0.0), edge, 0.055, 0.024);
            let fuller = limb(m, h + v(0.012, 0.2, 0.0), h + v(0.012, 0.7, 0.0), 0.007, 0.007);
            plate(p, s.elbow, h, 0.056)
                .or(fist(p, h, 0.055))
                .or(tr(sword).carve(fuller, TRIM))
                .or(tr(limb(p, h + v(0.0, 0.13, -0.13), h + v(0.0, 0.13, 0.13), 0.018, 0.018)))
                .or(st(limb(p, h - v(0.0, 0.17, 0.0), h + v(0.0, 0.13, 0.0), 0.018, 0.018)))
                .or(tr(ball(p, h - v(0.0, 0.19, 0.0), 0.032)))
        }
        Joint::LegL | Joint::LegR => leg(p, s.hip, 0.078, 0.17),
    }
}

/// Search box for each part. Generous, because empty space is skipped cheaply.
fn bounds(k: Kind, j: Joint) -> Option<(Vec3, Vec3)> {
    let s = skeleton(k);
    let robed = matches!(k, Kind::Bishop | Kind::Queen);
    let (mut a, mut b) = match j {
        Joint::Torso => match k {
            Kind::Knight => (v(-0.24, 0.24, -0.6), v(0.24, 1.06, 0.46)),
            Kind::King => (v(-0.42, 0.04, -0.32), v(0.42, 1.24, 0.24)),
            Kind::Rook => (v(-0.4, 0.22, -0.32), v(0.4, 1.06, 0.32)),
            _ => (v(-0.28, s.waist - 0.14, -0.28), v(0.28, s.neck.y + 0.16, 0.28)),
        },
        Joint::Head => match k {
            Kind::Knight => (v(-0.2, 0.66, 0.02), v(0.2, 1.42, 0.8)),
            _ => (v(-0.21, s.neck.y - 0.2, -0.21), v(0.21, s.height + 0.06, 0.21)),
        },
        Joint::ShoulderL | Joint::ShoulderR => {
            (s.shoulder.min(s.elbow) - 0.18, s.shoulder.max(s.elbow) + 0.18)
        }
        Joint::ElbowL | Joint::ElbowR => {
            let (mut a, mut b) = (s.elbow.min(s.hand) - 0.15, s.elbow.max(s.hand) + 0.15);
            match (k, j) {
                (Kind::Knight, _) => a.y = -0.02,
                (Kind::Pawn, Joint::ElbowR) => (a.y, b.y) = (0.0, 1.28),
                (Kind::Pawn, _) => {
                    a -= 0.05;
                    b += 0.06;
                }
                (Kind::Bishop, Joint::ElbowR) => (a.y, b.y, b.z) = (-0.02, 1.6, 0.4),
                (Kind::Queen, _) => (b.y, b.z) = (1.5, 0.4),
                (Kind::King, Joint::ElbowR) => (a.y, b.y) = (0.55, 1.86),
                _ => {}
            }
            (a, b)
        }
        Joint::LegR if robed => return None,
        Joint::LegL if robed => (v(-0.34, -0.02, -0.34), v(0.34, 0.74, 0.34)),
        Joint::LegL | Joint::LegR => match k {
            Kind::Knight => (v(-0.02, -0.02, -0.46), v(0.26, 0.78, -0.1)),
            Kind::Rook => (v(-0.04, -0.02, -0.16), v(0.3, 0.42, 0.26)),
            _ => (v(-0.04, -0.02, -0.16), v(0.24, s.hip.y + 0.12, 0.26)),
        },
    };
    if matches!(j, Joint::ShoulderR | Joint::ElbowR | Joint::LegR) {
        (a.x, b.x) = (-b.x, -a.x);
    }
    Some((a, b))
}

/// Low-amplitude chisel marks, so silhouettes are never perfectly smooth.
fn chisel(p: Vec3) -> f32 {
    ((p.x * 41.0).sin() * (p.y * 37.0 + 1.0).sin() * (p.z * 43.0 + 2.0).sin()) * 0.0022
}

pub struct PartMesh {
    pub joint: Joint,
    pub mesh: Mesh,
}
pub struct Fragment {
    pub mesh: Mesh,
    /// Centre relative to the torso pivot.
    pub centre: Vec3,
}
pub struct Statue {
    pub kind: Kind,
    pub parts: Vec<PartMesh>,
    pub fragments: Vec<Fragment>,
    /// Plate only: the torso after one and two blows, then the battered helm.
    pub dents: Vec<Mesh>,
}

pub fn build_statue(skin: Skin, kind: Kind, cell: f32) -> Statue {
    let skel = skeleton(kind);
    let steel = skin == Skin::Plate;
    let rough = if steel { 0.0 } else { 1.0 };
    let parts = Joint::ALL
        .into_iter()
        .filter_map(|joint| {
            let (a, b) = bounds(kind, joint)?;
            let seed = kind as u32 as f32 * 7.3 + joint as u32 as f32 * 1.7;
            let f = |p: Vec3| {
                let s = sample(skin, kind, joint, p);
                S { d: s.d + chisel(p) * rough, m: s.m }
            };
            Some(PartMesh { joint, mesh: polygonize(&f, a, b, cell, skel.pivot(joint), seed)? })
        })
        .collect();

    // A battered helm also sits askew.
    let bent = |joint: Joint, p: Vec3| {
        let skew = if joint == Joint::Head { (p.y - skel.neck.y) * 0.16 } else { 0.0 };
        sample(skin, kind, joint, p + Vec3::X * skew)
    };
    let hurt = |joint: Joint, blows: u8| {
        armour::Dents::strike(&|p| bent(joint, p), kind, joint, if steel { blows } else { 0 })
    };
    let dents = [(Joint::Torso, 1), (Joint::Torso, 2), (Joint::Head, 2)]
        .into_iter()
        .filter(|_| steel)
        .filter_map(|(joint, blows)| {
            let (a, b) = bounds(kind, joint)?;
            let marks = hurt(joint, blows);
            let seed = kind as u32 as f32 * 7.3 + joint as u32 as f32 * 1.7;
            polygonize(&|p| marks.press(bent(joint, p), p), a, b, cell, skel.pivot(joint), seed)
        })
        .collect();
    let wreck = hurt(Joint::Torso, 2);

    // Split the torso into cells around scattered points (a Voronoi fracture).
    let (a, b) = bounds(kind, Joint::Torso).unwrap();
    let pivot = skel.pivot(Joint::Torso);
    let seeds: Vec<Vec3> = (0..9)
        .map(|i| {
            let r = |k: u32| hash(i * 3 + k + kind as u32 * 31);
            let mid = (a + b) * 0.5;
            mid + (v(r(0), r(1), r(2)) - 0.5) * (b - a) * v(0.6, 0.85, 0.6)
        })
        .collect();
    let fragments = (0..seeds.len())
        .filter_map(|i| {
            let f = |p: Vec3| {
                let own = p.distance(seeds[i]);
                let mut cut = f32::MIN;
                for (n, s) in seeds.iter().enumerate().filter(|(n, _)| *n != i) {
                    let gap = (own - p.distance(*s)) * 0.5;
                    cut = cut.max(gap + (p * (23.0 + n as f32)).element_sum().sin() * 0.006);
                }
                let mut s = wreck.press(sample(skin, kind, Joint::Torso, p), p);
                if steel {
                    // Armour is hollow, so it bursts into curved plates with torn edges.
                    let lining = -(s.d + 0.024);
                    if lining > s.d {
                        s = S { d: lining, m: EMBER };
                    }
                    return if cut > s.d { S { d: cut, m: SCRAPE } } else { s };
                }
                // Fresh break faces still glow from within.
                if cut > s.d { S { d: cut, m: EMBER } } else { s }
            };
            let fine = if steel { 1.2 } else { 1.7 };
            let mesh = polygonize(&f, a, b, cell * fine, seeds[i], i as f32)?;
            Some(Fragment { mesh, centre: seeds[i] - pivot })
        })
        .collect();
    Statue { kind, parts, fragments, dents }
}

/// Small rough stones for debris.
pub fn pebble(seed: u32) -> Mesh {
    let f = move |p: Vec3| {
        let mut d = p.length() - 0.9;
        for i in 0..7 {
            let n = v(
                hash(seed * 50 + i * 3) - 0.5,
                hash(seed * 50 + i * 3 + 1) - 0.5,
                hash(seed * 50 + i * 3 + 2) - 0.5,
            )
            .normalize_or(Vec3::Y);
            d = d.max(p.dot(n) - 0.35 - hash(seed * 90 + i) * 0.3);
        }
        st(d)
    };
    polygonize(&f, Vec3::splat(-1.0), Vec3::ONE, 0.18, Vec3::ZERO, seed as f32).unwrap()
}

pub fn hash(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B1) ^ 0x5bd1_e995;
    x = (x ^ (x >> 15)).wrapping_mul(0x85EB_CA6B);
    x = (x ^ (x >> 13)).wrapping_mul(0xC2B2_AE35);
    (x ^ (x >> 16)) as f32 / u32::MAX as f32
}

/// Naive surface nets: one vertex per cell the surface passes through.
fn polygonize(
    f: &dyn Fn(Vec3) -> S, lo: Vec3, hi: Vec3, cell: f32, pivot: Vec3, seed: f32,
) -> Option<Mesh> {
    let lo = lo - cell * 1.5;
    let n = ((hi + cell * 1.5 - lo) / cell).ceil().as_uvec3() + 1;
    let (nx, ny, nz) = (n.x as usize, n.y as usize, n.z as usize);
    let at = |x: usize, y: usize, z: usize| x + nx * (y + ny * z);
    let pos = |x: usize, y: usize, z: usize| lo + v(x as f32, y as f32, z as f32) * cell;

    // Sample every 4th point first and fill in only blocks near the surface.
    const B: usize = 4;
    let mut grid = vec![f32::MAX; nx * ny * nz];
    let reach = cell * B as f32 * 1.9;
    for bz in (0..nz).step_by(B) {
        for by in (0..ny).step_by(B) {
            for bx in (0..nx).step_by(B) {
                let mid = pos(bx, by, bz) + cell * (B as f32 - 1.0) * 0.5;
                let d = f(mid).d;
                let near = d.abs() < reach;
                for z in bz..(bz + B).min(nz) {
                    for y in by..(by + B).min(ny) {
                        for x in bx..(bx + B).min(nx) {
                            grid[at(x, y, z)] = if near { f(pos(x, y, z)).d } else { d };
                        }
                    }
                }
            }
        }
    }

    let mut index = vec![u32::MAX; nx * ny * nz];
    let mut verts: Vec<Vec3> = Vec::new();
    for z in 0..nz - 1 {
        for y in 0..ny - 1 {
            for x in 0..nx - 1 {
                let mut c = [0.0; 8];
                let mut inside = 0;
                for (i, c) in c.iter_mut().enumerate() {
                    *c = grid[at(x + (i & 1), y + (i >> 1 & 1), z + (i >> 2))];
                    inside += (*c < 0.0) as u32;
                }
                if inside == 0 || inside == 8 {
                    continue;
                }
                let (mut sum, mut count) = (Vec3::ZERO, 0.0);
                for i in 0..8usize {
                    for axis in 0..3 {
                        let k = i | (1 << axis);
                        if k == i || (c[i] < 0.0) == (c[k] < 0.0) {
                            continue;
                        }
                        let t = c[i] / (c[i] - c[k]);
                        let mut e = v((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32);
                        e[axis] += t;
                        sum += e;
                        count += 1.0;
                    }
                }
                index[at(x, y, z)] = verts.len() as u32;
                verts.push(pos(x, y, z) + sum / count * cell);
            }
        }
    }
    if verts.is_empty() {
        return None;
    }

    let mut tris: Vec<u32> = Vec::new();
    let strides = [1, nx, nx * ny];
    for z in 1..nz - 1 {
        for y in 1..ny - 1 {
            for x in 1..nx - 1 {
                let here = at(x, y, z);
                for axis in 0..3 {
                    let (a, b) = (grid[here], grid[here + strides[axis]]);
                    if (a < 0.0) == (b < 0.0) {
                        continue;
                    }
                    let (u, w) = (strides[(axis + 1) % 3], strides[(axis + 2) % 3]);
                    let q = [index[here - u - w], index[here - w], index[here], index[here - u]];
                    if q.contains(&u32::MAX) {
                        continue;
                    }
                    let order = if a < 0.0 { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] };
                    tris.extend(order.map(|i| q[i]));
                }
            }
        }
    }

    let e = cell * 0.6;
    let (mut normals, mut colors, mut uv0, mut uv1, mut out) =
        (vec![], vec![], vec![], vec![], vec![]);
    for &p in &verts {
        let g = v(
            f(p + Vec3::X * e).d - f(p - Vec3::X * e).d,
            f(p + Vec3::Y * e).d - f(p - Vec3::Y * e).d,
            f(p + Vec3::Z * e).d - f(p - Vec3::Z * e).d,
        );
        let n = g.normalize_or(Vec3::Y);
        let mut shade = 0.0;
        for i in 1..=4 {
            let h = i as f32 * 0.022;
            shade += (h - f(p + n * h).d).max(0.0) / h * 0.34 / i as f32;
        }
        // Moving inward from a convex edge finds the surface close by on all sides.
        let wear = ((0.02 + f(p - n * 0.02).d) / 0.02).clamp(0.0, 1.0);
        // Averaging a few nearby points keeps the edges of inlays smooth.
        let (t, b) = n.any_orthonormal_pair();
        let o = cell * 0.55;
        let near = [Vec3::ZERO, t * o, -t * o, b * o, -b * o].map(|k| f(p + k - n * cell * 0.3).m);
        let share = |m: f32| near.iter().filter(|x| **x == m).count() as f32 / 5.0;
        let l = p - pivot;
        out.push(l.to_array());
        normals.push(n.to_array());
        colors.push([
            (1.0 - shade).clamp(0.08, 1.0),
            // Above 1 means scraped bare.
            wear + (2.0 - wear) * share(SCRAPE),
            share(TRIM),
            share(EMBER),
        ]);
        uv0.push([l.x, l.y]);
        uv1.push([l.z, seed]);
    }
    Some(
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, out)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv0)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, uv1)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
            .with_inserted_indices(Indices::U32(tris)),
    )
}

/// Gives an ordinary mesh the vertex data `stone.wgsl` needs. `trim` is 0 or 1.
pub fn stoned(mut mesh: Mesh, seed: f32, trim: f32) -> Mesh {
    let pos = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().to_vec();
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_UV_0,
        pos.iter().map(|p| [p[0], p[1]]).collect::<Vec<_>>(),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_UV_1,
        pos.iter().map(|p| [p[2], seed]).collect::<Vec<_>>(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0, 0.0, trim, 0.0]; pos.len()]);
    mesh
}

/// Block with chamfered top edges, for the board and the floor.
pub fn tile(half: Vec3, chamfer: f32, seed: f32) -> Mesh {
    let (h, c) = (half, chamfer);
    let mut pos = Vec::new();
    let mut nor = Vec::new();
    let mut col = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    let mut quad = |q: [Vec3; 4], ao: [f32; 2], wear: f32| {
        let n = (q[1] - q[0]).cross(q[2] - q[0]).normalize();
        let i = pos.len() as u32;
        for (k, p) in q.iter().enumerate() {
            pos.push(p.to_array());
            nor.push(n.to_array());
            col.push([ao[(k > 1) as usize], wear, 0.0, 0.0]);
        }
        idx.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    };
    let (x, z) = (h.x - c, h.z - c);
    quad([v(-x, h.y, z), v(x, h.y, z), v(x, h.y, -z), v(-x, h.y, -z)], [1.0, 1.0], 0.0);
    for turn in 0..4 {
        let r = Quat::from_rotation_y(turn as f32 * std::f32::consts::FRAC_PI_2);
        let (w, d) = if turn % 2 == 0 { (h.x, h.z) } else { (h.z, h.x) };
        let y = h.y - c;
        quad(
            [v(-w, y, d), v(w, y, d), v(w - c, h.y, d - c), v(c - w, h.y, d - c)].map(|p| r * p),
            [0.8, 1.0],
            0.7,
        );
        quad(
            [v(-w, -h.y, d), v(w, -h.y, d), v(w, y, d), v(-w, y, d)].map(|p| r * p),
            [0.25, 0.8],
            0.0,
        );
    }
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_indices(Indices::U32(idx));
    let mut mesh = stoned(mesh, seed, 0.0);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    mesh
}

/// Surface of revolution. `inward` flips it to be seen from inside.
pub fn lathe(profile: &[Vec2], sides: usize, flutes: Option<(f32, f32)>, inward: bool) -> Mesh {
    let mut pos = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    let row = sides as u32 + 1;
    for p in profile {
        for i in 0..=sides {
            let a = i as f32 / sides as f32 * std::f32::consts::TAU;
            let cut = flutes.map_or(0.0, |(n, d)| (a * n * 0.5).sin().abs().powf(0.6) * d - d);
            let r = p.x + cut;
            pos.push([a.sin() * r, p.y, a.cos() * r]);
        }
    }
    for j in 0..profile.len() as u32 - 1 {
        for i in 0..sides as u32 {
            let (a, b) = (j * row + i, (j + 1) * row + i);
            let q = [a, a + 1, b + 1, a, b + 1, b];
            idx.extend(if inward { [q[0], q[2], q[1], q[3], q[5], q[4]] } else { q });
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_indices(Indices::U32(idx))
        .with_computed_smooth_normals()
}

/// Round moulding swept along a path.
pub fn sweep(path: &[Vec3], radius: f32) -> Mesh {
    const SIDES: usize = 10;
    let mut pos = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    for (i, &p) in path.iter().enumerate() {
        let dir = (path[(i + 1).min(path.len() - 1)] - path[i.saturating_sub(1)]).normalize();
        let (a, b) = dir.any_orthonormal_pair();
        for s in 0..=SIDES {
            let t = s as f32 / SIDES as f32 * std::f32::consts::TAU;
            pos.push((p + (a * t.cos() + b * t.sin()) * radius).to_array());
        }
    }
    let row = SIDES as u32 + 1;
    for j in 0..path.len() as u32 - 1 {
        for i in 0..SIDES as u32 {
            let (a, b) = (j * row + i, (j + 1) * row + i);
            idx.extend([a, a + 1, b + 1, a, b + 1, b]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_indices(Indices::U32(idx))
        .with_computed_smooth_normals()
}
