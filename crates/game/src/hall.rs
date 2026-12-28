//! The drowned observatory: board, architecture, orrery, lights and materials.

use crate::sculpt::{Skin, hash, lathe, stoned, sweep, tile};
use bevy::asset::{RenderAssetUsages, embedded_asset};
use bevy::image::ImageSampler;
use bevy::light::{FogVolume, NotShadowCaster, NotShadowReceiver, VolumetricLight};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat, TextureViewDescriptor,
    TextureViewDimension,
};
use bevy::shader::ShaderRef;
use chess_core::{Color as Side, Sq};
use std::f32::consts::{PI, TAU};

pub type StoneMat = ExtendedMaterial<StandardMaterial, StoneExt>;

#[derive(Clone, Copy, Debug, Default, ShaderType, Reflect)]
pub struct StoneData {
    pub base: Vec4,
    pub vein: Vec4,
    pub trim: Vec4,
    pub glow: Vec4,
    /// scale, roughness, vein amount, bump strength
    pub params: Vec4,
    /// ember level, crack glow, wetness, 1 for broken pieces (glow only in cracks)
    pub state: Vec4,
    /// x: 1 for plate armour, 0 for stone; y: 1 to imitate reflections (WebGL2), z: metalness
    pub skin: Vec4,
}
#[derive(Asset, AsBindGroup, Clone, Debug, Default, Reflect)]
pub struct StoneExt {
    #[uniform(100)]
    pub data: StoneData,
}
impl MaterialExtension for StoneExt {
    fn fragment_shader() -> ShaderRef {
        "embedded://wizard_chess/stone.wgsl".into()
    }
}

pub fn stone_material(mut data: StoneData) -> StoneMat {
    data.skin.y = if cfg!(feature = "webgl") { 1.0 } else { 0.0 };
    StoneMat { base: StandardMaterial::default(), extension: StoneExt { data } }
}

fn rgb(r: f32, g: f32, b: f32) -> Vec4 {
    Vec4::new(r, g, b, 1.0)
}

/// Pale alabaster with bronze, or black basalt with copper.
pub fn army(side: Side) -> StoneData {
    match side {
        Side::White => StoneData {
            base: rgb(0.78, 0.73, 0.64),
            vein: rgb(0.3, 0.23, 0.15),
            trim: rgb(0.83, 0.58, 0.25),
            glow: rgb(1.5, 4.0, 7.5),
            params: Vec4::new(3.2, 0.33, 0.85, 0.006),
            state: Vec4::new(1.0, 0.0, 0.0, 0.0),
            skin: Vec4::ZERO,
        },
        Side::Black => StoneData {
            base: rgb(0.06, 0.056, 0.06),
            vein: rgb(0.2, 0.17, 0.16),
            trim: rgb(0.78, 0.33, 0.17),
            glow: rgb(9.0, 2.2, 0.35),
            params: Vec4::new(3.6, 0.27, 0.6, 0.006),
            state: Vec4::new(1.0, 0.0, 0.0, 0.0),
            skin: Vec4::ZERO,
        },
    }
}

/// The same armies in either skin. Plate is polished steel with gilt edges, or
/// blackened steel with copper ones.
pub fn livery(skin: Skin, side: Side) -> StoneData {
    let stone = army(side);
    match (skin, side) {
        (Skin::Stone, _) => stone,
        (Skin::Plate, Side::White) => StoneData {
            // Satin rather than mirror, so the light side stays light from any angle.
            base: rgb(0.84, 0.86, 0.9),
            trim: rgb(0.95, 0.68, 0.28),
            params: Vec4::new(3.2, 0.26, 0.0, 0.003),
            skin: Vec4::new(1.0, 0.0, 0.76, 0.0),
            ..stone
        },
        (Skin::Plate, Side::Black) => StoneData {
            base: rgb(0.2, 0.205, 0.23),
            trim: rgb(0.9, 0.36, 0.17),
            params: Vec4::new(3.2, 0.24, 0.0, 0.003),
            skin: Vec4::new(1.0, 0.0, 0.95, 0.0),
            ..stone
        },
    }
}

pub fn square_pos(s: Sq) -> Vec3 {
    Vec3::new((s & 7) as f32 - 3.5, 0.0, 3.5 - (s >> 3) as f32)
}
pub fn square_at(p: Vec3) -> Option<Sq> {
    let (f, r) = ((p.x + 4.0).floor() as i32, (4.0 - p.z).floor() as i32);
    chess_core::sq(f, r)
}

