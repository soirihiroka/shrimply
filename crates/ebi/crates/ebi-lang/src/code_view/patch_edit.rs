//! Apply every range edit through the same source/provenance and patch validator.
use super::*;

pub(super) fn apply(
    original: &ebi_core::code::Document,
    args: &imbl::OrdMap<String, Value>,
    owner: &str,
) -> Result<ebi_core::code::Document, String> {
    let bounds = selected_bytes(original, args, owner)?;
    let target = args.get("to").map(document).transpose()?;
    let replacement = args.get("code").map(Value::string).transpose()?;
    if target.is_some() == replacement.is_some() {
        return Err(
            "CodeRange.edit requires exactly one of code=String or src=\"source-or-patch\"".into(),
        );
    }
    if let Some(target) = &target
        && matches!(target.content, ebi_core::code::Content::Patch(_))
    {
        let changed = original.apply(target, args.get("file").map(Value::string).transpose()?)?;
        if let Some(bounds) = bounds {
            // Context lines may extend outside the selection; only actual edits
            // are fenced. Validate the entire patch before testing this contract.
            let prefix = &original.text[..bounds.start];
            let suffix = &original.text[bounds.end..];
            if changed.text.len() < prefix.len() + suffix.len()
                || !changed.text.starts_with(prefix)
                || !changed.text.ends_with(suffix)
            {
                return Err("patch changes text outside the selected CodeRange; select the affected range or apply the patch to the whole CodeView".into());
            }
        }
        return Ok(changed);
    }
    let replacement = replacement
        .or_else(|| target.as_ref().map(|target| target.text.as_ref()))
        .expect("validated edit source");
    replace(
        original,
        bounds.unwrap_or(0..original.text.len()),
        replacement,
    )
}

pub(super) fn selected_bytes(
    original: &ebi_core::code::Document,
    args: &imbl::OrdMap<String, Value>,
    owner: &str,
) -> Result<Option<std::ops::Range<usize>>, String> {
    args.get("range")
        .map(|value| {
            let selection = range(value)?;
            selection.validate_for(owner, original)?;
            selection.byte_range(&original.text)
        })
        .transpose()
}

pub(super) fn replace(
    original: &ebi_core::code::Document,
    bounds: std::ops::Range<usize>,
    replacement: &str,
) -> Result<ebi_core::code::Document, String> {
    if original.text[bounds.clone()] == *replacement {
        return Ok(original.clone());
    }
    let bytes = original.text.len() - bounds.len();
    if replacement.len() > ebi_core::code::MAX_CODE_BYTES - bytes {
        return Err("edited source exceeds the code byte budget".into());
    }
    let mut text = String::with_capacity(bytes + replacement.len());
    text.push_str(&original.text[..bounds.start]);
    text.push_str(replacement);
    text.push_str(&original.text[bounds.end..]);
    ebi_core::code::Document::source_shared(&original.path, text.into(), original.language)
}
