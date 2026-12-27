//! Bounded batches of JPEG proxies. No project paths or original media leave the editor.
use super::*;

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub struct Channels {
    pub head: [f32; 3],
    pub blink: [f32; 2],
    pub gaze: [f32; 2],
    pub brow: [f32; 2],
    pub mouth: [f32; 2],
}

#[derive(Serialize)]
struct Request<'a> {
    frames: Vec<&'a serde_bytes::Bytes>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Event {
    Result { frames: Vec<Option<Channels>> },
    Error { message: String },
}

pub async fn capture(
    server: &str,
    images: &[Vec<u8>],
    cancel: &CancellationToken,
) -> Result<Vec<Option<Channels>>, String> {
    let request = Request {
        frames: images.iter().map(|j| serde_bytes::Bytes::new(j)).collect(),
    };
    let (mut stream, _guard) =
        stream_msgpack(server, "/face/capture", &request, cancel, 64 * 1024).await?;
    match stream.next::<Event>(cancel).await? {
        Event::Result { frames } if frames.len() == images.len() => Ok(frames),
        Event::Result { .. } => Err("Incomplete face capture batch".into()),
        Event::Error { message } => Err(message),
    }
}
