use super::*;
use ika::gpu::canvas::Bitmap;
use nori_components::{
    ColorGradingState, ColorGradingValues, GradingAction,
    canvas::{Stroke, TextAnchor, ika_rect},
};

const PREVIEW_W: u32 = 320;
const PREVIEW_H: u32 = 164;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum PreviewWidth {
    Card,
    Medium,
    Wide,
}

impl PreviewWidth {
    pub const ALL: [Self; 3] = [Self::Card, Self::Medium, Self::Wide];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Card => "Card · 340px",
            Self::Medium => "Medium · 480px",
            Self::Wide => "Wide · 680px",
        }
    }

    pub const fn max_width(self) -> f32 {
        match self {
            Self::Card => 340.0,
            Self::Medium => 480.0,
            Self::Wide => 680.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum GradingDemoAction {
    Control(GradingAction),
    Width(PreviewWidth),
    Preset(usize),
    ToggleSplit,
    SplitWipe,
}

pub(super) struct Preset {
    pub name: &'static str,
    pub values: fn() -> ColorGradingValues,
}

pub(super) const PRESETS: &[Preset] = &[
    Preset {
        name: "Neutral",
        values: ColorGradingValues::default,
    },
    Preset {
        name: "Warm Film",
        values: || ColorGradingValues {
            kelvin: 6450.0,
            tint: 6.0,
            contrast: 1.14,
            highlights: -0.22,
            shadows: 0.16,
            saturation: 1.08,
            lift: [0.02, 0.01, -0.02],
            gamma: [1.04, 1.01, 0.94],
            gain: [1.08, 1.02, 0.90],
            ..Default::default()
        },
    },
    Preset {
        name: "Teal & Orange",
        values: || ColorGradingValues {
            kelvin: 5850.0,
            contrast: 1.22,
            midpoint: 0.46,
            saturation: 1.12,
            vibrance: 0.22,
            lift: [-0.08, 0.02, 0.06],
            gamma: [1.06, 0.99, 0.92],
            gain: [1.14, 1.02, 0.88],
            ..Default::default()
        },
    },
    Preset {
        name: "Moody Matte",
        values: || ColorGradingValues {
            kelvin: 4950.0,
            exposure: -0.25,
            contrast: 0.92,
            shadows: -0.18,
            highlights: -0.28,
            saturation: 0.78,
            lift: [0.03, 0.04, 0.06],
            gamma: [0.95, 0.98, 1.04],
            gain: [0.96, 0.98, 1.02],
            ..Default::default()
        },
    },
    Preset {
        name: "Skin Key",
        values: || ColorGradingValues {
            saturation: 1.35,
            vibrance: 0.25,
            gamma: [1.08, 1.01, 0.92],
            hue_center: 24.0,
            hue_range: 72.0,
            luma_min: 0.18,
            luma_max: 0.90,
            ..Default::default()
        },
    },
];

pub(super) struct GradingDemo {
    pub state: ColorGradingState,
    pub values: ColorGradingValues,
    pub width: PreviewWidth,
    pub split: bool,
    pub split_pos: f32,
    preview_rect: Option<Rect>,
    base_scene: Vec<[f32; 3]>,
    cached: Option<(ColorGradingValues, bool, bool, u32, Bitmap)>,
}

impl Default for GradingDemo {
    fn default() -> Self {
        Self {
            state: ColorGradingState::new(),
            values: ColorGradingValues::default(),
            width: PreviewWidth::Wide,
            split: true,
            split_pos: 0.5,
            preview_rect: None,
            base_scene: build_reference_scene(),
            cached: None,
        }
    }
}

impl GradingDemo {
    fn preview_height(available_width: f32) -> f32 {
        (available_width * 0.42).clamp(150.0, 224.0)
    }

    pub fn height(&self, theme: &impl Theme, available_width: f32) -> f32 {
        let card_w = self.width.max_width().min(available_width);
        let preview_h = Self::preview_height(available_width);
        // Header + width switcher + preview + presets + component
        24.0 + 32.0 + 12.0 + preview_h + 12.0 + 32.0 + 14.0 + self.state.height(theme, card_w)
    }

    pub fn activate(&mut self, action: GradingDemoAction) -> Option<String> {
        match action {
            GradingDemoAction::Control(inner) => {
                self.state.activate(&mut self.values, inner);
                Some(match inner {
                    GradingAction::Tab(t) => format!("Color Grading · {}", t.title()),
                    GradingAction::ToggleBypass => {
                        if self.state.bypassed {
                            "Color Grading · Bypassed".into()
                        } else {
                            "Color Grading · Active".into()
                        }
                    }
                    GradingAction::ResetAll => "Color Grading · Reset".into(),
                    _ => "Color Grading".into(),
                })
            }
            GradingDemoAction::Width(w) => {
                self.width = w;
                Some(format!("Color Grading · {}", w.label()))
            }
            GradingDemoAction::Preset(idx) => {
                if let Some(preset) = PRESETS.get(idx) {
                    self.values = (preset.values)();
                    self.state.bypassed = false;
                    Some(format!("Preset: {}", preset.name))
                } else {
                    None
                }
            }
            GradingDemoAction::ToggleSplit => {
                self.split = !self.split;
                Some(if self.split {
                    "Preview · Before / After Split".into()
                } else {
                    "Preview · Full Graded".into()
                })
            }
            GradingDemoAction::SplitWipe => None,
        }
    }

    pub fn press(&mut self, action: GradingDemoAction, point: Vec2, shift: bool) -> bool {
        match action {
            GradingDemoAction::Control(inner) => {
                self.state.press(&mut self.values, inner, point, shift)
            }
            GradingDemoAction::SplitWipe => self.drag_split(point),
            _ => false,
        }
    }

    pub fn drag(&mut self, action: GradingDemoAction, point: Vec2, shift: bool) -> bool {
        match action {
            GradingDemoAction::Control(inner) => {
                self.state.drag(&mut self.values, inner, point, shift)
            }
            GradingDemoAction::SplitWipe => self.drag_split(point),
            _ => false,
        }
    }

    pub fn release(&mut self) {
        self.state.release();
    }

    pub fn apply_slider(&mut self, action: GradingDemoAction, fraction: f32) -> bool {
        match action {
            GradingDemoAction::Control(inner) => {
                self.state.apply_slider(&mut self.values, inner, fraction)
            }
            _ => false,
        }
    }

    pub fn arrow_key(&mut self, action: GradingDemoAction, dx: f32, dy: f32, shift: bool) -> bool {
        match action {
            GradingDemoAction::Control(inner) => {
                self.state.arrow_key(&mut self.values, inner, dx, dy, shift)
            }
            _ => false,
        }
    }

    pub fn reset_focused(&mut self, action: GradingDemoAction) -> bool {
        match action {
            GradingDemoAction::Control(inner) => self.state.reset_focused(&mut self.values, inner),
            _ => false,
        }
    }

    fn drag_split(&mut self, point: Vec2) -> bool {
        let Some(rect) = self.preview_rect else {
            return false;
        };
        if !self.split {
            self.split = true;
        }
        self.split_pos = ((point.x - rect.left()) / rect.width().max(1.0)).clamp(0.05, 0.95);
        true
    }

    fn preview_bitmap(&mut self) -> &Bitmap {
        let split_quant = (self.split_pos * PREVIEW_W as f32).round() as u32;
        let hit = self.cached.as_ref().is_some_and(|(v, b, s, q, _)| {
            *v == self.values && *b == self.state.bypassed && *s == self.split && *q == split_quant
        });
        if !hit {
            let mut pixels = vec![0u8; (PREVIEW_W * PREVIEW_H * 4) as usize];
            let wb = kelvin_tint_gains(self.values.kelvin, self.values.tint);
            let active = !self.state.bypassed;
            for y in 0..PREVIEW_H {
                for x in 0..PREVIEW_W {
                    let i = (y * PREVIEW_W + x) as usize;
                    let src = self.base_scene[i];
                    let apply = active && (!self.split || x >= split_quant);
                    let rgb = if apply {
                        grade_pixel(src, &self.values, wb)
                    } else {
                        src
                    };
                    let o = i * 4;
                    pixels[o] = (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8;
                    pixels[o + 1] = (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8;
                    pixels[o + 2] = (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8;
                    pixels[o + 3] = 255;
                }
            }
            let bitmap = Bitmap::new([PREVIEW_W, PREVIEW_H], pixels).expect("valid preview bitmap");
            self.cached = Some((
                self.values,
                self.state.bypassed,
                self.split,
                split_quant,
                bitmap,
            ));
        }
        &self.cached.as_ref().expect("preview bitmap populated").4
    }

    pub fn draw(
        &mut self,
        ui: &mut Frame<'_, Action, ResolvedTheme>,
        x0: f32,
        mut y: f32,
        content_width: f32,
    ) {
        let colors = ui.colors();
        let muted = colors.foreground.alpha_multiply(colors.dim_opacity);

        // Section heading + width simulator toggle
        ui.draw(
            Label::new("Color Grading · Drag wheels, hold Shift for fine, double-click to reset")
                .font(FontId::supporting().semibold())
                .color(muted),
            Rect::from_xywh(x0, y, content_width, 20.0),
        );
        y += 24.0;

        let split_btn_w = 88.0;
        let width_bar_w = (content_width - split_btn_w - 8.0).max(160.0);
        ui.draw(
            ToggleGroup::new(
                PreviewWidth::ALL.into_iter().map(|w| {
                    (
                        Button::new(w.label(), Action::Grading(GradingDemoAction::Width(w))),
                        Icon::new("sidebar-show-symbolic"),
                    )
                }),
                self.width.index(),
            )
            .tabs(),
            Rect::from_xywh(x0, y, width_bar_w, 32.0),
        );
        ui.draw(
            Button::new(
                if self.split { "Split" } else { "Full" },
                Action::Grading(GradingDemoAction::ToggleSplit),
            )
            .style(if self.split {
                ButtonStyle::PRIMARY
            } else {
                ButtonStyle::SURFACE
            })
            .leading(Icon::new("view-dual-symbolic")),
            Rect::from_xywh(x0 + content_width - split_btn_w, y, split_btn_w, 32.0),
        );
        y += 44.0;

        // Live GPU-composited graded preview frame with interactive Before/After wipe
        let preview_h = Self::preview_height(content_width);
        let preview_rect = Rect::from_xywh(x0, y, content_width, preview_h);
        self.preview_rect = Some(ui.surface_bounds(preview_rect));
        let split = self.split;
        let split_pos = self.split_pos;
        let bypassed = self.state.bypassed;
        let bitmap = self.preview_bitmap().clone();

        ui.interactive_control(
            (
                Action::Grading(GradingDemoAction::SplitWipe),
                "Graded preview (drag to compare before and after)",
                Role::Slider,
            ),
            preview_rect,
            false,
            false,
            4.0,
            |ui, _state| {
                let radius = colors.corner_radius;
                ui.with_rounded_clip(preview_rect, radius, |ui| {
                    ui.painter
                        .canvas()
                        .image(ika_rect(preview_rect), &bitmap, 1.0);
                    if split && !bypassed {
                        let sx = preview_rect.left() + preview_rect.width() * split_pos;
                        ui.painter.line_segment(
                            [
                                vec2(sx, preview_rect.top()),
                                vec2(sx, preview_rect.bottom()),
                            ],
                            Stroke::new(2.0, Color::<f32>::WHITE.alpha_multiply(0.9)),
                        );
                        let handle = vec2(sx, preview_rect.center().y);
                        ui.painter.circle_filled(
                            handle,
                            10.0,
                            Color::<f32>::BLACK.alpha_multiply(0.45),
                        );
                        ui.painter
                            .circle_stroke(handle, 10.0, Stroke::new(1.5, Color::WHITE));
                    }
                    // Subtle corner pill badges
                    let badge =
                        |ui: &Frame<'_, Action, ResolvedTheme>, text: &str, align_right: bool| {
                            let font = FontId::supporting().semibold();
                            let w = font.width(text).ceil() + 14.0;
                            let left = if align_right {
                                preview_rect.right() - w - 8.0
                            } else {
                                preview_rect.left() + 8.0
                            };
                            let pill = Rect::from_xywh(left, preview_rect.top() + 8.0, w, 20.0);
                            ui.painter.rect_filled(
                                pill,
                                10.0,
                                Color::<f32>::BLACK.alpha_multiply(0.55),
                            );
                            ui.painter.text(
                                pill.center(),
                                TextAnchor::Center,
                                text,
                                font,
                                Color::WHITE,
                            );
                        };
                    if bypassed {
                        badge(ui, "Bypassed · Original", false);
                    } else if split {
                        badge(ui, "Before", false);
                        badge(ui, "Graded", true);
                    } else {
                        badge(ui, "Graded", false);
                    }
                });
                ui.painter
                    .rect_stroke(preview_rect, radius, Stroke::new(1.0, colors.border));
            },
        );
        y += preview_h + 12.0;

        // Preset buttons strip
        let gap = 6.0;
        let btn_w = (content_width - gap * (PRESETS.len() - 1) as f32) / PRESETS.len() as f32;
        for (idx, preset) in PRESETS.iter().enumerate() {
            let slot = Rect::from_xywh(x0 + idx as f32 * (btn_w + gap), y, btn_w, 32.0);
            let active = self.values == (preset.values)();
            ui.draw(
                Button::new(preset.name, Action::Grading(GradingDemoAction::Preset(idx))).style(
                    if active {
                        ButtonStyle::PRIMARY
                    } else {
                        ButtonStyle::SURFACE
                    },
                ),
                slot,
            );
        }
        y += 46.0;

        // The ColorGrading component itself at the selected simulated width
        let card_w = self.width.max_width().min(content_width);
        let card_x = x0 + (content_width - card_w) * 0.5;
        let card_h = self.state.height(&ui.theme, card_w);
        let card_rect = Rect::from_xywh(card_x, y, card_w, card_h);
        self.state.show(ui, card_rect, &self.values, |a| {
            Action::Grading(GradingDemoAction::Control(a))
        });
    }
}

/// Build a procedural color-grading reference scene (sunset sky, sunlit skin-tone sphere,
/// foliage, Macbeth-style color patches, and neutral luminance ramp).
fn build_reference_scene() -> Vec<[f32; 3]> {
    let mut out = vec![[0.0; 3]; (PREVIEW_W * PREVIEW_H) as usize];
    let scene_h = (PREVIEW_H as f32 * 0.74).round() as u32;
    let patches: [[f32; 3]; 6] = [
        [0.74, 0.52, 0.41], // Light skin
        [0.34, 0.50, 0.72], // Sky blue
        [0.35, 0.54, 0.27], // Foliage
        [0.72, 0.22, 0.24], // Red
        [0.91, 0.76, 0.18], // Yellow
        [0.52, 0.34, 0.66], // Violet
    ];

    for y in 0..PREVIEW_H {
        for x in 0..PREVIEW_W {
            let idx = (y * PREVIEW_W + x) as usize;
            let u = x as f32 / (PREVIEW_W - 1) as f32;
            if y >= scene_h {
                // Bottom reference calibration strip
                let v = (y - scene_h) as f32 / (PREVIEW_H - scene_h).max(1) as f32;
                if v < 0.08 {
                    out[idx] = [0.08, 0.08, 0.09];
                } else if u < 0.5 {
                    let p = ((u * 2.0 * patches.len() as f32) as usize).min(patches.len() - 1);
                    out[idx] = patches[p];
                } else {
                    let ramp = ((u - 0.5) * 2.0).clamp(0.0, 1.0);
                    out[idx] = [ramp, ramp, ramp];
                }
                continue;
            }

            let v = y as f32 / (scene_h - 1).max(1) as f32;
            // Sky-to-horizon-to-ocean backdrop
            let mut rgb = if v < 0.62 {
                let t = (v / 0.62).powf(0.85);
                let top = [0.16, 0.34, 0.64];
                let mid = [0.46, 0.60, 0.76];
                let horizon = [0.95, 0.68, 0.44];
                let sky = if t < 0.55 {
                    lerp3(top, mid, t / 0.55)
                } else {
                    lerp3(mid, horizon, (t - 0.55) / 0.45)
                };
                // Soft sun glow on the upper-left
                let sd = ((u - 0.24).powi(2) * 2.6 + (v - 0.28).powi(2) * 3.2).sqrt();
                let glow = (-sd * 3.4).exp();
                [
                    (sky[0] + glow * 0.52).min(1.0),
                    (sky[1] + glow * 0.36).min(1.0),
                    (sky[2] + glow * 0.16).min(1.0),
                ]
            } else {
                // Ocean + distant mountains + foreground foliage
                let t = (v - 0.62) / 0.38;
                let water = lerp3([0.14, 0.36, 0.44], [0.06, 0.14, 0.20], t);
                let hill = 0.62
                    - 0.08
                        * (u * 5.2 + 0.6).sin().max(0.0)
                        * (1.0 - (u - 0.72).abs() * 1.4).max(0.0);
                if v < hill + 0.06 && u > 0.42 {
                    lerp3([0.16, 0.28, 0.20], [0.09, 0.18, 0.13], t)
                } else {
                    // Warm sun reflection shimmer on water
                    let refl = (-((u - 0.24) * 7.5).powi(2)).exp() * (1.0 - t * 0.7) * 0.45;
                    [
                        (water[0] + refl * 1.0).min(1.0),
                        (water[1] + refl * 0.72).min(1.0),
                        (water[2] + refl * 0.38).min(1.0),
                    ]
                }
            };

            // Warm key-lit skin-tone sphere (right-center) + dark slate cube shadow accent
            let cx = 0.68;
            let cy = 0.46;
            let aspect = PREVIEW_W as f32 / scene_h as f32;
            let dx = (u - cx) * aspect;
            let dy = v - cy;
            let r = 0.33;
            let d2 = dx * dx + dy * dy;
            if d2 < r * r {
                let nx = dx / r;
                let ny = dy / r;
                let nz = (1.0 - (d2 / (r * r))).sqrt();
                let lx = -0.62_f32;
                let ly = -0.45_f32;
                let lz = 0.64_f32;
                let ndl = (nx * lx + ny * ly + nz * lz).max(0.0);
                let bounce = (nx * 0.5 + ny * 0.6 + nz * 0.3).max(0.0);
                let hx = lx;
                let hy = ly;
                let hz = lz + 1.0;
                let hlen = (hx * hx + hy * hy + hz * hz).sqrt();
                let spec = ((nx * hx + ny * hy + nz * hz) / hlen).max(0.0).powf(28.0);
                let base = [0.80, 0.58, 0.46]; // Natural warm skin tone
                let shaded = [
                    base[0] * (0.14 + 0.90 * ndl) + 0.06 * bounce + 0.42 * spec,
                    base[1] * (0.14 + 0.86 * ndl) + 0.10 * bounce + 0.38 * spec,
                    base[2] * (0.16 + 0.80 * ndl) + 0.16 * bounce + 0.34 * spec,
                ];
                let edge = ((r - d2.sqrt()) * 42.0).clamp(0.0, 1.0);
                rgb = lerp3(rgb, shaded, edge);
            }

            out[idx] = [
                rgb[0].clamp(0.0, 1.0),
                rgb[1].clamp(0.0, 1.0),
                rgb[2].clamp(0.0, 1.0),
            ];
        }
    }
    out
}

fn rec709_luma(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f32) -> f32 {
    let c = c.max(0.0);
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Approximate white-balance relative RGB gains around 5600K + tint (-100..100).
fn kelvin_tint_gains(kelvin: f32, tint: f32) -> [f32; 3] {
    let k_shift = ((kelvin.clamp(2000.0, 15000.0) - 5600.0) / 5600.0).clamp(-0.65, 1.2);
    let r = (1.0 + k_shift * 0.36).max(0.2);
    let b = (1.0 - k_shift * 0.42).max(0.2);
    let g = (1.0 - (tint / 100.0) * 0.30).max(0.2);
    let norm = rec709_luma([r, g, b]).max(1e-4);
    [r / norm, g / norm, b / norm]
}

fn rgb_to_hsv(rgb: [f32; 3]) -> [f32; 3] {
    let (r, g, b) = (rgb[0], rgb[1], rgb[2]);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d <= 1e-6 {
        0.0
    } else if (max - r).abs() <= 1e-6 {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if (max - g).abs() <= 1e-6 {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    let s = if max <= 1e-6 { 0.0 } else { d / max };
    [h, s, max]
}

fn hsv_to_rgb(hsv: [f32; 3]) -> [f32; 3] {
    let h = hsv[0].rem_euclid(1.0) * 6.0;
    let s = hsv[1].clamp(0.0, 1.0);
    let v = hsv[2].clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h.floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r + m, g + m, b + m]
}

/// Evaluate Shrimply's `color.slang` grading pipeline on a single sRGB pixel.
fn grade_pixel(src: [f32; 3], v: &ColorGradingValues, wb: [f32; 3]) -> [f32; 3] {
    let exp_mul = 2.0_f32.powf(v.exposure.clamp(-10.0, 10.0));
    let mut lin = [
        srgb_to_linear(src[0]) * exp_mul * wb[0],
        srgb_to_linear(src[1]) * exp_mul * wb[1],
        srgb_to_linear(src[2]) * exp_mul * wb[2],
    ];
    // Highlight recovery
    let hr = v.highlight_recovery.clamp(0.0, 1.0);
    if hr > 1e-4 {
        let hi = lin[0].max(lin[1]).max(lin[2]);
        let lo = lin[0].min(lin[1]).min(lin[2]);
        let mid = lin[0] + lin[1] + lin[2] - hi - lo;
        let knee = 0.78_f32;
        if hi > knee {
            let clip_t = ((hi - knee) / (1.0 - knee)).clamp(0.0, 1.0);
            let target_hi = hi + (hi - mid) * 0.35 * clip_t * hr;
            let comp =
                knee + (1.0 - knee) * ((target_hi - knee) / ((target_hi - knee) + (1.0 - knee)));
            let scale = comp / hi.max(1e-5);
            let rec = [lin[0] * scale, lin[1] * scale, lin[2] * scale];
            let luma = rec709_luma(rec);
            let desat = ((hi - 0.88) / 0.35).clamp(0.0, 1.0) * 0.65 * hr;
            for c in 0..3 {
                let d = rec[c] + (luma - rec[c]) * desat;
                lin[c] = (lin[c] + (d - lin[c]) * hr).max(0.0);
            }
        }
    }
    let mut rgb = [
        linear_to_srgb(lin[0]),
        linear_to_srgb(lin[1]),
        linear_to_srgb(lin[2]),
    ];
    let pivot = v.midpoint.clamp(0.05, 0.95);
    let contrast = v.contrast.clamp(0.0, 2.0);
    for c in 0..3 {
        let x = rgb[c] * v.gain[c] + (1.0 - rgb[c]) * v.lift[c] + v.offset[c];
        let g = v.gamma[c].max(0.05);
        let p = x.signum() * x.abs().powf(1.0 / g);
        rgb[c] = ((p - pivot) * contrast + pivot).clamp(0.0, 1.0);
    }
    if v.highlights.abs() > 1e-4 {
        let hi_amt = v.highlights.clamp(-1.0, 1.0);
        for c in 0..3 {
            let m = ((rgb[c] - pivot) / (1.0 - pivot).max(0.05)).clamp(0.0, 1.0);
            rgb[c] = (rgb[c] + hi_amt * 0.35 * m * m * (1.0 - rgb[c])).clamp(0.0, 1.0);
        }
    }
    if v.shadows.abs() > 1e-4 {
        let sh_amt = v.shadows.clamp(-1.0, 1.0);
        for c in 0..3 {
            let m = ((pivot - rgb[c]) / pivot.max(0.05)).clamp(0.0, 1.0);
            rgb[c] = (rgb[c] + sh_amt * 0.35 * m * m * rgb[c]).clamp(0.0, 1.0);
        }
    }
    let sat = v.saturation.clamp(0.0, 2.0);
    if (sat - 1.0).abs() > 1e-4 {
        let luma = rec709_luma(rgb);
        for c in 0..3 {
            rgb[c] = (luma + (rgb[c] - luma) * sat).clamp(0.0, 1.0);
        }
    }
    if v.hue_shift.abs() > 1e-4 || v.vibrance.abs() > 1e-4 {
        let mut hsv = rgb_to_hsv(rgb);
        hsv[0] += v.hue_shift / 360.0;
        hsv[1] = (hsv[1] * (1.0 + v.vibrance * (1.0 - hsv[1]))).clamp(0.0, 1.0);
        rgb = hsv_to_rgb(hsv);
    }
    // Qualifier + Mix (matches color.slang color_grade_finish)
    let mut weight = v.mix.clamp(0.0, 1.0);
    let hue_range = (v.hue_range / 360.0).clamp(0.0, 1.0);
    if weight < 1.0 || hue_range < 1.0 || v.luma_min > 0.0 || v.luma_max < 1.0 {
        if hue_range < 1.0 {
            let hsv = rgb_to_hsv(src);
            let center = (v.hue_center / 360.0).rem_euclid(1.0);
            let dist = ((hsv[0] - center + 0.5).rem_euclid(1.0) - 0.5).abs();
            let radius = hue_range * 0.5;
            weight *= (1.0 - smoothstep(radius * 0.8, radius.max(1e-4), dist))
                * smoothstep(0.0, 0.02, hsv[1]);
        }
        let luma = rec709_luma(src);
        if v.luma_min > 0.0 {
            weight *= smoothstep(v.luma_min - 0.05, v.luma_min, luma);
        }
        if v.luma_max < 1.0 {
            weight *= 1.0 - smoothstep(v.luma_max, v.luma_max + 0.05, luma);
        }
        rgb = lerp3(src, rgb, weight);
    }
    rgb
}
