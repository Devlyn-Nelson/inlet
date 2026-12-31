//! Capture physical or virtual inputs for a controls editor.

use bevy::{
    input::gamepad::{GamepadAxis, GamepadInput},
    platform::collections::{HashMap, HashSet},
    prelude::{Entity, Query, ResMut, Resource},
};

use crate::{
    BevyAxisKind, BevyButtonKind, BevyInputKind, InputDeviceKind, InputSource, TouchAxis,
    VirtualInput,
    axis::MouseAxis,
    button::{AxisPress, BevyAxisButton, ButtonBindingKind, ButtonChord, StickDirection},
    devices::Devices,
};

/// Which kind of binding the selected menu row accepts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CaptureForm {
    Button,
    Axis,
    #[default]
    Either,
}

/// A capture request's device filter, input form, threshold, and cancel buttons.
#[derive(Clone, Debug)]
pub struct CaptureOptions {
    /// Restrict candidates to this device family, or use all enabled families.
    pub device: Option<InputDeviceKind>,
    /// Select digital buttons, axes, or either. A button request ignores mouse and touch
    /// motion, but accepts the scroll wheel.
    pub form: CaptureForm,
    /// Collect buttons that are held together. The request ends when one of them is released, or
    /// with a turn of the wheel, and gives a [`CapturedBinding::Chord`] for more than one. Not
    /// for axis requests.
    pub chords: bool,
    /// Minimum movement from an axis's initial sample. Relative inputs use zero.
    pub axis_threshold: f32,
    /// Cancel buttons are checked before candidates and ignore the device and form filters.
    /// They still respect the target entity's input sources.
    pub cancel: Vec<BevyButtonKind>,
}

impl Default for CaptureOptions {
    fn default() -> Self {
        Self {
            device: None,
            form: CaptureForm::Either,
            chords: false,
            axis_threshold: 0.5,
            cancel: Vec::new(),
        }
    }
}

/// A binding ready to use in the requested input form.
#[derive(Clone, Debug, PartialEq)]
pub enum CapturedBinding {
    Button(ButtonBindingKind),
    /// Buttons that were held together, in the order in which they were pressed.
    Chord(ButtonChord),
    Axis(BevyAxisKind),
}

impl CapturedBinding {
    /// Returns the physical input used for labels, without any button predicate. For a chord
    /// it is the first; use [`ButtonChord::input_kinds`] for all of them.
    pub fn input_kind(&self) -> BevyInputKind {
        match self {
            Self::Chord(chord) => chord.bindings()[0].kind(),
            Self::Button(button) => button.kind(),
            Self::Axis(axis) => (*axis).into(),
        }
    }
}

/// The captured binding and its physical controller, or the cancel button.
#[derive(Clone, Debug, PartialEq)]
pub enum CaptureResult {
    Captured {
        binding: CapturedBinding,
        gamepad: Option<Entity>,
    },
    Cancelled {
        button: BevyButtonKind,
        gamepad: Option<Entity>,
    },
}

/// An application-wide capture request for a rebinding screen.
///
/// Start one request with [`Self::begin_with`] or [`Self::begin_for_with`],
/// then poll [`Self::take_result`] in later updates. Starting again replaces
/// any pending request or result. The shorter [`Self::begin`] and
/// [`Self::begin_for`] use an unrestricted request and support [`Self::take`].
#[derive(Default, Resource)]
pub struct InputCapture {
    request: Option<CaptureRequest>,
    result: Option<CaptureResult>,
}

struct CaptureRequest {
    entity: Option<Entity>,
    options: CaptureOptions,
    initialized: bool,
    buttons: HashSet<(Option<Entity>, BevyButtonKind)>,
    axes: HashMap<(Option<Entity>, BevyAxisKind), AxisBaseline>,
    /// What is held of a chord so far.
    chord: Vec<(Option<Entity>, ButtonBindingKind)>,
}

struct AxisBaseline {
    rest: f32,
    held: bool,
}

