use super::*;
use ebi_runtime::ebi_render::inochi2d::Simulation;
use panko_core::Fraction;
use shrimply_affine_l1_stabilization::video::VideoChunk;
use shrimply_compute_client::{
    CancellationToken,
    face::{self, Channels},
};
use shrimply_project_document::project::video_source_time_at;
use shrimply_project_evaluation::{
    TransformExpressionCache, VisualEvaluation, resolve, resolve_bool,
};
use shrimply_resource_pipeline::process::ProcessContext;
use std::path::Path;

const LOCAL_SERVER: &str = "http://127.0.0.1:27487";
const BATCH: usize = 16;
const PROXY_EDGE: u32 = 768;

pub(super) struct Capture {
    pub cache_key: Option<String>,
    pub item: VideoItem,
    pub video: AssetSnapshot,
    pub model: AssetSnapshot,
    pub project: Project,
    pub settings: Inochi2DModifier,
    pub frames: Arc<Mutex<Frames>>,
    pub wake: Option<SourceWake>,
}

impl Capture {
    pub fn run(self, ctx: &ProcessContext) -> Result<(), String> {
        static MODELS: ebi_core::cache::SharedCache<String, Puppet> =
            ebi_core::cache::SharedCache::new(512 << 20, 8);
        let model = MODELS.get_or_try_insert_with(self.model.cache_key(), || {
            let puppet = Puppet::load(&self.model.read_bounded(512 << 20)?)?;
            let bytes = puppet.bytes;
            Ok::<_, String>((Arc::new(puppet), bytes))
        })?;
        let mapping = math::Mapping::new(&model)?;
        self.frames.lock().expect("capture frames").model = Some(model.clone());
        if let Some(wake) = &self.wake {
            wake()
        }
        let total = self
            .item
            .end
            .signed_sub(self.item.start)
            .as_frame_ceil(self.project.fps);
        let cache = shrimply_path_core::project_cache_directory()
            .join("face-478-v2")
            .join(format!("{}-{}", self.video.cache_key(), self.item.track_id));
        std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
        let poses = self
            .cache_key
            .map(|key| cache.join(format!("poses-v1-{key}")));
        if let Some(path) = &poses
            && let Ok(data) = std::fs::read(path)
            && let Ok(saved) = serde_json::from_slice::<Vec<Arc<Pose>>>(&data)
            && saved.len() as u64 == total
            && saved.iter().all(|p| p.len() == model.parameters.len())
        {
            self.frames.lock().expect("capture frames").poses = saved;
            return Ok(());
        }
        let server = if self.settings.server.is_empty() {
            LOCAL_SERVER
        } else {
            &self.settings.server
        };
        let mut expressions = TransformExpressionCache::default();
        let mut video = VideoChunk::whole(&self.video, self.item.track_id)?;
        let rate = Fraction::new(
            u64::from(video.frame_rate_numerator),
            u64::from(video.frame_rate_denominator),
        );
        let mut previous = model.defaults();
        let mut simulation = Simulation::default();
        let dt = 1. / panko_core::fraction_as_f64(self.project.fps) as f32;
        let mut detected = false;
        for first in (0..total).step_by(BATCH) {
            if ctx.is_cancelled() {
                return Ok(());
            }
            let mut times = Vec::new();
            let mut indices = Vec::new();
            for frame in first..total.min(first + BATCH as u64) {
                let offset = panko_core::time_from_frame(frame, self.project.fps)
                    .ok_or("Invalid capture rate")?;
                let at = self.item.start.saturating_add(offset);
                let source =
                    video_source_time_at(&self.item, at).ok_or("Capture frame outside video")?;
                times.push(at);
                indices.push(source.as_frame(rate));
            }
            let path = cache.join(ebi_core::digest_json(&indices)?);
            let faces = batch(&path, &mut video, &indices, server, ctx)?;
            let mut solved = Vec::with_capacity(times.len());
            for (face, at) in faces.into_iter().zip(times) {
                detected |= face.is_some();
                let evaluation = VisualEvaluation::for_item(&self.project, &self.item, at);
                previous = mapping.pose(
                    &model,
                    face,
                    &previous,
                    resolve(&self.settings.strength, &evaluation, &mut expressions).clamp(0., 2.),
                );
                let mut pose = previous.clone();
                let enabled = resolve_bool(&self.settings.physics, &evaluation, &mut expressions);
                simulation.step(&model, &mut pose, dt, |_| enabled);
                solved.push(Arc::new(pose));
            }
            let completed = first + indices.len() as u64;
            if completed == total && !detected {
                return Err("No face was detected in this clip".into());
            }
            self.frames
                .lock()
                .expect("capture frames")
                .poses
                .extend(solved);
            ctx.set_progress("Inochi2D face capture", completed, total);
            if let Some(wake) = &self.wake {
                wake()
            }
        }
        if let Some(path) = poses
            && !ctx.is_cancelled()
        {
            let solved = self.frames.lock().expect("capture frames").poses.clone();
            save(&path, &solved)?;
        }
        Ok(())
    }
}

fn batch(
    path: &Path,
    video: &mut VideoChunk,
    indices: &[u64],
    server: &str,
    ctx: &ProcessContext,
) -> Result<Vec<Option<Channels>>, String> {
    if let Ok(data) = std::fs::read(path)
        && let Ok(frames) = serde_json::from_slice::<Vec<Option<Channels>>>(&data)
        && frames.len() == indices.len()
    {
        return Ok(frames);
    }
    if server != LOCAL_SERVER
        && !SERVERS
            .read()
            .expect("capture servers")
            .iter()
            .any(|s| s == server)
    {
        return Err("Select a configured Inochi2D capture server".into());
    }
    let mut images = Vec::with_capacity(indices.len());
    for &frame in indices {
        if ctx.is_cancelled() {
            return Err("Capture cancelled".into());
        }
        let image = video
            .read_at(frame)?
            .ok_or_else(|| format!("No video frame {frame}"))?;
        let size = [image.width as u32, image.height as u32];
        let edge = size[0].max(size[1]);
        let target = size.map(|d| (d * edge.min(PROXY_EDGE) / edge).max(1));
        let raster = ika::image::Raster::from_rgba8(size, image.data)?.resize_linear(target)?;
        images.push(ika::image::codecs::encode_opaque_jpeg(
            target,
            &raster.rgba8()?,
            90,
        )?);
    }
    let cancel = CancellationToken::new(server)?;
    let frames = shrimply_rpc::block_on(face::capture(server, &images, &cancel))
        .map_err(|e| e.to_string())??;
    save(path, &frames)?;
    Ok(frames)
}

fn save(path: &Path, data: &impl serde::Serialize) -> Result<(), String> {
    use std::io::{BufWriter, Write};
    let file =
        tempfile::NamedTempFile::new_in(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let mut writer = BufWriter::new(file.as_file());
    serde_json::to_writer(&mut writer, data).map_err(|e| e.to_string())?;
    writer.flush().map_err(|e| e.to_string())?;
    drop(writer);
    file.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
