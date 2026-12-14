use super::{Metadata, Mode};
use crate::{
    DecodeControl, DecodeMode, DecodeOutcome, DecodedVisual, DecoderBackend, RgbFrameConverter,
    VideoDecoderSession, session::hw_frames_context,
};
use panko_core::Time;
use shrimply_asset::AssetSnapshot;
use std::{
    borrow::Borrow,
    collections::{HashMap, VecDeque},
    hash::{Hash, Hasher},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
};

const MAX_WARM_SESSIONS: usize = 4;
const MAX_PIXELS: i64 = 4096 * 2160;

pub type Wake = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Debug)]
pub struct Source {
    asset: AssetSnapshot,
    key: Arc<str>,
    metadata: Metadata,
}

impl Source {
    pub fn open_snapshot(asset: AssetSnapshot) -> Result<Self, String> {
        let key = Arc::from(asset.cache_key());
        let session = open(&asset, DecoderBackend::Software, None)?;
        let (width, height) = session.dimensions();
        if width == 0 || height == 0 || i64::from(width) * i64::from(height) > pixel_limit(&asset) {
            return Err("video dimensions exceed Ika's decode budget".into());
        }
        let metadata = Metadata {
            coded_size: [width, height],
            rotation: session.rotation_degrees(),
            duration: session
                .duration()
                .filter(|duration| *duration > Time::ZERO)
                .ok_or("video must have a finite positive duration")?,
        };
        Ok(Self {
            asset,
            key,
            metadata,
        })
    }

    pub fn revision(&self) -> &str {
        &self.key
    }

    pub fn metadata(&self) -> Metadata {
        self.metadata
    }
}

impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

#[derive(Clone)]
pub struct Sample {
    pub position: Time,
    pub frame: Arc<shrimply_visual_frame::VideoFrame>,
    pub rgba: Option<Arc<[u8]>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    time: Time,
    mode: Mode,
}

struct Request {
    source: Source,
    target: Target,
    control: DecodeControl,
}

#[derive(Default)]
struct Cursor {
    generation: Arc<AtomicU64>,
    requested: Option<Target>,
    pending: Option<Request>,
    result: Option<Result<Sample, String>>,
    running: bool,
    seen: u64,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct CursorKey(Arc<str>, Arc<str>);

#[derive(PartialEq, Eq)]
struct CursorLookup<'a>(&'a str, &'a str);

trait CursorKeyRef {
    fn parts(&self) -> (&str, &str);
}

impl CursorKeyRef for CursorKey {
    fn parts(&self) -> (&str, &str) {
        (&self.0, &self.1)
    }
}

impl CursorKeyRef for CursorLookup<'_> {
    fn parts(&self) -> (&str, &str) {
        (self.0, self.1)
    }
}

impl<'a> Borrow<dyn CursorKeyRef + 'a> for CursorKey {
    fn borrow(&self) -> &(dyn CursorKeyRef + 'a) {
        self
    }
}

impl PartialEq for dyn CursorKeyRef + '_ {
    fn eq(&self, other: &Self) -> bool {
        self.parts() == other.parts()
    }
}

impl Eq for dyn CursorKeyRef + '_ {}

impl Hash for dyn CursorKeyRef + '_ {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.parts().hash(state);
    }
}

fn within_forward_window(previous: Time, current: Time) -> bool {
    current >= previous
        && current.abs_diff(previous) <= Time::from_seconds(super::LOCAL_FORWARD_DECODE_SECONDS)
}

#[derive(Default)]
struct Work {
    cursors: HashMap<CursorKey, Cursor>,
    order: VecDeque<CursorKey>,
    wake: Option<Wake>,
    stopped: bool,
    epoch: u64,
    pixels: u64,
}

type Shared = (Mutex<Work>, Condvar);

/// One worker and a bounded set of warm source cursors for a render host.
pub struct Decoder {
    shared: Arc<Shared>,
}

impl Decoder {
    pub fn new(backend: DecoderBackend) -> Result<Self, String> {
        let shared = Arc::new(Shared::default());
        let worker = shared.clone();
        thread::Builder::new()
            .name("ika-video".into())
            .spawn(move || decode(worker, backend))
            .map_err(|error| format!("start Ika video worker: {error}"))?;
        Ok(Self { shared })
    }

    pub fn set_waker(&self, wake: Option<Wake>) {
        self.shared.0.lock().expect("Ika video work").wake = wake;
    }

    pub fn pending(&self) -> bool {
        self.shared
            .0
            .lock()
            .expect("Ika video work")
            .cursors
            .values()
            .any(|slot| slot.running || slot.pending.is_some())
    }

    /// Bracket visible cursor requests with this method and `end_frame`.
    pub fn begin_frame(&self) {
        let mut work = self.shared.0.lock().expect("Ika video work");
        work.epoch = work
            .epoch
            .checked_add(1)
            .expect("Ika video epoch exhausted");
        work.pixels = 0;
    }

