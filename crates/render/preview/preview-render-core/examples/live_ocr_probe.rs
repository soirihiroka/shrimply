use shrimply_preview_render_core::{CompositeAccuracy, Scene};
use shrimply_project_document::project::{LiveInput, Project, Time, VideoItem, VisualTrack};
use shrimply_video_recording::live_preview;

fn main() {
    let mut project = Project::default();
    let mut track = VisualTrack::default();
    track.items.push(VideoItem::live_video_item(
        project.canvas_size,
        Time::ZERO,
        Time::from_seconds(2),
        LiveInput::new(Default::default()),
    ));
    track.items.push(VideoItem::shape_item(
        project.canvas_size,
        Time::from_seconds(2),
        Time::from_seconds(4),
    ));
    let track_id = track.id;
    project.video_tracks.push(track);
    let mut scene = Scene::default();
    scene.enable_live_recording();
    let mut contains_live = |time| {
        scene.request_frame();
        scene.prepare(&project, time, CompositeAccuracy::FULLY_ACCURATE)
            .unwrap().expect("preview frame plan").contains_live_input
    };
    assert!(contains_live(Time::from_seconds(1)), "a live clip waiting for frames must be excluded");
    assert!(!contains_live(Time::from_seconds(3)), "ordinary media remains eligible for OCR");
    live_preview::begin(track_id, Time::from_seconds(3), None);
    assert!(contains_live(Time::from_seconds(3)), "quick live capture must be excluded from startup");
    live_preview::clear();
    assert!(!contains_live(Time::from_seconds(3)), "eligibility resumes when the live capture ends");
    println!("Live preview is OCR-ineligible before its first frame, and ordinary preview remains eligible");
}
