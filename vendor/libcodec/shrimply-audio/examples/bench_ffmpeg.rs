// SPDX-License-Identifier: LGPL-3.0-or-later

//! Apples-to-apples in-process accuracy and performance benchmark: `shrimply-audio` vs FFmpeg.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use ffmpeg_next as ffmpeg;
use shrimply_audio::AudioDecoder;

const RATE: u32 = 48_000;
const CHANNELS: usize = 2;
const DURATION_SECS: usize = 30;
const SEEK_COUNT: usize = 250;
const SEEK_WINDOW_FRAMES: usize = 1024;
const AV_TIME_BASE: u128 = 1_000_000;

struct FfmpegSession {
    input: ffmpeg::format::context::Input,
    stream_index: usize,
    stream_time_base: ffmpeg::Rational,
    stream_start_time: i64,
    decoder: ffmpeg::decoder::Audio,
    resampler: ffmpeg::software::resampling::Context,
    sample_rate: u32,
}

impl FfmpegSession {
    fn open(path: &Path, sample_rate: u32) -> Result<Self, String> {
        let input = ffmpeg::format::input(path).map_err(|e| e.to_string())?;
        let (stream_index, stream_time_base, stream_start_time, params) = {
            let stream = input
                .streams()
                .best(ffmpeg::media::Type::Audio)
                .ok_or_else(|| "no audio stream".to_string())?;
            (
                stream.index(),
                stream.time_base(),
                stream.start_time(),
                stream.parameters(),
            )
        };
        let ctx =
            ffmpeg::codec::context::Context::from_parameters(params).map_err(|e| e.to_string())?;
        let mut decoder = ctx.decoder().audio().map_err(|e| e.to_string())?;
        if decoder.channel_layout().is_empty() {
            decoder.set_channel_layout(ffmpeg::channel_layout::ChannelLayout::default(
                decoder.channels() as i32,
            ));
        }
        let resampler = decoder
            .resampler(
                ffmpeg::format::Sample::F32(ffmpeg::format::sample::Type::Planar),
                ffmpeg::channel_layout::ChannelLayout::STEREO,
                sample_rate,
            )
            .map_err(|e| e.to_string())?;
        Ok(Self {
            input,
            stream_index,
            stream_time_base,
            stream_start_time,
            decoder,
            resampler,
            sample_rate,
        })
    }

    fn decode_all(&mut self) -> Result<Vec<f32>, String> {
        let mut out = Vec::with_capacity(RATE as usize * DURATION_SECS * CHANNELS);
        let mut decoded = ffmpeg::frame::Audio::empty();
        let mut resampled = ffmpeg::frame::Audio::empty();

        for (stream, packet) in self.input.packets() {
            if stream.index() != self.stream_index {
                continue;
            }
            self.decoder
                .send_packet(&packet)
                .map_err(|e| e.to_string())?;
            while self.decoder.receive_frame(&mut decoded).is_ok() {
                if decoded.channel_layout().is_empty() {
                    decoded.set_channel_layout(ffmpeg::channel_layout::ChannelLayout::default(
                        decoded.channels() as i32,
                    ));
                }
                self.resampler
                    .run(&decoded, &mut resampled)
                    .map_err(|e| e.to_string())?;
                push_planar_f32(&resampled, &mut out);
            }
        }
        self.decoder.send_eof().map_err(|e| e.to_string())?;
        while self.decoder.receive_frame(&mut decoded).is_ok() {
            if decoded.channel_layout().is_empty() {
                decoded.set_channel_layout(ffmpeg::channel_layout::ChannelLayout::default(
                    decoded.channels() as i32,
                ));
            }
            self.resampler
                .run(&decoded, &mut resampled)
                .map_err(|e| e.to_string())?;
            push_planar_f32(&resampled, &mut out);
        }
        Ok(out)
    }

