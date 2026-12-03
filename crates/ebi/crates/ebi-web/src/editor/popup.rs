use crate::{Player, acquire_frame, validate_surface_size};
use ebi_core::{Color, Element, Font, Fraction, Geometry, Layout, Number, Unit, Vec2};
use ebi_editor::{Hover, LintSeverity};
use ebi_render::{GpuRenderer, Options, Renderer, wgpu};
use serde::Deserialize;
use wasm_bindgen::JsError;
use web_sys::HtmlCanvasElement;

#[derive(Deserialize)]
pub(super) struct Request {
    pub offset: usize,
    anchor: [f64; 3],
    width: u32,
    vertical: [f64; 2],
    scale: f64,
    dark: bool,
}

pub(super) struct Popup {
    canvas: HtmlCanvasElement,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    configuration: wgpu::SurfaceConfiguration,
    renderer: Renderer,
    gpu: Option<GpuRenderer>,
}

impl Popup {
    pub fn new(canvas: HtmlCanvasElement, player: &Player) -> Result<Self, JsError> {
        let surface = player
            ._instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
            .map_err(|error| JsError::new(&format!("Create editor popup surface: {error}")))?;
        let device = player.device.clone();
        let queue = player.queue.clone();
        let mut configuration = player.configuration.clone();
        configuration.width = 1;
        configuration.height = 1;
        surface.configure(&device, &configuration);
        Ok(Self {
            canvas,
            surface,
            device,
            queue,
            configuration,
            renderer: Renderer::default(),
            gpu: None,
        })
    }

    pub fn show(&mut self, request: Request, hover: Hover<'_>) -> Result<bool, JsError> {
        let width = request.width;
        let [viewport_top, viewport_bottom] = request.vertical;
        let height = (viewport_bottom - viewport_top).floor();
        const PAD: u32 = 10;
        const GAP: f64 = 4.0;
        if width <= PAD * 2 || height <= f64::from(PAD * 2) {
            self.hide();
            return Ok(true);
        }
        let color = |light, dark| {
            Color::parse(if request.dark { dark } else { light }).expect("popup palette")
        };
        let foreground = color("#202023", "#ffffff");
        let background = color("#ffffff", "#36363a");
        let muted = color("#646469", "#b7b7be");
        let diagnostic = hover.diagnostic.map(|mark| {
            let fill = match mark.severity {
                LintSeverity::Error => color("#c01c28", "#ff7b63"),
                LintSeverity::Warning => color("#985c00", "#f6d32d"),
                LintSeverity::Unused => muted.clone(),
            };
            (mark.message.as_str(), "sans-serif", fill)
        });
        let sections = [
            diagnostic,
            hover
                .signature
                .as_deref()
                .map(|text| (text, "monospace", foreground)),
            (!hover.documentation.is_empty()).then_some((hover.documentation, "sans-serif", muted)),
        ];
        let mut labels = Vec::new();
        let mut content_width: f64 = 0.0;
        let pad = f64::from(PAD);
        let mut content_y = pad;
        for (index, (text, family, fill)) in sections.into_iter().flatten().enumerate() {
            let empty = Vec2::zero(Unit::Length);
            let mut label = element(
                index.to_string(),
                Geometry::Text {
                    text: text.into(),
                    font: Font::from(vec![family.to_owned()]),
                    size: 13.into(),
                    outline: Default::default(),
                    bounds: ebi_core::verify::Bounds {
                        min: empty,
                        max: empty,
                    },
                    pending: true,
                    edit: None,
                },
                fill,
            );
            label.layout.text.white_space = Some(ebi_core::text::WhiteSpace::PreWrap);
            label.layout.text.overflow_wrap = Some(ebi_core::text::OverflowWrap::Anywhere);
            label.layout.text.width = Some(Fraction::from(width.min(480) - PAD * 2));
            if let Err(error) = ebi_data::font::resolve_pending(&mut label) {
                if text.is_ascii() {
                    return Err(JsError::new(&error));
                }
                if let Geometry::Text { text, pending, .. } =
                    std::sync::Arc::make_mut(&mut label.geometry)
                {
                    let mut escaped = String::with_capacity(text.len());
                    for character in text.chars() {
                        if character.is_ascii() {
                            escaped.push(character);
                        } else {
                            escaped.extend(character.escape_unicode());
                        }
                    }
                    *text = escaped.into();
                    *pending = true;
                }
                ebi_data::font::resolve_pending(&mut label)
                    .map_err(|error| JsError::new(&error))?;
            }
            let Geometry::Text { bounds, .. } = label.geometry.as_ref() else {
                unreachable!()
            };
            content_width = content_width.max(bounds.max.values[0] - bounds.min.values[0]);
            label.position.values = [pad - bounds.min.values[0], content_y - bounds.min.values[1]];
            content_y += (bounds.max.values[1] - bounds.min.values[1]).max(13.0) + GAP;
            labels.push(label);
        }
        let width = f64::from(width);
        let box_width = (content_width + 2.0 * pad).ceil().min(width);
        let box_height = (content_y - GAP + pad).ceil().min(height);
        let [x, top, bottom] = request.anchor;
        let left = x.clamp(0.0, width - box_width);
        let top = if bottom + GAP + box_height <= viewport_bottom {
            bottom + GAP
        } else if top - GAP - box_height >= viewport_top {
            top - GAP - box_height
        } else {
            viewport_bottom - box_height
        };
        let mut panel = element(
            "popup".into(),
            Geometry::Box {
                children: Default::default(),
                radius: Fraction::from(8).into(),
            },
            background,
        );
        panel.layout.width = Some(length(box_width));
        panel.layout.height = Some(length(box_height));
        panel.stroke = Some(ebi_core::paint::Stroke {
            paint: color("#cdcdcf", "#57575c").into(),
            width: 1.into(),
        });
        labels.insert(0, panel);
        let [pixels_x, pixels_y] =
            [box_width, box_height].map(|length| (length * request.scale).round() as u32);
        validate_surface_size(&self.device, pixels_x, pixels_y)?;
        let _ = self.canvas.set_attribute(
            "style",
            &format!("left:{left}px;top:{top}px;width:{box_width}px;height:{box_height}px"),
        );
        if (pixels_x, pixels_y) != (self.configuration.width, self.configuration.height) {
            self.configuration.width = pixels_x;
            self.configuration.height = pixels_y;
            self.surface.configure(&self.device, &self.configuration);
        }
        self.canvas.set_hidden(false);
        match self.draw(&labels, [box_width as u32, box_height as u32]) {
            Ok(true) => {
                let _ = self.canvas.set_attribute("aria-label", &hover.text());
                Ok(true)
            }
            result => {
                self.hide();
                result
            }
        }
    }

