use super::*;
use crate::editor::{Player, inspect::Inspection, layout::GAP};
use panko_core::Time;
use shrimply_cross_ui_core::editor::EditorSession;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_editor_state::preferences;
use shrimply_inspector_core::preview::{Preview, media_kind, waveform_bars};
use shrimply_project_document::project::ItemKind;
use std::time::Duration;

pub(super) struct Clip<'a> {
    pub inspection: &'a mut Inspection,
    pub model: Option<&'a Preview>,
    pub session: &'a EditorSession,
    #[cfg(target_arch = "wasm32")]
    pub media: &'a mut crate::editor::browser::Media,
    #[cfg(target_arch = "wasm32")]
    pub waves: &'a shrimply_timeline_nori::audio::waveform::WaveformMap,
    #[cfg(not(target_arch = "wasm32"))]
    pub prefs: &'a preferences::PreferencesSnapshot,
    pub gpu: &'a mut Gpu,
    pub scale: f32,
    pub elapsed: Duration,
    pub player: player_state::Snapshot,
    pub range: Option<[Time; 2]>,
}

impl Clip<'_> {
    pub fn draw(mut self, ui: &mut Ui<'_>, bounds: Rect) -> f32 {
        let kind = media_kind(&self.inspection.target);
        let transport = matches!(kind, Some(ItemKind::Audio | ItemKind::Video));
        let bar_height = if transport {
            2. * (BUTTON + GAP)
        } else {
            BUTTON
        };
        let width = bounds.width();
        let preferred = if self.inspection.video.is_some() {
            let size = self.session.project.borrow().canvas_size;
            width * size.height.max(1) as f32 / size.width.max(1) as f32
        } else if kind == Some(ItemKind::Audio) {
            96.
        } else {
            BUTTON
        };
        let height = preferred.min((bounds.height() - bar_height - 2. * BUTTON).max(0.));
        if height > 0. && width > 0. {
            let w = if self.inspection.video.is_some() {
                width * (height / preferred)
            } else {
                width
            };
            let body = Rect::from_xywh(bounds.center().x - w / 2., bounds.top(), w, height);
            ui.with_clip(body, |ui| self.body(ui, body));
        }
        #[cfg(target_arch = "wasm32")]
        if (height <= 0. || width <= 0.)
            && let Some(video) = &mut self.inspection.video
        {
            video.release_decoder();
        }
        let bar = Rect::from_xywh(bounds.left(), bounds.top() + height, width, bar_height);
        if transport {
            transport::controls(
                ui,
                bar,
                self.player,
                Player::Inspect,
                self.range,
                Some(false),
            );
        } else {
            ui.draw(
                Button::new("Info", Action::InspectInfo)
                    .style(ButtonStyle::TEXT)
                    .child(Icon::new("info-outline-symbolic")),
                Rect::from_xywh(bar.right() - BUTTON - GAP, bar.top(), BUTTON, BUTTON),
            );
        }
        bar.bottom().min(bounds.bottom())
    }

    fn body(&mut self, ui: &mut Ui<'_>, bounds: Rect) {
        if let Some(video) = &mut self.inspection.video {
            #[cfg(target_arch = "wasm32")]
            {
                let mut state = self.player;
                if let Some([start, end]) = self.range
                    && !(start..end).contains(&state.position)
                {
                    state.position = start;
                }
                let project = self.session.project.borrow();
                let shared =
                    self.media
                        .video
                        .inspection_view(&self.inspection.target, &project, state);
                let view = if let Some(view) = shared {
                    video.release_decoder();
                    Ok(view)
                } else {
                    video.preview(
                        &mut self.media.sources,
                        &project,
                        state,
                        &mut self.gpu.renderer,
                        bounds.size() * self.scale,
                        Some(&self.media.video),
                    )
                };
                match view {
                    Ok(view) => ui.painter.canvas().image_view_premultiplied(
                        ika_rect(bounds),
                        view,
                        1.,
                        ika::gpu::scene::ImageSampling::Linear,
                    ),
                    Err(error) => return ui.label(bounds, &error, 13.),
                }
                if !video.pending() {
                    return;
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let result = video.draw(
                    self.gpu,
                    ui.painter.canvas(),
                    bounds,
                    self.scale,
                    self.prefs,
                );
                if let Some(error) = result.err().as_ref().or(video.error.as_ref()) {
                    ui.label(bounds, error, 13.);
                    return;
                }
                if !video.pending {
                    return;
                }
            }
        } else {
            #[cfg(target_arch = "wasm32")]
            {
                use shrimply_inspector_core::preview;
                let project = self.session.project.borrow();
                if let Some(address) = preview::preview_address(
                    &project,
                    &self.inspection.target,
                    self.player.position,
                ) {
                    if let Some(text) = project.item(&address).and_then(preview::text) {
                        return ui.label(bounds, text, 13.);
                    }
                    if let (Some(Some(wave)), Some(range)) =
                        (self.waves.get(&address.item_id()), self.range)
                    {
                        return waveform(ui, bounds, self.player, &wave.peaks, range);
                    }
                }
            }
            match self.model {
                Some(Preview::Text(text) | Preview::Failed(text)) => {
                    return ui.label(bounds, text, 13.);
                }
                Some(Preview::Waveform { bars, range, .. }) => {
                    return waveform(ui, bounds, self.player, bars, *range);
                }
                Some(Preview::Empty) | None => {
                    return ui.label(bounds, "No preview available", 13.);
                }
                Some(Preview::Loading) => {}
                // Video targets use the scoped compositor and never request CPU thumbnails.
                Some(Preview::Image(_)) => unreachable!("unexpected non-video preview"),
            }
        }
        spinner::draw(
            ui.painter.canvas(),
            Rect::from_center_size(bounds.center(), Vec2::splat(24.)),
            ui.theme.colors.window_fg,
            self.elapsed,
        );
        ui.controls.animating = true;
    }
}

fn waveform(
    ui: &mut Ui<'_>,
    bounds: Rect,
    player: player_state::Snapshot,
    bars: &[u8],
    range: [Time; 2],
) {
    use shrimply_preview_render_core::playback::visible_times;
    let (position, duration) = visible_times(player, Some(range));
    let head = bounds.width() * panko_core::time_ratio_f64(position, duration) as f32;
    let accent = ui.theme.colors.accent_bg;
    for (x, peak) in waveform_bars(bars, bounds.width().into()) {
        let color = if x as f32 <= head {
            accent
        } else {
            ui.theme.colors.view_fg.alpha_multiply(0.5)
        };
        let radius = ((bounds.height() / 2. - 3.) * peak as f32).max(1.);
        let center = vec2(bounds.left() + x as f32, bounds.center().y);
        ui.painter.rect_filled(
            Rect::from_center_size(center, vec2(2., radius * 2.)),
            1.,
            color,
        );
    }
    ui.painter.rect_filled(
        Rect::from_xywh(bounds.left() + head, bounds.top(), 1., bounds.height()),
        0.,
        accent,
    );
    ui.register_control(
        Action::Seek(Player::Waveform),
        "Waveform",
        bounds,
        Default::default(),
        nori_ui::Role::Slider,
    );
}
