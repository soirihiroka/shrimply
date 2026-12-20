use crate::catalog::{self, CLIP_ENV, PROJECT_ENV};
use crate::{err_str, render, search};
use clap::ArgMatches;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use shrimply_editing_api::{bridge::Bridge, commands, preview, protocol::*};
use shrimply_editing_runtime::attached::{self, OpenError};
use shrimply_project_document::project;
use shrimply_project_service::{ProjectLink, SharedWorkspace, catalog as projects, local};
use std::{
    ffi::{OsStr, OsString},
    fmt::Display,
    io::{IsTerminal, Read, Write},
    path::{Path, PathBuf},
};

const PROJECT_REQUIRED: &str =
    "invalid arguments: select a project with --project or set SHRIMPLY_PROJECT";

fn invalid(error: impl Display) -> String {
    format!("invalid arguments: {error}")
}

fn validate_raw(def: &commands::Command, args: Value) -> Result<Value, String> {
    (def.validate)(args).map_err(invalid)
}

fn validated<T: DeserializeOwned>(def: &commands::Command, args: Value) -> Result<T, String> {
    serde_json::from_value(validate_raw(def, args)?).map_err(invalid)
}

fn resolve_target(path: &Path) -> Result<(Option<SharedWorkspace>, String), String> {
    let shared = SharedWorkspace::open(path)?;
    let target = shared
        .as_ref()
        .map(|w| w.link().argument())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    Ok((shared, target))
}

fn unique_address<T: Serialize>(candidates: &[T], kind: &str, show: bool) -> Result<Value, String> {
    if candidates.len() != 1 {
        return Err(if show {
            format!(
                "{kind} ID resolved to {} presentations; provide a concrete address: {}",
                candidates.len(),
                serde_json::to_string(candidates).map_err(err_str)?
            )
        } else {
            format!(
                "{kind} ID resolved to {} presentations; provide a complete address",
                candidates.len()
            )
        });
    }
    serde_json::to_value(&candidates[0]).map_err(err_str)
}

pub fn run(arguments: Vec<OsString>) -> u8 {
    let matches = match catalog::cli().try_get_matches_from(arguments) {
        Ok(m) => m,
        Err(e)
            if matches!(
                e.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            ) =>
        {
            print!("{e}");
            return 0;
        }
        Err(e) => {
            output(&failure(
                "invalid_arguments",
                &e.to_string(),
                "Use shrimply cli search to discover commands, then inspect --help or schema.",
            ));
            return 2;
        }
    };
    let (path, leaf) = leaf(&matches);
    if path == "ebi lsp" {
        if matches.get_flag("dry-run") || matches.get_one::<String>("if-revision").is_some() {
            eprintln!("ebi lsp does not accept --dry-run or --if-revision");
            return 2;
        }
        return match project_target(matches.get_one::<String>("project").map(String::as_str)) {
            Ok(project) => crate::lsp::run(project),
            Err(e) => {
                eprintln!("shrimply ebi lsp: {e}");
                2
            }
        };
    }
    if let Some(tool) = path.strip_prefix("ebi ")
        && ebi_cli::COMMANDS.iter().any(|c| c.name == tool)
    {
        if matches.get_flag("dry-run")
            && ebi_cli::schema(tool).is_ok_and(|s| s["read_only"] == false)
        {
            output(&failure(
                "invalid_arguments",
                "--dry-run does not run Ebi commands that may write files",
                "Use ebi lint, check, or fmt --check to validate without writing.",
            ));
            return 2;
        }
        let args = std::iter::once(OsString::from(tool))
            .chain(
                leaf.get_many::<OsString>("arguments")
                    .into_iter()
                    .flatten()
                    .cloned(),
            )
            .collect();
        return crate::run_ebi(args);
    }
    match execute(&path, leaf, &matches) {
        Ok(value) => {
            output(&value);
            0
        }
        Err(error) => {
            let is_invalid = error.starts_with("invalid arguments:");
            let code = if is_invalid {
                "invalid_arguments"
            } else if error.contains("revision conflict") {
                "revision_conflict"
            } else {
                "execution_failed"
            };
            output(&failure(
                code,
                &error,
                "Inspect the command schema and current project state before retrying.",
            ));
            if is_invalid { 2 } else { 1 }
        }
    }
}

