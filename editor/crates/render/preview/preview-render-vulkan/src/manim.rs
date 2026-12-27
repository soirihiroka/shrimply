use crate::sources::FrameCache;
use ika_video_render::{Buffer, Renderer, Submission};
use shrimply_preview_render_core::ManimFrame;
use std::sync::Arc;

struct Slot {
    id: usize,
    prepared: Arc<shrimply_manim_wgpu::PreparedAnimation>,
    frame: usize,
    output: (Buffer, Submission),
}

#[derive(Default)]
pub(super) struct Cache {
    renderer: Option<shrimply_manim_wgpu::Renderer>,
    slots: FrameCache<uuid::Uuid, Slot>,
    next_slot: usize,
}

impl Cache {
    pub(super) fn begin_frame(&mut self) {
        self.slots.begin_frame();
    }

    pub(super) fn invalidate(&mut self) {
        self.slots.clear();
        if let Some(manim) = &mut self.renderer {
            manim.release_render_surfaces();
            manim.release_gpu_animation_resources();
        }
    }

    pub(super) fn retain_used(&mut self) {
        let renderer = &mut self.renderer;
        self.slots.retain_with(|_, slot, used| {
            if !used && let Some(manim) = renderer {
                manim.remove_target(slot.id);
            }
            used
        });
    }

    pub(super) fn render(
        &mut self,
        gpu: &Renderer,
        frame: &ManimFrame,
    ) -> Result<(Buffer, Submission), String> {
        self.slots.mark(frame.item_id);
        if let Some(slot) = self.slots.map.get(&frame.item_id)
            && Arc::ptr_eq(&slot.prepared, &frame.prepared)
            && slot.frame == frame.frame_index
        {
            return Ok(slot.output.clone());
        }
        let manim = self.renderer.get_or_insert_with(|| {
            shrimply_manim_wgpu::Renderer::from_device(gpu.device().clone(), gpu.queue().clone())
        });
        let descriptor = shrimply_manim_wgpu::Renderer::external_frame_descriptor(&frame.prepared);
        let slot_id = match self.slots.map.get(&frame.item_id) {
            Some(slot) if manim.target_descriptor(slot.id) == Some(descriptor) => slot.id,
            _ => {
                if let Some(old) = self.slots.map.remove(&frame.item_id) {
                    manim.remove_target(old.id);
                }
                let id = self.next_slot;
                self.next_slot = id.checked_add(1).expect("Manim render slot overflow");
                id
            }
        };
        let view = manim.render_texture_view(slot_id, &frame.prepared, frame.frame_index)?;
        let output = gpu.pack_texture_view(&view)?;
        // Submit the pack before Manim can overwrite this target on the same queue.
        // Cached frames share the producer submission even while it is in flight.
        let _ = gpu.flush_frame_encoder();
        self.slots.map.insert(
            frame.item_id,
            Slot {
                id: slot_id,
                prepared: frame.prepared.clone(),
                frame: frame.frame_index,
                output: output.clone(),
            },
        );
        Ok(output)
    }
}
