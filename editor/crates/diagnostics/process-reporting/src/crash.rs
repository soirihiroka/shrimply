use std::backtrace::Backtrace;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

const SIGNAL_CONTEXT_CAP: usize = 384;
const SIGNAL_CONTEXT_HISTORY: usize = 8;
static SIGNAL_CONTEXT_WRITTEN: AtomicUsize = AtomicUsize::new(0);
static SIGNAL_CONTEXT_LENS: [AtomicUsize; SIGNAL_CONTEXT_HISTORY] =
    [const { AtomicUsize::new(0) }; SIGNAL_CONTEXT_HISTORY];
static SIGNAL_CONTEXTS: [[AtomicU8; SIGNAL_CONTEXT_CAP]; SIGNAL_CONTEXT_HISTORY] =
    [const { [const { AtomicU8::new(0) }; SIGNAL_CONTEXT_CAP] }; SIGNAL_CONTEXT_HISTORY];

#[cfg(unix)]
const SIGNALS: &[(i32, &[u8])] = &[
    (libc::SIGABRT, b"\nshrimply crash: received SIGABRT.\n"),
    (libc::SIGBUS, b"\nshrimply crash: received SIGBUS.\n"),
    (libc::SIGFPE, b"\nshrimply crash: received SIGFPE.\n"),
    (libc::SIGILL, b"\nshrimply crash: received SIGILL.\n"),
    (libc::SIGSEGV, b"\nshrimply crash: received SIGSEGV.\n"),
    (libc::SIGTRAP, b"\nshrimply crash: received SIGTRAP.\n"),
];

pub fn install() {
    std::panic::set_hook(Box::new(|info| {
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
            .unwrap_or("non-string panic payload");
        let location = info.location().map_or_else(
            || String::from("unknown"),
            |loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()),
        );
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        let mut buf = [0_u8; SIGNAL_CONTEXT_CAP];
        let written = SIGNAL_CONTEXT_WRITTEN.load(Ordering::SeqCst);
        let context = if written == 0 {
            "no app context recorded"
        } else {
            let len = read_slot((written - 1) % SIGNAL_CONTEXT_HISTORY, &mut buf);
            if len == 0 {
                "context write in progress"
            } else {
                std::str::from_utf8(&buf[..len]).unwrap_or("context write in progress")
            }
        };
        let backtrace = Backtrace::force_capture();
        let message = format!(
            "shrimply crash: panic at {location} on thread {name} {:?}: {payload}\nlast context: {context}\nbacktrace:\n{backtrace}\n",
            thread.id()
        );
        #[cfg(unix)]
        unsafe {
            write_stderr(message.as_bytes());
        }
        #[cfg(not(unix))]
        {
            use std::io::Write;
            let _ = std::io::stderr().write_all(message.as_bytes());
        }
    }));

    #[cfg(unix)]
    for &(signal, _) in SIGNALS {
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_flags = libc::SA_RESETHAND;
            action.sa_sigaction = fatal_signal_handler as *const () as usize;
            libc::sigemptyset(&mut action.sa_mask);
            if libc::sigaction(signal, &action, std::ptr::null_mut()) != 0 {
                tracing::error!("Could not register crash handler for signal {signal}");
            }
        }
    }
}

pub fn set_context(context: impl AsRef<str>) {
    let context = context.as_ref();
    let slot = SIGNAL_CONTEXT_WRITTEN.load(Ordering::SeqCst) % SIGNAL_CONTEXT_HISTORY;
    SIGNAL_CONTEXT_LENS[slot].store(0, Ordering::SeqCst);
    let len = context.floor_char_boundary(SIGNAL_CONTEXT_CAP.min(context.len()));
    for (slot_byte, &byte) in SIGNAL_CONTEXTS[slot].iter().zip(&context.as_bytes()[..len]) {
        slot_byte.store(byte, Ordering::SeqCst);
    }
    SIGNAL_CONTEXT_LENS[slot].store(len, Ordering::SeqCst);
    SIGNAL_CONTEXT_WRITTEN.fetch_add(1, Ordering::SeqCst);
}

fn read_slot(slot: usize, buf: &mut [u8; SIGNAL_CONTEXT_CAP]) -> usize {
    let len = SIGNAL_CONTEXT_LENS[slot]
        .load(Ordering::SeqCst)
        .min(SIGNAL_CONTEXT_CAP);
    for (dst, src) in buf[..len].iter_mut().zip(&SIGNAL_CONTEXTS[slot][..len]) {
        *dst = src.load(Ordering::SeqCst);
    }
    len
}

#[cfg(unix)]
extern "C" fn fatal_signal_handler(signal: i32) {
    unsafe {
        let header = SIGNALS
            .iter()
            .find_map(|&(sig, msg)| (sig == signal).then_some(msg))
            .unwrap_or(b"\nshrimply crash: received fatal signal.\n");
        write_stderr(header);
        let written = SIGNAL_CONTEXT_WRITTEN.load(Ordering::SeqCst);
        let count = written.min(SIGNAL_CONTEXT_HISTORY);
        if count == 0 {
            write_stderr(b"recent contexts: none recorded\n");
        } else {
            write_stderr(b"recent contexts:\n");
            let mut buf = [0_u8; SIGNAL_CONTEXT_CAP];
            for index in written.saturating_sub(count)..written {
                write_stderr(b"  - ");
                let len = read_slot(index % SIGNAL_CONTEXT_HISTORY, &mut buf);
                write_stderr(if len == 0 {
                    b"context write in progress"
                } else {
                    &buf[..len]
                });
                write_stderr(b"\n");
            }
        }

        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = libc::SIG_DFL;
        libc::sigemptyset(&mut action.sa_mask);
        let _ = libc::sigaction(signal, &action, std::ptr::null_mut());

        let mut mask: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut mask);
        libc::sigaddset(&mut mask, signal);
        let _ = libc::sigprocmask(libc::SIG_UNBLOCK, &mask, std::ptr::null_mut());
        libc::raise(signal);
        libc::_exit(128 + signal);
    }
}

#[cfg(unix)]
unsafe fn write_stderr(message: &[u8]) {
    unsafe {
        let _ = libc::write(libc::STDERR_FILENO, message.as_ptr().cast(), message.len());
    }
}
