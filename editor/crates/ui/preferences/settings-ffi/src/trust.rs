use serde_json::{Value, json};
use shrimply_i18n::text;
use shrimply_preferences_core::{PreferencePage, remote};
use shrimply_trust_core::{Entry, Kind};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Sources {
    pending: Option<(String, Option<Kind>)>,
    dialog: Option<Value>,
}

impl Sources {
    pub fn decorate(&self, document: &mut Value) {
        document["source_picker"]=self.pending.as_ref().map(|(id,kind)|json!({"id":id,"folder":*kind==Some(Kind::Folder),"mixed":kind.is_none(),"title":text("Add trusted source"),"accept_label":text("Trust"),
            "complete":{"action":"trust_add","picker":id},"cancel":{"action":"trust_cancel","picker":id}})).unwrap_or(Value::Null);
        document["dialog"] = self.dialog.clone().unwrap_or(Value::Null);
    }

    pub fn apply(
        &mut self,
        request: &Value,
        path: Option<&Path>,
    ) -> Result<Option<PathBuf>, String> {
        match request["action"]
            .as_str()
            .ok_or("Trust action is required")?
        {
            "trust_pick" => {
                let filter = if request["kind"] == "any" {
                    None
                } else {
                    Some(kind(request)?)
                };
                self.pending = Some((uuid::Uuid::new_v4().to_string(), filter));
            }
            "trust_cancel" | "trust_add" => {
                let (id, kind) = self.pending.as_ref().ok_or("The source picker is closed")?;
                if request["picker"] != *id {
                    return Err("The source picker changed".into());
                }
                let kind = *kind;
                // Native pickers close on completion. An embedded browser can
                // correct an invalid path without requesting a new picker.
                if request["retry_on_error"] != true {
                    self.pending = None;
                }
                if request["action"] == "trust_add" {
                    let path = path.ok_or_else(||text("Open the source project before trusting files in its managed copy.").into_owned())?;
                    let metadata = path.metadata().map_err(|err| err.to_string())?;
                    let selected = if metadata.is_dir() {
                        Kind::Folder
                    } else {
                        Kind::File
                    };
                    if kind.is_some_and(|expected| expected != selected) {
                        return Err("The selected source changed type".into());
                    }
                    shrimply_trust_core::approve_source(path, selected)?;
                }
                self.pending = None;
            }
            action @ ("trust_remove" | "trust_info" | "trust_show") => {
                let kind = kind(request)?;
                let entry = shrimply_trust_core::entries()?
                    .into_iter()
                    .find(|entry| {
                        entry.kind == kind
                            && match request["path_bytes"].as_array() {
                                Some(bytes) => {
                                    bytes.len() == entry.path.as_os_str().as_encoded_bytes().len()
                                        && bytes
                                            .iter()
                                            .zip(entry.path.as_os_str().as_encoded_bytes())
                                            .all(|(left, right)| {
                                                left.as_u64() == Some(u64::from(*right))
                                            })
                                }
                                None => path == Some(entry.path.as_path()),
                            }
                    })
                    .ok_or("The trusted source changed")?;
                match action {
                    "trust_remove" => shrimply_trust_core::remove(&entry)?,
                    "trust_info" => {
                        let presentation = entry.presentation();
                        self.dialog = Some(
                            json!({"title":presentation.title,"body":presentation.body,"close_label":presentation.close_label,"command":{"action":"dialog_close"}}),
                        );
                    }
                    "trust_show" => return Ok(Some(entry.path)),
                    _ => unreachable!("trusted source action"),
                }
            }
            "dialog_close" => self.dialog = None,
            _ => return Err("Unknown trust action".into()),
        }
        Ok(None)
    }

    pub fn page(&self) -> Value {
        let (rows, mut controls) = match shrimply_trust_core::entries() {
            Ok(entries) => {
                let rows = entries
                    .into_iter()
                    .map(|Entry { path, kind }| {
                        let (icon, label) = kind.icon_and_label();
                        let kind = match kind {
                            Kind::File => "file",
                            Kind::Folder => "folder",
                        };
                        let command = |action| {
                            let mut command = json!({"action":action,"kind":kind});
                            if let Some(path) = path.to_str() {
                                command["path"] = json!(path);
                            } else {
                                command["path_bytes"] = json!(path.as_os_str().as_encoded_bytes());
                            }
                            command
                        };
                        json!({
                            "label":path.to_string_lossy(), "suffix":{"icon":icon,"label":text(label)},
                            "details":{"choices":[
                                {"label":text("Info"),"command":command("trust_info")},
                                {"label":text("Show in File Manager"),"command":command("trust_show")}
                            ]},
                            "remove":{"label":text("Remove"),"command":command("trust_remove")}
                        })
                    })
                    .collect::<Vec<_>>();
                (rows, Vec::new())
            }
            Err(error) => (
                Vec::new(),
                vec![
                    json!({"widget":"text","label":text("Could not read trusted locations"),"display":error}),
                ],
            ),
        };
        controls.push(json!({
            "widget":"settings_list","label":"","kind":"trust","rows":rows,"actions_label":text("Source menu"),
            "add":{
                "label":text("Add source"),"title":text("Add trusted source"),
                "body":text(shrimply_trust_core::EXPLANATION),
                "mixed_picker":{"action":"trust_pick","kind":"any"},
                "choices":[
                    {"label":text("Choose File"),"command":{"action":"trust_pick","kind":"file"}},
                    {"label":text("Choose Folder"),"command":{"action":"trust_pick","kind":"folder"}}
                ]
            }
        }));
        remote::page(
            PreferencePage::Trust,
            vec![json!({"widget":"group","label":text("Trusted sources"),"controls":controls})],
        )
    }
}

fn kind(request: &Value) -> Result<Kind, String> {
    match request["kind"].as_str() {
        Some("file") => Ok(Kind::File),
        Some("folder") => Ok(Kind::Folder),
        _ => Err("A file or folder source is required".into()),
    }
}
