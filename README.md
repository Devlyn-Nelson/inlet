# inlet

<!-- cargo-rdme start -->

Inlet maps keyboard, mouse, gamepad, touch, and virtual inputs to named
actions in Bevy 0.20. Keep game systems reading actions such as `Jump` or
`Move` so a remap, a controller, or a replay can drive the same gameplay.

See the [migration guides](https://github.com/Devlyn-Nelson/inlet/blob/main/MIGRATING.md)
for upgrades between releases.

- [Start with a map](#quick-start)
- [Bindings and events](#bindings-and-events) and [chords and combos](#chords-and-combos)
- [Menus, vehicles, and input contexts](#menus-vehicles-and-input-contexts) and [text fields](#chat-and-console-text)
- [Local multiplayer and device prompts](#local-multiplayer-and-device-prompts)
- [Rebinding and saving controls](#rebinding-and-saving-controls)
- [Tests, AI, and replays](#tests-ai-and-replays) and [fixed ticks](#fixed-ticks-and-input-commands)
- [Cargo features](#cargo-features) and [examples](#examples)

### Quick start

Install one `InputManagementPlugin` per action enum. Attach
`InputBindings` to each controlled entity. An entity can carry maps
for several action enums, such as gameplay, menus, and vehicles.

```rust
use bevy::{input::InputPlugin, prelude::*};
use inlet::{InputBindings, InputManagementPlugin, axis::AxisBinding};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Action {
    Jump,
    Move,
}

let mut app = App::new();
app.add_plugins((MinimalPlugins, InputPlugin, InputManagementPlugin::<Action>::new()));

let controls = InputBindings::new()
    .with_action_binding(
        Action::Jump,
        vec![KeyCode::Space.into(), GamepadButton::South.into()].into(),
    )
    .with_dual_value_binding(
        Action::Move,
        (AxisBinding::keyboard_da(), AxisBinding::keyboard_ws()).into(),
    );
let player = app.world_mut().spawn(controls).id();

// Simulate Space in this example.
app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Space);
app.update();

let input = app.world().get::<InputBindings<Action>>(player).unwrap();
assert!(input.just_pressed(&Action::Jump));
assert_eq!(input.get_dual_value(&Action::Move), Vec2::ZERO);
```

A game using Bevy's `DefaultPlugins` already has `InputPlugin`. Read
resolved actions in `Update`, or order a `PreUpdate` reader after
`InletSystems::All`. An action's playback, repeat, and combo timing
normally use Bevy's real-time clock.

### Bindings and events

| Binding | Read it with | Example use |
| --- | --- | --- |
| `ActionBinding` | `just_pressed`, `pressed`, `just_released` | Jump once on press or aim while held |
| `ValueBinding` | `get_value` | Throttle, zoom, or horizontal look |
| `DualValueBinding` | `get_dual_value` | Movement, aiming, or a menu cursor |

A nonzero axis also has button-style press and release edges. A dual
axis's scalar value is its vector length. Use `InputBindings::action_state`
when a controls menu needs to distinguish an unbound action (`None`)
from a bound action that is released.

Use `KeyCode` for a physical key position, such as WASD movement across
keyboard layouts. Use Bevy's logical `Key` for a character-based shortcut.
`axis::AxisBinding` provides keyboard pairs, mouse motion and scroll,
gamepad sticks and triggers, and raw `TouchAxis` coordinates or motion.
Mouse and touch deltas are raw values. Inlet's touch axes follow the
active contact with the lowest ID. For a digital touch binding, use
`BevyInputKind::Button(BevyButtonKind::Touch)`.

#### Combining and shaping axes

Modifiers run in order on each input before aggregation. The action's
own modifiers run on the result. Use a dead zone to suppress drift,
inversion for camera preferences, and sensitivity for different input
scales. The `AxisAggregation` policies apply
per axis.

- `Average` averages the nonzero inputs and is the default.
- `MaxAbs` takes the strongest input, with ties resolved in binding order.
  This keeps a slightly tilted stick from slowing full-speed keyboard movement.
- `SumClamped` adds inputs and clamps the result to `-1.0..=1.0`.

A radial dead zone uses the final vector's length. It keeps a movement
stick's neutral region round, and preserves vectors outside that region.

```rust
use inlet::axis::{AxisAggregation, AxisBinding, DualValueBinding};

let movement = DualValueBinding::from((
    vec![AxisBinding::keyboard_da(), AxisBinding::gamepad_left_stick_x()],
    vec![AxisBinding::keyboard_ws(), AxisBinding::gamepad_left_stick_y()],
))
.with_aggregation(AxisAggregation::MaxAbs)
.with_radial_dead_zone(0.15);
```

#### Holds, repeat, and messages

Polling is convenient when applying movement every update. Use an
`InletEvent` message when systems need to react to a press, a release,
a charge threshold, or repeated menu navigation. Read messages with
`MessageReader<InletEvent<Action>>`. Each message contains the action,
player index, typed `TriggerValue`, and timing information.

- `WhenPressed` fires on the press edge. `WhilePressed` fires every
  update while held, including the first.
- `WhenReleased` includes the completed hold duration. Use it for an
  attack whose power depends on how long the player held the button.
- `when_pressed_for(duration)` fires once when a hold reaches the
  threshold and rearms on release. Use it for a charged jump.
  `WhilePressedFor` and `PressedRange` cover sustained or bounded holds.
  `CapturePressDuration` reports the ongoing hold after the first update.
- `RepeatAfter { delay, rate }` fires on press, waits for the delay, then
  emits at most once per update at the given rate. It suits inventory
  navigation. `with_auto_hold` on an action binding extends short
  presses to a minimum duration.
- `AxisEvent` can report a transition to nonzero or
  zero, any change, every nonzero update, or a custom predicate. Use
  `WhenChanged` for a slider that updates only when the throttle changes.

This map turns a downward stick tilt into a repeating menu action. The
stick presses at a magnitude of 0.5 and releases at 0.3, so small
fluctuations near the press threshold leave the menu selection stable.

```rust
use std::time::Duration;
use bevy::prelude::{GamepadAxis, KeyCode, Local, MessageReader};
use inlet::{
    InletEvent, InputBindings,
    button::{BevyAxisButton, ButtonBinding, ButtonEventBinding, StickDirection},
};

let down = BevyAxisButton::stick_as_dpad(GamepadAxis::LeftStickY, StickDirection::Negative);
let menu = InputBindings::new().with_action_binding(
    "next_item",
    (
        vec![KeyCode::ArrowDown.into(), ButtonBinding::Single(down.into())],
        ButtonEventBinding::RepeatAfter {
            delay: Duration::from_millis(350),
            rate: Duration::from_millis(100),
        },
    ).into(),
);

// Add this reader to Update in the inventory screen.
fn advance_selection(mut events: MessageReader<InletEvent<&'static str>>, mut row: Local<usize>) {
    for event in events.read() {
        if event.kind == "next_item" {
            *row = (*row + 1) % 8;
        }
    }
}
```

Use `SuppressInletEvents` when a map should still resolve and expose
actions through polling, such as a local replay ghost with its own
movement system.

### Chords and combos

A `ButtonChord` stays active while all its buttons
are held. `ButtonChord::new` accepts any press order, such as Shift + E
for a special interaction. Use `ButtonChord::ordered` when the player
must hold a modifier before pressing the next button.

For example, a shared targeting context can capture LB → LT for a
precision shot while leaving other gameplay bindings available.

```rust
use bevy::prelude::GamepadButton;
use inlet::{ActiveContexts, InputBindings, InputContext, button::ButtonChord};

let targeting = InputContext("targeting");
let shot = ButtonChord::ordered(vec![
    GamepadButton::LeftTrigger.into(),  // LB
    GamepadButton::LeftTrigger2.into(), // LT
]).with_priority(3);
let map = InputBindings::new().with_context(targeting)
    .with_action_binding("precision_shot", shot.into());
let mut contexts = ActiveContexts::default();
contexts.push(targeting, false);
```

Pressing LT first requires releasing and pressing LT again while holding
LB. Releasing LB also invalidates the held LT. Presses in the same update
count together unless another held chord uses LT. In that case, press LT
again while holding LB. Use `with_ordered(false)` to allow either order.

Priority defaults to 1. A held chord consumes its inputs from lower
priorities across the player's active maps, even with clashes disabled.
A priority 3 chord beats a longer priority 2 chord. Equal priorities
follow the usual clash and context rules. Single buttons have priority 1.
The demo offers levels 1–5 and the API accepts any positive `u8`.

A `ButtonCombo` matches an ordered sequence of
press edges, such as an arrow-key cheat code. A repeated step requires
a fresh press.

Use `ClashSettings` to choose how overlapping bindings compete.

| Strategy | Effect |
| --- | --- |
| `Unbuffered` (default) | Resolves immediately and favors the longer active chord at equal priority. |
| `BufferClashing(delay)` | Waits on shared inputs or chord members to give a chord time to form. |
| `BufferAll(delay)` | Buffers all inputs. |
| `Disabled` | Lets overlapping button bindings activate together. |

The strategies look at all active maps of a player, so a shorter chord
also waits for a longer one of another action type. The mouse and its
wheel never wait, since they are not held. `None` as a buffer delay means
one update. A tap released before the buffer expires is discarded. Turn on chord regression to let a shorter
binding regain a still-held key after a longer chord releases. Use
`DefaultClashSettings` as a resource, or add a `ClashSettings`
component to override it on an entity.

`ComboSettings` controls the time between steps (250 ms by default),
whether a new press outside the sequence interrupts it, and whether
adjacent steps must release. An unrelated hold leaves combo progress alone. Use `DefaultComboSettings` or an entity's
`ComboSettings` component to change the defaults.

Use `ActionCombo` when a sequence should follow remapped actions,
regardless of which device generated them. For example, dash then jump
can launch a diagonal jump on both keyboard and controller. Register
each step and an output button on the same entity and action map.
An action combo can feed another action combo, with cycles rejected at
registration.

```rust
use std::time::Duration;
use bevy::prelude::{GamepadButton, KeyCode};
use inlet::{ActionCombo, ComboSettings, InputBindings, button::{ActionBinding, ButtonEventBinding}};

let mut map = InputBindings::new()
    .with_action_binding("dash", vec![KeyCode::ShiftLeft.into(), GamepadButton::East.into()].into())
    .with_action_binding("jump", vec![KeyCode::Space.into(), GamepadButton::South.into()].into())
    .with_action_binding(
        "diagonal_jump",
        ActionBinding::new(vec![], ButtonEventBinding::WhenPressed),
    );

map.register_action_combo(
    "diagonal_jump",
    ActionCombo::new(["dash", "jump"])
        .with_settings(ComboSettings::default().with_tolerance(Duration::from_millis(350))),
).unwrap();
```

### Menus, vehicles, and input contexts

Name related maps with `InputBindings::with_context`. Activate the
name using `ActiveContexts::push`. Contexts work across action enums,
so a pause screen can cover movement, camera, and interaction maps.
The top layer has priority. Maps without a context sit below all named
layers and need no activation.

- `push(context, true)` consumes inputs bound by that context for
  lower layers of the same `PlayerIndex`. Unbound inputs reach lower
  layers. For example, an inventory can take the D-pad while leaving
  camera look available.
- `push(context, false)` lets the named context and lower layers share
  inputs. Use it for an overlay that should observe a shortcut.
- `push_exclusive(context)` suspends
  every lower map, including unnamed maps, for all players. The context
  can be empty. Use it for a console or another app-wide modal.
- `remove(context)` deactivates a named layer. `pop()` removes the top
  layer. To pause all maps in a named gameplay context, remove that
  context and push it again on resume.
- `set_context(None)` detaches a map from its layer and puts it back
  among the maps that need no activation.

A deactivated map clears its state and combo progress. Held buttons
stay blocked through a layer switch until they are released. This keeps
the Escape press that closes a settings page from also closing the
pause menu. Analog values can carry across the switch. Use
`axis::AxisBinding::wait_for_neutral_on_activation` when a stick
should return to neutral first, such as when handing control back to a
vehicle.

```rust
use bevy::{input::InputPlugin, prelude::*};
use inlet::{ActiveContexts, InputBindings, InputContext, InputManagementPlugin};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Game { Pause }
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Menu { Close }

const GAMEPLAY: InputContext = InputContext("gameplay");
const INVENTORY: InputContext = InputContext("inventory");

let mut app = App::new();
app.add_plugins((
    MinimalPlugins, InputPlugin,
    InputManagementPlugin::<Game>::new(), InputManagementPlugin::<Menu>::new(),
));
let player = app.world_mut().spawn((
    InputBindings::new().with_context(GAMEPLAY)
        .with_action_binding(Game::Pause, KeyCode::Escape.into()),
    InputBindings::new().with_context(INVENTORY)
        .with_action_binding(Menu::Close, KeyCode::Escape.into()),
)).id();
{
    let mut contexts = app.world_mut().resource_mut::<ActiveContexts>();
    contexts.push(GAMEPLAY, false);
    contexts.push(INVENTORY, true);
}
app.update();
app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
app.update();
assert!(app.world().get::<InputBindings<Menu>>(player).unwrap().just_pressed(&Menu::Close));

app.world_mut().resource_mut::<ActiveContexts>().remove(INVENTORY);
app.update();
assert!(!app.world().get::<InputBindings<Game>>(player).unwrap().pressed(&Game::Pause));
```

For a single entity and action map, insert
`DisableInputManager<K>` to disable it and
remove that component to resume. Use `InletSystems::<Action>::map()`
with `run_if` to gate one action enum across entities. Both paths
clear state and require held buttons to release on resume.

#### Swap ways to play, and share buttons

Use `push_with` for contexts that replace each other or lie over another
during play. The priority says what lower layers still get:

| `ContextPriority` | Lower layers |
| --- | --- |
| `Shared` (default) | See the same inputs. Overlapping bindings of both layers act. |
| `OverwriteExact` | Lose a button while a binding of this layer uses it. |
| `OverwriteSimilar` | Also disables lower chords contained in a longer chord of this layer while it is active. |
| `Consume` | Lose every input that this layer binds. Use it for menus. |

With LB + X + Up on an `OverwriteSimilar` layer, LB + X below never acts on
the way to it. Single buttons below still do. `carry_held` lets a button that
is held already count when the context starts, so a player who holds Space
while falling into water swims up without pressing it again. Leave it off
when a menu closes.

With equal priorities and the default clash strategy, a chord wins over
shorter bindings on its buttons in every map of the
player, also between action types and layers. LB + X for a flashlight
doesn't also fire the weapon that is on X, and what is still held of the
chord does nothing until it is released. A `Consume` layer, like
`push(context, true)`, takes its inputs from lower chords as well.

```rust
use inlet::{ActiveContexts, ContextOptions, ContextPriority, InputContext};

const WALKING: InputContext = InputContext("walking");
const SWIMMING: InputContext = InputContext("swimming");

fn enter_water(contexts: &mut ActiveContexts) {
    contexts.push_with(SWIMMING, ContextOptions {
        priority: ContextPriority::OverwriteExact,
        carry_held: true,
    });
}
```

#### Chat and console text

When the player opens chat, push an exclusive context in `Update` or
after `InletSystems::All` in `PreUpdate`. This prevents movement and
gameplay shortcuts while the field is open. Use `ContextText::read`
in the widget to receive filtered Bevy keyboard messages. The first
messages arrive on the next input update. An opening key such as T,
along with any other key already held, stays filtered until release.
The player can type with other keys immediately, and ordinary repeats
still work after a fresh press. Give the modal its own submit or cancel
binding, then remove its context when the player closes it.

Text editing, cursor movement, clipboard, and IME belong to the widget.
Bevy's raw keyboard messages remain available to other readers. Use
`ContextText` for the text field so the raw opener or its repeats do
not get inserted into the field.

```rust
use bevy::prelude::*;
use inlet::{ActiveContexts, ContextText, InputBindings, InputContext, InputManagementPlugin};

const CHAT: InputContext = InputContext("chat");
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Game { OpenChat }
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Chat { Submit }

let mut app = App::new();
app.add_plugins((
    MinimalPlugins,
    bevy::input::InputPlugin,
    InputManagementPlugin::<Game>::new(),
    InputManagementPlugin::<Chat>::new(),
));
app.init_resource::<Draft>().add_systems(Update, (chat_controls, read_chat).chain());
app.world_mut().spawn((
    InputBindings::new().with_action_binding(Game::OpenChat, KeyCode::KeyT.into()),
    InputBindings::new().with_context(CHAT).with_action_binding(Chat::Submit, KeyCode::Enter.into()),
));

#[derive(Resource, Default)]
struct Draft(String);

fn chat_controls(
    game: Single<&InputBindings<Game>>,
    chat: Single<&InputBindings<Chat>>,
    mut contexts: ResMut<ActiveContexts>,
) {
    if game.just_pressed(&Game::OpenChat) {
        contexts.push_exclusive(CHAT);
    } else if chat.just_pressed(&Chat::Submit) {
        contexts.remove(CHAT);
    }
}

fn read_chat(mut text: ContextText, mut draft: ResMut<Draft>) {
    for event in text.read(CHAT) {
        if event.state.is_pressed() && let Some(chars) = &event.text {
            draft.0.push_str(chars);
        }
    }
}
```

#### Route a stick or mouse while a button is held

Use `AxisBinding::while_held` for one axis or
`DualValueBinding::while_held` for a pair in the same map. For example,
holding LB can give a scout drone the player's left stick. The longest
matching guard wins, so LB + RB can select a third mode. The axis moves
to the guarded binding on press and returns on release, even if it's
already deflected. Use `wait_until_centered` on the guarded binding to
require neutral before the previous binding resumes.

A pair of buttons can be guarded too, which makes chords of its ends:
`AxisBinding::buttons_optional(Some(x), None).while_held(lb)` is +1 for
LB + X. Like any chord it hides what X does alone, in every map of the
player. For an order that includes X, give `while_held` the whole chord,
`ButtonChord::ordered` of LB and X.

Use `ActionBinding::mode_switch` when the HUD or camera should respond
to the guard itself, even at a standstill. The mode switch reports
ordinary action edges and can emit events. It participates independently
of button clashes. A regular binding on the guard button follows the
map's clash settings. For routing between action enums, register a
consuming layer with `ActiveContexts::push_while_held`.

```rust
use bevy::prelude::GamepadButton;
use inlet::{
    InputBindings,
    axis::AxisBinding,
    button::{ActionBinding, ButtonChord, ButtonEventBinding},
};

let lb = ButtonChord::new(vec![GamepadButton::LeftTrigger.into()]);
let controls = InputBindings::new()
    .with_dual_value_binding("move", AxisBinding::gamepad_left_stick())
    .with_dual_value_binding("fly", AxisBinding::gamepad_left_stick().while_held(lb.clone()))
    .with_action_binding("scout_camera", ActionBinding::mode_switch(lb, ButtonEventBinding::WhenPressed));
```

Bevy calls LB `LeftTrigger` and LT `LeftTrigger2`. The
`gamepad_left_trigger()` helper reads the analog trigger axis.

### Local multiplayer and device prompts

`InputSource` selects which physical and virtual devices an entity
can read. The default accepts keyboard and mouse, touch, all connected
gamepads, and virtual input. For couch co-op, set
`GamepadSelection::None` on the keyboard player's map and
`GamepadSelection::One(gamepad_entity)` on a controller player's map.
Disable keyboard and mouse and touch on the controller map to keep the
two players separate.

```rust
use bevy::prelude::Entity;
use inlet::{GamepadSelection, InputSource, PlayerIndex};

fn co_op_sources(pad: Entity) -> [(PlayerIndex, InputSource); 2] {
    [
        (PlayerIndex(0), InputSource { gamepads: GamepadSelection::None, touch: false, ..InputSource::default() }),
        (PlayerIndex(1), InputSource {
            keyboard_mouse: false,
            touch: false,
            gamepads: GamepadSelection::One(pad),
            virtual_input: false,
        }),
    ]
}
```

Give related entities the same `PlayerIndex` so their contexts and
prompts agree. Inlet assigns an available index when a map is added to
an entity without one. Use explicit indexes for persistent player slots.
`AutoAssignGamepad` fills empty controller slots in player-index
order. Listen for `InletDeviceLost` to show a reconnect prompt when an
assigned controller disconnects.

`LastInputDevice` lets split-screen players see their own controls.
Call `for_player(index)` for a player's device, or `get()` for shared
prompts such as a title screen. The player's sources determine which
physical devices can update the player entry. Shared devices can update
each player who accepts them. The gamepad variant includes the Bevy
entity, which a game can use to select a controller glyph set. Device
tracking filters stick drift and small pointer motion. Virtual input,
action injection, and playback leave prompts alone.

Use current bindings for display so a remap immediately changes the
prompt. `InputBindings::input_kinds_for_device` provides inputs for the
selected family in binding order. `Display` on `BevyInputKind`
provides text labels if the game has no glyph for an input.

```rust
use inlet::{InputBindings, InputDeviceKind, LastInputDevice, PlayerIndex};

fn jump_prompt(
    last: &LastInputDevice,
    player: PlayerIndex,
    bindings: &InputBindings<&'static str>,
) -> Option<String> {
    let family = last.for_player(player)
        .map(|device| device.kind())
        .unwrap_or(InputDeviceKind::KeyboardMouse);
    bindings.input_kinds_for_device(&"jump", family)
        .next()
        .map(|input| input.to_string())
}
```

#### Linux Xbox controller fallback

Enable `xbox_fallback` and install `XboxPadPlugin` alongside Bevy's
gamepad backend if your game supports Xbox pads that Linux's gilrs
backend sees without a controller mapping. The plugin corrects X and Y
and converts fallback trigger axes into Bevy's standard analog trigger
buttons. An analog throttle or camera binding can read
`BevyAxisKind::GamepadButton(GamepadButton::RightTrigger2)` as its axis.
Already-mapped controllers continue to use their own mapping.

```rust
use bevy::{input::InputPlugin, prelude::*};
use inlet::XboxPadPlugin;

let mut app = App::new();
app.add_plugins((MinimalPlugins, InputPlugin, XboxPadPlugin));
// A graphical game can add XboxPadPlugin alongside DefaultPlugins instead.
```

### Rebinding and saving controls

A controls screen can ask for a controller button for Jump, a mouse
or stick axis for Look, or either form for a general-purpose remap.
Start the request with `InputCapture::begin_for_with` and
`CaptureOptions`. The target entity's `InputSource` determines which
devices and virtual inputs are available. Use `begin_with` for a request
across physical devices. Device and form filters leave the request
waiting when another input arrives. A button request also ignores mouse
and touch motion, so a nudged mouse doesn't end a prompt for a key. The
scroll wheel still counts as a button, with its direction.

Poll `InputCapture::take_result` in later updates. A captured button
is ready to bind, including a stick's direction or another axis's
threshold. The result identifies the physical gamepad when there is one.
Cancel buttons such as Escape produce a distinct result even when a
different device family is selected, as long as the target's sources
allow Escape. Call `cancel` to dismiss the request from your UI.

The first sample establishes which buttons are held and where axes
rest. For example, an unmapped trigger that idles at -1 must move away
from that value. When Bevy exposes a trigger as both a button and an
analog value, capture waits for its digital press and returns the
requested form. An unrestricted request prefers the button.

```rust
use bevy::prelude::{Entity, KeyCode};
use inlet::{CaptureForm, CaptureOptions, CaptureResult, CapturedBinding,
    InputBindings, InputCapture, InputDeviceKind, button::ButtonBinding};

fn start_jump_capture(capture: &mut InputCapture, player: Entity) {
    capture.begin_for_with(player, CaptureOptions {
        device: Some(InputDeviceKind::Gamepad),
        form: CaptureForm::Button,
        cancel: vec![KeyCode::Escape.into()],
        ..CaptureOptions::default()
    });
}

fn apply_jump_capture(capture: &mut InputCapture, bindings: &mut InputBindings<&'static str>) {
    if let Some(CaptureResult::Captured { binding: CapturedBinding::Button(button), .. }) =
        capture.take_result()
    {
        bindings.register_action_binding("jump", ButtonBinding::Single(button).into());
    }
}
```

Set `chords` to let the player bind buttons that are held together. The
request then ends when one of them is released, and returns
`CapturedBinding::Chord` for more than one button. A turn of the wheel
ends it at once, for bindings such as Ctrl + wheel. Captured chords start
unordered at priority 1. Configure the result before registering it.

```rust
use inlet::{CaptureOptions, CaptureResult, CapturedBinding, InputBindings, InputCapture};

fn start(capture: &mut InputCapture) {
    capture.begin_with(CaptureOptions { chords: true, ..Default::default() });
}

fn finish(capture: &mut InputCapture, map: &mut InputBindings<&'static str>) {
    if let Some(CaptureResult::Captured {
        binding: CapturedBinding::Chord(chord), ..
    }) = capture.take_result() {
        map.register_action_binding("focus", chord.with_priority(2).into());
    }
}
```

For a simple prompt that accepts anything, `begin` and `begin_for`
start unfiltered requests, and `take` returns the physical input kind.

Use `register_action_binding` to replace a button action in one step,
or `get_binding_mut` to edit a single alternative and keep its other
inputs and event condition. `replace_bindings` swaps a whole layout.
Registration and replacement preserve equal bindings and their current
state. Changed bindings in a running map wait for held physical inputs
to release. For example, rebuilding a settings layout while A is held
won't toggle the setting again. `remove_binding` unbinds one action
and `clear` removes all bindings. Use `conflicts()` to list physical
inputs shared by multiple actions and let the player choose what to keep.

With `serde`, save action keys and their `InputBinding` values, for
example as a list of key/binding pairs in your settings file. Restore
the list with `replace_bindings`. Keep named contexts, derived
`ActionCombo` definitions, and device assignments in application setup.
Custom function-pointer predicates and modifiers require application
code. Prefer built-in thresholds, conditions, and modifiers for saved
user bindings.

This JSON example uses `serde_json` to round-trip a layout.

```rust
use bevy::prelude::KeyCode;
use inlet::{InputBinding, InputBindings};

let map = InputBindings::new().with_action_binding(String::from("jump"), KeyCode::KeyJ.into());
let json = serde_json::to_string(&map.iter().collect::<Vec<_>>()).unwrap();
let saved: Vec<(String, InputBinding)> = serde_json::from_str(&json).unwrap();
let mut restored = InputBindings::new();
restored.replace_bindings(saved);
assert_eq!(restored.get_binding(&String::from("jump")).unwrap().input_kinds(), [KeyCode::KeyJ.into()]);
```

### Tests, AI, and replays

Use `VirtualInput` to simulate a device through the whole binding
pipeline. This is useful for testing a menu chord or a remapped control.
Set `InputSource::VIRTUAL_ONLY` on that entity to isolate its input.
For an AI player or scripted tutorial, inject the action directly with
`press`, `release`, `tap`, `hold`, `hold_frames`, `set_value`, or
`set_dual_value`. Other systems can send `InjectAction` to an
entity. Resolved action combos and events see these inputs.

`MockMode::Merge` combines button injections with device buttons
and lets injected axis values override device values.
`MockMode::Exclusive` processes only injections. Call
`snapshot()` to observe every mapped action's value, state, and
optional held duration, such as for test assertions or a debugging HUD.

```rust
use bevy::prelude::*;
use inlet::{InputBindings, InputManagementPlugin, MockMode};

let mut app = App::new();
app.add_plugins((MinimalPlugins, InputManagementPlugin::<&'static str>::new()));
let player = app.world_mut().spawn(
    InputBindings::new()
        .with_mock_mode(MockMode::Exclusive)
        .with_action_binding("jump", KeyCode::Space.into()),
).id();
let mut map = app.world_mut().get_mut::<InputBindings<&'static str>>(player).unwrap();
assert!(map.tap(&"jump"));
app.update();
assert!(app.world().get::<InputBindings<&'static str>>(player).unwrap().just_pressed(&"jump"));
```

Headless apps can use these paths without Bevy's `InputPlugin`.
The optional `testing` feature includes `testing::test_app`,
key helpers, virtual axis helpers, and frame stepping. Use Bevy's
`TimeUpdateStrategy::ManualDuration` to test a charge or repeat delay
deterministically.

#### Record a ghost or replay a bug

Add `InputRecorder<K>` alongside the player's map.
It starts recording on insertion. Use `pause` and `resume` to select
which updates to record, and take the resulting `InputScript` from
`recorder.script`. Add `InputPlayback` with that script to a map with
the same action keys and value types. Built-in replay uses the recorded
input durations for holds and combos and advances one recorded frame
per input update. Playback can run once, repeat a number of times, or
loop. When playback finishes or stops, its inputs are released on the
next input update.

```rust
use bevy::prelude::*;
use inlet::{InputBindings, InputManagementPlugin, InputPlayback, InputRecorder, PlaybackRepeat};

let mut app = App::new();
app.add_plugins((MinimalPlugins, InputManagementPlugin::<&'static str>::new()));
let bindings = || InputBindings::new().with_action_binding("jump", KeyCode::Space.into());
let mut live = bindings();
live.tap(&"jump");
let player = app.world_mut().spawn((live, InputRecorder::<&'static str>::default())).id();
app.update();

let mut recorder = app.world_mut().get_mut::<InputRecorder<&'static str>>(player).unwrap();
recorder.pause();
let script = std::mem::take(&mut recorder.script);
let ghost = app.world_mut().spawn((bindings(), InputPlayback::new(script, PlaybackRepeat::Once))).id();
app.update();
assert!(app.world().get::<InputBindings<&'static str>>(ghost).unwrap().just_pressed(&"jump"));
app.update();
assert!(app.world().get::<InputBindings<&'static str>>(ghost).unwrap().just_released(&"jump"));
```

For a racing ghost, start it from the same position and advance game
simulation with the original timing. The script stores input values
and input durations. The game manages its world state and RNG. With
`serde`, scripts and frames can be saved or constructed outside the game.

#### Fixed ticks and input commands

If jumping runs in `FixedUpdate`, attach `FixedInput<K>`
to the entity alongside its map. It queues transitions until a tick
can read them, with at most one queued edge per action per tick. This
preserves a tap across an update with no physics tick and avoids
repeating the same edge across multiple ticks. Read it in
`FixedUpdate`, or in `FixedPreUpdate` after `FixedInletSystems`.

```rust
use bevy::prelude::*;
use inlet::{FixedInput, InputBindings, InputManagementPlugin};

fn fixed_jump(mut players: Query<(&FixedInput<&'static str>, &mut Transform)>) {
    for (input, mut transform) in &mut players {
        if input.just_pressed(&"jump") {
            transform.translation.y += 1.0;
        }
    }
}

let mut app = App::new();
app.add_plugins((MinimalPlugins, InputManagementPlugin::<&'static str>::new()));
app.add_systems(FixedUpdate, fixed_jump);
app.world_mut().spawn((
    InputBindings::new().with_action_binding("jump", KeyCode::Space.into()),
    FixedInput::<&'static str>::default(),
    Transform::default(),
));
```

Use `fixed.commands(player_index, tick)` to create `InputCommands`
for prediction, networking, or a headless simulation. With `serde`,
commands can be serialized. `commands.apply(&mut map)` replaces
prior injected values and puts the destination map in exclusive mode.
Apply it before the input update that should process that tick's values.
The application selects the destination and owns tick ordering.

### Cargo features

| Feature | Use |
| --- | --- |
| `serde` | Serialize built-in bindings, action snapshots, scripts, and tick commands. |
| `testing` | Enable the deterministic test helpers. |
| `inlet_log` | Enable input diagnostics, including messages about unbound action lookups. |
| `xbox_fallback` | Enable `XboxPadPlugin` for unmapped Xbox pads on Linux. |
| `examples` | Enable Bevy's rendering and UI features for the graphical examples. |

### Examples

From a repository checkout, run `cargo demo simple` for the movement and zoom
demo. It supports WASD or gamepad movement, Space or the south button to jump,
and scroll or triggers to zoom.

Run `cargo demo visualizer` to compare chords
and combos with A, S, D, and F. F1 through F4 change the clash strategy,
chord regression, combo interruption, and combo progression settings.
Press 1–5 to set the priority of A + S and F5 to toggle ordered A → S.
Hold A, S, and D to compare it with the longer chord.

Run `cargo demo zombies` for a third-person arena.
The camera sits just above the player and behind their left shoulder.
Move with WASD or the left stick. Aim left, right, up, or down with the
mouse or right stick.
Tap Space or the south button for a jump, hold it for one second for a high
jump, and tap it again in the air for a double jump. Press Jump within
350 ms of a successful dash for a diagonal jump.

Left Shift toggles sprint and dashes when ready. On a controller, click
the left stick to toggle sprint or press East to dash. Shoot with left
click, Right Shift, or the right trigger. Hold right click or the left
trigger to zoom. Enter or Start restarts the arena.

Zombies have 3 health. A body shot deals 1 damage, and a critical hit to
the top of the zombie deals 3. You start with 9 rounds, and every shot
spends one round. Press F or West to smack the closest zombie in front of
you for 1 damage. The smack uses no ammo and takes 1.5 seconds to recharge,
so it can finish off a nearby zombie when you're low on rounds.
Each zombie deals 10 damage as soon as it touches you and can hit again
after one second. Briefly breaking contact leaves its cooldown running.
Zombies can crowd together, with up to 80% horizontal footprint overlap.

Every kill drops a box. Orange ammo boxes make up 95% of drops and give
1 round, with a 15% chance of giving 3. Green health boxes make up 5% of
drops and restore 5% of maximum health, with a 5% chance of restoring 10%.
Aim at a box within 3 units and press E or North to collect it, even if a
zombie is in the way. Leave health boxes for later when you're already at
full health. Ammo pickups show an orange `+1` or `+3`. Pickup and damage
numbers rise, then fall and disappear below the floor.

The horde starts at one. Each kill brings in a replacement beyond the fog.
When you reach the wave's kill goal, the horde grows by one and the kill
counter resets. The goal starts at one and increases as the horde reaches
4, 8, 16, and so on. Press Escape or Select to pause and view the horde
cheats, which adjust the current kill goal. Enter either code with the
arrow keys or D-pad, with at most 900 ms between presses.

- More zombies — ↑ ↑ → ↓ ← ↓ → ↑
- Fewer zombies — ↓ ↓ ← ↑ → ↑ ← ↓

Hold Q or LB to launch and fly the scout. WASD and the left stick steer the
scout while the camera follows it. Releasing the last held scout button
detonates it, killing zombies within 4.5 units and crediting the kills toward
the wave. The scout stays within 22 units of the player.

From the pause screen, press Tab or West to open Controls. Navigate with
the arrow keys, D-pad, or left stick. Hold a direction to repeat. Press
Enter or South to capture a new primary button for the selected action.
Backspace or North restores the default. Alternate bindings stay available.

Press F9 to start and save a movement recording and F10 to play the ghost
from the recorded starting position. A take lasts up to 30 seconds.
Pausing saves the current take, clears any playing ghost, and dismisses
the scout. The ghost replays movement and jumping and leaves live combat
to the player.

<!-- cargo-rdme end -->
