use super::Compositor;
use crate::gpu_compositor::{ExternalMasks, RasterLayer, materialize_morph_endpoint};
use ika_video_render::{OpticalFlow, Submission};
use shrimply_preview_render_core::RasterMorph;

pub(super) struct Cached {
    source: RasterLayer,
    target: RasterLayer,
    flow: OpticalFlow,
}

impl Compositor {
    pub(super) fn raster_morph(
        &mut self,
        morph: &RasterMorph,
        size: (u32, u32),
        masks: &ExternalMasks,
        submissions: &mut Vec<Submission>,
    ) -> Result<Vec<RasterLayer>, String> {
        let cached = match self.morphs.remove(&morph.key) {
            Some(cached) => cached,
            None => {
                let source =
                    materialize_morph_endpoint(self, &morph.outgoing, size, masks, submissions)?;
                let target =
                    materialize_morph_endpoint(self, &morph.incoming, size, masks, submissions)?;
                let flow = self.renderer.optical_flow(
                    source.1.clone(),
                    target.1.clone(),
                    size,
                    submissions,
                )?;
                Cached {
                    source,
                    target,
                    flow,
                }
            }
        };
        let progress = morph.progress.clamp(0.0, 1.0);
        let (source, submission) = self.renderer.mesh_flow_buffer(
            cached.source.1.clone(),
            size,
            cached.flow.grid,
            cached.flow.forward.clone(),
            -progress,
        )?;
        submissions.push(submission);
        let (target, submission) = self.renderer.mesh_flow_buffer(
            cached.target.1.clone(),
            size,
            cached.flow.grid,
            cached.flow.backward.clone(),
            -(1.0 - progress),
        )?;
        submissions.push(submission);
        let source_parameters = cached.source.0;
        let mut target_parameters = cached.target.0;
        target_parameters.opacity *= progress;
        if morph.cacheable {
            self.used_morphs.insert(morph.key.clone());
            self.morphs.insert(morph.key.clone(), cached);
        }
        Ok(vec![
            (source_parameters, source),
            (target_parameters, target),
        ])
    }
}
