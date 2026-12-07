use super::*;
use crate::{preview, protocol::*};
use shrimply_project_document::project::{
    TransitionSide, VideoItemContent, VisualModifier, VisualTrack, VisualTransition,
};
use shrimply_visual_modifiers::{ModifierEffect, rasterize::RasterizeModifier};

struct Fixture {
    root: PathBuf,
    project: Project,
    address: ClipAddress,
    source: PathBuf,
    project_path: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("shrimply-replace-source-{}", Uuid::new_v4()));
        let sources = root.join("sources");
        let project_dir = root.join("project");
        fs::create_dir_all(&sources).unwrap();
        fs::create_dir_all(&project_dir).unwrap();
        let source = sources.join("new.ebi");
        fs::write(sources.join("duration.ebi"), "let length=3s").unwrap();
        fs::write(
            &source,
            "import \"./duration\" as timing\nwait(timing.length)",
        )
        .unwrap();
        let old = sources.join("old.ebi");
        fs::write(&old, "wait(5s)").unwrap();
        let mut project = Project::default();
        project.fps = 30.into();
        project.canvas_size.width = 1080;
        project.canvas_size.height = 1920;
        project.video_tracks.push(VisualTrack::default());
        let info = native::inspect(old, project.canvas_size, Time { seconds: 5.into() }).unwrap();
        let start = time_from_frame(372, project.fps).unwrap();
        native::apply_media_to_tracks(&mut project, &info, TrackKind::Video, &[0], start).unwrap();
        let item = &mut project.video_tracks[0].items[0];
        item.content = VideoItemContent::Manim(Box::default());
        item.group_id = Some(12);
        item.end = time_from_frame(503, 30.into()).unwrap();
        item.time_offset = Time {
            seconds: panko_core::fraction_new(1, 10),
        };
        item.animation_time_offset = Time {
            seconds: panko_core::fraction_new(1, 5),
        };
        item.playback_speed = panko_core::fraction_new(2, 3);
        item.source_width = 640;
        item.source_height = 360;
        item.modifiers
            .push(VisualModifier::new(ModifierEffect::Rasterize(
                RasterizeModifier::new([1080.0, 1920.0].into()),
            )));
        item.transitions.intro = Some(VisualTransition::new(
            TransitionSide::Intro,
            Time {
                seconds: panko_core::fraction_new(1, 5),
            },
            project.canvas_size,
        ));
        let mut rotation = serde_json::to_value(&item.transform.rotation_degrees).unwrap();
        rotation["base"]["const"] = serde_json::json!(17.0);
        item.transform.rotation_degrees = serde_json::from_value(rotation).unwrap();
        let mut opacity = serde_json::to_value(&item.compositing.opacity).unwrap();
        opacity["base"]["const"] = serde_json::json!(0.65);
        item.compositing.opacity = serde_json::from_value(opacity).unwrap();
        let address = ClipAddress::Video {
            sequence_path: Vec::new(),
            track_id: project.video_tracks[0].id,
            item_id: project.video_tracks[0].items[0].id,
        };
        Self {
            root,
            project,
            address,
            source,
            project_path: project_dir.join("test.shrimp"),
        }
    }
    fn replacement(&self, link: bool) -> ReplaceClipSourceRequest {
        ReplaceClipSourceRequest {
            address: self.address.clone(),
            source: self.source.to_string_lossy().into_owned(),
            link,
            copy_root: None,
        }
    }
    fn request(&self, operations: Vec<EditOperation>) -> EditRequest {
        EditRequest {
            history_label: "Replace animation".into(),
            frame: None,
            scope: None,
            operations,
        }
    }
    fn prepare(&self, request: &EditRequest) -> Result<PreparedEdit, String> {
        prepare(
            self.project.clone(),
            request,
            0,
            SequenceScopeId::root(),
            Time { seconds: 5.into() },
            &self.project_path,
        )
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).expect("clean source replacement fixture");
    }
}

#[test]
fn replace_clip_source_preserves_every_placement_and_effect_field() {
    let fixture = Fixture::new();
    let before = &fixture.project.video_tracks[0].items[0];
    let prepared = fixture
        .prepare(&fixture.request(vec![EditOperation::ReplaceClipSource(
            fixture.replacement(true),
        )]))
        .unwrap();
    let after = &prepared.project.video_tracks[0].items[0];
    assert!(matches!(after.content, VideoItemContent::Ebi(_)));
    assert_eq!(after.file.path(), fixture.source.canonicalize().unwrap());
    assert_eq!(after.source_duration.seconds, panko_core::Fraction::from(3));
    assert_eq!((after.source_width, after.source_height), (1080, 1920));
    let mut before = serde_json::to_value(before).unwrap();
    let mut after = serde_json::to_value(after).unwrap();
    for field in [
        "file",
        "content",
        "source_duration",
        "source_width",
        "source_height",
        "track_id",
        "svg_color_overrides",
        "video_generation",
    ] {
        before.as_object_mut().unwrap().remove(field);
        after.as_object_mut().unwrap().remove(field);
    }
    assert_eq!(before, after);
    let results = prepared.results().unwrap();
    assert_eq!(
        results[0].changed_addresses[0].item_id(),
        fixture.address.item_id()
    );
    assert!(results[0].deleted_addresses.is_empty());
}

