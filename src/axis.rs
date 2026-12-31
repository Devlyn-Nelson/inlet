//! Scalar and two-dimensional action bindings.
//!
//! An [`AxisBinding`] samples one input or a positive/negative pair. A
//! [`ValueBinding`] combines scalar inputs, and a [`DualValueBinding`]
//! combines X and Y inputs for movement or aiming. Modifier stacks shape
//! each sample before aggregation and can also shape the aggregate result.
use std::time::Duration;

use bevy::{
    input::{
        gamepad::{GamepadAxis, GamepadButton},
        keyboard::KeyCode,
    },
    math::Vec2,
    prelude::Reflect,
};

use crate::{
    BevyInputKind,
    button::{ActionableState, ButtonBindingKind, ButtonChord, ButtonState},
};

/// Transforms a sampled or aggregated axis value.
///
/// Modifiers run in insertion order. Built-in modifiers can be serialized
/// with the `serde` feature. Function-pointer variants require application code.
#[allow(unpredictable_function_pointer_comparisons)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Reflect)]
#[reflect(opaque)]
pub enum AxisModifier {
    Invert,
    PositiveOnly,
    NegativeOnly,
    Sensitivity(f32),
    DeadZone(f32),
    Window(f32, f32),
    Add(f32),
    #[cfg_attr(feature = "serde", serde(skip))]
    Simple(fn(f32) -> f32),
    /// the f32 stored will get passed into the second param of your function.
    #[cfg_attr(feature = "serde", serde(skip))]
    Configurable(fn(f32, f32) -> f32, f32),
    /// the f32's stored will get passed into the second and third param of your function.
    #[cfg_attr(feature = "serde", serde(skip))]
    DoubleConfigurable(fn(f32, f32, f32) -> f32, f32, f32),
}

impl AxisModifier {
    pub fn apply(&self, val: f32) -> f32 {
        match self {
            Self::Invert => axis_mod_invert(val),
            Self::PositiveOnly => axis_mod_positive_only(val),
            Self::NegativeOnly => axis_mod_negative_only(val),
            Self::Sensitivity(config) => axis_mod_sensitivity(val, *config),
            Self::DeadZone(config) => axis_mod_dead_zone(val, *config),
            Self::Window(min, max) => axis_mod_window(val, *min, *max),
            Self::Add(config) => axis_mod_add(val, *config),
            AxisModifier::Simple(f) => f(val),
            AxisModifier::Configurable(f, config) => f(val, *config),
            AxisModifier::DoubleConfigurable(f, config, two) => f(val, *config, *two),
        }
    }
    /// A modifier that inverts the sign of the input.
    pub const INVERT: Self = Self::Invert;
    /// A modifier that returns the input if it is positive but 0 when negative.
    pub const POSITIVE_ONLY: Self = Self::PositiveOnly;
    /// A modifier that returns the input if it is negative but 0 when positive.
    pub const NEGATIVE_ONLY: Self = Self::NegativeOnly;
    /// Returns a Modifier that multiplies the input by `config`.
    pub fn sensitivity(config: f32) -> Self {
        Self::Sensitivity(config)
    }
    /// Returns a Modifier that returns 0. if the absolute value of the input is less than `config`.
    pub fn dead_zone(config: f32) -> Self {
        Self::DeadZone(config)
    }
    /// Returns a Modifier that returns 0. if the value is not `one <= input <= two`.
    pub fn window(one: f32, two: f32) -> Self {
        Self::Window(one, two)
    }
    /// Returns a Modifier that adds `config` to the input.
    pub fn add(config: f32) -> Self {
        Self::Add(config)
    }
}

pub fn axis_mod_invert(val: f32) -> f32 {
    -val
}

pub fn axis_mod_positive_only(value: f32) -> f32 {
    if value < 0. { 0. } else { value }
}

pub fn axis_mod_negative_only(value: f32) -> f32 {
    if value > 0. { 0. } else { value }
}

pub fn axis_mod_sensitivity(value: f32, config: f32) -> f32 {
    value * config
}

pub fn axis_mod_dead_zone(value: f32, config: f32) -> f32 {
    if value.abs() < config { 0. } else { value }
}

pub fn axis_mod_window(value: f32, one: f32, two: f32) -> f32 {
    if value >= one && value <= two {
        value
    } else {
        0.
    }
}

pub fn axis_mod_add(value: f32, config: f32) -> f32 {
    value + config
}

impl Eq for AxisModifier {}

fn apply_modifiers(stack: &[AxisModifier], value: f32) -> f32 {
    stack
        .iter()
        .fold(value, |value, modifier| modifier.apply(value))
}

/// Raw per-frame mouse motion or scroll deltas.
///
/// ## Usage
///
/// This is used to determine which axis has changed its value when receiving a
/// mouse axis event.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
pub enum MouseAxis {
    MotionX,
    MotionY,
    ScrollX,
    ScrollY,
}

/// The source for one scalar sample, either a physical input or a button pair.
///
/// A pair computes positive minus negative, with each pressed part worth one.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Reflect)]
pub enum AxisBindingKind {
    Single(BevyInputKind),
    Buttons {
        plus: Option<ButtonBindingKind>,
        minus: Option<ButtonBindingKind>,
    },
}

