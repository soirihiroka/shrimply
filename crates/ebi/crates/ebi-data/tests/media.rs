use ebi_core::media::Kind;
use std::sync::Arc;

const PNG: &[u8] = include_bytes!("../../../tests/fixtures/media-sample.png");
const SVG: &[u8] = include_bytes!("../../../tests/fixtures/media-sample.svg");

#[test]
fn still_media_shares_portable_decoded_pixels_and_svg_paths() {
    for (bytes, kind) in [(PNG, Kind::Bitmap), (SVG, Kind::Svg)] {
        let bytes = Arc::new(bytes.to_vec());
        let limits = ebi_data::Limits::default();
        let asset = ebi_data::media::decode(bytes.clone(), limits).unwrap();
        assert_eq!((asset.width, asset.height), (160, 96));
        assert_eq!(asset.kind, kind);
        let prepared = ebi_data::media::prepare(&asset, limits).unwrap();
        let same = ebi_data::media::prepare(&asset, limits).unwrap();
        assert!(Arc::ptr_eq(&prepared, &same));
        match prepared.as_ref() {
            ebi_data::media::Prepared::Bitmap(image) => {
                assert_eq!(image.pixels()[3], 0);
                assert_eq!(image.pixels()[(48 * 160 + 80) * 4 + 3], 255);
            }
            ebi_data::media::Prepared::Svg(svg) => {
                let bounds = ika::draw::rect([0., 0., 160., 96.]);
                assert!(!svg.vector_paths(bounds).unwrap().is_empty());
            }
            ebi_data::media::Prepared::Shader(_) => {
                panic!("encoded media cannot decode as a shader")
            }
        }
    }
}

#[test]
fn invalid_media_and_decoded_pixel_limits_fail_before_retaining_a_frame() {
    let limits = ebi_data::Limits::default();
    assert!(ebi_data::media::decode(Arc::new(b"not an image".to_vec()), limits).is_err());
    let bytes = Arc::new(PNG.to_vec());
    let asset = ebi_data::media::decode(bytes.clone(), limits).unwrap();
    let strict = ebi_data::Limits {
        max_values: 10,
        ..limits
    };
    assert!(ebi_data::media::prepare(&asset, strict).is_err());
    assert!(ebi_data::media::decode(bytes, strict).is_err());
}

#[test]
#[ignore = "manual shared media benchmark"]
fn media_benchmark() {
    use std::{hint::black_box, time::Instant};
    for (name, source) in [("bitmap", PNG), ("SVG", SVG)] {
        let limits = ebi_data::Limits::default();
        let cold = Instant::now();
        let asset = ebi_data::media::decode(Arc::new(source.to_vec()), limits).unwrap();
        let first = ebi_data::media::prepare(&asset, limits).unwrap();
        let cold = cold.elapsed();
        let start = Instant::now();
        for _ in 0..10_000 {
            assert!(Arc::ptr_eq(
                &first,
                &black_box(ebi_data::media::prepare(&asset, limits).unwrap())
            ));
        }
        eprintln!(
            "shared {name} cold={cold:?}, 10000 validated cache hits={:?}",
            start.elapsed()
        );
    }
}
