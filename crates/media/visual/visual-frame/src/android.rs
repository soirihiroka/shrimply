//! Bounded decoder surfaces. Images stay acquired until the final GPU reader
//! releases its VideoFrame; retaining an AHardwareBuffer alone is insufficient
//! because the producer could otherwise overwrite its pixels.
use ffmpeg_next::{self as ffmpeg, format::Pixel, frame::Video, sys};
use ndk::{
    hardware_buffer::{HardwareBuffer, HardwareBufferRef, HardwareBufferUsage},
    media::image_reader::{AcquireResult, Image, ImageFormat, ImageReader},
    native_window::NativeWindow,
};
use std::{
    os::fd::OwnedFd,
    ptr,
    sync::{
        Arc, Condvar, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const IMAGE_TIMEOUT: Duration = Duration::from_secs(5);
const CANCEL_POLL_INTERVAL: Duration = Duration::from_millis(10);
const NANOSECONDS_PER_MICROSECOND: i64 = 1_000;
// Covers the active producer slot, published live frame, in-flight GPU reads,
// and latest-image replacement without stalling the camera HAL.
const LIVE_SURFACE_MAX_IMAGES: i32 = 6;

unsafe extern "C" {
    fn av_mediacodec_render_buffer_at_time(buffer: *mut std::ffi::c_void, time: i64) -> i32;
}

pub(crate) struct DecoderOutput {
    pool: Arc<AndroidFramePool>,
    pub(crate) image: OnceLock<Result<AndroidImage, String>>,
}

impl DecoderOutput {
    pub(crate) fn new(pool: Arc<AndroidFramePool>) -> Self {
        Self {
            pool,
            image: OnceLock::new(),
        }
    }
}

impl crate::VideoFrame {
    /// Only the selected output reaches ImageReader. Dropping intervening codec
    /// frames discards them without scheduling hardware images or waiting on the
    /// consumer, preserving the shared decoder's exact frame-selection policy.
    pub fn prepare_android(&self, cancelled: impl Fn() -> bool) -> Result<(), String> {
        let output = self
            .android
            .as_ref()
            .ok_or("Frame has no Android decoder output")?;
        output
            .image
            .get_or_init(|| {
                if cancelled() {
                    return Err("preview request superseded".into());
                }
                let timestamp = unsafe { ffmpeg_next::sys::av_gettime_relative() }
                    .checked_mul(NANOSECONDS_PER_MICROSECOND)
                    .ok_or("Decoder render clock overflow")?;
                let buffer = unsafe { (*self.native.as_ptr()).data[3] };
                let result =
                    unsafe { av_mediacodec_render_buffer_at_time(buffer.cast(), timestamp) };
                if result < 0 {
                    return Err(format!(
                        "Render decoded hardware buffer: {}",
                        ffmpeg_next::Error::from(result)
                    ));
                }
                let image = output
                    .pool
                    .acquire(timestamp, cancelled)?
                    .ok_or("preview request superseded")?;
                let description = image.buffer().describe();
                if description.width < self.native.width()
                    || description.height < self.native.height()
                {
                    return Err("Decoded hardware buffer is smaller than the video frame".into());
                }
                Ok(image)
            })
            .as_ref()
            .map(|_| ())
            .map_err(Clone::clone)
    }
}

struct NativeReader(ImageReader);
// Reader operations and destruction are serialized by AndroidFramePool's mutex.
// The listener only signals its own independent notification state.
unsafe impl Send for NativeReader {}

type AllocationSize = dyn Fn(&HardwareBuffer) -> Result<u64, String> + Send + Sync;

pub struct AndroidFramePool {
    reader: Mutex<NativeReader>,
    ready: Arc<(Mutex<u64>, Condvar)>,
    allocation_size: Box<AllocationSize>,
    producer_claimed: AtomicBool,
}

impl AndroidFramePool {
    /// `allocation_size` queries the consuming GPU's native allocation size.
    /// This keeps opaque decoder allocations in the same memory budget as other
    /// decoded frames, without estimating an unknown private pixel format.
    pub fn new(
        width: u32,
        height: u32,
        maximum_images: u32,
        allocation_size: impl Fn(&HardwareBuffer) -> Result<u64, String> + Send + Sync + 'static,
    ) -> Result<Arc<Self>, String> {
        if width == 0 || height == 0 || maximum_images < 2 {
            return Err(
                "Decoder image pool requires positive dimensions and at least two images".into(),
            );
        }
        let mut reader = ImageReader::new_with_usage(
            i32::try_from(width).map_err(|_| "Decoder width exceeds Android limits")?,
            i32::try_from(height).map_err(|_| "Decoder height exceeds Android limits")?,
            ImageFormat::PRIVATE,
            HardwareBufferUsage::GPU_SAMPLED_IMAGE,
            i32::try_from(maximum_images)
                .map_err(|_| "Decoder image limit exceeds Android limits")?,
        )
        .map_err(|error| format!("Create decoder ImageReader: {error}"))?;
        let ready = Arc::new((Mutex::new(0_u64), Condvar::new()));
        let notification = ready.clone();
        reader
            .set_image_listener(Box::new(move |_| {
                let (generation, ready) = &*notification;
                let mut generation = generation
                    .lock()
                    .expect("Decoder image notification poisoned");
                *generation = generation
                    .checked_add(1)
                    .expect("Decoder image generation overflow");
                ready.notify_all();
            }))
            .map_err(|error| format!("Observe decoder images: {error}"))?;
        Ok(Arc::new(Self {
            reader: Mutex::new(NativeReader(reader)),
            ready,
            allocation_size: Box::new(allocation_size),
            producer_claimed: AtomicBool::new(false),
        }))
    }

    /// A pool belongs to one decoder for its entire lifetime, including frames
    /// retained after that decoder closes. Reopening requires a fresh pool.
    pub fn claim_decoder(&self) -> Result<(), String> {
        self.producer_claimed
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| ())
            .map_err(|_| "Each MediaCodec session requires its own hardware image pool".into())
    }

    pub fn window(&self) -> Result<NativeWindow, String> {
        self.reader
            .lock()
            .expect("Decoder image reader poisoned")
            .0
            .window()
            .map_err(|error| format!("Get decoder output window: {error}"))
    }

    /// Match the explicit render timestamp, discarding late images from a
    /// superseded seek. Cancellation never turns an old image into a new frame.
    pub fn acquire(
        self: &Arc<Self>,
        timestamp: i64,
        cancelled: impl Fn() -> bool,
    ) -> Result<Option<AndroidImage>, String> {
        let deadline = Instant::now() + IMAGE_TIMEOUT;
        loop {
            if cancelled() {
                return Ok(None);
            }
            let (generation, ready) = &*self.ready;
            let observed = *generation
                .lock()
                .expect("Decoder image notification poisoned");
            let reader = self.reader.lock().expect("Decoder image reader poisoned");
            // We only query metadata here. The GPU waits on the acquire fence
            // before sampling from the underlying hardware buffer.
            let next = unsafe { reader.0.acquire_next_image_async() }
                .map_err(|error| format!("Acquire decoder image: {error}"))?;
            drop(reader);
            match next {
                AcquireResult::Image((image, ready)) => {
                    let image = ImageLease { image: Some(image), ready };
                    let actual = image.get().timestamp().map_err(|error| format!("Read decoder image timestamp: {error}"))?;
                    if actual != timestamp { continue; }
                    let buffer = image.get().hardware_buffer().map_err(|error| format!("Get decoder hardware buffer: {error}"))?.acquire();
                    let bytes = (self.allocation_size)(&buffer)?;
                    if bytes == 0 { return Err("Decoder hardware buffer has no allocation".into()); }
                    return Ok(Some(AndroidImage {
                        _image: image,
                        buffer,
                        _owner: self.clone(),
                        bytes,
                    }));
                }
                AcquireResult::MaxImagesAcquired => return Err("Decoder image pool is full; release retained GPU frames before decoding more images".into()),
                AcquireResult::NoBufferAvailable => {},
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err("Timed out waiting for the decoded hardware image".into());
            }
            let generation = generation
                .lock()
                .expect("Decoder image notification poisoned");
            if *generation == observed {
                drop(
                    ready
                        .wait_timeout(generation, remaining.min(CANCEL_POLL_INTERVAL))
                        .expect("Wait for decoder image"),
                );
            }
        }
    }
}

struct ImageLease {
    image: Option<Image>,
    ready: Option<OwnedFd>,
}

impl ImageLease {
    fn get(&self) -> &Image {
        self.image.as_ref().expect("leased Android image")
    }
}

impl Drop for ImageLease {
    fn drop(&mut self) {
        if let Some(ready) = self.ready.take() {
            // A stale or cancelled image can be returned before the producer
            // finishes writing. Transfer the fence back with the image.
            self.image
                .take()
                .expect("leased Android image")
                .delete_async(ready);
        }
    }
}

pub struct AndroidImage {
    // Field order matters: return the acquired image before deleting its reader.
    _image: ImageLease,
    buffer: HardwareBufferRef,
    _owner: Arc<dyn std::any::Any + Send + Sync>,
    bytes: u64,
}
// Acquired images stay immutable until all CPU and GPU readers release them.
// Native buffer references and the reader outlive their use of the image.
unsafe impl Send for AndroidImage {}
unsafe impl Sync for AndroidImage {}

impl AndroidImage {
    pub fn buffer(&self) -> &HardwareBuffer {
        &self.buffer
    }
    pub fn ready_fence(&self) -> Result<Option<OwnedFd>, String> {
        self._image
            .ready
            .as_ref()
            .map(OwnedFd::try_clone)
            .transpose()
            .map_err(|error| format!("Share decoder image fence: {error}"))
    }
    pub fn has_alpha(&self) -> bool {
        use ndk::hardware_buffer_format::HardwareBufferFormat::*;
        matches!(
            self.buffer.describe().format,
            R8G8B8A8_UNORM | R16G16B16A16_FLOAT | R10G10B10A2_UNORM
        )
    }
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
    pub fn crop_rect(&self) -> Result<[i32; 4], String> {
        let crop = self
            ._image
            .get()
            .crop_rect()
            .map_err(|error| format!("Read decoder crop: {error}"))?;
        Ok([crop.left, crop.top, crop.right, crop.bottom])
    }
}

/// Zero-copy GPU-sampled camera/video capture surface backed by `AImageReader`.
pub struct AndroidLiveSurface {
    // `(active, in_flight)` ensures `AImageReader` stays alive and its listener
    // closure is never freed or reentrantly deleted while a Binder callback runs.
    gate: Arc<(Mutex<(bool, usize)>, Condvar)>,
    reader: Arc<Mutex<NativeReader>>,
}

struct InFlightGuard(Arc<(Mutex<(bool, usize)>, Condvar)>);

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        let (lock, ready) = &*self.0;
        let mut state = lock.lock().expect("Live preview callback gate poisoned");
        state.1 -= 1;
        if state.1 == 0 && !state.0 {
            ready.notify_all();
        }
    }
}

