//! Layer input maps so menus, dialogs, and gameplay can share devices.

use std::any::TypeId;

use bevy::{
    ecs::schedule::SystemSet,
    platform::collections::HashMap,
    prelude::{Entity, Resource},
};

use crate::{
    BevyInputKind, InputSource, VirtualInput,
    button::{ButtonBindingKind, ButtonChord},
    devices::Devices,
};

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

/// How a context shares its inputs with the layers below it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContextPriority {
    /// Lower layers see the same inputs.
    #[default]
    Shared,
    /// Takes a button from lower layers while one of its own bindings uses it, and the axes
    /// that it binds. A longer chord still wins, whichever layer it is on, so LB + X below
    /// works although this layer binds LB alone. Lower layers get a button that is still held
    /// back as soon as this layer stops using it.
    OverwriteExact,
    /// Like [`Self::OverwriteExact`], and turns off the chords of lower layers that are part of
    /// a longer chord of this one, for as long as this layer is active. With LB + X + Up here,
    /// LB + X below does nothing, so it cannot act on the way to the longer chord. Single
    /// buttons below still act.
    OverwriteSimilar,
    /// Takes every input that it binds from lower layers, chords included. Use it for menus.
    Consume,
}

/// Options for [`ActiveContexts::push_with`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContextOptions {
    pub priority: ContextPriority,
    /// Lets inputs that are held already count when this context starts. Without it they must
    /// be released first. Use it to swap between ways to play, such as walking and swimming,
    /// and not for what a menu returns to.
    pub carry_held: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LayerPolicy {
    Shared,
    OverwriteExact,
    OverwriteSimilar,
    ConsumeBindings,
    Exclusive,
}

/// An active layer as an input map sees it.
#[derive(Clone, Copy)]
pub(crate) struct ActiveLayer {
    pub rank: usize,
    pub consumes: bool,
    pub overrides: bool,
    /// Whether its chords turn off those of lower layers that are part of them.
    pub similar: bool,
    pub carry_held: bool,
}

struct ContextLayer {
    context: InputContext,
    policy: LayerPolicy,
    carry_held: bool,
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

    /// Activates this context with a priority over lower layers, and with or without the
    /// inputs that are held already.
    pub fn push_with(&mut self, context: InputContext, options: ContextOptions) {
        let policy = match options.priority {
            ContextPriority::Shared => LayerPolicy::Shared,
            ContextPriority::OverwriteExact => LayerPolicy::OverwriteExact,
            ContextPriority::OverwriteSimilar => LayerPolicy::OverwriteSimilar,
            ContextPriority::Consume => LayerPolicy::ConsumeBindings,
        };
        self.push_layer(context, policy, None);
        if let Some(layer) = self.layers.last_mut() {
            layer.carry_held = options.carry_held;
        }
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
            carry_held: false,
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
    ) -> Option<ActiveLayer> {
        let Some(context) = context else {
            return self.exclusive_index().is_none().then_some(ActiveLayer {
                rank: 0,
                consumes: false,
                overrides: false,
                similar: false,
                carry_held: false,
            });
        };
        self.visible()
            .find(|(_, layer)| {
                layer.context == context && layer.is_held(devices, source, virtual_input)
            })
            .map(|(index, layer)| ActiveLayer {
                rank: index + 1,
                consumes: matches!(
                    layer.policy,
                    LayerPolicy::ConsumeBindings | LayerPolicy::Exclusive
                ),
                overrides: matches!(
                    layer.policy,
                    LayerPolicy::OverwriteExact | LayerPolicy::OverwriteSimilar
                ),
                similar: layer.policy == LayerPolicy::OverwriteSimilar,
                carry_held: layer.carry_held,
            })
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
    Expect,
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
    held: HashMap<usize, HashMap<BevyInputKind, HeldClaim>>,
    chords: HashMap<usize, Vec<MapChord>>,
    /// Every chord of the active maps, held or not.
    possible: HashMap<usize, Vec<KnownChord>>,
}

/// The longest held binding that uses an input, and the highest layer that overrides others
/// with one of that length.
#[derive(Clone, Copy)]
struct HeldClaim {
    len: usize,
    rank: usize,
}

/// A chord that an active map binds.
struct KnownChord {
    map: (Entity, TypeId),
    rank: usize,
    /// Whether it turns off the chords of lower layers that are part of it.
    similar: bool,
    buttons: Vec<ButtonBindingKind>,
}

/// A chord whose buttons are all held.
struct MapChord {
    /// The map that hides shorter bindings for it by itself. None does for a chord on an axis.
    map: Option<(Entity, TypeId)>,
    rank: usize,
    kinds: Vec<BevyInputKind>,
}

/// Whether a higher layer has taken an input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Taken {
    No,
    /// It has to be released before this layer can use it.
    UntilReleased,
    /// This layer can use it as soon as the other one stops.
    ForNow,
}

