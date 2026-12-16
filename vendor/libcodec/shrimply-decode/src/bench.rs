//! Deterministic frame validation, paired timing and random access traces.
use super::CHECKPOINT_BUDGET;
use super::{Codec, Decoder, FRAME_NUM_PERIOD, Front, Gpu, Seek};
use std::fmt::Write;
use web_time::Instant;

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub async fn run(bytes: Vec<u8>, args: Vec<u32>) -> String {
    #[cfg(target_arch = "wasm32")]
    std::panic::set_hook(Box::new(|info| {
        #[wasm_bindgen::prelude::wasm_bindgen(js_namespace = console)]
        extern "C" {
            fn error(message: &str);
        }
        error(&info.to_string());
    }));
    let [width, height, mode, threads, rounds, seeks, codec] =
        <[u32; 7]>::try_from(&args[..7]).unwrap();
    let delay = args.get(7).copied().unwrap_or(0);
    let stock = args.get(8).copied().unwrap_or(0);
    assert!(args.len() <= 9 && delay <= 6 && stock <= 1);
    use shrimply_decode_core::Stream;
    use shrimply_decode_h264 as avc;
    use shrimply_decode_hevc as hevc;
    use shrimply_decode_vpx as vpx;
    let codec = [Codec::H264, Codec::Hevc, Codec::Vp8, Codec::Vp9, Codec::Av1][codec as usize];
    let filter = codec != Codec::H264;
    assert!(codec == Codec::Av1 || (delay == 0 && stock == 0));
    let split = mode == 13;
    let browser = split || mode == 12;
    assert!(
        !browser
            || (cfg!(target_arch = "wasm32")
                && (codec == Codec::Av1 || codec == Codec::H264 && !split)
                && stock == 0
                && delay == 0)
    );
    assert!(!filter || browser || matches!(mode, 0 | 4 | 5 | 7));
    // In the paired benchmark alternate order within a single session to
    // limit drift from changing CPU clocks, GPU load and browser warm-up.
    let cached = mode == 7;
    let pipeline = mode == 6 || (mode == 11 && !cfg!(target_arch = "wasm32"));
    assert!(!pipeline || !cfg!(target_arch = "wasm32"));
    let (control, kernel) = if filter {
        (None, 0)
    } else {
        avc::kernels(mode, height)
    };
    let paired = browser || mode == 5 || pipeline || control.is_some();
    #[cfg(target_arch = "wasm32")]
    let overlap = matches!(mode, 4..=7 | 11);
    let mode = if paired || cached { 4 } else { mode };
    assert!(
        width > 0
            && width <= 3840
            && width.is_multiple_of(16)
            && height > 0
            && height.is_multiple_of(2)
            && height <= 2160
            && mode <= 4
            && (1..=6).contains(&threads)
    );
    let visible = height;
    let height = height.next_multiple_of(16);
    let len = (width * height * 3 / 2) as usize;
    let (
        Stream {
            data: stream,
            packets,
        },
        program,
    ) = match codec {
        Codec::Av1 => (
            shrimply_decode_av1::index(&bytes, width, visible),
            shrimply_decode_av1::PROGRAM,
        ),
        Codec::H264 => (avc::index(&bytes), avc::program(mode)),
        Codec::Hevc => (hevc::index(&bytes), hevc::PROGRAM),
        _ => (
            vpx::index(&bytes, codec, width, visible),
            vpx::program(codec),
        ),
    };
    drop(bytes);
    // Every anchor consumes one padded YUV surface. Rounding up bounds
    // storage even with multiple GOPs and keeps frame_num aligned.
    let stride = cached.then(|| {
        packets
            .len()
            .div_ceil(CHECKPOINT_BUDGET / len + 1)
            .next_multiple_of(if filter { 1 } else { FRAME_NUM_PERIOD })
            .max(4)
    });
    let open = |mode| {
        Front::new(
            &stream,
            [width, visible],
            mode,
            threads,
            codec,
            delay,
            stock,
        )
    };
    let front = open(if browser { 0 } else { mode });
    let capacity = front.capacity;
    let mut decoder = Decoder {
        parser_key: 0,
        codec,
        cursor: None,
        front,
        #[cfg(not(target_arch = "wasm32"))]
        arenas: None,
        #[cfg(target_arch = "wasm32")]
        overlap: false,
        #[cfg(target_arch = "wasm32")]
        video: None,
        gpu: if mode != 0 {
            Some(Gpu::new(width, height, mode, capacity, codec, program).await)
        } else {
            None
        },
    };
    #[cfg(not(target_arch = "wasm32"))]
    if pipeline {
        decoder.arenas = Some(decoder.gpu.as_ref().unwrap().arenas());
    }
    #[cfg(target_arch = "wasm32")]
    let setup = Instant::now();
    #[cfg(target_arch = "wasm32")]
    if browser {
        decoder.video = Some(super::gpu::video::Video::new(
            decoder.gpu.as_ref().unwrap(),
            &stream,
            &packets,
            width,
            visible,
            split,
        ));
    }
    #[cfg(target_arch = "wasm32")]
    let setup_us = setup.elapsed().as_micros();
    let mut log = String::new();
    let mut reference = (!browser).then(|| open(0));
    decoder.front.configure(filter && mode == 0, kernel);
    let mut upload = 0u64;
    let mut grain_frames = 0;
    let mut hashes = Vec::new();
    let mut signature = 0u64;
    // Untimed validation doubles as warm-up. Include the padded rows since
    // motion vectors may sample them even when they aren't displayed.
    for i in 0..packets.len() {
        reference
            .as_mut()
            .unwrap_or(&mut decoder.front)
            .decode(&packets[i..], i == 0);
        let submitted = decoder.decode(&packets[i..], i == 0, false).await;
        upload += submitted as u64;
        if codec == Codec::Av1 && submitted > len {
            grain_frames += 1;
        }
        let result = if let Some(gpu) = &decoder.gpu {
            let expected = reference.as_mut().map(|r| r.pixels(len));
            gpu.read(|bytes| {
                if codec.needs_feedback() {
                    decoder.front.feedback(bytes);
                }
                check(
                    i,
                    bytes,
                    expected.unwrap_or_else(|| decoder.front.pixels(len)),
                )
            })
            .await
        } else {
            check(
                i,
                decoder.front.pixels(len),
                reference.as_mut().unwrap().pixels(len),
            )
        };
        match result {
            Ok(hash) => hashes.push(hash),
            Err(message) => return message,
        }
        signature = signature.rotate_left(7) ^ hashes[i];
    }
    let reference_workers = reference
        .as_mut()
        .unwrap_or(&mut decoder.front)
        .configure(true, 0);
    assert_eq!(reference_workers, threads);
    // dav1d fixes film grain application at open, so retain its separate
    // software context. The other codec hooks switch inside one session.
    let mut grain_reference = reference.filter(|_| codec == Codec::Av1 && paired);
    let workers = decoder.front.configure(mode == 0, kernel);
    if workers != threads {
        return format!("Expected {threads} threads, measured {workers}");
    }
    let workers = if browser { 0 } else { workers };
    writeln!(
        log,
        "verified,{},{workers},{upload},{signature}",
        packets.len()
    )
    .unwrap();
    #[cfg(target_arch = "wasm32")]
    if browser {
        writeln!(log, "setup,{},0,{setup_us},0", packets.len()).unwrap();
    }
    if codec == Codec::Av1 && mode != 0 && (!browser || split) {
        writeln!(log, "grain,{grain_frames},0,0,0").unwrap();
    }
    let mut seed = 0x87654321u32;
    if paired {
        let mut base_upload = 0u64;
        let mut base_workers = if browser { 0 } else { reference_workers };
        if let Some(base) = control {
            decoder.front.configure(false, base);
            for (i, &expected) in hashes.iter().enumerate() {
                base_upload += decoder.decode(&packets[i..], i == 0, false).await as u64;
                if decoder.output_digest(len).await != expected {
                    return format!("MISMATCH control frame {i}");
                }
            }
            base_workers = decoder.front.configure(false, base);
            assert_eq!(base_workers, threads);
        }
        writeln!(
            log,
            "base_verified,{},{base_workers},{base_upload},{signature}",
            packets.len()
        )
        .unwrap();
    }
    // Keep one deterministic worst-distance probe separate from random samples.
    let longest = packets
        .iter()
        .enumerate()
        .max_by_key(|(i, p)| i - p.key)
        .unwrap()
        .0;
    for round in 0..rounds {
        let first_seed = seed;
        for leg in 0..=u32::from(paired) {
            seed = first_seed;
            let baseline = paired && (leg + round) % 2 == 0;
            let software = baseline && control.is_none();
            let prefix = if baseline { "base_" } else { "" };
            if software && let Some(other) = &mut grain_reference {
                std::mem::swap(&mut decoder.front, other);
            }
            #[cfg(target_arch = "wasm32")]
            if let Some(video) = &mut decoder.video {
                video.software = software;
            }
            let saved = if software && !browser {
                decoder.gpu.take()
            } else {
                None
            };
            let active = if baseline {
                control.unwrap_or(0)
            } else {
                kernel
            };
            decoder.front.configure(mode == 0 || software, active);
            #[cfg(target_arch = "wasm32")]
            {
                decoder.overlap = overlap && !baseline;
            }
            let start = Instant::now();
            if cached {
                let gpu = decoder.gpu.as_mut().unwrap();
                gpu.invalidate_live();
                gpu.checkpoints.clear();
                decoder.cursor = None;
            }
            decoder.range(&packets, true, stride).await;
            let elapsed = start.elapsed().as_micros();
            decoder.parser_key = packets.last().unwrap().key;
            if let Some(step) = stride {
                let count = decoder.gpu.as_ref().unwrap().checkpoints.len();
                assert!(count * len <= CHECKPOINT_BUDGET);
                writeln!(log, "cache,{count},{round},{},{step}", count * len).unwrap();
            }
            writeln!(log, "{prefix}play,{},{round},{elapsed},0", packets.len()).unwrap();
            if decoder.output_digest(len).await != *hashes.last().unwrap() {
                return "MISMATCH at end of playback".into();
            }
            for sample in 0..seeks + u32::from(round == 0) {
                let (kind, i) = if sample == seeks {
                    ("tail", longest)
                } else {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    (
                        "seek",
                        ((u64::from(seed) * packets.len() as u64) >> 32) as usize,
                    )
                };
                for trial in 0..=usize::from(cached) {
                    let cold =
                        cached && (trial + round as usize + sample as usize).is_multiple_of(2);
                    let tag = if cold { "cold_" } else { prefix };
                    let (frames, us) = decoder
                        .seek(
                            &packets,
                            i,
                            if cached && !cold {
                                Seek::Reuse
                            } else {
                                Seek::Cold
                            },
                        )
                        .await;
                    if decoder.output_digest(len).await != hashes[i] {
                        return format!("MISMATCH {tag}seek {i}, round {round}, {frames} decoded");
                    }
                    writeln!(log, "{tag}{kind},{frames},{round},{us},{i}").unwrap();
                }
            }
            if cached && round == 0 {
                let anchors: Vec<_> = decoder
                    .gpu
                    .as_ref()
                    .unwrap()
                    .checkpoints
                    .iter()
                    .map(|entry| entry.0)
                    .collect();
                // Measure a short edit gesture independently of random seeks.
                // Replay the identical targets from the same sparse index.
                if let Some(&origin) = anchors.get(anchors.len() / 2) {
                    for (tag, policy) in [("checkpoint", Seek::Checkpoint), ("scrub", Seek::Reuse)]
                    {
                        decoder.cursor = None;
                        decoder.gpu.as_mut().unwrap().invalidate_live();
                        for delta in [1, 2, 3, 2, 3, 3, 4, 8, 9, 8, 9, 10] {
                            let i = origin + delta;
                            if i >= packets.len() || packets[i].key != packets[origin].key {
                                break;
                            }
                            let (frames, us) = decoder.seek(&packets, i, policy).await;
                            if decoder.output_digest(len).await != hashes[i] {
                                return format!("MISMATCH {tag} target {i}");
                            }
                            writeln!(log, "{tag},{frames},{round},{us},{i}").unwrap();
                        }
                    }
                }
                for index in anchors {
                    decoder.gpu.as_mut().unwrap().invalidate_live();
                    for (i, &expected) in
                        hashes
                            .iter()
                            .enumerate()
                            .skip(index)
                            .take(if filter { 1 } else { 2 })
                    {
                        decoder.seek(&packets, i, Seek::Reuse).await;
                        if decoder.output_digest(len).await != expected {
                            return format!("MISMATCH checkpoint {index} target {i}");
                        }
                    }
                }
            }
            if software && !browser {
                if let Some(other) = &mut grain_reference {
                    std::mem::swap(&mut decoder.front, other);
                }
                decoder.gpu = saved;
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(video) = &mut decoder.video {
        video.software = false;
        video
            .paced(decoder.gpu.as_mut().unwrap(), &packets, &mut log)
            .await;
        if decoder.output_digest(len).await != *hashes.last().unwrap() {
            return "MISMATCH end of paced playback".into();
        }
    }
    log
}

pub(super) fn digest(value: &[u8]) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut state = DefaultHasher::new();
    state.write(value);
    state.finish()
}

fn check(i: usize, pixels: &[u8], expected: &[u8]) -> Result<u64, String> {
    if let Some(pos) = pixels.iter().zip(expected).position(|(a, b)| a != b) {
        return Err(format!(
            "MISMATCH frame {i} byte {pos} actual {} expected {} total {}",
            pixels[pos],
            expected[pos],
            pixels.iter().zip(expected).filter(|(a, b)| a != b).count()
        ));
    }
    assert_eq!(pixels.len(), expected.len());
    Ok(digest(pixels))
}
