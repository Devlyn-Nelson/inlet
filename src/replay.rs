//! Record and play back semantic input at the original frame intervals.

use std::time::Duration;

use bevy::prelude::Component;

use crate::TriggerValue;

/// One input update. Omitted actions are released for this update.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug)]
pub struct InputFrame<K> {
    pub delta: Duration,
    pub actions: Vec<(K, TriggerValue)>,
}

/// A timeline that can be recorded or written by hand.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Debug)]
pub struct InputScript<K> {
    pub frames: Vec<InputFrame<K>>,
}

impl<K> Default for InputScript<K> {
    fn default() -> Self {
        Self { frames: Vec::new() }
    }
}

/// Records the action values entering the action state machine once per update.
#[derive(Component, Debug)]
pub struct InputRecorder<K> {
    pub script: InputScript<K>,
    recording: bool,
}

impl<K> Default for InputRecorder<K> {
    fn default() -> Self {
        Self {
            script: InputScript::default(),
            recording: true,
        }
    }
}

impl<K> InputRecorder<K> {
    pub fn pause(&mut self) {
        self.recording = false;
    }

    pub fn resume(&mut self) {
        self.recording = true;
    }

    pub(crate) fn record(&mut self, frame: InputFrame<K>) {
        if self.recording {
            self.script.frames.push(frame);
        }
    }

    pub(crate) fn is_recording(&self) -> bool {
        self.recording
    }
}

#[derive(Clone, Copy, Debug)]
pub enum PlaybackRepeat {
    Once,
    Times(u32),
    Loop,
}

/// Overrides a map with one recorded frame per update. The update after the
/// final frame releases the replay's actions.
#[derive(Component, Debug)]
pub struct InputPlayback<K> {
    script: InputScript<K>,
    cursor: usize,
    remaining: Option<u32>,
    pub(crate) release_pending: bool,
    pub(crate) starting: bool,
}

impl<K> InputPlayback<K> {
    pub fn new(script: InputScript<K>, repeat: PlaybackRepeat) -> Self {
        let remaining = match repeat {
            PlaybackRepeat::Once => Some(1),
            PlaybackRepeat::Times(count) => Some(count),
            PlaybackRepeat::Loop => None,
        };
        Self {
            script,
            cursor: 0,
            remaining,
            release_pending: false,
            starting: true,
        }
    }

    pub fn is_playing(&self) -> bool {
        self.remaining != Some(0) && !self.script.frames.is_empty()
    }

    /// Stops playback and releases its actions on the next input update.
    pub fn stop(&mut self) {
        self.release_pending |= self.is_playing();
        self.remaining = Some(0);
    }

    pub(crate) fn next_frame(&mut self) -> Option<&InputFrame<K>> {
        if !self.is_playing() {
            return None;
        }
        let frame = &self.script.frames[self.cursor];
        self.cursor += 1;
        if self.cursor == self.script.frames.len() {
            self.cursor = 0;
            if let Some(remaining) = &mut self.remaining {
                *remaining -= 1;
                self.release_pending = *remaining == 0;
            }
        }
        Some(frame)
    }
}
