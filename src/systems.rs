use std::{any::TypeId, time::Duration};

use bevy::{
    ecs::{query::Without, system::SystemParam},
    math::Vec2,
    platform::collections::{HashMap, HashSet},
    prelude::{Entity, Local, MessageWriter, Query, Res},
    time::{Real, Time},
};

use crate::{
    BevyInputKind, ClashSettings, ComboInterruptSettings, ComboProgressionSettings, ComboSettings,
    DefaultClashSettings, DefaultComboSettings, InletEvent, InputBindings, InputFrame,
    InputPlayback, InputRecorder, InputSource, MockMode, PlayerIndex, SuppressInletEvents,
    TriggerValue, VirtualInput,
    action_combo::ActionSample,
    axis::{AxisAggregation, AxisBinding, AxisBindingKind},
    button::{ButtonBinding, ButtonCombo},
    context::{ContextClaims, Taken},
    devices::Devices,
    manager::{DisableInputManager, InputHandler},
    plugins::InputKey,
    pressed_to_value,
};

fn update_combo<K: Send + Sync + 'static>(
    combo: &mut ButtonCombo,
    handler: &InputHandler<K>,
    clash_strategy: crate::ClashStrategy,
    settings: &ComboSettings,
    now: Duration,
) -> bool {
    let interrupted = match settings.interrupt_settings() {
        ComboInterruptSettings::NoBreak => false,
        ComboInterruptSettings::ButtonsBreak => handler.poll_interrupt(combo, false),
        ComboInterruptSettings::AnythingBreaks => handler.poll_interrupt(combo, true),
    };
    if interrupted {
        combo.interrupt();
        return false;
    }
    let expected = combo.expected_binding(settings.tolerance(), now);
    let kind = expected.kind();
    let pressed = handler.button_pressed(expected);
    combo.pending_edge = pressed && (combo.pending_edge || handler.button_edge(expected));
    if !combo.pending_edge
        || (!clash_strategy.is_disabled()
            && !handler
                .repoll(std::slice::from_ref(&kind), true)
                .is_pressed())
    {
        return false;
    }
    let other = match settings.progression_settings() {
        ComboProgressionSettings::None => None,
        ComboProgressionSettings::PreviousMustBeReleased => combo.previous_binding(),
        ComboProgressionSettings::NextMustBeReleased => combo.next_binding(),
    };
    if other.is_some_and(|button| button.kind() != kind && handler.button_pressed(button)) {
        combo.pending_edge = false;
        return false;
    }
    combo.hit(now)
}

type ManagedMaps<'w, 's, K> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut InputBindings<K>,
        &'static mut InputHandler<K>,
        Option<&'static ClashSettings>,
        Option<&'static ComboSettings>,
        Option<&'static PlayerIndex>,
        Option<&'static InputSource>,
        Option<&'static VirtualInput>,
        Option<&'static mut InputPlayback<K>>,
        Option<&'static mut InputRecorder<K>>,
        bevy::ecs::query::Has<SuppressInletEvents>,
    ),
    Without<DisableInputManager<K>>,
>;

#[derive(SystemParam)]
pub(crate) struct GatherInputs<'w, 's, K: Send + Sync + 'static> {
    time: Option<Res<'w, Time<Real>>>,
    claims: Res<'w, ContextClaims>,
    maps: ManagedMaps<'w, 's, K>,
    devices: Devices<'w, 's>,
    default_clash: Option<Res<'w, DefaultClashSettings>>,
    default_combo: Option<Res<'w, DefaultComboSettings>>,
}

