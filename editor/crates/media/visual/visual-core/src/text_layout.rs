use ika::draw::{self, Path};
use ika_fonts::FontEpoch;
use shrimply_project_document::project::{
    FontFamily, TextDirection, TextFontStyle, TextHorizontalAlign, TextItem, VerticalAlign,
};
use shrimply_resource_pipeline::cache::Cache;
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::ColorGlyphImage;
#[cfg(not(target_arch = "wasm32"))]
use native::{build, epoch};

#[cfg(target_arch = "wasm32")]
mod portable;
#[cfg(target_arch = "wasm32")]
use ika_fonts::portable::epoch;
#[cfg(target_arch = "wasm32")]
use portable::build;

pub fn anchor(
    size: panko::Vec2,
    h_align: TextHorizontalAlign,
    v_align: VerticalAlign,
) -> panko::Vec2 {
    panko::Vec2::new(
        match h_align {
            TextHorizontalAlign::Left => 0.0,
            TextHorizontalAlign::Center | TextHorizontalAlign::Fill => size.x * 0.5,
            TextHorizontalAlign::Right => size.x,
        },
        match v_align {
            VerticalAlign::Top => 0.0,
            VerticalAlign::Middle => size.y * 0.5,
            VerticalAlign::Bottom => size.y,
        },
    )
}

static NEXT_LAYOUT: AtomicU64 = AtomicU64::new(1);

pub struct TextLayout {
    pub(crate) revision: u64,
    pub path: Path,
    pub subpaths: Vec<Path>,
    pub word_subpaths: Vec<Path>,
    pub mask_units: Vec<Path>,
    #[cfg(not(target_arch = "wasm32"))]
    color_glyphs: Option<native::ColorGlyphLayout>,
    pub size: panko::Vec2,
}

const MAX_LAYOUT_CACHE_ENTRIES: usize = 1024;
const MAX_LAYOUT_CACHE_BYTES: usize = 64 * 1024 * 1024;

thread_local! {
    static LAYOUTS: RefCell<Cache<Key, TextLayout, Rc<TextLayout>>> = RefCell::new(
        Cache::new(MAX_LAYOUT_CACHE_BYTES, MAX_LAYOUT_CACHE_ENTRIES),
    );
}

pub fn layout(
    text: &TextItem,
    content: &str,
    font_size: f32,
    font_weight: f32,
    tracking: f32,
    line_height: f32,
    time: shrimply_project_document::project::Time,
) -> Rc<TextLayout> {
    let mut key = Key {
        font_epoch: epoch(),
        text: content.into(),
        h_align: text.h_align.value_at(time),
        v_align: text.v_align.value_at(time),
        direction: text.direction.value_at(time),
        font_families: text.font_families.clone().into(),
        font_style: text.font_style.value_at(time),
        font_variations: normalized_variations(text).into(),
        font_size: font_size.to_bits(),
        font_weight: font_weight.round().clamp(1.0, 1000.0) as i32,
        tracking: tracking.to_bits(),
        line_height: line_height.to_bits(),
    };
    if let Some(layout) = LAYOUTS.with(|layouts| layouts.borrow_mut().get(&key)) {
        return layout;
    }

    let layout = Rc::new(build(&key));
    key.font_epoch = epoch();
    LAYOUTS.with(|layouts| {
        let paths_bytes = |paths: &[Path]| paths.iter().map(path_bytes).sum::<usize>();
        let bytes = std::mem::size_of::<TextLayout>()
            + 2 * std::mem::size_of::<Key>()
            + std::mem::size_of_val(key.font_variations.as_ref())
            + std::mem::size_of_val(key.font_families.as_ref())
            + key
                .font_families
                .iter()
                .map(|family| family.name().len())
                .sum::<usize>()
            + key.text.len()
            + path_bytes(&layout.path)
            + paths_bytes(&layout.subpaths)
            + paths_bytes(&layout.word_subpaths)
            + paths_bytes(&layout.mask_units);
        layouts.borrow_mut().insert(key, Rc::clone(&layout), bytes);
    });
    layout
}

#[derive(Clone, Eq, Hash, PartialEq)]
struct Key {
    font_epoch: FontEpoch,
    text: Arc<str>,
    h_align: TextHorizontalAlign,
    v_align: VerticalAlign,
    direction: TextDirection,
    font_families: Arc<[FontFamily]>,
    font_style: TextFontStyle,
    font_variations: Arc<[([u8; 4], u32)]>,
    font_size: u32,
    font_weight: i32,
    tracking: u32,
    line_height: u32,
}

fn path_bytes(path: &Path) -> usize {
    // An event carries up to two control points and one endpoint.
    path.iter().count() * (3 * std::mem::size_of::<draw::Point>() + 1)
}

fn normalized_variations(text: &TextItem) -> Vec<([u8; 4], u32)> {
    let mut variations = text
        .font_variations
        .iter()
        .filter_map(|v| {
            let tag: [u8; 4] = v.axis.as_bytes().try_into().ok()?;
            (v.value.is_finite()
                && tag.iter().all(u8::is_ascii_graphic)
                && &tag != b"wght"
                && &tag != b"ital")
                .then_some((tag, v.value.to_bits()))
        })
        .collect::<Vec<_>>();
    variations.sort_unstable_by_key(|&(tag, _)| tag);
    variations.dedup_by_key(|&mut (tag, _)| tag);
    variations
}
