//! The camera director: a seat at the board, guided tours past important
//! pieces, and hard cuts during fights. Any manual input takes over at once.

use crate::hall::Look;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug)]
pub struct Shot {
    /// Shots from 100 up cut instead of gliding when the id changes.
    pub id: u32,
    pub eye: Vec3,
    pub look: Vec3,
    pub fov: f32,
}

#[derive(Clone, Debug)]
pub struct Stop {
    pub shot: Shot,
    pub hold: f32,
    pub caption: String,
}

#[derive(Resource)]
pub struct Director {
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    /// Where the seat wants to swing to when the turn changes.
    pub home: f32,
    pub auto: bool,
    pub menu: bool,
    pub fight: Option<Shot>,
    pub tour: VecDeque<Stop>,
    pub shake: f32,
    /// Pointer is over a panel, so wheel and drag belong to the UI.
    pub blocked: bool,
    /// Drops ambient occlusion, light shafts and lens blur for speed.
    pub fast: bool,
    now: Option<Shot>,
}
impl Default for Director {
    fn default() -> Self {
        Director {
            yaw: 0.0, pitch: 0.72, dist: 10.2, home: 0.0, auto: true, menu: true, fight: None,
            tour: VecDeque::new(), shake: 0.0, blocked: false,
            // Browsers often run on the slower of two graphics chips.
            fast: cfg!(target_arch = "wasm32"), now: None,
        }
    }
}
impl Director {
    /// Takes the seat behind one side of the board.
    pub fn sit(&mut self, yaw: f32) {
        self.home = yaw;
        self.pitch = 0.72;
        self.dist = 10.2;
    }
    pub fn caption(&self) -> Option<&str> {
        if self.fight.is_some() { None } else { self.tour.front().map(|s| s.caption.as_str()) }
    }
}

pub struct CameraPlugin;
impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Director>()
            .add_systems(Startup, spawn)
            .add_systems(Update, (steer, direct).chain());
        #[cfg(not(feature = "webgl"))]
        app.add_systems(Update, picture);
    }
}

/// Deepens shadows and adds a little colour back after tone mapping.
fn grading() -> bevy::render::view::ColorGrading {
    let mut g = bevy::render::view::ColorGrading::default();
    g.global.post_saturation = 1.06;
    for s in g.all_sections_mut() {
        s.contrast = 1.085;
    }
    g
}

fn spawn(mut commands: Commands, look: Res<Look>) {
    let mut cam = commands.spawn((
        Camera3d::default(),
        bevy::render::view::Hdr,
        Tonemapping::AgX,
        Bloom { intensity: 0.16, ..Bloom::NATURAL },
        Projection::Perspective(PerspectiveProjection { fov: 0.8, near: 0.05, far: 60.0, ..default() }),
        Transform::from_xyz(0.0, 6.0, 12.0).looking_at(Vec3::ZERO, Vec3::Y),
        bevy::camera::Exposure { ev100: 9.5 },
        grading(),
    ));
    let _ = &look;
    #[cfg(not(feature = "webgl"))]
    {
        use bevy::anti_alias::taa::TemporalAntiAliasing;
        use bevy::light::GeneratedEnvironmentMapLight;
        cam.insert((
            Msaa::Off,
            TemporalAntiAliasing::default(),
            GeneratedEnvironmentMapLight {
                environment_map: look.environment.clone(),
                intensity: 900.0,
                ..default()
            },
        ));
    }
    #[cfg(feature = "webgl")]
    cam.insert(Msaa::Sample4);
}

/// Adds or removes the costly effects when the picture setting changes.
#[cfg(not(feature = "webgl"))]
fn picture(
    d: Res<Director>, cam: Single<Entity, With<Camera3d>>, mut commands: Commands,
    mut now: Local<Option<bool>>,
) {
    use bevy::light::VolumetricFog;
    use bevy::pbr::{ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel};
    if *now == Some(d.fast) {
        return;
    }
    *now = Some(d.fast);
    let mut c = commands.entity(*cam);
    if d.fast {
        c.remove::<(VolumetricFog, ScreenSpaceAmbientOcclusion)>();
    } else {
        c.insert((
            VolumetricFog { ambient_intensity: 0.0, step_count: 24, jitter: 0.5, ..default() },
            ScreenSpaceAmbientOcclusion {
                quality_level: ScreenSpaceAmbientOcclusionQualityLevel::Medium,
                ..default()
            },
        ));
    }
}

