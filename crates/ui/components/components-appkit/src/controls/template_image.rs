use ika::{draw, icons::IconDraw, svg::Svg};
use objc2_core_foundation::{CFMutableData, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGContext, CGDataConsumer, CGPDFContextBeginPage, CGPDFContextClose, CGPDFContextCreate,
    CGPDFContextEndPage,
};
use panko::{Color, Vec2};

pub(super) const EDGE: f32 = 16.0;
const DETAIL_SCALE: f32 = 4.0;

pub(super) fn encode(name: &str, source: &str) -> Result<Vec<u8>, String> {
    let detail = EDGE * DETAIL_SCALE;
    let size = [detail as u32; 2];
    let bounds = draw::rect([0., 0., detail, detail]);
    if let Ok(commands) = ika::icons::draw_commands(name, bounds, Color::BLACK, size) {
        pdf(&commands)
    } else {
        let pixels = Svg::parse(source.as_bytes())?.rasterize(size)?.rgba8()?;
        ika::image::encode_png(size[0], size[1], &pixels)
    }
}

fn pdf(commands: &[IconDraw]) -> Result<Vec<u8>, String> {
    let bytes = CFMutableData::new(None, 0).ok_or("allocate macOS icon PDF")?;
    let consumer =
        CGDataConsumer::with_cf_data(Some(&bytes)).ok_or("create macOS icon consumer")?;
    let edge = f64::from(EDGE);
    let bounds = CGRect::new(CGPoint::new(0., 0.), CGSize::new(edge, edge));
    // `bounds` lives throughout context creation, and no metadata is passed.
    let context = unsafe { CGPDFContextCreate(Some(&consumer), &bounds, None) }
        .ok_or("create macOS icon PDF")?;
    let context = Some(&*context);
    // The document already specifies the page size and needs no page dictionary.
    unsafe { CGPDFContextBeginPage(context, None) };
    CGContext::translate_ctm(context, 0., edge);
    let scale = f64::from(DETAIL_SCALE.recip());
    CGContext::scale_ctm(context, scale, -scale);
    draw_pdf(context, commands);
    CGPDFContextEndPage(context);
    CGPDFContextClose(context);
    let length = usize::try_from(bytes.length()).map_err(|_| "invalid macOS icon PDF length")?;
    if length == 0 {
        return Err("empty macOS icon PDF".into());
    }
    // The closed context will no longer mutate the retained CFData buffer.
    Ok(unsafe { std::slice::from_raw_parts(bytes.byte_ptr(), length) }.to_vec())
}

fn draw_pdf(context: Option<&CGContext>, commands: &[IconDraw]) {
    for command in commands {
        match command {
            IconDraw::Path(geometry) => {
                CGContext::set_rgb_fill_color(context, 0., 0., 0., f64::from(geometry.opacity));
                for indices in geometry.mesh.indices.as_chunks::<3>().0 {
                    for (vertex, &index) in indices.iter().enumerate() {
                        let [x, y] = geometry
                            .transform
                            .transform_point2(Vec2::from(geometry.mesh.vertices[index as usize]))
                            .to_array()
                            .map(f64::from);
                        if vertex == 0 {
                            CGContext::move_to_point(context, x, y);
                        } else {
                            CGContext::add_line_to_point(context, x, y);
                        }
                    }
                    CGContext::close_path(context);
                }
                // Fill all triangles as one path so shared edges do not acquire alpha seams.
                CGContext::fill_path(context);
            }
            IconDraw::Group {
                commands, opacity, ..
            } if *opacity < 1. => {
                CGContext::save_g_state(context);
                CGContext::set_alpha(context, f64::from(*opacity));
                // No auxiliary dictionary is passed.
                unsafe { CGContext::begin_transparency_layer(context, None) };
                draw_pdf(context, commands);
                CGContext::end_transparency_layer(context);
                CGContext::restore_g_state(context);
            }
            IconDraw::Group { commands, .. } => draw_pdf(context, commands),
        }
    }
}
