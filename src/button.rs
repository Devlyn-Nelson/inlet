//! Digital controls, analog thresholds, chords, and timed action events.
//!
//! Bind a physical key, gamepad button, or mouse button directly, or use
//! [`BevyAxisButton`] to turn an analog control into a digital press. Group
//! inputs with [`ButtonChord`] for simultaneous presses or with
//! [`ButtonCombo`] for a sequence of fresh presses.
use std::time::Duration;

use bevy::{
    input::{
        keyboard::{Key, KeyCode},
        mouse::MouseButton,
    },
    prelude::{GamepadButton, Reflect},
};

use crate::{
    BevyAxisKind, BevyButtonKind, BevyInputKind, InputValue, axis::ValueState, value_to_press,
};

/// Creates a digital binding from an analog input.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Reflect)]
pub struct BevyAxisButton {
    axis: BevyAxisKind,
    press: AxisPress,
}

/// How an analog axis is translated into a digital input.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[allow(unpredictable_function_pointer_comparisons)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(opaque)]
pub enum AxisPress {
    #[default]
    Nonzero,
    Positive,
    Negative,
    /// Press when the axis is greater than or equal to the threshold.
    Threshold(f32),
    /// Press when the axis is less than or equal to the threshold.
    AtMost(f32),
    Stick(StickDirection),
    #[cfg_attr(feature = "serde", serde(skip))]
    Custom(fn(f32) -> bool),
}

/// Direction of a stick axis used as a digital navigation button.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum StickDirection {
    Positive,
    Negative,
}

impl BevyAxisButton {
    /// Returns the analog source used by this button.
    pub fn axis(&self) -> BevyAxisKind {
        self.axis
    }

    /// Returns the threshold or direction used to recognize a press.
    pub fn press_rule(&self) -> AxisPress {
        self.press
    }

    pub fn new(axis: impl Into<BevyAxisKind>, press: AxisPress) -> Self {
        Self {
            axis: axis.into(),
            press,
        }
    }

    pub fn new_standard(axis: BevyAxisKind) -> Self {
        Self::new(axis, AxisPress::Nonzero)
    }

    pub fn new_custom(axis: BevyAxisKind, is_pressed_fn: fn(f32) -> bool) -> Self {
        Self::new(axis, AxisPress::Custom(is_pressed_fn))
    }

    pub fn new_negative_only(axis: BevyAxisKind) -> Self {
        Self::new(axis, AxisPress::Negative)
    }

    pub fn new_positive_only(axis: BevyAxisKind) -> Self {
        Self::new(axis, AxisPress::Positive)
    }

    /// A navigation button that presses at 0.5 and releases at 0.3.
    pub fn stick_as_dpad(axis: impl Into<BevyAxisKind>, direction: StickDirection) -> Self {
        Self::new(axis, AxisPress::Stick(direction))
    }

    pub(crate) fn apply(&self, value: InputValue) -> bool {
        let value = value.get_value();
        match self.press {
            AxisPress::Nonzero => value_to_press(value),
            AxisPress::Positive => value > 0.0,
            AxisPress::Negative => value < 0.0,
            AxisPress::Threshold(threshold) => value >= threshold,
            AxisPress::AtMost(threshold) => value <= threshold,
            AxisPress::Stick(StickDirection::Positive) => value >= 0.5,
            AxisPress::Stick(StickDirection::Negative) => value <= -0.5,
            AxisPress::Custom(predicate) => predicate(value),
        }
    }
}

impl From<GamepadButton> for BevyAxisButton {
    fn from(value: GamepadButton) -> Self {
        Self::new(value, AxisPress::Nonzero)
    }
}

impl From<BevyAxisKind> for BevyAxisButton {
    fn from(value: BevyAxisKind) -> Self {
        Self::new_standard(value)
    }
}

/// The type of button like binding. This is a replacement for [`BevyInputKind`] that
/// allows for more control over how axis values should be translated to button like values.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Reflect)]
pub enum ButtonBindingKind {
    Standard(BevyButtonKind),
    Axis(BevyAxisButton),
}

impl ButtonBindingKind {
    pub fn kind(&self) -> BevyInputKind {
        match self {
            ButtonBindingKind::Standard(bevy_button_kind) => {
                BevyInputKind::Button(bevy_button_kind.clone())
            }
            ButtonBindingKind::Axis(bevy_axis_button) => BevyInputKind::Axis(bevy_axis_button.axis),
        }
    }
    pub(crate) fn stick_direction(&self) -> Option<StickDirection> {
        match self {
            Self::Axis(BevyAxisButton {
                press: AxisPress::Stick(direction),
                ..
            }) => Some(*direction),
            _ => None,
        }
    }

