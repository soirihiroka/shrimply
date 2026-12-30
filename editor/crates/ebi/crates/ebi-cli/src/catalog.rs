//! One discoverable command/option catalog shared by both executable entry points.
use serde_json::{Value, json};
use std::fmt::Write as _;

pub struct Command {
    pub name: &'static str,
    pub summary: &'static str,
}

pub struct OptionDefinition {
    pub name: &'static str,
    pub kind: &'static str,
    pub summary: &'static str,
}

macro_rules! catalog {
    (commands: $( $name:literal => $summary:literal ),* $(,)?) => {
        &[ $( Command { name: $name, summary: $summary } ),* ]
    };
    (options: $( $name:literal : $kind:literal => $summary:literal ),* $(,)?) => {
        &[ $( OptionDefinition { name: $name, kind: $kind, summary: $summary } ),* ]
    };
}

pub const COMMANDS: &[Command] = catalog!(commands:
    "run"      => "Evaluate an Ebi script and print its final expression or return value",
    "bake"     => "Write the final typed data value or geometry snapshot to JSON or scalar volume grids to OpenVDB",
    "repl"     => "Start an interactive Ebi session with Tab completion and input history",
    "fmt"      => "Format Ebi source with the canonical parser; check or atomically write on request",
    "lint"     => "Lint Ebi source and imports for type errors and performance warnings without evaluating data",
    "check"    => "Fully evaluate and validate Ebi, including deferred values and visual assertions",
    "inspect"  => "Inspect the fully evaluated typed animation, bindings, reflected inputs, and diagnostics",
    "duration" => "Resolve exact bounded timeline duration without unnecessary scene work",
    "profile"  => "Profile editor performance, preparation, and cold/warm frame caches without rasterization",
    "render"   => "Render a requested Ebi frame or presentation page to PNG with WebGPU",
    "pages"    => "Render every Ebi presentation page to PNGs in an output directory",
    "audio"    => "Synthesize a bounded Ebi timeline to stereo WAV",
    "video"    => "Render a bounded Ebi timeline to H.264 MP4 through FFmpeg",
    "watch"    => "Watch Ebi source and data changes using native events and render updated PNGs",
);

pub const OPTIONS: &[OptionDefinition] = catalog!(options:
    "check"           : "boolean" => "fmt: fail if source needs formatting; never write",
    "write"           : "boolean" => "fmt: atomically replace the .ebi source after successful formatting",
    "check-format"    : "boolean" => "lint/check: include canonical source formatting as a warning",
    "indent-width"    : "integer" => "Formatter indentation width, 1..=16 (default 2)",
    "line-width"      : "integer" => "Formatter preferred line width, 20..=1000 (default 80)",
    "tabs"            : "boolean" => "Use tabs for source formatting indentation",
    "json"            : "boolean" => "Emit structured results and source diagnostics",
    "progress"        : "boolean" => "Emit observed preparation events on stderr",
    "deny-warnings"   : "boolean" => "Return a failing status when lint or performance warnings are present",
    "set"             : "string"  => "Reflected override name=JSON (repeatable)",
    "output"          : "string"  => "PNG, WAV, MP4, or directory destination (required for render/pages/audio/video/watch)",
    "duration"        : "string"  => "External time viewport, e.g. 10s (required for indefinite video)",
    "sample-rate"     : "integer" => "Output rate in Hz (44100, 48000, 88200, 96000 or 192000)",
    "bits"            : "integer" => "PCM depth, 16 or 24",
    "dither"          : "boolean" => "Apply triangular dither to PCM",
    "unlimited"       : "boolean" => "Bypass final soft limiter (requires --float)",
    "stem"            : "string"  => "Tap a named post-effects bus with sidechains active",
    "meter"           : "boolean" => "Report integrated LUFS, sample and estimated 4x true peak",
    "float"           : "boolean" => "Write a 32-bit float WAV instead of 16-bit PCM",
    "encoder"         : "string"  => "Standalone H.264 encoder (h264_nvenc, h264_videotoolbox, h264_vaapi or libx264). Defaults to hardware.",
    "ffmpeg"          : "string"  => "Override the standalone ebi FFmpeg executable for video",
    "frame"           : "integer" => "Exact zero-based frame index (default 0)",
    "time"            : "string"  => "Exact presentation duration, e.g. 125ms or 4m1s",
    "page"            : "integer" => "One-based presentation page index (1..=N) for render/watch",
    "width"           : "integer" => "Output width in pixels (default 1920)",
    "height"          : "integer" => "Output height in pixels (default 1080)",
    "fps"             : "string"  => "Exact frame rate (default 30; accepts 30000/1001)",
    "dpi"             : "integer" => "Output DPI (default 96, CSS points)",
    "cycles"          : "integer" => "Stop watching after N completed revisions",
    "samples"         : "integer" => "Profile sample count",
    "max-native-work" : "integer" => "Bound cumulative native algorithm work independently of interpreted DSL operations",
    "warn-operations" : "integer" => "Warn when one statement reaches this preparation operation count",
    "warn-prepare-ms" : "integer" => "Warn when total preparation takes this many milliseconds",
);

