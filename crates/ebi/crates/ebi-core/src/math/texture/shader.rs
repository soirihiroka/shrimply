//! GPU texture baking shares reservation and reuse with the other raster operations.
use super::*;
use std::sync::OnceLock;

pub const MAX_INPUT_COMPONENTS: usize = 1024;
pub const WORKGROUP: u32 = 8;
pub type Backend = fn(&str, [u32; 2], &[f32], &str) -> Result<Vec<u8>, String>;
static BACKEND: OnceLock<Backend> = OnceLock::new();

pub fn install(backend: Backend) {
    BACKEND.get_or_init(|| backend);
}

pub fn workgroups(size: [u32; 2]) -> [u32; 2] {
    size.map(|side| side.div_ceil(WORKGROUP))
}

pub(crate) fn cost(args: &Arguments) -> Result<Cost, String> {
    let size @ [width, height] = pair(required(args, "size")?)?;
    let output_bytes = super::texture_bytes(width, height)?;
    let instructions = required(args, "work")?.number()?.usize()?;
    // WebGPU dispatches groups of texels that execute the same shader in parallel.
    let [columns, rows] = workgroups(size);
    let groups = checked_product(columns as usize, rows as usize)?;
    Ok(Cost {
        work: checked_product(groups, instructions.max(1))?,
        // GPU output, padded readback, and CPU pixels before and after publication.
        bytes: checked_product(output_bytes, 4)? + 255 * height as usize,
        output_bytes,
    })
}

/// An immutable texture dispatch for a renderer, without any GPU handles or pixels.
#[derive(Debug, PartialEq)]
pub struct Image {
    pub wgsl: Arc<str>,
    pub size: [u32; 2],
    pub inputs: Vec<f32>,
}

pub(crate) fn image(args: &Arguments) -> Result<Image, String> {
    let size = pair(required(args, "size")?)?;
    let Value::String(wgsl) = required(args, "wgsl")? else {
        return Err("shader source must be a String".into());
    };
    let mut inputs = vec![scalar(required(args, "dpi")?.number()?)?];
    if let Some(value) = args.get("inputs") {
        let Value::Record(fields) = value else {
            return Err("shader inputs must be a record".into());
        };
        for value in fields.values() {
            match value {
                Value::Number(_) | Value::Fraction(_) => inputs.push(scalar(value.number()?)?),
                Value::Bool(value) => inputs.push(u8::from(*value).into()),
                Value::Color(color) => inputs.extend(color.srgba()?),
                Value::List(list) => {
                    if list.len() > MAX_INPUT_COMPONENTS.saturating_sub(inputs.len()) {
                        return Err("shader inputs exceed the GPU input component limit".into());
                    }
                    for value in list.iter() {
                        inputs.push(scalar(value.number()?)?);
                    }
                }
                _ => return Err("unsupported shader input value".into()),
            }
            if inputs.len() > MAX_INPUT_COMPONENTS {
                return Err("shader inputs exceed the GPU input component limit".into());
            }
        }
    }
    Ok(Image {
        wgsl: wgsl.clone(),
        size,
        inputs,
    })
}

pub(super) fn execute(args: &Arguments, key: &str) -> Result<Value, String> {
    let backend = BACKEND
        .get()
        .ok_or("ShaderTexture requires the Ebi WebGPU renderer")?;
    let image = image(args)?;
    publish(
        image.size,
        backend(&image.wgsl, image.size, &image.inputs, key)?,
    )
}

pub fn scalar(number: crate::Number) -> Result<f32, String> {
    if number.unit != Unit::Number {
        return Err("shader scalars must be unitless Numbers".into());
    }
    let value = math::to_f64(number.value)? as f32;
    if !value.is_finite() {
        return Err("shader scalar is outside the finite f32 range".into());
    }
    Ok(value)
}
