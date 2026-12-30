use std::time::Duration;

use bevy::{input::InputPlugin, prelude::*, time::TimeUpdateStrategy};
use inlet::{
    ActiveContexts, ClashSettings, ClashStrategy, ComboProgressionSettings, ComboSettings,
    InletEvent, InputBindings, InputContext, InputManagementPlugin, InputSource, VirtualInput,
    axis::{AxisBinding, AxisModifier, DualValueBinding, ValueBinding},
    button::{
        ActionBinding, BevyAxisButton, ButtonBinding, ButtonChord, ButtonCombo, ButtonEventBinding,
        StickDirection,
    },
    manager::DisableInputManager,
};

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Game {
    First,
    Second,
    Third,
    Fourth,
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum Menu {
    Back,
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        InputPlugin,
        InputManagementPlugin::<Game>::new(),
    ));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        20,
    )));
    app.update();
    app
}

fn key(app: &mut App, key: KeyCode, pressed: bool) {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    if pressed {
        keys.press(key);
    } else {
        keys.release(key);
    }
}

fn game(app: &App, entity: Entity) -> &InputBindings<Game> {
    app.world().get(entity).unwrap()
}

fn event_durations(app: &mut App) -> Vec<(Game, Duration)> {
    app.world_mut()
        .resource_mut::<Messages<InletEvent<Game>>>()
        .drain()
        .map(|event| (event.kind, event.duration))
        .collect()
}

#[test]
fn repoll_preserves_single_and_mock_when_combo_defers() {
    let mut app = app();
    let combo = ButtonBinding::Combo(ButtonCombo::new(vec![
        KeyCode::KeyQ.into(),
        KeyCode::KeyE.into(),
    ]));
    let mut mocked = ActionBinding::new_no_event(vec![combo.clone()]);
    mocked.mock(true);
    let entity = app
        .world_mut()
        .spawn((
            ClashSettings::from(ClashStrategy::Disabled),
            InputBindings::new()
                .with_action_binding(Game::First, vec![combo, KeyCode::KeyX.into()].into())
                .with_action_binding(Game::Second, mocked),
        ))
        .id();
    key(&mut app, KeyCode::KeyX, true);
    app.update();
    assert!(game(&app, entity).just_pressed(&Game::First));
    assert!(game(&app, entity).just_pressed(&Game::Second));
}

#[test]
fn single_axis_buttons_use_predicates_in_poll_and_repoll() {
    for strategy in [ClashStrategy::Disabled, ClashStrategy::Unbuffered] {
        let mut app = app();
        let button =
            BevyAxisButton::new_custom(GamepadAxis::LeftStickY.into(), |value| value > 0.5);
        let entity = app
            .world_mut()
            .spawn((
                ClashSettings::from(strategy),
                InputSource::VIRTUAL_ONLY,
                VirtualInput::default(),
                InputBindings::new()
                    .with_action_binding(Game::First, ButtonBinding::Single(button.into()).into()),
            ))
            .id();
        for (value, expected) in [(0.2, false), (0.8, true), (-0.8, false)] {
            app.world_mut()
                .get_mut::<VirtualInput>(entity)
                .unwrap()
                .set_axis(GamepadAxis::LeftStickY, value);
            app.update();
            assert_eq!(game(&app, entity).pressed(&Game::First), expected);
        }
    }
}

#[test]
fn modifiers_and_axis_edges_are_applied_to_the_final_value() {
    let mut app = app();
    let single = ValueBinding::from(AxisBinding::keyboard_ws().invert())
        .with_modifier(AxisModifier::dead_zone(0.4))
        .with_modifier(AxisModifier::sensitivity(0.5));
    let pair = DualValueBinding::from((AxisBinding::keyboard_da(), AxisBinding::keyboard_ws()))
        .with_y_modifier(AxisModifier::INVERT);
    let entity = app
        .world_mut()
        .spawn(
            InputBindings::new()
                .with_value_binding(Game::First, single)
                .with_dual_value_binding(Game::Second, pair),
        )
        .id();
    app.update();
    assert!(game(&app, entity).released(&Game::First));
    key(&mut app, KeyCode::KeyW, true);
    app.update();
    let map = game(&app, entity);
    assert!(map.just_pressed(&Game::First));
    assert!(map.get_binding(&Game::Second).unwrap().pressed());
    assert!(map.just_pressed(&Game::Second));
    assert_eq!(map.get_value(&Game::First), -0.5);
    assert_eq!(map.get_dual_value(&Game::Second), Vec2::NEG_Y);
    key(&mut app, KeyCode::KeyD, true);
    key(&mut app, KeyCode::KeyW, false);
    app.update();
    assert!(game(&app, entity).just_released(&Game::First));
    assert!(game(&app, entity).pressed(&Game::Second));
    assert!(!game(&app, entity).just_pressed(&Game::Second));
    key(&mut app, KeyCode::KeyW, true);
    app.update();
    assert_eq!(game(&app, entity).get_value(&Game::Second), 2.0_f32.sqrt());
}

#[test]
fn duration_events_use_bevy_time_and_rearm_each_hold() {
    let mut app = app();
    let entity = app
        .world_mut()
        .spawn(
            InputBindings::new()
                .with_action_binding(
                    Game::First,
                    (vec![KeyCode::KeyX.into()], ButtonEventBinding::WhilePressed).into(),
                )
                .with_action_binding(
                    Game::Second,
                    (
                        vec![KeyCode::KeyX.into()],
                        ButtonEventBinding::when_pressed_for(Duration::from_millis(40)),
                    )
                        .into(),
                )
                .with_action_binding(
                    Game::Third,
                    (vec![KeyCode::KeyX.into()], ButtonEventBinding::WhenReleased).into(),
                ),
        )
        .id();
    for _ in 0..2 {
        key(&mut app, KeyCode::KeyX, true);
        for frame in 0..4 {
            app.update();
            let events = event_durations(&mut app);
            assert!(events.contains(&(Game::First, Duration::from_millis(frame * 20))));
            assert_eq!(
                events.iter().any(|&(kind, _)| kind == Game::Second),
                frame == 2
            );
        }
        key(&mut app, KeyCode::KeyX, false);
        app.update();
        assert!(game(&app, entity).just_released(&Game::First));
        assert_eq!(
            event_durations(&mut app),
            [(Game::Third, Duration::from_millis(80))]
        );
    }
}

