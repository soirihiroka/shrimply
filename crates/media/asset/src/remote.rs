//! The editor and headless media loader share bounded HTTP asset responses.
use reqwest::{blocking::Client, header, redirect::Policy};
use shrimply_resource_pipeline::cache::Cache;
use std::{
    io::Read,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};
mod seekable;
pub use seekable::open_seekable;

const MAX_CACHE_BYTES: usize = 128 * 1024 * 1024;
const MAX_ENTRIES: usize = 128;
const TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_MAX_AGE: Duration = Duration::from_secs(30);
const MAX_MAX_AGE: u64 = 86_400;

#[derive(Clone)]
pub struct Download {
    pub bytes: Arc<Vec<u8>>,
    pub fingerprint: String,
    pub content_type: Option<String>,
    etag: Option<String>,
    last_modified: Option<String>,
    expires: Instant,
    max_age: Option<Duration>,
}
type Slot<T> = Mutex<Option<Arc<T>>>;
type Responses = Cache<String, Slot<Download>>;
fn cache() -> &'static Mutex<Responses> {
    static CACHE: OnceLock<Mutex<Responses>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Cache::new(MAX_CACHE_BYTES, MAX_ENTRIES)))
}

static DISK_CACHE_DIRECTORY: OnceLock<PathBuf> = OnceLock::new();

pub fn set_disk_cache_directory(directory: PathBuf) {
    let _ = DISK_CACHE_DIRECTORY.set(directory);
}

