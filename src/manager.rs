//! [`InputHandler`] related types.
use std::{fmt::Display, marker::PhantomData, time::Duration};

use bevy::{
    ecs::component::Component,
    platform::collections::{HashMap, HashSet, hash_map::Entry},
};

use crate::{
    BevyInputKind, ClashSettings, ClashStrategy, InputBinding, InputValue,
    button::ButtonBindingKind, context::Taken,
};

/// Current state of an input.
#[derive(Debug, Default)]
enum InputStateKind {
    /// State is currently inactive.
    #[default]
    Inactive,
    /// At least 1 input wants to
    Clashing(usize),
    /// Input is being buffered and is being reported as inactive, shall become released with
    /// the same `usize` for at least 1 frame.
    Buffered {
        /// When the buffered state was entered.
        start: Duration,
        /// Current largest chord trying to access the binding.
        chord_len: usize,
        /// Largest chord trying to access the binding in the previous frame.
        last_chord_len: usize,
    },
    /// State is currently active if you meet the priority stored.
    Active {
        chord_len: usize,
        last_chord_len: usize,
    },
}

impl InputStateKind {
    fn inactive() -> Self {
        Self::Inactive
    }
    fn clashing(len: usize) -> Self {
        Self::Clashing(len)
    }
    fn buffered(len: usize, now: Duration) -> Self {
        Self::Buffered {
            start: now,
            chord_len: len,
            last_chord_len: len,
        }
    }
    fn active(len: usize) -> Self {
        Self::Active {
            chord_len: len,
            last_chord_len: len,
        }
    }
    fn replace(&mut self, new: Self) {
        *self = new;
    }
}

impl Display for InputStateKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InputStateKind::Inactive => write!(f, "Inactive"),
            InputStateKind::Clashing(len) => write!(f, "Clashing({len})"),
            InputStateKind::Buffered { chord_len, .. } => write!(f, "Buffered({chord_len})"),
            InputStateKind::Active { chord_len, .. } => write!(f, "Active({chord_len})"),
        }
    }
}

#[derive(Debug, Default)]
struct InputState {
    priority: u8,
    /// The last frame this was updated by a poll call.
    frame: usize,
    /// The actual state.
    kind: InputStateKind,
    /// The last input feed into the state.
    value: InputValue,
    gates: Vec<ButtonGate>,
    consumed: bool,
    captured_axis: bool,
    can_clash: bool,
    /// A chord in another map of the player has this input.
    chord_elsewhere: bool,
    previous: InputValue,
    stick_positive: bool,
    stick_negative: bool,
    previous_stick_positive: bool,
    previous_stick_negative: bool,
}

#[derive(Debug)]
struct ButtonGate {
    button: ButtonBindingKind,
    blocked: bool,
}

/// Management of a players bindings and the states.
#[derive(Component, Debug)]
pub struct InputHandler<K: Send + Sync + 'static> {
    key: PhantomData<K>,
    now: Duration,
    pub(crate) processed_frame: Option<usize>,
    pub(crate) context: Option<crate::InputContext>,
    pub(crate) block_on_resume: bool,
    pub(crate) was_exclusive: bool,
    clock: Option<Duration>,
    pub(crate) wait_for_center: HashSet<BevyInputKind>,
    routed_axes: HashSet<BevyInputKind>,
    pub(crate) processing_order: Vec<usize>,
    newly_pressed: Vec<(BevyInputKind, bool)>,
    settings: Option<(ClashSettings, crate::ComboSettings)>,
    /// a counter that is increased when ever `Self::tick` is called.
    frame: usize,
    /// All known bindings and the state of the input.
    clashables: HashMap<BevyInputKind, InputState>,
}

impl<K: Send + Sync + 'static> Default for InputHandler<K> {
    fn default() -> Self {
        Self {
            key: PhantomData,
            now: Duration::ZERO,
            processed_frame: None,
            context: None,
            block_on_resume: false,
            was_exclusive: false,
            clock: None,
            wait_for_center: Default::default(),
            routed_axes: Default::default(),
            processing_order: Vec::new(),
            newly_pressed: Vec::new(),
            settings: None,
            frame: 0,
            clashables: HashMap::default(),
        }
    }
}