#[test]
fn maps_buffer_independently_and_disable_clears_state_immediately() {
    let mut app = app();
    app.add_plugins(InputManagementPlugin::<Menu>::new());
    let entity = app
        .world_mut()
        .spawn((
            ClashSettings::from(ClashStrategy::BufferAll(None)),
            InputBindings::new().with_action_binding(Game::First, KeyCode::KeyX.into()),
            InputBindings::new().with_action_binding(Menu::Back, KeyCode::Escape.into()),
        ))
        .id();
    key(&mut app, KeyCode::KeyX, true);
    key(&mut app, KeyCode::Escape, true);
    app.update();
    assert!(!game(&app, entity).pressed(&Game::First));
    app.update();
    assert!(game(&app, entity).just_pressed(&Game::First));
    assert!(
        app.world()
            .get::<InputBindings<Menu>>(entity)
            .unwrap()
            .just_pressed(&Menu::Back)
    );
    app.world_mut()
        .entity_mut(entity)
        .insert(DisableInputManager::<Game>::default());
    assert!(game(&app, entity).released(&Game::First));
    app.update();
    assert!(game(&app, entity).released(&Game::First));
    assert!(
        app.world()
            .get::<InputBindings<Menu>>(entity)
            .unwrap()
            .pressed(&Menu::Back)
    );
}

#[test]
fn closing_context_consumes_escape_until_release_across_enums() {
    const SETTINGS: InputContext = InputContext("settings");
    let mut app = app();
    app.add_plugins(InputManagementPlugin::<Menu>::new());
    let entity = app
        .world_mut()
        .spawn((
            InputBindings::new()
                .with_action_binding(Game::First, KeyCode::Escape.into())
                .with_action_binding(Game::Second, KeyCode::KeyW.into()),
            InputBindings::new()
                .with_context(SETTINGS)
                .with_action_binding(Menu::Back, KeyCode::Escape.into()),
        ))
        .id();
    app.world_mut()
        .resource_mut::<ActiveContexts>()
        .push(SETTINGS, true);
    app.update();
    key(&mut app, KeyCode::Escape, true);
    key(&mut app, KeyCode::KeyW, true);
    app.update();
    assert!(
        app.world()
            .get::<InputBindings<Menu>>(entity)
            .unwrap()
            .just_pressed(&Menu::Back)
    );
    assert!(game(&app, entity).just_pressed(&Game::Second));
    assert!(!game(&app, entity).pressed(&Game::First));
    app.world_mut().resource_mut::<ActiveContexts>().pop();
    app.update();
    assert!(!game(&app, entity).pressed(&Game::First));
    assert!(
        app.world()
            .get::<InputBindings<Menu>>(entity)
            .unwrap()
            .released(&Menu::Back)
    );
    key(&mut app, KeyCode::Escape, false);
    app.update();
    key(&mut app, KeyCode::Escape, true);
    app.update();
    assert!(game(&app, entity).just_pressed(&Game::First));
}

#[test]
fn stick_repeat_has_hysteresis_and_restarts_after_release() {
    let mut app = app();
    let stick = BevyAxisButton::stick_as_dpad(GamepadAxis::LeftStickY, StickDirection::Negative);
    let button = ButtonBinding::Single(stick.into());
    let repeat = ButtonEventBinding::RepeatAfter {
        delay: Duration::from_millis(40),
        rate: Duration::from_millis(20),
    };
    let entity = app
        .world_mut()
        .spawn((
            InputSource::VIRTUAL_ONLY,
            VirtualInput::default(),
            InputBindings::new().with_action_binding(Game::First, (button, repeat).into()),
        ))
        .id();
    for (value, expected_pressed, expected_event) in [
        (-0.6, true, true),
        (-0.4, true, false),
        (-0.4, true, true),
        (-0.4, true, true),
        (-0.3, false, false),
        (-0.4, false, false),
        (-0.5, true, true),
    ] {
        app.world_mut()
            .get_mut::<VirtualInput>(entity)
            .unwrap()
            .set_axis(GamepadAxis::LeftStickY, value);
        app.update();
        assert_eq!(game(&app, entity).pressed(&Game::First), expected_pressed);
        assert_eq!(!event_durations(&mut app).is_empty(), expected_event);
    }
}

#[test]
fn combos_advance_once_per_edge_and_ignore_held_inputs() {
    for progression in [
        ComboProgressionSettings::None,
        ComboProgressionSettings::NextMustBeReleased,
        ComboProgressionSettings::PreviousMustBeReleased,
    ] {
        let mut app = app();
        let combo = ButtonCombo::new(vec![
            KeyCode::KeyA.into(),
            KeyCode::KeyA.into(),
            KeyCode::KeyB.into(),
        ]);
        let entity = app
            .world_mut()
            .spawn((
                ComboSettings::default().with_progression_settings(progression),
                InputBindings::new()
                    .with_action_binding(Game::First, combo.into())
                    .with_action_binding(Game::Second, KeyCode::ShiftLeft.into()),
            ))
            .id();
        key(&mut app, KeyCode::ShiftLeft, true);
        app.update();
        key(&mut app, KeyCode::KeyA, true);
        for _ in 0..3 {
            app.update();
            assert!(!game(&app, entity).pressed(&Game::First));
        }
        key(&mut app, KeyCode::KeyA, false);
        app.update();
        key(&mut app, KeyCode::KeyA, true);
        app.update();
        if progression == ComboProgressionSettings::PreviousMustBeReleased {
            key(&mut app, KeyCode::KeyA, false);
            app.update();
        }
        key(&mut app, KeyCode::KeyB, true);
        app.update();
        assert!(game(&app, entity).just_pressed(&Game::First));
        for _ in 0..4 {
            app.update();
            assert!(!game(&app, entity).pressed(&Game::First));
        }
    }
}

#[test]
fn axis_switch_routes_both_axes_in_the_same_frame_under_every_clash_strategy() {
    for strategy in [
        ClashStrategy::Disabled,
        ClashStrategy::Unbuffered,
        ClashStrategy::BufferAll(None),
        ClashStrategy::BufferClashing(Some(Duration::from_millis(100))),
    ] {
        let mut app = app();
        let chord = ButtonChord::new(vec![GamepadButton::LeftTrigger.into()]);
        let pair = || {
            DualValueBinding::from((
                AxisBinding::gamepad_left_stick_x(),
                AxisBinding::gamepad_left_stick_y(),
            ))
        };
        let entity = app
            .world_mut()
            .spawn((
                ClashSettings::from(strategy),
                InputSource::VIRTUAL_ONLY,
                VirtualInput::default(),
                InputBindings::new()
                    .with_dual_value_binding(Game::First, pair())
                    .with_dual_value_binding(Game::Second, pair().while_held(chord.clone()))
                    .with_action_binding(
                        Game::Third,
                        ActionBinding::mode_switch(chord, ButtonEventBinding::WhenPressed),
                    )
                    .with_action_binding(Game::Fourth, GamepadButton::LeftTrigger.into()),
            ))
            .id();
        app.world_mut()
            .get_mut::<VirtualInput>(entity)
            .unwrap()
            .set_axis(GamepadAxis::LeftStickY, 0.8);
        for _ in 0..7 {
            app.update();
        }
        assert_eq!(
            game(&app, entity).get_dual_value(&Game::First),
            Vec2::new(0.0, 0.8)
        );
        app.world_mut()
            .get_mut::<VirtualInput>(entity)
            .unwrap()
            .press(GamepadButton::LeftTrigger);
        app.update();
        assert_eq!(game(&app, entity).get_dual_value(&Game::First), Vec2::ZERO);
        assert_eq!(
            game(&app, entity).get_dual_value(&Game::Second),
            Vec2::new(0.0, 0.8)
        );
        assert!(game(&app, entity).just_pressed(&Game::Third));
        assert_eq!(
            game(&app, entity).pressed(&Game::Fourth),
            strategy.is_disabled()
        );
        app.world_mut()
            .get_mut::<VirtualInput>(entity)
            .unwrap()
            .release(GamepadButton::LeftTrigger);
        app.update();
        assert_eq!(
            game(&app, entity).get_dual_value(&Game::First),
            Vec2::new(0.0, 0.8)
        );
        assert_eq!(game(&app, entity).get_dual_value(&Game::Second), Vec2::ZERO);
        assert!(game(&app, entity).just_released(&Game::Third));
    }
}