pub(crate) fn system_gather_button_inputs<K: InputKey + Send + Sync + 'static>(
    mut inputs: GatherInputs<K>,
    mut writer: MessageWriter<InletEvent<K>>,
    mut scratch: Local<GatherScratch>,
) {
    let real_now = inputs.time.as_deref().map_or(Duration::ZERO, Time::elapsed);
    let real_delta = inputs.time.as_deref().map_or(Duration::ZERO, Time::delta);
    let default_clash = inputs
        .default_clash
        .as_deref()
        .map(|settings| settings.0)
        .unwrap_or_default();
    let default_combo = inputs
        .default_combo
        .as_deref()
        .map(|settings| settings.0)
        .unwrap_or_default();

    for (
        entity,
        mut map,
        mut handler,
        clash,
        combo,
        player,
        source,
        virtual_input,
        mut playback,
        mut recorder,
        suppress_events,
    ) in &mut inputs.maps
    {
        let source = source.copied().unwrap_or_default();
        let own = (entity, TypeId::of::<K>());
        let Some(&layer) = inputs.claims.layers.get(&own) else {
            continue;
        };
        let mut release_replay = false;
        let mut replay_frame = None;
        if let Some(playback) = playback.as_deref_mut() {
            if playback.starting && playback.is_playing() {
                playback.starting = false;
                map.reset();
            }
            if playback.is_playing() {
                replay_frame = playback.next_frame();
            } else {
                release_replay = std::mem::take(&mut playback.release_pending);
            }
        }
        let delta = replay_frame.map_or(real_delta, |frame| frame.delta);
        let now = handler.update_clock(real_now, real_delta, delta);
        let exclusive =
            map.mock_mode == MockMode::Exclusive || replay_frame.is_some() || release_replay;
        let started = handler.block_on_resume || handler.context != map.context;
        let block_held = handler.was_exclusive || started && !layer.carry_held;
        handler.was_exclusive = exclusive;
        handler.block_on_resume = false;
        handler.context = map.context;
        handler.processed_frame = Some(inputs.claims.frame);
        let combo = combo.unwrap_or(&default_combo);
        let clash = clash.unwrap_or(&default_clash);
        if handler.update_settings(*clash, *combo) {
            map.reset();
        }
        if map.changed() {
            handler.update_list(&map.bindings);
            let map = &mut *map;
            map.action_combos.retain_bound(&map.bindings);
            map.action_combos.rebuild(&map.bindings);
        }
        handler.tick(clash, now);
        handler.update(block_held, |kind| {
            let taken = match player {
                _ if exclusive => Taken::UntilReleased,
                Some(index) => inputs.claims.taken(**index, layer.rank, &kind),
                None => Taken::No,
            };
            let priority = player.map_or(1, |index| inputs.claims.priority(**index, &kind));
            (
                inputs.devices.read(kind, source, virtual_input),
                taken,
                priority,
            )
        });
        if let Some(index) = player
            && !clash.clash_strategy().is_disabled()
        {
            if matches!(
                clash.clash_strategy(),
                crate::ClashStrategy::BufferClashing(_)
            ) {
                handler.expect_chords(inputs.claims.expected_besides(**index, own));
            }
            for chord in inputs.claims.chords_besides(**index, own) {
                handler.yield_to_chord(chord, clash.clash_strategy());
            }
        }

        let bindings = &mut *map;
        bindings.sampled = true;
        bindings
            .rebound
            .retain(|&index| handler.binding_held(&bindings.bindings[index]));

        if scratch.pending.len() < map.bindings.len() {
            scratch
                .pending
                .resize_with(map.bindings.len(), PendingBinding::default);
        }
        if !exclusive {
            let above = Above {
                claims: &inputs.claims,
                player: player.map(|index| **index),
                rank: layer.rank,
                map: own,
            };
            gather_samples(
                &mut map,
                &mut handler,
                clash,
                combo,
                now,
                above,
                &mut scratch,
            );
        }

        let replay_values: HashMap<&K, TriggerValue> = replay_frame
            .iter()
            .flat_map(|frame| frame.actions.iter())
            .map(|(key, value)| (key, *value))
            .collect();
        let mut record = recorder
            .as_ref()
            .filter(|recorder| recorder.is_recording())
            .map(|_| InputFrame {
                delta,
                actions: Vec::with_capacity(map.bindings.len()),
            });
        let map = &mut *map;
        scratch.samples.clear();
        let scratch = &mut *scratch;
        for (index, ((key, bind), samples)) in map
            .bindings
            .iter_mut()
            .zip(scratch.pending.iter_mut())
            .enumerate()
        {
            let raw = if exclusive || map.rebound.contains(&index) {
                bind.neutral()
            } else {
                samples.finish(bind, &handler, clash, combo, now)
            };
            let output = if replay_frame.is_some() || release_replay {
                replay_values
                    .get(key)
                    .copied()
                    .filter(|value| bind.accepts(*value))
                    .unwrap_or_else(|| bind.neutral())
            } else if let Some(value) = map
                .injected
                .get_mut(key)
                .and_then(|injection| injection.sample(now))
            {
                if bind.accepts(value) {
                    match (raw, value) {
                        (TriggerValue::Pressed(physical), TriggerValue::Pressed(injected))
                            if !exclusive =>
                        {
                            TriggerValue::Pressed(physical || injected)
                        }
                        _ => value,
                    }
                } else {
                    raw
                }
            } else {
                map.injected.shift_remove(key);
                raw
            };
            if let Some(frame) = &mut record {
                frame.actions.push((key.clone(), output));
            }
            let was_pressed = bind.state().pressed();
            let pressed = match (&*bind, output) {
                (crate::InputBinding::Action(binding), TriggerValue::Pressed(value)) => {
                    binding.preview_pressed(value, now, release_replay)
                }
                _ => output.is_pressed(),
            };
            scratch.samples.push(ActionSample {
                value: output,
                was_pressed,
                pressed,
                direct_press_edge: pressed && !was_pressed,
            });
        }
        if release_replay {
            map.action_combos.reset();
        } else {
            map.action_combos
                .resolve(&map.bindings, &mut scratch.samples, *combo, now);
        }
        for ((key, bind), sample) in map.bindings.iter_mut().zip(&scratch.samples) {
            let output = sample.value;
            let duration = match (&mut *bind, output) {
                (crate::InputBinding::Action(binding), TriggerValue::Pressed(value)) => {
                    binding.feed_input(value, now, release_replay)
                }
                (crate::InputBinding::Value(binding), TriggerValue::Value(value)) => {
                    binding.feed_resolved(value, now)
                }
                (crate::InputBinding::DualValue(binding), TriggerValue::DualValue(value)) => {
                    binding.feed_resolved(value, now)
                }
                _ => unreachable!("the input sample must match the binding's type"),
            };
            if let (Some(duration), Some(index)) = (duration, player)
                && !suppress_events
            {
                writer.write(InletEvent {
                    player: **index,
                    kind: key.clone(),
                    data: bind.trigger_value(),
                    duration,
                });
            }
        }
        if let (Some(recorder), Some(frame)) = (recorder.as_deref_mut(), record) {
            recorder.record(frame);
        }
    }
}