pub(crate) fn needs_output(command: &str) -> bool {
    matches!(
        command,
        "bake" | "render" | "pages" | "video" | "audio" | "watch"
    )
}

pub(crate) fn options_for(command: &str) -> impl Iterator<Item = &'static OptionDefinition> {
    OPTIONS.iter().filter(move |o| match (command, o.name) {
        ("repl", _) => false,
        ("bake", "output") => true,
        ("run" | "bake", n) => matches!(
            n,
            "json"
                | "progress"
                | "set"
                | "duration"
                | "width"
                | "height"
                | "fps"
                | "dpi"
                | "max-native-work"
        ),
        (_, "check" | "write") => command == "fmt",
        (_, "check-format") => matches!(command, "lint" | "check"),
        (_, "indent-width" | "line-width" | "tabs") => matches!(command, "fmt" | "lint" | "check"),
        (_, "output") => needs_output(command),
        (_, "float" | "sample-rate" | "bits" | "dither" | "unlimited" | "stem" | "meter") => {
            command == "audio"
        }
        (_, "ffmpeg" | "encoder") => command == "video",
        (_, "frame" | "time" | "page") => matches!(command, "render" | "watch"),
        (_, "cycles") => command == "watch",
        (_, "samples") => command == "profile",
        (_, "set") => !matches!(command, "fmt" | "lint"),
        (_, "json") => true,
        _ => command != "fmt",
    })
}

pub fn schema(command: &str) -> Result<Value, String> {
    let def = COMMANDS
        .iter()
        .find(|d| d.name == command)
        .ok_or_else(|| format!("unknown Ebi command '{command}'"))?;
    let properties: serde_json::Map<_, _> = options_for(command)
        .map(|o| {
            let entry = json!({
                "type": o.kind, "description": o.summary, "flag": format!("--{}", o.name),
                "repeatable": o.name == "set",
            });
            (o.name.replace('-', "_"), entry)
        })
        .collect();
    let file_desc = if command == "run" {
        "Ebi entry file or - for stdin; resources resolve relative to the file or current directory"
    } else {
        "Ebi entry file; resources resolve relative to its directory"
    };
    let positional = if command == "repl" {
        json!({})
    } else {
        json!({"file": {"type": "string", "required": true, "description": file_desc}})
    };
    let output_required = needs_output(command);
    Ok(json!({
        "command": format!("shrimply ebi {}", def.name),
        "summary": def.summary, "project_required": false,
        "read_only": !output_required && command != "fmt",
        "request": {"type": "object", "properties": properties},
        "positional": positional,
        "output_required": output_required,
        "diagnostics": "code, severity, source, span, message; exit 1 on errors or denied warnings, exit 2 on invalid arguments",
        "evaluation": match command {
            "run"|"bake" => "result", "repl" => "interactive",
            "check" | "inspect" => "full", "lint" | "fmt" => "static", _ => "demand",
        }
    }))
}

pub(crate) fn help() -> String {
    let mut text = String::from(
        "Ebi development tools (also available as shrimply ebi)\n\nUsage: ebi <command> <file.ebi> [options]\n       ebi repl\n\nCommands:\n",
    );
    for c in COMMANDS {
        let _ = writeln!(text, "  {:<10} {}", c.name, c.summary);
    }
    text.push_str("\nOptions:\n");
    for o in OPTIONS {
        let flag = format!(
            "--{}{}",
            o.name,
            if o.kind == "boolean" { "" } else { " VALUE" }
        );
        let _ = writeln!(text, "  {flag:<27} {}", o.summary);
    }
    text
}
