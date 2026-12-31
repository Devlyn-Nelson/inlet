//! Capture physical or virtual inputs for a controls editor.

use bevy::{
    input::gamepad::GamepadInput,
    platform::collections::HashSet,
    prelude::{Entity, Query, ResMut, Resource},
};

use crate::{
    BevyAxisKind, BevyButtonKind, BevyInputKind, InputSource, VirtualInput, axis::MouseAxis,
    devices::Devices,
};

/// An application-wide capture request for a rebinding screen.
///
/// Start one request with [`Self::begin`] or [`Self::begin_for`], then poll
/// [`Self::take`] in later updates. Starting again replaces any pending
/// request or result. Convert the result into the appropriate button or axis
/// binding and update the target map in application code.
#[derive(Default, Resource)]
pub struct InputCapture {
    request: Option<CaptureRequest>,
    captured: Option<BevyInputKind>,
}

struct CaptureRequest {
    entity: Option<Entity>,
    threshold: f32,
    previous: Option<HashSet<BevyInputKind>>,
}

impl InputCapture {
    /// Captures the next new press across physical devices.
    /// Inputs already held on the first sample are ignored until released.
    /// An axis must exceed the absolute threshold to count as pressed.
    pub fn begin(&mut self, axis_threshold: f32) {
        self.start(None, axis_threshold);
    }

    /// Captures input using an entity's configured sources, including virtual input.
    pub fn begin_for(&mut self, entity: Entity, axis_threshold: f32) {
        self.start(Some(entity), axis_threshold);
    }

    fn start(&mut self, entity: Option<Entity>, threshold: f32) {
        self.captured = None;
        self.request = Some(CaptureRequest {
            entity,
            threshold: threshold.abs(),
            previous: None,
        });
    }

    /// Clears the request and any unread result.
    pub fn cancel(&mut self) {
        self.request = None;
        self.captured = None;
    }

    /// Returns whether a capture request is still waiting for input.
    pub fn is_waiting(&self) -> bool {
        self.request.is_some()
    }

    /// Removes and returns the captured input once it is available.
    pub fn take(&mut self) -> Option<BevyInputKind> {
        self.captured.take()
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
    let mut inputs = HashSet::<BevyInputKind>::new();
    if source.keyboard_mouse {
        if let Some(keyboard) = &devices.keyboard {
            inputs.extend(keyboard.get_pressed().copied().map(BevyInputKind::from));
        }
        if let Some(mouse) = &devices.mouse {
            inputs.extend(mouse.get_pressed().copied().map(BevyInputKind::from));
        }
        inputs.extend(
            [
                MouseAxis::MotionX,
                MouseAxis::MotionY,
                MouseAxis::ScrollX,
                MouseAxis::ScrollY,
            ]
            .map(BevyInputKind::from),
        );
    }
    if source.touch {
        inputs.insert(BevyInputKind::Button(BevyButtonKind::Touch));
    }
    for (entity, pad) in &devices.gamepads {
        if source.gamepads.includes(entity) {
            inputs.extend(pad.get_pressed().copied().map(BevyInputKind::from));
            inputs.extend(pad.get_analog_axes().map(|axis| {
                BevyInputKind::Axis(match *axis {
                    GamepadInput::Axis(axis) => BevyAxisKind::GamepadAxis(axis),
                    GamepadInput::Button(button) => BevyAxisKind::GamepadButton(button),
                })
            }));
        }
    }
    if source.virtual_input
        && let Some(input) = virtual_input
    {
        inputs.extend(input.kinds());
    }
    inputs.retain(|kind| {
        let value = devices.read(kind.clone(), source, virtual_input);
        if value.is_button() {
            value.is_pressed()
        } else {
            value.get_value().abs() > request.threshold
        }
    });
    if let Some(previous) = request.previous.replace(inputs)
        && let Some(next) = request
            .previous
            .as_ref()
            .and_then(|current| {
                current.difference(&previous).min_by_key(|kind| {
                    // Digital gamepad buttons win ties against their analog equivalents.
                    (matches!(kind, BevyInputKind::Axis(_)), kind.to_string())
                })
            })
            .cloned()
    {
        capture.captured = Some(next);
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
