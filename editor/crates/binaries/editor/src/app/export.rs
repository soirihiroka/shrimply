use super::{
    settings::{
        self, NumberTarget,
        model::{Group, Row},
    },
    *,
};
use serde_json::{Value, json};
use shrimply_timeline::ExportSelection;

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("")
}

fn items(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}
#[cfg(target_os = "android")]
use shrimply_export::android as backend;
#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
use shrimply_export::desktop as backend;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_export::project;
use shrimply_export::{
    media::{Request, Source},
    video::settings::schema_for,
};
#[cfg(target_arch = "wasm32")]
mod backend {
    use shrimply_export::video::settings::Encoders;
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(raw_module = "./media.js")]
    extern "C" {
        fn web_encoders() -> Option<String>;
    }

    pub fn settings_backend() -> &'static Encoders {
        static ENCODERS: std::sync::OnceLock<Encoders> = std::sync::OnceLock::new();
        if let Some(encoders) = ENCODERS.get() {
            return encoders;
        }
        if let Some(json) = web_encoders() {
            return ENCODERS
                .get_or_init(|| Encoders::browser(serde_json::from_str(&json).unwrap()));
        }
        static CPU: std::sync::LazyLock<Encoders> =
            std::sync::LazyLock::new(|| Encoders::browser(serde_json::Value::Null));
        &CPU
    }
}

pub(super) struct Page {
    pub(super) source: Source,
    pub(super) values: Value,
    pub(super) filename: String,
}

impl Page {
    pub(super) fn request(&self) -> Result<Request, String> {
        Request::parse(
            &self.source.timeline,
            &self.values,
            backend::settings_backend(),
        )
    }
}

impl Dialog {
    pub(super) fn update_export(&mut self, change: Option<(&str, &Value)>) {
        let page = self.export_page.as_mut().expect("export page");
        if let Some((id, value)) = change {
            page.values[id] = value.clone();
        }
        let mut schema = schema_for(
            &page.source.timeline,
            backend::settings_backend(),
            Some(&page.values),
        );
        page.filename = text(&schema, "filename").into();
        page.values = schema["values"].take();
        self.choices.clear();
        let fields = schema["fields"].take();
        let fields = items(&fields);
        let groups = items(&schema["groups"])
            .iter()
            .filter(|g| g["visible"] == true)
            .map(|group| {
                let rows = fields
                    .iter()
                    .filter(|f| f["visible"] == true && f["group"] == group["label"])
                    .map(|field| export_row(field, &mut self.choices))
                    .collect();
                Group::new(text(group, "label"), rows)
            })
            .collect();
        self.choices.push(
            Choice::new(text(&schema, "submit_label"), Command::ChooseExport)
                .primary()
                .selector("export"),
        );
        self.panel = Some(settings::Panel {
            groups,
            ..settings::Panel::standalone(settings::Page::Export)
        });
    }
}

fn export_row(field: &Value, choices: &mut Vec<Choice>) -> Row {
    let id = text(field, "id");
    let title = text(field, "label");
    let subtitle = text(field, "subtitle");
    let enabled = field["enabled"] != false;
    let value = &field["value"];
    match text(field, "widget") {
        "toggle" => {
            let checked = *value == true;
            let choice = Choice::new(title, Command::ExportSet(id.into(), json!(!checked)))
                .selected(checked)
                .enabled(enabled)
                .selector(id)
                .push_to(choices);
            Row::toggle(title, subtitle, choice, checked)
        }
        "choice" => {
            let selected = value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_owned);
            let mut display = "";
            let options = items(&field["choices"])
                .iter()
                .map(|item| {
                    let chosen = item["value"] == selected;
                    let label = text(item, "label");
                    if chosen {
                        display = label;
                    }
                    Choice::new(label, Command::ExportSet(id.into(), item["value"].clone()))
                        .selected(chosen)
                        .enabled(item["enabled"] != false)
                })
                .collect();
            let choice = Choice::new(display, Command::Options(options))
                .enabled(enabled)
                .selector(id)
                .push_to(choices);
            Row::combo(title, subtitle, choice)
        }
        "number" => {
            let range = &field["range"];
            let frac =
                |v: &Value| panko_core::fraction_from_integer(v.as_i64().expect("export number"));
            let config = shrimply_nori_components::number::NumberConfig {
                minimum: frac(&range[0]),
                maximum: frac(&range[1]),
                drag_step: frac(&range[2]),
                digits: 0,
                ..shrimply_nori_components::number::NumberConfig::new(frac(value))
            };
            Row::spin(
                choices,
                title,
                subtitle,
                Some(id),
                enabled,
                config,
                NumberTarget::Export(id.into()),
            )
        }
        _ => unreachable!("unknown export widget"),
    }
}