impl AxisBindingKind {
    /// Returns a binding that uses the right arrow for positive input and left arrow for negative input
    /// into the axis.
    pub fn keyboard_right_left() -> Self {
        AxisBindingKind::Buttons {
            plus: Some(KeyCode::ArrowRight.into()),
            minus: Some(KeyCode::ArrowLeft.into()),
        }
    }
    /// Returns a binding that uses the up arrow for positive input and down arrow for negative input
    /// into the axis.
    pub fn keyboard_up_down() -> Self {
        AxisBindingKind::Buttons {
            plus: Some(KeyCode::ArrowUp.into()),
            minus: Some(KeyCode::ArrowDown.into()),
        }
    }
    /// Returns a binding that uses the D key for positive input and A key for negative input
    /// into the axis.
    pub fn keyboard_da() -> Self {
        AxisBindingKind::Buttons {
            plus: Some(KeyCode::KeyD.into()),
            minus: Some(KeyCode::KeyA.into()),
        }
    }
    /// Returns a binding that uses the W key for positive input and S key for negative input
    /// into the axis.
    pub fn keyboard_ws() -> Self {
        AxisBindingKind::Buttons {
            plus: Some(KeyCode::KeyW.into()),
            minus: Some(KeyCode::KeyS.into()),
        }
    }
    /// Returns a binding to the mouse X motion.
    pub fn mouse_x_motion() -> Self {
        MouseAxis::MotionX.into()
    }
    /// Returns a binding to the mouse Y motion.
    pub fn mouse_y_motion() -> Self {
        MouseAxis::MotionY.into()
    }
    /// Returns a binding to the mouse scroll wheels X axis.
    pub fn mouse_x_scroll() -> Self {
        MouseAxis::ScrollX.into()
    }
    /// Returns a binding to the mouse scroll wheels Y axis.
    pub fn mouse_y_scroll() -> Self {
        MouseAxis::ScrollY.into()
    }
    /// Returns a binding to the right sticks X axis on a gamepad.
    pub fn gamepad_right_stick_x() -> Self {
        GamepadAxis::RightStickX.into()
    }
    /// Returns a binding to the right sticks Y axis on a gamepad.
    pub fn gamepad_right_stick_y() -> Self {
        GamepadAxis::RightStickY.into()
    }
    /// Returns a binding to the left sticks X axis on a gamepad.
    pub fn gamepad_left_stick_x() -> Self {
        GamepadAxis::LeftStickX.into()
    }
    /// Returns a binding to the left sticks Y axis on a gamepad.
    pub fn gamepad_left_stick_y() -> Self {
        GamepadAxis::LeftStickY.into()
    }
    /// Returns a binding that uses DPad right for positive input and DPad left for negative input
    /// into the axis.
    pub fn gamepad_dpad_right_left() -> Self {
        AxisBindingKind::Buttons {
            plus: Some(GamepadButton::DPadRight.into()),
            minus: Some(GamepadButton::DPadLeft.into()),
        }
    }
    /// Returns a binding that uses DPad up for positive input and DPad down for negative input
    /// into the axis.
    pub fn gamepad_dpad_up_down() -> Self {
        AxisBindingKind::Buttons {
            plus: Some(GamepadButton::DPadUp.into()),
            minus: Some(GamepadButton::DPadDown.into()),
        }
    }
    /// Returns a binding that uses the "=/+" key for positive input and "-/_" key for negative input
    /// into the axis.
    pub fn keyboard_plus_minus() -> Self {
        AxisBindingKind::Buttons {
            plus: Some(KeyCode::Equal.into()),
            minus: Some(KeyCode::Minus.into()),
        }
    }
    /// Returns a binding that uses `plus` key for positive input and `minus` for negative input
    /// into the axis.
    pub fn buttons(plus: BevyInputKind, minus: BevyInputKind) -> Self {
        AxisBindingKind::Buttons {
            plus: Some(plus.into()),
            minus: Some(minus.into()),
        }
    }
    /// Returns a binding that uses `plus` key for positive input and `minus` for negative input
    /// into the axis. If `None` is used for an input it will never get the accosted value (positive or negative)
    pub fn buttons_optional(plus: Option<BevyInputKind>, minus: Option<BevyInputKind>) -> Self {
        AxisBindingKind::Buttons {
            plus: plus.map(|asdf| asdf.into()),
            minus: minus.map(|asdf| asdf.into()),
        }
    }
    /// Returns a binding to a [`GamepadAxis`].
    pub fn gamepad_axis(axis: GamepadAxis) -> Self {
        Self::Single(axis.into())
    }
    /// Returns a binding to a [`GamepadButton`].
    pub fn gamepad_button(axis: GamepadButton) -> Self {
        Self::Single(axis.into())
    }
    /// Returns a binding to a [`MouseAxis`].
    pub fn mouse(axis: MouseAxis) -> Self {
        Self::Single(axis.into())
    }
}

impl From<GamepadAxis> for AxisBindingKind {
    fn from(value: GamepadAxis) -> Self {
        Self::gamepad_axis(value)
    }
}

