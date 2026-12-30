//! Physical input activity for choosing prompt glyphs.

use bevy::{
    ecs::system::SystemParam,
    input::{
        gamepad::{Gamepad, GamepadEvent, GamepadInput},
        keyboard::KeyboardInput,
        mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseButtonInput},
        touch::{TouchInput, TouchPhase},
    },
    platform::collections::HashMap,
    prelude::{Entity, Local, MessageReader, Query, Res, ResMut, Resource, Vec2, With},
};

use crate::{BevyAxisKind, BevyButtonKind, BevyInputKind, InputSource, PlayerIndex};

/// Device family for selecting bindings and prompt glyphs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InputDeviceKind {
    KeyboardMouse,
    Gamepad,
    Touch,
}

/// Physical device that most recently supplied input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InputDevice {
    KeyboardMouse,
    Gamepad(Entity),
    Touch,
}

impl InputDevice {
    /// Returns the family used to look up compatible bindings.
    pub fn kind(self) -> InputDeviceKind {
        match self {
            Self::KeyboardMouse => InputDeviceKind::KeyboardMouse,
            Self::Gamepad(_) => InputDeviceKind::Gamepad,
            Self::Touch => InputDeviceKind::Touch,
        }
    }
}

impl BevyInputKind {
    /// Returns the physical device family represented by this input kind.
    pub fn device_kind(&self) -> InputDeviceKind {
        match self {
            Self::Button(BevyButtonKind::GamepadButton(_))
            | Self::Axis(BevyAxisKind::GamepadAxis(_) | BevyAxisKind::GamepadButton(_)) => {
                InputDeviceKind::Gamepad
            }
            Self::Button(BevyButtonKind::Touch) | Self::Axis(BevyAxisKind::TouchAxis(_)) => {
                InputDeviceKind::Touch
            }
            Self::Button(
                BevyButtonKind::KeyCode(_)
                | BevyButtonKind::Key(_)
                | BevyButtonKind::MouseButton(_),
            )
            | Self::Axis(BevyAxisKind::MouseAxis(_)) => InputDeviceKind::KeyboardMouse,
        }
    }
}

/// Most recent meaningful physical input, updated in `PreUpdate` before bindings resolve.
///
/// Use [`Self::for_player`] for prompts associated with a [`PlayerIndex`] and
/// [`Self::get`] for prompts shared by the whole app. A player's device must
/// be available through the [`InputSource`] on at least one entity with that
/// index. Entities without an explicit source use the default. Shared
/// devices update every player that accepts them, and unbound inputs count.
/// Virtual input, action injection, and playback leave both views alone.
///
/// A device starts unknown and clears when it becomes unavailable, such as
/// when a gamepad disconnects or is reassigned. Bevy's resource change
/// detection reports when any player's device or the shared device changes.
///
/// New button presses, scrolling and touch starts count as activity. Mouse
/// motion needs a net delta of at least 2 units per update. Touch movement
/// needs at least 2 logical pixels from its last counted position. A gamepad
/// axis needs a magnitude of at least 0.35 and rearms at or below 0.25.
/// While deflected, reversing direction or pushing at least 0.35 farther on
/// the same axis also counts.
///
/// Bevy delivers device families in separate streams. For simultaneous
/// activity in one update, touch takes precedence over gamepad, then keyboard
/// and mouse. Events within the gamepad stream are evaluated in order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Resource)]
pub struct LastInputDevice {
    shared: Option<InputDevice>,
    players: HashMap<usize, InputDevice>,
}

impl LastInputDevice {
    /// Returns the most recently active device across the app, if any.
    pub fn get(&self) -> Option<InputDevice> {
        self.shared
    }

    /// Returns the player's most recently active device, if any.
    pub fn for_player(&self, player: PlayerIndex) -> Option<InputDevice> {
        self.players.get(&player.0).copied()
    }
}

const MOTION_THRESHOLD_SQUARED: f32 = 4.0;
const GAMEPAD_THRESHOLD: f32 = 0.35;
const GAMEPAD_NEUTRAL: f32 = 0.25;

#[derive(SystemParam)]
pub(crate) struct PhysicalInput<'w, 's> {
    keyboard: Option<MessageReader<'w, 's, KeyboardInput>>,
    mouse_buttons: Option<MessageReader<'w, 's, MouseButtonInput>>,
    mouse_motion: Option<Res<'w, AccumulatedMouseMotion>>,
    mouse_scroll: Option<Res<'w, AccumulatedMouseScroll>>,
    gamepad_events: Option<MessageReader<'w, 's, GamepadEvent>>,
    gamepads: Query<'w, 's, (), With<Gamepad>>,
    touch: Option<MessageReader<'w, 's, TouchInput>>,
}

#[derive(Default)]
pub(crate) struct DeviceActivity {
    pads: HashMap<Entity, HashMap<GamepadInput, PadInput>>,
    touches: HashMap<u64, Vec2>,
    frame: Vec<InputDevice>,
    players: HashMap<usize, (usize, InputDevice)>,
}

#[derive(Default)]
struct PadInput {
    deflection: f32,
    pressed: bool,
}

