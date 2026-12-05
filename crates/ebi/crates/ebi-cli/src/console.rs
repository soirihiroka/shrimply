use crate::{Args, diagnostic, progress_observer};
use ebi_core::{Diagnostic, Value};
use ebi_data::inspect::{Node, inspect};
use ebi_lang::{
    Engine, FileSources,
    editing::{CompletionScope, expression_completion},
    parser,
};
use std::{
    collections::BTreeMap,
    fmt::{self, Display, Formatter},
    io::{self, BufRead, IsTerminal, Read, Write},
};

mod terminal;

pub(crate) fn run(args: &Args, entry: &str, mut sources: FileSources) -> Result<u8, String> {
    let mut engine = Engine::new(args.viewport()).with_result();
    args.configure(&mut engine);
    engine.set_progress_observer(progress_observer(args.progress));
    if args.path.as_os_str() == "-" {
        let mut bytes = Vec::new();
        io::stdin()
            .take(engine.limits.max_source_bytes as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("cannot read Ebi source from stdin: {error}"))?;
        sources = sources.with_entry(entry, bytes);
    }
    let prepared = engine
        .prepare_json(entry, &sources, &args.sets)
        .map_err(|error| diagnostic(&error, args.json))?;
    let result = inspect(&prepared.result, engine.limits.data);
    if args.json {
        println!("{}", serde_json::json!({"ok": true, "result": result}));
    } else {
        println!("{}", Printable(&result));
    }
    Ok(0)
}

pub(crate) fn repl() -> Result<u8, String> {
    const ENTRY: &str = "<repl>";
    let mut engine = Engine::default().with_repl();
    let files = FileSources::new(".")?;
    let stdin = io::stdin();
    let stdout = io::stdout();
    let interactive = stdin.is_terminal()
        && stdout.is_terminal()
        && std::env::var_os("TERM").is_none_or(|term| term != "dumb");
    let mut input = stdin.lock();
    let mut output = stdout.lock();
    let mut editor = terminal::Editor::default();
    let mut source = String::new();
    let mut pending = String::new();
    let mut incomplete: Option<Diagnostic> = None;
    let mut failed = false;
    let source_limit = engine.limits.max_source_bytes;
    let line_io = |error: io::Error| format!("Ebi REPL: {error}");

    loop {
        let line = if interactive {
            let prompt = if pending.is_empty() { "> " } else { "... " };
            editor.read_line(&mut input, &mut output, prompt, |line, cursor| {
                let prefix_len = source.len() + pending.len();
                if prefix_len + line.len() >= source_limit {
                    return None;
                }
                let text = format!("{source}{pending}{line}");
                let mut completion = expression_completion(
                    &text,
                    prefix_len + cursor,
                    std::iter::empty(),
                    false,
                    CompletionScope::Script,
                    None,
                )?;
                completion.replacement.start =
                    completion.replacement.start.checked_sub(prefix_len)?;
                completion.replacement.end -= prefix_len;
                Some(completion)
            })
        } else {
            let mut line = String::new();
            input
                .by_ref()
                .take(source_limit as u64 + 1)
                .read_line(&mut line)
                .map(|bytes| {
                    if bytes == 0 {
                        terminal::Input::Eof
                    } else {
                        line.truncate(line.trim_end_matches(['\r', '\n']).len());
                        terminal::Input::Line(line)
                    }
                })
        }
        .map_err(line_io)?;
        let line = match line {
            terminal::Input::Line(line) => line,
            terminal::Input::Eof => {
                if let Some(error) = incomplete {
                    eprintln!("{error}");
                    failed = true;
                }
                break;
            }
            terminal::Input::Interrupted => {
                pending.clear();
                incomplete = None;
                continue;
            }
        };
        if pending.is_empty() {
            match line.trim() {
                ".exit" => break,
                ".reset" => {
                    engine.clear_cache();
                    source.clear();
                    continue;
                }
                "" => continue,
                _ => {}
            }
        }

        if source.len() + pending.len() + line.len() >= source_limit {
            eprintln!("{ENTRY}: source byte limit exceeded; use .reset to clear the session");
            pending.clear();
            incomplete = None;
            failed = true;
            if !interactive {
                break;
            }
            continue;
        }
        pending.push_str(&line);
        match parser::parse(ENTRY, &pending, engine.limits.max_parse_steps) {
            Err(error)
                if error.code == "S002"
                    && (error.span.start == pending.len()
                        || error
                            .message
                            .starts_with("unterminated string; expected closing \"\"\"")
                        || error
                            .message
                            .starts_with("unterminated string; expected closing '''")) =>
            {
                incomplete = Some(error);
                pending.push('\n');
                continue;
            }
            Err(error) => {
                eprintln!("{error}");
                failed = true;
            }
            Ok(module) if !module.statements.is_empty() => {
                pending.push('\n');
                let previous = source.len();
                source.push_str(&pending);
                let sources = files.clone().with_entry(ENTRY, source.as_bytes().to_vec());
                match engine.prepare(ENTRY, &sources, &BTreeMap::new()) {
                    Ok(prepared) => {
                        if !matches!(prepared.result, Value::Unit) {
                            let result = inspect(&prepared.result, engine.limits.data);
                            writeln!(output, "{}", Printable(&result)).map_err(line_io)?;
                            output.flush().map_err(line_io)?;
                        }
                    }
                    Err(error) => {
                        source.truncate(previous);
                        eprintln!("{error}");
                        failed = true;
                    }
                }
            }
            Ok(_) => {}
        }
        pending.clear();
        incomplete = None;
    }
    Ok(u8::from(failed && !interactive))
}

struct Printable<'a>(&'a Node);

impl Display for Printable<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.0 {
            Node::Scalar { text, tone } => {
                if *tone == "string" || text.chars().any(char::is_control) {
                    write!(f, "{text:?}")
                } else {
                    f.write_str(text)
                }
            }
            Node::Tree {
                label,
                entries,
                omitted,
            } => {
                write!(f, "{label} {{")?;
                for (index, (key, value)) in entries.iter().enumerate() {
                    if index != 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{key:?}: {}", Printable(value))?;
                }
                if *omitted != 0 {
                    write!(f, ", … {omitted} more")?;
                }
                f.write_str("}")
            }
            Node::Table {
                columns,
                rows,
                truncated,
            } => {
                writeln!(
                    f,
                    "{}",
                    columns
                        .iter()
                        .map(|name| format!("{name:?}"))
                        .collect::<Vec<_>>()
                        .join("\t")
                )?;
                for (index, row) in rows.iter().enumerate() {
                    if index != 0 {
                        writeln!(f)?;
                    }
                    for (column, cell) in row.iter().enumerate() {
                        if column != 0 {
                            f.write_str("\t")?;
                        }
                        write!(f, "{}", Printable(cell))?;
                    }
                }
                if *truncated {
                    f.write_str("\n…")?;
                }
                Ok(())
            }
        }
    }
}
