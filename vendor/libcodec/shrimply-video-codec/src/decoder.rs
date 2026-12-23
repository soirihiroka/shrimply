// SPDX-License-Identifier: LGPL-3.0-or-later

use std::{ptr, sync::Arc};

use ffmpeg_next::{self as ffmpeg, sys};

/// Retains the exact native device used by the consuming GPU backend.
#[derive(Clone)]
pub struct HardwareDevice(Arc<DeviceReference>);

struct DeviceReference(*mut sys::AVBufferRef);

// FFmpeg device references are immutable here and its AVBuffer reference count is atomic.
unsafe impl Send for DeviceReference {}
unsafe impl Sync for DeviceReference {}

impl Drop for DeviceReference {
    fn drop(&mut self) {
        unsafe { sys::av_buffer_unref(&mut self.0) };
    }
}

impl HardwareDevice {
    /// Return an owned FFmpeg reference to this device.
    pub fn ffmpeg_reference(&self) -> Result<*mut sys::AVBufferRef, String> {
        let reference = unsafe { sys::av_buffer_ref(self.0.0) };
        if reference.is_null() {
            return Err("Could not reference the decoder device".into());
        }
        Ok(reference)
    }

    /// # Safety
    /// `reference` must be a live AVHWDeviceContext reference for this call.
    /// The returned value retains its own reference, independent of the caller.
    pub unsafe fn retain(reference: *mut sys::AVBufferRef) -> Result<Self, String> {
        if reference.is_null() {
            return Err("video decoder device is null".into());
        }
        let reference = unsafe { sys::av_buffer_ref(reference) };
        if reference.is_null() {
            return Err("could not retain video decoder device".into());
        }
        let device = Self(Arc::new(DeviceReference(reference)));
        if pixel_format(device.kind()) == sys::AVPixelFormat::AV_PIX_FMT_NONE {
            return Err(format!(
                "Unsupported video decoder device {:?}",
                device.kind()
            ));
        }
        Ok(device)
    }

    pub fn kind(&self) -> sys::AVHWDeviceType {
        unsafe { (*(*self.0.0).data.cast::<sys::AVHWDeviceContext>()).type_ }
    }
    #[cfg(any(target_os = "linux", windows))]
    pub fn nvdec(index: Option<usize>) -> Result<Self, String> {
        let name = index
            .map(|index| std::ffi::CString::new(index.to_string()).expect("numeric device index"));
        Self::create(sys::AVHWDeviceType::AV_HWDEVICE_TYPE_CUDA, name.as_deref())
    }

    /// Create an owned Vulkan device reference on the exact decoder adapter.
    /// The caller releases the reference with `av_buffer_unref`.
    #[cfg(any(target_os = "linux", windows))]
    pub fn derive_vulkan_device(&self) -> Result<*mut sys::AVBufferRef, String> {
        let mut vulkan = ptr::null_mut();
        let status = unsafe {
            sys::av_hwdevice_ctx_create_derived(
                &mut vulkan,
                sys::AVHWDeviceType::AV_HWDEVICE_TYPE_VULKAN,
                self.0.0,
                0,
            )
        };
        if status < 0 {
            return Err(format!(
                "Derive Vulkan device from {:?}: {}",
                self.kind(),
                ffmpeg::Error::from(status)
            ));
        }
        Ok(vulkan)
    }

    fn create(kind: sys::AVHWDeviceType, name: Option<&std::ffi::CStr>) -> Result<Self, String> {
        let cuda = kind == sys::AVHWDeviceType::AV_HWDEVICE_TYPE_CUDA;
        let mut options = ffmpeg::Dictionary::new();
        if cuda {
            options.set("primary_ctx", "1");
        }
        let mut reference = ptr::null_mut();
        let result = unsafe {
            sys::av_hwdevice_ctx_create(
                &mut reference,
                kind,
                name.map_or(ptr::null(), std::ffi::CStr::as_ptr),
                options.as_mut_ptr(),
                0,
            )
        };
        if result < 0 {
            return Err(format!(
                "create {kind:?} device: {}",
                ffmpeg::Error::from(result)
            ));
        }
        let retained = unsafe { HardwareDevice::retain(reference) };
        unsafe { sys::av_buffer_unref(&mut reference) };
        retained
    }

    #[cfg(target_os = "macos")]
    pub fn videotoolbox() -> Result<Self, String> {
        Self::create(sys::AVHWDeviceType::AV_HWDEVICE_TYPE_VIDEOTOOLBOX, None)
    }

