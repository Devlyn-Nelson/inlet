//! Context priorities, inputs carried between contexts, and chords across action types.

use std::time::Duration;

use bevy::{
    input::{
        InputPlugin,
        mouse::{MouseScrollUnit, MouseWheel},
    },
    prelude::*,
    time::TimeUpdateStrategy,
};
use inlet::{
    ActiveContexts, ClashStrategy, ContextOptions, ContextPriority, DefaultClashSettings,
    InputBindings, InputContext, InputManagementPlugin,
    axis::{AxisBinding, ValueBinding},
    button::ButtonChord,
};

const BASE: InputContext = InputContext("base");
const TOP: InputContext = InputContext("top");

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Base {
    X,
    Lb,
    Chord,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Top {
    Lb,
    Chord,
}

const LB: KeyCode = KeyCode::KeyL;
const X: KeyCode = KeyCode::KeyX;
const RB: KeyCode = KeyCode::KeyR;

fn app(priority: Option<ContextPriority>, carry_held: bool) -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        InputPlugin,
        InputManagementPlugin::<Base>::new(),
        InputManagementPlugin::<Top>::new(),
    ));
    let id = app
        .world_mut()
        .spawn((
            InputBindings::new()
                .with_context(BASE)
                .with_action_binding(Base::X, X.into())
                .with_action_binding(Base::Lb, LB.into())
                .with_action_binding(
                    Base::Chord,
                    ButtonChord::new(vec![LB.into(), X.into()]).into(),
                ),
            InputBindings::new()
                .with_context(TOP)
                .with_action_binding(Top::Lb, LB.into())
                .with_action_binding(
                    Top::Chord,
                    ButtonChord::new(vec![LB.into(), RB.into()]).into(),
                ),
        ))
        .id();
    app.world_mut()
        .resource_mut::<ActiveContexts>()
        .push(BASE, false);
    if let Some(priority) = priority {
        push(&mut app, priority, carry_held);
    }
    app.update();
    (app, id)
}

fn push(app: &mut App, priority: ContextPriority, carry_held: bool) {
    app.world_mut().resource_mut::<ActiveContexts>().push_with(
        TOP,
        ContextOptions {
            priority,
            carry_held,
        },
    );
}

fn set(app: &mut App, key: KeyCode, down: bool) {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    if down {
        keys.press(key);
    } else {
        keys.release(key);
    }
    app.update();
}

/// Which of base X, base LB, the base chord, top LB and the top chord are pressed.
fn pressed(app: &App, id: Entity) -> [bool; 5] {
    let base = app.world().get::<InputBindings<Base>>(id).unwrap();
    let top = app.world().get::<InputBindings<Top>>(id).unwrap();
    [
        base.pressed(&Base::X),
        base.pressed(&Base::Lb),
        base.pressed(&Base::Chord),
        top.pressed(&Top::Lb),
        top.pressed(&Top::Chord),
    ]
}

#[test]
fn a_chord_hides_shorter_bindings_of_other_action_types() {
    for priority in [ContextPriority::Shared, ContextPriority::OverwriteExact] {
        let (mut app, id) = app(Some(priority), false);
        let shared = priority == ContextPriority::Shared;
        set(&mut app, LB, true);
        assert_eq!(pressed(&app, id), [false, shared, false, true, false]);
        // The chord is on the lower layer, and still wins.
        set(&mut app, X, true);
        assert_eq!(pressed(&app, id), [false, false, true, false, false]);
        // What is left of a chord does not start something else.
        set(&mut app, X, false);
        assert_eq!(pressed(&app, id), [false; 5], "{priority:?}");
        set(&mut app, LB, false);
        set(&mut app, LB, true);
        assert_eq!(pressed(&app, id), [false, shared, false, true, false]);
        // And one on the upper layer.
        set(&mut app, RB, true);
        assert_eq!(pressed(&app, id), [false, false, false, false, true]);
    }
}

#[test]
fn a_consuming_layer_also_takes_chords() {
    let (mut app, id) = app(Some(ContextPriority::Consume), false);
    set(&mut app, LB, true);
    set(&mut app, X, true);
    // Without LB there is no chord below, so X is only X.
    assert_eq!(pressed(&app, id), [true, false, false, true, false]);
}

