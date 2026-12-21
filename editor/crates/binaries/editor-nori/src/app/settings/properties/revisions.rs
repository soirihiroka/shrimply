use super::model::{HistoryChange, HistoryGraph, HistoryLane, HistoryRef, HistoryRow};
use super::*;
use crate::cross_ui::history::{Action as Op, Job, Update};
use shrimply_i18n::{text, text_args};
use shrimply_project_service::{Branch, RevisionInfo, RevisionList};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct History {
    workspace: history::HistoryWorkspace,
    pub(super) graph: HistoryGraph,
    groups: RevisionList,
    expanded: BTreeMap<u64, RevisionList>,
    selected: Option<u64>,
    form: Option<Form>,
    draft: Vec<TextField>,
    compare: Option<u64>,
    diff: Option<nori_signals::Task<Result<Vec<HistoryChange>, String>>>,
    range: Option<(u64, u64)>,
    pending: Option<nori_signals::Task<Result<Update, String>>>,
    error: Option<String>,
    loaded: bool,
}

#[derive(Clone, Copy)]
enum Form {
    Rename,
    Checkpoint(u64),
    Remove(u64),
}

fn action(label: &str, op: Op) -> Choice {
    Choice::new(text(label), Command::History(op))
}

fn edit_label(label: &str) -> String {
    if label.contains('-') && !label.contains(' ') {
        let mut label = label.replace('-', " ");
        if let Some(first) = label.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        text(&label).into_owned()
    } else {
        text(label).into_owned()
    }
}

