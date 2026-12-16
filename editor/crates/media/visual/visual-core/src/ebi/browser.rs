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
    project::{CanvasSize, Project, ProjectSources, Time, VideoItem},
    source_events::ClipContext,
};
use std::{
    cell::{OnceCell, RefCell},
    rc::Rc,
    sync::Arc,
};

mod frame;
use shrimply_project_evaluation::signals::SceneSample;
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
    snapshot: OnceCell<Snapshot>,
    scene: OnceCell<Result<Scene, String>>,
}

impl Revision {
    fn prepare(&self, entry: &str, engine: &mut Engine) -> &Snapshot {
        self.snapshot.get_or_init(|| {
            engine.viewport = self.viewport.clone();
            engine.available_duration = Some(self.clip.time_extent().seconds);
            let (prepared, diagnostic) =
                match engine.prepare_json(entry, &self.files, self.clip.parameters()) {
                    Ok(prepared) => {
                        frame::publish(&self.clip, &prepared);
                        (Some(Arc::new(prepared)), None)
                    }
                    Err(error) => (None, Some(error)),
                };
            Snapshot {
                prepared,
                diagnostic,
                preparing: false,
            }
        })
    }
}

#[derive(Default)]
pub struct Preparation {
    revision: Option<Rc<Revision>>,
    engine: Rc<RefCell<Box<Engine>>>,
    awaiting_snapshot: bool,
}

impl Preparation {
    fn update(
        &mut self,
        item: &VideoItem,
        viewport: &Viewport,
        files: &ProjectSources,
        prepare_scene: bool,
    ) -> Result<bool, String> {
        let canvas = CanvasSize {
            width: viewport.width,
            height: viewport.height,
        };
        if let Some(current) = &self.revision
            && current.clip.matches(item, canvas)
            && current.viewport == *viewport
            && Arc::ptr_eq(&current.files.0.text, &files.text)
            && current.files.0.asset_revision == files.asset_revision
            && Arc::ptr_eq(&current.files.0.assets, &files.assets)
        {
            return Ok(false);
        }
        let entry = item
            .project_text_path()
            .ok_or("Ebi source is not embedded in this project")?
            .to_owned();
        let revision = Rc::new(Revision {
            clip: ClipContext::for_item(item, canvas).ok_or("Expected an Ebi clip")?,
            files: BrowserSources(files.clone()),
            viewport: viewport.clone(),
            snapshot: OnceCell::new(),
            scene: OnceCell::new(),
        });
        let pending = Rc::downgrade(&revision);
        self.revision = Some(revision);
        let engine = self.engine.clone();
        wasm_bindgen_futures::spawn_local(async move {
            // Superseded revisions never publish events or replace the current scene.
            let Some(revision) = pending.upgrade() else {
                return;
            };
            let state = revision.prepare(&entry, &mut engine.borrow_mut());
            if prepare_scene && let Some(prepared) = &state.prepared {
                let _ = revision.scene.set(frame::prepare_scene(prepared, canvas));
            }
            shrimply_resource_pipeline::process::notify_change();
        });
        Ok(true)
    }

    pub fn poll(&mut self) -> bool {
        if self.awaiting_snapshot
            && self
                .revision
                .as_ref()
                .is_some_and(|revision| revision.snapshot.get().is_some())
        {
            self.awaiting_snapshot = false;
            return true;
        }
        false
    }

    pub fn snapshot(
        &mut self,
        item: &VideoItem,
        viewport: Viewport,
        files: &ProjectSources,
    ) -> Result<Snapshot, String> {
        self.update(item, &viewport, files, false)?;
        let revision = self.revision.as_ref().expect("Ebi revision");
        let state = revision.snapshot.get();
        self.awaiting_snapshot = state.is_none();
        Ok(state.cloned().unwrap_or(Snapshot {
            prepared: None,
            diagnostic: None,
            preparing: true,
        }))
    }
}

#[derive(Default)]
pub struct Source {
    preparation: Preparation,
    renderer: Renderer,
    output: Option<wgpu::TextureView>,
    inspection: Option<(Arc<inspection::FrameSource>, Arc<Recording>)>,
    pub placement: panko::Mat3,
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

    pub fn elements(&self) -> Option<(Arc<inspection::FrameSource>, inspection::ElementTree)> {
        let (source, recording) = self.inspection.as_ref()?;
        Some((
            source.clone(),
            inspection::ElementTree {
                recording: recording.clone(),
                transform: self.placement,
            },
        ))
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
        SceneSample { position, inputs }: SceneSample,
        mode: VideoMode,
    ) -> Result<(), String> {
        self.pending = false;
        let size = project.canvas_size;
        let viewport = reflection::viewport(size.width, size.height, project.fps);
        if self
            .preparation
            .update(item, &viewport, &project.project_sources(), true)?
        {
            self.renderer.clear_cache();
            *self.decoder_mut() = ika::video::BrowserDecoder::for_scene();
            self.renderer
                .set_video_webgpu(gpu.device().clone(), gpu.queue().clone(), true);
        }
        let revision = self.preparation.revision.as_ref().expect("Ebi revision");
        let Some(state) = revision.snapshot.get() else {
            self.pending = true;
            return Ok(());
        };
        if let Some(error) = &state.diagnostic {
            // The inspector displays the diagnostic. Keep the last good frame
            // while the author edits and never encode that frame in its place.
            return if mode == VideoMode::Export || self.view().is_none() {
                Err(error.to_string())
            } else {
                Ok(())
            };
        }
        let prepared = state.prepared.clone().ok_or("Ebi scene is unavailable")?;
        let Some(time) = frame::sample_time(item, position, &prepared) else {
            self.visible = false;
            self.inspection = None;
            return Ok(());
        };
        let scene = revision
            .scene
            .get()
            .expect("prepared Ebi scene")
            .as_ref()
            .map_err(Clone::clone)?;
        let recording = frame::record(&mut self.renderer, scene, time, mode, &prepared, &inputs)?;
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
