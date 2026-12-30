use bevy::{
    input::{
        ButtonState, InputPlugin,
        gamepad::{RawGamepadAxisChangedEvent, RawGamepadButtonChangedEvent, RawGamepadEvent},
        keyboard::{Key, KeyboardInput},
        mouse::{MouseButtonInput, MouseMotion, MouseScrollUnit, MouseWheel},
        touch::{TouchInput, TouchPhase},
    },
    prelude::*,
};
use inlet::{
    AutoAssignGamepad, BevyButtonKind, BevyInputKind, GamepadSelection, InputBindings, InputDevice,
    InputDeviceKind, InputFrame, InputManagementPlugin, InputPlayback, InputScript, InputSource,
    LastInputDevice, PlaybackRepeat, PlayerIndex, TouchAxis, TriggerValue, VirtualInput,
    axis::AxisBinding,
    button::{ButtonBinding, ButtonChord, ButtonCombo},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Action {
    Jump,
    Look,
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        InputPlugin,
        InputManagementPlugin::<Action>::new(),
    ));
    app
}

fn last(app: &App) -> Option<InputDevice> {
    app.world().resource::<LastInputDevice>().get()
}

fn keyboard(app: &mut App, repeat: bool) {
    app.world_mut().write_message(KeyboardInput {
        key_code: KeyCode::Space,
        logical_key: Key::Space,
        state: ButtonState::Pressed,
        text: None,
        repeat,
        window: Entity::PLACEHOLDER,
    });
}

fn button(app: &mut App, pad: Entity, button: GamepadButton, value: f32) {
    app.world_mut()
        .write_message(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(
            pad, button, value,
        )));
}

fn axis(app: &mut App, pad: Entity, value: f32) {
    app.world_mut()
        .write_message(RawGamepadEvent::Axis(RawGamepadAxisChangedEvent::new(
            pad,
            GamepadAxis::LeftStickX,
            value,
        )));
}

fn touch(app: &mut App, phase: TouchPhase, x: f32) {
    app.world_mut().write_message(TouchInput {
        id: 1,
        window: Entity::PLACEHOLDER,
        phase,
        position: Vec2::new(x, 20.0),
        force: None,
    });
}

#[test]
fn resource_changes_only_for_a_new_family_or_gamepad() {
    #[derive(Default, Resource)]
    struct Changes(Vec<Option<InputDevice>>);

    let mut app = app();
    app.init_resource::<Changes>().add_systems(
        Update,
        |last: Res<LastInputDevice>, mut changes: ResMut<Changes>| {
            if last.is_changed() {
                changes.0.push(last.get());
            }
        },
    );
    let first = app.world_mut().spawn(Gamepad::default()).id();
    let second = app.world_mut().spawn(Gamepad::default()).id();
    app.update();

    keyboard(&mut app, false);
    app.update();
    app.world_mut().write_message(MouseButtonInput {
        button: MouseButton::Left,
        state: ButtonState::Pressed,
        window: Entity::PLACEHOLDER,
    });
    app.update();
    button(&mut app, first, GamepadButton::South, 1.0);
    app.update();
    button(&mut app, first, GamepadButton::East, 1.0);
    keyboard(&mut app, true);
    app.update();

    button(&mut app, second, GamepadButton::South, 1.0);
    app.update();
    button(&mut app, second, GamepadButton::South, 0.0);
    app.update();
    assert_eq!(last(&app), Some(InputDevice::Gamepad(second)));

    touch(&mut app, TouchPhase::Started, 12.0);
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<Changes>().0,
        [
            None,
            Some(InputDevice::KeyboardMouse),
            Some(InputDevice::Gamepad(first)),
            Some(InputDevice::Gamepad(second)),
            Some(InputDevice::Touch),
        ],
    );
}

