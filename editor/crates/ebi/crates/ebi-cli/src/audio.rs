use crate::{Args, atomic_file, check_output, elapsed_micros, ensure};
use ebi_core::audio::{Mixer, RATE};
use ebi_core::math::audio::resample::{Converter, Meter, pcm};
use ebi_lang::Prepared;
use hound::{SampleFormat, WavSpec, WavWriter};
use serde_json::{Value, json};
use std::{io::BufWriter, time::Instant};

pub(super) fn render(prepared: &Prepared, args: &Args) -> Result<Value, String> {
    let output = args
        .output
        .as_deref()
        .ok_or("audio requires --output FILE.wav")?;
    ensure(
        output
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("wav")),
        "audio requires a .wav destination",
    )?;
    check_output(prepared, args, output)?;
    let animation = &prepared.animation;
    ensure(
        !animation.audio.is_empty(),
        "no audio events in this timeline",
    )?;
    let duration = args
        .duration
        .or_else(|| (!animation.indefinite).then_some(animation.duration))
        .ok_or("provide --duration for indefinite audio")?;
    let rate = args.sample_rate.unwrap_or(RATE);
    ensure(
        matches!(rate, 44100 | 48000 | 88200 | 96000 | 192000),
        "unsupported WAV sample rate",
    )?;
    ensure(
        !args.unlimited || args.float,
        "--unlimited requires --float",
    )?;
    ensure(
        !args.float || args.bits.is_none() && !args.dither,
        "--bits and --dither are for integer output",
    )?;
    let bits = if args.float {
        32
    } else {
        args.bits.unwrap_or(16)
    };
    ensure(
        args.float || matches!(bits, 16 | 24),
        "expected 16 or 24 bits",
    )?;
    let length = ebi_core::math::frame_count(duration, rate.into())?;
    ensure(
        length <= (u64::from(u32::MAX) - 68) / (u64::from(bits) / 4),
        "duration exceeds the stereo WAV size limit",
    )?;
    let start = Instant::now();
    let mut mixer = Mixer::new(&animation.audio, duration)?;
    if args.unlimited {
        mixer = mixer.unlimited()
    }
    if let Some(name) = &args.stem {
        mixer = mixer.stem(name)?;
    }
    let mut meter = args.meter.then(|| Meter::new(rate));
    let frames = atomic_file(output, ".ebi-audio-", ".wav", |file| {
        let spec = WavSpec {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: bits,
            sample_format: if args.float {
                SampleFormat::Float
            } else {
                SampleFormat::Int
            },
        };
        let mut wav =
            WavWriter::new(BufWriter::new(file.as_file_mut()), spec).map_err(|e| e.to_string())?;
        let mut block = [[0.; 2]; 2048];
        let mut frames = 0u64;
        let mut converter = Converter::new(rate);
        let mut converted = Vec::with_capacity(block.len() * 4);
        let mut seed = 0xb287f51a;
        loop {
            let n = mixer.render(&mut block)?;
            let mut put = |x| converted.push(x);
            if n == 0 {
                converter.finish(&mut put)
            }
            for &x in &block[..n] {
                converter.push(x, &mut put);
            }
            for mut frame in converted.drain(..) {
                if frames >= length {
                    break;
                }
                for x in &mut frame {
                    ensure(x.is_finite(), "non-finite mix output")?;
                    if args.float {
                        wav.write_sample(*x).map_err(|e| e.to_string())?;
                    } else {
                        let quantized = pcm(*x, bits, args.dither.then_some(&mut seed));
                        wav.write_sample(quantized).map_err(|e| e.to_string())?;
                        *x = quantized as f32 / (1u32 << (bits - 1)) as f32;
                    }
                }
                if let Some(meter) = &mut meter {
                    meter.push(frame)
                }
                frames += 1
            }
            if n == 0 {
                break;
            }
        }
        ensure(frames == length, "incomplete WAV render")?;
        wav.finalize().map_err(|e| e.to_string())?;
        Ok(frames)
    })?;
    let mut report = json!({"ok":true,"output":output,"sample_rate":rate,"bits":bits,"frames":frames,"events":animation.audio.len(),"duration":duration.to_string(),"render_micros":elapsed_micros(start)});
    if let Some(meter) = meter {
        let (lufs, peak, true_peak) = meter.finish();
        let db = |x: f32| (x > 0.).then(|| 20. * x.log10());
        report["meter"] =
            json!({"integrated_lufs":lufs,"peak_dbfs":db(peak),"true_peak_dbtp":db(true_peak)});
    }
    Ok(report)
}
