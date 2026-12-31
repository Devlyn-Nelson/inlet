//! Inlet maps keyboard, mouse, gamepad, touch, and virtual inputs to named
//! actions in Bevy 0.20. Keep game systems reading actions such as `Jump` or
//! `Move` so a remap, a controller, or a replay can drive the same gameplay.
//!
//! See the [migration guides](https://github.com/Devlyn-Nelson/inlet/blob/main/MIGRATING.md)
//! for upgrades between releases.
//!
//! - [Start with a map](#quick-start)
//! - [Bindings and events](#bindings-and-events) and [chords and combos](#chords-and-combos)
//! - [Menus, vehicles, and input contexts](#menus-vehicles-and-input-contexts) and [text fields](#chat-and-console-text)
//! - [Local multiplayer and device prompts](#local-multiplayer-and-device-prompts)
//! - [Rebinding and saving controls](#rebinding-and-saving-controls)
//! - [Tests, AI, and replays](#tests-ai-and-replays) and [fixed ticks](#fixed-ticks-and-input-commands)
//! - [Cargo features](#cargo-features) and [examples](#examples)
//!
//! ## Quick start
//!
//! Install one [`InputManagementPlugin`] per action enum. Attach
//! [`InputBindings`] to each controlled entity. An entity can carry maps
//! for several action enums, such as gameplay, menus, and vehicles.
//!
//! ```rust
//! use bevy::{input::InputPlugin, prelude::*};
//! use inlet::{InputBindings, InputManagementPlugin, axis::AxisBinding};
//!
//! #[derive(Clone, Copy, PartialEq, Eq, Hash)]
//! enum Action {
//!     Jump,
//!     Move,
//! }
//!
//! let mut app = App::new();
//! app.add_plugins((MinimalPlugins, InputPlugin, InputManagementPlugin::<Action>::new()));
//!
//! let controls = InputBindings::new()
//!     .with_action_binding(
//!         Action::Jump,
//!         vec![KeyCode::Space.into(), GamepadButton::South.into()].into(),
//!     )
//!     .with_dual_value_binding(
//!         Action::Move,
//!         (AxisBinding::keyboard_da(), AxisBinding::keyboard_ws()).into(),
//!     );
//! let player = app.world_mut().spawn(controls).id();
//!
//! // Simulate Space in this example.
//! app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Space);
//! app.update();
//!
//! let input = app.world().get::<InputBindings<Action>>(player).unwrap();
//! assert!(input.just_pressed(&Action::Jump));
//! assert_eq!(input.get_dual_value(&Action::Move), Vec2::ZERO);
//! ```
//!
//! A game using Bevy's `DefaultPlugins` already has `InputPlugin`. Read
//! resolved actions in `Update`, or order a `PreUpdate` reader after
//! [`InletSystems::All`]. An action's playback, repeat, and combo timing
//! normally use Bevy's real-time clock.
//!
//! ## Bindings and events
//!
//! | Binding | Read it with | Example use |
//! | --- | --- | --- |
//! | [`ActionBinding`] | `just_pressed`, `pressed`, `just_released` | Jump once on press or aim while held |
//! | [`ValueBinding`] | `get_value` | Throttle, zoom, or horizontal look |
//! | [`DualValueBinding`] | `get_dual_value` | Movement, aiming, or a menu cursor |
//!
//! A nonzero axis also has button-style press and release edges. A dual
//! axis's scalar value is its vector length. Use [`InputBindings::action_state`]
//! when a controls menu needs to distinguish an unbound action (`None`)
//! from a bound action that is released.
//!
//! Use `KeyCode` for a physical key position, such as WASD movement across
//! keyboard layouts. Use Bevy's logical `Key` for a character-based shortcut.
//! [`axis::AxisBinding`] provides keyboard pairs, mouse motion and scroll,
//! gamepad sticks and triggers, and raw [`TouchAxis`] coordinates or motion.
//! Mouse and touch deltas are raw values. Inlet's touch axes follow the
//! active contact with the lowest ID. For a digital touch binding, use
//! `BevyInputKind::Button(BevyButtonKind::Touch)`.
//!
//! ### Combining and shaping axes
//!
//! Modifiers run in order on each input before aggregation. The action's
//! own modifiers run on the result. Use a dead zone to suppress drift,
//! inversion for camera preferences, and sensitivity for different input
//! scales. The [`AxisAggregation`](axis::AxisAggregation) policies apply
//! per axis.
//!
//! - `Average` averages the nonzero inputs and is the default.
//! - `MaxAbs` takes the strongest input, with ties resolved in binding order.
//!   This keeps a slightly tilted stick from slowing full-speed keyboard movement.
//! - `SumClamped` adds inputs and clamps the result to `-1.0..=1.0`.
//!
//! A radial dead zone uses the final vector's length. It keeps a movement
//! stick's neutral region round, and preserves vectors outside that region.
//!
//! ```rust
//! use inlet::axis::{AxisAggregation, AxisBinding, DualValueBinding};
//!
//! let movement = DualValueBinding::from((
//!     vec![AxisBinding::keyboard_da(), AxisBinding::gamepad_left_stick_x()],
//!     vec![AxisBinding::keyboard_ws(), AxisBinding::gamepad_left_stick_y()],
//! ))
//! .with_aggregation(AxisAggregation::MaxAbs)
//! .with_radial_dead_zone(0.15);
//! ```
//!
//! ### Holds, repeat, and messages
//!
//! Polling is convenient when applying movement every update. Use an
//! [`InletEvent`] message when systems need to react to a press, a release,
//! a charge threshold, or repeated menu navigation. Read messages with
//! `MessageReader<InletEvent<Action>>`. Each message contains the action,
//! player index, typed [`TriggerValue`], and timing information.
//!
//! - `WhenPressed` fires on the press edge. `WhilePressed` fires every
//!   update while held, including the first.
//! - `WhenReleased` includes the completed hold duration. Use it for an
//!   attack whose power depends on how long the player held the button.
//! - `when_pressed_for(duration)` fires once when a hold reaches the
//!   threshold and rearms on release. Use it for a charged jump.
//!   `WhilePressedFor` and `PressedRange` cover sustained or bounded holds.
//!   `CapturePressDuration` reports the ongoing hold after the first update.
//! - `RepeatAfter { delay, rate }` fires on press, waits for the delay, then
//!   emits at most once per update at the given rate. It suits inventory
//!   navigation. `with_auto_hold` on an action binding extends short
//!   presses to a minimum duration.
//! - [`AxisEvent`](axis::AxisEvent) can report a transition to nonzero or
//!   zero, any change, every nonzero update, or a custom predicate. Use
//!   `WhenChanged` for a slider that updates only when the throttle changes.
//!
//! This map turns a downward stick tilt into a repeating menu action. The
//! stick presses at a magnitude of 0.5 and releases at 0.3, so small
//! fluctuations near the press threshold leave the menu selection stable.
//!
//! ```rust
//! use std::time::Duration;
//! use bevy::prelude::{GamepadAxis, KeyCode, Local, MessageReader};
//! use inlet::{
//!     InletEvent, InputBindings,
//!     button::{BevyAxisButton, ButtonBinding, ButtonEventBinding, StickDirection},
//! };
//!
//! let down = BevyAxisButton::stick_as_dpad(GamepadAxis::LeftStickY, StickDirection::Negative);
//! let menu = InputBindings::new().with_action_binding(
//!     "next_item",
//!     (
//!         vec![KeyCode::ArrowDown.into(), ButtonBinding::Single(down.into())],
//!         ButtonEventBinding::RepeatAfter {
//!             delay: Duration::from_millis(350),
//!             rate: Duration::from_millis(100),
//!         },
//!     ).into(),
//! );
//!
//! // Add this reader to Update in the inventory screen.
//! fn advance_selection(mut events: MessageReader<InletEvent<&'static str>>, mut row: Local<usize>) {
//!     for event in events.read() {
//!         if event.kind == "next_item" {
//!             *row = (*row + 1) % 8;
//!         }
//!     }
//! }
//! ```
//!
//! Use [`SuppressInletEvents`] when a map should still resolve and expose
//! actions through polling, such as a local replay ghost with its own
//! movement system.
//!
//! ## Chords and combos
//!
//! A [`ButtonChord`](button::ButtonChord) stays active while all its buttons
//! are held. `ButtonChord::new` accepts any press order, such as Shift + E
//! for a special interaction. Use `ButtonChord::ordered` when the player
//! must hold a modifier before pressing the next button.
//!
//! For example, a shared targeting context can capture LB → LT for a
//! precision shot while leaving other gameplay bindings available.
//!
//! ```rust
//! use bevy::prelude::GamepadButton;
//! use inlet::{ActiveContexts, InputBindings, InputContext, button::ButtonChord};
//!
//! let targeting = InputContext("targeting");
//! let shot = ButtonChord::ordered(vec![
//!     GamepadButton::LeftTrigger.into(),  // LB
//!     GamepadButton::LeftTrigger2.into(), // LT
//! ]).with_priority(3);
//! let map = InputBindings::new().with_context(targeting)
//!     .with_action_binding("precision_shot", shot.into());
//! let mut contexts = ActiveContexts::default();
//! contexts.push(targeting, false);
//! ```
//!
//! Pressing LT first requires releasing and pressing LT again while holding
//! LB. Releasing LB also invalidates the held LT. Presses in the same update
//! count together unless another held chord uses LT. In that case, press LT
//! again while holding LB. Use `with_ordered(false)` to allow either order.
//!
//! Priority defaults to 1. A held chord consumes its inputs from lower
//! priorities across the player's active maps, even with clashes disabled.
//! A priority 3 chord beats a longer priority 2 chord. Equal priorities
//! follow the usual clash and context rules. Single buttons have priority 1.
//! The demo offers levels 1–5 and the API accepts any positive `u8`.
//!
//! A [`ButtonCombo`](button::ButtonCombo) matches an ordered sequence of
//! press edges, such as an arrow-key cheat code. A repeated step requires
//! a fresh press.
//!
//! Use [`ClashSettings`] to choose how overlapping bindings compete.
//!
//! | Strategy | Effect |
//! | --- | --- |
//! | `Unbuffered` (default) | Resolves immediately and favors the longer active chord at equal priority. |
//! | `BufferClashing(delay)` | Waits on shared inputs or chord members to give a chord time to form. |
//! | `BufferAll(delay)` | Buffers all inputs. |
//! | `Disabled` | Lets overlapping button bindings activate together. |
//!
//! The strategies look at all active maps of a player, so a shorter chord
//! also waits for a longer one of another action type. The mouse and its
//! wheel never wait, since they are not held. `None` as a buffer delay means
//! one update. A tap released before the buffer expires is discarded. Turn on chord regression to let a shorter
//! binding regain a still-held key after a longer chord releases. Use
//! [`DefaultClashSettings`] as a resource, or add a `ClashSettings`
//! component to override it on an entity.
//!
//! [`ComboSettings`] controls the time between steps (250 ms by default),
//! whether a new press outside the sequence interrupts it, and whether
//! adjacent steps must release. An unrelated hold leaves combo progress alone. Use [`DefaultComboSettings`] or an entity's
//! `ComboSettings` component to change the defaults.
//!
//! Use [`ActionCombo`] when a sequence should follow remapped actions,
//! regardless of which device generated them. For example, dash then jump
//! can launch a diagonal jump on both keyboard and controller. Register
//! each step and an output button on the same entity and action map.
//! An action combo can feed another action combo, with cycles rejected at
//! registration.
//!
//! ```rust
//! use std::time::Duration;
//! use bevy::prelude::{GamepadButton, KeyCode};
//! use inlet::{ActionCombo, ComboSettings, InputBindings, button::{ActionBinding, ButtonEventBinding}};
//!
//! let mut map = InputBindings::new()
//!     .with_action_binding("dash", vec![KeyCode::ShiftLeft.into(), GamepadButton::East.into()].into())
//!     .with_action_binding("jump", vec![KeyCode::Space.into(), GamepadButton::South.into()].into())
//!     .with_action_binding(
//!         "diagonal_jump",
//!         ActionBinding::new(vec![], ButtonEventBinding::WhenPressed),
//!     );
//!
//! map.register_action_combo(
//!     "diagonal_jump",
//!     ActionCombo::new(["dash", "jump"])
//!         .with_settings(ComboSettings::default().with_tolerance(Duration::from_millis(350))),
//! ).unwrap();
//! ```
//!
//! ## Menus, vehicles, and input contexts
//!
//! Name related maps with [`InputBindings::with_context`]. Activate the
//! name using [`ActiveContexts::push`]. Contexts work across action enums,
//! so a pause screen can cover movement, camera, and interaction maps.
//! The top layer has priority. Maps without a context sit below all named
//! layers and need no activation.
//!
//! - `push(context, true)` consumes inputs bound by that context for
//!   lower layers of the same [`PlayerIndex`]. Unbound inputs reach lower
//!   layers. For example, an inventory can take the D-pad while leaving
//!   camera look available.
//! - `push(context, false)` lets the named context and lower layers share
//!   inputs. Use it for an overlay that should observe a shortcut.
//! - [`push_exclusive(context)`](ActiveContexts::push_exclusive) suspends
//!   every lower map, including unnamed maps, for all players. The context
//!   can be empty. Use it for a console or another app-wide modal.
//! - `remove(context)` deactivates a named layer. `pop()` removes the top
//!   layer. To pause all maps in a named gameplay context, remove that
//!   context and push it again on resume.
//! - `set_context(None)` detaches a map from its layer and puts it back
//!   among the maps that need no activation.
//!
//! A deactivated map clears its state and combo progress. Held buttons
//! stay blocked through a layer switch until they are released. This keeps
//! the Escape press that closes a settings page from also closing the
//! pause menu. Analog values can carry across the switch. Use
//! [`axis::AxisBinding::wait_for_neutral_on_activation`] when a stick
//! should return to neutral first, such as when handing control back to a
//! vehicle.
//!
//! ```rust
//! use bevy::{input::InputPlugin, prelude::*};
//! use inlet::{ActiveContexts, InputBindings, InputContext, InputManagementPlugin};
//!
//! #[derive(Clone, Copy, PartialEq, Eq, Hash)]
//! enum Game { Pause }
//! #[derive(Clone, Copy, PartialEq, Eq, Hash)]
//! enum Menu { Close }
//!
//! const GAMEPLAY: InputContext = InputContext("gameplay");
//! const INVENTORY: InputContext = InputContext("inventory");
//!
//! let mut app = App::new();
//! app.add_plugins((
//!     MinimalPlugins, InputPlugin,
//!     InputManagementPlugin::<Game>::new(), InputManagementPlugin::<Menu>::new(),
//! ));
//! let player = app.world_mut().spawn((
//!     InputBindings::new().with_context(GAMEPLAY)
//!         .with_action_binding(Game::Pause, KeyCode::Escape.into()),
//!     InputBindings::new().with_context(INVENTORY)
//!         .with_action_binding(Menu::Close, KeyCode::Escape.into()),
//! )).id();
//! {
//!     let mut contexts = app.world_mut().resource_mut::<ActiveContexts>();
//!     contexts.push(GAMEPLAY, false);
//!     contexts.push(INVENTORY, true);
//! }
//! app.update();
//! app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
//! app.update();
//! assert!(app.world().get::<InputBindings<Menu>>(player).unwrap().just_pressed(&Menu::Close));
//!
//! app.world_mut().resource_mut::<ActiveContexts>().remove(INVENTORY);
//! app.update();
//! assert!(!app.world().get::<InputBindings<Game>>(player).unwrap().pressed(&Game::Pause));
//! ```
//!
//! For a single entity and action map, insert
//! [`DisableInputManager<K>`](manager::DisableInputManager) to disable it and
//! remove that component to resume. Use `InletSystems::<Action>::map()`
//! with `run_if` to gate one action enum across entities. Both paths
//! clear state and require held buttons to release on resume.
//!
//! ### Swap ways to play, and share buttons
//!
//! Use `push_with` for contexts that replace each other or lie over another
//! during play. The priority says what lower layers still get:
//!
//! | `ContextPriority` | Lower layers |
//! | --- | --- |
//! | `Shared` (default) | See the same inputs. Overlapping bindings of both layers act. |
//! | `OverwriteExact` | Lose a button while a binding of this layer uses it. |
//! | `OverwriteSimilar` | Also disables lower chords contained in a longer chord of this layer while it is active. |
//! | `Consume` | Lose every input that this layer binds. Use it for menus. |
//!
//! With LB + X + Up on an `OverwriteSimilar` layer, LB + X below never acts on
//! the way to it. Single buttons below still do. `carry_held` lets a button that
//! is held already count when the context starts, so a player who holds Space
//! while falling into water swims up without pressing it again. Leave it off
//! when a menu closes.
//!
//! With equal priorities and the default clash strategy, a chord wins over
//! shorter bindings on its buttons in every map of the
//! player, also between action types and layers. LB + X for a flashlight
//! doesn't also fire the weapon that is on X, and what is still held of the
//! chord does nothing until it is released. A `Consume` layer, like
//! `push(context, true)`, takes its inputs from lower chords as well.
//!
//! ```rust
//! use inlet::{ActiveContexts, ContextOptions, ContextPriority, InputContext};
//!
//! const WALKING: InputContext = InputContext("walking");
//! const SWIMMING: InputContext = InputContext("swimming");
//!
//! fn enter_water(contexts: &mut ActiveContexts) {
//!     contexts.push_with(SWIMMING, ContextOptions {
//!         priority: ContextPriority::OverwriteExact,
//!         carry_held: true,
//!     });
//! }
//! ```
//!
//! ### Chat and console text
//!
//! When the player opens chat, push an exclusive context in `Update` or
//! after `InletSystems::All` in `PreUpdate`. This prevents movement and
//! gameplay shortcuts while the field is open. Use [`ContextText::read`]
//! in the widget to receive filtered Bevy keyboard messages. The first
//! messages arrive on the next input update. An opening key such as T,
//! along with any other key already held, stays filtered until release.
//! The player can type with other keys immediately, and ordinary repeats
//! still work after a fresh press. Give the modal its own submit or cancel
//! binding, then remove its context when the player closes it.
//!
//! Text editing, cursor movement, clipboard, and IME belong to the widget.
//! Bevy's raw keyboard messages remain available to other readers. Use
//! `ContextText` for the text field so the raw opener or its repeats do
//! not get inserted into the field.
//!
//! ```rust
//! use bevy::prelude::*;
//! use inlet::{ActiveContexts, ContextText, InputBindings, InputContext, InputManagementPlugin};
//!
//! const CHAT: InputContext = InputContext("chat");
//! #[derive(Clone, Copy, PartialEq, Eq, Hash)]
//! enum Game { OpenChat }
//! #[derive(Clone, Copy, PartialEq, Eq, Hash)]
//! enum Chat { Submit }
//!
//! let mut app = App::new();
//! app.add_plugins((
//!     MinimalPlugins,
//!     bevy::input::InputPlugin,
//!     InputManagementPlugin::<Game>::new(),
//!     InputManagementPlugin::<Chat>::new(),
//! ));
//! app.init_resource::<Draft>().add_systems(Update, (chat_controls, read_chat).chain());
//! app.world_mut().spawn((
//!     InputBindings::new().with_action_binding(Game::OpenChat, KeyCode::KeyT.into()),
//!     InputBindings::new().with_context(CHAT).with_action_binding(Chat::Submit, KeyCode::Enter.into()),
//! ));
//!
//! #[derive(Resource, Default)]
//! struct Draft(String);
//!
//! fn chat_controls(
//!     game: Single<&InputBindings<Game>>,
//!     chat: Single<&InputBindings<Chat>>,
//!     mut contexts: ResMut<ActiveContexts>,
//! ) {
//!     if game.just_pressed(&Game::OpenChat) {
//!         contexts.push_exclusive(CHAT);
//!     } else if chat.just_pressed(&Chat::Submit) {
//!         contexts.remove(CHAT);
//!     }
//! }
//!
//! fn read_chat(mut text: ContextText, mut draft: ResMut<Draft>) {
//!     for event in text.read(CHAT) {
//!         if event.state.is_pressed() && let Some(chars) = &event.text {
//!             draft.0.push_str(chars);
//!         }
//!     }
//! }
//! ```
//!
//! ### Route a stick or mouse while a button is held
//!
//! Use `AxisBinding::while_held` for one axis or
//! `DualValueBinding::while_held` for a pair in the same map. For example,
//! holding LB can give a scout drone the player's left stick. The longest
//! matching guard wins, so LB + RB can select a third mode. The axis moves
//! to the guarded binding on press and returns on release, even if it's
//! already deflected. Use `wait_until_centered` on the guarded binding to
//! require neutral before the previous binding resumes.
//!
//! A pair of buttons can be guarded too, which makes chords of its ends:
//! `AxisBinding::buttons_optional(Some(x), None).while_held(lb)` is +1 for
//! LB + X. Like any chord it hides what X does alone, in every map of the
//! player. For an order that includes X, give `while_held` the whole chord,
//! `ButtonChord::ordered` of LB and X.
//!
//! Use `ActionBinding::mode_switch` when the HUD or camera should respond
//! to the guard itself, even at a standstill. The mode switch reports
//! ordinary action edges and can emit events. It participates independently
//! of button clashes. A regular binding on the guard button follows the
//! map's clash settings. For routing between action enums, register a
//! consuming layer with [`ActiveContexts::push_while_held`].
//!
//! ```rust
//! use bevy::prelude::GamepadButton;
//! use inlet::{
//!     InputBindings,
//!     axis::AxisBinding,
//!     button::{ActionBinding, ButtonChord, ButtonEventBinding},
//! };
//!
//! let lb = ButtonChord::new(vec![GamepadButton::LeftTrigger.into()]);
//! let controls = InputBindings::new()
//!     .with_dual_value_binding("move", AxisBinding::gamepad_left_stick())
//!     .with_dual_value_binding("fly", AxisBinding::gamepad_left_stick().while_held(lb.clone()))
//!     .with_action_binding("scout_camera", ActionBinding::mode_switch(lb, ButtonEventBinding::WhenPressed));
//! ```
//!
//! Bevy calls LB `LeftTrigger` and LT `LeftTrigger2`. The
//! `gamepad_left_trigger()` helper reads the analog trigger axis.
//!
//! ## Local multiplayer and device prompts
//!
//! [`InputSource`] selects which physical and virtual devices an entity
//! can read. The default accepts keyboard and mouse, touch, all connected
//! gamepads, and virtual input. For couch co-op, set
//! [`GamepadSelection::None`] on the keyboard player's map and
//! `GamepadSelection::One(gamepad_entity)` on a controller player's map.
//! Disable keyboard and mouse and touch on the controller map to keep the
//! two players separate.
//!
//! ```rust
//! use bevy::prelude::Entity;
//! use inlet::{GamepadSelection, InputSource, PlayerIndex};
//!
//! fn co_op_sources(pad: Entity) -> [(PlayerIndex, InputSource); 2] {
//!     [
//!         (PlayerIndex(0), InputSource { gamepads: GamepadSelection::None, touch: false, ..InputSource::default() }),
//!         (PlayerIndex(1), InputSource {
//!             keyboard_mouse: false,
//!             touch: false,
//!             gamepads: GamepadSelection::One(pad),
//!             virtual_input: false,
//!         }),
//!     ]
//! }
//! ```
//!
//! Give related entities the same [`PlayerIndex`] so their contexts and
//! prompts agree. Inlet assigns an available index when a map is added to
//! an entity without one. Use explicit indexes for persistent player slots.
//! [`AutoAssignGamepad`] fills empty controller slots in player-index
//! order. Listen for [`InletDeviceLost`] to show a reconnect prompt when an
//! assigned controller disconnects.
//!
//! [`LastInputDevice`] lets split-screen players see their own controls.
//! Call `for_player(index)` for a player's device, or `get()` for shared
//! prompts such as a title screen. The player's sources determine which
//! physical devices can update the player entry. Shared devices can update
//! each player who accepts them. The gamepad variant includes the Bevy
//! entity, which a game can use to select a controller glyph set. Device
//! tracking filters stick drift and small pointer motion. Virtual input,
//! action injection, and playback leave prompts alone.
//!
//! Use current bindings for display so a remap immediately changes the
//! prompt. [`InputBindings::input_kinds_for_device`] provides inputs for the
//! selected family in binding order. `Display` on [`BevyInputKind`]
//! provides text labels if the game has no glyph for an input.
//!
//! ```rust
//! use inlet::{InputBindings, InputDeviceKind, LastInputDevice, PlayerIndex};
//!
//! fn jump_prompt(
//!     last: &LastInputDevice,
//!     player: PlayerIndex,
//!     bindings: &InputBindings<&'static str>,
//! ) -> Option<String> {
//!     let family = last.for_player(player)
//!         .map(|device| device.kind())
//!         .unwrap_or(InputDeviceKind::KeyboardMouse);
//!     bindings.input_kinds_for_device(&"jump", family)
//!         .next()
//!         .map(|input| input.to_string())
//! }
//! ```
//!
//! ### Linux Xbox controller fallback
//!
//! Enable `xbox_fallback` and install `XboxPadPlugin` alongside Bevy's
//! gamepad backend if your game supports Xbox pads that Linux's gilrs
//! backend sees without a controller mapping. The plugin corrects X and Y
//! and converts fallback trigger axes into Bevy's standard analog trigger
//! buttons. An analog throttle or camera binding can read
//! `BevyAxisKind::GamepadButton(GamepadButton::RightTrigger2)` as its axis.
//! Already-mapped controllers continue to use their own mapping.
//!
//! ```rust
//! # #[cfg(feature = "xbox_fallback")]
//! # {
//! use bevy::{input::InputPlugin, prelude::*};
//! use inlet::XboxPadPlugin;
//!
//! let mut app = App::new();
//! app.add_plugins((MinimalPlugins, InputPlugin, XboxPadPlugin));
//! // A graphical game can add XboxPadPlugin alongside DefaultPlugins instead.
//! # }
//! ```
//!
//! ## Rebinding and saving controls
//!
//! A controls screen can ask for a controller button for Jump, a mouse
//! or stick axis for Look, or either form for a general-purpose remap.
//! Start the request with [`InputCapture::begin_for_with`] and
//! [`CaptureOptions`]. The target entity's `InputSource` determines which
//! devices and virtual inputs are available. Use `begin_with` for a request
//! across physical devices. Device and form filters leave the request
//! waiting when another input arrives. A button request also ignores mouse
//! and touch motion, so a nudged mouse doesn't end a prompt for a key. The
//! scroll wheel still counts as a button, with its direction.
//!
//! Poll [`InputCapture::take_result`] in later updates. A captured button
//! is ready to bind, including a stick's direction or another axis's
//! threshold. The result identifies the physical gamepad when there is one.
//! Cancel buttons such as Escape produce a distinct result even when a
//! different device family is selected, as long as the target's sources
//! allow Escape. Call `cancel` to dismiss the request from your UI.
//!
//! The first sample establishes which buttons are held and where axes
//! rest. For example, an unmapped trigger that idles at -1 must move away
//! from that value. When Bevy exposes a trigger as both a button and an
//! analog value, capture waits for its digital press and returns the
//! requested form. An unrestricted request prefers the button.
//!
//! ```rust
//! use bevy::prelude::{Entity, KeyCode};
//! use inlet::{CaptureForm, CaptureOptions, CaptureResult, CapturedBinding,
//!     InputBindings, InputCapture, InputDeviceKind, button::ButtonBinding};
//!
//! fn start_jump_capture(capture: &mut InputCapture, player: Entity) {
//!     capture.begin_for_with(player, CaptureOptions {
//!         device: Some(InputDeviceKind::Gamepad),
//!         form: CaptureForm::Button,
//!         cancel: vec![KeyCode::Escape.into()],
//!         ..CaptureOptions::default()
//!     });
//! }
//!
//! fn apply_jump_capture(capture: &mut InputCapture, bindings: &mut InputBindings<&'static str>) {
//!     if let Some(CaptureResult::Captured { binding: CapturedBinding::Button(button), .. }) =
//!         capture.take_result()
//!     {
//!         bindings.register_action_binding("jump", ButtonBinding::Single(button).into());
//!     }
//! }
//! ```
//!
//! Set `chords` to let the player bind buttons that are held together. The
//! request then ends when one of them is released, and returns
//! `CapturedBinding::Chord` for more than one button. A turn of the wheel
//! ends it at once, for bindings such as Ctrl + wheel. Captured chords start
//! unordered at priority 1. Configure the result before registering it.
//!
//! ```rust
//! use inlet::{CaptureOptions, CaptureResult, CapturedBinding, InputBindings, InputCapture};
//!
//! fn start(capture: &mut InputCapture) {
//!     capture.begin_with(CaptureOptions { chords: true, ..Default::default() });
//! }
//!
//! fn finish(capture: &mut InputCapture, map: &mut InputBindings<&'static str>) {
//!     if let Some(CaptureResult::Captured {
//!         binding: CapturedBinding::Chord(chord), ..
//!     }) = capture.take_result() {
//!         map.register_action_binding("focus", chord.with_priority(2).into());
//!     }
//! }
//! ```
//!
//! For a simple prompt that accepts anything, `begin` and `begin_for`
//! start unfiltered requests, and `take` returns the physical input kind.
//!
//! Use `register_action_binding` to replace a button action in one step,
//! or `get_binding_mut` to edit a single alternative and keep its other
//! inputs and event condition. `replace_bindings` swaps a whole layout.
//! Registration and replacement preserve equal bindings and their current
//! state. Changed bindings in a running map wait for held physical inputs
//! to release. For example, rebuilding a settings layout while A is held
//! won't toggle the setting again. `remove_binding` unbinds one action
//! and `clear` removes all bindings. Use `conflicts()` to list physical
//! inputs shared by multiple actions and let the player choose what to keep.
//!
//! With `serde`, save action keys and their [`InputBinding`] values, for
//! example as a list of key/binding pairs in your settings file. Restore
//! the list with `replace_bindings`. Keep named contexts, derived
//! `ActionCombo` definitions, and device assignments in application setup.
//! Custom function-pointer predicates and modifiers require application
//! code. Prefer built-in thresholds, conditions, and modifiers for saved
//! user bindings.
//!
//! This JSON example uses `serde_json` to round-trip a layout.
//!
//! ```rust
//! # #[cfg(feature = "serde")]
//! # {
//! use bevy::prelude::KeyCode;
//! use inlet::{InputBinding, InputBindings};
//!
//! let map = InputBindings::new().with_action_binding(String::from("jump"), KeyCode::KeyJ.into());
//! let json = serde_json::to_string(&map.iter().collect::<Vec<_>>()).unwrap();
//! let saved: Vec<(String, InputBinding)> = serde_json::from_str(&json).unwrap();
//! let mut restored = InputBindings::new();
//! restored.replace_bindings(saved);
//! assert_eq!(restored.get_binding(&String::from("jump")).unwrap().input_kinds(), [KeyCode::KeyJ.into()]);
//! # }
//! ```
//!
//! ## Tests, AI, and replays
//!
//! Use [`VirtualInput`] to simulate a device through the whole binding
//! pipeline. This is useful for testing a menu chord or a remapped control.
//! Set [`InputSource::VIRTUAL_ONLY`] on that entity to isolate its input.
//! For an AI player or scripted tutorial, inject the action directly with
//! `press`, `release`, `tap`, `hold`, `hold_frames`, `set_value`, or
//! `set_dual_value`. Other systems can send [`InjectAction`] to an
//! entity. Resolved action combos and events see these inputs.
//!
//! [`MockMode::Merge`] combines button injections with device buttons
//! and lets injected axis values override device values.
//! [`MockMode::Exclusive`] processes only injections. Call
//! `snapshot()` to observe every mapped action's value, state, and
//! optional held duration, such as for test assertions or a debugging HUD.
//!
//! ```rust
//! use bevy::prelude::*;
//! use inlet::{InputBindings, InputManagementPlugin, MockMode};
//!
//! let mut app = App::new();
//! app.add_plugins((MinimalPlugins, InputManagementPlugin::<&'static str>::new()));
//! let player = app.world_mut().spawn(
//!     InputBindings::new()
//!         .with_mock_mode(MockMode::Exclusive)
//!         .with_action_binding("jump", KeyCode::Space.into()),
//! ).id();
//! let mut map = app.world_mut().get_mut::<InputBindings<&'static str>>(player).unwrap();
//! assert!(map.tap(&"jump"));
//! app.update();
//! assert!(app.world().get::<InputBindings<&'static str>>(player).unwrap().just_pressed(&"jump"));
//! ```
//!
//! Headless apps can use these paths without Bevy's `InputPlugin`.
//! The optional `testing` feature includes `testing::test_app`,
//! key helpers, virtual axis helpers, and frame stepping. Use Bevy's
//! `TimeUpdateStrategy::ManualDuration` to test a charge or repeat delay
//! deterministically.
//!
//! ### Record a ghost or replay a bug
//!
//! Add [`InputRecorder<K>`](InputRecorder) alongside the player's map.
//! It starts recording on insertion. Use `pause` and `resume` to select
//! which updates to record, and take the resulting [`InputScript`] from
//! `recorder.script`. Add [`InputPlayback`] with that script to a map with
//! the same action keys and value types. Built-in replay uses the recorded
//! input durations for holds and combos and advances one recorded frame
//! per input update. Playback can run once, repeat a number of times, or
//! loop. When playback finishes or stops, its inputs are released on the
//! next input update.
//!
//! ```rust
//! use bevy::prelude::*;
//! use inlet::{InputBindings, InputManagementPlugin, InputPlayback, InputRecorder, PlaybackRepeat};
//!
//! let mut app = App::new();
//! app.add_plugins((MinimalPlugins, InputManagementPlugin::<&'static str>::new()));
//! let bindings = || InputBindings::new().with_action_binding("jump", KeyCode::Space.into());
//! let mut live = bindings();
//! live.tap(&"jump");
//! let player = app.world_mut().spawn((live, InputRecorder::<&'static str>::default())).id();
//! app.update();
//!
//! let mut recorder = app.world_mut().get_mut::<InputRecorder<&'static str>>(player).unwrap();
//! recorder.pause();
//! let script = std::mem::take(&mut recorder.script);
//! let ghost = app.world_mut().spawn((bindings(), InputPlayback::new(script, PlaybackRepeat::Once))).id();
//! app.update();
//! assert!(app.world().get::<InputBindings<&'static str>>(ghost).unwrap().just_pressed(&"jump"));
//! app.update();
//! assert!(app.world().get::<InputBindings<&'static str>>(ghost).unwrap().just_released(&"jump"));
//! ```
//!
//! For a racing ghost, start it from the same position and advance game
//! simulation with the original timing. The script stores input values
//! and input durations. The game manages its world state and RNG. With
//! `serde`, scripts and frames can be saved or constructed outside the game.
//!
//! ### Fixed ticks and input commands
//!
//! If jumping runs in `FixedUpdate`, attach [`FixedInput<K>`](FixedInput)
//! to the entity alongside its map. It queues transitions until a tick
//! can read them, with at most one queued edge per action per tick. This
//! preserves a tap across an update with no physics tick and avoids
//! repeating the same edge across multiple ticks. Read it in
//! `FixedUpdate`, or in `FixedPreUpdate` after [`FixedInletSystems`].
//!
//! ```rust
//! use bevy::prelude::*;
//! use inlet::{FixedInput, InputBindings, InputManagementPlugin};
//!
//! fn fixed_jump(mut players: Query<(&FixedInput<&'static str>, &mut Transform)>) {
//!     for (input, mut transform) in &mut players {
//!         if input.just_pressed(&"jump") {
//!             transform.translation.y += 1.0;
//!         }
//!     }
//! }
//!
//! let mut app = App::new();
//! app.add_plugins((MinimalPlugins, InputManagementPlugin::<&'static str>::new()));
//! app.add_systems(FixedUpdate, fixed_jump);
//! app.world_mut().spawn((
//!     InputBindings::new().with_action_binding("jump", KeyCode::Space.into()),
//!     FixedInput::<&'static str>::default(),
//!     Transform::default(),
//! ));
//! ```
//!
//! Use `fixed.commands(player_index, tick)` to create [`InputCommands`]
//! for prediction, networking, or a headless simulation. With `serde`,
//! commands can be serialized. `commands.apply(&mut map)` replaces
//! prior injected values and puts the destination map in exclusive mode.
//! Apply it before the input update that should process that tick's values.
//! The application selects the destination and owns tick ordering.
//!
//! ## Cargo features
//!
//! | Feature | Use |
//! | --- | --- |
//! | `serde` | Serialize built-in bindings, action snapshots, scripts, and tick commands. |
//! | `testing` | Enable the deterministic test helpers. |
//! | `inlet_log` | Enable input diagnostics, including messages about unbound action lookups. |
//! | `xbox_fallback` | Enable `XboxPadPlugin` for unmapped Xbox pads on Linux. |
//! | `examples` | Enable Bevy's rendering and UI features for the graphical examples. |
//!
//! ## Examples
//!
//! From a repository checkout, run `cargo demo simple` for the movement and zoom
//! demo. It supports WASD or gamepad movement, Space or the south button to jump,
//! and scroll or triggers to zoom.
//!
//! Run `cargo demo visualizer` to compare chords
//! and combos with A, S, D, and F. F1 through F4 change the clash strategy,
//! chord regression, combo interruption, and combo progression settings.
//! Press 1–5 to set the priority of A + S and F5 to toggle ordered A → S.
//! Hold A, S, and D to compare it with the longer chord.
//!
//! Run `cargo demo zombies` for a third-person arena.
//! The camera sits just above the player and behind their left shoulder.
//! Move with WASD or the left stick. Aim left, right, up, or down with the
//! mouse or right stick.
//! Tap Space or the south button for a jump, hold it for one second for a high
//! jump, and tap it again in the air for a double jump. Press Jump within
//! 350 ms of a successful dash for a diagonal jump.
//!
//! Left Shift toggles sprint and dashes when ready. On a controller, click
//! the left stick to toggle sprint or press East to dash. Shoot with left
//! click, Right Shift, or the right trigger. Hold right click or the left
//! trigger to zoom. Enter or Start restarts the arena.
//!
//! Zombies have 3 health. A body shot deals 1 damage, and a critical hit to
//! the top of the zombie deals 3. You start with 9 rounds, and every shot
//! spends one round. Press F or West to smack the closest zombie in front of
//! you for 1 damage. The smack uses no ammo and takes 1.5 seconds to recharge,
//! so it can finish off a nearby zombie when you're low on rounds.
//! Each zombie deals 10 damage as soon as it touches you and can hit again
//! after one second. Briefly breaking contact leaves its cooldown running.
//! Zombies can crowd together, with up to 80% horizontal footprint overlap.
//!
//! Every kill drops a box. Orange ammo boxes make up 95% of drops and give
//! 1 round, with a 15% chance of giving 3. Green health boxes make up 5% of
//! drops and restore 5% of maximum health, with a 5% chance of restoring 10%.
//! Aim at a box within 3 units and press E or North to collect it, even if a
//! zombie is in the way. Leave health boxes for later when you're already at
//! full health. Ammo pickups show an orange `+1` or `+3`. Pickup and damage
//! numbers rise, then fall and disappear below the floor.
//!
//! The horde starts at one. Each kill brings in a replacement beyond the fog.
//! When you reach the wave's kill goal, the horde grows by one and the kill
//! counter resets. The goal starts at one and increases as the horde reaches
//! 4, 8, 16, and so on. Press Escape or Select to pause and view the horde
//! cheats, which adjust the current kill goal. Enter either code with the
//! arrow keys or D-pad, with at most 900 ms between presses.
//!
//! - More zombies — ↑ ↑ → ↓ ← ↓ → ↑
//! - Fewer zombies — ↓ ↓ ← ↑ → ↑ ← ↓
//!
//! Hold Q or LB to launch and fly the scout. WASD and the left stick steer the
//! scout while the camera follows it. Releasing the last held scout button
//! detonates it, killing zombies within 4.5 units and crediting the kills toward
//! the wave. The scout stays within 22 units of the player.
//!
//! From the pause screen, press Tab or West to open Controls. Navigate with
//! the arrow keys, D-pad, or left stick. Hold a direction to repeat. Press
//! Enter or South to capture a new primary button for the selected action.
//! Backspace or North restores the default. Alternate bindings stay available.
//!
//! Press F9 to start and save a movement recording and F10 to play the ghost
//! from the recorded starting position. A take lasts up to 30 seconds.
//! Pausing saves the current take, clears any playing ghost, and dismisses
//! the scout. The ghost replays movement and jumping and leaves live combat
//! to the player.

