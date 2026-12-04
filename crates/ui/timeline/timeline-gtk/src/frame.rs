use super::*;
#[allow(clippy::too_many_arguments)]
pub(super) fn timeline_gtk(
    scene: &mut shrimply_timeline_nori::scene::Scene,
    painter: &TimelinePainter,
    width: f64,
    height: f64,
    accent_color: Color,
) {
    scene.draw_frame(
        painter.canvas(),
        vec2(width as f32, height as f32),
        shrimply_timeline_nori::scene::Frame {
            before_seek: None,
            accent_color,
            active_audio_recording_key: None,
            active_video_recording_key: None,
            live_recording: None,
            live_video_recording: None,
        },
    );
}
