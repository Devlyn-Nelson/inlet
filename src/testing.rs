//! Small deterministic Bevy app helpers for input integration tests.

use std::time::Duration;

use bevy::{
    input::InputPlugin,
    prelude::{App, ButtonInput, Entity, KeyCode, MinimalPlugins},
    time::TimeUpdateStrategy,
};

use crate::{BevyAxisKind, InputManagementPlugin, VirtualInput, plugins::InputKey};

/// Builds a deterministic app and runs its initial update at a 16 ms frame interval.
pub fn test_app<K: InputKey + Send + Sync + 'static>() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        InputPlugin,
        InputManagementPlugin::<K>::new(),
    ))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        16,
    )));
    app.update();
    app
}

/// Sets a physical key to pressed in Bevy's button state.
pub fn press_key(app: &mut App, key: KeyCode) {
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(key);
}

/// Releases a key in Bevy's button state.
pub fn release_key(app: &mut App, key: KeyCode) {
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(key);
}

/// Sets an axis on the entity's virtual device, inserting the device if needed.
pub fn set_axis(app: &mut App, entity: Entity, axis: impl Into<BevyAxisKind>, value: f32) {
    app.world_mut()
        .entity_mut(entity)
        .entry::<VirtualInput>()
        .or_default()
        .into_mut()
        .set_axis(axis, value);
}

/// Advances the app by the requested number of input updates.
pub fn step(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}
