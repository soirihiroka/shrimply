//! Client-side mesh device registry and active shared live-session state.
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use shrimply_project_protocol::{
    LivePlaybackOwner, LiveRecordingRequest, LiveRecordingSessionState, LiveSessionSummary,
    MeshHostDevices,
};
use shrimply_project_types::{LiveDeviceDescriptor, LiveMediaKind};
use uuid::Uuid;

#[cfg(not(target_arch = "wasm32"))]
use crate::ProjectClient;

#[derive(Clone, Default)]
pub struct MeshSnapshot {
    pub connected: bool,
    pub local_host_id: String,
    pub local_host_name: String,
    pub project_id: Option<Uuid>,
    #[cfg(not(target_arch = "wasm32"))]
    pub client: Option<ProjectClient>,
    pub hosts: Vec<MeshHostDevices>,
    pub local_devices: Arc<[LiveDeviceDescriptor]>,
    pub device_revision: u64,
    pub active_sessions: Vec<LiveSessionSummary>,
    pub live_recordings: Vec<LiveRecordingSessionState>,
    pub local_participant: Uuid,
    pub live_playback: Vec<LivePlaybackOwner>,
    recording_requests: Vec<LiveRecordingRequest>,
}

impl MeshSnapshot {
    pub fn playback_owner(&self, item_id: Uuid) -> Option<&LivePlaybackOwner> {
        self.live_playback
            .iter()
            .find(|owner| owner.clip.item_id == item_id)
    }

    pub fn devices(
        &self,
        media: LiveMediaKind,
    ) -> impl Iterator<Item = (Option<&MeshHostDevices>, &LiveDeviceDescriptor)> {
        let local = self.local_devices.iter().map(|device| (None, device));
        let remote = self
            .hosts
            .iter()
            .filter(|host| host.host_id != self.local_host_id)
            .flat_map(|host| host.devices.iter().map(move |device| (Some(host), device)));
        local
            .chain(remote)
            .filter(move |(_, device)| device.media == media)
    }

    pub fn device(
        &self,
        media: LiveMediaKind,
        host_id: Option<&str>,
        device_id: Option<&str>,
    ) -> Option<&LiveDeviceDescriptor> {
        self.devices(media)
            .filter(|(host, _)| {
                host.map(|host| host.host_id.as_str())
                    == host_id.filter(|id| *id != self.local_host_id)
            })
            .map(|(_, device)| device)
            .find(|device| match (media, device_id) {
                (_, Some(id)) => device.id == id,
                (LiveMediaKind::Video, None) => {
                    device.id != shrimply_project_types::SCREEN_DEVICE_ID
                }
                (LiveMediaKind::Audio, None) => device.id.is_empty(),
            })
    }
}

fn same_devices(left: &[LiveDeviceDescriptor], right: &[LiveDeviceDescriptor]) -> bool {
    left.len() == right.len()
        && left.iter().zip(right).all(|(a, b)| {
            a.id == b.id
                && a.name == b.name
                && a.media == b.media
                && a.device_type == b.device_type
                && a.features.len() == b.features.len()
                && a.features.iter().zip(&b.features).all(|(a, b)| {
                    a.id == b.id
                        && a.label == b.label
                        && a.kind == b.kind
                        && a.read_only == b.read_only
                        && a.keyframeable == b.keyframeable
                        && a.auto_feature_id == b.auto_feature_id
                })
        })
}

fn capture_sizes(sessions: &[LiveSessionSummary]) -> impl Iterator<Item = (Uuid, &str, [u32; 2])> {
    sessions.iter().filter_map(|session| {
        Some((
            session.item_id,
            session.host_id.as_str(),
            session.capture_size()?,
        ))
    })
}

/// New Live items in shared projects default to recording on their creator's device.
pub fn bind_new_clip(
    project: &mut shrimply_project_document::Project,
    address: &shrimply_project_document::project::ItemAddress,
) {
    let Some(host_id) = ({
        let mesh = lock_state();
        mesh.project_id.map(|_| mesh.local_host_id.clone())
    }) else {
        return;
    };
    let clip = match address.kind() {
        shrimply_project_document::project::ItemKind::Video => project
            .video_item_mut(address)
            .and_then(|item| item.live_item_mut()),
        shrimply_project_document::project::ItemKind::Audio => project
            .audio_item_mut(address)
            .and_then(|item| item.live_item_mut()),
        _ => None,
    };
    if let Some(clip) = clip {
        clip.source.device.host_id = Some(host_id);
    }
}

pub fn set_local_host_name(name: String) {
    if !name.trim().is_empty() {
        let mut mesh = lock_state();
        if mesh.local_host_name != name {
            mesh.local_host_name = name;
            mesh.device_revision = mesh.device_revision.wrapping_add(1);
        }
    }
}

pub fn set_local_devices(devices: Arc<[LiveDeviceDescriptor]>) {
    let mut guard = lock_state();
    if !same_devices(&guard.local_devices, &devices) {
        guard.device_revision = guard.device_revision.wrapping_add(1);
    }
    guard.local_devices = devices;
}

