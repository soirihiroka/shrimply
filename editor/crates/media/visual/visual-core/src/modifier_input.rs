use std::{
    borrow::Cow,
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    path::Path,
    sync::Arc,
    time::Duration,
};

use cached::stores::LruCache;
use rusqlite::{Connection, params};
use shrimply_project_document::project::{ItemAddress, Project, TrackMut, VideoItem};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CaptureBranch {
    #[default]
    Normal,
    Item,
    Host,
}

pub fn capture_branch(target: &ItemAddress, address: &ItemAddress) -> CaptureBranch {
    if target == address {
        CaptureBranch::Item
    } else if target.sequence_path().starts_with(address.sequence_path())
        && target.sequence_path().get(address.sequence_path().len()) == Some(&address.item_id())
    {
        CaptureBranch::Host
    } else {
        CaptureBranch::Normal
    }
}

/// Modifier inputs include the source transform and preceding modifiers, but
/// exclude clip compositing and transitions. Ancestor hosts only carry timing.
/// Normalize a local render item, retaining the original project for expressions
/// and external masks. Preserve property IDs so repeated captures remain stable.
pub fn capture_item(mut item: Cow<'_, VideoItem>, branch: CaptureBranch) -> Cow<'_, VideoItem> {
    if branch == CaptureBranch::Normal {
        return item;
    }
    use shrimply_property_model::timeline_value::TimelineBase;
    let value = item.to_mut();
    value.compositing.opacity.base = TimelineBase::Const(1.0);
    value.compositing.opacity.expression = None;
    value.compositing.blend_mode.base = TimelineBase::Const(Default::default());
    value.compositing.blend_mode.expression = None;
    value.compositing.alpha_mask = None;
    value.motion_blur.enabled = false;
    value.transitions = Default::default();
    if branch == CaptureBranch::Host {
        value.modifiers.clear();
        value.alpha_mask_video = None;
    }
    item
}

pub fn render_input_project(
    project: &Project,
    address: &ItemAddress,
    modifier_index: usize,
) -> Result<Project, String> {
    let mut render_project = project.clone();
    render_project.format_version = 0;
    render_project.name.clear();
    render_project.expanded_sequence_paths.clear();
    render_project.cursor_position = None;
    render_project.timeline_zoom = None;
    render_project.preview_guides = Box::default();
    let target_item_id = address.item_id();
    let TrackMut::Video(track) = render_project
        .track_mut(&address.track())
        .ok_or_else(|| "modifier input track no longer exists".to_string())?
    else {
        return Err("modifier input requires a video track".to_string());
    };
    for item in &mut track.items {
        if item
            .transitions
            .to_next
            .as_ref()
            .is_some_and(|transition| transition.target_item_id == target_item_id)
        {
            item.transitions.to_next = None;
        }
    }
    render_project
        .video_item_mut(address)
        .ok_or_else(|| "modifier input item no longer exists".to_string())?
        .modifiers
        .truncate(modifier_index);
    Ok(render_project)
}

pub(crate) fn render_input_hash(
    render_project: &Project,
    address: &ItemAddress,
    prompt_signature: u64,
) -> u64 {
    let mut hasher = DefaultHasher::new();
    serde_json::to_vec(render_project)
        .expect("serialize modifier render input project")
        .hash(&mut hasher);
    let mut assets: Vec<_> = render_project
        .assets()
        .into_iter()
        .map(|asset| (asset.path().to_path_buf(), asset.snapshot().ok()))
        .collect();
    assets.sort_unstable_by(|left, right| left.0.cmp(&right.0));
    assets.hash(&mut hasher);
    address.hash(&mut hasher);
    prompt_signature.hash(&mut hasher);
    hasher.finish()
}

pub(crate) struct MaskStore<T> {
    pub memory: LruCache<(String, i64), Arc<[T]>>,
    pub connection: Connection,
}

impl<T> MaskStore<T> {
    pub fn open(path: &Path, memory_frames: usize, label: &str) -> Result<Self, String> {
        fs::create_dir_all(path.parent().unwrap_or_else(|| Path::new(".")))
            .map_err(|error| format!("create {label} cache directory: {error}"))?;
        let connection =
            Connection::open(path).map_err(|error| format!("open {label} mask cache: {error}"))?;
        connection
            .busy_timeout(Duration::from_secs(5))
            .map_err(|error| format!("configure {label} cache timeout: {error}"))?;
        connection
            .execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")
            .map_err(|error| format!("configure {label} mask cache: {error}"))?;
        Ok(Self {
            memory: LruCache::builder()
                .max_size(memory_frames)
                .build()
                .expect("valid mask memory cache size"),
            connection,
        })
    }

    pub fn clear_key(&mut self, key: &str, label: &str) -> Result<(), String> {
        self.memory.retain(|(stored, _), _| stored != key);
        let tx = self
            .connection
            .transaction()
            .map_err(|error| format!("begin {label} cache reset: {error}"))?;
        tx.execute("DELETE FROM analyses WHERE cache_key = ?1", params![key])
            .and_then(|_| tx.execute("DELETE FROM masks WHERE cache_key = ?1", params![key]))
            .map_err(|error| format!("reset {label} mask cache: {error}"))?;
        tx.commit()
            .map_err(|error| format!("commit {label} cache reset: {error}"))
    }
}
