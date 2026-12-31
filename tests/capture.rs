use bevy::{
    input::{
        InputPlugin,
        gamepad::{RawGamepadAxisChangedEvent, RawGamepadButtonChangedEvent, RawGamepadEvent},
        mouse::{MouseMotion, MouseScrollUnit, MouseWheel},
        touch::TouchPhase,
    },
    prelude::*,
};
use inlet::{
    BevyAxisKind, CaptureForm, CaptureOptions, CaptureResult, CapturedBinding, InputBindings,
    InputCapture, InputDeviceKind, InputManagementPlugin,
    axis::MouseAxis,
    button::{AxisPress, BevyAxisButton, StickDirection},
};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        InputPlugin,
        InputManagementPlugin::<u8>::new(),
    ));
    app
}

fn begin(app: &mut App, form: CaptureForm) {
    app.world_mut()
        .resource_mut::<InputCapture>()
        .begin_with(CaptureOptions {
            form,
            axis_threshold: 0.55,
            ..CaptureOptions::default()
        });
    app.update();
}

fn trigger(app: &mut App, pad: Entity, value: f32) {
    app.world_mut()
        .write_message(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(
            pad,
            GamepadButton::LeftTrigger2,
            value,
        )));
    app.update();
}

fn axis(app: &mut App, pad: Entity, axis: GamepadAxis, value: f32) {
    app.world_mut()
        .write_message(RawGamepadEvent::Axis(RawGamepadAxisChangedEvent::new(
            pad, axis, value,
        )));
    app.update();
}

fn taken(app: &mut App) -> Option<CaptureResult> {
    app.world_mut().resource_mut::<InputCapture>().take_result()
}

#[test]
fn slow_and_fast_triggers_wait_for_the_digital_press_in_every_form() {
    for form in [CaptureForm::Button, CaptureForm::Axis, CaptureForm::Either] {
        for slow in [true, false] {
            let mut app = app();
            let pad = app.world_mut().spawn(Gamepad::default()).id();
            begin(&mut app, form);
            if slow {
                for value in [0.35, 0.60, 0.72, 0.0, 0.65] {
                    trigger(&mut app, pad, value);
                    assert_eq!(taken(&mut app), None);
                    assert!(app.world().resource::<InputCapture>().is_waiting());
                }
            }
            trigger(&mut app, pad, 0.9);
            let binding = if form == CaptureForm::Axis {
                CapturedBinding::Axis(BevyAxisKind::GamepadButton(GamepadButton::LeftTrigger2))
            } else {
                CapturedBinding::Button(GamepadButton::LeftTrigger2.into())
            };
            assert_eq!(
                taken(&mut app),
                Some(CaptureResult::Captured {
                    binding,
                    gamepad: Some(pad)
                })
            );
            trigger(&mut app, pad, 1.0);
            assert_eq!(taken(&mut app), None);
        }
    }
}

#[test]
fn stick_capture_keeps_the_direction_and_digital_threshold() {
    for (value, direction) in [
        (0.8, StickDirection::Positive),
        (-0.8, StickDirection::Negative),
    ] {
        let mut app = app();
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        begin(&mut app, CaptureForm::Button);
        axis(&mut app, pad, GamepadAxis::LeftStickY, value);
        assert_eq!(
            taken(&mut app),
            Some(CaptureResult::Captured {
                binding: CapturedBinding::Button(
                    BevyAxisButton::stick_as_dpad(GamepadAxis::LeftStickY, direction).into(),
                ),
                gamepad: Some(pad),
            })
        );
    }
}

#[test]
fn an_axis_resting_at_minus_one_must_move_past_its_own_baseline() {
    let mut app = app();
    let pad = app.world_mut().spawn(Gamepad::default()).id();
    axis(&mut app, pad, GamepadAxis::LeftZ, -1.0);
    begin(&mut app, CaptureForm::Button);
    axis(&mut app, pad, GamepadAxis::LeftZ, -0.7);
    assert_eq!(taken(&mut app), None);
    axis(&mut app, pad, GamepadAxis::LeftZ, -0.3);
    assert_eq!(
        taken(&mut app),
        Some(CaptureResult::Captured {
            binding: CapturedBinding::Button(
                BevyAxisButton::new(GamepadAxis::LeftZ, AxisPress::Threshold(-1.0 + 0.55),).into()
            ),
            gamepad: Some(pad),
        })
    );
}

