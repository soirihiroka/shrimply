use ebi_core::{Fraction, Number, Viewport};
use ebi_lang::{Engine, FileSources, Limits, Prepared, formatter::FormatOptions};
use ebi_render::{Options, Renderer, Scene};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Instant,
};

mod catalog;
mod console;
mod profile;
mod source_format;
mod video;
pub use catalog::{COMMANDS, OPTIONS, schema};
pub use video::{NativeExport, VideoExport};

#[derive(Default)]
struct Args {
    command: String,
    path: PathBuf,
    json: bool,
    progress: bool,
    sets: BTreeMap<String, Value>,
    output: Option<PathBuf>,
    frame: u64,
    ffmpeg: Option<PathBuf>,
    time: Option<Fraction>,
    duration: Option<Fraction>,
    viewport: Viewport,
    limits: Limits,
    format: FormatOptions,
    cycles: Option<u64>,
    deny_warnings: bool,
    samples: Option<u32>,
    format_check: bool,
    write: bool,
    check_format: bool,
    format_set: bool,
}

/// Run the same headless tooling from `ebi` or `shrimply ebi`.
/// Arguments exclude the executable name and the optional `ebi` prefix.
pub fn run(arguments: Vec<std::ffi::OsString>) -> u8 {
    run_with_video_export(arguments, None)
}

pub fn run_with_video_export(
    arguments: Vec<std::ffi::OsString>,
    video_export: Option<NativeExport>,
) -> u8 {
    let Ok(argv) = arguments
        .into_iter()
        .map(std::ffi::OsString::into_string)
        .collect::<Result<Vec<_>, _>>()
    else {
        eprintln!("Ebi arguments must be UTF-8");
        return 2;
    };
    if argv.is_empty() || argv.iter().any(|v| matches!(v.as_str(), "--help" | "-h")) {
        print!("{}", catalog::help());
        return 0;
    }
    let json = argv.iter().any(|v| v == "--json");
    match parse(argv) {
        Ok(args) => match execute(args, video_export) {
            Ok(status) => status,
            Err(error) => {
                emit_error(&error, json);
                1
            }
        },
        Err(error) => {
            emit_error(&error, json);
            2
        }
    }
}

fn emit_error(error: &str, as_json: bool) {
    if !as_json {
        eprintln!("{error}");
        return;
    }
    let diag = match serde_json::from_str::<Value>(error) {
        Ok(mut value) => {
            if let Some(object) = value.as_object_mut() {
                object.insert("severity".into(), "error".into());
            }
            value
        }
        Err(_) => json!({"code": "CLI001", "severity": "error", "message": error}),
    };
    eprintln!("{}", json!({"ok": false, "diagnostic": diag}));
}

fn parse_number(
    value: &str,
    valid: impl FnOnce(&Number) -> bool,
    err: &str,
) -> Result<Fraction, String> {
    let parsed = Number::parse(value)?;
    if !valid(&parsed) {
        return Err(err.into());
    }
    Ok(parsed.value)
}