mod action_combo;
pub use action_combo::{ActionCombo, ActionComboError};
pub mod axis;
pub mod button;
mod context;
pub use context::{
    ActiveContexts, ContextOptions, ContextPriority, InletSet, InletSystems, InputContext,
};
#[cfg(feature = "xbox_fallback")]
mod xbox;
#[cfg(feature = "xbox_fallback")]
pub use xbox::XboxPadPlugin;
mod devices;
pub use devices::{
    AutoAssignGamepad, GamepadSelection, InletDeviceLost, InputSource, TouchAxis, VirtualInput,
};
mod last_device;
pub use last_device::{InputDevice, InputDeviceKind, LastInputDevice};
mod fixed;
pub use fixed::{FixedInletSystems, FixedInput, InputCommands};
mod text;
pub use text::ContextText;
mod injection;
mod rebinding;
pub use rebinding::{CaptureForm, CaptureOptions, CaptureResult, CapturedBinding, InputCapture};
pub mod manager;
#[cfg(feature = "testing")]
pub mod testing;
pub use injection::{ActionSnapshot, InjectAction, Injection, MockMode};
mod replay;
pub use replay::{InputFrame, InputPlayback, InputRecorder, InputScript, PlaybackRepeat};
mod plugins;
mod settings;
mod systems;

