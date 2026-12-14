use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, atomic::AtomicBool};

use hashbrown::HashMap;
use num_traits::ToPrimitive;
use panko::{DQuat, DVec3, Quat, Vec3};
use panko_core::{Fraction, fraction_ceil_i64};
use panko_geometry::{
    InterpolatedCameraMotion, NormalizedCameraPose, interpolate_camera_motion,
    relative_camera_poses, vertical_fov_degrees_from_focal_length,
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use shrimply_3dgs_core::{
    COLMAP_TRACKING_MODEL, ColmapCameraModel, ColmapQuality, Projection, TrackingCameraSource,
};
use shrimply_project_document::project::{
    CanvasSize, ItemAddress, Project, Time, TrackAddress, VideoItem, fraction_denominator,
    fraction_numerator,
};
use shrimply_resource_pipeline::{
    CancelToken,
    analysis::{AnalysisRegistry, RunId, Transition},
};
use uuid::Uuid;

use crate::modifier_input::{display_compute_error, open_cache_db, rgba_byte_len};

const CACHE_VERSION: i64 = 6;
const MIN_VERTICAL_FOV_DEGREES: f64 = 1.0;
const MAX_PERSPECTIVE_FOV_DEGREES: f64 = 179.0;
const MAX_FISHEYE_FOV_DEGREES: f64 = 360.0;
const TRACKING_JPEG_QUALITY: u8 = 95;
const ANALYSIS_CANCELLED: &str = "camera analysis cancelled";
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS camera_analyses_v6 (
    camera_item_id TEXT PRIMARY KEY,
    source_track_id TEXT NOT NULL,
    settings_json TEXT NOT NULL,
    cache_version INTEGER NOT NULL,
    samples_json TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);";

#[derive(Clone, Debug, PartialEq)]
pub enum AnalysisStatus {
    NotAnalyzed,
    OutOfDate,
    Queued,
    Loading,
    Analyzing {
        message: String,
        completed_frames: u64,
        total_frames: u64,
    },
    Cancelling,
    Cancelled,
    Ready {
        sample_count: usize,
    },
    Failed {
        error: String,
    },
    MissingSourceTrack,
    EmptySourceTrack,
}

#[derive(Clone, Copy, Debug)]
pub struct ReconstructedCameraSample {
    pub position: Vec3,
    pub rotation: Quat,
    pub projection: Projection,
    pub vertical_fov_degrees: f32,
}

pub trait AnalysisFrameRenderer {
    fn render_jpeg(
        &mut self,
        project: &Project,
        position: Time,
        track: &TrackAddress,
        cancelled: &AtomicBool,
    ) -> Result<Option<Vec<u8>>, String>;
}

pub type AnalysisFrameRendererFactory = fn() -> Result<Box<dyn AnalysisFrameRenderer>, String>;

/// Encodes an unpremultiplied RGBA frame for camera tracking, composited on black.
/// Fully transparent frames have no tracking content and return None.
pub fn encode_tracking_frame(
    rgba: &[u8],
    size: CanvasSize,
    stride: usize,
) -> Result<Option<Vec<u8>>, String> {
    let [width, height] = [size.width, size.height];
    let row_bytes = (width as usize)
        .checked_mul(4)
        .ok_or("tracking frame row is too large")?;
    let byte_count = stride
        .checked_mul(height as usize)
        .ok_or("tracking frame is too large")?;
    if width == 0
        || height == 0
        || width > i32::MAX as u32
        || height > i32::MAX as u32
        || stride < row_bytes
        || rgba.len() < byte_count
    {
        return Err("invalid tracking RGBA frame dimensions or stride".into());
    }
    let packed_len = rgba_byte_len(width, height)?;
    let mut packed = Vec::with_capacity(packed_len);
    let mut visible = false;
    for row in rgba[..byte_count].chunks_exact(stride) {
        for &[r, g, b, a] in row[..row_bytes].as_chunks::<4>().0 {
            visible |= a != 0;
            let alpha = u16::from(a);
            packed.extend_from_slice(&[
                (u16::from(r) * alpha / 255) as u8,
                (u16::from(g) * alpha / 255) as u8,
                (u16::from(b) * alpha / 255) as u8,
                255,
            ]);
        }
    }
    if !visible {
        return Ok(None);
    }
    ika::image::codecs::encode_opaque_jpeg([width, height], &packed, TRACKING_JPEG_QUALITY)
        .map(Some)
        .map_err(|e| format!("Encode 3D tracking JPEG: {e}"))
}

#[derive(Clone)]
struct TrackSample {
    time: Time,
    pose: NormalizedCameraPose,
    projection: Projection,
    vertical_fov_degrees: f64,
}

#[derive(Serialize, Deserialize)]
struct StoredSample {
    t: [i64; 2],
    p: [f64; 3],
    r: [f64; 4],
    proj: String,
    fov: f64,
}

#[derive(Clone)]
struct CachedTrack {
    source: TrackingCameraSource,
    cache_version: i64,
    samples: Vec<TrackSample>,
}

impl CachedTrack {
    fn matches(&self, source: &TrackingCameraSource) -> bool {
        self.source == *source && self.cache_version == CACHE_VERSION
    }
}

struct JobMeta {
    source: TrackingCameraSource,
    compute_cancellation: shrimply_compute_client::CancellationToken,
}

struct TrackStore {
    tracks: HashMap<Uuid, CachedTrack>,
    database_error: Option<String>,
}

static JOBS: LazyLock<AnalysisRegistry<Uuid, AnalysisStatus, JobMeta>> =
    LazyLock::new(AnalysisRegistry::new);
static TRACKS: OnceLock<Mutex<TrackStore>> = OnceLock::new();

fn lock_tracks() -> MutexGuard<'static, TrackStore> {
    TRACKS
        .get_or_init(|| {
            let (tracks, database_error) = match load_database() {
                Ok(tracks) => (tracks, None),
                Err(error) => (HashMap::new(), Some(error)),
            };
            Mutex::new(TrackStore {
                tracks,
                database_error,
            })
        })
        .lock()
        .expect("camera reconstruction state poisoned")
}

