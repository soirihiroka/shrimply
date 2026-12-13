//! Read-only bridge from render-owned preparation to reflected editor controls.
//! Observations never own workers, so UI reads and teardown cannot join a runtime.
#[cfg(target_arch = "wasm32")]
pub use super::Snapshot;
use super::Viewport;
pub use ebi_core::reflection::Declaration;
pub use ebi_core::{Diagnostic, ReflectedInput, Type, Unit, Value, math, reflection::Schema};
pub use ebi_data::to_json;
pub use ebi_runtime::ebi_lang;
use shrimply_project_document::project::{VideoItem, VideoItemContent};
use std::collections::{BTreeMap, BTreeSet};

pub fn schema(prepared: &ebi_lang::Prepared) -> Result<Schema, String> {
    Schema::new(
        &prepared.source,
        prepared
            .reflected
            .iter()
            .map(|input| input.declaration.clone()),
    )
    .map_err(|e| e.to_string())
}

pub fn effective_inputs(
    prepared: &ebi_lang::Prepared,
    parameters: &BTreeMap<String, serde_json::Value>,
) -> Result<Vec<ReflectedInput>, String> {
    let supplied = schema(prepared)?
        .normalize(parameters, validate)
        .map_err(|e| e.to_string())?;
    Ok(prepared
        .reflected
        .iter()
        .cloned()
        .map(|mut input| {
            input.value = supplied.get(&input.key).unwrap_or(&input.default).clone();
            input
        })
        .collect())
}

fn validate(ty: &Type, value: &serde_json::Value) -> Result<Value, String> {
    ebi_data::validate(value, ty, Default::default())
}

pub fn set(
    item: &mut VideoItem,
    prepared: &ebi_lang::Prepared,
    key: &str,
    value: Option<serde_json::Value>,
) -> Result<bool, String> {
    match value {
        Some(value) => patch(
            item,
            prepared,
            &BTreeMap::from([(key.to_owned(), value)]),
            &[],
        ),
        None => patch(item, prepared, &BTreeMap::new(), &[key.to_owned()]),
    }
}

/// Validate an atomic override patch; null is a value, reset is explicit.
pub fn patch(
    item: &mut VideoItem,
    prepared: &ebi_lang::Prepared,
    parameters: &BTreeMap<String, serde_json::Value>,
    reset_keys: &[String],
) -> Result<bool, String> {
    let schema = schema(prepared)?;
    let normalized = schema
        .normalize(parameters, validate)
        .map_err(|e| e.to_string())?;
    let encoded = normalized
        .iter()
        .map(|(key, value)| Ok((key.clone(), to_json(value)?)))
        .collect::<Result<BTreeMap<_, _>, String>>()?;
    let VideoItemContent::Ebi(settings) = &mut item.content else {
        return Err("reflection edit requires a Ebi clip".into());
    };
    let mut resets = BTreeSet::new();
    for key in reset_keys {
        let canonical = match schema.declaration(key) {
            Ok(declaration) => declaration.key.clone(),
            Err(_) if settings.parameters.contains_key(key) => key.clone(),
            Err(error) => return Err(error.to_string()),
        };
        if encoded.contains_key(&canonical) {
            return Err(format!(
                "reflected input '{canonical}' cannot be set and reset in the same patch"
            ));
        }
        if !resets.insert(canonical) {
            return Err(format!("reflected input '{key}' was reset more than once"));
        }
    }
    let mut changed = false;
    settings.parameters.retain(|key, _| {
        let keep = !resets.contains(key);
        changed |= !keep;
        keep
    });
    for (key, value) in encoded {
        if settings.parameters.get(&key) != Some(&value) {
            settings.parameters.insert(key, value);
            changed = true;
        }
    }
    Ok(changed)
}

pub fn viewport(width: u32, height: u32, rate: ebi_core::Fraction) -> Viewport {
    Viewport {
        width,
        height,
        rate,
        ..Default::default()
    }
}