fn lock_state() -> MutexGuard<'static, MeshSnapshot> {
    static STATE: OnceLock<Mutex<MeshSnapshot>> = OnceLock::new();
    STATE
        .get_or_init(|| {
            Mutex::new(MeshSnapshot {
                #[cfg(not(target_arch = "wasm32"))]
                local_host_id: load_or_create_host_id(),
                #[cfg(not(target_arch = "wasm32"))]
                local_host_name: default_host_name(),
                #[cfg(target_arch = "wasm32")]
                local_host_id: Uuid::new_v4().to_string(),
                #[cfg(target_arch = "wasm32")]
                local_host_name: "Browser".into(),
                ..MeshSnapshot::default()
            })
        })
        .lock()
        .expect("mesh state poisoned")
}

pub fn local_host_id() -> String {
    lock_state().local_host_id.clone()
}

pub fn snapshot() -> MeshSnapshot {
    lock_state().clone()
}

pub fn playback_owned_remotely(item_id: Uuid) -> bool {
    let mesh = lock_state();
    mesh.playback_owner(item_id)
        .is_some_and(|owner| owner.participant != mesh.local_participant)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn set_connection(project_id: Uuid, client: ProjectClient) {
    let mut guard = lock_state();
    guard.project_id = Some(project_id);
    guard.client = Some(client);
}

pub fn queue_recording_request(request: LiveRecordingRequest) {
    lock_state().recording_requests.push(request);
}

pub fn take_recording_requests(can_start: bool) -> Vec<LiveRecordingRequest> {
    let mut mesh = lock_state();
    let requests = std::mem::take(&mut mesh.recording_requests);
    if can_start {
        return requests;
    }
    let (starts, stops) = requests
        .into_iter()
        .partition(|request| matches!(request, LiveRecordingRequest::Start(_)));
    mesh.recording_requests = starts;
    stops
}

pub fn update_sync(
    connected: bool,
    local_participant: Uuid,
    hosts: Vec<MeshHostDevices>,
    active_sessions: Vec<LiveSessionSummary>,
    live_recordings: Vec<LiveRecordingSessionState>,
    live_playback: Vec<LivePlaybackOwner>,
) {
    let mut guard = lock_state();
    guard.local_participant = local_participant;
    if guard.hosts.len() != hosts.len()
        || !guard.hosts.iter().zip(&hosts).all(|(a, b)| {
            a.host_id == b.host_id
                && a.host_name == b.host_name
                && same_devices(&a.devices, &b.devices)
        })
        || guard.connected != connected
        || capture_sizes(&guard.active_sessions).ne(capture_sizes(&active_sessions))
    {
        guard.device_revision = guard.device_revision.wrapping_add(1);
    }
    guard.connected = connected;
    if connected {
        guard.hosts = hosts;
        guard.active_sessions = active_sessions;
        guard.live_recordings = live_recordings;
        guard.live_playback = live_playback;
    } else {
        guard.hosts.clear();
        guard.active_sessions.clear();
        guard.live_recordings.clear();
        guard.live_playback.clear();
    }
}

pub fn clear() {
    let mut guard = lock_state();
    *guard = MeshSnapshot {
        local_host_id: guard.local_host_id.clone(),
        local_host_name: guard.local_host_name.clone(),
        local_devices: guard.local_devices.clone(),
        device_revision: guard.device_revision.wrapping_add(1),
        ..MeshSnapshot::default()
    };
}

#[cfg(not(target_arch = "wasm32"))]
fn trimmed(value: String) -> Option<String> {
    let t = value.trim();
    (!t.is_empty()).then(|| t.to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
fn load_or_create_host_id() -> String {
    let path = shrimply_path_core::config_directory().join("mesh-host-id");
    if let Some(existing) = fs::read_to_string(&path).ok().and_then(trimmed) {
        return existing;
    }
    let id = Uuid::new_v4().to_string();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&path, &id);
    id
}

#[cfg(not(target_arch = "wasm32"))]
fn default_host_name() -> String {
    let Some(host) = machine_name() else {
        return "Local".to_owned();
    };
    if cfg!(target_os = "android") {
        return host;
    }
    ["USER", "USERNAME", "LOGNAME"]
        .into_iter()
        .find_map(|key| std::env::var(key).ok().and_then(trimmed))
        .map_or_else(|| host.clone(), |user| format!("{user}@{host}"))
}

#[cfg(not(target_arch = "wasm32"))]
fn machine_name() -> Option<String> {
    if let Some(name) = std::env::var("HOSTNAME").ok().and_then(trimmed) {
        return Some(name);
    }
    #[cfg(target_os = "linux")]
    if let Some(name) = fs::read_to_string("/etc/hostname").ok().and_then(trimmed) {
        return Some(name);
    }
    #[cfg(target_os = "macos")]
    if let Some(name) = std::process::Command::new("/bin/hostname")
        .arg("-s")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(trimmed)
    {
        return Some(name);
    }
    std::env::var("COMPUTERNAME").ok().and_then(trimmed)
}