impl InputCapture {
    /// Captures the next input across physical devices.
    pub fn begin(&mut self, axis_threshold: f32) {
        self.begin_with(CaptureOptions {
            axis_threshold,
            ..CaptureOptions::default()
        });
    }

    /// Captures input from an entity's configured sources, including virtual input.
    pub fn begin_for(&mut self, entity: Entity, axis_threshold: f32) {
        self.begin_for_with(
            entity,
            CaptureOptions {
                axis_threshold,
                ..CaptureOptions::default()
            },
        );
    }

    /// Starts a filtered request across physical devices.
    pub fn begin_with(&mut self, options: CaptureOptions) {
        self.start(None, options);
    }

    /// Starts a filtered request using the entity's configured sources.
    pub fn begin_for_with(&mut self, entity: Entity, options: CaptureOptions) {
        self.start(Some(entity), options);
    }

    fn start(&mut self, entity: Option<Entity>, mut options: CaptureOptions) {
        options.axis_threshold = options.axis_threshold.abs().max(f32::EPSILON);
        self.result = None;
        self.request = Some(CaptureRequest {
            entity,
            options,
            initialized: false,
            buttons: HashSet::default(),
            axes: HashMap::default(),
            chord: Vec::new(),
        });
    }

    /// Clears the request and any unread result.
    pub fn cancel(&mut self) {
        self.request = None;
        self.result = None;
    }

    /// Returns whether a capture request is still waiting for input.
    pub fn is_waiting(&self) -> bool {
        self.request.is_some()
    }

    /// Removes and returns the captured input kind, discarding any cancellation.
    pub fn take(&mut self) -> Option<BevyInputKind> {
        match self.take_result()? {
            CaptureResult::Captured { binding, .. } => Some(binding.input_kind()),
            CaptureResult::Cancelled { .. } => None,
        }
    }

    /// Removes and returns the completed request, including cancellation and controller identity.
    pub fn take_result(&mut self) -> Option<CaptureResult> {
        self.result.take()
    }
}

struct AxisSample {
    gamepad: Option<Entity>,
    axis: BevyAxisKind,
    value: f32,
    // The analog reading of a button, such as a trigger, must wait for Bevy's digital edge. It rests
    // at zero, so a button that is held when a request starts isn't captured on its release.
    button_pressed: Option<bool>,
}

fn is_stick(axis: BevyAxisKind) -> bool {
    matches!(
        axis,
        BevyAxisKind::GamepadAxis(
            GamepadAxis::LeftStickX
                | GamepadAxis::LeftStickY
                | GamepadAxis::RightStickX
                | GamepadAxis::RightStickY
        )
    )
}

/// Which stick an axis belongs to: `true` for the left one.
fn left_stick(axis: BevyAxisKind) -> bool {
    matches!(
        axis,
        BevyAxisKind::GamepadAxis(GamepadAxis::LeftStickX | GamepadAxis::LeftStickY)
    )
}

impl CaptureRequest {
    /// Adds an input to the chord. The second axis of a stick that leans at an angle is not another one.
    fn add_to_chord(&mut self, pad: Option<Entity>, button: ButtonBindingKind) {
        let known = self.chord.iter().any(|(other_pad, other)| {
            let same_stick = match (other.kind(), button.kind()) {
                (BevyInputKind::Axis(a), BevyInputKind::Axis(b)) => {
                    is_stick(a) && is_stick(b) && left_stick(a) == left_stick(b)
                }
                _ => false,
            };
            *other_pad == pad && (same_stick || *other == button)
        });
        if !known {
            self.chord.push((pad, button));
        }
    }

