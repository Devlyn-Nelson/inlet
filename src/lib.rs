//! Action bindings for Bevy 0.20. Map keyboard, mouse, gamepad, touch, or
//! virtual devices to buttons, scalar axes, and two-dimensional axes.
//!
//! See the [migration guides](https://github.com/Devlyn-Nelson/inlet/blob/main/MIGRATING.md)
//! for upgrades between public releases.
//!
//! ## Quick start
//!
//! Install one [`InputManagementPlugin`] for each action enum, then attach
//! [`InputBindings`] to each controlled entity. Each action can have multiple
//! inputs, including chords and combos.
//!
//! ```
//! use bevy::{input::InputPlugin, prelude::*};
//! use inlet::{InputBindings, InputManagementPlugin, axis::AxisBinding};
//!
//! #[derive(Clone, Copy, PartialEq, Eq, Hash)]
//! enum Action {
//!     Jump,
//!     Move,
//! }
//!
//! let mut app = App::new();
//! app.add_plugins((MinimalPlugins, InputPlugin, InputManagementPlugin::<Action>::new()));
//! let player = app.world_mut().spawn(InputBindings::new()
//!     .with_action_binding(Action::Jump, KeyCode::Space.into())
//!     .with_dual_value_binding(Action::Move, (
//!         AxisBinding::keyboard_da(),
//!         AxisBinding::keyboard_ws(),
//!     ).into())
//! ).id();
//! app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Space);
//! app.update();
//! let inputs = app.world().get::<InputBindings<Action>>(player).unwrap();
//! assert!(inputs.just_pressed(&Action::Jump));
//! ```
//!
//! Read actions in `Update` or from a `PreUpdate` system ordered after
//! [`InletSystems::All`]. Use `InletSystems::<Action>::map()` to condition one
//! action enum's processing. A skipped or disabled map clears its state and
//! waits for its held buttons to release before accepting them again.
//!
//! Buttons can emit [`InletEvent`] messages on press, release, duration
//! thresholds, or repeat intervals. Axes have optional modifier stacks, event
//! conditions, and aggregation policies. Mouse motion and scroll are raw
//! deltas. A dual-axis action's scalar value is its vector length.
//!
//! ## Clash and combo settings
//!
//! A [`button::ButtonChord`] requires all its buttons at once. [`ClashSettings`]
//! chooses between immediate resolution, buffering shared inputs, buffering
//! all inputs, and allowing overlapping presses. Buffered taps released
//! before the delay elapses are discarded. Chord regression lets shorter
//! chords regain input when longer ones release.
//!
//! A [`button::ButtonCombo`] advances on new presses. [`ComboSettings`] controls
//! the timeout and whether a new press outside the combo interrupts it or
//! adjacent steps must release. [`ActionCombo`] follows mapped actions on
//! the same entity and action enum, including injected input. Apply settings to an entity or use
//! [`DefaultClashSettings`] and [`DefaultComboSettings`] for defaults.
//!
//! ## Menus and controls
//!
//! Assign maps to an [`InputContext`] with `with_context`. Multiple action
//! enums can share a context. Push it onto [`ActiveContexts`] to enable its
//! maps, with optional consumption of bound inputs from lower layers for
//! the same player. Removing a context releases its bindings. A button
//! held during a context switch stays blocked until released. Analog axis
//! bindings carry over immediately.
//!
//! Use `AxisBinding::while_held` or `DualValueBinding::while_held` to route
//! axes with a control chord. Use `ActiveContexts::push_while_held` to route
//! between action enums. Menu navigation can use a stick as a D-pad via
//! `BevyAxisButton::stick_as_dpad` with `ButtonEventBinding::RepeatAfter`.
//!
//! [`InputCapture`] picks up a new physical or virtual input for rebinding.
//! Use `get_binding_mut`, `replace_bindings`, and `conflicts` on
//! [`InputBindings`] to edit the map and inspect shared inputs. The optional
//! `serde` feature serializes built-in bindings and scripts. Function-pointer
//! variants require application code and are skipped by serde.
//!
//! Use [`LastInputDevice`] for input prompts.
//! Call `last.for_player(player_index)` for a specific player or `last.get()`
//! for prompts shared by the whole app. Pass `device.kind()` to
//! [`InputBindings::input_kinds_for_device`] to get the current inputs for an
//! action. A gamepad device also identifies its Bevy entity. The player's
//! `InputSource` determines which devices can update their prompts.
//!
//! ## Testing and simulation
//!
//! [`InputSource`] selects devices for an entity. [`AutoAssignGamepad`]
//! opts into player-index-based assignment. Use [`VirtualInput`] to exercise
//! the device pipeline, or inject semantic actions through [`InputBindings`]
//! and [`InjectAction`]. Exclusive mode isolates the map from devices.
//! Headless apps can use these APIs without Bevy's `InputPlugin`.
//!
//! [`InputRecorder`] creates an [`InputScript`] that [`InputPlayback`] can
//! play back with its recorded update durations. An opt-in [`FixedInput`]
//! queues transitions for `FixedUpdate` consumers. Its [`InputCommands`]
//! can be serialized with the `serde` feature for networking or prediction.
//! The `testing` feature provides a small Bevy test harness.
//!
//! ## Examples
//!
//! From a repository checkout, run `cargo demo simple` for the movement and zoom
//! demo. It supports WASD or gamepad movement, Space or the south button to jump,
//! and scroll or triggers to zoom.
//!
//! Run `cargo demo visualizer` to compare chords
//! and combos with A, S, D, and F. F1 through F4 change the clash strategy,
//! chord regression, combo interruption, and combo progression settings.
//!
//! Run `cargo demo zombies` for a third-person arena.
//! Move with WASD or the left stick and aim with the mouse or right stick.
//! Tap Space or the south button for a jump, hold it for one second for a high
//! jump, and tap it again in the air for a double jump. Press Jump within
//! 350 ms of a successful dash for a diagonal jump.
//!
//! Left Shift toggles sprint and dashes when ready. On a controller, click
//! the left stick to toggle sprint or press East to dash. Shoot with left
//! click, Right Shift, or the right trigger. Hold right click or the left
//! trigger to zoom. Enter or Start restarts the arena.
//!
//! The horde starts at one. Each kill brings in a replacement beyond the fog.
//! When kills reach the current horde size, the horde grows by one and the kill
//! counter resets. Press Escape or Select to pause and view the horde cheats.
//! Enter either code with the arrow keys or D-pad, with at most 900 ms
//! between presses.
//!
//! - More zombies — ↑ ↑ → ↓ ← ↓ → ↑
//! - Fewer zombies — ↓ ↓ ← ↑ → ↑ ← ↓
//!
//! Hold Q or LB to launch and fly the scout. WASD and the left stick steer the
//! scout while the camera follows it. Releasing the last held scout button
//! detonates it, killing zombies within 4.5 units and crediting the kills toward
//! the wave. The scout stays within 22 units of the player.
//!
//! From the pause screen, press Tab or West to open Controls. Navigate with
//! the arrow keys, D-pad, or left stick. Hold a direction to repeat. Press
//! Enter or South to capture a new primary button for the selected action.
//! Backspace or North restores the default. Alternate bindings stay available.
//!
//! Press F9 to start and save a movement recording and F10 to play the ghost
//! from the recorded starting position. A take lasts up to 30 seconds.
//! Pausing saves the current take, clears any playing ghost, and dismisses
//! the scout. The ghost replays movement and jumping and leaves live combat
//! to the player.

