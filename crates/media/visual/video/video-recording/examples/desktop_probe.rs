use std::{sync::Arc, time::Instant};

use shrimply_video_recording::{
    baseline,
    live_preview::{CapturedFrame, PixelFormat},
    live_stream::{LiveEncodedPacket, LiveVideoDecoder, LiveVideoEncoder},
};

fn fixture(format: PixelFormat) -> CapturedFrame {
    let (width, height) = (3840_u32, 2160_u32);
    let stride = width as usize * 4 + 64;
    let mut pixels = vec![0; stride * height as usize];
    for (y, row) in pixels.chunks_exact_mut(stride).enumerate() {
        for (x, pixel) in row[..width as usize * 4].as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let alpha = if format == PixelFormat::Bgrx {
                255
            } else {
                [0, 128, 255][x / (width as usize / 3)]
            };
            let scale = |value: u8| (u16::from(value) * u16::from(alpha) / 255) as u8;
            *pixel = [scale((x & 127) as u8), scale((y & 127) as u8), scale(220), alpha];
        }
    }
    CapturedFrame::Pixels {
        width, height, display_size: (width, height), stride: -(stride as i32),
        format, bytes: Arc::from(pixels),
    }
}

fn measure<P>(
    label: &str,
    source: &CapturedFrame,
    mut encode: impl FnMut(&CapturedFrame, u64) -> Vec<P>,
) -> Vec<P> {
    let mut packets = Vec::new();
    let mut elapsed = Vec::new();
    for index in 0..120 {
        let start = Instant::now();
        packets.extend(encode(source, index * 16_667));
        if index >= 12 {
            elapsed.push(start.elapsed().as_secs_f64() * 1000.0);
        }
    }
    elapsed.sort_by(f64::total_cmp);
    assert!(packets.len() >= 115, "{label}: only {} packets", packets.len());
    println!("{label}: {} packets, median {:.3} ms, p95 {:.3} ms",
        packets.len(), elapsed[elapsed.len() / 2], elapsed[elapsed.len() * 95 / 100]);
    packets
}

fn verify_decode(packets: &[LiveEncodedPacket], alpha: bool) {
    let packet = &packets[0];
    let mut decoder = LiveVideoDecoder::new(packet.codec, (packet.width, packet.height)).unwrap();
    let mut displayed = false;
    for packet in packets.iter().take(12) {
        let decoded = decoder.decode(&packet.data, &packet.alpha_zlib, packet.keyframe, packet.pts_us).unwrap();
        if let Some((w, h, rgba)) = decoded {
            assert_eq!((w, h), (packet.width, packet.height));
            let sample = |x: usize| rgba[((h as usize / 2) * w as usize + x) * 4 + 3];
            assert_eq!([sample(w as usize / 8), sample(w as usize * 5 / 6)], if alpha { [0,255] } else { [255; 2] });
            assert!(sample(w as usize / 2).abs_diff(if alpha { 128 } else { 255 }) <= 1);
            assert!(rgba[((h as usize / 2) * w as usize + w as usize * 5 / 6) * 4] > 150);
            displayed = true;
            break;
        }
    }
    assert!(displayed);
}

fn main() {
    let hardware = std::env::args().any(|arg| arg == "--hardware");
    for format in [PixelFormat::Bgrx, PixelFormat::BgraPremultiplied] {
        let source = fixture(format);
        let mut before = baseline::LiveVideoEncoder::new(3840, 2160, Some(60), hardware).unwrap();
        assert_eq!(before.uses_hardware(), hardware);
        let old = measure(&format!("baseline {format:?} hardware={hardware}"), &source,
            |frame, timestamp| before.encode_frame(frame, timestamp, false).unwrap());
        println!("baseline codec {:?}", old[0].codec);
        let old = old.into_iter().map(|packet| LiveEncodedPacket {
            codec: packet.codec, keyframe: packet.keyframe, pts_us: packet.pts_us,
            width: packet.width, height: packet.height, data: packet.data, alpha_zlib: packet.alpha_zlib,
        }).collect::<Vec<_>>();
        verify_decode(&old, format != PixelFormat::Bgrx);
        drop(before);
        let mut after = LiveVideoEncoder::new(3840, 2160, Some(60), hardware).unwrap();
        assert_eq!(after.uses_hardware(), hardware);
        let new = measure(&format!("fixed {format:?} hardware={hardware}"), &source,
            |frame, timestamp| after.encode_frame(frame, timestamp, false).unwrap());
        println!("fixed codec {:?}", new[0].codec);
        assert_eq!((new[0].width,new[0].height),(1280,720));
        verify_decode(&new, format != PixelFormat::Bgrx);
    }
}
