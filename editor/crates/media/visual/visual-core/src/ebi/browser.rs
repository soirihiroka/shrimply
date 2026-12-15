//! Project-owned Ebi sources use the same recording and clock as the native source.
//! The browser observes document snapshots instead of filesystem changes.
pub use ebi_core::Viewport;
use ebi_runtime::{
    ebi_lang::{Engine, Prepared},
    ebi_render::{Options, Recording, Renderer, Scene, VideoMode, wgpu},
};
use ika::gpu::scene::GpuRenderer;
use shrimply_media_import::BrowserSources;
use shrimply_project_document::{
    project::{
        CanvasSize, Project, ProjectSources, Time, VideoItem, generated_source_time_with_extent,
    },
    source_events::ClipContext,
};
use std::sync::Arc;

mod frame;
pub mod inspection;
pub mod reflection;

#[derive(Clone)]
pub struct Snapshot {
    pub prepared: Option<Arc<Prepared>>,
    pub diagnostic: Option<ebi_core::Diagnostic>,
    pub preparing: bool,
}

struct Revision {
    clip: ClipContext,
    files: BrowserSources,
    viewport: Viewport,
    snapshot: Snapshot,
}

#[derive(Default)]
pub struct Preparation {
    revision: Option<Revision>,
    engine: Option<Box<Engine>>,
}

impl Preparation {
    pub fn snapshot(
        &mut self,
        item: &VideoItem,
        viewport: Viewport,
        files: &ProjectSources,
    ) -> Result<Snapshot, String> {
        let canvas = CanvasSize {
            width: viewport.width,
            height: viewport.height,
        };
        if let Some(current) = &self.revision
            && current.clip.matches(item, canvas)
            && current.viewport == viewport
            && Arc::ptr_eq(&current.files.0.text, &files.text)
            && current.files.0.asset_revision == files.asset_revision
            && Arc::ptr_eq(&current.files.0.assets, &files.assets)
        {
            return Ok(current.snapshot.clone());
        }
        let entry = item
            .project_text_path()
            .ok_or("Ebi source is not embedded in this project")?;
        let clip = ClipContext::for_item(item, canvas).ok_or("Expected an Ebi clip")?;
        let files = BrowserSources(files.clone());
        let engine = self.engine.get_or_insert_with(Default::default);
        engine.viewport = viewport.clone();
        engine.available_duration = Some(clip.time_extent().seconds);
        let (prepared, diagnostic) = match engine.prepare_json(entry, &files, clip.parameters()) {
            Ok(prepared) => {
                frame::publish(&clip, &prepared);
                (Some(Arc::new(prepared)), None)
            }
            Err(error) => (None, Some(error)),
        };
        let snapshot = Snapshot {
            prepared,
            diagnostic,
            preparing: false,
        };
        self.revision = Some(Revision {
            clip,
            files,
            viewport,
            snapshot: snapshot.clone(),
        });
        Ok(snapshot)
    }
}

#[derive(Default)]
pub struct Source {
    preparation: Preparation,
    renderer: Renderer,
    scene: Option<(String, CanvasSize, Arc<Scene>, bool)>,
    output: Option<wgpu::TextureView>,
    inspection: Option<(Arc<inspection::FrameSource>, Arc<Recording>)>,
    pending: bool,
    visible: bool,
}

impl Drop for Source {
    fn drop(&mut self) {
        if let Some(view) = &self.output {
            view.texture().destroy();
        }
    }
}

impl Source {
    pub fn decoder(&self) -> &ika::video::BrowserDecoder {
        self.renderer.video_decoder()
    }

    pub fn decoder_mut(&mut self) -> &mut ika::video::BrowserDecoder {
        self.renderer.video_decoder_mut()
    }

    pub fn elements(
        &self,
    ) -> Option<(
        Arc<inspection::FrameSource>,
        Arc<[inspection::RenderedElement]>,
    )> {
        let (source, recording) = self.inspection.as_ref()?;
        Some((source.clone(), recording.element_tree()))
    }

    pub fn pending(&self) -> bool {
        self.pending
    }

    pub fn view(&self) -> Option<&wgpu::TextureView> {
        self.output.as_ref().filter(|_| self.visible)
    }

    pub fn render(
        &mut self,
        gpu: &mut GpuRenderer,
        project: &Project,
        item: &VideoItem,
        position: Time,
        mode: VideoMode,
    ) -> Result<(), String> {
        self.pending = false;
        let size = project.canvas_size;
        let viewport = reflection::viewport(size.width, size.height, project.fps);
        let state =
            self.preparation
                .snapshot(item, viewport.clone(), &project.project_sources())?;
        if let Some(error) = state.diagnostic {
            // The inspector displays the diagnostic. Keep the last good frame
            // while the author edits and never encode that frame in its place.
            return if mode == VideoMode::Export {
                Err(error.to_string())
            } else {
                Ok(())
            };
        }
        let prepared = state.prepared.ok_or("Ebi scene is unavailable")?;
        let Some(time) = frame::sample_time(item, position, &prepared) else {
            self.visible = false;
            self.inspection = None;
            return Ok(());
        };
        if self.scene.is_none() {
            *self.decoder_mut() = ika::video::BrowserDecoder::for_scene();
            self.renderer
                .set_video_webgpu(gpu.device().clone(), gpu.queue().clone(), true);
        }
        let recording = self.record_frame(&prepared, time, None, size, mode)?;
        self.pending = if mode != VideoMode::Playback {
            self.renderer.video_pending()
        } else {
            self.renderer.video_missing_frame()
        };
        if self.pending {
            return Ok(());
        }
        let dimensions = [recording.width, recording.height];
        if self.output.as_ref().is_none_or(|view| {
            let texture = view.texture();
            [texture.width(), texture.height()] != dimensions || texture.format() != gpu.format()
        }) {
            if let Some(old) = self.output.take() {
                old.texture().destroy();
            }
            self.output = Some(
                ika::gpu::texture_2d(
                    gpu.device(),
                    "Ebi scene",
                    dimensions,
                    gpu.format(),
                    1,
                    wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                )
                .create_view(&Default::default()),
            );
        }
        recording.render_on(gpu, self.output.as_ref().unwrap())?;
        if mode != VideoMode::Export {
            self.inspection = Some((
                inspection::FrameSource::new(item, prepared, time, viewport),
                recording,
            ));
        }
        self.visible = true;
        Ok(())
    }
}