mod action_combo;
pub use action_combo::{ActionCombo, ActionComboError};
pub mod axis;
pub mod button;
mod context;
pub use context::{ActiveContexts, InletSet, InletSystems, InputContext};
mod devices;
pub use devices::{
    AutoAssignGamepad, GamepadSelection, InletDeviceLost, InputSource, TouchAxis, VirtualInput,
};
mod last_device;
pub use last_device::{InputDevice, InputDeviceKind, LastInputDevice};
mod fixed;
pub use fixed::{FixedInletSystems, FixedInput, InputCommands};
mod injection;
mod rebinding;
pub use rebinding::InputCapture;
pub mod manager;
#[cfg(feature = "testing")]
pub mod testing;
pub use injection::{ActionSnapshot, InjectAction, Injection, MockMode};
mod replay;
pub use replay::{InputFrame, InputPlayback, InputRecorder, InputScript, PlaybackRepeat};
mod plugins;
mod settings;
mod systems;

use std::{
    hash::Hash,
    ops::{Deref, DerefMut},
    time::Duration,
};

use button::ActionBinding;
use indexmap::IndexMap;
use manager::InputHandler;
pub use plugins::InputManagementPlugin;
pub use settings::*;

use bevy::{
    input::{
        gamepad::{GamepadAxis, GamepadButton},
        keyboard::{Key, KeyCode},
        mouse::MouseButton,
    },
    math::Vec2,
    prelude::{Component, Message, Reflect},
};

