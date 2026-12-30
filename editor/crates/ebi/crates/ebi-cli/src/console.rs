use crate::{Args, diagnostic, read_path_bounded};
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

pub(crate) async fn run(args: &Args, entry: &str, mut sources: FileSources) -> Result<u8, String> {
    let mut engine = args.engine().with_result();
    if args.path.as_os_str() == "-" {
        let bytes = read_path_bounded(&args.path, engine.limits.max_source_bytes)?;
        sources = sources.with_entry(entry, bytes);
    }
    let prepared = sources
        .evaluate(|sources| engine.prepare_json(entry, sources, &args.sets))
        .await
        .map_err(|e| diagnostic(&e, args.json))?;
    if args.command == "bake" {
        let output = args.output.as_deref().ok_or("missing bake output")?;
        let bake = match output.extension().and_then(|s| s.to_str()) {
            Some(ext) if ext.eq_ignore_ascii_case("json") => ebi_data::bake,
            Some(ext) if ext.eq_ignore_ascii_case("vdb") => ebi_data::bake_vdb,
            _ => return Err("bake output must be a .json or .vdb file".into()),
        };
        crate::check_output(&prepared, args, output)?;
        let content = bake(&prepared.result, engine.limits.data)?;
        crate::atomic_file(output, ".ebi-bake-", "", |file| {
            file.write_all(&content).map_err(|e| e.to_string())
        })?;
        println!(
            "{}",
            serde_json::json!({"ok":true,"output":output,"bytes":content.len()})
        );
        return Ok(0);
    }
    let result = inspect(&prepared.result, engine.limits.data);
    if args.json {
        println!("{}", serde_json::json!({"ok": true, "result": result}));
    } else {
        println!("{}", Printable(&result));
    }
    Ok(0)
}

pub(crate) async fn repl() -> Result<u8, String> {
    const ENTRY: &str = "<repl>";
    let mut engine = Engine::default().with_repl();
    let files = FileSources::new(".")?;
    let (stdin, stdout) = (io::stdin(), io::stdout());
    let interactive = stdin.is_terminal()
        && stdout.is_terminal()
        && std::env::var_os("TERM").is_none_or(|t| t != "dumb");
    let (mut input, mut output) = (stdin.lock(), stdout.lock());
    let (mut editor, mut source, mut pending) =
        (terminal::Editor::default(), String::new(), String::new());
    let (mut incomplete, mut failed) = (None::<Diagnostic>, false);
    let limit = engine.limits.max_source_bytes;
    let line_io = |e: io::Error| format!("Ebi REPL: {e}");

    loop {
        let read = if interactive {
            let prompt = if pending.is_empty() { "> " } else { "... " };
            editor.read_line(&mut input, &mut output, prompt, |line, cursor| {
                let prefix = source.len() + pending.len();
                if prefix + line.len() >= limit {
                    return None;
                }
                let text = format!("{source}{pending}{line}");
                let mut c = expression_completion(
                    &text,
                    prefix + cursor,
                    std::iter::empty(),
                    false,
                    CompletionScope::Script,
                    None,
                    None,
                )?;
                c.replacement.start = c.replacement.start.checked_sub(prefix)?;
                c.replacement.end -= prefix;
                Some(c)
            })
        } else {
            let mut line = String::new();
            input
                .by_ref()
                .take(limit as u64 + 1)
                .read_line(&mut line)
                .map(|n| {
                    if n == 0 {
                        terminal::Input::Eof
                    } else {
                        line.truncate(line.trim_end_matches(['\r', '\n']).len());
                        terminal::Input::Line(line)
                    }
                })
        }
        .map_err(line_io)?;
        let line = match read {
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
        if source.len() + pending.len() + line.len() >= limit {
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
                            .strip_prefix("unterminated string; expected closing ")
                            .is_some_and(|r| r.starts_with("\"\"\"") || r.starts_with("'''"))) =>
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
                match sources
                    .evaluate(|sources| engine.prepare(ENTRY, sources, &BTreeMap::new()))
                    .await
                {
                    Ok(prepared) if !matches!(prepared.result, Value::Unit) => {
                        let result = inspect(&prepared.result, engine.limits.data);
                        writeln!(output, "{}", Printable(&result)).map_err(line_io)?;
                        output.flush().map_err(line_io)?;
                    }
                    Ok(_) => {}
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

fn write_joined<T>(
    f: &mut Formatter<'_>,
    items: &[T],
    sep: &str,
    mut write_item: impl FnMut(&mut Formatter<'_>, &T) -> fmt::Result,
) -> fmt::Result {
    for (i, item) in items.iter().enumerate() {
        if i != 0 {
            f.write_str(sep)?;
        }
        write_item(f, item)?;
    }
    Ok(())
}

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
                write_joined(f, entries, ", ", |f, (k, v)| {
                    write!(f, "{k:?}: {}", Printable(v))
                })?;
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
                write_joined(f, columns, "\t", |f, name| write!(f, "{name:?}"))?;
                writeln!(f)?;
                write_joined(f, rows, "\n", |f, row| {
                    write_joined(f, row, "\t", |f, cell| write!(f, "{}", Printable(cell)))
                })?;
                if *truncated {
                    f.write_str("\n…")?;
                }
                Ok(())
            }
        }
    }
}
