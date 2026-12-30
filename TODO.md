# TODO

Legend: **[verified]** = reproduced with a throwaway Bevy integration test (MinimalPlugins + InputPlugin,
driving `ButtonInput<KeyCode>`) during the 2026-12-18 review. Unmarked items come from reading the code.

---

## 0. Existing TODOs — verification

- [ ] **Combo progression None doesn't activate combos if the previous buttons are still held.** **[verified]**, but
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
- [ ] Inline TODOs still in the code, all still valid:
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
- [ ] `WhenPressedFor(_, activated)` never resets `activated` on release, so it fires once per binding lifetime
  ([button.rs:746](src/button.rs#L746)).
- [ ] The `duration` in `InletEvent` is `start.elapsed()` right after `start` was reset ([button.rs:640](src/button.rs#L640)),
  so `WhenPressed`/`WhenReleased` always report ~0. For `WhenReleased` users want the hold duration: keep the
  previous press length when transitioning to `JustReleased`.
- [ ] `DualValueBinding::feed` reports only the X axis' transition time ([axis.rs:764](src/axis.rs#L764)). Use
  `self.last_transition()`.

### 1.2 Axis modifier stacks are never applied **[verified]**
`AxisBinding::mod_stack`, `ValueBinding::mod_stack` and `DualValueBinding::{x,y}_mod_stack` are stored but never read.
`check_axes` and `re_check_axes` ignore them. `AxisBinding::keyboard_ws().invert()` returned `+1` with W held. So
`invert()`, `sensitivity`, `dead_zone` etc. do nothing, including the `mouse_y_scroll().invert()` in the
simple example.
- [ ] Apply each `AxisBinding`'s stack per binding, then the `ValueBinding`/`DualValueBinding` stack on the aggregate.
- [ ] `axis_mod_dead_zone` uses `value < config` ([axis.rs:76](src/axis.rs#L76)), which zeroes **every negative value**.
  Use `value.abs() < config`. Consider a radial dead zone for `DualValueBinding` (per-axis dead zones make sticks
  feel square).
- [ ] Rename `AxisModifier::do_thing` → `apply`. Drop the redundant `.clone()` on the `INVERT` const ([axis.rs:412](src/axis.rs#L412)).

### 1.3 `InputBinding::state()` is inverted for `ValueBinding` **[verified]**
[lib.rs:560-565](src/lib.rs#L560-L565): `value == 0.0 → Pressed`. An idle value binding reported `Pressed`; with input
it reported `Released`. It also never produces `JustPressed`/`JustReleased` for value or dual bindings.
- [ ] Use the existing `value_binding.state().action_state()`. For dual values, build a `ValueState` from the
  vector length.
- [ ] `InputBinding::pressed()` for `DualValue` uses `x && y` ([lib.rs:601](src/lib.rs#L601)), but `state()` uses
  `x || y`. A stick pushed straight up is "not pressed". Use `||` (or `length() > 0`) and fix the doc comment.
- [ ] `InputBinding::value()` for `DualValue` averages x and y, so `(1, -1)` gives `0`. Prefer `length()` and document it.

### 1.4 The repoll path drops already-gathered presses **[verified]**
[systems.rs:299](src/systems.rs#L299) starts the repoll with `let mut pressed = false;`, throwing away `r.x`. Any
action that contains a combo (combos *always* repoll) or a clashing chord loses its other bindings and its mock. In the
test, `ActionBinding [Combo(Q,E), KeyX]` with X held → `pressed = false`.
- [ ] Use `let mut pressed = r.x.is_pressed();`.

### 1.5 Two `InputBindings<K>` types on one entity share one `InputHandler` **[verified]**
`InputHandler` is not generic, and each `InputManagementPlugin<K>` system ticks it. With `InputBindings<Game>` and
`InputBindings<Menu>` on the same entity under `BufferAll(None)`, **neither action ever became pressed** (the control
test with one `K` works). Each system's `tick` marks the other's inputs stale and resets their buffers. This
blocks the menu/gameplay use case directly (section 2).
- [ ] Make it `InputHandler<K>`, or key the state by `TypeId`. Use `#[require(InputHandler<K>)]` on `InputBindings<K>`
  to drop the one-frame delay caused by inserting it through `Commands` ([systems.rs:114](src/systems.rs#L114)).

### 1.6 Combos advance on level, not edge
`expected_is_pressed` hits the combo every frame the expected key is down ([systems.rs:330](src/systems.rs#L330)).
Consequences: repeated activation while held (see 0), and combos with a repeated button (`A, A, B`) complete
by just holding A under `None`, and can **never** complete under `Previous`/`NextMustBeReleased` (prev/next is the
same key as expected).
- [ ] Advance only on the expected input's rising edge. The progression rules then become optional strictness
  settings instead of a workaround.
- [ ] `expected_is_pressed` calls the state-mutating `poll()` during the repoll phase ([systems.rs:41](src/systems.rs#L41),
  [systems.rs:59](src/systems.rs#L59)). It should only read state (`repoll`-style).
- [ ] `ButtonCombo::interrupt` doesn't reset `last_hit`. Harmless today, but worth making consistent.

### 1.7 `DisableInputManager<K>` freezes state **[verified]**
The system skips disabled entities, so bindings keep their last state. After disabling while Jump was `JustPressed`,
then releasing the key, `just_pressed(&Jump)` **stayed `true` forever**. Gameplay systems will keep seeing a press
while a menu is open.
- [ ] Reset all bindings to `Released` (and send release events if wanted) on disable, e.g. with an `On<Add,
  DisableInputManager<K>>` observer. Reset the `InputHandler` too.
- [ ] `DisableInputManager<K>` can only be built when `K: Default` (`derive(Default)` adds the bound, and the field is
  private). Implement `Default` by hand and add `new()`.

### 1.8 Gamepads in multiplayer are unusable
- [ ] `assigned_gamepad` is `pub(crate)` with no setter ([lib.rs:673](src/lib.rs#L673)). With 2+ entities, nobody can
  read a gamepad.
- [ ] "Single player" is decided by `bindings.count()` ([systems.rs:108](src/systems.rs#L108)), which counts *every*
  entity with `InputBindings<K>`. Spawning a second entity (an AI, a UI entity, a menu cursor) silently cuts the
  first player off from all gamepads.
- [ ] Keyboard and mouse are always shared by every player, so "P1 keyboard, P2 gamepad" can't be expressed. See 3.4.

### 1.9 Clash/buffer behaviour vs docs
- [ ] Under `BufferClashing`, inputs that can't clash still get buffered for one frame (Inactive → Buffered on first
  poll, [manager.rs:284-287](src/manager.rs#L284-L287); `count == 1` is only checked at the next tick). The docs
  ([lib.rs:39](src/lib.rs#L39), README) say they are not buffered. Fix: precompute the "clashable" set in
  `update_list` (inputs used by more than one binding, or in a chord) and treat everything else as `Disabled`.
- [ ] Buffered taps shorter than the buffer duration are **swallowed**: on release the state goes straight to
  `Inactive` ([manager.rs:135](src/manager.rs#L135)). The docs on `BufferClashing`/`BufferAll`
  ([settings.rs:105](src/settings.rs#L105)) say "if the timer runs out **or the button is unpressed** … will be
  activated". Either emit a one-frame press on release, or fix the docs.
- [ ] Changing `ClashSettings`/`ComboSettings` at runtime doesn't reset handler state, despite the comment at
  [lib.rs:698](src/lib.rs#L698). Use `Ref<ClashSettings>::is_changed()` to set `changed`.
- [ ] `update_list` never prunes removed inputs, and the frame where bindings changed skips `tick()`
  ([systems.rs:136-140](src/systems.rs#L136-L140)), so stale states survive one more frame. Call `tick` after
  `update_list` either way.

### 1.10 Smaller correctness issues
- [ ] `BevyAxisButton::new_negative_only` uses `f32::is_sign_negative` ([button.rs:42](src/button.rs#L42)), so `-0.0`
  counts as pressed. `axis_mod_invert(0.0)` produces `-0.0` once modifiers work. Use `v < 0.0`.
- [ ] `value_to_press` treats `NaN` as pressed. Not likely in practice, but `val.abs() > f32::EPSILON` (or a threshold)
  is safer.
- [ ] `check_axes` counts the mock as a sample even when it is `0.0` ([systems.rs:423](src/systems.rs#L423)): mock
  `Some(0.0)` plus a stick at `1.0` gives `0.5`.
- [ ] `re_check_axes` treats the partial average from `check_axes` as a single sample ([systems.rs:480](src/systems.rs#L480)).
  Three averaged values plus one repolled value gives `(avg+v)/2` instead of `(sum+v)/4`. Carry `(sum, count)` instead.
- [ ] `InputBinding::mock_press` on a `DualValue` sets **both** axes to 1 (diagonal). Probably not what anyone wants.
- [ ] The docs say values are -1..1, but mouse motion and scroll are raw deltas. Document this, or normalize behind an
  opt-in modifier.
- [ ] `HashMap` iteration order makes Unbuffered clash resolution and event order nondeterministic between runs
  ([lib.rs:672](src/lib.rs#L672)). That hurts tests, replays and AI training. See 4.2.

---

## 2. Feature: switching input mappings (menus / contexts)

Goal: gameplay, menu, dialog, vehicle and similar contexts, without stale presses or input bleed.

- [ ] **Prerequisites:** fix 1.5 (per-`K` handler) and 1.7 (reset on disable). Without them, "one `K` per context"
  doesn't work today.
- [ ] **Expose a system set** `InletSystems<K>` (and a global `InletSystems::All`). Users can then
  `.configure_sets(PreUpdate, InletSystems::<Game>.run_if(in_state(AppState::Playing)))` and order their systems
  after input. Note: a plain `run_if` has the same freezing problem as 1.7, so pair it with the reset below.
- [ ] **First-class contexts:** an `InputContext<K>` component (or an `enabled` flag on `InputBindings<K>`) plus
  `ActiveContexts`/a context stack with priority:
  - [ ] On deactivate: reset to `Released`, clear combos, clear buffers.
  - [ ] On activate: **consume held inputs until released**. The Confirm press that closes the menu must not turn
    into a gameplay Jump on the next frame. Implement as a per-input "blocked until released" flag in the handler.
  - [ ] Optional **input consumption across layers**: a higher-priority context (pause overlay) consumes the inputs it
    binds, so lower contexts (gameplay) don't see them, while unbound inputs (camera look) still pass through.
    Clash resolution already does this inside one map, so extend it across maps.
- [ ] **Hot-swapping maps:** `InputBindings::replace_bindings(map)`, `remove_binding(&K)`, `clear()`,
  `get_binding_mut(&K)` (marks `changed`), `iter()`/`keys()`. Today the map can only grow.
- [ ] **Rebinding UI support:**
  - [ ] An "await next input" helper/resource that reports the next `BevyInputKind` pressed (with a threshold for axes),
    for "press a key for Jump" screens.
  - [ ] Conflict detection: `InputBindings::conflicts()` lists actions sharing an input.
  - [ ] Serialization: an optional `serde` feature and `Reflect` derives for binding types, to save and load user
    remaps. `fn` pointers (`is_pressed_fn`, `event_trigger`, `AxisModifier`) block this: replace the common cases with
    data enums (`Threshold(f32)`, `Positive`, `Negative`, `DeadZone(f32)`…) and keep `Custom(fn)` for the rest
    (skipped by serde).
  - [ ] Glyph/label helpers: `InputBinding::input_kinds()` exists; add a stable `Display` for `BevyInputKind` so UIs
    can show "Press [Space]".
- [ ] **Menu-friendly conditions:** key repeat / auto-repeat for navigation (`RepeatAfter { delay, rate }`). Holding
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
- [ ] `InputBindings` API keyed by action: `press(&K)`, `release(&K)`, `tap(&K)` (pressed for exactly one
  update, then released), `hold(&K, Duration | frames)`, `set_value(&K, f32)`, `set_dual_value(&K, Vec2)`,
  `clear_injected()`.
- [ ] Inject *before* `feed` inside the system, so `JustPressed`/`JustReleased` transitions, `auto_hold` and
  `InletEvent`s behave exactly as with real input.
- [ ] Optionally, a `MockMode` per entity: `Merge` (OR with devices) or `Exclusive` (ignore devices entirely). AI-driven
  entities must not react to the human's keyboard.
- [ ] A `Message`-based path as well, e.g. `InjectAction<K> { entity, action, value }`, so external agents and scripts can
  drive input without query access.

### 3.2 Device-level virtual input (exercises the full pipeline: chords, combos, clash)
- [ ] Add a `VirtualInput` component: pressed `BevyButtonKind`s plus `BevyAxisKind` values. `InputHandler::update`
  reads it instead of, or merged with, the Bevy resources.
- [ ] This is also the natural place for **input sources** (3.4).

### 3.3 Deterministic time and test harness
- [ ] Replace `Instant::now()` with Bevy time: pass `Res<Time<Real>>` (or a configurable `Time` type) into the system and
  store `Duration` timestamps instead of `Instant`. Tests can then use `TimeUpdateStrategy::ManualDuration`. It also
  fixes wasm: `std::time::Instant` panics on `wasm32-unknown-unknown`. At minimum switch to
  `bevy::platform::time::Instant`.
- [ ] Ship a small `inlet::testing` module (behind a feature): `test_app::<K>()` (MinimalPlugins + InputPlugin + plugin),
  `press_key`/`release_key`/`set_axis` helpers, and `step(n)`.
- [ ] **Record and replay:** an `InputRecorder<K>` that logs per-frame action states (or raw device input), and an
  `InputScript<K>` that plays a timeline back (`[(frame, Inject)]`). Useful for regression tests, demos, bug
  reports and imitation-learning datasets.
- [ ] **Observation API for agents:** `InputBindings::snapshot() -> Vec<(K, ActionSnapshot)>` (type, state, value,
  held duration), plus action introspection (list the actions and whether each is button, axis or dual axis). An agent
  can then discover the action space and read its effect without game-specific glue. Serializable with the `serde`
  feature.

### 3.4 Input sources and device assignment (needed by mocking and by 1.8)
- [ ] An `InputSource` component: `{ keyboard_mouse: bool, gamepads: GamepadSelection (All | One(Entity) | None),
  virtual: bool }`, replacing the hidden `assigned_gamepad` and the `players == 1` heuristic.
- [ ] Optional auto-assignment: on `GamepadConnectionEvent`, give the gamepad to the lowest `PlayerIndex` that has none;
  on disconnect, clear it and emit an `InletDeviceLost` message (a "reconnect controller" UI needs it).

---

## 4. Performance

Per-frame allocations are the main cost. All of these are small, but they run for every binding, every entity, every frame.
- [ ] Remove per-frame allocations:
  - `ButtonChord::input_kinds()` allocates a `Vec` on every poll ([systems.rs:167](src/systems.rs#L167),
    [systems.rs:304](src/systems.rs#L304)). Cache `Vec<BevyInputKind>` in the chord at construction.
  - `vec![p.kind()]` in `expected_is_pressed` ([systems.rs:40](src/systems.rs#L40), [systems.rs:58](src/systems.rs#L58))
    and [systems.rs:343](src/systems.rs#L343). Use `&[p.kind()]`.
  - `repoll`/`re` vectors and `gamepads` `collect()` every frame per entity ([systems.rs:121](src/systems.rs#L121),
    [systems.rs:157](src/systems.rs#L157)). Reuse buffers stored in a `Local` or in the handler, or use `SmallVec`.
  - `key.clone()` into `Repoll` for every repolled binding. Store indices instead (with an `IndexMap`, see below).
- [ ] `poll_interrupt` walks the whole `clashables` map with a linear `contains` per combo per frame
  ([manager.rs:222](src/manager.rs#L222)). Track "inputs newly pressed this frame" once per tick (also fixes 0).
- [ ] Use `IndexMap` (or a `Vec<(K, InputBinding)>` + `HashMap<K, usize>`) for bindings, giving deterministic order.
  Sort by descending chord length when bindings change, so Unbuffered clash resolution mostly settles in the first pass
  and repolls become rare.
- [ ] `InputHandler::update` reads every known input for every entity. With N players this repeats the same keyboard
  reads. Fine for now; if it matters, compute device values once per frame into a shared resource.
- [ ] Skip the work for entities whose devices didn't change and whose bindings hold no timers. Only worth it if
  profiling shows the system matters.

---

## 5. API and ergonomics

- [ ] Add `#[derive(Debug)]` to `InputBindings`, `InputBinding`, `ActionBinding`, `ValueBinding`, `DualValueBinding`,
  `ButtonEventBinding`, `InputHandler` and `ValueState`.
- [ ] Merge `InputValue` and `TriggerValue` into one type, or give `TriggerValue` the same accessors.
- [ ] `ValueBinding::with_event(fn(f32) -> bool)` fires every frame while the predicate holds. Offer the same condition
  enum as buttons (`WhenNonZero`, `WhenChanged`, `WhileNonZero`…) for consistency.
- [ ] Add an `InputBindings::action_state(&K) -> Option<ButtonState>` that distinguishes "unbound" from "released".
  Today a typo'd or missing key silently returns defaults. Add a `debug_assert`/log under `inlet_log`.
- [ ] Turn `ButtonEventBinding::None` into `Option<ButtonEventBinding>` (or keep it, but drop `is_none`, which shadows
  `Option` naming).
- [ ] `PlayerIndex` docs say removing it stops events. Consider an explicit opt-out marker instead, since the observer
  re-adds the index when `InputBindings` is re-added.
- [ ] Trigger and stick helpers on `AxisBinding`: `gamepad_left_trigger()`, `gamepad_right_trigger()` (resolves the
  simple-example TODO), and `gamepad_left_stick()`/`right_stick()` returning a `DualValueBinding`.
- [ ] Configurable aggregation for multiple axis bindings (`Average` (current) | `MaxAbs` | `SumClamped`). Averaging
  keyboard `1.0` with a stick at `0.3` gives `0.65`, which feels wrong when both devices are touched; `MaxAbs` is the
  common default elsewhere.
- [ ] Support logical `Key` (layout-aware) next to `KeyCode`; it is already stubbed in a comment ([manager.rs:408](src/manager.rs#L408)).
- [ ] Touch support (future).

---

## 6. Docs, examples, tooling

- [ ] **Doctests fail:** 2 of the 3 code blocks in the lib docs don't compile (no imports, undefined `InputTypes`).
  Add hidden `# use …` lines, or mark them `ignore` and point to the example file.
- [ ] 13 rustdoc warnings (unresolved links: `examples/events.rs`, `NoBreak`, `BufferAll`, `ButtonChord`, …). Use
  full paths such as `[`NoBreak`](ComboInterruptSettings::NoBreak)`.
- [ ] Stale references:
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
- [ ] Generate the README from the crate docs (`cargo-rdme`) so the two copies don't drift.
- [ ] Clippy: 7 lib warnings (collapsible `if`, `unwrap_or_else` closures, derivable `Default` on `InputHandler`,
  13-argument system). The big system will shrink once it is split into gather, resolve and feed stages, and device
  resources can go in a `SystemParam` struct.
- [ ] **Tests:** the only test doesn't run an `App`. Add integration tests (MinimalPlugins + InputPlugin) for each item
  marked [verified] above, plus a matrix of chord × clash strategy, combo × interrupt × progression, events and mocking.
  The review probes are a starting point.
- [ ] Test compile time: dev-dependencies enable all Bevy default features (render, audio, …), so `cargo test` took
  **over 10 minutes** from cold. Gate the examples' needs behind a feature (`[[example]] required-features =
  ["examples"]`) and keep dev-deps minimal for tests.
- [ ] Add CI (fmt, clippy `-D warnings`, test, doc with `-D rustdoc::broken_intra_doc_links`) and a wasm build check
  (catches the `Instant` issue).
- [ ] Remove the dead `// pub mod clash;` in [lib.rs:280](src/lib.rs#L280).

---

## Suggested order
1. Correctness quick wins: 1.4 (one line), 1.3, 1.1, 1.2 plus the dead-zone fix, 1.7 reset, the `DisableInputManager`
   `Default` bound.
2. Per-`K` handler (1.5) and edge-triggered combos/interrupts (0, 1.6). Add regression tests for each.
3. Time abstraction (3.3). It unblocks deterministic tests and wasm.
4. Action injection (3.1) and the `InputSource`/`VirtualInput` layer (3.2/3.4).
5. Contexts (section 2), then serialization and rebinding.
6. Performance pass (section 4) once tests exist to protect behaviour.
