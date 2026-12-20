use super::model::{HistoryGraph, HistoryLane, HistoryRow};
use super::*;
use crate::cross_ui::history::{Action as Op, Job, Update};
use shrimply_i18n::{text, text_args};
use shrimply_project_service::{Branch, RevisionInfo, RevisionList};
use std::collections::BTreeMap;

pub(super) struct History {
    workspace: history::SharedWorkspace,
    pub(super) graph: HistoryGraph,
    groups: RevisionList,
    expanded: BTreeMap<u64, RevisionList>,
    selected: Option<u64>,
    form: Option<Form>,
    draft: Vec<TextField>,
    compare: Option<u64>,
    comparison: Option<String>,
    pending: Option<nori_signals::Task<Result<Update, String>>>,
    error: Option<String>,
    loaded: bool,
}

#[derive(Clone, Copy)]
enum Form {
    Rename,
    Tag(u64),
    Remove(u64),
}

fn action(label: &str, op: Op) -> Choice {
    Choice::new(text(label), Command::History(op))
}

impl History {
    pub(super) fn new(workspace: history::SharedWorkspace) -> Self {
        Self {
            graph: HistoryGraph::default(),
            workspace,
            groups: RevisionList::default(),
            expanded: BTreeMap::new(),
            selected: None,
            form: None,
            draft: Vec::new(),
            compare: None,
            comparison: None,
            pending: None,
            error: None,
            loaded: false,
        }
    }

    fn request(
        &mut self,
        job: Job,
        runtime: &Runtime,
        proxy: winit::event_loop::EventLoopProxy<Event>,
    ) {
        self.error = None;
        let link = self.workspace.link().clone();
        self.pending = Some(runtime.task(
            move || {
                let _ = proxy.send_event(Event::Wake);
            },
            move || history::run(&link, job),
        ));
    }

    fn branch(&self, entry: &RevisionInfo) -> Option<&Branch> {
        self.groups.branches.iter().find(|b| b.id == entry.branch)
    }

    fn current(&self) -> Option<&Branch> {
        self.branch(self.find(self.selected?)?)
    }

    fn find(&self, rev: u64) -> Option<&RevisionInfo> {
        self.groups
            .revisions
            .iter()
            .chain(self.expanded.values().flat_map(|p| &p.revisions))
            .find(|e| e.revision == rev)
    }

    fn title(&self, b: &Branch) -> String {
        let mut title = b.name.clone();
        if b.is_default {
            title.push_str("  ★");
        }
        if b.id == self.workspace.link().target.branch_id.to_string() {
            title.push_str("  ·  HEAD");
        }
        title
    }

    fn build_graph(&mut self, choices: &mut Vec<Choice>) {
        let mut lanes = Vec::new();
        let mut ends = Vec::new();
        let mut indices = BTreeMap::new();
        // Branches arrive in fork order. Reuse columns only after their
        // previous branch ends, leaving a continuous line down to each fork.
        for (i, b) in self.groups.branches.iter().enumerate() {
            let column = ends
                .iter()
                .position(|&end| b.fork.is_some_and(|fork| end < fork))
                .unwrap_or(ends.len());
            if column == ends.len() {
                ends.push(b.head);
            } else {
                ends[column] = b.head;
            }
            indices.insert(b.id.as_str(), i);
            lanes.push(HistoryLane {
                column,
                head: b.head,
                fork: b.fork,
            });
        }
        let active = &self.workspace.link().target;
        let checkout = active
            .fork
            .filter(|_| !indices.contains_key(active.branch_id.to_string().as_str()));
        let mut entries = BTreeMap::new();
        let mut more = BTreeMap::new();
        for (&group, page) in &self.expanded {
            for entry in &page.revisions {
                entries.insert(entry.revision, entry);
            }
            if let Some(before) = page.next_before {
                more.insert(before, group);
            }
        }
        // Heads, forks and tags are also real edits. Prefer their group
        // metadata when the same revision appears in an expanded page.
        for entry in &self.groups.revisions {
            entries.insert(entry.revision, entry);
        }
        let mut rows = Vec::new();
        for (id, entry) in entries.into_iter().rev() {
            let Some(&lane) = indices.get(entry.branch.as_str()) else {
                self.error = Some(text("Branches changed. Refresh history.").into_owned());
                continue;
            };
            let b = &self.groups.branches[lane];
            let mut branch = (id == b.head).then(|| self.title(b));
            if checkout == Some(id) {
                branch = Some(match branch {
                    Some(label) => format!("HEAD  ·  {label}"),
                    None => "HEAD".to_owned(),
                });
            }
            let open = self.expanded.contains_key(&id);
            let toggle = (entry.group_size > 1).then(|| {
                action("Show or hide edits", Op::Expand(id))
                    .selected(open)
                    .selector(format!("group.{id}"))
                    .push_to(choices)
            });
            let label = entry.name.clone().unwrap_or_else(|| {
                if toggle.is_some() && !open {
                    text("Recent changes").into_owned()
                } else {
                    text(&entry.label).into_owned()
                }
            });
            let mut subtitle = format!("r{id}");
            if toggle.is_some() {
                subtitle.push_str(&format!(
                    "   ·   {}",
                    text_args("%{count} edits", &[("count", entry.group_size.to_string())])
                ));
            }
            if let Some(date) = entry.created_at.and_then(crate::editor::format_date) {
                subtitle.push_str(&format!("   ·   {date}"));
            }
            let choice = Choice::new(label, Command::History(Op::Select(id)))
                .selected(self.selected == Some(id))
                .selector(format!("revision.{id}"))
                .push_to(choices);
            rows.push(HistoryRow {
                revision: id,
                lane,
                choice,
                toggle,
                subtitle,
                branch,
                tagged: entry.name.is_some(),
                more: false,
            });
            if let Some(group) = more.get(&id) {
                rows.push(HistoryRow {
                    revision: id,
                    lane,
                    choice: action("Load older edits", Op::MoreEdits(*group)).push_to(choices),
                    toggle: None,
                    subtitle: String::new(),
                    branch: None,
                    tagged: false,
                    more: true,
                });
            }
        }
        self.graph.lanes = lanes;
        self.graph.columns = ends.len();
        self.graph.rows = rows;
    }

