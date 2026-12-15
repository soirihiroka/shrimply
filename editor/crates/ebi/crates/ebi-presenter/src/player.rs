use ebi_core::{Fraction, math};
use ebi_lang::{Engine, FileSources, PageStop, Preparation};
use ebi_render::{Options, Recording, Renderer, Scene, VideoMode};
use panko_core::{Time, nonnegative_frame_index};
use std::{collections::BTreeMap, path::Path, sync::Arc, time::Instant};

pub struct Player {
    renderer: Renderer,
    scene: Scene,
    options: Options,
    stops: Vec<PageStop>,
    reached: Option<usize>,
    playback: Option<(Instant, Fraction, usize)>,
    position: Fraction,
    displayed: Option<(Fraction, Arc<Recording>)>,
}

impl Player {
    pub async fn open(path: &Path) -> Result<(&str, Self), String> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("Ebi filename must be UTF-8")?;
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        let sources = FileSources::new(path.parent().ok_or("Ebi source directory is missing")?)?;
        let mut engine = Engine::default();
        engine.preparation = Preparation::Demand;
        let deck = sources
            .evaluate(|sources| engine.prepare(name, sources, &BTreeMap::new()))
            .await
            .and_then(|p| p.presentation())
            .map_err(|e| e.to_string())?;
        let mut renderer = Renderer::default();
        let scene = renderer.prepare(deck.animation)?;
        renderer.validate_geometry(&scene)?;
        let options = Options::for_animation(scene.animation());
        Ok((
            name,
            Self {
                renderer,
                scene,
                options,
                stops: deck.stops,
                reached: None,
                playback: None,
                position: 0.into(),
                displayed: None,
            },
        ))
    }

    pub fn next(&mut self, now: Instant) {
        let next_stop = self.reached.map_or(0, |i| i + 1);
        if self.playback.is_none() && next_stop < self.stops.len() {
            let from = self.reached.map_or(self.position, |i| self.stops[i].resume);
            self.playback = Some((now, from, next_stop));
        }
    }

    pub fn previous(&mut self) {
        if let Some(i) = self.reached {
            let prev = if self.playback.take().is_some() {
                i
            } else {
                i.saturating_sub(1)
            };
            self.reached = Some(prev);
            self.position = self.stops[prev].at;
        }
    }

    fn video_active(&self) -> bool {
        self.renderer.video_pending() || self.renderer.video_changed()
    }

    pub fn animating(&self) -> bool {
        self.playback.is_some() || self.video_active()
    }

    pub fn frame(&mut self, now: Instant) -> Result<Option<Arc<Recording>>, String> {
        if let Some((started, from, next_stop)) = self.playback {
            let elapsed = Time::from_duration(now.saturating_duration_since(started));
            let stop = self.stops[next_stop].at;
            if math::temporal::end(from, elapsed.seconds)? >= stop {
                (self.position, self.reached, self.playback) = (stop, Some(next_stop), None);
            } else {
                let animation = self.scene.animation();
                let frame = nonnegative_frame_index(elapsed, animation.rate)
                    .ok_or("Ebi playback frame is out of range")?;
                self.position = math::temporal::end(from, animation.frame_time(frame)?)?;
            }
        }
        if !self.video_active()
            && self
                .displayed
                .as_ref()
                .is_some_and(|(t, _)| *t == self.position)
        {
            return Ok(None);
        }
        let mode = if self.playback.is_some() {
            VideoMode::Playback
        } else {
            VideoMode::Scrub
        };
        let recording =
            self.renderer
                .record_gpu_video(&self.scene, self.position, &self.options, mode)?;
        let unchanged = self
            .displayed
            .as_ref()
            .is_some_and(|(_, p)| Arc::ptr_eq(p, &recording));
        self.displayed = Some((self.position, recording.clone()));
        Ok((!unchanged).then_some(recording))
    }
}
