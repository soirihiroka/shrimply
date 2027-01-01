// SPDX-License-Identifier: LGPL-3.0-or-later

//! Compare native and FFmpeg encoders on identical preloaded frames.
//! Keep file reads, pixel conversion and muxing out of the timed interval.

use ffmpeg_next as ffmpeg;
use shrimply_video_codec::open_video_encoder;
use std::{
    env,
    fs::File,
    io::{BufReader, Read},
    time::Instant,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let [_, input, width, height, profile, name, output]: [String; 7] = env::args()
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "Usage: prores INPUT.raw WIDTH HEIGHT PROFILE ENCODER OUTPUT.mov")?;
    ffmpeg::init()?;
    let width = u32::from(width.parse::<u16>()?);
    let height = u32::from(height.parse::<u16>()?);
    let spec = shrimply_prores::Profile::named(&profile).ok_or("Unknown profile")?;
    let pixel = if spec.alpha() {
        ffmpeg::format::Pixel::YUVA444P10LE
    } else {
        ffmpeg::format::Pixel::YUV422P10LE
    };
    let threads: usize = env::var("RAYON_NUM_THREADS")?.parse()?;
    if !matches!(name.as_str(), "shrimply-prores" | "prores_ks" | "prores_aw") {
        return Err("Expected shrimply-prores, prores_ks or prores_aw".into());
    }
    let mut file = BufReader::new(File::open(input)?);
    let mut left = file.get_ref().metadata()?.len();
    let mut frames = Vec::new();
    if width == 0 || height == 0 || threads == 0 || left == 0 {
        return Err("Empty benchmark".into());
    }
    while left > 0 {
        let mut frame = ffmpeg::frame::Video::new(pixel, width, height);
        if frame.planes() == 0 {
            return Err("Cannot allocate input frame".into());
        }
        for p in 0..frame.planes() {
            let stride = frame.stride(p);
            let bytes = frame.plane_width(p) as usize * 2;
            for row in frame.data_mut(p).chunks_exact_mut(stride) {
                file.read_exact(&mut row[..bytes])?;
                left -= bytes as u64;
            }
        }
        frame.set_pts(Some(frames.len() as i64));
        frame.set_color_space(ffmpeg::color::Space::BT709);
        frame.set_color_primaries(ffmpeg::color::Primaries::BT709);
        frame.set_color_transfer_characteristic(ffmpeg::color::TransferCharacteristic::BT709);
        frames.push(frame);
    }

    let mut encoder = open_video_encoder(&name, |e, opts| {
        e.set_width(width);
        e.set_height(height);
        e.set_format(pixel);
        e.set_time_base((1, 30));
        e.set_frame_rate(Some((30, 1)));
        if name == "shrimply-prores" {
            opts.set("profile", &profile);
        } else {
            opts.set("threads", &threads.to_string());
            opts.set("profile", &spec.id.to_string());
        }
        Ok(())
    })?;
    let mut packets = Vec::with_capacity(frames.len());
    let start = Instant::now();
    for frame in frames.iter().map(Some).chain([None]) {
        encoder.submit(frame)?;
        loop {
            match encoder.receive() {
                Ok(p) => packets.push(p),
                Err(ffmpeg::Error::Other { errno })
                    if frame.is_some() && errno == ffmpeg::error::EAGAIN =>
                {
                    break;
                }
                Err(ffmpeg::Error::Eof) if frame.is_none() => break,
                Err(e) => return Err(e.into()),
            }
        }
    }
    let elapsed = start.elapsed();
    assert_eq!(frames.len(), packets.len());
    println!(
        "{name} {profile} {width}x{height} {threads} workers, {} frames, {} bytes, {:.2} fps",
        frames.len(),
        packets.iter().map(|p| p.size()).sum::<usize>(),
        frames.len() as f32 / elapsed.as_secs_f32()
    );

    let mut mux = ffmpeg::format::output(&output)?;
    let mut stream = mux.add_stream_with(encoder.info().as_ref())?;
    stream.set_time_base(encoder.info().time_base());
    stream.set_rate((30, 1));
    stream.set_avg_frame_rate((30, 1));
    mux.write_header()?;
    let tb = mux.stream(0).unwrap().time_base();
    for mut p in packets {
        p.set_stream(0);
        p.set_duration(1);
        p.rescale_ts(encoder.info().time_base(), tb);
        p.write_interleaved(&mut mux)?;
    }
    mux.write_trailer()?;
    Ok(())
}