    pub(crate) fn apply(&self, value: InputValue) -> bool {
        match self {
            ButtonBindingKind::Standard(_) => value.is_pressed(),
            ButtonBindingKind::Axis(bevy_axis_button) => bevy_axis_button.apply(value),
        }
    }
}

impl From<Key> for ButtonBindingKind {
    fn from(value: Key) -> Self {
        Self::Standard(value.into())
    }
}

impl From<KeyCode> for ButtonBindingKind {
    fn from(value: KeyCode) -> Self {
        Self::Standard(value.into())
    }
}

impl From<MouseButton> for ButtonBindingKind {
    fn from(value: MouseButton) -> Self {
        Self::Standard(value.into())
    }
}

impl From<GamepadButton> for ButtonBindingKind {
    fn from(value: GamepadButton) -> Self {
        Self::Standard(value.into())
    }
}

impl From<BevyButtonKind> for ButtonBindingKind {
    fn from(value: BevyButtonKind) -> Self {
        Self::Standard(value)
    }
}

impl From<BevyAxisKind> for ButtonBindingKind {
    fn from(value: BevyAxisKind) -> Self {
        Self::Axis(value.into())
    }
}

impl From<BevyInputKind> for ButtonBindingKind {
    fn from(value: BevyInputKind) -> Self {
        match value {
            BevyInputKind::Axis(bevy_axis_kind) => bevy_axis_kind.into(),
            BevyInputKind::Button(bevy_button_kind) => bevy_button_kind.into(),
        }
    }
}

impl From<BevyAxisButton> for ButtonBindingKind {
    fn from(value: BevyAxisButton) -> Self {
        Self::Axis(value)
    }
}

/// Buttons held together, optionally pressed in a specified order.
///
/// Higher priorities consume shared inputs from lower priorities across a player's
/// active maps. Equal priorities use the usual clash and context rules.
///
/// ```
/// use bevy::prelude::GamepadButton;
/// use inlet::button::ButtonChord;
///
/// let aim = ButtonChord::ordered(vec![
///     GamepadButton::LeftTrigger.into(),
///     GamepadButton::LeftTrigger2.into(),
/// ]).with_priority(3);
/// ```
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(from = "SavedChord", into = "SavedChord"))]
#[derive(Debug, Clone, PartialEq, Reflect)]
#[reflect(opaque)]
pub struct ButtonChord {
    priority: u8,
    ordered: bool,
    actions: Vec<ButtonBindingKind>,
    kinds: Vec<BevyInputKind>,
}

impl ButtonChord {
    pub fn bindings(&self) -> &[ButtonBindingKind] {
        &self.actions
    }
    pub fn len(&self) -> usize {
        self.actions.len()
    }
    pub fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }
    /// Returns all possible [`BevyInputKind`] that are associated with this input.
    pub fn input_kinds(&self) -> Vec<BevyInputKind> {
        self.kinds.clone()
    }
    /// Creates an unordered chord at priority 1.
    pub fn new(bindings: Vec<ButtonBindingKind>) -> Self {
        let kinds = bindings.iter().map(ButtonBindingKind::kind).collect();
        Self {
            priority: 1,
            ordered: false,
            actions: bindings,
            kinds,
        }
    }
    /// Requires each button to be pressed while its predecessors are held.
    /// A button pressed too early must be released and pressed again.
    pub fn ordered(bindings: Vec<ButtonBindingKind>) -> Self {
        Self::new(bindings).with_ordered(true)
    }

    /// Sets whether the binding order matters.
    pub fn with_ordered(mut self, ordered: bool) -> Self {
        self.ordered = ordered;
        self
    }

    pub fn is_ordered(&self) -> bool {
        self.ordered
    }

    /// Sets the priority, clamping zero to the default of 1.
    pub fn with_priority(mut self, priority: u8) -> Self {
        self.priority = priority.max(1);
        self
    }

    pub fn priority(&self) -> u8 {
        self.priority
    }

    pub(crate) fn kinds(&self) -> &[BevyInputKind] {
        &self.kinds
    }
}

#[cfg(feature = "serde")]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
enum SavedChord {
    Buttons(Vec<ButtonBindingKind>),
    Configured {
        buttons: Vec<ButtonBindingKind>,
        priority: u8,
        ordered: bool,
    },
}

