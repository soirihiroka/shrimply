//! Background WebGPU pipeline compilation for upcoming scenes so cold WGSL / driver
//! shader compiles never block real-time playback rendering.
use super::{materials, mesh, shader};
use std::{
    collections::HashSet,
    sync::{Arc, mpsc},
};

#[derive(Clone, Hash, Eq, PartialEq)]
pub(super) enum CompileKey {
    BuiltinMaterial(usize, materials::Output),
    CustomMaterial([u8; 32], materials::Output),
    GaussianBlur,
    PixelShader([u8; 32]),
    Mesh(([[u8; 32]; 2], bool)),
    MeshGenerator([u8; 32]),
}

pub(super) struct CompileJob {
    pub(super) key: CompileKey,
    pub(super) device: wgpu::Device,
    pub(super) wake: Option<Arc<dyn Fn() + Send + Sync>>,
    pub(super) kind: CompileKind,
}

pub(super) enum CompileKind {
    BuiltinMaterial {
        index: usize,
        output: materials::Output,
        layout: wgpu::PipelineLayout,
        format: wgpu::TextureFormat,
        builtins: Arc<materials::BuiltinTable>,
    },
    GaussianBlur {
        bindings: wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
    },
    CustomMaterial {
        cache_key: ([u8; 32], materials::Output),
        source: String,
        layout: wgpu::PipelineLayout,
        format: wgpu::TextureFormat,
    },
    PixelShader {
        cache_key: [u8; 32],
        wgsl: String,
    },
    Mesh {
        cache_key: ([[u8; 32]; 2], bool),
        vertex: Option<String>,
        fragment: Option<String>,
        opaque: bool,
        pipeline_layout: wgpu::PipelineLayout,
        format: wgpu::TextureFormat,
    },
    MeshGenerator {
        cache_key: [u8; 32],
        source: String,
        pipeline_layout: wgpu::PipelineLayout,
    },
}

enum Compiled {
    BuiltinMaterial(CompileKey),
    GaussianBlur(CompileKey, wgpu::RenderPipeline),
    CustomMaterial(
        CompileKey,
        ([u8; 32], materials::Output),
        wgpu::RenderPipeline,
        usize,
    ),
    PixelShader(CompileKey, [u8; 32], wgpu::ComputePipeline, usize),
    Mesh(CompileKey, ([[u8; 32]; 2], bool), mesh::Pipelines, usize),
    MeshGenerator(CompileKey, [u8; 32], wgpu::ComputePipeline, usize),
    Failed {
        key: CompileKey,
        permanent: bool,
    },
}

pub(super) struct PipelineCompiler {
    tx: mpsc::Sender<CompileJob>,
    rx: mpsc::Receiver<Compiled>,
    in_flight: HashSet<CompileKey>,
    failed: HashSet<CompileKey>,
}

const MAX_FAILED_KEYS: usize = 256;

impl PipelineCompiler {
    pub(super) fn new() -> Self {
        let (tx, job_rx) = mpsc::channel::<CompileJob>();
        let (done_tx, rx) = mpsc::channel::<Compiled>();
        let _ = std::thread::Builder::new()
            .name("ika-pipeline-compiler".into())
            .spawn(move || {
                while let Ok(job) = job_rx.recv() {
                    let (result, wake) = execute(job);
                    if done_tx.send(result).is_err() {
                        break;
                    }
                    if let Some(wake) = wake {
                        wake();
                    }
                }
            });
        Self {
            tx,
            rx,
            in_flight: HashSet::new(),
            failed: HashSet::new(),
        }
    }

    pub(super) fn is_pending_or_failed(&self, key: &CompileKey) -> bool {
        self.in_flight.contains(key) || self.failed.contains(key)
    }

    pub(super) fn submit(&mut self, job: CompileJob) -> bool {
        if self.is_pending_or_failed(&job.key) {
            return false;
        }
        let key = job.key.clone();
        if self.tx.send(job).is_ok() {
            self.in_flight.insert(key);
            true
        } else {
            false
        }
    }

