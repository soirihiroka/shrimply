//! Present browser editor primitives and cached browser glyphs through Ika.
use crate::{
    Graphics, acquire_frame, browser_instance, browser_surface, request_adapter, request_device,
    validate_surface_size,
};
use ebi_core::cache::Cache;
use ebi_render::wgpu;
use ika::{
    draw::{self, Corners, StrokeOptions},
    gpu::canvas::{Bitmap, Canvas},
};
use panko::{Affine2, Color, Vec2};
use std::{cell::RefCell, rc::Rc, sync::Arc};
use wasm_bindgen::prelude::*;

type Glyphs = Cache<String, Bitmap>;

#[wasm_bindgen]
pub struct EditorGpu {
    adapter: wgpu::Adapter,
    format: wgpu::TextureFormat,
    graphics: Rc<RefCell<Graphics>>,
    glyphs: Rc<RefCell<Glyphs>>,
}

#[wasm_bindgen]
impl EditorGpu {
    pub async fn create(probe: web_sys::HtmlCanvasElement) -> Result<EditorGpu, JsError> {
        let instance = browser_instance();
        let adapter = request_adapter(&instance).await?;
        let (_, configuration) = browser_surface(&instance, &adapter, probe)?;
        let (device, queue) = request_device(&adapter).await?;
        let format = configuration.format;
        Ok(Self {
            adapter,
            format,
            graphics: Rc::new(RefCell::new(Graphics::new(instance, device, queue, format))),
            glyphs: Rc::new(RefCell::new(Cache::new(16 * 1024 * 1024, 4096))),
        })
    }

    pub fn attach(&self, element: web_sys::HtmlCanvasElement) -> Result<EditorCanvas, JsError> {
        let graphics = self.graphics.borrow();
        graphics.playback.ready()?;
        let (surface, configuration) =
            browser_surface(&graphics._instance, &self.adapter, element)?;
        if configuration.format != self.format {
            return Err(JsError::new(
                "The WebGPU editor canvas uses a different surface format",
            ));
        }
        validate_surface_size(&graphics.device, configuration.width, configuration.height)?;
        surface.configure(&graphics.device, &configuration);
        Ok(EditorCanvas {
            surface,
            configuration,
            graphics: self.graphics.clone(),
            glyphs: self.glyphs.clone(),
            canvas: None,
        })
    }
}

#[wasm_bindgen]
pub struct EditorCanvas {
    surface: wgpu::Surface<'static>,
    configuration: wgpu::SurfaceConfiguration,
    graphics: Rc<RefCell<Graphics>>,
    glyphs: Rc<RefCell<Glyphs>>,
    canvas: Option<Canvas>,
}

#[wasm_bindgen]
impl EditorCanvas {
    pub fn begin(&mut self, width: u32, height: u32, scale: f32) -> Result<(), JsError> {
        let graphics = self.graphics.borrow();
        graphics.playback.ready()?;
        if (width, height) != (self.configuration.width, self.configuration.height) {
            validate_surface_size(&graphics.device, width, height)?;
            self.configuration.width = width;
            self.configuration.height = height;
            self.surface
                .configure(&graphics.device, &self.configuration);
        }
        let canvas = Canvas::new([width, height]);
        canvas.transform(Affine2::from_scale(Vec2::splat(scale)));
        self.canvas = Some(canvas);
        Ok(())
    }

    pub fn clip(&self, left: f32, width: f32, height: f32) {
        let canvas = self.canvas();
        canvas.save();
        canvas.clip_rect(
            draw::rect([left, 0., left + width, height]),
            Corners::Round(0.),
        );
    }

    pub fn end_clip(&self) {
        self.canvas().restore();
    }

    pub fn rect(&self, bounds: &[f32], rgba: &[u8], outline: bool) {
        let bounds = rectangle(bounds);
        if outline {
            self.canvas().stroke(
                &draw::rounded_rect(bounds, 0.),
                color(rgba),
                StrokeOptions::default(),
            );
        } else {
            self.canvas().rect(bounds, Corners::Round(0.), color(rgba));
        }
    }

    pub fn chevron(&self, points: &[f32], rgba: &[u8]) {
        let [x, y, mx, my, ex, ey] = *points else {
            return;
        };
        let mut path = draw::Path::builder();
        path.begin([x, y].into());
        path.line_to([mx, my].into());
        path.line_to([ex, ey].into());
        path.end(false);
        self.canvas().stroke(
            &path.build(),
            color(rgba),
            StrokeOptions::default().with_line_width(1.25),
        );
    }

    pub fn glyph(&self, key: &str, bounds: &[f32]) -> bool {
        let Some(bitmap) = self.glyphs.borrow_mut().get(&key.to_owned()) else {
            return false;
        };
        self.canvas().image(rectangle(bounds), &bitmap, 1.);
        true
    }

    pub fn upload_glyph(
        &self,
        key: String,
        bounds: &[f32],
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    ) -> Result<(), JsError> {
        let bytes = pixels.len();
        let bitmap = Bitmap::new([width, height], pixels).map_err(|error| JsError::new(&error))?;
        self.canvas().image(rectangle(bounds), &bitmap, 1.);
        self.glyphs
            .borrow_mut()
            .insert(key, Arc::new(bitmap), bytes);
        Ok(())
    }

    pub fn present(&mut self) -> Result<bool, JsError> {
        let mut graphics = self.graphics.borrow_mut();
        let Some(texture) = acquire_frame(&self.surface, &graphics, &self.configuration)? else {
            return Ok(false);
        };
        let canvas = self.canvas.take().expect("begun WebGPU editor frame");
        let view = texture.texture.create_view(&Default::default());
        graphics
            .gpu
            .render_canvas(&canvas, &view)
            .map_err(|error| JsError::new(&error))?;
        graphics.queue.present(texture);
        Ok(true)
    }
}

impl EditorCanvas {
    fn canvas(&self) -> &Canvas {
        self.canvas.as_ref().expect("begun WebGPU editor frame")
    }
}

fn rectangle(bounds: &[f32]) -> draw::Rect {
    let [x, y, width, height] = *bounds else {
        panic!("editor rectangle requires four coordinates")
    };
    draw::rect([x, y, x + width, y + height])
}

fn color(rgba: &[u8]) -> Color {
    Color::from(Color::<u8>::from(
        <[u8; 4]>::try_from(rgba).expect("editor color requires RGBA"),
    ))
}