impl History {
    pub(super) fn new(workspace: history::HistoryWorkspace) -> Self {
        Self {
            graph: HistoryGraph::default(),
            workspace,
            groups: RevisionList::default(),
            expanded: BTreeMap::new(),
            selected: None,
            form: None,
            draft: Vec::new(),
            compare: None,
            diff: None,
            range: None,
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
        let link = self.workspace.clone();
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

    fn menu(&self) -> Vec<Choice> {
        let Some(entry) = self.selected.and_then(|id| self.find(id)) else {
            return vec![];
        };
        let id = entry.revision;
        let mut actions = vec![
            action("Preview", Op::Preview(id)).enabled(!cfg!(target_os = "android")),
            action("Check Out", Op::Checkout(id)),
            action(
                if entry.name.is_some() {
                    "Edit Checkpoint…"
                } else {
                    "Create Checkpoint…"
                },
                Op::Checkpoint(id),
            ),
        ];
        if entry.name.is_some() {
            actions.push(action("Remove Checkpoint…", Op::Remove(id)));
        }
        if self.compare.is_none() {
            actions.push(action("Compare From Here", Op::Compare(id)));
        }
        if let Some(b) = self.current() {
            if b.id != self.workspace.target().branch_id.to_string() {
                actions.push(action("Open Branch", Op::Open));
            }
            actions.push(action("Rename Branch…", Op::Rename));
            if !b.is_default {
                actions.push(action("Make Default", Op::Default));
            }
        }
        actions
    }

    fn update_diff(&mut self, runtime: &Runtime, proxy: winit::event_loop::EventLoopProxy<Event>) {
        let range = self.selected.and_then(|id| {
            let entry = self.find(id)?;
            Some((self.compare.or(entry.parent)?, id))
        });
        if self.range == range && range.is_some() {
            return;
        }
        self.range = range;
        self.diff = None;
        self.graph.status.clear();
        self.graph.changes.clear();
        let Some((from, to)) = range else {
            return;
        };
        if from == to {
            self.graph.status = text("Choose another edit to compare").into_owned();
            return;
        }
        let workspace = self.workspace.clone();
        self.graph.status = text("Loading changes…").into_owned();
        self.diff = Some(runtime.task(
            move || {
                let _ = proxy.send_event(Event::Wake);
            },
            move || history::changes(&workspace, from, to),
        ));
    }

    fn build_graph(&mut self, choices: &mut Vec<Choice>) {
        let mut lanes = Vec::new();
        let mut occupied = BTreeSet::new();
        let mut free = BTreeSet::new();
        let mut columns = 0;
        let mut indices = BTreeMap::new();
        // Branches arrive in fork order. Reuse columns only after their
        // previous branch ends, leaving a continuous line down to each fork.
        for (i, b) in self.groups.branches.iter().enumerate() {
            if let Some(fork) = b.fork {
                while let Some(&(end, column)) = occupied.first() {
                    if end >= fork {
                        break;
                    }
                    occupied.pop_first();
                    free.insert(column);
                }
            }
            let column = free.pop_first().unwrap_or_else(|| {
                columns += 1;
                columns - 1
            });
            occupied.insert((b.head, column));
            indices.insert(b.id.as_str(), i);
            lanes.push(HistoryLane {
                column,
                head: b.head,
                fork: b.fork,
            });
        }
        let active = &self.workspace.target();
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
        // Heads, forks and checkpoints are also real edits. Prefer their group
        // metadata when the same revision appears in an expanded page.
        for entry in &self.groups.revisions {
            entries.insert(entry.revision, entry);
        }
        let mut rows = Vec::new();
        let refs = &mut self.graph.references;
        refs.push(HistoryRef::Heading(text("Branches").into_owned()));
        for branch in &self.groups.branches {
            let current = branch.id == active.branch_id.to_string();
            let choice = Choice::new(&branch.name, Command::History(Op::JumpBranch(branch.head)))
                .selected(self.selected == Some(branch.head))
                .push_to(choices);
            refs.push(HistoryRef::Link {
                choice,
                icon: if current {
                    "object-select-symbolic"
                } else {
                    "branch-symbolic"
                },
            });
        }
        let mut checkpoints = false;
        for (id, entry) in entries.into_iter().rev() {
            let Some(&lane) = indices.get(entry.branch.as_str()) else {
                self.error = Some(text("Branches changed. Refresh history.").into_owned());
                continue;
            };
            let b = &self.groups.branches[lane];
            let mut branch = (id == b.head).then(|| {
                if b.id == active.branch_id.to_string() {
                    format!("HEAD → {}", b.name)
                } else {
                    b.name.clone()
                }
            });
            if let Some(checkpoint) = &entry.name {
                if !checkpoints {
                    refs.push(HistoryRef::Heading(text("Checkpoints").into_owned()));
                    checkpoints = true;
                }
                let choice = Choice::new(checkpoint, Command::History(Op::Jump(id)))
                    .selected(self.selected == Some(id))
                    .push_to(choices);
                refs.push(HistoryRef::Link {
                    choice,
                    icon: "user-bookmarks-symbolic",
                });
            }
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
            let label = edit_label(&entry.label);
            let date = entry.created_at.and_then(crate::editor::format_date);
            if self.selected == Some(id) {
                self.graph.subject = entry.name.clone().unwrap_or_else(|| label.clone());
                self.graph.description = entry.description.clone().unwrap_or_default();
                let mut metadata = b.name.clone();
                if b.is_default {
                    metadata.push_str("  ★");
                }
                if let Some(from) = self.compare.or(entry.parent) {
                    metadata.push_str(&format!("   ·   r{from} → r{id}"));
                } else {
                    metadata.push_str(&format!("   ·   r{id}"));
                }
                if let Some(date) = &date {
                    metadata.push_str(&format!("   ·   {date}"));
                }
                self.graph.metadata = metadata;
            }
            let mut subtitle = format!("r{id}");
            if toggle.is_some() {
                subtitle.push_str(&format!(
                    "   ·   {}",
                    text_args("%{count} edits", &[("count", entry.group_size.to_string())])
                ));
            }
            if let Some(date) = &date {
                subtitle.push_str(&format!("   ·   {date}"));
            }
            let accessible = [
                branch.as_deref(),
                entry.name.as_deref(),
                Some(&label),
                Some(&subtitle),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ");
            let choice = Choice::new(accessible, Command::History(Op::Select(id)))
                .selected(self.selected == Some(id))
                .selector(format!("revision.{id}"))
                .push_to(choices);
            rows.push(HistoryRow {
                revision: id,
                lane,
                choice,
                toggle,
                subject: label,
                subtitle,
                branch,
                checkpoint: entry.name.clone(),
                more: false,
            });
            if let Some(group) = more.get(&id) {
                rows.push(HistoryRow {
                    revision: id,
                    lane,
                    choice: action("Load older edits", Op::MoreEdits(*group)).push_to(choices),
                    toggle: None,
                    subject: String::new(),
                    subtitle: String::new(),
                    branch: None,
                    checkpoint: None,
                    more: true,
                });
            }
        }
        if self.groups.next_before.is_some()
            && let Some(last) = rows.last()
        {
            rows.push(HistoryRow {
                revision: last.revision,
                lane: last.lane,
                choice: action("Load Older Versions", Op::More)
                    .selector("history.more")
                    .push_to(choices),
                toggle: None,
                subject: String::new(),
                subtitle: String::new(),
                branch: None,
                checkpoint: None,
                more: true,
            });
        }
        self.graph.lanes = lanes;
        self.graph.columns = columns;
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
            Form::Checkpoint(id) => {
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
                rows.push(Row::entry(text("Checkpoint title"), 0));
                rows.push(Row::entry(text("Description"), 1));
                history::revision_title(id)
            }
            Form::Remove(id) => {
                rows.push(Row::Setting {
                    title: text("Remove this checkpoint for everyone?").into_owned(),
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
                        "Remove checkpoint"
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

    pub(super) fn mount(
        &mut self,
        choices: &mut Vec<Choice>,
        groups: &mut Vec<Group>,
        fields: &mut Vec<TextField>,
    ) {
        self.graph.rows.clear();
        self.graph.references.clear();
        if let Some(form) = self.form {
            groups.push(self.edit_form(form, fields, choices));
            for (current, draft) in fields.iter_mut().zip(self.draft.drain(..)) {
                *current = draft;
            }
        } else if self.error.is_none() && self.loaded && !self.groups.revisions.is_empty() {
            self.build_graph(choices);
            let buttons = &mut self.graph.buttons;
            buttons.clear();
            if self.compare.is_some() {
                buttons.push((
                    action("Stop comparing", Op::Cancel).push_to(choices),
                    "window-close-symbolic",
                ));
            }
            buttons.push((
                action("Refresh", Op::Refresh).push_to(choices),
                "view-refresh-symbolic",
            ));
            buttons.push((
                action("Revision Actions", Op::Menu)
                    .selector("history.actions")
                    .push_to(choices),
                "view-more-symbolic",
            ));
            return;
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
    pub(in crate::app) fn history_context_menu(&mut self, index: usize, position: Vec2) -> bool {
        let Some(dialog) = self.ui.dialog.as_mut() else {
            return false;
        };
        let Some(Command::History(Op::Select(id) | Op::Jump(id) | Op::JumpBranch(id))) =
            dialog.choices.get(index).map(|c| &c.action)
        else {
            return false;
        };
        let id = *id;
        let Some(h) = dialog.history() else {
            return false;
        };
        if h.pending.is_some() {
            return true;
        }
        h.selected = Some(id);
        h.graph.reveal = true;
        h.update_diff(&self.reactive, self.proxy.clone());
        let menu = h.menu();
        dialog.scroll.reset();
        dialog.remount_history(&mut self.ui.controls);
        self.context_menu(Action::Choice(index), position, menu, false);
        true
    }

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
            Op::Menu => {
                let menu = h.menu();
                let Some(&(index, _)) = h.graph.buttons.last() else {
                    return Ok(());
                };
                self.command_menu(
                    MenuAnchor::Control(Action::Choice(index)),
                    menu,
                    Default::default(),
                );
                return Ok(());
            }
            Op::Refresh => {
                h.range = None;
                Some(Job::Load)
            }
            Op::Open | Op::Checkout(_) => {
                let link = if let Op::Checkout(id) = op {
                    h.workspace.target().checkout(id)
                } else {
                    h.workspace
                        .target()
                        .branch(h.current().ok_or("Branch unavailable")?)?
                };
                let path = h.workspace.session_path(link);
                return self.open_branch(path, event_loop);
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
                    branch: h.workspace.target().branch(branch)?,
                    group: id,
                    before,
                    after: group.depth - group.group_size,
                })
            }
            Op::Select(id) | Op::Jump(id) | Op::JumpBranch(id) => {
                h.graph.reveal = !matches!(op, Op::Select(_));
                h.selected = Some(id);
                None
            }
            Op::Checkpoint(id) => {
                h.form = Some(Form::Checkpoint(id));
                None
            }
            Op::Remove(id) => {
                h.form = Some(Form::Remove(id));
                None
            }
            Op::Compare(id) => {
                h.compare = Some(id);
                None
            }
            Op::Cancel => {
                h.form = None;
                h.compare = None;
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
                    Form::Checkpoint(revision) => Job::Checkpoint {
                        revision,
                        name: Some(title),
                        description: draft.next().unwrap_or_default(),
                    },
                    Form::Remove(revision) => Job::Checkpoint {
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
        if h.pending.is_none() && h.form.is_none() {
            h.update_diff(&self.reactive, self.proxy.clone());
        }
        if h.form.is_some()
            || matches!(
                op,
                Op::Select(_) | Op::Jump(_) | Op::JumpBranch(_) | Op::Cancel | Op::Compare(_)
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
        let comparison = take_task(&mut h.diff);
        let updated = comparison.is_some();
        if let Some(result) = comparison {
            h.graph.status = match result {
                Ok(changes) if changes.is_empty() => text("No changes").into_owned(),
                Ok(changes) => {
                    h.graph.changes = changes;
                    String::new()
                }
                Err(e) => e,
            };
        }
        let Some(result) = take_task(&mut h.pending) else {
            return updated;
        };
        h.loaded = true;
        match result {
            Ok(Update::History(page)) => {
                let active = &h.workspace.target();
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
                h.graph.reveal = true;
            }
            Ok(Update::More(page)) => {
                // A branch tip with a checkpoint or fork may already be visible.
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
        if let Some(h) = dialog.history()
            && h.form.is_none()
            && h.error.is_none()
        {
            h.update_diff(&self.reactive, self.proxy.clone());
        }
        dialog.remount_history(&mut self.ui.controls);
        true
    }
}
