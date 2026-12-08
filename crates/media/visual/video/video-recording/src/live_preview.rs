//! Shared live video preview registry keyed per timeline item (plus legacy slot bridge).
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

const BYTES_PER_PIXEL: usize = 4;
#[cfg(feature = "stream")]
pub(crate) const PACKED_FRAME_PADDING: usize = 16;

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
    #[cfg(target_os = "android")]
    Native {
        width: u32,
        height: u32,
        display_size: (u32, u32),
        rotation: i32,
        image: Arc<dyn Any + Send + Sync>,
    },
}

impl CapturedFrame {
    pub fn dimensions(&self) -> (u32, u32) {
        match *self {
            Self::Pixels { width, height, .. } => (width, height),
            #[cfg(target_os = "android")]
            Self::Native {
                width,
                height,
                rotation,
                ..
            } => oriented_dimensions((width, height), rotation),
        }
    }

    pub fn display_dimensions(&self) -> (u32, u32) {
        match *self {
            Self::Pixels { display_size, .. } => display_size,
            #[cfg(target_os = "android")]
            Self::Native {
                display_size,
                rotation,
                ..
            } => oriented_dimensions(display_size, rotation),
        }
    }
}

fn oriented_dimensions<T>((width, height): (T, T), rotation: i32) -> (T, T) {
    if matches!(rotation.rem_euclid(360), 90 | 270) {
        (height, width)
    } else {
        (width, height)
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

impl PixelFormat {
    pub(crate) const fn has_alpha(self) -> bool {
        !matches!(self, Self::Rgbx | Self::Bgrx)
    }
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

impl LivePreviewFrame {
    pub fn oriented_size(&self, size: Vec2) -> Vec2 {
        let (width, height) = oriented_dimensions((size.x, size.y), self.rotation_degrees);
        Vec2::new(width, height)
    }

    pub fn bounds_in_clip(&self, (width, height): (u32, u32), fit_to_clip: bool) -> Rect {
        let display = self.oriented_size(
            Vec2::new(self.display_width as f32, self.display_height as f32).max(Vec2::ONE),
        );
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
}

#[derive(Clone)]
struct ActiveRecording {
    track_id: Uuid,
    start: Time,
    stop_at: Option<Time>,
    frame: Option<Arc<LivePreviewFrame>>,
    capture: Option<u64>,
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

impl State {
    fn has_item_taps(&self, item_id: Uuid) -> bool {
        self.taps
            .get(&item_id)
            .is_some_and(|taps| taps.iter().any(|tap| tap.strong_count() > 0))
    }

    fn item_preview_enabled(&self, item: Uuid) -> bool {
        is_enabled()
            || !self
                .recording_items
                .values()
                .any(|items| items.contains(&item))
    }

    fn clear_hidden_frames(&mut self) {
        if !is_enabled() {
            if let Some(active) = &mut self.active {
                active.frame = None;
            }
            self.items.retain(|item, _| {
                !self
                    .recording_items
                    .values()
                    .any(|items| items.contains(item))
            });
        }
    }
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

#[cfg(any(
    target_os = "android",
    all(
        feature = "capture",
        any(target_os = "linux", windows, target_os = "macos")
    )
))]
fn collect_taps(guard: &mut State, item_id: Uuid) -> Vec<Arc<FrameTap>> {
    let Some(entries) = guard.taps.get_mut(&item_id) else {
        return Vec::new();
    };
    let mut live = Vec::with_capacity(entries.len());
    entries.retain(|tap| match tap.upgrade() {
        Some(strong) => {
            live.push(strong);
            true
        }
        None => false,
    });
    if entries.is_empty() {
        guard.taps.remove(&item_id);
    }
    live
}

pub fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

pub fn is_capturing() -> bool {
    ENABLED.load(Ordering::Relaxed) && ACTIVE.load(Ordering::Relaxed)
}

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

pub fn register_waker(waker: Weak<Waker>) {
    let mut guard = state().lock().expect("live recording preview poisoned");
    guard.wakers.retain(|existing| existing.strong_count() > 0);
    if !guard.wakers.iter().any(|existing| existing.ptr_eq(&waker)) {
        guard.wakers.push(waker);
    }
}

pub fn register_tap(item_id: Uuid, tap: Weak<FrameTap>) {
    let current = {
        let mut guard = state().lock().expect("live recording preview poisoned");
        let entries = guard.taps.entry(item_id).or_default();
        entries.retain(|existing| existing.strong_count() > 0);
        if entries.iter().any(|existing| existing.ptr_eq(&tap)) {
            return;
        }
        entries.push(tap.clone());
        guard
            .items
            .get(&item_id)
            .filter(|_| guard.captures.contains_key(&item_id))
            .cloned()
    };
    if let Some(frame) = current
        && let Some(tap) = tap.upgrade()
    {
        let LivePreviewFrame {
            width,
            height,
            pixels,
            ..
        } = &*frame;
        match pixels {
            LivePreviewPixels::Rgba(rgba) => {
                if let Ok(stride) = i32::try_from(u64::from(*width) * BYTES_PER_PIXEL as u64) {
                    tap(CapturedFrame::Pixels {
                        width: *width,
                        height: *height,
                        display_size: (frame.display_width, frame.display_height),
                        stride,
                        format: PixelFormat::Rgba,
                        bytes: rgba.as_slice().into(),
                    });
                }
            }
            #[cfg(target_os = "android")]
            LivePreviewPixels::Native(image) => tap(CapturedFrame::Native {
                width: *width,
                height: *height,
                display_size: (frame.display_width, frame.display_height),
                rotation: frame.rotation_degrees,
                image: image.clone(),
            }),
            #[cfg(not(target_os = "android"))]
            LivePreviewPixels::Native(_) => (),
        }
    }
}

pub fn set_enabled(enabled: bool) {
    if ENABLED.swap(enabled, Ordering::AcqRel) == enabled {
        return;
    }
    GENERATION.fetch_add(1, Ordering::AcqRel);
    let wakers = {
        let mut guard = state().lock().expect("live recording preview poisoned");
        guard.clear_hidden_frames();
        collect_wakers(&mut guard)
    };
    notify(wakers);
}

pub fn item_frame(item_id: Uuid) -> Option<Arc<LivePreviewFrame>> {
    let guard = state().lock().expect("live recording preview poisoned");
    guard
        .items
        .get(&item_id)
        .filter(|_| guard.item_preview_enabled(item_id))
        .cloned()
}

pub fn wants_item_frames(item_id: Uuid) -> bool {
    let guard = state().lock().expect("live recording preview poisoned");
    guard.item_preview_enabled(item_id) || guard.has_item_taps(item_id)
}

pub fn set_recording_items(owner: Uuid, items: HashSet<Uuid>) {
    let wakers = {
        let mut guard = state().lock().expect("live recording preview poisoned");
        if items.is_empty() {
            if guard.recording_items.remove(&owner).is_none() {
                return;
            }
        } else if guard.recording_items.get(&owner) == Some(&items) {
            return;
        } else {
            guard.recording_items.insert(owner, items);
        }
        guard.clear_hidden_frames();
        GENERATION.fetch_add(1, Ordering::AcqRel);
        collect_wakers(&mut guard)
    };
    notify(wakers);
}

pub fn recording_frame(item_id: Uuid, needs_recording: bool) -> Option<Arc<LivePreviewFrame>> {
    if !is_enabled() {
        return None;
    }
    let guard = state().lock().expect("live recording preview poisoned");
    if needs_recording
        || guard
            .recording_items
            .values()
            .any(|items| items.contains(&item_id))
    {
        guard.items.get(&item_id).cloned()
    } else {
        None
    }
}

pub fn clear_item(item_id: Uuid) {
    let wakers = {
        let mut guard = state().lock().expect("live recording preview poisoned");
        guard.captures.remove(&item_id);
        clear_frame(&mut guard, item_id)
    };
    notify(wakers);
}

fn clear_frame(guard: &mut State, item_id: Uuid) -> Vec<Arc<Waker>> {
    if guard.items.remove(&item_id).is_none() {
        return Vec::new();
    }
    GENERATION.fetch_add(1, Ordering::AcqRel);
    collect_wakers(guard)
}

#[derive(Clone, Copy)]
pub struct ItemCapture {
    item_id: Uuid,
    serial: u64,
    quick: bool,
}

impl ItemCapture {
    pub fn start(item_id: Uuid) -> Self {
        let serial = NEXT_SERIAL.fetch_add(1, Ordering::Relaxed);
        let wakers = {
            let mut guard = state().lock().expect("live recording preview poisoned");
            guard.captures.insert(item_id, serial);
            clear_frame(&mut guard, item_id)
        };
        notify(wakers);
        Self {
            item_id,
            serial,
            quick: false,
        }
    }

    #[cfg(any(
        target_os = "android",
        all(
            feature = "capture",
            any(target_os = "linux", windows, target_os = "macos")
        )
    ))]
    pub fn start_quick(item_id: Uuid) -> Self {
        let serial = NEXT_SERIAL.fetch_add(1, Ordering::Relaxed);
        let mut guard = state().lock().expect("live recording preview poisoned");
        if let Some(active) = &mut guard.active {
            active.capture = Some(serial);
        }
        Self {
            item_id,
            serial,
            quick: true,
        }
    }

    pub fn finish(self) {
        let wakers = {
            let mut guard = state().lock().expect("live recording preview poisoned");
            if self.quick {
                if let Some(active) = guard
                    .active
                    .as_mut()
                    .filter(|active| active.capture == Some(self.serial))
                {
                    active.capture = None;
                }
                return;
            }
            if guard.captures.get(&self.item_id) != Some(&self.serial) {
                return;
            }
            guard.captures.remove(&self.item_id);
            clear_frame(&mut guard, self.item_id)
        };
        notify(wakers);
    }

    pub fn clear(self) {
        let wakers = {
            let mut guard = state().lock().expect("live recording preview poisoned");
            if guard.captures.get(&self.item_id) != Some(&self.serial) {
                return;
            }
            clear_frame(&mut guard, self.item_id)
        };
        notify(wakers);
    }

    pub fn publish_rgba(
        self,
        (width, height): (u32, u32),
        (display_width, display_height): (u32, u32),
        rgba: Vec<u8>,
    ) {
        store_item_frame(
            self.item_id,
            self.serial,
            build_frame(
                width,
                height,
                display_width,
                display_height,
                0,
                LivePreviewPixels::Rgba(rgba),
            ),
        );
    }

    #[cfg(any(
        target_os = "android",
        all(
            feature = "capture",
            any(target_os = "linux", windows, target_os = "macos")
        )
    ))]
    fn audience(self) -> (Vec<Arc<FrameTap>>, bool) {
        let mut guard = state().lock().expect("live recording preview poisoned");
        if self.quick {
            return (
                Vec::new(),
                is_capturing()
                    && guard
                        .active
                        .as_ref()
                        .is_some_and(|active| active.capture == Some(self.serial)),
            );
        }
        if guard.captures.get(&self.item_id) != Some(&self.serial) {
            return (Vec::new(), false);
        }
        (
            collect_taps(&mut guard, self.item_id),
            guard.item_preview_enabled(self.item_id),
        )
    }

    #[cfg(all(
        feature = "capture",
        any(target_os = "linux", windows, target_os = "macos")
    ))]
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
        let (taps, display) = self.audience();
        if !taps.is_empty() {
            if packed_rows(width, height, stride, bytes).is_none() {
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
        let frame = build_frame(
            width,
            height,
            display_size.0,
            display_size.1,
            0,
            LivePreviewPixels::Rgba(rgba),
        );
        if self.quick {
            store_quick_frame(Some(self.serial), frame);
        } else {
            store_item_frame(self.item_id, self.serial, frame);
        }
    }

    #[cfg(target_os = "android")]
    pub fn publish_native(
        self,
        width: u32,
        height: u32,
        display_width: u32,
        display_height: u32,
        rotation_degrees: i32,
        image: Arc<dyn Any + Send + Sync>,
    ) {
        let (taps, display) = self.audience();
        if !taps.is_empty() {
            let source = CapturedFrame::Native {
                width,
                height,
                display_size: (display_width, display_height),
                rotation: rotation_degrees,
                image: image.clone(),
            };
            for tap in taps {
                tap(source.clone());
            }
        }
        if !display {
            return;
        }
        let frame = build_frame(
            width,
            height,
            display_width,
            display_height,
            rotation_degrees,
            LivePreviewPixels::Native(image),
        );
        if self.quick {
            store_quick_frame(Some(self.serial), frame);
        } else {
            store_item_frame(self.item_id, self.serial, frame);
        }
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
    let wakers = {
        let mut guard = state().lock().expect("live recording preview poisoned");
        if !guard.item_preview_enabled(item_id) || guard.captures.get(&item_id) != Some(&capture) {
            return;
        }
        guard.items.insert(item_id, frame);
        GENERATION.fetch_add(1, Ordering::AcqRel);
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
            capture: None,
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

pub fn active_at(position: Time) -> Option<(Uuid, Option<Arc<LivePreviewFrame>>)> {
    if !ENABLED.load(Ordering::Acquire) || !ACTIVE.load(Ordering::Acquire) {
        return None;
    }
    let guard = state().lock().expect("live recording preview poisoned");
    let active = guard.active.as_ref()?;
    if position < active.start || active.stop_at.is_some_and(|stop| position >= stop) {
        return None;
    }
    Some((active.track_id, active.frame.clone()))
}

fn build_frame(
    width: u32,
    height: u32,
    display_width: u32,
    display_height: u32,
    rotation_degrees: i32,
    pixels: LivePreviewPixels,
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

fn store_quick_frame(capture: Option<u64>, frame: Option<Arc<LivePreviewFrame>>) {
    let Some(frame) = frame else {
        return;
    };
    let wakers = {
        let mut guard = state().lock().expect("live recording preview poisoned");
        if !ENABLED.load(Ordering::Acquire) {
            return;
        }
        let Some(active) = guard.active.as_mut() else {
            return;
        };
        if capture != active.capture {
            return;
        }
        active.frame = Some(frame);
        GENERATION.fetch_add(1, Ordering::AcqRel);
        collect_wakers(&mut guard)
    };
    notify(wakers);
}

#[cfg(feature = "stream")]
pub(crate) fn packed_rows(
    width: u32,
    height: u32,
    stride: i32,
    bytes: &[u8],
) -> Option<impl Iterator<Item = &[u8]> + Clone> {
    let bottom_up = stride < 0;
    let stride = stride.unsigned_abs() as usize;
    let height = height as usize;
    let row_bytes = (width as usize).checked_mul(BYTES_PER_PIXEL)?;
    let required = stride
        .checked_mul(height.checked_sub(1)?)?
        .checked_add(row_bytes)?;
    if row_bytes == 0 || stride < row_bytes || bytes.len() < required {
        return None;
    }
    Some((0..height).map(move |row| {
        let source = if bottom_up { height - 1 - row } else { row };
        &bytes[source * stride..source * stride + row_bytes]
    }))
}

#[cfg(all(
    feature = "capture",
    any(target_os = "linux", windows, target_os = "macos")
))]
pub(crate) fn convert_to_rgba(
    width: u32,
    height: u32,
    stride: i32,
    format: PixelFormat,
    bytes: &[u8],
) -> Option<Vec<u8>> {
    let rows = packed_rows(width, height, stride, bytes)?;
    let total = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(BYTES_PER_PIXEL)?;
    let mut rgba = Vec::with_capacity(total);
    let bgra = matches!(
        format,
        PixelFormat::Bgra | PixelFormat::BgraPremultiplied | PixelFormat::Bgrx
    );
    for row in rows {
        let offset = rgba.len();
        rgba.extend_from_slice(row);
        if format == PixelFormat::Rgba {
            continue;
        }
        for pixel in rgba[offset..].as_chunks_mut::<BYTES_PER_PIXEL>().0 {
            if bgra {
                pixel.swap(0, 2);
            }
            if !format.has_alpha() {
                pixel[3] = u8::MAX;
            }
            if format == PixelFormat::BgraPremultiplied && pixel[3] != u8::MAX {
                *pixel = panko::Color::from(*pixel).unpremultiply().to_array();
            }
        }
    }
    Some(rgba)
}
