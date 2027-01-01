use panko_core::{
    FRACTION_ZERO, Fraction, Time, format_smpte_timecode, fraction_as_f64, fraction_as_u32_ratio,
    fraction_ceil_i64, fraction_round_nonnegative_u64, frame_count, frame_index, smpte_timecode,
    time_from_signed_frame,
};
use shrimply_project_document::{
    AUDIO_TRACK_GAIN_MAX_DB, AUDIO_TRACK_GAIN_MIN_DB, AudioItem, CommentColor, Interpolation,
    LayerBlendMode, PlaybackSpeed, VisualClipTransitionKind, integrate_playback_speed,
    playback_speed_const, scaled_time_delta,
};
use shrimply_property_model::timeline_value::{
    TimelineBase, TimelineCurveKeyframe, TimelineValue, TimelineValueType,
};

pub(super) const EXPORT_EPS: f32 = 1e-3;
pub(super) const MAX_CROP_PERCENT: f32 = 99.9;

pub(super) enum AnimExport<T> {
    Static(T),
    Keyframes(Vec<(i64, T, Interpolation)>),
}

impl<T: Copy> AnimExport<T> {
    pub fn first(&self) -> T {
        match self {
            Self::Static(v) => *v,
            Self::Keyframes(kfs) => kfs[0].1,
        }
    }

    pub fn is_animated(&self) -> bool {
        matches!(self, Self::Keyframes(_))
    }

    pub fn extend_frames(&self, frames: &mut std::collections::BTreeSet<i64>) {
        match self {
            Self::Static(_) => {
                frames.insert(0);
            }
            Self::Keyframes(kfs) => {
                for &(f, _, _) in kfs {
                    frames.insert(f);
                }
            }
        }
    }

    pub fn sample(&self, frame: i64, lerp: impl Fn(T, T, f32) -> T) -> T {
        match self {
            Self::Static(v) => *v,
            Self::Keyframes(kfs) => {
                let next = kfs.partition_point(|&(f, _, _)| f <= frame);
                if next == 0 {
                    return kfs[0].1;
                }
                if next == kfs.len() || kfs[next - 1].0 == frame {
                    return kfs[next - 1].1;
                }
                let (f0, v0, interp) = kfs[next - 1];
                let (f1, v1, _) = kfs[next];
                let progress = (frame - f0) as f64 / (f1 - f0).max(1) as f64;
                lerp(v0, v1, interp.value(progress) as f32)
            }
        }
    }

    pub fn interp_at(&self, frame: i64) -> Option<Interpolation> {
        let Self::Keyframes(kfs) = self else {
            return None;
        };
        let idx = kfs.partition_point(|&(f, _, _)| f < frame);
        kfs.get(idx)
            .filter(|&&(f, _, _)| f == frame)
            .map(|&(_, _, i)| i)
    }
}

impl AnimExport<f32> {
    pub fn differs_from(&self, default: f32) -> bool {
        self.is_animated() || (self.first() - default).abs() > EXPORT_EPS
    }
}

pub(super) fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub(super) fn wrap_unit_angle(deg: f32) -> f32 {
    let wrapped = (deg + 180.0).rem_euclid(360.0) - 180.0;
    (wrapped / 360.0 + 0.5).clamp(0.0, 1.0)
}

pub(super) fn extract_anim<T, U: Copy>(
    tl: &TimelineValue<T>,
    fps: Fraction,
    map: impl Fn(T) -> U,
) -> AnimExport<U>
where
    T: TimelineValueType<Keyframe = TimelineCurveKeyframe<T>> + Copy,
{
    match &tl.base {
        TimelineBase::Const(v) => AnimExport::Static(map(*v)),
        TimelineBase::Keyframes(kfs) if kfs.len() <= 1 => {
            AnimExport::Static(map(tl.value_at(Time::ZERO)))
        }
        TimelineBase::Keyframes(kfs) => {
            let mut raw: Vec<(i64, U, Interpolation)> = kfs
                .iter()
                .rev()
                .map(|kf| {
                    (
                        frame_of(kf.time, fps).max(0),
                        map(kf.value),
                        kf.interpolation_to_next,
                    )
                })
                .collect();
            // When multiple keys snap to one frame, the last key wins.
            raw.sort_by_key(|(frame, _, _)| *frame);
            raw.dedup_by_key(|(frame, _, _)| *frame);
            if raw.len() == 1 {
                AnimExport::Static(raw[0].1)
            } else {
                AnimExport::Keyframes(raw)
            }
        }
    }
}