#[derive(Resource)]
pub struct Look {
    pub soft: Handle<Image>,
    pub glow_disc: Handle<Image>,
    pub glow_ring: Handle<Image>,
    pub glow_square: Handle<Image>,
    pub environment: Handle<Image>,
}

#[derive(Component)]
pub struct Spin {
    axis: Vec3,
    speed: f32,
}
#[derive(Component)]
pub struct Flicker {
    base: f32,
    phase: f32,
}
#[derive(Component)]
pub struct Brazier;

pub struct HallPlugin;
impl Plugin for HallPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "stone.wgsl");
        app.add_plugins(MaterialPlugin::<StoneMat>::default())
            .add_systems(PreStartup, make_look)
            .add_systems(Startup, (build_board, build_hall, build_orrery, build_lights))
            .add_systems(Update, (spin, flicker));
    }
}

/// Square greyscale-alpha sprite computed from a function of radius-like coords.
fn sprite(images: &mut Assets<Image>, f: impl Fn(Vec2) -> f32) -> Handle<Image> {
    const N: usize = 96;
    let mut data = Vec::with_capacity(N * N * 4);
    for y in 0..N {
        for x in 0..N {
            let p = (Vec2::new(x as f32, y as f32) + 0.5) / N as f32 * 2.0 - 1.0;
            let a = f(p).clamp(0.0, 1.0);
            data.extend([255, 255, 255, (a * 255.0) as u8]);
        }
    }
    let size = Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 1 };
    let mut img = Image::new(
        size,
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::linear();
    images.add(img)
}

