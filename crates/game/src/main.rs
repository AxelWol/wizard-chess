// No console window behind the released game on Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![allow(clippy::type_complexity)]

mod camera;
#[cfg(not(target_arch = "wasm32"))]
mod capture;
mod fx;
mod hall;
#[cfg(windows)]
mod icon;
mod lessons;
mod play;
mod sculpt;
mod sound;
mod stage;
mod statues;
mod think;
mod ui;

use bevy::prelude::*;
use bevy::window::{PresentMode, WindowResolution};

fn main() {
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: ui::TITLE.into(),
            resolution: WindowResolution::new(1600, 900),
            present_mode: PresentMode::AutoVsync,
            canvas: Some("#stage".into()),
            fit_canvas_to_parent: true,
            prevent_default_event_handling: true,
            ..default()
        }),
        ..default()
    }))
    .insert_resource(ClearColor(Color::BLACK))
    .add_plugins((
        hall::HallPlugin,
        statues::StatuePlugin,
        fx::FxPlugin,
        camera::CameraPlugin,
        sound::SoundPlugin,
        stage::StagePlugin,
        play::PlayPlugin,
        ui::UiPlugin,
    ));
    #[cfg(windows)]
    app.add_systems(Update, icon::fit);
    #[cfg(not(target_arch = "wasm32"))]
    capture::install(&mut app);
    app.run();
}
