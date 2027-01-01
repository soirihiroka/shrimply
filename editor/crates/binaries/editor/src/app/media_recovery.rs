use super::{
    settings::{
        Page, Panel,
        model::{Group, Row, push_button},
    },
    *,
};
use shrimply_media_import::{self as media, FileKind, VisualMediaKind};
use shrimply_project_document::project::{self, Asset, Project, Time};
use shrimply_resource_pipeline::CancelToken;
use std::{
    cell::OnceCell,
    collections::{HashMap, HashSet},
    ffi::{OsStr, OsString},
};

#[derive(Clone, Copy)]
pub(super) enum Action {
    Locate(Option<usize>),
    Clear(usize),
    Apply,
    Offline,
}

#[derive(Clone)]
struct Missing {
    name: String,
    original: PathBuf,
    replacement: Option<PathBuf>,
    ambiguous: bool,
}

impl Missing {
    fn filename(&self) -> Option<&OsStr> {
        // Windows separators can survive a project move to another OS.
        let name = self.original.file_name()?;
        Some(
            name.to_str()
                .and_then(|s| s.rsplit_once('\\'))
                .map_or(name, |(_, tail)| OsStr::new(tail)),
        )
    }
}

pub(super) struct Recovery {
    files: Box<[Missing]>,
    search: Option<nori_signals::Task<(Box<[Missing]>, usize)>>,
    cancel: CancelToken,
    notice: String,
}

impl Drop for Recovery {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

fn timed_media(kind: FileKind) -> bool {
    matches!(
        kind,
        FileKind::Audio | FileKind::Visual(VisualMediaKind::Video | VisualMediaKind::Gif)
    )
}

struct Candidate {
    path: PathBuf,
    metadata: OnceCell<Option<(Time, Vec<panko::UVec2>)>>,
}

fn search(
    folder: PathBuf,
    mut files: Box<[Missing]>,
    project: &Project,
    cancel: &CancelToken,
) -> (Box<[Missing]>, usize) {
    let mut names = HashMap::<OsString, Vec<Candidate>>::new();
    for file in &files {
        if let Some(name) = file.filename() {
            names.entry(name.to_ascii_lowercase()).or_default();
        }
    }
    let linked: HashSet<_> = project.asset_files.values().map(Asset::path).collect();
    let mut others = Vec::new();
    let mut skipped = 0;
    for entry in walkdir::WalkDir::new(folder) {
        if cancel.is_cancelled() {
            return (files, skipped);
        }
        let Ok(entry) = entry else {
            skipped += 1;
            continue;
        };
        if entry.file_type().is_file() {
            let candidates =
                if let Some(paths) = names.get_mut(&entry.file_name().to_ascii_lowercase()) {
                    paths
                } else if !linked.contains(entry.path())
                    && media::file_kind(entry.path()).is_some_and(timed_media)
                {
                    &mut others
                } else {
                    continue;
                };
            candidates.push(Candidate {
                path: entry.into_path(),
                metadata: OnceCell::new(),
            });
        }
    }

    // Preserve previously reviewed paths. Never propose the same file for two
    // missing sources (e.g. clips from separate camera cards).
    let mut used = HashMap::<PathBuf, Option<usize>>::new();
    for path in files.iter().filter_map(|f| f.replacement.as_ref()) {
        used.insert(path.clone(), None);
    }
    for index in 0..files.len() {
        let file = &files[index];
        if cancel.is_cancelled() {
            break;
        }
        if file.replacement.is_some() {
            continue;
        }
        let Some(name) = file.filename() else {
            continue;
        };
        let paths = &names[&name.to_ascii_lowercase()];
        let proposal = match paths.as_slice() {
            [candidate] => Some(&candidate.path),
            [] => distinguish(file, &others, project, cancel, false),
            _ => distinguish(file, paths, project, cancel, true),
        };
        let Some(path) = proposal else {
            files[index].ambiguous = paths.len() > 1;
            continue;
        };
        match used.entry(path.clone()) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(Some(index));
                files[index].replacement = Some(path.clone());
                files[index].ambiguous = false;
            }
            std::collections::hash_map::Entry::Occupied(mut entry) => {
                if let Some(previous) = entry.get_mut().take() {
                    files[previous].replacement = None;
                    files[previous].ambiguous = true;
                }
                files[index].ambiguous = true;
            }
        }
    }
    (files, skipped)
}