#[test]
fn an_override_takes_only_what_it_uses() {
    let (mut app, id) = app(Some(ContextPriority::OverwriteExact), false);
    set(&mut app, X, true);
    assert_eq!(pressed(&app, id), [true, false, false, false, false]);
    set(&mut app, X, false);
    set(&mut app, LB, true);
    assert_eq!(pressed(&app, id), [false, false, false, true, false]);
}

#[test]
fn held_inputs_are_carried_into_a_context_when_asked_and_given_back() {
    for carry in [false, true] {
        let (mut app, id) = app(None, false);
        set(&mut app, LB, true);
        assert_eq!(pressed(&app, id), [false, true, false, false, false]);
        push(&mut app, ContextPriority::OverwriteExact, carry);
        app.update();
        app.update();
        assert_eq!(pressed(&app, id)[1..4], [false, false, carry]);
        app.world_mut().resource_mut::<ActiveContexts>().remove(TOP);
        app.update();
        assert_eq!(pressed(&app, id), [false, true, false, false, false]);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum View {
    Zoom,
    X,
}

/// LB + X zooms in and LB + R out. Neither does what X does alone, in the same map or on a lower or higher layer.
#[test]
fn a_chord_on_an_axis_hides_shorter_bindings() {
    for upper in [false, true] {
        let (mut app, id) = app(None, false);
        app.add_plugins(InputManagementPlugin::<View>::new());
        const VIEW: InputContext = InputContext("view");
        let end = |plus: Option<KeyCode>, minus: Option<KeyCode>| {
            AxisBinding::buttons_optional(plus.map(Into::into), minus.map(Into::into))
                .while_held(ButtonChord::new(vec![LB.into()]))
        };
        let zoom = ValueBinding::from_bindings(vec![end(Some(X), None), end(None, Some(RB))]);
        // Without the chord on the same buttons, which would be equal to it.
        app.world_mut().entity_mut(id).insert((
            InputBindings::new()
                .with_context(BASE)
                .with_action_binding(Base::X, X.into())
                .with_action_binding(Base::Lb, LB.into()),
            InputBindings::new()
                .with_context(VIEW)
                .with_value_binding(View::Zoom, zoom)
                .with_action_binding(View::X, X.into()),
        ));
        let mut contexts = app.world_mut().resource_mut::<ActiveContexts>();
        let options = ContextOptions {
            priority: ContextPriority::OverwriteExact,
            carry_held: true,
        };
        contexts.push_with(VIEW, options);
        if !upper {
            contexts.push_with(BASE, options);
        }
        app.update();
        let state = |app: &App| {
            let base = app.world().get::<InputBindings<Base>>(id).unwrap();
            let view = app.world().get::<InputBindings<View>>(id).unwrap();
            (
                view.get_value(&View::Zoom),
                view.pressed(&View::X),
                base.pressed(&Base::X),
                base.pressed(&Base::Lb),
            )
        };
        // X alone is that of the higher layer, and LB alone is free.
        set(&mut app, X, true);
        assert_eq!(state(&app), (0.0, upper, !upper, false));
        set(&mut app, X, false);
        set(&mut app, LB, true);
        assert_eq!(state(&app), (0.0, false, false, true));
        for _ in 0..2 {
            set(&mut app, X, true);
            assert_eq!(state(&app), (1.0, false, false, false), "{upper}");
            app.update();
            assert_eq!(state(&app), (1.0, false, false, false), "{upper}");
            set(&mut app, X, false);
            assert_eq!(state(&app), (0.0, false, false, false));
        }
        set(&mut app, RB, true);
        assert_eq!(state(&app).0, -1.0);
    }
}

/// An app whose time goes on by 10 ms in each update, with a delay of 50 ms.
fn waiting(all: bool) -> (App, Entity) {
    let (mut app, id) = app(Some(ContextPriority::OverwriteExact), false);
    let delay = Some(Duration::from_millis(50));
    let strategy = if all {
        ClashStrategy::BufferAll(delay)
    } else {
        ClashStrategy::BufferClashing(delay)
    };
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        10,
    )))
    .insert_resource(DefaultClashSettings(strategy.into()));
    (app, id)
}

/// Whether the LB + X of the lower layer, and the LB + X + R of the upper one, are pressed.
fn nested(app: &App, id: Entity) -> [bool; 2] {
    [pressed(app, id)[2], pressed(app, id)[4]]
}

