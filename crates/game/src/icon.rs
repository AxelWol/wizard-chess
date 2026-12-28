//! Shows the program's icon on its window and in the taskbar.

use bevy::ecs::system::NonSendMarker;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy::winit::WINIT_WINDOWS;
use winit::dpi::PhysicalSize;
use winit::platform::windows::{IconExtWindows, WindowExtWindows};
use winit::window::Icon;

/// Number that `build.rs` gives the icon inside the program file.
const ICON: u16 = 1;

/// Picks the pictures that fit the screen's scaling, again whenever that changes, so
/// Windows never has to enlarge a small one.
pub fn fit(
    window: Single<Entity, With<PrimaryWindow>>, mut fitted: Local<f64>, _main_thread: NonSendMarker,
) {
    WINIT_WINDOWS.with_borrow(|all| {
        let Some(w) = all.get_window(*window) else { return };
        let scale = w.scale_factor();
        if *fitted == scale {
            return;
        }
        *fitted = scale;
        let load = |points: f64| {
            let n = (points * scale).round() as u32;
            Icon::from_resource(ICON, Some(PhysicalSize::new(n, n)))
                .inspect_err(|e| warn!("no window icon: {e}"))
                .ok()
        };
        w.set_window_icon(load(16.0));
        w.set_taskbar_icon(load(32.0));
    });
}