#[cfg(feature = "serde")]
impl From<SavedChord> for ButtonChord {
    fn from(saved: SavedChord) -> Self {
        match saved {
            SavedChord::Buttons(buttons) => Self::new(buttons),
            SavedChord::Configured {
                buttons,
                priority,
                ordered,
            } => Self::new(buttons)
                .with_priority(priority)
                .with_ordered(ordered),
        }
    }
}

#[cfg(feature = "serde")]
impl From<ButtonChord> for SavedChord {
    fn from(chord: ButtonChord) -> Self {
        if chord.priority == 1 && !chord.ordered {
            Self::Buttons(chord.actions)
        } else {
            Self::Configured {
                buttons: chord.actions,
                priority: chord.priority,
                ordered: chord.ordered,
            }
        }
    }
}

impl From<Vec<ButtonBindingKind>> for ButtonChord {
    fn from(value: Vec<ButtonBindingKind>) -> Self {
        Self::new(value)
    }
}

impl From<ButtonChord> for Vec<ButtonBindingKind> {
    fn from(value: ButtonChord) -> Self {
        value.actions
    }
}

/// A set of buttons that must all be pressed one after another to become active.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Reflect)]
pub struct ButtonCombo {
    actions: Vec<ButtonBindingKind>,
    #[cfg_attr(feature = "serde", serde(skip))]
    #[reflect(ignore)]
    current_index: usize,
    #[cfg_attr(feature = "serde", serde(skip))]
    #[reflect(ignore)]
    last_hit: Duration,
    #[cfg_attr(feature = "serde", serde(skip))]
    #[reflect(ignore)]
    pub(crate) pending_edge: bool,
}

impl ButtonCombo {
    pub fn bindings(&self) -> &[ButtonBindingKind] {
        &self.actions
    }
    /// Returns all possible [`BevyInputKind`] that are associated with this input.
    pub fn input_kinds(&self) -> Vec<BevyInputKind> {
        self.actions.iter().map(|a| a.kind()).collect()
    }
    /// Creates a new button combo bindings.
    pub fn new(bindings: Vec<ButtonBindingKind>) -> Self {
        #[cfg(feature = "inlet_log")]
        if bindings.len() <= 1 {
            bevy::log::warn!("inlet detected a button combo that is less than 2 buttons long.")
        }
        ButtonCombo {
            actions: bindings,
            current_index: 0,
            last_hit: Duration::ZERO,
            pending_edge: false,
        }
    }
    /// Grabs the expected button binding that would need to happen in order for the combo to be progressed.
    ///
    /// # Warning
    ///
    /// If the timer between expected presses ran out, it will return the first binding.
    pub fn expected_binding(&self, tolerance: &Duration, now: Duration) -> &ButtonBindingKind {
        let i = if self.current_index != 0 && &now.saturating_sub(self.last_hit) > tolerance {
            0
        } else {
            self.current_index
        };
        &self.actions[i]
    }
    /// Grabs the binding after [`Self::expected_binding`] or `None` if the [`Self::expected_binding`] is the last
    /// binding to expect.
    pub fn next_binding(&self) -> Option<&ButtonBindingKind> {
        let i = self.current_index + 1;
        if i == self.actions.len() {
            None
        } else {
            Some(&self.actions[i])
        }
    }
    /// Grabs the binding before [`Self::expected_binding`] or `None` if the [`Self::expected_binding`] is the first
    /// binding to expect.
    pub fn previous_binding(&self) -> Option<&ButtonBindingKind> {
        if self.current_index == 0 {
            None
        } else {
            Some(&self.actions[self.current_index - 1])
        }
    }
    /// Grabs the expected button binding that would need to happen in order for the combo to be progressed.
    ///
    /// # Warning
    ///
    /// This will update the state of the combo if the timer between expected presses has run out.
    ///
    /// If the duration between the last time `self.hit()` and the call of this function is greater than `self.tolerance`
    /// the combo will reset to the beginning of the combo.
    pub fn expected_binding_mut(
        &mut self,
        tolerance: &Duration,
        now: Duration,
    ) -> &mut ButtonBindingKind {
        if self.current_index != 0 && &now.saturating_sub(self.last_hit) > tolerance {
            self.interrupt();
        }
        &mut self.actions[self.current_index]
    }
    /// Grabs the binding after [`Self::expected_binding`] or `None` if the [`Self::expected_binding`] is the last
    /// binding to expect.
    pub fn next_binding_mut(&mut self) -> Option<&mut ButtonBindingKind> {
        let i = self.current_index + 1;
        if i == self.actions.len() {
            None
        } else {
            Some(&mut self.actions[i])
        }
    }
    /// Grabs the binding before [`Self::expected_binding`] or `None` if the [`Self::expected_binding`] is the first
    /// binding to expect.
    pub fn previous_binding_mut(&mut self) -> Option<&mut ButtonBindingKind> {
        if self.current_index == 0 {
            None
        } else {
            Some(&mut self.actions[self.current_index - 1])
        }
    }
    /// Tells the combo that the next expected button was pressed "on time". Returns `true` if the combo was
    /// completed, which also indicates that the combo will reset to expect the first button press.
    pub fn hit(&mut self, now: Duration) -> bool {
        self.last_hit = now;
        self.pending_edge = false;
        let next = self.current_index + 1;
        let out = next == self.actions.len();
        if out {
            self.current_index = 0;
        } else {
            self.current_index = next;
        };
        out
    }
    /// Tells the combo that the combo was interupted and should start over.
    pub fn interrupt(&mut self) {
        self.current_index = 0;
        self.last_hit = Duration::ZERO;
        self.pending_edge = false;
    }
}