pub fn analyze(
    project: Project,
    camera_address: ItemAddress,
    source: TrackingCameraSource,
    server_url: String,
    renderer_factory: AnalysisFrameRendererFactory,
) {
    let camera_item_id = camera_address.item_id();
    let compute_cancellation = match shrimply_compute_client::CancellationToken::new(&server_url) {
        Ok(c) => c,
        Err(error) => {
            tracing::error!(%error, "could not prepare managed 3D tracking job");
            return;
        }
    };
    let analysis_id = compute_cancellation.job_id();
    let Some((run_id, cancellation)) = JOBS.try_start(
        camera_item_id,
        AnalysisStatus::Analyzing {
            message: "Preparing frames…".into(),
            completed_frames: 0,
            total_frames: 0,
        },
        JobMeta {
            source: source.clone(),
            compute_cancellation: compute_cancellation.clone(),
        },
    ) else {
        return;
    };
    let spawn = std::thread::Builder::new()
        .name(format!("camera-reconstruction-{analysis_id}"))
        .spawn(move || {
            let result = run_analysis(
                project,
                &camera_address,
                &source,
                &server_url,
                run_id,
                &cancellation,
                &compute_cancellation,
                renderer_factory,
            );
            let final_status = if cancellation.is_cancelled() {
                AnalysisStatus::Cancelled
            } else {
                match result {
                    Ok(track) => {
                        let sample_count = track.samples.len();
                        match store_track(camera_item_id, &track) {
                            Ok(()) => {
                                let mut store = lock_tracks();
                                store.database_error = None;
                                store.tracks.insert(camera_item_id, track);
                                AnalysisStatus::Ready { sample_count }
                            }
                            Err(error) => {
                                tracing::error!(%camera_item_id, source_track_id = %source.track_id, error, "could not store camera reconstruction");
                                AnalysisStatus::Failed { error }
                            }
                        }
                    }
                    Err(error) => {
                        tracing::error!(%camera_item_id, source_track_id = %source.track_id, error, "camera reconstruction failed");
                        AnalysisStatus::Failed {
                            error: display_compute_error(error),
                        }
                    }
                }
            };
            JOBS.finish(&camera_item_id, run_id, |current| {
                let status = if matches!(final_status, AnalysisStatus::Ready { .. })
                    || !current.cancel.is_cancelled()
                {
                    final_status
                } else {
                    AnalysisStatus::Cancelled
                };
                Some((status, current.meta))
            });
        });
    if let Err(error) = spawn {
        JOBS.finish(&camera_item_id, run_id, |job| {
            Some((
                AnalysisStatus::Failed {
                    error: format!("could not start camera analysis: {error}"),
                },
                job.meta,
            ))
        });
    }
}

