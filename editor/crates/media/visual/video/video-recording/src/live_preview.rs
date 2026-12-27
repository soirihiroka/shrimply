//! Shared live video preview registry keyed per timeline item.
use panko::Vec2;
use panko_core::Time;
use panko_geometry::Rect;
use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::sync::{
    Arc, Mutex, OnceLock, Weak,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use uuid::Uuid;

pub(crate) const BYTES_PER_PIXEL: usize = 4;

static ENABLED: AtomicBool = AtomicBool::new(true);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static GENERATION: AtomicU64 = AtomicU64::new(0);
static NEXT_SERIAL: AtomicU64 = AtomicU64::new(1);

type Waker = dyn Fn() + Send + Sync;
pub type FrameTap = dyn Fn(CapturedFrame) + Send + Sync;

#[derive(Clone)]
pub enum CapturedFrame {
    Pixels {
        width: u32,
        height: u32,
        display_size: (u32, u32),
        stride: i32,
        format: PixelFormat,
        bytes: Arc<[u8]>,
    },
}

impl CapturedFrame {
    pub fn dimensions(&self) -> (u32, u32) {
        match *self {
            Self::Pixels { width, height, .. } => (width, height),
        }
    }

    pub fn display_dimensions(&self) -> (u32, u32) {
        match *self {
            Self::Pixels { display_size, .. } => display_size,
        }
    }
}

pub fn oriented_size([width, height]: [u32; 2], rotation: i32) -> Vec2 {
    let size = Vec2::new(width as f32, height as f32).max(Vec2::ONE);
    if matches!(rotation.rem_euclid(360), 90 | 270) {
        Vec2::new(size.y, size.x)
    } else {
        size
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PixelFormat {
    Rgba,
    Rgbx,
    Bgra,
    BgraPremultiplied,
    Bgrx,
}

pub enum LivePreviewPixels {
    /// Tightly packed, top-down, unpremultiplied RGBA8888 pixels.
    Rgba(Vec<u8>),
    /// Backend-native zero-copy GPU image lease (DMA-BUF / D3D11 / IOSurface / AndroidImage).
    Native(Arc<dyn Any + Send + Sync>),
}

/// Live preview frame composited for a live video clip.
pub struct LivePreviewFrame {
    pub serial: u64,
    pub width: u32,
    pub height: u32,
    pub display_width: u32,
    pub display_height: u32,
    pub rotation_degrees: i32,
    pub pixels: LivePreviewPixels,
}

pub fn bounds_in_clip((width, height): (u32, u32), display: Vec2, fit_to_clip: bool) -> Rect {
    let clip = if width > 0 && height > 0 {
        Vec2::new(width as f32, height as f32)
    } else {
        display
    };
    let size = if fit_to_clip {
        display * (clip / display).min_element()
    } else {
        display
    };
    Rect::from_center_size(clip * 0.5, size)
}

struct ActiveRecording {
    track_id: Uuid,
    start: Time,
    stop_at: Option<Time>,
}

#[derive(Default)]
struct State {
    active: Option<ActiveRecording>,
    items: HashMap<Uuid, Arc<LivePreviewFrame>>,
    captures: HashMap<Uuid, u64>,
    recording_items: HashMap<Uuid, HashSet<Uuid>>,
    taps: HashMap<Uuid, Vec<Weak<FrameTap>>>,
    wakers: Vec<Weak<Waker>>,
}

fn contains_recording_item(recording_items: &HashMap<Uuid, HashSet<Uuid>>, item_id: Uuid) -> bool {
    recording_items
        .values()
        .any(|items| items.contains(&item_id))
}

impl State {
    fn is_item_recording(&self, item_id: Uuid) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| active.track_id == item_id)
            || contains_recording_item(&self.recording_items, item_id)
    }

    fn item_preview_enabled(&self, item_id: Uuid) -> bool {
        is_enabled() || !self.is_item_recording(item_id)
    }

    fn clear_hidden_frames(&mut self) {
        if !is_enabled() {
            if let Some(active) = &self.active {
                self.items.remove(&active.track_id);
            }
            let recording = &self.recording_items;
            self.items
                .retain(|item, _| !contains_recording_item(recording, *item));
        }
    }
}

fn lock_state() -> std::sync::MutexGuard<'static, State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE
        .get_or_init(|| Mutex::new(State::default()))
        .lock()
        .expect("live recording preview poisoned")
}

