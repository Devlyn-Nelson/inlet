//! Layer input maps so menus, dialogs, and gameplay can share devices.

use std::any::TypeId;

use bevy::{ecs::schedule::SystemSet, platform::collections::HashMap, prelude::Resource};

use crate::{BevyInputKind, InputSource, VirtualInput, button::ButtonChord, devices::Devices};

/// A context ID can be shared by maps with different action key types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InputContext(pub &'static str);

/// Active layers, ordered from lowest to highest priority.
///
/// Move a context to the top with [`Self::push`]. Unnamed maps rank below
/// named contexts. Bound-input consumption is scoped to a player. An
/// [exclusive layer](Self::push_exclusive) blocks all lower layers.
#[derive(Default, Resource)]
pub struct ActiveContexts {
    layers: Vec<ContextLayer>,
    generation: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LayerPolicy {
    Shared,
    ConsumeBindings,
    Exclusive,
}

struct ContextLayer {
    context: InputContext,
    policy: LayerPolicy,
    guard: Option<ButtonChord>,
    generation: u64,
}

impl ContextLayer {
    fn is_held(
        &self,
        devices: &Devices,
        source: InputSource,
        virtual_input: Option<&VirtualInput>,
    ) -> bool {
        self.guard.as_ref().is_none_or(|chord| {
            !chord.is_empty()
                && chord
                    .bindings()
                    .iter()
                    .all(|button| button.apply(devices.read(button.kind(), source, virtual_input)))
        })
    }
}

impl ActiveContexts {
    /// Activates this context and optionally consumes its bound inputs for
    /// lower layers belonging to the same player.
    pub fn push(&mut self, context: InputContext, consume: bool) {
        self.push_layer(context, binding_policy(consume), None);
    }

    /// Activates this context and suspends all lower layers, including unnamed
    /// maps, for every player. Use it for an app-wide modal such as a console.
    /// The context may have zero bindings.
    pub fn push_exclusive(&mut self, context: InputContext) {
        self.push_layer(context, LayerPolicy::Exclusive, None);
    }

    /// Deactivates a named layer and returns whether it was registered.
    pub fn remove(&mut self, context: InputContext) -> bool {
        let len = self.layers.len();
        self.layers.retain(|layer| layer.context != context);
        self.layers.len() != len
    }

    /// Removes and returns the highest-priority layer, if present.
    pub fn pop(&mut self) -> Option<InputContext> {
        self.layers.pop().map(|layer| layer.context)
    }

    /// Returns whether a layer is registered, including layers with an idle hold guard.
    pub fn contains(&self, context: InputContext) -> bool {
        self.layers.iter().any(|layer| layer.context == context)
    }

    /// Registers a layer that is active only while the map's sources supply the chord.
    ///
    /// With consumption enabled, this lets a temporary vehicle or drone map take
    /// over the axes it binds while the rest of the player's controls stay available.
    pub fn push_while_held(&mut self, context: InputContext, consume: bool, chord: ButtonChord) {
        self.push_layer(context, binding_policy(consume), Some(chord));
    }

    fn push_layer(
        &mut self,
        context: InputContext,
        policy: LayerPolicy,
        guard: Option<ButtonChord>,
    ) {
        self.remove(context);
        self.generation = self.generation.wrapping_add(1);
        self.layers.push(ContextLayer {
            context,
            policy,
            guard,
            generation: self.generation,
        });
    }

    fn exclusive_index(&self) -> Option<usize> {
        self.layers
            .iter()
            .rposition(|layer| layer.policy == LayerPolicy::Exclusive)
    }

    fn visible(&self) -> impl Iterator<Item = (usize, &ContextLayer)> {
        self.layers
            .iter()
            .enumerate()
            .skip(self.exclusive_index().unwrap_or(0))
    }

    pub(crate) fn text_contexts(
        &self,
        devices: &Devices,
    ) -> impl Iterator<Item = (InputContext, u64)> {
        self.visible()
            .filter(move |(_, layer)| layer.is_held(devices, InputSource::default(), None))
            .map(|(_, layer)| (layer.context, layer.generation))
    }

    pub(crate) fn text_generation(&self, context: InputContext) -> Option<u64> {
        self.visible()
            .find_map(|(_, layer)| (layer.context == context).then_some(layer.generation))
    }

    pub(crate) fn layer(
        &self,
        context: Option<InputContext>,
        devices: &Devices,
        source: InputSource,
        virtual_input: Option<&VirtualInput>,
    ) -> Option<(usize, bool)> {
        let Some(context) = context else {
            return self.exclusive_index().is_none().then_some((0, false));
        };
        self.visible()
            .find(|(_, layer)| {
                layer.context == context && layer.is_held(devices, source, virtual_input)
            })
            .map(|(index, layer)| (index + 1, layer.policy != LayerPolicy::Shared))
    }
}

fn binding_policy(consume: bool) -> LayerPolicy {
    if consume {
        LayerPolicy::ConsumeBindings
    } else {
        LayerPolicy::Shared
    }
}

/// Use [`InletSystems::All`] to run after input, or
/// `InletSystems::<Action>::map()` to order or condition a single map type.
pub struct InletSystems<K = ()>(std::marker::PhantomData<K>);

impl InletSystems<()> {
    #[allow(non_upper_case_globals)]
    pub const All: InletSet = InletSet::All;
}

impl<K: 'static> InletSystems<K> {
    pub fn map() -> InletSet {
        InletSet::Map(TypeId::of::<K>())
    }
}

/// Input processing sets in `PreUpdate`.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, SystemSet)]
pub enum InletSet {
    All,
    #[doc(hidden)]
    Map(TypeId),
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, SystemSet)]
pub(crate) enum InputStage {
    Begin,
    Claim,
    Resolve,
    Reset,
}

/// Claims from every map are gathered before any map resolves. A maximum
/// priority makes resolution independent of plugin installation order.
#[derive(Default, Resource)]
pub(crate) struct ContextClaims {
    pub frame: usize,
    claims: HashMap<usize, HashMap<BevyInputKind, usize>>,
}

impl ContextClaims {
    pub(crate) fn begin(mut claims: bevy::prelude::ResMut<Self>) {
        claims.frame = claims.frame.wrapping_add(1);
        for inputs in claims.claims.values_mut() {
            inputs.clear();
        }
    }

    pub(crate) fn claim(&mut self, player: usize, rank: usize, kind: BevyInputKind) {
        let owner = self
            .claims
            .entry(player)
            .or_default()
            .entry(kind)
            .or_default();
        *owner = (*owner).max(rank);
    }

    pub(crate) fn is_consumed(&self, player: usize, rank: usize, kind: &BevyInputKind) -> bool {
        self.claims
            .get(&player)
            .and_then(|claims| claims.get(kind))
            .is_some_and(|&owner| owner > rank)
    }
}
