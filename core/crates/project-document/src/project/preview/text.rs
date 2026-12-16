use panko::Vec2;
use shrimply_preview_provider_nori::{
    Cursor, DragPreview, DragProvider, Modifiers, PointerDrag, PointerInput, PreviewBuilder,
    PreviewCanvas, PreviewContext, PreviewEditSink, PreviewFacetKey, PreviewItemGeometry,
    PreviewProvider, PreviewTarget, Rect, hit_keypoint, target_mut,
};

use super::super::TextItem;
use super::{AppearanceControls, decorated_bounds, screen_map, screen_to_local, shadow_offset};

pub const APPEARANCE_FACET: PreviewFacetKey = PreviewFacetKey::new("text.appearance");

pub fn size(text: &TextItem, builder: &impl PreviewBuilder) -> Vec2 {
    let content = builder.resolve(&text.text);
    let font_size = builder.resolve(&text.font_size).max(1.0);
    let tracking = builder.resolve(&text.tracking);
    let line_height = builder.resolve(&text.line_height).max(0.1);
    let (lines, characters) = content.lines().fold((0usize, 0usize), |current, line| {
        (current.0 + 1, current.1.max(line.chars().count()))
    });
    let characters = characters.max(1) as f32;
    Vec2::new(
        characters * font_size * 0.6 + (characters - 1.0) * tracking,
        lines.max(1) as f32 * font_size * line_height,
    )
    .max(Vec2::ONE)
}

pub(super) fn bounds(
    text: &TextItem,
    size: Vec2,
    rotation_degrees: f32,
    builder: &impl PreviewBuilder,
) -> (Rect, Vec2, Vec2) {
    let anchor = Vec2::new(
        match builder.resolve(&text.h_align) {
            super::super::TextHorizontalAlign::Left => 0.0,
            super::super::TextHorizontalAlign::Center | super::super::TextHorizontalAlign::Fill => {
                size.x * 0.5
            }
            super::super::TextHorizontalAlign::Right => size.x,
        },
        match builder.resolve(&text.v_align) {
            super::super::VerticalAlign::Top => 0.0,
            super::super::VerticalAlign::Middle => size.y * 0.5,
            super::super::VerticalAlign::Bottom => size.y,
        },
    );
    let content = Rect::from_min_size(-anchor, size);
    let offset = shadow_offset(
        builder.resolve(&text.shadow_direction_degrees),
        rotation_degrees,
        builder.resolve(&text.shadow_distance),
    );
    let bounds = decorated_bounds(
        content,
        builder.resolve(&text.outline_width),
        offset,
        builder.resolve(&text.shadow_width),
        builder.resolve(&text.shadow_blur),
        builder.resolve(&text.background_padding).max(Vec2::ZERO),
    );
    (bounds, bounds.size() - content.size(), anchor)
}

pub fn provider(
    text: &TextItem,
    target: PreviewTarget,
    geometry: PreviewItemGeometry,
    builder: &impl PreviewBuilder,
) -> Box<dyn PreviewProvider> {
    Box::new(DragProvider::new(
        target,
        TextAppearanceHandler {
            geometry,
            appearance: AppearanceControls::resolve(
                &text.outline_width,
                &text.shadow_distance,
                &text.shadow_direction_degrees,
                &text.shadow_width,
                &text.shadow_blur,
                builder,
            ),
        },
    ))
}

struct TextAppearanceHandler {
    geometry: PreviewItemGeometry,
    appearance: AppearanceControls,
}

impl TextAppearanceHandler {
    fn content_bounds(&self) -> Rect {
        Rect::from_min_size(-self.geometry.anchor_offset, self.geometry.source_size)
    }
}

impl DragPreview for TextAppearanceHandler {
    type Target = TextItem;
    type Drag = ();

    fn hit(&self, input: PointerInput, context: &dyn PreviewContext) -> Option<((), Cursor)> {
        let point = input.sample.position;
        let offset = self
            .appearance
            .shadow_offset(self.geometry.transform.rotation_degrees);
        let handle = screen_map(self.geometry, context)
            .transform_point2(self.content_bounds().center() + offset);
        (self.appearance.shadow_editable() && hit_keypoint(point, handle))
            .then_some(((), Cursor::Grab))
    }

    fn draw(
        &mut self,
        painter: &PreviewCanvas,
        context: &dyn PreviewContext,
        _drag: Option<&Self::Drag>,
    ) {
        self.appearance.draw(
            painter,
            screen_map(self.geometry, context),
            self.content_bounds(),
            self.geometry.transform.rotation_degrees,
            1.0,
            false,
        );
    }

    fn drag(
        &mut self,
        drag: &PointerDrag<Self::Drag>,
        _modifiers: Modifiers,
        context: &dyn PreviewContext,
        target: PreviewTarget,
        edits: &mut dyn PreviewEditSink,
    ) -> bool {
        let Some(local) = screen_to_local(self.geometry, context, drag.position) else {
            return false;
        };
        let time = edits.keyframe_time();
        let text = target_mut::<TextItem>(edits, target);
        self.appearance.drag_shadow(
            local - self.content_bounds().center(),
            self.geometry.transform.rotation_degrees,
            &mut text.shadow_distance,
            &mut text.shadow_direction_degrees,
            time,
            false,
        )
    }
}
