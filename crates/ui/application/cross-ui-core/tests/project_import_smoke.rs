use std::path::Path;

use panko_core::{Time, fraction_new};
use shrimply_project_document::project::{
    CanvasSize, InterchangeDocument, ProjectValidationOutcome,
    from_json_value_with_frame_grid_repair, read_project_for_editor,
};
use shrimply_resource_pipeline::CancelToken;

fn verify(path: &Path, import: InterchangeDocument, expect_video: bool, expect_audio: bool) {
    let project = match from_json_value_with_frame_grid_repair(import.project)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    {
        ProjectValidationOutcome::Valid(project) => project,
        ProjectValidationOutcome::FrameGridRepair(_) => {
            panic!("{} requires unexpected frame grid repair", path.display());
        }
    };
    let video = project
        .video_tracks
        .iter()
        .map(|track| track.items.len())
        .sum::<usize>();
    let audio = project
        .audio_tracks
        .iter()
        .map(|track| track.items.len())
        .sum::<usize>();
    assert!(
        !expect_video || video > 0,
        "{} has no video clips",
        path.display()
    );
    assert!(
        !expect_audio || audio > 0,
        "{} has no audio clips",
        path.display()
    );
    assert!(
        !project.assets().is_empty(),
        "{} has no referenced assets",
        path.display()
    );
    let duration = project.duration();
    assert!(
        duration > Time::ZERO,
        "{} has zero duration",
        path.display()
    );
    let destination = path.with_extension("shrimp");
    shrimply_media_import::save_interchange_project(&destination, project, CancelToken::default())
        .unwrap_or_else(|error| panic!("Saving {}: {error}", path.display()));
    let ProjectValidationOutcome::Valid(saved) = read_project_for_editor(&destination).unwrap()
    else {
        panic!("{} requires frame grid repair after save", path.display());
    };
    assert_eq!(saved.duration(), duration);
    eprintln!(
        "{}: {video} video clips, {audio} audio clips, {} import warnings",
        path.display(),
        import.warnings.len()
    );
}

#[test]
fn exported_project_roundtrips() {
    let fixture_directory = std::env::var_os("SHRIMPLY_IMPORT_FIXTURES").unwrap();
    let fixture_directory = Path::new(&fixture_directory);
    let path = fixture_directory.join("native.prproj");
    verify(
        &path,
        shrimply_premiere_parser::from_file(&path).unwrap(),
        true,
        false,
    );

    let path = fixture_directory.join("legacy.xml");
    let text = std::fs::read_to_string(&path).unwrap();
    let xml = roxmltree::Document::parse_with_options(
        &text,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        },
    )
    .unwrap();
    verify(
        &path,
        shrimply_premiere_parser::from_xmeml_document(&path, &xml).unwrap(),
        true,
        true,
    );

    let path = fixture_directory.join("edit.fcpxmld");
    verify(
        &path,
        shrimply_fcpxml_parser::from_file(&path).unwrap(),
        true,
        true,
    );

    let path = fixture_directory.join("legacy.otio");
    verify(
        &path,
        shrimply_otio_parser::from_file(
            &path,
            CanvasSize {
                width: 1920,
                height: 1080,
            },
            fraction_new(30, 1),
        )
        .unwrap(),
        true,
        false,
    );

    for (name, expect_video, expect_audio) in
        [("native.drp", false, true), ("nested.drt", true, false)]
    {
        let path = fixture_directory.join(name);
        verify(
            &path,
            shrimply_resolve_parser::from_file(&path).unwrap(),
            expect_video,
            expect_audio,
        );
    }
}