/// Reflections come from a painted cube map: dark vault, moonlit windows, warm floor glow.
fn environment(images: &mut Assets<Image>) -> Handle<Image> {
    const N: u32 = 128;
    let mut data: Vec<u8> = Vec::with_capacity((N * N * 6 * 8) as usize);
    for face in 0..6 {
        for y in 0..N {
            for x in 0..N {
                let u = (x as f32 + 0.5) / N as f32 * 2.0 - 1.0;
                let w = (y as f32 + 0.5) / N as f32 * 2.0 - 1.0;
                let d = match face {
                    0 => Vec3::new(1.0, -w, -u),
                    1 => Vec3::new(-1.0, -w, u),
                    2 => Vec3::new(u, 1.0, w),
                    3 => Vec3::new(u, -1.0, -w),
                    4 => Vec3::new(u, -w, 1.0),
                    _ => Vec3::new(-u, -w, -1.0),
                }
                .normalize();
                let around = d.x.atan2(d.z) / TAU * 12.0;
                let window = (1.0 - ((around - around.round()).abs() * 4.4).powi(6)).max(0.0)
                    * ((d.y - 0.12) * 14.0).clamp(0.0, 1.0)
                    * ((0.62 - d.y) * 7.0).clamp(0.0, 1.0);
                let warm = (1.0 - (d.y + 0.05).abs() * 4.0).max(0.0);
                let lamp = d.y.max(0.0).powi(60) * 9.0;
                let c = Vec3::new(0.018, 0.02, 0.03)
                    + Vec3::new(0.5, 0.75, 1.25) * window * 1.5
                    + Vec3::new(1.0, 0.45, 0.16) * (warm * 0.2 + lamp);
                for v in [c.x, c.y, c.z, 1.0] {
                    data.extend(half_bits(v).to_le_bytes());
                }
            }
        }
    }
    let mut img = Image::new(
        Extent3d { width: N, height: N, depth_or_array_layers: 6 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    images.add(img)
}
/// f32 to IEEE half for non-negative, in-range values.
fn half_bits(v: f32) -> u16 {
    if v < 6.2e-5 {
        return (v * 16_777_216.0) as u16;
    }
    ((v.to_bits() >> 13) - ((127 - 15) << 10)) as u16
}

fn make_look(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let i = &mut *images;
    commands.insert_resource(Look {
        soft: sprite(i, |p| (1.0 - p.length()).max(0.0).powi(2)),
        glow_disc: sprite(i, |p| {
            let r = p.length();
            (1.0 - (r / 0.34).powi(6)).max(0.0) * 0.8 + (1.0 - r).max(0.0).powi(3) * 0.5
        }),
        glow_ring: sprite(i, |p| {
            let r = p.length();
            let ticks = ((p.y.atan2(p.x) * 8.0 / PI).fract().abs() < 0.5) as u32 as f32;
            let line = |at: f32, w: f32| (1.0 - ((r - at) / w).abs()).max(0.0);
            line(0.86, 0.05) + line(0.72, 0.03) * 0.7 + line(0.79, 0.045) * ticks * 0.5
                + line(0.8, 0.3) * 0.22
        }),
        glow_square: sprite(i, |p| {
            let e = p.x.abs().max(p.y.abs());
            let corner = (p.x.abs().min(p.y.abs()) > 0.55) as u32 as f32;
            ((e - 0.55) / 0.4).clamp(0.0, 1.0).powi(2) * 0.55
                + (e > 0.88) as u32 as f32 * corner * 0.6
        }),
        environment: environment(i),
    });
}

fn build_board(
    mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StoneMat>>,
) {
    let pale = mats.add(stone_material(StoneData {
        base: rgb(0.6, 0.54, 0.44),
        vein: rgb(0.22, 0.16, 0.1),
        params: Vec4::new(1.5, 0.2, 0.8, 0.0025),
        ..army(Side::White)
    }));
    let dark = mats.add(stone_material(StoneData {
        base: rgb(0.035, 0.045, 0.05),
        vein: rgb(0.25, 0.27, 0.25),
        params: Vec4::new(1.5, 0.16, 0.8, 0.0025),
        ..army(Side::Black)
    }));
    let variants: Vec<_> = (0..8)
        .map(|i| meshes.add(tile(Vec3::new(0.497, 0.1, 0.497), 0.014, i as f32 * 2.9)))
        .collect();
    for s in 0..64u8 {
        let black = (s + (s >> 3)) % 2 == 0;
        commands.spawn((
            Mesh3d(variants[(hash(s as u32) * 7.99) as usize].clone()),
            MeshMaterial3d(if black { dark.clone() } else { pale.clone() }),
            Transform::from_translation(square_pos(s) - Vec3::Y * 0.1),
        ));
    }
    // Bronze inlay and a stepped plinth around the playing field.
    let plinth = mats.add(stone_material(StoneData {
        base: rgb(0.075, 0.07, 0.066),
        params: Vec4::new(0.9, 0.5, 0.4, 0.01),
        ..army(Side::White)
    }));
    let inlay = meshes.add(stoned(Cuboid::new(8.3, 0.2, 0.12).into(), 3.0, 1.0));
    let step = |half: f32, h: f32, y: f32| (Vec3::new(half, h, half), y);
    for (h, y) in [step(4.75, 0.1, -0.125), step(5.4, 0.13, -0.33), step(6.1, 0.13, -0.57)] {
        commands.spawn((
            Mesh3d(meshes.add(tile(h, 0.04, y))),
            MeshMaterial3d(plinth.clone()),
            Transform::from_xyz(0.0, y, 0.0),
        ));
    }
    for i in 0..4 {
        let q = Quat::from_rotation_y(i as f32 * PI / 2.0);
        commands.spawn((
            Mesh3d(inlay.clone()),
            MeshMaterial3d(plinth.clone()),
            Transform::from_translation(q * Vec3::new(0.0, -0.095, 4.09)).with_rotation(q),
        ));
    }
}

const FLOOR: f32 = -0.7;
const WALL: f32 = 15.0;
const BAYS: usize = 12;

fn arch(width: f32, base: f32, spring: f32, steps: usize) -> Vec<Vec3> {
    // Two arcs meeting in a point; each is centred on the opposite springing.
    let mut v = vec![Vec3::new(-width, base, 0.0)];
    for i in 0..=steps {
        let a = i as f32 / steps as f32 * PI / 3.0;
        v.push(Vec3::new(width - a.cos() * width * 2.0, spring + a.sin() * width * 2.0, 0.0));
    }
    let right: Vec<_> = v.iter().rev().skip(1).map(|p| Vec3::new(-p.x, p.y, 0.0)).collect();
    v.extend(right);
    v
}

fn build_hall(
    mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StoneMat>>,
    mut std_mats: ResMut<Assets<StandardMaterial>>,
) {
    let masonry = mats.add(stone_material(StoneData {
        base: rgb(0.2, 0.185, 0.165),
        vein: rgb(0.07, 0.06, 0.05),
        params: Vec4::new(0.8, 0.75, 0.5, 0.03),
        ..army(Side::White)
    }));
    let flags = mats.add(stone_material(StoneData {
        base: rgb(0.085, 0.082, 0.08),
        vein: rgb(0.04, 0.04, 0.04),
        params: Vec4::new(0.8, 0.6, 0.5, 0.018),
        state: Vec4::new(0.0, 0.0, 1.0, 0.0),
        ..army(Side::White)
    }));
    let flag_meshes: Vec<_> = (0..6)
        .map(|i| meshes.add(tile(Vec3::new(0.79, 0.12, 0.79), 0.03, i as f32 * 4.1 + 1.0)))
        .collect();
    for x in -10..=10i32 {
        for z in -10..=10i32 {
            let p = Vec2::new(x as f32, z as f32) * 1.6;
            if p.length() > WALL + 0.6 || (p.x.abs() < 5.0 && p.y.abs() < 5.0) {
                continue;
            }
            let h = hash((x * 57 + z * 131 + 9000) as u32);
            commands.spawn((
                Mesh3d(flag_meshes[(h * 5.99) as usize].clone()),
                MeshMaterial3d(flags.clone()),
                Transform::from_xyz(p.x, FLOOR - 0.12 + (h - 0.5) * 0.03, p.y),
            ));
        }
    }

    let column = {
        let p = [
            (0.95, 0.0), (0.95, 0.35), (0.86, 0.42), (0.86, 0.6), (0.74, 0.7), (0.78, 0.8),
            (0.62, 0.92), (0.6, 1.0), (0.55, 6.6), (0.56, 6.7), (0.64, 6.76), (0.58, 6.84),
            (0.62, 7.0), (0.86, 7.35), (0.98, 7.5), (0.98, 7.75), (0.0, 7.75),
        ]
        .map(|(x, y)| Vec2::new(x, y));
        meshes.add(stoned(lathe(&p, 112, Some((16.0, 0.05)), false), 11.0, 0.0))
    };
    let rib = {
        let p: Vec<_> = (0..=28)
            .map(|i| {
                let t = i as f32 / 28.0;
                let a = t * PI * 0.46;
                Vec3::new(0.0, 7.6 + a.sin() * 6.5, 12.4 - (1.0 - a.cos()) * 11.0)
            })
            .collect();
        meshes.add(stoned(sweep(&p, 0.24), 5.0, 0.0))
    };
    let frame = meshes.add(stoned(sweep(&arch(1.45, 1.6, 6.2, 14), 0.2), 6.0, 0.0));
    let mullion = meshes.add(stoned(sweep(&arch(0.72, 1.6, 6.0, 10), 0.07), 7.0, 0.0));
    let bar = meshes.add(stoned(Cuboid::new(2.9, 0.09, 0.09).into(), 8.0, 0.0));
    let rose = meshes.add(stoned(Torus::new(0.42, 0.56).into(), 9.0, 0.0));
    let glass = {
        let o = arch(1.45, 1.6, 6.2, 14);
        let mut pos = vec![[0.0, 5.0, 0.0]];
        pos.extend(o.iter().map(|p| p.to_array()));
        let n = pos.len() as u32;
        let idx = (1..n).flat_map(|i| [0, i % (n - 1) + 1, i]).collect::<Vec<u32>>();
        let uv: Vec<[f32; 2]> = pos.iter().map(|p| [p[0] / 3.0 + 0.5, 1.0 - p[1] / 9.0]).collect();
        meshes.add(
            Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
                .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; pos.len()])
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
                .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
                .with_inserted_indices(Indices::U32(idx)),
        )
    };
    let moonlit = std_mats.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: LinearRgba::rgb(0.1, 0.2, 0.42),
        cull_mode: None,
        ..default()
    });
    for i in 0..BAYS {
        let q = Quat::from_rotation_y(i as f32 / BAYS as f32 * TAU);
        let half = Quat::from_rotation_y((i as f32 + 0.5) / BAYS as f32 * TAU);
        commands.spawn((
            Mesh3d(column.clone()),
            MeshMaterial3d(masonry.clone()),
            Transform::from_translation(half * Vec3::new(0.0, FLOOR, 12.4)).with_rotation(half),
        ));
        commands.spawn((
            Mesh3d(rib.clone()),
            MeshMaterial3d(masonry.clone()),
            Transform::from_rotation(half).with_translation(Vec3::Y * FLOOR),
            NotShadowCaster,
        ));
        let bay = |z: f32, y: f32| {
            Transform::from_translation(q * Vec3::new(0.0, y, z)).with_rotation(q)
        };
        commands.spawn((
            Mesh3d(glass.clone()),
            MeshMaterial3d(moonlit.clone()),
            bay(WALL - 0.32, 0.0),
            NotShadowCaster,
        ));
        for (mesh, z) in [(&frame, WALL - 0.4), (&mullion, WALL - 0.45)] {
            commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(masonry.clone()),
                bay(z, 0.0),
                NotShadowCaster,
            ));
        }
        for y in [3.0, 4.4, 5.8] {
            commands.spawn((
                Mesh3d(bar.clone()),
                MeshMaterial3d(masonry.clone()),
                bay(WALL - 0.45, y),
                NotShadowCaster,
            ));
        }
        let mut t = bay(WALL - 0.45, 7.75);
        t.rotate_local_x(PI / 2.0);
        commands.spawn((
            Mesh3d(rose.clone()),
            MeshMaterial3d(masonry.clone()),
            t,
            NotShadowCaster,
        ));
    }
    let mut shell = vec![Vec2::new(WALL, FLOOR), Vec2::new(WALL, 7.0)];
    shell.extend((1..=20).map(|i| {
        let a = i as f32 / 20.0 * PI / 2.0;
        Vec2::new(a.cos() * WALL, 7.0 + a.sin() * 8.0)
    }));
    commands.spawn((
        Mesh3d(meshes.add(stoned(lathe(&shell, 96, None, true), 13.0, 0.0))),
        MeshMaterial3d(masonry),
        Transform::default(),
        NotShadowCaster,
        NotShadowReceiver,
    ));
}

