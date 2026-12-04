use super::*;
use shrimply_editor_state::{player_state, preferences};
use shrimply_preview_interaction_nori::captions::{self, CaptionAppearance};
use shrimply_preview_provider_nori::{PointerButton, PointerEvent};
use shrimply_timeline_nori::selection_state;

pub(in crate::macos::canvas) fn appearance(
    size: NSSize,
    prefs: &preferences::PreferencesSnapshot,
    bottom_inset: f32,
) -> CaptionAppearance {
    CaptionAppearance {
        preview_rect: shrimply_components_nori::Rect::from_min_size(
            panko::Vec2::ZERO,
            panko::Vec2::new(size.width as f32, size.height as f32),
        ),
        font_size: prefs.caption_font_size,
        background_color: prefs.caption_background_color,
        bottom_inset,
    }
}

impl CanvasView {
    pub(super) fn preview_caption_pointer(&self, event: &PointerEvent<'_>) -> Result<bool, String> {
        let session = &self.ivars().session;
        let player = player_state::snapshot(&session.player_state);
        let prefs = preferences::snapshot(&session.preferences);
        let mut split = None;
        {
            let mut content = self.ivars().content.borrow_mut();
            let Content::Preview(state) = &mut *content else {
                return Ok(false);
            };
            let point = match event {
                PointerEvent::Hover(input) => Some(input.sample.position),
                PointerEvent::Begin(input) if input.button == PointerButton::Primary => {
                    Some(input.sample.position)
                }
                _ => None,
            };
            let target = if state.surface.is_idle()
                && (!matches!(event, PointerEvent::Hover(_))
                    || state.surface.guide_cursor()
                        == shrimply_preview_interaction_nori::guides::GuideCursor::Default)
            {
                point.and_then(|point| {
                    let project = session.project.borrow();
                    let address =
                        selection_state::focused_item_address(&session.selection_state, &project)?;
                    let byte = captions::split_at_position(
                        &project,
                        &address,
                        player.position,
                        appearance(self.bounds().size, &prefs, state.caption_bottom_inset),
                        point,
                    )?;
                    Some((address, byte))
                })
            } else {
                None
            };
            let previous = state.caption_split_hover;
            state.caption_split_hover =
                if matches!(event, PointerEvent::Hover(_)) && target.is_some() {
                    point
                } else {
                    None
                };
            if previous != state.caption_split_hover {
                self.ivars().surface_dirty.set(true);
            }
            if state.caption_split_hover.is_some() {
                objc2_app_kit::NSCursor::IBeamCursor().set();
                return Ok(true);
            }
            if previous.is_some()
                && state.surface.guide_cursor()
                    == shrimply_preview_interaction_nori::guides::GuideCursor::Default
            {
                objc2_app_kit::NSCursor::arrowCursor().set();
            }
            if matches!(event, PointerEvent::Begin(_)) {
                split = target;
            }
        }
        let Some((address, byte)) = split else {
            return Ok(false);
        };
        let right = {
            let mut project = session.project.borrow_mut();
            let (_, right) = shrimply_timeline_nori::edit::split_caption(
                &mut project,
                &address,
                player.position,
                byte,
            )?;
            shrimply_project_document::project::commit_edit(&project, "split-preview-caption");
            right
        };
        {
            let project = session.project.borrow();
            selection_state::set_selected_item_addresses(
                &session.selection_state,
                &project,
                vec![right.clone()],
                Some(right),
            );
        }
        player_state::refresh_project(
            &session.player_state,
            player_state::ProjectChange {
                captions: true,
                inspector: true,
                ..Default::default()
            },
        );
        self.ivars().surface_dirty.set(true);
        Ok(true)
    }
}