#[test]
fn analog_activity_requires_real_movement_and_can_rearm_after_neutral() {
    let mut app = app();
    let pad = app.world_mut().spawn(Gamepad::default()).id();
    keyboard(&mut app, false);
    axis(&mut app, pad, 0.20);
    app.update();
    assert_eq!(last(&app), Some(InputDevice::KeyboardMouse));

    axis(&mut app, pad, -0.65);
    app.update();
    assert_eq!(last(&app), Some(InputDevice::Gamepad(pad)));
    app.world_mut().write_message(MouseMotion {
        delta: Vec2::new(1.0, 0.5),
    });
    app.update();
    assert_eq!(last(&app), Some(InputDevice::Gamepad(pad)));

    app.world_mut().write_message(MouseMotion {
        delta: Vec2::new(3.0, 0.0),
    });
    app.update();
    assert_eq!(last(&app), Some(InputDevice::KeyboardMouse));
    for value in [-0.7, -0.4, -0.20] {
        axis(&mut app, pad, value);
        app.update();
        assert_eq!(last(&app), Some(InputDevice::KeyboardMouse));
    }
    axis(&mut app, pad, -0.65);
    app.update();
    assert_eq!(last(&app), Some(InputDevice::Gamepad(pad)));

    app.world_mut().write_message(MouseWheel {
        unit: MouseScrollUnit::Line,
        x: 0.0,
        y: 1.0,
        window: Entity::PLACEHOLDER,
        phase: TouchPhase::Moved,
    });
    app.update();
    assert_eq!(last(&app), Some(InputDevice::KeyboardMouse));
    axis(&mut app, pad, 0.7);
    app.update();
    assert_eq!(last(&app), Some(InputDevice::Gamepad(pad)));
}

#[test]
fn same_frame_gamepad_events_keep_their_order_and_disconnect_clears_the_resource() {
    let mut app = app();
    let first = app.world_mut().spawn(Gamepad::default()).id();
    let second = app.world_mut().spawn(Gamepad::default()).id();
    button(&mut app, second, GamepadButton::South, 1.0);
    button(&mut app, first, GamepadButton::South, 1.0);
    app.update();
    assert_eq!(last(&app), Some(InputDevice::Gamepad(first)));

    app.world_mut().entity_mut(second).remove::<Gamepad>();
    app.update();
    assert_eq!(last(&app), Some(InputDevice::Gamepad(first)));
    app.world_mut().entity_mut(first).remove::<Gamepad>();
    app.update();
    assert_eq!(last(&app), None);
}

#[test]
fn touch_motion_switches_devices_and_a_short_tap_is_recognized() {
    let mut app = app();
    touch(&mut app, TouchPhase::Started, 12.0);
    touch(&mut app, TouchPhase::Ended, 12.0);
    app.update();
    assert_eq!(last(&app), Some(InputDevice::Touch));

    touch(&mut app, TouchPhase::Started, 12.0);
    app.update();
    keyboard(&mut app, false);
    app.update();
    touch(&mut app, TouchPhase::Moved, 13.0);
    app.update();
    assert_eq!(last(&app), Some(InputDevice::KeyboardMouse));
    touch(&mut app, TouchPhase::Moved, 15.0);
    app.update();
    assert_eq!(last(&app), Some(InputDevice::Touch));
    keyboard(&mut app, false);
    app.update();
    assert_eq!(last(&app), Some(InputDevice::KeyboardMouse));
    app.update();
    assert_eq!(last(&app), Some(InputDevice::KeyboardMouse));
}

#[test]
fn simulated_actions_do_not_choose_glyphs_and_headless_apps_still_run() {
    let run = |app: &mut App| {
        let make_map =
            || InputBindings::new().with_action_binding(Action::Jump, GamepadButton::South.into());
        let mut virtual_input = VirtualInput::default();
        virtual_input.press(GamepadButton::South);
        let virtual_player = app.world_mut().spawn((make_map(), virtual_input)).id();
        let mut injected = make_map();
        assert!(injected.tap(&Action::Jump));
        let injected_player = app.world_mut().spawn(injected).id();
        let playback = InputPlayback::new(
            InputScript {
                frames: vec![InputFrame {
                    delta: std::time::Duration::from_millis(16),
                    actions: vec![(Action::Jump, TriggerValue::Pressed(true))],
                }],
            },
            PlaybackRepeat::Once,
        );
        let replay_player = app.world_mut().spawn((make_map(), playback)).id();
        app.update();
        for player in [virtual_player, injected_player, replay_player] {
            assert!(
                app.world()
                    .get::<InputBindings<Action>>(player)
                    .unwrap()
                    .just_pressed(&Action::Jump)
            );
            let index = *app.world().get::<PlayerIndex>(player).unwrap();
            assert_eq!(
                app.world().resource::<LastInputDevice>().for_player(index),
                None
            );
        }
    };

    let mut with_input = app();
    keyboard(&mut with_input, false);
    with_input.update();
    run(&mut with_input);
    assert_eq!(last(&with_input), Some(InputDevice::KeyboardMouse));

    let mut headless = App::new();
    headless.add_plugins((MinimalPlugins, InputManagementPlugin::<Action>::new()));
    run(&mut headless);
    assert_eq!(last(&headless), None);
}

