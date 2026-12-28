//! Sparks, dust, flames and tumbling rubble.

use crate::hall::{Brazier, Look, StoneMat};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;

/// Time scale for fights and debris; drops below 1 for slow motion.
#[derive(Resource)]
pub struct Pace(pub f32);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fx {
    Dust,
    Ember,
    Spirit,
    Flame,
}
const LEVELS: usize = 10;

#[derive(Resource)]
struct FxLib {
    quad: Handle<Mesh>,
    mats: Vec<Handle<StandardMaterial>>,
}

#[derive(Component)]
struct Particle {
    kind: Fx,
    vel: Vec3,
    age: f32,
    life: f32,
    size: f32,
}

/// A loose chunk of statue.
#[derive(Component)]
pub struct Debris {
    pub vel: Vec3,
    pub spin: Vec3,
    pub age: f32,
    pub life: f32,
    /// Height of the centre when lying on the ground.
    pub rest: f32,
}

/// Molten break faces that cool to dark stone; the material is removed once cold.
#[derive(Resource, Default)]
pub struct Cooling(pub Vec<(Handle<StoneMat>, f32)>);

#[derive(Message)]
pub struct Burst {
    pub kind: Fx,
    pub at: Vec3,
    pub dir: Vec3,
    pub spread: f32,
    pub speed: f32,
    pub count: u32,
    pub size: f32,
}

#[derive(Resource)]
pub struct Rng(u32);
impl Rng {
    /// Uniform in 0..1.
    pub fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
    pub fn vec(&mut self) -> Vec3 {
        Vec3::new(self.unit(), self.unit(), self.unit()) * 2.0 - 1.0
    }
}

pub struct FxPlugin;
impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Pace(1.0))
            .insert_resource(Rng(0x1234_5677))
            .init_resource::<Cooling>()
            .add_message::<Burst>()
            .add_systems(Startup, setup)
            .add_systems(Update, (flames, burst, particles, debris, cool).chain());
    }
}

fn setup(
    mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>, look: Res<Look>,
) {
    let mut all = Vec::new();
    for kind in [Fx::Dust, Fx::Ember, Fx::Spirit, Fx::Flame] {
        for i in 0..LEVELS {
            let t = i as f32 / (LEVELS - 1) as f32;
            let fade = 1.0 - t;
            let (c, a, mode) = match kind {
                Fx::Dust => (
                    LinearRgba::rgb(0.13, 0.115, 0.1),
                    0.34 * fade * (t * 6.0 + 0.3).min(1.0),
                    AlphaMode::Blend,
                ),
                Fx::Ember => {
                    (LinearRgba::rgb(16.0, 4.5 * fade + 0.6, 0.7 * fade), fade, AlphaMode::Add)
                }
                Fx::Spirit => {
                    (LinearRgba::rgb(2.0 * fade, 6.0 * fade + 1.0, 13.0), fade, AlphaMode::Add)
                }
                Fx::Flame => (
                    LinearRgba::rgb(5.0, 2.1 * fade + 0.35, 0.5 * fade * fade),
                    0.5 * fade * (t * 8.0 + 0.2).min(1.0),
                    AlphaMode::Add,
                ),
            };
            all.push(mats.add(StandardMaterial {
                base_color: c.with_alpha(a).into(),
                base_color_texture: Some(look.soft.clone()),
                alpha_mode: mode,
                unlit: true,
                cull_mode: None,
                fog_enabled: false,
                ..default()
            }));
        }
    }
    commands.insert_resource(FxLib { quad: meshes.add(Rectangle::new(1.0, 1.0)), mats: all });
}

fn flames(
    q: Query<&GlobalTransform, With<Brazier>>, mut out: MessageWriter<Burst>, time: Res<Time>,
    mut debt: Local<f32>,
) {
    *debt += time.delta_secs() * 26.0;
    let n = (*debt as u32).min(4);
    *debt = debt.fract();
    if n == 0 {
        return;
    }
    for t in &q {
        out.write(Burst {
            kind: Fx::Flame,
            at: t.translation() - Vec3::Y * 0.42,
            dir: Vec3::Y,
            spread: 0.16,
            speed: 0.95,
            count: n,
            size: 0.44,
        });
    }
}

fn burst(
    mut commands: Commands, mut events: MessageReader<Burst>, lib: Res<FxLib>, mut rng: ResMut<Rng>,
) {
    for b in events.read() {
        for _ in 0..b.count {
            let wide = rng.vec();
            let vel = (b.dir + wide * b.spread) * b.speed * (0.4 + 0.9 * rng.unit());
            let (life, jitter) = match b.kind {
                Fx::Dust => (1.2 + rng.unit() * 1.6, 0.16),
                Fx::Flame => (0.5 + rng.unit() * 0.5, 0.17),
                _ => (0.35 + rng.unit() * 0.9, 0.03),
            };
            let shift = rng.vec() * jitter;
            let size = b.size * (0.6 + 0.8 * rng.unit());
            commands.spawn((
                Particle { kind: b.kind, vel, age: 0.0, life, size },
                Mesh3d(lib.quad.clone()),
                MeshMaterial3d(lib.mats[b.kind as usize * LEVELS].clone()),
                Transform::from_translation(b.at + shift).with_scale(Vec3::splat(size * 0.5)),
                NotShadowCaster,
                NotShadowReceiver,
            ));
        }
    }
}

