use std::{
    cmp::Ordering,
    fmt,
    path::{Path, PathBuf},
};

use shrimply_editing_api::bridge::Bridge;
use shrimply_editing_api::protocol::BuildVersion;
use shrimply_project_document::project::ProjectLockOwner;
use shrimply_project_service::{
    MaintenanceAction, MaintenancePlan, ProjectClient, SERVER_PROTOCOL, ServerVersion,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VersionMismatch {
    LegacyLocal,
    Local {
        owner: ProjectLockOwner,
        service: BuildVersion,
    },
    Remote {
        server: String,
        service: ServerVersion,
    },
}

#[derive(Clone, Debug)]
pub enum MatchVersion {
    RestartLegacyService(ProjectLockOwner),
    RestartService(ProjectLockOwner),
    RestartEditor(PathBuf),
    MaintainRemote {
        server: String,
        plan: MaintenancePlan,
    },
}

impl MatchVersion {
    pub fn label(&self) -> &'static str {
        match self {
            Self::RestartLegacyService(_) => "Restart Local Service Anyway",
            Self::RestartService(_) => "Restart Local Service",
            Self::RestartEditor(_) => "Restart Shrimply",
            Self::MaintainRemote { plan, .. } => match plan.action() {
                MaintenanceAction::Restart => "Restart Remote Server",
                _ => "Upgrade and Restart Remote Server",
            },
        }
    }

    /// Returns true when the current editor should retry opening the project.
    pub(super) fn apply(self, path: &Path) -> Result<bool, String> {
        match self {
            Self::MaintainRemote { server, plan } => {
                ProjectClient::new(&server)?.apply_maintenance(plan)?;
                Ok(true)
            }
            #[cfg(not(target_os = "android"))]
            Self::RestartService(owner) | Self::RestartLegacyService(owner) => {
                Bridge::close_owned(path, &owner).map_err(crate::text)?;
                Ok(true)
            }
            #[cfg(not(target_os = "android"))]
            Self::RestartEditor(executable) => {
                std::process::Command::new(executable)
                    .arg(path)
                    .spawn()
                    .map_err(crate::text)?;
                Ok(false)
            }
            #[cfg(target_os = "android")]
            _ => {
                let _ = path;
                Err("The action requires a local project service.".into())
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct VersionPrompt {
    pub mismatch: VersionMismatch,
    pub action: Option<MatchVersion>,
}

impl VersionPrompt {
    pub fn can_open_anyway(&self) -> bool {
        !matches!(self.mismatch, VersionMismatch::LegacyLocal)
    }

    pub(super) fn remote(server: &str) -> Option<Self> {
        let client = ProjectClient::new(server).ok()?;
        let mut prompt = Self::for_remote(server, client.version().ok()?)?;
        let app = BuildVersion::current();
        prompt.action = client.maintenance_plan().ok().and_then(|plan| {
            (plan.protocol == SERVER_PROTOCOL
                && plan.version == app.version
                && matches!(
                    plan.action(),
                    MaintenanceAction::Restart | MaintenanceAction::Upgrade
                ))
            .then(|| MatchVersion::MaintainRemote {
                server: server.to_owned(),
                plan,
            })
        });
        Some(prompt)
    }

    pub(super) fn for_remote(server: &str, service: ServerVersion) -> Option<Self> {
        (!service.matches(&BuildVersion::current().version)).then(|| Self {
            mismatch: VersionMismatch::Remote {
                server: server.to_owned(),
                service,
            },
            action: None,
        })
    }
}

impl fmt::Display for VersionPrompt {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        let app = BuildVersion::current();
        match &self.mismatch {
            VersionMismatch::LegacyLocal => output.write_str(
                "An older local service has this project open. Restart the service to save its changes and reopen the project with this build of Shrimply.",
            ),
            VersionMismatch::Local { service, .. } => {
                let guidance = match compare_builds(&app, service) {
                    Ordering::Less => "Update Shrimply or restart it with the matching build.",
                    Ordering::Greater => "Restart the local service with this build of Shrimply.",
                    Ordering::Equal => {
                        "Use the same build of Shrimply for the app and local service."
                    }
                };
                write!(
                    output,
                    "Shrimply {app} (protocol {})\nLocal service {service} (protocol {})\n\n{guidance}",
                    app.protocol, service.protocol
                )
            }
            VersionMismatch::Remote { server, service } => {
                let protocol_differs = service.protocol != SERVER_PROTOCOL;
                let release_differs = service
                    .version
                    .as_deref()
                    .is_some_and(|version| version != app.version);
                let reason = match (protocol_differs, release_differs) {
                    (true, true) => "The release and protocol differ.",
                    (true, false) => "The protocol differs.",
                    (false, true) => "The release differs.",
                    (false, false) => "The project server reports the same release and protocol.",
                };
                write!(
                    output,
                    "{reason}\n\nShrimply {} (protocol {})\nProject server {service} (protocol {})\n{server}",
                    app.version, SERVER_PROTOCOL, service.protocol
                )
            }
        }
    }
}

fn compare_builds(client: &BuildVersion, service: &BuildVersion) -> Ordering {
    let parse = |v: &str| {
        v.split('.')
            .map(|p| p.parse::<u64>().ok())
            .collect::<Option<Vec<_>>>()
    };
    client
        .protocol
        .cmp(&service.protocol)
        .then_with(|| {
            parse(&client.version)
                .zip(parse(&service.version))
                .map_or(Ordering::Equal, |(a, b)| a.cmp(&b))
        })
        .then_with(|| {
            client
                .source_time
                .zip(service.source_time)
                .map_or(Ordering::Equal, |(a, b)| a.cmp(&b))
        })
}

#[cfg(target_os = "android")]
pub(super) fn reconnect(path: &Path) -> Result<Bridge, super::OpenError> {
    Bridge::connect_or_launch(path).map_err(Into::into)
}

#[cfg(not(target_os = "android"))]
pub(super) use desktop::{check_bridge, reconnect};

#[cfg(not(target_os = "android"))]
mod desktop {
    use super::*;
    use shrimply_editing_api::bridge::BridgeError;

    type CheckedOwner = (ProjectLockOwner, Result<(), String>);
    static CHECKED_OWNER: std::sync::Mutex<Option<CheckedOwner>> = std::sync::Mutex::new(None);

    pub(in super::super) fn reconnect(path: &Path) -> Result<Bridge, super::super::OpenError> {
        let bridge = Bridge::connect_or_launch(path)?;
        if let Some((owner, result)) = &*CHECKED_OWNER.lock().expect("checked service owner")
            && owner == &bridge.owner
        {
            result.clone()?;
            return Ok(bridge);
        }
        let owner = bridge.owner.clone();
        let result = check_bridge(path, bridge, &[]);
        if let Err(super::super::OpenError::Version(prompt)) = &result {
            *CHECKED_OWNER.lock().expect("checked service owner") =
                Some((owner, Err(prompt.to_string())));
        }
        result
    }

    pub(in super::super) fn check_bridge(
        path: &Path,
        bridge: Bridge,
        forced: &[VersionMismatch],
    ) -> Result<Bridge, super::super::OpenError> {
        let owner = bridge.owner.clone();
        let service = bridge.version()?;
        let app = BuildVersion::current();
        if !app.matches(&service) {
            let mismatch = VersionMismatch::Local {
                owner: owner.clone(),
                service: service.clone(),
            };
            if !forced.contains(&mismatch) {
                let action = match compare_builds(&app, &service) {
                    Ordering::Greater => Bridge::connect(path)
                        .ok()
                        .filter(|b| b.owner == owner)
                        .and_then(|b| b.handshake(Some(super::super::REQUEST_TIMEOUT)).ok())
                        .filter(|mode| mode == "headless")
                        .map(|_| MatchVersion::RestartService(owner.clone())),
                    Ordering::Less => updated_editor(&service).map(MatchVersion::RestartEditor),
                    Ordering::Equal => None,
                };
                return Err(super::super::OpenError::Version(Box::new(VersionPrompt {
                    mismatch,
                    action,
                })));
            }
        }
        let bridge = Bridge::connect(path)?;
        if bridge.owner != owner {
            return Err(BridgeError::Transport(
                "The local service changed while checking its version. Reopen the project to retry."
                    .into(),
            )
            .into());
        }
        *CHECKED_OWNER.lock().expect("checked service owner") = Some((owner, Ok(())));
        Ok(bridge)
    }

    fn updated_editor(service: &BuildVersion) -> Option<PathBuf> {
        let executable = Bridge::executable().ok()?;
        let output = std::process::Command::new(&executable)
            .arg("version")
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
        let app: BuildVersion = serde_json::from_value(value.get("cli")?.clone()).ok()?;
        app.matches(service).then_some(executable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_the_application_release_and_explains_actual_mismatches() {
        let server = "http://example.test";
        let mut version = ServerVersion {
            protocol: SERVER_PROTOCOL,
            version: Some(BuildVersion::current().version),
            git_hash: Some("different-build".into()),
            name: None,
        };
        assert!(VersionPrompt::for_remote(server, version.clone()).is_none());

        version.protocol += 1;
        let prompt = VersionPrompt::for_remote(server, version.clone()).unwrap();
        assert!(prompt.to_string().starts_with("The protocol differs."));

        version.protocol = SERVER_PROTOCOL;
        version.version = Some("0.0.0".into());
        let prompt = VersionPrompt::for_remote(server, version).unwrap();
        assert!(prompt.to_string().starts_with("The release differs."));
    }
}