    /// Seek to `target_frame` and decode `window_frames` stereo samples.
    /// Applies standard codec preroll (1 frame for AAC) so FFmpeg also achieves glitch-free seeks.
    fn seek_and_decode(
        &mut self,
        target_frame: u64,
        window_frames: usize,
        out: &mut Vec<f32>,
    ) -> Result<usize, String> {
        out.clear();
        let preroll_frames: u64 = match self.decoder.id() {
            ffmpeg::codec::Id::AAC => 1024,
            _ => 0,
        };
        let seek_frame = target_frame.saturating_sub(preroll_frames);
        let ts = (seek_frame as u128 * AV_TIME_BASE / self.sample_rate as u128) as i64;
        self.input.seek(ts, ..ts).map_err(|e| e.to_string())?;
        self.decoder.flush();

        let target_end = target_frame + window_frames as u64;
        let mut decoded = ffmpeg::frame::Audio::empty();
        let mut resampled = ffmpeg::frame::Audio::empty();
        let mut cur_frame: Option<u64> = None;
        let tb = self.stream_time_base;
        let st = self.stream_start_time;
        let sr = self.sample_rate;

        for (stream, packet) in self.input.packets() {
            if stream.index() != self.stream_index {
                continue;
            }
            if self.decoder.send_packet(&packet).is_err() {
                continue;
            }
            while self.decoder.receive_frame(&mut decoded).is_ok() {
                if decoded.channel_layout().is_empty() {
                    decoded.set_channel_layout(ffmpeg::channel_layout::ChannelLayout::default(
                        decoded.channels() as i32,
                    ));
                }
                let frame_start = decoded_start_frame(tb, st, sr, &decoded)
                    .or(cur_frame)
                    .unwrap_or(0);
                self.resampler
                    .run(&decoded, &mut resampled)
                    .map_err(|e| e.to_string())?;
                let n = resampled.samples() as u64;
                cur_frame = Some(frame_start + n);
                if frame_start + n <= target_frame {
                    continue;
                }
                let skip = target_frame.saturating_sub(frame_start) as usize;
                let left = resampled.plane::<f32>(0);
                let right = resampled.plane::<f32>(1);
                for i in skip..resampled.samples() {
                    if out.len() / 2 >= window_frames {
                        return Ok(window_frames);
                    }
                    out.push(left[i]);
                    out.push(right[i]);
                }
                if frame_start + n >= target_end {
                    return Ok(out.len() / 2);
                }
            }
        }
        Ok(out.len() / 2)
    }
}

fn decoded_start_frame(
    stream_time_base: ffmpeg::Rational,
    stream_start_time: i64,
    sample_rate: u32,
    frame: &ffmpeg::frame::Audio,
) -> Option<u64> {
    let ts = frame.timestamp()?;
    let start = stream_start_time.max(0);
    let rel = ts.saturating_sub(start).max(0) as u128;
    let num = u128::try_from(stream_time_base.numerator()).ok()?;
    let den = u128::try_from(stream_time_base.denominator()).ok()?;
    if den == 0 {
        return None;
    }
    Some(((rel * num * sample_rate as u128 + den / 2) / den) as u64)
}

fn push_planar_f32(frame: &ffmpeg::frame::Audio, out: &mut Vec<f32>) {
    let n = frame.samples();
    let l = frame.plane::<f32>(0);
    let r = frame.plane::<f32>(1);
    out.reserve(n * 2);
    for i in 0..n {
        out.push(l[i]);
        out.push(r[i]);
    }
}

