//! Action-level input for tests, agents, and replay.

use std::time::Duration;

use bevy::{
    math::Vec2,
    prelude::{Entity, Message},
};

use crate::{
    InputBinding, InputBindings, TriggerValue, button::ActionableState, plugins::InputKey,
};

/// Whether an action map also reads its physical and virtual devices.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MockMode {
    /// Combines injected and device buttons. Injected axis values replace device values.
    #[default]
    Merge,
    /// Use semantic injections in place of device input.
    Exclusive,
}

/// Ways to inject a semantic action into a map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Injection {
    /// Supply this action value until it is replaced or released.
    Set(TriggerValue),
    /// Remove an injection and let the map use its configured inputs again.
    Release,
    /// Supply one pressed sample for a button action.
    Tap,
    /// Supply pressed button samples for a duration on the input clock.
    Hold(Duration),
    /// Supply this many pressed button samples on input updates.
    HoldFrames(u32),
}

/// Sends an injection to the specified entity's action map in `PreUpdate`.
#[derive(Message)]
pub struct InjectAction<K> {
    pub entity: Entity,
    pub action: K,
    pub value: Injection,
}

#[derive(Debug)]
pub(crate) struct PendingInjection {
    pub command: Injection,
    pub started: Option<Duration>,
}

impl PendingInjection {
    pub(crate) fn sample(&mut self, now: Duration) -> Option<TriggerValue> {
        let first = self.started.is_none();
        let started = *self.started.get_or_insert(now);
        match &mut self.command {
            Injection::Release => None,
            Injection::Set(value) => Some(*value),
            Injection::Tap => {
                self.command = Injection::Release;
                Some(TriggerValue::Pressed(true))
            }
            Injection::Hold(duration) => (first || now.saturating_sub(started) < *duration)
                .then_some(TriggerValue::Pressed(true)),
            Injection::HoldFrames(frames) if *frames > 0 => {
                *frames -= 1;
                Some(TriggerValue::Pressed(true))
            }
            Injection::HoldFrames(_) => None,
        }
    }
}

/// The state and current value of one mapped action.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActionSnapshot {
    pub state: ActionableState,
    pub value: TriggerValue,
    pub held_duration: Option<Duration>,
}

impl<K: InputKey + Send + Sync + 'static> InputBindings<K> {
    /// Injects the same semantic values used by output messages. Returns false
    /// if the action is unbound or the value has the wrong shape.
    pub fn inject(&mut self, action: &K, command: Injection) -> bool {
        let Some(binding) = self.get_binding(action) else {
            return false;
        };
        let compatible = match command {
            Injection::Release => {
                self.injected.shift_remove(action);
                return true;
            }
            Injection::Set(value) => binding.accepts(value),
            _ => matches!(binding, InputBinding::Action(_)),
        };
        if compatible {
            self.injected.insert(
                action.clone(),
                PendingInjection {
                    command,
                    started: None,
                },
            );
        }
        compatible
    }

    pub fn press(&mut self, action: &K) -> bool {
        self.inject(action, Injection::Set(TriggerValue::Pressed(true)))
    }

    pub fn release(&mut self, action: &K) -> bool {
        self.inject(action, Injection::Release)
    }

    pub fn tap(&mut self, action: &K) -> bool {
        self.inject(action, Injection::Tap)
    }

    pub fn hold(&mut self, action: &K, duration: Duration) -> bool {
        self.inject(action, Injection::Hold(duration))
    }

    pub fn hold_frames(&mut self, action: &K, frames: u32) -> bool {
        self.inject(action, Injection::HoldFrames(frames))
    }

    pub fn set_value(&mut self, action: &K, value: f32) -> bool {
        self.inject(action, Injection::Set(TriggerValue::Value(value)))
    }

    pub fn set_dual_value(&mut self, action: &K, value: Vec2) -> bool {
        self.inject(action, Injection::Set(TriggerValue::DualValue(value)))
    }

    pub fn clear_injected(&mut self) {
        self.injected.clear();
    }

    pub fn set_mock_mode(&mut self, mode: MockMode) {
        if self.mock_mode != mode {
            self.mock_mode = mode;
            self.reset();
        }
    }

    pub fn with_mock_mode(mut self, mode: MockMode) -> Self {
        self.set_mock_mode(mode);
        self
    }

    /// Returns action keys, resolved values, and states in binding registration order.
    ///
    /// A pressed action has a held duration. Use this in tests, debug overlays,
    /// or to expose input observations to an agent.
    pub fn snapshot(&self) -> Vec<(K, ActionSnapshot)> {
        self.iter()
            .map(|(action, binding)| {
                let state = binding.state();
                (
                    action.clone(),
                    ActionSnapshot {
                        state: *state.kind(),
                        value: binding.trigger_value(),
                        held_duration: state.pressed().then(|| state.last_transition()),
                    },
                )
            })
            .collect()
    }
}

impl InputBinding {
    pub(crate) fn accepts(&self, value: TriggerValue) -> bool {
        matches!(
            (self, value),
            (Self::Action(_), TriggerValue::Pressed(_))
                | (Self::Value(_), TriggerValue::Value(_))
                | (Self::DualValue(_), TriggerValue::DualValue(_))
        )
    }

    pub(crate) fn neutral(&self) -> TriggerValue {
        match self {
            Self::Action(_) => TriggerValue::Pressed(false),
            Self::Value(_) => TriggerValue::Value(0.0),
            Self::DualValue(_) => TriggerValue::DualValue(Vec2::ZERO),
        }
    }

    /// Returns the action's natural output type and current value.
    pub fn trigger_value(&self) -> TriggerValue {
        match self {
            Self::Action(binding) => TriggerValue::Pressed(binding.pressed()),
            Self::Value(binding) => TriggerValue::Value(binding.value()),
            Self::DualValue(binding) => TriggerValue::DualValue(binding.value()),
        }
    }
}
