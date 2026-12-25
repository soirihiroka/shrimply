//! Shared Slang-WGSL -> native `wgpu_ray_query` lowering helpers used by `ika-3d` and `ika-wgpu`.

/// Skip past a brace-delimited WGSL top-level item starting at `start`.
pub fn skip_braced_item(lines: &[&str], start: usize) -> usize {
    let mut depth: i32 = 0;
    let mut saw_open = false;
    let mut i = start;
    while i < lines.len() {
        for ch in lines[i].chars() {
            if ch == '{' {
                depth += 1;
                saw_open = true;
            } else if ch == '}' {
                depth -= 1;
            }
        }
        i += 1;
        if saw_open && depth == 0 {
            break;
        }
    }
    i
}

/// Extract parameter identifier names from a WGSL `fn name(a : T, b : U)` signature line.
pub fn extract_param_names(sig: &str) -> Vec<String> {
    let start = sig.find('(').expect("WGSL fn signature '('") + 1;
    let end = sig.rfind(')').expect("WGSL fn signature ')'");
    let mut names = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for ch in sig[start..end].chars() {
        match ch {
            '<' | '(' => {
                depth += 1;
                cur.push(ch);
            }
            '>' | ')' => {
                depth -= 1;
                cur.push(ch);
            }
            ',' if depth == 0 => {
                if let Some(name) = cur.split(':').next() {
                    names.push(name.trim().to_owned());
                }
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    if let Some(name) = cur.split(':').next() {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            names.push(trimmed.to_owned());
        }
    }
    names
}

/// Find the full Slang-mangled identifier starting with `prefix` inside a WGSL function body.
pub fn find_callee(body: &str, prefix: &str) -> String {
    let idx = body
        .find(prefix)
        .unwrap_or_else(|| panic!("expected callee prefix '{prefix}' in Slang WGSL body"));
    let rest = &body[idx..];
    let len = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    rest[..len].to_owned()
}

/// Replace a Slang-emitted `@binding(N) @group(0) var<storage, read> <name>` line with
/// `@binding(N) @group(0) var <tlas_var> : acceleration_structure;`.
pub fn replace_storage_with_tlas(line: &str, tlas_var: &str) -> String {
    let prefix = line
        .split("var<storage, read>")
        .next()
        .expect("WGSL storage binding attributes");
    format!("{prefix}var {tlas_var} : acceleration_structure;\n")
}

/// Inject `pub const WGSL_HW_RT` and a TLAS binding alias into a generated Rust binding module.
pub fn inject_hw_rt_module_consts(
    module_src: &mut String,
    hw_wgsl_filename: &str,
    tlas_binding_const: &str,
    source_binding_const: &str,
) {
    let extra = format!(
        "\n    pub const WGSL_HW_RT: &str = include_str!(concat!(env!(\"OUT_DIR\"), \"/{hw_wgsl_filename}\"));\n    pub const {tlas_binding_const}: u32 = {source_binding_const};\n"
    );
    let at = module_src
        .rfind('}')
        .expect("generated Slang module closing brace");
    module_src.insert_str(at, &extra);
}