fn parse(argv: Vec<String>) -> Result<Args, String> {
    let repl = argv[0] == "repl";
    if argv.len() < 2 && !repl {
        return Err(catalog::help());
    }
    let mut args = Args {
        command: argv[0].clone(),
        path: if repl {
            PathBuf::new()
        } else {
            PathBuf::from(&argv[1])
        },
        ..Args::default()
    };
    if !COMMANDS.iter().any(|c| c.name == args.command) {
        return Err(format!(
            "unknown command '{}'\n{}",
            args.command,
            catalog::help()
        ));
    }
    let (mut i, mut seen) = (if repl { 1 } else { 2 }, BTreeSet::new());
    while i < argv.len() {
        let name = &argv[i];
        let option = catalog::options_for(&args.command)
            .find(|o| name.strip_prefix("--") == Some(o.name))
            .ok_or_else(|| format!("unknown option '{name}'"))?;
        if option.name != "set" && !seen.insert(option.name) {
            return Err(format!("{name} may only be specified once"));
        }
        if option.kind == "boolean" {
            match option.name {
                "json" => args.json = true,
                "progress" => args.progress = true,
                "deny-warnings" => args.deny_warnings = true,
                "check" => args.format_check = true,
                "write" => args.write = true,
                "check-format" => args.check_format = true,
                "tabs" => (args.format.use_tabs, args.format_set) = (true, true),
                _ => return Err(format!("unsupported boolean option '{name}'")),
            }
            i += 1;
            continue;
        }
        let value = argv
            .get(i + 1)
            .ok_or_else(|| format!("{name} needs a value"))?;
        let int = || {
            value
                .parse::<u64>()
                .map_err(|_| format!("{name} requires a nonnegative integer"))
        };
        let dim = || u32::try_from(int()?).map_err(|_| format!("{name} exceeds u32"));
        match option.name {
            "set" => {
                let (key, raw) = value.split_once('=').ok_or("--set requires name=JSON")?;
                let parsed = serde_json::from_str(raw).map_err(|e| format!("--set {key}: {e}"))?;
                if args.sets.insert(key.into(), parsed).is_some() {
                    return Err(format!("--set repeats '{key}'"));
                }
            }
            "output" => args.output = Some(PathBuf::from(value)),
            "ffmpeg" => args.ffmpeg = Some(PathBuf::from(value)),
            "frame" => args.frame = int()?,
            "time" => {
                args.time = Some(parse_number(
                    value,
                    |n| n.unit == ebi_core::Unit::Duration,
                    "--time requires a duration, such as 1m2s or 500ms",
                )?);
            }
            "duration" => {
                let d = parse_number(
                    value,
                    |n| n.unit == ebi_core::Unit::Duration && n.value > Fraction::from(0),
                    "--duration requires a positive finite time, such as 10s",
                )?;
                ebi_core::math::temporal::viewport(d)?;
                args.duration = Some(d);
            }
            "fps" => {
                args.viewport.rate = parse_number(
                    value,
                    |n| matches!(n.unit, ebi_core::Unit::Number | ebi_core::Unit::Rate),
                    "--fps requires a numeric rate, for example 30 or 30000/1001",
                )?;
            }
            "width" => args.viewport.width = dim()?,
            "height" => args.viewport.height = dim()?,
            "dpi" => args.viewport.dpi = dim()?,
            "cycles" => args.cycles = Some(int()?),
            "samples" => args.samples = Some(dim()?),
            "warn-operations" => args.limits.warn_operations = int()?,
            "max-native-work" => args.limits.max_native_work = int()?,
            "warn-prepare-ms" => {
                args.limits.warn_prepare_micros = int()?
                    .checked_mul(1000)
                    .ok_or("--warn-prepare-ms exceeds the supported range")?;
            }
            "indent-width" => (args.format.indent_width, args.format_set) = (dim()? as usize, true),
            "line-width" => (args.format.line_width, args.format_set) = (dim()? as usize, true),
            _ => return Err(format!("unknown option '{name}'")),
        }
        i += 2;
    }
    if catalog::needs_output(&args.command) && args.output.is_none() {
        return Err("render/video/watch requires --output PATH".into());
    }
    if args.cycles == Some(0) {
        return Err("--cycles must be positive".into());
    }
    if args
        .samples
        .is_some_and(|s| s == 0 || s > profile::MAX_SAMPLES)
    {
        return Err(format!("--samples requires 1..={}", profile::MAX_SAMPLES));
    }
    if args.time.is_some() && seen.contains("frame") {
        return Err("--time and --frame select the same output; specify one".into());
    }
    if args.format_check && args.write {
        return Err("--check and --write are mutually exclusive".into());
    }
    if args.write && args.path == Path::new("-") {
        return Err("--write requires an existing .ebi file; stdin cannot be replaced".into());
    }
    if args.command != "fmt" && !args.check_format && args.format_set {
        return Err("formatting options on lint/check require --check-format".into());
    }
    args.format.validate()?;
    args.viewport.validate()?;
    Ok(args)
}