fn update_state(update: impl FnOnce(&mut State) -> bool) {
    let wakers = {
        let mut guard = lock_state();
        if !update(&mut guard) {
            return;
        }
        GENERATION.fetch_add(1, Ordering::AcqRel);
        collect_weak(&mut guard.wakers)
    };
    for waker in wakers {
        waker();
    }
}

fn collect_weak<T: ?Sized>(entries: &mut Vec<Weak<T>>) -> Vec<Arc<T>> {
    let mut live = Vec::with_capacity(entries.len());
    entries.retain(|entry| match entry.upgrade() {
        Some(strong) => {
            live.push(strong);
            true
        }
        None => false,
    });
    live
}

fn insert_weak<T: ?Sized>(entries: &mut Vec<Weak<T>>, entry: Weak<T>) -> bool {
    entries.retain(|existing| existing.strong_count() > 0);
    if entries.iter().any(|existing| existing.ptr_eq(&entry)) {
        return false;
    }
    entries.push(entry);
    true
}

pub fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

pub fn register_waker(waker: Weak<Waker>) {
    insert_weak(&mut lock_state().wakers, waker);
}

pub fn register_tap(item_id: Uuid, tap: Weak<FrameTap>) {
    let current = {
        let mut guard = lock_state();
        if !insert_weak(guard.taps.entry(item_id).or_default(), tap.clone()) {
            return;
        }
        guard
            .items
            .get(&item_id)
            .filter(|_| guard.captures.contains_key(&item_id))
            .cloned()
    };
    if let Some(frame) = current
        && let Some(tap) = tap.upgrade()
        && let LivePreviewPixels::Rgba(rgba) = &frame.pixels
        && let Ok(stride) = i32::try_from(u64::from(frame.width) * BYTES_PER_PIXEL as u64)
    {
        tap(CapturedFrame::Pixels {
            width: frame.width,
            height: frame.height,
            display_size: (frame.display_width, frame.display_height),
            stride,
            format: PixelFormat::Rgba,
            bytes: rgba.as_slice().into(),
        });
    }
}

pub fn set_enabled(enabled: bool) {
    if ENABLED.swap(enabled, Ordering::AcqRel) == enabled {
        return;
    }
    update_state(|state| {
        state.clear_hidden_frames();
        true
    });
}

pub fn item_frame(item_id: Uuid) -> Option<Arc<LivePreviewFrame>> {
    let guard = lock_state();
    guard
        .items
        .get(&item_id)
        .filter(|_| guard.item_preview_enabled(item_id))
        .cloned()
}

pub fn set_recording_items(owner: Uuid, items: HashSet<Uuid>) {
    update_state(|state| {
        let changed = if items.is_empty() {
            state.recording_items.remove(&owner).is_some()
        } else if state.recording_items.get(&owner) == Some(&items) {
            false
        } else {
            state.recording_items.insert(owner, items);
            true
        };
        if changed {
            state.clear_hidden_frames();
        }
        changed
    });
}

pub fn recording_frame(item_id: Uuid, needs_recording: bool) -> Option<Arc<LivePreviewFrame>> {
    if !is_enabled() {
        return None;
    }
    let guard = lock_state();
    (needs_recording || guard.is_item_recording(item_id))
        .then(|| guard.items.get(&item_id).cloned())
        .flatten()
}

pub fn clear_item(item_id: Uuid) {
    update_state(|state| {
        state.captures.remove(&item_id);
        state.items.remove(&item_id).is_some()
    });
}