use std::{
    hash::Hash,
    ops::{Deref, DerefMut},
    time::Duration,
};

use button::ActionBinding;
use indexmap::IndexMap;
use manager::InputHandler;
pub use plugins::InputManagementPlugin;
pub use settings::*;

use bevy::{
    input::{
        gamepad::{GamepadAxis, GamepadButton},
        keyboard::{Key, KeyCode},
        mouse::MouseButton,
    },
    math::Vec2,
    platform::collections::HashSet,
    prelude::{Component, Message, Reflect},
};

use crate::{
    axis::{DualValueBinding, MouseAxis, ValueBinding},
    button::ButtonState,
};

/// A value from any input.
#[derive(Debug, Clone, Copy)]
pub enum InputValue {
    /// Input was a button.
    Pressed(bool),
    /// The action produced a scalar value.
    Value(f32),
}

impl From<f32> for InputValue {
    fn from(value: f32) -> Self {
        Self::Value(value)
    }
}
impl From<bool> for InputValue {
    fn from(value: bool) -> Self {
        Self::Pressed(value)
    }
}
impl Default for InputValue {
    fn default() -> Self {
        Self::Pressed(false)
    }
}

impl InputValue {
    /// Returns `true` if the value is a `Self::Pressed(_)`
    /// or `false` if `Self::Value(_)`.
    pub fn is_button(&self) -> bool {
        matches!(self, Self::Pressed(_))
    }
    /// Returns true if `self` is:
    /// - `Self::Button(true)`.
    /// - `Self::Value(val)` where `val != 0`.
    pub fn is_pressed(&self) -> bool {
        match self {
            InputValue::Pressed(p) => *p,
            InputValue::Value(val) => value_to_press(*val),
        }
    }
    /// Returns:
    /// - `1.0` if `Self::Button(true)`, `0.0` if `Self::Button(false)`.
    /// - `val` when `Self::Value(val)`.
    pub fn get_value(&self) -> f32 {
        match self {
            InputValue::Pressed(p) => pressed_to_value(*p),
            InputValue::Value(val) => *val,
        }
    }
}