    pub(super) fn preserve_form(&mut self, fields: &mut Vec<TextField>) {
        if self.form.is_some() {
            self.draft = std::mem::take(fields);
            self.draft.retain(|f| !f.is_read_only());
        }
    }

    fn edit_form(
        &self,
        form: Form,
        fields: &mut Vec<TextField>,
        choices: &mut Vec<Choice>,
    ) -> Group {
        let mut rows = Vec::new();
        let title = match form {
            Form::Rename => {
                fields.push(TextField::new(
                    self.current().map(|b| b.name.clone()).unwrap_or_default(),
                ));
                rows.push(Row::entry(text("Branch name"), 0));
                text("Rename branch").into_owned()
            }
            Form::Tag(id) => {
                let entry = self.find(id);
                fields.push(TextField::new(
                    entry.and_then(|e| e.name.clone()).unwrap_or_default(),
                ));
                fields.push(
                    TextField::new(
                        entry
                            .and_then(|e| e.description.clone())
                            .unwrap_or_default(),
                    )
                    .multiline(),
                );
                rows.push(Row::entry(text("Tag title"), 0));
                rows.push(Row::entry(text("Description"), 1));
                history::revision_title(id)
            }
            Form::Remove(id) => {
                rows.push(Row::Setting {
                    title: text("Remove this tag for everyone?").into_owned(),
                    subtitle: text("All edits will remain available.").into_owned(),
                    controls: vec![],
                });
                history::revision_title(id)
            }
        };
        rows.push(Row::buttons(
            choices,
            [
                action("Cancel", Op::Cancel),
                action(
                    if matches!(form, Form::Remove(_)) {
                        "Remove tag"
                    } else {
                        "Save"
                    },
                    Op::Save,
                )
                .primary(),
            ],
        ));
        Group::new(title, rows)
    }

    fn details(
        &self,
        entry: &RevisionInfo,
        choices: &mut Vec<Choice>,
        fields: &mut Vec<TextField>,
    ) -> Group {
        let id = entry.revision;
        let mut rows = vec![Row::Setting {
            title: text(&entry.label).into_owned(),
            subtitle: entry
                .created_at
                .and_then(crate::editor::format_date)
                .unwrap_or_default(),
            controls: vec![],
        }];
        if let Some(body) = entry.description.as_deref().filter(|s| !s.is_empty()) {
            rows.push(Row::detail(
                fields,
                text("Description").into_owned(),
                body.to_owned(),
                None,
            ));
        }
        rows.push(Row::buttons(
            choices,
            [
                action("Preview", Op::Preview(id)).enabled(!cfg!(target_os = "android")),
                action("Check out", Op::Checkout(id)),
                action(
                    if entry.name.is_some() {
                        "Edit tag"
                    } else {
                        "Tag"
                    },
                    Op::Tag(id),
                ),
            ],
        ));
        let mut actions = vec![action(
            if self.compare.is_some() {
                "Compare here"
            } else {
                "Compare from here"
            },
            Op::Compare(id),
        )];
        if entry.name.is_some() {
            actions.push(action("Remove tag", Op::Remove(id)));
        }
        rows.push(Row::buttons(choices, actions));
        let mut title = history::revision_title(id);
        if let Some(tag) = &entry.name {
            title.push_str(&format!("   ·   {tag}"));
        }
        Group::new(title, rows)
    }

