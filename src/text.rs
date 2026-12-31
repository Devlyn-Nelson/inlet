//! Context-gated keyboard messages for application-owned text fields.

use bevy::{
    ecs::system::SystemParam,
    input::keyboard::{KeyboardFocusLost, KeyboardInput},
    platform::collections::{HashMap, HashSet},
    prelude::{KeyCode, Local, MessageReader, Res, ResMut, Resource},
};

use crate::{ActiveContexts, InputContext, devices::Devices};

/// Reads Bevy keyboard messages for a named input context.
///
/// Open a field after [`crate::InletSystems::All`] in `PreUpdate`, or in
/// `Update`, by pushing its context. The field receives messages starting
/// with the next input update. Keys that were already down are filtered
/// until they release, including operating-system repeats. Lower contexts
/// covered by an exclusive layer receive no keyboard messages here.
///
/// Read accepted presses and their `text` in the widget. The original
/// Bevy messages are still available to other readers. Keep editing,
/// cursor movement, clipboard, and IME handling in the application.
#[derive(SystemParam)]
pub struct ContextText<'w, 's> {
    contexts: Res<'w, ActiveContexts>,
    frame: Res<'w, TextFrame>,
    reader: Local<'s, TextReader>,
}

impl ContextText<'_, '_> {
    /// Reads this input update's filtered keyboard messages for `context`.
    ///
    /// Each system can read each context once per update. Opening or closing
    /// a context after input was sampled never exposes stale messages.
    pub fn read(&mut self, context: InputContext) -> impl Iterator<Item = &KeyboardInput> {
        if self.reader.frame != self.frame.number {
            self.reader.frame = self.frame.number;
            self.reader.seen.clear();
        }

        let layer = self.frame.layers.get(&context).filter(|layer| {
            self.contexts.text_generation(context) == Some(layer.generation)
                && self.reader.seen.insert(context)
        });
        layer
            .into_iter()
            .flat_map(|layer| layer.events.iter())
            .map(|&index| &self.frame.events[index])
    }
}

#[derive(Default)]
struct TextReader {
    frame: u64,
    seen: HashSet<InputContext>,
}

#[derive(Default, Resource)]
pub(crate) struct TextFrame {
    number: u64,
    events: Vec<KeyboardInput>,
    layers: HashMap<InputContext, TextLayer>,
    held: HashSet<KeyCode>,
}

struct TextLayer {
    generation: u64,
    sampled_frame: u64,
    blocked: HashSet<KeyCode>,
    events: Vec<usize>,
}

pub(crate) fn sample_context_text(
    contexts: Res<ActiveContexts>,
    mut frame: ResMut<TextFrame>,
    mut claims: ResMut<crate::context::ContextClaims>,
    devices: Devices,
    mut keyboard: Option<MessageReader<KeyboardInput>>,
    mut focus_lost: Option<MessageReader<KeyboardFocusLost>>,
) {
    let frame = &mut *frame;
    frame.number = frame.number.wrapping_add(1);
    frame.events.clear();
    if let Some(keyboard) = &mut keyboard {
        frame.events.extend(keyboard.read().cloned());
    }

    let lost_focus = focus_lost
        .as_mut()
        .is_some_and(|events| events.read().count() != 0);
    if lost_focus {
        frame.events.clear();
        frame.held.clear();
        for layer in frame.layers.values_mut() {
            layer.blocked.clear();
        }
    }

    // Retain only active layers with their original activation. A new one
    // starts with the keys held before this update's events were processed.
    for (context, generation) in contexts.text_contexts(&devices, &mut claims) {
        let layer = frame.layers.entry(context).or_insert_with(|| TextLayer {
            generation,
            sampled_frame: frame.number,
            blocked: frame.held.clone(),
            events: Vec::new(),
        });
        if layer.generation != generation {
            layer.generation = generation;
            layer.blocked.clone_from(&frame.held);
        }
        layer.sampled_frame = frame.number;
        layer.events.clear();
        for (index, event) in frame.events.iter().enumerate() {
            if layer.blocked.contains(&event.key_code) {
                if !event.state.is_pressed() {
                    layer.blocked.remove(&event.key_code);
                }
            } else {
                layer.events.push(index);
            }
        }
    }
    frame
        .layers
        .retain(|_, layer| layer.sampled_frame == frame.number);

    frame.held.clear();
    if let Some(keyboard) = &devices.keyboard {
        frame.held.extend(keyboard.get_pressed().copied());
    }
}