impl From<GamepadButton> for AxisBindingKind {
    fn from(value: GamepadButton) -> Self {
        Self::gamepad_button(value)
    }
}

impl From<MouseAxis> for AxisBindingKind {
    fn from(value: MouseAxis) -> Self {
        Self::mouse(value)
    }
}

impl From<(ButtonBindingKind, ButtonBindingKind)> for AxisBindingKind {
    fn from(value: (ButtonBindingKind, ButtonBindingKind)) -> Self {
        AxisBindingKind::Buttons {
            plus: Some(value.0),
            minus: Some(value.1),
        }
    }
}

impl From<(BevyInputKind, BevyInputKind)> for AxisBindingKind {
    fn from(value: (BevyInputKind, BevyInputKind)) -> Self {
        AxisBindingKind::Buttons {
            plus: Some(value.0.into()),
            minus: Some(value.1.into()),
        }
    }
}

/// Binding to an axis like. Contains a [`AxisBindingKind`] and a modifier stack.
///
/// # Modifier Stack
///
/// A list of functions that output values from the axis will go through sequentially when gathered.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Reflect)]
pub struct AxisBinding {
    kind: AxisBindingKind,
    mod_stack: Vec<AxisModifier>,
    pub(crate) guard: Option<ButtonChord>,
    pub(crate) wait_until_centered: bool,
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) wait_on_activation: bool,
}
impl AxisBinding {
    /// Returns the axis inputs and any buttons required to route them.
    pub fn input_kinds(&self) -> Vec<BevyInputKind> {
        self.axis_kinds()
            .chain(
                self.guard
                    .iter()
                    .flat_map(|guard| guard.kinds().iter().cloned()),
            )
            .collect()
    }

