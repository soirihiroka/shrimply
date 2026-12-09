#[cfg(target_os = "android")]
use std::sync::Arc;

use ffmpeg_next as ffmpeg;
pub use shrimply_video_codec::HardwareDevice;
use shrimply_video_codec::{DecoderOptions, VideoDecoder};

#[cfg(target_os = "android")]
type AndroidPoolFactory = dyn Fn(
        &ffmpeg::codec::Parameters,
    ) -> Result<Arc<shrimply_visual_frame::android::AndroidFramePool>, String>
    + Send
    + Sync;

#[derive(Clone)]
pub enum DecoderBackend {
    Software,
    Hardware(HardwareDevice),
    #[cfg(target_os = "android")]
    Android(Arc<AndroidPoolFactory>),
}

pub(crate) struct OpenedDecoder {
    pub decoder: VideoDecoder,
    #[cfg(target_os = "android")]
    pub android_pool: Option<Arc<shrimply_visual_frame::android::AndroidFramePool>>,
}

impl DecoderBackend {
    #[cfg(any(target_os = "linux", windows))]
    pub fn nvdec(index: Option<usize>) -> Result<Self, String> {
        HardwareDevice::nvdec(index).map(Self::Hardware)
    }

    /// Create an owned Vulkan device reference on the exact decoder adapter.
    /// The caller releases the reference with `av_buffer_unref`.
    #[cfg(any(target_os = "linux", windows))]
    pub fn derive_vulkan_device(&self) -> Result<*mut ffmpeg::sys::AVBufferRef, String> {
        let Self::Hardware(device) = self else {
            return Err("Deriving a Vulkan device requires hardware video decoding".into());
        };
        device.derive_vulkan_device()
    }

    #[cfg(target_os = "macos")]
    pub fn videotoolbox() -> Result<Self, String> {
        HardwareDevice::videotoolbox().map(Self::Hardware)
    }

    pub fn hardware_for_readback(parameters: &ffmpeg::codec::Parameters) -> Result<Self, String> {
        HardwareDevice::hardware_for_readback(parameters).map(Self::Hardware)
    }

    pub(crate) fn open(
        &self,
        parameters: &ffmpeg::codec::Parameters,
        time_base: ffmpeg::Rational,
        max_pixels: Option<i64>,
        prefer_hardware: bool,
    ) -> Result<OpenedDecoder, String> {
        #[cfg(target_os = "android")]
        let mut android_pool = None;
        let decoder = DecoderOptions {
            parameters,
            time_base,
            max_pixels,
            prefer_hardware,
        }
        .open(|| {
            Ok(match self {
                Self::Software => None,
                Self::Hardware(device) => Some(device.clone()),
                #[cfg(target_os = "android")]
                Self::Android(create_pool) => {
                    let pool = create_pool(parameters)?;
                    let device = crate::android::mediacodec_device(&pool)?;
                    pool.claim_decoder()?;
                    android_pool = Some(pool);
                    Some(device)
                }
            })
        })?;
        Ok(OpenedDecoder {
            decoder,
            #[cfg(target_os = "android")]
            android_pool,
        })
    }
}
