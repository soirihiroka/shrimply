//! Shared Slang-WGSL -> native `wgpu_ray_query` lowering helpers used by `ika-3d` and `ika-wgpu`.

/// Skip past a brace-delimited WGSL top-level item starting at `start`.
fn skip_braced_item(lines: &[&str], start: usize) -> usize {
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
fn extract_param_names(sig: &str) -> Vec<String> {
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
fn find_callee(body: &str, prefix: &str) -> String {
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
fn replace_storage_with_tlas(line: &str, tlas_var: &str) -> String {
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

pub fn lower_hw_ray_query_wgsl(wgsl: &str, scene: bool) -> String {
    let mut out = String::with_capacity(wgsl.len() + 2048);
    out.push_str("enable wgpu_ray_query;\n");

    let mut replaced_bvh = false;
    let mut replaced_hit = false;
    let mut replaced_shadow = false;
    let lines: Vec<&str> = wgsl.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if trimmed.contains("var<storage, read> bvh_nodes_0") {
            out.push_str(&replace_storage_with_tlas(line, "scene_acceleration_hw"));
            replaced_bvh = true;
            i += 1;
            continue;
        }
        if trimmed.contains("var<storage, read> bvh_triangles_0") {
            i += 1;
            continue;
        }
        if trimmed.starts_with("struct SoftwareRayQuery_")
            || trimmed.starts_with("fn SoftwareRayQuery_")
        {
            i = skip_braced_item(&lines, i);
            continue;
        }
        if trimmed.starts_with("fn trace_scene_hit_") {
            let end = skip_braced_item(&lines, i);
            replaced_hit = true;
            let accept_fn = find_callee(&lines[i..end].join("\n"), "scene_hit_accepted_");
            let params = extract_param_names(line);
            assert_eq!(params.len(), 8, "trace_scene_hit expects 8 parameters");
            let (ro, rd, t_min, t_max, hit_tri, hit_uv, hit_t, hit_instance) = (
                &params[0], &params[1], &params[2], &params[3], &params[4], &params[5], &params[6],
                &params[7],
            );
            let query = lower_closest_hit(
                &format!("{t_min}, {t_max}, {ro}, {rd}"),
                &accept_fn,
                "cand.instance_custom_data, ",
            );
            out.push_str(&format!(
                "{line}\n{{\n    (*{hit_tri}) = 0xFFFFFFFFu;\n    (*{hit_uv}) = vec2<f32>(0.0f);\n    (*{hit_t}) = {t_max};\n{query}\n    if (committed.kind != RAY_QUERY_INTERSECTION_TRIANGLE)\n    {{\n        return false;\n    }}\n    (*{hit_instance}) = committed.instance_custom_data;\n    (*{hit_tri}) = committed.primitive_index;\n    (*{hit_uv}) = committed.barycentrics;\n    (*{hit_t}) = committed.t;\n    return true;\n}}\n"
            ));
            i = end;
            continue;
        }
        if trimmed.starts_with("fn trace_surface_hit_") {
            replaced_hit = true;
            let end = skip_braced_item(&lines, i);
            let body = lines[i..end].join("\n");
            out.push_str(&lower_trace_surface_hit(line, &body));
            out.push('\n');
            i = end;
            continue;
        }
        if trimmed.starts_with("fn shadow_visibility_") {
            replaced_shadow = true;
            let end = skip_braced_item(&lines, i);
            let body = lines[i..end].join("\n");
            out.push_str(&lower_shadow_visibility(line, &body));
            out.push('\n');
            i = end;
            continue;
        }

        out.push_str(line);
        out.push('\n');
        i += 1;
    }

    assert!(
        replaced_hit && (scene || replaced_shadow),
        "missing Slang ray query function"
    );
    assert!(
        replaced_bvh,
        "failed to locate bvh_nodes_0 binding in Slang-compiled WGSL"
    );
    out
}

fn lower_closest_hit(ray: &str, accept_fn: &str, instance: &str) -> String {
    format!(
        "    var rq : ray_query;\n    rayQueryInitialize(&rq, scene_acceleration_hw, RayDesc(RAY_FLAG_SKIP_AABBS, 0xFFu, {ray}));\n    while (rayQueryProceed(&rq))\n    {{\n        let cand = rayQueryGetCandidateIntersection(&rq);\n        if (cand.kind == RAY_QUERY_INTERSECTION_TRIANGLE && {accept_fn}({instance}cand.primitive_index, cand.barycentrics))\n        {{\n            rayQueryConfirmIntersection(&rq);\n        }}\n    }}\n    let committed = rayQueryGetCommittedIntersection(&rq);"
    )
}

fn lower_trace_surface_hit(sig: &str, body: &str) -> String {
    let params = extract_param_names(sig);
    assert_eq!(params.len(), 3, "trace_surface_hit expects 3 parameters");
    let (ray_p, surface_p, dist_p) = (&params[0], &params[1], &params[2]);
    let init_fn = find_callee(body, "ComputeSurface_x24init_");
    let accept_fn = find_callee(body, "candidate_hit_accepted_");
    let load_fn = find_callee(body, "load_surface_");
    let query = lower_closest_hit(
        &format!("{ray_p}.TMin_0, {ray_p}.TMax_0, {ray_p}.Origin_0, {ray_p}.Direction_0"),
        &accept_fn,
        "cand.instance_custom_data, cand.geometry_index, ",
    );
    format!(
        "{sig}\n{{\n    let _zero = vec3<f32>(0.0f);\n    (*{surface_p}) = {init_fn}(_zero, _zero, vec4<f32>(0.0f), _zero, 0.0f, 0.0f, u32(0));\n{query}\n    if (committed.kind != RAY_QUERY_INTERSECTION_TRIANGLE)\n    {{\n        (*{dist_p}) = 1.0e+05f;\n        return false;\n    }}\n    (*{surface_p}) = {load_fn}(committed.instance_custom_data, committed.geometry_index, committed.primitive_index, committed.barycentrics);\n    (*{dist_p}) = committed.t;\n    return true;\n}}"
    )
}

fn lower_shadow_visibility(sig: &str, body: &str) -> String {
    let params = extract_param_names(sig);
    assert_eq!(params.len(), 4, "shadow_visibility expects 4 parameters");
    let (pos_p, norm_p, dir_p, max_p) = (&params[0], &params[1], &params[2], &params[3]);
    let make_ray_fn = find_callee(body, "make_shadow_ray_");
    let transmit_fn = find_callee(body, "surface_shadow_transmittance_");
    format!(
        "{sig}\n{{\n    let shadow_ray = {make_ray_fn}({pos_p}, {norm_p}, {dir_p}, {max_p});\n    var rq : ray_query;\n    rayQueryInitialize(&rq, scene_acceleration_hw, RayDesc(RAY_FLAG_FORCE_NO_OPAQUE | RAY_FLAG_SKIP_AABBS, 0xFFu, shadow_ray.TMin_0, shadow_ray.TMax_0, shadow_ray.Origin_0, shadow_ray.Direction_0));\n    var visibility : vec3<f32> = vec3<f32>(1.0f);\n    while (rayQueryProceed(&rq))\n    {{\n        let cand = rayQueryGetCandidateIntersection(&rq);\n        if (cand.kind != RAY_QUERY_INTERSECTION_TRIANGLE)\n        {{\n            continue;\n        }}\n        visibility = visibility * {transmit_fn}(cand.instance_custom_data, cand.geometry_index, cand.primitive_index, cand.barycentrics, {dir_p});\n        if (max(visibility.x, max(visibility.y, visibility.z)) <= 0.00100000004749745f)\n        {{\n            rayQueryConfirmIntersection(&rq);\n            rayQueryTerminate(&rq);\n            break;\n        }}\n    }}\n    let committed = rayQueryGetCommittedIntersection(&rq);\n    if (committed.kind != RAY_QUERY_INTERSECTION_NONE)\n    {{\n        visibility = vec3<f32>(0.0f);\n    }}\n    return visibility;\n}}"
    )
}
