use bevy::{
    ecs::system::SystemParam,
    input::{
        ButtonInput,
        gamepad::Gamepad,
        keyboard::Key,
        mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
        touch::Touches,
    },
    platform::collections::HashMap,
    prelude::{
        Component, Entity, KeyCode, MouseButton, Query, Reflect, Res, ResMut, Resource, Vec2,
    },
};

use crate::{BevyAxisKind, BevyButtonKind, BevyInputKind, InputValue, axis::MouseAxis};

/// Physical gamepads available to an input map.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GamepadSelection {
    /// Every connected gamepad. Suitable for a single-player menu.
    #[default]
    All,
    /// The gamepad component on one Bevy entity, for an assigned player.
    One(Entity),
    /// Ignore gamepads, such as on a keyboard-only player.
    None,
}

impl GamepadSelection {
    pub(crate) fn includes(self, entity: Entity) -> bool {
        match self {
            Self::All => true,
            Self::One(selected) => selected == entity,
            Self::None => false,
        }
    }
}

/// Devices available to every input map on this entity.
///
/// Maps use [`Self::default`] when this component is absent. Set one on each
/// local co-op player to give each map a specific controller or keyboard.
/// These permissions also apply to [`crate::InputCapture::begin_for`] and
/// per-player [`crate::LastInputDevice`] tracking.
#[derive(Clone, Copy, Component, Debug)]
pub struct InputSource {
    pub keyboard_mouse: bool,
    pub touch: bool,
    pub gamepads: GamepadSelection,
    pub virtual_input: bool,
}

impl Default for InputSource {
    fn default() -> Self {
        Self {
            keyboard_mouse: true,
            touch: true,
            gamepads: GamepadSelection::All,
            virtual_input: true,
        }
    }
}

impl InputSource {
    /// Reads virtual devices only.
    pub const VIRTUAL_ONLY: Self = Self {
        keyboard_mouse: false,
        touch: false,
        gamepads: GamepadSelection::None,
        virtual_input: true,
    };
}

/// Raw logical-pixel coordinates and motion for the active touch with the lowest ID.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum TouchAxis {
    PositionX,
    PositionY,
    MotionX,
    MotionY,
}

/// Device-level input for an entity. Virtual buttons merge by OR, and nonzero
/// virtual axes take precedence over the corresponding physical axis.
#[derive(Component, Debug, Default)]
pub struct VirtualInput(HashMap<BevyInputKind, InputValue>);

impl VirtualInput {
    pub fn press(&mut self, button: impl Into<BevyButtonKind>) {
        self.0
            .insert(BevyInputKind::Button(button.into()), true.into());
    }

    pub fn release(&mut self, button: impl Into<BevyButtonKind>) {
        self.0.remove(&BevyInputKind::Button(button.into()));
    }

    pub fn set_axis(&mut self, axis: impl Into<BevyAxisKind>, value: f32) {
        let kind = BevyInputKind::Axis(axis.into());
        if crate::value_to_press(value) {
            self.0.insert(kind, value.into());
        } else {
            self.0.remove(&kind);
        }
    }