fn generate_fixtures(dir: &Path) -> Vec<(&'static str, PathBuf)> {
    std::fs::create_dir_all(dir).unwrap();
    let pcm_path = dir.join("source.f32");
    if !pcm_path.exists() {
        // Generate 30s rich multi-tone + chirp + percussive transients stereo signal.
        let total = RATE as usize * DURATION_SECS;
        let mut raw = Vec::with_capacity(total * 2 * 4);
        let mut rng = 0x1234_5678u32;
        for i in 0..total {
            let t = i as f64 / RATE as f64;
            let env = 0.5 + 0.4 * (2.0 * std::f64::consts::PI * 0.7 * t).sin();
            let transient = if (i % 16000) < 600 {
                let d = (i % 16000) as f64 / 120.0;
                rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let n = (rng as i32 as f64) / 2_147_483_648.0;
                0.25 * (-d).exp() * n
            } else {
                0.0
            };
            let l = env
                * (0.22 * (2.0 * std::f64::consts::PI * 220.0 * t).sin()
                    + 0.16 * (2.0 * std::f64::consts::PI * 659.25 * t).sin()
                    + 0.10
                        * (2.0 * std::f64::consts::PI * (1200.0 + 400.0 * (0.5 * t).sin()) * t)
                            .sin())
                + transient;
            let r = env
                * (0.20 * (2.0 * std::f64::consts::PI * 329.63 * t).sin()
                    + 0.15 * (2.0 * std::f64::consts::PI * 880.0 * t).sin()
                    + 0.10
                        * (2.0 * std::f64::consts::PI * (1500.0 - 300.0 * (0.4 * t).cos()) * t)
                            .sin())
                + transient * 0.8;
            raw.extend_from_slice(&(l as f32).to_le_bytes());
            raw.extend_from_slice(&(r as f32).to_le_bytes());
        }
        std::fs::write(&pcm_path, &raw).unwrap();
    }

    let specs: &[(&str, &str, &[&str])] = &[
        ("WAV-s16", "test.wav", &["-c:a", "pcm_s16le"]),
        ("WAV-f32", "test_f32.wav", &["-c:a", "pcm_f32le"]),
        ("AIFF-s24", "test.aiff", &["-c:a", "pcm_s24be"]),
        ("FLAC", "test.flac", &["-c:a", "flac"]),
        ("ALAC-m4a", "test_alac.m4a", &["-c:a", "alac"]),
        (
            "MP3-192k",
            "test.mp3",
            &["-c:a", "libmp3lame", "-b:a", "192k"],
        ),
        ("AAC-m4a", "test_aac.m4a", &["-c:a", "aac", "-b:a", "192k"]),
        (
            "AAC-adts",
            "test_aac.aac",
            &["-c:a", "aac", "-b:a", "192k", "-f", "adts"],
        ),
        (
            "Vorbis-ogg",
            "test.ogg",
            &["-c:a", "libvorbis", "-q:a", "6"],
        ),
        (
            "Opus-CELT",
            "test_celt.opus",
            &["-c:a", "libopus", "-b:a", "192k"],
        ),
        (
            "Opus-SILK",
            "test_silk.opus",
            &["-c:a", "libopus", "-b:a", "20k", "-application", "voip"],
        ),
        (
            "Opus-Hybrid",
            "test_hybrid.opus",
            &["-c:a", "libopus", "-b:a", "48k", "-application", "voip"],
        ),
        (
            "WAV-44k>48k",
            "test_44k.wav",
            &["-ar", "44100", "-c:a", "pcm_s16le"],
        ),
    ];

    let mut out = Vec::new();
    for &(label, fname, enc_args) in specs {
        let target = dir.join(fname);
        if !target.exists() {
            let status = Command::new("ffmpeg")
                .args([
                    "-hide_banner",
                    "-v",
                    "error",
                    "-y",
                    "-f",
                    "f32le",
                    "-ar",
                    &RATE.to_string(),
                    "-ac",
                    "2",
                    "-i",
                ])
                .arg(&pcm_path)
                .args(enc_args)
                .arg(&target)
                .status()
                .expect("spawn ffmpeg");
            assert!(status.success(), "ffmpeg failed encoding {label}");
        }
        out.push((label, target));
    }
    out
}

fn compare_signals(reference: &[f32], actual: &[f32]) -> (isize, f32, f64) {
    let ref_frames = reference.len() / 2;
    let act_frames = actual.len() / 2;
    let test_frames = ref_frames.min(act_frames).min(48_000 * 4);
    if test_frames < 4096 {
        return (0, f32::INFINITY, 0.0);
    }

    // Check lag = 0 first; if correlation is low, scan small lags [-2500..2500] to diagnose any framing offset.
    let eval_lag = |lag: isize| -> (f32, f64) {
        let mut sig_p = 0.0f64;
        let mut err_p = 0.0f64;
        let mut max_e = 0.0f32;
        let start = 4096usize;
        let end = test_frames - 4096;
        for f in start..end {
            let rf = (f as isize + lag) as usize;
            for ch in 0..2 {
                let r = reference[rf * 2 + ch];
                let a = actual[f * 2 + ch];
                let d = (r - a) as f64;
                sig_p += (r as f64) * (r as f64);
                err_p += d * d;
                max_e = max_e.max((r - a).abs());
            }
        }
        let snr = if err_p < 1e-24 {
            f64::INFINITY
        } else {
            10.0 * (sig_p / err_p).log10()
        };
        (max_e, snr)
    };

    let (m0, s0) = eval_lag(0);
    if s0 > 35.0 {
        return (0, m0, s0);
    }
    let mut best = (0isize, m0, s0);
    for lag in (-2500isize..=2500).step_by(1) {
        let (m, s) = eval_lag(lag);
        if s > best.2 {
            best = (lag, m, s);
        }
    }
    best
}