/// A enum of all supported `bevy_input` types that can be used as axis-like bindings.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(PartialEq, Eq, Hash, Clone, Copy, Debug, Reflect)]
pub enum BevyAxisKind {
    MouseAxis(MouseAxis),
    TouchAxis(TouchAxis),
    GamepadAxis(GamepadAxis),
    GamepadButton(GamepadButton),
}

impl From<TouchAxis> for BevyAxisKind {
    fn from(value: TouchAxis) -> Self {
        Self::TouchAxis(value)
    }
}

impl From<MouseAxis> for BevyAxisKind {
    fn from(value: MouseAxis) -> Self {
        Self::MouseAxis(value)
    }
}

impl From<GamepadAxis> for BevyAxisKind {
    fn from(value: GamepadAxis) -> Self {
        Self::GamepadAxis(value)
    }
}

impl From<GamepadButton> for BevyAxisKind {
    fn from(value: GamepadButton) -> Self {
        Self::GamepadButton(value)
    }
}

/// A enum of all supported `bevy_input` types that can be used as button-like bindings.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(PartialEq, Eq, Hash, Clone, Debug, Reflect)]
pub enum BevyButtonKind {
    GamepadButton(GamepadButton),
    KeyCode(KeyCode),
    Key(Key),
    MouseButton(MouseButton),
    /// At least one touch is held.
    Touch,
}

