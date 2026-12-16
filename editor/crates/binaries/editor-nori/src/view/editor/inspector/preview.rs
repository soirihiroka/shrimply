use super::*;
use crate::editor::{Player, inspect::Inspection, layout::GAP};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_editor_state::preferences;
use shrimply_inspector_core::{
    InspectorTarget,
    preview::{self, WaveformClip, media_kind},
};
use shrimply_project_document::project::ItemKind;
use shrimply_timeline_nori::{audio::waveform::Waveform, draw_state::WaveformState, scene::Scene};

pub(super) struct Clip<'a> {
    pub inspection: &'a mut Inspection,
    pub timeline: &'a mut Scene,
    #[cfg(target_arch = "wasm32")]
    pub media: &'a mut crate::editor::browser::Media,
    #[cfg(not(target_arch = "wasm32"))]
    pub prefs: &'a nori_signals::ReadSignal<preferences::PreferencesSnapshot>,
    #[cfg(not(target_arch = "wasm32"))]
    pub main: Option<&'a crate::gpu::VideoFrame>,
    pub gpu: &'a mut Gpu,
    #[cfg(not(target_arch = "wasm32"))]
    pub scale: f32,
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
            let size = self.inspection.project.borrow().canvas_size;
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
                    && !matches!(self.inspection.target, InspectorTarget::Transition { .. })
                    && !(start..end).contains(&state.position)
                {
                    state.position = if state.position >= end
                        && matches!(self.inspection.target, InspectorTarget::Item(_))
                    {
                        panko_core::time_from_frame(
                            end.as_frame_ceil(state.frame_rate).saturating_sub(1),
                            state.frame_rate,
                        )
                        .unwrap_or(start)
                    } else {
                        start
                    };
                }
                let project = self.inspection.project.borrow();
                let parent = matches!(self.inspection.target, InspectorTarget::Track(_))
                    .then_some(&self.media.video);
                let shared = parent.and_then(|video| {
                    video.inspection_view(&self.inspection.target, &project, state)
                });
                let view = if let Some(view) = shared {
                    video.release_decoder();
                    Ok(view)
                } else {
                    video.preview(
                        &mut self.media.sources.borrow_mut(),
                        &project,
                        state,
                        &mut self.gpu.renderer,
                        parent,
                    )
                };
                match view {
                    Ok(view) => ui.painter.canvas().image_view_premultiplied(
                        ika_rect(bounds),
                        view,
                        1.,
                        ika::gpu::scene::ImageSampling::Linear,
                    ),
                    Err(error) => ui.label(bounds, &error, 13.),
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let view = self.prefs.with(|prefs| {
                    self.inspection.video_view(
                        self.main,
                        self.gpu,
                        bounds.size(),
                        self.scale,
                        prefs,
                    )
                });
                if !self.inspection.shared
                    && let Some(error) = self
                        .inspection
                        .video
                        .as_ref()
                        .and_then(|video| video.error.as_ref())
                {
                    return ui.label(bounds, error, 13.);
                }
                match view {
                    Ok(Some((view, sampling))) => ui.painter.canvas().image_view_premultiplied(
                        ika_rect(bounds),
                        &view,
                        1.,
                        sampling,
                    ),
                    Ok(None) => {}
                    Err(error) => return ui.label(bounds, &error, 13.),
                }
            }
            return;
        } else if let Some(levels) = preview::audio_levels(
            &self.inspection.project.borrow(),
            &self.inspection.target,
            self.player.position,
        ) {
            for (i, ((letter, color), level)) in preview::CARDS.into_iter().zip(levels).enumerate()
            {
                let width = bounds.width() * 0.5;
                let card = Rect::from_xywh(
                    bounds.left() + i as f32 * width,
                    bounds.top(),
                    width,
                    bounds.height(),
                );
                let color: panko::Color = color.into();
                ui.painter.rect_filled(card, 0., color.alpha_multiply(0.25));
                let h = card.height() * level;
                ui.painter.rect_filled(
                    Rect::from_xywh(card.left(), card.bottom() - h, width, h),
                    0.,
                    color,
                );
                ui.painter.text(
                    card.center(),
                    nori_ui::canvas::TextAnchor::Center,
                    letter,
                    nori_ui::canvas::FontId::proportional(30.),
                    panko::Color::WHITE,
                );
            }
            return;
        } else if let Some(text) = &self.inspection.text {
            return ui.label(bounds, text, 13.);
        } else {
            let clip = self.inspection.audio;
            let wave =
                if clip.is_some() && matches!(self.inspection.target, InspectorTarget::Item(_)) {
                    match &self.inspection.waveform {
                        Some(Ok(wave)) => WaveformState::Loaded(Some(wave)),
                        Some(Err(error)) => return ui.label(bounds, error, 13.),
                        None => WaveformState::Loading,
                    }
                } else {
                    self.timeline.inspect_waveform(clip.map(|clip| clip.id))
                };
            match (clip, wave) {
                (Some(clip), WaveformState::Loaded(Some(wave))) => {
                    return waveform(ui, bounds, self.player, wave, clip);
                }
                (_, WaveformState::Loading) => {}
                _ => return ui.label(bounds, &shrimply_i18n::text("No preview available"), 13.),
            }
        }
        ui.draw(
            nori_ui::Spinner::default(),
            Rect::from_center_size(bounds.center(), Vec2::splat(24.)),
        );
    }
}

fn waveform(
    ui: &mut Ui<'_>,
    bounds: Rect,
    player: player_state::Snapshot,
    wave: &Waveform,
    clip: WaveformClip,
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
            let (key, samples) = wave.gpu_pyramid();
            ui.painter.canvas().audio_waveform(
                ika::draw::rect([bounds.left(), bounds.top(), bounds.right(), bounds.bottom()]),
                ika::gpu::canvas::AudioWaveform {
                    values: ika::gpu::scene::LayerValues::with_key(
                        Arc::clone(key),
                        Arc::clone(samples),
                    ),
                    bin_count: wave.peaks.len() as u32,
                    bin_range: clip.bin_span(wave.peaks.len()),
                    color: accent,
                    style: ika::gpu::canvas::AudioWaveformStyle::Centered {
                        secondary: ui.theme.colors.view_fg.alpha_multiply(0.5),
                        split: fraction,
                    },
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