    pub fn end_frame(&self) {
        let (lock, changed) = &*self.shared;
        let mut work = lock.lock().expect("Ika video work");
        let epoch = work.epoch;
        if epoch == 0 {
            return;
        }
        let Work { cursors, order, .. } = &mut *work;
        cursors.retain(|_, cursor| {
            if cursor.seen != epoch {
                cursor.generation.fetch_add(1, Ordering::Release);
                false
            } else {
                true
            }
        });
        order.retain(|key| cursors.contains_key(key));
        changed.notify_all();
    }

    /// Preview returns the latest available sample, if any. Export waits for the
    /// specific target and reports errors instead of presenting a stale sample.
    pub fn sample(
        &self,
        source: &Source,
        cursor: &str,
        time: Time,
        mode: Mode,
    ) -> Result<Option<Sample>, String> {
        let (lock, changed) = &*self.shared;
        let mut work = lock.lock().expect("Ika video work");
        let lookup = CursorLookup(&source.key, cursor);
        let target = Target { time, mode };
        let epoch = work.epoch;
        let w = &mut *work;
        let slot = if let Some(slot) = w.cursors.get_mut(&lookup as &dyn CursorKeyRef) {
            if slot.seen != epoch {
                super::reserve_frame(&mut w.pixels, source.metadata)?;
                slot.seen = epoch;
            }
            slot
        } else {
            super::reserve_frame(&mut w.pixels, source.metadata)?;
            let key = CursorKey(source.key.clone(), Arc::from(cursor));
            w.order.push_back(key.clone());
            let slot = w.cursors.entry(key).or_default();
            slot.seen = epoch;
            slot
        };
        if slot.requested != Some(target) {
            let generation = if mode != Mode::Playback
                || slot
                    .requested
                    .is_none_or(|previous| previous.mode != mode || !within_forward_window(previous.time, time))
            {
                slot.result = slot.result.take().filter(Result::is_ok);
                slot.generation.fetch_add(1, Ordering::AcqRel) + 1
            } else {
                slot.generation.load(Ordering::Acquire)
            };
            slot.requested = Some(target);
            slot.pending = Some(Request {
                source: source.clone(),
                target,
                control: DecodeControl::new(generation, slot.generation.clone()),
            });
            changed.notify_all();
        }
        if mode != Mode::Export {
            return slot.result.clone().transpose();
        }
        loop {
            let slot = work
                .cursors
                .get(&lookup as &dyn CursorKeyRef)
                .filter(|slot| slot.requested == Some(target))
                .ok_or("video request was superseded")?;
            if !slot.running && slot.pending.is_none() {
                return slot.result.clone().transpose();
            }
            work = changed.wait(work).expect("Ika video completion");
        }
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        let (lock, changed) = &*self.shared;
        let mut work = lock.lock().expect("Ika video work");
        work.stopped = true;
        for slot in work.cursors.values() {
            slot.generation.fetch_add(1, Ordering::Release);
        }
        changed.notify_all();
    }
}

fn decode(shared: Arc<Shared>, backend: DecoderBackend) {
    let (lock, changed) = &*shared;
    let mut sessions: Vec<(CursorKey, Session)> = Vec::new();
    loop {
        let (key, request) = {
            let mut work = lock.lock().expect("Ika video work");
            loop {
                if work.stopped {
                    return;
                }
                if let Some(expired) = sessions
                    .iter()
                    .position(|(key, _)| !work.cursors.contains_key(key))
                {
                    let expired = sessions.remove(expired);
                    drop(work);
                    drop(expired);
                    work = lock.lock().expect("Ika video work");
                    continue;
                }
                if let Some(index) = work.order.iter().position(|key| {
                    work.cursors
                        .get(key)
                        .is_some_and(|slot| slot.pending.is_some())
                }) {
                    let key = work.order.remove(index).expect("queued video cursor");
                    work.order.push_back(key.clone());
                    let slot = work.cursors.get_mut(&key).expect("queued video cursor");
                    slot.running = true;
                    break (key, slot.pending.take().expect("queued video sample"));
                }
                work = changed.wait(work).expect("Ika video request");
            }
        };
        let result = sample(&mut sessions, key.clone(), &request, &backend);
        let wake = {
            let mut work = lock.lock().expect("Ika video work");
            if request.control.superseded() {
                if let Some(slot) = work.cursors.get_mut(&key) {
                    slot.running = false;
                }
                changed.notify_all();
                continue;
            }
            let Some(slot) = work.cursors.get_mut(&key) else {
                continue;
            };
            slot.running = false;
            slot.result = Some(result);
            changed.notify_all();
            work.wake.clone()
        };
        if let Some(wake) = wake {
            wake();
        }
    }
}

struct Session {
    decoder: VideoDecoderSession,
    cached: Option<Sample>,
    converter: Option<RgbFrameConverter>,
    software: bool,
}

impl Session {
    fn open(request: &Request, backend: DecoderBackend) -> Result<Self, String> {
        let software = matches!(backend, DecoderBackend::Software);
        Ok(Self {
            decoder: open(
                &request.source.asset,
                backend,
                Some(request.control.clone()),
            )?,
            cached: None,
            converter: None,
            software,
        })
    }
}