impl AndroidLiveSurface {
    pub fn new(
        width: u32,
        height: u32,
        format: ImageFormat,
        should_publish: impl Fn() -> bool + Send + Sync + 'static,
        on_frame: impl Fn(Arc<AndroidImage>) + Send + Sync + 'static,
    ) -> Result<(Self, NativeWindow), String> {
        let width_i32 = i32::try_from(width)
            .ok()
            .filter(|&value| value > 0)
            .ok_or("Live preview width is invalid")?;
        let height_i32 = i32::try_from(height)
            .ok()
            .filter(|&value| value > 0)
            .ok_or("Live preview height is invalid")?;
        let mut usage = HardwareBufferUsage::GPU_SAMPLED_IMAGE;
        if format == ImageFormat::RGBA_8888 {
            usage |= HardwareBufferUsage::GPU_COLOR_OUTPUT;
        }
        let reader = ImageReader::new_with_usage(
            width_i32,
            height_i32,
            format,
            usage,
            LIVE_SURFACE_MAX_IMAGES,
        )
        .map_err(|error| format!("Create live preview ImageReader: {error}"))?;
        let window = reader
            .window()
            .map_err(|error| format!("Get live preview window: {error}"))?;
        let gate = Arc::new((Mutex::new((true, 0_usize)), Condvar::new()));
        let reader = Arc::new(Mutex::new(NativeReader(reader)));
        let weak_reader = Arc::downgrade(&reader);
        let listener_gate = gate.clone();
        reader
            .lock()
            .expect("Live preview image reader poisoned")
            .0
            .set_image_listener(Box::new(move |native_reader| {
                {
                    let mut state = listener_gate
                        .0
                        .lock()
                        .expect("Live preview callback gate poisoned");
                    if !state.0 {
                        return;
                    }
                    state.1 += 1;
                }
                let _guard = InFlightGuard(listener_gate.clone());
                // Always drain the latest image so the producer surface never stalls
                // when live preview is toggled off in settings.
                let Ok(AcquireResult::Image(image)) = native_reader.acquire_latest_image() else {
                    return;
                };
                if !should_publish() {
                    return;
                }
                let Some(owner) = weak_reader.upgrade() else {
                    return;
                };
                let Ok(buffer) = image.hardware_buffer().map(|buffer| buffer.acquire()) else {
                    return;
                };
                on_frame(Arc::new(AndroidImage {
                    _image: ImageLease {
                        image: Some(image),
                        ready: None,
                    },
                    buffer,
                    _owner: owner,
                    bytes: 0,
                }));
            }))
            .map_err(|error| format!("Observe live preview images: {error}"))?;
        Ok((Self { gate, reader }, window))
    }
}