#[test]
fn device_and_form_filters_keep_waiting_and_cancel_takes_priority() {
    let mut app = app();
    let pad = app.world_mut().spawn(Gamepad::default()).id();
    app.world_mut()
        .resource_mut::<InputCapture>()
        .begin_with(CaptureOptions {
            device: Some(InputDeviceKind::Gamepad),
            form: CaptureForm::Axis,
            cancel: vec![KeyCode::Escape.into()],
            ..CaptureOptions::default()
        });
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyE);
    app.world_mut()
        .get_mut::<Gamepad>(pad)
        .unwrap()
        .digital_mut()
        .press(GamepadButton::South);
    app.update();
    assert_eq!(taken(&mut app), None);
    assert!(app.world().resource::<InputCapture>().is_waiting());

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    axis(&mut app, pad, GamepadAxis::RightStickX, 0.8);
    assert_eq!(
        taken(&mut app),
        Some(CaptureResult::Cancelled {
            button: KeyCode::Escape.into(),
            gamepad: None,
        })
    );
    assert!(!app.world().resource::<InputCapture>().is_waiting());
}

/// The button that starts a request in a menu is held when it starts, and let go of after.
#[test]
fn releasing_the_button_that_started_a_request_is_not_captured() {
    for form in [CaptureForm::Button, CaptureForm::Axis, CaptureForm::Either] {
        let mut app = app();
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        let press = |app: &mut App, button, value| {
            app.world_mut().write_message(RawGamepadEvent::Button(
                RawGamepadButtonChangedEvent::new(pad, button, value),
            ));
            app.update();
        };
        press(&mut app, GamepadButton::South, 1.0);
        begin(&mut app, form);
        for value in [1.0, 0.0, 0.0] {
            press(&mut app, GamepadButton::South, value);
            assert_eq!(taken(&mut app), None, "{form:?}");
        }
        assert!(app.world().resource::<InputCapture>().is_waiting());
        // It can still be bound with a new press, and so can another.
        press(&mut app, GamepadButton::South, 1.0);
        let Some(CaptureResult::Captured { binding, .. }) = taken(&mut app) else {
            panic!("{form:?}");
        };
        assert_eq!(
            binding,
            if form == CaptureForm::Axis {
                CapturedBinding::Axis(GamepadButton::South.into())
            } else {
                CapturedBinding::Button(GamepadButton::South.into())
            }
        );
    }
}

#[test]
fn a_button_request_ignores_mouse_motion_but_takes_the_wheel() {
    let mut app = app();
    begin(&mut app, CaptureForm::Button);
    app.world_mut().write_message(MouseMotion {
        delta: Vec2::new(4.0, -7.0),
    });
    app.update();
    assert_eq!(taken(&mut app), None);
    assert!(app.world().resource::<InputCapture>().is_waiting());

    app.world_mut().write_message(MouseWheel {
        unit: MouseScrollUnit::Line,
        x: 0.0,
        y: -1.0,
        window: Entity::PLACEHOLDER,
        phase: TouchPhase::Moved,
    });
    app.update();
    assert_eq!(
        taken(&mut app),
        Some(CaptureResult::Captured {
            binding: CapturedBinding::Button(
                BevyAxisButton::new(MouseAxis::ScrollY, AxisPress::AtMost(-0.55)).into()
            ),
            gamepad: None,
        })
    );

    begin(&mut app, CaptureForm::Axis);
    app.world_mut().write_message(MouseMotion {
        delta: Vec2::new(4.0, 0.0),
    });
    app.update();
    assert!(taken(&mut app).is_some());
}

#[test]
fn capture_tracks_each_physical_pad_instead_of_averaging_axis_values() {
    let mut app = app();
    let first = app.world_mut().spawn(Gamepad::default()).id();
    let second = app.world_mut().spawn(Gamepad::default()).id();
    let player = app
        .world_mut()
        .spawn((
            InputBindings::<u8>::new(),
            inlet::InputSource {
                gamepads: inlet::GamepadSelection::One(second),
                ..inlet::InputSource::default()
            },
        ))
        .id();
    app.world_mut()
        .resource_mut::<InputCapture>()
        .begin_for_with(
            player,
            CaptureOptions {
                device: Some(InputDeviceKind::Gamepad),
                form: CaptureForm::Axis,
                ..CaptureOptions::default()
            },
        );
    app.update();
    axis(&mut app, first, GamepadAxis::LeftStickX, -0.8);
    assert_eq!(taken(&mut app), None);
    axis(&mut app, second, GamepadAxis::LeftStickX, 0.8);
    assert_eq!(
        taken(&mut app),
        Some(CaptureResult::Captured {
            binding: CapturedBinding::Axis(GamepadAxis::LeftStickX.into()),
            gamepad: Some(second),
        })
    );
}