#[test]
fn conditional_map_set_resets_a_held_action() {
    #[derive(Resource)]
    struct Enabled(bool);
    let mut app = app();
    app.insert_resource(Enabled(true)).configure_sets(
        PreUpdate,
        inlet::InletSystems::<Game>::map().run_if(|enabled: Res<Enabled>| enabled.0),
    );
    let entity = app
        .world_mut()
        .spawn(InputBindings::new().with_action_binding(Game::First, KeyCode::Space.into()))
        .id();
    key(&mut app, KeyCode::Space, true);
    app.update();
    assert!(game(&app, entity).just_pressed(&Game::First));
    app.world_mut().resource_mut::<Enabled>().0 = false;
    app.update();
    assert!(game(&app, entity).released(&Game::First));
    app.world_mut().resource_mut::<Enabled>().0 = true;
    app.update();
    assert!(game(&app, entity).released(&Game::First));
    key(&mut app, KeyCode::Space, false);
    app.update();
    key(&mut app, KeyCode::Space, true);
    app.update();
    assert!(game(&app, entity).just_pressed(&Game::First));
}

#[test]
fn a_held_context_switches_an_already_moving_axis_between_enums() {
    const DRONE: InputContext = InputContext("drone");
    let mut app = app();
    app.add_plugins(InputManagementPlugin::<Menu>::new());
    app.world_mut()
        .resource_mut::<ActiveContexts>()
        .push_while_held(
            DRONE,
            true,
            ButtonChord::new(vec![GamepadButton::LeftTrigger.into()]),
        );
    let entity = app
        .world_mut()
        .spawn((
            ClashSettings::from(ClashStrategy::BufferAll(None)),
            InputSource::VIRTUAL_ONLY,
            VirtualInput::default(),
            InputBindings::new()
                .with_value_binding(Game::First, AxisBinding::gamepad_left_stick_x().into()),
            InputBindings::new()
                .with_context(DRONE)
                .with_value_binding(Menu::Back, AxisBinding::gamepad_left_stick_x().into()),
        ))
        .id();
    app.world_mut()
        .get_mut::<VirtualInput>(entity)
        .unwrap()
        .set_axis(GamepadAxis::LeftStickX, 0.7);
    app.update();
    app.update();
    assert_eq!(game(&app, entity).get_value(&Game::First), 0.7);
    app.world_mut()
        .get_mut::<VirtualInput>(entity)
        .unwrap()
        .press(GamepadButton::LeftTrigger);
    app.update();
    assert_eq!(game(&app, entity).get_value(&Game::First), 0.0);
    assert_eq!(
        app.world()
            .get::<InputBindings<Menu>>(entity)
            .unwrap()
            .get_value(&Menu::Back),
        0.7
    );
    app.world_mut()
        .get_mut::<VirtualInput>(entity)
        .unwrap()
        .release(GamepadButton::LeftTrigger);
    app.update();
    assert_eq!(game(&app, entity).get_value(&Game::First), 0.7);
    assert_eq!(
        app.world()
            .get::<InputBindings<Menu>>(entity)
            .unwrap()
            .get_value(&Menu::Back),
        0.0
    );
}

#[test]
fn longest_axis_chord_wins_and_mouse_deltas_are_preserved() {
    use inlet::axis::MouseAxis;
    let mut app = app();
    let one = ButtonChord::new(vec![KeyCode::ShiftLeft.into()]);
    let two = ButtonChord::new(vec![KeyCode::ShiftLeft.into(), KeyCode::ControlLeft.into()]);
    let entity = app
        .world_mut()
        .spawn((
            InputSource::VIRTUAL_ONLY,
            VirtualInput::default(),
            InputBindings::new()
                .with_value_binding(Game::First, AxisBinding::mouse_x_motion().into())
                .with_value_binding(
                    Game::Second,
                    AxisBinding::mouse_x_motion().while_held(one).into(),
                )
                .with_value_binding(
                    Game::Third,
                    AxisBinding::mouse_x_motion()
                        .while_held(two)
                        .wait_until_centered()
                        .into(),
                ),
        ))
        .id();
    {
        let mut raw = app.world_mut().get_mut::<VirtualInput>(entity).unwrap();
        raw.press(KeyCode::ShiftLeft);
        raw.press(KeyCode::ControlLeft);
    }
    app.update();
    assert!(game(&app, entity).released(&Game::Third));
    app.world_mut()
        .get_mut::<VirtualInput>(entity)
        .unwrap()
        .set_axis(MouseAxis::MotionX, 4.0);
    app.update();
    assert_eq!(game(&app, entity).get_value(&Game::Third), 4.0);
    assert_eq!(game(&app, entity).get_value(&Game::Second), 0.0);
    app.world_mut()
        .get_mut::<VirtualInput>(entity)
        .unwrap()
        .release(KeyCode::ControlLeft);
    app.update();
    assert_eq!(game(&app, entity).get_value(&Game::Second), 4.0);
    app.world_mut()
        .get_mut::<VirtualInput>(entity)
        .unwrap()
        .release(KeyCode::ShiftLeft);
    app.update();
    assert_eq!(game(&app, entity).get_value(&Game::First), 0.0);
    app.world_mut()
        .get_mut::<VirtualInput>(entity)
        .unwrap()
        .set_axis(MouseAxis::MotionX, 0.0);
    app.update();
    app.world_mut()
        .get_mut::<VirtualInput>(entity)
        .unwrap()
        .set_axis(MouseAxis::MotionX, 2.0);
    app.update();
    assert_eq!(game(&app, entity).get_value(&Game::First), 2.0);
}