/// An individual binding for a button like.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Reflect)]
pub enum ButtonBinding {
    /// A set of [`ButtonBinding`] that must all be active at once to be active.
    Chord(ButtonChord),
    /// A set of [`ButtonBinding`] that must be pressed one after another to become active.
    Combo(ButtonCombo),
    /// Standard button from bevy inputs
    Single(ButtonBindingKind),
}

impl ButtonBinding {
    pub(crate) fn buttons(&self) -> &[ButtonBindingKind] {
        match self {
            Self::Chord(chord) => chord.bindings(),
            Self::Combo(combo) => combo.bindings(),
            Self::Single(button) => std::slice::from_ref(button),
        }
    }

    /// Returns all possible [`BevyInputKind`] that are associated with this input.
    pub fn input_kinds(&self) -> Vec<BevyInputKind> {
        let mut out = Vec::with_capacity(1);
        match self {
            ButtonBinding::Chord(button_chord) => out.extend(button_chord.input_kinds()),
            ButtonBinding::Combo(button_combo) => out.extend(button_combo.input_kinds()),
            ButtonBinding::Single(input) => out.push(input.kind()),
        }
        out
    }
}

impl From<Key> for ButtonBinding {
    fn from(value: Key) -> Self {
        Self::Single(value.into())
    }
}

impl From<KeyCode> for ButtonBinding {
    fn from(value: KeyCode) -> Self {
        ButtonBinding::Single(value.into())
    }
}

impl From<MouseButton> for ButtonBinding {
    fn from(value: MouseButton) -> Self {
        ButtonBinding::Single(value.into())
    }
}

impl From<GamepadButton> for ButtonBinding {
    fn from(value: GamepadButton) -> Self {
        ButtonBinding::Single(value.into())
    }
}

impl From<ButtonCombo> for ButtonBinding {
    fn from(value: ButtonCombo) -> Self {
        ButtonBinding::Combo(value)
    }
}

impl From<ButtonChord> for ButtonBinding {
    fn from(value: ButtonChord) -> Self {
        ButtonBinding::Chord(value)
    }
}

impl From<BevyButtonKind> for ButtonBinding {
    fn from(value: BevyButtonKind) -> Self {
        Self::Single(value.into())
    }
}

impl From<BevyInputKind> for ButtonBinding {
    fn from(value: BevyInputKind) -> Self {
        Self::Single(value.into())
    }
}

/// A stored [`ActionableState`] and its transition time on the input clock.
#[derive(Debug, Default, Hash, Copy, Clone, PartialEq, Eq)]
pub struct ButtonState {
    pub(crate) kind: ActionableState,
    pub(crate) start: Duration,
    pub(crate) sampled_at: Duration,
}

