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
pub fn output_type(sized: bool) -> Type {
    if sized { Type::Texture } else { Type::Shader }
}
pub fn workgroups(size: [u32; 2]) -> [u32; 2] {
    size.map(|side| side.div_ceil(WORKGROUP))
}

pub(crate) fn cost(args: &Arguments) -> Result<Cost, String> {
    let a = Args::named(args, "shader");
    sized_cost(pair(a.req("size")?)?, a.usize("work")?)
}

fn sized_cost(size @ [w, h]: [u32; 2], instructions: usize) -> Result<Cost, String> {
    let output_bytes = texture_bytes(w, h)?;
    let [cols, rows] = workgroups(size);
    let groups = checked_product(cols as usize, rows as usize)?;
    Ok(Cost {
        work: checked_product(groups, instructions.max(1))?,
        bytes: checked_product(output_bytes, 4)? + 255 * h as usize,
        output_bytes,
    })
}

/// A compiled shader and its sampled arguments, independent of the output size.
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Kernel {
    pub wgsl: Arc<str>,
    pub inputs: Vec<f32>,
    work: usize,
}

impl Kernel {
    pub fn bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.wgsl.len()
            + std::mem::size_of_val(self.inputs.as_slice())
    }

    pub(crate) fn fingerprint(&self, size: [u32; 2]) -> String {
        let mut key = self.wgsl.as_bytes().to_vec();
        key.extend(size.into_iter().flat_map(u32::to_le_bytes));
        key.extend(self.work.to_le_bytes());
        key.extend(self.inputs.iter().flat_map(|v| v.to_le_bytes()));
        crate::digest(&key)
    }

    pub fn image(self: &Arc<Self>, size: [u32; 2]) -> Result<Image, String> {
        let cost = sized_cost(size, self.work)?;
        if cost.work > MAX_WORK {
            return Err(format!(
                "shader requires {} work units, exceeding the texture work budget {MAX_WORK}",
                cost.work
            ));
        }
        Ok(Image {
            kernel: self.clone(),
            size,
            work: cost.work,
        })
    }
}

/// An immutable dispatch at a concrete texture size.
#[derive(Debug, PartialEq)]
pub struct Image {
    pub kernel: Arc<Kernel>,
    pub size: [u32; 2],
    work: usize,
}

impl Image {
    pub fn work(&self) -> usize {
        self.work
    }

    fn readback(&self, key: &str) -> Result<Value, String> {
        let backend = BACKEND
            .get()
            .ok_or("ShaderTexture requires the Ebi WebGPU renderer")?;
        publish(
            self.size,
            backend(&self.kernel.wgsl, self.size, &self.kernel.inputs, key)?,
        )
    }

    pub fn pixels(&self) -> Result<Arc<Texture>, String> {
        let key = self.kernel.fingerprint(self.size);
        if let Some(tex) = cache::get(&key) {
            return Ok(tex);
        }
        let Value::Texture(tex) = self.readback(&key)? else {
            unreachable!("shader readback publishes a texture")
        };
        Ok(cache::publish(key, tex))
    }
}

pub(crate) fn image(args: &Arguments) -> Result<Image, String> {
    let size = pair(Args::named(args, "shader").req("size")?)?;
    Arc::new(kernel(args)?).image(size)
}

pub(crate) fn kernel(args: &Arguments) -> Result<Kernel, String> {
    let a = Args::named(args, "shader");
    Ok(Kernel {
        wgsl: a.arc_str("wgsl")?,
        inputs: packed_inputs(args, MAX_INPUT_COMPONENTS)?,
        work: a.usize("work")?,
    })
}

pub(crate) fn packed_inputs(args: &Arguments, limit: usize) -> Result<Vec<f32>, String> {
    let a = Args::named(args, "shader");
    let mut inputs = vec![scalar(a.number("dpi")?)?];
    if let Some(value) = args.get("inputs") {
        let fields = value
            .fields()
            .map_err(|_| "shader inputs must be a record")?;
        for v in fields.values() {
            match v {
                Value::Number(_) | Value::Fraction(_) => inputs.push(scalar(v.number()?)?),
                Value::Bool(b) => inputs.push(u8::from(*b).into()),
                Value::Color(c) => inputs.extend(c.srgba()?),
                Value::List(list) => {
                    if list.len() > limit.saturating_sub(inputs.len()) {
                        return Err("shader inputs exceed the GPU input component limit".into());
                    }
                    for item in list.iter() {
                        inputs.push(scalar(item.number()?)?);
                    }
                }
                _ => return Err("unsupported shader input value".into()),
            }
            if inputs.len() > limit {
                return Err("shader inputs exceed the GPU input component limit".into());
            }
        }
    }
    Ok(inputs)
}

pub(super) fn execute(args: &Arguments, key: &str) -> Result<Value, String> {
    image(args)?.readback(key)
}

pub fn scalar(number: crate::Number) -> Result<f32, String> {
    if number.unit != Unit::Number {
        return Err("shader scalars must be unitless Numbers".into());
    }
    let v = math::to_f64(number.value)? as f32;
    if !v.is_finite() {
        return Err("shader scalar is outside the finite f32 range".into());
    }
    Ok(v)
}
