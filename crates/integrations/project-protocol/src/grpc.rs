use crate::{LiveFrame, MAX_LIVE_FRAME_BYTES};
use serde::{Serialize, Serializer};
use serde_json::Value;
use shrimply_project_types::LiveVideoCodec;

pub const MAX_DOCUMENT_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_RPC_BYTES: usize = MAX_DOCUMENT_BYTES + 1024 * 1024;
pub const TRANSFER_CHUNK_BYTES: usize = 1024 * 1024;
// The adaptive window starts smaller than a typical encoded frame.
pub const STREAM_WINDOW_BYTES: u32 = 2 * MAX_LIVE_FRAME_BYTES as u32;
pub const CONNECTION_WINDOW_BYTES: u32 = 2 * STREAM_WINDOW_BYTES;
pub const REVISION_METADATA: &str = "shrimply-revision";

/// Encode JSON-backed RPC data using MessagePack's native numeric types.
pub fn encode_json(value: &impl Serialize) -> Result<Vec<u8>, String> {
    struct Json<'a>(&'a Value);

    impl Serialize for Json<'_> {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            match self.0 {
                Value::Number(number) => {
                    // serde_json's arbitrary_precision feature serializes numbers as a
                    // private map. Typed MessagePack readers expect numeric scalars.
                    if let Some(value) = number.as_i64() {
                        serializer.serialize_i64(value)
                    } else if let Some(value) = number.as_u64() {
                        serializer.serialize_u64(value)
                    } else if let Some(value) = number.as_f64().filter(|value| {
                        serde_json::Number::from_f64(*value).as_ref() == Some(number)
                    }) {
                        serializer.serialize_f64(value)
                    } else {
                        // Keep arbitrary-precision values exact in untyped JSON fields.
                        number.serialize(serializer)
                    }
                }
                Value::Array(items) => serializer.collect_seq(items.iter().map(Self)),
                Value::Object(fields) => {
                    serializer.collect_map(fields.iter().map(|(key, value)| (key, Self(value))))
                }
                scalar => scalar.serialize(serializer),
            }
        }
    }

    let value = serde_json::to_value(value).map_err(|error| error.to_string())?;
    shrimply_rpc::encode(&Json(&value)).map_err(|error| error.to_string())
}

pub fn validate_live_frame(frame: &LiveFrame) -> Result<Option<LiveVideoCodec>, &'static str> {
    let codec = match frame.codec {
        0 => None,
        id => Some(
            u8::try_from(id)
                .ok()
                .and_then(LiveVideoCodec::from_wire_id)
                .ok_or("invalid live video codec")?,
        ),
    };
    if [
        frame.width,
        frame.height,
        frame.capture_width,
        frame.capture_height,
    ]
    .into_iter()
    .any(|dimension| u16::try_from(dimension).is_err())
    {
        return Err("invalid live video dimensions");
    }
    if frame.data.len() > MAX_LIVE_FRAME_BYTES {
        return Err("live frame exceeds the maximum size");
    }
    Ok(codec)
}