    /// Hardware decoding for consumers which need addressable pixels. A MediaCodec
    /// device without an output surface delivers its decoded YUV buffers to FFmpeg.
    pub fn hardware_for_readback(parameters: &ffmpeg::codec::Parameters) -> Result<Self, String> {
        use std::collections::HashMap;
        use std::sync::{Mutex, OnceLock};
        use sys::AVHWDeviceType::*;
        static CACHE: OnceLock<Mutex<HashMap<sys::AVHWDeviceType, HardwareDevice>>> =
            OnceLock::new();
        #[cfg(target_os = "android")]
        let kinds = [AV_HWDEVICE_TYPE_MEDIACODEC];
        #[cfg(target_os = "macos")]
        let kinds = [AV_HWDEVICE_TYPE_VIDEOTOOLBOX];
        #[cfg(target_os = "windows")]
        let kinds = [
            AV_HWDEVICE_TYPE_CUDA,
            AV_HWDEVICE_TYPE_QSV,
            AV_HWDEVICE_TYPE_D3D11VA,
            AV_HWDEVICE_TYPE_AMF,
        ];
        #[cfg(target_os = "linux")]
        let kinds = [AV_HWDEVICE_TYPE_CUDA, AV_HWDEVICE_TYPE_VAAPI];
        #[cfg(not(any(
            target_os = "linux",
            target_os = "windows",
            target_os = "android",
            target_os = "macos"
        )))]
        let kinds = [];
        let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        let mut reasons = Vec::new();
        for kind in kinds {
            if hardware_codec(parameters, kind).is_none() {
                continue;
            }
            // Only share thread-safe device handles globally; VAAPI's VADisplay is not
            // thread-safe across concurrent decoder lanes, and D3D11VA can experience
            // device-loss/reset.
            let shareable = matches!(kind, AV_HWDEVICE_TYPE_CUDA | AV_HWDEVICE_TYPE_VIDEOTOOLBOX);
            if shareable
                && let Some(device) = cache.lock().expect("hw device cache").get(&kind).cloned()
            {
                return Ok(device);
            }
            match Self::create(kind, None) {
                Ok(device) => {
                    if shareable {
                        cache
                            .lock()
                            .expect("hw device cache")
                            .insert(kind, device.clone());
                    }
                    return Ok(device);
                }
                Err(error) => reasons.push(error),
            }
        }
        Err(format!(
            "No usable hardware video decoder for {:?}: {reasons:?}",
            parameters.id()
        ))
    }
}

pub struct VideoDecoder {
    inner: ffmpeg::decoder::Video,
}

impl VideoDecoder {
    fn new(inner: ffmpeg::decoder::Video) -> Self {
        Self { inner }
    }

    pub fn info(&self) -> &ffmpeg::decoder::Video {
        &self.inner
    }

    pub fn submit(&mut self, packet: Option<&ffmpeg::Packet>) -> Result<(), ffmpeg::Error> {
        match packet {
            Some(packet) => self.inner.send_packet(packet),
            None => self.inner.send_eof(),
        }
    }

    pub fn receive_into(
        &mut self,
        frame: &mut ffmpeg::frame::Video,
        synchronous: bool,
    ) -> Result<(), ffmpeg::Error> {
        let flags = if synchronous {
            sys::AV_CODEC_RECEIVE_FRAME_FLAG_SYNCHRONOUS as std::ffi::c_uint
        } else {
            0
        };
        let status = unsafe {
            sys::avcodec_receive_frame_flags(self.inner.as_mut_ptr(), frame.as_mut_ptr(), flags)
        };
        if status == 0 {
            Ok(())
        } else {
            Err(ffmpeg::Error::from(status))
        }
    }

    pub fn set_skip_frame(&mut self, discard: sys::AVDiscard) {
        unsafe { (*self.inner.as_mut_ptr()).skip_frame = discard };
    }

    pub fn flush(&mut self) {
        self.inner.flush();
    }
}

pub struct DecoderOptions<'a> {
    pub parameters: &'a ffmpeg::codec::Parameters,
    pub time_base: ffmpeg::Rational,
    pub max_pixels: Option<i64>,
    pub prefer_hardware: bool,
}

