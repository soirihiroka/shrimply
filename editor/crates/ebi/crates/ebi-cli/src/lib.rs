use ebi_core::{Fraction, Number, Unit, Viewport};
use ebi_lang::{Engine, FileSources, Limits, Prepared, formatter::FormatOptions};
use ebi_render::{Options, Renderer, Scene};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Instant,
};

mod audio;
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
    page: Option<usize>,
    ffmpeg: Option<PathBuf>,
    encoder: Option<Box<str>>,
    float: bool,
    bits: Option<u16>,
    sample_rate: Option<u32>,
    dither: bool,
    unlimited: bool,
    stem: Option<String>,
    meter: bool,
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

#[tokio::main(flavor = "current_thread")]
pub async fn run_with_video_export(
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
    let (result, fail_code) = match parse(argv) {
        Ok(args) => (execute(args, video_export).await, 1),
        Err(error) => (Err(error), 2),
    };
    result.unwrap_or_else(|error| {
        emit_error(&error, json);
        fail_code
    })
}

pub(crate) fn ensure(ok: bool, msg: &str) -> Result<(), String> {
    if ok { Ok(()) } else { Err(msg.into()) }
}

fn error_diagnostic_value(error: &str) -> Value {
    match serde_json::from_str::<Value>(error) {
        Ok(mut value) => {
            if let Some(obj) = value.as_object_mut() {
                obj.insert("severity".into(), "error".into());
            }
            value
        }
        Err(_) => json!({"code": "CLI001", "severity": "error", "message": error}),
    }
}

fn emit_error(error: &str, as_json: bool) {
    if !as_json {
        eprintln!("{error}");
        return;
    }
    eprintln!(
        "{}",
        json!({"ok": false, "diagnostic": error_diagnostic_value(error)})
    );
}

fn parse_number(
    value: &str,
    valid: impl FnOnce(&Number) -> bool,
    err: &str,
) -> Result<Fraction, String> {
    let parsed = Number::parse(value)?;
    ensure(valid(&parsed), err)?;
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
        let value = if option.kind == "boolean" {
            i += 1;
            ""
        } else {
            let v = argv
                .get(i + 1)
                .ok_or_else(|| format!("{name} needs a value"))?;
            i += 2;
            v.as_str()
        };
        let int = || {
            value
                .parse::<u64>()
                .map_err(|_| format!("{name} requires a nonnegative integer"))
        };
        let dim = || u32::try_from(int()?).map_err(|_| format!("{name} exceeds u32"));
        match option.name {
            "json" => args.json = true,
            "progress" => args.progress = true,
            "deny-warnings" => args.deny_warnings = true,
            "check" => args.format_check = true,
            "write" => args.write = true,
            "check-format" => args.check_format = true,
            "tabs" => (args.format.use_tabs, args.format_set) = (true, true),
            "set" => {
                let (key, raw) = value.split_once('=').ok_or("--set requires name=JSON")?;
                let parsed = serde_json::from_str(raw).map_err(|e| format!("--set {key}: {e}"))?;
                if args.sets.insert(key.into(), parsed).is_some() {
                    return Err(format!("--set repeats '{key}'"));
                }
            }
            "output" => args.output = Some(value.into()),
            "float" => args.float = true,
            "bits" => {
                args.bits = Some(u16::try_from(dim()?).map_err(|_| "expected 16 or 24 bits")?)
            }
            "sample-rate" => args.sample_rate = Some(dim()?),
            "dither" => args.dither = true,
            "unlimited" => args.unlimited = true,
            "stem" => args.stem = Some(value.to_owned()),
            "meter" => args.meter = true,
            "ffmpeg" => args.ffmpeg = Some(value.into()),
            "encoder" => args.encoder = Some(value.into()),
            "frame" => args.frame = int()?,
            "page" => {
                let n = usize::try_from(int()?).map_err(|_| "--page exceeds usize")?;
                ensure(n >= 1, "--page requires a positive integer (1..=N)")?;
                args.page = Some(n);
            }
            "time" => {
                args.time = Some(parse_number(
                    value,
                    |n| n.unit == Unit::Duration,
                    "--time requires a duration, such as 1m2s or 500ms",
                )?)
            }
            "duration" => {
                let d = parse_number(
                    value,
                    |n| n.unit == Unit::Duration && n.value > Fraction::from(0),
                    "--duration requires a positive finite time, such as 10s",
                )?;
                ebi_core::math::temporal::viewport(d)?;
                args.duration = Some(d);
            }
            "fps" => {
                args.viewport.rate = parse_number(
                    value,
                    |n| matches!(n.unit, Unit::Number | Unit::Rate),
                    "--fps requires a numeric rate, for example 30 or 30000/1001",
                )?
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
                    .ok_or("--warn-prepare-ms exceeds the supported range")?
            }
            "indent-width" => (args.format.indent_width, args.format_set) = (dim()? as usize, true),
            "line-width" => (args.format.line_width, args.format_set) = (dim()? as usize, true),
            _ => return Err(format!("unknown option '{name}'")),
        }
    }
    ensure(
        !catalog::needs_output(&args.command) || args.output.is_some(),
        "bake/render/pages/audio/video/watch requires --output PATH",
    )?;
    ensure(args.cycles != Some(0), "--cycles must be positive")?;
    if args
        .samples
        .is_some_and(|s| s == 0 || s > profile::MAX_SAMPLES)
    {
        return Err(format!("--samples requires 1..={}", profile::MAX_SAMPLES));
    }
    let selectors = usize::from(args.page.is_some())
        + usize::from(args.time.is_some())
        + usize::from(seen.contains("frame"));
    ensure(
        selectors <= 1,
        "--page, --time, and --frame select the same output; specify one",
    )?;
    ensure(
        !(args.format_check && args.write),
        "--check and --write are mutually exclusive",
    )?;
    ensure(
        !(args.write && args.path == Path::new("-")),
        "--write requires an existing .ebi file; stdin cannot be replaced",
    )?;
    ensure(
        args.command == "fmt" || args.check_format || !args.format_set,
        "formatting options on lint/check require --check-format",
    )?;
    args.format.validate()?;
    args.viewport.validate()?;
    Ok(args)
}

