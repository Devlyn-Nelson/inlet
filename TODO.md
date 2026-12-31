# TODO

Legend: **[verified]** = reproduced with a throwaway Bevy integration test (MinimalPlugins + InputPlugin,
driving `ButtonInput<KeyCode>`) during the 2026-12-18 review, or on 2026-12-30 where it says so. Unmarked items come
from reading the code.

---

## 0.8 status

The bug fixes and features in sections 0–3 and 5–8 are implemented. Sections 9–11 are implemented locally. The upstream mapping report is pending. The review notes retain the original reproductions;
their source locations refer to the code at the time of the review.

- [ ] Publish 0.8 after all remaining tasks are complete and publication is approved. The package version is set locally to 0.8.0.
- [x] Verify public releases and add [migration guides](MIGRATING.md), including 0.8.
- [x] Add combos driven by resolved actions, including injected actions.
- [x] Implement digital touches and raw position and motion axes.
- [x] Profile per-entity device sampling and idle-map work. In an optimized
  Bevy test app with nine action types and 16 button bindings per map, the
  median total frame time was 13–14 µs for one entity and 80–86 µs for eight
  entities. The 64-entity stress case was 546–597 µs. Each measurement used
  2,000 updates per run and three runs. Keep the direct device reads and
  defer idle-map skipping unless application profiling shows a bottleneck.

Tests cover the original verified bugs, a chord/clash and combo/interrupt
matrix, cross-enum contexts and axis routing, gamepad assignment and rebinds,
serialization, injections, replay timing, and fixed-tick edges.

---

## Priority

Set 2026-12-30. The goal is that all of voxture's input goes through `inlet`, menus and editors included. Each item is
described once, in its section; this list only gives the order. Add a regression test with each fix.

1. **Small bug fixes:** 1.4 (one line), 1.11, 1.3, 1.2 with the dead zone fix, 1.1, and 1.7 with the
   `DisableInputManager` `Default` bound.
2. **One handler per `K`:** 1.5. Contexts build on it, and voxture's player already carries several `InputBindings<K>`.
3. **Bevy time instead of `Instant`:** the first item of 3.3. Repeat needs a timer, and its tests need to control time.
4. **Contexts:** the system sets, "First-class contexts" with consumption across layers, and the menu-friendly
   conditions (repeat, stick as D-pad), all in section 2.
5. **Axes that change action while a button is held:** section 7. It shares the consumption rules of step 4.
6. **Release 0.8 (approval pending).** voxture can then move its menu, navigation and Back actions over, and stop clearing Bevy's raw input.
7. **Hot-swapping maps and rebinding:** section 2, for a Controls tab in voxture's settings.

Added 2026-12-30, from using voxture's bindings menu with a gamepad. They come before the rest that is open:

- **Capture for a bindings menu:** section 9.
- **Bindings that change while held:** section 10.
- **Gamepads without a mapping:** section 11.

After that:

8. Edge-triggered combos and interrupts (0, 1.6).
9. Action injection (3.1), the `InputSource`/`VirtualInput` layer (3.2, 3.4, with 1.8), then recording and replay
   (3.3), which plays through them.
10. Fixed timestep and networking (section 8).
11. Performance (section 4), once tests exist to protect behaviour.

---

## 0. Existing TODOs — verification