fn emit_report(
    args: &Args,
    lint: &ebi_lang::LintReport,
    perf: &[ebi_lang::PerformanceWarning],
    stats: Option<&ebi_lang::Statistics>,
    payload: impl FnOnce(bool) -> Result<Value, String>,
    text: impl FnOnce() -> String,
) -> Result<u8, String> {
    let accepted = !args.warnings_denied(lint, perf);
    if args.json {
        let value = payload(accepted)?;
        let out = match stats {
            Some(s) => attach_report(value, s, perf, &lint.diagnostics),
            None => value,
        };
        println!("{out}");
    } else {
        println!("{}", text());
        print_warnings(&lint.diagnostics, perf);
    }
    Ok(u8::from(!accepted))
}

fn execute(args: Args, video_export: Option<NativeExport>) -> Result<u8, String> {
    match args.command.as_str() {
        "repl" => return console::repl(),
        "fmt" => return source_format::run(&args),
        _ => {}
    }
    let sources = FileSources::new(parent_dir(&args.path))?;
    let entry = args
        .path
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or("script filename must be UTF-8")?;
    match args.command.as_str() {
        "run" => return console::run(&args, entry, sources),
        "watch" => return watch(&args, entry, &sources),
        _ => {}
    }
    let mut engine = args.engine();
    let mut lint = engine
        .lint(entry, &sources)
        .map_err(|e| diagnostic(&e, args.json))?;
    if args.check_format {
        source_format::check_lint(&args, entry, &sources, &mut lint)?;
    }
    if args.command == "lint" {
        return emit_report(
            &args,
            &lint,
            &[],
            None,
            |accepted| {
                let mut value = serde_json::to_value(&lint).map_err(|e| e.to_string())?;
                (value["ok"], value["warning_count"]) =
                    (accepted.into(), lint.warning_count().into());
                Ok(value)
            },
            || {
                format!(
                    "Ebi lint: {} warning(s); source and imports type-check",
                    lint.warning_count()
                )
            },
        );
    }
    if args.command == "duration" {
        let report = engine
            .duration_json(entry, &sources, &args.sets)
            .map_err(|e| diagnostic(&e, args.json))?;
        return emit_report(
            &args,
            &lint,
            &report.performance,
            Some(&report.statistics),
            |accepted| {
                Ok(json!({
                    "ok": accepted, "seconds": report.duration.to_string(),
                    "indefinite": report.indefinite, "frames": report.frames,
                    "viewport": report.viewport, "dependencies": report.dependencies,
                }))
            },
            || {
                if report.indefinite {
                    format!(
                        "forever ({}s compiled prefix, {} frames)",
                        report.duration, report.frames
                    )
                } else {
                    format!("{}s ({} frames)", report.duration, report.frames)
                }
            },
        );
    }

    let prepared = engine
        .prepare_json(entry, &sources, &args.sets)
        .map_err(|e| diagnostic(&e, args.json))?;
    if args.command == "check" {
        let render_err = |msg: String| {
            diagnostic(
                &ebi_core::Diagnostic::new("R001", msg, entry, Default::default()),
                args.json,
            )
        };
        let mut renderer = Renderer::default();
        let scene = renderer
            .prepare(prepared.animation.clone())
            .map_err(render_err)?;
        renderer.validate_geometry(&scene).map_err(render_err)?;
    }
    let (stats, perf) = (prepared.statistics.clone(), prepared.performance.clone());
    let report = |v| attach_report(v, &stats, &perf, &lint.diagnostics);
    if !args.json {
        print_warnings(&lint.diagnostics, &perf);
    }
    if args.warnings_denied(&lint, &perf) {
        if args.json {
            println!("{}", report(json!({"ok": false})));
        }
        return Ok(1);
    }
    match args.command.as_str() {
        "inspect" => println!(
            "{}",
            serde_json::to_string_pretty(&report(json!({
                "source": prepared.source, "animation": prepared.animation,
                "temporal_layout": prepared.temporal_layout, "time_map": prepared.time_map,
                "element_sources": prepared.element_sources, "reflected": prepared.reflected,
                "types": prepared.types, "symbols": prepared.symbols, "checks": prepared.checks,
                "contracts": prepared.contracts, "dependencies": prepared.dependencies,
                "fingerprint": prepared.fingerprint,
            })))
            .map_err(|e| e.to_string())?
        ),
        "video" => println!("{}", report(video::render(prepared, &args, video_export)?)),
        "profile" => println!(
            "{}",
            report(json!({"ok": true, "profile": profile::run(&prepared, &args)?}))
        ),
        "render" => println!(
            "{}",
            report(
                json!({"ok": true, "output": args.output, "render_micros": render(&prepared, &args, &mut Renderer::default())?})
            )
        ),
        _ if args.json => println!("{}", report(json!({"ok": true, "checks": prepared.checks}))),
        _ => println!(
            "Valid Ebi: {} layers, {}s, {}fps; {} visual checks",
            prepared.animation.layers.len(),
            prepared.animation.duration,
            prepared.animation.rate,
            prepared.checks.len()
        ),
    }
    Ok(0)
}

