use std::time::Duration;

use bevy::prelude::*;
use inlet::{
    ActiveContexts, BevyAxisKind, BevyButtonKind, BevyInputKind, CaptureForm, CaptureOptions,
    CaptureResult, CapturedBinding, InletEvent, InputBinding, InputBindings, InputCapture,
    button::{
        AxisPress, BevyAxisButton, ButtonBinding, ButtonBindingKind, ButtonEventBinding,
        StickDirection,
    },
};

use super::{ARENA, Action, PAUSE_MENU, Player, Scout, controls};

const REBINDABLE: [(Action, &str); 5] = [
    (Action::Jump, "Jump"),
    (Action::Sprint, "Sprint"),
    (Action::Dash, "Dash"),
    (Action::Shoot, "Shoot"),
    (Action::Zoom, "Zoom"),
];

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum PauseAction {
    Back,
    OpenControls,
    Previous,
    Next,
    Confirm,
    Reset,
}

#[derive(Default, Resource)]
pub struct ControlsMenu {
    pub open: bool,
    pub selected: usize,
    pub capturing: bool,
    notice: String,
}

impl ControlsMenu {
    pub fn text(&self, map: &InputBindings<Action>) -> String {
        if !self.open {
            return "Paused\nEsc / Select   Resume     ·     Tab / West   Controls\n\nHorde cheats · Arrow keys or D-pad\nMore   ↑ ↑ → ↓ ← ↓ → ↑\nFewer   ↓ ↓ ← ↑ → ↑ ← ↓".into();
        }

        let rows = REBINDABLE
            .iter()
            .enumerate()
            .map(|(index, (action, label))| {
                let marker = if index == self.selected { ">" } else { " " };
                let primary = if index == self.selected && self.capturing {
                    "Press a button…".into()
                } else {
                    primary_label(map, *action)
                };
                format!("{marker}  {label}   {primary}")
            })
            .collect::<Vec<_>>()
            .join("\n");
        let controls = if self.capturing {
            "Esc / Select   Cancel"
        } else {
            "↑ ↓ / D-pad / Left stick   Select\nEnter / South   Rebind   ·   Backspace / North   Reset\nEsc / Select   Back"
        };
        format!("Controls\n\n{rows}\n\n{controls}\n{}", self.notice)
    }
}

pub fn primary_label(map: &InputBindings<Action>, action: Action) -> String {
    match primary_binding(map, action) {
        Some(ButtonBinding::Single(button)) => button_label(button),
        Some(binding) => binding
            .input_kinds()
            .into_iter()
            .next()
            .map_or_else(|| "Unbound".into(), |kind| kind.to_string()),
        None => "Unbound".into(),
    }
}

fn button_label(button: &ButtonBindingKind) -> String {
    let kind = button.kind();
    if let ButtonBindingKind::Axis(axis) = button
        && let AxisPress::Stick(direction) = axis.press_rule()
    {
        let sign = match direction {
            StickDirection::Positive => "+",
            StickDirection::Negative => "−",
        };
        return format!("{kind} {sign}");
    }
    kind.to_string()
}

fn primary_binding(map: &InputBindings<Action>, action: Action) -> Option<&ButtonBinding> {
    let InputBinding::Action(binding) = map.get_binding(&action)? else {
        return None;
    };
    binding.bindings().first()
}

fn replace_primary(map: &mut InputBindings<Action>, action: Action, replacement: ButtonBinding) {
    if let Some(InputBinding::Action(binding)) = map.get_binding_mut(&action)
        && let Some(slot) = binding.bindings_mut().first_mut()
    {
        *slot = replacement;
    }
}

pub(super) fn pause_buttons() -> Vec<ButtonBinding> {
    vec![KeyCode::Escape.into(), GamepadButton::Select.into()]
}

pub(super) fn bindings() -> InputBindings<PauseAction> {
    use PauseAction::*;
    let navigation = |key: KeyCode, pad: GamepadButton, direction| {
        (
            vec![
                key.into(),
                pad.into(),
                ButtonBinding::Single(
                    BevyAxisButton::stick_as_dpad(GamepadAxis::LeftStickY, direction).into(),
                ),
            ],
            ButtonEventBinding::RepeatAfter {
                delay: Duration::from_millis(340),
                rate: Duration::from_millis(110),
            },
        )
            .into()
    };
    InputBindings::new()
        .with_context(PAUSE_MENU)
        .with_action_binding(Back, pause_buttons().into())
        .with_action_binding(
            OpenControls,
            vec![KeyCode::Tab.into(), GamepadButton::West.into()].into(),
        )
        .with_action_binding(
            Previous,
            navigation(
                KeyCode::ArrowUp,
                GamepadButton::DPadUp,
                StickDirection::Positive,
            ),
        )
        .with_action_binding(
            Next,
            navigation(
                KeyCode::ArrowDown,
                GamepadButton::DPadDown,
                StickDirection::Negative,
            ),
        )
        .with_action_binding(
            Confirm,
            vec![KeyCode::Enter.into(), GamepadButton::South.into()].into(),
        )
        .with_action_binding(
            Reset,
            vec![KeyCode::Backspace.into(), GamepadButton::North.into()].into(),
        )
}

