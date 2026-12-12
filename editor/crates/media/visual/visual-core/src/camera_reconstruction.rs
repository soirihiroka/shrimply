use std::{
    fs,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use hashbrown::HashMap;
use num_traits::ToPrimitive;
use panko::{Quat, Vec3};
use panko_geometry::{
    InterpolatedCameraMotion, NormalizedCameraPose, interpolate_camera_motion,
    relative_camera_poses, vertical_fov_degrees_from_focal_length,
};
use rusqlite::{Connection, params};
use shrimply_3dgs_core::{
    COLMAP_TRACKING_MODEL, ColmapCameraModel, ColmapQuality, Projection, TrackingCameraSource,
};
use shrimply_path_core::project_cache_directory;
use shrimply_project_document::project::{
    ItemAddress, Project, Time, TrackAddress, VideoItem, fraction_denominator, fraction_numerator,
};
use uuid::Uuid;

const CACHE_VERSION: i64 = 5;
const DATABASE_BUSY_TIMEOUT: Duration = Duration::from_secs(5);
const MIN_VERTICAL_FOV_DEGREES: f64 = 1.0;
const MAX_PERSPECTIVE_FOV_DEGREES: f64 = 179.0;
const MAX_FISHEYE_FOV_DEGREES: f64 = 360.0;
const ANALYSIS_CANCELLED: &str = "camera analysis cancelled";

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

/// Encodes an unpremultiplied RGBA frame for camera tracking, composited on black.
/// Fully transparent frames have no tracking content and return None.
pub fn encode_tracking_frame(
    rgba: &[u8],
    size: shrimply_project_document::project::CanvasSize,
    stride: usize,
) -> Result<Option<Vec<u8>>, String> {
    use ffmpeg_next::{
        self as ffmpeg,
        codec::{self, Id},
        color,
        format::Pixel,
        frame::Video,
        software::scaling::{Context, Flags},
    };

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
    let rows = rgba[..byte_count].chunks_exact(stride);
    if !rows.clone().any(|row| {
        row[..row_bytes]
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[3] != 0)
    }) {
        return Ok(None);
    }

    let error = |error: ffmpeg::Error| format!("Encode 3D tracking JPEG: {error}");
    let codec = ffmpeg::encoder::find(Id::MJPEG).ok_or("FFmpeg MJPEG encoder is unavailable")?;
    let mut encoder = codec::Context::new_with_codec(codec)
        .encoder()
        .video()
        .map_err(error)?;
    encoder.set_width(width);
    encoder.set_height(height);
    encoder.set_format(Pixel::YUV420P);
    encoder.set_colorspace(color::Space::BT470BG);
    encoder.set_color_range(color::Range::JPEG);
    encoder.set_time_base((1, 1));
    encoder.set_flags(codec::Flags::QSCALE);
    let jpeg_quality = 2 * ffmpeg::sys::FF_QP2LAMBDA;
    encoder.set_quality(jpeg_quality as usize);
    let mut encoder = encoder.open_as(codec).map_err(error)?;

    let mut rgb = Video::new(Pixel::RGB24, width, height);
    let mut yuv = Video::new(Pixel::YUV420P, width, height);
    if rgb.planes() == 0 || yuv.planes() < 3 {
        return Err("Could not allocate 3D tracking proxy pixels".into());
    }
    let rgb_stride = rgb.stride(0);
    for (source, target) in rows.zip(rgb.data_mut(0).chunks_exact_mut(rgb_stride)) {
        for (rgba, pixel) in source[..row_bytes]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(target.as_chunks_mut::<3>().0)
        {
            let alpha = u16::from(rgba[3]);
            *pixel =
                [rgba[0], rgba[1], rgba[2]].map(|channel| (u16::from(channel) * alpha / 255) as u8);
        }
    }
    let mut scaler = Context::get(
        Pixel::RGB24,
        width,
        height,
        Pixel::YUV420P,
        width,
        height,
        Flags::BILINEAR,
    )
    .map_err(error)?;
    const FIXED_POINT_ONE: i32 = 1 << 16;
    // swscale owns the context; the matrix is immutable FFmpeg storage.
    let status = unsafe {
        let coefficients = ffmpeg::sys::sws_getCoefficients(ffmpeg::sys::SWS_CS_ITU601);
        ffmpeg::sys::sws_setColorspaceDetails(
            scaler.as_mut_ptr(),
            coefficients,
            1,
            coefficients,
            1,
            0,
            FIXED_POINT_ONE,
            FIXED_POINT_ONE,
        )
    };
    if status < 0 {
        return Err(error(ffmpeg::Error::from(status)));
    }
    scaler.run(&rgb, &mut yuv).map_err(error)?;
    yuv.set_color_range(color::Range::JPEG);
    yuv.set_color_space(color::Space::BT470BG);
    yuv.set_pts(Some(0));
    // The codec reads frame-local quantization when fixed quality is enabled.
    unsafe { (*yuv.as_mut_ptr()).quality = jpeg_quality };
    encoder.send_frame(&yuv).map_err(error)?;
    let mut packet = ffmpeg::Packet::empty();
    encoder.receive_packet(&mut packet).map_err(error)?;
    packet
        .data()
        .map(|bytes| Some(bytes.to_vec()))
        .ok_or_else(|| "Encode 3D tracking JPEG: empty packet".into())
}