fn watch(args: &Args, entry: &str, sources: &FileSources) -> Result<u8, String> {
    let runtime = ebi_runtime::Runtime::with_viewport(
        &args.path,
        args.viewport.clone(),
        args.limits.clone(),
    )?;
    runtime.set_time_extent(args.duration)?;
    let mut lint_engine = args.engine();
    if !args.sets.is_empty() {
        runtime.set_inputs(args.sets.clone())?;
    }
    let (wake, notifications) = std::sync::mpsc::sync_channel(1);
    runtime.set_waker(Some(std::sync::Arc::new(move || {
        let _ = wake.try_send(());
    })));
    let (mut renderer, mut cycles, mut revision) = (Renderer::default(), 0, 0);
    let (mut failed_generation, mut progress) = (None, None);
    let emit_failed = |diag: Value, last_good: Option<u64>| {
        eprintln!(
            "{}",
            json!({"event": "failed", "diagnostic": diag, "last_good_revision": last_good})
        );
    };
    while notifications.recv().is_ok() {
        let state = runtime.snapshot();
        if args.progress && progress.as_ref() != Some(&state.progress) {
            eprintln!(
                "{}",
                serde_json::to_string(&state.progress).map_err(|e| e.to_string())?
            );
            progress = Some(state.progress.clone());
        }
        if state.preparing || failed_generation == Some(state.generation) {
            continue;
        }
        let last_good = (revision != 0).then_some(revision);
        if let Some(error) = &state.diagnostic {
            emit_failed(json!(error), last_good);
            failed_generation = Some(state.generation);
        } else if let Some(prepared) = &state.prepared {
            let recovered = failed_generation.take().is_some();
            if state.revision == revision && !recovered {
                continue;
            }
            let lint = match lint_engine.lint(entry, sources) {
                Ok(lint) => lint,
                Err(error) => {
                    emit_failed(json!(error), last_good);
                    continue;
                }
            };
            if args.warnings_denied(&lint, &prepared.performance) {
                println!(
                    "{}",
                    json!({
                        "ok": false, "event": "warnings_denied",
                        "diagnostics": lint.diagnostics,
                        "performance": performance_diagnostics(&prepared.performance),
                    })
                );
                return Ok(1);
            }
            match render(prepared, args, &mut renderer) {
                Ok(render_micros) => {
                    println!(
                        "{}",
                        attach_report(
                            json!({"event": "updated", "revision": state.revision, "changed_elements": state.changed_elements, "render_micros": render_micros}),
                            &prepared.statistics,
                            &prepared.performance,
                            &lint.diagnostics,
                        )
                    );
                    revision = state.revision;
                }
                Err(error) => {
                    emit_failed(json!(error), last_good);
                    renderer = Renderer::default();
                    failed_generation = Some(state.generation);
                }
            }
        } else {
            continue;
        }
        cycles += 1;
        if args.cycles.is_some_and(|limit| cycles >= limit) {
            break;
        }
    }
    Ok(0)
}