fn leaf(matches: &ArgMatches) -> (String, &ArgMatches) {
    let (mut current, mut parts) = (matches, Vec::new());
    while let Some((name, child)) = current.subcommand() {
        parts.push(name);
        current = child;
    }
    (parts.join(" "), current)
}

fn project_target(explicit: Option<&str>) -> Result<Option<PathBuf>, String> {
    use shrimply_project_service::project_argument;
    if let Some(target) = explicit {
        return project_argument(OsStr::new(target)).map(Some);
    }
    std::env::var_os(PROJECT_ENV)
        .filter(|t| !t.is_empty())
        .as_deref()
        .map(project_argument)
        .transpose()
        .map_err(|e| invalid(format!("{PROJECT_ENV}: {e}")))
}

fn command_schema(def: &commands::Command) -> Value {
    json!({"command":format!("shrimply {}",def.path),"summary":def.summary,"read_only":def.read_only,"request":(def.schema)(),"inputs":"Named flags or --body JSON, @file, @-; complex fields accept JSON or @file","times":"Zero-based integer frames; exact numerator/denominator for frame rates"})
}

fn execute(path: &str, leaf: &ArgMatches, root: &ArgMatches) -> Result<Value, String> {
    if path == "cli search" {
        return Ok(search::search(
            leaf.get_one::<String>("query").expect("query"),
        ));
    }
    if path == "schema" {
        let target = leaf
            .get_many::<String>("command")
            .expect("command")
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        if target == "ebi lsp" {
            return Ok(crate::lsp::schema());
        }
        if let Some(cmd) = target.strip_prefix("ebi ")
            && ebi_cli::COMMANDS.iter().any(|t| t.name == cmd)
        {
            return ebi_cli::schema(cmd);
        }
        if target == "ebi" {
            let mut schemas = ebi_cli::COMMANDS
                .iter()
                .map(|c| ebi_cli::schema(c.name))
                .collect::<Result<Vec<_>, _>>()?;
            schemas.push(crate::lsp::schema());
            schemas.extend(
                commands::COMMANDS
                    .iter()
                    .filter(|d| d.path.starts_with("ebi "))
                    .map(command_schema),
            );
            return Ok(json!({"commands":schemas}));
        }
        return Ok(command_schema(commands::get(&target)?));
    }
    let positional = leaf
        .try_get_one::<String>("render_project_path")
        .ok()
        .flatten();
    if positional.is_some() && root.get_one::<String>("project").is_some() {
        return Err(invalid(
            "specify the project once, positionally or with --project",
        ));
    }
    let explicit_project = root
        .get_one::<String>("project")
        .or(positional)
        .map(String::as_str);
    let def = commands::get(path)?;
    let dry_run = root.get_flag("dry-run");
    let force_version = root.get_flag("force-version");
    let if_revision = root.get_one::<String>("if-revision").cloned();
    let mut args = arguments(leaf, def)?;

    match def.name {
        "project_serve" => {
            validate_raw(def, args)?;
            let path = project_target(explicit_project)?.ok_or(PROJECT_REQUIRED)?;
            if dry_run {
                attached::load_saved_snapshot(&path)?;
                return Ok(
                    json!({"success":true,"project":path,"dry_run":true,"planned":{"serve":"headless"}}),
                );
            }
            shrimply_process_reporting::diagnostics::init();
            shrimply_editing_runtime::serve(&path)?;
            return Ok(json!({"success":true,"project":path,"closed":true}));
        }
        "list_projects" | "list_sessions" => {
            if explicit_project.is_some() || if_revision.is_some() {
                return Err(invalid(
                    "discovery does not take --project or --if-revision",
                ));
            }
            return Ok(
                json!({"success":true,"command":format!("shrimply {}",def.path),"result":discover_projects(def,args)?}),
            );
        }
        "project_login" => {
            let req: ProjectLoginRequest = serde_json::from_value(args).map_err(invalid)?;
            let server = if dry_run {
                shrimply_project_service::ProjectClient::normalize_sign_in_address(&req.server)?
            } else {
                let password =
                    match std::env::var("SHRIMPLY_PROJECT_SERVER_PASSWORD") {
                        Ok(pw) => pw,
                        Err(_) if !std::io::stdin().is_terminal() => {
                            let mut pw = String::new();
                            std::io::stdin().read_line(&mut pw).map_err(err_str)?;
                            pw.trim_end_matches(['\r', '\n']).to_owned()
                        }
                        Err(_) => return Err(
                            "Read the password from a pipe or set SHRIMPLY_PROJECT_SERVER_PASSWORD"
                                .into(),
                        ),
                    };
                let server = shrimply_project_service::ProjectClient::sign_in(
                    &req.server,
                    &req.username,
                    &password,
                )?;
                let prefs = shrimply_preferences_core::open_with_defaults();
                shrimply_project_service::update_server(&prefs, None, Some(&server))?;
                server
            };
            return Ok(json!({"success":true,"server":server,"dry_run":dry_run}));
        }
        "get_version" => {
            validate_raw(def, args)?;
            let (mut editor, mut editor_error) = (None, None);
            if let Some(path) = project_target(explicit_project)? {
                match Bridge::connect_or_launch(&path).and_then(Bridge::version) {
                    Ok(v) => editor = Some(v),
                    Err(e) => editor_error = Some(e.to_string()),
                }
            }
            return Ok(
                json!({"cli":BuildVersion::current(),"editor":editor,"editor_error":editor_error}),
            );
        }
        "create_project" => {
            let req: CreateProjectRequest = validated(def, args)?;
            let mut doc = project::Project {
                caption_tracks: vec![Default::default()],
                video_tracks: vec![Default::default()],
                audio_tracks: vec![Default::default()],
                ..Default::default()
            };
            shrimply_editing_api::extra::settings(
                &mut doc,
                &ProjectSettingsRequest {
                    name: req.name,
                    width: req.width,
                    height: req.height,
                    fps: req.fps,
                },
            )?;
            let (doc, location) = if let Some(server) = req.server {
                if dry_run {
                    return Ok(
                        json!({"success":true,"dry_run":true,"planned":{"create":doc,"server":server}}),
                    );
                }
                let (ws, ver) = SharedWorkspace::create(&server, &doc)?;
                let link = ws.link();
                (
                    std::sync::Arc::unwrap_or_clone(ver.project),
                    json!({"kind":"remote","server":link.server,"id":link.target.project_id,"target":link.argument()}),
                )
            } else {
                let path = project_target(explicit_project.or(req.project_path.as_deref()))?
                    .ok_or(PROJECT_REQUIRED)?;
                if !project::is_database_file(&path) || SharedWorkspace::open(&path)?.is_some() {
                    return Err("new local projects require a new .shrimplydb path".into());
                }
                if path.try_exists().map_err(err_str)? {
                    return Err("project already exists; creation never overwrites a file".into());
                }
                if dry_run {
                    return Ok(
                        json!({"success":true,"project":path,"dry_run":true,"planned":{"create":doc}}),
                    );
                }
                local::create(&path, &doc)?;
                if let Err(e) = projects::register(&path, &doc) {
                    eprintln!("Could not register project: {e}");
                }
                (doc, json!({"kind":"local","path":path}))
            };
            return Ok(
                json!({"success":true,"command":format!("shrimply {}",def.path),"result":{"created":true,"location":location,"content_revision":preview::revision(&doc)?}}),
            );
        }
        "connect_project" => {
            let req: ConnectProjectRequest = validated(def, args)?;
            let path = match (req.server, req.remote_project_id) {
                (Some(server), Some(id)) => {
                    ProjectLink::new(&server, id.parse::<uuid::Uuid>().map_err(err_str)?)?
                        .default_branch()?
                        .session_path()
                }
                (None, None) => project_target(explicit_project.or(req.project_path.as_deref()))?
                    .ok_or(PROJECT_REQUIRED)?,
                _ => {
                    return Err(invalid(
                        "--server and --remote-project-id must be used together",
                    ));
                }
            };
            let path = if project::is_snapshot_path(&path)
                && SharedWorkspace::open(&path)?.is_none()
            {
                let doc = project::load_project_snapshot(&path)?;
                let destination = match req.destination {
                    Some(dest) => std::path::absolute(dest).map_err(err_str)?,
                    None => local::suggest_destination(&path)?,
                };
                if !project::is_database_file(&destination)
                    || destination.try_exists().map_err(err_str)?
                {
                    return Err("Choose a new .shrimplydb destination".into());
                }
                if dry_run {
                    return Ok(
                        json!({"success":true,"project":destination,"dry_run":true,"planned":{"import":path}}),
                    );
                }
                local::create(&destination, &doc)?;
                local::session_path(&destination)?
            } else {
                if req.destination.is_some() {
                    return Err("--destination applies to .shrimp imports only".into());
                }
                path
            };
            let (shared, target) = resolve_target(&path)?;
            if dry_run {
                attached::load_saved_snapshot(&path)?;
                return Ok(
                    json!({"success":true,"project":target,"dry_run":true,"planned":{"open":if shared.is_some(){"shared"}else{"headless"}}}),
                );
            }
            if !project::database_path(&path).unwrap_or(&path).is_file() && shared.is_none() {
                return Err("project does not exist".into());
            }
            let mode = open_bridge(&path, force_version)?
                .handshake(None)
                .map_err(err_str)?;
            return Ok(
                json!({"success":true,"project":target,"result":{"mode":mode,"ready":true,"opened":true}}),
            );
        }
        _ => {}
    }

    let path = project::normalized_project_path(
        &project_target(
            explicit_project.or_else(|| args.get("project_path").and_then(Value::as_str)),
        )?
        .ok_or(PROJECT_REQUIRED)?,
    );
    if project::is_snapshot_path(&path) && SharedWorkspace::open(&path)?.is_none() {
        return Err("Import this snapshot with project open --destination FILE.shrimplydb and use the returned project target.".into());
    }
    match def.name {
        "export_snapshot" => {
            let req: ExportSnapshotRequest = validated(def, args)?;
            let destination = std::path::absolute(req.destination).map_err(err_str)?;
            if !project::is_snapshot_path(&destination)
                || destination.try_exists().map_err(err_str)?
            {
                return Err("Choose a new .shrimp snapshot file".into());
            }
            let snapshot = if dry_run {
                attached::load_saved_snapshot(&path)?
            } else {
                attached::load_snapshot(&path, open_bridge(&path, force_version)?)?
            };
            if if_revision
                .is_some_and(|expected| preview::revision(&snapshot).as_ref() != Ok(&expected))
            {
                return Err("revision conflict: project changed".into());
            }
            if !dry_run {
                project::create_new_project_file(&destination, &snapshot)?;
            }
            return Ok(
                json!({"success":true,"project":path,"dry_run":dry_run,"result":{"destination":destination}}),
            );
        }
        "render_project" => {
            return render::execute(
                path,
                validated(def, args)?,
                dry_run,
                force_version,
                if_revision,
            );
        }
        "player_benchmark" => {
            return render::benchmark(
                &path,
                serde_json::from_value(args).map_err(invalid)?,
                dry_run,
                if_revision.as_deref(),
            );
        }
        _ => {}
    }

    normalize_media_paths(def.name, &mut args)?;
    resolve_addresses(leaf, def, &path, &mut args, force_version)?;
    args = validate_raw(def, args)?;
    let closing = def.name == "project_close" && !dry_run;
    if closing && project::project_lock_owner(&path)?.is_none() {
        return Ok(
            json!({"success":true,"project":path,"result":{"closed":true,"already_closed":true}}),
        );
    }
    let call = ApiCall {
        name: def.name.into(),
        arguments: args,
        dry_run,
        if_revision,
    };
    let bridge = if closing || def.name == "player_performance" {
        Bridge::connect(&path).map_err(err_str)?
    } else {
        open_bridge(&path, force_version)?
    };
    let mut result = if closing {
        bridge.close(call.if_revision)
    } else {
        bridge.request(BridgeCommand::Execute(call))
    }
    .map_err(err_str)?;
    if def.name == "view_frame"
        && !dry_run
        && let Some(out) = leaf.get_one::<String>("output")
    {
        use base64::Engine as _;
        let png = result
            .get("png")
            .and_then(Value::as_str)
            .ok_or("frame renderer did not return PNG data")?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(png)
            .map_err(err_str)?;
        write_image(&path, Path::new(out), &bytes)?;
        result
            .as_object_mut()
            .expect("frame response object")
            .remove("png");
        result["output"] = json!(out);
    }
    Ok(
        json!({"success":true,"command":format!("shrimply {}",def.path),"project":path,"result":result}),
    )
}