/// Disables processing for this entity's [`crate::InputBindings<K>`] and clears its state.
///
/// Remove the component to resume. Buttons that are already held must release
/// before they can activate the map again. Other action key types are independent.
#[derive(Debug, Component)]
pub struct DisableInputManager<K>(PhantomData<K>);

impl<K> DisableInputManager<K> {
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<K> Default for DisableInputManager<K> {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(PartialEq, Eq)]
enum Outy {
    Hide,
    Show,
    Repoll,
}

impl<K: Send + Sync + 'static> InputHandler<K> {
    /// Does some internal cleaning that is only possible between bindings checking for their inputs
    /// because we can assume that all (or none) of the inputs have been given a change to fight for priority.
    ///
    /// - if the input state has a frame not equal to the current frame: change to inactive.
    /// - else if the input state is buffered and the timer has expired: change to active.
    /// - else if the input state is clashing : change to active.
    /// - increases the internal counter for "frames" after all above steps.
    ///
    pub fn tick(&mut self, clash_settings: &ClashSettings, now: Duration) {
        self.now = now;
        let cr = clash_settings.chord_regression();
        for (_c, state) in self.clashables.iter_mut() {
            let new = if state.frame != self.frame {
                if matches!(state.kind, InputStateKind::Inactive) {
                    None
                } else {
                    Some(InputStateKind::inactive())
                }
            } else if let ClashStrategy::BufferClashing(duration)
            | ClashStrategy::BufferAll(duration) = clash_settings.clash_strategy()
                && let InputStateKind::Buffered {
                    start,
                    chord_len,
                    last_chord_len,
                } = &state.kind
            {
                if duration.is_none_or(|delay| now.saturating_sub(*start) >= delay) {
                    Some(InputStateKind::Active {
                        chord_len: if cr { 0 } else { *chord_len },
                        last_chord_len: (*chord_len).max(*last_chord_len),
                    })
                } else {
                    None
                }
            } else if let InputStateKind::Clashing(priority) = &state.kind {
                Some(InputStateKind::active(*priority))
            } else {
                None
            };
            match &mut state.kind {
                InputStateKind::Buffered {
                    chord_len,
                    last_chord_len,
                    ..
                }
                | InputStateKind::Active {
                    chord_len,
                    last_chord_len,
                } => {
                    *last_chord_len = *chord_len;
                    if cr {
                        *chord_len = 0;
                    }
                }
                _ => {}
            }
            if let Some(new) = new {
                state.kind.replace(new);
            }
        }
        self.frame += 1;
    }
    /// Updates the physical input registry when bindings are edited.
    pub(crate) fn update_list(&mut self, map: &indexmap::IndexMap<K, InputBinding>) {
        self.processing_order.clear();
        self.processing_order.extend(0..map.len());
        self.processing_order.sort_by_cached_key(|&index| {
            let length = match &map[index] {
                InputBinding::Action(binding) => binding
                    .bindings()
                    .iter()
                    .filter_map(|binding| {
                        if let crate::button::ButtonBinding::Chord(chord) = binding {
                            Some(chord.len())
                        } else {
                            None
                        }
                    })
                    .max()
                    .unwrap_or(1),
                _ => 1,
            };
            std::cmp::Reverse(length)
        });
        let mut counts = HashMap::<BevyInputKind, usize>::default();
        for binding in map.values() {
            for kind in binding.input_kinds() {
                *counts.entry(kind).or_default() += 1;
            }
            if let InputBinding::Action(binding) = binding {
                for button in binding.bindings() {
                    if let crate::button::ButtonBinding::Chord(chord) = button {
                        for kind in chord.kinds() {
                            *counts.entry(kind.clone()).or_default() += 1;
                        }
                    }
                }
            }
        }
        self.clashables.retain(|kind, _| counts.contains_key(kind));
        for (kind, count) in counts {
            self.clashables.entry(kind).or_default().can_clash = count > 1;
        }
        let mut registered = HashMap::<BevyInputKind, Vec<&ButtonBindingKind>>::default();
        for binding in map.values() {
            match binding {
                InputBinding::Action(action) => {
                    for button in action
                        .bindings()
                        .iter()
                        .flat_map(|binding| binding.buttons())
                        .chain(action.mode_switch.iter().flat_map(|chord| chord.bindings()))
                    {
                        registered.entry(button.kind()).or_default().push(button);
                    }
                }
                InputBinding::Value(value) => {
                    for button in value
                        .bindings()
                        .iter()
                        .flat_map(|axis| axis.button_predicates())
                    {
                        registered.entry(button.kind()).or_default().push(button);
                    }
                }
                InputBinding::DualValue(value) => {
                    for button in value
                        .x_bindings()
                        .iter()
                        .chain(value.y_bindings())
                        .flat_map(|axis| axis.button_predicates())
                    {
                        registered.entry(button.kind()).or_default().push(button);
                    }
                }
            }
        }
        for (kind, state) in &mut self.clashables {
            let mut buttons = registered.remove(kind).unwrap_or_default();
            state.gates.retain(|gate| {
                let present = buttons.contains(&&gate.button);
                buttons.retain(|&button| button != &gate.button);
                present
            });
            for button in buttons {
                if state.gates.iter().all(|gate| gate.button != *button) {
                    state.gates.push(ButtonGate {
                        button: button.clone(),
                        blocked: false,
                    });
                }
            }
        }
    }