#[derive(Default)]
pub(crate) struct GatherScratch {
    pending: Vec<PendingBinding>,
    order: Vec<usize>,
    samples: Vec<ActionSample>,
}

#[derive(Default)]
struct PendingBinding {
    pressed: bool,
    button_repoll: Vec<usize>,
    x: AxisSamples,
    y: AxisSamples,
}

impl PendingBinding {
    fn finish<K: Send + Sync + 'static>(
        &mut self,
        bind: &mut crate::InputBinding,
        handler: &InputHandler<K>,
        clash: &ClashSettings,
        combo: &ComboSettings,
        now: Duration,
    ) -> TriggerValue {
        match bind {
            crate::InputBinding::Action(binding) => {
                let mut pressed = self.pressed;
                for index in self.button_repoll.drain(..) {
                    pressed |= match &mut binding.bindings[index] {
                        ButtonBinding::Chord(chord) => {
                            handler.repoll(chord.kinds(), true).is_pressed()
                        }
                        ButtonBinding::Combo(binding) => {
                            update_combo(binding, handler, clash.clash_strategy(), combo, now)
                        }
                        ButtonBinding::Single(button) => {
                            handler.repoll(&[button.kind()], true).is_pressed()
                        }
                    };
                }
                TriggerValue::Pressed(pressed)
            }
            crate::InputBinding::Value(binding) => {
                let value = self
                    .x
                    .finish(&binding.bindings, handler, binding.aggregation);
                TriggerValue::Value(binding.modify(value))
            }
            crate::InputBinding::DualValue(binding) => {
                let x = self
                    .x
                    .finish(&binding.x_bindings, handler, binding.aggregation);
                let y = self
                    .y
                    .finish(&binding.y_bindings, handler, binding.aggregation);
                TriggerValue::DualValue(binding.modify(Vec2::new(x, y)))
            }
        }
    }
}