    /// The chord once it is complete: something of it was let go of, or it has the wheel, which
    /// cannot be held.
    fn finish_chord(
        &mut self,
        buttons: &HashSet<(Option<Entity>, BevyButtonKind)>,
        axes: &[(Option<Entity>, BevyAxisKind, f32)],
    ) -> Option<CaptureResult> {
        let held = |(pad, button): &(Option<Entity>, ButtonBindingKind)| match button {
            ButtonBindingKind::Standard(button) => buttons.contains(&(*pad, button.clone())),
            ButtonBindingKind::Axis(axis) => {
                !matches!(axis.axis(), BevyAxisKind::MouseAxis(_))
                    && axes.iter().any(|(other, kind, value)| {
                        let leans = match axis.press_rule() {
                            AxisPress::Stick(StickDirection::Positive) => *value > 0.3,
                            AxisPress::Stick(StickDirection::Negative) => *value < -0.3,
                            AxisPress::Threshold(at) => *value >= at,
                            AxisPress::AtMost(at) => *value <= at,
                            _ => false,
                        };
                        other == pad && *kind == axis.axis() && leans
                    })
            }
        };
        if self.chord.iter().all(held) {
            return None;
        }
        let gamepad = self.chord.iter().find_map(|(pad, _)| *pad);
        let mut buttons: Vec<_> = self.chord.drain(..).map(|(_, button)| button).collect();
        let binding = if buttons.len() == 1 {
            CapturedBinding::Button(buttons.remove(0))
        } else {
            CapturedBinding::Chord(ButtonChord::new(buttons))
        };
        Some(CaptureResult::Captured { binding, gamepad })
    }

    fn capture_axis(&mut self, sample: AxisSample) -> Option<CapturedBinding> {
        let AxisSample {
            gamepad,
            axis,
            value,
            button_pressed,
        } = sample;
        if !value.is_finite() {
            return None;
        }
        let threshold = self.options.axis_threshold;
        let stick = is_stick(axis);
        let trigger_axis = matches!(
            axis,
            BevyAxisKind::GamepadAxis(GamepadAxis::LeftZ | GamepadAxis::RightZ)
        );
        let relative = matches!(
            axis,
            BevyAxisKind::MouseAxis(_) | BevyAxisKind::TouchAxis(_)
        );
        let state = self.axes.entry((gamepad, axis)).or_insert_with(|| {
            let rest = if relative
                || stick
                || button_pressed.is_some()
                || (trigger_axis && value > threshold)
                || self.initialized
            {
                0.0
            } else {
                value
            };
            let held = !self.initialized
                && (button_pressed.unwrap_or(false)
                    || !relative && (value - rest).abs() > threshold);
            AxisBaseline { rest, held }
        });
        if trigger_axis && value < state.rest {
            state.rest = value;
        }
        let delta = value - state.rest;
        if state.held {
            state.held = button_pressed.unwrap_or(false) || delta.abs() > threshold;
            return None;
        }
        if !self.initialized
            || delta.abs() <= threshold
            || button_pressed == Some(false)
            || self
                .options
                .device
                .is_some_and(|device| device != BevyInputKind::from(axis).device_kind())
        {
            return None;
        }

        if self.options.form != CaptureForm::Button {
            return Some(CapturedBinding::Axis(axis));
        }
        // The digital sample supplies the actual standard button binding.
        if button_pressed.is_some() {
            return None;
        }
        // Moving the pointer is not a press. It would end most requests for a key by accident.
        if matches!(
            axis,
            BevyAxisKind::MouseAxis(MouseAxis::MotionX | MouseAxis::MotionY)
                | BevyAxisKind::TouchAxis(_)
        ) {
            return None;
        }
        let press = if stick {
            if value.abs() < 0.5 {
                return None;
            }
            AxisPress::Stick(if value.is_sign_negative() {
                StickDirection::Negative
            } else {
                StickDirection::Positive
            })
        } else if delta.is_sign_negative() {
            AxisPress::AtMost(state.rest - threshold)
        } else {
            AxisPress::Threshold(state.rest + threshold)
        };
        Some(CapturedBinding::Button(
            BevyAxisButton::new(axis, press).into(),
        ))
    }
}

