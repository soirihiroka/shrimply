use std::{
    ptr::{self, NonNull},
    sync::Arc,
};

use ffmpeg_next::{self as ffmpeg, format::Pixel, sys};
use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_core_foundation::{CFDictionary, CFNumber};
use objc2_core_video::{
    CVMetalTexture, CVMetalTextureCache, CVMetalTextureGetTexture, CVMetalTextureIsFlipped,
    CVPixelBuffer, CVPixelBufferGetHeightOfPlane, CVPixelBufferGetPixelFormatType,
    CVPixelBufferGetPlaneCount, CVPixelBufferGetWidthOfPlane, kCVMetalTextureUsage,
    kCVPixelFormatType_420YpCbCr8BiPlanarFullRange as NV12_FULL_RANGE,
    kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange as NV12_VIDEO_RANGE,
    kCVPixelFormatType_420YpCbCr10BiPlanarFullRange as P010_FULL_RANGE,
    kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange as P010_VIDEO_RANGE, kCVReturnSuccess,
};
use objc2_metal::{MTLBuffer, MTLPixelFormat, MTLTexture, MTLTextureUsage};
use shrimply_visual_frame::{GpuFrame, VideoFrame, math::video_color};

use crate::{Buffer, Renderer, Submission};

/// Decoder textures and their native owner stay alive through GPU completion.
pub struct ImportedFrame {
    submission: Submission,
    pub output: Buffer,
    _planes: Planes,
    source: Arc<VideoFrame>,
}

impl Drop for ImportedFrame {
    fn drop(&mut self) {
        if self.submission.wait().is_err() {
            std::process::abort();
        }
    }
}

impl ImportedFrame {
    pub fn completed(&self) -> Result<bool, String> {
        self.submission.completed()
    }
}

impl GpuFrame for ImportedFrame {
    type Context = Renderer;

    fn source(&self) -> &Arc<VideoFrame> {
        &self.source
    }

    fn import(renderer: &mut Renderer, source: Arc<VideoFrame>) -> Result<Self, String> {
        let video = source.native();
        let width = video.width();
        let height = video.height();
        let planes = renderer.video_planes(video, false)?;
        let count = (width as usize)
            .checked_mul(height as usize)
            .ok_or("video pixel count overflow")?;
        let output =
            renderer.allocate(count.checked_mul(4).ok_or("video buffer size overflow")?)?;
        let color = video_color(video)?;
        let mut arguments = renderer.arguments("video_texture_to_rgba")?;
        arguments
            .set("output", &output.address().to_ne_bytes())?
            .set("width", &width.to_ne_bytes())?
            .set("height", &height.to_ne_bytes())?
            .set(
                "coefficients",
                color.coefficients.map(i32::to_ne_bytes).as_flattened(),
            )?
            .set(
                "chroma_offset",
                color.chroma_offset.map(f32::to_ne_bytes).as_flattened(),
            )?
            .set("full_range", &[u8::from(planes.full_range)])?
            .set("p010", &[u8::from(planes.p010)])?
            .set("flip_y", &[u8::from(planes.flip_y)])?;
        let submission = unsafe {
            renderer.dispatch_with_textures(
                arguments,
                vec![output.clone()],
                [count, 1, 1],
                &planes.bindings(),
            )
        }?;
        Ok(Self {
            submission,
            output,
            _planes: planes,
            source,
        })
    }
}

struct Planes {
    _images: Vec<Retained<CVMetalTexture>>,
    textures: Vec<Retained<ProtocolObject<dyn MTLTexture>>>,
    p010: bool,
    full_range: bool,
    flip_y: bool,
}