impl ButtonState {
    /// Returns an equivalent [`ValueState`] of `self`.
    pub fn value_state(&self) -> ValueState {
        let (previous, current) = match self.kind {
            ActionableState::Released => (0., 0.),
            ActionableState::JustPressed => (0., 1.),
            ActionableState::Pressed => (1., 1.),
            ActionableState::JustReleased => (1., 0.),
        };
        ValueState {
            previous,
            current,
            last_transition: self.start,
            sampled_at: self.sampled_at,
        }
    }
    /// Returns the current [`ActionableState`].
    pub fn kind(&self) -> &ActionableState {
        &self.kind
    }
    /// The amount of time passed between now and the last time the internal state
    /// was changed to [`ActionableState::JustPressed`] or [`ActionableState::JustReleased`].
    pub fn last_transition(&self) -> Duration {
        self.sampled_at.saturating_sub(self.start)
    }
    /// Returns `true` if the internal [`ActionableState`] is `JustPressed`.
    pub fn just_pressed(&self) -> bool {
        matches!(self.kind, ActionableState::JustPressed)
    }
    /// Returns `true` if the internal [`ActionableState`] is `JustPressed` or `Pressed`.
    pub fn pressed(&self) -> bool {
        matches!(
            self.kind,
            ActionableState::Pressed | ActionableState::JustPressed
        )
    }
    /// Returns `true` if the internal [`ActionableState`] is `Pressed` and the result of [`Self::last_transition`]
    /// is greater than or equal to `duration`.
    ///
    /// Note that a state of `JustPressed` will always return `false`.
    pub fn held_for(&self, duration: &Duration) -> bool {
        matches!(self.kind, ActionableState::Pressed)
            && self.sampled_at.saturating_sub(self.start) >= *duration
    }
    /// Returns `true` if the internal [`ActionableState`] is `Pressed` and the result of [`Self::last_transition`]
    /// is greater than or equal to `start` and less than `stop`.
    pub fn held_range(&self, start: &Duration, stop: &Duration) -> bool {
        let elapsed = self.sampled_at.saturating_sub(self.start);
        matches!(self.kind, ActionableState::Pressed) && elapsed >= *start && elapsed < *stop
    }
    /// Returns time elapsed for a pressed state or `None`.
    pub fn try_get_held_duration(&self) -> Option<Duration> {
        if matches!(self.kind, ActionableState::Pressed) {
            Some(self.sampled_at.saturating_sub(self.start))
        } else {
            None
        }
    }
    /// Returns `true` if the internal [`ActionableState`] is `JustReleased`.
    pub fn just_released(&self) -> bool {
        matches!(self.kind, ActionableState::JustReleased)
    }
    /// Returns `true` if the internal [`ActionableState`] is `JustReleased` or `Released`.
    pub fn released(&self) -> bool {
        matches!(
            self.kind,
            ActionableState::Released | ActionableState::JustReleased
        )
    }
    /// `pressed` will feed the internal state `true` meaning that the action is being held.
    ///
    /// Returning `true` signifies that the internal state has changed.
    pub fn feed(&mut self, pressed: bool, now: Duration) -> bool {
        self.sampled_at = now;
        match self.kind.tick(pressed) {
            ActionableStateTick::None => false,
            ActionableStateTick::Changed => true,
            ActionableStateTick::Transitioned => {
                self.start = now;
                true
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionableStateTick {
    /// No change
    None,
    /// The state changed state but did not transition.
    Changed,
    /// The state became [`ActionableState::JustPressed`] or [`ActionableState::JustReleased`]
    Transitioned,
}

#[derive(Debug, Hash, Copy, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ActionableState {
    /// Button is not pressed.
    #[default]
    Released,
    /// Button was pressed this frame.
    JustPressed,
    /// Button has been pressed for more than one frame.
    Pressed,
    /// Button was `Pressed` or `JustPressed` before this frame but is no longer pressed.
    JustReleased,
}

impl ActionableState {
    /// Updates `self` to appropriate state using `pressed` to drive the simple state of the input.
    ///
    /// if:
    ///   - `pressed == true && self.is_pressed && !self.is_just_pressed` => No Change.
    ///   - `pressed == true && self.is_just_pressed` => Change to `ActionableState::Pressed`.
    ///   - `pressed == true && self.is_released` => Transition to `ActionableState::JustPressed`.
    ///   - `pressed == false && self.is_released && !self.is_just_release` => No Change.
    ///   - `pressed == false && self.is_just_release` => Change to `ActionableState::Released`.
    ///   - `pressed == false && self.is_pressed` => Transition to `ActionableState::JustReleased`.
    pub fn tick(&mut self, pressed: bool) -> ActionableStateTick {
        if pressed {
            match self {
                ActionableState::Released | ActionableState::JustReleased => {
                    *self = ActionableState::JustPressed;
                    ActionableStateTick::Transitioned
                }
                ActionableState::JustPressed => {
                    *self = ActionableState::Pressed;
                    ActionableStateTick::Changed
                }
                _ => ActionableStateTick::None,
            }
        } else {
            match self {
                ActionableState::Pressed | ActionableState::JustPressed => {
                    *self = ActionableState::JustReleased;
                    ActionableStateTick::Transitioned
                }
                ActionableState::Released => ActionableStateTick::None,
                ActionableState::JustReleased => {
                    *self = ActionableState::Released;
                    ActionableStateTick::Changed
                }
            }
        }
    }
    /// Returns `true` if self is [`Self::JustReleased`] or [`Self::Released`].
    pub fn is_released(&self) -> bool {
        matches!(self, Self::JustReleased | Self::Released)
    }
    /// Returns `true` if self is [`Self::JustPressed`] or [`Self::Pressed`].
    pub fn is_pressed(&self) -> bool {
        matches!(self, Self::JustPressed | Self::Pressed)
    }
    /// Returns `true` if self is [`Self::JustPressed`].
    pub fn is_just_pressed(&self) -> bool {
        matches!(self, Self::JustPressed)
    }
    /// Returns `true` if self is [`Self::JustReleased`].
    pub fn is_just_released(&self) -> bool {
        matches!(self, Self::JustReleased)
    }
}

/// An Action or Button with an [`ActionableState`], one or many [`ButtonBinding`], and a [`ButtonEventBinding`].
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Reflect)]
pub struct ActionBinding {
    pub(crate) bindings: Vec<ButtonBinding>,
    pub(crate) event: ButtonEventBinding,
    #[cfg_attr(feature = "serde", serde(skip))]
    #[reflect(ignore)]
    pub(crate) state: ButtonState,
    #[cfg_attr(feature = "serde", serde(skip))]
    #[reflect(ignore)]
    pub(crate) mocked: bool,
    pub(crate) mode_switch: Option<ButtonChord>,
    auto_hold: Option<Duration>,
    #[cfg_attr(feature = "serde", serde(skip))]
    #[reflect(ignore)]
    next_repeat: Option<Duration>,
}

impl ActionBinding {
    pub(crate) fn same_binding(&self, other: &Self) -> bool {
        let same_event = match (&self.event, &other.event) {
            (
                ButtonEventBinding::WhenPressedFor(a, _),
                ButtonEventBinding::WhenPressedFor(b, _),
            ) => a == b,
            (a, b) => a == b,
        };
        same_event
            && self.mocked == other.mocked
            && self.mode_switch == other.mode_switch
            && self.auto_hold == other.auto_hold
            && self.bindings.len() == other.bindings.len()
            && self
                .bindings
                .iter()
                .zip(&other.bindings)
                .all(|(a, b)| match (a, b) {
                    (ButtonBinding::Combo(a), ButtonBinding::Combo(b)) => {
                        a.bindings() == b.bindings()
                    }
                    (a, b) => a == b,
                })
    }

