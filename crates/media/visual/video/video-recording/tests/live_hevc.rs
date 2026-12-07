use flate2::{Compression, write::ZlibEncoder};
use shrimply_project_types::{DeviceFeatureValue, LiveTelemetryMap};
use shrimply_video_recording::{
    LiveVideoConfig,
    live_stream::{LiveVideoCodec, LiveVideoDecoder},
};
use std::{collections::VecDeque, io::Write};

#[test]
fn nvidia_hevc_frames_restore_changing_alpha_in_the_live_decoder() {
    ffmpeg_next::init().unwrap();
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/nvenc_screen.hevc");
    let mut input = ffmpeg_next::format::input(fixture).unwrap();
    let mut decoder = LiveVideoDecoder::new(LiveVideoCodec::Hevc, (960, 540)).unwrap();
    let mut expected = VecDeque::new();
    let mut checked = 0;
    for (index, (_, packet)) in input.packets().enumerate() {
        let level = [0, 127, 255][index % 3];
        let mask = if level == 255 {
            Vec::new()
        } else {
            let mut mask = ZlibEncoder::new(Vec::new(), Compression::fast());
            mask.write_all(&vec![level; 960 * 540]).unwrap();
            mask.finish().unwrap()
        };
        expected.push_back(level);
        if let Some((w, h, rgba)) = decoder
            .decode(
                packet.data().unwrap(),
                &mask,
                packet.is_key(),
                index as u64 * 41_667,
            )
            .unwrap()
        {
            assert_eq!((w, h), (960, 540));
            let level = expected.pop_front().unwrap();
            assert!(
                rgba.as_chunks::<4>()
                    .0
                    .iter()
                    .all(|pixel| pixel[3] == level)
            );
            assert!(rgba[0] > 225);
            checked += 1;
        }
    }
    assert!(checked >= 9, "decoded {checked} frames");
}

#[test]
fn capture_alpha_default_respects_an_explicit_off_override() {
    let fps = panko_core::fraction_new(24, 1);
    let item = uuid::Uuid::nil();
    let mut features = LiveTelemetryMap::new();
    assert!(LiveVideoConfig::from_features(item, fps, &features, true).capture_alpha);
    assert!(!LiveVideoConfig::from_features(item, fps, &features, false).capture_alpha);
    features.insert("capture_alpha".to_owned(), DeviceFeatureValue::Bool(false));
    assert!(!LiveVideoConfig::from_features(item, fps, &features, true).capture_alpha);
}