impl DecoderOptions<'_> {
    pub fn open(
        self,
        device: impl FnOnce() -> Result<Option<HardwareDevice>, String>,
    ) -> Result<VideoDecoder, String> {
        let Self {
            parameters,
            time_base,
            max_pixels,
            prefer_hardware,
        } = self;
        let mut context = ffmpeg::codec::Context::from_parameters(parameters.clone())
            .map_err(|error| error.to_string())?
            .decoder();
        context.set_packet_time_base(time_base);
        if let Some(max_pixels) = max_pixels {
            unsafe { (*context.as_mut_ptr()).max_pixels = max_pixels };
        }
        let alpha_mode = hevc_alpha_mode(parameters);
        if let Some(mode) = alpha_mode {
            unsafe { (*context.as_mut_ptr()).alpha_mode = mode };
        }
        // The hardware surfaces omit the HEVC auxiliary alpha layer.
        let device = if alpha_mode.is_some() {
            None
        } else {
            device()?
        };
        let Some(device) = device else {
            use ffmpeg::codec::{Capabilities, threading};
            let codec = ffmpeg::decoder::find(parameters.id())
                .ok_or_else(|| format!("No software video decoder for {:?}", parameters.id()))?;
            let capabilities = codec.capabilities();
            let threads = std::thread::available_parallelism().map_or(4, |n| n.get().clamp(2, 4));
            let (kind, count) = if capabilities.contains(Capabilities::FRAME_THREADS) {
                (threading::Type::Frame, threads)
            } else if capabilities.contains(Capabilities::SLICE_THREADS) {
                (threading::Type::Slice, threads)
            } else {
                (threading::Type::None, 1)
            };
            let mut threading = threading::Config::kind(kind);
            threading.count = count;
            context.set_threading(threading);
            return context
                .open_as(codec)
                .and_then(|opened| opened.video())
                .map(VideoDecoder::new)
                .map_err(|error| format!("open {} software video decoder: {error}", codec.name()));
        };
        let codec = hardware_codec(parameters, device.kind()).ok_or_else(|| {
            format!(
                "No {:?} hardware decoder available for {:?}",
                device.kind(),
                parameters.id()
            )
        })?;
        let is_cuda = device.kind() == sys::AVHWDeviceType::AV_HWDEVICE_TYPE_CUDA;
        if is_cuda
            && codec
                .capabilities()
                .contains(ffmpeg::codec::Capabilities::FRAME_THREADS)
        {
            // Keep 3 frames in flight in NVDEC hardware instead of stalling in
            // cuvidMapVideoFrame() on every single packet.
            let mut threading =
                ffmpeg::codec::threading::Config::kind(ffmpeg::codec::threading::Type::Frame);
            threading.count = 3;
            context.set_threading(threading);
        }
        {
            let reference = device.ffmpeg_reference()?;
            unsafe {
                (*context.as_mut_ptr()).hw_device_ctx = reference;
                // NVDEC allocates output CUDA buffers from a dynamic pool (initial_pool_size = 0);
                // extra_hw_frames only bloats internal decode surfaces, slowing decoder open and
                // risking exceeding NVDEC_MAX_DECODE_SURFACES (32).
                (*context.as_mut_ptr()).extra_hw_frames = if is_cuda {
                    0
                } else if cfg!(target_os = "android") {
                    4
                } else {
                    16
                };
                (*context.as_mut_ptr()).get_format = Some(if prefer_hardware {
                    preferred_format
                } else {
                    hardware_format
                });
            }
        }
        let mut options = ffmpeg::Dictionary::new();
        if device.kind() == sys::AVHWDeviceType::AV_HWDEVICE_TYPE_MEDIACODEC {
            options.set("ndk_codec", "1");
        }
        context
            .open_as_with(codec, options)
            .and_then(|opened| opened.video())
            .map(VideoDecoder::new)
            .map_err(|error| format!("open {} video decoder: {error}", codec.name()))
    }
}

fn hevc_alpha_mode(parameters: &ffmpeg::codec::Parameters) -> Option<sys::AVAlphaMode> {
    use sys::AVAlphaMode::*;
    if parameters.id() != ffmpeg::codec::Id::HEVC {
        return None;
    }
    let raw = unsafe { &*parameters.as_ptr() };
    if raw.alpha_mode != AVALPHA_MODE_UNSPECIFIED {
        return Some(raw.alpha_mode);
    }
    if raw.extradata.is_null() || raw.extradata_size < 23 {
        return None;
    }
    // Apple writes alpha association in a prefix SEI in hvcC, even when vmhd is unmarked.
    let data = unsafe { std::slice::from_raw_parts(raw.extradata, raw.extradata_size as usize) };
    if data[0] != 1 {
        return None;
    }
    let mut arrays = &data[23..];
    for _ in 0..data[22] {
        let (&[kind, high, low], mut units) = arrays.split_first_chunk::<3>()?;
        for _ in 0..u16::from_be_bytes([high, low]) {
            let (&size, rest) = units.split_first_chunk::<2>()?;
            let (unit, remaining) = rest.split_at_checked(u16::from_be_bytes(size) as usize)?;
            units = remaining;
            if kind & 63 == 39
                && let [0x4e, 1, 165, 4, alpha, _, _, _, ..] = unit
            {
                match alpha >> 4 {
                    0 => return Some(AVALPHA_MODE_STRAIGHT),
                    1 => return Some(AVALPHA_MODE_PREMULTIPLIED),
                    _ => {}
                }
            }
        }
        arrays = units;
    }
    None
}

