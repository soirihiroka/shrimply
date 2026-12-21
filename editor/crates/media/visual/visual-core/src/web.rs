use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use ika::image::Raster;
use shrimply_browser_core::{self as browser, Frames, Metadata, Session};
use shrimply_project_document::{
    BrowserUrl, CanvasSize, Time, VideoItem, VideoItemContent, video_source_time_with_duration,
};

use crate::{
    blender::{SessionHandle, Status},
    generated::SourceWake,
};

#[derive(Default)]
struct Latest {
    frame: Option<Result<Raster, String>>,
    changed: bool,
}

enum Capture {
    Live {
        _session: Session,
        latest: Arc<Mutex<Latest>>,
    },
    Animation {
        _session: Session,
        frames: Frames,
        metadata: Arc<Metadata>,
        rendered: Option<((usize, u64, u32), Raster)>,
    },
}

#[derive(Clone, PartialEq)]
struct Settings {
    url: BrowserUrl,
    binary: PathBuf,
    size: [u32; 2],
    animation: bool,
    revision: u64,
}

impl Settings {
    fn open(self, wake: Option<SourceWake>) -> Result<Capture, String> {
        let url = self.url.as_str();
        if self.animation {
            let (session, frames, metadata) = Session::animation(&self.binary, url, self.size)?;
            return Ok(Capture::Animation {
                _session: session,
                frames,
                metadata,
                rendered: None,
            });
        }
        let (session, mut frames) = Session::live(&self.binary, url, self.size)?;
        let latest = Arc::new(Mutex::new(Latest::default()));
        let output = Arc::downgrade(&latest);
        std::thread::Builder::new()
            .name("browser-frames".into())
            .spawn(move || {
                loop {
                    let frame = read_frame(frames.live_png(), self.size);
                    let failed = frame.is_err();
                    let Some(output) = output.upgrade() else {
                        break;
                    };
                    let notify = {
                        let mut state = output.lock().expect("browser frame");
                        state.frame = Some(frame);
                        !std::mem::replace(&mut state.changed, true)
                    };
                    if notify && let Some(wake) = &wake {
                        wake();
                    }
                    if failed {
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Capture::Live {
            _session: session,
            latest,
        })
    }
}

fn read_frame(png: Result<Vec<u8>, String>, [width, height]: [u32; 2]) -> Result<Raster, String> {
    ika::image::decode_png(&png?, (width as usize).saturating_mul(height as usize))
}

#[derive(Default)]
pub struct Source {
    settings: Option<Settings>,
    capture: SessionHandle<Capture>,
}

impl Source {
    pub fn needs_update(&self) -> bool {
        matches!(self.capture.ready(), Some(Capture::Live { latest, .. }) if latest.lock().expect("browser frame").changed)
    }

    pub fn poll(
        &mut self,
        item: &VideoItem,
        canvas: CanvasSize,
        position: Time,
        accurate: bool,
        wake: Option<&SourceWake>,
    ) -> Result<Status, String> {
        let (url, animation) = match &item.content {
            VideoItemContent::Browser { url } => (url, None),
            VideoItemContent::WebAnimation(web) => (
                web.url
                    .as_ref()
                    .ok_or("Set the Web Animation plugin URL in the Inspector")?,
                Some(web),
            ),
            _ => unreachable!("web clip"),
        };
        let binary = browser::binary().ok_or("Choose a browser in Preferences → Integrations")?;
        let size = [canvas.width, canvas.height];
        let settings = Settings {
            url: url.clone(),
            binary,
            size,
            animation: animation.is_some(),
            revision: browser::revision(url.as_str()),
        };
        if self.settings.as_ref() != Some(&settings) {
            self.capture.close();
            self.settings = Some(settings);
        }
        let Some(capture) = self.capture.poll_ready("Open web page", wake, || {
            let settings = self.settings.as_ref().expect("web settings").clone();
            let wake = wake.cloned();
            Ok(Box::new(move || settings.open(wake)))
        })?
        else {
            return Ok(Status::Loading);
        };
        match capture {
            Capture::Live { latest, .. } => {
                let mut state = latest.lock().expect("browser frame");
                state.changed = false;
                Ok(state
                    .frame
                    .clone()
                    .transpose()?
                    .map_or(Status::Loading, Status::Ready))
            }
            Capture::Animation {
                frames,
                metadata,
                rendered,
                ..
            } => {
                let web = animation.expect("animation settings");
                let scene = &web.scene;
                let downsample = if accurate {
                    1
                } else {
                    web.preview_downsample.factor()
                };
                let (index, scene) = metadata
                    .scene(scene)
                    .ok_or_else(|| format!("Web animation scene {scene:?} was not found"))?;
                let Some(time) = video_source_time_with_duration(
                    item,
                    position,
                    Time {
                        seconds: scene.duration(),
                    },
                ) else {
                    return Ok(Status::Empty);
                };
                let frame = scene.frame_at(time)?;
                let key = (index, frame, downsample);
                if let Some((previous, raster)) = rendered
                    && *previous == key
                {
                    return Ok(Status::Ready(raster.clone()));
                }
                let raster =
                    read_frame(frames.seek_png(&scene.name, frame, size, downsample), size)?;
                *rendered = Some((key, raster.clone()));
                Ok(Status::Ready(raster))
            }
        }
    }
}
