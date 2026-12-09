use super::*;
use panko::IVec2;
use shrimply_preview_runtime::{
    renderer::Presenter,
    scopes::{Pane, Viewport},
};
use shrimply_project_document::project::ItemAddress;

pub(crate) struct ToolkitPreviewRenderer {
    renderer: VideoRenderer,
    scopes: Option<Presenter>,
    scope_frame: Option<Option<u64>>,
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

    pub(crate) fn scope_needs_render(
        &self,
        frame: Option<&CompositedVideoFrame>,
        target: Option<&ItemAddress>,
    ) -> bool {
        self.scope_frame != Some(scope_address(frame, target))
    }

    pub(crate) fn render_scope(
        &mut self,
        viewport: Viewport,
        frame: Option<&CompositedVideoFrame>,
        target: Option<&ItemAddress>,
        pane: &Pane,
    ) -> Result<(), String> {
        if self.scopes.is_none() {
            self.scopes = Some(shrimply_preview_runtime::renderer::presenter()?);
        }
        self.renderer.render_scope(
            self.scopes
                .as_mut()
                .expect("initialized Qt scopes presenter"),
            viewport,
            frame,
            target,
            pane,
        )?;
        self.scope_frame = Some(scope_address(frame, target));
        Ok(())
    }
}

fn scope_address(
    frame: Option<&CompositedVideoFrame>,
    target: Option<&ItemAddress>,
) -> Option<u64> {
    frame
        .and_then(|frame| frame.scope_source(target))
        .map(|(buffer, _)| buffer.address())
}