/// LB + X on one layer and LB + X + R on another. With time to wait only the longer one happens.
#[test]
fn a_shorter_chord_waits_for_a_longer_one_of_another_map() {
    for all in [false, true] {
        let (mut app, id) = waiting(all);
        app.world_mut().entity_mut(id).insert((
            InputBindings::new().with_context(BASE).with_action_binding(
                Base::Chord,
                ButtonChord::new(vec![LB.into(), X.into()]).into(),
            ),
            InputBindings::new().with_context(TOP).with_action_binding(
                Top::Chord,
                ButtonChord::new(vec![LB.into(), X.into(), RB.into()]).into(),
            ),
        ));
        app.update();
        set(&mut app, LB, true);
        set(&mut app, X, true);
        assert_eq!(nested(&app, id), [false, false]);
        set(&mut app, RB, true);
        for _ in 0..12 {
            assert!(!nested(&app, id)[0], "{all}");
            app.update();
        }
        assert_eq!(nested(&app, id), [false, true]);
        for key in [RB, X, LB] {
            set(&mut app, key, false);
            assert_eq!(nested(&app, id), [false, false]);
        }
        // Nothing follows the shorter one, so it happens after the delay.
        set(&mut app, LB, true);
        set(&mut app, X, true);
        assert_eq!(nested(&app, id), [false, false]);
        for _ in 0..8 {
            app.update();
        }
        assert_eq!(nested(&app, id), [true, false]);
    }
}

/// Only what a chord elsewhere has waits, and only while the map of the chord is active.
#[test]
fn a_single_button_waits_only_for_a_chord_that_can_form() {
    let (mut app, id) = waiting(false);
    app.world_mut().entity_mut(id).insert((
        InputBindings::new()
            .with_context(BASE)
            .with_action_binding(Base::X, X.into())
            .with_action_binding(Base::Lb, LB.into()),
        InputBindings::new().with_context(TOP).with_action_binding(
            Top::Chord,
            ButtonChord::new(vec![LB.into(), RB.into()]).into(),
        ),
    ));
    app.update();
    let base = |app: &App| {
        let state = pressed(app, id);
        [state[0], state[1]]
    };
    set(&mut app, X, true);
    assert_eq!(base(&app), [true, false]);
    set(&mut app, LB, true);
    assert_eq!(base(&app), [true, false]);
    for _ in 0..8 {
        app.update();
    }
    assert_eq!(base(&app), [true, true]);
    set(&mut app, LB, false);
    app.world_mut().resource_mut::<ActiveContexts>().remove(TOP);
    app.update();
    set(&mut app, LB, true);
    assert_eq!(base(&app), [true, true]);
}

/// The mouse moves for single frames, which would all be over before the delay is.
#[test]
fn the_mouse_and_its_wheel_do_not_wait() {
    for all in [false, true] {
        let (mut app, id) = waiting(all);
        app.add_plugins(InputManagementPlugin::<View>::new());
        let wheel = AxisBinding::from(inlet::axis::MouseAxis::ScrollY);
        app.world_mut().entity_mut(id).insert(
            InputBindings::new()
                .with_context(BASE)
                .with_value_binding(View::Zoom, ValueBinding::from_bindings(vec![wheel])),
        );
        app.update();
        let window = app.world_mut().spawn_empty().id();
        for scroll in [1.0, 0.0, 1.0] {
            if scroll != 0.0 {
                app.world_mut().write_message(MouseWheel {
                    unit: MouseScrollUnit::Line,
                    x: 0.0,
                    y: scroll,
                    window,
                    phase: bevy::input::touch::TouchPhase::Moved,
                });
            }
            app.update();
            let view = app.world().get::<InputBindings<View>>(id).unwrap();
            assert_eq!(view.get_value(&View::Zoom) != 0.0, scroll != 0.0, "{all}");
        }
    }
}