pub(crate) fn cancel_all() {
    for c in JOBS.cancel_where(|_, job| Some(job.meta.compute_cancellation.clone())) {
        c.cancel();
    }
}

pub fn cancel(camera_item_id: Uuid, source: &TrackingCameraSource) {
    let Some(c) = JOBS.transition_active(&camera_item_id, |job| {
        if job.meta.source != *source
            || !matches!(
                job.status,
                AnalysisStatus::Queued | AnalysisStatus::Loading | AnalysisStatus::Analyzing { .. }
            )
        {
            return None;
        }
        job.cancel.cancel();
        let transition = if matches!(job.status, AnalysisStatus::Queued) {
            Transition::Finish(AnalysisStatus::Cancelled)
        } else {
            Transition::Keep(AnalysisStatus::Cancelling)
        };
        Some((transition, job.meta.compute_cancellation.clone()))
    }) else {
        return;
    };
    c.cancel();
}

pub fn status(camera_item_id: Uuid, source: &TrackingCameraSource) -> AnalysisStatus {
    if let Some(status) = JOBS.status_where(&camera_item_id, |meta| meta.source == *source) {
        return status;
    }
    let state = lock_tracks();
    if let Some(track) = state.tracks.get(&camera_item_id) {
        if track.matches(source) {
            return AnalysisStatus::Ready {
                sample_count: track.samples.len(),
            };
        }
        return AnalysisStatus::OutOfDate;
    }
    if let Some(error) = &state.database_error {
        return AnalysisStatus::Failed {
            error: error.clone(),
        };
    }
    AnalysisStatus::NotAnalyzed
}

pub fn has_matching_cache(camera_item_id: Uuid, source: &TrackingCameraSource) -> bool {
    lock_tracks()
        .tracks
        .get(&camera_item_id)
        .is_some_and(|track| track.matches(source))
}

pub fn sample(
    camera_item_id: Uuid,
    source: &TrackingCameraSource,
    local_time: Time,
) -> Option<ReconstructedCameraSample> {
    let state = lock_tracks();
    let track = state.tracks.get(&camera_item_id)?;
    if !track.matches(source) {
        return None;
    }
    let first = track.samples.first()?;
    let last = track.samples.last()?;
    let (motion, projection) = if local_time <= first.time {
        (motion(first), first.projection)
    } else if local_time >= last.time {
        (motion(last), last.projection)
    } else {
        let after_idx = track.samples.partition_point(|s| s.time < local_time);
        let before = &track.samples[after_idx - 1];
        let after = &track.samples[after_idx];
        let progress = ((local_time.seconds - before.time.seconds)
            / (after.time.seconds - before.time.seconds))
            .to_f64()
            .unwrap_or(0.0);
        let proj = if after.time == local_time {
            after.projection
        } else {
            before.projection
        };
        (
            interpolate_camera_motion(motion(before), motion(after), progress),
            proj,
        )
    };
    Some(ReconstructedCameraSample {
        position: motion.position.as_vec3(),
        rotation: motion.rotation.as_quat().normalize(),
        projection,
        vertical_fov_degrees: motion.vertical_fov_degrees as f32,
    })
}