#[test]
fn device_filter_preserves_binding_order_and_uses_current_bindings() {
    let touch = BevyInputKind::Button(BevyButtonKind::Touch);
    let mut map = InputBindings::new()
        .with_action_binding(
            Action::Jump,
            vec![
                KeyCode::Space.into(),
                GamepadButton::South.into(),
                touch.clone().into(),
                ButtonChord::new(vec![
                    KeyCode::ControlLeft.into(),
                    GamepadButton::West.into(),
                ])
                .into(),
                ButtonCombo::new(vec![KeyCode::KeyJ.into(), KeyCode::KeyJ.into()]).into(),
            ]
            .into(),
        )
        .with_value_binding(
            Action::Look,
            vec![
                AxisBinding::mouse_x_motion(),
                AxisBinding::gamepad_left_trigger(),
                AxisBinding::touch(TouchAxis::MotionX),
            ]
            .into(),
        );
    let keyboard = InputDevice::KeyboardMouse.kind();
    let gamepad = InputDevice::Gamepad(Entity::PLACEHOLDER).kind();
    let touchscreen = InputDevice::Touch.kind();
    assert_eq!(
        map.input_kinds_for_device(&Action::Jump, keyboard)
            .collect::<Vec<_>>(),
        [
            KeyCode::Space,
            KeyCode::ControlLeft,
            KeyCode::KeyJ,
            KeyCode::KeyJ
        ]
        .map(BevyInputKind::from),
    );
    assert_eq!(
        map.input_kinds_for_device(&Action::Jump, gamepad)
            .collect::<Vec<_>>(),
        [GamepadButton::South, GamepadButton::West].map(BevyInputKind::from),
    );
    assert_eq!(
        map.input_kinds_for_device(&Action::Jump, touchscreen)
            .collect::<Vec<_>>(),
        [touch]
    );
    assert_eq!(
        map.input_kinds_for_device(&Action::Look, gamepad)
            .collect::<Vec<_>>(),
        [BevyInputKind::from(GamepadAxis::LeftZ)],
    );
    assert_eq!(
        map.input_kinds_for_device(&Action::Look, touchscreen)
            .collect::<Vec<_>>(),
        [BevyInputKind::from(TouchAxis::MotionX)],
    );
    map.register_action_binding(Action::Jump, ButtonBinding::from(MouseButton::Right).into());
    assert_eq!(
        map.input_kinds_for_device(&Action::Jump, InputDeviceKind::KeyboardMouse)
            .collect::<Vec<_>>(),
        [MouseButton::Right.into()],
    );
    assert!(
        map.input_kinds_for_device(&Action::Jump, gamepad)
            .next()
            .is_none()
    );
    map.remove_binding(&Action::Look);
    assert!(
        map.input_kinds_for_device(&Action::Look, gamepad)
            .next()
            .is_none()
    );
}

fn for_player(app: &App, player: usize) -> Option<InputDevice> {
    app.world()
        .resource::<LastInputDevice>()
        .for_player(PlayerIndex(player))
}

fn gamepad_only(selection: GamepadSelection) -> InputSource {
    InputSource {
        gamepads: selection,
        ..InputSource::VIRTUAL_ONLY
    }
}

