use panko::Vec2;
use shrimply_preview_render_core::live_clip_frame_transform;
use shrimply_project_document::project::{CanvasSize, LiveInput, Time, VideoItem};
use shrimply_video_recording::live_preview::{ItemCapture, item_frame};

#[test]
fn one_stream_tracks_native_display_dimensions_across_source_resizes() {
    let canvas = CanvasSize {
        width: 1920,
        height: 1080,
    };
    let item = VideoItem::live_video_item(
        canvas,
        Time::ZERO,
        Time::from_fraction(1, 1),
        LiveInput::screen(),
    );
    let capture = ItemCapture::start(item.id);
    let encoded = (960, 540);
    let mut serial = None;
    for (display_size, min) in [
        ((1920, 1080), Vec2::ZERO),
        ((1280, 720), Vec2::new(320.0, 180.0)),
        ((2560, 1440), Vec2::new(-320.0, -180.0)),
    ] {
        capture.publish_rgba(
            encoded,
            display_size,
            vec![64; (encoded.0 * encoded.1 * 4) as usize],
        );
        let frame = item_frame(item.id).unwrap();
        assert_ne!(serial.replace(frame.serial), Some(frame.serial));
        assert_eq!((frame.width, frame.height), encoded);
        let bounds = frame.bounds_in_clip(1920, 1080);
        let max = min + Vec2::new(display_size.0 as f32, display_size.1 as f32);
        assert_eq!((bounds.min, bounds.max), (min, max));
        let mapping = live_clip_frame_transform(&item, &frame);
        assert!((mapping.transform_point2(Vec2::ZERO) - min).length() < 0.001);
        assert!((mapping.transform_point2(Vec2::new(960.0, 540.0)) - max).length() < 0.001);
    }
    capture.finish();
}
