use super::*;
use crate::protocol::{ReplaceClipSourceRequest, ReplaceProjectEbiRequest};
use shrimply_project_document::project::{AssetOrigin, MAX_TEXT_FILE_BYTES, text_digest};

pub fn bin_file_accepts_source(previous: &Path, source: &Path) -> bool {
    use native::{FileKind, VisualMediaKind};
    let kind = |path: &Path| match native::file_kind(path) {
        Some(FileKind::RemuxToMp4) => Some(FileKind::Visual(VisualMediaKind::Video)),
        kind => kind,
    };
    match kind(previous) {
        Some(previous) => Some(previous) == kind(source),
        None => match (previous.extension(), source.extension()) {
            (Some(previous), Some(source)) => previous.eq_ignore_ascii_case(source),
            (None, None) => true,
            _ => false,
        },
    }
}

pub fn replace_bin_local_file(
    project: Project,
    path: &str,
    source: &Path,
    project_path: &Path,
    default_duration: Time,
) -> Result<PreparedEdit, String> {
    if !source.is_file() {
        return Err(format!("Choose a regular file: {}", source.display()));
    }
    let mut edit = PreparedEdit::new(project);
    if let Some(previous) = edit.project.text_files.get(path) {
        let digest = text_digest(previous);
        let bytes = Asset::new(source)
            .snapshot()?
            .read_bounded(MAX_TEXT_FILE_BYTES)?;
        let text = String::from_utf8(bytes).map_err(|_| "Choose a UTF-8 text file")?;
        edit.project
            .text_files
            .write(path.to_owned(), text.into(), Some(&digest))?;
        return Ok(edit);
    }
    let previous = edit
        .project
        .asset_files
        .get(path)
        .ok_or("The project file no longer exists")?;
    if !bin_file_accepts_source(previous.path(), source) {
        return Err("Choose a replacement of the same media type".into());
    }
    let entry = bin_entry(source.to_str().ok_or("Source path must be UTF-8")?);
    let (mut sources, staging) = stage_sources(&[entry], false, None, project_path)?;
    edit.staged.extend(staging);
    let mut source = sources.pop().expect("one replacement was staged");
    if native::file_kind(&source.inspect).is_some() {
        prepare_import_source(&mut source, false)?;
    }
    let executable = matches!(
        native::file_kind(&source.inspect),
        Some(native::FileKind::Visual(
            native::VisualMediaKind::Manim | native::VisualMediaKind::Blender
        ))
    );
    let probe = if executable {
        // Trust is scoped to the final file path. Return the copy to staging
        // before handing the edit to the queue for its rebase and commit.
        edit.promote()?;
        Asset::new(&source.stored)
    } else {
        Asset::new(source.inspect)
    };
    let metadata = update_bin_clip_metadata(&mut edit.project, path, probe, default_duration);
    if executable {
        edit.discard_promoted();
    }
    metadata?;
    edit.project
        .replace_asset_backing(path, Asset::new(source.stored), AssetOrigin::Imported)?;
    if let Some(original) = source.original_backing {
        edit.project.set_asset_original(path, Asset::new(original));
    }
    Ok(edit)
}

pub fn replace_bin_with_blob(
    mut project: Project,
    path: &str,
    source: &str,
    default_duration: Time,
) -> Result<PreparedEdit, String> {
    let replacement = project
        .asset_files
        .get(source)
        .filter(|asset| asset.has_bound_reader())
        .ok_or("The selected server blob is unavailable")?;
    let replacement = replacement.clone();
    let origin = project.asset_origin(source).clone();
    let original = project.asset_originals.get(source).cloned();
    replace_bin_backing(
        &mut project,
        path,
        replacement,
        original,
        origin,
        default_duration,
    )?;
    Ok(PreparedEdit::new(project))
}

pub fn replace_synced_asset(
    project: &mut Project,
    path: &str,
    backing: Asset,
    original: Option<Asset>,
    default_duration: Time,
) -> Result<(), String> {
    let origin = project.asset_origin(path).clone();
    replace_bin_backing(project, path, backing, original, origin, default_duration)
}

fn replace_bin_backing(
    project: &mut Project,
    path: &str,
    backing: Asset,
    original: Option<Asset>,
    origin: AssetOrigin,
    default_duration: Time,
) -> Result<(), String> {
    let previous = project
        .asset_files
        .get(path)
        .ok_or("The project file no longer exists")?;
    if !bin_file_accepts_source(previous.path(), backing.path()) {
        return Err("Choose a replacement of the same media type".into());
    }
    update_bin_clip_metadata(project, path, backing.clone(), default_duration)?;
    project.replace_asset_backing(path, backing, origin)?;
    if let Some(original) = original {
        project.set_asset_original(path, original);
    }
    Ok(())
}

