//! Layer input maps so menus, dialogs, and gameplay can share devices.

use std::any::TypeId;

use bevy::{ecs::schedule::SystemSet, platform::collections::HashMap, prelude::Resource};

use crate::{BevyInputKind, InputSource, VirtualInput, button::ButtonChord, devices::Devices};

/// A context ID can be shared by maps with different action key types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InputContext(pub &'static str);

/// Active layers, ordered from lowest to highest priority.
///
/// Move a context to the top with [`Self::push`]. Maps with no context are
/// always enabled and rank below every named context.
#[derive(Default, Resource)]
pub struct ActiveContexts {
    layers: Vec<(InputContext, bool, Option<ButtonChord>)>,
}

impl ActiveContexts {
    /// Activates this context and optionally consumes its bound inputs for
    /// lower layers belonging to the same player.
    pub fn push(&mut self, context: InputContext, consume: bool) {
        self.remove(context);
        self.layers.push((context, consume, None));
    }

    pub fn remove(&mut self, context: InputContext) -> bool {
        let len = self.layers.len();
        self.layers.retain(|(id, _, _)| *id != context);
        self.layers.len() != len
    }

    pub fn pop(&mut self) -> Option<InputContext> {
        self.layers.pop().map(|(id, _, _)| id)
    }

    pub fn contains(&self, context: InputContext) -> bool {
        self.layers.iter().any(|(id, _, _)| *id == context)
    }

    /// A context that is active only while the selected device holds a chord.
    pub fn push_while_held(&mut self, context: InputContext, consume: bool, chord: ButtonChord) {
        self.remove(context);
        self.layers.push((context, consume, Some(chord)));
    }

    pub(crate) fn layer(
        &self,
        context: Option<InputContext>,
        devices: &Devices,
        source: InputSource,
        virtual_input: Option<&VirtualInput>,
    ) -> Option<(usize, bool)> {
        let Some(context) = context else {
            return Some((0, false));
        };
        self.layers
            .iter()
            .enumerate()
            .find_map(|(index, (id, consume, guard))| {
                if *id != context {
                    return None;
                }
                let active = guard.as_ref().is_none_or(|chord| {
                    !chord.is_empty()
                        && chord.bindings().iter().all(|button| {
                            button.apply(devices.read(button.kind(), source, virtual_input))
                        })
                });
                active.then_some((index + 1, *consume))
            })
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