pub fn parameter_json(input: &ReflectedInput) -> Result<serde_json::Value, String> {
    Ok(serde_json::json!({
        "key": input.key,
        "name": input.name,
        "label": input.label,
        "source": input.source,
        "span": input.span,
        "type_name": input.ty.to_string(),
        "type_info": input.ty,
        "default": to_json(&input.default)?,
        "value": to_json(&input.value)?,
    }))
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) use native::publish;
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::super::{
        PREPARATION_TIMEOUT, events, managed_files, open_runtime, wait_for_preparation,
    };
    use super::*;
    use ebi_core::cache::Cache;
    pub use ebi_runtime::{Observation, Snapshot};
    use shrimply_project_document::{
        project::{CanvasSize, ProjectSources},
        source_events::ClipContext,
    };
    use std::{
        path::{Path, PathBuf},
        sync::{Arc, Mutex, OnceLock, Weak, atomic::AtomicBool, mpsc},
        time::Instant,
    };

    const MAX_SOURCES: usize = 256;
    const MAX_INDEX_BYTES: usize = 1024 * 1024;

    struct Published {
        path: PathBuf,
        observation: Weak<Observation>,
    }

    static SOURCES: OnceLock<Mutex<Cache<uuid::Uuid, Published>>> = OnceLock::new();

    fn sources() -> &'static Mutex<Cache<uuid::Uuid, Published>> {
        SOURCES.get_or_init(|| Mutex::new(Cache::new(MAX_INDEX_BYTES, MAX_SOURCES)))
    }

    pub(crate) fn publish(item: &VideoItem, observation: &Arc<Observation>) {
        let path = item.source_path().to_owned();
        let bytes = std::mem::size_of::<Published>() + path.as_os_str().len();
        sources()
            .lock()
            .expect("Ebi reflection sources poisoned")
            .insert(
                item.id,
                Arc::new(Published {
                    path,
                    observation: Arc::downgrade(observation),
                }),
                bytes,
            );
    }

    pub fn observation(item_id: uuid::Uuid, path: &Path) -> Option<Arc<Observation>> {
        let source = sources()
            .lock()
            .expect("Ebi reflection sources poisoned")
            .get(&item_id)?;
        (source.path == path)
            .then(|| source.observation.upgrade())
            .flatten()
    }

    /// One inspector-owned discovery worker. Dropping it closes the command channel;
    /// worker shutdown and Runtime joins happen on that worker, never on the UI thread.
    pub struct Discovery {
        item_id: uuid::Uuid,
        path: PathBuf,
        viewport: Viewport,
        files: Option<ProjectSources>,
        inputs: Arc<Mutex<ClipContext>>,
        publication: Arc<events::Publication>,
        notify: mpsc::SyncSender<()>,
        result: Arc<Mutex<Result<Option<Arc<Observation>>, String>>>,
    }

    impl Discovery {
        pub fn new(item: &VideoItem, viewport: Viewport) -> Result<Self, String> {
            Self::for_project(item, viewport, None)
        }

        pub fn for_project(
            item: &VideoItem,
            viewport: Viewport,
            files: Option<&ProjectSources>,
        ) -> Result<Self, String> {
            let canvas = CanvasSize {
                width: viewport.width,
                height: viewport.height,
            };
            let clip = ClipContext::for_item(item, canvas)
                .ok_or("reflection discovery requires a Ebi clip")?;
            let path = item.source_path().to_owned();
            let files = managed_files(item, files)?.cloned();
            let inputs = Arc::new(Mutex::new(clip));
            let publication = Arc::new(events::Publication::default());
            let result = Arc::new(Mutex::new(Ok(None)));
            let (notify, receiver) = mpsc::sync_channel(1);
            std::thread::Builder::new()
                .name("ebi-inspector".into())
                .spawn({
                    let (path, files, viewport) = (path.clone(), files.clone(), viewport.clone());
                    let (inputs, publication, result) =
                        (inputs.clone(), publication.clone(), result.clone());
                    move || {
                        let fail = |error| {
                            *result.lock().expect("Ebi inspector result poisoned") = Err(error);
                        };
                        let runtime = match open_runtime(&path, files.as_ref(), viewport) {
                            Ok(runtime) => runtime,
                            Err(error) => return fail(error),
                        };
                        let configure = || {
                            let clip = inputs
                                .lock()
                                .expect("Ebi inspector inputs poisoned")
                                .clone();
                            runtime.set_time_extent(Some(clip.time_extent().seconds))?;
                            runtime.set_inputs(clip.parameters().clone())?;
                            publication.configure_clip(clip, runtime.snapshot().requested_inputs);
                            Ok::<_, String>(())
                        };
                        if let Err(error) = configure() {
                            return fail(error);
                        }
                        *result.lock().expect("Ebi inspector result poisoned") =
                            Ok(Some(Arc::new(runtime.observe())));
                        while receiver.recv().is_ok() {
                            while receiver.try_recv().is_ok() {}
                            if let Err(error) = configure() {
                                return fail(error);
                            }
                        }
                    }
                })
                .map_err(|e| format!("could not start reflection discovery: {e}"))?;
            Ok(Self {
                item_id: item.id,
                path,
                viewport,
                files,
                inputs,
                publication,
                notify,
                result,
            })
        }

        pub fn matches_project(
            &self,
            item: &VideoItem,
            viewport: &Viewport,
            files: Option<&ProjectSources>,
        ) -> bool {
            self.item_id == item.id
                && self.path == item.source_path()
                && &self.viewport == viewport
                && managed_files(item, files).is_ok_and(|files| files == self.files.as_ref())
        }

        pub fn configure(&self, item: &VideoItem) -> Result<(), String> {
            let mut inputs = self.inputs.lock().expect("Ebi inspector inputs poisoned");
            let canvas = CanvasSize {
                width: self.viewport.width,
                height: self.viewport.height,
            };
            if inputs.matches(item, canvas) {
                return Ok(());
            }
            *inputs = ClipContext::for_item(item, canvas)
                .ok_or("reflection discovery requires a Ebi clip")?;
            drop(inputs);
            match self.notify.try_send(()) {
                Ok(()) | Err(mpsc::TrySendError::Full(())) => Ok(()),
                Err(mpsc::TrySendError::Disconnected(())) => {
                    Err("Ebi reflection discovery worker stopped".into())
                }
            }
        }

        pub fn observation(&self) -> Result<Option<Arc<Observation>>, String> {
            self.result
                .lock()
                .expect("Ebi inspector result poisoned")
                .clone()
        }

        pub fn snapshot(&self) -> Result<Option<Snapshot>, String> {
            Ok(self.observation()?.map(|observation| {
                let state = observation.snapshot();
                self.publication.update(&state);
                state
            }))
        }
    }

    /// Value inspection refreshes changed defaults; schema inspection reuses valid source types.
    #[derive(Clone, Copy)]
    pub enum Inspection {
        Values,
        Schema,
    }

    /// Headless metadata queries use the same background preparation as preview.
    pub fn inspect(
        item: &VideoItem,
        viewport: Viewport,
        canceled: &AtomicBool,
        inspection: Inspection,
    ) -> Result<Snapshot, String> {
        inspect_project(item, viewport, canceled, inspection, None)
    }

    pub fn inspect_project(
        item: &VideoItem,
        viewport: Viewport,
        canceled: &AtomicBool,
        inspection: Inspection,
        files: Option<&ProjectSources>,
    ) -> Result<Snapshot, String> {
        let VideoItemContent::Ebi(settings) = &item.content else {
            return Err("reflection inspection requires a Ebi clip".into());
        };
        let files = managed_files(item, files)?;
        let path = item.source_path();
        if let Some(observation) = observation(item.id, path) {
            let state = observation.snapshot();
            if let Some(prepared) = &state.prepared {
                // Invalid overrides still need their verified schema so they can be repaired.
                let same_inputs = matches!(inspection, Inspection::Schema)
                    || match effective_inputs(prepared, &settings.parameters) {
                        Ok(inputs) => inputs
                            .iter()
                            .zip(prepared.reflected.iter())
                            .all(|(current, applied)| current.value == applied.value),
                        Err(_) => true,
                    };
                if same_inputs
                    && prepared.animation.width == viewport.width
                    && prepared.animation.height == viewport.height
                    && prepared.animation.rate == viewport.rate
                    && prepared.animation.dpi == viewport.dpi
                    && if let Some(files) = files {
                        prepared.validate_dependencies(files).is_ok()
                    } else {
                        let parent = path
                            .parent()
                            .filter(|p| !p.as_os_str().is_empty())
                            .unwrap_or(Path::new("."));
                        prepared
                            .validate_dependencies(&ebi_lang::FileSources::new(parent)?)
                            .is_ok()
                    }
                {
                    return Ok(state);
                }
            }
        }
        let runtime = open_runtime(path, files, viewport)?;
        runtime.set_inputs(settings.parameters.clone())?;
        let deadline = Instant::now() + PREPARATION_TIMEOUT;
        let label = "Ebi reflection preparation";
        let mut state = wait_for_preparation(&runtime, Some(canceled), deadline, label)?;
        if state.prepared.is_none()
            && !settings.parameters.is_empty()
            && state
                .diagnostic
                .as_ref()
                .is_some_and(|error| error.code == "S302")
        {
            // A bad persisted override must not prevent discovering the schema needed to repair it.
            let invalid_overrides = state.diagnostic;
            runtime.set_inputs(BTreeMap::new())?;
            state = wait_for_preparation(&runtime, Some(canceled), deadline, label)?;
            if state.prepared.is_some() {
                state.diagnostic = invalid_overrides;
            }
        }
        Ok(state)
    }
}