/// The layers over that of a map.
#[derive(Clone, Copy)]
struct Above<'a> {
    claims: &'a ContextClaims,
    map: (Entity, TypeId),
    player: Option<usize>,
    rank: usize,
}

impl Above<'_> {
    fn blocked<'a>(&self, priority: u8, kinds: impl Iterator<Item = &'a BevyInputKind>) -> bool {
        self.player
            .is_some_and(|player| self.claims.blocked(player, priority, kinds))
    }

    fn allows_chord(&self, chord: &crate::button::ButtonChord) -> bool {
        self.claims.order_valid(self.map, chord)
            && !self.blocked(chord.priority(), chord.kinds().iter())
    }

    /// Whether one of them turns off this chord.
    fn hides<'b>(
        &self,
        priority: u8,
        chord: impl Iterator<Item = &'b crate::button::ButtonBindingKind> + Clone,
    ) -> bool {
        self.player
            .is_some_and(|player| self.claims.hides(player, self.rank, priority, chord))
    }

    /// Whether they turn off an end of this axis.
    fn hides_end(&self, axis: &AxisBinding, end: &crate::button::ButtonBindingKind) -> bool {
        self.blocked(
            axis.guard.as_ref().map_or(1, |guard| guard.priority()),
            [&end.kind()].into_iter(),
        ) || axis
            .guard
            .as_ref()
            .is_some_and(|guard| self.hides(guard.priority(), guard.bindings().iter().chain([end])))
    }

    /// Whether they turn off all ends of this axis.
    fn hides_axis(&self, axis: &AxisBinding) -> bool {
        match axis.kind() {
            AxisBindingKind::Buttons { plus, minus } => [plus, minus]
                .into_iter()
                .flatten()
                .all(|end| self.hides_end(axis, end)),
            AxisBindingKind::Single(kind) => self.blocked(
                axis.guard.as_ref().map_or(1, |guard| guard.priority()),
                [kind].into_iter(),
            ),
        }
    }
}