fn distinguish<'a>(
    file: &Missing,
    candidates: &'a [Candidate],
    project: &Project,
    cancel: &CancelToken,
    same_name: bool,
) -> Option<&'a PathBuf> {
    let matches = |asset: &Asset| asset.project_path() == Some(file.name.as_str());
    let video = project.video_items().find(|clip| matches(&clip.file));
    let duration = video.map(|clip| clip.source_duration).or_else(|| {
        project
            .audio_items()
            .find(|clip| matches(&clip.file))
            .map(|clip| clip.source_duration)
    });
    let size = video.filter(|clip| clip.source_width > 0 && clip.source_height > 0);
    // Never run generators while searching. Stills have no source duration.
    let kind = media::file_kind(&file.original)?;
    let timed = timed_media(kind);
    if !timed && !(same_name && kind == FileKind::Visual(VisualMediaKind::Image)) {
        return None;
    }
    let duration = duration.filter(|d| timed && *d > Time::ZERO);
    if duration.is_none() && (size.is_none() || !same_name) {
        return None;
    }

    let mut best = (false, false, false);
    let mut result = None;
    let step = project.frame_step();
    for candidate in candidates {
        if cancel.is_cancelled() {
            return None;
        }
        if media::file_kind(&candidate.path) != Some(kind) {
            continue;
        }
        let Some((length, sizes)) = candidate.metadata.get_or_init(|| {
            media::inspect(candidate.path.clone(), project.canvas_size, step)
                .ok()
                .map(|info| (info.duration, info.video_sizes))
        }) else {
            continue;
        };
        // Allow a frame of rounding in interchange timestamps. Resolution
        // alone isn't enough to identify a renamed file.
        let time_match =
            duration.is_some_and(|d| *length > Time::ZERO && length.abs_diff(d) <= step);
        if !same_name && !time_match {
            continue;
        }
        let size_match = size.is_some_and(|clip| {
            sizes
                .get(clip.track_id as usize)
                .is_some_and(|s| (s.x, s.y) == (clip.source_width, clip.source_height))
        });
        let rank = (duration == Some(*length), time_match, size_match);
        if rank > best {
            best = rank;
            result = Some(&candidate.path);
        } else if rank == best {
            result = None;
        }
    }
    result
}

fn relink(mut project: Project, files: &[Missing], duration: Time) -> Result<Box<Project>, String> {
    for file in files {
        let Some(path) = &file.replacement else {
            continue;
        };
        let asset = project
            .asset_files
            .get(&file.name)
            .ok_or("Media no longer in project")?;
        if asset.path() != file.original || asset.is_available() {
            return Err(format!("{} has changed. Search again.", file.name));
        }
        if !path.is_file() {
            return Err(format!("Could not open {}", path.display()));
        }
        shrimply_editing_api::imports::replace_synced_asset(
            &mut project,
            &file.name,
            Asset::new(path),
            None,
            duration,
        )
        .map_err(|e| format!("{}\n{e}", path.display()))?;
    }
    Ok(Box::new(project))
}

impl Dialog {
    fn mount_recovery(&mut self) {
        let recovery = self.recovery.as_ref().expect("missing media");
        let choices = &mut self.choices;
        choices.clear();
        let ready = recovery
            .files
            .iter()
            .filter(|f| f.replacement.is_some())
            .count();
        let mut groups = vec![];
        if recovery.search.is_some() {
            groups.push(Group::rows(vec![Row::Loading(
                "Searching subfolders…".into(),
            )]));
        } else {
            let choice = |label: &str, action| Choice::new(label, Command::RecoverMedia(action));
            let search = choice("Search Folder…", Action::Locate(None))
                .selector("search-folder")
                .push_to(choices);
            let mut actions = vec![Row::combo(
                format!("{} of {} found", ready, recovery.files.len()),
                &recovery.notice,
                search,
            )];
            let mut buttons = vec![choice("Continue Offline", Action::Offline).selector("offline")];
            if ready > 0 {
                buttons.push(choice("Relink", Action::Apply).primary().selector("relink"));
            }
            actions.push(Row::buttons(choices, buttons));
            groups.push(Group::rows(actions));
            let rows = recovery
                .files
                .iter()
                .enumerate()
                .map(|(index, file)| {
                    let mut controls = vec![push_button(
                        choices,
                        choice("Locate…", Action::Locate(Some(index)))
                            .selector(format!("locate.{index}")),
                        "",
                        None,
                    )];
                    let mut subtitle = file.original.display().to_string();
                    if let Some(path) = &file.replacement {
                        let hint = if file
                            .filename()
                            .zip(path.file_name())
                            .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
                        {
                            "→"
                        } else {
                            "Different filename →"
                        };
                        subtitle.push_str(&format!("\n{hint} {}", path.display()));
                        controls.push(push_button(
                            choices,
                            choice("Clear", Action::Clear(index)),
                            "",
                            None,
                        ));
                    } else if file.ambiguous {
                        subtitle.push_str("\nMultiple matches. Choose a file.");
                    }
                    Row::Setting {
                        title: file.name.clone(),
                        subtitle,
                        controls,
                    }
                })
                .collect();
            groups.push(Group::rows(rows));
        }
        self.panel = Some(Panel {
            groups,
            ..Panel::standalone(Page::MissingMedia)
        });
    }
}