pub(super) fn audio_gain(
    item: &AudioItem,
    mut base_db: f32,
    fps: Fraction,
    animated: bool,
) -> AnimExport<f32> {
    let mut curves = Vec::new();
    for gain in item.gains() {
        if !animated {
            base_db += gain.decibels.value_at(Time::ZERO);
            continue;
        }
        match extract_anim(&gain.decibels, fps, |db| db) {
            AnimExport::Static(db) => base_db += db,
            curve => curves.push(curve),
        }
    }
    let level = |db: f32| (base_db + db).clamp(AUDIO_TRACK_GAIN_MIN_DB, AUDIO_TRACK_GAIN_MAX_DB);
    match curves.as_mut_slice() {
        [] => return AnimExport::Static(level(0.0)),
        [AnimExport::Keyframes(keys)] => {
            for (_, db, _) in keys.iter_mut() {
                *db = level(*db);
            }
            return AnimExport::Keyframes(std::mem::take(keys));
        }
        _ => {}
    }
    // Sum at the union of key times. Keep the first interpolation at shared keys.
    let mut frames = std::collections::BTreeMap::new();
    for curve in &curves {
        if let AnimExport::Keyframes(keys) = curve {
            for &(frame, _, interp) in keys {
                frames.entry(frame).or_insert(interp);
            }
        }
    }
    AnimExport::Keyframes(
        frames
            .into_iter()
            .map(|(frame, interp)| {
                let db = curves.iter().map(|c| c.sample(frame, lerp_f32)).sum();
                (frame, level(db), interp)
            })
            .collect(),
    )
}

pub(super) struct Cut {
    pub start: i64,
    pub end: i64,
    pub source_in: i64,
    pub source_out: i64,
    pub source_duration: i64,
}

fn snap_frame(time: Time, fps: Fraction) -> Result<i64, String> {
    let step = time_from_signed_frame(1, fps).ok_or("Invalid timeline frame rate.")?;
    frame_index(time.snapped(step), fps).ok_or_else(|| "Invalid timeline time.".into())
}

impl Cut {
    pub fn new(
        fps: Fraction,
        (start, end): (Time, Time),
        offset: Time,
        duration: Time,
        speed: &PlaybackSpeed,
    ) -> Result<Self, String> {
        let (start_f, end_f, offset_f) = (
            snap_frame(start, fps)?,
            snap_frame(end, fps)?,
            snap_frame(offset, fps)?,
        );
        if start_f < 0 || offset_f < 0 || end_f <= start_f {
            return Err(
                "Timeline export needs nonnegative trims and clips at least one frame long.".into(),
            );
        }
        let timeline_dur = end.saturating_sub(start);
        let const_speed = playback_speed_const(speed);
        let is_zero = const_speed == Some(FRACTION_ZERO);
        let is_reverse = const_speed.is_some_and(|s| s < FRACTION_ZERO);
        let consumed = match const_speed {
            Some(s) if s == FRACTION_ZERO => Time::ZERO,
            Some(s) => scaled_time_delta(timeline_dur, s.abs()),
            None => {
                let delta = integrate_playback_speed(speed, Time::ZERO, timeline_dur);
                Time {
                    seconds: delta.seconds.abs(),
                }
            }
        };
        let span_frames = snap_frame(consumed, fps)?.max(if is_zero { 0 } else { 1 });
        let src_dur_frames = snap_frame(duration, fps)?;

        if is_reverse {
            let source_out = offset_f;
            let source_in = offset_f.saturating_sub(span_frames).max(0);
            return Ok(Self {
                start: start_f,
                end: end_f,
                source_in,
                source_out,
                source_duration: src_dur_frames.max(source_out),
            });
        }

        let source_in = offset_f;
        let source_out = source_in
            .checked_add(span_frames)
            .ok_or("Source trim is too long.")?;
        if duration > Time::ZERO && frame_count(duration, fps).is_none_or(|n| n < source_out as u64)
        {
            let clamped = src_dur_frames.max(source_in);
            return Ok(Self {
                start: start_f,
                end: end_f,
                source_in,
                source_out: clamped,
                source_duration: clamped,
            });
        }
        Ok(Self {
            start: start_f,
            end: end_f,
            source_in,
            source_out,
            source_duration: src_dur_frames.max(source_out),
        })
    }

