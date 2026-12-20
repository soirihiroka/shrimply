//! Adapt the desktop pixel dispatch list to Slang's WebGPU uniform layout.
use crate::effects::{BufferSlot, PixelEffect, Value};
use ika_compositing::compute::{Dispatch, Filter, Input};

struct Kernel {
    shader: &'static str,
    binding: u32,
    spec: &'static modifiers::KernelSpec,
}

fn kernel(name: &str) -> Kernel {
    for &(shader, entries) in MODULES {
        // Slang reports bindings relative to each entry, and emits the
        // entries consecutively in WGSL when compiling a complete module.
        let mut binding = 0;
        for spec in entries {
            if spec.name == name {
                return Kernel {
                    shader,
                    binding,
                    spec,
                };
            }
            binding += u32::from(spec.uniform_binding.is_some()) + spec.bindings.len() as u32;
        }
    }
    panic!("unknown effect kernel {name}")
}

include!(concat!(env!("OUT_DIR"), "/kernels.rs"));

impl Kernel {
    fn dispatch(&self, extent: [u32; 3]) -> Dispatch {
        let groups = std::array::from_fn(|i| extent[i].div_ceil(self.spec.workgroup[i]));
        Dispatch {
            entry: self.spec.name,
            shader: self.shader,
            binding: self.binding,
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
                    "reference" => Input::Reference,
                    "lut_data" => Input::Lut,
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
        let mut step = layout.dispatch(extent);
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
        lut_bytes: Vec::new(),
        scratch_words: effect.scratch_words_per_pixel(),
        passes,
    }
}

/// Keep the original source for a possible shape mask. Alternate between
/// scratch and the target so the last pass always lands in the target.
pub fn sampled(
    size: [u32; 2],
    steps: impl ExactSizeIterator<Item = (&'static str, [f32; 4], bool)>,
) -> Filter {
    let count = size[0] * size[1];
    let mut source = Input::Source;
    let len = steps.len();
    let mut passes = Vec::with_capacity(len);
    for (index, (entry, params, external)) in steps.enumerate() {
        let layout = kernel(entry);
        let mut step = layout.dispatch([count, 1, 1]);
        layout.set(&mut step, "width", &size[0].to_ne_bytes());
        layout.set(&mut step, "height", &size[1].to_ne_bytes());
        layout.set(&mut step, "output_count", &count.to_ne_bytes());
        layout.set(
            &mut step,
            "params",
            params.map(f32::to_ne_bytes).as_flattened(),
        );
        let target = if (len - index).is_multiple_of(2) {
            Input::Scratch
        } else {
            Input::Target
        };
        for slot in &mut step.inputs {
            *slot = match *slot {
                Input::Source => source,
                Input::Reference if !external => source,
                Input::Target => target,
                other => other,
            };
        }
        source = target;
        passes.push(step);
    }
    Filter {
        size,
        input_size: size,
        lut: None,
        lut_bytes: Vec::new(),
        scratch_words: usize::from(len > 1),
        passes,
    }
}

fn single(size: [u32; 2], step: Dispatch) -> Filter {
    Filter {
        size,
        input_size: size,
        lut: None,
        lut_bytes: Vec::new(),
        scratch_words: 0,
        passes: vec![step],
    }
}

pub fn origami(size: [u32; 2], grid: u32, visibility: f32, vertices: &[f32]) -> Filter {
    let layout = kernel("origami_transition");
    let count = size[0] * size[1];
    let mut step = layout.dispatch([count, 1, 1]);
    for (name, value) in [
        ("width", size[0]),
        ("height", size[1]),
        ("output_count", count),
        ("grid", grid),
        ("visibility", visibility.to_bits()),
    ] {
        layout.set(&mut step, name, &value.to_ne_bytes());
    }
    step.data = vertices.iter().flat_map(|v| v.to_ne_bytes()).collect();
    single(size, step)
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
    let mut step = layout.dispatch([size[0] * size[1], 1, 1]);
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
    single(size, step)
}

pub fn point_pipeline(size: [u32; 2], ops: &[crate::effects::PointOp]) -> Option<Filter> {
    let encoded = crate::effects::encode_point_pipeline(ops)?;
    let layout = kernel("point_pipeline");
    let mut step = layout.dispatch([size[0], size[1], 1]);
    layout.set(&mut step, "width", &size[0].to_ne_bytes());
    layout.set(&mut step, "height", &size[1].to_ne_bytes());
    layout.set(
        &mut step,
        "op_word_count",
        &(encoded.op_words.len() as u32).to_ne_bytes(),
    );
    step.data = encoded
        .op_words
        .iter()
        .flat_map(|w| w.to_ne_bytes())
        .collect();
    let (lut, lut_bytes) = match encoded.luts.as_slice() {
        [] => (None, vec![0; 16]),
        [single] => (Some(single.clone()), Vec::new()),
        many => (None, crate::effects::pack_luts_bytes(many)),
    };
    Some(Filter {
        size,
        input_size: size,
        lut,
        lut_bytes,
        scratch_words: 0,
        passes: vec![step],
    })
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
    let mut step = layout.dispatch([size[0], size[1], 1]);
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
            p.clipping_base,
            p.noise_seed,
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
        lut_bytes: Vec::new(),
        scratch_words: 0,
        passes: vec![step],
    }
}

pub fn matte(entry: &'static str, size: [u32; 2], params: &[u32], mut data: Vec<u8>) -> Filter {
    let layout = kernel(entry);
    let count = size[0] * size[1];
    let mut step = layout.dispatch([count, 1, 1]);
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
    single(size, step)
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