/// LB + X below LB + X + R. It never happens while the upper layer is active, and the single buttons still do.
#[test]
fn a_similar_chord_is_off_below_a_longer_one() {
    for (priority, off) in [
        (ContextPriority::Shared, false),
        (ContextPriority::OverwriteExact, false),
        (ContextPriority::OverwriteSimilar, true),
    ] {
        let (mut app, id) = app(Some(priority), true);
        app.world_mut().entity_mut(id).insert(
            InputBindings::new().with_context(TOP).with_action_binding(
                Top::Chord,
                ButtonChord::new(vec![RB.into(), LB.into(), X.into()]).into(),
            ),
        );
        app.update();
        let all = |app: &App| pressed(app, id);
        set(&mut app, LB, true);
        assert_eq!(all(&app), [false, true, false, false, false]);
        set(&mut app, X, true);
        assert_eq!(all(&app)[2], !off, "{priority:?}");
        // As if the chord was not bound.
        assert_eq!(all(&app)[..2], [off, off]);
        set(&mut app, RB, true);
        assert_eq!(all(&app), [false, false, false, false, true]);
        // Without the layer the chord is back.
        app.world_mut().resource_mut::<ActiveContexts>().remove(TOP);
        for key in [RB, X, LB] {
            set(&mut app, key, false);
        }
        set(&mut app, LB, true);
        set(&mut app, X, true);
        assert!(all(&app)[2]);
    }
}

/// An axis on LB + X and LB + R, below LB + X + C. Only its first end is off.
#[test]
fn a_similar_end_of_an_axis_is_off() {
    let (mut app, id) = app(Some(ContextPriority::OverwriteSimilar), false);
    app.add_plugins(InputManagementPlugin::<View>::new());
    let zoom =
        AxisBinding::buttons(X.into(), RB.into()).while_held(ButtonChord::new(vec![LB.into()]));
    let long = ButtonChord::new(vec![LB.into(), X.into(), KeyCode::KeyC.into()]);
    app.world_mut().entity_mut(id).insert((
        InputBindings::new()
            .with_context(BASE)
            .with_value_binding(View::Zoom, ValueBinding::from_bindings(vec![zoom])),
        InputBindings::new()
            .with_context(TOP)
            .with_action_binding(Top::Chord, long.into()),
    ));
    app.update();
    let zoom = |app: &App| {
        let view = app.world().get::<InputBindings<View>>(id).unwrap();
        view.get_value(&View::Zoom)
    };
    set(&mut app, LB, true);
    set(&mut app, X, true);
    assert_eq!(zoom(&app), 0.0);
    set(&mut app, X, false);
    set(&mut app, RB, true);
    assert_eq!(zoom(&app), -1.0);
}

#[test]
fn priority_beats_length_across_shared_contexts_even_after_a_longer_chord_activated() {
    let (mut app, id) = app(Some(ContextPriority::Shared), false);
    let mut base = app.world_mut().get_mut::<InputBindings<Base>>(id).unwrap();
    base.register_action_binding(
        Base::Chord,
        ButtonChord::new(vec![LB.into(), X.into(), KeyCode::KeyY.into()]).into(),
    );
    app.world_mut()
        .get_mut::<InputBindings<Top>>(id)
        .unwrap()
        .register_action_binding(
            Top::Chord,
            ButtonChord::new(vec![LB.into(), RB.into()])
                .with_priority(3)
                .into(),
        );
    app.update();
    for key in [LB, X, KeyCode::KeyY] {
        set(&mut app, key, true);
    }
    assert!(pressed(&app, id)[2]);
    set(&mut app, RB, true);
    assert!(pressed(&app, id)[4]);
    assert!(!pressed(&app, id)[2]);
}

#[test]
fn equal_priority_keeps_shared_chords_and_higher_priority_wins_even_with_clashes_disabled() {
    let (mut app, id) = app(Some(ContextPriority::Shared), false);
    app.insert_resource(DefaultClashSettings(ClashStrategy::Disabled.into()));
    for key in [LB, X, RB] {
        set(&mut app, key, true);
    }
    assert_eq!(pressed(&app, id), [true; 5]);
    let mut base = app.world_mut().get_mut::<InputBindings<Base>>(id).unwrap();
    *base.get_binding_mut(&Base::Chord).unwrap() = inlet::InputBinding::Action(
        ButtonChord::new(vec![LB.into(), X.into()])
            .with_priority(5)
            .into(),
    );
    app.update();
    assert_eq!(pressed(&app, id), [false, false, true, false, false]);
}