impl From<GamepadButton> for BevyButtonKind {
    fn from(value: GamepadButton) -> Self {
        Self::GamepadButton(value)
    }
}

impl From<Key> for BevyButtonKind {
    fn from(value: Key) -> Self {
        Self::Key(value)
    }
}

impl From<KeyCode> for BevyButtonKind {
    fn from(value: KeyCode) -> Self {
        Self::KeyCode(value)
    }
}

impl From<MouseButton> for BevyButtonKind {
    fn from(value: MouseButton) -> Self {
        Self::MouseButton(value)
    }
}

/// A enum of all supported `bevy_input` types that can be used as bindings.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(PartialEq, Eq, Hash, Clone, Debug, Reflect)]
pub enum BevyInputKind {
    /// An button-kind from `bevy_input`.
    Button(BevyButtonKind),
    /// An axis-kind from `bevy_input`.
    Axis(BevyAxisKind),
}

impl From<BevyButtonKind> for BevyInputKind {
    fn from(value: BevyButtonKind) -> Self {
        Self::Button(value)
    }
}

impl From<BevyAxisKind> for BevyInputKind {
    fn from(value: BevyAxisKind) -> Self {
        Self::Axis(value)
    }
}

impl From<TouchAxis> for BevyInputKind {
    fn from(value: TouchAxis) -> Self {
        Self::Axis(value.into())
    }
}