    pub(crate) fn kinds(&self) -> impl Iterator<Item = BevyInputKind> + '_ {
        self.0.keys().cloned()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

#[derive(Default, Resource)]
pub(crate) struct TouchFrame {
    id: Option<u64>,
    position: Vec2,
    motion: Vec2,
}

pub(crate) fn sample_touch(touches: Option<Res<Touches>>, mut frame: ResMut<TouchFrame>) {
    let touch = touches
        .as_deref()
        .and_then(|touches| touches.iter().min_by_key(|touch| touch.id()));
    if let Some(touch) = touch {
        let motion = if frame.id == Some(touch.id()) {
            touch.position() - frame.position
        } else {
            Vec2::ZERO
        };
        *frame = TouchFrame {
            id: Some(touch.id()),
            position: touch.position(),
            motion,
        };
    } else {
        *frame = TouchFrame::default();
    }
}

#[derive(SystemParam)]
pub(crate) struct Devices<'w, 's> {
    pub(crate) gamepads: Query<'w, 's, (Entity, &'static Gamepad)>,
    pub(crate) keyboard: Option<Res<'w, ButtonInput<KeyCode>>>,
    pub(crate) logical: Option<Res<'w, ButtonInput<Key>>>,
    pub(crate) mouse: Option<Res<'w, ButtonInput<MouseButton>>>,
    touches: Res<'w, TouchFrame>,
    pub(crate) motion: Option<Res<'w, AccumulatedMouseMotion>>,
    pub(crate) scroll: Option<Res<'w, AccumulatedMouseScroll>>,
}

impl Devices<'_, '_> {
    pub(crate) fn read(
        &self,
        kind: BevyInputKind,
        source: InputSource,
        virtual_input: Option<&VirtualInput>,
    ) -> InputValue {
        if source.virtual_input
            && let Some(value) = virtual_input.and_then(|input| input.0.get(&kind))
        {
            return *value;
        }
        let gamepads = || {
            self.gamepads
                .iter()
                .filter_map(|(entity, pad)| source.gamepads.includes(entity).then_some(pad))
        };
        match kind {
            BevyInputKind::Button(kind) => InputValue::Pressed(match kind {
                BevyButtonKind::KeyCode(key) => {
                    source.keyboard_mouse
                        && self
                            .keyboard
                            .as_ref()
                            .is_some_and(|input| input.pressed(key))
                }
                BevyButtonKind::Key(key) => {
                    source.keyboard_mouse
                        && self
                            .logical
                            .as_ref()
                            .is_some_and(|input| input.pressed(key))
                }
                BevyButtonKind::MouseButton(button) => {
                    source.keyboard_mouse
                        && self
                            .mouse
                            .as_ref()
                            .is_some_and(|input| input.pressed(button))
                }
                BevyButtonKind::GamepadButton(button) => gamepads().any(|pad| pad.pressed(button)),
                BevyButtonKind::Touch => source.touch && self.touches.id.is_some(),
            }),
            BevyInputKind::Axis(kind) => InputValue::Value(match kind {
                BevyAxisKind::MouseAxis(axis) if source.keyboard_mouse => match axis {
                    MouseAxis::MotionX => self.motion.as_ref().map_or(0.0, |value| value.delta.x),
                    MouseAxis::MotionY => self.motion.as_ref().map_or(0.0, |value| value.delta.y),
                    MouseAxis::ScrollX => self.scroll.as_ref().map_or(0.0, |value| value.delta.x),
                    MouseAxis::ScrollY => self.scroll.as_ref().map_or(0.0, |value| value.delta.y),
                },
                BevyAxisKind::MouseAxis(_) => 0.0,
                BevyAxisKind::TouchAxis(axis) if source.touch => match axis {
                    TouchAxis::PositionX => self.touches.position.x,
                    TouchAxis::PositionY => self.touches.position.y,
                    TouchAxis::MotionX => self.touches.motion.x,
                    TouchAxis::MotionY => self.touches.motion.y,
                },
                BevyAxisKind::TouchAxis(_) => 0.0,
                BevyAxisKind::GamepadAxis(axis) => {
                    average(gamepads().filter_map(|pad| pad.get(axis)))
                }
                BevyAxisKind::GamepadButton(button) => {
                    average(gamepads().filter_map(|pad| pad.get(button)))
                }
            }),
        }
    }
}

fn average(values: impl Iterator<Item = f32>) -> f32 {
    let (sum, count) = values
        .filter(|value| crate::value_to_press(*value))
        .fold((0.0, 0_usize), |(sum, count), value| {
            (sum + value, count + 1)
        });
    sum / count.max(1) as f32
}

/// Opts a player entity into assigning available gamepads by ascending player index.
///
/// An assigned controller stays with the slot while connected. On disconnect
/// Inlet emits [`InletDeviceLost`] and can assign another available controller.
#[derive(Component, Debug, Default)]
#[require(InputSource = InputSource { gamepads: GamepadSelection::None, ..InputSource::default() })]
pub struct AutoAssignGamepad;

/// An explicitly assigned gamepad is no longer connected.
#[derive(bevy::prelude::Message, Debug)]
pub struct InletDeviceLost {
    pub entity: Entity,
    pub player: Option<crate::PlayerIndex>,
    pub gamepad: Entity,
}

type DeviceOwners<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut InputSource,
        Option<&'static crate::PlayerIndex>,
        bevy::ecs::query::Has<AutoAssignGamepad>,
    ),
>;

pub(crate) fn assign_gamepads(
    devices: Devices,
    mut sources: DeviceOwners,
    mut lost: bevy::prelude::MessageWriter<InletDeviceLost>,
    mut waiting: bevy::prelude::Local<Vec<(usize, Entity)>>,
    mut available: bevy::prelude::Local<Vec<Entity>>,
) {
    waiting.clear();
    available.clear();
    available.extend(devices.gamepads.iter().map(|(entity, _)| entity));
    for (entity, mut source, index, auto_assign) in &mut sources {
        if let GamepadSelection::One(gamepad) = source.gamepads {
            if devices.gamepads.contains(gamepad) {
                available.retain(|&candidate| candidate != gamepad);
                continue;
            }
            source.gamepads = GamepadSelection::None;
            lost.write(InletDeviceLost {
                entity,
                player: index.copied(),
                gamepad,
            });
        }
        if auto_assign && let Some(index) = index {
            waiting.push((index.0, entity));
        }
    }
    waiting.sort_unstable();
    available.sort_unstable();
    for ((_, entity), gamepad) in waiting.drain(..).zip(available.drain(..)) {
        if let Ok((_, mut source, _, _)) = sources.get_mut(entity) {
            source.gamepads = GamepadSelection::One(gamepad);
        }
    }
}