#[test]
fn ordered_chord_requires_fresh_suffix_after_wrong_order_or_lost_prefix() {
    let (mut app, id) = app(Some(ContextPriority::Shared), false);
    app.world_mut()
        .get_mut::<InputBindings<Top>>(id)
        .unwrap()
        .register_action_binding(
            Top::Chord,
            ButtonChord::ordered(vec![LB.into(), RB.into()]).into(),
        );
    app.update();
    set(&mut app, RB, true);
    set(&mut app, LB, true);
    assert!(!pressed(&app, id)[4]);
    set(&mut app, RB, false);
    set(&mut app, RB, true);
    assert!(pressed(&app, id)[4]);
    set(&mut app, LB, false);
    set(&mut app, LB, true);
    assert!(!pressed(&app, id)[4]);
}

#[test]
fn simultaneous_ordered_press_requires_repress_if_the_last_button_is_shared() {
    for shared in [false, true] {
        let (mut app, id) = app(Some(ContextPriority::Shared), false);
        app.world_mut()
            .get_mut::<InputBindings<Top>>(id)
            .unwrap()
            .register_action_binding(
                Top::Chord,
                ButtonChord::ordered(vec![LB.into(), RB.into()])
                    .with_priority(2)
                    .into(),
            );
        app.update();
        if shared {
            app.world_mut()
                .get_mut::<InputBindings<Base>>(id)
                .unwrap()
                .register_action_binding(
                    Base::Chord,
                    ButtonChord::new(vec![X.into(), RB.into()]).into(),
                );
            app.update();
            set(&mut app, X, true);
        }
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(LB);
        set(&mut app, RB, true);
        assert_eq!(pressed(&app, id)[4], !shared);
        set(&mut app, RB, false);
        set(&mut app, RB, true);
        assert!(pressed(&app, id)[4]);
    }
}

#[cfg(feature = "serde")]
#[test]
fn configured_chords_round_trip_and_legacy_arrays_keep_defaults() {
    let buttons = vec![LB.into(), X.into()];
    let legacy = serde_json::to_string(&buttons).unwrap();
    assert_eq!(
        serde_json::from_str::<ButtonChord>(&legacy).unwrap(),
        ButtonChord::new(buttons.clone())
    );
    let ordered = ButtonChord::ordered(buttons).with_priority(5);
    let data = serde_json::to_string(&ordered).unwrap();
    assert_eq!(serde_json::from_str::<ButtonChord>(&data).unwrap(), ordered);
    // RON is stricter about enums in formats that have no tags.
    let stick = inlet::button::BevyAxisButton::stick_as_dpad(
        GamepadAxis::RightStickY,
        inlet::button::StickDirection::Negative,
    );
    let mixed = vec![GamepadButton::LeftTrigger.into(), stick.into(), X.into()];
    for chord in [
        ButtonChord::new(mixed.clone()),
        ButtonChord::ordered(mixed).with_priority(4),
    ] {
        let data = ron::to_string(&chord).unwrap();
        assert_eq!(
            ron::from_str::<ButtonChord>(&data).unwrap(),
            chord,
            "{data}"
        );
    }
}

#[test]
fn a_defeated_chord_does_not_claim_its_other_buttons() {
    let (mut app, id) = app(Some(ContextPriority::Shared), false);
    app.world_mut().entity_mut(id).insert(
        InputBindings::new()
            .with_context(BASE)
            .with_action_binding(
                Base::Chord,
                ButtonChord::new(vec![LB.into(), X.into()])
                    .with_priority(3)
                    .into(),
            )
            .with_action_binding(
                Base::X,
                ButtonChord::new(vec![X.into(), RB.into()])
                    .with_priority(2)
                    .into(),
            )
            .with_action_binding(
                Base::Lb,
                ButtonChord::new(vec![RB.into(), KeyCode::KeyY.into()]).into(),
            ),
    );
    app.update();
    for key in [LB, X, RB, KeyCode::KeyY] {
        set(&mut app, key, true);
    }
    let base = app.world().get::<InputBindings<Base>>(id).unwrap();
    assert!(base.pressed(&Base::Chord));
    assert!(!base.pressed(&Base::X));
    assert!(base.pressed(&Base::Lb));
}

