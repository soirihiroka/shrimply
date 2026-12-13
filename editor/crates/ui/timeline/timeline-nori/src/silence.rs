use panko_core::{fraction_ceil_i64, fraction_floor_i64, fraction_from_integer};
use shrimply_components_core::presentation::NumberField;
use shrimply_player_core::{self as player_state, ProjectChange};

use crate::{
    TrackKey,
    audio::waveform::{self, Waveform, WaveformMap},
    compute_job::{parse_duration_field, validate_duration_range},
    items::{ItemKey, TrackKind, ripple_remove_time_ranges},
    project::{AudioItem, Project, Time},
    scene::Scene,
    selection_state,
};

const MIN_DB: f64 = -100.0;

pub const FIELDS: [NumberField; 5] = [
    NumberField {
        key: "threshold_db",
        label: "Silence threshold",
        minimum: "-90",
        maximum: "0",
        step: "1",
        digits: 1,
    },
    NumberField {
        key: "min_silence",
        label: "Minimum silence",
        minimum: "0",
        maximum: "10",
        step: "0.05",
        digits: 2,
    },
    NumberField {
        key: "gap_tolerance",
        label: "Gap tolerance",
        minimum: "0",
        maximum: "5",
        step: "0.01",
        digits: 2,
    },
    NumberField {
        key: "padding",
        label: "Padding",
        minimum: "0",
        maximum: "2",
        step: "0.01",
        digits: 2,
    },
    NumberField {
        key: "delete_chunks",
        label: "Min chunk",
        minimum: "0",
        maximum: "10",
        step: "0.05",
        digits: 2,
    },
];

#[derive(Clone, Copy)]
pub struct Config {
    pub threshold_db: f64,
    pub min_silence: Time,
    pub gap_tolerance: Time,
    pub padding: Time,
    pub delete_chunks: Time,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            threshold_db: -30.0,
            min_silence: Time::from_fraction(1, 5),
            gap_tolerance: Time::from_fraction(2, 25),
            padding: Time::from_fraction(1, 5),
            delete_chunks: Time::ZERO,
        }
    }
}

impl Config {
    pub fn set_field(&mut self, key: &str, value: &str) -> Result<(), String> {
        let mut next = *self;
        if key == "threshold_db" {
            next.threshold_db = value.parse().map_err(|_| "Invalid silence threshold")?;
        } else {
            let duration = parse_duration_field(value, "silence")?;
            match key {
                "min_silence" => next.min_silence = duration,
                "gap_tolerance" => next.gap_tolerance = duration,
                "padding" => next.padding = duration,
                "delete_chunks" => next.delete_chunks = duration,
                _ => return Err("Unknown silence field".into()),
            }
        }
        *self = next.validate()?;
        Ok(())
    }

    pub fn field_value(self, key: &str) -> String {
        match key {
            "threshold_db" => self.threshold_db.to_string(),
            "min_silence" => self.min_silence.seconds.to_string(),
            "gap_tolerance" => self.gap_tolerance.seconds.to_string(),
            "padding" => self.padding.seconds.to_string(),
            "delete_chunks" => self.delete_chunks.seconds.to_string(),
            _ => unreachable!("silence configuration field"),
        }
    }

    fn validate(self) -> Result<Self, String> {
        if !self.threshold_db.is_finite() || !(-90.0..=0.0).contains(&self.threshold_db) {
            return Err("Silence threshold must be between -90 and 0 dB".into());
        }
        validate_duration_range(self.min_silence, 10, "Minimum silence")?;
        validate_duration_range(self.gap_tolerance, 5, "Gap tolerance")?;
        validate_duration_range(self.padding, 2, "Padding")?;
        validate_duration_range(self.delete_chunks, 10, "Minimum chunk")?;
        Ok(self)
    }
}

struct SelectedAudio<'a> {
    item: &'a AudioItem,
    waveform: &'a Waveform,
}

fn is_nonempty_audio_track(project: &Project, key: TrackKey) -> bool {
    key.kind == TrackKind::Audio
        && project
            .audio_tracks
            .get(key.track_index)
            .is_some_and(|track| !track.items.is_empty())
}

pub fn can_remove(project: &Project, selected_tracks: &[TrackKey], hit: ItemKey) -> bool {
    if hit.kind != TrackKind::Audio {
        return false;
    }
    let hit_track = TrackKey {
        kind: TrackKind::Audio,
        track_index: hit.track_index,
    };
    let mut tracks = selected_tracks
        .iter()
        .copied()
        .filter(|&track| is_nonempty_audio_track(project, track))
        .peekable();
    tracks.peek().is_none() || tracks.any(|track| track == hit_track)
}