    pub(crate) fn axis_kinds(&self) -> impl Iterator<Item = BevyInputKind> + '_ {
        let kinds = match &self.kind {
            AxisBindingKind::Buttons { plus, minus } => [
                plus.as_ref().map(ButtonBindingKind::kind),
                minus.as_ref().map(ButtonBindingKind::kind),
            ],
            AxisBindingKind::Single(kind) => [Some(kind.clone()), None],
        };
        kinds.into_iter().flatten()
    }

    pub(crate) fn button_predicates(&self) -> impl Iterator<Item = &ButtonBindingKind> {
        let buttons = match &self.kind {
            AxisBindingKind::Buttons { plus, minus } => [plus.as_ref(), minus.as_ref()],
            AxisBindingKind::Single(_) => [None, None],
        };
        buttons
            .into_iter()
            .flatten()
            .chain(self.guard.iter().flat_map(|guard| guard.bindings()))
    }

    /// Routes the axis to this binding while every button in the chord is held.
    ///
    /// With [`AxisBindingKind::Buttons`] this makes a chord of an end of the axis: `X` while LB
    /// is held is LB + X, and hides shorter bindings on both like any other chord.
    /// The guard's priority applies to the whole binding. An ordered guard
    /// requires its own buttons in order before the axis can contribute.
    ///
    /// A guard that contains the button of an end is the whole chord of that end. Use it to
    /// require an order that includes the end: with [`ButtonChord::ordered`] of LB and X
    /// around an end on X, X must be pressed while LB is held.
    pub fn while_held(mut self, chord: ButtonChord) -> Self {
        self.guard = Some(chord);
        self
    }
    /// The buttons of the chord on one end of this axis: those of the guard and `end` itself.
    pub(crate) fn chord<'a>(
        &'a self,
        end: &'a ButtonBindingKind,
    ) -> impl Iterator<Item = &'a ButtonBindingKind> + Clone {
        let guard = self.guard.as_ref().map_or(&[][..], ButtonChord::bindings);
        let end = Some(end).filter(|end| !guard.contains(end));
        guard.iter().chain(end)
    }

    /// How many buttons the guard holds besides an end of this axis.
    pub(crate) fn guard_len(&self) -> usize {
        let guard = self.guard.as_ref().map_or(&[][..], ButtonChord::bindings);
        let is_end = |button: &&ButtonBindingKind| match &self.kind {
            AxisBindingKind::Buttons { plus, minus } => [plus, minus]
                .into_iter()
                .flatten()
                .any(|end| end == *button),
            AxisBindingKind::Single(_) => false,
        };
        guard.iter().filter(|button| !is_end(button)).count()
    }

    /// The buttons that must be held for this axis, as set by [`Self::while_held`].
    pub fn guard(&self) -> Option<&ButtonChord> {
        self.guard.as_ref()
    }

    /// Waits for neutral after the map is enabled or a higher context stops
    /// consuming this axis. Applies a 0.3 neutral threshold to analog inputs.
    pub fn wait_for_neutral_on_activation(mut self) -> Self {
        self.wait_on_activation = true;
        self
    }

    /// After switching away, suppresses the displaced axis until it returns to
    /// neutral. An analog axis is considered neutral within 0.3 of its centre.
    pub fn wait_until_centered(mut self) -> Self {
        self.wait_until_centered = true;
        self
    }

    /// Returns a slice of all modifiers in this binding.
    pub fn mods(&self) -> &[AxisModifier] {
        &self.mod_stack
    }
    /// Builder style function for inserting output modifiers into this binding.
    pub(crate) fn apply(&self, value: f32) -> f32 {
        apply_modifiers(&self.mod_stack, value)
    }

    pub fn with_modifier(mut self, m: AxisModifier) -> Self {
        self.mod_stack.push(m);
        self
    }
    /// Returns the inner [`AxisBindingKind`].
    pub fn kind(&self) -> &AxisBindingKind {
        &self.kind
    }
    /// Returns a binding that uses the right arrow for positive input and left arrow for negative input
    /// into the axis.
    pub fn keyboard_right_left() -> Self {
        AxisBindingKind::keyboard_right_left().into()
    }
    /// Returns a binding that uses the up arrow for positive input and down arrow for negative input
    /// into the axis.
    pub fn keyboard_up_down() -> Self {
        AxisBindingKind::keyboard_up_down().into()
    }
    /// Returns a binding that uses the D key for positive input and A key for negative input
    /// into the axis.
    pub fn keyboard_da() -> Self {
        AxisBindingKind::keyboard_da().into()
    }
    /// Returns a binding that uses the W key for positive input and S key for negative input
    /// into the axis.
    pub fn keyboard_ws() -> Self {
        AxisBindingKind::keyboard_ws().into()
    }
    /// Returns a binding to the mouse X motion.
    pub fn mouse_x_motion() -> Self {
        MouseAxis::MotionX.into()
    }
    /// Returns a binding to the mouse Y motion.
    pub fn mouse_y_motion() -> Self {
        MouseAxis::MotionY.into()
    }
    /// Returns a binding to the mouse scroll wheels X axis.
    pub fn mouse_x_scroll() -> Self {
        MouseAxis::ScrollX.into()
    }
    /// Returns a binding to the mouse scroll wheels Y axis.
    pub fn mouse_y_scroll() -> Self {
        MouseAxis::ScrollY.into()
    }
    /// Returns a binding to the right sticks X axis on a gamepad.
    pub fn gamepad_right_stick_x() -> Self {
        GamepadAxis::RightStickX.into()
    }
    /// Returns a binding to the right sticks Y axis on a gamepad.
    pub fn gamepad_right_stick_y() -> Self {
        GamepadAxis::RightStickY.into()
    }
    /// Returns a binding to the left sticks X axis on a gamepad.
    pub fn gamepad_left_stick_x() -> Self {
        GamepadAxis::LeftStickX.into()
    }
    /// Returns a binding to the left sticks Y axis on a gamepad.
    pub fn gamepad_left_stick_y() -> Self {
        GamepadAxis::LeftStickY.into()
    }
    /// Returns a binding that uses DPad right for positive input and DPad left for negative input
    /// into the axis.
    pub fn gamepad_dpad_right_left() -> Self {
        AxisBindingKind::gamepad_dpad_right_left().into()
    }
    /// Returns a binding that uses DPad up for positive input and DPad down for negative input
    /// into the axis.
    pub fn gamepad_dpad_up_down() -> Self {
        AxisBindingKind::gamepad_dpad_up_down().into()
    }
    /// Returns a binding that uses the "=/+" key for positive input and "-/_" key for negative input
    /// into the axis.
    pub fn keyboard_plus_minus() -> Self {
        AxisBindingKind::keyboard_plus_minus().into()
    }
    /// Returns a binding that uses `plus` key for positive input and `minus` for negative input
    /// into the axis.
    pub fn buttons(plus: BevyInputKind, minus: BevyInputKind) -> Self {
        AxisBindingKind::buttons(plus, minus).into()
    }
    /// Returns a binding that uses `plus` key for positive input and `minus` for negative input
    /// into the axis. If `None` is used for an input it will never get the accosted value (positive or negative)
    pub fn buttons_optional(plus: Option<BevyInputKind>, minus: Option<BevyInputKind>) -> Self {
        AxisBindingKind::Buttons {
            plus: plus.map(|asdf| asdf.into()),
            minus: minus.map(|asdf| asdf.into()),
        }
        .into()
    }
    /// Returns a binding to a [`GamepadAxis`].
    pub fn gamepad_axis(axis: GamepadAxis) -> Self {
        let kind: AxisBindingKind = axis.into();
        kind.into()
    }
    /// Returns a binding to a [`GamepadButton`].
    pub fn gamepad_button(axis: GamepadButton) -> Self {
        let kind: AxisBindingKind = axis.into();
        kind.into()
    }
    /// Returns a binding to a [`MouseAxis`].
    pub fn mouse(axis: MouseAxis) -> Self {
        let kind: AxisBindingKind = axis.into();
        kind.into()
    }
    /// Binds a raw touch coordinate or delta.
    pub fn touch(axis: crate::TouchAxis) -> Self {
        AxisBindingKind::Single(axis.into()).into()
    }

    pub fn gamepad_left_trigger() -> Self {
        Self::gamepad_axis(GamepadAxis::LeftZ)
    }

    pub fn gamepad_right_trigger() -> Self {
        Self::gamepad_axis(GamepadAxis::RightZ)
    }

    pub fn gamepad_left_stick() -> DualValueBinding {
        (Self::gamepad_left_stick_x(), Self::gamepad_left_stick_y()).into()
    }

    pub fn gamepad_right_stick() -> DualValueBinding {
        (Self::gamepad_right_stick_x(), Self::gamepad_right_stick_y()).into()
    }

    /// Builder style function that inserts a invert modifier to the modifier stack.
    pub fn invert(self) -> Self {
        self.with_modifier(AxisModifier::INVERT)
    }
}

