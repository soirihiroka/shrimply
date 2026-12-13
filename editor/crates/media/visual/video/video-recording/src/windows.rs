use crate::{
    LiveSessionEvent, LiveVideoConfig, live_preview,
    screen::CaptureRecorder,
    writer::{BYTES_PER_PIXEL, CaptureFormat},
};

use ffmpeg::format::Pixel;
use ffmpeg_next as ffmpeg;
use panko_core::Fraction;

use std::borrow::Cow;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread;

use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCapturePicker,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{E_ABORT, ERROR_CANCELLED, HMODULE};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize, RoUninitialize};
use windows::Win32::UI::Shell::IInitializeWithWindow;
use windows::core::{IInspectable, Interface, Result as WindowsResult};
use windows_future::{AsyncStatus, IAsyncOperation};

const WGC_FRAME_POOL_SIZE: i32 = 2;
const HUNDRED_NANOSECONDS_TO_NANOSECONDS: i64 = 100;

struct CapturedFrame {
    bytes: Vec<u8>,
    width: u32,
    height: u32,
    stride: i32,
    timestamp: Option<i64>,
}

struct Readback {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    capture_device: IDirect3DDevice,
    pool_size: SizeInt32,
    staging: Option<(D3D11_TEXTURE2D_DESC, ID3D11Texture2D)>,
}

impl Readback {
    fn new(pool_size: SizeInt32) -> Result<Self, String> {
        let mut device = None;
        let mut context = None;
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .map_err(|e| e.to_string())?;
        let device = device.ok_or("D3D11 did not return a device")?;
        let context = context.ok_or("D3D11 did not return an immediate context")?;
        let dxgi: IDXGIDevice = device.cast().map_err(|e| e.to_string())?;
        let capture_device: IDirect3DDevice =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }
                .and_then(|value| value.cast())
                .map_err(|e| e.to_string())?;
        Ok(Self {
            device,
            context,
            capture_device,
            pool_size,
            staging: None,
        })
    }
}

fn next_capture_frame(
    pool: &Direct3D11CaptureFramePool,
    readback: &Mutex<Readback>,
    buf: &mut Vec<u8>,
) -> WindowsResult<Option<CapturedFrame>> {
    match pool.TryGetNextFrame() {
        Ok(frame) => read_frame_and_resize(pool, readback, &frame, buf),
        Err(error) if error.code().is_ok() => Ok(None),
        Err(error) => Err(error),
    }
}

fn read_frame_and_resize(
    pool: &Direct3D11CaptureFramePool,
    readback: &Mutex<Readback>,
    frame: &Direct3D11CaptureFrame,
    buf: &mut Vec<u8>,
) -> WindowsResult<Option<CapturedFrame>> {
    let content = frame.ContentSize()?;
    let (current, capture_device) = {
        let guard = readback.lock().map_err(|_| E_ABORT)?;
        (guard.pool_size, guard.capture_device.clone())
    };
    let same_size = content.Width == current.Width && content.Height == current.Height;
    let captured = if same_size
        || (content.Width > 0
            && content.Height > 0
            && content.Width <= current.Width
            && content.Height <= current.Height)
    {
        let result = read_frame_inner(readback, frame, buf).map(Some);
        let _ = frame.Close();
        result
    } else {
        let _ = frame.Close();
        Ok(None)
    };
    if !same_size && content.Width > 0 && content.Height > 0 {
        pool.Recreate(
            &capture_device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            WGC_FRAME_POOL_SIZE,
            content,
        )?;
        readback.lock().map_err(|_| E_ABORT)?.pool_size = content;
    }
    captured
}