#[test]
fn project_text_and_ebi_replacement_share_an_atomic_batch() {
    let mut fixture = Fixture::new();
    let old = "scene/old.ebi";
    let entry = "scene/title.ebi";
    let original = "wait(5s)";
    fixture
        .project
        .text_files
        .write(old.into(), original.into(), None)
        .unwrap();
    let item = fixture.project.video_item_mut(&fixture.address).unwrap();
    let mut settings = shrimply_project_document::project::EbiItem::default();
    settings.project_file = Some(old.into());
    item.content = VideoItemContent::Ebi(Box::new(settings));
    item.file = Asset::default();

    let operations = vec![
        EditOperation::WriteProjectFile(WriteProjectFileRequest {
            path: "duration.ebi".into(),
            text: "let length=3s".into(),
            if_digest: None,
        }),
        EditOperation::WriteProjectFile(WriteProjectFileRequest {
            path: entry.into(),
            text: "import \"../duration\" as timing\nwait(timing.length)".into(),
            if_digest: None,
        }),
        EditOperation::RemoveProjectFile(RemoveProjectFileRequest {
            path: old.into(),
            if_digest: shrimply_project_document::project::text_digest(original),
        }),
        EditOperation::ReplaceProjectEbi(ReplaceProjectEbiRequest {
            address: fixture.address.clone(),
            path: entry.into(),
        }),
    ];
    let request = fixture.request(operations.clone());
    let preview = preview::dry_run(
        &ApiCall {
            name: "run_edit_script".into(),
            arguments: serde_json::to_value(RunEditScriptRequest {
                frame: None,
                scope: None,
                operations,
            })
            .unwrap(),
            dry_run: true,
            if_revision: None,
        },
        &preview::saved_snapshot(
            fixture.project.clone(),
            fixture.project_path.to_string_lossy().into_owned(),
        ),
    )
    .unwrap();
    assert_eq!(preview["validation"], "partial");

    let prepared = fixture.prepare(&request).unwrap();
    let item = prepared.project.video_item(&fixture.address).unwrap();
    assert_eq!(item.project_text_path(), Some(entry));
    assert_eq!(item.source_duration, Time::from_seconds(3));
    assert_eq!(prepared.project.text_files.get(old), None);
    assert!(prepared.project.assets().is_empty());
}

