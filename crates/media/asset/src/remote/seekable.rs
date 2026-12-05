use super::{canonical_url, client};
use crate::Asset;
use reqwest::header;
use std::{
    io::{self, Read, Seek, SeekFrom},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

const BLOCK_BYTES: u64 = 2 * 1024 * 1024;

struct Revision {
    url: String,
    length: u64,
    validator: Option<header::HeaderValue>,
}

struct Reader {
    source: Arc<Revision>,
    position: u64,
    block_start: u64,
    block: Vec<u8>,
}

/// Open a finite HTTP asset that supports byte ranges. Only one block per
/// reader is retained. The first response pins the advertised revision.
pub fn open_seekable(url: &str) -> Result<Asset, String> {
    let url = canonical_url(url)?;
    let (_, length, validator) = range(&url, 0, 0, None).map_err(|error| error.to_string())?;
    static UNVALIDATED: AtomicU64 = AtomicU64::new(0);
    let identity = if let Some(validator) = &validator {
        String::from_utf8_lossy(validator.as_bytes()).into_owned()
    } else {
        format!(
            "unvalidated-{}",
            UNVALIDATED.fetch_add(1, Ordering::Relaxed)
        )
    };
    let mut asset = Asset::new(format!("{url}#{identity}"));
    let source = Arc::new(Revision {
        url,
        length,
        validator,
    });
    asset.bind_reader(length, move || {
        Ok(Box::new(Reader {
            source: source.clone(),
            position: 0,
            block_start: 0,
            block: Vec::new(),
        }))
    });
    Ok(asset)
}

fn range(
    url: &str,
    start: u64,
    end: u64,
    validator: Option<&header::HeaderValue>,
) -> io::Result<(Vec<u8>, u64, Option<header::HeaderValue>)> {
    let mut request = client()
        .map_err(io::Error::other)?
        .get(url)
        .header(header::RANGE, format!("bytes={start}-{end}"))
        .header(header::ACCEPT_ENCODING, "identity");
    if let Some(validator) = validator {
        request = request.header(header::IF_RANGE, validator);
    }
    let response = request.send().map_err(io::Error::other)?;
    if response.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        return Err(io::Error::other(format!(
            "video source did not serve the requested byte range (HTTP {})",
            response.status()
        )));
    }
    let invalid_range =
        || io::Error::new(io::ErrorKind::InvalidData, "invalid video Content-Range");
    let headers = response.headers();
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
    Ok((bytes, total, observed))
}

impl Read for Reader {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if output.is_empty() || self.position >= self.source.length {
            return Ok(0);
        }
        let start = self.position / BLOCK_BYTES * BLOCK_BYTES;
        if self.block.is_empty() || start != self.block_start {
            let end = start.saturating_add(BLOCK_BYTES).min(self.source.length) - 1;
            let (bytes, length, _) =
                range(&self.source.url, start, end, self.source.validator.as_ref())?;
            if length != self.source.length {
                return Err(io::Error::other("video source changed size during read"));
            }
            self.block_start = start;
            self.block = bytes;
        }
        let offset = (self.position - self.block_start) as usize;
        let available = &self.block[offset..];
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
