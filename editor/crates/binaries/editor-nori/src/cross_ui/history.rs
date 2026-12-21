use shrimply_i18n::{text, text_args};
use shrimply_project_document::project::ProjectChanges;
pub use shrimply_project_service::HistoryWorkspace;
use shrimply_project_service::{ProjectTarget, RevisionList};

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
    Jump(u64),
    JumpBranch(u64),
    Menu,
    Preview(u64),
    Checkout(u64),
    Checkpoint(u64),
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
    Checkpoint {
        revision: u64,
        name: Option<String>,
        description: String,
    },
}

pub enum Update {
    History(RevisionList),
    More(RevisionList),
    Edits(u64, RevisionList),
}

pub fn run(client: &HistoryWorkspace, job: Job) -> Result<Update, String> {
    match job {
        Job::Load => {}
        Job::More(before) => {
            return client.history_graph(Some(before)).map(Update::More);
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
        Job::Checkpoint {
            revision,
            name,
            description,
        } => {
            let remove = name.is_none();
            client.name_revision(
                revision,
                name.unwrap_or_default(),
                Some(description),
                remove,
            )?;
        }
        Job::Branch { id, name } => {
            let make_default = name.is_none();
            client.update_branch(id, name, make_default)?;
        }
    }
    client.history_graph(None).map(Update::History)
}

pub fn changes(
    client: &HistoryWorkspace,
    from: u64,
    to: u64,
) -> Result<Vec<crate::app::settings::model::HistoryChange>, String> {
    let old = client.revision(from)?;
    let new = client.revision(to)?;
    let changes = ProjectChanges::between(&old.project, &new.project).map_err(|e| e.to_string())?;
    Ok(changes
        .previews()
        .map(|(path, before, after)| {
            let property = match path.as_str() {
                "canvas_size/width" => text("Canvas width").into_owned(),
                "canvas_size/height" => text("Canvas height").into_owned(),
                "fps" => text("Frame rate").into_owned(),
                "name" => text("Project name").into_owned(),
                "tags" => text("Project tags").into_owned(),
                _ => match path.strip_prefix("text_files/") {
                    Some(file) => format!("{} › {file}", text("Text files")),
                    None => path.replace('/', " › "),
                },
            };
            (property, before, after)
        })
        .collect())
}