fn gather_samples<K: InputKey + Send + Sync + 'static>(
    map: &mut InputBindings<K>,
    handler: &mut InputHandler<K>,
    clash: &ClashSettings,
    combo: &ComboSettings,
    now: Duration,
    above: Above,
    scratch: &mut GatherScratch,
) {
    let routes = AxisRoutes::resolve(map, handler, clash, above);
    let immediate_axes = handler.update_routes(routes.priority.keys().cloned());
    let mut gather = AxisGather {
        handler,
        routes: &routes,
        clash,
        immediate: &immediate_axes,
        above,
    };
    scratch.order.clear();
    scratch
        .order
        .extend_from_slice(&gather.handler.processing_order);
    for &index in &scratch.order {
        if map.rebound.contains(&index) {
            continue;
        }
        let bind = &mut map.bindings[index];
        let pending = &mut scratch.pending[index];
        match bind {
            crate::InputBinding::Action(binding) => {
                pending.button_repoll.clear();
                pending.pressed = binding.mocked
                    || binding.mode_switch.as_ref().is_some_and(|chord| {
                        above.allows_chord(chord) && gather.handler.chord_held(chord)
                    });
                for (index, button) in binding.bindings.iter_mut().enumerate() {
                    let inputs = match button {
                        ButtonBinding::Chord(chord)
                            if above.allows_chord(chord)
                                && gather.handler.chord_held(chord)
                                && !above.hides(chord.priority(), chord.bindings().iter()) =>
                        {
                            chord.kinds()
                        }
                        ButtonBinding::Single(button)
                            if !above.blocked(1, [&button.kind()].into_iter())
                                && gather.handler.button_pressed(button) =>
                        {
                            &[button.kind()]
                        }
                        ButtonBinding::Combo(binding) if !binding.bindings().is_empty() => {
                            let expected = binding.expected_binding_mut(combo.tolerance(), now);
                            if above.blocked(1, [&expected.kind()].into_iter()) {
                                continue;
                            }
                            if gather.handler.button_pressed(expected)
                                && !routes.guards.contains_key(&expected.kind())
                            {
                                gather.handler.poll(&[expected.kind()], clash, true);
                            }
                            if !routes.guards.contains_key(&expected.kind()) {
                                pending.button_repoll.push(index);
                            }
                            continue;
                        }
                        _ => continue,
                    };
                    if inputs.iter().any(|kind| {
                        routes
                            .guards
                            .get(kind)
                            .is_some_and(|&priority| priority > inputs.len())
                    }) {
                        continue;
                    }
                    if let Some(value) = gather.handler.poll(inputs, clash, true) {
                        pending.pressed |= value.is_pressed();
                    } else {
                        pending.button_repoll.push(index);
                    }
                }
            }
            crate::InputBinding::Value(binding) => {
                gather.read(&binding.bindings, binding.mock, &mut pending.x)
            }
            crate::InputBinding::DualValue(binding) => {
                gather.read(&binding.x_bindings, binding.x_mock, &mut pending.x);
                gather.read(&binding.y_bindings, binding.y_mock, &mut pending.y);
            }
        }
    }
}

#[derive(Default)]
struct AxisRoutes {
    priority: HashMap<BevyInputKind, usize>,
    guards: HashMap<BevyInputKind, usize>,
}