    pub(crate) fn update_settings(
        &mut self,
        clash: ClashSettings,
        combo: crate::ComboSettings,
    ) -> bool {
        let settings = (clash, combo);
        let changed = self.settings.is_some_and(|old| old != settings);
        if changed {
            for state in self.clashables.values_mut() {
                state.kind = InputStateKind::Inactive;
            }
        }
        self.settings = Some(settings);
        changed
    }

    pub(crate) fn poll_interrupt(
        &self,
        combo: &crate::button::ButtonCombo,
        axis_interrupts: bool,
    ) -> bool {
        self.newly_pressed.iter().any(|(kind, is_button)| {
            (axis_interrupts || *is_button)
                && !combo.bindings().iter().any(|button| button.kind() == *kind)
        })
    }

    /// Tries to return the newest value associated with the binding.
    ///
    /// If `None` is returned then you must [`Self::repoll`] after all inputs have been polled
    pub(crate) fn poll(
        &mut self,
        clashable: &[BevyInputKind],
        clash_settings: &ClashSettings,
        buttons: bool,
    ) -> Option<InputValue> {
        if clashable.is_empty() {
            return Some(InputValue::default());
        }
        // Are all inputs pressed
        let mut pressed = true;
        // the buffered input with the oldest instant.
        let mut oldest_press = None::<Duration>;
        for c in clashable.iter() {
            match self.clashables.entry(c.clone()) {
                Entry::Occupied(o) => {
                    if buttons || o.get().value.is_pressed() {
                        if let InputStateKind::Buffered { start, .. } = &o.get().kind {
                            oldest_press =
                                Some(oldest_press.map_or(*start, |oldest| oldest.min(*start)));
                        }
                    } else {
                        pressed = false;
                    }
                }
                Entry::Vacant(v) => {
                    #[cfg(feature = "inlet_log")]
                    bevy::log::warn!("polled unregistered bevy input in manager. ({c:?})");
                    v.insert(InputState {
                        frame: self.frame,
                        kind: InputStateKind::inactive(),
                        ..Default::default()
                    });
                }
            }
        }
        let mut repoll = if pressed { Outy::Show } else { Outy::Hide };
        let chord_length = clashable.len();
        // The mouse and its wheel are never held, so what waits for them would lose them.
        let momentary = clashable
            .iter()
            .any(|kind| matches!(kind, BevyInputKind::Axis(crate::BevyAxisKind::MouseAxis(_))));
        for c in clashable.iter() {
            // UNWRAP the first for loop pass should insure that all clashables are in the map.
            let state = self.clashables.get_mut(c).unwrap();
            let new_state = if pressed {
                match &mut state.kind {
                    InputStateKind::Inactive => match clash_settings.clash_strategy() {
                        ClashStrategy::Unbuffered => Some(InputStateKind::clashing(chord_length)),
                        ClashStrategy::BufferAll(_) | ClashStrategy::BufferClashing(_)
                            if momentary =>
                        {
                            Some(InputStateKind::active(chord_length))
                        }
                        ClashStrategy::BufferClashing(_)
                            if !state.can_clash && !state.chord_elsewhere =>
                        {
                            Some(InputStateKind::active(chord_length))
                        }
                        ClashStrategy::BufferAll(_) | ClashStrategy::BufferClashing(_) => {
                            Some(InputStateKind::buffered(chord_length, self.now))
                        }
                        ClashStrategy::Disabled => Some(InputStateKind::active(chord_length)),
                    },
                    InputStateKind::Clashing(len) => {
                        if chord_length > *len {
                            Some(InputStateKind::clashing(chord_length))
                        } else {
                            None
                        }
                    }
                    InputStateKind::Buffered { chord_len, .. }
                        if momentary && chord_length >= *chord_len =>
                    {
                        Some(InputStateKind::active(chord_length))
                    }
                    InputStateKind::Buffered {
                        start,
                        chord_len,
                        last_chord_len: _,
                    } => {
                        if let Some(oldest) = oldest_press
                            && oldest < *start
                        {
                            *start = oldest;
                        }
                        if chord_length > *chord_len {
                            *chord_len = chord_length;
                        }
                        None
                    }
                    InputStateKind::Active {
                        chord_len,
                        last_chord_len,
                    } => {
                        if chord_length > *chord_len {
                            Some(InputStateKind::Active {
                                chord_len: chord_length,
                                last_chord_len: if momentary {
                                    chord_length
                                } else {
                                    *last_chord_len
                                },
                            })
                        } else {
                            None
                        }
                    }
                }
            } else {
                None
            };
            if let Some(new) = new_state {
                state.kind.replace(new);
            }
            if pressed && state.frame != self.frame {
                state.frame = self.frame;
            }
            match &state.kind {
                InputStateKind::Clashing(_) => {
                    if matches!(repoll, Outy::Show) {
                        repoll = Outy::Repoll;
                    }
                }
                InputStateKind::Buffered { .. } => {
                    if matches!(repoll, Outy::Show | Outy::Repoll) {
                        repoll = Outy::Hide;
                    }
                }
                InputStateKind::Active { last_chord_len, .. } => {
                    if pressed
                        && matches!(clash_settings.clash_strategy(), ClashStrategy::Unbuffered)
                    {
                        if matches!(repoll, Outy::Show) {
                            repoll = Outy::Repoll;
                        }
                    } else if !clash_settings.clash_strategy().is_disabled()
                        && *last_chord_len != chord_length
                    {
                        repoll = Outy::Hide;
                    }
                }
                InputStateKind::Inactive => {}
            }
        }

        match repoll {
            Outy::Hide => Some(InputValue::default()),
            Outy::Show if buttons => Some(InputValue::Pressed(true)),
            Outy::Show => {
                // UNWRAP the first for loop pass should insure that all clashables are in the map.
                let val = self
                    .clashables
                    .get(&clashable[0])
                    .map(|asdf| asdf.value)
                    .unwrap_or_default();
                Some(val)
            }
            Outy::Repoll => None,
        }
    }
    /// Only preforms a check of what input to use, does not preform any state changing.
    ///
    /// It is expected that this is only ever called on inputs that got a `None` from [`Self::poll`].
    pub(crate) fn repoll(&self, clashable: &[BevyInputKind], buttons: bool) -> InputValue {
        if clashable.is_empty() {
            return InputValue::default();
        }
        let visible = clashable.iter().all(|kind| {
            self.clashables.get(kind).is_some_and(|state| {
                state.frame == self.frame
                    && match state.kind {
                        InputStateKind::Clashing(chord_len)
                        | InputStateKind::Active { chord_len, .. } => clashable.len() == chord_len,
                        _ => false,
                    }
            })
        });
        if !visible {
            return InputValue::default();
        }
        if buttons {
            return InputValue::Pressed(true);
        }
        self.clashables
            .get(&clashable[0])
            .map(|asdf| asdf.value)
            .unwrap_or_default()
    }
    pub(crate) fn update_clock(
        &mut self,
        real_now: Duration,
        real_delta: Duration,
        delta: Duration,
    ) -> Duration {
        let base = self
            .clock
            .unwrap_or_else(|| real_now.saturating_sub(real_delta));
        let updated = base.saturating_add(delta);
        self.clock = Some(updated);
        updated
    }

