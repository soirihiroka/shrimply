use crate::{DecodeControls, DecodedVisual, NextFrame, VideoFrame};
use ffmpeg_next::{self as ffmpeg, sys};
use panko_core::{Fraction, Time, fraction_new, time_from_frame};
use shrimply_asset::AssetSnapshot;
use shrimply_codec_ipc::{
    Node, NodeBuilder, Subscriber, VideoInfo, VideoSample, VideoService, video_channel,
};
use std::{
    ffi::c_void,
    io::{Read, Write},
    path::PathBuf,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

static NEXT_CHANNEL: AtomicU64 = AtomicU64::new(0);

pub(crate) struct VendorSession {
    source: AssetSnapshot,
    process: Worker,
    subscriber: Subscriber<VideoService, [u8], u32>,
    _node: Node<VideoService>,
    info: VideoInfo,
    next: u64,
}

struct Worker {
    child: Child,
    input: ChildStdin,
    output: ChildStdout,
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl VendorSession {
    pub(crate) fn open(
        source: &AssetSnapshot,
        track: u32,
        pixel_limit: Option<i64>,
    ) -> Result<Option<Self>, String> {
        let Some(executable) = std::env::var_os("SHRIMPLY_CODEC_WORKER").map(PathBuf::from) else {
            return Ok(None);
        };
        let Some(extension) = source.path().extension().and_then(|ext| ext.to_str()) else {
            return Ok(None);
        };
        let provider = match extension.to_ascii_lowercase().as_str() {
            "braw" => "libshrimply-braw.so",
            "r3d" => "libshrimply-red.so",
            _ => return Ok(None),
        };
        if track != 0
            || source.asset().has_bound_reader()
            || !executable.with_file_name(provider).is_file()
        {
            return Ok(None);
        }
        source.verify_current()?;
        let path = source
            .path()
            .canonicalize()
            .map_err(|error| error.to_string())?;
        let name = format!(
            "shrimply-codec-v1-{}-{}",
            std::process::id(),
            NEXT_CHANNEL.fetch_add(1, Ordering::Relaxed)
        );
        let node = NodeBuilder::new()
            .create::<VideoService>()
            .map_err(|error| error.to_string())?;
        let service = video_channel(&node, &name)?;
        let subscriber = service
            .subscriber_builder()
            .create()
            .map_err(|error| error.to_string())?;
        let mut child = Command::new(executable)
            .arg(&name)
            .arg(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| format!("Start codec worker: {error}"))?;
        let mut process = Worker {
            input: child.stdin.take().expect("piped codec input"),
            output: child.stdout.take().expect("piped codec output"),
            child,
        };
        let info = VideoInfo::read(&mut process.output)
            .map_err(|error| format!("Open vendor video: {error}"))?;
        let pixels = u64::from(info.width) * u64::from(info.height);
        if pixels == 0
            || info.width > i32::MAX as u32
            || info.height > i32::MAX as u32
            || pixel_limit.is_some_and(|limit| pixels > limit.max(0) as u64)
            || info.rate_num == 0
            || info.rate_den == 0
            || info.frames == 0
        {
            return Err("Vendor reported invalid video dimensions or timing".into());
        }
        Ok(Some(Self {
            source: source.clone(),
            process,
            subscriber,
            _node: node,
            info,
            next: 0,
        }))
    }

    pub(crate) fn dimensions(&self) -> (u32, u32) {
        (self.info.width, self.info.height)
    }

    pub(crate) fn frame_rate(&self) -> Fraction {
        fraction_new(i64::from(self.info.rate_num), i64::from(self.info.rate_den))
    }

    pub(crate) fn duration(&self) -> Option<Time> {
        time_from_frame(self.info.frames, self.frame_rate())
    }

    pub(crate) fn next_frame_time(&self) -> Option<Time> {
        (self.next < self.info.frames)
            .then(|| time_from_frame(self.next, self.frame_rate()))
            .flatten()
    }

    pub(crate) fn seek(&mut self, time: Time) {
        self.next = time.as_frame(self.frame_rate());
    }

    pub(crate) fn next_frame(&mut self, controls: DecodeControls<'_>) -> Result<NextFrame, String> {
        let superseded = || {
            controls
                .iter()
                .flatten()
                .any(|control| control.superseded())
        };
        if superseded() {
            return Ok(NextFrame::Superseded);
        }
        let Some(time) = self.next_frame_time() else {
            return Ok(NextFrame::EndOfStream);
        };
        self.source.verify_current()?;
        self.process
            .input
            .write_all(&self.next.to_le_bytes())
            .map_err(|error| format!("Request vendor frame: {error}"))?;
        let mut ready = [0];
        self.process
            .output
            .read_exact(&mut ready)
            .map_err(|error| format!("Decode vendor frame: {error}"))?;
        if ready != [1] {
            return Err("Invalid codec worker response".into());
        }
        let sample = self
            .subscriber
            .receive()
            .map_err(|error| error.to_string())?
            .ok_or("Codec worker did not publish a frame")?;
        if superseded() {
            return Ok(NextFrame::Superseded);
        }
        self.source.verify_current()?;
        let frame = self.frame_from_sample(sample)?;
        self.next += 1;
        Ok(NextFrame::Frame((time, Arc::new(frame))))
    }

    pub(crate) fn frame_at(
        &mut self,
        index: u64,
        cached: Option<DecodedVisual>,
        controls: DecodeControls<'_>,
    ) -> Result<NextFrame, String> {
        if let Some(frame) = cached
            && !controls
                .iter()
                .flatten()
                .any(|control| control.superseded())
            && time_from_frame(index, self.frame_rate()) == Some(frame.0)
        {
            return Ok(NextFrame::Frame(frame));
        }
        self.next = index;
        self.next_frame(controls)
    }

    fn frame_from_sample(&self, sample: VideoSample) -> Result<VideoFrame, String> {
        let (width, height) = self.dimensions();
        let stride = *sample.user_header();
        let bytes = sample.payload();
        if u64::from(stride) < u64::from(width) * 6
            || stride > i32::MAX as u32
            || u64::from(stride) * u64::from(height) > bytes.len() as u64
        {
            return Err("Invalid shared RGB frame layout".into());
        }
        let data = bytes.as_ptr().cast_mut();
        let length = bytes.len();
        let owner = Box::into_raw(Box::new(sample)).cast::<c_void>();
        let buffer = unsafe {
            sys::av_buffer_create(
                data,
                length,
                Some(release_sample),
                owner,
                sys::AV_BUFFER_FLAG_READONLY as i32,
            )
        };
        if buffer.is_null() {
            unsafe { release_sample(owner, data) };
            return Err("Could not retain shared video frame".into());
        }
        let mut frame = ffmpeg::frame::Video::empty();
        frame.set_format(if cfg!(target_endian = "little") {
            ffmpeg::format::Pixel::RGB48LE
        } else {
            ffmpeg::format::Pixel::RGB48BE
        });
        frame.set_width(width);
        frame.set_height(height);
        frame.set_color_range(ffmpeg::color::Range::JPEG);
        unsafe {
            let raw = &mut *frame.as_mut_ptr();
            raw.buf[0] = buffer;
            raw.data[0] = data;
            raw.linesize[0] = stride as i32;
        }
        VideoFrame::new(frame)
    }
}

unsafe extern "C" fn release_sample(owner: *mut c_void, _: *mut u8) {
    drop(unsafe { Box::from_raw(owner.cast::<VideoSample>()) });
}
