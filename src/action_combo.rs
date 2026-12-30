//! Combos defined in terms of mapped actions.

use std::{fmt, hash::Hash, time::Duration};

use bevy::platform::collections::HashSet;
use indexmap::IndexMap;

use crate::{
    ComboInterruptSettings, ComboProgressionSettings, ComboSettings, InputBinding, InputBindings,
    TriggerValue, plugins::InputKey,
};

/// A sequence of action presses in one [`InputBindings`] map. It can use
/// actions driven by physical devices, virtual devices, injection or replay.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug)]
pub struct ActionCombo<K> {
    steps: Vec<K>,
    settings: Option<ComboSettings>,
    #[cfg_attr(feature = "serde", serde(skip))]
    next: usize,
    #[cfg_attr(feature = "serde", serde(skip))]
    last_hit: Duration,
}

impl<K> ActionCombo<K> {
    pub fn new(steps: impl IntoIterator<Item = K>) -> Self {
        Self {
            steps: steps.into_iter().collect(),
            settings: None,
            next: 0,
            last_hit: Duration::ZERO,
        }
    }

    pub fn steps(&self) -> &[K] {
        &self.steps
    }

    /// Overrides the map's combo settings for this sequence.
    pub fn with_settings(mut self, settings: ComboSettings) -> Self {
        self.settings = Some(settings);
        self
    }

    fn reset(&mut self) {
        self.next = 0;
        self.last_hit = Duration::ZERO;
    }
}

/// A registration error for an action combo.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActionComboError {
    Empty,
    UnboundStep,
    OutputMustBeButton,
    Cycle,
}

impl fmt::Display for ActionComboError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "an action combo needs at least one step",
            Self::UnboundStep => "every combo step must be mapped",
            Self::OutputMustBeButton => "the combo output must be mapped as a button action",
            Self::Cycle => "the combo would create a dependency cycle",
        })
    }
}

impl std::error::Error for ActionComboError {}

#[derive(Debug)]
pub(crate) struct ActionCombos<K> {
    pub(crate) combos: IndexMap<K, Vec<ActionCombo<K>>>,
    indices: Vec<usize>,
}

impl<K> Default for ActionCombos<K> {
    fn default() -> Self {
        Self {
            combos: IndexMap::new(),
            indices: Vec::new(),
        }
    }
}