fn steer(
    mut d: ResMut<Director>, time: Res<Time>, keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>, motion: Res<AccumulatedMouseMotion>,
    wheel: Res<AccumulatedMouseScroll>, pads: Query<&Gamepad>,
) {
    if d.menu {
        return;
    }
    let dt = time.delta_secs();
    let mut turn = Vec2::ZERO;
    let mut zoom = 0.0;
    if !d.blocked && (mouse.pressed(MouseButton::Right) || mouse.pressed(MouseButton::Middle)) {
        turn += motion.delta * Vec2::new(-0.006, 0.005);
    }
    if !d.blocked {
        // Browsers report pixels, desktops report lines.
        zoom -= wheel.delta.y.clamp(-3.0, 3.0) * 0.5;
    }
    let axis = |a, b| keys.pressed(a) as i32 as f32 - keys.pressed(b) as i32 as f32;
    turn.x += axis(KeyCode::KeyE, KeyCode::KeyQ) * 1.6 * dt;
    turn.y += axis(KeyCode::KeyR, KeyCode::KeyF) * 1.0 * dt;
    zoom += axis(KeyCode::Minus, KeyCode::Equal) * 7.0 * dt;
    for p in &pads {
        let s = p.right_stick();
        let s = s * s.length();
        turn += Vec2::new(-s.x, s.y) * Vec2::new(2.6, 1.6) * dt;
        let t = |b| p.get(b).unwrap_or(0.0);
        zoom += (t(GamepadButton::LeftTrigger2) - t(GamepadButton::RightTrigger2)) * 8.0 * dt;
    }
    if turn.length() > 1e-4 || zoom.abs() > 1e-4 {
        d.tour.clear();
        d.yaw += turn.x;
        d.home = d.yaw;
        d.pitch = (d.pitch + turn.y).clamp(0.08, 1.5);
        d.dist = (d.dist + zoom).clamp(2.6, 13.5);
    }
}

fn direct(
    mut d: ResMut<Director>, time: Res<Time>,
    cam: Single<(Entity, &mut Transform, &mut Projection), With<Camera3d>>,
    mut commands: Commands,
) {
    let dt = time.delta_secs().min(0.05);
    let t = time.elapsed_secs();
    let (camera, mut place, mut lens) = cam.into_inner();

    // Swing the short way round to the current home seat.
    let gap = (d.home - d.yaw + PI).rem_euclid(TAU) - PI;
    d.yaw += gap * (1.0 - (-2.2 * dt).exp());

    let seat = |yaw: f32, pitch: f32, dist: f32, look: Vec3| {
        let dir = Quat::from_euler(EulerRot::YXZ, yaw, -pitch, 0.0) * Vec3::Z;
        Shot { id: 0, eye: look + dir * dist, look, fov: 0.8 }
    };
    let want = if d.menu {
        let mut s = seat(t * 0.06, 0.2 + (t * 0.11).sin() * 0.08, 6.9, Vec3::new(0.0, 0.8, 0.0));
        s.fov = 0.72;
        s
    } else if let Some(f) = d.fight {
        d.tour.clear();
        f
    } else if let Some(stop) = d.tour.front_mut() {
        stop.hold -= dt;
        let mut s = stop.shot;
        // Drift slowly around the subject so the shot is never static.
        let swing = Quat::from_rotation_y((stop.hold * 0.12).sin() * 0.5);
        s.eye = s.look + swing * (s.eye - s.look);
        if stop.hold <= 0.0 {
            d.tour.pop_front();
        }
        s
    } else {
        // Closer views look at the pieces, wide views at the board.
        let look = Vec3::Y * (0.15 + (10.0 - d.dist).max(0.0) * 0.05);
        seat(d.yaw + (t * 0.17).sin() * 0.02, d.pitch, d.dist, look)
    };

    let cut = |a: &Shot| want.id >= 100 && a.id >= 100 && a.id != want.id;
    let mut now = match d.now {
        Some(n) if !cut(&n) => {
            let rate = if want.id >= 100 { 6.0 } else { 2.6 };
            let k = 1.0 - (-rate * dt).exp();
            Shot {
                id: want.id,
                eye: n.eye.lerp(want.eye, k),
                look: n.look.lerp(want.look, k),
                fov: n.fov + (want.fov - n.fov) * k,
            }
        }
        _ => want,
    };
    d.now = Some(now);

    d.shake *= (-4.5 * dt).exp();
    let s = d.shake * d.shake * 0.09;
    now.eye += Vec3::new((t * 61.0).sin(), (t * 53.0).cos(), (t * 47.0).sin()) * s;
    *place = Transform::from_translation(now.eye).looking_at(now.look, Vec3::Y);
    place.rotate_local_z((t * 41.0).sin() * s * 0.25);
    if let Projection::Perspective(p) = &mut *lens {
        // Keep the whole board visible on narrow (portrait) windows.
        let widen = (1.25 / p.aspect_ratio).max(1.0);
        p.fov = 2.0 * ((now.fov * 0.5).tan() * widen).atan();
    }
    #[cfg(feature = "webgl")]
    let _ = (camera, &mut commands);
    #[cfg(not(feature = "webgl"))]
    {
        // Lens blur only matters up close, and it is costly, so wide views skip it.
        use bevy::post_process::dof::{DepthOfField, DepthOfFieldMode};
        if !d.fast && (want.id > 0 || d.menu) {
            commands.entity(camera).insert(DepthOfField {
                // Browsers lack a shader feature that the bokeh passes need.
                mode: if cfg!(target_arch = "wasm32") {
                    DepthOfFieldMode::Gaussian
                } else {
                    DepthOfFieldMode::Bokeh
                },
                focal_distance: now.eye.distance(now.look),
                aperture_f_stops: 1.2,
                max_depth: 40.0,
                ..default()
            });
        } else {
            commands.entity(camera).remove::<DepthOfField>();
        }
    }
}
