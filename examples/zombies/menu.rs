use std::time::Duration;

use bevy::prelude::*;
use inlet::{
    ActiveContexts, BevyButtonKind, BevyInputKind, InletEvent, InputBinding, InputBindings,
    InputCapture,
    button::{BevyAxisButton, ButtonBinding, ButtonEventBinding, StickDirection},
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
    primary_binding(map, action)
        .and_then(|binding| binding.input_kinds().into_iter().next())
        .map_or_else(|| "Unbound".into(), |kind| kind.to_string())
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
        if let Some(kind) = capture.take() {
            if capturable(&kind) {
                replace_primary(&mut arena_input, action, kind.clone().into());
                menu.capturing = false;
                let shared = arena_input
                    .conflicts()
                    .iter()
                    .any(|(input, _)| *input == kind);
                menu.notice = if shared {
                    format!("{label} uses {kind}, shared with another action.")
                } else {
                    format!("{label} uses {kind}.")
                };
            } else {
                capture.begin_for(entity, 0.5);
                menu.notice = "Choose an unreserved keyboard, mouse, or gamepad button.".into();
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
        capture.begin_for(entity, 0.5);
        menu.capturing = true;
        menu.notice.clear();
    } else if pause_input.just_pressed(&PauseAction::Reset)
        && let Some(binding) = primary_binding(&controls(), action).cloned()
    {
        replace_primary(&mut arena_input, action, binding);
        menu.notice = format!("{label} restored.");
    }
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
        BevyInputKind::Button(BevyButtonKind::MouseButton(_)) => true,
        _ => false,
    }
}