pub type AnalysisFrameRendererFactory = fn() -> Result<Box<dyn AnalysisFrameRenderer>, String>;

pub fn apply_custom_camera_offset(
    mut camera: ReconstructedCameraSample,
    custom_position: Vec3,
    custom_rotation_degrees: Vec3,
) -> ReconstructedCameraSample {
    (camera.position, camera.rotation) = panko_geometry::apply_reconstructed_camera_motion(
        camera.position,
        camera.rotation,
        custom_position,
        custom_rotation_degrees,
    );
    camera
}

#[derive(Clone)]
struct TrackSample {
    time: Time,
    pose: NormalizedCameraPose,
    projection: Projection,
    vertical_fov_degrees: f64,
}

#[derive(Clone)]
struct CachedTrack {
    source: TrackingCameraSource,
    cache_version: i64,
    samples: Vec<TrackSample>,
}

#[derive(Clone)]
struct JobState {
    source: TrackingCameraSource,
    status: AnalysisStatus,
    analysis_id: Uuid,
    cancellation: Arc<AtomicBool>,
    compute_cancellation: shrimply_compute_client::CancellationToken,
}

struct State {
    jobs: HashMap<Uuid, JobState>,
    tracks: HashMap<Uuid, CachedTrack>,
    database_error: Option<String>,
}

struct Job {
    project: Project,
    camera_address: ItemAddress,
    source: TrackingCameraSource,
    server_url: String,
    analysis_id: Uuid,
    cancellation: Arc<AtomicBool>,
    compute_cancellation: shrimply_compute_client::CancellationToken,
    renderer_factory: AnalysisFrameRendererFactory,
}

struct Service {
    state: Arc<Mutex<State>>,
}

static SERVICE: OnceLock<Service> = OnceLock::new();

pub fn analyze(
    project: Project,
    camera_address: ItemAddress,
    source: TrackingCameraSource,
    server_url: String,
    renderer_factory: AnalysisFrameRendererFactory,
) {
    let camera_item_id = camera_address.item_id();
    let service = service();
    let compute_cancellation = match shrimply_compute_client::CancellationToken::new(&server_url) {
        Ok(cancellation) => cancellation,
        Err(error) => {
            tracing::error!(%error, "could not prepare managed 3D tracking job");
            return;
        }
    };
    let analysis_id = compute_cancellation.job_id();
    let cancellation = Arc::new(AtomicBool::new(false));
    {
        let mut state = service
            .state
            .lock()
            .expect("camera reconstruction state poisoned");
        if state.jobs.get(&camera_item_id).is_some_and(|job| {
            matches!(
                job.status,
                AnalysisStatus::Queued
                    | AnalysisStatus::Loading
                    | AnalysisStatus::Analyzing { .. }
                    | AnalysisStatus::Cancelling
            )
        }) {
            return;
        }
        state.jobs.insert(
            camera_item_id,
            JobState {
                source: source.clone(),
                status: AnalysisStatus::Analyzing {
                    message: "Preparing frames…".to_string(),
                    completed_frames: 0,
                    total_frames: 0,
                },
                analysis_id,
                cancellation: cancellation.clone(),
                compute_cancellation: compute_cancellation.clone(),
            },
        );
    }
    let job = Job {
        project,
        camera_address,
        source,
        server_url,
        analysis_id,
        cancellation,
        compute_cancellation,
        renderer_factory,
    };
    let state = service.state.clone();
    if let Err(error) = std::thread::Builder::new()
        .name(format!("camera-reconstruction-{analysis_id}"))
        .spawn(move || process_job(job, state))
        && let Some(current) = service
            .state
            .lock()
            .expect("camera reconstruction state poisoned")
            .jobs
            .get_mut(&camera_item_id)
            .filter(|current| current.analysis_id == analysis_id)
    {
        current.status = AnalysisStatus::Failed {
            error: format!("could not start camera analysis: {error}"),
        };
    }
}

