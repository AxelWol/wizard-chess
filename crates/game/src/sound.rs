//! Every sound is synthesised at start-up, including the background music,
//! which is an original piece generated from a slow minor-mode chord cycle.

use crate::sculpt::hash;
use bevy::audio::Volume;
use bevy::prelude::*;
use std::collections::HashMap;
use std::f32::consts::TAU;

const RATE: u32 = 32_000;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sfx {
    Step,
    Grind,
    Whoosh,
    Clash,
    Sever,
    Shatter,
    Bell,
    Select,
    Click,
    Defeat,
    /// Blade on plate armour.
    Clang,
    /// Plate torn away.
    Rend,
    /// A whole suit falling apart.
    Collapse,
}
const ALL: [Sfx; 13] = [
    Sfx::Step, Sfx::Grind, Sfx::Whoosh, Sfx::Clash, Sfx::Sever, Sfx::Shatter, Sfx::Bell,
    Sfx::Select, Sfx::Click, Sfx::Defeat, Sfx::Clang, Sfx::Rend, Sfx::Collapse,
];

#[derive(Message)]
pub struct Play(pub Sfx);

#[derive(Resource)]
pub struct Mixer {
    pub on: bool,
}
#[derive(Resource)]
struct Bank(HashMap<Sfx, Handle<AudioSource>>);
#[derive(Component)]
struct Music;

pub struct SoundPlugin;
impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Mixer { on: true })
            .add_message::<Play>()
            .add_systems(Startup, compose)
            .add_systems(Update, (play, music_volume));
    }
}