impl From<GamepadAxis> for AxisBinding {
    fn from(value: GamepadAxis) -> Self {
        Self::gamepad_axis(value)
    }
}

impl From<GamepadButton> for AxisBinding {
    fn from(value: GamepadButton) -> Self {
        Self::gamepad_button(value)
    }
}

impl From<MouseAxis> for AxisBinding {
    fn from(value: MouseAxis) -> Self {
        Self::mouse(value)
    }
}

impl From<AxisBindingKind> for AxisBinding {
    fn from(value: AxisBindingKind) -> Self {
        Self {
            kind: value,
            mod_stack: vec![],
            guard: None,
            wait_until_centered: false,
            wait_on_activation: false,
        }
    }
}

impl From<(BevyInputKind, BevyInputKind)> for AxisBinding {
    fn from(value: (BevyInputKind, BevyInputKind)) -> Self {
        AxisBindingKind::Buttons {
            plus: Some(value.0.into()),
            minus: Some(value.1.into()),
        }
        .into()
    }
}

/// How multiple nonzero samples for one axis are combined.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum AxisAggregation {
    /// Averages the nonzero samples.
    #[default]
    Average,
    /// Selects the strongest sample. Ties preserve binding order.
    MaxAbs,
    /// Sums the samples and clamps the result to `-1.0..=1.0`.
    SumClamped,
}

/// Common event conditions for scalar and dual-axis bindings.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[allow(unpredictable_function_pointer_comparisons)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(opaque)]
pub enum AxisEvent<T: Clone + Send + Sync + 'static> {
    /// Resolve and store the axis value for polling.
    #[default]
    None,
    /// When the resolved value first becomes nonzero.
    WhenNonZero,
    /// When the resolved value returns to zero.
    WhenZero,
    /// Whenever the resolved value changes.
    WhenChanged,
    /// Every update with a nonzero resolved value.
    WhileNonZero,
    /// Evaluate an application predicate on the resolved value each update.
    #[cfg_attr(feature = "serde", serde(skip))]
    Custom(fn(T) -> bool),
}

impl<T: Copy + Default + PartialEq + Send + Sync + 'static> AxisEvent<T> {
    fn fires(self, previous: T, current: T) -> bool {
        let zero = T::default();
        match self {
            Self::None => false,
            Self::WhenNonZero => previous == zero && current != zero,
            Self::WhenZero => previous != zero && current == zero,
            Self::WhenChanged => previous != current,
            Self::WhileNonZero => current != zero,
            Self::Custom(predicate) => predicate(current),
        }
    }
}

/// The state of a [`ValueBinding`]. Mostly used to easily convert axis-like states to a button like state.
#[derive(Clone, Debug, Default)]
pub struct ValueState {
    pub(crate) previous: f32,
    /// The last value feed into this binding.
    pub(crate) current: f32,
    /// Last instant that the value transitioned from zero to a non-zero value or a non-zero value to zero.
    pub(crate) last_transition: Duration,
    pub(crate) sampled_at: Duration,
}

impl ValueState {
    /// Outputs an equivalent [`ButtonState`] for `self`.
    #[inline]
    pub fn action_state(&self) -> ButtonState {
        ButtonState {
            kind: match (crate::value_to_press(self.previous), self.pressed()) {
                (false, true) => ActionableState::JustPressed,
                (true, true) => ActionableState::Pressed,
                (true, false) => ActionableState::JustReleased,
                (false, false) => ActionableState::Released,
            },
            start: self.last_transition,
            sampled_at: self.sampled_at,
        }
    }
    /// Most recent value passed into [`Self::feed`].
    #[inline]
    pub fn current(&self) -> f32 {
        self.current
    }
    /// Second most recent value passed into [`Self::feed`].
    #[inline]
    pub fn previous(&self) -> f32 {
        self.previous
    }
    /// The amount of time passed between now and the last time the internal state transitioned from:
    /// - 0 to a non-zero value.
    /// - A non-zero value to 0.
    #[inline]
    pub fn elapsed_last_transition(&self) -> Duration {
        self.sampled_at.saturating_sub(self.last_transition)
    }
    /// Returns the [`Duration`] timestamp of the last time the internal state transitioned from:
    /// - 0 to a non-zero value.
    /// - A non-zero value to 0.
    pub fn last_transition(&self) -> Duration {
        self.last_transition
    }
    /// Returns true on the update when the value becomes nonzero.
    #[inline]
    pub fn just_pressed(&self) -> bool {
        !crate::value_to_press(self.previous) && self.pressed()
    }
    /// Returns true while the value is nonzero.
    #[inline]
    pub fn pressed(&self) -> bool {
        crate::value_to_press(self.current)
    }
    /// Returns `true` if the internal state has been a non-zero value for `duration`, otherwise `false`.
    pub fn held_for(&self, duration: &Duration) -> bool {
        self.pressed() && self.sampled_at.saturating_sub(self.last_transition) >= *duration
    }
    /// Returns `true` if the internal state has been a non-zero value for at least `start` but less than `stop`.
    pub fn held_range(&self, start: &Duration, stop: &Duration) -> bool {
        let elapsed = self.sampled_at.saturating_sub(self.last_transition);
        self.pressed() && elapsed >= *start && elapsed < *stop
    }
    /// Returns time elapsed for the internal state being a non-zero value state or `None`.
    pub fn try_get_held_duration(&self) -> Option<Duration> {
        if self.pressed() {
            Some(self.sampled_at.saturating_sub(self.last_transition))
        } else {
            None
        }
    }
    /// Returns true on the update when the value returns to zero.
    pub fn just_released(&self) -> bool {
        crate::value_to_press(self.previous) && self.released()
    }
    /// Returns `true` if [`Self::current`] would return zero.
    pub fn released(&self) -> bool {
        !self.pressed()
    }
    /// `value` will feed the internal current state and update necessary values.
    pub fn feed(&mut self, value: f32, now: Duration) {
        self.sampled_at = now;
        if self.pressed() != crate::value_to_press(value) {
            self.last_transition = now;
        }
        self.previous = self.current;
        self.current = value;
    }
}