impl AxisRoutes {
    fn resolve<K: InputKey + Send + Sync + 'static>(
        map: &InputBindings<K>,
        handler: &mut InputHandler<K>,
        clash: &ClashSettings,
        above: Above,
    ) -> Self {
        let groups = || {
            map.bindings
                .values()
                .enumerate()
                .filter(|(index, _)| !map.rebound.contains(index))
                .filter_map(|(_, binding)| match binding {
                    crate::InputBinding::Action(_) => None,
                    crate::InputBinding::Value(binding) => {
                        Some((binding.bindings.as_slice(), &[][..]))
                    }
                    crate::InputBinding::DualValue(binding) => {
                        Some((binding.x_bindings.as_slice(), binding.y_bindings.as_slice()))
                    }
                })
        };
        let button_clash_priority = |guard: &crate::button::ButtonChord| {
            if clash.clash_strategy().is_disabled() {
                return 0;
            }
            map.bindings
                .values()
                .enumerate()
                .filter(|(index, _)| !map.rebound.contains(index))
                .filter_map(|(_, binding)| match binding {
                    crate::InputBinding::Action(action) => Some(action.bindings()),
                    _ => None,
                })
                .flatten()
                .filter_map(|binding| match binding {
                    ButtonBinding::Chord(chord)
                        if chord.priority() == guard.priority()
                            && chord.len() > guard.len() + 1
                            && chord
                                .kinds()
                                .iter()
                                .any(|kind| guard.kinds().contains(kind))
                            && above.allows_chord(chord)
                            && handler.chord_held(chord)
                            && !above.hides(chord.priority(), chord.bindings().iter()) =>
                    {
                        Some(chord.len())
                    }
                    _ => None,
                })
                .max()
                .unwrap_or_default()
        };
        let mut routes = Self::default();
        let mut still_moving = HashSet::<BevyInputKind>::new();
        for (x, y) in groups() {
            let axes = || x.iter().chain(y);
            for binding in axes() {
                if binding.wait_on_activation
                    && binding.axis_kinds().any(|kind| handler.axis_blocked(kind))
                {
                    continue;
                }
                let Some(guard) = binding
                    .guard
                    .as_ref()
                    .filter(|guard| {
                        above.allows_chord(guard)
                            && handler.chord_held(guard)
                            && button_clash_priority(guard) == 0
                    })
                    .filter(|_| !above.hides_axis(binding))
                else {
                    continue;
                };
                for kind in binding.axis_kinds() {
                    let priority = routes.priority.entry(kind).or_default();
                    *priority = (*priority).max(guard.len());
                }
            }
            if axes().any(|binding| {
                binding
                    .axis_kinds()
                    .any(|kind| handler.raw(kind).get_value().abs() > 0.3)
            }) {
                still_moving.extend(
                    axes()
                        .filter(|axis| axis.wait_until_centered)
                        .flat_map(AxisBinding::axis_kinds),
                );
            }
        }
        handler
            .wait_for_center
            .retain(|kind| still_moving.contains(kind));
        for (x, y) in groups() {
            let axes = || x.iter().chain(y);
            let moving =
                axes().any(|axis| axis.axis_kinds().any(|kind| handler.raw(kind).is_pressed()));
            for binding in axes() {
                if let Some(guard) = binding.guard.as_ref()
                    && above.allows_chord(guard)
                    && !above.hides_axis(binding)
                    && routes.allows(binding, handler)
                {
                    if binding.wait_until_centered
                        && binding
                            .axis_kinds()
                            .any(|kind| still_moving.contains(&kind))
                    {
                        handler.wait_for_center.extend(binding.axis_kinds());
                    }
                    if moving && !clash.clash_strategy().is_disabled() {
                        for kind in guard.kinds() {
                            let length = routes.guards.entry(kind.clone()).or_default();
                            *length = (*length).max(guard.len() + 1);
                        }
                    }
                }
            }
        }
        routes
    }

    fn allows<K: Send + Sync + 'static>(
        &self,
        binding: &AxisBinding,
        handler: &InputHandler<K>,
    ) -> bool {
        if binding.wait_on_activation && binding.axis_kinds().any(|kind| handler.axis_blocked(kind))
        {
            return false;
        }
        if let Some(guard) = &binding.guard {
            handler.chord_held(guard)
                && binding
                    .axis_kinds()
                    .all(|kind| self.priority.get(&kind) == Some(&guard.len()))
        } else {
            binding.axis_kinds().all(|kind| {
                !self.priority.contains_key(&kind) && !handler.wait_for_center.contains(&kind)
            })
        }
    }
}

struct AxisGather<'a, K: Send + Sync + 'static> {
    handler: &'a mut InputHandler<K>,
    routes: &'a AxisRoutes,
    clash: &'a ClashSettings,
    immediate: &'a HashSet<BevyInputKind>,
    above: Above<'a>,
}

