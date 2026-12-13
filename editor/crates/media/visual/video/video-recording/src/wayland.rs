use crate::{
    LiveSessionEvent, LiveVideoConfig, live_preview, positive_fps, screen::CaptureRecorder,
    writer::CaptureFormat,
};
use std::borrow::Cow;
use std::cell::RefCell;
use std::future::{Future, poll_fn};
use std::os::fd::OwnedFd;
use std::pin::pin;
use std::rc::Rc;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU32, Ordering},
    mpsc,
};
use std::task::Poll;
use std::thread;

use ffmpeg::format::Pixel;
use ffmpeg_next as ffmpeg;
use gio::prelude::{DBusProxyExt, UnixFDListExtManual};
use glib::variant::{Handle, ObjectPath, ToVariant};
use panko_core::Fraction;
use pipewire as pw;
use pw::spa::{
    self,
    buffer::meta::{MetaHeader, MetaHeaderFlags},
    param::format::{MediaSubtype, MediaType},
    pod::Pod,
};

const PORTAL_DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const SCREENCAST_INTERFACE: &str = "org.freedesktop.portal.ScreenCast";
const REQUEST_INTERFACE: &str = "org.freedesktop.portal.Request";
const SESSION_INTERFACE: &str = "org.freedesktop.portal.Session";
const RECORDING_SOURCES: u32 = 1 | 2; // MONITOR | WINDOW
const CURSOR_HIDDEN: u32 = 1;
const CURSOR_EMBEDDED: u32 = 2;
static PORTAL_TOKEN: AtomicU32 = AtomicU32::new(1);

#[derive(Default)]
struct PortalState {
    connection: Option<gio::DBusConnection>,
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

impl From<glib::Error> for PortalError {
    fn from(error: glib::Error) -> Self {
        if error.matches(gio::IOErrorEnum::Cancelled) {
            Self::Cancelled
        } else {
            Self::Failed(error.to_string())
        }
    }
}

struct PipeWireTarget {
    node_id: u32,
    serial: Option<u64>,
}

struct PortalClient<'a> {
    proxy: gio::DBusProxy,
    state: Rc<RefCell<PortalState>>,
    cancelled: &'a async_channel::Receiver<()>,
}

impl<'a> PortalClient<'a> {
    async fn connect(
        state: Rc<RefCell<PortalState>>,
        cancelled: &'a async_channel::Receiver<()>,
    ) -> Result<Self, PortalError> {
        let proxy = until_cancelled(
            gio::DBusProxy::for_bus_future(
                gio::BusType::Session,
                gio::DBusProxyFlags::NONE,
                None,
                PORTAL_DESTINATION,
                PORTAL_PATH,
                SCREENCAST_INTERFACE,
            ),
            cancelled,
        )
        .await
        .ok_or(PortalError::Cancelled)??;
        state.borrow_mut().connection = Some(proxy.connection());
        Ok(Self {
            proxy,
            state,
            cancelled,
        })
    }

    fn cached_u32(&self, name: &str) -> u32 {
        self.proxy
            .cached_property(name)
            .and_then(|value| value.get::<u32>())
            .unwrap_or_default()
    }

    async fn request(
        &self,
        method: &str,
        request_token: &str,
        parameters: glib::Variant,
    ) -> Result<glib::VariantDict, PortalError> {
        let connection = self.proxy.connection();
        let sender = connection
            .unique_name()
            .ok_or_else(|| PortalError::err("The D-Bus connection has no unique name"))?
            .trim_start_matches(':')
            .replace('.', "_");
        let path = format!("{PORTAL_PATH}/request/{sender}/{request_token}");
        self.state.borrow_mut().request_path = Some(path.clone());
        let (tx, rx) = async_channel::bounded(1);
        let subscription = connection.subscribe_to_signal(
            Some(PORTAL_DESTINATION),
            Some(REQUEST_INTERFACE),
            Some("Response"),
            Some(&path),
            None,
            gio::DBusSignalFlags::NO_MATCH_RULE,
            move |signal| {
                let _ = tx.try_send(signal.parameters.clone());
            },
        );
        let response = async {
            until_cancelled(
                self.proxy
                    .call_future(method, Some(&parameters), gio::DBusCallFlags::NONE, -1),
                self.cancelled,
            )
            .await
            .ok_or(PortalError::Cancelled)??;
            until_cancelled(rx.recv(), self.cancelled)
                .await
                .ok_or(PortalError::Cancelled)?
                .map_err(|error| PortalError::err(error.to_string()))
        }
        .await;
        drop(subscription);
        let response = response?;
        if self.state.borrow().request_path.as_deref() == Some(path.as_str()) {
            self.state.borrow_mut().request_path = None;
        }
        match response
            .child_value(0)
            .get::<u32>()
            .ok_or_else(|| PortalError::err("The portal returned an invalid response"))?
        {
            0 => variant_dict(&response.child_value(1))
                .ok_or_else(|| PortalError::err("The portal returned invalid response data")),
            1 => Err(PortalError::Cancelled),
            _ => Err(PortalError::err(format!(
                "The screen-cast portal rejected {method}"
            ))),
        }
    }

