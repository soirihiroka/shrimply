use hayro::{
    RenderCache,
    hayro_interpret::util::TransformExt,
    hayro_syntax::Pdf,
    vello_cpu::{
        Pixmap, RasterizerSettings, RenderContext, TargetInit, color::palette::css::WHITE,
        peniko::ImageAlphaType,
    },
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PageSize {
    pub width: u32,
    pub height: u32,
}

pub struct RenderedPage {
    pub size: PageSize,
    pub rgba: Vec<u8>,
}

pub fn page_sizes(bytes: Vec<u8>) -> Result<Vec<PageSize>, String> {
    let document = document(bytes)?;
    document
        .pages()
        .iter()
        .map(|page| page_size(page.render_dimensions()))
        .collect()
}

pub fn render_page(bytes: Vec<u8>, page_index: u32) -> Result<RenderedPage, String> {
    let document = document(bytes)?;
    let page = document
        .pages()
        .get(page_index as usize)
        .ok_or_else(|| format!("PDF page {} does not exist", page_index.saturating_add(1)))?;
    let size = page_size(page.render_dimensions())?;
    // Keep fractional page edges at unit scale. Hayro's convenience renderer truncates them.
    let mut context = RenderContext::new(size.width as u16, size.height as u16);
    hayro::render_into(
        page,
        &RenderCache::new(),
        &Default::default(),
        &Default::default(),
        &mut context,
        page.initial_transform(true).to_kurbo(),
    );
    context.flush();
    let mut pixels = Pixmap::new(context.width(), context.height());
    context.render_with(
        &mut pixels,
        &mut Default::default(),
        RasterizerSettings {
            target_init: TargetInit::Clear(WHITE),
            ..Default::default()
        },
    );
    Ok(RenderedPage {
        size,
        rgba: pixels.take_rgba8(ImageAlphaType::AlphaPremultiplied),
    })
}

fn document(bytes: Vec<u8>) -> Result<Pdf, String> {
    let document = Pdf::new(bytes).map_err(|error| format!("could not open PDF: {error:?}"))?;
    if document.pages().is_empty() {
        return Err("PDF contains no pages".into());
    }
    Ok(document)
}

fn page_size((width, height): (f32, f32)) -> Result<PageSize, String> {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Err("PDF page has invalid dimensions".to_string());
    }
    if width.ceil() > f32::from(u16::MAX)
        || height.ceil() > f32::from(u16::MAX)
        || width.ceil() * height.ceil() > (i32::MAX / 4) as f32
    {
        return Err("PDF page dimensions are too large".to_string());
    }
    Ok(PageSize {
        width: width.ceil() as u32,
        height: height.ceil() as u32,
    })
}