    pub(crate) fn suspend(&mut self) {
        *self = Self {
            block_on_resume: true,
            ..Self::default()
        };
    }

    pub(crate) fn update_routes(
        &mut self,
        active: impl Iterator<Item = BevyInputKind>,
    ) -> HashSet<BevyInputKind> {
        let last_routes = std::mem::take(&mut self.routed_axes);
        self.routed_axes.extend(active);
        for kind in last_routes.difference(&self.routed_axes) {
            if let Some(state) = self.clashables.get_mut(kind)
                && state.value.is_pressed()
            {
                state.kind = InputStateKind::active(1);
                state.frame = self.frame;
            }
        }
        last_routes
    }

    /// Marks the inputs that a chord in another map of the player has.
    pub(crate) fn expect_chords(&mut self, kinds: impl Iterator<Item = BevyInputKind>) {
        for state in self.clashables.values_mut() {
            state.chord_elsewhere = false;
        }
        for kind in kinds {
            if let Some(state) = self.clashables.get_mut(&kind) {
                state.chord_elsewhere = true;
            }
        }
    }

    /// Hides these inputs from shorter bindings, as a chord of this map would. It is held in
    /// another map of the player. A strategy that waits still does, since a longer chord may follow.
    pub(crate) fn yield_to_chord(&mut self, chord: &[BevyInputKind], strategy: ClashStrategy) {
        let waits = matches!(
            strategy,
            ClashStrategy::BufferClashing(_) | ClashStrategy::BufferAll(_)
        );
        for kind in chord {
            let Some(state) = self.clashables.get_mut(kind) else {
                continue;
            };
            state.frame = self.frame;
            match &mut state.kind {
                InputStateKind::Active { chord_len, .. }
                | InputStateKind::Buffered { chord_len, .. } => {
                    *chord_len = (*chord_len).max(chord.len());
                }
                InputStateKind::Clashing(len) if *len >= chord.len() => {}
                kind if waits => *kind = InputStateKind::buffered(chord.len(), self.now),
                kind => *kind = InputStateKind::active(chord.len()),
            }
        }
    }

