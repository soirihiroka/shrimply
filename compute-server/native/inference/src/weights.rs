//! Safetensor placement, precision conversion and staged uploads.
use super::{Activation, Gpu, Tensor};
use anyhow::{Context, Result, ensure};
use safetensors::{Dtype, SafeTensors};
use std::{fs::File, path::Path, rc::Rc};

pub(super) struct MappedWeight {
    file: Rc<memmap2::Mmap>,
    range: std::ops::Range<usize>,
    cols: usize,
}
impl MappedWeight {
    fn data(&self) -> &[f32] {
        bytemuck::cast_slice(&self.file[self.range.clone()])
    }
}

#[derive(Clone, Copy)]
pub enum ReducedPrecision {
    Fp16,
    Bf16,
}

impl ReducedPrecision {
    pub fn parse(precision: &str) -> Result<Option<Self>> {
        match precision {
            "float16" => Ok(Some(Self::Fp16)),
            "bfloat16" => Ok(Some(Self::Bf16)),
            "float32" => Ok(None),
            _ => anyhow::bail!("unknown precision {precision}"),
        }
    }
    pub fn activation(self) -> Activation {
        match self {
            Self::Fp16 => Activation::Half,
            Self::Bf16 => Activation::Bfloat,
        }
    }
}
pub enum Storage {
    Skip,
    Rounded(ReducedPrecision),
    Device,
    Mapped,
    Packed(ReducedPrecision),
}

impl Gpu {
    // Share allocations across immutable weights. Align every view to CUDA's
    // allocation alignment so that vectorized loads and cuBLAS stay aligned.
    fn upload_weights(&mut self, items: Vec<(String, &[f32], usize)>) {
        const ALIGN: usize = 256 / size_of::<f32>();
        const CHUNK: usize = 64 * 1024 * 1024 / size_of::<f32>();
        let mut iter = items.into_iter();
        while !iter.as_slice().is_empty() {
            let mut total = 0;
            let mut count = 0;
            for (_, data, _) in iter.as_slice() {
                let next = total + data.len().next_multiple_of(ALIGN);
                if total > 0 && next > CHUNK {
                    break;
                }
                total = next;
                count += 1;
            }
            let block = self.alloc(total, 1);
            let mut offset = 0;
            for (key, data, cols) in iter.by_ref().take(count) {
                let tensor = block.slice(offset, data.len()).view(cols);
                tensor.write(data);
                self.weights.insert(key, tensor);
                offset += data.len().next_multiple_of(ALIGN);
            }
        }
    }
    /// Upload only this stage's weights. Its buffers return to the device pool on drop.
    pub fn stage(&self, prefix: &str) -> Self {
        let mut stage = Self::empty(self.device.clone());
        let mut items = Vec::new();
        for (key, m) in &self.mapped {
            if key.starts_with(prefix) {
                items.push((key.clone(), m.data(), m.cols));
                stage.shapes.insert(key.clone(), self.shapes[key].clone());
            }
        }
        items.sort_unstable_by_key(|(_, data, _)| data.as_ptr());
        stage.upload_weights(items);
        stage
    }
    pub fn mapped_weight(&self, name: &str) -> &[f32] {
        self.mapped[name].data()
    }
    pub fn mapped_rows(&self, name: &str, ids: &[usize]) -> Tensor {
        let m = &self.mapped[name];
        let mut rows = Vec::with_capacity(ids.len() * m.cols);
        for &id in ids {
            rows.extend_from_slice(&m.data()[id * m.cols..][..m.cols]);
        }
        self.upload(&rows, m.cols)
    }
    pub fn load(&mut self, path: &Path, prefix: &str) -> Result<()> {
        self.load_with(path, prefix, |_, _| Storage::Device)
    }
    pub fn load_with(
        &mut self,
        path: &Path,
        prefix: &str,
        storage: impl Fn(&str, &[usize]) -> Storage,
    ) -> Result<()> {
        let file = File::open(path).with_context(|| format!("open {}", path.display()))?;
        let bytes = Rc::new(
            unsafe { memmap2::Mmap::map(&file) }
                .with_context(|| format!("map {}", path.display()))?,
        );
        let model = SafeTensors::deserialize(&bytes)
            .with_context(|| format!("decode {}", path.display()))?;
        let mut weights = model.tensors();
        weights.sort_unstable_by_key(|(_, t)| t.data().as_ptr());
        let mut direct = Vec::new();
        for (name, t) in weights {
            let shape = t.shape();
            ensure!(!shape.contains(&0), "empty weight {name}");
            let cols = if shape.len() > 1 {
                shape[1..].iter().product()
            } else {
                shape.first().copied().unwrap_or(1)
            };
            let key = format!("{prefix}{name}");
            let placement = storage(&key, shape);
            if matches!(placement, Storage::Skip) {
                continue;
            }
            self.shapes.insert(key.clone(), shape.into());
            // Validate alignment before retaining a mapped range or uploading
            // raw pairs of half-precision values in 32-bit storage.
            let dtype = t.dtype();
            ensure!(
                matches!(dtype, Dtype::F32 | Dtype::F16 | Dtype::BF16),
                "unsupported {key}: {dtype:?}"
            );
            let data = bytemuck::try_cast_slice::<u8, f32>(t.data()).map_err(|_| {
                anyhow::anyhow!("expected aligned 32-bit words for {dtype:?} weight {key}")
            })?;
            match placement {
                Storage::Device if dtype == Dtype::F32 => {
                    direct.push((key, data, cols));
                    continue;
                }
                Storage::Mapped => {
                    ensure!(dtype == Dtype::F32, "expected float32 mapped weight {key}");
                    let start = t.data().as_ptr() as usize - bytes.as_ptr() as usize;
                    self.mapped.insert(
                        key,
                        MappedWeight {
                            file: bytes.clone(),
                            range: start..start + t.data().len(),
                            cols,
                        },
                    );
                    continue;
                }
                Storage::Packed(format) => {
                    ensure!(
                        shape.len() >= 2 && cols.is_multiple_of(2),
                        "invalid packed matrix {key}"
                    );
                    ensure!(
                        !matches!(format, ReducedPrecision::Bf16) || self.device.sm >= 80,
                        "BF16 requires CUDA compute capability 8.0 or newer"
                    );
                }
                _ => {}
            }
            let tensor = if dtype == Dtype::F32 {
                self.upload(data, cols)
            } else {
                let raw = self.upload(data, if cols.is_multiple_of(2) { cols / 2 } else { 1 });
                if let Storage::Packed(format) = placement
                    && matches!(
                        (dtype, format),
                        (Dtype::F16, ReducedPrecision::Fp16)
                            | (Dtype::BF16, ReducedPrecision::Bf16)
                    )
                {
                    self.packed.insert(key, (raw, format));
                    continue;
                }
                self.expand_half(&raw, dtype == Dtype::BF16).view(cols)
            };
            if let Storage::Packed(format) = placement {
                self.packed
                    .insert(key, (self.pack(&tensor, format), format));
            } else if let Storage::Rounded(format) = placement {
                self.weights
                    .insert(key, self.act(&tensor, format.activation()));
            } else {
                self.weights.insert(key, tensor);
            }
        }
        self.upload_weights(direct);
        Ok(())
    }
    pub fn weight(&self, name: &str) -> &Tensor {
        self.weights
            .get(name)
            .unwrap_or_else(|| panic!("missing tensor {name}"))
    }
    pub fn shape(&self, name: &str) -> &[usize] {
        &self.shapes[name]
    }
}