#[test]
fn an_axis_request_rearms_after_releasing_a_trigger_that_was_already_down() {
    let mut app = app();
    let pad = app.world_mut().spawn(Gamepad::default()).id();
    trigger(&mut app, pad, 0.85);
    begin(&mut app, CaptureForm::Axis);
    trigger(&mut app, pad, 1.0);
    assert_eq!(taken(&mut app), None);
    trigger(&mut app, pad, 0.0);
    assert_eq!(taken(&mut app), None);
    trigger(&mut app, pad, 0.8);
    assert_eq!(
        taken(&mut app),
        Some(CaptureResult::Captured {
            binding: CapturedBinding::Axis(BevyAxisKind::GamepadButton(
                GamepadButton::LeftTrigger2
            )),
            gamepad: Some(pad),
        })
    );
}

fn keys(app: &mut App, changes: &[(KeyCode, bool)]) {
    for (key, down) in changes {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        if *down {
            keys.press(*key);
        } else {
            keys.release(*key);
        }
    }
    app.update();
}

fn begin_chord(app: &mut App) {
    app.world_mut()
        .resource_mut::<InputCapture>()
        .begin_with(CaptureOptions {
            form: CaptureForm::Button,
            chords: true,
            cancel: vec![KeyCode::Escape.into()],
            axis_threshold: 0.55,
            ..CaptureOptions::default()
        });
    app.update();
}

#[test]
fn a_chord_is_captured_when_one_of_its_buttons_is_released() {
    use KeyCode::*;
    let mut app = app();
    // Enter started the request and is let go of during it.
    keys(&mut app, &[(Enter, true)]);
    begin_chord(&mut app);
    keys(&mut app, &[(ControlLeft, true)]);
    keys(&mut app, &[(Enter, false), (KeyK, true)]);
    app.update();
    assert_eq!(taken(&mut app), None);
    keys(&mut app, &[(KeyK, false)]);
    let Some(CaptureResult::Captured {
        binding: CapturedBinding::Chord(chord),
        ..
    }) = taken(&mut app)
    else {
        panic!("no chord");
    };
    assert_eq!(chord.bindings(), [ControlLeft.into(), KeyK.into()]);

    // One button alone is not a chord.
    keys(&mut app, &[(ControlLeft, false)]);
    begin_chord(&mut app);
    keys(&mut app, &[(KeyJ, true)]);
    assert_eq!(taken(&mut app), None);
    keys(&mut app, &[(KeyJ, false)]);
    assert_eq!(
        taken(&mut app),
        Some(CaptureResult::Captured {
            binding: CapturedBinding::Button(KeyJ.into()),
            gamepad: None,
        })
    );

    begin_chord(&mut app);
    keys(&mut app, &[(KeyJ, true)]);
    keys(&mut app, &[(Escape, true)]);
    assert!(matches!(
        taken(&mut app),
        Some(CaptureResult::Cancelled { .. })
    ));
}

#[test]
fn a_chord_can_have_a_trigger_a_stick_or_the_wheel() {
    let mut app = app();
    let pad = app.world_mut().spawn(Gamepad::default()).id();
    let chord = |app: &mut App| match taken(app) {
        Some(CaptureResult::Captured {
            binding: CapturedBinding::Chord(chord),
            ..
        }) => chord.bindings().to_vec(),
        other => panic!("{other:?}"),
    };
    begin_chord(&mut app);
    for value in [0.4, 0.6, 0.8, 1.0] {
        trigger(&mut app, pad, value);
    }
    // It leans to the side as well, which is not a third input.
    axis(&mut app, pad, GamepadAxis::RightStickY, 0.9);
    axis(&mut app, pad, GamepadAxis::RightStickX, 0.7);
    assert_eq!(taken(&mut app), None);
    axis(&mut app, pad, GamepadAxis::RightStickY, 0.0);
    let up = BevyAxisButton::stick_as_dpad(GamepadAxis::RightStickY, StickDirection::Positive);
    assert_eq!(
        chord(&mut app),
        [GamepadButton::LeftTrigger2.into(), up.into()]
    );

    begin_chord(&mut app);
    keys(&mut app, &[(KeyCode::ControlLeft, true)]);
    app.world_mut().write_message(MouseWheel {
        unit: MouseScrollUnit::Line,
        x: 0.0,
        y: 1.0,
        window: Entity::PLACEHOLDER,
        phase: TouchPhase::Moved,
    });
    app.update();
    let wheel = BevyAxisButton::new(MouseAxis::ScrollY, AxisPress::Threshold(0.55));
    assert_eq!(chord(&mut app), [KeyCode::ControlLeft.into(), wheel.into()]);
}
