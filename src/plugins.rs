use std::{hash::Hash, marker::PhantomData};

use bevy::{
    app::{Plugin, PreUpdate},
    ecs::{
        lifecycle::Add,
        observer::On,
        schedule::IntoScheduleConfigs,
        system::{Commands, Query, Res, ResMut},
    },
    input::InputSystems,
};

use crate::{
    ActiveContexts, InjectAction, InletDeviceLost, InletEvent, InletSystems, InputBindings,
    InputCapture, InputSource, PlayerIndex, VirtualInput,
    context::{ContextClaims, InputStage},
    devices::{Devices, TouchFrame, assign_gamepads, sample_touch},
    fixed,
    last_device::{LastInputDevice, track_last_device},
    manager::{DisableInputManager, InputHandler},
    rebinding::capture_input,
    systems::system_gather_button_inputs,
    text::{TextFrame, sample_context_text},
};

pub trait InputKey: Hash + Eq + Clone {}

impl<T> InputKey for T where T: Hash + Eq + Clone {}

/// Plugin required for [`InputBindings`](crate::InputBindings) to function.
pub struct InputManagementPlugin<K>(PhantomData<K>);
impl<K> Plugin for InputManagementPlugin<K>
where
    K: InputKey + Sync + Send + 'static,
{
    fn build(&self, app: &mut bevy::prelude::App) {
        if !app.world().contains_resource::<ContextClaims>() {
            app.init_resource::<ActiveContexts>()
                .init_resource::<ContextClaims>()
                .init_resource::<InputCapture>()
                .init_resource::<LastInputDevice>()
                .init_resource::<TouchFrame>()
                .init_resource::<TextFrame>()
                .add_message::<InletDeviceLost>()
                .configure_sets(
                    PreUpdate,
                    (
                        InputStage::Begin,
                        InputStage::Claim,
                        InputStage::Resolve,
                        InputStage::Reset,
                    )
                        .chain()
                        .in_set(InletSystems::All)
                        .after(InputSystems),
                )
                .add_systems(
                    PreUpdate,
                    (
                        ContextClaims::begin,
                        track_last_device.after(assign_gamepads),
                        (
                            (assign_gamepads, sample_touch),
                            (capture_input, sample_context_text),
                        )
                            .chain(),
                    )
                        .in_set(InputStage::Begin),
                );
        }
        fixed::install_fixed::<K>(app);
        app.add_systems(
            PreUpdate,
            (
                claim_context::<K>
                    .in_set(InputStage::Claim)
                    .in_set(InletSystems::<K>::map()),
                system_gather_button_inputs::<K>
                    .in_set(InputStage::Resolve)
                    .in_set(InletSystems::<K>::map()),
                (reset_skipped::<K>, fixed::sample::<K>)
                    .chain()
                    .in_set(InputStage::Reset),
                receive_injections::<K>
                    .in_set(InputStage::Begin)
                    .in_set(InletSystems::<K>::map()),
            ),
        )
        .add_message::<InletEvent<K>>()
        .add_message::<InjectAction<K>>()
        .add_observer(observer_player_index_assign::<K>)
        .add_observer(reset_disabled::<K>);
    }
}

fn receive_injections<K: InputKey + Send + Sync + 'static>(
    mut messages: bevy::prelude::MessageReader<InjectAction<K>>,
    mut maps: Query<&mut InputBindings<K>>,
) {
    for message in messages.read() {
        if let Ok(mut map) = maps.get_mut(message.entity) {
            map.inject(&message.action, message.value);
        }
    }
}

fn reset_disabled<K: InputKey + Send + Sync + 'static>(
    disabled: On<Add<DisableInputManager<K>>>,
    mut maps: Query<(&mut InputBindings<K>, &mut InputHandler<K>)>,
) {
    if let Ok((mut bindings, mut handler)) = maps.get_mut(disabled.entity) {
        bindings.reset();
        handler.suspend();
    }
}

type ContextMaps<'w, 's, K> = Query<
    'w,
    's,
    (
        &'static InputBindings<K>,
        &'static PlayerIndex,
        Option<&'static InputSource>,
        Option<&'static VirtualInput>,
        Option<&'static crate::InputPlayback<K>>,
    ),
    bevy::prelude::Without<DisableInputManager<K>>,
>;

fn claim_context<K: InputKey + Send + Sync + 'static>(
    contexts: Res<ActiveContexts>,
    mut claims: ResMut<ContextClaims>,
    devices: Devices,
    maps: ContextMaps<K>,
) {
    for (map, player, source, virtual_input, playback) in &maps {
        let source = source.copied().unwrap_or_default();
        if map.mock_mode == crate::MockMode::Exclusive
            || playback.is_some_and(|playback| playback.is_playing() || playback.release_pending)
        {
            continue;
        }
        if let Some((rank, true)) = contexts.layer(map.context, &devices, source, virtual_input) {
            for kind in map
                .bindings
                .values()
                .flat_map(crate::InputBinding::input_kinds)
            {
                claims.claim(**player, rank, kind);
            }
        }
    }
}

fn reset_skipped<K: InputKey + Send + Sync + 'static>(
    claims: Res<ContextClaims>,
    mut maps: Query<(&mut InputBindings<K>, &mut InputHandler<K>)>,
) {
    for (mut map, mut handler) in &mut maps {
        if handler.processed_frame != Some(claims.frame) && !handler.block_on_resume {
            map.reset();
            handler.suspend();
        }
    }
}

fn observer_player_index_assign<K: Send + Sync + 'static>(
    binding: On<Add<InputBindings<K>>>,
    mut cmds: Commands,
    indices: Query<&PlayerIndex>,
) {
    if !indices.contains(binding.entity) {
        let mut taken = indices.iter().map(|pi| pi.0).collect::<Vec<usize>>();
        taken.sort();
        let mut i = 0;
        for t in taken {
            if t == i {
                i += 1;
            } else {
                break;
            }
        }
        cmds.entity(binding.entity).insert(PlayerIndex(i));
    }
}

impl<K> InputManagementPlugin<K>
where
    K: InputKey + Sync + Send + 'static,
{
    #[must_use]
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<K> Default for InputManagementPlugin<K>
where
    K: InputKey + Sync + Send + 'static,
{
    fn default() -> Self {
        InputManagementPlugin::<K>::new()
    }
}