impl App {
    pub(super) fn populate_missing_media(&self, dialog: &mut Dialog) -> bool {
        let Screen::Editor(editor) = &self.screen else {
            return false;
        };
        let files: Box<[_]> = editor
            .session
            .project
            .borrow()
            .asset_files
            .iter()
            .filter(|(_, asset)| !asset.is_available())
            .map(|(name, asset)| Missing {
                name: name.clone(),
                original: asset.path().to_owned(),
                replacement: None,
                ambiguous: false,
            })
            .collect();
        if files.is_empty() {
            return false;
        }
        dialog.recovery = Some(Box::new(Recovery {
            files,
            search: None,
            cancel: CancelToken::default(),
            notice: "Search a folder and its subfolders or locate files individually.".into(),
        }));
        dialog.mount_recovery();
        true
    }

    pub(super) fn recover_media(
        &mut self,
        action: Action,
        event_loop: &ActiveEventLoop,
    ) -> Result<(), String> {
        let dialog = self.ui.dialog.as_mut().expect("recovery dialog");
        let recovery = dialog.recovery.as_mut().expect("missing media");
        match action {
            Action::Offline => self.dismiss(event_loop),
            Action::Clear(index) => {
                recovery.files[index].replacement = None;
                dialog.mount_recovery();
            }
            Action::Locate(index) => {
                let (picker, mode) = if let Some(index) = index {
                    let mut picker = nori_sys::FileDialog::new()
                        .set_title(shrimply_i18n::text("Locate Missing File"));
                    if let Some(name) = recovery.files[index].filename() {
                        picker = picker.set_file_name(name.to_string_lossy());
                    }
                    (picker, nori_sys::Selection::Open)
                } else {
                    (
                        nori_sys::FileDialog::new()
                            .set_title(shrimply_i18n::text("Search for Missing Media")),
                        nori_sys::Selection::Folder,
                    )
                };
                self.choose_file(PathAction::LocateMedia(index), picker, mode, None);
            }
            Action::Apply => {
                let files = recovery.files.clone();
                let editor = self.active_editor()?;
                let project = editor.session.project.borrow().clone();
                let duration = editor.timeline.default_visual_duration();
                let revision = project::history_revision();
                let recovery = self.ui.dialog.take().unwrap();
                self.ui.modal_parents.push(recovery);
                self.begin_file_op(
                    "Checking media…",
                    nori_signals::run_blocking(move || {
                        let result = relink(project, &files, duration);
                        Event::MediaRelinked(revision, result)
                    }),
                );
            }
        }
        Ok(())
    }

    pub(super) fn locate_media(
        &mut self,
        index: Option<usize>,
        path: PathBuf,
    ) -> Result<(), String> {
        let dialog = self
            .ui
            .dialog
            .as_mut()
            .ok_or("Missing media dialog closed")?;
        let recovery = dialog
            .recovery
            .as_mut()
            .ok_or("Missing media dialog closed")?;
        if let Some(index) = index {
            let file = &mut recovery.files[index];
            if !media::bin_file_accepts_source(&file.original, &path) {
                return Err("Choose a replacement of the same media type".into());
            }
            file.replacement = Some(path);
            file.ambiguous = false;
        } else {
            let project = project::committed_project().ok_or("Project closed")?;
            let files = recovery.files.clone();
            let cancel = recovery.cancel.clone();
            recovery.search = Some(self.reactive.task_async(nori_signals::run_blocking(
                move || search(path, files, &project, &cancel),
            )));
            dialog.scroll.reset();
        }
        dialog.mount_recovery();
        Ok(())
    }

    pub(super) fn poll_media_search(&mut self) -> bool {
        let Some(dialog) = self.ui.dialog.as_mut() else {
            return false;
        };
        let Some(recovery) = &mut dialog.recovery else {
            return false;
        };
        let Some((files, skipped)) = take_task(&mut recovery.search) else {
            return false;
        };
        recovery.files = files;
        recovery.notice = if skipped > 0 {
            format!("Skipped {skipped} unreadable entries.")
        } else {
            "Review the paths before relinking. Unmatched files stay offline.".into()
        };
        dialog.mount_recovery();
        true
    }

    pub(super) fn finish_relink(&mut self, revision: u64, project: Project) -> Result<(), String> {
        let editor = self.active_editor()?;
        if project::history_revision() != revision {
            return Err("Project changed while checking media. Try again.".into());
        }
        project::commit_edit_checked(&project, "Relink media")?;
        *editor.session.project.borrow_mut() = project;
        playback_state::refresh_project(
            &editor.session.playback_state,
            playback_state::ProjectChange {
                video: true,
                audio: true,
                audio_beats: true,
                audio_waveforms: true,
                inspector: true,
                asset_contents: true,
                ..Default::default()
            },
        );
        Ok(())
    }
}
