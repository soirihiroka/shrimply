use std::ptr::NonNull;

use ffmpeg_next::{Error, frame::Video, sys};

pub(super) struct FrameScaler(NonNull<sys::SwsContext>);

impl FrameScaler {
    pub(super) fn new() -> Result<Self, String> {
        let scaler = Self(
            NonNull::new(unsafe { sys::sws_alloc_context() })
                .ok_or("Allocate live video scaler")?,
        );
        let threads = std::thread::available_parallelism().map_or(1, |count| count.get().min(4));
        let context = scaler.0.as_ptr().cast();
        for (option, value) in [
            (c"threads", threads as i64),
            (c"sws_flags", sys::SWS_FAST_BILINEAR as i64),
        ] {
            let status = unsafe { sys::av_opt_set_int(context, option.as_ptr(), value, 0) };
            if status < 0 {
                return Err(Error::from(status).to_string());
            }
        }
        Ok(scaler)
    }

    pub(super) fn run(&mut self, source: &Video, destination: &mut Video) -> Result<(), String> {
        let status = unsafe {
            sys::sws_scale_frame(self.0.as_ptr(), destination.as_mut_ptr(), source.as_ptr())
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