fn read_frame_inner(
    readback: &Mutex<Readback>,
    frame: &Direct3D11CaptureFrame,
    buf: &mut Vec<u8>,
) -> WindowsResult<CapturedFrame> {
    let content = frame.ContentSize()?;
    let width = u32::try_from(content.Width).map_err(|_| E_ABORT)?;
    let height = u32::try_from(content.Height).map_err(|_| E_ABORT)?;
    let row_bytes = (width as usize)
        .checked_mul(BYTES_PER_PIXEL)
        .ok_or(E_ABORT)?;
    let stride = i32::try_from(row_bytes).map_err(|_| E_ABORT)?;
    if width == 0 || height == 0 {
        return Err(E_ABORT.into());
    }
    let surface = frame.Surface()?;
    let access: IDirect3DDxgiInterfaceAccess = surface.cast()?;
    let source: ID3D11Texture2D = unsafe { access.GetInterface()? };
    let mut source_desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { source.GetDesc(&mut source_desc) };
    if width > source_desc.Width || height > source_desc.Height {
        return Err(E_ABORT.into());
    }
    let mut readback = readback.lock().map_err(|_| E_ABORT)?;
    let needs_staging = readback.staging.as_ref().is_none_or(|(desc, _)| {
        desc.Width != source_desc.Width || desc.Height != source_desc.Height
    });
    if needs_staging {
        let mut desc = source_desc;
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        desc.MiscFlags = 0;
        let mut staging = None;
        unsafe {
            readback
                .device
                .CreateTexture2D(&desc, None, Some(&mut staging))?
        };
        readback.staging = Some((
            desc,
            staging.ok_or_else(|| windows::core::Error::from(E_ABORT))?,
        ));
    }
    let staging = readback
        .staging
        .as_ref()
        .expect("staging texture exists")
        .1
        .clone();
    unsafe { readback.context.CopyResource(&staging, &source) };
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    unsafe {
        readback
            .context
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?
    };
    let row_pitch = mapped.RowPitch as usize;
    let total = row_bytes * height as usize;
    buf.clear();
    buf.reserve(total);
    let source = unsafe {
        std::slice::from_raw_parts(mapped.pData.cast::<u8>(), row_pitch * height as usize)
    };
    if row_pitch == row_bytes {
        buf.extend_from_slice(&source[..total]);
    } else {
        for row in 0..height as usize {
            buf.extend_from_slice(&source[row * row_pitch..row * row_pitch + row_bytes]);
        }
    }
    unsafe { readback.context.Unmap(&staging, 0) };
    let timestamp = frame.SystemRelativeTime().ok().map(|time| {
        time.duration
            .saturating_mul(HUNDRED_NANOSECONDS_TO_NANOSECONDS)
    });
    Ok(CapturedFrame {
        bytes: std::mem::take(buf),
        width,
        height,
        stride,
        timestamp,
    })
}

fn picker_cancelled(error: &windows::core::Error) -> bool {
    let code = error.code();
    code.is_ok() || code == E_ABORT || code == ERROR_CANCELLED.to_hresult()
}

struct WinrtApartment(std::marker::PhantomData<Rc<()>>);

impl WinrtApartment {
    fn new() -> Result<Self, String> {
        unsafe { RoInitialize(RO_INIT_SINGLETHREADED) }
            .map(|()| Self(std::marker::PhantomData))
            .map_err(|e| e.to_string())
    }
}

impl Drop for WinrtApartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

enum LiveWindowsCommand {
    StartRecording(Fraction),
    StopRecording,
    Stop,
    Failed(String),
}

#[derive(Default)]
struct CaptureInbox {
    latest: Option<CapturedFrame>,
    spare_buf: Vec<u8>,
    commands: VecDeque<LiveWindowsCommand>,
}

type SharedInbox = Arc<(Mutex<CaptureInbox>, Condvar)>;

fn push_command(inbox: &SharedInbox, command: LiveWindowsCommand) {
    if let Ok(mut guard) = inbox.0.lock() {
        guard.commands.push_back(command);
        inbox.1.notify_one();
    }
}

struct LiveSelection {
    operation: IAsyncOperation<GraphicsCaptureItem>,
    config: LiveVideoConfig,
    preview: live_preview::ItemCapture,
    inbox: SharedInbox,
    events: mpsc::Sender<LiveSessionEvent>,
}

pub struct LiveScreenSession {
    preview: live_preview::ItemCapture,
    inbox: SharedInbox,
    events: mpsc::Receiver<LiveSessionEvent>,
    stopped: AtomicBool,
    selection: Mutex<Option<LiveSelection>>,
    _winrt: WinrtApartment,
}