use crate::{
    axis::{DualValueBinding, MouseAxis, ValueBinding},
    button::ButtonState,
};

/// A value from any input.
#[derive(Debug, Clone, Copy)]
pub enum InputValue {
    /// Input was a button.
    Pressed(bool),
    /// Input was a axis.
    Value(f32),
}

impl From<f32> for InputValue {
    fn from(value: f32) -> Self {
        Self::Value(value)
    }
}
impl From<bool> for InputValue {
    fn from(value: bool) -> Self {
        Self::Pressed(value)
    }
}
impl Default for InputValue {
    fn default() -> Self {
        Self::Pressed(false)
    }
}

impl InputValue {
    /// Returns `true` if the value is a `Self::Pressed(_)`
    /// or `false` if `Self::Value(_)`.
    pub fn is_button(&self) -> bool {
        matches!(self, Self::Pressed(_))
    }
    /// Returns true if `self` is:
    /// - `Self::Button(true)`.
    /// - `Self::Value(val)` where `val != 0`.
    pub fn is_pressed(&self) -> bool {
        match self {
            InputValue::Pressed(p) => *p,
            InputValue::Value(val) => value_to_press(*val),
        }
    }
    /// Returns:
    /// - `1.0` if `Self::Button(true)`, `0.0` if `Self::Button(false)`.
    /// - `val` when `Self::Value(val)`.
    pub fn get_value(&self) -> f32 {
        match self {
            InputValue::Pressed(p) => pressed_to_value(*p),
            InputValue::Value(val) => *val,
        }
    }
}

/// A enum of all supported `bevy_input` types that can be used as axis-like bindings.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(PartialEq, Eq, Hash, Clone, Copy, Debug, Reflect)]
pub enum BevyAxisKind {
    MouseAxis(MouseAxis),
    TouchAxis(TouchAxis),
    GamepadAxis(GamepadAxis),
    GamepadButton(GamepadButton),
}

impl From<TouchAxis> for BevyAxisKind {
    fn from(value: TouchAxis) -> Self {
        Self::TouchAxis(value)
    }
}

impl From<MouseAxis> for BevyAxisKind {
    fn from(value: MouseAxis) -> Self {
        Self::MouseAxis(value)
    }
}

impl From<GamepadAxis> for BevyAxisKind {
    fn from(value: GamepadAxis) -> Self {
        Self::GamepadAxis(value)
    }
}

impl From<GamepadButton> for BevyAxisKind {
    fn from(value: GamepadButton) -> Self {
        Self::GamepadButton(value)
    }
}