impl PadInput {
    fn update(&mut self, value: f32, pressed: bool) -> bool {
        let new_press = pressed && !self.pressed;
        self.pressed = pressed;
        let magnitude = value.abs();
        if magnitude <= GAMEPAD_NEUTRAL {
            self.deflection = 0.0;
        } else if magnitude >= GAMEPAD_THRESHOLD
            && (self.deflection == 0.0
                || value.signum() != self.deflection.signum()
                || magnitude - self.deflection.abs() >= GAMEPAD_THRESHOLD)
        {
            self.deflection = value;
            return true;
        }
        new_press
    }
}

pub(crate) fn track_last_device(
    mut input: PhysicalInput,
    mut activity: Local<DeviceActivity>,
    mut last: ResMut<LastInputDevice>,
    players: Query<(&PlayerIndex, Option<&InputSource>)>,
) {
    let activity = &mut *activity;
    activity.frame.clear();
    // Consume every message so a previous frame cannot be reported as new activity.
    let keyboard = input.keyboard.as_mut().is_some_and(|events| {
        events
            .read()
            .filter(|event| event.state.is_pressed() && !event.repeat)
            .count()
            > 0
    });
    let mouse_button = input.mouse_buttons.as_mut().is_some_and(|events| {
        events
            .read()
            .filter(|event| event.state.is_pressed())
            .count()
            > 0
    });
    let mouse_motion = input
        .mouse_motion
        .as_ref()
        .is_some_and(|motion| motion.delta.length_squared() >= MOTION_THRESHOLD_SQUARED);
    let mouse_scroll = input
        .mouse_scroll
        .as_ref()
        .is_some_and(|scroll| scroll.delta != Vec2::ZERO);

    if keyboard || mouse_button || mouse_motion || mouse_scroll {
        activity.frame.push(InputDevice::KeyboardMouse);
    }

    activity
        .pads
        .retain(|entity, _| input.gamepads.contains(*entity));
    if let Some(events) = &mut input.gamepad_events {
        for event in events.read() {
            let (entity, control, value, pressed) = match event {
                GamepadEvent::Axis(event) => (event.entity, event.axis.into(), event.value, false),
                GamepadEvent::Button(event) => (
                    event.entity,
                    event.button.into(),
                    event.value,
                    event.state.is_pressed(),
                ),
                GamepadEvent::Connection(event) => {
                    if event.disconnected() {
                        activity.pads.remove(&event.gamepad);
                    }
                    continue;
                }
            };
            if input.gamepads.contains(entity)
                && activity
                    .pads
                    .entry(entity)
                    .or_default()
                    .entry(control)
                    .or_default()
                    .update(value, pressed)
            {
                activity.frame.push(InputDevice::Gamepad(entity));
            }
        }
    }

    let mut touch_active = false;
    if let Some(events) = &mut input.touch {
        for event in events.read() {
            match event.phase {
                TouchPhase::Started => {
                    activity.touches.insert(event.id, event.position);
                    touch_active = true;
                }
                TouchPhase::Moved => {
                    if let Some(position) = activity.touches.get_mut(&event.id)
                        && position.distance_squared(event.position) >= MOTION_THRESHOLD_SQUARED
                    {
                        *position = event.position;
                        touch_active = true;
                    }
                }
                TouchPhase::Ended | TouchPhase::Canceled => {
                    activity.touches.remove(&event.id);
                }
            }
        }
    }

    if touch_active {
        activity.frame.push(InputDevice::Touch);
    }

    let connected = |device: InputDevice| match device {
        InputDevice::Gamepad(entity) => input.gamepads.contains(entity),
        _ => true,
    };
    let shared = activity
        .frame
        .last()
        .copied()
        .or_else(|| last.get().filter(|&device| connected(device)));
    if last.shared != shared {
        last.shared = shared;
    }

    activity.players.clear();
    for (&player, source) in &players {
        let source = source.copied().unwrap_or_default();
        let accepts = |device| match device {
            InputDevice::KeyboardMouse => source.keyboard_mouse,
            InputDevice::Touch => source.touch,
            InputDevice::Gamepad(entity) => source.gamepads.includes(entity),
        };
        let candidate = activity
            .frame
            .iter()
            .copied()
            .enumerate()
            .rev()
            .find(|&(_, device)| accepts(device))
            .map(|(order, device)| (order + 1, device))
            .or_else(|| {
                last.for_player(player)
                    .filter(|&device| accepts(device) && connected(device))
                    .map(|device| (0, device))
            });

        // Entities with one index share a player's history, including across action maps.
        if let Some(candidate) = candidate {
            activity
                .players
                .entry(player.0)
                .and_modify(|chosen| {
                    if candidate.0 > chosen.0 {
                        *chosen = candidate;
                    }
                })
                .or_insert(candidate);
        }
    }

    if activity.players.len() != last.players.len()
        || activity
            .players
            .iter()
            .any(|(player, &(_, device))| last.players.get(player) != Some(&device))
    {
        last.players.clear();
        last.players.extend(
            activity
                .players
                .iter()
                .map(|(&player, &(_, device))| (player, device)),
        );
    }
}
