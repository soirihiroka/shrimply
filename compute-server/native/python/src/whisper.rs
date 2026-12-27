use super::*;

#[pyclass]
pub(super) struct Whisper(Worker<shrimply_whisper::Whisper>);
#[pymethods]
impl Whisper {
    #[new]
    fn new(
        py: Python<'_>,
        device: i32,
        cache: PathBuf,
        path: PathBuf,
        precision: String,
    ) -> PyResult<Self> {
        Worker::new(py, move || {
            shrimply_whisper::Whisper::new(device, &cache, &path, &precision)
        })
        .map(Self)
    }
    fn transcribe(
        &self,
        py: Python<'_>,
        features: &[u8],
    ) -> PyResult<Vec<shrimply_whisper::Segment>> {
        let features = floats(features)?;
        self.0.call(py, move |m| m.transcribe(&features))
    }
}
