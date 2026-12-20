//! Native Wayland clipboard and file drops attached to the window's live wl_display on its own
//! EventQueue so reads/writes never rely on external CLI tools or conflict with winit.
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use rustix::{
    event::{EventfdFlags, PollFd, PollFlags, Timespec, eventfd, poll},
    io::Errno,
    pipe::{PipeFlags, pipe_with},
};
use std::{
    collections::HashMap,
    fs::File,
    io::{self, Write},
    os::fd::{AsFd, OwnedFd},
    sync::{
        Arc, Mutex, OnceLock,
        mpsc::{self, TryRecvError},
    },
    time::Instant,
};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
    backend::{Backend, ObjectId, WaylandError},
    delegate_noop,
    protocol::{
        wl_data_device, wl_data_device_manager, wl_data_offer, wl_data_source, wl_keyboard,
        wl_pointer, wl_registry, wl_seat, wl_touch,
    },
};

const TEXT_MIMES: &[&str] = &[
    "text/plain;charset=utf-8",
    "text/plain",
    "UTF8_STRING",
    "TEXT",
    "STRING",
];
const URI_LIST: &str = "text/uri-list";
const PNG_MIMES: &[&str] = &["image/png"];
const INLINE_SEND_LIMIT: usize = 4096;

static CLIENT: OnceLock<Option<Client>> = OnceLock::new();

struct Client {
    _display: Box<dyn HasDisplayHandle + Send + Sync>,
    tx: Mutex<mpsc::Sender<Request>>,
    wakeup: Arc<OwnedFd>,
}

impl Client {
    fn send(&self, request: Request) -> Result<(), String> {
        self.tx
            .lock()
            .map_err(|_| "Wayland clipboard lock poisoned".to_owned())?
            .send(request)
            .map_err(|_| "Wayland clipboard thread stopped".to_owned())?;
        self.wake();
        Ok(())
    }

    fn wake(&self) {
        let _ = rustix::io::write(&*self.wakeup, &1u64.to_ne_bytes());
    }
}

enum Request {
    Publish {
        mimes: &'static [&'static str],
        bytes: Vec<u8>,
        reply: mpsc::Sender<Result<(), String>>,
    },
    Receive {
        text_only: bool,
        reply: mpsc::Sender<Result<(String, OwnedFd), String>>,
    },
}

pub fn attach(
    display: impl HasDisplayHandle + Send + Sync + 'static,
    on_drag: impl Fn(FileDrag) + Send + 'static,
) {
    CLIENT.get_or_init(|| {
        let RawDisplayHandle::Wayland(handle) = display.display_handle().ok()?.as_raw() else {
            return None;
        };
        // SAFETY: the process-wide client retains the display for the worker
        // and any offers still being read after the worker exits.
        let backend = unsafe { Backend::from_foreign_display(handle.display.as_ptr().cast()) };
        let connection = Connection::from_backend(backend);
        let wakeup = Arc::new(eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK).ok()?);
        let (tx, rx) = mpsc::channel();
        let thread_wakeup = Arc::clone(&wakeup);
        std::thread::Builder::new()
            .name("nori-wayland-clipboard".into())
            .spawn(move || run(connection, rx, thread_wakeup, on_drag))
            .ok()?;
        Some(Client {
            _display: Box::new(display),
            tx: Mutex::new(tx),
            wakeup,
        })
    });
}

pub(super) fn is_attached() -> bool {
    CLIENT.get().is_some_and(Option::is_some)
}

fn client() -> Result<&'static Client, String> {
    CLIENT
        .get()
        .and_then(Option::as_ref)
        .ok_or_else(|| "Wayland clipboard is not attached".to_owned())
}

pub(super) fn copy_text(text: &str) -> Result<(), String> {
    publish(TEXT_MIMES, text.as_bytes().to_vec())
}

pub(super) fn copy_png(png: Vec<u8>) -> Result<(), String> {
    publish(PNG_MIMES, png)
}

fn publish(mimes: &'static [&'static str], bytes: Vec<u8>) -> Result<(), String> {
    let (reply, rx) = mpsc::channel();
    client()?.send(Request::Publish {
        mimes,
        bytes,
        reply,
    })?;
    rx.recv()
        .map_err(|_| "Wayland clipboard thread stopped".to_owned())?
}

