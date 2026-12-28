//! The second skin: empty suits of full plate that move on the statues'
//! skeletons. The steel is `STONE` material and the brass edging `TRIM`; the
//! `plate` switch in `stone.wgsl` turns the former into metal.

use super::*;

/// How a suit looks after 0, 1 or 2 heavy blows.
#[derive(Default)]
pub struct Dents {
    cuts: Vec<(Vec3, Vec3, f32)>,
    bowls: Vec<(Vec3, f32)>,
}

fn smax(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.max(b) + h * h * k * 0.25
}

impl Dents {
    pub fn press(&self, mut s: S, p: Vec3) -> S {
        for &(c, r) in &self.bowls {
            s.d = smax(s.d, r - p.distance(c), 0.025);
        }
        for &(a, b, r) in &self.cuts {
            let g = limb(p, a, b, r, r);
            s.d = smax(s.d, -g, 0.008);
            if g < 0.003 {
                s.m = SCRAPE;
            }
        }
        s
    }

    /// Lays slashes and hollows on the front of a part by looking for its surface.
    pub fn strike(f: &dyn Fn(Vec3) -> S, k: Kind, j: Joint, blows: u8) -> Dents {
        let mut out = Dents::default();
        if blows == 0 {
            return out;
        }
        let front = |x: f32, y: f32| {
            let mut z = 0.9;
            while z > -0.3 {
                let d = f(v(x, y, z)).d;
                if d < 0.002 {
                    return Some(z);
                }
                z -= (d * 0.6).max(0.002);
            }
            None
        };
        let mut slash = |a: Vec2, b: Vec2, r: f32| {
            let dots: Vec<Vec3> = (0..9)
                .filter_map(|i| {
                    let q = a.lerp(b, i as f32 / 8.0);
                    front(q.x, q.y).map(|z| v(q.x, q.y, z + r * 0.3))
                })
                .collect();
            for w in dots.windows(2).filter(|w| w[0].distance(w[1]) < 0.12) {
                out.cuts.push((w[0], w[1], r));
            }
        };
        let s = skeleton(k);
        let at = Vec2::new;
        let mut bowls = vec![];
        if j == Joint::Head {
            let y = s.neck.y + (s.height - s.neck.y) * 0.32;
            slash(at(0.06, y + 0.07), at(-0.05, y - 0.03), 0.016);
            bowls.push((at(0.035, y + 0.03), 0.09, 0.028));
        } else {
            let (y, w) = match k {
                Kind::Pawn => (0.6, 0.1),
                Kind::Rook => (0.78, 0.18),
                Kind::Knight => (0.76, 0.12),
                Kind::Bishop => (0.84, 0.12),
                Kind::Queen => (0.94, 0.09),
                Kind::King => (0.95, 0.15),
            };
            let r = 0.014 + w * 0.05;
            slash(at(w, y + w * 0.8), at(-w, y - w * 0.5), r);
            bowls.push((at(w * 0.2, y + w * 0.2), 0.13, 0.026));
            if blows > 1 {
                slash(at(-w, y + w * 0.6), at(w * 0.9, y - w * 1.1), r);
                slash(at(-w * 0.9, y - w * 0.2), at(w * 0.3, y - w * 1.3), r * 0.7);
                bowls.push((at(-w * 0.45, y - w * 0.5), 0.12, 0.04));
            }
        }
        for (q, r, deep) in bowls {
            if let Some(z) = front(q.x, q.y) {
                out.bowls.push((v(q.x, q.y, z + r - deep), r));
            }
        }
        out
    }
}