pub(crate) fn parent_dir(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

pub(crate) fn elapsed_micros(started: Instant) -> u64 {
    started.elapsed().as_micros().try_into().unwrap_or(u64::MAX)
}

pub(crate) fn read_bounded(reader: impl Read, limit: usize) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub(crate) fn read_path_bounded(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    if path == Path::new("-") {
        read_bounded(std::io::stdin().lock(), limit)
            .map_err(|e| format!("cannot read Ebi source from stdin: {e}"))
    } else {
        let file = std::fs::File::open(path)
            .map_err(|e| format!("cannot open source {}: {e}", path.display()))?;
        read_bounded(file, limit).map_err(|e| e.to_string())
    }
}

pub(crate) fn atomic_file<T>(
    target: &Path,
    prefix: &str,
    suffix: &str,
    write: impl FnOnce(&mut tempfile::NamedTempFile) -> Result<T, String>,
) -> Result<T, String> {
    let mut temp = tempfile::Builder::new()
        .prefix(prefix)
        .suffix(suffix)
        .tempfile_in(parent_dir(target))
        .map_err(|e| e.to_string())?;
    let output = write(&mut temp)?;
    temp.persist(target).map_err(|e| e.to_string())?;
    Ok(output)
}

fn print_warnings(
    diagnostics: &[ebi_lang::LintDiagnostic],
    warnings: &[ebi_lang::PerformanceWarning],
) {
    let items = diagnostics
        .iter()
        .map(|d| (&d.source, d.span, d.severity.as_str(), &d.code, &d.message))
        .chain(
            warnings
                .iter()
                .map(|w| (&w.source, w.span, "warning", &w.code, &w.message)),
        );
    for (source, span, severity, code, message) in items {
        eprintln!(
            "{source}:{}:{}: {severity} {code}: {message}",
            span.line, span.column
        );
    }
}

fn performance_diagnostics(warnings: &[ebi_lang::PerformanceWarning]) -> Vec<Value> {
    warnings
        .iter()
        .map(|w| {
            let mut value = serde_json::to_value(w).expect("performance warnings serialize");
            value["severity"] = "warning".into();
            value
        })
        .collect()
}

fn attach_report(
    mut value: Value,
    statistics: &ebi_lang::Statistics,
    performance: &[ebi_lang::PerformanceWarning],
    diagnostics: &[ebi_lang::LintDiagnostic],
) -> Value {
    value["statistics"] = json!(statistics);
    value["performance"] = Value::Array(performance_diagnostics(performance));
    value["diagnostics"] = json!(diagnostics);
    value
}

fn diagnostic(error: &ebi_core::Diagnostic, as_json: bool) -> String {
    if as_json {
        serde_json::to_string(error).unwrap_or_else(|_| error.to_string())
    } else {
        error.to_string()
    }
}

fn render(prepared: &Prepared, args: &Args, renderer: &mut Renderer) -> Result<u64, String> {
    let started = Instant::now();
    let (scene, options) = prepare_scene(prepared, renderer)?;
    let time = match args.time {
        Some(time) => time,
        None => scene.animation().frame_time(args.frame)?,
    };
    if !scene.animation().indefinite && time > scene.animation().duration {
        return Err(format!(
            "requested time {time}s exceeds animation duration {}s",
            scene.animation().duration
        ));
    }
    let frame = renderer.render(&scene, time, &options)?;
    let output = args.output.as_ref().ok_or("missing output path")?;
    atomic_file(output, ".ebi-render-", "", |temp| {
        temp.write_all(&frame.png).map_err(|e| e.to_string())
    })?;
    Ok(elapsed_micros(started))
}

pub(crate) fn prepare_scene(
    prepared: &Prepared,
    renderer: &mut Renderer,
) -> Result<(Scene, Options), String> {
    let scene = renderer.prepare(prepared.animation.clone())?;
    let options = Options::for_animation(scene.animation());
    Ok((scene, options))
}

impl Args {
    fn warnings_denied(
        &self,
        lint: &ebi_lang::LintReport,
        perf: &[ebi_lang::PerformanceWarning],
    ) -> bool {
        self.deny_warnings && lint.warning_count() + perf.len() != 0
    }
    pub(crate) fn engine(&self) -> Engine {
        let mut engine = Engine::new(self.viewport.clone());
        engine.limits = self.limits.clone();
        engine.available_duration = self.duration;
        if matches!(self.command.as_str(), "render" | "video" | "profile") {
            engine.preparation = ebi_lang::Preparation::Demand;
        }
        if self.progress && self.command != "watch" {
            engine.set_progress_observer(Some(std::sync::Arc::new(|progress| {
                eprintln!("{}", json!({"event": "progress", "progress": progress}));
            })));
        }
        engine
    }
}
