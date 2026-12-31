use bevy::{input::InputPlugin, prelude::*};
use inlet::{InputBinding, InputBindings, InputManagementPlugin, button::ActionBinding};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        InputPlugin,
        InputManagementPlugin::<&'static str>::new(),
    ));
    app
}

fn binding(key: KeyCode) -> InputBinding {
    InputBinding::Action(ActionBinding::from(key))
}

#[test]
fn registering_or_replacing_an_equal_held_binding_does_not_press_again() {
    let mut app = app();
    let player = app
        .world_mut()
        .spawn(InputBindings::new().with_action_binding("toggle", KeyCode::KeyA.into()))
        .id();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyA);
    app.update();
    assert!(
        app.world()
            .get::<InputBindings<&str>>(player)
            .unwrap()
            .just_pressed(&"toggle")
    );

    for replace_all in [false, true] {
        let mut map = app
            .world_mut()
            .get_mut::<InputBindings<&str>>(player)
            .unwrap();
        if replace_all {
            map.replace_bindings([("toggle", binding(KeyCode::KeyA))]);
        } else {
            map.register_binding("toggle", binding(KeyCode::KeyA));
        }
        app.update();
        let map = app.world().get::<InputBindings<&str>>(player).unwrap();
        assert!(map.pressed(&"toggle"));
        assert!(!map.just_pressed(&"toggle"));
    }
}

#[test]
fn a_changed_binding_waits_for_release_without_blocking_another_action() {
    let mut app = app();
    let player = app
        .world_mut()
        .spawn(
            InputBindings::new()
                .with_action_binding("jump", KeyCode::KeyA.into())
                .with_action_binding("look", KeyCode::KeyB.into()),
        )
        .id();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyB);
    app.update();

    app.world_mut()
        .get_mut::<InputBindings<&str>>(player)
        .unwrap()
        .replace_bindings([
            ("look", binding(KeyCode::KeyB)),
            ("jump", binding(KeyCode::KeyB)),
        ]);
    app.update();
    let map = app.world().get::<InputBindings<&str>>(player).unwrap();
    assert!(map.pressed(&"look"));
    assert!(!map.just_pressed(&"look"));
    assert!(map.released(&"jump"));

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::KeyB);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyB);
    app.update();
    assert!(
        app.world()
            .get::<InputBindings<&str>>(player)
            .unwrap()
            .just_pressed(&"jump")
    );
}
