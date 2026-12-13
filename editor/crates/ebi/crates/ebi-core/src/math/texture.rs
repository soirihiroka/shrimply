//! Canonical immutable raster operations shared by preparation and retained signals.
mod cache;
pub mod draw;
mod edit;
mod image;
mod pixels;
mod raster;
pub mod shader;
use crate::args::Args;
use crate::code::values::NativeCost as Cost;
use crate::{Type, Unit, Value, math};
pub use cache::{CacheStats, cache_stats};
pub use pixels::{MAX_TEXTURE_DIMENSION, Texture, texture_bytes};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
pub const MAX_BYTES: usize = crate::reactive::MAX_REACTIVE_BYTES;
pub const MAX_WORK: usize = 64 * 1024 * 1024;
type Arguments = imbl::OrdMap<String, Value>;
type Signature = Vec<(&'static str, Type, bool)>;

macro_rules! texture_ops {
    ($( $variant:ident => ($name:literal, $doc:literal) ),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
        pub enum Op { $( $variant ),+ }
        impl Op {
            pub const ALL: [Self; [$(stringify!($variant)),+].len()] = [$(Self::$variant),+];
            pub const fn declaration(self) -> (&'static str, &'static str) {
                match self { $( Self::$variant => ($name, $doc) ),+ }
            }
            pub const fn name(self) -> &'static str { self.declaration().0 }
            pub const fn documentation(self) -> &'static str { self.declaration().1 }
            pub fn from_name(name: &str) -> Option<Self> {
                match name { $( $name => Some(Self::$variant), )+ _ => None }
            }
        }
    };
}

texture_ops! {
    Texture => ("Texture", "Build a texture from pixels or a solid fill."),
    Size => ("Texture.size", "Return the texture dimensions in pixels."),
    Pixel => ("Texture.pixel", "Read the color at a pixel coordinate."),
    Sample => ("Texture.sample", "Sample linear RGBA channels bilinearly at normalized coordinates."),
    Crop => ("Texture.crop", "Copy a rectangular region of the texture into a new texture."),
    Resize => ("Texture.resize", "Resample the texture to the requested pixel dimensions using a filter."),
    Flip => ("Texture.flip", "Mirror the texture along the requested axes."),
    Rotate => ("Texture.rotate", "Rotate the texture with optional expansion, sampling filter, and edge fill."),
    Pad => ("Texture.pad", "Place the texture on a canvas of a new size with a background fill."),
    Tile => ("Texture.tile", "Repeat the texture to cover the requested size."),
    Blur => ("Texture.blur", "Blur the image using the supplied radius."),
    Sharpen => ("Texture.sharpen", "Sharpen details with a radius, amount, and threshold."),
    Grayscale => ("Texture.grayscale", "Convert the color channels to grayscale."),
    Invert => ("Texture.invert", "Invert the texture's colors."),
    Brightness => ("Texture.brightness", "Adjust brightness by a factor."),
    Contrast => ("Texture.contrast", "Adjust pixel contrast by a factor."),
    Saturation => ("Texture.saturation", "Scale pixel color saturation."),
    Hue => ("Texture.hue", "Rotate the hues of texture pixels by an angle."),
    Blend => ("Texture.blend", "Interpolate the texture with another texture in the selected color space."),
    Composite => ("Texture.composite", "Composite an overlay at a position using a blend mode and opacity."),
    Mask => ("Texture.mask", "Mask the texture using a channel from another texture."),
    WithAlpha => ("Texture.with_alpha", "Set the texture's alpha using a constant or a channel from another texture."),
    Cutout => ("Texture.cutout", "Turn alpha into a hard mask using a threshold."),
    Draw => ("Texture.draw", "Render scene element content over the texture."),
    Shader => ("ShaderTexture", "Run an Ebi shader from ShaderContext to Color on the GPU. Omit size to use the displaying Image’s pixel dimensions."),
}

impl Op {
    pub fn signature(self) -> (Signature, Type) {
        let mut args = if matches!(self, Self::Texture | Self::Shader) {
            vec![]
        } else {
            vec![("texture", Type::Texture, true)]
        };
        let space = || Type::string_choices(math::color::MixSpace::ALL.map(|space| space.name()));
        let channels = || Type::string_choices(image::MASK_CHANNELS);
        args.extend(match self {
            Self::Shader => vec![
                ("size", pair_type(), false),
                ("wgsl", Type::String, true),
                ("dpi", Type::number(), true),
                ("work", Type::number(), true),
                ("inputs", Type::Unknown, false),
            ],
            Self::Texture => vec![
                ("size", pair_type(), true),
                ("pixels", Type::list(Type::Color), false),
                ("fill", Type::Color, false),
            ],
            Self::Size | Self::Grayscale | Self::Invert => vec![],
            Self::Pixel => vec![("at", pair_type(), true)],
            Self::Sample => vec![("uv", pair_type(), true), ("repeat_x", Type::Bool, false)],
            Self::Crop => vec![("min", pair_type(), true), ("size", pair_type(), true)],
            Self::Resize => vec![
                ("size", pair_type(), true),
                ("filter", Type::string_choices(image::FILTERS.map(|(n, _)| n)), false),
            ],
            Self::Flip => vec![("axes", Type::string_choices(image::FLIP_AXES), false)],
            Self::Rotate => vec![
                ("angle", Type::angle(), false),
                ("expand", Type::Bool, false),
                ("filter", Type::string_choices(["nearest", "triangle"]), false),
                ("fill", Type::Color, false),
            ],
            Self::Pad => vec![
                ("size", pair_type(), true),
                ("at", pair_type(), false),
                ("fill", Type::Color, false),
            ],
            Self::Tile => vec![("size", pair_type(), true)],
            Self::Blur => vec![("radius", Type::number(), false)],
            Self::Sharpen => vec![
                ("radius", Type::number(), false),
                ("amount", Type::number(), false),
                ("threshold", Type::number(), false),
            ],
            Self::Brightness | Self::Contrast | Self::Saturation => {
                vec![("factor", Type::number(), false)]
            }
            Self::Hue => vec![("angle", Type::angle(), true)],
            Self::Blend => vec![
                ("other", Type::Texture, true),
                ("amount", Type::number(), false),
                ("space", space(), false),
            ],
            Self::Composite => vec![
                ("over", Type::Texture, true),
                ("at", pair_type(), false),
                (
                    "mode",
                    Type::string_choices(panko::LayerBlendMode::ALL.iter().map(|mode| {
                        serde_json::to_value(mode)
                            .expect("registered layer blend mode")
                            .as_str()
                            .expect("layer blend mode has a string representation")
                            .to_owned()
                    })),
                    false,
                ),
                ("opacity", Type::number(), false),
            ],
            Self::Mask => vec![("mask", Type::Texture, true), ("channel", channels(), false)],
            Self::WithAlpha => vec![
                ("alpha", Type::union_of([Type::Texture, Type::number()]), true),
                ("channel", channels(), false),
            ],
            Self::Cutout => vec![("threshold", Type::number(), false)],
            Self::Draw => vec![("content", Type::Element, true)],
        });
        (
            args,
            match self {
                Self::Size => pair_type(),
                Self::Pixel => Type::Color,
                Self::Sample => Type::vec(Type::number(), 4),
                _ => Type::Texture,
            },
        )
    }
    pub fn check(
        self,
        args: &std::collections::BTreeMap<String, Type>,
        result: Type,
    ) -> Result<Type, String> {
        if self == Self::Texture {
            raster::check(args)?;
        } else if self == Self::Shader {
            return Ok(shader::output_type(args.contains_key("size")));
        }
        Ok(result)
    }
    pub fn execute(self, args: &Arguments) -> Result<Value, String> {
        self.evaluate(args, |_| Ok(()))
    }
    pub fn evaluate(
        self,
        args: &Arguments,
        mut reserve: impl FnMut(Cost) -> Result<(), String>,
    ) -> Result<Value, String> {
        if self == Self::Shader && !args.contains_key("size") {
            let kernel = shader::kernel(args)?;
            reserve(Cost {
                work: 0,
                bytes: kernel.bytes(),
                output_bytes: 0,
            })?;
            return Ok(Value::Shader(Arc::new(kernel)));
        }
        let key = if self == Self::Draw {
            draw::key(args)?
        } else {
            self.cached().then(|| cache::key(self, args)).transpose()?
        };
        if let Some(key) = &key
            && let Some(texture) = cache::get(key)
        {
            reserve(Cost {
                work: 0,
                bytes: 0,
                output_bytes: texture.retained_bytes(),
            })?;
            return Ok(Value::Texture(texture));
        }
        let mut prepared = None;
        let cost = match self {
            Self::Texture => raster::cost(args)?,
            Self::Draw => draw::cost(args)?,
            Self::Shader => shader::cost(args)?,
            _ => {
                let (cost, edit) = edit::prepare(self, args)?;
                prepared = Some(edit);
                cost
            }
        };
        if cost.bytes.max(cost.output_bytes) > MAX_BYTES {
            return Err(format!(
                "{} requires {} temporary bytes, exceeding the texture byte budget {MAX_BYTES}",
                self.name(),
                cost.bytes
            ));
        }
        if cost.work > MAX_WORK {
            return Err(format!(
                "{} requires {} work units, exceeding the texture work budget {MAX_WORK}",
                self.name(),
                cost.work
            ));
        }
        reserve(cost)?;
        let value = match self {
            Self::Texture => raster::execute(args),
            Self::Draw => draw::execute(args, cost),
            Self::Shader => shader::execute(args, key.as_deref().expect("cached shader")),
            _ => prepared.expect("prepared texture edit").run(),
        }?;
        if let (Some(key), Value::Texture(texture)) = (key, &value)
            && !args
                .values()
                .any(|value| matches!(value,Value::Texture(input)if Arc::ptr_eq(input,texture)))
        {
            return Ok(Value::Texture(cache::publish(key, texture.clone())));
        }
        Ok(value)
    }
    fn cached(self) -> bool {
        !matches!(self, Self::Size | Self::Pixel | Self::Sample)
    }
}
fn pair_type() -> Type {
    Type::vec(Type::number(), 2)
}
fn required<'a>(args: &'a Arguments, name: &str) -> Result<&'a Value, String> {
    args.get(name)
        .ok_or_else(|| format!("texture missing '{name}'"))
}
fn number(args: &Arguments, name: &str, default: f64) -> Result<f64, String> {
    Args::new(args).f64_or(name, default)
}
fn text<'a>(args: &'a Arguments, name: &str, default: &'a str) -> Result<&'a str, String> {
    Args::new(args).str_or(name, default)
}
fn boolean(args: &Arguments, name: &str, default: bool) -> Result<bool, String> {
    Args::named(args, "texture").bool_or(name, default)
}
fn pair(value: &Value) -> Result<[u32; 2], String> {
    let values = value.list()?;
    if values.len() != 2 {
        return Err("texture coordinates require two integer values [x,y]".into());
    }
    Ok([
        u32::try_from(values[0].number()?.usize()?)
            .map_err(|_| "texture coordinate exceeds u32")?,
        u32::try_from(values[1].number()?.usize()?)
            .map_err(|_| "texture coordinate exceeds u32")?,
    ])
}
fn texture<'a>(args: &'a Arguments, name: &str) -> Result<&'a Arc<Texture>, String> {
    required(args, name)?
        .texture()
        .map_err(|_| format!("{name} requires Texture"))
}
fn publish(size: [u32; 2], pixels: Vec<u8>) -> Result<Value, String> {
    Texture::new(size[0], size[1], pixels.into()).map(|texture| Value::Texture(Arc::new(texture)))
}
fn color(args: &Arguments, name: &str) -> Result<[u8; 4], String> {
    match args.get(name) {
        Some(Value::Color(color)) => color.rgba8(),
        None => Ok([0; 4]),
        _ => Err(format!("texture {name} requires Color")),
    }
}
fn checked_product(a: usize, b: usize) -> Result<usize, String> {
    a.checked_mul(b)
        .ok_or_else(|| "texture resource budget overflow".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_folding_rejects_host_byte_limits_before_cold_or_cached_pixels() {
        use crate::reactive::{Node, ReactiveGraph};
        let size = Value::List(crate::List::typed(
            Type::Numeric(Unit::Number),
            [127u32, 129]
                .map(|value| {
                    Value::Number(crate::Number {
                        value: value.into(),
                        unit: Unit::Number,
                    })
                })
                .into(),
        ));
        for warm in [false, true] {
            if warm {
                Op::Texture
                    .execute(&[("size".to_string(), size.clone())].into_iter().collect())
                    .unwrap();
            }
            let mut graph = ReactiveGraph::default();
            graph.set_native_byte_limit(32_000).unwrap();
            let size = graph
                .insert_node(Node::Constant(size.clone()), 100)
                .unwrap();
            let error = graph
                .insert_node(
                    Node::NativeConfig {
                        operation: crate::code::values::Native::Texture(Op::Texture),
                        arguments: [("size".to_string(), size)].into_iter().collect(),
                    },
                    100,
                )
                .unwrap_err();
            assert!(error.contains("host byte budget"), "{error}");
        }
    }
    #[test]
    fn lowered_host_limits_reject_restored_texture_cells_and_future_writes() {
        use crate::reactive::ReactiveGraph;
        let large = Value::Texture(Arc::new(
            Texture::new(128, 128, vec![0; 128 * 128 * 4].into()).unwrap(),
        ));
        let small = Value::Texture(Arc::new(Texture::new(1, 1, vec![0; 4].into()).unwrap()));
        for initial_large in [true, false] {
            let mut graph = ReactiveGraph::default();
            graph
                .set_cell(
                    1,
                    if initial_large {
                        large.clone()
                    } else {
                        small.clone()
                    },
                )
                .unwrap();
            if !initial_large {
                graph.write_cell(1, 1.into(), large.clone()).unwrap();
            }
            assert!(
                graph
                    .set_native_byte_limit(32_000)
                    .unwrap_err()
                    .contains("host byte budget")
            );
            let mut encoded = serde_json::to_value(&graph).unwrap();
            encoded["native_byte_limit"] = 32_000.into();
            assert!(
                serde_json::from_value::<ReactiveGraph>(encoded)
                    .unwrap_err()
                    .to_string()
                    .contains("host byte budget")
            );
        }
    }
    #[test]
    fn cached_pixels_remain_pinned_when_reservation_evicts_the_cache() {
        let args = [(
            "size".to_string(),
            Value::List(crate::List::typed(
                Type::Numeric(Unit::Number),
                [13u32, 17]
                    .into_iter()
                    .map(|v| {
                        Value::Number(crate::Number {
                            value: crate::Fraction::from(v),
                            unit: Unit::Number,
                        })
                    })
                    .collect(),
            )),
        )]
        .into_iter()
        .collect();
        let Value::Texture(original) = Op::Texture.execute(&args).unwrap() else {
            panic!("Texture")
        };
        let before = cache_stats().rasterizations;
        let Value::Texture(result) = Op::Texture
            .evaluate(&args, |cost| {
                assert_eq!(cost.work, 0);
                assert_eq!(cost.bytes, 0);
                assert_eq!(cost.output_bytes, 13 * 17 * 4);
                // This is the worst interleaving of a concurrent eviction: the Arc
                // has been chosen but the caller has not completed its reservation.
                cache::clear();
                Ok(())
            })
            .unwrap()
        else {
            panic!("Texture")
        };
        assert!(Arc::ptr_eq(&original, &result));
        assert_eq!(cache_stats().rasterizations, before);
    }
}
