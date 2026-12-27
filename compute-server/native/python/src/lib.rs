mod mediapipe;
mod parakeet;
mod qwen_asr;
mod qwen_tts;
mod sam2;
mod vggt;
mod whisper;
use anyhow::Result;
use pyo3::{exceptions::PyRuntimeError, prelude::*, types::PyBytes};
use shrimply_indextts::Engine;
use shrimply_inference::{ModelThread, is_out_of_memory};
use std::path::PathBuf;

pyo3::create_exception!(_shrimply_inference, CudaOutOfMemory, PyRuntimeError);

fn error(e: anyhow::Error) -> PyErr {
    if is_out_of_memory(&e) {
        CudaOutOfMemory::new_err("CUDA out of memory")
    } else {
        PyRuntimeError::new_err(format!("{e:#}"))
    }
}

struct Worker<M>(ModelThread<M>);
impl<M: 'static> Worker<M> {
    fn new(py: Python<'_>, init: impl FnOnce() -> Result<M> + Send + 'static) -> PyResult<Self> {
        py.detach(move || ModelThread::new(init))
            .map(Self)
            .map_err(error)
    }
    fn call<R: Send + 'static>(
        &self,
        py: Python<'_>,
        job: impl FnOnce(&mut M) -> Result<R> + Send + 'static,
    ) -> PyResult<R> {
        py.detach(move || self.0.call(job)).map_err(error)
    }
}
fn floats(data: &[u8]) -> PyResult<Vec<f32>> {
    if data.len() % 4 != 0 {
        return Err(PyRuntimeError::new_err("expected float32 bytes"));
    }
    Ok(bytemuck::pod_collect_to_vec(data))
}
#[pyclass]
struct IndexTts25(Worker<Engine>);
type Output<'py> = (Bound<'py, PyBytes>, usize, i128, i128, Vec<Vec<usize>>);
#[pymethods]
impl IndexTts25 {
    #[new]
    fn new(
        py: Python<'_>,
        root: PathBuf,
        cache: PathBuf,
        device: i32,
        precision: String,
    ) -> PyResult<Self> {
        Worker::new(py, move || Engine::new(&root, &cache, device, &precision)).map(Self)
    }
    #[pyo3(signature=(config,voice,emotion=None,noise=None))]
    fn synthesize<'py>(
        &self,
        py: Python<'py>,
        config: &str,
        voice: &[u8],
        emotion: Option<&[u8]>,
        noise: Option<&[u8]>,
    ) -> PyResult<Output<'py>> {
        let req = serde_json::from_str(config).map_err(|e| error(e.into()))?;
        let (voice, emotion, noise) = (
            floats(voice)?,
            emotion.map(floats).transpose()?,
            noise.map(floats).transpose()?,
        );
        let out = self.0.call(py, move |m| {
            m.synthesize(req, &voice, emotion.as_deref(), noise.as_deref())
        })?;
        Ok((
            PyBytes::new(py, bytemuck::cast_slice(&out.audio)),
            out.rate,
            *out.speed.numer(),
            *out.speed.denom(),
            out.tokens,
        ))
    }
}
#[pymodule]
fn _shrimply_inference(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("CudaOutOfMemory", module.py().get_type::<CudaOutOfMemory>())?;
    module.add("INDEX_KV_ROW_BYTES", shrimply_indextts::KV_ROW_BYTES)?;
    module.add("MAX_KV_BYTES", shrimply_inference::KvCache::MAX_BYTES)?;
    module.add("OCR_SCRATCH_BYTES", shrimply_ocr::SCRATCH_BYTES)?;
    module.add_class::<whisper::Whisper>()?;
    module.add_class::<mediapipe::MediaPipeFaceLandmarker>()?;
    module.add_class::<sam2::Sam2>()?;
    module.add_class::<parakeet::Parakeet>()?;
    module.add_class::<qwen_asr::QwenAsr>()?;
    module.add_class::<vggt::Vggt>()?;
    module.add_class::<qwen_tts::QwenTts>()?;
    module.add_class::<Ocr>()?;
    module.add_class::<IndexTts25>()
}

#[pyclass]
struct Ocr(Worker<shrimply_ocr::Ocr>);
#[pymethods]
impl Ocr {
    #[new]
    fn new(
        py: Python<'_>,
        device: i32,
        cache: PathBuf,
        detector: PathBuf,
        recognizer: PathBuf,
    ) -> PyResult<Self> {
        Worker::new(py, move || {
            shrimply_ocr::Ocr::new(device, &cache, &detector, &recognizer)
        })
        .map(Self)
    }
    fn detect<'py>(
        &self,
        py: Python<'py>,
        pixels: pyo3::pybacked::PyBackedBytes,
        src_width: usize,
        width: usize,
        height: usize,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let out = self
            .0
            .call(py, move |m| m.detect(&pixels, src_width, width, height))?;
        Ok(PyBytes::new(py, bytemuck::cast_slice(&out)))
    }
    fn recognize<'py>(
        &self,
        py: Python<'py>,
        batches: Vec<(usize, Vec<pyo3::pybacked::PyBackedBytes>)>,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let out = self.0.call(py, move |m| {
            batches
                .iter()
                .map(|(width, lines)| m.recognize(lines, *width))
                .collect::<Result<Vec<_>>>()
        })?;
        Ok(out
            .iter()
            .map(|scores| PyBytes::new(py, bytemuck::cast_slice(scores)))
            .collect())
    }
}