/// A enum of all supported `bevy_input` types that can be used as button-like bindings.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(PartialEq, Eq, Hash, Clone, Debug, Reflect)]
pub enum BevyButtonKind {
    GamepadButton(GamepadButton),
    KeyCode(KeyCode),
    Key(Key),
    MouseButton(MouseButton),
    /// At least one touch is held.
    Touch,
}

impl From<GamepadButton> for BevyButtonKind {
    fn from(value: GamepadButton) -> Self {
        Self::GamepadButton(value)
    }
}

impl From<Key> for BevyButtonKind {
    fn from(value: Key) -> Self {
        Self::Key(value)
    }
}

impl From<KeyCode> for BevyButtonKind {
    fn from(value: KeyCode) -> Self {
        Self::KeyCode(value)
    }
}

impl From<MouseButton> for BevyButtonKind {
    fn from(value: MouseButton) -> Self {
        Self::MouseButton(value)
    }
}

/// A enum of all supported `bevy_input` types that can be used as bindings.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(PartialEq, Eq, Hash, Clone, Debug, Reflect)]
pub enum BevyInputKind {
    /// An button-kind from `bevy_input`.
    Button(BevyButtonKind),
    /// An axis-kind from `bevy_input`.
    Axis(BevyAxisKind),
}

impl From<BevyButtonKind> for BevyInputKind {
    fn from(value: BevyButtonKind) -> Self {
        Self::Button(value)
    }
}

impl From<BevyAxisKind> for BevyInputKind {
    fn from(value: BevyAxisKind) -> Self {
        Self::Axis(value)
    }
}

impl From<TouchAxis> for BevyInputKind {
    fn from(value: TouchAxis) -> Self {
        Self::Axis(value.into())
    }
}

impl From<MouseAxis> for BevyInputKind {
    fn from(value: MouseAxis) -> Self {
        let new: BevyAxisKind = value.into();
        new.into()
    }
}

impl From<GamepadAxis> for BevyInputKind {
    fn from(value: GamepadAxis) -> Self {
        let new: BevyAxisKind = value.into();
        new.into()
    }
}

impl From<GamepadButton> for BevyInputKind {
    fn from(value: GamepadButton) -> Self {
        let new: BevyButtonKind = value.into();
        new.into()
    }
}

impl From<Key> for BevyInputKind {
    fn from(value: Key) -> Self {
        Self::Button(value.into())
    }
}

impl From<KeyCode> for BevyInputKind {
    fn from(value: KeyCode) -> Self {
        let new: BevyButtonKind = value.into();
        new.into()
    }
}

impl From<MouseButton> for BevyInputKind {
    fn from(value: MouseButton) -> Self {
        let new: BevyButtonKind = value.into();
        new.into()
    }
}

/// Generic binding for an input.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Reflect)]
pub enum InputBinding {
    Action(ActionBinding),
    Value(ValueBinding),
    DualValue(DualValueBinding),
}

