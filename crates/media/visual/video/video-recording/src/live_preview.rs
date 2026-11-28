//! Shared live video-recording frames for track-order preview compositing.
use shrimply_math_core::Time;
use std::sync::{
    Arc, Mutex, OnceLock, Weak,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use uuid::Uuid;

const BYTES_PER_PIXEL: usize = 4;

static ENABLED: AtomicBool = AtomicBool::new(true);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static GENERATION: AtomicU64 = AtomicU64::new(0);
static NEXT_SERIAL: AtomicU64 = AtomicU64::new(1);

type Waker = dyn Fn() + Send + Sync;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PixelFormat {
    Rgba,
    Rgbx,
    Bgra,
    Bgrx,
}

/// Tightly packed, top-down, unpremultiplied RGBA8888 live recording frame.
pub struct LivePreviewFrame {
    pub serial: u64,
    pub width: u32,
    pub height: u32,
    pub rotation_degrees: i32,
    pub rgba: Arc<[u8]>,
}

#[derive(Clone)]
struct ActiveRecording {
    track_id: Uuid,
    start: Time,
    stop_at: Option<Time>,
    frame: Option<Arc<LivePreviewFrame>>,
}

#[derive(Default)]
struct State {
    active: Option<ActiveRecording>,
    wakers: Vec<Weak<Waker>>,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(State::default()))
}

fn notify(wakers: Vec<Arc<Waker>>) {
    for waker in wakers {
        waker();
    }
}

fn collect_wakers(guard: &mut State) -> Vec<Arc<Waker>> {
    let mut live = Vec::with_capacity(guard.wakers.len());
    guard.wakers.retain(|waker| match waker.upgrade() {
        Some(strong) => {
            live.push(strong);
            true
        }
        None => false,
    });
    live
}

pub fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

pub fn is_capturing() -> bool {
    ENABLED.load(Ordering::Relaxed) && ACTIVE.load(Ordering::Relaxed)
}

pub fn register_waker(waker: Weak<Waker>) {
    let mut guard = state().lock().expect("live recording preview poisoned");
    guard.wakers.retain(|existing| existing.strong_count() > 0);
    guard.wakers.push(waker);
}

pub fn set_enabled(enabled: bool) {
    if ENABLED.swap(enabled, Ordering::AcqRel) == enabled {
        return;
    }
    GENERATION.fetch_add(1, Ordering::AcqRel);
    let wakers = {
        let mut guard = state().lock().expect("live recording preview poisoned");
        collect_wakers(&mut guard)
    };
    notify(wakers);
}

pub fn begin(track_id: Uuid, start: Time, stop_at: Option<Time>) {
    ACTIVE.store(true, Ordering::Release);
    GENERATION.fetch_add(1, Ordering::AcqRel);
    let wakers = {
        let mut guard = state().lock().expect("live recording preview poisoned");
        guard.active = Some(ActiveRecording {
            track_id,
            start,
            stop_at,
            frame: None,
        });
        collect_wakers(&mut guard)
    };
    notify(wakers);
}

pub fn clear() {
    ACTIVE.store(false, Ordering::Release);
    let wakers = {
        let mut guard = state().lock().expect("live recording preview poisoned");
        if guard.active.take().is_none() {
            return;
        }
        GENERATION.fetch_add(1, Ordering::AcqRel);
        collect_wakers(&mut guard)
    };
    notify(wakers);
}

pub fn current_at(position: Time) -> Option<(Uuid, Arc<LivePreviewFrame>)> {
    if !ENABLED.load(Ordering::Acquire) || !ACTIVE.load(Ordering::Acquire) {
        return None;
    }
    let guard = state().lock().expect("live recording preview poisoned");
    let active = guard.active.as_ref()?;
    if position < active.start || active.stop_at.is_some_and(|stop| position >= stop) {
        return None;
    }
    Some((active.track_id, active.frame.clone()?))
}

fn store_frame(width: u32, height: u32, rotation_degrees: i32, rgba: Vec<u8>) {
    let Some(expected) = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(BYTES_PER_PIXEL))
    else {
        return;
    };
    if expected == 0 || rgba.len() != expected {
        return;
    }
    let frame = Arc::new(LivePreviewFrame {
        serial: NEXT_SERIAL.fetch_add(1, Ordering::Relaxed),
        width,
        height,
        rotation_degrees,
        rgba: Arc::from(rgba),
    });
    let wakers = {
        let mut guard = state().lock().expect("live recording preview poisoned");
        let Some(active) = guard.active.as_mut() else {
            return;
        };
        active.frame = Some(frame);
        GENERATION.fetch_add(1, Ordering::AcqRel);
        collect_wakers(&mut guard)
    };
    notify(wakers);
}