    async fn open_pipewire_fd(&self, session: ObjectPath) -> Result<OwnedFd, PortalError> {
        let (result, fd_list) = until_cancelled(
            self.proxy.call_with_unix_fd_list_future(
                "OpenPipeWireRemote",
                Some(&glib::Variant::tuple_from_iter([
                    session.to_variant(),
                    glib::VariantDict::new(None).end(),
                ])),
                gio::DBusCallFlags::NONE,
                -1,
                None::<&gio::UnixFDList>,
            ),
            self.cancelled,
        )
        .await
        .ok_or(PortalError::Cancelled)??;
        let (handle,) = result.get::<(Handle,)>().ok_or_else(|| {
            PortalError::err("The portal returned an invalid PipeWire file descriptor")
        })?;
        Ok(fd_list
            .ok_or_else(|| {
                PortalError::err("The portal returned no PipeWire file descriptor list")
            })?
            .get(handle.0)?)
    }
}

fn request_options() -> (String, glib::VariantDict) {
    let tok = token("request");
    let options = glib::VariantDict::new(None);
    options.insert_value("handle_token", &tok.to_variant());
    (tok, options)
}

fn variant_dict(variant: &glib::Variant) -> Option<glib::VariantDict> {
    variant
        .is_type(glib::VariantTy::VARDICT)
        .then(|| glib::VariantDict::new(Some(variant)))
}

async fn open_portal_stream_with_cursor(
    state: Rc<RefCell<PortalState>>,
    cancelled: &async_channel::Receiver<()>,
    show_cursor: bool,
    restore_token: Option<String>,
) -> Result<(OwnedFd, PipeWireTarget, Option<String>), PortalError> {
    let portal = PortalClient::connect(state.clone(), cancelled).await?;
    let recording_sources = portal.cached_u32("AvailableSourceTypes") & RECORDING_SOURCES;
    if recording_sources == 0 {
        return Err(PortalError::err(
            "The desktop portal does not support screen or application capture",
        ));
    }

    let (create_token, create_options) = request_options();
    create_options.insert_value("session_handle_token", &token("session").to_variant());
    let create_results = portal
        .request(
            "CreateSession",
            &create_token,
            glib::Variant::tuple_from_iter([create_options.end()]),
        )
        .await?;
    let session_path = create_results
        .lookup_value("session_handle", None)
        .and_then(|value| value.get::<String>())
        .ok_or_else(|| PortalError::err("The portal did not return a screen-cast session"))?;
    state.borrow_mut().session_path = Some(session_path.clone());
    let session = ObjectPath::try_from(session_path.as_str())
        .map_err(|error| PortalError::err(error.to_string()))?;

    let cursor_modes = portal.cached_u32("AvailableCursorModes");
    let cursor_mode = if show_cursor && cursor_modes & CURSOR_EMBEDDED != 0 {
        CURSOR_EMBEDDED
    } else {
        CURSOR_HIDDEN
    };
    let (select_token, select_options) = request_options();
    select_options.insert_value("types", &recording_sources.to_variant());
    select_options.insert_value("multiple", &false.to_variant());
    let version = portal.cached_u32("version");
    if version >= 2 && cursor_modes & cursor_mode != 0 {
        select_options.insert_value("cursor_mode", &cursor_mode.to_variant());
    }
    if version >= 4 {
        select_options.insert_value("persist_mode", &1u32.to_variant());
        if let Some(token) = restore_token {
            select_options.insert_value("restore_token", &token.to_variant());
        }
    }
    portal
        .request(
            "SelectSources",
            &select_token,
            glib::Variant::tuple_from_iter([session.clone().to_variant(), select_options.end()]),
        )
        .await?;

    let (start_token, start_options) = request_options();
    let start_results = portal
        .request(
            "Start",
            &start_token,
            glib::Variant::tuple_from_iter([
                session.clone().to_variant(),
                "".to_variant(),
                start_options.end(),
            ]),
        )
        .await?;
    let streams = start_results
        .lookup_value("streams", None)
        .filter(|variant| variant.is_container())
        .ok_or_else(|| PortalError::err("The portal did not return a PipeWire stream"))?;
    let count = streams.n_children();
    if count == 0 {
        return Err(PortalError::err(
            "The portal returned an empty PipeWire stream list",
        ));
    }
    if count != 1 {
        tracing::warn!(
            streams = count,
            "portal returned multiple streams; using the last"
        );
    }
    let last = streams.child_value(count - 1);
    let node_id = last
        .child_value(0)
        .get::<u32>()
        .ok_or_else(|| PortalError::err("The portal did not return a PipeWire stream"))?;
    let serial = variant_dict(&last.child_value(1))
        .and_then(|props| props.lookup_value("pipewire-serial", None))
        .and_then(|value| value.get::<u64>());
    let target = PipeWireTarget { node_id, serial };
    let fd = portal.open_pipewire_fd(session).await?;
    let restore_token = start_results
        .lookup_value("restore_token", None)
        .and_then(|value| value.get::<String>());
    Ok((fd, target, restore_token))
}

