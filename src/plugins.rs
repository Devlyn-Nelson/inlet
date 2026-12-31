use std::{any::TypeId, hash::Hash, marker::PhantomData};

use bevy::{
    app::{Plugin, PreUpdate},
    ecs::{
        entity::Entity,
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
    axis::AxisBindingKind,
    button::{ButtonBinding, ButtonBindingKind},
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
                        InputStage::Expect,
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
                expect_chords::<K>
                    .in_set(InputStage::Expect)
                    .in_set(InletSystems::<K>::map()),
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
        Entity,
        &'static InputBindings<K>,
        &'static PlayerIndex,
        Option<&'static InputSource>,
        Option<&'static VirtualInput>,
        Option<&'static crate::InputPlayback<K>>,
    ),
    bevy::prelude::Without<DisableInputManager<K>>,
>;

/// Notes the chords of all active maps and what consuming layers take, which decides which of the
/// held inputs count.
fn expect_chords<K: InputKey + Send + Sync + 'static>(
    contexts: Res<ActiveContexts>,
    mut claims: ResMut<ContextClaims>,
    devices: Devices,
    maps: ContextMaps<K>,
) {
    for (entity, map, player, source, virtual_input, playback) in &maps {
        let source = source.copied().unwrap_or_default();
        if past_devices(map, playback) {
            continue;
        }
        let Some(layer) = contexts.layer(map.context, &devices, source, virtual_input) else {
            continue;
        };
        if layer.consumes {
            for kind in map
                .bindings
                .values()
                .flat_map(crate::InputBinding::input_kinds)
            {
                claims.claim(**player, layer.rank, kind);
            }
        }
        let own = (entity, TypeId::of::<K>());
        for binding in map.bindings.values() {
            if let crate::InputBinding::Action(action) = binding {
                for binding in action.bindings() {
                    if let ButtonBinding::Chord(chord) = binding
                        && chord.len() > 1
                    {
                        claims.expect_chord(**player, own, layer, chord.bindings().iter());
                    }
                }
                continue;
            }
            for axis in binding.axes() {
                if let (Some(guard), AxisBindingKind::Buttons { plus, minus }) =
                    (&axis.guard, axis.kind())
                {
                    for end in [plus, minus].into_iter().flatten() {
                        let buttons = guard.bindings().iter().chain([end]);
                        claims.expect_chord(**player, own, layer, buttons);
                    }
                }
            }
        }
    }
}

/// Whether the map gets its values from somewhere else than the devices.
fn past_devices<K: Send + Sync + 'static>(
    map: &InputBindings<K>,
    playback: Option<&crate::InputPlayback<K>>,
) -> bool {
    map.mock_mode == crate::MockMode::Exclusive
        || playback.is_some_and(|playback| playback.is_playing() || playback.release_pending)
}

fn claim_context<K: InputKey + Send + Sync + 'static>(
    contexts: Res<ActiveContexts>,
    mut claims: ResMut<ContextClaims>,
    devices: Devices,
    maps: ContextMaps<K>,
) {
    for (entity, map, player, source, virtual_input, playback) in &maps {
        let source = source.copied().unwrap_or_default();
        if past_devices(map, playback) {
            continue;
        }
        let Some(layer) = contexts.layer(map.context, &devices, source, virtual_input) else {
            continue;
        };
        let held = |button: &ButtonBindingKind| {
            button.apply(devices.read(button.kind(), source, virtual_input))
        };
        let own = (entity, TypeId::of::<K>());
        for binding in map.bindings.values() {
            let crate::InputBinding::Action(action) = binding else {
                for axis in binding.axes() {
                    let guard = axis.guard.as_ref().map_or(&[][..], |g| g.bindings());
                    if !guard.iter().all(held) {
                        continue;
                    }
                    let guard = || guard.iter().map(ButtonBindingKind::kind);
                    let len = guard().count() + 1;
                    let ends = match axis.kind() {
                        AxisBindingKind::Single(kind) => {
                            if layer.overrides {
                                for kind in guard().chain([kind.clone()]) {
                                    claims.claim_held(**player, layer, kind, len);
                                }
                            }
                            continue;
                        }
                        AxisBindingKind::Buttons { plus, minus } => [plus, minus],
                    };
                    for end in ends.into_iter().flatten().filter(|end| held(end)) {
                        let buttons = axis.guard.iter().flat_map(|g| g.bindings()).chain([end]);
                        if claims.hides(**player, layer.rank, buttons) {
                            continue;
                        }
                        let kinds: Vec<_> = guard().chain([end.kind()]).collect();
                        if layer.overrides || len > 1 {
                            for kind in &kinds {
                                claims.claim_held(**player, layer, kind.clone(), len);
                            }
                        }
                        if len > 1 {
                            claims.claim_chord(**player, None, layer.rank, &kinds);
                        }
                    }
                }
                continue;
            };
            for binding in action.bindings() {
                match binding {
                    ButtonBinding::Chord(chord) if chord.len() > 1 => {
                        if !chord.bindings().iter().all(held)
                            || claims.hides(**player, layer.rank, chord.bindings().iter())
                        {
                            continue;
                        }
                        for kind in chord.kinds() {
                            claims.claim_held(**player, layer, kind.clone(), chord.len());
                        }
                        claims.claim_chord(**player, Some(own), layer.rank, chord.kinds());
                    }
                    _ if layer.overrides => {
                        for button in binding.buttons().iter().filter(|button| held(button)) {
                            claims.claim_held(**player, layer, button.kind(), 1);
                        }
                    }
                    _ => {}
                }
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
