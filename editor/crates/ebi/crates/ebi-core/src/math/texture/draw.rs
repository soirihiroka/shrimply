//! Optional WebGPU baking; the host supplies the existing renderer, not a second painter.
use super::*;
use crate::cache::{WeakCache, weak_matches};
use crate::{Element, Font, Geometry};
use std::sync::{OnceLock, Weak};

pub type Rasterizer = fn(&Arc<Element>, [u32; 2], usize, &str) -> Result<Vec<u8>, String>;
pub struct Backend {
    pub rasterize: Rasterizer,
    pub font_epoch: fn() -> Option<String>,
}
static BACKEND: OnceLock<Backend> = OnceLock::new();

/// Install a default host service once. An explicitly installed host backend wins.
pub fn install(backend: Backend) {
    BACKEND.get_or_init(|| backend);
}
fn backend() -> Result<&'static Backend, String> {
    BACKEND.get().ok_or_else(|| {
        "Texture.draw requires the host WebGPU renderer. Enable Ebi's media feature or install a texture drawing backend".into()
    })
}
fn content(args: &Arguments) -> Result<&Arc<Element>, String> {
    Args::named(args, "Texture.draw")
        .element("content")
        .map_err(|_| {
            "Texture.draw content must be an Element such as Box, Text, Image, or Scene3D".into()
        })
}

struct Summary {
    nodes: usize,
    points: usize,
    layers: usize,
    family: bool,
    bytes: usize,
    media_work: usize,
}

fn inspect(root: &Element) -> Result<Summary, String> {
    let mut stack = vec![(root, 0usize, 0usize)];
    let (mut nodes, mut points, mut peak_layers, mut family, mut media_bytes, mut media_work) =
        (0usize, 0usize, 0usize, false, 0usize, 0usize);
    while let Some((el, depth, layers)) = stack.pop() {
        if depth >= crate::reactive::MAX_REACTIVE_DEPTH {
            return Err("Texture.draw content exceeds the element depth budget".into());
        }
        nodes = nodes
            .checked_add(1)
            .ok_or("Texture.draw model work overflow")?;
        let mut icon_layers = 0;
        let path_points = match el.geometry.as_ref() {
            Geometry::Text { outline, font, .. } => {
                family |= matches!(font, Font::Family(_));
                outline.len()
            }
            Geometry::Outline { outline, .. } => outline.len(),
            Geometry::Code { document, .. } => {
                family = true;
                document.text.len().saturating_mul(20)
            }
            Geometry::Media { asset, .. }
                if let crate::media::Source::Icon(icon) = asset.source() =>
            {
                let (pts, l) = icon.drawing_cost();
                icon_layers = l + 1;
                pts
            }
            Geometry::Media { asset, .. } => {
                if asset.kind == crate::media::Kind::Svg {
                    return Err("Texture.draw cannot bound SVG decoding memory; use a bitmap Image or native vector elements instead".into());
                }
                let pixels = checked_product(asset.width as usize, asset.height as usize)?;
                let bytes = match asset.source() {
                    crate::media::Source::Encoded(b) => {
                        ika::image::codecs::estimated_working_bytes(
                            [asset.width, asset.height],
                            b.len(),
                        )
                        .ok_or("Texture.draw image byte overflow")?
                    }
                    crate::media::Source::Texture(_) => checked_product(pixels, 4)?,
                    crate::media::Source::Shader(_) | crate::media::Source::Kernel(_) => {
                        return Err(
                            "Texture.draw requires shader textures with an explicit size".into(),
                        );
                    }
                    crate::media::Source::Icon(_) => unreachable!("bounded icon source"),
                    crate::media::Source::Video(_) => {
                        return Err("Video requires an Ebi timeline".into());
                    }
                    crate::media::Source::Inochi2D(_) => {
                        return Err("Inochi2D requires an Ebi timeline".into());
                    }
                    crate::media::Source::Asciinema(_) => {
                        return Err("Asciinema requires an Ebi timeline".into());
                    }
                };
                media_bytes = media_bytes
                    .checked_add(bytes)
                    .ok_or("Texture.draw image byte overflow")?;
                media_work = media_work
                    .checked_add(pixels)
                    .ok_or("Texture.draw image work overflow")?;
                0
            }
            Geometry::Box { .. }
                if let Some(crate::math::projection::Plot::Plane(plane)) =
                    el.layout.plot.as_deref() =>
            {
                plane.discs.as_ref().map_or(0, |d| d.points.len())
            }
            Geometry::Polygon { points: v } | Geometry::Polyline { points: v, .. } => v.len(),
            Geometry::Path { segments, .. } => crate::math::path::curve_count(segments),
            _ => 0,
        };
        points = points
            .checked_add(path_points)
            .ok_or("Texture.draw path work overflow")?;
        if nodes.saturating_add(points) > crate::reactive::MAX_REACTIVE_NODES {
            return Err("Texture.draw content exceeds the element/path work budget".into());
        }
        let spatial = usize::from(matches!(
            el.layout.plot.as_deref(),
            Some(crate::math::projection::Plot::Scene(_))
        )) * 16;
        let extra = spatial
            + icon_layers
            + usize::from(
                el.opacity != crate::Fraction::from(1) && el.geometry.children().is_some(),
            )
            + usize::from(el.reveal.progress < crate::Fraction::from(1));
        peak_layers = peak_layers.max(layers + extra);
        if let Some(children) = el.geometry.children() {
            if children.len()
                > crate::reactive::MAX_REACTIVE_NODES.saturating_sub(nodes + stack.len())
            {
                return Err("Texture.draw content exceeds the element budget".into());
            }
            stack.extend(children.iter().map(|c| (c, depth + 1, layers + extra)));
        }
    }
    Ok(Summary {
        nodes,
        points,
        layers: peak_layers,
        family,
        bytes: media_bytes,
        media_work,
    })
}

