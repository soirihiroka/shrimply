use super::*;
use crate::cross_ui::history::{Action as Op, Job, Update};
use shrimply_i18n::{text, text_args};
use shrimply_project_service::{Branch, ProjectLink, RevisionInfo, RevisionList};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct History {
    workspace: history::SharedWorkspace,
    viewing: ProjectLink,
    branches: Vec<Branch>,
    groups: RevisionList,
    expanded: BTreeMap<u64, RevisionList>,
    selected: Option<(u64, bool)>,
    collapsed: BTreeSet<usize>,
    picker: bool,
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

fn tree_row(
    choices: &mut Vec<Choice>,
    depth: usize,
    choice: Choice,
    toggle: Option<Choice>,
) -> Row {
    Row::Tree {
        depth,
        toggle: toggle.map(|c| c.push_to(choices)),
        choice: choice.push_to(choices),
    }
}

impl History {
    pub(super) fn new(workspace: history::SharedWorkspace) -> Self {
        Self {
            viewing: workspace.link().clone(),
            workspace,
            branches: Vec::new(),
            groups: RevisionList::default(),
            expanded: BTreeMap::new(),
            selected: None,
            collapsed: BTreeSet::new(),
            picker: false,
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
        let link = self.viewing.clone();
        self.pending = Some(runtime.task(
            move || {
                let _ = proxy.send_event(Event::Wake);
            },
            move || history::run(&link, job),
        ));
    }

    fn current(&self) -> Option<&Branch> {
        let id = self.viewing.target.branch_id.to_string();
        self.branches.iter().find(|b| b.id == id)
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

    fn branch_row(
        &self,
        choices: &mut Vec<Choice>,
        i: usize,
        depth: usize,
        toggle: Option<Choice>,
    ) -> Row {
        let b = &self.branches[i];
        let mut label = format!("{}   ·   r{}", self.title(b), b.head);
        if let Some(fork) = b.fork {
            let origin = text_args("Fork of r%{revision}", &[("revision", fork.to_string())]);
            if b.name != origin && !b.name.starts_with(&format!("{origin} (")) {
                label.push_str(&format!("   ·   {origin}"));
            }
        }
        tree_row(
            choices,
            depth,
            Choice::new(label, Command::History(Op::Browse(i)))
                .selected(b.id == self.viewing.target.branch_id.to_string())
                .selector(format!("branch.{}", b.id)),
            toggle,
        )
    }

    fn branch_picker(&self, choices: &mut Vec<Choice>) -> Group {
        let mut children = BTreeMap::new();
        let mut stack = Vec::new();
        for (i, branch) in self.branches.iter().enumerate().rev() {
            if let Some(parent) = &branch.parent_branch {
                children.entry(parent).or_insert_with(Vec::new).push(i);
            } else {
                stack.push((i, 0));
            }
        }
        let mut rows = Vec::new();
        while let Some((i, depth)) = stack.pop() {
            let toggle = children.get(&self.branches[i].id).map(|forks| {
                let open = !self.collapsed.contains(&i);
                if open {
                    stack.extend(forks.iter().map(|&child| (child, depth + 1)));
                }
                action("Show or hide branches", Op::ToggleBranch(i)).selected(open)
            });
            rows.push(self.branch_row(choices, i, depth, toggle));
        }
        Group::new(text("All branches"), rows)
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

    fn revision_rows(
        &self,
        entry: &RevisionInfo,
        group: bool,
        rows: &mut Vec<Row>,
        choices: &mut Vec<Choice>,
        fields: &mut Vec<TextField>,
    ) {
        let id = entry.revision;
        let selected = self.selected == Some((id, group));
        let mut label = if group {
            let count = if entry.group_size == 1 {
                text("1 edit").into_owned()
            } else {
                text_args("%{count} edits", &[("count", entry.group_size.to_string())])
            };
            let name = entry
                .name
                .clone()
                .unwrap_or_else(|| text("Recent changes").into_owned());
            format!("{name}   ·   {count}   ·   r{id}")
        } else {
            format!("r{id}   ·   {}", text(&entry.label))
        };
        if let Some(date) = entry.created_at.and_then(crate::editor::format_date) {
            label.push_str(&format!("   ·   {date}"));
        }
        let toggle = group.then(|| {
            action("Show or hide edits", Op::Expand(id))
                .selected(self.expanded.contains_key(&id))
                .selector(format!("group.{id}"))
        });
        let selector = if group {
            format!("tag.{id}")
        } else {
            format!("revision.{id}")
        };
        rows.push(tree_row(
            choices,
            usize::from(!group),
            Choice::new(
                label,
                Command::History(Op::Select {
                    revision: id,
                    group,
                }),
            )
            .selected(selected)
            .selector(selector),
            toggle,
        ));
        if !selected {
            return;
        }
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
    }

    pub(super) fn mount(
        &mut self,
        choices: &mut Vec<Choice>,
        groups: &mut Vec<Group>,
        fields: &mut Vec<TextField>,
    ) {
        if let Some(form) = self.form {
            groups.push(self.edit_form(form, fields, choices));
            for (current, draft) in fields.iter_mut().zip(self.draft.drain(..)) {
                *current = draft;
            }
        } else if self.loaded && !self.groups.revisions.is_empty() {
            let branch = self.current();
            let label = branch.map(|b| self.title(b)).unwrap_or_else(|| {
                text_args(
                    "Checked out at r%{revision}",
                    &[(
                        "revision",
                        self.viewing.target.fork.unwrap_or_default().to_string(),
                    )],
                )
            });
            let mut header = vec![Row::buttons(
                choices,
                [
                    action("All branches", Op::Branches).selected(self.picker),
                    action("Refresh", Op::Refresh),
                ],
            )];
            if !self.picker
                && let Some(b) = branch
            {
                let mut actions = vec![
                    action("Open branch", Op::Open),
                    action("Rename", Op::Rename),
                ];
                if !b.is_default {
                    actions.push(action("Make default", Op::Default));
                }
                header.push(Row::buttons(choices, actions));
            }
            groups.push(Group::new(label, header));
            if self.picker {
                groups.push(self.branch_picker(choices));
            } else {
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
                let active = self.viewing.target.branch_id.to_string();
                let mut forks = BTreeMap::new();
                for (i, b) in self.branches.iter().enumerate() {
                    if let Some(id) = b.fork
                        && b.id != active
                    {
                        forks.entry(id).or_insert_with(Vec::new).push(i);
                    }
                }
                let mut rows = Vec::new();
                for entry in &self.groups.revisions {
                    self.revision_rows(entry, true, &mut rows, choices, fields);
                    if let Some(page) = self.expanded.get(&entry.revision) {
                        for edit in &page.revisions {
                            self.revision_rows(edit, false, &mut rows, choices, fields);
                            if let Some(indices) = forks.get(&edit.revision) {
                                for &i in indices {
                                    rows.push(self.branch_row(choices, i, 2, None));
                                }
                            }
                        }
                        if page.next_before.is_some() {
                            rows.push(Row::buttons(
                                choices,
                                [action("Load older edits", Op::MoreEdits(entry.revision))],
                            ));
                        }
                    }
                }
                groups.push(Group::rows(rows));
                if self.groups.next_before.is_some() {
                    groups.push(Group::rows(vec![Row::Footer(
                        action("Load Older Versions", Op::More)
                            .selector("history.more")
                            .push_to(choices),
                    )]));
                }
            }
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
            Op::Branches => {
                h.picker = !h.picker;
                None
            }
            Op::ToggleBranch(i) => {
                if !h.collapsed.remove(&i) {
                    h.collapsed.insert(i);
                }
                None
            }
            Op::Browse(i) => {
                h.viewing = h.workspace.link().branch(&h.branches[i])?;
                h.picker = false;
                h.groups = RevisionList::default();
                Some(Job::Load)
            }
            Op::Open | Op::Checkout(_) => {
                let link = if let Op::Checkout(id) = op {
                    h.viewing.checkout(id)
                } else {
                    h.viewing.clone()
                };
                self.launch_editor(link.session_path());
                return Ok(());
            }
            Op::Preview(id) => {
                let workspace = h.workspace.clone();
                return self.open_revision(event_loop, workspace, id);
            }
            Op::Default => Some(Job::Branch { name: None }),
            Op::Rename => {
                h.form = Some(Form::Rename);
                None
            }
            Op::More => h.groups.next_before.map(Job::More),
            Op::Expand(id) if let Some(page) = h.expanded.remove(&id) => {
                if page
                    .revisions
                    .iter()
                    .any(|e| h.selected == Some((e.revision, false)))
                {
                    h.selected = Some((id, true));
                }
                None
            }
            Op::Expand(id) | Op::MoreEdits(id) => {
                let group = h.find(id).ok_or("History group unavailable")?;
                let before = h
                    .expanded
                    .get(&id)
                    .and_then(|p| p.next_before)
                    .unwrap_or(id + 1);
                Some(Job::Edits {
                    group: id,
                    before,
                    after: group.depth - group.group_size,
                })
            }
            Op::Select { revision, group } => {
                let item = (revision, group);
                h.selected = (h.selected != Some(item)).then_some(item);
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
                    Form::Rename => Job::Branch { name: Some(title) },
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
        if h.form.is_some()
            || matches!(
                op,
                Op::Browse(_) | Op::Cancel | Op::Compare(_) | Op::Branches
            )
        {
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
            Ok(Update::History(branches, page)) => {
                h.branches = branches;
                h.groups = page;
                h.expanded.clear();
                h.form = None;
                h.selected = None;
                h.collapsed.clear();
            }
            Ok(Update::More(page)) => {
                h.groups.revisions.extend(page.revisions);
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
