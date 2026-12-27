use super::*;

#[pyclass]
pub(super) struct MediaPipeFaceLandmarker(Worker<shrimply_mediapipe::MediaPipeFaceLandmarker>);

#[pymethods]
impl MediaPipeFaceLandmarker {
    #[new]
    fn new(
        py: Python<'_>,
        device: i32,
        cache: PathBuf,
        weights: PathBuf,
        expression: Vec<usize>,
        pose: Vec<usize>,
    ) -> PyResult<Self> {
        Worker::new(py, move || {
            shrimply_mediapipe::MediaPipeFaceLandmarker::new(
                device,
                &cache,
                &weights,
                &expression,
                &pose,
            )
        })
        .map(Self)
    }
    fn reconstruct<'py>(
        &self,
        py: Python<'py>,
        pixels: pyo3::pybacked::PyBackedBytes,
        width: usize,
        height: usize,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let out = self
            .0
            .call(py, move |m| m.reconstruct(&pixels, width, height))?;
        Ok(PyBytes::new(py, bytemuck::cast_slice(&out)))
    }
}
