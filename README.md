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

Run the movement and zoom demo with
`cargo run --features examples --example simple`. It supports WASD or
gamepad movement, Space or the south button to jump, and scroll or triggers
to zoom.

Run `cargo run --features examples --example visualizer` to compare chords
and combos with A, S, D, and F. F1 through F4 change the clash strategy,
chord regression, combo interruption, and combo progression settings.

<!-- cargo-rdme end -->
