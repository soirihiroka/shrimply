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
        #[serde(default = "wait_timeout")]
        timeout_ms: u64,
    },
    Move {
        target: Target,
    },
    Click {
        target: Target,
        #[serde(default)]
        secondary: bool,
        #[serde(default)]
        clicks: u8,
    },
    Drag {
        target: Target,
        delta: [f32; 2],
        #[serde(default)]
        touch: bool,
    },
    Scroll {
        target: Target,
        delta: [f32; 2],
    },
    Press {
        key: String,
    },
    Type {
        text: String,
    },
    Screenshot {
        path: PathBuf,
    },
    Close,
}

fn wait_timeout() -> u64 {
    5_000
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum Target {
    Selector(String),
    Point([f32; 2]),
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