pub(crate) fn apply_for_visual(
    project: &Project,
    item: &VideoItem,
    sequence_path: &[Uuid],
    track_id: Uuid,
    position: Time,
    camera_position: &mut Vec3,
    camera_rotation_degrees: &mut Vec3,
    projection: &mut Projection,
    vertical_fov_degrees: &mut f32,
) -> Result<(), String> {
    let Some(source) = item.tracking_camera_source() else {
        return Ok(());
    };
    if source.track_id == track_id {
        return Err("a 3D item cannot track its own visual track".into());
    }
    if !project
        .video_tracks_for_path(sequence_path)
        .into_iter()
        .flatten()
        .any(|track| track.id == source.track_id)
    {
        return Err("tracked camera source visual track is missing".into());
    }
    let local_time = position
        .signed_sub(item.start)
        .saturating_add(item.animation_time_offset);
    let camera = sample(item.id, source, local_time)
        .ok_or("tracked camera analysis is unavailable or out of date")?;
    let (pos, rot) = panko_geometry::apply_reconstructed_camera_motion(
        camera.position,
        camera.rotation,
        *camera_position,
        *camera_rotation_degrees,
    );
    *camera_position = pos;
    *camera_rotation_degrees =
        shrimply_transform_3d::rotation_degrees(rot, shrimply_transform_3d::RotationOrder::Xyz);
    *projection = camera.projection;
    *vertical_fov_degrees = camera.vertical_fov_degrees;
    Ok(())
}

fn motion(sample: &TrackSample) -> InterpolatedCameraMotion {
    InterpolatedCameraMotion {
        position: sample.pose.position,
        rotation: sample.pose.rotation,
        vertical_fov_degrees: sample.vertical_fov_degrees,
    }
}

fn frame_time(start: Time, index: u64, fps: u32) -> Result<Time, String> {
    let numerator = i64::try_from(index).map_err(|_| "3D tracking frame index is too large")?;
    Ok(start.saturating_add(Time::from_fraction(numerator, i64::from(fps))))
}

fn parse_projection(s: &str) -> Result<Projection, String> {
    match s {
        "perspective" => Ok(Projection::Perspective),
        "fisheye" => Ok(Projection::Fisheye),
        "equirectangular" => Ok(Projection::Equirectangular),
        _ => Err("invalid camera projection".into()),
    }
}

