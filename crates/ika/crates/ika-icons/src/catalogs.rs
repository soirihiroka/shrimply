use flate2::read::GzDecoder;
use std::{io::Read, ops::Range, sync::OnceLock};

struct Catalog {
    text: String,
    rows: Vec<Range<usize>>,
}

impl Catalog {
    fn decode(bytes: &[u8]) -> Self {
        let mut text = String::new();
        GzDecoder::new(bytes)
            .read_to_string(&mut text)
            .expect("bundled SVG catalog must decode");
        let mut offset = 0;
        let rows = text
            .lines()
            .map(|line| {
                let row = offset..offset + line.len();
                offset = row.end + 1;
                row
            })
            .collect();
        Self { text, rows }
    }

    fn svg(&self, name: &str, variant: &str) -> Option<&str> {
        let row = |range: &Range<usize>| {
            let (variant, entry) = self.text[range.clone()]
                .split_once('\t')
                .expect("icon variant");
            let (name, svg) = entry.split_once('\t').expect("icon name");
            ((variant, name), svg)
        };
        let index = self
            .rows
            .binary_search_by(|range| row(range).0.cmp(&(variant, name)))
            .ok()?;
        Some(row(&self.rows[index]).1)
    }
}

pub fn fluent_svg(name: &str, variant: &str) -> Option<&'static str> {
    static FLUENT: OnceLock<Catalog> = OnceLock::new();
    FLUENT
        .get_or_init(|| Catalog::decode(include_bytes!("../catalogs/fluent.tsv.gz")))
        .svg(name, variant)
}

pub fn material_svg(name: &str, variant: &str) -> Option<&'static str> {
    static MATERIAL: OnceLock<Catalog> = OnceLock::new();
    MATERIAL
        .get_or_init(|| Catalog::decode(include_bytes!("../catalogs/material.tsv.gz")))
        .svg(name, variant)
}
