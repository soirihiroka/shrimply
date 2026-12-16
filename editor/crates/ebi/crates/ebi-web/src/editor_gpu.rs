//! Host the same Nori editor surface as the desktop editor.
use crate::{CanvasSurface, Graphics, editor::CodeEditor, js_err};
use ika::gpu::canvas::Canvas;
use panko::{Affine2, Vec2};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::prelude::*;

type SharedGraphics = Rc<RefCell<Graphics>>;

#[wasm_bindgen]
pub struct EditorGpu {
    shared: Option<(wgpu::Adapter, SharedGraphics)>,
}

#[wasm_bindgen]
impl EditorGpu {
    pub async fn create() -> Result<EditorGpu, JsError> {
        // WebGPU can share a single device. WebGL contexts belong to each canvas.
        let shared = if cfg!(feature = "webgl") {
            None
        } else {
            let (adapter, _, graphics) =
                Graphics::connect(crate::detached_canvas()?, false).await?;
            Some((adapter, Rc::new(RefCell::new(graphics))))
        };
        Ok(Self { shared })
    }

    // Release the wasm-bindgen borrow before awaiting a canvas. A docs page
    // can be unmounted and free its EditorGpu while the device is pending.
    pub fn attach(&self, element: web_sys::HtmlCanvasElement) -> js_sys::Promise {
        let shared = self.shared.clone();
        wasm_bindgen_futures::future_to_promise(async move {
            let (surface, graphics) = if let Some((adapter, shared)) = shared {
                let graphics = shared.borrow();
                graphics.playback.ready()?;
                let (w, h) = (element.width(), element.height());
                let surface = CanvasSurface::new(
                    CanvasSurface::create(&graphics.instance, element)?,
                    &adapter,
                    w,
                    h,
                )?;
                surface.configure(&graphics.device)?;
                drop(graphics);
                (surface, shared)
            } else {
                let (_, surface, graphics) = Graphics::connect(element, true).await?;
                (surface, Rc::new(RefCell::new(graphics)))
            };
            Ok(EditorCanvas { surface, graphics }.into())
        })
    }
}

#[wasm_bindgen]
pub struct EditorCanvas {
    surface: CanvasSurface,
    graphics: SharedGraphics,
}

#[wasm_bindgen]
impl EditorCanvas {
    pub fn draw(
        &mut self,
        model: &mut CodeEditor,
        width: u32,
        height: u32,
        scale: f32,
        dark: bool,
    ) -> Result<Vec<f32>, JsError> {
        let mut graphics = self.graphics.borrow_mut();
        self.surface.resize(&graphics, width, height)?;
        let canvas = Canvas::new([width, height]);
        canvas.transform(Affine2::from_scale(Vec2::splat(scale)));
        let editor = &mut model.0;
        editor.themed_viewport(
            width as f32 / scale,
            height as f32 / scale,
            nori_theme::ResolvedTheme::new(nori_theme::Style::Adwaita, dark),
            13.,
        );
        let caret = editor.selected_text().is_empty() && editor.composition_utf16().is_none();
        let mut animating = editor
            .draw(&canvas, None, f32::from(caret), 0.)
            .map_err(js_err)?;
        let indicators = editor.draw_indicators(&canvas, |_| animating = true);
        editor.draw_completion(&canvas).map_err(js_err)?;
        let retry = self
            .surface
            .present(&mut graphics, |gpu, view| gpu.render_canvas(&canvas, view))?
            .is_none();
        let rect = editor.caret_rect();
        Ok(vec![
            rect.left(),
            rect.top(),
            rect.width(),
            rect.height(),
            f32::from(animating || indicators || retry),
        ])
    }
}