impl From<MouseAxis> for BevyInputKind {
    fn from(value: MouseAxis) -> Self {
        let new: BevyAxisKind = value.into();
        new.into()
    }
}

impl From<GamepadAxis> for BevyInputKind {
    fn from(value: GamepadAxis) -> Self {
        let new: BevyAxisKind = value.into();
        new.into()
    }
}

impl From<GamepadButton> for BevyInputKind {
    fn from(value: GamepadButton) -> Self {
        let new: BevyButtonKind = value.into();
        new.into()
    }
}

impl From<Key> for BevyInputKind {
    fn from(value: Key) -> Self {
        Self::Button(value.into())
    }
}

impl From<KeyCode> for BevyInputKind {
    fn from(value: KeyCode) -> Self {
        let new: BevyButtonKind = value.into();
        new.into()
    }
}

impl From<MouseButton> for BevyInputKind {
    fn from(value: MouseButton) -> Self {
        let new: BevyButtonKind = value.into();
        new.into()
    }
}

/// Generic binding for an input.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug, Reflect)]
pub enum InputBinding {
    Action(ActionBinding),
    Value(ValueBinding),
    DualValue(DualValueBinding),
}

impl InputBinding {
    fn same_binding(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Action(a), Self::Action(b)) => a.same_binding(b),
            (Self::Value(a), Self::Value(b)) => a.same_binding(b),
            (Self::DualValue(a), Self::DualValue(b)) => a.same_binding(b),
            _ => false,
        }
    }

    fn reset(&mut self) {
        match self {
            Self::Action(binding) => binding.reset(),
            Self::Value(binding) => binding.state = Default::default(),
            Self::DualValue(binding) => {
                binding.state = Default::default();
                binding.x_state = Default::default();
                binding.y_state = Default::default();
            }
        }
    }

    /// Sets the binding to have a pressed value by default.
    pub fn mock_press(&mut self, pressed: bool) {
        match self {
            InputBinding::Action(action_binding) => action_binding.mock(pressed),
            InputBinding::Value(value_binding) => value_binding.mock(pressed_to_value(pressed)),
            InputBinding::DualValue(dual_value_binding) => {
                dual_value_binding.mock_x(pressed_to_value(pressed));
                dual_value_binding.mock_y(0.0);
            }
        }
    }
    /// Sets the binding to use `value` as the default value in axis polling.
    pub fn mock_value(&mut self, value: f32) {
        match self {
            InputBinding::Action(action_binding) => {
                action_binding.mock(value_to_press(value));
            }
            InputBinding::Value(value_binding) => value_binding.mock(value),
            InputBinding::DualValue(dual_value_binding) => {
                dual_value_binding.mock_x(value);
                dual_value_binding.mock_y(value);
            }
        }
    }
    /// Sets the binding to use `value` as the default value in axis polling on the X axis.
    ///
    /// # Warning
    ///
    /// This is intended for cases where you know that the binding is a [`Self::DualValue`], but this will still
    /// set the mock values for inner bindings regardless of if that is true or not.
    pub fn mock_x_value(&mut self, value: f32) {
        match self {
            InputBinding::Action(action_binding) => {
                action_binding.mock(value_to_press(value));
            }
            InputBinding::Value(value_binding) => value_binding.mock(value),
            InputBinding::DualValue(dual_value_binding) => {
                dual_value_binding.mock_x(value);
            }
        }
    }
    /// Sets the binding to use `value` as the default value in axis polling on the Y axis.
    ///
    /// # Warning
    ///
    /// This is intended for cases where you know that the binding is a [`Self::DualValue`], but this will still
    /// set the mock values for inner bindings regardless of if that is true or not.
    pub fn mock_y_value(&mut self, value: f32) {
        match self {
            InputBinding::Action(action_binding) => {
                action_binding.mock(value_to_press(value));
            }
            InputBinding::Value(value_binding) => value_binding.mock(value),
            InputBinding::DualValue(dual_value_binding) => {
                dual_value_binding.mock_y(value);
            }
        }
    }
    /// Clears mock inputs from the binding.
    pub fn mock_clear(&mut self) {
        match self {
            InputBinding::Action(action_binding) => action_binding.mock_clear(),
            InputBinding::Value(value_binding) => value_binding.mock_clear(),
            InputBinding::DualValue(dual_value_binding) => {
                dual_value_binding.mock_clear();
            }
        }
    }
    /// The bindings of its axes. An action has none.
    pub(crate) fn axes(&self) -> impl Iterator<Item = &axis::AxisBinding> {
        let (x, y) = match self {
            InputBinding::Action(_) => (&[][..], &[][..]),
            InputBinding::Value(value) => (value.bindings(), &[][..]),
            InputBinding::DualValue(value) => (value.x_bindings(), value.y_bindings()),
        };
        x.iter().chain(y)
    }
    /// Returns all possible [`BevyInputKind`] that are associated with this input.
    pub fn input_kinds(&self) -> Vec<BevyInputKind> {
        match self {
            InputBinding::Action(action_binding) => action_binding.input_kinds(),
            InputBinding::Value(value_binding) => value_binding.input_kinds(),
            InputBinding::DualValue(dual_value_binding) => dual_value_binding.input_kinds(),
        }
    }
    /// Returns a [`ButtonState`] for the binging. If the binding is not a [`Self::Action`] we create a simulated
    /// one where non-zero values on the axis are `true` for the press state.
    pub fn state(&self) -> ButtonState {
        match self {
            InputBinding::Action(action_binding) => *action_binding.state(),
            InputBinding::Value(binding) => binding.state().action_state(),
            InputBinding::DualValue(binding) => binding.state().action_state(),
        }
    }
    /// Returns a boolean value from the input.
    ///
    /// # [`ActionBinding`]
    ///
    /// Returns `true` if the button is pressed.
    ///
    /// # [`ValueBinding`]
    ///
    /// Returns `true` if the value is not 0.0.
    ///
    /// # [`DualValueBinding`]
    ///
    /// Returns `true` if either axis is nonzero.
    pub fn pressed(&self) -> bool {
        self.state().pressed()
    }
    /// Returns a single `f32` value from the input.
    ///
    /// # [`ActionBinding`]
    ///
    /// When called on actions or button bindings: 0.0 means unpressed, 1.0 means pressed.
    ///
    /// # [`ValueBinding`]
    ///
    /// This will just return the value from the [`ValueBinding`]
    ///
    /// # [`DualValueBinding`]
    ///
    /// Returns the length of the vector from the [`DualValueBinding`].
    pub fn value(&self) -> f32 {
        match self {
            InputBinding::Action(action_binding) => pressed_to_value(action_binding.pressed()),
            InputBinding::Value(value_binding) => value_binding.value(),
            InputBinding::DualValue(binding) => binding.value().length(),
        }
    }
    /// Returns a [`Vec2`] from the input.
    ///
    /// # [`ActionBinding`]
    ///
    /// When called on actions or button bindings both values will be the same: 0.0 means unpressed, 1.0 means pressed.
    ///
    /// # [`ValueBinding`]
    ///
    /// This will just return the value from the [`ValueBinding`] for both values.
    ///
    /// # [`DualValueBinding`]
    ///
    /// Simply passes the output from the [`DualValueBinding`].
    pub fn dual_value(&self) -> Vec2 {
        match self {
            InputBinding::Action(action_binding) => {
                Vec2::splat(pressed_to_value(action_binding.pressed()))
            }
            InputBinding::Value(value_binding) => Vec2::splat(value_binding.value()),
            InputBinding::DualValue(dual_value_binding) => dual_value_binding.value(),
        }
    }
}

