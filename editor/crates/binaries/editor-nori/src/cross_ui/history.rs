use shrimply_i18n::{text, text_args};
use shrimply_project_service::ProjectClient;
pub use shrimply_project_service::SharedWorkspace;

pub struct Revision {
    pub revision: u64,
    pub title: String,
    pub subtitle: String,
}

pub struct Page {
    pub revisions: Vec<Revision>,
    pub next_before: Option<u64>,
}

pub fn revision_title(revision: u64) -> String {
    text_args(
        "Revision %{revision}",
        &[("revision", revision.to_string())],
    )
}

pub fn page(
    workspace: &SharedWorkspace,
    before: Option<u64>,
    format_date: fn(i64) -> Option<String>,
) -> Result<Page, String> {
    let link = workspace.link();
    let page = ProjectClient::new(&link.server)?
        .revisions(link.target, false, None, before, 30)
        .map_err(|error| error.to_string())?;
    let revisions = page
        .revisions
        .into_iter()
        .map(|entry| {
            let revision = entry.revision;
            let mut subtitle = revision_title(revision);
            if let Some(date) = entry.created_at.and_then(format_date) {
                subtitle.push_str(" · ");
                subtitle.push_str(&date);
            }
            Revision {
                revision,
                title: entry
                    .name
                    .unwrap_or_else(|| text(&entry.label).into_owned()),
                subtitle,
            }
        })
        .collect();
    Ok(Page {
        revisions,
        next_before: page.next_before,
    })
}
