use cached::{Cached, stores::LruCache};
use std::{borrow::Cow, cell::RefCell};

use skia_safe::{Canvas, Picture, PictureRecorder, svg};

use super::{Color, Rect};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Icon(pub &'static str);

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct IconCacheKey {
    name: &'static str,
    color: Option<Color<u8>>,
    width: u32,
    height: u32,
}

const MAX_ICON_CACHE_ENTRIES: usize = 256;
thread_local! {
    static ICONS: RefCell<(u64,LruCache<IconCacheKey,Option<Picture>>)> = RefCell::new((0,
        LruCache::builder().max_size(MAX_ICON_CACHE_ENTRIES).build().expect("valid icon cache size")));
}

pub fn draw(canvas: &Canvas, icon: Icon, bounds: Rect, color: Color) {
    draw_icon(
        canvas,
        icon,
        bounds,
        Some(Color::from_srgba(color.to_array())),
    );
}

/// Draw the original vector artwork for platforms that recolor templates themselves.
pub fn draw_template(canvas: &Canvas, icon: Icon, bounds: Rect) {
    draw_icon(canvas, icon, bounds, None);
}

fn draw_icon(canvas: &Canvas, icon: Icon, bounds: Rect, color: Option<Color<u8>>) {
    if !bounds.width().is_finite()
        || !bounds.height().is_finite()
        || bounds.width() <= 0.0
        || bounds.height() <= 0.0
    {
        return;
    }

    let key = IconCacheKey {
        name: icon.0,
        color,
        width: bounds.width().to_bits(),
        height: bounds.height().to_bits(),
    };

    ICONS.with(|icons| {
        let mut icons = icons.borrow_mut();
        let generation = crate::skia_font::font_generation();
        if icons.0 != generation {
            icons.1.cache_clear();
            icons.0 = generation;
        }
        let Some(picture) = icons.1.cache_get_or_set_with(key, || {
            let source = match key.color {
                Some(color) => ika::icons::tinted_svg(icon.0, color.into()).map(Cow::Owned),
                None => ika::icons::svg(icon.0).map(Cow::Borrowed),
            }
            .unwrap_or_else(|| panic!("unknown symbolic icon: {}", icon.0));
            let dom = match svg::Dom::from_str(&source, crate::skia_font::font_manager()) {
                Ok(dom) => dom,
                Err(error) => {
                    eprintln!("could not load bundled icon {}: {error:?}", icon.0);
                    return None;
                }
            };
            let mut root = dom.root();
            root.set_width(svg::Length::new(bounds.width(), svg::LengthUnit::PX));
            root.set_height(svg::Length::new(bounds.height(), svg::LengthUnit::PX));
            let picture_bounds = skia_safe::Rect::from_wh(bounds.width(), bounds.height());
            let mut recorder = PictureRecorder::new();
            dom.render(recorder.begin_recording(picture_bounds, false));
            Some(
                recorder
                    .finish_recording_as_picture(Some(&picture_bounds))
                    .expect("icon recording must contain a canvas"),
            )
        }) else {
            return;
        };

        canvas.save();
        canvas.translate((bounds.left(), bounds.top()));
        canvas.draw_picture(picture, None, None);
        canvas.restore();
    });
}