fn open(
    asset: &AssetSnapshot,
    backend: DecoderBackend,
    control: Option<DecodeControl>,
) -> Result<VideoDecoderSession, String> {
    VideoDecoderSession::open_with_pixel_limit(
        asset,
        0,
        |_| Ok(backend),
        control,
        Some(pixel_limit(asset)),
    )
}

fn pixel_limit(asset: &AssetSnapshot) -> i64 {
    if asset.path().extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("braw")
            || (cfg!(any(target_os = "linux", target_os = "macos", windows))
                && extension.eq_ignore_ascii_case("r3d"))
    }) {
        return super::FRAME_PIXEL_BUDGET as i64;
    }
    MAX_PIXELS
}

fn sample(
    sessions: &mut Vec<(CursorKey, Session)>,
    key: CursorKey,
    request: &Request,
    backend: &DecoderBackend,
) -> Result<Sample, String> {
    // Use the last slot for overflow so stable layers keep their decoders warm.
    let index = sessions
        .iter()
        .position(|(cached, _)| *cached == key)
        .unwrap_or_else(|| sessions.len().min(MAX_WARM_SESSIONS - 1));
    let cached = (index < sessions.len()).then(|| sessions.remove(index));
    let mut session = if let Some((_, session)) = cached.filter(|(cached, _)| *cached == key) {
        session
    } else {
        Session::open(request, backend.clone()).or_else(|error| {
            if matches!(backend, DecoderBackend::Software) || request.control.superseded() {
                return Err(error);
            }
            Session::open(request, DecoderBackend::Software)
        })?
    };
    let result = match decode_sample(&mut session, request) {
        Err(_) if !session.software && !request.control.superseded() => {
            session = Session::open(request, DecoderBackend::Software)?;
            decode_sample(&mut session, request)
        }
        result => result,
    };
    if result.is_ok() || request.control.superseded() {
        sessions.insert(index, (key, session));
    }
    result
}

fn decode_sample(session: &mut Session, request: &Request) -> Result<Sample, String> {
    session.decoder.update_io_control(request.control.clone());
    let mode = if matches!(request.target.mode, Mode::Playback | Mode::Export)
        && session
            .cached
            .as_ref()
            .is_some_and(|cached| within_forward_window(cached.position, request.target.time))
    {
        if request.target.mode == Mode::Export {
            DecodeMode::ContinuousAccurate
        } else {
            DecodeMode::Continuous
        }
    } else {
        DecodeMode::Accurate
    };
    let cached: Option<DecodedVisual> = session
        .cached
        .as_ref()
        .map(|sample| (sample.position, sample.frame.clone()));
    let outcome = session.decoder.frame(
        request.target.time,
        cached,
        [Some(&request.control), None],
        mode,
    )?;
    let DecodeOutcome::Frame(Some(frame)) = outcome else {
        return Err("video decode was superseded or produced no frame".into());
    };
    if [frame.1.native().width(), frame.1.native().height()] != request.source.metadata.coded_size {
        return Err("video changed coded dimensions during playback".into());
    }
    #[cfg(target_os = "android")]
    if frame.1.native().format() == ffmpeg_next::format::Pixel::MEDIACODEC {
        frame.1.prepare_android(|| request.control.superseded())?;
    }
    if let Some(cached) = session
        .cached
        .as_ref()
        .filter(|cached| cached.frame.id() == frame.1.id())
    {
        return Ok(cached.clone());
    }
    let native = frame.1.native();
    let software_frame = native
        .format()
        .descriptor()
        .is_some_and(|descriptor| unsafe {
            (*descriptor.as_ptr()).flags & ffmpeg_next::sys::AV_PIX_FMT_FLAG_HWACCEL as u64 == 0
        });
    let rgba = if session.software || software_frame {
        if session.converter.is_none() {
            session.converter = Some(RgbFrameConverter::new(ffmpeg_next::format::Pixel::RGBA)?);
        }
        let converter = session.converter.as_mut().expect("open video converter");
        Some(
            converter
                .rgba(frame.1.native(), request.source.metadata.rotation)?
                .into(),
        )
    } else {
        use ffmpeg_next::format::Pixel;
        if matches!(
            native.format(),
            Pixel::VIDEOTOOLBOX | Pixel::CUDA | Pixel::VAAPI
        ) && let Some(frames) = hw_frames_context(native)
        {
            let format = frames.sw_format;
            if !matches!(Pixel::from(format), Pixel::NV12 | Pixel::P010LE)
                && !(cfg!(target_os = "linux")
                    && format == ffmpeg_next::sys::AVPixelFormat::AV_PIX_FMT_RGBA64LE)
            {
                return Err("unsupported hardware video surface format".into());
            }
        }
        None
    };
    let sample = Sample {
        position: frame.0,
        frame: frame.1,
        rgba,
    };
    session.cached = Some(sample.clone());
    Ok(sample)
}