    pub fn generated(fps: Fraction, (start, end): (Time, Time)) -> Result<Self, String> {
        let (start_f, end_f) = (snap_frame(start, fps)?, snap_frame(end, fps)?);
        if start_f < 0 || end_f <= start_f {
            return Err("Clip must be at least one frame long.".into());
        }
        let len = end_f - start_f;
        Ok(Self {
            start: start_f,
            end: end_f,
            source_in: 0,
            source_out: len,
            source_duration: len,
        })
    }
}

pub(super) fn frame_of(time: Time, fps: Fraction) -> i64 {
    snap_frame(time, fps).unwrap_or(0)
}

pub(super) fn frame_rate_ratio(fps: Fraction) -> Result<(i128, i128), String> {
    panko_core::fraction_ratio_i128(fps)
        .filter(|&(num, den)| num > 0 && den > 0)
        .ok_or_else(|| "Invalid timeline frame rate.".into())
}

pub(super) fn fcpxml_seconds(frames: i64, fps_num: i128, fps_den: i128) -> Result<String, String> {
    if frames == 0 {
        return Ok("0s".into());
    }
    let numerator = i128::from(frames)
        .checked_mul(fps_den)
        .ok_or("Timeline duration is too large.")?;
    Ok(format!("{numerator}/{fps_num}s"))
}

pub(super) fn sample_speed_points(
    cut: &Cut,
    offset: Time,
    speed: &PlaybackSpeed,
    fps: Fraction,
) -> Vec<(i64, i64)> {
    // Include both endpoints without duplicating frame zero for short ramps.
    const MAX_SEGMENTS: i64 = 16;
    let frames = cut.end - cut.start;
    let steps = frames.min(MAX_SEGMENTS);
    (0..=steps)
        .map(|i| {
            let frame = (i128::from(frames) * i128::from(i) / i128::from(steps)) as i64;
            let time = time_from_signed_frame(frame, fps).unwrap_or(Time::ZERO);
            let source = offset.saturating_add(integrate_playback_speed(speed, Time::ZERO, time));
            (frame, frame_of(source, fps).max(0))
        })
        .collect()
}

fn fraction_round_i64(value: Fraction) -> Option<i64> {
    i64::try_from(fraction_round_nonnegative_u64(value)).ok()
}

pub(super) fn timewarp_range(
    src_duration: i64,
    source_in: i64,
    source_out: i64,
    clip_len: i64,
    speed: Fraction,
) -> (i64, i64) {
    let abs_speed = speed.abs();
    let warped_src_len = fraction_ceil_i64(Fraction::from(src_duration.max(1) as u64) / abs_speed)
        .unwrap_or(src_duration.max(1))
        .max(1);
    if speed < FRACTION_ZERO {
        let src_frame = fraction_round_i64(Fraction::from(source_out.max(0) as u64) / abs_speed)
            .unwrap_or(0)
            .max(0);
        let prod_len = warped_src_len.max(src_frame + 1).max(clip_len);
        let origin = prod_len - 1;
        let entry_in = (origin - src_frame).max(0);
        let needed_len = entry_in + clip_len;
        if needed_len > prod_len {
            let delta = needed_len - prod_len;
            (entry_in + delta, needed_len)
        } else {
            (entry_in, prod_len)
        }
    } else {
        let entry_in = fraction_round_i64(Fraction::from(source_in.max(0) as u64) / abs_speed)
            .unwrap_or(0)
            .max(0);
        (entry_in, warped_src_len.max(entry_in + clip_len))
    }
}