/// Collection of [`AxisBinding`] and a state to use for all of them.
///
/// # Modifier Stack
///
/// A collections of [`AxisModifier`] which are functions that change the output of a axis-like value.
///
/// Each [`AxisBinding`] has its own modifier stack, but this type also has its own that is applied to all inputs after
/// their own stack is completed.
///
/// # Event
///
/// This stores a function that gets called when the internal state is feed a value. The functions that is a `f32`
/// value from the axis and returns an [`Option<T>`]. If returned option is `Some` the value will be sent as
/// a [`Message`](bevy::prelude::Message).
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Reflect)]
pub struct ValueBinding {
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) aggregation: AxisAggregation,
    pub(crate) bindings: Vec<AxisBinding>,
    pub(crate) mod_stack: Vec<AxisModifier>,
    pub(crate) event_trigger: AxisEvent<f32>,
    #[cfg_attr(feature = "serde", serde(skip))]
    #[reflect(ignore)]
    pub(crate) state: ValueState,
    #[cfg_attr(feature = "serde", serde(skip))]
    #[reflect(ignore)]
    pub(crate) mock: Option<f32>,
}

impl ValueBinding {
    pub(crate) fn same_binding(&self, other: &Self) -> bool {
        self.aggregation == other.aggregation
            && self.bindings == other.bindings
            && self.mod_stack == other.mod_stack
            && self.event_trigger == other.event_trigger
            && self.mock == other.mock
    }

    pub fn with_aggregation(mut self, aggregation: AxisAggregation) -> Self {
        self.aggregation = aggregation;
        self
    }

    /// Returns all possible [`BevyInputKind`] that are associated with this input.
    pub fn input_kinds(&self) -> Vec<BevyInputKind> {
        let mut out = Vec::default();
        for b in &self.bindings {
            out.extend(b.input_kinds());
        }
        out
    }
    /// Returns a reference to internal [`ValueState`].
    pub fn state(&self) -> &ValueState {
        &self.state
    }
    /// Returns the [`Duration`] timestamp of the last time the internal state transitioned from:
    /// - 0 to a non-zero value.
    /// - A non-zero value to 0.
    pub fn last_transition(&self) -> Duration {
        self.state.last_transition
    }
    /// Most recent axis value feed into internal state.
    pub fn value(&self) -> f32 {
        self.state.current
    }
    pub fn bindings(&self) -> &[AxisBinding] {
        &self.bindings
    }
    pub fn bindings_mut(&mut self) -> &mut [AxisBinding] {
        &mut self.bindings
    }
    /// Feeds the internal state a new value.
    ///
    /// This is what the `inlet` system calls to update the state of a binding. You shouldn't need to call this.
    pub fn feed(&mut self, value: f32, now: Duration) -> Option<Duration> {
        self.feed_resolved(self.modify(value), now)
    }

    pub(crate) fn modify(&self, value: f32) -> f32 {
        apply_modifiers(&self.mod_stack, value)
    }

