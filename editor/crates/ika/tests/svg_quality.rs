use ika::{draw::rect, gpu::canvas::Canvas, icons, svg::Svg};
use panko::{Affine2, Color, Vec2};
use std::collections::BTreeSet;

fn coverage(pixels: &[u8]) -> BTreeSet<u8> {
    pixels.chunks_exact(4).map(|pixel| pixel[3]).collect()
}

#[test]
fn svg_exports_and_icons_resolve_coverage_on_the_gpu() {
    let svg = Svg::parse(
        br##"<svg xmlns="http://www.w3.org/2000/svg" width="31" height="31">
        <defs><clipPath id="circle"><circle cx="15.4" cy="15.3" r="12.7"/></clipPath></defs>
        <g clip-path="url(#circle)" opacity=".75">
            <rect width="31" height="31" fill="#2b82e0"/>
            <circle cx="17" cy="17" r="5" fill="#e0822b"/>
        </g></svg>"##,
    )
    .expect("parse SVG with a clip and opacity group");
    let baseline = Canvas::new([31, 31]);
    svg.draw(&baseline, rect([0., 0., 31., 31.]), 1.).unwrap();
    let baseline = baseline.read_straight_rgba(Color::TRANSPARENT).unwrap();
    let raster = svg.rasterize([31, 31]).expect("resolve SVG raster");
    let pixels = raster.rgba8().unwrap();
    println!(
        "SVG coverage levels: old {}, new {}",
        coverage(&baseline).len(),
        coverage(&pixels).len()
    );
    assert!(coverage(&pixels).len() >= coverage(&baseline).len() + 8);
    assert_eq!(&pixels[..4], &[0, 0, 0, 0]);
    let center = (15 * 31 + 15) * 4;
    let center = &pixels[center..center + 4];
    assert!(center[0].abs_diff(224) <= 1 && center[1].abs_diff(130) <= 1);
    assert!(center[2].abs_diff(43) <= 1 && center[3].abs_diff(191) <= 1);
    let large = svg
        .rasterize([800, 500])
        .expect("resolve a larger SVG at 2×");
    let large = large.rgba8().unwrap();
    assert!(coverage(&large).len() > 12);

    // Pattern tiles share a frame budget. They should retain their original resolution.
    let mut patterned = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024"><defs>"#,
    );
    for i in 0..4 {
        patterned.push_str(&format!(r#"<pattern id="p{i}" patternUnits="userSpaceOnUse" width="1024" height="1024"><circle cx="512" cy="512" r="480" fill="red"/></pattern>"#));
    }
    patterned.push_str("</defs>");
    for i in 0..4 {
        patterned.push_str(&format!(
            r#"<rect width="1024" height="1024" opacity=".3" fill="url(#p{i})"/>"#
        ));
    }
    patterned.push_str("</svg>");
    let patterned = Svg::parse(patterned.as_bytes())
        .unwrap()
        .rasterize([1024, 1024])
        .unwrap();
    let patterned = patterned.rgba8().unwrap();
    assert_eq!(patterned[3], 0);
    assert!(patterned[(512 * 1024 + 512) * 4 + 3] > 100);

    let mut preview = Vec::new();
    for scale in [1.0, 1.25, 1.5, 2.0, 2.75, 3.0] {
        let render = || {
            let canvas = Canvas::new([280, 68]);
            canvas.transform(Affine2::from_scale(Vec2::splat(scale)));
            for (index, name) in [
                "view-reveal-symbolic",
                "audio-volume-high-symbolic",
                "video-camera-symbolic",
            ]
            .into_iter()
            .enumerate()
            {
                let x = 7.4 + index as f32 * 21.0;
                icons::draw(&canvas, name, rect([x, 2.7, x + 16., 18.7]), Color::WHITE).unwrap();
            }
            icons::draw_with_stylesheet(
                &canvas,
                "mic-symbolic",
                rect([70.4, 2.7, 86.4, 18.7]),
                Color::WHITE.with_alpha(0.75),
                Some("#outline, #bg { visibility: hidden } #fill { visibility: visible }"),
            )
            .unwrap();
            canvas
                .read_rgba(Color::TRANSPARENT)
                .expect("draw icon cache")
        };
        let first = render();
        assert_eq!(
            first,
            render(),
            "cache hits must match the first submission"
        );
        let levels = coverage(&first).len();
        println!("Icons at {scale}×: {levels} coverage levels");
        assert!(levels > 16);
        preview.extend(first.chunks_exact(4).flat_map(|pixel| {
            let background = (34 * (255 - u16::from(pixel[3])) / 255) as u8;
            [pixel[0], pixel[1], pixel[2]].map(|channel| channel.saturating_add(background))
        }));
    }
    if let Ok(path) = std::env::var("IKA_SVG_PROBE_PPM") {
        let mut ppm = b"P6\n280 408\n255\n".to_vec();
        ppm.extend(preview);
        std::fs::write(path, ppm).unwrap();
    }
}
