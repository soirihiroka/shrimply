use crate::{Player, acquire_frame, validate_surface_size};
use ebi_core::{
    Color, Element, Font, Fraction, Geometry, Layout, Number, Unit, Vec2,
    code::{Document, Language, view},
    text::{OverflowWrap, Recipe, WhiteSpace},
};
use ebi_editor::{DisplayText, Hover, LintSeverity};
use ebi_lang::parser::signature_highlights;
use ebi_render::{GpuRenderer, Options, Renderer, wgpu};
use serde::Deserialize;
use std::sync::Arc;
use wasm_bindgen::{JsCast, JsError};
use web_sys::{HtmlCanvasElement, HtmlElement};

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
    host: HtmlElement,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    configuration: wgpu::SurfaceConfiguration,
    renderer: Renderer,
    gpu: Option<GpuRenderer>,
    labels: Vec<Element>,
    size: [u32; 2],
    offset: Option<usize>,
}

impl Popup {
    pub fn new(canvas: HtmlCanvasElement, player: &Player) -> Result<Self, JsError> {
        let host = canvas
            .parent_element()
            .and_then(|element| element.dyn_into::<HtmlElement>().ok())
            .ok_or_else(|| JsError::new("The editor popup needs a scroll container"))?;
        let surface = player
            ._instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|error| JsError::new(&format!("Create editor popup surface: {error}")))?;
        let device = player.device.clone();
        let queue = player.queue.clone();
        let mut configuration = player.configuration.clone();
        configuration.width = 1;
        configuration.height = 1;
        surface.configure(&device, &configuration);
        Ok(Self {
            host,
            surface,
            device,
            queue,
            configuration,
            renderer: Renderer::default(),
            gpu: None,
            labels: Vec::new(),
            size: [1, 1],
            offset: None,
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
        let background = color("#ffffff", "#36363a");
        let [r, g, b] = DisplayText::inlay_color(request.dark);
        let muted =
            Color([r, g, b, u8::MAX].map(|channel| Fraction::new(u64::from(channel), 255u64)));
        let mut labels = Vec::new();
        let mut content_width: f64 = 0.0;
        let pad = f64::from(PAD);
        let mut content_y = pad;
        let text_width = width.min(480) - PAD * 2;
        let header_height = if let Some(signature) = &hover.signature {
            let prepared = signature_layout(signature, text_width, request.dark)?;
            let [width, height] = prepared.size;
            content_width = width + pad;
            for token in prepared.tokens {
                let mut run = (*token.element).clone();
                let Geometry::Text { bounds, .. } = run.geometry.as_ref() else {
                    unreachable!()
                };
                run.position = token.position;
                run.position.values[0] += pad * 1.5 - bounds.min.values[0];
                run.position.values[1] += content_y + pad * 0.5 - bounds.min.values[1];
                labels.push(run);
            }
            let height = height + pad;
            content_y += height + GAP;
            Some(height)
        } else {
            None
        };
        let diagnostic = hover.diagnostic.map(|mark| {
            let fill = match mark.severity {
                LintSeverity::Error => color("#c01c28", "#ff7b63"),
                LintSeverity::Warning => color("#985c00", "#f6d32d"),
                LintSeverity::Unused => muted.clone(),
            };
            (mark.message.as_str(), fill)
        });
        let documentation = (!hover.documentation.is_empty())
            .then_some((hover.documentation, color("#343438", "#dedee2")));
        for (index, (text, fill)) in [diagnostic, documentation]
            .into_iter()
            .flatten()
            .enumerate()
        {
            let mut label = text_label(index, text, fill, text_width)?;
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
        let content_height = (content_y - GAP + pad).ceil();
        let box_height = content_height.min(height).min(320.0);
        let [x, top, bottom] = request.anchor;
        let overflow = content_height - box_height;
        let outer_width = (box_width + if overflow > 0.0 { 8.0 } else { 0.0 }).min(width);
        let left = x.clamp(0.0, width - outer_width);
        let top = if bottom + GAP + box_height <= viewport_bottom {
            bottom + GAP
        } else if top - GAP - box_height >= viewport_top {
            top - GAP - box_height
        } else {
            viewport_bottom - box_height
        };
        let _ = self.host.set_attribute(
            "style",
            &format!("left:{left}px;top:{top}px;width:{outer_width}px;height:{box_height}px;--hover-overflow:{overflow}px"),
        );
        self.host.set_hidden(false);
        if self.offset != Some(request.offset) {
            self.host.set_scroll_top(0);
        }
        let box_width = f64::from(self.host.client_width());
        if let Some(height) = header_height {
            let mut header = panel(
                "signature",
                box_width - 2.0 * pad,
                height,
                5,
                color("#f2f2f5", "#2b2b30"),
            );
            header.position.values = [pad, pad];
            labels.insert(0, header);
        }
        let mut panel = panel("popup", box_width, box_height, 8, background);
        panel.stroke = Some(ebi_core::paint::Stroke {
            paint: color("#cdcdcf", "#57575c").into(),
            width: 1.into(),
        });
        labels.insert(0, panel);
        let [pixels_x, pixels_y] =
            [box_width, box_height].map(|length| (length * request.scale).round() as u32);
        validate_surface_size(&self.device, pixels_x, pixels_y)?;
        if (pixels_x, pixels_y) != (self.configuration.width, self.configuration.height) {
            self.configuration.width = pixels_x;
            self.configuration.height = pixels_y;
            self.surface.configure(&self.device, &self.configuration);
        }
        self.labels = labels;
        self.size = [box_width as u32, box_height as u32];
        self.offset = Some(request.offset);
        match self.scroll() {
            Ok(true) => {
                let _ = self.host.set_attribute("aria-label", &hover.text());
                Ok(true)
            }
            result => {
                self.hide();
                result
            }
        }
    }

    pub fn hide(&mut self) {
        self.host.set_hidden(true);
        self.offset = None;
        let _ = self.host.remove_attribute("aria-label");
    }

    pub fn scroll(&mut self) -> Result<bool, JsError> {
        if self.host.hidden() {
            return Ok(true);
        }
        let scroll = f64::from(self.host.scroll_top());
        let mut labels = self.labels.clone();
        for label in labels.iter_mut().skip(1) {
            label.position.values[1] -= scroll;
        }
        self.draw(&labels, self.size)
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

fn signature_layout(
    signature: &str,
    width: u32,
    dark: bool,
) -> Result<ebi_data::code::view::Prepared, JsError> {
    let mut document = Document::read("signature.ebi", signature, Language::Ebi)
        .map_err(|error| JsError::new(&error))?;
    document.syntax_parsed = true;
    document.highlights = signature_highlights(signature).into();
    let styles = [
        ("text", "#202023", "#ffffff"),
        ("keyword", "#813d9c", "#dc8add"),
        ("operator", "#813d9c", "#dc8add"),
        ("function", "#1a5fb4", "#99c1f1"),
        ("variable", "#176c64", "#95ddd0"),
        ("type", "#9b366e", "#f1a7cf"),
        ("string", "#187247", "#8ff0a4"),
        ("number", "#984900", "#ffbe6f"),
    ];
    let mut options = view::Options::new(Font::from(vec!["monospace".into()]), 13.into());
    Arc::make_mut(&mut options.theme).styles = styles
        .into_iter()
        .map(|(name, light, dark_color)| {
            let fill =
                Color::parse(if dark { dark_color } else { light }).expect("signature palette");
            (
                name.into(),
                view::Style {
                    fill: Some(fill),
                    ..Default::default()
                },
            )
        })
        .collect();
    ebi_data::code::view::prepare_layout(
        "editor-signature",
        &document,
        &options,
        &Default::default(),
        &[],
        Recipe {
            white_space: WhiteSpace::PreWrap,
            overflow_wrap: OverflowWrap::Anywhere,
            width: Some(Fraction::from(width.saturating_sub(10).max(1))),
        },
    )
    .map_err(|error| JsError::new(&error))
}

fn text_label(index: usize, text: &str, fill: Color, width: u32) -> Result<Element, JsError> {
    let empty = Vec2::zero(Unit::Length);
    let mut label = element(
        format!("label-{index}"),
        Geometry::Text {
            text: text.into(),
            font: Font::from(vec!["sans-serif".into()]),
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
    label.layout.text.white_space = Some(WhiteSpace::PreWrap);
    label.layout.text.overflow_wrap = Some(OverflowWrap::Anywhere);
    label.layout.text.width = Some(Fraction::from(width));
    if let Err(error) = ebi_data::font::resolve_pending(&mut label) {
        if text.is_ascii() {
            return Err(JsError::new(&error));
        }
        if let Geometry::Text { text, pending, .. } = Arc::make_mut(&mut label.geometry) {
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
        ebi_data::font::resolve_pending(&mut label).map_err(|error| JsError::new(&error))?;
    }
    Ok(label)
}

fn panel(id: &str, width: f64, height: f64, radius: u32, fill: Color) -> Element {
    let mut element = element(
        id.into(),
        Geometry::Box {
            children: Default::default(),
            radius: Fraction::from(radius).into(),
        },
        fill,
    );
    element.layout.width = Some(length(width));
    element.layout.height = Some(length(height));
    element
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