#[derive(Clone, Copy)]
pub struct ItemCapture {
    item_id: Uuid,
    serial: u64,
}

impl ItemCapture {
    pub fn start(item_id: Uuid) -> Self {
        let serial = NEXT_SERIAL.fetch_add(1, Ordering::Relaxed);
        update_state(|state| {
            state.captures.insert(item_id, serial);
            state.items.remove(&item_id).is_some()
        });
        Self { item_id, serial }
    }

    pub fn finish(self) {
        update_state(|state| {
            if state.captures.get(&self.item_id) != Some(&self.serial) {
                return false;
            }
            state.captures.remove(&self.item_id);
            state.items.remove(&self.item_id).is_some()
        });
    }

    pub fn clear(self) {
        update_state(|state| {
            state.captures.get(&self.item_id) == Some(&self.serial)
                && state.items.remove(&self.item_id).is_some()
        });
    }

    pub fn publish_rgba(
        self,
        (width, height): (u32, u32),
        (display_width, display_height): (u32, u32),
        rgba: Vec<u8>,
        rotation_degrees: i32,
    ) {
        store_item_frame(
            self.item_id,
            self.serial,
            build_frame(
                width,
                height,
                display_width,
                display_height,
                LivePreviewPixels::Rgba(rgba),
                rotation_degrees,
            ),
        );
    }
}

#[cfg(all(test, feature = "capture", any(target_os = "linux", windows)))]
#[test]
fn stale_capture_cannot_replace_or_clear_the_current_preview() {
    let item_id = Uuid::new_v4();
    let old = ItemCapture::start(item_id);
    let current = ItemCapture::start(item_id);
    current.publish((1, 1), (1, 1), 4, PixelFormat::Rgba, &[0, 255, 0, 255]);
    let serial = item_frame(item_id).unwrap().serial;
    old.publish((1, 1), (1, 1), 4, PixelFormat::Rgba, &[255, 0, 0, 255]);
    old.finish();
    assert_eq!(item_frame(item_id).unwrap().serial, serial);
    current.finish();
    assert!(item_frame(item_id).is_none());
}

fn store_item_frame(item_id: Uuid, capture: u64, frame: Option<Arc<LivePreviewFrame>>) {
    let Some(frame) = frame else {
        return;
    };
    update_state(|state| {
        if !state.item_preview_enabled(item_id) || state.captures.get(&item_id) != Some(&capture) {
            return false;
        }
        state.items.insert(item_id, frame);
        true
    });
}

pub fn begin(track_id: Uuid, start: Time, stop_at: Option<Time>) {
    update_state(|state| {
        ACTIVE.store(true, Ordering::Release);
        state.active = Some(ActiveRecording {
            track_id,
            start,
            stop_at,
        });
        state.clear_hidden_frames();
        true
    });
}

pub fn clear(track_id: Uuid) {
    update_state(|state| {
        if state
            .active
            .take_if(|active| active.track_id == track_id)
            .is_none()
        {
            return false;
        }
        ACTIVE.store(false, Ordering::Release);
        true
    });
}

pub fn active_at(position: Time) -> Option<(Uuid, Arc<LivePreviewFrame>)> {
    if !ACTIVE.load(Ordering::Acquire) || !is_enabled() {
        return None;
    }
    let guard = lock_state();
    let active = guard.active.as_ref()?;
    if position < active.start || active.stop_at.is_some_and(|stop| position >= stop) {
        return None;
    }
    Some((active.track_id, guard.items.get(&active.track_id)?.clone()))
}

fn build_frame(
    width: u32,
    height: u32,
    display_width: u32,
    display_height: u32,
    pixels: LivePreviewPixels,
    rotation_degrees: i32,
) -> Option<Arc<LivePreviewFrame>> {
    if width == 0 || height == 0 {
        return None;
    }
    if let LivePreviewPixels::Rgba(rgba) = &pixels {
        let expected = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(BYTES_PER_PIXEL)?;
        if rgba.len() != expected {
            return None;
        }
    }
    Some(Arc::new(LivePreviewFrame {
        serial: NEXT_SERIAL.fetch_add(1, Ordering::Relaxed),
        width,
        height,
        display_width: display_width.max(1),
        display_height: display_height.max(1),
        rotation_degrees,
        pixels,
    }))
}