    /// Returns all possible [`BevyInputKind`] that are associated with this input.
    pub fn input_kinds(&self) -> Vec<BevyInputKind> {
        let mut out = Vec::default();
        for b in &self.bindings {
            out.extend(b.input_kinds());
        }
        if let Some(chord) = &self.mode_switch {
            out.extend_from_slice(chord.kinds());
        }
        out
    }
    pub fn bindings(&self) -> &[ButtonBinding] {
        &self.bindings
    }
    pub fn bindings_mut(&mut self) -> &mut [ButtonBinding] {
        &mut self.bindings
    }
    /// Returns `true` if the internal [`ActionableState`] is `JustPressed`.
    #[inline]
    pub fn just_pressed(&self) -> bool {
        self.state.just_pressed()
    }
    /// Returns `true` if the internal [`ActionableState`] is `JustPressed` or `Pressed`.
    #[inline]
    pub fn pressed(&self) -> bool {
        self.state.pressed()
    }
    /// Returns `true` if the internal [`ActionableState`] is `Pressed` and the result of [`Self::last_transition`]
    /// is greater than or equal to `duration`.
    ///
    /// Note that a state of `JustPressed` will always return `false`.
    #[inline]
    pub fn held_for(&self, duration: &Duration) -> bool {
        self.state.held_for(duration)
    }
    /// Returns `true` if the internal [`ActionableState`] is `Pressed` and the result of [`Self::last_transition`]
    /// is greater than or equal to `start` and less than `stop`.
    #[inline]
    pub fn held_range(&self, start: &Duration, stop: &Duration) -> bool {
        self.state.held_range(start, stop)
    }
    /// Returns time elapsed for a pressed state or `None`.
    #[inline]
    pub fn try_get_held_duration(&self) -> Option<Duration> {
        self.state.try_get_held_duration()
    }
    /// Returns `true` if the internal [`ActionableState`] is `JustReleased`.
    #[inline]
    pub fn just_released(&self) -> bool {
        self.state.just_released()
    }
    /// Returns `true` if the internal [`ActionableState`] is `JustReleased` or `Released`.
    #[inline]
    pub fn released(&self) -> bool {
        self.state.released()
    }
    pub fn new(bindings: Vec<ButtonBinding>, event: ButtonEventBinding) -> Self {
        Self {
            bindings,
            event,
            state: ButtonState::default(),
            mocked: false,
            mode_switch: None,
            auto_hold: None,
            next_repeat: None,
        }
    }
    /// An action reflecting a control-mode chord. At the default priority it
    /// observes the chord without claiming inputs for ordinary clashes.
    pub fn mode_switch(chord: ButtonChord, event: ButtonEventBinding) -> Self {
        let mut binding = Self::new(Vec::new(), event);
        binding.mode_switch = Some(chord);
        binding
    }

