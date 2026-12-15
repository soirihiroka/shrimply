//! Random access for native codecs. Only the async producer can reach the network.
use crate::ReadSeek;
use shrimply_dependency_queue::Deferred;
use shrimply_resource_pipeline::cache::Cache;
use std::{
    io::{self, Read, Seek, SeekFrom},
    pin::Pin,
    sync::{Arc, Mutex},
};

type Bytes = Arc<[u8]>;
type Fetch = Pin<Box<dyn Future<Output = io::Result<Bytes>> + Send>>;

pub(crate) struct Ranges {
    length: u64,
    block_bytes: u64,
    fetch: Box<dyn Fn(u64, usize) -> Fetch + Send + Sync>,
    blocks: Mutex<Cache<u64, Deferred<Bytes>>>,
}

impl Ranges {
    pub(crate) fn new<F>(
        length: u64,
        block_bytes: u64,
        fetch: impl Fn(u64, usize) -> F + Send + Sync + 'static,
    ) -> Self
    where
        F: Future<Output = io::Result<Bytes>> + Send + 'static,
    {
        assert!(block_bytes > 0);
        Self {
            length,
            block_bytes,
            fetch: Box::new(move |start, length| Box::pin(fetch(start, length))),
            blocks: Mutex::new(Cache::new(
                super::http::MAX_CACHE_BYTES,
                super::http::MAX_ENTRIES,
            )),
        }
    }

    pub(crate) fn retry_failed(&self) {
        let mut blocks = self.blocks.lock().expect("remote blocks poisoned");
        while blocks
            .take_oldest_matching(|_, block| block.retry_failed())
            .is_some()
        {}
    }

    pub(crate) fn reader(self: &Arc<Self>) -> Box<dyn ReadSeek> {
        Box::new(Reader {
            ranges: self.clone(),
            position: 0,
        })
    }

    fn fetch(&self, start: u64) -> impl Future<Output = Result<Bytes, String>> + Send + 'static {
        let size = self.size(start);
        let future = (self.fetch)(start, size);
        async move {
            let bytes = future.await.map_err(|e| e.to_string())?;
            if bytes.len() != size {
                return Err("remote asset returned a partial block".into());
            }
            Ok(bytes)
        }
    }

    fn size(&self, start: u64) -> usize {
        (self.length - start).min(self.block_bytes) as usize
    }

    pub(crate) async fn write_to(
        &self,
        mut destination: impl tokio::io::AsyncWrite + Unpin,
        mut hash: impl io::Write,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<u64, String> {
        use tokio::io::AsyncWriteExt;
        let mut position = 0;
        while position < self.length {
            if cancelled() {
                return Err("Media copy cancelled".into());
            }
            let bytes = self.fetch(position).await?;
            destination
                .write_all(&bytes)
                .await
                .map_err(|e| e.to_string())?;
            hash.write_all(&bytes).map_err(|e| e.to_string())?;
            position += bytes.len() as u64;
        }
        Ok(position)
    }
}

struct Reader {
    ranges: Arc<Ranges>,
    position: u64,
}

impl Read for Reader {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        let ranges = &self.ranges;
        if output.is_empty() || self.position >= ranges.length {
            return Ok(0);
        }
        let start = self.position - self.position % ranges.block_bytes;
        let block = {
            let mut blocks = ranges.blocks.lock().expect("remote blocks poisoned");
            blocks.get(&start).unwrap_or_else(|| {
                let block = Arc::new(Deferred::default());
                blocks.insert(start, block.clone(), ranges.size(start));
                block
            })
        };
        let bytes = block
            .get_or_start(|| ranges.fetch(start))
            .map_err(io::Error::other)?
            .ok_or(io::ErrorKind::WouldBlock)?;
        let mut available = &bytes[(self.position - start) as usize..];
        let n = available.read(output)?;
        self.position += n as u64;
        Ok(n)
    }
}

impl Seek for Reader {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.position = match position {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
            SeekFrom::End(offset) => self.ranges.length.checked_add_signed(offset),
        }
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid media seek"))?;
        Ok(self.position)
    }
}
