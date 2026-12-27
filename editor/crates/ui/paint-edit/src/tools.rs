use crate::PaintPreviewState;
use nori_signals::{ReadSignal, Runtime, WriteSignal};
use std::cell::Ref;

/// The canvas, keyboard commands and toolbar all observe the same tool selection.
#[derive(Clone)]
pub struct PaintTools {
    state: ReadSignal<PaintPreviewState>,
    set: WriteSignal<PaintPreviewState>,
}

impl PaintTools {
    pub fn new(runtime: &Runtime) -> Self {
        let (state, set) = runtime.create_signal(PaintPreviewState::default());
        Self { state, set }
    }

    pub fn read(&self) -> Ref<'_, PaintPreviewState> {
        self.state.read()
    }

    pub fn edit<R>(&self, edit: impl FnOnce(&mut PaintPreviewState) -> R) -> R {
        self.set.edit(edit)
    }
}