impl LiveScreenSession {
    pub fn start(config: LiveVideoConfig) -> Result<Self, String> {
        // The shared coordinator runs on the editor's UI thread.
        let owner = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow() };
        if owner.0.is_null() {
            return Err("The Windows capture picker has no owner window".into());
        }
        let inbox = Arc::new((Mutex::new(CaptureInbox::default()), Condvar::new()));
        let (event_tx, events) = mpsc::channel();
        let winrt = WinrtApartment::new()?;
        let picker = GraphicsCapturePicker::new().map_err(|e| e.to_string())?;
        let initialize: IInitializeWithWindow = picker.cast().map_err(|e| e.to_string())?;
        unsafe { initialize.Initialize(owner) }.map_err(|e| e.to_string())?;
        let operation = picker.PickSingleItemAsync().map_err(|e| e.to_string())?;
        let preview = live_preview::ItemCapture::start(config.item_id);
        Ok(Self {
            preview,
            inbox: inbox.clone(),
            events,
            stopped: AtomicBool::new(false),
            selection: Mutex::new(Some(LiveSelection {
                operation,
                config,
                preview,
                inbox,
                events: event_tx,
            })),
            _winrt: winrt,
        })
    }

    pub fn begin_recording(&self, fps: Fraction) {
        push_command(&self.inbox, LiveWindowsCommand::StartRecording(fps));
    }

    pub fn stop_recording(&self) {
        push_command(&self.inbox, LiveWindowsCommand::StopRecording);
    }

    pub fn stop(&self) {
        if !self.stopped.swap(true, Ordering::Relaxed) {
            if let Ok(selection) = self.selection.lock()
                && let Some(selection) = selection.as_ref()
            {
                let _ = selection.operation.Cancel();
            }
            push_command(&self.inbox, LiveWindowsCommand::Stop);
            self.preview.finish();
        }
    }

    pub fn try_event(&self) -> Result<LiveSessionEvent, mpsc::TryRecvError> {
        match self.events.try_recv() {
            Err(mpsc::TryRecvError::Empty) => {}
            other => return other,
        }
        let mut slot = self
            .selection
            .lock()
            .map_err(|_| mpsc::TryRecvError::Disconnected)?;
        let Some(status) = slot.as_ref().map(|pending| pending.operation.Status()) else {
            return Err(mpsc::TryRecvError::Empty);
        };
        match status {
            Ok(AsyncStatus::Started) => Err(mpsc::TryRecvError::Empty),
            Ok(AsyncStatus::Canceled) => {
                slot.take();
                Ok(LiveSessionEvent::Cancelled)
            }
            Ok(AsyncStatus::Completed | AsyncStatus::Error) => {
                let selection = slot.take().expect("capture selection exists");
                match selection.operation.GetResults() {
                    Ok(item) if status == Ok(AsyncStatus::Completed) => {
                        thread::spawn(move || run_live_windows_capture(item, selection));
                        Err(mpsc::TryRecvError::Empty)
                    }
                    Ok(_) => Ok(LiveSessionEvent::Error(
                        "Windows capture picker reported an error".into(),
                    )),
                    Err(error) if picker_cancelled(&error) => Ok(LiveSessionEvent::Cancelled),
                    Err(error) => Ok(LiveSessionEvent::Error(error.to_string())),
                }
            }
            Err(error) => {
                slot.take();
                Ok(LiveSessionEvent::Error(error.to_string()))
            }
            Ok(status) => {
                slot.take();
                Ok(LiveSessionEvent::Error(format!(
                    "Windows capture picker returned unknown status {}",
                    status.0
                )))
            }
        }
    }
}

