use std::ptr::NonNull;

use ffmpeg_next::{Error, format::Pixel, frame::Video, sys};

use crate::live_preview::PACKED_FRAME_PADDING;

pub(super) struct PackedFrame<'a> {
    frame: Video,
    _bytes: &'a [u8],
}

impl<'a> PackedFrame<'a> {
    pub(super) fn from_padded_rows(
        (format, width, height): (Pixel, u32, u32),
        stride: i32,
        bytes: &'a [u8],
    ) -> Option<Self> {
        let last_row =
            (height.checked_sub(1)? as usize).checked_mul(stride.unsigned_abs() as usize)?;
        let row_size = (width as usize).checked_mul(4)?;
        let padded_size = last_row
            .checked_add(row_size)?
            .checked_add(PACKED_FRAME_PADDING)?;
        if (stride.unsigned_abs() as usize) < row_size || bytes.len() < padded_size {
            return None;
        }
        let mut frame = Video::empty();
        frame.set_format(format);
        frame.set_width(width);
        frame.set_height(height);
        let first_row = if stride < 0 { last_row } else { 0 };
        unsafe {
            // sws_scale_frame only reads this input. The frame has no AVBufferRef
            // and the capture allocation stays borrowed until it is finished.
            let raw = &mut *frame.as_mut_ptr();
            raw.data[0] = bytes.as_ptr().add(first_row).cast_mut();
            raw.linesize[0] = stride;
        }
        Some(Self {
            frame,
            _bytes: bytes,
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct ScalerInput<'a>(&'a sys::AVFrame);

impl<'a> From<&'a Video> for ScalerInput<'a> {
    fn from(frame: &'a Video) -> Self {
        Self(unsafe { &*frame.as_ptr() })
    }
}

impl<'a> From<&'a PackedFrame<'_>> for ScalerInput<'a> {
    fn from(frame: &'a PackedFrame<'_>) -> Self {
        Self::from(&frame.frame)
    }
}

pub(super) struct FrameScaler(NonNull<sys::SwsContext>);

impl FrameScaler {
    pub(super) fn new() -> Result<Self, String> {
        let scaler = Self(
            NonNull::new(unsafe { sys::sws_alloc_context() })
                .ok_or("Allocate live video scaler")?,
        );
        let threads = std::thread::available_parallelism().map_or(1, |count| count.get().min(4));
        let context = scaler.0.as_ptr().cast();
        for status in unsafe {
            [
                sys::av_opt_set_int(context, c"threads".as_ptr(), threads as i64, 0),
                sys::av_opt_set(context, c"sws_flags".as_ptr(), c"fast_bilinear".as_ptr(), 0),
            ]
        } {
            if status < 0 {
                return Err(Error::from(status).to_string());
            }
        }
        Ok(scaler)
    }

    pub(super) fn run<'a>(
        &mut self,
        source: impl Into<ScalerInput<'a>>,
        destination: &mut Video,
    ) -> Result<(), String> {
        let status = unsafe {
            sys::sws_scale_frame(self.0.as_ptr(), destination.as_mut_ptr(), source.into().0)
        };
        if status < 0 {
            return Err(Error::from(status).to_string());
        }
        Ok(())
    }
}

impl Drop for FrameScaler {
    fn drop(&mut self) {
        unsafe { sys::sws_freeContext(self.0.as_ptr()) };
    }
}
