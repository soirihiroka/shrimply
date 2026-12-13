//! Reuse held element snapshots and drawing commands independently of moving siblings.
use crate::{
    FrameState, Options, RecordKey, Recording, Renderer, Scene, StateKey, draw, state_bytes,
};
use ebi_core::{Element, Reveal, Value, math::to_f64};
use std::sync::Arc;
use web_time::Instant;

impl Renderer {
    fn layer_key(scene: &Scene, key: &StateKey, root: usize) -> Result<Option<StateKey>, String> {
        Ok(scene.layer_times[root]
            .constant_time(key.time)?
            .map(|time| StateKey {
                root: Some(root),
                time,
                ..key.clone()
            }))
    }

    pub(super) fn layout_history(
        &mut self,
        scene: &Scene,
        key: &StateKey,
        options: &Options,
    ) -> Result<(Vec<Element>, Vec<usize>), String> {
        let len = scene.animation.layers.len();
        let (mut keys, mut cached) = (Vec::with_capacity(len), Vec::with_capacity(len));
        for (root, layer) in scene.animation.layers.iter().enumerate() {
            let layer_key = if layer.visible_at(key.time)? {
                Self::layer_key(scene, key, root)?
            } else {
                None
            };
            let snapshot = layer_key.as_ref().and_then(|k| self.states.get(k));
            self.layer_state_hits += u64::from(snapshot.is_some());
            keys.push(layer_key);
            cached.push(snapshot);
        }
        let limits = ebi_data::Limits::default();
        let (mut bytes, mut items, mut fonts) = (
            limits.max_bytes,
            limits.max_values,
            ebi_core::value_budget::Budget::default(),
        );
        let mut roots = Vec::new();
        let elements = scene.animation.layout_for_render(
            key.time,
            [options.logical_width, options.logical_height],
            key.shader_images,
            |element, time| {
                let pending = ebi_data::requires_resolution(element);
                ebi_data::resolve_pending(element, time)?;
                if pending {
                    ebi_core::value_budget::charge_with_budget(
                        &Value::Element(Arc::new(element.clone())),
                        &mut bytes,
                        &mut items,
                        limits.max_depth,
                        &mut fonts,
                    )
                    .map_err(|error| {
                        format!("native frame geometry for '{}': {error}", element.id)
                    })?;
                }
                Ok(())
            },
            |root, _| {
                roots.push(root);
                cached[root].as_ref().map(|state| state.elements[0].clone())
            },
        )?;
        for (&root, element) in roots.iter().zip(&elements) {
            if cached[root].is_some() {
                continue;
            }
            self.layers_computed += 1;
            if let Some(key) = keys[root].take() {
                let elements = vec![element.clone()];
                let bytes = state_bytes(&elements, limits.max_depth)?;
                self.states.insert(
                    key,
                    Arc::new(FrameState {
                        elements,
                        roots: vec![root],
                        compute_micros: 0,
                    }),
                    bytes,
                );
            }
        }
        Ok((elements, roots))
    }

    fn record_element(
        &mut self,
        element: &Element,
        key: RecordKey,
        options: &Options,
        context: &draw::Context,
    ) -> Result<Arc<Recording>, String> {
        if let Some(recording) = self.recordings.get(&key) {
            self.layer_recording_hits += 1;
            return Ok(recording);
        }
        let started = Instant::now();
        let mut drawing = draw::Drawing::new(self, options.max_work);
        drawing.element(context, element, Reveal::default())?;
        let recording = Arc::new(Recording::new(
            options.width,
            options.height,
            started,
            options.max_work - drawing.work,
            drawing.commands,
            false,
        ));
        self.recordings
            .insert(key, recording.clone(), recording.bytes());
        self.layers_recorded += 1;
        Ok(recording)
    }

    pub(super) fn draw_history(
        &mut self,
        scene: &Scene,
        state: &FrameState,
        key: &RecordKey,
        options: &Options,
        time: ebi_core::Fraction,
        mode: crate::VideoMode,
    ) -> Result<(usize, Vec<draw::Command>), String> {
        let context = draw::Context::new(options)?;
        let mut drawing = draw::Drawing::new(self, options.max_work);
        let bounds = crate::geometry::rect([
            0.,
            0.,
            to_f64(options.logical_width)? as f32,
            to_f64(options.logical_height)? as f32,
        ]);
        drawing.background(
            &context,
            bounds,
            &scene.animation.sample_background(key.state.time)?,
        )?;
        #[cfg(target_arch = "wasm32")]
        let next_time = (scene.has_video && mode == crate::VideoMode::Playback)
            .then(|| ebi_core::math::arithmetic("+", time, scene.animation.frame_time(1)?))
            .transpose()?;
        for (&root, element) in state.roots.iter().zip(&state.elements) {
            if scene.has_video && crate::video::contains(element) {
                let layer = &scene.animation.layers[root];
                let layer_elapsed = |t| {
                    let t = layer.cycle.map_or(Ok(t), |cycle| cycle.time(t))?;
                    ebi_core::math::arithmetic("-", t, layer.birth)
                };
                drawing.video = Some(crate::video::SampleTime {
                    elapsed: layer_elapsed(time)?,
                    #[cfg(target_arch = "wasm32")]
                    next_elapsed: next_time.map(layer_elapsed).transpose()?,
                    root,
                    mode,
                });
                drawing.element(&context, element, Reveal::default())?;
                drawing.video = None;
            } else if let Some(layer_key) = Self::layer_key(scene, &key.state, root)? {
                let record_key = RecordKey {
                    state: layer_key,
                    ..key.clone()
                };
                let recording = drawing
                    .renderer
                    .record_element(element, record_key, options, &context)?;
                drawing.work = drawing
                    .work
                    .checked_sub(recording.work)
                    .ok_or("render work budget exceeded")?;
                drawing.commands.push(draw::Command::Replay(recording));
            } else {
                drawing.element(&context, element, Reveal::default())?;
            }
        }
        Ok((options.max_work - drawing.work, drawing.commands))
    }
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
