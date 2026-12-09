use super::*;
use panko::IVec2;
use shrimply_preview_runtime::renderer::{Presenter, WaveformMode};
use shrimply_project_document::project::ItemAddress;

pub(crate) struct ToolkitPreviewRenderer {
    renderer: VideoRenderer,
    scopes: Option<Presenter>,
    scope_frame: Option<([u32; 2], WaveformMode, Option<u64>)>,
}

impl ToolkitPreviewRenderer {
    pub(crate) fn new() -> Result<Self, String> {
        Ok(Self {
            renderer: VideoRenderer::new()?,
            scopes: None,
            scope_frame: None,
        })
    }

    pub(crate) fn render(
        &mut self,
        frame: Option<&CompositedVideoFrame>,
        surface: IVec2,
        pixels_per_point: f32,
        appearance: Appearance,
        draw_overlay: impl FnOnce(&shrimply_preview_provider_nori::PreviewCanvas),
    ) -> Result<(), String> {
        self.renderer
            .render(surface, pixels_per_point, frame, appearance, draw_overlay)
    }

    pub(crate) fn destroy(&mut self) {
        if let Some(scopes) = self.scopes.take() {
            scopes.destroy();
        }
        self.renderer.destroy();
    }

    pub(crate) fn render_scope(
        &mut self,
        size: [u32; 2],
        frame: Option<&CompositedVideoFrame>,
        target: Option<&ItemAddress>,
        mode: WaveformMode,
        force: bool,
    ) -> Result<(), String> {
        let source = frame
            .and_then(|frame| frame.scope_source(target))
            .map(|(buffer, _)| buffer.address());
        let key = (size, mode, source);
        if !force && self.scope_frame == Some(key) {
            return Ok(());
        }
        if self.scopes.is_none() {
            self.scopes = Some(shrimply_preview_runtime::renderer::presenter()?);
        }
        self.renderer.render_scope(
            self.scopes
                .as_mut()
                .expect("initialized Qt scopes presenter"),
            size,
            frame,
            target,
            mode,
        )?;
        self.scope_frame = Some(key);
        Ok(())
    }
}