fn google_font_disk_cache_path(url: &str) -> Option<PathBuf> {
    let parsed = reqwest::Url::parse(url).ok()?;
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("raw.githubusercontent.com")
        || !parsed.path().starts_with("/google/fonts/main/")
        || !(parsed.path().ends_with("/METADATA.pb")
            || parsed.path().ends_with(".ttf")
            || parsed.path().ends_with(".otf"))
    {
        return None;
    }
    let root = DISK_CACHE_DIRECTORY.get().cloned().or_else(|| {
        #[cfg(target_os = "linux")]
        {
            std::env::var_os("XDG_CACHE_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
                .map(|dir| dir.join("shrimply/google-fonts-ebi"))
        }
        #[cfg(target_os = "macos")]
        {
            std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join("Library/Caches/Shrimply/google-fonts-ebi"))
        }
        #[cfg(windows)]
        {
            std::env::var_os("LOCALAPPDATA")
                .map(|dir| PathBuf::from(dir).join("Shrimply").join("google-fonts-ebi"))
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        {
            None
        }
    })?;
    let key = shrimply_resource_pipeline::fingerprint::digest(url.as_bytes());
    Some(root.join(key))
}

fn load_disk_cached(url: &str, max_bytes: usize) -> Option<Arc<Download>> {
    let path = google_font_disk_cache_path(url)?;
    let bytes = std::fs::read(&path).ok()?;
    if bytes.is_empty() || bytes.len() > max_bytes {
        return None;
    }
    let fingerprint = shrimply_resource_pipeline::fingerprint::digest(&bytes);
    Some(Arc::new(Download {
        bytes: Arc::new(bytes),
        fingerprint,
        content_type: None,
        etag: None,
        last_modified: None,
        expires: Instant::now() + Duration::from_secs(MAX_MAX_AGE),
        max_age: Some(Duration::from_secs(MAX_MAX_AGE)),
    }))
}

fn store_disk_cached(url: &str, bytes: &[u8]) {
    let Some(path) = google_font_disk_cache_path(url) else {
        return;
    };
    let Some(parent) = path.parent() else {
        return;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    if let Ok(mut file) = tempfile::NamedTempFile::new_in(parent) {
        use std::io::Write;
        if file.write_all(bytes).is_ok() {
            let _ = file.persist(&path);
        }
    }
}

pub fn cached_bytes() -> usize {
    cache().lock().expect("HTTP asset cache poisoned").usage().0 + seekable::cached_bytes()
}

pub fn clear_cache() {
    cache().lock().expect("HTTP asset cache poisoned").clear();
    seekable::clear_cache();
}

fn cache_slot<K: Clone + Eq + std::hash::Hash, T>(
    cache: &Mutex<Cache<K, Slot<T>>>,
    key: &K,
    reservation: usize,
) -> Arc<Slot<T>> {
    let mut cache = cache.lock().expect("HTTP asset cache poisoned");
    if let Some(slot) = cache.get(key) {
        return slot;
    }
    let slot = Arc::new(Mutex::new(None));
    cache.insert(key.clone(), slot.clone(), reservation);
    slot
}

struct CachePolicy {
    no_store: bool,
    max_age: Option<Duration>,
    expires: Instant,
}

fn cache_policy(headers: &header::HeaderMap, previous_max_age: Option<Duration>) -> CachePolicy {
    let policies = headers.get_all(header::CACHE_CONTROL);
    let directives = || {
        policies
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(',').map(str::trim))
    };
    let no_store = directives().any(|part| part.eq_ignore_ascii_case("no-store"));
    let max_age = if no_store || directives().any(|part| part.eq_ignore_ascii_case("no-cache")) {
        Some(Duration::ZERO)
    } else {
        directives()
            .find_map(|part| {
                let (name, age) = part.split_once('=')?;
                name.trim()
                    .eq_ignore_ascii_case("max-age")
                    .then(|| age.trim().trim_matches('"').parse::<u64>().ok())
                    .flatten()
            })
            .map(Duration::from_secs)
            .or(previous_max_age)
    };
    let age = headers
        .get(header::AGE)
        .and_then(|value| value.to_str().ok())
        .and_then(|age| age.parse::<u64>().ok())
        .map_or(Duration::ZERO, Duration::from_secs);
    let remaining = max_age.map_or(DEFAULT_MAX_AGE, |lifetime| {
        lifetime
            .saturating_sub(age)
            .min(Duration::from_secs(MAX_MAX_AGE))
    });
    CachePolicy {
        no_store,
        max_age,
        expires: Instant::now() + remaining,
    }
}
pub fn is_url(path: &str) -> bool {
    path.starts_with("http://") || path.starts_with("https://")
}
fn normalized_url(path: &str) -> Result<reqwest::Url, String> {
    let mut url =
        reqwest::Url::parse(path).map_err(|error| format!("invalid asset URL: {error}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("remote assets require http:// or https:// URLs".into());
    }
    url.set_fragment(None);
    Ok(url)
}

pub fn canonical_url(path: &str) -> Result<String, String> {
    normalized_url(path).map(|url| url.to_string())
}

/// Preserve the shared source address without storing request credentials.
pub fn public_source_url(value: &str) -> Result<String, String> {
    let mut url = normalized_url(value)?;
    url.set_password(None)
        .map_err(|()| "The source URL cannot have a password")?;
    url.set_username("")
        .map_err(|()| "The source URL cannot have a username")?;
    url.set_query(None);
    Ok(url.into())
}

pub fn load(url: &str, max_bytes: usize) -> Result<Arc<Download>, String> {
    request(url, max_bytes, false)
}

/// Fetch the complete response for a project server capture.
pub fn copy_once(url: &str, mut destination: impl std::io::Write) -> Result<u64, String> {
    let url = normalized_url(url)?;
    let mut response = client()?
        .get(url)
        .header(header::ACCEPT_ENCODING, "identity")
        .timeout(Duration::from_secs(20 * 60))
        .send()
        .map_err(|error| error.without_url().to_string())?;
    if response.status() != reqwest::StatusCode::OK {
        return Err(format!(
            "HTTP {} while capturing a complete resource",
            response.status()
        ));
    }
    std::io::copy(&mut response, &mut destination).map_err(|error| error.to_string())
}
/// Hosts can explicitly revalidate; remote resources are never polled by file watchers.
pub fn refresh(url: &str, max_bytes: usize) -> Result<Arc<Download>, String> {
    request(url, max_bytes, true)
}
/// Expire an observed URL without network I/O. The next preparation performs a
/// conditional request using the existing validators.
pub fn invalidate(url: &str) -> Result<(), String> {
    let url = canonical_url(url)?;
    seekable::invalidate(&url);
    let slot = cache().lock().expect("HTTP asset cache poisoned").get(&url);
    if let Some(slot) = slot
        && let Some(previous) = slot.lock().expect("HTTP asset response poisoned").as_mut()
    {
        Arc::make_mut(previous).expires = Instant::now();
    }
    Ok(())
}
fn client() -> Result<&'static Client, String> {
    static CLIENT: OnceLock<Result<Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            Client::builder()
                .user_agent(concat!("shrimply/", env!("CARGO_PKG_VERSION")))
                .timeout(TIMEOUT)
                .redirect(Policy::custom(|attempt| {
                    if attempt.previous().first().is_some_and(|url| {
                        url.host_str() == Some("fonts.gstatic.com")
                            || url.host_str() == Some("raw.githubusercontent.com")
                                && url.path().starts_with("/google/fonts/main/")
                    }) {
                        attempt.stop()
                    } else {
                        Policy::default().redirect(attempt)
                    }
                }))
                .build()
                .map_err(|error| error.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

fn request(url: &str, max_bytes: usize, refresh: bool) -> Result<Arc<Download>, String> {
    let client = client()?;
    let url = canonical_url(url)?;
    let slot = cache_slot(
        cache(),
        &url,
        std::mem::size_of::<Slot<Download>>() + url.len(),
    );
    // Only requests for this URL serialize. Other assets load independently.
    let mut retained = slot.lock().expect("HTTP asset response poisoned");
    if refresh && let Some(previous) = retained.as_mut() {
        Arc::make_mut(previous).expires = Instant::now();
    }
    if let Some(previous) = retained.as_ref()
        && !refresh
        && Instant::now() < previous.expires
    {
        if previous.bytes.len() > max_bytes {
            return Err("remote asset exceeds its byte budget".into());
        }
        return Ok(previous.clone());
    }
    if !refresh && let Some(cached) = load_disk_cached(&url, max_bytes) {
        *retained = Some(cached.clone());
        let size = cached.bytes.len()
            + 2 * url.len()
            + cached.fingerprint.len()
            + std::mem::size_of::<Download>()
            + std::mem::size_of::<Slot<Download>>();
        let mut cache = cache().lock().expect("HTTP asset cache poisoned");
        if cache
            .get(&url)
            .is_some_and(|current| Arc::ptr_eq(&current, &slot))
        {
            cache.insert(url, slot.clone(), size);
        }
        return Ok(cached);
    }
    let mut request = client.get(&url);
    if let Some(previous) = retained.as_ref() {
        if let Some(etag) = &previous.etag {
            request = request.header(header::IF_NONE_MATCH, etag);
        } else if let Some(modified) = &previous.last_modified {
            request = request.header(header::IF_MODIFIED_SINCE, modified);
        }
    }
    let response = request
        .send()
        .map_err(|error| format!("could not download asset '{url}': {error}"))?;
    let status = response.status();
    let headers = response.headers();
    let value = |name| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    let previous_max_age = if status == reqwest::StatusCode::NOT_MODIFIED {
        retained.as_ref().and_then(|previous| previous.max_age)
    } else {
        None
    };
    let CachePolicy {
        no_store,
        max_age,
        expires,
    } = cache_policy(headers, previous_max_age);
    let content_type = value(header::CONTENT_TYPE);
    let etag = value(header::ETAG);
    let last_modified = value(header::LAST_MODIFIED);
    let downloaded = if status == reqwest::StatusCode::NOT_MODIFIED {
        let previous = retained
            .as_ref()
            .ok_or("server returned HTTP304 without a cached asset")?;
        if previous.bytes.len() > max_bytes {
            return Err("remote asset exceeds its byte budget".into());
        }
        Arc::new(Download {
            bytes: previous.bytes.clone(),
            fingerprint: previous.fingerprint.clone(),
            content_type: content_type.or_else(|| previous.content_type.clone()),
            etag: etag.or_else(|| previous.etag.clone()),
            last_modified: last_modified.or_else(|| previous.last_modified.clone()),
            expires,
            max_age,
        })
    } else {
        if !status.is_success() {
            return Err(format!("could not download asset '{url}': HTTP {status}"));
        }
        if response
            .content_length()
            .is_some_and(|length| length > max_bytes as u64)
        {
            return Err("remote asset exceeds its byte budget".into());
        }
        let mut bytes = Vec::new();
        response
            .take(max_bytes.saturating_add(1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("could not read remote asset '{url}': {error}"))?;
        if bytes.len() > max_bytes {
            return Err("remote asset exceeds its byte budget".into());
        }
        store_disk_cached(&url, &bytes);
        Arc::new(Download {
            fingerprint: shrimply_resource_pipeline::fingerprint::digest(&bytes),
            bytes: Arc::new(bytes),
            content_type,
            etag,
            last_modified,
            expires,
            max_age,
        })
    };
    if no_store {
        *retained = None;
    } else {
        *retained = Some(downloaded.clone());
        let size = downloaded.bytes.len()
            + 2 * url.len()
            + downloaded.content_type.as_ref().map_or(0, String::len)
            + downloaded.etag.as_ref().map_or(0, String::len)
            + downloaded.last_modified.as_ref().map_or(0, String::len)
            + std::mem::size_of::<Download>()
            + std::mem::size_of::<Slot<Download>>();
        let mut cache = cache().lock().expect("HTTP asset cache poisoned");
        if cache
            .get(&url)
            .is_some_and(|current| Arc::ptr_eq(&current, &slot))
        {
            cache.insert(url, slot.clone(), size);
        }
    }
    Ok(downloaded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Seek, SeekFrom, Write},
        net::{TcpListener, TcpStream},
        sync::atomic::{AtomicUsize, Ordering},
    };
    fn read_request(stream: &mut TcpStream) -> String {
        let mut request = String::new();
        let mut input = BufReader::new(stream);
        loop {
            let mut line = String::new();
            let count = input.read_line(&mut line).unwrap();
            request.push_str(&line);
            if count == 0 || line == "\r\n" {
                return request.to_ascii_lowercase();
            }
        }
    }

    #[test]
    fn remote_video_reuses_probes_and_both_ranges_with_unquoted_etags() {
        exercise_range_cache("ETag: bare-etag\r\nAge: 26000\r\n");
        exercise_range_cache(
            "ETag: W/\"weak-etag\"\r\nCache-Control: public, max-age=31536000\r\nAge: 30000\r\n",
        );
    }

    fn exercise_range_cache(headers: &'static str) {
        const BLOCK: u64 = 2 * 1024 * 1024;
        let length = BLOCK + 5;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/video.webm", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for (start, end, byte) in [(0, 0, 7), (0, BLOCK - 1, 7), (BLOCK, length - 1, 9)] {
                let mut stream = listener.accept().unwrap().0;
                let request = read_request(&mut stream);
                assert!(request.contains(&format!("range: bytes={start}-{end}\r\n")));
                assert!(!request.contains("if-range:"));
                let size = end - start + 1;
                write!(
                    stream,
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{length}\r\nContent-Length: {size}\r\n{headers}Connection: close\r\n\r\n"
                ).unwrap();
                stream.write_all(&vec![byte; size as usize]).unwrap();
            }
        });
        for _ in 0..2 {
            let asset = open_seekable(&url).unwrap();
            let mut reader = asset.open_reader().unwrap();
            for (position, expected) in [(0, 7), (BLOCK, 9), (0, 7)] {
                reader.seek(SeekFrom::Start(position)).unwrap();
                let mut byte = [0];
                reader.read_exact(&mut byte).unwrap();
                assert_eq!(byte, [expected]);
            }
        }
        server.join().unwrap();
    }

    #[test]
    fn remote_images_share_downloads_and_revalidate_etags_without_polling() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/image.svg", listener.local_addr().unwrap());
        let version = Arc::new(AtomicUsize::new(1));
        let current = version.clone();
        let requests = Arc::new(AtomicUsize::new(0));
        let seen = requests.clone();
        let server = std::thread::spawn(move || {
            for stream in listener.incoming().take(3) {
                let mut stream = stream.unwrap();
                let request = read_request(&mut stream);
                seen.fetch_add(1, Ordering::SeqCst);
                let version = current.load(Ordering::SeqCst);
                let etag = format!("\"v{version}\"");
                if request.contains(&format!("if-none-match: {etag}")) {
                    write!(stream,"HTTP/1.1 304 Not Modified\r\nETag: {etag}\r\nCache-Control: max-age=60\r\nConnection: close\r\n\r\n").unwrap();
                } else {
                    let body = format!(
                        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{version}\" height=\"1\"/>"
                    );
                    write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: image/svg+xml\r\nETag: {etag}\r\nCache-Control: max-age=60\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
                }
            }
        });
        let first = load(&url, 4096).unwrap();
        let again = load(&url, 4096).unwrap();
        assert!(Arc::ptr_eq(&first, &again));
        assert_eq!(requests.load(Ordering::SeqCst), 1);
        assert!(
            load(&url, 1).is_err(),
            "cached bodies still obey each caller's limit"
        );
        let unchanged = refresh(&url, 4096).unwrap();
        assert!(Arc::ptr_eq(&first.bytes, &unchanged.bytes));
        version.store(2, Ordering::SeqCst);
        let changed = refresh(&url, 4096).unwrap();
        assert_ne!(changed.fingerprint, first.fingerprint);
        assert_eq!(requests.load(Ordering::SeqCst), 3);
        server.join().unwrap();
        let obsolete = Arc::downgrade(&first.bytes);
        drop(first);
        drop(again);
        drop(unchanged);
        assert!(
            obsolete.upgrade().is_none(),
            "revalidation keeps only the current body, not an ETag history"
        );
    }
    #[test]
    fn remote_image_protocols_are_explicit() {
        assert!(
            canonical_url("ftp://example.com/image.png")
                .unwrap_err()
                .contains("http")
        );
        assert_eq!(
            canonical_url("https://example.com/image.svg#view").unwrap(),
            "https://example.com/image.svg"
        );
    }
}
