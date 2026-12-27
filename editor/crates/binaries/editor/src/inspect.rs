//! Opt-in local automation over the application's standard input and output.
use crate::app::Event;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Write},
    path::PathBuf,
};
use winit::event_loop::EventLoopProxy;

#[derive(Deserialize)]
pub struct Request {
    pub id: Value,
    #[serde(flatten)]
    pub command: Command,
}

#[derive(Deserialize)]
#[serde(tag = "method", rename_all = "snake_case")]
pub enum Command {
    Snapshot,
    WaitFor {
        selector: String,
        timeout_ms: Option<u64>,
    },
    Move {
        target: Target,
    },
    Click {
        target: Target,
        #[serde(default)]
        secondary: bool,
        #[serde(default)]
        middle: bool,
        #[serde(default)]
        clicks: u8,
    },
    Drag {
        target: Target,
        #[serde(deserialize_with = "delta")]
        delta: [f32; 2],
        #[serde(default)]
        touch: bool,
        #[serde(default)]
        middle: bool,
    },
    Scroll {
        target: Target,
        #[serde(deserialize_with = "delta")]
        delta: [f32; 2],
    },
    Press {
        key: String,
    },
    Preedit {
        text: String,
        cursor: Option<(usize, usize)>,
    },
    Type {
        text: String,
    },
    Screenshot {
        path: PathBuf,
        crop: Option<Target<[f32; 4]>>,
    },
    Close,
}

// With arbitrary-precision JSON, flattened commands buffer decimal numbers
// as maps. Decode through Value just like absolute pointer coordinates.
fn delta<'de, D: serde::Deserializer<'de>>(input: D) -> Result<[f32; 2], D::Error> {
    serde_json::from_value(Value::deserialize(input)?).map_err(serde::de::Error::custom)
}

#[derive(Deserialize)]
#[serde(
    try_from = "Value",
    bound(deserialize = "T: serde::de::DeserializeOwned")
)]
pub enum Target<T = [f32; 2]> {
    Selector(String),
    Coordinates(T),
}

impl<T: serde::de::DeserializeOwned> TryFrom<Value> for Target<T> {
    type Error = serde_json::Error;
    fn try_from(value: Value) -> Result<Self, Self::Error> {
        match value {
            Value::String(id) => Ok(Self::Selector(id)),
            coordinates => serde_json::from_value(coordinates).map(Self::Coordinates),
        }
    }
}

pub fn listen(proxy: EventLoopProxy<Event>) {
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            match serde_json::from_str::<Request>(&line) {
                Ok(request) => {
                    if proxy.send_event(Event::Inspect(request)).is_err() {
                        break;
                    }
                }
                Err(error) => respond(
                    Value::Null,
                    Err(format!("Invalid automation request: {error}")),
                ),
            }
        }
    });
}

pub fn respond(id: Value, result: Result<Value, String>) {
    let response = match result {
        Ok(result) => json!({"id": id, "result": result}),
        Err(error) => json!({"id": id, "error": error}),
    };
    let mut output = io::stdout().lock();
    let _ = writeln!(output, "{response}");
    let _ = output.flush();
}