fn discover_projects(def: &commands::Command, args: Value) -> Result<Value, String> {
    if def.name == "list_projects" {
        let req: ListProjectsRequest = serde_json::from_value(args).map_err(invalid)?;
        let catalog = match req.server {
            Some(server) => projects::list_server(&server)?,
            None => projects::list()?,
        };
        let list: Vec<_> = catalog
            .projects
            .into_iter()
            .filter(projects::search(req.query.as_deref().unwrap_or_default()))
            .map(|e| {
                let target = e.remote.as_ref().map(ProjectLink::argument).or_else(|| e.path.map(|p| p.to_string_lossy().into_owned()));
                json!({"name":e.name,"tags":e.tags,"target":target,"remote":e.remote,"opened_at":e.opened_at})
            })
            .collect();
        return Ok(json!({"projects":list,"servers":catalog.servers}));
    }
    validate_raw(def, args)?;
    let sessions = shrimply_editing_api::bridge::active_sessions()?
        .into_iter()
        .map(|s| {
            let (ws, target) = resolve_target(&s.project_path)?;
            let remote = ws.as_ref().map(SharedWorkspace::link);
            Ok(json!({"name":s.project_name,"target":target,"remote":remote,"mode":s.mode}))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(json!({"sessions":sessions}))
}

fn arguments(matches: &ArgMatches, def: &commands::Command) -> Result<Value, String> {
    let schema = (def.schema)();
    let body = matches.get_one::<String>("body");
    let mut result = serde_json::Map::new();
    for (name, property) in catalog::schema_properties(schema.as_value()) {
        if name != "project_path"
            && let Some(value) = matches.get_one::<String>(name)
        {
            if body.is_some() {
                return Err(invalid("--body conflicts with individual operation flags"));
            }
            result.insert(
                name.clone(),
                parse_argument(
                    name,
                    value,
                    catalog::property_type(property, schema.as_value()),
                )?,
            );
        }
    }
    if let Some(body) = body {
        let value = read_json(body)?;
        if !value.is_object() {
            return Err(invalid("--body must be a JSON object"));
        }
        Ok(value)
    } else {
        Ok(Value::Object(result))
    }
}

fn parse_argument(name: &str, value: &str, property: &Value) -> Result<Value, String> {
    if name == "fps" && !value.starts_with(['@', '{']) {
        let rate: panko_core::Fraction = value
            .parse()
            .map_err(|_| invalid("fps must be an exact ratio, integer, or decimal"))?;
        if !rate.is_finite()
            || rate <= panko_core::Fraction::from(0_u8)
            || rate.numer().is_none_or(|v| i64::try_from(*v).is_err())
            || rate.denom().is_none_or(|v| i64::try_from(*v).is_err())
        {
            return Err(invalid(
                "fps must be a positive finite ratio with signed 64-bit numerator and denominator",
            ));
        }
        return Ok(
            json!({"numerator":project::fraction_numerator(rate),"denominator":project::fraction_denominator(rate)}),
        );
    }
    if catalog::has_type(property, "string") {
        return Ok(Value::String(value.into()));
    }
    read_json(value).map_err(|e| format!("invalid arguments for --{}: {e}", name.replace('_', "-")))
}

fn read_json(value: &str) -> Result<Value, String> {
    let source = if value == "@-" {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s).map_err(err_str)?;
        s
    } else if let Some(path) = value.strip_prefix('@') {
        std::fs::read_to_string(path).map_err(err_str)?
    } else {
        value.into()
    };
    serde_json::from_str(&source).map_err(err_str)
}

fn normalize_local_path(value: &mut Value) -> Result<(), String> {
    if let Some(path) = value.as_str() {
        *value = json!(std::path::absolute(path).map_err(err_str)?);
    }
    Ok(())
}

fn normalize_field(obj: &mut Value, key: &str) -> Result<(), String> {
    obj.get_mut(key).map_or(Ok(()), normalize_local_path)
}

fn normalize_media_paths(name: &str, args: &mut Value) -> Result<(), String> {
    match name {
        "insert_files" | "replace_clip_source" => {
            if name == "insert_files" {
                for f in args
                    .get_mut("files")
                    .and_then(Value::as_array_mut)
                    .into_iter()
                    .flatten()
                {
                    normalize_field(f, "source")?;
                }
            } else {
                normalize_field(args, "source")?;
            }
            normalize_field(args, "copy_root")?;
        }
        "add_media_bin_files" => {
            for s in args
                .get_mut("sources")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                normalize_local_path(s)?;
            }
        }
        "run_edit_script" => {
            for op in args
                .get_mut("operations")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                if let Some(t) = op.get("type").and_then(Value::as_str).map(str::to_owned)
                    && matches!(
                        t.as_str(),
                        "insert_files" | "replace_clip_source" | "add_media_bin_files"
                    )
                {
                    normalize_media_paths(&t, &mut op["args"])?;
                }
            }
        }
        "generate_tts" => {
            for v in args
                .get_mut("inputs")
                .and_then(Value::as_object_mut)
                .into_iter()
                .flat_map(|m| m.values_mut())
            {
                if v.get("kind").and_then(Value::as_str) == Some("audio") {
                    normalize_field(v, "path")?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn resolve_addresses(
    matches: &ArgMatches,
    def: &commands::Command,
    path: &Path,
    args: &mut Value,
    force_version: bool,
) -> Result<(), String> {
    let schema = (def.schema)();
    let props = catalog::schema_properties(schema.as_value());
    if !props.contains_key("address") && !props.contains_key("addresses") {
        return Ok(());
    }
    let item_id = matches.try_get_one::<String>("item_id").ok().flatten();
    let track_id = matches.try_get_one::<String>("track_id").ok().flatten();
    if item_id.is_none() && props.contains_key("track_id") {
        return Ok(());
    }
    let has_selector = item_id.is_some() || track_id.is_some();
    if has_selector && matches.get_one::<String>("body").is_some() {
        return Err(invalid("--body conflicts with ID selector flags"));
    }
    let has_address = args.get("address").is_some() || args.get("addresses").is_some();
    if has_selector && has_address {
        return Err(invalid("ID selectors conflict with a complete address"));
    }
    let default_clip = if !has_selector
        && !has_address
        && args.get("item_id").is_none()
        && args.get("track_id").is_none()
        && catalog::accepts_clip_default(schema.as_value())
    {
        std::env::var_os(CLIP_ENV)
            .filter(|id| !id.is_empty())
            .map(|id| {
                id.to_str()
                    .and_then(|s| s.parse::<uuid::Uuid>().ok())
                    .ok_or_else(|| invalid(format!("{CLIP_ENV} must be a clip UUID")))
            })
            .transpose()?
    } else {
        None
    };
    if !has_selector && default_clip.is_none() {
        return Ok(());
    }
    if props.contains_key("item_id") && !props.contains_key("addresses") {
        if let Some(id) = default_clip {
            args["item_id"] = json!(id);
        }
        return Ok(());
    }
    let parse_uuid = |s: Option<&String>| {
        s.map(|v| v.parse::<uuid::Uuid>())
            .transpose()
            .map_err(err_str)
    };
    let (item_id, track_id) = (parse_uuid(item_id)?.or(default_clip), parse_uuid(track_id)?);
    let snapshot: LiveSnapshot = serde_json::from_value(
        open_bridge(path, force_version)?
            .request(BridgeCommand::Snapshot)
            .map_err(err_str)?,
    )
    .map_err(err_str)?;
    let address = if let Some(item_id) = item_id {
        let candidates: Vec<_> = shrimply_editing_api::query::all_clips(&snapshot)?
            .clips
            .into_iter()
            .filter(|c| {
                c.address.item_id() == item_id
                    && track_id.is_none_or(|id| c.address.track_id() == id)
            })
            .map(|c| c.address)
            .collect();
        unique_address(&candidates, "item", true)?
    } else {
        let id = track_id.expect("one ID selector exists");
        let candidates: Vec<_> = shrimply_editing_api::query::list_scopes(&snapshot)?
            .scopes
            .into_iter()
            .flat_map(|s| s.tracks)
            .filter(|t| t.address.track_id() == id)
            .map(|t| t.address)
            .collect();
        unique_address(&candidates, "track", false)?
    };
    let object = args
        .as_object_mut()
        .ok_or("operation arguments must be an object")?;
    for key in ["item_id", "track_id"] {
        if !props.contains_key(key) {
            object.remove(key);
        }
    }
    let (k, v) = if props.contains_key("addresses") {
        ("addresses", json!([address]))
    } else {
        ("address", address)
    };
    object.insert(k.into(), v);
    Ok(())
}

pub(crate) fn open_bridge(path: &Path, force: bool) -> Result<Bridge, String> {
    if force {
        return Bridge::connect_or_launch(path).map_err(err_str);
    }
    attached::connect_project(path, &[]).map_err(|e| match e {
        OpenError::Version(p) if p.can_open_anyway() => {
            format!("{p}\nUse --force-version to try this operation anyway.")
        }
        OpenError::Version(p) => p.to_string(),
        OpenError::Failed(e) => e,
    })
}

fn write_image(project: &Path, output: &Path, bytes: &[u8]) -> Result<(), String> {
    let output = std::path::absolute(output).map_err(err_str)?;
    if output == project {
        return Err("image output cannot replace the project".into());
    }
    let mut file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&output)
        .map_err(err_str)?;
    if let Err(error) = file.write_all(bytes) {
        let _ = std::fs::remove_file(&output);
        return Err(error.to_string());
    }
    Ok(())
}

fn failure(code: &str, message: &str, hint: &str) -> Value {
    json!({"success":false,"error":{"code":code,"message":message,"hint":hint}})
}

fn output(value: &Value) {
    if std::io::stdout().is_terminal() {
        println!(
            "{}",
            serde_json::to_string_pretty(value).expect("JSON value serializes")
        );
    } else {
        println!("{value}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exec(args: &[&str]) -> Value {
        let m = catalog::cli().try_get_matches_from(args).unwrap();
        let (path, l) = leaf(&m);
        execute(&path, l, &m).unwrap()
    }

    #[test]
    fn ebi_namespace_contains_tools_and_project_operations_without_duplicates() {
        let command = catalog::cli();
        command.clone().debug_assert();
        assert_eq!(
            command
                .get_subcommands()
                .filter(|c| c.get_name() == "ebi")
                .count(),
            1
        );
        let ebi = command.find_subcommand("ebi").unwrap();
        for tool in ebi_cli::COMMANDS {
            assert!(ebi.find_subcommand(tool.name).is_some(), "{}", tool.name);
        }
        for op in ["get", "set"] {
            assert!(ebi.find_subcommand(op).is_some());
            assert_eq!(
                exec(&["shrimply", "schema", "ebi", op])["command"],
                format!("shrimply ebi {op}")
            );
        }
        let schemas = exec(&["shrimply", "schema", "ebi"])["commands"]
            .as_array()
            .unwrap()
            .len();
        let project_cmds = commands::COMMANDS
            .iter()
            .filter(|c| c.path.starts_with("ebi "))
            .count();
        assert_eq!(schemas, ebi_cli::COMMANDS.len() + project_cmds + 1);
    }

    #[test]
    fn ebi_tool_arguments_preserve_native_options_and_dispatch_before_project_lookup() {
        let m = catalog::cli()
            .try_get_matches_from([
                "shrimply",
                "ebi",
                "fmt",
                "path with spaces.ebi",
                "--check",
                "--json",
            ])
            .unwrap();
        let (path, l) = leaf(&m);
        assert_eq!(path, "ebi fmt");
        assert_eq!(
            l.get_many::<OsString>("arguments")
                .unwrap()
                .cloned()
                .collect::<Vec<_>>(),
            ["path with spaces.ebi", "--check", "--json"].map(OsString::from)
        );
        assert_eq!(
            run(["shrimply", "ebi", "fmt", "--help"].map(Into::into).into()),
            0
        );
        assert_eq!(
            run([
                "shrimply",
                "--dry-run",
                "ebi",
                "fmt",
                "missing.ebi",
                "--write"
            ]
            .map(Into::into)
            .into()),
            2
        );
    }

    #[test]
    fn ebi_tools_are_discoverable_without_a_project() {
        assert!(
            search::search("ebi lint performance")
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["command"] == "shrimply ebi lint")
        );
        let schema = exec(&["shrimply", "schema", "ebi", "profile"]);
        assert_eq!(schema["project_required"], false);
        assert_eq!(
            schema["request"]["properties"]["deny_warnings"]["type"],
            "boolean"
        );
        assert!(
            ebi_cli::COMMANDS
                .iter()
                .all(|c| ebi_cli::schema(c.name).is_ok())
        );
    }

    #[test]
    fn replace_clip_source_is_discoverable_with_named_flags() {
        let m = catalog::cli()
            .try_get_matches_from([
                "shrimply",
                "clips",
                "replace-source",
                "--item-id",
                "clip",
                "--source",
                "scene.ebi",
                "--link",
                "--dry-run",
            ])
            .unwrap();
        let (path, _) = leaf(&m);
        let def = commands::get(&path).unwrap();
        assert_eq!(def.name, "replace_clip_source");
        assert!(!def.read_only);
        assert!((def.schema)().as_value()["properties"]["source"].is_object());
    }

    #[test]
    fn project_text_and_history_commands_expose_their_version_checks() {
        for (path, field) in [
            ("project files write", "if_digest"),
            ("project files move", "if_digest"),
            ("project files remove", "if_digest"),
            ("ebi replace-source", "path"),
            ("project history restore", "expected_head"),
        ] {
            let args: Vec<_> = ["shrimply", "schema"]
                .into_iter()
                .chain(path.split_whitespace())
                .collect();
            assert!(
                exec(&args)["request"]["properties"][field].is_object(),
                "{path}"
            );
        }
    }

    #[test]
    fn replace_clip_source_normalizes_paths_inside_atomic_scripts() {
        let mut args = json!({"operations":[{"type":"replace_clip_source","args":{"source":"ebi/scene.ebi","copy_root":"ebi"}},{"type":"insert_files","args":{"files":[{"source":"ebi/other.ebi"}]}}]});
        normalize_media_paths("run_edit_script", &mut args).unwrap();
        assert_eq!(
            args["operations"][0]["args"]["source"],
            json!(std::path::absolute("ebi/scene.ebi").unwrap())
        );
        assert_eq!(
            args["operations"][0]["args"]["copy_root"],
            json!(std::path::absolute("ebi").unwrap())
        );
        assert_eq!(
            args["operations"][1]["args"]["files"][0]["source"],
            json!(std::path::absolute("ebi/other.ebi").unwrap())
        );
    }
}