    pub(crate) fn feed_resolved(&mut self, value: f32, now: Duration) -> Option<Duration> {
        self.state.feed(value, now);
        if self
            .event_trigger
            .fires(self.state.previous(), self.value())
        {
            Some(self.state.elapsed_last_transition())
        } else {
            None
        }
    }
    pub fn from_parts(
        bindings: Vec<AxisBinding>,
        mod_stack: Vec<AxisModifier>,
        event_trigger: fn(f32) -> bool,
    ) -> Self {
        Self {
            bindings,
            mod_stack,
            aggregation: AxisAggregation::default(),
            event_trigger: AxisEvent::Custom(event_trigger),
            state: ValueState::default(),
            mock: None,
        }
    }
    pub fn from_bindings(bindings: Vec<AxisBinding>) -> Self {
        Self {
            bindings,
            mod_stack: vec![],
            aggregation: AxisAggregation::default(),
            event_trigger: AxisEvent::None,
            state: ValueState::default(),
            mock: None,
        }
    }
    pub fn from_binding(binding: AxisBinding) -> Self {
        Self {
            bindings: vec![binding],
            mod_stack: vec![],
            aggregation: AxisAggregation::default(),
            event_trigger: AxisEvent::None,
            state: ValueState::default(),
            mock: None,
        }
    }
    pub fn with_condition(mut self, condition: AxisEvent<f32>) -> Self {
        self.event_trigger = condition;
        self
    }

    pub fn with_event(mut self, event_trigger: fn(f32) -> bool) -> Self {
        self.event_trigger = AxisEvent::Custom(event_trigger);
        self
    }
    pub fn with_modifier(mut self, modifier: AxisModifier) -> Self {
        self.mod_stack.push(modifier);
        self
    }
    pub fn mock(&mut self, value: f32) {
        self.mock = Some(value);
    }
    pub fn mock_clear(&mut self) {
        self.mock = None;
    }
}

impl From<GamepadAxis> for ValueBinding {
    fn from(value: GamepadAxis) -> Self {
        Self::from_binding(value.into())
    }
}

impl From<GamepadButton> for ValueBinding {
    fn from(value: GamepadButton) -> Self {
        Self::from_binding(value.into())
    }
}

impl From<MouseAxis> for ValueBinding {
    fn from(value: MouseAxis) -> Self {
        Self::from_binding(value.into())
    }
}

impl From<AxisBinding> for ValueBinding {
    fn from(value: AxisBinding) -> Self {
        Self::from_binding(value)
    }
}

impl From<Vec<AxisBinding>> for ValueBinding {
    fn from(value: Vec<AxisBinding>) -> Self {
        Self::from_bindings(value)
    }
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Reflect)]
pub struct DualValueBinding {
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) aggregation: AxisAggregation,
    #[cfg_attr(feature = "serde", serde(default))]
    radial_dead_zone: Option<f32>,
    #[cfg_attr(feature = "serde", serde(skip))]
    #[reflect(ignore)]
    pub(crate) state: ValueState,
    pub(crate) x_bindings: Vec<AxisBinding>,
    pub(crate) x_mod_stack: Vec<AxisModifier>,
    pub(crate) y_bindings: Vec<AxisBinding>,
    pub(crate) y_mod_stack: Vec<AxisModifier>,
    pub(crate) event_trigger: AxisEvent<Vec2>,
    #[cfg_attr(feature = "serde", serde(skip))]
    #[reflect(ignore)]
    pub(crate) x_state: ValueState,
    #[cfg_attr(feature = "serde", serde(skip))]
    #[reflect(ignore)]
    pub(crate) y_state: ValueState,
    #[cfg_attr(feature = "serde", serde(skip))]
    #[reflect(ignore)]
    pub(crate) x_mock: Option<f32>,
    #[cfg_attr(feature = "serde", serde(skip))]
    #[reflect(ignore)]
    pub(crate) y_mock: Option<f32>,
}
impl DualValueBinding {
    pub(crate) fn same_binding(&self, other: &Self) -> bool {
        self.aggregation == other.aggregation
            && self.radial_dead_zone == other.radial_dead_zone
            && self.x_bindings == other.x_bindings
            && self.y_bindings == other.y_bindings
            && self.x_mod_stack == other.x_mod_stack
            && self.y_mod_stack == other.y_mod_stack
            && self.event_trigger == other.event_trigger
            && self.x_mock == other.x_mock
            && self.y_mock == other.y_mock
    }

    pub fn with_aggregation(mut self, aggregation: AxisAggregation) -> Self {
        self.aggregation = aggregation;
        self
    }

    /// Sets the minimum length of the final vector. Smaller vectors return zero.
    pub fn with_radial_dead_zone(mut self, minimum: f32) -> Self {
        self.radial_dead_zone = Some(minimum);
        self
    }

    /// Routes both axes as a pair while the chord is held.
    pub fn while_held(mut self, chord: ButtonChord) -> Self {
        for axis in self.x_bindings.iter_mut().chain(&mut self.y_bindings) {
            axis.guard = Some(chord.clone());
        }
        self
    }

    /// Requires both routed axes to return to neutral before the previous
    /// mapping regains control.
    pub fn wait_until_centered(mut self) -> Self {
        for axis in self.x_bindings.iter_mut().chain(&mut self.y_bindings) {
            axis.wait_until_centered = true;
        }
        self
    }

    /// Returns all possible [`BevyInputKind`] that are associated with this input.
    pub fn input_kinds(&self) -> Vec<BevyInputKind> {
        let mut out = Vec::default();
        for b in &self.x_bindings {
            out.extend(b.input_kinds());
        }
        for b in &self.y_bindings {
            out.extend(b.input_kinds());
        }
        out
    }
    /// Returns the state of the vector's magnitude.
    pub fn state(&self) -> &ValueState {
        &self.state
    }

