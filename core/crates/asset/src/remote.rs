//! The editor and headless media loader share bounded HTTP asset responses.
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(30);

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
    normalized_url(path).map(Into::into)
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

pub fn is_google_font_resource(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return false;
    };
    parsed.scheme() == "https"
        && parsed.host_str() == Some("raw.githubusercontent.com")
        && parsed.path().starts_with("/google/fonts/main/")
        && (parsed.path().ends_with("/METADATA.pb")
            || parsed.path().ends_with(".ttf")
            || parsed.path().ends_with(".otf"))
}

#[cfg(target_arch = "wasm32")]
pub async fn load(url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let response = reqwest::Client::new()
        .get(normalized_url(url)?)
        .timeout(TIMEOUT)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| error.without_url().to_string())?;
    if response
        .content_length()
        .is_none_or(|size| size > max_bytes as u64)
    {
        return Err("Missing or excessive remote asset size".into());
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| error.without_url().to_string())?;
    if bytes.len() > max_bytes {
        return Err("Remote asset exceeds its byte budget".into());
    }
    Ok(bytes.to_vec())
}

#[cfg(not(target_arch = "wasm32"))]
mod http;
#[cfg(not(target_arch = "wasm32"))]
mod reader;
#[cfg(not(target_arch = "wasm32"))]
pub use http::*;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use reader::Ranges;
