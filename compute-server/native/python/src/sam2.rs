use super::*;
use shrimply_sam2::Sam2 as Model;

#[pyclass]
pub(super) struct Sam2(Worker<Model>);
#[pymethods]
impl Sam2 {
    #[new]
    fn new(
        py: Python<'_>,
        device: i32,
        cache: PathBuf,
        config: PathBuf,
        weights: PathBuf,
    ) -> PyResult<Self> {
        Worker::new(py, move || Model::new(device, &cache, &config, &weights)).map(Self)
    }
    #[pyo3(signature=(rgb, points, rewind, terminal=false))]
    fn frame<'py>(
        &self,
        py: Python<'py>,
        rgb: pyo3::pybacked::PyBackedBytes,
        points: Vec<(f32, f32, usize)>,
        rewind: bool,
        terminal: bool,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let out = self.0.call(py, move |model| {
            model.frame(&rgb, &points, rewind, terminal)
        })?;
        Ok(PyBytes::new(py, &out))
    }
    fn reset(&self, py: Python<'_>) -> PyResult<()> {
        self.0.call(py, |model| {
            model.reset();
            Ok(())
        })
    }
}