fn build_orrery(
    mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StoneMat>>,
    mut std_mats: ResMut<Assets<StandardMaterial>>,
) {
    let brass = mats.add(stone_material(StoneData {
        trim: rgb(0.85, 0.6, 0.28),
        params: Vec4::new(1.4, 0.3, 0.5, 0.004),
        ..army(Side::White)
    }));
    let sun = std_mats.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: LinearRgba::rgb(26.0, 12.0, 3.8),
        ..default()
    });
    let centre = Vec3::new(0.0, 10.2, 0.0);
    commands.spawn((
        Mesh3d(meshes.add(Sphere::new(0.42).mesh().ico(4).unwrap())),
        MeshMaterial3d(sun),
        Transform::from_translation(centre),
        NotShadowCaster,
    ));
    let world = meshes.add(stoned(Sphere::new(1.0).mesh().ico(5).unwrap(), 21.0, 0.0));
    let planets = [
        (1.3, 0.13, rgb(0.5, 0.22, 0.1)),
        (2.1, 0.22, rgb(0.12, 0.3, 0.42)),
        (3.0, 0.17, rgb(0.42, 0.4, 0.36)),
        (4.0, 0.36, rgb(0.55, 0.36, 0.18)),
    ];
    for (i, (r, size, tint)) in planets.into_iter().enumerate() {
        let k = i as f32;
        let ring = Torus { minor_radius: 0.03 + k * 0.006, major_radius: r };
        let ring = ring.mesh().major_resolution(96).minor_resolution(12).build();
        let tilt = Quat::from_euler(EulerRot::XYZ, 0.16 * (k - 1.5), k, 0.13 * (k - 1.0));
        let mat = mats.add(stone_material(StoneData {
            base: tint,
            params: Vec4::new(2.0, 0.45, 0.9, 0.01),
            ..army(Side::White)
        }));
        commands
            .spawn((
                Mesh3d(meshes.add(stoned(ring, k + 30.0, 1.0))),
                MeshMaterial3d(brass.clone()),
                Transform::from_translation(centre).with_rotation(tilt),
                Spin { axis: Vec3::Y, speed: 0.22 / (1.0 + k * 0.7) },
                NotShadowCaster,
            ))
            .with_child((
                Mesh3d(world.clone()),
                MeshMaterial3d(mat),
                Transform::from_xyz(r, 0.0, 0.0).with_scale(Vec3::splat(size)),
                NotShadowCaster,
            ));
    }
    for (r, tilt) in [(4.8, 0.35f32), (5.0, -0.5)] {
        let ring = Torus { minor_radius: 0.07, major_radius: r };
        let ring = ring.mesh().major_resolution(128).minor_resolution(12).build();
        commands.spawn((
            Mesh3d(meshes.add(stoned(ring, r, 1.0))),
            MeshMaterial3d(brass.clone()),
            Transform::from_translation(centre).with_rotation(Quat::from_rotation_x(tilt)),
            Spin { axis: Vec3::new(0.2, 1.0, 0.1).normalize(), speed: tilt * 0.12 },
            NotShadowCaster,
        ));
    }

    // Braziers at the corners of the plinth.
    let bowl = [
        (0.36, 0.0), (0.36, 0.08), (0.12, 0.16), (0.08, 0.5), (0.14, 0.56), (0.08, 0.62),
        (0.08, 1.05), (0.2, 1.15), (0.42, 1.36), (0.46, 1.5), (0.42, 1.5), (0.34, 1.38), (0.0, 1.3),
    ]
    .map(|(x, y)| Vec2::new(x, y));
    let bowl = meshes.add(stoned(lathe(&bowl, 48, None, false), 40.0, 1.0));
    for i in 0..4 {
        let a = (i as f32 + 0.5) * PI / 2.0;
        let at = Vec3::new(a.sin(), 0.0, a.cos()) * 7.6 + Vec3::Y * -0.44;
        commands.spawn((
            Mesh3d(bowl.clone()),
            MeshMaterial3d(brass.clone()),
            Transform::from_translation(at),
        ));
        commands.spawn((
            Brazier,
            Flicker { base: 260_000.0, phase: i as f32 * 2.1 },
            PointLight {
                color: Color::srgb(1.0, 0.56, 0.24),
                intensity: 260_000.0,
                range: 16.0,
                radius: 0.2,
                ..default()
            },
            Transform::from_translation(at + Vec3::Y * 1.85),
        ));
    }
}