fn set_progress(
    id: Uuid,
    run_id: RunId,
    message: String,
    completed_frames: u64,
    total_frames: u64,
) {
    JOBS.update_active(&id, run_id, |current| {
        if !current.cancel.is_cancelled() {
            current.status = if message.starts_with("Loading ") {
                AnalysisStatus::Loading
            } else {
                AnalysisStatus::Analyzing {
                    message,
                    completed_frames,
                    total_frames,
                }
            };
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn run_analysis(
    mut project: Project,
    camera_address: &ItemAddress,
    source: &TrackingCameraSource,
    server_url: &str,
    run_id: RunId,
    cancellation: &CancelToken,
    compute_cancellation: &shrimply_compute_client::CancellationToken,
    renderer_factory: AnalysisFrameRendererFactory,
) -> Result<CachedTrack, String> {
    use shrimply_compute_client::Tracking3dEvent;
    if cancellation.is_cancelled() {
        return Err(ANALYSIS_CANCELLED.into());
    }
    if !(1..=60).contains(&source.settings.analysis_fps) {
        return Err("analysis FPS must be between 1 and 60".into());
    }
    let camera_item_id = camera_address.item_id();
    let consuming_track_id = camera_address.track_id();
    if !camera_address.sequence_path().is_empty() {
        project.video_tracks = project
            .video_tracks_for_path(camera_address.sequence_path())
            .ok_or("camera sequence is missing")?
            .to_vec();
        project.audio_tracks = project
            .audio_tracks_for_path(camera_address.sequence_path())
            .ok_or("camera sequence audio is missing")?
            .to_vec();
    }
    let consuming_item = project
        .video_tracks
        .iter()
        .find(|t| t.id == consuming_track_id)
        .and_then(|t| t.items.iter().find(|i| i.id == camera_item_id))
        .ok_or("consuming 3D item is missing")?;
    if consuming_track_id == source.track_id {
        return Err("a 3D item cannot track its own visual track".into());
    }
    let source_track = project
        .video_tracks
        .iter()
        .find(|t| t.id == source.track_id)
        .ok_or("source visual track is missing")?;
    let (analysis_position_start, analysis_position_end) = source_track
        .items
        .iter()
        .filter_map(|item| {
            let start = item.start.max(consuming_item.start);
            let end = item.end.min(consuming_item.end);
            let dur = end.signed_sub(start);
            (dur > Time::ZERO).then_some((dur, start, end))
        })
        .max_by_key(|(dur, _, _)| *dur)
        .map(|(_, s, e)| (s, e))
        .ok_or("source visual track does not overlap the 3D item")?;
    let analysis_duration = analysis_position_end.signed_sub(analysis_position_start);
    let analysis_time_start = analysis_position_start
        .signed_sub(consuming_item.start)
        .saturating_add(consuming_item.animation_time_offset);
    let source_track_address = TrackAddress::Video {
        sequence_path: Vec::new(),
        track_id: source_track.id,
    };
    let analysis_fps = source.settings.analysis_fps;
    let frame_count = fraction_ceil_i64(analysis_duration.seconds * Fraction::from(analysis_fps))
        .and_then(|n| u64::try_from(n.max(0)).ok())
        .ok_or("camera analysis has too many frames")?;
    if frame_count < 2 {
        return Err("source visual track has fewer than two analysis frames".into());
    }
    let colmap = source.settings.model == COLMAP_TRACKING_MODEL;
    let request = shrimply_compute_client::Tracking3dAnalysisRequest::new(
        source.settings.model.clone(),
        frame_count,
        colmap.then(|| {
            match source.settings.quality {
                ColmapQuality::Low => "low",
                ColmapQuality::Medium => "medium",
                ColmapQuality::High => "high",
                ColmapQuality::Extreme => "extreme",
            }
            .into()
        }),
        colmap.then(|| {
            match source.settings.camera_model {
                ColmapCameraModel::SimpleRadial => "simple_radial",
                ColmapCameraModel::Pinhole => "pinhole",
                ColmapCameraModel::OpenCv => "open_cv",
                ColmapCameraModel::OpenCvFisheye => "open_cv_fisheye",
                ColmapCameraModel::Equirectangular => "equirectangular",
            }
            .into()
        }),
    );
    let mut archive = tempfile::NamedTempFile::new()
        .map_err(|e| format!("could not create 3D tracking archive: {e}"))?;
    shrimply_compute_client::write_tracking_3d_archive_header(archive.as_file_mut(), &request)?;
    let rendering = crate::workers::begin_rendering()?;
    let mut renderer =
        (renderer_factory)().map_err(|e| format!("could not create source-track renderer: {e}"))?;
    let mut visible_frames = 0_u64;
    for sample_index in 0..frame_count {
        if cancellation.is_cancelled() {
            return Err(ANALYSIS_CANCELLED.into());
        }
        let position = frame_time(analysis_position_start, sample_index, analysis_fps)?;
        let jpeg = renderer.render_jpeg(
            &project,
            position,
            &source_track_address,
            cancellation.flag(),
        )?;
        visible_frames += u64::from(jpeg.is_some());
        shrimply_compute_client::write_tracking_3d_archive_frame(
            archive.as_file_mut(),
            sample_index,
            jpeg.as_deref().unwrap_or_default(),
        )?;
        set_progress(
            camera_item_id,
            run_id,
            "Preparing frames…".into(),
            sample_index + 1,
            frame_count,
        );
    }
    drop((renderer, rendering));
    if visible_frames < 2 {
        return Err("source visual track rendered fewer than two visible frames".into());
    }
    if cancellation.is_cancelled() {
        return Err(ANALYSIS_CANCELLED.into());
    }
    set_progress(camera_item_id, run_id, "Sending request…".into(), 0, 0);
    let mut reconstructed = Vec::new();
    let mut server_error = None;
    let mut result_count = None;
    shrimply_compute_client::analyze_tracking_3d(
        server_url,
        compute_cancellation,
        archive.path(),
        |event| {
            if cancellation.is_cancelled() {
                return false;
            }
            match event {
                Tracking3dEvent::Queued { position } => set_progress(
                    camera_item_id,
                    run_id,
                    shrimply_compute_client::queued_status(position),
                    0,
                    0,
                ),
                Tracking3dEvent::Progress {
                    message,
                    completed_frames,
                    total_frames,
                } => set_progress(
                    camera_item_id,
                    run_id,
                    message,
                    completed_frames,
                    total_frames,
                ),
                Tracking3dEvent::Camera(camera) => reconstructed.push(camera),
                Tracking3dEvent::Result { camera_count } => result_count = Some(camera_count),
                Tracking3dEvent::Error { code, message } => {
                    server_error = Some(format!("{code}: {message}"));
                    return false;
                }
            }
            true
        },
    )?;
    if cancellation.is_cancelled() {
        return Err(ANALYSIS_CANCELLED.into());
    }
    if let Some(error) = server_error {
        return Err(error);
    }
    if result_count != Some(reconstructed.len() as u64) {
        return Err("3D tracking server returned an inconsistent camera count".into());
    }
    reconstructed.sort_by_key(|c| c.frame_index);
    let poses: Vec<_> = reconstructed.iter().map(|c| c.pose).collect();
    let normalized = relative_camera_poses(&poses)?;
    let mut samples = Vec::with_capacity(reconstructed.len());
    for (camera, pose) in reconstructed.into_iter().zip(normalized) {
        if camera.frame_index >= frame_count {
            return Err("3D tracking server returned an unknown frame index".into());
        }
        let time = frame_time(analysis_time_start, camera.frame_index, analysis_fps)?;
        let projection = parse_projection(&camera.projection)?;
        let vertical_fov_degrees = match projection {
            Projection::Perspective => checked_fov(
                camera.image_height,
                camera.focal_y,
                MAX_PERSPECTIVE_FOV_DEGREES,
            )?,
            Projection::Fisheye => {
                checked_fov(camera.image_height, camera.focal_y, MAX_FISHEYE_FOV_DEGREES)?
            }
            Projection::Equirectangular if camera.focal_y.is_none() => 180.0,
            _ => return Err("3D tracking server returned an invalid projection".into()),
        };
        samples.push(validate_sample(TrackSample {
            time,
            pose,
            projection,
            vertical_fov_degrees,
        })?);
    }
    if samples.len() < 2 {
        return Err("3D tracking produced fewer than two cameras".into());
    }
    Ok(CachedTrack {
        source: source.clone(),
        cache_version: CACHE_VERSION,
        samples,
    })
}

fn checked_fov(height: u32, focal_y: Option<f64>, maximum: f64) -> Result<f64, String> {
    let focal_y = focal_y.ok_or("3D tracking camera has no vertical focal length")?;
    let fov = vertical_fov_degrees_from_focal_length(height, focal_y)?;
    if (MIN_VERTICAL_FOV_DEGREES..=maximum).contains(&fov) {
        Ok(fov)
    } else {
        Err(format!(
            "3D tracking vertical FOV {fov:.2} is outside renderer limits"
        ))
    }
}

fn validate_sample(sample: TrackSample) -> Result<TrackSample, String> {
    let rot_len = sample.pose.rotation.length_squared();
    if sample.pose.position.is_finite()
        && sample.pose.rotation.is_finite()
        && rot_len.is_finite()
        && (rot_len - 1.0).abs() <= 1.0e-6
        && sample.vertical_fov_degrees.is_finite()
        && sample.vertical_fov_degrees > 0.0
    {
        Ok(sample)
    } else {
        Err("camera analysis produced an invalid sample".into())
    }
}

fn load_database() -> Result<HashMap<Uuid, CachedTrack>, String> {
    let conn = open_cache_db("camera-reconstruction.sqlite", true, SCHEMA)?;
    let mut stmt = conn
        .prepare(
            "SELECT camera_item_id, source_track_id, settings_json, cache_version, samples_json
             FROM camera_analyses_v6",
        )
        .map_err(|e| format!("could not read camera cache schema: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
            ))
        })
        .map_err(|e| format!("could not query camera cache: {e}"))?;
    let mut tracks = HashMap::new();
    for row in rows {
        let (camera_id, source_id, settings, cache_version, samples_json) =
            row.map_err(|e| format!("could not decode camera cache metadata: {e}"))?;
        let camera_item_id =
            Uuid::parse_str(&camera_id).map_err(|e| format!("invalid camera UUID: {e}"))?;
        let source = TrackingCameraSource {
            track_id: Uuid::parse_str(&source_id)
                .map_err(|e| format!("invalid source UUID: {e}"))?,
            settings: serde_json::from_str(&settings)
                .map_err(|e| format!("invalid camera cache settings: {e}"))?,
        };
        let stored: Vec<StoredSample> = serde_json::from_str(&samples_json)
            .map_err(|e| format!("invalid camera cache samples: {e}"))?;
        let samples = stored
            .into_iter()
            .map(|s| {
                if s.t[1] <= 0 {
                    return Err("invalid camera sample time denominator".into());
                }
                validate_sample(TrackSample {
                    time: Time::from_fraction(s.t[0], s.t[1]),
                    pose: NormalizedCameraPose {
                        position: DVec3::from_array(s.p),
                        rotation: DQuat::from_array(s.r),
                    },
                    projection: parse_projection(&s.proj)?,
                    vertical_fov_degrees: s.fov,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        tracks.insert(
            camera_item_id,
            CachedTrack {
                source,
                cache_version,
                samples,
            },
        );
    }
    Ok(tracks)
}

fn store_track(camera_item_id: Uuid, track: &CachedTrack) -> Result<(), String> {
    let conn = open_cache_db("camera-reconstruction.sqlite", true, SCHEMA)?;
    let settings = serde_json::to_string(&track.source.settings)
        .map_err(|e| format!("could not encode camera settings: {e}"))?;
    let stored: Vec<_> = track
        .samples
        .iter()
        .map(|s| StoredSample {
            t: [
                fraction_numerator(s.time.seconds),
                fraction_denominator(s.time.seconds),
            ],
            p: s.pose.position.to_array(),
            r: s.pose.rotation.to_array(),
            proj: match s.projection {
                Projection::Perspective => "perspective",
                Projection::Fisheye => "fisheye",
                Projection::Equirectangular => "equirectangular",
                Projection::Orthographic | Projection::Cylindrical => unreachable!(),
            }
            .into(),
            fov: s.vertical_fov_degrees,
        })
        .collect();
    let samples_json = serde_json::to_string(&stored)
        .map_err(|e| format!("could not encode camera samples: {e}"))?;
    conn.execute(
        "INSERT OR REPLACE INTO camera_analyses_v6
         (camera_item_id, source_track_id, settings_json, cache_version, samples_json, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, CURRENT_TIMESTAMP)",
        params![
            camera_item_id.to_string(),
            track.source.track_id.to_string(),
            settings,
            track.cache_version,
            samples_json,
        ],
    )
    .map_err(|e| format!("could not store camera cache: {e}"))?;
    Ok(())
}