#[test]
fn remap_prunes_old_inputs_and_capture_reports_only_new_presses() {
    let mut app = app();
    let entity = app
        .world_mut()
        .spawn(
            InputBindings::new()
                .with_action_binding(Game::First, KeyCode::Space.into())
                .with_action_binding(Game::Second, KeyCode::Space.into()),
        )
        .id();
    assert_eq!(
        game(&app, entity).conflicts(),
        [(KeyCode::Space.into(), vec![&Game::First, &Game::Second])]
    );
    key(&mut app, KeyCode::Space, true);
    app.world_mut()
        .resource_mut::<inlet::InputCapture>()
        .begin(0.5);
    app.update();
    assert!(
        app.world_mut()
            .resource_mut::<inlet::InputCapture>()
            .take()
            .is_none()
    );
    key(&mut app, KeyCode::Enter, true);
    app.update();
    let captured = app
        .world_mut()
        .resource_mut::<inlet::InputCapture>()
        .take()
        .unwrap();
    assert_eq!(captured.to_string(), "Enter");
    let mut map = app
        .world_mut()
        .get_mut::<InputBindings<Game>>(entity)
        .unwrap();
    map.remove_binding(&Game::Second);
    *map.get_binding_mut(&Game::First).unwrap() =
        inlet::InputBinding::Action(ButtonBinding::from(captured).into());
    assert!(map.conflicts().is_empty());
    assert!(map.action_state(&Game::Second).is_none());
    app.update();
    assert!(game(&app, entity).pressed(&Game::First));
    key(&mut app, KeyCode::Enter, false);
    app.update();
    assert!(game(&app, entity).released(&Game::First));
}

#[test]
fn headless_action_injection_replays_recorded_repeat_timing() {
    use inlet::{InjectAction, Injection, InputPlayback, InputRecorder, MockMode, PlaybackRepeat};
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, InputManagementPlugin::<Game>::new()));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        20,
    )));
    app.update();
    let repeat = || {
        InputBindings::new()
            .with_mock_mode(MockMode::Exclusive)
            .with_action_binding(
                Game::First,
                (
                    ButtonBinding::from(KeyCode::Enter),
                    ButtonEventBinding::RepeatAfter {
                        delay: Duration::from_millis(40),
                        rate: Duration::from_millis(20),
                    },
                )
                    .into(),
            )
    };
    let entity = app
        .world_mut()
        .spawn((repeat(), InputRecorder::<Game>::default()))
        .id();
    app.world_mut().write_message(InjectAction {
        entity,
        action: Game::First,
        value: Injection::HoldFrames(4),
    });
    let mut expected = Vec::new();
    for _ in 0..4 {
        app.update();
        expected.push(event_durations(&mut app));
    }
    assert_eq!(
        expected.iter().map(Vec::len).collect::<Vec<_>>(),
        [1, 0, 1, 1]
    );
    let script = app
        .world()
        .get::<InputRecorder<Game>>(entity)
        .unwrap()
        .script
        .clone();
    assert_eq!(script.frames.len(), 4);
    app.world_mut()
        .entity_mut(entity)
        .insert(InputPlayback::new(script, PlaybackRepeat::Once));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(3)));
    for events in expected {
        app.update();
        assert_eq!(event_durations(&mut app), events);
    }
    app.update();
    assert!(game(&app, entity).just_released(&Game::First));
}

#[test]
fn fixed_ticks_consume_a_tap_once_even_when_frames_and_ticks_do_not_align() {
    use bevy::time::Fixed;
    use inlet::{FixedInput, MockMode};
    #[derive(Default, Resource)]
    struct Edges(Vec<(bool, bool)>);
    let mut app = app();
    app.insert_resource(Time::<Fixed>::from_duration(Duration::from_millis(20)));
    app.init_resource::<Edges>().add_systems(
        FixedUpdate,
        |map: Single<&FixedInput<Game>>, mut edges: ResMut<Edges>| {
            edges.0.push((
                map.just_pressed(&Game::First),
                map.just_released(&Game::First),
            ));
        },
    );
    let entity = app
        .world_mut()
        .spawn((
            InputBindings::new()
                .with_mock_mode(MockMode::Exclusive)
                .with_action_binding(Game::First, ActionBinding::new_no_event(vec![])),
            FixedInput::<Game>::default(),
        ))
        .id();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(2)));
    app.world_mut()
        .get_mut::<InputBindings<Game>>(entity)
        .unwrap()
        .tap(&Game::First);
    app.update();
    app.update();
    assert!(app.world().resource::<Edges>().0.is_empty());
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        60,
    )));
    app.update();
    assert_eq!(
        app.world().resource::<Edges>().0,
        [(true, false), (false, true), (false, false)]
    );
}

#[test]
fn multiplayer_input_sources_and_gamepad_reassignment() {
    use inlet::{AutoAssignGamepad, GamepadSelection, InletDeviceLost, PlayerIndex};
    let mut app = app();
    let first_pad = app.world_mut().spawn(Gamepad::default()).id();
    let second_pad = app.world_mut().spawn(Gamepad::default()).id();
    let map = || {
        InputBindings::new().with_action_binding(
            Game::First,
            vec![KeyCode::Space.into(), GamepadButton::South.into()].into(),
        )
    };
    let first = app
        .world_mut()
        .spawn((
            map(),
            PlayerIndex(0),
            InputSource {
                gamepads: GamepadSelection::None,
                ..InputSource::default()
            },
        ))
        .id();
    let second = app
        .world_mut()
        .spawn((
            map(),
            PlayerIndex(1),
            AutoAssignGamepad,
            InputSource {
                keyboard_mouse: false,
                touch: false,
                gamepads: GamepadSelection::One(first_pad),
                virtual_input: false,
            },
        ))
        .id();
    key(&mut app, KeyCode::Space, true);
    app.update();
    assert!(game(&app, first).pressed(&Game::First));
    assert!(game(&app, second).released(&Game::First));
    app.world_mut()
        .get_mut::<Gamepad>(first_pad)
        .unwrap()
        .digital_mut()
        .press(GamepadButton::South);
    app.update();
    assert!(game(&app, second).just_pressed(&Game::First));
    app.world_mut().entity_mut(first_pad).remove::<Gamepad>();
    app.update();
    assert!(game(&app, second).just_released(&Game::First));
    assert_eq!(
        app.world().get::<InputSource>(second).unwrap().gamepads,
        GamepadSelection::One(second_pad)
    );
    assert_eq!(
        app.world_mut()
            .resource_mut::<Messages<InletDeviceLost>>()
            .drain()
            .next()
            .unwrap()
            .gamepad,
        first_pad
    );
}

