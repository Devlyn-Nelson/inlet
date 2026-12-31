use bevy::{
    input::{
        ButtonState, InputPlugin,
        keyboard::{Key, KeyboardFocusLost, KeyboardInput},
    },
    prelude::*,
};
use inlet::{
    ActiveContexts, ContextText, InputBindings, InputContext, InputManagementPlugin, PlayerIndex,
    axis::AxisBinding,
};

const GAME: InputContext = InputContext("game");
const CHAT: InputContext = InputContext("chat");
const OVERLAY: InputContext = InputContext("overlay");

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Game {
    OpenChat,
    Move,
    Interact,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Chat {
    Submit,
}

#[derive(Default, Resource)]
struct Typed(String);

fn setup() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        InputPlugin,
        InputManagementPlugin::<Game>::new(),
        InputManagementPlugin::<Chat>::new(),
    ));
    app
}

fn key(app: &mut App, code: KeyCode, text: &str, state: ButtonState, repeat: bool) {
    app.world_mut().write_message(KeyboardInput {
        key_code: code,
        logical_key: Key::Character(text.into()),
        state,
        repeat,
        text: state.is_pressed().then(|| text.into()),
        window: Entity::PLACEHOLDER,
    });
}

fn press(app: &mut App, code: KeyCode, text: &str) {
    key(app, code, text, ButtonState::Pressed, false);
}

fn release(app: &mut App, code: KeyCode, text: &str) {
    key(app, code, text, ButtonState::Released, false);
}

fn collect_text(mut text: ContextText, mut typed: ResMut<Typed>) {
    for event in text.read(CHAT) {
        if let Some(value) = &event.text {
            typed.0.push_str(value);
        }
    }
    assert!(text.read(CHAT).next().is_none());
}

fn route_chat(
    game: Single<&InputBindings<Game>>,
    chat: Single<&InputBindings<Chat>>,
    mut layers: ResMut<ActiveContexts>,
) {
    if game.just_pressed(&Game::OpenChat) {
        layers.push_exclusive(CHAT);
    }
    if chat.just_pressed(&Chat::Submit) {
        layers.remove(CHAT);
    }
}

#[test]
fn opening_chat_suppresses_all_held_keys_until_release_but_accepts_new_keys() {
    let mut app = setup();
    app.init_resource::<Typed>()
        .add_systems(Update, (route_chat, collect_text).chain());
    let player = app
        .world_mut()
        .spawn((
            InputBindings::new()
                .with_context(GAME)
                .with_action_binding(Game::OpenChat, KeyCode::KeyT.into())
                .with_action_binding(Game::Move, KeyCode::KeyW.into())
                .with_action_binding(Game::Interact, KeyCode::Enter.into()),
            InputBindings::new()
                .with_context(CHAT)
                .with_action_binding(Chat::Submit, KeyCode::Enter.into()),
        ))
        .id();
    app.world_mut()
        .resource_mut::<ActiveContexts>()
        .push(GAME, false);
    app.update();

    press(&mut app, KeyCode::KeyT, "t");
    press(&mut app, KeyCode::KeyJ, "j");
    app.update();
    assert!(app.world().resource::<ActiveContexts>().contains(CHAT));
    assert_eq!(app.world().resource::<Typed>().0, "");

    // An OS can keep sending text repeats without a release between updates.
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        std::time::Duration::from_millis(100),
    ));
    for _ in 0..10 {
        key(&mut app, KeyCode::KeyT, "t", ButtonState::Pressed, true);
        key(&mut app, KeyCode::KeyJ, "j", ButtonState::Pressed, true);
        app.update();
    }
    assert_eq!(app.world().resource::<Typed>().0, "");

    press(&mut app, KeyCode::KeyW, "w");
    app.update();
    assert_eq!(app.world().resource::<Typed>().0, "w");
    assert!(
        !app.world()
            .get::<InputBindings<Game>>(player)
            .unwrap()
            .pressed(&Game::Move)
    );

    release(&mut app, KeyCode::KeyT, "t");
    press(&mut app, KeyCode::KeyT, "t");
    app.update();
    assert_eq!(app.world().resource::<Typed>().0, "wt");
    key(&mut app, KeyCode::KeyT, "t", ButtonState::Pressed, true);
    app.update();
    assert_eq!(app.world().resource::<Typed>().0, "wtt");

    press(&mut app, KeyCode::Enter, "\r");
    app.update();
    assert!(!app.world().resource::<ActiveContexts>().contains(CHAT));
    assert_eq!(app.world().resource::<Typed>().0, "wtt");
    app.update();
    let game = app.world().get::<InputBindings<Game>>(player).unwrap();
    assert!(!game.pressed(&Game::Interact));
    assert!(!game.pressed(&Game::Move));

    release(&mut app, KeyCode::Enter, "\r");
    app.update();
    press(&mut app, KeyCode::Enter, "\r");
    app.update();
    assert!(
        app.world()
            .get::<InputBindings<Game>>(player)
            .unwrap()
            .just_pressed(&Game::Interact)
    );
}

