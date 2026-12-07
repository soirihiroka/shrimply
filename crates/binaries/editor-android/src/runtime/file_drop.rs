//! Android transfers document descriptors; the shared Scene owns drop semantics.
use super::Runtime;
use serde_json::{Value, json};
use shrimply_media_import::OwnedFile;
use shrimply_timeline_nori::import_queue::BatchId;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

pub(super) struct BinInput {
    path: PathBuf,
    name: String,
    source: Option<fs::File>,
}

impl BinInput {
    pub(super) fn new(request: &Value, source: Option<fs::File>) -> Result<Self, String> {
        let path = PathBuf::from(
            request["path"]
                .as_str()
                .ok_or("File selection requires a path")?,
        );
        let name = request["name"]
            .as_str()
            .or_else(|| path.file_name().and_then(|name| name.to_str()))
            .ok_or("File selection requires a name")?
            .to_owned();
        Ok(Self { path, name, source })
    }
}

struct BinFile {
    path: PathBuf,
    _directory: Arc<tempfile::TempDir>,
}

impl AsRef<Path> for BinFile {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

pub(super) struct Session {
    id: String,
    destination: Option<shrimply_timeline_nori::import_queue::Destination>,
    files: Vec<OwnedFile>,
    bin_inputs: Vec<BinInput>,
    remux: Option<BatchId>,
}

impl Runtime {
    pub(super) fn queue_bin_inputs(
        &self,
        inputs: Vec<BinInput>,
        replace: Option<&str>,
    ) -> Result<(), String> {
        let inspector = self.inspector.as_ref().ok_or("Open the Media Bin first")?;
        let parent = self
            .backend
            .path()
            .ok_or("Open a project first")?
            .parent()
            .expect("project directory")
            .to_owned();
        let stage = move || {
            let directory = Arc::new(
                tempfile::Builder::new()
                    .prefix(".media-bin-")
                    .tempdir_in(parent)
                    .map_err(|error| format!("Could not stage Media Bin files: {error}"))?,
            );
            inputs
                .into_iter()
                .map(|input| {
                    let staged = shrimply_media_import::stage_source_in(
                        &input.path,
                        input.source,
                        &input.name,
                        directory.path(),
                    )?;
                    Ok(BinFile {
                        path: staged.path,
                        _directory: directory.clone(),
                    })
                })
                .collect::<Result<Vec<_>, String>>()
        };
        match replace {
            Some(token) => inspector.replace_media_file_from(token, move || {
                stage()?
                    .pop()
                    .ok_or_else(|| "Choose a replacement file".into())
            }),
            None => inspector.add_bin_files_from(stage),
        }
    }

    pub(super) fn file_drop_request(
        &mut self,
        request: &Value,
        source: Option<fs::File>,
    ) -> Result<Value, String> {
        let operation = request["op"].as_str().expect("validated drop operation");
        if operation == "file_drop_begin" {
            if self.file_drop.is_some() {
                return Err("Finish the current file drop first".into());
            }
            let scene = self.timeline.as_ref().ok_or("Open a project first")?;
            let destination = if request["media_bin"] == true {
                None
            } else {
                Some(scene.external_files_destination(drop_point(request)?)?)
            };
            let id = uuid::Uuid::new_v4().to_string();
            self.file_drop = Some(Session {
                id: id.clone(),
                destination,
                files: Vec::new(),
                bin_inputs: Vec::new(),
                remux: None,
            });
            return Ok(json!({"id": id}));
        }
        if operation == "file_drop_project_file" {
            let payload = request["payload"].as_str().ok_or("Missing project file")?;
            let point = drop_point(request)?.ok_or("Missing timeline drop position")?;
            self.timeline
                .as_mut()
                .ok_or("Open a project first")?
                .drop_project_files(payload, point)?;
            return Ok(json!({}));
        }
        if operation == "file_drop_project_preview" {
            let scene = self.timeline.as_mut().ok_or("Open a project first")?;
            if let (Some(payload), Some(point)) =
                (request["payload"].as_str(), drop_point(request)?)
            {
                scene.update_project_file_preview(payload, point);
            } else {
                scene.clear_drop_preview();
            }
            return Ok(json!({}));
        }
        let session = self.file_drop.as_ref().ok_or("The file drop is closed")?;
        if request["id"].as_str() != Some(session.id.as_str()) {
            return Err("The file drop changed; drop the files again".into());
        }
        match operation {
            "file_drop_file" => {
                if session.remux.is_some() {
                    return Err("The file drop is already being imported".into());
                }
                let input = BinInput::new(request, source)?;
                if session.destination.is_none() {
                    self.file_drop
                        .as_mut()
                        .expect("validated drop session")
                        .bin_inputs
                        .push(input);
                    return Ok(json!({}));
                }
                shrimply_media_import::file_kind(Path::new(&input.name))
                    .ok_or("unsupported file type")?;
                let directory = self
                    .backend
                    .path()
                    .ok_or("Open a project first")?
                    .parent()
                    .expect("project directory")
                    .join("media/dropped")
                    .join(&session.id)
                    .join(session.files.len().to_string());
                let staged = shrimply_media_import::stage_source_in(
                    &input.path,
                    input.source,
                    &input.name,
                    &directory,
                )?;
                if !staged.created {
                    return Err("The drop contains duplicate files".into());
                }
                self.file_drop
                    .as_mut()
                    .expect("validated drop session")
                    .files
                    .push(OwnedFile::new(staged.path));
                Ok(json!({}))
            }
            "file_drop_commit" => {
                let mut session = self.file_drop.take().expect("validated drop session");
                if session.remux.is_some() {
                    self.file_drop = Some(session);
                    return Err("The file drop is already being imported".into());
                }
                let Some(destination) = session.destination.take() else {
                    self.queue_bin_inputs(session.bin_inputs, None)?;
                    return Ok(json!({}));
                };
                let started = self
                    .timeline
                    .as_mut()
                    .ok_or("Open a project first")?
                    .enqueue_external_owned_files(
                        std::mem::take(&mut session.files),
                        destination,
                    )?;
                if started.needs_remux {
                    session.remux = Some(started.batch);
                    self.file_drop = Some(session);
                    Ok(crate::project::remux_confirmation())
                } else {
                    Ok(json!({}))
                }
            }
            "file_drop_cancel" | "file_drop_remux" => {
                let accepted = operation == "file_drop_remux"
                    && request["accepted"]
                        .as_bool()
                        .ok_or("remux requires a boolean")?;
                let session = self.file_drop.take().expect("validated drop session");
                if let Some(batch) = session.remux {
                    self.timeline
                        .as_mut()
                        .ok_or("Open a project first")?
                        .confirm_import_remux(batch, accepted)?;
                }
                Ok(json!({}))
            }
            _ => unreachable!("validated drop operation"),
        }
    }
}

fn drop_point(request: &Value) -> Result<Option<panko::Vec2>, String> {
    request
        .get("point")
        .map(|point| {
            let x = point["x"]
                .as_f64()
                .ok_or("drop requires a valid x position")?;
            let y = point["y"]
                .as_f64()
                .ok_or("drop requires a valid y position")?;
            let point = panko::vec2(x as f32, y as f32);
            point
                .is_finite()
                .then_some(point)
                .ok_or_else(|| "Invalid timeline drop position".into())
        })
        .transpose()
}