async fn until_cancelled<F: Future>(
    future: F,
    cancelled: &async_channel::Receiver<()>,
) -> Option<F::Output> {
    let mut future = pin!(future);
    let mut cancellation = pin!(cancelled.recv());
    poll_fn(|context| {
        if let Poll::Ready(value) = future.as_mut().poll(context) {
            Poll::Ready(Some(value))
        } else if cancellation.as_mut().poll(context).is_ready() {
            Poll::Ready(None)
        } else {
            Poll::Pending
        }
    })
    .await
}

fn token(prefix: &str) -> String {
    format!(
        "shrimply_{prefix}_{}",
        PORTAL_TOKEN.fetch_add(1, Ordering::Relaxed)
    )
}

async fn close_portal_object(connection: &gio::DBusConnection, path: &str, interface: &str) {
    let _ = connection
        .call_future(
            Some(PORTAL_DESTINATION),
            path,
            interface,
            "Close",
            None,
            None,
            gio::DBusCallFlags::NONE,
            -1,
        )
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

fn fps_parts(fps: Fraction) -> (u32, u32) {
    let fps = positive_fps(fps);
    (
        panko_core::fraction_numerator(fps).clamp(1, i64::from(u32::MAX)) as u32,
        panko_core::fraction_denominator(fps).clamp(1, i64::from(u32::MAX)) as u32,
    )
}

enum LiveScreenCommand {
    StartRecording(Fraction),
    StopRecording,
    SourceClosed,
    Stop,
}

struct PortalCapture {
    commands: pw::channel::Sender<LiveScreenCommand>,
    connection: gio::DBusConnection,
    restore_token: Option<String>,
}

struct ScreenRestore {
    closed: async_channel::Receiver<()>,
    _connection: gio::DBusConnection,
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
        thread::spawn(move || {
            glib::MainContext::new().block_on(run_live_portal(
                cancelled,
                worker_portal,
                event_tx,
                config,
                preview,
                restore,
            ));
            preview.finish();
            closed_tx.close();
        });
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

    pub fn begin_recording(&self, fps: Fraction) {
        self.send(LiveScreenCommand::StartRecording(fps));
    }

    pub fn stop_recording(&self) {
        self.send(LiveScreenCommand::StopRecording);
    }

    pub fn stop(&self) {
        if self.cancel.close() {
            self.preview.finish();
        }
    }

    pub fn try_event(&self) -> Result<LiveSessionEvent, mpsc::TryRecvError> {
        self.events.try_recv()
    }
}

impl Drop for LiveScreenSession {
    fn drop(&mut self) {
        self.stop();
    }
}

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
            .is_none()
        {
            return;
        }
        previous.token.take()
    } else {
        None
    };
    let state = Rc::new(RefCell::new(PortalState::default()));
    let result = open_portal_stream_with_cursor(
        state.clone(),
        &cancelled,
        config.show_cursor,
        restore_token,
    )
    .await;
    drop(restore);
    match result {
        Ok((fd, target, restore_token)) => {
            let (command_tx, command_rx) = pw::channel::channel();
            let (connection, session_path) = {
                let s = state.borrow();
                (
                    s.connection.clone().expect("open portal connection"),
                    s.session_path.clone().expect("open portal session"),
                )
            };
            let on_closed = command_tx.clone();
            let subscription = connection.subscribe_to_signal(
                Some(PORTAL_DESTINATION),
                Some(SESSION_INTERFACE),
                Some("Closed"),
                Some(&session_path),
                None,
                gio::DBusSignalFlags::NONE,
                move |_| {
                    let _ = on_closed.send(LiveScreenCommand::SourceClosed);
                },
            );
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
            let _ = cancelled.recv().await;
            drop(subscription);
            let _ = command_tx.send(LiveScreenCommand::Stop);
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
    } = state.take();
    if let Some(connection) = connection {
        if let Some(path) = request_path {
            close_portal_object(&connection, &path, REQUEST_INTERFACE).await;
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

    let (num, denom) = fps_parts(config.fps);
    let rate = spa::utils::Fraction { num, denom };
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
    state.recorder.push_frame(
        format,
        stride,
        Cow::Borrowed(&bytes[offset..end]),
        timestamp,
    );
    Ok(())
}
