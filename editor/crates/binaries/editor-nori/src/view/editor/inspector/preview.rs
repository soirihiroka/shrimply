use super::*;
use crate::editor::{Player, inspect::Inspection, layout::GAP};
use shrimply_cross_ui_core::editor::EditorSession;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_editor_state::preferences;
use shrimply_inspector_core::preview::{WaveformClip, media_kind};
use shrimply_project_document::project::ItemKind;
use shrimply_timeline_nori::{audio::waveform::Waveform, draw_state::WaveformState, scene::Scene};
use std::time::Duration;

pub(super) struct Clip<'a> {
    pub inspection: &'a mut Inspection,
    pub timeline: &'a mut Scene,
    pub mask: &'a mut WaveformLayer,
    pub session: &'a EditorSession,
    #[cfg(target_arch = "wasm32")]
    pub media: &'a mut crate::editor::browser::Media,
    #[cfg(not(target_arch = "wasm32"))]
    pub prefs: &'a preferences::PreferencesSnapshot,
    #[cfg(not(target_arch = "wasm32"))]
    pub main: Option<&'a crate::gpu::VideoFrame>,
    pub gpu: &'a mut Gpu,
    pub scale: f32,
    pub elapsed: Duration,
    pub player: player_state::Snapshot,
}

impl Clip<'_> {
    pub fn draw(mut self, ui: &mut Ui<'_>, bounds: Rect, playbar: &mut transport::Playbar) -> f32 {
        let kind = media_kind(&self.inspection.target);
        let transport = matches!(kind, Some(ItemKind::Audio | ItemKind::Video));
        let bar_height = if transport {
            crate::editor::layout::transport_bounds(bounds).height()
        } else {
            BUTTON
        };
        let width = bounds.width();
        let preferred = if kind == Some(ItemKind::Video) {
            let size = self.session.project.borrow().canvas_size;
            width * size.height.max(1) as f32 / size.width.max(1) as f32
        } else if kind == Some(ItemKind::Audio) {
            96.
        } else {
            BUTTON
        };
        let height = preferred.min((bounds.height() - bar_height - 2. * BUTTON).max(0.));
        if height > 0. && width > 0. {
            let w = if kind == Some(ItemKind::Video) {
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
            playbar.draw(
                ui,
                bar,
                self.player,
                transport::Mode::Inspect(self.inspection.range),
            );
        } else {
            playbar.info(
                ui,
                Rect::from_xywh(bar.right() - BUTTON - GAP, bar.top(), BUTTON, BUTTON),
            );
        }
        bar.bottom().min(bounds.bottom())
    }

    fn body(&mut self, ui: &mut Ui<'_>, bounds: Rect) {
        if self.inspection.is_video() {
            #[cfg(target_arch = "wasm32")]
            {
                let video = self.inspection.video.as_mut().expect("video target");
                let mut state = self.player;
                if let Some([start, end]) = self.inspection.range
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
                        &mut self.media.sources.borrow_mut(),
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
                match self.inspection.video_view(
                    self.main,
                    self.gpu,
                    bounds.size(),
                    self.scale,
                    self.prefs,
                ) {
                    Ok(Some((view, sampling))) => ui.painter.canvas().image_view_premultiplied(
                        ika_rect(bounds),
                        &view,
                        1.,
                        sampling,
                    ),
                    Ok(None) => {}
                    Err(error) => return ui.label(bounds, &error, 13.),
                }
                let Some(video) = self
                    .inspection
                    .video
                    .as_ref()
                    .filter(|_| !self.inspection.shared)
                else {
                    return;
                };
                if let Some(error) = &video.error {
                    return ui.label(bounds, error, 13.);
                }
                if !video.pending {
                    return;
                }
            }
        } else if let Some(text) = &self.inspection.text {
            return ui.label(bounds, text, 13.);
        } else {
            let clip = self.inspection.audio;
            match (
                clip,
                self.timeline.inspect_waveform(clip.map(|clip| clip.id)),
            ) {
                (Some(clip), WaveformState::Loaded(Some(wave))) => {
                    return waveform(ui, bounds, self.player, wave, clip, self.mask);
                }
                (_, WaveformState::Loading) => {}
                _ => return ui.label(bounds, &shrimply_i18n::text("No preview available"), 13.),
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
    wave: &Waveform,
    clip: WaveformClip,
    mask: &mut WaveformLayer,
) {
    use shrimply_preview_render_core::playback::visible_times;
    static LABEL: std::sync::LazyLock<String> =
        std::sync::LazyLock::new(|| shrimply_i18n::text("Waveform").into_owned());
    let (position, duration) = visible_times(player, Some(clip.range));
    let fraction = panko_core::time_ratio_f64(position, duration) as f32;
    nori_ui::scale::Scale::new(&LABEL, Action::Seek(Player::Waveform), fraction).draw_with(
        ui,
        bounds,
        |ui, bounds, fraction| {
            let head = bounds.left() + bounds.width() * fraction;
            let accent = ui.theme.colors.accent_bg;
            let stops = [accent, ui.theme.colors.view_fg.alpha_multiply(0.5)].map(|color| {
                let [r, g, b, a] = color.to_array();
                [r, g, b, a, 0.]
            });
            let brush =
                ika::gpu::scene::Brush::linear(stops.into(), [1., 0., -head], Default::default());
            mask.draw_with(
                ui,
                bounds,
                &(PtrArc(wave.peaks.clone()), clip),
                Some(brush),
                |ui, bounds| {
                    for (x, span) in clip.columns(wave.peaks.len(), bounds.width().into()) {
                        let peak = wave.range(span.start as f64, (span.end - 1) as f64) as f32
                            / f32::from(u8::MAX);
                        let radius = ((bounds.height() / 2. - 3.) * peak).max(1.);
                        let center = vec2(bounds.left() + x as f32, bounds.center().y);
                        ui.painter.rect_filled(
                            Rect::from_center_size(center, vec2(2., radius * 2.)),
                            1.,
                            Color::WHITE,
                        );
                    }
                },
            );
            ui.painter.rect_filled(
                Rect::from_xywh(
                    (head - 0.5).clamp(bounds.left(), (bounds.right() - 1.).max(bounds.left())),
                    bounds.top(),
                    1.,
                    bounds.height(),
                ),
                0.,
                accent,
            );
        },
    );
}
