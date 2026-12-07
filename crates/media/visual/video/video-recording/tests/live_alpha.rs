use shrimply_video_recording::{
    live_preview::{CapturedFrame, PixelFormat},
    live_stream::{LiveVideoDecoder, LiveVideoEncoder},
};
use std::collections::{HashMap, VecDeque};

#[test]
fn transparent_live_frames_survive_scaling_and_codec_delay() {
    let (width, height) = (1280_u32, 80_u32);
    let fps = 24;
    let mut encoder = LiveVideoEncoder::new(width, height, Some(fps), false).unwrap();
    let mut decoder = None;
    let mut expected = HashMap::new();
    let mut accepted = VecDeque::new();
    let mut checked = 0;

    for index in 0..18 {
        let pts = index * 50_000;
        let levels = match index % 3 {
            0 => [0, 120, 255],
            1 => [255, 255, 255],
            _ => [0, 64, 255],
        };
        expected.insert(
            pts * fps as u64 / 1_000_000 * 1_000_000 / fps as u64,
            levels,
        );
        let bytes = (0..height)
            .flat_map(|_| {
                (0..width).flat_map(|x| {
                    let alpha = levels[(x * 3 / width) as usize];
                    [0, 0, alpha, alpha]
                })
            })
            .collect::<Vec<u8>>();
        let frame = CapturedFrame::Pixels {
            width,
            height,
            stride: (width * 4) as i32,
            format: PixelFormat::BgraPremultiplied,
            bytes: bytes.into(),
        };
        for packet in encoder.encode_frame(&frame, pts, index == 0).unwrap() {
            let levels = expected[&packet.pts_us];
            assert_eq!(packet.alpha_zlib.is_empty(), levels == [255; 3]);
            accepted.push_back(levels);
            let decoder = decoder.get_or_insert_with(|| {
                LiveVideoDecoder::new(packet.codec, (packet.width, packet.height)).unwrap()
            });
            if let Some((w, h, rgba)) = decoder
                .decode(
                    &packet.data,
                    &packet.alpha_zlib,
                    packet.keyframe,
                    packet.pts_us,
                )
                .unwrap()
            {
                let offset = (h / 2 * w) as usize;
                let actual = [w / 6, w / 2, 5 * w / 6].map(|x| rgba[(offset + x as usize) * 4 + 3]);
                assert_eq!((w, h), (960, 60));
                assert_eq!(actual, accepted.pop_front().unwrap());
                assert!(rgba[(offset + (w / 2) as usize) * 4] > 225);
                checked += 1;
            }
        }
    }
    assert!(checked >= 15, "decoded {checked} frames");
}
