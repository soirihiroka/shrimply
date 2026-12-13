use panko::Vec2;
use shrimply_preview_provider_nori::{
    Cursor, Modifiers, PointerButton, PointerEvent, PreviewBuilder, PreviewCanvas, PreviewContext,
    PreviewEditSink, PreviewFacetKey, PreviewItemGeometry, PreviewProvider, PreviewResponse,
    PreviewTarget, Rect, draw_control_rect, hit_keypoint, selection_color,
};

use super::super::TextItem;
use super::{
    DragPreview, SHADOW_CONTROL_COLOR, apply_shadow_drag, dispatch_pointer, draw_shadow_control,
    edit_outcome, editable, screen_map, screen_to_local, shadow_offset, target_mut,
};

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
    let bounds = super::math::decorated_bounds(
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
    Box::new(TextAppearanceHandler {
        target,
        snapshot: text.clone(),
        geometry,
        outline_width: builder.resolve(&text.outline_width).max(0.0),
        shadow_distance: builder.resolve(&text.shadow_distance).max(0.0),
        shadow_direction_degrees: builder.resolve(&text.shadow_direction_degrees),
        shadow_width: builder.resolve(&text.shadow_width).max(0.0),
        shadow_blur: builder.resolve(&text.shadow_blur).max(0.0),
        distance_editable: editable(&text.shadow_distance),
        direction_editable: editable(&text.shadow_direction_degrees),
        drag: None,
    })
}

struct TextAppearanceHandler {
    target: PreviewTarget,
    snapshot: TextItem,
    geometry: PreviewItemGeometry,
    outline_width: f32,
    shadow_distance: f32,
    shadow_direction_degrees: f32,
    shadow_width: f32,
    shadow_blur: f32,
    distance_editable: bool,
    direction_editable: bool,
    drag: Option<bool>,
}

impl TextAppearanceHandler {
    fn content_bounds(&self) -> Rect {
        Rect::from_min_size(-self.geometry.anchor_offset, self.geometry.source_size)
    }

    fn shadow_offset(&self) -> Vec2 {
        shadow_offset(
            self.shadow_direction_degrees,
            self.geometry.transform.rotation_degrees,
            self.shadow_distance,
        )
    }

    fn hit(&self, point: Vec2, context: &dyn PreviewContext) -> bool {
        let handle = screen_map(self.geometry, context)
            .transform_point2(self.content_bounds().center() + self.shadow_offset());
        (self.distance_editable || self.direction_editable) && hit_keypoint(point, handle)
    }
}

impl DragPreview for TextAppearanceHandler {
    fn hover(
        &mut self,
        point: Vec2,
        _modifiers: Modifiers,
        context: &dyn PreviewContext,
    ) -> (Option<Cursor>, bool) {
        (self.hit(point, context).then_some(Cursor::Grab), false)
    }

    fn begin(
        &mut self,
        point: Vec2,
        _button: PointerButton,
        _modifiers: Modifiers,
        context: &dyn PreviewContext,
        _edits: &mut dyn PreviewEditSink,
    ) -> Option<(Cursor, bool)> {
        self.hit(point, context).then(|| {
            self.drag = Some(false);
            (Cursor::Grabbing, false)
        })
    }

    fn drag(
        &mut self,
        point: Vec2,
        _modifiers: Modifiers,
        context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> bool {
        if self.drag.is_none() {
            return false;
        }
        let Some(local) = screen_to_local(self.geometry, context, point) else {
            return false;
        };
        let time = edits.keyframe_time();
        let text = target_mut::<TextItem>(edits, self.target);
        let changed = apply_shadow_drag(
            local - self.content_bounds().center(),
            self.geometry.transform.rotation_degrees,
            self.distance_editable,
            self.direction_editable,
            &mut text.shadow_distance,
            &mut text.shadow_direction_degrees,
            &mut self.shadow_distance,
            &mut self.shadow_direction_degrees,
            time,
            false,
        );
        if changed {
            self.drag = Some(true);
        }
        changed
    }

    fn end(&mut self, _point: Vec2, _context: &dyn PreviewContext) -> PreviewResponse {
        PreviewResponse::edited(edit_outcome(
            self.drag.take().is_some_and(|changed| changed),
            true,
        ))
    }

    fn cancel(&mut self, edits: &mut dyn PreviewEditSink) -> PreviewResponse {
        let changed = self.drag.take().is_some_and(|changed| changed);
        if changed {
            *target_mut::<TextItem>(edits, self.target) = self.snapshot.clone();
        }
        PreviewResponse::edited(edit_outcome(changed, false))
    }
}

impl PreviewProvider for TextAppearanceHandler {
    fn on_draw(&mut self, painter: &PreviewCanvas, context: &dyn PreviewContext) {
        let map = screen_map(self.geometry, context);
        let content_bounds = self.content_bounds();
        let outline = Vec2::splat(self.outline_width);
        draw_control_rect(
            painter,
            map,
            Rect {
                min: content_bounds.min - outline,
                max: content_bounds.max + outline,
            },
            selection_color(),
        );
        draw_shadow_control(
            painter,
            map,
            content_bounds,
            self.shadow_offset(),
            self.shadow_width + self.shadow_blur,
            SHADOW_CONTROL_COLOR,
            false,
        );
    }

    fn on_pointer(
        &mut self,
        event: PointerEvent<'_>,
        context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewResponse {
        dispatch_pointer(self, event, context, edits)
    }
}
