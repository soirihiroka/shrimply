//! Syntax-only formatting and explicitly requested atomic source replacement.
use crate::{Args, diagnostic, read_bounded};
use ebi_lang::{Sources, formatter::format_source, is_source_extension};
use std::{io::Write, path::Path};

pub(crate) fn run(args: &Args) -> Result<u8, String> {
    if args.write
        && !args
            .path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(is_source_extension)
    {
        return Err("--write only replaces .ebi source files".into());
    }
    let limits = args.limits();
    let bytes = if args.path == Path::new("-") {
        read_bounded(std::io::stdin().lock(), limits.max_source_bytes)
    } else {
        let file = std::fs::File::open(&args.path)
            .map_err(|e| format!("cannot open source {}: {e}", args.path.display()))?;
        read_bounded(file, limits.max_source_bytes)
    }
    .map_err(|e| e.to_string())?;
    if bytes.len() > limits.max_source_bytes {
        return Err(format!(
            "source exceeds the {}-byte formatting input limit",
            limits.max_source_bytes
        ));
    }
    let original = String::from_utf8(bytes).map_err(|e| format!("source must be UTF-8: {e}"))?;
    let source = args.path.to_str().ok_or("source path must be UTF-8")?;
    let formatted = format_source(
        source,
        &original,
        args.format_options(),
        limits.max_parse_steps,
    )
    .map_err(|e| diagnostic(&e, args.json))?;
    let changed = formatted != original;
    if args.write && changed {
        let target = args.path.canonicalize().map_err(|e| e.to_string())?;
        let metadata = std::fs::metadata(&target).map_err(|e| e.to_string())?;
        if !metadata.is_file() || metadata.permissions().readonly() {
            return Err("source is not a writable regular file".into());
        }
        let dir = target.parent().ok_or("source has no parent directory")?;
        let mut temp = tempfile::Builder::new()
            .prefix(".ebi-fmt-")
            .tempfile_in(dir)
            .map_err(|e| e.to_string())?;
        temp.write_all(formatted.as_bytes())
            .map_err(|e| e.to_string())?;
        temp.as_file()
            .set_permissions(metadata.permissions())
            .map_err(|e| e.to_string())?;
        temp.as_file().sync_all().map_err(|e| e.to_string())?;
        let current = read_bounded(
            std::fs::File::open(&target).map_err(|e| e.to_string())?,
            limits.max_source_bytes,
        )
        .map_err(|e| e.to_string())?;
        if current != original.as_bytes() {
            return Err(
                "source changed while formatting; retry after the current edit is saved".into(),
            );
        }
        temp.persist(&target)
            .map_err(|e| format!("cannot publish formatted source: {e}"))?;
    }
    let accepted = !args.format_check || !changed;
    if args.json {
        let mut result = serde_json::json!({"ok": accepted, "source": args.path, "changed": changed, "written": args.write && changed});
        if !args.format_check && !args.write {
            result["formatted"] = formatted.into();
        }
        println!("{result}");
    } else if args.format_check {
        println!(
            "{}: {}",
            if changed {
                "Needs formatting"
            } else {
                "Formatted"
            },
            args.path.display()
        );
    } else if args.write {
        println!(
            "{}: {}",
            if changed {
                "Formatted"
            } else {
                "Already formatted"
            },
            args.path.display()
        );
    } else {
        print!("{formatted}");
    }
    Ok(u8::from(!accepted))
}

pub(crate) fn check_lint(
    args: &Args,
    entry: &str,
    sources: &dyn Sources,
    lint: &mut ebi_lang::LintReport,
) -> Result<(), String> {
    let bytes = sources.read(entry)?;
    let original = std::str::from_utf8(&bytes).map_err(|e| format!("source must be UTF-8: {e}"))?;
    let formatted = format_source(
        entry,
        original,
        args.format_options(),
        args.limits().max_parse_steps,
    )
    .map_err(|e| diagnostic(&e, args.json))?;
    if formatted != original {
        lint.diagnostics.push(ebi_lang::LintDiagnostic {
            severity: ebi_lang::LintSeverity::Warning,
            code: "F101".into(),
            message: "source is not canonically formatted; run shrimply ebi fmt FILE --write (or --check to validate without writing)".into(),
            source: entry.into(),
            span: ebi_core::Span { line: 1, column: 1, ..Default::default() },
        });
    }
    Ok(())
}