pub(super) fn receive(limit: usize, text_only: bool) -> Result<(String, Vec<u8>), String> {
    let (reply, rx) = mpsc::channel();
    client()?.send(Request::Receive { text_only, reply })?;
    let (mime, read_fd) = rx
        .recv()
        .map_err(|_| "Wayland clipboard thread stopped".to_owned())??;
    let bytes = read_pipe(read_fd, limit, None)?;
    Ok((mime, bytes))
}

fn read_pipe(fd: OwnedFd, limit: usize, cancel: Option<OwnedFd>) -> Result<Vec<u8>, String> {
    let deadline = Instant::now() + super::READ_TIMEOUT;
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut fds = vec![PollFd::new(&fd, PollFlags::IN)];
    if let Some(cancel) = &cancel {
        fds.push(PollFd::new(cancel, PollFlags::IN));
    }
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(super::TIMED_OUT.into());
        }
        let timeout: Timespec = remaining.try_into().map_err(|_| "Invalid timeout")?;
        match poll(&mut fds, Some(&timeout)) {
            Ok(0) => return Err(super::TIMED_OUT.into()),
            Ok(_) => {}
            Err(Errno::INTR) => continue,
            Err(error) => return Err(error.to_string()),
        }
        if fds.get(1).is_some_and(|fd| !fd.revents().is_empty()) {
            return Err("Drag cancelled".into());
        }
        match rustix::io::read(&fd, &mut chunk) {
            Ok(0) => return Ok(bytes),
            Ok(n) => {
                if bytes.len().saturating_add(n) > limit {
                    return Err(super::TOO_LARGE.into());
                }
                bytes.extend_from_slice(&chunk[..n]);
            }
            Err(Errno::INTR) => continue,
            Err(error) => return Err(error.to_string()),
        }
    }
}