impl Planes {
    fn bindings(&self) -> [(&'static str, &ProtocolObject<dyn MTLTexture>); 2] {
        [
            ("y_texture", &*self.textures[0]),
            ("uv_texture", &*self.textures[1]),
        ]
    }
}

impl Renderer {
    fn video_planes(
        &mut self,
        video: &ffmpeg::frame::Video,
        write: bool,
    ) -> Result<Planes, String> {
        if video.format() != Pixel::VIDEOTOOLBOX {
            return Err("Metal video requires a VideoToolbox hardware frame".into());
        }
        let native = unsafe { &*video.as_ptr() };
        let pixel = unsafe { native.data[3].cast::<CVPixelBuffer>().as_ref() }
            .ok_or("VideoToolbox frame has no pixel buffer")?;
        if CVPixelBufferGetPlaneCount(pixel) != 2 || native.crop_left != 0 || native.crop_top != 0 {
            return Err("unsupported VideoToolbox plane layout or origin crop".into());
        }
        let format = CVPixelBufferGetPixelFormatType(pixel);
        let (p010, full_range, formats) = match format {
            NV12_VIDEO_RANGE | NV12_FULL_RANGE => (
                false,
                format == NV12_FULL_RANGE,
                [MTLPixelFormat::R8Unorm, MTLPixelFormat::RG8Unorm],
            ),
            P010_VIDEO_RANGE | P010_FULL_RANGE => (
                true,
                format == P010_FULL_RANGE,
                [MTLPixelFormat::R16Unorm, MTLPixelFormat::RG16Unorm],
            ),
            format => {
                return Err(format!(
                    "unsupported VideoToolbox pixel format: {format:#x}"
                ));
            }
        };
        if self.video_cache.is_none() {
            let mut raw = ptr::null_mut();
            let status = unsafe {
                CVMetalTextureCache::create(
                    None,
                    None,
                    &self.context.device,
                    None,
                    NonNull::from(&mut raw),
                )
            };
            if status != kCVReturnSuccess {
                return Err(format!("create Core Video Metal texture cache: {status}"));
            }
            self.video_cache = Some(
                unsafe { Retained::from_raw(raw) }
                    .ok_or("Core Video returned no Metal texture cache")?,
            );
        }
        let cache = self
            .video_cache
            .as_ref()
            .expect("initialized video texture cache");
        let attributes = write.then(|| {
            let usage = CFNumber::new_isize(MTLTextureUsage::ShaderWrite.bits() as isize);
            CFDictionary::from_slices(&[unsafe { kCVMetalTextureUsage }], &[&*usage])
        });
        let mut images = Vec::with_capacity(2);
        let mut textures = Vec::with_capacity(2);
        let [width, height] = [video.width() as usize, video.height() as usize];
        for (plane, format) in formats.into_iter().enumerate() {
            let plane_width = CVPixelBufferGetWidthOfPlane(pixel, plane);
            let plane_height = CVPixelBufferGetHeightOfPlane(pixel, plane);
            let divisor = 1 + plane;
            if plane_width < width.div_ceil(divisor) || plane_height < height.div_ceil(divisor) {
                return Err("VideoToolbox plane is smaller than its visible image".into());
            }
            let mut raw = ptr::null_mut();
            let status = unsafe {
                CVMetalTextureCache::create_texture_from_image(
                    None,
                    cache,
                    pixel,
                    attributes.as_ref().map(|value| value.as_opaque()),
                    format,
                    plane_width,
                    plane_height,
                    plane,
                    NonNull::from(&mut raw),
                )
            };
            if status != kCVReturnSuccess {
                return Err(format!(
                    "import VideoToolbox plane {plane} into Metal: {status}"
                ));
            }
            let image =
                unsafe { Retained::from_raw(raw) }.ok_or("Core Video returned no Metal plane")?;
            textures.push(
                CVMetalTextureGetTexture(&image).ok_or("Core Video plane has no Metal texture")?,
            );
            images.push(image);
        }
        let upper_left = CVMetalTextureIsFlipped(&images[0]);
        if CVMetalTextureIsFlipped(&images[1]) != upper_left {
            return Err("VideoToolbox plane orientations disagree".into());
        }
        Ok(Planes {
            _images: images,
            textures,
            p010,
            full_range,
            flip_y: !upper_left,
        })
    }