#[test]
fn exclusive_context_without_bindings_suspends_every_lower_layer() {
    let mut app = setup();
    let desktop = app
        .world_mut()
        .spawn((
            PlayerIndex(0),
            InputBindings::new().with_dual_value_binding(
                Game::Move,
                (AxisBinding::keyboard_da(), AxisBinding::keyboard_ws()).into(),
            ),
        ))
        .id();
    let other = app
        .world_mut()
        .spawn((
            PlayerIndex(1),
            InputBindings::new()
                .with_context(GAME)
                .with_action_binding(Game::Move, KeyCode::KeyW.into()),
        ))
        .id();
    let above = app
        .world_mut()
        .spawn((
            PlayerIndex(1),
            InputBindings::new()
                .with_context(OVERLAY)
                .with_action_binding(Chat::Submit, KeyCode::KeyW.into()),
        ))
        .id();

    app.world_mut()
        .resource_mut::<ActiveContexts>()
        .push(GAME, false);
    app.update();
    press(&mut app, KeyCode::KeyW, "w");
    app.update();
    assert!(
        app.world()
            .get::<InputBindings<Game>>(desktop)
            .unwrap()
            .pressed(&Game::Move)
    );
    assert!(
        app.world()
            .get::<InputBindings<Game>>(other)
            .unwrap()
            .pressed(&Game::Move)
    );

    {
        let mut contexts = app.world_mut().resource_mut::<ActiveContexts>();
        contexts.push_exclusive(CHAT);
        contexts.push(OVERLAY, false);
    }
    release(&mut app, KeyCode::KeyW, "w");
    app.update();
    press(&mut app, KeyCode::KeyW, "w");
    app.update();
    assert_eq!(
        app.world()
            .get::<InputBindings<Game>>(desktop)
            .unwrap()
            .get_dual_value(&Game::Move),
        Vec2::ZERO
    );
    assert!(
        !app.world()
            .get::<InputBindings<Game>>(other)
            .unwrap()
            .pressed(&Game::Move)
    );
    assert!(
        app.world()
            .get::<InputBindings<Chat>>(above)
            .unwrap()
            .just_pressed(&Chat::Submit)
    );

    {
        let mut contexts = app.world_mut().resource_mut::<ActiveContexts>();
        assert_eq!(contexts.pop(), Some(OVERLAY));
        assert_eq!(contexts.pop(), Some(CHAT));
    }
    app.update();
    assert!(
        !app.world()
            .get::<InputBindings<Game>>(other)
            .unwrap()
            .pressed(&Game::Move)
    );
    release(&mut app, KeyCode::KeyW, "w");
    app.update();
    press(&mut app, KeyCode::KeyW, "w");
    app.update();
    assert!(
        app.world()
            .get::<InputBindings<Game>>(other)
            .unwrap()
            .just_pressed(&Game::Move)
    );
}

#[test]
fn text_only_reaches_active_contexts_and_other_bevy_readers_still_receive_messages() {
    #[derive(Default, Resource)]
    struct Raw(usize);
    let mut app = setup();
    app.init_resource::<Typed>()
        .init_resource::<Raw>()
        .add_systems(
            Update,
            (
                collect_text,
                |mut input: MessageReader<KeyboardInput>, mut raw: ResMut<Raw>| {
                    raw.0 += input.read().count();
                },
            ),
        );

    press(&mut app, KeyCode::KeyT, "t");
    app.update();
    assert_eq!(app.world().resource::<Typed>().0, "");
    assert_eq!(app.world().resource::<Raw>().0, 1);

    app.world_mut()
        .resource_mut::<ActiveContexts>()
        .push(CHAT, false);
    key(&mut app, KeyCode::KeyT, "t", ButtonState::Pressed, true);
    app.update();
    assert_eq!(app.world().resource::<Typed>().0, "");
    assert_eq!(app.world().resource::<Raw>().0, 2);

    app.world_mut().write_message(KeyboardFocusLost);
    app.update();
    press(&mut app, KeyCode::KeyT, "t");
    app.update();
    assert_eq!(app.world().resource::<Typed>().0, "t");

    app.world_mut()
        .resource_mut::<ActiveContexts>()
        .push_exclusive(OVERLAY);
    press(&mut app, KeyCode::KeyX, "x");
    app.update();
    assert_eq!(app.world().resource::<Typed>().0, "t");

    app.world_mut().resource_mut::<ActiveContexts>().pop();
    key(&mut app, KeyCode::KeyX, "x", ButtonState::Pressed, true);
    press(&mut app, KeyCode::KeyA, "a");
    app.update();
    assert_eq!(app.world().resource::<Typed>().0, "ta");
}