async fn execute(args: Args, video_export: Option<NativeExport>) -> Result<u8, String> {
    match args.command.as_str() {
        "repl" => return console::repl().await,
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
        "run" | "bake" => return console::run(&args, entry, sources).await,
        "watch" => return watch(&args, entry, &sources),
        _ => {}
    }
    let diag = |e: ebi_core::Diagnostic| diagnostic(&e, args.json);
    let mut engine = args.engine();
    let mut lint = engine.lint(entry, &sources).map_err(diag)?;
    if args.check_format {
        source_format::check_lint(&args, entry, &sources, &mut lint)?;
    }
    if args.command == "lint" {
        return finish_report(
            &args,
            &lint,
            &[],
            |ok| {
                let mut value = serde_json::to_value(&lint).map_err(|e| e.to_string())?;
                (value["ok"], value["warning_count"]) = (ok.into(), lint.warning_count().into());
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
        let r = sources
            .evaluate(|sources| engine.duration_json(entry, sources, &args.sets))
            .await
            .map_err(diag)?;
        return finish_report(
            &args,
            &lint,
            &r.performance,
            |ok| {
                Ok(attach_report(
                    json!({"ok": ok, "seconds": r.duration.to_string(), "indefinite": r.indefinite, "frames": r.frames, "viewport": r.viewport, "dependencies": r.dependencies}),
                    &r.statistics,
                    &r.performance,
                    &lint.diagnostics,
                ))
            },
            || {
                if r.indefinite {
                    format!(
                        "forever ({}s compiled prefix, {} frames)",
                        r.duration, r.frames
                    )
                } else {
                    format!("{}s ({} frames)", r.duration, r.frames)
                }
            },
        );
    }

    let prepared = sources
        .evaluate(|sources| engine.prepare_json(entry, sources, &args.sets))
        .await
        .map_err(diag)?;
    let page_count = if args.command == "check" {
        let render_err = |msg| {
            diag(ebi_core::Diagnostic::new(
                "R001",
                msg,
                entry,
                Default::default(),
            ))
        };
        let (animation, pages) = if prepared.contains_page() {
            let deck = prepared.presentation().map_err(diag)?;
            (deck.animation, Some(deck.stops.len()))
        } else {
            (prepared.animation.clone(), None)
        };
        let mut renderer = Renderer::default();
        let scene = renderer.prepare(animation).map_err(render_err)?;
        renderer.validate_geometry(&scene).map_err(render_err)?;
        pages
    } else {
        None
    };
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
                "exports": prepared.ports.outputs, "types": prepared.types, "symbols": prepared.symbols, "checks": prepared.checks,
                "contracts": prepared.contracts, "dependencies": prepared.dependencies,
                "fingerprint": prepared.fingerprint,
            })))
            .map_err(|e| e.to_string())?
        ),
        "audio" => println!("{}", report(audio::render(&prepared, &args)?)),
        "video" => println!("{}", report(video::render(prepared, &args, video_export)?)),
        "profile" => println!(
            "{}",
            report(json!({"ok": true, "profile": profile::run(&prepared, &args)?}))
        ),
        "render" => {
            let mut renderer = Renderer::default();
            let elapsed = render(&prepared, &args, &mut renderer)?;
            let mut body = json!({"ok": true, "output": args.output, "render_micros": elapsed});
            if args.json {
                body["memory"] = json!(renderer.memory_usage(None));
            }
            println!("{}", report(body));
        }
        "pages" => println!("{}", report(render_pages(&prepared, &args)?)),
        _ if args.json => {
            let mut body = json!({"ok": true, "checks": prepared.checks});
            if let Some(pages) = page_count {
                body["pages"] = pages.into();
            }
            println!("{}", report(body));
        }
        _ => {
            let pages_note = page_count.map_or(String::new(), |n| {
                format!(", {n} {}", if n == 1 { "page" } else { "pages" })
            });
            println!(
                "Valid Ebi: {} layers, {}s, {}fps{pages_note}; {} visual checks",
                prepared.animation.layers.len(),
                prepared.animation.duration,
                prepared.animation.rate,
                prepared.checks.len()
            );
        }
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
            let Ok(lint) = lint_engine
                .lint(entry, sources)
                .inspect_err(|e| emit_failed(json!(e), last_good))
            else {
                continue;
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
                    let diag = if args.json {
                        error_diagnostic_value(&error)
                    } else {
                        json!(error)
                    };
                    emit_failed(diag, last_good);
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

fn check_output(prepared: &Prepared, args: &Args, output: &Path) -> Result<(), String> {
    if let Ok(canon) = output.canonicalize() {
        let root = parent_dir(&args.path);
        if prepared.dependencies.keys().any(|dep| {
            root.join(ebi_lang::source::dependency_path(dep))
                .canonicalize()
                .is_ok_and(|input| input == canon)
        }) {
            return Err(format!(
                "Media export would overwrite a scene input: {}",
                canon.display()
            ));
        }
    }
    Ok(())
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

fn finish_report(
    args: &Args,
    lint: &ebi_lang::LintReport,
    perf: &[ebi_lang::PerformanceWarning],
    json_out: impl FnOnce(bool) -> Result<Value, String>,
    summary: impl FnOnce() -> String,
) -> Result<u8, String> {
    let ok = !args.warnings_denied(lint, perf);
    if args.json {
        println!("{}", json_out(ok)?);
    } else {
        println!("{}", summary());
        print_warnings(&lint.diagnostics, perf);
    }
    Ok(u8::from(!ok))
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
    let (scene, options, time) = if let Some(page) = args.page {
        let deck = prepared
            .presentation()
            .map_err(|e| diagnostic(&e, args.json))?;
        let stop = deck
            .stops
            .get(page - 1)
            .ok_or_else(|| format!("requested page {page} exceeds {} page(s)", deck.stops.len()))?;
        let (scene, options) = prepare_animation(deck.animation, renderer)?;
        (scene, options, stop.at)
    } else {
        let (scene, options) = prepare_scene(prepared, renderer)?;
        let time = args
            .time
            .map_or_else(|| scene.animation().frame_time(args.frame), Ok)?;
        if !scene.animation().indefinite && time > scene.animation().duration {
            return Err(format!(
                "requested time {time}s exceeds animation duration {}s",
                scene.animation().duration
            ));
        }
        (scene, options, time)
    };
    let frame = renderer.render(&scene, time, &options)?;
    let output = args.output.as_ref().ok_or("missing output path")?;
    write_png(output, &frame.png)?;
    Ok(elapsed_micros(started))
}

fn render_pages(prepared: &Prepared, args: &Args) -> Result<Value, String> {
    let started = Instant::now();
    let output_dir = args.output.as_ref().ok_or("missing output directory")?;
    ensure(
        !output_dir.is_file(),
        "pages --output must be a directory path, not an existing file",
    )?;
    let deck = prepared
        .presentation()
        .map_err(|e| diagnostic(&e, args.json))?;
    std::fs::create_dir_all(output_dir).map_err(|e| {
        format!(
            "cannot create output directory {}: {e}",
            output_dir.display()
        )
    })?;
    let mut renderer = Renderer::default();
    let (scene, options) = prepare_animation(deck.animation, &mut renderer)?;
    let width = deck.stops.len().to_string().len().max(2);
    let mut rendered = Vec::with_capacity(deck.stops.len());
    for (index, stop) in deck.stops.iter().enumerate() {
        let page = index + 1;
        let frame = renderer.render(&scene, stop.at, &options)?;
        let path = output_dir.join(format!("page-{page:0width$}.png"));
        write_png(&path, &frame.png)?;
        rendered.push(json!({
            "page": page,
            "at": stop.at.to_string(),
            "output": path,
            "render_micros": frame.render_micros,
        }));
    }
    Ok(json!({
        "ok": true,
        "output": output_dir,
        "page_count": deck.stops.len(),
        "pages": rendered,
        "render_micros": elapsed_micros(started),
    }))
}

fn write_png(path: &Path, png: &[u8]) -> Result<(), String> {
    atomic_file(path, ".ebi-render-", "", |temp| {
        temp.write_all(png).map_err(|e| e.to_string())
    })
}

fn prepare_animation(
    animation: ebi_core::Animation,
    renderer: &mut Renderer,
) -> Result<(Scene, Options), String> {
    let scene = renderer.prepare(animation)?;
    let options = Options::for_animation(scene.animation());
    Ok((scene, options))
}

pub(crate) fn prepare_scene(
    prepared: &Prepared,
    renderer: &mut Renderer,
) -> Result<(Scene, Options), String> {
    prepare_animation(prepared.animation.clone(), renderer)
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
        (engine.limits, engine.available_duration) = (self.limits.clone(), self.duration);
        if matches!(
            self.command.as_str(),
            "render" | "pages" | "audio" | "video" | "profile"
        ) {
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