/// Returns `Ok(true)` when the socket send buffer is full and needs `PollFlags::OUT`.
fn flush(connection: &Connection) -> Result<bool, WaylandError> {
    match connection.flush() {
        Ok(()) => Ok(false),
        Err(WaylandError::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => Ok(true),
        Err(error) => Err(error),
    }
}

fn run(
    connection: Connection,
    rx: mpsc::Receiver<Request>,
    wakeup: Arc<OwnedFd>,
    on_drag: impl Fn(FileDrag) + 'static,
) {
    let mut queue = connection.new_event_queue::<State>();
    let qh = queue.handle();
    let _registry = connection.display().get_registry(&qh, ());
    let mut state = State {
        on_drag: Box::new(on_drag),
        data_device_manager: None,
        seats: HashMap::new(),
        pending_offers: HashMap::new(),
        last_input_seat: None,
        last_selection_seat: None,
    };
    // Roundtrip 1: bind wl_data_device_manager and wl_seat globals (and get_data_device).
    // Roundtrip 2: receive wl_seat capabilities (binding keyboard/pointer/touch) and initial selection.
    // Roundtrip 3: receive initial wl_keyboard/wl_pointer Enter serials if already focused.
    for _ in 0..3 {
        if queue.roundtrip(&mut state).is_err() {
            return;
        }
    }
    loop {
        if queue.dispatch_pending(&mut state).is_err() {
            break;
        }
        let mut buf = [0u8; 8];
        while rustix::io::read(&*wakeup, &mut buf).is_ok() {}
        let mut disconnected = false;
        loop {
            match rx.try_recv() {
                Ok(request) => {
                    // Dispatch any events winit read into our queue up through the triggering input.
                    if queue.dispatch_pending(&mut state).is_err() {
                        disconnected = true;
                        break;
                    }
                    state.handle_request(request, &qh, &connection);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if disconnected {
            break;
        }
        let Ok(pending_flush) = flush(&connection) else {
            break;
        };
        let Some(guard) = queue.prepare_read() else {
            continue;
        };
        let wl_flags = if pending_flush {
            PollFlags::IN | PollFlags::OUT
        } else {
            PollFlags::IN
        };
        let wl_revents = {
            let wl_fd = guard.connection_fd();
            let mut fds = [
                PollFd::new(&wl_fd, wl_flags),
                PollFd::new(&*wakeup, PollFlags::IN),
            ];
            match poll(&mut fds, None) {
                Ok(_) => fds[0].revents(),
                Err(Errno::INTR) => continue,
                Err(_) => break,
            }
        };
        if wl_revents.intersects(PollFlags::IN | PollFlags::ERR | PollFlags::HUP) {
            match guard.read() {
                Ok(_) => {}
                Err(WaylandError::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(_) => break,
            }
        } else {
            drop(guard);
        }
    }
}

struct OfferState {
    offer: wl_data_offer::WlDataOffer,
    mimes: Vec<String>,
    copy: bool,
}

impl OfferState {
    fn new(offer: wl_data_offer::WlDataOffer) -> Self {
        Self {
            copy: offer.version() < 3,
            offer,
            mimes: Vec::new(),
        }
    }
}

fn receive_pipe(offer: &wl_data_offer::WlDataOffer, mime: &str) -> Result<OwnedFd, String> {
    let (read_fd, write_fd) = pipe_with(PipeFlags::CLOEXEC).map_err(|e| e.to_string())?;
    offer.receive(mime.to_owned(), write_fd.as_fd());
    Ok(read_fd)
}

/// The seat owns the offer until release. A successful drop transfers ownership
/// to the reader, so a subsequent leave or new drag cannot cancel the transfer.
pub struct FileDrop {
    offer: wl_data_offer::WlDataOffer,
    surface: ObjectId,
    position: [f32; 2],
    copy: bool,
    // Closing the writer wakes a stalled URI read immediately on leave.
    cancel: Option<OwnedFd>,
}

pub struct FileDrag {
    surface: ObjectId,
    position: [f32; 2],
    pub seat: u32,
    pub phase: DragPhase,
}

pub enum DragPhase {
    Enter(FileReader),
    Motion,
    Leave,
    Drop(FileDrop),
}

pub struct FileReader(Result<(OwnedFd, OwnedFd), String>);

impl FileReader {
    pub fn read(self) -> Result<String, String> {
        let (fd, cancel) = self.0?;
        super::decode_text(
            URI_LIST,
            read_pipe(fd, super::MAX_TEXT_BYTES, Some(cancel))?,
        )
    }
}

impl FileDrag {
    pub fn position(&self, window: &impl HasWindowHandle) -> Option<[f32; 2]> {
        let RawWindowHandle::Wayland(handle) = window.window_handle().ok()?.as_raw() else {
            return None;
        };
        (handle.surface.as_ptr() == self.surface.as_ptr().cast()).then_some(self.position)
    }
}

impl FileDrop {
    fn event(&self, seat: u32, phase: DragPhase) -> FileDrag {
        FileDrag {
            surface: self.surface.clone(),
            position: self.position,
            seat,
            phase,
        }
    }

    pub fn reader(&mut self) -> FileReader {
        FileReader(self.open_reader())
    }

    fn open_reader(&mut self) -> Result<(OwnedFd, OwnedFd), String> {
        let (cancel, writer) = pipe_with(PipeFlags::CLOEXEC).map_err(|e| e.to_string())?;
        self.cancel = Some(writer);
        let fd = receive_pipe(&self.offer, URI_LIST)?;
        client()?.wake();
        Ok((fd, cancel))
    }

    pub fn finish(self) {
        if self.offer.version() >= 3 {
            self.offer.finish();
        }
    }
}

impl Drop for FileDrop {
    fn drop(&mut self) {
        self.offer.destroy();
        if let Ok(client) = client() {
            client.wake();
        }
    }
}

struct SeatState {
    seat: wl_seat::WlSeat,
    data_device: Option<wl_data_device::WlDataDevice>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    touch: Option<wl_touch::WlTouch>,
    serial: Option<u32>,
    selection: Option<OfferState>,
    dnd_offer: Option<FileDrop>,
}

impl SeatState {
    fn new(seat: wl_seat::WlSeat) -> Self {
        Self {
            seat,
            data_device: None,
            keyboard: None,
            pointer: None,
            touch: None,
            serial: None,
            selection: None,
            dnd_offer: None,
        }
    }

    fn release(mut self) {
        if let Some(offer) = self.selection.take() {
            offer.offer.destroy();
        }
        if let Some(kb) = self.keyboard.take()
            && kb.version() >= 3
        {
            kb.release();
        }
        if let Some(ptr) = self.pointer.take()
            && ptr.version() >= 3
        {
            ptr.release();
        }
        if let Some(touch) = self.touch.take()
            && touch.version() >= 3
        {
            touch.release();
        }
        if let Some(dev) = self.data_device.take()
            && dev.version() >= 2
        {
            dev.release();
        }
        if self.seat.version() >= 5 {
            self.seat.release();
        }
    }
}

struct SourceData {
    mimes: &'static [&'static str],
    bytes: Arc<Vec<u8>>,
}

struct State {
    on_drag: Box<dyn Fn(FileDrag)>,
    data_device_manager: Option<wl_data_device_manager::WlDataDeviceManager>,
    seats: HashMap<u32, SeatState>,
    pending_offers: HashMap<ObjectId, OfferState>,
    last_input_seat: Option<u32>,
    last_selection_seat: Option<u32>,
}

impl State {
    fn record_serial(&mut self, seat_name: u32, serial: u32, overwrite: bool) {
        if let Some(seat) = self.seats.get_mut(&seat_name)
            && (overwrite || seat.serial.is_none())
        {
            seat.serial = Some(serial);
            self.last_input_seat = Some(seat_name);
        }
    }

    fn active_selection(&self) -> Option<&OfferState> {
        let preferred = [self.last_selection_seat, self.last_input_seat];
        for seat_name in preferred.into_iter().flatten() {
            if let Some(offer) = self
                .seats
                .get(&seat_name)
                .and_then(|seat| seat.selection.as_ref())
            {
                return Some(offer);
            }
        }
        self.seats.values().find_map(|seat| seat.selection.as_ref())
    }

    fn publish_seat(&self) -> Result<(&wl_data_device::WlDataDevice, u32), String> {
        if let Some(seat_name) = self.last_input_seat
            && let Some(seat) = self.seats.get(&seat_name)
            && let (Some(device), Some(serial)) = (seat.data_device.as_ref(), seat.serial)
        {
            return Ok((device, serial));
        }
        if let Some((device, serial)) = self
            .seats
            .values()
            .find_map(|seat| Some((seat.data_device.as_ref()?, seat.serial?)))
        {
            return Ok((device, serial));
        }
        if self.seats.values().any(|seat| seat.data_device.is_some()) {
            Err("Wayland clipboard requires window focus or input".into())
        } else {
            Err("Wayland clipboard seat unavailable".into())
        }
    }

    fn handle_request(
        &mut self,
        request: Request,
        qh: &QueueHandle<Self>,
        connection: &Connection,
    ) {
        match request {
            Request::Publish {
                mimes,
                bytes,
                reply,
            } => {
                let result = (|| -> Result<(), String> {
                    let manager = self
                        .data_device_manager
                        .as_ref()
                        .ok_or("Wayland data device manager unavailable")?;
                    let (device, serial) = self.publish_seat()?;
                    let source = manager.create_data_source(
                        qh,
                        SourceData {
                            mimes,
                            bytes: Arc::new(bytes),
                        },
                    );
                    for &mime in mimes {
                        source.offer(mime.to_owned());
                    }
                    device.set_selection(Some(&source), serial);
                    flush(connection).map_err(|e| e.to_string())?;
                    Ok(())
                })();
                let _ = reply.send(result);
            }
            Request::Receive { text_only, reply } => {
                let result = (|| -> Result<(String, OwnedFd), String> {
                    let offer = self.active_selection().ok_or(super::EMPTY)?;
                    let mime = super::preferred(offer.mimes.iter().map(String::as_str), text_only)?
                        .to_owned();
                    let read_fd = receive_pipe(&offer.offer, &mime)?;
                    flush(connection).map_err(|e| e.to_string())?;
                    Ok((mime, read_fd))
                })();
                let _ = reply.send(result);
            }
        }
    }
}

delegate_noop!(State: wl_data_device_manager::WlDataDeviceManager);

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => match interface.as_str() {
                "wl_data_device_manager" if state.data_device_manager.is_none() => {
                    let manager: wl_data_device_manager::WlDataDeviceManager =
                        registry.bind(name, version.min(3), qh, ());
                    for (&seat_name, seat) in &mut state.seats {
                        if seat.data_device.is_none() {
                            seat.data_device =
                                Some(manager.get_data_device(&seat.seat, qh, seat_name));
                        }
                    }
                    state.data_device_manager = Some(manager);
                }
                "wl_seat" => {
                    let seat: wl_seat::WlSeat = registry.bind(name, version.min(7), qh, name);
                    let mut seat_state = SeatState::new(seat);
                    if let Some(manager) = &state.data_device_manager {
                        seat_state.data_device =
                            Some(manager.get_data_device(&seat_state.seat, qh, name));
                    }
                    state.seats.insert(name, seat_state);
                }
                _ => {}
            },
            wl_registry::Event::GlobalRemove { name } => {
                if let Some(mut seat) = state.seats.remove(&name) {
                    if let Some(drag) = seat.dnd_offer.take() {
                        (state.on_drag)(drag.event(name, DragPhase::Leave));
                    }
                    seat.release();
                }
                if state.last_input_seat == Some(name) {
                    state.last_input_seat = None;
                }
                if state.last_selection_seat == Some(name) {
                    state.last_selection_seat = None;
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_seat::WlSeat, u32> for State {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        &seat_name: &u32,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(caps),
        } = event
        else {
            return;
        };
        let Some(seat_state) = state.seats.get_mut(&seat_name) else {
            return;
        };
        if caps.contains(wl_seat::Capability::Keyboard) {
            if seat_state.keyboard.is_none() {
                seat_state.keyboard = Some(seat.get_keyboard(qh, seat_name));
            }
        } else if let Some(kb) = seat_state.keyboard.take()
            && kb.version() >= 3
        {
            kb.release();
        }
        if caps.contains(wl_seat::Capability::Pointer) {
            if seat_state.pointer.is_none() {
                seat_state.pointer = Some(seat.get_pointer(qh, seat_name));
            }
        } else if let Some(ptr) = seat_state.pointer.take()
            && ptr.version() >= 3
        {
            ptr.release();
        }
        if caps.contains(wl_seat::Capability::Touch) {
            if seat_state.touch.is_none() {
                seat_state.touch = Some(seat.get_touch(qh, seat_name));
            }
        } else if let Some(touch) = seat_state.touch.take()
            && touch.version() >= 3
        {
            touch.release();
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, u32> for State {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        &seat_name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Enter { serial, .. } | wl_keyboard::Event::Key { serial, .. } =
            event
        {
            state.record_serial(seat_name, serial, true);
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, u32> for State {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        &seat_name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Button { serial, .. } => {
                state.record_serial(seat_name, serial, true);
            }
            wl_pointer::Event::Enter { serial, .. } => {
                state.record_serial(seat_name, serial, false);
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_touch::WlTouch, u32> for State {
    fn event(
        state: &mut Self,
        _: &wl_touch::WlTouch,
        event: wl_touch::Event,
        &seat_name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_touch::Event::Down { serial, .. } = event {
            state.record_serial(seat_name, serial, true);
        }
    }
}

impl Dispatch<wl_data_device::WlDataDevice, u32> for State {
    fn event(
        state: &mut Self,
        _: &wl_data_device::WlDataDevice,
        event: wl_data_device::Event,
        &seat_name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::DataOffer { id } => {
                state.pending_offers.insert(id.id(), OfferState::new(id));
            }
            wl_data_device::Event::Selection { id } => {
                let pending = id.map(|offer| {
                    state
                        .pending_offers
                        .remove(&offer.id())
                        .unwrap_or_else(|| OfferState::new(offer))
                });
                if let Some(seat) = state.seats.get_mut(&seat_name) {
                    if let Some(old) = seat.selection.take() {
                        old.offer.destroy();
                    }
                    seat.selection = pending;
                    if seat.selection.is_some() {
                        state.last_selection_seat = Some(seat_name);
                    } else if state.last_selection_seat == Some(seat_name) {
                        state.last_selection_seat = None;
                    }
                } else if let Some(offer) = pending {
                    offer.offer.destroy();
                }
            }
            wl_data_device::Event::Enter {
                id,
                serial,
                surface,
                x,
                y,
            } => {
                let Some(offer) = id else { return };
                let pending = state
                    .pending_offers
                    .remove(&offer.id())
                    .filter(|pending| pending.mimes.iter().any(|mime| mime == URI_LIST));
                let Some((seat, pending)) = state.seats.get_mut(&seat_name).zip(pending) else {
                    offer.accept(serial, None);
                    offer.destroy();
                    return;
                };
                offer.accept(serial, Some(URI_LIST.to_owned()));
                // Import references the original path. Never let the source delete it.
                if offer.version() >= 3 {
                    use wl_data_device_manager::DndAction;
                    offer.set_actions(DndAction::Copy, DndAction::Copy);
                }
                let mut drag = FileDrop {
                    offer,
                    surface: surface.id(),
                    position: [x as f32, y as f32],
                    copy: pending.copy,
                    cancel: None,
                };
                let reader = drag.reader();
                (state.on_drag)(drag.event(seat_name, DragPhase::Enter(reader)));
                seat.dnd_offer = Some(drag);
            }
            wl_data_device::Event::Motion { x, y, .. } => {
                if let Some(drag) = state
                    .seats
                    .get_mut(&seat_name)
                    .and_then(|s| s.dnd_offer.as_mut())
                {
                    drag.position = [x as f32, y as f32];
                    (state.on_drag)(drag.event(seat_name, DragPhase::Motion));
                }
            }
            wl_data_device::Event::Leave | wl_data_device::Event::Drop => {
                if let Some(drag) = state
                    .seats
                    .get_mut(&seat_name)
                    .and_then(|s| s.dnd_offer.take())
                {
                    let mut update = drag.event(seat_name, DragPhase::Leave);
                    if matches!(event, wl_data_device::Event::Drop) && drag.copy {
                        update.phase = DragPhase::Drop(drag);
                    }
                    (state.on_drag)(update);
                }
            }
            _ => {}
        }
    }

    wayland_client::event_created_child!(State, wl_data_device::WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ()),
    ]);
}

impl Dispatch<wl_data_offer::WlDataOffer, ()> for State {
    fn event(
        state: &mut Self,
        offer: &wl_data_offer::WlDataOffer,
        event: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Action { dnd_action } = event {
            // A compositor can announce the selected action before data_device.enter.
            let copy = dnd_action == WEnum::Value(wl_data_device_manager::DndAction::Copy);
            if let Some(pending) = state.pending_offers.get_mut(&offer.id()) {
                pending.copy = copy;
            } else if let Some(drag) = state
                .seats
                .values_mut()
                .filter_map(|s| s.dnd_offer.as_mut())
                .find(|drag| drag.offer == *offer)
            {
                drag.copy = copy;
            }
        }
        if let wl_data_offer::Event::Offer { mime_type } = event {
            if let Some(pending) = state.pending_offers.get_mut(&offer.id()) {
                pending.mimes.push(mime_type);
            } else if let Some(active) = state
                .seats
                .values_mut()
                .filter_map(|seat| seat.selection.as_mut())
                .find(|active| active.offer == *offer)
            {
                active.mimes.push(mime_type);
            }
        }
    }
}

impl Dispatch<wl_data_source::WlDataSource, SourceData> for State {
    fn event(
        _: &mut Self,
        source: &wl_data_source::WlDataSource,
        event: wl_data_source::Event,
        data: &SourceData,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_source::Event::Send { mime_type, fd } => {
                if !data.mimes.iter().any(|&m| m == mime_type) {
                    return;
                }
                if data.bytes.len() <= INLINE_SEND_LIMIT {
                    let _ = File::from(fd).write_all(&data.bytes);
                } else {
                    let bytes = Arc::clone(&data.bytes);
                    let _ = std::thread::Builder::new()
                        .name("nori-wl-send".into())
                        .spawn(move || {
                            let _ = File::from(fd).write_all(&bytes);
                        });
                }
            }
            wl_data_source::Event::Cancelled => source.destroy(),
            _ => {}
        }
    }
}