    /// Whether a longer chord than `len` uses one of these inputs in this frame.
    pub(crate) fn outranked(
        &self,
        mut kinds: impl Iterator<Item = BevyInputKind>,
        len: usize,
    ) -> bool {
        kinds.any(|kind| {
            self.clashables.get(&kind).is_some_and(|state| {
                state.frame == self.frame
                    && matches!(
                        state.kind,
                        InputStateKind::Active { chord_len, .. }
                        | InputStateKind::Buffered { chord_len, .. }
                        | InputStateKind::Clashing(chord_len) if chord_len > len
                    )
            })
        })
    }

    pub(crate) fn raw(&self, kind: BevyInputKind) -> InputValue {
        self.clashables
            .get(&kind)
            .map_or(InputValue::default(), |state| state.value)
    }

    pub(crate) fn axis_blocked(&self, kind: BevyInputKind) -> bool {
        self.clashables
            .get(&kind)
            .is_some_and(|state| state.consumed || state.captured_axis)
    }

    pub(crate) fn binding_held(&self, binding: &InputBinding) -> bool {
        let button_held = |button: &ButtonBindingKind| {
            self.clashables
                .get(&button.kind())
                .is_some_and(|state| state.test_button(button, false))
        };
        let axis_held = |axis: &crate::axis::AxisBinding| {
            axis.button_predicates().any(button_held)
                || axis.axis_kinds().any(|kind| match kind {
                    BevyInputKind::Axis(crate::BevyAxisKind::MouseAxis(_)) => false,
                    kind => self.raw(kind).get_value().abs() > 0.3,
                })
        };
        match binding {
            InputBinding::Action(action) => action
                .bindings()
                .iter()
                .flat_map(|binding| binding.buttons())
                .chain(action.mode_switch.iter().flat_map(|chord| chord.bindings()))
                .any(button_held),
            InputBinding::Value(value) => value.bindings().iter().any(axis_held),
            InputBinding::DualValue(value) => value
                .x_bindings()
                .iter()
                .chain(value.y_bindings())
                .any(axis_held),
        }
    }

