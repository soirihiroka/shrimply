//! Adapt the desktop pixel dispatch list to Slang's WebGPU uniform layout.
use crate::effects::{BufferSlot, PixelEffect, Value};
use ika_compositing::compute::{Dispatch, Filter, Input};

struct Kernel {
    shader: &'static str,
    spec: &'static KernelSpec,
}

fn kernel(name: &str) -> &'static Kernel {
    EFFECTS
        .iter()
        .find(|k| k.spec.name == name)
        .expect("unknown effect kernel")
}

include!(concat!(env!("OUT_DIR"), "/kernels.rs"));

impl Kernel {
    fn dispatch(&self, entry: &'static str, extent: [u32; 3]) -> Dispatch {
        let groups = std::array::from_fn(|i| extent[i].div_ceil(self.spec.workgroup[i]));
        Dispatch {
            entry,
            shader: self.shader,
            binding: self.spec.uniform_binding.expect("effect uniforms"),
            groups,
            uniforms: vec![0; self.spec.uniform_size].into(),
            data: Vec::new(),
            inputs: self
                .spec
                .bindings
                .iter()
                .map(|b| match b.name {
                    "base" | "input" => Input::Source,
                    "out" | "output" => Input::Target,
                    _ => Input::Data,
                })
                .collect(),
        }
    }
    fn set(&self, step: &mut Dispatch, name: &str, bytes: &[u8]) {
        self.spec
            .fields
            .iter()
            .find(|f| f.name == name)
            .expect("reflected kernel argument")
            .write(step.entry, &mut step.uniforms, bytes)
            .unwrap();
    }
}

pub fn pixels(effect: PixelEffect, size: [u32; 2]) -> Filter {
    let [width, height] = size;
    let mut passes = Vec::new();
    for pass in effect.passes(width, height) {
        let layout = kernel(pass.kernel);
        let extent = pass.dispatch_extent(width, height).map(|v| v as u32);
        let mut step = layout.dispatch(pass.kernel, extent);
        for (name, value) in pass.arguments {
            match value {
                Value::Buffer(slot) => {
                    let index = layout
                        .spec
                        .bindings
                        .iter()
                        .position(|b| b.name == name)
                        .expect("reflected effect buffer");
                    step.inputs[index] = match slot {
                        BufferSlot::Input => Input::Source,
                        BufferSlot::Output => Input::Target,
                        BufferSlot::Scratch => Input::Scratch,
                    };
                }
                Value::Bytes(bytes) => layout.set(&mut step, name, bytes.as_slice()),
            }
        }
        passes.push(step);
    }
    Filter {
        size,
        input_size: size,
        lut: None,
        scratch_words: effect.scratch_words_per_pixel(),
        passes,
    }
}

pub fn dithering(
    size: [u32; 2],
    pattern: crate::DitheringPattern,
    mode: crate::DitheringColorMode,
    levels: f32,
    amount: f32,
    palette: &[u32],
) -> Filter {
    let layout = kernel("dithering");
    let mut step = layout.dispatch("dithering", [size[0] * size[1], 1, 1]);
    layout.set(&mut step, "width", &size[0].to_ne_bytes());
    layout.set(&mut step, "out_len", &(size[0] * size[1]).to_ne_bytes());
    layout.set(
        &mut step,
        "params",
        [
            levels.to_bits(),
            amount.to_bits(),
            palette.len() as u32,
            pattern as u32,
            mode as u32,
        ]
        .map(u32::to_ne_bytes)
        .as_flattened(),
    );
    let mut data: Vec<_> = palette.iter().flat_map(|v| v.to_ne_bytes()).collect();
    if data.is_empty() {
        data.resize(4, 0);
    }
    step.data = data;
    Filter {
        size,
        input_size: size,
        lut: None,
        scratch_words: 0,
        passes: vec![step],
    }
}

pub fn grading(size: [u32; 2], e: &crate::ColorGradingSpec) -> Filter {
    let layout = kernel("color_grading");
    let mut step = layout.dispatch("color_grading", [size[0], size[1], 1]);
    layout.set(&mut step, "width", &size[0].to_ne_bytes());
    layout.set(&mut step, "height", &size[1].to_ne_bytes());
    let words = crate::effects::grading_settings(e);
    layout.set(&mut step, "settings", words.as_flattened());
    if e.lut.is_none() {
        step.data.resize(16, 0);
    }
    Filter {
        size,
        input_size: size,
        scratch_words: 0,
        passes: vec![step],
        lut: e.lut.clone(),
    }
}

pub fn spatial(size: [u32; 2], input_size: [u32; 2], p: crate::Nv12LayerParams) -> Filter {
    use crate::VideoSampleMethod;
    let entry = match p.sample_method {
        VideoSampleMethod::Fsr1Easu => "spatial_easu",
        VideoSampleMethod::NvidiaImageScaling => "spatial_nis",
        VideoSampleMethod::Xbrz => "spatial_xbrz",
        _ => "spatial",
    };
    let layout = kernel(entry);
    let mut step = layout.dispatch(entry, [size[0], size[1], 1]);
    let mut words = Vec::new();
    words.extend(p.crop.map(f32::to_ne_bytes));
    words.extend(p.padding.map(f32::to_ne_bytes));
    words.extend(
        [
            0,
            0,
            input_size[0] * 4,
            input_size[0],
            input_size[1],
            size[0],
        ]
        .map(u32::to_ne_bytes),
    );
    words.extend(p.inverse.to_cols_array().map(f32::to_ne_bytes));
    words.extend(
        [
            0,
            0,
            0,
            p.opacity.to_bits(),
            0,
            p.sample_method as u32,
            p.address_mode as u32,
            crate::LayerKind::Rgba as u32,
        ]
        .map(u32::to_ne_bytes),
    );
    layout.set(&mut step, "params", words.as_flattened());
    layout.set(&mut step, "height", &size[1].to_ne_bytes());
    Filter {
        size,
        input_size,
        lut: None,
        scratch_words: 0,
        passes: vec![step],
    }
}

pub fn matte(entry: &'static str, size: [u32; 2], params: &[u32], mut data: Vec<u8>) -> Filter {
    let layout = kernel(entry);
    let count = size[0] * size[1];
    let mut step = layout.dispatch(entry, [count, 1, 1]);
    layout.set(&mut step, "output_count", &count.to_ne_bytes());
    layout.set(
        &mut step,
        "params",
        &params
            .iter()
            .flat_map(|v| v.to_ne_bytes())
            .collect::<Vec<_>>(),
    );
    data.resize(data.len().max(8).next_multiple_of(4), 0);
    step.data = data;
    Filter {
        size,
        input_size: size,
        scratch_words: 0,
        passes: vec![step],
        lut: None,
    }
}

/// Blend the filtered pixels with their original input under a shape mask.
/// A spatial operation must sample both branches from the same source.
pub fn masked(mut effect: Filter, base: Option<Filter>, mask: Filter) -> Filter {
    for step in &mut effect.passes {
        for slot in &mut step.inputs {
            if *slot == Input::Target {
                *slot = Input::Affected;
            }
        }
    }
    let mut blend = mask.passes.into_iter().next().unwrap();
    blend.inputs[0] = Input::Affected;
    if let Some(base) = base {
        let mut original = base.passes.into_iter().next().unwrap();
        original.inputs[1] = Input::Scratch;
        effect.scratch_words = 1;
        effect.passes.push(original);
        blend.inputs[1] = Input::Scratch;
    }
    effect.passes.push(blend);
    effect
}