#[cfg(all(
    feature = "stream",
    any(
        target_os = "linux",
        windows,
        target_os = "macos",
        target_os = "android"
    )
))]
mod stream_pixels {
    use super::{BYTES_PER_PIXEL, PixelFormat};

    pub(crate) const PACKED_FRAME_PADDING: usize = 16;

    impl PixelFormat {
        pub(crate) const fn has_alpha(self) -> bool {
            !matches!(self, Self::Rgbx | Self::Bgrx)
        }
    }

    #[derive(Clone, Copy)]
    pub(crate) struct FrameLayout {
        pub bottom_up: bool,
        pub stride: usize,
        pub row_bytes: usize,
        pub height: usize,
        pub last_row: usize,
        pub required: usize,
    }

    impl FrameLayout {
        pub(crate) fn rows(self, bytes: &[u8]) -> impl Iterator<Item = &[u8]> + Clone {
            (0..self.height).map(move |row| {
                let source = if self.bottom_up {
                    self.height - 1 - row
                } else {
                    row
                };
                &bytes[source * self.stride..source * self.stride + self.row_bytes]
            })
        }
    }

    pub(crate) fn frame_layout(
        width: u32,
        height: u32,
        stride: i32,
        len: usize,
    ) -> Option<FrameLayout> {
        let bottom_up = stride < 0;
        let stride = stride.unsigned_abs() as usize;
        let row_bytes = (width as usize).checked_mul(BYTES_PER_PIXEL)?;
        let last_row = (height.checked_sub(1)? as usize).checked_mul(stride)?;
        let required = last_row.checked_add(row_bytes)?;
        (row_bytes > 0 && stride >= row_bytes && len >= required).then_some(FrameLayout {
            bottom_up,
            stride,
            row_bytes,
            height: height as usize,
            last_row,
            required,
        })
    }

    pub(crate) fn copy_strided_into(
        src: &[u8],
        stride: usize,
        row_bytes: usize,
        height: usize,
        dst: &mut Vec<u8>,
    ) {
        let total = row_bytes * height;
        dst.clear();
        dst.reserve(total);
        if stride == row_bytes {
            dst.extend_from_slice(&src[..total]);
        } else {
            for row in 0..height {
                let start = row * stride;
                dst.extend_from_slice(&src[start..start + row_bytes]);
            }
        }
    }

    pub(crate) fn copy_strided_to_packed(
        src: &[u8],
        stride: usize,
        row_bytes: usize,
        height: usize,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        copy_strided_into(src, stride, row_bytes, height, &mut out);
        out
    }

    pub(crate) fn copy_rows_into_plane(
        layout: FrameLayout,
        src: &[u8],
        dst: &mut [u8],
        dst_stride: usize,
    ) {
        if !layout.bottom_up && layout.stride == dst_stride {
            dst[..layout.required].copy_from_slice(&src[..layout.required]);
            return;
        }
        for (dst_row, src_row) in dst.chunks_mut(dst_stride).zip(layout.rows(src)) {
            dst_row[..layout.row_bytes].copy_from_slice(src_row);
        }
    }
}

#[cfg(all(
    feature = "stream",
    any(
        target_os = "linux",
        windows,
        target_os = "macos",
        target_os = "android"
    )
))]
pub(crate) use stream_pixels::*;

#[cfg(all(
    feature = "capture",
    any(target_os = "linux", windows, target_os = "macos")
))]
mod capture_pixels {
    use super::{
        BYTES_PER_PIXEL, CapturedFrame, FrameTap, ItemCapture, PACKED_FRAME_PADDING, PixelFormat,
        State, collect_weak, copy_strided_to_packed, frame_layout, lock_state,
    };
    use std::sync::Arc;
    use uuid::Uuid;