#[test]
fn ordered_guards_require_a_fresh_press_for_contexts_and_axes() {
    let (mut app, id) = app(None, false);
    app.add_plugins(InputManagementPlugin::<View>::new());
    let guard = ButtonChord::ordered(vec![LB.into(), RB.into()]);
    app.world_mut()
        .resource_mut::<ActiveContexts>()
        .push_while_held(TOP, false, guard.clone());
    app.world_mut().entity_mut(id).insert((
        InputBindings::new()
            .with_context(TOP)
            .with_action_binding(Top::Lb, KeyCode::KeyY.into()),
        InputBindings::new().with_value_binding(
            View::Zoom,
            ValueBinding::from_bindings(vec![
                AxisBinding::buttons_optional(Some(X.into()), None)
                    .while_held(guard.with_priority(2)),
            ]),
        ),
    ));
    let zoom = |app: &App| {
        app.world()
            .get::<InputBindings<View>>(id)
            .unwrap()
            .get_value(&View::Zoom)
    };
    set(&mut app, RB, true);
    set(&mut app, LB, true);
    set(&mut app, X, true);
    set(&mut app, KeyCode::KeyY, true);
    assert!(!pressed(&app, id)[3]);
    assert_eq!(zoom(&app), 0.0);
    set(&mut app, KeyCode::KeyY, false);
    set(&mut app, RB, false);
    set(&mut app, RB, true);
    set(&mut app, KeyCode::KeyY, true);
    assert!(pressed(&app, id)[3]);
    assert_eq!(zoom(&app), 1.0);
    assert!(!pressed(&app, id)[2]);
}

/// An ordered chord of LB and X on an end of an axis, made by a guard with both. X alone, X before LB and other
/// chords behave as for a chord on an action.
#[test]
fn an_ordered_chord_can_be_the_end_of_an_axis() {
    let (mut app, id) = app(None, false);
    app.add_plugins(InputManagementPlugin::<View>::new());
    let end = |priority| {
        let chord = ButtonChord::ordered(vec![LB.into(), X.into()]).with_priority(priority);
        let end = AxisBinding::buttons_optional(Some(X.into()), None).while_held(chord);
        ValueBinding::from_bindings(vec![end])
    };
    let long = ButtonChord::new(vec![LB.into(), X.into(), RB.into()]);
    app.world_mut().entity_mut(id).insert((
        InputBindings::new()
            .with_context(BASE)
            .with_action_binding(Base::X, X.into())
            .with_action_binding(Base::Chord, long.into()),
        InputBindings::new()
            .with_context(BASE)
            .with_value_binding(View::Zoom, end(1)),
    ));
    app.update();
    let state = |app: &App| {
        let base = app.world().get::<InputBindings<Base>>(id).unwrap();
        let view = app.world().get::<InputBindings<View>>(id).unwrap();
        (
            view.get_value(&View::Zoom),
            base.pressed(&Base::X),
            base.pressed(&Base::Chord),
        )
    };
    set(&mut app, X, true);
    set(&mut app, LB, true);
    assert_eq!(state(&app), (0.0, true, false));
    set(&mut app, X, false);
    set(&mut app, X, true);
    assert_eq!(state(&app), (1.0, false, false));
    // A longer chord wins, unless this one has a higher priority.
    set(&mut app, RB, true);
    assert_eq!(state(&app), (0.0, false, true));
    for key in [RB, X, LB] {
        set(&mut app, key, false);
    }
    app.world_mut()
        .get_mut::<InputBindings<View>>(id)
        .unwrap()
        .register_value_binding(View::Zoom, end(2));
    app.update();
    for key in [LB, X, RB] {
        set(&mut app, key, true);
    }
    assert_eq!(state(&app), (1.0, false, false));
}

/// An ordered guard of two buttons before an end claims all three.
#[test]
fn an_ordered_guard_claims_its_inputs() {
    let (mut app, id) = app(None, false);
    app.add_plugins(InputManagementPlugin::<View>::new());
    let guard = ButtonChord::ordered(vec![LB.into(), RB.into()]);
    let end = AxisBinding::buttons_optional(Some(X.into()), None).while_held(guard);
    app.world_mut().entity_mut(id).insert(
        InputBindings::new()
            .with_context(BASE)
            .with_value_binding(View::Zoom, ValueBinding::from_bindings(vec![end])),
    );
    app.update();
    for key in [LB, RB, X] {
        set(&mut app, key, true);
    }
    // LB + X of the base layer is shorter.
    assert_eq!(pressed(&app, id)[..3], [false; 3]);
}