#[test]
fn each_player_only_tracks_input_from_their_enabled_devices() {
    let mut app = app();
    let first_pad = app.world_mut().spawn(Gamepad::default()).id();
    let second_pad = app.world_mut().spawn(Gamepad::default()).id();
    let map = || InputBindings::new().with_action_binding(Action::Jump, KeyCode::Space.into());
    app.world_mut().spawn((
        PlayerIndex(0),
        InputSource {
            keyboard_mouse: true,
            ..InputSource::VIRTUAL_ONLY
        },
        map(),
    ));
    app.world_mut().spawn((
        PlayerIndex(1),
        gamepad_only(GamepadSelection::One(first_pad)),
        map(),
    ));
    app.world_mut().spawn((
        PlayerIndex(2),
        gamepad_only(GamepadSelection::One(second_pad)),
        map(),
    ));
    app.world_mut().spawn((
        PlayerIndex(3),
        InputSource {
            touch: true,
            ..InputSource::VIRTUAL_ONLY
        },
        map(),
    ));

    // Shared prompts pick the last pad, while each player can use their own
    // valid device even when another family wins the shared prompt.
    keyboard(&mut app, false);
    button(&mut app, first_pad, GamepadButton::South, 1.0);
    button(&mut app, second_pad, GamepadButton::South, 1.0);
    app.update();
    assert_eq!(last(&app), Some(InputDevice::Gamepad(second_pad)));
    assert_eq!(for_player(&app, 0), Some(InputDevice::KeyboardMouse));
    assert_eq!(for_player(&app, 1), Some(InputDevice::Gamepad(first_pad)));
    assert_eq!(for_player(&app, 2), Some(InputDevice::Gamepad(second_pad)));
    assert_eq!(for_player(&app, 3), None);

    touch(&mut app, TouchPhase::Started, 12.0);
    app.update();
    assert_eq!(last(&app), Some(InputDevice::Touch));
    assert_eq!(for_player(&app, 0), Some(InputDevice::KeyboardMouse));
    assert_eq!(for_player(&app, 1), Some(InputDevice::Gamepad(first_pad)));
    assert_eq!(for_player(&app, 2), Some(InputDevice::Gamepad(second_pad)));
    assert_eq!(for_player(&app, 3), Some(InputDevice::Touch));
}

#[test]
fn shared_player_index_uses_all_its_sources_and_discards_unavailable_devices() {
    let mut app = app();
    let pad = app.world_mut().spawn(Gamepad::default()).id();
    let desktop = app.world_mut().spawn(PlayerIndex(4)).id();
    let gamepad = app
        .world_mut()
        .spawn((PlayerIndex(4), gamepad_only(GamepadSelection::One(pad))))
        .id();
    app.world_mut()
        .spawn((PlayerIndex(8), gamepad_only(GamepadSelection::All)));

    keyboard(&mut app, false);
    app.update();
    assert_eq!(for_player(&app, 4), Some(InputDevice::KeyboardMouse));
    assert_eq!(for_player(&app, 8), None);

    // Replace the default source with fixed keyboard ownership so the gamepad
    // contribution must come from the second entity with the same index.
    app.world_mut().entity_mut(desktop).insert(InputSource {
        keyboard_mouse: true,
        ..InputSource::VIRTUAL_ONLY
    });
    keyboard(&mut app, false);
    button(&mut app, pad, GamepadButton::South, 1.0);
    app.update();
    assert_eq!(for_player(&app, 4), Some(InputDevice::Gamepad(pad)));
    assert_eq!(for_player(&app, 8), Some(InputDevice::Gamepad(pad)));

    app.world_mut().entity_mut(gamepad).despawn();
    app.update();
    assert_eq!(for_player(&app, 4), None);
    assert_eq!(for_player(&app, 8), Some(InputDevice::Gamepad(pad)));

    keyboard(&mut app, false);
    app.update();
    assert_eq!(for_player(&app, 4), Some(InputDevice::KeyboardMouse));
    app.world_mut().entity_mut(desktop).despawn();
    app.update();
    assert_eq!(for_player(&app, 4), None);
}

#[test]
fn automatic_gamepad_reassignment_applies_before_device_tracking() {
    let mut app = app();
    let first = app.world_mut().spawn(Gamepad::default()).id();
    let player = app
        .world_mut()
        .spawn((
            PlayerIndex(0),
            AutoAssignGamepad,
            gamepad_only(GamepadSelection::None),
        ))
        .id();
    button(&mut app, first, GamepadButton::South, 1.0);
    app.update();
    assert_eq!(for_player(&app, 0), Some(InputDevice::Gamepad(first)));

    app.world_mut().entity_mut(first).remove::<Gamepad>();
    let replacement = app.world_mut().spawn(Gamepad::default()).id();
    button(&mut app, replacement, GamepadButton::South, 1.0);
    app.update();
    assert_eq!(
        app.world().get::<InputSource>(player).unwrap().gamepads,
        GamepadSelection::One(replacement),
    );
    assert_eq!(for_player(&app, 0), Some(InputDevice::Gamepad(replacement)));
}