pub fn can_remove_track(project: &Project, selected_tracks: &[TrackKey], key: TrackKey) -> bool {
    if key.kind != TrackKind::Audio {
        return false;
    }
    if selected_tracks.contains(&key) {
        selected_tracks
            .iter()
            .any(|&track| is_nonempty_audio_track(project, track))
    } else {
        is_nonempty_audio_track(project, key)
    }
}

impl Scene {
    pub fn remove_silences(&mut self, config: Config) -> Result<usize, String> {
        let config = config.validate()?;
        let ranges = {
            let project = self.project.clone();
            let project = project.borrow();
            let selected_items = selection_state::selected_items(&self.selection);
            let selected_tracks = selection_state::selected_tracks(&self.selection);
            let keys = analysis_audio_items(&project, &selected_items, &selected_tracks);
            let waveforms = self.demand_waveforms(
                keys.iter()
                    .map(|key| &project.audio_tracks[key.track_index].items[key.item_index])
                    .filter(|item| waveform::supports(item))
                    .map(|item| item.id),
            );
            detect_ranges(
                &project,
                waveforms,
                &keys,
                waveform::chunks_per_second(project.fps),
                config,
            )?
        };
        if ranges.is_empty() {
            return Ok(0);
        }

        let position = player_state::snapshot(&self.player).position;
        let mut candidate = self.project.borrow().clone();
        let Some((captions, video, audio)) = ripple_remove_time_ranges(&mut candidate, &ranges)
        else {
            return Ok(0);
        };
        candidate.normalize_clip_transitions();
        self.commit_project_edit(
            candidate,
            "remove-silences",
            ProjectChange {
                audio,
                audio_waveforms: audio,
                video,
                captions,
                ..Default::default()
            },
        )?;
        selection_state::set_selected_items(&self.selection, Vec::new(), None);
        player_state::seek_time(&self.player, shifted_position(position, &ranges));
        Ok(ranges.len())
    }
}

fn detect_ranges(
    project: &Project,
    waveforms: &WaveformMap,
    keys: &[ItemKey],
    chunks_per_second: u32,
    config: Config,
) -> Result<Vec<(Time, Time)>, String> {
    if chunks_per_second == 0 {
        return Err("Audio waveform resolution is not available yet".into());
    }
    let selected = collect_selected_audio(project, waveforms, keys)?;
    let range_start = selected
        .iter()
        .map(|audio| audio.item.start)
        .min()
        .ok_or("Select at least one audio item first")?;
    let range_end = selected
        .iter()
        .map(|audio| audio.item.end)
        .max()
        .ok_or("Select at least one audio item first")?;
    if range_end <= range_start {
        return Ok(Vec::new());
    }

    let chunks = fraction_from_integer(i64::from(chunks_per_second));
    let to_bin = |value| {
        value
            .and_then(|bin: i64| usize::try_from(bin.max(0)).ok())
            .ok_or_else(|| "silence-analysis range is too large".to_owned())
    };
    let first_bin = to_bin(fraction_floor_i64(range_start.seconds * chunks))?;
    let last_bin = to_bin(fraction_ceil_i64(range_end.seconds * chunks))?.max(first_bin);
    let threshold = if config.threshold_db <= MIN_DB {
        0.0
    } else {
        10.0_f64.powf(config.threshold_db / 20.0)
    };
    let mut audible = Vec::new();
    let mut audible_start = None;
    for bin in first_bin..last_bin {
        let center = Time::from_fraction(
            i64::try_from(bin)
                .ok()
                .and_then(|b| b.checked_mul(2))
                .and_then(|b| b.checked_add(1))
                .ok_or("silence-analysis range is too large")?,
            i64::from(chunks_per_second) * 2,
        );
        let is_audible = mixed_peak_at(&selected, center, chunks_per_second) >= threshold;
        match (audible_start, is_audible) {
            (None, true) => audible_start = Some(bin_start(bin, chunks_per_second)?),
            (Some(start), false) => {
                audible.push((start, bin_start(bin, chunks_per_second)?));
                audible_start = None;
            }
            _ => {}
        }
    }
    if let Some(start) = audible_start {
        audible.push((start, range_end));
    }

    let mut audible = crate::math::merge_intervals(audible, config.gap_tolerance.max(Time::ZERO), true);
    let min_chunk = config.delete_chunks.max(Time::ZERO);
    audible.retain(|(start, end)| end.saturating_sub(*start) >= min_chunk);
    Ok(silence_gaps(
        range_start,
        range_end,
        &audible,
        config.min_silence.max(Time::ZERO),
        config.padding.max(Time::ZERO),
        project.frame_step(),
    ))
}