#[cfg(feature = "serde")]
#[test]
fn serialized_binding_round_trips_its_chord_modifiers_and_conditions() {
    use inlet::InputBinding;
    let value = AxisBinding::gamepad_left_stick_y()
        .invert()
        .while_held(ButtonChord::new(vec![KeyCode::ShiftLeft.into()]));
    let binding = InputBinding::Value(
        ValueBinding::from(value).with_condition(inlet::axis::AxisEvent::WhenNonZero),
    );
    let saved = serde_json::to_string(&binding).unwrap();
    let binding: InputBinding = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        binding.input_kinds(),
        [GamepadAxis::LeftStickY.into(), KeyCode::ShiftLeft.into()]
    );
    assert_eq!(serde_json::to_string(&binding).unwrap(), saved);
    let mut app = app();
    let entity = app
        .world_mut()
        .spawn((
            InputSource::VIRTUAL_ONLY,
            VirtualInput::default(),
            InputBindings::<Game>::new(),
        ))
        .id();
    app.world_mut()
        .get_mut::<InputBindings<Game>>(entity)
        .unwrap()
        .replace_bindings([(Game::First, binding)]);
    let mut input = app.world_mut().get_mut::<VirtualInput>(entity).unwrap();
    input.press(KeyCode::ShiftLeft);
    input.set_axis(GamepadAxis::LeftStickY, 0.8);
    app.update();
    assert_eq!(game(&app, entity).get_value(&Game::First), -0.8);
    assert_eq!(event_durations(&mut app), [(Game::First, Duration::ZERO)]);
}

#[test]
fn chord_resolution_and_nonclashing_buttons_cover_each_strategy() {
    for strategy in [
        ClashStrategy::Disabled,
        ClashStrategy::Unbuffered,
        ClashStrategy::BufferAll(None),
        ClashStrategy::BufferClashing(Some(Duration::from_millis(40))),
    ] {
        let mut app = app();
        let chord = ButtonChord::new(vec![KeyCode::KeyA.into(), KeyCode::KeyB.into()]);
        let entity = app
            .world_mut()
            .spawn((
                ClashSettings::new(strategy, true),
                InputBindings::new()
                    .with_action_binding(Game::First, KeyCode::KeyA.into())
                    .with_action_binding(Game::Second, chord.into())
                    .with_action_binding(Game::Third, KeyCode::Space.into()),
            ))
            .id();
        for pressed in [KeyCode::KeyA, KeyCode::KeyB, KeyCode::Space] {
            key(&mut app, pressed, true);
        }
        app.update();
        assert_eq!(
            game(&app, entity).pressed(&Game::Third),
            !matches!(strategy, ClashStrategy::BufferAll(_))
        );
        for _ in 0..2 {
            app.update();
        }
        assert_eq!(
            game(&app, entity).pressed(&Game::First),
            strategy.is_disabled()
        );
        assert!(game(&app, entity).pressed(&Game::Second));
        key(&mut app, KeyCode::KeyB, false);
        app.update();
        assert!(game(&app, entity).just_released(&Game::Second));
        app.update();
        assert!(game(&app, entity).pressed(&Game::First));
    }
}

#[test]
fn combos_interrupt_only_for_new_inputs_and_use_the_configured_interrupt_mode() {
    use inlet::ComboInterruptSettings;
    for mode in [
        ComboInterruptSettings::NoBreak,
        ComboInterruptSettings::ButtonsBreak,
        ComboInterruptSettings::AnythingBreaks,
    ] {
        for with_axis in [false, true] {
            let mut app = app();
            let entity = app
                .world_mut()
                .spawn((
                    ComboSettings::default()
                        .with_interrupt_settings(mode)
                        .with_progression_settings(ComboProgressionSettings::None),
                    VirtualInput::default(),
                    InputBindings::new()
                        .with_action_binding(
                            Game::First,
                            ButtonCombo::new(vec![KeyCode::KeyA.into(), KeyCode::KeyB.into()])
                                .into(),
                        )
                        .with_action_binding(Game::Second, KeyCode::ShiftLeft.into())
                        .with_value_binding(
                            Game::Third,
                            AxisBinding::gamepad_left_stick_x().into(),
                        ),
                ))
                .id();
            key(&mut app, KeyCode::KeyA, true);
            app.update();
            if with_axis {
                app.world_mut()
                    .get_mut::<VirtualInput>(entity)
                    .unwrap()
                    .set_axis(GamepadAxis::LeftStickX, 0.8);
            } else {
                key(&mut app, KeyCode::ShiftLeft, true);
            }
            key(&mut app, KeyCode::KeyB, true);
            app.update();
            let expected = matches!(mode, ComboInterruptSettings::NoBreak)
                || (with_axis && matches!(mode, ComboInterruptSettings::ButtonsBreak));
            assert_eq!(game(&app, entity).just_pressed(&Game::First), expected);
        }
    }
}

#[test]
fn axis_repoll_averages_every_sample_and_ignores_zero_mocks() {
    let mut app = app();
    let mut binding = ValueBinding::from(vec![
        AxisBinding::gamepad_left_stick_x(),
        AxisBinding::gamepad_left_stick_y(),
        AxisBinding::gamepad_right_stick_x(),
    ]);
    binding.mock(0.0);
    let entity = app
        .world_mut()
        .spawn((
            InputSource::VIRTUAL_ONLY,
            VirtualInput::default(),
            InputBindings::new().with_value_binding(Game::First, binding),
        ))
        .id();
    {
        let mut raw = app.world_mut().get_mut::<VirtualInput>(entity).unwrap();
        raw.set_axis(GamepadAxis::LeftStickX, 0.6);
        raw.set_axis(GamepadAxis::LeftStickY, 0.3);
    }
    app.update();
    app.world_mut()
        .get_mut::<VirtualInput>(entity)
        .unwrap()
        .set_axis(GamepadAxis::RightStickX, 0.9);
    app.update();
    assert!((game(&app, entity).get_value(&Game::First) - 0.6).abs() < 0.0001);
}

#[test]
fn context_activation_blocks_custom_low_threshold_buttons_until_they_release() {
    const MENU: InputContext = InputContext("menu");
    let mut app = app();
    let threshold = BevyAxisButton::new(
        GamepadAxis::LeftStickX,
        inlet::button::AxisPress::Threshold(0.15),
    );
    let entity = app
        .world_mut()
        .spawn((
            InputSource::VIRTUAL_ONLY,
            VirtualInput::default(),
            InputBindings::new()
                .with_context(MENU)
                .with_action_binding(Game::First, ButtonBinding::Single(threshold.into()).into()),
        ))
        .id();
    app.world_mut()
        .get_mut::<VirtualInput>(entity)
        .unwrap()
        .set_axis(GamepadAxis::LeftStickX, 0.2);
    app.update();
    app.world_mut()
        .resource_mut::<ActiveContexts>()
        .push(MENU, true);
    app.update();
    assert!(game(&app, entity).released(&Game::First));
    app.world_mut()
        .get_mut::<VirtualInput>(entity)
        .unwrap()
        .set_axis(GamepadAxis::LeftStickX, 0.1);
    app.update();
    app.world_mut()
        .get_mut::<VirtualInput>(entity)
        .unwrap()
        .set_axis(GamepadAxis::LeftStickX, 0.2);
    app.update();
    assert!(game(&app, entity).just_pressed(&Game::First));
}

