use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::{QList, QMap, QMapPair_QString_QVariant, QString, QUrl, QVariant};
use serde_json::Value;
use shrimply_cross_ui_core::editor::EditorSession;
use shrimply_editor_state::preferences::{self, SharedPreferences};
use shrimply_export_core::{
    job::{Job, Outcome, Update},
    video::settings,
};
use shrimply_export_core::{json, media::Request, output, project, time_format};
use shrimply_export_cuda as video;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Clone)]
struct Context {
    project: Rc<RefCell<project::Project>>,
    preferences: SharedPreferences,
}

thread_local! {
    static CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) };
}

pub fn install(session: &EditorSession) {
    CONTEXT.with_borrow_mut(|context| {
        assert!(context.is_none(), "Qt export is already installed");
        *context = Some(Context {
            project: session.project.clone(),
            preferences: session.preferences.clone(),
        });
    });
}

fn context() -> Context {
    CONTEXT.with_borrow(|context| {
        context
            .clone()
            .expect("Qt export requires a ready editor session")
    })
}

enum Completion {
    Media {
        paths: Vec<PathBuf>,
        elapsed: Duration,
        kind: &'static str,
    },
    Json(PathBuf),
}

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(bool, busy)]
        #[qproperty(QString, status)]
        #[qproperty(QVariant, progress_rows, cxx_name = "progressRows")]
        #[qproperty(QString, export_form, cxx_name = "exportForm")]
        type ExportBackend = super::ExportBackendRust;

        #[qinvokable]
        #[cxx_name = "resetExport"]
        fn reset_export(self: Pin<&mut ExportBackend>);
        #[qinvokable]
        #[cxx_name = "setExportField"]
        fn set_export_field(self: Pin<&mut ExportBackend>, id: &QString, value: &QString);
        #[qinvokable]
        #[cxx_name = "startExport"]
        fn start_export(self: Pin<&mut ExportBackend>) -> bool;
        #[qinvokable]
        #[cxx_name = "startJson"]
        fn start_json(self: Pin<&mut ExportBackend>) -> bool;
        #[qinvokable]
        fn cancel(self: Pin<&mut ExportBackend>);
        #[qinvokable]
        fn poll(self: Pin<&mut ExportBackend>);
        #[qinvokable]
        fn translate(self: &ExportBackend, key: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "revealLastOutput"]
        fn reveal_last_output(self: Pin<&mut ExportBackend>);

        #[qsignal]
        fn succeeded(self: Pin<&mut ExportBackend>, title: QString);
        #[qsignal]
        fn failed(self: Pin<&mut ExportBackend>, heading: QString, body: QString);
        #[qsignal]
        fn canceled(self: Pin<&mut ExportBackend>);
        #[qsignal]
        #[cxx_name = "openPath"]
        fn open_path(self: Pin<&mut ExportBackend>, url: QUrl);
    }

    impl cxx_qt::Initialize for ExportBackend {}
}

pub struct ExportBackendRust {
    busy: bool,
    status: QString,
    progress_rows: QVariant,
    export_form: QString,
    export_values: Value,
    job: Option<Job<Completion>>,
    last_output: Option<PathBuf>,
}

impl Default for ExportBackendRust {
    fn default() -> Self {
        Self {
            busy: false,
            status: shrimply_i18n_qt::text("Preparing"),
            progress_rows: QVariant::default(),
            export_form: QString::default(),
            export_values: Value::Null,
            job: None,
            last_output: None,
        }
    }
}

impl cxx_qt::Initialize for qobject::ExportBackend {
    fn initialize(self: Pin<&mut Self>) {}
}

impl qobject::ExportBackend {
    pub fn reset_export(mut self: Pin<&mut Self>) {
        assert!(!self.busy, "cannot reset settings during an export");
        self.as_mut().refresh_export_form(None);
    }

    pub fn set_export_field(mut self: Pin<&mut Self>, id: &QString, value: &QString) {
        let id = id.to_string();
        let mut values = self.as_ref().rust().export_values.clone();
        if let Some(field) = values.get_mut(id.as_str())
            && let Ok(value) = serde_json::from_str(&value.to_string())
        {
            *field = value;
            self.as_mut().refresh_export_form(Some(&values));
        }
    }

    fn refresh_export_form(mut self: Pin<&mut Self>, values: Option<&Value>) {
        let context = context();
        let schema =
            settings::schema_for(&context.project.borrow(), video::settings_backend(), values);
        self.as_mut().rust_mut().get_mut().export_values = schema["values"].clone();
        self.set_export_form(QString::from(schema.to_string()));
    }

    pub fn start_export(mut self: Pin<&mut Self>) -> bool {
        if self.busy {
            return false;
        }
        let context = context();
        let project = context.project.borrow().clone();
        let preferences = preferences::snapshot(&context.preferences);
        let request = match Request::parse(
            &project,
            &self.as_ref().rust().export_values,
            video::settings_backend(),
        ) {
            Ok(request) => request,
            Err(error) => {
                self.as_mut().failed(
                    shrimply_i18n_qt::text("Export failed"),
                    QString::from(error),
                );
                return false;
            }
        };
        let extension = request.extension();
        let title = request.title();
        let filter = format!("{} (*.{extension})", extension.to_ascii_uppercase());
        let Some(path) = choose_path(
            &output::default_filename(&project, extension),
            title,
            &filter,
            extension,
        ) else {
            return false;
        };
        let resources = video::RenderResourceConfig {
            maximum_temporal_decoders: preferences.temporal_decoder_pool_size as usize,
            gpu_host_memory_gib: preferences.gpu_host_memory_gib,
        };
        self.as_mut().begin_job(
            Job::spawn(
                move |cancelled, progress| {
                    let started = Instant::now();
                    let kind = request.kind();
                    let paths = request.write(
                        project,
                        path,
                        cancelled,
                        progress,
                        |project, configuration, cancelled, progress| {
                            video::export_project(
                                project,
                                video::configure(configuration, resources),
                                cancelled,
                                progress,
                            )
                        },
                    )?;
                    Ok(Completion::Media {
                        paths,
                        elapsed: started.elapsed(),
                        kind,
                    })
                },
                || {},
            ),
            title,
        )
    }

