use super::*;
#[pyclass]
pub(super) struct QwenTts(Worker<shrimply_qwen_tts::Qwen>);
#[pymethods]
impl QwenTts {
    #[new]
    fn new(
        py: Python<'_>,
        device: i32,
        cache: PathBuf,
        path: PathBuf,
        precision: String,
    ) -> PyResult<Self> {
        Worker::new(py, move || {
            shrimply_qwen_tts::Qwen::new(device, &cache, &path, &precision)
        })
        .map(Self)
    }
    #[pyo3(signature=(request,sample=true,audio=None,mel=None))]
    fn synthesize<'py>(
        &self,
        py: Python<'py>,
        request: &str,
        sample: bool,
        audio: Option<&[u8]>,
        mel: Option<&[u8]>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let req = serde_json::from_str(request).map_err(|e| error(e.into()))?;
        let audio = floats(audio.unwrap_or_default())?;
        let mel = floats(mel.unwrap_or_default())?;
        let out = self
            .0
            .call(py, move |model| model.synthesize(&req, sample, audio, &mel))?;
        Ok(PyBytes::new(py, bytemuck::cast_slice(&out)))
    }
}