fn collect_selected_audio<'a>(
    project: &'a Project,
    waveforms: &'a WaveformMap,
    keys: &[ItemKey],
) -> Result<Vec<SelectedAudio<'a>>, String> {
    let mut selected = Vec::with_capacity(keys.len());
    for key in keys {
        let item = &project.audio_tracks[key.track_index].items[key.item_index];
        if !waveform::supports(item) {
            return Err(format!("Could not analyze {}", item.file.display()));
        }
        let Some(waveform) = waveforms.get(&item.id) else {
            return Err(format!(
                "Waveform is still loading for {}",
                item.file.display()
            ));
        };
        let Some(waveform) = waveform.as_ref() else {
            return Err(format!("Could not analyze {}", item.file.display()));
        };
        selected.push(SelectedAudio { item, waveform });
    }
    if selected.is_empty() {
        return Err("Select at least one audio item first".into());
    }
    Ok(selected)
}

fn analysis_audio_items(
    project: &Project,
    selected_items: &[ItemKey],
    selected_tracks: &[TrackKey],
) -> Vec<ItemKey> {
    if selected_tracks
        .iter()
        .any(|&track| is_nonempty_audio_track(project, track))
    {
        return selected_tracks
            .iter()
            .copied()
            .filter(|track| track.kind == TrackKind::Audio)
            .flat_map(|track| {
                project
                    .audio_tracks
                    .get(track.track_index)
                    .into_iter()
                    .flat_map(move |audio_track| {
                        (0..audio_track.items.len()).map(move |item_index| ItemKey {
                            kind: TrackKind::Audio,
                            track_index: track.track_index,
                            item_index,
                        })
                    })
            })
            .collect();
    }
    selected_items
        .iter()
        .copied()
        .filter(|key| {
            key.kind == TrackKind::Audio
                && project
                    .audio_tracks
                    .get(key.track_index)
                    .and_then(|track| track.items.get(key.item_index))
                    .is_some()
        })
        .collect()
}

fn mixed_peak_at(selected: &[SelectedAudio<'_>], time: Time, chunks_per_second: u32) -> f64 {
    let chunks = fraction_from_integer(i64::from(chunks_per_second));
    selected
        .iter()
        .filter_map(|audio| {
            if time < audio.item.start || time >= audio.item.end {
                return None;
            }
            let index = fraction_floor_i64(time.saturating_sub(audio.item.start).seconds * chunks)
                .and_then(|index| usize::try_from(index).ok())?;
            Some(f64::from(*audio.waveform.peaks.get(index)?) / f64::from(u8::MAX))
        })
        .sum()
}

fn silence_gaps(
    start: Time,
    end: Time,
    audible: &[(Time, Time)],
    min_silence: Time,
    padding: Time,
    frame_step: Time,
) -> Vec<(Time, Time)> {
    let mut ranges = Vec::new();
    let mut cursor = start;
    let mut push_gap = |gap_start: Time, gap_end: Time| {
        if gap_end.saturating_sub(gap_start) >= min_silence {
            let s = gap_start.snapped(frame_step);
            let e = gap_end.snapped(frame_step);
            if e > s {
                ranges.push((s, e));
            }
        }
    };
    for &(audible_start, audible_end) in audible {
        push_gap(cursor, audible_start.saturating_sub(padding).max(cursor));
        cursor = audible_end.saturating_add(padding).min(end).max(cursor);
    }
    push_gap(cursor, end);
    ranges
}

fn shifted_position(position: Time, ranges: &[(Time, Time)]) -> Time {
    let mut shift = Time::ZERO;
    for &(start, end) in ranges {
        if position <= start {
            break;
        }
        shift = shift.saturating_add(position.min(end).saturating_sub(start));
        if position < end {
            break;
        }
    }
    position.saturating_sub(shift)
}

fn bin_start(bin: usize, chunks_per_second: u32) -> Result<Time, String> {
    Ok(Time::from_fraction(
        i64::try_from(bin).map_err(|_| "silence-analysis range is too large")?,
        i64::from(chunks_per_second),
    ))
}