pub(super) fn edl_marker_frame(
    clip_start: i64,
    source_in: i64,
    marker_at: i64,
    speed: Option<Fraction>,
) -> i64 {
    let delta = marker_at - source_in;
    let offset = match speed {
        Some(s) if s > FRACTION_ZERO => {
            fraction_round_i64(Fraction::from(delta.max(0) as u64) / s).unwrap_or(delta)
        }
        _ => delta,
    };
    clip_start + offset
}

pub(super) fn db_to_linear_clamped(db: f32, min_db: f32, max_db: f32) -> f32 {
    10.0_f32.powf(db.clamp(min_db, max_db) / 20.0)
}

pub(super) fn db_to_linear(db: f32) -> f32 {
    db_to_linear_clamped(db, AUDIO_TRACK_GAIN_MIN_DB, AUDIO_TRACK_GAIN_MAX_DB)
}

pub(super) fn semitones_to_pitch_scale(semitones: f32) -> f32 {
    2.0_f32.powf(semitones.clamp(-24.0, 24.0) / 12.0)
}

pub(super) fn timebase(fps: Fraction) -> Result<(u32, bool), String> {
    match fraction_as_u32_ratio(fps) {
        Some((rate, 1)) if rate > 0 => Ok((rate, false)),
        Some((rate, 1001)) if rate.is_multiple_of(1000) => Ok((rate / 1000, true)),
        _ => Err("This format needs a whole-number or NTSC frame rate. Use FCPXML or OTIO.".into()),
    }
}

pub(super) fn timecode(frame: i64, fps: Fraction) -> Result<String, String> {
    smpte_timecode(frame, fps, false)
        .filter(|tc| tc.hours < 24)
        .map(format_smpte_timecode)
        .ok_or_else(|| "EDL timecodes must be shorter than 24 hours.".into())
}

pub(super) fn edl_speed_fps(fps: Fraction, speed: Fraction) -> f64 {
    fraction_as_f64(fps * speed)
}

pub(super) fn fcpxml_interp(interp: Interpolation) -> &'static str {
    match interp {
        Interpolation::Linear => "linear",
        Interpolation::SineIn | Interpolation::QuadIn | Interpolation::CubicIn => "easeIn",
        Interpolation::SineOut | Interpolation::QuadOut | Interpolation::CubicOut => "easeOut",
        _ => "ease",
    }
}

pub(super) fn kdenlive_interp_sep(interp: Interpolation) -> &'static str {
    match interp {
        Interpolation::Jump => "|=",
        Interpolation::Linear => "=",
        _ => "~=",
    }
}

pub(super) fn blend_mode_fcpxml(mode: LayerBlendMode) -> &'static str {
    match mode {
        LayerBlendMode::Normal | LayerBlendMode::PassThrough => "Normal",
        LayerBlendMode::Dissolve => "Dissolve",
        LayerBlendMode::Darken => "Darken",
        LayerBlendMode::Multiply => "Multiply",
        LayerBlendMode::ColorBurn => "Color Burn",
        LayerBlendMode::LinearBurn => "Linear Burn",
        LayerBlendMode::DarkerColor => "Darker Color",
        LayerBlendMode::Lighten => "Lighten",
        LayerBlendMode::Screen => "Screen",
        LayerBlendMode::ColorDodge => "Color Dodge",
        LayerBlendMode::Add => "Add",
        LayerBlendMode::LighterColor => "Lighter Color",
        LayerBlendMode::Overlay => "Overlay",
        LayerBlendMode::SoftLight => "Soft Light",
        LayerBlendMode::HardLight => "Hard Light",
        LayerBlendMode::VividLight => "Vivid Light",
        LayerBlendMode::LinearLight => "Linear Light",
        LayerBlendMode::PinLight => "Pin Light",
        LayerBlendMode::HardMix => "Hard Mix",
        LayerBlendMode::Difference => "Difference",
        LayerBlendMode::Exclusion => "Exclusion",
        LayerBlendMode::Subtract => "Subtract",
        LayerBlendMode::Divide => "Divide",
        LayerBlendMode::Reflect => "Reflect",
        LayerBlendMode::Hue => "Hue",
        LayerBlendMode::Saturation => "Saturation",
        LayerBlendMode::Color => "Color",
        LayerBlendMode::Luminosity => "Luminosity",
    }
}