pub fn publish_pixels(
    width: u32,
    height: u32,
    stride: i32,
    format: PixelFormat,
    rotation_degrees: i32,
    bytes: &[u8],
) {
    if !is_capturing() || width == 0 || height == 0 {
        return;
    }
    let bottom_up = stride < 0;
    let stride = stride.unsigned_abs() as usize;
    let width_usize = width as usize;
    let height_usize = height as usize;
    let Some(row_bytes) = width_usize.checked_mul(BYTES_PER_PIXEL) else {
        return;
    };
    let Some(required) = stride
        .checked_mul(height_usize - 1)
        .and_then(|offset| offset.checked_add(row_bytes))
    else {
        return;
    };
    if stride < row_bytes || bytes.len() < required {
        return;
    }
    let Some(total) = row_bytes.checked_mul(height_usize) else {
        return;
    };
    let mut rgba = vec![0_u8; total];
    for row in 0..height_usize {
        let src_row = if bottom_up {
            height_usize - 1 - row
        } else {
            row
        };
        let src = &bytes[src_row * stride..src_row * stride + row_bytes];
        let dst = &mut rgba[row * row_bytes..(row + 1) * row_bytes];
        match format {
            PixelFormat::Rgba => dst.copy_from_slice(src),
            PixelFormat::Rgbx => {
                for (dst, src) in dst
                    .chunks_exact_mut(BYTES_PER_PIXEL)
                    .zip(src.chunks_exact(BYTES_PER_PIXEL))
                {
                    dst[0] = src[0];
                    dst[1] = src[1];
                    dst[2] = src[2];
                    dst[3] = u8::MAX;
                }
            }
            PixelFormat::Bgra => {
                for (dst, src) in dst
                    .chunks_exact_mut(BYTES_PER_PIXEL)
                    .zip(src.chunks_exact(BYTES_PER_PIXEL))
                {
                    dst[0] = src[2];
                    dst[1] = src[1];
                    dst[2] = src[0];
                    dst[3] = src[3];
                }
            }
            PixelFormat::Bgrx => {
                for (dst, src) in dst
                    .chunks_exact_mut(BYTES_PER_PIXEL)
                    .zip(src.chunks_exact(BYTES_PER_PIXEL))
                {
                    dst[0] = src[2];
                    dst[1] = src[1];
                    dst[2] = src[0];
                    dst[3] = u8::MAX;
                }
            }
        }
    }
    store_frame(width, height, rotation_degrees, rgba);
}

#[allow(clippy::too_many_arguments)]
pub fn publish_yuv420(
    width: u32,
    height: u32,
    rotation_degrees: i32,
    y_plane: &[u8],
    y_stride: usize,
    u_plane: &[u8],
    u_stride: usize,
    u_pixel_stride: usize,
    v_plane: &[u8],
    v_stride: usize,
    v_pixel_stride: usize,
) {
    if !is_capturing() || width == 0 || height == 0 || u_pixel_stride == 0 || v_pixel_stride == 0 {
        return;
    }
    let width_usize = width as usize;
    let height_usize = height as usize;
    let chroma_w = width_usize.div_ceil(2);
    let chroma_h = height_usize.div_ceil(2);
    let plane_ok = |len: usize, row_stride: usize, pixel_stride: usize, w: usize, h: usize| {
        row_stride
            .checked_mul(h - 1)
            .and_then(|offset| (w - 1).checked_mul(pixel_stride)?.checked_add(offset))
            .is_some_and(|last| last < len)
    };
    if !plane_ok(y_plane.len(), y_stride, 1, width_usize, height_usize)
        || !plane_ok(u_plane.len(), u_stride, u_pixel_stride, chroma_w, chroma_h)
        || !plane_ok(v_plane.len(), v_stride, v_pixel_stride, chroma_w, chroma_h)
    {
        return;
    }
    let Some(total) = width_usize
        .checked_mul(height_usize)
        .and_then(|pixels| pixels.checked_mul(BYTES_PER_PIXEL))
    else {
        return;
    };
    let mut rgba = vec![0_u8; total];
    for row in 0..height_usize {
        let y_row = row * y_stride;
        let uv_row = row / 2;
        let u_row = uv_row * u_stride;
        let v_row = uv_row * v_stride;
        let dst_row = &mut rgba
            [row * width_usize * BYTES_PER_PIXEL..(row + 1) * width_usize * BYTES_PER_PIXEL];
        for col in 0..width_usize {
            let uv_col = col / 2;
            let y = i32::from(y_plane[y_row + col]);
            let u = i32::from(u_plane[u_row + uv_col * u_pixel_stride]) - 128;
            let v = i32::from(v_plane[v_row + uv_col * v_pixel_stride]) - 128;
            let r = (y + ((359 * v) >> 8)).clamp(0, 255) as u8;
            let g = (y - ((88 * u + 183 * v) >> 8)).clamp(0, 255) as u8;
            let b = (y + ((454 * u) >> 8)).clamp(0, 255) as u8;
            let offset = col * BYTES_PER_PIXEL;
            dst_row[offset] = r;
            dst_row[offset + 1] = g;
            dst_row[offset + 2] = b;
            dst_row[offset + 3] = u8::MAX;
        }
    }
    store_frame(width, height, rotation_degrees, rgba);
}