    pub fn hide(&self) {
        self.canvas.set_hidden(true);
        let _ = self.canvas.remove_attribute("aria-label");
    }

    fn draw(&mut self, elements: &[Element], size: [u32; 2]) -> Result<bool, JsError> {
        let Some(texture) = acquire_frame(&self.surface, &self.device, &self.configuration)? else {
            return Ok(false);
        };
        let recording = self
            .renderer
            .record_overlay(
                elements,
                &Options {
                    width: self.configuration.width,
                    height: self.configuration.height,
                    logical_width: size[0].into(),
                    logical_height: size[1].into(),
                    max_pixels: 16_777_216,
                    max_work: 67_108_864,
                    encode_png: false,
                },
            )
            .map_err(|error| JsError::new(&error))?;
        let view = texture.texture.create_view(&Default::default());
        self.gpu
            .get_or_insert_with(|| {
                GpuRenderer::new(
                    self.device.clone(),
                    self.queue.clone(),
                    self.configuration.format,
                )
            })
            .render(&recording, &view)
            .map_err(|error| JsError::new(&error))?;
        self.queue.present(texture);
        Ok(true)
    }
}

fn element(id: String, geometry: Geometry, fill: Color) -> Element {
    Element {
        id,
        geometry: geometry.into(),
        position: Vec2::zero(Unit::Length),
        rotation: 0.into(),
        scale: 1.into(),
        opacity: 1.into(),
        fill: fill.into(),
        stroke: None,
        reveal: Default::default(),
        horizontal: Default::default(),
        layout: Layout::default(),
    }
}

fn length(pixels: f64) -> Number {
    Number {
        value: Fraction::from(pixels),
        unit: Unit::Length,
    }
}