    pub(super) fn drain(
        &mut self,
        materials: &mut materials::Renderer,
        shaders: &mut shrimply_resource_pipeline::cache::Cache<[u8; 32], wgpu::ComputePipeline>,
        meshes: &mut mesh::Renderer,
    ) -> bool {
        let mut installed = false;
        while let Ok(done) = self.rx.try_recv() {
            match done {
                Compiled::BuiltinMaterial(key) => {
                    self.in_flight.remove(&key);
                    installed = true;
                }
                Compiled::GaussianBlur(key, pipeline) => {
                    self.in_flight.remove(&key);
                    let _ = materials.gaussian.set(pipeline);
                    installed = true;
                }
                Compiled::CustomMaterial(key, cache_key, pipeline, bytes) => {
                    self.in_flight.remove(&key);
                    materials
                        .pipelines
                        .insert(cache_key, Arc::new(pipeline), bytes);
                    installed = true;
                }
                Compiled::PixelShader(key, cache_key, pipeline, bytes) => {
                    self.in_flight.remove(&key);
                    shaders.insert(cache_key, Arc::new(pipeline), bytes);
                    installed = true;
                }
                Compiled::Mesh(key, cache_key, pipelines, bytes) => {
                    self.in_flight.remove(&key);
                    meshes
                        .pipelines
                        .insert(cache_key, Arc::new(pipelines), bytes);
                    installed = true;
                }
                Compiled::MeshGenerator(key, cache_key, pipeline, bytes) => {
                    self.in_flight.remove(&key);
                    meshes
                        .generators
                        .insert(cache_key, Arc::new(pipeline), bytes);
                    installed = true;
                }
                Compiled::Failed { key, permanent } => {
                    self.in_flight.remove(&key);
                    if permanent {
                        if self.failed.len() >= MAX_FAILED_KEYS {
                            self.failed.clear();
                        }
                        self.failed.insert(key);
                    }
                }
            }
        }
        installed
    }
}

enum CompileError {
    Permanent,
    Transient,
}

fn compile_checked<T>(
    device: &wgpu::Device,
    build: impl FnOnce() -> Result<T, String>,
) -> Result<T, CompileError> {
    let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let result = build();
    let val_err = pollster::block_on(validation.pop());
    let int_err = pollster::block_on(internal.pop());
    let oom_err = pollster::block_on(oom.pop());
    if oom_err.is_some() {
        crate::wgpu_util::report_vram_pressure_critical();
        return Err(CompileError::Transient);
    }
    if int_err.is_some() {
        return Err(CompileError::Transient);
    }
    match (result, val_err) {
        (Ok(value), None) => Ok(value),
        _ => Err(CompileError::Permanent),
    }
}

fn failed(key: CompileKey, err: CompileError) -> Compiled {
    Compiled::Failed {
        key,
        permanent: matches!(err, CompileError::Permanent),
    }
}

fn execute(job: CompileJob) -> (Compiled, Option<Arc<dyn Fn() + Send + Sync>>) {
    let CompileJob {
        key,
        device,
        wake,
        kind,
    } = job;
    let compiled = match kind {
        CompileKind::BuiltinMaterial {
            index,
            output,
            layout,
            format,
            builtins,
        } => match compile_checked(&device, || {
            materials::compile_builtin(&device, &layout, format, index, output)
        }) {
            Ok(pipeline) => {
                let _ = builtins[materials::builtin_slot(index, output)].set(Arc::new(pipeline));
                Compiled::BuiltinMaterial(key)
            }
            Err(err) => failed(key, err),
        },
        CompileKind::GaussianBlur { bindings, format } => match compile_checked(&device, || {
            Ok(materials::compile_gaussian_pipeline(
                &device, &bindings, format,
            ))
        }) {
            Ok(pipeline) => Compiled::GaussianBlur(key, pipeline),
            Err(err) => failed(key, err),
        },
        CompileKind::CustomMaterial {
            cache_key,
            source,
            layout,
            format,
        } => {
            let bytes = source.len();
            match compile_checked(&device, || {
                materials::compile_pipeline(&device, &layout, format, &source, cache_key.1, false)
            }) {
                Ok(pipeline) => Compiled::CustomMaterial(key, cache_key, pipeline, bytes),
                Err(err) => failed(key, err),
            }
        }
        CompileKind::PixelShader { cache_key, wgsl } => {
            let bytes = wgsl.len();
            match compile_checked(&device, || shader::compile_shader_pipeline(&device, &wgsl)) {
                Ok(pipeline) => Compiled::PixelShader(key, cache_key, pipeline, bytes),
                Err(err) => failed(key, err),
            }
        }
        CompileKind::Mesh {
            cache_key,
            vertex,
            fragment,
            opaque,
            pipeline_layout,
            format,
        } => match compile_checked(&device, || {
            mesh::compile_mesh_pipelines(
                &device,
                &pipeline_layout,
                format,
                vertex.as_deref(),
                fragment.as_deref(),
                opaque,
            )
        }) {
            Ok((pipelines, bytes)) => Compiled::Mesh(key, cache_key, pipelines, bytes),
            Err(err) => failed(key, err),
        },
        CompileKind::MeshGenerator {
            cache_key,
            source,
            pipeline_layout,
        } => match compile_checked(&device, || {
            mesh::compile_generator_pipeline(&device, &pipeline_layout, &source)
        }) {
            Ok((pipeline, bytes)) => Compiled::MeshGenerator(key, cache_key, pipeline, bytes),
            Err(err) => failed(key, err),
        },
    };
    (compiled, wake)
}
