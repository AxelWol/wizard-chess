//! Turns sculpted parts into posable statues standing on the board.

use crate::hall::{StoneMat, livery, square_pos, stone_material};
use crate::play::Setup;
use crate::sculpt::{Joint, Skin, Statue as Sculpture, build_statue, pebble, skeleton};
use crate::stage::Stage;
use bevy::prelude::*;
use chess_core::{Board, Color as Side, Kind, Sq};
use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::{Arc, Mutex};

/// Mesh detail: the edge length of one sculpting cell.
const CELL: f32 = if cfg!(target_arch = "wasm32") { 0.0135 } else { 0.0095 };

pub struct KindMeshes {
    parts: Vec<(Joint, Handle<Mesh>)>,
    pub fragments: Vec<(Handle<Mesh>, Vec3)>,
    /// Plate only: torso after one blow, torso after two, battered helm.
    pub dents: Vec<Handle<Mesh>>,
}
#[derive(Resource)]
pub struct Library {
    kinds: HashMap<(Skin, Kind), KindMeshes>,
    pub pebbles: Vec<Handle<Mesh>>,
    stone: [Handle<StoneMat>; 2],
    plate: [Handle<StoneMat>; 2],
    /// What newly placed pieces are made of.
    pub skin: Skin,
}
impl Library {
    pub fn meshes(&self, skin: Skin, kind: Kind) -> &KindMeshes {
        &self.kinds[&(skin, kind)]
    }
    pub fn material(&self, skin: Skin, side: Side) -> &Handle<StoneMat> {
        match skin {
            Skin::Stone => &self.stone[side.idx()],
            Skin::Plate => &self.plate[side.idx()],
        }
    }
    /// Takes over finished sculptures; returns the number of triangles.
    fn shelve(&mut self, skin: Skin, s: Sculpture, meshes: &mut Assets<Mesh>) -> usize {
        let mut triangles = 0;
        let parts = s
            .parts
            .into_iter()
            .map(|p| {
                triangles += p.mesh.indices().map_or(0, |i| i.len() / 3);
                (p.joint, meshes.add(p.mesh))
            })
            .collect();
        let fragments = s.fragments.into_iter().map(|f| (meshes.add(f.mesh), f.centre)).collect();
        let dents = s.dents.into_iter().map(|m| meshes.add(m)).collect();
        self.kinds.insert((skin, s.kind), KindMeshes { parts, fragments, dents });
        triangles
    }
}

/// Armour is made the first time it is chosen: in the background on Windows,
/// one kind per frame in a browser.
#[derive(Resource, Default)]
struct Forge {
    started: bool,
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    next: usize,
    done: Arc<Mutex<Vec<Sculpture>>>,
}

/// Joint rotations (Euler radians) plus an offset and lean for the whole body.
#[derive(Clone, Copy, Default, Debug)]
pub struct Pose {
    pub rot: [Vec3; 8],
    pub off: Vec3,
    pub lean: Vec3,
}
impl Pose {
    pub fn j(mut self, j: Joint, x: f32, y: f32, z: f32) -> Self {
        self.rot[j as usize] = Vec3::new(x, y, z);
        self
    }
    pub fn off(mut self, x: f32, y: f32, z: f32) -> Self {
        self.off = Vec3::new(x, y, z);
        self
    }
    pub fn lean(mut self, x: f32, y: f32, z: f32) -> Self {
        self.lean = Vec3::new(x, y, z);
        self
    }
    pub fn mix(&self, o: &Pose, t: f32) -> Pose {
        let mut p = *self;
        for (a, b) in p.rot.iter_mut().zip(&o.rot) {
            *a = a.lerp(*b, t);
        }
        p.off = self.off.lerp(o.off, t);
        p.lean = self.lean.lerp(o.lean, t);
        p
    }
}

#[derive(Component)]
pub struct Statue {
    pub kind: Kind,
    pub side: Side,
    pub skin: Skin,
    pub pose: Pose,
    pub rig: Entity,
    pub joints: [Option<Entity>; 8],
    /// Phase offset so the army doesn't breathe in unison.
    phase: f32,
}

#[derive(Resource, Default)]
pub struct Field {
    pub at: HashMap<Sq, Entity>,
}

pub struct StatuePlugin;
impl Plugin for StatuePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Field>()
            .init_resource::<Forge>()
            .add_systems(PreStartup, carve_library)
            .add_systems(PreUpdate, dress)
            .add_systems(PostUpdate, apply_pose.before(TransformSystems::Propagate));
    }
}

fn sculpt_all() -> Vec<Sculpture> {
    #[cfg(not(target_arch = "wasm32"))]
    return std::thread::scope(|s| {
        let jobs = Kind::ALL.map(|k| s.spawn(move || build_statue(Skin::Stone, k, CELL)));
        jobs.into_iter().map(|j| j.join().expect("sculpting failed")).collect()
    });
    #[cfg(target_arch = "wasm32")]
    Kind::ALL.map(|k| build_statue(Skin::Stone, k, CELL)).into()
}

