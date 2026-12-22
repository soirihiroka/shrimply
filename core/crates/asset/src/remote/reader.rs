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

// A codec can wait on its dedicated worker or retry after WouldBlock.
// Async consumers can await the same block directly.
#[derive(Default)]
struct Block {
    data: tokio::sync::OnceCell<Bytes>,
    ready: Deferred<()>,
}

pub(crate) struct Ranges {
    pub(crate) length: u64,
    pub(crate) staged: crate::materialize::Staging,
    block_bytes: u64,
    fetch: Box<dyn Fn(u64, usize) -> Fetch + Send + Sync>,
    blocks: Mutex<Cache<u64, Block>>,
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
            staged: Default::default(),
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
            .take_oldest_matching(|_, block| {
                block.data.get().is_none() && block.ready.retry_failed()
            })
            .is_some()
        {}
    }

    pub(crate) fn reader(self: &Arc<Self>) -> Box<dyn ReadSeek> {
        Box::new(Reader {
            ranges: self.clone(),
            position: 0,
            prefetched: None,
        })
    }

    fn block(&self, start: u64) -> Arc<Block> {
        let mut blocks = self.blocks.lock().expect("remote blocks poisoned");
        blocks.get(&start).unwrap_or_else(|| {
            let block = Arc::new(Block::default());
            blocks.insert(start, block.clone(), self.size(start));
            block
        })
    }

    async fn fill(self: Arc<Self>, start: u64, block: Arc<Block>) -> Result<(), String> {
        self.load(start, &block).await.map(|_| ())
    }

    async fn load<'a>(&self, start: u64, block: &'a Block) -> Result<&'a Bytes, String> {
        block
            .data
            .get_or_try_init(|| async {
                let size = self.size(start);
                let bytes = (self.fetch)(start, size).await.map_err(|e| e.to_string())?;
                if bytes.len() != size {
                    return Err("remote asset returned a partial block".into());
                }
                Ok(bytes)
            })
            .await
    }

    fn size(&self, start: u64) -> usize {
        (self.length - start).min(self.block_bytes) as usize
    }

    pub(crate) async fn write_to(
        &self,
        mut destination: impl tokio::io::AsyncWrite + Unpin,
        mut hash: impl io::Write,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<(), String> {
        use tokio::io::AsyncWriteExt;
        let mut position = 0;
        while position < self.length {
            if cancelled() {
                return Err("Media copy cancelled".into());
            }
            // Keep one-block files hot. Large sequential copies can reuse playback
            // blocks, but shouldn't evict them or pin the whole copy in RAM.
            let block = if self.length <= self.block_bytes {
                self.block(position)
            } else {
                self.blocks
                    .lock()
                    .expect("remote blocks poisoned")
                    .peek(&position)
                    .cloned()
                    .unwrap_or_default()
            };
            let bytes = self.load(position, &block).await?;
            destination
                .write_all(bytes)
                .await
                .map_err(|e| e.to_string())?;
            hash.write_all(bytes).map_err(|e| e.to_string())?;
            position += bytes.len() as u64;
        }
        Ok(())
    }
}

struct Reader {
    ranges: Arc<Ranges>,
    position: u64,
    prefetched: Option<u64>,
}

impl Read for Reader {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        let ranges = &self.ranges;
        if output.is_empty() || self.position >= ranges.length {
            return Ok(0);
        }
        let start = self.position - self.position % ranges.block_bytes;
        let block = ranges.block(start);
        if block.data.get().is_none() {
            block
                .ready
                .get_or_start(|| ranges.clone().fill(start, block.clone()))
                .map_err(io::Error::other)?
                .ok_or(io::ErrorKind::WouldBlock)?;
        }
        let bytes = block.data.get().expect("ready remote block");
        // Probe or seek one block ahead. After consuming that block sequentially,
        // overlap several loads so one slow range doesn't drain the decoder.
        const SEQUENTIAL_READ_AHEAD: usize = 3;
        let mut next = start + bytes.len() as u64;
        if self.prefetched != Some(next) {
            let sequential = self.prefetched.replace(next) == Some(start);
            let count = if sequential { SEQUENTIAL_READ_AHEAD } else { 1 };
            for _ in 0..count {
                if next >= ranges.length {
                    break;
                }
                let block = ranges.block(next);
                if block.data.get().is_none() {
                    block
                        .ready
                        .prefetch(|| ranges.clone().fill(next, block.clone()));
                }
                next += ranges.size(next) as u64;
            }
        }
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