fn build_lights(mut commands: Commands) {
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.6, 0.72, 1.0),
        brightness: if cfg!(feature = "webgl") { 130.0 } else { 25.0 },
        ..default()
    });
    // Key light: the orrery's sun, warm and from above.
    commands.spawn((
        SpotLight {
            color: Color::srgb(1.0, 0.8, 0.58),
            intensity: 4_200_000.0,
            range: 26.0,
            radius: 0.35,
            shadows_enabled: true,
            outer_angle: 1.0,
            inner_angle: 0.55,
            shadow_depth_bias: 0.02,
            shadow_normal_bias: 1.2,
            ..default()
        },
        Transform::from_xyz(4.2, 8.6, 2.6).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    // Moonlight through the windows gives a cool rim and visible shafts.
    commands.spawn((
        SpotLight {
            color: Color::srgb(0.5, 0.7, 1.0),
            intensity: 7_000_000.0,
            range: 40.0,
            radius: 0.3,
            shadows_enabled: true,
            outer_angle: 0.5,
            inner_angle: 0.3,
            shadow_depth_bias: 0.02,
            shadow_normal_bias: 1.2,
            ..default()
        },
        VolumetricLight,
        Transform::from_xyz(-12.0, 9.0, -7.5).looking_at(Vec3::new(0.0, 0.3, 0.0), Vec3::Y),
    ));
    commands.spawn((
        FogVolume { density_factor: 0.009, scattering: 0.5, absorption: 0.12, ..default() },
        Transform::from_xyz(0.0, 5.5, 0.0).with_scale(Vec3::new(26.0, 13.0, 26.0)),
    ));
}

fn spin(mut q: Query<(&mut Transform, &Spin)>, time: Res<Time>) {
    for (mut t, s) in &mut q {
        t.rotate_local(Quat::from_axis_angle(s.axis, s.speed * time.delta_secs()));
    }
}
fn flicker(mut q: Query<(&mut PointLight, &Flicker)>, time: Res<Time>) {
    let t = time.elapsed_secs();
    for (mut l, f) in &mut q {
        let p = f.phase;
        let w = (t * 9.0 + p).sin() * 0.06 + (t * 14.7 + p * 2.0).sin() * 0.05
            + (t * 3.1 + p).sin() * 0.07;
        l.intensity = f.base * (1.0 + w);
    }
}
