//! Optional correction for unmapped Xbox pads.

use bevy::prelude::{App, Plugin};

#[cfg(target_os = "linux")]
use bevy::{
    app::PreUpdate,
    ecs::message::MessageMutator,
    input::{
        InputSystems,
        gamepad::{
            GamepadAxis, GamepadButton, GamepadConnection, GamepadConnectionEvent,
            RawGamepadButtonChangedEvent, RawGamepadEvent, gamepad_event_processing_system,
        },
    },
    platform::collections::HashSet,
    prelude::{Entity, IntoScheduleConfigs, MessageReader, Res, ResMut, Resource},
};

/// Corrects X/Y and trigger input for Linux Xbox pads using gilrs driver fallback.
///
/// Add this plugin alongside Bevy's input and gamepad backend plugins.
/// Pads with a gilrs mapping continue to use that mapping. Trigger axes on
/// affected pads become standard `LeftTrigger2` and `RightTrigger2` button
/// inputs with analog values in `0.0..=1.0`. The plugin is inert outside Linux.
pub struct XboxPadPlugin;

impl Plugin for XboxPadPlugin {
    fn build(&self, _app: &mut App) {
        #[cfg(target_os = "linux")]
        _app.add_message::<GamepadConnectionEvent>()
            .add_message::<RawGamepadEvent>()
            .init_resource::<Unmapped>()
            .add_systems(
                PreUpdate,
                (find, correct)
                    .chain()
                    .in_set(InputSystems)
                    .before(gamepad_event_processing_system),
            );
    }
}

/// The connected gamepads whose events have to be corrected.
#[cfg(target_os = "linux")]
#[derive(Resource, Default)]
struct Unmapped(HashSet<Entity>);

#[cfg(target_os = "linux")]
fn find(mut events: MessageReader<GamepadConnectionEvent>, mut unmapped: ResMut<Unmapped>) {
    let mut gilrs = None;
    for event in events.read() {
        unmapped.0.remove(&event.gamepad);
        if let GamepadConnection::Connected {
            name,
            vendor_id,
            product_id,
        } = &event.connection
            && is_xbox(name, *vendor_id, *product_id)
            && gilrs
                .get_or_insert_with(|| {
                    gilrs::GilrsBuilder::new()
                        .with_force_feedback(false)
                        .build()
                        .ok()
                })
                .as_ref()
                .is_some_and(|gilrs| has_no_mapping(gilrs, name, *vendor_id, *product_id))
        {
            unmapped.0.insert(event.gamepad);
        }
    }
}

/// Whether it is by Microsoft, or one that Linux's driver for Xbox gamepads runs.
#[cfg(target_os = "linux")]
fn is_xbox(name: &str, vendor: Option<u16>, product: Option<u16>) -> bool {
    let name = name.to_ascii_lowercase();
    (vendor, product) == (Some(0x045e), Some(0x0b00))
        || name.contains("xbox")
        || name.contains("x-box")
}

/// Whether `gilrs` goes by the names that Linux gives the buttons. Bevy does not pass that on, so this asks
/// `gilrs` again, once for each gamepad that is connected.
#[cfg(target_os = "linux")]
fn has_no_mapping(
    gilrs: &gilrs::Gilrs,
    name: &str,
    vendor: Option<u16>,
    product: Option<u16>,
) -> bool {
    let mut matches = gilrs
        .gamepads()
        .filter(|(_, pad)| {
            (pad.name(), pad.vendor_id(), pad.product_id()) == (name, vendor, product)
        })
        .peekable();
    matches.peek().is_some()
        && matches.all(|(_, pad)| {
            pad.mapping_source() == gilrs::MappingSource::Driver
            // Some Bluetooth drivers put the right stick on the fallback trigger axes.
            && pad.axis_code(gilrs::Axis::RightStickX).is_some()
        })
}

#[cfg(target_os = "linux")]
fn correct(mut events: MessageMutator<RawGamepadEvent>, unmapped: Res<Unmapped>) {
    for event in events.read() {
        let pad = match event {
            RawGamepadEvent::Button(e) => e.gamepad,
            RawGamepadEvent::Axis(e) => e.gamepad,
            RawGamepadEvent::Connection(_) => continue,
        };
        if unmapped.0.contains(&pad) {
            correct_event(event);
        }
    }
}

#[cfg(target_os = "linux")]
fn correct_event(event: &mut RawGamepadEvent) {
    match event {
        RawGamepadEvent::Button(e) => {
            e.button = match e.button {
                GamepadButton::North => GamepadButton::West,
                GamepadButton::West => GamepadButton::North,
                other => other,
            };
        }
        RawGamepadEvent::Axis(e) => {
            let button = match e.axis {
                GamepadAxis::LeftZ => GamepadButton::LeftTrigger2,
                GamepadAxis::RightZ => GamepadButton::RightTrigger2,
                _ => return,
            };
            // An axis goes from -1 to 1, and a button from 0 to 1.
            let pressed = f32::midpoint(e.value, 1.0).clamp(0.0, 1.0);
            *event = RawGamepadButtonChangedEvent::new(e.gamepad, button, pressed).into();
        }
        RawGamepadEvent::Connection(_) => {}
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use bevy::input::{
        InputPlugin,
        gamepad::{Gamepad, RawGamepadAxisChangedEvent},
    };
    use bevy::prelude::MinimalPlugins;

    use super::*;

    #[test]
    fn only_xbox_gamepads_are_looked_at() {
        assert!(is_xbox("Controller", Some(0x045e), Some(0x0b00)));
        assert!(is_xbox("Generic X-Box pad", Some(0x1234), None));
        assert!(!is_xbox(
            "DualSense Wireless Controller",
            Some(0x054c),
            None
        ));
        assert!(!is_xbox("Microsoft SideWinder", Some(0x045e), None));
    }

    #[test]
    fn x_y_and_the_triggers_of_an_unknown_gamepad_are_put_right() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, XboxPadPlugin));
        let known = app.world_mut().spawn(Gamepad::default()).id();
        let unknown = app.world_mut().spawn(Gamepad::default()).id();
        app.world_mut().resource_mut::<Unmapped>().0.insert(unknown);
        for pad in [known, unknown] {
            let world = app.world_mut();
            // What Linux says when Y is pressed, and the left trigger.
            let y = RawGamepadButtonChangedEvent::new(pad, GamepadButton::West, 1.0);
            world.write_message(RawGamepadEvent::from(y));
            let trigger = RawGamepadAxisChangedEvent::new(pad, GamepadAxis::LeftZ, 1.0);
            world.write_message(RawGamepadEvent::from(trigger));
        }
        app.update();
        let pressed = |pad, button| app.world().get::<Gamepad>(pad).unwrap().pressed(button);
        assert!(pressed(unknown, GamepadButton::North));
        assert!(!pressed(unknown, GamepadButton::West));
        assert!(pressed(unknown, GamepadButton::LeftTrigger2));
        assert!(pressed(known, GamepadButton::West));
        assert!(!pressed(known, GamepadButton::LeftTrigger2));
    }
}