fn wav(samples: &[f32]) -> AudioSource {
    let peak = samples.iter().fold(0.01f32, |a, s| a.max(s.abs()));
    let len = samples.len() as u32 * 2;
    let mut b = Vec::with_capacity(len as usize + 44);
    b.extend(b"RIFF");
    b.extend((36 + len).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes()); // PCM
    b.extend(1u16.to_le_bytes()); // mono
    b.extend(RATE.to_le_bytes());
    b.extend((RATE * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(len.to_le_bytes());
    for s in samples {
        b.extend(((s / peak * 0.9 * 32767.0) as i16).to_le_bytes());
    }
    AudioSource { bytes: b.into() }
}

fn render(seconds: f32, mut f: impl FnMut(f32, f32) -> f32) -> Vec<f32> {
    let n = (seconds * RATE as f32) as u32;
    (0..n).map(|i| f(i as f32 / RATE as f32, hash(i ^ 0x51F1) * 2.0 - 1.0)).collect()
}
/// One-pole low-pass filter state.
struct Low(f32);
impl Low {
    fn run(&mut self, x: f32, cutoff: f32) -> f32 {
        self.0 += (x - self.0) * (1.0 - (-TAU * cutoff / RATE as f32).exp());
        self.0
    }
}
fn sine(t: f32, f: f32) -> f32 {
    (t * f * TAU).sin()
}
/// Struck stone or metal: inharmonic partials that die away at different rates.
fn strike(t: f32, base: f32, ratios: &[f32], decay: f32) -> f32 {
    ratios
        .iter()
        .enumerate()
        .map(|(i, r)| sine(t, base * r) * (-t * decay * (1.0 + i as f32 * 0.6)).exp() / (i + 1) as f32)
        .sum()
}

fn synth(s: Sfx) -> Vec<f32> {
    let (mut a, mut b) = (Low(0.0), Low(0.0));
    match s {
        Sfx::Step => render(0.5, |t, n| {
            a.run(n, 260.0) * 5.0 * (-t * 16.0).exp() + sine(t, 62.0 - t * 40.0) * (-t * 14.0).exp()
                + n * 0.12 * (-t * 60.0).exp()
        }),
        Sfx::Grind => render(0.9, |t, n| {
            let rasp = 0.55 + 0.45 * (sine(t, 23.0) * sine(t, 37.0));
            let low = a.run(n, 700.0);
            (low - b.run(low, 120.0)) * rasp * (t * 12.0).min(1.0) * (1.0 - t / 0.9)
        }),
        Sfx::Whoosh => render(0.42, |t, n| {
            let k = t / 0.42;
            let shape = (k * std::f32::consts::PI).sin().powi(2);
            let low = a.run(n, 500.0 + 2400.0 * shape);
            (low - b.run(low, 250.0)) * shape
        }),
        Sfx::Clash => render(1.1, |t, n| {
            strike(t, 610.0, &[1.0, 1.51, 2.32, 3.17, 4.61, 6.3], 7.0) * 0.5
                + n * (-t * 45.0).exp()
                + sine(t, 85.0) * (-t * 18.0).exp()
        }),
        Sfx::Sever => render(0.9, |t, n| {
            let crack = n * (-t * 30.0).exp() + a.run(n, 1500.0) * 2.0 * (-t * 9.0).exp();
            crack + strike(t, 190.0, &[1.0, 1.7, 2.9, 4.3], 11.0)
        }),
        Sfx::Shatter => render(2.4, |t, n| {
            // One heavy break, then a scatter of falling fragments.
            let mut s = a.run(n, 420.0) * 6.0 * (-t * 4.0).exp() + n * 0.8 * (-t * 14.0).exp()
                + sine(t, 48.0 - t * 6.0) * 1.4 * (-t * 4.5).exp();
            for i in 0..22 {
                let at = 0.12 + hash(i + 70).powi(2) * 1.7;
                if t > at {
                    let f = 380.0 + hash(i + 900) * 1500.0;
                    s += strike(t - at, f, &[1.0, 1.83, 2.71], 34.0) * 0.4 * (1.0 - at * 0.45);
                }
            }
            s
        }),
        Sfx::Clang => render(1.8, |t, n| {
            // A hollow shell: a dull knock under long, beating overtones.
            strike(t, 318.0, &[1.0, 1.47, 2.09, 2.13, 2.98, 4.17, 5.43, 7.1], 3.4) * 0.8
                + strike(t, 97.0, &[1.0, 1.9], 16.0) * 1.2
                + n * 0.9 * (-t * 70.0).exp()
        }),
        Sfx::Rend => render(1.3, |t, n| {
            let squeal = sine(t, 900.0 + 700.0 * t + 40.0 * sine(t, 31.0)) * a.run(n, 900.0).abs();
            squeal * 5.0 * (-t * 7.0).exp() + n * 0.8 * (-t * 24.0).exp()
                + strike(t, 240.0, &[1.0, 1.58, 2.24, 3.71, 5.2], 6.0) * 0.8
        }),
        Sfx::Collapse => render(2.8, |t, n| {
            // The break, then plates ringing as they bounce and settle.
            let mut s = a.run(n, 600.0) * 4.0 * (-t * 7.0).exp() + n * 0.7 * (-t * 20.0).exp()
                + sine(t, 55.0) * (-t * 6.0).exp();
            for i in 0..18 {
                let at = 0.1 + hash(i + 170).powi(2) * 1.6;
                if t > at {
                    let f = 260.0 + hash(i + 1900) * 900.0;
                    s += strike(t - at, f, &[1.0, 1.49, 2.13, 3.4], 9.0) * 0.5 * (1.0 - at * 0.45);
                }
            }
            s
        }),
        Sfx::Bell => render(3.0, |t, _| {
            strike(t, 196.0, &[1.0, 2.01, 2.4, 3.02, 4.1, 5.4], 1.3) * (t * 300.0).min(1.0)
        }),
        Sfx::Select => render(0.35, |t, _| strike(t, 520.0, &[1.0, 2.76], 13.0)),
        Sfx::Click => render(0.12, |t, n| strike(t, 900.0, &[1.0, 1.6], 50.0) + n * 0.2 * (-t * 160.0).exp()),
        Sfx::Defeat => render(4.0, |t, _| {
            [98.0, 116.5, 146.8, 87.3].iter().enumerate().fold(0.0, |s, (i, f)| {
                let u = t - i as f32 * 0.55;
                if u > 0.0 { s + strike(u, *f, &[1.0, 2.0, 3.0, 4.2], 1.1) } else { s }
            })
        }),
    }
}

/// Eight slow chords with sparse plucked notes; the tail wraps so it loops cleanly.
fn music() -> Vec<f32> {
    const BAR: f32 = 5.0;
    const CHORDS: [[i32; 4]; 8] = [
        [0, 7, 15, 22], [-4, 8, 12, 19], [3, 10, 15, 19], [-2, 5, 14, 17],
        [0, 7, 12, 15], [-7, 5, 8, 12], [-5, 7, 11, 14], [0, 7, 14, 19],
    ];
    let total = (BAR * 8.0 * RATE as f32) as usize;
    let mut out = vec![0.0; total];
    let hz = |n: i32| 73.42 * 2f32.powf(n as f32 / 12.0);
    let mut note = |start: f32, len: f32, f: f32, gain: f32, pluck: bool| {
        let first = (start * RATE as f32) as usize;
        for i in 0..(len * RATE as f32) as usize {
            let t = i as f32 / RATE as f32;
            let env = if pluck {
                (t * 200.0).min(1.0) * (-t * 1.6).exp()
            } else {
                (t / 1.8).min(1.0) * ((len - t) / 2.4).min(1.0)
            };
            let wave = if pluck {
                sine(t, f) + 0.4 * sine(t, f * 2.0) * (-t * 2.0).exp() + 0.15 * sine(t, f * 3.01)
            } else {
                sine(t, f) + 0.6 * sine(t, f * 1.004) + 0.22 * sine(t, f * 2.0)
            };
            out[(first + i) % total] += wave * env * gain;
        }
    };
    for (i, chord) in CHORDS.iter().enumerate() {
        let start = i as f32 * BAR;
        for (k, n) in chord.iter().enumerate() {
            note(start, BAR + 2.2, hz(*n), 0.3 / (1.0 + k as f32 * 0.5), false);
        }
        for beat in 0..8u32 {
            let r = hash(i as u32 * 8 + beat + 400);
            if r > 0.42 {
                let n = chord[(hash(i as u32 * 8 + beat + 800) * 3.99) as usize] + 24;
                note(start + beat as f32 * BAR / 8.0, 3.2, hz(n), 0.16 * r, true);
            }
        }
    }
    out
}

fn compose(mut commands: Commands, mut sources: ResMut<Assets<AudioSource>>) {
    commands.insert_resource(Bank(ALL.map(|s| (s, sources.add(wav(&synth(s))))).into()));
    commands.spawn((
        Music,
        AudioPlayer(sources.add(wav(&music()))),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.22)),
    ));
}

fn play(
    mut commands: Commands, mut events: MessageReader<Play>, bank: Res<Bank>, mixer: Res<Mixer>,
) {
    for Play(s) in events.read() {
        if !mixer.on {
            continue;
        }
        let gain = match s {
            Sfx::Shatter | Sfx::Collapse => 0.95,
            Sfx::Clash | Sfx::Sever | Sfx::Clang | Sfx::Rend => 0.6,
            Sfx::Click | Sfx::Select => 0.22,
            Sfx::Grind => 0.25,
            _ => 0.45,
        };
        commands.spawn((
            AudioPlayer(bank.0[s].clone()),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(gain)),
        ));
    }
}

fn music_volume(mixer: Res<Mixer>, mut q: Query<&mut AudioSink, With<Music>>) {
    if !mixer.is_changed() {
        return;
    }
    for mut s in &mut q {
        s.set_volume(Volume::Linear(if mixer.on { 0.22 } else { 0.0 }));
    }
}