pub(crate) fn capture_input(
    mut capture: ResMut<InputCapture>,
    devices: Devices,
    sources: Query<(Option<&InputSource>, Option<&VirtualInput>)>,
) {
    let Some(request) = &mut capture.request else {
        return;
    };
    let (source, virtual_input) = request
        .entity
        .and_then(|entity| sources.get(entity).ok())
        .unwrap_or_default();
    let source = source.copied().unwrap_or_default();
    let mut buttons = HashSet::default();
    let mut axes = Vec::new();
    if source.keyboard_mouse {
        if let Some(keyboard) = &devices.keyboard {
            buttons.extend(keyboard.get_pressed().map(|&key| (None, key.into())));
        }
        if let Some(mouse) = &devices.mouse {
            buttons.extend(mouse.get_pressed().map(|&button| (None, button.into())));
        }
        for axis in [
            MouseAxis::MotionX,
            MouseAxis::MotionY,
            MouseAxis::ScrollX,
            MouseAxis::ScrollY,
        ] {
            axes.push(AxisSample {
                gamepad: None,
                axis: axis.into(),
                value: devices.read(axis.into(), source, None).get_value(),
                button_pressed: None,
            });
        }
    }
    if source.touch {
        let button = BevyButtonKind::Touch;
        if devices
            .read(button.clone().into(), source, None)
            .is_pressed()
        {
            buttons.insert((None, button));
        }
        for axis in [TouchAxis::MotionX, TouchAxis::MotionY] {
            axes.push(AxisSample {
                gamepad: None,
                axis: axis.into(),
                value: devices.read(axis.into(), source, None).get_value(),
                button_pressed: None,
            });
        }
    }
    for (entity, pad) in &devices.gamepads {
        if !source.gamepads.includes(entity) {
            continue;
        }
        buttons.extend(
            pad.get_pressed()
                .map(|&button| (Some(entity), button.into())),
        );
        for &input in pad.get_analog_axes() {
            let (axis, button_pressed) = match input {
                GamepadInput::Axis(axis) => (axis.into(), None),
                GamepadInput::Button(button) => (button.into(), Some(pad.pressed(button))),
            };
            if let Some(value) = pad.get(input) {
                axes.push(AxisSample {
                    gamepad: Some(entity),
                    axis,
                    value,
                    button_pressed,
                });
            }
        }
    }
    if source.virtual_input
        && let Some(input) = virtual_input
    {
        let kinds: HashSet<_> = input.kinds().collect();
        for kind in &kinds {
            if let BevyInputKind::Button(button) = kind {
                buttons.insert((None, button.clone()));
            }
        }
        let mut virtual_axes: HashSet<_> = kinds
            .iter()
            .filter_map(|kind| match kind {
                BevyInputKind::Axis(axis) => Some(*axis),
                _ => None,
            })
            .collect();
        virtual_axes.extend(request.axes.keys().filter_map(|&(pad, axis)| {
            (pad.is_none()
                && matches!(
                    axis,
                    BevyAxisKind::GamepadAxis(_) | BevyAxisKind::GamepadButton(_)
                ))
            .then_some(axis)
        }));
        for axis in virtual_axes {
            let button_pressed = match axis {
                BevyAxisKind::GamepadButton(button) => {
                    Some(buttons.contains(&(None, button.into())))
                }
                _ => None,
            };
            let kind = BevyInputKind::from(axis);
            let value = if kinds.contains(&kind) {
                devices.read(kind, source, Some(input)).get_value()
            } else {
                0.0
            };
            axes.push(AxisSample {
                gamepad: None,
                axis,
                value,
                button_pressed,
            });
        }
    }

    let chords = request.options.chords && request.options.form != CaptureForm::Axis;
    let axis_values: Vec<_> = axes
        .iter()
        .filter(|_| chords)
        .map(|sample| (sample.gamepad, sample.axis, sample.value))
        .collect();
    let new_buttons = buttons.difference(&request.buttons);
    let button_rank = |(pad, button): &(Option<Entity>, BevyButtonKind)| {
        (BevyInputKind::from(button.clone()).to_string(), *pad)
    };
    let cancelled = request
        .initialized
        .then(|| {
            new_buttons
                .clone()
                .filter(|(_, button)| request.options.cancel.contains(button))
                .min_by_key(|sample| button_rank(sample))
                .map(|(pad, button)| CaptureResult::Cancelled {
                    button: button.clone(),
                    gamepad: *pad,
                })
        })
        .flatten();
    let mut added: Vec<(Option<Entity>, BevyButtonKind)> = Vec::new();
    let digital = if chords {
        if request.initialized {
            added.extend(
                new_buttons
                    .filter(|(_, button)| {
                        request.options.device.is_none_or(|device| {
                            BevyInputKind::from(button.clone()).device_kind() == device
                        })
                    })
                    .cloned(),
            );
            added.sort_by_key(button_rank);
        }
        None
    } else if request.initialized && request.options.form != CaptureForm::Axis {
        new_buttons
            .filter(|(_, button)| {
                request.options.device.is_none_or(|device| {
                    BevyInputKind::from(button.clone()).device_kind() == device
                })
            })
            .min_by_key(|sample| button_rank(sample))
            .map(|(pad, button)| CaptureResult::Captured {
                binding: CapturedBinding::Button(button.clone().into()),
                gamepad: *pad,
            })
    } else {
        None
    };
    request.buttons = buttons;
    for (pad, button) in added {
        request.add_to_chord(pad, button.into());
    }

    let analog: Vec<_> = axes
        .into_iter()
        .filter_map(|sample| {
            let pad = sample.gamepad;
            request.capture_axis(sample).map(|binding| (binding, pad))
        })
        .collect();
    let mut chord = None;
    if chords {
        for (binding, pad) in &analog {
            if let CapturedBinding::Button(button) = binding {
                request.add_to_chord(*pad, button.clone());
            }
        }
        if !request.chord.is_empty() {
            let buttons = std::mem::take(&mut request.buttons);
            chord = request.finish_chord(&buttons, &axis_values);
            request.buttons = buttons;
        }
    }
    let collecting = chords && !request.chord.is_empty();
    let analog = analog
        .into_iter()
        .filter(|(binding, _)| {
            !collecting && !(chords && matches!(binding, CapturedBinding::Button(_)))
        })
        .min_by_key(|(binding, pad)| (binding.input_kind().to_string(), *pad))
        .map(|(binding, gamepad)| CaptureResult::Captured { binding, gamepad });
    request.initialized = true;

    if let Some(result) = cancelled.or(digital).or(chord).or(analog) {
        capture.result = Some(result);
        capture.request = None;
    }
}

