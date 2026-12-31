//! Buffered input for fixed-timestep simulation.

use std::collections::VecDeque;

use bevy::{
    app::FixedPreUpdate,
    ecs::schedule::{IntoScheduleConfigs, SystemSet},
    prelude::{App, Component, Query},
};
use indexmap::IndexMap;

use crate::{
    ActionSnapshot, InputBindings, MockMode, PlayerIndex, TriggerValue, button::ActionableState,
    plugins::InputKey,
};

/// Fixed-timestep consumers can run after this set in `FixedPreUpdate`,
/// or read [`FixedInput`] in `FixedUpdate`.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, SystemSet)]
pub struct FixedInletSystems;

struct FixedAction {
    latest: ActionSnapshot,
    current: ActionSnapshot,
    edges: VecDeque<ActionSnapshot>,
}

/// Opts an entity's map into fixed-tick sampling. Transitions queue until a
/// fixed tick consumes them. Multiple edges for one action are consumed in
/// order, one per fixed tick.
///
/// Add this beside [`InputBindings<K>`] on the same entity. Read it in
/// `FixedUpdate` for gameplay such as physics jumps, or after
/// [`FixedInletSystems`] in `FixedPreUpdate`.
#[derive(Component)]
pub struct FixedInput<K> {
    actions: IndexMap<K, FixedAction>,
}

impl<K> Default for FixedInput<K> {
    fn default() -> Self {
        Self {
            actions: IndexMap::new(),
        }
    }
}

impl<K: InputKey> FixedInput<K> {
    /// Returns the resolved state presented to the current tick, if sampled.
    pub fn get(&self, action: &K) -> Option<ActionSnapshot> {
        self.actions.get(action).map(|input| input.current)
    }

    pub fn just_pressed(&self, action: &K) -> bool {
        self.get(action)
            .is_some_and(|snapshot| snapshot.state.is_just_pressed())
    }

    pub fn just_released(&self, action: &K) -> bool {
        self.get(action)
            .is_some_and(|snapshot| snapshot.state.is_just_released())
    }

    /// Takes the values processed on this simulation tick for prediction or replay.
    pub fn commands(&self, player: PlayerIndex, tick: u64) -> InputCommands<K> {
        InputCommands {
            player: player.0,
            tick,
            actions: self
                .actions
                .iter()
                .map(|(key, state)| (key.clone(), state.current.value))
                .collect(),
        }
    }
}

/// A semantic input sample for one player and fixed tick.
///
/// Enable `serde` to transmit or store samples. The application owns transport,
/// player-to-map routing, and tick ordering.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug)]
pub struct InputCommands<K> {
    pub player: usize,
    pub tick: u64,
    pub actions: Vec<(K, TriggerValue)>,
}

impl<K: InputKey + Send + Sync + 'static> InputCommands<K> {
    /// Replaces prior injected input on the target map, using exclusive input mode.
    /// Call before the input update that will process this tick's values. The
    /// caller selects the target map and tick ordering.
    pub fn apply(&self, bindings: &mut InputBindings<K>) {
        bindings.set_mock_mode(MockMode::Exclusive);
        bindings.clear_injected();
        for (action, value) in &self.actions {
            bindings.inject(action, crate::Injection::Set(*value));
        }
    }
}

pub(crate) fn install_fixed<K: InputKey + Send + Sync + 'static>(app: &mut App) {
    app.add_systems(FixedPreUpdate, consume::<K>.in_set(FixedInletSystems));
}

pub(crate) fn sample<K: InputKey + Send + Sync + 'static>(
    mut maps: Query<(
        &InputBindings<K>,
        &crate::manager::InputHandler<K>,
        &mut FixedInput<K>,
    )>,
) {
    for (map, handler, mut fixed) in &mut maps {
        fixed
            .actions
            .retain(|key, _| map.get_binding(key).is_some());
        for (key, snapshot) in map.snapshot() {
            let input = fixed.actions.entry(key).or_insert_with(|| FixedAction {
                latest: snapshot,
                current: without_edge(snapshot),
                edges: VecDeque::new(),
            });
            if handler.block_on_resume {
                input.edges.clear();
            } else if snapshot.state.is_just_pressed() || snapshot.state.is_just_released() {
                input.edges.push_back(snapshot);
            } else if snapshot.state == ActionableState::Released && input.latest.state.is_pressed()
            {
                // Context deactivation and disable reset directly to Released.
                input.edges.clear();
            }
            input.latest = snapshot;
        }
    }
}

fn consume<K: InputKey + Send + Sync + 'static>(mut maps: Query<&mut FixedInput<K>>) {
    for mut fixed in &mut maps {
        for input in fixed.actions.values_mut() {
            input.current = input
                .edges
                .pop_front()
                .unwrap_or_else(|| without_edge(input.latest));
        }
    }
}

fn without_edge(mut snapshot: ActionSnapshot) -> ActionSnapshot {
    snapshot.state = if snapshot.state.is_pressed() {
        ActionableState::Pressed
    } else {
        ActionableState::Released
    };
    snapshot
}
