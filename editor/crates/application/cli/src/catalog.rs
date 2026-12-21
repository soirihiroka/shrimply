use clap::{Arg, ArgAction, Command};
use serde_json::{Map, Value};
use shrimply_editing_api::commands::{COMMANDS, Command as Definition};
use shrimply_editing_api::protocol::BuildVersion;
use std::collections::BTreeSet;
use std::sync::OnceLock;

pub(crate) const PROJECT_ENV: &str = "SHRIMPLY_PROJECT";
pub(crate) const CLIP_ENV: &str = "SHRIMPLY_CLIP";

const DISCOVERY: &str =
    "Start with shrimply cli search \"<task>\". Do not explore by chaining --help calls.
Inspect a matched command with --help or shrimply schema <command>.";

fn global_arg(name: &'static str, value_name: Option<&'static str>, help: String) -> Arg {
    let arg = Arg::new(name).long(name).global(true).help(help);
    match value_name {
        Some(v) => arg.value_name(v),
        None => arg.action(ArgAction::SetTrue),
    }
}

pub fn cli() -> Command {
    let mut root = branch("shrimply", &[])
        .before_help(DISCOVERY)
        .version(BuildVersion::application_version())
        .arg(
            global_arg(
                "project",
                Some("PROJECT"),
                format!("Local project path or shared target. Defaults to {PROJECT_ENV}"),
            )
            .alias("project-path"),
        );
    for (name, val, help) in [
        (
            "dry-run",
            None,
            "Preview without committing edits or running compute jobs",
        ),
        (
            "if-revision",
            Some("REVISION"),
            "Reject if the project content revision differs",
        ),
        (
            "force-version",
            None,
            "Try the operation despite an editing service or project server version mismatch",
        ),
    ] {
        root = root.arg(global_arg(name, val, help.into()));
    }
    root.subcommand(
        Command::new("cli").about("Discover operations").subcommand(
            Command::new("search")
                .about("Search command names, descriptions, argument names, and synonyms locally")
                .arg(Arg::new("query").required(true)),
        ),
    )
    .subcommand(
        Command::new("schema")
            .about("Inspect a command's typed request schema")
            .arg(Arg::new("command").num_args(1..).required(true)),
    )
    .mut_subcommand("ebi", |mut command| {
        for tool in ebi_cli::COMMANDS {
            command = command.subcommand(
                Command::new(tool.name)
                    .about(tool.summary)
                    .disable_help_flag(true)
                    .arg(
                        Arg::new("arguments")
                            .num_args(0..)
                            .trailing_var_arg(true)
                            .allow_hyphen_values(true)
                            .value_parser(clap::builder::OsStringValueParser::new()),
                    ),
            );
        }
        command.subcommand(Command::new("lsp").about(crate::lsp::SUMMARY))
    })
}

fn branch(name: &str, prefix: &[&str]) -> Command {
    let mut command = Command::new(name.to_owned()).subcommand_required(true);
    let children: BTreeSet<_> = COMMANDS
        .iter()
        .filter_map(|def| {
            let mut parts = def.path.split_whitespace();
            prefix
                .iter()
                .all(|&p| parts.next() == Some(p))
                .then(|| parts.next())
                .flatten()
        })
        .collect();
    for child in children {
        let mut path = prefix.to_vec();
        path.push(child);
        let full = path.join(" ");
        let sub = match COMMANDS.iter().find(|def| def.path == full) {
            Some(def) => leaf(child, def),
            None => branch(child, &path),
        };
        command = command.subcommand(sub);
    }
    command
}