impl ContextClaims {
    pub(crate) fn begin(mut claims: bevy::prelude::ResMut<Self>) {
        claims.frame = claims.frame.wrapping_add(1);
        for inputs in claims.claims.values_mut() {
            inputs.clear();
        }
        for inputs in claims.held.values_mut() {
            inputs.clear();
        }
        for chords in claims.chords.values_mut() {
            chords.clear();
        }
        for chords in claims.possible.values_mut() {
            chords.clear();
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

    /// Notes an input of a held binding of `len` inputs. Only the bindings of overriding layers
    /// take it, but a longer one on any layer beats theirs.
    pub(crate) fn claim_held(
        &mut self,
        player: usize,
        layer: ActiveLayer,
        kind: BevyInputKind,
        len: usize,
    ) {
        let rank = if layer.overrides { layer.rank } else { 0 };
        let new = HeldClaim { len, rank };
        self.held
            .entry(player)
            .or_default()
            .entry(kind)
            .and_modify(|old| {
                if (len, rank) > (old.len, old.rank) {
                    *old = new;
                }
            })
            .or_insert(new);
    }

    pub(crate) fn claim_chord(
        &mut self,
        player: usize,
        map: Option<(Entity, TypeId)>,
        rank: usize,
        kinds: &[BevyInputKind],
    ) {
        self.chords.entry(player).or_default().push(MapChord {
            map,
            rank,
            kinds: kinds.to_vec(),
        });
    }

    /// Notes a chord of an active map, held or not.
    pub(crate) fn expect_chord<'a>(
        &mut self,
        player: usize,
        map: (Entity, TypeId),
        layer: ActiveLayer,
        buttons: impl Iterator<Item = &'a ButtonBindingKind>,
    ) {
        self.possible.entry(player).or_default().push(KnownChord {
            map,
            rank: layer.rank,
            similar: layer.similar,
            buttons: buttons.cloned().collect(),
        });
    }

    /// Whether a higher layer turns this chord off, because it is part of a longer one there.
    pub(crate) fn hides<'a>(
        &self,
        player: usize,
        rank: usize,
        chord: impl Iterator<Item = &'a ButtonBindingKind> + Clone,
    ) -> bool {
        let len = chord.clone().count();
        let same = |a: &ButtonBindingKind, b: &ButtonBindingKind| {
            a.kind() == b.kind() && a.stick_direction() == b.stick_direction()
        };
        len > 1
            && self
                .possible
                .get(&player)
                .into_iter()
                .flatten()
                .any(|over| {
                    over.similar
                        && over.rank > rank
                        && over.buttons.len() > len
                        && chord
                            .clone()
                            .all(|button| over.buttons.iter().any(|other| same(button, other)))
                        && self.can_form(player, over)
                })
    }

    /// Whether no higher layer consumes an input of the chord.
    fn can_form(&self, player: usize, chord: &KnownChord) -> bool {
        chord
            .buttons
            .iter()
            .all(|button| !self.is_consumed(player, chord.rank, &button.kind()))
    }

    /// The inputs that a chord of another map of the player may still need. Chords that a
    /// higher layer makes impossible are left out.
    pub(crate) fn expected_besides(
        &self,
        player: usize,
        map: (Entity, TypeId),
    ) -> impl Iterator<Item = BevyInputKind> {
        self.possible
            .get(&player)
            .into_iter()
            .flatten()
            .filter(move |chord| {
                chord.map != map
                    && self.can_form(player, chord)
                    && !self.hides(player, chord.rank, chord.buttons.iter())
            })
            .flat_map(|chord| chord.buttons.iter().map(ButtonBindingKind::kind))
    }

    /// The held chords that this map has to yield to: those of the player's other maps, and
    /// those on axes. Those that a higher layer consumed are not held.
    pub(crate) fn chords_besides(
        &self,
        player: usize,
        map: (Entity, TypeId),
    ) -> impl Iterator<Item = &[BevyInputKind]> {
        self.chords
            .get(&player)
            .into_iter()
            .flatten()
            .filter(move |chord| {
                let free = |kind| !self.is_consumed(player, chord.rank, kind);
                chord.map != Some(map) && chord.kinds.iter().all(free)
            })
            .map(|chord| chord.kinds.as_slice())
    }

    pub(crate) fn taken(&self, player: usize, rank: usize, kind: &BevyInputKind) -> Taken {
        if self.is_consumed(player, rank, kind) {
            return Taken::UntilReleased;
        }
        match self.held.get(&player).and_then(|held| held.get(kind)) {
            Some(claim) if claim.rank > rank => Taken::ForNow,
            _ => Taken::No,
        }
    }

    fn is_consumed(&self, player: usize, rank: usize, kind: &BevyInputKind) -> bool {
        self.claims
            .get(&player)
            .and_then(|claims| claims.get(kind))
            .is_some_and(|&owner| owner > rank)
    }
}
