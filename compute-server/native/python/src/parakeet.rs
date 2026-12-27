use super::*;

#[pyclass]
pub(super) struct Parakeet(Worker<shrimply_parakeet::Parakeet>);
#[pymethods]
impl Parakeet {
    #[new]
    fn new(
        py: Python<'_>,
        device: i32,
        cache: PathBuf,
        path: PathBuf,
        precision: String,
    ) -> PyResult<Self> {
        Worker::new(py, move || {
            shrimply_parakeet::Parakeet::new(device, &cache, &path, &precision)
        })
        .map(Self)
    }
    fn transcribe(&self, py: Python<'_>, features: &[u8]) -> PyResult<(Vec<usize>, Vec<usize>)> {
        let features = floats(features)?;
        self.0.call(py, move |m| m.transcribe(&features))
    }
}
