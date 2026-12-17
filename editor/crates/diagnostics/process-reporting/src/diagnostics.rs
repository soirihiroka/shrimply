use std::io::{self, ErrorKind, Write};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};
use tracing_subscriber::{
    EnvFilter, Layer,
    fmt::format::{DefaultFields, FormatFields, Writer},
    layer::{Context, SubscriberExt},
    util::SubscriberInitExt,
};

const DEFAULT_FILTER: &str = "info,shrimply=debug";

pub struct Timing;
impl Drop for Timing {
    fn drop(&mut self) {}
}

pub fn timing(_stage: &'static str) -> Timing {
    Timing
}

struct ResilientWriter<W>(W);

fn absorb<T>(result: io::Result<T>, fallback: T) -> io::Result<T> {
    match result {
        Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::BrokenPipe) => Ok(fallback),
        other => other,
    }
}

impl<W: Write> Write for ResilientWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        absorb(self.0.write(buf), buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        absorb(self.0.flush(), ())
    }
}

fn subscriber() -> impl tracing::Subscriber + Send + Sync {
    let filter = EnvFilter::new(std::env::var("RUST_LOG").map_or_else(
        |_| DEFAULT_FILTER.to_owned(),
        |directives| format!("{DEFAULT_FILTER},{directives}"),
    ));
    tracing_subscriber::fmt()
        .with_writer(|| ResilientWriter(io::stderr()))
        .with_env_filter(filter)
        .with_thread_ids(true)
        .with_thread_names(true)
        .log_internal_errors(false)
        .finish()
}

/// Installs the process-wide diagnostics subscriber.
pub fn init() {
    subscriber().init();
}

/// Only the interactive editor retains a history for its Console tab.
pub fn init_editor() {
    #[cfg(not(target_arch = "wasm32"))]
    let subscriber = subscriber();
    #[cfg(target_arch = "wasm32")]
    let subscriber = tracing_subscriber::registry().with(EnvFilter::new(DEFAULT_FILTER));
    subscriber.with(Console).init();
}

#[derive(Clone, Default)]
pub struct Log {
    pub revision: u64,
    pub entries: VecDeque<(tracing::Level, Arc<str>)>,
}

static LOG: Mutex<Log> = Mutex::new(Log {
    revision: 0,
    entries: VecDeque::new(),
});

impl Log {
    /// Release the writer lock before measuring or painting any rows.
    pub fn refresh(&mut self) -> bool {
        let log = LOG.lock().unwrap();
        if self.revision == log.revision {
            return false;
        }
        self.clone_from(&log);
        true
    }

    pub fn clear(&mut self) {
        let mut log = LOG.lock().unwrap();
        log.entries.clear();
        log.revision += 1;
        self.clone_from(&log);
    }
}

struct Console;

impl<S: tracing::Subscriber> Layer<S> for Console {
    fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, S>) {
        const MAX_ENTRIES: usize = 256;
        const MAX_BYTES: usize = 4096;
        let level = *event.metadata().level();
        let mut message = format!("{level}  ");
        DefaultFields::new()
            .format_fields(Writer::new(&mut message), event)
            .expect("writing to a String");
        if message.len() > MAX_BYTES {
            message.truncate(message.floor_char_boundary(MAX_BYTES));
            message.push('…');
        }
        let mut log = LOG.lock().unwrap();
        if log.entries.len() == MAX_ENTRIES {
            log.entries.pop_front();
        }
        log.entries.push_back((level, message.into()));
        log.revision += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockWriter {
        error: Option<ErrorKind>,
        writes: usize,
        bytes: Vec<u8>,
    }

    impl Write for MockWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.writes += 1;
            if let Some(kind) = self.error {
                return Err(io::Error::new(kind, "mock"));
            }
            self.bytes.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            self.error
                .map_or(Ok(()), |kind| Err(io::Error::new(kind, "mock")))
        }
    }

    fn mock(error: Option<ErrorKind>) -> ResilientWriter<MockWriter> {
        ResilientWriter(MockWriter {
            error,
            writes: 0,
            bytes: Vec::new(),
        })
    }

    #[test]
    fn resilient_writer_absorbs_transient_errors_and_propagates_others() {
        for kind in [ErrorKind::WouldBlock, ErrorKind::BrokenPipe] {
            let mut w = mock(Some(kind));
            assert!(w.write_all(b"test").is_ok());
            assert_eq!(w.0.writes, 1);
            assert!(w.flush().is_ok());
        }
        let mut healthy = mock(None);
        assert!(healthy.write_all(b"test").is_ok());
        assert_eq!(healthy.0.bytes, b"test");
        let err = mock(Some(ErrorKind::PermissionDenied))
            .write_all(b"test")
            .unwrap_err();
        assert_eq!(err.kind(), ErrorKind::PermissionDenied);
    }
}
