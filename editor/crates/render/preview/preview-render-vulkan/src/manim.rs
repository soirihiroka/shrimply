use super::Compositor;
use ika_video_render::Buffer;
use shrimply_preview_render_core::ManimFrame;
use std::sync::Arc;

pub(super) struct Slot {
    pub id: usize,
    prepared: Arc<shrimply_manim_wgpu::PreparedAnimation>,
    frame: usize,
    buffer: Buffer,
}

impl Compositor {
    pub(super) fn manim_frame(&mut self, frame: &ManimFrame) -> Result<Buffer, String> {
        self.used_manim.insert(frame.item_id);
        let result = self.render_manim_inner(frame);
        self.manim_updates
            .push(frame.source.error(result.as_ref().err().cloned()));
        result
    }

    fn render_manim_inner(&mut self, frame: &ManimFrame) -> Result<Buffer, String> {
        if let Some(slot) = self.manim_slots.get(&frame.item_id)
            && Arc::ptr_eq(&slot.prepared, &frame.prepared)
            && slot.frame == frame.frame_index
        {
            return Ok(slot.buffer.clone());
        }
        let manim = self.manim.get_or_insert_with(|| {
            shrimply_manim_wgpu::Renderer::from_device(
                self.renderer.device().clone(),
                self.renderer.queue().clone(),
            )
        });
        let descriptor = shrimply_manim_wgpu::Renderer::external_frame_descriptor(&frame.prepared);
        let slot_id = match self.manim_slots.get(&frame.item_id) {
            Some(slot) if manim.target_descriptor(slot.id) == Some(descriptor) => slot.id,
            _ => {
                if let Some(old) = self.manim_slots.remove(&frame.item_id) {
                    manim.remove_target(old.id);
                }
                let id = self.next_manim_slot;
                self.next_manim_slot = id.checked_add(1).expect("Manim render slot overflow");
                id
            }
        };
        let view = manim.render_texture_view(slot_id, &frame.prepared, frame.frame_index)?;
        let (buffer, submission) = self.renderer.pack_texture_view(&view)?;
        submission.wait()?;
        self.manim_slots.insert(
            frame.item_id,
            Slot {
                id: slot_id,
                prepared: frame.prepared.clone(),
                frame: frame.frame_index,
                buffer: buffer.clone(),
            },
        );
        Ok(buffer)
    }
}
