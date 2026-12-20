use crate::{
    Branch, BranchList, ProjectClient, ProjectLink, ProjectTarget, ProjectVersion, RevisionInfo,
    RevisionList, SharedWorkspace, local, text,
};
use shrimply_project_document::project::Project;
use shrimply_project_protocol::history;
use shrimply_rpc::{db, project as rpc};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use uuid::Uuid;

pub(crate) fn checkout(target: ProjectTarget, revision: u64) -> ProjectTarget {
    ProjectTarget {
        branch_id: Uuid::new_v4(),
        fork: Some(revision),
        ..target
    }
}
pub(crate) fn branch(target: ProjectTarget, branch: &Branch) -> Result<ProjectTarget, String> {
    Ok(ProjectTarget {
        branch_id: branch.id.parse().map_err(text)?,
        fork: branch.fork,
        ..target
    })
}

#[derive(Clone)]
pub enum HistoryWorkspace {
    Local(PathBuf, ProjectTarget),
    Shared(SharedWorkspace),
}

impl HistoryWorkspace {
    pub fn open(path: &Path) -> Result<Option<Self>, String> {
        if let Some((file, target)) = local::address(path)? {
            return Ok(Some(Self::Local(file.to_owned(), target)));
        }
        Ok(SharedWorkspace::open(path)?.map(Self::Shared))
    }

    pub fn target(&self) -> ProjectTarget {
        match self {
            Self::Local(_, target) => *target,
            Self::Shared(ws) => ws.link().target,
        }
    }

    pub fn branch(&self, b: &Branch) -> Result<ProjectTarget, String> {
        branch(self.target(), b)
    }
    pub fn checkout(&self, revision: u64) -> ProjectTarget {
        checkout(self.target(), revision)
    }

    pub fn session_path(&self, target: ProjectTarget) -> PathBuf {
        match self {
            Self::Local(path, _) => local::pinned(path, target),
            Self::Shared(ws) => ProjectLink {
                server: ws.link().server.clone(),
                target,
            }
            .session_path(),
        }
    }
    pub fn argument(&self, target: ProjectTarget) -> String {
        match self {
            Self::Local(..) => self.session_path(target).to_string_lossy().into_owned(),
            Self::Shared(ws) => ProjectLink {
                server: ws.link().server.clone(),
                target,
            }
            .argument(),
        }
    }
    pub fn checkout_revision(&self, revision: u64) -> Result<Project, String> {
        match self {
            Self::Shared(ws) => ws.checkout_revision(revision),
            Self::Local(..) => Ok(Arc::unwrap_or_clone(self.revision(revision)?.project)),
        }
    }
    pub fn revision(&self, revision: u64) -> Result<ProjectVersion, String> {
        match self {
            Self::Shared(ws) => ProjectClient::new(&ws.link().server)?
                .revision(self.target().project_id, revision)
                .map_err(text),
            Self::Local(path, target) => db::run(async {
                let conn = local::connect(path).await?;
                local::version(&conn, path, *target, revision).await
            }),
        }
    }

    pub fn branches(&self) -> Result<BranchList, String> {
        let id = self.target().project_id;
        match self {
            Self::Shared(ws) => ProjectClient::new(&ws.link().server)?
                .branches(id)
                .map_err(text),
            Self::Local(path, _) => db::run(async {
                let conn = local::connect(path).await?;
                history::branches(&conn, &id.to_string())
                    .await
                    .map_err(text)
            }),
        }
    }

    pub fn update_branch(
        &self,
        branch: String,
        name: Option<String>,
        make_default: bool,
    ) -> Result<(), String> {
        let id = self.target().project_id;
        let req = rpc::BranchUpdate {
            project: id.to_string(),
            branch,
            name,
            make_default,
        };
        match self {
            Self::Shared(ws) => ProjectClient::new(&ws.link().server)?
                .update_branch(req)
                .map_err(text),
            Self::Local(path, _) => db::run(async {
                #[cfg(target_os = "android")]
                let _lock = local::publication_lock()?;
                let mut conn = local::connect(path).await?;
                history::update_branch(&mut conn, id, req.branch.parse().map_err(text)?, &req)
                    .await
                    .map_err(text)?;
                local::publish(&conn, path).await?;
                Ok(())
            })
            .inspect(|()| {
                if make_default
                    && let Err(error) =
                        local::load(path).and_then(|v| crate::catalog::register(path, &v.project))
                {
                    tracing::warn!(%error,"Could not refresh default branch metadata");
                }
            }),
        }
    }

    pub fn name_revision(
        &self,
        revision: u64,
        name: String,
        description: Option<String>,
        remove: bool,
    ) -> Result<RevisionInfo, String> {
        let id = self.target().project_id;
        match self {
            Self::Shared(ws) => ProjectClient::new(&ws.link().server)?
                .name_revision(id, revision, name, description, remove)
                .map_err(text),
            Self::Local(path, _) => db::run(async {
                #[cfg(target_os = "android")]
                let _lock = local::publication_lock()?;
                let conn = local::connect(path).await?;
                let info = history::name(
                    &conn,
                    &id.to_string(),
                    revision,
                    &name,
                    description.as_deref(),
                    remove,
                )
                .await
                .map_err(text)?;
                local::publish(&conn, path).await?;
                Ok(info)
            }),
        }
    }

    pub fn revisions(
        &self,
        target: ProjectTarget,
        grouped: bool,
        after_depth: Option<u64>,
        before: Option<u64>,
        limit: u32,
    ) -> Result<RevisionList, String> {
        self.list(
            target,
            rpc::RevisionListRequest {
                project: target.to_string(),
                before,
                grouped,
                graph: false,
                after_depth,
                limit,
            },
        )
    }
    pub fn history_graph(&self, before: Option<u64>) -> Result<RevisionList, String> {
        let target = self.target();
        let page = self.list(
            target,
            rpc::RevisionListRequest {
                project: target.to_string(),
                before,
                graph: true,
                limit: 60,
                ..Default::default()
            },
        )?;
        if before.is_none() && page.branches.is_empty() {
            return Err("Update the project server to view the history graph.".into());
        }
        Ok(page)
    }
    fn list(
        &self,
        target: ProjectTarget,
        req: rpc::RevisionListRequest,
    ) -> Result<RevisionList, String> {
        match self {
            Self::Shared(ws) => ProjectClient::new(&ws.link().server)?
                .list_revisions(req)
                .map_err(text),
            Self::Local(path, _) => db::run(async {
                let mut conn = local::connect(path).await?;
                let tx = conn.transaction().await.map_err(text)?;
                let result = history::list(&tx, target, &req).await.map_err(text);
                tx.rollback().await.map_err(text)?;
                result
            }),
        }
    }
}
