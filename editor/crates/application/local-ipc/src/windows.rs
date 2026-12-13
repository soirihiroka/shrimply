use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;
use windows::Win32::Networking::WinSock::{
    ADDRESS_FAMILY, AF_UNIX, FIONBIO, SEND_RECV_FLAGS, SO_RCVTIMEO, SO_SNDTIMEO, SOCK_STREAM,
    SOCKADDR, SOCKADDR_UN, SOCKET, SOCKET_ERROR, SOL_SOCKET, SOMAXCONN, WSADATA, WSAGetLastError,
    WSAStartup, accept, bind, closesocket, connect, ioctlsocket, listen, recv, send, setsockopt,
    socket,
};

static WINSOCK: OnceLock<Result<(), i32>> = OnceLock::new();

struct RawSocket(SOCKET);

impl RawSocket {
    fn open(path: &Path, op: impl FnOnce(SOCKET, *const SOCKADDR, i32) -> i32) -> io::Result<Self> {
        WINSOCK
            .get_or_init(|| {
                let mut data = WSADATA::default();
                match unsafe { WSAStartup(0x0202, &mut data) } {
                    0 => Ok(()),
                    err => Err(err),
                }
            })
            .map_err(io::Error::from_raw_os_error)?;
        let bytes = path
            .to_str()
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "socket path is not Unicode")
            })?
            .as_bytes();
        let mut addr = SOCKADDR_UN {
            sun_family: ADDRESS_FAMILY(AF_UNIX),
            ..Default::default()
        };
        if bytes.len() >= addr.sun_path.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "socket path exceeds the WinSock AF_UNIX limit",
            ));
        }
        for (dst, src) in addr.sun_path.iter_mut().zip(bytes) {
            *dst = *src as i8;
        }
        let sock =
            Self(unsafe { socket(i32::from(AF_UNIX), SOCK_STREAM, 0) }.map_err(|_| last_error())?);
        let len = i32::try_from(std::mem::size_of_val(&addr)).expect("socket address fits i32");
        check(op(sock.0, (&raw const addr).cast(), len))?;
        Ok(sock)
    }

    fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        let mut enabled = u32::from(nonblocking);
        check(unsafe { ioctlsocket(self.0, FIONBIO, &mut enabled) }).map(|_| ())
    }
}

impl Drop for RawSocket {
    fn drop(&mut self) {
        if unsafe { closesocket(self.0) } == SOCKET_ERROR {
            std::process::abort();
        }
    }
}

pub struct Listener(RawSocket);
pub struct Stream(RawSocket);

impl Listener {
    pub fn bind(path: &Path) -> io::Result<Self> {
        let sock = RawSocket::open(path, |s, a, l| unsafe { bind(s, a, l) })?;
        check(unsafe { listen(sock.0, SOMAXCONN as i32) })?;
        Ok(Self(sock))
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        self.0.set_nonblocking(nonblocking)
    }

    pub fn accept(&self) -> io::Result<(Stream, ())> {
        unsafe { accept(self.0.0, None, None) }
            .map(|s| (Stream(RawSocket(s)), ()))
            .map_err(|_| last_error())
    }
}

impl Stream {
    pub fn connect(path: &Path) -> io::Result<Self> {
        RawSocket::open(path, |s, a, l| unsafe { connect(s, a, l) }).map(Self)
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        self.0.set_nonblocking(nonblocking)
    }

    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        set_timeout(self.0.0, SO_RCVTIMEO, timeout)
    }

    pub fn set_write_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        set_timeout(self.0.0, SO_SNDTIMEO, timeout)
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        check(unsafe { recv(self.0.0, buf, SEND_RECV_FLAGS(0)) })
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        check(unsafe { send(self.0.0, buf, SEND_RECV_FLAGS(0)) })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn set_timeout(sock: SOCKET, option: i32, timeout: Option<Duration>) -> io::Result<()> {
    let ms = timeout.map_or(0, |t| {
        u32::try_from(t.as_millis()).unwrap_or(u32::MAX).max(1)
    });
    check(unsafe { setsockopt(sock, SOL_SOCKET, option, Some(&ms.to_ne_bytes())) }).map(|_| ())
}

fn check(result: i32) -> io::Result<usize> {
    if result == SOCKET_ERROR {
        Err(last_error())
    } else {
        Ok(result as usize)
    }
}

fn last_error() -> io::Error {
    io::Error::from_raw_os_error(unsafe { WSAGetLastError() }.0)
}