#[test]
fn value_events_track_y_only_transitions_and_button_range_conditions() {
    let mut app = app();
    let lower = Duration::from_millis(20);
    let upper = Duration::from_millis(60);
    let entity = app
        .world_mut()
        .spawn((
            VirtualInput::default(),
            InputBindings::new()
                .with_dual_value_binding(
                    Game::First,
                    AxisBinding::gamepad_left_stick().with_event(|_| true),
                )
                .with_action_binding(
                    Game::Second,
                    (
                        vec![KeyCode::Space.into()],
                        ButtonEventBinding::PressedRange {
                            start: lower,
                            end: upper,
                        },
                    )
                        .into(),
                )
                .with_action_binding(
                    Game::Third,
                    (
                        vec![KeyCode::Space.into()],
                        ButtonEventBinding::WhileReleased,
                    )
                        .into(),
                )
                .with_action_binding(
                    Game::Fourth,
                    (
                        vec![KeyCode::Space.into()],
                        ButtonEventBinding::CapturePressDuration,
                    )
                        .into(),
                ),
        ))
        .id();
    app.update();
    assert!(
        event_durations(&mut app)
            .iter()
            .any(|(action, _)| *action == Game::Third)
    );
    key(&mut app, KeyCode::Space, true);
    app.update();
    event_durations(&mut app);
    app.world_mut()
        .get_mut::<VirtualInput>(entity)
        .unwrap()
        .set_axis(GamepadAxis::LeftStickY, 0.75);
    app.update();
    let events = event_durations(&mut app);
    assert!(events.contains(&(Game::First, Duration::ZERO)));
    assert!(events.contains(&(Game::Second, lower)));
    assert!(events.contains(&(Game::Fourth, lower)));
    app.update();
    assert!(event_durations(&mut app).contains(&(Game::Second, Duration::from_millis(40))));
    app.update();
    assert!(
        !event_durations(&mut app)
            .iter()
            .any(|(action, _)| *action == Game::Second)
    );
}

#[test]
fn logical_keys_and_optional_neutral_gating_work_alongside_normal_axes() {
    use bevy::input::keyboard::Key;
    let mut app = app();
    let layer = InputContext("vehicle");
    let entity = app
        .world_mut()
        .spawn((
            ClashSettings::from(ClashStrategy::Disabled),
            VirtualInput::default(),
            InputBindings::new()
                .with_context(layer)
                .with_value_binding(
                    Game::First,
                    AxisBinding::gamepad_left_stick_x()
                        .wait_for_neutral_on_activation()
                        .into(),
                )
                .with_value_binding(Game::Second, AxisBinding::gamepad_left_stick_x().into())
                .with_action_binding(Game::Third, Key::Character("z".into()).into()),
        ))
        .id();
    app.world_mut()
        .get_mut::<VirtualInput>(entity)
        .unwrap()
        .set_axis(GamepadAxis::LeftStickX, 0.8);
    app.update();
    app.world_mut()
        .resource_mut::<ActiveContexts>()
        .push(layer, false);
    app.update();
    assert_eq!(game(&app, entity).get_value(&Game::First), 0.0);
    assert_eq!(game(&app, entity).get_value(&Game::Second), 0.8);
    app.world_mut()
        .get_mut::<VirtualInput>(entity)
        .unwrap()
        .set_axis(GamepadAxis::LeftStickX, 0.0);
    app.update();
    app.world_mut()
        .get_mut::<VirtualInput>(entity)
        .unwrap()
        .set_axis(GamepadAxis::LeftStickX, 0.5);
    app.world_mut()
        .resource_mut::<ButtonInput<Key>>()
        .press(Key::Character("z".into()));
    app.update();
    assert_eq!(game(&app, entity).get_value(&Game::First), 0.5);
    assert!(game(&app, entity).just_pressed(&Game::Third));
}

#[cfg(feature = "serde")]
#[test]
fn serialized_scripts_can_loop_and_stop_mid_hold() {
    use inlet::{InputFrame, InputPlayback, InputScript, PlaybackRepeat, TriggerValue};
    let script = InputScript {
        frames: vec![
            InputFrame {
                delta: Duration::from_millis(10),
                actions: vec![(0_u32, TriggerValue::Pressed(true))],
            },
            InputFrame {
                delta: Duration::from_millis(20),
                actions: vec![],
            },
        ],
    };
    let saved = serde_json::to_string(&script).unwrap();
    let loaded: InputScript<u32> = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.frames[0].delta, Duration::from_millis(10));
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, InputManagementPlugin::<u32>::new()));
    let entity = app
        .world_mut()
        .spawn((
            InputBindings::new().with_action_binding(
                0_u32,
                ActionBinding::new_no_event(vec![]).with_auto_hold(Duration::from_millis(15)),
            ),
            InputPlayback::new(loaded, PlaybackRepeat::Loop),
        ))
        .id();
    for expected in [true, false, true] {
        app.update();
        assert_eq!(
            app.world()
                .get::<InputBindings<u32>>(entity)
                .unwrap()
                .pressed(&0),
            expected
        );
    }
    app.world_mut()
        .get_mut::<InputPlayback<u32>>(entity)
        .unwrap()
        .stop();
    app.update();
    assert!(
        app.world()
            .get::<InputBindings<u32>>(entity)
            .unwrap()
            .just_released(&0)
    );
}

#[test]
fn action_combos_follow_injection_and_remapped_physical_controls() {
    use inlet::{ActionCombo, InjectAction, Injection};
    let mut app = app();
    let mut map = InputBindings::new()
        .with_action_binding(Game::First, KeyCode::Space.into())
        .with_action_binding(Game::Second, KeyCode::KeyX.into())
        .with_action_binding(
            Game::Third,
            ActionBinding::new(vec![], ButtonEventBinding::WhenPressed),
        );
    map.register_action_combo(Game::Third, ActionCombo::new([Game::First, Game::Second]))
        .unwrap();
    let entity = app.world_mut().spawn(map).id();

    app.world_mut().write_message(InjectAction {
        entity,
        action: Game::First,
        value: Injection::Tap,
    });
    app.update();
    assert!(game(&app, entity).just_pressed(&Game::First));
    assert!(!game(&app, entity).pressed(&Game::Third));

    app.world_mut()
        .get_mut::<InputBindings<Game>>(entity)
        .unwrap()
        .register_action_binding(Game::Second, KeyCode::Enter.into());
    key(&mut app, KeyCode::KeyX, true);
    app.update();
    assert!(game(&app, entity).released(&Game::Third));

    key(&mut app, KeyCode::Enter, true);
    app.update();
    assert!(game(&app, entity).just_pressed(&Game::Third));
    assert_eq!(event_durations(&mut app), [(Game::Third, Duration::ZERO)]);
    app.update();
    assert!(game(&app, entity).just_released(&Game::Third));
}