impl Drop for LiveScreenSession {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_live_windows_capture(item: GraphicsCaptureItem, selection: LiveSelection) {
    let LiveSelection {
        operation,
        config,
        preview,
        inbox,
        events,
    } = selection;
    let _winrt = match WinrtApartment::new() {
        Ok(apartment) => apartment,
        Err(error) => {
            let _ = events.send(LiveSessionEvent::Error(error));
            preview.finish();
            return;
        }
    };
    drop(operation);
    if let Err(error) = run_live_windows_inner(item, config, preview, inbox, events.clone()) {
        let _ = events.send(LiveSessionEvent::Error(error));
    }
    preview.finish();
}

fn run_live_windows_inner(
    item: GraphicsCaptureItem,
    config: LiveVideoConfig,
    preview: live_preview::ItemCapture,
    inbox: SharedInbox,
    events: mpsc::Sender<LiveSessionEvent>,
) -> Result<(), String> {
    ffmpeg::init().map_err(|error| error.to_string())?;
    let size = item.Size().map_err(|e| e.to_string())?;
    if size.Width <= 0 || size.Height <= 0 {
        return Err("Windows Graphics Capture selected an empty source".into());
    }
    let readback = Readback::new(size)?;
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &readback.capture_device,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        WGC_FRAME_POOL_SIZE,
        size,
    )
    .map_err(|e| e.to_string())?;
    let session = pool
        .CreateCaptureSession(&item)
        .map_err(|e| e.to_string())?;
    let _ = session.SetIsCursorCaptureEnabled(config.show_cursor);
    let readback = Arc::new(Mutex::new(readback));
    let frame_inbox = inbox.clone();
    let frame_readback = readback.clone();
    let frame_token = pool
        .FrameArrived(
            &TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(
                move |sender, _| {
                    let mut buf = frame_inbox
                        .0
                        .lock()
                        .map(|mut guard| std::mem::take(&mut guard.spare_buf))
                        .unwrap_or_default();
                    let next = sender
                        .ok()
                        .and_then(|pool| next_capture_frame(pool, &frame_readback, &mut buf));
                    if let Ok(mut guard) = frame_inbox.0.lock() {
                        match next {
                            Ok(Some(frame)) => {
                                if let Some(old) = guard.latest.replace(frame)
                                    && guard.spare_buf.capacity() < old.bytes.capacity()
                                {
                                    guard.spare_buf = old.bytes;
                                }
                                frame_inbox.1.notify_one();
                            }
                            Ok(None) => {
                                if guard.spare_buf.capacity() < buf.capacity() {
                                    guard.spare_buf = buf;
                                }
                            }
                            Err(error) => {
                                guard
                                    .commands
                                    .push_back(LiveWindowsCommand::Failed(error.to_string()));
                                frame_inbox.1.notify_one();
                            }
                        }
                    }
                    Ok(())
                },
            ),
        )
        .map_err(|e| e.to_string())?;
    let closed_inbox = inbox.clone();
    let closed_token = item
        .Closed(
            &TypedEventHandler::<GraphicsCaptureItem, IInspectable>::new(move |_, _| {
                push_command(&closed_inbox, LiveWindowsCommand::Stop);
                Ok(())
            }),
        )
        .map_err(|e| e.to_string())?;
    session.StartCapture().map_err(|e| e.to_string())?;

    let mut recorder = CaptureRecorder::new(preview, events);
    let mut result = Ok(());

    'capture: loop {
        let (commands, frame) = {
            let mut guard = inbox.0.lock().expect("capture inbox");
            while guard.commands.is_empty() && guard.latest.is_none() {
                guard = inbox.1.wait(guard).expect("capture inbox");
            }
            (std::mem::take(&mut guard.commands), guard.latest.take())
        };
        for command in commands {
            match command {
                LiveWindowsCommand::StartRecording(fps) => {
                    recorder.begin(fps);
                }
                LiveWindowsCommand::StopRecording => recorder.finish(),
                LiveWindowsCommand::Stop => break 'capture,
                LiveWindowsCommand::Failed(error) => {
                    result = Err(error);
                    break 'capture;
                }
            }
        }
        if let Some(captured) = frame {
            let input = CaptureFormat {
                pixel: Pixel::BGRA,
                width: captured.width,
                height: captured.height,
                alpha: config.capture_alpha.then_some(true),
            };
            recorder.push_frame(
                input,
                captured.stride,
                Cow::Borrowed(&captured.bytes),
                captured.timestamp,
            );
            if let Ok(mut guard) = inbox.0.lock()
                && guard.spare_buf.capacity() < captured.bytes.capacity()
            {
                guard.spare_buf = captured.bytes;
            }
        }
    }

    let _ = pool.RemoveFrameArrived(frame_token);
    let _ = item.RemoveClosed(closed_token);
    let _ = session.Close();
    let _ = pool.Close();
    recorder.finish();
    result
}
