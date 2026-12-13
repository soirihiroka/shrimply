use std::io::{self, ErrorKind, Write};
use tracing_subscriber::EnvFilter;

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

/// Installs the process-wide diagnostics subscriber.
pub fn init() {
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
        .try_init()
        .expect("diagnostics subscriber should only be installed once");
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