fn update_bin_clip_metadata(
    project: &mut Project,
    path: &str,
    probe: Asset,
    default_duration: Time,
) -> Result<(), String> {
    match native::file_kind(probe.path()) {
        None => return Ok(()),
        Some(native::FileKind::Visual(native::VisualMediaKind::Pdf)) => {
            let pages = native::pdf_page_sizes(&probe.snapshot()?)?;
            for clip in project
                .video_items_mut()
                .filter(|clip| clip.file.project_path() == Some(path))
            {
                let VideoItemContent::Pdf(pdf) = &clip.content else {
                    return Err(
                        "The replacement has a different visual type from the timeline source"
                            .into(),
                    );
                };
                let size = pages
                    .get(pdf.page as usize)
                    .ok_or("The replacement PDF is missing a page used by the timeline")?;
                clip.source_width = size.x;
                clip.source_height = size.y;
            }
            return Ok(());
        }
        _ => {}
    }
    native::approve_inspection(probe.path())?;
    let info = native::inspect_asset(probe, project.canvas_size, default_duration)?;
    let video_kind = std::mem::discriminant(&native::video_content_for_import(&info));
    for clip in project
        .video_items_mut()
        .filter(|clip| clip.file.project_path() == Some(path))
    {
        let size = info
            .video_sizes
            .get(clip.track_id as usize)
            .ok_or("The replacement is missing a video stream used by the timeline")?;
        if std::mem::discriminant(&clip.content) != video_kind && !clip.has_recorded_live_media() {
            return Err(
                "The replacement has a different visual type from the timeline source".into(),
            );
        }
        clip.source_width = size.x;
        clip.source_height = size.y;
        clip.source_duration = info.duration;
    }
    for clip in project
        .audio_items_mut()
        .filter(|clip| clip.file.project_path() == Some(path))
    {
        if clip.track_id as usize >= info.audio_streams {
            return Err("The replacement is missing an audio stream used by the timeline".into());
        }
        clip.source_duration = info.duration;
    }
    Ok(())
}

pub(super) fn apply(
    prepared: &mut PreparedEdit,
    request: &ReplaceClipSourceRequest,
    default_duration: Time,
    project_path: &Path,
) -> Result<MutationResult, String> {
    let address = crate::edit::source_replacement_target(&prepared.project, request)?;
    if !request.link
        && native::file_kind(Path::new(&request.source))
            == Some(native::FileKind::Visual(native::VisualMediaKind::Ebi))
    {
        let info = import_ebi(
            prepared,
            Path::new(&request.source),
            request.copy_root.as_deref(),
            project_path,
            default_duration,
        )?;
        return replace(&mut prepared.project, &address, &info);
    }
    let entry = ImportEntry {
        source: request.source.clone(),
        offset_frames: 0,
        targets: Vec::new(),
        properties: InitialClipProperties::default(),
    };
    let (mut sources, staged) = stage_sources(
        &[entry],
        request.link,
        request.copy_root.as_deref(),
        project_path,
    )?;
    if let Some(staged) = staged {
        prepared.staged.push(staged);
    }
    let mut source = sources.pop().expect("one replacement source was staged");
    prepare_import_source(&mut source, request.link)?;
    let mut info = native::inspect(
        source.inspect,
        prepared.project.canvas_size,
        default_duration,
    )?;
    if request.link {
        prepared.linked_sources.push(info.snapshot.clone());
    }
    info.source = Asset::new(source.stored);
    replace(&mut prepared.project, &address, &info)
}

pub(super) fn project_ebi(
    project: &mut Project,
    request: &ReplaceProjectEbiRequest,
    default_duration: Time,
) -> Result<MutationResult, String> {
    if project.video_item(&request.address).is_none() {
        return Err("replacement target video clip was not found".into());
    }
    let info = native::inspect_project_ebi(project, &request.path, default_duration)?;
    replace(project, &request.address, &info)
}

fn replace(
    project: &mut Project,
    address: &shrimply_project_document::project::ItemAddress,
    info: &native::MediaInfo,
) -> Result<MutationResult, String> {
    if info.video_streams != 1 {
        return Err(format!(
            "replacement requires exactly one video/visual stream; source has {}. Audio-only files and multi-stream sources cannot replace this video clip",
            info.video_streams
        ));
    }
    if info.visual_kind == Some(native::VisualMediaKind::Obj) {
        return Err("OBJ source replacement requires new scene modifiers; insert the OBJ as a new clip instead".into());
    }
    let size = info
        .video_sizes
        .first()
        .filter(|size| size.x > 0 && size.y > 0)
        .ok_or("replacement source has no valid visual dimensions")?;
    let item = project
        .video_item_mut(address)
        .ok_or("replacement target video clip was not found")?;
    let old_source = item.source_path().to_path_buf();
    item.file = info.source.clone();
    item.content = native::video_content_for_import(info);
    item.source_duration = info.duration;
    item.source_width = size.x;
    item.source_height = size.y;
    item.track_id = 0;
    item.svg_color_overrides.clear();
    item.video_generation = None;
    Ok(MutationResult {
        changed_item_ids: vec![item.id],
        details: Some(
            serde_json::json!({"old_source":old_source,"source":item.source_path(),"source_specific_settings":"reset","timeline_range":"preserved"}),
        ),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests;
