//! Syntax-only formatting and explicitly requested atomic source replacement.
use crate::{Args, atomic_file, diagnostic, read_path_bounded};
use ebi_lang::{Sources, formatter::format_source, is_source_extension};
use std::io::Write;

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
    let limit = args.limits.max_source_bytes;
    let bytes = read_path_bounded(&args.path, limit)?;
    if bytes.len() > limit {
        return Err(format!(
            "source exceeds the {limit}-byte formatting input limit"
        ));
    }
    let original = String::from_utf8(bytes).map_err(|e| format!("source must be UTF-8: {e}"))?;
    let source = args.path.to_str().ok_or("source path must be UTF-8")?;
    let formatted = format_source(source, &original, args.format, args.limits.max_parse_steps)
        .map_err(|e| diagnostic(&e, args.json))?;
    let changed = formatted != original;
    if args.write && changed {
        let target = args.path.canonicalize().map_err(|e| e.to_string())?;
        let metadata = std::fs::metadata(&target).map_err(|e| e.to_string())?;
        if !metadata.is_file() || metadata.permissions().readonly() {
            return Err("source is not a writable regular file".into());
        }
        atomic_file(&target, ".ebi-fmt-", "", |temp| {
            temp.write_all(formatted.as_bytes())
                .map_err(|e| e.to_string())?;
            temp.as_file()
                .set_permissions(metadata.permissions())
                .map_err(|e| e.to_string())?;
            temp.as_file().sync_all().map_err(|e| e.to_string())?;
            if read_path_bounded(&target, limit)? != original.as_bytes() {
                return Err(
                    "source changed while formatting; retry after the current edit is saved".into(),
                );
            }
            Ok(())
        })
        .map_err(|e| format!("cannot publish formatted source: {e}"))?;
    }
    let accepted = !args.format_check || !changed;
    if args.json {
        let mut result = serde_json::json!({
            "ok": accepted, "source": args.path, "changed": changed, "written": args.write && changed
        });
        if !args.format_check && !args.write {
            result["formatted"] = formatted.into();
        }
        println!("{result}");
    } else if args.format_check || args.write {
        let status = match (args.format_check, changed) {
            (true, true) => "Needs formatting",
            (false, false) => "Already formatted",
            _ => "Formatted",
        };
        println!("{status}: {}", args.path.display());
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
    let formatted = format_source(entry, original, args.format, args.limits.max_parse_steps)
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
