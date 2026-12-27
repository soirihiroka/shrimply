use panko_core::{
    Fraction, Time, format_smpte_timecode, fraction_as_u32_ratio, frame_count, frame_index,
    smpte_timecode, time_from_signed_frame,
};

pub(super) struct Cut {
    pub start: i64,
    pub end: i64,
    pub source_in: i64,
    pub source_out: i64,
    pub source_duration: i64,
}

impl Cut {
    pub fn new(
        fps: Fraction,
        (start, end): (Time, Time),
        offset: Time,
        duration: Time,
    ) -> Result<Self, String> {
        let step = time_from_signed_frame(1, fps).ok_or("Invalid timeline frame rate.")?;
        let frame =
            |time: Time| frame_index(time.snapped(step), fps).ok_or("Invalid timeline time.");
        let (start, end, source_in) = (frame(start)?, frame(end)?, frame(offset)?);
        if start < 0 || source_in < 0 || end <= start {
            return Err(
                "Timeline export needs nonnegative trims and clips at least one frame long.".into(),
            );
        }
        let source_out = source_in
            .checked_add(end - start)
            .ok_or("Source trim is too long.")?;
        // A partial final frame is playable. A held or looped tail has no source frames.
        if duration > Time::ZERO && frame_count(duration, fps).is_none_or(|n| n < source_out as u64)
        {
            return Err("Trim the clip to its source length before exporting.".into());
        }
        Ok(Self {
            start,
            end,
            source_in,
            source_out,
            source_duration: frame(duration)?.max(source_out),
        })
    }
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