    pub(crate) fn chord_held(&self, chord: &crate::button::ButtonChord) -> bool {
        !chord.is_empty()
            && chord
                .bindings()
                .iter()
                .all(|button| self.button_pressed(button))
    }

    pub(crate) fn button_pressed(&self, button: &crate::button::ButtonBindingKind) -> bool {
        self.clashables
            .get(&button.kind())
            .is_some_and(|state| state.button_available(button) && state.test_button(button, false))
    }

    pub(crate) fn button_edge(&self, button: &crate::button::ButtonBindingKind) -> bool {
        self.clashables.get(&button.kind()).is_some_and(|state| {
            state.button_available(button)
                && state.test_button(button, false)
                && !state.test_button(button, true)
        })
    }

    /// Updates values for each known input from the selected devices.
    pub(crate) fn update(
        &mut self,
        block_held: bool,
        mut read: impl FnMut(BevyInputKind) -> (InputValue, Taken, u8),
    ) {
        self.newly_pressed.clear();
        for (kind, state) in &mut self.clashables {
            let (raw, taken, priority) = read(kind.clone());
            // A shorter, higher-priority chord can take over a held input.
            // Drop the old length without restarting a running buffer.
            if priority > state.priority {
                match &mut state.kind {
                    InputStateKind::Active {
                        chord_len,
                        last_chord_len,
                    }
                    | InputStateKind::Buffered {
                        chord_len,
                        last_chord_len,
                        ..
                    } => {
                        *chord_len = 0;
                        *last_chord_len = 0;
                    }
                    InputStateKind::Clashing(len) => *len = 0,
                    InputStateKind::Inactive => {}
                }
            }
            state.priority = priority;
            let consumed = taken != Taken::No;
            let block = block_held || taken == Taken::UntilReleased;
            state.captured_axis = raw.get_value().abs() > 0.3 && (state.captured_axis || block);
            if !raw.is_button() && raw.is_pressed() && !consumed && (block_held || state.consumed) {
                state.kind = InputStateKind::active(1);
            }
            state.consumed = consumed;
            state.previous = state.value;
            state.previous_stick_positive = state.stick_positive;
            state.previous_stick_negative = state.stick_negative;
            state.value = if consumed { InputValue::default() } else { raw };
            let value = raw.get_value();
            state.stick_positive = value >= 0.5 || (state.stick_positive && value > 0.3);
            state.stick_negative = value <= -0.5 || (state.stick_negative && value < -0.3);
            for gate in &mut state.gates {
                let pressed = match gate.button.stick_direction() {
                    Some(crate::button::StickDirection::Positive) => state.stick_positive,
                    Some(crate::button::StickDirection::Negative) => state.stick_negative,
                    None => gate.button.apply(raw),
                };
                gate.blocked = pressed && (gate.blocked || block);
            }
            if state.value.is_pressed()
                && !state.previous.is_pressed()
                && (state.gates.is_empty() || state.gates.iter().any(|gate| !gate.blocked))
            {
                self.newly_pressed
                    .push((kind.clone(), state.value.is_button()));
            }
        }
    }
}

impl InputState {
    fn button_available(&self, button: &ButtonBindingKind) -> bool {
        !self.consumed
            && !self
                .gates
                .iter()
                .any(|gate| gate.blocked && gate.button == *button)
    }

    fn test_button(&self, button: &crate::button::ButtonBindingKind, previous: bool) -> bool {
        use crate::button::StickDirection;
        match (button.stick_direction(), previous) {
            (Some(StickDirection::Positive), false) => self.stick_positive,
            (Some(StickDirection::Negative), false) => self.stick_negative,
            (Some(StickDirection::Positive), true) => self.previous_stick_positive,
            (Some(StickDirection::Negative), true) => self.previous_stick_negative,
            (None, false) => button.apply(self.value),
            (None, true) => button.apply(self.previous),
        }
    }
}
