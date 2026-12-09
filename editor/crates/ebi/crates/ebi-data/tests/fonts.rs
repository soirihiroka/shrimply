#[path = "../../../../../../core/crates/ika/crates/ika-fonts/tests/support/fixture.rs"]
mod font_fixture;
use ebi_core::{Font, Fraction};
use std::sync::Arc;
#[test]
fn shaped_font_bounds_round_outward() {
    let font = Font::Asset(Arc::new(font_fixture::bytes()));
    let shaped =
        ebi_data::font::cached_shape(&font, "One shared font pipeline", 24.into(), false, false)
            .unwrap();
    let bounds = ebi_data::font::bounds(&shaped);
    assert_eq!(
        bounds.min.values,
        [shaped.bounds[0].floor(), shaped.bounds[1].floor()]
    );
    assert_eq!(
        bounds.max.values,
        [shaped.bounds[2].ceil(), shaped.bounds[3].ceil()]
    );
}

#[test]
fn cached_outlines_share_immutable_runs_for_identical_inputs_and_separate_style_changes() {
    let font = Font::Asset(Arc::new(font_fixture::bytes()));
    let first =
        ebi_data::font::cached_shape(&font, "cached label", 18.into(), false, false).unwrap();
    let same =
        ebi_data::font::cached_shape(&font, "cached label", 18.into(), false, false).unwrap();
    assert!(Arc::ptr_eq(&first, &same));
    assert!(Arc::ptr_eq(&first.outline, &same.outline));
    let larger =
        ebi_data::font::cached_shape(&font, "cached label", 24.into(), false, false).unwrap();
    assert!(!Arc::ptr_eq(&first, &larger));
    assert!(larger.bounds[2] > first.bounds[2]);
    let renamed = Font::Asset(Arc::new(font_fixture::bytes()));
    let separate_asset =
        ebi_data::font::cached_shape(&renamed, "cached label", 18.into(), false, false).unwrap();
    assert_eq!(first.outline, separate_asset.outline);
    let family = Font::family("sans-serif", "sans-serif").unwrap();
    let epoch = ebi_data::font::system_font_epoch();
    let family_first =
        ebi_data::font::cached_shape(&family, "native family", 18.into(), false, false).unwrap();
    let family_again = ebi_data::font::cached_shape(
        &Font::family("sans-serif", "sans-serif").unwrap(),
        "native family",
        18.into(),
        false,
        false,
    )
    .unwrap();
    if ebi_data::font::system_font_epoch() == epoch {
        assert!(Arc::ptr_eq(&family_first, &family_again));
    }
}
#[test]
fn shaping_bounds_cover_outlines_and_missing_glyphs_fail() {
    let (bounds, path) = ebi_data::font::shape(
        &Font::Asset(Arc::new(font_fixture::bytes())),
        "AV ffi السلام",
        Fraction::from(24),
    )
    .unwrap();
    assert!(!path.is_empty());
    assert!(bounds.max.values[0] > bounds.min.values[0]);
    let error = ebi_data::font::shape(
        &Font::Asset(Arc::new(font_fixture::bytes())),
        "中",
        Fraction::from(24),
    )
    .unwrap_err();
    assert!(error.contains("missing glyph"), "{error}");
    // The explicit font deliberately omits Ω even when the system can draw it.
    let error = ebi_data::font::shape(
        &Font::Asset(Arc::new(font_fixture::bytes())),
        "Ω",
        Fraction::from(24),
    )
    .unwrap_err();
    assert!(error.contains("missing glyph"), "{error}");
    let font = Font::Asset(Arc::new(font_fixture::bytes()));
    assert_eq!(
        ebi_data::font::shape(&font, "a\tb", Fraction::from(24)).unwrap(),
        ebi_data::font::shape(&font, "a       b", Fraction::from(24)).unwrap()
    );
    assert!(ebi_data::font::validate(b"broken font").is_err());
}

#[test]
fn missing_preferred_family_uses_the_explicit_native_fallback() {
    let fallback = Font::family("sans-serif", "sans-serif").unwrap();
    let missing = Font::family("Ebi Missing Family 9f8075b4", "sans-serif").unwrap();
    let direct = ebi_data::font::shape(&fallback, "Stack & Queue 123", 24.into()).unwrap();
    let resolved = ebi_data::font::shape(&missing, "Stack & Queue 123", 24.into()).unwrap();
    assert_eq!(direct, resolved);
    assert!(!resolved.1.is_empty());
    assert!(ebi_data::font::system_font_epoch().is_some());
}

#[test]
fn font_family_descriptors_reject_ambiguous_or_unsafe_names() {
    for (family, fallback) in [
        ("", "sans-serif"),
        ("sans-serif", ""),
        ("Arial,", "sans-serif"),
        ("\"Arial", "sans-serif"),
        ("Arial\0", "serif"),
    ] {
        assert!(
            Font::family(family, fallback).is_err(),
            "{family:?}/{fallback:?}"
        );
    }
    let forged = Font::Family(vec!["broken\0font".into()].into());
    let error = ebi_data::font::shape(&forged, "hello", 24.into()).unwrap_err();
    assert!(error.contains("control characters"), "{error}");
}

#[test]
fn css_family_lists_preserve_order_and_normalize_quotes_and_duplicates() {
    let font = Font::family(" 'Google Sans', Arial, sans-serif ", "SANS-SERIF").unwrap();
    assert_eq!(
        font,
        Font::Family(vec!["Google Sans".into(), "Arial".into(), "sans-serif".into()].into())
    );
}

#[test]
#[ignore = "measured by make font-bench"]
fn native_family_shaping_benchmark() {
    let font = Font::family("Ebi Missing Preferred", "sans-serif").unwrap();
    let start = std::time::Instant::now();
    let mut segments = 0;
    const LABELS: usize = 100;
    for index in 0..LABELS {
        segments += ebi_data::font::shape(&font, &format!("Stack & Queue {index}"), 24.into())
            .unwrap()
            .1
            .len();
    }
    eprintln!(
        "family labels={LABELS} elapsed_us={} segments={segments}",
        start.elapsed().as_micros()
    );
    assert!(segments > 0);
}