fn leaf(name: &str, def: &Definition) -> Command {
    let schema = (def.schema)();
    let properties = schema_properties(schema.as_value());
    let mut command = Command::new(name.to_owned())
        .about(def.summary)
        .after_help(format!("Schema: shrimply schema {}", def.path));
    if let Some(alias) = def
        .legacy_path()
        .and_then(|path| path.split_whitespace().next_back())
    {
        command = command.alias(alias);
    }
    for (field, property) in properties {
        if field == "project_path" {
            continue;
        }
        let help = property
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("See the request schema for type and constraints");
        let mut arg = Arg::new(field.clone())
            .long(field.replace('_', "-"))
            .help(help.to_owned())
            .allow_hyphen_values(true);
        if def.name == "render_project" && field == "output" {
            arg = arg.short('o');
        }
        if has_type(property_type(property, schema.as_value()), "boolean") {
            arg = arg
                .allow_hyphen_values(false)
                .require_equals(true)
                .num_args(0..=1)
                .default_missing_value("true")
                .value_parser(["true", "false"]);
        }
        command = command.arg(arg);
    }
    command = command.arg(Arg::new("body").long("body").help(
        "Complete JSON operation arguments, @file, or @- for stdin; conflicts with operation flags",
    ));
    if properties.contains_key("address") || properties.contains_key("addresses") {
        let defaults = accepts_clip_default(schema.as_value());
        if !properties.contains_key("item_id") {
            let suffix = if defaults {
                format!(". Defaults to {CLIP_ENV}")
            } else {
                String::new()
            };
            command = command.arg(
                Arg::new("item_id")
                    .long("item-id")
                    .help(format!("Resolve a unique clip presentation{suffix}")),
            );
        } else if defaults {
            command = command.mut_arg("item_id", |a| {
                a.help(format!("Clip UUID. Defaults to {CLIP_ENV}"))
            });
        }
        if !properties.contains_key("track_id") {
            command = command.arg(
                Arg::new("track_id")
                    .long("track-id")
                    .help("Resolve a unique track or narrow an item ID"),
            );
        }
    }
    match def.name {
        "render_project" => command.arg(
            Arg::new("render_project_path")
                .value_name("PROJECT")
                .index(1)
                .help(format!(
                    "Project target, also selectable with --project or {PROJECT_ENV}"
                )),
        ),
        "connect_project" => command.arg(
            Arg::new("headless")
                .long("headless")
                .action(ArgAction::SetTrue)
                .hide(true),
        ),
        "view_frame" => command.arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .help("Write PNG bytes here and return the path instead of base64"),
        ),
        _ => command,
    }
}

pub(crate) fn schema_properties(schema: &Value) -> &Map<String, Value> {
    static EMPTY: OnceLock<Map<String, Value>> = OnceLock::new();
    schema
        .get("properties")
        .and_then(Value::as_object)
        .unwrap_or_else(|| EMPTY.get_or_init(Map::new))
}

pub(crate) fn accepts_clip_default(schema: &Value) -> bool {
    let props = &schema["properties"];
    let clip = |p: &Value| p["$ref"] == "#/$defs/ItemAddress";
    let addr = &props["address"];
    clip(addr)
        || clip(&props["addresses"]["items"])
        || (props.get("item_id").is_some()
            && addr["anyOf"].as_array().is_some_and(|t| t.iter().any(clip)))
}

pub fn has_type(property: &Value, expected: &str) -> bool {
    property.get("type").is_some_and(|k| {
        k == expected
            || k.as_array()
                .is_some_and(|t| t.iter().any(|v| v == expected))
    }) || property
        .get("anyOf")
        .and_then(Value::as_array)
        .is_some_and(|t| t.iter().any(|v| has_type(v, expected)))
}

pub fn property_type<'a>(property: &'a Value, schema: &'a Value) -> &'a Value {
    if let Some(reference) = property
        .get("$ref")
        .and_then(Value::as_str)
        .and_then(|r| r.strip_prefix('#'))
        && let Some(value) = schema.pointer(reference)
    {
        return property_type(value, schema);
    }
    if let Some(value) = property
        .get("anyOf")
        .and_then(Value::as_array)
        .and_then(|values| {
            values
                .iter()
                .find(|v| v.get("type") != Some(&Value::String("null".into())))
        })
    {
        return property_type(value, schema);
    }
    property
}
