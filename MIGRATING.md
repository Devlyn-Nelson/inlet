# Migrating inlet

Upgrade one section at a time when crossing several releases. This history is
based on the published crates, including the Bevy release candidates.
[Public release history](https://crates.io/crates/inlet/versions)

| Upgrading to | Main change |
| --- | --- |
| [0.8.0 (upcoming)](#080-upcoming) | Per-map state, Bevy time, input contexts, and action combos |
| [0.7.0](#070) | Stable Bevy 0.20 |
| [0.7.0-rc.2](#070-rc2) | Action-keyed events replace custom event type parameters |
| [0.6.0 release candidates](#060-release-candidates) | Bevy 0.20 release candidates |
| [0.5.0](#050) | Clash strategies and entity-level combo settings |
| [0.4.1](#041) | Chord regression |
| [0.4.0](#040) | Bevy 0.19 and a separate global clash resource |
| [0.3.0](#030) | Physical input kinds and a new clash handler |
| [0.2.0](#020) | Stateful axes, combo rules, and duration callbacks |

## 0.8.0 (upcoming)

### Maps, contexts, and devices

- Keep one `InputManagementPlugin<K>` for each action enum. Inlet now installs
  an `InputHandler<K>` with every `InputBindings<K>`. Remove manual handler
  insertion, and qualify handler queries with the action enum.
- Order `PreUpdate` consumers after `InletSystems::All`. Put a run condition
  on `InletSystems::<K>::map()` to gate one action enum. Disable with
  `DisableInputManager::<K>::new()` or assign several maps to a shared
  `InputContext` and control them through `ActiveContexts`. Skipping or
  disabling a map clears its state and requires held buttons to release
  before they can activate it again.
- Set `InputSource` on multiplayer entities. By default maps see all physical
  gamepads. Use `GamepadSelection::One(entity)` for an assigned gamepad and
  `GamepadSelection::None` for keyboard-only maps. Disable `keyboard_mouse`
  or `touch` to omit those sources. Add `AutoAssignGamepad` if inlet should
  assign controllers by `PlayerIndex`.
- `BevyInputKind` and `BevyButtonKind` are now `Clone` because they can hold
  layout-aware `Key` values. Change code that copies either enum from a
  borrow to clone it or use a reference.

### Timing, events, and axes

- Inlet samples Bevy's `Time<Real>`. Direct calls to `feed`, `ButtonCombo::hit`,
  or `expected_binding` and its mutable counterpart take a `Duration`
  timestamp. Axis `last_transition` returns a timestamp on the same clock.
  Use `elapsed_last_transition` on `ValueState` for the elapsed duration.
  Tests can use `TimeUpdateStrategy::ManualDuration`.
- Button event predicates run on each update. `WhenReleased` reports the
  completed hold duration, and `WhenPressedFor` can fire again on later
  holds. Match `ButtonEventBinding::None` directly in place of `is_none()`.
- Axis modifiers now affect output, in binding-to-aggregate order. Review
  compensating inversions or sensitivity multipliers in gameplay systems.
  Rename direct calls to `AxisModifier::do_thing` to `apply`. Scalar and
  dual-axis bindings report press and release edges. A dual-axis action's
  scalar value is its vector length.
- Device combos advance on press edges. Release and press again to repeat
  the same step. Held inputs outside the combo no longer interrupt it.
- Examples now use the `examples` feature, such as
  `cargo run --features examples --example simple`.

### Moving a combo to mapped actions

Use `ActionCombo` when different devices, remaps, or semantic injection
should trigger the same sequence. Register the output as a button binding
and map every step first. The steps and output belong to one action enum
on the same entity.

```rust
use bevy::prelude::KeyCode;
use inlet::{ActionCombo, InputBindings, button::{ActionBinding, ButtonEventBinding}};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
enum Action { Jump, Dash, AirDash }

let mut map = InputBindings::new()
    .with_action_binding(Action::Jump, KeyCode::Space.into())
    .with_action_binding(Action::Dash, KeyCode::ShiftLeft.into())
    .with_action_binding(
        Action::AirDash,
        ActionBinding::new(vec![], ButtonEventBinding::WhenPressed),
    );

map.register_action_combo(Action::AirDash, ActionCombo::new([Action::Jump, Action::Dash]))
    .expect("all actions are mapped and the sequence is acyclic");
```

On one update press or inject `Jump`, then press or inject `Dash` on a
later update. The result is visible through `just_pressed(&Action::AirDash)`
and the normal `InletEvent<Action>` message. If only the physical key
sequence should trigger the combo, continue to use `ButtonCombo`.

## 0.7.0

Upgrade Bevy from `0.20.0-rc.2` to stable `0.20`. Inlet's public API stayed
the same relative to 0.7.0-rc.2. If upgrading from 0.6, apply the event
migration below too.
[Published 0.7.0 source](https://docs.rs/crate/inlet/0.7.0/source/)

## 0.7.0-rc.2

- Replace `InputManagementPlugin<K, MyMessage>` and
  `InputBindings<K, MyMessage>` with `InputManagementPlugin<K>` and
  `InputBindings<K>`. Remove the `InputManagementPluginSimple<K>` and
  `InputBindingsSimple<K>` aliases. The binding types and
  `DisableInputManager<K>` also drop their message parameter.
- Replace button event factories such as
  `ButtonEventBinding::when_pressed(MyMessage::jump)` with
  `ButtonEventBinding::WhenPressed`. Read `InletEvent<K>` and match its
  `kind` to run the old callback. The message carries the player index,
  typed value, and duration.
- Axis predicates now return `bool` in `with_event`. Move business logic into
  the event reader and keep the predicate responsible for selecting updates.
  Insert `PlayerIndex` explicitly when your code uses stable player IDs.
[Published 0.7.0-rc.2 source](https://docs.rs/crate/inlet/0.7.0-rc.2/source/)

## 0.6.0 release candidates

Use Bevy `0.20.0-rc.1` with inlet `0.6.0-rc.1` and Bevy `0.20.0-rc.2` with
inlet `0.6.0-rc.2`. The published inlet source is unchanged from 0.5.0
apart from Cargo metadata.
[Published 0.6.0-rc.1 source](https://docs.rs/crate/inlet/0.6.0-rc.1/source/)
[Published 0.6.0-rc.2 source](https://docs.rs/crate/inlet/0.6.0-rc.2/source/)

## 0.5.0

- Import `ClashSettings`, `ClashStrategy`, and `DefaultClashSettings` from
  the crate root. Replace old enum values such as
  `manager::ClashSettings::BufferAll(None)` with
  `ClashSettings::new(ClashStrategy::BufferAll(None), false)`. The second
  argument controls chord regression.
- Move a combo's tolerance and progression out of its constructor. Use
  `ButtonCombo::new(steps)`, then attach
  `ComboSettings::default().with_tolerance(duration)` to the map entity,
  or wrap it in `DefaultComboSettings` for a global default.
- Replace `ButtonComboRules` with `ComboProgressionSettings` and configure
  interruption separately. Choose `ComboInterruptSettings::NoBreak` when
  unrelated button presses should leave a combo in progress.
[Published 0.5.0 source](https://docs.rs/crate/inlet/0.5.0/source/)

## 0.4.1

Chord regression became configurable on `manager::InputHandler` through
`set_coord_regretion`. Set it to `true` when shorter chords should recover
while their shared buttons remain held. Existing binding registration works
without code changes. Applications that wired the internal gather system
can instead let the plugin install it.
[Published 0.4.1 source](https://docs.rs/crate/inlet/0.4.1/source/)

## 0.4.0

Upgrade Bevy from 0.18 to 0.19. Global clash defaults now use
`manager::DefaultClashSettings`. For example, wrap the existing strategy as
`DefaultClashSettings(ClashSettings::BufferAll(None))` before inserting the
resource. Keep an entity's override as a `ClashSettings` component.
[Published 0.4.0 source](https://docs.rs/crate/inlet/0.4.0/source/)

## 0.3.0

- Replace `AxisBindingButton` with `button::BevyAxisButton` for analog inputs
  used as buttons. Pass `ButtonBindingKind` to `ButtonChord::new` and the
  combo constructors. Use `KeyCode::Space.into()` for an individual button.
  Convert a finished chord or combo to `ButtonBinding` when registering it
  as a whole action binding.
- For the positive and negative parts of an axis, pass `BevyInputKind`
  values to `AxisBinding::buttons`. Convert device codes with `.into()`.
- Replace `clash::ClashHandler` and `clash::ClashSettings` imports with
  `manager::InputHandler` and `manager::ClashSettings`. Let the plugin
  manage the handler component. Action keys now need `Clone` in addition
  to `Hash` and `Eq`.
[Published 0.3.0 source](https://docs.rs/crate/inlet/0.3.0/source/)

## 0.2.0

- For combos, use `ButtonCombo::new_default_rules(steps)` to get the new
  default, or `ButtonCombo::new(steps, ButtonComboRules::None)` to allow
  adjacent keys to stay held. Use `expected_binding` to inspect the current
  step and `next_binding` for the optional following step.
- Rename `pressed_for` and `pressed_until` event helpers to
  `when_pressed_for` and `while_pressed_for`. A
  `capture_press_duration` callback returns `Option<MessageType>`, so use
  `Some(message)` to emit a message. Replace `ButtonState::last_change`
  with `last_transition` and read press state through `pressed` and
  `just_pressed`.
- The clash handler became non-generic. Remove its action type parameter
  and configure policies with `clash::ClashSettings`.
[Published 0.2.0 source](https://docs.rs/crate/inlet/0.2.0/source/)

The first public release was 0.1.0. Version 0.2.1 adds mocking methods and
requires no API changes for existing applications.
[Published 0.2.1 source](https://docs.rs/crate/inlet/0.2.1/source/)