    pub fn start_json(mut self: Pin<&mut Self>) -> bool {
        if self.busy {
            return false;
        }
        let project = context().project.borrow().clone();
        let path = choose_path(
            &output::default_filename(&project, "json"),
            "Export JSON",
            "JSON files (*.json)",
            "json",
        );
        let Some(path) = path else {
            return false;
        };
        let path = output::ensure_extension(path, "json");
        self.as_mut().begin_job(
            Job::spawn(
                move |_, _| json::export(&project, &path).map(|()| Completion::Json(path)),
                || {},
            ),
            "Exporting JSON",
        )
    }

    pub fn cancel(self: Pin<&mut Self>) {
        if let Some(job) = self.as_ref().rust().job.as_ref() {
            job.cancel();
        }
    }

    pub fn poll(mut self: Pin<&mut Self>) {
        match self
            .as_mut()
            .rust_mut()
            .get_mut()
            .job
            .as_mut()
            .and_then(Job::poll)
        {
            Some(Update::Finished(outcome)) => self.finish(outcome),
            Some(Update::Progress { rows, .. }) => {
                let rows: QList<QVariant> = rows
                    .into_iter()
                    .map(|row| {
                        let fields: QMap<QMapPair_QString_QVariant> = [
                            (
                                QString::from("text"),
                                QVariant::from(&QString::from(row.text)),
                            ),
                            (
                                QString::from("fraction"),
                                row.fraction
                                    .map_or_else(QVariant::default, |value| QVariant::from(&value)),
                            ),
                        ]
                        .into_iter()
                        .collect();
                        QVariant::from(&fields)
                    })
                    .collect();
                self.set_progress_rows(QVariant::from(&rows));
            }
            None => {}
        }
    }

    pub fn translate(&self, key: &QString) -> QString {
        shrimply_i18n_qt::text(&key.to_string())
    }

    pub fn reveal_last_output(mut self: Pin<&mut Self>) {
        let Some(path) = self.as_ref().rust().last_output.clone() else {
            return;
        };
        match shrimply_components_qt::desktop_open::prepare(&path, None) {
            Ok(shrimply_components_qt::desktop_open::Action::Open(path)) => self
                .as_mut()
                .open_path(QUrl::from_local_file(&QString::from(
                    path.to_string_lossy().as_ref(),
                ))),
            Ok(shrimply_components_qt::desktop_open::Action::FocusRevealed(_)) => {}
            Err(error) => self.as_mut().failed(
                shrimply_i18n_qt::text("Could not show exported file"),
                QString::from(error),
            ),
        }
    }

    fn begin_job(
        mut self: Pin<&mut Self>,
        job: Result<Job<Completion>, String>,
        status: &str,
    ) -> bool {
        let job = match job {
            Ok(job) => job,
            Err(error) => {
                self.as_mut().failed(
                    shrimply_i18n_qt::text("Could not export"),
                    QString::from(error),
                );
                return false;
            }
        };
        self.as_mut().rust_mut().get_mut().job = Some(job);
        self.as_mut().set_status(shrimply_i18n_qt::text(status));
        self.as_mut().set_progress_rows(QVariant::default());
        self.as_mut().set_busy(true);
        true
    }

    fn finish(mut self: Pin<&mut Self>, result: Outcome<Completion>) {
        self.as_mut().rust_mut().get_mut().job = None;
        self.as_mut().set_busy(false);
        match result {
            Outcome::Complete(Completion::Media {
                paths,
                elapsed,
                kind,
            }) => {
                self.as_mut().rust_mut().get_mut().last_output = paths.into_iter().next();
                let message = match kind {
                    "video" => shrimply_i18n_qt::text_args(
                        "Video exported in %{duration}",
                        &[("duration", time_format::human_duration(elapsed))],
                    ),
                    "audio" => shrimply_i18n_qt::text("Audio exported"),
                    _ => shrimply_i18n_qt::text("Subtitles exported"),
                };
                self.as_mut().succeeded(message);
            }
            Outcome::Complete(Completion::Json(path)) => {
                self.as_mut().rust_mut().get_mut().last_output = Some(path);
                self.as_mut()
                    .succeeded(shrimply_i18n_qt::text("JSON exported"));
            }
            Outcome::Cancelled => self.as_mut().canceled(),
            Outcome::Failed(error) => self.as_mut().failed(
                shrimply_i18n_qt::text("Could not export"),
                QString::from(error),
            ),
        }
    }
}

fn choose_path(name: &str, title: &str, filter: &str, suffix: &str) -> Option<PathBuf> {
    let url = shrimply_application_qt::save_file_dialog(
        &QUrl::from_local_file(&QString::from(name)),
        &shrimply_i18n_qt::text(title),
        &shrimply_i18n_qt::text(filter),
        &QString::from(suffix),
    );
    (url.is_local_file() && !url.is_empty())
        .then(|| PathBuf::from(url.to_local_file_or_default().to_string()))
}
