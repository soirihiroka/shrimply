use panko::Vec2;
use shrimply_preview_provider_nori::{
    Cursor, Modifiers, PointerButton, PreviewBuilder, PreviewCanvas, PreviewContext,
    PreviewEditSink, PreviewFacetKey, PreviewItemGeometry, PreviewProvider, PreviewResponse,
    PreviewTarget, Rect, hit_keypoint,
};

use super::super::TextItem;
use super::{
    AppearanceControls, DragPreview, DragProvider, SHADOW_CONTROL_COLOR, decorated_bounds,
    edit_outcome, screen_map, screen_to_local, shadow_offset, target_mut,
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
    Box::new(DragProvider(TextAppearanceHandler {
        target,
        snapshot: text.clone(),
        geometry,
        appearance: AppearanceControls::resolve(
            &text.outline_width,
            &text.shadow_distance,
            &text.shadow_direction_degrees,
            &text.shadow_width,
            &text.shadow_blur,
            builder,
        ),
        drag: None,
    }))
}

struct TextAppearanceHandler {
    target: PreviewTarget,
    snapshot: TextItem,
    geometry: PreviewItemGeometry,
    appearance: AppearanceControls,
    drag: Option<bool>,
}

impl TextAppearanceHandler {
    fn content_bounds(&self) -> Rect {
        Rect::from_min_size(-self.geometry.anchor_offset, self.geometry.source_size)
    }

    fn hit(&self, point: Vec2, context: &dyn PreviewContext) -> bool {
        let offset = self
            .appearance
            .shadow_offset(self.geometry.transform.rotation_degrees);
        let handle = screen_map(self.geometry, context)
            .transform_point2(self.content_bounds().center() + offset);
        self.appearance.shadow_editable() && hit_keypoint(point, handle)
    }
}

impl DragPreview for TextAppearanceHandler {
    fn draw(&mut self, painter: &PreviewCanvas, context: &dyn PreviewContext) {
        self.appearance.draw(
            painter,
            screen_map(self.geometry, context),
            self.content_bounds(),
            self.geometry.transform.rotation_degrees,
            SHADOW_CONTROL_COLOR,
            false,
        );
    }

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
        let changed = self.appearance.drag_shadow(
            local - self.content_bounds().center(),
            self.geometry.transform.rotation_degrees,
            &mut text.shadow_distance,
            &mut text.shadow_direction_degrees,
            time,
            false,
        );
        if changed {
            self.drag = Some(true);
        }
        changed
    }

    fn end(&mut self, _point: Vec2, _context: &dyn PreviewContext) -> PreviewResponse {
        PreviewResponse::edited(edit_outcome(self.drag.take().unwrap_or(false), true))
    }

    fn cancel(&mut self, edits: &mut dyn PreviewEditSink) -> PreviewResponse {
        let changed = self.drag.take().unwrap_or(false);
        if changed {
            *target_mut::<TextItem>(edits, self.target) = self.snapshot.clone();
        }
        PreviewResponse::edited(edit_outcome(changed, false))
    }
}
