#![cfg(feature = "system")]

#[path = "support/registered.rs"]
mod font_file;
use ika_fonts::{Font, portable::shaping};

#[test]
fn editor_layout_and_headless_shapes_share_the_exact_outline_artifact() {
    use std::sync::Arc;
    let font = Font::Asset(Arc::new(font_file::bytes()));
    let options = shaping::Options::new(24.);
    let shape = shaping::shape(&font, "Shared AV ffi", &options).unwrap();
    let repeated = shaping::shape(&font, "Shared AV ffi", &options).unwrap();
    assert!(Arc::ptr_eq(&shape, &repeated));
    let worker_font = font.clone();
    let shared = std::thread::spawn(move || {
        shaping::shape(&worker_font, "Shared AV ffi", &shaping::Options::new(24.)).unwrap()
    })
    .join()
    .unwrap();
    assert!(
        Arc::ptr_eq(&shape, &shared),
        "immutable glyphs cross render-thread boundaries without copying layout objects"
    );
    assert!(shape.advance > 0.);
    assert_eq!(shape.missing_glyphs, 0);
    assert!(!shape.color_glyphs);
    assert_eq!(shape.origin[0], 0.);
    assert!(shape.origin[1] < 0.);
    let mut bold = options.clone();
    bold.weight = 700;
    let styled = shaping::shape(&font, "Shared AV ffi", &bold).unwrap();
    assert!(!Arc::ptr_eq(&shape, &styled));
    let mut tracked = options.clone();
    tracked.tracking = 2.;
    let tracked = shaping::shape(&font, "Shared AV ffi", &tracked).unwrap();
    assert!(tracked.advance > shape.advance);
}

#[test]
fn portable_shaping_validates_resources_and_retains_intrinsic_empty_width() {
    let font = Font::default();
    let options = shaping::Options::new(18.);
    let shape = shaping::shape(&font, "", &options).unwrap();
    assert_eq!(shape.advance, 0.);
    assert_eq!(shape.bounds[0], shape.bounds[2]);
    assert!(
        shape
            .outline
            .iter()
            .all(|segment| matches!(segment, ika_fonts::TextSegment::Move(_))),
        "empty text must not produce drawn contours"
    );
    assert!(shaping::shape(&font, "x", &shaping::Options::new(0.)).is_err());
    let mut invalid = options.clone();
    invalid.line_spacing = f64::MAX;
    assert!(shaping::shape(&font, "x", &invalid).is_err());
    assert!(shaping::shape(&font, &"x".repeat(shaping::MAX_TEXT_BYTES + 1), &options).is_err());
}

#[test]
fn cached_asset_shapes_cannot_hide_copy_on_write_resource_changes() {
    use std::sync::Arc;
    let mut font = Font::Asset(Arc::new(font_file::bytes()));
    let options = shaping::Options::new(18.);
    let original = shaping::shape(&font, "Asset identity", &options).unwrap();
    let Font::Asset(bytes) = &mut font else {
        unreachable!()
    };
    Arc::make_mut(bytes).clear();
    assert!(
        shaping::shape(&font, "Asset identity", &options).is_err(),
        "mutated bytes must not reuse the old outline by allocation address"
    );
    assert!(!original.outline.is_empty());
}

#[test]
fn shaping_new_text_does_not_invalidate_the_font_environment() {
    let font = Font::default();
    let options = shaping::Options::new(24.);
    shaping::shape(&font, "Warm the system family", &options).unwrap();
    let epoch = ika_fonts::system_font_epoch();
    for index in 0..100 {
        shaping::shape(&font, &format!("new text {index}"), &options).unwrap();
        assert_eq!(
            ika_fonts::system_font_epoch(),
            epoch,
            "glyph/layout cache misses must not trigger full execution-state invalidation"
        );
    }
}

#[test]
fn application_fonts_are_atomic_and_reach_already_running_render_threads() {
    let asset = font_file::path();
    let (ready, wait_ready) = std::sync::mpsc::channel();
    let (resume, wait_resume) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let before = ika_fonts::system_font_epoch();
        let _ = shaping::paragraph(
            &Font::default(),
            "Shared fonts",
            &shaping::Options::new(24.),
        )
        .unwrap();
        ready.send(before.revision).unwrap();
        wait_resume.recv().unwrap();
        let after = ika_fonts::system_font_epoch();
        assert!(after.revision > before.revision);
        let _ = shaping::paragraph(
            &Font::default(),
            "Shared fonts",
            &shaping::Options::new(24.),
        )
        .unwrap();
        after.revision
    });
    let revision = wait_ready.recv().unwrap();
    assert!(
        ika_fonts::register_application_fonts([asset, &asset.with_extension("missing.ttf")])
            .is_err()
    );
    assert_eq!(ika_fonts::system_font_epoch().revision, revision);
    let invalid = std::env::temp_dir().join("shrimply-invalid-font-test.ttf");
    std::fs::write(&invalid, b"not a font").unwrap();
    let err = ika_fonts::register_application_fonts([asset, invalid.as_path()]);
    let _ = std::fs::remove_file(&invalid);
    assert!(err.is_err());
    assert_eq!(ika_fonts::system_font_epoch().revision, revision);
    ika_fonts::register_application_font(asset).unwrap();
    let registered = ika_fonts::system_font_epoch();
    ika_fonts::register_application_font(asset).unwrap();
    assert_eq!(ika_fonts::system_font_epoch(), registered);
    resume.send(()).unwrap();
    assert_eq!(worker.join().unwrap(), registered.revision);
}
