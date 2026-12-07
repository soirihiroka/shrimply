use crate::{DecodeControl, DecodeControls, DecodedVisual, NextFrame, VideoFrame};
#[cfg(target_os = "linux")]
use crate::{DecoderBackend, vendor_cuda::CudaFrames};
use ffmpeg_next::{self as ffmpeg, sys};
use panko_core::{Fraction, Time, fraction_new, time_from_frame};
use shrimply_asset::AssetSnapshot;
use shrimply_codec_ipc::{
    FRAME_PADDING, Node, NodeBuilder, RGB48_BYTES_PER_PIXEL, Subscriber, VideoInfo, VideoSample,
    VideoService, provider_path, video_channel,
};
use std::{
    ffi::c_void,
    io::{self, Read, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc,
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const WORKER_TIMEOUT: Duration = Duration::from_secs(30);
const CANCELLATION_INTERVAL: Duration = Duration::from_millis(25);

pub(crate) struct VendorSession {
    source: AssetSnapshot,
    // Stop GPU writes before dropping the frame retained by an outstanding request.
    process: Worker,
    transport: Transport,
    info: VideoInfo,
    #[cfg(target_os = "linux")]
    raw_preview: bool,
    next: u64,
    pending: Option<Pending>,
}

enum Transport {
    Shared {
        subscriber: Subscriber<VideoService, [u8], ()>,
        _node: Node<VideoService>,
    },
    #[cfg(target_os = "linux")]
    Cuda(CudaFrames),
}

struct Pending {
    index: u64,
    gpu_frame: Option<ffmpeg::frame::Video>,
}

struct Worker {
    child: Child,
    input: ChildStdin,
    replies: Option<Receiver<io::Result<Reply>>>,
    reader: Option<JoinHandle<()>>,
}

enum Reply {
    Opened(VideoInfo),
    Frame,
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        drop(self.replies.take());
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

impl Worker {
    fn start(command: &mut Command) -> Result<Self, String> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| format!("Start codec worker: {error}"))?;
        let mut output = child.stdout.take().expect("piped codec output");
        let (send, receive) = mpsc::sync_channel(1);
        let mut worker = Self {
            input: child.stdin.take().expect("piped codec input"),
            child,
            replies: Some(receive),
            reader: None,
        };
        worker.reader = Some(
            thread::Builder::new()
                .name("codec-replies".into())
                .spawn(move || {
                    let mut reply = VideoInfo::read(&mut output).map(Reply::Opened);
                    loop {
                        let failed = reply.is_err();
                        if send.send(reply).is_err() || failed {
                            break;
                        }
                        let mut ready = [0];
                        reply = output.read_exact(&mut ready).and_then(|()| {
                            if ready != [1] {
                                return Err(io::Error::new(
                                    io::ErrorKind::InvalidData,
                                    "Invalid codec worker response",
                                ));
                            }
                            Ok(Reply::Frame)
                        });
                    }
                })
                .map_err(|error| format!("Watch codec worker: {error}"))?,
        );
        Ok(worker)
    }

    fn reply(&self, cancelled: impl Fn() -> bool) -> Result<Option<Reply>, String> {
        let started = Instant::now();
        let replies = self.replies.as_ref().expect("live codec reply channel");
        while !cancelled() {
            match replies.recv_timeout(CANCELLATION_INTERVAL) {
                Ok(reply) => {
                    return reply
                        .map(Some)
                        .map_err(|error| format!("Read codec worker reply: {error}"));
                }
                Err(RecvTimeoutError::Disconnected) => return Err("Codec worker stopped".into()),
                Err(RecvTimeoutError::Timeout) if started.elapsed() >= WORKER_TIMEOUT => {
                    return Err("Codec worker timed out".into());
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        Ok(None)
    }
}

fn worker_executable(codec: &str) -> Option<PathBuf> {
    let variable = match codec {
        "r3d" | "r3d-cuda" => "SHRIMPLY_RED_WORKER",
        "braw" => "SHRIMPLY_BRAW_WORKER",
        _ => return None,
    };
    let worker = std::env::var_os(variable)
        .or_else(|| std::env::var_os("SHRIMPLY_CODEC_WORKER"))
        .map(PathBuf::from);
    #[cfg(any(target_os = "macos", windows))]
    let worker = worker.or_else(|| {
        (codec == "r3d")
            .then(shrimply_codec_ipc::packages::bundled_red_worker)
            .flatten()
    });
    worker
}

impl VendorSession {
    pub(crate) fn open(
        source: &AssetSnapshot,
        track: u32,
        pixel_limit: Option<i64>,
        cancellation: Option<&DecodeControl>,
        raw_preview: bool,
    ) -> Result<Option<Self>, String> {
        Self::open_with_transport(
            source,
            track,
            pixel_limit,
            cancellation,
            raw_preview,
            #[cfg(target_os = "linux")]
            None,
        )
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn prefer_cuda(
        self,
        backend: impl FnOnce(&ffmpeg::codec::Parameters) -> Result<DecoderBackend, String>,
        pixel_limit: Option<i64>,
        cancellation: Option<&DecodeControl>,
    ) -> Self {
        let has_cuda_provider = self
            .source
            .path()
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("r3d"))
            && worker_executable("r3d-cuda")
                .and_then(|path| provider_path(&path, "r3d-cuda"))
                .is_some_and(|path| path.is_file());
        if !has_cuda_provider {
            return self;
        }
        let mut parameters = ffmpeg::codec::Parameters::new();
        unsafe {
            let raw = &mut *parameters.as_mut_ptr();
            raw.width = self.info.width as i32;
            raw.height = self.info.height as i32;
            raw.codec_type = sys::AVMediaType::AVMEDIA_TYPE_VIDEO;
        }
        let Ok(DecoderBackend::Hardware(device)) = backend(&parameters) else {
            return self;
        };
        if device.kind() != sys::AVHWDeviceType::AV_HWDEVICE_TYPE_CUDA {
            return self;
        }
        let open = || {
            let gpu = CudaFrames::new(&device, self.info.width, self.info.height)?;
            Self::open_with_transport(
                &self.source,
                0,
                pixel_limit,
                cancellation,
                self.raw_preview,
                Some(gpu),
            )
        };
        match open() {
            Ok(Some(gpu)) if gpu.info == self.info => gpu,
            Ok(_) => self,
            Err(error) => {
                tracing::debug!(%error, "Using CPU RED decoding");
                self
            }
        }
    }

    fn open_with_transport(
        source: &AssetSnapshot,
        track: u32,
        pixel_limit: Option<i64>,
        cancellation: Option<&DecodeControl>,
        raw_preview: bool,
        #[cfg(target_os = "linux")] gpu: Option<CudaFrames>,
    ) -> Result<Option<Self>, String> {
        let Some(extension) = source.path().extension().and_then(|ext| ext.to_str()) else {
            return Ok(None);
        };
        let codec = extension.to_ascii_lowercase();
        #[cfg(target_os = "linux")]
        let codec = if gpu.is_some() {
            "r3d-cuda".into()
        } else {
            codec
        };
        let Some(executable) = worker_executable(&codec) else {
            return Ok(None);
        };
        let Some(provider) = provider_path(&executable, &codec) else {
            return Ok(None);
        };
        if track != 0 || source.asset().has_bound_reader() || !provider.is_file() {
            return Ok(None);
        }
        source.verify_current()?;
        let path = std::path::absolute(source.path()).map_err(|error| error.to_string())?;
        let mut command = Command::new(executable);
        if matches!(codec.as_str(), "r3d" | "r3d-cuda") {
            if raw_preview {
                command.env("SHRIMPLY_RED_PREVIEW", "1");
            } else {
                command.env_remove("SHRIMPLY_RED_PREVIEW");
            }
        }
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if let Some(base) = shrimply_codec_ipc::packages::remote()
            && let Some(package) = shrimply_codec_ipc::packages::Codec::for_extension(&codec)
            && let Some(directory) = provider.parent()
        {
            let (variable, runtime) = package.runtime();
            command
                .env("SHRIMPLY_CODEC_PACKAGES", base)
                .env(variable, directory.join(runtime));
        }
        let shared = || {
            let node = NodeBuilder::new()
                .create::<VideoService>()
                .map_err(|error| error.to_string())?;
            // Flatpak instances can share IPC storage while reusing process IDs.
            let name = format!("shrimply-codec-v1-{}", node.id());
            let subscriber = video_channel(&node, &name)?
                .subscriber_builder()
                .create()
                .map_err(|error| error.to_string())?;
            Ok::<_, String>((
                Transport::Shared {
                    subscriber,
                    _node: node,
                },
                name,
            ))
        };
        #[cfg(not(target_os = "linux"))]
        let (transport, name) = shared()?;
        #[cfg(target_os = "linux")]
        let (transport, name) = if let Some(gpu) = gpu {
            command.env("SHRIMPLY_CODEC_CUDA_UUID", gpu.device_uuid()?);
            (Transport::Cuda(gpu), "cuda".into())
        } else {
            shared()?
        };
        let process = Worker::start(command.arg(&name).arg(codec).arg(path))?;
        let info = match process.reply(|| cancellation.is_some_and(DecodeControl::superseded))? {
            Some(Reply::Opened(info)) => info,
            None => return Err("Vendor video open superseded".into()),
            Some(Reply::Frame) => return Err("Expected vendor video metadata".into()),
        };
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
            transport,
            info,
            #[cfg(target_os = "linux")]
            raw_preview,
            next: 0,
            pending: None,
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
        let result = self.read_frame(controls);
        #[cfg(target_os = "linux")]
        if let Err(error) = &result
            && matches!(self.transport, Transport::Cuda(_))
            && let Some(mut cpu) = Self::open(
                &self.source,
                0,
                None,
                controls.into_iter().flatten().next(),
                self.raw_preview,
            )?
        {
            tracing::warn!(%error, "Retrying RED frame on CPU");
            cpu.next = self.next;
            *self = cpu;
            return self.read_frame(controls);
        }
        result
    }

    fn read_frame(&mut self, controls: DecodeControls<'_>) -> Result<NextFrame, String> {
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
        let frame = loop {
            if self.pending.is_none() {
                let result = match &self.transport {
                    Transport::Shared { .. } => {
                        self.pending = Some(Pending {
                            index: self.next,
                            gpu_frame: None,
                        });
                        self.process.input.write_all(&self.next.to_le_bytes())
                    }
                    #[cfg(target_os = "linux")]
                    Transport::Cuda(cuda) => {
                        let (gpu_frame, request) = cuda.frame(self.next)?;
                        self.pending = Some(Pending {
                            index: self.next,
                            gpu_frame: Some(gpu_frame),
                        });
                        self.process.input.write_all(&request)
                    }
                };
                result.map_err(|error| format!("Request vendor frame: {error}"))?;
            }
            match self.process.reply(superseded)? {
                Some(Reply::Frame) => {}
                None => return Ok(NextFrame::Superseded),
                Some(Reply::Opened(_)) => return Err("Expected vendor frame completion".into()),
            }
            let pending = self
                .pending
                .take()
                .expect("ready vendor frame was requested");
            let sample = match &self.transport {
                Transport::Shared { subscriber, .. } => Some(
                    subscriber
                        .receive()
                        .map_err(|error| error.to_string())?
                        .ok_or("Codec worker did not publish a frame")?,
                ),
                #[cfg(target_os = "linux")]
                Transport::Cuda(_) => None,
            };
            if pending.index == self.next {
                break (pending.gpu_frame, sample);
            }
        };
        if superseded() {
            return Ok(NextFrame::Superseded);
        }
        self.source.verify_current()?;
        let frame = match frame {
            (Some(mut gpu), _) => {
                gpu.set_color_range(ffmpeg::color::Range::JPEG);
                VideoFrame::new(gpu)?
            }
            (_, Some(sample)) => self.frame_from_sample(sample)?,
            _ => return Err("Missing vendor frame".into()),
        };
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
            self.source.verify_current()?;
            self.next = index.saturating_add(1);
            return Ok(NextFrame::Frame(frame));
        }
        self.next = index;
        self.next_frame(controls)
    }

    fn frame_from_sample(&self, sample: VideoSample) -> Result<VideoFrame, String> {
        let (width, height) = self.dimensions();
        let stride = width
            .checked_mul(RGB48_BYTES_PER_PIXEL)
            .filter(|value| *value <= i32::MAX as u32)
            .ok_or("Invalid shared RGB frame stride")?;
        let bytes = sample.payload();
        if u64::from(stride) * u64::from(height) + FRAME_PADDING as u64 != bytes.len() as u64 {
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
                sys::AV_BUFFER_FLAG_READONLY,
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