impl<K: InputKey + Send + Sync + 'static> InputBindings<K> {
    /// Adds one way to trigger a mapped button action. A completed sequence
    /// produces a one-update press, subject to the action's own auto-hold.
    ///
    /// Each step must be a new press. Steps may use another combo's result as
    /// long as their dependencies are acyclic.
    pub fn register_action_combo(
        &mut self,
        output: K,
        mut combo: ActionCombo<K>,
    ) -> Result<(), ActionComboError> {
        if combo.steps.is_empty() {
            return Err(ActionComboError::Empty);
        }
        if !matches!(self.get_binding(&output), Some(InputBinding::Action(_))) {
            return Err(ActionComboError::OutputMustBeButton);
        }
        if combo
            .steps
            .iter()
            .any(|step| self.get_binding(step).is_none())
        {
            return Err(ActionComboError::UnboundStep);
        }
        {
            let mut seen = HashSet::<&K>::new();
            let mut search: Vec<_> = combo.steps.iter().collect();
            while let Some(step) = search.pop() {
                if step == &output {
                    return Err(ActionComboError::Cycle);
                }
                if seen.insert(step)
                    && let Some(dependencies) = self.action_combos.combos.get(step)
                {
                    search.extend(dependencies.iter().flat_map(|sequence| sequence.steps()));
                }
            }
        }
        combo.reset();
        self.action_combos
            .combos
            .entry(output)
            .or_default()
            .push(combo);
        self.changed = true;
        Ok(())
    }

    pub fn remove_action_combos(&mut self, output: &K) -> Vec<ActionCombo<K>> {
        let removed = self
            .action_combos
            .combos
            .shift_remove(output)
            .unwrap_or_default();
        self.changed |= !removed.is_empty();
        removed
    }

    pub fn action_combos(&self, output: &K) -> &[ActionCombo<K>] {
        self.action_combos
            .combos
            .get(output)
            .map_or(&[], Vec::as_slice)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ActionSample {
    pub value: TriggerValue,
    pub pressed: bool,
    pub was_pressed: bool,
    pub direct_press_edge: bool,
}

impl<K: Hash + Eq> ActionCombos<K> {
    pub(crate) fn reset(&mut self) {
        for combo in self.combos.values_mut().flatten() {
            combo.reset();
        }
    }

    pub(crate) fn retain_bound(&mut self, bindings: &IndexMap<K, InputBinding>) {
        self.combos.retain(|output, combos| {
            combos.retain(|combo| combo.steps.iter().all(|step| bindings.contains_key(step)));
            matches!(bindings.get(output), Some(InputBinding::Action(_))) && !combos.is_empty()
        });
    }

    pub(crate) fn rebuild(&mut self, bindings: &IndexMap<K, InputBinding>) {
        self.indices.clear();
        if self.combos.is_empty() {
            return;
        }
        // The registration API rejects cycles. Iterate with an explicit stack
        // so a long chain of derived actions does not grow the call stack.
        let mut done = HashSet::<&K>::new();
        let mut search = Vec::new();
        for output in self.combos.keys() {
            search.push((output, false));
            while let Some((key, visited)) = search.pop() {
                if visited {
                    if done.insert(key)
                        && let Some(index) = bindings.get_index_of(key)
                    {
                        self.indices.push(index);
                    }
                } else if !done.contains(key)
                    && let Some(combos) = self.combos.get(key)
                {
                    search.push((key, true));
                    search.extend(
                        combos
                            .iter()
                            .flat_map(|combo| &combo.steps)
                            .map(|step| (step, false)),
                    );
                }
            }
        }
    }

    pub(crate) fn resolve(
        &mut self,
        bindings: &IndexMap<K, InputBinding>,
        samples: &mut [ActionSample],
        defaults: ComboSettings,
        now: Duration,
    ) {
        for &index in &self.indices {
            let (output, _) = bindings
                .get_index(index)
                .expect("combo indices are rebuilt when bindings change");
            let Some(combos) = self.combos.get_mut(output) else {
                continue;
            };
            let mut hit = false;
            for combo in combos {
                hit |= combo.update(output, bindings, samples, defaults, now);
            }
            if hit {
                samples[index].value = TriggerValue::Pressed(true);
                samples[index].pressed = true;
            }
        }
    }
}

impl<K: Eq + Hash> ActionCombo<K> {
    fn update(
        &mut self,
        output: &K,
        bindings: &IndexMap<K, InputBinding>,
        samples: &[ActionSample],
        defaults: ComboSettings,
        now: Duration,
    ) -> bool {
        let settings = self.settings.unwrap_or(defaults);
        let interrupts = match settings.interrupt_settings() {
            ComboInterruptSettings::NoBreak => false,
            setting => bindings.keys().zip(samples).any(|(action, sample)| {
                sample.direct_press_edge
                    && (sample.value.is_button()
                        || *setting == ComboInterruptSettings::AnythingBreaks)
                    && action != output
                    && !self.steps.contains(action)
            }),
        };
        if interrupts {
            self.reset();
            return false;
        }
        if self.next != 0 && now.saturating_sub(self.last_hit) > *settings.tolerance() {
            self.reset();
        }
        let expected = &self.steps[self.next];
        let sample = |action: &K| {
            bindings
                .get_index_of(action)
                .and_then(|index| samples.get(index))
        };
        if !sample(expected).is_some_and(|step| step.pressed && !step.was_pressed) {
            return false;
        }
        let adjacent = match settings.progression_settings() {
            ComboProgressionSettings::None => None,
            ComboProgressionSettings::PreviousMustBeReleased => self.next.checked_sub(1),
            ComboProgressionSettings::NextMustBeReleased => Some(self.next + 1),
        };
        if adjacent
            .and_then(|index| self.steps.get(index))
            .is_some_and(|action| {
                action != expected && sample(action).is_some_and(|step| step.pressed)
            })
        {
            return false;
        }
        self.last_hit = now;
        self.next += 1;
        if self.next == self.steps.len() {
            self.reset();
            true
        } else {
            false
        }
    }
}
