//! Reuse held element snapshots and drawing commands independently of moving siblings.
use crate::{
    FrameState, Options, RecordKey, Recording, Renderer, Scene, StateKey, draw, state_bytes,
};
use ebi_core::{Element, Reveal, Value, math::to_f64};
use std::sync::Arc;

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
    ) -> Result<(Vec<Element>, Vec<usize>, usize), String> {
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
        let trace = std::env::var_os("SHRIMPLY_BENCH_TRACE").is_some();
        let t0 = web_time::Instant::now();
        let mut t_resolve = 0u128;
        let mut t_charge = 0u128;
        let mut pending_cnt = 0usize;
        let mut roots = Vec::new();
        let elements = scene.animation.layout_for_render(
            key.time,
            [options.logical_width, options.logical_height],
            key.shader_images,
            |element, time| {
                let pending = ebi_data::requires_resolution(element);
                let tr = trace.then(web_time::Instant::now);
                ebi_data::resolve_pending(element, time)?;
                if let Some(tr) = tr {
                    t_resolve += tr.elapsed().as_micros();
                }
                if pending {
                    pending_cnt += 1;
                    let tc = trace.then(web_time::Instant::now);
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
                    if let Some(tc) = tc {
                        t_charge += tc.elapsed().as_micros();
                    }
                }
                Ok(())
            },
            |root, _| {
                roots.push(root);
                cached[root].as_ref().map(|state| state.elements[0].clone())
            },
        )?;
        let t_layout = t0.elapsed().as_micros();
        let tb0 = web_time::Instant::now();
        let mut total_bytes =
            (elements.capacity() - elements.len()) * std::mem::size_of::<Element>();
        let mut computed_layers = 0usize;
        for (&root, element) in roots.iter().zip(&elements) {
            if let Some(hit) = &cached[root] {
                total_bytes = total_bytes.saturating_add(hit.bytes);
                continue;
            }
            computed_layers += 1;
            self.layers_computed += 1;
            let bytes = state_bytes(std::slice::from_ref(element), limits.max_depth)?;
            total_bytes = total_bytes.saturating_add(bytes);
            if let Some(key) = keys[root].take() {
                self.states.insert(
                    key,
                    Arc::new(FrameState {
                        elements: vec![element.clone()],
                        roots: vec![root],
                        bytes,
                        compute_micros: 0,
                    }),
                    bytes,
                );
            }
        }
        if trace {
            let t_bytes = tb0.elapsed().as_micros();
            if t_layout + t_bytes >= 500 {
                eprintln!(
                    "[layout] total={}us layout={}us resolve={}us charge={}us bytes={}us pending={} computed={}/{}",
                    t_layout + t_bytes,
                    t_layout,
                    t_resolve,
                    t_charge,
                    t_bytes,
                    pending_cnt,
                    computed_layers,
                    roots.len(),
                );
            }
        }
        Ok((elements, roots, total_bytes))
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
        let recording = Arc::new(self.record_with(options, false, |drawing| {
            drawing.element(context, element, Reveal::default())
        })?);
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
        let bounds = crate::geometry::rect_size([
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
                drawing.charge(recording.work)?;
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