impl Drop for AndroidLiveSurface {
    fn drop(&mut self) {
        let (lock, ready) = &*self.gate;
        let mut state = lock.lock().expect("Live preview callback gate poisoned");
        state.0 = false;
        while state.1 > 0 {
            state = ready
                .wait(state)
                .expect("Live preview callback gate poisoned");
        }
        // `self.reader` remains held until `in_flight == 0`, guaranteeing no
        // callback can drop the final reader reference or outlive `image_cb`.
    }
}

struct Hardware(*mut sys::AVBufferRef);
impl Drop for Hardware {
    fn drop(&mut self) {
        unsafe { sys::av_buffer_unref(&mut self.0) };
    }
}

pub fn encoder_surface(
    encoder: &mut ffmpeg::codec::encoder::video::Video,
) -> Result<NativeWindow, String> {
    let mut hardware = Hardware(ptr::null_mut());
    let mut options = ffmpeg::Dictionary::new();
    options.set("create_window", "1");
    let mut raw_options = unsafe { options.disown() };
    let result = unsafe {
        sys::av_hwdevice_ctx_create(
            &mut hardware.0,
            sys::AVHWDeviceType::AV_HWDEVICE_TYPE_MEDIACODEC,
            ptr::null(),
            raw_options,
            0,
        )
    };
    unsafe { sys::av_dict_free(&mut raw_options) };
    if result < 0 {
        return Err(format!(
            "Create MediaCodec encoder surface: {}",
            ffmpeg::Error::from(result)
        ));
    }
    let device = unsafe { &*(*hardware.0).data.cast::<sys::AVHWDeviceContext>() };
    let native = unsafe { &*device.hwctx.cast::<sys::AVMediaCodecDeviceContext>() };
    let window = std::ptr::NonNull::new(native.native_window.cast())
        .ok_or("MediaCodec did not create an encoder input surface")?;
    let window = unsafe { NativeWindow::clone_from_ptr(window) };
    window
        .set_buffers_geometry(encoder.width() as i32, encoder.height() as i32, None)
        .map_err(|error| format!("Set encoder surface dimensions: {error}"))?;
    // Move our sole device reference into the codec context. NativeWindow
    // also owns a reference and can outlive the encoder during teardown.
    unsafe {
        (*encoder.as_mut_ptr()).hw_device_ctx = std::mem::replace(&mut hardware.0, ptr::null_mut())
    };
    Ok(window)
}

pub fn encoder_submission(width: u32, height: u32) -> Result<Video, String> {
    let mut frame = Video::empty();
    frame.set_format(Pixel::MEDIACODEC);
    frame.set_width(width);
    frame.set_height(height);
    unsafe {
        let buffer = sys::av_buffer_alloc(1);
        if buffer.is_null() {
            return Err("Allocate encoder submission reference".into());
        }
        (*frame.as_mut_ptr()).buf[0] = buffer;
        (*frame.as_mut_ptr()).data[0] = (*buffer).data;
    }
    Ok(frame)
}