/// Profile of overlapping plates: a short ramp up to 1 at each edge, then a
/// long slope back to 0. The ramp keeps the mesh free of torn steps.
fn lap(u: f32) -> f32 {
    let u = u.rem_euclid(1.0);
    if u < 0.14 { u / 0.14 } else { 1.0 - (u - 0.14) / 0.86 }
}
/// Overlapping hoops up a vertical shape, proud at each lower edge.
fn tiers(y: f32, y0: f32, y1: f32, n: f32) -> f32 {
    lap((y - y0) / (y1 - y0) * n)
}
/// Overlapping plates along a limb, proud at the edge nearer `a`.
fn scales(p: Vec3, a: Vec3, b: Vec3, n: f32) -> f32 {
    let ab = b - a;
    lap(((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 0.999) * n)
}
/// A skirt of steel hoops, each with a bright rolled edge.
fn hoops(p: Vec3, (y0, y1): (f32, f32), (r0, r1): (f32, f32), n: f32, step: f32) -> S {
    let t = tiers(p.y, y0, y1, n);
    S { d: (cone(p, y0, y1, r0, r1) - t * step) * 0.8, m: if t > 0.84 { TRIM } else { STONE } }
}

/// Fluted breastplate with a medial ridge, a pointed plackart below it, a
/// belt and a gorget. `y0` is the waist and `y1` the collar.
fn cuirass(p: Vec3, y0: f32, y1: f32, rx: f32, rz: f32, neck: f32) -> S {
    let x = p.x.abs();
    let h = y1 - y0;
    let front = (p.z / rz * 2.0).clamp(0.0, 1.0);
    let q = p * v(1.0, 1.0, rx / rz);
    let ridge = (0.014 - x * 0.25).max(0.0) * front;
    let flutes = (x / rx * 15.0).sin().max(0.0) * 0.004 * front;
    let chest = ell(p, v(0.0, y0 + h * 0.6, 0.0), v(rx, h * 0.5, rz)) - ridge - flutes;
    let waist = limb(q, v(0.0, y0, 0.0), v(0.0, y0 + h * 0.3, 0.0), rx * 0.74, rx * 0.86) * (rz / rx);
    let edge = y0 + h * 0.52 - x * 0.75;
    let plackart = ((chest - 0.008).max(p.y - edge)).max(-p.z);
    let piping = ((chest - 0.012).max((p.y - edge).abs() - 0.006)).max(-p.z);
    let collar = cone(p, y1 - 0.05, y1 + 0.05, neck * 1.5, neck) - tiers(p.y, y1 - 0.05, y1 + 0.05, 3.0) * 0.007;
    st(chest)
        .melt(st(waist), 0.03)
        .or(st(plackart))
        .or(tr(piping))
        .or(tr(hoop(q, y0 + 0.005, rx * 0.78, 0.014) * (rz / rx)))
        .or(tr(ell(p, v(0.0, y0 + 0.005, rz * 0.8), v(0.03, 0.024, 0.02))))
        .or(st(collar * 0.8))
        .or(tr(hoop(p, y1 + 0.05, neck, 0.008)))
}

/// Upper arm with a layered pauldron and a winged elbow cop.
fn upper_arm(p: Vec3, s: Skeleton, r: f32, big: f32) -> S {
    let c = s.shoulder + v(0.015, 0.02, 0.0);
    let g = r * big;
    // Counting from the bottom up puts each lip at the lower edge of its plate.
    let t = scales(p, c + v(g * 0.8, -g, 0.0), c + v(-g * 0.4, g, 0.0), 5.0);
    let shell = ell(p, c, v(g * 1.05, g * 0.92, g * 1.2)) - t * g * 0.13;
    let rim = (shell - 0.005).max((p.y - c.y + g * 0.55).abs() - 0.007);
    plate(p, s.shoulder, s.elbow, r)
        .or(S {
            d: (shell * 0.8).max(c.y - g * 0.6 - p.y),
            m: if t > 0.88 { TRIM } else { STONE },
        })
        .or(tr(rim * 0.8))
        .or(st(ball(p, s.elbow, r * 1.12)))
        .or(st(ell(p, s.elbow + v(r * 0.9, 0.0, 0.0), v(r * 0.3, r * 1.05, r * 1.05))))
        .or(tr(ell(p, s.elbow + v(r * 1.15, 0.0, 0.0), v(r * 0.2, r * 0.4, r * 0.4))))
}

/// Flared gauntlet cuff over an existing forearm.
fn cuff(p: Vec3, s: Skeleton, r: f32) -> S {
    let (a, b) = (s.elbow.lerp(s.hand, 0.45), s.elbow.lerp(s.hand, 0.82));
    let along = (p - a).dot((b - a).normalize());
    let radial = (p - a - (b - a).normalize() * along).length();
    let flare = (limb(p, b, a, r * 0.95, r * 1.35)).max(-along);
    st(flare).or(tr(Vec2::new(radial - r * 1.33, along).length() - 0.007))
}

/// Cuisse, winged knee, greave and a pointed, jointed sabaton.
fn harness(p: Vec3, hip: Vec3, r: f32, foot: f32) -> S {
    let x = hip.x * 1.1;
    let knee = v(x, hip.y * 0.52, 0.015);
    let ankle = v(x, 0.05, -0.01);
    let toe = v(x, 0.022, foot);
    st(limb(p, hip, knee, r, r * 0.86) - scales(p, knee, hip, 3.0) * r * 0.1)
        .or(st(limb(p, knee, ankle, r * 0.9, r * 0.72)))
        .or(st(ell(p, knee + v(0.0, 0.0, r * 0.35), v(r * 0.85, r * 0.95, r * 0.85))))
        .or(st(ell(p, knee + v(r * 0.8, 0.0, 0.0), v(r * 0.25, r * 0.95, r * 0.8))))
        .or(tr(ell(p, knee + v(0.0, 0.0, r * 1.12), v(r * 0.3, r * 0.42, r * 0.2))))
        .or(st(limb(p, v(x, 0.035, 0.0), toe, r * 0.8, r * 0.34)
            - scales(p, toe, v(x, 0.035, 0.0), 5.0) * r * 0.1)
            .carve(-p.y, STONE))
}

/// Closed helm: a skull, a pointed visor with a lit slit, and breathing holes.
fn helm(p: Vec3, y: f32, r: f32, snout: f32) -> S {
    let m = v(p.x.abs(), p.y, p.z);
    let skull = ell(p, v(0.0, y, -0.005), v(r, r * 1.18, r * 1.1));
    let visor = limb(p, v(0.0, y - r * 0.1, r * 0.2), v(0.0, y - r * 0.25, r * snout), r * 0.92, r * 0.4);
    let jaw = ell(p, v(0.0, y - r * 0.62, 0.012), v(r * 0.84, r * 0.6, r * 0.98));
    let holes = Vec2::new(
        ((p.y - y + r * 0.55) / (r * 0.22)).fract().abs() - 0.5,
        ((p.z - r * 0.7) / (r * 0.22)).fract().abs() - 0.5,
    )
    .length()
        * r * 0.22
        - r * 0.055;
    let breath = holes.max((p.y - y + r * 0.45).abs() - r * 0.22).max(r * 0.55 - p.z).max(0.0 - p.x);
    let slit = slab(m, v(r * 0.42, y + r * 0.16, r * 1.0), v(r * 0.4, r * 0.055, r * 0.55), 0.002);
    st(skull)
        .or(st(jaw))
        .melt(st(visor), 0.012)
        .carve(breath, EMBER)
        .carve(slit, EMBER)
        .or(tr(ell(p, v(0.0, y + r * 0.25, -0.01), v(0.007, r * 1.08, r * 1.2)).max(y + r * 0.35 - p.y)))
        .or(tr(ell(m, v(r * 0.92, y + r * 0.1, 0.0), v(r * 0.16, r * 0.26, r * 0.26))))
}

/// Weapons keep their brass fittings but have steel blades.
fn steel_above(mut s: S, p: Vec3, y: f32) -> S {
    if p.y > y && s.m == TRIM {
        s.m = STONE;
    }
    s
}

pub fn suit(k: Kind, j: Joint, p: Vec3, s: Skeleton) -> S {
    let m = v(p.x.abs(), p.y, p.z);
    match (k, j) {
        // Pawn: a man-at-arms in a sallet, with spear and shield.
        (Kind::Pawn, Joint::Torso) => cuirass(p, 0.42, 0.72, 0.135, 0.115, 0.06)
            .or(hoops(p, (0.27, 0.43), (0.165, 0.11), 3.0, 0.009)),
        (Kind::Pawn, Joint::Head) => {
            let bowl = ell(p, v(0.0, 0.855, -0.005), v(0.088, 0.1, 0.1));
            let tail = ell(p, v(0.0, 0.8, -0.075), v(0.082, 0.045, 0.1));
            let bevor = ell(p, v(0.0, 0.785, 0.022), v(0.074, 0.068, 0.084));
            st(bevor)
                .or(tr((bevor - 0.005).max((p.y - 0.822).abs() - 0.006)))
                .or(st(bowl.max(0.81 - p.y)).melt(st(tail.max(0.785 - p.y)), 0.03))
                .carve(slab(m, v(0.035, 0.845, 0.09), v(0.036, 0.0065, 0.045), 0.002), EMBER)
                .or(tr(ell(p, v(0.0, 0.865, -0.01), v(0.007, 0.104, 0.108)).max(0.87 - p.y)))
        }
        (Kind::Pawn, Joint::ShoulderL | Joint::ShoulderR) => upper_arm(p, s, 0.044, 1.75),
        (Kind::Pawn, Joint::LegL | Joint::LegR) => harness(p, s.hip, 0.056, 0.14),

        // Rook: a siege knight as broad as a gate, crowned with battlements.
        (Kind::Rook, Joint::Torso) => {
            let a = around(p, 12.0);
            let grille = slab(p, v(0.0, 0.52, 0.2), v(0.085, 0.06, 0.1), 0.02);
            let bars = ((p.x * 30.0).fract().abs() - 0.5).abs() / 30.0 - 0.006;
            cuirass(p, 0.36, 0.95, 0.27, 0.215, 0.15)
                .carve(grille, EMBER)
                .or(tr(bars.max(grille + 0.004).max((p.z - 0.185).abs() - 0.012)))
                .or(hoops(p, (0.24, 0.4), (0.27, 0.21), 3.0, 0.013))
                .or(st(slab(a, v(0.0, 0.95, 0.19), v(0.03, 0.06, 0.018), 0.005)))
        }
        (Kind::Rook, Joint::Head) => {
            let a = around(p, 8.0);
            let bucket = cone(p, 0.95, 1.2, 0.128, 0.142);
            let brass = (bucket - 0.007)
                .max((p.x.abs() - 0.014).min((p.y - 1.1).abs() - 0.02))
                .max(0.03 - p.z);
            st(bucket)
                .or(tr(brass))
                .carve(slab(m, v(0.06, 1.1, 0.14), v(0.05, 0.008, 0.07), 0.002), EMBER)
                .or(st(cone(p, 1.18, 1.22, 0.142, 0.168)))
                .or(tr(hoop(p, 1.215, 0.165, 0.011)))
                .or(st(slab(a, v(0.0, 1.255, 0.15), v(0.036, 0.04, 0.018), 0.005)))
        }
        (Kind::Rook, Joint::ShoulderL | Joint::ShoulderR) => upper_arm(p, s, 0.075, 1.7),
        (Kind::Rook, Joint::LegL | Joint::LegR) => harness(p, s.hip, 0.095, 0.2),

        // Knight: a war-horse in full barding.
        (Kind::Knight, Joint::Torso) => {
            let t = lap((p.z + 0.45) * 7.0);
            let skirt = ell(p, v(0.0, 0.7, -0.04), v(0.222, 0.27, 0.41));
            let shell = (skirt - t * 0.008).max(0.5 - p.y).max(p.z - 0.34);
            let saddle = limb(p, v(0.0, 0.93, -0.2), v(0.0, 0.93, 0.04), 0.075, 0.06);
            destrier(j, p, s)
                .or(S { d: shell * 0.8, m: if t > 0.86 { TRIM } else { STONE } })
                .or(tr((skirt - 0.012).max((p.y - 0.51).abs() - 0.014).max(p.z - 0.35) * 0.8))
                .or(st(saddle))
                .or(tr(slab(p, v(0.0, 0.99, -0.26), v(0.1, 0.07, 0.014), 0.01)))
                .or(tr(slab(p, v(0.0, 0.98, 0.07), v(0.06, 0.055, 0.012), 0.01)))
        }
        (Kind::Knight, Joint::Head) => {
            let (base, poll, nose) = (v(0.0, 0.84, 0.23), v(0.0, 1.2, 0.36), v(0.0, 1.02, 0.6));
            let t = scales(p, base, poll, 6.0);
            let neck = limb(p, base, poll, 0.158, 0.096) - t * 0.009;
            let face = limb(p, poll, nose, 0.1, 0.06);
            let spikes = (0..5)
                .map(|i| {
                    let c = base.lerp(poll, 0.25 + i as f32 * 0.18) + v(0.0, 0.05, -0.1);
                    blade(p, c, c + v(0.0, 0.055, -0.075), Vec3::Y, 0.03, 0.014)
                })
                .fold(f32::MAX, f32::min);
            S { d: neck * 0.85, m: if t > 0.86 { TRIM } else { STONE } }
                .melt(st(face), 0.02)
                .carve(ball(m, v(0.036, 1.02, 0.66), 0.014), EMBER)
                .carve(ell(m, v(0.085, 1.165, 0.43), v(0.03, 0.016, 0.028)), EMBER)
                .or(tr(limb(p, v(0.0, 1.24, 0.43), v(0.0, 1.06, 0.63), 0.02, 0.014)))
                .or(tr(((m - v(0.085, 1.165, 0.43)).length() - 0.036).abs() - 0.006).carve(0.075 - m.x, TRIM))
                .or(st(limb(m, v(0.05, 1.25, 0.33), v(0.065, 1.37, 0.32), 0.032, 0.008)))
                .or(tr(blade(p, v(0.0, 1.2, 0.48), v(0.0, 1.34, 0.76), Vec3::X, 0.03, 0.02)))
                .or(tr(spikes))
        }
        (Kind::Knight, Joint::ShoulderL | Joint::ShoulderR) => destrier(j, p, s)
            .or(st(limb(p, s.shoulder, s.elbow, 0.088, 0.05) - scales(p, s.elbow, s.shoulder, 4.0) * 0.009))
            .or(tr(ell(p, s.elbow + v(0.0, 0.0, 0.03), v(0.045, 0.05, 0.035)))),
        (Kind::Knight, _) => destrier(j, p, s),

        // Bishop: a templar with a mitre-shaped great bascinet and a hooped skirt.
        (Kind::Bishop, Joint::LegL) => hoops(p, (0.0, 0.62), (0.26, 0.125), 8.0, 0.013),
        (Kind::Bishop, Joint::Torso) => cuirass(p, 0.6, 1.02, 0.155, 0.13, 0.07)
            .or(hoops(p, (0.87, 1.03), (0.2, 0.085), 3.0, 0.011)),
        (Kind::Bishop, Joint::Head) => {
            let shell = ell(p, v(0.0, 1.17, 0.0), v(0.1, 0.35, 0.095)).max(1.04 - p.y);
            let snout = limb(p, v(0.0, 1.15, 0.03), v(0.0, 1.12, 0.1), 0.075, 0.03);
            let cross = (p.x.abs() - 0.008).min((p.y - 1.32).abs() - 0.01);
            let cleft = (p.x + (p.y - 1.4) * 0.35).abs() - 0.012;
            st(shell)
                .carve(cleft.max(1.4 - p.y), EMBER)
                .melt(st(snout), 0.015)
                .carve(slab(m, v(0.04, 1.165, 0.1), v(0.036, 0.0065, 0.06), 0.002), EMBER)
                .carve(slab(p, v(0.022, 1.11, 0.12), v(0.003, 0.02, 0.04), 0.001), EMBER)
                .or(tr((shell - 0.006).max(cross).max((p.y - 1.33).abs() - 0.09).max(-p.z)))
                .or(tr((shell - 0.008).max((p.y - 1.215).abs() - 0.012)))
        }
        (Kind::Bishop, Joint::ShoulderL | Joint::ShoulderR) => upper_arm(p, s, 0.044, 1.6),
        (Kind::Bishop, Joint::ElbowL | Joint::ElbowR) => {
            let hand = s.hand + v(0.0, 0.0, 0.03);
            let arm = plate(p, s.elbow, hand, 0.042).or(cuff(p, s, 0.042)).or(fist(p, hand, 0.042));
            if j == Joint::ElbowR { arm.or(steel_above(glaive(p, hand.x, hand.z), p, 1.28)) } else { arm }
        }

        // Queen: a slender harness, hooped gown and a thorn-crowned closed helm.
        (Kind::Queen, Joint::LegL) => {
            let t = tiers(p.y, 0.0, 0.7, 10.0);
            let flare = 0.12 + 0.17 * (1.0 - p.y / 0.7).clamp(0.0, 1.0).powf(1.6);
            let gown = (p.xz().length() - flare - t * 0.011).max(p.y - 0.7).max(-p.y);
            S { d: gown * 0.7, m: if t > 0.84 { TRIM } else { STONE } }
        }
        (Kind::Queen, Joint::Torso) => {
            let a = p.x.atan2(p.z);
            let collar = ((p.xz().length() - 0.09 - (p.y - 1.0) * 0.55).abs() - 0.012)
                .max((p.y - 1.2 + a.cos() * 0.08).max(1.0 - p.y))
                .max(0.9 - a.abs());
            cuirass(p, 0.71, 1.09, 0.13, 0.105, 0.052).or(tr(collar * 0.8))
        }
        (Kind::Queen, Joint::Head) => {
            let a = around(p, 9.0);
            let lean = v(a.x, a.y, a.z - (a.y - 1.31) * 0.28);
            helm(p, 1.225, 0.074, 1.15)
                .or(tr(hoop(p, 1.3, 0.079, 0.012)))
                .or(tr(blade(lean, v(0.0, 1.3, 0.079), v(0.0, 1.46, 0.079), Vec3::X, 0.023, 0.018)))
        }
        (Kind::Queen, Joint::ShoulderL | Joint::ShoulderR) => upper_arm(p, s, 0.036, 1.75),

        // King: towering plate under a crown.
        (Kind::King, Joint::Torso) => cuirass(p, 0.58, 1.17, 0.2, 0.155, 0.085)
            .or(hoops(p, (0.38, 0.61), (0.21, 0.15), 4.0, 0.012)),
        (Kind::King, Joint::Head) => {
            let a = around(p, 8.0);
            helm(p, 1.31, 0.09, 1.2)
                .or(tr((cone(p, 1.375, 1.43, 0.1, 0.108)).max(-cone(p, 1.4, 1.5, 0.085, 0.095))))
                .or(tr(blade(a, v(0.0, 1.42, 0.1), v(0.0, 1.56, 0.116), Vec3::X, 0.036, 0.02)))
                .or(tr(limb(p, v(0.0, 1.4, 0.0), v(0.0, 1.62, 0.0), 0.02, 0.012)))
                .or(tr((Vec2::new(p.xy().distance(Vec2::new(0.0, 1.66)) - 0.045, p.z)).length() - 0.011))
        }
        (Kind::King, Joint::ShoulderL | Joint::ShoulderR) => upper_arm(p, s, 0.06, 1.95),
        (Kind::King, Joint::LegL | Joint::LegR) => harness(p, s.hip, 0.078, 0.2),

        // Forearms already hold the right weapons; give them gauntlets.
        (Kind::Pawn, Joint::ElbowR) => steel_above(footman(j, p, s), p, 1.0).or(cuff(p, s, 0.04)),
        (Kind::Pawn, _) => footman(j, p, s).or(cuff(p, s, 0.04)),
        (Kind::Rook, _) => bastion(j, p, s),
        (Kind::Queen, Joint::LegR) | (Kind::Bishop, Joint::LegR) => st(1.0),
        (Kind::Queen, _) => steel_above(queen(j, p, s), p, s.hand.y + 0.06).or(cuff(p, s, 0.034)),
        (Kind::King, _) => steel_above(king(j, p, s), p, s.hand.y + 0.16).or(cuff(p, s, 0.056)),
    }
}
