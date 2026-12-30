use std::time::Duration;

use bevy::prelude::*;
use inlet::{
    ActiveContexts, InletEvent, InputBindings, InputPlayback, InputRecorder, InputScript, MockMode,
    PlaybackRepeat, PlayerIndex,
};

use super::{
    ARENA, Action, COMBO_WINDOW, DASH_COOLDOWN, Motion, Player, controls, jump_release, move_actor,
};

const MAX_DURATION: Duration = Duration::from_secs(30);
const MAX_FRAMES: usize = 7200;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ReplayStep;

#[derive(Default, Resource)]
pub struct Replay {
    recording: Option<Take>,
    saved: Option<Clip>,
    hint: &'static str,
}

impl Replay {
    pub fn status(&self, playing: bool) -> &'static str {
        if self.recording.is_some() {
            "Recording  ·  F9 Save"
        } else if playing {
            "Playing ghost  ·  F10 Replay"
        } else if !self.hint.is_empty() {
            self.hint
        } else if self.saved.is_some() {
            "F9 Record  ·  F10 Play ghost"
        } else {
            "F9 Record a ghost"
        }
    }

    fn save(&mut self, recorder: &mut InputRecorder<Action>) {
        recorder.pause();
        if let Some(take) = self.recording.take()
            && !take.steps.is_empty()
        {
            let mut script = std::mem::take(&mut recorder.script);
            script.frames.truncate(take.steps.len());
            self.saved = Some(Clip { take, script });
        }
    }
}

// Inlet keeps its input clock. The ghost also needs the simulation deltas, which
// can differ from the input clock when Bevy clamps a slow frame.
struct Take {
    pose: Transform,
    motion: Motion,
    steps: Vec<Duration>,
    elapsed: Duration,
}

struct Clip {
    take: Take,
    script: InputScript<Action>,
}

#[derive(Component)]
pub struct Ghost {
    motion: Motion,
    steps: std::vec::IntoIter<Duration>,
}

pub(super) fn paused_recorder() -> InputRecorder<Action> {
    let mut recorder = InputRecorder::default();
    recorder.pause();
    recorder
}

pub(super) fn update(
    mut commands: Commands,
    time: Res<Time>,
    contexts: Res<ActiveContexts>,
    mut replay: ResMut<Replay>,
    player: Single<(
        &Transform,
        &Player,
        &InputBindings<Action>,
        &mut InputRecorder<Action>,
    )>,
    ghost: Option<Single<Entity, With<Ghost>>>,
) {
    let (pose, player, input, mut recorder) = player.into_inner();
    if !contexts.contains(ARENA) || player.health == 0 || input.just_pressed(&Action::Restart) {
        replay.save(&mut recorder);
        if let Some(ghost) = ghost {
            commands.entity(*ghost).despawn();
        }
        return;
    }

    if let Some(take) = &mut replay.recording {
        if recorder.script.frames.len() > take.steps.len() {
            take.steps.push(time.delta());
            take.elapsed += time.delta();
        }
        if input.just_pressed(&Action::Record)
            || take.elapsed >= MAX_DURATION
            || take.steps.len() >= MAX_FRAMES
        {
            replay.save(&mut recorder);
        }
    } else if input.just_pressed(&Action::Record) {
        // Begin from an unambiguous button state so the ghost can recreate the first
        // press edge and any dash-to-jump combo entirely from the recording.
        if [Action::Jump, Action::Sprint, Action::Dash]
            .iter()
            .any(|action| input.pressed(action))
            || player.motion.dash_remaining >= DASH_COOLDOWN - COMBO_WINDOW
        {
            replay.hint = "Release jump and sprint, then wait briefly after dashing.";
            return;
        }
        replay.hint = "";
        recorder.script.frames.clear();
        recorder.resume();
        replay.recording = Some(Take {
            pose: *pose,
            motion: player.motion,
            steps: Vec::new(),
            elapsed: Duration::ZERO,
        });
    } else if input.just_pressed(&Action::Replay)
        && let Some(clip) = &replay.saved
    {
        if let Some(ghost) = ghost {
            commands.entity(*ghost).despawn();
        }
        commands.spawn((
            Ghost {
                motion: clip.take.motion,
                steps: clip.take.steps.clone().into_iter(),
            },
            clip.take.pose,
            PlayerIndex(1),
            controls().with_mock_mode(MockMode::Exclusive),
            InputPlayback::new(clip.script.clone(), PlaybackRepeat::Once),
        ));
    }
}

type GhostMotion<'w, 's> = Single<
    'w,
    's,
    (
        Entity,
        &'static mut Transform,
        &'static mut Ghost,
        &'static InputBindings<Action>,
        &'static PlayerIndex,
    ),
>;

pub(super) fn move_ghost(
    mut commands: Commands,
    mut events: MessageReader<InletEvent<Action>>,
    ghost: Option<GhostMotion>,
) {
    if let Some(ghost) = ghost {
        let (entity, mut pose, mut ghost, input, index) = ghost.into_inner();
        let released_after = jump_release(&mut events, index);
        if let Some(delta) = ghost.steps.next() {
            move_actor(&mut pose, &mut ghost.motion, input, released_after, delta);
        } else {
            commands.entity(entity).despawn();
        }
    } else {
        events.clear();
    }
}