impl InputBinding {
    /// Sets the binding to have a pressed value by default.
    pub fn mock_press(&mut self, pressed: bool) {
        match self {
            InputBinding::Action(action_binding) => action_binding.mock(pressed),
            InputBinding::Value(value_binding) => value_binding.mock(pressed_to_value(pressed)),
            InputBinding::DualValue(dual_value_binding) => {
                dual_value_binding.mock_x(pressed_to_value(pressed));
                dual_value_binding.mock_y(0.0);
            }
        }
    }
    /// Sets the binding to use `value` as the default value in axis polling.
    pub fn mock_value(&mut self, value: f32) {
        match self {
            InputBinding::Action(action_binding) => {
                action_binding.mock(value_to_press(value));
            }
            InputBinding::Value(value_binding) => value_binding.mock(value),
            InputBinding::DualValue(dual_value_binding) => {
                dual_value_binding.mock_x(value);
                dual_value_binding.mock_y(value);
            }
        }
    }
    /// Sets the binding to use `value` as the default value in axis polling on the X axis.
    ///
    /// # Warning
    ///
    /// This is intended for cases where you know that the binding is a [`Self::DualValue`], but this will still
    /// set the mock values for inner bindings regardless of if that is true or not.
    pub fn mock_x_value(&mut self, value: f32) {
        match self {
            InputBinding::Action(action_binding) => {
                action_binding.mock(value_to_press(value));
            }
            InputBinding::Value(value_binding) => value_binding.mock(value),
            InputBinding::DualValue(dual_value_binding) => {
                dual_value_binding.mock_x(value);
            }
        }
    }
    /// Sets the binding to use `value` as the default value in axis polling on the Y axis.
    ///
    /// # Warning
    ///
    /// This is intended for cases where you know that the binding is a [`Self::DualValue`], but this will still
    /// set the mock values for inner bindings regardless of if that is true or not.
    pub fn mock_y_value(&mut self, value: f32) {
        match self {
            InputBinding::Action(action_binding) => {
                action_binding.mock(value_to_press(value));
            }
            InputBinding::Value(value_binding) => value_binding.mock(value),
            InputBinding::DualValue(dual_value_binding) => {
                dual_value_binding.mock_y(value);
            }
        }
    }
    /// Clears mock inputs from the binding.
    pub fn mock_clear(&mut self) {
        match self {
            InputBinding::Action(action_binding) => action_binding.mock_clear(),
            InputBinding::Value(value_binding) => value_binding.mock_clear(),
            InputBinding::DualValue(dual_value_binding) => {
                dual_value_binding.mock_clear();
            }
        }
    }
    /// Returns all possible [`BevyInputKind`] that are associated with this input.
    pub fn input_kinds(&self) -> Vec<BevyInputKind> {
        match self {
            InputBinding::Action(action_binding) => action_binding.input_kinds(),
            InputBinding::Value(value_binding) => value_binding.input_kinds(),
            InputBinding::DualValue(dual_value_binding) => dual_value_binding.input_kinds(),
        }
    }
    /// Returns a [`ButtonState`] for the binging. If the binding is not a [`Self::Action`] we create a simulated
    /// one where non-zero values on the axis are `true` for the press state.
    pub fn state(&self) -> ButtonState {
        match self {
            InputBinding::Action(action_binding) => *action_binding.state(),
            InputBinding::Value(binding) => binding.state().action_state(),
            InputBinding::DualValue(binding) => binding.state().action_state(),
        }
    }
    /// Returns a boolean value from the input.
    ///
    /// # [`ActionBinding`]
    ///
    /// Returns `true` if the button is pressed.
    ///
    /// # [`ValueBinding`]
    ///
    /// Returns `true` if the value is not 0.0.
    ///
    /// # [`DualValueBinding`]
    ///
    /// Returns `true` if either axis is nonzero.
    pub fn pressed(&self) -> bool {
        self.state().pressed()
    }
    /// Returns a single `f32` value from the input.
    ///
    /// # [`ActionBinding`]
    ///
    /// When called on actions or button bindings: 0.0 means unpressed, 1.0 means pressed.
    ///
    /// # [`ValueBinding`]
    ///
    /// This will just return the value from the [`ValueBinding`]
    ///
    /// # [`DualValueBinding`]
    ///
    /// Returns the length of the vector from the [`DualValueBinding`].
    pub fn value(&self) -> f32 {
        match self {
            InputBinding::Action(action_binding) => pressed_to_value(action_binding.pressed()),
            InputBinding::Value(value_binding) => value_binding.value(),
            InputBinding::DualValue(binding) => binding.value().length(),
        }
    }
    /// Returns a [`Vec2`] from the input.
    ///
    /// # [`ActionBinding`]
    ///
    /// When called on actions or button bindings both values will be the same: 0.0 means unpressed, 1.0 means pressed.
    ///
    /// # [`ValueBinding`]
    ///
    /// This will just return the value from the [`ValueBinding`] for both values.
    ///
    /// # [`DualValueBinding`]
    ///
    /// Simply passes the output from the [`DualValueBinding`].
    pub fn dual_value(&self) -> Vec2 {
        match self {
            InputBinding::Action(action_binding) => {
                Vec2::splat(pressed_to_value(action_binding.pressed()))
            }
            InputBinding::Value(value_binding) => Vec2::splat(value_binding.value()),
            InputBinding::DualValue(dual_value_binding) => dual_value_binding.value(),
        }
    }
}

