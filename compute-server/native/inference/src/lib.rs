//! Single-threaded CUDA inference. All buffers and launches use the same default stream.
use anyhow::{Context, Result, ensure};
use cudarc::{cublas::sys::*, driver::sys::*};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    ffi::CStr,
    path::Path,
    ptr::null_mut,
    rc::Rc,
};
mod module;
mod weights;
use weights::MappedWeight;
pub use weights::{ReducedPrecision, Storage};
mod worker;
use worker::abort_graph;
pub use worker::{ModelThread, is_out_of_memory};
mod codec;
pub use codec::CodecSampling;
mod attention;
mod audio;
mod linear;
mod mediapipe;
mod ops;
mod qwen;
mod sam2;
mod sampling;
mod vggt;
mod vision;
pub use qwen::KvCache;
mod parakeet;
pub use ops::*;

struct Device {
    sm: i32,
    id: i32,
    ctx: CUcontext,
    module: CUmodule,
    blas: cublasHandle_t,
    free: RefCell<BTreeMap<usize, Vec<u64>>>,
    functions: RefCell<HashMap<&'static CStr, CUfunction>>,
}
impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            cuCtxSetCurrent(self.ctx);
            for ptr in self.free.get_mut().values().flatten() {
                cuMemFree_v2(*ptr);
            }
            if !self.blas.is_null() {
                cublasDestroy_v2(self.blas);
            }
            if !self.module.is_null() {
                cuModuleUnload(self.module);
            }
            cuCtxSetCurrent(null_mut());
            cuDevicePrimaryCtxRelease_v2(self.id);
        }
    }
}
struct Buffer {
    device: Rc<Device>,
    base: u64,
    capacity: usize,
}
impl Drop for Buffer {
    fn drop(&mut self) {
        self.device
            .free
            .borrow_mut()
            .entry(self.capacity)
            .or_default()
            .push(self.base);
    }
}
#[derive(Clone)]
pub struct Tensor {
    buffer: Rc<Buffer>,
    ptr: u64,
    rows: usize,
    cols: usize,
}
impl Tensor {
    pub fn rows(&self) -> usize {
        self.rows
    }
    pub fn cols(&self) -> usize {
        self.cols
    }
    pub fn size(&self) -> usize {
        self.rows * self.cols
    }
    pub fn view(&self, cols: usize) -> Self {
        assert!(self.size().is_multiple_of(cols));
        Self {
            rows: self.size() / cols,
            cols,
            ..self.clone()
        }
    }
    pub fn slice(&self, start: usize, n: usize) -> Self {
        assert!(
            n > 0 && start + n <= self.rows,
            "invalid slice {start}+{n} of {}",
            self.rows
        );
        Self {
            ptr: self.ptr + (start * self.cols * 4) as u64,
            rows: n,
            ..self.clone()
        }
    }
    pub fn read(&self) -> Vec<f32> {
        let mut out = vec![0f32; self.size()];
        unsafe {
            cuMemcpyDtoH_v2(out.as_mut_ptr().cast(), self.ptr, self.size() * 4)
                .result()
                .unwrap_or_else(abort_graph)
        };
        out
    }
    pub fn write(&self, src: &[f32]) {
        assert_eq!(src.len(), self.size());
        unsafe {
            cuMemcpyHtoD_v2(self.ptr, src.as_ptr().cast(), src.len() * 4)
                .result()
                .unwrap_or_else(abort_graph)
        }
    }
    pub fn copy(&self, src: &Tensor) {
        assert_eq!(self.size(), src.size());
        unsafe {
            cuMemcpyDtoDAsync_v2(self.ptr, src.ptr, src.size() * 4, null_mut())
                .result()
                .unwrap_or_else(abort_graph)
        }
    }
}
pub struct Gpu {
    packed: HashMap<String, (Tensor, ReducedPrecision)>,
    mapped: HashMap<String, MappedWeight>,
    device: Rc<Device>,
    weights: HashMap<String, Tensor>,
    shapes: HashMap<String, Box<[usize]>>,
}
mod kernel {
    include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
}
impl Gpu {
    pub fn compute_capability(&self) -> i32 {
        self.device.sm
    }
    pub fn new(id: i32, cache: &Path) -> Result<Self> {
        unsafe {
            cuInit(0).result()?;
            let mut ctx = null_mut();
            cuDevicePrimaryCtxRetain(&mut ctx, id).result()?;
            // Keep partial initialization under the same RAII guard as normal shutdown.
            let mut device = Device {
                sm: 0,
                id,
                ctx,
                blas: null_mut(),
                module: null_mut(),
                free: RefCell::default(),
                functions: RefCell::default(),
            };
            cuCtxSetCurrent(ctx).result()?;
            (device.module, device.sm) = module::load(cache, id)?;
            cublasCreate_v2(&mut device.blas).result()?;
            Ok(Self::empty(Rc::new(device)))
        }
    }
    fn empty(device: Rc<Device>) -> Self {
        Self {
            device,
            weights: HashMap::new(),
            shapes: HashMap::new(),
            mapped: HashMap::new(),
            packed: HashMap::new(),
        }
    }
    pub fn trim_scratch(&self, bytes: usize) {
        let mut pool = self.device.free.borrow_mut();
        pool.retain(|_, v| !v.is_empty());
        let mut used: usize = pool.iter().map(|(n, v)| n * 4 * v.len()).sum();
        while used > bytes {
            let mut bucket = pool.last_entry().unwrap();
            // Keep each block owned until the driver confirms its release.
            let block_bytes = bucket.key() * 4;
            let blocks = bucket.get_mut();
            while let Some(&ptr) = blocks.last() {
                unsafe { cuMemFree_v2(ptr).result().unwrap_or_else(abort_graph) }
                blocks.pop();
                used -= block_bytes;
            }
            bucket.remove();
        }
    }
    fn alloc(&self, rows: usize, cols: usize) -> Tensor {
        let size = rows.checked_mul(cols).unwrap();
        assert!((1..=i32::MAX as usize).contains(&size));
        let mut pool = self.device.free.borrow_mut();
        let slot = pool
            .range_mut(size..=size + size / 3)
            .find_map(|(&cap, v)| v.pop().map(|p| (p, cap)));
        drop(pool);
        let (ptr, capacity) = slot.unwrap_or_else(|| {
            let mut ptr = 0;
            unsafe {
                let status = cuMemAlloc_v2(&mut ptr, size * 4);
                let status = if status == CUresult::CUDA_ERROR_OUT_OF_MEMORY {
                    self.trim_scratch(0);
                    cuMemAlloc_v2(&mut ptr, size * 4)
                } else {
                    status
                };
                status
                    .result()
                    .with_context(|| format!("allocate {} CUDA bytes", size * 4))
                    .unwrap_or_else(abort_graph);
            }
            (ptr, size)
        });
        Tensor {
            buffer: Rc::new(Buffer {
                device: self.device.clone(),
                base: ptr,
                capacity,
            }),
            ptr,
            rows,
            cols,
        }
    }
    pub fn zeros(&self, rows: usize, cols: usize) -> Tensor {
        let t = self.alloc(rows, cols);
        unsafe {
            cuMemsetD32_v2(t.ptr, 0, t.size())
                .result()
                .unwrap_or_else(abort_graph)
        };
        t
    }
    pub fn upload(&self, x: &[f32], d: usize) -> Tensor {
        let t = self.alloc(x.len() / d, d);
        t.write(x);
        t
    }
    fn ptr(&self, t: &Tensor) -> *const f32 {
        assert!(Rc::ptr_eq(&t.buffer.device, &self.device));
        t.ptr as _
    }
    fn dispatch<P>(&self, kernel: kernel::Kernel<P>, mut params: P, threads: usize) {
        let [block, 1, 1] = kernel.block else {
            panic!("expected a one-dimensional kernel")
        };
        let name = kernel.name;
        let mut functions = self.device.functions.borrow_mut();
        unsafe {
            let f = *functions.entry(name).or_insert_with(|| {
                let mut f = null_mut();
                cuModuleGetFunction(&mut f, self.device.module, name.as_ptr())
                    .result()
                    .with_context(|| format!("CUDA kernel {name:?}"))
                    .unwrap_or_else(abort_graph);
                f
            });
            let mut arg = (&mut params as *mut P).cast();
            cuLaunchKernel(
                f,
                threads.div_ceil(block as usize) as u32,
                1,
                1,
                block,
                1,
                1,
                0,
                null_mut(),
                &mut arg,
                null_mut(),
            )
            .result()
            .with_context(|| format!("CUDA kernel {name:?}"))
            .unwrap_or_else(abort_graph);
        }
    }
    pub fn mm(&self, x: &Tensor, w: &Tensor) -> Tensor {
        let y = self.alloc(x.rows, w.rows);
        self.mm_into(x, w, &y);
        y
    }
    fn mm_into(&self, x: &Tensor, w: &Tensor, y: &Tensor) {
        assert_eq!(x.cols, w.cols);
        assert_eq!((y.rows, y.cols), (x.rows, w.rows));
        unsafe {
            cublasSgemm_v2(
                self.device.blas,
                cublasOperation_t::CUBLAS_OP_T,
                cublasOperation_t::CUBLAS_OP_N,
                w.rows as i32,
                x.rows as i32,
                w.cols as i32,
                &1.,
                w.ptr as *const f32,
                w.cols as i32,
                x.ptr as *const f32,
                x.cols as i32,
                &0.,
                y.ptr as *mut f32,
                w.rows as i32,
            )
            .result()
            .unwrap_or_else(abort_graph)
        }
    }
}
