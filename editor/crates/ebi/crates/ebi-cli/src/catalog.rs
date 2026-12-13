//! One discoverable command/option catalog shared by both executable entry points.
use serde_json::{Value, json};

pub struct Command {
    pub name: &'static str,
    pub summary: &'static str,
}

const fn cmd(name: &'static str, summary: &'static str) -> Command {
    Command { name, summary }
}

pub const COMMANDS: &[Command] = &[
    cmd(
        "run",
        "Evaluate an Ebi script and print its final expression or return value",
    ),
    cmd(
        "repl",
        "Start an interactive Ebi session with Tab completion and input history",
    ),
    cmd(
        "fmt",
        "Format Ebi source with the canonical parser; check or atomically write on request",
    ),
    cmd(
        "lint",
        "Lint Ebi source and imports for type errors and performance warnings without evaluating data",
    ),
    cmd(
        "check",
        "Fully evaluate and validate Ebi, including deferred values and visual assertions",
    ),
    cmd(
        "inspect",
        "Inspect the fully evaluated typed animation, bindings, reflected inputs, and diagnostics",
    ),
    cmd(
        "duration",
        "Resolve exact bounded timeline duration without unnecessary scene work",
    ),
    cmd(
        "profile",
        "Profile editor performance, preparation, and cold/warm frame caches without rasterization",
    ),
    cmd("render", "Render a requested Ebi frame to PNG with WebGPU"),
    cmd(
        "video",
        "Render a bounded Ebi timeline to H.264 MP4 through FFmpeg",
    ),
    cmd(
        "watch",
        "Watch Ebi source and data changes using native events and render updated PNGs",
    ),
];

pub struct OptionDefinition {
    pub name: &'static str,
    pub kind: &'static str,
    pub summary: &'static str,
}

const fn opt(name: &'static str, kind: &'static str, summary: &'static str) -> OptionDefinition {
    OptionDefinition {
        name,
        kind,
        summary,
    }
}

pub const OPTIONS: &[OptionDefinition] = &[
    opt(
        "check",
        "boolean",
        "fmt: fail if source needs formatting; never write",
    ),
    opt(
        "write",
        "boolean",
        "fmt: atomically replace the .ebi source after successful formatting",
    ),
    opt(
        "check-format",
        "boolean",
        "lint/check: include canonical source formatting as a warning",
    ),
    opt(
        "indent-width",
        "integer",
        "Formatter indentation width, 1..=16 (default 4)",
    ),
    opt(
        "line-width",
        "integer",
        "Formatter preferred line width, 20..=1000 (default 100)",
    ),
    opt(
        "tabs",
        "boolean",
        "Use tabs for source formatting indentation",
    ),
    opt(
        "json",
        "boolean",
        "Emit structured results and source diagnostics",
    ),
    opt(
        "progress",
        "boolean",
        "Emit observed preparation events on stderr",
    ),
    opt(
        "deny-warnings",
        "boolean",
        "Return a failing status when lint or performance warnings are present",
    ),
    opt("set", "string", "Reflected override name=JSON (repeatable)"),
    opt(
        "output",
        "string",
        "PNG or MP4 destination (required for render/video/watch)",
    ),
    opt(
        "duration",
        "string",
        "External time viewport, e.g. 10s (required for indefinite video)",
    ),
    opt(
        "ffmpeg",
        "string",
        "Override the standalone ebi FFmpeg executable for video",
    ),
    opt(
        "frame",
        "integer",
        "Exact zero-based frame index (default 0)",
    ),
    opt(
        "time",
        "string",
        "Exact presentation duration, e.g. 125ms or 4m1s",
    ),
    opt("width", "integer", "Output width in pixels (default 1920)"),
    opt(
        "height",
        "integer",
        "Output height in pixels (default 1080)",
    ),
    opt(
        "fps",
        "string",
        "Exact frame rate (default 30; accepts 30000/1001)",
    ),
    opt("dpi", "integer", "Output DPI (default 96, CSS points)"),
    opt(
        "cycles",
        "integer",
        "Stop watching after N completed revisions",
    ),
    opt("samples", "integer", "Profile sample count"),
    opt(
        "max-native-work",
        "integer",
        "Bound cumulative native algorithm work independently of interpreted DSL operations",
    ),
    opt(
        "warn-operations",
        "integer",
        "Warn when one statement reaches this preparation operation count",
    ),
    opt(
        "warn-prepare-ms",
        "integer",
        "Warn when total preparation takes this many milliseconds",
    ),
];

pub(crate) fn options_for(command: &str) -> impl Iterator<Item = &'static OptionDefinition> {
    OPTIONS.iter().filter(move |option| match option.name {
        _ if command == "repl" => false,
        _ if command == "run" => matches!(
            option.name,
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
        "check" | "write" => command == "fmt",
        "check-format" => matches!(command, "lint" | "check"),
        "indent-width" | "line-width" | "tabs" => matches!(command, "fmt" | "lint" | "check"),
        "output" => matches!(command, "render" | "video" | "watch"),
        "ffmpeg" => command == "video",
        "duration" => command != "fmt",
        "frame" | "time" => matches!(command, "render" | "watch"),
        "cycles" => command == "watch",
        "samples" => command == "profile",
        "set" => !matches!(command, "fmt" | "lint"),
        "json" => true,
        _ => command != "fmt",
    })
}

pub fn schema(command: &str) -> Result<Value, String> {
    let def = COMMANDS
        .iter()
        .find(|d| d.name == command)
        .ok_or_else(|| format!("unknown Ebi command '{command}'"))?;
    let properties = options_for(command)
        .map(|o| {
            (
                o.name.replace('-', "_"),
                json!({
                    "type": o.kind, "description": o.summary, "flag": format!("--{}", o.name),
                    "repeatable": o.name == "set"
                }),
            )
        })
        .collect::<serde_json::Map<_, _>>();
    let positional = if command == "repl" {
        json!({})
    } else {
        json!({"file": {"type": "string", "required": true, "description": if command == "run" {
            "Ebi entry file or - for stdin; resources resolve relative to the file or current directory"
        } else {
            "Ebi entry file; resources resolve relative to its directory"
        }}})
    };
    Ok(json!({
        "command": format!("shrimply ebi {}", def.name),
        "summary": def.summary, "project_required": false,
        "read_only": !matches!(command, "render" | "video" | "watch" | "fmt"),
        "request": {"type": "object", "properties": properties},
        "positional": positional,
        "output_required": matches!(command, "render" | "video" | "watch"),
        "diagnostics": "code, severity, source, span, message; exit 1 on errors or denied warnings, exit 2 on invalid arguments",
        "evaluation": match command {
            "run" => "result", "repl" => "interactive",
            "check" | "inspect" => "full", "lint" | "fmt" => "static", _ => "demand",
        }
    }))
}

pub(crate) fn help() -> String {
    let mut text = String::from(
        "Ebi development tools (also available as shrimply ebi)\n\nUsage: ebi <command> <file.ebi> [options]\n       ebi repl\n\nCommands:\n",
    );
    for c in COMMANDS {
        text.push_str(&format!("  {:<10} {}\n", c.name, c.summary));
    }
    text.push_str("\nOptions:\n");
    for o in OPTIONS {
        let suffix = if o.kind == "boolean" { "" } else { " VALUE" };
        text.push_str(&format!(
            "  {:<27} {}\n",
            format!("--{}{suffix}", o.name),
            o.summary
        ));
    }
    text
}