impl App {
    pub(super) fn export_set(&mut self, key: &str, value: &Value) {
        if let Some(dialog) = self
            .ui
            .dialog
            .as_mut()
            .filter(|dialog| dialog.export_page.is_some())
        {
            dialog.update_export(Some((key, value)));
        }
    }

    pub(super) fn open_export(&mut self, selection: Option<ExportSelection>) -> Result<(), String> {
        if self.export.is_some() {
            return Err("An export is already running".into());
        }
        let editor = self.active_editor()?;
        let project = editor.session.project.borrow().main_snapshot();
        let (timeline, original) = match selection {
            None => (project, None),
            Some(scope) => (editor.timeline.selected_project(scope)?, Some(project)),
        };
        let (title, values) = match selection {
            None => ("Export", json!({})),
            Some(ExportSelection::Clips) => (
                ContextMenuAction::ExportSelected.label(),
                json!({
                    "include_audio": timeline.audio_tracks.iter().any(|t| !t.items.is_empty()),
                    "include_subtitles": true,
                }),
            ),
            Some(ExportSelection::Audio) => ("Export Selected Audio", json!({"kind":"audio"})),
        };
        let mut dialog = Dialog::new(shrimply_i18n::text(title).trim_end_matches('…'), vec![]);
        dialog.export_page = Some(Box::new(Page {
            source: Source { timeline, original },
            values,
            filename: String::new(),
        }));
        dialog.update_export(None);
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
        let app_settings = app_settings::snapshot(&self.app_settings);
        let proxy = self.proxy.clone();
        self.export = Some(request.start(
            page.source,
            destination,
            move || {
                let _ = proxy.send_event(Event::Wake);
            },
            move |project, configuration, cancelled, progress| {
                #[cfg(target_os = "android")]
                {
                    let path = configuration.common.path.clone();
                    backend::export_project(
                        project,
                        configuration.common,
                        app_settings.temporal_decoder_pool_size as usize,
                        &mut || {
                            use std::os::fd::FromRawFd;
                            let fd =
                                nori_sys::android::call("openOutput", &path.to_string_lossy())?
                                    .and_then(|s| s.parse::<i32>().ok())
                                    .filter(|fd| *fd >= 0)
                                    .ok_or("Android did not open the export destination")?;
                            // ParcelFileDescriptor.detachFd transfers ownership to this File.
                            Ok(unsafe { std::fs::File::from_raw_fd(fd) })
                        },
                        cancelled,
                        progress,
                    )
                }
                #[cfg(not(target_os = "android"))]
                backend::export_project(
                    project,
                    backend::configure(
                        configuration,
                        backend::RenderResourceConfig {
                            maximum_temporal_decoders: app_settings.temporal_decoder_pool_size
                                as usize,
                            gpu_host_memory_gib: app_settings.gpu_host_memory_gib,
                        },
                    ),
                    cancelled,
                    progress,
                )
            },
        )?);
        self.ui.dialog = Some(Dialog::export_progress());
        Ok(())
    }
}
