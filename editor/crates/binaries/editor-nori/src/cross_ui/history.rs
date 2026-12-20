use shrimply_i18n::text_args;
use shrimply_project_document::project::ProjectChanges;
pub use shrimply_project_service::SharedWorkspace;
use shrimply_project_service::{ProjectClient, ProjectLink, ProjectTarget, RevisionList};

pub fn revision_title(revision: u64) -> String {
    text_args(
        "Revision %{revision}",
        &[("revision", revision.to_string())],
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Refresh,
    Open,
    Default,
    Rename,
    More,
    Expand(u64),
    MoreEdits(u64),
    Select(u64),
    Preview(u64),
    Checkout(u64),
    Tag(u64),
    Remove(u64),
    Save,
    Cancel,
    Compare(u64),
}

pub enum Job {
    Load,
    More(u64),
    Edits {
        branch: ProjectTarget,
        group: u64,
        before: u64,
        after: u64,
    },
    Branch {
        id: String,
        name: Option<String>,
    },
    Tag {
        revision: u64,
        name: Option<String>,
        description: String,
    },
    Compare(u64, u64),
}

pub enum Update {
    History(RevisionList),
    More(RevisionList),
    Edits(u64, RevisionList),
    Comparison(String),
}

pub fn run(link: &ProjectLink, job: Job) -> Result<Update, String> {
    let client = ProjectClient::new(&link.server)?;
    let target = link.target;
    let project = target.project_id;
    let request = || -> Result<_, shrimply_project_service::RequestError> {
        match job {
            Job::Load => {}
            Job::More(before) => {
                return client.history_graph(target, Some(before)).map(Update::More);
            }
            Job::Edits {
                branch,
                group,
                before,
                after,
            } => {
                return client
                    .revisions(branch, false, Some(after), Some(before), 30)
                    .map(|p| Update::Edits(group, p));
            }
            Job::Tag {
                revision,
                name,
                description,
            } => {
                let remove = name.is_none();
                client.name_revision(
                    project,
                    revision,
                    name.unwrap_or_default(),
                    Some(description),
                    remove,
                )?;
            }
            Job::Branch { id, name } => {
                let make_default = name.is_none();
                client.update_branch(project, id, name, make_default)?;
            }
            Job::Compare(from, to) => {
                let old = client.revision(project, from)?;
                let new = client.revision(project, to)?;
                let changes = ProjectChanges::between(&old.project, &new.project).map_err(|e| {
                    shrimply_project_service::RequestError::InvalidProject(e.to_string())
                })?;
                if changes.is_empty() {
                    return Ok(Update::Comparison(String::new()));
                }
                return Ok(Update::Comparison(format!(
                    "r{from} → r{to}\n{}",
                    changes.summary()
                )));
            }
        }
        client.history_graph(target, None).map(Update::History)
    };
    request().map_err(|e| e.to_string())
}
