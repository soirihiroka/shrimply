//! The same live encoder schema and media worker used by the GTK export page.
use super::{
    settings::{
        self,
        model::{Group, items, rows_for, text},
    },
    *,
};
use serde_json::{Value, json};
#[cfg(target_os = "android")]
use shrimply_export_core::android as backend;
#[cfg(any(target_os = "linux", windows))]
use shrimply_export_core::vulkan as backend;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_export_core::{
    media::Request,
    project::{self, Project},
    video::settings::schema_for,
};
#[cfg(target_os = "macos")]
use shrimply_export_metal as backend;
#[cfg(target_arch = "wasm32")]
use shrimply_project_document::project::Project;

pub(super) struct Page {
    pub(super) project: Project,
    pub(super) selected_audio: Option<Project>,
    pub(super) values: Value,
    pub(super) filename: String,
}

#[cfg(not(target_arch = "wasm32"))]
impl Page {
    fn request(&self) -> Result<Request, String> {
        Request::parse(&self.project, &self.values, backend::settings_backend())
    }
}

impl Dialog {
    pub(super) fn update_export(&mut self, change: &Value) {
        let page = self.export_page.as_mut().expect("export page");
        if let Some(id) = change["key"].as_str() {
            page.values[id] = change.get("value").unwrap_or(&change["values"][0]).clone();
        }
        #[cfg(not(target_arch = "wasm32"))]
        let mut schema = schema_for(
            &page.project,
            backend::settings_backend(),
            Some(&page.values),
        );
        #[cfg(target_arch = "wasm32")]
        let mut schema = page.browser_schema();
        self.title = text(&schema, "title").into();
        page.filename = text(&schema, "filename").into();
        page.values = schema["values"].take();
        self.choices.clear();
        let mut groups = Vec::new();
        let mut fields = schema["fields"].take();
        for group in items(&schema["groups"])
            .iter()
            .filter(|g| g["visible"] == true)
        {
            let mut rows = Vec::new();
            for field in fields
                .as_array_mut()
                .expect("export fields")
                .iter_mut()
                .filter(|f| f["visible"] == true && f["group"] == group["label"])
            {
                adapt_field(field);
                rows.extend(rows_for(field, &mut self.choices));
            }
            groups.push(Group {
                layer: None,
                header: None,
                title: text(group, "label").into(),
                rows,
            });
        }
        self.choices.push(Choice {
            primary: true,
            ..Choice::new(text(&schema, "submit_label"), Command::ChooseExport).selector("export")
        });
        self.panel = Some(settings::Panel {
            groups,
            ..settings::Panel::standalone(settings::Page::Export)
        });
    }
}

// Translate the export schema once at the boundary. Combo, spin and switch
// rows then use the normal Settings interactions and accessibility targets.
fn adapt_field(field: &mut Value) {
    let id = field["id"].take();
    let value = field["value"].take();
    field["command"] = json!({"key":id});
    match text(field, "widget") {
        "choice" => {
            let selected = value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_owned);
            let mut display = Value::Null;
            for item in field["choices"].as_array_mut().expect("export choices") {
                item["selected"] = json!(item["value"] == selected);
                if item["selected"] == true {
                    display = item["label"].clone();
                }
                item["command"] = json!({"key":id,"value":item["value"]});
            }
            field["display"] = display;
        }
        "toggle" => {
            field["selected"] = value;
            field["command"]["value"] = json!(field["selected"] != true);
        }
        "number" => {
            let range = &field["range"];
            field["number"] = json!({"value":value,"minimum":range[0],"maximum":range[1],"step":range[2],"scale":1,"digits":0});
            field["widget"] = json!("editor");
            field["editor"] = json!({"command":field["command"]});
        }
        _ => unreachable!("unknown export widget"),
    }
}

impl App {
    pub(super) fn open_export(&mut self, selection: bool) -> Result<(), String> {
        if self.export.is_some() {
            return Err("An export is already running".into());
        }
        let editor = self.active_editor()?;
        let selected_audio = if selection {
            Some(
                editor
                    .timeline
                    .selected_audio_project()
                    .ok_or("No audio is selected.")?
                    .at_zero(),
            )
        } else {
            None
        };
        let project = editor.session.project.borrow().clone();
        let mut dialog = Dialog::new("Export", vec![]);
        dialog.export_page = Some(Box::new(Page {
            project,
            selected_audio,
            values: if selection {
                json!({"kind":"audio"})
            } else {
                json!({})
            },
            filename: String::new(),
        }));
        dialog.update_export(&Value::Null);
        self.ui.push_modal(dialog);
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn choose_export(&mut self) -> Result<(), String> {
        let page = self
            .ui
            .dialog
            .as_ref()
            .and_then(|d| d.export_page.as_ref())
            .expect("export page");
        let request = page.request()?;
        let path = project::active_project_path().with_file_name(&page.filename);
        let dialog = nori_sys::FileDialog::new()
            .set_title(request.title())
            .add_filter(request.title(), &[request.extension()]);
        self.choose_file(
            PathAction::Export(request.extension()),
            dialog,
            nori_sys::Selection::Save,
            Some(&path),
        );
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn begin_export(&mut self, destination: PathBuf) -> Result<(), String> {
        let page = self
            .ui
            .modal_parents
            .last()
            .and_then(|d| d.export_page.as_ref())
            .ok_or("Export page closed")?;
        let request = page.request()?;
        let page = self
            .ui
            .modal_parents
            .pop()
            .and_then(|d| d.export_page)
            .expect("checked export page");
        let preferences = preferences::snapshot(&self.preferences);
        let proxy = self.proxy.clone();
        self.export = Some(request.start(
            page.project,
            page.selected_audio,
            destination,
            move || {
                let _ = proxy.send_event(Event::Wake);
            },
            move |project, configuration, cancelled, progress| {
                #[cfg(target_os = "macos")]
                {
                    backend::export_configured(
                        project,
                        configuration,
                        preferences.temporal_decoder_pool_size as usize,
                        cancelled,
                        progress,
                    )
                }
                #[cfg(target_os = "android")]
                {
                    let path = configuration.common.path.clone();
                    backend::export_project(
                        project,
                        configuration.common,
                        preferences.temporal_decoder_pool_size as usize,
                        &mut || std::fs::File::create(&path).map_err(|error| error.to_string()),
                        cancelled,
                        progress,
                    )
                }
                #[cfg(any(target_os = "linux", windows))]
                backend::export_project(
                    project,
                    backend::configure(
                        configuration,
                        backend::RenderResourceConfig {
                            maximum_temporal_decoders: preferences.temporal_decoder_pool_size
                                as usize,
                            gpu_host_memory_gib: preferences.gpu_host_memory_gib,
                        },
                    ),
                    cancelled,
                    progress,
                )
            },
        )?);
        self.ui.dialog = Some(Dialog::new(
            commands::EXPORT_PROGRESS_TITLE,
            vec![Choice::new("Cancel export", Command::CancelExport)],
        ));
        Ok(())
    }
}