impl std::fmt::Display for BevyInputKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Button(BevyButtonKind::KeyCode(key)) => {
                let name = format!("{key:?}");
                let label = name
                    .strip_prefix("Key")
                    .or_else(|| name.strip_prefix("Digit"))
                    .unwrap_or(&name);
                f.write_str(label)
            }
            Self::Button(BevyButtonKind::Key(bevy::input::keyboard::Key::Character(character))) => {
                f.write_str(character)
            }
            Self::Button(BevyButtonKind::Key(key)) => write!(f, "{key:?}"),
            Self::Button(BevyButtonKind::MouseButton(button)) => write!(f, "Mouse {button:?}"),
            Self::Button(BevyButtonKind::GamepadButton(button)) => write!(f, "Gamepad {button:?}"),
            Self::Axis(BevyAxisKind::GamepadButton(button)) => {
                write!(f, "Gamepad {button:?} (analog)")
            }
            Self::Axis(BevyAxisKind::GamepadAxis(axis)) => write!(f, "Gamepad {axis:?}"),
            Self::Button(BevyButtonKind::Touch) => f.write_str("Touch"),
            Self::Axis(BevyAxisKind::TouchAxis(axis)) => write!(f, "Touch {axis:?}"),
            Self::Axis(BevyAxisKind::MouseAxis(axis)) => f.write_str(match axis {
                MouseAxis::MotionX => "Mouse X",
                MouseAxis::MotionY => "Mouse Y",
                MouseAxis::ScrollX => "Mouse Scroll X",
                MouseAxis::ScrollY => "Mouse Scroll Y",
            }),
        }
    }
}
