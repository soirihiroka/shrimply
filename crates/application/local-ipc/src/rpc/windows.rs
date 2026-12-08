use std::{
    ffi::OsString,
    fs,
    mem::{size_of, size_of_val},
    os::windows::io::AsRawHandle,
    path::PathBuf,
    pin::Pin,
    task::{Context, Poll},
};

use futures_util::{Stream, stream};
use hyper_util::rt::TokioIo;
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions},
};
use tonic::transport::server::Connected;
use tower::service_fn;
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_PIPE_BUSY, HANDLE, HLOCAL, LocalFree},
        Security::{
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                SDDL_REVISION_1,
            },
            GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
            TOKEN_USER, TokenUser,
        },
        System::{
            Pipes::GetNamedPipeServerProcessId,
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    },
    core::{PCWSTR, PWSTR},
};

use super::{CONNECT_TIMEOUT, Channel, Duration, Endpoint, Path, io};

fn pipe_name(path: &Path) -> OsString {
    let mut name = OsString::from(r"\\.\pipe\shrimply-");
    name.push(path.file_name().expect("editing socket filename"));
    name
}

pub async fn connect(path: &Path, owner_pid: u32) -> Result<Channel, tonic::transport::Error> {
    let name = pipe_name(path);
    Endpoint::from_static("http://localhost")
        .connect_timeout(CONNECT_TIMEOUT)
        .connect_with_connector(service_fn(move |_: http::Uri| {
            let name = name.clone();
            async move {
                loop {
                    match ClientOptions::new().open(&name) {
                        Ok(client) => {
                            let mut actual = 0;
                            // SAFETY: the client owns a live pipe handle for this call.
                            unsafe {
                                GetNamedPipeServerProcessId(
                                    HANDLE(client.as_raw_handle()),
                                    &mut actual,
                                )
                            }
                            .map_err(io::Error::other)?;
                            if actual != owner_pid {
                                return Err(io::Error::new(
                                    io::ErrorKind::PermissionDenied,
                                    "editing pipe belongs to a different process",
                                ));
                            }
                            return Ok(TokioIo::new(client));
                        }
                        Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => {
                            tokio::time::sleep(Duration::from_millis(25)).await
                        }
                        Err(error) => return Err(error),
                    }
                }
            }
        }))
        .await
}

pub struct Listener {
    name: OsString,
    path: PathBuf,
    security: Vec<u16>,
    next: NamedPipeServer,
}

impl Listener {
    pub fn bind(path: &Path) -> io::Result<Self> {
        let name = pipe_name(path);
        let sid = current_user_sid()?;
        let security: Vec<_> = format!("D:P(A;;GA;;;{sid})")
            .encode_utf16()
            .chain([0])
            .collect();
        let next = create_pipe(&name, &security, true)?;
        // Publish the endpoint in the runtime directory used for session discovery.
        fs::create_dir_all(path.parent().expect("editing runtime directory"))?;
        fs::File::create(path)?;
        Ok(Self {
            name,
            path: path.to_owned(),
            security,
            next,
        })
    }

    pub fn incoming(self) -> impl Stream<Item = io::Result<Pipe>> {
        stream::try_unfold(self, |mut listener| async move {
            listener.next.connect().await?;
            let next = create_pipe(&listener.name, &listener.security, false)?;
            let connected = std::mem::replace(&mut listener.next, next);
            Ok(Some((Pipe(connected), listener)))
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

struct LocalAllocation(HLOCAL);

impl Drop for LocalAllocation {
    fn drop(&mut self) {
        // SAFETY: this guard only owns buffers allocated by the Windows local heap.
        unsafe { LocalFree(Some(self.0)) };
    }
}

struct Token(HANDLE);

impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: the guard owns the token opened by OpenProcessToken.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn current_user_sid() -> io::Result<String> {
    let mut token = HANDLE::default();
    // SAFETY: the current process pseudo handle is valid, and token points to writable memory.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
        .map_err(io::Error::other)?;
    let token = Token(token);
    let mut length = 0;
    // SAFETY: an empty buffer requests the required number of bytes.
    let _ = unsafe { GetTokenInformation(token.0, TokenUser, None, 0, &mut length) };
    if length == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut data = vec![0_usize; (length as usize).div_ceil(size_of::<usize>())];
    // SAFETY: the buffer is aligned for TOKEN_USER and is at least the requested size.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(data.as_mut_ptr().cast()),
            size_of_val(data.as_slice()) as u32,
            &mut length,
        )
        .map_err(io::Error::other)?;
        let user = &*data.as_ptr().cast::<TOKEN_USER>();
        let mut sid = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut sid).map_err(io::Error::other)?;
        let _sid = LocalAllocation(HLOCAL(sid.0.cast()));
        sid.to_string().map_err(io::Error::other)
    }
}

fn create_pipe(name: &OsString, security: &[u16], first: bool) -> io::Result<NamedPipeServer> {
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: security is a terminated SDDL string and descriptor is initialized by this call.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(security.as_ptr()),
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )
        .map_err(io::Error::other)?;
    }
    let _descriptor = LocalAllocation(HLOCAL(descriptor.0));
    let mut attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: false.into(),
    };
    // SAFETY: attributes and the descriptor outlive the synchronous CreateNamedPipe call.
    unsafe {
        ServerOptions::new()
            .reject_remote_clients(true)
            .first_pipe_instance(first)
            .create_with_security_attributes_raw(
                name,
                (&mut attributes as *mut SECURITY_ATTRIBUTES).cast(),
            )
    }
}

pub struct Pipe(NamedPipeServer);

impl Connected for Pipe {
    type ConnectInfo = ();

    fn connect_info(&self) {}
}

impl AsyncRead for Pipe {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_read(context, buffer)
    }
}

impl AsyncWrite for Pipe {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(context, buffer)
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(context)
    }
}