- [x] **Combo progression None doesn't activate combos if the previous buttons are still held.** **[verified]**, but
  the cause is not the progression setting, and the bug is wider than the description.
  - Combo `A → S → D` on its own, keys held cumulatively (A, A+S, A+S+D): it *does* activate. But with
    `ProgressionSettings::None` it then **re-fires every 3 frames** while the keys stay held, because combos advance on
    the level of a press, not its edge (see 1.6).
  - Add any other binding that polls A/S/D (as the visualizer does): the combo **never** activates, under `None` *or*
    the default `NextMustBeReleased`.
  - Root cause: `InputHandler::poll_interrupt` ([manager.rs:217](src/manager.rs#L217)) treats any input whose
    `state.frame == self.frame` as an interruption. `frame` is refreshed every frame a key is *held* and polled by
    *any* binding, so an earlier combo key that is still held, or any held key from an unrelated binding (Shift,
    movement…), breaks the combo. Only expected/prev/next are exempt.
  - Fix: track a per-input "pressed edge this frame" (store the previous `InputValue` in `InputState`) and only count
    **newly pressed** inputs as interrupts. Exempt every input that belongs to the combo, not just prev/next.
- [x] Inline TODOs identified by the review:
  - [manager.rs:203](src/manager.rs#L203): stale inputs are never pruned from `clashables`.
  - [systems.rs:23](src/systems.rs#L23): gamepad connect/disconnect handling (see 3.4).
  - [systems.rs:150](src/systems.rs#L150): binding sorting for unbuffered clashes (see 4.2).
  - [systems.rs:158](src/systems.rs#L158): repoll clones keys (see 4.1).
  - [button.rs:537-541](src/button.rs#L537-L541): partly stale. Event conditions now exist, but most of them are
    broken (see 1.1).
  - [examples/simple.rs:138](examples/simple.rs#L138): "add gamepad triggers as option for zoom". Also copied into
    the README and lib docs.

---

## 1. Bugs

### 1.1 Duration/held event conditions almost never fire **[verified]**
`ActionBinding::feed` ([button.rs:638](src/button.rs#L638)) only calls `try_get_event` when `ButtonState::feed`
reports a change. A button held in `Pressed` reports no change, so:
- `WhilePressed` fired **2 times in 10 held frames** (on the JustPressed frame and the JustPressed→Pressed frame).
- `WhenPressedFor`, `WhilePressedFor`, `PressedRange`, `CapturePressDuration` and `WhileReleased` effectively never
  fire, unless the duration is shorter than one frame.
- Fix: evaluate the event condition every frame, not only on state change.

Related:
- [x] `WhenPressedFor(_, activated)` never resets `activated` on release, so it fires once per binding lifetime
  ([button.rs:746](src/button.rs#L746)).
- [x] The `duration` in `InletEvent` is `start.elapsed()` right after `start` was reset ([button.rs:640](src/button.rs#L640)),
  so `WhenPressed`/`WhenReleased` always report ~0. For `WhenReleased` users want the hold duration: keep the
  previous press length when transitioning to `JustReleased`.
- [x] `DualValueBinding::feed` reports only the X axis' transition time ([axis.rs:764](src/axis.rs#L764)). Use
  `self.last_transition()`.

### 1.2 Axis modifier stacks are never applied **[verified]**
`AxisBinding::mod_stack`, `ValueBinding::mod_stack` and `DualValueBinding::{x,y}_mod_stack` are stored but never read.
`check_axes` and `re_check_axes` ignore them. `AxisBinding::keyboard_ws().invert()` returned `+1` with W held. So
`invert()`, `sensitivity`, `dead_zone` etc. do nothing, including the `mouse_y_scroll().invert()` in the
simple example.
- [x] Apply each `AxisBinding`'s stack per binding, then the `ValueBinding`/`DualValueBinding` stack on the aggregate.
- [x] `axis_mod_dead_zone` uses `value < config` ([axis.rs:76](src/axis.rs#L76)), which zeroes **every negative value**.
  Use `value.abs() < config`. Consider a radial dead zone for `DualValueBinding` (per-axis dead zones make sticks
  feel square).
- [x] Rename `AxisModifier::do_thing` → `apply`. Drop the redundant `.clone()` on the `INVERT` const ([axis.rs:412](src/axis.rs#L412)).

### 1.3 `InputBinding::state()` is inverted for `ValueBinding` **[verified]**
[lib.rs:560-565](src/lib.rs#L560-L565): `value == 0.0 → Pressed`. An idle value binding reported `Pressed`; with input
it reported `Released`. It also never produces `JustPressed`/`JustReleased` for value or dual bindings.
- [x] Use the existing `value_binding.state().action_state()`. For dual values, build a `ValueState` from the
  vector length.
- [x] `InputBinding::pressed()` for `DualValue` uses `x && y` ([lib.rs:601](src/lib.rs#L601)), but `state()` uses
  `x || y`. A stick pushed straight up is "not pressed". Use `||` (or `length() > 0`) and fix the doc comment.
- [x] `InputBinding::value()` for `DualValue` averages x and y, so `(1, -1)` gives `0`. Prefer `length()` and document it.

### 1.4 The repoll path drops already-gathered presses **[verified]**
[systems.rs:299](src/systems.rs#L299) starts the repoll with `let mut pressed = false;`, throwing away `r.x`. Any
action that contains a combo (combos *always* repoll) or a clashing chord loses its other bindings and its mock. In the
test, `ActionBinding [Combo(Q,E), KeyX]` with X held → `pressed = false`.
- [x] Use `let mut pressed = r.x.is_pressed();`.

### 1.5 Two `InputBindings<K>` types on one entity share one `InputHandler` **[verified]**
`InputHandler` is not generic, and each `InputManagementPlugin<K>` system ticks it. With `InputBindings<Game>` and
`InputBindings<Menu>` on the same entity under `BufferAll(None)`, **neither action ever became pressed** (the control
test with one `K` works). Each system's `tick` marks the other's inputs stale and resets their buffers. This
blocks the menu/gameplay use case directly (section 2).
- [x] Make it `InputHandler<K>`, or key the state by `TypeId`. Use `#[require(InputHandler<K>)]` on `InputBindings<K>`
  to drop the one-frame delay caused by inserting it through `Commands` ([systems.rs:114](src/systems.rs#L114)).

### 1.6 Combos advance on level, not edge
`expected_is_pressed` hits the combo every frame the expected key is down ([systems.rs:330](src/systems.rs#L330)).
Consequences: repeated activation while held (see 0), and combos with a repeated button (`A, A, B`) complete
by just holding A under `None`, and can **never** complete under `Previous`/`NextMustBeReleased` (prev/next is the
same key as expected).
- [x] Advance only on the expected input's rising edge. The progression rules then become optional strictness
  settings instead of a workaround.
- [x] `expected_is_pressed` calls the state-mutating `poll()` during the repoll phase ([systems.rs:41](src/systems.rs#L41),
  [systems.rs:59](src/systems.rs#L59)). It should only read state (`repoll`-style).
- [x] `ButtonCombo::interrupt` doesn't reset `last_hit`. Harmless today, but worth making consistent.

### 1.7 `DisableInputManager<K>` freezes state **[verified]**
The system skips disabled entities, so bindings keep their last state. After disabling while Jump was `JustPressed`,
then releasing the key, `just_pressed(&Jump)` **stayed `true` forever**. Gameplay systems will keep seeing a press
while a menu is open.
- [x] Reset all bindings to `Released` (and send release events if wanted) on disable, e.g. with an `On<Add,
  DisableInputManager<K>>` observer. Reset the `InputHandler` too.
- [x] `DisableInputManager<K>` can only be built when `K: Default` (`derive(Default)` adds the bound, and the field is
  private). Implement `Default` by hand and add `new()`.

### 1.8 Gamepads in multiplayer are unusable
- [x] `assigned_gamepad` is `pub(crate)` with no setter ([lib.rs:673](src/lib.rs#L673)). With 2+ entities, nobody can
  read a gamepad.
- [x] "Single player" is decided by `bindings.count()` ([systems.rs:108](src/systems.rs#L108)), which counts *every*
  entity with `InputBindings<K>`. Spawning a second entity (an AI, a UI entity, a menu cursor) silently cuts the
  first player off from all gamepads.
- [x] Keyboard and mouse are always shared by every player, so "P1 keyboard, P2 gamepad" can't be expressed. See 3.4.

### 1.9 Clash/buffer behaviour vs docs
- [x] Under `BufferClashing`, inputs that can't clash still get buffered for one frame (Inactive → Buffered on first
  poll, [manager.rs:284-287](src/manager.rs#L284-L287); `count == 1` is only checked at the next tick). The docs
  ([lib.rs:39](src/lib.rs#L39), README) say they are not buffered. Fix: precompute the "clashable" set in
  `update_list` (inputs used by more than one binding, or in a chord) and treat everything else as `Disabled`.
- [x] Buffered taps shorter than the buffer duration are **swallowed**: on release the state goes straight to
  `Inactive` ([manager.rs:135](src/manager.rs#L135)). The docs on `BufferClashing`/`BufferAll`
  ([settings.rs:105](src/settings.rs#L105)) say "if the timer runs out **or the button is unpressed** … will be
  activated". Either emit a one-frame press on release, or fix the docs.
- [x] Changing `ClashSettings`/`ComboSettings` at runtime doesn't reset handler state, despite the comment at
  [lib.rs:698](src/lib.rs#L698). Use `Ref<ClashSettings>::is_changed()` to set `changed`.
- [x] `update_list` never prunes removed inputs, and the frame where bindings changed skips `tick()`
  ([systems.rs:136-140](src/systems.rs#L136-L140)), so stale states survive one more frame. Call `tick` after
  `update_list` either way.

### 1.10 Smaller correctness issues
- [x] `BevyAxisButton::new_negative_only` uses `f32::is_sign_negative` ([button.rs:42](src/button.rs#L42)), so `-0.0`
  counts as pressed. `axis_mod_invert(0.0)` produces `-0.0` once modifiers work. Use `v < 0.0`.
- [x] `value_to_press` treats `NaN` as pressed. Not likely in practice, but `val.abs() > f32::EPSILON` (or a threshold)
  is safer.
- [x] `check_axes` counts the mock as a sample even when it is `0.0` ([systems.rs:423](src/systems.rs#L423)): mock
  `Some(0.0)` plus a stick at `1.0` gives `0.5`.
- [x] `re_check_axes` treats the partial average from `check_axes` as a single sample ([systems.rs:480](src/systems.rs#L480)).
  Three averaged values plus one repolled value gives `(avg+v)/2` instead of `(sum+v)/4`. Carry `(sum, count)` instead.
- [x] `InputBinding::mock_press` on a `DualValue` sets **both** axes to 1 (diagonal). Probably not what anyone wants.
- [x] The docs say values are -1..1, but mouse motion and scroll are raw deltas. Document this, or normalize behind an
  opt-in modifier.
- [x] `HashMap` iteration order makes Unbuffered clash resolution and event order nondeterministic between runs
  ([lib.rs:672](src/lib.rs#L672)). That hurts tests, replays and AI training. See 4.2.

### 1.11 A single `BevyAxisButton` ignores its press function **[verified 2026-12-30]**
`ButtonBinding::Single` uses `v.is_pressed()` in both the first pass ([systems.rs:177](src/systems.rs#L177)) and the
repoll ([systems.rs:342](src/systems.rs#L342)) instead of `ButtonBindingKind::apply`. So `new_custom`,
`new_positive_only` and `new_negative_only` do nothing outside chords, combos and plus/minus pairs: any non-zero value
is a press. With `new_custom(LeftStickY, |v| v > 0.5)` and the stick at `0.2`, the action was pressed.
- [x] Use `.apply(v)` in both places. Using a stick for menu navigation depends on it.

---

## 2. Feature: switching input mappings (menus / contexts)

Goal: gameplay, menu, dialog, vehicle and similar contexts, without stale presses or input bleed.

- [x] **Prerequisites:** fix 1.5 (per-`K` handler) and 1.7 (reset on disable). Without them, "one `K` per context"
  doesn't work today.
- [x] **Expose a system set** `InletSystems<K>` (and a global `InletSystems::All`). Users can then
  `.configure_sets(PreUpdate, InletSystems::<Game>.run_if(in_state(AppState::Playing)))` and order their systems
  after input. Note: a plain `run_if` has the same freezing problem as 1.7, so pair it with the reset below.
- [x] **First-class contexts:** an `InputContext<K>` component (or an `enabled` flag on `InputBindings<K>`) plus
  `ActiveContexts`/a context stack with priority:
  - [x] On deactivate: reset to `Released`, clear combos, clear buffers.
  - [x] On activate: **consume held inputs until released**. The Confirm press that closes the menu must not turn
    into a gameplay Jump on the next frame. Implement as a per-input "blocked until released" flag in the handler.
  - [x] Optional **input consumption across layers**: a higher-priority context (pause overlay) consumes the inputs it
    binds, so lower contexts (gameplay) don't see them, while unbound inputs (camera look) still pass through.
    Clash resolution already does this inside one map, so extend it across maps.
  - [x] **Contexts must span maps with different `K`.** voxture has nine binding enums, each with its own plugin, and
    opening the pause menu has to turn off all the gameplay ones at once. A context named per `K` can't do that, so
    use one id or marker that maps of any `K` can share. Consumption across them also needs the per-`K` gather
    systems to run in a defined order, highest priority first.
  - [x] "Consume until released" is for buttons. For axes, decide per binding: a stick that is already pushed when the
    context changes should usually carry over at once (see section 7).
  - The case to test against: in voxture, Escape closes the settings page and is also Back on the screen behind it.
    One press must do only one of them. voxture clears `just_pressed` to manage this today, which doesn't work for
    `inlet`, since it derives presses from `pressed()`.
- [x] **Hot-swapping maps:** `InputBindings::replace_bindings(map)`, `remove_binding(&K)`, `clear()`,
  `get_binding_mut(&K)` (marks `changed`), `iter()`/`keys()`. Today the map can only grow.
- [x] **Rebinding UI support:**
  - [x] An "await next input" helper/resource that reports the next `BevyInputKind` pressed (with a threshold for axes),
    for "press a key for Jump" screens.
  - [x] Conflict detection: `InputBindings::conflicts()` lists actions sharing an input.
  - [x] Serialization: an optional `serde` feature and `Reflect` derives for binding types, to save and load user
    remaps. `fn` pointers (`is_pressed_fn`, `event_trigger`, `AxisModifier`) block this: replace the common cases with
    data enums (`Threshold(f32)`, `Positive`, `Negative`, `DeadZone(f32)`…) and keep `Custom(fn)` for the rest
    (skipped by serde).
  - [x] Glyph/label helpers: `InputBinding::input_kinds()` exists; add a stable `Display` for `BevyInputKind` so UIs
    can show "Press [Space]".
  - [x] **Last device used** (wanted by voxture, 2026-12-30): a resource that says whether keyboard and mouse, a gamepad (and which
    one) or touch gave input last for each player, and that changes only when the kind or the gamepad does. A UI can
    then show the glyphs for it. Stick drift, small mouse motion and injected or replayed input must not switch it,
    so axes need a threshold. Add a way to get an action's bindings for one device.
- [x] **Text fields during play** (wanted by voxture, 2026-12-30, for chat or a console). The application owns layout,
  cursor editing, pasting, and input methods.
  - [x] `ActiveContexts::push_exclusive` suspends every lower input map, including unnamed maps. A console can use
    an empty context and leave the gameplay layer registered below it.
  - [x] `ContextText` delivers Bevy keyboard messages for the active context. It filters keys held at activation,
    including their repeats, until each key is released. The raw messages remain available to other Bevy readers.
  - [x] Regression tests cover holding T to open a field, typing other keys while T is held, pressing two keys on
    the opening update, and keeping Enter out of gameplay after submitting chat.
- [x] **Menu-friendly conditions:** key repeat / auto-repeat for navigation (`RepeatAfter { delay, rate }`). Holding
  down on the d-pad or stick should step through a list. Add a stick-as-d-pad helper with hysteresis
  (press at 0.5, release at 0.3).

---

## 3. Feature: mock input for tests and AI agents

What's wrong with mocking today:
- It can't be reached from outside the crate: `InputBindings` has no `get_binding_mut`, and `bindings` is
  `pub(crate)`. You can only mock *before* registering.
- The mock is a level that stays set until cleared, OR-ed in after clash resolution. It skips chords, combos, clashes and
  buffering, so it doesn't test the real pipeline.
- It is dropped in the repoll path (1.4) and dilutes axis averages (1.10).
- All timing uses `std::time::Instant::now()`, so hold durations, combo tolerance and buffer timers need real sleeps in
  tests, and nothing is deterministic.

Recommended design: two layers.

### 3.1 Action-level injection (semantic: for AI agents and gameplay tests)
- [x] `InputBindings` API keyed by action: `press(&K)`, `release(&K)`, `tap(&K)` (pressed for exactly one
  update, then released), `hold(&K, Duration | frames)`, `set_value(&K, f32)`, `set_dual_value(&K, Vec2)`,
  `clear_injected()`.
- [x] Inject *before* `feed` inside the system, so `JustPressed`/`JustReleased` transitions, `auto_hold` and
  `InletEvent`s behave exactly as with real input.
- [x] Optionally, a `MockMode` per entity: `Merge` (OR with devices) or `Exclusive` (ignore devices entirely). AI-driven
  entities must not react to the human's keyboard.
- [x] A `Message`-based path as well, e.g. `InjectAction<K> { entity, action, value }`, so external agents and scripts can
  drive input without query access.

### 3.2 Device-level virtual input (exercises the full pipeline: chords, combos, clash)
- [x] Add a `VirtualInput` component: pressed `BevyButtonKind`s plus `BevyAxisKind` values. `InputHandler::update`
  reads it instead of, or merged with, the Bevy resources.
- [x] This is also the natural place for **input sources** (3.4).

### 3.3 Deterministic time and test harness
- [x] Replace `Instant::now()` with Bevy time: pass `Res<Time<Real>>` (or a configurable `Time` type) into the system and
  store `Duration` timestamps instead of `Instant`. Tests can then use `TimeUpdateStrategy::ManualDuration`. It also
  fixes wasm: `std::time::Instant` panics on `wasm32-unknown-unknown`. At minimum switch to
  `bevy::platform::time::Instant`.
- [x] Ship a small `inlet::testing` module (behind a feature): `test_app::<K>()` (MinimalPlugins + InputPlugin + plugin),
  `press_key`/`release_key`/`set_axis` helpers, and `step(n)`.
- [x] **Record and replay** (wanted, 2026-12-30): an `InputRecorder<K>` that logs per-frame action states (or raw device
  input), and an `InputScript<K>` that plays a timeline back (`[(frame, Inject)]`). Useful for regression tests, demos, bug
  reports and imitation-learning datasets.
  - [x] The recorder's output is an `InputScript`, so a recording can be played without converting it, and scripts
    written by hand and recorded ones are the same thing.
  - [x] Play once, a number of times, or in a loop, and stop at any point, which releases everything it held.
  - [x] Record the frame times too. Holds, combos and menu repeat depend on time, so a replay needs the same steps.
  - [x] Saving to a file needs the `serde` feature (section 2, rebinding).
- [x] **Observation API for agents:** `InputBindings::snapshot() -> Vec<(K, ActionSnapshot)>` (type, state, value,
  held duration), plus action introspection (list the actions and whether each is button, axis or dual axis). An agent
  can then discover the action space and read its effect without game-specific glue. Serializable with the `serde`
  feature.

### 3.4 Input sources and device assignment (needed by mocking and by 1.8)
- [x] An `InputSource` component: `{ keyboard_mouse: bool, gamepads: GamepadSelection (All | One(Entity) | None),
  virtual: bool }`, replacing the hidden `assigned_gamepad` and the `players == 1` heuristic.
- [x] Optional auto-assignment: on `GamepadConnectionEvent`, give the gamepad to the lowest `PlayerIndex` that has none;
  on disconnect, clear it and emit an `InletDeviceLost` message (a "reconnect controller" UI needs it).

---

## 4. Performance

Per-frame allocations are the main cost. All of these are small, but they run for every binding, every entity, every frame.
- [x] Remove per-frame allocations:
  - `ButtonChord::input_kinds()` allocates a `Vec` on every poll ([systems.rs:167](src/systems.rs#L167),
    [systems.rs:304](src/systems.rs#L304)). Cache `Vec<BevyInputKind>` in the chord at construction.
  - `vec![p.kind()]` in `expected_is_pressed` ([systems.rs:40](src/systems.rs#L40), [systems.rs:58](src/systems.rs#L58))
    and [systems.rs:343](src/systems.rs#L343). Use `&[p.kind()]`.
  - `repoll`/`re` vectors and `gamepads` `collect()` every frame per entity ([systems.rs:121](src/systems.rs#L121),
    [systems.rs:157](src/systems.rs#L157)). Reuse buffers stored in a `Local` or in the handler, or use `SmallVec`.
  - `key.clone()` into `Repoll` for every repolled binding. Store indices instead (with an `IndexMap`, see below).
- [x] `poll_interrupt` walks the whole `clashables` map with a linear `contains` per combo per frame
  ([manager.rs:222](src/manager.rs#L222)). Track "inputs newly pressed this frame" once per tick (also fixes 0).
- [x] Use `IndexMap` (or a `Vec<(K, InputBinding)>` + `HashMap<K, usize>`) for bindings, giving deterministic order.
  Sort by descending chord length when bindings change, so Unbuffered clash resolution mostly settles in the first pass
  and repolls become rare.
- [x] Evaluate repeated keyboard reads. The 0.8 profile above did not warrant a shared device cache for the local-player workload.
- [x] Evaluate idle-map skipping. The 0.8 profile above did not warrant extra change tracking.

---

## 5. API and ergonomics

- [x] Add `#[derive(Debug)]` to `InputBindings`, `InputBinding`, `ActionBinding`, `ValueBinding`, `DualValueBinding`,
  `ButtonEventBinding`, `InputHandler` and `ValueState`.
- [x] Merge `InputValue` and `TriggerValue` into one type, or give `TriggerValue` the same accessors.
- [x] `ValueBinding::with_event(fn(f32) -> bool)` fires every frame while the predicate holds. Offer the same condition
  enum as buttons (`WhenNonZero`, `WhenChanged`, `WhileNonZero`…) for consistency.
- [x] Add an `InputBindings::action_state(&K) -> Option<ButtonState>` that distinguishes "unbound" from "released".
  Today a typo'd or missing key silently returns defaults. Add a `debug_assert`/log under `inlet_log`.
- [x] Turn `ButtonEventBinding::None` into `Option<ButtonEventBinding>` (or keep it, but drop `is_none`, which shadows
  `Option` naming).
- [x] `PlayerIndex` docs say removing it stops events. Consider an explicit opt-out marker instead, since the observer
  re-adds the index when `InputBindings` is re-added.
- [x] Trigger and stick helpers on `AxisBinding`: `gamepad_left_trigger()`, `gamepad_right_trigger()` (resolves the
  simple-example TODO), and `gamepad_left_stick()`/`right_stick()` returning a `DualValueBinding`.
- [x] Configurable aggregation for multiple axis bindings (`Average` (current) | `MaxAbs` | `SumClamped`). Averaging
  keyboard `1.0` with a stick at `0.3` gives `0.65`, which feels wrong when both devices are touched; `MaxAbs` is the
  common default elsewhere.
- [x] Support logical `Key` (layout-aware) next to `KeyCode`; it is already stubbed in a comment ([manager.rs:408](src/manager.rs#L408)).
- [x] Touch support for digital presses and position or motion axes.

---

## 6. Docs, examples, tooling

- [x] **Doctests fail:** 2 of the 3 code blocks in the lib docs don't compile (no imports, undefined `InputTypes`).
  Add hidden `# use …` lines, or mark them `ignore` and point to the example file.
- [x] 13 rustdoc warnings (unresolved links: `examples/events.rs`, `NoBreak`, `BufferAll`, `ButtonChord`, …). Use
  full paths such as `[`NoBreak`](ComboInterruptSettings::NoBreak)`.
- [x] Stale references:
  - `examples/events.rs` ([lib.rs:21](src/lib.rs#L21), README) doesn't exist.
  - `InputManagementPlugin<InputTypes, MessageType>` ([lib.rs:276](src/lib.rs#L276), README): there is only one
    generic now.
  - `SimpleInputManagementPlugin`/`SimpleInputBindings` ([examples/simple.rs:96](examples/simple.rs#L96),
    [examples/simple.rs:130](examples/simple.rs#L130)) don't exist.
  - The README section "`events` and `poll-only`" should be "`simple`".
  - Leftovers from the old event API in [tests/test.rs](tests/test.rs): `GenericActionsMessage` is unused, and
    `move_player` has an inverted condition.
  - The `InputHandler` doc ([manager.rs:1](src/manager.rs#L1)) and `ActionBinding::feed` doc ("returns a `T`") are
    out of date.
- [x] Generate the README from the crate docs (`cargo-rdme`) so the two copies don't drift.
- [x] Clippy: 7 lib warnings (collapsible `if`, `unwrap_or_else` closures, derivable `Default` on `InputHandler`,
  13-argument system). The big system will shrink once it is split into gather, resolve and feed stages, and device
  resources can go in a `SystemParam` struct.
- [x] **Tests:** the only test doesn't run an `App`. Add integration tests (MinimalPlugins + InputPlugin) for each item
  marked [verified] above, plus a matrix of chord × clash strategy, combo × interrupt × progression, events and mocking.
  The review probes are a starting point.
- [x] Test compile time: dev-dependencies enable all Bevy default features (render, audio, …), so `cargo test` took
  **over 10 minutes** from cold. Gate the examples' needs behind a feature (`[[example]] required-features =
  ["examples"]`) and keep dev-deps minimal for tests.
- [x] Add CI (fmt, clippy `-D warnings`, test, doc with `-D rustdoc::broken_intra_doc_links`) and a wasm build check
  (catches the `Instant` issue).
- [x] Remove the dead `// pub mod clash;` in [lib.rs:280](src/lib.rs#L280).

---

## 7. Feature: axes that change action while a button is held

Goal: the same axis feeds another action while a button or chord is held. Example: the left stick moves the character,
but while LB is held it flies a drone that belongs to the character, and the character stands still.

Nothing covers this today. `ButtonChord` holds only buttons and gives a press, not a value, and `AxisBinding` is
one input or a plus/minus pair. Contexts (section 2) would switch a whole map, which is more than one stick.

- [x] **Within one map:** let an `AxisBinding` name buttons that must be held, e.g.
  `AxisBinding::gamepad_left_stick_x().while_held(ButtonChord::new(vec![GamepadButton::LeftTrigger.into()]))` (Bevy
  calls LB `LeftTrigger`). `Move` binds the plain stick and `MoveDrone` the held one. It must work for every kind of
  axis: sticks, triggers, mouse motion, scroll and plus/minus pairs.
- [x] **Resolve it as a clash:** the held buttons plus the axis count as a longer chord, so the longest match wins, as
  it does for buttons. LB+RB+stick then beats LB+stick.
- [x] **Switch at once, both ways.** Pressing or releasing LB with the stick already pushed must move the value over in
  the same frame, with no frame where both or neither get it. The current clash state can't do this: a longer chord
  takes over one frame late (`last_chord_len`), and with `chord_regression` off the plain binding stays suppressed
  after LB is released, until the stick is centred. Offer "wait until centred" as an option.
- [x] **Resolve the stick as a whole.** `DualValueBinding` polls x and y apart, and an axis at 0 counts as not pressed.
  Decide ownership from the held buttons, not from whether each axis is non-zero.
- [x] **LB with its own action** (decided 2026-12-30): the clash settings decide whether LB's own action fires, exactly as
  for a button that is also part of a `ButtonChord`. No separate rule for axes.
- [x] **An action for the switch itself** (decided 2026-12-30): optionally name an action that is pressed for as long as the
  held buttons are, whether or not the stick is moved, so systems can react to the change of control mode (show the
  drone's HUD, move the camera). It has the usual `just_pressed`/`just_released` and `InletEvent`s. It is not part of
  the clash, so it never suppresses another action and is never suppressed by one.
- [x] **Across maps:** the drone may have its own `K` (voxture has separate enums for walking and drone movement). Let a
  held button activate a context, and have that context consume only the axes it binds, so the rest of the character's
  controls keep working.
- [x] **Tests:** LB before the stick and the stick before LB, release in both orders, a longer chord, mouse motion, and
  each clash strategy.

---

## 8. Feature: fixed timestep and networking

From voxture's plan (its `plan/14-dependencies.md`). Not needed before its networking work.

- [x] **Fixed-tick input:** sample once per frame and let `FixedUpdate` systems consume each press exactly once per
  tick. Read directly, `just_pressed` is missed when a frame has no tick and seen twice when it has two.
- [x] **Input as commands:** turn a player's action states into serializable per-player commands that a server and
  client prediction can replay. The snapshot in 3.3 and the injection in 3.1 are most of this.
- [x] **Headless:** run without input devices or Bevy's `InputPlugin`, whose resources the gather system requires today.

---

## 9. Feature: capturing any input for a bindings menu

Wanted by voxture (2026-12-30), after its bindings menu was used with a real gamepad. `InputCapture` reports the next
input of any device, but the menu had to correct or refuse what it got (`capture` in voxture's `src/ui/bindings.rs`).

- [x] **Say what is wanted:** a request with the device (keyboard and mouse, gamepad, touch) and the form (button, axis or
  either). Skip other inputs and keep waiting, so that a menu does not have to refuse them and start again.
- [x] **A trigger is one input.** It is reported as an analog value and as a button, and the button counts as pressed later:
  with a capture threshold of 0.55 and Bevy's 0.75, a slow pull gives `Axis(GamepadButton(LeftTrigger2))` and a fast one
  the button. voxture refused the first for an action such as Aim. Return the form that was asked for, and only once
  the button is pressed. Otherwise the menu's own trigger binding sees the rest of the pull as a new press.
- [x] **Return a binding, not only the input:** a `ButtonBindingKind` for a button request, with the direction of a stick
  (`AxisPress::Stick`) and a threshold for other axes. Today a stick gives only its axis, which does not say up or
  down, and as a button it presses at any value that is not zero.
- [x] **Axes that do not rest at zero:** some gamepads report triggers from -1 to 1. Compare with the value at the start of
  the capture instead of with zero.
- [x] **Cancel inputs** in the request (such as Escape), told apart from a captured input.
- [x] **Which gamepad** the input came from, for local multiplayer.
- [x] **Ignore mouse and touch motion for a button** (found when voxture moved to it, 2026-12-30): nudging the mouse while
  the menu waited for a key bound "Mouse X". The scroll wheel still counts, with its direction.
- [x] **Do not capture the release of the button that started the request** (found in voxture, 2026-12-30): A opens the
  prompt and is still held, its analog value was taken for the resting one, and letting go of it bound A.
- [x] Tests: a slow and a fast pull, one let go of half way, both directions of a stick, a filtered device, and cancelling.

## 10. Bindings that change while their input is held

- [x] **Do not press again:** `replace_bindings` and registering a binding reset its state, so an input that is still held
  is a new press. In voxture a held A flipped a setting on every frame, since each change of a setting registered the
  maps again (cause read from the code, not reproduced here). voxture now registers only what changed. Keep the state
  of a binding that is equal, and wait for the release of the held inputs of one that is not. Reproduce it first.

## 11. Gamepads without a mapping

- [x] **Correct Xbox gamepads that `gilrs` does not know.** With an Elite 2 of newer firmware (`045e:0b00`, version `0516`)
  on Linux, Bevy reports X as `North` and Y as `West`, and the triggers as the axes `LeftZ` and `RightZ`. Move
  voxture's workaround here (`XboxPadPlugin` in its `src/input/pads.rs`), behind a feature if it needs `gilrs` itself.
- [ ] Report the missing mapping to [gilrs upstream](https://gitlab.com/gilrs-project/gilrs/-/issues).
  The local workaround is covered by simulated input. An upstream report still needs a GitLab session and, for a
  database entry, the full controller GUID and mapping captured from the affected hardware.

## 12. Chords and layers for a game's contexts

Wanted by voxture (2026-12-31), whose bindings menu gets chords and whose ways to move become contexts.

- [x] **Capture a chord:** `CaptureOptions::chords` collects what is held together, and `CapturedBinding::Chord` returns it.
- [x] **Chord priority:** higher priorities consume shared inputs across active maps and contexts.
- [x] **Ordered chords:** require a fresh press after an out-of-order input. On an end of an axis, a guard with the end's button in it is the whole chord.
- [x] **The longest chord wins at equal priority** in all maps of a player under the default clash strategy.
- [x] **A chord on an end of an axis:** `while_held` on a pair of buttons hides shorter bindings in all maps, like a chord of an action.
- [x] **`ActiveContexts::push_with`:** a layer that takes only the buttons it uses (`ContextPriority::OverwriteExact`), one that also turns off
  lower chords that are part of its longer ones (`OverwriteSimilar`), and one that
  starts with what is held already (`carry_held`).
- [x] **Buffered clash strategies wait for a chord of another map** of the player, while that map is active. The mouse and its
  wheel do not wait, since their input lasts one update and would be lost.
- [ ] A tap shorter than the buffer delay is lost. It could act once on release when no chord formed, which would make the
  buffered strategies usable with longer delays.
