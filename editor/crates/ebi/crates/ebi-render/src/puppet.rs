//! Seekable Ebi control tracks. Only simulation checkpoints depend on history.
use ebi_core::{Fraction, cache::SharedCache, media::Inochi2D};
use inochi2d::{PHYSICS_HZ as HZ, Pose, Puppet, Simulation};
use panko::Vec2;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

struct Timeline {
    model: Arc<Puppet>,
    tracks: BTreeMap<usize, Vec<(Fraction, Vec2)>>,
    checkpoints: Mutex<BTreeMap<u64, Simulation>>,
}

impl Timeline {
    fn load(source: &Inochi2D) -> Result<(Arc<Self>, usize), String> {
        let model = Arc::new(Puppet::load(&source.bytes)?);
        let mut tracks = BTreeMap::<_, Vec<_>>::new();
        for key in &source.keys {
            let param = model
                .parameters
                .iter()
                .position(|p| p.name == key.name)
                .ok_or_else(|| format!("Unknown Inochi2D parameter '{}'", key.name))?;
            tracks.entry(param).or_default().push((key.at, key.value));
        }
        for switch in &source.switches {
            if switch.node.as_ref() != "*"
                && !model.drivers().any(|name| name == switch.node.as_ref())
            {
                return Err(format!("Unknown Inochi2D physics node '{}'", switch.node));
            }
        }
        let bytes = model.bytes + source.keys.len() * size_of::<(Fraction, Vec2)>();
        Ok((
            Arc::new(Self {
                model,
                tracks,
                checkpoints: Mutex::default(),
            }),
            bytes,
        ))
    }
    fn pose(&self, at: Fraction) -> Result<Pose, String> {
        let mut pose = self.model.defaults();
        for (&i, track) in &self.tracks {
            let end = track.partition_point(|k| k.0 <= at);
            let (start, value) = if end == 0 {
                (Fraction::from(0), pose[i])
            } else {
                track[end - 1]
            };
            pose[i] = if let Some(&(next, target)) = track.get(end) {
                value.lerp(
                    target,
                    ebi_core::math::to_f64((at - start) / (next - start))? as f32,
                )
            } else {
                value
            };
        }
        Ok(pose)
    }
}

pub(super) fn sample(
    key: &str,
    source: &Inochi2D,
    elapsed: Fraction,
) -> Result<(Arc<Puppet>, Pose), String> {
    static CACHE: SharedCache<String, Timeline> = SharedCache::new(512 << 20, 16);
    let timeline = CACHE.get_or_try_insert_with(key.to_owned(), || Timeline::load(source))?;
    let model = timeline.model.clone();
    let mut pose = timeline.pose(elapsed)?;
    if model.drivers().next().is_none() || (!source.physics && source.switches.is_empty()) {
        return Ok((model, pose));
    }
    let tick = panko_core::Time { seconds: elapsed }.as_sample_frame(HZ as u32);
    let mut checkpoints = timeline.checkpoints.lock().expect("puppet timeline");
    let (start, mut simulation) = checkpoints
        .range(..=tick)
        .next_back()
        .map(|(&k, s)| (k, s.clone()))
        .unwrap_or_default();
    let enabled = |at: Fraction, node: &str| {
        source
            .switches
            .iter()
            .rev()
            .find(|s| s.at <= at && (s.node.as_ref() == "*" || s.node.as_ref() == node))
            .map_or(source.physics, |s| s.enabled)
    };
    // Store the last integral tick as well as one checkpoint per second for seeks.
    if tick - start > HZ * 3600 {
        return Err("Inochi2D seek exceeds one hour of uncached simulation".into());
    }
    checkpoints.retain(|t, _| t.is_multiple_of(HZ));
    for t in start..tick {
        let at = Fraction::new(t, HZ);
        let mut input = timeline.pose(at)?;
        simulation.step(&model, &mut input, 1. / HZ as f32, |node| enabled(at, node));
        if (t + 1).is_multiple_of(HZ) {
            checkpoints.insert(t + 1, simulation.clone());
            if checkpoints.len() > 128 {
                checkpoints.pop_first();
            }
        }
    }
    checkpoints.insert(tick, simulation.clone());
    let dt = ebi_core::math::to_f64(elapsed - Fraction::new(tick, HZ))? as f32;
    simulation.step(&model, &mut pose, dt, |node| enabled(elapsed, node));
    Ok((model, pose))
}