fn particles(
    mut commands: Commands, time: Res<Time>, pace: Res<Pace>, lib: Res<FxLib>,
    cam: Single<&GlobalTransform, With<Camera3d>>,
    mut q: Query<(Entity, &mut Particle, &mut Transform, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let real = time.delta_secs();
    let face = cam.compute_transform().rotation;
    for (e, mut p, mut t, mut m) in &mut q {
        let dt = if p.kind == Fx::Flame { real } else { real * pace.0 };
        p.age += dt;
        let k = p.age / p.life;
        if k >= 1.0 {
            commands.entity(e).despawn();
            continue;
        }
        t.rotation = face;
        match p.kind {
            Fx::Dust => {
                p.vel *= 1.0 - (2.6 * dt).min(1.0);
                p.vel.y += 0.06 * dt;
                t.scale = Vec3::splat(p.size * (0.5 + 1.7 * k.sqrt()));
            }
            Fx::Flame => {
                p.vel.x *= 1.0 - (2.0 * dt).min(1.0);
                p.vel.z *= 1.0 - (2.0 * dt).min(1.0);
                t.scale = Vec3::splat(p.size * (1.0 - k * 0.75));
            }
            _ => {
                p.vel.y -= 5.5 * dt;
                if t.translation.y < 0.012 && p.vel.y < 0.0 {
                    p.vel.y *= -0.35;
                    p.vel.x *= 0.5;
                    p.vel.z *= 0.5;
                }
                // Stretch along the motion so sparks read as streaks.
                let v = p.vel;
                let side = face * Vec3::Z;
                let flat = v - side * v.dot(side);
                if flat.length() > 0.05 {
                    let x = flat.normalize();
                    t.rotation = Quat::from_mat3(&Mat3::from_cols(x, side.cross(x), side));
                }
                let s = p.size * (1.0 - k * 0.6);
                t.scale = Vec3::new(s * (1.0 + flat.length() * 2.2), s, s);
            }
        }
        t.translation += p.vel * dt;
        let level = ((k * LEVELS as f32) as usize).min(LEVELS - 1);
        let want = &lib.mats[p.kind as usize * LEVELS + level];
        if m.0 != *want {
            m.0 = want.clone();
        }
    }
}

/// Ground height under a point: the board, then the steps of the plinth.
fn ground(p: Vec3) -> f32 {
    let e = p.x.abs().max(p.z.abs());
    match e {
        e if e < 4.75 => 0.0,
        e if e < 5.4 => -0.2,
        e if e < 6.1 => -0.44,
        _ => -0.7,
    }
}

fn debris(
    mut commands: Commands, time: Res<Time>, pace: Res<Pace>,
    mut q: Query<(Entity, &mut Debris, &mut Transform)>,
) {
    let dt = (time.delta_secs() * pace.0).min(0.033);
    for (e, mut d, mut t) in &mut q {
        d.age += dt;
        if d.age > d.life {
            // Crumble: sink into the floor instead of vanishing.
            t.translation.y -= 0.35 * dt;
            t.scale *= 1.0 - 0.9 * dt;
            if d.age > d.life + 1.6 {
                commands.entity(e).despawn();
            }
            continue;
        }
        d.vel.y -= 7.5 * dt;
        t.translation += d.vel * dt;
        let spin = d.spin * dt;
        t.rotation = (Quat::from_scaled_axis(spin) * t.rotation).normalize();
        let floor = ground(t.translation) + d.rest;
        if t.translation.y < floor {
            t.translation.y = floor;
            if d.vel.y < -0.5 {
                d.vel.y *= -0.28;
                d.vel.x *= 0.62;
                d.vel.z *= 0.62;
                d.spin *= 0.5;
            } else {
                d.vel = Vec3::ZERO;
                d.spin *= 1.0 - (9.0 * dt).min(1.0);
            }
        }
    }
}

fn cool(
    mut list: ResMut<Cooling>, mut mats: ResMut<Assets<StoneMat>>, time: Res<Time>, pace: Res<Pace>,
) {
    let dt = time.delta_secs() * pace.0;
    list.0.retain_mut(|(h, heat)| {
        *heat -= dt * 0.32;
        if let Some(m) = mats.get_mut(h.id()) {
            m.extension.data.state.x = heat.max(0.0).powi(2) * 1.4;
        }
        *heat > 0.0
    });
}
