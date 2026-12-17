use std::sync::Arc;

use shrimply_project_document::project::{AudioItem, Project, Time};

pub const SAMPLE_RATE: u32 = 48_000;
pub const LOADING_ERROR: &str = "Audio source is loading";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub start: Time,
    pub end: Time,
}

impl Window {
    /// Convert the projected frame interval to the clip's local audio time.
    pub fn in_clip(item: &AudioItem, [start, end]: [Time; 2]) -> Self {
        let duration = item.end.saturating_sub(item.start);
        Self {
            start: start.min(end).saturating_sub(item.start).min(duration),
            end: start.max(end).saturating_sub(item.start).min(duration),
        }
    }

    /// Clamp a timeline frame interval to the project's playable range.
    pub fn in_project(project: &Project, [start, end]: [Time; 2]) -> Self {
        let duration = project.duration();
        Self {
            start: start.min(end).min(duration),
            end: start.max(end).min(duration),
        }
    }
}

pub type Samples = Result<Option<Arc<[[f32; 2]]>>, String>;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::sync::{Arc, mpsc};

    use shrimply_asset::AssetSnapshot;
    use shrimply_project_document::project::{AudioItem, Project};

    use super::{SAMPLE_RATE, Samples, Window};
    use crate::{
        CHANNELS,
        mixer::mix_tracks_into,
        streaming::{InterruptibleSessions, MixScratch, OfflineAudioRenderer},
    };

    pub enum Source {
        Clip(Box<AudioItem>),
        Master(Box<Project>),
    }

    enum Sampler<F> {
        Clip {
            item: Box<AudioItem>,
            renderer: Box<OfflineAudioRenderer>,
            source: Option<AssetSnapshot>,
        },
        Master {
            project: Box<Project>,
            sessions: InterruptibleSessions<F>,
            scratch: MixScratch,
        },
    }

    fn render_cached(
        start: u64,
        end: u64,
        previous: &mut Option<(u64, Arc<[[f32; 2]]>)>,
        fill_tail: impl FnOnce(u64, usize, &mut Vec<[f32; 2]>) -> Result<(), String>,
        verify: impl FnOnce() -> Result<(), String>,
    ) -> Samples {
        let count = usize::try_from(end.saturating_sub(start)).map_err(|e| e.to_string())?;
        let mut samples = Vec::with_capacity(count);
        if let Some((old_start, old_samples)) = previous.as_ref()
            && let Some(offset) = start
                .checked_sub(*old_start)
                .and_then(|o| usize::try_from(o).ok())
            && let Some(overlap) = old_samples.get(offset..)
        {
            samples.extend_from_slice(&overlap[..overlap.len().min(count)]);
        }
        let next = start + samples.len() as u64;
        if next < end {
            fill_tail(next, count - samples.len(), &mut samples)?;
        }
        verify()?;
        let samples: Arc<[[f32; 2]]> = samples.into();
        *previous = Some((start, samples.clone()));
        Ok((!samples.is_empty()).then_some(samples))
    }

    impl<F: Fn() -> bool + Clone + Send + 'static> Sampler<F> {
        fn render(
            &mut self,
            window: Window,
            previous: &mut Option<(u64, Arc<[[f32; 2]]>)>,
        ) -> Samples {
            match self {
                Self::Clip {
                    item,
                    renderer,
                    source,
                } => {
                    let item = item.as_ref();
                    let [start, end] = [window.start, window.end]
                        .map(|t| item.start.saturating_add(t).as_sample_frame(SAMPLE_RATE));
                    render_cached(
                        start,
                        end,
                        previous,
                        |next, needed, out| {
                            let tail = renderer.render_frames(item, next, needed)?;
                            out.extend_from_slice(tail.as_chunks().0);
                            Ok(())
                        },
                        || {
                            source
                                .as_ref()
                                .map_or(Ok(()), AssetSnapshot::ensure_current)
                        },
                    )
                }
                Self::Master {
                    project,
                    sessions,
                    scratch,
                } => {
                    let project = project.as_ref();
                    let [start, end] =
                        [window.start, window.end].map(|t| t.as_sample_frame(SAMPLE_RATE));
                    render_cached(
                        start,
                        end,
                        previous,
                        |next, needed, out| {
                            let mut mixed = vec![0.0; needed * CHANNELS];
                            if needed > 0 && !project.audio_tracks.is_empty() {
                                mix_tracks_into(
                                    project,
                                    project.audio_tracks.iter(),
                                    sessions,
                                    &mut mixed,
                                    next,
                                    SAMPLE_RATE,
                                    scratch,
                                )?;
                            }
                            out.extend_from_slice(mixed.as_chunks().0);
                            Ok(())
                        },
                        || Ok(()),
                    )
                }
            }
        }
    }

    /// Serve the moving window from one decoder/mixer session per selected clip or master mix.
    pub fn render_windows(
        source: Source,
        windows: mpsc::Receiver<Window>,
        output: mpsc::Sender<(Window, Samples)>,
        cancelled: impl Fn() -> bool + Clone + Send + 'static,
    ) {
        let mut sampler = (|| -> Result<Option<Sampler<_>>, String> {
            match source {
                Source::Clip(item) => {
                    if !crate::waveform::supports_source(&item) {
                        return Ok(None);
                    }
                    let source = item
                        .uses_file_asset()
                        .then(|| item.file.snapshot())
                        .transpose()?;
                    let renderer = Box::new(OfflineAudioRenderer::new_with_interrupt(
                        &item,
                        SAMPLE_RATE,
                        cancelled.clone(),
                    )?);
                    Ok(Some(Sampler::Clip {
                        item,
                        renderer,
                        source,
                    }))
                }
                Source::Master(project) => {
                    let has_audio = project
                        .audio_tracks
                        .iter()
                        .any(|track| track.enabled && track.items.iter().any(|item| item.enabled));
                    if !has_audio {
                        return Ok(None);
                    }
                    Ok(Some(Sampler::Master {
                        project,
                        sessions: InterruptibleSessions::new(cancelled.clone()),
                        scratch: MixScratch::default(),
                    }))
                }
            }
        })();
        let mut previous: Option<(u64, Arc<[[f32; 2]]>)> = None;
        while let Ok(first) = windows.recv() {
            let window = windows.try_iter().last().unwrap_or(first);
            if cancelled() {
                break;
            }
            let result = match &mut sampler {
                Ok(Some(sampler)) if window.start < window.end => {
                    sampler.render(window, &mut previous)
                }
                Ok(_) => Ok(None),
                Err(error) => Err(error.clone()),
            };
            if output.send((window, result)).is_err() {
                break;
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::{Source, render_windows};