    pub fn new_no_event(bindings: Vec<ButtonBinding>) -> Self {
        Self::new(bindings, ButtonEventBinding::None)
    }

    /// Returns a reference to the current state of the binding.
    pub fn state(&self) -> &ButtonState {
        &self.state
    }

    /// Returns the elapsed duration since the last press or release edge.
    pub fn last_transition(&self) -> Duration {
        self.state.last_transition()
    }

    /// Updates the binding and returns the duration associated with an emitted event.
    pub fn feed(&mut self, pressed: bool, now: Duration) -> Option<Duration> {
        self.feed_input(pressed, now, false)
    }

    pub(crate) fn preview_pressed(
        &self,
        pressed: bool,
        now: Duration,
        force_release: bool,
    ) -> bool {
        pressed
            || (!force_release
                && self.auto_hold.is_some_and(|hold| {
                    self.state.pressed() && now.saturating_sub(self.state.start) < hold
                }))
    }

    pub(crate) fn feed_input(
        &mut self,
        pressed: bool,
        now: Duration,
        force_release: bool,
    ) -> Option<Duration> {
        let elapsed = now.saturating_sub(self.state.start);
        let pressed = self.preview_pressed(pressed, now, force_release);
        self.state.feed(pressed, now);
        let triggered = if let ButtonEventBinding::RepeatAfter { delay, rate } = self.event {
            if self.state.just_pressed() {
                self.next_repeat = now.checked_add(delay);
                true
            } else if self.state.released() {
                self.next_repeat = None;
                false
            } else if self.next_repeat.is_some_and(|deadline| now >= deadline) {
                self.next_repeat = now.checked_add(rate);
                true
            } else {
                false
            }
        } else {
            self.event.try_get_event(&self.state)
        };
        triggered.then(|| {
            if self.state.just_released() {
                elapsed
            } else {
                self.state.last_transition()
            }
        })
    }

