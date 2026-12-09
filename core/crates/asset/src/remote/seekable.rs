use super::{MAX_CACHE_BYTES, MAX_ENTRIES, Slot, cache_policy, cache_slot, canonical_url, client};
use crate::{Asset, AssetSnapshot};
use reqwest::header;
use shrimply_resource_pipeline::cache::Cache;
use std::{
    io::{self, Read, Seek, SeekFrom},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

const BLOCK_BYTES: u64 = 2 * 1024 * 1024;

struct Revision {
    url: Arc<str>,
    identity: Arc<str>,
    length: u64,
    validator: Option<header::HeaderValue>,
}

#[derive(Clone, Eq, Hash, PartialEq)]
struct RangeKey {
    url: Arc<str>,
    revision: Option<Arc<str>>,
    start: u64,
    end: u64,
}

struct Range {
    bytes: Vec<u8>,
    length: u64,
    validator: Option<header::HeaderValue>,
    expires: Instant,
    unvalidated_revision: u64,
}

type RangeCache = Cache<RangeKey, Slot<Range>>;

fn cache() -> &'static Mutex<RangeCache> {
    static CACHE: OnceLock<Mutex<RangeCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Cache::new(MAX_CACHE_BYTES, MAX_ENTRIES)))
}

pub(super) fn cached_bytes() -> usize {
    cache()
        .lock()
        .expect("HTTP video range cache poisoned")
        .usage()
        .0
}

pub(super) fn clear_cache() {
    cache()
        .lock()
        .expect("HTTP video range cache poisoned")
        .clear();
}

fn probe_key(url: Arc<str>) -> RangeKey {
    RangeKey {
        url,
        revision: None,
        start: 0,
        end: 0,
    }
}

pub(super) fn invalidate(url: &str) {
    cache()
        .lock()
        .expect("HTTP video range cache poisoned")
        .remove(&probe_key(url.into()));
}

struct Reader {
    source: Arc<Revision>,
    position: u64,
    block: Option<(u64, Arc<Range>)>,
}

/// Open a finite HTTP asset that supports byte ranges. Readers share fresh
/// ranges for a pinned revision and retain their current block while decoding.
pub fn open_seekable(url: &str) -> Result<AssetSnapshot, String> {
    let url: Arc<str> = canonical_url(url)?.into();
    let probe = range(probe_key(url.clone()), None).map_err(|error| error.to_string())?;
    let identity: Arc<str> = if let Some(validator) = &probe.validator {
        format!(
            "{}:{}",
            probe.length,
            shrimply_resource_pipeline::fingerprint::digest(validator.as_bytes())
        )
        .into()
    } else {
        format!("unvalidated-{}", probe.unvalidated_revision).into()
    };
    let mut asset = Asset::new(format!("{url}#{identity}"));
    let source = Arc::new(Revision {
        url,
        identity,
        length: probe.length,
        validator: probe.validator.clone(),
    });
    asset.bind_reader(source.length, move || {
        Ok(Box::new(Reader {
            source: source.clone(),
            position: 0,
            block: None,
        }))
    });
    asset.snapshot()
}

fn range(key: RangeKey, validator: Option<&header::HeaderValue>) -> io::Result<Arc<Range>> {
    let size = (key.end - key.start + 1) as usize;
    let slot = cache_slot(
        cache(),
        &key,
        size + key.url.len() + std::mem::size_of::<Range>(),
    );
    let mut state = slot.lock().expect("HTTP video range cache poisoned");
    if let Some(cached) = state.as_ref()
        && Instant::now() < cached.expires
    {
        return Ok(cached.clone());
    }
    let (data, no_store) = fetch_range(&key, validator)?;
    let data = Arc::new(data);
    *state = (!no_store).then(|| data.clone());
    Ok(data)
}

fn fetch_range(
    key: &RangeKey,
    validator: Option<&header::HeaderValue>,
) -> io::Result<(Range, bool)> {
    let (start, end) = (key.start, key.end);
    // Some CDNs expose unquoted ETags. Sending those in If-Range turns a
    // valid range request into a full response. Verify the returned validator below.
    let response = client()
        .map_err(io::Error::other)?
        .get(key.url.as_ref())
        .header(header::RANGE, format!("bytes={start}-{end}"))
        .header(header::ACCEPT_ENCODING, "identity")
        .send()
        .map_err(io::Error::other)?;
    if response.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        return Err(io::Error::other(format!(
            "video source did not serve the requested byte range (HTTP {})",
            response.status()
        )));
    }
    let invalid_range =
        || io::Error::new(io::ErrorKind::InvalidData, "invalid video Content-Range");
    let headers = response.headers();
    let policy = cache_policy(headers, None);
    let content_range = headers
        .get(header::CONTENT_RANGE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("bytes "))
        .ok_or_else(invalid_range)?;
    let (bounds, length) = content_range.split_once('/').ok_or_else(invalid_range)?;
    let (first, last) = bounds.split_once('-').ok_or_else(invalid_range)?;
    let total = length.parse::<u64>().map_err(|_| invalid_range())?;
    if first.parse() != Ok(start)
        || last.parse() != Ok(end)
        || end >= total
        || end
            .checked_sub(start)
            .is_none_or(|span| span >= BLOCK_BYTES)
    {
        return Err(invalid_range());
    }
    let observed = headers
        .get(header::ETAG)
        .filter(|etag| !etag.as_bytes().starts_with(b"W/"))
        .or_else(|| headers.get(header::LAST_MODIFIED))
        .cloned();
    if validator.is_some() && observed.as_ref() != validator {
        return Err(io::Error::other(
            "video source changed during byte-range read",
        ));
    }
    let expected = (end - start + 1) as usize;
    let mut bytes = Vec::with_capacity(expected);
    response.take(expected as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() != expected {
        return Err(invalid_range());
    }
    static UNVALIDATED: AtomicU64 = AtomicU64::new(0);
    let unvalidated_revision = if key.revision.is_none() && observed.is_none() {
        UNVALIDATED.fetch_add(1, Ordering::Relaxed)
    } else {
        0
    };
    Ok((
        Range {
            bytes,
            length: total,
            validator: observed,
            expires: policy.expires,
            unvalidated_revision,
        },
        policy.no_store,
    ))
}

impl Read for Reader {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if output.is_empty() || self.position >= self.source.length {
            return Ok(0);
        }
        let start = self.position / BLOCK_BYTES * BLOCK_BYTES;
        if self
            .block
            .as_ref()
            .is_none_or(|(offset, _)| start != *offset)
        {
            let end = start.saturating_add(BLOCK_BYTES).min(self.source.length) - 1;
            let block = range(
                RangeKey {
                    url: self.source.url.clone(),
                    revision: Some(self.source.identity.clone()),
                    start,
                    end,
                },
                self.source.validator.as_ref(),
            )?;
            if block.length != self.source.length {
                return Err(io::Error::other("video source changed size during read"));
            }
            self.block = Some((start, block));
        }
        let offset = (self.position - start) as usize;
        let block = &self.block.as_ref().expect("range was loaded").1;
        let available = &block.bytes[offset..];
        let read = output.len().min(available.len());
        output[..read].copy_from_slice(&available[..read]);
        self.position += read as u64;
        Ok(read)
    }
}

impl Seek for Reader {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.position = match position {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
            SeekFrom::End(offset) => self.source.length.checked_add_signed(offset),
        }
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid video seek"))?;
        Ok(self.position)
    }
}
