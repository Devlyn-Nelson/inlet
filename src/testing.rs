//! Small deterministic Bevy app helpers for input integration tests.

use std::time::Duration;

use bevy::{
    input::InputPlugin,
    prelude::{App, ButtonInput, Entity, KeyCode, MinimalPlugins},
    time::TimeUpdateStrategy,
};

use crate::{BevyAxisKind, InputManagementPlugin, VirtualInput, plugins::InputKey};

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

pub fn press_key(app: &mut App, key: KeyCode) {
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(key);
}

pub fn release_key(app: &mut App, key: KeyCode) {
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(key);
}

pub fn set_axis(app: &mut App, entity: Entity, axis: impl Into<BevyAxisKind>, value: f32) {
    app.world_mut()
        .entity_mut(entity)
        .entry::<VirtualInput>()
        .or_default()
        .into_mut()
        .set_axis(axis, value);
}

pub fn step(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}