fn hardware_codec(
    parameters: &ffmpeg::codec::Parameters,
    kind: sys::AVHWDeviceType,
) -> Option<ffmpeg::Codec> {
    let mut iterator = ptr::null_mut();
    loop {
        let codec = unsafe { sys::av_codec_iterate(&mut iterator) };
        if codec.is_null() {
            return None;
        }
        if unsafe { sys::av_codec_is_decoder(codec) } == 0
            || unsafe { (*codec).id } != parameters.id().into()
        {
            continue;
        }
        for index in 0.. {
            let config = unsafe { sys::avcodec_get_hw_config(codec, index).as_ref() };
            let Some(config) = config else { break };
            if config.device_type == kind
                && config.pix_fmt == pixel_format(kind)
                && config.methods & sys::AV_CODEC_HW_CONFIG_METHOD_HW_DEVICE_CTX as i32 != 0
            {
                return Some(unsafe { ffmpeg::Codec::wrap(codec) });
            }
        }
    }
}

fn pixel_format(kind: sys::AVHWDeviceType) -> sys::AVPixelFormat {
    match kind {
        sys::AVHWDeviceType::AV_HWDEVICE_TYPE_CUDA => sys::AVPixelFormat::AV_PIX_FMT_CUDA,
        sys::AVHWDeviceType::AV_HWDEVICE_TYPE_QSV => sys::AVPixelFormat::AV_PIX_FMT_QSV,
        sys::AVHWDeviceType::AV_HWDEVICE_TYPE_AMF => sys::AVPixelFormat::AV_PIX_FMT_AMF_SURFACE,
        sys::AVHWDeviceType::AV_HWDEVICE_TYPE_D3D11VA => sys::AVPixelFormat::AV_PIX_FMT_D3D11,
        sys::AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI => sys::AVPixelFormat::AV_PIX_FMT_VAAPI,
        sys::AVHWDeviceType::AV_HWDEVICE_TYPE_VULKAN => sys::AVPixelFormat::AV_PIX_FMT_VULKAN,
        sys::AVHWDeviceType::AV_HWDEVICE_TYPE_MEDIACODEC => {
            sys::AVPixelFormat::AV_PIX_FMT_MEDIACODEC
        }
        sys::AVHWDeviceType::AV_HWDEVICE_TYPE_VIDEOTOOLBOX => {
            sys::AVPixelFormat::AV_PIX_FMT_VIDEOTOOLBOX
        }
        _ => sys::AVPixelFormat::AV_PIX_FMT_NONE,
    }
}

unsafe extern "C" fn hardware_format(
    context: *mut sys::AVCodecContext,
    formats: *const sys::AVPixelFormat,
) -> sys::AVPixelFormat {
    let kind = unsafe {
        (*(*(*context).hw_device_ctx)
            .data
            .cast::<sys::AVHWDeviceContext>())
        .type_
    };
    let requested = pixel_format(kind);
    let mut cursor = formats;
    while !cursor.is_null() && unsafe { *cursor } != sys::AVPixelFormat::AV_PIX_FMT_NONE {
        let format = unsafe { *cursor };
        if format == requested {
            return format;
        }
        cursor = unsafe { cursor.add(1) };
    }
    sys::AVPixelFormat::AV_PIX_FMT_NONE
}

unsafe extern "C" fn preferred_format(
    context: *mut sys::AVCodecContext,
    formats: *const sys::AVPixelFormat,
) -> sys::AVPixelFormat {
    use sys::AVPixelFormat::*;
    let hardware = unsafe { hardware_format(context, formats) };
    let software = unsafe { (*context).sw_pix_fmt };
    // The native compositor imports two-plane 4:2:0 hardware surfaces.
    if hardware != AV_PIX_FMT_NONE
        && (hardware == AV_PIX_FMT_MEDIACODEC
            || matches!(
                software,
                AV_PIX_FMT_NONE
                    | AV_PIX_FMT_YUV420P
                    | AV_PIX_FMT_YUVJ420P
                    | AV_PIX_FMT_YUV420P10LE
                    | AV_PIX_FMT_NV12
                    | AV_PIX_FMT_P010LE
            ))
    {
        return hardware;
    }
    let mut cursor = formats;
    while !cursor.is_null() && unsafe { *cursor } != AV_PIX_FMT_NONE {
        let format = unsafe { *cursor };
        let description = unsafe { sys::av_pix_fmt_desc_get(format).as_ref() };
        if description.is_some_and(|description| {
            description.flags & (sys::AV_PIX_FMT_FLAG_HWACCEL as u64) == 0
        }) {
            return format;
        }
        cursor = unsafe { cursor.add(1) };
    }
    AV_PIX_FMT_NONE
}