    pub(crate) fn reset(&mut self) {
        self.state = ButtonState::default();
        self.next_repeat = None;
        for binding in &mut self.bindings {
            if let ButtonBinding::Combo(combo) = binding {
                combo.interrupt();
            }
        }
        self.event.try_get_event(&self.state);
    }
    pub fn mock(&mut self, pressed: bool) {
        self.mocked = pressed;
    }
    pub fn mock_clear(&mut self) {
        self.mocked = false;
    }
    /// Extends a short press to at least this duration on the input clock.
    ///
    /// A longer physical hold continues until released. This is useful when a
    /// gameplay action needs a minimum active window for quick taps.
    pub fn with_auto_hold(mut self, hold_for: Duration) -> Self {
        self.auto_hold = Some(hold_for);
        self
    }
}

impl From<(ButtonBinding, ButtonEventBinding)> for ActionBinding {
    fn from(value: (ButtonBinding, ButtonEventBinding)) -> Self {
        ActionBinding::new(vec![value.0], value.1)
    }
}

impl From<ButtonBinding> for ActionBinding {
    fn from(value: ButtonBinding) -> Self {
        ActionBinding::new_no_event(vec![value])
    }
}

impl From<Key> for ActionBinding {
    fn from(value: Key) -> Self {
        Self::new_no_event(vec![value.into()])
    }
}

impl From<KeyCode> for ActionBinding {
    fn from(value: KeyCode) -> Self {
        ActionBinding::new_no_event(vec![ButtonBinding::Single(value.into())])
    }
}

impl From<MouseButton> for ActionBinding {
    fn from(value: MouseButton) -> Self {
        ActionBinding::new_no_event(vec![ButtonBinding::Single(value.into())])
    }
}

impl From<GamepadButton> for ActionBinding {
    fn from(value: GamepadButton) -> Self {
        ActionBinding::new_no_event(vec![ButtonBinding::Single(value.into())])
    }
}

impl From<Vec<ButtonBinding>> for ActionBinding {
    fn from(value: Vec<ButtonBinding>) -> Self {
        ActionBinding::new_no_event(value)
    }
}

impl From<(Vec<ButtonBinding>, ButtonEventBinding)> for ActionBinding {
    fn from(value: (Vec<ButtonBinding>, ButtonEventBinding)) -> Self {
        ActionBinding::new(value.0, value.1)
    }
}

impl From<ButtonChord> for ActionBinding {
    fn from(value: ButtonChord) -> Self {
        ActionBinding::new_no_event(vec![ButtonBinding::Chord(value)])
    }
}

impl From<ButtonCombo> for ActionBinding {
    fn from(value: ButtonCombo) -> Self {
        ActionBinding::new_no_event(vec![ButtonBinding::Combo(value)])
    }
}

/// Determines when an [`ActionBinding`] emits an [`crate::InletEvent`] message.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum ButtonEventBinding {
    /// When the state transitions to `JustPressed`.
    WhenPressed,
    /// Each update while the button is down, including the initial press.
    WhilePressed,
    /// Once per hold when the duration is reached. Use [`Self::when_pressed_for`] to construct it.
    WhenPressedFor(Duration, #[cfg_attr(feature = "serde", serde(skip))] bool),
    /// Every update after the hold duration has been reached.
    WhilePressedFor(Duration),
    /// Every update with a hold duration in `start..end`.
    PressedRange { start: Duration, end: Duration },
    /// Emits the current hold duration each update after the initial press.
    CapturePressDuration,
    /// On the release edge, with the completed hold duration in the message.
    WhenReleased,
    /// Every released update, including the release edge.
    WhileReleased,
    /// Emits on press, then at most once per update after the delay and at the given interval.
    RepeatAfter { delay: Duration, rate: Duration },
    /// Resolve the action for polling without emitting messages.
    None,
}

impl ButtonEventBinding {
    pub fn try_get_event(&mut self, state: &ButtonState) -> bool {
        match self {
            ButtonEventBinding::WhenPressed => state.just_pressed(),
            ButtonEventBinding::WhilePressed => state.pressed(),
            ButtonEventBinding::WhenPressedFor(duration, activated) => {
                if state.released() {
                    *activated = false;
                }
                let trigger = !*activated && state.held_for(duration);
                *activated |= trigger;
                trigger
            }
            ButtonEventBinding::WhilePressedFor(duration) => state.held_for(duration),
            ButtonEventBinding::PressedRange { start, end } => state.held_range(start, end),
            ButtonEventBinding::CapturePressDuration => {
                matches!(state.kind, ActionableState::Pressed)
            }
            ButtonEventBinding::WhenReleased => state.just_released(),
            ButtonEventBinding::WhileReleased => state.released(),
            ButtonEventBinding::RepeatAfter { .. } => state.just_pressed(),
            ButtonEventBinding::None => false,
        }
    }
    pub fn none() -> Self {
        Self::None
    }
    pub fn when_pressed() -> Self {
        Self::WhenPressed
    }
    pub fn while_pressed() -> Self {
        Self::WhilePressed
    }
    pub fn when_released() -> Self {
        Self::WhenReleased
    }
    pub fn while_released() -> Self {
        Self::WhileReleased
    }
    pub fn when_pressed_for(duration: Duration) -> Self {
        Self::WhenPressedFor(duration, false)
    }
    pub fn while_pressed_for(duration: Duration) -> Self {
        Self::WhilePressedFor(duration)
    }
    pub fn pressed_range(start: Duration, end: Duration) -> Self {
        Self::PressedRange { start, end }
    }
    pub fn capture_press_duration() -> Self {
        Self::CapturePressDuration
    }
}