pub(super) fn blend_mode_kdenlive(mode: LayerBlendMode) -> u32 {
    match mode {
        LayerBlendMode::Add => 12,
        LayerBlendMode::Multiply => 13,
        LayerBlendMode::Screen => 14,
        LayerBlendMode::Overlay => 15,
        LayerBlendMode::Darken => 16,
        LayerBlendMode::Lighten => 17,
        LayerBlendMode::ColorDodge => 18,
        LayerBlendMode::ColorBurn => 19,
        LayerBlendMode::HardLight => 20,
        LayerBlendMode::SoftLight => 21,
        LayerBlendMode::Difference => 22,
        LayerBlendMode::Exclusion => 23,
        _ => 0,
    }
}

pub(super) fn visual_transition_name(kind: VisualClipTransitionKind) -> &'static str {
    match kind {
        VisualClipTransitionKind::CrossFade => "Cross Dissolve",
        VisualClipTransitionKind::FadeThroughColor => "Dip to Color Dissolve",
        VisualClipTransitionKind::Wipe => "Wipe",
        VisualClipTransitionKind::Morph => "Morph",
        VisualClipTransitionKind::Iris => "Iris",
        VisualClipTransitionKind::ClockWipe => "Clock Wipe",
        VisualClipTransitionKind::Dissolve => "Dither Dissolve",
        VisualClipTransitionKind::Slide => "Slide",
        VisualClipTransitionKind::Push | VisualClipTransitionKind::BouncePush => "Push",
        VisualClipTransitionKind::Zoom | VisualClipTransitionKind::CrashZoom => "Zoom",
        VisualClipTransitionKind::WhipPan => "Whip Pan",
        VisualClipTransitionKind::Spin => "Spin",
        VisualClipTransitionKind::Flip => "Flip",
        VisualClipTransitionKind::Glitch => "Glitch",
    }
}

pub(super) fn comment_color_name(color: CommentColor) -> &'static str {
    match color {
        CommentColor::Red => "RED",
        CommentColor::Orange => "ORANGE",
        CommentColor::Yellow => "YELLOW",
        CommentColor::Green => "GREEN",
        CommentColor::Blue => "BLUE",
        CommentColor::Purple => "PURPLE",
    }
}

pub(super) fn comment_color_index(color: CommentColor) -> usize {
    match color {
        CommentColor::Red => 0,
        CommentColor::Orange => 1,
        CommentColor::Yellow => 2,
        CommentColor::Green => 3,
        CommentColor::Blue => 4,
        CommentColor::Purple => 5,
    }
}

pub(super) fn comment_color_rgb(color: CommentColor) -> [u8; 3] {
    let c = match color {
        CommentColor::Red => panko::Color::RED3,
        CommentColor::Orange => panko::Color::ORANGE3,
        CommentColor::Yellow => panko::Color::YELLOW3,
        CommentColor::Green => panko::Color::GREEN3,
        CommentColor::Blue => panko::Color::BLUE3,
        CommentColor::Purple => panko::Color::PURPLE3,
    };
    panko::Color::<u8>::from_srgb(c.to_rgb_array()).to_rgb_array()
}

pub(super) fn comment_color_hex(color: CommentColor) -> String {
    let [r, g, b] = comment_color_rgb(color);
    format!("#{r:02x}{g:02x}{b:02x}")
}