fn main() {
    ffmpeg::init().expect("init ffmpeg");
    let fixture_dir = PathBuf::from("target/audio-bench-fixtures");
    let fixtures = generate_fixtures(&fixture_dir);

    println!(
        "{:<12} | {:>5} | {:>7} | {:>8} | {:>8} | {:>8} | {:>9} | {:>9} | {:>7} | {:>9} | {:>9} | {:>7}",
        "Codec",
        "Lag",
        "SNR dB",
        "MaxErr",
        "ShrSkSNR",
        "FFSkSNR",
        "Shr Seq",
        "FF Seq",
        "Seq x",
        "Shr Seek",
        "FF Seek",
        "Seek x"
    );
    println!("{}", "-".repeat(131));

    // Deterministic cold random seek targets across [1.0s .. 28.5s].
    let mut targets = Vec::with_capacity(SEEK_COUNT);
    let mut seed = 0x9E37_79B9u32;
    let lo = RATE as u64;
    let span = (DURATION_SECS as u64 - 2) * RATE as u64;
    for _ in 0..SEEK_COUNT {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        targets.push(lo + ((seed as u64 * span) >> 32));
    }

    for (label, path) in &fixtures {
        // 1. Accuracy check: sequential decode vs FFmpeg
        let mut ff_ref_sess = FfmpegSession::open(path, RATE).expect("ff open");
        let ff_ref = ff_ref_sess.decode_all().expect("ff decode_all");

        let mut shr_dec = AudioDecoder::builder()
            .output_sample_rate(RATE)
            .open_file(path)
            .unwrap_or_else(|e| panic!("shrimply open {label}: {e}"));
        let mut shr_all = Vec::with_capacity(ff_ref.len());
        let mut chunk = vec![0.0f32; 4096 * 2];
        loop {
            let n = shr_dec
                .read_stereo_into(&mut chunk)
                .unwrap_or_else(|e| panic!("shrimply decode {label}: {e}"));
            if n == 0 {
                break;
            }
            shr_all.extend_from_slice(&chunk[..n * 2]);
        }

        let (lag, max_err, snr) = compare_signals(&ff_ref, &shr_all);

        // 2. Random seek accuracy check: compare random seek output against sequential reference for BOTH!
        let mut seek_err_p = 0.0f64;
        let mut seek_sig_p = 0.0f64;
        let mut win_buf = vec![0.0f32; SEEK_WINDOW_FRAMES * 2];
        for &pos in targets.iter().take(25) {
            let n = shr_dec
                .decode_range_into(pos, &mut win_buf)
                .unwrap_or_else(|e| panic!("shrimply seek {label}: {e}"));
            let avail = n.min((shr_all.len() / 2).saturating_sub(pos as usize));
            for i in 0..avail * 2 {
                let r = shr_all[pos as usize * 2 + i] as f64;
                let a = win_buf[i] as f64;
                seek_sig_p += r * r;
                seek_err_p += (r - a) * (r - a);
            }
        }
        let seek_snr = if seek_err_p < 1e-24 {
            f64::INFINITY
        } else {
            10.0 * (seek_sig_p / seek_err_p).log10()
        };

        let mut ff_seek_check = FfmpegSession::open(path, RATE).unwrap();
        let mut ff_chk_win = Vec::with_capacity(SEEK_WINDOW_FRAMES * 2);
        let mut ff_seek_err_p = 0.0f64;
        let mut ff_seek_sig_p = 0.0f64;
        for &pos in targets.iter().take(25) {
            let n = ff_seek_check
                .seek_and_decode(pos, SEEK_WINDOW_FRAMES, &mut ff_chk_win)
                .unwrap_or(0);
            let avail = n.min((ff_ref.len() / 2).saturating_sub(pos as usize));
            for i in 0..avail * 2 {
                let r = ff_ref[pos as usize * 2 + i] as f64;
                let a = ff_chk_win[i] as f64;
                ff_seek_sig_p += r * r;
                ff_seek_err_p += (r - a) * (r - a);
            }
        }
        let ff_seek_snr = if ff_seek_err_p < 1e-24 {
            f64::INFINITY
        } else {
            10.0 * (ff_seek_sig_p / ff_seek_err_p).log10()
        };

        // 3. Timed sequential decode (median of 3 runs, including open + index)
        let mut shr_seq_runs = [0.0f64; 3];
        let mut ff_seq_runs = [0.0f64; 3];
        for run in 0..3 {
            let t0 = Instant::now();
            {
                let mut dec = AudioDecoder::builder()
                    .output_sample_rate(RATE)
                    .open_file(path)
                    .unwrap();
                let mut total = 0usize;
                while let Ok(n) = dec.read_stereo_into(&mut chunk) {
                    if n == 0 {
                        break;
                    }
                    total += n;
                }
                std::hint::black_box(total);
            }
            shr_seq_runs[run] = t0.elapsed().as_secs_f64() * 1000.0;

            let t1 = Instant::now();
            {
                let mut ff = FfmpegSession::open(path, RATE).unwrap();
                let pcm = ff.decode_all().unwrap();
                std::hint::black_box(pcm.len());
            }
            ff_seq_runs[run] = t1.elapsed().as_secs_f64() * 1000.0;
        }
        shr_seq_runs.sort_by(f64::total_cmp);
        ff_seq_runs.sort_by(f64::total_cmp);
        let shr_seq_ms = shr_seq_runs[1];
        let ff_seq_ms = ff_seq_runs[1];

        // 4. Timed cold random seek decode (median of 3 runs x 250 seeks x 1024 frames)
        let mut shr_seek_dec = AudioDecoder::builder()
            .output_sample_rate(RATE)
            .open_file(path)
            .unwrap();
        let mut ff_seek_dec = FfmpegSession::open(path, RATE).unwrap();
        let mut ff_win = Vec::with_capacity(SEEK_WINDOW_FRAMES * 2);
        let mut shr_seek_runs = [0.0f64; 3];
        let mut ff_seek_runs = [0.0f64; 3];
        for run in 0..3 {
            let t2 = Instant::now();
            let mut shr_sum = 0.0f32;
            for &pos in &targets {
                let n = shr_seek_dec.decode_range_into(pos, &mut win_buf).unwrap();
                shr_sum += win_buf[..n * 2].first().copied().unwrap_or(0.0);
            }
            shr_seek_runs[run] = t2.elapsed().as_secs_f64() * 1000.0;
            std::hint::black_box(shr_sum);

            let t3 = Instant::now();
            let mut ff_sum = 0.0f32;
            for &pos in &targets {
                let _ = ff_seek_dec.seek_and_decode(pos, SEEK_WINDOW_FRAMES, &mut ff_win);
                ff_sum += ff_win.first().copied().unwrap_or(0.0);
            }
            ff_seek_runs[run] = t3.elapsed().as_secs_f64() * 1000.0;
            std::hint::black_box(ff_sum);
        }
        shr_seek_runs.sort_by(f64::total_cmp);
        ff_seek_runs.sort_by(f64::total_cmp);
        let shr_seek_ms = shr_seek_runs[1];
        let ff_seek_ms = ff_seek_runs[1];

        let snr_str = if snr.is_infinite() {
            "INF".to_string()
        } else {
            format!("{snr:.1}")
        };
        let seek_snr_str = if seek_snr.is_infinite() {
            "INF".to_string()
        } else {
            format!("{seek_snr:.1}")
        };

        let ff_seek_snr_str = if ff_seek_snr.is_infinite() {
            "INF".to_string()
        } else {
            format!("{ff_seek_snr:.1}")
        };

        println!(
            "{:<12} | {:>5} | {:>7} | {:>8.5} | {:>8} | {:>8} | {:>7.2}ms | {:>7.2}ms | {:>6.2}x | {:>7.2}ms | {:>7.2}ms | {:>6.2}x",
            label,
            lag,
            snr_str,
            max_err,
            seek_snr_str,
            ff_seek_snr_str,
            shr_seq_ms,
            ff_seq_ms,
            ff_seq_ms / shr_seq_ms.max(1e-6),
            shr_seek_ms,
            ff_seek_ms,
            ff_seek_ms / shr_seek_ms.max(1e-6),
        );
    }
}