/// Converts a nonzero axis value into a button press. NaN is treated as released.
#[inline]
pub fn value_to_press(val: f32) -> bool {
    val.abs() > 0.
}

/// Default logic for converting a button press to axis value.
///
/// when `pressed` is `true` `1.0` will be returned, otherwise `0.0` is returned.
#[inline]
pub fn pressed_to_value(pressed: bool) -> f32 {
    if pressed { 1.0 } else { 0.0 }
}

/// Maps action keys to button, scalar, or two-dimensional bindings on one entity.
///
/// Install an [`InputManagementPlugin<K>`] for each action key type. An entity
/// can carry several maps using different key types. Read the resolved actions
/// in `Update` or after [`InletSystems::All`] in `PreUpdate`.
///
/// Use [`Self::with_context`] to activate a map as part of a named layer,
/// [`Self::replace_bindings`] to load a layout, and [`Self::snapshot`] for
/// a complete set of the current action states.
#[derive(Debug, Component)]
#[require(InputHandler<K>)]
pub struct InputBindings<K: Send + Sync + 'static> {
    pub(crate) bindings: IndexMap<K, InputBinding>,
    pub(crate) changed: bool,
    pub(crate) sampled: bool,
    pub(crate) rebound: HashSet<usize>,
    pub(crate) context: Option<InputContext>,
    pub(crate) mock_mode: MockMode,
    pub(crate) injected: IndexMap<K, injection::PendingInjection>,
    pub(crate) action_combos: action_combo::ActionCombos<K>,
}

impl<K> Default for InputBindings<K>
where
    K: Eq + Hash + Send + Sync + 'static,
{
    fn default() -> Self {
        Self::new()
    }
}

