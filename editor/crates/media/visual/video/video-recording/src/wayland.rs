use crate::{
    LiveSessionEvent, LiveVideoConfig, live_preview, positive_fps_parts, screen::CaptureRecorder,
    writer::CaptureFormat,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::os::fd::OwnedFd;

use std::rc::Rc;
use std::sync::{Arc, Mutex, mpsc};

use std::thread;

use ffmpeg::format::Pixel;
use ffmpeg_next as ffmpeg;
use futures_util::StreamExt;
use panko_core::Fraction;
use pipewire as pw;
use pw::spa::{
    self,
    buffer::meta::{MetaHeader, MetaHeaderFlags},
    param::format::{MediaSubtype, MediaType},
    pod::Pod,
};
use shrimply_local_ipc::portal;
use zbus::{
    Connection, Proxy,
    zvariant::{ObjectPath, OwnedValue, Value},
};

const SESSION_INTERFACE: &str = "org.freedesktop.portal.Session";
const RECORDING_SOURCES: u32 = 1 | 2; // MONITOR | WINDOW
const CURSOR_HIDDEN: u32 = 1;
const CURSOR_EMBEDDED: u32 = 2;

#[derive(Default)]
struct PortalState {
    connection: Option<Connection>,
    request_path: Option<String>,
    session_path: Option<String>,
}

enum PortalError {
    Cancelled,
    Failed(String),
}

impl PortalError {
    fn err(message: impl Into<String>) -> Self {
        Self::Failed(message.into())
    }
}

impl From<zbus::Error> for PortalError {
    fn from(error: zbus::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

struct PipeWireTarget {
    node_id: u32,
    serial: Option<u64>,
}

async fn open_portal_stream_with_cursor(
    state: &mut PortalState,
    show_cursor: bool,
    restore_token: Option<String>,
) -> Result<
    (
        OwnedFd,
        PipeWireTarget,
        Option<String>,
        zbus::proxy::SignalStream<'static>,
    ),
    PortalError,
> {
    let proxy = portal::desktop("org.freedesktop.portal.ScreenCast").await?;
    state.connection = Some(proxy.connection().clone());
    let sources = proxy.get_property::<u32>("AvailableSourceTypes").await? & RECORDING_SOURCES;
    if sources == 0 {
        return Err(PortalError::err(
            "The desktop portal does not support screen or application capture",
        ));
    }
    let mut created = portal::request(&proxy, &mut state.request_path, "CreateSession", |token| {
        (HashMap::from([
            (
                "session_handle_token",
                Value::from(format!("shrimply_{}", uuid::Uuid::new_v4().simple())),
            ),
            ("handle_token", Value::from(token)),
        ]),)
    })
    .await?
    .ok_or(PortalError::Cancelled)?;
    let session_path = created
        .remove("session_handle")
        .and_then(|v| String::try_from(v).ok())
        .ok_or_else(|| PortalError::err("The portal did not return a screen-cast session"))?;
    state.session_path = Some(session_path.clone());
    let session =
        ObjectPath::try_from(session_path.as_str()).map_err(|e| PortalError::err(e.to_string()))?;
    let session_proxy = Proxy::new(
        proxy.connection(),
        portal::BUS,
        &session_path[..],
        SESSION_INTERFACE,
    )
    .await?;
    let closed = session_proxy.receive_signal("Closed").await?;
    let version = proxy.get_property::<u32>("version").await?;
    let mut options = HashMap::from([
        ("types", Value::from(sources)),
        ("multiple", Value::from(false)),
    ]);
    if version >= 2 {
        let modes = proxy.get_property::<u32>("AvailableCursorModes").await?;
        let mode = if show_cursor && modes & CURSOR_EMBEDDED != 0 {
            CURSOR_EMBEDDED
        } else {
            CURSOR_HIDDEN
        };
        if modes & mode != 0 {
            options.insert("cursor_mode", Value::from(mode));
        }
    }
    if version >= 4 {
        options.insert("persist_mode", Value::from(1u32));
        if let Some(token) = restore_token {
            options.insert("restore_token", Value::from(token));
        }
    }
    portal::request(&proxy, &mut state.request_path, "SelectSources", |token| {
        options.insert("handle_token", Value::from(token));
        (&session, options)
    })
    .await?
    .ok_or(PortalError::Cancelled)?;
    let mut started = portal::request(&proxy, &mut state.request_path, "Start", |token| {
        (
            &session,
            "",
            HashMap::from([("handle_token", Value::from(token))]),
        )
    })
    .await?
    .ok_or(PortalError::Cancelled)?;
    type Stream = (u32, HashMap<String, OwnedValue>);
    let (node_id, mut properties) = started
        .remove("streams")
        .and_then(|v| Vec::<Stream>::try_from(v).ok())
        .and_then(|mut streams| streams.pop())
        .ok_or_else(|| PortalError::err("The portal did not return a PipeWire stream"))?;
    let serial = properties
        .remove("pipewire-serial")
        .and_then(|v| u64::try_from(v).ok());
    let restore = started
        .remove("restore_token")
        .and_then(|v| String::try_from(v).ok());
    let fd: zbus::zvariant::OwnedFd = proxy
        .call(
            "OpenPipeWireRemote",
            &(session, HashMap::<&str, Value<'_>>::new()),
        )
        .await?;
    Ok((
        fd.into(),
        PipeWireTarget { node_id, serial },
        restore,
        closed,
    ))
}

async fn until_cancelled<F: Future>(
    future: F,
    cancelled: &async_channel::Receiver<()>,
) -> Result<F::Output, PortalError> {
    tokio::select! {
        output = future => Ok(output),
        _ = cancelled.recv() => Err(PortalError::Cancelled),
    }
}

async fn close_portal_object(connection: &Connection, path: &str, interface: &str) {
    let _ = connection
        .call_method(Some(portal::BUS), path, Some(interface), "Close", &())
        .await;
}

fn capture_format(
    format: spa::param::video::VideoFormat,
    width: u32,
    height: u32,
) -> Result<CaptureFormat, String> {
    let (pixel, has_alpha) = match format {
        spa::param::video::VideoFormat::BGRx => (Pixel::BGRZ, false),
        spa::param::video::VideoFormat::RGBx => (Pixel::RGBZ, false),
        spa::param::video::VideoFormat::BGRA => (Pixel::BGRA, true),
        spa::param::video::VideoFormat::RGBA => (Pixel::RGBA, true),
        other => return Err(format!("Unsupported PipeWire video format {other:?}")),
    };
    Ok(CaptureFormat {
        pixel,
        width,
        height,
        alpha: Some(has_alpha),
    })
}

enum LiveScreenCommand {
    StartRecording(Fraction),
    StopRecording,
    SourceClosed,
    Stop,
}

struct PortalCapture {
    commands: pw::channel::Sender<LiveScreenCommand>,
    connection: Connection,
    restore_token: Option<String>,
}

struct ScreenRestore {
    closed: async_channel::Receiver<()>,
    _connection: Connection,
    token: Option<String>,
}

pub struct LiveScreenSession {
    preview: live_preview::ItemCapture,
    cancel: async_channel::Sender<()>,
    closed: async_channel::Receiver<()>,
    portal: Arc<Mutex<Option<PortalCapture>>>,
    events: mpsc::Receiver<LiveSessionEvent>,
}

impl LiveScreenSession {
    pub fn start(config: LiveVideoConfig) -> Result<Self, String> {
        Ok(Self::open(config, None))
    }

    fn open(config: LiveVideoConfig, restore: Option<ScreenRestore>) -> Self {
        let (cancel, cancelled) = async_channel::bounded(1);
        let (closed_tx, closed) = async_channel::bounded(1);
        let portal = Arc::new(Mutex::new(None));
        let (event_tx, events) = mpsc::channel();
        let worker_portal = portal.clone();
        let preview = live_preview::ItemCapture::start(config.item_id);
        if let Ok(runtime) = shrimply_rpc::client_runtime() {
            runtime.spawn(async move {
                run_live_portal(cancelled, worker_portal, event_tx, config, preview, restore).await;
                preview.finish();
                closed_tx.close();
            });
        } else {
            let _ = event_tx.send(LiveSessionEvent::Error(
                "Could not start Tokio runtime for screen capture".into(),
            ));
            preview.finish();
            closed_tx.close();
        }
        Self {
            preview,
            cancel,
            closed,
            portal,
            events,
        }
    }

    pub fn reconfigure(&mut self, config: LiveVideoConfig) -> bool {
        let restore = {
            let mut portal = self.portal.lock().expect("screen capture portal");
            let Some(capture) = portal.as_mut() else {
                return false;
            };
            ScreenRestore {
                closed: self.closed.clone(),
                _connection: capture.connection.clone(),
                token: capture.restore_token.take(),
            }
        };
        self.stop();
        *self = Self::open(config, Some(restore));
        true
    }

    fn send(&self, command: LiveScreenCommand) {
        if let Ok(portal) = self.portal.lock()
            && let Some(capture) = portal.as_ref()
        {
            let _ = capture.commands.send(command);
        }
    }

    pub fn stop(&self) {
        if self.cancel.close() {
            self.preview.finish();
        }
    }
}

crate::impl_live_session!(
    LiveScreenSession,
    events,
    send = |this, cmd| this.send(cmd),
    start = |fps| LiveScreenCommand::StartRecording(fps),
    stop_recording = LiveScreenCommand::StopRecording
);

async fn run_live_portal(
    cancelled: async_channel::Receiver<()>,
    portal: Arc<Mutex<Option<PortalCapture>>>,
    events: mpsc::Sender<LiveSessionEvent>,
    config: LiveVideoConfig,
    preview: live_preview::ItemCapture,
    mut restore: Option<ScreenRestore>,
) {
    let restore_token = if let Some(previous) = &mut restore {
        if until_cancelled(previous.closed.recv(), &cancelled)
            .await
            .is_err()
        {
            return;
        }
        previous.token.take()
    } else {
        None
    };
    let mut state = PortalState::default();
    let result = until_cancelled(
        open_portal_stream_with_cursor(&mut state, config.show_cursor, restore_token),
        &cancelled,
    )
    .await
    .and_then(|result| result);
    drop(restore);
    match result {
        Ok((fd, target, restore_token, mut closed)) => {
            let (command_tx, command_rx) = pw::channel::channel();
            let connection = state.connection.clone().expect("open portal connection");
            if let Ok(mut portal) = portal.lock() {
                *portal = Some(PortalCapture {
                    commands: command_tx.clone(),
                    connection,
                    restore_token,
                });
            }
            thread::spawn(move || {
                if let Err(error) =
                    run_live_pipewire(fd, target, command_rx, events.clone(), config, preview)
                {
                    let _ = events.send(LiveSessionEvent::Error(error));
                }
            });
            let command = if until_cancelled(closed.next(), &cancelled).await.is_ok() {
                LiveScreenCommand::SourceClosed
            } else {
                LiveScreenCommand::Stop
            };
            let _ = command_tx.send(command);
        }
        Err(PortalError::Cancelled) => {
            let _ = events.send(LiveSessionEvent::Cancelled);
        }
        Err(PortalError::Failed(error)) => {
            let _ = events.send(LiveSessionEvent::Error(error));
        }
    }
    let PortalState {
        connection,
        request_path,
        session_path,
    } = state;
    if let Some(connection) = connection {
        if let Some(path) = request_path {
            close_portal_object(&connection, &path, portal::REQUEST).await;
        }
        if let Some(path) = session_path {
            close_portal_object(&connection, &path, SESSION_INTERFACE).await;
        }
    }
}

struct LivePipeWireState {
    mainloop: pw::main_loop::MainLoopRc,
    format: Option<CaptureFormat>,
    recorder: CaptureRecorder,
    error: Option<String>,
}

impl LivePipeWireState {
    fn fail(&mut self, error: impl Into<String>) {
        self.error = Some(error.into());
        self.mainloop.quit();
    }
}

fn run_live_pipewire(
    fd: OwnedFd,
    target: PipeWireTarget,
    command_rx: pw::channel::Receiver<LiveScreenCommand>,
    events: mpsc::Sender<LiveSessionEvent>,
    config: LiveVideoConfig,
    preview: live_preview::ItemCapture,
) -> Result<(), String> {
    pw::init();
    ffmpeg::init().map_err(|e| e.to_string())?;
    let mainloop = pw::main_loop::MainLoopRc::new(None).map_err(|e| e.to_string())?;
    let context = pw::context::ContextRc::new(&mainloop, None).map_err(|e| e.to_string())?;
    let core = context.connect_fd_rc(fd, None).map_err(|e| e.to_string())?;
    let mut properties = pw::properties::properties! {
        *pw::keys::MEDIA_TYPE => "Video",
        *pw::keys::MEDIA_CATEGORY => "Capture",
        *pw::keys::MEDIA_ROLE => "Screen",
    };
    let node_id = if let Some(serial) = target.serial {
        properties.insert(*pw::keys::TARGET_OBJECT, serial.to_string());
        None
    } else {
        Some(target.node_id)
    };
    let stream = pw::stream::StreamBox::new(&core, "Shrimply live screen", properties)
        .map_err(|e| e.to_string())?;
    let state = Rc::new(RefCell::new(LivePipeWireState {
        mainloop: mainloop.clone(),
        format: None,
        recorder: CaptureRecorder::new(preview, events),
        error: None,
    }));

    let cmd_state = state.clone();
    let _commands = command_rx.attach(mainloop.loop_(), move |command| {
        let mut st = cmd_state.borrow_mut();
        match command {
            LiveScreenCommand::StartRecording(fps) if st.error.is_none() => {
                st.recorder.begin(fps);
            }
            LiveScreenCommand::StartRecording(_) => {}
            LiveScreenCommand::StopRecording => st.recorder.finish(),
            LiveScreenCommand::SourceClosed => st.fail("The screen-sharing session ended"),
            LiveScreenCommand::Stop => st.mainloop.quit(),
        }
    });

    let _listener = stream
        .add_local_listener_with_user_data(state.clone())
        .state_changed(move |_, state, old, new| {
            use pw::stream::StreamState;
            let error = match (old, new) {
                (_, StreamState::Error(error)) => format!("PipeWire stream failed: {error}"),
                (StreamState::Paused | StreamState::Streaming, StreamState::Unconnected) => {
                    "The selected screen disconnected from PipeWire".into()
                }
                _ => return,
            };
            state.borrow_mut().fail(error);
        })
        .param_changed(move |_, state, id, parameter| {
            let Some(parameter) =
                parameter.filter(|_| id == spa::param::ParamType::Format.as_raw())
            else {
                return;
            };
            let mut st = state.borrow_mut();
            let result = (|| -> Result<(), String> {
                let (mt, ms) =
                    spa::param::format_utils::parse_format(parameter).map_err(|e| e.to_string())?;
                if mt != MediaType::Video || ms != MediaSubtype::Raw {
                    return Err("PipeWire negotiated a non-video stream".into());
                }
                let mut info = spa::param::video::VideoInfoRaw::new();
                info.parse(parameter).map_err(|e| e.to_string())?;
                let (w, h) = (info.size().width, info.size().height);
                if w < 2 || h < 2 {
                    return Err(format!("PipeWire negotiated invalid size {w}x{h}"));
                }
                let mut input = capture_format(info.format(), w, h)?;
                if !config.capture_alpha {
                    input.alpha = None;
                }
                st.format = Some(input);
                Ok(())
            })();
            if let Err(error) = result {
                st.fail(error);
            }
        })
        .process(move |stream, state| {
            let mut st = state.borrow_mut();
            if let Err(error) = process_live_frame(stream, &mut st) {
                st.fail(error);
            }
        })
        .register()
        .map_err(|e| e.to_string())?;

    let (num, denom) = positive_fps_parts(config.fps);
    let rate = spa::utils::Fraction {
        num: num.min(i64::from(u32::MAX)) as u32,
        denom: denom.min(i64::from(u32::MAX)) as u32,
    };
    let format = spa::pod::object!(
        spa::utils::SpaTypes::ObjectParamFormat,
        spa::param::ParamType::EnumFormat,
        spa::pod::property!(
            spa::param::format::FormatProperties::MediaType,
            Id,
            MediaType::Video
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::MediaSubtype,
            Id,
            MediaSubtype::Raw
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFormat,
            Choice,
            Enum,
            Id,
            spa::param::video::VideoFormat::BGRA,
            spa::param::video::VideoFormat::BGRA,
            spa::param::video::VideoFormat::RGBA,
            spa::param::video::VideoFormat::BGRx,
            spa::param::video::VideoFormat::RGBx
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFramerate,
            Choice,
            Range,
            Fraction,
            rate,
            spa::utils::Fraction { num: 0, denom: 1 },
            rate
        )
    );
    let bytes = spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(format),
    )
    .map_err(|e| e.to_string())?
    .0
    .into_inner();
    let mut parameters = [Pod::from_bytes(&bytes).ok_or("Could not build PipeWire video format")?];
    stream
        .connect(
            spa::utils::Direction::Input,
            node_id,
            pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
            &mut parameters,
        )
        .map_err(|e| e.to_string())?;
    mainloop.run();

    let mut st = state.borrow_mut();
    st.recorder.finish();
    st.error.take().map_or(Ok(()), Err)
}

fn process_live_frame(
    stream: &pw::stream::Stream,
    state: &mut LivePipeWireState,
) -> Result<(), String> {
    let (Some(format), Some(mut buffer)) = (state.format, stream.dequeue_buffer()) else {
        return Ok(());
    };
    let header = buffer.find_meta::<MetaHeader>();
    if header.is_some_and(|h| h.flags().contains(MetaHeaderFlags::CORRUPTED)) {
        return Ok(());
    }
    let timestamp = header.map(MetaHeader::pts).filter(|&v| v >= 0);
    let data = buffer
        .datas_mut()
        .first_mut()
        .ok_or("PipeWire returned a video buffer without data")?;
    let chunk = data.chunk();
    if chunk.flags().contains(spa::buffer::ChunkFlags::CORRUPTED) || chunk.size() == 0 {
        return Ok(());
    }
    let (offset, size, stride, data_type) = (
        chunk.offset() as usize,
        chunk.size() as usize,
        chunk.stride(),
        data.type_(),
    );
    let bytes = data
        .data()
        .ok_or_else(|| format!("PipeWire returned an unmapped {data_type:?} video buffer"))?;
    let end = offset
        .checked_add(size)
        .filter(|&end| end <= bytes.len())
        .ok_or("PipeWire returned video data outside its mapped buffer")?;
    state
        .recorder
        .push_frame(format, stride, &bytes[offset..end], timestamp);
    Ok(())
}