pub(super) fn update(
    mut commands: Commands,
    mut contexts: ResMut<ActiveContexts>,
    mut menu: ResMut<ControlsMenu>,
    mut capture: ResMut<InputCapture>,
    mut navigation: MessageReader<InletEvent<PauseAction>>,
    player: Single<(
        Entity,
        &mut InputBindings<Action>,
        &InputBindings<PauseAction>,
        &mut Player,
    )>,
    scout: Option<Single<Entity, With<Scout>>>,
) {
    let (entity, mut arena_input, pause_input, mut player) = player.into_inner();
    let movement = navigation.read().fold(0, |offset, event| match event.kind {
        PauseAction::Previous => offset - 1,
        PauseAction::Next => offset + 1,
        _ => offset,
    });

    if contexts.contains(ARENA) {
        if arena_input.just_pressed(&Action::Pause) {
            contexts.remove(ARENA);
            contexts.push(PAUSE_MENU, true);
            player.motion.pending_jump = None;
            player.motion.combo_direction = None;
            if let Some(scout) = scout {
                commands.entity(*scout).despawn();
            }
        }
        return;
    }

    if pause_input.just_pressed(&PauseAction::Back) {
        if menu.capturing {
            capture.cancel();
            menu.capturing = false;
            menu.notice.clear();
        } else if menu.open {
            *menu = ControlsMenu::default();
        } else {
            contexts.remove(PAUSE_MENU);
            contexts.push(ARENA, false);
        }
        return;
    }

    if !menu.open {
        if pause_input.just_pressed(&PauseAction::OpenControls) {
            menu.open = true;
        }
        return;
    }

    let (action, label) = REBINDABLE[menu.selected];
    if menu.capturing {
        let result = capture.take_result();
        if matches!(result, Some(CaptureResult::Cancelled { .. })) {
            menu.capturing = false;
            menu.notice.clear();
        }
        if let Some(CaptureResult::Captured {
            binding: CapturedBinding::Button(button),
            ..
        }) = result
        {
            let kind = button.kind();
            let display = button_label(&button);
            if capturable(&kind) {
                replace_primary(&mut arena_input, action, ButtonBinding::Single(button));
                menu.capturing = false;
                let shared = arena_input
                    .conflicts()
                    .iter()
                    .any(|(input, _)| *input == kind);
                menu.notice = if shared {
                    format!("{label} uses {display}, shared with another action.")
                } else {
                    format!("{label} uses {display}.")
                };
            } else {
                begin_capture(&mut capture, entity);
                menu.notice = "Choose a key, mouse button, or controller input.".into();
            }
        }
        return;
    }

    if movement != 0 {
        menu.selected =
            (menu.selected as i32 + movement).rem_euclid(REBINDABLE.len() as i32) as usize;
        menu.notice.clear();
    }
    let (action, label) = REBINDABLE[menu.selected];
    if pause_input.just_pressed(&PauseAction::Confirm) {
        begin_capture(&mut capture, entity);
        menu.capturing = true;
        menu.notice.clear();
    } else if pause_input.just_pressed(&PauseAction::Reset)
        && let Some(binding) = primary_binding(&controls(), action).cloned()
    {
        replace_primary(&mut arena_input, action, binding);
        menu.notice = format!("{label} restored.");
    }
}

fn begin_capture(capture: &mut InputCapture, entity: Entity) {
    capture.begin_for_with(
        entity,
        CaptureOptions {
            form: CaptureForm::Button,
            cancel: vec![KeyCode::Escape.into(), GamepadButton::Select.into()],
            ..CaptureOptions::default()
        },
    );
}

fn capturable(kind: &BevyInputKind) -> bool {
    match kind {
        BevyInputKind::Button(BevyButtonKind::KeyCode(key)) => !matches!(
            key,
            KeyCode::Escape | KeyCode::F9 | KeyCode::F10 | KeyCode::KeyQ
        ),
        BevyInputKind::Button(BevyButtonKind::GamepadButton(button)) => {
            !matches!(button, GamepadButton::Select | GamepadButton::LeftTrigger)
        }
        BevyInputKind::Button(BevyButtonKind::MouseButton(_))
        | BevyInputKind::Axis(BevyAxisKind::GamepadAxis(_) | BevyAxisKind::GamepadButton(_)) => {
            true
        }
        _ => false,
    }
}