impl<K> InputBindings<K>
where
    K: Eq + Hash + Send + Sync + 'static,
{
    /// Returns a new blank instance.
    pub fn new() -> Self {
        Self {
            bindings: IndexMap::default(),
            changed: true,
            sampled: false,
            rebound: HashSet::default(),
            context: None,
            mock_mode: MockMode::default(),
            injected: IndexMap::new(),
            action_combos: Default::default(),
        }
    }
    /// Returns `true` when binding detects changes to inner map. The input system should also set changed
    /// when a new [`ClashSettings`](crate::manager::ClashSettings) is applied.
    pub(crate) fn changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// Attaches this map to a named context. Use `None` for an always-active map.
    pub fn set_context(&mut self, context: Option<InputContext>) {
        if self.context != context {
            self.context = context;
            self.reset();
        }
    }

    /// Assigns this map to a named layer managed by [`ActiveContexts`].
    pub fn with_context(mut self, context: InputContext) -> Self {
        self.set_context(Some(context));
        self
    }

    pub(crate) fn reset(&mut self) {
        self.changed = true;
        self.action_combos.reset();
        self.bindings.values_mut().for_each(InputBinding::reset);
    }

    /// Replaces the bindings in iterator order. Equal bindings retain their
    /// state, and changed bindings wait for held physical inputs to release.
    /// Semantic injections for changed or removed actions are cleared.
    pub fn replace_bindings(&mut self, bindings: impl IntoIterator<Item = (K, InputBinding)>) {
        let mut next: IndexMap<_, _> = bindings.into_iter().collect();
        let mut rebound = HashSet::default();
        for (index, (key, binding)) in next.iter_mut().enumerate() {
            if let Some((old_index, _, previous)) = self.bindings.get_full_mut(key)
                && previous.same_binding(binding)
            {
                std::mem::swap(binding, previous);
                if self.rebound.contains(&old_index) {
                    rebound.insert(index);
                }
            } else {
                binding.reset();
                self.injected.shift_remove(key);
                if self.sampled {
                    rebound.insert(index);
                }
            }
        }
        self.bindings = next;
        self.rebound = rebound;
        self.injected
            .retain(|key, _| self.bindings.contains_key(key));
        self.changed = true;
    }

    /// Removes an action binding and any injection targeting that action.
    pub fn remove_binding(&mut self, action: &K) -> Option<InputBinding> {
        self.injected.shift_remove(action);
        if let Some(index) = self.bindings.get_index_of(action) {
            self.rebound = self
                .rebound
                .drain()
                .filter(|&old| old != index)
                .map(|old| if old > index { old - 1 } else { old })
                .collect();
        }
        let removed = self.bindings.shift_remove(action);
        self.changed |= removed.is_some();
        removed
    }

    /// Removes every binding and clears semantic injections.
    pub fn clear(&mut self) {
        self.bindings.clear();
        self.rebound.clear();
        self.injected.clear();
        self.changed = true;
    }

    /// Edits an action binding in place. Inlet refreshes its input lookup on the next update.
    ///
    /// Use this to replace one alternative while keeping the rest of the action's configuration.
    pub fn get_binding_mut(&mut self, action: &K) -> Option<&mut InputBinding> {
        let binding = self.bindings.get_mut(action)?;
        self.changed = true;
        Some(binding)
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = (&K, &InputBinding)> {
        self.bindings.iter()
    }

    pub fn keys(&self) -> impl ExactSizeIterator<Item = &K> {
        self.bindings.keys()
    }

    /// Returns the inputs of one device family for this action, in binding order.
    ///
    /// A mixed-device chord contributes only the inputs from the requested
    /// family. Repeated inputs in combos are preserved. Gamepad bindings are
    /// shared by all gamepads and can be filtered with [`InputDeviceKind::Gamepad`].
    pub fn input_kinds_for_device(
        &self,
        action: &K,
        device: InputDeviceKind,
    ) -> impl Iterator<Item = BevyInputKind> {
        self.get_binding(action)
            .into_iter()
            .flat_map(InputBinding::input_kinds)
            .filter(move |kind| kind.device_kind() == device)
    }

    /// Lists inputs mapped to more than one action, in map order.
    pub fn conflicts(&self) -> Vec<(BevyInputKind, Vec<&K>)> {
        let mut inputs = IndexMap::<_, Vec<&K>>::new();
        for (action, binding) in &self.bindings {
            for kind in binding.input_kinds() {
                let actions = inputs.entry(kind).or_default();
                if actions.last() != Some(&action) {
                    actions.push(action);
                }
            }
        }
        inputs
            .into_iter()
            .filter(|(_, actions)| actions.len() > 1)
            .collect()
    }

    /// Returns the current state, or `None` when the action is unbound.
    pub fn action_state(&self, action: &K) -> Option<ButtonState> {
        let state = self.get_binding(action).map(InputBinding::state);
        #[cfg(feature = "inlet_log")]
        if state.is_none() {
            bevy::log::debug!("queried an action without an input binding");
        }
        state
    }

    /// Adds a binding or returns the binding it replaced.
    ///
    /// Equal bindings preserve their state. A changed binding in a running
    /// map waits for held physical inputs to release and clears prior injection.
    pub fn register_binding(
        &mut self,
        name: K,
        mut bindings: InputBinding,
    ) -> Option<InputBinding> {
        if let Some(old) = self
            .bindings
            .get(&name)
            .filter(|old| old.same_binding(&bindings))
        {
            return Some(old.clone());
        }
        self.changed = true;
        self.injected.shift_remove(&name);
        bindings.reset();
        let (index, previous) = self.bindings.insert_full(name, bindings);
        if self.sampled {
            self.rebound.insert(index);
        }
        previous
    }
    /// Map an action to a [`InputBinding::Action`].
    pub fn register_action_binding(
        &mut self,
        name: K,
        bindings: ActionBinding,
    ) -> Option<InputBinding> {
        self.register_binding(name, InputBinding::Action(bindings))
    }
    /// Map an action to a [`InputBinding::Value`].
    pub fn register_value_binding(
        &mut self,
        name: K,
        bindings: ValueBinding,
    ) -> Option<InputBinding> {
        self.register_binding(name, InputBinding::Value(bindings))
    }
    /// Map an action to a [`InputBinding::DualValue`].
    pub fn register_dual_value_binding(
        &mut self,
        name: K,
        bindings: DualValueBinding,
    ) -> Option<InputBinding> {
        self.register_binding(name, InputBinding::DualValue(bindings))
    }
    /// Builder style function for mapping an action to a [`InputBinding::Action`].
    pub fn with_action_binding(mut self, name: K, bindings: ActionBinding) -> Self {
        self.register_action_binding(name, bindings);
        self
    }
    /// Builder style function for mapping an action to a [`InputBinding::Value`].
    pub fn with_value_binding(mut self, name: K, bindings: ValueBinding) -> Self {
        self.register_value_binding(name, bindings);
        self
    }
    /// Builder style function for mapping an action to a [`InputBinding::DualValue`].
    pub fn with_dual_value_binding(mut self, name: K, bindings: DualValueBinding) -> Self {
        self.register_dual_value_binding(name, bindings);
        self
    }
    /// Returns mapped [`InputBinding`] for key `K`.
    pub fn get_binding(&self, name: &K) -> Option<&InputBinding> {
        self.bindings.get(name)
    }
    /// Returns the action state, using released for an unbound key. See [`Self::action_state`] to distinguish it.
    pub fn get_action_state(&self, name: &K) -> ButtonState {
        self.action_state(name).unwrap_or_default()
    }
    /// Returns `true` if the state of the [`InputBinding`] mapped to key `K` could be considered
    /// [`ActionableState::JustPressed`](crate::button::ActionableState::JustPressed).
    pub fn just_pressed(&self, name: &K) -> bool {
        self.get_binding(name)
            .map(|binding| binding.state().just_pressed())
            .unwrap_or_default()
    }
    /// Returns `true` if the state of the [`InputBinding`] mapped to key `K` could be considered
    /// [`ActionableState::Pressed`](crate::button::ActionableState::Pressed) or
    /// [`ActionableState::JustPressed`](crate::button::ActionableState::JustPressed).
    pub fn pressed(&self, name: &K) -> bool {
        self.get_binding(name)
            .map(|binding| binding.state().pressed())
            .unwrap_or_default()
    }
    /// Returns `true` if the state of the [`InputBinding`] mapped to key `K` could be considered
    /// [`ActionableState::JustReleased`](crate::button::ActionableState::JustReleased).
    pub fn just_released(&self, name: &K) -> bool {
        self.get_binding(name)
            .map(|binding| binding.state().just_released())
            .unwrap_or_default()
    }
    /// Returns `true` if the state of the [`InputBinding`] mapped to key `K` could be considered
    /// [`ActionableState::Released`](crate::button::ActionableState::Released) or
    /// [`ActionableState::JustReleased`](crate::button::ActionableState::JustReleased).
    pub fn released(&self, name: &K) -> bool {
        self.get_binding(name)
            .map(|binding| binding.state().released())
            .unwrap_or_default()
    }
    /// Returns result from [`InputBinding::value()`] if the key `K` has a mapping binding, otherwise `0.0` is
    /// returned.
    pub fn get_value(&self, name: &K) -> f32 {
        self.get_binding(name)
            .map(|binding| binding.value())
            .unwrap_or_default()
    }
    /// Returns result from [`InputBinding::dual_value()`] if the key `K` has a mapping binding, otherwise
    /// [`Vec2::default()`] is returned.
    pub fn get_dual_value(&self, name: &K) -> Vec2 {
        self.get_binding(name)
            .map(|binding| binding.dual_value())
            .unwrap_or_default()
    }
}

/// Identifies a local player for events, context consumption, device prompts, and fixed commands.
///
/// Inlet assigns the lowest available index to an entity when an input map is
/// added without one. Set an explicit index for stable player slots or to link
/// an entity's menu and gameplay maps across multiple entities. Use
/// [`SuppressInletEvents`] to silence an entity's messages while keeping its index.
#[derive(Debug, Component, PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
pub struct PlayerIndex(pub usize);

/// Suppresses action messages on this entity while continuing to update its bindings.
#[derive(Component, Debug, Default)]
pub struct SuppressInletEvents;

impl Deref for PlayerIndex {
    type Target = usize;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for PlayerIndex {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// An action message emitted when a configured button or axis event condition is met.
///
/// Read it with `MessageReader<InletEvent<Action>>`. Use the `player` field
/// to route effects to the corresponding [`PlayerIndex`].
#[derive(Message)]
pub struct InletEvent<T> {
    /// The `PlayerIndex` of the player who triggered the event.
    pub player: usize,
    /// The event kind.
    pub kind: T,
    /// The value of the input at the time of triggering the event.
    pub data: TriggerValue,
    /// Elapsed input-clock time associated with the event.
    ///
    /// Button releases contain the completed hold duration. Other button events
    /// report time since the last press or release. Axis events report time
    /// since the most recent zero/nonzero transition of the axis or either vector component.
    pub duration: Duration,
}

/// A value from any input.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TriggerValue {
    /// Input was a button.
    Pressed(bool),
    /// The action produced a scalar value.
    Value(f32),
    /// The action produced a two-dimensional value.
    DualValue(Vec2),
}

impl TriggerValue {
    pub fn is_button(self) -> bool {
        matches!(self, Self::Pressed(_))
    }

    pub fn is_pressed(self) -> bool {
        value_to_press(self.get_value())
    }

    pub fn get_value(self) -> f32 {
        match self {
            Self::Pressed(pressed) => pressed_to_value(pressed),
            Self::Value(value) => value,
            Self::DualValue(value) => value.length(),
        }
    }

    pub fn get_dual_value(self) -> Vec2 {
        match self {
            Self::DualValue(value) => value,
            _ => Vec2::splat(self.get_value()),
        }
    }
}
