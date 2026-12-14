use std::ffi::CStr;
use std::ptr::NonNull;

use ffmpeg_next::{
    Codec, Dictionary, Error, Packet, Rational, codec, error, format::Pixel, frame::Video, sys,
};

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
        let scaler =
            Self(NonNull::new(unsafe { sys::sws_alloc_context() }).ok_or("Allocate video scaler")?);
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

pub(crate) fn ensure_frame(frame: &mut Video, format: Pixel, width: u32, height: u32) {
    // An encoder can retain its input. Allocate a replacement instead of
    // copying pixels we are about to overwrite into a writable buffer.
    if (frame.format(), frame.width(), frame.height()) != (format, width, height)
        || unsafe { sys::av_frame_is_writable(frame.as_mut_ptr()) } == 0
    {
        *frame = Video::new(format, width, height);
    }
}

pub(crate) fn configure_video_encoder(
    codec: Codec,
    (width, height): (u32, u32),
    pixel: Pixel,
    frame_rate: Rational,
    gop: u32,
) -> Result<codec::encoder::video::Video, Error> {
    let mut encoder = codec::Context::new_with_codec(codec).encoder().video()?;
    encoder.set_width(width);
    encoder.set_height(height);
    encoder.set_format(pixel);
    encoder.set_time_base(frame_rate.invert());
    encoder.set_frame_rate(Some(frame_rate));
    encoder.set_max_b_frames(0);
    encoder.set_gop(gop);
    Ok(encoder)
}

pub(crate) fn dictionary<'a>(
    entries: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Dictionary<'static> {
    let mut dict = Dictionary::new();
    for (key, value) in entries {
        dict.set(key, value);
    }
    dict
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

pub(crate) fn drain_frames(
    decoder: &mut codec::decoder::Video,
    frame: &mut Video,
    mut on_frame: impl FnMut(&mut Video) -> Result<bool, String>,
) -> Result<(), String> {
    loop {
        match decoder.receive_frame(frame) {
            Ok(()) => {
                if !on_frame(frame)? {
                    return Ok(());
                }
            }
            Err(Error::Eof) => return Ok(()),
            Err(error) if is_eagain(&error) => return Ok(()),
            Err(error) => return Err(error.to_string()),
        }
    }
}
