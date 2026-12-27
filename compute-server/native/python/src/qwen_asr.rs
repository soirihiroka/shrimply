use super::*;

#[pyclass]
pub(super) struct QwenAsr(Worker<shrimply_qwen_asr::QwenAsr>);
#[pymethods]
impl QwenAsr {
    #[new]
    fn new(
        py: Python<'_>,
        device: i32,
        cache: PathBuf,
        path: PathBuf,
        precision: String,
    ) -> PyResult<Self> {
        Worker::new(py, move || {
            shrimply_qwen_asr::QwenAsr::new(device, &cache, &path, &precision)
        })
        .map(Self)
    }
    fn generate(&self, py: Python<'_>, features: &[u8], ids: Vec<usize>) -> PyResult<Vec<usize>> {
        let features = floats(features)?;
        self.0.call(py, move |m| m.generate(&features, &ids))
    }
    fn align(&self, py: Python<'_>, features: &[u8], ids: Vec<usize>) -> PyResult<Vec<f32>> {
        let features = floats(features)?;
        self.0.call(py, move |m| m.align(&features, &ids))
    }
}