pub(super) fn cost(args: &Arguments) -> Result<Cost, String> {
    backend()?;
    let source = Args::named(args, "texture").texture("texture")?;
    let s = &proof(content(args)?)?.summary;
    let bytes = source.pixels().len();
    Ok(Cost {
        work: checked_product(bytes / 4, s.nodes.saturating_mul(3).saturating_add(2))?
            .checked_add(s.points.saturating_mul(4))
            .and_then(|w| w.checked_add(s.nodes.saturating_mul(64)))
            .and_then(|w| w.checked_add(s.media_work))
            .ok_or("Texture.draw work overflow")?,
        bytes: checked_product(bytes, 4usize.saturating_add(s.layers))?
            .checked_add(s.bytes)
            .ok_or("Texture.draw working bytes overflow")?,
        output_bytes: bytes,
    })
}

pub(super) fn execute(args: &Arguments, limits: Cost) -> Result<Value, String> {
    let source = Args::named(args, "texture").texture("texture")?;
    let element = content(args)?;
    let size = [source.width(), source.height()];
    let pixels = (backend()?.rasterize)(element, size, limits.work, &proof(element)?.key)?;
    let painted = Texture::new(size[0], size[1], pixels.into())?;
    publish(
        size,
        image::composite(source, &painted, [0, 0], panko::LayerBlendMode::Normal, 1.0).into_raw(),
    )
}

struct Proof {
    element: Weak<Element>,
    key: String,
    summary: Summary,
}

fn proof(element: &Arc<Element>) -> Result<Arc<Proof>, String> {
    static PROOFS: WeakCache<Proof> = WeakCache::new(1024 * 1024, 1024);
    PROOFS.get_or_try_insert(
        element,
        |p, el| weak_matches(&p.element, el),
        || {
            let mut summary = inspect(element)?;
            let (mut model_bytes, mut items) = (MAX_BYTES, crate::reactive::MAX_REACTIVE_NODES);
            crate::value_budget::charge(
                &Value::Element(element.clone()),
                &mut model_bytes,
                &mut items,
                crate::reactive::MAX_REACTIVE_DEPTH,
            )?;
            summary.bytes = summary
                .bytes
                .checked_add(MAX_BYTES - model_bytes)
                .ok_or("Texture.draw model byte overflow")?;
            let key = crate::digest_json(&crate::value_key::ValueKey(&Value::Element(
                element.clone(),
            )))
            .map_err(|e| format!("Texture.draw content proof: {e}"))?;
            let size = std::mem::size_of::<Proof>() + std::mem::size_of::<Element>() + key.len();
            Ok((
                Proof {
                    element: Arc::downgrade(element),
                    key,
                    summary,
                },
                size,
            ))
        },
    )
}

pub(super) fn key(args: &Arguments) -> Result<Option<String>, String> {
    let source = Args::named(args, "texture").texture("texture")?;
    let proof = proof(content(args)?)?;
    let epoch = if proof.summary.family {
        let Some(epoch) = (backend()?.font_epoch)() else {
            return Ok(None);
        };
        epoch
    } else {
        String::new()
    };
    crate::digest_json(&(Op::Draw, source.revision(), &proof.key, epoch))
        .map_err(|e| format!("Texture.draw cache proof: {e}"))
        .map(Some)
}