pub(crate) fn cancel_all() {
    let Some(service) = SERVICE.get() else { return };
    let state = service
        .state
        .lock()
        .expect("camera reconstruction state poisoned");
    for job in state.jobs.values() {
        job.cancellation.store(true, Ordering::Release);
        job.compute_cancellation.cancel();
    }
}

pub fn cancel(camera_item_id: Uuid, source: &TrackingCameraSource) {
    let compute_cancellation = {
        let mut state = service()
            .state
            .lock()
            .expect("camera reconstruction state poisoned");
        let Some(job) = state.jobs.get_mut(&camera_item_id).filter(|job| {
            job.source == *source
                && matches!(
                    job.status,
                    AnalysisStatus::Queued
                        | AnalysisStatus::Loading
                        | AnalysisStatus::Analyzing { .. }
                )
        }) else {
            return;
        };
        job.cancellation.store(true, Ordering::Release);
        job.status = if matches!(job.status, AnalysisStatus::Queued) {
            AnalysisStatus::Cancelled
        } else {
            AnalysisStatus::Cancelling
        };
        job.compute_cancellation.clone()
    };
    compute_cancellation.cancel();
}

pub fn status(camera_item_id: Uuid, source: &TrackingCameraSource) -> AnalysisStatus {
    let state = service()
        .state
        .lock()
        .expect("camera reconstruction state poisoned");
    if let Some(job) = state
        .jobs
        .get(&camera_item_id)
        .filter(|job| job.source == *source)
    {
        return job.status.clone();
    }
    if let Some(track) = state.tracks.get(&camera_item_id) {
        if track.source == *source && track.cache_version == CACHE_VERSION {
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
    service()
        .state
        .lock()
        .expect("camera reconstruction state poisoned")
        .tracks
        .get(&camera_item_id)
        .is_some_and(|track| track.source == *source && track.cache_version == CACHE_VERSION)
}

pub fn sample(
    camera_item_id: Uuid,
    source: &TrackingCameraSource,
    local_time: Time,
) -> Option<ReconstructedCameraSample> {
    let state = service()
        .state
        .lock()
        .expect("camera reconstruction state poisoned");
    let track = state.tracks.get(&camera_item_id)?;
    if track.source != *source || track.cache_version != CACHE_VERSION {
        return None;
    }
    let first = track.samples.first()?;
    let motion = if local_time <= first.time {
        motion(first)
    } else if let Some(last) = track
        .samples
        .last()
        .filter(|sample| local_time >= sample.time)
    {
        motion(last)
    } else {
        let after_index = track
            .samples
            .partition_point(|sample| sample.time < local_time);
        let before = &track.samples[after_index - 1];
        let after = &track.samples[after_index];
        let progress = ((local_time.seconds - before.time.seconds)
            / (after.time.seconds - before.time.seconds))
            .to_f64()
            .unwrap_or(0.0);
        interpolate_camera_motion(motion(before), motion(after), progress)
    };
    let projection = track
        .samples
        .partition_point(|sample| sample.time <= local_time)
        .saturating_sub(1)
        .min(track.samples.len() - 1);
    Some(ReconstructedCameraSample {
        position: motion.position.as_vec3(),
        rotation: motion.rotation.as_quat().normalize(),
        projection: track.samples[projection].projection,
        vertical_fov_degrees: motion.vertical_fov_degrees as f32,
    })
}

pub fn sample_item(
    item: &VideoItem,
    source: &TrackingCameraSource,
    position: Time,
) -> Option<ReconstructedCameraSample> {
    sample(
        item.id,
        source,
        position
            .signed_sub(item.start)
            .saturating_add(item.animation_time_offset),
    )
}

pub fn sample_for_visual(
    project: &Project,
    item: &VideoItem,
    sequence_path: &[Uuid],
    track_id: Uuid,
    position: Time,
) -> Result<Option<ReconstructedCameraSample>, String> {
    let Some(source) = item.tracking_camera_source() else {
        return Ok(None);
    };
    if source.track_id == track_id {
        return Err("a 3D item cannot track its own visual track".to_string());
    }
    if !project
        .video_tracks_for_path(sequence_path)
        .into_iter()
        .flatten()
        .any(|track| track.id == source.track_id)
    {
        return Err("tracked camera source visual track is missing".to_string());
    }
    sample_item(item, source, position)
        .map(Some)
        .ok_or_else(|| "tracked camera analysis is unavailable or out of date".to_string())
}

fn motion(sample: &TrackSample) -> InterpolatedCameraMotion {
    InterpolatedCameraMotion {
        position: sample.pose.position,
        rotation: sample.pose.rotation,
        vertical_fov_degrees: sample.vertical_fov_degrees,
    }
}

fn service() -> &'static Service {
    SERVICE.get_or_init(|| {
        let (tracks, database_error) = match load_database() {
            Ok(tracks) => (tracks, None),
            Err(error) => (HashMap::new(), Some(error)),
        };
        let state = Arc::new(Mutex::new(State {
            jobs: HashMap::new(),
            tracks,
            database_error,
        }));
        Service { state }
    })
}

fn process_job(job: Job, state: Arc<Mutex<State>>) {
    let camera_item_id = job.camera_address.item_id();
    {
        let mut state = state.lock().expect("camera reconstruction state poisoned");
        let Some(current) = state
            .jobs
            .get_mut(&camera_item_id)
            .filter(|current| current.analysis_id == job.analysis_id)
        else {
            return;
        };
        if job.cancellation.load(Ordering::Acquire) {
            current.status = AnalysisStatus::Cancelled;
            return;
        }
        current.status = AnalysisStatus::Analyzing {
            message: "Preparing frames…".to_string(),
            completed_frames: 0,
            total_frames: 0,
        };
    }
    let result = run_analysis(&job, &state);
    let mut state = state.lock().expect("camera reconstruction state poisoned");
    if state
        .jobs
        .get(&camera_item_id)
        .is_none_or(|current| current.analysis_id != job.analysis_id)
    {
        return;
    }
    if job.cancellation.load(Ordering::Acquire) {
        state
            .jobs
            .get_mut(&camera_item_id)
            .expect("camera analysis job disappeared")
            .status = AnalysisStatus::Cancelled;
        return;
    }
    match result {
        Ok(track) => {
            let sample_count = track.samples.len();
            if let Err(error) = store_track(camera_item_id, &track) {
                tracing::error!(
                    %camera_item_id,
                    source_track_id = %job.source.track_id,
                    error,
                    "could not store camera reconstruction"
                );
                state
                    .jobs
                    .get_mut(&camera_item_id)
                    .expect("camera analysis job disappeared")
                    .status = AnalysisStatus::Failed { error };
                return;
            }
            state.database_error = None;
            state.tracks.insert(camera_item_id, track);
            state
                .jobs
                .get_mut(&camera_item_id)
                .expect("camera analysis job disappeared")
                .status = AnalysisStatus::Ready { sample_count };
        }
        Err(error) => {
            tracing::error!(
                %camera_item_id,
                source_track_id = %job.source.track_id,
                error,
                "camera reconstruction failed"
            );
            let display_error = if error.starts_with("Compute server connection failed") {
                "Compute server connection failed".to_string()
            } else {
                error
            };
            state
                .jobs
                .get_mut(&camera_item_id)
                .expect("camera analysis job disappeared")
                .status = AnalysisStatus::Failed {
                error: display_error,
            };
        }
    }
}

fn run_analysis(job: &Job, state: &Mutex<State>) -> Result<CachedTrack, String> {
    if job.cancellation.load(Ordering::Acquire) {
        return Err(ANALYSIS_CANCELLED.to_string());
    }
    if !(1..=60).contains(&job.source.settings.analysis_fps) {
        return Err("analysis FPS must be between 1 and 60".to_string());
    }
    let camera_item_id = job.camera_address.item_id();
    let consuming_track_id = job.camera_address.track_id();
    let mut analysis_project = job.project.clone();
    if !job.camera_address.sequence_path().is_empty() {
        analysis_project.video_tracks = job
            .project
            .video_tracks_for_path(job.camera_address.sequence_path())
            .ok_or_else(|| "camera sequence is missing".to_string())?
            .to_vec();
        analysis_project.audio_tracks = job
            .project
            .audio_tracks_for_path(job.camera_address.sequence_path())
            .ok_or_else(|| "camera sequence audio is missing".to_string())?
            .to_vec();
    }
    let consuming_item = analysis_project
        .video_tracks
        .iter()
        .find(|track| track.id == consuming_track_id)
        .and_then(|track| track.items.iter().find(|item| item.id == camera_item_id))
        .ok_or_else(|| "consuming 3D item is missing".to_string())?;
    if consuming_track_id == job.source.track_id {
        return Err("a 3D item cannot track its own visual track".to_string());
    }
    let source_track = analysis_project
        .video_tracks
        .iter()
        .find(|track| track.id == job.source.track_id)
        .ok_or_else(|| "source visual track is missing".to_string())?;
    let (analysis_position_start, analysis_position_end) = source_track
        .items
        .iter()
        .filter_map(|item| {
            let start = item.start.max(consuming_item.start);
            let end = item.end.min(consuming_item.end);
            let duration = end.signed_sub(start);
            (duration > Time::ZERO).then_some((duration, start, end))
        })
        .max_by_key(|(duration, _, _)| *duration)
        .map(|(_, start, end)| (start, end))
        .ok_or_else(|| "source visual track does not overlap the 3D item".to_string())?;
    let analysis_duration = analysis_position_end.signed_sub(analysis_position_start);
    let analysis_time_start = analysis_position_start
        .signed_sub(consuming_item.start)
        .saturating_add(consuming_item.animation_time_offset);
    let source_track_address = TrackAddress::Video {
        sequence_path: Vec::new(),
        track_id: source_track.id,
    };
    let mut frame_count = 0_u64;
    loop {
        let numerator = i64::try_from(frame_count)
            .map_err(|_| "camera analysis has too many frames".to_string())?;
        if Time::from_fraction(numerator, i64::from(job.source.settings.analysis_fps))
            >= analysis_duration
        {
            break;
        }
        frame_count += 1;
    }
    if frame_count < 2 {
        return Err("source visual track has fewer than two analysis frames".to_string());
    }
    let colmap = job.source.settings.model == COLMAP_TRACKING_MODEL;
    let request = shrimply_compute_client::Tracking3dAnalysisRequest::new(
        job.source.settings.model.clone(),
        frame_count,
        colmap.then(|| {
            match job.source.settings.quality {
                ColmapQuality::Low => "low",
                ColmapQuality::Medium => "medium",
                ColmapQuality::High => "high",
                ColmapQuality::Extreme => "extreme",
            }
            .to_string()
        }),
        colmap.then(|| {
            match job.source.settings.camera_model {
                ColmapCameraModel::SimpleRadial => "simple_radial",
                ColmapCameraModel::Pinhole => "pinhole",
                ColmapCameraModel::OpenCv => "open_cv",
                ColmapCameraModel::OpenCvFisheye => "open_cv_fisheye",
                ColmapCameraModel::Equirectangular => "equirectangular",
            }
            .to_string()
        }),
    );
    let mut archive = tempfile::NamedTempFile::new()
        .map_err(|error| format!("could not create 3D tracking archive: {error}"))?;
    shrimply_compute_client::write_tracking_3d_archive_header(archive.as_file_mut(), &request)?;
    let rendering = crate::workers::begin_rendering()?;
    let mut renderer = (job.renderer_factory)()
        .map_err(|error| format!("could not create source-track renderer: {error}"))?;
    let mut visible_frames = 0_u64;
    for sample_index in 0..frame_count {
        if job.cancellation.load(Ordering::Acquire) {
            return Err(ANALYSIS_CANCELLED.to_string());
        }
        let numerator = i64::try_from(sample_index)
            .map_err(|_| "camera analysis has too many frames".to_string())?;
        let normalized_time =
            Time::from_fraction(numerator, i64::from(job.source.settings.analysis_fps));
        let position = analysis_position_start.saturating_add(normalized_time);
        let jpeg = renderer.render_jpeg(
            &analysis_project,
            position,
            &source_track_address,
            &job.cancellation,
        )?;
        visible_frames += u64::from(jpeg.is_some());
        shrimply_compute_client::write_tracking_3d_archive_frame(
            archive.as_file_mut(),
            sample_index,
            jpeg.as_deref().unwrap_or_default(),
        )?;
        let mut state = state.lock().expect("camera reconstruction state poisoned");
        if let Some(current) = state
            .jobs
            .get_mut(&camera_item_id)
            .filter(|current| current.analysis_id == job.analysis_id)
            .filter(|current| matches!(current.status, AnalysisStatus::Analyzing { .. }))
        {
            current.status = AnalysisStatus::Analyzing {
                message: "Preparing frames…".to_string(),
                completed_frames: sample_index + 1,
                total_frames: frame_count,
            };
        }
    }
    drop(renderer);
    drop(rendering);
    if visible_frames < 2 {
        return Err("source visual track rendered fewer than two visible frames".to_string());
    }
    let mut reconstructed = Vec::new();
    let mut server_error = None;
    let mut result_count = None;
    if job.cancellation.load(Ordering::Acquire) {
        return Err(ANALYSIS_CANCELLED.to_string());
    }
    {
        let mut state = state.lock().expect("camera reconstruction state poisoned");
        if let Some(current) = state
            .jobs
            .get_mut(&camera_item_id)
            .filter(|current| current.analysis_id == job.analysis_id)
        {
            current.status = AnalysisStatus::Analyzing {
                message: "Sending request…".to_string(),
                completed_frames: 0,
                total_frames: 0,
            };
        }
    }
    shrimply_compute_client::analyze_tracking_3d(
        &job.server_url,
        &job.compute_cancellation,
        archive.path(),
        |event| {
            if job.cancellation.load(Ordering::Acquire) {
                return false;
            }
            match event {
                shrimply_compute_client::Tracking3dEvent::Queued { position } => {
                    let mut state = state.lock().expect("camera reconstruction state poisoned");
                    if let Some(current) = state
                        .jobs
                        .get_mut(&camera_item_id)
                        .filter(|current| current.analysis_id == job.analysis_id)
                    {
                        current.status = AnalysisStatus::Analyzing {
                            message: shrimply_compute_client::queued_status(position),
                            completed_frames: 0,
                            total_frames: 0,
                        };
                    }
                    true
                }
                shrimply_compute_client::Tracking3dEvent::Progress {
                    message,
                    completed_frames,
                    total_frames,
                } => {
                    let mut state = state.lock().expect("camera reconstruction state poisoned");
                    if let Some(current) = state
                        .jobs
                        .get_mut(&camera_item_id)
                        .filter(|current| current.analysis_id == job.analysis_id)
                        .filter(|_| !job.cancellation.load(Ordering::Acquire))
                    {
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
                    true
                }
                shrimply_compute_client::Tracking3dEvent::Camera(camera) => {
                    reconstructed.push(camera);
                    true
                }
                shrimply_compute_client::Tracking3dEvent::Result { camera_count } => {
                    result_count = Some(camera_count);
                    true
                }
                shrimply_compute_client::Tracking3dEvent::Error { code, message } => {
                    server_error = Some(format!("{code}: {message}"));
                    false
                }
            }
        },
    )?;
    if job.cancellation.load(Ordering::Acquire) {
        return Err(ANALYSIS_CANCELLED.to_string());
    }
    if let Some(error) = server_error {
        return Err(error);
    }
    if result_count != Some(reconstructed.len() as u64) {
        return Err("3D tracking server returned an inconsistent camera count".to_string());
    }
    reconstructed.sort_by_key(|camera| camera.frame_index);
    let poses = reconstructed
        .iter()
        .map(|camera| camera.pose)
        .collect::<Vec<_>>();
    let normalized = relative_camera_poses(&poses)?;
    let mut samples = Vec::with_capacity(reconstructed.len());
    for (camera, pose) in reconstructed.into_iter().zip(normalized) {
        if camera.frame_index >= frame_count {
            return Err("3D tracking server returned an unknown frame index".to_string());
        }
        let numerator = i64::try_from(camera.frame_index)
            .map_err(|_| "3D tracking frame index is too large".to_string())?;
        let time = analysis_time_start.saturating_add(Time::from_fraction(
            numerator,
            i64::from(job.source.settings.analysis_fps),
        ));
        let (projection, vertical_fov_degrees) = match camera.projection.as_str() {
            "perspective" => (
                Projection::Perspective,
                checked_fov(
                    camera.image_height,
                    camera.focal_y,
                    MAX_PERSPECTIVE_FOV_DEGREES,
                )?,
            ),
            "fisheye" => (
                Projection::Fisheye,
                checked_fov(camera.image_height, camera.focal_y, MAX_FISHEYE_FOV_DEGREES)?,
            ),
            "equirectangular" if camera.focal_y.is_none() => (Projection::Equirectangular, 180.0),
            _ => return Err("3D tracking server returned an invalid projection".to_string()),
        };
        samples.push(validate_sample(TrackSample {
            time,
            pose,
            projection,
            vertical_fov_degrees,
        })?);
    }
    samples.sort_by_key(|sample| sample.time);
    if samples.len() < 2 {
        return Err("3D tracking produced fewer than two cameras".to_string());
    }
    let track = CachedTrack {
        source: job.source.clone(),
        cache_version: CACHE_VERSION,
        samples,
    };
    Ok(track)
}

fn checked_fov(height: u32, focal_y: Option<f64>, maximum: f64) -> Result<f64, String> {
    let focal_y =
        focal_y.ok_or_else(|| "3D tracking camera has no vertical focal length".to_string())?;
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
    let rotation_length = sample.pose.rotation.length_squared();
    if sample.pose.position.is_finite()
        && sample.pose.rotation.is_finite()
        && rotation_length.is_finite()
        && (rotation_length - 1.0).abs() <= 1.0e-6
        && sample.vertical_fov_degrees.is_finite()
        && sample.vertical_fov_degrees > 0.0
    {
        Ok(sample)
    } else {
        Err("camera analysis produced an invalid sample".to_string())
    }
}

fn open_database() -> Result<Connection, String> {
    let directory = project_cache_directory();
    fs::create_dir_all(&directory)
        .map_err(|error| format!("could not create camera cache directory: {error}"))?;
    let path = directory.join("camera-reconstruction.sqlite");
    let connection = Connection::open(&path)
        .map_err(|error| format!("could not open camera reconstruction cache: {error}"))?;
    connection
        .busy_timeout(DATABASE_BUSY_TIMEOUT)
        .map_err(|error| format!("could not configure camera cache timeout: {error}"))?;
    connection
        .execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS camera_analyses (
               camera_item_id TEXT PRIMARY KEY,
               source_track_id TEXT NOT NULL,
               settings_json TEXT NOT NULL,
               cache_version INTEGER NOT NULL,
               sample_count INTEGER NOT NULL,
               updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
             );
             CREATE TABLE IF NOT EXISTS camera_samples (
               camera_item_id TEXT NOT NULL,
               sample_index INTEGER NOT NULL,
               time_numerator INTEGER NOT NULL,
               time_denominator INTEGER NOT NULL,
               position_x REAL NOT NULL,
               position_y REAL NOT NULL,
               position_z REAL NOT NULL,
               rotation_x REAL NOT NULL,
               rotation_y REAL NOT NULL,
               rotation_z REAL NOT NULL,
               rotation_w REAL NOT NULL,
               projection TEXT NOT NULL,
               vertical_fov_degrees REAL NOT NULL,
               PRIMARY KEY (camera_item_id, sample_index),
               FOREIGN KEY (camera_item_id) REFERENCES camera_analyses(camera_item_id) ON DELETE CASCADE
             );",
        )
        .map_err(|error| format!("could not initialize camera reconstruction cache: {error}"))?;
    Ok(connection)
}

fn load_database() -> Result<HashMap<Uuid, CachedTrack>, String> {
    let connection = open_database()?;
    let analyses = {
        let mut query = connection
            .prepare(
                "SELECT camera_item_id, source_track_id, settings_json, cache_version, sample_count
                 FROM camera_analyses",
            )
            .map_err(|error| format!("could not read camera cache schema: {error}"))?;
        query
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                ))
            })
            .map_err(|error| format!("could not query camera cache: {error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("could not decode camera cache metadata: {error}"))?
    };
    let mut tracks = HashMap::new();
    for (camera_id, source_id, settings, cache_version, sample_count) in analyses {
        let camera_item_id = Uuid::parse_str(&camera_id)
            .map_err(|error| format!("invalid camera cache item UUID: {error}"))?;
        let source = TrackingCameraSource {
            track_id: Uuid::parse_str(&source_id)
                .map_err(|error| format!("invalid camera cache source UUID: {error}"))?,
            settings: serde_json::from_str(&settings)
                .map_err(|error| format!("invalid camera cache settings: {error}"))?,
        };
        let mut query = connection
            .prepare(
                "SELECT time_numerator, time_denominator, position_x, position_y, position_z,
                        rotation_x, rotation_y, rotation_z, rotation_w, projection,
                        vertical_fov_degrees
                 FROM camera_samples WHERE camera_item_id = ?1 ORDER BY sample_index",
            )
            .map_err(|error| format!("could not read camera samples: {error}"))?;
        let samples = query
            .query_map([&camera_id], |row| {
                let denominator = row.get::<_, i64>(1)?;
                if denominator <= 0 {
                    return Err(rusqlite::Error::InvalidQuery);
                }
                Ok(TrackSample {
                    time: Time::from_fraction(row.get(0)?, denominator),
                    pose: NormalizedCameraPose {
                        position: panko::DVec3::new(row.get(2)?, row.get(3)?, row.get(4)?),
                        rotation: panko::DQuat::from_xyzw(
                            row.get(5)?,
                            row.get(6)?,
                            row.get(7)?,
                            row.get(8)?,
                        ),
                    },
                    projection: parse_projection(&row.get::<_, String>(9)?)
                        .ok_or(rusqlite::Error::InvalidQuery)?,
                    vertical_fov_degrees: row.get(10)?,
                })
            })
            .map_err(|error| format!("could not query camera samples: {error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("could not decode camera samples: {error}"))?;
        if samples.len() != usize::try_from(sample_count).unwrap_or(usize::MAX) {
            return Err(format!(
                "camera cache sample count is inconsistent for {camera_item_id}"
            ));
        }
        let samples = samples
            .into_iter()
            .map(validate_sample)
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
    let mut connection = open_database()?;
    let transaction = connection
        .transaction()
        .map_err(|error| format!("could not begin camera cache transaction: {error}"))?;
    let settings = serde_json::to_string(&track.source.settings)
        .map_err(|error| format!("could not encode camera settings: {error}"))?;
    transaction
        .execute(
            "INSERT OR REPLACE INTO camera_analyses
             (camera_item_id, source_track_id, settings_json, cache_version, sample_count, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, CURRENT_TIMESTAMP)",
            params![
                camera_item_id.to_string(),
                track.source.track_id.to_string(),
                settings,
                track.cache_version,
                track.samples.len() as i64,
            ],
        )
        .map_err(|error| format!("could not replace camera cache metadata: {error}"))?;
    transaction
        .execute(
            "DELETE FROM camera_samples WHERE camera_item_id = ?1",
            [camera_item_id.to_string()],
        )
        .map_err(|error| format!("could not clear old camera samples: {error}"))?;
    for (index, sample) in track.samples.iter().enumerate() {
        transaction
            .execute(
                "INSERT INTO camera_samples
                 (camera_item_id, sample_index, time_numerator, time_denominator,
                  position_x, position_y, position_z, rotation_x, rotation_y, rotation_z,
                  rotation_w, projection, vertical_fov_degrees)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    camera_item_id.to_string(),
                    index as i64,
                    fraction_numerator(sample.time.seconds),
                    fraction_denominator(sample.time.seconds),
                    sample.pose.position.x,
                    sample.pose.position.y,
                    sample.pose.position.z,
                    sample.pose.rotation.x,
                    sample.pose.rotation.y,
                    sample.pose.rotation.z,
                    sample.pose.rotation.w,
                    projection_name(sample.projection),
                    sample.vertical_fov_degrees,
                ],
            )
            .map_err(|error| format!("could not insert camera sample: {error}"))?;
    }
    transaction
        .commit()
        .map_err(|error| format!("could not commit camera reconstruction cache: {error}"))
}

fn projection_name(projection: Projection) -> &'static str {
    match projection {
        Projection::Perspective => "perspective",
        Projection::Fisheye => "fisheye",
        Projection::Equirectangular => "equirectangular",
        Projection::Orthographic | Projection::Cylindrical => unreachable!(),
    }
}

fn parse_projection(value: &str) -> Option<Projection> {
    match value {
        "perspective" => Some(Projection::Perspective),
        "fisheye" => Some(Projection::Fisheye),
        "equirectangular" => Some(Projection::Equirectangular),
        _ => None,
    }
}