    /// Convert straight RGBA into the IOSurface owned by the encoder frame.
    pub fn write_video(
        &mut self,
        buffer: &Buffer,
        video: &ffmpeg::frame::Video,
    ) -> Result<(), String> {
        let width = video.width();
        let height = video.height();
        let count = (width as usize)
            .checked_mul(height as usize)
            .ok_or("video pixel count overflow")?;
        if count
            .checked_mul(4)
            .is_none_or(|bytes| bytes > buffer.metal().length())
        {
            return Err("RGBA buffer does not cover the VideoToolbox frame".into());
        }
        let planes = self.video_planes(video, true)?;
        if planes.full_range {
            return Err("Metal encoder requires video-range YUV planes".into());
        }
        let mut arguments = self.arguments("rgba_to_video_textures")?;
        arguments
            .set("rgba", &buffer.address().to_ne_bytes())?
            .set("width", &width.to_ne_bytes())?
            .set("height", &height.to_ne_bytes())?
            .set("p010", &[u8::from(planes.p010)])?
            .set("flip_y", &[u8::from(planes.flip_y)])?;
        let submission = unsafe {
            self.dispatch_with_textures(
                arguments,
                vec![buffer.clone()],
                [count, 1, 1],
                &planes.bindings(),
            )
        }?;
        submission.wait()
    }
}

pub struct VideoToolboxFrames {
    frames: *mut sys::AVBufferRef,
    pixel: Pixel,
}

impl VideoToolboxFrames {
    pub fn new(size: [u32; 2], pixel: Pixel) -> Result<Self, String> {
        let width = i32::try_from(size[0]).map_err(|_| "VideoToolbox width exceeds i32")?;
        let height = i32::try_from(size[1]).map_err(|_| "VideoToolbox height exceeds i32")?;
        if width <= 0 || height <= 0 {
            return Err("VideoToolbox output must have positive dimensions".into());
        }
        let mut device = ptr::null_mut();
        unsafe {
            check(
                sys::av_hwdevice_ctx_create(
                    &mut device,
                    sys::AVHWDeviceType::AV_HWDEVICE_TYPE_VIDEOTOOLBOX,
                    ptr::null(),
                    ptr::null_mut(),
                    0,
                ),
                "create VideoToolbox device",
            )?;
            let frames = sys::av_hwframe_ctx_alloc(device);
            sys::av_buffer_unref(&mut device);
            if frames.is_null() {
                return Err("allocate VideoToolbox frames".into());
            }
            let output = Self { frames, pixel };
            let context = &mut *(*frames).data.cast::<sys::AVHWFramesContext>();
            context.format = Pixel::VIDEOTOOLBOX.into();
            context.sw_format = pixel.into();
            context.width = width;
            context.height = height;
            check(
                sys::av_hwframe_ctx_init(frames),
                "initialize VideoToolbox frame pool",
            )?;
            Ok(output)
        }
    }

    pub fn attach(&self, encoder: &mut ffmpeg::codec::encoder::video::Video) -> Result<(), String> {
        unsafe {
            let frames = sys::av_buffer_ref(self.frames);
            if frames.is_null() {
                return Err("retain VideoToolbox frames for encoder".into());
            }
            let context = &mut *encoder.as_mut_ptr();
            context.hw_frames_ctx = frames;
            context.sw_pix_fmt = self.pixel.into();
        }
        Ok(())
    }

    pub fn allocate(&self) -> Result<ffmpeg::frame::Video, String> {
        let mut frame = ffmpeg::frame::Video::empty();
        unsafe {
            check(
                sys::av_hwframe_get_buffer(self.frames, frame.as_mut_ptr(), 0),
                "allocate VideoToolbox frame",
            )?;
        }
        Ok(frame)
    }
}

impl Drop for VideoToolboxFrames {
    fn drop(&mut self) {
        unsafe { sys::av_buffer_unref(&mut self.frames) };
    }
}

fn check(result: i32, operation: &str) -> Result<(), String> {
    if result < 0 {
        Err(format!("{operation}: {}", ffmpeg::Error::from(result)))
    } else {
        Ok(())
    }
}