#[test]
fn action_combos_chain_in_dependency_order_and_reject_cycles() {
    use inlet::{ActionCombo, ActionComboError, MockMode};
    let mut app = app();
    let empty = || ActionBinding::new_no_event(vec![]);
    let mut map = InputBindings::new()
        .with_mock_mode(MockMode::Exclusive)
        .with_action_binding(Game::Fourth, empty())
        .with_action_binding(Game::Third, empty())
        .with_action_binding(Game::Second, empty())
        .with_action_binding(Game::First, empty());
    let config = ComboSettings::default()
        .with_interrupt_settings(inlet::ComboInterruptSettings::NoBreak)
        .with_progression_settings(ComboProgressionSettings::None);
    map.register_action_combo(
        Game::Fourth,
        ActionCombo::new([Game::Third]).with_settings(config),
    )
    .unwrap();
    map.register_action_combo(
        Game::Third,
        ActionCombo::new([Game::First, Game::First, Game::Second]).with_settings(config),
    )
    .unwrap();
    assert_eq!(
        map.register_action_combo(Game::First, ActionCombo::new([Game::Fourth])),
        Err(ActionComboError::Cycle),
    );
    let entity = app.world_mut().spawn(map).id();
    app.world_mut()
        .get_mut::<InputBindings<Game>>(entity)
        .unwrap()
        .press(&Game::First);
    app.update();
    app.update();
    assert!(!game(&app, entity).pressed(&Game::Third));
    app.world_mut()
        .get_mut::<InputBindings<Game>>(entity)
        .unwrap()
        .release(&Game::First);
    app.update();
    app.world_mut()
        .get_mut::<InputBindings<Game>>(entity)
        .unwrap()
        .tap(&Game::First);
    app.update();
    app.world_mut()
        .get_mut::<InputBindings<Game>>(entity)
        .unwrap()
        .tap(&Game::Second);
    app.update();
    assert!(game(&app, entity).just_pressed(&Game::Third));
    assert!(game(&app, entity).just_pressed(&Game::Fourth));
}

#[test]
fn touch_bindings_report_press_and_current_frame_motion() {
    use bevy::input::touch::{TouchInput, TouchPhase};
    use inlet::{BevyButtonKind, TouchAxis};
    let mut app = app();
    let make_map = || {
        InputBindings::new()
            .with_action_binding(
                Game::First,
                ButtonBinding::from(inlet::BevyInputKind::Button(BevyButtonKind::Touch)).into(),
            )
            .with_value_binding(Game::Second, AxisBinding::touch(TouchAxis::MotionX).into())
            .with_value_binding(Game::Third, AxisBinding::touch(TouchAxis::PositionX).into())
    };
    let enabled = app.world_mut().spawn(make_map()).id();
    let ignored = app
        .world_mut()
        .spawn((
            make_map(),
            InputSource {
                touch: false,
                ..InputSource::default()
            },
        ))
        .id();
    let gesture = |phase, x| TouchInput {
        phase,
        position: Vec2::new(x, 100.0),
        window: Entity::PLACEHOLDER,
        force: None,
        id: 1,
    };
    app.world_mut()
        .write_message(gesture(TouchPhase::Started, 12.0));
    app.update();
    assert!(game(&app, enabled).just_pressed(&Game::First));
    assert!(game(&app, ignored).released(&Game::First));
    assert_eq!(game(&app, enabled).get_value(&Game::Second), 0.0);
    app.world_mut()
        .write_message(gesture(TouchPhase::Moved, 16.0));
    app.world_mut()
        .write_message(gesture(TouchPhase::Moved, 22.0));
    app.update();
    assert_eq!(game(&app, enabled).get_value(&Game::Second), 10.0);
    assert_eq!(game(&app, enabled).get_value(&Game::Third), 22.0);
    assert_eq!(game(&app, ignored).get_value(&Game::Third), 0.0);
    app.update();
    assert_eq!(game(&app, enabled).get_value(&Game::Second), 0.0);
    app.world_mut()
        .write_message(gesture(TouchPhase::Ended, 22.0));
    app.update();
    assert!(game(&app, enabled).just_released(&Game::First));
}

#[test]
fn max_abs_preserves_binding_order_when_a_sample_is_repolled() {
    use inlet::axis::AxisAggregation;
    let mut app = app();
    let binding = ValueBinding::from(vec![
        AxisBinding::gamepad_left_stick_x(),
        AxisBinding::gamepad_right_stick_x(),
    ])
    .with_aggregation(AxisAggregation::MaxAbs);
    let entity = app
        .world_mut()
        .spawn((
            InputSource::VIRTUAL_ONLY,
            VirtualInput::default(),
            InputBindings::new().with_value_binding(Game::First, binding),
        ))
        .id();
    app.world_mut()
        .get_mut::<VirtualInput>(entity)
        .unwrap()
        .set_axis(GamepadAxis::RightStickX, -0.65);
    app.update();
    assert_eq!(game(&app, entity).get_value(&Game::First), -0.65);
    app.world_mut()
        .get_mut::<VirtualInput>(entity)
        .unwrap()
        .set_axis(GamepadAxis::LeftStickX, 0.65);
    app.update();
    assert_eq!(game(&app, entity).get_value(&Game::First), 0.65);
}

#[test]
fn sum_clamped_and_radial_dead_zone_feed_axis_events_from_the_final_vector() {
    use inlet::axis::{AxisAggregation, AxisEvent};
    let mut app = app();
    let binding = || {
        DualValueBinding::from((
            vec![
                AxisBinding::gamepad_left_stick_x(),
                AxisBinding::gamepad_right_stick_x(),
            ],
            vec![AxisBinding::gamepad_left_stick_y()],
        ))
        .with_aggregation(AxisAggregation::SumClamped)
        .with_radial_dead_zone(0.5)
    };
    let entity = app
        .world_mut()
        .spawn((
            VirtualInput::default(),
            InputBindings::new()
                .with_dual_value_binding(
                    Game::First,
                    binding().with_condition(AxisEvent::WhenNonZero),
                )
                .with_dual_value_binding(
                    Game::Second,
                    binding().with_condition(AxisEvent::WhenChanged),
                )
                .with_dual_value_binding(
                    Game::Third,
                    binding().with_condition(AxisEvent::WhileNonZero),
                )
                .with_dual_value_binding(
                    Game::Fourth,
                    binding().with_condition(AxisEvent::WhenZero),
                ),
        ))
        .id();
    let set_xy = |app: &mut App, x, y| {
        let mut input = app.world_mut().get_mut::<VirtualInput>(entity).unwrap();
        input.set_axis(GamepadAxis::LeftStickX, x);
        input.set_axis(GamepadAxis::RightStickX, x);
        input.set_axis(GamepadAxis::LeftStickY, y);
    };
    let events = |app: &mut App| {
        event_durations(app)
            .into_iter()
            .map(|(kind, _)| kind)
            .collect::<Vec<_>>()
    };

    set_xy(&mut app, 0.15, 0.3);
    app.update();
    assert_eq!(game(&app, entity).get_dual_value(&Game::First), Vec2::ZERO);
    assert!(events(&mut app).is_empty());

    set_xy(&mut app, 0.2, 0.4);
    app.update();
    assert_eq!(
        game(&app, entity).get_dual_value(&Game::First),
        Vec2::splat(0.4)
    );
    assert_eq!(events(&mut app), [Game::First, Game::Second, Game::Third]);

    set_xy(&mut app, -0.8, 0.4);
    app.update();
    assert_eq!(
        game(&app, entity).get_dual_value(&Game::First),
        Vec2::new(-1.0, 0.4)
    );
    assert_eq!(events(&mut app), [Game::Second, Game::Third]);
    app.update();
    assert_eq!(events(&mut app), [Game::Third]);

    set_xy(&mut app, 0.0, 0.0);
    app.update();
    assert_eq!(events(&mut app), [Game::Second, Game::Fourth]);
}

