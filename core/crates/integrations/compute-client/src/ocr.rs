use super::*;

#[cfg(not(target_arch = "wasm32"))]
const MAX_EVENT_BYTES: usize = 8 * 1024 * 1024;

#[derive(Deserialize)]
pub struct Token {
    pub text: String,
    pub start: f32,
    pub end: f32,
}

#[derive(Deserialize)]
pub struct Line {
    pub row: usize,
    pub quad: [[f32; 2]; 4],
    pub tokens: Vec<Token>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Event {
    Queued,
    Progress,
    Result { lines: Vec<Line> },
    Error { message: String },
}

#[cfg(not(target_arch = "wasm32"))]
pub fn recognize(
    server_url: &str,
    cancellation: &CancellationToken,
    png: Vec<u8>,
) -> Result<Vec<Line>, String> {
    let endpoint = format!("{}/ocr", server_url.trim().trim_end_matches('/'));
    let request = reqwest::blocking::Client::builder()
        .connect_timeout(REQUEST_TIMEOUT)
        .timeout(Duration::from_secs(150))
        .build()
        .map_err(|error| error.to_string())?
        .post(endpoint)
        .header(ACCEPT, MESSAGE_PACK_STREAM)
        .header(CONTENT_TYPE, "image/png")
        .body(png);
    let (request, _job) = cancellation.manage(request)?;
    let mut response = request
        .send()
        .map_err(|error| format!("Compute server connection failed: {error}"))?;
    let status = response.status();
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    if !status.is_success() {
        let mut body = Vec::new();
        response
            .take(MAX_EVENT_BYTES as u64)
            .read_to_end(&mut body)
            .map_err(|error| error.to_string())?;
        let message = rmp_serde::from_slice::<ErrorEnvelope>(&body)
            .map(|error| error.error.message)
            .unwrap_or_else(|_| status.to_string());
        return Err(format!("OCR request failed: {message}"));
    }
    if !content_type.starts_with(MESSAGE_PACK_STREAM) {
        return Err(format!("Unexpected OCR response type {content_type:?}"));
    }
    loop {
        let bytes = read_compute_event(&mut response, cancellation, MAX_EVENT_BYTES)?;
        let event = rmp_serde::from_slice(&bytes)
            .map_err(|error| format!("Invalid OCR server event: {error}"))?;
        match event {
            Event::Result { lines } => return Ok(lines),
            Event::Error { message } => return Err(message),
            Event::Queued | Event::Progress => {}
        }
    }
}
