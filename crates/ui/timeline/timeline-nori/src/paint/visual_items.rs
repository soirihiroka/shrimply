use super::item_decoration::*;
use super::math::{item_rect, preview_media_time_offset};
use super::*;
use shrimply_project_document::{
    project::{CanvasSize, VideoItem, video_media_span, video_natural_end_position},
    source_events,
};

pub fn draw_video_item(
    painter: &TimelinePainter,
    marker: NaturalEndMarker,
    icon: Icon,
    x: f64,
    y: f64,
    view: TimelineViewState,
    selected: bool,
) {
    let (clip_x, clip_width) = item_rect(marker.start, marker.end, x, view);
    draw_timed_item_box(
        painter,
        TimedItemBox {
            marker,
            bounds: rect(clip_x, y, clip_width, TRACK_HEIGHT),
            fill: Color::BLUE5,
            timeline_x: x,
            view,
            selected,
            selected_border_color: Color::BLUE1,
        },
    );
    draw_item_icon(
        painter,
        rect(clip_x, y, clip_width, TRACK_HEIGHT),
        icon,
        Color::BLUE1,
    );
    draw_natural_end_marker(painter, marker, x, y, view, Color::BLUE1);
}

pub fn video_item_icon(content: &VideoItemContent) -> Icon {
    match content {
        VideoItemContent::Gif | VideoItemContent::AnimatedImage => Icon("container3-symbolic"),
        VideoItemContent::Media | VideoItemContent::Live(_) => Icon("video-camera-symbolic"),
        VideoItemContent::Image => Icon("image-symbolic"),
        VideoItemContent::Text(_) => Icon("draw-text-symbolic"),
        VideoItemContent::Shape(_) => Icon("shapes-large-symbolic"),
        VideoItemContent::Paint(_) => Icon("applications-graphics-symbolic"),
        VideoItemContent::Background(_) => Icon("preferences-desktop-wallpaper-symbolic"),
        VideoItemContent::Obj(_) => Icon("3d-object-symbolic"),
        VideoItemContent::Gaussian(_) => Icon("3d-object-symbolic"),
        VideoItemContent::Svg => Icon("boxy-svg-symbolic"),
        VideoItemContent::Pdf(_) => Icon("rich-text-symbolic"),
        VideoItemContent::Manim(_) => Icon("manim-symbolic"),
        VideoItemContent::Ebi(_) => Icon("code-symbolic"),
        VideoItemContent::Blender(_) => Icon("blender-symbolic"),
        VideoItemContent::LayeredImage(_) => Icon("image-symbolic"),
        VideoItemContent::FoldedSequence(_) => Icon("folder-symbolic"),
    }
}

pub fn draw_comment_item(
    painter: &TimelinePainter,
    item: &CommentItem,
    x: f64,
    y: f64,
    view: TimelineViewState,
    selected: bool,
) {
    let (clip_x, clip_width) = item_rect(item.start, item.end, x, view);
    let (accent_color, border_color) = match item.color {
        super::project::CommentColor::Red => (Color::RED5, Color::RED1),
        super::project::CommentColor::Orange => (Color::ORANGE5, Color::ORANGE1),
        super::project::CommentColor::Yellow => (Color::YELLOW5, Color::YELLOW1),
        super::project::CommentColor::Green => (Color::GREEN5, Color::GREEN1),
        super::project::CommentColor::Blue => (Color::BLUE5, Color::BLUE1),
        super::project::CommentColor::Purple => (Color::PURPLE5, Color::PURPLE1),
    };
    decoration::draw_labeled_item_box(
        painter,
        rect(clip_x, y, clip_width, TRACK_HEIGHT),
        accent_color,
        selected.then_some(border_color),
        &item.text,
    );
}

pub fn draw_caption_item(
    painter: &TimelinePainter,
    item: &CaptionItem,
    x: f64,
    y: f64,
    view: TimelineViewState,
    selected: bool,
) {
    let (clip_x, clip_width) = item_rect(item.start, item.end, x, view);
    decoration::draw_labeled_item_box(
        painter,
        rect(clip_x, y, clip_width, TRACK_HEIGHT),
        Color::YELLOW5,
        selected.then_some(Color::YELLOW1),
        &item.text,
    );
}

pub fn video_marker(item: &VideoItem, source_duration: Time) -> NaturalEndMarker {
    let (position, real_start, real_end) = if item.repeats_keyframes() {
        (
            video_natural_end_position(item, source_duration),
            generated_item_natural_span(item).map(|(start, _)| start),
            generated_item_keyframe_span(item).map(|(_, end)| {
                item.start.saturating_add(Time {
                    seconds: end.seconds - item.animation_time_offset.seconds,
                })
            }),
        )
    } else {
        let (start, end) = video_media_span(item, source_duration).unzip();
        (end, start, end)
    };
    NaturalEndMarker {
        start: item.start,
        end: item.end,
        position,
        repeat_interval: video_natural_end_interval(item),
        real_start,
        real_end,
    }
}

pub fn preview_video_marker(
    source: &VideoItem,
    canvas: CanvasSize,
    start: Time,
    end: Time,
    mode: PreviewTimeMode,
) -> NaturalEndMarker {
    let mut preview = source.clone();
    preview.start = start;
    preview.end = end;
    if matches!(mode, PreviewTimeMode::Resize) {
        preview.time_offset = preview_media_time_offset(
            source.time_offset,
            source.start,
            start,
            source.playback_speed,
        );
        preview.animation_time_offset = source
            .animation_time_offset
            .saturating_add(start.signed_sub(source.start));
    }
    video_marker(&preview, source_events::duration_for_item(source, canvas))
}