#[test]
fn suppressing_events_preserves_action_edges_and_resumes_delivery_after_removal() {
    let mut app = app();
    let entity = app
        .world_mut()
        .spawn((
            inlet::SuppressInletEvents,
            InputBindings::new().with_action_binding(
                Game::First,
                (
                    ButtonBinding::from(KeyCode::Space),
                    ButtonEventBinding::WhenPressed,
                )
                    .into(),
            ),
        ))
        .id();
    key(&mut app, KeyCode::Space, true);
    app.update();
    assert!(game(&app, entity).just_pressed(&Game::First));
    assert!(event_durations(&mut app).is_empty());
    app.world_mut()
        .entity_mut(entity)
        .remove::<inlet::SuppressInletEvents>();
    app.update();
    assert!(event_durations(&mut app).is_empty());
    key(&mut app, KeyCode::Space, false);
    app.update();
    key(&mut app, KeyCode::Space, true);
    app.update();
    assert_eq!(event_durations(&mut app), [(Game::First, Duration::ZERO)]);
}

#[cfg(feature = "serde")]
#[test]
fn fixed_input_commands_round_trip_and_replace_the_receivers_prior_input() {
    use bevy::time::Fixed;
    use inlet::{FixedInput, InputCommands, PlayerIndex, TriggerValue};

    let mut app = app();
    app.insert_resource(Time::<Fixed>::from_duration(Duration::from_millis(20)));
    let bindings = || {
        InputBindings::new()
            .with_action_binding(Game::First, KeyCode::Space.into())
            .with_dual_value_binding(Game::Second, AxisBinding::gamepad_left_stick())
            .with_action_binding(Game::Third, KeyCode::KeyA.into())
    };
    let sender = app
        .world_mut()
        .spawn((bindings(), FixedInput::<Game>::default(), PlayerIndex(7)))
        .id();
    let receiver = app.world_mut().spawn(bindings()).id();
    let movement = Vec2::new(0.4, -0.7);
    {
        let mut input = app
            .world_mut()
            .get_mut::<InputBindings<Game>>(sender)
            .unwrap();
        assert!(input.press(&Game::First));
        assert!(input.set_dual_value(&Game::Second, movement));
    }
    app.update();
    let commands = app
        .world()
        .get::<FixedInput<Game>>(sender)
        .unwrap()
        .commands(PlayerIndex(7), 42);
    let data = serde_json::to_string(&commands).unwrap();
    let restored: InputCommands<Game> = serde_json::from_str(&data).unwrap();
    assert_eq!(restored.player, 7);
    assert_eq!(restored.tick, 42);
    assert_eq!(restored.actions, commands.actions);
    assert!(
        restored
            .actions
            .contains(&(Game::Second, TriggerValue::DualValue(movement)))
    );

    let mut input = app
        .world_mut()
        .get_mut::<InputBindings<Game>>(receiver)
        .unwrap();
    input.press(&Game::Third);
    restored.apply(&mut input);
    key(&mut app, KeyCode::KeyA, true);
    app.update();
    assert!(game(&app, receiver).just_pressed(&Game::First));
    assert_eq!(game(&app, receiver).get_dual_value(&Game::Second), movement);
    assert!(game(&app, receiver).released(&Game::Third));

    let mut release = restored;
    release.actions.clear();
    release.apply(
        &mut app
            .world_mut()
            .get_mut::<InputBindings<Game>>(receiver)
            .unwrap(),
    );
    app.update();
    assert!(game(&app, receiver).just_released(&Game::First));
    assert_eq!(
        game(&app, receiver).get_dual_value(&Game::Second),
        Vec2::ZERO
    );
}

#[cfg(feature = "testing")]
#[test]
fn test_harness_samples_buttons_and_captures_a_virtual_axis_for_one_source() {
    use inlet::{BevyInputKind, InputCapture, testing};
    let mut app = testing::test_app::<Game>();
    let entity = app
        .world_mut()
        .spawn(
            InputBindings::new()
                .with_action_binding(Game::First, KeyCode::Space.into())
                .with_value_binding(Game::Second, AxisBinding::gamepad_left_trigger().into()),
        )
        .id();

    testing::press_key(&mut app, KeyCode::Space);
    testing::step(&mut app, 1);
    assert!(game(&app, entity).just_pressed(&Game::First));
    testing::release_key(&mut app, KeyCode::Space);
    testing::step(&mut app, 1);
    assert!(game(&app, entity).just_released(&Game::First));

    app.world_mut()
        .entity_mut(entity)
        .insert(InputSource::VIRTUAL_ONLY);
    testing::set_axis(&mut app, entity, GamepadAxis::LeftZ, 0.8);
    app.world_mut()
        .resource_mut::<InputCapture>()
        .begin_for(entity, 0.5);
    testing::step(&mut app, 1);
    assert_eq!(game(&app, entity).get_value(&Game::Second), 0.8);
    testing::press_key(&mut app, KeyCode::Space);
    testing::step(&mut app, 1);
    assert!(app.world().resource::<InputCapture>().is_waiting());
    assert!(!game(&app, entity).pressed(&Game::First));

    testing::set_axis(&mut app, entity, GamepadAxis::LeftZ, 0.3);
    testing::step(&mut app, 1);
    testing::set_axis(&mut app, entity, GamepadAxis::LeftZ, 0.7);
    testing::step(&mut app, 1);
    assert_eq!(
        app.world_mut().resource_mut::<InputCapture>().take(),
        Some(BevyInputKind::from(GamepadAxis::LeftZ)),
    );
}
