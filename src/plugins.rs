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
                        InputStage::Arbitrate,
                        InputStage::Resolve,
                        InputStage::Reset,
                    )
                        .chain()
                        .in_set(InletSystems::All)
                        .after(InputSystems),
                )
                .add_systems(
                    PreUpdate,
                    ContextClaims::resolve.in_set(InputStage::Arbitrate),
                )
                .add_systems(
                    PreUpdate,
                    (
                        ContextClaims::begin,
                        track_last_device.after(assign_gamepads),
                        (
                            (assign_gamepads, sample_touch),
                            (
                                capture_input,
                                sample_context_text.after(ContextClaims::begin),
                            ),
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
        let own = (entity, TypeId::of::<K>());
        let Some(layer) = contexts.layer(
            map.context,
            own,
            &mut claims,
            &devices,
            source,
            virtual_input,
        ) else {
            continue;
        };
        claims.layers.insert(own, layer);
        if past_devices(map, playback) {
            continue;
        }
        if layer.consumes {
            for kind in map
                .bindings
                .values()
                .flat_map(crate::InputBinding::input_kinds)
            {
                claims.claim(**player, layer.rank, kind);
            }
        }
        for binding in map.bindings.values() {
            if let crate::InputBinding::Action(action) = binding {
                for binding in action.bindings() {
                    if let ButtonBinding::Chord(chord) = binding
                        && chord.len() > 1
                    {
                        claims.expect_chord(
                            **player,
                            own,
                            layer,
                            chord.priority(),
                            chord.bindings().iter(),
                        );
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
                        claims.expect_chord(**player, own, layer, guard.priority(), buttons);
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
    mut claims: ResMut<ContextClaims>,
    devices: Devices,
    maps: ContextMaps<K>,
) {
    for (entity, map, player, source, virtual_input, playback) in &maps {
        let source = source.copied().unwrap_or_default();
        if past_devices(map, playback) {
            continue;
        }
        let own = (entity, TypeId::of::<K>());
        let Some(&layer) = claims.layers.get(&own) else {
            continue;
        };
        let held = |button: &ButtonBindingKind| {
            button.apply(devices.read(button.kind(), source, virtual_input))
        };
        for (index, binding) in map.bindings.values().enumerate() {
            if map.rebound.contains(&index) {
                continue;
            }
            let crate::InputBinding::Action(action) = binding else {
                for axis in binding.axes() {
                    let guard = axis.guard.as_ref();
                    if guard.is_some_and(|g| !claims.ordered_held(own, g, held)) {
                        continue;
                    }
                    let kinds = || guard.into_iter().flat_map(|g| g.kinds().iter().cloned());
                    match axis.kind() {
                        AxisBindingKind::Single(kind) => {
                            if layer.overrides || guard.is_some_and(|g| g.priority() > 1) {
                                claims.candidate(
                                    **player,
                                    layer,
                                    None,
                                    guard,
                                    kinds().chain([kind.clone()]).collect(),
                                    true,
                                );
                            }
                        }
                        AxisBindingKind::Buttons { plus, minus } => {
                            for end in [plus, minus].into_iter().flatten().filter(|end| held(end)) {
                                let buttons =
                                    guard.into_iter().flat_map(|g| g.bindings()).chain([end]);
                                if !claims.hides(
                                    **player,
                                    layer.rank,
                                    guard.map_or(1, |g| g.priority()),
                                    buttons,
                                ) && (guard.is_some() || layer.overrides)
                                {
                                    claims.candidate(
                                        **player,
                                        layer,
                                        None,
                                        guard,
                                        kinds().chain([end.kind()]).collect(),
                                        false,
                                    );
                                }
                            }
                        }
                    }
                }
                continue;
            };
            if let Some(chord) = &action.mode_switch
                && claims.ordered_held(own, chord, held)
                && chord.priority() > 1
            {
                claims.candidate(
                    **player,
                    layer,
                    Some(own),
                    Some(chord),
                    chord.input_kinds(),
                    false,
                );
            }
            for chord in action
                .bindings()
                .iter()
                .filter_map(|binding| match binding {
                    ButtonBinding::Chord(chord) => Some(chord),
                    _ => None,
                })
            {
                if claims.ordered_held(own, chord, held)
                    && !claims.hides(
                        **player,
                        layer.rank,
                        chord.priority(),
                        chord.bindings().iter(),
                    )
                    && (chord.len() > 1 || layer.overrides || chord.priority() > 1)
                {
                    claims.candidate(
                        **player,
                        layer,
                        Some(own),
                        Some(chord),
                        chord.input_kinds(),
                        false,
                    );
                }
            }
            if layer.overrides {
                for binding in action.bindings() {
                    if !matches!(binding, ButtonBinding::Chord(_)) {
                        for button in binding.buttons().iter().filter(|button| held(button)) {
                            claims.candidate(
                                **player,
                                layer,
                                Some(own),
                                None,
                                vec![button.kind()],
                                false,
                            );
                        }
                    }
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
