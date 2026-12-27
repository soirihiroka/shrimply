use super::*;
use shrimply_vggt::Vggt as Model;
type Output<'py> = (
    Bound<'py, PyBytes>,
    Bound<'py, PyBytes>,
    Bound<'py, PyBytes>,
    Option<f32>,
);

#[pyclass]
pub(super) struct Vggt(Worker<Model>);
#[pymethods]
impl Vggt {
    #[new]
    fn new(py: Python<'_>, device: i32, cache: PathBuf, weights: PathBuf) -> PyResult<Self> {
        Worker::new(py, move || Model::new(device, &cache, &weights)).map(Self)
    }
    fn predict<'py>(
        &self,
        py: Python<'py>,
        pixels: &[u8],
        batch: usize,
        height: usize,
        width: usize,
        compare: bool,
    ) -> PyResult<Output<'py>> {
        let pixels = floats(pixels)?;
        let out = self.0.call(py, move |m| {
            m.predict(&pixels, batch, height, width, compare)
        })?;
        let bytes = |values: &[f32]| PyBytes::new(py, bytemuck::cast_slice(values));
        Ok((
            bytes(&out.pose),
            bytes(&out.depth),
            bytes(&out.confidence),
            out.similarity,
        ))
    }
}