    /// Returns a reference to internal [`ValueState`] for the X axis.
    pub fn x_state(&self) -> &ValueState {
        &self.x_state
    }
    /// Returns a reference to internal [`ValueState`] for the Y axis.
    pub fn y_state(&self) -> &ValueState {
        &self.y_state
    }
    /// Returns the [`Duration`] timestamp of the last time the internal state transitioned from:
    /// - 0 to a non-zero value.
    /// - A non-zero value to 0.
    ///
    /// Checks both X and Y axis and returns the most recently transitioned.
    pub fn last_transition(&self) -> Duration {
        let x = self.x_state.last_transition;
        let y = self.y_state.last_transition;
        if x < y { y } else { x }
    }
    pub fn x_bindings(&self) -> &[AxisBinding] {
        &self.x_bindings
    }
    pub fn y_bindings(&self) -> &[AxisBinding] {
        &self.y_bindings
    }
    pub fn x_bindings_mut(&mut self) -> &mut [AxisBinding] {
        &mut self.x_bindings
    }
    pub fn y_bindings_mut(&mut self) -> &mut [AxisBinding] {
        &mut self.y_bindings
    }
    /// Feeds the internal states for each axis a new value.
    ///
    /// This is what the `inlet` system calls to update the state of a binding. You shouldn't need to call this.
    pub fn feed(&mut self, value: Vec2, now: Duration) -> Option<Duration> {
        self.feed_resolved(self.modify(value), now)
    }

    pub(crate) fn modify(&self, value: Vec2) -> Vec2 {
        let modified = Vec2::new(
            apply_modifiers(&self.x_mod_stack, value.x),
            apply_modifiers(&self.y_mod_stack, value.y),
        );
        if self
            .radial_dead_zone
            .is_some_and(|minimum| modified.length() < minimum)
        {
            Vec2::ZERO
        } else {
            modified
        }
    }

    pub(crate) fn feed_resolved(&mut self, value: Vec2, now: Duration) -> Option<Duration> {
        self.x_state.feed(value.x, now);
        self.y_state.feed(value.y, now);
        self.state.feed(self.value().length(), now);
        if self.event_trigger.fires(
            Vec2::new(self.x_state.previous(), self.y_state.previous()),
            self.value(),
        ) {
            Some(now.saturating_sub(self.last_transition()))
        } else {
            None
        }
    }
    /// Most recent axis value feed into internal state.
    pub fn value(&self) -> Vec2 {
        Vec2::new(self.x_state.current, self.y_state.current)
    }
    pub fn with_x_modifier(mut self, modifier: AxisModifier) -> Self {
        self.x_mod_stack.push(modifier);
        self
    }
    pub fn with_y_modifier(mut self, modifier: AxisModifier) -> Self {
        self.y_mod_stack.push(modifier);
        self
    }
    pub fn with_condition(mut self, condition: AxisEvent<Vec2>) -> Self {
        self.event_trigger = condition;
        self
    }

    pub fn with_event(mut self, event_trigger: fn(Vec2) -> bool) -> Self {
        self.event_trigger = AxisEvent::Custom(event_trigger);
        self
    }
    pub fn from_binding(x: AxisBinding, y: AxisBinding) -> Self {
        Self {
            x_bindings: vec![x],
            y_bindings: vec![y],
            state: ValueState::default(),
            x_mod_stack: vec![],
            aggregation: AxisAggregation::default(),
            radial_dead_zone: None,
            y_mod_stack: vec![],
            event_trigger: AxisEvent::None,
            x_state: ValueState::default(),
            y_state: ValueState::default(),
            x_mock: None,
            y_mock: None,
        }
    }
    pub fn from_bindings(x: Vec<AxisBinding>, y: Vec<AxisBinding>) -> Self {
        Self {
            x_bindings: x,
            y_bindings: y,
            state: ValueState::default(),
            x_mod_stack: vec![],
            aggregation: AxisAggregation::default(),
            radial_dead_zone: None,
            y_mod_stack: vec![],
            event_trigger: AxisEvent::None,
            x_state: ValueState::default(),
            y_state: ValueState::default(),
            x_mock: None,
            y_mock: None,
        }
    }
    pub fn mock_x(&mut self, value: f32) {
        self.x_mock = Some(value);
    }
    pub fn mock_y(&mut self, value: f32) {
        self.y_mock = Some(value);
    }
    pub fn mock_clear_x(&mut self) {
        self.x_mock = None;
    }
    pub fn mock_clear_y(&mut self) {
        self.y_mock = None;
    }
    pub fn mock_clear(&mut self) {
        self.x_mock = None;
        self.y_mock = None;
    }
}

impl From<(AxisBinding, AxisBinding)> for DualValueBinding {
    fn from((x, y): (AxisBinding, AxisBinding)) -> Self {
        Self::from_binding(x, y)
    }
}

impl From<(Vec<AxisBinding>, Vec<AxisBinding>)> for DualValueBinding {
    fn from((x, y): (Vec<AxisBinding>, Vec<AxisBinding>)) -> Self {
        Self::from_bindings(x, y)
    }
}