#[test]
fn replace_clip_source_copy_root_promotes_dependencies_together() {
    let fixture = Fixture::new();
    let root = fixture.source.parent().unwrap();
    fs::write(
        root.join("duration.ebi"),
        r#"let length=read<Duration>("duration.json")"#,
    )
    .unwrap();
    fs::write(root.join("duration.json"), r#""3s""#).unwrap();
    let mut replacement = fixture.replacement(false);
    replacement.copy_root = Some(
        fixture
            .source
            .parent()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
    );
    let mut prepared = fixture
        .prepare(&fixture.request(vec![EditOperation::ReplaceClipSource(replacement)]))
        .unwrap();
    let entry = prepared.project.video_tracks[0].items[0]
        .project_text_path()
        .unwrap()
        .to_owned();
    assert_eq!(entry, "ebi/new.ebi");
    assert!(
        prepared
            .project
            .text_files
            .get("ebi/duration.ebi")
            .is_some()
    );
    let dependency = prepared
        .project
        .asset_files
        .get("ebi/duration.json")
        .unwrap()
        .path()
        .to_owned();
    assert!(!dependency.exists());
    prepared.promote().unwrap();
    assert!(dependency.is_file());
    assert_eq!(
        native::inspect_project_ebi(&prepared.project, &entry, Time { seconds: 5.into() })
            .unwrap()
            .duration
            .seconds,
        panko_core::Fraction::from(3)
    );
}

#[test]
fn replace_clip_source_failure_discards_all_staged_operations() {
    let fixture = Fixture::new();
    let before = serde_json::to_value(&fixture.project).unwrap();
    let bad = fixture.root.join("broken.ebi");
    fs::write(&bad, "repeat {").unwrap();
    let mut second = fixture.replacement(false);
    second.source = bad.to_string_lossy().into_owned();
    let request = fixture.request(vec![
        EditOperation::ReplaceClipSource(fixture.replacement(true)),
        EditOperation::ReplaceClipSource(second),
    ]);
    let error = match fixture.prepare(&request) {
        Ok(_) => panic!("bad source accepted"),
        Err(error) => error,
    };
    assert!(
        error.contains("operation 1 (replace_clip_source) failed"),
        "{error}"
    );
    assert_eq!(before, serde_json::to_value(&fixture.project).unwrap());
    let staged = fixture
        .project_path
        .parent()
        .unwrap()
        .join("media/imported");
    assert!(!staged.exists() || fs::read_dir(staged).unwrap().next().is_none());
}

#[test]
fn replace_clip_source_dry_run_validates_without_executing_or_copying() {
    let fixture = Fixture::new();
    // Invalid source code still permits request-only preview: no code is run.
    fs::write(&fixture.source, "repeat {").unwrap();
    let snapshot = preview::saved_snapshot(
        fixture.project.clone(),
        fixture.project_path.to_string_lossy().into_owned(),
    );
    let call = ApiCall {
        name: "replace_clip_source".into(),
        arguments: serde_json::to_value(fixture.replacement(false)).unwrap(),
        dry_run: true,
        if_revision: Some(preview::revision(&fixture.project).unwrap()),
    };
    let result = preview::dry_run(&call, &snapshot).unwrap();
    assert_eq!(result["validation"], "partial");
    assert_eq!(
        result["deferred"][0]["operation"]["type"],
        "replace_clip_source"
    );
    assert!(
        !fixture
            .project_path
            .parent()
            .unwrap()
            .join("media")
            .exists()
    );
    let mut conflict = call.clone();
    conflict.if_revision = Some("stale".into());
    assert!(
        preview::dry_run(&conflict, &snapshot)
            .unwrap_err()
            .contains("revision conflict")
    );
    let mut missing = call;
    missing.arguments["address"]["item_id"] = serde_json::json!(Uuid::new_v4().to_string());
    assert!(
        preview::dry_run(&missing, &snapshot)
            .unwrap_err()
            .contains("target video clip was not found")
    );
}

#[test]
fn replace_clip_source_detects_link_changes_before_commit() {
    let fixture = Fixture::new();
    let prepared = fixture
        .prepare(&fixture.request(vec![EditOperation::ReplaceClipSource(
            fixture.replacement(true),
        )]))
        .unwrap();
    fs::write(&fixture.source, "wait(9s)").unwrap();
    assert!(prepared.ensure_linked_sources_current().is_err());
}

#[test]
fn replace_clip_source_rejects_audio_only_sources_without_changing_the_clip() {
    let fixture = Fixture::new();
    let source = fixture.root.join("sound.wav");
    let samples = 800u32;
    let mut wave = Vec::new();
    wave.extend_from_slice(b"RIFF");
    wave.extend_from_slice(&(36 + samples).to_le_bytes());
    wave.extend_from_slice(b"WAVEfmt ");
    wave.extend_from_slice(&16u32.to_le_bytes());
    wave.extend_from_slice(&1u16.to_le_bytes());
    wave.extend_from_slice(&1u16.to_le_bytes());
    wave.extend_from_slice(&8000u32.to_le_bytes());
    wave.extend_from_slice(&8000u32.to_le_bytes());
    wave.extend_from_slice(&1u16.to_le_bytes());
    wave.extend_from_slice(&8u16.to_le_bytes());
    wave.extend_from_slice(b"data");
    wave.extend_from_slice(&samples.to_le_bytes());
    wave.resize(wave.len() + samples as usize, 128);
    fs::write(&source, wave).unwrap();
    let mut replacement = fixture.replacement(true);
    replacement.source = source.to_string_lossy().into_owned();
    let before = serde_json::to_value(&fixture.project).unwrap();
    let error = match fixture
        .prepare(&fixture.request(vec![EditOperation::ReplaceClipSource(replacement)]))
    {
        Ok(_) => panic!("audio accepted as visual source"),
        Err(error) => error,
    };
    assert!(error.contains("exactly one video/visual stream"), "{error}");
    assert_eq!(before, serde_json::to_value(&fixture.project).unwrap());
}

#[test]
fn replace_clip_source_preview_defers_addresses_changed_by_earlier_operations() {
    let mut fixture = Fixture::new();
    fixture.project.video_tracks.push(VisualTrack::default());
    let destination = TrackAddress::Video {
        sequence_path: Vec::new(),
        track_id: fixture.project.video_tracks[1].id,
    };
    let moved = destination.item(fixture.address.item_id());
    let mut second = fixture.replacement(true);
    second.address = moved;
    let operations = vec![
        EditOperation::ReplaceClipSource(fixture.replacement(true)),
        EditOperation::MoveClip(MoveClipRequest {
            address: fixture.address.clone(),
            start_frame: Some(372),
            offset_frames: None,
            destination: Some(destination),
            collision: CollisionBehavior::Reject,
        }),
        EditOperation::ReplaceClipSource(second),
    ];
    let snapshot = preview::saved_snapshot(
        fixture.project.clone(),
        fixture.project_path.to_string_lossy().into_owned(),
    );
    let call = ApiCall {
        name: "run_edit_script".into(),
        arguments: serde_json::json!({"operations":operations}),
        dry_run: true,
        if_revision: None,
    };
    let result = preview::dry_run(&call, &snapshot).unwrap();
    assert_eq!(result["deferred"].as_array().unwrap().len(), 3);
    assert_eq!(
        result["deferred"][2]["reason"],
        "depends on deferred operations"
    );
    let prepared = fixture.prepare(&fixture.request(operations)).unwrap();
    assert!(prepared.project.video_tracks[0].items.is_empty());
    assert!(matches!(
        prepared.project.video_tracks[1].items[0].content,
        VideoItemContent::Ebi(_)
    ));
}

#[test]
fn replace_clip_source_ebi_retains_vector_capabilities_and_rejects_unavailable_path_effects() {
    let fixture = Fixture::new();
    let mut prepared = fixture
        .prepare(&fixture.request(vec![EditOperation::ReplaceClipSource(
            fixture.replacement(true),
        )]))
        .unwrap();
    let item = &mut prepared.project.video_tracks[0].items[0];
    assert_eq!(
        item.source_visual_kind(),
        shrimply_visual_modifiers::VisualKind::Vector
    );
    assert_eq!(
        item.modifier_output_kind().unwrap(),
        shrimply_visual_modifiers::VisualKind::Raster
    );
    item.modifiers = vec![VisualModifier::new(ModifierEffect::Vector(Box::new(
        shrimply_visual_modifiers::VectorModifierEffect::ShakyPath(Box::default()),
    )))];
    assert!(
        item.modifier_output_kind()
            .unwrap_err()
            .contains("recorded Ebi drawing commands")
    );
}

#[test]
fn media_bin_regression_renames_and_replaces_blob_without_moving_existing_clip() {
    fn blob(path: &str, samples: u32) -> Asset {
        let data_bytes = samples * 2;
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + data_bytes).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(48_000u32.to_le_bytes());
        wav.extend(96_000u32.to_le_bytes());
        wav.extend(2u16.to_le_bytes());
        wav.extend(16u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend(data_bytes.to_le_bytes());
        wav.resize(wav.len() + data_bytes as usize, 0);
        let bytes: std::sync::Arc<[u8]> = wav.into();
        let mut asset = Asset::new(path);
        asset.bind_reader(bytes.len() as u64, move || Ok(Box::new(std::io::Cursor::new(bytes.clone()))));
        asset
    }
    use shrimply_project_document::project::{AudioItem, AudioTrack};
    let mut project = Project::default();
    let original = blob("blobs/original.wav", 48_000);
    let replacement = blob("blobs/replacement.wav", 96_000);
    let from = "media/original.wav";
    let to = "clips/voice";
    let choose = "media/replacement.wav";
    project.insert_asset(from.into(), original.clone()).unwrap();
    project.insert_asset(choose.into(), replacement.clone()).unwrap();
    project.audio_tracks.push(AudioTrack::default());
    project.audio_tracks[0].items.push(AudioItem::builder(Time::ZERO, Time::from_seconds(1))
        .file(original.clone().with_project_path(from)).source_duration(Time::from_seconds(1)).build());
    project.rename_project_file(from, to).unwrap();
    let renamed = project.audio_items().next().unwrap();
    assert_eq!(renamed.file.project_path(), Some(to));
    assert_eq!(renamed.file.path(), original.path());
    assert!(!project.asset_files.contains_key(from));
    let edit = replace_bin_with_blob(project, to, choose, Time::from_seconds(3)).unwrap();
    let clip = edit.project.audio_items().next().unwrap();
    assert_eq!(clip.file.project_path(), Some(to));
    assert_eq!(clip.file.path(), replacement.path());
    assert!(clip.file.has_bound_reader());
    assert_eq!(clip.end, Time::from_seconds(1));
    assert_eq!(clip.source_duration, Time::from_seconds(2));
    edit.project.validate().unwrap();
}