impl<K: Send + Sync + 'static> AxisGather<'_, K> {
    fn read(&mut self, bindings: &[AxisBinding], mock: Option<f32>, samples: &mut AxisSamples) {
        samples.repoll.clear();
        samples.sum = 0.0;
        samples.count = 0;
        samples.max_abs = (0.0, usize::MAX);
        samples.push(mock.unwrap_or_default(), 0);
        for (index, binding) in bindings.iter().enumerate() {
            if self.above.hides_axis(binding)
                || binding
                    .guard
                    .as_ref()
                    .is_some_and(|guard| !self.above.allows_chord(guard))
                || !self.routes.allows(binding, self.handler)
            {
                continue;
            }
            // A guarded axis is read past the clashes, so a longer chord has to be looked for.
            if let (Some(guard), AxisBindingKind::Buttons { .. }) = (&binding.guard, binding.kind())
                && !self.clash.clash_strategy().is_disabled()
                && self
                    .handler
                    .outranked(binding.input_kinds().into_iter(), guard.len() + 1)
            {
                continue;
            }
            let raw = binding.guard.is_some()
                || binding
                    .axis_kinds()
                    .any(|kind| self.immediate.contains(&kind));
            let value = if raw {
                read_axis(
                    binding,
                    self.handler,
                    self.above,
                    |handler, kind, buttons| {
                        Some(if buttons {
                            true.into()
                        } else {
                            handler.raw(kind)
                        })
                    },
                )
            } else {
                read_axis(
                    binding,
                    self.handler,
                    self.above,
                    |handler, kind, buttons| handler.poll(&[kind], self.clash, buttons),
                )
            };
            if let Some(value) = value {
                samples.push(binding.apply(value), index + 1);
            } else {
                samples.repoll.push(index);
            }
        }
    }
}

fn read_axis<K: Send + Sync + 'static>(
    axis: &AxisBinding,
    handler: &mut InputHandler<K>,
    above: Above,
    mut read: impl FnMut(&mut InputHandler<K>, BevyInputKind, bool) -> Option<crate::InputValue>,
) -> Option<f32> {
    match axis.kind() {
        AxisBindingKind::Single(kind) => {
            read(handler, kind.clone(), false).map(|value| value.get_value())
        }
        AxisBindingKind::Buttons { plus, minus } => {
            // Poll both parts even when the first has requested a repoll.
            let mut button = |binding: &Option<crate::button::ButtonBindingKind>| {
                if let Some(binding) = binding
                    .as_ref()
                    .filter(|end| handler.button_pressed(end) && !above.hides_end(axis, end))
                {
                    read(handler, binding.kind(), true)
                        .map(|value| pressed_to_value(value.is_pressed()))
                } else {
                    Some(0.0)
                }
            };
            let positive = button(plus);
            let negative = button(minus);
            Some(positive? - negative?)
        }
    }
}

#[derive(Default)]
struct AxisSamples {
    sum: f32,
    max_abs: (f32, usize),
    count: usize,
    repoll: Vec<usize>,
}

impl AxisSamples {
    fn push(&mut self, value: f32, order: usize) {
        if crate::value_to_press(value) {
            self.sum += value;
            self.count += 1;
            let (strongest, prior_order) = self.max_abs;
            if value.abs() > strongest.abs()
                || (value.abs() == strongest.abs() && order < prior_order)
            {
                self.max_abs = (value, order);
            }
        }
    }

    fn finish<K: Send + Sync + 'static>(
        &mut self,
        bindings: &[AxisBinding],
        handler: &InputHandler<K>,
        aggregation: AxisAggregation,
    ) -> f32 {
        for index in 0..self.repoll.len() {
            let binding = &bindings[self.repoll[index]];
            let value = match binding.kind() {
                AxisBindingKind::Single(kind) => handler
                    .repoll(std::slice::from_ref(kind), false)
                    .get_value(),
                AxisBindingKind::Buttons { plus, minus } => {
                    let pressed = |button: &Option<crate::button::ButtonBindingKind>| {
                        pressed_to_value(button.as_ref().is_some_and(|button| {
                            handler.button_pressed(button)
                                && handler.repoll(&[button.kind()], true).is_pressed()
                        }))
                    };
                    pressed(plus) - pressed(minus)
                }
            };
            self.push(binding.apply(value), self.repoll[index] + 1);
        }
        match aggregation {
            AxisAggregation::Average => self.sum / self.count.max(1) as f32,
            AxisAggregation::MaxAbs => self.max_abs.0,
            AxisAggregation::SumClamped => self.sum.clamp(-1.0, 1.0),
        }
    }
}