fn carve_library(
    mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StoneMat>>,
) {
    let start = bevy::platform::time::Instant::now();
    let mut dye = |skin| [Side::White, Side::Black].map(|c| mats.add(stone_material(livery(skin, c))));
    let mut lib = Library {
        kinds: HashMap::new(),
        pebbles: (0..5).map(|i| meshes.add(pebble(i + 1))).collect(),
        stone: dye(Skin::Stone),
        plate: dye(Skin::Plate),
        skin: Skin::Stone,
    };
    let triangles: usize =
        sculpt_all().into_iter().map(|s| lib.shelve(Skin::Stone, s, &mut meshes)).sum();
    info!("sculpted six statues, {triangles} triangles, in {:?}", start.elapsed());
    commands.insert_resource(lib);
}

/// Forges armour when it is first wanted, then changes the skin of everything
/// on the board as soon as no piece is moving.
fn dress(
    mut commands: Commands, setup: Res<Setup>, stage: Res<Stage>, mut forge: ResMut<Forge>,
    mut lib: ResMut<Library>, mut meshes: ResMut<Assets<Mesh>>, mut field: ResMut<Field>,
    statues: Query<&Statue>,
) {
    let want = setup.skin;
    if lib.skin == want {
        return;
    }
    if want == Skin::Plate && Kind::ALL.iter().any(|&k| !lib.kinds.contains_key(&(want, k))) {
        #[cfg(not(target_arch = "wasm32"))]
        if !forge.started {
            for k in Kind::ALL {
                let done = forge.done.clone();
                std::thread::spawn(move || {
                    let s = build_statue(Skin::Plate, k, CELL);
                    done.lock().unwrap().push(s);
                });
            }
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(&k) = Kind::ALL.get(forge.next) {
            forge.next += 1;
            forge.done.lock().unwrap().push(build_statue(Skin::Plate, k, CELL));
        }
        if !forge.started {
            forge.started = true;
            info!("forging armour");
        }
        let ready: Vec<_> = forge.done.lock().unwrap().drain(..).collect();
        for s in ready {
            let kind = s.kind;
            let n = lib.shelve(want, s, &mut meshes);
            info!("forged {kind:?}, {n} triangles");
        }
        return;
    }
    if stage.busy() {
        return;
    }
    lib.skin = want;
    for (&sq, e) in field.at.iter_mut() {
        let Ok(s) = statues.get(*e) else { continue };
        commands.entity(*e).despawn();
        *e = spawn_statue(&mut commands, &lib, s.kind, s.side, square_pos(sq));
    }
}

pub fn home_yaw(side: Side) -> f32 {
    if side == Side::White { PI } else { 0.0 }
}

pub fn spawn_statue(
    commands: &mut Commands, lib: &Library, kind: Kind, side: Side, pos: Vec3,
) -> Entity {
    let skel = skeleton(kind);
    let skin = lib.skin;
    let mat = lib.material(skin, side);
    let rig = commands.spawn((Transform::default(), Visibility::default())).id();
    let mut joints: [Option<Entity>; 8] = [None; 8];
    for (joint, mesh) in &lib.meshes(skin, kind).parts {
        let parent_pivot = joint.parent().map_or(Vec3::ZERO, |p| skel.pivot(p));
        let e = commands
            .spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_translation(skel.pivot(*joint) - parent_pivot),
            ))
            .id();
        let parent = joint.parent().and_then(|p| joints[p as usize]).unwrap_or(rig);
        commands.entity(parent).add_child(e);
        joints[*joint as usize] = Some(e);
    }
    commands
        .spawn((
            Statue {
                kind,
                side,
                skin,
                pose: Pose::default(),
                rig,
                joints,
                phase: pos.x * 1.7 + pos.z * 2.3,
            },
            Transform::from_translation(pos).with_rotation(Quat::from_rotation_y(home_yaw(side))),
            Visibility::default(),
        ))
        .add_child(rig)
        .id()
}

/// Clears the board and sets up `board` afresh.
pub fn muster(
    commands: &mut Commands, lib: &Library, field: &mut Field, old: &Query<Entity, With<Statue>>,
    board: &Board,
) {
    for e in old {
        commands.entity(e).despawn();
    }
    field.at = board
        .pieces()
        .map(|(s, p)| (s, spawn_statue(commands, lib, p.kind, p.side(), square_pos(s))))
        .collect();
}

trait PieceSide {
    fn side(&self) -> Side;
}
impl PieceSide for chess_core::Piece {
    fn side(&self) -> Side {
        self.color
    }
}

fn euler(v: Vec3) -> Quat {
    Quat::from_euler(EulerRot::YXZ, v.y, v.x, v.z)
}

fn apply_pose(statues: Query<&Statue>, mut parts: Query<&mut Transform>, time: Res<Time>) {
    let t = time.elapsed_secs();
    for s in &statues {
        if let Ok(mut r) = parts.get_mut(s.rig) {
            r.translation = s.pose.off;
            r.rotation = euler(s.pose.lean);
        }
        for j in Joint::ALL {
            let Some(mut tr) = s.joints[j as usize].and_then(|e| parts.get_mut(e).ok()) else {
                continue;
            };
            // A slow breath keeps idle statues uncannily alive.
            let breath = (t * 0.9 + s.phase).sin();
            let idle = match j {
                Joint::Torso => Vec3::new(breath * 0.008, (t * 0.31 + s.phase).sin() * 0.012, 0.0),
                Joint::Head => {
                    let glance = (t * 0.23 + s.phase * 1.9).sin();
                    Vec3::new(breath * 0.02, glance * glance * glance * 0.35, 0.0)
                }
                _ => Vec3::ZERO,
            };
            tr.rotation = euler(s.pose.rot[j as usize] + idle);
        }
    }
}
