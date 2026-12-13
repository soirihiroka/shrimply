use std::ffi::CStr;
use std::ptr::NonNull;

use ffmpeg_next::{Error, Packet, codec, error, format::Pixel, frame::Video, sys};

use crate::live_preview::{PACKED_FRAME_PADDING, frame_layout};

pub(crate) struct PackedFrame<'a> {
    frame: Video,
    _bytes: &'a [u8],
}

impl<'a> PackedFrame<'a> {
    pub(crate) fn from_padded_rows(
        (format, width, height): (Pixel, u32, u32),
        stride: i32,
        bytes: &'a [u8],
    ) -> Option<Self> {
        let layout = frame_layout(width, height, stride, bytes.len())?;
        let padded_size = layout.required.checked_add(PACKED_FRAME_PADDING)?;
        if bytes.len() < padded_size {
            return None;
        }
        let mut frame = Video::empty();
        frame.set_format(format);
        frame.set_width(width);
        frame.set_height(height);
        let first_row = if layout.bottom_up { layout.last_row } else { 0 };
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
pub(crate) struct ScalerInput<'a>(&'a sys::AVFrame);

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

pub(crate) struct FrameScaler(NonNull<sys::SwsContext>);

impl FrameScaler {
    pub(crate) fn new(flags: &CStr) -> Result<Self, String> {
        let scaler = Self(
            NonNull::new(unsafe { sys::sws_alloc_context() }).ok_or("Allocate video scaler")?,
        );
        let threads = std::thread::available_parallelism().map_or(1, |count| count.get().min(4));
        let context = scaler.0.as_ptr().cast();
        for status in unsafe {
            [
                sys::av_opt_set_int(context, c"threads".as_ptr(), threads as i64, 0),
                sys::av_opt_set(context, c"sws_flags".as_ptr(), flags.as_ptr(), 0),
            ]
        } {
            if status < 0 {
                return Err(Error::from(status).to_string());
            }
        }
        Ok(scaler)
    }

    pub(crate) fn run<'a>(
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

pub(crate) fn is_eagain(error: &Error) -> bool {
    matches!(error, Error::Other { errno } if *errno == error::EAGAIN)
}

pub(crate) fn drain_packets(
    encoder: &mut codec::encoder::video::Encoder,
    mut on_packet: impl FnMut(&mut Packet) -> Result<(), String>,
) -> Result<(), String> {
    let mut packet = Packet::empty();
    loop {
        match encoder.receive_packet(&mut packet) {
            Ok(()) => on_packet(&mut packet)?,
            Err(Error::Eof) => return Ok(()),
            Err(error) if is_eagain(&error) => return Ok(()),
            Err(error) => return Err(error.to_string()),
        }
    }
}
