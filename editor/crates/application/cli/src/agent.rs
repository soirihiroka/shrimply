use crate::{
    catalog,
    catalog::{CLIP_ENV, PROJECT_ENV},
    search,
};
use clap::ArgMatches;
use serde_json::{Value, json};
use shrimply_editing_api::{bridge::Bridge, commands, preview, protocol::*};
use shrimply_editing_runtime::attached::{self, OpenError, VersionPrompt};
use shrimply_project_document::project;
use shrimply_project_service::{ProjectLink, SharedWorkspace, catalog as projects};
use std::{
    ffi::OsStr,
    io::{IsTerminal, Read},
    path::{Path, PathBuf},
};

const PROJECT_REQUIRED: &str =
    "invalid arguments: select a project with --project or set SHRIMPLY_PROJECT";

pub fn run(arguments: Vec<std::ffi::OsString>) -> u8 {
    let matches = match catalog::cli().try_get_matches_from(arguments) {
        Ok(matches) => matches,
        Err(error)
            if matches!(
                error.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            ) =>
        {
            print!("{error}");
            return 0;
        }
        Err(error) => {
            output(&failure(
                "invalid_arguments",
                &error.to_string(),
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
            Err(error) => {
                eprintln!("shrimply ebi lsp: {error}");
                2
            }
        };
    }
    if let Some(tool) = path.strip_prefix("ebi ")
        && ebi_cli::COMMANDS.iter().any(|command| command.name == tool)
    {
        if matches.get_flag("dry-run")
            && ebi_cli::schema(tool).is_ok_and(|schema| schema["read_only"] == false)
        {
            output(&failure(
                "invalid_arguments",
                "--dry-run does not run Ebi commands that may write files",
                "Use ebi lint, check, or fmt --check to validate without writing.",
            ));
            return 2;
        }
        let arguments = std::iter::once(std::ffi::OsString::from(tool))
            .chain(
                leaf.get_many::<std::ffi::OsString>("arguments")
                    .into_iter()
                    .flatten()
                    .cloned(),
            )
            .collect();
        return crate::run_ebi(arguments);
    }
    match execute(&path, leaf, &matches) {
        Ok(value) => {
            output(&value);
            0
        }
        Err(error) => {
            let invalid = error.starts_with("invalid arguments:");
            output(&failure(
                if invalid {
                    "invalid_arguments"
                } else if error.contains("revision conflict") {
                    "revision_conflict"
                } else {
                    "execution_failed"
                },
                &error,
                "Inspect the command schema and current project state before retrying.",
            ));
            if invalid { 2 } else { 1 }
        }
    }
}

fn leaf(matches: &ArgMatches) -> (String, &ArgMatches) {
    let mut current = matches;
    let mut parts = Vec::new();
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
        .filter(|target| !target.is_empty())
        .as_deref()
        .map(project_argument)
        .transpose()
        .map_err(|error| format!("invalid arguments: {PROJECT_ENV}: {error}"))
}

fn command_schema(definition: &commands::Command) -> Value {
    json!({"command":format!("shrimply {}",definition.path),"summary":definition.summary,"read_only":definition.read_only,"request":(definition.schema)(),"inputs":"Named flags or --body JSON, @file, @-; complex fields accept JSON or @file","times":"Zero-based integer frames; exact numerator/denominator for frame rates"})
}

fn execute(path: &str, leaf: &ArgMatches, root: &ArgMatches) -> Result<Value, String> {
    if path == "cli search" {
        return Ok(search::search(
            leaf.get_one::<String>("query").expect("query is required"),
        ));
    }
    if path == "schema" {
        let path = leaf
            .get_many::<String>("command")
            .expect("schema command is required")
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        if path == "ebi lsp" {
            return Ok(crate::lsp::schema());
        }
        if let Some(command) = path.strip_prefix("ebi ")
            && ebi_cli::COMMANDS.iter().any(|tool| tool.name == command)
        {
            return ebi_cli::schema(command);
        }
        if path == "ebi" {
            let mut schemas = ebi_cli::COMMANDS
                .iter()
                .map(|command| ebi_cli::schema(command.name))
                .collect::<Result<Vec<_>, _>>()?;
            schemas.push(crate::lsp::schema());
            schemas.extend(
                commands::COMMANDS
                    .iter()
                    .filter(|definition| definition.path.starts_with("ebi "))
                    .map(command_schema),
            );
            return Ok(json!({"commands":schemas}));
        }
        let definition = commands::get(&path)?;
        return Ok(command_schema(definition));
    }
    let positional = leaf
        .try_get_one::<String>("render_project_path")
        .ok()
        .flatten();
    if positional.is_some() && root.get_one::<String>("project").is_some() {
        return Err(
            "invalid arguments: specify the project once, positionally or with --project".into(),
        );
    }
    let explicit_project = root
        .get_one::<String>("project")
        .or(positional)
        .map(String::as_str);
    if path == "project serve" {
        let definition = commands::get(path)?;
        (definition.validate)(arguments(leaf, definition)?)
            .map_err(|error| format!("invalid arguments: {error}"))?;
        let path = project_target(explicit_project)?.ok_or(PROJECT_REQUIRED)?;
        if root.get_flag("dry-run") {
            attached::load_saved_snapshot(&path)?;
            return Ok(
                json!({"success":true,"project":path,"dry_run":true,"planned":{"serve":"headless"}}),
            );
        }
        shrimply_process_reporting::diagnostics::init();
        shrimply_editing_runtime::serve(&path)?;
        return Ok(json!({"success":true,"project":path,"closed":true}));
    }
    let definition = commands::get(path)?;
    let dry_run = root.get_flag("dry-run");
    let force_version = root.get_flag("force-version");
    let if_revision = root.get_one::<String>("if-revision").cloned();
    let mut arguments = arguments(leaf, definition)?;
    if matches!(definition.name, "list_projects" | "list_sessions") {
        if explicit_project.is_some() || if_revision.is_some() {
            return Err(
                "invalid arguments: discovery does not take --project or --if-revision".into(),
            );
        }
        let result = discover_projects(definition, arguments)?;
        return Ok(json!({"success":true,"command":path_string(definition),"result":result}));
    }
    if definition.name == "project_login" {
        let request: ProjectLoginRequest = serde_json::from_value(arguments)
            .map_err(|error| format!("invalid arguments: {error}"))?;
        let server = if dry_run {
            shrimply_project_service::ProjectClient::normalize_sign_in_address(&request.server)?
        } else {
            let password = match std::env::var("SHRIMPLY_PROJECT_SERVER_PASSWORD") {
                Ok(password) => password,
                Err(_) if !std::io::stdin().is_terminal() => {
                    let mut password = String::new();
                    std::io::stdin()
                        .read_line(&mut password)
                        .map_err(|error| error.to_string())?;
                    password.trim_end_matches(['\r', '\n']).to_owned()
                }
                Err(_) => {
                    return Err(
                        "Read the password from a pipe or set SHRIMPLY_PROJECT_SERVER_PASSWORD"
                            .into(),
                    );
                }
            };
            let server = shrimply_project_service::ProjectClient::sign_in(
                &request.server,
                &request.username,
                &password,
            )?;
            let preferences = shrimply_preferences_core::open_with_defaults();
            shrimply_project_service::update_server(&preferences, None, Some(&server))?;
            server
        };
        return Ok(json!({"success":true,"server":server,"dry_run":dry_run}));
    }
    if definition.name == "get_version" {
        (definition.validate)(arguments).map_err(|error| format!("invalid arguments: {error}"))?;
        let mut editor = None;
        let mut editor_error = None;
        if let Some(path) = project_target(explicit_project)? {
            match Bridge::connect_or_launch(&path).and_then(Bridge::version) {
                Ok(value) => editor = Some(value),
                Err(error) => editor_error = Some(error.to_string()),
            }
        }
        return Ok(
            json!({"cli":BuildVersion::current(),"editor":editor,"editor_error":editor_error}),
        );
    }
    if definition.name == "create_project" {
        let request: CreateProjectRequest = serde_json::from_value(
            (definition.validate)(arguments)
                .map_err(|error| format!("invalid arguments: {error}"))?,
        )
        .map_err(|error| error.to_string())?;
        let mut document = project::Project {
            caption_tracks: vec![project::CaptionTrack::default()],
            video_tracks: vec![project::VisualTrack::default()],
            audio_tracks: vec![project::AudioTrack::default()],
            ..Default::default()
        };
        shrimply_editing_api::extra::settings(
            &mut document,
            &ProjectSettingsRequest {
                name: request.name,
                width: request.width,
                height: request.height,
                fps: request.fps,
            },
        )?;
        let (document, location) = if let Some(server) = request.server {
            if dry_run {
                return Ok(
                    json!({"success":true,"dry_run":true,"planned":{"create":document,"server":server}}),
                );
            }
            let (workspace, version) = SharedWorkspace::create(&server, &document)?;
            let link = workspace.link();
            let location = json!({"kind":"remote","server":link.server,"id":link.project_id,"target":link.argument()});
            (std::sync::Arc::unwrap_or_clone(version.project), location)
        } else {
            let path = project_target(explicit_project.or(request.project_path.as_deref()))?
                .ok_or(PROJECT_REQUIRED)?;
            if !project::is_project_path(&path) || SharedWorkspace::open(&path)?.is_some() {
                return Err("new local projects require a local .shrimp path".into());
            }
            if path.try_exists().map_err(|error| error.to_string())? {
                return Err("project already exists; creation never overwrites a file".into());
            }
            if dry_run {
                return Ok(
                    json!({"success":true,"project":path,"dry_run":true,"planned":{"create":document}}),
                );
            }
            project::create_new_project_file(&path, &document)?;
            if let Err(error) = shrimply_project_service::catalog::register(&path, &document) {
                eprintln!("Could not register project: {error}");
            }
            (document, json!({"kind":"local","path":path}))
        };
        return Ok(
            json!({"success":true,"command":path_string(definition),"result":{
                "created":true,"location":location,"content_revision":preview::revision(&document)?
            }}),
        );
    }
    if definition.name == "connect_project" {
        let request: ConnectProjectRequest = serde_json::from_value(
            (definition.validate)(arguments)
                .map_err(|error| format!("invalid arguments: {error}"))?,
        )
        .map_err(|error| error.to_string())?;
        let path = match (request.server, request.remote_project_id) {
            (Some(server), Some(id)) => {
                let id = id
                    .parse::<uuid::Uuid>()
                    .map_err(|error| error.to_string())?;
                shrimply_project_service::ProjectLink::new(&server, id)?.session_path()
            }
            (None, None) => project_target(explicit_project.or(request.project_path.as_deref()))?
                .ok_or(PROJECT_REQUIRED)?,
            _ => {
                return Err(
                    "invalid arguments: --server and --remote-project-id must be used together"
                        .into(),
                );
            }
        };
        let shared = SharedWorkspace::open(&path)?;
        let target = shared
            .as_ref()
            .map(|workspace| workspace.link().argument())
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        if dry_run {
            attached::load_saved_snapshot(&path)?;
            return Ok(
                json!({"success":true,"project":target,"dry_run":true,"planned":{
                    "open":if shared.is_some() {"shared"} else {"headless"}
                }}),
            );
        }
        if !path.is_file() && shared.is_none() {
            return Err("project does not exist".into());
        }
        let mode = open_bridge(&path, force_version)?
            .handshake(None)
            .map_err(|error| error.to_string())?;
        return Ok(
            json!({"success":true,"project":target,"result":{"mode":mode,"ready":true,"opened":true}}),
        );
    }
    let path = project_target(
        explicit_project.or_else(|| arguments.get("project_path").and_then(Value::as_str)),
    )?
    .ok_or(PROJECT_REQUIRED)?;
    let path = project::normalized_project_path(&path);
    if definition.name == "render_project" {
        let request = (definition.validate)(arguments)
            .map_err(|error| format!("invalid arguments: {error}"))?;
        let request = serde_json::from_value::<RenderProjectRequest>(request)
            .map_err(|error| format!("invalid arguments: {error}"))?;
        let options = crate::render_options::from_request(path.clone(), request, if_revision)
            .map_err(|error| format!("invalid arguments: {error}"))?;
        let result = if dry_run {
            crate::render::dry_run(&options, force_version)?
        } else {
            shrimply_process_reporting::diagnostics::init();
            crate::render::run(options, force_version)?;
            json!({"rendered":true})
        };
        return Ok(
            json!({"success":true,"command":"shrimply render","project":path,"result":result}),
        );
    }
    if definition.name == "player_benchmark" {
        let request: PlayerBenchmarkRequest = serde_json::from_value(arguments)
            .map_err(|error| format!("invalid arguments: {error}"))?;
        return crate::playback::benchmark(&path, request, dry_run, if_revision.as_deref());
    }
    normalize_media_paths(definition.name, &mut arguments)?;
    resolve_addresses(leaf, definition, &path, &mut arguments, force_version)?;
    arguments =
        (definition.validate)(arguments).map_err(|error| format!("invalid arguments: {error}"))?;
    let closing = definition.name == "project_close" && !dry_run;
    if closing && project::project_lock_owner(&path)?.is_none() {
        return Ok(
            json!({"success":true,"project":path,"result":{"closed":true,"already_closed":true}}),
        );
    }
    let call = ApiCall {
        name: definition.name.into(),
        arguments,
        dry_run,
        if_revision,
    };
    let bridge = if closing || definition.name == "player_performance" {
        Bridge::connect(&path).map_err(|error| error.to_string())?
    } else {
        open_bridge(&path, force_version)?
    };
    let mut result = if closing {
        bridge.close(call.if_revision)
    } else {
        bridge.request(BridgeCommand::Execute(call))
    }
    .map_err(|error| error.to_string())?;
    if definition.name == "view_frame"
        && !dry_run
        && let Some(output) = leaf.get_one::<String>("output")
    {
        use base64::Engine as _;
        let png = result
            .get("png")
            .and_then(Value::as_str)
            .ok_or("frame renderer did not return PNG data")?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(png)
            .map_err(|error| error.to_string())?;
        write_image(&path, Path::new(output), &bytes)?;
        result
            .as_object_mut()
            .expect("frame response is an object")
            .remove("png");
        result["output"] = json!(output);
    }

    Ok(json!({"success":true,"command":path_string(definition),"project":path,"result":result}))
}

fn path_string(definition: &commands::Command) -> String {
    format!("shrimply {}", definition.path)
}

fn discover_projects(definition: &commands::Command, arguments: Value) -> Result<Value, String> {
    if definition.name == "list_projects" {
        let request: ListProjectsRequest = serde_json::from_value(arguments)
            .map_err(|error| format!("invalid arguments: {error}"))?;
        let catalog = match request.server {
            Some(server) => projects::list_server(&server)?,
            None => projects::list()?,
        };
        let projects = catalog.projects.into_iter()
            .filter(projects::search(request.query.as_deref().unwrap_or_default()))
            .map(|entry| {
                let target = entry.remote.as_ref().map(ProjectLink::argument)
                    .or_else(|| entry.path.map(|path| path.to_string_lossy().into_owned()));
                json!({"name":entry.name,"tags":entry.tags,"target":target,"remote":entry.remote,"opened_at":entry.opened_at})
            })
            .collect::<Vec<_>>();
        return Ok(json!({"projects":projects,"servers":catalog.servers}));
    }
    (definition.validate)(arguments).map_err(|error| format!("invalid arguments: {error}"))?;
    let sessions = shrimply_editing_api::bridge::active_sessions()?
        .into_iter()
        .map(|session| {
            let workspace = SharedWorkspace::open(&session.project_path)?;
            let remote = workspace.as_ref().map(SharedWorkspace::link);
            let target = remote.map(ProjectLink::argument)
                .unwrap_or_else(|| session.project_path.to_string_lossy().into_owned());
            Ok(json!({"name":session.project_name,"target":target,"remote":remote,"mode":session.mode}))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(json!({"sessions":sessions}))
}

fn arguments(matches: &ArgMatches, definition: &commands::Command) -> Result<Value, String> {
    let schema = (definition.schema)();
    let empty = serde_json::Map::new();
    let properties = schema
        .as_value()
        .get("properties")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let body = matches.get_one::<String>("body");
    let mut result = serde_json::Map::new();
    for (name, property) in properties {
        if name == "project_path" {
            continue;
        }
        if let Some(value) = matches.get_one::<String>(name) {
            if body.is_some() {
                return Err(
                    "invalid arguments: --body conflicts with individual operation flags".into(),
                );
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
            return Err("invalid arguments: --body must be a JSON object".into());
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
            .map_err(|_| "invalid arguments: fps must be an exact ratio, integer, or decimal")?;
        if !rate.is_finite()
            || rate <= panko_core::Fraction::from(0_u8)
            || rate
                .numer()
                .is_none_or(|value| i64::try_from(*value).is_err())
            || rate
                .denom()
                .is_none_or(|value| i64::try_from(*value).is_err())
        {
            return Err("invalid arguments: fps must be a positive finite ratio with signed 64-bit numerator and denominator".into());
        }
        return Ok(
            json!({"numerator":project::fraction_numerator(rate),"denominator":project::fraction_denominator(rate)}),
        );
    }
    if catalog::is_string(property) {
        return Ok(Value::String(value.into()));
    }
    read_json(value).map_err(|error| {
        format!(
            "invalid arguments for --{}: {error}",
            name.replace('_', "-")
        )
    })
}

fn read_json(value: &str) -> Result<Value, String> {
    let source = if value == "@-" {
        let mut source = String::new();
        std::io::stdin()
            .read_to_string(&mut source)
            .map_err(|error| error.to_string())?;
        source
    } else if let Some(path) = value.strip_prefix('@') {
        std::fs::read_to_string(path).map_err(|error| error.to_string())?
    } else {
        value.into()
    };
    serde_json::from_str(&source).map_err(|error| error.to_string())
}

fn normalize_local_path(value: &mut Value) -> Result<(), String> {
    if let Some(path) = value.as_str() {
        *value = json!(std::path::absolute(path).map_err(|error| error.to_string())?);
    }
    Ok(())
}

fn normalize_media_paths(name: &str, arguments: &mut Value) -> Result<(), String> {
    if matches!(name, "insert_files" | "replace_clip_source") {
        if name == "insert_files" {
            if let Some(files) = arguments.get_mut("files").and_then(Value::as_array_mut) {
                for file in files {
                    if let Some(source) = file.get_mut("source") {
                        normalize_local_path(source)?;
                    }
                }
            }
        } else if let Some(source) = arguments.get_mut("source") {
            normalize_local_path(source)?;
        }
        if let Some(root) = arguments.get_mut("copy_root") {
            normalize_local_path(root)?;
        }
    } else if name == "add_media_bin_files" {
        if let Some(sources) = arguments.get_mut("sources").and_then(Value::as_array_mut) {
            for source in sources {
                normalize_local_path(source)?;
            }
        }
    } else if name == "run_edit_script" {
        if let Some(operations) = arguments
            .get_mut("operations")
            .and_then(Value::as_array_mut)
        {
            for operation in operations {
                if let Some(
                    name @ ("insert_files" | "replace_clip_source" | "add_media_bin_files"),
                ) = operation
                    .get("type")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .as_deref()
                {
                    normalize_media_paths(name, &mut operation["args"])?;
                }
            }
        }
    } else if name == "generate_tts"
        && let Some(inputs) = arguments.get_mut("inputs").and_then(Value::as_object_mut)
    {
        for value in inputs.values_mut() {
            if value.get("kind").and_then(Value::as_str) == Some("audio")
                && let Some(path) = value.get_mut("path")
            {
                normalize_local_path(path)?;
            }
        }
    }
    Ok(())
}

fn resolve_addresses(
    matches: &ArgMatches,
    definition: &commands::Command,
    path: &Path,
    arguments: &mut Value,
    force_version: bool,
) -> Result<(), String> {
    let schema = (definition.schema)();
    let empty = serde_json::Map::new();
    let properties = schema
        .as_value()
        .get("properties")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    if !properties.contains_key("address") && !properties.contains_key("addresses") {
        return Ok(());
    }
    let item_id = matches.try_get_one::<String>("item_id").ok().flatten();
    let track_id = matches.try_get_one::<String>("track_id").ok().flatten();
    if item_id.is_none() && properties.contains_key("track_id") {
        return Ok(());
    }
    if matches.get_one::<String>("body").is_some() && (item_id.is_some() || track_id.is_some()) {
        return Err("invalid arguments: --body conflicts with ID selector flags".into());
    }
    let has_address = arguments.get("address").is_some() || arguments.get("addresses").is_some();
    if has_address && (item_id.is_some() || track_id.is_some()) {
        return Err("invalid arguments: ID selectors conflict with a complete address".into());
    }
    let default_clip = if item_id.is_none()
        && track_id.is_none()
        && !has_address
        && arguments.get("item_id").is_none()
        && arguments.get("track_id").is_none()
        && catalog::accepts_clip_default(schema.as_value())
    {
        std::env::var_os(CLIP_ENV)
            .filter(|id| !id.is_empty())
            .map(|id| {
                id.to_str()
                    .and_then(|id| id.parse::<uuid::Uuid>().ok())
                    .ok_or_else(|| format!("invalid arguments: {CLIP_ENV} must be a clip UUID"))
            })
            .transpose()?
    } else {
        None
    };
    if item_id.is_none() && track_id.is_none() && default_clip.is_none() {
        return Ok(());
    }
    if properties.contains_key("item_id") && !properties.contains_key("addresses") {
        if let Some(id) = default_clip {
            arguments["item_id"] = json!(id);
        }
        return Ok(());
    }
    let item_id = item_id
        .map(|id| id.parse::<uuid::Uuid>())
        .transpose()
        .map_err(|error| error.to_string())?
        .or(default_clip);
    let track_id = track_id
        .map(|id| id.parse::<uuid::Uuid>())
        .transpose()
        .map_err(|error| error.to_string())?;
    let snapshot: LiveSnapshot = serde_json::from_value(
        open_bridge(path, force_version)?
            .request(BridgeCommand::Snapshot)
            .map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    let address = if let Some(item_id) = item_id {
        let candidates: Vec<_> = shrimply_editing_api::query::all_clips(&snapshot)?
            .clips
            .into_iter()
            .filter(|clip| {
                clip.address.item_id() == item_id
                    && track_id.is_none_or(|id| clip.address.track_id() == id)
            })
            .map(|clip| clip.address)
            .collect();
        if candidates.len() != 1 {
            return Err(format!(
                "item ID resolved to {} presentations; provide a concrete address: {}",
                candidates.len(),
                serde_json::to_string(&candidates).map_err(|error| error.to_string())?
            ));
        }
        serde_json::to_value(&candidates[0]).map_err(|error| error.to_string())?
    } else {
        let id = track_id.expect("one ID selector exists");
        let candidates: Vec<_> = shrimply_editing_api::query::list_scopes(&snapshot)?
            .scopes
            .into_iter()
            .flat_map(|scope| scope.tracks)
            .filter(|track| track.address.track_id() == id)
            .map(|track| track.address)
            .collect();
        if candidates.len() != 1 {
            return Err(format!(
                "track ID resolved to {} presentations; provide a complete address",
                candidates.len()
            ));
        }
        serde_json::to_value(&candidates[0]).map_err(|error| error.to_string())?
    };
    let object = arguments
        .as_object_mut()
        .ok_or("operation arguments must be an object")?;
    if !properties.contains_key("item_id") {
        object.remove("item_id");
    }
    if !properties.contains_key("track_id") {
        object.remove("track_id");
    }
    if properties.contains_key("addresses") {
        object.insert("addresses".into(), json!([address]));
    } else {
        object.insert("address".into(), address);
    }
    Ok(())
}

pub(crate) fn open_bridge(path: &Path, force: bool) -> Result<Bridge, String> {
    if force {
        return Bridge::connect_or_launch(path).map_err(|error| error.to_string());
    }
    attached::connect_project(path, &[]).map_err(|error| match error {
        OpenError::Version(prompt) => version_error(&prompt),
        OpenError::Failed(error) => error,
    })
}

fn version_error(prompt: &VersionPrompt) -> String {
    if prompt.can_open_anyway() {
        format!("{prompt}\nUse --force-version to try this operation anyway.")
    } else {
        prompt.to_string()
    }
}

fn write_image(project: &Path, output: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let output = std::path::absolute(output).map_err(|error| error.to_string())?;
    if output == project {
        return Err("image output cannot replace the project".into());
    }
    let mut file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&output)
        .map_err(|error| error.to_string())?;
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

    #[test]
    fn ebi_namespace_contains_tools_and_project_operations_without_duplicates() {
        let command = catalog::cli();
        command.clone().debug_assert();
        assert_eq!(
            command
                .get_subcommands()
                .filter(|command| command.get_name() == "ebi")
                .count(),
            1
        );
        let ebi = command.find_subcommand("ebi").unwrap();
        for tool in ebi_cli::COMMANDS {
            assert!(ebi.find_subcommand(tool.name).is_some(), "{}", tool.name);
        }
        for operation in ["get", "set"] {
            assert!(ebi.find_subcommand(operation).is_some());
            let matches = catalog::cli()
                .try_get_matches_from(["shrimply", "schema", "ebi", operation])
                .unwrap();
            let (path, leaf) = leaf(&matches);
            assert_eq!(
                execute(&path, leaf, &matches).unwrap()["command"],
                format!("shrimply ebi {operation}")
            );
        }
        let matches = catalog::cli()
            .try_get_matches_from(["shrimply", "schema", "ebi"])
            .unwrap();
        let (path, leaf) = leaf(&matches);
        let schemas = execute(&path, leaf, &matches).unwrap();
        let schemas = schemas["commands"].as_array().unwrap();
        let project_commands = commands::COMMANDS
            .iter()
            .filter(|command| command.path.starts_with("ebi "))
            .count();
        assert_eq!(
            schemas.len(),
            ebi_cli::COMMANDS.len() + project_commands + 1
        );
    }

    #[test]
    fn ebi_tool_arguments_preserve_native_options_and_dispatch_before_project_lookup() {
        let matches = catalog::cli()
            .try_get_matches_from([
                "shrimply",
                "ebi",
                "fmt",
                "path with spaces.ebi",
                "--check",
                "--json",
            ])
            .unwrap();
        let (path, leaf) = leaf(&matches);
        assert_eq!(path, "ebi fmt");
        assert_eq!(
            leaf.get_many::<std::ffi::OsString>("arguments")
                .unwrap()
                .cloned()
                .collect::<Vec<_>>(),
            ["path with spaces.ebi", "--check", "--json"].map(std::ffi::OsString::from)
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
        let search = search::search("ebi lint performance");
        assert!(
            search
                .as_array()
                .unwrap()
                .iter()
                .any(|result| result["command"] == "shrimply ebi lint")
        );
        let matches = catalog::cli()
            .try_get_matches_from(["shrimply", "schema", "ebi", "profile"])
            .unwrap();
        let (path, leaf) = leaf(&matches);
        let schema = execute(&path, leaf, &matches).unwrap();
        assert_eq!(schema["project_required"], false);
        assert_eq!(
            schema["request"]["properties"]["deny_warnings"]["type"],
            "boolean"
        );
        assert!(
            ebi_cli::COMMANDS
                .iter()
                .all(|command| ebi_cli::schema(command.name).is_ok())
        );
    }

    #[test]
    fn replace_clip_source_is_discoverable_with_named_flags() {
        let matches = catalog::cli()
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
        let (path, _) = leaf(&matches);
        let definition = commands::get(&path).unwrap();
        assert_eq!(definition.name, "replace_clip_source");
        assert!(!definition.read_only);
        assert!((definition.schema)().as_value()["properties"]["source"].is_object());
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
            let arguments = ["shrimply", "schema"]
                .into_iter()
                .chain(path.split_whitespace());
            let matches = catalog::cli().try_get_matches_from(arguments).unwrap();
            let (command, leaf) = leaf(&matches);
            let schema = execute(&command, leaf, &matches).unwrap();
            assert!(schema["request"]["properties"][field].is_object(), "{path}");
        }
    }

    #[test]
    fn replace_clip_source_normalizes_paths_inside_atomic_scripts() {
        let mut arguments = json!({"operations":[
            {"type":"replace_clip_source","args":{"source":"ebi/scene.ebi","copy_root":"ebi"}},
            {"type":"insert_files","args":{"files":[{"source":"ebi/other.ebi"}]}}
        ]});
        normalize_media_paths("run_edit_script", &mut arguments).unwrap();
        assert_eq!(
            arguments["operations"][0]["args"]["source"],
            json!(std::path::absolute("ebi/scene.ebi").unwrap())
        );
        assert_eq!(
            arguments["operations"][0]["args"]["copy_root"],
            json!(std::path::absolute("ebi").unwrap())
        );
        assert_eq!(
            arguments["operations"][1]["args"]["files"][0]["source"],
            json!(std::path::absolute("ebi/other.ebi").unwrap())
        );
    }
}
