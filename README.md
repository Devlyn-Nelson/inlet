# inlet

<!-- cargo-rdme start -->

Action bindings for Bevy 0.20. Map keyboard, mouse, gamepad, touch, or
virtual devices to buttons, scalar axes, and two-dimensional axes.

See the [migration guides](https://github.com/Devlyn-Nelson/inlet/blob/main/MIGRATING.md)
for upgrades between public releases.

### Quick start

Install one `InputManagementPlugin` for each action enum, then attach
`InputBindings` to each controlled entity. Each action can have multiple
inputs, including chords and combos.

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
let player = app.world_mut().spawn(InputBindings::new()
    .with_action_binding(Action::Jump, KeyCode::Space.into())
    .with_dual_value_binding(Action::Move, (
        AxisBinding::keyboard_da(),
        AxisBinding::keyboard_ws(),
    ).into())
).id();
app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Space);
app.update();
let inputs = app.world().get::<InputBindings<Action>>(player).unwrap();
assert!(inputs.just_pressed(&Action::Jump));
```

Read actions in `Update` or from a `PreUpdate` system ordered after
`InletSystems::All`. Use `InletSystems::<Action>::map()` to condition one
action enum's processing. A skipped or disabled map clears its state and
waits for its held buttons to release before accepting them again.

Buttons can emit `InletEvent` messages on press, release, duration
thresholds, or repeat intervals. Axes have optional modifier stacks, event
conditions, and aggregation policies. Mouse motion and scroll are raw
deltas. A dual-axis action's scalar value is its vector length.

### Clash and combo settings

A `button::ButtonChord` requires all its buttons at once. `ClashSettings`
chooses between immediate resolution, buffering shared inputs, buffering
all inputs, and allowing overlapping presses. Buffered taps released
before the delay elapses are discarded. Chord regression lets shorter
chords regain input when longer ones release.

A `button::ButtonCombo` advances on new presses. `ComboSettings` controls
the timeout and whether a new press outside the combo interrupts it or
adjacent steps must release. `ActionCombo` follows mapped actions on
the same entity and action enum, including injected input. Apply settings to an entity or use
`DefaultClashSettings` and `DefaultComboSettings` for defaults.

### Menus and controls

Assign maps to an `InputContext` with `with_context`. Multiple action
enums can share a context. Push it onto `ActiveContexts` to enable its
maps, with optional consumption of bound inputs from lower layers for
the same player. Removing a context releases its bindings. A button
held during a context switch stays blocked until released. Analog axis
bindings carry over immediately.

Use `AxisBinding::while_held` or `DualValueBinding::while_held` to route
axes with a control chord. Use `ActiveContexts::push_while_held` to route
between action enums. Menu navigation can use a stick as a D-pad via
`BevyAxisButton::stick_as_dpad` with `ButtonEventBinding::RepeatAfter`.

`InputCapture` picks up a new physical or virtual input for rebinding.
Use `get_binding_mut`, `replace_bindings`, and `conflicts` on
`InputBindings` to edit the map and inspect shared inputs. The optional
`serde` feature serializes built-in bindings and scripts. Function-pointer
variants require application code and are skipped by serde.

Use `LastInputDevice` for input prompts.
Call `last.for_player(player_index)` for a specific player or `last.get()`
for prompts shared by the whole app. Pass `device.kind()` to
`InputBindings::input_kinds_for_device` to get the current inputs for an
action. A gamepad device also identifies its Bevy entity. The player's
`InputSource` determines which devices can update their prompts.

### Testing and simulation

`InputSource` selects devices for an entity. `AutoAssignGamepad`
opts into player-index-based assignment. Use `VirtualInput` to exercise
the device pipeline, or inject semantic actions through `InputBindings`
and `InjectAction`. Exclusive mode isolates the map from devices.
Headless apps can use these APIs without Bevy's `InputPlugin`.

`InputRecorder` creates an `InputScript` that `InputPlayback` can
play back with its recorded update durations. An opt-in `FixedInput`
queues transitions for `FixedUpdate` consumers. Its `InputCommands`
can be serialized with the `serde` feature for networking or prediction.
The `testing` feature provides a small Bevy test harness.

### Examples

From a repository checkout, run `cargo demo simple` for the movement and zoom
demo. It supports WASD or gamepad movement, Space or the south button to jump,
and scroll or triggers to zoom.

Run `cargo demo visualizer` to compare chords
and combos with A, S, D, and F. F1 through F4 change the clash strategy,
chord regression, combo interruption, and combo progression settings.

Run `cargo demo zombies` for a third-person arena.
Move with WASD or the left stick and aim with the mouse or right stick.
Tap Space or the south button for a jump, hold it for one second for a high
jump, and tap it again in the air for a double jump. Press Jump within
350 ms of a successful dash for a diagonal jump.

Left Shift toggles sprint and dashes when ready. On a controller, click
the left stick to toggle sprint or press East to dash. Shoot with left
click, Right Shift, or the right trigger. Hold right click or the left
trigger to zoom. Enter or Start restarts the arena.

The horde starts at one. Each kill brings in a replacement beyond the fog.
When kills reach the current horde size, the horde grows by one and the kill
counter resets. Press Escape or Select to pause and view the horde cheats.
Enter either code with the arrow keys or D-pad, with at most 900 ms
between presses.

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