/// Converts a nonzero axis value into a button press. NaN is treated as released.
#[inline]
pub fn value_to_press(val: f32) -> bool {
    val.abs() > 0.
}

/// Default logic for converting a button press to axis value.
///
/// when `pressed` is `true` `1.0` will be returned, otherwise `0.0` is returned.
#[inline]
pub fn pressed_to_value(pressed: bool) -> f32 {
    if pressed { 1.0 } else { 0.0 }
}

/// Map actions `K` to an [`InputBinding`].
#[derive(Debug, Component)]
#[require(InputHandler<K>)]
pub struct InputBindings<K: Send + Sync + 'static> {
    pub(crate) bindings: IndexMap<K, InputBinding>,
    pub(crate) changed: bool,
    pub(crate) context: Option<InputContext>,
    pub(crate) mock_mode: MockMode,
    pub(crate) injected: IndexMap<K, injection::PendingInjection>,
    pub(crate) action_combos: action_combo::ActionCombos<K>,
}

impl<K> Default for InputBindings<K>
where
    K: Eq + Hash + Send + Sync + 'static,
{
    fn default() -> Self {
        Self::new()
    }
}

impl<K> InputBindings<K>
where
    K: Eq + Hash + Send + Sync + 'static,
{
    /// Returns a new blank instance.
    pub fn new() -> Self {
        Self {
            bindings: IndexMap::default(),
            changed: true,
            context: None,
            mock_mode: MockMode::default(),
            injected: IndexMap::new(),
            action_combos: Default::default(),
        }
    }
    /// Returns `true` when binding detects changes to inner map. The input system should also set changed
    /// when a new [`ClashSettings`](crate::manager::ClashSettings) is applied.
    pub(crate) fn changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// Attaches this map to a named context. Use `None` for an always-active map.
    pub fn set_context(&mut self, context: Option<InputContext>) {
        if self.context != context {
            self.context = context;
            self.reset();
        }
    }

    pub fn with_context(mut self, context: InputContext) -> Self {
        self.set_context(Some(context));
        self
    }

    pub(crate) fn reset(&mut self) {
        self.changed = true;
        self.action_combos.reset();
        for binding in self.bindings.values_mut() {
            match binding {
                InputBinding::Action(binding) => binding.reset(),
                InputBinding::Value(binding) => binding.state = Default::default(),
                InputBinding::DualValue(binding) => {
                    binding.state = Default::default();
                    binding.x_state = Default::default();
                    binding.y_state = Default::default();
                }
            }
        }
    }

    /// Replaces the map in the order yielded by the supplied iterator.
    pub fn replace_bindings(&mut self, bindings: impl IntoIterator<Item = (K, InputBinding)>) {
        self.bindings = bindings.into_iter().collect();
        self.injected.clear();
        self.reset();
    }

    pub fn remove_binding(&mut self, action: &K) -> Option<InputBinding> {
        self.injected.shift_remove(action);
        let removed = self.bindings.shift_remove(action);
        self.changed |= removed.is_some();
        removed
    }

    pub fn clear(&mut self) {
        self.bindings.clear();
        self.injected.clear();
        self.changed = true;
    }

    pub fn get_binding_mut(&mut self, action: &K) -> Option<&mut InputBinding> {
        let binding = self.bindings.get_mut(action)?;
        self.changed = true;
        Some(binding)
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = (&K, &InputBinding)> {
        self.bindings.iter()
    }

    pub fn keys(&self) -> impl ExactSizeIterator<Item = &K> {
        self.bindings.keys()
    }

    /// Returns the inputs of one device family for this action, in binding order.
    ///
    /// A mixed-device chord contributes only the inputs from the requested
    /// family. Repeated inputs in combos are preserved. Gamepad bindings are
    /// shared by all gamepads and can be filtered with [`InputDeviceKind::Gamepad`].
    pub fn input_kinds_for_device(
        &self,
        action: &K,
        device: InputDeviceKind,
    ) -> impl Iterator<Item = BevyInputKind> {
        self.get_binding(action)
            .into_iter()
            .flat_map(InputBinding::input_kinds)
            .filter(move |kind| kind.device_kind() == device)
    }

    /// Lists inputs mapped to more than one action, in map order.
    pub fn conflicts(&self) -> Vec<(BevyInputKind, Vec<&K>)> {
        let mut inputs = IndexMap::<_, Vec<&K>>::new();
        for (action, binding) in &self.bindings {
            for kind in binding.input_kinds() {
                let actions = inputs.entry(kind).or_default();
                if actions.last() != Some(&action) {
                    actions.push(action);
                }
            }
        }
        inputs
            .into_iter()
            .filter(|(_, actions)| actions.len() > 1)
            .collect()
    }

    /// Returns the current state, or `None` when the action is unbound.
    pub fn action_state(&self, action: &K) -> Option<ButtonState> {
        let state = self.get_binding(action).map(InputBinding::state);
        #[cfg(feature = "inlet_log")]
        if state.is_none() {
            bevy::log::debug!("queried an action without an input binding");
        }
        state
    }

    pub fn register_binding(&mut self, name: K, bindings: InputBinding) -> Option<InputBinding> {
        self.changed = true;
        self.injected.shift_remove(&name);
        self.bindings.insert(name, bindings)
    }
    /// Map an action to a [`InputBinding::Action`].
    pub fn register_action_binding(
        &mut self,
        name: K,
        bindings: ActionBinding,
    ) -> Option<InputBinding> {
        self.register_binding(name, InputBinding::Action(bindings))
    }
    /// Map an action to a [`InputBinding::Value`].
    pub fn register_value_binding(
        &mut self,
        name: K,
        bindings: ValueBinding,
    ) -> Option<InputBinding> {
        self.register_binding(name, InputBinding::Value(bindings))
    }
    /// Map an action to a [`InputBinding::DualValue`].
    pub fn register_dual_value_binding(
        &mut self,
        name: K,
        bindings: DualValueBinding,
    ) -> Option<InputBinding> {
        self.register_binding(name, InputBinding::DualValue(bindings))
    }
    /// Builder style function for mapping an action to a [`InputBinding::Action`].
    pub fn with_action_binding(mut self, name: K, bindings: ActionBinding) -> Self {
        self.register_action_binding(name, bindings);
        self
    }
    /// Builder style function for mapping an action to a [`InputBinding::Value`].
    pub fn with_value_binding(mut self, name: K, bindings: ValueBinding) -> Self {
        self.register_value_binding(name, bindings);
        self
    }
    /// Builder style function for mapping an action to a [`InputBinding::DualValue`].
    pub fn with_dual_value_binding(mut self, name: K, bindings: DualValueBinding) -> Self {
        self.register_dual_value_binding(name, bindings);
        self
    }
    /// Returns mapped [`InputBinding`] for key `K`.
    pub fn get_binding(&self, name: &K) -> Option<&InputBinding> {
        self.bindings.get(name)
    }
    /// Returns a [`ButtonState`] that describes the state if the [`InputBinding`] mapped to key `K`.
    pub fn get_action_state(&self, name: &K) -> ButtonState {
        self.action_state(name).unwrap_or_default()
    }
    /// Returns `true` if the state of the [`InputBinding`] mapped to key `K` could be considered
    /// [`ActionableState::JustPressed`](crate::button::ActionableState::JustPressed).
    pub fn just_pressed(&self, name: &K) -> bool {
        self.get_binding(name)
            .map(|binding| binding.state().just_pressed())
            .unwrap_or_default()
    }
    /// Returns `true` if the state of the [`InputBinding`] mapped to key `K` could be considered
    /// [`ActionableState::Pressed`](crate::button::ActionableState::Pressed) or
    /// [`ActionableState::JustPressed`](crate::button::ActionableState::JustPressed).
    pub fn pressed(&self, name: &K) -> bool {
        self.get_binding(name)
            .map(|binding| binding.state().pressed())
            .unwrap_or_default()
    }
    /// Returns `true` if the state of the [`InputBinding`] mapped to key `K` could be considered
    /// [`ActionableState::JustReleased`](crate::button::ActionableState::JustReleased).
    pub fn just_released(&self, name: &K) -> bool {
        self.get_binding(name)
            .map(|binding| binding.state().just_released())
            .unwrap_or_default()
    }
    /// Returns `true` if the state of the [`InputBinding`] mapped to key `K` could be considered
    /// [`ActionableState::Released`](crate::button::ActionableState::Released) or
    /// [`ActionableState::JustReleased`](crate::button::ActionableState::JustReleased).
    pub fn released(&self, name: &K) -> bool {
        self.get_binding(name)
            .map(|binding| binding.state().released())
            .unwrap_or_default()
    }
    /// Returns result from [`InputBinding::value()`] if the key `K` has a mapping binding, otherwise `0.0` is
    /// returned.
    pub fn get_value(&self, name: &K) -> f32 {
        self.get_binding(name)
            .map(|binding| binding.value())
            .unwrap_or_default()
    }
    /// Returns result from [`InputBinding::dual_value()`] if the key `K` has a mapping binding, otherwise
    /// [`Vec2::default()`] is returned.
    pub fn get_dual_value(&self, name: &K) -> Vec2 {
        self.get_binding(name)
            .map(|binding| binding.dual_value())
            .unwrap_or_default()
    }
}

/// If a player index is not provided, an observer will automatically assign
/// the lowest available number.
///
/// If you remove the `PlayerIndex` component from an entity, the entity will no longer emit `Messages`.
#[derive(Debug, Component, PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
pub struct PlayerIndex(pub usize);

/// Suppresses action messages on this entity while continuing to update its bindings.
#[derive(Component, Debug, Default)]
pub struct SuppressInletEvents;

impl Deref for PlayerIndex {
    type Target = usize;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for PlayerIndex {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

#[derive(Message)]
pub struct InletEvent<T> {
    /// The `PlayerIndex` of the player who triggered the event.
    pub player: usize,
    /// The event kind.
    pub kind: T,
    /// The value of the input at the time of triggering the event.
    pub data: TriggerValue,
    /// How long the input was active before triggering the event.
    pub duration: Duration,
}

/// A value from any input.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TriggerValue {
    /// Input was a button.
    Pressed(bool),
    /// Input was a axis.
    Value(f32),
    /// Input was a dual axis.
    DualValue(Vec2),
}

impl TriggerValue {
    pub fn is_button(self) -> bool {
        matches!(self, Self::Pressed(_))
    }

    pub fn is_pressed(self) -> bool {
        value_to_press(self.get_value())
    }

    pub fn get_value(self) -> f32 {
        match self {
            Self::Pressed(pressed) => pressed_to_value(pressed),
            Self::Value(value) => value,
            Self::DualValue(value) => value.length(),
        }
    }

    pub fn get_dual_value(self) -> Vec2 {
        match self {
            Self::DualValue(value) => value,
            _ => Vec2::splat(self.get_value()),
        }
    }
}