    pub(super) fn mount(
        &mut self,
        choices: &mut Vec<Choice>,
        groups: &mut Vec<Group>,
        fields: &mut Vec<TextField>,
    ) {
        self.graph.rows.clear();
        if let Some(form) = self.form {
            groups.push(self.edit_form(form, fields, choices));
            for (current, draft) in fields.iter_mut().zip(self.draft.drain(..)) {
                *current = draft;
            }
        } else if self.loaded && !self.groups.revisions.is_empty() {
            self.build_graph(choices);
            if let Some(entry) = self.selected.and_then(|id| self.find(id)) {
                groups.push(self.details(entry, choices, fields));
            }
            if let Some(from) = self.compare {
                groups.push(Group::rows(vec![Row::combo(
                    history::revision_title(from),
                    text("Choose another edit to compare"),
                    action("Cancel", Op::Cancel).push_to(choices),
                )]));
            }
            if let Some(diff) = &self.comparison {
                groups.push(Group::rows(vec![
                    Row::detail(fields, text("Changes").into_owned(), diff.clone(), None),
                    Row::buttons(choices, [action("Close comparison", Op::Cancel)]),
                ]));
            }

            if let Some(b) = self.current() {
                let mut actions = vec![
                    action("Open branch", Op::Open),
                    action("Rename", Op::Rename),
                ];
                if !b.is_default {
                    actions.push(action("Make default", Op::Default));
                }
                groups.push(Group::new(
                    self.title(b),
                    vec![Row::buttons(choices, actions)],
                ));
            }
            let mut actions = vec![action("Refresh", Op::Refresh)];
            if self.groups.next_before.is_some() {
                actions.push(action("Load Older Versions", Op::More).selector("history.more"));
            }
            groups.push(Group::rows(vec![Row::buttons(choices, actions)]));
        }
        if let Some(error) = &self.error {
            let mut rows = vec![Row::detail(
                fields,
                text("History").into_owned(),
                error.clone(),
                None,
            )];
            if self.form.is_none() {
                rows.push(Row::buttons(choices, [action("Retry", Op::Refresh)]));
            }
            groups.push(Group::rows(rows));
        } else if self.pending.is_some() || !self.loaded {
            groups.push(Group::rows(vec![Row::Loading(
                text("Loading history…").into_owned(),
            )]));
        }
    }
}

impl Dialog {
    fn remount_history(&mut self, controls: &mut Controls<Action>) {
        // Inserting inline actions or loading more edits can move a focused row.
        let focused = match controls.focused() {
            Some(Action::Choice(i)) => self.choices.get(i).and_then(|c| match c.action {
                Command::History(op) => Some(op),
                _ => None,
            }),
            _ => None,
        };
        self.mount_properties();
        if let Some(op) = focused {
            controls.focus(
                self.choices
                    .iter()
                    .position(|c| matches!(c.action, Command::History(next) if next == op))
                    .map(Action::Choice),
            );
        }
    }

    fn history(&mut self) -> Option<&mut History> {
        let panel = self.panel.as_mut()?;
        if panel.category != Page::Properties("history") {
            return None;
        }
        panel.properties.as_mut()?.history.as_mut()
    }
}