    fn collect_taps(guard: &mut State, item_id: Uuid) -> Vec<Arc<FrameTap>> {
        let Some(entries) = guard.taps.get_mut(&item_id) else {
            return Vec::new();
        };
        let live = collect_weak(entries);
        if entries.is_empty() {
            guard.taps.remove(&item_id);
        }
        live
    }

    impl ItemCapture {
        pub(crate) fn publish(
            self,
            (width, height): (u32, u32),
            display_size: (u32, u32),
            stride: i32,
            format: PixelFormat,
            bytes: &[u8],
        ) {
            if width == 0 || height == 0 {
                return;
            }
            let (taps, display) = {
                let mut guard = lock_state();
                if guard.captures.get(&self.item_id) != Some(&self.serial) {
                    return;
                }
                (
                    collect_taps(&mut guard, self.item_id),
                    guard.item_preview_enabled(self.item_id),
                )
            };
            if !taps.is_empty() {
                if frame_layout(width, height, stride, bytes.len()).is_none() {
                    return;
                }
                let mut padded = Arc::<[u8]>::new_uninit_slice(bytes.len() + PACKED_FRAME_PADDING);
                let (pixels, padding) = Arc::get_mut(&mut padded)
                    .expect("new capture allocation")
                    .split_at_mut(bytes.len());
                pixels.write_copy_of_slice(bytes);
                padding.fill(std::mem::MaybeUninit::new(0));
                let source = CapturedFrame::Pixels {
                    width,
                    height,
                    display_size,
                    stride,
                    format,
                    bytes: unsafe { padded.assume_init() },
                };
                for tap in taps {
                    tap(source.clone());
                }
            }
            if !display {
                return;
            }
            let Some(rgba) = convert_to_rgba(width, height, stride, format, bytes) else {
                return;
            };
            self.publish_rgba((width, height), display_size, rgba, 0);
        }
    }

    #[inline(always)]
    fn transform_rows<'a>(
        rows: impl Iterator<Item = &'a [u8]>,
        out: &mut Vec<u8>,
        mut map: impl FnMut(&mut [u8; BYTES_PER_PIXEL]),
    ) {
        for row in rows {
            let offset = out.len();
            out.extend_from_slice(row);
            for pixel in out[offset..].as_chunks_mut::<BYTES_PER_PIXEL>().0 {
                map(pixel);
            }
        }
    }

    fn convert_to_rgba(
        width: u32,
        height: u32,
        stride: i32,
        format: PixelFormat,
        bytes: &[u8],
    ) -> Option<Vec<u8>> {
        let layout = frame_layout(width, height, stride, bytes.len())?;
        if format == PixelFormat::Rgba && !layout.bottom_up {
            return Some(copy_strided_to_packed(
                bytes,
                layout.stride,
                layout.row_bytes,
                layout.height,
            ));
        }
        let total = layout.row_bytes.checked_mul(layout.height)?;
        let rows = layout.rows(bytes);
        let mut rgba = Vec::with_capacity(total);
        match format {
            PixelFormat::Rgba => {
                for row in rows {
                    rgba.extend_from_slice(row);
                }
            }
            PixelFormat::Rgbx => transform_rows(rows, &mut rgba, |pixel| pixel[3] = u8::MAX),
            PixelFormat::Bgra => transform_rows(rows, &mut rgba, |pixel| pixel.swap(0, 2)),
            PixelFormat::Bgrx => transform_rows(rows, &mut rgba, |pixel| {
                pixel.swap(0, 2);
                pixel[3] = u8::MAX;
            }),
            PixelFormat::BgraPremultiplied => transform_rows(rows, &mut rgba, |pixel| {
                pixel.swap(0, 2);
                match pixel[3] {
                    0 => *pixel = [0; 4],
                    u8::MAX => {}
                    _ => *pixel = panko::Color::from(*pixel).unpremultiply().to_array(),
                }
            }),
        }
        Some(rgba)
    }
}
