use ika::gpu::canvas::{Bitmap, Canvas, ImageSampling};
use panko::Affine2;
use shrimply_components_nori::canvas::{Align2, Color, FontId, Rect, TimelinePainter, Vec2, vec2};
use std::collections::BTreeSet;

#[test]
fn shared_ika_labels_preserve_glyph_coverage_and_premultiplied_color() {
    let mut preview = Vec::new();
    let mut preview_rows = 0;
    for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
        let canvas = Canvas::new([480, 200]);
        canvas.transform(Affine2::from_scale(Vec2::splat(scale)));
        let painter = TimelinePainter::new(&canvas);
        let font = FontId::proportional(12.0);
        painter.system_text_ellipsized(
            Rect::from_xywh(7.25, 4.5, 120.0, 20.0),
            "Visual elements",
            font,
            Color::WHITE,
        );
        painter.system_text(vec2(7.25, 25.25), "V2 V1 V0 A0", font, Color::WHITE);
        painter.system_text(vec2(7.25, 46.0), "café العربية 東京", font, Color::WHITE);
        painter.text_rotated(
            vec2(132.0, 25.0),
            Align2::LEFT_TOP,
            "Ika",
            font,
            Color::WHITE.with_alpha(0.5),
            -22.0,
        );
        let clear = Color::TRANSPARENT;
        let frame = canvas.read_rgba(clear).expect("GPU text readback");
        let repeated_frame = canvas.read_rgba(clear).expect("reuse GPU text textures");
        assert_eq!(frame, repeated_frame);
        let top_rows = (24.0 * scale) as usize;
        let colors: BTreeSet<_> = frame[..top_rows * 480 * 4]
            .chunks_exact(4)
            .map(|pixel| {
                assert_eq!(pixel[0], pixel[3], "white premultiplied correctly");
                assert_eq!(pixel[0], pixel[1], "grayscale coverage");
                assert_eq!(pixel[0], pixel[2], "grayscale coverage");
                pixel[3]
            })
            .collect();
        assert!(
            colors.len() > 25,
            "scale {scale}: {} coverage levels",
            colors.len()
        );
        println!("scale {scale}: {} coverage levels", colors.len());
        assert!(
            frame[((25.0 * scale) as usize) * 480 * 4..]
                .chunks_exact(4)
                .any(|pixel| pixel[3] > 128)
        );
        if let Ok(path) = std::env::var("IKA_TEXT_PROBE_PPM") {
            let fill = 34;
            preview.extend(frame.chunks_exact(4).flat_map(|pixel| {
                [pixel[0], pixel[1], pixel[2]].map(|channel| {
                    channel.saturating_add((fill * (255 - u16::from(pixel[3])) / 255) as u8)
                })
            }));
            preview_rows += 200;
            let mut ppm = format!("P6\n480 {preview_rows}\n255\n").into_bytes();
            ppm.extend_from_slice(&preview);
            std::fs::write(path, ppm).expect("write GPU text sample");
        }
    }
    let canvas = Canvas::new([8, 8]);
    let bitmap =
        Bitmap::from_premultiplied([2, 1], vec![96, 16, 8, 128, 0, 0, 0, 0]).expect("test bitmap");
    canvas.image_sampled(
        ika::draw::rect([0.0, 0.0, 8.0, 8.0]),
        &bitmap,
        1.0,
        ImageSampling::Linear,
    );
    let pixels = canvas
        .read_rgba(Color::TRANSPARENT)
        .expect("GPU alpha readback");
    assert_eq!(&pixels[0..4], &[96, 16, 8, 128]);
    assert_eq!(&pixels[28..32], &[0, 0, 0, 0]);
    assert!(
        pixels[12] > 40 && pixels[12] < 96,
        "filtered premultiplied edge"
    );
}