impl App {
    pub(in crate::app) fn history_command(
        &mut self,
        event_loop: &ActiveEventLoop,
        op: Op,
    ) -> Result<(), String> {
        let dialog = self.ui.dialog.as_mut().ok_or("History closed")?;
        let panel = dialog.panel.as_mut().ok_or("History unavailable")?;
        let h = panel
            .properties
            .as_mut()
            .and_then(|p| p.history.as_mut())
            .ok_or("History unavailable")?;
        if h.pending.is_some() {
            return Ok(());
        }
        h.error = None;
        let job = match op {
            Op::Refresh => Some(Job::Load),
            Op::Open | Op::Checkout(_) => {
                let link = if let Op::Checkout(id) = op {
                    h.workspace.link().checkout(id)
                } else {
                    h.workspace
                        .link()
                        .branch(h.current().ok_or("Branch unavailable")?)?
                };
                self.launch_editor(link.session_path());
                return Ok(());
            }
            Op::Preview(id) => {
                let workspace = h.workspace.clone();
                return self.open_revision(event_loop, workspace, id);
            }
            Op::Default => Some(Job::Branch {
                id: h.current().ok_or("Branch unavailable")?.id.clone(),
                name: None,
            }),
            Op::Rename => {
                h.form = Some(Form::Rename);
                None
            }
            Op::More => h.groups.next_before.map(Job::More),
            Op::Expand(id) if let Some(page) = h.expanded.remove(&id) => {
                if page
                    .revisions
                    .iter()
                    .any(|e| h.selected == Some(e.revision))
                    && h.selected.is_some_and(|s| h.find(s).is_none())
                {
                    h.selected = Some(id);
                }
                None
            }
            Op::Expand(id) | Op::MoreEdits(id) => {
                let group = h.find(id).ok_or("History group unavailable")?;
                let before = h
                    .expanded
                    .get(&id)
                    .and_then(|p| p.next_before)
                    .unwrap_or(id);
                let branch = h.branch(group).ok_or("Branch unavailable")?;
                Some(Job::Edits {
                    branch: h.workspace.link().branch(branch)?.target,
                    group: id,
                    before,
                    after: group.depth - group.group_size,
                })
            }
            Op::Select(id) => {
                h.selected = Some(id);
                None
            }
            Op::Tag(id) => {
                h.form = Some(Form::Tag(id));
                None
            }
            Op::Remove(id) => {
                h.form = Some(Form::Remove(id));
                None
            }
            Op::Compare(id) => {
                h.comparison = None;
                if let Some(from) = h.compare.take() {
                    Some(Job::Compare(from, id))
                } else {
                    h.compare = Some(id);
                    None
                }
            }
            Op::Cancel => {
                h.form = None;
                h.compare = None;
                h.comparison = None;
                None
            }
            Op::Save => {
                let mut draft = panel.fields.iter().map(|field| field.text().to_owned());
                let title = draft.next().unwrap_or_default();
                Some(match h.form.ok_or("History form closed")? {
                    Form::Rename => Job::Branch {
                        id: h.current().ok_or("Branch unavailable")?.id.clone(),
                        name: Some(title),
                    },
                    Form::Tag(revision) => Job::Tag {
                        revision,
                        name: Some(title),
                        description: draft.next().unwrap_or_default(),
                    },
                    Form::Remove(revision) => Job::Tag {
                        revision,
                        name: None,
                        description: String::new(),
                    },
                })
            }
        };
        if let Some(job) = job {
            h.request(job, &self.reactive, self.proxy.clone());
        }
        if h.form.is_some() || matches!(op, Op::Select(_) | Op::Cancel | Op::Compare(_)) {
            dialog.scroll.offset = 0.;
        }
        if !matches!(op, Op::Save) {
            dialog.remount_history(&mut self.ui.controls);
        }
        Ok(())
    }

    pub(in crate::app) fn poll_history(&mut self) -> bool {
        let Some(dialog) = self.ui.dialog.as_mut() else {
            return false;
        };
        let Some(h) = dialog.history() else {
            return false;
        };
        if !h.loaded && h.pending.is_none() {
            h.request(Job::Load, &self.reactive, self.proxy.clone());
        }
        let Some(result) = take_task(&mut h.pending) else {
            return false;
        };
        h.loaded = true;
        match result {
            Ok(Update::History(page)) => {
                let active = &h.workspace.link().target;
                let id = active.branch_id.to_string();
                let head = page
                    .branches
                    .iter()
                    .find(|b| b.id == id)
                    .map(|b| b.head)
                    .or(active.fork);
                h.groups = page;
                h.expanded.clear();
                h.form = None;
                h.selected = h.selected.filter(|&s| h.find(s).is_some()).or(head);
            }
            Ok(Update::More(page)) => {
                // A tagged branch tip or fork may already be visible.
                let mut known: std::collections::BTreeSet<_> =
                    h.groups.revisions.iter().map(|e| e.revision).collect();
                h.groups.revisions.extend(
                    page.revisions
                        .into_iter()
                        .filter(|e| known.insert(e.revision)),
                );
                h.groups.next_before = page.next_before;
            }
            Ok(Update::Edits(id, page)) => {
                let group = h.expanded.entry(id).or_default();
                group.revisions.extend(page.revisions);
                group.next_before = page.next_before;
            }
            Ok(Update::Comparison(diff)) => {
                h.comparison = Some(if diff.is_empty() {
                    text("No changes").into_owned()
                } else {
                    diff
                });
            }
            Err(e) => {
                h.error = Some(e);
                if let Some(panel) = dialog.panel.as_mut()
                    && let Some(history) =
                        panel.properties.as_mut().and_then(|p| p.history.as_mut())
                {
                    history.preserve_form(&mut panel.fields);
                }
            }
        }
        dialog.remount_history(&mut self.ui.controls);
        true
    }
}
