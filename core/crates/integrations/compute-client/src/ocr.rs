use super::*;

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

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Event {
    Queued,
    Progress,
    Result { lines: Vec<Line> },
    Error { message: String },
}

pub async fn recognize(
    server_url: &str,
    cancellation: &CancellationToken,
    png: Vec<u8>,
) -> Result<Vec<Line>, String> {
    let (mut stream, _job) = crate::stream(
        server_url,
        "/ocr",
        "image/png",
        png,
        Some(Duration::from_secs(150)),
        cancellation,
        MAX_EVENT_BYTES,
    )
    .await?;
    loop {
        match stream.next::<Event>(cancellation).await? {
            Event::Result { lines } => return Ok(lines),
            Event::Error { message } => return Err(message),
            Event::Queued | Event::Progress => {}
        }
    }
}
